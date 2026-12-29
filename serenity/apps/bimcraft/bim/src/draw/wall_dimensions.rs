//! wall-dimensions.js — reference dimensions between wall faces (and, MW.542, grid lines, columns, doors, windows and wall ends): the
//! stored record (`CadCraft_WallDimension` on an `IfcAnnotation`), how it resolves against the walls, and the curves written for export.
//!
//! reference_point, square_dimension, resolve_dimension, read_wall_dimensions, validate_references, validate_spec,
//! sync_wall_dimensions, save_into (= `saveWallDimensionIn`, and the body of `saveWallDimension` / `saveWallDimensions`),
//! remove_wall_dimensions_in (the body of `removeWallDimensions`). The editor wrappers `saveWallDimension`, `saveWallDimensions` and
//! `removeWallDimensions` (`operation`: replays the GlobalIds a run handed out when Redo runs it again, runs the commit hooks) are the
//! host's. A record is a JSON object as the JS keeps it.

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::draw::m::{self, V2};
use crate::draw::tr::t0;
use crate::draw::wall_assemblies::{AsmErr, check_record_version, parse_record, read_record_pset, record_error};
use crate::draw::wall_dim_holds::{dim_context, unlock_rebound};
use crate::draw::wall_dim_refs::{ColumnHost, DimCtx, pair_geom, plain_pair, valid_ref};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_outlines::wall_geom;
use crate::draw::wall_write::location_offset;
use crate::draw::writer::{W, row};
use crate::libitem::js_stringify;
use crate::wapi::{JV, P};

pub const DIMENSION_PSET: &str = "CadCraft_WallDimension";
pub const WALL_REFERENCES: [&str; 6] = ["exterior", "interior", "center", "coreExterior", "coreInterior", "coreCenter"];
/// display-units.js `UNITS`
pub const UNITS: [&str; 6] = ["ftin", "in", "ftdec", "mm", "cm", "m"];
type A<T> = Result<T, AsmErr>;

