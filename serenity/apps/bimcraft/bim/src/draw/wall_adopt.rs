//! wall-adopt.js — a straight wall another program wrote, read as a wall the drawing tools could edit: [`adoptable`]
//! says whether one wall's shape is "the same shape or not at all" (a straight extrusion, perhaps cut by half spaces or
//! an elevation outline, a layer set that adds up to its thickness, a straight centre line, openings that are plain
//! boxes) and, if so, everything the change would write ([`Info`]); the writing helpers ([`release`], [`dress`],
//! [`sharing`], [`unshare`], [`hang`]) that move a product's shape, styles and placements without deleting what other
//! elements may share.
//!
//! Not ported here (they stand on model-walls.js / wall-assemblies.js / wall-shape.js code the tree lacks; see the
//! report): `typePlan` (assembly records), `joinCheck` (the join solver with a joint switched off at an end),
//! `adoptPlan`, `writeType`, `writeWall`, `adoptWalls` / `adoptWallsIn` (the model-ops layer), `adoptedThickness` /
//! `thicker` (saved wall assemblies). The refusal words are the JavaScript's `REASONS`; the catalog keys
//! `adopt.why.<reason>`, `adopt.material` and `adopt.typename` are in the BimCraft 0.16.0 overlay (`assets/lang/bimcraft/0.16.0/`).

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::tr::t0;
use crate::draw::wall_adopt_shape::{Clip, clipped_lines, outline_lines};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_outlines::{Off, Outline, WallSpec, wall_outlines};
use crate::draw::walls::read_walls;
use crate::draw::writer::{HostIndex, W, inv4j, round6, row, scale_t};
use crate::pin_core::is_pinned;
use crate::util::{M4, mul4};
use crate::wapi::{JV, Line, P};

/// How far (mm) a body may be from what the tools would make of the wall.
pub const TOL: f64 = 1.0;
/// Every `reason` a refusal can have (words: `adopt.why.<reason>`).
pub const REASONS: [&str; 21] = [
    "missing",
    "pinned",
    "level",
    "parts",
    "noBody",
    "noAxis",
    "curved",
    "noLayers",
    "faceted",
    "clipped",
    "clipSolid",
    "clipPlan",
    "clipAcross",
    "clipBase",
    "clipShape",
    "outline",
    "notVertical",
    "mismatch",
    "join",
    "opening",
    "type",
];
/// CadCraft_Opening Kind of an opening hung again by this file.
pub const ADOPTED_KIND: &str = "adopted";
/// The key of a wall type made from a file's own layers.
pub const ADOPTED_PREFIX: &str = "wall-im-";
/// Property sets a wall shares with others become its own copy (`PROPS_UNSHARE`).
pub const PROPS_UNSHARE: [&str; 2] = ["Pset_WallCommon", "Qto_WallBaseQuantities"];

/// Why a wall is refused (a word of [`REASONS`]), or an error the JS would have thrown that is not a refusal (a TypeError
/// on a malformed line: `adoptable` reports those as `faceted`).
#[derive(Debug)]
enum Fail {
    Refuse(&'static str),
    Js(JsErr),
}
impl From<JsErr> for Fail {
    fn from(e: JsErr) -> Fail {
        Fail::Js(e)
    }
}
type F<T> = Result<T, Fail>;
fn refuse<T>(reason: &'static str) -> F<T> {
    Err(Fail::Refuse(reason))
}
fn type_err<T>(what: &str) -> F<T> {
    Err(Fail::Js(JsErr(format!("TypeError: {what}"))))
}

// ----------------------------------------------------------------------------------------------------- small helpers

/// `String(o?.constructor?.name || '').toUpperCase()`.
fn cls(l: Option<&Line>) -> String {
    l.map_or_else(String::new, |l| l.class.to_ascii_uppercase())
}
fn contains(hay: &str, needle: &str) -> bool {
    hay.contains(needle)
}
/// `get(w, h)`: the line a handle (or a bare id) points at.
fn get(w: &W<'_>, h: Option<&JV>) -> R<Option<Line>> {
    let id = match h {
        Some(JV::H(n)) | Some(JV::Num(n)) => Some(*n),
        Some(JV::T(t)) => match t.v {
            P::Num(n) => Some(n),
            _ => None,
        },
        _ => None,
    };
    match id {
        Some(i) if i > 0.0 => w.api.line(i),
        _ => Ok(None),
    }
}
/// `get(w, h).X` where the JS would throw on a missing line.
fn need(l: Option<Line>) -> F<Line> {
    match l {
        Some(l) => Ok(l),
        None => type_err("Cannot read properties of null"),
    }
}
/// `(line.X || [])` as a list: a missing or null attribute is empty, a non-list throws.
fn list<'l>(l: &'l Line, name: &str) -> F<&'l [JV]> {
    match l.get(name) {
        None | Some(JV::Null) => Ok(&[]),
        Some(JV::L(v)) => Ok(v),
        Some(_) => type_err("is not a function"),
    }
}
/// `nums(a)`: `(a || []).map(v => Number(val(v)))`.
fn nums(a: Option<&JV>) -> F<Vec<f64>> {
    match a {
        None | Some(JV::Null) => Ok(Vec::new()),
        Some(JV::L(v)) => Ok(v.iter().map(|x| x.val().number()).collect()),
        Some(_) => type_err("a.map is not a function"),
    }
}
/// `v[i]` of a short array: undefined reads as NaN in the arithmetic that follows.
fn gi(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
/// `x || 0`
fn or0(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}
type V3 = [f64; 3];
fn v3(v: &[f64]) -> V3 {
    [gi(v, 0), gi(v, 1), gi(v, 2)]
}
fn cross3(a: &[f64], b: &[f64]) -> V3 {
    [gi(a, 1) * gi(b, 2) - gi(a, 2) * gi(b, 1), gi(a, 2) * gi(b, 0) - gi(a, 0) * gi(b, 2), gi(a, 0) * gi(b, 1) - gi(a, 1) * gi(b, 0)]
}
/// `unit(v)`: `l = Math.hypot(...v); l ? v.map(x => x / l) : v`.
fn unit(v: &[f64]) -> Vec<f64> {
    let l = cc_io_ifc::jsmath::hypot(v);
    if l != 0.0 && !l.is_nan() { v.iter().map(|x| x / l).collect() } else { v.to_vec() }
}
fn dot3(a: &[f64], b: &[f64]) -> f64 {
    a.iter().enumerate().fold(0.0, |s, (i, x)| s + x * gi(b, i))
}
fn apply(mx: &M4, p: V3) -> V3 {
    [
        mx[0] * p[0] + mx[4] * p[1] + mx[8] * p[2] + mx[12],
        mx[1] * p[0] + mx[5] * p[1] + mx[9] * p[2] + mx[13],
        mx[2] * p[0] + mx[6] * p[1] + mx[10] * p[2] + mx[14],
    ]
}
fn turn(mx: &M4, d: V3) -> V3 {
    [mx[0] * d[0] + mx[4] * d[1] + mx[8] * d[2], mx[1] * d[0] + mx[5] * d[1] + mx[9] * d[2], mx[2] * d[0] + mx[6] * d[1] + mx[10] * d[2]]
}
/// `world(w, lp)`: a placement's matrix in mm.
fn world(w: &mut W<'_>, lp: Id) -> R<M4> {
    Ok(scale_t(&w.api.world(lp)?, w.unit_mm))
}
/// `/^(\.?T\.?|true)$/i.test(s)`
fn is_true_text(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    matches!(l.as_str(), "t" | ".t" | "t." | ".t." | "true")
}
/// `/ARCINDEX/i.test(cls(s) + ' ' + String(s?.name || s?.typeName || ''))` for a curve segment.
fn is_arc(s: &JV) -> bool {
    match s {
        JV::T(t) => t.name.as_deref().is_some_and(|n| n.to_ascii_uppercase().contains("ARCINDEX")),
        _ => false,
    }
}
fn has_arc(segs: &[JV]) -> bool {
    segs.iter().any(is_arc)
}
/// `String(val(x) || '')` of an attribute.
fn text(l: &Line, name: &str) -> String {
    l.a(name).text_or_empty()
}
/// `Number(val(x))` of an attribute.
fn number(l: &Line, name: &str) -> f64 {
    l.a(name).val().number()
}

// ----------------------------------------------------------------------------------------------------- reading a shape

/// `frame(w, h)`: an IfcAxis2Placement3D (or 2D) as a column-major matrix in mm; none = the identity.
pub fn frame(w: &W<'_>, h: Option<&JV>) -> R<M4> {
    frame_f(w, h).map_err(|f| match f {
        Fail::Js(e) => e,
        Fail::Refuse(r) => JsErr(r.to_string()),
    })
}
fn frame_f(w: &W<'_>, h: Option<&JV>) -> F<M4> {
    let Some(a) = get(w, h)? else { return Ok([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]) };
    let loc = get(w, a.get("Location"))?;
    let o: Vec<f64> = nums(loc.as_ref().and_then(|l| l.get("Coordinates")))?.iter().map(|v| v * w.unit_mm).collect();
    let two = cls(Some(&a)).ends_with("2D");
    let z: Vec<f64> = if two {
        vec![0.0, 0.0, 1.0]
    } else if a.a("Axis").truthy() {
        let ax = need(get(w, a.get("Axis"))?)?;
        unit(&nums(ax.get("DirectionRatios"))?)
    } else {
        unit(&[0.0, 0.0, 1.0])
    };
    let rd: Vec<f64> = if a.a("RefDirection").truthy() {
        let d = need(get(w, a.get("RefDirection"))?)?;
        nums(d.get("DirectionRatios"))?
    } else {
        vec![1.0, 0.0, 0.0]
    };
    let r = [gi(&rd, 0), or0(gi(&rd, 1)), or0(gi(&rd, 2))];
    let rz = dot3(&r, &z);
    let x = unit(&r.iter().enumerate().map(|(i, v)| v - gi(&z, i) * rz).collect::<Vec<f64>>());
    let y = cross3(&z, &x);
    Ok([
        gi(&x, 0),
        gi(&x, 1),
        gi(&x, 2),
        0.0,
        y[0],
        y[1],
        y[2],
        0.0,
        gi(&z, 0),
        gi(&z, 1),
        gi(&z, 2),
        0.0,
        or0(gi(&o, 0)),
        or0(gi(&o, 1)),
        or0(gi(&o, 2)),
        1.0,
    ])
}

/// The corners of a closed profile (mm, profile axes); a curve or a hole refuses.
fn profile_points(w: &W<'_>, h: Option<&JV>) -> F<Vec<V2>> {
    let p = get(w, h)?;
    let c = cls(p.as_ref());
    let mm = |q: &[f64]| -> V2 { [gi(q, 0) * w.unit_mm, gi(q, 1) * w.unit_mm] };
    let mut pts: Vec<V2>;
    if c == "IFCRECTANGLEPROFILEDEF" {
        let p = need(p)?;
        let mx = frame_f(w, p.get("Position"))?;
        let x = number(&p, "XDim") * w.unit_mm / 2.0;
        let y = number(&p, "YDim") * w.unit_mm / 2.0;
        pts = [[-x, -y], [x, -y], [x, y], [-x, y]]
            .iter()
            .map(|q| {
                let r = apply(&mx, [q[0], q[1], 0.0]);
                [r[0], r[1]]
            })
            .collect();
    } else if c == "IFCARBITRARYCLOSEDPROFILEDEF" {
        let p = need(p)?;
        let curve = get(w, p.get("OuterCurve"))?;
        let k = cls(curve.as_ref());
        if k == "IFCPOLYLINE" {
            let curve = need(curve)?;
            pts = Vec::new();
            for q in list_need(&curve, "Points")? {
                let l = need(get(w, Some(q))?)?;
                pts.push(mm(&nums(l.get("Coordinates"))?));
            }
        } else if k == "IFCINDEXEDPOLYCURVE" {
            let curve = need(curve)?;
            if has_arc(list(&curve, "Segments")?) {
                return refuse("faceted");
            }
            pts = coord_list(w, &curve)?.iter().map(|q| mm(q)).collect();
        } else {
            return refuse("faceted");
        }
    } else {
        return refuse("faceted");
    }
    if pts.len() > 1 {
        let (f, l) = (pts[0], pts[pts.len() - 1]);
        if m::hypot(f[0] - l[0], f[1] - l[1]) < 0.01 {
            pts.pop();
        }
    }
    if pts.len() < 3 {
        return refuse("noBody");
    }
    Ok(pts)
}
/// `curve.X.map(...)` where the attribute must be a list.
fn list_need<'l>(l: &'l Line, name: &str) -> F<&'l [JV]> {
    match l.get(name) {
        Some(JV::L(v)) => Ok(v),
        _ => type_err("Cannot read properties of undefined (reading 'map')"),
    }
}
/// `(get(w, curve.Points)?.CoordList || []).map(nums)`.
fn coord_list(w: &W<'_>, curve: &Line) -> F<Vec<Vec<f64>>> {
    let pl = get(w, curve.get("Points"))?;
    let Some(pl) = pl else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for q in list(&pl, "CoordList")? {
        out.push(nums(Some(q))?);
    }
    Ok(out)
}

