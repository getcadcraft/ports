//! model-workplane.js (BimCraft 0.17.0): the work plane and what is drawn on it: named reference planes, model lines and model text.
//! The mathematics of a plane and of a curve (workplane/plane.js, workplane/curve.js, the shared library) is here too, for the parts this
//! module stands on. The letters' outlines (workplane/glyphs.js, a font file read by the page) come in as `polys`.
//!
//! The JavaScript's refusals are catalog keys (`model.err.wp.*`); their `fill` parameters are not kept, as everywhere in this crate.

use std::collections::HashMap;

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::{JsErr, R, type_err};
use crate::draw::levels::read_levels;
use crate::draw::writer::{QRow, Row, W, inv4j, round_d, round6, row};
use crate::jsv::{self, get, num, sstr, truthy};
use crate::util::apply4;
use crate::wapi::{JV, P};

pub const WP_PSET: &str = "CadCraft_WorkPlane";
pub const REF_PSET: &str = "CadCraft_ReferencePlane";
pub const LINE_PSET: &str = "CadCraft_ModelLine";
pub const TEXT_PSET: &str = "CadCraft_ModelText";
const REF_TYPE: &str = "ReferencePlane";
const LINE_TYPE: &str = "ModelLine";
const TEXT_TYPE: &str = "ModelText";
pub const TEXT_DEFAULTS_HEIGHT: f64 = 300.0;
pub const TEXT_DEFAULTS_DEPTH: f64 = 50.0;
pub const TEXT_DEFAULTS_FONT: &str = "Liberation Sans";
/// the curves a model line can be
pub const KINDS: [&str; 3] = ["line", "polyline", "arc"];

fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}

// ------------------------------------------------------------------------------------------------------------ plane.js
type V3 = [f64; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    crate::draw::m::hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> Option<V3> {
    let l = len(a);
    if l > 1e-12 { Some([a[0] / l, a[1] / l, a[2] / l]) } else { None }
}
fn snap0(v: V3) -> V3 {
    let f = |c: f64| {
        if c.abs() < 1e-12 {
            0.0
        } else if (c.abs() - 1.0).abs() < 1e-12 {
            crate::draw::m::sign(c)
        } else {
            c
        }
    };
    [f(v[0]), f(v[1]), f(v[2])]
}

/// A plane: a point on it and three unit vectors, right-handed.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
}
impl Frame {
    pub fn to_json(&self) -> J {
        let v = |a: &V3| J::Array(a.iter().map(|c| jsv::jnum(*c)).collect());
        json!({ "o": v(&self.o), "x": v(&self.x), "y": v(&self.y), "n": v(&self.n) })
    }
    fn good(&self) -> bool {
        [self.o, self.x, self.y, self.n].iter().all(|v| v.iter().all(|c| c.is_finite()))
    }
}
/// `frame(o, n, xHint)`
pub fn frame(o: V3, n: V3, x_hint: Option<V3>) -> Option<Frame> {
    let nn = unit(n)?;
    let mut x = None;
    if let Some(h) = x_hint {
        x = unit(sub(h, mul(nn, dot(h, nn))));
    }
    let x = match x {
        Some(x) => x,
        None => {
            let h = cross([0.0, 0.0, 1.0], nn);
            let mut x = if len(h) > 1e-6 { unit(h)? } else { [1.0, 0.0, 0.0] };
            if len(h) <= 1e-6 && nn[2] < 0.0 {
                x = [1.0, 0.0, 0.0];
            }
            x
        }
    };
    let y = unit(cross(nn, x))?;
    Some(Frame { o, x: snap0(x), y: snap0(y), n: snap0(nn) })
}
/// `levelPlane(z)`
pub fn level_plane(z: f64) -> Frame {
    Frame { o: [0.0, 0.0, z], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }
}
/// `fromPlane(F, u, v, w)`
pub fn from_plane(f: &Frame, u: f64, v: f64, w: f64) -> V3 {
    [
        f.o[0] + f.x[0] * u + f.y[0] * v + f.n[0] * w,
        f.o[1] + f.x[1] * u + f.y[1] * v + f.n[1] * w,
        f.o[2] + f.x[2] * u + f.y[2] * v + f.n[2] * w,
    ]
}
/// `toPlane(F, p)`
pub fn to_plane(f: &Frame, p: V3) -> V3 {
    let d = sub(p, f.o);
    [dot(d, f.x), dot(d, f.y), dot(d, f.n)]
}

