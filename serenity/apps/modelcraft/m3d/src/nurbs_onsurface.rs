//! nurbs/onsurface.js — cc-nurbs (0.15 MW.755): a curve drawn ON a surface, and an offset of it measured along the surface.
//! Ported from `modelcraft-v0.17.0/app/nurbs/onsurface.js` (shipped unchanged by ModelCraft and PartCraft). The curve is a cubic
//! spline c(t) = (u(t), v(t)) in the surface's parameters through the clicked places; the drawn curve is S(c(t)), handed out as
//! an ordinary 3-D NURBS curve: cubic pieces with the exact chain-rule tangents, split until each piece is within `tol` of S(c(t)).
//! `traits`, `uv_at`, `fit_on_surface` (with the G0/G1/G2 hand-over at either end), `offset_on_surface` and `clean_on`.

use serde_json::Value;

use crate::js;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

/// The most places a curve on a surface goes through.
pub const MAX_POINTS: usize = 1000;
const STRAIGHT: f64 = 1e-3;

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
fn len(a: P3) -> f64 {
    v::len(&a)
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn r3(x: f64) -> f64 {
    js::round(x * 1000.0) / 1000.0
}
fn r6(x: f64) -> f64 {
    js::str_num(&js::to_precision(x, 6))
}
fn clamp(x: f64, a: f64, b: f64) -> f64 {
    if x < a {
        a
    } else if x > b {
        b
    } else {
        x
    }
}
fn fail(code: &'static str) -> Fail {
    Fail::new(code)
}
fn fail_n(code: &'static str, k: &'static str, x: f64) -> Fail {
    Fail::with(code, vec![(k, FailVar::Num(x))])
}

/// `traits(s)`: which directions close on themselves (a seam) and where an edge shrinks to a point (a pole).
#[derive(Clone, Debug)]
pub struct Traits {
    pub closed_u: bool,
    pub closed_v: bool,
    pub poles: Vec<P3>,
    pub size: f64,
    pub ua: f64,
    pub ub: f64,
    pub va: f64,
    pub vb: f64,
}

/// `traits(s)`.
pub fn traits(sf: &Surface) -> Traits {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let size = s::size(sf);
    let f = [0.0, 0.13, 0.37, 0.5, 0.71, 0.89, 1.0];
    let same = |p: &dyn Fn(f64) -> P3, q: &dyn Fn(f64) -> P3| f.iter().all(|x| dist(p(*x), q(*x)) <= 1e-9 * size);
    let closed_u = same(&|x| s::point(sf, ua, va + (vb - va) * x), &|x| s::point(sf, ub, va + (vb - va) * x));
    let closed_v = same(&|x| s::point(sf, ua + (ub - ua) * x, va), &|x| s::point(sf, ua + (ub - ua) * x, vb));
    let mut poles: Vec<P3> = Vec::new();
    let lines: [Box<dyn Fn(f64) -> P3 + '_>; 4] = [
        Box::new(|x| s::point(sf, ua, va + (vb - va) * x)),
        Box::new(|x| s::point(sf, ub, va + (vb - va) * x)),
        Box::new(|x| s::point(sf, ua + (ub - ua) * x, va)),
        Box::new(|x| s::point(sf, ua + (ub - ua) * x, vb)),
    ];
    for at in &lines {
        let p = at(0.0);
        if f.iter().all(|x| dist(at(*x), p) <= 1e-9 * size) && !poles.iter().any(|q| dist(*q, p) <= 1e-9 * size) {
            poles.push(p);
        }
    }
    Traits { closed_u, closed_v, poles, size, ua, ub, va, vb }
}

/// `uvAt(s, p, tol)`: the parameters of a point that must lie on the surface (within `tol` mm).
pub fn uv_at(sf: &Surface, p: P3, tol: f64) -> Result<[f64; 2], Fail> {
    let r = s::closest_point(sf, p, None);
    if !(r.3 <= tol) {
        return Err(Fail::with("nurbs.err.onsurf_off", vec![("mm", FailVar::Num(r3(r.3))), ("tol", FailVar::Num(tol))]));
    }
    Ok([r.0, r.1])
}

fn near_pole(t: &Traits, p: P3, tol: f64) -> bool {
    t.poles.iter().any(|q| dist(p, *q) <= js::max(tol, 1e-6 * t.size))
}

/// `toUV(Su, Sv, w)`: [u', v'] that moves along the surface as the 3-D vector `w`; `None` where there is no tangent plane.
fn to_uv(su: P3, sv: P3, w: P3) -> Option<[f64; 2]> {
    let e = dot(su, su);
    let f = dot(su, sv);
    let g = dot(sv, sv);
    let det = e * g - f * f;
    if !(det > 1e-20 * e * g) || !(det > 0.0) {
        return None;
    }
    let a = dot(su, w);
    let b = dot(sv, w);
    Some([(g * a - f * b) / det, (e * b - f * a) / det])
}

// ------------------------------------------------------------------------------------------------ the spline in (u, v)

fn slopes(t: &[f64], y: &[f64], closed: bool, d0: Option<f64>, dn: Option<f64>) -> Result<Vec<f64>, Fail> {
    let n = y.len();
    let mut a = vec![vec![0.0; n]; n];
    let mut b = vec![vec![0.0]; n];
    let h = |i: usize| t[i + 1] - t[i];
    let dy = |i: usize| y[(i + 1) % n] - y[i];
    for i in 0..n {
        if !closed && i == 0 {
            if let Some(d) = d0 {
                a[0][0] = 1.0;
                b[0][0] = d;
            } else {
                a[0][0] = 2.0;
                if n > 1 {
                    a[0][1] = 1.0;
                }
                b[0][0] = 3.0 * dy(0) / h(0);
            }
        } else if !closed && i == n - 1 {
            if let Some(d) = dn {
                a[i][i] = 1.0;
                b[i][0] = d;
            } else {
                a[i][i - 1] = 1.0;
                a[i][i] = 2.0;
                b[i][0] = 3.0 * dy(i - 1) / h(i - 1);
            }
        } else {
            let p = (i + n - 1) % n;
            let q = (i + 1) % n;
            let hp = h(if closed && i == 0 { n - 1 } else { i - 1 });
            let hn = h(i);
            a[i][p] += hn;
            a[i][i] += 2.0 * (hp + hn);
            a[i][q] += hp;
            b[i][0] = 3.0 * (hn * dy(p) / hp + hp * dy(i) / hn);
        }
    }
    let x = v::solve(&a, &b).ok_or_else(|| fail("nurbs.err.fit_singular"))?;
    Ok(x.iter().map(|r| r[0]).collect())
}

fn hermite(a: f64, b: f64, ma: f64, mb: f64, h: f64, x: f64) -> [f64; 2] {
    let s = x / h;
    let s2 = s * s;
    let s3 = s2 * s;
    [
        (2.0 * s3 - 3.0 * s2 + 1.0) * a + (s3 - 2.0 * s2 + s) * h * ma + (-2.0 * s3 + 3.0 * s2) * b + (s3 - s2) * h * mb,
        ((6.0 * s2 - 6.0 * s) * a + (3.0 * s2 - 4.0 * s + 1.0) * h * ma + (-6.0 * s2 + 6.0 * s) * b + (3.0 * s2 - 2.0 * s) * h * mb) / h,
    ]
}

/// The path in (u, v): chord-length knots, values and slopes, kept inside the surface (`uvPath`'s result).
struct Path {
    t: Vec<f64>,
    segs: usize,
    n: usize,
    uv: Vec<[f64; 2]>,
    m: [Vec<f64>; 2],
    dd0: Option<[f64; 2]>,
    ddn: Option<[f64; 2]>,
}

/// One point of the path: (u, v) clamped, first and second derivatives.
#[derive(Clone, Copy, Debug)]
struct At {
    u: f64,
    v: f64,
    du: f64,
    dv: f64,
    ddu: f64,
    ddv: f64,
}

impl Path {
    /// value, first and second derivative of one stretch in direction `k`
    fn seg(&self, i: usize, k: usize, x: f64) -> [f64; 3] {
        let j = (i + 1) % self.n;
        let h = self.t[i + 1] - self.t[i];
        let (a, b) = (self.uv[i][k], self.uv[j][k]);
        let (ma, mb) = (self.m[k][i], self.m[k][j]);
        let w = x / h;
        let c = 1.0 - w;
        let hh = hermite(a, b, ma, mb, h, x);
        let c2a = (6.0 * (b - a) - h * (4.0 * ma + 2.0 * mb)) / (h * h);
        let c2b = (-6.0 * (b - a) + h * (2.0 * ma + 4.0 * mb)) / (h * h);
        let mut out = [hh[0], hh[1], c2a + (c2b - c2a) * w];
        if let (Some(dd0), 0) = (self.dd0, i) {
            let d = dd0[k] - c2a;
            out[0] += d * h * h * w * w * c * c * c / 2.0;
            out[1] += d * h * w * c * c * (2.0 - 5.0 * w) / 2.0;
            out[2] += d * c * (1.0 - 8.0 * w + 10.0 * w * w);
        }
        if let (Some(ddn), true) = (self.ddn, i == self.segs - 1) {
            let d = ddn[k] - c2b;
            out[0] += d * h * h * w * w * w * c * c / 2.0;
            out[1] += d * h * w * w * c * (3.0 - 5.0 * w) / 2.0;
            out[2] += d * w * (3.0 - 12.0 * w + 10.0 * w * w);
        }
        out
    }
    fn at(&self, tr: &Traits, i: usize, x: f64) -> At {
        let u = self.seg(i, 0, x);
        let w = self.seg(i, 1, x);
        At { u: clamp(u[0], tr.ua, tr.ub), v: clamp(w[0], tr.va, tr.vb), du: u[1], dv: w[1], ddu: u[2], ddv: w[2] }
    }
}

/// `uvPath(s, T, uv, { closed, d0, dn, dd0, ddn })`.
fn uv_path(
    sf: &Surface,
    tr: &Traits,
    uv: &[[f64; 2]],
    closed: bool,
    d0: Option<[f64; 2]>,
    dn: Option<[f64; 2]>,
    dd0: Option<[f64; 2]>,
    ddn: Option<[f64; 2]>,
) -> Result<Path, Fail> {
    let pts: Vec<P3> = uv.iter().map(|q| s::point(sf, q[0], q[1])).collect();
    let n = uv.len();
    let segs = if closed { n } else { n - 1 };
    let mut t = vec![0.0];
    for i in 0..segs {
        let j = (i + 1) % n;
        let l = dist(pts[i], pts[j]);
        if !(l > 1e-9 * tr.size) {
            return Err(fail_n("nurbs.err.onsurf_same", "n", (j + 1) as f64));
        }
        for (k, on, span) in [(0usize, tr.closed_u, tr.ub - tr.ua), (1, tr.closed_v, tr.vb - tr.va)] {
            if on && (uv[j][k] - uv[i][k]).abs() > span * (0.5 + 1e-9) {
                return Err(Fail::with(
                    "nurbs.err.onsurf_seam",
                    vec![("n", FailVar::Num((i + 1) as f64)), ("m", FailVar::Num((j + 1) as f64))],
                ));
            }
        }
        t.push(t[i] + l);
    }
    let col = |k: usize| -> Vec<f64> { uv.iter().map(|q| q[k]).collect() };
    let m0 = slopes(&t, &col(0), closed, d0.map(|d| d[0]), dn.map(|d| d[0]))?;
    let m1 = slopes(&t, &col(1), closed, d0.map(|d| d[1]), dn.map(|d| d[1]))?;
    let mut path = Path { t, segs, n, uv: uv.to_vec(), m: [m0, m1], dd0, ddn };
    let lim = [[tr.ua, tr.ub], [tr.va, tr.vb]];
    for pass in 0..60 {
        let mut out = false;
        for i in 0..segs {
            for k in 0..2 {
                let (a, b) = (lim[k][0], lim[k][1]);
                let eps = 1e-9 * (b - a);
                for q in 1..48 {
                    let x = path.seg(i, k, (path.t[i + 1] - path.t[i]) * q as f64 / 48.0)[0];
                    if x >= a - eps && x <= b + eps {
                        continue;
                    }
                    let j = (i + 1) % n;
                    let pinned = |e: usize| !closed && ((e == 0 && d0.is_some()) || (e == n - 1 && dn.is_some()));
                    if !pinned(i) {
                        path.m[k][i] *= 0.6;
                    }
                    if !pinned(j) {
                        path.m[k][j] *= 0.6;
                    }
                    if pinned(i) && pinned(j) {
                        return Err(fail_n("nurbs.err.onsurf_runs_off", "n", (i + 1) as f64));
                    }
                    out = true;
                    break;
                }
            }
        }
        if !out {
            break;
        }
        if pass == 59 {
            return Err(fail_n("nurbs.err.onsurf_runs_off", "n", 1.0));
        }
    }
    Ok(path)
}

/// The places (in one stretch's own parameter) where the path crosses a knot line of the surface.
fn crossings(sf: &Surface, tr: &Traits, path: &Path, i: usize) -> Vec<f64> {
    let h = path.t[i + 1] - path.t[i];
    let mut cuts: Vec<f64> = Vec::new();
    let uniq = |ks: &[f64]| -> Vec<f64> {
        let mut o: Vec<f64> = Vec::new();
        for k in ks {
            if !o.contains(k) {
                o.push(*k);
            }
        }
        if o.len() >= 2 { o[1..o.len() - 1].to_vec() } else { Vec::new() }
    };
    let lines = [uniq(&sf.knots_u), uniq(&sf.knots_v)];
    let mut prev = path.at(tr, i, 0.0);
    let mut x0 = 0.0;
    for q in 1..=48 {
        let x1 = h * q as f64 / 48.0;
        let cur = path.at(tr, i, x1);
        for k in 0..2 {
            let get = |p: &At| if k == 1 { p.v } else { p.u };
            for knot in &lines[k] {
                if (get(&prev) - knot) * (get(&cur) - knot) >= 0.0 {
                    continue;
                }
                let (mut lo, mut hi) = (x0, x1);
                for _ in 0..50 {
                    let md = (lo + hi) / 2.0;
                    if (get(&path.at(tr, i, lo)) - knot) * (get(&path.at(tr, i, md)) - knot) <= 0.0 {
                        hi = md;
                    } else {
                        lo = md;
                    }
                }
                cuts.push(lo);
            }
        }
        prev = cur;
        x0 = x1;
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let all = cuts.clone();
    cuts.iter()
        .enumerate()
        .filter(|(k, x)| **x > 1e-9 * h && **x < h * (1.0 - 1e-9) && (*k == 0 || **x - all[*k - 1] > 1e-9 * h))
        .map(|(_, x)| *x)
        .collect()
}

fn bend(d: &[Vec<P3>], p: f64, q: f64) -> P3 {
    add(add(mul(d[2][0], p * p), mul(d[1][1], 2.0 * p * q)), mul(d[0][2], q * q))
}

fn true_curvature(sf: &Surface, tr: &Traits, path: &Path, i: usize, x: f64) -> P3 {
    let cc = path.at(tr, i, x);
    let e = 1e-9 * (path.t[i + 1] - path.t[i]);
    let near = path.at(tr, i, if x > 0.0 { x - e } else { x + e });
    let d = s::derivs(sf, near.u, near.v, 2);
    let d1 = add(mul(d[1][0], cc.du), mul(d[0][1], cc.dv));
    let d2 = add(bend(&d, cc.du, cc.dv), add(mul(d[1][0], cc.ddu), mul(d[0][1], cc.ddv)));
    let l2 = dot(d1, d1);
    mul(sub(d2, mul(d1, dot(d2, d1) / l2)), 1.0 / l2)
}

fn end_curvature(a: P3, b: P3, cc: P3) -> P3 {
    let e1 = sub(b, a);
    let l2 = dot(e1, e1);
    let d2 = add(sub(cc, mul(b, 2.0)), a);
    mul(sub(d2, mul(e1, dot(d2, e1) / l2)), 2.0 / (3.0 * l2))
}

struct Pieces<'a> {
    sf: &'a Surface,
    tr: &'a Traits,
    path: &'a Path,
    tol: f64,
    closed: bool,
    beziers: Vec<[P3; 4]>,
    breaks: Vec<f64>,
    deviation: f64,
}

impl Pieces<'_> {
    fn at(&self, i: usize, x: f64) -> Result<P3, Fail> {
        let cc = self.path.at(self.tr, i, x);
        let p = s::point(self.sf, cc.u, cc.v);
        if near_pole(self.tr, p, self.tol) {
            return Err(fail("nurbs.err.onsurf_pole"));
        }
        Ok(p)
    }
    fn tan(&self, i: usize, x: f64) -> P3 {
        let cc = self.path.at(self.tr, i, x);
        let d = s::derivs(self.sf, cc.u, cc.v, 1);
        add(mul(d[1][0], cc.du), mul(d[0][1], cc.dv))
    }
    fn piece(&mut self, i: usize, h: f64, a: f64, b: f64, depth: usize) -> Result<(), Fail> {
        let l = b - a;
        let e = 1e-9 * l;
        let p0 = self.at(i, a)?;
        let p3 = self.at(i, b)?;
        let p1 = add(p0, mul(self.tan(i, a + e), l / 3.0));
        let p2 = sub(p3, mul(self.tan(i, b - e), l / 3.0));
        let mut err = 0.0;
        for f in [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875] {
            let g = 1.0 - f;
            let q = self.at(i, a + l * f)?;
            let z: Vec<f64> =
                (0..3).map(|k| g * g * g * p0[k] + 3.0 * g * g * f * p1[k] + 3.0 * g * f * f * p2[k] + f * f * f * p3[k]).collect();
            err = js::max(err, v::dist(&q, &z));
        }
        let mut bent = false;
        if !self.closed && l > 2e-4 * self.tr.size {
            let cases = [(i == 0 && a == 0.0, 0.0, p0, p1, p2), (i == self.path.segs - 1 && b == h, h, p3, p2, p1)];
            for (mine, x, q0, q1, q2) in cases {
                if !mine {
                    continue;
                }
                let want = true_curvature(self.sf, self.tr, self.path, i, x);
                if dist(end_curvature(q0, q1, q2), want) > 1e-3 * js::max(len(want), 0.1 / self.tr.size) {
                    bent = true;
                }
            }
        }
        if (err > self.tol * 0.8 || bent) && depth < 16 && self.beziers.len() < 20000 {
            let md = (a + b) / 2.0;
            self.piece(i, h, a, md, depth + 1)?;
            self.piece(i, h, md, b, depth + 1)?;
            return Ok(());
        }
        self.deviation = js::max(self.deviation, err);
        self.beziers.push([p0, p1, p2, p3]);
        self.breaks.push(self.path.t[i] + b);
        Ok(())
    }
}