fn bulge_max() -> f64 {
    crate::plan_annos::bulge_max()
}
fn err(key: &str) -> AsmErr {
    AsmErr { message: t0(key), issue: None }
}
/// `isWallReference(r)` of wall-faces.js: the six named references and `layer<k>` (k 1..99).
pub fn is_wall_reference(r: &str) -> bool {
    if WALL_REFERENCES.contains(&r) {
        return true;
    }
    match r.strip_prefix("layer") {
        Some(d) => matches!(d.len(), 1 | 2) && d.bytes().all(|b| b.is_ascii_digit()) && !d.starts_with('0'),
        None => false,
    }
}
fn num_of(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(n)) => n.as_f64(),
        _ => None,
    }
}
fn truthy_num(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `referencePoint(ref, walls, level)`: the point a `{ wall, reference, station }` reference names (None when it names nothing now).
/// `level`: only walls of that storey (None = any, the JS `null`).
pub fn reference_point(r: &J, walls: &[ModelWall], level: Option<Id>) -> Option<V2> {
    if !r.is_object() {
        return None;
    }
    let reference = r.get("reference").and_then(|v| v.as_str()).filter(|s| is_wall_reference(s))?;
    let station = num_of(r.get("station")).filter(|s| s.is_finite() && (0.0..=1.0).contains(s))?;
    let guid = r.get("wall").and_then(|v| v.as_str())?;
    let hosts: Vec<&ModelWall> = walls.iter().filter(|w| w.base.guid == guid).collect();
    if hosts.len() != 1 {
        return None;
    }
    let wall = hosts[0];
    let b = &wall.base;
    let issue = wall.reference_issue.as_deref().is_some_and(|s| !s.is_empty());
    let all_finite = b.a.iter().chain(b.b.iter()).all(|x| x.is_finite()) && b.t.is_finite() && wall.bulge.is_finite();
    let bulge = if truthy_num(wall.bulge) { wall.bulge } else { 0.0 };
    if issue
        || (level.is_some() && b.storey != level)
        || !all_finite
        || bulge.abs() > bulge_max()
        || !(b.t > 0.0)
        || m::hypot(b.b[0] - b.a[0], b.b[1] - b.a[1]) < 0.001
    {
        return None;
    }
    let off = location_offset(reference, b.t, &b.ext_side, wall.assembly.as_ref())?;
    let g = wall_geom(b.a, b.b, wall.bulge);
    if !off.is_finite() || !g.l().is_finite() || g.arc().is_some_and(|k| k.r <= b.t / 2.0) {
        return None;
    }
    let p = g.at(g.l() * station, off);
    if p[0].is_finite() && p[1].is_finite() { Some(p) } else { None }
}

fn with(r: &J, key: &str, v: J) -> J {
    let mut o = r.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert(key.to_string(), v);
    }
    o
}
/// `squareDimension(refs, axis, walls)` → `(refs, axis)`: a dimension between two parallel straight walls measures their spacing.
pub fn square_dimension(refs: &[J], axis: &str, walls: &[ModelWall]) -> (Vec<J>, String) {
    let same = || (refs.to_vec(), axis.to_string());
    let find = |r: Option<&J>| -> Option<&ModelWall> {
        let g = r.and_then(|x| x.get("wall")).and_then(|v| v.as_str())?;
        walls.iter().find(|w| w.base.guid == g)
    };
    let (Some(w0), Some(w1)) = (find(refs.first()), find(refs.get(1))) else { return same() };
    if truthy_num(w0.bulge) || truthy_num(w1.bulge) {
        return same();
    }
    if w0.base.guid == w1.base.guid {
        // FX.1266: two faces of ONE wall (the two faces of its core, its thickness): measured square to the wall
        let d = [w0.base.b[0] - w0.base.a[0], w0.base.b[1] - w0.base.a[1]];
        let l = m::hypot(d[0], d[1]);
        let same_ref = refs[0].get("reference") == refs[1].get("reference");
        if !(l > 0.001) || same_ref {
            return same();
        }
        if axis == "aligned" {
            let st = refs[0].get("station").cloned().unwrap_or(J::Null);
            return (vec![refs[0].clone(), with(&refs[1], "station", st)], axis.to_string());
        }
        let ax = if axis == "x" && d[1].abs() / l < 0.05 {
            "y"
        } else if axis == "y" && d[0].abs() / l < 0.05 {
            "x"
        } else {
            axis
        };
        return if ax == axis { same() } else { (refs.to_vec(), ax.to_string()) };
    }
    let dir = |w: &ModelWall| -> Option<[f64; 3]> {
        let d = [w.base.b[0] - w.base.a[0], w.base.b[1] - w.base.a[1]];
        let l = m::hypot(d[0], d[1]);
        if l > 0.001 { Some([d[0] / l, d[1] / l, l]) } else { None }
    };
    let (Some(u), Some(v)) = (dir(w0), dir(w1)) else { return same() };
    if (u[0] * v[1] - u[1] * v[0]).abs() > 0.02 {
        return same();
    }
    let mut ax = axis;
    if axis == "x" && u[1].abs() < 0.05 {
        ax = "y"; // walls run along X: their spacing is up the page
    } else if axis == "y" && u[0].abs() < 0.05 {
        ax = "x";
    }
    if ax != "aligned" {
        return if ax == axis { same() } else { (refs.to_vec(), ax.to_string()) };
    }
    let Some(p) = reference_point(&refs[0], std::slice::from_ref(w0), None) else { return same() };
    let station = ((p[0] - w1.base.a[0]) * v[0] + (p[1] - w1.base.a[1]) * v[1]) / v[2];
    if (0.0..=1.0).contains(&station) {
        (vec![refs[0].clone(), with(&refs[1], "station", crate::js::jn(station))], ax.to_string())
    } else {
        same()
    }
}

