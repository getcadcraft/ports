//! io/step/tess.js (0.17.0): triangles for the faces of a STEP B-rep: `edge_points` (each edge once, both faces use the same points),
//! `face_triangles` (loops mapped to the surface's (u, v), joined into one polygon with holes, ear clipping, then Delaunay
//! refinement where the surface curves away), `earcut` and the helpers the JavaScript keeps private (`adaptive`, `bridged`, `clip`,
//! `entersAt`, `crossO`, `turnAt`, `segCross`, `loopUV`, `seamPts`, `poleV`, `fullDomain`, `refine`, `quad`, `flips`, `incircle`,
//! `gridSteps`, `densify`, `spansTurn`).
//!
//! A JavaScript exception inside a face (an undefined read) is `None` from [`face_triangles`]: the face fails, as the reader's
//! try / catch makes it.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use cc_m3d::js::{hypot2, hypot3, max, min, round, sort_by, truthy};
use cc_m3d::jsmath::JsMath;

use crate::step_geom::{CKind, Curve, P3, SKind, Surface, TAU, add, cross, dot, len, mul, sub, wrap_near};

pub const MAX_ANGLE: f64 = std::f64::consts::PI / 24.0;
/// Walls (cylinders, cones, extruded and revolved faces): the flips run until they settle.
pub const WALL_FLIP_ROUNDS: usize = 600;
type P2 = [f64; 2];
type Tri = [usize; 3];

fn is_wall(k: SKind) -> bool {
    matches!(k, SKind::Cylinder | SKind::Cone | SKind::Extrusion | SKind::Revolution)
}

// ---- edges ------------------------------------------------------------------------------------------------------------

/// `edgePoints(curve, a, b, sameSense, tol)`: points from vertex a to vertex b along the curve (a and b exact).
pub fn edge_points(curve: &Curve, a: P3, b: P3, same_sense: bool, tol: f64) -> Vec<P3> {
    match &curve.kind {
        CKind::Line { .. } => return vec![a, b],
        CKind::Polyline { pts } => {
            let t0 = curve.project(a);
            let t1 = curve.project(b);
            let mut out = vec![a];
            if same_sense {
                let mut i = t0.floor() + 1.0;
                while i < t1 - 1e-9 {
                    if let Some(p) = pts.get(i as usize) {
                        out.push(*p);
                    }
                    i += 1.0;
                }
            } else {
                let mut i = t0.ceil() - 1.0;
                while i > t1 + 1e-9 {
                    if i >= 0.0 {
                        if let Some(p) = pts.get(i as usize) {
                            out.push(*p);
                        }
                    }
                    i -= 1.0;
                }
            }
            out.push(b);
            return out;
        }
        _ => {}
    }
    let p = curve.period;
    let mut t0 = curve.project(a);
    let mut t1 = curve.project(b);
    let same = len(sub(a, b)) <= tol * 1e-3;
    if same && !truthy(p) && curve.range.is_some() {
        let r = curve.range.unwrap_or([0.0, 0.0]);
        (t0, t1) = if same_sense { (r[0], r[1]) } else { (r[1], r[0]) };
    } else if truthy(p) {
        if same_sense {
            let mut d = ((t1 - t0) % p + p) % p;
            if same || d < 1e-12 {
                d = if same { p } else { d };
            }
            t1 = t0 + d;
        } else {
            let mut d = ((t0 - t1) % p + p) % p;
            if same || d < 1e-12 {
                d = if same { p } else { d };
            }
            t1 = t0 - d;
        }
    }
    let ts = adaptive(curve, t0, t1, tol);
    let mut out: Vec<P3> = ts.iter().map(|&t| curve.at(t)).collect();
    if out.is_empty() {
        out.push(a);
    }
    out[0] = a;
    let l = out.len();
    out[l - 1] = b;
    out
}

/// Parameters from t0 to t1: circles and ellipses evenly by angle and chord; others split until the middle is near the chord.
pub fn adaptive(curve: &Curve, t0: f64, t1: f64, tol: f64) -> Vec<f64> {
    if let CKind::Circle { .. } | CKind::Ellipse { .. } = curve.kind {
        let r = match curve.kind {
            CKind::Circle { r, .. } => r,
            _ => len(sub(curve.at(0.0), curve.at(std::f64::consts::PI))) / 2.0,
        };
        let step = min(MAX_ANGLE, if r > tol { 2.0 * max(-1.0, 1.0 - tol / r).jacos() } else { MAX_ANGLE });
        let n = max(1.0, ((t1 - t0).abs() / step).ceil());
        if !n.is_finite() {
            return Vec::new();
        }
        let n = n.min(4_000_000.0) as usize;
        return (0..=n).map(|i| t0 + (t1 - t0) * i as f64 / n as f64).collect();
    }
    let base = 8usize;
    let mut ts: Vec<f64> = (0..=base).map(|i| t0 + (t1 - t0) * i as f64 / base as f64).collect();
    for _ in 0..12 {
        let mut next = vec![ts[0]];
        let mut split = false;
        for i in 1..ts.len() {
            let (a, b) = (ts[i - 1], ts[i]);
            let m = (a + b) / 2.0;
            let (pa, pb, pm) = (curve.at(a), curve.at(b), curve.at(m));
            let dev = len(sub(pm, mul(add(pa, pb), 0.5)));
            let (da, db) = (sub(pm, pa), sub(pb, pm));
            let (la, lb) = (len(da), len(db));
            let turn = if la > 0.0 && lb > 0.0 { max(-1.0, min(1.0, dot(da, db) / (la * lb))).jacos() } else { 0.0 };
            if (dev > tol || turn > MAX_ANGLE) && (b - a).abs() > 1e-9 * (t1 - t0).abs() {
                next.push(m);
                split = true;
            }
            next.push(b);
        }
        ts = next;
        if !split || ts.len() > 4096 {
            break;
        }
    }
    ts
}

// ---- polygons in the plane --------------------------------------------------------------------------------------------