/// `toCurve(s, T, path, tol, closed)`: S(c(t)) of the path as one cubic NURBS curve within `tol`.
fn to_curve(sf: &Surface, tr: &Traits, path: &Path, tol: f64, closed: bool) -> Result<(Curve, f64), Fail> {
    let mut ps = Pieces { sf, tr, path, tol, closed, beziers: Vec::new(), breaks: vec![0.0], deviation: 0.0 };
    for i in 0..path.segs {
        let h = path.t[i + 1] - path.t[i];
        let mut stops = vec![0.0];
        stops.extend(crossings(sf, tr, path, i));
        stops.push(h);
        for k in 0..stops.len() - 1 {
            ps.piece(i, h, stops[k], stops[k + 1], 0)?;
        }
    }
    if ps.deviation > tol {
        return Err(fail_n("nurbs.err.onsurf_tol", "tol", tol));
    }
    let breaks = ps.breaks;
    let end = breaks[breaks.len() - 1];
    let mut knots = vec![0.0; 4];
    for k in 1..breaks.len().saturating_sub(1) {
        knots.extend([breaks[k], breaks[k], breaks[k]]);
    }
    knots.extend([end; 4]);
    let mut cvs = vec![ps.beziers[0][0]];
    for b in &ps.beziers {
        cvs.extend([b[1], b[2], b[3]]);
    }
    let mut curve = Curve { deg: 3, knots, cvs, w: None };
    for k in 1..breaks.len().saturating_sub(1) {
        curve = c::remove_knot(&curve, breaks[k], 1, 1e-10 * tr.size).curve;
    }
    Ok((curve, ps.deviation))
}