// ------------------------------------------------------------------------------------------------------------ curve.js
fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    crate::draw::m::hypot(a[0] - b[0], a[1] - b[1])
}
/// An arc: its centre, radius, start and end angles, the way round and the angle it sweeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Arc {
    pub c: [f64; 2],
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
    pub ccw: bool,
    pub sweep: f64,
}
impl Arc {
    pub fn to_json(&self) -> J {
        json!({ "c": [jsv::jnum(self.c[0]), jsv::jnum(self.c[1])], "r": jsv::jnum(self.r), "a0": jsv::jnum(self.a0), "a1": jsv::jnum(self.a1), "ccw": self.ccw, "sweep": jsv::jnum(self.sweep) })
    }
}
/// `arcThrough(a, m, b)`: the arc from a through m to b (None: the three are in line)
pub fn arc_through(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Option<Arc> {
    use crate::draw::m::{atan2, hypot, max};
    let (ax, ay, bx, by, cx, cy) = (a[0], a[1], m[0], m[1], b[0], b[1]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    let scale = max(max(d2(a, m), d2(m, b)), d2(a, b));
    if d.abs() < 1e-9 * scale * scale || scale < 1e-9 || d.is_nan() || scale.is_nan() {
        return None;
    }
    let ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
    let r = hypot(ax - ux, ay - uy);
    let ang = |p: [f64; 2]| atan2(p[1] - uy, p[0] - ux);
    let (a0, am, ab) = (ang(a), ang(m), ang(b));
    let tau = 2.0 * std::f64::consts::PI;
    let turn = |from: f64, to: f64| {
        let mut t = to - from;
        let mut guard = 0;
        while t < 0.0 && guard < 100 {
            t += tau;
            guard += 1;
        }
        guard = 0;
        while t >= tau && guard < 100 {
            t -= tau;
            guard += 1;
        }
        t
    };
    let ccw = turn(a0, am) < turn(a0, ab);
    let sweep = if ccw { turn(a0, ab) } else { tau - turn(a0, ab) };
    Some(Arc { c: [ux, uy], r, a0, a1: if ccw { a0 + sweep } else { a0 - sweep }, ccw, sweep })
}
/// `arcPoints(arc, chord)`
pub fn arc_points(arc: &Arc, chord: f64) -> Vec<[f64; 2]> {
    let step = 2.0 * (1.0 - chord.min(arc.r * 0.5) / arc.r).clamp(0.0, 1.0).acos();
    let n = (arc.sweep / if step != 0.0 && !step.is_nan() { step } else { 0.1 }).ceil().clamp(2.0, 720.0) as usize;
    (0..=n)
        .map(|i| {
            let t = arc.a0 + (arc.a1 - arc.a0) * (i as f64 / n as f64);
            [arc.c[0] + arc.r * crate::draw::m::cos(t), arc.c[1] + arc.r * crate::draw::m::sin(t)]
        })
        .collect()
}
/// `curveProblem(kind, pts)`: None, "short" or "inline"
pub fn curve_problem(kind: &str, pts: &[[f64; 2]]) -> Option<&'static str> {
    if pts.len() < if kind == "arc" { 3 } else { 2 } {
        return Some("short");
    }
    if kind == "arc" {
        return if d2(pts[0], pts[2]) < 1e-6 {
            Some("short")
        } else if arc_through(pts[0], pts[1], pts[2]).is_some() {
            None
        } else {
            Some("inline")
        };
    }
    let l: f64 = pts.windows(2).fold(0.0, |s, w| s + d2(w[0], w[1]));
    if l < 1e-6 { Some("short") } else { None }
}
/// `curvePoints(kind, pts, closed)`
pub fn curve_points(kind: &str, pts: &[[f64; 2]], closed: bool) -> Vec<[f64; 2]> {
    if kind == "arc" {
        if pts.len() < 3 {
            return pts.to_vec();
        }
        return match arc_through(pts[0], pts[1], pts[2]) {
            Some(a) => arc_points(&a, 2.0),
            None => vec![pts[0], pts[2]],
        };
    }
    let mut p = pts.to_vec();
    if closed && kind == "polyline" && p.len() > 2 {
        p.push(p[0]);
    }
    p
}
/// `curveLength(kind, pts, closed)`
pub fn curve_length(kind: &str, pts: &[[f64; 2]], closed: bool) -> f64 {
    if kind == "arc" && pts.len() >= 3 {
        return match arc_through(pts[0], pts[1], pts[2]) {
            Some(a) => a.r * a.sweep,
            None => d2(pts[0], pts[2]),
        };
    }
    let p = curve_points(kind, pts, closed);
    p.windows(2).fold(0.0, |s, w| s + d2(w[0], w[1]))
}

// ------------------------------------------------------------------------------------------------------------ frames
fn nz(p: Option<&P>) -> f64 {
    let v = p.map_or(f64::NAN, P::number);
    if v.is_finite() { v } else { 0.0 }
}
fn ps_text(ps: &HashMap<String, P>, k: &str) -> String {
    match ps.get(k) {
        Some(p) if p.truthy() => p.string(),
        _ => String::new(),
    }
}
/// `frameRows(w, F)`
pub fn frame_rows(w: &W<'_>, f: &Frame) -> Vec<Row> {
    let lm = |k: &str, v: f64| row(k, "IFCLENGTHMEASURE", P::Num(round_d(w.u(if v.is_nan() { 0.0 } else { v }), 6)));
    let r = |k: &str, v: f64| row(k, "IFCREAL", P::Num(round_d(if v.is_nan() { 0.0 } else { v }, 9)));
    vec![
        lm("OriginX", f.o[0]),
        lm("OriginY", f.o[1]),
        lm("OriginZ", f.o[2]),
        r("AxisX", f.x[0]),
        r("AxisY", f.x[1]),
        r("AxisZ", f.x[2]),
        r("NormalX", f.n[0]),
        r("NormalY", f.n[1]),
        r("NormalZ", f.n[2]),
    ]
}
/// `frameFrom(w, ps)`: a frame read back (None without one)
pub fn frame_from(unit_mm: f64, ps: Option<&HashMap<String, P>>) -> Option<Frame> {
    let ps = ps?;
    if !ps.contains_key("NormalX") || matches!(ps.get("NormalX"), Some(P::Undef)) {
        return None;
    }
    let n = |k: &str| nz(ps.get(k));
    frame(
        [n("OriginX") * unit_mm, n("OriginY") * unit_mm, n("OriginZ") * unit_mm],
        [n("NormalX"), n("NormalY"), n("NormalZ")],
        Some([n("AxisX"), n("AxisY"), n("AxisZ")]),
    )
}
/// `makeFrame(f.o, f.n, f.x)` of a spec `{ o, n, x }`; None when it makes none (the JavaScript's null), an error where it would throw
fn frame_of_spec(f: Option<&J>) -> R<Option<Frame>> {
    let Some(f) = f.filter(|x| truthy(Some(x))) else { return Ok(None) };
    let vec3 = |v: Option<&J>| -> R<V3> {
        match v {
            Some(J::Array(a)) => Ok([num(a.first()), num(a.get(1)), num(a.get(2))]),
            _ => Err(type_err("Cannot read properties of undefined (reading '0')")),
        }
    };
    let n = vec3(get(f, "n"))?;
    let o = vec3(get(f, "o"))?;
    let hint = match get(f, "x") {
        Some(h) if truthy(Some(h)) => Some(vec3(Some(h))?),
        _ => None,
    };
    Ok(frame(o, n, hint))
}
fn good_frame(f: &Option<Frame>) -> Option<&Frame> {
    f.as_ref().filter(|x| x.good())
}
/// the storey's axes: model mm → local
struct Local {
    si: [f64; 16],
}
impl Local {
    fn of(w: &mut W<'_>, storey: Id) -> R<Local> {
        let m = w.storey_world(storey)?;
        Ok(Local { si: inv4j(&m)? })
    }
    fn p(&self, p: V3) -> V3 {
        apply4(&self.si, p[0], p[1], p[2])
    }
    fn d(&self, v: V3) -> V3 {
        let q = apply4(&self.si, v[0], v[1], v[2]);
        let o = apply4(&self.si, 0.0, 0.0, 0.0);
        [q[0] - o[0], q[1] - o[1], q[2] - o[2]]
    }
}
/// `storeyForZ(w, z)`: the highest level at or under z (the lowest when z is under them all)
pub fn storey_for_z(w: &mut W<'_>, z: f64) -> R<Option<Id>> {
    let l = read_levels(w)?;
    let Some(first) = l.first() else { return Ok(None) };
    let mut best = first;
    for x in &l {
        if x.elevation <= z + 0.5 && x.elevation >= best.elevation {
            best = x;
        }
    }
    Ok(Some(best.id))
}
fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
fn storey_by_guid(w: &mut W<'_>, guid: Option<&J>) -> R<Id> {
    let g = match guid {
        Some(J::String(s)) => s.clone(),
        Some(J::Null) | None => String::new(),
        Some(o) => sstr(Some(o)),
    };
    match w.by_guid(&g)? {
        Some(id) => Ok(id),
        None => refuse("model.err.nolevel"),
    }
}
fn annotation(w: &mut W<'_>, guid: &str, name: &str, ty: &str, storey: Id) -> R<Id> {
    let sl = w.must(storey)?;
    let lp = match sl.a("ObjectPlacement").href() {
        Some(p) => p,
        None => return Err(type_err("Cannot read properties of undefined (reading 'value')")),
    };
    let pl = w.place_at(Some(lp), 0.0, 0.0, 0.0, 0.0)?;
    let (g, oh, nm, ot) = (w.gid_jv(guid), w.owner_history(), w.l(name), w.l(ty));
    let mut args = vec![g, oh, nm, JV::Null, ot, JV::H(pl), JV::Null];
    if is43(w) {
        args.push(JV::e("USERDEFINED"));
    }
    let id = w.make("IFCANNOTATION", args)?;
    w.note_guid(guid, id);
    w.contain(id, storey)?;
    Ok(id)
}
fn is43(w: &W<'_>) -> bool {
    w.api.schema_name().to_ascii_uppercase().starts_with("IFC4X3")
}
/// the annotations of one ObjectType
fn typed(w: &W<'_>, ty: &str) -> R<Vec<(Id, String)>> {
    let mut out = Vec::new();
    for id in w.ids("IFCANNOTATION") {
        let a = w.must(id)?;
        let ot = a.a("ObjectType").val_str().unwrap_or_default();
        if ot == ty {
            out.push((id, a.a("GlobalId").val_str().unwrap_or_default()));
        }
    }
    Ok(out)
}
/// What an operation here gives.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WpOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub guid: Option<String>,
    pub name: Option<String>,
    pub made: bool,
}
impl WpOut {
    pub fn to_json(&self) -> J {
        let mut o = json!({ "id": self.id, "ids": self.ids });
        if self.made {
            o["made"] = json!({});
        }
        if let Some(g) = &self.guid {
            o["guid"] = J::String(g.clone());
        }
        if let Some(n) = &self.name {
            o["name"] = J::String(n.clone());
        }
        o
    }
}

