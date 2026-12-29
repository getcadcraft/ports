//! nurbs/blend.js, the solid-building half — cc-nurbs (0.9 SU.747c, MW.410 … MW.1660). Ported from
//! `modelcraft-v0.17.0/app/nurbs/blend.js`: `prepare` (everything up to the closed tool solid of a fillet: the edge on both exact
//! surfaces, the rolling-ball stations, the section lofted into the fillet surface, the walls and end caps), `finish` (the Boolean's
//! result checked against the bound and reported), `painted`, `fillet`, `edgeMarks`, `chainPlan`, `chainCheck`, `chainMarks`.
//!
//! The mesh Boolean of the fillet goes through [`crate::nurbs_solid_mesh::boolean`] with the host's [`MeshEngine`]. A surface is
//! "the same surface" when it is equal by value (the JS compares by object identity).

use std::collections::HashMap;

use crate::js;
use crate::nurbs_blend as nb;
use crate::nurbs_blend::{Ball, BallOpts, Law, RadiusPoint, Station};
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::{Doc, Item as DocItem, SolidRec};
use crate::nurbs_fit as fit;
use crate::nurbs_solid as so;
use crate::nurbs_solid::{NewFace, Sew, SewFace, SewOpts};
use crate::nurbs_solid_mesh::{self as sm, BoolRes, BooleanOpts, MeshEngine, Tangent};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};
use crate::nurbs_vec as v;

pub type P3 = [f64; 3];
type R<T> = Result<T, Fail>;
const DEG: f64 = 180.0 / std::f64::consts::PI;

pub(crate) fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
pub(crate) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
pub(crate) fn len(a: P3) -> f64 {
    v::len(&a)
}
pub(crate) fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
pub(crate) fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
pub(crate) fn lerp(a: P3, b: P3, tt: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt, a[2] + (b[2] - a[2]) * tt]
}
pub(crate) fn angle(a: P3, b: P3) -> f64 {
    v::angle(&a, &b)
}
fn r4(x: f64) -> f64 {
    js::round(x * 1e4) / 1e4
}
fn txt(x: &str) -> FailVar {
    FailVar::Text(x.to_string())
}
fn num(x: f64) -> FailVar {
    FailVar::Num(x)
}
fn nm_of(name: &str, id: &str) -> String {
    if name.is_empty() { id.to_string() } else { name.to_string() }
}
fn fail<T>(code: &'static str, vars: Vec<(&'static str, FailVar)>) -> R<T> {
    Err(Fail::with(code, vars))
}
fn kf(e: &'static str) -> Fail {
    Fail::new(e)
}
fn domain_mid(sf: &Surface) -> (f64, f64) {
    let (a, b) = s::domain_u(sf);
    let (cc, d) = s::domain_v(sf);
    ((a + b) / 2.0, (cc + d) / 2.0)
}

/// The outward normal of a face at (u, v): the surface normal times the face's sign.
fn n_out(sf: &Surface, sign: f64, u: f64, vv: f64) -> P3 {
    mul(s::normal(sf, u, vv), sign)
}

// ------------------------------------------------------------------------------------------------ options and results

/// One typed place of a run's radius law.
#[derive(Clone, Debug)]
pub struct TypedPoint {
    pub t: f64,
    pub radius: f64,
    pub joint: bool,
}

/// A joint of a run, as the caller names it (`chain.joints`).
#[derive(Clone, Copy, Debug)]
pub struct JointSpec {
    pub at: f64,
    pub radius: f64,
}

/// `chain`: the round runs along several edges that flow into each other as one tool.
#[derive(Clone, Debug)]
pub struct ChainSpec {
    pub pieces: Vec<(String, String)>,
    pub closed: bool,
    pub joints: Option<Vec<JointSpec>>,
}

/// The options of [`prepare`] / [`fillet`] (the JS defaults).
#[derive(Clone, Debug)]
pub struct FilletOpts {
    pub radius: f64,
    pub radius2: Option<f64>,
    pub tol: f64,
    pub name: String,
    pub section: String,
    pub rho: f64,
    pub weight: f64,
    pub distance2: Option<f64>,
    pub points: Option<Vec<RadiusPoint>>,
    pub law: String,
    pub width: Option<f64>,
    pub joint: Option<[bool; 2]>,
    pub chain: Option<ChainSpec>,
}
impl Default for FilletOpts {
    fn default() -> Self {
        FilletOpts {
            radius: 5.0,
            radius2: None,
            tol: so::TOL,
            name: String::new(),
            section: "circular".into(),
            rho: 0.5,
            weight: 1.0,
            distance2: None,
            points: None,
            law: "smooth".into(),
            width: None,
            joint: None,
            chain: None,
        }
    }
}

/// What the built surface says about the law (`lawInfo`).
#[derive(Clone, Debug)]
pub struct LawInfo {
    pub law: String,
    pub taper: Option<f64>,
    pub typed: Option<Vec<TypedPoint>>,
    /// `(t, radius, measured)` per law point.
    pub points: Option<Vec<(f64, f64, f64)>>,
    pub width: Option<f64>,
    pub min_chord: Option<f64>,
    pub max_chord: Option<f64>,
}

/// One joint of a run in the report.
#[derive(Clone, Debug)]
pub struct JointReport {
    pub at: usize,
    pub t: f64,
    pub faces: [String; 2],
    pub angle: f64,
    pub radius: f64,
    pub measured_before: f64,
    pub measured_after: f64,
    pub jump: f64,
}

/// `chainInfo`.
#[derive(Clone, Debug)]
pub struct ChainInfo {
    pub length: f64,
    pub closed: bool,
    pub parts: usize,
    pub joints: Vec<JointReport>,
}

/// The end of a fillet: radius and touch points.
#[derive(Clone, Copy, Debug)]
pub struct EndInfo {
    pub r: f64,
    pub p_a: P3,
    pub p_b: P3,
}

/// What `prepare` returns: the document with the tool solid added and everything `finish` and the corner code need.
#[derive(Clone, Debug)]
pub struct Prep {
    pub doc: Doc,
    pub slanted: bool,
    pub tool_id: String,
    pub convex: bool,
    pub tangent_to: Vec<Tangent>,
    pub sw: Sew,
    pub sol: SolidRec,
    pub fsurf: Surface,
    pub tol: f64,
    pub bound: f64,
    pub l: f64,
    pub n: usize,
    pub dev: f64,
    pub tangent: f64,
    pub curv: f64,
    pub kind: String,
    pub rho: Option<f64>,
    pub weight: Option<f64>,
    pub weight_held: Option<f64>,
    pub distance2: Option<f64>,
    pub closed: bool,
    pub r0: f64,
    pub r1: f64,
    pub r_max: f64,
    pub law_info: Option<LawInfo>,
    pub lawed: bool,
    pub name_a: String,
    pub name_b: String,
    pub a: Surface,
    pub bs: Surface,
    pub chain_info: Option<ChainInfo>,
    pub t0: P3,
    pub t1: P3,
    pub ends: [EndInfo; 2],
    pub face_ids: (String, String),
    pub e0: P3,
    pub e1: P3,
    pub edge: (String, String),
}

/// The fillet's own numbers in a report (`report.fillet`).
#[derive(Clone, Debug)]
pub struct FilletReport {
    pub radius: f64,
    pub radius2: f64,
    pub convex: bool,
    pub length: f64,
    pub closed_edge: bool,
    pub stations: usize,
    pub deviation: f64,
    pub changed: f64,
    pub bound: f64,
    pub tangent: f64,
    pub section: String,
    pub rho: Option<f64>,
    pub weight: Option<f64>,
    pub weight_held: Option<f64>,
    pub distance2: Option<f64>,
    pub curvature: f64,
    pub law: Option<LawInfo>,
    pub chain: Option<ChainInfo>,
    pub faces: [String; 2],
    pub face: Vec<String>,
}

/// What `fillet` and `finish` return: document, the solid's id, the Boolean's report and the fillet's.
#[derive(Clone, Debug)]
pub struct FilletOut {
    pub doc: Doc,
    pub id: String,
    pub boolean: sm::BoolReport,
    pub fillet: FilletReport,
}

// ------------------------------------------------------------------------------------------------ the pieces of the edge

struct Pt {
    p: P3,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    ends: Option<Vec<usize>>,
}

struct Part {
    ia: usize,
    ib: usize,
    fa_trim: Option<Trim>,
    fb_trim: Option<Trim>,
    a: Surface,
    bs: Surface,
    name_a: String,
    name_b: String,
    segs: Vec<nb::Seg>,
    cl: bool,
    s_a: f64,
    s_b: f64,
    pts: Vec<Pt>,
    cum: Vec<f64>,
    l: f64,
}

struct At {
    e: P3,
    t: P3,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    n_a: P3,
    n_b: P3,
    part: usize,
}

#[derive(Clone, Debug)]
struct BallS {
    s: f64,
    r: f64,
    c: P3,
    p_a: P3,
    p_b: P3,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    n_a: P3,
    n_b: P3,
    e: P3,
    t: P3,
    part: Option<usize>,
    w_a: Option<P3>,
    w_b: Option<P3>,
    d1: f64,
    d2: f64,
    m_a: Option<P3>,
    m_b: Option<P3>,
}

impl BallS {
    fn station(&self) -> Station {
        Station { t: self.t, n_a: self.n_a, n_b: self.n_b, p_a: self.p_a, p_b: self.p_b, uv_a: self.uv_a, uv_b: self.uv_b }
    }
}

struct Cx<'a> {
    parts: &'a [Part],
    offs: &'a [f64],
    size: f64,
    sigma: f64,
    closed: bool,
    l: f64,
    width: Option<f64>,
    two: bool,
    distance2: f64,
    curved_faces: bool,
    law: Option<&'a Law>,
    r0: f64,
    r1: f64,
    slant: [bool; 2],
    last_w: std::cell::Cell<Option<f64>>,
}