/// One shape representation of a product.
#[derive(Clone, Debug)]
pub struct Rep {
    pub id: Id,
    pub line: Option<Line>,
    pub ident: String,
    pub kind: String,
}

/// `reps(w, line)`: the shape representations of a product.
pub fn reps(w: &W<'_>, line: &Line) -> R<Vec<Rep>> {
    let shape = get(w, line.get("Representation"))?;
    let Some(shape) = shape else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    match shape.get("Representations") {
        None | Some(JV::Null) => {}
        Some(JV::L(hs)) => {
            for h in hs {
                let l = get(w, Some(h))?;
                let id = h.href().unwrap_or(f64::NAN);
                let (ident, kind) = match &l {
                    Some(l) => (text(l, "RepresentationIdentifier"), text(l, "RepresentationType")),
                    None => (String::new(), String::new()),
                };
                out.push(Rep { id, line: l, ident, kind });
            }
        }
        Some(_) => return Err(JsErr("TypeError: is not a function".into())),
    }
    Ok(out)
}
fn reps_f(w: &W<'_>, line: &Line) -> F<Vec<Rep>> {
    Ok(reps(w, line)?)
}
/// `/^(Body)?$/i.test(ident)`
fn is_body_ident(s: &str) -> bool {
    s.is_empty() || s.eq_ignore_ascii_case("body")
}
/// `r.line.Items`: a representation whose line is missing throws.
fn items_of(r: &Rep) -> F<&[JV]> {
    match &r.line {
        Some(l) => list(l, "Items"),
        None => type_err("Cannot read properties of null (reading 'Items')"),
    }
}

/// A straight extrusion in its own placement's axes (mm).
#[derive(Clone, Debug)]
pub struct Extrusion {
    pub item_id: Id,
    pub bottom: Vec<V3>,
    pub top: Vec<V3>,
    pub dir: V3,
    pub normal: V3,
}

/// The extruded solid's profile corners at the bottom and the top, in the placement's axes (the part `extrusion` and
/// `wallBody` share).
fn solid_of(w: &W<'_>, s: &Line) -> F<(Vec<V3>, Vec<V3>, V3, V3)> {
    let mx = frame_f(w, s.get("Position"))?;
    let depth = number(s, "Depth") * w.unit_mm;
    let dr = need(get(w, s.get("ExtrudedDirection"))?)?;
    let dir = v3(&unit(&nums(dr.get("DirectionRatios"))?));
    let d = turn(&mx, dir);
    let mut bottom = Vec::new();
    for p in profile_points(w, s.get("SweptArea"))? {
        bottom.push(apply(&mx, [p[0], p[1], 0.0]));
    }
    let top = bottom.iter().map(|p| [p[0] + d[0] * depth, p[1] + d[1] * depth, p[2] + d[2] * depth]).collect();
    Ok((bottom, top, d, turn(&mx, [0.0, 0.0, 1.0])))
}

/// `extrusion(w, line)`: a product's body as ONE straight extrusion.
fn extrusion(w: &W<'_>, line: &Line) -> F<Extrusion> {
    let body: Vec<Rep> = reps_f(w, line)?.into_iter().filter(|r| is_body_ident(&r.ident)).collect();
    if body.is_empty() {
        return refuse("noBody");
    }
    for r in &body {
        let mut clipped = r.kind.eq_ignore_ascii_case("Clipping");
        if !clipped {
            for h in items_of(r)? {
                if contains(&cls(get(w, Some(h))?.as_ref()), "BOOLEAN") {
                    clipped = true;
                    break;
                }
            }
        }
        if clipped {
            return refuse("clipped");
        }
    }
    if body.len() > 1 || items_of(&body[0])?.len() != 1 {
        return refuse("faceted");
    }
    let item = items_of(&body[0])?[0].clone();
    let item_id = item.href().unwrap_or(f64::NAN);
    let s = get(w, Some(&item))?;
    if cls(s.as_ref()) != "IFCEXTRUDEDAREASOLID" {
        return refuse("faceted");
    }
    let (bottom, top, dir, normal) = solid_of(w, &need(s)?)?;
    Ok(Extrusion { item_id, bottom, top, dir, normal })
}

/// A half space as a cut: the plane and which side it takes away.
#[derive(Clone, Debug)]
pub struct HalfSpaceCut {
    pub o: V3,
    /// into the cut part
    pub n: V3,
    /// the plan outline the cut is limited to, in the wall's placement axes
    pub poly: Option<Vec<V3>>,
    /// the boundary's own Z axis
    pub up: Option<V3>,
}

/// A wall's body: the one extrusion, and the half spaces cut from it (in the wall's placement axes, mm).
#[derive(Clone, Debug)]
pub struct WallBody {
    pub item_id: Id,
    pub items: Vec<Id>,
    pub clips: Vec<HalfSpaceCut>,
    pub bottom: Vec<V3>,
    pub top: Vec<V3>,
    pub dir: V3,
    pub normal: V3,
}

fn wall_body(w: &W<'_>, line: &Line) -> F<WallBody> {
    let body: Vec<Rep> = reps_f(w, line)?.into_iter().filter(|r| is_body_ident(&r.ident)).collect();
    if body.is_empty() {
        return refuse("noBody");
    }
    if body.len() > 1 || items_of(&body[0])?.len() != 1 {
        return refuse("faceted");
    }
    let first = items_of(&body[0])?[0].clone();
    let item_id = first.href().unwrap_or(f64::NAN);
    let mut items = vec![item_id];
    let mut clips: Vec<HalfSpaceCut> = Vec::new();
    let mut s = get(w, Some(&first))?;
    while contains(&cls(s.as_ref()), "BOOLEAN") {
        let b = need(s.clone())?;
        if !b.a("Operator").val().string().to_ascii_uppercase().contains("DIFFERENCE") {
            return refuse("clipped");
        }
        let cut = get(w, b.get("SecondOperand"))?;
        let k = cls(cut.as_ref());
        if !contains(&k, "HALFSPACE") {
            return refuse("clipSolid");
        }
        clips.push(half_space(w, &need(cut)?, &k)?);
        if clips.len() > 24 {
            return refuse("clipShape");
        }
        let fo = match b.a("FirstOperand") {
            JV::Null => return type_err("Cannot read properties of null (reading 'value')"),
            v => v.clone(),
        };
        s = get(w, Some(&fo))?;
        items.push(fo.href().unwrap_or(f64::NAN));
    }
    if cls(s.as_ref()) != "IFCEXTRUDEDAREASOLID" {
        return refuse(if clips.is_empty() { "faceted" } else { "clipped" });
    }
    let (bottom, top, dir, normal) = solid_of(w, &need(s)?)?;
    Ok(WallBody { item_id, items, clips, bottom, top, dir, normal })
}

/// A half space (bounded to a plan outline or not): the plane and which side it takes away.
fn half_space(w: &W<'_>, cut: &Line, k: &str) -> F<HalfSpaceCut> {
    let plane = get(w, cut.get("BaseSurface"))?;
    if cls(plane.as_ref()) != "IFCPLANE" {
        return refuse("clipShape");
    }
    let plane = need(plane)?;
    let p = frame_f(w, plane.get("Position"))?;
    let away = is_true_text(&cut.a("AgreementFlag").val().string()); // true: the normal points out of the cut part
    let o = [p[12], p[13], p[14]];
    let n = [p[8], p[9], p[10]].map(|v| if away { -v } else { v });
    if k != "IFCPOLYGONALBOUNDEDHALFSPACE" {
        return Ok(HalfSpaceCut { o, n, poly: None, up: None });
    }
    let mx = frame_f(w, cut.get("Position"))?;
    let curve = get(w, cut.get("PolygonalBoundary"))?;
    let c = cls(curve.as_ref());
    let mut pts: Option<Vec<Vec<f64>>> = None;
    if c == "IFCPOLYLINE" {
        let curve = need(curve)?;
        let mut v = Vec::new();
        for q in list_need(&curve, "Points")? {
            let l = need(get(w, Some(q))?)?;
            v.push(nums(l.get("Coordinates"))?);
        }
        pts = Some(v);
    } else if c == "IFCINDEXEDPOLYCURVE" {
        let curve = need(curve)?;
        if !has_arc(list(&curve, "Segments")?) {
            pts = Some(coord_list(w, &curve)?);
        }
    }
    let Some(pts) = pts.filter(|p| p.len() >= 3) else { return refuse("clipShape") };
    let poly = pts.iter().map(|q| apply(&mx, [gi(q, 0) * w.unit_mm, gi(q, 1) * w.unit_mm, 0.0])).collect();
    Ok(HalfSpaceCut { o, n, poly: Some(poly), up: Some([mx[8], mx[9], mx[10]]) })
}

