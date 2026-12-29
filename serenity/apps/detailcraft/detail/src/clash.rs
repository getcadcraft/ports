//! clash.js — clash check between steel parts and footings (0.4 D15): oriented boxes (separating-axis test), then
//! points across each part's true section (copes cut away, ends cut on a plane or a saddle, shaped plates as prisms of their outline) tested inside
//! the other, and where those find nothing the lines through them; parts a connection means to meet, one connection's plates, one stair's parts,
//! bolts, rebar and a shear lug in its footing are left out.

use crate::build::{Built, EndCuts};
use crate::cope::{Cope, cope_depth_at, cope_in};
use crate::geom::{Frame, V3, add, cross, dot, mul, sub, to_local, to_world};
use crate::js::{Obj, cos, hypot, hypot3, max, max_of, min, min_of, num, num_or0, round, sin, string_of};
use crate::sections::Loop;
use crate::state::{Conn, members_of_v};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::f64::consts::PI;

/// An oriented box.
#[derive(Clone, Copy, Debug)]
pub struct Obb {
    pub c: V3,
    pub ax: [V3; 3],
    pub h: [f64; 3],
}

/// A cope on a solid: which end, which side, and its numbers.
#[derive(Clone, Copy, Debug)]
pub struct SolidCope {
    pub at_start: bool,
    pub top: bool,
    pub c: Cope,
}

/// A solid to check (`solids()`): a part as a prism of its section along its length, or a footing.
pub struct Solid {
    pub r#ref: Value,
    pub id: String,
    pub kind: &'static str,
    pub concrete: bool,
    pub conn: Option<String>,
    pub member: Option<String>,
    pub stair: Option<String>,
    /// the rungs and stiles of one ladder, the rails and posts of one guard rail (`part.plant`; a built part does not carry it yet)
    pub plant: Option<String>,
    pub frame: Frame,
    pub l: f64,
    pub loops: Vec<Loop>,
    pub voff: f64,
    pub cuts: Vec<SolidCope>,
    pub depth: f64,
    pub lug: bool,
    /// ends cut on a plane or a saddle, with the part's length
    pub ends: Option<(EndCuts, f64)>,
    pub bx: Obb,
    /// `A._sec`, `A._secTol`: the points across the section that `samples` takes, worked once per tolerance
    sec: RefCell<Option<(f64, Vec<[f64; 2]>)>>,
}

/// `endX(part, end, u, v)` for a solid's ends.
fn end_x(e: &(EndCuts, f64), end: &str, u: f64, v: f64) -> f64 {
    let c = if end == "start" { e.0.start.as_ref() } else { e.0.end.as_ref() };
    match c {
        None => {
            if end == "start" {
                0.0
            } else {
                e.1
            }
        }
        Some(f) => match &f.saddle {
            Some(s) => crate::saddle::saddle_x(&s.face, u, v),
            None => f.x0 + f.ku * u + f.kv * v,
        },
    }
}