impl Cx<'_> {
    fn part_of(&self, s: f64) -> usize {
        let mut kk = 0;
        while kk < self.parts.len() - 1 && s > self.offs[kk + 1] + 1e-9 * self.size {
            kk += 1;
        }
        kk
    }
    /// A point of the edge at arc length s, on both surfaces, with its tangent.
    fn at(&self, s0: f64, force: Option<usize>) -> At {
        let kk = force.unwrap_or_else(|| self.part_of(s0));
        let pt = &self.parts[kk];
        let cum = &pt.cum;
        let pts = &pt.pts;
        let ss = js::min(pt.l, js::max(0.0, s0 - self.offs[kk]));
        let mut i = 1;
        while i < cum.len() - 1 && cum[i] < ss {
            i += 1;
        }
        let f = js::min(1.0, js::max(0.0, (ss - cum[i - 1]) / js::max(1e-300, cum[i] - cum[i - 1])));
        let (p0, p1) = (&pts[i - 1], &pts[i]);
        let m = nb::meet(&pt.a, &pt.bs, lerp(p0.p, p1.p, f), Some(p0.uv_a), Some(p0.uv_b), self.size);
        let n_a = n_out(&pt.a, pt.s_a, m.uv_a[0], m.uv_a[1]);
        let n_b = n_out(&pt.bs, pt.s_b, m.uv_b[0], m.uv_b[1]);
        let mut tg = norm(cross(n_a, n_b));
        if len(tg) < 0.5 {
            tg = norm(sub(p1.p, p0.p));
        }
        if dot(tg, sub(p1.p, p0.p)) < 0.0 {
            tg = mul(tg, -1.0);
        }
        At { e: m.p, t: tg, uv_a: m.uv_a, uv_b: m.uv_b, n_a, n_b, part: kk }
    }
    fn r_at(&self, s: f64) -> f64 {
        match self.law {
            Some(lp) => nb::law_at(lp, s / self.l),
            None => self.r0 + (self.r1 - self.r0) * (if self.closed { 0.0 } else { s / self.l }),
        }
    }
    fn width_radius(&self, prev: Option<&BallS>, e: &At) -> R<f64> {
        let width = self.width.unwrap_or(0.0);
        let p0 = &self.parts[0];
        let (name_a, name_b) = (&p0.name_a, &p0.name_b);
        let chord_at = |r: f64| -> Option<f64> {
            let o = BallOpts {
                uv_a: Some(prev.map_or(e.uv_a, |p| p.uv_a)),
                uv_b: Some(prev.map_or(e.uv_b, |p| p.uv_b)),
                s_a: p0.s_a,
                s_b: p0.s_b,
                size: self.size,
            };
            let b = nb::rolling_ball(&p0.a, &p0.bs, e.e, e.t, r, self.sigma, &o)?;
            if b.ok_a && b.ok_b { Some(dist(b.p_a, b.p_b)) } else { None }
        };
        let turn = angle(e.n_a, e.n_b);
        let half = (js::max(1e-6, js::min(std::f64::consts::PI - 1e-6, turn)) / 2.0).sin();
        let mut r = match (prev, self.last_w.get()) {
            (Some(_), Some(w)) => w,
            _ => width / (2.0 * half),
        };
        let mut cc = chord_at(r);
        let mut tries = 0;
        while cc.is_none() && tries < 12 {
            tries += 1;
            r *= 0.7;
            cc = chord_at(r);
        }
        let nm = format!("{name_a}, {name_b}");
        let werr = || Fail::with("nurbs.err.fillet_width", vec![("name", txt(&nm)), ("width", num(r4(width)))]);
        let Some(mut cc) = cc else { return Err(werr()) };
        let mut r1 = r * (1.0 + 1e-3);
        let mut c1 = chord_at(r1);
        for _ in 0..60 {
            if (cc - width).abs() <= 1e-11 * self.size {
                self.last_w.set(Some(r));
                return Ok(r);
            }
            let Some(c1v) = c1 else { break };
            if (c1v - cc).abs() < 1e-300 {
                break;
            }
            let mut rn = r + (width - cc) * (r1 - r) / (c1v - cc);
            if !(rn > 0.0) || !rn.is_finite() {
                rn = r * (if width > cc { 1.5 } else { 0.5 });
            }
            rn = js::min(js::max(rn, r * 0.25), r * 4.0);
            let Some(cn) = chord_at(rn) else { break };
            r1 = r;
            c1 = Some(cc);
            r = rn;
            cc = cn;
        }
        if (cc - width).abs() <= 1e-9 * self.size {
            self.last_w.set(Some(r));
            return Ok(r);
        }
        Err(werr())
    }
    #[allow(clippy::too_many_arguments)]
    fn walk_along(&self, sf: &Surface, sg: f64, e: &At, uv0: [f64; 2], dir0: P3, d: f64, nm: &str) -> R<(f64, f64, P3, f64, P3)> {
        let ends = || Fail::with("nurbs.err.fillet_radius", vec![("name", txt(nm)), ("radius", num(r4(d)))]);
        const STEPS: usize = 40;
        let h = d / STEPS as f64;
        let on_face = |p: P3, uv0: [f64; 2]| -> (f64, f64, P3) {
            let mut uv = uv0;
            let mut q = p;
            let mut r = (uv[0], uv[1], q, 0.0);
            for _ in 0..12 {
                r = s::closest_point(sf, q, Some((uv[0], uv[1])));
                uv = [r.0, r.1];
                let off = dot(sub(r.2, e.e), e.t);
                if off.abs() <= 1e-11 * self.size {
                    break;
                }
                q = sub(r.2, mul(e.t, off));
            }
            (r.0, r.1, r.2)
        };
        let mut p = e.e;
        let mut uv = uv0;
        let mut dir = dir0;
        let mut n = n_out(sf, sg, uv0[0], uv0[1]);
        let mut done = 0.0f64;
        let mut mid: Option<P3> = None;
        for _ in 0..4 * STEPS {
            let step = js::min(h, d - done);
            if step <= 1e-8 * d {
                return Ok((uv[0], uv[1], p, done, mid.unwrap_or(p)));
            }
            let r = on_face(add(p, mul(dir, step)), uv);
            let chord = dist(r.2, p);
            if step > h / 4.0 && chord < 0.6 * step {
                return Err(ends());
            }
            let n1 = n_out(sf, sg, r.0, r.1);
            let turn = angle(n, n1);
            done += chord * (1.0 + turn * turn / 24.0);
            p = r.2;
            uv = [r.0, r.1];
            n = n1;
            if mid.is_none() && done >= d / 2.0 {
                mid = Some(p);
            }
            let mut next = cross(e.t, n);
            if len(next) < 1e-9 {
                return Err(ends());
            }
            next = norm(next);
            dir = if dot(next, dir) < 0.0 { mul(next, -1.0) } else { next };
        }
        Err(ends())
    }
    fn station_two(&self, s: f64, prev: Option<&BallS>, e: &At, d1: f64) -> R<BallS> {
        let p0 = &self.parts[0];
        let (a, bs, s_a, s_b) = (&p0.a, &p0.bs, p0.s_a, p0.s_b);
        let (name_a, name_b) = (&p0.name_a, &p0.name_b);
        let fails = |nm: &str, d: f64| Fail::with("nurbs.err.fillet_radius", vec![("name", txt(nm)), ("radius", num(r4(d)))]);
        let away = |n: P3, n_other: P3| -> P3 {
            let mut d = norm(cross(e.t, n));
            if dot(d, n_other) * self.sigma < 0.0 {
                d = mul(d, -1.0);
            }
            d
        };
        let put = |sf: &Surface, uv0: [f64; 2], dir: P3, d: f64, nm: &str| -> R<(f64, f64, P3)> {
            let q = s::closest_point(sf, add(e.e, mul(dir, d)), Some((uv0[0], uv0[1])));
            if dist(q.2, e.e) < 0.9 * d {
                return Err(fails(nm, d));
            }
            Ok((q.0, q.1, q.2))
        };
        let flat_a = flat_face(a, self.size);
        let flat_b = flat_face(bs, self.size);
        let dir_a = away(e.n_a, e.n_b);
        let dir_b = away(e.n_b, e.n_a);
        // (u, v, point, along, mid)
        let qa: (f64, f64, P3, Option<f64>, Option<P3>) = if flat_a {
            let q = put(a, prev.map_or(e.uv_a, |p| p.uv_a), dir_a, d1, name_a)?;
            (q.0, q.1, q.2, None, None)
        } else {
            let q = self.walk_along(a, s_a, e, e.uv_a, dir_a, d1, name_a)?;
            (q.0, q.1, q.2, Some(q.3), Some(q.4))
        };
        let qb: (f64, f64, P3, Option<f64>, Option<P3>) = if flat_b {
            let q = put(bs, prev.map_or(e.uv_b, |p| p.uv_b), dir_b, self.distance2, name_b)?;
            (q.0, q.1, q.2, None, None)
        } else {
            let q = self.walk_along(bs, s_b, e, e.uv_b, dir_b, self.distance2, name_b)?;
            (q.0, q.1, q.2, Some(q.3), Some(q.4))
        };
        let uv_a = [qa.0, qa.1];
        let uv_b = [qb.0, qb.1];
        let n_a = n_out(a, s_a, uv_a[0], uv_a[1]);
        let n_b = n_out(bs, s_b, uv_b[0], uv_b[1]);
        let mt = match nb::line_meet(qa.2, mul(n_a, self.sigma), qb.2, mul(n_b, self.sigma)) {
            Some(m) => Some(m.x),
            None if self.curved_faces => Some(lerp(qa.2, qb.2, 0.5)),
            None => None,
        };
        let Some(x) = mt else { return fail("nurbs.err.fillet_conic", vec![("name", txt(&format!("{name_a}, {name_b}")))]) };
        let end = !self.closed && (s <= 1e-9 * self.l || s >= self.l * (1.0 - 1e-9));
        if !end {
            if !t::contains(a, p0.fa_trim.as_ref(), uv_a[0], uv_a[1]) {
                return Err(fails(name_a, d1));
            }
            if !t::contains(bs, p0.fb_trim.as_ref(), uv_b[0], uv_b[1]) {
                return Err(fails(name_b, self.distance2));
            }
        }
        Ok(BallS {
            s,
            r: js::max(d1, self.distance2),
            c: x,
            p_a: qa.2,
            p_b: qb.2,
            uv_a,
            uv_b,
            n_a,
            n_b,
            e: e.e,
            t: e.t,
            part: None,
            w_a: Some(mul(n_a, -self.sigma)),
            w_b: Some(mul(n_b, -self.sigma)),
            d1: qa.3.unwrap_or_else(|| dist(qa.2, e.e)),
            d2: qb.3.unwrap_or_else(|| dist(qb.2, e.e)),
            m_a: qa.4,
            m_b: qb.4,
        })
    }
    fn ball_at(&self, s: f64, prev: Option<&BallS>) -> R<BallS> {
        let e = self.at(s, None);
        let pt = &self.parts[e.part];
        let (a, bs, s_a, s_b) = (&pt.a, &pt.bs, pt.s_a, pt.s_b);
        let (name_a, name_b) = (&pt.name_a, &pt.name_b);
        let prev = prev.filter(|p| p.part == Some(e.part));
        let r = if self.width.is_some() { self.width_radius(prev, &e)? } else { self.r_at(s) };
        if self.two {
            return self.station_two(s, prev, &e, r);
        }
        let o = BallOpts {
            uv_a: Some(prev.map_or(e.uv_a, |p| p.uv_a)),
            uv_b: Some(prev.map_or(e.uv_b, |p| p.uv_b)),
            s_a,
            s_b,
            size: self.size,
        };
        let b = nb::rolling_ball(a, bs, e.e, e.t, r, self.sigma, &o);
        let end = !self.closed && (s <= 1e-9 * self.l || s >= self.l * (1.0 - 1e-9));
        let rf = |nm: &str| Fail::with("nurbs.err.fillet_radius", vec![("name", txt(nm)), ("radius", num(r4(r)))]);
        let Some(b) = b else { return Err(rf(&format!("{name_a}, {name_b}"))) };
        if !b.ok_a {
            return Err(rf(name_a));
        }
        if !b.ok_b {
            return Err(rf(name_b));
        }
        if !end && !(!self.closed && ((self.slant[0] && s < 4.0 * r) || (self.slant[1] && self.l - s < 4.0 * r))) {
            if !t::contains(a, pt.fa_trim.as_ref(), b.uv_a[0], b.uv_a[1]) {
                return Err(rf(name_a));
            }
            if !t::contains(bs, pt.fb_trim.as_ref(), b.uv_b[0], b.uv_b[1]) {
                return Err(rf(name_b));
            }
        }
        for (s0, sg, uv, nm) in [(a, s_a, b.uv_a, name_a), (bs, s_b, b.uv_b, name_b)] {
            let across = norm(cross(e.t, n_out(s0, sg, uv[0], uv[1])));
            let kk = s::normal_curvature(s0, uv[0], uv[1], across) * sg * self.sigma;
            if kk * r >= 1.0 - 1e-9 {
                return Err(rf(nm));
            }
        }
        Ok(ball_of(s, r, &b, &e))
    }
}