/// One stored reference dimension as `readWallDimensions` gives it: the record (`spec`, `Null` for a row with an `issue`), where it
/// lives (`id`, `guid`, `storey`) and the curves signature last written (`geometry`).
#[derive(Clone, Debug, PartialEq)]
pub struct WallDim {
    pub id: Id,
    pub guid: Option<String>,
    pub storey: Option<Id>,
    pub geometry: String,
    pub raw: Option<String>,
    pub spec: J,
    /// a row that could not be read: `view` (when the record had one) and why
    pub view: Option<String>,
    pub issue: Option<String>,
}
impl WallDim {
    /// `d.refs` (empty for a row with an issue)
    pub fn refs(&self) -> Vec<J> {
        match self.spec.get("refs") {
            Some(J::Array(a)) => a.clone(),
            _ => vec![],
        }
    }
    pub fn axis(&self) -> &str {
        self.spec.get("axis").and_then(|v| v.as_str()).unwrap_or("")
    }
    pub fn offset(&self) -> f64 {
        num_of(self.spec.get("offset")).unwrap_or(f64::NAN)
    }
    pub fn view_text(&self) -> Option<&str> {
        self.spec.get("view").and_then(|v| v.as_str()).or(self.view.as_deref())
    }
    pub fn units(&self) -> Option<&str> {
        self.spec.get("units").and_then(|v| v.as_str())
    }
    /// A record being saved, as the dimension row `resolveDimension` takes (`{ ...d, storey }`).
    pub fn of_spec(spec: J, storey: Option<Id>) -> WallDim {
        WallDim { id: f64::NAN, guid: None, storey, geometry: String::new(), raw: None, spec, view: None, issue: None }
    }
}
/// What `resolveDimension` answers: `status` ('ok', 'missing', 'invalid', 'coincident', 'unsupported', 'corrupt', 'ambiguous', or a
/// wall's reference issue), and for 'ok' the points.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub status: String,
    pub a: V2,
    pub b: V2,
    pub witnesses: [V2; 2],
    pub value: f64,
    pub off: f64,
}
impl Resolved {
    pub fn ok(&self) -> bool {
        self.status == "ok"
    }
    fn bad(status: &str) -> Resolved {
        Resolved {
            status: status.to_string(),
            a: [f64::NAN; 2],
            b: [f64::NAN; 2],
            witnesses: [[f64::NAN; 2]; 2],
            value: f64::NAN,
            off: f64::NAN,
        }
    }
}

