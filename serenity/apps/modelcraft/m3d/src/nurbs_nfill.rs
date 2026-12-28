//! nurbs/nfill.js — cc-nurbs (MW.1538): fill a hole bounded by five to eight edges with untrimmed four-sided patches that meet
//! each neighbour in position, tangent or curvature, measured afterwards. Ported from `modelcraft-v0.17.0/app/nurbs/nfill.js`
//! (shipped unchanged by ModelCraft and PartCraft): `order_ring`, `fill_hole` and their helpers.
//!
//! Each of the N edges is cut at its middle (by length). From the N middles a seam runs to one middle point M, so the hole becomes
//! N four-sided patches, one at each corner of the ring. All patches are solved TOGETHER as one least-squares problem (fairness,
//! tangent and curvature to the neighbours, one normal field along each seam); the seam normals are read from the solved patches
//! and held more firmly round by round. Every outer edge and seam is then measured on the exact surfaces.

use std::collections::HashMap;

use crate::js;
use crate::nurbs_basis as ba;
use crate::nurbs_continuity::Tol;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as f;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// Fewest edges of a ring.
pub const MIN_EDGES: usize = 5;
/// Most edges of a ring.
pub const MAX_EDGES: usize = 8;
/// How far apart two edge ends may be and still be one corner of the ring (mm).
pub const CLOSE: f64 = 0.01;
const MIN_TURN: f64 = 3.0;
const DEGREE: usize = 7;
const LEVELS: [usize; 3] = [1, 2, 4];
const SIDE: usize = 24;
const CHECK: usize = 33;
const W_TAN: f64 = 3000.0;
const W_CURV: f64 = 4.0;
const W_SEAM: [f64; 10] = [3.0, 3.0, 10.0, 30.0, 100.0, 300.0, 1000.0, 3000.0, 10000.0, 10000.0];
const AXES: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const DEG: f64 = 180.0 / std::f64::consts::PI;
const MATCH: [&str; 3] = ["position", "tangent", "curvature"];

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
fn e(code: &'static str) -> Fail {
    Fail::new(code)
}
/// `+x.toPrecision(n)`.
fn to_precision(x: f64, n: usize) -> f64 {
    format!("{:.*e}", n - 1, x).parse::<f64>().unwrap_or(x)
}

/// One edge of the ring given to [`fill_hole`].
#[derive(Clone, Debug)]
pub struct FillEdge {
    pub curve: Curve,
    /// The surface the fill must meet along this edge, if any.
    pub neighbor: Option<Surface>,
    /// `position`, `tangent` or `curvature` (default: `tangent` with a neighbour, else `position`).
    pub matching: Option<String>,
}

/// One entry of the ring order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub i: usize,
    pub flip: bool,
}

/// `orderRing(curves, tol)`: the curves of one closed ring, in order. Three and four edges belong to the four-sided patch.
pub fn order_ring(curves: &[Curve], tol: f64) -> Result<Vec<Order>, Fail> {
    let n = curves.len();
    if n == 3 || n == 4 {
        return Err(Fail::with("nurbs.err.fill_use_patch", vec![("n", FailVar::Num(n as f64))]));
    }
    if !(MIN_EDGES..=MAX_EDGES).contains(&n) {
        return Err(Fail::with(
            "nurbs.err.fill_count",
            vec![("n", FailVar::Num(n as f64)), ("min", FailVar::Num(MIN_EDGES as f64)), ("max", FailVar::Num(MAX_EDGES as f64))],
        ));
    }
    let ends: Vec<(P3, P3)> = curves.iter().map(c::ends_of).collect();
    let mut used = vec![false; n];
    let mut out = vec![Order { i: 0, flip: false }];
    used[0] = true;
    let mut tail = ends[0].1;
    while out.len() < n {
        let mut hit: Option<(usize, bool, f64)> = None;
        for i in 0..n {
            if used[i] {
                continue;
            }
            let (a, b) = (dist(tail, ends[i].0), dist(tail, ends[i].1));
            let d = f64::min(a, b);
            if hit.is_none_or(|h| d < h.2) {
                hit = Some((i, b < a, d));
            }
        }
        let Some((i, flip, d)) = hit else { break };
        if d > tol {
            return Err(Fail::with("nurbs.err.fill_open", vec![("gap", FailVar::Num(to_precision(d, 3))), ("tol", FailVar::Num(tol))]));
        }
        used[i] = true;
        out.push(Order { i, flip });
        tail = if flip { ends[i].0 } else { ends[i].1 };
    }
    let close = dist(tail, ends[0].0);
    if close > tol {
        return Err(Fail::with("nurbs.err.fill_open", vec![("gap", FailVar::Num(to_precision(close, 3))), ("tol", FailVar::Num(tol))]));
    }
    Ok(out)
}

