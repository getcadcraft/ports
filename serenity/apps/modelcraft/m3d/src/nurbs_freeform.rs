//! nurbs/freeform.js — cc-nurbs (0.12 KRN.1 phase 3): what a solid with FREE-FORM faces needs beside brep.js: its measures
//! (divergence theorem in each face's own (u, v), Green's theorem along the loops, Gauss–Legendre on every knot span and adaptive
//! Gauss–Legendre along every edge), the (u, v) of its edges on its faces (`UvOn`), the topology of a patch pushed along a vector
//! (`slab_brep`), a free-form face laid out on its own patch (`trim_for`) and `iso_edge`. Ported from
//! `modelcraft-v0.17.0/app/nurbs/freeform.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! `Refuse` carries its JS `vars` as text, as in `nurbs_ssi`.

use crate::js;
use crate::nurbs_analytic::{self as a, ACurve, ASurf, Recognised, Refuse, Spline, UvMap};
use crate::nurbs_basis::{KTOL, ders_basis_funs, distinct_knots, find_span};
use crate::nurbs_brep::{Brep, Edge, Face, Item, Rec};
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_ssi::{self as x, Ev, Near, Wrap};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Trim};

type P3 = [f64; 3];

/// A solid with fitted edges is called 'surface' only when every fitted edge is within this of both of its faces' surfaces (mm,
/// measured); beyond it the solid's numbers are 'approximate'. As `analytic::FIT_TOL`.
pub const SURFACE_TOL: f64 = 1e-6;
pub const QUAD_REL: f64 = 1e-13;
/// Along a FITTED edge a piece is accepted at this share.
pub const QUAD_REL_FITTED: f64 = 1e-12;
pub const INNER: usize = 8;
const TAU: f64 = 2.0 * std::f64::consts::PI;
const NF: usize = 5; // volume, area, three first moments

type F5 = [f64; NF];

fn sub(p: P3, q: P3) -> P3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn add(p: P3, q: P3) -> P3 {
    [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
}
fn dot(p: P3, q: P3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}
fn len(p: P3) -> f64 {
    js::hypot3(p[0], p[1], p[2])
}
fn dist(p: P3, q: P3) -> f64 {
    len(sub(p, q))
}
fn cross(p: P3, q: P3) -> P3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}
fn refuse<T>(why: &str, vars: Vec<(&str, String)>) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: vars.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })
}

