//! nurbs/step.js lines 841-1392 (0.17.0): what `readStepRun` builds one face from: the file's curves and surfaces as NURBS, the
//! edges (`edgeData`, `bsRange`), the face's bounds as 3-D loops, analytic and swept faces as exact patches, and `buildFace`.
//! `nurbs_step_run` stands on it (the solids, the assembly, the sheets); `nurbs_step_check` has `verifySolid`.

use std::collections::HashMap;
use std::rc::Rc;

use crate::js;
use crate::nurbs_analytic::{self as an, ACurve, ASurf, SurfKind, UvMap};
use crate::nurbs_basis as ba;
use crate::nurbs_construct as co;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_step_p21::{self as p, Bound, Ent, P21, Pv, TrimOut, UvOf, at, clamp_h, clamped_already, implied_knots, reseam};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar, Trim};

pub type P3 = [f64; 3];
pub type R<T> = Result<T, Fail>;

pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub fn dist(a: P3, b: P3) -> f64 {
    len(sub(a, b))
}
pub fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
pub fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn fl(code: &'static str) -> Fail {
    Fail::new(code)
}
fn too_many(max: f64) -> Fail {
    Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(max))])
}
pub fn is_too_many(f: &Fail) -> bool {
    f.code == "nurbs.err.too_many"
}

/// A frame of an AXIS2_PLACEMENT_3D: right-handed, unit axes.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: P3,
    pub x: P3,
    pub y: P3,
    pub z: P3,
}

/// One EDGE_CURVE, read once for both of its faces (see the JS `edgeData`).
#[derive(Clone, Debug)]
pub struct EdgeData {
    pub a: i64,
    pub b: i64,
    pub p1: P3,
    pub p2: P3,
    pub c: ACurve,
    pub t: [f64; 2],
    pub fwd: bool,
    pub soft: bool,
    pub pts: Vec<P3>,
    pub sag: f64,
}

/// A face's bound as a loop of points.
#[derive(Clone, Debug)]
pub struct LoopPts {
    pub pts3: Vec<P3>,
    pub b: Rc<Ent>,
    pub sag: f64,
    pub seam_only: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Hint {
    pub p: P3,
    pub q: P3,
}

/// The face's bounds as 3-D point loops (`loopsPts`) with what `buildFace` hangs on them.
#[derive(Clone, Debug, Default)]
pub struct Loops {
    pub list: Vec<LoopPts>,
    pub missing: usize,
    pub sag: f64,
    pub seams: Vec<[P3; 3]>,
    /// `loops.hints` (set for the elementary surfaces).
    pub hints: Option<Vec<Hint>>,
    /// `loops.inward` is set (the elementary surfaces).
    pub inward_on: bool,
    pub se: Option<Rc<Ent>>,
    pub sense: i32,
    pub turned: bool,
}

/// A patch's own (u, v) of a point in closed form.
#[allow(clippy::large_enum_variant)]
pub enum UvFn {
    Plane { o: P3, x: P3, y: P3, z: P3, u0: f64, u1: f64, v0: f64, v1: f64 },
    Rec { rec: ASurf, map: UvMap },
}

impl UvFn {
    pub fn call(&self, q: P3) -> (f64, f64, f64) {
        match self {
            UvFn::Plane { o, x, y, z, u0, u1, v0, v1 } => {
                let d = sub(q, *o);
                ((dot(d, *x) - u0) / (u1 - u0), (dot(d, *y) - v0) / (v1 - v0), dot(d, *z).abs())
            }
            UvFn::Rec { rec, map } => {
                let ch = an::chart(rec, q);
                let uv = an::chart_to_uv(map, rec, ch[0], ch[1]);
                (uv[0], uv[1], an::sdist(rec, q).abs())
            }
        }
    }
    pub fn flat(&self) -> bool {
        matches!(self, UvFn::Plane { .. })
    }
}

/// What `buildFace` makes: the patch, its trim and the bounds.
pub struct Built {
    pub s: Surface,
    pub trim: Option<Trim>,
    pub loops: Loops,
}

/// A stretch of a B-spline curve one edge uses.
struct Range {
    cv: Curve,
    lo: f64,
    hi: f64,
    fwd: bool,
}

pub struct Rd {
    pub e: HashMap<i64, Rc<Ent>>,
    pub order: Vec<i64>,
    pub unit: f64,
    pub angle_unit: f64,
    edge_cache: HashMap<i64, Option<Rc<EdgeData>>>,
}

pub const ELEM: [&str; 4] = ["CYLINDRICAL_SURFACE", "CONICAL_SURFACE", "SPHERICAL_SURFACE", "TOROIDAL_SURFACE"];
pub const SWEPT: [&str; 2] = ["SURFACE_OF_LINEAR_EXTRUSION", "SURFACE_OF_REVOLUTION"];

fn two() -> f64 {
    2.0 * std::f64::consts::PI
}

fn expand(mults: &Pv, knots: &Pv) -> R<Vec<f64>> {
    let m = mults.list().ok_or_else(|| fl("nurbs.err.step_syntax"))?;
    let k = knots.list().unwrap_or(&[]);
    let mut u: Vec<f64> = Vec::new();
    for (i, x) in m.iter().enumerate() {
        if let Pv::Num(n) = x {
            if *n > 0.0 {
                let cnt = n.ceil();
                if cnt + u.len() as f64 > 20_000_000.0 {
                    return Err(too_many(20_000_000.0));
                }
                for _ in 0..(cnt as usize) {
                    u.push(at(k, i).num());
                }
            }
        }
    }
    Ok(u)
}

fn int_of(x: &Pv) -> Option<i64> {
    match x {
        Pv::Num(n) if js::is_integer(*n) && n.abs() < 9e15 => Some(*n as i64),
        _ => None,
    }
}

fn homog(p3: P3, w: f64) -> [f64; 4] {
    [p3[0] * w, p3[1] * w, p3[2] * w, w]
}

impl Rd {
    pub fn new(pf: P21) -> Rd {
        let e = pf.ents.into_iter().map(|(k, v)| (k, Rc::new(v))).collect();
        Rd { e, order: pf.order, unit: 1.0, angle_unit: 1.0, edge_cache: HashMap::new() }
    }
    pub fn get(&self, r: &Pv) -> Option<Rc<Ent>> {
        r.as_ref().and_then(|id| self.e.get(&id).cloned())
    }
    pub fn get_id(&self, id: i64) -> Option<Rc<Ent>> {
        self.e.get(&id).cloned()
    }

