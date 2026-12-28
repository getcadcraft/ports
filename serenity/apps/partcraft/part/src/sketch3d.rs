//! sketch3d.js (0.17.0): a sketch drawn in space, DOM-free: points `(x, y, z)` and lines with relations between them,
//! splines, arcs and circles, mirror and patterns, a damped least-norm Newton solve with the rank analysis, rigid
//! Move/Turn, and the reader for part files. The JavaScript's plain data records are typed structs here; `to_json`
//! writes them in the JavaScript's shape (fields that are undefined there are left out).
//!
//! Every function follows the JavaScript's order of operations so the numbers agree. A refusal the JavaScript throws
//! (`error.code`) is a `Fail { code, data }`. Not carried over: the JS closures of the solve are kept private (`system`
//! etc. are the same maths on index-based unknowns), and `Map`/`Set` results are returned as vectors (insertion order).
//!
//! Spec gaps: the JavaScript throws a `TypeError` for ids that name nothing (`byId(...).x` of `undefined`); here such
//! reads give NaN or leave the thing alone. A relation reference that is not a string (or a `{ spline, side }`) makes
//! `match_refs` refuse, as the JavaScript's `kindOf` of it is null.

#![allow(clippy::too_many_arguments)]

use crate::js;
use crate::sketch3d_arc::{arc_curve, circle_curve, sweep_of, turn};
use crate::vec::{V3, add, cross, dot, len, mul, norm, sub};
use cc_m3d::nurbs_curve::{self as crv, Curve};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const COPY_MAX: usize = 200;
pub const SPLINE_MIN: usize = 3;
pub const SPLINE_MAX: usize = 50;
pub const MAX_POINTS: usize = 2000;
pub const MAX_LINES: usize = 2000;
pub const MAX_CONSTRAINTS: usize = 4000;
pub const MAX_SPLINES: usize = 200;
pub const MAX_ARCS: usize = 2000;
pub const MAX_CIRCLES: usize = 2000;
/// `ROUND_DIMS`.
pub const ROUND_DIMS: [&str; 3] = ["radius", "diameter", "arclength"];
const AXIS: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const PI: f64 = std::f64::consts::PI;

/// An error the JavaScript throws with a `code` (and some `data`).
#[derive(Clone, Debug, PartialEq)]
pub struct Fail {
    pub code: String,
    pub data: Option<Value>,
}
/// The model has no such thing (what the JavaScript's `resolve` / `env` callbacks signal by throwing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;
type R<T> = Result<T, Fail>;
fn fail<T>(code: &str) -> R<T> {
    Err(Fail { code: code.to_string(), data: None })
}
fn fail_with<T>(code: &str, data: Value) -> R<T> {
    Err(Fail { code: code.to_string(), data: Some(data) })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub bind: Option<Value>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    pub a: String,
    pub b: String,
    pub construction: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    pub id: String,
    pub pts: Vec<String>,
    pub degree: usize,
    pub closed: bool,
    pub construction: bool,
    pub nopoly: bool,
}
/// An arc (`a` and `b` set) or a circle (`r` set).
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub id: String,
    pub c: String,
    pub a: Option<String>,
    pub b: Option<String>,
    pub r: f64,
    pub n: V3,
    pub construction: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Frame3 {
    pub o: V3,
    pub n: V3,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub id: String,
    pub ty: String,
    pub refs: Vec<String>,
    pub value: Option<f64>,
    pub at: Option<V3>,
    pub plane: Option<Value>,
    pub frame: Option<Frame3>,
    pub pattern: Option<String>,
    pub k: usize,
    pub k2: usize,
}
/// The optional fields `addConstraint` takes from its `extra` object.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub value: Option<f64>,
    pub at: Option<V3>,
    pub plane: Option<Value>,
    pub frame: Option<Frame3>,
    pub pattern: Option<String>,
    pub k: usize,
    pub k2: usize,
}
/// A direction or an axis of a record.
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    Axis { axis: usize, through: Option<String> },
    Line { id: String },
    Edge { r#ref: Value, o: V3, d: V3 },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub at: [usize; 2],
    pub ids: Vec<Option<String>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub plane: Option<Value>,
    pub dir: Option<Guide>,
    pub n: f64,
    pub step: f64,
    pub dir2: Option<Guide>,
    pub n2: Option<f64>,
    pub step2: f64,
    pub axis: Option<Guide>,
    pub angle: f64,
    pub total: bool,
    pub of: Vec<String>,
    pub copies: Vec<Copy>,
}
impl Record {
    pub fn new(kind: &str) -> Record {
        Record {
            id: String::new(),
            kind: kind.to_string(),
            plane: None,
            dir: None,
            n: f64::NAN,
            step: f64::NAN,
            dir2: None,
            n2: None,
            step2: f64::NAN,
            axis: None,
            angle: f64::NAN,
            total: true,
            of: Vec::new(),
            copies: Vec::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sketch3d {
    pub points: Vec<Point>,
    pub lines: Vec<Line>,
    pub constraints: Vec<Constraint>,
    pub splines: Vec<Spline>,
    pub arcs: Vec<Round>,
    pub circles: Vec<Round>,
    pub patterns: Vec<Record>,
}

/// What a relation type takes.
pub struct TypeInfo {
    pub refs: &'static [&'static [&'static str]],
    pub value: bool,
    pub plane: bool,
    pub tie: bool,
    pub end: bool,
}
const T0: TypeInfo = TypeInfo { refs: &[], value: false, plane: false, tie: false, end: false };
/// `TYPES[type]`.
pub fn types(ty: &str) -> Option<TypeInfo> {
    Some(match ty {
        "coincident" => TypeInfo { refs: &[&["point", "point"]], ..T0 },
        "fixed" => TypeInfo { refs: &[&["point"]], ..T0 },
        "alongx" | "alongy" | "alongz" => TypeInfo { refs: &[&["line"], &["point", "point"]], ..T0 },
        "parallel" | "perpendicular" | "equal" => TypeInfo { refs: &[&["line", "line"]], ..T0 },
        "distance" => TypeInfo { refs: &[&["point", "point"], &["line"]], value: true, ..T0 },
        "angle" => TypeInfo { refs: &[&["line", "line"]], value: true, ..T0 },
        "onplane" => TypeInfo { refs: &[&["point"], &["curve"]], plane: true, ..T0 },
        "radius" | "diameter" => TypeInfo { refs: &[&["curve"]], value: true, ..T0 },
        "arclength" => TypeInfo { refs: &[&["arc"]], value: true, ..T0 },
        "equalradius" | "concentric" => TypeInfo { refs: &[&["curve", "curve"]], ..T0 },
        "oncurve" => TypeInfo { refs: &[&["point", "curve"]], ..T0 },
        "tangent" => TypeInfo { refs: &[&["line", "curve"], &["curve", "curve"]], ..T0 },
        "normalx" | "normaly" | "normalz" => TypeInfo { refs: &[&["curve"]], ..T0 },
        "online" | "midpoint" => TypeInfo { refs: &[&["point", "line"]], ..T0 },
        "tangentend" => TypeInfo { refs: &[&["line", "line"]], end: true, ..T0 },
        "mirror" => TypeInfo { refs: &[&["point", "point"]], plane: true, tie: true, ..T0 },
        "offset" | "turned" => TypeInfo { refs: &[&["point", "point"]], tie: true, ..T0 },
        _ => return None,
    })
}
fn is_tie(ty: &str) -> bool {
    types(ty).is_some_and(|t| t.tie)
}
/// `TIE_OF[kind]`.
pub fn tie_of(kind: &str) -> Option<&'static str> {
    match kind {
        "mirror" => Some("mirror"),
        "linear" => Some("offset"),
        "circular" => Some("turned"),
        _ => None,
    }
}

fn num_js(x: f64) -> String {
    js::num_str(x)
}
fn jn(x: f64) -> Value {
    crate::jv::num(x)
}
fn v3j(p: V3) -> Value {
    crate::jv::pt3(p)
}

// ---------------------------------------------------------------- the sketch

pub fn new_sketch3d() -> Sketch3d {
    Sketch3d::default()
}
/// `curvesOf(sk)`: the arcs, then the circles.
pub fn curves_of(sk: &Sketch3d) -> Vec<&Round> {
    sk.arcs.iter().chain(sk.circles.iter()).collect()
}
pub fn curve_by_id<'a>(sk: &'a Sketch3d, id: &str) -> Option<&'a Round> {
    sk.arcs.iter().find(|c| c.id == id).or_else(|| sk.circles.iter().find(|c| c.id == id))
}
fn curve_mut<'a>(sk: &'a mut Sketch3d, id: &str) -> Option<&'a mut Round> {
    if let Some(i) = sk.arcs.iter().position(|c| c.id == id) {
        return sk.arcs.get_mut(i);
    }
    let i = sk.circles.iter().position(|c| c.id == id)?;
    sk.circles.get_mut(i)
}
/// `curvePointIds(e)`.
pub fn curve_point_ids(e: &Round) -> Vec<String> {
    match (&e.a, &e.b) {
        (Some(a), Some(b)) => vec![e.c.clone(), a.clone(), b.clone()],
        _ => vec![e.c.clone()],
    }
}
pub fn point<'a>(sk: &'a Sketch3d, id: &str) -> Option<&'a Point> {
    sk.points.iter().find(|p| p.id == id)
}
fn point_mut<'a>(sk: &'a mut Sketch3d, id: &str) -> Option<&'a mut Point> {
    sk.points.iter_mut().find(|p| p.id == id)
}
pub fn line<'a>(sk: &'a Sketch3d, id: &str) -> Option<&'a Line> {
    sk.lines.iter().find(|l| l.id == id)
}
pub fn spline<'a>(sk: &'a Sketch3d, id: &str) -> Option<&'a Spline> {
    sk.splines.iter().find(|c| c.id == id)
}
/// `xyz(p)`.
pub fn xyz(p: &Point) -> V3 {
    [p.x, p.y, p.z]
}
/// `xyz(byId(sk, id))` of a point (NaN when there is none: the JavaScript would throw).
pub fn pxyz(sk: &Sketch3d, id: &str) -> V3 {
    point(sk, id).map_or([f64::NAN; 3], xyz)
}
/// `splineDegree(c)`.
pub fn spline_degree(c: &Spline) -> usize {
    if c.pts.len() == 3 { 2 } else { 3 }
}
/// `sideCount(c)`.
pub fn side_count(c: &Spline) -> usize {
    if c.closed { c.pts.len() } else { c.pts.len().saturating_sub(1) }
}
/// `sideId(spline, k)`.
pub fn side_id(spline: &str, k: usize) -> String {
    format!("{spline}:{k}")
}

/// A side of a spline's polygon.
#[derive(Clone, Debug)]
pub struct Side<'a> {
    pub spline: &'a Spline,
    pub side: usize,
    pub a: &'a str,
    pub b: &'a str,
}
/// `sideOf(sk, "S1:2")`.
pub fn side_of<'a>(sk: &'a Sketch3d, r: &str) -> Option<Side<'a>> {
    let (s, k) = r.split_once(':')?;
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !(s.starts_with('S') && digits(&s[1..]) && digits(k)) {
        return None;
    }
    let c = spline(sk, s)?;
    let k: usize = k.parse().ok()?;
    if k < side_count(c) {
        let a = c.pts.get(k)?;
        let b = c.pts.get((k + 1) % c.pts.len())?;
        Some(Side { spline: c, side: k, a, b })
    } else {
        None
    }
}
/// `lineOf(sk, id)`: a line or a polygon side as its two point ids.
pub fn line_ends(sk: &Sketch3d, id: &str) -> Option<(String, String)> {
    if let Some(l) = line(sk, id) {
        return Some((l.a.clone(), l.b.clone()));
    }
    side_of(sk, id).map(|s| (s.a.to_string(), s.b.to_string()))
}
/// `kindOf(sk, id)`.
pub fn kind_of(sk: &Sketch3d, id: &str) -> Option<&'static str> {
    if point(sk, id).is_some() {
        Some("point")
    } else if line(sk, id).is_some() {
        Some("line")
    } else if spline(sk, id).is_some() {
        Some("spline")
    } else if sk.arcs.iter().any(|c| c.id == id) {
        Some("arc")
    } else if sk.circles.iter().any(|c| c.id == id) {
        Some("circle")
    } else if side_of(sk, id).is_some() {
        Some("side")
    } else {
        None
    }
}
/// `refOf(r)`: a `{ spline, side }` reference as its id; `None` for a thing that is no reference.
pub fn ref_of(r: &Value) -> Option<String> {
    match r {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => match (o.get("spline").and_then(Value::as_str), o.get("side").and_then(Value::as_f64)) {
            (Some(s), Some(k)) => Some(format!("{s}:{}", num_js(k))),
            _ => None,
        },
        _ => None,
    }
}

fn next_id(ids: &[&str], prefix: &str) -> String {
    let mut n = 0.0f64;
    for id in ids {
        let v = js::str_num(id.get(prefix.len()..).unwrap_or(""));
        let v = if v.is_nan() { 0.0 } else { v };
        n = js::max(n, v);
    }
    format!("{prefix}{}", num_js(n + 1.0))
}
pub fn add_point(sk: &mut Sketch3d, p: V3, bind: Option<Value>) -> String {
    let ids: Vec<&str> = sk.points.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "P");
    sk.points.push(Point { id: id.clone(), x: p[0], y: p[1], z: p[2], bind });
    id
}
/// An arc from point `a` to point `b` about the centre point `c`, counter-clockwise about `n`. → id.
pub fn add_arc(sk: &mut Sketch3d, c: &str, a: &str, b: &str, n: V3, construction: bool) -> Option<String> {
    let distinct = c != a && c != b && a != b;
    if !distinct || sk.arcs.len() >= MAX_ARCS || ![c, a, b].iter().all(|id| kind_of(sk, id) == Some("point")) || !(len(n) > 1e-12) {
        return None;
    }
    let ids: Vec<&str> = sk.arcs.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "A");
    sk.arcs.push(Round {
        id: id.clone(),
        c: c.to_string(),
        a: Some(a.to_string()),
        b: Some(b.to_string()),
        r: f64::NAN,
        n: norm(n),
        construction,
    });
    Some(id)
}
pub fn add_circle(sk: &mut Sketch3d, c: &str, r: f64, n: V3, construction: bool) -> Option<String> {
    if sk.circles.len() >= MAX_CIRCLES || kind_of(sk, c) != Some("point") || !(r > 1e-9) || !(len(n) > 1e-12) {
        return None;
    }
    let ids: Vec<&str> = sk.circles.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "O");
    sk.circles.push(Round { id: id.clone(), c: c.to_string(), a: None, b: None, r, n: norm(n), construction });
    Some(id)
}
/// An arc or a circle as numbers (`curveGeometry`).
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub c: V3,
    pub n: V3,
    pub r: f64,
    pub ends: Option<(V3, V3)>,
    pub sweep: f64,
}
pub fn curve_geometry(sk: &Sketch3d, id: &str) -> Option<Geometry> {
    let e = curve_by_id(sk, id)?;
    let c = pxyz(sk, &e.c);
    match (&e.a, &e.b) {
        (Some(a), Some(b)) => {
            let (a, b) = (pxyz(sk, a), pxyz(sk, b));
            Some(Geometry { c, n: e.n, r: len(sub(a, c)), ends: Some((a, b)), sweep: sweep_of(c, e.n, a, b) })
        }
        _ => Some(Geometry { c, n: e.n, r: e.r, ends: None, sweep: 2.0 * PI }),
    }
}
/// `curveNurbs(sk, id)`.
pub fn curve_nurbs(sk: &Sketch3d, id: &str) -> Result<Curve, &'static str> {
    let g = curve_geometry(sk, id).ok_or("no such curve")?;
    match g.ends {
        Some((a, b)) => arc_curve(g.c, g.n, a, b),
        None => circle_curve(g.c, g.n, g.r),
    }
}
/// `curveLength(sk, id)`.
pub fn curve_length(sk: &Sketch3d, id: &str) -> f64 {
    curve_geometry(sk, id).map_or(f64::NAN, |g| g.r * g.sweep)
}
pub fn add_line(sk: &mut Sketch3d, a: &str, b: &str, construction: bool) -> Option<String> {
    if a == b {
        return None;
    }
    let ids: Vec<&str> = sk.lines.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "L");
    sk.lines.push(Line { id: id.clone(), a: a.to_string(), b: b.to_string(), construction });
    Some(id)
}

/// `sharedEnd(sk, a, b)`: the point two arcs both end at.
pub fn shared_end(sk: &Sketch3d, a: &str, b: &str) -> Option<String> {
    let p = curve_by_id(sk, a)?;
    let q = curve_by_id(sk, b)?;
    let (pa, pb) = (p.a.as_ref()?, p.b.as_ref()?);
    let (qa, qb) = (q.a.as_ref()?, q.b.as_ref()?);
    [pa, pb].into_iter().find(|id| *id == qa || *id == qb).cloned()
}

/// `matchRefs(sk, type, refs)`: the references in the order the relation wants them, or `None`.
pub fn match_refs(sk: &Sketch3d, ty: &str, refs: &[Value]) -> Option<Vec<String>> {
    let t = types(ty)?;
    let refs: Vec<String> = refs.iter().map(ref_of).collect::<Option<Vec<_>>>()?;
    if t.end {
        let line_id = refs.iter().find(|id| kind_of(sk, id) == Some("line"));
        let side_ref = refs.iter().find(|id| kind_of(sk, id) == Some("side"));
        let (Some(line_id), Some(side_ref)) = (line_id, side_ref) else { return None };
        if refs.len() != 2 {
            return None;
        }
        let l = line(sk, line_id)?;
        let e = side_of(sk, side_ref)?;
        let c = e.spline;
        let end = if c.closed {
            None
        } else {
            let first = if e.side == 0 { c.pts.first() } else { None };
            let last = if e.side + 1 == side_count(c) { c.pts.last() } else { None };
            [first, last].into_iter().find(|p| p.is_some_and(|p| *p == l.a || *p == l.b))
        };
        return if end.is_some() { Some(vec![line_id.clone(), side_ref.clone()]) } else { None };
    }
    for want in t.refs {
        let distinct: HashSet<&String> = refs.iter().collect();
        if want.len() != refs.len() || distinct.len() != refs.len() {
            continue;
        }
        let mut left: Vec<String> = refs.clone();
        let mut out: Vec<String> = Vec::new();
        for k in *want {
            let i = left.iter().position(|id| {
                let is = kind_of(sk, id);
                is == Some(*k) || (*k == "line" && is == Some("side")) || (*k == "curve" && (is == Some("arc") || is == Some("circle")))
            });
            let Some(i) = i else { break };
            out.push(left.remove(i));
        }
        if out.len() == want.len() && ty == "tangent" && want[0] == "curve" && shared_end(sk, &out[0], &out[1]).is_none() {
            continue;
        }
        if out.len() == want.len() {
            return Some(out);
        }
    }
    None
}

