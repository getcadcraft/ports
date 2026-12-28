//! nurbs/brep.js — cc-nurbs (0.12 KRN.1 phase 1): the EXACT TOPOLOGY of a solid. Faces → loops → co-edges → edges →
//! vertices, every edge one exact curve (a line, circle or ellipse of `nurbs_analytic`) used by exactly two co-edges, once
//! each way. Ported from `modelcraft-v0.17.0/app/nurbs/brep.js` (shipped unchanged by ModelCraft and PartCraft): `check`,
//! `winding`, the exact `measure` (divergence theorem, adaptive Gauss–Legendre along the exact edges, torus tube faces
//! included), `sample_params`, `to_faces` (exact NURBS patches and polygon trims from the shared edges), `pcurve`, the
//! primitives' topology (`box_brep`, `cylinder_brep`, `cone_brep`, `torus_brep`, `sphere_brep`), `exact_edge`,
//! `from_shell`, `split_loops`, `not_analytic`, the fingerprints (`sig_of`, `with_sig`) and the untrusted-input check
//! `clean_brep`.
//!
//! The JS "brep" is plain JSON; here it is [`Brep`] (surfaces are [`Rec`]: an analytic record or the JS
//! `{ kind: 'nurbs' }` marker), and a face item is [`Item`] (`{ surface, trim }`). `A.Refuse` is
//! [`Refuse`] in the `Err` of a `Result`. `clean_brep` takes the untrusted JSON as a `serde_json::Value`, as the JS takes
//! the parsed file.

use std::collections::HashMap;

use serde_json::Value;

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_analytic::{self as a, ACurve, ASurf, Refuse, SsOut, SsiMode, SurfKind};
use crate::nurbs_curve::{self as cu, Curve};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Trim};

pub type V3 = [f64; 3];

/// Untrusted topology must agree with the faces within this share of the solid's size.
pub const VALID_REL: f64 = 1e-7;
pub const MAX_VERTICES: usize = 2_000_000;
pub const MAX_EDGES: usize = 3_000_000;
pub const MAX_FACE_LOOPS: usize = 100_000;
const TAU: f64 = 2.0 * core::f64::consts::PI;
const PI: f64 = core::f64::consts::PI;
/// Quadrature tolerance (a share of ∫|f|).
pub const QUAD_REL: f64 = 1e-14;
/// An ssi edge's derivative loses digits beside its turning points; a fitted edge is only as good as its fit.
pub const QUAD_REL_SSI: f64 = 1e-11;

// ------------------------------------------------------------------------------------------------ the data

/// A face's surface record: an analytic one, or the JS `{ kind: 'nurbs' }` (the item's own surface is its geometry).
#[derive(Clone, Debug, PartialEq)]
pub enum Rec {
    Nurbs,
    Analytic(ASurf),
}

impl Rec {
    /// The JS `kind` string.
    pub fn kind(&self) -> &'static str {
        match self {
            Rec::Nurbs => "nurbs",
            Rec::Analytic(r) => r.kind.name(),
        }
    }
    pub fn analytic(&self) -> Option<&ASurf> {
        match self {
            Rec::Analytic(r) => Some(r),
            Rec::Nurbs => None,
        }
    }
}

/// `{ c: curve record, t: [t0, t1], v: [start vertex, end vertex] }`.
#[derive(Clone, Debug)]
pub struct Edge {
    pub c: ACurve,
    pub t: [f64; 2],
    pub v: [usize; 2],
}

/// `{ s: surface index, out: 1 | −1, loops: [[co-edge]] }`; a co-edge is ±(edge index + 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub s: usize,
    pub out: i32,
    pub loops: Vec<Vec<i64>>,
}

/// The topology of a solid (`doc.solids[i].brep`).
#[derive(Clone, Debug)]
pub struct Brep {
    pub surfaces: Vec<Rec>,
    pub vertices: Vec<V3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// One fingerprint per face (`sig_of`), `None` until `with_sig`.
    pub sig: Option<Vec<i64>>,
    /// The chord tolerance the faces' polygon trims were sampled at.
    pub tol: Option<f64>,
}

/// A solid's surface item: `{ surface, trim }`.
#[derive(Clone, Debug)]
pub struct Item {
    pub surface: Surface,
    pub trim: Option<Trim>,
}

pub fn ce_edge(ce: i64) -> usize {
    (ce.unsigned_abs() as usize).wrapping_sub(1)
}
pub fn ce_fwd(ce: i64) -> bool {
    ce > 0
}

fn add(p: V3, q: V3) -> V3 {
    [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
}
fn sub(p: V3, q: V3) -> V3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn mul(p: V3, k: f64) -> V3 {
    [p[0] * k, p[1] * k, p[2] * k]
}
fn dot(p: V3, q: V3) -> f64 {
    let mut t = 0.0;
    t += p[0] * q[0];
    t += p[1] * q[1];
    t += p[2] * q[2];
    t
}
fn len(p: V3) -> f64 {
    dot(p, p).sqrt()
}
fn dist(p: V3, q: V3) -> f64 {
    let mut t = 0.0;
    for i in 0..3 {
        let d = p[i] - q[i];
        t += d * d;
    }
    t.sqrt()
}
fn cross(p: V3, q: V3) -> V3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}
fn norm(p: V3) -> V3 {
    let l = len(p);
    if l > 1e-300 { mul(p, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(p: V3, q: V3, k: f64) -> V3 {
    [p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k, p[2] + (q[2] - p[2]) * k]
}
fn perp(p: V3) -> V3 {
    crate::nurbs_vec::perp(p)
}

fn wrap_pi(x: f64) -> f64 {
    x - TAU * js::round(x / TAU)
}
fn shoelace(l: &[[f64; 2]]) -> f64 {
    t::shoelace(l)
}

fn refuse<T>(why: &str) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: Vec::new() })
}
fn refuse_at<T>(why: &str, at: &str) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: vec![("at".to_string(), at.to_string())] })
}

fn edge_of(brep: &Brep, ce: i64) -> Option<&Edge> {
    brep.edges.get(ce_edge(ce))
}

fn surf_of(brep: &Brep, face: &Face) -> Result<ASurf, Refuse> {
    surf_in(&brep.surfaces, face)
}

fn surf_in(surfaces: &[Rec], face: &Face) -> Result<ASurf, Refuse> {
    match surfaces.get(face.s) {
        Some(Rec::Analytic(r)) => Ok(*r),
        _ => refuse("surface_other"),
    }
}

/// `bboxOf(brep)`: (lo, hi, size).
pub fn bbox_of(brep: &Brep) -> (V3, V3, f64) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut put = |p: V3| {
        for k in 0..3 {
            if p[k] < lo[k] {
                lo[k] = p[k];
            }
            if p[k] > hi[k] {
                hi[k] = p[k];
            }
        }
    };
    for p in &brep.vertices {
        put(*p);
    }
    for e in &brep.edges {
        let b = a::cbox(&e.c, e.t[0], e.t[1]);
        put([b[0], b[1], b[2]]);
        put([b[3], b[4], b[5]]);
    }
    // a face reaches no further than its edges, but for a sphere (taken whole) and a cone's apex (taken in always)
    for f in &brep.faces {
        if let Some(Rec::Analytic(r)) = brep.surfaces.get(f.s) {
            if r.kind == SurfKind::Sphere || r.kind == SurfKind::Torus {
                let rr = if r.kind == SurfKind::Torus { r.big_r + r.r } else { r.r };
                put([r.o[0] - rr, r.o[1] - rr, r.o[2] - rr]);
                put([r.o[0] + rr, r.o[1] + rr, r.o[2] + rr]);
            } else if r.kind == SurfKind::Cone {
                put(r.o);
            }
        }
    }
    (lo, hi, js::max(1e-9, dist(lo, hi)))
}

// ------------------------------------------------------------------------------------------------ checks

/// The result of [`check`].
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub v: usize,
    pub e: usize,
    pub f: usize,
    pub l: usize,
    pub shells: usize,
    pub genus: f64,
    pub euler: i64,
    pub bad_edges: usize,
    pub open_loops: usize,
}