struct Near {
    uv: (f64, f64),
    n: P3,
    d: f64,
}

fn near(nb: &Surface, p: P3, hint: Option<(f64, f64)>) -> Near {
    let mut r = s::closest_point(nb, p, hint);
    if hint.is_some() && r.3 > CLOSE / 2.0 {
        r = s::closest_point(nb, p, None);
    }
    Near { uv: (r.0, r.1), n: s::normal(nb, r.0, r.1), d: r.3 }
}

fn patch_of(knots: &[f64], g0: Vec<Vec<P3>>) -> Surface {
    Surface { deg_u: DEGREE, deg_v: DEGREE, knots_u: knots.to_vec(), knots_v: knots.to_vec(), cvs: g0, w: None }
}

struct Basis {
    at: usize,
    d: Vec<Vec<f64>>,
}

fn basis(knots: &[f64], n: usize, t: f64) -> Basis {
    let span = ba::find_span(n - 1, DEGREE, t, knots);
    Basis { at: span - DEGREE, d: ba::ders_basis_funs(span, t, DEGREE, 3, knots) }
}

/// The least-squares system: unknown points numbered from 0, fixed ones as `-1 - index`.
struct System<'a> {
    size: usize,
    m: Vec<f64>,
    r: Vec<f64>,
    fixed: &'a [P3],
}