fn area2(p: &[P2], idx: &[usize]) -> f64 {
    let mut s = 0.0;
    for i in 0..idx.len() {
        let a = p[idx[i]];
        let b = p[idx[(i + 1) % idx.len()]];
        s += a[0] * b[1] - b[0] * a[1];
    }
    s
}
/// `crossO(o, a, b)`.
pub fn cross_o(o: P2, a: P2, b: P2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}
/// The turn at b: +1 left (convex in a counter-clockwise ring), −1 right, 0 straight within rounding.
pub fn turn_at(a: P2, b: P2, c: P2) -> i32 {
    let x = cross_o(a, b, c);
    let s = hypot2(b[0] - a[0], b[1] - a[1]) * hypot2(c[0] - b[0], c[1] - b[1]);
    if x > 1e-9 * s {
        1
    } else if x < -1e-9 * s {
        -1
    } else {
        0
    }
}
/// `segCross(p1, p2, p3, p4)`.
pub fn seg_cross(p1: P2, p2: P2, p3: P2, p4: P2) -> bool {
    let d1 = cross_o(p3, p4, p1);
    let d2 = cross_o(p3, p4, p2);
    let d3 = cross_o(p1, p2, p3);
    let d4 = cross_o(p1, p2, p4);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Holes joined to the outer ring by bridges, then ear clipping. `p`: points; `outer`: indices CCW; `holes`: index lists CW.
pub fn earcut(p: &[P2], outer: &[usize], holes: &[Vec<usize>]) -> Vec<Tri> {
    let tris = bridged(p, outer, holes, false);
    if holes.is_empty() {
        return tris;
    }
    let mut whole = area2(p, outer);
    for h in holes {
        whole += area2(p, h);
    }
    let off = |t: &[Tri]| {
        let mut s = 0.0;
        for x in t {
            s += area2(p, x);
        }
        (s - whole).abs()
    };
    let was = off(&tris);
    if was <= 1e-6 * whole.abs() {
        return tris;
    }
    let again = bridged(p, outer, holes, true);
    if off(&again) < was { again } else { tris }
}

/// Does the bridge from the ring's point k to m leave that point on the inside (left) of the ring?
pub fn enters_at(p: &[P2], ring: &[usize], k: usize, m: P2) -> bool {
    let n = ring.len();
    let a = p[ring[(k + n - 1) % n]];
    let b = p[ring[k]];
    let c = p[ring[(k + 1) % n]];
    if cross_o(a, b, c) > 0.0 { cross_o(a, b, m) > 0.0 && cross_o(b, c, m) > 0.0 } else { cross_o(a, b, m) > 0.0 || cross_o(b, c, m) > 0.0 }
}

fn bridged(p: &[P2], outer: &[usize], holes: &[Vec<usize>], strict: bool) -> Vec<Tri> {
    let mut ring: Vec<usize> = outer.to_vec();
    let mut hs: Vec<Vec<usize>> = holes.to_vec();
    let mx = |h: &Vec<usize>| h.iter().fold(f64::NEG_INFINITY, |a, &i| max(a, p[i][0]));
    sort_by(&mut hs, |a, b| mx(b) - mx(a));
    for hh in 0..hs.len() {
        let h = hs[hh].clone();
        let mut hi = 0usize;
        for k in 1..h.len() {
            if p[h[k]][0] > p[h[hi]][0] {
                hi = k;
            }
        }
        let m = p[h[hi]];
        let mut best: i64 = -1;
        let n_r = ring.len();
        let dist: Vec<f64> = ring.iter().map(|&i| (p[i][0] - m[0]).powi(2) + (p[i][1] - m[1]).powi(2)).collect();
        let mut order: Vec<usize> = (0..n_r).collect();
        sort_by(&mut order, |&a, &b| {
            let d = dist[a] - dist[b];
            if truthy(d) { d } else { a as f64 - b as f64 }
        });
        let waiting: Vec<&Vec<usize>> = if strict {
            hs.iter().enumerate().filter(|(oi, o)| *oi != hh && !ring.contains(&o[0])).map(|(_, o)| o).collect()
        } else {
            Vec::new()
        };
        let mut t = 0;
        while t < n_r && best < 0 {
            let k = order[t];
            t += 1;
            let q = p[ring[k]];
            if strict && !enters_at(p, &ring, k, m) {
                continue;
            }
            let (x0, x1) = (min(m[0], q[0]), max(m[0], q[0]));
            let (y0, y1) = (min(m[1], q[1]), max(m[1], q[1]));
            let apart =
                |a: P2, b: P2| (a[0] < x0 && b[0] < x0) || (a[0] > x1 && b[0] > x1) || (a[1] < y0 && b[1] < y0) || (a[1] > y1 && b[1] > y1);
            let mut blocked = false;
            for o in &waiting {
                for e in 0..o.len() {
                    if blocked {
                        break;
                    }
                    let (a, b) = (p[o[e]], p[o[(e + 1) % o.len()]]);
                    if !apart(a, b) && seg_cross(m, q, a, b) {
                        blocked = true;
                    }
                }
                if blocked {
                    break;
                }
            }
            let mut e = 0;
            while e < n_r && !blocked {
                let (a, b) = (ring[e], ring[(e + 1) % n_r]);
                e += 1;
                if a == ring[k] || b == ring[k] {
                    continue;
                }
                if !apart(p[a], p[b]) && seg_cross(m, q, p[a], p[b]) {
                    blocked = true;
                }
            }
            let mut e = 0;
            while e < h.len() && !blocked {
                let (a, b) = (h[e], h[(e + 1) % h.len()]);
                e += 1;
                if a == h[hi] || b == h[hi] {
                    continue;
                }
                if !apart(p[a], p[b]) && seg_cross(m, q, p[a], p[b]) {
                    blocked = true;
                }
            }
            if !blocked {
                best = k as i64;
            }
        }
        if best < 0 {
            best = 0;
        }
        let best = best as usize;
        let mut hole: Vec<usize> = h[hi..].to_vec();
        hole.extend_from_slice(&h[..hi]);
        hole.push(h[hi]);
        let mut nr: Vec<usize> = ring[..=best].to_vec();
        nr.extend(hole);
        nr.extend_from_slice(&ring[best..]);
        ring = nr;
    }
    clip(p, &ring)
}

fn clip(p: &[P2], ring: &[usize]) -> Vec<Tri> {
    let mut tris: Vec<Tri> = Vec::new();
    let mut live: Vec<usize> = ring.to_vec();
    let mut guard = 0usize;
    while live.len() > 3 && {
        let g = guard;
        guard += 1;
        g < 50 * ring.len() + 1000
    } {
        let mut cut: i64 = -1;
        let n = live.len();
        for i in 0..n {
            let (ia, ib, ic) = (live[(i + n - 1) % n], live[i], live[(i + 1) % n]);
            let (a, b, c) = (p[ia], p[ib], p[ic]);
            if turn_at(a, b, c) <= 0 {
                continue;
            }
            let mut inside = false;
            let pad = 1e-6 * ((a[0] - b[0]).abs() + (b[0] - c[0]).abs() + (a[1] - b[1]).abs() + (b[1] - c[1]).abs());
            let bx0 = min(min(a[0], b[0]), c[0]) - pad;
            let bx1 = max(max(a[0], b[0]), c[0]) + pad;
            let by0 = min(min(a[1], b[1]), c[1]) - pad;
            let by1 = max(max(a[1], b[1]), c[1]) + pad;
            let mut k = 0;
            while k < n && !inside {
                let j = live[k];
                let q = p[j];
                let kk = k;
                k += 1;
                if q[0] < bx0 || q[0] > bx1 || q[1] < by0 || q[1] > by1 {
                    continue;
                }
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if (q[0] == a[0] && q[1] == a[1]) || (q[0] == b[0] && q[1] == b[1]) || (q[0] == c[0] && q[1] == c[1]) {
                    continue;
                }
                let (o1, o2, o3) = (turn_at(a, b, q), turn_at(b, c, q), turn_at(c, a, q));
                if o1 < 0 || o2 < 0 || o3 < 0 {
                    continue;
                }
                if o1 > 0 && o2 > 0 && o3 > 0 {
                    inside = true;
                    break;
                }
                let pr = p[live[(kk + n - 1) % n]];
                let nx = p[live[(kk + 1) % n]];
                if turn_at(pr, q, nx) <= 0 {
                    inside = true;
                }
            }
            if !inside {
                cut = i as i64;
                break;
            }
        }
        if cut < 0 {
            let (mut bi, mut bv) = (-1i64, 0.0f64);
            for i in 0..n {
                let (x, y, z) = (p[live[(i + n - 1) % n]], p[live[i]], p[live[(i + 1) % n]]);
                if turn_at(x, y, z) <= 0 {
                    continue;
                }
                let v = cross_o(x, y, z);
                if v > bv {
                    bv = v;
                    bi = i as i64;
                }
            }
            if bi < 0 {
                break;
            }
            cut = bi;
        }
        let cut = cut as usize;
        tris.push([live[(cut + n - 1) % n], live[cut], live[(cut + 1) % n]]);
        live.remove(cut);
    }
    if live.len() == 3 && turn_at(p[live[0]], p[live[1]], p[live[2]]) > 0 {
        tris.push([live[0], live[1], live[2]]);
    }
    tris
}

// ---- faces ----------------------------------------------------------------------------------------------------------------

/// A loop of a face: its points (closed, no repeat), whether it is the outer bound, `dir` (±1: the loop as the face's normal
/// sees it) and `seam2` (where an edge's second use starts, −1 for none).
#[derive(Clone, Debug)]
pub struct Loop {
    pub pts: Vec<P3>,
    pub outer: bool,
    pub dir: f64,
    pub seam2: i64,
}

/// What a face is made of: its points, triangles and notes (catalog keys).
#[derive(Clone, Debug, Default)]
pub struct FaceOut {
    pub pos: Vec<P3>,
    pub tris: Vec<Tri>,
    pub notes: Vec<&'static str>,
}

/// The options of `faceTriangles`.
#[derive(Clone, Copy, Debug)]
pub struct FaceOpts {
    pub same_sense: bool,
    pub tol: f64,
    pub max_points: usize,
    /// `None`: 600 for walls, else 12
    pub flip_rounds: Option<usize>,
}

impl Default for FaceOpts {
    fn default() -> Self {
        FaceOpts { same_sense: true, tol: 0.01, max_points: 200_000, flip_rounds: None }
    }
}

struct LoopUv {
    uv: Vec<P2>,
    p3: Vec<Option<P3>>,
    wrap_u: f64,
    wrap_v: f64,
    outer: bool,
    dir: f64,
    seam2: i64,
    synthetic: bool,
    w: f64,
}

/// The loop in the surface's (u, v): projected, periodic directions unwrapped, a pole split into two points.
fn loop_uv(s: &Surface, pts: &[P3], seam2: i64) -> Option<(Vec<P2>, Vec<P3>, f64, f64)> {
    let n = pts.len();
    let ni = n as i64;
    let mut uv: Vec<P2> = Vec::with_capacity(n);
    let mut sing: Vec<bool> = Vec::with_capacity(n);
    let mut hint: Option<P2> = None;
    for p in pts {
        let sg = s.singular(*p);
        let q = s.project(*p, hint);
        uv.push(q);
        sing.push(sg);
        hint = if sg { None } else { Some(q) };
    }
    let mut s0 = 0usize;
    if let Some(k) = sing.iter().position(|&x| x) {
        if k > 0 {
            let mut q = k;
            while q < k + n && sing[q % n] {
                q += 1;
            }
            if q < k + n {
                s0 = q % n;
            }
        }
    }
    for t in 1..n {
        let i = (s0 + t) % n;
        let mut back = 1usize;
        while back <= t && sing[(i + n - back) % n] {
            back += 1;
        }
        if back > t {
            continue;
        }
        let j = (i + n - back) % n;
        if truthy(s.period_u) && !sing[i] {
            uv[i][0] = wrap_near(uv[i][0], uv[j][0], s.period_u);
        }
        if truthy(s.period_v) {
            uv[i][1] = wrap_near(uv[i][1], uv[j][1], s.period_v);
        }
    }
    let any_sing = sing.iter().any(|&x| x);
    if seam2 >= 0 {
        let s2 = seam2 as usize;
        for (k, pp) in [(0usize, s.period_u), (1usize, s.period_v)] {
            if !truthy(pp) {
                continue;
            }
            if any_sing {
                let mut apart = false;
                let twin = |a: usize, b: usize, uv: &Vec<P2>| {
                    a < n
                        && b < n
                        && !sing[a]
                        && !sing[b]
                        && hypot3(pts[a][0] - pts[b][0], pts[a][1] - pts[b][1], pts[a][2] - pts[b][2]) < 1e-9
                        && ((uv[a][k] - uv[b][k]).abs() - pp).abs() < 1e-6 * pp
                };
                let sg2 = s2 < n && sing[s2];
                if !sg2 {
                    let mut j = 0;
                    while j < s2 && !apart {
                        if twin(j, s2, &uv) {
                            apart = true;
                        }
                        j += 1;
                    }
                }
                if !apart && k == 0 && s0 > 0 {
                    'o: for a in 0..n {
                        for b in a + 1..n {
                            if twin(a, b, &uv) {
                                apart = true;
                                break 'o;
                            }
                        }
                    }
                }
                if apart {
                    continue;
                }
            }
            let mut tot = 0.0;
            for i in 0..n {
                let a = uv[i][k];
                let b = uv[(i + 1) % n][k];
                tot += wrap_near(b, a, pp) - a;
            }
            let turn = round(tot / pp);
            if truthy(turn) {
                for q in uv.iter_mut().skip(s2) {
                    q[k] -= turn * pp;
                }
            }
        }
    }
    if seam2 < 0 && truthy(s.period_u) && any_sing {
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for i in 0..n {
            if sing[i] {
                continue;
            }
            if runs.is_empty() || i == 0 || sing[i - 1] {
                runs.push(Vec::new());
            }
            if let Some(l) = runs.last_mut() {
                l.push(i);
            }
        }
        let flat = |r: &Vec<usize>| {
            let us: Vec<f64> = r.iter().map(|&i| uv[i][0]).collect();
            let mx = us.iter().fold(f64::NEG_INFINITY, |a, &x| max(a, x));
            let mn = us.iter().fold(f64::INFINITY, |a, &x| min(a, x));
            mx - mn < 1e-6 * s.period_u
        };
        let mean = |r: &Vec<usize>| r.iter().fold(0.0, |a, &i| a + uv[i][0]) / r.len() as f64;
        if runs.len() == 2 && runs.iter().all(|r| r.len() >= 2 && flat(r)) && (mean(&runs[0]) - mean(&runs[1])).abs() < 1e-6 * s.period_u {
            for &i in &runs[1] {
                uv[i][0] += s.period_u;
            }
        }
    }
    let mut out_uv: Vec<P2> = Vec::new();
    let mut out3: Vec<P3> = Vec::new();
    for i in 0..n {
        if !sing[i] {
            out_uv.push(uv[i]);
            out3.push(pts[i]);
            continue;
        }
        let ii = i as i64;
        let mut a = ii - 1;
        while a >= -ni && sing[((a + ni) % ni) as usize] {
            a -= 1;
        }
        let mut b = ii + 1;
        while b < 2 * ni && sing[(b % ni) as usize] {
            b += 1;
        }
        let ia = (a + ni) % ni;
        if ia < 0 {
            return None;
        }
        let ua = uv[ia as usize][0];
        let ub = uv[(b % ni) as usize][0];
        if (ub - ua).abs() > 1e-9 {
            out_uv.push([ua, uv[i][1]]);
            out_uv.push([ub, uv[i][1]]);
            out3.push(pts[i]);
            out3.push(pts[i]);
        } else {
            out_uv.push([ua, uv[i][1]]);
            out3.push(pts[i]);
        }
    }
    let turns = |k: usize, pp: f64| -> f64 {
        if !truthy(pp) || out_uv.len() < 2 {
            return 0.0;
        }
        let first = out_uv[0][k];
        let last = out_uv[out_uv.len() - 1][k];
        round((wrap_near(first, last, pp) - first) / pp)
    };
    let (wu, wv) = (turns(0, s.period_u), turns(1, s.period_v));
    Some((out_uv, out3, wu, wv))
}