/// Gauss–Legendre nodes and weights of order n (as the JS `gauss`).
pub fn gauss(n: usize) -> (Vec<f64>, Vec<f64>) {
    let (mut xs, mut ws) = (Vec::new(), Vec::new());
    for i in 0..n {
        let mut z = (std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut pp = 1.0;
        for _ in 0..100 {
            let (mut p1, mut p2) = (1.0, 0.0);
            for j in 0..n {
                let p3 = p2;
                p2 = p1;
                p1 = ((2.0 * j as f64 + 1.0) * z * p2 - j as f64 * p3) / (j as f64 + 1.0);
            }
            pp = n as f64 * (z * p1 - p2) / (z * z - 1.0);
            let dz = p1 / pp;
            z -= dz;
            if dz.abs() < 1e-16 {
                break;
            }
        }
        xs.push(z);
        ws.push(2.0 / ((1.0 - z * z) * pp * pp));
    }
    (xs, ws)
}

/// A record of an exact B-spline edge (a patch's own iso-curve: in closed form, on its faces to rounding).
pub fn iso_edge(curve: Curve) -> ACurve {
    let (lo, hi) = c::domain(&curve);
    let sc = js::max(1e-12, c::arc_length(&curve, None, None) / (hi - lo));
    ACurve::Bspline(Box::new(Spline { curve, dev: 0.0, sc, fitted: false }))
}

// ------------------------------------------------------------------------------------------------ the edge on a face

/// The point of an edge on a face's patch.
#[derive(Clone, Copy, Debug)]
pub struct UvPt {
    pub u: f64,
    pub v: f64,
    pub e: Ev,
    pub p: P3,
    pub d: P3,
    /// How far the foot is from the point (a table-based foot only; NaN where the exact map was used).
    pub off: f64,
}

#[allow(clippy::large_enum_variant)]
enum Mode {
    Exact(ASurf, UvMap),
    Table { t0: f64, t1: f64, tab: Vec<[f64; 2]> },
}

/// `uvOn(surface, c, [t0, t1])`: the edge's point on the patch as a function of the edge's parameter (continuous along the edge).
pub struct UvOn {
    w: Wrap,
    c: ACurve,
    mode: Mode,
}

pub fn uv_on(surface: &Surface, cv: &ACurve, t0: f64, t1: f64) -> UvOn {
    let w = x::wrap(surface);
    let g: Recognised = a::recognise(surface);
    if let (Some(rec), Some(map)) = (g.rec, g.map) {
        return UvOn { w, c: cv.clone(), mode: Mode::Exact(rec, map) };
    }
    // a table of feet along the edge, each from the one before; a point asked for starts from the nearest entry
    let n = 32usize;
    let mut tab = Vec::new();
    let mut prev: Option<Near> = None;
    let mut me = UvOn { w, c: cv.clone(), mode: Mode::Table { t0, t1, tab: Vec::new() } };
    for i in 0..=n {
        let t = t0 + (t1 - t0) * i as f64 / n as f64;
        let p = a::cpoint(cv, t);
        let mut r = match prev {
            None => {
                let (u, v, _, _) = s::closest_point(surface, p, None);
                x::nearest(&me.w, p, [u, v])
            }
            Some(q) => x::nearest(&me.w, p, [q.u, q.v]),
        };
        r = me.inside(p, r);
        prev = Some(r);
        tab.push([r.u, r.v]);
    }
    me.mode = Mode::Table { t0, t1, tab };
    me
}

impl UvOn {
    /// A search started on a pole (a side pinched to a point) cannot leave it: a poor foot is looked for again from inside the patch.
    fn inside(&self, p: P3, mut r: Near) -> Near {
        if !(r.d > 1e-7 * (1.0 + len(p))) {
            return r;
        }
        for kk in [0.5, 0.9, 0.1] {
            let q = x::nearest(&self.w, p, [r.u, self.w.dv.0 + kk * (self.w.dv.1 - self.w.dv.0)]);
            if q.d < r.d {
                r = q;
            }
        }
        r
    }
    pub fn at(&self, t: f64) -> UvPt {
        match &self.mode {
            Mode::Exact(rec, map) => {
                let p = a::cpoint(&self.c, t);
                let ch = a::chart(rec, p);
                let uv = a::chart_to_uv(map, rec, ch[0], ch[1]);
                let e = x::eval_at(&self.w, uv[0], uv[1]);
                UvPt { u: uv[0], v: uv[1], e, p, d: a::cderiv(&self.c, t), off: f64::NAN }
            }
            Mode::Table { t0, t1, tab } => {
                let n = (tab.len() - 1) as f64;
                let i = js::max(0.0, js::min(n, js::round((t - t0) / (t1 - t0) * n))) as usize;
                let p = a::cpoint(&self.c, t);
                let r0 = x::nearest(&self.w, p, tab[i]);
                let r = self.inside(p, r0);
                UvPt { u: r.u, v: r.v, e: r.e, p, d: a::cderiv(&self.c, t), off: r.d }
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ the patch's quadrature

struct Bas {
    k: usize,
    n: Vec<Vec<f64>>,
}

/// `patchQuad`: the inner integrals of the face integrands along the direction the patch is not closed in.
pub struct Quad {
    pub w: Wrap,
    pub along: char,
    s: Surface,
    gx: Vec<f64>,
    gw: Vec<f64>,
    spans: Vec<f64>,
    dom: (f64, f64),
    pi: usize,
    po: usize,
    ui: Vec<f64>,
    uo: Vec<f64>,
    ni: usize,
    no: usize,
    full: Vec<Vec<Bas>>,
}

fn bas(n: usize, p: usize, u: &[f64], xv: f64) -> Bas {
    let kk = find_span(n, p, xv, u);
    Bas { k: kk, n: ders_basis_funs(kk, xv, p, 1.min(p), u) }
}

pub fn patch_quad(sf: &Surface) -> Quad {
    let w = x::wrap(sf);
    let (gx, gw) = if sf.w.is_some() || sf.deg_u.max(sf.deg_v) > 4 { gauss(16) } else { gauss(8) };
    // the direction of the inner integral: one the patch is not closed in; of two open ones, the one with fewer knot spans
    let nsp = |kn: &[f64], p: usize| kn.len() as f64 - 2.0 * p as f64 - 1.0;
    let fewer_v = nsp(&sf.knots_v, sf.deg_v) < nsp(&sf.knots_u, sf.deg_u);
    let sz = s::size(sf);
    let pinched = |row: &[P3]| row.iter().all(|q| dist(*q, row[0]) <= 1e-9 * sz);
    let first_col: Vec<P3> = sf.cvs.iter().map(|r| r[0]).collect();
    let last_col: Vec<P3> = sf.cvs.iter().map(|r| r[r.len() - 1]).collect();
    let pole_u = pinched(&sf.cvs[0]) || pinched(&sf.cvs[sf.cvs.len() - 1]);
    let pole_v = pinched(&first_col) || pinched(&last_col);
    let open = !w.cu && !w.cv;
    let along = if w.cu && !w.cv {
        'v'
    } else if w.cv && !w.cu {
        'u'
    } else if open && pole_u && !pole_v {
        'v'
    } else if open && pole_v && !pole_u {
        'u'
    } else if fewer_v {
        'v'
    } else {
        'u'
    };
    let kn: Vec<f64> = distinct_knots(if along == 'u' { &sf.knots_u } else { &sf.knots_v }, KTOL).into_iter().map(|q| q.0).collect();
    let dom = if along == 'u' { w.du } else { w.dv };
    let spans: Vec<f64> = kn.into_iter().filter(|&q| q >= dom.0 - 1e-14 && q <= dom.1 + 1e-14).collect();
    let (pi, po) = if along == 'u' { (sf.deg_u, sf.deg_v) } else { (sf.deg_v, sf.deg_u) };
    let (ui, uo) = if along == 'u' { (sf.knots_u.clone(), sf.knots_v.clone()) } else { (sf.knots_v.clone(), sf.knots_u.clone()) };
    let (ni, no) = if along == 'u' { (sf.cvs.len() - 1, sf.cvs[0].len() - 1) } else { (sf.cvs[0].len() - 1, sf.cvs.len() - 1) };
    let mut full = Vec::new();
    for i in 0..spans.len().saturating_sub(1) {
        let h = (spans[i + 1] - spans[i]) / 2.0;
        let m = (spans[i] + spans[i + 1]) / 2.0;
        full.push(gx.iter().map(|g| bas(ni, pi, &ui, m + h * g)).collect());
    }
    Quad { w, along, s: sf.clone(), gx, gw, spans, dom, pi, po, ui, uo, ni, no, full }
}

impl Quad {
    /// f = (⅓ P·N, |N|, ½ P_k² N_k) at the point with these bases (bi along the inner direction, bo along the other).
    fn f_at(&self, bi: &Bas, bo: &Bas) -> F5 {
        let (mut xx, mut y, mut z, mut w) = (0.0, 0.0, 0.0, 0.0);
        let (mut xi, mut yi, mut zi, mut wi) = (0.0, 0.0, 0.0, 0.0);
        let (mut xo, mut yo, mut zo, mut wo) = (0.0, 0.0, 0.0, 0.0);
        let s = &self.s;
        for aa in 0..=self.pi {
            let a0 = bi.n[0][aa];
            let a1 = if self.pi > 0 { bi.n[1][aa] } else { 0.0 };
            let ia = bi.k - self.pi + aa;
            for b in 0..=self.po {
                let b0 = bo.n[0][b];
                let b1 = if self.po > 0 { bo.n[1][b] } else { 0.0 };
                let ob = bo.k - self.po + b;
                let (q, wt) = if self.along == 'u' {
                    (s.cvs[ia][ob], s.w.as_ref().map_or(1.0, |m| m[ia][ob]))
                } else {
                    (s.cvs[ob][ia], s.w.as_ref().map_or(1.0, |m| m[ob][ia]))
                };
                let f = a0 * b0 * wt;
                let fi = a1 * b0 * wt;
                let fo = a0 * b1 * wt;
                xx += f * q[0];
                y += f * q[1];
                z += f * q[2];
                w += f;
                xi += fi * q[0];
                yi += fi * q[1];
                zi += fi * q[2];
                wi += fi;
                xo += fo * q[0];
                yo += fo * q[1];
                zo += fo * q[2];
                wo += fo;
            }
        }
        let p = [xx / w, y / w, z / w];
        let di = [(xi - wi * p[0]) / w, (yi - wi * p[1]) / w, (zi - wi * p[2]) / w];
        let dd = [(xo - wo * p[0]) / w, (yo - wo * p[1]) / w, (zo - wo * p[2]) / w];
        let n = if self.along == 'u' { cross(di, dd) } else { cross(dd, di) }; // Su × Sv
        [dot(p, n) / 3.0, len(n), p[0] * p[0] * n[0] / 2.0, p[1] * p[1] * n[1] / 2.0, p[2] * p[2] * n[2] / 2.0]
    }
    fn piece(&self, a0: f64, b: f64, bo: &Bas, acc: &mut F5, i: usize) {
        let h = (b - a0) / 2.0;
        let m = (a0 + b) / 2.0;
        let whole = a0 == self.spans[i] && b == self.spans[i + 1];
        for g in 0..self.gx.len() {
            let f = if whole {
                self.f_at(&self.full[i][g], bo)
            } else {
                let bi = bas(self.ni, self.pi, &self.ui, m + h * self.gx[g]);
                self.f_at(&bi, bo)
            };
            for kk in 0..NF {
                acc[kk] += self.gw[g] * h * f[kk];
            }
        }
    }
    /// ∫ from ref (a knot; default: the start of the domain) to x of f along the inner direction, at `other`.
    pub fn inner(&self, xv: f64, other: f64, reference: Option<f64>) -> F5 {
        let rf = reference.unwrap_or(self.dom.0);
        let mut acc = [0.0; NF];
        let xi = if self.along == 'u' { x::in_domain(&self.w, xv, self.w.dv.0)[0] } else { x::in_domain(&self.w, self.w.du.0, xv)[1] };
        let oc =
            if self.along == 'u' { x::in_domain(&self.w, self.w.du.0, other)[1] } else { x::in_domain(&self.w, other, self.w.dv.0)[0] };
        let bo = bas(self.no, self.po, &self.uo, oc);
        let sp = &self.spans;
        if xi >= rf {
            let mut i = 0;
            while i + 1 < sp.len() && sp[i] < xi {
                if sp[i + 1] > rf {
                    self.piece(js::max(sp[i], rf), js::min(sp[i + 1], xi), &bo, &mut acc, i);
                }
                i += 1;
            }
        } else {
            let mut neg = [0.0; NF];
            let mut i = 0;
            while i + 1 < sp.len() && sp[i] < rf {
                if sp[i + 1] > xi {
                    self.piece(js::max(sp[i], xi), js::min(sp[i + 1], rf), &bo, &mut neg, i);
                }
                i += 1;
            }
            for kk in 0..NF {
                acc[kk] = -neg[kk];
            }
        }
        acc
    }
    /// The knot nearest x: where a loop's inner integrals may start from instead of the domain's start (an open patch only).
    pub fn ref_near(&self, xv: f64) -> f64 {
        if self.w.cu || self.w.cv {
            return self.dom.0;
        }
        self.spans.iter().skip(1).fold(self.spans[0], |b, &kk| if (kk - xv).abs() < (b - xv).abs() { kk } else { b })
    }
    /// The whole patch's integrals.
    pub fn whole(&self) -> F5 {
        let od = if self.along == 'u' { self.w.dv } else { self.w.du };
        let okn: Vec<f64> = distinct_knots(if self.along == 'u' { &self.s.knots_v } else { &self.s.knots_u }, KTOL)
            .into_iter()
            .map(|q| q.0)
            .filter(|&q| q >= od.0 - 1e-14 && q <= od.1 + 1e-14)
            .collect();
        let mut acc = [0.0; NF];
        for j in 0..okn.len().saturating_sub(1) {
            let h = (okn[j + 1] - okn[j]) / 2.0;
            let m = (okn[j] + okn[j + 1]) / 2.0;
            for i in 0..self.gx.len() {
                let row = self.inner(self.dom.1, m + h * self.gx[i], None);
                for kk in 0..NF {
                    acc[kk] += self.gw[i] * h * row[kk];
                }
            }
        }
        acc
    }
}

fn gl(f: &dyn Fn(f64) -> F5, g8: &(Vec<f64>, Vec<f64>), a0: f64, b: f64) -> F5 {
    let h = (b - a0) / 2.0;
    let m = (a0 + b) / 2.0;
    let mut acc = [0.0; NF];
    for i in 0..8 {
        let y = f(m + h * g8.0[i]);
        for kk in 0..NF {
            acc[kk] += g8.1[i] * h * y[kk];
        }
    }
    acc
}

/// Adaptive Gauss–Legendre (8 points) of a vector function on a … b: a piece is accepted when its two halves agree with it.
#[allow(clippy::too_many_arguments)]
fn adapt(f: &dyn Fn(f64) -> F5, g8: &(Vec<f64>, Vec<f64>), a0: f64, b: f64, whole: &F5, scale: &F5, depth: usize, rel: f64) -> F5 {
    let m = (a0 + b) / 2.0;
    let l = gl(f, g8, a0, m);
    let r = gl(f, g8, m, b);
    let mut ok = true;
    for kk in 0..NF {
        if (l[kk] + r[kk] - whole[kk]).abs() > rel * scale[kk] {
            ok = false;
        }
    }
    if ok || depth >= 14 {
        let mut o = [0.0; NF];
        for kk in 0..NF {
            o[kk] = l[kk] + r[kk];
        }
        return o;
    }
    let ll = adapt(f, g8, a0, m, &l, scale, depth + 1, rel);
    let rr = adapt(f, g8, m, b, &r, scale, depth + 1, rel);
    let mut o = [0.0; NF];
    for kk in 0..NF {
        o[kk] = ll[kk] + rr[kk];
    }
    o
}

/// Where an edge's curve is not smooth in its parameter, and pieces short enough for the quadrature to start from.
fn breaks(e: &Edge) -> Vec<f64> {
    let [t0, t1] = e.t;
    let mut out = vec![t0];
    match &e.c {
        ACurve::Bspline(q) => {
            let ks: Vec<f64> =
                distinct_knots(&q.curve.knots, KTOL).into_iter().map(|z| z.0).filter(|&z| z > t0 + 1e-12 && z < t1 - 1e-12).collect();
            let step = if !q.fitted { 1 } else { 1usize.max((ks.len() as f64 / 64.0).ceil() as usize) };
            let mut i = step - 1;
            while i < ks.len() {
                out.push(ks[i]);
                i += step;
            }
        }
        ACurve::Line { .. } => {}
        _ => {
            let n = 1usize.max(((t1 - t0) / (TAU / 16.0)).ceil() as usize);
            for i in 1..n {
                out.push(t0 + (t1 - t0) * i as f64 / n as f64);
            }
        }
    }
    out.push(t1);
    out
}

/// What [`measure`] returns.
#[derive(Clone, Debug)]
pub struct FfMeasure {
    pub volume: f64,
    pub area: f64,
    pub centroid: P3,
    pub face_area: Vec<f64>,
    pub fitted: usize,
    pub dev: f64,
    pub method: &'static str,
}

fn is_fitted(c: &ACurve) -> bool {
    matches!(c, ACurve::Bspline(q) if q.fitted)
}

/// `measure(brep, items)`: exact volume, area and centroid of a solid whose faces may be free-form and whose edges may be fitted;
/// `Err(Refuse measure)` when a face cannot be measured.
pub fn measure(brep: &Brep, items: &[Item]) -> Result<FfMeasure, Refuse> {
    let mut tot = [0.0; NF];
    let mut face_area = Vec::new();
    let mut fitted = 0usize;
    let mut dev = 0.0f64;
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); brep.edges.len()];
    for (kf, f) in brep.faces.iter().enumerate() {
        for l in &f.loops {
            for ce in l {
                let ei = crate::nurbs_brep::ce_edge(*ce);
                if let Some(u) = users.get_mut(ei) {
                    u.push(kf);
                }
            }
        }
    }
    for (i, e) in brep.edges.iter().enumerate() {
        if !is_fitted(&e.c) {
            continue;
        }
        fitted += 1;
        let mut seen: Vec<usize> = Vec::new();
        for &kf in &users[i] {
            if seen.contains(&kf) {
                continue;
            }
            seen.push(kf);
            let rec = &brep.surfaces[brep.faces[kf].s];
            let at = if matches!(rec, Rec::Nurbs) { Some(uv_on(&items[kf].surface, &e.c, e.t[0], e.t[1])) } else { None };
            for j in 0..33 {
                let t = e.t[0] + (e.t[1] - e.t[0]) * (j as f64 + 0.37) / 33.0;
                let d = match (&at, rec) {
                    (Some(u), _) => u.at(t).off,
                    (None, Rec::Analytic(r)) => a::sdist(r, a::cpoint(&e.c, t)),
                    _ => f64::NAN,
                };
                if d > dev {
                    dev = d;
                }
            }
        }
    }
    // the sizes the quadrature's acceptance is relative to
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for it in items {
        let (lo, hi) = s::bbox(&it.surface);
        for kk in 0..3 {
            bb[kk] = js::min(bb[kk], lo[kk]);
            bb[kk + 3] = js::max(bb[kk + 3], hi[kk]);
        }
    }
    let l = js::max(1e-9, js::hypot3(bb[3] - bb[0], bb[4] - bb[1], bb[5] - bb[2]));
    let r = bb.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.abs()));
    let r = js::max(r, l);
    let scale = [r * l * l, l * l, r * r * l * l, r * r * l * l, r * r * l * l];
    let g8 = gauss(8);
    for (kf, f) in brep.faces.iter().enumerate() {
        let q = patch_quad(&items[kf].surface);
        let mut raw = [0.0; NF];
        let rec = &brep.surfaces[f.s];
        // the topology's `out` is against the record's natural normal; the integrals here run in the patch's own (u, v)
        let mut po = f64::from(f.out);
        if let Rec::Analytic(rr) = rec {
            let w = &q.w;
            let e = x::eval_at(w, (w.du.0 + w.du.1) / 2.0, (w.dv.0 + w.dv.1) / 2.0);
            if dot(cross(e.su, e.sv), a::normal_at(rr, e.p)) < 0.0 {
                po = -po;
            }
        }
        for lp in &f.loops {
            let mut reference: Option<f64> = None;
            for &ce in lp {
                let e = &brep.edges[crate::nurbs_brep::ce_edge(ce)];
                let sg = if ce > 0 { 1.0 } else { -1.0 };
                let at = uv_on(&items[kf].surface, &e.c, e.t[0], e.t[1]);
                if reference.is_none() {
                    let q0 = at.at((e.t[0] + e.t[1]) / 2.0);
                    reference = Some(q.ref_near(if q.along == 'u' { q0.u } else { q0.v }));
                }
                let rf = reference;
                let fun = |tt: f64| -> F5 {
                    let p = at.at(tt);
                    let ee = p.e;
                    let (aa, b, c2) = (dot(ee.su, ee.su), dot(ee.su, ee.sv), dot(ee.sv, ee.sv));
                    let (g1, g2) = (dot(p.d, ee.su), dot(p.d, ee.sv));
                    let det = aa * c2 - b * b;
                    if !(det.abs() > 1e-300) {
                        return [0.0; NF]; // a pole
                    }
                    let du = (g1 * c2 - g2 * b) / det;
                    let dv = (aa * g2 - b * g1) / det;
                    if q.along == 'u' {
                        if dv.abs() < 1e-300 {
                            return [0.0; NF];
                        }
                        let u = q.inner(p.u, p.v, rf);
                        u.map(|z| z * dv)
                    } else {
                        if du.abs() < 1e-300 {
                            return [0.0; NF];
                        }
                        let v = q.inner(p.v, p.u, rf);
                        v.map(|z| -z * du)
                    }
                };
                let br = breaks(e);
                let rel = if is_fitted(&e.c) { QUAD_REL_FITTED } else { QUAD_REL };
                for i in 0..br.len() - 1 {
                    let w0 = gl(&fun, &g8, br[i], br[i + 1]);
                    let part = adapt(&fun, &g8, br[i], br[i + 1], &w0, &scale, 0, rel);
                    for j in 0..NF {
                        raw[j] += sg * part[j];
                    }
                }
            }
        }
        // ∬_R f = out · (∮ over the loops as the topology runs them); a negative area: the loops bound the complement on this patch
        let mut reg = raw.map(|z| z * po);
        if f.loops.is_empty() || reg[1] < -1e-9 * l * l {
            let w = q.whole();
            for j in 0..NF {
                reg[j] += w[j];
            }
            if reg[1] < -1e-9 * l * l {
                return refuse("measure", vec![("face", kf.to_string())]);
            }
        }
        face_area.push(reg[1]);
        tot[0] += po * reg[0];
        tot[1] += reg[1];
        for j in 2..NF {
            tot[j] += po * reg[j];
        }
    }
    if !(tot[0] > 0.0) || !tot.iter().all(|z| z.is_finite()) {
        return refuse("measure", vec![("volume", js::num_str(tot[0]))]);
    }
    let method = if fitted == 0 {
        "exact"
    } else if dev <= SURFACE_TOL {
        "surface"
    } else {
        "approximate"
    };
    Ok(FfMeasure {
        volume: tot[0],
        area: tot[1],
        centroid: [tot[2] / tot[0], tot[3] / tot[0], tot[4] / tot[0]],
        face_area,
        fitted,
        dev,
        method,
    })
}

// ------------------------------------------------------------------------------------------------ a face on its own patch

fn near_t(xv: f64, reference: f64, per: f64) -> f64 {
    if per != 0.0 { xv + per * js::round((reference - xv) / per) } else { xv }
}

/// One directed edge of a face's loop: its curve record, its parameter range and whether the loop runs it forward.
#[derive(Clone, Debug)]
pub struct LoopEdge {
    pub c: ACurve,
    pub t: [f64; 2],
    pub fwd: bool,
}

struct Ring {
    pts: Vec<[f64; 2]>,
    end: [f64; 2],
    wind: [i64; 2],
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let mut aa = 0.0;
    for i in 0..r.len() {
        let p = r[i];
        let q = r[(i + 1) % r.len()];
        aa += p[0] * q[1] - q[0] * p[1];
    }
    aa / 2.0
}

/// `trimFor(surface, loops, sign, tol)`: a free-form face laid out on its own patch, as `(surface, trim)` (`trim` None for the
/// whole patch). `sign`: 1 when the face's region is on the LEFT of its loops in (u, v). Refuses `seam` and `face_shape`.
pub fn trim_for(surface: &Surface, loops: &[Vec<LoopEdge>], sign: f64, tol: f64) -> Result<(Surface, Option<Trim>), Refuse> {
    let w = x::wrap(surface);
    let tu = if w.cu { w.du.1 - w.du.0 } else { 0.0 };
    let tv = if w.cv { w.dv.1 - w.dv.0 } else { 0.0 };
    let eu = 1e-6 * (w.du.1 - w.du.0);
    let ev = 1e-6 * (w.dv.1 - w.dv.0);
    let pt_at = |p: [f64; 2]| {
        let q = x::in_domain(&w, p[0], p[1]);
        x::eval_at(&w, q[0], q[1]).p
    };
    // Two places far apart in (u, v) that are one point in space: a side of the patch pinched to a pole. The loop keeps both.
    let across_pole = |p: [f64; 2], q: [f64; 2]| {
        (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > 100.0 * (eu + ev) && tu == 0.0 && tv == 0.0 && dist(pt_at(p), pt_at(q)) < tol / 8.0
    };
    let pole = |vv: f64| {
        tu == 0.0
            && tv == 0.0
            && dist(x::eval_at(&w, w.du.0, vv).p, x::eval_at(&w, w.du.1, vv).p) < tol / 8.0
            && dist(x::eval_at(&w, (w.du.0 + w.du.1) / 2.0, vv).p, x::eval_at(&w, w.du.0, vv).p) < tol / 8.0
    };
    let mut rings: Vec<Ring> = Vec::new();
    for l in loops {
        let mut ring: Vec<[f64; 2]> = Vec::new();
        let mut reference: Option<[f64; 2]> = None;
        for sg in l {
            let mut ts = crate::nurbs_brep::sample_params(&Edge { c: sg.c.clone(), t: sg.t, v: [0, 0] }, tol);
            let foot = uv_on(surface, &sg.c, sg.t[0], sg.t[1]);
            let at = |t: f64| -> UvPt {
                let q = foot.at(t);
                if !pole(q.v) {
                    return q;
                }
                let mid = (sg.t[0] + sg.t[1]) / 2.0;
                UvPt { u: foot.at(t + (mid - t) * 1e-3).u, ..q }
            };
            for _round in 0..10 {
                let mut more = Vec::new();
                for i in 0..ts.len().saturating_sub(1) {
                    let (pa, pb) = (at(ts[i]), at(ts[i + 1]));
                    let tm = (ts[i] + ts[i + 1]) / 2.0;
                    let um = [(pa.u + near_t(pb.u, pa.u, tu)) / 2.0, (pa.v + near_t(pb.v, pa.v, tv)) / 2.0];
                    if dist(x::eval_at(&w, um[0], um[1]).p, a::cpoint(&sg.c, tm)) > tol / 8.0 {
                        more.push(tm);
                    }
                }
                if more.is_empty() || ts.len() + more.len() > t::MAX_LOOP_POINTS / 2 {
                    break;
                }
                ts.extend(more);
                ts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            }
            if !sg.fwd {
                ts.reverse();
            }
            for i in 0..ts.len() {
                let q = at(ts[i]);
                let uv = match reference {
                    Some(r) => [near_t(q.u, r[0], tu), near_t(q.v, r[1], tv)],
                    None => [q.u, q.v],
                };
                if i == 0
                    && let Some(r) = reference
                    && across_pole(r, uv)
                {
                    ring.push(r);
                }
                if i < ts.len() - 1 {
                    ring.push(uv);
                }
                reference = Some(uv);
            }
        }
        let end = reference.unwrap_or([0.0, 0.0]);
        if !ring.is_empty() && across_pole(end, ring[0]) {
            ring.push(end);
        }
        // samples crowded into a pole land on one (u, v): once is enough
        let same = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() <= eu && (p[1] - q[1]).abs() <= ev;
        let mut i = ring.len();
        while i > 1 {
            i -= 1;
            if same(ring[i], ring[i - 1]) && pole(ring[i][1]) {
                ring.remove(i);
            }
        }
        let first = ring.first().copied().unwrap_or([0.0, 0.0]);
        let wind = [
            if tu != 0.0 { js::round((end[0] - first[0]) / tu) as i64 } else { 0 },
            if tv != 0.0 { js::round((end[1] - first[1]) / tv) as i64 } else { 0 },
        ];
        rings.push(Ring { pts: ring, end, wind });
    }
    let closed_ones: Vec<&Ring> = rings.iter().filter(|r| r.wind[0] == 0 && r.wind[1] == 0).collect();
    let round: Vec<&Ring> = rings.iter().filter(|r| r.wind[0] != 0 || r.wind[1] != 0).collect();
    let holes: Vec<Vec<[f64; 2]>> = closed_ones.iter().filter(|r| ring_area(&r.pts) * sign <= 0.0).map(|r| r.pts.clone()).collect();
    let outers: Vec<&&Ring> = closed_ones.iter().filter(|r| ring_area(&r.pts) * sign > 0.0).collect();
    let outer: Vec<[f64; 2]>;
    if !round.is_empty() {
        // the band between two loops that each go once round the closed direction, opposite ways, both starting on the patch's seam
        let kk = if round[0].wind[0] != 0 { 0 } else { 1 };
        let (dom, e, per) = if kk == 1 { (w.dv, ev, tv) } else { (w.du, eu, tu) };
        if round.len() != 2
            || !outers.is_empty()
            || round.iter().any(|r| r.wind[kk].abs() != 1 || r.wind[1 - kk] != 0)
            || round[0].wind[kk] == round[1].wind[kk]
        {
            return refuse("seam", vec![("loops", round.len().to_string())]);
        }
        let chain = |r: &Ring| -> Result<Vec<[f64; 2]>, Refuse> {
            let mut pts = r.pts.clone();
            pts.push(r.end);
            let base = js::min(pts[0][kk], pts[pts.len() - 1][kk]);
            let sh = dom.0 - base;
            if (sh - per * js::round(sh / per)).abs() > 1e3 * e {
                return refuse("seam", vec![("at", "start".to_string())]);
            }
            Ok(pts
                .iter()
                .map(|q| {
                    let mut o = *q;
                    o[kk] = js::min(dom.1, js::max(dom.0, q[kk] + per * js::round(sh / per)));
                    o
                })
                .collect())
        };
        let mut o = chain(round[0])?;
        o.extend(chain(round[1])?);
        outer = o;
    } else {
        if outers.len() != 1 {
            return refuse("face_shape", vec![("outer", outers.len().to_string())]);
        }
        outer = outers[0].pts.clone();
    }
    let clamp_uv = |r: &[[f64; 2]]| -> Vec<[f64; 2]> { r.iter().map(|q| x::in_domain(&w, q[0], q[1])).collect() };
    let outer_final = if round.is_empty() { clamp_uv(&outer) } else { outer };
    let hs: Vec<Vec<[f64; 2]>> = holes.iter().map(|h| clamp_uv(h)).collect();
    let mut trim = match t::clean_trim(Some(&outer_final), Some(&hs), surface) {
        Ok(tr) => tr,
        Err(_) => return refuse("face_shape", vec![]),
    };
    if let Some(tr) = &trim
        && let Some(o) = &tr.outer
        && tr.holes.is_empty()
        && t::whole_patch(surface, o)
    {
        trim = None;
    }
    Ok((surface.clone(), trim))
}

/// The record of a face's surface as the topology keeps it: its analytic record when it is recognised with its map, else free-form.
pub fn rec_of(surface: &Surface) -> Rec {
    let g = a::recognise(surface);
    match (g.rec, g.map) {
        (Some(r), Some(_)) => Rec::Analytic(r),
        _ => Rec::Nurbs,
    }
}

/// `slabBrep(surface, vector)`: the solid between a patch and its copy moved by the vector (both patches, four side faces, the
/// patch's iso-curves as EXACT B-spline edges and four lines), with its six surfaces.
pub fn slab_brep(sf: &Surface, vector: P3) -> Result<(Brep, Vec<Surface>), &'static str> {
    let d = vector;
    let h = len(d);
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mv = |p: P3| add(p, d);
    let top = Surface { cvs: sf.cvs.iter().map(|r| r.iter().map(|p| mv(*p)).collect()).collect(), ..sf.clone() };
    let mid = s::derivs(sf, (ua + ub) / 2.0, (va + vb) / 2.0, 1);
    let sgn: i32 = if dot(cross(mid[1][0], mid[0][1]), d) > 0.0 { 1 } else { -1 };
    let names = ["v0", "u1", "v1", "u0"];
    let mut cur = Vec::new();
    for n in names {
        cur.push(s::edge_curve(sf, n)?);
    }
    let cur_t: Vec<Curve> = cur.iter().map(|cv| Curve { cvs: cv.cvs.iter().map(|p| mv(*p)).collect(), ..cv.clone() }).collect();
    let corner: Vec<P3> = [[ua, va], [ub, va], [ub, vb], [ua, vb]].iter().map(|q| s::point(sf, q[0], q[1])).collect();
    let mut vertices = corner.clone();
    vertices.extend(corner.iter().map(|p| mv(*p)));
    let ends: [[usize; 2]; 4] = [[0, 1], [1, 2], [3, 2], [0, 3]];
    let mut edges: Vec<Edge> = Vec::new();
    for (i, cv) in cur.iter().enumerate() {
        let (t0, t1) = c::domain(cv);
        edges.push(Edge { c: iso_edge(cv.clone()), t: [t0, t1], v: ends[i] });
    }
    for (i, cv) in cur_t.iter().enumerate() {
        let (t0, t1) = c::domain(cv);
        edges.push(Edge { c: iso_edge(cv.clone()), t: [t0, t1], v: [ends[i][0] + 4, ends[i][1] + 4] });
    }
    for (i, p) in corner.iter().enumerate() {
        edges.push(Edge { c: a::line(*p, d), t: [0.0, h], v: [i, i + 4] });
    }
    let e_ = |i: usize| (i + 1) as i64;
    let et = |i: usize| (i + 5) as i64;
    let vl = |i: usize| (i + 9) as i64;
    let nat = |f: &dyn Fn(usize) -> i64| vec![f(0), f(1), -f(2), -f(3)];
    let rev = |l: &[i64]| -> Vec<i64> { l.iter().rev().map(|z| -z).collect() };
    let sides: Vec<Surface> = cur.iter().map(|cv| k::extrude(cv, d)).collect();
    let mut surfaces = vec![sf.clone(), top];
    surfaces.extend(sides);
    let side_loop = |i: usize| vec![e_(i), vl(ends[i][1]), -et(i), -vl(ends[i][0])];
    // the bottom patch looks away from the vector when its natural normal is on the vector's side
    let bottom = if sgn > 0 { rev(&nat(&e_)) } else { nat(&e_) };
    let top_loop = if sgn > 0 { nat(&et) } else { rev(&nat(&et)) };
    let mut faces = vec![Face { s: 0, out: -sgn, loops: vec![bottom.clone()] }, Face { s: 1, out: sgn, loops: vec![top_loop] }];
    for i in 0..4 {
        // each bottom curve is used once each way: the side takes the way the bottom patch does not
        let used_fwd = bottom.contains(&e_(i));
        let natural = !used_fwd;
        let sl = side_loop(i);
        faces.push(Face { s: 2 + i, out: if natural { 1 } else { -1 }, loops: vec![if natural { sl } else { rev(&sl) }] });
    }
    let recs: Vec<Rec> = surfaces.iter().map(rec_of).collect();
    Ok((Brep { surfaces: recs, vertices, edges, faces, sig: None, tol: None }, surfaces))
}