impl<'a> System<'a> {
    fn new(free: usize, fixed: &'a [P3]) -> System<'a> {
        let size = free * 3;
        System { size, m: vec![0.0; size * size], r: vec![0.0; size], fixed }
    }

    /// Equations sum coef * (P . dir) = rhs, fixed points moved to the right side.
    fn add(&mut self, terms: &[(i64, f64)], dir: P3, rhs: f64, w: f64) {
        let mut vars: Vec<usize> = Vec::new();
        let mut cf: Vec<f64> = Vec::new();
        let mut r = rhs * w;
        for (id, cc) in terms {
            if *cc == 0.0 {
                continue;
            }
            if *id < 0 {
                let p = self.fixed[(-1 - *id) as usize];
                r -= cc * w * dot(p, dir);
                continue;
            }
            for k in 0..3 {
                if dir[k] != 0.0 {
                    vars.push(*id as usize * 3 + k);
                    cf.push(cc * w * dir[k]);
                }
            }
        }
        for a in 0..vars.len() {
            self.r[vars[a]] += cf[a] * r;
            let row = vars[a] * self.size;
            for b in 0..vars.len() {
                if vars[b] <= vars[a] {
                    self.m[row + vars[b]] += cf[a] * cf[b];
                }
            }
        }
    }

    /// A scalar quadratic form (the fairness), the same for x, y and z.
    fn add_form(&mut self, ids: &[i64], q: &[f64]) {
        let n = ids.len();
        for a in 0..n {
            let ia = ids[a];
            if ia < 0 {
                continue;
            }
            for b in 0..n {
                let qq = q[a * n + b];
                if qq == 0.0 {
                    continue;
                }
                let ib = ids[b];
                if ib < 0 {
                    let p = self.fixed[(-1 - ib) as usize];
                    for k in 0..3 {
                        self.r[ia as usize * 3 + k] -= qq * p[k];
                    }
                } else if ib <= ia {
                    for k in 0..3 {
                        self.m[(ia as usize * 3 + k) * self.size + ib as usize * 3 + k] += qq;
                    }
                }
            }
        }
    }

    /// Cholesky on the envelope; `None` when the matrix is not positive definite.
    fn solve(mut self) -> Option<Vec<f64>> {
        let size = self.size;
        let m = &mut self.m;
        let r = &mut self.r;
        for i in 0..size {
            m[i * size + i] += 1e-10;
        }
        let mut first = vec![0usize; size];
        for i in 0..size {
            let mut k = 0;
            while k < i && m[i * size + k] == 0.0 {
                k += 1;
            }
            first[i] = k;
        }
        for i in 0..size {
            let ir = i * size;
            for j in first[i]..=i {
                let jr = j * size;
                let mut s0 = m[ir + j];
                for k in usize::max(first[i], first[j])..j {
                    s0 -= m[ir + k] * m[jr + k];
                }
                if j < i {
                    m[ir + j] = s0 / m[jr + j];
                } else if s0 > 0.0 {
                    m[ir + i] = s0.sqrt();
                } else {
                    return None;
                }
            }
        }
        for i in 0..size {
            let mut s0 = r[i];
            for k in first[i]..i {
                s0 -= m[i * size + k] * r[k];
            }
            r[i] = s0 / m[i * size + i];
        }
        for i in (0..size).rev() {
            r[i] /= m[i * size + i];
            for k in first[i]..i {
                r[k] -= m[i * size + k] * r[i];
            }
        }
        Some(self.r)
    }
}

const ENERGY: [(usize, usize, f64); 7] = [(3, 0, 1.0), (2, 1, 3.0), (1, 2, 3.0), (0, 3, 1.0), (2, 0, 0.05), (1, 1, 0.1), (0, 2, 0.05)];

/// The fairness matrix of one patch on its own control grid (n^2 x n^2).
fn fairness(knots: &[f64], n: usize) -> Vec<f64> {
    let mut q = vec![0.0; n * n * n * n];
    let gx = [-0.8611363115940526, -0.3399810435848563, 0.3399810435848563, 0.8611363115940526];
    let gw = [0.3478548451374538, 0.6521451548625461, 0.6521451548625461, 0.3478548451374538];
    let ks: Vec<f64> = ba::distinct_knots(knots, ba::KTOL).into_iter().map(|k| k.0).collect();
    let mut at: Vec<(f64, f64)> = Vec::new();
    for sp in 0..ks.len().saturating_sub(1) {
        for (i, x) in gx.iter().enumerate() {
            at.push((ks[sp] + (ks[sp + 1] - ks[sp]) * (x + 1.0) / 2.0, gw[i] * (ks[sp + 1] - ks[sp]) / 2.0));
        }
    }
    let bs: Vec<Basis> = at.iter().map(|a| basis(knots, n, a.0)).collect();
    for x in 0..at.len() {
        for y in 0..at.len() {
            let (bu, bv) = (&bs[x], &bs[y]);
            let w = at[x].1 * at[y].1;
            for (du, dv, fct) in ENERGY {
                let mut ids: Vec<usize> = Vec::new();
                let mut cf: Vec<f64> = Vec::new();
                for i in 0..=DEGREE {
                    for j in 0..=DEGREE {
                        ids.push((bu.at + i) * n + bv.at + j);
                        cf.push(bu.d[du][i] * bv.d[dv][j]);
                    }
                }
                for a in 0..ids.len() {
                    for b in 0..ids.len() {
                        q[ids[a] * n * n + ids[b]] += w * fct * cf[a] * cf[b];
                    }
                }
            }
        }
    }
    q
}

struct RingEdge {
    index: usize,
    curve: Curve,
    neighbor: Option<Surface>,
    level: usize,
    seen: HashMap<(usize, char, usize), (f64, f64)>,
    um: f64,
}

struct OuterEq {
    u: f64,
    v: f64,
    du: usize,
    dv: usize,
    n: P3,
    /// Index of the ring edge whose neighbour this is.
    nb: usize,
    uv: (f64, f64),
    curv: bool,
}

/// How one outer edge ended up.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeResult {
    pub index: usize,
    pub matching: &'static str,
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub rel: f64,
    pub met: bool,
}