/// The two ends of a straight centre line, in the wall's placement axes (mm).
fn axis_ends(w: &W<'_>, line: &Line) -> F<(V3, V3)> {
    let mut rep: Option<Rep> = None;
    for r in reps_f(w, line)? {
        if r.ident.eq_ignore_ascii_case("Axis") && !items_of(&r)?.is_empty() {
            rep = Some(r);
            break;
        }
    }
    let Some(rep) = rep else { return refuse("noAxis") };
    let items = items_of(&rep)?;
    if items.len() != 1 {
        return refuse("curved");
    }
    let c = get(w, Some(&items[0]))?;
    let k = cls(c.as_ref());
    let at = |q: Option<&JV>| -> F<Vec<f64>> { Ok(nums(q)?.iter().map(|v| v * w.unit_mm).collect()) };
    let mut pts: Option<Vec<Vec<f64>>> = None;
    if k == "IFCPOLYLINE" {
        let c = need(c)?;
        let mut v = Vec::new();
        for q in list_need(&c, "Points")? {
            let l = need(get(w, Some(q))?)?;
            v.push(at(l.get("Coordinates"))?);
        }
        pts = Some(v);
    } else if k == "IFCINDEXEDPOLYCURVE" {
        let c = need(c)?;
        if has_arc(list(&c, "Segments")?) {
            return refuse("curved");
        }
        let mut v = Vec::new();
        for q in coord_list(w, &c)? {
            v.push(q.iter().map(|x| x * w.unit_mm).collect());
        }
        pts = Some(v);
    } else if k == "IFCTRIMMEDCURVE" {
        let c = need(c)?;
        let basis = get(w, c.get("BasisCurve"))?;
        if cls(basis.as_ref()) == "IFCLINE" {
            let point = |trim: &Line, name: &str| -> F<Option<Vec<f64>>> {
                for x in list(trim, name)? {
                    if let JV::H(_) = x {
                        if let Some(l) = get(w, Some(x))? {
                            if l.a("Coordinates").truthy() {
                                return Ok(Some(at(l.get("Coordinates"))?));
                            }
                        }
                    }
                }
                Ok(None)
            };
            let p = point(&c, "Trim1")?;
            let q = point(&c, "Trim2")?;
            if let (Some(p), Some(q)) = (p, q) {
                pts = Some(vec![p, q]);
            }
        }
    }
    let Some(pts) = pts.filter(|p| p.len() >= 2) else { return refuse("curved") };
    let (f, l) = (&pts[0], &pts[pts.len() - 1]);
    let a = [gi(f, 0), gi(f, 1), or0_undef(gi(f, 2))];
    let b = [gi(l, 0), gi(l, 1), or0_undef(gi(l, 2))];
    let len = m::hypot(b[0] - a[0], b[1] - a[1]);
    if !(len >= 1.0) {
        return refuse("noAxis");
    }
    if pts.iter().any(|p| ((b[0] - a[0]) * (gi(p, 1) - a[1]) - (b[1] - a[1]) * (gi(p, 0) - a[0])).abs() / len > TOL) {
        return refuse("curved");
    }
    Ok((a, b))
}
/// `p[2] || 0`
fn or0_undef(x: f64) -> f64 {
    or0(x)
}

// ------------------------------------------------------------------------------------------------ material and type

/// `typeRel(w, id)`: the type an object is defined by.
pub fn type_rel(w: &W<'_>, id: Id) -> R<Option<Id>> {
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let r = w.must(rid)?;
        if r.a("RelatedObjects").hrefs().contains(&id) {
            return Ok(r.a("RelatingType").href());
        }
    }
    Ok(None)
}

/// One layer of a wall's material.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub mat: String,
    pub t: f64,
}

/// A wall's layers: where the set is, which side the first layer is on, and the layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    pub set: Option<Id>,
    /// +1, −1 or 0 (no usage)
    pub sense: i32,
    pub layers: Vec<Layer>,
}

/// The wall's layers, from its own material or its type's.
fn layers_of(w: &W<'_>, id: Id, type_id: Option<Id>) -> F<Layers> {
    let own = w.material_rel(id)?;
    let mrel = match own {
        Some(o) => Some(o),
        None => match type_id {
            Some(t) => w.material_rel(t)?,
            None => None,
        },
    };
    let mut set: Option<Id> = mrel.and_then(|(_, d)| d);
    let mut line = match set {
        Some(d) if mrel.is_some() => get(w, Some(&JV::H(d)))?,
        _ => None,
    };
    let mut sense = 0;
    if cls(line.as_ref()) == "IFCMATERIALLAYERSETUSAGE" {
        let u = need(line)?;
        if !u.a("LayerSetDirection").val().string().to_ascii_uppercase().contains("AXIS2") {
            return refuse("noLayers");
        }
        sense = if u.a("DirectionSense").val().string().to_ascii_uppercase().contains("NEGATIVE") { -1 } else { 1 };
        set = u.a("ForLayerSet").href();
        line = get(w, u.get("ForLayerSet"))?;
    }
    if cls(line.as_ref()) != "IFCMATERIALLAYERSET" {
        return refuse("noLayers");
    }
    let line = need(line)?;
    let mut layers = Vec::new();
    for h in list(&line, "MaterialLayers")? {
        let l = get(w, Some(h))?;
        let name = match &l {
            Some(l) => match get(w, l.get("Material"))? {
                Some(m) => text(&m, "Name"),
                None => String::new(),
            },
            None => String::new(),
        };
        let name = crate::js::slice16(crate::js::trim(&name), 100);
        let t = match &l {
            Some(l) => number(l, "LayerThickness") * w.unit_mm,
            None => f64::NAN,
        };
        layers.push(Layer { mat: if name.is_empty() { t0("adopt.material") } else { name }, t });
    }
    if layers.is_empty() || layers.iter().any(|l| !(l.t >= 0.0)) || !(layers.iter().fold(0.0, |s, l| s + l.t) > 0.0) {
        return refuse("noLayers");
    }
    Ok(Layers { set, sense, layers })
}

/// `sameLayers(a, b)`
pub fn same_layers(a: &[Layer], b: &[Layer]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(l, o)| (l.t - o.t).abs() < 0.01 && l.mat == o.mat)
}
/// `keyOfGuid(g)`: the wall type key made from a GlobalId (every UTF-16 unit that is not a letter or digit is `_`).
pub fn key_of_guid(g: &str) -> String {
    let mut s = String::new();
    for c in g.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                s.push('_');
            }
        }
    }
    let s: String = s.chars().take(60).collect();
    format!("{ADOPTED_PREFIX}{s}")
}
/// `hash(s)`: FNV-1a over the UTF-16 units, base 36.
pub fn hash(s: &str) -> String {
    let mut h: u32 = 2_166_136_261;
    for u in s.encode_utf16() {
        h = (h ^ u32::from(u)).wrapping_mul(16_777_619);
    }
    to_base36(h)
}
fn to_base36(mut n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}

// ------------------------------------------------------------------------------------------------------- one wall

/// Drop repeated and collinear corners.
pub fn tidy(poly: &[V2]) -> Vec<V2> {
    let n = poly.len();
    let mut p: Vec<V2> = (0..n)
        .filter(|&i| m::hypot(poly[i][0] - poly[m::pv(i, n)][0], poly[i][1] - poly[m::pv(i, n)][1]) > 0.01)
        .map(|i| poly[i])
        .collect();
    let mut i: isize = 0;
    while p.len() > 3 && (i as usize) < p.len() {
        let k = i as usize;
        let len = p.len();
        let (a, b, c) = (p[m::pv(k, len)], p[k], p[m::nx(k, len)]);
        let l = m::hypot(c[0] - a[0], c[1] - a[1]);
        if l > 0.0 && ((c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])).abs() / l < 0.01 {
            p.remove(k);
            i = -1;
        }
        i += 1;
    }
    p
}
/// `samePlan(a, b)`: two footprints are the same: every corner of each has one of the other within [`TOL`].
pub fn same_plan(a: &[V2], b: &[V2]) -> bool {
    let (ta, tb) = (tidy(a), tidy(b));
    let near = |p: &V2, list: &[V2]| list.iter().any(|q| m::hypot(p[0] - q[0], p[1] - q[1]) <= TOL);
    ta.iter().all(|p| near(p, &tb)) && tb.iter().all(|p| near(p, &ta))
}

/// A wall profile: top and/or base line, `[s, z]` from the centre line's start and the lowest point.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub top: Option<Vec<V2>>,
    pub bottom: Option<Vec<V2>>,
}

/// An opening of a wall, as a box along its new centre line.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub id: Id,
    pub lp: Id,
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    pub y0: f64,
    pub y1: f64,
    pub item_id: Id,
}

/// Everything about one wall that the change needs.
#[derive(Clone, Debug)]
pub struct Info {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub storey: Id,
    pub a: V2,
    pub b: V2,
    pub len: f64,
    pub t: f64,
    pub height: f64,
    pub base: f64,
    pub profile: Option<Profile>,
    pub items: Vec<Id>,
    pub ext_side: &'static str,
    pub justification: &'static str,
    pub type_id: Option<Id>,
    pub layers: Vec<Layer>,
    pub set: Option<Id>,
    pub exterior: bool,
    pub foot: Vec<V2>,
    pub lp: Id,
    pub item_id: Id,
    pub rel: M4,
    pub openings: Vec<Opening>,
}

