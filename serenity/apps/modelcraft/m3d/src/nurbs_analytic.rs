//! nurbs/analytic.js — cc-nurbs (0.12 KRN.1): ANALYTIC surface and curve records (plane, cylinder, cone, sphere, torus;
//! line, circle, ellipse, `ssi` formula curves, fitted `bspline` edges), recognising them from a NURBS surface, the exact
//! map between a patch's (u, v) and the analytic parameters, and their closed-form intersections. Ported from
//! `modelcraft-v0.16.0/app/nurbs/analytic.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! The JS "records" are plain JSON objects with a `kind`; here a surface record is [`ASurf`] (with [`SurfKind`]) and a
//! curve record is [`ACurve`]. `Refuse` (the JS `Refuse extends Error`) is [`Refuse`] in the `Err` of a `Result`.
//! `recognise`'s per-surface cache is not kept (the function is pure); the `ssi` loop form's cache lives in the
//! record ([`Ssi`]), as the JS keeps it beside the record.
//!
//! Sines, cosines and the rest go through [`JsMath`] / [`crate::js`] so that the zeros an `ssi` curve is bisected to
//! (its points near a turning ruling go as the square root of what is left of a discriminant) match V8 bit for bit.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as fit;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_vec as v;

/// Recognition tolerance, relative to the surface's size.
pub const REL: f64 = 1e-9;
/// Two directions closer than this angle (radians) are parallel.
pub const ANG: f64 = 1e-9;
const TAU: f64 = 2.0 * core::f64::consts::PI;
const PI: f64 = core::f64::consts::PI;
/// The tolerance (mm) an `ssi` curve written to a file is fitted to.
pub const FIT_TOL: f64 = 1e-6;

pub type V3 = [f64; 3];

// ---------------------------------------------------------------------------------------------------- helpers

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, t: f64) -> V3 {
    [a[0] * t, a[1] * t, a[2] * t]
}
fn dot(a: V3, b: V3) -> f64 {
    let mut t = 0.0;
    t += a[0] * b[0];
    t += a[1] * b[1];
    t += a[2] * b[2];
    t
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: V3, b: V3) -> f64 {
    let mut t = 0.0;
    for i in 0..3 {
        let d = a[i] - b[i];
        t += d * d;
    }
    t.sqrt()
}
fn cross(a: V3, b: V3) -> V3 {
    v::cross(a, b)
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn comb(a: V3, s1: f64, b: V3, t: f64) -> V3 {
    [a[0] * s1 + b[0] * t, a[1] * s1 + b[1] * t, a[2] * s1 + b[2] * t]
}
fn perp(a: V3) -> V3 {
    v::perp(a)
}
fn jmax(a: f64, b: f64) -> f64 {
    js::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js::min(a, b)
}
fn hypot(a: f64, b: f64) -> f64 {
    js::hypot2(a, b)
}
fn wrap_pi(x: f64) -> f64 {
    x - TAU * js::round(x / TAU)
}

/// An internal refusal with a `why` code (JS `Refuse`): solid.js turns it into the mesh path.
#[derive(Clone, Debug, PartialEq)]
pub struct Refuse {
    pub why: String,
    /// The JS `vars` object (`{ pair }`, `{ at }`), as name / text pairs.
    pub vars: Vec<(String, String)>,
}

fn refuse<T>(why: &str, vars: &[(&str, &str)]) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: vars.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() })
}

// ---------------------------------------------------------------------------------------------------- records

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
}

impl SurfKind {
    /// The JS `kind` string.
    pub fn name(self) -> &'static str {
        match self {
            SurfKind::Plane => "plane",
            SurfKind::Cylinder => "cylinder",
            SurfKind::Cone => "cone",
            SurfKind::Sphere => "sphere",
            SurfKind::Torus => "torus",
        }
    }
    fn rank(self) -> u8 {
        match self {
            SurfKind::Plane => 0,
            SurfKind::Cylinder => 1,
            SurfKind::Cone => 2,
            SurfKind::Sphere => 3,
            SurfKind::Torus => 4,
        }
    }
}

/// A surface record. Fields a kind does not have are 0: plane `{o, x, y, n = x × y}`; cylinder `{o, x, y, z, r}`;
/// cone `{o (apex), x, y, z, a (half angle)}`; sphere `{o, x, y, z, r}`; torus `{o, x, y, z, R (big_r), r, pc}`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ASurf {
    pub kind: SurfKind,
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
    pub n: V3,
    pub r: f64,
    pub a: f64,
    pub big_r: f64,
    pub pc: f64,
    /// A torus's TUBE chart (0.17, s-3329: a face between two circles that go round the tube): the turned angle is φ
    /// (round the tube) and the other coordinate is −θ. Only `nurbs_brep::to_faces` makes such a record.
    pub tube: bool,
}

