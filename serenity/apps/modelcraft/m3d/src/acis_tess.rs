//! acis/tess.js — the faces of decoded ACIS bodies → triangles for display (cc-acis, docs/ACIS-READER.md § 5–6).
//! Ported from `modelcraft-v0.16.0/app/acis/tess.js` (shipped unchanged by CadCraft, ModelCraft and PartCraft), plus the
//! 0.17.0 change that alters results (a cone face's row step has a floor of 1/64 of the solid's size), on
//! [`crate::acis_geom`] (`geom.js`) and [`crate::acis_cdt`] (`cdt.js`).
//!
//! Every edge is sampled once and shared by the faces on both sides, so a closed shell stays closed. Faces are laid out
//! flat in their surface's own (u, v), checked against their edges, triangulated there (constrained Delaunay, with extra
//! points inside on curved surfaces) and mapped back.
//!
//! What it runs on is a [`Dec`]: the records `model.js` `decode()` makes from a SAT / SAB token list (bodies, lumps,
//! shells, faces, loops, coedges, edges, vertices, points, transforms, surfaces and curves). The tokeniser and the
//! decoder are [`crate::acis_tokens`] and [`crate::acis_model`] (`decode` builds the `Dec`); `index.js` is [`crate::acis_read`].
//!
//! Where the JS would throw a TypeError (an ellipse edge whose major axis lies along its normal: `unit()` is null and
//! `cross` reads it) the port returns [`AcisError::Type`]. Where a JS loop would never end on an infinite angle the port
//! stops (the angle is left as it is).

#![allow(clippy::chunks_exact_to_as_chunks)] // index lists of three are walked as the JS does, whatever their length

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::acis_cdt::cdt;
use crate::acis_geom::{
    AcisCurve, AcisSurface, Surf, SurfType, TAU, add, bs_eval, bs_transposed, cross, dist, dot, len, mul, sub, surface_of, unit,
};
use crate::js;
use crate::jsmath::JsMath;

pub type V3 = [f64; 3];

/// 7.5°, the apps' own circles (48 a turn).
const STEP: f64 = core::f64::consts::PI / 24.0;
const DEG: f64 = core::f64::consts::PI / 180.0;
/// coedges in one loop
const MAX_LOOP: usize = 100_000;
/// faces / loops / lumps followed along their next pointers
const MAX_CHAIN: usize = 1_000_000;
/// grid cells looked at in one face
const MAX_GRID: f64 = 200_000.0;

/// What the JS would throw (a TypeError).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcisError {
    Type,
}

// ---------------------------------------------------------------------------------------------------- the decoded model

