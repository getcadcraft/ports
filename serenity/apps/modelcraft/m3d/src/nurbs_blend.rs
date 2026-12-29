//! nurbs/blend.js — cc-nurbs (MW.410 …): the rolling-ball fillet's own mathematics. Ported from `modelcraft-v0.17.0/app/nurbs/blend.js`:
//! `rolling_ball` (one ball touching two surfaces), `arc_in` (a circular arc with a fixed number of pieces), the four section shapes
//! (`conic_section`, `curvature_section`, `tangent_section`; the circular one is `arc_in`), the radius laws (`norm_points`,
//! `norm_points_closed`, `law_slope_at`, `law_at`), `edge_chains` (the edge where two faces of a sewn solid meet, as ordered vertex
//! lists), `index_line` and the small helpers (`n_out`, `line_meet`, `section_frame`, `meet`).
//!
//! NOT ported here: `fillet`, `fillet_edges` / `filletAll`, `cornerTool` and the round of a corner (they cut a tool out of the solid with
//! the host's mesh Boolean engine, `M.Manifold`, which `cc-m3d` does not link), `prepare`, `chainPlan`, `edgeMarks`, `chainMarks`,
//! `chainCheck`, `thicken` and `thickenSheet` (the solid-building half of the module, which stands on `prepare`).

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_curve::Curve;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];
type R<T> = Result<T, Fail>;

