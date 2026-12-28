//! cam-rough3d.js (0.17.0): the grid machinery of PartCraft's 3D roughing and rest machining (DOM-free): `heightMax`,
//! `distance2`, `isoLines2`, `simplify2`, `opened`, `levelsOf` and the `RoughGrid` class (where the tool may be, what stock is
//! left). The operations `opRough3d` / `opRest3d` themselves need the operation context and are not ported here.

use crate::cam_tools::{ToolProfile, profile};
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashMap;

/// "The tool may never be here" (finite, so the outline's interpolation stays on the allowed side).
pub const KEPT: f64 = 1e9;

type P2 = [f64; 2];

fn at(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}
fn at_u(v: &[u8], k: usize) -> u8 {
    v.get(k).copied().unwrap_or(0)
}
fn put(v: &mut [f64], k: usize, x: f64) {
    if let Some(s) = v.get_mut(k) {
        *s = x;
    }
}
fn ceil(x: f64) -> f64 {
    x.ceil()
}
fn floor(x: f64) -> f64 {
    x.floor()
}
fn min3(a: f64, b: f64, c: f64) -> f64 {
    js::min(js::min(a, b), c)
}
fn max3(a: f64, b: f64, c: f64) -> f64 {
    js::max(js::max(a, b), c)
}

/// `heightMax(mesh, x0, y0, g, nx, ny)`: the highest the mesh reaches in every cell of a grid (cell (i, j) is the square of side
/// `g` centred on `(x0 + i*g, y0 + j*g)`); `-inf` where there is no model. `positions` is flat xyz, `indices` triples.
pub fn height_max(positions: &[f64], indices: &[u32], x0: f64, y0: f64, g: f64, nx: usize, ny: usize) -> Vec<f64> {
    let mut h = vec![f64::NEG_INFINITY; nx.saturating_mul(ny)];
    let hg = g / 2.0;
    for tri in indices.chunks_exact(3) {
        let [ia, ib, ic] = [tri[0] as usize * 3, tri[1] as usize * 3, tri[2] as usize * 3];
        let p = |k: usize| at(positions, k);
        let (ax, ay, az, bx, by, bz, cx, cy, cz) = (p(ia), p(ia + 1), p(ia + 2), p(ib), p(ib + 1), p(ib + 2), p(ic), p(ic + 1), p(ic + 2));
        let i0 = js::max(0.0, ceil((min3(ax, bx, cx) - x0) / g - 0.5));
        let i1 = js::min(nx as f64 - 1.0, floor((max3(ax, bx, cx) - x0) / g + 0.5));
        let j0 = js::max(0.0, ceil((min3(ay, by, cy) - y0) / g - 0.5));
        let j1 = js::min(ny as f64 - 1.0, floor((max3(ay, by, cy) - y0) / g + 0.5));
        if i1 < i0 || j1 < j0 || i0.is_nan() || j0.is_nan() || i1.is_nan() || j1.is_nan() {
            continue;
        }
        let zmax = max3(az, bz, cz);
        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        let size = js::max(js::max(js::max((bx - ax).abs(), (cx - ax).abs()), js::max((by - ay).abs(), (cy - ay).abs())), 1e-12);
        let flat = area.abs() > 1e-9 * size * size;
        let sgn = if area < 0.0 { -1.0 } else { 1.0 };
        let e = [[ax, ay, bx, by], [bx, by, cx, cy], [cx, cy, ax, ay]];
        let (mut gx, mut gy) = (0.0, 0.0);
        if flat {
            gx = ((bz - az) * (cy - ay) - (cz - az) * (by - ay)) / area;
            gy = ((cz - az) * (bx - ax) - (bz - az) * (cx - ax)) / area;
        }
        let mut longest = 0;
        if !flat {
            let mut l = -1.0;
            for (k, ed) in e.iter().enumerate() {
                let d = js::hypot2(ed[2] - ed[0], ed[3] - ed[1]);
                if d > l {
                    l = d;
                    longest = k;
                }
            }
        }
        let (i0, i1, j0, j1) = (i0 as usize, i1 as usize, j0 as usize, j1 as usize);
        for j in j0..=j1 {
            let y = y0 + j as f64 * g;
            for i in i0..=i1 {
                let x = x0 + i as f64 * g;
                let mut out = false;
                if flat {
                    for ed in &e {
                        let (px, py, qx, qy) = (ed[0], ed[1], ed[2], ed[3]);
                        if sgn * ((qx - px) * (y - py) - (qy - py) * (x - px)) + ((qx - px).abs() + (qy - py).abs()) * hg < 0.0 {
                            out = true;
                            break;
                        }
                    }
                } else {
                    let ed = e[longest];
                    let (px, py, qx, qy) = (ed[0], ed[1], ed[2], ed[3]);
                    if ((qx - px) * (y - py) - (qy - py) * (x - px)).abs() > ((qx - px).abs() + (qy - py).abs()) * hg {
                        out = true;
                    }
                }
                if out {
                    continue;
                }
                let z = if flat { js::min(zmax, az + gx * (x - ax) + gy * (y - ay) + (gx.abs() + gy.abs()) * hg) } else { zmax };
                let k2 = j * nx + i;
                if z > at(&h, k2) {
                    put(&mut h, k2, z);
                }
            }
        }
    }
    h
}