/// `check(brep)`: every edge used once each way; Euler–Poincaré V − E + F − (L − F) = 2 (shells − genus).
pub fn check(brep: &Brep) -> Check {
    let ne = brep.edges.len();
    let mut used = vec![0i32; ne * 2];
    let mut l_count = 0usize;
    let mut open_loops = 0usize;
    let mut bad_ref = 0usize;
    let mut parent: Vec<usize> = (0..brep.faces.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut face_of: Vec<i64> = vec![-1; ne];
    for (fi, f) in brep.faces.iter().enumerate() {
        for lp in &f.loops {
            l_count += 1;
            for (k, &ce) in lp.iter().enumerate() {
                let nx = lp[(k + 1) % lp.len()];
                let (Some(ed), Some(en)) = (edge_of(brep, ce), edge_of(brep, nx)) else {
                    bad_ref += 1;
                    continue;
                };
                let e = ce_edge(ce);
                used[e * 2 + usize::from(!ce_fwd(ce))] += 1;
                let a_end = if ce_fwd(ce) { ed.v[1] } else { ed.v[0] };
                let b_start = if ce_fwd(nx) { en.v[0] } else { en.v[1] };
                if a_end != b_start {
                    open_loops += 1;
                }
                if face_of[e] < 0 {
                    face_of[e] = fi as i64;
                } else {
                    let ra = find(&mut parent, fi);
                    let rb = find(&mut parent, face_of[e] as usize);
                    parent[ra] = rb;
                }
            }
        }
    }
    let mut bad_edges = bad_ref;
    for e in 0..ne {
        if used[e * 2] != 1 || used[e * 2 + 1] != 1 {
            bad_edges += 1;
        }
    }
    let shells = {
        let mut roots = std::collections::HashSet::new();
        for i in 0..brep.faces.len() {
            roots.insert(find(&mut parent, i));
        }
        roots.len()
    };
    let (nf, nv) = (brep.faces.len(), brep.vertices.len());
    // a torus's face that no loop cuts round the tube or round the axis still carries the torus's handle
    let mut handles = 0i64;
    for f in &brep.faces {
        if let Some(Rec::Analytic(r)) = brep.surfaces.get(f.s) {
            if r.kind == SurfKind::Torus && f.loops.iter().all(|lp| winding(brep, r, lp) == [0, 0]) {
                handles += 1;
            }
        }
    }
    let euler = nv as i64 - ne as i64 + nf as i64 - (l_count as i64 - nf as i64) - 2 * handles;
    let genus = shells as f64 - euler as f64 / 2.0;
    let int_ok = genus.is_finite() && genus == genus.trunc();
    Check {
        ok: bad_edges == 0 && open_loops == 0 && nf > 0 && int_ok && genus >= 0.0,
        v: nv,
        e: ne,
        f: nf,
        l: l_count,
        shells,
        genus,
        euler,
        bad_edges,
        open_loops,
    }
}

/// `winding(brep, rec, loop)`: how often a loop on a turned surface goes round the axis (θ) and, on a torus, round the
/// tube (φ): `[Wθ, Wφ]`.
pub fn winding(brep: &Brep, rec: &ASurf, lp: &[i64]) -> [i64; 2] {
    let mut aa = 0.0;
    let mut bb = 0.0;
    for &ce in lp {
        let Some(e) = edge_of(brep, ce) else { continue };
        let n = if matches!(e.c, ACurve::Line { .. }) { 4 } else { 8.max(((e.t[1] - e.t[0]) / (PI / 12.0)).ceil() as i64) };
        let sg = if ce_fwd(ce) { 1.0 } else { -1.0 };
        let mut prev = a::chart(rec, a::cpoint(&e.c, e.t[0]));
        for i in 1..=n {
            let q = a::chart(rec, a::cpoint(&e.c, e.t[0] + (e.t[1] - e.t[0]) * i as f64 / n as f64));
            aa += sg * wrap_pi(q[0] - prev[0]);
            bb += sg * wrap_pi(q[1] - prev[1]);
            prev = q;
        }
    }
    [js::round(aa / TAU) as i64, if rec.kind == SurfKind::Torus { js::round(bb / TAU) as i64 } else { 0 }]
}

/// `torusCut(rec, pts)`: where a torus face's chart is cut in φ: the middle of the widest gap between its loops' points
/// (pc = that − π). → (pc, clear).
fn torus_cut(rec: &ASurf, pts: &[V3]) -> (f64, f64) {
    if pts.is_empty() {
        return (rec.pc, PI);
    }
    let r0 = ASurf { pc: 0.0, ..*rec };
    let mut ph: Vec<f64> = pts
        .iter()
        .map(|p| {
            let x = a::chart(&r0, *p)[1];
            x - TAU * (x / TAU).floor()
        })
        .collect();
    ph.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    let (mut best, mut cut) = (-1.0, 0.0);
    for i in 0..ph.len() {
        let nx = if i + 1 < ph.len() { ph[i + 1] } else { ph[0] + TAU };
        let gap = nx - ph[i];
        if gap > best {
            best = gap;
            cut = ph[i] + gap / 2.0;
        }
    }
    (cut - PI, best / 2.0)
}

// ------------------------------------------------------------------------------------------------ exact measures

const GX: [f64; 4] = [0.1834346424956498, 0.525532409916329, 0.7966664774136267, 0.9602898564975363];
const GW: [f64; 4] = [0.362683783378362, 0.3137066458778873, 0.2223810344533745, 0.1012285362903763];

type Form<'a> = &'a dyn Fn(f64, &mut [f64; 8]);

fn gl8(f: Form, lo: f64, hi: f64, n: usize) -> Vec<f64> {
    let m = (lo + hi) / 2.0;
    let h = (hi - lo) / 2.0;
    let mut out = vec![0.0; n + 1];
    let mut y = [0.0; 8];
    for i in 0..4 {
        let mut sg = -1.0;
        while sg <= 1.0 {
            f(m + sg * h * GX[i], &mut y);
            let w = GW[i] * h;
            for k in 0..n {
                out[k] += w * y[k];
                out[n] += (w * y[k]).abs();
            }
            sg += 2.0;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn adapt(f: Form, lo: f64, hi: f64, whole: &[f64], n: usize, depth: usize, acc: &mut [f64], rel: f64) {
    let m = (lo + hi) / 2.0;
    let l = gl8(f, lo, m, n);
    let r = gl8(f, m, hi, n);
    let mut err = 0.0f64;
    for k in 0..n {
        err = js::max(err, (l[k] + r[k] - whole[k]).abs());
    }
    if depth >= 12 || err <= rel * (l[n] + r[n]) + 1e-300 {
        for k in 0..n {
            acc[k] += l[k] + r[k];
        }
        return;
    }
    adapt(f, lo, m, &l, n, depth + 1, acc, rel);
    adapt(f, m, hi, &r, n, depth + 1, acc, rel);
}

fn integrate(f: Form, lo: f64, hi: f64, n: usize, pieces: usize, acc: &mut [f64], rel: f64) {
    for i in 0..pieces {
        let x0 = lo + (hi - lo) * i as f64 / pieces as f64;
        let x1 = lo + (hi - lo) * (i + 1) as f64 / pieces as f64;
        let w = gl8(f, x0, x1, n);
        adapt(f, x0, x1, &w, n, 0, acc, rel);
    }
}

fn poles() -> Vec<V3> {
    let mut out = Vec::new();
    for x in [-1.0, 0.0, 1.0] {
        for y in [-1.0, 0.0, 1.0] {
            for z in [-1.0, 0.0, 1.0] {
                if x != 0.0 || y != 0.0 || z != 0.0 {
                    out.push(norm([x, y, z]));
                }
            }
        }
    }
    out
}

/// `clearPole(rec, pts, prefer)`: a pole direction for a sphere's face that stays as far as it can from the face's
/// edges. → (z, clear, z is `prefer` itself).
fn clear_pole(rec: &ASurf, pts: &[V3], prefer: V3) -> (V3, f64, bool) {
    let mut cands = vec![prefer];
    for q in poles() {
        cands.push(add(add(mul(rec.x, q[0]), mul(rec.y, q[1])), mul(rec.z, q[2])));
    }
    let (mut best, mut bd, mut best_i) = (prefer, -1.0, 0usize);
    for (i, z) in cands.iter().enumerate() {
        let mut d = f64::INFINITY;
        for p in pts {
            let c = dot(sub(*p, rec.o), *z).abs() / rec.r;
            d = js::min(d, libm::acos(js::min(1.0, c)));
        }
        if i == 0 && d > 0.35 {
            return (*z, d, true);
        }
        if d > bd {
            bd = d;
            best = *z;
            best_i = i;
        }
    }
    (best, bd, best_i == 0)
}

/// `measurable(brep)`: can the solid be measured exactly: every face analytic.
pub fn measurable(brep: &Brep) -> bool {
    brep.surfaces.iter().all(|r| !matches!(r, Rec::Nurbs))
}

/// The result of [`measure`].
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub volume: f64,
    pub area: f64,
    pub centroid: V3,
    pub face_area: Vec<f64>,
}

struct FormCtx {
    r: ASurf,
    c0: V3,
    d: V3,
    z: V3,
    ca: f64,
    sa: f64,
    pc: f64,
    tube: bool,
    full: bool,
}

/// One point of an edge: [½ Q × dP (3), the area form, the moment form (3), a torus's volume form].
fn form_eval(cx: &FormCtx, c: &ACurve, t: f64, y: &mut [f64; 8]) {
    let r = &cx.r;
    let (pp, tt): (V3, V3) = match c {
        ACurve::Line { p, d } => ([p[0] + t * d[0], p[1] + t * d[1], p[2] + t * d[2]], *d),
        ACurve::Circle { c: cc, x, y: yy, a: ra, b: rb } | ACurve::Ellipse { c: cc, x, y: yy, a: ra, b: rb } => {
            let ca = ra * t.jcos();
            let sb = rb * t.jsin();
            let sa = -ra * t.jsin();
            let cb = rb * t.jcos();
            (
                [cc[0] + ca * x[0] + sb * yy[0], cc[1] + ca * x[1] + sb * yy[1], cc[2] + ca * x[2] + sb * yy[2]],
                [sa * x[0] + cb * yy[0], sa * x[1] + cb * yy[1], sa * x[2] + cb * yy[2]],
            )
        }
        _ => (a::cpoint(c, t), a::cderiv(c, t)),
    };
    let (p0, p1, p2) = (pp[0], pp[1], pp[2]);
    let (t0, t1, t2) = (tt[0], tt[1], tt[2]);
    let (q0, q1, q2) = (p0 - cx.c0[0], p1 - cx.c0[1], p2 - cx.c0[2]);
    let (o0, o1, o2) = (p0 - r.o[0], p1 - r.o[1], p2 - r.o[2]);
    y[0] = (q1 * t2 - q2 * t1) / 2.0;
    y[1] = (q2 * t0 - q0 * t2) / 2.0;
    y[2] = (q0 * t1 - q1 * t0) / 2.0;
    for k in 3..8 {
        y[k] = 0.0;
    }
    if r.kind == SurfKind::Plane {
        let x = o0 * r.x[0] + o1 * r.x[1] + o2 * r.x[2];
        let yy = o0 * r.y[0] + o1 * r.y[1] + o2 * r.y[2];
        y[4] = x * x / 2.0 * (t0 * r.y[0] + t1 * r.y[1] + t2 * r.y[2]);
        y[5] = -yy * yy / 2.0 * (t0 * r.x[0] + t1 * r.x[1] + t2 * r.x[2]);
        return;
    }
    let (z0, z1, z2) = (cx.z[0], cx.z[1], cx.z[2]);
    let (d0, d1, d2) = (cx.d[0], cx.d[1], cx.d[2]);
    let h = o0 * z0 + o1 * z1 + o2 * z2;
    let (v0, v1, v2) = (o0 - h * z0, o1 - h * z1, o2 - h * z2);
    let rho = (v0 * v0 + v1 * v1 + v2 * v2).sqrt();
    if !(rho > 1e-300) {
        return;
    }
    let (e0, e1, e2) = (v0 / rho, v1 / rho, v2 / rho);
    let dth = (t0 * (z1 * e2 - z2 * e1) + t1 * (z2 * e0 - z0 * e2) + t2 * (z0 * e1 - z1 * e0)) / rho;
    let de = d0 * e0 + d1 * e1 + d2 * e2;
    match r.kind {
        SurfKind::Cylinder => {
            let g = (de + r.r) * r.r * dth;
            let hh = h * h / 2.0;
            y[3] = -r.r * h * dth;
            y[4] = -((d0 + e0 * r.r) * h + z0 * hh) * g;
            y[5] = -((d1 + e1 * r.r) * h + z1 * hh) * g;
            y[6] = -((d2 + e2 * r.r) * h + z2 * hh) * g;
        }
        SurfKind::Cone => {
            let dz = d0 * z0 + d1 * z1 + d2 * z2;
            let (ca, sa) = (cx.ca, cx.sa);
            let sv = h * ca + rho * sa;
            let qn = de * ca - dz * sa;
            let k1 = qn * sa * sv * sv / 2.0 * dth;
            let k2 = qn * sa * sv * sv * sv / 3.0 * dth;
            y[3] = -sa * sv * sv / 2.0 * dth;
            y[4] = -(d0 * k1 + (z0 * ca + e0 * sa) * k2);
            y[5] = -(d1 * k1 + (z1 * ca + e1 * sa) * k2);
            y[6] = -(d2 * k1 + (z2 * ca + e2 * sa) * k2);
        }
        SurfKind::Torus => {
            let dz = d0 * z0 + d1 * z1 + d2 * z2;
            let big = r.big_r;
            let rr = r.r;
            let ph0 = libm::atan2(h, rho - big);
            let top = if cx.tube { PI } else { cx.pc + PI };
            let ph = if cx.full { top - TAU } else { cx.pc + (ph0 - cx.pc - TAU * js::round((ph0 - cx.pc) / TAU)) };
            let np = 1.max(((top - ph).abs() / (PI / 3.0)).ceil() as i64);
            let (mut ia, mut iv, mut ix, mut ie, mut iz) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for p in 0..np {
                let m = ph + (top - ph) * (p as f64 + 0.5) / np as f64;
                let hw = (top - ph) / np as f64 / 2.0;
                for i in 0..4 {
                    let mut sg = -1.0;
                    while sg <= 1.0 {
                        let x = m + sg * hw * GX[i];
                        let c = x.jcos();
                        let sn = x.jsin();
                        let w = GW[i] * hw * rr * (big + rr * c);
                        let xn = de * c + dz * sn + big * c + rr;
                        ia += w;
                        iv += w * (big * c + rr);
                        ix += w * xn;
                        ie += w * xn * (big + rr * c);
                        iz += w * xn * rr * sn;
                        sg += 2.0;
                    }
                }
            }
            y[3] = ia * dth;
            y[7] = iv * dth;
            y[4] = (d0 * ix + e0 * ie + z0 * iz) * dth;
            y[5] = (d1 * ix + e1 * ie + z1 * iz) * dth;
            y[6] = (d2 * ix + e2 * ie + z2 * iz) * dth;
        }
        _ => {
            // sphere: ∫ from the latitude up to the north pole of the integrand × cos φ, in closed form
            let dz = d0 * z0 + d1 * z1 + d2 * z2;
            let big = r.r;
            let sv = h / big;
            let cs = rho / big;
            let ph = libm::atan2(h, rho);
            let i1 = 1.0 - sv;
            let ic = PI / 4.0 - ph / 2.0 - sv * cs / 2.0;
            let is = (1.0 - sv * sv) / 2.0;
            let icc = 2.0 / 3.0 - sv + sv * sv * sv / 3.0;
            let ics = cs * cs * cs / 3.0;
            let iss = (1.0 - sv * sv * sv) / 3.0;
            let k0 = de * ic + dz * is + big * i1;
            let k1 = big * (de * icc + dz * ics + big * ic);
            let k2 = big * (de * ics + dz * iss + big * is);
            let w = big * big * dth;
            y[3] = w * i1;
            y[4] = w * (d0 * k0 + e0 * k1 + z0 * k2);
            y[5] = w * (d1 * k0 + e1 * k1 + z1 * k2);
            y[6] = w * (d2 * k0 + e2 * k1 + z2 * k2);
        }
    }
}

/// `measure(brep)`: volume, area, centroid and every face's area, from line integrals along the exact edges (the
/// divergence theorem); no triangles. `Err(Refuse)` for a face on a free-form surface (`surface_other`) or a face shape
/// it cannot take (`face_shape`).
pub fn measure(brep: &Brep) -> Result<Measure, Refuse> {
    if !measurable(brep) {
        return refuse("surface_other");
    }
    let mut c0 = [0.0; 3];
    if !brep.vertices.is_empty() {
        for p in &brep.vertices {
            for k in 0..3 {
                c0[k] += p[k] / brep.vertices.len() as f64;
            }
        }
    } else if let Some(Rec::Analytic(r)) = brep.surfaces.first() {
        c0 = r.o;
    }
    let mut volume = 0.0;
    let mut area = 0.0;
    let mut mm = [0.0; 3];
    let mut face_area: Vec<f64> = Vec::new();
    for f in &brep.faces {
        let r = surf_of(brep, f)?;
        let dv = sub(r.o, c0);
        let mut zf = r.z;
        let mut pc = 0.0;
        let mut tube: Option<(usize, usize)> = None;
        if (r.kind == SurfKind::Sphere || r.kind == SurfKind::Torus) && !f.loops.is_empty() {
            let mut pts: Vec<V3> = Vec::new();
            for lp in &f.loops {
                for &ce in lp {
                    let Some(e) = edge_of(brep, ce) else { return refuse("face_shape") };
                    for i in 0..12 {
                        pts.push(a::cpoint(&e.c, e.t[0] + (e.t[1] - e.t[0]) * i as f64 / 12.0));
                    }
                }
            }
            if r.kind == SurfKind::Sphere {
                zf = clear_pole(&r, &pts, r.z).0;
            } else {
                let wd: Vec<[i64; 2]> = f.loops.iter().map(|lp| winding(brep, &r, lp)).collect();
                if wd.iter().any(|w| w[1] != 0) {
                    let up = wd.iter().position(|w| w[1] == 1);
                    let down = wd.iter().position(|w| w[1] == -1);
                    let (Some(up), Some(down)) = (up, down) else { return refuse_at("face_shape", "torus_tube") };
                    if wd.iter().enumerate().any(|(i, w)| w[0] != 0 || (w[1] != 0 && i != up && i != down)) {
                        return refuse_at("face_shape", "torus_tube");
                    }
                    tube = Some((up, down));
                } else {
                    pc = torus_cut(&r, &pts).0;
                }
            }
        }
        let (ca, sa) = if r.kind == SurfKind::Cone { (r.a.jcos(), r.a.jsin()) } else { (0.0, 0.0) };
        let mk = |pc: f64, full: bool| FormCtx { r, c0, d: dv, z: zf, ca, sa, pc, tube: tube.is_some(), full };
        let rel_of = |c: &ACurve| if matches!(c, ACurve::Ssi(_) | ACurve::Bspline(_)) { QUAD_REL_SSI } else { QUAD_REL };
        let mut acc = [0.0f64; 8];
        if let Some((up, down)) = tube {
            let phi = |c: &ACurve, t: f64| -> f64 {
                let q = sub(a::cpoint(c, t), r.o);
                let h = dot(q, r.z);
                libm::atan2(h, js::hypot2(dot(q, r.x), dot(q, r.y)) - r.big_r)
            };
            for lp in &f.loops {
                let mut first = true;
                for &ce in lp {
                    let Some(e) = edge_of(brep, ce) else { return refuse("face_shape") };
                    let fwd = ce_fwd(ce);
                    let n: i64 = match &e.c {
                        ACurve::Line { .. } => 8,
                        ACurve::Bspline(q) => 8.max(2 * (q.curve.cvs.len() as i64 - q.curve.deg as i64)),
                        _ => 4.max(((e.t[1] - e.t[0]) / (PI / 6.0)).ceil() as i64),
                    };
                    for j in 0..n {
                        let i = if fwd { j } else { n - 1 - j };
                        let x0 = e.t[0] + (e.t[1] - e.t[0]) * i as f64 / n as f64;
                        let x1 = e.t[0] + (e.t[1] - e.t[0]) * (i + 1) as f64 / n as f64;
                        let pm = phi(&e.c, (x0 + x1) / 2.0);
                        pc = if first { pm } else { pc + wrap_pi(pm - pc) };
                        first = false;
                        let cx = mk(pc, false);
                        let mut part = [0.0f64; 8];
                        let f2 = |t: f64, y: &mut [f64; 8]| form_eval(&cx, &e.c, t, y);
                        integrate(&f2, x0, x1, 8, 1, &mut part, rel_of(&e.c));
                        for q in 0..8 {
                            acc[q] += if fwd { part[q] } else { -part[q] };
                        }
                    }
                }
            }
            // ∫ W dθ across the face, from the loop that comes down to the loop that goes up
            let th_of = |lp: &[i64]| -> Result<f64, Refuse> {
                let Some(e) = lp.first().and_then(|ce| edge_of(brep, *ce)) else { return refuse("face_shape") };
                Ok(a::chart(&ASurf { tube: false, ..r }, a::cpoint(&e.c, e.t[0]))[0])
            };
            let ta = th_of(&f.loops[down])?;
            let tb = th_of(&f.loops[up])?;
            let out = f.out as f64;
            let mut d = out * (tb - ta);
            d -= TAU * (d / TAU).floor();
            if !(d > 1e-12) {
                d = TAU;
            }
            let mut part = [0.0f64; 8];
            let ring = ACurve::Circle { c: r.o, x: r.x, y: r.y, a: 1.0, b: 1.0 };
            let cx = mk(pc, true);
            let f2 = |t: f64, y: &mut [f64; 8]| form_eval(&cx, &ring, t, y);
            integrate(&f2, ta, ta + out * d, 8, 1.max((d / (PI / 2.0)).ceil() as usize), &mut part, QUAD_REL);
            for q in 3..8 {
                acc[q] += part[q];
            }
        } else {
            for lp in &f.loops {
                for &ce in lp {
                    let Some(e) = edge_of(brep, ce) else { return refuse("face_shape") };
                    let pieces: usize = match &e.c {
                        ACurve::Line { .. } => 1,
                        ACurve::Bspline(q) => 1.max(q.curve.cvs.len().saturating_sub(q.curve.deg)),
                        _ => 1.max(((e.t[1] - e.t[0]) / (PI / 2.0)).ceil() as usize),
                    };
                    let cx = mk(pc, false);
                    let mut part = [0.0f64; 8];
                    let f2 = |t: f64, y: &mut [f64; 8]| form_eval(&cx, &e.c, t, y);
                    integrate(&f2, e.t[0], e.t[1], 8, pieces, &mut part, rel_of(&e.c));
                    for i in 0..8 {
                        acc[i] += if ce_fwd(ce) { part[i] } else { -part[i] };
                    }
                }
            }
        }
        let va = [acc[0], acc[1], acc[2]];
        let out = f.out as f64;
        let fa;
        match r.kind {
            SurfKind::Plane => {
                let aa = dot(va, r.n) * out;
                let d0 = dot(dv, r.n);
                fa = aa;
                volume += out * d0 * aa / 3.0;
                for k in 0..3 {
                    mm[k] += out * d0 * dv[k] * aa + d0 * (r.x[k] * acc[4] + r.y[k] * acc[5]);
                }
            }
            SurfKind::Cylinder => {
                fa = out * acc[3];
                volume += (dot(dv, va) + r.r * acc[3]) / 3.0;
                for k in 0..3 {
                    mm[k] += acc[4 + k];
                }
            }
            SurfKind::Cone => {
                fa = out * acc[3];
                volume += dot(dv, va) / 3.0;
                for k in 0..3 {
                    mm[k] += acc[4 + k];
                }
            }
            SurfKind::Torus => {
                let mut aa = if f.loops.is_empty() { 0.0 } else { out * acc[3] };
                let whole = tube.is_none() && (f.loops.is_empty() || aa < 0.0);
                let pi2 = PI * PI;
                if whole {
                    aa += 4.0 * pi2 * r.big_r * r.r;
                }
                fa = aa;
                volume += (dot(dv, va) + acc[7] + if whole { out * 6.0 * pi2 * r.big_r * r.r * r.r } else { 0.0 }) / 3.0;
                for k in 0..3 {
                    mm[k] += acc[4 + k] + if whole { out * 8.0 * pi2 * r.big_r * r.r * r.r * dv[k] } else { 0.0 };
                }
            }
            SurfKind::Sphere => {
                let mut aa = if f.loops.is_empty() { 0.0 } else { out * acc[3] };
                let south = f.loops.is_empty() || aa < 0.0;
                if south {
                    aa += 4.0 * PI * r.r * r.r;
                }
                fa = aa;
                volume += (dot(dv, va) + out * r.r * aa) / 3.0;
                for k in 0..3 {
                    mm[k] += acc[4 + k] + if south { out * 16.0 / 3.0 * PI * r.r.powi(3) * dv[k] } else { 0.0 };
                }
            }
        }
        area += fa;
        face_area.push(fa);
    }
    let centroid =
        if volume != 0.0 { [c0[0] + mm[0] / (4.0 * volume), c0[1] + mm[1] / (4.0 * volume), c0[2] + mm[2] / (4.0 * volume)] } else { c0 };
    Ok(Measure { volume, area, centroid, face_area })
}

// ------------------------------------------------------------------------------------------------ sampling

/// `sampleParams(e, tol)`: parameters along an edge so its chords stay within tol / 4 of it.
pub fn sample_params(e: &Edge, tol: f64) -> Vec<f64> {
    if matches!(e.c, ACurve::Line { .. }) {
        return vec![e.t[0], e.t[1]];
    }
    let span = e.t[1] - e.t[0];
    let rr = a::cscale(&e.c);
    let step = 2.0 * (js::max(-1.0, js::min(1.0, 1.0 - tol / 4.0 / rr))).jacos();
    let mut n: i64 = match &e.c {
        ACurve::Bspline(q) => 2048.min(8.max(4 * q.curve.cvs.len() as i64)),
        _ => {
            let m = (span / (TAU / 32.0)).ceil() as i64;
            let k = 2048.min((span / js::max(step, 1e-6)).ceil() as i64);
            2.max(m).max(k)
        }
    };
    if let ACurve::Bspline(q) = &e.c {
        if q.curve.deg > 1 {
            // a smooth B-spline edge is sampled by its shape: steps doubled until every chord's middle is within tol / 4
            n = 8;
            while n < 2048 {
                let mut sag = 0.0f64;
                let mut i = 0;
                while i < n && sag <= tol / 4.0 {
                    let aa = e.t[0] + span * i as f64 / n as f64;
                    let bb = e.t[0] + span * (i + 1) as f64 / n as f64;
                    sag = js::max(sag, dist(a::cpoint(&e.c, (aa + bb) / 2.0), lerp(a::cpoint(&e.c, aa), a::cpoint(&e.c, bb), 0.5)));
                    i += 1;
                }
                if sag <= tol / 4.0 {
                    break;
                }
                n *= 2;
            }
        }
    }
    let mut out = Vec::with_capacity(n as usize + 1);
    for i in 0..=n {
        out.push(if i == n { e.t[1] } else { e.t[0] + span * i as f64 / n as f64 });
    }
    out
}

/// A point of a loop: `{ p, e, t, n }` — n is the parameter of the next point ALONG THIS EDGE.
#[derive(Clone, Copy, Debug)]
struct LoopPt {
    p: V3,
    e: usize,
    t: f64,
    n: f64,
}

fn loop_points(brep: &Brep, lp: &[i64], params: &[Vec<f64>]) -> Vec<LoopPt> {
    let mut out = Vec::new();
    for &ce in lp {
        let e = ce_edge(ce);
        let Some(edge) = brep.edges.get(e) else { continue };
        let mut ts = params[e].clone();
        if !ce_fwd(ce) {
            ts.reverse();
        }
        for i in 0..ts.len().saturating_sub(1) {
            out.push(LoopPt { p: a::cpoint(&edge.c, ts[i]), e, t: ts[i], n: ts[i + 1] });
        }
    }
    out
}

struct Th {
    th: Vec<f64>,
    apex: bool,
    tin: HashMap<usize, f64>,
}

/// θ along a loop, continuous (each step followed on the exact edge in 8 parts). A loop through a cone's apex has no
/// angle there: the point takes the angle of the ruling that LEAVES it.
fn unwrap_th(brep: &Brep, rec: &ASurf, pts: &[LoopPt]) -> Th {
    let n = pts.len();
    let cone = rec.kind == SurfKind::Cone;
    let mut far = 0.0f64;
    if cone {
        for q in pts {
            far = js::max(far, dist(q.p, rec.o));
        }
    }
    let apex = |p: V3| cone && dist(p, rec.o) <= 1e-9 * far;
    if n == 0 {
        return Th { th: vec![0.0], apex: false, tin: HashMap::new() };
    }
    let th_of = |p: &LoopPt| -> f64 { a::chart(rec, if apex(p.p) { a::cpoint(&brep.edges[p.e].c, (p.t + p.n) / 2.0) } else { p.p })[0] };
    let mut th = vec![th_of(&pts[0])];
    let mut tin: HashMap<usize, f64> = HashMap::new();
    let mut jump: i64 = -1;
    for i in 1..=n {
        let p = &pts[i - 1];
        let c = &brep.edges[p.e].c;
        let mut cur = th[i - 1];
        if matches!(c, ACurve::Line { .. }) {
            let q = a::cpoint(c, p.n);
            if !apex(q) {
                cur += wrap_pi(a::chart(rec, q)[0] - cur);
            }
        } else {
            let mut prev = a::chart(rec, p.p)[0];
            for k in 1..=8 {
                let q = a::chart(rec, a::cpoint(c, p.t + (p.n - p.t) * k as f64 / 8.0))[0];
                cur += wrap_pi(q - prev);
                prev = q;
            }
        }
        if i < n && apex(pts[i].p) {
            tin.insert(i, cur);
            cur += wrap_pi(th_of(&pts[i]) - cur);
            jump = i as i64;
        }
        th.push(cur);
    }
    if jump >= 0 {
        let w = js::round((th[n] - th[0]) / TAU);
        if w != 0.0 {
            for i in jump as usize..=n {
                th[i] -= w * TAU;
            }
        }
    }
    if apex(pts[0].p) {
        tin.insert(0, th[n]);
    }
    let has = !tin.is_empty();
    Th { th, apex: has, tin }
}

#[derive(Clone)]
struct LoopX {
    lp: Vec<i64>,
    pts: Vec<LoopPt>,
    th: Th2,
    w_turn: i64,
    w: Vec<f64>,
}

#[derive(Clone)]
struct Th2 {
    th: Vec<f64>,
    apex: bool,
    tin: Vec<(usize, f64)>,
}
impl From<Th> for Th2 {
    fn from(t: Th) -> Th2 {
        let mut tin: Vec<(usize, f64)> = t.tin.into_iter().collect();
        tin.sort_by_key(|x| x.0);
        Th2 { th: t.th, apex: t.apex, tin }
    }
}
impl Th2 {
    fn tin_of(&self, i: usize) -> Option<f64> {
        self.tin.iter().find(|x| x.0 == i).map(|x| x.1)
    }
}

enum Plan {
    Patch { outer: LoopX, holes: Vec<LoopX> },
    Band { lower: Option<LoopX>, upper: Option<LoopX>, holes: Vec<LoopX>, seam: f64 },
}

fn plan_rev(brep: &Brep, f: &Face, rec: &ASurf, base: &[Vec<f64>], extra: &mut [Vec<f64>]) -> Result<Plan, Refuse> {
    let loops: Vec<LoopX> = f
        .loops
        .iter()
        .map(|lp| {
            let pts = loop_points(brep, lp, base);
            let th: Th2 = unwrap_th(brep, rec, &pts).into();
            let w_turn = if th.apex { 0 } else { js::round((th.th[pts.len()] - th.th[0]) / TAU) as i64 };
            let w = pts.iter().map(|q| a::chart(rec, q.p)[1]).collect();
            LoopX { lp: lp.clone(), pts, th, w_turn, w }
        })
        .collect();
    let mut outers: Vec<LoopX> = Vec::new();
    let mut holes: Vec<LoopX> = Vec::new();
    let mut lower: Option<LoopX> = None;
    let mut upper: Option<LoopX> = None;
    for l in loops {
        if l.w_turn != 0 {
            if l.w_turn.abs() != 1 {
                return refuse("face_shape");
            }
            if l.w_turn * f.out as i64 > 0 {
                if lower.is_some() {
                    return refuse("face_shape");
                }
                lower = Some(l);
            } else {
                if upper.is_some() {
                    return refuse("face_shape");
                }
                upper = Some(l);
            }
        } else {
            let poly: Vec<[f64; 2]> = (0..l.pts.len()).map(|i| [l.th.th[i], l.w[i]]).collect();
            if shoelace(&poly) * f.out as f64 > 0.0 {
                outers.push(l);
            } else {
                holes.push(l);
            }
        }
    }
    if outers.len() > 1 || (!outers.is_empty() && (lower.is_some() || upper.is_some())) {
        return refuse("face_shape");
    }
    if let Some(o) = outers.pop() {
        return Ok(Plan::Patch { outer: o, holes });
    }
    if rec.kind == SurfKind::Cylinder && (lower.is_none() || upper.is_none()) {
        return refuse("face_shape");
    }
    if rec.kind == SurfKind::Torus && lower.is_none() != upper.is_none() {
        return refuse("face_shape");
    }
    if rec.kind == SurfKind::Cone && upper.is_none() {
        return refuse("face_shape");
    }
    // the seam: an angle no hole reaches and no vertex of the loops that go round sits on
    let mut ban: Vec<[f64; 2]> = Vec::new();
    for h in &holes {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..h.pts.len() {
            lo = js::min(lo, h.th.th[i]);
            hi = js::max(hi, h.th.th[i]);
        }
        if hi - lo > TAU - 0.05 {
            return refuse("seam");
        }
        ban.push([lo - 0.02, hi + 0.02]);
    }
    for l in [&lower, &upper].into_iter().flatten() {
        for &ce in &l.lp {
            let Some(e) = edge_of(brep, ce) else { return refuse("face_shape") };
            for v in e.v {
                let Some(p) = brep.vertices.get(v) else { return refuse("face_shape") };
                let t = a::chart(rec, *p)[0];
                ban.push([t - 0.02, t + 0.02]);
            }
        }
    }
    let mut marks: Vec<[f64; 2]> = ban
        .iter()
        .map(|[lo, hi]| {
            let aa = lo - TAU * (lo / TAU).floor();
            [aa, aa + (hi - lo)]
        })
        .collect();
    marks.sort_by(|p, q| p[0].partial_cmp(&q[0]).unwrap_or(core::cmp::Ordering::Equal));
    let mut seam = 0.0;
    if !marks.is_empty() {
        let mut best_gap = -1.0;
        let mut reach = marks[0][1];
        let mut all = marks.clone();
        all.push([marks[0][0] + TAU, marks[0][1] + TAU]);
        for i in 1..all.len() {
            let gap = all[i][0] - reach;
            if gap > best_gap {
                best_gap = gap;
                seam = reach + gap / 2.0;
            }
            reach = js::max(reach, all[i][1]);
        }
        if best_gap < 1e-3 {
            return refuse("seam");
        }
    }
    // the seam's point on each loop that goes round: found on the exact edge (bisection on its angle), added to the samples
    for l in [&lower, &upper].into_iter().flatten() {
        let mut found = false;
        let mut i = 0;
        while i < l.pts.len() && !found {
            let p = l.pts[i];
            let lo = js::min(l.th.th[i], l.th.th[i + 1]);
            let hi = js::max(l.th.th[i], l.th.th[i + 1]);
            let k = ((lo - seam) / TAU).ceil();
            let target = seam + k * TAU;
            i += 1;
            if target > hi || hi - lo < 1e-14 {
                continue;
            }
            let ed = &brep.edges[p.e];
            let g = |t: f64| wrap_pi(a::chart(rec, a::cpoint(&ed.c, t))[0] - seam);
            let (mut t0, mut t1) = (p.t, p.n);
            let mut g0 = g(t0);
            if g0 == 0.0 {
                found = true;
                break;
            }
            if g0 * g(t1) > 0.0 {
                continue;
            }
            for _ in 0..80 {
                let m = (t0 + t1) / 2.0;
                let gm = g(m);
                if gm == 0.0 {
                    t0 = m;
                    t1 = m;
                    break;
                }
                if gm * g0 > 0.0 {
                    t0 = m;
                    g0 = gm;
                } else {
                    t1 = m;
                }
            }
            extra[p.e].push((t0 + t1) / 2.0);
            found = true;
        }
        if !found {
            return refuse("seam");
        }
    }
    Ok(Plan::Band { lower, upper, holes, seam })
}

fn w_end(rec: &ASurf) -> [f64; 2] {
    match rec.kind {
        SurfKind::Sphere => [-PI / 2.0, PI / 2.0],
        SurfKind::Cone => [0.0, f64::INFINITY],
        SurfKind::Torus => [rec.pc - PI, rec.pc + PI],
        _ => [f64::NEG_INFINITY, f64::INFINITY],
    }
}

struct Laid {
    surface: Surface,
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
}

fn span_of(xs: impl Iterator<Item = f64>) -> [f64; 2] {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in xs {
        lo = js::min(lo, x);
        hi = js::max(hi, x);
    }
    [lo, hi]
}

fn build_rev(
    brep: &Brep,
    rec: &ASurf,
    plan: &Plan,
    params: &[Vec<f64>],
    tol: f64,
    need: &mut dyn FnMut(usize, f64),
) -> Result<Laid, Refuse> {
    let fresh = |l: &LoopX| -> LoopX {
        let pts = loop_points(brep, &l.lp, params);
        let th: Th2 = unwrap_th(brep, rec, &pts).into();
        let w = pts.iter().map(|q| a::chart(rec, q.p)[1]).collect();
        LoopX { lp: l.lp.clone(), pts, th, w_turn: 0, w }
    };
    let [w_lo, w_hi] = w_end(rec);
    let holes_in: &Vec<LoopX> = match plan {
        Plan::Patch { holes, .. } | Plan::Band { holes, .. } => holes,
    };
    let hs: Vec<LoopX> = holes_in.iter().map(fresh).collect();
    let chart_box: [f64; 4];
    let poly_outer: Vec<[f64; 2]>;
    let mid: f64;
    match plan {
        Plan::Patch { outer, .. } => {
            let o = fresh(outer);
            let mut po: Vec<[f64; 2]> = Vec::new();
            for i in 0..o.pts.len() {
                if let Some(tin) = o.th.tin_of(i) {
                    po.push([tin, o.w[i]]);
                }
                po.push([o.th.th[i], o.w[i]]);
            }
            let [ta, tb] = span_of(po.iter().map(|q| q[0]));
            let [wa, wb] = span_of(o.w.iter().copied());
            if tb - ta > TAU - 0.2 {
                return refuse("seam");
            }
            let mt = js::min(0.05 * (tb - ta), (TAU - (tb - ta)) / 4.0);
            let mw = 0.02 * (wb - wa);
            chart_box = [ta - mt, tb + mt, js::max(w_lo, wa - mw), js::min(w_hi, wb + mw)];
            mid = (ta + tb) / 2.0;
            poly_outer = po;
        }
        Plan::Band { lower, upper, seam, .. } => {
            let seam = *seam;
            let round = |l: &LoopX| -> Result<Vec<[f64; 2]>, Refuse> {
                // the loop from its seam point, running towards +θ, closed with a copy of the seam point one turn on
                let x = fresh(l);
                let n = x.pts.len();
                let mut k: i64 = -1;
                let mut i = 0;
                while i < n && k < 0 {
                    if wrap_pi(x.th.th[i] - seam).abs() < 1e-9 {
                        k = i as i64;
                    }
                    i += 1;
                }
                if k < 0 {
                    return refuse("seam");
                }
                let k = k as usize;
                let dir: i64 = if x.th.th[n] > x.th.th[0] { 1 } else { -1 };
                let mut out: Vec<[f64; 2]> = Vec::new();
                for j in 0..=n as i64 {
                    let i = (((k as i64 + dir * j) % n as i64) + n as i64) % n as i64;
                    let i = i as usize;
                    let tt = if j == n as i64 { TAU } else { (((x.th.th[i] - x.th.th[k]) % TAU) + TAU) % TAU };
                    out.push([seam + tt, x.w[i]]);
                }
                for j in 1..n {
                    if out[j][0] < out[j - 1][0] - 1e-9 {
                        return refuse("seam");
                    }
                }
                Ok(out)
            };
            let lo = match lower {
                Some(l) => Some(round(l)?),
                None => None,
            };
            let up = match upper {
                Some(l) => Some(round(l)?),
                None => None,
            };
            let flat = |p: &[[f64; 2]]| -> Option<f64> {
                let [aa, bb] = span_of(p.iter().map(|q| q[1]));
                if bb - aa < 1e-12 * js::max(1.0, js::max(aa.abs(), bb.abs())) { Some(aa) } else { None }
            };
            let all_w: Vec<f64> = lo.iter().flatten().chain(up.iter().flatten()).map(|q| q[1]).collect();
            let [wa, wb] = if all_w.is_empty() { [0.0, 0.0] } else { span_of(all_w.iter().copied()) };
            let mw = 0.02 * js::max(wb - wa, 1e-6);
            let w0 = match &lo {
                Some(l) => flat(l).unwrap_or_else(|| js::max(w_lo, span_of(l.iter().map(|q| q[1]))[0] - mw)),
                None => w_lo,
            };
            let w1 = match &up {
                Some(l) => flat(l).unwrap_or_else(|| js::min(w_hi, span_of(l.iter().map(|q| q[1]))[1] + mw)),
                None => w_hi,
            };
            if !w0.is_finite() || !w1.is_finite() || !(w1 > w0) {
                return refuse("face_shape");
            }
            chart_box = [seam, seam + TAU, w0, w1];
            let mut po: Vec<[f64; 2]> = match &lo {
                Some(l) => l.clone(),
                None => vec![[seam, w0], [seam + TAU, w0]],
            };
            match &up {
                Some(l) => po.extend(l.iter().rev().copied()),
                None => {
                    po.push([seam + TAU, w1]);
                    po.push([seam, w1]);
                }
            }
            poly_outer = po;
            mid = seam + PI;
        }
    }
    let patch = a::rev_patch(rec, chart_box).map_err(|_| Refuse { why: "face_shape".into(), vars: vec![] })?;
    let (surface, map) = (patch.surface, patch.map);
    let uv = |pp: &[[f64; 2]]| -> Vec<[f64; 2]> { pp.iter().map(|q| a::chart_to_uv(&map, rec, q[0], q[1])).collect() };
    // A polygon step is straight in (u, v): where its middle lies further than tol / 16 from the edge's own middle, the edge
    // gets one more sample there and the faces are laid out again.
    let fresher: Vec<LoopX> = {
        let mut v: Vec<&LoopX> = Vec::new();
        match plan {
            Plan::Patch { outer, .. } => v.push(outer),
            Plan::Band { lower, upper, .. } => {
                if let Some(l) = lower {
                    v.push(l);
                }
                if let Some(l) = upper {
                    v.push(l);
                }
            }
        }
        for h in holes_in {
            v.push(h);
        }
        v.into_iter().map(fresh).collect()
    };
    for x in &fresher {
        for i in 0..x.pts.len() {
            let p = x.pts[i];
            let ed = &brep.edges[p.e];
            let tb = p.n;
            if matches!(ed.c, ACurve::Line { .. }) {
                continue;
            }
            let dth = x.th.th[i + 1] - x.th.th[i];
            let lo = chart_box[0];
            let sweep = chart_box[1] - chart_box[0];
            let mut d = x.th.th[i] - lo;
            d -= TAU * (d / TAU).floor();
            if d > sweep && d - TAU > -1e-9 {
                d -= TAU;
            }
            if dth < 0.0 && d < 1e-9 && sweep > TAU - 1e-9 {
                d = TAU;
            }
            if dth > 0.0 && d > sweep - 1e-9 && sweep > TAU - 1e-9 {
                d = 0.0;
            }
            if d < -1e-9 || d > sweep + 1e-9 || d + dth < -1e-9 || d + dth > sweep + 1e-9 {
                continue;
            }
            let wb = x.w[(i + 1) % x.pts.len()];
            let p0 = a::chart_to_uv(&map, rec, lo + d, x.w[i]);
            let p1 = a::chart_to_uv(&map, rec, lo + d + dth, wb);
            let [ma, mb] = a::uv_to_chart(&map, rec, (p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0);
            let tm = (p.t + tb) / 2.0;
            if a::seg_dist(&ed.c, js::min(p.t, tb), js::max(p.t, tb), a::at(rec, ma, mb)) > tol / 16.0 && (tb - p.t).abs() > 1e-6 {
                need(p.e, tm);
            }
        }
    }
    let outer = uv(&poly_outer);
    let holes = hs
        .iter()
        .map(|h| {
            let k = js::round((mid - (h.th.th[0] + h.th.th[h.pts.len() / 2]) / 2.0) / TAU);
            let pp: Vec<[f64; 2]> = (0..h.pts.len()).map(|i| [h.th.th[i] + k * TAU, h.w[i]]).collect();
            uv(&pp)
        })
        .collect();
    Ok(Laid { surface, outer, holes })
}

fn build_plane(brep: &Brep, f: &Face, rec: &ASurf, params: &[Vec<f64>]) -> Result<Laid, Refuse> {
    let loops: Vec<Vec<[f64; 2]>> =
        f.loops.iter().map(|lp| loop_points(brep, lp, params).iter().map(|q| a::chart(rec, q.p)).collect()).collect();
    if loops.is_empty() {
        return refuse("face_shape");
    }
    let areas: Vec<f64> = loops.iter().map(|l| shoelace(l).abs()).collect();
    let mut o = 0;
    for i in 1..loops.len() {
        if areas[i] > areas[o] {
            o = i;
        }
    }
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &loops[o] {
        x0 = js::min(x0, p[0]);
        x1 = js::max(x1, p[0]);
        y0 = js::min(y0, p[1]);
        y1 = js::max(y1, p[1]);
    }
    if !(x1 > x0 && y1 > y0) {
        return refuse("face_shape");
    }
    if (areas[o] - (x1 - x0) * (y1 - y0)).abs() > 1e-12 * areas[o] {
        let (mx, my) = (0.02 * (x1 - x0), 0.02 * (y1 - y0));
        x0 -= mx;
        x1 += mx;
        y0 -= my;
        y1 += my;
    }
    let patch = a::plane_patch(rec, [x0, x1, y0, y1]);
    let uv = |l: &[[f64; 2]]| -> Vec<[f64; 2]> { l.iter().map(|p| [(p[0] - x0) / (x1 - x0), (p[1] - y0) / (y1 - y0)]).collect() };
    Ok(Laid {
        surface: patch.surface,
        outer: uv(&loops[o]),
        holes: loops.iter().enumerate().filter(|(i, _)| *i != o).map(|(_, l)| uv(l)).collect(),
    })
}

/// The result of [`to_faces`]: an item per face and the topology re-numbered to the records the faces use.
pub struct Faces {
    pub items: Vec<Item>,
    pub brep: Brep,
}

/// `toFaces(brep, { tol, reuse })`: exact NURBS patches and polygon trims for every face, sampled from the shared edges.
/// `reuse`: a face (by index) whose edges did not change keeps its item. `Err(Refuse)` when a face cannot be laid out in
/// one patch (`seam`, `pole`, `face_shape`, `detail`).
pub fn to_faces(brep: &Brep, tol: f64, reuse: Option<&HashMap<usize, Item>>) -> Result<Faces, Refuse> {
    let base: Vec<Vec<f64>> = brep.edges.iter().map(|e| sample_params(e, tol)).collect();
    let mut extra: Vec<Vec<f64>> = vec![Vec::new(); brep.edges.len()];
    let mut surfaces: Vec<Rec> = brep.surfaces.clone();
    let mut faces: Vec<Face> = brep.faces.clone();
    let mut lays: Vec<Option<ASurf>> = vec![None; faces.len()];
    let mut plans: Vec<Option<Plan>> = Vec::new();
    for i in 0..faces.len() {
        let Some(Rec::Analytic(r0)) = surfaces.get(faces[i].s).cloned() else {
            if reuse.is_some_and(|m| m.contains_key(&i)) {
                plans.push(None);
                continue;
            }
            return refuse("surface_other");
        };
        let mut rec = r0;
        if rec.kind == SurfKind::Plane || reuse.is_some_and(|m| m.contains_key(&i)) {
            plans.push(None);
            continue;
        }
        let collect_pts = |faces: &[Face]| -> Vec<V3> {
            let mut pts = Vec::new();
            for lp in &faces[i].loops {
                for q in loop_points(brep, lp, &base) {
                    pts.push(q.p);
                }
            }
            pts
        };
        if rec.kind == SurfKind::Sphere && !faces[i].loops.is_empty() {
            // the patch's poles away from the face's edges (a loop through a pole has no angle there)
            let pts = collect_pts(&faces);
            let (pz, pclear, is_pref) = clear_pole(&rec, &pts, rec.z);
            if pclear < 0.05 {
                return refuse("pole");
            }
            if !is_pref {
                let x = perp(pz);
                rec = ASurf { x, y: cross(pz, x), z: pz, ..rec };
                faces[i].s = surfaces.len();
                surfaces.push(Rec::Analytic(rec));
            }
        }
        let mut tube = false;
        if rec.kind == SurfKind::Torus && !faces[i].loops.is_empty() {
            let pts = collect_pts(&faces);
            let wd: Vec<[i64; 2]> = faces[i].loops.iter().map(|lp| winding(brep, &rec, lp)).collect();
            if wd.iter().any(|w| w[1] != 0) {
                // loops that go round the TUBE: laid out on the torus's tube chart
                if wd.iter().any(|w| w[0] != 0) {
                    return refuse_at("seam", "torus_tube");
                }
                let (cut_pc, clear) = torus_cut(&ASurf { tube: true, ..rec }, &pts);
                if clear < 0.02 {
                    return refuse_at("seam", "torus_axis");
                }
                tube = true;
                rec = ASurf { tube: true, pc: cut_pc, ..rec };
                lays[i] = Some(rec);
            } else {
                // the chart's φ range is cut where no loop comes
                let (cut_pc, clear) = torus_cut(&rec, &pts);
                if clear < 0.02 {
                    return refuse_at("seam", "torus_tube");
                }
                rec = ASurf { pc: cut_pc, ..rec };
                faces[i].s = surfaces.len();
                surfaces.push(Rec::Analytic(rec));
            }
        }
        let mut plan = plan_rev(brep, &faces[i], &rec, &base, &mut extra)?;
        let swap = if let (SurfKind::Torus, Plan::Band { lower: Some(lo), upper: Some(up), .. }) = (rec.kind, &plan) {
            let mean = |w: &[f64]| w.iter().fold(0.0, |x, y| x + y) / w.len() as f64;
            let (wl, wu) = (mean(&lo.w), mean(&up.w));
            if wu < wl {
                let mx = up.w.iter().copied().fold(f64::NEG_INFINITY, js::max);
                let mn = lo.w.iter().copied().fold(f64::INFINITY, js::min);
                Some((mx + mn) / 2.0 - PI)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(pc) = swap {
            rec = ASurf { pc, ..rec };
            if tube {
                lays[i] = Some(rec);
            } else {
                surfaces[faces[i].s] = Rec::Analytic(rec);
            }
            plan = plan_rev(brep, &faces[i], &rec, &base, &mut extra)?;
        }
        plans.push(Some(plan));
    }
    let merged = |extra: &[Vec<f64>]| -> Vec<Vec<f64>> {
        base.iter()
            .enumerate()
            .map(|(i, ts)| {
                if extra[i].is_empty() {
                    return ts.clone();
                }
                let mut all: Vec<f64> = ts.clone();
                all.extend(extra[i].iter().copied());
                all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
                let span = brep.edges[i].t[1] - brep.edges[i].t[0];
                let mut out: Vec<f64> = Vec::new();
                for (k, t) in all.iter().enumerate() {
                    if k == 0 || t - all[k - 1] > 1e-12 * span {
                        out.push(*t);
                    }
                }
                out
            })
            .collect()
    };
    let mut params = merged(&extra);
    let mut turned: Vec<Option<Laid>> = Vec::new();
    for _round in 0..8 {
        let mut more = false;
        let mut adds: Vec<(usize, f64)> = Vec::new();
        turned = Vec::new();
        for (i, f) in faces.iter().enumerate() {
            match &plans[i] {
                Some(plan) => {
                    let rec = match lays[i] {
                        Some(r) => r,
                        None => surf_in(&surfaces, f)?,
                    };
                    let laid = build_rev(brep, &rec, plan, &params, tol, &mut |e, t2| {
                        adds.push((e, t2));
                        more = true;
                    })?;
                    turned.push(Some(laid));
                }
                None => turned.push(None),
            }
        }
        for (e, t2) in adds {
            extra[e].push(t2);
        }
        if !more {
            break;
        }
        params = merged(&extra);
    }
    let mut items: Vec<Item> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        if let Some(it) = reuse.and_then(|m| m.get(&i)) {
            items.push(it.clone());
            continue;
        }
        let rec = surf_in(&surfaces, f)?;
        let b = if rec.kind == SurfKind::Plane {
            build_plane(brep, f, &rec, &params)?
        } else {
            match turned.get_mut(i).and_then(|x| x.take()) {
                Some(l) => l,
                None => return refuse("face_shape"),
            }
        };
        for l in std::iter::once(&b.outer).chain(b.holes.iter()) {
            if l.len() > t::MAX_LOOP_POINTS {
                return refuse("detail");
            }
        }
        if b.holes.len() > t::MAX_LOOPS {
            return refuse("detail");
        }
        let mut trim = match t::clean_trim(Some(&b.outer), Some(&b.holes), &b.surface) {
            Ok(x) => x,
            Err(_) => return refuse("face_shape"),
        };
        if let Some(tr) = &trim {
            if let Some(o) = &tr.outer {
                if t::whole_patch(&b.surface, o) {
                    trim = if tr.holes.is_empty() { None } else { Some(Trim { outer: None, holes: tr.holes.clone() }) };
                }
            }
        }
        items.push(Item { surface: b.surface, trim });
    }
    // only the records the faces use
    let mut used: Vec<usize> = Vec::new();
    for f in &faces {
        if !used.contains(&f.s) {
            used.push(f.s);
        }
    }
    let at: HashMap<usize, usize> = used.iter().enumerate().map(|(k, s2)| (*s2, k)).collect();
    let out = Brep {
        surfaces: used.iter().map(|s2| surfaces[*s2].clone()).collect(),
        faces: faces.iter().map(|f| Face { s: at.get(&f.s).copied().unwrap_or(0), out: f.out, loops: f.loops.clone() }).collect(),
        ..brep.clone()
    };
    Ok(Faces { items, brep: out })
}

/// `pcurve(brep, surface, ce, t)`: the (u, v) of the point t of a co-edge's edge on a face's surface (the exact map).
pub fn pcurve(brep: &Brep, surface: &Surface, ce: i64, t: f64) -> Option<[f64; 2]> {
    let g = a::recognise(surface);
    let (rec, map) = (g.rec?, g.map?);
    let e = edge_of(brep, ce)?;
    let [aa, bb] = a::chart(&rec, a::cpoint(&e.c, t));
    Some(a::chart_to_uv(&map, &rec, aa, bb))
}

// ------------------------------------------------------------------------------------------------ the primitives' topology

fn rec_of(sf: &Surface) -> Option<ASurf> {
    let g = a::recognise(sf);
    if g.map.is_none() {
        return None;
    }
    g.rec
}

fn pkey(p: V3) -> [u64; 3] {
    [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits(), (p[2] + 0.0).to_bits()]
}

/// `boxBrep(surfs, quads, centre)`: flat faces given as corner rings (a box): shared corner points become vertices,
/// shared sides edges.
pub fn box_brep(surfs: &[Surface], quads: &[Vec<V3>], centre: V3) -> Option<Brep> {
    let mut vertices: Vec<V3> = Vec::new();
    let mut vk: HashMap<[u64; 3], usize> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut ek: HashMap<(usize, usize), usize> = HashMap::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut surfaces: Vec<Rec> = Vec::new();
    let mut vid = |p: V3, vertices: &mut Vec<V3>| -> usize {
        *vk.entry(pkey(p)).or_insert_with(|| {
            vertices.push(p);
            vertices.len() - 1
        })
    };
    for i in 0..surfs.len() {
        let rec = rec_of(&surfs[i])?;
        let q = quads.get(i)?;
        let mut mid = [0.0; 3];
        for p in q {
            mid = add(mid, mul(*p, 1.0 / q.len() as f64));
        }
        let out: i32 = if dot(rec.n, sub(mid, centre)) > 0.0 { 1 } else { -1 };
        let ring: Vec<V3> = if q.len() > 2 && dot(cross(sub(q[1], q[0]), sub(q[2], q[0])), rec.n) * out as f64 > 0.0 {
            q.clone()
        } else {
            let mut r = q.clone();
            r.reverse();
            r
        };
        let mut lp: Vec<i64> = Vec::new();
        for (k, p) in ring.iter().enumerate() {
            let a0 = vid(*p, &mut vertices);
            let b0 = vid(ring[(k + 1) % ring.len()], &mut vertices);
            let key = (a0.min(b0), a0.max(b0));
            let e = match ek.get(&key) {
                Some(&e) => e,
                None => {
                    let e = edges.len();
                    ek.insert(key, e);
                    edges.push(Edge {
                        c: a::line(vertices[a0], sub(vertices[b0], vertices[a0])),
                        t: [0.0, dist(vertices[a0], vertices[b0])],
                        v: [a0, b0],
                    });
                    e
                }
            };
            lp.push(if edges[e].v[0] == a0 { e as i64 + 1 } else { -(e as i64 + 1) });
        }
        surfaces.push(Rec::Analytic(rec));
        faces.push(Face { s: i, out, loops: vec![lp] });
    }
    Some(Brep { surfaces, vertices, edges, faces, sig: None, tol: None })
}

/// `cylinderBrep(surfs, base, n, r, h)`: side, bottom cap, top cap (solid.cylinder's faces): two whole circles.
pub fn cylinder_brep(surfs: &[Surface], base: V3, n: V3, r: f64, h: f64) -> Option<Brep> {
    let recs: Vec<ASurf> = surfs.iter().map(rec_of).collect::<Option<Vec<_>>>()?;
    if recs.len() < 3 || recs[0].kind != SurfKind::Cylinder {
        return None;
    }
    let cy = recs[0];
    let top = add(base, mul(n, h));
    let edges: Vec<Edge> =
        [base, top].iter().enumerate().map(|(i, c)| Edge { c: a::circle(*c, cy.x, cy.y, r), t: [0.0, TAU], v: [i, i] }).collect();
    let vertices: Vec<V3> = edges.iter().map(|e| a::cpoint(&e.c, 0.0)).collect();
    let up = dot(cy.z, n) > 0.0;
    let faces = vec![
        Face { s: 0, out: 1, loops: if up { vec![vec![1], vec![-2]] } else { vec![vec![-1], vec![2]] } },
        Face { s: 1, out: if dot(recs[1].n, n) < 0.0 { 1 } else { -1 }, loops: vec![if up { vec![-1] } else { vec![1] }] },
        Face { s: 2, out: if dot(recs[2].n, n) > 0.0 { 1 } else { -1 }, loops: vec![if up { vec![2] } else { vec![-2] }] },
    ];
    Some(Brep { surfaces: recs.into_iter().map(Rec::Analytic).collect(), vertices, edges, faces, sig: None, tol: None })
}

/// One end of a cone: its centre and radius (0 = the apex).
#[derive(Clone, Copy, Debug)]
pub struct ConeEnd {
    pub c: V3,
    pub r: f64,
}

/// `coneBrep(surfs, ends)`: side, base cap, top cap (none when the cone ends in its apex).
pub fn cone_brep(surfs: &[Surface], ends: &[ConeEnd]) -> Option<Brep> {
    let recs: Vec<ASurf> = surfs.iter().map(rec_of).collect::<Option<Vec<_>>>()?;
    if recs.is_empty() || recs[0].kind != SurfKind::Cone {
        return None;
    }
    let co = recs[0];
    let mut edges: Vec<Edge> = Vec::new();
    let mut vertices: Vec<V3> = Vec::new();
    let mut faces = vec![Face { s: 0, out: 1, loops: vec![] }];
    let widest = ends.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, x.r));
    for en in ends {
        if !(en.r > 0.0) {
            continue;
        }
        let e = edges.len();
        let wide = en.r == widest;
        edges.push(Edge { c: a::circle(en.c, co.x, co.y, en.r), t: [0.0, TAU], v: [e, e] });
        vertices.push(a::cpoint(&edges[e].c, 0.0));
        faces[0].loops.push(vec![if wide { -(e as i64 + 1) } else { e as i64 + 1 }]);
        let k = faces.len();
        let rec = *recs.get(k)?;
        let outward = mul(co.z, if wide { 1.0 } else { -1.0 });
        faces.push(Face {
            s: k,
            out: if dot(rec.n, outward) > 0.0 { 1 } else { -1 },
            loops: vec![vec![if wide { e as i64 + 1 } else { -(e as i64 + 1) }]],
        });
    }
    Some(Brep { surfaces: recs.into_iter().map(Rec::Analytic).collect(), vertices, edges, faces, sig: None, tol: None })
}

/// `torusBrep(surf)`: one face, no edges.
pub fn torus_brep(surf: &Surface) -> Option<Brep> {
    let rec = rec_of(surf)?;
    if rec.kind != SurfKind::Torus {
        return None;
    }
    Some(Brep {
        surfaces: vec![Rec::Analytic(rec)],
        vertices: vec![],
        edges: vec![],
        faces: vec![Face { s: 0, out: 1, loops: vec![] }],
        sig: None,
        tol: None,
    })
}

/// `sphereBrep(surf)`: one face, no edges.
pub fn sphere_brep(surf: &Surface) -> Option<Brep> {
    let rec = rec_of(surf)?;
    if rec.kind != SurfKind::Sphere {
        return None;
    }
    Some(Brep {
        surfaces: vec![Rec::Analytic(rec)],
        vertices: vec![],
        edges: vec![],
        faces: vec![Face { s: 0, out: 1, loops: vec![] }],
        sig: None,
        tol: None,
    })
}

// ------------------------------------------------------------------------------------------------ topology found from faces that close

/// The exact curve of an edge between two analytic faces: see [`exact_edge`].
#[derive(Clone, Debug)]
pub struct ExactEdge {
    pub c: ACurve,
    pub t: [f64; 2],
    /// The points run against the curve's parameter.
    pub rev: bool,
    /// The largest distance of a point from the curve.
    pub off: f64,
}

/// `exactEdge(recA, recB, pts, eps, tol)`: the curve of the two surfaces' intersection that the edge's points lie on
/// (within tol), with the range the points span; `None` when the pair has no closed form or no curve of it passes through.
pub fn exact_edge(rec_a: &ASurf, rec_b: &ASurf, pts: &[V3], eps: f64, tol: f64) -> Option<ExactEdge> {
    let ss = a::intersect_ss(rec_a, rec_b, eps).ok()?;
    let curves = match ss {
        SsOut::Curves(c) => c,
        SsOut::Same(_) | SsOut::Touch => Vec::new(),
    };
    let mut best: Option<ExactEdge> = None;
    for c in curves {
        let mut ts: Vec<f64> = Vec::new();
        let mut off = 0.0f64;
        let mut bad = false;
        for p in pts {
            let t = a::cparam(&c, *p);
            let d = dist(a::cpoint(&c, t), *p);
            if !(d <= tol) {
                bad = true;
                break;
            }
            off = js::max(off, d);
            ts.push(t);
        }
        if bad || best.as_ref().is_some_and(|b| b.off <= off) {
            continue;
        }
        let per = a::period(&c);
        let n = ts.len().saturating_sub(1);
        if per != 0.0 {
            for i in 1..=n {
                ts[i] += per * js::round((ts[i - 1] - ts[i]) / per);
            }
        }
        let closed = per != 0.0 && n > 1 && dist(pts[0], pts[n]) <= tol;
        let inc = (if closed { ts[1] - ts[0] } else { ts[n] - ts[0] }) > 0.0;
        let mut mono = true;
        let mut i = 1;
        while i <= n - usize::from(closed) && mono {
            if (ts[i] - ts[i - 1]) * (if inc { 1.0 } else { -1.0 }) < -1e-9 {
                mono = false;
            }
            i += 1;
        }
        if !mono || (!closed && !((ts[n] - ts[0]).abs() > 0.0)) {
            continue;
        }
        let t = if closed {
            if inc { [ts[0], ts[0] + per] } else { [ts[0] - per, ts[0]] }
        } else if inc {
            [ts[0], ts[n]]
        } else {
            [ts[n], ts[0]]
        };
        best = Some(ExactEdge { c, off, rev: !inc, t });
    }
    best
}

/// One oriented use of a sewn edge: `{ e, fwd }`.
#[derive(Clone, Copy, Debug)]
pub struct OrientedEdge {
    pub e: usize,
    pub fwd: bool,
}

/// A face of a sewn shell (`step.shellOf`): its item, its loops of oriented edges and its sense.
#[derive(Clone, Debug)]
pub struct ShellFace {
    pub item: Item,
    pub loops: Vec<Vec<OrientedEdge>>,
    pub sense: bool,
}

/// An edge of a sewn shell: the run of points shared by its two faces and its end vertices.
#[derive(Clone, Debug)]
pub struct ShellEdge {
    pub pts: Vec<V3>,
    pub v0: usize,
    pub v1: usize,
}

/// A closed shell found by sewing.
#[derive(Clone, Debug)]
pub struct Shell {
    pub faces: Vec<ShellFace>,
    pub edges: Vec<ShellEdge>,
    pub verts: Vec<V3>,
}

/// The result of [`from_shell`].
#[derive(Clone, Debug)]
pub struct FromShell {
    pub brep: Brep,
    pub fitted: usize,
    pub exact: usize,
}

enum Raw {
    Seam,
    Edge { c: ACurve, t: [f64; 2], v: [usize; 2], rev: bool, fitted: bool },
}

/// `fromShell(sh, eps, tol)`: topology from a closed shell found by sewing. Each face's record is recognised from its
/// surface, else it is the free-form marker; an edge between two analytic faces gets its exact curve and its vertices
/// are put on the curves that meet there; any other edge is a B-spline through its points, marked fitted. A surface's own
/// seam (an edge used both ways by one face) is no edge. `None` when the result fails [`check`].
pub fn from_shell(sh: &Shell, eps: f64, tol: f64) -> Option<FromShell> {
    let recs: Vec<Rec> = sh
        .faces
        .iter()
        .map(|f| {
            let g = a::recognise(&f.item.surface);
            match (g.rec, g.map) {
                (Some(r), Some(_)) => Rec::Analytic(r),
                _ => Rec::Nurbs,
            }
        })
        .collect();
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); sh.edges.len()];
    for (k, f) in sh.faces.iter().enumerate() {
        for l in &f.loops {
            for oe in l {
                users.get_mut(oe.e)?.push(k);
            }
        }
    }
    let seam: Vec<bool> = users.iter().map(|u| u.len() == 2 && u[0] == u[1]).collect();
    let mut pos: Vec<V3> = sh.verts.clone();
    let mut raw: Vec<Raw> = Vec::new();
    for (i, e) in sh.edges.iter().enumerate() {
        if seam[i] {
            raw.push(Raw::Seam);
            continue;
        }
        let (fa, fb) = (*users[i].first()?, *users[i].get(1)?);
        let x = match (&recs[fa], &recs[fb]) {
            (Rec::Analytic(ra), Rec::Analytic(rb)) => exact_edge(ra, rb, &e.pts, eps, tol),
            _ => None,
        };
        if let Some(x) = x {
            raw.push(Raw::Edge { c: x.c, t: x.t, v: if x.rev { [e.v1, e.v0] } else { [e.v0, e.v1] }, rev: x.rev, fitted: false });
            continue;
        }
        // a fitted edge: the B-spline of degree 1 through the sewn edge's own points (no two the same point)
        let mut p2: Vec<V3> = Vec::new();
        for (k, p) in e.pts.iter().enumerate() {
            if k == 0 || dist(*p, e.pts[k - 1]) > 1e3 * eps {
                p2.push(*p);
            }
        }
        if p2.len() < 2 {
            return None;
        }
        let cv = cu::polyline(&p2).ok()?;
        let (d0, d1) = cu::domain(&cv);
        raw.push(Raw::Edge { c: a::bspline_curve(cv, 0.0), t: [d0, d1], v: [e.v0, e.v1], rev: false, fitted: true });
    }
    // a vertex where only exact edges meet is put on all of them (projected on each in turn until it rests)
    for v in 0..pos.len() {
        let at: Vec<&Raw> = raw.iter().filter(|e| matches!(e, Raw::Edge { v: ev, .. } if ev[0] == v || ev[1] == v)).collect();
        if at.is_empty() || at.iter().any(|e| matches!(e, Raw::Edge { fitted: true, .. })) {
            continue;
        }
        let mut p = pos[v];
        for _ in 0..60 {
            let mut q = [0.0; 3];
            for e in &at {
                if let Raw::Edge { c, .. } = e {
                    let x = a::cpoint(c, a::cparam(c, p));
                    for k in 0..3 {
                        q[k] += x[k] / at.len() as f64;
                    }
                }
            }
            let moved = dist(p, q);
            p = q;
            if moved <= eps * 1e-3 {
                break;
            }
        }
        pos[v] = p;
    }
    for e in raw.iter_mut() {
        let Raw::Edge { c, t, v, fitted, .. } = e else { continue };
        if *fitted {
            continue;
        }
        let per = a::period(c);
        let near = |p: V3, t0: f64| -> f64 {
            let mut x = a::cparam(c, p);
            if per != 0.0 {
                x += per * js::round((t0 - x) / per);
            }
            x
        };
        if v[0] == v[1] && per != 0.0 {
            let t0 = near(*pos.get(v[0])?, t[0]);
            *t = [t0, t0 + per];
        } else {
            *t = [near(*pos.get(v[0])?, t[0]), near(*pos.get(v[1])?, t[1])];
        }
        if !(t[1] > t[0]) {
            return None;
        }
    }
    let mut emap: HashMap<usize, usize> = HashMap::new();
    let mut vmap: HashMap<usize, usize> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut vertices: Vec<V3> = Vec::new();
    let mut vnew = |v: usize, vertices: &mut Vec<V3>| -> Option<usize> {
        if let Some(&i) = vmap.get(&v) {
            return Some(i);
        }
        let i = vertices.len();
        vertices.push(*pos.get(v)?);
        vmap.insert(v, i);
        Some(i)
    };
    for (i, e) in raw.iter().enumerate() {
        let Raw::Edge { c, t, v, .. } = e else { continue };
        emap.insert(i, edges.len());
        let v0 = vnew(v[0], &mut vertices)?;
        let v1 = vnew(v[1], &mut vertices)?;
        edges.push(Edge { c: c.clone(), t: *t, v: [v0, v1] });
    }
    let mut faces: Vec<Face> = Vec::new();
    for (k, f) in sh.faces.iter().enumerate() {
        let mut loops: Vec<Vec<i64>> = Vec::new();
        for l in &f.loops {
            let mut ces: Vec<i64> = Vec::new();
            for oe in l {
                if *seam.get(oe.e)? {
                    continue;
                }
                let Some(Raw::Edge { rev, .. }) = raw.get(oe.e) else { return None };
                let ne = *emap.get(&oe.e)? as i64 + 1;
                ces.push(ne * if oe.fwd != *rev { 1 } else { -1 });
            }
            loops.extend(split_loops(&ces, &edges));
        }
        let mut out: i32 = if f.sense { 1 } else { -1 };
        if let Rec::Analytic(rk) = &recs[k] {
            // which way the record's own normal points, against the patch's (the same all over the patch)
            let sf = &f.item.surface;
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let u = ua + (ub - ua) * 0.37;
            let v = va + (vb - va) * 0.41;
            if dot(s::normal(sf, u, v), a::normal_at(rk, s::point(sf, u, v))) < 0.0 {
                out = -out;
            }
        }
        faces.push(Face { s: k, out, loops });
    }
    let brep = Brep { surfaces: recs, vertices, edges, faces, sig: None, tol: None };
    if !check(&brep).ok {
        return None;
    }
    let fitted = brep.edges.iter().filter(|e| matches!(e.c, ACurve::Bspline(_))).count();
    let exact = brep.edges.len() - fitted;
    Some(FromShell { brep, fitted, exact })
}

/// `splitLoops(ces, edges)`: co-edges left after a surface's own seam is taken out of a bound, cut into the closed loops
/// they form (each runs on until it is back at the vertex it started from).
pub fn split_loops(ces: &[i64], edges: &[Edge]) -> Vec<Vec<i64>> {
    let mut out: Vec<Vec<i64>> = Vec::new();
    let mut cur: Vec<i64> = Vec::new();
    let mut start = usize::MAX;
    for &ce in ces {
        let Some(e) = edges.get(ce_edge(ce)) else { continue };
        let (aa, bb) = if ce_fwd(ce) { (e.v[0], e.v[1]) } else { (e.v[1], e.v[0]) };
        if cur.is_empty() {
            start = aa;
        }
        cur.push(ce);
        if bb == start {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `notAnalytic(brep)`: `None` when every face and edge is analytic (the exact Boolean and the exact measures apply),
/// else why not.
pub fn not_analytic(brep: &Brep) -> Option<&'static str> {
    if brep.surfaces.iter().any(|r| matches!(r, Rec::Nurbs)) {
        Some("surface_other")
    } else if brep.edges.iter().any(|e| matches!(e.c, ACurve::Bspline(_))) {
        Some("edge_fitted")
    } else {
        None
    }
}

// ------------------------------------------------------------------------------------------------ untrusted input

/// `sigOf(item)`: a fingerprint of a face's surface and polygon trim (32-bit FNV-1a over the numbers' bytes).
pub fn sig_of(item: &Item) -> i64 {
    sig_now(item)
}

/// `sigNow(item)`: the fingerprint, computed (the JS caches it per surface object; the function is pure).
pub fn sig_now(item: &Item) -> i64 {
    let mut h: u32 = 0x811c9dc5;
    let mut num = |x: f64| {
        // (−0 is written to a file as 0: both count as 0)
        let x = if x == 0.0 { 0.0 } else { x };
        for b in x.to_le_bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x01000193);
        }
    };
    let sf = &item.surface;
    num(sf.deg_u as f64);
    num(sf.deg_v as f64);
    sf.knots_u.iter().for_each(|x| num(*x));
    sf.knots_v.iter().for_each(|x| num(*x));
    for row in &sf.cvs {
        for p in row {
            num(p[0]);
            num(p[1]);
            num(p[2]);
        }
    }
    if let Some(w) = &sf.w {
        for row in w {
            row.iter().for_each(|x| num(*x));
        }
    }
    if let Some(tr) = &item.trim {
        num(tr.outer.as_ref().map_or(-1.0, |o| o.len() as f64));
        let empty: Vec<[f64; 2]> = Vec::new();
        for l in std::iter::once(tr.outer.as_ref().unwrap_or(&empty)).chain(tr.holes.iter()) {
            num(l.len() as f64);
            for p in l {
                num(p[0]);
                num(p[1]);
            }
        }
    }
    h as i64
}

/// `withSig(brep, items)`: the topology with one fingerprint per face.
pub fn with_sig(brep: &Brep, items: &[Item]) -> Brep {
    Brep { sig: Some(items.iter().map(sig_of).collect()), ..brep.clone() }
}

/// `Number.isInteger(x)` on a JSON value (an integral float counts, as `1.0` is `1` in JS).
fn int(x: &Value) -> Option<i64> {
    if let Some(i) = x.as_i64() {
        return Some(i);
    }
    let f = x.as_f64()?;
    if f.is_finite() && f == f.trunc() && f.abs() < 9.0e15 { Some(f as i64) } else { None }
}

fn fin(x: &Value) -> Option<f64> {
    x.as_f64().filter(|v| v.is_finite())
}
fn vec3(p: &Value) -> Option<V3> {
    let arr = p.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([fin(&arr[0])?, fin(&arr[1])?, fin(&arr[2])?])
}
fn unit(p: &Value) -> Option<V3> {
    let q = vec3(p)?;
    if (len(q) - 1.0).abs() < 1e-9 { Some(norm(q)) } else { None }
}

fn clean_rec(r: &Value) -> Option<Rec> {
    if !r.is_object() {
        return None;
    }
    let kind = r["kind"].as_str().unwrap_or("");
    if kind == "nurbs" {
        return Some(Rec::Nurbs);
    }
    let o = vec3(&r["o"])?;
    let x = unit(&r["x"])?;
    let y = unit(&r["y"])?;
    if dot(x, y).abs() > 1e-9 {
        return None;
    }
    let z = cross(x, y);
    match kind {
        "plane" => Some(Rec::Analytic(ASurf::plane(o, x, y, z))),
        "cylinder" | "sphere" => {
            let rr = fin(&r["r"]).filter(|v| *v > 0.0)?;
            Some(Rec::Analytic(if kind == "cylinder" { ASurf::cylinder(o, x, y, z, rr) } else { ASurf::sphere(o, x, y, z, rr) }))
        }
        "cone" => {
            let aa = fin(&r["a"]).filter(|v| *v > 1e-6 && *v < PI / 2.0 - 1e-6)?;
            Some(Rec::Analytic(ASurf::cone(o, x, y, z, aa)))
        }
        "torus" => {
            let big = fin(&r["R"])?;
            let rr = fin(&r["r"])?;
            if !(rr > 0.0 && big > rr) {
                return None;
            }
            let pc = fin(&r["pc"]).unwrap_or(0.0);
            Some(Rec::Analytic(ASurf::torus(o, x, y, z, big, rr, pc)))
        }
        _ => None,
    }
}

fn clean_curve(c: &Value) -> Option<ACurve> {
    if !c.is_object() {
        return None;
    }
    match c["kind"].as_str().unwrap_or("") {
        "line" => {
            let p = vec3(&c["p"])?;
            let d = unit(&c["d"])?;
            Some(ACurve::Line { p, d })
        }
        "ssi" => {
            // the formula's two surfaces and which rulings / root; the record is rebuilt (its scale is ours, not the file's)
            let ra = clean_rec(&c["a"])?.analytic().copied()?;
            let rb = clean_rec(&c["b"])?.analytic().copied()?;
            if !matches!(ra.kind, SurfKind::Cylinder | SurfKind::Cone)
                || !matches!(rb.kind, SurfKind::Plane | SurfKind::Cylinder | SurfKind::Cone | SurfKind::Sphere)
            {
                return None;
            }
            let sg = c["sg"].as_f64()?;
            if sg != 1.0 && sg != -1.0 {
                return None;
            }
            match c["mode"].as_str().unwrap_or("") {
                "full" => Some(a::ssi_curve(ra, rb, sg, SsiMode::Full, 0.0, 0.0, 0.0, 0.0)),
                "loop" => {
                    let m = fin(&c["m"])?;
                    let d = fin(&c["d"]).filter(|d| *d > 0.0 && *d <= PI)?;
                    Some(a::ssi_curve(ra, rb, 1.0, SsiMode::Loop, m, d, 0.0, 0.0))
                }
                "open" => {
                    let lo = fin(&c["lo"])?;
                    let hi = fin(&c["hi"])?;
                    if rb.kind == SurfKind::Plane && ra.kind == SurfKind::Cone && hi > lo && hi - lo <= TAU * (1.0 + 1e-12) {
                        Some(a::ssi_curve(ra, rb, 1.0, SsiMode::Open, 0.0, 0.0, lo, hi))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        "bspline" => {
            // fitted: false (0.12 phase 3) = a patch's own iso-curve, in closed form
            let cv = curve_from_json(&c["curve"], 4096)?;
            let dev = fin(&c["dev"]).filter(|d| *d >= 0.0).unwrap_or(0.0);
            let mut r = a::bspline_curve(cv, dev);
            if c["fitted"].as_bool() == Some(false) {
                if let ACurve::Bspline(q) = &mut r {
                    q.fitted = false;
                    q.dev = 0.0;
                }
            }
            Some(r)
        }
        k @ ("circle" | "ellipse") => {
            let cc = vec3(&c["c"])?;
            let x = unit(&c["x"])?;
            let y = unit(&c["y"])?;
            let (ra, rb) = (fin(&c["a"])?, fin(&c["b"])?);
            if dot(x, y).abs() > 1e-9 || !(ra > 0.0) || !(rb > 0.0) || (k == "circle" && ra != rb) {
                return None;
            }
            Some(if k == "circle" { ACurve::Circle { c: cc, x, y, a: ra, b: rb } } else { ACurve::Ellipse { c: cc, x, y, a: ra, b: rb } })
        }
        _ => None,
    }
}

/// A NURBS curve from its JSON (`cleanCurve` with `maxCvs`); `None` for anything it refuses.
pub fn curve_from_json(v: &Value, max_cvs: usize) -> Option<Curve> {
    let deg = int(&v["deg"])?;
    let knots: Vec<f64> = v["knots"].as_array()?.iter().map(fin).collect::<Option<Vec<_>>>()?;
    let cvs: Vec<V3> = v["cvs"].as_array()?.iter().map(vec3).collect::<Option<Vec<_>>>()?;
    let w: Option<Vec<f64>> = match v.get("w") {
        Some(Value::Array(ws)) => Some(ws.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()),
        _ => None,
    };
    cu::clean_curve(deg, &knots, &cvs, w.as_deref(), max_cvs, cu::MAX_DEG).ok()
}

fn fitted_flag(c: &ACurve) -> bool {
    match c {
        ACurve::Bspline(q) => q.fitted,
        _ => true,
    }
}

/// `cleanBrep(x, items)`: untrusted topology for the faces `items`: shapes and caps first, then that it is the topology OF
/// THESE FACES — the fingerprints match, every record is the item's own surface (recognised again from its NURBS), every
/// edge lies on both of its faces' surfaces and ends at its vertices, every edge is used once each way and the loops
/// close. Anything else → `None` (the solid stays, without exact topology).
pub fn clean_brep(x: &Value, items: &[Item]) -> Option<Brep> {
    if !x.is_object() || int(&x["v"]) != Some(1) {
        return None;
    }
    let (xs, xv, xe, xf, xg) =
        (x["surfaces"].as_array()?, x["vertices"].as_array()?, x["edges"].as_array()?, x["faces"].as_array()?, x["sig"].as_array()?);
    if xf.len() != items.len() || xg.len() != items.len() || xs.len() > items.len() || xv.len() > MAX_VERTICES || xe.len() > MAX_EDGES {
        return None;
    }
    let surfaces: Vec<Rec> = xs.iter().map(clean_rec).collect::<Option<Vec<_>>>()?;
    let vertices: Vec<V3> = xv.iter().map(vec3).collect::<Option<Vec<_>>>()?;
    let mut edges: Vec<Edge> = Vec::new();
    for e in xe {
        let c = clean_curve(&e["c"])?;
        let ta = e["t"].as_array()?;
        if ta.len() != 2 {
            return None;
        }
        let (t0, t1) = (fin(&ta[0])?, fin(&ta[1])?);
        if !(t1 > t0) {
            return None;
        }
        let va = e["v"].as_array()?;
        if va.len() != 2 {
            return None;
        }
        let mut v = [0usize; 2];
        for k in 0..2 {
            let n = int(&va[k])?;
            if n < 0 || n as usize >= vertices.len() {
                return None;
            }
            v[k] = n as usize;
        }
        if a::period(&c) != 0.0 && t1 - t0 > TAU * (1.0 + 1e-12) {
            return None;
        }
        if let ACurve::Ssi(q) = &c {
            if q.mode == SsiMode::Open && !(t0 > q.lo && t1 < q.hi) {
                return None;
            }
        }
        if let ACurve::Bspline(q) = &c {
            let (da, db) = cu::domain(&q.curve);
            if t0 < da - 1e-12 || t1 > db + 1e-12 {
                return None;
            }
        }
        edges.push(Edge { c, t: [t0, t1], v });
    }
    let mut coedges = 0usize;
    let mut faces: Vec<Face> = Vec::new();
    for f in xf {
        if !f.is_object() {
            return None;
        }
        let si = int(&f["s"])?;
        let out = int(&f["out"])?;
        let lps = f["loops"].as_array()?;
        if si < 0 || si as usize >= surfaces.len() || (out != 1 && out != -1) || lps.len() > MAX_FACE_LOOPS {
            return None;
        }
        let mut loops: Vec<Vec<i64>> = Vec::new();
        for l in lps {
            let la = l.as_array()?;
            if la.is_empty() {
                return None;
            }
            coedges += la.len();
            if coedges > 2 * edges.len() {
                return None;
            }
            let mut lp = Vec::new();
            for ce in la {
                let n = int(ce)?;
                if n == 0 || n.unsigned_abs() as usize > edges.len() {
                    return None;
                }
                lp.push(n);
            }
            loops.push(lp);
        }
        faces.push(Face { s: si as usize, out: out as i32, loops });
    }
    let sig: Vec<i64> = xg.iter().map(|n| int(n).unwrap_or(-1)).collect();
    let tol_in = fin(&x["tol"]).filter(|t| *t > 0.0);
    let brep = Brep { surfaces, vertices, edges, faces, sig: Some(sig), tol: tol_in };
    if !check(&brep).ok {
        return None;
    }
    let mut size = bbox_of(&brep).2;
    for it in items {
        size = js::max(size, s::size(&it.surface));
    }
    let tol = VALID_REL * size;
    // a fitted edge runs through sewn points: it is on its faces within the sewing's tolerance, not within rounding
    let loose = js::max(js::max(tol, 1e-4 * size), 4.0 * brep.tol.unwrap_or(0.05));
    let tol_of = |e: &Edge| if matches!(e.c, ACurve::Bspline(_)) && fitted_flag(&e.c) { loose } else { tol };
    let mixed = brep.edges.iter().any(|e| matches!(e.c, ACurve::Bspline(_)) && fitted_flag(&e.c))
        || (not_analytic(&brep).is_some() && !brep.edges.iter().any(|e| matches!(e.c, ACurve::Bspline(_))));
    let sigs = brep.sig.clone().unwrap_or_default();
    for (i, it) in items.iter().enumerate() {
        if sigs.get(i).copied() != Some(sig_of(it)) {
            return None;
        }
        let g = a::recognise(&it.surface);
        let rec = brep.surfaces.get(brep.faces[i].s)?;
        let free = matches!(rec, Rec::Nurbs);
        match rec {
            Rec::Nurbs => {
                if g.rec.is_some() && g.map.is_some() {
                    return None;
                }
            }
            Rec::Analytic(ra) => {
                let (Some(gr), Some(_)) = (&g.rec, &g.map) else { return None };
                if a::same_surface(gr, ra, tol) == 0 {
                    return None;
                }
            }
        }
        for l in &brep.faces[i].loops {
            for &ce in l {
                let e = edge_of(&brep, ce)?;
                for fr in [0.0, 0.37, 1.0] {
                    let p = a::cpoint(&e.c, e.t[0] + (e.t[1] - e.t[0]) * fr);
                    let d = match rec {
                        Rec::Nurbs => s::closest_point(&it.surface, p, None).3,
                        Rec::Analytic(ra) => a::sdist(ra, p),
                    };
                    let lim = if free && fitted_flag(&e.c) { loose } else { tol_of(e) };
                    if d > lim {
                        return None;
                    }
                }
            }
        }
    }
    for e in &brep.edges {
        let lim = if mixed { loose } else { tol };
        if dist(a::cpoint(&e.c, e.t[0]), brep.vertices[e.v[0]]) > lim || dist(a::cpoint(&e.c, e.t[1]), brep.vertices[e.v[1]]) > lim {
            return None;
        }
    }
    Some(brep)
}

// ------------------------------------------------------------------------------------------------ the topology as JSON

fn rec_json(r: &Rec) -> Value {
    use serde_json::json;
    match r {
        Rec::Nurbs => json!({ "kind": "nurbs" }),
        Rec::Analytic(q) => match q.kind {
            SurfKind::Plane => json!({ "kind": "plane", "o": q.o, "x": q.x, "y": q.y, "n": q.n }),
            SurfKind::Cylinder => json!({ "kind": "cylinder", "o": q.o, "x": q.x, "y": q.y, "z": q.z, "r": q.r }),
            SurfKind::Cone => json!({ "kind": "cone", "o": q.o, "x": q.x, "y": q.y, "z": q.z, "a": q.a }),
            SurfKind::Sphere => json!({ "kind": "sphere", "o": q.o, "x": q.x, "y": q.y, "z": q.z, "r": q.r }),
            SurfKind::Torus => json!({ "kind": "torus", "o": q.o, "x": q.x, "y": q.y, "z": q.z, "R": q.big_r, "r": q.r, "pc": q.pc }),
        },
    }
}

fn curve_rec_json(c: &ACurve) -> Value {
    use serde_json::json;
    match c {
        ACurve::Line { p, d } => json!({ "kind": "line", "p": p, "d": d }),
        ACurve::Circle { c: cc, x, y, a: ra, b } => json!({ "kind": "circle", "c": cc, "x": x, "y": y, "a": ra, "b": b }),
        ACurve::Ellipse { c: cc, x, y, a: ra, b } => json!({ "kind": "ellipse", "c": cc, "x": x, "y": y, "a": ra, "b": b }),
        ACurve::Ssi(q) => {
            let mode = match q.mode {
                SsiMode::Full => "full",
                SsiMode::Loop => "loop",
                SsiMode::Open => "open",
            };
            let mut o =
                json!({ "kind": "ssi", "a": rec_json(&Rec::Analytic(q.a)), "b": rec_json(&Rec::Analytic(q.b)), "sg": q.sg, "mode": mode });
            if let Some(m) = o.as_object_mut() {
                match q.mode {
                    SsiMode::Loop => {
                        m.insert("m".into(), json!(q.m));
                        m.insert("d".into(), json!(q.d));
                    }
                    SsiMode::Open => {
                        m.insert("lo".into(), json!(q.lo));
                        m.insert("hi".into(), json!(q.hi));
                    }
                    SsiMode::Full => {}
                }
            }
            o
        }
        ACurve::Bspline(q) => json!({
            "kind": "bspline",
            "curve": { "deg": q.curve.deg, "knots": q.curve.knots, "cvs": q.curve.cvs, "w": q.curve.w },
            "fitted": q.fitted, "dev": q.dev, "sc": q.sc,
        }),
    }
}

/// The topology as the JSON `clean_brep` reads back (`{ v: 1, surfaces, vertices, edges: [{ c, t, v }], faces: [{ s, out, loops }],
/// sig, tol }`): what a solid's `brep` is written as.
pub fn brep_to_json(b: &Brep) -> Value {
    use serde_json::json;
    let mut o = json!({
        "v": 1,
        "surfaces": b.surfaces.iter().map(rec_json).collect::<Vec<_>>(),
        "vertices": b.vertices,
        "edges": b.edges.iter().map(|e| json!({ "c": curve_rec_json(&e.c), "t": e.t, "v": e.v })).collect::<Vec<_>>(),
        "faces": b.faces.iter().map(|f| json!({ "s": f.s, "out": f.out, "loops": f.loops })).collect::<Vec<_>>(),
        "sig": b.sig,
    });
    if let (Some(m), Some(t)) = (o.as_object_mut(), b.tol) {
        m.insert("tol".into(), json!(t));
    }
    o
}
