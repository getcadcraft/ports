//! ifc-link.js (0.17.0): the plan geometry of an IFC level as linework: a mesh cut by a plane, a mesh's sharp edges seen from above,
//! segments chained into paths, straightened, and runs on one circle fitted as polyline arc segments; a single-swing door's leaf and arc.
//!
//! Not here: the IFC reader and its geometry (`ifc/model.js`, `ifc/geometry.js`), so `ifcLevels`, `ifcPlan`, `parents`, `kindTable` and
//! the lookups of `doorSwing` (the operation type, width and placement, given to [`door_swing`] as numbers) are not in this file.
//! Meshes are flat: `p` = x y z per vertex (world, mm), `idx` = three vertex numbers per triangle.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js;
use std::collections::HashMap;

/// segment ends this close are one point
pub const WELD_MM: f64 = 0.01;
/// smaller loops are slivers of a cut exactly at a face
pub const MIN_AREA_MM2: f64 = 1.0;
/// mm
pub const ARC_TOL: f64 = 0.05;

pub type Pt = [f64; 2];

fn at(p: &[f64], k: usize) -> f64 {
    p.get(k).copied().unwrap_or(f64::NAN)
}

/// `cutSegments(P, I, z, out)`: triangles of mesh `p` against the plane `z` -> segments `[ax, ay, bx, by, ...]` appended to `out`. A vertex
/// on the plane counts as above.
pub fn cut_segments(p: &[f64], idx: &[usize], z: f64, out: &mut Vec<f64>) {
    for t in idx.chunks_exact(3) {
        let v = [t[0] * 3, t[1] * 3, t[2] * 3];
        let above = [at(p, v[0] + 2) >= z, at(p, v[1] + 2) >= z, at(p, v[2] + 2) >= z];
        if above[0] == above[1] && above[1] == above[2] {
            continue;
        }
        let mut pts: Vec<f64> = Vec::new();
        for e in 0..3 {
            let (a, b) = (v[e], v[(e + 1) % 3]);
            if above[e] == above[(e + 1) % 3] {
                continue;
            }
            // the same edge gives the same point from both triangles
            let (lo, hi) = if above[e] { (b, a) } else { (a, b) };
            let s = (z - at(p, lo + 2)) / (at(p, hi + 2) - at(p, lo + 2));
            pts.push(at(p, lo) + (at(p, hi) - at(p, lo)) * s);
            pts.push(at(p, lo + 1) + (at(p, hi + 1) - at(p, lo + 1)) * s);
        }
        if pts.len() == 4 && js::hypot(pts[2] - pts[0], pts[3] - pts[1]) > 1e-6 {
            out.extend(pts);
        }
    }
}

/// `welder(tol)`: points merged within `tol`.
#[derive(Clone, Debug)]
pub struct Welder {
    tol: f64,
    grid: HashMap<(i64, i64), Vec<usize>>,
    pub pts: Vec<Pt>,
}
impl Welder {
    pub fn new(tol: f64) -> Self {
        Welder { tol, grid: HashMap::new(), pts: Vec::new() }
    }
    /// `add(x, y)` -> the index of the point.
    pub fn add(&mut self, x: f64, y: f64) -> usize {
        let (i, j) = ((x / self.tol).floor() as i64, (y / self.tol).floor() as i64);
        for a in i - 1..=i + 1 {
            for b in j - 1..=j + 1 {
                for &k in self.grid.get(&(a, b)).map_or(&[][..], Vec::as_slice) {
                    if (self.pts[k][0] - x).abs() <= self.tol && (self.pts[k][1] - y).abs() <= self.tol {
                        return k;
                    }
                }
            }
        }
        self.pts.push([x, y]);
        let k = self.pts.len() - 1;
        self.grid.entry((i, j)).or_default().push(k);
        k
    }
}

/// One chained path.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