/// The most stations along a fillet.
pub const MAX_STATIONS: usize = 257;
/// Faces whose normals differ by no more than this (degrees) at their shared edge count as joined smoothly.
pub const CHAIN_DEGREES: f64 = 1.0;
/// The names of the section shapes.
pub const SECTIONS: [&str; 4] = ["circular", "conic", "curvature", "tangent"];
pub const RHO_MIN: f64 = 0.05;
pub const RHO_MAX: f64 = 0.95;
pub const WEIGHT_MIN: f64 = 0.2;
pub const WEIGHT_MAX: f64 = 3.0;
pub const TANGENT_H_MAX: f64 = 0.98;
/// The names of the radius laws.
pub const LAWS: [&str; 2] = ["smooth", "linear"];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
fn len(a: P3) -> f64 {
    v::len(&a)
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn angle(a: P3, b: P3) -> f64 {
    v::angle(&a, &b)
}

/// A point where two faces meet, on both exact surfaces (alternating closest points, averaged).
#[derive(Clone, Debug)]
pub struct Meet {
    pub p: P3,
    pub uv_a: [f64; 2],
    pub uv_b: [f64; 2],
    pub gap: f64,
}

/// `meet(A, B, p, uvA, uvB, size)`.
pub fn meet(a: &Surface, b: &Surface, p: P3, uv_a: Option<[f64; 2]>, uv_b: Option<[f64; 2]>, size: f64) -> Meet {
    let mut q = p;
    let (mut ua, mut ub) = (uv_a, uv_b);
    let (mut pa, mut pb) = (q, q);
    for _ in 0..40 {
        let ra = s::closest_point(a, q, ua.map(|x| (x[0], x[1])));
        let rb = s::closest_point(b, q, ub.map(|x| (x[0], x[1])));
        ua = Some([ra.0, ra.1]);
        ub = Some([rb.0, rb.1]);
        pa = ra.2;
        pb = rb.2;
        let n = lerp(pa, pb, 0.5);
        let moved = dist(n, q);
        q = n;
        if moved < 1e-12 * size {
            break;
        }
    }
    Meet { p: q, uv_a: ua.unwrap_or([0.0; 2]), uv_b: ub.unwrap_or([0.0; 2]), gap: dist(pa, pb) }
}

/// Outward normal of a face at (u, v): the surface normal times the face's sign.
pub fn n_out(sf: &Surface, sign: f64, u: f64, vv: f64) -> P3 {
    mul(s::normal(sf, u, vv), sign)
}

/// The options of [`rolling_ball`].
#[derive(Clone, Copy, Debug)]
pub struct BallOpts {
    pub uv_a: Option<[f64; 2]>,
    pub uv_b: Option<[f64; 2]>,
    pub s_a: f64,
    pub s_b: f64,
    pub size: f64,
}
impl Default for BallOpts {
    fn default() -> Self {
        BallOpts { uv_a: None, uv_b: None, s_a: 1.0, s_b: 1.0, size: 100.0 }
    }
}

/// One ball: its centre, the touch points and their (u, v), whether each is a true foot, and the outward normals there.
#[derive(Clone, Debug)]
pub struct Ball {
    pub c: P3,
    pub p_a: P3,
    pub p_b: P3,
    pub uv_a: [f64; 2],
    pub uv_b: [f64; 2],
    pub ok_a: bool,
    pub ok_b: bool,
    pub n_a: P3,
    pub n_b: P3,
}

/// One ball: centre in the plane through E square to T, touching surface A and surface B on the side σ (−1: against the outward
/// normals, i.e. inside the solid). `None` when it does not settle or a touch point is not a true foot (it fell off the patch).
#[allow(clippy::too_many_arguments)]
pub fn rolling_ball(a: &Surface, bs: &Surface, e: P3, tg: P3, r: f64, sigma: f64, o: &BallOpts) -> Option<Ball> {
    let mut ua = o.uv_a;
    let mut ub = o.uv_b;
    let uv_of = |sf: &Surface, uv: Option<[f64; 2]>| -> [f64; 2] {
        uv.unwrap_or_else(|| {
            let c = s::closest_point(sf, e, None);
            [c.0, c.1]
        })
    };
    let q0 = uv_of(a, ua);
    let q1 = uv_of(bs, ub);
    let mut n_a = n_out(a, o.s_a, q0[0], q0[1]);
    let mut n_b = n_out(bs, o.s_b, q1[0], q1[1]);
    // first guess: the tangent planes through E
    let plane = |pa: P3, na: P3, pb: P3, nb: P3| -> Option<P3> {
        let x = v::solve(
            &[na.to_vec(), nb.to_vec(), tg.to_vec()],
            &[vec![dot(na, pa) + sigma * r], vec![dot(nb, pb) + sigma * r], vec![dot(tg, e)]],
        )?;
        Some([x[0][0], x[1][0], x[2][0]])
    };
    let mut c = plane(e, n_a, e, n_b)?;
    let (mut pa, mut pb) = (e, e);
    let mut ok = false;
    for _ in 0..60 {
        let ra = s::closest_point(a, c, ua.map(|x| (x[0], x[1])));
        let rb = s::closest_point(bs, c, ub.map(|x| (x[0], x[1])));
        ua = Some([ra.0, ra.1]);
        ub = Some([rb.0, rb.1]);
        pa = ra.2;
        pb = rb.2;
        n_a = n_out(a, o.s_a, ra.0, ra.1);
        n_b = n_out(bs, o.s_b, rb.0, rb.1);
        let cn = plane(pa, n_a, pb, n_b)?;
        let moved = dist(cn, c);
        c = cn;
        if moved < 1e-11 * o.size {
            ok = true;
            break;
        }
    }
    if !ok {
        return None;
    }
    // a true foot: the ball's centre lies along the face's normal at its touch point, at distance r, on the side asked for
    let foot = |p: P3, n: P3| -> bool {
        let d = sub(c, p);
        (len(d) - r).abs() <= 1e-6 * js::max(r, 1.0) && angle(d, mul(n, sigma)) <= 1e-5
    };
    Some(Ball { c, p_a: pa, p_b: pb, uv_a: ua?, uv_b: ub?, ok_a: foot(pa, n_a), ok_b: foot(pb, n_b), n_a, n_b })
}

/// A segment of the edge between two faces: vertices a → b on face A's triangle t (edge k), the twin on face B, and A's third vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: u32,
    pub b: u32,
    pub t: usize,
    pub k: usize,
    pub tw: (usize, usize),
    pub third: u32,
}

/// A chain of segments.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub segs: Vec<Seg>,
    pub closed: bool,
}