/// `distance2(Hm, nx, ny)`: the squared distance (in cells) from every cell to the nearest cell with model
/// (Felzenszwalb-Huttenlocher, columns then rows).
pub fn distance2(hm: &[f64], nx: usize, ny: usize) -> Vec<f64> {
    let mut d: Vec<f64> = (0..nx.saturating_mul(ny)).map(|k| if at(hm, k) > f64::NEG_INFINITY { 0.0 } else { 1e12 }).collect();
    let line = |d: &mut Vec<f64>, start: usize, step: usize, len: usize| {
        let f: Vec<f64> = (0..len).map(|q| at(d, start + q * step)).collect();
        let mut v: Vec<usize> = vec![0];
        let mut z: Vec<f64> = vec![f64::NEG_INFINITY, f64::INFINITY];
        for q in 1..len {
            let mut s;
            loop {
                let Some(&a) = v.last() else { return };
                let (qf, af) = (q as f64, a as f64);
                s = (at(&f, q) + qf * qf - at(&f, a) - af * af) / (2.0 * qf - 2.0 * af);
                if s > at(&z, v.len() - 1) || v.len() == 1 {
                    break;
                }
                v.pop();
            }
            v.push(q);
            z.truncate(v.len());
            z.push(f64::INFINITY);
            put(&mut z, v.len() - 1, s);
        }
        let mut k = 0;
        for q in 0..len {
            while at(&z, k + 1) < q as f64 {
                k += 1;
            }
            let vk = v.get(k).copied().unwrap_or(0);
            let dq = q as f64 - vk as f64;
            put(d, start + q * step, dq * dq + at(&f, vk));
        }
    };
    for i in 0..nx {
        line(&mut d, i, nx, ny);
    }
    for j in 0..ny {
        line(&mut d, j * nx, 1, nx);
    }
    d
}