/// How the seams between the patches ended up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamResult {
    pub angle: f64,
    pub gap: f64,
    pub worst: usize,
    pub met: bool,
}

struct Measured {
    edges: Vec<(EdgeResult, usize)>,
    seams: SeamResult,
    folded: bool,
    surfaces: Vec<Surface>,
    spans: usize,
    score: f64,
}

fn angle_between(a: P3, b: P3) -> f64 {
    len(cross(a, b)).atan2(dot(a, b).abs()) * DEG
}

fn measure(ring: &mut [RingEdge], surfaces: &[Surface], tol: &Tol) -> (Vec<(EdgeResult, usize)>, SeamResult, bool) {
    let n = ring.len();
    let mut edges: Vec<(EdgeResult, usize)> = Vec::new();
    for i in 0..n {
        let (mut gap, mut angle, mut dk, mut rel) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let next = (i + 1) % n;
        for (k, along) in [(i, 'u'), (next, 'v')] {
            let sf = &surfaces[k];
            for q in 0..CHECK {
                let t = q as f64 / (CHECK - 1) as f64;
                let (u, vv) = if along == 'u' { (t, 0.0) } else { (0.0, t) };
                let p = s::point(sf, u, vv);
                let cp = c::closest_param(&ring[i].curve, p, None);
                gap = f64::max(gap, cp.2);
                if ring[i].neighbor.is_none() {
                    continue;
                }
                let key = (k, along, q);
                let hint = ring[i].seen.get(&key).copied();
                let nbf = near(ring[i].neighbor.as_ref().unwrap_or(sf), p, hint);
                ring[i].seen.insert(key, nbf.uv);
                gap = f64::max(gap, nbf.d);
                if ring[i].level < 1 {
                    continue;
                }
                let na = s::normal(sf, u, vv);
                angle = f64::max(angle, angle_between(na, nbf.n));
                if ring[i].level < 2 {
                    continue;
                }
                let d = norm(cross(na, c::derivs(&ring[i].curve, cp.0, 1)[1]));
                let flip = dot(na, nbf.n) < 0.0;
                let nb_n = if flip { mul(nbf.n, -1.0) } else { nbf.n };
                let ka = s::normal_curvature(sf, u, vv, d);
                let nbs = ring[i].neighbor.as_ref().unwrap_or(sf);
                let kb =
                    s::normal_curvature(nbs, nbf.uv.0, nbf.uv.1, norm(sub(d, mul(nb_n, dot(d, nb_n))))) * (if flip { -1.0 } else { 1.0 });
                let diff = (ka - kb).abs();
                let big = f64::max(ka.abs(), kb.abs());
                if diff > dk {
                    dk = diff;
                    rel = if big > 1e-300 { diff / big } else { 0.0 };
                }
            }
        }
        let lv = ring[i].level;
        let met = gap <= tol.g0 && (lv < 1 || angle <= tol.g1) && (lv < 2 || dk <= tol.g2 || rel <= tol.g2rel);
        edges.push((EdgeResult { index: ring[i].index, matching: MATCH[lv], gap, angle, dk, rel, met }, lv));
    }
    let (mut angle, mut gap, mut worst, mut folded) = (0.0f64, 0.0f64, 0usize, false);
    for i in 0..n {
        let j = (i + 1) % n;
        for q in 0..CHECK {
            let t = q as f64 / (CHECK - 1) as f64;
            gap = f64::max(gap, dist(s::point(&surfaces[i], 1.0, t), s::point(&surfaces[j], t, 1.0)));
            let a = angle_between(s::normal(&surfaces[i], 1.0, t), s::normal(&surfaces[j], t, 1.0));
            if a > angle {
                angle = a;
                worst = i;
            }
        }
        for u in 1..8 {
            for vv in 1..8 {
                if dot(
                    s::normal(&surfaces[i], u as f64 / 8.0, vv as f64 / 8.0),
                    s::normal(&surfaces[i], (u as f64 - 0.5) / 8.0, (vv as f64 - 0.5) / 8.0),
                ) < 0.3
                {
                    folded = true;
                }
            }
        }
    }
    (edges, SeamResult { angle, gap, worst, met: angle <= tol.g1 && gap <= tol.g0 }, folded)
}