impl ASurf {
    fn blank(kind: SurfKind, o: V3, x: V3, y: V3) -> ASurf {
        ASurf { kind, o, x, y, z: [0.0; 3], n: [0.0; 3], r: 0.0, a: 0.0, big_r: 0.0, pc: 0.0, tube: false }
    }
    pub fn plane(o: V3, x: V3, y: V3, n: V3) -> ASurf {
        ASurf { n, ..ASurf::blank(SurfKind::Plane, o, x, y) }
    }
    pub fn cylinder(o: V3, x: V3, y: V3, z: V3, r: f64) -> ASurf {
        ASurf { z, r, ..ASurf::blank(SurfKind::Cylinder, o, x, y) }
    }
    pub fn cone(o: V3, x: V3, y: V3, z: V3, a: f64) -> ASurf {
        ASurf { z, a, ..ASurf::blank(SurfKind::Cone, o, x, y) }
    }
    pub fn sphere(o: V3, x: V3, y: V3, z: V3, r: f64) -> ASurf {
        ASurf { z, r, ..ASurf::blank(SurfKind::Sphere, o, x, y) }
    }
    pub fn torus(o: V3, x: V3, y: V3, z: V3, big_r: f64, r: f64, pc: f64) -> ASurf {
        ASurf { z, r, big_r, pc, ..ASurf::blank(SurfKind::Torus, o, x, y) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SsiMode {
    Full,
    Loop,
    Open,
}

/// The loop curve's discriminant in a form that is exactly 0 at the turning rulings (see `loopForm`).
#[derive(Clone, Debug)]
struct LoopForm {
    p: Vec<f64>,
    u: Vec<f64>,
}

/// An intersection curve that is NOT a conic, kept as its formula: the point at θ is where a's ruling at θ meets b.
#[derive(Clone, Debug)]
pub struct Ssi {
    pub a: ASurf,
    pub b: ASurf,
    pub sg: f64,
    pub mode: SsiMode,
    /// mode `Loop`: the middle ruling and half width.
    pub m: f64,
    pub d: f64,
    /// mode `Open`: the ruling range.
    pub lo: f64,
    pub hi: f64,
    /// The largest |dC/dt|.
    pub sc: f64,
    form: OnceCell<Option<LoopForm>>,
}

/// A fitted edge: a NURBS curve through points of a sewn edge, `dev` its measured distance from them.
#[derive(Clone, Debug)]
pub struct Spline {
    pub curve: Curve,
    pub dev: f64,
    pub sc: f64,
    /// A fitted edge (the JS `fitted: true`); false = a patch's own iso-curve, in closed form (brep.js `cleanBrep`).
    pub fitted: bool,
}

/// A curve record: line `{p, d}`, circle / ellipse `{c, x, y, a, b}`, `ssi`, `bspline`.
#[derive(Clone, Debug)]
pub enum ACurve {
    Line { p: V3, d: V3 },
    Circle { c: V3, x: V3, y: V3, a: f64, b: f64 },
    Ellipse { c: V3, x: V3, y: V3, a: f64, b: f64 },
    Ssi(Box<Ssi>),
    Bspline(Box<Spline>),
}

impl ACurve {
    /// The JS `kind` string.
    pub fn kind(&self) -> &'static str {
        match self {
            ACurve::Line { .. } => "line",
            ACurve::Circle { .. } => "circle",
            ACurve::Ellipse { .. } => "ellipse",
            ACurve::Ssi(_) => "ssi",
            ACurve::Bspline(_) => "bspline",
        }
    }
    /// A circle or an ellipse as (c, x, y, a, b).
    fn conic(&self) -> Option<(V3, V3, V3, f64, f64)> {
        match self {
            ACurve::Circle { c, x, y, a, b } | ACurve::Ellipse { c, x, y, a, b } => Some((*c, *x, *y, *a, *b)),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------------------------------- curves

fn e3(r: &ASurf, th: f64) -> V3 {
    comb(r.x, th.jcos(), r.y, th.jsin())
}

pub fn line(p: V3, d: V3) -> ACurve {
    ACurve::Line { p, d: norm(d) }
}
pub fn circle(c: V3, x: V3, y: V3, r: f64) -> ACurve {
    ACurve::Circle { c, x, y, a: r, b: r }
}
pub fn ellipse(c: V3, x: V3, y: V3, a: f64, b: f64) -> ACurve {
    ACurve::Ellipse { c, x, y, a, b }
}
/// The normal of a circle's or ellipse's plane (x × y); a line has none (0).
pub fn cnormal(cv: &ACurve) -> V3 {
    match cv.conic() {
        Some((_, x, y, _, _)) => cross(x, y),
        None => [0.0; 3],
    }
}
/// 2π for a closed curve (its parameter is an angle), 0 for a line, an open ssi curve or a fitted edge.
pub fn period(cv: &ACurve) -> f64 {
    match cv {
        ACurve::Circle { .. } | ACurve::Ellipse { .. } => TAU,
        ACurve::Ssi(q) if q.mode != SsiMode::Open => TAU,
        _ => 0.0,
    }
}
/// Length per unit of parameter, at most (a line: 1; a conic: its larger radius).
pub fn cscale(cv: &ACurve) -> f64 {
    match cv {
        ACurve::Line { .. } => 1.0,
        ACurve::Ssi(q) => q.sc,
        ACurve::Bspline(q) => q.sc,
        ACurve::Circle { a, b, .. } | ACurve::Ellipse { a, b, .. } => jmax(*a, *b),
    }
}
/// A parameter a share f of the way through the curve's own range (for sampling a whole curve).
fn t_at(cv: &ACurve, f: f64) -> f64 {
    match cv {
        ACurve::Bspline(q) => {
            let (a, b) = c::domain(&q.curve);
            a + (b - a) * f
        }
        ACurve::Ssi(q) if q.mode == SsiMode::Open => q.lo + (q.hi - q.lo) * (0.2 + 0.6 * f),
        ACurve::Line { .. } => (f - 0.5) * 100.0,
        _ => TAU * f,
    }
}

// ---- ssi: the point of a ruled surface's ruling θ on another surface

struct Ruling {
    p0: V3,
    dir: V3,
    f: V3,
}

fn ssi_ruling(a: &ASurf, th: f64) -> Ruling {
    let e = e3(a, th);
    let f = cross(a.z, e);
    if a.kind == SurfKind::Cylinder {
        return Ruling { p0: [a.o[0] + a.r * e[0], a.o[1] + a.r * e[1], a.o[2] + a.r * e[2]], dir: a.z, f };
    }
    let (ca, sa) = (a.a.jcos(), a.a.jsin());
    Ruling { p0: a.o, dir: [ca * a.z[0] + sa * e[0], ca * a.z[1] + sa * e[1], ca * a.z[2] + sa * e[2]], f }
}

/// A·s² + 2B·s + C = 0 for the points p + s·d of a sphere, cylinder or cone (the cone: both nappes) → [A, B, C, scale].
fn quad(r: &ASurf, p: V3, d: V3) -> [f64; 4] {
    let q = sub(p, r.o);
    if r.kind == SurfKind::Sphere {
        return [1.0, dot(q, d), dot(q, q) - r.r * r.r, r.r * r.r];
    }
    let dz = dot(d, r.z);
    let qz = dot(q, r.z);
    if r.kind == SurfKind::Cylinder {
        return [1.0 - dz * dz, dot(q, d) - qz * dz, dot(q, q) - qz * qz - r.r * r.r, r.r * r.r];
    }
    let ca = r.a.jcos();
    let c2 = ca * ca;
    [dz * dz - c2, qz * dz - c2 * dot(q, d), qz * qz - c2 * dot(q, q), jmax(dot(q, q), 1e-300) * c2]
}

struct SsiS {
    s: f64,
    d: f64,
    ok: bool,
}

/// Where the ruling R of a meets b, root sg.
fn ssi_s(a: &ASurf, b: &ASurf, rl: &Ruling, sg: f64) -> SsiS {
    if b.kind == SurfKind::Plane {
        let sv = dot(sub(b.o, rl.p0), b.n) / dot(rl.dir, b.n);
        return SsiS { s: sv, d: 1.0, ok: sv.is_finite() && (a.kind != SurfKind::Cone || sv > 0.0) };
    }
    let [qa, qb, qc, _] = quad(b, rl.p0, rl.dir);
    let dd = qb * qb - qa * qc;
    let sv = (-qb + sg * jmax(0.0, dd).sqrt()) / qa;
    let mut ok = dd >= 0.0 && sv.is_finite() && (a.kind != SurfKind::Cone || sv > 0.0);
    if ok && b.kind == SurfKind::Cone {
        ok = dot(sub(add(rl.p0, mul(rl.dir, sv)), b.o), b.z) > 0.0;
    }
    SsiS { s: sv, d: dd, ok }
}

/// D of a loop curve at its parameter t, from the form.
fn loop_d(g: &LoopForm, d: f64, t: f64) -> f64 {
    let ph = d * t.jcos();
    let (cp, sp, ch, sh) = (ph.jcos(), ph.jsin(), (t / 2.0).jcos(), (t / 2.0).jsin());
    let mut p1 = 0.0;
    let mut u1 = 0.0;
    for kk in &g.p {
        p1 = p1 * cp + kk;
    }
    for kk in &g.u {
        u1 = u1 * cp + kk;
    }
    2.0 * (d * ch * ch).jsin() * (d * sh * sh).jsin() * (p1 + sp * u1)
}

/// 0.12 KRN.1 phase 3: a 'loop' curve's discriminant in a form exact at its two turning rulings (the JS `loopForm`).
fn compute_loop_form(cv: &Ssi) -> Option<LoopForm> {
    if cv.b.kind == SurfKind::Plane || !(cv.d > 1e-6 && cv.d < PI - 1e-3) {
        return None;
    }
    let dof = |th: f64| -> f64 {
        let rl = ssi_ruling(&cv.a, th);
        let [qa, qb, qc, _] = quad(&cv.b, rl.p0, rl.dir);
        qb * qb - qa * qc
    };
    let mm = 16usize;
    let mf = mm as f64;
    let mut ds = Vec::with_capacity(mm);
    let mut al = [0.0f64; 5];
    let mut be = [0.0f64; 5];
    let mut scale = 0.0f64;
    let mut high = 0.0f64;
    for j in 0..mm {
        let dj = dof(cv.m + TAU * j as f64 / mf);
        ds.push(dj);
        al[0] += dj / mf;
        scale = jmax(scale, dj.abs());
    }
    for q in 1..mm / 2 {
        let (mut cq, mut sq) = (0.0, 0.0);
        for (j, dj) in ds.iter().enumerate() {
            let ang = TAU * q as f64 * j as f64 / mf;
            cq += dj * ang.jcos();
            sq += dj * ang.jsin();
        }
        if q <= 4 {
            al[q] = cq * 2.0 / mf;
            be[q] = sq * 2.0 / mf;
        } else {
            high = jmax(high, hypot(cq, sq) * 2.0 / mf);
        }
    }
    let pp = [8.0 * al[4], 4.0 * al[3], 2.0 * al[2] - 8.0 * al[4], al[1] - 3.0 * al[3], al[0] - al[2] + al[4]];
    let uu = [8.0 * be[4], 4.0 * be[3], 2.0 * be[2] - 4.0 * be[4], be[1] - be[3]];
    let r = cv.d.jcos();
    let div = |a: &[f64]| -> Vec<f64> {
        let mut b = vec![a[0]];
        for i in 1..a.len() - 1 {
            let prev = b[i - 1];
            b.push(a[i] + r * prev);
        }
        b
    };
    let g = LoopForm { p: div(&pp), u: div(&uu) };
    let mut good = high <= 1e-10 * scale;
    let mut i = 1;
    while i < 12 && good {
        let t = PI * i as f64 / 12.0;
        let ph = cv.d * t.jcos();
        let val = loop_d(&g, cv.d, t);
        if !(val > 0.0) || (val - dof(cv.m + ph)).abs() > 1e-9 * scale {
            good = false;
        }
        i += 1;
    }
    if good { Some(g) } else { None }
}

fn ssi_eval(cv: &Ssi, t: f64, deriv: bool) -> V3 {
    let mut th = t;
    let mut sg = cv.sg;
    let mut dth = 1.0;
    let mut g: Option<&LoopForm> = None;
    if cv.mode == SsiMode::Loop {
        let st = t.jsin();
        th = cv.m + cv.d * t.jcos();
        dth = -cv.d * st;
        sg = if st >= 0.0 { 1.0 } else { -1.0 };
        g = cv.form.get_or_init(|| compute_loop_form(cv)).as_ref();
    }
    let rl = ssi_ruling(&cv.a, th);
    let sv = if let Some(g) = g {
        let [qa, qb, _, _] = quad(&cv.b, rl.p0, rl.dir);
        (-qb + sg * jmax(0.0, loop_d(g, cv.d, t)).sqrt()) / qa
    } else {
        ssi_s(&cv.a, &cv.b, &rl, sg).s
    };
    let pt = [rl.p0[0] + sv * rl.dir[0], rl.p0[1] + sv * rl.dir[1], rl.p0[2] + sv * rl.dir[2]];
    if !deriv {
        return pt;
    }
    // dP = P_θ dθ + dir ds stays on b: n_b · dP = 0 gives ds. Where the ruling is tangent to b both n_b · dir and dθ/dt
    // vanish: there the derivative is a central difference of the formula (h = 1e-5)
    let kk = if cv.a.kind == SurfKind::Cylinder { cv.a.r } else { sv * cv.a.a.jsin() };
    let nb = normal_at(&cv.b, pt);
    let den = dot(nb, rl.dir);
    if den.abs() < 1e-6 {
        let h = 1e-5;
        return mul(sub(ssi_eval(cv, t + h, false), ssi_eval(cv, t - h, false)), 1.0 / (2.0 * h));
    }
    let ds = -kk * dot(nb, rl.f) / den * dth;
    [kk * dth * rl.f[0] + ds * rl.dir[0], kk * dth * rl.f[1] + ds * rl.dir[1], kk * dth * rl.f[2] + ds * rl.dir[2]]
}

fn ssi_param(cv: &Ssi, p: V3) -> f64 {
    let th = chart(&cv.a, p)[0];
    let mut t = match cv.mode {
        SsiMode::Full => th,
        SsiMode::Open => th + TAU * ((cv.lo - th) / TAU).ceil(),
        SsiMode::Loop => {
            let tau = js::max(-1.0, js::min(1.0, wrap_pi(th - cv.m) / cv.d)).jacos();
            if dist(ssi_eval(cv, tau, false), p) <= dist(ssi_eval(cv, TAU - tau, false), p) { tau } else { TAU - tau }
        }
    };
    for _ in 0..5 {
        // the nearest point: Gauss–Newton on |C(t) − p|²
        let dv = ssi_eval(cv, t, true);
        let dd = dot(dv, dv);
        if !(dd > 1e-300) {
            break;
        }
        let dt = dot(sub(p, ssi_eval(cv, t, false)), dv) / dd;
        if !dt.is_finite() {
            break;
        }
        t += jmax(-0.3, jmin(0.3, dt));
        if cv.mode == SsiMode::Open {
            t = jmax(cv.lo + 1e-9, jmin(cv.hi - 1e-9, t));
        }
        if dt.abs() < 1e-15 {
            break;
        }
    }
    t
}

/// An ssi record finished: its speed scale (JS `ssiMake` / `ssiCurve`).
pub fn ssi_curve(a: ASurf, b: ASurf, sg: f64, mode: SsiMode, m: f64, d: f64, lo: f64, hi: f64) -> ACurve {
    let mut cv = Ssi { a, b, sg, mode, m, d, lo, hi, sc: 1.0, form: OnceCell::new() };
    let mut sc = 0.0f64;
    {
        let wrapper = ACurve::Ssi(Box::new(cv.clone()));
        for i in 0..24 {
            let t = t_at(&wrapper, (i as f64 + 0.5) / 24.0);
            sc = jmax(sc, len(ssi_eval(&cv, t, true)));
        }
    }
    cv.sc = if sc > 0.0 && sc.is_finite() { sc } else { 1.0 };
    ACurve::Ssi(Box::new(cv))
}

/// A fitted edge record from a NURBS curve.
pub fn bspline_curve(curve: Curve, dev: f64) -> ACurve {
    let (a, b) = c::domain(&curve);
    let sc = jmax(1e-12, c::arc_length(&curve, None, None) / (b - a));
    ACurve::Bspline(Box::new(Spline { curve, dev, sc, fitted: true }))
}

pub fn cpoint(cv: &ACurve, t: f64) -> V3 {
    match cv {
        ACurve::Line { p, d } => [p[0] + t * d[0], p[1] + t * d[1], p[2] + t * d[2]],
        ACurve::Ssi(q) => ssi_eval(q, t, false),
        ACurve::Bspline(q) => c::point(&q.curve, t),
        ACurve::Circle { c: cc, x, y, a, b } | ACurve::Ellipse { c: cc, x, y, a, b } => {
            let ca = a * t.jcos();
            let sb = b * t.jsin();
            [cc[0] + ca * x[0] + sb * y[0], cc[1] + ca * x[1] + sb * y[1], cc[2] + ca * x[2] + sb * y[2]]
        }
    }
}

pub fn cderiv(cv: &ACurve, t: f64) -> V3 {
    match cv {
        ACurve::Line { d, .. } => *d,
        ACurve::Ssi(q) => ssi_eval(q, t, true),
        ACurve::Bspline(q) => c::derivs(&q.curve, t, 1).get(1).copied().unwrap_or([f64::NAN; 3]),
        ACurve::Circle { x, y, a, b, .. } | ACurve::Ellipse { x, y, a, b, .. } => {
            let sa = -a * t.jsin();
            let cb = b * t.jcos();
            [sa * x[0] + cb * y[0], sa * x[1] + cb * y[1], sa * x[2] + cb * y[2]]
        }
    }
}

/// The parameter of the curve's point nearest p (a conic: the exact angle for a point on it; refined for an ellipse).
pub fn cparam(cv: &ACurve, p: V3) -> f64 {
    match cv {
        ACurve::Ssi(q) => ssi_param(q, p),
        ACurve::Bspline(q) => c::closest_param(&q.curve, p, None).0,
        ACurve::Line { p: lp, d } => dot(sub(p, *lp), *d),
        ACurve::Circle { c: cc, x, y, a, b } | ACurve::Ellipse { c: cc, x, y, a, b } => {
            let q = sub(p, *cc);
            let mut t = (dot(q, *y) / b).jatan2(dot(q, *x) / a);
            if a != b {
                for _ in 0..6 {
                    // Newton on (C − p)·C' = 0
                    let pt = cpoint(cv, t);
                    let dv = cderiv(cv, t);
                    let d2 = sub(*cc, pt);
                    let g = dot(sub(pt, p), dv);
                    let h = dot(dv, dv) + dot(sub(pt, p), d2);
                    if !(h.abs() > 1e-300) {
                        break;
                    }
                    let dt = g / h;
                    t -= dt;
                    if dt.abs() < 1e-15 {
                        break;
                    }
                }
            }
            t
        }
    }
}

pub fn cdist(cv: &ACurve, p: V3) -> f64 {
    dist(cpoint(cv, cparam(cv, p)), p)
}

/// t moved by whole turns into [t0 − slack, t1 + slack] (a conic), or None when it is outside.
pub fn in_range(cv: &ACurve, t: f64, t0: f64, t1: f64, slack: f64) -> Option<f64> {
    let mut t = t;
    if period(cv) != 0.0 {
        t += TAU * ((t0 - slack - t) / TAU).ceil();
    }
    if t >= t0 - slack && t <= t1 + slack { Some(t) } else { None }
}

/// Distance from p to the piece t0…t1 of the curve.
pub fn seg_dist(cv: &ACurve, t0: f64, t1: f64, p: V3) -> f64 {
    let mut t = cparam(cv, p);
    if period(cv) != 0.0 {
        t += TAU * ((t0 - t) / TAU).ceil();
    }
    if t < t0 || t > t1 {
        return jmin(dist(cpoint(cv, t0), p), dist(cpoint(cv, t1), p));
    }
    dist(cpoint(cv, t), p)
}

/// The exact box of the piece lo…hi: [x0, y0, z0, x1, y1, z1].
pub fn cbox(cv: &ACurve, lo: f64, hi: f64) -> [f64; 6] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    fn put(b: &mut [f64; 6], p: V3) {
        for kk in 0..3 {
            if p[kk] < b[kk] {
                b[kk] = p[kk];
            }
            if p[kk] > b[kk + 3] {
                b[kk + 3] = p[kk];
            }
        }
    }
    put(&mut b, cpoint(cv, lo));
    put(&mut b, cpoint(cv, hi));
    if matches!(cv, ACurve::Ssi(_) | ACurve::Bspline(_)) {
        let n = match cv {
            ACurve::Ssi(_) => jmax(2.0, ((hi - lo) / (TAU / 64.0)).ceil()),
            ACurve::Bspline(q) => jmax(8.0, 16.0 * q.curve.cvs.len() as f64),
            _ => 0.0,
        };
        let mut prev = cpoint(cv, lo);
        let mut step = 0.0f64;
        let nn = if n.is_finite() && n > 0.0 { n as usize } else { 0 };
        for i in 1..=nn {
            let p = cpoint(cv, lo + (hi - lo) * i as f64 / n);
            put(&mut b, p);
            step = jmax(step, dist(p, prev));
            prev = p;
        }
        for kk in 0..3 {
            b[kk] -= step / 4.0;
            b[kk + 3] += step / 4.0;
        }
        return b;
    }
    if let Some((_, x, y, a, bb)) = cv.conic() {
        for kk in 0..3 {
            let t = (bb * y[kk]).jatan2(a * x[kk]);
            for xx in [t, t + PI] {
                if let Some(yv) = in_range(cv, xx, lo, hi, 0.0) {
                    put(&mut b, cpoint(cv, yv));
                }
            }
        }
    }
    b
}

pub fn same_curve(c1: &ACurve, c2: &ACurve, eps: f64) -> bool {
    let special = |q: &ACurve| matches!(q, ACurve::Ssi(_) | ACurve::Bspline(_));
    if special(c1) || special(c2) {
        // formula and fitted curves: one curve when points of each lie on the other
        if c1.kind() != c2.kind() {
            return false;
        }
        if core::ptr::eq(c1, c2) {
            return true;
        }
        if let (ACurve::Ssi(a), ACurve::Ssi(b)) = (c1, c2) {
            if a.mode != b.mode {
                return false;
            }
        }
        for f in [0.13, 0.41, 0.77] {
            if cdist(c1, cpoint(c2, t_at(c2, f))) > eps {
                return false;
            }
        }
        return cdist(c2, cpoint(c1, t_at(c1, 0.29))) <= eps;
    }
    if matches!(c1, ACurve::Line { .. }) != matches!(c2, ACurve::Line { .. }) {
        return false;
    }
    if let (ACurve::Line { d: d1, .. }, ACurve::Line { p: p2, d: d2 }) = (c1, c2) {
        // eps·1e9 = the part's size
        return len(cross(*d1, *d2)) < ANG && cdist(c1, *p2) < eps && cdist(c1, cpoint(c2, eps * 1e9)) < 2.0 * eps;
    }
    let (Some((cc1, _, _, a1, b1)), Some((cc2, _, _, a2, b2))) = (c1.conic(), c2.conic()) else { return false };
    if dist(cc1, cc2) > eps || (jmax(a1, b1) - jmax(a2, b2)).abs() > eps || (jmin(a1, b1) - jmin(a2, b2)).abs() > eps {
        return false;
    }
    cdist(c1, cpoint(c2, 0.0)) < eps
        && cdist(c1, cpoint(c2, 1.3)) < eps
        && cdist(c1, cpoint(c2, 2.9)) < eps
        && cdist(c1, cpoint(c2, 4.6)) < eps
}

/// The piece t0…t1 of an ssi curve as a cubic B-spline fitted to `tol`: (curve, deviation).
pub fn fit_ssi(cv: &ACurve, t0: f64, t1: f64, tol: f64) -> Result<(Curve, f64), &'static str> {
    let f = |x: f64| cpoint(cv, t0 + (t1 - t0) * x);
    let start = jmax(8.0, ((t1 - t0) * 6.0).ceil());
    fit::fit_to(&f, 3, tol, 400, 4, Some(if start.is_finite() && start > 0.0 { start as usize } else { 0 }))
}

/// The exact NURBS of the piece t0…t1 (an ellipse is the unit circle's arc under the affine map, weights kept).
pub fn to_nurbs(cv: &ACurve, t0: f64, t1: f64) -> Result<Curve, &'static str> {
    match cv {
        ACurve::Line { .. } => Ok(c::line(cpoint(cv, t0), cpoint(cv, t1))),
        ACurve::Ssi(_) => Ok(fit_ssi(cv, t0, t1, FIT_TOL)?.0),
        ACurve::Bspline(q) => {
            let (a, b) = c::domain(&q.curve);
            if t0 <= a && t1 >= b { Ok(q.curve.clone()) } else { c::segment(&q.curve, t0, t1) }
        }
        ACurve::Circle { c: cc, x, y, a, b } | ACurve::Ellipse { c: cc, x, y, a, b } => {
            if a == b {
                return c::arc(*cc, *x, *y, *a, t0, t1);
            }
            let u = c::arc([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, t0, t1)?;
            let cvs = u.cvs.iter().map(|q| add(*cc, comb(*x, a * q[0], *y, b * q[1]))).collect();
            Ok(Curve { cvs, ..u })
        }
    }
}

// ---------------------------------------------------------------------------------------------------- surfaces

pub fn at(r: &ASurf, a: f64, b: f64) -> V3 {
    match r.kind {
        SurfKind::Plane => add(r.o, comb(r.x, a, r.y, b)),
        SurfKind::Cylinder => add(r.o, comb(e3(r, a), r.r, r.z, b)),
        SurfKind::Cone => add(r.o, comb(r.z, b * r.a.jcos(), e3(r, a), b * r.a.jsin())),
        SurfKind::Torus if r.tube => add(r.o, comb(e3(r, -b), r.big_r + r.r * a.jcos(), r.z, r.r * a.jsin())),
        SurfKind::Torus => add(r.o, comb(e3(r, a), r.big_r + r.r * b.jcos(), r.z, r.r * b.jsin())),
        SurfKind::Sphere => add(r.o, comb(e3(r, a), r.r * b.jcos(), r.z, r.r * b.jsin())),
    }
}

/// The analytic parameters [a, b] of a point.
pub fn chart(r: &ASurf, p: V3) -> [f64; 2] {
    let q = sub(p, r.o);
    if r.kind == SurfKind::Plane {
        return [dot(q, r.x), dot(q, r.y)];
    }
    let h = dot(q, r.z);
    let qx = dot(q, r.x);
    let qy = dot(q, r.y);
    let th = qy.jatan2(qx);
    match r.kind {
        SurfKind::Cylinder => [th, h],
        SurfKind::Cone => [th, h * r.a.jcos() + hypot(qx, qy) * r.a.jsin()],
        SurfKind::Torus if r.tube => {
            let pc = r.pc;
            [h.jatan2(hypot(qx, qy) - r.big_r), pc + wrap_pi(-th - pc)]
        }
        SurfKind::Torus => {
            let pc = r.pc;
            [th, pc + wrap_pi(h.jatan2(hypot(qx, qy) - r.big_r) - pc)]
        }
        _ => [th, h.jatan2(hypot(qx, qy))],
    }
}

pub fn normal_at(r: &ASurf, p: V3) -> V3 {
    if r.kind == SurfKind::Plane {
        return r.n;
    }
    let q = sub(p, r.o);
    if r.kind == SurfKind::Sphere {
        return norm(q);
    }
    let e = norm(sub(q, mul(r.z, dot(q, r.z))));
    match r.kind {
        SurfKind::Cylinder => e,
        SurfKind::Torus => norm(sub(q, mul(e, r.big_r))),
        _ => comb(e, r.a.jcos(), r.z, -r.a.jsin()),
    }
}

/// The signed value of the surface's implicit function at p: 0 on it, a distance off it (the cone: to its nappe's ruling line).
pub fn sval(r: &ASurf, p: V3) -> f64 {
    let q = sub(p, r.o);
    if r.kind == SurfKind::Plane {
        return dot(q, r.n);
    }
    if r.kind == SurfKind::Sphere {
        return len(q) - r.r;
    }
    let h = dot(q, r.z);
    let rho = len(sub(q, mul(r.z, h)));
    match r.kind {
        SurfKind::Cylinder => rho - r.r,
        SurfKind::Torus => hypot(rho - r.big_r, h) - r.r,
        _ => rho * r.a.jcos() - h * r.a.jsin(),
    }
}

/// Distance from p to the surface (≥ 0).
pub fn sdist(r: &ASurf, p: V3) -> f64 {
    let q = sub(p, r.o);
    if r.kind == SurfKind::Plane {
        return dot(q, r.n).abs();
    }
    if r.kind == SurfKind::Sphere {
        return (len(q) - r.r).abs();
    }
    let h = dot(q, r.z);
    let rho = len(sub(q, mul(r.z, h)));
    match r.kind {
        SurfKind::Cylinder => (rho - r.r).abs(),
        SurfKind::Torus => (hypot(rho - r.big_r, h) - r.r).abs(),
        _ => {
            let sv = h * r.a.jcos() + rho * r.a.jsin();
            if sv < 0.0 { len(q) } else { (rho * r.a.jcos() - h * r.a.jsin()).abs() }
        }
    }
}

/// The nearest point of the surface.
pub fn project(r: &ASurf, p: V3) -> V3 {
    if r.kind == SurfKind::Plane {
        return sub(p, mul(r.n, dot(sub(p, r.o), r.n)));
    }
    let [a, b] = chart(r, p);
    at(r, a, if r.kind == SurfKind::Cone { jmax(0.0, b) } else { b })
}

/// Are two records one surface? 1: yes, natural normals agree; −1: yes, normals opposite; 0: no.
pub fn same_surface(r1: &ASurf, r2: &ASurf, eps: f64) -> i32 {
    if r1.kind != r2.kind {
        return 0;
    }
    if r1.kind == SurfKind::Plane {
        if len(cross(r1.n, r2.n)) > ANG || dot(sub(r2.o, r1.o), r1.n).abs() > eps {
            return 0;
        }
        return if dot(r1.n, r2.n) > 0.0 { 1 } else { -1 };
    }
    if r1.kind == SurfKind::Sphere {
        return i32::from(dist(r1.o, r2.o) <= eps && (r1.r - r2.r).abs() <= eps);
    }
    if len(cross(r1.z, r2.z)) > ANG {
        return 0;
    }
    if r1.kind == SurfKind::Torus {
        return i32::from(dist(r1.o, r2.o) <= eps && (r1.big_r - r2.big_r).abs() <= eps && (r1.r - r2.r).abs() <= eps);
    }
    let q = sub(r2.o, r1.o);
    let off = len(sub(q, mul(r1.z, dot(q, r1.z))));
    if r1.kind == SurfKind::Cylinder {
        return i32::from(off <= eps && (r1.r - r2.r).abs() <= eps);
    }
    i32::from(len(q) <= eps && dot(r1.z, r2.z) > 0.0 && (r1.a - r2.a).abs() <= ANG)
}

/// One crossing of a ray with a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub t: f64,
    /// The ray touches rather than crosses.
    pub graze: bool,
}

/// A ray p + t·d against the whole surface: every t (any sign).
pub fn ray_hits(r: &ASurf, p: V3, d: V3) -> Result<Vec<RayHit>, Refuse> {
    let mut out = Vec::new();
    if r.kind == SurfKind::Plane {
        let dn = dot(d, r.n);
        let h = dot(sub(r.o, p), r.n);
        if dn.abs() < 1e-9 {
            if h.abs() < 1e-9 {
                out.push(RayHit { t: 0.0, graze: true });
            }
            return Ok(out);
        }
        out.push(RayHit { t: h / dn, graze: dn.abs() < 1e-6 });
        return Ok(out);
    }
    let q = sub(p, r.o);
    if r.kind == SurfKind::Torus {
        // a quartic in t: its zeros on the stretch of the ray inside the torus's bounding sphere are isolated by subdivision
        let dl = len(d);
        let u = mul(d, 1.0 / dl);
        let tc = -dot(q, u);
        let ll = r.big_r + r.r;
        let off2 = dot(q, q) - tc * tc;
        if off2 > ll * ll {
            return Ok(out);
        }
        let half = (ll * ll - off2).sqrt() + 1e-6 * ll;
        let uz = dot(u, r.z);
        let qu = dot(q, u);
        let qz = dot(q, r.z);
        let qq = dot(q, q);
        let lt = Cell::new(f64::NAN);
        let hh = Cell::new(0.0);
        let rho = Cell::new(0.0);
        let dc = Cell::new(0.0);
        let put = |t: f64| {
            if t == lt.get() {
                return;
            }
            lt.set(t);
            let h = qz + t * uz;
            hh.set(h);
            let rr = jmax(0.0, qq + 2.0 * t * qu + t * t - h * h).sqrt();
            rho.set(rr);
            dc.set(hypot(rr - r.big_r, h));
        };
        let fv = |t: f64| {
            put(t);
            dc.get() - r.r
        };
        let dv = |t: f64| {
            put(t);
            ((rho.get() - r.big_r) * (qu + t - hh.get() * uz) / rho.get() + hh.get() * uz) / dc.get()
        };
        let l2 = |m: f64, w: f64| {
            put(m);
            let sh = w / 2.0;
            if dc.get() > sh && rho.get() > sh { jmax(1.0 / (dc.get() - sh), 1.0 / (rho.get() - sh)) } else { f64::INFINITY }
        };
        let zs = zeros_sub(
            &fv,
            &dv,
            tc - half,
            tc + half,
            &ZOpts { n: 8, l: Lip::Const(1.0), l2: Some(&l2), tol_f: 1e-9 * ll, wrap: false, w_min: jmax(4e-9 * ll, 2e-12 * half) },
        )?;
        for z in zs {
            let hp = add(p, mul(u, z.t));
            out.push(RayHit { t: z.t / dl, graze: z.tangent || dot(normal_at(r, hp), u).abs() < 1e-6 });
        }
        return Ok(out);
    }
    let [qa, qb, qc, scale] = quad(r, p, d);
    if qa.abs() < 1e-12 {
        if qb.abs() > 1e-12 {
            out.push(RayHit { t: -qc / (2.0 * qb), graze: true });
        }
        return Ok(out);
    }
    let disc = qb * qb - qa * qc;
    let lim = 1e-9 * jmax(qb * qb, qa.abs() * scale);
    if disc < -lim {
        return Ok(out);
    }
    if disc <= lim {
        out.push(RayHit { t: -qb / qa, graze: true });
        return Ok(out);
    }
    let sq = disc.sqrt();
    for t in [(-qb - sq) / qa, (-qb + sq) / qa] {
        if r.kind == SurfKind::Cone && dot(add(q, mul(d, t)), r.z) <= 0.0 {
            continue;
        }
        out.push(RayHit { t, graze: false });
    }
    Ok(out)
}

/// A bound of the second derivative of sval (the norm of its Hessian) at every point within s of p.
pub fn hbound(r: &ASurf, p: V3, sr: f64) -> f64 {
    if r.kind == SurfKind::Plane {
        return 0.0;
    }
    let q = sub(p, r.o);
    if r.kind == SurfKind::Sphere {
        let d = len(q) - sr;
        return if d > 0.0 { 1.0 / d } else { f64::INFINITY };
    }
    let h = dot(q, r.z);
    let rho0 = len(sub(q, mul(r.z, h)));
    let rho = rho0 - sr;
    if !(rho > 0.0) {
        return f64::INFINITY;
    }
    if r.kind == SurfKind::Cylinder {
        return 1.0 / rho;
    }
    if r.kind == SurfKind::Cone {
        return r.a.jcos() / rho;
    }
    let d = hypot(rho0 - r.big_r, h) - sr;
    if d > 0.0 { jmax(1.0 / d, 1.0 / rho) } else { f64::INFINITY }
}

// ---------------------------------------------------------------------------------------------------- zeros

/// A Lipschitz bound of f: a number, or a function (a, m, b) → the bound on the cell a … b.
pub enum Lip<'a> {
    Const(f64),
    Cell(&'a dyn Fn(f64, f64, f64) -> f64),
}

/// The options of [`zeros_sub`].
pub struct ZOpts<'a> {
    pub n: usize,
    pub l: Lip<'a>,
    /// (m, w) → a bound of |f''| on the cell of width w about m (Infinity where none is known); None: no bound at all.
    pub l2: Option<&'a dyn Fn(f64, f64) -> f64>,
    pub tol_f: f64,
    pub wrap: bool,
    pub w_min: f64,
}

/// One zero found by [`zeros_sub`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zero {
    pub t: f64,
    pub tangent: bool,
}