struct Ring {
    idx: Vec<usize>,
    outer: bool,
    synthetic: bool,
    joined: bool,
}

/// All the points of a face: (u, v), the scaled copy, the exact 3-D position where the boundary gives one.
struct Pts {
    uvs: Vec<P2>,
    m: Vec<P2>,
    p3s: Vec<Option<P3>>,
}

impl Pts {
    fn add(&mut self, uv: P2, p: Option<P3>) -> usize {
        self.uvs.push([uv[0], uv[1]]);
        self.m.push([0.0, 0.0]);
        self.p3s.push(p);
        self.uvs.len() - 1
    }
}

fn sw(swap: bool, q: P2) -> P2 {
    if swap { [q[1], q[0]] } else { q }
}

/// `faceTriangles(S, loops, opts)`.
pub fn face_triangles(surf: &Surface, loops: &[Loop], o: FaceOpts) -> Option<FaceOut> {
    let tol = o.tol;
    let flip_rounds = o.flip_rounds.unwrap_or(if is_wall(surf.kind) { WALL_FLIP_ROUNDS } else { 12 });
    let same_sense = if surf.swapped { !o.same_sense } else { o.same_sense };
    let mut notes: Vec<&'static str> = Vec::new();
    let mut ps = Pts { uvs: Vec::new(), m: Vec::new(), p3s: Vec::new() };
    let mut ls: Vec<LoopUv> = Vec::new();
    for l in loops.iter().filter(|l| l.pts.len() >= 2) {
        let (uv, p3, wu, wv) = loop_uv(surf, &l.pts, l.seam2)?;
        ls.push(LoopUv {
            uv,
            p3: p3.into_iter().map(Some).collect(),
            wrap_u: wu,
            wrap_v: wv,
            outer: l.outer,
            dir: l.dir,
            seam2: l.seam2,
            synthetic: false,
            w: 0.0,
        });
    }
    let mut surf_c: Cow<Surface> = Cow::Borrowed(surf);
    if surf.kind == SKind::Cone && surf.scale[0] <= 1e-6 {
        let mut r = 0.0f64;
        for l in &ls {
            for q in &l.uv {
                r = max(r, (surf.big_r + q[1] * surf.k).abs());
            }
        }
        if r > surf.scale[0] {
            let mut c = surf.clone();
            c.scale = [r, surf.scale[1]];
            surf_c = Cow::Owned(c);
        }
    }
    let s: &Surface = &surf_c;
    if ls.is_empty() {
        let Some(dom) = full_domain(s) else {
            return Some(FaceOut { pos: Vec::new(), tris: Vec::new(), notes: vec!["step.face_unbounded"] });
        };
        let mut dense: Vec<P2> = Vec::new();
        for i in 0..4 {
            let (a, b) = (dom[i], dom[(i + 1) % 4]);
            dense.push(a);
            dense.extend(seam_pts(s, a, b, tol, false, (a[1] - b[1]).abs() < 1e-12 && s.kind != SKind::Bspline));
        }
        let n = dense.len();
        ls.push(LoopUv {
            uv: dense,
            p3: vec![None; n],
            wrap_u: 0.0,
            wrap_v: 0.0,
            outer: true,
            dir: 1.0,
            seam2: -1,
            synthetic: true,
            w: 0.0,
        });
    }
    let wraps_u = ls.iter().filter(|l| truthy(l.wrap_u)).count();
    let wraps_v = ls.iter().filter(|l| truthy(l.wrap_v) && !truthy(l.wrap_u)).count();
    let swap = wraps_u == 0 && wraps_v > 0;
    let pu = if swap { s.period_v } else { s.period_u };
    for l in ls.iter_mut() {
        l.uv = l.uv.iter().map(|&q| sw(swap, q)).collect();
        l.w = if swap { l.wrap_v } else { l.wrap_u };
    }
    let mut rings: Vec<Ring> = Vec::new();
    for l in ls.iter().filter(|l| !truthy(l.w)) {
        let idx: Vec<usize> = l.uv.iter().enumerate().map(|(i, &q)| ps.add(q, l.p3[i])).collect();
        rings.push(Ring { idx, outer: l.outer, synthetic: l.synthetic, joined: false });
    }
    let wrapping: Vec<&LoopUv> = ls.iter().filter(|l| truthy(l.w)).collect();
    if !wrapping.is_empty() {
        if wrapping.len() > 2 {
            notes.push("step.face_many_wraps");
        }
        let a = wrapping[0];
        let b = wrapping.get(1).copied();
        let a_idx: Vec<usize> = a.uv.iter().enumerate().map(|(i, &q)| ps.add(q, a.p3[i])).collect();
        let u0 = a.uv[0][0];
        let da = cc_m3d::js::sign(a.w);
        let a_end = ps.add([u0 + da * pu, a.uv[0][1]], a.p3[0]);
        let ring: Option<Vec<usize>>;
        if let Some(b) = b {
            let mut k = 0usize;
            let mut bd = f64::INFINITY;
            for (i, q) in b.uv.iter().enumerate() {
                let d = (wrap_near(q[0], u0, pu) - u0).abs();
                if d < bd {
                    bd = d;
                    k = i;
                }
            }
            let mut bu: Vec<P2> = b.uv[k..].iter().chain(b.uv[..k].iter()).copied().collect();
            let mut b3: Vec<Option<P3>> = b.p3[k..].iter().chain(b.p3[..k].iter()).copied().collect();
            if cc_m3d::js::sign(b.w) == da {
                bu[1..].reverse();
                b3[1..].reverse();
            }
            let start = wrap_near(bu[0][0], u0 + da * pu, pu);
            let shift = start - bu[0][0];
            let mut b_u: Vec<P2> = vec![[start, bu[0][1]]];
            for i in 1..bu.len() {
                b_u.push([wrap_near(bu[i][0] + shift, b_u[i - 1][0], pu), bu[i][1]]);
            }
            let pv = if swap { s.period_u } else { s.period_v };
            if truthy(pv) && cc_m3d::js::sign(b.w) == -da {
                let side = da
                    * (if truthy(a.dir) { a.dir } else { 1.0 })
                    * (if same_sense { 1.0 } else { -1.0 })
                    * (if swap { -1.0 } else { 1.0 });
                let mut d = (((b_u[0][1] - a.uv[0][1]) * side) % pv + pv) % pv;
                if d < 1e-9 * pv || d > (1.0 - 1e-9) * pv {
                    d = pv;
                }
                let mv = a.uv[0][1] + side * d - b_u[0][1];
                if truthy(mv) {
                    for q in b_u.iter_mut() {
                        q[1] += mv;
                    }
                }
            }
            b_u.push([b_u[0][0] - da * pu, b_u[0][1]]);
            b3.push(b3[0]);
            let b_idx: Vec<usize> = b_u.iter().enumerate().map(|(i, &q)| ps.add(q, b3[i])).collect();
            let mut r: Vec<usize> = a_idx.clone();
            r.push(a_end);
            let (f1, t1) = (ps.uvs[a_end], ps.uvs[b_idx[0]]);
            for q in seam_pts(s, f1, t1, tol, swap, false) {
                r.push(ps.add(q, None));
            }
            r.extend(&b_idx);
            let (f2, t2) = (ps.uvs[b_idx[b_idx.len() - 1]], ps.uvs[a_idx[0]]);
            for q in seam_pts(s, f2, t2, tol, swap, false) {
                r.push(ps.add(q, None));
            }
            ring = Some(r);
        } else {
            let side =
                if da * (if truthy(a.dir) { a.dir } else { 1.0 }) * (if same_sense { 1.0 } else { -1.0 }) > 0.0 { 1.0 } else { -1.0 };
            match pole_v(s, swap, side) {
                None => {
                    notes.push("step.face_open_wrap");
                    ring = None;
                }
                Some(pole) => {
                    let p1 = ps.add([u0 + da * pu, pole], None);
                    let p2 = ps.add([u0, pole], None);
                    let mut r: Vec<usize> = a_idx.clone();
                    r.push(a_end);
                    let (f, t) = (ps.uvs[a_end], ps.uvs[p1]);
                    for q in seam_pts(s, f, t, tol, swap, false) {
                        r.push(ps.add(q, None));
                    }
                    r.push(p1);
                    let (f, t) = (ps.uvs[p1], ps.uvs[p2]);
                    for q in seam_pts(s, f, t, tol, swap, true) {
                        r.push(ps.add(q, None));
                    }
                    r.push(p2);
                    let (f, t) = (ps.uvs[p2], ps.uvs[a_idx[0]]);
                    for q in seam_pts(s, f, t, tol, swap, false) {
                        r.push(ps.add(q, None));
                    }
                    ring = Some(r);
                }
            }
        }
        if let Some(r) = ring {
            rings.push(Ring { idx: r, outer: true, synthetic: false, joined: true });
        }
        if b.is_some() && ls.iter().filter(|l| !truthy(l.w)).any(|l| l.outer) {
            notes.push("step.face_outer_and_wraps");
        }
    }
    if rings.is_empty() {
        return Some(FaceOut { pos: Vec::new(), tris: Vec::new(), notes });
    }
    if (s.kind == SKind::Sphere || s.kind == SKind::Torus)
        && wrapping.is_empty()
        && !swap
        && rings.iter().all(|r| !r.synthetic)
        && ls.iter().all(|l| !(l.seam2 >= 0) && !spans_turn(s, &l.uv))
    {
        let sgn = if same_sense { 1.0 } else { -1.0 };
        let raw = |r: &Ring, ps: &Pts| {
            let mut a = 0.0;
            for i in 0..r.idx.len() {
                let p = ps.uvs[r.idx[i]];
                let q = ps.uvs[r.idx[(i + 1) % r.idx.len()]];
                a += p[0] * q[1] - q[0] * p[1];
            }
            a / 2.0
        };
        if rings.iter().all(|r| raw(r, &ps) * sgn < 0.0) {
            if let Some(dom) = full_domain(s) {
                let mut dense: Vec<P2> = Vec::new();
                for i in 0..4 {
                    let (a, b) = (dom[i], dom[(i + 1) % 4]);
                    dense.push(a);
                    dense.extend(seam_pts(s, a, b, tol, false, (a[1] - b[1]).abs() < 1e-12));
                }
                for r in rings.iter_mut() {
                    r.outer = false;
                }
                let idx: Vec<usize> = dense.iter().map(|&q| ps.add(q, None)).collect();
                rings.push(Ring { idx, outer: true, synthetic: true, joined: true });
            }
        }
    }
    let (su, sv) = if swap { (s.scale[1], s.scale[0]) } else { (s.scale[0], s.scale[1]) };
    for i in 0..ps.uvs.len() {
        ps.m[i] = [ps.uvs[i][0] * su, ps.uvs[i][1] * sv];
    }
    let outer_i = rings.iter().position(|r| r.joined).or_else(|| rings.iter().position(|r| r.outer)).unwrap_or_else(|| {
        let mut a = 0usize;
        for b in 1..rings.len() {
            a = if area2(&ps.m, &rings[a].idx).abs() >= area2(&ps.m, &rings[b].idx).abs() { a } else { b };
        }
        a
    });
    if truthy(pu) {
        let ou: Vec<f64> = rings[outer_i].idx.iter().map(|&i| ps.uvs[i][0]).collect();
        let oc = (ou.iter().fold(f64::INFINITY, |a, &x| min(a, x)) + ou.iter().fold(f64::NEG_INFINITY, |a, &x| max(a, x))) / 2.0;
        for (hi, h) in rings.iter().enumerate() {
            if hi == outer_i {
                continue;
            }
            let hu: Vec<f64> = h.idx.iter().map(|&i| ps.uvs[i][0]).collect();
            let hc = (hu.iter().fold(f64::INFINITY, |a, &x| min(a, x)) + hu.iter().fold(f64::NEG_INFINITY, |a, &x| max(a, x))) / 2.0;
            let k = round((oc - hc) / pu);
            if truthy(k) {
                for &i in &h.idx {
                    ps.uvs[i][0] += k * pu;
                    ps.m[i][0] = ps.uvs[i][0] * su;
                }
            }
        }
    }
    if area2(&ps.m, &rings[outer_i].idx) < 0.0 {
        rings[outer_i].idx.reverse();
    }
    for (hi, h) in rings.iter_mut().enumerate() {
        if hi != outer_i && area2(&ps.m, &h.idx) > 0.0 {
            h.idx.reverse();
        }
    }
    let holes: Vec<Vec<usize>> = rings.iter().enumerate().filter(|(i, _)| *i != outer_i).map(|(_, h)| h.idx.clone()).collect();
    let mut tris = earcut(&ps.m, &rings[outer_i].idx, &holes);
    if !s.flat {
        let mut all: Vec<Vec<usize>> = vec![rings[outer_i].idx.clone()];
        all.extend(holes.iter().cloned());
        let cx = Cx { tol, su, sv, swap, max_points: o.max_points, flip_rounds };
        tris = densify(s, &mut ps, tris, &all, &cx, &mut notes);
        tris = refine(s, &mut ps, tris, &cx, &mut notes);
    }
    let pos: Vec<P3> = (0..ps.uvs.len()).map(|i| ps.p3s[i].unwrap_or_else(|| at_sw(s, swap, ps.uvs[i]))).collect();
    let want = |q: P2| {
        let [u, v] = sw(swap, q);
        let h = 1e-5;
        let su_ = sub(s.at(u + h, v), s.at(u - h, v));
        let sv_ = sub(s.at(u, v + h), s.at(u, v - h));
        mul(cross(su_, sv_), if same_sense { 1.0 } else { -1.0 })
    };
    let mut vote = 0i32;
    let mut k = 0;
    while k < tris.len() && vote.abs() < 8 {
        let [a, b, c] = tris[k];
        k += 1;
        let n = cross(sub(pos[b], pos[a]), sub(pos[c], pos[a]));
        if len(n) < 1e-12 {
            continue;
        }
        let cq = [(ps.uvs[a][0] + ps.uvs[b][0] + ps.uvs[c][0]) / 3.0, (ps.uvs[a][1] + ps.uvs[b][1] + ps.uvs[c][1]) / 3.0];
        let d = dot(n, want(cq));
        if d > 0.0 {
            vote += 1;
        } else if d < 0.0 {
            vote -= 1;
        }
    }
    if vote < 0 {
        tris = tris.into_iter().map(|[a, b, c]| [a, c, b]).collect();
    }
    if !s.flat && !tris.is_empty() {
        let step = (tris.len() / 64).max(1);
        let mut worst = 0.0f64;
        let mut k = 0;
        while k < tris.len() {
            let [a, b, c] = tris[k];
            let cen = [
                (pos[a][0] + pos[b][0] + pos[c][0]) / 3.0,
                (pos[a][1] + pos[b][1] + pos[c][1]) / 3.0,
                (pos[a][2] + pos[b][2] + pos[c][2]) / 3.0,
            ];
            let cq = [(ps.uvs[a][0] + ps.uvs[b][0] + ps.uvs[c][0]) / 3.0, (ps.uvs[a][1] + ps.uvs[b][1] + ps.uvs[c][1]) / 3.0];
            worst = max(worst, len(sub(at_sw(s, swap, cq), cen)));
            k += step;
        }
        if worst > 25.0 * tol {
            notes.push("step.face_coarse");
        }
    }
    Some(FaceOut { pos, tris, notes })
}