// ------------------------------------------------------------------------------------------------------------ the work plane
/// The work plane as read.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkPlane {
    pub kind: String,
    pub reference: String,
    pub label: String,
    pub frame: Frame,
}
impl WorkPlane {
    pub fn to_json(&self) -> J {
        json!({ "kind": self.kind, "ref": self.reference, "label": self.label, "frame": self.frame.to_json() })
    }
}
const WP_KINDS: [&str; 4] = ["level", "face", "reference", "line"];
/// `readWorkPlane(w)`
pub fn read_work_plane(w: &mut W<'_>) -> R<Option<WorkPlane>> {
    let Some(pj) = project(w) else { return Ok(None) };
    let ps = w.read_pset(pj, WP_PSET)?;
    let Some(f) = frame_from(w.unit_mm, ps.as_ref()) else { return Ok(None) };
    let ps = ps.unwrap_or_default();
    let kind = match ps.get("Kind") {
        Some(P::Str(s)) if WP_KINDS.contains(&&*s.lossy()) => s.lossy().into_owned(),
        _ => "face".to_string(),
    };
    Ok(Some(WorkPlane { kind, reference: ps_text(&ps, "Ref"), label: ps_text(&ps, "Label"), frame: f }))
}
/// `defaultWorkPlane(w)`: the lowest level's
pub fn default_work_plane(w: &mut W<'_>) -> R<WorkPlane> {
    let l = read_levels(w)?;
    let Some(first) = l.first() else {
        return Ok(WorkPlane { kind: "level".into(), reference: String::new(), label: String::new(), frame: level_plane(0.0) });
    };
    let mut low = first;
    for b in &l {
        if b.elevation < low.elevation {
            low = b;
        }
    }
    Ok(WorkPlane {
        kind: "level".into(),
        reference: low.guid.clone().unwrap_or_default(),
        label: low.name.clone(),
        frame: level_plane(low.elevation),
    })
}
/// `setWorkPlane({ kind, ref, label, frame })`
pub fn set_work_plane(w: &mut W<'_>, spec: &J) -> R<WpOut> {
    let f = frame_of_spec(get(spec, "frame")).ok();
    let f = f.flatten();
    if good_frame(&f).is_none() {
        return refuse("model.err.wp.plane");
    }
    let Some(pj) = project(w) else { return refuse("model.err.wp.plane") };
    let kind = match get(spec, "kind") {
        Some(J::String(k)) if WP_KINDS.contains(&k.as_str()) => k.clone(),
        _ => "face".to_string(),
    };
    let reference = match get(spec, "ref") {
        Some(r) if truthy(Some(r)) => sstr(Some(r)),
        _ => "-".to_string(),
    };
    let label = match get(spec, "label") {
        Some(r) if truthy(Some(r)) => sstr(Some(r)),
        _ => "-".to_string(),
    };
    let mut rows: Vec<Row> = vec![
        row("Kind", "IFCLABEL", P::s(&kind)),
        row("Ref", "IFCLABEL", P::s(&reference)),
        row("Label", "IFCLABEL", P::s(&crate::js::slice16(&label, 250))),
    ];
    if let Some(f) = f.as_ref() {
        rows.extend(frame_rows(w, f));
    }
    w.upsert_pset(pj, WP_PSET, &rows)?;
    Ok(WpOut::default())
}