const MAX_CELLS: usize = 20000;

#[derive(Clone, Copy)]
struct Raw {
    t: f64,
    x: bool,
    flat: Option<[f64; 3]>,
}

fn sgn(x: f64) -> f64 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

/// The zeros of f on lo … hi, isolated by SUBDIVISION with derivative bounds (the guarantee is stated in the JS
/// `zerosSub`); every failure of its consistency checks REFUSES (`zero_bound`, `zero_parity`, `tangent`).
pub fn zeros_sub(f: &dyn Fn(f64) -> f64, df: &dyn Fn(f64) -> f64, lo: f64, hi: f64, o: &ZOpts) -> Result<Vec<Zero>, Refuse> {
    let (n, tol_f, wrap, w_min) = (o.n, o.tol_f, o.wrap, o.w_min);
    let g = 0.3819660112501051;
    let e0 = 1e-15 * jmax(jmax(lo.abs(), hi.abs()), hi - lo);
    let bis = |mut a: f64, mut b: f64, sa: f64| -> f64 {
        for _ in 0..100 {
            let m = (a + b) / 2.0;
            if m == a || m == b {
                break;
            }
            let fm = f(m);
            if fm == 0.0 {
                return m;
            }
            if sgn(fm) == sa {
                a = m;
            } else {
                b = m;
            }
        }
        (a + b) / 2.0
    };
    // the one zero of a monotone cell: Newton steps while they stay inside the bracket, a halving when one leaves it
    let newton = |mut a: f64, mut b: f64, sa: f64| -> f64 {
        let mut x = (a + b) / 2.0;
        let mut kk = 0;
        while kk < 40 && b - a > 2.0 * e0 {
            let fx = f(x);
            if fx == 0.0 {
                return x;
            }
            if sgn(fx) == sa {
                a = x;
            } else {
                b = x;
            }
            let mut nx = x - fx / df(x);
            if !(nx > a && nx < b) {
                nx = (a + b) / 2.0;
            } else if (nx - x).abs() <= e0 {
                let xl = nx - e0;
                let xr = nx + e0;
                if xl > a {
                    if sgn(f(xl)) == sa {
                        a = xl;
                    } else {
                        b = xl;
                    }
                }
                if xr < b && xr > a {
                    if sgn(f(xr)) == sa {
                        a = xr;
                    } else {
                        b = xr;
                    }
                }
                if b - a <= 2.0 * e0 * (1.0 + 1e-9) {
                    break;
                }
                nx = (a + b) / 2.0;
            }
            x = nx;
            kk += 1;
        }
        bis(a, b, sa)
    };
    // The minimum of sg·f on a … b (golden section; stops early once it is below −tolF): (t, value).
    let lowest = |a: f64, b: f64, sg: f64| -> (f64, f64) {
        let (mut x0, mut x1) = (a, b);
        let mut xa = x0 + g * (x1 - x0);
        let mut xb = x1 - g * (x1 - x0);
        let mut ga = sg * f(xa);
        let mut gb = sg * f(xb);
        let mut kk = 0;
        while kk < 80 && x1 - x0 > 1e-14 * (x0.abs() + x1.abs() + 1e-300) {
            if ga < gb {
                x1 = xb;
                xb = xa;
                gb = ga;
                xa = x0 + g * (x1 - x0);
                ga = sg * f(xa);
            } else {
                x0 = xa;
                xa = xb;
                ga = gb;
                xb = x1 - g * (x1 - x0);
                gb = sg * f(xb);
            }
            if jmin(ga, gb) < -tol_f {
                break;
            }
            kk += 1;
        }
        if ga < gb { (xa, ga) } else { (xb, gb) }
    };
    let h = (hi - lo) / n as f64;
    let f0 = f(lo);
    let mut stack: Vec<[f64; 4]> = Vec::new();
    let mut ta = lo;
    let mut fa0 = f0;
    let mut f_end = f0;
    let mut cells = 0usize;
    for i in 1..=n {
        let tb = if i == n { hi } else { lo + h * i as f64 };
        let fb = if wrap && i == n { f0 } else { f(tb) };
        stack.push([ta, tb, fa0, fb]);
        ta = tb;
        fa0 = fb;
        f_end = fb;
    }
    let mut raw: Vec<Raw> = Vec::new();
    while let Some([a, b, fa, fb]) = stack.pop() {
        let w = b - a;
        let m = (a + b) / 2.0;
        let fm = f(m);
        let am = fm.abs();
        let lim = (match &o.l {
            Lip::Const(l) => *l,
            Lip::Cell(lf) => lf(a, m, b),
        }) * w
            / 2.0;
        let (sa, sb) = (sgn(fa), sgn(fb));
        cells += 1;
        if cells > MAX_CELLS {
            return refuse("tangent", &[("at", "zeros")]);
        }
        // the bound against the cell's own three values. A proven bound (l2 given) that fails this is an error: refused. A
        // measured one (l2 = None) that fails it is not used on this cell: the cell is halved instead, down to wMin
        let off = (fm - fa).abs() > lim * (1.0 + 1e-6) + 1e-3 * tol_f || (fm - fb).abs() > lim * (1.0 + 1e-6) + 1e-3 * tol_f;
        if off && o.l2.is_some() {
            return refuse("zero_bound", &[("at", "zeros")]);
        }
        let mf = 1e-3 * tol_f;
        if am > lim + mf && !off {
            continue; // 1
        }
        if let Some(l2) = o.l2 {
            let d = df(m).abs();
            let c2 = l2(m, w);
            if c2 < f64::INFINITY {
                let tt = d * w / 2.0 + c2 * w * w / 8.0;
                if am > tt + mf {
                    continue; // 1
                }
                if d > c2 * w / 2.0 + 2e-10 * lim / w {
                    // 2
                    if sa != sb {
                        raw.push(Raw { t: newton(a, b, sa), x: true, flat: None });
                    }
                    continue;
                }
                if am + tt <= tol_f {
                    // 3
                    raw.push(if sa != sb {
                        Raw { t: bis(a, b, sa), x: true, flat: Some([a, b, 0.0]) }
                    } else {
                        Raw { t: m, x: false, flat: Some([a, b, am]) }
                    });
                    continue;
                }
            }
        }
        if w > w_min && m > a && m < b {
            stack.push([a, m, fa, fm]);
            stack.push([m, b, fm, fb]); // 4
            continue;
        }
        if sa != sb {
            raw.push(Raw { t: bis(a, b, sa), x: true, flat: None }); // 5
            continue;
        }
        if sgn(fm) != sa {
            raw.push(Raw { t: bis(a, m, sa), x: true, flat: None });
            raw.push(Raw { t: bis(m, b, -sa), x: true, flat: None });
            continue;
        }
        if sa * df(a) > 0.0 || sa * df(b) < 0.0 {
            continue; // |f| grows from a, or still falls at b: its minimum is not in this cell
        }
        let (tm, gm) = lowest(a, b, sa);
        if gm < -tol_f {
            raw.push(Raw { t: bis(a, tm, sa), x: true, flat: None });
            raw.push(Raw { t: bis(tm, b, -sa), x: true, flat: None });
        } else if gm <= tol_f {
            raw.push(Raw { t: tm, x: false, flat: None });
        }
    }
    let crossings = raw.iter().filter(|z| z.x).count();
    let want = if wrap || sgn(f0) == sgn(f_end) { 0 } else { 1 };
    if crossings % 2 != want {
        return refuse("zero_parity", &[("at", "zeros")]);
    }
    // zeros closer than 2·wMin, and touching cells of rule 3, are one zero
    let span = hi - lo;
    let w0 = span / n as f64;
    let near = |q: &Raw, z: &Raw, shift: f64| -> bool {
        z.t + shift - q.t <= 2.0 * w_min
            || match (&q.flat, &z.flat) {
                (Some(qf), Some(zf)) => zf[0] + shift <= qf[1] + 1e-9 * w0,
                _ => false,
            }
    };
    for z in raw.iter_mut() {
        if wrap && z.t >= hi - 1e-12 {
            z.t = lo;
        }
    }
    raw.sort_by(|x, y| x.t.partial_cmp(&y.t).unwrap_or(core::cmp::Ordering::Equal));
    let mut groups: Vec<Vec<Raw>> = Vec::new();
    for z in &raw {
        match groups.last_mut() {
            Some(gr) if gr.last().is_some_and(|q| near(q, z, 0.0)) => gr.push(*z),
            _ => groups.push(vec![*z]),
        }
    }
    // round a period the last group may run on into the first: its zeros are then counted from the start of the range
    if wrap && groups.len() > 1 {
        let joins = match (groups.last().and_then(|gr| gr.last()), groups.first().and_then(|gr| gr.first())) {
            (Some(q), Some(z)) => near(q, z, span),
            _ => false,
        };
        if joins {
            if let Some(mut tail) = groups.pop() {
                for z in tail.iter_mut() {
                    z.t -= span;
                    if let Some(fl) = z.flat.as_mut() {
                        fl[0] -= span;
                        fl[1] -= span;
                    }
                }
                if let Some(first) = groups.first_mut() {
                    tail.extend(first.iter().copied());
                    *first = tail;
                }
            }
        }
    }
    let mut res: Vec<Zero> = Vec::new();
    for gr in &groups {
        let cr: Vec<&Raw> = gr.iter().filter(|z| z.x).collect();
        if cr.len() % 2 == 1 {
            if let Some(zc) = cr.get((cr.len() - 1) / 2) {
                res.push(Zero { t: zc.t, tangent: false });
            }
            continue;
        }
        // a touch: where |f| is least (looked for in the flattest cell of rule 3), or the middle of an even number of crossings
        if let Some(touch) = gr.iter().find(|z| !z.x && z.flat.is_none()) {
            res.push(Zero { t: touch.t, tangent: true });
            continue;
        }
        let flats: Vec<&Raw> = gr.iter().filter(|z| z.flat.is_some() && !z.x).collect();
        if let Some(first) = flats.first() {
            let mut best = *first;
            for z in &flats {
                let zv = z.flat.map_or(f64::NAN, |q| q[2]);
                let bv = best.flat.map_or(f64::NAN, |q| q[2]);
                if zv < bv {
                    best = z;
                }
            }
            if let Some(fl) = best.flat {
                res.push(Zero { t: lowest(fl[0], fl[1], sgn(f(best.t))).0, tangent: true });
                continue;
            }
        }
        let (t0, t1) = match (gr.first(), gr.last()) {
            (Some(a), Some(b)) => (a.t, b.t),
            _ => (f64::NAN, f64::NAN),
        };
        res.push(Zero { t: (t0 + t1) / 2.0, tangent: true });
    }
    let by_t = |x: &Zero, y: &Zero| x.t.partial_cmp(&y.t).unwrap_or(core::cmp::Ordering::Equal);
    for z in res.iter_mut() {
        if z.t < lo && wrap {
            z.t += span;
        }
    }
    res.sort_by(by_t);
    // two neighbouring crossings with |f| inside tolF all the way between them: one touch
    let mut i: i64 = 0;
    while (i as usize) < res.len() && res.len() > 1 {
        let iu = i as usize;
        let j = (iu + 1) % res.len();
        let (q, z) = (res[iu], res[j]);
        if (j == 0 && !wrap) || q.tangent || z.tangent {
            i += 1;
            continue;
        }
        let zt = if j == 0 { z.t + span } else { z.t };
        let mid = (q.t + zt) / 2.0;
        let fmid = f(mid);
        if fmid.abs() > tol_f {
            i += 1;
            continue;
        }
        let (tm, gm) = lowest(q.t, zt, -sgn(fmid)); // the largest |f| between them
        if -gm > tol_f {
            i += 1;
            continue;
        }
        let t = if wrap && tm >= hi { tm - span } else { tm };
        res[iu] = Zero { t, tangent: true };
        res.remove(if j > iu { j } else { 0 });
        res.sort_by(by_t);
        i = 0;
    }
    res.sort_by(by_t);
    Ok(res)
}