/// An end of another curve that the new curve starts from or ends on: `{ curve, end: 'start' | 'end', cont: 'G0' | 'G1' | 'G2' }`.
#[derive(Clone, Debug)]
pub struct EndMatch<'a> {
    pub curve: &'a Curve,
    pub end: &'a str,
    pub cont: &'a str,
}

struct Hand {
    p: P3,
    uv: [f64; 2],
    dir: Option<[f64; 2]>,
    dd: Option<[f64; 2]>,
    want: Option<P3>,
}

fn hand_over(sf: &Surface, tr: &Traits, m: Option<&EndMatch>, arrive: bool, tol: f64) -> Result<Option<Hand>, Fail> {
    let Some(m) = m else { return Ok(None) };
    let cv = m.curve;
    let (a, b) = c::domain(cv);
    let at_end = m.end == "end";
    let u = if at_end { b } else { a };
    let p = c::point(cv, u);
    let mut uv = uv_at(sf, p, js::max(tol, 0.01))?;
    if m.cont == "G0" {
        return Ok(Some(Hand { p, uv, dir: None, dd: None, want: None }));
    }
    let mut dir = norm(c::derivs(cv, if at_end { b - (b - a) * 1e-12 } else { a }, 1)[1]);
    if at_end == arrive {
        dir = mul(dir, -1.0);
    }
    let n = s::normal(sf, uv[0], uv[1]);
    let out = clamp(dot(dir, n).abs(), 0.0, 1.0).asin() * 180.0 / std::f64::consts::PI;
    if out > 0.5 {
        return Err(fail_n("nurbs.err.onsurf_tangent", "deg", r3(out)));
    }
    let dd0 = s::derivs(sf, uv[0], uv[1], 1);
    let flat = norm(sub(dir, mul(n, dot(dir, n))));
    let d = to_uv(dd0[1][0], dd0[0][1], flat).ok_or_else(|| fail("nurbs.err.onsurf_pole"))?;
    if m.cont != "G2" {
        return Ok(Some(Hand { p, uv, dir: Some(d), dd: None, want: None }));
    }
    let mut on = [0.0; 2];
    for (k, knots) in [&sf.knots_u, &sf.knots_v].iter().enumerate() {
        let span = if k == 1 { tr.vb - tr.va } else { tr.ub - tr.ua };
        if let Some(kn) = knots.iter().find(|x| (**x - uv[k]).abs() <= 1e-7 * span) {
            uv[k] = *kn;
        }
        on[k] =
            uv[k] + (if d[k].abs() * tr.size > 1e-9 * span { js::sign(d[k]) * (if arrive { -1e-9 } else { 1e-9 }) * span } else { 0.0 });
    }
    let t = norm(flat);
    let side = v::cross(n, t);
    let aa = bend(&s::derivs(sf, on[0], on[1], 2), d[0], d[1]);
    let want = c::curvature_vector(cv, u);
    let have = dot(aa, n);
    let across = dot(want, side);
    let got = add(mul(n, have), mul(side, across));
    let size = js::max(len(want), have.abs());
    if dist(got, want) > js::max(0.009 * size, 0.5 * STRAIGHT / tr.size) {
        return Err(Fail::with("nurbs.err.onsurf_curv", vec![("want", FailVar::Num(r6(dot(want, n)))), ("have", FailVar::Num(r6(have)))]));
    }
    let dd = to_uv(dd0[1][0], dd0[0][1], sub(mul(side, across), aa));
    Ok(Some(Hand { p, uv, dir: Some(d), dd, want: Some(want) }))
}