#[derive(Clone, Debug, PartialEq)]
pub struct BodyRec {
    pub i: i64,
    pub lump: i64,
    pub wire: i64,
    pub transform: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LumpRec {
    pub next: i64,
    pub shell: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShellRec {
    pub next: i64,
    pub subshell: i64,
    pub face: i64,
    pub wire: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SubshellRec {
    pub parent: i64,
    pub sibling: i64,
    pub child: i64,
    pub face: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRec {
    pub next: i64,
    pub loop_: i64,
    pub shell: i64,
    pub subshell: i64,
    pub surface: i64,
    pub reversed: bool,
    pub double: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LoopRec {
    pub next: i64,
    pub coedge: i64,
    pub face: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CoedgeRec {
    pub next: i64,
    pub prev: i64,
    pub partner: i64,
    pub edge: i64,
    pub reversed: bool,
    pub owner: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeRec {
    pub v0: i64,
    pub v1: i64,
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    pub coedge: i64,
    pub curve: i64,
    pub reversed: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct VertexRec {
    pub edge: i64,
    pub point: i64,
}
/// p' = s · (p · M) + t, M the rows (docs § 4).
#[derive(Clone, Debug, PartialEq)]
pub struct TransformRec {
    pub rows: [V3; 3],
    pub t: V3,
    pub s: f64,
}

/// One decoded record.
#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    Body(BodyRec),
    Lump(LumpRec),
    Shell(ShellRec),
    Subshell(SubshellRec),
    Face(FaceRec),
    Loop(LoopRec),
    Coedge(CoedgeRec),
    Edge(EdgeRec),
    Vertex(VertexRec),
    Point(V3),
    Transform(TransformRec),
    Surface(AcisSurface),
    Curve(AcisCurve),
    /// A record of a kind the decoder does not read.
    Other {
        kind: String,
        name: String,
    },
}

/// What `decode(tok)` returns plus `resabs`: `records[i]` is the save identifier of record i (None: no record),
/// `objs[i]` what `get(i)` makes of it (None: could not be read), `bodies` every record named `body`.
#[derive(Clone, Debug, Default)]
pub struct Dec {
    pub records: Vec<Option<String>>,
    pub objs: Vec<Option<Geo>>,
    pub bodies: Vec<BodyRec>,
    pub resabs: Option<f64>,
}

impl Dec {
    /// The JS `get(i, want)`: record i when it exists and its kind (the last word of its save identifier) is one of
    /// `want` (any kind when `want` is empty).
    pub fn get(&self, i: i64, want: &[&str]) -> Option<&Geo> {
        let idx = usize::try_from(i).ok()?;
        let name = self.records.get(idx)?.as_ref()?;
        if name.is_empty() {
            return None;
        }
        let leaf = name.rsplit('-').next().unwrap_or("");
        if !want.is_empty() && !want.contains(&leaf) {
            return None;
        }
        self.objs.get(idx)?.as_ref()
    }
    fn lump(&self, i: i64) -> Option<&LumpRec> {
        match self.get(i, &["lump"]) {
            Some(Geo::Lump(b)) => Some(b),
            _ => None,
        }
    }
    fn shell(&self, i: i64) -> Option<&ShellRec> {
        match self.get(i, &["shell"]) {
            Some(Geo::Shell(b)) => Some(b),
            _ => None,
        }
    }
    fn subshell(&self, i: i64) -> Option<&SubshellRec> {
        match self.get(i, &["subshell"]) {
            Some(Geo::Subshell(b)) => Some(b),
            _ => None,
        }
    }
    fn face(&self, i: i64) -> Option<&FaceRec> {
        match self.get(i, &["face"]) {
            Some(Geo::Face(b)) => Some(b),
            _ => None,
        }
    }
    fn loop_(&self, i: i64) -> Option<&LoopRec> {
        match self.get(i, &["loop"]) {
            Some(Geo::Loop(b)) => Some(b),
            _ => None,
        }
    }
    fn coedge(&self, i: i64) -> Option<&CoedgeRec> {
        match self.get(i, &["coedge"]) {
            Some(Geo::Coedge(b)) => Some(b),
            _ => None,
        }
    }
    fn edge(&self, i: i64) -> Option<&EdgeRec> {
        match self.get(i, &["edge"]) {
            Some(Geo::Edge(b)) => Some(b),
            _ => None,
        }
    }
    fn surface(&self, i: i64) -> Option<&AcisSurface> {
        match self.get(i, &["surface"]) {
            Some(Geo::Surface(b)) => Some(b),
            _ => None,
        }
    }
    fn curve(&self, i: i64) -> Option<&AcisCurve> {
        match self.get(i, &["curve"]) {
            Some(Geo::Curve(b)) => Some(b),
            _ => None,
        }
    }
    fn transform(&self, i: i64) -> Option<&TransformRec> {
        match self.get(i, &["transform"]) {
            Some(Geo::Transform(b)) => Some(b),
            _ => None,
        }
    }
    fn point_of(&self, vi: i64) -> Option<V3> {
        let v = match self.get(vi, &["vertex"]) {
            Some(Geo::Vertex(v)) => v,
            _ => return None,
        };
        match self.get(v.point, &["point"]) {
            Some(Geo::Point(p)) => Some(*p),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------------------------------- quality

/// A quality as asked for: nothing (JS `undefined` / `null`), one of the three names, or limits.
#[derive(Clone, Debug, PartialEq)]
pub enum QualityIn {
    None,
    /// 'coarse' | 'normal' | 'fine'; any other word is taken as 'normal'
    Name(String),
    /// angle (degrees between neighbouring facets), sag (largest distance from the true face, file units), sagRel (share
    /// of the body's size), maxEdge (0 = none); anything not a positive finite number counts as 0
    Custom {
        angle: f64,
        sag: f64,
        sag_rel: f64,
        max_edge: f64,
    },
}

/// A quality as the mesher uses it. `legacy` is Normal with no other limit: every code path then runs exactly as before
/// MW.88 (same triangles on every body).
#[derive(Clone, Debug, PartialEq)]
pub struct Q {
    pub step: f64,
    pub sag: f64,
    pub sag_rel: f64,
    pub max_edge: f64,
    pub legacy: bool,
    pub name: String,
}

/// The quality as plain numbers for a report / a setting.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityInfo {
    pub name: String,
    pub angle: f64,
    pub sag: f64,
    pub sag_rel: f64,
    pub max_edge: f64,
}

fn quality_named(name: &str) -> Option<f64> {
    match name {
        "coarse" => Some(15.0),
        "normal" => Some(7.5),
        "fine" => Some(3.75),
        _ => None,
    }
}

/// `resolveQuality(q, stepOpt)`.
pub fn resolve_quality(q: &QualityIn, step_opt: Option<f64>) -> Q {
    let step_def = step_opt.unwrap_or(STEP);
    let num = |x: f64| if x.is_finite() && x > 0.0 { x } else { 0.0 };
    let (name, angle, sag, sag_rel, max_edge) = match q {
        QualityIn::None => {
            return Q { step: step_def, sag: 0.0, sag_rel: 0.0, max_edge: 0.0, legacy: true, name: "normal".to_string() };
        }
        QualityIn::Name(n) => {
            let name = if quality_named(n).is_some() { n.as_str() } else { "normal" };
            (name.to_string(), num(quality_named(name).unwrap_or(7.5)), 0.0, 0.0, 0.0)
        }
        QualityIn::Custom { angle, sag, sag_rel, max_edge } => (String::new(), num(*angle), num(*sag), num(*sag_rel), num(*max_edge)),
    };
    // no angle given: no angle limit (at most 90° between neighbouring facets, four to a turn)
    let mut o = Q {
        step: js::min(core::f64::consts::FRAC_PI_2, if angle != 0.0 { angle * DEG } else { core::f64::consts::FRAC_PI_2 }),
        sag,
        sag_rel,
        max_edge,
        legacy: false,
        name,
    };
    o.legacy = o.sag == 0.0 && o.sag_rel == 0.0 && o.max_edge == 0.0 && (o.step - step_def).abs() < 1e-12;
    if o.name == "normal" && step_opt.is_some() {
        o.step = step_def;
        o.legacy = true;
    }
    o
}

/// `describeQuality(Q)`.
pub fn describe_quality(q: &Q) -> QualityInfo {
    let angle = js::str_num(&js::to_fixed(q.step / DEG, 4));
    QualityInfo {
        name: if q.name.is_empty() { "custom".to_string() } else { q.name.clone() },
        angle,
        sag: q.sag,
        sag_rel: q.sag_rel,
        max_edge: q.max_edge,
    }
}

/// One step coarser, for the triangle limit: Fine → Normal → Coarse, then every limit 1.5 times looser.
fn coarser(q: &Q) -> Q {
    if q.name == "fine" {
        return resolve_quality(&QualityIn::Name("normal".to_string()), None);
    }
    if q.name == "normal" {
        return resolve_quality(&QualityIn::Name("coarse".to_string()), None);
    }
    let k = 1.5;
    Q {
        step: js::min(core::f64::consts::FRAC_PI_2, q.step * k),
        sag: q.sag * k,
        sag_rel: q.sag_rel * k,
        max_edge: q.max_edge * k,
        legacy: false,
        name: String::new(),
    }
}

// ---------------------------------------------------------------------------------------------------- results

/// One face of a mesh: its surface type, whether it is flat and (planar faces) its 3D rings, outer first, per region.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshFace {
    pub surface: String,
    pub planar: bool,
    pub loops: Option<Vec<Vec<Vec<V3>>>>,
}

/// One body's mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// x y z …
    pub positions: Vec<f64>,
    pub triangles: Vec<u32>,
    /// per triangle
    pub face_of: Vec<u32>,
    pub faces: Vec<MeshFace>,
    pub closed: bool,
    pub sheet: bool,
    /// closed only
    pub volume: Option<f64>,
    pub area: f64,
    /// x0, y0, z0, x1, y1, z1
    pub box_: [f64; 6],
}

/// The result of [`tessellate`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tess {
    pub bodies: Vec<Mesh>,
    /// `reason|what` → n, in the order first met
    pub not_drawn: Vec<(String, usize)>,
    pub faces: usize,
    pub drawn: usize,
    pub triangles: i64,
    /// Only when a quality was asked for: the triangle limit made it step down.
    pub limited: Option<bool>,
    pub used: Option<QualityInfo>,
    pub asked: Option<QualityInfo>,
}

impl Tess {
    /// How many of `reason|what` were not drawn (0 when none).
    pub fn not_drawn_count(&self, key: &str) -> usize {
        self.not_drawn.iter().find(|(k, _)| k == key).map_or(0, |x| x.1)
    }
}

/// The options of [`tessellate`].
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// default 2 000 000
    pub max_triangles: Option<f64>,
    /// radians; default 7.5°
    pub step: Option<f64>,
    pub quality: QualityIn,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { max_triangles: None, step: None, quality: QualityIn::None }
    }
}

fn miss(nd: &mut Vec<(String, usize)>, reason: &str, what: &str) {
    let key = format!("{reason}|{what}");
    match nd.iter_mut().find(|(k, _)| *k == key) {
        Some(e) => e.1 += 1,
        None => nd.push((key, 1)),
    }
}

/// `tessellate(dec, opts)`.
pub fn tessellate(dec: &Dec, opts: &Opts) -> Result<Tess, AcisError> {
    let max_tris = opts.max_triangles.unwrap_or(2_000_000.0);
    let mut q = resolve_quality(&opts.quality, opts.step);
    if opts.quality == QualityIn::None {
        return tessellate_once(dec, opts, &q, false);
    }
    // a quality was asked for: mesh it; only when the triangle limit cut faces off, step the quality down (by the quick
    // count) until the whole thing fits, and mesh again: nothing is dropped
    let asked = describe_quality(&q);
    let mut res = tessellate_once(dec, opts, &q, false)?;
    let mut limited = false;
    if res.not_drawn_count("too_many|") > 0 {
        let mut stepped = false;
        let mut i = 0;
        while i < 16 && estimate(dec, &q)? as f64 > max_tris {
            let c = coarser(&q);
            if c.step == q.step && c.sag == q.sag && c.sag_rel == q.sag_rel && c.max_edge == q.max_edge {
                break;
            }
            q = c;
            stepped = true;
            i += 1;
        }
        limited = true;
        if stepped {
            res = tessellate_once(dec, opts, &q, false)?;
        }
    }
    res.limited = Some(limited);
    res.used = Some(describe_quality(&q));
    res.asked = Some(asked);
    Ok(res)
}

/// A quick triangle count for a quality, without meshing (edges are sampled, faces counted; no triangulation).
pub fn estimate(dec: &Dec, q: &Q) -> Result<i64, AcisError> {
    let r = tessellate_once(dec, &Opts { max_triangles: Some(f64::INFINITY), step: None, quality: QualityIn::None }, q, true)?;
    Ok(r.triangles)
}

/// `estimate(dec, quality)` for a quality as asked for.
pub fn estimate_in(dec: &Dec, quality: &QualityIn) -> Result<i64, AcisError> {
    estimate(dec, &resolve_quality(quality, None))
}

// ---------------------------------------------------------------------------------------------------- the mesher

struct Qual<'a> {
    q: &'a Q,
    sag_abs: f64,
    dry: bool,
    /// the size of the whole thing (for tolerances), as `tessellate` measures it
    size: f64,
}

impl Qual<'_> {
    /// The angular step (radians) a circle of radius r needs: the angle, the sag (2·acos(1 − s/r)), the longest edge. ks:
    /// the facets of a face are not only the neighbours on a circle but also the diagonals across a grid, so a face's sag
    /// step is divided by ks and its longest-edge step by ke; a plain circle (an edge) uses 1 / 1.
    fn rad_step(&self, r: f64, ks: f64, ke: f64) -> f64 {
        let mut st = self.q.step;
        if r > 0.0 {
            if self.sag_abs > 0.0 {
                st = js::min(st, 2.0 * js::max(-1.0, 1.0 - js::min(2.0, self.sag_abs / (ks * ks * r))).jacos());
            }
            if self.q.max_edge > 0.0 {
                st = js::min(st, self.q.max_edge / (ke * r));
            }
        }
        js::max(st, 1e-3)
    }
}

enum Sample {
    Pts(Vec<V3>),
    Why(String, String),
}

struct Sampler<'a> {
    dec: &'a Dec,
    qual: &'a Qual<'a>,
    step: f64,
    tol: f64,
    size: f64,
    edge_hint: RefCell<HashMap<i64, f64>>,
    cache: RefCell<HashMap<i64, Sample>>,
}

fn why(w: &str, what: &str) -> Sample {
    Sample::Why(w.to_string(), what.to_string())
}

/// The radius of the circle through three points (Infinity when they are in line).
fn circum_r(a: V3, b: V3, c: V3) -> f64 {
    let (ab, bc, ca) = (dist(a, b), dist(b, c), dist(c, a));
    let cr = len(cross(sub(b, a), sub(c, a)));
    if cr < 1e-300 { f64::INFINITY } else { (ab * bc * ca) / (2.0 * cr) }
}

impl Sampler<'_> {
    fn sample_edge(&self, ei: i64) -> Result<Sample, AcisError> {
        if let Some(s) = self.cache.borrow().get(&ei) {
            return Ok(match s {
                Sample::Pts(p) => Sample::Pts(p.clone()),
                Sample::Why(a, b) => Sample::Why(a.clone(), b.clone()),
            });
        }
        let r = self.sample_edge0(ei)?;
        let copy = match &r {
            Sample::Pts(p) => Sample::Pts(p.clone()),
            Sample::Why(a, b) => Sample::Why(a.clone(), b.clone()),
        };
        self.cache.borrow_mut().insert(ei, copy);
        Ok(r)
    }