/// The sampled search `zeros_sub` replaced, kept for one case only: a discriminant that is NOT the trigonometric
/// polynomial its algebra says.
pub fn zeros(f: &dyn Fn(f64) -> f64, lo: f64, hi: f64, n: usize, tol_f: f64, wrap: bool) -> Vec<Zero> {
    let h = (hi - lo) / n as f64;
    let mut ts: Vec<f64> = Vec::new();
    let mut fs: Vec<f64> = Vec::new();
    let mut out: Vec<Zero> = Vec::new();
    for i in -1..=(n as i64 + 1) {
        let t = lo + h * i as f64;
        ts.push(t);
        fs.push(if (i < 0 || i > n as i64) && !wrap { f64::NAN } else { f(t) });
    }
    let bis = |mut a: f64, mut b: f64, fa: f64| -> f64 {
        for _ in 0..100 {
            let m = (a + b) / 2.0;
            if m == a || m == b {
                break;
            }
            let fm = f(m);
            if fm == 0.0 {
                return m;
            }
            if (fm > 0.0) == (fa > 0.0) {
                a = m;
            } else {
                b = m;
            }
        }
        (a + b) / 2.0
    };
    for i in 1..=n {
        let a = fs[i];
        let b = fs[i + 1];
        if a == 0.0 {
            out.push(Zero { t: ts[i], tangent: false });
            continue;
        }
        if a * b < 0.0 {
            out.push(Zero { t: bis(ts[i], ts[i + 1], a), tangent: false });
            continue;
        }
        let p = fs[i - 1];
        if !(a.abs() <= p.abs() && a.abs() < b.abs() && a * p > 0.0 && a * b > 0.0) {
            continue; // NaN (no neighbour) fails
        }
        let sg = if a > 0.0 { 1.0 } else { -1.0 };
        let g = 0.3819660112501051;
        let (mut x0, mut x1) = (ts[i - 1], ts[i + 1]);
        let mut xa = x0 + g * (x1 - x0);
        let mut xb = x1 - g * (x1 - x0);
        let mut fa = sg * f(xa);
        let mut fb = sg * f(xb);
        let mut kk = 0;
        while kk < 80 && x1 - x0 > 1e-14 * (x0.abs() + x1.abs() + 1e-300) {
            if fa < fb {
                x1 = xb;
                xb = xa;
                fb = fa;
                xa = x0 + g * (x1 - x0);
                fa = sg * f(xa);
            } else {
                x0 = xa;
                xa = xb;
                fa = fb;
                xb = x1 - g * (x1 - x0);
                fb = sg * f(xb);
            }
            if jmin(fa, fb) < -tol_f {
                break;
            }
            kk += 1;
        }
        let tm = if fa < fb { xa } else { xb };
        let fm = jmin(fa, fb);
        if fm < -tol_f {
            out.push(Zero { t: bis(ts[i - 1], tm, a), tangent: false });
            out.push(Zero { t: bis(tm, ts[i + 1], -a), tangent: false });
        } else if fm <= tol_f {
            out.push(Zero { t: tm, tangent: true });
        }
    }
    let mut r: Vec<Zero> = out.into_iter().filter(|z| z.t >= lo - 1e-12 && z.t < hi + if wrap { -1e-12 } else { 1e-12 }).collect();
    r.sort_by(|x, y| x.t.partial_cmp(&y.t).unwrap_or(core::cmp::Ordering::Equal));
    r
}

// ---------------------------------------------------------------------------------------------------- surface–surface