/// `isoLines2(G, nx, ny, c, x0, y0, level)`: marching squares on a grid whose point (i, j) is at `(x0 + i*c, y0 + j*c)`:
/// polylines (closed ones repeat the first point).
pub fn iso_lines2(grid: &[f64], nx: usize, ny: usize, c: f64, x0: f64, y0: f64, level: f64) -> Vec<Vec<P2>> {
    let mut segs: Vec<[usize; 2]> = Vec::new();
    let mut pos: HashMap<usize, P2> = HashMap::new();
    let mut cross = |i: usize, j: usize, o: usize| -> usize {
        let k = 2 * (j * nx + i) + o;
        pos.entry(k).or_insert_with(|| {
            let a = at(grid, j * nx + i);
            let b = if o == 0 { at(grid, j * nx + i + 1) } else { at(grid, (j + 1) * nx + i) };
            let f = js::max(0.0, js::min(1.0, (level - a) / (b - a)));
            [x0 + (i as f64 + if o == 0 { f } else { 0.0 }) * c, y0 + (j as f64 + if o == 1 { f } else { 0.0 }) * c]
        });
        k
    };
    for j in 0..ny.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            let v00 = at(grid, j * nx + i);
            let v10 = at(grid, j * nx + i + 1);
            let v01 = at(grid, (j + 1) * nx + i);
            let v11 = at(grid, (j + 1) * nx + i + 1);
            let m = u8::from(v00 < level) | (u8::from(v10 < level) << 1) | (u8::from(v11 < level) << 2) | (u8::from(v01 < level) << 3);
            if m == 0 || m == 15 {
                continue;
            }
            match m {
                1 | 14 => {
                    let (a, b) = (cross(i, j, 1), cross(i, j, 0));
                    segs.push([a, b]);
                }
                2 | 13 => {
                    let (a, b) = (cross(i, j, 0), cross(i + 1, j, 1));
                    segs.push([a, b]);
                }
                3 | 12 => {
                    let (a, b) = (cross(i, j, 1), cross(i + 1, j, 1));
                    segs.push([a, b]);
                }
                4 | 11 => {
                    let (a, b) = (cross(i + 1, j, 1), cross(i, j + 1, 0));
                    segs.push([a, b]);
                }
                6 | 9 => {
                    let (a, b) = (cross(i, j, 0), cross(i, j + 1, 0));
                    segs.push([a, b]);
                }
                7 | 8 => {
                    let (a, b) = (cross(i, j, 1), cross(i, j + 1, 0));
                    segs.push([a, b]);
                }
                5 => {
                    let (a, b) = (cross(i, j, 1), cross(i, j, 0));
                    segs.push([a, b]);
                    let (a, b) = (cross(i + 1, j, 1), cross(i, j + 1, 0));
                    segs.push([a, b]);
                }
                10 => {
                    let (a, b) = (cross(i, j, 0), cross(i + 1, j, 1));
                    segs.push([a, b]);
                    let (a, b) = (cross(i, j, 1), cross(i, j + 1, 0));
                    segs.push([a, b]);
                }
                _ => {}
            }
        }
    }
    // adjacency in the order a JS Map would hold it: keys in first-insertion order
    let mut order: Vec<usize> = Vec::new();
    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    for [a, b] in &segs {
        for (x, y) in [(*a, *b), (*b, *a)] {
            if !adj.contains_key(&x) {
                order.push(x);
            }
            adj.entry(x).or_default().push(y);
        }
    }
    let mut used: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let ek = |a: usize, b: usize| if a < b { (a, b) } else { (b, a) };
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut walk = |start: usize, used: &mut std::collections::HashSet<(usize, usize)>| -> Vec<usize> {
        let mut keys = vec![start];
        let mut cur = start;
        loop {
            let next = adj.get(&cur).and_then(|l| l.iter().copied().find(|n| !used.contains(&ek(cur, *n))));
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
    lines.into_iter().map(|ks| ks.iter().map(|k| pos.get(k).copied().unwrap_or([f64::NAN, f64::NAN])).collect()).collect()
}

/// `simplify2(pts, eps)`: Douglas-Peucker in 2D (keeps both ends).
pub fn simplify2(pts: &[P2], eps: f64) -> Vec<P2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    if let Some(f) = keep.first_mut() {
        *f = true;
    }
    if let Some(l) = keep.last_mut() {
        *l = true;
    }
    let pt = |k: usize| pts.get(k).copied().unwrap_or([f64::NAN, f64::NAN]);
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (pt(i), pt(j));
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        let (mut md, mut mk) = (0.0, None);
        for k in i + 1..j {
            let p = pt(k);
            let d = if l < 1e-12 {
                js::hypot2(p[0] - a[0], p[1] - a[1])
            } else {
                ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / l
            };
            if d > md {
                md = d;
                mk = Some(k);
            }
        }
        if let Some(mk) = mk.filter(|_| md > eps) {
            if let Some(s) = keep.get_mut(mk) {
                *s = true;
            }
            stack.push((i, mk));
            stack.push((mk, j));
        }
    }
    pts.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// `opened(mask, nx, ny, r)`: the part of a mask that holds a disc of radius `r` cells: films thinner than that are dropped.