/// `edgeChains(sw, ia, ib)`: chain the edge where face ia meets face ib in a sewn solid (`tris`, `tri_face`: the sewn mesh's triangle
/// vertices and each triangle's face).
pub fn edge_chains(tris: &[u32], tri_face: &[u32], triangles: usize, ia: usize, ib: usize) -> Vec<Chain> {
    let mut dir: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    for t in 0..triangles {
        for k in 0..3 {
            dir.insert((tris[t * 3 + k], tris[t * 3 + (k + 1) % 3]), (t, k));
        }
    }
    let mut segs: Vec<Seg> = Vec::new();
    for t in 0..triangles {
        if tri_face[t] as usize != ia {
            continue;
        }
        for k in 0..3 {
            let a = tris[t * 3 + k];
            let b = tris[t * 3 + (k + 1) % 3];
            let Some(tw) = dir.get(&(b, a)).copied() else { continue };
            if tri_face[tw.0] as usize != ib {
                continue;
            }
            segs.push(Seg { a, b, t, k, tw, third: tris[t * 3 + (k + 2) % 3] });
        }
    }
    let mut from: HashMap<u32, usize> = HashMap::new();
    for (i, sg) in segs.iter().enumerate() {
        from.insert(sg.a, i);
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut chains: Vec<Chain> = Vec::new();
    // open chains start where no segment ends
    let ends: HashSet<u32> = segs.iter().map(|x| x.b).collect();
    let mut starts: Vec<usize> = (0..segs.len()).filter(|i| !ends.contains(&segs[*i].a)).collect();
    starts.extend(0..segs.len());
    for s0 in starts {
        if used.contains(&s0) {
            continue;
        }
        let mut list: Vec<Seg> = Vec::new();
        let mut cur = Some(s0);
        let mut closed = false;
        while let Some(i) = cur {
            if used.contains(&i) {
                break;
            }
            used.insert(i);
            list.push(segs[i]);
            cur = from.get(&segs[i].b).copied();
            if cur == Some(s0) {
                closed = true;
                break;
            }
        }
        chains.push(Chain { segs: list, closed });
    }
    chains
}

/// A circular arc with a fixed number of pieces, so every section of a loft has the same knots and the same kind of control points.
pub fn arc_in(center: P3, x_axis: P3, y_axis: P3, r: f64, th: f64, pieces: usize) -> Curve {
    let x = norm(x_axis);
    let y = norm(y_axis);
    let dth = th / pieces as f64;
    let w1 = (dth / 2.0).cos();
    let at = |a: f64| add(center, add(mul(x, r * a.cos()), mul(y, r * a.sin())));
    let mut cvs = vec![at(0.0)];
    let mut w = vec![1.0];
    for i in 1..=pieces {
        let a0 = dth * (i - 1) as f64;
        let a1 = dth * i as f64;
        let mid = (a0 + a1) / 2.0;
        cvs.push(add(center, mul(add(mul(x, mid.cos()), mul(y, mid.sin())), r / w1)));
        cvs.push(at(a1));
        w.push(w1);
        w.push(1.0);
    }
    let mut knots = vec![0.0, 0.0, 0.0];
    for i in 1..pieces {
        knots.push(i as f64 / pieces as f64);
        knots.push(i as f64 / pieces as f64);
    }
    knots.extend([1.0, 1.0, 1.0]);
    Curve { deg: 2, knots, cvs, w: Some(w) }
}

// ------------------------------------------------------------------------------------------------ section shapes (MW.410)

/// A station of a fillet: the tangent T of the edge, both faces' normals and touch points (and their (u, v)).
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub t: P3,
    pub n_a: P3,
    pub n_b: P3,
    pub p_a: P3,
    pub p_b: P3,
    pub uv_a: [f64; 2],
    pub uv_b: [f64; 2],
}

/// Two lines p1 + s d1 and p2 + t d2 (unit directions): the parameters of their closest points and the point half-way between.
#[derive(Clone, Copy, Debug)]
pub struct LineMeet {
    pub s: f64,
    pub t: f64,
    pub x: P3,
}

pub fn line_meet(p1: P3, d1: P3, p2: P3, d2: P3) -> Option<LineMeet> {
    let w = sub(p2, p1);
    let b = dot(d1, d2);
    let den = 1.0 - b * b;
    if den < 1e-10 {
        return None;
    }
    let al = dot(w, d1);
    let be = dot(w, d2);
    let ss = (al - b * be) / den;
    let tt = b * ss - be;
    Some(LineMeet { s: ss, t: tt, x: lerp(add(p1, mul(d1, ss)), add(p2, mul(d2, tt)), 0.5) })
}

/// The tangent directions of the two faces at the touch points in the station plane, both running towards each other, and where
/// their lines meet.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub t_a: P3,
    pub t_b: P3,
    pub s: f64,
    pub t: f64,
    pub x: P3,
}

pub fn section_frame(b: &Station) -> Option<Frame> {
    let mut ta = cross(b.t, b.n_a);
    let mut tb = cross(b.t, b.n_b);
    if len(ta) < 1e-12 || len(tb) < 1e-12 {
        return None;
    }
    ta = norm(ta);
    tb = norm(tb);
    if dot(ta, sub(b.p_b, b.p_a)) < 0.0 {
        ta = mul(ta, -1.0);
    }
    if dot(tb, sub(b.p_a, b.p_b)) < 0.0 {
        tb = mul(tb, -1.0);
    }
    let m = line_meet(b.p_a, ta, b.p_b, tb)?;
    if !(m.s > 1e-9) || !(m.t > 1e-9) {
        return None;
    }
    Some(Frame { t_a: ta, t_b: tb, s: m.s, t: m.t, x: m.x })
}