/// The ssi curves of a ruled surface a (cylinder or cone) and b (cylinder, cone or sphere).
fn ssi_curves(a: &ASurf, b: &ASurf, eps: f64, kn: &str) -> Result<Vec<ACurve>, Refuse> {
    let r0 = ssi_ruling(a, 0.0);
    let a0 = quad(b, r0.p0, r0.dir)[0];
    if a.kind == SurfKind::Cylinder && a0.abs() < 1e-9 {
        return refuse("ssi_open", &[("pair", kn)]); // the cylinder runs along a ruling of the cone
    }
    let nn = 720usize;
    let dof = |th: f64| -> f64 {
        let rl = ssi_ruling(a, th);
        let [qa, qb, qc, _] = quad(b, rl.p0, rl.dir);
        qb * qb - qa * qc
    };
    struct St {
        d: f64,
        vm: bool,
        vp: bool,
    }
    let mut st: Vec<St> = Vec::with_capacity(nn);
    let mut dmax = 0.0f64;
    for i in 0..nn {
        let th = TAU * i as f64 / nn as f64;
        let rl = ssi_ruling(a, th);
        let m = ssi_s(a, b, &rl, -1.0);
        let p = ssi_s(a, b, &rl, 1.0);
        st.push(St { d: m.d, vm: m.ok, vp: p.ok });
        dmax = jmax(dmax, m.d.abs());
    }
    let tol_d = 1e-9 * dmax;
    // a point where the curve passes through a cone's apex is singular (the surface has no normal there)
    for (cc, other) in [(a, b), (b, a)] {
        if cc.kind == SurfKind::Cone && sdist(other, cc.o) <= eps {
            return refuse("apex", &[("pair", kn)]);
        }
    }
    // D is a trigonometric polynomial in θ of degree ≤ 4: its coefficients come from 16 equal samples (the harmonics 5 … 7
    // must vanish, which checks the claim) and they bound its derivatives for good
    let mm = 16usize;
    let mf = mm as f64;
    let ds: Vec<f64> = (0..mm).map(|j| dof(TAU * j as f64 / mf)).collect();
    let (mut l1, mut l2v, mut high) = (0.0f64, 0.0f64, 0.0f64);
    let mut ck: Vec<f64> = Vec::new();
    let mut sk: Vec<f64> = Vec::new();
    for q in 1..mm / 2 {
        let (mut cq, mut sq) = (0.0, 0.0);
        for (j, dj) in ds.iter().enumerate() {
            let ang = TAU * q as f64 * j as f64 / mf;
            cq += dj * ang.jcos();
            sq += dj * ang.jsin();
        }
        cq *= 2.0 / mf;
        sq *= 2.0 / mf;
        if q <= 4 {
            ck.push(cq);
            sk.push(sq);
            l1 += q as f64 * hypot(cq, sq);
            l2v += (q * q) as f64 * hypot(cq, sq);
        } else {
            high = jmax(high, hypot(cq, sq));
        }
    }
    let dd = |th: f64| -> f64 {
        let mut d = 0.0;
        for q in 1..=4usize {
            let ang = q as f64 * th;
            d += q as f64 * (sk[q - 1] * ang.jcos() - ck[q - 1] * ang.jsin());
        }
        d
    };
    let zs = if high <= 1e-10 * dmax {
        let l2c = l2v * (1.0 + 1e-9);
        let l2f = move |_m: f64, _w: f64| l2c;
        zeros_sub(
            &dof,
            &dd,
            0.0,
            TAU,
            &ZOpts { n: 16, l: Lip::Const(l1 * (1.0 + 1e-9)), l2: Some(&l2f), tol_f: tol_d, wrap: true, w_min: 1e-7 },
        )?
    } else {
        zeros(&dof, 0.0, TAU, nn, tol_d, true)
    };
    if zs.iter().any(|z| z.tangent) {
        return refuse("tangent", &[("pair", kn)]); // the surfaces touch: a singular point of the curve (or one point)
    }
    let mk = |sg: f64, mode: SsiMode, m: f64, d: f64| ssi_curve(*a, *b, sg, mode, m, d, f64::NAN, f64::NAN);
    if zs.is_empty() {
        if !(st.first().is_some_and(|x| x.d > 0.0)) {
            return Ok(Vec::new());
        }
        let all_m = st.iter().all(|x| x.vm);
        let all_p = st.iter().all(|x| x.vp);
        let no_m = st.iter().all(|x| !x.vm);
        let no_p = st.iter().all(|x| !x.vp);
        if !((all_m || no_m) && (all_p || no_p)) {
            return refuse("apex", &[("pair", kn)]);
        }
        let mut out = Vec::new();
        if all_m {
            out.push(mk(-1.0, SsiMode::Full, f64::NAN, f64::NAN));
        }
        if all_p {
            out.push(mk(1.0, SsiMode::Full, f64::NAN, f64::NAN));
        }
        return Ok(out);
    }
    if zs.len() % 2 == 1 {
        return refuse("tangent", &[("pair", kn)]);
    }
    let mut out = Vec::new();
    for i in 0..zs.len() {
        let lo = zs[i].t;
        let hi = if i + 1 < zs.len() { zs[i + 1].t } else { zs[0].t + TAU };
        let mid = (lo + hi) / 2.0;
        if !(dof(mid) > 0.0) {
            continue;
        }
        if hi - lo < 1e-6 {
            return refuse("tangent", &[("pair", kn)]);
        }
        let rl = ssi_ruling(a, mid);
        let vm = ssi_s(a, b, &rl, -1.0).ok;
        let vp = ssi_s(a, b, &rl, 1.0).ok;
        if vm != vp {
            return refuse("apex", &[("pair", kn)]);
        }
        if vm {
            out.push(mk(1.0, SsiMode::Loop, mid, (hi - lo) / 2.0));
        }
    }
    Ok(out)
}

/// A turned profile in the half plane (ρ, h): a circle `{c, r}` or a line `{p, d}` (`ray`: only t > eps).
#[derive(Clone, Copy)]
enum Prof {
    Circle { c: [f64; 2], r: f64 },
    Line { p: [f64; 2], d: [f64; 2], ray: bool },
}

/// Two circles' or a line's and a circle's meeting points in a half plane (ρ ≥ 0, h): the profiles of coaxial surfaces.
fn profile_hits(pp: Prof, qq: Prof, eps: f64) -> Result<Vec<[f64; 2]>, Refuse> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    match (pp, qq) {
        (Prof::Line { .. }, Prof::Line { .. }) => return Ok(out),
        (Prof::Line { p, d, ray }, Prof::Circle { c, r }) | (Prof::Circle { c, r }, Prof::Line { p, d, ray }) => {
            let w = [p[0] - c[0], p[1] - c[1]];
            let b = w[0] * d[0] + w[1] * d[1];
            let cc = w[0] * w[0] + w[1] * w[1] - r * r;
            let dd = b * b - cc;
            if dd.abs() <= 2.0 * eps * r {
                if p[0] - b * d[0] > eps {
                    return refuse("tangent", &[]);
                }
                return Ok(out);
            }
            if dd < 0.0 {
                return Ok(out);
            }
            for t in [-b - dd.sqrt(), -b + dd.sqrt()] {
                if !ray || t > eps {
                    out.push([p[0] + t * d[0], p[1] + t * d[1]]);
                }
            }
        }
        (Prof::Circle { c: pc, r: pr }, Prof::Circle { c: qc, r: qr }) => {
            let dx = qc[0] - pc[0];
            let dy = qc[1] - pc[1];
            let dd = hypot(dx, dy);
            if dd <= eps {
                return Ok(out);
            }
            if (dd - pr - qr).abs() <= eps || (dd - (pr - qr).abs()).abs() <= eps {
                let t = pr / dd * (if dd > (pr - qr).abs() + eps { 1.0 } else { js::or(js::sign(pr - qr), 1.0) });
                if pc[0] + dx * t > eps {
                    return refuse("tangent", &[]);
                }
                return Ok(out);
            }
            if dd > pr + qr || dd < (pr - qr).abs() {
                return Ok(out);
            }
            let x = (dd * dd + pr * pr - qr * qr) / (2.0 * dd);
            let y = jmax(0.0, pr * pr - x * x).sqrt();
            for sg in [1.0, -1.0] {
                out.push([pc[0] + (dx * x - sg * dy * y) / dd, pc[1] + (dy * x + sg * dx * y) / dd]);
            }
        }
    }
    out.retain(|q| q[0] > eps);
    Ok(out)
}

struct OffAxis {
    h: f64,
    rho: f64,
}
/// The axis point of r nearest q, and q's offset from the axis.
fn off_axis(r: &ASurf, q: V3) -> OffAxis {
    let w = sub(q, r.o);
    let h = dot(w, r.z);
    let foot = add(r.o, mul(r.z, h));
    OffAxis { h, rho: dist(q, foot) }
}
fn parallel(a: V3, b: V3) -> bool {
    len(cross(a, b)) < ANG
}

/// The result of [`intersect_ss`]: the same surface (1 normals agree, −1 opposite) or the curves of the intersection.
#[derive(Clone, Debug)]
pub enum SsOut {
    Same(i32),
    Curves(Vec<ACurve>),
    /// Two surfaces that meet along a curve WITHOUT crossing there (0.17, s-3329): no intersection curve, neither cuts the
    /// other (the JS `{ curves: [], touch: 1 }`). A Boolean leaves both faces whole.
    Touch,
}

fn curves(v: Vec<ACurve>) -> Result<SsOut, Refuse> {
    Ok(SsOut::Curves(v))
}