fn worst_of(edges: &[(EdgeResult, usize)], seams: &SeamResult, folded: bool, tol: &Tol) -> f64 {
    let mut w = 0.0f64;
    for (ed, level) in edges {
        w = f64::max(w, ed.gap / tol.g0);
        if *level >= 1 {
            w = f64::max(w, ed.angle / tol.g1);
        }
        if *level >= 2 {
            w = f64::max(w, f64::min(ed.dk / tol.g2, ed.rel / tol.g2rel));
        }
    }
    f64::max(f64::max(f64::max(w, seams.angle / tol.g1), seams.gap / tol.g0), if folded { 1e6 } else { 0.0 })
}

fn solve_level(ring: &mut [RingEdge], mid_pt: P3, navg: P3, spans: usize, tol: &Tol) -> Result<Measured, Fail> {
    let nr = ring.len();
    let n = DEGREE + spans;
    let knots = ba::clamped_uniform(n, DEGREE, 0.0, 1.0);
    let tv: Vec<f64> = (0..=64).map(|q| q as f64 / 64.0).collect();
    let mut halves: Vec<[Vec<P3>; 2]> = Vec::new();
    for ed in ring.iter() {
        let mut pair: Vec<Vec<P3>> = Vec::new();
        for (a, b) in [(0.0, ed.um), (ed.um, 1.0)] {
            let pts: Vec<P3> = tv.iter().map(|t| c::point(&ed.curve, a + (b - a) * t)).collect();
            pair.push(f::fit_fixed_knots(&pts, &tv, DEGREE, &knots, true).map_err(e)?.cvs);
        }
        let second = pair.pop().unwrap_or_default();
        let first = pair.pop().unwrap_or_default();
        halves.push([first, second]);
    }
    let mut fixed: Vec<P3> = Vec::new();
    let fix = |p: P3, fixed: &mut Vec<P3>| -> i64 {
        fixed.push(p);
        -(fixed.len() as i64)
    };
    let mut free: i64 = 0;
    let mid = fix(mid_pt, &mut fixed);
    let edge_mid: Vec<i64> = (0..nr).map(|i| fix(halves[i][0][n - 1], &mut fixed)).collect();
    let own = (nr * (n - 2) * (n - 2)) as i64;
    let seams: Vec<Vec<i64>> = (0..nr)
        .map(|i| {
            (0..n)
                .map(|b| {
                    if b == 0 {
                        edge_mid[i]
                    } else if b == n - 1 {
                        mid
                    } else {
                        own + (i * (n - 2) + b - 1) as i64
                    }
                })
                .collect()
        })
        .collect();
    let mut grids: Vec<Vec<Vec<i64>>> = Vec::new();
    for i in 0..nr {
        let prev = (i + nr - 1) % nr;
        let h0 = halves[i][0].clone();
        let hp: Vec<P3> = halves[prev][1].iter().rev().copied().collect();
        let mut ids = vec![vec![0i64; n]; n];
        for b in 0..n {
            ids[n - 1][b] = seams[i][b];
            ids[b][n - 1] = seams[prev][b];
        }
        ids[0][0] = fix(h0[0], &mut fixed);
        for a in 1..n - 1 {
            ids[a][0] = fix(h0[a], &mut fixed);
            ids[0][a] = fix(hp[a], &mut fixed);
        }
        for a in 1..n - 1 {
            for b in 1..n - 1 {
                ids[a][b] = free;
                free += 1;
            }
        }
        grids.push(ids);
    }
    free += (nr * (n - 2)) as i64;
    let q = fairness(&knots, n);
    let terms = |i: usize, u: f64, vv: f64, du: usize, dv: usize| -> Vec<(i64, f64)> {
        let bu = basis(&knots, n, u);
        let bv = basis(&knots, n, vv);
        let mut out = Vec::new();
        for a in 0..=DEGREE {
            for b in 0..=DEGREE {
                out.push((grids[i][bu.at + a][bv.at + b], bu.d[du][a] * bv.d[dv][b]));
            }
        }
        out
    };
    let places: Vec<f64> = (0..=SIDE).map(|q| q as f64 / SIDE as f64).collect();
    let mut outer: Vec<Vec<OuterEq>> = Vec::new();
    for i in 0..nr {
        let prev = (i + nr - 1) % nr;
        let mut list: Vec<OuterEq> = Vec::new();
        for (edge, along) in [(i, 'u'), (prev, 'v')] {
            let x = &ring[edge];
            let Some(nbs) = &x.neighbor else { continue };
            if x.level < 1 {
                continue;
            }
            for t in &places {
                let (u, vv) = if along == 'u' { (*t, 0.0) } else { (0.0, *t) };
                let (a, b) = if along == 'u' { (0.0, x.um) } else { (1.0, x.um) };
                let nb = near(nbs, c::point(&x.curve, a + (b - a) * t), None);
                list.push(OuterEq {
                    u,
                    v: vv,
                    du: if along == 'u' { 0 } else { 1 },
                    dv: if along == 'u' { 1 } else { 0 },
                    n: nb.n,
                    nb: edge,
                    uv: nb.uv,
                    curv: x.level >= 2,
                });
            }
        }
        outer.push(list);
    }
    let mut surfaces: Vec<Surface> = Vec::new();
    let mut n_c = navg;
    let mut fields: Vec<Vec<P3>> = Vec::new();
    let mut best: Option<Measured> = None;
    let mut curv_at: Option<Vec<Vec<f64>>> = None;
    for round in 0..16usize {
        let mut sys = System::new(free as usize, &fixed);
        for i in 0..nr {
            let flat: Vec<i64> = grids[i].iter().flatten().copied().collect();
            sys.add_form(&flat, &q);
            for (qi, o) in outer[i].iter().enumerate() {
                sys.add(&terms(i, o.u, o.v, o.du, o.dv), o.n, 0.0, W_TAN);
                if let (true, Some(ca)) = (o.curv, &curv_at) {
                    sys.add(&terms(i, o.u, o.v, o.du * 2, o.dv * 2), o.n, ca[i][qi], W_CURV);
                }
            }
        }
        for i in 0..nr {
            let j = (i + 1) % nr;
            for qi in 0..=SIDE {
                let t = qi as f64 / SIDE as f64;
                if round == 0 {
                    let mut two = terms(i, 1.0, t, 1, 0);
                    two.extend(terms(j, t, 1.0, 0, 1));
                    for ax in AXES {
                        sys.add(&two, ax, 0.0, W_SEAM[0]);
                    }
                    continue;
                }
                let nn = if qi == SIDE { n_c } else { fields[i][qi] };
                let w = W_SEAM[usize::min(round, W_SEAM.len() - 1)];
                sys.add(&terms(i, 1.0, t, 1, 0), nn, 0.0, w);
                sys.add(&terms(j, t, 1.0, 0, 1), nn, 0.0, w);
                sys.add(&terms(i, 1.0, t, 0, 1), nn, 0.0, w);
            }
        }
        let x = sys.solve().ok_or_else(|| e("nurbs.err.fill_solve"))?;
        let pt = |id: i64| -> P3 {
            if id < 0 { fixed[(-1 - id) as usize] } else { [x[id as usize * 3], x[id as usize * 3 + 1], x[id as usize * 3 + 2]] }
        };
        surfaces = grids.iter().map(|ids| patch_of(&knots, ids.iter().map(|r| r.iter().map(|id| pt(*id)).collect()).collect())).collect();
        fields = (0..nr)
            .map(|i| {
                let j = (i + 1) % nr;
                (0..=SIDE)
                    .map(|qi| {
                        let t = qi as f64 / SIDE as f64;
                        let a = s::normal(&surfaces[i], 1.0, t);
                        let mut b = s::normal(&surfaces[j], t, 1.0);
                        if dot(a, b) < 0.0 {
                            b = mul(b, -1.0);
                        }
                        norm(add(a, b))
                    })
                    .collect()
            })
            .collect();
        let mut sum = [0.0; 3];
        for sf in &surfaces {
            sum = add(sum, s::normal(sf, 1.0, 1.0));
        }
        if len(sum) > 1e-9 {
            n_c = norm(sum);
        }
        curv_at = Some(
            outer
                .iter()
                .enumerate()
                .map(|(i, list)| {
                    list.iter()
                        .map(|o| {
                            if !o.curv {
                                return 0.0;
                            }
                            let dd = s::derivs(&surfaces[i], o.u, o.v, 1);
                            let d = if o.du > 0 { dd[1][0] } else { dd[0][1] };
                            let Some(nbs) = ring[o.nb].neighbor.as_ref() else { return 0.0 };
                            let nb_n = s::normal(nbs, o.uv.0, o.uv.1);
                            let tt = sub(d, mul(nb_n, dot(d, nb_n)));
                            s::normal_curvature(nbs, o.uv.0, o.uv.1, norm(tt))
                                * dot(tt, tt)
                                * (if dot(nb_n, o.n) < 0.0 { -1.0 } else { 1.0 })
                        })
                        .collect()
                })
                .collect(),
        );
        if round < 8 {
            continue;
        }
        let (edges, seams_r, folded) = measure(ring, &surfaces, tol);
        let score = worst_of(&edges, &seams_r, folded, tol);
        let m = Measured { edges, seams: seams_r, folded, surfaces: surfaces.clone(), spans, score };
        if best.as_ref().is_none_or(|b| score < b.score) {
            best = Some(m);
        } else if round >= 12 && best.as_ref().is_some_and(|b| score > b.score * 0.98) {
            break;
        }
        if score <= 0.5 {
            break;
        }
    }
    let _ = &surfaces;
    best.ok_or_else(|| e("nurbs.err.fill_solve"))
}