/// `chain(segs, tol)`: segments joined end to end; equal segments once.
pub fn chain(segs: &[f64], tol: f64) -> Vec<Path> {
    struct Edge {
        a: usize,
        b: usize,
        used: bool,
    }
    let mut w = Welder::new(tol);
    let mut adj: Vec<Vec<usize>> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    for s in segs.chunks_exact(4) {
        let a = w.add(s[0], s[1]);
        let b = w.add(s[2], s[3]);
        let key = if a < b { (a, b) } else { (b, a) };
        if a == b || !seen.insert(key) {
            continue;
        }
        edges.push(Edge { a, b, used: false });
        let e = edges.len() - 1;
        let need = a.max(b) + 1;
        if adj.len() < need {
            adj.resize(need, Vec::new());
        }
        adj[a].push(e);
        adj[b].push(e);
    }
    let mut out = Vec::new();
    let mut walk = |start: usize, edges: &mut Vec<Edge>, adj: &[Vec<usize>], w: &Welder| {
        let mut path = vec![start];
        let mut cur = start;
        loop {
            let Some(&e) = adj[cur].iter().find(|&&k| !edges[k].used) else { break };
            edges[e].used = true;
            cur = if edges[e].a == cur { edges[e].b } else { edges[e].a };
            path.push(cur);
            if cur == start {
                break;
            }
        }
        if path.len() < 2 {
            return;
        }
        let closed = path.len() > 3 && path[path.len() - 1] == path[0];
        if closed {
            path.pop();
        }
        out.push(Path { pts: path.iter().map(|&k| w.pts[k]).collect(), closed });
    };
    // open paths from their ends
    for v in 0..adj.len() {
        if adj[v].len() % 2 == 1 {
            while adj[v].iter().any(|&k| !edges[k].used) {
                walk(v, &mut edges, &adj, &w);
            }
        }
    }
    for v in 0..adj.len() {
        while adj[v].iter().any(|&k| !edges[k].used) {
            walk(v, &mut edges, &adj, &w);
        }
    }
    out
}

/// `straighten(pts, closed, tol)`: drop points that lie on the straight line between their neighbors.
pub fn straighten(pts: &[Pt], closed: bool, tol: f64) -> Vec<Pt> {
    let mut p = pts.to_vec();
    let mut i = usize::from(!closed);
    let cut = usize::from(!closed);
    while i + cut < p.len() && p.len() > if closed { 3 } else { 2 } {
        let n = p.len();
        let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let len = js::hypot(dx, dy);
        let off = if len != 0.0 { ((b[0] - a[0]) * dy - (b[1] - a[1]) * dx).abs() / len } else { js::hypot(b[0] - a[0], b[1] - a[1]) };
        let between = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) >= 0.0;
        if off <= tol && between {
            p.remove(i);
        } else {
            i += 1;
        }
    }
    p
}

/// `area(pts)`: signed.
pub fn area(pts: &[Pt]) -> f64 {
    let Some(p0) = pts.first() else { return f64::NAN };
    let mut s = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        s += (a[0] - p0[0]) * (b[1] - p0[1]) - (b[0] - p0[0]) * (a[1] - p0[1]);
    }
    s / 2.0
}

/// `circle(a, b, c)`: `(x, y, r)` through three points, or None.
pub fn circle(a: Pt, b: Pt, c: Pt) -> Option<(f64, f64, f64)> {
    let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    if d.abs() < 1e-9 {
        return None;
    }
    let ux = (cy * (bx * bx + by * by) - by * (cx * cx + cy * cy)) / d;
    let uy = (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by)) / d;
    Some((a[0] + ux, a[1] + uy, js::hypot(ux, uy)))
}