/// Closed-form surface–surface intersection; `Err` for a pair that has no closed form here.
pub fn intersect_ss(a1: &ASurf, a2: &ASurf, eps: f64) -> Result<SsOut, Refuse> {
    let same = same_surface(a1, a2, eps);
    if same != 0 {
        return Ok(SsOut::Same(same));
    }
    if a1.kind.rank() > a2.kind.rank() {
        return intersect_ss(a2, a1, eps);
    }
    let (s1, s2) = (a1, a2);
    let kn = format!("{}_{}", s1.kind.name(), s2.kind.name());
    let kk = kn.as_str();
    if s1.kind == SurfKind::Plane {
        let n = s1.n;
        if s2.kind == SurfKind::Plane {
            let cr = cross(n, s2.n);
            let l = len(cr);
            if l < ANG {
                return curves(Vec::new());
            }
            let d = mul(cr, 1.0 / l);
            let u = cross(d, n);
            return curves(vec![line(add(s1.o, mul(u, dot(sub(s2.o, s1.o), s2.n) / dot(u, s2.n))), d)]);
        }
        if s2.kind == SurfKind::Sphere {
            let dd = dot(sub(s2.o, s1.o), n);
            if dd.abs() >= s2.r - eps {
                return curves(Vec::new()); // apart, or touching in one point: no curve
            }
            let x = perp(n);
            return curves(vec![circle(sub(s2.o, mul(n, dd)), x, cross(n, x), (s2.r * s2.r - dd * dd).sqrt())]);
        }
        let cz = dot(s2.z, n);
        let sz = len(cross(s2.z, n));
        if s2.kind == SurfKind::Torus {
            let h0 = dot(sub(s1.o, s2.o), n) / (if cz.abs() > 0.5 { cz } else { 1.0 });
            if sz < ANG {
                // square to the axis: two circles about it
                if h0.abs() >= s2.r + eps {
                    return curves(Vec::new());
                }
                if (h0.abs() - s2.r).abs() <= eps {
                    return Ok(SsOut::Touch); // the plane lies on the tube's top or bottom circle: a touch, no crossing
                }
                let w = (s2.r * s2.r - h0 * h0).sqrt();
                let cc = add(s2.o, mul(s2.z, h0));
                if s2.big_r - w <= eps {
                    return refuse("tangent", &[("pair", kk)]);
                }
                return curves(vec![circle(cc, s2.x, s2.y, s2.big_r + w), circle(cc, s2.x, s2.y, s2.big_r - w)]);
            }
            if cz.abs() < ANG && dot(sub(s2.o, s1.o), n).abs() <= eps {
                // through the axis: the two circles of the tube
                let u = norm(cross(n, s2.z));
                return curves(vec![
                    circle(add(s2.o, mul(u, s2.big_r)), u, s2.z, s2.r),
                    circle(sub(s2.o, mul(u, s2.big_r)), mul(u, -1.0), s2.z, s2.r),
                ]);
            }
            // clear of the torus altogether (its centre circle reaches R*sz towards the plane, the tube r more), or touching it in one point
            if dot(sub(s2.o, s1.o), n).abs() - s2.big_r * sz >= s2.r - eps {
                return curves(Vec::new());
            }
            return refuse(&format!("pair_{kn}"), &[]); // a quartic (spiric) section, or Villarceau's circles: not built
        }
        if s2.kind == SurfKind::Cylinder {
            if sz < ANG {
                return curves(vec![circle(add(s2.o, mul(s2.z, dot(sub(s1.o, s2.o), n) / cz)), s2.x, s2.y, s2.r)]);
            }
            if cz.abs() < ANG {
                // the axis runs along the plane: two rulings, one (tangent: refused) or none
                let dd = dot(sub(s2.o, s1.o), n);
                if dd.abs() > s2.r + eps {
                    return curves(Vec::new());
                }
                if (dd.abs() - s2.r).abs() <= eps {
                    return Ok(SsOut::Touch); // the plane touches the cylinder along one ruling and stays on one side of it
                }
                let foot = sub(s2.o, mul(n, dd));
                let w = norm(cross(s2.z, n));
                let off = (s2.r * s2.r - dd * dd).sqrt();
                return curves(vec![line(add(foot, mul(w, off)), s2.z), line(sub(foot, mul(w, off)), s2.z)]);
            }
            let cc = add(s2.o, mul(s2.z, dot(sub(s1.o, s2.o), n) / cz));
            let m = norm(cross(n, s2.z));
            let mm = norm(cross(m, n));
            return curves(vec![ellipse(cc, mm, m, s2.r / cz.abs(), s2.r)]);
        }
        // plane – cone
        let hp = dot(sub(s1.o, s2.o), n);
        let (ca, sa) = (s2.a.jcos(), s2.a.jsin());
        // along the cone's ruling θ the plane is met at s = hp / den(θ), den = cos a·(z·n) + sin a·(e(θ)·n)
        let thn = dot(n, s2.y).jatan2(dot(n, s2.x));
        let kap = if sz < ANG { f64::INFINITY } else { -ca * cz / (sa * sz) };
        if hp.abs() <= eps {
            // through the apex: the two rulings in the plane, one ruling the plane touches along (refused), or the apex alone
            if kap.abs() > 1.0 + 1e-9 {
                return curves(Vec::new());
            }
            if kap.abs() > 1.0 - 1e-9 {
                return refuse("tangent", &[("pair", kk)]);
            }
            let ph = kap.jacos();
            return curves([thn + ph, thn - ph].iter().map(|th| line(s2.o, comb(s2.z, ca, e3(s2, *th), sa))).collect());
        }
        if sz < ANG {
            let h = hp / cz;
            return curves(if h > eps { vec![circle(add(s2.o, mul(s2.z, h)), s2.x, s2.y, h * s2.a.jtan())] } else { Vec::new() });
        }
        if !(cz.abs() > s2.a.jsin() + 1e-9) {
            // a parabola (the plane is parallel to one ruling: |kap| = 1) or one branch of a hyperbola
            let (lo, hi);
            if kap.abs() > 1.0 - 1e-9 {
                let th0 = if kap > 0.0 { thn } else { thn + PI };
                if (if kap > 0.0 { -1.0 } else { 1.0 }) * hp < 0.0 {
                    return curves(Vec::new());
                }
                lo = th0;
                hi = th0 + TAU;
            } else {
                let ph = kap.jacos();
                if hp > 0.0 {
                    lo = thn - ph;
                    hi = thn + ph;
                } else {
                    lo = thn + ph;
                    hi = thn + TAU - ph;
                }
            }
            return curves(vec![ssi_curve(*s2, *s1, 1.0, SsiMode::Open, f64::NAN, f64::NAN, lo, hi)]);
        }
        let e = norm(sub(n, mul(s2.z, cz)));
        let sn = dot(e, n);
        let sp = hp / (ca * cz + sa * sn);
        let sm = hp / (ca * cz - sa * sn);
        if !(sp > 0.0 && sm > 0.0) {
            return curves(Vec::new()); // the other nappe
        }
        let p1 = add(s2.o, mul(comb(s2.z, ca, e, sa), sp));
        let p2 = add(s2.o, mul(comb(s2.z, ca, e, -sa), sm));
        let cc = lerp(p1, p2, 0.5);
        let hc = dot(sub(cc, s2.o), s2.z);
        let b2 = hc * hc / (ca * ca) - dot(sub(cc, s2.o), sub(cc, s2.o));
        return curves(vec![ellipse(cc, norm(sub(p1, p2)), norm(cross(s2.z, e)), dist(p1, p2) / 2.0, jmax(0.0, b2).sqrt())]);
    }
    if s1.kind == SurfKind::Cylinder && s2.kind == SurfKind::Cylinder {
        if !parallel(s1.z, s2.z) {
            // crossing cylinders. Equal radii and axes that meet: two ellipses in the planes that halve the angle between the
            // axes. Anything else: an ssi curve on the thinner cylinder (the formula), or refused where the cylinders touch.
            let m = norm(cross(s1.z, s2.z));
            let gap = dot(sub(s2.o, s1.o), m);
            if (s1.r - s2.r).abs() <= eps && gap.abs() <= eps {
                let w0 = sub(s2.o, s1.o);
                let zz = dot(s1.z, s2.z);
                let t1 = (dot(w0, s1.z) - dot(w0, s2.z) * zz) / (1.0 - zz * zz);
                let cc = add(s1.o, mul(s1.z, t1));
                let mk = |sg: f64| {
                    let u = norm(comb(s1.z, 1.0, s2.z, sg));
                    let sin = len(cross(u, s1.z));
                    ellipse(cc, u, m, s1.r / sin, s1.r)
                };
                return curves(vec![mk(1.0), mk(-1.0)]);
            }
            let (a, b) = if s1.r <= s2.r { (s1, s2) } else { (s2, s1) };
            return curves(ssi_curves(a, b, eps, kk)?);
        }
        let q = sub(s2.o, s1.o);
        let w = sub(q, mul(s1.z, dot(q, s1.z)));
        let dd = len(w);
        if dd <= eps {
            return curves(Vec::new()); // one axis, different radii
        }
        if dd > s1.r + s2.r + eps || dd < (s1.r - s2.r).abs() - eps {
            return curves(Vec::new());
        }
        if (dd - s1.r - s2.r).abs() <= eps || (dd - (s1.r - s2.r).abs()).abs() <= eps {
            return Ok(SsOut::Touch); // parallel cylinders that touch along one ruling
        }
        let x = (dd * dd + s1.r * s1.r - s2.r * s2.r) / (2.0 * dd);
        let h = jmax(0.0, s1.r * s1.r - x * x).sqrt();
        let u = mul(w, 1.0 / dd);
        let t = cross(s1.z, u);
        let m = add(s1.o, mul(u, x));
        return curves(vec![line(add(m, mul(t, h)), s1.z), line(sub(m, mul(t, h)), s1.z)]);
    }
    if s1.kind == SurfKind::Cylinder && s2.kind == SurfKind::Sphere {
        let f = off_axis(s1, s2.o);
        if f.rho > eps {
            if f.rho > s1.r + s2.r + eps {
                return curves(Vec::new());
            }
            return curves(ssi_curves(s1, s2, eps, kk)?);
        }
        if s2.r < s1.r - eps {
            return curves(Vec::new());
        }
        if (s2.r - s1.r).abs() <= eps {
            return refuse("tangent", &[("pair", kk)]);
        }
        let hh = (s2.r * s2.r - s1.r * s1.r).sqrt();
        return curves(vec![circle(add(s2.o, mul(s1.z, hh)), s1.x, s1.y, s1.r), circle(sub(s2.o, mul(s1.z, hh)), s1.x, s1.y, s1.r)]);
    }
    if s1.kind == SurfKind::Cylinder && s2.kind == SurfKind::Cone {
        if !parallel(s1.z, s2.z) || off_axis(s1, s2.o).rho > eps {
            return curves(ssi_curves(s1, s2, eps, kk)?);
        }
        return curves(vec![circle(add(s2.o, mul(s2.z, s1.r / s2.a.jtan())), s2.x, s2.y, s1.r)]);
    }
    if s2.kind == SurfKind::Torus {
        // coaxial with the torus: both are turned profiles in the half plane (ρ, h) about one axis; where they meet, a circle
        if s1.kind == SurfKind::Torus || (s1.kind != SurfKind::Sphere && !parallel(s1.z, s2.z)) || off_axis(s2, s1.o).rho > eps {
            return refuse(&format!("pair_{kn}"), &[]);
        }
        let h1 = dot(sub(s1.o, s2.o), s2.z);
        let sg = if s1.kind == SurfKind::Sphere || dot(s1.z, s2.z) > 0.0 { 1.0 } else { -1.0 };
        let pr = match s1.kind {
            SurfKind::Cylinder => Prof::Line { p: [s1.r, 0.0], d: [0.0, 1.0], ray: false },
            SurfKind::Sphere => Prof::Circle { c: [0.0, h1], r: s1.r },
            _ => Prof::Line { p: [0.0, h1], d: [s1.a.jsin(), sg * s1.a.jcos()], ray: true },
        };
        let hits = match profile_hits(pr, Prof::Circle { c: [s2.big_r, 0.0], r: s2.r }, eps) {
            Ok(h) => h,
            Err(e) => return refuse(&e.why, &[("pair", kk)]),
        };
        return curves(hits.iter().map(|q| circle(add(s2.o, mul(s2.z, q[1])), s2.x, s2.y, q[0])).collect());
    }
    if s1.kind == SurfKind::Cone && s2.kind == SurfKind::Sphere {
        let f = off_axis(s1, s2.o);
        if f.rho > eps {
            return curves(ssi_curves(s1, s2, eps, kk)?);
        }
        let (ca, sa) = (s1.a.jcos(), s1.a.jsin());
        let disc = s2.r * s2.r - f.h * f.h * sa * sa;
        if f.h > 0.0 && (s2.r - f.h * sa).abs() <= eps {
            return refuse("tangent", &[("pair", kk)]);
        }
        if disc < 0.0 {
            return curves(Vec::new());
        }
        let mut out = Vec::new();
        for sv in [f.h * ca - disc.sqrt(), f.h * ca + disc.sqrt()] {
            if sv > eps {
                out.push(circle(add(s1.o, mul(s1.z, sv * ca)), s1.x, s1.y, sv * sa));
            }
        }
        return curves(out);
    }
    if s1.kind == SurfKind::Cone && s2.kind == SurfKind::Cone {
        if !parallel(s1.z, s2.z) || off_axis(s1, s2.o).rho > eps {
            return refuse(&format!("pair_{kn}"), &[]);
        }
        let sg = if dot(s1.z, s2.z) > 0.0 { 1.0 } else { -1.0 };
        let h2 = dot(sub(s2.o, s1.o), s1.z);
        let (t1, t2) = (s1.a.jtan(), s2.a.jtan());
        let den = t1 - sg * t2;
        if den.abs() < 1e-12 {
            return curves(Vec::new());
        }
        let h = -sg * h2 * t2 / den;
        return curves(if h > eps && sg * (h - h2) > eps { vec![circle(add(s1.o, mul(s1.z, h)), s1.x, s1.y, h * t1)] } else { Vec::new() });
    }
    // sphere – sphere
    let q = sub(s2.o, s1.o);
    let dd = len(q);
    if dd <= eps || dd >= s1.r + s2.r - eps || dd <= (s1.r - s2.r).abs() + eps {
        return curves(Vec::new());
    }
    let xx = (dd * dd + s1.r * s1.r - s2.r * s2.r) / (2.0 * dd);
    let n = mul(q, 1.0 / dd);
    let x = perp(n);
    curves(vec![circle(add(s1.o, mul(n, xx)), x, cross(n, x), jmax(0.0, s1.r * s1.r - xx * xx).sqrt())])
}

// ---------------------------------------------------------------------------------------------------- curve–curve

/// A meeting point of two curves: the point, the parameter on each, and whether they touch rather than cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CcPoint {
    pub p: V3,
    pub t1: f64,
    pub t2: f64,
    pub tangent: bool,
}

/// The result of [`intersect_cc`].
#[derive(Clone, Debug)]
pub enum CcOut {
    Same,
    Pts(Vec<CcPoint>),
}

fn line_conic(l: &ACurve, kc: &ACurve, eps: f64) -> Vec<CcPoint> {
    let mut out = Vec::new();
    let (ACurve::Line { p: lp, d: ld }, Some((kcc, kx, ky, ka, kb))) = (l, kc.conic()) else { return out };
    let n = cnormal(kc);
    let dn = dot(*ld, n);
    if dn.abs() > 1e-9 {
        let t = dot(sub(kcc, *lp), n) / dn;
        let p = cpoint(l, t);
        let t2 = cparam(kc, p);
        if dist(cpoint(kc, t2), p) <= eps {
            out.push(CcPoint { p, t1: t, t2, tangent: false });
        }
        return out;
    }
    if dot(sub(*lp, kcc), n).abs() > eps {
        return out;
    }
    let q = sub(*lp, kcc);
    let p0 = [dot(q, kx) / ka, dot(q, ky) / kb];
    let dv = [dot(*ld, kx) / ka, dot(*ld, ky) / kb];
    let aa = dv[0] * dv[0] + dv[1] * dv[1];
    let ts = -(p0[0] * dv[0] + p0[1] * dv[1]) / aa;
    let h = hypot(p0[0] + ts * dv[0], p0[1] + ts * dv[1]);
    let es = eps / jmin(ka, kb);
    if h > 1.0 + es {
        return out;
    }
    let put = |out: &mut Vec<CcPoint>, t: f64, tangent: bool| {
        let p = cpoint(l, t);
        out.push(CcPoint { p, t1: t, t2: (p0[1] + t * dv[1]).jatan2(p0[0] + t * dv[0]), tangent });
    };
    if h >= 1.0 - es {
        put(&mut out, ts, true);
        return out;
    }
    let dt = ((1.0 - h * h) / aa).sqrt();
    put(&mut out, ts - dt, false);
    put(&mut out, ts + dt, false);
    out
}

/// Curve–curve where one is an ssi curve Y = a ∩ b: the points of the other curve X on the one of a, b that X does not
/// lie on, kept when they are on Y's own branch.
fn numeric_cc(c1: &ACurve, c2: &ACurve, eps: f64) -> Result<CcOut, Refuse> {
    let swap = matches!(c1, ACurve::Ssi(_)) && !matches!(c2, ACurve::Ssi(_));
    let (x, y) = if swap { (c2, c1) } else { (c1, c2) };
    let ACurve::Ssi(ys) = y else { return Ok(CcOut::Pts(Vec::new())) };
    // which of Y's two surfaces X lies on: three of its points
    let ts: [f64; 3] =
        if matches!(x, ACurve::Line { .. }) { [-1e-3 * ys.sc, 0.0, 1e-3 * ys.sc] } else { [t_at(x, 0.17), t_at(x, 0.45), t_at(x, 0.83)] };
    let lim = jmax(100.0 * eps, if matches!(x, ACurve::Line { .. }) { 1e-5 * ys.sc } else { 0.0 });
    let on_s = |rec: &ASurf| ts.iter().all(|t| sdist(rec, cpoint(x, *t)) <= lim);
    let other = if !on_s(&ys.b) {
        Some(ys.b)
    } else if !on_s(&ys.a) {
        Some(ys.a)
    } else {
        None
    };
    let Some(other) = other else { return Ok(CcOut::Pts(Vec::new())) };
    let roots: Vec<Zero> = if let ACurve::Line { p, d } = x {
        ray_hits(&other, *p, *d)?.iter().map(|h| Zero { t: h.t, tangent: h.graze }).collect()
    } else {
        let (lo, hi) = if period(x) != 0.0 {
            (0.0, TAU)
        } else if let ACurve::Ssi(xs) = x {
            (xs.lo + 1e-7, xs.hi - 1e-7)
        } else if let ACurve::Bspline(xb) = x {
            c::domain(&xb.curve)
        } else {
            (0.0, TAU)
        };
        let lt = Cell::new(f64::NAN);
        let lp = Cell::new([0.0f64; 3]);
        let pt = |t: f64| -> V3 {
            if t != lt.get() {
                lt.set(t);
                lp.set(cpoint(x, t));
            }
            lp.get()
        };
        let fv = |t: f64| sval(&other, pt(t));
        let dv = |t: f64| dot(normal_at(&other, pt(t)), cderiv(x, t)); // ∇sval = the normal
        if matches!(x, ACurve::Ssi(_)) {
            // an ssi curve along another: NO proven bound. Its speed is taken as twice the largest of the cell's two ends and
            // middle (a measured value, not a bound), there is no second-derivative bound, and the cells go down to 1/4096
            let memo: RefCell<HashMap<u64, f64>> = RefCell::new(HashMap::new());
            let speed = |t: f64| -> f64 {
                let key = t.to_bits();
                if let Some(vv) = memo.borrow().get(&key) {
                    return *vv;
                }
                let vv = len(cderiv(x, t));
                let vv = if vv.is_finite() { vv } else { f64::INFINITY };
                memo.borrow_mut().insert(key, vv);
                vv
            };
            let lf = |a: f64, m: f64, b: f64| 2.0 * jmax(jmax(speed(a), speed(m)), speed(b));
            zeros_sub(
                &fv,
                &dv,
                lo,
                hi,
                &ZOpts { n: 32, l: Lip::Cell(&lf), l2: None, tol_f: eps, wrap: period(x) != 0.0, w_min: (hi - lo) / 4096.0 },
            )?
        } else {
            // a circle or an ellipse: its speed and its acceleration are at most its larger radius, |∇sval| ≤ 1
            let sp = cscale(x);
            let l2 = |m: f64, _w: f64| sp * sp * hbound(&other, pt(m), sp * _w / 2.0) + sp;
            zeros_sub(
                &fv,
                &dv,
                lo,
                hi,
                &ZOpts { n: 8, l: Lip::Const(sp), l2: Some(&l2), tol_f: eps, wrap: true, w_min: jmax(4.0 * eps / sp, 1e-12) },
            )?
        }
    };
    let mut pts = Vec::new();
    for r in roots {
        let p = cpoint(x, r.t);
        let t2 = cparam(y, p);
        if ys.mode == SsiMode::Open && !(t2 > ys.lo && t2 < ys.hi) {
            continue;
        }
        if !(dist(cpoint(y, t2), p) <= 4.0 * eps) {
            continue;
        }
        let tangent = r.tangent || len(cross(norm(cderiv(x, r.t)), norm(cderiv(y, t2)))) < 1e-6;
        pts.push(if swap { CcPoint { p, t1: t2, t2: r.t, tangent } } else { CcPoint { p, t1: r.t, t2, tangent } });
    }
    Ok(CcOut::Pts(pts))
}