/// The conic section: the rational quadratic pA, X, pB with the middle weight rho / (1 − rho). `None` when the tangent lines do not meet.
pub fn conic_section(b: &Station, rho: f64) -> Option<Curve> {
    let f = section_frame(b)?;
    let w = rho / (1.0 - rho);
    Some(Curve { deg: 2, knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], cvs: vec![b.p_a, f.x, b.p_b], w: Some(vec![1.0, w, 1.0]) })
}

/// The curvature section: a degree 5 Bézier from pA to pB, end tangents in the faces, end curvature vector = each face's normal
/// curvature in the section direction times its normal.
pub fn curvature_section(b: &Station, a: &Surface, s_a: f64, bs: &Surface, s_b: f64) -> Option<Curve> {
    let f = section_frame(b)?;
    let ka = s::normal_curvature(a, b.uv_a[0], b.uv_a[1], f.t_a) * s_a;
    let kb = s::normal_curvature(bs, b.uv_b[0], b.uv_b[1], f.t_b) * s_b;
    let al = 1.65 * f.s;
    let be = 1.65 * f.t;
    let p1 = add(b.p_a, mul(f.t_a, al / 5.0));
    let p2 = add(sub(mul(p1, 2.0), b.p_a), mul(b.n_a, ka * al * al / 20.0));
    let p4 = add(b.p_b, mul(f.t_b, be / 5.0));
    let p3 = add(sub(mul(p4, 2.0), b.p_b), mul(b.n_b, kb * be * be / 20.0));
    Some(Curve {
        deg: 5,
        knots: vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        cvs: vec![b.p_a, p1, p2, p3, p4, b.p_b],
        w: None,
    })
}

/// The tangent section's curve with the largest weight this station takes and whether the sharp form was used.
#[derive(Clone, Debug)]
pub struct Tangent {
    pub curve: Curve,
    pub max_weight: f64,
    pub sharp: bool,
}

/// MW.1525: the tangent section: a cubic from pA to pB whose two inner control points lie the share h of the way to X, h = weight × hc
/// held to TANGENT_H_MAX. `sharp` (a turn above 100°, chosen once per fillet): the inner points carry the weight that makes weight 1
/// the arc itself. `None` when the tangent lines do not meet.
pub fn tangent_section(b: &Station, weight: f64, sharp: Option<bool>) -> Option<Tangent> {
    let f = section_frame(b)?;
    let turn = angle(f.t_a, mul(f.t_b, -1.0));
    let c = (turn / 2.0).cos();
    let is_sharp = sharp.unwrap_or(turn > 100.0 * std::f64::consts::PI / 180.0 + 1e-9);
    let hc = if turn < 1e-6 {
        2.0 / 3.0
    } else if is_sharp {
        2.0 * c / (1.0 + 2.0 * c)
    } else {
        (4.0 / 3.0) * (turn / 4.0).tan() / (turn / 2.0).tan()
    };
    let h = js::min(TANGENT_H_MAX, weight * hc);
    let m = if is_sharp { (1.0 + 2.0 * c) / 3.0 } else { 1.0 };
    let p1 = add(b.p_a, mul(f.t_a, h * f.s));
    let p2 = add(b.p_b, mul(f.t_b, h * f.t));
    Some(Tangent {
        curve: Curve {
            deg: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            cvs: vec![b.p_a, p1, p2, b.p_b],
            w: Some(vec![1.0, m, m, 1.0]),
        },
        max_weight: TANGENT_H_MAX / hc,
        sharp: is_sharp,
    })
}

// ------------------------------------------------------------------------------------------------ radius laws

/// A radius point `{ t, radius, slope? }`.
#[derive(Clone, Copy, Debug)]
pub struct RadiusPoint {
    pub t: f64,
    pub radius: f64,
    pub slope: Option<f64>,
}

/// A validated radius law.
#[derive(Clone, Debug, PartialEq)]
pub struct Law {
    pub t: Vec<f64>,
    pub r: Vec<f64>,
    pub law: String,
    pub slope: Vec<f64>,
    pub zero_start: bool,
    pub zero_end: bool,
    pub closed: bool,
}