fn clean_uv(tr: &Traits, q: &[f64; 2]) -> Result<[f64; 2], Fail> {
    if !q[0].is_finite() || !q[1].is_finite() {
        return Err(fail("nurbs.err.onsurf_points"));
    }
    Ok([clamp(q[0], tr.ua, tr.ub), clamp(q[1], tr.va, tr.vb)])
}

/// The curvature at a matched joint, read back from the two curves.
#[derive(Clone, Debug)]
pub struct Joint {
    pub side: &'static str,
    pub k: f64,
    pub mine: f64,
    pub percent: f64,
    pub straight: bool,
}

/// What `fitOnSurface` returns.
#[derive(Clone, Debug)]
pub struct OnSurfaceFit {
    pub curve: Curve,
    pub uv: Vec<[f64; 2]>,
    pub deviation: f64,
    pub closed: bool,
    pub length: f64,
    pub joints: Vec<Joint>,
}

/// `fitOnSurface(s, uv, { tol, closed, start, end })`.
pub fn fit_on_surface(
    sf: &Surface,
    uv: &[[f64; 2]],
    tol: f64,
    closed: bool,
    start: Option<&EndMatch>,
    end: Option<&EndMatch>,
) -> Result<OnSurfaceFit, Fail> {
    if !(tol >= 1e-6 && tol <= 1000.0) {
        return Err(fail_n("nurbs.err.onsurf_tol", "tol", tol));
    }
    if uv.len() > MAX_POINTS {
        return Err(fail("nurbs.err.onsurf_points"));
    }
    let tr = traits(sf);
    let mut pp: Vec<[f64; 2]> = Vec::with_capacity(uv.len());
    for q in uv {
        pp.push(clean_uv(&tr, q)?);
    }
    if closed && (start.is_some() || end.is_some()) {
        return Err(fail("nurbs.err.onsurf_closed_match"));
    }
    let a = hand_over(sf, &tr, start, false, tol)?;
    let b = hand_over(sf, &tr, end, true, tol)?;
    let pin = |pp: &mut Vec<[f64; 2]>, h: &Option<Hand>, at: usize| {
        let Some(h) = h else { return };
        let near = if at == 0 { 1 } else { pp.len().wrapping_sub(2) };
        let last = if at == 0 { 0 } else { pp.len().wrapping_sub(1) };
        let (Some(pl), Some(pn)) = (pp.get(last), pp.get(near).or(pp.get(last))) else {
            if at == 0 {
                pp.insert(0, h.uv)
            } else {
                pp.push(h.uv)
            }
            return;
        };
        let d = dist(s::point(sf, pl[0], pl[1]), h.p);
        let chord = if pp.len() > 1 { dist(s::point(sf, pn[0], pn[1]), h.p) } else { d };
        if d <= 0.05 * chord {
            pp[last] = h.uv;
        } else if at == 0 {
            pp.insert(0, h.uv);
        } else {
            pp.push(h.uv);
        }
    };
    pin(&mut pp, &a, 0);
    pin(&mut pp, &b, 1);
    let need = if closed { 3 } else { 2 };
    if pp.len() < need {
        return Err(fail_n("nurbs.err.onsurf_few", "n", need as f64));
    }
    for q in &pp {
        if near_pole(&tr, s::point(sf, q[0], q[1]), tol) {
            return Err(fail("nurbs.err.onsurf_pole"));
        }
    }
    let path = uv_path(
        sf,
        &tr,
        &pp,
        closed,
        a.as_ref().and_then(|h| h.dir),
        b.as_ref().and_then(|h| h.dir),
        a.as_ref().and_then(|h| h.dd),
        b.as_ref().and_then(|h| h.dd),
    )?;
    let (curve, deviation) = to_curve(sf, &tr, &path, tol, closed)?;
    let mut joints = Vec::new();
    for (side, h) in [("start", &a), ("end", &b)] {
        let Some(want) = h.as_ref().and_then(|h| h.want) else { continue };
        let (lo, hi) = c::domain(&curve);
        let mine = c::curvature_vector(&curve, if side == "start" { lo } else { hi });
        let k = len(want);
        let diff = dist(mine, want);
        let straight = k * tr.size <= STRAIGHT;
        if if straight { diff * tr.size > STRAIGHT } else { diff > 0.01 * k } {
            return Err(Fail::with("nurbs.err.onsurf_curv_miss", vec![("side", FailVar::Text(side.to_string()))]));
        }
        joints.push(Joint { side, k, mine: len(mine), percent: if straight { 0.0 } else { 100.0 * diff / k }, straight });
    }
    let length = c::arc_length(&curve, None, None);
    Ok(OnSurfaceFit { curve, uv: pp, deviation, closed, length, joints })
}