/// Closed-form curve–curve intersection (whole curves).
pub fn intersect_cc(c1: &ACurve, c2: &ACurve, eps: f64) -> Result<CcOut, Refuse> {
    if matches!(c1, ACurve::Bspline(_)) || matches!(c2, ACurve::Bspline(_)) {
        return refuse("surface_other", &[]);
    }
    if same_curve(c1, c2, eps) {
        return Ok(CcOut::Same);
    }
    if matches!(c1, ACurve::Ssi(_)) || matches!(c2, ACurve::Ssi(_)) {
        return numeric_cc(c1, c2, eps);
    }
    if let (ACurve::Line { p: p1, d: d1 }, ACurve::Line { p: p2, d: d2 }) = (c1, c2) {
        let cr = cross(*d1, *d2);
        let n2 = dot(cr, cr);
        if n2 < ANG * ANG {
            return Ok(CcOut::Pts(Vec::new()));
        }
        let w = sub(*p2, *p1);
        let t1 = dot(cross(w, *d2), cr) / n2;
        let t2 = dot(cross(w, *d1), cr) / n2;
        let (q1, q2) = (cpoint(c1, t1), cpoint(c2, t2));
        return Ok(CcOut::Pts(if dist(q1, q2) <= eps {
            vec![CcPoint { p: lerp(q1, q2, 0.5), t1, t2, tangent: false }]
        } else {
            Vec::new()
        }));
    }
    if matches!(c1, ACurve::Line { .. }) {
        return Ok(CcOut::Pts(line_conic(c1, c2, eps)));
    }
    if matches!(c2, ACurve::Line { .. }) {
        return Ok(CcOut::Pts(
            line_conic(c2, c1, eps).iter().map(|x| CcPoint { p: x.p, t1: x.t2, t2: x.t1, tangent: x.tangent }).collect(),
        ));
    }
    let (Some((cc1, _, _, a1, b1)), Some((cc2, _, _, a2, b2))) = (c1.conic(), c2.conic()) else { return Ok(CcOut::Pts(Vec::new())) };
    let n1 = cnormal(c1);
    let n2 = cnormal(c2);
    let cr = cross(n1, n2);
    let l = len(cr);
    if l < ANG {
        if dot(sub(cc2, cc1), n1).abs() > eps {
            return Ok(CcOut::Pts(Vec::new()));
        }
        let dd = dist(cc1, cc2);
        if dd > jmax(a1, b1) + jmax(a2, b2) + eps {
            return Ok(CcOut::Pts(Vec::new()));
        }
        if a1 != b1 || a2 != b2 {
            return refuse("conic_pair", &[]); // two ellipses (or an ellipse and a circle) in one plane: a quartic, not built
        }
        let (r1, r2) = (a1, a2);
        if dd <= eps || dd < (r1 - r2).abs() - eps {
            return Ok(CcOut::Pts(Vec::new()));
        }
        let u = mul(sub(cc2, cc1), 1.0 / dd);
        let t = cross(n1, u);
        let xx = (dd * dd + r1 * r1 - r2 * r2) / (2.0 * dd);
        let touch = (dd - r1 - r2).abs() <= eps || (dd - (r1 - r2).abs()).abs() <= eps;
        let hs: Vec<f64> = if touch {
            vec![0.0]
        } else {
            let h = jmax(0.0, r1 * r1 - xx * xx).sqrt();
            vec![h, -h]
        };
        return Ok(CcOut::Pts(
            hs.iter()
                .map(|h| {
                    let p = add(cc1, comb(u, if touch { js::sign(xx) * r1 } else { xx }, t, *h));
                    CcPoint { p, t1: cparam(c1, p), t2: cparam(c2, p), tangent: touch }
                })
                .collect(),
        ));
    }
    let d = mul(cr, 1.0 / l);
    let u = cross(d, n1);
    let ln = line(add(cc1, mul(u, dot(sub(cc2, cc1), n2) / dot(u, n2))), d);
    let mut pts = Vec::new();
    for x in line_conic(&ln, c1, eps) {
        let t2 = cparam(c2, x.p);
        if dist(cpoint(c2, t2), x.p) <= eps {
            pts.push(CcPoint { p: x.p, t1: x.t2, t2, tangent: x.tangent });
        }
    }
    Ok(CcOut::Pts(pts))
}

// ---------------------------------------------------------------------------------------------------- the exact arc map

/// An A7.1 arc's angle map: its sweep, its piece count and the knot range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcMap {
    pub sweep: f64,
    pub n: f64,
    pub dom: [f64; 2],
}

/// Angle (from the arc's start) at parameter u of an n-piece A7.1 arc of the given sweep over the knot range dom.
pub fn arc_theta(a: &ArcMap, u: f64) -> f64 {
    let dth = a.sweep / a.n;
    let x = (u - a.dom[0]) / (a.dom[1] - a.dom[0]) * a.n;
    let kk = jmin(a.n - 1.0, jmax(0.0, x.floor()));
    (kk + 0.5) * dth + 2.0 * ((dth / 4.0).jtan() * (2.0 * (x - kk) - 1.0)).jatan()
}
/// The parameter of the angle th (from the arc's start).
pub fn arc_param(a: &ArcMap, th: f64) -> f64 {
    let dth = a.sweep / a.n;
    let kk = jmin(a.n - 1.0, jmax(0.0, (th / dth).floor()));
    let tau = (1.0 + ((th - (kk + 0.5) * dth) / 2.0).jtan() / (dth / 4.0).jtan()) / 2.0;
    a.dom[0] + (a.dom[1] - a.dom[0]) * (kk + tau) / a.n
}

struct ArcOf {
    c: V3,
    x: V3,
    y: V3,
    nrm: V3,
    r: f64,
    sweep: f64,
    n: f64,
    dom: [f64; 2],
}

/// Is the curve an A7.1 circular arc?
fn arc_of(cv: &Curve, tol: f64) -> Option<ArcOf> {
    let w = cv.w.as_ref()?;
    if cv.deg != 2 {
        return None;
    }
    let m = cv.cvs.len();
    if m < 3 || m % 2 == 0 || cv.knots.len() != m + 3 || w.len() != m {
        return None;
    }
    let n = (m - 1) / 2;
    let u = &cv.knots;
    let a = *u.first()?;
    let b = *u.last()?;
    let kt = 1e-12 * jmax(1.0, (b - a).abs());
    for i in 1..n {
        let want = a + (b - a) * i as f64 / n as f64;
        if (u[1 + 2 * i] - want).abs() > kt || (u[2 + 2 * i] - want).abs() > kt {
            return None;
        }
    }
    let w0 = w[0];
    let q = w[1] / w0;
    if !(q > 0.0 && q < 1.0) {
        return None;
    }
    for (i, wi) in w.iter().enumerate() {
        if (wi / w0 - if i % 2 == 1 { q } else { 1.0 }).abs() > 1e-12 {
            return None;
        }
    }
    let dth = 2.0 * q.jacos();
    let (p0, p1, p2) = (cv.cvs[0], cv.cvs[1], cv.cvs[2]);
    let r = dist(p0, p1) / (dth / 2.0).jtan();
    if !(r > tol) {
        return None;
    }
    let cc = add(p1, mul(norm(sub(lerp(p0, p2, 0.5), p1)), r / q));
    let x = norm(sub(p0, cc));
    let nn = norm(cross(sub(p0, cc), sub(p2, cc)));
    let y = cross(nn, x);
    for (i, pi) in cv.cvs.iter().enumerate() {
        let th = i as f64 / 2.0 * dth;
        let rr = if i % 2 == 1 { r / q } else { r };
        if dist(*pi, add(cc, comb(x, rr * th.jcos(), y, rr * th.jsin()))) > tol {
            return None;
        }
    }
    Some(ArcOf { c: cc, x, y, nrm: nn, r, sweep: n as f64 * dth, n: n as f64, dom: [a, b] })
}

fn col(sf: &Surface, j: usize) -> Option<Curve> {
    let cvs: Option<Vec<V3>> = sf.cvs.iter().map(|row| row.get(j).copied()).collect();
    let w = match &sf.w {
        Some(w) => Some(w.iter().map(|row| row.get(j).copied()).collect::<Option<Vec<f64>>>()?),
        None => None,
    };
    Some(Curve { deg: sf.deg_u, knots: sf.knots_u.clone(), cvs: cvs?, w })
}
fn row_of(sf: &Surface, i: usize) -> Option<Curve> {
    Some(Curve {
        deg: sf.deg_v,
        knots: sf.knots_v.clone(),
        cvs: sf.cvs.get(i)?.clone(),
        w: match &sf.w {
            Some(w) => Some(w.get(i)?.clone()),
            None => None,
        },
    })
}
fn amap(a: &ArcOf) -> ArcMap {
    ArcMap { sweep: a.sweep, n: a.n, dom: a.dom }
}

/// The type of an exact (u, v) map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapType {
    Affine,
    Rev,
    Sph,
}

/// The exact map between a patch's (u, v) and the analytic parameters (a, b) of a record. `Affine` uses `o`, `eu`, `ev`,
/// `du`, `dv`; `Rev` (a turned line or arc) uses `swap`, `ath`, `th0`, `dir`, `lin`, `dom`; `Sph` uses `swap`, `ath`,
/// `th0`, `dir`, `aph`, `ph0`, `sig`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvMap {
    pub kind: MapType,
    pub swap: bool,
    pub ath: ArcMap,
    pub th0: f64,
    pub dir: f64,
    pub lin: [f64; 2],
    pub dom: [f64; 2],
    pub aph: ArcMap,
    pub ph0: f64,
    pub sig: f64,
    pub o: V3,
    pub eu: V3,
    pub ev: V3,
    pub du: [f64; 2],
    pub dv: [f64; 2],
}

const NO_ARC: ArcMap = ArcMap { sweep: 0.0, n: 1.0, dom: [0.0, 1.0] };

impl UvMap {
    fn blank(kind: MapType) -> UvMap {
        UvMap {
            kind,
            swap: false,
            ath: NO_ARC,
            th0: 0.0,
            dir: 1.0,
            lin: [0.0; 2],
            dom: [0.0, 1.0],
            aph: NO_ARC,
            ph0: 0.0,
            sig: 1.0,
            o: [0.0; 3],
            eu: [0.0; 3],
            ev: [0.0; 3],
            du: [0.0, 1.0],
            dv: [0.0, 1.0],
        }
    }
}

/// What `recognise` found: the surface kind (`None`: JS `'other'`), its record and its exact map.
#[derive(Clone, Debug)]
pub struct Recognised {
    pub kind: Option<SurfKind>,
    pub rec: Option<ASurf>,
    pub map: Option<UvMap>,
}

