//! cam-finish.js — PartCraft's 3D finishing toolpaths: parallel (raster lines at any angle) and scallop (passes a
//! constant surface distance apart, so the cusp between neighbours stays at the height asked for). The parts that stand
//! on their own are here: [`grown_tool`], [`cusp_height`], [`spacing_for`], [`surface_distance`] with [`iso_lines`],
//! [`simplify`] / [`thin`] / [`perp_deviation`], [`finish_heights`], [`cut_line`] and [`emit_runs`]. The model-facing
//! queries become arguments: a [`CutDropper`] answers `ok`, `tip` and the tool radius; heights come as closures.

use crate::cam_paths::Path;
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashMap;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// `grownTool(tool, leave)`: the tool grown by the stock to leave (radius, nose radius).
pub fn grown_tool(tool: &Value, leave: f64) -> Value {
    if !(leave > 0.0) {
        return tool.clone();
    }
    let mut g = tool.clone();
    jv::set(&mut g, "d", jv::num(jv::n(tool, "d") + 2.0 * leave));
    if jv::s(tool, "kind") == "bull" {
        jv::set(&mut g, "cornerR", jv::num(jv::n(tool, "cornerR") + leave));
    }
    g
}

/// `cuspHeight(R, s)`: the height of the cusp between passes `s` apart.
pub fn cusp_height(r: f64, s: f64) -> f64 {
    r - js::max(0.0, r * r - (s / 2.0) * (s / 2.0)).sqrt()
}
/// `spacingFor(R, h)`: the pass spacing that leaves cusps of height h: s = 2 sqrt(2 R h - h^2).
pub fn spacing_for(r: f64, h: f64) -> f64 {
    if h >= r { 2.0 * r } else { 2.0 * (2.0 * r * h - h * h).sqrt() }
}

/// `perpDeviation(a, b, p)`: how far p is from the segment a-b.
pub fn perp_deviation(a: P3, b: P3, p: P3) -> f64 {
    let (ux, uy, uz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let l2 = ux * ux + uy * uy + uz * uz;
    let tt = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * ux + (p[1] - a[1]) * uy + (p[2] - a[2]) * uz) / l2)) } else { 0.0 };
    js::hypot3(p[0] - a[0] - ux * tt, p[1] - a[1] - uy * tt, p[2] - a[2] - uz * tt)
}

/// `simplify(pts, eps)`: Douglas–Peucker in 3D.
pub fn simplify(pts: &[P3], eps: f64) -> Vec<P3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack: Vec<(usize, usize)> = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let mut md = 0.0;
        let mut mk: i64 = -1;
        for k in i + 1..j {
            let d = perp_deviation(pts[i], pts[j], pts[k]);
            if d > md {
                md = d;
                mk = k as i64;
            }
        }
        if mk >= 0 && md > eps {
            keep[mk as usize] = true;
            stack.push((i, mk as usize));
            stack.push((mk as usize, j));
        }
    }
    pts.iter().enumerate().filter(|(k, _)| keep[*k]).map(|(_, p)| *p).collect()
}

/// `thin(pts, eps)`: drop points that lie within eps of the line through their neighbours (a flat or straight run stays two points).
pub fn thin(pts: &[P3], eps: f64) -> Vec<P3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![pts[0]];
    let mut a = pts[0];
    for k in 1..pts.len() - 1 {
        let b = pts[k + 1];
        let (ux, uy, uz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let l2 = ux * ux + uy * uy + uz * uz;
        let p = pts[k];
        let tt = if l2 > 0.0 { ((p[0] - a[0]) * ux + (p[1] - a[1]) * uy + (p[2] - a[2]) * uz) / l2 } else { 0.0 };
        let d = js::hypot3(p[0] - a[0] - ux * tt, p[1] - a[1] - uy * tt, p[2] - a[2] - uz * tt);
        if d > eps {
            keep.push(p);
            a = p;
        }
    }
    keep.push(pts[pts.len() - 1]);
    keep
}

/// The heights a finishing operation works at (`finishHeights(op, ctx)`).
#[derive(Clone, Copy, Debug)]
pub struct FinishHeights {
    pub clearance: f64,
    pub retract: f64,
    pub floor: f64,
}

