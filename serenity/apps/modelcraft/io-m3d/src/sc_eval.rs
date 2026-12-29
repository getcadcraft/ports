//! io/sc/eval.js — cc-sc: points and first derivatives of every curve, surface and pcurve kind a `.sc` body record holds, in
//! 64-bit (millimeters, radians). Ported from `modelcraft-v0.17.0/app/io/sc/eval.js`: `curve_eval`, `pcurve_eval`,
//! `surface_eval` with the B-spline span/basis, the (rational) spline curve and tensor surface, the analytic frames, the
//! intersection curve (Newton on four surface parameters), the placed revolution, the numeric closest-point search and `solveN`.
//!
//! Records are the JSON values the `.sc` reader hands over (`kind`, `start`, `frame`, `knots`, …). Where the JS would throw a
//! `TypeError` on a malformed record (a missing frame, a vector that is not a list) this returns `ScError` with code
//! `type_error`; a field that is missing or not a number reads as NaN, as `undefined` does in the JS arithmetic. The JS answers
//! in reused `Float64Array`s; here every answer is a fresh array. A record missing a placed revolution's `matrix`, or a
//! frame's `origin`, is refused when the evaluator is made rather than at its first point.

use std::cell::RefCell;

use cc_m3d::js;
use cc_m3d::jsmath::{fd_cos, fd_sin};
use serde_json::Value;

/// `ScError`: a code and its fills.
#[derive(Clone, Debug, PartialEq)]
pub struct ScError {
    pub code: String,
    pub vars: Value,
}
type Res<T> = Result<T, ScError>;

fn fail<T>(code: &str, vars: Value) -> Res<T> {
    Err(ScError { code: code.to_string(), vars })
}
fn type_err<T>() -> Res<T> {
    fail("type_error", Value::Null)
}

pub const TAU: f64 = 2.0 * std::f64::consts::PI;
pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
pub fn dist(a: V3, b: V3) -> f64 {
    js::hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 0.0] }
}

/// `Float64Array` read: out of range is `undefined`, which computes as NaN.
fn g(a: &[f64], i: i64) -> f64 {
    usize::try_from(i).ok().and_then(|i| a.get(i)).copied().unwrap_or(f64::NAN)
}

// ---------------------------------------------------------------- record readers

fn field<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| !x.is_null())
}
fn numf(v: &Value, k: &str) -> f64 {
    field(v, k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn nums(v: Option<&Value>) -> Res<Vec<f64>> {
    match v {
        Some(Value::Array(a)) => Ok(a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()),
        _ => type_err(),
    }
}
fn v3(v: Option<&Value>) -> Res<V3> {
    let a = nums(v)?;
    Ok([g(&a, 0), g(&a, 1), g(&a, 2)])
}
fn rows(v: Option<&Value>) -> Res<Vec<Vec<f64>>> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|r| nums(Some(r))).collect(),
        _ => type_err(),
    }
}
fn kind_of(v: &Value) -> String {
    match field(v, "kind") {
        Some(Value::String(s)) => s.clone(),
        Some(x) => x.to_string(),
        None => "undefined".to_string(),
    }
}

// ---------------------------------------------------------------- B-spline basis

fn span(u: &[f64], p: i64, n: i64, t: f64) -> i64 {
    if t >= g(u, n) {
        let mut s = n - 1;
        while s > p && g(u, s) == g(u, s + 1) {
            s -= 1;
        }
        return s;
    }
    if t <= g(u, p) {
        let mut s = p;
        while s < n - 1 && g(u, s) == g(u, s + 1) {
            s += 1;
        }
        return s;
    }
    let (mut lo, mut hi) = (p, n);
    while hi - lo > 1 {
        let m = (lo + hi) >> 1;
        if t < g(u, m) {
            hi = m;
        } else {
            lo = m;
        }
    }
    lo
}