// ------------------------------------------------------------------------------------------------------------ reference planes
/// A reference plane as read.
#[derive(Clone, Debug, PartialEq)]
pub struct RefPlane {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub name: String,
    pub frame: Frame,
    pub length: f64,
    pub height: f64,
    pub base: f64,
}
impl RefPlane {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "storey": self.storey, "name": self.name, "frame": self.frame.to_json(),
                "length": jsv::jnum(self.length), "height": jsv::jnum(self.height), "base": jsv::jnum(self.base) })
    }
}
/// `readRefPlanes(w)`
pub fn read_ref_planes(w: &mut W<'_>) -> R<Vec<RefPlane>> {
    let so = w.storey_of()?;
    let mut out = Vec::new();
    for (id, guid) in typed(w, REF_TYPE)? {
        let ps = w.read_pset(id, REF_PSET)?;
        let Some(f) = frame_from(w.unit_mm, ps.as_ref()) else { continue };
        let ps = ps.unwrap_or_default();
        let a = w.must(id)?;
        let name = match ps.get("Name") {
            Some(p) if p.truthy() => p.string(),
            _ => a.a("Name").val_str().unwrap_or_default(),
        };
        let mm = |k: &str| nz(ps.get(k)) * w.unit_mm;
        out.push(RefPlane {
            id,
            guid,
            storey: so.get(&cc_io_ifc::model::id_key(id)).copied(),
            name,
            frame: f,
            length: mm("Length"),
            height: mm("Height"),
            base: mm("Base"),
        });
    }
    Ok(out)
}
/// `refCorners(r)`
pub fn ref_corners(r: &RefPlane) -> [V3; 4] {
    [
        from_plane(&r.frame, 0.0, r.base, 0.0),
        from_plane(&r.frame, r.length, r.base, 0.0),
        from_plane(&r.frame, r.length, r.base + r.height, 0.0),
        from_plane(&r.frame, 0.0, r.base + r.height, 0.0),
    ]
}
fn curve_set(w: &mut W<'_>, curve: Id) -> R<Id> {
    let cs = w.make("IFCGEOMETRICCURVESET", vec![JV::L(vec![JV::H(curve)])])?;
    w.rep("Annotation", "Annotation", "GeometricCurveSet", &[cs])
}
fn write_ref(w: &mut W<'_>, r: &RefPlane) -> R<()> {
    let storey = r.storey.ok_or_else(|| type_err("Cannot read properties of null"))?;
    let lc = Local::of(w, storey)?;
    let c: Vec<V3> = ref_corners(r).iter().map(|p| lc.p(*p)).collect();
    let mut ring = c.clone();
    ring.push(c[0]);
    let pl = w.polyline3(&ring)?;
    let rep = curve_set(w, pl)?;
    w.set_shape(r.id, &[rep])?;
    let lm = |k: &str, v: f64| row(k, "IFCLENGTHMEASURE", P::Num(round_d(w.u(if v.is_nan() { 0.0 } else { v }), 6)));
    let mut rows: Vec<Row> = vec![row("Name", "IFCLABEL", P::s(&r.name))];
    rows.extend(frame_rows(w, &r.frame));
    rows.push(lm("Length", r.length));
    rows.push(lm("Height", r.height));
    rows.push(lm("Base", r.base));
    w.upsert_pset(r.id, REF_PSET, &rows)?;
    let mut line = w.touch(r.id)?;
    line.set("Name", w.l(&r.name));
    w.write(&mut line)
}
fn free_name(list: &[RefPlane], base: &str) -> String {
    let mut n = list.len() + 1;
    while n < 100000 {
        let s = format!("{base} {n}");
        if !list.iter().any(|x| x.name == s) {
            return s;
        }
        n += 1;
    }
    base.to_string()
}
/// `addRefPlane({ storey, name?, baseName?, frame, length, height, base, guid? })`
pub fn add_ref_plane(w: &mut W<'_>, spec: &J) -> R<WpOut> {
    let storey = storey_by_guid(w, get(spec, "storey"))?;
    let f = frame_of_spec(get(spec, "frame"))?;
    let length = num(get(spec, "length"));
    let Some(fr) = good_frame(&f).filter(|_| length >= 1.0) else { return refuse("model.err.wp.short") };
    let all = read_ref_planes(w)?;
    let mut name = match get(spec, "name") {
        Some(n) if truthy(Some(n)) => sstr(Some(n)),
        _ => String::new(),
    };
    if name.is_empty() {
        let base = match get(spec, "baseName") {
            Some(n) if truthy(Some(n)) => sstr(Some(n)),
            _ => "Reference plane".to_string(),
        };
        name = free_name(&all, &base);
    }
    if all.iter().any(|x| x.name == name) {
        return refuse("model.err.wp.name");
    }
    let given = get(spec, "guid").filter(|g| truthy(Some(g))).map(|g| sstr(Some(g)));
    let g = w.gid(given.as_deref());
    let id = annotation(w, &g, &name, REF_TYPE, storey)?;
    let height = num(get(spec, "height"));
    let base = num(get(spec, "base"));
    write_ref(
        w,
        &RefPlane {
            id,
            guid: g.clone(),
            storey: Some(storey),
            name: name.clone(),
            frame: fr.clone(),
            length,
            height: if height > 0.0 { height } else { 3000.0 },
            base: if base.is_finite() && base != 0.0 { base } else { 0.0 },
        },
    )?;
    Ok(WpOut { id: Some(id), ids: vec![id], guid: Some(g), name: Some(name), made: true })
}
/// `setRefPlaneIn(w, r)`: a reference plane written again, inside a running writer
pub fn set_ref_plane_in(w: &mut W<'_>, r: &RefPlane) -> R<Id> {
    write_ref(w, r)?;
    Ok(r.id)
}
/// `copyRefPlaneIn(w, like, guid, baseName)`
pub fn copy_ref_plane_in(w: &mut W<'_>, like: &RefPlane, guid: &str, base_name: Option<&str>) -> R<Id> {
    let name = free_name(&read_ref_planes(w)?, base_name.filter(|b| !b.is_empty()).unwrap_or(&like.name));
    let storey = like.storey.ok_or_else(|| type_err("Cannot read properties of null"))?;
    let id = annotation(w, guid, &name, REF_TYPE, storey)?;
    let mut n = like.clone();
    n.id = id;
    n.guid = guid.to_string();
    n.name = name;
    write_ref(w, &n)?;
    Ok(id)
}
/// `changeRefPlane(guid, ch)`: ch may hold name, frame, length, height, base
pub fn change_ref_plane(w: &mut W<'_>, guid: &str, ch: &J) -> R<WpOut> {
    let all = read_ref_planes(w)?;
    let Some(r) = all.iter().find(|x| x.guid == guid) else { return refuse("model.err.wp.gone") };
    let mut n = r.clone();
    let mut frame_ok = true;
    let has = |k: &str| get(ch, k).is_some();
    if has("length") {
        n.length = num(get(ch, "length"));
    }
    if has("height") {
        n.height = num(get(ch, "height"));
    }
    if has("base") {
        n.base = num(get(ch, "base"));
    }
    if has("name") {
        n.name = sstr(get(ch, "name"));
    }
    if has("frame") {
        match frame_of_spec(get(ch, "frame"))? {
            Some(f) => n.frame = f,
            None => frame_ok = false,
        }
    }
    let nm = crate::js::trim(&n.name).to_string();
    n.name = if nm.is_empty() { r.name.clone() } else { nm };
    if !(frame_ok && n.frame.good()) || !(n.length >= 1.0) || !(n.height >= 1.0) {
        return refuse("model.err.wp.short");
    }
    if all.iter().any(|x| x.guid != guid && x.name == n.name) {
        return refuse("model.err.wp.name");
    }
    write_ref(w, &n)?;
    if let Some(wp) = read_work_plane(w)?
        && wp.kind == "reference"
        && wp.reference == guid
        && let Some(pj) = project(w)
    {
        let mut rows = vec![row("Label", "IFCLABEL", P::s(&n.name))];
        rows.extend(frame_rows(w, &n.frame));
        w.upsert_pset(pj, WP_PSET, &rows)?;
    }
    Ok(WpOut { id: Some(r.id), ids: vec![r.id], ..WpOut::default() })
}
/// `removeRefPlanes(guids)`
pub fn remove_ref_planes(w: &mut W<'_>, guids: &[String]) -> R<WpOut> {
    let list: Vec<Id> = read_ref_planes(w)?.iter().filter(|r| guids.contains(&r.guid)).map(|r| r.id).collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(WpOut::default())
}