    // length unit in mm: an SI length unit or a conversion-based one
    fn unit_mm(&self, e: Option<&Rc<Ent>>, depth: usize) -> Option<f64> {
        let e = e?;
        if depth > 4 {
            return None;
        }
        if let Some(si) = e.part("SI_UNIT") {
            let pre = at(si, 0).enum_name();
            let f = match pre {
                Some("MILLI") => 1e-3,
                Some("CENTI") => 1e-2,
                Some("DECI") => 0.1,
                Some("KILO") => 1e3,
                Some("MICRO") => 1e-6,
                _ => 1.0,
            };
            return Some(f * 1000.0);
        }
        if let Some(cb) = e.part("CONVERSION_BASED_UNIT") {
            let mw = self.get(at(cb, 1))?;
            let pr = self.measure_params(&mw)?;
            let v = at(pr, 0).num();
            let b = self.unit_mm(self.get(at(pr, 1)).as_ref(), depth + 1);
            return match b {
                Some(b) if v.is_finite() && b != 0.0 => Some(v * b),
                _ => None,
            };
        }
        None
    }
    /// `mw.params || part(mw, 'MEASURE_WITH_UNIT').params`.
    fn measure_params<'a>(&self, mw: &'a Rc<Ent>) -> Option<&'a [Pv]> {
        if mw.parts.is_none() { Some(mw.params.as_slice()) } else { mw.part("MEASURE_WITH_UNIT") }
    }

    /// Reads the units of the file (`unit`, `angleUnit`).
    pub fn find_units(&mut self) {
        let mut ctx: Vec<Rc<Ent>> = Vec::new();
        for id in &self.order {
            let Some(e) = self.e.get(id) else { continue };
            if let Some(g) = e.part("GLOBAL_UNIT_ASSIGNED_CONTEXT") {
                if let Pv::List(l) = at(g, 0) {
                    for r in l {
                        if let Some(u) = self.get(r) {
                            ctx.push(u);
                        }
                    }
                }
            }
            if !ctx.is_empty() {
                break;
            }
        }
        let first_of =
            |kind: &str| -> Option<Rc<Ent>> { self.order.iter().filter_map(|i| self.e.get(i)).find(|u| u.part(kind).is_some()).cloned() };
        let unit_of = |kind: &str| -> Option<Rc<Ent>> { ctx.iter().find(|u| u.part(kind).is_some()).cloned().or_else(|| first_of(kind)) };
        let mut unit = 1.0;
        if let Some(lu) = unit_of("LENGTH_UNIT") {
            if let Some(u) = self.unit_mm(Some(&lu), 0) {
                if u > 0.0 {
                    unit = u;
                }
            }
        }
        let mut angle = 1.0;
        if let Some(au) = unit_of("PLANE_ANGLE_UNIT") {
            if let Some(cb) = au.part("CONVERSION_BASED_UNIT") {
                if let Some(mw) = self.get(at(cb, 1)) {
                    if let Some(pr) = self.measure_params(&mw) {
                        let v = at(pr, 0).num();
                        if v > 0.0 {
                            angle = v;
                        }
                    }
                }
            }
        }
        self.unit = unit;
        self.angle_unit = angle;
    }

    pub fn pts(&self, list: &Pv) -> R<Vec<P3>> {
        let l = list.list().ok_or_else(|| fl("nurbs.err.step_point"))?;
        l.iter()
            .map(|r| {
                let pt = self.get(r);
                match pt.as_ref().and_then(|e| e.params.get(1)).and_then(|x| x.list()) {
                    Some(cc) => {
                        let z = match at(cc, 2) {
                            Pv::Null => 0.0,
                            x => x.num(),
                        };
                        Ok([at(cc, 0).num() * self.unit, at(cc, 1).num() * self.unit, z * self.unit])
                    }
                    None => Err(fl("nurbs.err.step_point")),
                }
            })
            .collect()
    }

    /// A B-spline curve of the file as cc-nurbs keeps one: clamped (a periodic one is clamped by knot insertion, the same curve).
    fn nurbs_curve(&self, deg: &Pv, cvs: &[P3], knots: Option<Vec<f64>>, w: Option<Vec<f64>>) -> R<Option<Curve>> {
        let Some(d) = int_of(deg) else { return Ok(None) };
        let Some(knots) = knots else { return Ok(None) };
        if d < 1 || d > c::MAX_DEG as i64 {
            return Err(fl("nurbs.err.degree"));
        }
        let du = d as usize;
        if knots.len() == cvs.len() + du + 1 && !clamped_already(du, &knots) {
            let h: Vec<[f64; 4]> = cvs.iter().enumerate().map(|(i, q)| homog(*q, w.as_ref().map_or(1.0, |w| at_f(w, i)))).collect();
            if let Some(g) = clamp_h(du, &knots, &h) {
                let cc = c::from_h(du, &g.u, &g.pw);
                return c::clean_curve(d, &g.u, &cc.cvs, if w.is_some() { cc.w.as_deref() } else { None }, c::MAX_CVS, c::MAX_DEG)
                    .map(Some)
                    .map_err(fl);
            }
        }
        c::clean_curve(d, &knots, cvs, w.as_deref(), c::MAX_CVS, c::MAX_DEG).map(Some).map_err(fl)
    }

    pub fn curve_of(&self, e: &Ent) -> R<Option<Curve>> {
        if e.ty == "POLYLINE" {
            let pts = match e.p(1) {
                Pv::Null => Vec::new(),
                x => self.pts(x)?,
            };
            return if pts.len() >= 2 { c::polyline(&pts).map(Some).map_err(fl) } else { Ok(None) };
        }
        if let Some(plain) = e.part("B_SPLINE_CURVE_WITH_KNOTS") {
            if plain.len() >= 9 {
                let cps = self.pts(at(plain, 2))?;
                let knots = expand(at(plain, 6), at(plain, 7))?;
                return self.nurbs_curve(at(plain, 1), &cps, Some(knots), None);
            }
        }
        if e.parts.is_none() {
            for kind in ["UNIFORM", "QUASI_UNIFORM", "BEZIER"] {
                if e.ty == format!("{kind}_CURVE") {
                    let cps = self.pts(e.p(2))?;
                    let knots = int_of(e.p(1)).filter(|d| *d >= 0).and_then(|d| implied_knots(kind, d as usize, cps.len()));
                    return self.nurbs_curve(e.p(1), &cps, knots, None);
                }
            }
        }
        let bs = e.part("B_SPLINE_CURVE");
        let wk = e.part("B_SPLINE_CURVE_WITH_KNOTS");
        let rat = e.part("RATIONAL_B_SPLINE_CURVE");
        if let Some(bs) = bs {
            let cps = self.pts(at(bs, 1))?;
            let kind = ["UNIFORM", "QUASI_UNIFORM", "BEZIER"].into_iter().find(|k| e.part(&format!("{k}_CURVE")).is_some());
            let knots = if let Some(wk) = wk {
                Some(expand(at(wk, 0), at(wk, 1))?)
            } else if let Some(k) = kind {
                int_of(at(bs, 0)).filter(|d| *d >= 0).and_then(|d| implied_knots(k, d as usize, cps.len()))
            } else {
                None
            };
            if knots.is_none() {
                return Ok(None);
            }
            let w = match rat {
                Some(r) => Some(at(r, 0).list().ok_or_else(|| fl("nurbs.err.step_syntax"))?.iter().map(|x| x.num()).collect()),
                None => None,
            };
            return self.nurbs_curve(at(bs, 0), &cps, knots, w);
        }
        Ok(None)
    }

    fn nurbs_surface(
        &self,
        du: &Pv,
        dv: &Pv,
        net: Vec<Vec<P3>>,
        ku: Vec<f64>,
        kv: Vec<f64>,
        w: Option<Vec<Vec<f64>>>,
    ) -> R<Option<Surface>> {
        if net.is_empty() {
            return Ok(None);
        }
        let (Some(dui), Some(dvi)) = (int_of(du), int_of(dv)) else { return Err(fl("nurbs.err.degree")) };
        if !(1..=c::MAX_DEG as i64).contains(&dui) || !(1..=c::MAX_DEG as i64).contains(&dvi) {
            return Err(fl("nurbs.err.degree"));
        }
        let (dun, dvn) = (dui as usize, dvi as usize);
        let nu = net.len();
        let nv = net[0].len();
        if net.iter().any(|r| r.len() != nv) {
            return Err(fl("nurbs.err.cv_grid"));
        }
        if let Some(w) = &w {
            if w.len() != nu || w.iter().any(|r| r.len() != nv) {
                return Err(fl("nurbs.err.weights"));
            }
        }
        let cu = clamped_already(dun, &ku);
        let cvv = clamped_already(dvn, &kv);
        if (ku.len() == nu + dun + 1 && !cu) || (kv.len() == nv + dvn + 1 && !cvv) {
            let mut h: Vec<Vec<[f64; 4]>> = net
                .iter()
                .enumerate()
                .map(|(i, row)| row.iter().enumerate().map(|(j, q)| homog(*q, w.as_ref().map_or(1.0, |w| w[i][j]))).collect())
                .collect();
            let mut ku2 = ku.clone();
            let mut kv2 = kv.clone();
            let mut ok = true;
            if !cu {
                // along u: each column of the net is one curve
                let mut cols = Vec::new();
                for j in 0..nv {
                    let col: Vec<[f64; 4]> = h.iter().map(|row| row[j]).collect();
                    match clamp_h(dun, &ku, &col) {
                        Some(g) => cols.push(g),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    ku2 = cols[0].u.clone();
                    h = (0..cols[0].pw.len()).map(|i| cols.iter().map(|g| g.pw[i]).collect()).collect();
                }
            }
            if ok && !cvv {
                let mut rows = Vec::new();
                for row in &h {
                    match clamp_h(dvn, &kv, row) {
                        Some(g) => rows.push(g),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    kv2 = rows[0].u.clone();
                    h = rows.into_iter().map(|g| g.pw).collect();
                }
            }
            if ok {
                let sf = s::from_h_grid(dun, dvn, &ku2, &kv2, &h);
                return s::clean_surface(
                    dui,
                    dvi,
                    &ku2,
                    &kv2,
                    &sf.cvs,
                    if w.is_some() { sf.w.as_deref() } else { None },
                    c::MAX_CVS,
                    c::MAX_DEG,
                )
                .map(Some)
                .map_err(fl);
            }
        }
        s::clean_surface(dui, dvi, &ku, &kv, &net, w.as_deref(), c::MAX_CVS, c::MAX_DEG).map(Some).map_err(fl)
    }

    fn net_of(&self, net: &Pv) -> R<Vec<Vec<P3>>> {
        net.list().ok_or_else(|| fl("nurbs.err.step_syntax"))?.iter().map(|r| self.pts(r)).collect()
    }

    pub fn surface_of(&self, e: &Ent) -> R<Option<Surface>> {
        if let Some(plain) = e.part("B_SPLINE_SURFACE_WITH_KNOTS") {
            if plain.len() >= 13 && e.parts.is_none() {
                let net = self.net_of(at(plain, 3))?;
                let ku = expand(at(plain, 8), at(plain, 10))?;
                let kv = expand(at(plain, 9), at(plain, 11))?;
                return self.nurbs_surface(at(plain, 1), at(plain, 2), net, ku, kv, None);
            }
        }
        if e.parts.is_none() {
            for kind in ["UNIFORM", "QUASI_UNIFORM", "BEZIER"] {
                if e.ty == format!("{kind}_SURFACE") {
                    let net = self.net_of(e.p(3))?;
                    if net.is_empty() {
                        return Err(fl("nurbs.err.step_syntax"));
                    }
                    let du = int_of(e.p(1)).filter(|d| *d >= 0);
                    let dv = int_of(e.p(2)).filter(|d| *d >= 0);
                    let (Some(du), Some(dv)) = (du, dv) else { return Err(fl("nurbs.err.degree")) };
                    let ku = implied_knots(kind, du as usize, net.len()).ok_or_else(|| fl("nurbs.err.knots"))?;
                    let kv = implied_knots(kind, dv as usize, net[0].len()).ok_or_else(|| fl("nurbs.err.knots"))?;
                    return self.nurbs_surface(e.p(1), e.p(2), net, ku, kv, None);
                }
            }
        }
        let bs = e.part("B_SPLINE_SURFACE");
        let wk = e.part("B_SPLINE_SURFACE_WITH_KNOTS");
        let rat = e.part("RATIONAL_B_SPLINE_SURFACE");
        if let Some(bs) = bs {
            let net = self.net_of(at(bs, 2))?;
            let kind = ["UNIFORM", "QUASI_UNIFORM", "BEZIER"].into_iter().find(|k| e.part(&format!("{k}_SURFACE")).is_some());
            let (ku, kv) = if let Some(wk) = wk {
                (Some(expand(at(wk, 0), at(wk, 2))?), Some(expand(at(wk, 1), at(wk, 3))?))
            } else if let (Some(k), Some(du), Some(dv)) =
                (kind, int_of(at(bs, 0)).filter(|d| *d >= 0), int_of(at(bs, 1)).filter(|d| *d >= 0))
            {
                if net.is_empty() {
                    return Err(fl("nurbs.err.step_syntax"));
                }
                (implied_knots(k, du as usize, net.len()), implied_knots(k, dv as usize, net[0].len()))
            } else {
                (None, None)
            };
            let (Some(ku), Some(kv)) = (ku, kv) else { return Ok(None) };
            let w = match rat {
                Some(r) => {
                    let mut o = Vec::new();
                    for row in at(r, 0).list().ok_or_else(|| fl("nurbs.err.step_syntax"))? {
                        o.push(row.list().ok_or_else(|| fl("nurbs.err.step_syntax"))?.iter().map(|x| x.num()).collect());
                    }
                    Some(o)
                }
                None => None,
            };
            return self.nurbs_surface(at(bs, 0), at(bs, 1), net, ku, kv, w);
        }
        Ok(None)
    }

    // ---- the edges and surfaces other programs write
    pub fn vec3(&self, r: &Pv) -> Option<P3> {
        let d = self.get(r)?;
        let c = d.params.get(1)?.list()?;
        (c.len() >= 3).then(|| [at(c, 0).num(), at(c, 1).num(), at(c, 2).num()])
    }
    pub fn point_at(&self, r: &Pv) -> Option<P3> {
        let pt = self.get(r)?;
        let c = pt.params.get(1)?.list()?;
        let z = match at(c, 2) {
            Pv::Null => 0.0,
            x => x.num(),
        };
        Some([at(c, 0).num() * self.unit, at(c, 1).num() * self.unit, z * self.unit])
    }
    fn vertex_at(&self, r: &Pv) -> Option<P3> {
        let v = self.get(r)?;
        v.params.get(1).and_then(|x| self.point_at(x))
    }
    /// AXIS2_PLACEMENT_3D → right-handed unit frame.
    pub fn frame_of(&self, r: &Pv) -> Option<Frame> {
        let a = self.get(r)?;
        if a.ty != "AXIS2_PLACEMENT_3D" {
            return None;
        }
        let o = self.point_at(a.p(1))?;
        let z = norm(self.vec3(a.p(2)).unwrap_or([0.0, 0.0, 1.0]));
        let mut x = self.vec3(a.p(3));
        let bad = match x {
            None => true,
            Some(xx) => len(sub(xx, mul(z, dot(xx, z)))) < 1e-9,
        };
        if bad {
            x = Some(if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        }
        let xx = x?;
        let x = norm(sub(xx, mul(z, dot(xx, z))));
        Some(Frame { o, x, y: cross(z, x), z })
    }
    /// The 3D curve an edge runs on, and whether a trim written against its basis turns the sense round.
    pub fn basis_of(&self, r: &Pv) -> (Option<Rc<Ent>>, bool) {
        let mut ce = self.get(r);
        let mut turned = false;
        for _ in 0..4 {
            let Some(cur) = ce.clone() else { break };
            if matches!(cur.ty.as_str(), "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE") {
                ce = self.get(cur.p(1));
            } else if cur.ty == "TRIMMED_CURVE" {
                if cur.p(4).is_enum("F") {
                    turned = !turned;
                }
                ce = self.get(cur.p(1));
            } else {
                break;
            }
        }
        (ce, turned)
    }

    /// The stretch of a B-spline curve one edge uses, and which way.
    fn bs_range(&self, cv: &Curve, p1: P3, p2: P3, same: bool) -> Range {
        let (a, b) = c::domain(cv);
        let pa = c::point(cv, a);
        let pb = c::point(cv, b);
        let near = 1e-6 * js::max(js::max(1.0, dist(p1, p2)), dist(pa, c::point(cv, (a + b) / 2.0)));
        let eps = 1e-9 * (b - a);
        let whole = Range { cv: cv.clone(), lo: a, hi: b, fwd: same };
        if dist(pa, pb) > near {
            if dist(pa, p1) <= near && dist(pb, p2) <= near {
                return Range { fwd: true, ..whole };
            }
            if dist(pa, p2) <= near && dist(pb, p1) <= near {
                return Range { fwd: false, ..whole };
            }
            let (qau, _, qad) = c::closest_param(cv, p1, None);
            let (qbu, _, qbd) = c::closest_param(cv, p2, None);
            if qad > near || qbd > near || (qau - qbu).abs() <= eps {
                let d1 = dist(pa, p1);
                let d2 = dist(pb, p1);
                return if (d1 - d2).abs() > near { Range { fwd: d1 < d2, ..whole } } else { whole };
            }
            return Range { cv: cv.clone(), lo: js::min(qau, qbu), hi: js::max(qau, qbu), fwd: qau < qbu };
        }
        let seam = |u: f64| u <= a + eps || u >= b - eps;
        if dist(p1, p2) <= near {
            let (qu, _, qd) = c::closest_param(cv, p1, None);
            if qd > near || seam(qu) {
                return whole;
            }
            return match reseam(cv, qu) {
                Some(w) => Range { cv: w, lo: qu, hi: qu + (b - a), fwd: same },
                None => whole,
            };
        }
        let (qau, _, qad) = c::closest_param(cv, p1, None);
        let (qbu, _, qbd) = c::closest_param(cv, p2, None);
        if qad > near || qbd > near {
            return whole;
        }
        let ua = if seam(qau) { if same { a } else { b } } else { qau };
        let ub = if seam(qbu) { if same { b } else { a } } else { qbu };
        let (from, to) = if same { (ua, ub) } else { (ub, ua) };
        if to > from + eps {
            return Range { cv: cv.clone(), lo: from, hi: to, fwd: same };
        }
        match reseam(cv, from) {
            Some(w) => Range { cv: w, lo: from, hi: to + (b - a), fwd: same },
            None => whole,
        }
    }

    /// One EDGE_CURVE, read once for both of its faces. `None`: a curve kind that is not read.
    pub fn edge_data(&mut self, r: &Pv) -> R<Option<Rc<EdgeData>>> {
        let key = r.as_ref();
        if let Some(k) = key {
            if let Some(v) = self.edge_cache.get(&k) {
                return Ok(v.clone());
            }
        }
        let mut out: Option<EdgeData> = None;
        if let Some(ed) = self.get(r) {
            if ed.ty == "EDGE_CURVE" {
                let (ce, turned) = self.basis_of(ed.p(3));
                let p1 = self.vertex_at(ed.p(1));
                let p2 = self.vertex_at(ed.p(2));
                let same = !ed.p(4).is_enum("F") != turned;
                if let (Some(ce), Some(p1), Some(p2)) = (ce, p1, p2) {
                    let base_a = ed.p(1).as_ref().unwrap_or(-1);
                    let base_b = ed.p(2).as_ref().unwrap_or(-1);
                    if ce.ty == "LINE" {
                        let p0 = self.point_at(ce.p(1));
                        let d = self.get(ce.p(2)).and_then(|v| self.vec3(v.p(1)));
                        if let (Some(p0), Some(d)) = (p0, d) {
                            if len(d) > 0.0 {
                                let cc = an::line(p0, d);
                                let ta = an::cparam(&cc, p1);
                                let tb = an::cparam(&cc, p2);
                                if ta != tb {
                                    out = Some(EdgeData {
                                        a: base_a,
                                        b: base_b,
                                        p1,
                                        p2,
                                        c: cc,
                                        t: [js::min(ta, tb), js::max(ta, tb)],
                                        fwd: ta < tb,
                                        soft: false,
                                        pts: vec![p1, p2],
                                        sag: 0.0,
                                    });
                                }
                            }
                        }
                    } else if ce.ty == "CIRCLE" || ce.ty == "ELLIPSE" {
                        let f = self.frame_of(ce.p(1));
                        let ra = ce.p(2).num() * self.unit;
                        let rb = if ce.ty == "ELLIPSE" { ce.p(3).num() * self.unit } else { ra };
                        if let Some(f) = f {
                            if ra > 0.0 && rb > 0.0 {
                                let cc = if ra == rb { an::circle(f.o, f.x, f.y, ra) } else { an::ellipse(f.o, f.x, f.y, ra, rb) };
                                let tw = two();
                                let (pa, pb) = if same { (p1, p2) } else { (p2, p1) };
                                let t0 = an::cparam(&cc, pa);
                                let mut t1 = an::cparam(&cc, pb);
                                let mut guard = 0;
                                while t1 <= t0 + 1e-12 && guard < 1_000_000 {
                                    t1 += tw;
                                    guard += 1;
                                }
                                if base_a == base_b || dist(p1, p2) < 1e-9 * js::max(js::max(ra, rb), 1.0) {
                                    t1 = t0 + tw;
                                }
                                let n = js::max(4.0, ((t1 - t0) / tw * 96.0).ceil()) as usize;
                                let n = n.min(10_000_000);
                                let mut run: Vec<P3> = Vec::new();
                                let mut sag = 0.0;
                                for i in 0..=n {
                                    run.push(an::cpoint(&cc, t0 + (t1 - t0) * i as f64 / n as f64));
                                }
                                for i in 0..n {
                                    sag += 2.0 / 3.0
                                        * dist(
                                            lerp(run[i], run[i + 1], 0.5),
                                            an::cpoint(&cc, t0 + (t1 - t0) * (i as f64 + 0.5) / n as f64),
                                        )
                                        * dist(run[i], run[i + 1]);
                                }
                                run[0] = pa;
                                run[n] = pb;
                                if !same {
                                    run.reverse();
                                }
                                out = Some(EdgeData {
                                    a: base_a,
                                    b: base_b,
                                    p1,
                                    p2,
                                    c: cc,
                                    t: [t0, t1],
                                    fwd: same,
                                    soft: false,
                                    pts: run,
                                    sag,
                                });
                            }
                        }
                    } else if let Some(cv0) = self.curve_of(&ce)? {
                        let g = self.bs_range(&cv0, p1, p2, same);
                        let cv = &g.cv;
                        let mut us = vec![g.lo];
                        let ks: Vec<f64> =
                            ba::distinct_knots(&cv.knots, ba::KTOL).iter().map(|k| k.0).filter(|u| *u > g.lo && *u < g.hi).collect();
                        let mut stops = vec![g.lo];
                        stops.extend(ks);
                        stops.push(g.hi);
                        if cv.deg == 1 {
                            for st in stops.iter().skip(1) {
                                us.push(*st);
                            }
                        } else {
                            let mut lo3 = [f64::INFINITY; 3];
                            let mut hi3 = [f64::NEG_INFINITY; 3];
                            for q in &cv.cvs {
                                for k in 0..3 {
                                    if q[k] < lo3[k] {
                                        lo3[k] = q[k];
                                    }
                                    if q[k] > hi3[k] {
                                        hi3[k] = q[k];
                                    }
                                }
                            }
                            let fine = 2e-4 * js::max(1e-9, dist(lo3, hi3));
                            let most = js::max(4.0, js::min(256.0, (2048.0 / (stops.len() as f64 - 1.0)).floor())) as usize;
                            for i in 0..stops.len() - 1 {
                                let (a, b) = (stops[i], stops[i + 1]);
                                let mut n = 4usize.min(most);
                                loop {
                                    let mut worst = 0.0;
                                    let mut prev = c::point(cv, a);
                                    for j in 1..=n {
                                        let q = c::point(cv, a + (b - a) * j as f64 / n as f64);
                                        let m = c::point(cv, a + (b - a) * (j as f64 - 0.5) / n as f64);
                                        worst = js::max(worst, dist(m, lerp(prev, q, 0.5)));
                                        prev = q;
                                    }
                                    if worst <= fine || n * 2 > most {
                                        break;
                                    }
                                    n *= 2;
                                }
                                for j in 1..=n {
                                    us.push(a + (b - a) * j as f64 / n as f64);
                                }
                            }
                        }
                        let mut run: Vec<P3> = us.iter().map(|u| c::point(cv, *u)).collect();
                        let mut sag = 0.0;
                        if cv.deg > 1 {
                            for i in 0..us.len() - 1 {
                                sag += 2.0 / 3.0
                                    * dist(lerp(run[i], run[i + 1], 0.5), c::point(cv, (us[i] + us[i + 1]) / 2.0))
                                    * dist(run[i], run[i + 1]);
                            }
                        }
                        if !g.fwd {
                            run.reverse();
                        }
                        out = Some(EdgeData {
                            a: base_a,
                            b: base_b,
                            p1,
                            p2,
                            c: an::bspline_curve(g.cv.clone(), 0.0),
                            t: [g.lo, g.hi],
                            fwd: g.fwd,
                            soft: true,
                            pts: run,
                            sag,
                        });
                    }
                }
            }
        }
        let out = out.map(Rc::new);
        if let Some(k) = key {
            self.edge_cache.insert(k, out.clone());
        }
        Ok(out)
    }

    /// The face's bounds as 3D point loops, in the way each is walked.
    pub fn loops_pts(&mut self, face: &Ent) -> R<Loops> {
        let mut out = Loops::default();
        let brs: Vec<Pv> = face.p(1).list().map(|l| l.to_vec()).unwrap_or_default();
        for br in &brs {
            let Some(b) = self.get(br) else { continue };
            let Some(lp) = self.get(b.p(1)) else { continue };
            if lp.ty != "EDGE_LOOP" {
                continue;
            }
            let mut pts3: Vec<P3> = Vec::new();
            let mut ways: HashMap<i64, bool> = HashMap::new();
            let mut used: Vec<(i64, i64)> = Vec::new();
            let mut sag = 0.0;
            let mut size = 0.0f64;
            let oers: Vec<Pv> = lp.p(1).list().map(|l| l.to_vec()).unwrap_or_default();
            for oer in &oers {
                let oe = self.get(oer);
                let ed = match &oe {
                    Some(o) if o.ty == "ORIENTED_EDGE" => self.edge_data(o.p(3))?,
                    _ => None,
                };
                let (Some(oe), Some(ed)) = (oe, ed) else {
                    out.missing += 1;
                    continue;
                };
                let fwd = !oe.p(4).is_enum("F");
                let n = ed.pts.len();
                let key = oe.p(3).as_ref().unwrap_or(-1);
                if let Some(was) = ways.get(&key) {
                    if *was != fwd && n >= 3 {
                        out.seams.push([ed.pts[n >> 2], ed.pts[n >> 1], ed.pts[n - 1 - (n >> 2)]]);
                    }
                }
                ways.insert(key, fwd);
                sag += ed.sag;
                match used.iter_mut().find(|u| u.0 == key) {
                    Some(u) => u.1 += if fwd { 1 } else { -1 },
                    None => used.push((key, if fwd { 1 } else { -1 })),
                }
                for i in 0..n {
                    let q = ed.pts[if fwd { i } else { n - 1 - i }];
                    if pts3.is_empty() || dist(pts3[pts3.len() - 1], q) > 1e-9 * js::max(1.0, size) {
                        pts3.push(q);
                        size = js::max(js::max(js::max(size, q[0].abs()), q[1].abs()), q[2].abs());
                    }
                }
            }
            if pts3.len() > 1 && dist(pts3[0], pts3[pts3.len() - 1]) < 1e-9 * js::max(1.0, size) {
                pts3.pop();
            }
            // a bound of seams only (every edge run once each way) cuts nothing from a closed surface
            if pts3.len() >= 3 {
                let seam_only = !used.is_empty() && used.iter().all(|u| u.1 == 0);
                out.list.push(LoopPts { pts3, b: b.clone(), sag, seam_only });
                out.sag += sag;
            }
        }
        Ok(out)
    }

    pub fn name_of(&self, e: &Ent) -> String {
        let pr: &[Pv] = e.part("REPRESENTATION_ITEM").unwrap_or(&e.params);
        at(pr, 0).str().unwrap_or("").to_string()
    }

    // ---- swept surfaces
    fn swept_curve(&self, r: &Pv, reach: &dyn Fn(P3, P3) -> Option<[f64; 2]>) -> R<Option<Curve>> {
        let (ce, _) = self.basis_of(r);
        let Some(ce) = ce else { return Ok(None) };
        if ce.ty == "LINE" {
            let p0 = self.point_at(ce.p(1));
            let d = self.get(ce.p(2)).and_then(|v| self.vec3(v.p(1)));
            let (Some(p0), Some(d)) = (p0, d) else { return Ok(None) };
            if !(len(d) > 0.0) {
                return Ok(None);
            }
            let dn = norm(d);
            return Ok(match reach(p0, dn) {
                Some(rr) if rr[1] - rr[0] > 1e-12 => c::line(add(p0, mul(dn, rr[0])), add(p0, mul(dn, rr[1]))).into(),
                _ => None,
            });
        }
        if ce.ty == "CIRCLE" || ce.ty == "ELLIPSE" {
            let f = self.frame_of(ce.p(1));
            let ra = ce.p(2).num() * self.unit;
            let rb = if ce.ty == "ELLIPSE" { ce.p(3).num() * self.unit } else { ra };
            let Some(f) = f else { return Ok(None) };
            if !(ra > 0.0) || !(rb > 0.0) {
                return Ok(None);
            }
            let cc = c::arc(f.o, f.x, f.y, ra, 0.0, two()).map_err(fl)?;
            if ra == rb {
                return Ok(Some(cc));
            }
            let cvs = cc
                .cvs
                .iter()
                .map(|q| {
                    let qq = sub(*q, f.o);
                    let y = dot(qq, f.y);
                    add(*q, mul(f.y, y * (rb / ra - 1.0)))
                })
                .collect();
            return Ok(Some(Curve { cvs, ..cc }));
        }
        self.curve_of(&ce)
    }

    fn swept_patch(&self, se: &Ent, loops: &Loops) -> R<Option<Surface>> {
        if loops.list.is_empty() {
            return Ok(None);
        }
        let all: Vec<P3> = loops.list.iter().flat_map(|l| l.pts3.iter().copied()).collect();
        let mut far = 0.0f64;
        let mut mid = [0.0; 3];
        for q in &all {
            for k in 0..3 {
                mid[k] += q[k] / all.len() as f64;
            }
        }
        for q in &all {
            far = js::max(far, dist(*q, mid));
        }
        if !(far > 0.0) {
            return Ok(None);
        }
        let reach_ball = |p0: P3, d: P3| -> Option<[f64; 2]> {
            let t = dot(sub(mid, p0), d);
            let h2 = js::max(0.0, dot(sub(mid, p0), sub(mid, p0)) - t * t);
            let rr = 4.0 * far + h2.sqrt();
            Some([t - rr, t + rr])
        };
        let closed_curve = |cv: &Curve| {
            let (a, b) = c::domain(cv);
            dist(c::point(cv, a), c::point(cv, b)) <= 1e-9 * (1.0 + far)
        };
        let cut_outline = |cv: &Curve, us: &[f64]| -> R<Option<Curve>> {
            let (a, b) = c::domain(cv);
            let pp = b - a;
            if closed_curve(cv) {
                let arc = arc_of(&us.iter().map(|u| (u - a) / pp * two()).collect::<Vec<_>>(), std::f64::consts::PI / 9.0);
                let at0 = match &arc {
                    Some(ar) => a + ar.0 / two() * pp,
                    None => us[0],
                };
                let mut w = cv.clone();
                let mut lo = a;
                if at0 > a + 1e-9 * pp && at0 < b - 1e-9 * pp {
                    if let Some(rs) = reseam(cv, at0) {
                        w = rs;
                        lo = at0;
                    }
                }
                if let Some(ar) = &arc {
                    if ar.1 < two() * (1.0 - 1e-9) {
                        let hi = lo + ar.1 / two() * pp;
                        if hi < lo + pp - 1e-9 * pp {
                            w = c::segment(&w, lo, hi).map_err(fl)?;
                        }
                    }
                }
                return Ok(Some(w));
            }
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for u in us {
                if *u < lo {
                    lo = *u;
                }
                if *u > hi {
                    hi = *u;
                }
            }
            if !(hi - lo > 1e-9 * pp) {
                return Ok(None);
            }
            Ok(Some(c::segment(cv, js::max(a, lo), js::min(b, hi)).map_err(fl)?))
        };
        if se.ty == "SURFACE_OF_LINEAR_EXTRUSION" {
            let d0 = self.get(se.p(2)).and_then(|v| self.vec3(v.p(1)));
            let Some(d0) = d0 else { return Ok(None) };
            if !(len(d0) > 0.0) {
                return Ok(None);
            }
            let d = norm(d0);
            let flat = |q: P3| sub(q, mul(d, dot(q, d)));
            let Some(cv) = self.swept_curve(se.p(1), &reach_ball)? else { return Ok(None) };
            let shadow = Curve { cvs: cv.cvs.iter().map(|q| flat(*q)).collect(), ..cv.clone() };
            let mut us: Vec<f64> = Vec::new();
            let mut hs: Vec<f64> = Vec::new();
            let mut u0: Option<f64> = None;
            for q in &all {
                let (mut ru, _, rd) = c::closest_param(&shadow, flat(*q), u0);
                if rd > 1e-4 * (1.0 + far) {
                    let (au, _, ad) = c::closest_param(&shadow, flat(*q), None);
                    if ad > 1e-4 * (1.0 + far) {
                        return Ok(None);
                    }
                    ru = au;
                }
                u0 = Some(ru);
                us.push(ru);
                hs.push(dot(sub(*q, c::point(&cv, ru)), d));
            }
            let mut h0 = f64::INFINITY;
            let mut h1 = f64::NEG_INFINITY;
            for h in &hs {
                if *h < h0 {
                    h0 = *h;
                }
                if *h > h1 {
                    h1 = *h;
                }
            }
            let cut = cut_outline(&cv, &us)?;
            let Some(cut) = cut else { return Ok(None) };
            if !(h1 - h0 > 1e-9 * (1.0 + far)) {
                return Ok(None);
            }
            let moved = Curve { cvs: cut.cvs.iter().map(|q| add(*q, mul(d, h0))).collect(), ..cut };
            return Ok(Some(co::extrude(&moved, mul(d, h1 - h0))));
        }
        if se.ty == "SURFACE_OF_REVOLUTION" {
            let Some(ax) = self.get(se.p(2)) else { return Ok(None) };
            if ax.ty != "AXIS1_PLACEMENT" {
                return Ok(None);
            }
            let o = self.point_at(ax.p(1));
            let z0 = self.vec3(ax.p(2)).unwrap_or([0.0, 0.0, 1.0]);
            let Some(o) = o else { return Ok(None) };
            if !(len(z0) > 0.0) {
                return Ok(None);
            }
            let z = norm(z0);
            let xx = crate::nurbs_vec::perp(z);
            let yy = cross(z, xx);
            let cyl = |q: P3| {
                let qq = sub(q, o);
                (dot(qq, z), js::hypot2(dot(qq, xx), dot(qq, yy)), dot(qq, yy).atan2(dot(qq, xx)))
            };
            let Some(cv) = self.swept_curve(se.p(1), &reach_ball)? else { return Ok(None) };
            let (a, b) = c::domain(&cv);
            let ks: Vec<f64> = ba::distinct_knots(&cv.knots, ba::KTOL).iter().map(|k| k.0).collect();
            let mut tab: Vec<(f64, (f64, f64, f64))> = Vec::new();
            for i in 0..ks.len().saturating_sub(1) {
                for j in 0..16 {
                    let u = ks[i] + (ks[i + 1] - ks[i]) * j as f64 / 16.0;
                    tab.push((u, cyl(c::point(&cv, u))));
                }
            }
            tab.push((b, cyl(c::point(&cv, b))));
            let off = |u: f64, g: (f64, f64, f64)| {
                let m = cyl(c::point(&cv, u));
                js::hypot2(m.0 - g.0, m.1 - g.1)
            };
            let mut us: Vec<f64> = Vec::new();
            let mut ths: Vec<f64> = Vec::new();
            for q in &all {
                let g = cyl(*q);
                let mut best = 0usize;
                let mut bd = f64::INFINITY;
                for (i, t) in tab.iter().enumerate() {
                    let dd = js::hypot2(t.1.0 - g.0, t.1.1 - g.1);
                    if dd < bd {
                        bd = dd;
                        best = i;
                    }
                }
                let mut lo = tab[best.saturating_sub(1)].0;
                let mut hi = tab[(best + 1).min(tab.len() - 1)].0;
                let gr = (5f64.sqrt() - 1.0) / 2.0;
                let mut x1 = hi - gr * (hi - lo);
                let mut x2 = lo + gr * (hi - lo);
                let mut f1 = off(x1, g);
                let mut f2 = off(x2, g);
                let mut it = 0;
                while it < 60 && hi - lo > 1e-13 * (b - a) {
                    if f1 < f2 {
                        hi = x2;
                        x2 = x1;
                        f2 = f1;
                        x1 = hi - gr * (hi - lo);
                        f1 = off(x1, g);
                    } else {
                        lo = x1;
                        x1 = x2;
                        f1 = f2;
                        x2 = lo + gr * (hi - lo);
                        f2 = off(x2, g);
                    }
                    it += 1;
                }
                let u = (lo + hi) / 2.0;
                if off(u, g) > 1e-4 * (1.0 + far) {
                    return Ok(None);
                }
                us.push(u);
                if g.1 > 1e-9 * (1.0 + far) {
                    ths.push(g.2 - cyl(c::point(&cv, u)).2);
                }
            }
            let cut = cut_outline(&cv, &us)?;
            let Some(cut) = cut else { return Ok(None) };
            if ths.is_empty() {
                return Ok(None);
            }
            let arc = arc_of(&ths, std::f64::consts::PI / 9.0);
            let start = arc.map_or(ths[0], |x| x.0);
            let span = arc.map_or(two(), |x| js::min(two(), x.1));
            if !(span > 1e-9) {
                return Ok(None);
            }
            let m = rot_m(o, z, start);
            return Ok(Some(co::revolve(&c::transform(&cut, &m), o, z, span).map_err(fl)?));
        }
        Ok(None)
    }

    /// An analytic face surface as an exact patch covering the face. `Some((patch, plane's closed-form map))`.
    fn analytic_patch(&self, se: &Ent, loops: &Loops, whole: bool) -> R<Option<(Surface, Option<UvFn>)>> {
        if !["PLANE", "CYLINDRICAL_SURFACE", "CONICAL_SURFACE", "SPHERICAL_SURFACE", "TOROIDAL_SURFACE"].contains(&se.ty.as_str()) {
            return Ok(None);
        }
        let Some(mut f) = self.frame_of(se.p(1)) else { return Ok(None) };
        let closed_face = se.ty == "SPHERICAL_SURFACE" || se.ty == "TOROIDAL_SURFACE";
        if loops.list.is_empty() && !closed_face {
            return Ok(None);
        }
        let lo = |q: P3| dot(sub(q, f.o), f.z);
        let r = se.p(2).num() * self.unit;
        let all: Vec<P3> = loops.list.iter().flat_map(|l| l.pts3.iter().copied()).collect();
        if se.ty == "PLANE" {
            let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for q in &all {
                let d = sub(*q, f.o);
                let u = dot(d, f.x);
                let v = dot(d, f.y);
                if u < u0 {
                    u0 = u;
                }
                if u > u1 {
                    u1 = u;
                }
                if v < v0 {
                    v0 = v;
                }
                if v > v1 {
                    v1 = v;
                }
            }
            if !(u1 - u0 > 1e-9) || !(v1 - v0 > 1e-9) {
                return Ok(None);
            }
            let atp = |u: f64, v: f64| add(f.o, add(mul(f.x, u), mul(f.y, v)));
            let surface = co::planar_patch(atp(u0, v0), atp(u1, v0), atp(u1, v1), atp(u0, v1));
            return Ok(Some((surface, Some(UvFn::Plane { o: f.o, x: f.x, y: f.y, z: f.z, u0, u1, v0, v1 }))));
        }
        let tw = two();
        let far = js::max(r, 1.0);
        let radial = |q: P3| {
            let d = sub(q, f.o);
            sub(d, mul(f.z, dot(d, f.z)))
        };
        let (fx, fy) = (f.x, f.y);
        let theta = move |q: P3| {
            let qq = radial(q);
            if len(qq) > 1e-6 * far { dot(qq, fy).atan2(dot(qq, fx)) } else { f64::NAN }
        };
        let steady = |fnc: &dyn Fn(P3) -> f64| -> Option<f64> {
            for sp in &loops.seams {
                let a: Vec<f64> = sp.iter().map(|q| fnc(*q)).filter(|x| !x.is_nan()).collect();
                if a.len() >= 2 && a.iter().all(|x| ((x - a[0]) / 2.0).sin().abs() < 1e-7) {
                    return Some(a[0]);
                }
            }
            None
        };
        let turn = |fnc: &dyn Fn(P3) -> f64| -> (f64, f64) {
            let as_: Vec<f64> = all.iter().map(|q| fnc(*q)).filter(|x| !x.is_nan()).collect();
            if as_.is_empty() {
                return (0.0, tw);
            }
            let arc = arc_of(&as_, std::f64::consts::PI / 9.0);
            let seam = if arc.is_some() { None } else { steady(fnc) };
            if let Some(ar) = arc {
                if whole {
                    return (ar.0 + ar.1 + (tw - ar.1) / 2.0, tw);
                }
                if let Some(hints) = &loops.hints {
                    let near = |x: f64, a: f64| ((x - a) / 2.0).sin().abs() < 1e-6;
                    let end = ar.0 + ar.1;
                    if as_.iter().all(|x| near(*x, ar.0) || near(*x, end)) {
                        let mut vote = 0i32;
                        for h in hints {
                            let a = fnc(h.p);
                            let b = fnc(h.q);
                            if a.is_nan() || b.is_nan() {
                                continue;
                            }
                            let mut d = b - a;
                            d -= tw * js::round(d / tw);
                            if d.abs() < 1e-9 {
                                continue;
                            }
                            if ((a - ar.0) / 2.0).sin().abs() <= ((a - end) / 2.0).sin().abs() {
                                vote += if d > 0.0 { 1 } else { -1 };
                            } else {
                                vote += if d < 0.0 { 1 } else { -1 };
                            }
                        }
                        if vote < 0 {
                            return (end, tw - ar.1);
                        }
                    }
                }
                return (ar.0, js::min(tw, ar.1));
            }
            (seam.unwrap_or(as_[0]), tw)
        };
        let th = turn(&theta);
        {
            let x = add(mul(f.x, th.0.cos()), mul(f.y, th.0.sin()));
            f.x = norm(x);
            f.y = cross(f.z, f.x);
        }
        let zs: Vec<f64> = all.iter().map(|q| dot(sub(*q, f.o), f.z)).collect();
        let _ = lo;
        let (mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY);
        for zz in &zs {
            if *zz < z0 {
                z0 = *zz;
            }
            if *zz > z1 {
                z1 = *zz;
            }
        }
        let atq = |rad: f64, zz: f64| add(f.o, add(mul(f.x, rad), mul(f.z, zz)));
        let profile: Curve;
        if se.ty == "CYLINDRICAL_SURFACE" {
            if !(r > 0.0) || !(z1 - z0 > 1e-9) {
                return Ok(None);
            }
            profile = c::line(atq(r, z0), atq(r, z1));
        } else if se.ty == "CONICAL_SURFACE" {
            let k = (se.p(3).num() * self.angle_unit).tan();
            let rad = |zz: f64| r + zz * k;
            if zs.is_empty() {
                z0 = 0.0;
                z1 = 0.0;
            }
            if !(z1 - z0 > 1e-9) && k.abs() > 1e-12 {
                let za = -r / k;
                z0 = js::min(z0, za);
                z1 = js::max(z1, za);
            } else if k.abs() > 1e-12 && loops.inward_on {
                let za = -r / k;
                let up: f64 = if za > z1 {
                    1.0
                } else if za < z0 {
                    -1.0
                } else {
                    0.0
                };
                if up != 0.0 {
                    let mut bl: Option<usize> = None;
                    let mut bi = 0usize;
                    let mut bz = f64::NEG_INFINITY;
                    for (li, l) in loops.list.iter().enumerate() {
                        for (i, q) in l.pts3.iter().enumerate() {
                            let zz = dot(sub(*q, f.o), f.z) * up;
                            if zz > bz {
                                bz = zz;
                                bl = Some(li);
                                bi = i;
                            }
                        }
                    }
                    let v = bl.and_then(|li| self.inward(loops, li, bi));
                    if let Some(v) = v {
                        if dot(v, f.z) * up > 0.5 {
                            if up > 0.0 {
                                z1 = za;
                            } else {
                                z0 = za;
                            }
                        }
                    }
                }
            }
            if !(z1 - z0 > 1e-9) || !(js::max(rad(z0), rad(z1)) > 0.0) {
                return Ok(None);
            }
            profile = c::line(atq(js::max(rad(z0), 0.0), z0), atq(js::max(rad(z1), 0.0), z1));
        } else if se.ty == "SPHERICAL_SURFACE" {
            if !(r > 0.0) {
                return Ok(None);
            }
            profile = c::arc(f.o, f.x, f.z, r, -std::f64::consts::PI / 2.0, std::f64::consts::PI / 2.0).map_err(fl)?;
        } else {
            let r2 = se.p(3).num() * self.unit;
            if !(r > 0.0) || !(r2 > 0.0) {
                return Ok(None);
            }
            let (fo, fz) = (f.o, f.z);
            let phi = move |q: P3| {
                let d = sub(q, fo);
                let qq = sub(d, mul(fz, dot(d, fz)));
                let dd = len(qq) - r;
                let h = dot(sub(q, fo), fz);
                if js::hypot2(dd, h) > 1e-6 * r2 { h.atan2(dd) } else { f64::NAN }
            };
            let ph = turn(&phi);
            profile = c::arc(add(f.o, mul(f.x, r)), f.x, f.z, r2, ph.0, ph.0 + ph.1).map_err(fl)?;
        }
        Ok(Some((co::revolve(&profile, f.o, f.z, th.1).map_err(fl)?, None)))
    }

    /// The normal the file gives an elementary surface at q.
    pub fn elem_normal(&self, se: &Ent, q: P3) -> Option<P3> {
        let f = self.frame_of(se.p(1))?;
        let d = sub(q, f.o);
        let qq = sub(d, mul(f.z, dot(d, f.z)));
        Some(match se.ty.as_str() {
            "SPHERICAL_SURFACE" => norm(d),
            "TOROIDAL_SURFACE" => norm(sub(d, mul(norm(qq), se.p(2).num() * self.unit))),
            "CONICAL_SURFACE" => {
                let a = se.p(3).num() * self.angle_unit;
                norm(sub(mul(norm(qq), a.cos()), mul(f.z, a.sin())))
            }
            _ => norm(qq),
        })
    }

    /// The normal the FILE gives a swept surface at the patch's (u, v).
    pub fn file_normal(&self, se: &Ent, sf: &Surface, u: f64, v: f64) -> P3 {
        let n = s::normal(sf, u, v);
        let attempt = || -> Option<P3> {
            let q = s::point(sf, u, v);
            let (_, turned) = self.basis_of(se.p(1));
            let d1 = s::derivs(sf, u, v, 1);
            let su = *d1.get(1)?.first()?;
            let along = if turned { mul(su, -1.0) } else { su };
            let fnv = if se.ty == "SURFACE_OF_LINEAR_EXTRUSION" {
                cross(along, norm(self.vec3(self.get(se.p(2))?.p(1))?))
            } else {
                let ax = self.get(se.p(2))?;
                let o = self.point_at(ax.p(1))?;
                let z = norm(self.vec3(ax.p(2)).unwrap_or([0.0, 0.0, 1.0]));
                cross(cross(z, sub(q, o)), along)
            };
            Some(if len(fnv) > 0.0 { norm(fnv) } else { n })
        };
        attempt().unwrap_or(n)
    }

    /// `loops.inward(l, i)`: into the face from the bound's point i, across the bound.
    pub fn inward(&self, loops: &Loops, li: usize, i: usize) -> Option<P3> {
        let l = loops.list.get(li)?;
        let se = loops.se.as_ref()?;
        let back = l.b.p(2).is_enum("F") != loops.turned;
        let n = l.pts3.len();
        let a = l.pts3[(i + n - 1) % n];
        let cc = l.pts3[(i + 1) % n];
        let nf = self.elem_normal(se, l.pts3[i])?;
        if !(dist(a, cc) > 0.0) {
            return None;
        }
        let v = cross(mul(nf, loops.sense as f64), mul(sub(cc, a), if back { -1.0 } else { 1.0 }));
        if len(v) > 0.0 { Some(norm(v)) } else { None }
    }

    /// One face of the file as a patch and its trim; `None`: a surface or bound that is not read.
    pub fn build_face(&mut self, e: &Ent, turned: bool) -> R<Option<Built>> {
        let se = self.get(e.p(2));
        let inner = (|| -> R<Option<(Surface, Option<UvFn>, Loops)>> {
            let Some(se) = &se else { return Ok(None) };
            let mut loops = self.loops_pts(e)?;
            if ELEM.contains(&se.ty.as_str()) {
                let sense = if e.p(3).is_enum("F") { -1 } else { 1 };
                loops.hints = Some(Vec::new());
                loops.inward_on = true;
                loops.se = Some(se.clone());
                loops.sense = sense;
                loops.turned = turned;
                let mut hints: Vec<Hint> = Vec::new();
                for l in &loops.list {
                    let back = l.b.p(2).is_enum("F") != turned;
                    let n = l.pts3.len();
                    for i in [0usize, n / 2] {
                        let a = l.pts3[i % n];
                        let cc = l.pts3[(i + 1) % n];
                        if !(dist(a, cc) > 0.0) {
                            continue;
                        }
                        let m = lerp(a, cc, 0.5);
                        let Some(nf) = self.elem_normal(se, m) else { continue };
                        let t = mul(sub(cc, a), if back { -1.0 } else { 1.0 });
                        let inw = cross(mul(nf, sense as f64), t);
                        if len(inw) > 0.0 {
                            hints.push(Hint { p: m, q: add(m, mul(norm(inw), 0.05 * dist(a, cc))) });
                        }
                    }
                }
                loops.hints = Some(hints);
            }
            let mut sf = self.surface_of(se)?;
            let mut uv: Option<UvFn> = None;
            if sf.is_none() {
                if SWEPT.contains(&se.ty.as_str()) {
                    sf = self.swept_patch(se, &loops)?;
                } else if let Some((sp, u)) = self.analytic_patch(se, &loops, false)? {
                    sf = Some(sp);
                    uv = u;
                }
            }
            let Some(sf0) = sf else { return Ok(None) };
            let sf = clean(&sf0)?;
            if uv.is_none() && ELEM.contains(&se.ty.as_str()) {
                let g = an::recognise(&sf);
                if let (Some(rec), Some(map)) = (g.rec, g.map) {
                    if rec.kind != SurfKind::Plane {
                        uv = Some(UvFn::Rec { rec, map });
                    }
                }
            }
            Ok(Some((sf, uv, loops)))
        })();
        let (mut sf, uv, loops) = match inner {
            Ok(Some(x)) => x,
            Ok(None) => return Ok(None),
            Err(f) if is_too_many(&f) => return Err(f),
            Err(_) => return Ok(None),
        };
        let Some(se) = se else { return Ok(None) };
        let whole = se.ty == "SPHERICAL_SURFACE" || se.ty == "TOROIDAL_SURFACE";
        let bounds: Vec<Bound> = loops
            .list
            .iter()
            .filter(|l| !(whole && l.seam_only))
            .map(|l| Bound { pts3: l.pts3.clone(), reverse: l.b.p(2).is_enum("F") != turned, outer: l.b.ty.contains("OUTER") })
            .collect();
        let face_f = e.p(3).is_enum("F");
        let side_of = |sf: &Surface| -> i32 {
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let u = ua + (ub - ua) * 0.37;
            let v = va + (vb - va) * 0.41;
            let n = s::normal(sf, u, v);
            let fnv = if SWEPT.contains(&se.ty.as_str()) {
                Some(self.file_normal(&se, sf, u, v))
            } else if ELEM.contains(&se.ty.as_str()) {
                self.elem_normal(&se, s::point(sf, u, v))
            } else {
                Some(n)
            };
            match fnv {
                Some(fnv) => (if dot(fnv, n) < 0.0 { -1 } else { 1 }) * (if face_f { -1 } else { 1 }),
                None => 0,
            }
        };
        let uvf = uv.as_ref().map(|u| move |q: P3| u.call(q));
        let flat = uv.as_ref().is_some_and(|u| u.flat());
        let uvo = uvf.as_ref().map(|f| UvOf { f, flat });
        let mut trim = p::trim_from_loops(&sf, &bounds, uvo.as_ref(), if flat { 0 } else { side_of(&sf) })?;
        if trim == TrimOut::Rest {
            // a sphere or torus less what its bounds enclose: the whole surface, the bounds as holes
            let mut s2: Option<Surface> = None;
            if whole {
                s2 = match self.analytic_patch(&se, &loops, true) {
                    Ok(Some((sp, _))) => clean(&sp).ok(),
                    _ => None,
                };
            }
            if let Some(s2) = s2 {
                sf = s2;
                trim = p::trim_from_loops(&sf, &bounds, None, side_of(&sf))?;
                if trim == TrimOut::Rest {
                    trim = TrimOut::None;
                }
            } else {
                trim = p::trim_from_loops(&sf, &bounds, uvo.as_ref(), 0)?;
            }
        }
        let trim = match trim {
            TrimOut::Trim(t) => Some(t),
            _ => None,
        };
        Ok(Some(Built { s: sf, trim, loops }))
    }
}

fn clean(sf: &Surface) -> R<Surface> {
    s::clean_surface(sf.deg_u as i64, sf.deg_v as i64, &sf.knots_u, &sf.knots_v, &sf.cvs, sf.w.as_deref(), c::MAX_CVS, c::MAX_DEG)
        .map_err(fl)
}

fn at_f(w: &[f64], i: usize) -> f64 {
    w.get(i).copied().unwrap_or(f64::NAN)
}

/// The turn by th about the axis (o, z), as 16 numbers row by row.
pub fn rot_m(o: P3, z: P3, th: f64) -> [f64; 16] {
    let (cc, ss) = (th.cos(), th.sin());
    let k = 1.0 - cc;
    let [x, y, w] = z;
    let r = [
        [cc + x * x * k, x * y * k - w * ss, x * w * k + y * ss],
        [y * x * k + w * ss, cc + y * y * k, y * w * k - x * ss],
        [w * x * k - y * ss, w * y * k + x * ss, cc + w * w * k],
    ];
    let t = sub(o, [dot(r[0], o), dot(r[1], o), dot(r[2], o)]);
    [r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2], t[2], 0.0, 0.0, 0.0, 1.0]
}

/// Where a set of angles leaves its widest gap: (start (the angle after the gap), span (the rest of the turn)), or `None` when
/// they go all round.
pub fn arc_of(angles: &[f64], least: f64) -> Option<(f64, f64)> {
    let tw = two();
    let mut a: Vec<f64> = angles.iter().map(|x| x - tw * (x / tw).floor()).collect();
    a.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mut gap = -1.0;
    let mut at0 = 0usize;
    for i in 0..a.len() {
        let nx = if i + 1 < a.len() { a[i + 1] } else { a[0] + tw };
        if nx - a[i] > gap {
            gap = nx - a[i];
            at0 = i;
        }
    }
    if gap > least { Some((a[(at0 + 1) % a.len()], tw - gap)) } else { None }
}

/// `cleanId(x)`: `[A-Za-z0-9_.-]{1,64}`.
pub fn clean_id_str(x: &str) -> Option<String> {
    let n = x.chars().count();
    ((1..=64).contains(&n) && x.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))).then(|| x.to_string())
}

/// `cleanName(x)`.
pub fn clean_name_str(x: &str) -> String {
    js::slice16(&crate::nurbs_doc::strip_controls(x), crate::nurbs_doc::CAPS.name)
}