/// What `adoptable` found.
#[derive(Clone, Debug)]
pub enum Adoptable {
    Ok(Box<Info>),
    No(&'static str),
}

/// What `context(w)` collects once for all walls.
pub struct Ctx {
    pub storey_of: HashMap<u64, Id>,
    pub host: HostIndex,
    pub parts: HashSet<u64>,
}

/// `context(w)`
pub fn context(w: &W<'_>) -> R<Ctx> {
    let mut parts = HashSet::new();
    for rid in w.ids("IFCRELAGGREGATES") {
        let r = w.must(rid)?;
        let obj = r.a("RelatingObject").href().filter(|v| *v != 0.0 && !v.is_nan());
        if let Some(o) = obj
            && !r.a("RelatedObjects").hrefs().is_empty()
        {
            parts.insert(id_key(o));
        }
    }
    Ok(Ctx { storey_of: w.storey_of()?, host: w.host_index()?, parts })
}

/// `wallIds(w)`: every IfcWall, IfcWallStandardCase and IfcWallElementedCase.
pub fn wall_ids(w: &W<'_>) -> HashSet<u64> {
    ["IFCWALL", "IFCWALLSTANDARDCASE", "IFCWALLELEMENTEDCASE"].iter().flat_map(|c| w.ids(c)).map(id_key).collect()
}

fn inspect(w: &mut W<'_>, id: Id, ctx: &Ctx) -> F<Info> {
    let line = w.must(id)?;
    let guid = line.a("GlobalId").val_str().unwrap_or_default();
    if is_pinned(w, id) {
        return refuse("pinned");
    }
    let storey = ctx.storey_of.get(&id_key(id)).copied();
    let st_line = match storey {
        Some(s) => w.line(s)?,
        None => None,
    };
    if cls(st_line.as_ref()) != "IFCBUILDINGSTOREY" || !st_line.as_ref().is_some_and(|l| l.a("ObjectPlacement").truthy()) {
        return refuse("level");
    }
    let (Some(storey), Some(st_line)) = (storey, st_line) else { return refuse("level") };
    let lp = line.a("ObjectPlacement").href().filter(|v| *v != 0.0 && !v.is_nan());
    let Some(lp) = lp else { return refuse("level") };
    if cls(get(w, Some(&JV::H(lp)))?.as_ref()) != "IFCLOCALPLACEMENT" {
        return refuse("level");
    }
    if ctx.parts.contains(&id_key(id)) {
        return refuse("parts");
    }
    if !line.a("Representation").truthy() {
        return refuse("noBody");
    }
    let (p0, p1) = axis_ends(w, &line)?;
    let body = wall_body(w, &line)?;
    let st_lp = st_line.a("ObjectPlacement").href().ok_or_else(|| Fail::Js(JsErr("TypeError: placement".into())))?;
    let st_m = world(w, st_lp)?;
    let w_m = world(w, lp)?;
    let rel = mul4(&inv4j(&st_m)?, &w_m);
    if (st_m[10] - 1.0).abs() > 1e-6 {
        return refuse("level");
    }
    // in the level's axes
    let bottom: Vec<V3> = body.bottom.iter().map(|p| apply(&rel, *p)).collect();
    let top: Vec<V3> = body.top.iter().map(|p| apply(&rel, *p)).collect();
    let dir = turn(&rel, body.dir);
    let normal = turn(&rel, body.normal);
    if (turn(&rel, [0.0, 0.0, 1.0])[2] - 1.0).abs() > 1e-6 {
        return refuse("notVertical");
    }
    let q0 = apply(&rel, p0);
    let q1 = apply(&rel, p1);
    let l = m::hypot(q1[0] - q0[0], q1[1] - q0[1]);
    let u = [(q1[0] - q0[0]) / l, (q1[1] - q0[1]) / l];
    let n = [-u[1], u[0]];
    // the footprint in the axis' own frame: s along the wall, d to its left
    let s_of = |p: &[f64]| (gi(p, 0) - q0[0]) * u[0] + (gi(p, 1) - q0[1]) * u[1];
    let d_of = |p: &[f64]| (gi(p, 0) - q0[0]) * n[0] + (gi(p, 1) - q0[1]) * n[1];
    let all: Vec<V3> = bottom.iter().chain(top.iter()).copied().collect();
    let (base, height, foot, outline): (f64, f64, Vec<V2>, Option<Vec<V2>>);
    if (dir[2].abs() - 1.0).abs() <= 1e-6 && (normal[2].abs() - 1.0).abs() <= 1e-6 {
        let b = m::min_of(all.iter().map(|p| p[2]));
        base = b;
        height = m::max_of(all.iter().map(|p| p[2])) - b;
        foot = tidy(&bottom.iter().map(|p| [s_of(p), d_of(p)]).collect::<Vec<V2>>());
        outline = None;
    } else {
        // an elevation outline pushed straight through the wall, square to its faces
        let sideways = (dir[0] * n[0] + dir[1] * n[1]).abs();
        let square = (normal[0] * dir[0] + normal[1] * dir[1] + normal[2] * dir[2]).abs();
        if !body.clips.is_empty() || dir[2].abs() > 1e-6 || (sideways - 1.0).abs() > 1e-6 || (square - 1.0).abs() > 1e-6 {
            return refuse("notVertical");
        }
        let ol: Vec<V2> = bottom.iter().map(|p| [s_of(p), p[2]]).collect();
        let ss: Vec<f64> = ol.iter().map(|p| p[0]).collect();
        let zs: Vec<f64> = ol.iter().map(|p| p[1]).collect();
        let ds: Vec<f64> = all.iter().map(|p| d_of(p)).collect();
        let b = m::min_of(zs.iter().copied());
        base = b;
        height = m::max_of(zs.iter().copied()) - b;
        let (s_lo, s_hi) = (m::min_of(ss.iter().copied()), m::max_of(ss.iter().copied()));
        let (d_lo, d_hi) = (m::min_of(ds.iter().copied()), m::max_of(ds.iter().copied()));
        foot = vec![[s_lo, d_lo], [s_hi, d_lo], [s_hi, d_hi], [s_lo, d_hi]];
        outline = Some(ol);
    }
    if !(height > 1.0) {
        return refuse("noBody");
    }
    let y0 = m::min_of(foot.iter().map(|p| p[1]));
    let y1 = m::max_of(foot.iter().map(|p| p[1]));
    let t = y1 - y0;
    let yc = (y0 + y1) / 2.0;
    let type_id = type_rel(w, id)?;
    let mat = layers_of(w, id, type_id)?;
    if (mat.layers.iter().fold(0.0, |s, l| s + l.t) - t).abs() > TOL {
        return refuse("mismatch");
    }
    if y0 > TOL || y1 < -TOL || foot.len() > 6 {
        return refuse("mismatch");
    }
    // where the centre line ends: the node in the middle of an end when there is one, else half way along the cut
    let s_mid = foot.iter().fold(0.0, |s, p| s + p[0]) / foot.len() as f64;
    let end_of = |side: f64, axis_s: f64| -> F<f64> {
        let here: Vec<V2> = foot.iter().copied().filter(|p| (p[0] - s_mid) * side > 0.0).collect();
        if here.is_empty() || m::min_of(here.iter().map(|p| p[0])) - TOL > axis_s || m::max_of(here.iter().map(|p| p[0])) + TOL < axis_s {
            return refuse("mismatch");
        }
        if let Some(c) = here.iter().find(|p| (p[1] - yc).abs() <= TOL) {
            return Ok(c[0]);
        }
        let lo: Vec<&V2> = here.iter().filter(|p| (p[1] - y0).abs() <= TOL).collect();
        let hi: Vec<&V2> = here.iter().filter(|p| (p[1] - y1).abs() <= TOL).collect();
        if lo.len() != 1 || hi.len() != 1 || lo.len() + hi.len() != here.len() {
            return refuse("mismatch");
        }
        Ok((lo[0][0] + hi[0][0]) / 2.0)
    };
    let s_a = end_of(-1.0, 0.0)?;
    let s_b = end_of(1.0, l)?;
    if !(s_b - s_a >= 1.0) {
        return refuse("mismatch");
    }
    let plan = |s: f64, d: f64| -> V2 { [q0[0] + u[0] * s + n[0] * d, q0[1] + u[1] * s + n[1] * d] };
    let a = plan(s_a, yc);
    let b = plan(s_b, yc);
    let len = s_b - s_a;
    let level = |p: V3| apply(&rel, p);
    let turned = |v: V3| turn(&rel, v);
    let shaped = shape_of(&foot, y0, y1, base, height, &body, outline.as_deref(), s_a, len, &level, &turned, &s_of, &d_of)?;
    // which side the first layer is on: the file's usage runs along the placement's own Y
    let mut ext_side = "left";
    if mat.sense != 0 {
        let yw = turn(&rel, [0.0, f64::from(mat.sense), 0.0]);
        ext_side = if yw[0] * n[0] + yw[1] * n[1] > 0.0 { "right" } else { "left" };
    }
    let justification = if yc.abs() <= TOL {
        "center"
    } else if (yc + t / 2.0).abs() <= TOL {
        "left"
    } else if (yc - t / 2.0).abs() <= TOL {
        "right"
    } else {
        "center"
    };
    let common = match w.read_pset(id, "Pset_WallCommon")? {
        Some(c) => c,
        None => match type_id {
            Some(ti) => type_common(w, ti)?.unwrap_or_default(),
            None => HashMap::new(),
        },
    };
    let exterior = match common.get("IsExternal") {
        Some(P::Bool(true)) => true,
        Some(P::Undef) | Some(P::Null) | None => false,
        Some(v) => is_true_text(&v.string()),
    };
    let openings = openings_of(w, ctx, id, &st_m, a, u, n, shaped.0, t)?;
    Ok(Info {
        id,
        guid,
        name: line.a("Name").text_or_empty(),
        storey,
        a,
        b,
        len,
        t,
        height: shaped.1,
        base: shaped.0,
        profile: shaped.2,
        items: body.items.clone(),
        ext_side,
        justification,
        type_id,
        layers: mat.layers,
        set: mat.set,
        exterior,
        foot: foot.iter().map(|p| plan(p[0], p[1])).collect(),
        lp,
        item_id: body.item_id,
        rel,
        openings,
    })
}

/// The wall's base, height and profile from its cuts or its elevation outline: heights above the lowest point, distances
/// from the centre line's start. A flat box has no profile. → (base, height, profile)
#[allow(clippy::too_many_arguments)]
fn shape_of(
    foot: &[V2],
    y0: f64,
    y1: f64,
    base: f64,
    height: f64,
    body: &WallBody,
    outline: Option<&[V2]>,
    s_a: f64,
    len: f64,
    level: &dyn Fn(V3) -> V3,
    turned: &dyn Fn(V3) -> V3,
    s_of: &dyn Fn(&[f64]) -> f64,
    d_of: &dyn Fn(&[f64]) -> f64,
) -> F<(f64, f64, Option<Profile>)> {
    let lines = if let Some(o) = outline {
        Some(outline_lines(o))
    } else if !body.clips.is_empty() {
        let mut clips = Vec::new();
        for c in &body.clips {
            let o = level(c.o);
            let mm = turned(c.n);
            if let Some(up) = c.up
                && (turned(up)[2].abs() - 1.0).abs() > 1e-6
            {
                return refuse("clipShape");
            }
            let zero = [0.0, 0.0];
            clips.push(Clip {
                o: [s_of(&o), d_of(&o), o[2]],
                n: [s_of(&mm) - s_of(&zero), d_of(&mm) - d_of(&zero), mm[2]],
                poly: c.poly.as_ref().map(|poly| {
                    poly.iter()
                        .map(|p| {
                            let q = level(*p);
                            [s_of(&q), d_of(&q)]
                        })
                        .collect()
                }),
            });
        }
        Some(clipped_lines(foot, y0, y1, base, base + height, &clips))
    } else {
        None
    };
    let Some(lines) = lines else { return Ok((base, height, None)) };
    let lines = match lines {
        Ok(l) => l,
        Err(e) => return refuse(e),
    };
    let low = m::min_of(lines.bottom.iter().map(|p| p[1]));
    let high = m::max_of(lines.top.iter().map(|p| p[1]));
    let h = high - low;
    let r3 = |v: f64| m::round(v * 1000.0) / 1000.0;
    let own = |line: &[V2], z: f64| -> Option<Vec<V2>> {
        let out: Vec<V2> = line.iter().map(|[s, v]| [r3(s - s_a), r3(v - low)]).collect();
        let flat = out.iter().all(|p| (p[1] - z).abs() <= 0.02);
        let first = out.first().map_or(f64::NAN, |p| p[0]);
        let last = out.last().map_or(f64::NAN, |p| p[0]);
        if flat && first <= 0.5 && last >= len - 0.5 { None } else { Some(out) }
    };
    let top = own(&lines.top, r3(h));
    let bottom = own(&lines.bottom, 0.0);
    let profile = if top.is_some() || bottom.is_some() { Some(Profile { top, bottom }) } else { None };
    Ok((low, h, profile))
}

/// `typeCommon(w, typeId)`: the type's own `Pset_WallCommon` as name → value.
fn type_common(w: &W<'_>, type_id: Id) -> F<Option<HashMap<String, P>>> {
    let Some(ty) = get(w, Some(&JV::H(type_id)))? else { return Ok(None) };
    for h in list(&ty, "HasPropertySets")? {
        let ps = get(w, Some(h))?;
        let name = ps.as_ref().map(|p| p.a("Name").val());
        if name.as_ref().and_then(|n| n.as_str()).as_deref() != Some("Pset_WallCommon") {
            continue;
        }
        let ps = need(ps)?;
        let mut out = HashMap::new();
        for x in list(&ps, "HasProperties")? {
            let p = get(w, Some(x))?;
            let (k, v) = match &p {
                Some(p) => (p.a("Name").val().string(), p.a("NominalValue").val()),
                None => ("null".to_string(), P::Null),
            };
            out.insert(k, v);
        }
        return Ok(Some(out));
    }
    Ok(None)
}

/// The openings of a wall as boxes along its new centre line.
#[allow(clippy::too_many_arguments)]
fn openings_of(w: &mut W<'_>, ctx: &Ctx, id: Id, st_m: &M4, a: V2, u: V2, n: V2, base: f64, t: f64) -> F<Vec<Opening>> {
    let mut out = Vec::new();
    for &oid in ctx.host.voids.get(&id_key(id)).map(Vec::as_slice).unwrap_or(&[]) {
        let line = w.must(oid)?;
        let lp = line.a("ObjectPlacement").href().filter(|v| *v != 0.0 && !v.is_nan());
        let Some(lp) = lp else { return refuse("opening") };
        if cls(get(w, Some(&JV::H(lp)))?.as_ref()) != "IFCLOCALPLACEMENT" {
            return refuse("opening");
        }
        let e = match extrusion(w, &line) {
            Ok(e) => e,
            Err(Fail::Refuse(_)) => return refuse("opening"),
            Err(x) => return Err(x),
        };
        let mx = mul4(&inv4j(st_m)?, &world(w, lp)?);
        let pts: Vec<V3> = e
            .bottom
            .iter()
            .chain(e.top.iter())
            .map(|p| {
                let q = apply(&mx, *p);
                [(q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1], (q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1], q[2] - base]
            })
            .collect();
        let lim: Vec<[f64; 2]> = (0..3).map(|i| [m::min_of(pts.iter().map(|p| p[i])), m::max_of(pts.iter().map(|p| p[i]))]).collect();
        // a plain box: every corner on a face pair, and it goes right through the wall
        if pts.len() != 8
            || pts.iter().any(|p| p.iter().enumerate().any(|(i, v)| (v - lim[i][0]).abs() > 0.5 && (v - lim[i][1]).abs() > 0.5))
        {
            return refuse("opening");
        }
        let [[s0, s1], [d0, d1], [z0, z1]] = [lim[0], lim[1], lim[2]];
        if d0 > -t / 2.0 + 0.5 || d1 < t / 2.0 - 0.5 || !(s1 - s0 > 1.0) || !(z1 - z0 > 1.0) {
            return refuse("opening");
        }
        out.push(Opening { id: oid, lp, offset: s0, width: s1 - s0, sill: z0, height: z1 - z0, y0: d0, y1: d1, item_id: e.item_id });
    }
    Ok(out)
}

/// `adoptable(w, guid)`: the wall on its own (its joins are not looked at).
pub fn adoptable(w: &mut W<'_>, guid: &str) -> R<Adoptable> {
    let id = w.by_guid(guid)?;
    let Some(id) = id.filter(|i| wall_ids(w).contains(&id_key(*i))) else { return Ok(Adoptable::No("missing")) };
    let res = context(w).map_err(Fail::Js).and_then(|ctx| inspect(w, id, &ctx));
    Ok(match res {
        Ok(info) => Adoptable::Ok(Box::new(info)),
        Err(Fail::Refuse(r)) => Adoptable::No(r),
        Err(Fail::Js(_)) => Adoptable::No("faceted"),
    })
}

/// `fixedWallsOn(w, storeyGuid)`: the walls of a level that are not editable yet (GlobalIds).
pub fn fixed_walls_on(w: &mut W<'_>, storey_guid: &str) -> R<Vec<String>> {
    let st = w.by_guid(storey_guid)?;
    let so = w.storey_of()?;
    let done: HashSet<u64> = read_walls(w, None)?.iter().map(|x| id_key(x.id)).collect();
    let mut ids: Vec<Id> = Vec::new();
    for c in ["IFCWALL", "IFCWALLSTANDARDCASE", "IFCWALLELEMENTEDCASE"] {
        for id in w.ids(c) {
            if !ids.iter().any(|x| id_key(*x) == id_key(id)) {
                ids.push(id);
            }
        }
    }
    let mut out = Vec::new();
    for id in ids {
        if so.get(&id_key(id)).copied().map(id_key) == st.map(id_key) && st.is_some() && !done.contains(&id_key(id)) {
            out.push(w.guid_of(id)?.unwrap_or_default());
        }
    }
    Ok(out)
}

// -------------------------------------------------------------------------------------------------------- writing

/// `hang(w, lp, parent, M)`: a placement moved under `parent`, staying at `M` (its world matrix, mm).
pub fn hang(w: &mut W<'_>, lp: Id, parent: Id, mx: &M4) -> R<()> {
    let pw = world(w, parent)?;
    let r = mul4(&inv4j(&pw)?, mx);
    let axis = w.axis_frame([r[12], r[13], r[14]], [r[8], r[9], r[10]], [r[0], r[1], r[2]])?;
    let mut l = w.touch(lp)?;
    l.set("PlacementRelTo", JV::H(parent));
    l.set("RelativePlacement", JV::H(axis));
    w.write(&mut l)
}

/// How many products hold each shape, and how many shapes hold each representation (`sharing(w)`).
#[derive(Clone, Debug, Default)]
pub struct Shared {
    pub shapes: HashMap<u64, usize>,
    pub reps: HashMap<u64, usize>,
    /// placements that are not one element's own (`sharedPlacements`)
    pub placements: HashSet<u64>,
}

/// `sharing(w)`
pub fn sharing(w: &W<'_>) -> R<Shared> {
    let mut s = Shared::default();
    let mut shape_ids: Vec<Id> = Vec::new();
    for id in w.api.ids("IFCPRODUCT", true) {
        if let Some(sh) = w.line(id)?.and_then(|l| l.a("Representation").href()) {
            let c = s.shapes.entry(id_key(sh)).or_insert(0);
            if *c == 0 {
                shape_ids.push(sh);
            }
            *c += 1;
        }
    }
    for sh in shape_ids {
        if let Some(l) = w.line(sh)? {
            for h in l.a("Representations").hrefs() {
                *s.reps.entry(id_key(h)).or_insert(0) += 1;
            }
        }
    }
    for id in w.ids("IFCREPRESENTATIONMAP") {
        if let Some(r) = w.line(id)?.and_then(|l| l.a("MappedRepresentation").href()) {
            *s.reps.entry(id_key(r)).or_insert(0) += 2;
        }
    }
    s.placements = shared_placements(w)?;
    Ok(s)
}

/// `sharedPlacements(w)`: placements used by more than one object, and every placement a level stands on (its chain up through
/// PlacementRelTo). Never re-hung in place.
pub fn shared_placements(w: &W<'_>) -> R<HashSet<u64>> {
    let mut used: Vec<(Id, usize)> = Vec::new();
    for id in w.api.ids("IFCPRODUCT", true) {
        if let Some(h) = w.line(id)?.and_then(|l| l.a("ObjectPlacement").href()).filter(|v| *v != 0.0 && !v.is_nan()) {
            match used.iter_mut().find(|u| id_key(u.0) == id_key(h)) {
                Some(u) => u.1 += 1,
                None => used.push((h, 1)),
            }
        }
    }
    let mut out: HashSet<u64> = used.iter().filter(|u| u.1 > 1).map(|u| id_key(u.0)).collect();
    for id in w.ids("IFCBUILDINGSTOREY") {
        let mut seen: HashSet<u64> = HashSet::new();
        let mut lp = w.must(id)?.a("ObjectPlacement").href().filter(|v| *v != 0.0 && !v.is_nan());
        while let Some(h) = lp {
            if !seen.insert(id_key(h)) {
                break;
            }
            out.insert(id_key(h));
            lp = w.line(h)?.and_then(|l| l.a("PlacementRelTo").href()).filter(|v| *v != 0.0 && !v.is_nan());
        }
    }
    Ok(out)
}

/// What `release` took off a product: the styles its body item had, and the presentation layers it was on.
#[derive(Clone, Debug, Default)]
pub struct Was {
    pub styles: Vec<JV>,
    pub layers: Vec<(Id, String)>,
}

fn styled_of(w: &W<'_>, item: Id) -> R<Vec<Id>> {
    let mut out = Vec::new();
    for sid in w.ids("IFCSTYLEDITEM") {
        if w.line(sid)?.and_then(|l| l.a("Item").href()).is_some_and(|it| id_key(it) == id_key(item)) {
            out.push(sid);
        }
    }
    Ok(out)
}

/// `release(w, id, itemId, shared, chain)`: take a product's shape off it without deleting what others may use: its
/// own representations go when no other shape holds them (a presentation layer lets go of them first); the geometry
/// lines stay. → the styles its body item had, and the layers.
pub fn release(w: &mut W<'_>, id: Id, item_id: Id, shared: &Shared, chain: &[Id]) -> R<Was> {
    let mut styles = Vec::new();
    for &i in chain {
        for s in styled_of(w, i)? {
            if let Some(st) = w.line(s)?.map(|l| l.a("Styles").clone()).filter(JV::truthy) {
                styles.push(st);
            }
        }
    }
    let line = w.must(id)?;
    let shape_id = line.a("Representation").href();
    let mut layers: Vec<(Id, String)> = Vec::new();
    if let Some(shape_id) = shape_id {
        let mine = reps(w, &line)?;
        for lid in w.api.ids("IFCPRESENTATIONLAYERASSIGNMENT", true) {
            let l = w.must(lid)?;
            let items = l.a("AssignedItems").hrefs();
            for r in &mine {
                if items.iter().any(|h| id_key(*h) == id_key(r.id) || id_key(*h) == id_key(item_id)) {
                    let ident = if r.ident.is_empty() { "Body".to_string() } else { r.ident.clone() };
                    match layers.iter_mut().find(|(k, _)| id_key(*k) == id_key(lid)) {
                        Some(e) => e.1 = ident,
                        None => layers.push((lid, ident)),
                    }
                }
            }
        }
        let mut l = w.touch(id)?;
        l.set("Representation", JV::Null);
        w.write(&mut l)?;
        if shared.shapes.get(&id_key(shape_id)).copied().unwrap_or(0) <= 1 {
            w.touch_only(shape_id)?;
            w.api.delete(shape_id);
            for r in &mine {
                if shared.reps.get(&id_key(r.id)).copied().unwrap_or(0) > 1 {
                    continue;
                }
                for (lid, _) in &layers {
                    let mut a = w.touch(*lid)?;
                    let kept: Vec<JV> = match w.must(*lid)?.a("AssignedItems") {
                        JV::L(v) => v.iter().filter(|h| h.href().map(id_key) != Some(id_key(r.id))).cloned().collect(),
                        _ => return Err(JsErr("TypeError: Cannot read properties of null (reading 'filter')".into())),
                    };
                    a.set("AssignedItems", JV::L(kept));
                    w.write(&mut a)?;
                }
                w.touch_only(r.id)?;
                w.api.delete(r.id);
            }
        }
    }
    Ok(Was { styles, layers })
}

/// `dress(w, id, was)`: the new representations take the old body's colour and layer.
pub fn dress(w: &mut W<'_>, id: Id, was: &Was) -> R<()> {
    let line = w.must(id)?;
    let now = reps(w, &line)?;
    let body = now.iter().find(|r| r.ident == "Body");
    if let Some(body) = body
        && !was.styles.is_empty()
    {
        let first = body.line.as_ref().and_then(|l| l.a("Items").hrefs().first().copied());
        let Some(first) = first else { return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'value')".into())) };
        w.make("IFCSTYLEDITEM", vec![JV::H(first), was.styles[0].clone(), JV::Null])?;
    }
    for (lid, ident) in &was.layers {
        let Some(r) = now.iter().find(|x| &x.ident == ident).or(body) else { continue };
        let mut a = w.touch(*lid)?;
        let mut items: Vec<JV> = match a.a("AssignedItems") {
            JV::L(v) => v.clone(),
            _ => Vec::new(),
        };
        items.push(JV::H(r.id));
        a.set("AssignedItems", JV::L(items));
        w.write(&mut a)?;
    }
    Ok(())
}

/// `unshare(w, id, name)`: a set this wall shares with others becomes its own copy (with its own lines), so editing the
/// wall leaves theirs alone.
pub fn unshare(w: &mut W<'_>, id: Id, name: &str) -> R<()> {
    let Some((d, rel_id, _)) = w.def_named(id, name)? else { return Ok(()) };
    let rel = w.must(rel_id)?;
    if rel.a("RelatedObjects").hrefs().len() < 2 {
        return Ok(());
    }
    let mut copy = w.must(d)?;
    let lines = if copy.a("HasProperties").truthy() { "HasProperties" } else { "Quantities" };
    let mut fresh_list = Vec::new();
    for h in list(&copy, lines).map_err(|_| JsErr("TypeError: is not a function".into()))?.to_vec() {
        let src = h.href().unwrap_or(f64::NAN);
        let mut e = w.must(src)?;
        e.id = -1.0;
        w.write(&mut e)?;
        w.adopt(e.id)?;
        fresh_list.push(JV::H(e.id));
    }
    copy.set(lines, JV::L(fresh_list));
    copy.id = -1.0;
    copy.set("GlobalId", w.guid());
    w.write(&mut copy)?;
    w.adopt(copy.id)?;
    let mut l = w.touch(rel_id)?;
    let rest: Vec<JV> = match l.a("RelatedObjects") {
        JV::L(v) => v.iter().filter(|h| h.href().map(id_key) != Some(id_key(id))).cloned().collect(),
        _ => Vec::new(),
    };
    l.set("RelatedObjects", JV::L(rest));
    w.write(&mut l)?;
    w.relate(id, copy.id)?;
    w.clear_defs();
    Ok(())
}

// --------------------------------------------------------------------------------------------------------- the type

/// What `typePlan` chose for a wall: the type key, and either the type that is there already (`have`, with the file's own
/// type line when it has one) or the recipe to write.
#[derive(Clone, Debug, PartialEq)]
pub struct TypePlan {
    pub key: String,
    pub have: bool,
    pub type_id: Option<Id>,
    pub recipe: Option<serde_json::Value>,
}

fn recipe_layers(recipe: &serde_json::Value) -> Vec<Layer> {
    recipe
        .get("layers")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .map(|l| Layer {
                    mat: l.get("mat").map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_string)).unwrap_or_default(),
                    t: l.get("t").and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `typePlan(w, info, planned)`: the wall type key and recipe for these layers on this type. `planned`: recipes chosen earlier
/// in the same run.
fn type_plan(w: &mut W<'_>, info: &Info, planned: &mut Vec<(String, serde_json::Value)>) -> F<TypePlan> {
    use crate::draw::wall_assemblies::{read_assemblies, read_assembly_records, validate_assembly};
    use crate::draw::walls::WALLTYPE_PSET;
    let key;
    let mut base = String::new();
    if let Some(type_id) = info.type_id {
        let line = get(w, Some(&JV::H(type_id)))?;
        if cls(line.as_ref()) != "IFCWALLTYPE" {
            return refuse("type");
        }
        let line = need(line)?;
        base = crate::js::trim(&text(&line, "Name")).to_string();
        let have = read_assembly_records(w, "wall")?.into_iter().find(|r| id_key(r.id) == id_key(type_id));
        if let Some(have) = have {
            if have.issue.is_some() || !same_layers(&have.recipe.as_ref().map(recipe_layers).unwrap_or_default(), &info.layers) {
                return refuse("type");
            }
            return Ok(TypePlan { key: have.key.string(), have: true, type_id: None, recipe: None });
        }
        for h in line.a("HasPropertySets").hrefs() {
            if get(w, Some(&JV::H(h)))?.is_some_and(|l| l.a("Name").val_str().as_deref() == Some(WALLTYPE_PSET)) {
                return refuse("type");
            }
        }
        key = key_of_guid(&text(&line, "GlobalId"));
        if let Some((_, chosen)) = planned.iter().find(|p| p.0 == key) {
            if !same_layers(&recipe_layers(chosen), &info.layers) {
                return refuse("type");
            }
            return Ok(TypePlan { key, have: false, type_id: None, recipe: Some(chosen.clone()) });
        }
    } else {
        let total = info.layers.iter().fold(0.0, |s, l| s + l.t);
        let layers: Vec<serde_json::Value> =
            info.layers.iter().map(|l| serde_json::json!({ "mat": l.mat, "t": crate::js::jn(l.t) })).collect();
        let h = hash(&crate::libitem::js_stringify(&serde_json::json!([layers, info.exterior])));
        key = key_of_guid(&format!("t{}-{}", crate::js::num_str(m::round(total * 10.0)), h));
        if let Some(have) = read_assemblies(w, "wall")?.into_iter().find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key) {
            return Ok(TypePlan { key, have: true, type_id: Some(have.id), recipe: None });
        }
        if let Some((_, chosen)) = planned.iter().find(|p| p.0 == key) {
            return Ok(TypePlan { key, have: false, type_id: None, recipe: Some(chosen.clone()) });
        }
    }
    let mut core = 0usize;
    for (i, l) in info.layers.iter().enumerate() {
        if l.t > info.layers.get(core).map_or(f64::NEG_INFINITY, |c| c.t) {
            core = i;
        }
    }
    let total = m::round(info.layers.iter().fold(0.0, |s, l| s + l.t) * 10.0) / 10.0;
    let name = if base.is_empty() { crate::draw::tr::t("adopt.typename", &[("t", &crate::js::num_str(total))]) } else { base };
    let input = serde_json::json!({
        "version": 1, "key": key, "name": crate::js::slice16(&name, 100), "exterior": info.exterior,
        "layers": info.layers.iter().enumerate().map(|(i, l)| serde_json::json!({
            "mat": l.mat, "t": crate::js::jn(l.t), "function": if i == core { "structure" } else { "finish" }, "core": i == core,
        })).collect::<Vec<_>>(),
    });
    let recipe = validate_assembly(&input).map_err(|e| Fail::Js(JsErr::from(e)))?;
    planned.push((key.clone(), recipe.clone()));
    Ok(TypePlan { key, have: false, type_id: None, recipe: Some(recipe) })
}

// ------------------------------------------------------------------------------------------------------------ the joins

/// A wall to convert with what the plan decided for it: its type and which of its ends are not joined.
#[derive(Clone, Debug)]
pub struct Convert {
    pub info: Info,
    pub ty: TypePlan,
    pub off: (bool, bool),
}

fn spec_of(
    key: &str,
    a: V2,
    b: V2,
    t: f64,
    bulge: f64,
    off: Option<Off>,
    ts: Option<f64>,
    te: Option<f64>,
    fix: Option<String>,
) -> WallSpec {
    WallSpec { key: key.to_string(), a, b, t, bulge, off, ts, te, fix }
}
fn off_of(o: (bool, bool)) -> Off {
    Off { a: o.0, b: o.1, ..Off::default() }
}

/// `joinCheck(have, cands)`: which of the candidates of one level come out of the join solver as they are: sets `off` on each kept
/// one; → the indexes (into `cands`) of the refused, in the order they were refused.
fn join_check(have: &[&ModelWall], cands: &mut [Convert]) -> Vec<usize> {
    let mut bad: Vec<usize> = Vec::new();
    let old: Vec<WallSpec> = have.iter().map(|x| x.spec()).collect();
    let before = wall_outlines(&old, 1.0, None);
    let free = [(false, false), (true, false), (false, true), (true, true)];
    let mut live: Vec<usize> = (0..cands.len()).collect();
    for c in cands.iter_mut() {
        c.off = free[0];
    }
    let run = |cands: &[Convert], live: &[usize]| -> crate::js::OMap<String, Option<Outline>> {
        let mut specs = old.clone();
        for &i in live {
            if let Some(c) = cands.get(i) {
                let x = &c.info;
                specs.push(spec_of(&x.guid, x.a, x.b, x.t, 0.0, Some(off_of(c.off)), None, None, None));
            }
        }
        wall_outlines(&specs, 1.0, None)
    };
    let plan_of = |out: &crate::js::OMap<String, Option<Outline>>, key: &str| -> Vec<V2> {
        out.get(&key.to_string()).cloned().flatten().map(|o| o.poly).unwrap_or_default()
    };
    let fits = |out: &crate::js::OMap<String, Option<Outline>>, c: &Convert| same_plan(&plan_of(out, &c.info.guid), &c.info.foot);
    for _round in 0..cands.len() * 2 + 2 {
        let mut out = run(cands, &live);
        let mut changed = false;
        for &i in &live.clone() {
            let Some(c) = cands.get(i) else { continue };
            if fits(&out, c) {
                continue;
            }
            let was = c.off;
            let mut found = false;
            for off in free {
                if let Some(c) = cands.get_mut(i) {
                    c.off = off;
                }
                if cands.get(i).is_some_and(|c| fits(&run(cands, &live), c)) {
                    found = true;
                    break;
                }
            }
            if !found {
                if let Some(c) = cands.get_mut(i) {
                    c.off = was;
                }
            } else {
                out = run(cands, &live);
                changed = true;
            }
        }
        // the walls that already are editable must keep their corners too
        for h in have {
            let hold = plan_of(&before, &h.base.guid);
            if same_plan(&plan_of(&out, &h.base.guid), &hold) {
                continue;
            }
            for &i in &live {
                let Some(c) = cands.get_mut(i) else { continue };
                let near = |p: V2| [h.base.a, h.base.b].iter().any(|q| m::hypot(q[0] - p[0], q[1] - p[1]) <= TOL);
                let off = (c.off.0 || near(c.info.a), c.off.1 || near(c.info.b));
                if off != c.off {
                    c.off = off;
                    changed = true;
                }
            }
            out = run(cands, &live);
            if !same_plan(&plan_of(&out, &h.base.guid), &hold) {
                let pick = live.iter().copied().find(|&i| {
                    cands.get(i).is_some_and(|x| {
                        [x.info.a, x.info.b]
                            .iter()
                            .any(|p| [h.base.a, h.base.b].iter().any(|q| m::hypot(p[0] - q[0], p[1] - q[1]) <= m::max(x.info.t, h.base.t)))
                    })
                });
                if let Some(i) = pick {
                    live.retain(|&x| x != i);
                    bad.push(i);
                    changed = true;
                    out = run(cands, &live);
                }
            }
        }
        if changed {
            continue;
        }
        let wrong = live.iter().copied().find(|&i| cands.get(i).is_some_and(|c| !fits(&out, c)));
        let Some(i) = wrong else { break };
        live.retain(|&x| x != i);
        bad.push(i);
    }
    bad
}

/// A wall `adoptPlan` refused.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub guid: String,
    pub name: String,
    pub reason: &'static str,
}
/// What `adoptPlan` decided.
#[derive(Clone, Debug)]
pub struct Plan {
    pub convert: Vec<Convert>,
    pub refused: Vec<Refused>,
    pub already: Vec<String>,
}