pub fn opened(mask: &[u8], nx: usize, ny: usize, r: f64) -> Vec<u8> {
    let n = nx.saturating_mul(ny);
    let inv: Vec<f64> = (0..n).map(|k| if at_u(mask, k) != 0 { f64::NEG_INFINITY } else { 0.0 }).collect();
    let out = distance2(&inv, nx, ny);
    let core: Vec<f64> = (0..n).map(|k| if at_u(mask, k) != 0 && at(&out, k) > r * r { 0.0 } else { f64::NEG_INFINITY }).collect();
    let back = distance2(&core, nx, ny);
    (0..n).map(|k| u8::from(at_u(mask, k) != 0 && at(&back, k) <= r * r)).collect()
}

/// `levelsOf(top, bottom, step, extra)`: the cutting levels, highest first.
pub fn levels_of(top: f64, bottom: f64, step: f64, extra: &[f64]) -> Vec<f64> {
    let mut zs: Vec<f64> = Vec::new();
    if top > bottom + 1e-9 {
        let n = js::max(1.0, ceil((top - bottom) / step - 1e-9));
        let mut i = 1.0;
        while i <= n {
            zs.push(if i == n { bottom } else { top - ((top - bottom) * i) / n });
            i += 1.0;
        }
    }
    for &z in extra {
        if z > bottom + 1e-6 && z < top - 1e-6 && !zs.iter().any(|v| (v - z).abs() < 1e-6) {
            zs.push(z);
        }
    }
    zs.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    zs
}

/// The stock a [`RoughGrid`] sits on.
#[derive(Clone, Debug)]
pub struct GridStock {
    /// `"cylinder"` or anything else (a box).
    pub kind: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Axis centre of a cylinder.
    pub c: [f64; 2],
    pub r: f64,
}

/// The options of `new RoughGrid(model, tool, {…})`.
pub struct GridOpts<'a> {
    pub leave: f64,
    pub bottom: f64,
    pub stock_at: Option<&'a dyn Fn(f64, f64, f64) -> f64>,
    pub max_points: f64,
    pub cell: f64,
    pub sim_cell: f64,
    pub keep: f64,
}

impl Default for GridOpts<'_> {
    fn default() -> Self {
        GridOpts { leave: 0.0, bottom: f64::NEG_INFINITY, stock_at: None, max_points: 600_000.0, cell: 0.0, sim_cell: 0.0, keep: 0.0 }
    }
}

type Off = Vec<(i64, i64, f64)>;

/// `class RoughGrid`: the map of where the tool may be (`t`) and the stock height at every grid point (`s`).
pub struct RoughGrid {
    pub g: f64,
    pub m: f64,
    pub r: f64,
    pub bottom: f64,
    pub x0: f64,
    pub y0: f64,
    pub nx: usize,
    pub ny: usize,
    pub prof: ToolProfile,
    pub hm: Vec<f64>,
    pub t: Vec<f64>,
    pub s: Vec<f64>,
    pub kept_area: f64,
    pub off: Off,
    pub off_need: Off,
    pub off_near: Off,
    pub off_touch: Off,
}

fn off_list(r: i64, g: f64, ok: impl Fn(f64) -> bool, hval: impl Fn(f64) -> f64) -> Off {
    let mut out = Vec::new();
    for dj in -r..=r {
        for di in -r..=r {
            let rho = js::hypot2(di as f64, dj as f64) * g;
            if ok(rho) {
                out.push((di, dj, hval(rho)));
            }
        }
    }
    out
}