/// `validateReferences(d)`
pub fn validate_references(d: &J) -> A<()> {
    let axis_ok = matches!(d.get("axis").and_then(|v| v.as_str()), Some("x" | "y" | "aligned"));
    let off = num_of(d.get("offset"));
    if !axis_ok || !off.is_some_and(|o| o.is_finite() && o.abs() <= 1e7) {
        return Err(err("wall.err.invalid_dimension_settings"));
    }
    match d.get("refs") {
        Some(J::Array(a)) if a.len() == 2 && a.iter().all(|r| valid_ref(r, &is_wall_reference)) => Ok(()),
        _ => Err(err("wall.err.pick_two_valid_wall_references")),
    }
}
/// `validateSpec(d)`
pub fn validate_spec(d: &J) -> A<()> {
    check_record_version(d, "dimension", true)?;
    validate_references(d)?;
    let view = d.get("view").and_then(|v| v.as_str()).unwrap_or("");
    let rest = ["plan:", "rcp:", "callout:"].iter().find_map(|p| view.strip_prefix(p));
    // /^(plan:|rcp:|callout:).+/ : at least one character after the prefix, the first not a line end
    let ok = rest.is_some_and(|r| r.chars().next().is_some_and(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')));
    if !ok {
        return Err(err("wall.err.invalid_dimension_view"));
    }
    Ok(())
}

/// `resolveDimension(d, walls, ctx)`
pub fn resolve_dimension(d: &WallDim, walls: &[ModelWall], ctx: Option<&DimCtx>) -> Resolved {
    if let Some(i) = &d.issue {
        return Resolved::bad(i);
    }
    if check_record_version(&d.spec, "dimension", true).is_err() || validate_references(&d.spec).is_err() {
        return Resolved::bad("invalid");
    }
    let Some(storey) = d.storey else { return Resolved::bad("missing") };
    let refs = d.refs();
    let host_issue = refs.iter().find_map(|r| {
        let g = r.get("wall").and_then(|v| v.as_str())?;
        walls.iter().find(|w| w.base.guid == g)?.reference_issue.clone().filter(|s| !s.is_empty())
    });
    if let Some(i) = host_issue {
        return Resolved::bad(&i);
    }
    let plain = plain_pair(&J::Array(refs.clone()));
    let (a, end) = if plain {
        (reference_point(&refs[0], walls, Some(storey)), reference_point(&refs[1], walls, Some(storey)))
    } else {
        let g = ctx.and_then(|c| {
            let level: Vec<ModelWall> = walls.iter().filter(|w| w.base.storey == Some(storey)).cloned().collect();
            pair_geom(&refs, &level, c)
        });
        (g.map(|g| g.p[0]), g.map(|g| g.p[1]))
    };
    let (Some(a), Some(end)) = (a, end) else { return Resolved::bad("missing") };
    let axis = d.axis();
    let b = if !plain {
        end
    } else if axis == "x" {
        [end[0], a[1]]
    } else if axis == "y" {
        [a[0], end[1]]
    } else {
        end
    };
    let distance = m::hypot(b[0] - a[0], b[1] - a[1]);
    if !distance.is_finite() {
        return Resolved::bad("invalid");
    }
    if distance < 0.001 {
        return Resolved::bad("coincident");
    }
    Resolved { status: "ok".into(), a, b, witnesses: [a, end], value: distance, off: d.offset() }
}

/// `readWallDimensions(w)`: every reference dimension of the model, a damaged one as a row with an `issue`.
pub fn read_wall_dimensions(w: &mut W<'_>) -> crate::api::R<Vec<WallDim>> {
    let mut out: Vec<WallDim> = Vec::new();
    // one pass over the containment relations, only when there is a dimension
    let mut so: Option<std::collections::HashMap<u64, Id>> = None;
    for id in w.ids("IFCANNOTATION") {
        if so.is_none() {
            so = Some(w.storey_of()?);
        }
        let storey = so.as_ref().and_then(|m| m.get(&cc_io_ifc::model::id_key(id)).copied());
        let guid = w.guid_of(id)?;
        let mut row = WallDim { id, guid, storey, geometry: String::new(), raw: None, spec: J::Null, view: None, issue: None };
        let mut d: Option<J> = None;
        let r: A<bool> = (|| {
            let ps = read_record_pset(w, id, DIMENSION_PSET, "dimension")?;
            if ps.is_none() {
                let ot = w.line(id)?.and_then(|l| l.a("ObjectType").val_str());
                if ot.as_deref() != Some(DIMENSION_PSET) {
                    return Ok(false);
                }
            }
            let Some(ps) = ps else { return Err(record_error("dimension", "corrupt")) };
            let g = ps.get("Geometry").filter(|v| v.truthy()).map(|v| v.string()).unwrap_or_default();
            row.geometry = g;
            let spec = ps.get("Spec").cloned().unwrap_or(P::Undef);
            row.raw = if matches!(spec, P::Undef) { None } else { Some(spec.string()) };
            let parsed = parse_record(&spec, "dimension", true)?;
            d = Some(parsed.clone());
            validate_spec(&parsed)?;
            row.spec = parsed;
            Ok(true)
        })();
        match r {
            Ok(true) => out.push(row),
            Ok(false) => {}
            Err(e) => {
                row.spec = J::Null;
                row.view = d.as_ref().and_then(|x| x.get("view")).and_then(|v| v.as_str()).map(String::from);
                row.issue = Some(e.issue.unwrap_or_else(|| "invalid".into()));
                out.push(row);
            }
        }
    }
    let counts: Vec<usize> = out.iter().map(|d| out.iter().filter(|x| x.guid == d.guid).count()).collect();
    for (d, n) in out.iter_mut().zip(counts) {
        if n > 1 {
            // `{ ...d, issue: 'ambiguous' }`
            d.issue = Some("ambiguous".into());
        }
    }
    Ok(out)
}

/// JSON number as `JSON.stringify` writes it
fn jsn(x: f64) -> String {
    if x.is_finite() { crate::js::num_str(x) } else { "null".into() }
}
fn jsp(p: V2) -> String {
    format!("[{},{}]", jsn(p[0]), jsn(p[1]))
}
/// `syncWallDimensions(w)`: update the exported IFC curves in the same journal as the wall edit; broken references lose their curves.
pub fn sync_wall_dimensions(w: &mut W<'_>, cols: &mut dyn ColumnHost) -> crate::api::R<()> {
    let dims = read_wall_dimensions(w)?;
    if dims.is_empty() {
        return Ok(());
    }
    let walls = read_model_walls(w, None)?;
    let mut ctxs: Vec<(Option<Id>, DimCtx)> = Vec::new();
    for d in &dims {
        if let Some(i) = &d.issue {
            return Err(record_error("dimension", if i == "unsupported" { "unsupported" } else { "corrupt" }).into());
        }
        let refs = d.refs();
        let ctx: Option<DimCtx> = if plain_pair(&J::Array(refs.clone())) {
            None
        } else {
            if !ctxs.iter().any(|c| c.0 == d.storey) {
                let c = dim_context(w, d.storey, &walls, cols)?;
                ctxs.push((d.storey, c));
            }
            ctxs.iter().find(|c| c.0 == d.storey).map(|c| c.1.clone())
        };
        let r = resolve_dimension(d, &walls, ctx.as_ref());
        let signature = if r.ok() {
            format!("[{},{},[{},{}],{}]", jsp(r.a), jsp(r.b), jsp(r.witnesses[0]), jsp(r.witnesses[1]), jsn(r.off))
        } else {
            format!("[{}]", serde_json::to_string(&r.status).unwrap_or_default())
        };
        if signature == d.geometry {
            continue;
        }
        if r.ok() {
            let n = [-(r.b[1] - r.a[1]) / r.value, (r.b[0] - r.a[0]) / r.value];
            let a = [r.a[0] + n[0] * r.off, r.a[1] + n[1] * r.off];
            let b = [r.b[0] + n[0] * r.off, r.b[1] + n[1] * r.off];
            let mut hs = Vec::new();
            for p in [[a, b], [r.witnesses[0], a], [r.witnesses[1], b]] {
                hs.push(JV::H(w.polyline2(&p, false)?));
            }
            let set = w.make("IFCGEOMETRICCURVESET", vec![JV::L(hs)])?;
            let rep = w.rep("foot", "FootPrint", "GeometricCurveSet", &[set])?;
            w.set_shape(d.id, &[rep])?;
        } else {
            let mut line = w.touch(d.id)?;
            let old = line.a("Representation").href();
            line.set("Representation", JV::Null);
            w.write(&mut line)?;
            if let Some(o) = old {
                w.drop_tree(o)?;
            }
        }
        w.upsert_pset(d.id, DIMENSION_PSET, &[row("Geometry", "IFCTEXT", P::s(&signature)), row("Status", "IFCLABEL", P::s(&r.status))])?;
    }
    Ok(())
}

/// What `saveInto` answers: the annotation and its GlobalId.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: Id,
    pub guid: String,
}
/// `saveInto(w, input)` = `saveWallDimensionIn`: `input` is `{ guid?, refs, axis?, offset?, view, level (a storey's GlobalId), units? }`.
pub fn save_into(w: &mut W<'_>, cols: &mut dyn ColumnHost, input: &J) -> crate::api::R<Saved> {
    let spec = input.clone();
    let mut guid: Option<String> = spec.get("guid").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
    check_record_version(&spec, "dimension", true)?;
    let axis = match spec.get("axis") {
        Some(v) if crate::draw::walls_hold::truthy(v) => v.clone(),
        _ => json!("aligned"),
    };
    let offset = match spec.get("offset") {
        None | Some(J::Null) => json!(300),
        Some(v) => v.clone(),
    };
    let mut d = json!({ "version": 1, "refs": spec.get("refs").cloned().unwrap_or(J::Null), "axis": axis, "offset": offset });
    if let (Some(v), Some(m)) = (spec.get("view"), d.as_object_mut()) {
        m.insert("view".into(), v.clone());
    }
    validate_spec(&d)?;
    if let (Some(u), Some(m)) = (spec.get("units").and_then(|v| v.as_str()).filter(|u| UNITS.contains(u)), d.as_object_mut()) {
        m.insert("units".into(), json!(u)); // 0.13 MU.1: this dimension's own units (none = the drawing's)
    }
    let level = spec.get("level").and_then(|v| v.as_str()).unwrap_or("");
    let Some(st) = w.by_guid(level)? else { return Err(err("wall.err.dimension_level_is_missing").into()) };
    let host = read_model_walls(w, None)?;
    let refs = d.get("refs").cloned().unwrap_or(J::Null);
    let row0 = WallDim::of_spec(d.clone(), Some(st));
    let ctx = if plain_pair(&refs) { None } else { Some(dim_context(w, Some(st), &host, cols)?) };
    let r = resolve_dimension(&row0, &host, ctx.as_ref());
    if r.status == "unsupported" || r.status == "corrupt" {
        return Err(record_error("assembly", &r.status).into());
    }
    if !r.ok() {
        return Err(err("wall.err.the_references_are_missing_or_coincide_in_the_se").into());
    }
    let existing: Vec<WallDim> = read_wall_dimensions(w)?.into_iter().filter(|x| x.guid == guid).collect();
    if guid.is_some() && (existing.len() != 1 || existing[0].storey != Some(st)) {
        return Err(err("wall.err.dimension_is_no_longer_available").into());
    }
    if existing.iter().any(|x| x.issue.is_some()) {
        let i = existing[0].issue.as_deref();
        return Err(record_error("dimension", if i == Some("unsupported") { "unsupported" } else { "corrupt" }).into());
    }
    let mut id = existing.first().map(|x| x.id);
    if id.is_none() {
        let g = match &guid {
            Some(g) => g.clone(),
            None => w.guid().val_str().unwrap_or_default(),
        };
        guid = Some(g.clone());
        let sl = w.must(st)?;
        let rel = sl.a("ObjectPlacement").href();
        let oh = w.owner_history();
        // i18n-ignore: the annotation's name as written into the IFC
        let (n1, n2) = (w.l("Wall reference dimension"), w.l("CadCraft_WallDimension"));
        let place = w.place_at(rel, 0.0, 0.0, 0.0, 0.0)?;
        let mut args = vec![JV::s(&g), oh, n1, JV::Null, n2, JV::H(place), JV::Null];
        if w.x3 {
            args.push(JV::s("USERDEFINED"));
        }
        let made = w.make("IFCANNOTATION", args)?;
        w.note_guid(&g, made);
        w.contain(made, st)?;
        id = Some(made);
    }
    let id = id.unwrap_or(f64::NAN);
    w.upsert_pset(id, DIMENSION_PSET, &[row("Spec", "IFCTEXT", P::s(&js_stringify(&d)))])?;
    Ok(Saved { id, guid: guid.unwrap_or_default() })
}
/// `saveWallDimensionIn(w, input)`
pub fn save_wall_dimension_in(w: &mut W<'_>, cols: &mut dyn ColumnHost, input: &J) -> crate::api::R<Saved> {
    save_into(w, cols, input)
}
/// The body of `saveWallDimension(input)`: the dimension saved; one that rebound to other things loses its lock (MW.542).
pub fn save_wall_dimension_body(w: &mut W<'_>, cols: &mut dyn ColumnHost, input: &J) -> crate::api::R<Saved> {
    let guid = input.get("guid").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
    let was = match &guid {
        Some(g) => read_wall_dimensions(w)?.into_iter().find(|d| d.guid.as_deref() == Some(g.as_str())),
        None => None,
    };
    let r = save_into(w, cols, input)?;
    if let (Some(was), Some(g)) = (was, &guid)
        && was.issue.is_none()
        && js_stringify(&J::Array(was.refs())) != js_stringify(input.get("refs").unwrap_or(&J::Null))
    {
        unlock_rebound(w, g)?;
    }
    Ok(r)
}
/// The body of `saveWallDimensions(inputs)`: many dimensions in one change; any refused one refuses all.
pub fn save_wall_dimensions_body(w: &mut W<'_>, cols: &mut dyn ColumnHost, inputs: &[J]) -> crate::api::R<Vec<Saved>> {
    let mut out = Vec::new();
    for i in inputs {
        out.push(save_into(w, cols, i)?);
    }
    Ok(out)
}
/// The body of `removeWallDimensions(guids)`.
pub fn remove_wall_dimensions_in(w: &mut W<'_>, guids: &[String]) -> crate::api::R<()> {
    let list: Vec<WallDim> = read_wall_dimensions(w)?.into_iter().filter(|d| d.guid.as_ref().is_some_and(|g| guids.contains(g))).collect();
    if list.iter().any(|d| d.issue.is_some()) {
        return Err(record_error("dimension", "corrupt").into());
    }
    if !list.is_empty() {
        let ids: Vec<Id> = list.iter().map(|d| d.id).collect();
        w.drop_product(&ids)?;
    }
    Ok(())
}