fn points_err(why: &str, t: Option<f64>) -> Fail {
    let mut vars = vec![("why", FailVar::Text(why.to_string()))];
    if let Some(t) = t {
        vars.push(("t", FailVar::Num(t)));
    }
    Fail::with("nurbs.err.fillet_points", vars)
}

fn check_law(law: &str) -> R<()> {
    if !LAWS.contains(&law) {
        return Err(Fail::with("nurbs.err.fillet_law", vec![("law", FailVar::Text(law.to_string()))]));
    }
    Ok(())
}

/// The Fritsch–Carlson limiter on the slopes `mk` for the steps `d`.
fn limit_slopes(d: &[f64], mk: &mut [f64]) {
    for i in 0..d.len() {
        if d[i] == 0.0 {
            mk[i] = 0.0;
            mk[i + 1] = 0.0;
            continue;
        }
        let a = mk[i] / d[i];
        let b = mk[i + 1] / d[i];
        let h = js::hypot2(a, b);
        if h > 3.0 {
            mk[i] = 3.0 * a / h * d[i];
            mk[i + 1] = 3.0 * b / h * d[i];
        }
        if mk[i] * d[i] < 0.0 {
            mk[i] = 0.0;
        }
        if mk[i + 1] * d[i] < 0.0 {
            mk[i + 1] = 0.0;
        }
    }
}

/// MW.413: validate and sort the radius points → t[], r[], law, zeroStart, zeroEnd, slope[]. Ends default to `r0` / `r1`.
pub fn norm_points(points: &[RadiusPoint], r0: f64, r1: f64, law: &str) -> R<Law> {
    check_law(law)?;
    if points.is_empty() || points.len() > 32 {
        return Err(points_err("count", None));
    }
    let mut list: Vec<(f64, f64, Option<f64>)> = Vec::new();
    for q in points {
        if !(q.t.is_finite() && q.t >= 0.0 && q.t <= 1.0) || !q.radius.is_finite() || q.radius < 0.0 {
            return Err(points_err("value", None));
        }
        if q.radius == 0.0 && q.t != 0.0 && q.t != 1.0 {
            return Err(points_err("zero", Some(q.t)));
        }
        if let Some(sl) = q.slope {
            if !sl.is_finite() {
                return Err(points_err("value", None));
            }
        }
        list.push((q.t, q.radius, q.slope));
    }
    for i in 1..list.len() {
        if list[i].0 == list[i - 1].0 {
            return Err(points_err("twice", Some(list[i].0)));
        }
        if list[i].0 < list[i - 1].0 {
            return Err(points_err("order", Some(list[i].0)));
        }
    }
    if list[0].0 > 0.0 {
        list.insert(0, (0.0, r0, None));
    }
    if list[list.len() - 1].0 < 1.0 {
        list.push((1.0, r1, None));
    }
    let t: Vec<f64> = list.iter().map(|q| q.0).collect();
    let r: Vec<f64> = list.iter().map(|q| q.1).collect();
    let given: Vec<Option<f64>> = list.iter().map(|q| q.2).collect();
    if r.iter().all(|x| *x == 0.0) {
        return Err(points_err("zero", Some(0.0)));
    }
    // monotone cubic slopes (Fritsch–Carlson): no overshoot below the lower or above the higher of two neighbours
    let m = t.len();
    let d: Vec<f64> = (0..m - 1).map(|i| (r[i + 1] - r[i]) / (t[i + 1] - t[i])).collect();
    let mut mk = vec![0.0; m];
    if m == 2 {
        mk[0] = d[0];
        mk[1] = d[0];
    } else {
        for i in 1..m - 1 {
            mk[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]) };
        }
        mk[0] = d[0];
        mk[m - 1] = d[m - 2];
    }
    limit_slopes(&d, &mut mk);
    for i in 0..m {
        if let Some(g) = given[i] {
            mk[i] = g;
        }
    }
    Ok(Law { zero_start: r[0] == 0.0, zero_end: r[m - 1] == 0.0, t, r, law: law.to_string(), slope: mk, closed: false })
}