    fn sample_edge0(&self, ei: i64) -> Result<Sample, AcisError> {
        let dec = self.dec;
        let q = self.qual.q;
        let Some(e) = dec.edge(ei) else { return Ok(why("cut_off", "edge")) };
        let (Some(p0), Some(p1)) = (dec.point_of(e.v0), dec.point_of(e.v1)) else { return Ok(why("cut_off", "vertex")) };
        let same = e.v0 == e.v1 || dist(p0, p1) <= self.tol;
        if e.curve < 0 {
            // only a point may have no curve
            return Ok(if same { Sample::Pts(vec![p0]) } else { why("cut_off", "curve") });
        }
        let Some(c) = dec.curve(e.curve) else { return Ok(why("cut_off", "curve")) };
        let hint = self.edge_hint.borrow().get(&ei).copied();
        match c {
            AcisCurve::Straight { .. } => {
                if same {
                    return Ok(Sample::Pts(vec![p0]));
                }
                if !q.legacy && q.max_edge > 0.0 && hint.is_some() {
                    // a seam or boundary of a curved face: no longer than the longest edge asked for
                    let m = js::min(4096.0, (dist(p0, p1) / q.max_edge).ceil());
                    if m > 1.0 {
                        let mut pts = vec![p0];
                        let mut k = 1.0;
                        while k < m {
                            pts.push(add(p0, mul(sub(p1, p0), k / m)));
                            k += 1.0;
                        }
                        pts.push(p1);
                        return Ok(Sample::Pts(pts));
                    }
                }
                Ok(Sample::Pts(vec![p0, p1]))
            }
            AcisCurve::Ellipse { centre, normal, major, ratio } => {
                let n = unit(*normal);
                let r = len(*major);
                let Some(n) = n else { return Ok(why("curve", "ellipse-curve")) };
                if !(r > 0.0) || !(ratio.abs() > 0.0) {
                    return Ok(why("curve", "ellipse-curve"));
                }
                // (the JS reads a null `unit` here: a TypeError)
                let x = unit(sub(*major, mul(n, dot(*major, n)))).ok_or(AcisError::Type)?;
                let y = cross(n, x);
                let rm = r * ratio;
                let cc = *centre;
                let at = |t: f64| add(cc, add(mul(x, r * t.jcos()), mul(y, rm * t.jsin())));
                let par = |p: V3| {
                    let d = sub(p, cc);
                    (dot(d, y) / rm).jatan2(dot(d, x) / r)
                };
                let t0 = par(p0);
                let mut t1 = par(p1);
                let dir = if e.reversed { -1.0 } else { 1.0 };
                if same {
                    t1 = t0 + dir * TAU;
                } else if dir > 0.0 {
                    while t1 <= t0 && t1.is_finite() {
                        t1 += TAU;
                    }
                    while t1 - t0 > TAU && t1.is_finite() {
                        t1 -= TAU;
                    }
                } else {
                    while t1 >= t0 && t1.is_finite() {
                        t1 -= TAU;
                    }
                    while t0 - t1 > TAU && t1.is_finite() {
                        t1 += TAU;
                    }
                }
                if dist(at(t0), p0) > self.tol || dist(at(t1), p1) > self.tol {
                    return Ok(why("off_curve", "ellipse-curve"));
                }
                let mut st = js::min(
                    self.step,
                    if r > 0.0 {
                        2.0 * js::max(-1.0, 1.0 - js::min(1.0, self.size * 2e-4 / js::max(r, rm.abs()))).jacos()
                    } else {
                        self.step
                    },
                );
                if !q.legacy {
                    st = js::min(self.qual.rad_step(js::max(r, rm.abs()), 1.0, 1.0), hint.unwrap_or(f64::INFINITY));
                }
                let n_seg = js::min(4096.0, js::max(if same { 3.0 } else { 1.0 }, ((t1 - t0).abs() / js::max(st, 1e-3)).ceil()));
                let mut pts = vec![p0];
                let mut k = 1.0;
                while k < n_seg {
                    pts.push(at(t0 + ((t1 - t0) * k) / n_seg));
                    k += 1.0;
                }
                if !same {
                    pts.push(p1);
                }
                Ok(Sample::Pts(pts))
            }
            AcisCurve::Intcurve { bs, subtype, .. } => {
                let Some(bs) = bs else {
                    return Ok(why("curve", &format!("intcurve-curve ({})", if subtype.is_empty() { "?" } else { subtype })));
                };
                let a = bs.knots_u.get(bs.deg_u).copied().unwrap_or(f64::NAN);
                let b = bs.knots_u.len().checked_sub(1 + bs.deg_u).and_then(|i| bs.knots_u.get(i)).copied().unwrap_or(f64::NAN);
                if !(b > a) {
                    return Ok(why("curve", "intcurve-curve"));
                }
                let nn = js::min(4000.0, js::max(64.0, (bs.nu as f64 - bs.deg_u as f64) * 24.0)) as usize;
                let nf = nn as f64;
                let mut ts: Vec<f64> = Vec::with_capacity(nn + 1);
                let mut ps: Vec<V3> = Vec::with_capacity(nn + 1);
                for k in 0..=nn {
                    let t = a + ((b - a) * k as f64) / nf;
                    ts.push(t);
                    ps.push(bs_eval(bs, t));
                }
                let near = |p: V3| -> (f64, f64) {
                    let mut bi = 0usize;
                    let mut bd = f64::INFINITY;
                    for (k, pk) in ps.iter().enumerate() {
                        let d = dist(*pk, p);
                        if d < bd {
                            bd = d;
                            bi = k;
                        }
                    }
                    // refine by halving around the nearest sample
                    let mut lo2 = ts[bi.saturating_sub(1)];
                    let mut hi2 = ts[(bi + 1).min(nn)];
                    for _ in 0..60 {
                        let m1 = lo2 + (hi2 - lo2) / 3.0;
                        let m2 = hi2 - (hi2 - lo2) / 3.0;
                        if dist(bs_eval(bs, m1), p) < dist(bs_eval(bs, m2), p) {
                            hi2 = m2;
                        } else {
                            lo2 = m1;
                        }
                    }
                    let t = (lo2 + hi2) / 2.0;
                    (t, dist(bs_eval(bs, t), p))
                };
                let na = near(p0);
                let nb = if same { na } else { near(p1) };
                if na.1 > self.tol || nb.1 > self.tol {
                    return Ok(why("off_curve", "intcurve-curve"));
                }
                let (mut t0, mut t1) = (na.0, nb.0);
                if same {
                    t0 = a;
                    t1 = b;
                }
                let mut n_seg = js::max(2.0, js::min(4096.0, (((t1 - t0).abs() / (b - a)) * nf / 4.0).ceil()));
                if !q.legacy {
                    // free-form edge: the local radius of curvature is estimated from the samples (the circle through three
                    // neighbours, the smallest one taken); the count is the normal count times 7.5° / the step that radius
                    // needs
                    let (lo3, hi3) = (js::min(t0, t1), js::max(t0, t1));
                    let (mut arc, mut rmin) = (0.0, f64::INFINITY);
                    let mut prev: Option<V3> = None;
                    let mut prev2: Option<V3> = None;
                    for (k, pk) in ps.iter().enumerate() {
                        let t = a + ((b - a) * k as f64) / nf;
                        if t < lo3 - 1e-12 || t > hi3 + 1e-12 {
                            continue;
                        }
                        if let Some(pv) = prev {
                            arc += dist(pv, *pk);
                        }
                        if let (Some(pv), Some(pv2)) = (prev, prev2) {
                            let r3 = circum_r(pv2, pv, *pk);
                            if r3 < rmin {
                                rmin = r3;
                            }
                        }
                        prev2 = prev;
                        prev = Some(*pk);
                    }
                    let mut st = if rmin.is_finite() { self.qual.rad_step(rmin, 1.0, 1.0) } else { q.step };
                    st = js::min(st, hint.unwrap_or(f64::INFINITY));
                    let f = STEP / st;
                    n_seg = js::max(2.0, js::min(4096.0, (n_seg * f).ceil()));
                    if q.max_edge > 0.0 {
                        n_seg = js::max(n_seg, js::min(4096.0, (arc / q.max_edge).ceil()));
                    }
                }
                let mut pts = vec![p0];
                let mut k = 1.0;
                while k < n_seg {
                    pts.push(bs_eval(bs, t0 + ((t1 - t0) * k) / n_seg));
                    k += 1.0;
                }
                if !same {
                    pts.push(p1);
                }
                // the edge runs from p0 to p1 whichever way the curve's parameter goes: the points above already do
                Ok(Sample::Pts(pts))
            }
            AcisCurve::Other { name } => Ok(why("curve", name)),
        }
    }
}

/// The steps (u, v) a curved face is laid out with: Normal is the one angular step; other qualities per radius.
fn face_steps(surf: &Surf, qual: &Qual) -> (f64, f64) {
    let q = qual.q;
    let su = js::or(surf.scale_u, 1.0);
    let sv = js::or(surf.scale_v, 1.0);
    if q.legacy {
        // (0.17.0: along the axis a cone face needs no rows finer than 1/64 of the solid's size)
        return (q.step, if surf.kind == SurfType::Cone { js::max(js::max(q.step * su * 3.0, qual.size / 64.0), 1e-12) } else { q.step });
    }
    if surf.kind == SurfType::Cone {
        // v is a length: a grid of one arc step when a distance or an edge is asked for (so no facet leaps over rim points)
        let step_u = qual.rad_step(su, 1.3, 2.0);
        // (with the angle alone, three arc steps as before: nothing is promised about the distance then)
        let mut v = js::max(step_u * su * (if qual.sag_abs > 0.0 || q.max_edge > 0.0 { 1.0 } else { 3.0 }), 1e-12);
        // along the axis the face is straight: more rows add no accuracy. With only the angle set, a minimum step of 1/64 of
        // the solid's size (0.17.0: a 5.6 m profile with 3 mm round corners became millions of triangles)
        if !(qual.sag_abs > 0.0) && !(q.max_edge > 0.0) && qual.size > 0.0 {
            v = js::max(v, qual.size / 64.0);
        }
        if q.max_edge > 0.0 {
            v = js::min(v, q.max_edge / 2.0);
        }
        return (step_u, v);
    }
    let ks = if surf.kind == SurfType::Torus { 2.4 } else { 1.8 };
    (qual.rad_step(su, ks, 2.0), qual.rad_step(sv, ks, 2.0))
}

/// The smallest radius of curvature of a spline face, estimated on a 9 × 9 grid of its domain (rows and columns).
fn spline_radius(surf: &Surf) -> f64 {
    let [u0, u1, v0, v1] = surf.domain.unwrap_or([0.0, 1.0, 0.0, 1.0]);
    let n = 9usize;
    let mut g: Vec<Vec<V3>> = Vec::new();
    for i in 0..n {
        let mut row = Vec::new();
        for j in 0..n {
            row.push(surf.eval(u0 + ((u1 - u0) * i as f64) / (n - 1) as f64, v0 + ((v1 - v0) * j as f64) / (n - 1) as f64));
        }
        g.push(row);
    }
    let mut r = f64::INFINITY;
    for i in 0..n {
        for j in 1..n - 1 {
            r = js::min(js::min(r, circum_r(g[i][j - 1], g[i][j], g[i][j + 1])), circum_r(g[j - 1][i], g[j][i], g[j + 1][i]));
        }
    }
    r
}

/// A fixed pseudo-random number in [-0.5, 0.5) for grid cell (i, j): the same every time, so a face always comes out the same.
fn jitter(i: f64, j: f64) -> f64 {
    let s = (i * 12.9898 + j * 78.233).jsin() * 43758.5453;
    s - s.floor() - 0.5
}

fn seg_dist(q: [f64; 2], s: [f64; 4]) -> f64 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l2 = dx * dx + dy * dy;
    let mut t = if l2 > 0.0 { ((q[0] - s[0]) * dx + (q[1] - s[1]) * dy) / l2 } else { 0.0 };
    t = js::max(0.0, js::min(1.0, t));
    js::hypot2(q[0] - s[0] - t * dx, q[1] - s[1] - t * dy)
}

// ---------------------------------------------------------------------------------------------------- planar faces