/// `adoptPlan(w, guids)`: which walls can be converted (with the type and the joins each gets), which are refused and why, and
/// which are tool-made walls already.
pub fn adopt_plan(w: &mut W<'_>, guids: &[String]) -> R<Plan> {
    let ctx = context(w)?;
    let walls = wall_ids(w);
    let have = read_model_walls(w, None)?;
    let done: HashSet<&str> = have.iter().map(|x| x.base.guid.as_str()).collect();
    let mut convert: Vec<Convert> = Vec::new();
    let mut refused: Vec<Refused> = Vec::new();
    let mut already: Vec<String> = Vec::new();
    let mut planned: Vec<(String, serde_json::Value)> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for guid in guids {
        if !seen.insert(guid.as_str()) {
            continue;
        }
        if done.contains(guid.as_str()) {
            already.push(guid.clone());
            continue;
        }
        let id = w.by_guid(guid)?.filter(|i| walls.contains(&id_key(*i)));
        let Some(id) = id else {
            refused.push(Refused { guid: guid.clone(), name: String::new(), reason: "missing" });
            continue;
        };
        let res =
            inspect(w, id, &ctx).and_then(|info| type_plan(w, &info, &mut planned).map(|ty| Convert { info, ty, off: (false, false) }));
        match res {
            Ok(c) => convert.push(c),
            Err(f) => {
                let name = w.line(id)?.map(|l| l.a("Name").text_or_empty()).unwrap_or_default();
                refused.push(Refused { guid: guid.clone(), name, reason: if let Fail::Refuse(r) = f { r } else { "faceted" } });
            }
        }
    }
    let mut storeys: Vec<Id> = Vec::new();
    for c in &convert {
        if !storeys.iter().any(|s| id_key(*s) == id_key(c.info.storey)) {
            storeys.push(c.info.storey);
        }
    }
    for st in storeys {
        let here: Vec<&ModelWall> = have.iter().filter(|x| x.base.storey.is_some_and(|s| id_key(s) == id_key(st))).collect();
        let idx: Vec<usize> = (0..convert.len()).filter(|&i| convert.get(i).is_some_and(|c| id_key(c.info.storey) == id_key(st))).collect();
        let mut group: Vec<Convert> = idx.iter().filter_map(|&i| convert.get(i).cloned()).collect();
        let bad = join_check(&here, &mut group);
        for (k, &i) in idx.iter().enumerate() {
            if let (Some(c), Some(g)) = (convert.get_mut(i), group.get(k)) {
                c.off = g.off;
            }
        }
        let gone: Vec<String> = bad.iter().filter_map(|&k| group.get(k).map(|c| c.info.guid.clone())).collect();
        for g in bad.iter().filter_map(|&k| group.get(k)) {
            refused.push(Refused { guid: g.info.guid.clone(), name: g.info.name.clone(), reason: "join" });
        }
        convert.retain(|c| !gone.contains(&c.info.guid));
    }
    Ok(Plan { convert, refused, already })
}