/// `arcOver(p, i, j)`: `p[i..=j]` on one circle, turning one way in steps of at most 30 degrees -> the sweep.
pub fn arc_over(p: &[Pt], i: usize, j: usize) -> Option<f64> {
    use std::f64::consts::PI;
    let (c, mid) = (p.get(i)?, p.get((i + j) >> 1)?);
    let (cx, cy, r) = circle(*c, *mid, *p.get(j)?)?;
    if r > 1e7 || r.is_nan() {
        return None;
    }
    let mut sweep = 0.0;
    for k in i..=j {
        let q = p.get(k)?;
        if (js::hypot(q[0] - cx, q[1] - cy) - r).abs() > ARC_TOL {
            return None;
        }
        if k == j {
            break;
        }
        let n = p.get(k + 1)?;
        let mut d = (n[1] - cy).atan2(n[0] - cx) - (q[1] - cy).atan2(q[0] - cx);
        if d > PI {
            d -= 2.0 * PI;
        } else if d < -PI {
            d += 2.0 * PI;
        }
        if d.abs() > PI / 6.0 + 1e-6 || (sweep != 0.0 && d * sweep < 0.0) {
            return None;
        }
        sweep += d;
    }
    if sweep.abs() < 2.0 * PI - 1e-3 { Some(sweep) } else { None }
}

/// A polyline vertex `{ x, y, b }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanVertex {
    pub x: f64,
    pub y: f64,
    pub b: f64,
}

/// `fitArcs(pts, closed)`: a path -> polyline vertices: runs of at least 5 points on one circle become one arc segment (at most half a turn each).
pub fn fit_arcs(pts: &[Pt], closed: bool) -> Vec<PlanVertex> {
    use std::f64::consts::PI;
    if pts.is_empty() {
        return Vec::new();
    }
    let mut p: Vec<Pt> = pts.to_vec();
    if closed && p.len() >= 6 {
        // start at the sharpest corner, so an arc is not cut in two by where the loop happens to begin
        let n = p.len();
        let (mut best, mut turn) = (0usize, -1.0);
        for i in 0..n {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let mut d = ((c[1] - b[1]).atan2(c[0] - b[0]) - (b[1] - a[1]).atan2(b[0] - a[0])).abs();
            if d > PI {
                d = 2.0 * PI - d;
            }
            if d > turn + 1e-9 {
                turn = d;
                best = i;
            }
        }
        let mut q: Vec<Pt> = p[best..].to_vec();
        q.extend_from_slice(&p[..best]);
        q.push(p[best]);
        p = q;
    } else if closed {
        p.push(p[0]);
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < p.len() {
        let mut j = i + 4;
        let hit = if j < p.len() { arc_over(&p, i, j) } else { None };
        if let Some(mut h) = hit {
            while j + 1 < p.len() {
                let Some(more) = arc_over(&p, i, j + 1) else { break };
                if more.abs() > PI + 1e-6 {
                    break;
                }
                j += 1;
                h = more;
            }
            out.push(PlanVertex { x: p[i][0], y: p[i][1], b: (h / 4.0).tan() });
            i = j;
        } else {
            out.push(PlanVertex { x: p[i][0], y: p[i][1], b: 0.0 });
            i += 1;
        }
    }
    if !closed {
        let l = p[p.len() - 1];
        out.push(PlanVertex { x: l[0], y: l[1], b: 0.0 });
    }
    out
}

/// `edgesFromAbove(P, I, out)`: the sharp edges (over 30 degrees, and open ones) of a mesh seen from above -> segments appended to `out`.
pub fn edges_from_above(p: &[f64], idx: &[usize], out: &mut Vec<f64>) {
    struct E {
        x: usize,
        y: usize,
        n: [f64; 3],
        count: usize,
        sharp: bool,
    }
    let mut id: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut ats: Vec<usize> = Vec::new();
    let vid = |id: &mut HashMap<(i64, i64, i64), usize>, ats: &mut Vec<usize>, k: usize| -> usize {
        let key = (
            js::round(at(p, k * 3) * 100.0) as i64,
            js::round(at(p, k * 3 + 1) * 100.0) as i64,
            js::round(at(p, k * 3 + 2) * 100.0) as i64,
        );
        *id.entry(key).or_insert_with(|| {
            ats.push(k);
            ats.len() - 1
        })
    };
    let mut order: Vec<E> = Vec::new();
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    for t in idx.chunks_exact(3) {
        let v = [vid(&mut id, &mut ats, t[0]), vid(&mut id, &mut ats, t[1]), vid(&mut id, &mut ats, t[2])];
        let (a, b, c) = (ats[v[0]] * 3, ats[v[1]] * 3, ats[v[2]] * 3);
        let (ux, uy, uz) = (at(p, b) - at(p, a), at(p, b + 1) - at(p, a + 1), at(p, b + 2) - at(p, a + 2));
        let (wx, wy, wz) = (at(p, c) - at(p, a), at(p, c + 1) - at(p, a + 1), at(p, c + 2) - at(p, a + 2));
        let (mut nx, mut ny, mut nz) = (uy * wz - uz * wy, uz * wx - ux * wz, ux * wy - uy * wx);
        let l = (nx * nx + ny * ny + nz * nz).sqrt();
        if l == 0.0 || l.is_nan() {
            continue;
        }
        nx /= l;
        ny /= l;
        nz /= l;
        for e in 0..3 {
            let (x, y) = (v[e], v[(e + 1) % 3]);
            let key = if x < y { (x, y) } else { (y, x) };
            match edges.get(&key) {
                None => {
                    order.push(E { x, y, n: [nx, ny, nz], count: 1, sharp: false });
                    edges.insert(key, order.len() - 1);
                }
                Some(&h) => {
                    let had = &mut order[h];
                    had.count += 1;
                    if had.n[0] * nx + had.n[1] * ny + had.n[2] * nz < (std::f64::consts::PI / 6.0).cos() {
                        had.sharp = true;
                    }
                }
            }
        }
    }
    for e in &order {
        if e.count > 1 && !e.sharp {
            continue;
        }
        let (a, b) = (ats[e.x] * 3, ats[e.y] * 3);
        // vertical edges are seen end on
        if js::hypot(at(p, b) - at(p, a), at(p, b + 1) - at(p, a + 1)) > 0.5 {
            out.extend([at(p, a), at(p, a + 1), at(p, b), at(p, b + 1)]);
        }
    }
}

/// A door's leaf (a line from the hinge to the tip) and the arc it sweeps (counterclockwise from `a0` to `a1`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorSwing {
    pub hinge: Pt,
    pub tip: Pt,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
}

