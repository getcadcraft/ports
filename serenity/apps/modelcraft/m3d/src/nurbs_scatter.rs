//! nurbs/scatter.js — cc-nurbs: a smooth surface across loose points. Ported from `modelcraft-v0.17.0/app/nurbs/scatter.js`
//! (shipped unchanged by ModelCraft and PartCraft): `fit_surface_scattered` with its helpers `axes3`, `upward`, `rect_angle`,
//! `scatter_frame` and `scatter_solve`.
//!
//! The best plane of the points (covariance; the axis of least spread is its normal), (u, v) = each point's place in the smallest
//! rectangle round them in that plane, a clamped uniform net grown from 4 x 4 while the largest distance is above tol and the net
//! has no more unknowns than there are points, solved as least squares plus the second differences of the net.

use crate::js;
use crate::nurbs_basis as ba;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// Most points `fit_surface_scattered` takes.
pub const SCATTER_MAX_POINTS: usize = 2000;
/// Most control points of its net.
pub const SCATTER_MAX_CVS: usize = 400;

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}

/// `axes3(M)`: the three axes of a symmetric 3 x 3 matrix (Jacobi rotations), the axis with the largest spread first.
pub fn axes3(m: &[[f64; 3]; 3]) -> [P3; 3] {
    let mut a = *m;
    let mut vv = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..30 {
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() <= 1e-300 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = (if th < 0.0 { -1.0 } else { 1.0 }) / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * c;
            for k in 0..3 {
                let (x, y) = (a[k][p], a[k][q]);
                a[k][p] = c * x - sn * y;
                a[k][q] = sn * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = c * x - sn * y;
                a[q][k] = sn * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (vv[k][p], vv[k][q]);
                vv[k][p] = c * x - sn * y;
                vv[k][q] = sn * x + c * y;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|i, j| (a[*j][*j] - a[*i][*i]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    [
        [vv[0][idx[0]], vv[1][idx[0]], vv[2][idx[0]]],
        [vv[0][idx[1]], vv[1][idx[1]], vv[2][idx[1]]],
        [vv[0][idx[2]], vv[1][idx[2]], vv[2][idx[2]]],
    ]
}

/// `upward(n)`: turned so that its largest component is positive: the same points always give the same side.
pub fn upward(n: P3) -> P3 {
    let k = [2usize, 1, 0].iter().fold(2usize, |b, i| if n[*i].abs() > n[b].abs() + 1e-9 { *i } else { b });
    if n[k] < 0.0 { mul(n, -1.0) } else { n }
}

fn turn(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// `rectAngle(P)`: the angle of the smallest rectangle round flat points (its side lies on an edge of their convex hull),
/// turned to lie nearest the first axis.
pub fn rect_angle(pts: &[[f64; 2]]) -> f64 {
    let mut sorted: Vec<[f64; 2]> = pts.to_vec();
    sorted.sort_by(|a, b| {
        let d = a[0] - b[0];
        let d = if d == 0.0 || d.is_nan() { a[1] - b[1] } else { d };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for q in list {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], *q) <= 0.0 {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let rev: Vec<[f64; 2]> = sorted.iter().rev().copied().collect();
    let mut hull = half(&sorted);
    hull.extend(half(&rev));
    let q = std::f64::consts::PI / 2.0;
    let mut best = 0.0f64;
    let mut area = f64::INFINITY;
    for (i, a) in hull.iter().enumerate() {
        let b = hull[(i + 1) % hull.len()];
        let mut th = (b[1] - a[1]).atan2(b[0] - a[0]);
        th -= q * js::round(th / q);
        let (c, sn) = (th.cos(), th.sin());
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for [x, y] in &hull {
            let u = c * x + sn * y;
            let vv = c * y - sn * x;
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(vv);
            v1 = v1.max(vv);
        }
        let ar = (u1 - u0) * (v1 - v0);
        if ar < area * (1.0 - 1e-9) || (ar <= area * (1.0 + 1e-9) && th.abs() < best.abs()) {
            area = ar.min(area);
            best = th;
        }
    }
    best
}

/// Where each point lies: the best plane of the points, the smallest rectangle round them in it.
pub struct Frame {
    pub o: P3,
    pub q: Vec<P3>,
    pub size: f64,
    pub span: [f64; 2],
    pub uv: Vec<[f64; 2]>,
    pub height: Vec<f64>,
}

/// `scatterFrame(pts)`.
pub fn scatter_frame(pts: &[P3]) -> Result<Frame, Fail> {
    let n = pts.len() as f64;
    let o: P3 = [0, 1, 2].map(|k| pts.iter().fold(0.0, |s0, p| s0 + p[k]) / n);
    let q: Vec<P3> = pts.iter().map(|p| sub(*p, o)).collect();
    let mut m = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = q.iter().fold(0.0, |s0, qq| s0 + qq[i] * qq[j]) / n;
        }
    }
    let [a, b0, _] = axes3(&m);
    let size = q.iter().fold(f64::NEG_INFINITY, |mx, qq| mx.max(len(*qq)));
    let far = q.iter().fold(f64::NEG_INFINITY, |mx, qq| mx.max(len(v::cross(*qq, a))));
    if !(size > 1e-9) || far <= 1e-6 * size {
        return Err(Fail::new("nurbs.err.fit_points_line"));
    }
    let nrm = upward(norm(v::cross(a, b0)));
    let world: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let w = world.iter().fold(world[0], |best, x| if dot(*x, nrm).abs() < dot(best, nrm).abs() - 1e-9 { *x } else { best });
    let f1 = norm(sub(w, mul(nrm, dot(w, nrm))));
    let f2 = v::cross(nrm, f1);
    let flat: Vec<[f64; 2]> = q.iter().map(|qq| [dot(*qq, f1), dot(*qq, f2)]).collect();
    let th = rect_angle(&flat);
    let (c, sn) = (th.cos(), th.sin());
    let uv: Vec<[f64; 2]> = flat.iter().map(|[x, y]| [c * x + sn * y, c * y - sn * x]).collect();
    let lo: [f64; 2] = [0, 1].map(|k| uv.iter().fold(f64::INFINITY, |m2, p| m2.min(p[k])));
    let hi: [f64; 2] = [0, 1].map(|k| uv.iter().fold(f64::NEG_INFINITY, |m2, p| m2.max(p[k])));
    let span = [hi[0] - lo[0], hi[1] - lo[1]];
    Ok(Frame {
        o,
        size,
        span,
        uv: uv.iter().map(|p| [(p[0] - lo[0]) / span[0], (p[1] - lo[1]) / span[1]]).collect(),
        height: q.iter().map(|qq| dot(*qq, nrm)).collect(),
        q,
    })
}

/// `scatterSolve(F, du, dv, nu, nv, lambda)`: one solve, a clamped uniform net of nu x nv control points, least squares to the
/// points plus the bend of the net.
pub fn scatter_solve(f: &Frame, du: usize, dv: usize, nu: usize, nv: usize, lambda: f64) -> Result<Surface, Fail> {
    let uk = ba::clamped_uniform(nu, du, 0.0, 1.0);
    let wk = ba::clamped_uniform(nv, dv, 0.0, 1.0);
    let gu = ba::greville(&uk, du, nu);
    let gv = ba::greville(&wk, dv, nv);
    let n = nu * nv;
    let mut a = vec![vec![0.0; n]; n];
    let mut r = vec![vec![0.0; 3]; n];
    let add = |a: &mut Vec<Vec<f64>>, r: &mut Vec<Vec<f64>>, terms: &[(usize, f64)], w: f64, rr: Option<P3>| {
        for (i, ca) in terms {
            for (j, cb) in terms {
                a[*i][*j] += w * ca * cb;
            }
            if let Some(rv) = rr {
                for d in 0..3 {
                    r[*i][d] += w * ca * rv[d];
                }
            }
        }
    };
    let np = f.q.len() as f64;
    for (i, q) in f.q.iter().enumerate() {
        let [u, vv] = f.uv[i];
        let ku = ba::find_span(nu - 1, du, u, &uk);
        let kv = ba::find_span(nv - 1, dv, vv, &wk);
        let bu = ba::basis_funs(ku, u, du, &uk);
        let bv = ba::basis_funs(kv, vv, dv, &wk);
        let mut terms: Vec<(usize, f64)> = Vec::new();
        for ia in 0..=du {
            for ib in 0..=dv {
                terms.push(((ku - du + ia) * nv + kv - dv + ib, bu[ia] * bv[ib]));
            }
        }
        add(&mut a, &mut r, &terms, 1.0 / np, Some(*q));
    }
    let bend = |g: &[f64], i: usize| -> [f64; 3] {
        let (aa, bb) = (g[i] - g[i - 1], g[i + 1] - g[i]);
        [2.0 / (aa * (aa + bb)), -2.0 / (aa * bb), 2.0 / (bb * (aa + bb))]
    };
    for i in 1..nu.saturating_sub(1) {
        let c = bend(&gu, i);
        for j in 0..nv {
            let terms: Vec<(usize, f64)> = c.iter().enumerate().map(|(k, x)| ((i - 1 + k) * nv + j, *x)).collect();
            add(&mut a, &mut r, &terms, lambda / (((nu - 2) * nv) as f64), None);
        }
    }
    for j in 1..nv.saturating_sub(1) {
        let c = bend(&gv, j);
        for i in 0..nu {
            let terms: Vec<(usize, f64)> = c.iter().enumerate().map(|(k, x)| (i * nv + j - 1 + k, *x)).collect();
            add(&mut a, &mut r, &terms, lambda / (((nv - 2) * nu) as f64), None);
        }
    }
    for i in 0..nu.saturating_sub(1) {
        for j in 0..nv.saturating_sub(1) {
            let x = 1.0 / ((gu[i + 1] - gu[i]) * (gv[j + 1] - gv[j]));
            let terms = [(i * nv + j, x), (i * nv + j + 1, -x), ((i + 1) * nv + j, -x), ((i + 1) * nv + j + 1, x)];
            add(&mut a, &mut r, &terms, 2.0 * lambda / (((nu - 1) * (nv - 1)) as f64), None);
        }
    }
    let x = v::solve(&a, &r).ok_or_else(|| Fail::new("nurbs.err.fit_singular"))?;
    let cvs: Vec<Vec<P3>> = (0..nu)
        .map(|i| (0..nv).map(|j| [x[i * nv + j][0] + f.o[0], x[i * nv + j][1] + f.o[1], x[i * nv + j][2] + f.o[2]]).collect())
        .collect();
    Ok(Surface { deg_u: du, deg_v: dv, knots_u: uk, knots_v: wk, cvs, w: None })
}

/// The options of [`fit_surface_scattered`].
#[derive(Clone, Copy, Debug)]
pub struct ScatterOpts {
    pub du: usize,
    pub dv: usize,
    pub smooth: f64,
    pub tol: f64,
    pub max_cvs: usize,
    pub max_points: usize,
}
impl Default for ScatterOpts {
    fn default() -> Self {
        ScatterOpts { du: 3, dv: 3, smooth: 1.0, tol: 0.01, max_cvs: SCATTER_MAX_CVS, max_points: SCATTER_MAX_POINTS }
    }
}

/// How far the points are from the fitted surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deviation {
    pub max: f64,
    pub mean: f64,
    pub at: usize,
}

/// `fitSurfaceScattered(points, opts)`: the surface and its deviation from the points.
pub fn fit_surface_scattered(pts: &[P3], o: &ScatterOpts) -> Result<(Surface, Deviation), Fail> {
    if pts.len() < 6 {
        return Err(Fail::with("nurbs.err.fit_points_few", vec![("min", FailVar::Num(6.0)), ("have", FailVar::Num(pts.len() as f64))]));
    }
    if pts.len() > o.max_points {
        return Err(Fail::with(
            "nurbs.err.fit_points_many",
            vec![("max", FailVar::Num(o.max_points as f64)), ("have", FailVar::Num(pts.len() as f64))],
        ));
    }
    if !pts.iter().all(|p| p.iter().all(|x| x.is_finite() && x.abs() <= 1e9)) {
        return Err(Fail::new("nurbs.err.cv_value"));
    }
    if !(o.tol > 0.0) || !(o.smooth >= 0.0) {
        return Err(Fail::new("nurbs.err.fit_points_option"));
    }
    let f = scatter_frame(pts)?;
    let mut order: Vec<usize> = (0..f.uv.len()).collect();
    order.sort_by(|a, b| (f.uv[*a][0] - f.uv[*b][0]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let near = 1e-4;
    let apart = js::max(o.tol, 1e-6 * f.size);
    let tall = js::max(o.tol, 0.05 * f.size);
    for a in 0..order.len() {
        let mut b = a + 1;
        while b < order.len() && f.uv[order[b]][0] - f.uv[order[a]][0] <= 0.01 {
            let (i, j) = (order[a], order[b]);
            let du0 = (f.uv[i][0] - f.uv[j][0]).abs();
            let dv0 = (f.uv[i][1] - f.uv[j][1]).abs();
            let dh = (f.height[i] - f.height[j]).abs();
            if (du0 <= near && dv0 <= near && dh > apart)
                || (dv0 <= 0.01 && dh > tall && dh > 10.0 * js::hypot2(du0 * f.span[0], dv0 * f.span[1]))
            {
                return Err(Fail::with(
                    "nurbs.err.fit_points_fold",
                    vec![("a", FailVar::Num((i.min(j) + 1) as f64)), ("b", FailVar::Num((i.max(j) + 1) as f64))],
                ));
            }
            b += 1;
        }
    }
    let lambda = js::max(1e-9, o.smooth * 1e-8);
    let mut best: Option<(Surface, Deviation)> = None;
    let mut k = 4usize;
    loop {
        let surface = scatter_solve(&f, o.du.min(k - 1), o.dv.min(k - 1), k, k, lambda)?;
        let (mut max, mut sum, mut at) = (0.0f64, 0.0f64, 0usize);
        for (i, p) in pts.iter().enumerate() {
            let d = s::closest_point(&surface, *p, Some((f.uv[i][0], f.uv[i][1]))).3;
            sum += d;
            if d > max {
                max = d;
                at = i;
            }
        }
        if best.as_ref().is_none_or(|b| max < b.1.max) {
            best = Some((surface, Deviation { max, mean: sum / pts.len() as f64, at }));
        }
        let next = (k as f64 * 1.25).ceil() as usize;
        if max <= o.tol || next * next > pts.len() || next * next > o.max_cvs {
            return best.ok_or_else(|| Fail::new("nurbs.err.fit_singular"));
        }
        k = next;
    }
}