// ----------------------------------------------------------------------------------------------------------- writing a type

/// `writeType(w, c)`: the wall's type gets our recipe (made when the wall had none); the wall keeps its own material, with the side
/// its layers run from → the type key.
pub fn write_type(w: &mut W<'_>, c: &Convert) -> R<String> {
    use crate::draw::wall_assemblies::read_assemblies;
    use crate::draw::walls::WALLTYPE_PSET;
    use crate::draw::writer::{round6, row};
    let key = c.ty.key.clone();
    let info = &c.info;
    let mut type_id = info.type_id;
    // (`c.typeId` of the JS is the file's own type line; the plan's `typeId` is the one already holding the recipe)
    if type_id.is_none() {
        let recipe = c.ty.recipe.clone().unwrap_or(serde_json::Value::Null);
        type_id = read_assemblies(w, "wall")?.into_iter().find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key).map(|r| r.id);
        if type_id.is_none() {
            let name =
                recipe.get("name").map_or_else(|| "undefined".to_string(), |n| n.as_str().map_or_else(|| n.to_string(), str::to_string));
            let g = w.guid();
            let oh = w.owner_history();
            let n1 = w.l(&name);
            let n2 = w.l(&name);
            let id = w.make("IFCWALLTYPE", vec![g, oh, n1, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, n2, JV::e("STANDARD")])?;
            let gid = w.guid_of(id)?.unwrap_or_default();
            w.note_guid(&gid, id);
            type_id = Some(id);
        }
        if let Some(t) = type_id {
            w.relate_type(info.id, t)?;
        }
    }
    let Some(type_id) = type_id else { return Err(JsErr("TypeError: type is undefined".into())) };
    let set = info.set;
    if w.material_rel(type_id)?.is_none() {
        let Some(set) = set else { return Err(JsErr("TypeError: Cannot read properties of undefined".into())) };
        w.associate_material(type_id, set)?;
    }
    if !read_assemblies(w, "wall")?.iter().any(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key) {
        let recipe = c.ty.recipe.clone().unwrap_or(serde_json::Value::Null);
        let rows = vec![
            row("Key", "IFCIDENTIFIER", P::s(&key)),
            row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(info.t)))),
            row("Recipe", "IFCTEXT", P::s(&crate::libitem::js_stringify(&recipe))),
        ];
        let ps = w.pset(WALLTYPE_PSET, &rows)?;
        let mut l = w.touch(type_id)?;
        let mut sets = match l.a("HasPropertySets") {
            JV::L(v) => v.clone(),
            _ => Vec::new(),
        };
        sets.push(JV::H(ps));
        l.set("HasPropertySets", JV::L(sets));
        w.write(&mut l)?;
    }
    let right = info.ext_side == "right";
    let Some(set) = set else { return Err(JsErr("TypeError: Cannot read properties of undefined".into())) };
    let mut args = vec![
        JV::H(set),
        JV::e("AXIS2"),
        JV::e(if right { "POSITIVE" } else { "NEGATIVE" }),
        JV::Num(round6(w.u(if right { -info.t / 2.0 } else { info.t / 2.0 }))),
    ];
    if w.v4 {
        args.push(JV::Null);
    }
    let usage = w.make("IFCMATERIALLAYERSETUSAGE", args)?;
    match w.material_rel(info.id)? {
        Some((rel, _)) => {
            let mut r = w.touch(rel)?;
            let rest: Vec<JV> = match r.a("RelatedObjects") {
                JV::L(v) => v.iter().filter(|h| h.href() != Some(info.id)).cloned().collect(),
                _ => return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'filter')".into())),
            };
            if rest.is_empty() {
                r.set("RelatingMaterial", JV::H(usage));
                w.write(&mut r)?;
            } else {
                r.set("RelatedObjects", JV::L(rest));
                w.write(&mut r)?;
                w.associate_material(info.id, usage)?;
            }
        }
        None => {
            w.associate_material(info.id, usage)?;
        }
    }
    Ok(key)
}