/// `finishHeights(op, ctx)`: `params` are the operation's, `stock_top` the model stock's top, `clamp_z` the clamp floor if any.
pub fn finish_heights(params: &Value, stock_top: f64, clamp_z: Option<f64>) -> FinishHeights {
    let st = stock_top;
    let mut clearance = st + jv::n(params, "clearance");
    let mut retract = js::min(clearance, st + jv::n(params, "retract"));
    if let Some(c) = clamp_z {
        clearance = js::max(clearance, c);
        retract = js::max(retract, c);
    }
    let floor = if matches!(params.get("bottom"), Some(Value::Null)) { f64::NEG_INFINITY } else { jv::n(params, "bottom") };
    FinishHeights { clearance, retract, floor }
}

// ---------------------------------------------------------------- cut lines

/// What `cutLine` and `emitRuns` ask of a drop cutter (`Dropper` in cam-finish.js): its radius, whether there is surface
/// to finish at (x, y), and the height of the tool tip there.
pub trait CutDropper {
    fn r(&self) -> f64;
    fn ok(&self, x: f64, y: f64) -> bool;
    fn tip(&self, x: f64, y: f64) -> f64;
}

/// `cutLine(dr, a, b, {tol, ds})`: the pieces of the straight line a → b (2D) that can be finished: `[[x, y, z] ...]`
/// each, within `tol` of the true tip height. `ds` 0 = the default step.
pub fn cut_line(dr: &dyn CutDropper, a: P2, b: P2, tol: f64, ds: f64) -> Vec<Vec<P3>> {
    let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
    let step = if ds > 0.0 { ds } else { js::min(dr.r() / 4.0, 1.0) };
    let at = |u: f64| [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
    let good = |u: f64| {
        let p = at(u);
        dr.ok(p[0], p[1])
    };
    let pt = |u: f64| -> P3 {
        let p = at(u);
        [p[0], p[1], dr.tip(p[0], p[1])]
    };
    let n = js::max(1.0, (l / step).ceil()) as i64;
    let mut runs: Vec<[f64; 2]> = Vec::new();
    let mut from: i64 = -1;
    let edge = |mut bad: f64, mut ok: f64| -> f64 {
        for _ in 0..12 {
            let m = (bad + ok) / 2.0;
            if good(m) {
                ok = m;
            } else {
                bad = m;
            }
        }
        ok
    };
    let nf = n as f64;
    for k in 0..=n {
        let g = good(k as f64 / nf);
        if g && from < 0 {
            from = k;
        }
        if (!g || k == n) && from >= 0 {
            let last = if g { k } else { k - 1 };
            let u0 = if from == 0 { 0.0 } else { edge((from - 1) as f64 / nf, from as f64 / nf) };
            let u1 = if last == n { 1.0 } else { edge((last + 1) as f64 / nf, last as f64 / nf) };
            runs.push([u0, u1]);
            from = -1;
        }
    }
    let mut out = Vec::new();
    for [u0, u1] in runs {
        if (u1 - u0) * l < 1e-6 {
            continue;
        }
        let m = js::max(1.0, (((u1 - u0) * l) / step).ceil()) as i64;
        let mut line: Vec<P3> = vec![pt(u0)];
        fn rec(line: &mut Vec<P3>, pt: &dyn Fn(f64) -> P3, l: f64, tol: f64, p0: P3, t0: f64, p1: P3, t1: f64, depth: i32) {
            if depth < 14 && (t1 - t0) * l > 0.02 {
                let tm = (t0 + t1) / 2.0;
                let pm = pt(tm);
                if (pm[2] - (p0[2] + p1[2]) / 2.0).abs() > tol / 2.0 {
                    rec(line, pt, l, tol, p0, t0, pm, tm, depth + 1);
                    rec(line, pt, l, tol, pm, tm, p1, t1, depth + 1);
                    return;
                }
            }
            line.push(p1);
        }
        let mut prev = line[0];
        let mut tp = u0;
        for k in 1..=m {
            let tk = u0 + ((u1 - u0) * k as f64) / m as f64;
            let pk = pt(tk);
            rec(&mut line, &pt, l, tol, prev, tp, pk, tk, 0);
            prev = pk;
            tp = tk;
        }
        out.push(thin(&line, tol * 0.1));
    }
    out
}

/// What `emitRuns` takes of the operation's context.
pub struct EmitCtx<'a> {
    pub feed: f64,
    pub plunge: f64,
    pub tool_d: f64,
    pub retract: f64,
    pub clearance: f64,
    /// `ctx.stockAt(x, y, r)`.
    pub stock_at: &'a dyn Fn(f64, f64, f64) -> f64,
}