fn inside(p: [f64; 2], uv: &[[f64; 2]]) -> bool {
    let mut c = false;
    let n = uv.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (uv[i], uv[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// A point of a ring that is not on another ring's vertex: the middle of its first edge.
fn probe(uv: &[[f64; 2]]) -> [f64; 2] {
    let n = uv.len();
    let (a, b) = (uv[0], uv[1 % n]);
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// Rings (their (u, v) lists) → [(outer, holes)] by containment depth, as indices into `rings`.
fn nest(rings: &[Vec<[f64; 2]>]) -> Vec<(usize, Vec<usize>)> {
    let area = |uv: &[[f64; 2]]| -> f64 {
        let mut a = 0.0;
        for i in 0..uv.len() {
            let (p, q) = (uv[i], uv[(i + 1) % uv.len()]);
            a += p[0] * q[1] - q[0] * p[1];
        }
        a / 2.0
    };
    let areas: Vec<f64> = rings.iter().map(|r| area(r).abs()).collect();
    let mut ins: Vec<Vec<usize>> = Vec::new();
    for a in 0..rings.len() {
        let pr = probe(&rings[a]);
        ins.push((0..rings.len()).filter(|&b| b != a && areas[b] > areas[a] && inside(pr, &rings[b])).collect());
    }
    let depth: Vec<usize> = ins.iter().map(|x| x.len()).collect();
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for a in 0..rings.len() {
        if depth[a] % 2 == 0 {
            groups.push((a, Vec::new()));
        }
    }
    for a in 0..rings.len() {
        if depth[a] % 2 == 1 {
            let mut host: Option<usize> = None;
            for &b in &ins[a] {
                if depth[b] + 1 == depth[a] && host.is_none_or(|h| areas[b] < areas[h]) {
                    host = Some(b);
                }
            }
            if let Some(h) = host {
                if let Some(g) = groups.iter_mut().find(|g| g.0 == h) {
                    g.1.push(a);
                }
            }
        }
    }
    groups
}

struct FaceOut {
    tris: Vec<[V3; 3]>,
    count: Option<i64>,
    loops: Option<Vec<Vec<Vec<V3>>>>,
}

/// Planar faces: loops nested by containment (the outer loops are the even depths).
fn planar_face(surf: &Surf, loops: &[Vec<V3>]) -> Option<FaceOut> {
    let pts_of: Vec<&Vec<V3>> = loops.iter().filter(|l| l.len() >= 3).collect();
    if pts_of.is_empty() {
        return None;
    }
    let uvs: Vec<Vec<[f64; 2]>> = pts_of.iter().map(|pts| pts.iter().map(|p| surf.inv(*p)).collect()).collect();
    let mut tris = Vec::new();
    let mut out_loops = Vec::new();
    for (outer, holes) in nest(&uvs) {
        let mut all = vec![outer];
        all.extend(holes);
        let mut flat: Vec<f64> = Vec::new();
        let mut spans: Vec<[usize; 2]> = Vec::new();
        let mut p3: Vec<V3> = Vec::new();
        for &ri in &all {
            spans.push([p3.len(), uvs[ri].len()]);
            for (i, uv) in uvs[ri].iter().enumerate() {
                flat.push(uv[0]);
                flat.push(uv[1]);
                p3.push(pts_of[ri][i]);
            }
        }
        let idx = cdt(&flat, &spans);
        for t in idx.chunks_exact(3) {
            tris.push([p3[t[0]], p3[t[1]], p3[t[2]]]);
        }
        out_loops.push(all.iter().map(|&ri| pts_of[ri].clone()).collect());
    }
    Some(FaceOut { tris, count: None, loops: Some(out_loops) })
}

// ---------------------------------------------------------------------------------------------------- curved faces

#[derive(Clone, Copy, Debug)]
struct Pt {
    u: f64,
    v: f64,
    p: V3,
}

struct LoopUv {
    pts: Vec<Pt>,
    wu: f64,
    wv: f64,
}

/// A loop's points → (u, v, p) with angles unwound along it, poles / the apex split into two points at the angles on
/// either side, and how many times it winds round in u and in v.
fn loop_uv(surf: &Surf, pts: &[V3], tol: f64) -> Option<LoopUv> {
    let n = pts.len();
    struct Raw {
        u: f64,
        v: f64,
        p: V3,
        pole: bool,
    }
    let is_pole = |uv: [f64; 2]| -> bool {
        if surf.kind == SurfType::Sphere {
            return uv[1].jcos() * surf.scale_u <= tol;
        }
        if surf.kind == SurfType::Cone && surf.poles.is_some() {
            return surf.radius_at(uv[1]) <= tol;
        }
        false
    };
    let mut raw: Vec<Raw> = pts
        .iter()
        .map(|p| {
            let uv = surf.inv(*p);
            Raw { u: uv[0], v: uv[1], p: *p, pole: is_pole(uv) }
        })
        .collect();
    let (pu, pv) = (surf.periodic_u, surf.periodic_v);
    let wrap = |d: f64, p: f64| -> f64 {
        if p == 0.0 || !d.is_finite() {
            return d;
        }
        let mut d = d;
        while d > p / 2.0 {
            d -= p;
        }
        while d < -p / 2.0 {
            d += p;
        }
        d
    };
    let good: Vec<usize> = (0..n).filter(|&i| !raw[i].pole).collect();
    if good.is_empty() {
        return None;
    }
    // unwind u (and v on a torus) along the non-pole points; a jump of exactly half a turn (through a pole) is given the
    // sign that keeps the running total nearest nought
    let (mut total, mut total_v) = (0.0, 0.0);
    for w in 1..good.len() {
        let (prev, cur) = (good[w - 1], good[w]);
        let mut du = wrap(raw[cur].u - raw[prev].u, pu);
        if pu != 0.0 && (du.abs() - pu / 2.0).abs() < 1e-6 {
            du = if total > 0.0 { -pu / 2.0 } else { pu / 2.0 };
        }
        raw[cur].u = raw[prev].u + du;
        total += du;
        let dv = wrap(raw[cur].v - raw[prev].v, pv);
        raw[cur].v = raw[prev].v + dv;
        total_v += dv;
    }
    let (first, last) = (good[0], good[good.len() - 1]);
    let mut du = wrap(raw[first].u - raw[last].u, pu);
    if pu != 0.0 && (du.abs() - pu / 2.0).abs() < 1e-6 {
        du = if total > 0.0 { -pu / 2.0 } else { pu / 2.0 };
    }
    total += du;
    total_v += wrap(raw[first].v - raw[last].v, pv);
    let wu = if pu != 0.0 { js::round(total / pu) } else { 0.0 };
    let wv = if pv != 0.0 { js::round(total_v / pv) } else { 0.0 };
    // poles: (u before, v pole), (u after, v pole); both map to the pole itself
    let mut out: Vec<Pt> = Vec::new();
    let ni = n as i64;
    for i in 0..ni {
        let x = &raw[i as usize];
        if !x.pole {
            out.push(Pt { u: x.u, v: x.v, p: x.p });
            continue;
        }
        let (mut a, mut b) = (i - 1, i + 1);
        while raw[(a + ni).rem_euclid(ni) as usize].pole && a > i - ni {
            a -= 1;
        }
        while raw[b.rem_euclid(ni) as usize].pole && b < i + ni {
            b += 1;
        }
        let (ra, rb) = (&raw[(a + ni).rem_euclid(ni) as usize], &raw[b.rem_euclid(ni) as usize]);
        let (mut ua, mut ub) = (ra.u, rb.u);
        // B comes after A along the loop; at the end of the list it is the first point again, one winding further on
        if b >= ni {
            ub += wu * pu;
        }
        if a < 0 {
            ua -= wu * pu;
        }
        let vp = if surf.kind == SurfType::Sphere {
            if x.v > 0.0 { core::f64::consts::FRAC_PI_2 } else { -core::f64::consts::FRAC_PI_2 }
        } else {
            surf.inv(x.p)[1]
        };
        out.push(Pt { u: ua, v: vp, p: x.p });
        out.push(Pt { u: ub, v: vp, p: x.p });
    }
    Some(LoopUv { pts: out, wu, wv })
}

struct Region {
    outer: Vec<Pt>,
    holes: Vec<Vec<Pt>>,
    axis_v: bool,
}

struct WLoop {
    pts: Vec<Pt>,
    w: f64,
}

fn shift_pts(pts: &[Pt], du: f64, dv: f64) -> Vec<Pt> {
    pts.iter().map(|x| Pt { u: x.u + du, v: x.v + dv, p: x.p }).collect()
}
fn centre(pts: &[Pt]) -> [f64; 2] {
    let (mut u, mut v) = (0.0, 0.0);
    for x in pts {
        u += x.u;
        v += x.v;
    }
    [u / pts.len() as f64, v / pts.len() as f64]
}
fn area_pts(q: &[Pt]) -> f64 {
    let mut a = 0.0;
    for i in 0..q.len() {
        let (p, r) = (q[i], q[(i + 1) % q.len()]);
        a += p.u * r.v - r.u * p.v;
    }
    a / 2.0
}
fn uv_of(pts: &[Pt], sx: f64, sy: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|x| [x.u * sx, x.v * sy]).collect()
}

fn curved_face(surf: &Surf, loops: &[Vec<V3>], fsign: f64, qual: &Qual, tol: f64) -> Option<FaceOut> {
    let (pu, pv) = (surf.periodic_u, surf.periodic_v);
    // the side of (u, v): +1 when u × v points along the face's outward normal
    let orient: f64 = {
        let at = if !loops.is_empty() && !loops[0].is_empty() { surf.inv(loops[0][0]) } else { [0.3, 0.2] };
        let (mut u, mut v) = (at[0], at[1]);
        if surf.poles.is_some() && surf.kind == SurfType::Sphere {
            v = js::max(-1.2, js::min(1.2, v));
        }
        if surf.kind == SurfType::Cone {
            if let Some(poles) = surf.poles {
                // stay off the apex
                let ap = poles[0].or(poles[1]);
                if let Some(ap) = ap {
                    if (v - ap).abs() < 1e-9 {
                        v += 1e-3 * js::or(surf.scale_u, 1.0);
                    }
                }
            }
        }
        // finite differences, each a small step in its own parameter's units
        let dom = surf.domain.unwrap_or([0.0, 1.0, 0.0, 1.0]);
        let spline = surf.kind == SurfType::Spline;
        let eu = if spline { 1e-5 * (dom[1] - dom[0]) } else { 1e-5 };
        let ev = if spline {
            1e-5 * (dom[3] - dom[2])
        } else if surf.kind == SurfType::Cone {
            1e-5 * surf.scale_u
        } else {
            1e-5
        };
        if spline {
            u = js::min(dom[1] - eu, js::max(dom[0] + eu, u));
            v = js::min(dom[3] - ev, js::max(dom[2] + ev, v));
        }
        let puv = sub(surf.eval(u + eu, v), surf.eval(u - eu, v));
        let pvv = sub(surf.eval(u, v + ev), surf.eval(u, v - ev));
        let n = cross(puv, pvv);
        if dot(n, surf.normal(u, v)) * fsign >= 0.0 { 1.0 } else { -1.0 }
    };
    let mut ls: Vec<LoopUv> = Vec::new();
    for pts in loops {
        ls.push(loop_uv(surf, pts, tol)?);
    }
    // scaled coordinates for shapes and distances
    let su = js::or(surf.scale_u, 1.0);
    let sv = js::or(surf.scale_v, 1.0);
    let (step_u, step_v);
    if surf.kind == SurfType::Spline {
        let dom = surf.domain.unwrap_or([0.0, 1.0, 0.0, 1.0]);
        let (mut du, mut dv) = (16.0, 16.0);
        if !qual.q.legacy {
            // free-form face: the smallest local radius of curvature, found on a 9 × 9 sample (the circle through three
            // neighbouring samples along each row and column); the divisions are 16 times 7.5° / the step that radius needs
            let rmin = spline_radius(surf);
            let st = if rmin.is_finite() { qual.rad_step(rmin, 1.0, 1.0) } else { qual.q.step };
            du = js::max(3.0, js::min(96.0, (16.0 * STEP / st).ceil()));
            dv = du;
            let me = qual.q.max_edge;
            if me > 0.0 {
                du = js::min(256.0, js::max(du, (su / me).ceil()));
                dv = js::min(256.0, js::max(dv, (sv / me).ceil()));
            }
        }
        step_u = (dom[1] - dom[0]) / du;
        step_v = (dom[3] - dom[2]) / dv;
    } else {
        let (a, b) = face_steps(surf, qual);
        step_u = a;
        step_v = b;
    }
    let seg_v = |a: f64, b: f64| js::max(1.0, ((b - a).abs() / step_v).ceil());
    let seg_u = |a: f64, b: f64| js::max(1.0, ((b - a).abs() / step_u).ceil());
    let synth = |u: f64, v: f64| Pt { u, v, p: surf.eval(u, v) };

    let wind: Vec<&LoopUv> = ls.iter().filter(|l| l.wu != 0.0 || l.wv != 0.0).collect();
    let plain: Vec<&LoopUv> = ls.iter().filter(|l| l.wu == 0.0 && l.wv == 0.0 && l.pts.len() >= 3).collect();
    // move a non-winding loop by whole turns so its middle lies in [u0, u0 + Pu) (and [v0, v0 + Pv))
    let into = |pts: &[Pt], u0: f64, v0: Option<f64>| -> Vec<Pt> {
        let [cu, cv] = centre(pts);
        let ku = if pu != 0.0 { ((cu - u0) / pu).floor() } else { 0.0 };
        let kv = match v0 {
            Some(v0) if pv != 0.0 => ((cv - v0) / pv).floor(),
            _ => 0.0,
        };
        if ku != 0.0 || kv != 0.0 { shift_pts(pts, -ku * pu, -kv * pv) } else { pts.to_vec() }
    };
    // a u where no plain loop is (the middle of the widest gap), to cut the surface open at
    let free_u = || -> f64 {
        if pu == 0.0 || plain.is_empty() {
            return if let Some(w) = wind.first() { w.pts[0].u } else { 0.0 };
        }
        let iv: Vec<[f64; 2]> = plain
            .iter()
            .map(|l| {
                let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
                for x in &l.pts {
                    a = js::min(a, x.u);
                    b = js::max(b, x.u);
                }
                [a, b]
            })
            .collect();
        let base = iv[0][0];
        let mut segs: Vec<[f64; 2]> = iv
            .iter()
            .map(|[a, b]| {
                let k = ((a - base) / pu).floor();
                [a - k * pu, b - k * pu]
            })
            .collect();
        segs.sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap_or(core::cmp::Ordering::Equal));
        let mut best = segs[0][1];
        let mut gap = f64::NEG_INFINITY;
        let mut end = segs[0][1];
        for i in 1..=segs.len() {
            let next_start = if i < segs.len() { segs[i][0] } else { segs[0][0] + pu };
            if next_start - end > gap {
                gap = next_start - end;
                best = (end + next_start) / 2.0;
            }
            if i < segs.len() {
                end = js::max(end, segs[i][1]);
            }
        }
        if gap > 0.0 { best } else { base }
    };
    let free_v = |holes: &[Vec<Pt>]| -> f64 {
        if holes.is_empty() {
            return -core::f64::consts::PI;
        }
        centre(&holes[0])[1] + core::f64::consts::PI
    };

    let mut regions: Vec<Region> = Vec::new();
    if wind.is_empty() {
        if surf.kind == SurfType::Sphere || surf.kind == SurfType::Torus {
            // closed surfaces: the loops' turning says which side the face is on (left of each loop, seen from outside)
            let u0 = free_u();
            let v0 = if pv != 0.0 { Some(-core::f64::consts::PI) } else { None };
            let placed: Vec<Vec<Pt>> = plain.iter().map(|l| into(&l.pts, u0, v0)).collect();
            let outs: Vec<&Vec<Pt>> = placed.iter().filter(|l| area_pts(l) * orient > 0.0).collect();
            let holes: Vec<Vec<Pt>> = placed.iter().filter(|l| area_pts(l) * orient <= 0.0).cloned().collect();
            if outs.is_empty() {
                let c = free_u();
                let (ua, ub) = (c, c + pu);
                let va = if surf.kind == SurfType::Sphere {
                    -core::f64::consts::FRAC_PI_2
                } else if pv != 0.0 {
                    free_v(&holes)
                } else {
                    0.0
                };
                let vb = if surf.kind == SurfType::Sphere { core::f64::consts::FRAC_PI_2 } else { va + pv };
                let mut rect: Vec<Pt> = Vec::new();
                let (nu, nv) = (seg_u(ua, ub), seg_v(va, vb));
                let mut k = 0.0;
                while k < nu {
                    rect.push(synth(ua + ((ub - ua) * k) / nu, va));
                    k += 1.0;
                }
                k = 0.0;
                while k < nv {
                    rect.push(synth(ub, va + ((vb - va) * k) / nv));
                    k += 1.0;
                }
                k = 0.0;
                while k < nu {
                    rect.push(synth(ub - ((ub - ua) * k) / nu, vb));
                    k += 1.0;
                }
                k = 0.0;
                while k < nv {
                    rect.push(synth(ua, vb - ((vb - va) * k) / nv));
                    k += 1.0;
                }
                regions.push(Region { outer: rect, holes: holes.iter().map(|h| into(h, ua, Some(va))).collect(), axis_v: false });
            } else {
                for o in &outs {
                    regions.push(Region { outer: (*o).clone(), holes: Vec::new(), axis_v: false });
                }
                for h in &holes {
                    let pt = [h[0].u, h[0].v];
                    let host = regions.iter().position(|g| {
                        let ring: Vec<[f64; 2]> = g.outer.iter().map(|x| [x.u, x.v]).collect();
                        inside(pt, &ring)
                    });
                    if let Some(hi) = host {
                        regions[hi].holes.push(h.clone());
                    }
                }
            }
        } else {
            // open surfaces (cone, cylinder, spline): nesting, as on a plane
            let u0 = if pu != 0.0 { free_u() - pu / 2.0 } else { 0.0 };
            let placed: Vec<Vec<Pt>> = plain.iter().map(|l| into(&l.pts, u0, None)).collect();
            let uvs: Vec<Vec<[f64; 2]>> = placed.iter().map(|l| uv_of(l, su, sv)).collect();
            for (outer, holes) in nest(&uvs) {
                regions.push(Region {
                    outer: placed[outer].clone(),
                    holes: holes.iter().map(|&h| placed[h].clone()).collect(),
                    axis_v: false,
                });
            }
        }
    } else {
        // winding loops: a band between two, or a cap over a pole / apex from one
        let axis_v;
        if wind.iter().all(|l| l.wu == 0.0 && l.wv != 0.0) {
            axis_v = true;
        } else if !wind.iter().all(|l| l.wu != 0.0 && l.wv == 0.0) {
            return None;
        } else {
            axis_v = false;
        }
        // work with the winding direction as "u": swap for loops round a torus' tube (the side flips with the swap)
        let sw = |x: &Pt| Pt { u: x.v, v: x.u, p: x.p };
        let ww: Vec<WLoop> = wind
            .iter()
            .map(|l| if axis_v { WLoop { pts: l.pts.iter().map(sw).collect(), w: l.wv } } else { WLoop { pts: l.pts.clone(), w: l.wu } })
            .collect();
        let hh: Vec<Vec<Pt>> = plain.iter().map(|l| if axis_v { l.pts.iter().map(sw).collect() } else { l.pts.clone() }).collect();
        let p = if axis_v { pv } else { pu };
        let qq = if axis_v { pu } else { pv };
        let o = if axis_v { -orient } else { orient };
        let eval_s = |u: f64, v: f64| if axis_v { surf.eval(v, u) } else { surf.eval(u, v) };
        let syn = |u: f64, v: f64| Pt { u, v, p: eval_s(u, v) };
        let (step_a, step_b) = if axis_v { (step_v, step_u) } else { (step_u, step_v) };
        let seg_a = |a: f64, b: f64| js::max(1.0, ((b - a).abs() / step_a).ceil());
        let seg_b = |a: f64, b: f64| js::max(1.0, ((b - a).abs() / step_b).ceil());
        // the loop as a run in +u from index i to i + one turn
        let run = |l: &WLoop, i: i64| -> Vec<Pt> {
            let pts: Vec<Pt> = if l.w < 0.0 { l.pts.iter().rev().copied().collect() } else { l.pts.clone() };
            let n = pts.len() as i64;
            let i = if l.w < 0.0 { n - 1 - i } else { i };
            let mut outp = Vec::new();
            for t in 0..=n {
                let k = (i + t) % n;
                let wrap_n = ((i + t) as f64 / n as f64).floor();
                let pk = &pts[k as usize];
                outp.push(Pt { u: pk.u + wrap_n * p * l.w.abs(), v: pk.v, p: pk.p });
            }
            outp
        };
        if ww.len() == 2 {
            let (a, mut b) = if ww[0].w > 0.0 {
                (&ww[0], WLoop { pts: ww[1].pts.clone(), w: ww[1].w })
            } else {
                (&ww[1], WLoop { pts: ww[0].pts.clone(), w: ww[0].w })
            };
            // A: the lower edge (the face lies on its left, +v seen from outside)
            if qq != 0.0 {
                // on a torus the band can go either way round the other angle: from A up to B on the face's side
                let va = centre(&a.pts)[1];
                let vb = centre(&b.pts)[1];
                let mut d = vb - va;
                if d.is_finite() {
                    if o > 0.0 {
                        while d <= 0.0 {
                            d += qq;
                        }
                        while d > qq {
                            d -= qq;
                        }
                    } else {
                        while d >= 0.0 {
                            d -= qq;
                        }
                        while d < -qq {
                            d += qq;
                        }
                    }
                }
                b = WLoop { pts: shift_pts(&b.pts, 0.0, va + d - vb), w: b.w };
            }
            // the closest pair of points across, to cut the band open along
            let (mut bi, mut bj, mut bd) = (0usize, 0usize, f64::INFINITY);
            let busy = |u: f64| -> bool {
                hh.iter().any(|h| {
                    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                    for x in h {
                        lo = js::min(lo, x.u);
                        hi = js::max(hi, x.u);
                    }
                    let k = ((u - lo) / p).floor();
                    let uu = u - k * p;
                    uu >= lo && uu <= hi
                })
            };
            for (i, pa) in a.pts.iter().enumerate() {
                for (j, pb) in b.pts.iter().enumerate() {
                    let mut du = (pb.u - pa.u) % p;
                    if du > p / 2.0 {
                        du -= p;
                    }
                    if du < -p / 2.0 {
                        du += p;
                    }
                    let d = js::hypot2(du * (if axis_v { sv } else { su }), (pb.v - pa.v) * (if axis_v { su } else { sv }))
                        + if busy(pa.u) { 1e9 } else { 0.0 };
                    if d < bd {
                        bd = d;
                        bi = i;
                        bj = j;
                    }
                }
            }
            let ra = run(a, bi as i64);
            let rb_raw = run(&b, bj as i64);
            let k = js::round((ra[0].u - rb_raw[0].u) / p);
            let rb: Vec<Pt> = rb_raw.iter().map(|x| Pt { u: x.u + k * p, v: x.v, p: x.p }).collect();
            let (a0, a1) = (ra[0], ra[ra.len() - 1]);
            let (b0, b1) = (rb[0], rb[rb.len() - 1]);
            let cut = |from: Pt, to: Pt| -> Vec<Pt> {
                let n = js::max(seg_b(from.v, to.v), seg_a(from.u, to.u));
                let mut outp = Vec::new();
                let mut t = 1.0;
                while t < n {
                    outp.push(syn(from.u + ((to.u - from.u) * t) / n, from.v + ((to.v - from.v) * t) / n));
                    t += 1.0;
                }
                outp
            };
            // A's run (a0 → a1 = a0 one turn on), up the far cut (a1 → b1), B's run backwards (b1 → b0), down the near cut
            // (b0 → a0). The two cuts are one turn apart, so their points are the same in 3D and weld.
            let c1 = cut(a1, b1);
            let mut c0 = cut(a0, b0);
            c0.reverse();
            let mut outer = ra.clone();
            outer.extend(c1);
            outer.extend(rb.iter().rev().copied());
            outer.extend(c0);
            let low_u = a0.u;
            let holes: Vec<Vec<Pt>> = hh
                .iter()
                .map(|h| {
                    let cu = centre(h)[0];
                    let kk = ((cu - low_u) / p).floor();
                    h.iter().map(|x| Pt { u: x.u - kk * p, v: x.v, p: x.p }).collect()
                })
                .collect();
            regions.push(Region { outer, holes, axis_v });
        } else if ww.len() == 1 && surf.poles.is_some() {
            let a = &ww[0];
            let poles = surf.poles?;
            let vp: Option<f64> = if surf.kind == SurfType::Cone {
                poles[0].or(poles[1])
            } else {
                let side = a.w * o;
                if side > 0.0 { poles[1] } else { poles[0] }
            };
            let vp = vp?;
            let ra = run(a, 0);
            let (a0, a1) = (ra[0], ra[ra.len() - 1]);
            let mut up = Vec::new();
            let n_up = seg_b(a1.v, vp);
            let mut t = 1.0;
            while t < n_up {
                up.push(syn(a1.u, a1.v + ((vp - a1.v) * t) / n_up));
                t += 1.0;
            }
            let mut top = Vec::new();
            let n_top = seg_a(a1.u, a0.u);
            t = 0.0;
            while t <= n_top {
                top.push(syn(a1.u + ((a0.u - a1.u) * t) / n_top, vp));
                t += 1.0;
            }
            let mut down = Vec::new();
            let n_down = seg_b(vp, a0.v);
            t = 1.0;
            while t < n_down {
                down.push(syn(a0.u, vp + ((a0.v - vp) * t) / n_down));
                t += 1.0;
            }
            let mut outer: Vec<Pt> = ra[..ra.len() - 1].to_vec();
            outer.push(a1);
            outer.extend(up);
            outer.extend(top);
            outer.extend(down);
            let holes: Vec<Vec<Pt>> = hh
                .iter()
                .map(|h| {
                    let cu = centre(h)[0];
                    let kk = ((cu - a0.u) / p).floor();
                    h.iter().map(|x| Pt { u: x.u - kk * p, v: x.v, p: x.p }).collect()
                })
                .collect();
            regions.push(Region { outer, holes, axis_v });
        } else {
            return None;
        }
    }

    // triangulate each region in scaled (u, v) with extra points inside on a grid of one step (each nudged off the grid
    // lines by a fixed pseudo-random amount, so no four are on one circle); the boundary keeps only its edge points, so
    // neighbouring faces still meet exactly
    let mut tris: Vec<[V3; 3]> = Vec::new();
    let mut count: i64 = 0;
    for g in &regions {
        let (sx, sy) = if g.axis_v { (sv, su) } else { (su, sv) };
        let back = |u: f64, v: f64| if g.axis_v { surf.eval(v, u) } else { surf.eval(u, v) };
        let mut rings: Vec<&Vec<Pt>> = vec![&g.outer];
        rings.extend(g.holes.iter());
        let mut flat: Vec<f64> = Vec::new();
        let mut spans: Vec<[usize; 2]> = Vec::new();
        let mut p3: Vec<V3> = Vec::new();
        for r in &rings {
            spans.push([p3.len(), r.len()]);
            for x in r.iter() {
                flat.push(x.u * sx);
                flat.push(x.v * sy);
                p3.push(x.p);
            }
        }
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for x in &g.outer {
            u0 = js::min(u0, x.u);
            u1 = js::max(u1, x.u);
            v0 = js::min(v0, x.v);
            v1 = js::max(v1, x.v);
        }
        let (gu, gv) = if g.axis_v { (step_v, step_u) } else { (step_u, step_v) };
        let nu = js::max(1.0, js::round((u1 - u0) / gu));
        let nv = js::max(1.0, js::round((v1 - v0) / gv));
        if nu * nv > 1.0 && nu * nv <= MAX_GRID {
            let (cu, cv) = ((u1 - u0) / nu, (v1 - v0) / nv);
            let mut segs: Vec<[f64; 4]> = Vec::new();
            for r in &rings {
                for i in 0..r.len() {
                    let (a, b) = (r[i], r[(i + 1) % r.len()]);
                    segs.push([a.u * sx, a.v * sy, b.u * sx, b.v * sy]);
                }
            }
            let min_d = 0.35 * js::min(cu * sx, cv * sy);
            let polys: Vec<Vec<[f64; 2]>> = rings.iter().map(|r| uv_of(r, sx, sy)).collect();
            // only the segments near a row can be near a point on it
            let mut row_segs: Vec<Vec<[f64; 4]>> = Vec::new();
            let nvi = nv as usize;
            for j in 0..nvi {
                let jf = j as f64;
                let y0 = (v0 + cv * (jf - 0.5)) * sy - min_d;
                let y1 = (v0 + cv * (jf + 1.5)) * sy + min_d;
                row_segs.push(
                    segs.iter()
                        .filter(|s| js::max(s[1], s[3]) >= js::min(y0, y1) && js::min(s[1], s[3]) <= js::max(y0, y1))
                        .copied()
                        .collect(),
                );
            }
            for i in 0..nu as usize {
                for j in 0..nvi {
                    let (fi, fj) = (i as f64, j as f64);
                    let u = u0 + cu * (fi + 0.5 + 0.3 * jitter(fi, fj));
                    let v = v0 + cv * (fj + 0.5 + 0.3 * jitter(fj + 7.0, fi));
                    let q = [u * sx, v * sy];
                    let mut ins = false;
                    for pl in &polys {
                        if inside(q, pl) {
                            ins = !ins;
                        }
                    }
                    if !ins {
                        continue;
                    }
                    if row_segs[j].iter().any(|s| seg_dist(q, *s) < min_d) {
                        continue;
                    }
                    flat.push(q[0]);
                    flat.push(q[1]);
                    p3.push(back(u, v));
                }
            }
        }
        if qual.dry {
            let ring_pts: usize = spans.iter().map(|x| x[1]).sum();
            count += p3.len() as i64 + (p3.len() as i64 - ring_pts as i64) + 2 * (rings.len() as i64 - 1) - 2;
            continue;
        }
        let idx = cdt(&flat, &spans);
        for t in idx.chunks_exact(3) {
            tris.push([p3[t[0]], p3[t[1]], p3[t[2]]]);
        }
    }
    Some(FaceOut { tris, count: if qual.dry { Some(count) } else { None }, loops: None })
}

// ---------------------------------------------------------------------------------------------------- faces

/// One face → triangles, its surface type, whether it is flat and (flat) its rings; None (counted) when it cannot be drawn.
struct FaceTris {
    tris: Vec<[V3; 3]>,
    count: Option<i64>,
    surface: String,
    planar: bool,
    loops: Option<Vec<Vec<Vec<V3>>>>,
}

fn face_triangles(
    dec: &Dec,
    f: &FaceRec,
    sampler: &Sampler,
    qual: &Qual,
    tol: f64,
    nd: &mut Vec<(String, usize)>,
) -> Result<Option<FaceTris>, AcisError> {
    let Some(s) = dec.surface(f.surface) else {
        miss(nd, "cut_off", "surface");
        return Ok(None);
    };
    let sname = match s {
        AcisSurface::Other { name } => name.clone(),
        AcisSurface::Spline { bs: None, subtype, .. } => format!("spline-surface ({})", if subtype.is_empty() { "?" } else { subtype }),
        _ => format!("{}-surface", s.type_name()),
    };
    if matches!(s, AcisSurface::Other { .. } | AcisSurface::Spline { bs: None, .. }) {
        miss(nd, "surface", &sname);
        return Ok(None);
    }
    // the loops' points
    let mut loops: Vec<Vec<V3>> = Vec::new();
    let mut seen_l: HashSet<i64> = HashSet::new();
    let mut li = f.loop_;
    let mut n = 0;
    while li >= 0 && n < MAX_CHAIN && !seen_l.contains(&li) {
        n += 1;
        seen_l.insert(li);
        let Some(l) = dec.loop_(li) else {
            miss(nd, "cut_off", "loop");
            return Ok(None);
        };
        let mut pts: Vec<V3> = Vec::new();
        let mut ok = true;
        let start = l.coedge;
        let mut ci = start;
        let mut k = 0usize;
        loop {
            let Some(ce) = dec.coedge(ci) else {
                miss(nd, "cut_off", "coedge");
                return Ok(None);
            };
            let smp = sampler.sample_edge(ce.edge)?;
            let Sample::Pts(sp) = smp else {
                if let Sample::Why(a, b) = smp {
                    miss(nd, &a, &b);
                }
                return Ok(None);
            };
            let run: Vec<V3> = if ce.reversed { sp.iter().rev().copied().collect() } else { sp };
            for p in run {
                if pts.is_empty() || dist(pts[pts.len() - 1], p) > 0.0 {
                    pts.push(p);
                }
            }
            ci = ce.next;
            k += 1;
            if k > MAX_LOOP {
                ok = false;
                break;
            }
            if ci == start || ci < 0 {
                break;
            }
        }
        if !ok || ci < 0 {
            miss(nd, "loop_open", "");
            return Ok(None);
        }
        while pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) <= 0.0 {
            pts.pop();
        }
        if pts.len() >= 3 || (!pts.is_empty() && !matches!(s, AcisSurface::Plane { .. })) {
            loops.push(pts);
        }
        li = l.next;
    }
    // the surface, read the way that fits the edges (spec gaps: a cone's angle sign, a spline's point order)
    let tries: Vec<Option<Surf>> = match s {
        AcisSurface::Cone { .. } => vec![surface_of(s, 1.0), surface_of(s, -1.0)],
        AcisSurface::Spline { reversed, bs: Some(bs), subtype } => {
            let t = AcisSurface::Spline { reversed: *reversed, bs: Some(bs_transposed(bs)), subtype: subtype.clone() };
            vec![surface_of(s, 1.0), surface_of(&t, 1.0)]
        }
        _ => vec![surface_of(s, 1.0)],
    };
    let mut surf: Option<Surf> = None;
    for t in tries.iter().flatten() {
        if loops.iter().all(|pts| pts.iter().all(|p| dist(sub_eval(t, *p), *p) <= tol)) {
            surf = Some(t.clone());
            break;
        }
    }
    let Some(surf) = surf else {
        miss(nd, if tries.iter().any(|t| t.is_some()) { "off_surface" } else { "surface" }, &sname);
        return Ok(None);
    };
    let fsign = if f.reversed { -1.0 } else { 1.0 };
    let r = if surf.curved { curved_face(&surf, &loops, fsign, qual, tol) } else { planar_face(&surf, &loops) };
    let Some(mut r) = r else {
        miss(nd, "layout", &sname);
        return Ok(None);
    };
    if r.tris.is_empty() && r.count.is_none_or(|c| c == 0) {
        miss(nd, "layout", &sname);
        return Ok(None);
    }
    if qual.dry {
        return Ok(Some(FaceTris {
            count: Some(r.count.unwrap_or(r.tris.len() as i64)),
            tris: Vec::new(),
            surface: String::new(),
            planar: false,
            loops: None,
        }));
    }
    // turn every triangle the way the face's outward normal points (the face's own side, flipped when reversed)
    let (mut agree, mut against) = (0usize, 0usize);
    for t in &r.tris {
        let nrm = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let c = mul(add(add(t[0], t[1]), t[2]), 1.0 / 3.0);
        let uv = surf.inv(c);
        let want = mul(surf.normal(uv[0], uv[1]), fsign);
        let d = dot(nrm, want);
        if d > 0.0 {
            agree += 1;
        } else if d < 0.0 {
            against += 1;
        }
    }
    if against > agree {
        for t in r.tris.iter_mut() {
            t.swap(1, 2);
        }
    }
    Ok(Some(FaceTris { tris: r.tris, count: None, surface: surf.kind.name().to_string(), planar: !surf.curved, loops: r.loops }))
}

/// `t.eval(...t.inv(p))`.
fn sub_eval(t: &Surf, p: V3) -> V3 {
    let uv = t.inv(p);
    t.eval(uv[0], uv[1])
}

fn collect_faces(dec: &Dec, first: i64, out: &mut Vec<i64>, nd: &mut Vec<(String, usize)>) {
    let mut seen: HashSet<i64> = HashSet::new();
    let mut fi = first;
    let mut n = 0;
    while fi >= 0 && n < MAX_CHAIN && !seen.contains(&fi) {
        n += 1;
        seen.insert(fi);
        let Some(f) = dec.face(fi) else {
            miss(nd, "cut_off", "face");
            break;
        };
        out.push(fi);
        fi = f.next;
    }
}

fn collect_sub(dec: &Dec, si: i64, out: &mut Vec<i64>, nd: &mut Vec<(String, usize)>, depth: usize) {
    if depth > 64 {
        return;
    }
    let mut seen: HashSet<i64> = HashSet::new();
    let mut i = si;
    let mut n = 0;
    while i >= 0 && n < MAX_CHAIN && !seen.contains(&i) {
        n += 1;
        seen.insert(i);
        let Some(s) = dec.subshell(i) else { break };
        collect_faces(dec, s.face, out, nd);
        if s.child >= 0 {
            collect_sub(dec, s.child, out, nd, depth + 1);
        }
        i = s.sibling;
    }
}

// ---------------------------------------------------------------------------------------------------- bodies

struct MeshBuild {
    verts: Vec<V3>,
    tris: Vec<u32>,
    face_of: Vec<u32>,
    faces: Vec<MeshFace>,
    weld: HashMap<[u64; 3], u32>,
}

fn tessellate_once(dec: &Dec, opts: &Opts, q: &Q, dry: bool) -> Result<Tess, AcisError> {
    let max_tris = opts.max_triangles.unwrap_or(2_000_000.0);
    let step = q.step;
    let mut res = Tess::default();

    // the size of the whole thing (for tolerances): every point record, every sphere / cone / torus radius
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut rad = 0.0f64;
    for (i, name) in dec.records.iter().enumerate() {
        let Some(name) = name else { continue };
        if name.is_empty() {
            continue;
        }
        if name == "point" || name.ends_with("-surface") || name.ends_with("-curve") {
            let Some(g) = dec.get(i as i64, &[]) else { continue };
            let mut ps: Vec<V3> = Vec::new();
            match g {
                Geo::Point(p) => ps.push(*p),
                Geo::Surface(s) => match s {
                    AcisSurface::Plane { root, .. } => ps.push(*root),
                    AcisSurface::Cone { centre, major, .. } => {
                        ps.push(*centre);
                        rad = js::max(rad, len(*major));
                    }
                    AcisSurface::Sphere { centre, radius, .. } => {
                        ps.push(*centre);
                        if js::truthy(*radius) {
                            rad = js::max(rad, radius.abs());
                        }
                    }
                    AcisSurface::Torus { centre, major, minor, .. } => {
                        ps.push(*centre);
                        if js::truthy(*major) {
                            rad = js::max(rad, major.abs() + minor.abs());
                        }
                    }
                    _ => {}
                },
                Geo::Curve(c) => match c {
                    AcisCurve::Straight { root, .. } => ps.push(*root),
                    AcisCurve::Ellipse { centre, major, .. } => {
                        ps.push(*centre);
                        rad = js::max(rad, len(*major));
                    }
                    _ => {}
                },
                _ => {}
            }
            for p in ps {
                for k in 0..3 {
                    lo[k] = js::min(lo[k], p[k]);
                    hi[k] = js::max(hi[k], p[k]);
                }
            }
        }
    }
    let mut size = if lo[0].is_finite() { dist(lo, hi) } else { 0.0 };
    size = js::max(js::max(size, 2.0 * rad), 1e-9);
    let tol = js::max(js::or(dec.resabs.unwrap_or(0.0), 1e-6) * 10.0, size * 1e-5);
    let q_weld = size * 1e-9;
    let sag_abs = if q.sag != 0.0 {
        q.sag
    } else if q.sag_rel != 0.0 {
        q.sag_rel * size
    } else {
        q.sag
    };
    let qual = Qual { q, sag_abs, dry, size };
    let sampler = Sampler {
        dec,
        qual: &qual,
        step,
        tol,
        size,
        edge_hint: RefCell::new(HashMap::new()), // edge → the finest step of the curved faces it bounds: a shared edge takes the finer
        cache: RefCell::new(HashMap::new()),
    };

    let mut tri_budget = max_tris;
    for body in &dec.bodies {
        let mut faces: Vec<i64> = Vec::new();
        let mut seen_l: HashSet<i64> = HashSet::new();
        let mut li = body.lump;
        let mut n = 0;
        while li >= 0 && n < MAX_CHAIN && !seen_l.contains(&li) {
            n += 1;
            seen_l.insert(li);
            let Some(lump) = dec.lump(li) else {
                miss(&mut res.not_drawn, "cut_off", "lump");
                break;
            };
            let mut seen_s: HashSet<i64> = HashSet::new();
            let mut si = lump.shell;
            let mut m = 0;
            while si >= 0 && m < MAX_CHAIN && !seen_s.contains(&si) {
                m += 1;
                seen_s.insert(si);
                let Some(sh) = dec.shell(si) else {
                    miss(&mut res.not_drawn, "cut_off", "shell");
                    break;
                };
                collect_faces(dec, sh.face, &mut faces, &mut res.not_drawn);
                if sh.subshell >= 0 {
                    collect_sub(dec, sh.subshell, &mut faces, &mut res.not_drawn, 0);
                }
                si = sh.next;
            }
            li = lump.next;
        }
        if faces.is_empty() {
            miss(&mut res.not_drawn, "wire_body", if body.wire >= 0 { "wire" } else { "empty" });
            continue;
        }
        let mut mesh = MeshBuild { verts: Vec::new(), tris: Vec::new(), face_of: Vec::new(), faces: Vec::new(), weld: HashMap::new() };
        let vid = |p: V3, mesh: &mut MeshBuild| -> u32 {
            let key = [0, 1, 2].map(|k| (js::round(p[k] / q_weld) + 0.0).to_bits());
            if let Some(id) = mesh.weld.get(&key) {
                return *id;
            }
            let id = mesh.verts.len() as u32;
            mesh.verts.push(p);
            mesh.weld.insert(key, id);
            id
        };
        let mut sheet = false;
        if !q.legacy {
            // a shared edge is sampled once, with the finer step of the curved faces on its two sides
            for &fi in &faces {
                let Some(f) = dec.face(fi) else { continue };
                let Some(sf) = dec.surface(f.surface) else { continue };
                if !matches!(sf, AcisSurface::Cone { .. } | AcisSurface::Sphere { .. } | AcisSurface::Torus { .. }) {
                    continue;
                }
                let Some(surf_f) = surface_of(sf, 1.0) else { continue };
                let (su, sv) = face_steps(&surf_f, &qual);
                let h = if matches!(sf, AcisSurface::Cone { .. }) { su } else { js::min(su, sv) };
                let mut seen_h: HashSet<i64> = HashSet::new();
                let mut li = f.loop_;
                let mut n = 0;
                while li >= 0 && n < MAX_CHAIN && !seen_h.contains(&li) {
                    n += 1;
                    seen_h.insert(li);
                    let Some(l) = dec.loop_(li) else { break };
                    let mut ci = l.coedge;
                    let mut k = 0;
                    loop {
                        let Some(ce) = dec.coedge(ci) else { break };
                        let cur = sampler.edge_hint.borrow().get(&ce.edge).copied();
                        if !cur.is_some_and(|c| c <= h) {
                            sampler.edge_hint.borrow_mut().insert(ce.edge, h);
                        }
                        ci = ce.next;
                        k += 1;
                        if ci == l.coedge || ci < 0 || k >= MAX_LOOP {
                            break;
                        }
                    }
                    li = l.next;
                }
            }
        }
        let mut dry_count: i64 = 0;
        for &fi in &faces {
            res.faces += 1;
            let Some(f) = dec.face(fi) else {
                miss(&mut res.not_drawn, "cut_off", "face");
                continue;
            };
            if f.double {
                sheet = true;
            }
            if tri_budget <= 0.0 {
                miss(&mut res.not_drawn, "too_many", "");
                continue;
            }
            let Some(r) = face_triangles(dec, f, &sampler, &qual, tol, &mut res.not_drawn)? else { continue };
            if dry {
                dry_count += r.count.unwrap_or(0);
                res.drawn += 1;
                continue;
            }
            if r.tris.len() as f64 > tri_budget {
                miss(&mut res.not_drawn, "too_many", "");
                continue;
            }
            tri_budget -= r.tris.len() as f64;
            let f_index = mesh.faces.len() as u32;
            mesh.faces.push(MeshFace { surface: r.surface, planar: r.planar, loops: r.loops });
            for t in &r.tris {
                let a = vid(t[0], &mut mesh);
                let b = vid(t[1], &mut mesh);
                let c = vid(t[2], &mut mesh);
                if a == b || b == c || a == c {
                    continue;
                }
                mesh.tris.extend_from_slice(&[a, b, c]);
                mesh.face_of.push(f_index);
            }
            res.drawn += 1;
        }
        if dry {
            res.triangles += dry_count;
            continue;
        }
        if mesh.tris.is_empty() {
            continue;
        }
        let tr = if body.transform >= 0 { dec.transform(body.transform) } else { None };
        let n_tris = (mesh.tris.len() / 3) as i64;
        res.bodies.push(finish(mesh, tr, sheet));
        res.triangles += n_tris;
    }
    Ok(res)
}

// ---------------------------------------------------------------------------------------------------- one body's mesh

fn dkey(a: u32, b: u32) -> u64 {
    (a as u64) * 4_294_967_296 + b as u64
}

/// One body's mesh: transform, closed or not, volume.
fn finish(mesh: MeshBuild, tr: Option<&TransformRec>, sheet: bool) -> Mesh {
    let MeshBuild { verts, mut tris, face_of, mut faces, .. } = mesh;
    let mut vs = verts;
    let mut flip = false;
    if let Some(tr) = tr {
        let [a, b, c] = tr.rows;
        let (s, t) = (tr.s, tr.t);
        // p' = s · (p · M) + t (row vectors; docs § 4)
        let xf = |p: V3| -> V3 {
            [
                s * (p[0] * a[0] + p[1] * b[0] + p[2] * c[0]) + t[0],
                s * (p[0] * a[1] + p[1] * b[1] + p[2] * c[1]) + t[1],
                s * (p[0] * a[2] + p[1] * b[2] + p[2] * c[2]) + t[2],
            ]
        };
        vs = vs.iter().map(|p| xf(*p)).collect();
        let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
        flip = det * s * s * s < 0.0;
        for f in faces.iter_mut() {
            if let Some(lp) = f.loops.as_mut() {
                for g in lp.iter_mut() {
                    for r in g.iter_mut() {
                        for p in r.iter_mut() {
                            *p = xf(*p);
                        }
                    }
                }
            }
        }
    }
    if flip {
        for t in tris.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
    }
    // closed: every edge used by exactly two triangles, once each way
    let mut edges: HashMap<u64, i32> = HashMap::new();
    for t in tris.chunks_exact(3) {
        for k in 0..3 {
            *edges.entry(dkey(t[k], t[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    let mut closed = !tris.is_empty();
    for (k, n) in &edges {
        let (a, b) = ((k / 4_294_967_296) as u32, (k % 4_294_967_296) as u32);
        if *n != 1 || edges.get(&dkey(b, a)) != Some(&1) {
            closed = false;
            break;
        }
    }
    // a closed shell whose faces disagree on the inside (a convention we read wrong) is made consistent, face by face
    if !closed && !sheet && make_consistent(&mut tris, &face_of) {
        closed = true;
    }
    let (mut vol, mut area) = (0.0, 0.0);
    for t in tris.chunks_exact(3) {
        let (p, q, r) = (vs[t[0] as usize], vs[t[1] as usize], vs[t[2] as usize]);
        vol += dot(p, cross(q, r)) / 6.0;
        area += len(cross(sub(q, p), sub(r, p))) / 2.0;
    }
    if closed && vol < 0.0 {
        for t in tris.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
        vol = -vol;
    }
    let mut bx = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut pos: Vec<f64> = Vec::with_capacity(vs.len() * 3);
    for p in &vs {
        pos.extend_from_slice(p);
        for k in 0..3 {
            bx[k] = js::min(bx[k], p[k]);
            bx[k + 3] = js::max(bx[k + 3], p[k]);
        }
    }
    Mesh {
        positions: pos,
        triangles: tris,
        face_of,
        faces,
        closed,
        sheet: sheet || !closed,
        volume: if closed { Some(vol) } else { None },
        area,
        box_: bx,
    }
}

/// Faces turned the wrong way in an otherwise closed shell: flip whole faces so that every edge is used once each way.
/// True when that made the shell closed (T changed in place), else false (T unchanged).
fn make_consistent(t: &mut [u32], face_of: &[u32]) -> bool {
    let ukey = |a: u32, b: u32| if a < b { dkey(a, b) } else { dkey(b, a) };
    // undirected edge → [triangle…], in the order first met
    let mut und: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    let mut order: Vec<u64> = Vec::new();
    for (ti, tri) in t.chunks_exact(3).enumerate() {
        for k in 0..3 {
            let kk = ukey(tri[k], tri[(k + 1) % 3]);
            let l = und.entry(kk).or_insert_with(|| {
                order.push(kk);
                Vec::new()
            });
            l.push(ti);
        }
    }
    if und.values().any(|l| l.len() != 2) {
        return false;
    }
    let nf = face_of.iter().copied().max().map_or(0, |m| m as usize + 1);
    let mut flip_f = vec![0i8; nf]; // 0 unknown, 1 keep, -1 flip
    let dir_of = |t: &[u32], tri: usize, a: u32, b: u32| -> i32 {
        for k in 0..3 {
            if t[tri * 3 + k] == a && t[tri * 3 + (k + 1) % 3] == b {
                return 1;
            }
        }
        -1
    };
    let mut has_tris = vec![false; nf];
    for &f in face_of {
        has_tris[f as usize] = true;
    }
    // faces next to each other: same face's triangles agree already (made so above); across faces: opposite directions
    let mut adj: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
    for kk in &order {
        let Some(l) = und.get(kk) else { continue };
        let (t1, t2) = (l[0], l[1]);
        let (f1, f2) = (face_of[t1] as usize, face_of[t2] as usize);
        let (a, b) = ((kk / 4_294_967_296) as u32, (kk % 4_294_967_296) as u32);
        let same = dir_of(t, t1, a, b) == dir_of(t, t2, a, b); // same direction = they disagree
        if f1 == f2 {
            if same {
                return false;
            }
            continue;
        }
        adj.entry(f1).or_default().push((f2, same));
        adj.entry(f2).or_default().push((f1, same));
    }
    for f0 in 0..nf {
        if flip_f[f0] != 0 || !has_tris[f0] {
            continue;
        }
        flip_f[f0] = 1;
        let mut stack = vec![f0];
        while let Some(f) = stack.pop() {
            if let Some(list) = adj.get(&f) {
                for &(g, same) in list {
                    let want = if same { -flip_f[f] } else { flip_f[f] };
                    if flip_f[g] == 0 {
                        flip_f[g] = want;
                        stack.push(g);
                    } else if flip_f[g] != want {
                        return false;
                    }
                }
            }
        }
    }
    for (ti, f) in face_of.iter().enumerate() {
        if flip_f[*f as usize] == -1 {
            t.swap(ti * 3 + 1, ti * 3 + 2);
        }
    }
    true
}