fn at_sw(s: &Surface, swap: bool, q: P2) -> P3 {
    let [u, v] = sw(swap, q);
    s.at(u, v)
}

/// Points strictly between two (u, v) points, on a straight line in (u, v), dense enough for the surface.
pub fn seam_pts(s: &Surface, a: P2, b: P2, tol: f64, swap: bool, along_pole: bool) -> Vec<P2> {
    let n = if along_pole {
        max(1.0, ((b[0] - a[0]).abs() / MAX_ANGLE).ceil())
    } else {
        max(1.0, (len(sub(at_sw(s, swap, a), at_sw(s, swap, b))) / max(tol * 40.0, 1e-9)).ceil())
    };
    let mut out = Vec::new();
    let lim = min(n, 512.0);
    let mut i = 1.0;
    while i < lim {
        out.push([a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n]);
        i += 1.0;
    }
    out
}

/// The pole's v (in the possibly swapped coordinates) on the side `side` (+1 = larger v), or `None` where the surface has none.
pub fn pole_v(s: &Surface, swap: bool, side: f64) -> Option<f64> {
    if swap {
        return None;
    }
    match s.kind {
        SKind::Sphere => Some(if side > 0.0 { std::f64::consts::PI / 2.0 } else { -std::f64::consts::PI / 2.0 }),
        SKind::Cone => {
            let probe = |v: f64| len(sub(s.at(0.0, v), s.at(std::f64::consts::PI, v)));
            let r = probe(0.0) / 2.0;
            let k = probe(1.0) / 2.0 - r;
            if !(k.abs() > 1e-12) {
                return None;
            }
            let va = -r / k;
            if (va > 0.0) == (side > 0.0) { Some(va) } else { None }
        }
        _ => None,
    }
}