// ------------------------------------------------------------------------------------------------ offset along the surface

struct Walked {
    u: f64,
    v: f64,
    p: P3,
}

fn walk(sf: &Surface, tr: &Traits, u: f64, vv: f64, dir: P3, length: f64, n: usize) -> Result<Walked, Fail> {
    let d0 = s::derivs(sf, u, vv, 1);
    let dd = to_uv(d0[1][0], d0[0][1], dir).ok_or_else(|| fail("nurbs.err.onsurf_pole"))?;
    let f = |y: [f64; 4]| -> Result<[f64; 4], Fail> {
        let d = s::derivs(sf, clamp(y[0], tr.ua, tr.ub), clamp(y[1], tr.va, tr.vb), 2);
        let (p, q) = (y[2], y[3]);
        let a = bend(&d, p, q);
        let k = to_uv(d[1][0], d[0][1], a).ok_or_else(|| fail("nurbs.err.onsurf_pole"))?;
        Ok([p, q, -k[0], -k[1]])
    };
    let mut y = [u, vv, dd[0], dd[1]];
    let h = length / n as f64;
    let addk = |a: [f64; 4], b: [f64; 4], k: f64| -> [f64; 4] { [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k, a[3] + b[3] * k] };
    for _ in 0..n {
        let k1 = f(y)?;
        let k2 = f(addk(y, k1, h / 2.0))?;
        let k3 = f(addk(y, k2, h / 2.0))?;
        let k4 = f(addk(y, k3, h))?;
        for j in 0..4 {
            y[j] += h / 6.0 * (k1[j] + 2.0 * k2[j] + 2.0 * k3[j] + k4[j]);
        }
        for (j, a, b, shut) in [(0usize, tr.ua, tr.ub, tr.closed_u), (1, tr.va, tr.vb, tr.closed_v)] {
            let eps = 1e-7 * (b - a);
            if y[j] < a - eps || y[j] > b + eps {
                return Err(fail(if shut { "nurbs.err.onsurf_offset_seam" } else { "nurbs.err.onsurf_offset_off" }));
            }
        }
    }
    let uu = clamp(y[0], tr.ua, tr.ub);
    let vv2 = clamp(y[1], tr.va, tr.vb);
    Ok(Walked { u: uu, v: vv2, p: s::point(sf, uu, vv2) })
}