/// `roundKinds(sk, id)`.
pub fn round_kinds(sk: &Sketch3d, id: &str) -> Vec<&'static str> {
    if kind_of(sk, id) == Some("arc") { ROUND_DIMS.to_vec() } else { vec!["radius", "diameter"] }
}
/// `defaultRoundKind(sk, id)`.
pub fn default_round_kind(sk: &Sketch3d, id: &str) -> &'static str {
    if kind_of(sk, id) == Some("circle") { "diameter" } else { "radius" }
}
/// `holdsRadius(sk, id, but)`.
pub fn holds_radius(sk: &Sketch3d, id: &str, but: Option<&str>) -> bool {
    sk.constraints
        .iter()
        .any(|c| Some(c.id.as_str()) != but && (c.ty == "radius" || c.ty == "diameter") && c.refs.first().map(String::as_str) == Some(id))
}
/// `valueOk(sk, type, refs, value, id)`.
pub fn value_ok(sk: &Sketch3d, ty: &str, refs: &[String], value: f64, id: Option<&str>) -> bool {
    if !value.is_finite() {
        return false;
    }
    match ty {
        "radius" => value > 1e-6,
        "diameter" => value > 2e-6,
        "arclength" => {
            let r0 = refs.first().map_or("", String::as_str);
            value > 1e-6
                && (!holds_radius(sk, r0, id) || value < 2.0 * PI * curve_geometry(sk, r0).map_or(f64::NAN, |g| g.r) * (1.0 - 1e-9))
        }
        _ => value >= 0.0 && (ty != "angle" || value <= 180.0),
    }
}
/// `setRoundKind(sk, cid, type)`: the relation as it is after, or `None`.
pub fn set_round_kind(sk: &mut Sketch3d, cid: &str, ty: &str) -> Option<Constraint> {
    let i = sk.constraints.iter().position(|x| x.id == cid)?;
    let c = sk.constraints.get(i)?.clone();
    let r0 = c.refs.first().cloned().unwrap_or_default();
    if !ROUND_DIMS.contains(&c.ty.as_str()) || !round_kinds(sk, &r0).contains(&ty) {
        return None;
    }
    if c.ty == ty {
        return Some(c);
    }
    let cv = c.value.unwrap_or(f64::NAN);
    let value = if c.ty == "radius" && ty == "diameter" {
        2.0 * cv
    } else if c.ty == "diameter" && ty == "radius" {
        cv / 2.0
    } else {
        measure(sk, ty, &c.refs)
    };
    let m = sk.constraints.get_mut(i)?;
    m.ty = ty.to_string();
    m.value = Some(value);
    Some(m.clone())
}
/// `addConstraint(sk, type, refs, extra)`: the new relation's id, or `None` when it does not fit.
pub fn add_constraint(sk: &mut Sketch3d, ty: &str, refs: &[Value], extra: Extra) -> Option<String> {
    let r = match_refs(sk, ty, refs)?;
    let ids: Vec<&str> = sk.constraints.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "C");
    let t = types(ty)?;
    let mut c = Constraint {
        id,
        ty: ty.to_string(),
        refs: r.clone(),
        value: extra.value,
        at: extra.at,
        plane: extra.plane.filter(|p| !p.is_null()),
        frame: extra.frame,
        pattern: extra.pattern,
        k: extra.k,
        k2: extra.k2,
    };
    if t.value && !c.value.is_some_and(f64::is_finite) {
        c.value = Some(measure(sk, ty, &r));
    }
    if ROUND_DIMS.contains(&ty) && !value_ok(sk, ty, &r, c.value.unwrap_or(f64::NAN), Some(&c.id)) {
        return None;
    }
    if ty == "fixed" && c.at.is_none() {
        c.at = Some(pxyz(sk, r.first()?));
    }
    if t.plane && c.plane.is_none() {
        return None;
    }
    if t.tie && c.pattern.as_deref().is_none_or(str::is_empty) {
        return None;
    }
    let id = c.id.clone();
    sk.constraints.push(c);
    Some(id)
}

/// `guidePoints(sk, rec)`.
pub fn guide_points(sk: &Sketch3d, rec: &Record) -> Vec<String> {
    let mut out = Vec::new();
    for g in [&rec.dir, &rec.dir2, &rec.axis].into_iter().flatten() {
        if let Guide::Line { id } = g {
            if let Some(l) = line(sk, id) {
                out.push(l.a.clone());
                out.push(l.b.clone());
            }
        }
        if let Guide::Axis { through: Some(t), .. } = g {
            if !t.is_empty() {
                out.push(t.clone());
            }
        }
    }
    out
}
fn guide_gone(rec: &Record, gone: &HashSet<String>) -> bool {
    [&rec.dir, &rec.dir2, &rec.axis].into_iter().flatten().any(|g| match g {
        Guide::Line { id } => gone.contains(id),
        Guide::Axis { through: Some(t), .. } => gone.contains(t),
        _ => false,
    })
}
fn unused(sk: &Sketch3d, ids: &[String], gone: &HashSet<String>) -> Vec<String> {
    ids.iter()
        .filter(|id| {
            !sk.lines.iter().any(|l| !gone.contains(&l.id) && (l.a == **id || l.b == **id))
                && !sk.splines.iter().any(|c| !gone.contains(&c.id) && c.pts.contains(id))
                && !curves_of(sk).iter().any(|c| !gone.contains(&c.id) && curve_point_ids(c).contains(id))
        })
        .cloned()
        .collect()
}
fn reshape(sk: &mut Sketch3d, ci: usize, pts: Vec<String>) {
    let Some(c) = sk.splines.get(ci).cloned() else { return };
    let was = &c.pts;
    let mut to: HashMap<String, String> = HashMap::new();
    for k in 0..side_count(&c) {
        let (Some(a), Some(b)) = (was.get(k), was.get((k + 1) % was.len())) else { continue };
        let i = pts.iter().position(|p| p == a);
        let j = pts.iter().position(|p| p == b);
        if let (Some(i), Some(j)) = (i, j) {
            if j == i + 1 || (c.closed && i + 1 == pts.len() && j == 0) {
                to.insert(side_id(&c.id, k), side_id(&c.id, i));
            }
        }
    }
    let pre = format!("{}:", c.id);
    sk.constraints.retain(|x| x.refs.iter().all(|r| !r.starts_with(&pre) || to.contains_key(r)));
    for x in &mut sk.constraints {
        for r in &mut x.refs {
            if let Some(t) = to.get(r) {
                *r = t.clone();
            }
        }
    }
    if let Some(m) = sk.splines.get_mut(ci) {
        m.pts = pts;
        m.degree = spline_degree(m);
    }
}

/// `remove(sk, ids)`: take away points, lines, splines and relations (see the JavaScript's header comment).
pub fn remove(sk: &mut Sketch3d, ids: &[String]) {
    let mut gone: HashSet<String> = ids.iter().map(|id| side_of(sk, id).map_or_else(|| id.clone(), |s| s.spline.id.clone())).collect();
    let mut size = usize::MAX;
    while size != gone.len() {
        size = gone.len();
        let mut ends: Vec<String> = Vec::new();
        for l in &sk.lines {
            if gone.contains(&l.a) || gone.contains(&l.b) {
                gone.insert(l.id.clone());
            }
        }
        for c in &sk.splines {
            if c.pts.iter().filter(|p| !gone.contains(*p)).count() < SPLINE_MIN {
                gone.insert(c.id.clone());
            }
        }
        for c in curves_of(sk) {
            if curve_point_ids(c).iter().any(|p| gone.contains(p)) {
                gone.insert(c.id.clone());
            }
        }
        for l in &sk.lines {
            if gone.contains(&l.id) {
                ends.push(l.a.clone());
                ends.push(l.b.clone());
            }
        }
        for c in &sk.splines {
            if gone.contains(&c.id) {
                ends.extend(c.pts.iter().cloned());
            }
        }
        for c in curves_of(sk) {
            if gone.contains(&c.id) {
                ends.extend(curve_point_ids(c));
            }
        }
        let mut seen = HashSet::new();
        ends.retain(|e| seen.insert(e.clone()));
        for id in unused(sk, &ends, &gone) {
            gone.insert(id);
        }
        for rec in &sk.patterns {
            for (j, o) in rec.of.iter().enumerate() {
                if !gone.contains(o) {
                    continue;
                }
                for e in &rec.copies {
                    if let Some(Some(id)) = e.ids.get(j) {
                        if id != o {
                            gone.insert(id.clone());
                        }
                    }
                }
            }
        }
    }
    for ci in 0..sk.splines.len() {
        let Some(c) = sk.splines.get(ci) else { continue };
        if !gone.contains(&c.id) && c.pts.iter().any(|p| gone.contains(p)) {
            let pts: Vec<String> = c.pts.iter().filter(|p| !gone.contains(*p)).cloned().collect();
            reshape(sk, ci, pts);
        }
    }
    let mut dead: HashSet<String> = HashSet::new();
    if !sk.patterns.is_empty() {
        let recs = std::mem::take(&mut sk.patterns);
        for mut rec in recs {
            let lost_guide = guide_gone(&rec, &gone);
            let keep: Vec<bool> = rec.of.iter().map(|o| !gone.contains(o)).collect();
            let kept = |j: usize| keep.get(j).copied().unwrap_or(false);
            rec.of = rec.of.iter().enumerate().filter(|(j, _)| kept(*j)).map(|(_, o)| o.clone()).collect();
            rec.copies = rec
                .copies
                .iter()
                .map(|e| Copy {
                    at: e.at,
                    ids: e
                        .ids
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| kept(*j))
                        .map(|(_, id)| id.clone().filter(|id| !gone.contains(id)))
                        .collect(),
                })
                .collect();
            let live = !lost_guide
                && rec
                    .copies
                    .iter()
                    .any(|e| e.ids.iter().enumerate().any(|(j, id)| id.as_ref().is_some_and(|id| rec.of.get(j) != Some(id))));
            if live {
                sk.patterns.push(rec);
            } else {
                dead.insert(rec.id.clone());
            }
        }
    }
    sk.lines.retain(|l| !gone.contains(&l.id));
    sk.arcs.retain(|c| !gone.contains(&c.id));
    sk.circles.retain(|c| !gone.contains(&c.id));
    sk.splines.retain(|c| !gone.contains(&c.id));
    sk.points.retain(|p| !gone.contains(&p.id));
    sk.constraints.retain(|c| {
        !gone.contains(&c.id)
            && !c.pattern.as_ref().is_some_and(|p| dead.contains(p))
            && c.refs.iter().all(|id| !gone.contains(id) && !gone.contains(id.split(':').next().unwrap_or("")))
    });
}

// ---------------------------------------------------------------- splines

/// `addSpline(sk, pts, { closed, construction })`.
pub fn add_spline(sk: &mut Sketch3d, pts: &[String], closed: bool, construction: bool, nopoly: bool) -> Option<String> {
    let distinct: HashSet<&String> = pts.iter().collect();
    if pts.len() < SPLINE_MIN
        || pts.len() > SPLINE_MAX
        || distinct.len() != pts.len()
        || sk.splines.len() >= MAX_SPLINES
        || !pts.iter().all(|id| kind_of(sk, id) == Some("point"))
    {
        return None;
    }
    let ids: Vec<&str> = sk.splines.iter().map(|q| q.id.as_str()).collect();
    let id = next_id(&ids, "S");
    sk.splines.push(Spline { id: id.clone(), pts: pts.to_vec(), degree: if pts.len() == 3 { 2 } else { 3 }, closed, construction, nopoly });
    Some(id)
}

const KEEPS_DIRECTION: [&str; 7] = ["alongx", "alongy", "alongz", "parallel", "perpendicular", "angle", "tangentend"];

fn frame_of(sk: &Sketch3d, rec: &Record) -> Option<Frame3> {
    if rec.kind == "mirror" {
        sk.constraints.iter().find(|c| c.pattern.as_deref() == Some(rec.id.as_str()) && c.frame.is_some()).and_then(|c| c.frame.clone())
    } else {
        None
    }
}

/// `insertControl(sk, ref)`: a new control point in the middle of a side. → `(id, dropped)`.
pub fn insert_control(sk: &mut Sketch3d, r: &str) -> R<Option<(String, usize)>> {
    let Some(e) = side_of(sk, r) else { return Ok(None) };
    let (cid, k, ea, eb) = (e.spline.id.clone(), e.side, e.a.to_string(), e.b.to_string());
    let c = e.spline.clone();
    if c.pts.len() >= SPLINE_MAX || sk.points.len() >= MAX_POINTS {
        return Ok(None);
    }
    if copy_ids(sk).contains(&c.id) {
        return fail("copy_spline");
    }
    let (pa, pb) = (pxyz(sk, &ea), pxyz(sk, &eb));
    let id = add_point(sk, mul(add(pa, pb), 0.5), None);
    let at_end = !c.closed && k + 1 == side_count(&c) && k > 0;
    let before = sk.constraints.len();
    let sid = side_id(&c.id, k);
    sk.constraints.retain(|x| !x.refs.contains(&sid) || KEEPS_DIRECTION.contains(&x.ty.as_str()));
    let dropped = before - sk.constraints.len();
    let pre = format!("{}:", c.id);
    for x in &mut sk.constraints {
        for r in &mut x.refs {
            let m: Option<usize> = if r.starts_with(&pre) { r[pre.len()..].parse().ok() } else { None };
            if let Some(m) = m {
                if m > k || (m == k && at_end) {
                    *r = side_id(&c.id, m + 1);
                }
            }
        }
    }
    if let Some(ci) = sk.splines.iter().position(|s| s.id == cid) {
        if let Some(m) = sk.splines.get_mut(ci) {
            m.pts.insert(k + 1, id.clone());
            m.degree = spline_degree(m);
        }
    }
    for ri in 0..sk.patterns.len() {
        let Some(rec) = sk.patterns.get(ri).cloned() else { continue };
        let Some(j) = rec.of.iter().position(|o| *o == c.id) else { continue };
        let at = rec.of.iter().filter(|o| kind_of(sk, o) == Some("point")).count();
        let mut rec = rec;
        rec.of.insert(at, id.clone());
        let frame = frame_of(sk, &rec);
        let snap = rec.clone();
        for copy in &mut rec.copies {
            let mut made: Option<String> = None;
            let sp = copy.ids.get(j).cloned().flatten();
            if let Some(sp) = sp {
                if spline(sk, &sp).is_some() {
                    let pl = Placer::new(sk, &snap, copy.at[0], copy.at[1], frame.as_ref());
                    let q = pl.put(pxyz(sk, &id), &|i| pxyz(sk, i));
                    let m = add_point(sk, q, None);
                    let extra = Extra {
                        pattern: Some(snap.id.clone()),
                        k: copy.at[0],
                        k2: copy.at[1],
                        plane: if snap.kind == "mirror" { snap.plane.clone() } else { None },
                        frame: if snap.kind == "mirror" { frame.clone() } else { None },
                        ..Extra::default()
                    };
                    if let Some(t) = tie_of(&snap.kind) {
                        add_constraint(sk, t, &[Value::String(id.clone()), Value::String(m.clone())], extra);
                    }
                    if let Some(s) = sk.splines.iter_mut().find(|s| s.id == sp) {
                        s.pts.insert(k + 1, m.clone());
                        s.degree = spline_degree(s);
                    }
                    made = Some(m);
                }
            }
            copy.ids.insert(at.min(copy.ids.len()), made);
        }
        if let Some(slot) = sk.patterns.get_mut(ri) {
            *slot = rec;
        }
    }
    Ok(Some((id, dropped)))
}