/// `doorSwing`'s geometry: a door whose operation type is `op` ('SINGLE_SWING_LEFT' or 'SINGLE_SWING_RIGHT'), `width` in file units and the
/// placement matrix `m` (16 numbers, column-major) -> its swing, else None. `mm` = the file's length unit in mm.
pub fn door_swing(op: &str, width: f64, m: &[f64; 16], mm: f64) -> Option<DoorSwing> {
    use std::f64::consts::PI;
    if op != "SINGLE_SWING_LEFT" && op != "SINGLE_SWING_RIGHT" {
        return None;
    }
    if !(width > 0.0) {
        return None;
    }
    let world = |x: f64, y: f64| -> Pt { [(m[0] * x + m[4] * y + m[12]) * mm, (m[1] * x + m[5] * y + m[13]) * mm] };
    let left = op == "SINGLE_SWING_LEFT";
    let h = if left { 0.0 } else { width };
    let hinge = world(h, 0.0);
    let tip = world(h, width);
    let shut = world(if left { width } else { 0.0 }, 0.0);
    let r = width * js::hypot(m[0], m[1]) * mm;
    let a = (shut[1] - hinge[1]).atan2(shut[0] - hinge[0]);
    let b = (tip[1] - hinge[1]).atan2(tip[0] - hinge[0]);
    let ccw = (shut[0] - hinge[0]) * (tip[1] - hinge[1]) - (shut[1] - hinge[1]) * (tip[0] - hinge[0]) > 0.0;
    let turn = |v: f64| (v + 2.0 * PI) % (2.0 * PI);
    Some(DoorSwing { hinge, tip, cx: hinge[0], cy: hinge[1], r, a0: turn(if ccw { a } else { b }), a1: turn(if ccw { b } else { a }) })
}