// ------------------------------------------------------------------------------------------------------------ model lines
/// A model line as read.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelLine {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub kind: String,
    pub closed: bool,
    pub pts: Vec<[f64; 2]>,
    pub frame: Frame,
    pub length: f64,
}
impl ModelLine {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "storey": self.storey, "kind": self.kind, "closed": self.closed,
                "pts": self.pts.iter().map(|p| json!([jsv::jnum(p[0]), jsv::jnum(p[1])])).collect::<Vec<_>>(), "frame": self.frame.to_json(), "length": jsv::jnum(self.length) })
    }
}
/// `p[i]` of a parsed JSON value, as JavaScript reads it (None: undefined; Err: a null or undefined `p` throws)
fn index_of(p: &J, i: usize) -> Result<Option<J>, ()> {
    match p {
        J::Null => Err(()),
        J::Array(a) => Ok(a.get(i).cloned()),
        J::String(s) => Ok(s.encode_utf16().nth(i).map(|u| J::String(String::from_utf16_lossy(&[u])))),
        J::Object(m) => Ok(m.get(&i.to_string()).cloned()),
        _ => Ok(None),
    }
}
fn parse_points(text: &str) -> Vec<[f64; 2]> {
    let Ok(J::Array(list)) = serde_json::from_str::<J>(text) else { return Vec::new() };
    let mut out = Vec::new();
    for p in &list {
        let (Ok(a), Ok(b)) = (index_of(p, 0), index_of(p, 1)) else { return Vec::new() };
        let q = [num(a.as_ref()), num(b.as_ref())];
        if q.iter().all(|c| c.is_finite()) {
            out.push(q);
        }
    }
    out
}
/// `readModelLines(w)`
pub fn read_model_lines(w: &mut W<'_>) -> R<Vec<ModelLine>> {
    let so = w.storey_of()?;
    let mut out = Vec::new();
    for (id, guid) in typed(w, LINE_TYPE)? {
        let ps = w.read_pset(id, LINE_PSET)?;
        let Some(f) = frame_from(w.unit_mm, ps.as_ref()) else { continue };
        let ps = ps.unwrap_or_default();
        let text = match ps.get("Points") {
            Some(p) if p.truthy() => p.string(),
            _ => "[]".to_string(),
        };
        let pts = parse_points(&text);
        let kind = match ps.get("Kind") {
            Some(P::Str(s)) if KINDS.contains(&&*s.lossy()) => s.lossy().into_owned(),
            _ => "polyline".to_string(),
        };
        if curve_problem(&kind, &pts).is_some() {
            continue;
        }
        let closed = matches!(ps.get("Closed"), Some(P::Bool(true))) || ps.get("Closed").is_some_and(|p| p.string() == "true");
        let length = curve_length(&kind, &pts, closed);
        out.push(ModelLine { id, guid, storey: so.get(&cc_io_ifc::model::id_key(id)).copied(), kind, closed, pts, frame: f, length });
    }
    Ok(out)
}
/// `linePoints3(l)`: a model line's own points in model mm (an arc as chords)
pub fn line_points3(l: &ModelLine) -> Vec<V3> {
    curve_points(&l.kind, &l.pts, l.closed).iter().map(|p| from_plane(&l.frame, p[0], p[1], 0.0)).collect()
}
fn points_text(pts: &[[f64; 2]]) -> String {
    let r3 = |v: f64| crate::js::num_str(round_d(v, 3));
    format!("[{}]", pts.iter().map(|p| format!("[{},{}]", r3(p[0]), r3(p[1]))).collect::<Vec<_>>().join(","))
}
fn write_line(w: &mut W<'_>, l: &ModelLine) -> R<()> {
    let storey = l.storey.ok_or_else(|| type_err("Cannot read properties of null"))?;
    let lc = Local::of(w, storey)?;
    let p3 = |p: [f64; 2]| lc.p(from_plane(&l.frame, p[0], p[1], 0.0));
    let curve = if l.kind == "arc" {
        let [p0, p1, p2] = match l.pts.as_slice() {
            [a, b, c, ..] => [*a, *b, *c],
            _ => return Err(type_err("Cannot read properties of undefined (reading '0')")),
        };
        let a = arc_through(p0, p1, p2).ok_or_else(|| type_err("Cannot read properties of null (reading 'c')"))?;
        let n = lc.d(l.frame.n);
        let x = lc.d(l.frame.x);
        let c = p3(a.c);
        let z = if a.ccw { n } else { [-n[0], -n[1], -n[2]] };
        let mut pt = |w: &mut W<'_>, p: [f64; 2]| -> R<Id> {
            let q = p3(p);
            w.point3(round6(w.u(q[0])), round6(w.u(q[1])), round6(w.u(q[2])))
        };
        let af = w.axis_frame(c, z, x)?;
        let circle = w.make("IFCCIRCLE", vec![JV::H(af), JV::Num(round6(w.u(a.r)))])?;
        let t1 = pt(w, p0)?;
        let t2 = pt(w, p2)?;
        w.make("IFCTRIMMEDCURVE", vec![JV::H(circle), JV::L(vec![JV::H(t1)]), JV::L(vec![JV::H(t2)]), JV::Bool(true), JV::e("CARTESIAN")])?
    } else {
        let pts: Vec<V3> = curve_points(&l.kind, &l.pts, l.closed).into_iter().map(p3).collect();
        w.polyline3(&pts)?
    };
    let rep = curve_set(w, curve)?;
    w.set_shape(l.id, &[rep])?;
    let mut rows: Vec<Row> = vec![
        row("Kind", "IFCLABEL", P::s(&l.kind)),
        row("Closed", "IFCBOOLEAN", P::Bool(l.closed)),
        row("Points", "IFCTEXT", P::s(&points_text(&l.pts))),
    ];
    rows.extend(frame_rows(w, &l.frame));
    rows.push(row("Length", "IFCLENGTHMEASURE", P::Num(round6(w.u(curve_length(&l.kind, &l.pts, l.closed))))));
    w.upsert_pset(l.id, LINE_PSET, &rows)?;
    Ok(())
}
/// `cleanPts(pts)`: the finite points, one after another no nearer than half a millimetre
pub fn clean_pts(pts: Option<&J>) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    let Some(J::Array(list)) = pts else { return out };
    for q in list {
        let J::Array(a) = q else { continue };
        let (x, y) = (num(a.first()), num(a.get(1)));
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let p = [x, y];
        if out.last().is_none_or(|l| crate::draw::m::hypot(p[0] - l[0], p[1] - l[1]) > 0.5) {
            out.push(p);
        }
    }
    out
}
/// `addModelLine({ storey?, frame, kind, pts, closed, guid? })`
pub fn add_model_line(w: &mut W<'_>, spec: &J) -> R<WpOut> {
    let kind = match get(spec, "kind") {
        Some(J::String(k)) if KINDS.contains(&k.as_str()) => k.clone(),
        _ => "polyline".to_string(),
    };
    let pts = clean_pts(get(spec, "pts"));
    let f = frame_of_spec(get(spec, "frame"))?;
    let Some(fr) = good_frame(&f) else { return refuse("model.err.wp.plane") };
    if let Some(pr) = curve_problem(&kind, &pts) {
        return refuse(if pr == "inline" { "model.err.wp.inline" } else { "model.err.wp.short" });
    }
    let closed_in = truthy(get(spec, "closed"));
    if curve_length(&kind, &pts, closed_in) < 1.0 {
        return refuse("model.err.wp.short");
    }
    let storey = if get(spec, "storey").is_some_and(|s| truthy(Some(s))) {
        Some(storey_by_guid(w, get(spec, "storey"))?)
    } else {
        let z = pts.iter().map(|p| from_plane(fr, p[0], p[1], 0.0)[2]).fold(f64::INFINITY, f64::min);
        storey_for_z(w, z)?
    };
    let Some(storey) = storey else { return refuse("model.err.nolevel") };
    let given = get(spec, "guid").filter(|g| truthy(Some(g))).map(|g| sstr(Some(g)));
    let g = w.gid(given.as_deref());
    let id = annotation(w, &g, "Model line", LINE_TYPE, storey)?;
    let closed = kind == "polyline" && closed_in && pts.len() > 2;
    write_line(w, &ModelLine { id, guid: g.clone(), storey: Some(storey), kind, closed, pts, frame: fr.clone(), length: 0.0 })?;
    Ok(WpOut { id: Some(id), ids: vec![id], guid: Some(g), made: true, ..WpOut::default() })
}
/// `moveModelLines(guids, du, dv)`
pub fn move_model_lines(w: &mut W<'_>, guids: &[String], du: f64, dv: f64) -> R<WpOut> {
    let list: Vec<ModelLine> = read_model_lines(w)?.into_iter().filter(|l| guids.contains(&l.guid)).collect();
    if list.is_empty() {
        return refuse("model.err.wp.gone");
    }
    for l in &list {
        let mut n = l.clone();
        n.pts = l.pts.iter().map(|p| [p[0] + du, p[1] + dv]).collect();
        write_line(w, &n)?;
    }
    Ok(WpOut { id: Some(list[0].id), ids: list.iter().map(|l| l.id).collect(), ..WpOut::default() })
}
/// `setModelLinePointsIn(w, l, pts, copyGuid)`: the line with new points (its own plane's mm); with a guid a copy is made instead
pub fn set_model_line_points_in(w: &mut W<'_>, l: &ModelLine, pts: &[[f64; 2]], copy_guid: Option<&str>) -> R<Id> {
    let storey = l.storey.ok_or_else(|| type_err("Cannot read properties of null"))?;
    let id = match copy_guid {
        Some(g) => annotation(w, g, "Model line", LINE_TYPE, storey)?,
        None => l.id,
    };
    let mut n = l.clone();
    n.id = id;
    n.pts = pts.to_vec();
    write_line(w, &n)?;
    Ok(id)
}
/// `removeModelLines(guids)`
pub fn remove_model_lines(w: &mut W<'_>, guids: &[String]) -> R<WpOut> {
    let list: Vec<Id> = read_model_lines(w)?.iter().filter(|l| guids.contains(&l.guid)).map(|l| l.id).collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(WpOut::default())
}