/// `periodicCurve(P, tau, 1, deg)` for 3-D poles: `(knots, poles)`.
fn periodic_flat(pp: &[V3], tau: &[f64], deg: usize) -> (Vec<f64>, Vec<V3>) {
    let n = pp.len();
    let t = tau.get(n).copied().unwrap_or(f64::NAN) - tau.first().copied().unwrap_or(f64::NAN);
    let tk = |i: i64| -> f64 {
        let ni = n as i64;
        let q = i.div_euclid(ni.max(1));
        let r = (i - q * ni) as usize;
        tau.get(r).copied().unwrap_or(f64::NAN) + (q as f64) * t
    };
    let m = n + deg;
    let mut knots = Vec::new();
    for j in 0..=(m + deg) {
        knots.push(tk(j as i64 - deg as i64));
    }
    let poles: Vec<V3> = (0..m).map(|j| pp[j % n]).collect();
    (knots, poles)
}
fn clamped_uniform(m: usize, p: usize) -> Vec<f64> {
    let mut u = vec![0.0; p + 1];
    for i in 1..=(m.saturating_sub(p).saturating_sub(1)) {
        u.push(i as f64);
    }
    u.extend(std::iter::repeat_n(m.saturating_sub(p) as f64, p + 1));
    u
}
/// `splineCurve(sk, c)`: the curve of a spline (clamped; closed: cut from the periodic form).
pub fn spline_curve(sk: &Sketch3d, c: &Spline) -> Result<Curve, &'static str> {
    let pts: Vec<V3> = c.pts.iter().map(|id| pxyz(sk, id)).collect();
    let deg = spline_degree(c);
    if !c.closed {
        return Ok(Curve { deg, knots: clamped_uniform(pts.len(), deg), cvs: pts, w: None });
    }
    let tau: Vec<f64> = (0..=pts.len()).map(|i| i as f64).collect();
    let (knots, poles) = periodic_flat(&pts, &tau, deg);
    let (lo, hi) = (knots.get(deg).copied().unwrap_or(f64::NAN), knots.get(poles.len()).copied().unwrap_or(f64::NAN));
    let flat = Curve { deg, knots, cvs: poles, w: None };
    crv::segment(&flat, lo, hi)
}
/// `curvePoints(curve, per)`: points along the curve, `per` pieces to a span.
pub fn curve_points(curve: &Curve, per: usize) -> Vec<V3> {
    let (lo, hi) = crv::domain(curve);
    let mut ks: Vec<f64> = Vec::new();
    for k in &curve.knots {
        if *k >= lo && *k <= hi && !ks.contains(k) {
            ks.push(*k);
        }
    }
    let mut out = Vec::new();
    for i in 0..ks.len().saturating_sub(1) {
        for j in (if i > 0 { 1 } else { 0 })..=per {
            out.push(crv::point(curve, ks[i] + (ks[i + 1] - ks[i]) * j as f64 / per as f64));
        }
    }
    out
}
/// `splineLength(sk, id)`.
pub fn spline_length(sk: &Sketch3d, id: &str) -> Result<f64, &'static str> {
    let c = spline(sk, id).ok_or("no such spline")?;
    Ok(crv::arc_length(&spline_curve(sk, c)?, None, None))
}

fn unit(a: V3) -> V3 {
    norm(a)
}
fn angle_between(u: V3, v: V3) -> f64 {
    js::atan2(len(cross(u, v)), dot(u, v))
}

/// `measure(sk, type, refs)`: the value a Dimension would have now.
pub fn measure(sk: &Sketch3d, ty: &str, refs: &[String]) -> f64 {
    let dir = |id: &str| -> V3 {
        match line_ends(sk, id) {
            Some((a, b)) => sub(pxyz(sk, &b), pxyz(sk, &a)),
            None => [f64::NAN; 3],
        }
    };
    let r0 = refs.first().map_or("", String::as_str);
    let r1 = refs.get(1).map_or("", String::as_str);
    match ty {
        "distance" => {
            if refs.len() == 1 {
                len(dir(r0))
            } else {
                len(sub(pxyz(sk, r1), pxyz(sk, r0)))
            }
        }
        "angle" => angle_between(dir(r0), dir(r1)) * 180.0 / PI,
        "radius" => curve_geometry(sk, r0).map_or(f64::NAN, |g| g.r),
        "diameter" => 2.0 * curve_geometry(sk, r0).map_or(f64::NAN, |g| g.r),
        "arclength" => curve_length(sk, r0),
        _ => 0.0,
    }
}

// ---------------------------------------------------------------- mirror and patterns

/// `patternById(sk, id)`.
pub fn pattern_by_id<'a>(sk: &'a Sketch3d, id: &str) -> Option<&'a Record> {
    sk.patterns.iter().find(|r| r.id == id)
}
fn pattern_of<'a>(sk: &'a Sketch3d, c: &Constraint) -> Option<&'a Record> {
    c.pattern.as_deref().and_then(|p| pattern_by_id(sk, p))
}
/// `angleStep(rec)`: the angle between neighbouring copies of a circular pattern, degrees.
pub fn angle_step(rec: &Record) -> f64 {
    if rec.total { if rec.angle.abs() >= 360.0 - 1e-9 { rec.angle / rec.n } else { rec.angle / (rec.n - 1.0) } } else { rec.angle }
}

/// A direction or an axis with the line it names looked up.
#[derive(Clone, Debug)]
struct Rg {
    g: Option<Guide>,
    line: Option<(String, String)>,
}
impl Rg {
    fn new(sk: &Sketch3d, g: Option<&Guide>) -> Rg {
        let line = match g {
            Some(Guide::Line { id }) => line_ends(sk, id).filter(|_| line(sk, id).is_some()),
            _ => None,
        };
        Rg { g: g.cloned(), line }
    }
    fn along(&self, pf: &dyn Fn(&str) -> V3) -> V3 {
        match &self.g {
            Some(Guide::Axis { axis, .. }) => AXIS.get(*axis).copied().unwrap_or([f64::NAN; 3]),
            Some(Guide::Edge { d, .. }) => *d,
            Some(Guide::Line { .. }) => match &self.line {
                Some((a, b)) => unit(sub(pf(b), pf(a))),
                None => [f64::NAN; 3],
            },
            None => [f64::NAN; 3],
        }
    }
    fn origin(&self, pf: &dyn Fn(&str) -> V3) -> V3 {
        match &self.g {
            Some(Guide::Edge { o, .. }) => *o,
            Some(Guide::Line { .. }) => match &self.line {
                Some((a, _)) => pf(a),
                None => [f64::NAN; 3],
            },
            Some(Guide::Axis { through: Some(t), .. }) if !t.is_empty() => pf(t),
            _ => [0.0, 0.0, 0.0],
        }
    }
}

/// `placer(sk, rec, k, k2, frame)`: where a record's copy `k` (`k2` in the second direction) of a point lands.
#[derive(Clone, Debug)]
pub struct Placer {
    kind: String,
    frame: Option<Frame3>,
    dir: Rg,
    dir2: Rg,
    axis: Rg,
    k: f64,
    k2: f64,
    step: f64,
    step2: f64,
    c: f64,
    s: f64,
}
impl Placer {
    pub fn new(sk: &Sketch3d, rec: &Record, k: usize, k2: usize, frame: Option<&Frame3>) -> Placer {
        let (mut c, mut s) = (f64::NAN, f64::NAN);
        if rec.kind != "mirror" && rec.kind != "linear" {
            let turn = k as f64 * angle_step(rec) * PI / 180.0;
            c = js::cos(turn);
            s = js::sin(turn);
        }
        Placer {
            kind: rec.kind.clone(),
            frame: frame.cloned(),
            dir: Rg::new(sk, rec.dir.as_ref()),
            dir2: Rg::new(sk, rec.dir2.as_ref()),
            axis: Rg::new(sk, rec.axis.as_ref()),
            k: k as f64,
            k2: k2 as f64,
            step: rec.step,
            step2: rec.step2,
            c,
            s,
        }
    }
    pub fn put(&self, p: V3, pf: &dyn Fn(&str) -> V3) -> V3 {
        if self.kind == "mirror" {
            let Some(f) = &self.frame else { return [f64::NAN; 3] };
            let n = unit(f.n);
            return sub(p, mul(n, 2.0 * dot(n, sub(p, f.o))));
        }
        if self.kind == "linear" {
            let mut q = add(p, mul(self.dir.along(pf), self.k * self.step));
            if self.k2 != 0.0 {
                q = add(q, mul(self.dir2.along(pf), self.k2 * self.step2));
            }
            return q;
        }
        let (c, s) = (self.c, self.s);
        let u = self.axis.along(pf);
        let o = self.axis.origin(pf);
        let v = sub(p, o);
        add(o, add(add(mul(v, c), mul(cross(u, v), s)), mul(u, dot(u, v) * (1.0 - c))))
    }
}

/// `selfCopy(sk, rec, id, frame)`: a point of the originals that is its own copy.
fn self_copy(sk: &Sketch3d, rec: &Record, id: &str, frame: Option<&Frame3>) -> bool {
    let p = pxyz(sk, id);
    if rec.kind == "mirror" {
        return match frame {
            Some(f) => dot(unit(f.n), sub(p, f.o)).abs() < 1e-7,
            None => false,
        };
    }
    if rec.kind != "circular" {
        return false;
    }
    let pf = |i: &str| pxyz(sk, i);
    let rg = Rg::new(sk, rec.axis.as_ref());
    let u = rg.along(&pf);
    let o = rg.origin(&pf);
    len(cross(sub(p, o), u)) < 1e-7
}

/// `copyIds(sk)`: the ids that are copies of something.
pub fn copy_ids(sk: &Sketch3d) -> HashSet<String> {
    let mut out = HashSet::new();
    for rec in &sk.patterns {
        for e in &rec.copies {
            for (j, id) in e.ids.iter().enumerate() {
                if let Some(id) = id {
                    if rec.of.get(j) != Some(id) {
                        out.insert(id.clone());
                    }
                }
            }
        }
    }
    out
}

/// `originals(sk, ids)`: the picked points, lines and splines with their points: points first, then lines, then splines.
pub fn originals(sk: &Sketch3d, ids: &[String]) -> Vec<String> {
    let (mut pts, mut lines, mut curves): (HashSet<String>, HashSet<String>, HashSet<String>) =
        (HashSet::new(), HashSet::new(), HashSet::new());
    for id in ids {
        match kind_of(sk, id) {
            Some("point") => {
                pts.insert(id.clone());
            }
            Some("line") => {
                if let Some(l) = line(sk, id) {
                    lines.insert(id.clone());
                    pts.insert(l.a.clone());
                    pts.insert(l.b.clone());
                }
            }
            Some(k @ ("spline" | "side")) => {
                let c = if k == "side" { side_of(sk, id).map(|s| s.spline) } else { spline(sk, id) };
                if let Some(c) = c {
                    curves.insert(c.id.clone());
                    pts.extend(c.pts.iter().cloned());
                }
            }
            _ => {}
        }
    }
    let mut out: Vec<String> = sk.points.iter().filter(|p| pts.contains(&p.id)).map(|p| p.id.clone()).collect();
    out.extend(sk.lines.iter().filter(|l| lines.contains(&l.id)).map(|l| l.id.clone()));
    out.extend(sk.splines.iter().filter(|c| curves.contains(&c.id)).map(|c| c.id.clone()));
    out
}

/// `places(rec)`: `[k, k2]` without the original's.
pub fn places(rec: &Record) -> Vec<[usize; 2]> {
    if rec.kind == "mirror" {
        return vec![[1, 0]];
    }
    let mut out = Vec::new();
    let n2 = rec.n2.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(1.0);
    let n = if rec.n.is_finite() && rec.n > 0.0 { rec.n as usize } else { 0 };
    let mut k2 = 0.0;
    while k2 < n2 {
        for k in 0..n {
            if k > 0 || k2 > 0.0 {
                out.push([k, k2 as usize]);
            }
        }
        k2 += 1.0;
    }
    out
}

struct Weight {
    points: usize,
    lines: usize,
    curves: usize,
}
fn weight(sk: &Sketch3d, rec: &Record, frame: Option<&Frame3>) -> Weight {
    let own: HashSet<&String> = rec.of.iter().filter(|id| kind_of(sk, id) == Some("point") && self_copy(sk, rec, id, frame)).collect();
    let mut w = Weight { points: 0, lines: 0, curves: 0 };
    for id in &rec.of {
        match kind_of(sk, id) {
            Some("point") => {
                if !own.contains(id) {
                    w.points += 1;
                }
            }
            Some("line") => {
                if let Some(l) = line(sk, id) {
                    if !own.contains(&l.a) || !own.contains(&l.b) {
                        w.lines += 1;
                    }
                }
            }
            _ => {
                if let Some(c) = spline(sk, id) {
                    if !c.pts.iter().all(|p| own.contains(p)) {
                        w.curves += 1;
                    }
                }
            }
        }
    }
    w
}
fn room(sk: &Sketch3d, w: &Weight) -> f64 {
    let f = |limit: usize, have: usize, each: usize| -> f64 {
        if each > 0 { ((limit as f64 - have as f64) / each as f64).floor() } else { f64::INFINITY }
    };
    let m = f(MAX_POINTS, sk.points.len(), w.points)
        .min(f(MAX_LINES, sk.lines.len(), w.lines))
        .min(f(MAX_CONSTRAINTS, sk.constraints.len(), w.points))
        .min(f(MAX_SPLINES, sk.splines.len(), w.curves));
    m.max(0.0)
}