pub fn solids(state: &crate::store::State, built: &Built, phases: Option<&[f64]>) -> Vec<Solid> {
    let keep = |ph: f64| phases.is_none_or(|p| p.contains(&crate::js::or(ph, 1.0)));
    let mut out = Vec::new();
    for p in &built.parts {
        if !keep(p.phase) {
            continue;
        }
        let (w, d) = (p.profile.width, p.profile.depth);
        let c = add(p.frame.o, add(mul(p.frame.x, p.length / 2.0), mul(p.frame.v, p.voff)));
        let r = match (&p.member, &p.stair, &p.conn) {
            (Some(m), _, _) => json!({ "kind": "member", "id": m }),
            (None, Some(s), _) => json!({ "kind": "stair", "id": s }),
            _ => json!({ "kind": "conn", "id": p.conn }),
        };
        if let Some(o) = p.outline.as_ref().filter(|o| o.is_object()) {
            // FX.852: a shaped plate as a prism of its outline through its thickness: (u, v, x) -> (x, u, v) stays right-handed
            let org = add(p.frame.o, mul(p.frame.v, p.voff - d / 2.0));
            let mut loops: Vec<Loop> = Vec::new();
            if let Some(pts) = o.get("pts") {
                loops.push(crate::plate_shape::tessellate_loop(pts, 7.5));
            }
            if let Some(inner) = o.get("inner").and_then(Value::as_array) {
                loops.extend(inner.iter().map(|l| crate::plate_shape::tessellate_loop(l, 7.5)));
            }
            out.push(Solid {
                r#ref: json!({ "kind": if p.member.is_some() { "member" } else { "conn" }, "id": if p.member.is_some() { json!(p.member) } else { json!(p.conn) } }),
                id: p.id.clone(),
                kind: "steel",
                concrete: false,
                conn: p.conn.clone(),
                member: p.member.clone(),
                stair: None,
                plant: None,
                frame: Frame { o: org, x: p.frame.v, u: p.frame.x, v: p.frame.u, len: p.frame.len },
                l: d,
                loops,
                voff: 0.0,
                cuts: vec![],
                depth: w,
                lug: false,
                ends: None,
                bx: Obb { c, ax: [p.frame.v, p.frame.x, p.frame.u], h: [d / 2.0, p.length / 2.0, w / 2.0] },
                sec: RefCell::new(None),
            });
            continue;
        }
        out.push(Solid {
            r#ref: r,
            id: p.id.clone(),
            kind: "steel",
            concrete: false,
            conn: p.conn.clone(),
            member: p.member.clone(),
            stair: p.stair.clone(),
            plant: None,
            frame: p.frame,
            l: p.length,
            loops: p.profile.loops.clone(),
            voff: p.voff,
            cuts: p
                .cuts
                .iter()
                .filter(|k| k.kind == "cope")
                .map(|k| SolidCope {
                    at_start: k.end == "start",
                    top: k.side == "top",
                    c: Cope { length: k.length, depth: k.depth, depth_in: k.depth_in, r: k.r },
                })
                .collect(),
            depth: d,
            lug: p.conn.as_ref().is_some_and(|c| p.id == format!("{c}.lug")),
            ends: p.end_cuts.clone().map(|e| (e, p.length)),
            bx: Obb { c, ax: [p.frame.x, p.frame.u, p.frame.v], h: [p.length / 2.0, w / 2.0, d / 2.0] },
            sec: RefCell::new(None),
        });
    }
    for f in state.list("footings") {
        if !keep(crate::js::f(f.get("phase"))) {
            continue;
        }
        let a = num_or0(f.get("rotation")) * PI / 180.0;
        let x = [cos(a), sin(a), 0.0];
        let u = [-sin(a), cos(a), 0.0];
        let v = [0.0, 0.0, 1.0];
        let g = |k: &str| num(f.get(k));
        let o = add([g("x"), g("y"), g("top") - g("H") / 2.0], mul(x, -g("L") / 2.0));
        let lp = vec![
            [-g("B") / 2.0, -g("H") / 2.0],
            [g("B") / 2.0, -g("H") / 2.0],
            [g("B") / 2.0, g("H") / 2.0],
            [-g("B") / 2.0, g("H") / 2.0],
        ];
        out.push(Solid {
            r#ref: json!({ "kind": "footing", "id": f.get("id") }),
            id: format!("footing:{}", string_of(f.get("id"))),
            kind: "concrete",
            concrete: true,
            conn: None,
            member: None,
            stair: None,
            plant: None,
            frame: Frame { o, x, u, v, len: f64::NAN },
            l: g("L"),
            loops: vec![lp],
            voff: 0.0,
            cuts: vec![],
            depth: g("H"),
            lug: false,
            ends: None,
            bx: Obb { c: [g("x"), g("y"), g("top") - g("H") / 2.0], ax: [x, u, v], h: [g("L") / 2.0, g("B") / 2.0, g("H") / 2.0] },
            sec: RefCell::new(None),
        });
    }
    out
}