/// `thicker(w, guid, mm)`: the recipe of a converted wall made `mm` thick: the thickest layer changed, the others kept (an
/// existing type of that size is used as it is).
pub fn thicker(w: &mut W<'_>, guid: &str, mm: f64) -> R<serde_json::Value> {
    use crate::draw::wall_assemblies::read_assemblies;
    use serde_json::Value as J;
    let fail = || JsErr("model.err.thin".into());
    let walls = read_model_walls(w, None)?;
    let Some(assembly) = walls.iter().find(|x| x.base.guid == guid).and_then(|x| x.assembly.clone()) else { return Err(fail()) };
    let Some(J::Array(raw)) = assembly.get("layers") else {
        return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'map')".into()));
    };
    let mut layers: Vec<J> = raw.clone();
    let lt = |l: &J| l.get("t").and_then(J::as_f64).unwrap_or(f64::NAN);
    let mut thick = 0usize;
    for (i, l) in layers.iter().enumerate() {
        if lt(l) > layers.get(thick).map_or(f64::NEG_INFINITY, lt) {
            thick = i;
        }
    }
    let rest = layers.iter().enumerate().fold(0.0, |s, (i, l)| s + if i == thick { 0.0 } else { lt(l) });
    let size = m::round(mm * 10.0) / 10.0;
    if !(size > rest + 1.0 && size <= 2000.0) {
        return Err(fail());
    }
    if let Some(J::Object(o)) = layers.get_mut(thick) {
        o.insert("t".into(), crate::js::jn(m::round((size - rest) * 1e6) / 1e6));
    }
    let key0 = assembly.get("key").and_then(J::as_str).unwrap_or("");
    let key = crate::js::slice16(&format!("{}__{}", key0.split("__").next().unwrap_or(""), crate::js::num_str(size).replace('.', "_")), 85);
    if let Some(known) = read_assemblies(w, "wall")?.into_iter().find(|x| matches!(&x.key, P::Str(_)) && x.key.string() == key) {
        return Ok(known.recipe.unwrap_or(J::Null));
    }
    let Some(name) = assembly.get("name").and_then(J::as_str) else {
        return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'replace')".into()));
    };
    // name.replace(/ \([\d.]+ mm\)$/, '')
    let stripped = match name.strip_suffix(" mm)").and_then(|n| n.rsplit_once(" (")) {
        Some((head, num)) if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit() || c == '.') => head,
        _ => name,
    };
    let mut out = match &assembly {
        J::Object(o) => o.clone(),
        _ => serde_json::Map::new(),
    };
    out.insert("key".into(), J::from(key));
    out.insert("layers".into(), J::Array(layers));
    out.insert("name".into(), J::from(format!("{} ({} mm)", crate::js::slice16(stripped, 80), crate::js::num_str(size))));
    Ok(J::Object(out))
}