fn num_ok(v: f64) -> bool {
    v.is_finite() && v.abs() <= 1e7
}
fn vec_ok(v: V3) -> bool {
    v.iter().all(|x| num_ok(*x))
}
fn check_guide(sk: &Sketch3d, g: Option<&Guide>, rec: &Record) -> R<()> {
    match g {
        Some(Guide::Axis { axis, through }) if *axis <= 2 => {
            if let Some(t) = through {
                if !t.is_empty() && kind_of(sk, t) != Some("point") {
                    return fail("guide");
                }
            }
            Ok(())
        }
        Some(Guide::Edge { r#ref, o, d }) => {
            let truthy = !matches!(r#ref, Value::Null | Value::Bool(false)) && r#ref.as_f64() != Some(0.0) && r#ref.as_str() != Some("");
            if rec.kind != "circular" || !truthy || !vec_ok(*o) || !vec_ok(*d) || !((len(*d) - 1.0).abs() < 1e-6) {
                return fail("guide");
            }
            Ok(())
        }
        Some(Guide::Line { id }) => {
            if kind_of(sk, id) != Some("line") {
                return fail("guide");
            }
            let Some(l) = line(sk, id) else { return fail("guide") };
            if len(sub(pxyz(sk, &l.b), pxyz(sk, &l.a))) < 1e-7 {
                return fail("guide");
            }
            if rec.copies.iter().any(|e| e.ids.iter().any(|x| x.as_deref() == Some(id.as_str()))) {
                return fail("guide");
            }
            Ok(())
        }
        _ => fail("guide"),
    }
}
fn is_int(v: f64) -> bool {
    js::is_integer(v)
}
/// `checkRecord(sk, rec)`.
pub fn check_record(sk: &Sketch3d, rec: &Record) -> R<()> {
    let count = |n: f64| -> R<()> {
        if !is_int(n) || n < 2.0 || n > COPY_MAX as f64 {
            return fail_with("count", json!({ "max": COPY_MAX }));
        }
        Ok(())
    };
    let step = |s: f64| -> R<()> {
        if !s.is_finite() || s.abs() < 1e-6 || s.abs() > 1e6 {
            return fail("step");
        }
        Ok(())
    };
    if rec.kind == "linear" {
        count(rec.n)?;
        step(rec.step)?;
        check_guide(sk, rec.dir.as_ref(), rec)?;
        if let Some(n2) = rec.n2 {
            count(n2)?;
            step(rec.step2)?;
            check_guide(sk, rec.dir2.as_ref(), rec)?;
        }
    } else if rec.kind == "circular" {
        count(rec.n)?;
        if !rec.angle.is_finite() || rec.angle.abs() < 1e-6 || rec.angle.abs() > 360.0 {
            return fail("angle");
        }
        check_guide(sk, rec.axis.as_ref(), rec)?;
    }
    Ok(())
}

/// `makeCopy(sk, rec, at, frame)`: one copy of a record's originals at `at`.
fn make_copy(sk: &mut Sketch3d, rec: &Record, at: [usize; 2], frame: Option<&Frame3>) -> Copy {
    let [k, k2] = at;
    let put = Placer::new(sk, rec, k, k2, frame);
    let mut map: HashMap<String, String> = HashMap::new();
    let mut ids: Vec<Option<String>> = Vec::new();
    for id in &rec.of {
        let kind = kind_of(sk, id);
        if kind == Some("point") {
            if self_copy(sk, rec, id, frame) {
                map.insert(id.clone(), id.clone());
                ids.push(Some(id.clone()));
                continue;
            }
            let q = put.put(pxyz(sk, id), &|i| pxyz(sk, i));
            let made = add_point(sk, q, None);
            let extra = Extra {
                pattern: Some(rec.id.clone()),
                k,
                k2,
                plane: if rec.kind == "mirror" { rec.plane.clone() } else { None },
                frame: if rec.kind == "mirror" { frame.cloned() } else { None },
                ..Extra::default()
            };
            if let Some(t) = tie_of(&rec.kind) {
                add_constraint(sk, t, &[Value::String(id.clone()), Value::String(made.clone())], extra);
            }
            map.insert(id.clone(), made.clone());
            ids.push(Some(made));
            continue;
        }
        if kind == Some("spline") {
            let Some(c) = spline(sk, id).cloned() else {
                ids.push(None);
                continue;
            };
            let pts: Vec<Option<String>> = c.pts.iter().map(|p| map.get(p).cloned()).collect();
            if pts.iter().zip(&c.pts).all(|(p, q)| p.as_ref() == Some(q)) {
                ids.push(None);
                continue;
            }
            let all: Option<Vec<String>> = pts.into_iter().collect();
            let copy = all.and_then(|all| add_spline(sk, &all, c.closed, c.construction, false));
            if let Some(cp) = &copy {
                if c.nopoly {
                    if let Some(s) = sk.splines.iter_mut().find(|s| s.id == *cp) {
                        s.nopoly = true;
                    }
                }
            }
            ids.push(copy);
            continue;
        }
        let Some(l) = line(sk, id).cloned() else {
            ids.push(None);
            continue;
        };
        let (a, b) = (map.get(&l.a), map.get(&l.b));
        if a == Some(&l.a) && b == Some(&l.b) {
            ids.push(None);
            continue;
        }
        let made = match (a, b) {
            (Some(a), Some(b)) => add_line(sk, a, b, l.construction),
            _ => None,
        };
        ids.push(made);
    }
    Copy { at, ids }
}

fn add_record(sk: &mut Sketch3d, ids: &[String], mut rec: Record, frame: Option<&Frame3>) -> R<String> {
    let of = originals(sk, ids);
    if of.is_empty() {
        return fail("select");
    }
    let copied = copy_ids(sk);
    if of.iter().any(|id| copied.contains(id)) {
        return fail("copy_of_copy");
    }
    rec.of = of;
    rec.copies = Vec::new();
    check_record(sk, &rec)?;
    let w = weight(sk, &rec, frame);
    let all = places(&rec);
    if w.points == 0 {
        return fail("nothing");
    }
    let fit = room(sk, &w);
    if all.len() as f64 > fit {
        let n2 = rec.n2.filter(|v| *v != 0.0).unwrap_or(1.0);
        return fail_with("too_many", json!({ "n": ((fit + 1.0) / n2).floor(), "max": MAX_LINES, "points": MAX_POINTS }));
    }
    let mut top = 0.0f64;
    for r in &sk.patterns {
        let v = js::str_num(r.id.get(1..).unwrap_or(""));
        top = js::max(top, if v.is_nan() { 0.0 } else { v });
    }
    rec.id = format!("N{}", num_js(top + 1.0));
    for at in all {
        let c = make_copy(sk, &rec, at, frame);
        rec.copies.push(c);
    }
    let id = rec.id.clone();
    sk.patterns.push(rec);
    Ok(id)
}

/// `addMirror(sk, ids, plane, frame)`: mirror the picked points and lines about a plane. → the record's id.
pub fn add_mirror(sk: &mut Sketch3d, ids: &[String], plane: Option<Value>, frame: Option<Frame3>) -> R<String> {
    let plane = plane.filter(|p| !p.is_null());
    let (Some(plane), Some(frame)) = (plane, frame) else { return fail("plane") };
    let mut rec = Record::new("mirror");
    rec.plane = Some(plane);
    add_record(sk, ids, rec, Some(&frame))
}

/// What `addPattern` takes.
#[derive(Clone, Debug)]
pub enum PatternSpec {
    Linear { dir: Option<Guide>, n: f64, step: f64, dir2: Option<Guide>, n2: Option<f64>, step2: f64 },
    Circular { axis: Option<Guide>, n: f64, angle: Option<f64>, total: Option<bool> },
    Other,
}
/// `addPattern(sk, ids, spec)`.
pub fn add_pattern(sk: &mut Sketch3d, ids: &[String], spec: &PatternSpec) -> R<String> {
    let rec = match spec {
        PatternSpec::Linear { dir, n, step, dir2, n2, step2 } => {
            let mut r = Record::new("linear");
            r.dir = dir.clone();
            r.n = *n;
            r.step = *step;
            if let Some(n2) = n2 {
                if *n2 != 1.0 {
                    r.dir2 = dir2.clone();
                    r.n2 = Some(*n2);
                    r.step2 = *step2;
                }
            }
            r
        }
        PatternSpec::Circular { axis, n, angle, total } => {
            let mut r = Record::new("circular");
            r.axis = axis.clone();
            r.n = *n;
            r.angle = angle.unwrap_or(360.0);
            r.total = *total != Some(false);
            r
        }
        PatternSpec::Other => return fail("select"),
    };
    add_record(sk, ids, rec, None)
}

/// The numbers `setPattern` may change.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub n: Option<f64>,
    pub step: Option<f64>,
    pub n2: Option<f64>,
    pub step2: Option<f64>,
    pub angle: Option<f64>,
    pub total: Option<bool>,
}
/// `setPattern(sk, id, changes)`.
pub fn set_pattern(sk: &mut Sketch3d, id: &str, ch: &Changes) -> R<Record> {
    let Some(ri) = sk.patterns.iter().position(|r| r.id == id) else { return fail("gone") };
    let mut rec = sk.patterns[ri].clone();
    if rec.kind == "mirror" {
        return fail("gone");
    }
    let mut next = rec.clone();
    if let Some(v) = ch.n {
        next.n = v;
    }
    if let Some(v) = ch.step {
        next.step = v;
    }
    if let Some(v) = ch.n2 {
        next.n2 = Some(v);
    }
    if let Some(v) = ch.step2 {
        next.step2 = v;
    }
    if let Some(v) = ch.angle {
        next.angle = v;
    }
    if let Some(v) = ch.total {
        next.total = v;
    }
    check_record(sk, &next)?;
    let all = places(&next);
    let key = |a: &[usize; 2]| format!("{},{}", a[0], a[1]);
    let want: HashSet<String> = all.iter().map(key).collect();
    let have: HashSet<String> = rec.copies.iter().map(|e| key(&e.at)).collect();
    let stale: Vec<Copy> = rec.copies.iter().filter(|e| !want.contains(&key(&e.at))).cloned().collect();
    let fresh: Vec<[usize; 2]> = all.iter().filter(|a| !have.contains(&key(a))).copied().collect();
    let w = weight(sk, &next, None);
    let freed = stale.iter().filter(|e| e.ids.iter().any(Option::is_some)).count();
    let fit = room(sk, &w) + freed as f64;
    if fresh.len() as f64 > fit {
        let n2 = next.n2.filter(|v| *v != 0.0).unwrap_or(1.0);
        return fail_with(
            "too_many",
            json!({ "n": ((all.len() as f64 - fresh.len() as f64 + fit + 1.0) / n2).floor(), "max": MAX_LINES, "points": MAX_POINTS }),
        );
    }
    rec.n = next.n;
    rec.step = next.step;
    rec.n2 = next.n2;
    rec.step2 = next.step2;
    rec.angle = next.angle;
    rec.total = next.total;
    let drop: Vec<String> = stale
        .iter()
        .flat_map(|e| {
            e.ids.iter().enumerate().filter_map(|(j, x)| x.as_ref().filter(|x| rec.of.get(j) != Some(*x)).cloned()).collect::<Vec<_>>()
        })
        .collect();
    rec.copies.retain(|e| want.contains(&key(&e.at)));
    for at in fresh {
        let c = make_copy(sk, &rec, at, None);
        rec.copies.push(c);
    }
    sk.patterns[ri] = rec.clone();
    if !drop.is_empty() {
        remove(sk, &drop);
    }
    seat(sk);
    Ok(sk.patterns.iter().find(|r| r.id == id).cloned().unwrap_or(rec))
}

fn pts_of(sk: &Sketch3d, id: &str) -> Vec<String> {
    if let Some(c) = spline(sk, id) {
        return c.pts.clone();
    }
    if let Some(l) = line(sk, id) {
        return vec![l.a.clone(), l.b.clone()];
    }
    if let Some(c) = curve_by_id(sk, id) {
        if let (Some(a), Some(b)) = (&c.a, &c.b) {
            return vec![a.clone(), b.clone()];
        }
    }
    Vec::new()
}
/// `freeCopy(sk, ids)`: untie the copy that holds these. → how many were freed.
pub fn free_copy(sk: &mut Sketch3d, ids: &[String]) -> usize {
    let picked: HashSet<&String> = ids.iter().collect();
    let mut n = 0;
    for ri in 0..sk.patterns.len() {
        let Some(rec) = sk.patterns.get(ri).cloned() else { continue };
        for ei in 0..rec.copies.len() {
            let Some(rec_now) = sk.patterns.get(ri) else { continue };
            let Some(e) = rec_now.copies.get(ei).cloned() else { continue };
            let own: Vec<Option<String>> =
                e.ids.iter().enumerate().map(|(j, id)| id.clone().filter(|id| rec.of.get(j) != Some(id))).collect();
            if !own.iter().flatten().any(|id| picked.contains(id)) {
                continue;
            }
            let free: HashSet<String> = if rec.kind == "mirror" {
                let mut free: HashSet<String> = own.iter().flatten().filter(|id| picked.contains(id)).cloned().collect();
                let snap: Vec<String> = free.iter().cloned().collect();
                for id in snap {
                    for p in pts_of(sk, &id) {
                        free.insert(p);
                    }
                }
                for id in own.iter().flatten() {
                    if pts_of(sk, id).iter().any(|p| free.contains(p)) {
                        free.insert(id.clone());
                    }
                }
                free
            } else {
                own.iter().flatten().cloned().collect()
            };
            sk.constraints.retain(|c| !(c.pattern.as_deref() == Some(rec.id.as_str()) && c.refs.get(1).is_some_and(|r| free.contains(r))));
            if let Some(slot) = sk.patterns.get_mut(ri).and_then(|r| r.copies.get_mut(ei)) {
                slot.ids = e
                    .ids
                    .iter()
                    .enumerate()
                    .map(|(j, id)| id.clone().filter(|id| !(rec.of.get(j) != Some(id) && free.contains(id))))
                    .collect();
            }
            n += 1;
        }
    }
    prune(sk);
    n
}
/// `unlinkPattern(sk, id)`: end a record: every copy stays as ordinary geometry.
pub fn unlink_pattern(sk: &mut Sketch3d, id: &str) {
    sk.constraints.retain(|c| c.pattern.as_deref() != Some(id));
    sk.patterns.retain(|r| r.id != id);
    prune(sk);
}
fn prune(sk: &mut Sketch3d) {
    sk.patterns.retain(|rec| {
        rec.copies.iter().any(|e| e.ids.iter().enumerate().any(|(j, id)| id.as_ref().is_some_and(|id| rec.of.get(j) != Some(id))))
    });
}

/// `syncCopies(sk)`: copy lines of construction lines are construction lines.
pub fn sync_copies(sk: &mut Sketch3d) {
    let recs = sk.patterns.clone();
    for rec in &recs {
        for e in &rec.copies {
            for (j, o) in rec.of.iter().enumerate() {
                if point(sk, o).is_some() {
                    continue;
                }
                let Some(Some(bid)) = e.ids.get(j) else { continue };
                let a: Option<(bool, bool)> = if let Some(l) = line(sk, o) {
                    Some((l.construction, false))
                } else {
                    spline(sk, o).map(|s| (s.construction, s.nopoly))
                };
                let Some((ac, an)) = a else { continue };
                if let Some(l) = sk.lines.iter_mut().find(|l| l.id == *bid) {
                    l.construction = ac;
                } else if let Some(s) = sk.splines.iter_mut().find(|s| s.id == *bid) {
                    s.construction = ac;
                    s.nopoly = an;
                }
            }
        }
    }
}

/// `spacingFromDistance(sk, refs, value)`: a Dimension between an original and its copy in a linear pattern is the spacing.
pub fn spacing_from_distance(sk: &mut Sketch3d, refs: &[String], value: f64) -> R<bool> {
    if refs.len() != 2 {
        return Ok(false);
    }
    let c = sk.constraints.iter().find(|x| x.ty == "offset" && refs.contains(&x.refs[0]) && refs.contains(&x.refs[1])).cloned();
    let Some(c) = c else { return Ok(false) };
    let Some(rec) = pattern_of(sk, &c).cloned() else { return Ok(false) };
    if (c.k != 0 && c.k2 != 0) || !(value > 0.0) {
        return Ok(false);
    }
    let ch = if c.k != 0 {
        Changes { step: Some(js::sign(rec.step) * value / c.k as f64), ..Changes::default() }
    } else {
        Changes { step2: Some(js::sign(rec.step2) * value / c.k2 as f64), ..Changes::default() }
    };
    set_pattern(sk, &rec.id, &ch)?;
    Ok(true)
}

/// `seat(sk)`: put every copied point where its original now says.
pub fn seat(sk: &mut Sketch3d) {
    for ci in 0..sk.constraints.len() {
        let Some(c) = sk.constraints.get(ci) else { continue };
        if !is_tie(&c.ty) {
            continue;
        }
        let Some(rec) = pattern_of(sk, c) else { continue };
        let Some(r1) = c.refs.get(1) else { continue };
        let Some(q) = point(sk, r1) else { continue };
        if q.bind.is_some() || (c.ty == "mirror" && c.frame.is_none()) {
            continue;
        }
        let pl = Placer::new(sk, rec, c.k, c.k2, c.frame.as_ref());
        let to = pl.put(pxyz(sk, c.refs.first().map_or("", String::as_str)), &|i| pxyz(sk, i));
        let r1 = r1.clone();
        if let Some(q) = point_mut(sk, &r1) {
            q.x = to[0];
            q.y = to[1];
            q.z = to[2];
        }
    }
}

// ---------------------------------------------------------------- the solve

/// `extent(sk)`: the size of the sketch.
pub fn extent(sk: &Sketch3d) -> f64 {
    let mut m = 0.0f64;
    for p in &sk.points {
        m = js::max(m, js::max(p.x.abs(), js::max(p.y.abs(), p.z.abs())));
    }
    for c in &sk.constraints {
        if c.ty == "distance" || ROUND_DIMS.contains(&c.ty.as_str()) {
            m = js::max(m, c.value.unwrap_or(f64::NAN));
        }
    }
    for c in &sk.circles {
        m = js::max(m, c.r);
    }
    m
}

type Fx = Box<dyn Fn(&[f64]) -> f64>;
type Vx = std::rc::Rc<dyn Fn(&[f64]) -> V3>;
struct Eqn {
    cid: String,
    deps: Vec<usize>,
    own: bool,
    f: Fx,
}
#[derive(Clone, Debug)]
enum Pt {
    Var(usize),
    Const(V3),
}
impl Pt {
    fn at(&self, x: &[f64]) -> V3 {
        match self {
            Pt::Var(i) => [x[*i], x[*i + 1], x[*i + 2]],
            Pt::Const(q) => *q,
        }
    }
}
#[derive(Clone, Debug)]
struct Cq {
    id: String,
    m: usize,
    c: Pt,
    a: Option<Pt>,
    b: Option<Pt>,
    k: Option<usize>,
    dep: Vec<usize>,
    ea: Option<String>,
    eb: Option<String>,
}
impl Cq {
    fn n(&self, x: &[f64]) -> V3 {
        unit([x[self.m], x[self.m + 1], x[self.m + 2]])
    }
    fn cc(&self, x: &[f64]) -> V3 {
        self.c.at(x)
    }
    fn r(&self, x: &[f64]) -> f64 {
        match (&self.a, self.k) {
            (Some(a), _) => len(sub(a.at(x), self.c.at(x))),
            (None, Some(k)) => x[k],
            _ => f64::NAN,
        }
    }
    fn swept(&self, x: &[f64]) -> f64 {
        match (&self.a, &self.b) {
            (Some(a), Some(b)) => sweep_of(self.c.at(x), self.n(x), a.at(x), b.at(x)),
            _ => f64::NAN,
        }
    }
}
#[derive(Clone, Debug)]
struct Seg {
    a: Pt,
    b: Pt,
    la: String,
    lb: String,
}
impl Seg {
    fn d(&self, x: &[f64]) -> V3 {
        sub(self.b.at(x), self.a.at(x))
    }
}

struct Sys {
    vars: HashMap<String, usize>,
    x: Vec<f64>,
    eqs: Vec<Eqn>,
    follow: Vec<(String, usize)>,
    curves: Vec<Cq>,
    held: HashMap<String, usize>,
    scale: f64,
}
impl Sys {
    fn follows(&self, id: &str) -> bool {
        self.follow.iter().any(|(k, _)| k == id)
    }
}

/// `followers(sk, pin)`: the copied points nothing else speaks of → (point id, index of its tie relation) in the order to place.
fn followers(sk: &Sketch3d, pin: Option<&HashSet<String>>) -> Vec<(String, usize)> {
    let mut ties: Vec<(String, usize)> = Vec::new();
    if sk.patterns.is_empty() {
        return ties;
    }
    let mut spoken: HashSet<String> = HashSet::new();
    let speak = |spoken: &mut HashSet<String>, id: &str| {
        if let Some((a, b)) = line_ends(sk, id) {
            spoken.insert(a);
            spoken.insert(b);
        } else {
            spoken.insert(id.to_string());
        }
    };
    for e in curves_of(sk) {
        for id in curve_point_ids(e) {
            spoken.insert(id);
        }
    }
    for (ci, c) in sk.constraints.iter().enumerate() {
        if is_tie(&c.ty) {
            speak(&mut spoken, c.refs.first().map_or("", String::as_str));
            let r1 = c.refs.get(1).map_or("", String::as_str);
            if ties.iter().any(|(k, _)| k == r1) || (c.ty == "mirror" && c.frame.is_none()) {
                speak(&mut spoken, r1);
            } else {
                ties.push((r1.to_string(), ci));
            }
        } else {
            for r in &c.refs {
                speak(&mut spoken, r);
            }
        }
    }
    for rec in &sk.patterns {
        for id in guide_points(sk, rec) {
            spoken.insert(id);
        }
    }
    let bound: HashSet<&String> = sk.points.iter().filter(|p| p.bind.is_some()).map(|p| &p.id).collect();
    ties.retain(|(id, _)| !(spoken.contains(id) || bound.contains(id) || pin.is_some_and(|p| p.contains(id))));
    ties
}

fn push_one(eqs: &mut Vec<Eqn>, cid: &str, d: &[usize], f: Fx) {
    eqs.push(Eqn { cid: cid.to_string(), deps: d.to_vec(), own: false, f });
}
fn push_three(eqs: &mut Vec<Eqn>, cid: &str, d: &[usize], v: Vx) {
    for k in 0..3 {
        let v = v.clone();
        push_one(eqs, cid, d, Box::new(move |x| v(x)[k]));
    }
}
fn scaled(v: V3, s: f64) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn system(sk: &Sketch3d, pin: Option<&HashSet<String>>) -> Sys {
    let follow = followers(sk, pin);
    let mut vars: HashMap<String, usize> = HashMap::new();
    let mut x: Vec<f64> = Vec::new();
    let mut held: HashMap<String, usize> = HashMap::new();
    if sk.points.len() > 200 {
        let mut times: HashMap<&str, usize> = HashMap::new();
        for c in &sk.constraints {
            if c.ty == "fixed" {
                *times.entry(c.refs.first().map_or("", String::as_str)).or_insert(0) += 1;
            }
        }
        for (ci, c) in sk.constraints.iter().enumerate() {
            let r0 = c.refs.first().map_or("", String::as_str);
            if c.ty == "fixed"
                && times.get(r0) == Some(&1)
                && !pin.is_some_and(|p| p.contains(r0))
                && !point(sk, r0).is_some_and(|p| p.bind.is_some())
                && !follow.iter().any(|(k, _)| k == r0)
            {
                held.insert(r0.to_string(), ci);
            }
        }
    }
    for p in &sk.points {
        if p.bind.is_none() && !follow.iter().any(|(k, _)| *k == p.id) && !held.contains_key(&p.id) {
            vars.insert(p.id.clone(), x.len());
            x.extend([p.x, p.y, p.z]);
        }
    }
    let pt = |id: &str| -> Pt {
        if let Some(i) = vars.get(id) {
            return Pt::Var(*i);
        }
        if let Some(ci) = held.get(id) {
            return Pt::Const(sk.constraints[*ci].at.unwrap_or([f64::NAN; 3]));
        }
        Pt::Const(pxyz(sk, id))
    };
    let deps =
        |ids: &[&str]| -> Vec<usize> { ids.iter().flat_map(|id| vars.get(*id).map_or(Vec::new(), |i| vec![*i, *i + 1, *i + 2])).collect() };
    let scale = js::max(1.0, extent(sk));
    let mut eqs: Vec<Eqn> = Vec::new();
    let mut curves: Vec<Cq> = Vec::new();
    for e in curves_of(sk) {
        let m = x.len();
        let n0 = unit(e.n);
        x.extend([n0[0] * scale, n0[1] * scale, n0[2] * scale]);
        let own = vec![m, m + 1, m + 2];
        let mut rec = Cq { id: e.id.clone(), m, c: pt(&e.c), a: None, b: None, k: None, dep: Vec::new(), ea: e.a.clone(), eb: e.b.clone() };
        eqs.push(Eqn { cid: e.id.clone(), deps: own.clone(), own: true, f: Box::new(move |x| len([x[m], x[m + 1], x[m + 2]]) - scale) });
        if let (Some(ea), Some(eb)) = (&e.a, &e.b) {
            let (a, b) = (pt(ea), pt(eb));
            let mut dn = own.clone();
            dn.extend(deps(&[&e.c, ea, eb]));
            rec.a = Some(a);
            rec.b = Some(b);
            rec.dep = dn.clone();
            let q = rec.clone();
            let q2 = rec.clone();
            let q3 = rec.clone();
            eqs.push(Eqn {
                cid: e.id.clone(),
                deps: dn.clone(),
                own: true,
                f: Box::new(move |x| dot(q.n(x), sub(q.a.as_ref().map_or([f64::NAN; 3], |a| a.at(x)), q.cc(x)))),
            });
            eqs.push(Eqn {
                cid: e.id.clone(),
                deps: dn.clone(),
                own: true,
                f: Box::new(move |x| dot(q2.n(x), sub(q2.b.as_ref().map_or([f64::NAN; 3], |b| b.at(x)), q2.cc(x)))),
            });
            eqs.push(Eqn {
                cid: e.id.clone(),
                deps: dn,
                own: true,
                f: Box::new(move |x| {
                    let (a, b) = (q3.a.as_ref().map_or([f64::NAN; 3], |a| a.at(x)), q3.b.as_ref().map_or([f64::NAN; 3], |b| b.at(x)));
                    len(sub(a, q3.cc(x))) - len(sub(b, q3.cc(x)))
                }),
            });
        } else {
            let k = x.len();
            x.push(e.r);
            rec.k = Some(k);
            let mut dep = own.clone();
            dep.push(k);
            dep.extend(deps(&[&e.c]));
            rec.dep = dep;
        }
        curves.push(rec);
    }
    for (ci, c) in sk.constraints.iter().enumerate() {
        if is_tie(&c.ty) {
            if follow.iter().any(|(k, _)| Some(k) == c.refs.get(1)) {
                continue;
            }
            let Some(rec) = pattern_of(sk, c) else { continue };
            if c.ty == "mirror" && c.frame.is_none() {
                continue;
            }
            let (Some(a), Some(b)) = (c.refs.first(), c.refs.get(1)) else { continue };
            let (p, q) = (pt(a), pt(b));
            let guides = guide_points(sk, rec);
            let at: Vec<(String, Pt)> = guides.iter().map(|id| (id.clone(), pt(id))).collect();
            let put = Placer::new(sk, rec, c.k, c.k2, c.frame.as_ref());
            let mut all: Vec<&str> = vec![a, b];
            all.extend(guides.iter().map(String::as_str));
            let d = deps(&all);
            for k in 0..3 {
                let (p, q, at, put) = (p.clone(), q.clone(), at.clone(), put.clone());
                eqs.push(Eqn {
                    cid: c.id.clone(),
                    deps: d.clone(),
                    own: false,
                    f: Box::new(move |x| {
                        let pf = |id: &str| at.iter().find(|(g, _)| g == id).map_or([f64::NAN; 3], |(_, p)| p.at(x));
                        q.at(x)[k] - put.put(p.at(x), &pf)[k]
                    }),
                });
            }
            continue;
        }
        if c.ty == "fixed" && held.get(c.refs.first().map_or("", String::as_str)) == Some(&ci) {
            continue;
        }
        let mut ends: Vec<String> = Vec::new();
        let mut pts_of: Vec<Pt> = Vec::new();
        let mut segs: Vec<Seg> = Vec::new();
        let mut arcs_of: Vec<Cq> = Vec::new();
        let mut more: Vec<usize> = Vec::new();
        for id in &c.refs {
            if let Some(q) = curves.iter().find(|q| q.id == *id) {
                arcs_of.push(q.clone());
                more.extend(q.dep.iter().copied());
            } else if let Some((la, lb)) = line_ends(sk, id) {
                segs.push(Seg { a: pt(&la), b: pt(&lb), la: la.clone(), lb: lb.clone() });
                ends.push(la);
                ends.push(lb);
            } else {
                pts_of.push(pt(id));
                ends.push(id.clone());
            }
        }
        let end_refs: Vec<&str> = ends.iter().map(String::as_str).collect();
        let d: Vec<usize> = if more.is_empty() {
            deps(&end_refs)
        } else {
            let mut all = deps(&end_refs);
            all.extend(more);
            let mut seen = HashSet::new();
            all.retain(|v| seen.insert(*v));
            all
        };
        let cid = c.id.as_str();
        let (u, v) = (arcs_of.first().cloned(), arcs_of.get(1).cloned());
        let (p, q) = (pts_of.first().cloned(), pts_of.get(1).cloned());
        let (s, t) = (segs.first().cloned(), segs.get(1).cloned());
        let value = c.value.unwrap_or(f64::NAN);
        let nan = || Pt::Const([f64::NAN; 3]);
        let one = |eqs: &mut Vec<Eqn>, f: Fx| push_one(eqs, cid, &d, f);
        let three = |eqs: &mut Vec<Eqn>, f: Vx| push_three(eqs, cid, &d, f);
        match c.ty.as_str() {
            "coincident" => {
                let (p, q) = (p.unwrap_or_else(nan), q.unwrap_or_else(nan));
                three(&mut eqs, std::rc::Rc::new(move |x| sub(q.at(x), p.at(x))));
            }
            "fixed" => {
                let p = p.unwrap_or_else(nan);
                let at = c.at.unwrap_or([f64::NAN; 3]);
                three(&mut eqs, std::rc::Rc::new(move |x| sub(p.at(x), at)));
            }
            "alongx" | "alongy" | "alongz" => {
                let (a, b) = match &s {
                    Some(s) => (s.a.clone(), s.b.clone()),
                    None => (p.unwrap_or_else(nan), q.unwrap_or_else(nan)),
                };
                let axis = c.ty.as_bytes()[5] - b'x';
                for k in 0..3usize {
                    if k != axis as usize {
                        let (a, b) = (a.clone(), b.clone());
                        one(&mut eqs, Box::new(move |x| b.at(x)[k] - a.at(x)[k]));
                    }
                }
            }
            "parallel" | "tangentend" => {
                if let (Some(s), Some(t)) = (s, t) {
                    three(&mut eqs, std::rc::Rc::new(move |x| scaled(cross(unit(s.d(x)), unit(t.d(x))), scale)));
                }
            }
            "perpendicular" => {
                if let (Some(s), Some(t)) = (s, t) {
                    one(&mut eqs, Box::new(move |x| dot(unit(s.d(x)), unit(t.d(x))) * scale));
                }
            }
            "equal" => {
                if let (Some(s), Some(t)) = (s, t) {
                    one(&mut eqs, Box::new(move |x| len(s.d(x)) - len(t.d(x))));
                }
            }
            "distance" => {
                if let Some(s) = s {
                    one(&mut eqs, Box::new(move |x| len(s.d(x)) - value));
                } else {
                    let (p, q) = (p.unwrap_or_else(nan), q.unwrap_or_else(nan));
                    one(&mut eqs, Box::new(move |x| len(sub(q.at(x), p.at(x))) - value));
                }
            }
            "angle" => {
                if let (Some(s), Some(t)) = (s, t) {
                    let want = value * PI / 180.0;
                    if value < 1e-9 || value > 180.0 - 1e-9 {
                        three(
                            &mut eqs,
                            std::rc::Rc::new(move |x| {
                                let us = unit(s.d(x));
                                let us = [0, 1, 2].map(|i| if value < 90.0 { us[i] } else { -us[i] });
                                scaled(sub(unit(t.d(x)), us), scale)
                            }),
                        );
                    } else {
                        one(&mut eqs, Box::new(move |x| (angle_between(s.d(x), t.d(x)) - want) * scale));
                    }
                }
            }
            "onplane" => {
                if let Some(f) = &c.frame {
                    let (o, n) = (f.o, unit(f.n));
                    if let Some(u) = u {
                        let u2 = u.clone();
                        one(&mut eqs, Box::new(move |x| dot(n, sub(u.cc(x), o))));
                        three(&mut eqs, std::rc::Rc::new(move |x| scaled(cross(n, u2.n(x)), scale)));
                    } else if let Some(p) = p {
                        one(&mut eqs, Box::new(move |x| dot(n, sub(p.at(x), o))));
                    }
                }
            }
            "radius" => {
                if let Some(u) = u {
                    one(&mut eqs, Box::new(move |x| u.r(x) - value));
                }
            }
            "diameter" => {
                if let Some(u) = u {
                    one(&mut eqs, Box::new(move |x| 2.0 * u.r(x) - value));
                }
            }
            "arclength" => {
                if let Some(u) = u {
                    let from = u.swept(&x);
                    one(
                        &mut eqs,
                        Box::new(move |x| {
                            let mut s = u.swept(x);
                            while s - from > PI {
                                s -= 2.0 * PI;
                            }
                            while from - s > PI {
                                s += 2.0 * PI;
                            }
                            u.r(x) * s - value
                        }),
                    );
                }
            }
            "equalradius" => {
                if let (Some(u), Some(v)) = (u, v) {
                    one(&mut eqs, Box::new(move |x| u.r(x) - v.r(x)));
                }
            }
            "concentric" => {
                if let (Some(u), Some(v)) = (u, v) {
                    three(&mut eqs, std::rc::Rc::new(move |x| sub(v.cc(x), u.cc(x))));
                }
            }
            "oncurve" => {
                if let (Some(u), Some(p)) = (u, p) {
                    let (u2, p2) = (u.clone(), p.clone());
                    one(&mut eqs, Box::new(move |x| dot(u.n(x), sub(p.at(x), u.cc(x)))));
                    one(&mut eqs, Box::new(move |x| len(sub(p2.at(x), u2.cc(x))) - u2.r(x)));
                }
            }
            "normalx" | "normaly" | "normalz" => {
                if let Some(u) = u {
                    let axis = (c.ty.as_bytes()[6] - b'x') as usize;
                    for k in 0..3usize {
                        if k != axis {
                            let u = u.clone();
                            one(&mut eqs, Box::new(move |x| u.n(x)[k] * scale));
                        }
                    }
                }
            }
            "tangent" => {
                if let (Some(s), Some(u)) = (s, u.clone()) {
                    let on = [&s.la, &s.lb].into_iter().find(|id| {
                        Some(*id) == u.ea.as_ref()
                            || Some(*id) == u.eb.as_ref()
                            || sk
                                .constraints
                                .iter()
                                .any(|o| o.ty == "oncurve" && o.refs.first() == Some(*id) && o.refs.get(1) == Some(&u.id))
                    });
                    if let Some(on) = on {
                        let q = pt(on);
                        let (s2, u2) = (s.clone(), u.clone());
                        one(&mut eqs, Box::new(move |x| dot(unit(s.d(x)), unit(sub(q.at(x), u.cc(x)))) * scale));
                        one(&mut eqs, Box::new(move |x| dot(unit(s2.d(x)), u2.n(x)) * scale));
                    } else {
                        let (u1, u2, u3, s1, s2, s3) = (u.clone(), u.clone(), u, s.clone(), s.clone(), s);
                        one(&mut eqs, Box::new(move |x| dot(u1.n(x), sub(s1.a.at(x), u1.cc(x)))));
                        one(&mut eqs, Box::new(move |x| dot(u2.n(x), sub(s2.b.at(x), u2.cc(x)))));
                        one(&mut eqs, Box::new(move |x| len(cross(sub(u3.cc(x), s3.a.at(x)), unit(s3.d(x)))) - u3.r(x)));
                    }
                } else if let (Some(u), Some(v)) = (u, v) {
                    if let Some(id) = shared_end(sk, &u.id, &v.id) {
                        let q = pt(&id);
                        three(
                            &mut eqs,
                            std::rc::Rc::new(move |x| {
                                let qq = q.at(x);
                                scaled(cross(unit(cross(u.n(x), sub(qq, u.cc(x)))), unit(cross(v.n(x), sub(qq, v.cc(x))))), scale)
                            }),
                        );
                    }
                }
            }
            "online" => {
                if let (Some(p), Some(s)) = (p, s) {
                    three(&mut eqs, std::rc::Rc::new(move |x| cross(sub(p.at(x), s.a.at(x)), unit(s.d(x)))));
                }
            }
            "midpoint" => {
                if let (Some(p), Some(s)) = (p, s) {
                    three(
                        &mut eqs,
                        std::rc::Rc::new(move |x| {
                            let (a, b, m) = (s.a.at(x), s.b.at(x), p.at(x));
                            [0, 1, 2].map(|k| m[k] - (a[k] + b[k]) / 2.0)
                        }),
                    );
                }
            }
            _ => {}
        }
    }
    Sys { vars, x, eqs, follow, curves, held, scale }
}

/// `seed(sk, sys)`: a normal that a relation pins to a direction is turned there before the solve.
fn seed(sk: &Sketch3d, sys: &mut Sys) {
    for c in &sk.constraints {
        let Some(q) = sys.curves.iter().find(|q| Some(&q.id) == c.refs.first()).cloned() else { continue };
        let want: Option<V3> = if c.ty.starts_with("normal") {
            let axis = c.ty.as_bytes().get(6).map(|b| b.wrapping_sub(b'x') as usize);
            Some([0, 1, 2].map(|k| if Some(k) == axis { 1.0 } else { 0.0 }))
        } else if c.ty == "onplane" {
            c.frame.as_ref().map(|f| unit(f.n))
        } else {
            None
        };
        let Some(want) = want else { continue };
        let x = &mut sys.x;
        let n = unit([x[q.m], x[q.m + 1], x[q.m + 2]]);
        let to = if dot(n, want) < 0.0 { mul(want, -1.0) } else { want };
        let axis = cross(n, to);
        let l = len(axis);
        if l < 1e-9 {
            continue;
        }
        let k = mul(axis, 1.0 / l);
        let ang = js::atan2(l, dot(n, to));
        let t = mul(to, sys.scale);
        x[q.m] = t[0];
        x[q.m + 1] = t[1];
        x[q.m + 2] = t[2];
        if q.ea.is_none() {
            continue;
        }
        let centre = q.cc(x);
        for id in [q.ea.as_ref(), q.eb.as_ref()].into_iter().flatten() {
            if let Some(&i) = sys.vars.get(id) {
                let v = add(centre, turn(sub([x[i], x[i + 1], x[i + 2]], centre), k, ang));
                x[i] = v[0];
                x[i + 1] = v[1];
                x[i + 2] = v[2];
            }
        }
    }
}

/// `place(sk, follow)`: put the followers where their originals are now.
fn place(sk: &mut Sketch3d, follow: &[(String, usize)]) {
    for (id, ci) in follow {
        let Some(c) = sk.constraints.get(*ci) else { continue };
        let Some(rec) = pattern_of(sk, c) else { continue };
        let pl = Placer::new(sk, rec, c.k, c.k2, c.frame.as_ref());
        let to = pl.put(pxyz(sk, c.refs.first().map_or("", String::as_str)), &|i| pxyz(sk, i));
        if let Some(q) = point_mut(sk, id) {
            q.x = to[0];
            q.y = to[1];
            q.z = to[2];
        }
    }
}

fn write_back(sk: &mut Sketch3d, sys: &Sys) {
    let x = &sys.x;
    let held: Vec<(String, V3)> = sys.held.iter().map(|(k, ci)| (k.clone(), sk.constraints[*ci].at.unwrap_or([f64::NAN; 3]))).collect();
    for p in &mut sk.points {
        if let Some(&i) = sys.vars.get(&p.id) {
            p.x = x[i];
            p.y = x[i + 1];
            p.z = x[i + 2];
        } else if let Some((_, at)) = held.iter().find(|(k, _)| *k == p.id) {
            p.x = at[0];
            p.y = at[1];
            p.z = at[2];
        }
    }
    for q in &sys.curves {
        let n = unit([x[q.m], x[q.m + 1], x[q.m + 2]]);
        if let Some(e) = curve_mut(sk, &q.id) {
            if len(sub(n, e.n)) > 1e-13 {
                e.n = n;
            }
            if let Some(k) = q.k {
                e.r = js::max(x[k].abs(), 1e-6);
            }
        }
    }
}

struct Keep {
    pts: Vec<V3>,
    cur: Vec<(V3, Option<f64>)>,
}
fn keep(sk: &Sketch3d) -> Keep {
    Keep {
        pts: sk.points.iter().map(xyz).collect(),
        cur: curves_of(sk).iter().map(|c| (c.n, if c.a.is_none() { Some(c.r) } else { None })).collect(),
    }
}
fn restore(sk: &mut Sketch3d, k: &Keep) {
    for (p, q) in sk.points.iter_mut().zip(&k.pts) {
        p.x = q[0];
        p.y = q[1];
        p.z = q[2];
    }
    for (c, (n, r)) in sk.arcs.iter_mut().chain(sk.circles.iter_mut()).zip(&k.cur) {
        c.n = *n;
        if let Some(r) = r {
            c.r = *r;
        }
    }
}

// ---- the Newton core (solver.js jacobian / newton), on index-keyed rows

struct Row {
    items: Vec<(usize, f64)>,
    map: HashMap<usize, f64>,
}
fn jacobian(eqs: &[Eqn], x: &mut [f64]) -> Vec<Row> {
    eqs.iter()
        .map(|q| {
            let mut row = Row { items: Vec::new(), map: HashMap::new() };
            for &k in &q.deps {
                if row.map.contains_key(&k) {
                    continue;
                }
                let x0 = x[k];
                let h = 1e-6 * js::max(1.0, x0.abs());
                x[k] = x0 + h;
                let fp = (q.f)(x);
                x[k] = x0 - h;
                let fm = (q.f)(x);
                x[k] = x0;
                let d = (fp - fm) / (2.0 * h);
                if d != 0.0 {
                    row.items.push((k, d));
                    row.map.insert(k, d);
                }
            }
            row
        })
        .collect()
}
fn sparse_dot(a: &Row, b: &Row) -> f64 {
    let (a, b) = if a.items.len() > b.items.len() { (b, a) } else { (a, b) };
    let mut s = 0.0;
    for (k, v) in &a.items {
        if let Some(w) = b.map.get(k) {
            s += v * w;
        }
    }
    s
}
fn chol_solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut l: Vec<Vec<f64>> = a.to_vec();
    for j in 0..n {
        let mut s = l[j][j];
        for k in 0..j {
            s -= l[j][k] * l[j][k];
        }
        if !(s > 0.0) {
            return None;
        }
        let d = js::sqrt(s);
        l[j][j] = d;
        for i in (j + 1)..n {
            let mut t = l[i][j];
            for k in 0..j {
                t -= l[i][k] * l[j][k];
            }
            l[i][j] = t / d;
        }
    }
    let mut y = vec![0.0; n];
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i][k] * y[k];
        }
        y[i] = s / l[i][i];
    }
    let mut z = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in (i + 1)..n {
            s -= l[k][i] * z[k];
        }
        z[i] = s / l[i][i];
    }
    Some(z)
}
fn residuals(eqs: &[Eqn], x: &[f64]) -> Vec<f64> {
    eqs.iter().map(|q| (q.f)(x)).collect()
}
fn norm2(r: &[f64]) -> f64 {
    r.iter().fold(0.0, |s, v| s + v * v)
}
fn newton(eqs: &[Eqn], x: &mut [f64], tol: f64, max_iter: usize) -> bool {
    let mut r = residuals(eqs, x);
    let mut f = norm2(&r);
    let mut mu = 1e-12;
    let all_met = |r: &[f64]| r.iter().all(|v| v.abs() <= tol);
    for _ in 0..max_iter {
        if all_met(&r) {
            return true;
        }
        let jm = jacobian(eqs, x);
        let m = jm.len();
        let mut a = vec![vec![0.0; m]; m];
        let mut scale = 0.0;
        for i in 0..m {
            for j in 0..=i {
                let v = sparse_dot(&jm[i], &jm[j]);
                a[i][j] = v;
                if j < i {
                    a[j][i] = v;
                }
            }
            scale = js::max(scale, a[i][i]);
        }
        let mut improved = false;
        let mut tries = 0;
        while tries < 12 && !improved {
            tries += 1;
            let mut bm = a.clone();
            for (i, row) in bm.iter_mut().enumerate() {
                row[i] += mu * js::max(scale, 1e-12) + 1e-300;
            }
            let neg: Vec<f64> = r.iter().map(|v| -v).collect();
            let Some(y) = chol_solve(&bm, &neg) else {
                mu *= 100.0;
                continue;
            };
            let mut dx = vec![0.0; x.len()];
            for (i, row) in jm.iter().enumerate() {
                for (k, v) in &row.items {
                    dx[*k] += v * y[i];
                }
            }
            let x0 = x.to_vec();
            let mut alpha = 1.0;
            for _ in 0..20 {
                for k in 0..x.len() {
                    x[k] = x0[k] + alpha * dx[k];
                }
                let r2 = residuals(eqs, x);
                let f2 = norm2(&r2);
                if f2 < f {
                    r = r2;
                    f = f2;
                    improved = true;
                    break;
                }
                alpha /= 2.0;
            }
            if !improved {
                x.copy_from_slice(&x0);
                mu *= 100.0;
                if mu > 1e6 {
                    break;
                }
            } else {
                mu = js::max(1e-12, mu / 10.0);
            }
        }
        if !improved {
            return all_met(&r);
        }
    }
    all_met(&r)
}