fn ball_of(s: f64, r: f64, b: &Ball, e: &At) -> BallS {
    BallS {
        s,
        r,
        c: b.c,
        p_a: b.p_a,
        p_b: b.p_b,
        uv_a: b.uv_a,
        uv_b: b.uv_b,
        n_a: b.n_a,
        n_b: b.n_b,
        e: e.e,
        t: e.t,
        part: Some(e.part),
        w_a: None,
        w_b: None,
        d1: 0.0,
        d2: 0.0,
        m_a: None,
        m_b: None,
    }
}

/// Is the surface flat (every control point on the plane through its first one)?
fn flat_face(sf: &Surface, size: f64) -> bool {
    let (mu, mv) = domain_mid(sf);
    let n = s::normal(sf, mu, mv);
    let p0 = sf.cvs[0][0];
    sf.cvs.iter().all(|row| row.iter().all(|q| dot(sub(*q, p0), n).abs() <= 1e-7 * size))
}

/// The sewn solid's faces for the sewing.
pub(crate) fn sew_faces_of(items: &[&DocItem]) -> Vec<SewFace> {
    items
        .iter()
        .filter_map(|i| {
            i.surface().map(|sf| SewFace {
                item: crate::nurbs_brep::Item { surface: sf.clone(), trim: i.trim.clone() },
                id: i.id.clone(),
                open_at: None,
            })
        })
        .collect()
}

fn pos_of(sw: &Sew, vi: u32) -> P3 {
    let i = vi as usize * 3;
    [
        sw.positions.get(i).copied().unwrap_or(0.0),
        sw.positions.get(i + 1).copied().unwrap_or(0.0),
        sw.positions.get(i + 2).copied().unwrap_or(0.0),
    ]
}

/// The sewn solid of `solid_id`, refused when it does not close (the opening of `prepare` and `chainPlan`).
fn sewn_closed(doc: &Doc, faces: &[&DocItem], sol: &SolidRec, tol: f64) -> R<Sew> {
    let sw = so::sew(&sew_faces_of(faces), &SewOpts { tol, ..SewOpts::default() })?;
    if !sw.closed {
        return fail(
            "nurbs.err.solid_open",
            vec![
                ("name", txt(&nm_of(&sol.name, &sol.id))),
                ("edges", num((sw.open_edges + sw.non_manifold) as f64)),
                ("gap", num(js::round(sw.gap * 1e4) / 1e4)),
                ("tol", num(tol)),
            ],
        );
    }
    let _ = doc;
    Ok(sw)
}

fn min_of(xs: impl Iterator<Item = f64>) -> f64 {
    xs.fold(f64::INFINITY, js::min)
}
fn max_of(xs: impl Iterator<Item = f64>) -> f64 {
    xs.fold(f64::NEG_INFINITY, js::max)
}

fn bbox_size(p: &[f64]) -> f64 {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for ch in p.as_chunks::<3>().0.iter() {
        for kk in 0..3 {
            lo[kk] = js::min(lo[kk], ch[kk]);
            hi[kk] = js::max(hi[kk], ch[kk]);
        }
    }
    js::max(1e-9, dist(lo, hi))
}

// ------------------------------------------------------------------------------------------------ prepare