/// `fullDomain(S)`: the surface's whole (u, v) rectangle, for the closed kinds.
pub fn full_domain(s: &Surface) -> Option<[P2; 4]> {
    let h = std::f64::consts::PI / 2.0;
    match s.kind {
        SKind::Sphere => Some([[0.0, -h], [TAU, -h], [TAU, h], [0.0, h]]),
        SKind::Torus => Some([[0.0, 0.0], [TAU, 0.0], [TAU, TAU], [0.0, TAU]]),
        SKind::Bspline => {
            let (ru, rv) = (s.ru?, s.rv?);
            Some([[ru[0], rv[0]], [ru[1], rv[0]], [ru[1], rv[1]], [ru[0], rv[1]]])
        }
        _ => None,
    }
}

/// Does the loop reach a whole turn of a periodic direction?
pub fn spans_turn(s: &Surface, uv: &[P2]) -> bool {
    for (k, p) in [(0usize, s.period_u), (1usize, s.period_v)] {
        if !truthy(p) {
            continue;
        }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for q in uv {
            if q[k] < lo {
                lo = q[k];
            }
            if q[k] > hi {
                hi = q[k];
            }
        }
        if hi - lo >= p * (1.0 - 1e-6) {
            return true;
        }
    }
    false
}

struct Cx {
    tol: f64,
    su: f64,
    sv: f64,
    swap: bool,
    max_points: usize,
    flip_rounds: usize,
}