// ---- rank analysis

/// An insertion-ordered map of column to value (a JS `Map` with number keys).
#[derive(Default)]
struct OrderedRow {
    items: Vec<(usize, f64)>,
}
impl OrderedRow {
    fn get(&self, k: usize) -> Option<f64> {
        self.items.iter().find(|(c, _)| *c == k).map(|(_, v)| *v)
    }
    fn set(&mut self, k: usize, v: f64) {
        if let Some(e) = self.items.iter_mut().find(|(c, _)| *c == k) {
            e.1 = v;
        } else {
            self.items.push((k, v));
        }
    }
    fn delete(&mut self, k: usize) {
        self.items.retain(|(c, _)| *c != k);
    }
}
fn sparse_rank(rows: &[usize], jm: &[Row], eqs: &[Eqn], gave: &mut Vec<String>) -> usize {
    let mut pivots: Vec<(usize, OrderedRow)> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for &i in rows {
        let mut norm = 0.0;
        for (_, d) in &jm[i].items {
            norm += d * d;
        }
        let norm = js::sqrt(norm);
        if norm < 1e-9 {
            continue;
        }
        let mut v = OrderedRow::default();
        for (k, d) in &jm[i].items {
            v.set(*k, d / norm);
        }
        loop {
            let mut first = usize::MAX;
            for (k, _) in &v.items {
                if let Some(p) = at.get(k) {
                    if *p < first {
                        first = *p;
                    }
                }
            }
            if first == usize::MAX {
                break;
            }
            let (col, row) = (pivots[first].0, &pivots[first].1);
            let f = v.get(col).unwrap_or(f64::NAN);
            for (k, d) in &row.items {
                let x = v.get(*k).unwrap_or(0.0) - f * d;
                if x.abs() > 1e-12 {
                    v.set(*k, x);
                } else {
                    v.delete(*k);
                }
            }
            v.delete(col);
        }
        let mut col: Option<usize> = None;
        let mut big = 1e-6;
        for (k, d) in &v.items {
            if d.abs() > big {
                big = d.abs();
                col = Some(*k);
            }
        }
        let Some(col) = col else { continue };
        let lead = v.get(col).unwrap_or(f64::NAN);
        for e in &mut v.items {
            e.1 /= lead;
        }
        at.insert(col, pivots.len());
        pivots.push((col, v));
        if !gave.contains(&eqs[i].cid) {
            gave.push(eqs[i].cid.clone());
        }
    }
    pivots.len()
}