// ------------------------------------------------------------------------------------------------------------------ writing

/// `JSON.stringify` of a wall profile (`{ top?, bottom? }`, points `[s, z]`).
fn profile_json(p: &Profile) -> String {
    let line = |pts: &[V2]| {
        format!(
            "[{}]",
            pts.iter().map(|q| format!("[{},{}]", crate::js::num_str(q[0]), crate::js::num_str(q[1]))).collect::<Vec<_>>().join(",")
        )
    };
    let mut parts: Vec<String> = Vec::new();
    if let Some(t) = &p.top {
        parts.push(format!("\"top\":{}", line(t)));
    }
    if let Some(b) = &p.bottom {
        parts.push(format!("\"bottom\":{}", line(b)));
    }
    format!("{{{}}}", parts.join(","))
}

/// `writeWall(w, c, placements, shared)`: one planned wall written (its placement, its openings and what hangs on them, its type, its
/// values, its shape). `hooks` carries the Shape hooks the JavaScript reaches through `wallShapeHooks()` for a wall with a profile.
pub fn write_wall(
    w: &mut W<'_>,
    c: &Convert,
    placements: &HashMap<u64, Vec<Id>>,
    shared: &Shared,
    hooks: &mut crate::draw::wall_write::Hooks<'_>,
) -> R<()> {
    use crate::draw::wall_write::to_local3;
    let i = &c.info;
    let st_lp =
        w.must(i.storey)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined".into()))?;
    let ang = m::atan2(i.b[1] - i.a[1], i.b[0] - i.a[0]) * 180.0 / std::f64::consts::PI;
    let _ = to_local3;
    // where everything that hangs on the wall is now, before anything moves
    let holes: HashSet<u64> = i.openings.iter().map(|o| id_key(o.lp)).collect();
    let mine: Vec<Id> =
        if shared.placements.contains(&id_key(i.lp)) { Vec::new() } else { placements.get(&id_key(i.lp)).cloned().unwrap_or_default() };
    let mut others: Vec<(Id, M4)> = Vec::new();
    for lp in mine.into_iter().filter(|lp| !holes.contains(&id_key(*lp))) {
        others.push((lp, world(w, lp)?));
    }
    let hix = w.host_index()?;
    let mut fillers: Vec<Vec<(Id, M4, Id)>> = Vec::new();
    for o in &i.openings {
        let mut row = Vec::new();
        for f in hix.fills.get(&id_key(o.id)).cloned().unwrap_or_default() {
            let lp = w.must(f)?.a("ObjectPlacement").href().filter(|v| *v != 0.0);
            if let Some(lp) = lp {
                row.push((lp, world(w, lp)?, f));
            }
        }
        fillers.push(row);
    }
    let lp = w.place_at(Some(st_lp), i.a[0], i.a[1], i.base, ang)?;
    let mut line = w.touch(i.id)?;
    line.set("ObjectPlacement", JV::H(lp));
    w.write(&mut line)?;
    for (child, mx) in &others {
        hang(w, *child, lp, mx)?;
    }
    for (k, o) in i.openings.iter().enumerate() {
        let olp = w.place_at(Some(lp), o.offset, 0.0, o.sill, 0.0)?;
        let was = release(w, o.id, o.item_id, shared, &[o.item_id])?;
        let mut l = w.touch(o.id)?;
        l.set("ObjectPlacement", JV::H(olp));
        w.write(&mut l)?;
        let prof = w.profile(&[[0.0, o.y0], [o.width, o.y0], [o.width, o.y1], [0.0, o.y1]], None)?;
        let ex = w.extrude(prof, 0.0, o.height)?;
        let body = w.rep("body", "Body", "SweptSolid", &[ex])?;
        w.set_shape(o.id, &[body])?;
        dress(w, o.id, &was)?;
        w.upsert_pset(
            o.id,
            "CadCraft_Opening",
            &[
                row("Width", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(o.width)))),
                row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(o.height)))),
                row("Kind", "IFCIDENTIFIER", P::s(ADOPTED_KIND)),
                row("Through", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(i.t)))),
            ],
        )?;
        for (child, mx, f) in fillers.get(k).cloned().unwrap_or_default() {
            if !shared.placements.contains(&id_key(child)) {
                hang(w, child, olp, &mx)?;
                continue;
            }
            // the door or window shares its placement with other objects: it gets its own, theirs stays as it is
            let own = w.place_at(Some(olp), 0.0, 0.0, 0.0, 0.0)?;
            let mut filler = w.touch(f)?;
            filler.set("ObjectPlacement", JV::H(own));
            w.write(&mut filler)?;
            hang(w, own, olp, &mx)?;
        }
    }
    for name in PROPS_UNSHARE {
        unshare(w, i.id, name)?;
    }
    let key = write_type(w, c)?;
    let off = format!("{}{}", if c.off.0 { "a" } else { "" }, if c.off.1 { "b" } else { "" });
    let mut rows = vec![
        row("TypeKey", "IFCIDENTIFIER", P::s(&key)),
        row("Length", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(i.len)))),
        row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(i.t)))),
        row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(i.height)))),
        row("BaseOffset", "IFCLENGTHMEASURE", P::Num(round6(w.u(i.base)))),
        row("TopLevel", "IFCIDENTIFIER", P::s("")),
        row("TopOffset", "IFCLENGTHMEASURE", P::Num(0.0)),
        row("ExteriorSide", "IFCLABEL", P::s(i.ext_side)),
    ];
    if i.justification != "center" {
        rows.push(row("Justification", "IFCLABEL", P::s(i.justification)));
    }
    if !off.is_empty() {
        rows.push(row("JoinOff", "IFCIDENTIFIER", P::s(&off)));
    }
    w.upsert_pset(i.id, crate::draw::walls::WALL_PSET, &rows)?;
    let was = release(w, i.id, i.item_id, shared, &i.items)?;
    let mut wall = crate::draw::wall_write::plain_wall(i.id, &i.guid, i.a, i.b, i.len, i.t, i.height, i.base, Some(i.storey), lp);
    let outline = Outline { poly: i.foot.clone(), bulged: None, ends: None };
    if let Some(p) = &i.profile {
        let profile = profile_json(p);
        w.upsert_pset(i.id, crate::draw::walls::WALL_PSET, &[row("Profile", "IFCTEXT", P::s(&profile))])?;
        wall.shape = Some([profile, String::new(), String::new(), String::new()]);
        let Some(sh) = hooks.shape.as_mut() else {
            return Err(JsErr("TypeError: Cannot read properties of null (reading 'write')".into()));
        };
        let host = w.host_index()?;
        sh.write(w, &wall, &outline, &host, true)?;
    } else {
        let host = w.host_index()?;
        crate::draw::wall_write::write_wall_shape(w, &wall, &outline, &host)?;
    }
    dress(w, i.id, &was)
}

/// What `adoptWallsIn` hands back: `{ id?, ids, converted, refused }`.
#[derive(Clone, Debug)]
pub struct Adopted {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub converted: Vec<String>,
    pub refused: Vec<Refused>,
}

/// `adoptWallsIn(w, guids, { allowNone })`: the body of `adoptWalls` inside a running op.
pub fn adopt_walls_in(w: &mut W<'_>, guids: &[String], allow_none: bool, hooks: &mut crate::draw::wall_write::Hooks<'_>) -> R<Adopted> {
    let plan = adopt_plan(w, guids)?;
    if plan.convert.is_empty() && allow_none {
        return Ok(Adopted { id: None, ids: Vec::new(), converted: Vec::new(), refused: plan.refused });
    }
    if plan.convert.is_empty() {
        return Err(crate::draw::writer::key_err("model.err.adopt.none"));
    }
    let mut placements: HashMap<u64, Vec<Id>> = HashMap::new();
    let mut order: Vec<u64> = Vec::new();
    for lp in w.ids("IFCLOCALPLACEMENT") {
        let rel = w.must(lp)?.a("PlacementRelTo").href().filter(|v| *v != 0.0 && !v.is_nan());
        if let Some(rel) = rel {
            if !placements.contains_key(&id_key(rel)) {
                order.push(id_key(rel));
            }
            placements.entry(id_key(rel)).or_default().push(lp);
        }
    }
    let shared = sharing(w)?;
    for c in &plan.convert {
        write_wall(w, c, &placements, &shared, hooks)?;
    }
    let all = read_model_walls(w, None)?;
    let mut storeys: Vec<Id> = Vec::new();
    for c in &plan.convert {
        if !storeys.contains(&c.info.storey) {
            storeys.push(c.info.storey);
        }
    }
    for st in storeys {
        let here: Vec<ModelWall> = all.iter().filter(|x| x.base.storey == Some(st)).cloned().collect();
        crate::draw::wall_model::sync_joins(w, &here)?;
    }
    Ok(Adopted {
        id: plan.convert.first().map(|c| c.info.id),
        ids: plan.convert.iter().map(|c| c.info.id).collect(),
        converted: plan.convert.iter().map(|c| c.info.guid.clone()).collect(),
        refused: plan.refused,
    })
}

/// `adoptWalls(guids)` as an op.
pub fn adopt_walls(w: &mut W<'_>, ctx: &mut crate::draw::wall_ops::Ctx<'_>, guids: &[String]) -> R<Adopted> {
    crate::draw::wall_ops::op(w, ctx, |w, ctx| adopt_walls_in(w, guids, false, &mut ctx.wall))
}

/// `adoptedThickness(guid, mm)` as an op: a converted wall made `mm` thick (a type of its own recipe with the thickest layer changed).
pub fn adopted_thickness(
    w: &mut W<'_>,
    ctx: &mut crate::draw::wall_ops::Ctx<'_>,
    guid: &str,
    mm: f64,
) -> R<crate::draw::wall_ops::SavedAssembly> {
    let recipe = thicker(w, guid, mm)?;
    crate::draw::wall_ops::save_wall_assembly(w, ctx, &recipe, &[guid.to_string()])
}