/// `emitRuns(runs, ctx, P, dr, tol, linkMax)`: walk a list of polylines with the tool: links stay down when a checked
/// straight move allows, else lift. Returns the warning to give (`ctx.warn`) when a run goes deep into stock.
pub fn emit_runs(runs: &[Vec<P3>], ctx: &EmitCtx, pa: &mut Path, dr: &dyn CutDropper, tol: f64, link_max: f64) -> Option<String> {
    let mut deep = false;
    let mut end: Option<P3> = None;
    for run in runs {
        let f = run[0];
        let mut linked = false;
        if let Some(e) = end {
            if js::hypot2(f[0] - e[0], f[1] - e[1]) <= link_max {
                let pieces = cut_line(dr, [e[0], e[1]], [f[0], f[1]], tol, 0.0);
                if pieces.len() == 1 {
                    let p0 = pieces[0][0];
                    let pl = pieces[0][pieces[0].len() - 1];
                    if js::hypot2(p0[0] - e[0], p0[1] - e[1]) < 1e-3 && js::hypot2(pl[0] - f[0], pl[1] - f[1]) < 1e-3 {
                        for q in &pieces[0][1..] {
                            pa.feed(q[0], q[1], q[2], ctx.feed);
                        }
                        linked = true;
                    }
                }
            }
        }
        if !linked {
            if pa.pos.is_some() {
                pa.rapid_z(ctx.retract);
                pa.rapid(f[0], f[1], ctx.retract);
            } else {
                pa.rapid(f[0], f[1], ctx.clearance);
                pa.rapid_z(ctx.retract);
            }
            pa.feed(f[0], f[1], f[2], ctx.plunge);
        }
        for q in &run[1..] {
            pa.feed(q[0], q[1], q[2], ctx.feed);
        }
        for q in run {
            if (ctx.stock_at)(q[0], q[1], ctx.tool_d / 2.0) - q[2] > ctx.tool_d * 0.5 {
                deep = true;
                break;
            }
        }
        end = run.last().copied();
    }
    if pa.pos.is_some() {
        pa.rapid_z(ctx.clearance);
    }
    if deep { Some(t("mfg.finish.rough_first", &[])) } else { None }
}

// ---------------------------------------------------------------- surface distance