fn rec_line_arc(sf: &Surface, swap: bool, tol: f64) -> Option<(SurfKind, ASurf, UvMap)> {
    // u: an arc, v: straight between two coaxial arcs with one start direction (extrude, ruled, a revolved line)
    if sf.deg_v != 1 || sf.cvs.first()?.len() != 2 {
        return None;
    }
    if let Some(w) = &sf.w {
        for row in w {
            if (row.first()? - row.get(1)?).abs() > 1e-12 * row.first()? {
                return None;
            }
        }
    }
    let c0 = col(sf, 0)?;
    let c1 = col(sf, 1)?;
    let a0 = arc_of(&c0, tol);
    let a1 = arc_of(&c1, tol);
    let point = |cv: &Curve| -> Option<V3> {
        let first = *cv.cvs.first()?;
        if cv.cvs.iter().all(|p| dist(*p, first) <= tol) { Some(first) } else { None }
    };
    let arc = a0.as_ref().or(a1.as_ref())?;
    let dom = s::domain_v(sf);
    let dom = [dom.0, dom.1];
    if let (Some(a0), Some(a1)) = (&a0, &a1) {
        if dot(a0.nrm, a1.nrm) < 1.0 - 1e-12 || dot(a0.x, a1.x) < 1.0 - 1e-12 || (a0.sweep - a1.sweep).abs() > 1e-12 || a0.n != a1.n {
            return None;
        }
        let dc = sub(a1.c, a0.c);
        let hh = dot(dc, a0.nrm);
        if len(sub(dc, mul(a0.nrm, hh))) > tol {
            return None;
        }
        if (a0.r - a1.r).abs() <= tol {
            if hh.abs() <= tol {
                return None;
            }
            let rec = ASurf::cylinder(a0.c, a0.x, a0.y, a0.nrm, a0.r);
            let map = UvMap { swap, ath: amap(a0), th0: 0.0, dir: 1.0, lin: [0.0, hh], dom, ..UvMap::blank(MapType::Rev) };
            return Some((SurfKind::Cylinder, rec, map));
        }
        if hh.abs() <= tol {
            return None; // a flat ring: a plane (found before this), no map
        }
        let ha = -a0.r * hh / (a1.r - a0.r);
        let o = add(a0.c, mul(a0.nrm, ha));
        let far = if a0.r > a1.r { a0 } else { a1 };
        let z = norm(sub(far.c, o));
        let a = far.r.jatan2(dist(far.c, o));
        let dir = if dot(z, a0.nrm) > 0.0 { 1.0 } else { -1.0 };
        let s_of = |xx: &ArcOf| dot(sub(xx.c, o), z) / a.jcos();
        if s_of(a0) < -tol || s_of(a1) < -tol {
            return None; // the patch crosses the apex: two nappes
        }
        let rec = ASurf::cone(o, a0.x, cross(z, a0.x), z, a);
        let map = UvMap {
            swap,
            ath: amap(a0),
            th0: 0.0,
            dir,
            lin: [jmax(0.0, s_of(a0)), jmax(0.0, s_of(a1))],
            dom,
            ..UvMap::blank(MapType::Rev)
        };
        return Some((SurfKind::Cone, rec, map));
    }
    let apex = point(if a0.is_some() { &c1 } else { &c0 })?;
    let q = sub(apex, arc.c);
    let hh = dot(q, arc.nrm);
    if len(sub(q, mul(arc.nrm, hh))) > tol || hh.abs() <= tol {
        return None;
    }
    let z = norm(sub(arc.c, apex));
    let a = arc.r.jatan2(hh.abs());
    let dir = if dot(z, arc.nrm) > 0.0 { 1.0 } else { -1.0 };
    let s_a = hh.abs() / a.jcos();
    let rec = ASurf::cone(apex, arc.x, cross(z, arc.x), z, a);
    let map = UvMap {
        swap,
        ath: amap(arc),
        th0: 0.0,
        dir,
        lin: if a0.is_some() { [s_a, 0.0] } else { [0.0, s_a] },
        dom,
        ..UvMap::blank(MapType::Rev)
    };
    Some((SurfKind::Cone, rec, map))
}

fn rec_sphere(sf: &Surface, swap: bool, tol: f64) -> Option<(SurfKind, ASurf, UvMap)> {
    // u: the profile arc (a meridian), v: the turn round the axis
    if sf.deg_u != 2 || sf.deg_v != 2 || sf.w.is_none() {
        return None;
    }
    let a = arc_of(&col(sf, 0)?, tol)?;
    let mut bq: Option<ArcOf> = None;
    let mut i = 0;
    while i < sf.cvs.len() && bq.is_none() {
        let row = row_of(sf, i)?;
        let rw = row.w.as_ref()?;
        let w0 = *rw.first()?;
        let norm_w: Vec<f64> = rw.iter().map(|x| x / w0).collect();
        let b = arc_of(&Curve { w: Some(norm_w), ..row }, tol);
        if let Some(b) = b {
            if b.r > 0.05 * a.r {
                bq = Some(b);
            }
        }
        i += 2;
    }
    let bq = bq?;
    let z = bq.nrm;
    let q = sub(a.c, bq.c);
    let off = sub(q, mul(z, dot(q, z)));
    let rm = len(off);
    if dot(a.nrm, z).abs() > 1e-9 {
        return None;
    }
    let x = bq.x;
    let y = cross(z, x);
    if dot(a.x, y).abs() > 1e-9 || dot(a.y, y).abs() > 1e-9 {
        return None;
    }
    let ph0 = dot(a.x, z).jatan2(dot(a.x, x));
    let sig = if dot(cross(a.x, a.y), y) < 0.0 { 1.0 } else { -1.0 }; // the meridian turns from x towards z
    let map = UvMap { swap, ath: amap(&bq), th0: 0.0, dir: 1.0, aph: amap(&a), ph0, sig, ..UvMap::blank(MapType::Sph) };
    if rm > tol {
        // the profile circle's centre is off the axis, on the patch's own start direction: a torus (a ring: R > r)
        if dot(off, y).abs() > tol || dot(off, x) < 0.0 || !(rm > a.r + tol) {
            return None;
        }
        return Some((SurfKind::Torus, ASurf::torus(sub(a.c, off), x, y, z, rm, a.r, 0.0), map));
    }
    Some((SurfKind::Sphere, ASurf::sphere(a.c, x, y, z, a.r), map))
}

/// (u, v) → the analytic parameters (a, b).
pub fn uv_to_chart(map: &UvMap, rec: &ASurf, u: f64, vv: f64) -> [f64; 2] {
    if map.kind == MapType::Affine {
        let p = add(map.o, comb(map.eu, (u - map.du[0]) / (map.du[1] - map.du[0]), map.ev, (vv - map.dv[0]) / (map.dv[1] - map.dv[0])));
        return chart(rec, p);
    }
    let arc_first = (map.kind == MapType::Rev) != map.swap; // a turned line: the arc runs in u; a sphere: the turn runs in v
    let pt = if arc_first { u } else { vv };
    let pw = if arc_first { vv } else { u };
    let th = map.th0 + map.dir * arc_theta(&map.ath, pt);
    if map.kind == MapType::Rev {
        return [th, map.lin[0] + (map.lin[1] - map.lin[0]) * (pw - map.dom[0]) / (map.dom[1] - map.dom[0])];
    }
    [th, map.ph0 + map.sig * arc_theta(&map.aph, pw)]
}

/// (a, b) → (u, v). For a turned surface, a = θ is first brought into the patch's own turn (th0 … th0 + dir·sweep).
pub fn chart_to_uv(map: &UvMap, rec: &ASurf, a: f64, b: f64) -> [f64; 2] {
    if map.kind == MapType::Affine {
        let q = sub(at(rec, a, b), map.o);
        let g11 = dot(map.eu, map.eu);
        let g12 = dot(map.eu, map.ev);
        let g22 = dot(map.ev, map.ev);
        let b1 = dot(q, map.eu);
        let b2 = dot(q, map.ev);
        let det = g11 * g22 - g12 * g12;
        return [
            map.du[0] + (map.du[1] - map.du[0]) * (b1 * g22 - b2 * g12) / det,
            map.dv[0] + (map.dv[1] - map.dv[0]) * (b2 * g11 - b1 * g12) / det,
        ];
    }
    let mut d = (a - map.th0) * map.dir;
    let sw = map.ath.sweep;
    let slack = 1e-9;
    if d < -slack || d > sw + slack {
        d -= TAU * (d / TAU).floor(); // an angle already inside the patch's turn stays (its end is not its start)
    }
    d = jmin(sw, jmax(0.0, d));
    let pt = arc_param(&map.ath, d);
    let mut e = if map.kind == MapType::Rev { 0.0 } else { (b - map.ph0) * map.sig };
    if rec.kind == SurfKind::Torus && (e < -slack || e > map.aph.sweep + slack) {
        e -= TAU * (e / TAU).floor(); // a torus's φ turns too
    }
    let pw = if map.kind == MapType::Rev {
        map.dom[0] + (map.dom[1] - map.dom[0]) * (b - map.lin[0]) / (map.lin[1] - map.lin[0])
    } else {
        arc_param(&map.aph, jmin(map.aph.sweep, jmax(0.0, e)))
    };
    if (map.kind == MapType::Rev) != map.swap { [pt, pw] } else { [pw, pt] }
}

/// What a NURBS surface is, with its record and its exact (u, v) map; checked against the surface itself on a grid.
pub fn recognise(sf: &Surface) -> Recognised {
    let other = Recognised { kind: None, rec: None, map: None };
    let (Some(first), Some(last)) = (sf.cvs.first(), sf.cvs.last()) else { return other };
    if first.is_empty() || sf.cvs.iter().any(|r| r.len() != first.len()) {
        return other;
    }
    let size = s::size(sf);
    let tol = REL * size;
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    // a plane: every control point in one plane
    let p00 = first[0];
    let p10 = last[0];
    let p01 = first[first.len() - 1];
    let p11 = last[last.len() - 1];
    let nrm = cross(sub(p10, p00), sub(p01, p00));
    if len(nrm) > 1e-12 * size * size {
        let n = norm(nrm);
        if sf.cvs.iter().flatten().all(|p| dot(sub(*p, p00), n).abs() <= tol) {
            let x = norm(sub(p10, p00));
            let rec = ASurf::plane(p00, x, cross(n, x), n);
            let count: usize = sf.cvs.iter().map(|r| r.len()).sum();
            let para = sf.deg_u == 1 && sf.deg_v == 1 && count == 4 && sf.w.is_none() && dist(add(p10, p01), add(p00, p11)) <= tol;
            let map = if para {
                Some(UvMap { o: p00, eu: sub(p10, p00), ev: sub(p01, p00), du: [ua, ub], dv: [va, vb], ..UvMap::blank(MapType::Affine) })
            } else {
                None
            };
            return Recognised { kind: Some(SurfKind::Plane), rec: Some(rec), map };
        }
    }
    let swapped = s::swap(sf);
    let got = rec_line_arc(sf, false, tol)
        .or_else(|| rec_line_arc(&swapped, true, tol))
        .or_else(|| rec_sphere(sf, false, tol))
        .or_else(|| rec_sphere(&swapped, true, tol));
    let Some((kind, rec, map)) = got else { return other };
    // the check: the record and the map give the surface's own points
    for fu in [0.07, 0.31, 0.5, 0.83] {
        for fv in [0.11, 0.42, 0.66, 0.93] {
            let u = ua + (ub - ua) * fu;
            let vv = va + (vb - va) * fv;
            let [a, b] = uv_to_chart(&map, &rec, u, vv);
            if dist(at(&rec, a, b), s::point(sf, u, vv)) > tol {
                return other;
            }
            let back = chart_to_uv(&map, &rec, a, b);
            if (back[0] - u).abs() > 1e-9 * (ub - ua) || (back[1] - vv).abs() > 1e-9 * (vb - va) {
                return other;
            }
        }
    }
    Recognised { kind: Some(kind), rec: Some(rec), map: Some(map) }
}

// ---------------------------------------------------------------------------------------------------- exact patches

/// An exact NURBS patch of a record with its (u, v) map.
#[derive(Clone, Debug)]
pub struct Patch {
    pub surface: Surface,
    pub map: UvMap,
}

/// The exact planar patch x0…x1 × y0…y1 of a plane record.
pub fn plane_patch(rec: &ASurf, r: [f64; 4]) -> Patch {
    let [x0, x1, y0, y1] = r;
    let pp = |a: f64, b: f64| at(rec, a, b);
    let surface = k::planar_patch(pp(x0, y0), pp(x1, y0), pp(x1, y1), pp(x0, y1));
    let map = UvMap {
        o: pp(x0, y0),
        eu: sub(pp(x1, y0), pp(x0, y0)),
        ev: sub(pp(x0, y1), pp(x0, y0)),
        du: [0.0, 1.0],
        dv: [0.0, 1.0],
        ..UvMap::blank(MapType::Affine)
    };
    Patch { surface, map }
}

/// The patch θa…θb (at most one turn) × w0…w1 of a cylinder (w = h), cone (w = s ≥ 0), sphere or torus (w = φ).
pub fn rev_patch(rec: &ASurf, r: [f64; 4]) -> Result<Patch, &'static str> {
    let [ta, tb, w0, w1] = r;
    if rec.kind == SurfKind::Torus && rec.tube {
        // the tube chart: φ = ta … tb round the tube (u), θ = −w1 … −w0 round the axis (v)
        let xt = e3(rec, -w1);
        let surface = k::revolve(&c::arc(add(rec.o, mul(xt, rec.big_r)), xt, rec.z, rec.r, ta, tb)?, rec.o, rec.z, w1 - w0)?;
        let map = UvMap {
            swap: true,
            ath: ArcMap { sweep: tb - ta, n: (surface.cvs.len() as f64 - 1.0) / 2.0, dom: [0.0, 1.0] },
            th0: ta,
            dir: 1.0,
            aph: ArcMap { sweep: w1 - w0, n: (surface.cvs.first().map_or(0.0, |q| q.len() as f64) - 1.0) / 2.0, dom: [0.0, 1.0] },
            ph0: w1,
            sig: -1.0,
            ..UvMap::blank(MapType::Sph)
        };
        return Ok(Patch { surface, map });
    }
    let sweep = tb - ta;
    let xx = e3(rec, ta);
    let yy = cross(rec.z, xx);
    let surface;
    let map;
    if rec.kind == SurfKind::Cylinder {
        let arc = c::arc(add(rec.o, mul(rec.z, w0)), xx, yy, rec.r, 0.0, sweep)?;
        surface = k::extrude(&arc, mul(rec.z, w1 - w0));
        map = UvMap {
            swap: false,
            ath: ArcMap { sweep, n: (surface.cvs.len() as f64 - 1.0) / 2.0, dom: [0.0, 1.0] },
            th0: ta,
            dir: 1.0,
            lin: [w0, w1],
            dom: [0.0, 1.0],
            ..UvMap::blank(MapType::Rev)
        };
    } else if rec.kind == SurfKind::Cone {
        surface = k::revolve(&c::line(at(rec, ta, w0), at(rec, ta, w1)), rec.o, rec.z, sweep)?;
        let nn = surface.cvs.first().map_or(0.0, |q| q.len() as f64);
        map = UvMap {
            swap: true,
            ath: ArcMap { sweep, n: (nn - 1.0) / 2.0, dom: [0.0, 1.0] },
            th0: ta,
            dir: 1.0,
            lin: [w0, w1],
            dom: [0.0, 1.0],
            ..UvMap::blank(MapType::Rev)
        };
    } else {
        let centre = if rec.kind == SurfKind::Torus { add(rec.o, mul(xx, rec.big_r)) } else { rec.o };
        surface = k::revolve(&c::arc(centre, xx, rec.z, rec.r, w0, w1)?, rec.o, rec.z, sweep)?;
        let nn = surface.cvs.first().map_or(0.0, |q| q.len() as f64);
        map = UvMap {
            swap: false,
            ath: ArcMap { sweep, n: (nn - 1.0) / 2.0, dom: [0.0, 1.0] },
            th0: ta,
            dir: 1.0,
            aph: ArcMap { sweep: w1 - w0, n: (surface.cvs.len() as f64 - 1.0) / 2.0, dom: [0.0, 1.0] },
            ph0: w0,
            sig: 1.0,
            ..UvMap::blank(MapType::Sph)
        };
    }
    Ok(Patch { surface, map })
}