// ------------------------------------------------------------------------------------------------------------ model text
/// A model text as read.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelText {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    pub text: String,
    pub font: String,
    pub height: f64,
    pub depth: f64,
    pub at: [f64; 2],
    pub frame: Frame,
    pub width: f64,
    pub face_area: f64,
}
impl ModelText {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "storey": self.storey, "text": self.text, "font": self.font, "height": jsv::jnum(self.height), "depth": jsv::jnum(self.depth),
                "at": [jsv::jnum(self.at[0]), jsv::jnum(self.at[1])], "frame": self.frame.to_json(), "width": jsv::jnum(self.width), "faceArea": jsv::jnum(self.face_area) })
    }
}
/// `readModelTexts(w)`
pub fn read_model_texts(w: &mut W<'_>) -> R<Vec<ModelText>> {
    let so = w.storey_of()?;
    let mut out = Vec::new();
    for id in w.ids("IFCBUILDINGELEMENTPROXY") {
        let ps = w.read_pset(id, TEXT_PSET)?;
        let Some(f) = frame_from(w.unit_mm, ps.as_ref()) else { continue };
        let ps = ps.unwrap_or_default();
        let mm = |k: &str| nz(ps.get(k)) * w.unit_mm;
        let guid = w.must(id)?.a("GlobalId").val_str().unwrap_or_default();
        out.push(ModelText {
            id,
            guid,
            storey: so.get(&cc_io_ifc::model::id_key(id)).copied(),
            text: ps_text(&ps, "Text"),
            font: match ps.get("Font") {
                Some(p) if p.truthy() => p.string(),
                _ => TEXT_DEFAULTS_FONT.to_string(),
            },
            height: mm("Height"),
            depth: mm("Depth"),
            at: [mm("AtU"), mm("AtV")],
            frame: f,
            width: mm("Width"),
            face_area: nz(ps.get("FaceArea")) * 1e6,
        });
    }
    Ok(out)
}
/// One letter piece: its outline and the holes in it, in the plane's mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Poly {
    pub outer: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
}
/// `polys` as a caller hands them: `[{ outer: [[x, y] …], holes: [[…] …] }]`
pub fn polys_of(v: Option<&J>) -> Vec<Poly> {
    let pts = |l: Option<&J>| -> Vec<[f64; 2]> {
        l.and_then(J::as_array).map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
    };
    v.and_then(J::as_array)
        .map(|a| {
            a.iter()
                .map(|p| Poly {
                    outer: pts(get(p, "outer")),
                    holes: get(p, "holes").and_then(J::as_array).map(|h| h.iter().map(|x| pts(Some(x))).collect()).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}
fn loop_area(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    (s / 2.0).abs()
}
/// `facesArea(polys)`
pub fn faces_area(polys: &[Poly]) -> f64 {
    polys.iter().fold(0.0, |s, p| s + loop_area(&p.outer) - p.holes.iter().fold(0.0, |h, q| h + loop_area(q)))
}
fn write_text(w: &mut W<'_>, x: &ModelText, polys: &[Poly]) -> R<()> {
    if !(x.depth >= 0.1) {
        return refuse("model.err.wp.depth");
    }
    let good: Vec<&Poly> = polys.iter().filter(|p| p.outer.len() >= 3 && loop_area(&p.outer) > 1e-6).collect();
    if good.is_empty() {
        return refuse("model.err.wp.text");
    }
    let storey = x.storey.ok_or_else(|| type_err("Cannot read properties of null"))?;
    let lc = Local::of(w, storey)?;
    let f = &x.frame;
    let mut items = Vec::new();
    for p in &good {
        let holes: Vec<Vec<[f64; 2]>> = p.holes.iter().filter(|h| h.len() >= 3).cloned().collect();
        let prof = w.profile_voids(&p.outer, &holes, None)?;
        let pos = w.axis_frame(lc.p(from_plane(f, x.at[0], x.at[1], 0.0)), lc.d(f.n), lc.d(f.x))?;
        items.push(w.extrude_at(prof, pos, x.depth, [0.0, 0.0, 1.0])?);
    }
    let body = w.rep("body", "Body", "SweptSolid", &items)?;
    w.set_shape(x.id, &[body])?;
    let owned: Vec<Poly> = good.iter().map(|p| (*p).clone()).collect();
    let area = faces_area(&owned);
    let lm = |k: &str, v: f64| row(k, "IFCLENGTHMEASURE", P::Num(round6(w.u(if v.is_nan() { 0.0 } else { v }))));
    let font = if x.font.is_empty() { TEXT_DEFAULTS_FONT.to_string() } else { x.font.clone() };
    let mut rows: Vec<Row> = vec![
        row("Text", "IFCTEXT", P::s(&x.text)),
        row("Font", "IFCLABEL", P::s(&font)),
        lm("Height", x.height),
        lm("Depth", x.depth),
        lm("AtU", x.at[0]),
        lm("AtV", x.at[1]),
    ];
    rows.extend(frame_rows(w, f));
    rows.push(lm("Width", x.width));
    rows.push(row("FaceArea", "IFCAREAMEASURE", P::Num(round_d(area / 1e6, 6))));
    w.upsert_pset(x.id, TEXT_PSET, &rows)?;
    let q: Vec<QRow> = vec![("NetSurfaceArea".to_string(), "area", area), ("NetVolume".to_string(), "volume", area * x.depth)];
    w.upsert_qto(x.id, "Qto_BuildingElementProxyQuantities", &q)?;
    let first = x.text.split('\n').next().unwrap_or("").trim_end_matches('\r').to_string();
    let name = crate::js::slice16(&first, 80);
    let mut line = w.touch(x.id)?;
    line.set("Name", w.l(if name.is_empty() { "Model text" } else { &name }));
    w.write(&mut line)
}
/// `addModelText({ storey?, frame, at, text, font, height, depth, polys, width, guid? })`
pub fn add_model_text(w: &mut W<'_>, spec: &J) -> R<WpOut> {
    let at = [
        {
            let v = num(get(spec, "at").and_then(|a| a.get(0)));
            if v.is_finite() && v != 0.0 { v } else { 0.0 }
        },
        {
            let v = num(get(spec, "at").and_then(|a| a.get(1)));
            if v.is_finite() && v != 0.0 { v } else { 0.0 }
        },
    ];
    let f = frame_of_spec(get(spec, "frame"))?;
    let Some(fr) = good_frame(&f) else { return refuse("model.err.wp.plane") };
    let text = match get(spec, "text") {
        Some(t) if truthy(Some(t)) => sstr(Some(t)),
        _ => String::new(),
    };
    if crate::js::trim(&text).is_empty() {
        return refuse("model.err.wp.text");
    }
    let storey = if get(spec, "storey").is_some_and(|s| truthy(Some(s))) {
        Some(storey_by_guid(w, get(spec, "storey"))?)
    } else {
        storey_for_z(w, from_plane(fr, at[0], at[1], 0.0)[2])?
    };
    let Some(storey) = storey else { return refuse("model.err.nolevel") };
    let sl = w.must(storey)?;
    let lp = sl.a("ObjectPlacement").href().ok_or_else(|| type_err("Cannot read properties of undefined (reading 'value')"))?;
    let given = get(spec, "guid").filter(|g| truthy(Some(g))).map(|g| sstr(Some(g)));
    let g = w.gid(given.as_deref());
    let pl = w.place_at(Some(lp), 0.0, 0.0, 0.0, 0.0)?;
    let (gj, oh, nm, ot) = (w.gid_jv(&g), w.owner_history(), w.l("Model text"), w.l(TEXT_TYPE));
    let id = w.make(
        "IFCBUILDINGELEMENTPROXY",
        vec![gj, oh, nm, JV::Null, ot, JV::H(pl), JV::Null, JV::Null, if w.v4 { JV::e("USERDEFINED") } else { JV::Null }],
    )?;
    w.note_guid(&g, id);
    w.contain(id, storey)?;
    let dflt = |k: &str, d: f64| match get(spec, k) {
        None => d,
        Some(v) => num(Some(v)),
    };
    let font = match get(spec, "font") {
        None => TEXT_DEFAULTS_FONT.to_string(),
        Some(v) => sstr(Some(v)),
    };
    let polys = polys_of(get(spec, "polys"));
    write_text(
        w,
        &ModelText {
            id,
            guid: g.clone(),
            storey: Some(storey),
            text,
            font,
            height: dflt("height", TEXT_DEFAULTS_HEIGHT),
            depth: dflt("depth", TEXT_DEFAULTS_DEPTH),
            at,
            frame: fr.clone(),
            width: num(get(spec, "width")),
            face_area: 0.0,
        },
        &polys,
    )?;
    Ok(WpOut { id: Some(id), ids: vec![id], guid: Some(g), made: true, ..WpOut::default() })
}
/// `changeModelText(guid, ch)`: ch may hold text, height, depth, at, font, frame, width; always with `polys`
pub fn change_model_text(w: &mut W<'_>, guid: &str, ch: &J) -> R<WpOut> {
    let all = read_model_texts(w)?;
    let Some(x) = all.iter().find(|q| q.guid == guid) else { return refuse("model.err.wp.gone") };
    if !get(ch, "polys").is_some_and(|p| truthy(Some(p))) {
        return refuse("model.err.wp.text");
    }
    let mut n = x.clone();
    if get(ch, "frame").is_some_and(|f| truthy(Some(f))) {
        n.frame = frame_of_spec(get(ch, "frame"))?.ok_or_else(|| type_err("Cannot read properties of null (reading 'n')"))?;
    }
    if get(ch, "text").is_some() {
        n.text = sstr(get(ch, "text"));
    }
    if get(ch, "font").is_some() {
        n.font = sstr(get(ch, "font"));
    }
    for (k, slot) in [("height", &mut n.height), ("depth", &mut n.depth), ("width", &mut n.width)] {
        if get(ch, k).is_some() {
            *slot = num(get(ch, k));
        }
    }
    if let Some(a) = get(ch, "at").and_then(J::as_array) {
        n.at = [num(a.first()), num(a.get(1))];
    }
    write_text(w, &n, &polys_of(get(ch, "polys")))?;
    Ok(WpOut { id: Some(x.id), ids: vec![x.id], ..WpOut::default() })
}
/// `removeModelTexts(guids)`
pub fn remove_model_texts(w: &mut W<'_>, guids: &[String]) -> R<WpOut> {
    let list: Vec<Id> = read_model_texts(w)?.iter().filter(|x| guids.contains(&x.guid)).map(|x| x.id).collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(WpOut::default())
}