struct Heap {
    k: Vec<f64>,
    v: Vec<usize>,
}
impl Heap {
    fn new() -> Self {
        Heap { k: Vec::new(), v: Vec::new() }
    }
    fn push(&mut self, key: f64, val: usize) {
        let mut i = self.k.len();
        self.k.push(key);
        self.v.push(val);
        while i > 0 {
            let pa = (i - 1) >> 1;
            if self.k[pa] <= key {
                break;
            }
            self.k[i] = self.k[pa];
            self.v[i] = self.v[pa];
            i = pa;
        }
        self.k[i] = key;
        self.v[i] = val;
    }
    fn pop(&mut self) -> Option<(f64, usize)> {
        if self.k.is_empty() {
            return None;
        }
        let (rk, rv) = (self.k[0], self.v[0]);
        let key = self.k.pop()?;
        let val = self.v.pop()?;
        let n = self.k.len();
        if n > 0 {
            let mut i = 0;
            loop {
                let mut c = 2 * i + 1;
                if c >= n {
                    break;
                }
                if c + 1 < n && self.k[c + 1] < self.k[c] {
                    c += 1;
                }
                if self.k[c] >= key {
                    break;
                }
                self.k[i] = self.k[c];
                self.v[i] = self.v[c];
                i = c;
            }
            self.k[i] = key;
            self.v[i] = val;
        }
        Some((rk, rv))
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b != 0 { gcd(b, a % b) } else { a }
}

struct Nb {
    di: i64,
    dj: i64,
    via: Vec<(i64, i64)>,
}

/// The steps of the distance search: every (di, dj) with gcd 1 and |di|, |dj| <= 5, each with the cells the straight step
/// passes through (all must be on the model).
fn neighbours() -> Vec<Nb> {
    let mut out = Vec::new();
    for di in -5i64..=5 {
        for dj in -5i64..=5 {
            if (di == 0 && dj == 0) || gcd(di.abs(), dj.abs()) != 1 {
                continue;
            }
            let n = di.abs().max(dj.abs());
            let mut seen: Vec<(i64, i64)> = Vec::new();
            let mut via = Vec::new();
            for k in 1..8 * n {
                let a = js::round((di * k) as f64 / (8 * n) as f64) as i64;
                let b = js::round((dj * k) as f64 / (8 * n) as f64) as i64;
                if (a == 0 && b == 0) || (a == di && b == dj) || seen.contains(&(a, b)) {
                    continue;
                }
                seen.push((a, b));
                via.push((a, b));
            }
            out.push(Nb { di, dj, via });
        }
    }
    out
}

/// What `surfaceDistance` answers: `g` the distance over the surface (Infinity off the model), `h` the heights.
#[derive(Clone, Debug)]
pub struct SurfaceField {
    pub g: Vec<f64>,
    pub h: Vec<f64>,
    pub nx: usize,
    pub ny: usize,
    pub c: f64,
    pub x0: f64,
    pub y0: f64,
    pub top: f64,
}

/// `surfaceDistance(model, c, from, maxCells)`: distance over the model's surface (mm along it, 32-direction steps) from the
/// sources to every cell of the model's top surface. `box_min`/`box_max` are the model's box, `height_at` its `heightAt`,
/// `from_top` = the sources are the highest cells (else the model's rim).
pub fn surface_distance(
    box_min: P3,
    box_max: P3,
    height_at: &dyn Fn(f64, f64) -> f64,
    c: f64,
    from_top: bool,
    max_cells: f64,
) -> SurfaceField {
    let w = box_max[0] - box_min[0];
    let hgt = box_max[1] - box_min[1];
    let mut c = c;
    while (w / c + 1.0) * (hgt / c + 1.0) > max_cells {
        c *= 1.25;
    }
    let nx = js::max(1.0, (w / c).ceil()) as usize;
    let ny = js::max(1.0, (hgt / c).ceil()) as usize;
    let (x0, y0) = (box_min[0], box_min[1]);
    let mut hh = vec![0.0; nx * ny];
    let mut top = f64::NEG_INFINITY;
    for j in 0..ny {
        for i in 0..nx {
            let z = height_at(x0 + (i as f64 + 0.5) * c, y0 + (j as f64 + 0.5) * c);
            hh[j * nx + i] = z;
            if z > top {
                top = z;
            }
        }
    }
    let mut g = vec![f64::INFINITY; nx * ny];
    let mut heap = Heap::new();
    let on = |i: i64, j: i64| i >= 0 && j >= 0 && i < nx as i64 && j < ny as i64 && hh[j as usize * nx + i as usize] > f64::NEG_INFINITY;
    for j in 0..ny as i64 {
        for i in 0..nx as i64 {
            if !on(i, j) {
                continue;
            }
            let src = if from_top {
                hh[j as usize * nx + i as usize] >= top - 1e-6
            } else {
                !(on(i - 1, j) && on(i + 1, j) && on(i, j - 1) && on(i, j + 1))
            };
            if src {
                g[j as usize * nx + i as usize] = 0.0;
                heap.push(0.0, j as usize * nx + i as usize);
            }
        }
    }
    let nbs = neighbours();
    while let Some((d, k)) = heap.pop() {
        if d > g[k] {
            continue;
        }
        let i = (k % nx) as i64;
        let j = ((k as i64) - i) / nx as i64;
        for nb in &nbs {
            let (ii, jj) = (i + nb.di, j + nb.dj);
            if !on(ii, jj) {
                continue;
            }
            if nb.via.iter().any(|&(a, b)| !on(i + a, j + b)) {
                continue;
            }
            let k2 = jj as usize * nx + ii as usize;
            let nd = d + js::hypot3(nb.di as f64 * c, nb.dj as f64 * c, hh[k2] - hh[k]);
            if nd < g[k2] {
                g[k2] = nd;
                heap.push(nd, k2);
            }
        }
    }
    SurfaceField { g, h: hh, nx, ny, c, x0, y0, top }
}

/// `isoLines(F, level)`: marching squares on the distance field at one level → polylines (closed ones repeat the first point).
pub fn iso_lines(f: &SurfaceField, level: f64) -> Vec<Vec<P2>> {
    let (nx, ny, c, x0, y0) = (f.nx, f.ny, f.c, f.x0, f.y0);
    let g = &f.g;
    let mut segs: Vec<(i64, i64)> = Vec::new();
    let mut pos: HashMap<i64, P2> = HashMap::new();
    let key = |i: usize, j: usize, o: usize| (2 * (j * nx + i) + o) as i64;
    let cross = |pos: &mut HashMap<i64, P2>, i: usize, j: usize, o: usize| -> i64 {
        let k = key(i, j, o);
        pos.entry(k).or_insert_with(|| {
            let a = g[j * nx + i];
            let bb = if o == 0 { g[j * nx + i + 1] } else { g[(j + 1) * nx + i] };
            let ff = (level - a) / (bb - a);
            [x0 + (i as f64 + 0.5 + if o == 0 { ff } else { 0.0 }) * c, y0 + (j as f64 + 0.5 + if o == 1 { ff } else { 0.0 }) * c]
        });
        k
    };
    for j in 0..ny.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            let (v00, v10, v01, v11) = (g[j * nx + i], g[j * nx + i + 1], g[(j + 1) * nx + i], g[(j + 1) * nx + i + 1]);
            if !(v00 < f64::INFINITY && v10 < f64::INFINITY && v01 < f64::INFINITY && v11 < f64::INFINITY) {
                continue;
            }
            let m = usize::from(v00 < level)
                | (usize::from(v10 < level) << 1)
                | (usize::from(v11 < level) << 2)
                | (usize::from(v01 < level) << 3);
            if m == 0 || m == 15 {
                continue;
            }
            let center = (v00 + v10 + v01 + v11) / 4.0 < level;
            // edges: bottom, right, top, left
            let mut e = |pos: &mut HashMap<i64, P2>, which: char| -> i64 {
                match which {
                    'b' => cross(pos, i, j, 0),
                    'r' => cross(pos, i + 1, j, 1),
                    't' => cross(pos, i, j + 1, 0),
                    _ => cross(pos, i, j, 1),
                }
            };
            let mut push = |pos: &mut HashMap<i64, P2>, a: char, b: char| {
                let ka = e(pos, a);
                let kb = e(pos, b);
                segs.push((ka, kb));
            };
            match m {
                1 | 14 => push(&mut pos, 'l', 'b'),
                2 | 13 => push(&mut pos, 'b', 'r'),
                3 | 12 => push(&mut pos, 'l', 'r'),
                4 | 11 => push(&mut pos, 'r', 't'),
                6 | 9 => push(&mut pos, 'b', 't'),
                7 | 8 => push(&mut pos, 'l', 't'),
                5 => {
                    if center {
                        push(&mut pos, 'l', 't');
                        push(&mut pos, 'b', 'r');
                    } else {
                        push(&mut pos, 'l', 'b');
                        push(&mut pos, 'r', 't');
                    }
                }
                10 => {
                    if center {
                        push(&mut pos, 'l', 'b');
                        push(&mut pos, 'r', 't');
                    } else {
                        push(&mut pos, 'l', 't');
                        push(&mut pos, 'b', 'r');
                    }
                }
                _ => {}
            }
        }
    }
    let mut adj: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    for &(a, bb) in &segs {
        for (k, o) in [(a, bb), (bb, a)] {
            match adj.entry(k) {
                std::collections::hash_map::Entry::Occupied(mut en) => en.get_mut().push(o),
                std::collections::hash_map::Entry::Vacant(en) => {
                    en.insert(vec![o]);
                    order.push(k);
                }
            }
        }
    }
    let mut used: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let ek = |a: i64, b: i64| if a < b { (a, b) } else { (b, a) };
    let mut lines: Vec<Vec<i64>> = Vec::new();
    let mut walk = |start: i64, used: &mut std::collections::HashSet<(i64, i64)>| -> Vec<i64> {
        let mut keys = vec![start];
        let mut cur = start;
        loop {
            let next = adj.get(&cur).and_then(|l| l.iter().copied().find(|&n| !used.contains(&ek(cur, n))));
            let Some(next) = next else { break };
            used.insert(ek(cur, next));
            keys.push(next);
            cur = next;
            if cur == start {
                break;
            }
        }
        keys
    };
    for &k in &order {
        if adj.get(&k).is_some_and(|l| l.len() == 1) {
            let ks = walk(k, &mut used);
            if ks.len() > 1 {
                lines.push(ks);
            }
        }
    }
    for &k in &order {
        let ks = walk(k, &mut used);
        if ks.len() > 2 {
            lines.push(ks);
        }
    }
    lines.into_iter().map(|ks| ks.into_iter().map(|k| pos[&k]).collect()).collect()
}