/// `solidIndex(S, { cell, margin })` (0.11 PERF.36): a hash of the solids' boxes in cubes of side `cell` (a box is in every cube its
/// reach, grown by `margin`, touches). A cube's key is one number (16 bits a coordinate: ±32,768 cubes, 32.7 km at 1 m cubes; a
/// model past that only aliases far cubes, which adds candidates the box test drops).
#[derive(Debug, Clone)]
pub struct SolidIndex {
    cell: f64,
    n: usize,
    grid: std::collections::HashMap<u64, Vec<usize>>,
    /// the cubes in the order the JS Map holds them (first use first)
    order: Vec<u64>,
}

fn cube_key(x: f64, y: f64, z: f64) -> u64 {
    const O: f64 = 32768.0;
    let k = ((x + O) * 65536.0 + (y + O)) * 65536.0 + (z + O);
    if k == 0.0 { 0.0f64.to_bits() } else { k.to_bits() }
}

impl SolidIndex {
    /// The index of boxes (`S[i].box`), `cell` 1000 and `margin` 3 in the JS defaults.
    pub fn new(boxes: &[Obb], cell: f64, margin: f64) -> Self {
        let mut grid: std::collections::HashMap<u64, Vec<usize>> = std::collections::HashMap::new();
        let mut order = Vec::new();
        for (i, q) in boxes.iter().enumerate() {
            let (a, h, c) = (&q.ax, &q.h, &q.c);
            let reach = |k: usize| a[0][k].abs() * h[0] + a[1][k].abs() * h[1] + a[2][k].abs() * h[2] + margin;
            let (ex, ey, ez) = (reach(0), reach(1), reach(2));
            let r = |c: f64, e: f64| ((c - e) / cell).floor() as i64..=((c + e) / cell).floor() as i64;
            for x in r(c[0], ex) {
                for y in r(c[1], ey) {
                    for z in r(c[2], ez) {
                        let k = cube_key(x as f64, y as f64, z as f64);
                        let l = grid.entry(k).or_default();
                        if l.is_empty() {
                            order.push(k);
                        }
                        l.push(i);
                    }
                }
            }
        }
        SolidIndex { cell, n: boxes.len(), grid, order }
    }
    /// The solids in the cube of `p`.
    pub fn near(&self, p: V3) -> Vec<usize> {
        let f = |v: f64| (v / self.cell).floor();
        self.grid.get(&cube_key(f(p[0]), f(p[1]), f(p[2]))).cloned().unwrap_or_default()
    }
    /// The solids whose box can reach the axis-aligned box `[lo, hi]` (grown by `reach`), once each, in the list's order: what a
    /// check that looks `reach` away must see.
    pub fn within(&self, lo: V3, hi: V3, reach: f64) -> Vec<usize> {
        let a: Vec<i64> = (0..3).map(|k| ((lo[k] - reach) / self.cell).floor() as i64).collect();
        let b: Vec<i64> = (0..3).map(|k| ((hi[k] + reach) / self.cell).floor() as i64).collect();
        let mut ids = std::collections::BTreeSet::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(l) = self.grid.get(&cube_key(x as f64, y as f64, z as f64)) {
                        ids.extend(l.iter().copied());
                    }
                }
            }
        }
        ids.into_iter().collect()
    }
    /// Every pair of solids that share a cube, once, `i < j`, sorted.
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for k in &self.order {
            let Some(l) = self.grid.get(k) else { continue };
            for (ai, &i) in l.iter().enumerate() {
                for &j in l.iter().skip(ai + 1) {
                    if seen.insert(i * self.n + j) {
                        out.push((i, j));
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

/// `obbOverlap(A, B, tol)`.
pub fn obb_overlap(a: &Obb, b: &Obb, tol: f64) -> bool {
    let t = sub(b.c, a.c);
    let mut axes: Vec<V3> = a.ax.iter().chain(&b.ax).copied().collect();
    for x in &a.ax {
        for y in &b.ax {
            let c = cross(*x, *y);
            if hypot3(c[0], c[1], c[2]) > 1e-9 {
                axes.push(c);
            }
        }
    }
    for l in axes {
        let n = hypot3(l[0], l[1], l[2]);
        let l = mul(l, 1.0 / n);
        let ra = a.h.iter().zip(&a.ax).fold(0.0, |s, (h, ax)| s + h * dot(*ax, l).abs());
        let rb = b.h.iter().zip(&b.ax).fold(0.0, |s, (h, ax)| s + h * dot(*ax, l).abs());
        if dot(t, l).abs() > ra + rb - tol {
            return false;
        }
    }
    true
}

fn in_poly(p: [f64; 2], lp: &[[f64; 2]]) -> bool {
    cc_cad_geom::geom2d::point_in_ring(p[0], p[1], lp)
}
fn edge_dist(p: [f64; 2], lp: &[[f64; 2]]) -> f64 {
    let mut best = f64::INFINITY;
    let n = lp.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if let (Some(a), Some(b)) = (lp.get(j), lp.get(i)) {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 != 0.0 && !l2.is_nan() { max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
            best = min(best, hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy));
        }
        j = i;
    }
    best
}
/// The station along a cope's cut: `x` from the start for a cope at the start, from the end otherwise.
fn cope_s(c: &SolidCope, l: f64, x: f64) -> f64 {
    if c.at_start { x } else { l - x }
}
/// The section of a solid at station x (copes cut away), as loops.
fn loops_at(s: &Solid, x: f64) -> Vec<Loop> {
    let mut loops = s.loops.clone();
    for c in &s.cuts {
        let in_cope = if c.at_start { x < c.c.length } else { x > s.l - c.c.length };
        if !in_cope {
            continue;
        }
        let cd = cope_depth_at(&c.c, cope_s(c, s.l, x));
        loops = loops
            .iter()
            .enumerate()
            .map(|(k, l)| {
                if k == 0 {
                    if c.top {
                        crate::geom::clip_loop_v(l, s.depth / 2.0 - cd, true)
                    } else {
                        crate::geom::clip_loop_v(l, -s.depth / 2.0 + cd, false)
                    }
                } else {
                    l.clone()
                }
            })
            .filter(|l| !l.is_empty())
            .collect();
    }
    loops
}
/// How far a world point is inside solid S (<= 0: outside).
pub fn depth_in(s: &Solid, w: V3) -> f64 {
    let l = to_local(&s.frame, w, s.voff);
    if l.x <= 0.0 || l.x >= s.l {
        return 0.0;
    }
    let loops = if s.cuts.is_empty() { s.loops.clone() } else { loops_at(s, l.x) };
    let Some(first) = loops.first() else { return 0.0 };
    let p = [l.u, l.v];
    let (x0, x1) = match &s.ends {
        Some(e) => (end_x(e, "start", p[0], p[1]), end_x(e, "end", p[0], p[1])),
        None => (0.0, s.l),
    };
    if l.x <= x0 || l.x >= x1 {
        return 0.0;
    }
    if !in_poly(p, first) || loops.iter().skip(1).any(|h| in_poly(p, h)) {
        return 0.0;
    }
    let mut best = min(l.x - x0, x1 - l.x);
    for lp in &loops {
        let e = edge_dist(p, lp);
        if e < best {
            best = e;
        }
    }
    best
}
fn ray_exit(p: [f64; 2], d: [f64; 2], loops: &[Loop]) -> f64 {
    let mut best = f64::INFINITY;
    for lp in loops {
        let n = lp.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            if let (Some(a), Some(b)) = (lp.get(j), lp.get(i)) {
                let e = [b[0] - a[0], b[1] - a[1]];
                let den = d[0] * e[1] - d[1] * e[0];
                if den.abs() >= 1e-12 {
                    let w = [a[0] - p[0], a[1] - p[1]];
                    let t = (w[0] * e[1] - w[1] * e[0]) / den;
                    let u = (w[0] * d[1] - w[1] * d[0]) / den;
                    if t > 1e-6 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                        best = min(best, t);
                    }
                }
            }
            j = i;
        }
    }
    best
}
/// `coped(S, x, v)`: is station x, height v of a solid taken away by one of its copes?
pub fn coped(s: &Solid, x: f64, v: f64) -> bool {
    s.cuts.iter().any(|c| {
        (if c.at_start { x < c.c.length } else { x > s.l - c.c.length })
            && (if c.top { v } else { -v }) > s.depth / 2.0 - cope_depth_at(&c.c, cope_s(c, s.l, x))
    })
}
/// `pastCut(S, x, u, v)`: is the point at station x and section (u, v) of a solid beyond an end cut on a plane?
pub fn past_cut(s: &Solid, x: f64, u: f64, v: f64) -> bool {
    s.ends.as_ref().is_some_and(|e| x < end_x(e, "start", u, v) || x > end_x(e, "end", u, v))
}
/// Points across A's section (corners, edge midpoints, an inner grid) at stations over [t0, t1]: every 10 mm and 40 at most, or every `step` mm and 400 at most.
fn samples(a: &Solid, t0: f64, t1: f64, tol: f64, step: f64) -> Vec<V3> {
    let sec = section_points(a, tol);
    let mut pts = Vec::new();
    let n = max(2.0, min(if step != 0.0 { 400.0 } else { 40.0 }, ((t1 - t0) / if step != 0.0 { step } else { 10.0 }).ceil()));
    let mut k = 0.0;
    while k <= n {
        let x = t0 + (t1 - t0) * k / n;
        for &[u, v] in &sec {
            if !coped(a, x, v) && !past_cut(a, x, u, v) {
                pts.push(to_world(&a.frame, x, u, v, a.voff));
            }
        }
        k += 1.0;
    }
    if let Some(e) = &a.ends {
        for &[u, v] in &sec {
            for end in ["start", "end"] {
                let x = end_x(e, end, u, v);
                let cut = if end == "start" { e.0.start.is_some() } else { e.0.end.is_some() };
                if cut && x >= t0 && x <= t1 {
                    pts.push(to_world(&a.frame, x, u, v, a.voff));
                }
            }
        }
    }
    pts
}
/// `sectionPoints(A, tol)`: the points across A's section that `samples` takes at each station; worked once per solid and tolerance.
pub fn section_points(a: &Solid, tol: f64) -> Vec<[f64; 2]> {
    if let Some((t, s)) = &*a.sec.borrow()
        && *t == tol
    {
        return s.clone();
    }
    let mut sec: Vec<[f64; 2]> = Vec::new();
    let empty: Loop = Vec::new();
    let first = a.loops.first().unwrap_or(&empty);
    let inside = |q: [f64; 2]| in_poly(q, first) && !a.loops.iter().skip(1).any(|h| in_poly(q, h));
    let step = tol + 1.0;
    for lp in &a.loops {
        let n = lp.len();
        for i in 0..n {
            let (Some(&pa), Some(&pb)) = (lp.get(i), lp.get((i + 1) % n)) else { continue };
            let m = [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0];
            sec.push(pa);
            sec.push(m);
            let l = hypot(pb[0] - pa[0], pb[1] - pa[1]);
            if l < 1e-9 {
                continue;
            }
            let nn = [-(pb[1] - pa[1]) / l, (pb[0] - pa[0]) / l];
            for sg in [1.0, -1.0] {
                let q = [m[0] + sg * nn[0] * step, m[1] + sg * nn[1] * step];
                if !inside(q) {
                    continue;
                }
                sec.push(q);
                // halfway across the material from this edge (the middle of a flange or web)
                let d = [sg * nn[0], sg * nn[1]];
                let tx = ray_exit(m, d, &a.loops);
                if tx > 2.0 * step {
                    sec.push([m[0] + d[0] * tx / 2.0, m[1] + d[1] * tx / 2.0]);
                }
            }
        }
    }
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &[u, v] in first {
        x0 = min(x0, u);
        x1 = max(x1, u);
        y0 = min(y0, v);
        y1 = max(y1, v);
    }
    let nn = 7.0;
    for i in 0..=7 {
        for j in 0..=7 {
            let q = [x0 + (x1 - x0) * f64::from(i) / nn, y0 + (y1 - y0) * f64::from(j) / nn];
            if inside(q) {
                sec.push(q);
            }
        }
    }
    *a.sec.borrow_mut() = Some((tol, sec.clone()));
    sec
}
/// The stretch of A (along its axis) whose box can reach B's box: [t0, t1] or None.
fn reach(a: &Solid, b: &Solid) -> Option<[f64; 2]> {
    let mut corners = Vec::with_capacity(8);
    for sx in [-1.0, 1.0] {
        for su in [-1.0, 1.0] {
            for sv in [-1.0, 1.0] {
                corners.push(add(
                    b.bx.c,
                    add(mul(b.bx.ax[0], sx * b.bx.h[0]), add(mul(b.bx.ax[1], su * b.bx.h[1]), mul(b.bx.ax[2], sv * b.bx.h[2]))),
                ));
            }
        }
    }
    let xs: Vec<f64> = corners.iter().map(|c| dot(sub(*c, a.frame.o), a.frame.x)).collect();
    let pad = hypot(a.bx.h[1], a.bx.h[2]);
    let t0 = max(0.0, min_of(xs.iter().copied()) - pad);
    let t1 = min(a.l, max_of(xs.iter().copied()) + pad);
    if t1 > t0 { Some([t0, t1]) } else { None }
}
/// The lines `samples` puts its points on, over [t0, t1], and the edges of A's two ends: each two world points.
fn lines_of(a: &Solid, t0: f64, t1: f64, tol: f64) -> Vec<(V3, V3)> {
    let w = |x: f64, q: [f64; 2]| to_world(&a.frame, x, q[0], q[1], a.voff);
    let mut out: Vec<(V3, V3)> = section_points(a, tol).iter().map(|&q| (w(t0, q), w(t1, q))).collect();
    for x in [0.0, a.l] {
        if x >= t0 && x <= t1 {
            for l in &a.loops {
                for (i, &q) in l.iter().enumerate() {
                    let nx = l.get((i + 1) % l.len()).copied().unwrap_or(q);
                    let at = |p: [f64; 2]| {
                        let xx = match &a.ends {
                            Some(e) => end_x(e, if x == 0.0 { "start" } else { "end" }, p[0], p[1]),
                            None => x,
                        };
                        w(xx, p)
                    };
                    out.push((at(q), at(nx)));
                }
            }
        }
    }
    out
}
/// Where the line a -> b of part P is deepest in Q: (depth, at) or None. The line is divided wherever it can pass a face of Q or the edge of a
/// cope, so each piece is all inside or all outside and its middle tells.
pub fn deepest_on(p: &Solid, q: &Solid, a: V3, b: V3, tol: f64) -> Option<(f64, V3)> {
    let d = sub(b, a);
    let mut at = vec![0.0, 1.0];
    let mut put = |s: f64| {
        if s > 0.0 && s < 1.0 {
            at.push(s);
        }
    };
    let both = !p.cuts.is_empty();
    for (is_q, s) in [(true, q), (false, p)] {
        if !is_q && !both {
            continue;
        }
        let pl = to_local(&s.frame, a, s.voff);
        let (dx, du, dv) = (dot(d, s.frame.x), dot(d, s.frame.u), dot(d, s.frame.v));
        put(-pl.x / dx);
        put((s.l - pl.x) / dx);
        if let Some(e) = &s.ends {
            for end in ["start", "end"] {
                let c = if end == "start" { e.0.start.as_ref() } else { e.0.end.as_ref() };
                if let Some(c) = c {
                    put(((if end == "start" { 0.0 } else { s.l - e.1 }) + c.x0 + c.ku * pl.u + c.kv * pl.v - pl.x)
                        / (dx - c.ku * du - c.kv * dv));
                }
            }
        }
        for c in &s.cuts {
            put(((if c.at_start { c.c.length } else { s.l - c.c.length }) - pl.x) / dx);
            let sg = if c.top { 1.0 } else { -1.0 };
            let k = (cope_in(&c.c) - c.c.depth) / c.c.length;
            let s0 = if c.at_start { pl.x } else { s.l - pl.x };
            // where the line crosses the cut, level or at an angle
            put((s.depth / 2.0 - c.c.depth - k * s0 - sg * pl.v) / (sg * dv + k * (if c.at_start { dx } else { -dx })));
        }
        if is_q {
            // the edges of Q's section
            for l in &q.loops {
                let n = l.len();
                let mut j = n.wrapping_sub(1);
                for i in 0..n {
                    if let (Some(li), Some(lj)) = (l.get(i), l.get(j)) {
                        let (eu, ev) = (li[0] - lj[0], li[1] - lj[1]);
                        let (wu, wv) = (lj[0] - pl.u, lj[1] - pl.v);
                        let den = du * ev - dv * eu;
                        let k = (wu * dv - wv * du) / den;
                        if (-1e-9..=1.0 + 1e-9).contains(&k) {
                            put((wu * ev - wv * eu) / den);
                        }
                    }
                    j = i;
                }
            }
        }
    }
    at.sort_by(|x, y| crate::js::ord(x - y));
    let mut best: Option<(f64, V3)> = None;
    for i in 1..at.len() {
        let (Some(&s1), Some(&s0)) = (at.get(i), at.get(i - 1)) else { continue };
        let w = add(a, mul(d, (s1 + s0) / 2.0));
        let depth = depth_in(q, w);
        if !(depth > best.map_or(tol, |b| b.0)) {
            continue;
        }
        if !p.cuts.is_empty() || p.ends.is_some() {
            let l = to_local(&p.frame, w, p.voff);
            if coped(p, l.x, l.v) || past_cut(p, l.x, l.u, l.v) {
                continue;
            }
        }
        best = Some((depth, w));
    }
    best
}

/// The pairs a connection means to meet: "idA|idB" (part ids, both ways).
pub fn intended(conns: &[crate::jv::JVal], built: &Built) -> std::collections::HashSet<String> {
    let mut ok = std::collections::HashSet::new();
    let mut pair = |a: &str, b: &str| {
        ok.insert(format!("{a}|{b}"));
        ok.insert(format!("{b}|{a}"));
    };
    for c in conns {
        let ids: Vec<String> = members_of_v(c).iter().map(|v| v.map_or_else(|| "undefined".to_string(), crate::js::to_js_string)).collect();
        if ids.len() == 2
            && let (Some(a), Some(b)) = (ids.first(), ids.get(1))
        {
            pair(a, b);
        }
        let cid = Conn::from_value(c).id;
        for p in built.parts.iter().filter(|x| x.conn.as_deref() == Some(cid.as_str())) {
            for id in &ids {
                pair(&p.id, id);
            }
        }
    }
    // FX.852: the parts of one welded assembly (a built-up member, an imported one) are meant to meet
    let mut welded: Vec<(String, Vec<String>)> = Vec::new();
    for p in &built.parts {
        if let (Some(_), Some(at)) = (&p.member, &p.attach_to) {
            match welded.iter_mut().find(|(k, _)| k == at) {
                Some((_, l)) => l.push(p.id.clone()),
                None => welded.push((at.clone(), vec![at.clone(), p.id.clone()])),
            }
        }
    }
    for (_, l) in &welded {
        for i in 0..l.len() {
            for j in (i + 1)..l.len() {
                if let (Some(a), Some(b)) = (l.get(i), l.get(j)) {
                    pair(a, b);
                }
            }
        }
    }
    ok
}

/// How far two solids are in each other: (depth, at) at the deepest point found, or None when that is no more than tol. `step`: look every so many mm
/// (`samples`). `at`: the first point found that it is true for is enough.
pub fn overlap_of(a: &Solid, b: &Solid, tol: f64, step: f64, at: Option<&dyn Fn(V3) -> bool>) -> Option<(f64, V3)> {
    let mut best: Option<(f64, V3)> = None;
    for (p, q) in [(a, b), (b, a)] {
        let Some(r) = reach(p, q) else { continue };
        for w in samples(p, r[0], r[1], tol, step) {
            let d = depth_in(q, w);
            if !(d > tol) || best.is_some_and(|bb| d <= bb.0) || at.is_some_and(|f| !f(w)) {
                continue;
            }
            best = Some((d, w));
            if at.is_some() {
                return best;
            }
        }
    }
    if best.is_none() {
        // two stations can stand on both sides of a thin web or flange: follow the lines through
        for (p, q) in [(a, b), (b, a)] {
            let Some(r) = reach(p, q) else { continue };
            for (la, lb) in lines_of(p, r[0], r[1], tol) {
                let Some(d) = deepest_on(p, q, la, lb, tol) else { continue };
                if best.is_some_and(|bb| d.0 <= bb.0) || at.is_some_and(|f| !f(d.1)) {
                    continue;
                }
                best = Some(d);
                if at.is_some() {
                    return best;
                }
            }
        }
    }
    best
}

/// One clash.
#[derive(Clone, Debug)]
pub struct Clash {
    pub a: Value,
    pub b: Value,
    pub a_part: String,
    pub b_part: String,
    pub depth: f64,
    pub at: V3,
    pub concrete: bool,
}
/// `clashCheck(state, built, { tol, phases, only })` -> (clashes, pairs, checked). `only`: just the pairs one of those part ids is in (a trial in clash-fix.js).
pub fn clash_check(state: &crate::store::State, built: &Built, tol: f64, phases: Option<&[f64]>) -> (Vec<Clash>, usize, usize) {
    clash_check_only(state, built, tol, phases, None)
}
/// `clashCheck` with `only`.
pub fn clash_check_only(
    state: &crate::store::State,
    built: &Built,
    tol: f64,
    phases: Option<&[f64]>,
    only: Option<&std::collections::HashSet<String>>,
) -> (Vec<Clash>, usize, usize) {
    let s = solids(state, built, phases);
    let skip = intended(state.list("connections"), built);
    let mut clashes = Vec::new();
    let mut pairs = 0usize;
    let boxes: Vec<Obb> = s.iter().map(|q| q.bx).collect();
    for (i, j) in SolidIndex::new(&boxes, 1000.0, tol + 1.0).pairs() {
        let (Some(a), Some(b)) = (s.get(i), s.get(j)) else { continue };
        if only.is_some_and(|o| !o.contains(&a.id) && !o.contains(&b.id)) {
            continue;
        }
        if a.concrete && b.concrete {
            continue;
        }
        if skip.contains(&format!("{}|{}", a.id, b.id)) {
            continue;
        }
        if a.conn.is_some() && a.conn == b.conn {
            continue;
        }
        if a.plant.is_some() && a.plant == b.plant {
            continue;
        }
        if a.stair.is_some() && a.stair == b.stair {
            continue;
        }
        if (a.concrete && b.lug) || (b.concrete && a.lug) {
            continue;
        }
        if !obb_overlap(&a.bx, &b.bx, tol) {
            continue;
        }
        pairs = pairs.saturating_add(1);
        if let Some((d, at)) = overlap_of(a, b, tol, 0.0, None) {
            clashes.push(Clash {
                a: a.r#ref.clone(),
                b: b.r#ref.clone(),
                a_part: a.id.clone(),
                b_part: b.id.clone(),
                depth: round(d * 10.0) / 10.0,
                at: at.map(|v| round(v * 10.0) / 10.0),
                concrete: a.concrete || b.concrete,
            });
        }
    }
    clashes.sort_by(|x, y| crate::js::ord(y.depth - x.depth));
    (clashes, pairs, s.len())
}

/// The JSON of a clash check (`ms`, the time it took, is the caller's).
pub fn clash_json(r: &(Vec<Clash>, usize, usize)) -> Value {
    let cl: Vec<Value> =
        r.0.iter()
            .map(|c| {
                Obj::new()
                    .set("a", c.a.clone())
                    .set("b", c.b.clone())
                    .set("aPart", c.a_part.as_str())
                    .set("bPart", c.b_part.as_str())
                    .set("depth", c.depth)
                    .set("at", crate::js::p3v(c.at))
                    .set("kind", if c.concrete { "concrete" } else { "steel" })
                    .done()
            })
            .collect();
    json!({ "clashes": cl, "pairs": r.1, "checked": r.2 })
}