fn key(a: usize, b: usize) -> u64 {
    if a < b { a as u64 * 1_048_576 + b as u64 } else { b as u64 * 1_048_576 + a as u64 }
}

/// A map that iterates in insertion order (a JavaScript `Map`).
struct Omap<T> {
    idx: HashMap<u64, usize>,
    items: Vec<(u64, T)>,
}
impl<T> Omap<T> {
    fn new() -> Self {
        Omap { idx: HashMap::new(), items: Vec::new() }
    }
    fn entry(&mut self, k: u64, f: impl FnOnce() -> T) -> &mut T {
        let i = match self.idx.get(&k) {
            Some(&i) => i,
            None => {
                self.items.push((k, f()));
                self.idx.insert(k, self.items.len() - 1);
                self.items.len() - 1
            }
        };
        &mut self.items[i].1
    }
}

fn refine(s: &Surface, ps: &mut Pts, tris0: Vec<Tri>, cx: &Cx, notes: &mut Vec<&'static str>) -> Vec<Tri> {
    let mut cache: HashMap<usize, P3> = HashMap::new();
    let swap = cx.swap;
    let mut boundary: HashSet<u64> = HashSet::new();
    {
        let mut count: HashMap<u64, usize> = HashMap::new();
        for t in &tris0 {
            for k in 0..3 {
                *count.entry(key(t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        for (e, c) in count {
            if c == 1 {
                boundary.insert(e);
            }
        }
    }
    let mut t_now = tris0;
    flips(&ps.m, &mut t_now, &boundary, cx.flip_rounds);
    for _pass in 0..3 {
        let mut edge_t: Omap<Vec<usize>> = Omap::new();
        for (ti, t) in t_now.iter().enumerate() {
            for k in 0..3 {
                edge_t.entry(key(t[k], t[(k + 1) % 3]), Vec::new).push(ti);
            }
        }
        let mut want: Vec<u64> = Vec::new();
        let mut want_set: HashSet<u64> = HashSet::new();
        let mut add_want = |e: u64, want: &mut Vec<u64>| {
            if want_set.insert(e) {
                want.push(e);
            }
        };
        let at = |ps: &Pts, cache: &mut HashMap<usize, P3>, i: usize| -> P3 {
            if let Some(p) = cache.get(&i) {
                return *p;
            }
            let p = ps.p3s[i].unwrap_or_else(|| at_sw(s, swap, ps.uvs[i]));
            cache.insert(i, p);
            p
        };
        for (e, l) in &edge_t.items {
            if boundary.contains(e) || l.len() != 2 {
                continue;
            }
            let (a, b) = ((e / 1_048_576) as usize, (e % 1_048_576) as usize);
            let m = [(ps.uvs[a][0] + ps.uvs[b][0]) / 2.0, (ps.uvs[a][1] + ps.uvs[b][1]) / 2.0];
            let dev = len(sub(at_sw(s, swap, m), mul(add(at(ps, &mut cache, a), at(ps, &mut cache, b)), 0.5)));
            if dev > cx.tol {
                add_want(*e, &mut want);
            }
        }
        for t in &t_now {
            let c =
                [(ps.uvs[t[0]][0] + ps.uvs[t[1]][0] + ps.uvs[t[2]][0]) / 3.0, (ps.uvs[t[0]][1] + ps.uvs[t[1]][1] + ps.uvs[t[2]][1]) / 3.0];
            let pc = at_sw(s, swap, c);
            let (pa, pb, pd) = (at(ps, &mut cache, t[0]), at(ps, &mut cache, t[1]), at(ps, &mut cache, t[2]));
            let n = cross(sub(pb, pa), sub(pd, pa));
            let ln = len(n);
            if !(ln > 0.0) {
                continue;
            }
            if dot(sub(pc, pa), n).abs() / ln <= cx.tol {
                continue;
            }
            let (mut best, mut bl) = (None, -1.0);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let e = key(a, b);
                if boundary.contains(&e) {
                    continue;
                }
                let l = hypot2(ps.m[a][0] - ps.m[b][0], ps.m[a][1] - ps.m[b][1]);
                if l > bl {
                    bl = l;
                    best = Some(e);
                }
            }
            if let Some(e) = best {
                add_want(e, &mut want);
            }
        }
        if want.is_empty() {
            break;
        }
        if ps.uvs.len() + want.len() > cx.max_points {
            notes.push("step.face_points_cap");
            break;
        }
        let mut mids: HashMap<u64, usize> = HashMap::new();
        for &e in &want {
            let (a, b) = ((e / 1_048_576) as usize, (e % 1_048_576) as usize);
            let m = [(ps.uvs[a][0] + ps.uvs[b][0]) / 2.0, (ps.uvs[a][1] + ps.uvs[b][1]) / 2.0];
            let i = ps.add(m, None);
            ps.m[i] = [m[0] * cx.su, m[1] * cx.sv];
            mids.insert(e, i);
        }
        let mut next: Vec<Tri> = Vec::new();
        for t in &t_now {
            let m: [Option<usize>; 3] = [0, 1, 2].map(|k| mids.get(&key(t[k], t[(k + 1) % 3])).copied());
            let n = m.iter().filter(|x| x.is_some()).count();
            if n == 0 {
                next.push(*t);
                continue;
            }
            let [a, b, c] = *t;
            let [mab, mbc, mca] = m;
            if n == 3 {
                let (mab, mbc, mca) = (mab.unwrap_or(0), mbc.unwrap_or(0), mca.unwrap_or(0));
                next.push([a, mab, mca]);
                next.push([mab, b, mbc]);
                next.push([mca, mbc, c]);
                next.push([mab, mbc, mca]);
                continue;
            }
            if n == 1 {
                if let Some(mab) = mab {
                    next.push([a, mab, c]);
                    next.push([mab, b, c]);
                } else if let Some(mbc) = mbc {
                    next.push([a, b, mbc]);
                    next.push([a, mbc, c]);
                } else if let Some(mca) = mca {
                    next.push([a, b, mca]);
                    next.push([mca, b, c]);
                }
                continue;
            }
            match (mab, mbc, mca) {
                (None, Some(mbc), Some(mca)) => {
                    next.push([mbc, c, mca]);
                    next.extend(quad(&ps.m, a, b, mbc, mca));
                }
                (Some(mab), None, Some(mca)) => {
                    next.push([a, mab, mca]);
                    next.extend(quad(&ps.m, mab, b, c, mca));
                }
                (Some(mab), Some(mbc), None) => {
                    next.push([mab, b, mbc]);
                    next.extend(quad(&ps.m, a, mab, mbc, c));
                }
                _ => {}
            }
        }
        t_now = next;
        flips(&ps.m, &mut t_now, &boundary, 4);
    }
    t_now
}

/// `quad(M, a, b, c, d)`: a b c d CCW: two triangles on the shorter diagonal.
pub fn quad(m: &[P2], a: usize, b: usize, c: usize, d: usize) -> [Tri; 2] {
    let ac = hypot2(m[a][0] - m[c][0], m[a][1] - m[c][1]);
    let bd = hypot2(m[b][0] - m[d][0], m[b][1] - m[d][1]);
    if ac <= bd { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] }
}

/// Lawson flips toward Delaunay in the scaled (u, v), inside edges only.
pub fn flips(m: &[P2], t: &mut [Tri], boundary: &HashSet<u64>, rounds: usize) {
    for _ in 0..rounds {
        let mut edge_t: Omap<Vec<(usize, usize)>> = Omap::new();
        for (ti, tr) in t.iter().enumerate() {
            for k in 0..3 {
                edge_t.entry(key(tr[k], tr[(k + 1) % 3]), Vec::new).push((ti, k));
            }
        }
        let mut changed = 0;
        let mut dead: HashSet<usize> = HashSet::new();
        for (e, l) in &edge_t.items {
            if boundary.contains(e) || l.len() != 2 {
                continue;
            }
            let ((t1, k1), (t2, k2)) = (l[0], l[1]);
            if dead.contains(&t1) || dead.contains(&t2) {
                continue;
            }
            let (ta, tb) = (t[t1], t[t2]);
            let (a, b, c) = (ta[k1], ta[(k1 + 1) % 3], ta[(k1 + 2) % 3]);
            let d = tb[(k2 + 2) % 3];
            if tb[k2] != b || tb[(k2 + 1) % 3] != a {
                continue;
            }
            let in_c = incircle(m[a], m[b], m[c], m[d]);
            if in_c <= 1e-12 {
                continue;
            }
            if cross_o(m[c], m[a], m[d]) <= 0.0 || cross_o(m[d], m[b], m[c]) <= 0.0 {
                continue;
            }
            t[t1] = [c, a, d];
            t[t2] = [d, b, c];
            dead.insert(t1);
            dead.insert(t2);
            changed += 1;
        }
        if changed == 0 {
            break;
        }
    }
}

/// `incircle(a, b, c, d)`.
pub fn incircle(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let (adx, ady, bdx, bdy, cdx, cdy) = (a[0] - d[0], a[1] - d[1], b[0] - d[0], b[1] - d[1], c[0] - d[0], c[1] - d[1]);
    (adx * adx + ady * ady) * (bdx * cdy - cdx * bdy) - (bdx * bdx + bdy * bdy) * (adx * cdy - cdx * ady)
        + (cdx * cdx + cdy * cdy) * (adx * bdy - bdx * ady)
}

/// `angleStep(r, tol)`.
pub fn angle_step(r: f64, tol: f64) -> f64 {
    min(MAX_ANGLE, if r > tol { 2.0 * max(-1.0, 1.0 - tol / r).jacos() } else { MAX_ANGLE })
}

enum Steps {
    None,
    AutoU,
    Grid(f64, f64),
}

/// Grid steps (du, dv) in parameter units for the surface, or none where the boundary alone is enough.
fn grid_steps(s: &Surface, tol: f64, swap: bool) -> Steps {
    let (du, dv);
    match s.kind {
        SKind::Cylinder => {
            du = angle_step(s.r, tol);
            dv = 4.0 * s.r * du;
        }
        SKind::Cone => {
            du = angle_step(s.scale[0], tol);
            dv = 4.0 * s.scale[0] * du / s.scale[1];
        }
        SKind::Sphere => {
            du = angle_step(s.r, tol);
            dv = du;
        }
        SKind::Torus => {
            du = angle_step(s.scale[0], tol);
            dv = angle_step(s.scale[1], tol);
        }
        SKind::Revolution => {
            du = angle_step(s.scale[0], tol);
            dv = max(s.scale[0] * du, (8.0 * tol * s.scale[0]).sqrt()) / s.scale[1];
        }
        SKind::Extrusion => return if swap { Steps::None } else { Steps::AutoU },
        SKind::Bspline | SKind::Offset => {
            let (nu, nv) = s.net().map_or((8.0, 8.0), |(a, b)| (a as f64, b as f64));
            du = s.ru.map_or(1.0, |r| r[1] - r[0]) / max(4.0, 3.0 * nu);
            dv = s.rv.map_or(1.0, |r| r[1] - r[0]) / max(4.0, 3.0 * nv);
        }
        SKind::Plane => return Steps::None,
    }
    if swap { Steps::Grid(dv, du) } else { Steps::Grid(du, dv) }
}

fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

fn densify(s: &Surface, ps: &mut Pts, tris: Vec<Tri>, rings: &[Vec<usize>], cx: &Cx, notes: &mut Vec<&'static str>) -> Vec<Tri> {
    let (su, sv, swap, tol, max_points) = (cx.su, cx.sv, cx.swap, cx.tol, cx.max_points);
    let st = match grid_steps(s, tol, swap) {
        Steps::AutoU => {
            let mut gaps: Vec<f64> = Vec::new();
            for r in rings {
                for k in 0..r.len() {
                    let d = (ps.uvs[r[(k + 1) % r.len()]][0] - ps.uvs[r[k]][0]).abs();
                    if d > 1e-12 {
                        gaps.push(d);
                    }
                }
            }
            sort_by(&mut gaps, |x, y| x - y);
            let du = if gaps.is_empty() { 0.0 } else { gaps[gaps.len() / 4] };
            if du > 0.0 { Some((du, 4.0 * du * su / sv)) } else { None }
        }
        Steps::Grid(a, b) => Some((a, b)),
        Steps::None => None,
    };
    let Some((du, dv)) = st else { return tris };
    if !(du > 0.0) || !(dv > 0.0) {
        return tris;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for r in rings {
        for &i in r {
            lo = [min(lo[0], ps.uvs[i][0]), min(lo[1], ps.uvs[i][1])];
            hi = [max(hi[0], ps.uvs[i][0]), max(hi[1], ps.uvs[i][1])];
        }
    }
    let nu = ((hi[0] - lo[0]) / du).ceil();
    let nv = ((hi[1] - lo[1]) / dv).ceil();
    if nu * nv > max_points as f64 {
        notes.push("step.face_points_cap");
        return tris;
    }
    if nu < 2.0 && nv < 2.0 {
        return tris;
    }
    let gap = 0.35 * min(du * su, dv * sv);
    let cell = max(gap, 1e-12);
    let mut hash: HashMap<i32, Vec<(P2, P2)>> = HashMap::new();
    let hk = |x: f64, y: f64| -> i32 { to_int32((x / cell).floor() * 73_856_093.0) ^ to_int32((y / cell).floor() * 19_349_663.0) };
    for r in rings {
        for k in 0..r.len() {
            let a = ps.m[r[k]];
            let b = ps.m[r[(k + 1) % r.len()]];
            let n = max(1.0, (hypot2(b[0] - a[0], b[1] - a[1]) / cell).ceil());
            let mut j = 0.0;
            while j <= n {
                let x = a[0] + (b[0] - a[0]) * j / n;
                let y = a[1] + (b[1] - a[1]) * j / n;
                hash.entry(hk(x, y)).or_default().push((a, b));
                j += 1.0;
            }
        }
    }
    let near_boundary = |x: f64, y: f64| -> bool {
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(l) = hash.get(&hk(x + f64::from(dx) * cell, y + f64::from(dy) * cell)) else { continue };
                for (a, b) in l {
                    let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                    let l2 = ex * ex + ey * ey;
                    let mut t = if l2 > 0.0 { ((x - a[0]) * ex + (y - a[1]) * ey) / l2 } else { 0.0 };
                    t = max(0.0, min(1.0, t));
                    if hypot2(a[0] + ex * t - x, a[1] + ey * t - y) < gap {
                        return true;
                    }
                }
            }
        }
        false
    };
    let mut fixed: HashSet<u64> = HashSet::new();
    {
        let mut count: HashMap<u64, usize> = HashMap::new();
        for t in &tris {
            for k in 0..3 {
                *count.entry(key(t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        for (e, c) in count {
            if c == 1 {
                fixed.insert(e);
            }
        }
    }
    let mut tt: Vec<Tri> = tris;
    flips(&ps.m, &mut tt, &fixed, cx.flip_rounds);
    let mut nb: Vec<[i64; 3]> = vec![[-1; 3]; tt.len()];
    {
        let mut half: HashMap<u64, (usize, usize)> = HashMap::new();
        for (ti, t) in tt.iter().enumerate() {
            for k in 0..3 {
                half.insert(t[k] as u64 * 1_048_576 + t[(k + 1) % 3] as u64, (ti, k));
            }
        }
        for (ti, t) in tt.iter().enumerate() {
            for k in 0..3 {
                if let Some(o) = half.get(&(t[(k + 1) % 3] as u64 * 1_048_576 + t[k] as u64)) {
                    nb[ti][k] = o.0 as i64;
                }
            }
        }
    }
    let mut last = 0usize;
    let mut added = 0usize;
    let mut j = 1.0;
    while j < nv {
        let v = lo[1] + (hi[1] - lo[1]) * j / nv;
        j += 1.0;
        let mut row_len = 0.0;
        {
            let mut prev = at_sw(s, swap, [lo[0], v]);
            for k in 1..=16 {
                let q = at_sw(s, swap, [lo[0] + (hi[0] - lo[0]) * f64::from(k) / 16.0, v]);
                row_len += hypot3(q[0] - prev[0], q[1] - prev[1], q[2] - prev[2]);
                prev = q;
            }
        }
        let n = round(row_len / max(du * su, 1e-12));
        if n < 2.0 {
            continue;
        }
        let mut i = 1.0;
        while i < n {
            let u = lo[0] + (hi[0] - lo[0]) * i / n;
            i += 1.0;
            let p = [u * su, v * sv];
            if near_boundary(p[0], p[1]) {
                continue;
            }
            // locate
            let orient =
                |m: &[P2], a: usize, b: usize, p: P2| (m[b][0] - m[a][0]) * (p[1] - m[a][1]) - (m[b][1] - m[a][1]) * (p[0] - m[a][0]);
            let mut t = last.min(tt.len().saturating_sub(1)) as i64;
            let mut found: i64 = -1;
            let mut steps = 0usize;
            while steps < 4 * tt.len() + 10 {
                steps += 1;
                let tri = tt[t as usize];
                let mut moved = false;
                let mut out = false;
                for k in 0..3 {
                    if orient(&ps.m, tri[k], tri[(k + 1) % 3], p) < 0.0 {
                        let nbr = nb[t as usize][k];
                        if nbr < 0 || fixed.contains(&key(tri[k], tri[(k + 1) % 3])) {
                            out = true;
                        } else {
                            t = nbr;
                            moved = true;
                        }
                        break;
                    }
                }
                if out {
                    break;
                }
                if !moved {
                    found = t;
                    break;
                }
            }
            if found < 0 {
                continue;
            }
            let t = found as usize;
            let [a, b, c] = tt[t];
            if orient(&ps.m, a, b, p).abs() < 1e-14 || orient(&ps.m, b, c, p).abs() < 1e-14 || orient(&ps.m, c, a, p).abs() < 1e-14 {
                continue;
            }
            let q = ps.add([u, v], None);
            ps.m[q] = p;
            if ps.uvs.len() > max_points {
                notes.push("step.face_points_cap");
                return tt;
            }
            let [nab, nbc, nca] = nb[t];
            let (t1, t2) = (tt.len(), tt.len() + 1);
            tt[t] = [a, b, q];
            tt.push([b, c, q]);
            tt.push([c, a, q]);
            nb[t] = [nab, t1 as i64, t2 as i64];
            nb.push([nbc, t2 as i64, t as i64]);
            nb.push([nca, t as i64, t1 as i64]);
            fix_nb(&mut nb, nbc, t, t1);
            fix_nb(&mut nb, nca, t, t2);
            legalize(&ps.m, &mut tt, &mut nb, &fixed, vec![(t, 0), (t1, 0), (t2, 0)]);
            last = t;
            added += 1;
        }
    }
    let _ = added;
    tt
}

fn fix_nb(nb: &mut [[i64; 3]], x: i64, from: usize, to: usize) {
    if x >= 0 {
        if let Some(j) = nb[x as usize].iter().position(|&y| y == from as i64) {
            nb[x as usize][j] = to as i64;
        }
    }
}

fn legalize(m: &[P2], tt: &mut [Tri], nb: &mut [[i64; 3]], fixed: &HashSet<u64>, mut stack: Vec<(usize, usize)>) {
    let mut guard = 0;
    while !stack.is_empty() && {
        let g = guard;
        guard += 1;
        g < 100_000
    } {
        let Some((t, k)) = stack.pop() else { break };
        let o = nb[t][k];
        if o < 0 {
            continue;
        }
        let o = o as usize;
        let (a, b, c) = (tt[t][k], tt[t][(k + 1) % 3], tt[t][(k + 2) % 3]);
        if fixed.contains(&key(a, b)) {
            continue;
        }
        let Some(ko) = nb[o].iter().position(|&y| y == t as i64) else { continue };
        let d = tt[o][(ko + 2) % 3];
        if incircle(m[a], m[b], m[c], m[d]) <= 1e-18 {
            continue;
        }
        let n_ad = nb[o][(ko + 1) % 3];
        let n_db = nb[o][(ko + 2) % 3];
        let n_bc = nb[t][(k + 1) % 3];
        let n_ca = nb[t][(k + 2) % 3];
        tt[t] = [c, a, d];
        tt[o] = [d, b, c];
        nb[t] = [n_ca, n_ad, o as i64];
        nb[o] = [n_db, n_bc, t as i64];
        fix_nb(nb, n_ad, o, t);
        fix_nb(nb, n_bc, t, o);
        stack.push((t, 1));
        stack.push((o, 0));
    }
}