/// MW.1137: the law round an edge that goes all the way round (no ends): t runs once round from the edge's own start; `r0` (the
/// radius) is the radius at the start where no point sits there. The smooth law has ONE slope at the start and the end.
pub fn norm_points_closed(points: &[RadiusPoint], r0: f64, law: &str) -> R<Law> {
    check_law(law)?;
    if points.is_empty() || points.len() > 32 {
        return Err(points_err("count", None));
    }
    let mut list: Vec<(f64, f64)> = Vec::new();
    for q in points {
        if !(q.t.is_finite() && q.t >= 0.0 && q.t < 1.0) || !q.radius.is_finite() || q.radius < 0.0 {
            return Err(points_err("value", None));
        }
        if q.radius == 0.0 {
            return Err(Fail::with("nurbs.err.fillet_closed_zero", vec![("t", FailVar::Num(q.t))]));
        }
        list.push((q.t, q.radius));
    }
    for i in 1..list.len() {
        if list[i].0 == list[i - 1].0 {
            return Err(points_err("twice", Some(list[i].0)));
        }
        if list[i].0 < list[i - 1].0 {
            return Err(points_err("order", Some(list[i].0)));
        }
    }
    if list[0].0 > 0.0 {
        list.insert(0, (0.0, r0));
    }
    list.push((1.0, list[0].1));
    let t: Vec<f64> = list.iter().map(|q| q.0).collect();
    let r: Vec<f64> = list.iter().map(|q| q.1).collect();
    let m = t.len();
    let d: Vec<f64> = (0..m - 1).map(|i| (r[i + 1] - r[i]) / (t[i + 1] - t[i])).collect();
    let mut mk = vec![0.0; m];
    let node = |a: f64, b: f64| if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) };
    for i in 1..m - 1 {
        mk[i] = node(d[i - 1], d[i]);
    }
    let end = if m == 2 { 0.0 } else { node(d[m - 2], d[0]) };
    mk[0] = end;
    mk[m - 1] = end;
    limit_slopes(&d, &mut mk);
    let e = if mk[0].abs() <= mk[m - 1].abs() { mk[0] } else { mk[m - 1] };
    mk[m - 1] = e;
    mk[0] = e;
    Ok(Law { t, r, law: law.to_string(), slope: mk, zero_start: false, zero_end: false, closed: true })
}

fn interval(t: &[f64], x: f64) -> usize {
    let m = t.len();
    let mut i = 0;
    while i + 2 < m && t[i + 1] < x {
        i += 1;
    }
    i
}

/// The slope of the law at x (radius per unit of the fraction), for the pieces of a chain.
pub fn law_slope_at(lp: &Law, x: f64) -> f64 {
    let (t, r, slope) = (&lp.t, &lp.r, &lp.slope);
    let m = t.len();
    let linear = lp.law == "linear";
    if x <= t[0] {
        return if linear { (r[1] - r[0]) / (t[1] - t[0]) } else { slope[0] };
    }
    if x >= t[m - 1] {
        return if linear { (r[m - 1] - r[m - 2]) / (t[m - 1] - t[m - 2]) } else { slope[m - 1] };
    }
    let i = interval(t, x);
    let h = t[i + 1] - t[i];
    let u = (x - t[i]) / h;
    if linear {
        return (r[i + 1] - r[i]) / h;
    }
    let u2 = u * u;
    ((6.0 * u2 - 6.0 * u) * r[i]
        + (3.0 * u2 - 4.0 * u + 1.0) * h * slope[i]
        + (-6.0 * u2 + 6.0 * u) * r[i + 1]
        + (3.0 * u2 - 2.0 * u) * h * slope[i + 1])
        / h
}

/// The radius law at the fraction x (0..1) of the edge.
pub fn law_at(lp: &Law, x: f64) -> f64 {
    let (t, r, slope) = (&lp.t, &lp.r, &lp.slope);
    let m = t.len();
    if x <= t[0] {
        return r[0];
    }
    if x >= t[m - 1] {
        return r[m - 1];
    }
    let i = interval(t, x);
    let h = t[i + 1] - t[i];
    let u = (x - t[i]) / h;
    if lp.law == "linear" {
        return r[i] + (r[i + 1] - r[i]) * u;
    }
    let u2 = u * u;
    let u3 = u2 * u;
    (2.0 * u3 - 3.0 * u2 + 1.0) * r[i]
        + (u3 - 2.0 * u2 + u) * h * slope[i]
        + (-2.0 * u3 + 3.0 * u2) * r[i + 1]
        + (u3 - u2) * h * slope[i + 1]
}

/// A degree-1 curve through points, knots by index (two of these with the same count rule point i to point i).
pub fn index_line(pts: &[P3]) -> Curve {
    let n = pts.len();
    let mut k = vec![0.0, 0.0];
    for i in 1..n.saturating_sub(1) {
        k.push(i as f64 / (n - 1) as f64);
    }
    k.extend([1.0, 1.0]);
    Curve { deg: 1, knots: k, cvs: pts.to_vec(), w: None }
}