struct Ranked {
    rank: usize,
    fixed_var: Vec<f64>,
    gave: Vec<String>,
}
fn rank_of(eqs: &[Eqn], jm: &[Row], n: usize) -> Ranked {
    let mut top: Vec<usize> = (0..n).collect();
    fn find(top: &mut [usize], mut i: usize) -> usize {
        while top[i] != i {
            top[i] = top[top[i]];
            i = top[i];
        }
        i
    }
    for row in jm {
        let mut first: Option<usize> = None;
        for (k, _) in &row.items {
            match first {
                None => first = Some(find(&mut top, *k)),
                Some(f) => {
                    let r = find(&mut top, *k);
                    top[r] = f;
                }
            }
        }
    }
    struct Group {
        vars: Vec<usize>,
        rows: Vec<usize>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut gi: HashMap<usize, usize> = HashMap::new();
    let mut at = vec![0usize; n];
    for k in 0..n {
        let g = find(&mut top, k);
        let idx = *gi.entry(g).or_insert_with(|| {
            groups.push(Group { vars: Vec::new(), rows: Vec::new() });
            groups.len() - 1
        });
        at[k] = groups[idx].vars.len();
        groups[idx].vars.push(k);
    }
    for (i, row) in jm.iter().enumerate() {
        if let Some((k0, _)) = row.items.first() {
            let g = find(&mut top, *k0);
            if let Some(idx) = gi.get(&g) {
                groups[*idx].rows.push(i);
            }
        }
    }
    let mut fixed_var = vec![0.0; n];
    let mut gave: Vec<String> = Vec::new();
    let mut rank = 0;
    for g in &groups {
        if g.rows.len() > 600 {
            rank += sparse_rank(&g.rows, jm, eqs, &mut gave);
            continue;
        }
        let m = g.vars.len();
        let mut q: Vec<Vec<f64>> = Vec::new();
        for &i in &g.rows {
            if q.len() == m {
                break;
            }
            let mut v = vec![0.0; m];
            let mut vn = 0.0;
            for (k, d) in &jm[i].items {
                v[at[*k]] = *d;
                vn += d * d;
            }
            let vn = js::sqrt(vn);
            if vn < 1e-9 {
                continue;
            }
            for e in v.iter_mut() {
                *e /= vn;
            }
            for _ in 0..2 {
                for b in &q {
                    let mut d = 0.0;
                    for k in 0..m {
                        d += b[k] * v[k];
                    }
                    if d != 0.0 {
                        for k in 0..m {
                            v[k] -= d * b[k];
                        }
                    }
                }
            }
            let mut wn = 0.0;
            for e in &v {
                wn += e * e;
            }
            let wn = js::sqrt(wn);
            if wn < 1e-6 {
                continue;
            }
            for e in v.iter_mut() {
                *e /= wn;
            }
            q.push(v);
            if !gave.contains(&eqs[i].cid) {
                gave.push(eqs[i].cid.clone());
            }
        }
        rank += q.len();
        for b in &q {
            for k in 0..m {
                fixed_var[g.vars[k]] += b[k] * b[k];
            }
        }
    }
    Ranked { rank, fixed_var, gave }
}

/// What `analyze` finds.
#[derive(Clone, Debug)]
pub struct Analysis {
    pub dof: f64,
    pub redundant: Vec<String>,
    pub conflicts: Vec<String>,
    pub determined: HashSet<String>,
}
/// `analyze(sk)`: rank, redundant and unmet relations, and the free movements left, at the geometry as it is.
pub fn analyze(sk: &Sketch3d) -> Analysis {
    let mut sys = system(sk, None);
    let tol = 1e-6 * js::max(1.0, extent(sk));
    let jm = jacobian(&sys.eqs, &mut sys.x);
    let n = sys.x.len();
    let mut conflicts: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for q in &sys.eqs {
        if !q.own && !seen.contains(&q.cid) {
            seen.push(q.cid.clone());
        }
        if (q.f)(&sys.x).abs() > tol && !conflicts.contains(&q.cid) {
            conflicts.push(q.cid.clone());
        }
    }
    let ranked = rank_of(&sys.eqs, &jm, n);
    let fv = &ranked.fixed_var;
    let mut determined: HashSet<String> = HashSet::new();
    for p in &sk.points {
        let i = sys.vars.get(&p.id);
        if !sys.follows(&p.id) && (i.is_none() || i.is_some_and(|i| (0..3).all(|k| fv[i + k] > 1.0 - 1e-6))) {
            determined.insert(p.id.clone());
        }
    }
    for (id, ci) in &sys.follow {
        let Some(c) = sk.constraints.get(*ci) else { continue };
        let Some(rec) = pattern_of(sk, c) else { continue };
        let mut need = vec![c.refs.first().cloned().unwrap_or_default()];
        need.extend(guide_points(sk, rec));
        if need.iter().all(|o| determined.contains(o)) {
            determined.insert(id.clone());
        }
    }
    for l in &sk.lines {
        if determined.contains(&l.a) && determined.contains(&l.b) {
            determined.insert(l.id.clone());
        }
    }
    for c in &sk.splines {
        if c.pts.iter().all(|p| determined.contains(p)) {
            determined.insert(c.id.clone());
        }
        for k in 0..side_count(c) {
            if determined.contains(&c.pts[k]) && determined.contains(&c.pts[(k + 1) % c.pts.len()]) {
                determined.insert(side_id(&c.id, k));
            }
        }
    }
    for q in &sys.curves {
        let Some(e) = curve_by_id(sk, &q.id) else { continue };
        let mut cols = vec![q.m, q.m + 1, q.m + 2];
        cols.extend(q.k);
        if curve_point_ids(e).iter().all(|p| determined.contains(p)) && cols.iter().all(|k| fv[*k] > 1.0 - 1e-6) {
            determined.insert(q.id.clone());
        }
    }
    let redundant: Vec<String> = seen.iter().filter(|c| !ranked.gave.contains(c)).cloned().collect();
    let conflicts: Vec<String> = conflicts.into_iter().filter(|c| seen.contains(c)).collect();
    Analysis { dof: n as f64 - ranked.rank as f64, redundant, conflicts, determined }
}

/// `attempt(sk, pin)`: solve one copy of the sketch's geometry. → true when every relation is met.
fn attempt(sk: &mut Sketch3d, pin: Option<&[(String, V3)]>) -> bool {
    let tol = 1e-9 * js::max(1.0, extent(sk));
    let pinned: Option<HashSet<String>> = pin.map(|p| p.iter().map(|(id, _)| id.clone()).collect());
    let mut sys = system(sk, pinned.as_ref());
    seed(sk, &mut sys);
    if let Some(pin) = pin {
        for (id, to) in pin {
            let Some(&i) = sys.vars.get(id) else { return false };
            for k in 0..3 {
                sys.x[i + k] = to[k];
                let to_k = to[k];
                let at = i + k;
                sys.eqs.push(Eqn { cid: "pin".to_string(), deps: vec![at], own: false, f: Box::new(move |x| x[at] - to_k) });
            }
        }
    }
    let mut x = std::mem::take(&mut sys.x);
    let ok = newton(&sys.eqs, &mut x, tol, 100);
    sys.x = x;
    if ok {
        for c in &sk.constraints {
            let q = if c.ty == "arclength" { sys.curves.iter().find(|q| Some(&q.id) == c.refs.first()) } else { None };
            if let Some(q) = q {
                let v = c.value.unwrap_or(f64::NAN);
                if (q.r(&sys.x) * q.swept(&sys.x) - v).abs() > 1e-6 * js::max(1.0, v) {
                    return false;
                }
            }
        }
        write_back(sk, &sys);
        place(sk, &sys.follow);
    }
    ok
}

/// What `solveSketch3d` returns.
#[derive(Clone, Debug)]
pub struct Solve3d {
    pub ok: bool,
    pub status: &'static str,
    pub dof: f64,
    pub conflicts: Vec<String>,
    pub redundant: Vec<String>,
    pub determined: HashSet<String>,
}
/// `solveSketch3d(sk, { pin })`: solve in place (see the JavaScript's comment).
pub fn solve_sketch3d(sk: &mut Sketch3d, pin: Option<&[(String, V3)]>) -> Solve3d {
    let mut ok = false;
    if let Some(pin) = pin.filter(|p| !p.is_empty()) {
        ok = attempt(sk, Some(pin));
        if !ok {
            let mut part = 0.5;
            let mut i = 0;
            while i < 60 && part > 1e-3 {
                i += 1;
                let was: Vec<V3> = sk.points.iter().map(xyz).collect();
                let back = keep(sk);
                for (id, to) in pin {
                    if let Some(p) = point_mut(sk, id) {
                        if p.bind.is_none() {
                            p.x += (to[0] - p.x) * part;
                            p.y += (to[1] - p.y) * part;
                            p.z += (to[2] - p.z) * part;
                        }
                    }
                }
                if !attempt(sk, None) {
                    restore(sk, &back);
                    part /= 2.0;
                    continue;
                }
                ok = true;
                if sk.points.iter().zip(&was).all(|(p, w)| len(sub(xyz(p), *w)) < 1e-7) {
                    break;
                }
            }
        }
    }
    if !ok {
        let back = keep(sk);
        if !sk.patterns.is_empty() {
            seat(sk);
        }
        ok = attempt(sk, None);
        if !ok {
            restore(sk, &back);
        }
    }
    let a = analyze(sk);
    let mut conflicts = a.conflicts.clone();
    if !ok {
        let mut set: Vec<String> = conflicts.clone();
        if sk.constraints.len() <= 60 {
            for c in &sk.constraints.clone() {
                let mut copy = sk.clone();
                copy.constraints = sk.constraints.iter().filter(|x| x.id != c.id).cloned().collect();
                if attempt(&mut copy, None) && !set.contains(&c.id) {
                    set.push(c.id.clone());
                }
            }
        }
        conflicts = set;
    }
    let status = if sk.points.is_empty() {
        "empty"
    } else if !ok || !conflicts.is_empty() || !a.redundant.is_empty() {
        "over"
    } else if a.dof == 0.0 {
        "full"
    } else {
        "under"
    };
    Solve3d { ok, status, dof: a.dof, conflicts, redundant: a.redundant, determined: a.determined }
}

// ---------------------------------------------------------------- the model's places, rebuild, paths

/// `refresh(sk, resolve)`: put the bound points and the planes of On plane where the model has them now. → the number
/// of places that could not be found.
pub fn refresh(
    sk: &mut Sketch3d,
    point_of: &dyn Fn(&Value) -> Result<V3, Gone>,
    plane_of: &dyn Fn(&Value) -> Result<Frame3, Gone>,
) -> usize {
    let mut lost = 0;
    for p in &mut sk.points {
        let Some(bind) = p.bind.clone() else { continue };
        match point_of(&bind) {
            Ok(q) => {
                p.x = q[0];
                p.y = q[1];
                p.z = q[2];
                if bind.get("kind").and_then(Value::as_str) == Some("corner") {
                    if let Some(Value::Object(m)) = &mut p.bind {
                        m.insert("p".to_string(), Value::Array(q.iter().map(|v| jn(js::fixed_num(*v, 6))).collect()));
                    }
                }
            }
            Err(Gone) => lost += 1,
        }
    }
    for c in &mut sk.constraints {
        if c.ty != "onplane" && c.ty != "mirror" {
            continue;
        }
        let plane = c.plane.clone().unwrap_or(Value::Null);
        match plane_of(&plane) {
            Ok(f) => c.frame = Some(Frame3 { o: f.o, n: f.n }),
            Err(Gone) => lost += 1,
        }
    }
    lost
}

/// What the model says of an edge (`env.edge`).
#[derive(Clone, Debug)]
pub struct EdgeInfo {
    pub is_line: bool,
    pub a: V3,
    pub b: V3,
    pub at: V3,
}
/// The model's answers for a rebuild (`env` of `rebuild3d`).
pub trait Env {
    fn point(&self, r: &Value) -> Result<V3, Gone>;
    fn edge(&self, r: &Value) -> Result<EdgeInfo, Gone>;
    fn plane(&self, r: &Value) -> Result<Frame3, Gone>;
    fn axis(&self, feature: &str) -> Result<(V3, V3), Gone>;
}

/// `followAxes(sk, env)`: put the axis of every circular pattern about a model edge or an axis step where the model has it
/// now. → the number of patterns ended.
pub fn follow_axes(sk: &mut Sketch3d, env: &dyn Env) -> usize {
    let mut ended = 0;
    let snapshot: Vec<Record> = sk.patterns.clone();
    for rec in &snapshot {
        let Some(Guide::Edge { r#ref, d: gd, .. }) = &rec.axis else { continue };
        let found: Result<(V3, V3), Gone> = (|| {
            let feature = r#ref.get("feature").and_then(Value::as_str).filter(|f| !f.is_empty());
            let (o, d) = if let Some(f) = feature {
                env.axis(f)?
            } else {
                let e = env.edge(r#ref)?;
                if !e.is_line {
                    return Err(Gone);
                }
                (e.a, sub(e.b, e.a))
            };
            if !(len(d) > 1e-9) {
                return Err(Gone);
            }
            let mut d = unit(d);
            if dot(d, *gd) < 0.0 {
                d = mul(d, -1.0);
            }
            Ok((o, d.map(|v| v + 0.0)))
        })();
        match found {
            Ok((o, d)) => {
                if let Some(r) = sk.patterns.iter_mut().find(|r| r.id == rec.id) {
                    r.axis = Some(Guide::Edge { r#ref: r#ref.clone(), o, d });
                }
            }
            Err(Gone) => {
                unlink_pattern(sk, &rec.id);
                ended += 1;
            }
        }
    }
    ended
}

/// What `rebuild3d` returns.
#[derive(Clone, Debug)]
pub struct Rebuilt {
    pub sketch: Sketch3d,
    pub lost: usize,
    pub ended: usize,
    pub status: &'static str,
    pub dof: f64,
    pub conflicts: Vec<String>,
    pub redundant: Vec<String>,
}
/// `rebuild3d(data, env)`: one rebuild of the step: a copy of the data with bound points and planes found again, solved.
pub fn rebuild3d(data: &Sketch3d, env: &dyn Env) -> Rebuilt {
    let mut sk = data.clone();
    let edge_ref = |b: &Value| -> Value {
        let mut m = Map::new();
        m.insert("faces".to_string(), b.get("faces").cloned().unwrap_or(Value::Null));
        m.insert("at".to_string(), b.get("at").cloned().unwrap_or(Value::Null));
        Value::Object(m)
    };
    let point_of = |b: &Value| -> Result<V3, Gone> {
        match b.get("kind").and_then(Value::as_str) {
            Some("origin") => Ok([0.0, 0.0, 0.0]),
            Some("ref") => env.point(&json!({ "kind": "ref", "feature": b.get("feature").cloned().unwrap_or(Value::Null) })),
            Some("corner") => {
                let e = edge_ref(b);
                env.point(&json!({ "kind": "vertex", "edge": e, "p": b.get("p").cloned().unwrap_or(Value::Null) }))
            }
            _ => {
                let e = env.edge(&edge_ref(b))?;
                Ok(if e.is_line { [0, 1, 2].map(|k| (e.a[k] + e.b[k]) / 2.0) } else { e.at })
            }
        }
    };
    let plane_of = |r: &Value| env.plane(r);
    let lost = refresh(&mut sk, &point_of, &plane_of);
    let ended = follow_axes(&mut sk, env);
    let s = solve_sketch3d(&mut sk, None);
    Rebuilt { sketch: sk, lost, ended, status: s.status, dof: s.dof, conflicts: s.conflicts, redundant: s.redundant }
}

/// A line, spline, arc or circle a sweep or a pipe follows (`pathSegments`).
#[derive(Clone, Debug)]
pub struct PathSeg {
    pub id: String,
    pub a: V3,
    pub b: V3,
    pub curve: Option<Curve>,
    pub arc: Option<(V3, V3, f64)>,
    pub closed: bool,
}
/// `pathSegments(sk, ids)`.
pub fn path_segments(sk: &Sketch3d, ids: Option<&[String]>) -> Result<Vec<PathSeg>, &'static str> {
    let takes = |id: &str, construction: bool| -> bool { ids.map_or(!construction, |w| w.iter().any(|x| x == id)) };
    let mut out: Vec<PathSeg> = Vec::new();
    for l in sk.lines.iter().filter(|l| takes(&l.id, l.construction)) {
        let (a, b) = (pxyz(sk, &l.a), pxyz(sk, &l.b));
        if len(sub(b, a)) > 1e-9 {
            out.push(PathSeg { id: l.id.clone(), a, b, curve: None, arc: None, closed: false });
        }
    }
    for c in sk.splines.iter().filter(|c| takes(&c.id, c.construction)) {
        let curve = spline_curve(sk, c)?;
        let (lo, hi) = crv::domain(&curve);
        if crv::arc_length(&curve, None, None) > 1e-9 {
            out.push(PathSeg {
                id: c.id.clone(),
                a: crv::point(&curve, lo),
                b: crv::point(&curve, hi),
                curve: Some(curve),
                arc: None,
                closed: c.closed,
            });
        }
    }
    for c in curves_of(sk).into_iter().filter(|c| takes(&c.id, c.construction)) {
        let g = curve_geometry(sk, &c.id).ok_or("no such curve")?;
        let curve = curve_nurbs(sk, &c.id)?;
        let (lo, hi) = crv::domain(&curve);
        if g.r > 1e-9 {
            out.push(PathSeg {
                id: c.id.clone(),
                a: crv::point(&curve, lo),
                b: crv::point(&curve, hi),
                curve: Some(curve),
                arc: Some((g.c, g.n, g.r)),
                closed: g.ends.is_none(),
            });
        }
    }
    Ok(out)
}

/// `deps3d(data, nameFeatures)`: the feature ids a 3D sketch needs (strings only).
pub fn deps3d(data: &Value, name_features: &dyn Fn(&str) -> Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add_one = |s: &str, out: &mut Vec<String>| {
        if !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    };
    for p in arr_of(data.get("points")) {
        let b = p.get("bind");
        if b.and_then(|b| b.get("kind")).and_then(Value::as_str) == Some("ref") {
            if let Some(f) = b.and_then(|b| b.get("feature")).and_then(Value::as_str) {
                add_one(f, &mut out);
            }
        }
        for n in arr_of(b.and_then(|b| b.get("faces"))) {
            if let Some(n) = n.as_str() {
                for x in name_features(n) {
                    add_one(&x, &mut out);
                }
            }
        }
    }
    for c in arr_of(data.get("constraints")) {
        let r = c.get("plane");
        match r.and_then(|r| r.get("kind")).and_then(Value::as_str) {
            Some("ref") => {
                if let Some(f) = r.and_then(|r| r.get("feature")).and_then(Value::as_str) {
                    add_one(f, &mut out);
                }
            }
            Some("face") => {
                if let Some(f) = r.and_then(|r| r.get("feature")).and_then(Value::as_str).filter(|f| !f.is_empty()) {
                    add_one(f, &mut out);
                }
                if let Some(n) = r.and_then(|r| r.get("name")).and_then(Value::as_str).filter(|f| !f.is_empty()) {
                    for x in name_features(n) {
                        add_one(&x, &mut out);
                    }
                }
            }
            _ => {}
        }
    }
    out
}
fn arr_of(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `facingAxis(n, had, margin)`: the base direction (0 = X, 1 = Y, 2 = Z) a plane facing the view is square to.
pub fn facing_axis(n: V3, had: Option<usize>, margin: f64) -> usize {
    let l = js::hypot3(n[0], n[1], n[2]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    let off: [f64; 3] = [0, 1, 2].map(|k| js::acos(js::min(1.0, n[k].abs() / l)) * 180.0 / PI);
    let mut best = 2usize;
    for k in [1usize, 0] {
        if off[k] < off[best] - 1e-9 {
            best = k;
        }
    }
    match had {
        Some(h) if off[best] >= off[h.min(2)] - margin => h,
        _ => best,
    }
}

// ---------------------------------------------------------------- typed Move and Turn

const HELD_PLACE: [&str; 8] = ["fixed", "onplane", "alongx", "alongy", "alongz", "normalx", "normaly", "normalz"];

fn still_holds(sk: &Sketch3d, c: &Constraint, tol: f64) -> bool {
    let r0 = c.refs.first().map_or("", String::as_str);
    let r1 = c.refs.get(1).map_or("", String::as_str);
    let curve = curve_by_id(sk, r0);
    if c.ty == "fixed" {
        return len(sub(pxyz(sk, r0), c.at.unwrap_or([f64::NAN; 3]))) <= tol;
    }
    if c.ty == "onplane" {
        let Some(f) = &c.frame else { return true };
        let (o, n) = (f.o, unit(f.n));
        return match curve {
            None => dot(n, sub(pxyz(sk, r0), o)).abs() <= tol,
            Some(cv) => dot(n, sub(pxyz(sk, &cv.c), o)).abs() <= tol && len(cross(n, unit(cv.n))) <= 1e-9,
        };
    }
    let axis = c.ty.bytes().last().map_or(usize::MAX, |b| b.wrapping_sub(b'x') as usize);
    if c.ty.starts_with("normal") {
        return curve.is_none_or(|cv| unit(cv.n).iter().enumerate().all(|(k, v)| k == axis || v.abs() <= 1e-9));
    }
    let l = if c.refs.len() == 1 { line_ends(sk, r0) } else { None };
    let d = match l {
        Some((a, b)) => sub(pxyz(sk, &b), pxyz(sk, &a)),
        None => sub(pxyz(sk, r1), pxyz(sk, r0)),
    };
    d.iter().enumerate().all(|(k, v)| k == axis || v.abs() <= tol)
}

/// What a Move or a Turn asks for (`spec` of `transform3d`).
#[derive(Clone, Debug)]
pub enum RigidSpec {
    Move([f64; 3]),
    Turn { axis: TurnAxis, through: Option<String>, angle: f64 },
}
#[derive(Clone, Debug)]
pub enum TurnAxis {
    Axis(usize),
    Edge { o: V3, d: V3 },
    Line(String),
}
struct Rigid {
    mv: Option<V3>,
    o: V3,
    u: V3,
    c: f64,
    s: f64,
}
impl Rigid {
    fn has_dir(&self) -> bool {
        self.mv.is_none()
    }
    fn dir(&self, v: V3) -> V3 {
        add(add(mul(v, self.c), mul(cross(self.u, v), self.s)), mul(self.u, dot(self.u, v) * (1.0 - self.c)))
    }
    fn point(&self, p: V3) -> V3 {
        match self.mv {
            Some(d) => add(p, d),
            None => add(self.o, self.dir(sub(p, self.o))),
        }
    }
}
fn rigid(sk: &Sketch3d, spec: &RigidSpec) -> R<Rigid> {
    let (axis, through, deg) = match spec {
        RigidSpec::Move(d) => {
            if !d.iter().all(|v| v.is_finite()) {
                return fail("number");
            }
            return Ok(Rigid { mv: Some(*d), o: [0.0; 3], u: [0.0; 3], c: 1.0, s: 0.0 });
        }
        RigidSpec::Turn { axis, through, angle } => (axis, through, *angle),
    };
    if !deg.is_finite() {
        return fail("number");
    }
    let (o, u): (V3, V3) = match axis {
        TurnAxis::Axis(a) => {
            let u = [0, 1, 2].map(|k| if k == *a { 1.0 } else { 0.0 });
            let o = match through.as_ref().filter(|t| !t.is_empty()) {
                Some(t) if kind_of(sk, t).is_some() => pxyz(sk, t),
                _ => [0.0; 3],
            };
            (o, u)
        }
        TurnAxis::Edge { o, d } => {
            if !vec_ok(*o) || !vec_ok(*d) || !(len(*d) > 1e-9) {
                return fail("guide");
            }
            (*o, unit(*d))
        }
        TurnAxis::Line(id) => {
            let Some(l) = line(sk, id) else { return fail("guide") };
            let o = pxyz(sk, &l.a);
            let u = sub(pxyz(sk, &l.b), o);
            if !(len(u) > 1e-9) {
                return fail("guide");
            }
            (o, unit(u))
        }
    };
    let quarters = deg / 90.0;
    let exact = js::is_integer(quarters);
    let (c, s) = if exact {
        let t = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        let i = (((quarters % 4.0) + 4.0) % 4.0) as usize;
        t[i.min(3)]
    } else {
        (js::cos(deg * PI / 180.0), js::sin(deg * PI / 180.0))
    };
    Ok(Rigid { mv: None, o, u, c, s })
}

/// `transform3d(sk, ids, spec)`: move or turn the picked points, lines, splines (or their sides), arcs and circles. → `(points, removed)`.
pub fn transform3d(sk: &mut Sketch3d, ids: &[String], spec: &RigidSpec) -> R<(usize, usize)> {
    let mut pts: HashSet<String> = HashSet::new();
    let mut curves: HashSet<String> = HashSet::new();
    for id in ids {
        match kind_of(sk, id) {
            Some("point") => {
                pts.insert(id.clone());
            }
            Some("line") => {
                if let Some(l) = line(sk, id) {
                    pts.insert(l.a.clone());
                    pts.insert(l.b.clone());
                }
            }
            Some("side") => {
                if let Some(s) = side_of(sk, id) {
                    pts.insert(s.a.to_string());
                    pts.insert(s.b.to_string());
                }
            }
            Some("spline") => {
                if let Some(c) = spline(sk, id) {
                    pts.extend(c.pts.iter().cloned());
                }
            }
            Some("arc" | "circle") => {
                curves.insert(id.clone());
                if let Some(c) = curve_by_id(sk, id) {
                    pts.extend(curve_point_ids(c));
                }
            }
            _ => {}
        }
    }
    if pts.is_empty() {
        return fail("select");
    }
    if pts.iter().any(|p| point(sk, p).is_some_and(|q| q.bind.is_some())) {
        return fail("bound");
    }
    let copies = copy_ids(sk);
    if pts.iter().chain(curves.iter()).chain(ids.iter()).any(|id| copies.contains(id)) {
        return fail("is_copy");
    }
    for a in &sk.arcs {
        if curve_point_ids(a).iter().all(|p| pts.contains(p)) {
            curves.insert(a.id.clone());
        }
    }
    let by = rigid(sk, spec)?;
    let state = |r: &str| -> (bool, bool) {
        if let Some(cv) = curve_by_id(sk, r) {
            let own = curve_point_ids(cv);
            return (
                curves.contains(r) || own.iter().any(|p| pts.contains(p)),
                curves.contains(r) || (!by.has_dir() && own.iter().all(|p| pts.contains(p))),
            );
        }
        let own: Vec<String> = match (line_ends(sk, r), spline(sk, r)) {
            (Some((a, b)), _) => vec![a, b],
            (None, Some(s)) => s.pts.clone(),
            _ => vec![r.to_string()],
        };
        (own.iter().any(|p| pts.contains(p)), own.iter().all(|p| pts.contains(p)))
    };
    let mut crossing: Vec<usize> = Vec::new();
    let mut inside: Vec<usize> = Vec::new();
    for (ci, c) in sk.constraints.iter().enumerate() {
        if is_tie(&c.ty) {
            continue;
        }
        let s: Vec<(bool, bool)> = c.refs.iter().map(|r| state(r)).collect();
        if !s.iter().any(|x| x.0) {
            continue;
        }
        if s.iter().all(|x| x.1) || (c.refs.len() == 1 && HELD_PLACE.contains(&c.ty.as_str())) {
            inside.push(ci);
        } else {
            crossing.push(ci);
        }
    }
    for p in &mut sk.points {
        if pts.contains(&p.id) {
            let q = by.point(xyz(p));
            p.x = q[0];
            p.y = q[1];
            p.z = q[2];
        }
    }
    if by.has_dir() {
        for e in sk.arcs.iter_mut().chain(sk.circles.iter_mut()) {
            if curves.contains(&e.id) {
                e.n = unit(by.dir(e.n));
            }
        }
    }
    let tol = 1e-9 * js::max(1.0, extent(sk));
    let mut gone: Vec<String> = crossing.iter().map(|ci| sk.constraints[*ci].id.clone()).collect();
    for ci in &inside {
        let c = &sk.constraints[*ci];
        if HELD_PLACE.contains(&c.ty.as_str()) && !still_holds(sk, c, tol) {
            gone.push(c.id.clone());
        }
    }
    let gone: HashSet<String> = gone.into_iter().collect();
    sk.constraints.retain(|c| !gone.contains(&c.id));
    seat(sk);
    Ok((pts.len(), gone.len()))
}

// ---------------------------------------------------------------- reading a part file

fn jnum(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| num_ok(*x))
}
fn jvec(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([jnum(a.first())?, jnum(a.get(1))?, jnum(a.get(2))?])
}
fn take(seen: &mut HashSet<String>, id: Option<&Value>, prefix: char) -> Option<String> {
    let s = id?.as_str()?;
    let mut ch = s.chars();
    if ch.next() != Some(prefix) {
        return None;
    }
    let rest: &str = &s[1..];
    let ok = !rest.is_empty() && rest.len() <= 9 && rest.bytes().all(|b| b.is_ascii_digit()) && !rest.starts_with('0');
    if !ok || seen.contains(s) {
        return None;
    }
    seen.insert(s.to_string());
    Some(s.to_string())
}
fn jbool_true(v: Option<&Value>) -> bool {
    v == Some(&Value::Bool(true))
}
fn edge_guide(g: &Value, good_name: &dyn Fn(&Value) -> bool) -> Option<Guide> {
    let o = jvec(g.get("o"))?;
    let d = jvec(g.get("d"))?;
    let r = g.get("ref");
    let rf: Value;
    if let Some(f) = r.and_then(|r| r.get("feature")).and_then(Value::as_str) {
        rf = json!({ "feature": f });
    } else if let (Some(faces), Some(at)) = (r.and_then(|r| r.get("faces")).and_then(Value::as_array), jvec(r.and_then(|r| r.get("at")))) {
        if faces.len() != 2 || !faces.iter().all(good_name) {
            return None;
        }
        let mut m = Map::new();
        m.insert("faces".to_string(), Value::Array(faces.clone()));
        m.insert("at".to_string(), v3j(at));
        if let Some(lines) = r.and_then(|r| r.get("lines")) {
            let l = lines.as_array()?;
            if l.len() != 2 || !l.iter().all(|x| x.is_null() || x.as_str().is_some_and(|s| s.encode_utf16().count() < 2000)) {
                return None;
            }
            m.insert("lines".to_string(), Value::Array(l.clone()));
        }
        rf = Value::Object(m);
    } else {
        return None;
    }
    Some(Guide::Edge { r#ref: rf, o, d })
}
fn read_guide(g: Option<&Value>, good_name: &dyn Fn(&Value) -> bool) -> Option<Guide> {
    let g = g?;
    match g.get("kind").and_then(Value::as_str) {
        Some("edge") => edge_guide(g, good_name),
        Some("line") => g.get("id").and_then(Value::as_str).map(|id| Guide::Line { id: id.to_string() }),
        Some("axis") => {
            let axis = g.get("axis").and_then(Value::as_f64).filter(|a| *a == 0.0 || *a == 1.0 || *a == 2.0).map_or(99, |a| a as usize);
            let through = match g.get("through") {
                None | Some(Value::Null | Value::Bool(false)) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(v) if v.as_f64() == Some(0.0) => None,
                Some(_) => Some("\u{0}not a point".to_string()),
            };
            Some(Guide::Axis { axis, through })
        }
        _ => None,
    }
}
fn read_patterns(
    sk: &mut Sketch3d,
    raw: &Value,
    seen: &mut HashSet<String>,
    read_plane: &dyn Fn(&Value) -> Result<Value, Gone>,
    good_name: &dyn Fn(&Value) -> bool,
) -> bool {
    let Some(raw) = raw.as_array() else { return false };
    if raw.len() > 500 {
        return false;
    }
    for r in raw {
        let Some(id) = take(seen, r.get("id"), 'N') else { return false };
        let Some(kind) = r.get("kind").and_then(Value::as_str).filter(|k| tie_of(k).is_some()) else { return false };
        let (Some(of), Some(copies)) = (r.get("of").and_then(Value::as_array), r.get("copies").and_then(Value::as_array)) else {
            return false;
        };
        if of.is_empty() || copies.len() > MAX_POINTS + MAX_LINES {
            return false;
        }
        let of_ids: Option<Vec<String>> = of.iter().map(|v| v.as_str().map(str::to_string)).collect();
        let Some(of_ids) = of_ids else { return false };
        let uniq: HashSet<&String> = of_ids.iter().collect();
        if uniq.len() != of_ids.len() || !of_ids.iter().all(|i| kind_of(sk, i).is_some()) {
            return false;
        }
        let mut rec = Record::new(kind);
        rec.id = id;
        let numv = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
        if kind == "mirror" {
            match read_plane(r.get("plane").unwrap_or(&Value::Null)) {
                Ok(p) => rec.plane = Some(p),
                Err(Gone) => return false,
            }
        }
        if kind == "linear" {
            rec.dir = read_guide(r.get("dir"), good_name);
            rec.n = numv("n");
            rec.step = numv("step");
            if r.get("n2").is_some() {
                rec.dir2 = read_guide(r.get("dir2"), good_name);
                rec.n2 = Some(numv("n2"));
                rec.step2 = numv("step2");
            }
        }
        if kind == "circular" {
            rec.axis = read_guide(r.get("axis"), good_name);
            rec.n = numv("n");
            rec.angle = numv("angle");
            rec.total = jbool_true(r.get("total"));
        }
        rec.of = of_ids;
        if check_record(sk, &rec).is_err() {
            return false;
        }
        for e in copies {
            let Some(at) = e.get("at").and_then(Value::as_array) else { return false };
            if at.len() != 2 {
                return false;
            }
            let ints: Option<Vec<usize>> = at
                .iter()
                .map(|v| v.as_f64().filter(|x| js::is_integer(*x) && *x >= 0.0 && *x <= COPY_MAX as f64).map(|x| x as usize))
                .collect();
            let Some(ints) = ints else { return false };
            let Some(cids) = e.get("ids").and_then(Value::as_array) else { return false };
            if cids.len() != rec.of.len() {
                return false;
            }
            let mut ids: Vec<Option<String>> = Vec::new();
            for (k, v) in cids.iter().enumerate() {
                if v.is_null() {
                    ids.push(None);
                    continue;
                }
                let Some(s) = v.as_str() else { return false };
                let (kk, ko) = (kind_of(sk, s), kind_of(sk, &rec.of[k]));
                if kk != ko {
                    return false;
                }
                ids.push(Some(s.to_string()));
            }
            rec.copies.push(Copy { at: [ints[0], ints[1]], ids });
        }
        sk.patterns.push(rec);
    }
    true
}

/// `readSketch3d(j, { readPlane, goodName })`: untrusted data from a part file → a checked sketch, or `None` when damaged.
pub fn read_sketch3d(
    j: &Value,
    read_plane: &dyn Fn(&Value) -> Result<Value, Gone>,
    good_name: &dyn Fn(&Value) -> bool,
) -> Option<Sketch3d> {
    let (points, lines, constraints) = (j.get("points")?.as_array()?, j.get("lines")?.as_array()?, j.get("constraints")?.as_array()?);
    if points.len() > MAX_POINTS || lines.len() > MAX_LINES || constraints.len() > MAX_CONSTRAINTS {
        return None;
    }
    let mut sk = new_sketch3d();
    let mut seen: HashSet<String> = HashSet::new();
    let faces_ok = |b: &Value| -> bool {
        b.get("faces").and_then(Value::as_array).is_some_and(|f| f.len() == 2 && f.iter().all(good_name)) && jvec(b.get("at")).is_some()
    };
    for p in points {
        let id = take(&mut seen, p.get("id"), 'P')?;
        let (x, y, z) = (jnum(p.get("x"))?, jnum(p.get("y"))?, jnum(p.get("z"))?);
        let mut bind: Option<Value> = None;
        if let Some(b) = p.get("bind") {
            let kind = b.get("kind").and_then(Value::as_str);
            bind = Some(match kind {
                Some("origin") => json!({ "kind": "origin" }),
                Some("ref") if b.get("feature").is_some_and(Value::is_string) => json!({ "kind": "ref", "feature": b["feature"] }),
                Some("corner") if faces_ok(b) && jvec(b.get("p")).is_some() => {
                    json!({ "kind": "corner", "faces": b["faces"], "at": b["at"], "p": b["p"] })
                }
                Some("mid") if faces_ok(b) => json!({ "kind": "mid", "faces": b["faces"], "at": b["at"] }),
                _ => return None,
            });
        }
        sk.points.push(Point { id, x, y, z, bind });
    }
    for l in lines {
        let id = take(&mut seen, l.get("id"), 'L')?;
        let (a, b) = (l.get("a").and_then(Value::as_str)?, l.get("b").and_then(Value::as_str)?);
        if a == b || kind_of(&sk, a) != Some("point") || kind_of(&sk, b) != Some("point") {
            return None;
        }
        sk.lines.push(Line { id, a: a.to_string(), b: b.to_string(), construction: jbool_true(l.get("construction")) });
    }
    if let Some(sp) = j.get("splines") {
        let sp = sp.as_array()?;
        if sp.len() > MAX_SPLINES {
            return None;
        }
        for c in sp {
            let id = take(&mut seen, c.get("id"), 'S')?;
            let pts = c.get("pts")?.as_array()?;
            let ids: Vec<String> = pts.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?;
            let uniq: HashSet<&String> = ids.iter().collect();
            if ids.len() < SPLINE_MIN || ids.len() > SPLINE_MAX || uniq.len() != ids.len() || !ids.iter().all(|p| point(&sk, p).is_some()) {
                return None;
            }
            let degree = if ids.len() == 3 { 2.0 } else { 3.0 };
            if c.get("degree").and_then(Value::as_f64) != Some(degree) {
                return None;
            }
            sk.splines.push(Spline {
                id,
                pts: ids,
                degree: degree as usize,
                closed: jbool_true(c.get("closed")),
                construction: jbool_true(c.get("construction")),
                nopoly: jbool_true(c.get("nopoly")),
            });
        }
    }
    for (key, prefix) in [("arcs", 'A'), ("circles", 'O')] {
        let Some(list) = j.get(key) else { continue };
        let list = list.as_array()?;
        if list.len() > if key == "arcs" { MAX_ARCS } else { MAX_CIRCLES } {
            return None;
        }
        for c in list {
            let n = jvec(c.get("n")).filter(|v| (len(*v) - 1.0).abs() < 1e-6)?;
            let id = take(&mut seen, c.get("id"), prefix)?;
            let cc = c.get("c").and_then(Value::as_str).filter(|p| point(&sk, p).is_some())?;
            let round = if key == "arcs" {
                let (a, b) = (
                    c.get("a").and_then(Value::as_str).filter(|p| point(&sk, p).is_some())?,
                    c.get("b").and_then(Value::as_str).filter(|p| point(&sk, p).is_some())?,
                );
                let distinct: HashSet<&str> = [cc, a, b].into_iter().collect();
                if distinct.len() != 3 {
                    return None;
                }
                Round {
                    id,
                    c: cc.to_string(),
                    a: Some(a.to_string()),
                    b: Some(b.to_string()),
                    r: f64::NAN,
                    n,
                    construction: jbool_true(c.get("construction")),
                }
            } else {
                let r = jnum(c.get("r")).filter(|r| *r > 1e-9)?;
                Round { id, c: cc.to_string(), a: None, b: None, r, n, construction: jbool_true(c.get("construction")) }
            };
            if key == "arcs" { sk.arcs.push(round) } else { sk.circles.push(round) }
        }
    }
    for c in constraints {
        let id = take(&mut seen, c.get("id"), 'C')?;
        let ty = c.get("type").and_then(Value::as_str)?;
        let t = types(ty)?;
        let refs = c.get("refs")?.as_array()?;
        let refs = match_refs(&sk, ty, refs)?;
        let mut out =
            Constraint { id, ty: ty.to_string(), refs, value: None, at: None, plane: None, frame: None, pattern: None, k: 0, k2: 0 };
        if t.value {
            let v = jnum(c.get("value"))?;
            if v < 0.0
                || (ty == "angle" && v > 180.0)
                || (ty == "radius" && !(v > 1e-6))
                || (ty == "diameter" && !(v > 2e-6))
                || (ty == "arclength" && !(v > 1e-6))
            {
                return None;
            }
            out.value = Some(v);
        }
        if ty == "fixed" {
            out.at = Some(jvec(c.get("at"))?);
        }
        if t.tie {
            let pattern = c.get("pattern")?.as_str()?;
            let int = |k: &str| {
                c.get(k).and_then(Value::as_f64).filter(|x| js::is_integer(*x) && *x >= 0.0 && *x <= COPY_MAX as f64).map(|x| x as usize)
            };
            let (k, k2) = (int("k")?, int("k2")?);
            out.pattern = Some(pattern.to_string());
            out.k = k;
            out.k2 = k2;
        }
        if t.plane {
            out.plane = Some(read_plane(c.get("plane").unwrap_or(&Value::Null)).ok()?);
            if let Some(f) = c.get("frame") {
                out.frame = Some(Frame3 { o: jvec(f.get("o"))?, n: jvec(f.get("n"))? });
            }
        }
        sk.constraints.push(out);
    }
    if let Some(p) = j.get("patterns") {
        if !read_patterns(&mut sk, p, &mut seen, read_plane, good_name) {
            return None;
        }
    }
    if sk.constraints.iter().any(|c| is_tie(&c.ty) && tie_of(pattern_of(&sk, c).map_or("", |r| r.kind.as_str())) != Some(c.ty.as_str())) {
        return None;
    }
    Some(sk)
}

// ---------------------------------------------------------------- JSON in the JavaScript's shape

fn guide_json(g: &Option<Guide>) -> Value {
    match g {
        None => Value::Null,
        Some(Guide::Axis { axis, through }) => {
            let mut m = Map::new();
            m.insert("kind".into(), json!("axis"));
            m.insert("axis".into(), json!(axis));
            if let Some(t) = through {
                m.insert("through".into(), json!(t));
            }
            Value::Object(m)
        }
        Some(Guide::Line { id }) => json!({ "kind": "line", "id": id }),
        Some(Guide::Edge { r#ref, o, d }) => json!({ "kind": "edge", "ref": r#ref, "o": v3j(*o), "d": v3j(*d) }),
    }
}
impl Sketch3d {
    /// The sketch as the JavaScript's plain data (what `JSON.stringify` of it gives).
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert(
            "points".into(),
            Value::Array(
                self.points
                    .iter()
                    .map(|p| {
                        let mut o = Map::new();
                        o.insert("id".into(), json!(p.id));
                        o.insert("x".into(), jn(p.x));
                        o.insert("y".into(), jn(p.y));
                        o.insert("z".into(), jn(p.z));
                        if let Some(b) = &p.bind {
                            o.insert("bind".into(), b.clone());
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        m.insert(
            "lines".into(),
            Value::Array(
                self.lines
                    .iter()
                    .map(|l| {
                        let mut o = Map::new();
                        o.insert("id".into(), json!(l.id));
                        o.insert("a".into(), json!(l.a));
                        o.insert("b".into(), json!(l.b));
                        if l.construction {
                            o.insert("construction".into(), json!(true));
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        m.insert(
            "constraints".into(),
            Value::Array(
                self.constraints
                    .iter()
                    .map(|c| {
                        let mut o = Map::new();
                        o.insert("id".into(), json!(c.id));
                        o.insert("type".into(), json!(c.ty));
                        o.insert("refs".into(), json!(c.refs));
                        if let Some(v) = c.value {
                            o.insert("value".into(), jn(v));
                        }
                        if let Some(a) = c.at {
                            o.insert("at".into(), v3j(a));
                        }
                        if let Some(p) = &c.plane {
                            o.insert("plane".into(), p.clone());
                        }
                        if let Some(p) = &c.pattern {
                            o.insert("pattern".into(), json!(p));
                            o.insert("k".into(), json!(c.k));
                            o.insert("k2".into(), json!(c.k2));
                        }
                        if let Some(f) = &c.frame {
                            o.insert("frame".into(), json!({ "o": v3j(f.o), "n": v3j(f.n) }));
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        if !self.splines.is_empty() {
            m.insert(
                "splines".into(),
                Value::Array(
                    self.splines
                        .iter()
                        .map(|c| {
                            let mut o = Map::new();
                            o.insert("id".into(), json!(c.id));
                            o.insert("pts".into(), json!(c.pts));
                            o.insert("degree".into(), json!(c.degree));
                            for (k, v) in [("closed", c.closed), ("construction", c.construction), ("nopoly", c.nopoly)] {
                                if v {
                                    o.insert(k.into(), json!(true));
                                }
                            }
                            Value::Object(o)
                        })
                        .collect(),
                ),
            );
        }
        for (key, list) in [("arcs", &self.arcs), ("circles", &self.circles)] {
            if list.is_empty() {
                continue;
            }
            m.insert(
                key.into(),
                Value::Array(
                    list.iter()
                        .map(|c| {
                            let mut o = Map::new();
                            o.insert("id".into(), json!(c.id));
                            o.insert("c".into(), json!(c.c));
                            if let (Some(a), Some(b)) = (&c.a, &c.b) {
                                o.insert("a".into(), json!(a));
                                o.insert("b".into(), json!(b));
                            } else {
                                o.insert("r".into(), jn(c.r));
                            }
                            o.insert("n".into(), v3j(c.n));
                            if c.construction {
                                o.insert("construction".into(), json!(true));
                            }
                            Value::Object(o)
                        })
                        .collect(),
                ),
            );
        }
        if !self.patterns.is_empty() {
            m.insert("patterns".into(), Value::Array(self.patterns.iter().map(Record::to_json).collect()));
        }
        Value::Object(m)
    }
}
impl Record {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("id".into(), json!(self.id));
        o.insert("kind".into(), json!(self.kind));
        match self.kind.as_str() {
            "mirror" => {
                o.insert("plane".into(), self.plane.clone().unwrap_or(Value::Null));
            }
            "linear" => {
                o.insert("dir".into(), guide_json(&self.dir));
                o.insert("n".into(), jn(self.n));
                o.insert("step".into(), jn(self.step));
                if let Some(n2) = self.n2 {
                    o.insert("dir2".into(), guide_json(&self.dir2));
                    o.insert("n2".into(), jn(n2));
                    o.insert("step2".into(), jn(self.step2));
                }
            }
            _ => {
                o.insert("axis".into(), guide_json(&self.axis));
                o.insert("n".into(), jn(self.n));
                o.insert("angle".into(), jn(self.angle));
                o.insert("total".into(), json!(self.total));
            }
        }
        o.insert("of".into(), json!(self.of));
        o.insert("copies".into(), Value::Array(self.copies.iter().map(|e| json!({ "at": e.at, "ids": e.ids })).collect()));
        Value::Object(o)
    }
}