/// `prepare(doc, solidId, faceA, faceB, opts)`: the first half of a fillet: everything up to the closed tool solid, which is added to
/// the patch set (not yet used). The tool depends only on the two faces' own surfaces and the sewn solid, so several of them can be
/// prepared on the same solid and cut one after the other.
#[allow(clippy::cognitive_complexity)]
pub fn prepare(doc: &Doc, solid_id: &str, face_a: &str, face_b: &str, o: &FilletOpts) -> R<Prep> {
    let tol = o.tol;
    let (r0, r1) = (o.radius, o.radius2.unwrap_or(o.radius));
    if !(r0.is_finite() && r0 > 0.0 && r1.is_finite() && r1 > 0.0) {
        return Err(kf("nurbs.err.fillet_size"));
    }
    let kind = o.section.as_str();
    if !nb::SECTIONS.contains(&kind) && kind != "chamfer" {
        return fail("nurbs.err.fillet_section", vec![("section", txt(kind))]);
    }
    let two = o.distance2.is_some_and(|d| d != 0.0);
    let distance2 = o.distance2.unwrap_or(0.0);
    if two && !(distance2.is_finite() && distance2 > 0.0) {
        return Err(kf("nurbs.err.fillet_size"));
    }
    if two && kind == "circular" {
        return Err(kf("nurbs.err.fillet_two_circular"));
    }
    if kind == "conic" && !(o.rho.is_finite() && o.rho >= nb::RHO_MIN && o.rho <= nb::RHO_MAX) {
        return fail("nurbs.err.fillet_rho", vec![("rho", txt(&js::num_str(o.rho))), ("min", num(nb::RHO_MIN)), ("max", num(nb::RHO_MAX))]);
    }
    if kind == "tangent" && !(o.weight.is_finite() && o.weight >= nb::WEIGHT_MIN && o.weight <= nb::WEIGHT_MAX) {
        return fail(
            "nurbs.err.fillet_weight",
            vec![("weight", txt(&js::num_str(o.weight))), ("min", num(nb::WEIGHT_MIN)), ("max", num(nb::WEIGHT_MAX))],
        );
    }
    let chain = o.chain.as_ref();
    let law_given = o.points.is_some() || chain.is_some_and(|c| c.joints.as_ref().is_some_and(|j| !j.is_empty()));
    let mut law_pts: Option<Law> = None;
    let mut typed: Option<Vec<TypedPoint>> = None;
    let mut zero_err: Option<Fail> = None;
    if chain.is_none() {
        if let Some(points) = &o.points {
            match nb::norm_points(points, r0, r1, &o.law) {
                Ok(l) => law_pts = Some(l),
                Err(e) => {
                    if e.code == "nurbs.err.fillet_points"
                        && e.vars.iter().any(|(k2, v2)| *k2 == "why" && *v2 == FailVar::Text("zero".into()))
                    {
                        zero_err = Some(e);
                    } else {
                        return Err(e);
                    }
                }
            }
        }
    }
    let want_w = o.width.is_some();
    let width = o.width.unwrap_or(0.0);
    if want_w && !(width.is_finite() && width > 0.0) {
        return Err(kf("nurbs.err.fillet_size"));
    }
    if (law_given || want_w) && (law_given && want_w || two) {
        return Err(kf("nurbs.err.fillet_law_excl"));
    }
    if (law_given || want_w) && kind != "circular" {
        return Err(kf("nurbs.err.fillet_law_section"));
    }
    if chain.is_some() && (want_w || two || (kind != "circular" && kind != "tangent")) {
        return Err(kf("nurbs.err.fillet_law_excl"));
    }
    let sol = so::solid(doc, solid_id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", txt(solid_id))]))?.clone();
    let faces = so::faces_of(doc, solid_id)?;
    let pairs: Vec<(String, String)> = match chain {
        Some(c) => c.pieces.clone(),
        None => vec![(face_a.to_string(), face_b.to_string())],
    };
    let sol_nm = nm_of(&sol.name, &sol.id);
    let mut parts: Vec<Part> = Vec::new();
    for (a, b) in &pairs {
        let ia = faces.iter().position(|f| f.id == *a);
        let ib = faces.iter().position(|f| f.id == *b);
        let Some(ia) = ia else { return fail("nurbs.err.fillet_face", vec![("id", txt(a)), ("solid", txt(&sol_nm))]) };
        let ib = match ib {
            Some(ib) if ib != ia => ib,
            _ => return fail("nurbs.err.fillet_face", vec![("id", txt(b)), ("solid", txt(&sol_nm))]),
        };
        let (fa, fb) = (faces[ia], faces[ib]);
        let (Some(sa), Some(sb)) = (fa.surface(), fb.surface()) else {
            return fail("nurbs.err.fillet_face", vec![("id", txt(a)), ("solid", txt(&sol_nm))]);
        };
        parts.push(Part {
            ia,
            ib,
            fa_trim: fa.trim.clone(),
            fb_trim: fb.trim.clone(),
            a: sa.clone(),
            bs: sb.clone(),
            name_a: nm_of(&fa.name, &fa.id),
            name_b: nm_of(&fb.name, &fb.id),
            segs: Vec::new(),
            cl: false,
            s_a: 1.0,
            s_b: 1.0,
            pts: Vec::new(),
            cum: Vec::new(),
            l: 0.0,
        });
    }
    let sw = sewn_closed(doc, &faces, &sol, tol)?;
    for pt in parts.iter_mut() {
        let chains = nb::edge_chains(&sw.tris, &sw.tri_face, sw.triangles, pt.ia, pt.ib);
        if chains.is_empty() {
            return fail("nurbs.err.fillet_edge", vec![("a", txt(&pt.name_a)), ("b", txt(&pt.name_b))]);
        }
        if chains.len() > 1 {
            return fail("nurbs.err.fillet_edges", vec![("a", txt(&pt.name_a)), ("b", txt(&pt.name_b)), ("n", num(chains.len() as f64))]);
        }
        pt.segs = chains[0].segs.clone();
        pt.cl = chains[0].closed;
        if chain.is_some() && pt.cl {
            return fail("nurbs.err.fillet_chain_gap", vec![("a", txt(&pt.name_a)), ("b", txt(&pt.name_b))]);
        }
    }
    let closed = match chain {
        Some(c) => c.closed,
        None => parts[0].cl,
    };
    let name_a = parts[0].name_a.clone();
    let name_b =
        if chain.is_some() { parts.iter().map(|x| x.name_b.clone()).collect::<Vec<_>>().join(", ") } else { parts[0].name_b.clone() };
    let size = bbox_size(&sw.positions);
    let pos = |vi: u32| pos_of(&sw, vi);

    // the outward sign of each face's surface normal (the sewn mesh is outward)
    let sign_of = |fi: usize| -> f64 {
        let mut sg = 0.0f64;
        let Some(sf) = faces[fi].surface() else { return 1.0 };
        let mut tt = 0;
        while tt < sw.triangles && sg.abs() < 20.0 {
            if sw.tri_face[tt] as usize == fi {
                let p: Vec<P3> = (0..3).map(|j| pos(sw.tris[tt * 3 + j])).collect();
                let gv = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                if len(gv) >= 1e-12 * size * size {
                    let cu = &sw.corner_uv;
                    let u = (cu[tt * 6] + cu[tt * 6 + 2] + cu[tt * 6 + 4]) / 3.0;
                    let vv = (cu[tt * 6 + 1] + cu[tt * 6 + 3] + cu[tt * 6 + 5]) / 3.0;
                    sg += js::sign(dot(gv, s::normal(sf, u, vv)));
                }
            }
            tt += 1;
        }
        if sg >= 0.0 { 1.0 } else { -1.0 }
    };
    for pt in parts.iter_mut() {
        pt.s_a = sign_of(pt.ia);
        pt.s_b = sign_of(pt.ib);
    }
    let (s_a, s_b) = (parts[0].s_a, parts[0].s_b);

    let uv_of = |tt: usize, j: usize| -> [f64; 2] { [sw.corner_uv[tt * 6 + j * 2], sw.corner_uv[tt * 6 + j * 2 + 1]] };
    let end_faces_of = |ia: usize, ib: usize, vi: u32| -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for tt in 0..sw.triangles {
            for j in 0..3 {
                let f = sw.tri_face[tt] as usize;
                if sw.tris[tt * 3 + j] == vi && f != ia && f != ib && !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        out
    };
    let nparts = parts.len();
    for pk in 0..nparts {
        let (ia, ib) = (parts[pk].ia, parts[pk].ib);
        let mut raw: Vec<(u32, [f64; 2], [f64; 2])> =
            parts[pk].segs.iter().map(|sg| (sg.a, uv_of(sg.t, sg.k), uv_of(sg.tw.0, (sg.tw.1 + 1) % 3))).collect();
        if !parts[pk].cl {
            if let Some(sg) = parts[pk].segs.last() {
                raw.push((sg.b, uv_of(sg.t, (sg.k + 1) % 3), uv_of(sg.tw.0, sg.tw.1)));
            }
        }
        let mut pts: Vec<Pt> = raw
            .iter()
            .map(|q| {
                let m = nb::meet(&parts[pk].a, &parts[pk].bs, pos(q.0), Some(q.1), Some(q.2), size);
                Pt { p: m.p, uv_a: m.uv_a, uv_b: m.uv_b, ends: None }
            })
            .collect();
        let mut run_ends: Vec<(usize, u32)> = Vec::new();
        if !closed && pk == 0 {
            run_ends.push((0, parts[pk].segs[0].a));
        }
        if !closed && pk == nparts - 1 {
            run_ends.push((pts.len() - 1, parts[pk].segs[parts[pk].segs.len() - 1].b));
        }
        for (kk, vi) in run_ends {
            let ends = end_faces_of(ia, ib, vi);
            let mut list: Vec<&Surface> = vec![&parts[pk].a, &parts[pk].bs];
            for fi in &ends {
                if let Some(sf) = faces[*fi].surface() {
                    list.push(sf);
                }
            }
            let mut uvs: Vec<Option<[f64; 2]>> = vec![None; list.len()];
            let mut q = pts[kk].p;
            uvs[0] = Some(pts[kk].uv_a);
            uvs[1] = Some(pts[kk].uv_b);
            for _ in 0..60 {
                let mut ps: Vec<P3> = Vec::new();
                for (i, sf) in list.iter().enumerate() {
                    let r = s::closest_point(sf, q, uvs[i].map(|x| (x[0], x[1])));
                    uvs[i] = Some([r.0, r.1]);
                    ps.push(r.2);
                }
                let n = ps.len() as f64;
                let nq: P3 = [0, 1, 2].map(|cc| ps.iter().fold(0.0, |x, y| x + y[cc]) / n);
                let moved = dist(nq, q);
                q = nq;
                if moved < 1e-13 * size {
                    break;
                }
            }
            pts[kk] = Pt { p: q, uv_a: uvs[0].unwrap_or([0.0; 2]), uv_b: uvs[1].unwrap_or([0.0; 2]), ends: Some(ends) };
        }
        if parts[pk].cl {
            let f = Pt { p: pts[0].p, uv_a: pts[0].uv_a, uv_b: pts[0].uv_b, ends: pts[0].ends.clone() };
            pts.push(f);
        }
        let mut cum = vec![0.0];
        for i in 1..pts.len() {
            let x = cum[i - 1] + dist(pts[i].p, pts[i - 1].p);
            cum.push(x);
        }
        parts[pk].l = cum[cum.len() - 1];
        parts[pk].cum = cum;
        parts[pk].pts = pts;
    }
    let mut offs = vec![0.0];
    for pt in &parts {
        let l = offs[offs.len() - 1] + pt.l;
        offs.push(l);
    }
    let l_total = offs[offs.len() - 1];
    if !(l_total > 1e-9 * size) || parts.iter().any(|pt| !(pt.l > 1e-9 * size)) {
        return fail("nurbs.err.fillet_edge", vec![("a", txt(&name_a)), ("b", txt(&name_b))]);
    }
    // MW.1660 curved faces
    let flat_all = flat_face(&parts[0].a, size) && flat_face(&parts[0].bs, size);
    let curved_faces = two && !flat_all;
    // convex or concave: does face A leave the edge below face B's tangent plane? (needs `at`, so a first context with sigma 0 is
    // only used for `at`, which does not read sigma)
    let cx0 = Cx {
        parts: &parts,
        offs: &offs,
        size,
        sigma: 0.0,
        closed,
        l: l_total,
        width: None,
        two: false,
        distance2: 0.0,
        curved_faces: false,
        law: None,
        r0,
        r1,
        slant: [false, false],
        last_w: std::cell::Cell::new(None),
    };
    let mut convexes: Vec<bool> = Vec::new();
    for (kk, pt) in parts.iter().enumerate() {
        let mid_i = pt.segs.len() / 2;
        let mid = &pt.segs[mid_i];
        let em = lerp(pos(mid.a), pos(mid.b), 0.5);
        let st = cx0.at(offs[kk] + pt.cum[mid_i] + 0.5 * dist(pos(mid.a), pos(mid.b)), Some(kk));
        convexes.push(dot(sub(pos(mid.third), em), st.n_b) < 0.0);
    }
    let convex = convexes[0];
    if chain.is_some() && !convexes.iter().all(|x| *x) {
        return fail("nurbs.err.fillet_chain_convex", vec![("a", txt(&name_a)), ("b", txt(&name_b))]);
    }
    let sigma = if convex { -1.0 } else { 1.0 };
    // MW.1137: a run: the places of its joints, the turn at each, the law
    let mut joint_t: Vec<f64> = (0..nparts).map(|kk| offs[kk] / l_total).collect();
    if !closed {
        joint_t.push(1.0);
    }
    struct JointInfo {
        at: usize,
        t: f64,
        faces: [String; 2],
        angle: f64,
    }
    let mut joint_info: Vec<JointInfo> = Vec::new();
    if let Some(ch) = chain {
        let m = nparts;
        let upto = if closed { m } else { m - 1 };
        for kk in 0..upto {
            let q = (kk + 1) % m;
            let (x, y) = (&parts[kk], &parts[q]);
            let t0 = cx0.at(offs[kk + 1], Some(kk)).t;
            let t1 = cx0.at(offs[q], Some(q)).t;
            let ang = (js::max(-1.0, js::min(1.0, dot(t0, t1)))).acos() * DEG;
            let shared: Vec<usize> = [x.ia, x.ib].into_iter().filter(|f| *f == y.ia || *f == y.ib).collect();
            let other = |pt: &Part| if shared.contains(&pt.ia) { pt.name_b.clone() } else { pt.name_a.clone() };
            let (a, b) = (other(x), other(y));
            if !(ang <= nb::CHAIN_DEGREES) {
                return fail(
                    "nurbs.err.fillet_chain_angle",
                    vec![("a", txt(&a)), ("b", txt(&b)), ("angle", num(js::round(ang * 100.0) / 100.0)), ("max", num(nb::CHAIN_DEGREES))],
                );
            }
            joint_info.push(JointInfo {
                at: q,
                t: if kk + 1 == m && closed { 0.0 } else { offs[kk + 1] / l_total },
                faces: [a, b],
                angle: ang,
            });
        }
        if law_given || (r1 - r0).abs() > 1e-12 {
            let mut list: Vec<(f64, f64, bool)> = match &o.points {
                Some(p) => p.iter().map(|q| (q.t, q.radius, false)).collect(),
                None => Vec::new(),
            };
            if let Some(js_) = ch.joints.as_ref().filter(|j| !j.is_empty()) {
                let max_j = if closed { m - 1 } else { m } as f64;
                let mut named: Vec<f64> = Vec::new();
                for j in js_ {
                    let at0 = j.at;
                    if !js::is_integer(at0) || at0 < 0.0 || at0 > max_j || named.contains(&at0) {
                        return fail("nurbs.err.fillet_chain_joint", vec![("at", num(at0)), ("max", num(max_j))]);
                    }
                    named.push(at0);
                    let tt = if at0 as usize == m { 1.0 } else { joint_t[at0 as usize] };
                    list.push((tt, j.radius, true));
                }
                js::sort_by(&mut list, |x, y| x.0 - y.0);
            }
            if list.is_empty() {
                list.push((0.0, r0, false));
                list.push((1.0, r1, false));
            }
            if closed && (r1 - r0).abs() > 1e-12 {
                return Err(kf("nurbs.err.fillet_closed_var"));
            }
            let rps: Vec<RadiusPoint> = list.iter().map(|q| RadiusPoint { t: q.0, radius: q.1, slope: None }).collect();
            law_pts = Some(if closed { nb::norm_points_closed(&rps, r0, &o.law)? } else { nb::norm_points(&rps, r0, r1, &o.law)? });
            typed = Some(list.iter().map(|q| TypedPoint { t: q.0, radius: q.1, joint: q.2 }).collect());
        }
    }
    let pts0_ends_flat_check = |pts: &[Pt], kk: usize, s0: f64| -> R<()> {
        let e = cx0.at(s0, None);
        let ends = pts[kk].ends.clone().unwrap_or_default();
        let flat = ends.iter().any(|fi| {
            faces[*fi]
                .surface()
                .is_some_and(|sf| sf.cvs.iter().all(|row| row.iter().all(|p| dot(sub(*p, pts[kk].p), e.t).abs() <= 1e-7 * size)))
        });
        if !flat {
            let nm = match ends.first() {
                None => name_a.clone(),
                Some(fi) => nm_of(&faces[*fi].name, &faces[*fi].id),
            };
            return fail("nurbs.err.fillet_end", vec![("name", txt(&nm))]);
        }
        Ok(())
    };
    if !convex && !closed {
        let pts = &parts[0].pts;
        pts0_ends_flat_check(pts, 0, 0.0)?;
        pts0_ends_flat_check(pts, pts.len() - 1, l_total)?;
    }
    if let Some(e) = zero_err.take() {
        if closed {
            let tv = e.vars.iter().find(|x| x.0 == "t").map(|x| x.1.clone()).unwrap_or(FailVar::Num(f64::NAN));
            return fail("nurbs.err.fillet_closed_zero", vec![("t", tv)]);
        }
        return Err(e);
    }
    if closed && law_pts.is_some() && chain.is_none() {
        if (r1 - r0).abs() > 1e-12 {
            return Err(kf("nurbs.err.fillet_closed_var"));
        }
        if let Some(points) = &o.points {
            law_pts = Some(nb::norm_points_closed(points, r0, &o.law)?);
        }
    }
    if closed && ((r1 - r0).abs() > 1e-12 || want_w) {
        return Err(kf("nurbs.err.fillet_closed_var"));
    }
    const TAPER: f64 = 0.08;
    const JOINT_OVERLAP: f64 = 0.0;
    let lp = law_pts.as_ref();
    let s0 = if lp.is_some_and(|l| l.zero_start) { TAPER * l_total } else { 0.0 };
    let s1 = if lp.is_some_and(|l| l.zero_end) { l_total * (1.0 - TAPER) } else { l_total };
    let lr = s1 - s0;
    let uniform = s0 == 0.0 && s1 == l_total && !lp.is_some_and(|l| l.t.iter().any(|t2| *t2 > 0.0 && *t2 < 1.0));
    let r_max = match lp {
        Some(l) => max_of(l.r.iter().copied()),
        None => {
            if r0 > r1 {
                r0
            } else {
                r1
            }
        }
    };
    // slant: end faces not square to the edge
    let slant: [bool; 2] = if closed || chain.is_some() {
        [false, false]
    } else {
        let pts = &parts[0].pts;
        let mut out = [false, false];
        for (i, (kk, ss)) in [(0usize, 0.0f64), (pts.len() - 1, l_total)].into_iter().enumerate() {
            let e = cx0.at(ss, None);
            out[i] = pts[kk].ends.as_ref().is_some_and(|ends| {
                ends.iter().any(|fi| {
                    faces[*fi].surface().is_some_and(|sf| {
                        let (mu, mv) = domain_mid(sf);
                        dot(s::normal(sf, mu, mv), e.t).abs() < 0.999
                    })
                })
            });
        }
        out
    };
    // MW.1330: is a point inside the solid (a ray through the sewn mesh, an odd number of hits)
    let inside = |p: P3| -> bool {
        let d = norm([0.5773, 0.6114, 0.5415]);
        let mut hits = 0;
        for tt in 0..sw.triangles {
            let a = pos(sw.tris[tt * 3]);
            let e1 = sub(pos(sw.tris[tt * 3 + 1]), a);
            let e2 = sub(pos(sw.tris[tt * 3 + 2]), a);
            let h = cross(d, e2);
            let det = dot(e1, h);
            if det.abs() < 1e-14 {
                continue;
            }
            let q = sub(p, a);
            let u = dot(q, h) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let w = cross(q, e1);
            let vv = dot(d, w) / det;
            if vv >= 0.0 && u + vv <= 1.0 && dot(e2, w) / det > 0.0 {
                hits += 1;
            }
        }
        hits % 2 == 1
    };
    let cx = Cx {
        parts: &parts,
        offs: &offs,
        size,
        sigma,
        closed,
        l: l_total,
        width: o.width,
        two,
        distance2,
        curved_faces,
        law: lp,
        r0,
        r1,
        slant,
        last_w: std::cell::Cell::new(None),
    };
    let (a0, bs0) = (&parts[0].a, &parts[0].bs);

    let mut pieces: Option<usize> = None;
    let mut sharp: Option<bool> = None;
    let mut weight_held: Option<f64> = None;
    let nm_ab = format!("{name_a}, {name_b}");
    let mut section = |b: &BallS| -> R<Curve> {
        if kind == "chamfer" {
            return Ok(c::line(b.p_a, b.p_b));
        }
        let st = b.station();
        if kind == "tangent" {
            let Some(sec) = nb::tangent_section(&st, o.weight, sharp) else {
                return fail("nurbs.err.fillet_tangent", vec![("name", txt(&nm_ab))]);
            };
            sharp = Some(sec.sharp);
            if o.weight > sec.max_weight + 1e-9 {
                weight_held = Some(js::min(weight_held.unwrap_or(f64::INFINITY), sec.max_weight));
            }
            return Ok(sec.curve);
        }
        if kind != "circular" {
            let sec = if kind == "conic" { nb::conic_section(&st, o.rho) } else { nb::curvature_section(&st, a0, s_a, bs0, s_b) };
            return match sec {
                Some(x) => Ok(x),
                None => fail(if kind == "conic" { "nurbs.err.fillet_conic" } else { "nurbs.err.fillet_curv" }, vec![("name", txt(&nm_ab))]),
            };
        }
        let x = sub(b.p_a, b.c);
        let y0 = sub(b.p_b, b.c);
        let nx = norm(x);
        let yv = sub(y0, mul(nx, dot(y0, nx)));
        let ang = angle(x, y0);
        if !(ang > 1e-6) || len(yv) < 1e-12 * size {
            return fail("nurbs.err.fillet_radius", vec![("name", txt(&nm_ab)), ("radius", num(r4(b.r)))]);
        }
        if pieces.is_none() {
            pieces = Some(if ang < 0.6 * std::f64::consts::PI {
                1
            } else if ang < 1.2 * std::f64::consts::PI {
                2
            } else {
                3
            });
        }
        Ok(nb::arc_in(b.c, x, yv, b.r, ang, pieces.unwrap_or(1)))
    };

    // stations: doubled until the lofted surface is within tol / 4 of the exact rolling-ball arcs half-way between them
    let r_min = match lp {
        Some(l) => min_of(l.r.iter().copied().filter(|x| *x > 0.0)),
        None => {
            if want_w {
                width
            } else {
                js::min(r0, r1)
            }
        }
    };
    let n0 = js::max(4.0, js::min(64.0, ((if uniform { l_total } else { lr }) / js::max(tol * 40.0, r_min)).ceil())) as usize;
    let mut m0 = n0;
    let grid_of = |m: usize| -> Vec<f64> {
        let mut g: Vec<f64> =
            (0..=m).map(|i| if uniform { l_total * i as f64 / m as f64 } else { s0 + lr * i as f64 / m as f64 }).collect();
        let Some(lp) = lp else { return g };
        let sp = js::max(1e-300, lr / m as f64);
        for t2 in &lp.t {
            let sx = t2 * l_total;
            if sx <= s0 + 1e-9 * l_total || sx >= s1 - 1e-9 * l_total {
                continue;
            }
            let n = g.len();
            g = g.iter().enumerate().filter(|(i, x)| *i == 0 || *i == n - 1 || (**x - sx).abs() > 0.25 * sp).map(|(_, x)| *x).collect();
            g.push(sx);
            js::sort_by(&mut g, |a, b| a - b);
        }
        g
    };
    let mut cache: HashMap<String, BallS> = HashMap::new();
    let mut balls: Vec<BallS>;
    let mut ss: Vec<f64>;
    let mut n: usize;
    let mut fs_: Surface;
    let mut dev: f64;
    let mut t_params: Vec<f64>;
    let (mut ext0, mut ext1, mut into0, mut into1): (f64, f64, f64, f64);
    loop {
        balls = Vec::new();
        ss = grid_of(m0);
        n = ss.len() - 1;
        for i in 0..=n {
            let sx = if closed && i == n { 0.0 } else { ss[i] };
            let b = if closed && i == n {
                balls[0].clone()
            } else {
                let key = js::to_fixed(sx, 12);
                if !cache.contains_key(&key) {
                    let b = cx.ball_at(sx, if i > 0 { Some(&balls[i - 1]) } else { None })?;
                    cache.insert(key.clone(), b);
                }
                cache[&key].clone()
            };
            balls.push(b);
        }
        let mut secs: Vec<Curve> = Vec::new();
        for b in &balls {
            secs.push(section(b)?);
        }
        let ext = if closed || !convex { 0.0 } else { 2.0 * max_of(balls.iter().map(|b| b.r + dist(b.e, b.c))) + 10.0 * tol };
        into0 = 0.0;
        into1 = 0.0;
        if !closed && !convex && chain.is_none() {
            for (end, i, sg) in [(0, 0usize, -1.0f64), (1, n, 1.0)] {
                let b = &balls[i];
                let x = 1.5 * b.r;
                let sec = &secs[i];
                let (d0, d1) = c::domain(sec);
                let all = [0.1, 0.3, 0.5, 0.7, 0.9]
                    .iter()
                    .all(|u| [0.5, 1.0].iter().all(|f| inside(add(c::point(sec, d0 + (d1 - d0) * u), mul(b.t, sg * x * f)))));
                if all {
                    if end == 1 {
                        into1 = x;
                    } else {
                        into0 = x;
                    }
                }
            }
        }
        let jt0 = o.joint.is_some_and(|j| j[0]);
        let jt1 = o.joint.is_some_and(|j| j[1]);
        ext0 = if jt0 {
            js::min(ext, JOINT_OVERLAP * js::max(tol, 1e-3 * size))
        } else if into0 != 0.0 {
            into0
        } else {
            ext
        };
        ext1 = if jt1 {
            js::min(ext, JOINT_OVERLAP * js::max(tol, 1e-3 * size))
        } else if into1 != 0.0 {
            into1
        } else {
            ext
        };
        let mut tt: Vec<f64> = balls.iter().enumerate().map(|(i, b)| if closed && i == n { 1.0 } else { (b.s - s0) / lr }).collect();
        let mut d0: Option<Vec<[f64; 4]>> = None;
        let mut d1: Option<Vec<[f64; 4]>> = None;
        if !closed && (ext0 > 0.0 || ext1 > 0.0) {
            let mv = |cv: &Curve, d: P3| Curve { cvs: cv.cvs.iter().map(|p| add(*p, d)).collect(), ..cv.clone() };
            let mut ns: Vec<Curve> = Vec::new();
            if ext0 > 0.0 {
                ns.push(mv(&secs[0], mul(balls[0].t, -ext0)));
            }
            ns.extend(secs.iter().cloned());
            if ext1 > 0.0 {
                ns.push(mv(&secs[secs.len() - 1], mul(balls[n].t, ext1)));
            }
            secs = ns;
            let mut nt: Vec<f64> = Vec::new();
            if ext0 > 0.0 {
                nt.push(-ext0 / lr);
            }
            nt.extend(tt.iter().copied());
            if ext1 > 0.0 {
                nt.push(1.0 + ext1 / lr);
            }
            tt = nt.iter().map(|x| (x * lr + ext0) / (lr + ext0 + ext1)).collect();
        } else if closed {
            let cs = k::compatible(&secs).map_err(kf)?;
            let h: Vec<Vec<[f64; 4]>> = cs.iter().map(c::hcvs).collect();
            let dt = (tt[1] - tt[0]) + (tt[n] - tt[n - 1]);
            let dd: Vec<[f64; 4]> = (0..h[0].len())
                .map(|j| {
                    let dv = [0, 1, 2].map(|q| (h[1][j][q] - h[n - 1][j][q]) * (1.0 / dt));
                    [dv[0], dv[1], dv[2], 0.0]
                })
                .collect();
            d0 = Some(dd.clone());
            d1 = Some(dd);
            secs = cs;
        }
        t_params = tt;
        let deg = js::min(3.0, (secs.len() - 1) as f64) as usize;
        fs_ = k::loft(&secs, deg, Some(&t_params), "chord", d0.as_deref(), d1.as_deref()).map_err(kf)?.surface;
        // measured: half-way between stations, the exact arc against the lofted surface
        dev = 0.0;
        let (ua, ub) = s::domain_u(&fs_);
        for i in 0..n {
            let sx = if uniform { l_total * (i as f64 + 0.5) / n as f64 } else { (ss[i] + ss[i + 1]) / 2.0 };
            let b = cx.ball_at(sx, Some(&balls[i]))?;
            let arc = section(&b)?;
            let v0 = if closed { sx / l_total } else { (sx - s0 + ext0) / (lr + ext0 + ext1) };
            for j in 0..=8 {
                let q = c::point(&arc, j as f64 / 8.0);
                let r = s::closest_point(&fs_, q, Some((ua + (ub - ua) * j as f64 / 8.0, v0)));
                dev = js::max(dev, r.3);
            }
        }
        if dev <= tol / 4.0 || 2 * n + 1 > nb::MAX_STATIONS {
            break;
        }
        m0 *= 2;
    }
    // tangency to both faces along the touch lines (measured, degrees)
    let (mut tangent, mut curv) = (0.0f64, 0.0f64);
    let (fu0, fu1) = s::domain_u(&fs_);
    for i in 0..=2 * n {
        let sx = if uniform {
            l_total * i as f64 / (2 * n) as f64
        } else if i % 2 == 0 {
            ss[i / 2]
        } else {
            (ss[(i - 1) / 2] + ss[(i + 1) / 2]) / 2.0
        };
        let vv = if closed { sx / l_total } else { (sx - s0 + ext0) / (lr + ext0 + ext1) };
        let b = if i % 2 == 0 { balls[i / 2].clone() } else { cx.ball_at(sx, Some(&balls[(i - 1) / 2]))? };
        let nf0 = s::normal(&fs_, fu0, vv);
        let nf1 = s::normal(&fs_, fu1, vv);
        tangent = js::max(
            tangent,
            js::max(
                js::min(angle(nf0, b.n_a), angle(nf0, mul(b.n_a, -1.0))) * DEG,
                js::min(angle(nf1, b.n_b), angle(nf1, mul(b.n_b, -1.0))) * DEG,
            ),
        );
        let pb = &parts[b.part.unwrap_or(0)];
        for (fu, nf, nbv, sf, sg, uv) in [(fu0, nf0, b.n_a, &pb.a, pb.s_a, b.uv_a), (fu1, nf1, b.n_b, &pb.bs, pb.s_b, b.uv_b)] {
            let dir = cross(b.t, nbv);
            if len(dir) < 1e-12 {
                continue;
            }
            let sgn = js::sign(dot(nf, nbv));
            let kf_ = s::normal_curvature(&fs_, fu, vv, dir) * (if sgn == 0.0 { 1.0 } else { sgn });
            let kn = s::normal_curvature(sf, uv[0], uv[1], dir) * sg;
            curv = js::max(curv, (kf_ - kn).abs());
        }
    }
    // MW.413: what the built surface says about the law
    let circ_r = |vv: f64| -> f64 {
        let (a0_, a1_) = s::domain_u(&fs_);
        let q: Vec<P3> = [0.0, 0.5, 1.0].iter().map(|f| s::point(&fs_, a0_ + (a1_ - a0_) * f, vv)).collect();
        let (a, b, cc) = (dist(q[1], q[2]), dist(q[0], q[2]), dist(q[0], q[1]));
        let ar = len(cross(sub(q[1], q[0]), sub(q[2], q[0]))) / 2.0;
        if ar > 1e-12 { a * b * cc / (4.0 * ar) } else { f64::INFINITY }
    };
    let v_of = |sx: f64| (sx - s0 + ext0) / (lr + ext0 + ext1);
    let mut law_info: Option<LawInfo> = None;
    if lp.is_some() || want_w {
        let mut li = LawInfo {
            law: lp.map_or("width".to_string(), |l| l.law.clone()),
            taper: None,
            typed: None,
            points: None,
            width: None,
            min_chord: None,
            max_chord: None,
        };
        if let Some(l) = lp {
            li.taper = Some(if l.zero_start || l.zero_end { TAPER * l_total } else { 0.0 });
            li.typed = typed.clone();
            li.points = Some(
                l.t.iter()
                    .enumerate()
                    .map(|(i, t2)| {
                        let sx = js::min(s1, js::max(s0, t2 * l_total));
                        (*t2, l.r[i], circ_r(v_of(sx)))
                    })
                    .collect(),
            );
        } else {
            let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
            let (a0_, a1_) = s::domain_u(&fs_);
            for i in 0..=2 * n {
                let sx = if i % 2 == 0 { ss[i / 2] } else { (ss[(i - 1) / 2] + ss[(i + 1) / 2]) / 2.0 };
                let vv = v_of(sx);
                let ch = dist(s::point(&fs_, a0_, vv), s::point(&fs_, a1_, vv));
                lo = js::min(lo, ch);
                hi = js::max(hi, ch);
            }
            li.width = Some(width);
            li.min_chord = Some(lo);
            li.max_chord = Some(hi);
        }
        law_info = Some(li);
    }
    let mut chain_info: Option<ChainInfo> = None;
    if chain.is_some() {
        let wrap = |x: f64| {
            if closed { ((x % l_total) + l_total) % l_total } else { js::min(l_total - 1e-9 * l_total, js::max(1e-9 * l_total, x)) }
        };
        let v_s = |sx: f64| if closed { sx / l_total } else { (sx - s0 + ext0) / (lr + ext0 + ext1) };
        let ds = 0.004 * l_total;
        let mut joints = Vec::new();
        for j in &joint_info {
            let sj = if j.at == 0 && closed { 0.0 } else { offs[j.at] };
            let (sm_, sp) = (wrap(sj - ds), wrap(sj + ds));
            let rm = circ_r(v_s(sm_));
            let rp = circ_r(v_s(sp));
            let (lm, lp2) = (cx.r_at(sm_), cx.r_at(sp));
            joints.push(JointReport {
                at: j.at,
                t: j.t,
                faces: j.faces.clone(),
                angle: j.angle,
                radius: cx.r_at(if sj == 0.0 && closed { 0.0 } else { sj }),
                measured_before: rm,
                measured_after: rp,
                jump: ((rp - rm) - (lp2 - lm)).abs(),
            });
        }
        chain_info = Some(ChainInfo { length: l_total, closed, parts: nparts, joints });
    }
    // the tool: fillet surface + walls along the touch lines (away from the ball) + an outer face + end caps
    let m = if two {
        2.5 * max_of(balls.iter().map(|b| dist(b.e, b.p_a) + dist(b.e, b.p_b)))
    } else {
        max_of(balls.iter().map(|b| {
            let e = norm(sub(b.e, b.c));
            let cb = js::max(0.05, js::min(dot(norm(sub(b.p_a, b.c)), e), dot(norm(sub(b.p_b, b.c)), e)));
            js::max(b.r * 0.5, 1.25 * dist(b.e, b.c) / cb - b.r)
        }))
    };
    let depth_of = |b: &BallS, ka: bool| -> f64 {
        let ab = sub(b.p_b, b.p_a);
        let f = js::min(1.0, js::max(0.0, dot(sub(b.e, b.p_a), ab) / dot(ab, ab)));
        let out = sub(b.e, add(b.p_a, mul(ab, f)));
        let reach = len(out);
        let w = if ka { b.w_a } else { b.w_b }.unwrap_or([0.0; 3]);
        let cc = js::max(0.2, dot(w, norm(out)));
        1.4 * reach / cc + 0.1 * js::min(b.d1, b.d2)
    };
    let deep: Option<(f64, f64)> = if curved_faces {
        Some((max_of(balls.iter().map(|b| depth_of(b, true))), max_of(balls.iter().map(|b| depth_of(b, false)))))
    } else {
        None
    };
    let lean_dir = [0.267, 0.535, 0.802];
    let vs = |ka: bool| -> Vec<P3> {
        let mut all: Vec<&BallS> = Vec::new();
        if closed || !(ext0 > 0.0 || ext1 > 0.0) {
            all.extend(balls.iter());
        } else {
            if ext0 > 0.0 {
                all.push(&balls[0]);
            }
            all.extend(balls.iter());
            if ext1 > 0.0 {
                all.push(&balls[n]);
            }
        }
        let cnt = all.len();
        all.iter()
            .enumerate()
            .map(|(i, b)| {
                let p = if ka { b.p_a } else { b.p_b };
                let mut dir = if b.w_a.is_some() {
                    if ka { b.w_a.unwrap_or([0.0; 3]) } else { b.w_b.unwrap_or([0.0; 3]) }
                } else {
                    norm(sub(p, b.c))
                };
                if kind == "chamfer" || into0 != 0.0 || into1 != 0.0 {
                    let lean = 0.02 + 0.09 * dot(balls[0].t, lean_dir).abs();
                    dir = norm(add(dir, mul(norm(sub(p, b.e)), lean)));
                }
                let dd = match deep {
                    Some((da, db)) => {
                        if ka {
                            da
                        } else {
                            db
                        }
                    }
                    None => m,
                };
                let mut q = add(p, mul(dir, dd));
                if !closed && ((i == 0 && ext0 > 0.0) || (i == cnt - 1 && ext1 > 0.0)) {
                    q = add(q, mul(b.t, if i == 0 { -ext0 } else { ext1 }));
                }
                q
            })
            .collect()
    };
    let curve_through = |q: &[P3]| -> R<Curve> {
        let (mut d0, mut d1) = (None, None);
        if closed {
            let dt = (t_params[1] - t_params[0]) + (t_params[n] - t_params[n - 1]);
            let d = mul(sub(q[1], q[n - 1]), 1.0 / dt);
            d0 = Some(d);
            d1 = Some(d);
        }
        fit::interpolate(q, js::min(3.0, (q.len() - 1) as f64) as usize, "chord", Some(&t_params), d0, d1).map_err(kf)
    };
    let far_a = curve_through(&vs(true))?;
    let far_b = curve_through(&vs(false))?;
    let (fv0, fv1) = s::domain_v(&fs_);
    let b_a = s::iso_curve(&fs_, 'u', fu0);
    let b_b = s::iso_curve(&fs_, 'u', fu1);
    let nface = |sf: Surface| NewFace { surface: sf, trim: None, name: None, aka: Vec::new() };
    let mut tool: Vec<NewFace> = vec![
        NewFace { surface: fs_.clone(), trim: None, name: Some(o.name.clone()), aka: Vec::new() },
        nface(k::ruled(&b_a, &far_a).map_err(kf)?),
        nface(k::ruled(&b_b, &far_b).map_err(kf)?),
        nface(k::ruled(&far_a, &far_b).map_err(kf)?),
    ];
    if !closed {
        for vv in [fv0, fv1] {
            let arc = s::iso_curve(&fs_, 'v', vv);
            let (d0, d1) = c::domain(&arc);
            let (a0_, a1_) = (c::point(&arc, d0), c::point(&arc, d1));
            let (fa, fb) = (c::point(&far_a, vv), c::point(&far_b, vv));
            let cs = k::coons(&arc, &c::line(fa, fb), &c::line(a0_, fa), &c::line(a1_, fb), 1e-6).map_err(kf)?;
            tool.push(nface(cs.surface));
        }
    }
    let made = match so::add_faces(doc, &tool, "", tol, &so::AddFacesOpts::default()) {
        Ok(x) => x,
        Err(e) => {
            if e.code == "nurbs.err.solid_open" {
                return fail("nurbs.err.fillet_radius", vec![("name", txt(&nm_ab)), ("radius", num(r4(js::max(r0, r1))))]);
            }
            return Err(e);
        }
    };
    let (made_doc, made_id, _) = made;
    let tool_face_id = so::solid(&made_doc, &made_id).and_then(|b| b.faces.first().cloned()).unwrap_or_default();
    let fsurf =
        made_doc.items.iter().find(|i| i.id == tool_face_id).and_then(|i| i.surface().cloned()).ok_or_else(|| kf("nurbs.err.no_item"))?;
    let mut tangent_to: Vec<Tangent> = Vec::new();
    let mut seen: Vec<Surface> = Vec::new();
    for pt in &parts {
        for (w, end) in [(&pt.a, 0u8), (&pt.bs, 1u8)] {
            if kind != "chamfer" && !seen.contains(w) {
                seen.push(w.clone());
                tangent_to.push(Tangent { s: fsurf.clone(), with: w.clone(), dir: 'u', end });
            }
        }
    }
    // the tool may only change the corner along the edge
    let mut bound = 0.0f64;
    let tri = |p: P3, q: P3, e: P3| len(cross(sub(p, e), sub(q, e))) / 2.0;
    let tri_a = |b: &BallS| -> f64 {
        tri(b.p_a, b.p_b, b.e)
            + if curved_faces { b.m_a.map_or(0.0, |ma| tri(b.p_a, ma, b.e)) } else { 0.0 }
            + if curved_faces { b.m_b.map_or(0.0, |mb| tri(b.p_b, mb, b.e)) } else { 0.0 }
    };
    for i in 0..n {
        bound += (tri_a(&balls[i]) + tri_a(&balls[i + 1])) / 2.0 * dist(balls[i].e, balls[i + 1].e);
    }
    let last_pts = &parts[parts.len() - 1].pts;
    let (pts_first, pts_last) = (parts[0].pts[0].p, last_pts[last_pts.len() - 1].p);
    Ok(Prep {
        doc: made_doc,
        slanted: slant.iter().any(|x| *x),
        tool_id: made_id,
        convex,
        tangent_to,
        sw,
        sol,
        fsurf,
        tol,
        bound,
        l: l_total,
        n,
        dev,
        tangent,
        curv,
        kind: kind.to_string(),
        rho: if kind == "conic" { Some(o.rho) } else { None },
        weight: if kind == "tangent" { Some(o.weight) } else { None },
        weight_held,
        distance2: if two { Some(distance2) } else { None },
        closed,
        r0,
        r1,
        r_max,
        law_info,
        lawed: lp.is_some() || want_w,
        name_a: name_a.clone(),
        name_b: name_b.clone(),
        a: parts[0].a.clone(),
        bs: parts[0].bs.clone(),
        chain_info,
        t0: balls[0].t,
        t1: balls[n].t,
        ends: [
            EndInfo { r: balls[0].r, p_a: balls[0].p_a, p_b: balls[0].p_b },
            EndInfo { r: balls[n].r, p_a: balls[n].p_a, p_b: balls[n].p_b },
        ],
        face_ids: (face_a.to_string(), face_b.to_string()),
        e0: if uniform { balls[0].e } else { pts_first },
        e1: if uniform { balls[n].e } else { pts_last },
        edge: (face_a.to_string(), face_b.to_string()),
    })
}

// ------------------------------------------------------------------------------------------------ finish, fillet

/// The faces a round adds take the body's colour, and its layer unless that layer is off (from its first face that has either).
pub(crate) fn paint_doc(before: &Doc, solid_id: &str, doc: &mut Doc, id: &str) -> R<()> {
    let faces = so::faces_of(before, solid_id)?;
    let first = faces.iter().find(|f| f.color.is_some() || f.layer.is_some()).copied();
    let (layer, color) = so::look_from(before, first);
    if color.is_none() && layer.is_none() {
        return Ok(());
    }
    let set: Vec<String> = so::solid(doc, id).map(|b| b.faces.clone()).unwrap_or_default();
    for it in doc.items.iter_mut() {
        if set.contains(&it.id) && it.layer.is_none() && it.color.is_none() {
            if layer.is_some() {
                it.layer = layer;
            }
            if color.is_some() {
                it.color = color.clone();
            }
        }
    }
    Ok(())
}

/// `painted(before, solidId, r)`: the faces a round adds take the body's colour, and its layer unless that layer is off.
pub fn painted(before: &Doc, solid_id: &str, mut r: FilletOut) -> R<FilletOut> {
    let id = r.id.clone();
    paint_doc(before, solid_id, &mut r.doc, &id)?;
    Ok(r)
}

/// `finish(pr, res, before, solidId)`: the Boolean's result checked against the bound and reported. `before` = the volume the solid had.
pub fn finish(pr: &Prep, res: BoolRes, before: f64) -> R<FilletOut> {
    let vol = res.report.volume();
    let changed = (vol - before).abs();
    let slack = 4.0 * pr.tol * pr.l * (if pr.r_max != 0.0 { pr.r_max } else { js::max(pr.r0, pr.r1) }) + 1e-6 * pr.sw.volume;
    if changed > pr.bound + slack {
        return fail(
            "nurbs.err.fillet_hits",
            vec![("name", txt(&nm_of(&pr.sol.name, &pr.sol.id))), ("mm3", num(js::round(changed - pr.bound)))],
        );
    }
    let fillet_faces: Vec<String> = so::solid(&res.doc, &res.id)
        .map(|b| b.faces.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|f| res.doc.items.iter().find(|i| i.id == *f).and_then(|i| i.surface()).is_some_and(|sf| *sf == pr.fsurf))
        .collect();
    let fillet = FilletReport {
        radius: pr.r0,
        radius2: pr.r1,
        convex: pr.convex,
        length: pr.l,
        closed_edge: pr.closed,
        stations: pr.n + 1,
        deviation: pr.dev,
        changed,
        bound: pr.bound,
        tangent: pr.tangent,
        section: pr.kind.clone(),
        rho: pr.rho,
        weight: pr.weight,
        weight_held: pr.weight_held,
        distance2: pr.distance2,
        curvature: pr.curv,
        law: pr.law_info.clone(),
        chain: pr.chain_info.clone(),
        faces: [pr.name_a.clone(), pr.name_b.clone()],
        face: fillet_faces,
    };
    Ok(FilletOut { doc: res.doc, id: res.id, boolean: res.report, fillet })
}

/// `fillet(M, doc, solidId, faceA, faceB, opts)`: a rolling-ball round between two faces of a solid.
pub fn fillet(engine: Option<&dyn MeshEngine>, doc: &Doc, solid_id: &str, face_a: &str, face_b: &str, o: &FilletOpts) -> R<FilletOut> {
    let pr = prepare(doc, solid_id, face_a, face_b, o)?;
    let bo = BooleanOpts {
        tol: o.tol,
        name: if o.name.is_empty() { pr.sol.name.clone() } else { o.name.clone() },
        tangent: pr.tangent_to.clone(),
        ..BooleanOpts::default()
    };
    let res = sm::boolean(engine, &pr.doc, solid_id, &pr.tool_id, if pr.convex { "subtract" } else { "union" }, &bo)?;
    let out = finish(&pr, res, pr.sw.volume)?;
    painted(doc, solid_id, out)
}

// ------------------------------------------------------------------------------------------------ edge marks, chains

/// Points of a polyline at fractions `ts` of its length (the lookup `edgeMarks` and `chainMarks` share).
fn marks_at(pts: &[P3], ts: &[f64]) -> Option<Vec<P3>> {
    let mut cum = vec![0.0];
    for i in 1..pts.len() {
        let x = cum[i - 1] + dist(pts[i], pts[i - 1]);
        cum.push(x);
    }
    let l = *cum.last()?;
    if !(l > 0.0) {
        return None;
    }
    Some(
        ts.iter()
            .map(|t2| {
                let sx = js::min(1.0, js::max(0.0, *t2)) * l;
                let mut i = 1;
                while i < cum.len() - 1 && cum[i] < sx {
                    i += 1;
                }
                let f = js::min(1.0, js::max(0.0, (sx - cum[i - 1]) / js::max(1e-300, cum[i] - cum[i - 1])));
                lerp(pts[i - 1], pts[i], f)
            })
            .collect(),
    )
}

/// `edgeMarks(doc, solidId, faceA, faceB, ts, { tol })` (MW.413): the places along the edge between two faces, for the panel to draw
/// (`None`: no single edge, or the solid is open).
pub fn edge_marks(doc: &Doc, solid_id: &str, face_a: &str, face_b: &str, ts: &[f64], tol: f64) -> Option<Vec<P3>> {
    let faces = so::faces_of(doc, solid_id).ok()?;
    let ia = faces.iter().position(|f| f.id == face_a)?;
    let ib = faces.iter().position(|f| f.id == face_b)?;
    if ia == ib {
        return None;
    }
    let sw = so::sew(&sew_faces_of(&faces), &SewOpts { tol, ..SewOpts::default() }).ok()?;
    if !sw.closed {
        return None;
    }
    let chains = nb::edge_chains(&sw.tris, &sw.tri_face, sw.triangles, ia, ib);
    if chains.len() != 1 {
        return None;
    }
    let ch = &chains[0];
    let mut pts: Vec<P3> = ch.segs.iter().map(|x| pos_of(&sw, x.a)).collect();
    if !ch.closed {
        pts.push(pos_of(&sw, ch.segs.last()?.b));
    } else {
        pts.push(pts[0]);
    }
    marks_at(&pts, ts)
}

/// One edge of a run, in order.
#[derive(Clone, Debug)]
pub struct RunEdge {
    pub a: String,
    pub b: String,
    pub from: u32,
    pub to: u32,
    pub length: f64,
    pub pts: Vec<P3>,
    pub ia: usize,
    pub ib: usize,
}

/// What `chainPlan` returns.
#[derive(Clone, Debug)]
pub struct ChainPlan {
    pub order: Vec<RunEdge>,
    pub closed: bool,
    pub length: f64,
    pub cum: Vec<f64>,
    pub size: f64,
    pub single: bool,
}

struct EdgeInfo {
    a: String,
    b: String,
    name_a: String,
    name_b: String,
    closed: bool,
    pts: Vec<P3>,
    ia: usize,
    ib: usize,
    v0: u32,
    v1: u32,
    len: f64,
    mid: P3,
}

/// `chainPlan(doc, solidId, edges, tol)` (MW.1137): put the picked edges in order along one run. Each edge is a pair of faces; the run
/// is found from the sewn solid's own edge ends (vertex ids), so the order of picking does not matter.
pub fn chain_plan(doc: &Doc, solid_id: &str, edges: &[(String, String)], tol: f64) -> R<ChainPlan> {
    let faces = so::faces_of(doc, solid_id)?;
    let sol = so::solid(doc, solid_id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", txt(solid_id))]))?.clone();
    let sw = sewn_closed(doc, &faces, &sol, tol)?;
    let pos = |vi: u32| pos_of(&sw, vi);
    let size = bbox_size(&sw.positions);
    let eps = 1e-7 * size;
    let less = |p: P3, q: P3| -> bool {
        for kk in 0..3 {
            if p[kk] < q[kk] - eps {
                return true;
            }
            if p[kk] > q[kk] + eps {
                return false;
            }
        }
        false
    };
    let sol_nm = nm_of(&sol.name, &sol.id);
    let mut info: Vec<EdgeInfo> = Vec::new();
    for (ea, eb) in edges {
        let ia = faces.iter().position(|f| f.id == *ea);
        let ib = faces.iter().position(|f| f.id == *eb);
        let Some(ia) = ia else { return fail("nurbs.err.fillet_face", vec![("id", txt(ea)), ("solid", txt(&sol_nm))]) };
        let ib = match ib {
            Some(ib) if ib != ia => ib,
            _ => return fail("nurbs.err.fillet_face", vec![("id", txt(eb)), ("solid", txt(&sol_nm))]),
        };
        let name_a = nm_of(&faces[ia].name, &faces[ia].id);
        let name_b = nm_of(&faces[ib].name, &faces[ib].id);
        let ch = nb::edge_chains(&sw.tris, &sw.tri_face, sw.triangles, ia, ib);
        if ch.is_empty() {
            return fail("nurbs.err.fillet_edge", vec![("a", txt(&name_a)), ("b", txt(&name_b))]);
        }
        if ch.len() > 1 {
            return fail("nurbs.err.fillet_edges", vec![("a", txt(&name_a)), ("b", txt(&name_b)), ("n", num(ch.len() as f64))]);
        }
        let segs = &ch[0].segs;
        let mut pts: Vec<P3> = segs.iter().map(|x| pos(x.a)).collect();
        pts.push(pos(segs[segs.len() - 1].b));
        let mut length = 0.0;
        let mut cum = vec![0.0];
        for i in 1..pts.len() {
            length += dist(pts[i], pts[i - 1]);
            cum.push(length);
        }
        let mut j = 1;
        while j < cum.len() - 1 && cum[j] < length / 2.0 {
            j += 1;
        }
        let f = (length / 2.0 - cum[j - 1]) / js::max(1e-300, cum[j] - cum[j - 1]);
        info.push(EdgeInfo {
            a: ea.clone(),
            b: eb.clone(),
            name_a,
            name_b,
            closed: ch[0].closed,
            ia,
            ib,
            v0: segs[0].a,
            v1: segs[segs.len() - 1].b,
            len: length,
            mid: lerp(pts[j - 1], pts[j], js::min(1.0, js::max(0.0, f))),
            pts,
        });
    }
    let nm = |x: &EdgeInfo| vec![("a", txt(&x.name_a)), ("b", txt(&x.name_b))];
    if info.len() == 1 && info[0].closed {
        let x = &info[0];
        return Ok(ChainPlan {
            order: vec![RunEdge { a: x.a.clone(), b: x.b.clone(), from: 0, to: 1, length: x.len, pts: x.pts.clone(), ia: x.ia, ib: x.ib }],
            closed: true,
            length: x.len,
            cum: vec![0.0],
            size,
            single: true,
        });
    }
    if let Some(x) = info.iter().find(|x| x.closed) {
        return fail("nurbs.err.fillet_chain_gap", nm(x));
    }
    // vertex id -> [(edge index, end)] in first-seen order
    let mut at: Vec<(u32, Vec<(usize, usize)>)> = Vec::new();
    for (i, x) in info.iter().enumerate() {
        for (end, vtx) in [(0usize, x.v0), (1usize, x.v1)] {
            match at.iter_mut().find(|e| e.0 == vtx) {
                Some(e) => e.1.push((i, end)),
                None => at.push((vtx, vec![(i, end)])),
            }
        }
    }
    for (_, l) in &at {
        if l.len() > 2 {
            return fail("nurbs.err.fillet_chain_branch", nm(&info[l[0].0]));
        }
    }
    let ends: Vec<&(u32, Vec<(usize, usize)>)> = at.iter().filter(|e| e.1.len() == 1).collect();
    let (start_v, start_edge, closed);
    if ends.len() == 2 {
        let (e0, e1) = (ends[0], ends[1]);
        let first = if less(pos(e1.0), pos(e0.0)) { e1 } else { e0 };
        start_v = first.0;
        start_edge = first.1[0].0;
        closed = false;
    } else if ends.is_empty() {
        closed = true;
        let mut best: Option<u32> = None;
        for (vtx, _) in &at {
            if best.is_none_or(|b| less(pos(*vtx), pos(b))) {
                best = Some(*vtx);
            }
        }
        let best = best.unwrap_or(0);
        let two = &at.iter().find(|e| e.0 == best).map(|e| e.1.clone()).unwrap_or_default();
        if two.len() != 2 {
            return fail("nurbs.err.fillet_chain_gap", nm(&info[two.first().map_or(0, |x| x.0)]));
        }
        start_v = best;
        start_edge = if less(info[two[1].0].mid, info[two[0].0].mid) { two[1].0 } else { two[0].0 };
    } else {
        return fail("nurbs.err.fillet_chain_gap", nm(&info[0]));
    }
    let mut order: Vec<RunEdge> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    let mut vtx = start_v;
    let mut cur: Option<usize> = Some(start_edge);
    while let Some(i) = cur {
        if used.contains(&i) {
            break;
        }
        used.push(i);
        let x = &info[i];
        let forward = x.v0 == vtx;
        if !forward && x.v1 != vtx {
            return fail("nurbs.err.fillet_chain_gap", nm(x));
        }
        order.push(if forward {
            RunEdge { a: x.a.clone(), b: x.b.clone(), from: x.v0, to: x.v1, length: x.len, pts: x.pts.clone(), ia: x.ia, ib: x.ib }
        } else {
            RunEdge {
                a: x.b.clone(),
                b: x.a.clone(),
                from: x.v1,
                to: x.v0,
                length: x.len,
                pts: x.pts.iter().rev().copied().collect(),
                ia: x.ib,
                ib: x.ia,
            }
        });
        vtx = order[order.len() - 1].to;
        let next = at.iter().find(|e| e.0 == vtx).and_then(|e| e.1.iter().find(|q| q.0 != i).map(|q| q.0));
        cur = next;
        if closed && vtx == start_v {
            break;
        }
    }
    if order.len() != info.len() {
        let miss = info.iter().enumerate().find(|(i, _)| !used.contains(i)).map_or(&info[0], |p| p.1);
        return fail("nurbs.err.fillet_chain_gap", nm(miss));
    }
    let total = order.iter().fold(0.0, |x, o| x + o.length);
    let mut cum_f = vec![0.0];
    let mut acc = 0.0;
    for o in &order {
        acc += o.length;
        cum_f.push(acc / total);
    }
    if let Some(l) = cum_f.last_mut() {
        *l = 1.0;
    }
    let cum = if closed { cum_f[..cum_f.len() - 1].to_vec() } else { cum_f };
    Ok(ChainPlan { order, closed, length: total, cum, size, single: false })
}

/// What `chainCheck` says about edges that form one run.
#[derive(Clone, Debug)]
pub struct ChainCheck {
    pub closed: bool,
    pub length: f64,
    pub edges: usize,
    pub tangent: bool,
    /// `(at, t, angle)` per joint (degrees).
    pub joints: Vec<(usize, f64, f64)>,
}

/// `chainCheck(doc, solidId, edges, { tol })` (MW.1137): do these edges form one run, and do its joints flow into each other? `None`
/// where the JS says `{ run: false }` (it never throws).
pub fn chain_check(doc: &Doc, solid_id: &str, edges: &[(String, String)], tol: f64) -> Option<ChainCheck> {
    let plan = chain_plan(doc, solid_id, edges, tol).ok()?;
    let faces = so::faces_of(doc, solid_id).ok()?;
    let m = plan.order.len();
    if plan.single {
        return Some(ChainCheck { closed: true, length: plan.length, edges: 1, tangent: true, joints: vec![(0, 0.0, 0.0)] });
    }
    let turn = |x: &RunEdge, y: &RunEdge, p: P3| -> f64 {
        let sh: Vec<usize> = [x.ia, x.ib].into_iter().filter(|f| *f == y.ia || *f == y.ib).collect();
        let fx = [x.ia, x.ib].into_iter().find(|f| !sh.contains(f)).and_then(|i| faces.get(i));
        let fy = [y.ia, y.ib].into_iter().find(|f| !sh.contains(f)).and_then(|i| faces.get(i));
        let (Some(fx), Some(fy)) = (fx, fy) else { return 0.0 };
        let (Some(sx), Some(sy)) = (fx.surface(), fy.surface()) else { return 0.0 };
        let rx = s::closest_point(sx, p, None);
        let nx = s::normal(sx, rx.0, rx.1);
        let ry = s::closest_point(sy, p, None);
        let ny = s::normal(sy, ry.0, ry.1);
        js::max(-1.0, js::min(1.0, dot(nx, ny).abs())).acos() * DEG
    };
    let mut joints = Vec::new();
    let upto = if plan.closed { m } else { m - 1 };
    for kk in 0..upto {
        let q = (kk + 1) % m;
        let (x, y) = (&plan.order[kk], &plan.order[q]);
        let p = *x.pts.last()?;
        joints.push((q, plan.cum[q], turn(x, y, p)));
    }
    let tangent = joints.iter().all(|j| j.2 <= nb::CHAIN_DEGREES);
    Some(ChainCheck { closed: plan.closed, length: plan.length, edges: m, tangent, joints })
}

/// `chainMarks(doc, solidId, edges, ts, { tol })` (MW.1137): points of the run at fractions `ts` of its length, or `None` when the
/// edges are not one run.
pub fn chain_marks(doc: &Doc, solid_id: &str, edges: &[(String, String)], ts: &[f64], tol: f64) -> Option<Vec<P3>> {
    let plan = chain_plan(doc, solid_id, edges, tol).ok()?;
    let mut pts: Vec<P3> = Vec::new();
    for o in &plan.order {
        for i in (if pts.is_empty() { 0 } else { 1 })..o.pts.len() {
            pts.push(o.pts[i]);
        }
    }
    if plan.closed && pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) > 1e-9 {
        pts.push(pts[0]);
    }
    marks_at(&pts, ts)
}