/// What [`fill_hole`] returns.
#[derive(Clone, Debug)]
pub struct Fill {
    pub surfaces: Vec<Surface>,
    /// Each outer edge, in the order the caller gave them.
    pub edges: Vec<EdgeResult>,
    pub order: Vec<usize>,
    pub seams: SeamResult,
    pub folded: bool,
    pub centre: P3,
    pub normal: P3,
    pub spans: usize,
    pub height: f64,
    pub met: bool,
}

fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `fillHole({ edges, height, tol })`: the patches that fill a hole of five to eight edges.
pub fn fill_hole(edges: &[FillEdge], height: f64, tol: &Tol) -> Result<Fill, Fail> {
    let curves: Vec<Curve> = edges.iter().map(|ed| c::reparam(&ed.curve, 0.0, 1.0)).collect();
    let order = order_ring(&curves, CLOSE)?;
    if !height.is_finite() || height.abs() > 1e6 {
        return Err(e("nurbs.err.fill_height"));
    }
    let mut ring: Vec<RingEdge> = Vec::new();
    for Order { i, flip } in &order {
        let curve = if *flip { c::reverse(&curves[*i]) } else { curves[*i].clone() };
        let neighbor = edges[*i].neighbor.clone();
        let matching = edges[*i].matching.clone().unwrap_or_else(|| if neighbor.is_some() { "tangent".into() } else { "position".into() });
        let lv = MATCH.iter().position(|m| *m == matching).ok_or_else(|| e("nurbs.err.continuity"))?;
        ring.push(RingEdge { index: *i, curve, level: if neighbor.is_some() { lv } else { 0 }, neighbor, seen: HashMap::new(), um: 0.0 });
    }
    let mut loop_pts: Vec<P3> = Vec::new();
    for ed in &ring {
        for q in 0..8 {
            loop_pts.push(c::point(&ed.curve, q as f64 / 8.0));
        }
    }
    let mut nw = [0.0; 3];
    for q in 0..loop_pts.len() {
        nw = add(nw, cross(loop_pts[q], loop_pts[(q + 1) % loop_pts.len()]));
    }
    let mut navg = norm(nw);
    let mut agree = 0.0;
    for ed in &ring {
        if let Some(nb) = &ed.neighbor {
            agree += dot(near(nb, c::point(&ed.curve, 0.5), None).n, navg);
        }
    }
    if agree < 0.0 {
        ring.reverse();
        for ed in ring.iter_mut() {
            ed.curve = c::reverse(&ed.curve);
        }
        navg = mul(navg, -1.0);
    }
    for ed in ring.iter_mut() {
        let l = c::arc_length(&ed.curve, None, None);
        if !(l > CLOSE) {
            return Err(e("nurbs.err.fill_short"));
        }
        ed.um = c::param_at_length(&ed.curve, l / 2.0);
    }
    for i in 0..ring.len() {
        let prev = &ring[(i + ring.len() - 1) % ring.len()];
        let a = c::tangent(&prev.curve, 1.0);
        let b = c::tangent(&ring[i].curve, 0.0);
        let turn = v::angle(&a, &b) * DEG;
        if turn < MIN_TURN || turn > 180.0 - MIN_TURN {
            let at = c::point(&ring[i].curve, 0.0).iter().map(|x| js::num_str(to_precision(*x, 5))).collect::<Vec<_>>().join(", ");
            return Err(Fail::with("nurbs.err.fill_straight", vec![("at", FailVar::Text(at))]));
        }
    }
    let mids: Vec<P3> = ring.iter().map(|ed| c::point(&ed.curve, ed.um)).collect();
    let m0 = mul(mids.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / mids.len() as f64);
    let (mut lift, mut count) = (0.0f64, 0usize);
    for (i, ed) in ring.iter().enumerate() {
        let Some(nbs) = &ed.neighbor else { continue };
        if ed.level < 1 {
            continue;
        }
        let mut nb = near(nbs, mids[i], None).n;
        if dot(nb, navg) < 0.0 {
            nb = mul(nb, -1.0);
        }
        let cc = dot(nb, navg);
        if cc < 0.2 {
            continue;
        }
        let to = sub(m0, mids[i]);
        let up = dot(to, navg);
        let flat = sub(to, mul(navg, up));
        let theta = f64::min(1.0, cc).acos();
        let side = -dot(flat, nb);
        lift += -up + sign(side) * len(flat) * (theta / 2.0).tan();
        count += 1;
    }
    let centre = add(m0, mul(navg, (if count > 0 { lift / count as f64 } else { 0.0 }) + height));
    let mut best: Option<Measured> = None;
    let mut last = f64::INFINITY;
    for spans in LEVELS {
        let r = solve_level(&mut ring, centre, navg, spans, tol)?;
        let score = r.score;
        if best.as_ref().is_none_or(|b| score < b.score) {
            best = Some(r);
        }
        let bs = best.as_ref().map(|b| b.score).unwrap_or(f64::INFINITY);
        if bs <= 1.0 || score > last * 0.9 {
            break;
        }
        last = score;
    }
    let b = best.ok_or_else(|| e("nurbs.err.fill_solve"))?;
    let mut res: Vec<EdgeResult> = b.edges.iter().map(|x| x.0.clone()).collect();
    res.sort_by_key(|x| x.index);
    let met = res.iter().all(|x| x.met) && b.seams.met;
    Ok(Fill {
        surfaces: b.surfaces,
        edges: res,
        order: ring.iter().map(|x| x.index).collect(),
        seams: b.seams,
        folded: b.folded,
        centre,
        normal: navg,
        spans: b.spans,
        height,
        met,
    })
}