/// The p+1 non-zero basis functions at t into `nn` and their first derivatives into `dd`.
fn basis(u: &[f64], p: usize, s: i64, t: f64, nn: &mut [f64], dd: &mut [f64], left: &mut [f64], right: &mut [f64]) {
    nn[0] = 1.0;
    let mut prev: Vec<f64> = Vec::new();
    for j in 1..=p {
        if j == p {
            prev = nn[..p].to_vec();
        }
        left[j] = t - g(u, s + 1 - j as i64);
        right[j] = g(u, s + j as i64) - t;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let temp = if den != 0.0 { nn[r] / den } else { 0.0 };
            nn[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        nn[j] = saved;
    }
    for r in 0..=p {
        let i = s - p as i64 + r as i64;
        let mut d = 0.0;
        if r > 0 {
            let den = g(u, i + p as i64) - g(u, i);
            if den != 0.0 {
                d += prev[r - 1] / den;
            }
        }
        if r < p {
            let den = g(u, i + p as i64 + 1) - g(u, i + 1);
            if den != 0.0 {
                d -= prev[r] / den;
            }
        }
        dd[r] = p as f64 * d;
    }
}

fn flat(rows: &[Vec<f64>], rational: bool, dim: usize) -> Vec<f64> {
    let mut out = vec![0.0; rows.len() * 4];
    for (i, r) in rows.iter().enumerate() {
        out[i * 4] = g(r, 0);
        out[i * 4 + 1] = g(r, 1);
        out[i * 4 + 2] = if dim == 3 { g(r, 2) } else { 0.0 };
        out[i * 4 + 3] = if rational { g(r, dim as i64) } else { 1.0 };
    }
    out
}

/// `splineCurve`: a (rational) B-spline curve in 2 or 3 dimensions.
#[derive(Clone, Debug)]
pub struct SplineCurve {
    pub degree: usize,
    pub domain: [f64; 2],
    pub breaks: Vec<f64>,
    u: Vec<f64>,
    p: Vec<f64>,
    n: i64,
}

pub fn spline_curve(knots: &[f64], rows: &[Vec<f64>], rational: bool, dim: usize) -> Res<SplineCurve> {
    let n = rows.len() as i64;
    let deg = knots.len() as i64 - n - 1;
    if deg < 0 {
        return type_err();
    }
    let p = deg as usize;
    let pts = flat(rows, rational, dim);
    let lo = g(knots, deg);
    let hi = g(knots, n);
    let mut breaks = vec![lo];
    for i in deg + 1..=n {
        if g(knots, i) > breaks[breaks.len() - 1] {
            breaks.push(g(knots, i));
        }
    }
    Ok(SplineCurve { degree: p, domain: [lo, hi], breaks, u: knots.to_vec(), p: pts, n })
}

impl SplineCurve {
    /// `[x, y, z, dx, dy, dz]` at t (t clamped into the domain).
    pub fn d(&self, t: f64) -> [f64; 6] {
        let p = self.degree;
        let (lo, hi) = (g(&self.u, p as i64), g(&self.u, self.n));
        let tt = if t < lo {
            lo
        } else if t > hi {
            hi
        } else {
            t
        };
        let s = span(&self.u, p as i64, self.n, tt);
        let (mut nn, mut dd, mut l, mut r) = (vec![0.0; p + 1], vec![0.0; p + 1], vec![0.0; p + 1], vec![0.0; p + 1]);
        basis(&self.u, p, s, tt, &mut nn, &mut dd, &mut l, &mut r);
        let (mut x, mut y, mut z, mut w, mut dx, mut dy, mut dz, mut dw) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for r in 0..=p {
            let o = (s - p as i64 + r as i64) * 4;
            let (a, b) = (nn[r], dd[r]);
            let (p0, p1, p2, p3) = (g(&self.p, o), g(&self.p, o + 1), g(&self.p, o + 2), g(&self.p, o + 3));
            x += a * p0;
            y += a * p1;
            z += a * p2;
            w += a * p3;
            dx += b * p0;
            dy += b * p1;
            dz += b * p2;
            dw += b * p3;
        }
        let (cx, cy, cz) = (x / w, y / w, z / w);
        [cx, cy, cz, (dx - dw * cx) / w, (dy - dw * cy) / w, (dz - dw * cz) / w]
    }
}

/// `splineSurface`: a tensor-product (rational) B-spline surface; `rows[i][j]`, i along u.
#[derive(Clone, Debug)]
pub struct SplineSurface {
    uk: Vec<f64>,
    vk: Vec<f64>,
    p: Vec<f64>,
    nu: i64,
    nv: i64,
    deg_u: usize,
    deg_v: usize,
    closed_u: bool,
    closed_v: bool,
}

fn splines_surface(uk: &[f64], vk: &[f64], rows_: &[Vec<Vec<f64>>], rational: bool) -> Res<(SplineSurface, Vec<f64>, Vec<f64>)> {
    let nu = rows_.len() as i64;
    let Some(first) = rows_.first() else { return type_err() };
    let nv = first.len() as i64;
    let (pd, qd) = (uk.len() as i64 - nu - 1, vk.len() as i64 - nv - 1);
    if pd < 0 || qd < 0 {
        return type_err();
    }
    let (p, q) = (pd as usize, qd as usize);
    let mut pts = vec![0.0; (nu * nv * 4) as usize];
    for (i, r) in rows_.iter().enumerate() {
        let f = flat(r, rational, 3);
        for (k, v) in f.iter().enumerate() {
            if let Some(slot) = pts.get_mut(i * nv as usize * 4 + k) {
                *slot = *v;
            }
        }
    }
    let mut ext: f64 = 0.0;
    for k in (0..pts.len()).step_by(4) {
        ext = js::max(ext, (pts[k] / pts[k + 3]).abs());
        ext = js::max(ext, (pts[k + 1] / pts[k + 3]).abs());
        ext = js::max(ext, (pts[k + 2] / pts[k + 3]).abs());
    }
    let eps = 1e-9 * js::max(1.0, ext);
    let same = |a: i64, b: i64| -> bool {
        for c in 0..4 {
            if (g(&pts, a + c) - g(&pts, b + c)).abs() > eps {
                return false;
            }
        }
        true
    };
    let clamped = |k: &[f64], deg: i64, count: i64| g(k, 0) == g(k, deg) && g(k, count) == g(k, count + deg);
    let mut closed_u = clamped(uk, pd, nu) && nu > 2;
    let mut closed_v = clamped(vk, qd, nv) && nv > 2;
    let mut j = 0;
    while closed_u && j < nv {
        if !same(j * 4, ((nu - 1) * nv + j) * 4) {
            closed_u = false;
        }
        j += 1;
    }
    let mut i = 0;
    while closed_v && i < nu {
        if !same(i * nv * 4, (i * nv + nv - 1) * 4) {
            closed_v = false;
        }
        i += 1;
    }
    let breaks_of = |k: &[f64], deg: i64, count: i64| {
        let mut b = vec![g(k, deg)];
        for i in deg + 1..=count {
            if g(k, i) > b[b.len() - 1] {
                b.push(g(k, i));
            }
        }
        b
    };
    let bu = breaks_of(uk, pd, nu);
    let bv = breaks_of(vk, qd, nv);
    Ok((SplineSurface { uk: uk.to_vec(), vk: vk.to_vec(), p: pts, nu, nv, deg_u: p, deg_v: q, closed_u, closed_v }, bu, bv))
}

fn wrap(t: f64, a: f64, b: f64, closed: bool) -> f64 {
    if t >= a && t <= b {
        return t;
    }
    if !closed {
        return if t < a { a } else { b };
    }
    let per = b - a;
    a + (((t - a) % per) + per) % per
}

impl SplineSurface {
    fn dom(&self) -> ([f64; 2], [f64; 2]) {
        ([g(&self.uk, self.deg_u as i64), g(&self.uk, self.nu)], [g(&self.vk, self.deg_v as i64), g(&self.vk, self.nv)])
    }
    /// `[p(3), du(3), dv(3)]`.
    pub fn d(&self, u: f64, v: f64) -> [f64; 9] {
        let (p, q) = (self.deg_u, self.deg_v);
        let (du_, dv_) = self.dom();
        let uu = wrap(u, du_[0], du_[1], self.closed_u);
        let vv = wrap(v, dv_[0], dv_[1], self.closed_v);
        let su = span(&self.uk, p as i64, self.nu, uu);
        let sv = span(&self.vk, q as i64, self.nv, vv);
        let m = p.max(q) + 1;
        let (mut nu_, mut du, mut nv_, mut dv) = (vec![0.0; p + 1], vec![0.0; p + 1], vec![0.0; q + 1], vec![0.0; q + 1]);
        let (mut l, mut r) = (vec![0.0; m], vec![0.0; m]);
        basis(&self.uk, p, su, uu, &mut nu_, &mut du, &mut l, &mut r);
        basis(&self.vk, q, sv, vv, &mut nv_, &mut dv, &mut l, &mut r);
        let (mut x, mut y, mut z, mut w, mut xu, mut yu, mut zu, mut wu, mut xv, mut yv, mut zv, mut wv) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for a in 0..=p {
            let (mut tx, mut ty, mut tz, mut tw, mut vx, mut vy, mut vz, mut vw) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            let mut o = ((su - p as i64 + a as i64) * self.nv + sv - q as i64) * 4;
            for b in 0..=q {
                let (n, mm) = (nv_[b], dv[b]);
                let (p0, p1, p2, p3) = (g(&self.p, o), g(&self.p, o + 1), g(&self.p, o + 2), g(&self.p, o + 3));
                tx += n * p0;
                ty += n * p1;
                tz += n * p2;
                tw += n * p3;
                vx += mm * p0;
                vy += mm * p1;
                vz += mm * p2;
                vw += mm * p3;
                o += 4;
            }
            let (n, mm) = (nu_[a], du[a]);
            x += n * tx;
            y += n * ty;
            z += n * tz;
            w += n * tw;
            xu += mm * tx;
            yu += mm * ty;
            zu += mm * tz;
            wu += mm * tw;
            xv += n * vx;
            yv += n * vy;
            zv += n * vz;
            wv += n * vw;
        }
        let (cx, cy, cz) = (x / w, y / w, z / w);
        [cx, cy, cz, (xu - wu * cx) / w, (yu - wu * cy) / w, (zu - wu * cz) / w, (xv - wv * cx) / w, (yv - wv * cy) / w, (zv - wv * cz) / w]
    }
}

// ---------------------------------------------------------------- analytic frames

#[derive(Clone, Copy, Debug)]
struct Frame {
    o: V3,
    x: V3,
    y: V3,
    z: V3,
}
fn frame_of(f: Option<&Value>) -> Res<Frame> {
    let Some(f) = f.filter(|f| f.is_object()) else { return type_err() };
    let (x, y) = (v3(f.get("x_axis"))?, v3(f.get("y_axis"))?);
    Ok(Frame { o: v3(f.get("origin"))?, x, y, z: cross(x, y) })
}
impl Frame {
    fn out3(&self, a: f64, b: f64, c: f64) -> V3 {
        let (o, x, y, z) = (self.o, self.x, self.y, self.z);
        [o[0] + a * x[0] + b * y[0] + c * z[0], o[1] + a * x[1] + b * y[1] + c * z[1], o[2] + a * x[2] + b * y[2] + c * z[2]]
    }
    fn vec3(&self, a: f64, b: f64, c: f64) -> V3 {
        let (x, y, z) = (self.x, self.y, self.z);
        [a * x[0] + b * y[0] + c * z[0], a * x[1] + b * y[1] + c * z[1], a * x[2] + b * y[2] + c * z[2]]
    }
}
/// `local(F, p)`: p in the frame's coordinates.
fn local(f: &Frame, p: V3) -> V3 {
    let d = sub(p, f.o);
    [dot(d, f.x), dot(d, f.y), dot(d, f.z)]
}

// ---------------------------------------------------------------- curves

enum CurveImp {
    Line { start: V3, v: V3 },
    Ellipse { f: Frame, a: f64, b: f64 },
    Polyline { pts: Vec<V3> },
    Spline(SplineCurve),
    Intersection { lead: Box<Curve>, a: Box<Surface>, b: Box<Surface>, tol: f64, warm: RefCell<Option<([f64; 3], [f64; 4])>> },
}

/// `curveEval(record)`.
pub struct Curve {
    pub kind: String,
    pub domain: Option<[f64; 2]>,
    pub period: f64,
    pub breaks: Option<Vec<f64>>,
    imp: CurveImp,
}

/// `solveN(J, F)`: J x = F by partial pivoting; None when singular.
pub fn solve_n(j: &[Vec<f64>], f: &[f64]) -> Option<Vec<f64>> {
    let n = f.len();
    let mut m: Vec<Vec<f64>> = j.iter().enumerate().map(|(i, r)| r.iter().copied().chain(std::iter::once(f[i])).collect()).collect();
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        if m[p][c].abs() < 1e-14 {
            return None;
        }
        m.swap(c, p);
        for r in c + 1..n {
            let fct = m[r][c] / m[c][c];
            for k in c..=n {
                let t = m[c][k];
                m[r][k] -= fct * t;
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let mut s = m[r][n];
        for k in r + 1..n {
            s -= m[r][k] * x[k];
        }
        x[r] = s / m[r][r];
    }
    Some(x)
}

pub fn curve_eval(c: &Value, depth: u32) -> Res<Curve> {
    if depth > 16 {
        return fail("ccsc.err.depth", Value::Null);
    }
    let kind = kind_of(c);
    let mut cv = match kind.as_str() {
        "line" => {
            let (s, e) = (v3(c.get("start"))?, v3(c.get("end"))?);
            Curve { kind: String::new(), domain: None, period: 0.0, breaks: None, imp: CurveImp::Line { start: s, v: sub(e, s) } }
        }
        "circle" | "ellipse" => {
            let f = frame_of(c.get("frame"))?;
            let (a, b) = if kind == "circle" {
                let r = numf(c, "radius");
                (r, r)
            } else {
                let r = nums(c.get("radii"))?;
                (g(&r, 0), g(&r, 1))
            };
            Curve { kind: String::new(), domain: None, period: TAU, breaks: None, imp: CurveImp::Ellipse { f, a, b } }
        }
        "polyline" => {
            let pts: Vec<V3> = match c.get("points") {
                Some(Value::Array(a)) => a.iter().map(|p| v3(Some(p))).collect::<Res<_>>()?,
                _ => return type_err(),
            };
            let n = pts.len() as f64 - 1.0;
            Curve {
                kind: String::new(),
                domain: Some([0.0, n]),
                period: 0.0,
                breaks: Some((0..pts.len()).map(|i| i as f64).collect()),
                imp: CurveImp::Polyline { pts },
            }
        }
        "spline" | "rational_spline" => {
            let rat = kind == "rational_spline";
            let s = spline_curve(&nums(c.get("knots"))?, &rows(c.get(if rat { "homogeneous" } else { "points" }))?, rat, 3)?;
            Curve { kind: String::new(), domain: Some(s.domain), period: 0.0, breaks: Some(s.breaks.clone()), imp: CurveImp::Spline(s) }
        }
        "surface_intersection" => intersection_curve(c, depth + 1)?,
        _ => return fail("ccsc.err.curve_kind", serde_json::json!({ "kind": js::slice16(&kind, 40) })),
    };
    cv.kind = kind;
    Ok(cv)
}

fn intersection_curve(c: &Value, depth: u32) -> Res<Curve> {
    let lead = curve_eval(c.get("leader").unwrap_or(&Value::Null), depth)?;
    let surfs = match c.get("surfaces") {
        Some(Value::Array(a)) => a,
        _ => return type_err(),
    };
    let a = surface_eval(surfs.first().unwrap_or(&Value::Null), depth)?;
    let b = surface_eval(surfs.get(1).unwrap_or(&Value::Null), depth)?;
    Ok(Curve {
        kind: String::new(),
        domain: lead.domain,
        period: lead.period,
        breaks: lead.breaks.clone(),
        imp: CurveImp::Intersection {
            lead: Box::new(lead),
            a: Box::new(a),
            b: Box::new(b),
            tol: numf(c, "tolerance"),
            warm: RefCell::new(None),
        },
    })
}

impl Curve {
    /// `d(t)` → `[x, y, z, dx, dy, dz]`.
    pub fn d(&self, t: f64) -> Res<[f64; 6]> {
        let six = |p: V3, v: V3| [p[0], p[1], p[2], v[0], v[1], v[2]];
        match &self.imp {
            CurveImp::Line { start, v } => Ok(six([start[0] + t * v[0], start[1] + t * v[1], start[2] + t * v[2]], *v)),
            CurveImp::Ellipse { f, a, b } => {
                let (cs, sn) = (fd_cos(t), fd_sin(t));
                Ok(six(f.out3(a * cs, b * sn, 0.0), f.vec3(-a * sn, b * cs, 0.0)))
            }
            CurveImp::Polyline { pts } => {
                let n = pts.len() as f64 - 1.0;
                let tt = js::max(0.0, js::min(n, t));
                let fl = tt.floor();
                let i = js::min(n - 1.0, fl);
                let f = tt - i;
                if !(i >= 0.0) || i as usize + 1 >= pts.len() {
                    return type_err();
                }
                let i = i as usize;
                let v = sub(pts[i + 1], pts[i]);
                Ok(six(add(pts[i], mul(v, f)), v))
            }
            CurveImp::Spline(s) => Ok(s.d(t)),
            CurveImp::Intersection { lead, a, b, tol, warm } => {
                let mut solve = |t: f64| -> Res<V3> {
                    let l = lead.d(t)?;
                    let p = [l[0], l[1], l[2]];
                    let tv = unit([l[3], l[4], l[5]]);
                    let w = *warm.borrow();
                    let mut uv: [f64; 4];
                    match w {
                        Some((wp, wuv)) if dist(wp, p) < 1e-1 * (1.0 + len([l[3], l[4], l[5]])) => uv = wuv,
                        _ => {
                            let pa = a.project(p, None, None)?;
                            let pb = b.project(p, None, None)?;
                            uv = [pa.u, pa.v, pb.u, pb.v];
                        }
                    }
                    let mut pp = p;
                    let mut err = f64::INFINITY;
                    for _ in 0..40 {
                        let aa = a.d(uv[0], uv[1])?;
                        let bb = b.d(uv[2], uv[3])?;
                        let ff = [
                            aa[0] - bb[0],
                            aa[1] - bb[1],
                            aa[2] - bb[2],
                            (aa[0] - p[0]) * tv[0] + (aa[1] - p[1]) * tv[1] + (aa[2] - p[2]) * tv[2],
                        ];
                        err = js::hypot(&ff);
                        pp = [(aa[0] + bb[0]) / 2.0, (aa[1] + bb[1]) / 2.0, (aa[2] + bb[2]) / 2.0];
                        if err < 1e-10 {
                            break;
                        }
                        let jm = vec![
                            vec![aa[3], aa[6], -bb[3], -bb[6]],
                            vec![aa[4], aa[7], -bb[4], -bb[7]],
                            vec![aa[5], aa[8], -bb[5], -bb[8]],
                            vec![aa[3] * tv[0] + aa[4] * tv[1] + aa[5] * tv[2], aa[6] * tv[0] + aa[7] * tv[1] + aa[8] * tv[2], 0.0, 0.0],
                        ];
                        let Some(x) = solve_n(&jm, &ff) else { break };
                        for k in 0..4 {
                            uv[k] -= x[k];
                        }
                    }
                    if !(err < js::max(1e-6, js::or(*tol, 0.0))) {
                        let off = js::str_num(&js::to_precision(err, 3));
                        return fail("ccsc.err.intersection", serde_json::json!({ "off": off }));
                    }
                    *warm.borrow_mut() = Some((pp, uv));
                    Ok(pp)
                };
                let p = solve(t)?;
                let dom = lead.domain.unwrap_or([t - 1.0, t + 1.0]);
                let h = 1e-6 * js::max(1e-9, dom[1] - dom[0]);
                let t0 = js::max(dom[0], t - h);
                let t1 = js::min(dom[1], t + h);
                let pa = solve(t0)?;
                let pb = solve(t1)?;
                let dt = js::or(t1 - t0, 1.0);
                Ok([p[0], p[1], p[2], (pb[0] - pa[0]) / dt, (pb[1] - pa[1]) / dt, (pb[2] - pa[2]) / dt])
            }
        }
    }
    /// `at(t)`.
    pub fn at(&self, t: f64) -> Res<V3> {
        let r = self.d(t)?;
        Ok([r[0], r[1], r[2]])
    }
}

/// `pcurveEval(record)`: the curve in the parameter plane. Returns the domain and the points `[u, v]`.
pub struct Pcurve {
    pub domain: [f64; 2],
    s: SplineCurve,
}
impl Pcurve {
    pub fn at(&self, t: f64) -> [f64; 2] {
        let r = self.s.d(t);
        [r[0], r[1]]
    }
}
pub fn pcurve_eval(c: &Value) -> Res<Pcurve> {
    let kind = kind_of(c);
    let rat = kind == "rational_spline";
    if !rat && kind != "spline" {
        return fail("ccsc.err.curve_kind", serde_json::json!({ "kind": js::slice16(&kind, 40) }));
    }
    let s = spline_curve(&nums(c.get("knots"))?, &rows(c.get(if rat { "homogeneous" } else { "points" }))?, rat, 2)?;
    Ok(Pcurve { domain: s.domain, s })
}

// ---------------------------------------------------------------- surfaces

/// `{ u, v, dist }`: a closest point.
#[derive(Clone, Copy, Debug)]
pub struct Proj {
    pub u: f64,
    pub v: f64,
    pub dist: f64,
}

enum SurfImp {
    Plane { o: V3, a: V3, b: V3 },
    Cone { f: Frame, r0: f64, k: f64, cone: bool },
    Sphere { f: Frame, r: f64 },
    Torus { f: Frame, big: f64, r: f64, w0: f64 },
    Spline(SplineSurface),
    Placed { prof: Box<Curve>, o: V3, k: V3, m: Option<[[f64; 3]; 4]>, fwd: bool },
}

/// `surfaceEval(record)`.
pub struct Surface {
    pub kind: String,
    pub period_u: f64,
    pub period_v: f64,
    pub dom_u: Option<[f64; 2]>,
    pub dom_v: Option<[f64; 2]>,
    pub breaks_u: Option<Vec<f64>>,
    pub breaks_v: Option<Vec<f64>>,
    pub planar: bool,
    pub normal_dir: Option<V3>,
    imp: SurfImp,
    grid: RefCell<Option<Vec<[f64; 5]>>>,
}

fn base_surface(kind: &str, imp: SurfImp) -> Surface {
    Surface {
        kind: kind.to_string(),
        period_u: 0.0,
        period_v: 0.0,
        dom_u: None,
        dom_v: None,
        breaks_u: None,
        breaks_v: None,
        planar: false,
        normal_dir: None,
        imp,
        grid: RefCell::new(None),
    }
}

pub fn surface_eval(s: &Value, depth: u32) -> Res<Surface> {
    if depth > 16 {
        return fail("ccsc.err.depth", Value::Null);
    }
    let kind = kind_of(s);
    match kind.as_str() {
        "plane" | "plane_through" => {
            let o = v3(s.get("origin"))?;
            let (a, b) = if kind == "plane" {
                (v3(s.get("u_axis"))?, v3(s.get("v_axis"))?)
            } else {
                (sub(v3(s.get("u_point"))?, o), sub(v3(s.get("v_point"))?, o))
            };
            let mut sf = base_surface(&kind, SurfImp::Plane { o, a, b });
            sf.planar = true;
            sf.normal_dir = Some(unit(cross(a, b)));
            if !(len(cross(a, b)) > 0.0) {
                return fail("ccsc.err.bad_surface", Value::Null);
            }
            Ok(sf)
        }
        "cylinder" | "cone" => {
            let f = frame_of(s.get("frame"))?;
            let cone = kind == "cone";
            let r0 = numf(s, if cone { "radius_at_origin" } else { "radius" });
            let k = if cone { libm::tan(numf(s, "half_angle")) } else { 0.0 };
            let mut sf = base_surface(&kind, SurfImp::Cone { f, r0, k, cone });
            sf.period_u = TAU;
            Ok(sf)
        }
        "sphere" => {
            let f = frame_of(s.get("frame"))?;
            let mut sf = base_surface(&kind, SurfImp::Sphere { f, r: numf(s, "radius") });
            sf.period_u = TAU;
            sf.dom_v = Some([-std::f64::consts::PI / 2.0, std::f64::consts::PI / 2.0]);
            Ok(sf)
        }
        "torus" => {
            let f = frame_of(s.get("frame"))?;
            let w0 = js::or(numf(s, "tube_start"), 0.0);
            let mut sf = base_surface(&kind, SurfImp::Torus { f, big: numf(s, "major_radius"), r: numf(s, "minor_radius"), w0 });
            sf.period_u = TAU;
            sf.period_v = TAU;
            Ok(sf)
        }
        "spline" | "rational_spline" => {
            let rat = kind == "rational_spline";
            let grid: Vec<Vec<Vec<f64>>> = match s.get(if rat { "homogeneous" } else { "points" }) {
                Some(Value::Array(a)) => a.iter().map(|r| rows(Some(r))).collect::<Res<_>>()?,
                _ => return type_err(),
            };
            let (ss, bu, bv) = splines_surface(&nums(s.get("u_knots"))?, &nums(s.get("v_knots"))?, &grid, rat)?;
            let (du, dv) = ss.dom();
            let (cu, cvv) = (ss.closed_u, ss.closed_v);
            let mut sf = base_surface(if rat { "rational_spline" } else { "spline" }, SurfImp::Spline(ss));
            sf.dom_u = Some(du);
            sf.dom_v = Some(dv);
            sf.period_u = if cu { du[1] - du[0] } else { 0.0 };
            sf.period_v = if cvv { dv[1] - dv[0] } else { 0.0 };
            sf.breaks_u = Some(bu);
            sf.breaks_v = Some(bv);
            Ok(sf)
        }
        "placed_revolution" => {
            let prof = curve_eval(s.get("profile").unwrap_or(&Value::Null), depth + 1)?;
            let o = v3(s.get("origin"))?;
            let k = unit(v3(s.get("axis"))?);
            let m = match s.get("matrix") {
                Some(Value::Array(a)) if a.len() >= 4 => {
                    let mut mm = [[0.0; 3]; 4];
                    for (i, r) in a.iter().take(4).enumerate() {
                        let rv = nums(Some(r))?;
                        for (j, slot) in mm[i].iter_mut().enumerate() {
                            *slot = g(&rv, j as i64);
                        }
                    }
                    Some(mm)
                }
                _ => None,
            };
            let fwd = !matches!(s.get("forward"), Some(Value::Bool(false)));
            let dom = prof.domain.or(if js::truthy(prof.period) { Some([0.0, TAU]) } else { None });
            let mut sf = base_surface("placed_revolution", SurfImp::Placed { prof: Box::new(prof), o, k, m, fwd });
            sf.period_u = if fwd { 0.0 } else { TAU };
            sf.period_v = if fwd { TAU } else { 0.0 };
            sf.dom_u = if fwd { dom } else { None };
            sf.dom_v = if fwd { None } else { dom };
            Ok(sf)
        }
        _ => fail("ccsc.err.surface_kind", serde_json::json!({ "kind": js::slice16(&kind, 40) })),
    }
}

fn rot(k: V3, v: V3, c: f64, n: f64) -> V3 {
    let kv = cross(k, v);
    let kk = dot(k, v) * (1.0 - c);
    [v[0] * c + kv[0] * n + k[0] * kk, v[1] * c + kv[1] * n + k[1] * kk, v[2] * c + kv[2] * n + k[2] * kk]
}

impl Surface {
    /// `d(u, v)` → `[p(3), du(3), dv(3)]`.
    pub fn d(&self, u: f64, v: f64) -> Res<[f64; 9]> {
        let nine = |p: V3, du: V3, dv: V3| [p[0], p[1], p[2], du[0], du[1], du[2], dv[0], dv[1], dv[2]];
        match &self.imp {
            SurfImp::Plane { o, a, b } => {
                Ok(nine([o[0] + u * a[0] + v * b[0], o[1] + u * a[1] + v * b[1], o[2] + u * a[2] + v * b[2]], *a, *b))
            }
            SurfImp::Cone { f, r0, k, .. } => {
                let (r, c, n) = (r0 + v * k, fd_cos(u), fd_sin(u));
                Ok(nine(f.out3(r * c, r * n, v), f.vec3(-r * n, r * c, 0.0), f.vec3(k * c, k * n, 1.0)))
            }
            SurfImp::Sphere { f, r } => {
                let (c, n, cv, sv) = (fd_cos(u), fd_sin(u), fd_cos(v), fd_sin(v));
                Ok(nine(
                    f.out3(r * cv * c, r * cv * n, r * sv),
                    f.vec3(-r * cv * n, r * cv * c, 0.0),
                    f.vec3(-r * sv * c, -r * sv * n, r * cv),
                ))
            }
            SurfImp::Torus { f, big, r, w0 } => {
                let (c, n) = (fd_cos(u), fd_sin(u));
                let w = v + w0;
                let (cv, sv) = (fd_cos(w), fd_sin(w));
                let q = big + r * cv;
                Ok(nine(f.out3(q * c, q * n, r * sv), f.vec3(-q * n, q * c, 0.0), f.vec3(-r * sv * c, -r * sv * n, r * cv)))
            }
            SurfImp::Spline(s) => Ok(s.d(u, v)),
            SurfImp::Placed { prof, o, k, m, fwd } => {
                let Some(m) = m else { return type_err() };
                let mv = |v: V3| -> V3 {
                    [
                        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
                        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
                        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
                    ]
                };
                let (sp, ang) = if *fwd { (u, v) } else { (v, u) };
                let r = prof.d(sp)?;
                let p = [r[0] - o[0], r[1] - o[1], r[2] - o[2]];
                let t = [r[3], r[4], r[5]];
                let (c, n) = (fd_cos(ang), fd_sin(ang));
                let q = rot(*k, p, c, n);
                let w = add(*o, q);
                let mut pp = mv(w);
                let ds = mv(rot(*k, t, c, n));
                let da = mv(cross(*k, q));
                pp[0] += m[3][0];
                pp[1] += m[3][1];
                pp[2] += m[3][2];
                Ok(if *fwd { nine(pp, ds, da) } else { nine(pp, da, ds) })
            }
        }
    }

    pub fn at(&self, u: f64, v: f64) -> Res<V3> {
        let r = self.d(u, v)?;
        Ok([r[0], r[1], r[2]])
    }

    /// `project(p, u0, v0)`: the closest point, analytic where the kind allows, else numeric.
    pub fn project(&self, p: V3, u0: Option<f64>, v0: Option<f64>) -> Res<Proj> {
        let near = |u: f64, base: Option<f64>| match base {
            Some(b) => u + TAU * js::round((b - u) / TAU),
            None => u,
        };
        match &self.imp {
            SurfImp::Plane { o, a, b } => {
                let w = sub(p, *o);
                let (aa, ab, bb) = (dot(*a, *a), dot(*a, *b), dot(*b, *b));
                let det = aa * bb - ab * ab;
                let u = (dot(w, *a) * bb - dot(w, *b) * ab) / det;
                let v = (dot(w, *b) * aa - dot(w, *a) * ab) / det;
                Ok(Proj { u, v, dist: dist(p, [o[0] + u * a[0] + v * b[0], o[1] + u * a[1] + v * b[1], o[2] + u * a[2] + v * b[2]]) })
            }
            SurfImp::Cone { f, r0, k, cone } => {
                let [x, y, z] = local(f, p);
                let rr = js::hypot2(x, y);
                let u = near(libm::atan2(y, x), u0);
                let v = if *cone { (z + k * (rr - r0)) / (1.0 + k * k) } else { z };
                Ok(Proj { u, v, dist: (rr - r0 - k * z).abs() / (1.0 + k * k).sqrt() })
            }
            SurfImp::Sphere { f, r } => {
                let [x, y, z] = local(f, p);
                let u = near(libm::atan2(y, x), u0);
                Ok(Proj { u, v: libm::atan2(z, js::hypot2(x, y)), dist: (js::hypot3(x, y, z) - r).abs() })
            }
            SurfImp::Torus { f, big, r, w0 } => {
                let [x, y, z] = local(f, p);
                let q = js::hypot2(x, y) - big;
                let u = near(libm::atan2(y, x), u0);
                let v = near(libm::atan2(z, q) - w0, v0);
                Ok(Proj { u, v, dist: (js::hypot2(q, z) - r).abs() })
            }
            _ => self.numeric_project(p, u0, v0),
        }
    }

    fn seeds(&self) -> Res<Vec<[f64; 5]>> {
        if let Some(g) = self.grid.borrow().as_ref() {
            return Ok(g.clone());
        }
        let range = |br: &Option<Vec<f64>>, dom: Option<[f64; 2]>, period: f64| -> Vec<f64> {
            if let Some(br) = br.as_ref().filter(|b| b.len() > 1) {
                let mut out = Vec::new();
                let per = js::max(2.0, (24.0 / (br.len() as f64 - 1.0)).ceil()) as usize;
                for i in 0..br.len() - 1 {
                    for k in 0..per {
                        out.push(br[i] + (br[i + 1] - br[i]) * k as f64 / per as f64);
                    }
                }
                out.push(br[br.len() - 1]);
                return out;
            }
            let [a, b] = dom.unwrap_or(if js::truthy(period) { [0.0, period] } else { [-1.0, 1.0] });
            (0..25).map(|i| a + (b - a) * i as f64 / 24.0).collect()
        };
        let us = range(&self.breaks_u, self.dom_u, self.period_u);
        let vs = range(&self.breaks_v, self.dom_v, self.period_v);
        let mut grid = Vec::new();
        for &u in &us {
            for &v in &vs {
                let p = self.d(u, v)?;
                grid.push([u, v, p[0], p[1], p[2]]);
            }
        }
        *self.grid.borrow_mut() = Some(grid.clone());
        Ok(grid)
    }

    fn newton(&self, p: V3, mut u: f64, mut v: f64) -> Res<Proj> {
        let mut r = self.d(u, v)?;
        let mut best = js::hypot3(r[0] - p[0], r[1] - p[1], r[2] - p[2]);
        let mut it = 0;
        while it < 30 && best > 1e-11 {
            let (ex, ey, ez) = (r[0] - p[0], r[1] - p[1], r[2] - p[2]);
            let a = r[3] * r[3] + r[4] * r[4] + r[5] * r[5];
            let b = r[3] * r[6] + r[4] * r[7] + r[5] * r[8];
            let c = r[6] * r[6] + r[7] * r[7] + r[8] * r[8];
            let gg = r[3] * ex + r[4] * ey + r[5] * ez;
            let h = r[6] * ex + r[7] * ey + r[8] * ez;
            let det = a * c - b * b;
            let (du, dv);
            if det.abs() > 1e-14 * (a * c + 1e-300) {
                du = -(gg * c - h * b) / det;
                dv = -(h * a - gg * b) / det;
            } else {
                du = if a > 0.0 { -gg / a } else { 0.0 };
                dv = if c > 0.0 { -h / c } else { 0.0 };
            }
            let mut step = 1.0;
            let mut moved = false;
            for _ in 0..8 {
                let mut nu = u + du * step;
                let mut nv = v + dv * step;
                if let (Some(d), true) = (self.dom_u, !js::truthy(self.period_u)) {
                    nu = js::max(d[0], js::min(d[1], nu));
                }
                if let (Some(d), true) = (self.dom_v, !js::truthy(self.period_v)) {
                    nv = js::max(d[0], js::min(d[1], nv));
                }
                let q = self.d(nu, nv)?;
                let e = js::hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
                if e < best {
                    let gain = best - e;
                    u = nu;
                    v = nv;
                    best = e;
                    r = q;
                    moved = gain > 1e-13 * (1.0 + e);
                    break;
                }
                step /= 2.0;
            }
            if !moved {
                break;
            }
            r = self.d(u, v)?;
            it += 1;
        }
        Ok(Proj { u, v, dist: best })
    }

    fn numeric_project(&self, p: V3, u0: Option<f64>, v0: Option<f64>) -> Res<Proj> {
        if let (Some(u), Some(v)) = (u0, v0) {
            return self.newton(p, u, v);
        }
        let grid = self.seeds()?;
        let mut near: Vec<(f64, [f64; 5])> =
            grid.iter().map(|s| ((s[2] - p[0]).powi(2) + (s[3] - p[1]).powi(2) + (s[4] - p[2]).powi(2), *s)).collect();
        js::sort_by(&mut near, |a, b| a.0 - b.0);
        let mut best: Option<Proj> = None;
        for (_, s) in near.iter().take(4) {
            let r = self.newton(p, s[0], s[1])?;
            if best.is_none_or(|b| r.dist < b.dist) {
                best = Some(r);
            }
            if r.dist < 1e-9 {
                break;
            }
        }
        match best {
            Some(b) => Ok(b),
            None => type_err(),
        }
    }
}