/// What `offsetOnSurface` returns.
#[derive(Clone, Debug)]
pub struct OffsetOnSurface {
    pub curve: Curve,
    pub deviation: f64,
    pub closed: bool,
    pub length: f64,
}

/// `offsetOnSurface(s, curve, distance, { tol })`: every point is `distance` mm away along the surface (positive = left of the
/// curve's direction, seen from the surface's front).
pub fn offset_on_surface(sf: &Surface, cv: &Curve, distance: f64, tol: f64) -> Result<OffsetOnSurface, Fail> {
    if !(tol >= 1e-6 && tol <= 1000.0) {
        return Err(fail_n("nurbs.err.onsurf_tol", "tol", tol));
    }
    if !distance.is_finite() || distance == 0.0 {
        return Err(fail("nurbs.err.onsurf_distance"));
    }
    let tr = traits(sf);
    let (a, b) = c::domain(cv);
    let (e0, e1) = c::ends_of(cv);
    let closed = dist(e0, e1) <= js::max(tol, 1e-9 * tr.size);
    let mut inner: Vec<f64> = Vec::new();
    for k in &cv.knots {
        if !inner.contains(k) && *k > a && *k < b {
            inner.push(*k);
        }
    }
    let dir_at = |t: f64| norm(c::derivs(cv, t, 1)[1]);
    let cosv = (std::f64::consts::PI / 360.0).cos();
    for k in &inner {
        if dot(dir_at(k - (b - a) * 1e-10), dir_at(k + (b - a) * 1e-10)) < cosv {
            return Err(fail("nurbs.err.onsurf_offset_corner"));
        }
    }
    if closed && dot(dir_at(a), dir_at(b)) < cosv {
        return Err(fail("nurbs.err.onsurf_offset_corner"));
    }
    struct One {
        uv: [f64; 2],
        p: P3,
        foot: (f64, f64),
        on: P3,
    }
    let one = |t: f64, uv0: Option<(f64, f64)>| -> Result<One, Fail> {
        let p = c::point(cv, t);
        let r = s::closest_point(sf, p, uv0);
        let q = if r.3 > js::max(tol, 0.01) { s::closest_point(sf, p, None) } else { r };
        if q.3 > js::max(2.0 * tol, 0.05) {
            return Err(Fail::with(
                "nurbs.err.onsurf_off",
                vec![("mm", FailVar::Num(r3(q.3))), ("tol", FailVar::Num(js::max(2.0 * tol, 0.05)))],
            ));
        }
        let n = s::normal(sf, q.0, q.1);
        let d = dir_at(t);
        let flat = sub(d, mul(n, dot(n, d)));
        let side = mul(norm(v::cross(n, flat)), js::sign(distance));
        let mut prev = walk(sf, &tr, q.0, q.1, side, distance.abs(), 8)?;
        let mut got = Walked { u: prev.u, v: prev.v, p: prev.p };
        let mut k = 16;
        while k <= 1024 {
            got = walk(sf, &tr, q.0, q.1, side, distance.abs(), k)?;
            if dist(got.p, prev.p) <= tol / 50.0 {
                break;
            }
            prev = Walked { u: got.u, v: got.v, p: got.p };
            k *= 2;
        }
        if near_pole(&tr, got.p, tol) {
            return Err(fail("nurbs.err.onsurf_pole"));
        }
        Ok(One { uv: [got.u, got.v], p: got.p, foot: (q.0, q.1), on: p })
    };
    let mut nn = js::min(64.0, js::max(16.0, (inner.len() + 1) as f64)) as usize;
    loop {
        let mut list: Vec<One> = Vec::new();
        let mut uv0: Option<(f64, f64)> = None;
        let count = if closed { nn } else { nn + 1 };
        for i in 0..count {
            let x = one(a + (b - a) * i as f64 / nn as f64, uv0)?;
            uv0 = Some(x.foot);
            list.push(x);
        }
        let lim = list.len() + if closed { 1 } else { 0 };
        let mut i = 0;
        while i + 1 < lim {
            let p = &list[i];
            let q = &list[(i + 1) % list.len()];
            if !(dot(sub(q.p, p.p), sub(q.on, p.on)) > 0.0) {
                return Err(fail_n("nurbs.err.onsurf_offset_fold", "mm", distance.abs()));
            }
            i += 1;
        }
        let uvs: Vec<[f64; 2]> = list.iter().map(|x| x.uv).collect();
        let path = uv_path(sf, &tr, &uvs, closed, None, None, None, None)?;
        let (curve, deviation) = to_curve(sf, &tr, &path, tol / 2.0, closed)?;
        let mut worst = 0.0;
        for i in 0..nn {
            let x = one(a + (b - a) * (i as f64 + 0.5) / nn as f64, Some(list[i].foot))?;
            worst = js::max(worst, c::closest_param(&curve, x.p, None).2);
        }
        if worst <= tol {
            let length = c::arc_length(&curve, None, None);
            return Ok(OffsetOnSurface { curve, deviation: js::max(worst, deviation), closed, length });
        }
        if nn >= 512 {
            return Err(fail_n("nurbs.err.onsurf_tol", "tol", tol));
        }
        nn *= 2;
    }
}