impl RoughGrid {
    /// `new RoughGrid(model, tool, opts)`; `positions`/`indices` are the model's mesh.
    pub fn new(stock: &GridStock, positions: &[f64], indices: &[u32], tool: &Value, o: &GridOpts) -> RoughGrid {
        let r = jv::n(tool, "d") / 2.0;
        let mut g = if o.cell > 0.0 { o.cell } else { js::min(1.0, js::max(0.1, r / 12.0)) };
        let span = |k: usize| stock.max[k] - stock.min[k] + 2.0 * r;
        while (span(0) / g + 5.0) * (span(1) / g + 5.0) > o.max_points {
            g *= 1.15;
        }
        let m = (std::f64::consts::SQRT_2 + std::f64::consts::FRAC_1_SQRT_2) * g;
        let x0 = stock.min[0] - r - 2.0 * g;
        let y0 = stock.min[1] - r - 2.0 * g;
        let nxf = ceil((stock.max[0] + r + 2.0 * g - x0) / g) + 1.0;
        let nyf = ceil((stock.max[1] + r + 2.0 * g - y0) / g) + 1.0;
        let (nx, ny) = (nxf as usize, nyf as usize);
        let n = nx * ny;
        let mut tl = tool.clone();
        if jv::s(tool, "kind") == "face" {
            jv::set(&mut tl, "kind", "flat".into());
        }
        let prof = profile(&tl);
        let hm = height_max(positions, indices, x0, y0, g, nx, ny);
        let h_top = hm.iter().fold(f64::NEG_INFINITY, |a, &v| if v > a { v } else { a });
        let reach = r + o.leave + m;
        let rc = ceil(reach / g) as i64;
        let mut drop: Vec<(i64, i64, f64)> = off_list(rc, g, |rho| rho <= reach, |rho| prof.h(js::min(r, js::max(0.0, rho - o.leave - m))));
        drop.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        let mut t = vec![0.0; n];
        let mut s = vec![0.0; n];
        let top = stock.max[2];
        // grid points with model within reach: the others are open air
        let mut near = vec![0u8; n];
        {
            let mut tmp = vec![0u8; n];
            let run_len = rc + 1;
            let hit = |k: usize| at(&hm, k) > f64::NEG_INFINITY;
            for j in 0..ny {
                let mut run = 0i64;
                for i in 0..nx {
                    if hit(j * nx + i) {
                        run = run_len;
                    }
                    if run > 0 {
                        if let Some(c) = tmp.get_mut(j * nx + i) {
                            *c = 1;
                        }
                        run -= 1;
                    }
                }
                run = 0;
                for i in (0..nx).rev() {
                    if hit(j * nx + i) {
                        run = run_len;
                    }
                    if run > 0 {
                        if let Some(c) = tmp.get_mut(j * nx + i) {
                            *c = 1;
                        }
                        run -= 1;
                    }
                }
            }
            for i in 0..nx {
                let mut run = 0i64;
                for j in 0..ny {
                    if at_u(&tmp, j * nx + i) != 0 {
                        run = run_len;
                    }
                    if run > 0 {
                        if let Some(c) = near.get_mut(j * nx + i) {
                            *c = 1;
                        }
                        run -= 1;
                    }
                }
                run = 0;
                for j in (0..ny).rev() {
                    if at_u(&tmp, j * nx + i) != 0 {
                        run = run_len;
                    }
                    if run > 0 {
                        if let Some(c) = near.get_mut(j * nx + i) {
                            *c = 1;
                        }
                        run -= 1;
                    }
                }
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                let x = x0 + i as f64 * g;
                let y = y0 + j as f64 * g;
                let k = j * nx + i;
                let mut tv = f64::NEG_INFINITY;
                if at_u(&near, k) != 0 {
                    for &(di, dj, h) in &drop {
                        if h_top + o.leave - h <= tv {
                            break;
                        }
                        let (a, b) = (i as i64 + di, j as i64 + dj);
                        if a < 0 || b < 0 || a >= nx as i64 || b >= ny as i64 {
                            continue;
                        }
                        let v = at(&hm, b as usize * nx + a as usize) + o.leave - h;
                        if v > tv {
                            tv = v;
                        }
                    }
                }
                put(&mut t, k, js::max(tv, o.bottom));
                let inside = if stock.kind == "cylinder" {
                    js::hypot2(x - stock.c[0], y - stock.c[1]) <= stock.r
                } else {
                    x >= stock.min[0] && x <= stock.max[0] && y >= stock.min[1] && y <= stock.max[1]
                };
                put(&mut s, k, if inside { o.stock_at.map_or(top, |f| f(x, y, 0.0)) } else { f64::NEG_INFINITY });
            }
        }
        // keep > 0: the tool stays within `keep` of the part's outline seen from above
        let mut kept_area = 0.0;
        if o.keep > 0.0 {
            let mut outside = vec![false; n];
            let mut queue: Vec<usize> = Vec::new();
            let mut visit = |k: usize, outside: &mut Vec<bool>, queue: &mut Vec<usize>| {
                if !outside.get(k).copied().unwrap_or(true) && at(&hm, k) == f64::NEG_INFINITY {
                    if let Some(c) = outside.get_mut(k) {
                        *c = true;
                    }
                    queue.push(k);
                }
            };
            for i in 0..nx {
                visit(i, &mut outside, &mut queue);
                visit((ny - 1) * nx + i, &mut outside, &mut queue);
            }
            for j in 0..ny {
                visit(j * nx, &mut outside, &mut queue);
                visit(j * nx + nx - 1, &mut outside, &mut queue);
            }
            while let Some(k) = queue.pop() {
                let i = k % nx;
                if i > 0 {
                    visit(k - 1, &mut outside, &mut queue);
                }
                if i < nx - 1 {
                    visit(k + 1, &mut outside, &mut queue);
                }
                if k >= nx {
                    visit(k - nx, &mut outside, &mut queue);
                }
                if k < n - nx {
                    visit(k + nx, &mut outside, &mut queue);
                }
            }
            let d2 = distance2(&hm, nx, ny);
            let centre = ((o.keep - r) / g).powi(2);
            let far = (o.keep / g).powi(2);
            for k in 0..n {
                if !outside.get(k).copied().unwrap_or(false) {
                    continue;
                }
                if at(&d2, k) > centre {
                    put(&mut t, k, KEPT);
                }
                if at(&d2, k) > far && at(&s, k) > f64::NEG_INFINITY {
                    kept_area += g * g;
                }
            }
        }
        // the cutter's footprint on the grid
        let rr0 = ceil(r / g) as i64;
        let mut off = off_list(rr0, g, |rho| rho <= r, |rho| prof.h(rho));
        off.sort_by(|a, b| {
            a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal).then_with(|| {
                js::hypot2(a.0 as f64, a.1 as f64).partial_cmp(&js::hypot2(b.0 as f64, b.1 as f64)).unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        let shrink = js::max(g / 2.0, o.sim_cell);
        let rr = ceil((r + g) / g) as i64;
        let mut off_need: Off = off.iter().copied().filter(|(di, dj, _)| js::hypot2(*di as f64, *dj as f64) * g <= r - shrink).collect();
        let mut off_near: Off =
            off.iter().copied().filter(|(di, dj, _)| js::hypot2(*di as f64, *dj as f64) * g <= r - shrink - 0.71 * g).collect();
        if off_need.is_empty() {
            off_need = vec![(0, 0, 0.0)];
        }
        if off_near.is_empty() {
            off_near = vec![(0, 0, 0.0)];
        }
        let off_touch = off_list(rr, g, |rho| rho <= r + g, |rho| prof.h(js::min(rho, r)));
        RoughGrid { g, m, r, bottom: o.bottom, x0, y0, nx, ny, prof, hm, t, s, kept_area, off, off_need, off_near, off_touch }
    }

    /// `ix(x)`.
    pub fn ix(&self, x: f64) -> usize {
        js::max(0.0, js::min(self.nx as f64 - 1.0, js::round((x - self.x0) / self.g))) as usize
    }
    /// `iy(y)`.
    pub fn iy(&self, y: f64) -> usize {
        js::max(0.0, js::min(self.ny as f64 - 1.0, js::round((y - self.y0) / self.g))) as usize
    }
    /// `X(i)`.
    pub fn x(&self, i: usize) -> f64 {
        self.x0 + i as f64 * self.g
    }
    /// `Y(j)`.
    pub fn y(&self, j: usize) -> f64 {
        self.y0 + j as f64 * self.g
    }
    /// `allowed(i, j, z)`.
    pub fn allowed(&self, i: usize, j: usize, z: f64) -> bool {
        at(&self.t, j * self.nx + i) <= z + 1e-9
    }
    fn cell(&self, i: usize, j: usize, di: i64, dj: i64) -> Option<usize> {
        let (a, b) = (i as i64 + di, j as i64 + dj);
        if a < 0 || b < 0 || a >= self.nx as i64 || b >= self.ny as i64 { None } else { Some(b as usize * self.nx + a as usize) }
    }
    /// `touch(i, j)`: the tip height at which the cutter at grid point (i, j) first touches the stock (`-inf` in air).
    pub fn touch(&self, i: usize, j: usize) -> f64 {
        let mut m = f64::NEG_INFINITY;
        for &(di, dj, h) in &self.off_touch {
            let Some(k) = self.cell(i, j, di, dj) else { continue };
            let v = at(&self.s, k) - h;
            if v > m {
                m = v;
            }
        }
        m
    }
    /// `needed(i, j, z, min, near)`: does the cutter at (i, j) with its tip at z have more than `min` of stock to cut somewhere?
    pub fn needed(&self, i: usize, j: usize, z: f64, min: f64, near: bool) -> bool {
        let list = if near { &self.off_near } else { &self.off_need };
        let want = js::max(1.0, js::min(ceil(list.len() as f64 * 0.6), js::round((min * 2.0 * self.r) / (self.g * self.g))));
        let mut n = 0.0;
        for &(di, dj, h) in list {
            let Some(k) = self.cell(i, j, di, dj) else { continue };
            if at(&self.s, k) - h > z + min {
                n += 1.0;
                if n >= want {
                    return true;
                }
            }
        }
        false
    }
    /// `stamp(i, j, z)`: lower the stock map under the cutter at (i, j), tip at z.
    pub fn stamp(&mut self, i: usize, j: usize, z: f64) {
        for q in 0..self.off.len() {
            let Some(&(di, dj, h)) = self.off.get(q) else { continue };
            let Some(k) = self.cell(i, j, di, dj) else { continue };
            if at(&self.s, k) > z + h {
                put(&mut self.s, k, z + h);
            }
        }
    }
    /// `stampPath(a, b, z)`: lower the stock map along a straight move that does not lie on the grid, from the true positions.
    pub fn stamp_path(&mut self, a: P2, b: P2, z: f64) {
        let r = ceil(self.r / self.g) as i64 + 1;
        let n = js::max(1.0, ceil(js::hypot2(b[0] - a[0], b[1] - a[1]) / (self.g * 0.75)));
        let mut k = 0.0;
        while k <= n {
            let x = a[0] + ((b[0] - a[0]) * k) / n;
            let y = a[1] + ((b[1] - a[1]) * k) / n;
            let (i0, j0) = (self.ix(x) as i64, self.iy(y) as i64);
            for j in js::max(0.0, (j0 - r) as f64) as i64..=js::min(self.ny as f64 - 1.0, (j0 + r) as f64) as i64 {
                for i in js::max(0.0, (i0 - r) as f64) as i64..=js::min(self.nx as f64 - 1.0, (i0 + r) as f64) as i64 {
                    let rho = js::hypot2(self.x(i as usize) - x, self.y(j as usize) - y);
                    if rho <= self.r {
                        let v = z + self.prof.h(rho);
                        let q = j as usize * self.nx + i as usize;
                        if at(&self.s, q) > v {
                            put(&mut self.s, q, v);
                        }
                    }
                }
            }
            k += 1.0;
        }
    }
    /// `stampLine(a, b, z)`: stamp along a straight move (2D) at z.
    pub fn stamp_line(&mut self, a: P2, b: P2, z: f64) {
        let n = js::max(1.0, ceil(js::hypot2(b[0] - a[0], b[1] - a[1]) / (self.g * 0.75)));
        let mut k = 0.0;
        while k <= n {
            let (i, j) = (self.ix(a[0] + ((b[0] - a[0]) * k) / n), self.iy(a[1] + ((b[1] - a[1]) * k) / n));
            self.stamp(i, j, z);
            k += 1.0;
        }
    }
    /// `clearLine(a, b, z)`: may the tool go straight from a to b (2D) at z?
    pub fn clear_line(&self, a: P2, b: P2, z: f64) -> bool {
        let n = js::max(1.0, ceil(js::hypot2(b[0] - a[0], b[1] - a[1]) / (self.g * 0.5)));
        let mut k = 0.0;
        while k <= n {
            if !self.allowed(self.ix(a[0] + ((b[0] - a[0]) * k) / n), self.iy(a[1] + ((b[1] - a[1]) * k) / n), z) {
                return false;
            }
            k += 1.0;
        }
        true
    }
    /// `outline(z)`: the level line T = z as polylines (the edge of where the tool may be at z).
    pub fn outline(&self, z: f64) -> Vec<Vec<P2>> {
        iso_lines2(&self.t, self.nx, self.ny, self.g, self.x0, self.y0, z + 1e-7)
    }
}