// ------------------------------------------------------------------------------------------------ the record kept on a curve

/// The record kept on a curve item so its points can be moved again (`cleanOn`).
#[derive(Clone, Debug, PartialEq)]
pub struct On {
    pub surface: String,
    pub uv: Option<Vec<[f64; 2]>>,
    pub closed: bool,
    pub tol: f64,
    pub start_to: Option<String>,
    pub start_match: Option<String>,
    pub end_to: Option<String>,
    pub end_match: Option<String>,
}

fn is_id(s: &str) -> bool {
    let n = s.chars().count();
    (1..=64).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}
fn is_end(s: &str) -> bool {
    [".start", ".end"].iter().any(|suf| s.strip_suffix(suf).is_some_and(is_id))
}

/// `cleanOn(x)`: untrusted `{ surface, uv?, closed?, tol?, startTo?, startMatch?, endTo?, endMatch? }`, or `None`.
pub fn clean_on(x: &Value) -> Option<On> {
    let o = x.as_object()?;
    let surface = o.get("surface")?.as_str()?;
    if !is_id(surface) {
        return None;
    }
    let mut out = On {
        surface: surface.to_string(),
        uv: None,
        closed: false,
        tol: 0.01,
        start_to: None,
        start_match: None,
        end_to: None,
        end_match: None,
    };
    if let Some(uv) = o.get("uv").and_then(|u| u.as_array())
        && uv.len() >= 2
        && uv.len() <= MAX_POINTS
    {
        let mut pts = Vec::with_capacity(uv.len());
        for q in uv {
            let Some(a) = q.as_array() else { return Some(out) };
            let (p0, p1) =
                (a.first().and_then(|v| v.as_f64()).filter(|v| v.is_finite()), a.get(1).and_then(|v| v.as_f64()).filter(|v| v.is_finite()));
            match (p0, p1) {
                (Some(p0), Some(p1)) => pts.push([p0, p1]),
                _ => return Some(out),
            }
        }
        out.uv = Some(pts);
        out.closed = o.get("closed").and_then(|v| v.as_bool()) == Some(true);
        out.tol = match o.get("tol").and_then(|v| v.as_f64()) {
            Some(t) if t.is_finite() && (1e-6..=1000.0).contains(&t) => t,
            _ => 0.01,
        };
        for side in ["start", "end"] {
            let to = o.get(&format!("{side}To")).and_then(|v| v.as_str());
            if let Some(to) = to.filter(|t| is_end(t)) {
                let m = o.get(&format!("{side}Match")).and_then(|v| v.as_str());
                let m = if matches!(m, Some("G0") | Some("G2")) { m.unwrap_or("G1") } else { "G1" };
                if side == "start" {
                    out.start_to = Some(to.to_string());
                    out.start_match = Some(m.to_string());
                } else {
                    out.end_to = Some(to.to_string());
                    out.end_match = Some(m.to_string());
                }
            }
        }
    }
    Some(out)
}
