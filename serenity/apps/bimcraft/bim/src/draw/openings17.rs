//! model-openings.js of BimCraft 0.17.0 — doors and windows hosted in walls: read, add, update, delete, regenerate, the body the
//! family and the kind give them (sunshade, projecting window, glazing bars, louvres ...), the property sets they carry and their plan
//! symbols. `draw/openings.rs` stays the 0.5-level port the older oracle tests compare with; this is the 0.17 writer.
//!
//! Not here (see the ledger): Library doors and windows (need ifc-place.js typeFrame), a family's void hole (MW.1647, family-model.js 0.17
//! `voids`), the niche part of regenOpenings (writeNiche), and `advise` (a message for the screen, no model line).

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J};

use crate::api::{JsErr, R};
use crate::draw::levels::read_levels;
use crate::draw::m::{self, V2};
use crate::draw::opening_heads::{Head, SHAPE_PSET, read_head};
use crate::draw::opening_kinds::{self as kinds, Detail, KindOp, Solid, bar_solids, clean_detail, kind_solids, kind_symbol, pivot_at};
use crate::draw::opening_styles::read_styles;
use crate::draw::openings::{Arc, Symbol, next_mark};
use crate::draw::projecting_window::{self as pw, PWall, PWin, Project};
use crate::draw::sunshade::{self as ss, RawShade, SUNSHADE_PSET, Shade, ShadeWin};
use crate::draw::tr::t0;
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_openings::{drop_own_pset, taper_row};
use crate::draw::wall_outlines::{arc_of, host_frame, host_offset, opening_cut, wall_geom};
use crate::draw::wall_taper::{faces_at, taper_of};
use crate::draw::wall_write::wall_levels_passed;
use crate::draw::walls::{ps_num, ps_str};
use crate::draw::writer::{QRow, W, key_err, round6, row};
use crate::family_model::{
    self as fm, EvalCtx, FamErr, Family, ParamValue, body_items, eval_ctx, evaluate_family, family_for, family_index, instance_values,
    read_instance, size_type_for, size_values, style_of, write_instance,
};
use crate::family_starters::{StarterOpening, door_types, starter_opening, window_types};
use crate::wapi::{JV, P};

const IN: f64 = 25.4;
pub const DOOR_PSET: &str = "CadCraft_Door";
pub const WINDOW_PSET: &str = "CadCraft_Window";
pub const OPENING_PSET: &str = "CadCraft_Opening";
pub const DETAIL_PSET: &str = "CadCraft_OpeningDetail";
pub const STYLE_ID_PSET: &str = "CadCraft_OpeningStyle";
const PROUD: f64 = 10.0;
const FRAME: f64 = 1.5 * IN;
const LEAF: f64 = 1.75 * IN;
const WFRAME: f64 = 2.0 * IN;
const WDEPTH: f64 = 4.5 * IN;
const GLASS: f64 = 6.0;
/// the floor of a size: `FLOOR` of draw-advice.js
pub const FLOOR: f64 = 10.0;

fn fail(key: &str) -> JsErr {
    key_err(key)
}
fn fam_err(e: &FamErr) -> JsErr {
    key_err(&e.key)
}
fn type_err(what: &str) -> JsErr {
    JsErr(format!("TypeError: {what}"))
}

/// A door or window as `readOpenings` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening17 {
    pub id: Id,
    pub guid: String,
    pub door: bool,
    pub type_key: String,
    pub type_name: String,
    pub opening_id: Id,
    pub opening: String,
    pub wall: Id,
    pub wall_guid: String,
    pub storey: Option<Id>,
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub hand: String,
    pub face: String,
    pub name: String,
    pub mark: String,
    pub family: String,
    pub type_id: Option<Id>,
    pub size_name: String,
    pub values: Map<String, J>,
    pub head: Option<Head>,
    pub instance: Map<String, J>,
    /// a Library door or window (not handled here)
    pub library: bool,
    pub shade: Option<Shade>,
    pub project: Option<Project>,
    pub detail: Option<Detail>,
    pub style: Option<String>,
    pub keynote: Option<String>,
}
impl Opening17 {
    pub fn kind(&self) -> &'static str {
        if self.door { "door" } else { "window" }
    }
}

/// `raised(host)`: a wall's base above its level (a course): the top is measured from the base.
fn raised(host: &ModelWall) -> f64 {
    m::max(0.0, host.base.base_offset)
}

/// `doorSill(w, host, sill)`
pub fn door_sill(w: &mut W<'_>, host: &ModelWall, sill: f64) -> R<f64> {
    if !(sill > 0.0) {
        return Ok(0.0);
    }
    let levels = read_levels(w)?;
    let Some(base) = levels.iter().find(|l| Some(l.id) == host.base.storey) else { return Ok(0.0) };
    if wall_levels_passed(host, &levels).iter().any(|l| (l.elevation - base.elevation - sill).abs() <= 1.0) { Ok(sill) } else { Ok(0.0) }
}

/// `fitOffset(wall, width, offset, { gap })`
pub fn fit_offset(len: f64, width: f64, offset: f64, gap: f64) -> Option<f64> {
    let max = len - width - gap;
    if max < gap - 1e-6 {
        return None;
    }
    Some(m::max(gap, m::min(max, offset)))
}

/// The wall's lateral extent at an opening (`openingFit`): (t, c, y0, y1).
pub fn opening_fit(host: &ModelWall, offset: f64, width: f64) -> (f64, f64, f64, f64) {
    let row = taper_row(host);
    let bulge = !(host.bulge == 0.0 || host.bulge.is_nan());
    if taper_of(&row).is_none() || bulge {
        return (host.base.t, 0.0, -host.base.t / 2.0, host.base.t / 2.0);
    }
    let mm = faces_at(&row, offset + width / 2.0, None);
    let a = faces_at(&row, offset, None);
    let b = faces_at(&row, offset + width, None);
    let c = (mm.0 + mm.1) / 2.0;
    (mm.0 - mm.1, c, m::min(a.1, b.1) - c, m::max(a.0, b.0) - c)
}

/// How far a curved wall's faces lie out of the straight line square to the wall at an opening's middle (`curveShifts`).
#[derive(Clone, Copy, Debug)]
pub struct CurveShifts {
    r: f64,
    sg: f64,
    s: f64,
    w: f64,
    t: f64,
}
impl CurveShifts {
    fn at(&self, off: f64, x: f64) -> f64 {
        let rho = self.r - off * self.sg;
        let dx = x - self.w / 2.0;
        if dx.abs() < rho * 0.98 { self.s * self.sg * (rho - (rho * rho - dx * dx).sqrt()) } else { f64::NAN }
    }
    pub fn face(&self, x: f64) -> f64 {
        self.at(self.s * self.t / 2.0, x)
    }
    pub fn inner(&self, x: f64) -> f64 {
        self.at(-self.s * self.t / 2.0, x)
    }
}
/// `curveShifts(host, op)`: None for a straight wall.
pub fn curve_shifts(host: &ModelWall, face_right: bool, width: f64) -> Option<CurveShifts> {
    if host.bulge == 0.0 || host.bulge.is_nan() {
        return None;
    }
    let k = arc_of(host.base.a, host.base.b, host.bulge)?;
    Some(CurveShifts { r: k.r, sg: k.sg, s: if face_right { -1.0 } else { 1.0 }, w: width, t: host.base.t })
}

/// Run `f` with the wall as projecting-window.js reads it.
fn with_pwall<T>(host: &ModelWall, face_right: bool, width: f64, f: impl FnOnce(&PWall<'_>) -> T) -> T {
    let cs = curve_shifts(host, face_right, width);
    match cs {
        Some(c) => {
            let face = move |x: f64| c.face(x);
            let inner = move |x: f64| c.inner(x);
            f(&PWall { t: host.base.t, face_shift: Some(&face), inner_shift: Some(&inner) })
        }
        None => f(&PWall::plain(host.base.t)),
    }
}

// ------------------------------------------------------------------------------------------------------- reading

fn keynote_key(w: &mut W<'_>, id: Id) -> R<Option<String>> {
    Ok(w.read_pset(id, "CadCraft_Keynote")?.and_then(|p| p.get("Key").filter(|v| v.truthy()).map(P::string)))
}

/// `typeOf(w, id)`: the type an element is defined by (IfcRelDefinesByType), or None.
pub fn type_of(w: &mut W<'_>, id: Id) -> R<Option<Id>> {
    let mut out = None;
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let r = w.must(rid)?;
        if r.a("RelatedObjects").hrefs().contains(&id) {
            out = r.a("RelatingType").href();
        }
    }
    Ok(out)
}

fn ps_opt(ps: &HashMap<String, P>, k: &str) -> Option<f64> {
    match ps.get(k) {
        None | Some(P::Undef) | Some(P::Null) => None,
        Some(v) => Some(v.number()),
    }
}
fn ps_len(w: &W<'_>, ps: &HashMap<String, P>, k: &str) -> Option<f64> {
    ps_opt(ps, k).map(|v| m::round(v * w.unit_mm * 1e6) / 1e6)
}

const SHADE_LEN: [(&str, &str); 8] = [
    ("projection", "Projection"),
    ("thickness", "Thickness"),
    ("above", "Above"),
    ("past", "Past"),
    ("depth", "Depth"),
    ("blade", "Blade"),
    ("spacing", "Spacing"),
    ("standoff", "Standoff"),
];
/// `readShade(w, id)`
fn read_shade(w: &mut W<'_>, id: Id) -> R<Option<Shade>> {
    let Some(ps) = w.read_pset(id, SUNSHADE_PSET)? else { return Ok(None) };
    let Some(kind) = ps.get("Kind").filter(|v| v.truthy()) else { return Ok(None) };
    let mut raw = RawShade::new(&kind.string());
    raw.count = ps.get("Count").map_or(f64::NAN, P::number);
    raw.tilt = ps.get("Tilt").map_or(f64::NAN, P::number);
    raw.latitude = ps.get("Latitude").map_or(f64::NAN, P::number);
    for (k, n) in SHADE_LEN {
        if let Some(v) = ps_opt(&ps, n) {
            let v = v * w.unit_mm;
            match k {
                "projection" => raw.projection = v,
                "thickness" => raw.thickness = v,
                "above" => raw.above = v,
                "past" => raw.past = v,
                "depth" => raw.depth = v,
                "blade" => raw.blade = v,
                "spacing" => raw.spacing = v,
                _ => raw.standoff = v,
            }
        }
    }
    Ok(ss::clean_shade(Some(&raw)))
}
fn write_shade(w: &mut W<'_>, id: Id, shade: Option<&Shade>) -> R<()> {
    drop_own_pset(w, id, SUNSHADE_PSET)?;
    let Some(s) = shade else { return Ok(()) };
    let l = |w: &W<'_>, v: f64| P::Num(round6(w.u(v)));
    let mut rows = vec![row("Kind", "IFCLABEL", P::s(&s.kind))];
    for (k, n) in SHADE_LEN {
        let v = match k {
            "projection" => s.projection,
            "thickness" => s.thickness,
            "above" => s.above,
            "past" => s.past,
            "depth" => s.depth,
            "blade" => s.blade,
            "spacing" => s.spacing,
            _ => s.standoff,
        };
        if let Some(v) = v {
            rows.push(row(n, "IFCPOSITIVELENGTHMEASURE", l(w, v)));
        }
    }
    if let Some(c) = s.count {
        rows.push(row("Count", "IFCINTEGER", P::Num(c)));
    }
    if let Some(t) = s.tilt {
        rows.push(row("Tilt", "IFCREAL", P::Num(t)));
    }
    if let Some(lat) = s.latitude.filter(|v| v.is_finite()) {
        rows.push(row("Latitude", "IFCREAL", P::Num(lat)));
    }
    w.upsert_pset(id, SUNSHADE_PSET, &rows)?;
    Ok(())
}

const PROJECT_LEN: [(&str, &str); 9] = [
    ("out", "Out"),
    ("seat", "Seat"),
    ("seatIn", "SeatIn"),
    ("head", "Head"),
    ("over", "Overhang"),
    ("frame", "Frame"),
    ("glass", "Glass"),
    ("sill", "SillThickness"),
    ("sillOut", "SillPast"),
];
fn project_field<'a>(p: &'a mut Project, k: &str) -> &'a mut Option<f64> {
    match k {
        "out" => &mut p.out,
        "seat" => &mut p.seat,
        "seatIn" => &mut p.seat_in,
        "head" => &mut p.head,
        "over" => &mut p.over,
        "frame" => &mut p.frame,
        "glass" => &mut p.glass,
        "sill" => &mut p.sill,
        _ => &mut p.sill_out,
    }
}
fn project_get(p: &Project, k: &str) -> Option<f64> {
    match k {
        "out" => p.out,
        "seat" => p.seat,
        "seatIn" => p.seat_in,
        "head" => p.head,
        "over" => p.over,
        "frame" => p.frame,
        "glass" => p.glass,
        "sill" => p.sill,
        _ => p.sill_out,
    }
}
/// `readProject(w, id)`
fn read_project(w: &mut W<'_>, id: Id) -> R<Option<Project>> {
    let Some(ps) = w.read_pset(id, pw::PROJECT_PSET)? else { return Ok(None) };
    let Some(kind) = ps.get("Kind").filter(|v| v.truthy()) else { return Ok(None) };
    let mut raw = Project { kind: kind.string(), ..Project::default() };
    raw.angle = ps_opt(&ps, "Angle");
    raw.panes = ps_opt(&ps, "Panes");
    if let Some(P::Str(_)) = ps.get("Style")
        && let Some(s) = ps.get("Style").filter(|v| v.truthy())
    {
        raw.style = Some(s.string());
    }
    for (k, n) in PROJECT_LEN {
        *project_field(&mut raw, k) = ps_len(w, &ps, n);
    }
    Ok(Some(raw))
}
fn write_project(w: &mut W<'_>, id: Id, p: Option<&Project>) -> R<()> {
    drop_own_pset(w, id, pw::PROJECT_PSET)?;
    let Some(p) = p else { return Ok(()) };
    let mut rows = vec![row("Kind", "IFCLABEL", P::s(&p.kind))];
    for (k, n) in PROJECT_LEN {
        if let Some(v) = project_get(p, k)
            && (!(k == "sill" || k == "sillOut") || p.sill.is_some_and(|s| s > 0.0))
        {
            rows.push(row(n, "IFCLENGTHMEASURE", P::Num(round6(w.u(v)))));
        }
    }
    if let Some(a) = p.angle {
        rows.push(row("Angle", "IFCREAL", P::Num(a)));
    }
    if let Some(a) = p.panes {
        rows.push(row("Panes", "IFCINTEGER", P::Num(a)));
    }
    if let Some(s) = p.style.as_ref().filter(|s| !s.is_empty()) {
        rows.push(row("Style", "IFCLABEL", P::s(s)));
    }
    w.upsert_pset(id, pw::PROJECT_PSET, &rows)?;
    Ok(())
}

const DETAIL_ROWS: [(&str, &str, &str); 10] = [
    ("barsAcross", "BarsAcross", "IFCINTEGER"),
    ("barsUp", "BarsUp", "IFCINTEGER"),
    ("barWidth", "BarWidth", "len"),
    ("pivot", "PivotOffset", "len"),
    ("wings", "Wings", "IFCINTEGER"),
    ("blades", "Blades", "IFCINTEGER"),
    ("pitch", "BladePitch", "len"),
    ("fill", "BladeFill", "IFCLABEL"),
    ("panels", "Panels", "IFCINTEGER"),
    ("track", "TrackBeyond", "len"),
];
fn detail_num(d: &Detail, k: &str) -> Option<f64> {
    match k {
        "barsAcross" => d.bars_across,
        "barsUp" => d.bars_up,
        "barWidth" => d.bar_width,
        "pivot" => d.pivot,
        "wings" => d.wings,
        "blades" => d.blades,
        "pitch" => d.pitch,
        "panels" => d.panels,
        _ => d.track,
    }
}
/// `readDetail(w, id)`
pub fn read_detail(w: &mut W<'_>, id: Id) -> R<Option<Detail>> {
    let Some(ps) = w.read_pset(id, DETAIL_PSET)? else { return Ok(None) };
    let mut out = Detail::default();
    for (k, n, ty) in DETAIL_ROWS {
        let Some(v) = ps_opt(&ps, n) else { continue };
        if ty == "IFCLABEL" {
            out.fill = Some(ps.get(n).map(P::string).unwrap_or_default());
            continue;
        }
        let v = if ty == "len" { m::round(v * w.unit_mm * 1e6) / 1e6 } else { v };
        match k {
            "barsAcross" => out.bars_across = Some(v),
            "barsUp" => out.bars_up = Some(v),
            "barWidth" => out.bar_width = Some(v),
            "pivot" => out.pivot = Some(v),
            "wings" => out.wings = Some(v),
            "blades" => out.blades = Some(v),
            "pitch" => out.pitch = Some(v),
            "panels" => out.panels = Some(v),
            _ => out.track = Some(v),
        }
    }
    Ok(Some(out))
}
/// `writeDetail(w, id, detail)`
pub fn write_detail(w: &mut W<'_>, id: Id, detail: Option<&Detail>) -> R<()> {
    drop_own_pset(w, id, DETAIL_PSET)?;
    let Some(d) = detail else { return Ok(()) };
    let mut rows = Vec::new();
    for (k, n, ty) in DETAIL_ROWS {
        if ty == "IFCLABEL" {
            if let Some(f) = &d.fill {
                rows.push(row(n, ty, P::s(f)));
            }
        } else if let Some(v) = detail_num(d, k) {
            rows.push(if ty == "len" { row(n, "IFCLENGTHMEASURE", P::Num(round6(w.u(v)))) } else { row(n, ty, P::Num(v)) });
        }
    }
    w.upsert_pset(id, DETAIL_PSET, &rows)?;
    Ok(())
}
/// `readStyleId(w, id)`
pub fn read_style_id(w: &mut W<'_>, id: Id) -> R<Option<String>> {
    Ok(w.read_pset(id, STYLE_ID_PSET)?.and_then(|p| match p.get("StyleId") {
        Some(v @ P::Str(_)) if v.truthy() => Some(v.string()),
        _ => None,
    }))
}
/// `writeStyleId(w, id, styleId)`
pub fn write_style_id(w: &mut W<'_>, id: Id, style_id: Option<&str>) -> R<()> {
    let style_id = style_id.filter(|s| !s.is_empty());
    if read_style_id(w, id)?.as_deref() == style_id {
        return Ok(());
    }
    drop_own_pset(w, id, STYLE_ID_PSET)?;
    if let Some(s) = style_id {
        w.upsert_pset(id, STYLE_ID_PSET, &[row("StyleId", "IFCIDENTIFIER", P::s(s))])?;
    }
    Ok(())
}

fn pv_json(v: &ParamValue) -> J {
    v.to_json()
}

/// `readOpenings(w, storey, walls)`
pub fn read_openings(w: &mut W<'_>, storey: Option<Id>, walls: &[ModelWall]) -> R<Vec<Opening17>> {
    let r = w.host_index()?;
    let mut out = Vec::new();
    for cls in ["IFCDOOR", "IFCWINDOW"] {
        let door = cls == "IFCDOOR";
        for id in w.ids(cls) {
            let Some(ps) = w.read_pset(id, if door { DOOR_PSET } else { WINDOW_PSET })? else { continue };
            let Some(opening_id) = r.filled_by.get(&id_key(id)).copied() else { continue };
            let Some(wall_id) = r.void_host.get(&id_key(opening_id)).copied() else { continue };
            let Some(wall) = walls.iter().find(|x| x.base.id == wall_id) else { continue };
            if let Some(s) = storey
                && wall.base.storey != Some(s)
            {
                continue;
            }
            let line = w.must(id)?;
            let op = w.must(opening_id)?;
            let olp = op.a("ObjectPlacement").href().ok_or_else(|| type_err("ObjectPlacement"))?;
            let mm = w.rel_matrix(wall.base.lp, olp)?;
            let type_id = type_of(w, id)?;
            let library = ps.get("Library").is_some_and(P::truthy);
            let size = match (type_id, library) {
                (Some(t), false) => family_index(w)?.sizes.into_iter().find(|(i, _)| *i == t).map(|(_, s)| s),
                _ => None,
            };
            let fam_key = {
                let a = ps_str(&ps, "Family");
                if !a.is_empty() {
                    a
                } else if let Some(s) = size.as_ref().filter(|s| !s.family.is_empty()) {
                    s.family.clone()
                } else {
                    ps_str(&ps, "TypeKey")
                }
            };
            let instance = if library {
                Map::new()
            } else {
                let k0 = {
                    let a = ps_str(&ps, "Family");
                    if !a.is_empty() { a } else { size.as_ref().map(|s| s.family.clone()).unwrap_or_default() }
                };
                match family_for(w, Some(&k0))? {
                    Some(f0) => read_instance(w, id, &f0).iter().map(|(k, v)| (k.clone(), pv_json(v))).collect(),
                    None => Map::new(),
                }
            };
            let width = ps_num(&ps, "Width") * w.unit_mm;
            let head = read_head(w, opening_id)?;
            let shade = if !door && !library { read_shade(w, id)? } else { None };
            let project = if !door && !library { read_project(w, id)? } else { None };
            let detail = if library { None } else { read_detail(w, id)? };
            let style = if library { None } else { read_style_id(w, id)? };
            out.push(Opening17 {
                id,
                guid: line.a("GlobalId").val_str().unwrap_or_default(),
                door,
                type_key: ps_str(&ps, "TypeKey"),
                type_name: crate::draw::levels::name_or(line.a("ObjectType"), line.a("Name"), ""),
                opening_id,
                opening: op.a("GlobalId").val_str().unwrap_or_default(),
                wall: wall_id,
                wall_guid: wall.base.guid.clone(),
                storey: wall.base.storey,
                offset: host_offset(wall.base.a, wall.base.b, wall.bulge, &mm, width),
                width,
                height: ps_num(&ps, "Height") * w.unit_mm,
                sill: mm[14] + wall.base.base_offset,
                hand: if ps.get("Hand").and_then(P::as_str).as_deref() == Some("b") { "b".into() } else { "a".into() },
                face: if ps.get("Face").and_then(P::as_str).as_deref() == Some("right") { "right".into() } else { "left".into() },
                name: line.a("Name").text_or_empty(),
                mark: line.a("Tag").text_or_empty(),
                family: fam_key,
                type_id,
                size_name: size.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
                values: size.map(|s| s.values).unwrap_or_default(),
                head,
                instance,
                library,
                shade,
                project,
                detail,
                style,
                keynote: keynote_key(w, id)?,
            });
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------------- the body

/// The family of a door / window: its key's recipe (a family of the same kind), else its starter kind's.
fn opening_family(w: &mut W<'_>, key: &str, ty: &StarterOpening) -> R<Option<Family>> {
    if let Some(fam) = family_for(w, Some(key))?
        && fam.host == "wall"
        && starter_opening(&fam.base).is_some_and(|b| b.door == ty.door)
    {
        return Ok(Some(fam));
    }
    family_for(w, Some(ty.key))
}

/// A starter door's boxes in the opening's axes (x along, y across the wall, z up).
pub fn door_parts(ty: &StarterOpening, width: f64, height: f64, face_right: bool, t: f64) -> Vec<([f64; 6], &'static str)> {
    let (wd, ht) = (width, height);
    let f = m::min(FRAME, wd / 6.0);
    let mut out: Vec<([f64; 6], &'static str)> = Vec::new();
    let mut bx = |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, st: &'static str| out.push(([x0, y0, z0, x1, y1, z1], st));
    let (y0, y1) = (-t / 2.0, t / 2.0);
    bx(0.0, y0, 0.0, f, y1, ht, "frame");
    bx(wd - f, y0, 0.0, wd, y1, ht, "frame");
    bx(f, y0, ht - f, wd - f, y1, ht, "frame");
    let s = if face_right { -1.0 } else { 1.0 };
    let ly0 = if s > 0.0 { y1 - LEAF } else { y0 };
    let ly1 = if s > 0.0 { y1 } else { y0 + LEAF };
    let inner = wd - 2.0 * f;
    let top = ht - f;
    if ty.garage {
        bx(f, -LEAF / 2.0, 0.0, wd - f, LEAF / 2.0, top, "garage");
    } else if ty.pivot {
        bx(f, -LEAF / 2.0, 0.0, wd - f, LEAF / 2.0, top - 3.0, "leaf");
    } else if ty.revolving {
        bx(f, -LEAF / 2.0, 0.0, wd - f, LEAF / 2.0, top, "glass");
        bx(wd / 2.0 - LEAF / 2.0, -wd / 2.0, 0.0, wd / 2.0 + LEAF / 2.0, wd / 2.0, top, "glass");
    } else if ty.slide {
        let half = inner / 2.0 + 25.0;
        bx(f, -LEAF, 0.0, f + half, 0.0, top, "glass");
        bx(wd - f - half, 0.0, 0.0, wd - f, LEAF, top, "glass");
        bx(f, -LEAF, 0.0, f + 40.0, 0.0, top, "leaf");
        bx(wd - f - 40.0, 0.0, 0.0, wd - f, LEAF, top, "leaf");
    } else if ty.pocket || ty.bifold {
        bx(f, -LEAF / 2.0, 0.0, wd - f, LEAF / 2.0, top, "leaf");
    } else if ty.barn {
        let yb = if s > 0.0 { y1 } else { y0 - LEAF };
        let yt = if s > 0.0 { y1 + LEAF } else { y0 };
        bx(-50.0, yb, 0.0, wd + 50.0, yt, ht + 25.0, "leaf");
        bx(-50.0, if s > 0.0 { yt } else { yb - 25.0 }, ht + 40.0, 2.0 * wd, if s > 0.0 { yt + 25.0 } else { yb }, ht + 80.0, "frame");
    } else if ty.sidelites != 0.0 {
        let sl = m::min(ty.sidelites, wd / 4.0);
        bx(f, -GLASS / 2.0, 0.0, f + sl, GLASS / 2.0, top, "glass");
        bx(wd - f - sl, -GLASS / 2.0, 0.0, wd - f, GLASS / 2.0, top, "glass");
        bx(f + sl, y0, 0.0, f + sl + f, y1, top, "frame");
        bx(wd - f - sl - f, y0, 0.0, wd - f - sl, y1, top, "frame");
        bx(f + sl + f, ly0, 0.0, wd - f - sl - f, ly1, top - 3.0, "leaf");
    } else if ty.leaves == 2 {
        if ty.glazed {
            for (a, b) in [(f, f + inner / 2.0 - 2.0), (f + inner / 2.0 + 2.0, wd - f)] {
                let st = 100.0;
                bx(a, ly0, 0.0, a + st, ly1, top - 3.0, "leaf");
                bx(b - st, ly0, 0.0, b, ly1, top - 3.0, "leaf");
                bx(a + st, ly0, 0.0, b - st, ly1, 200.0, "leaf");
                bx(a + st, ly0, top - 3.0 - st, b - st, ly1, top - 3.0, "leaf");
                bx(a + st, (ly0 + ly1) / 2.0 - GLASS / 2.0, 200.0, b - st, (ly0 + ly1) / 2.0 + GLASS / 2.0, top - 3.0 - st, "glass");
            }
        } else {
            bx(f, ly0, 0.0, f + inner / 2.0 - 2.0, ly1, top - 3.0, "leaf");
            bx(f + inner / 2.0 + 2.0, ly0, 0.0, wd - f, ly1, top - 3.0, "leaf");
        }
    } else {
        bx(f, ly0, 0.0, wd - f, ly1, top - 3.0, "leaf");
    }
    out
}

/// `windowWell(op, thickness)`: x0, x1, near, far, bottom, top, gauge
pub fn window_well(width: f64, height: f64, thickness: f64) -> [f64; 7] {
    let w = m::max(48.0 * IN, width + 12.0 * IN);
    [(width - w) / 2.0, (width + w) / 2.0, thickness / 2.0, thickness / 2.0 + 36.0 * IN, -6.0 * IN, height, IN]
}

/// A starter window's boxes: frame (at the face it sits on), sashes' rails and stiles, glass, the well.
pub fn window_parts(ty: &StarterOpening, width: f64, height: f64, face_right: bool, t: f64) -> Vec<([f64; 6], &'static str)> {
    let (wd, ht) = (width, height);
    let f = m::min(m::min(WFRAME, wd / 6.0), ht / 6.0);
    let mut out: Vec<([f64; 6], &'static str)> = Vec::new();
    let mut bx = |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, st: &'static str| out.push(([x0, y0, z0, x1, y1, z1], st));
    let d = m::min(WDEPTH, t);
    let s = if face_right { -1.0 } else { 1.0 };
    let y0 = if s > 0.0 { t / 2.0 - d } else { -t / 2.0 };
    let y1 = y0 + d;
    bx(0.0, y0, 0.0, f, y1, ht, "frame");
    bx(wd - f, y0, 0.0, wd, y1, ht, "frame");
    bx(f, y0, 0.0, wd - f, y1, f, "frame");
    bx(f, y0, ht - f, wd - f, y1, ht, "frame");
    let gy = (y0 + y1) / 2.0;
    if ty.rail {
        let mm = ht / 2.0;
        bx(f, y0 + d * 0.15, mm - f / 2.0, wd - f, y1 - d * 0.15, mm + f / 2.0, "frame");
    }
    if ty.stile {
        let mm = wd / 2.0;
        bx(mm - f / 2.0, y0 + d * 0.15, f, mm + f / 2.0, y1 - d * 0.15, ht - f, "frame");
    }
    bx(f, gy - GLASS / 2.0, f, wd - f, gy + GLASS / 2.0, ht - f, "glass");
    if ty.well {
        let [x0, x1, near, far, bottom, top, gauge] = window_well(wd, ht, t);
        let yy = |v: f64| s * v;
        let mut wall = |a: f64, b: f64, c: f64, dd: f64| bx(a, m::min(yy(b), yy(dd)), bottom, c, m::max(yy(b), yy(dd)), top, "frame");
        wall(x0 - gauge, near, x0, far + gauge);
        wall(x1, near, x1 + gauge, far + gauge);
        wall(x0, far, x1, far + gauge);
    }
    out
}

/// `solidItems(w, solids)`: the solids of opening-kinds.js as styled IFC items, in the opening's axes.
pub fn solid_items(w: &mut W<'_>, solids: &[Solid]) -> R<Vec<Id>> {
    let mut styles: Vec<(&'static str, Id)> = Vec::new();
    let mut out = Vec::new();
    for q in solids {
        let key = q.style();
        let st = match styles.iter().find(|(k, _)| *k == key) {
            Some((_, s)) => *s,
            None => {
                let d = style_of(key).unwrap_or(&fm::STYLES[0]);
                let s = w.surface_style(&t0(d.name), d.rgb, d.tr)?;
                styles.push((key, s));
                s
            }
        };
        let it = match q {
            Solid::Box { b, .. } => w.boxx(b[0], b[1], b[2], b[3], b[4], b[5])?,
            Solid::Poly { pts, z0, z1, .. } => {
                let p = w.profile(pts, None)?;
                w.extrude(p, *z0, z1 - z0)?
            }
            Solid::Section { pts, x0, x1, .. } => {
                let p = w.profile(pts, None)?;
                let fr = w.axis_frame([*x0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])?;
                w.extrude_at(p, fr, x1 - x0, [0.0, 0.0, 1.0])?
            }
        };
        w.style_item(it, st)?;
        out.push(it);
    }
    Ok(out)
}

fn surface(w: &mut W<'_>, key: &str) -> R<Id> {
    let d = style_of(key).unwrap_or(&fm::STYLES[0]);
    w.surface_style(&t0(d.name), d.rgb, d.tr)
}

/// `panelOperation(w, typeId, hand)`: a tilt and turn window's type says how its sash moves.
fn panel_operation(w: &mut W<'_>, type_id: Option<Id>, hand: &str) -> R<()> {
    let Some(type_id) = type_id else { return Ok(()) };
    if !w.v4 {
        return Ok(());
    }
    let tl = w.must(type_id)?;
    for h in tl.a("HasPropertySets").hrefs() {
        if let Some(l) = w.line(h)?
            && l.class.to_ascii_uppercase().contains("WINDOWPANELPROPERTIES")
        {
            return Ok(());
        }
    }
    let g = w.guid();
    let oh = w.owner_history();
    let kind = if hand == "b" { "TILTANDTURNRIGHTHAND" } else { "TILTANDTURNLEFTHAND" };
    let pp =
        w.make("IFCWINDOWPANELPROPERTIES", vec![g, oh, JV::Null, JV::Null, JV::s(kind), JV::s("MIDDLE"), JV::Null, JV::Null, JV::Null])?;
    let mut l = w.touch(type_id)?;
    let mut list: Vec<JV> = tl.a("HasPropertySets").hrefs().into_iter().map(JV::H).collect();
    list.push(JV::H(pp));
    l.set("HasPropertySets", JV::L(list));
    w.write(&mut l)?;
    Ok(())
}

/// What an opening is written from.
#[derive(Clone, Debug, PartialEq)]
pub struct OpSpec17 {
    pub door: bool,
    pub type_key: String,
    pub family: String,
    pub values: Map<String, J>,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub hand: String,
    pub face: String,
    pub offset: f64,
    pub detail: Option<Detail>,
    pub style: Option<String>,
    pub instance: Map<String, J>,
    pub shade: Option<Shade>,
    pub project: Option<Project>,
    pub guid: String,
}

fn num_j(v: f64) -> J {
    crate::jsv::jnum(v)
}

fn project_items(w: &mut W<'_>, op: &OpSpec17, host: &ModelWall, project: &Project) -> R<Vec<Id>> {
    let frame = surface(w, "frame")?;
    let glass = surface(w, "glass")?;
    let right = op.face == "right";
    let s = if right { -1.0 } else { 1.0 };
    let t = host.base.t;
    let inner = -s * t / 2.0;
    let win = PWin { width: op.width, height: op.height, face_right: right };
    let sols = with_pwall(host, right, op.width, |wall| pw::project_solids(project, &win, wall));
    let mut items = Vec::new();
    for q in sols {
        let (mut z0, mut z1) = (q.z0, q.z1);
        let mut pts = q.pts.clone();
        if q.part == "seat" {
            z0 += 1.0;
            z1 += 1.0;
            pts = pts.iter().map(|[x, y]| [*x, if (y - inner).abs() < 0.01 { y + s } else { *y }]).collect();
        }
        if q.part == "sill" {
            pts = pts.iter().map(|[x, y]| [*x, if (y - s * t / 2.0).abs() < 0.01 { y - s } else { *y }]).collect();
        }
        let p = w.profile(&pts, None)?;
        let it = w.extrude(p, z0, z1 - z0)?;
        w.style_item(it, if q.tag == "glass" { glass } else { frame })?;
        items.push(it);
    }
    Ok(items)
}

fn shade_items(w: &mut W<'_>, op: &OpSpec17, host: &ModelWall) -> R<Vec<Id>> {
    let mut items = Vec::new();
    let win = ShadeWin { width: op.width, height: op.height, face_right: op.face == "right", offset: f64::NAN };
    let raw = op.shade.as_ref().map(ss::raw_of);
    let sols = ss::shade_solids(raw.as_ref(), &win, host.base.t);
    if sols.is_empty() {
        return Ok(items);
    }
    let st = w.surface_style(&t0("shade.style"), [0.62, 0.64, 0.66], 0.0)?;
    for q in sols {
        let frame = w.axis_frame([q.x0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])?;
        let p = w.profile(&q.pts, None)?;
        let it = w.extrude_at(p, frame, q.x1 - q.x0, [0.0, 0.0, 1.0])?;
        w.style_item(it, st)?;
        items.push(it);
    }
    Ok(items)
}

fn j_map(base: &Map<String, J>, more: &Map<String, J>, width: f64, height: f64) -> Map<String, J> {
    let mut m = base.clone();
    for (k, v) in more {
        m.insert(k.clone(), v.clone());
    }
    m.insert("Width".into(), num_j(width));
    m.insert("Height".into(), num_j(height));
    m
}

/// `writeOpening(w, { id, opening }, op, host)`: shapes, psets and quantities of a door / window and its opening.
pub fn write_opening(w: &mut W<'_>, id: Id, opening: Id, op: &mut OpSpec17, host: &ModelWall) -> R<()> {
    let ty = starter_opening(&op.type_key).unwrap_or_else(|| if op.door { door_types().remove(0) } else { window_types().remove(0) });
    let (t, _c, y0, y1) = opening_fit(host, op.offset, op.width);
    let right = op.face == "right";
    if !op.door && op.project.is_some() {
        let win = PWin { width: op.width, height: op.height, face_right: right };
        let pr = op.project.clone().unwrap_or_default();
        let (np, _cut) = with_pwall(host, right, op.width, |wall| pw::fit_project(&pr, &win, Some(wall)));
        op.project = np;
    }
    let fam = opening_family(w, if op.family.is_empty() { &op.type_key } else { &op.family }, &ty)?.ok_or_else(|| type_err("fam"))?;
    let vals = j_map(&op.values, &op.instance, op.width, op.height);
    let ec = eval_ctx(w)?;
    let mut cx: EvalCtx<'_> = ec.ctx();
    cx.wall_thickness = Some(t);
    cx.face = Some(if right { -1.0 } else { 1.0 });
    let ev = evaluate_family(&fam, Some(&vals), &cx).map_err(|e| fam_err(&e))?;
    // the opening's own body
    let cut = opening_cut(host.base.a, host.base.b, host.bulge, host.base.t, op.offset, op.width, PROUD);
    let cutsolid = match cut {
        Some(c) => {
            let p = w.profile(&c, None)?;
            w.extrude(p, 0.0, op.height)?
        }
        None => w.boxx(0.0, y0 - PROUD, 0.0, op.width, y1 + PROUD, op.height)?,
    };
    let r = w.rep("body", "Body", "SweptSolid", &[cutsolid])?;
    w.set_shape(opening, &[r])?;
    drop_own_pset(w, opening, SHAPE_PSET)?;
    let projecting = !op.door && op.project.is_some();
    let kd = KindOp { door: op.door, width: op.width, height: op.height, face_right: right, hand_b: op.hand == "b" };
    let special = if !projecting && fam.key == ty.key && !(fam.revision.unwrap_or(0) > 1) {
        kind_solids(Some(&ty), &kd, t, op.detail.as_ref())
    } else {
        None
    };
    let (mut items, mut body_type): (Vec<Id>, String) = if projecting {
        let pr = op.project.clone().unwrap_or_default();
        (project_items(w, op, host, &pr)?, "SweptSolid".into())
    } else if let Some(sp) = &special {
        (solid_items(w, sp)?, "SweptSolid".into())
    } else {
        let b = body_items(w, &ev)?;
        (b.items, b.type_)
    };
    let bars = op.detail.as_ref().map_or(0.0, |d| d.bars_across.unwrap_or(0.0) + d.bars_up.unwrap_or(0.0));
    if !projecting && bars > 0.0 {
        let parts = if op.door { door_parts(&ty, op.width, op.height, right, t) } else { window_parts(&ty, op.width, op.height, right, t) };
        let bs = bar_solids(&parts, Some(&ty), op.detail.as_ref());
        items.extend(solid_items(w, &bs)?);
    }
    let shade = if !op.door && op.shade.is_some() { shade_items(w, op, host)? } else { Vec::new() };
    if !shade.is_empty() && body_type == "SweptSolid" && !projecting {
        body_type = "SolidModel".into();
    }
    items.extend(shade);
    let r = w.rep("body", "Body", &body_type, &items)?;
    w.set_shape(id, &[r])?;
    if !op.door {
        write_shade(w, id, op.shade.as_ref())?;
        write_project(w, id, op.project.as_ref())?;
    }
    write_detail(w, id, op.detail.as_ref())?;
    write_style_id(w, id, op.style.as_deref())?;
    if ty.tiltturn {
        let tid = type_of(w, id)?;
        panel_operation(w, tid, &op.hand)?;
    }
    let external = w.read_pset(host.base.id, "Pset_WallCommon")?.and_then(|p| p.get("IsExternal").cloned()).is_some_and(|v| v.truthy());
    let u = |w: &W<'_>, v: f64| P::Num(round6(w.u(v)));
    let mut rows = vec![
        row("TypeKey", "IFCIDENTIFIER", P::s(&op.type_key)),
        row("Family", "IFCIDENTIFIER", P::s(&fam.key)),
        row("Width", "IFCPOSITIVELENGTHMEASURE", u(w, op.width)),
        row("Height", "IFCPOSITIVELENGTHMEASURE", u(w, op.height)),
        row("Sill", "IFCLENGTHMEASURE", u(w, op.sill)),
        row("Hand", "IFCLABEL", P::s(&op.hand)),
        row("Face", "IFCLABEL", P::s(&op.face)),
    ];
    if ty.pivot {
        rows.push(row("PivotOffset", "IFCLENGTHMEASURE", u(w, pivot_at(op.width, op.detail.as_ref()))));
    }
    w.upsert_pset(id, if op.door { DOOR_PSET } else { WINDOW_PSET }, &rows)?;
    w.upsert_pset(
        id,
        if op.door { "Pset_DoorCommon" } else { "Pset_WindowCommon" },
        &[row("Reference", "IFCIDENTIFIER", P::s(&fam.name)), row("IsExternal", "IFCBOOLEAN", P::Bool(external))],
    )?;
    let q: Vec<QRow> =
        vec![("Width".into(), "length", op.width), ("Height".into(), "length", op.height), ("Area".into(), "area", op.width * op.height)];
    w.upsert_qto(id, if op.door { "Qto_DoorBaseQuantities" } else { "Qto_WindowBaseQuantities" }, &q)?;
    w.upsert_pset(
        opening,
        OPENING_PSET,
        &[row("Width", "IFCPOSITIVELENGTHMEASURE", u(w, op.width)), row("Height", "IFCPOSITIVELENGTHMEASURE", u(w, op.height))],
    )?;
    let mut l = w.touch(id)?;
    l.set("OverallWidth", JV::Num(round6(w.u(op.width))));
    l.set("OverallHeight", JV::Num(round6(w.u(op.height))));
    if op.door && w.v4 {
        l.set("OperationType", JV::s(ty.op[usize::from(op.hand == "b")]));
    }
    w.write(&mut l)?;
    Ok(())
}

// ------------------------------------------------------------------------------------------------------- writing

/// What a new opening is (`addOpening` spec).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NewOpening17 {
    pub wall: String,
    pub type_key: String,
    pub family: String,
    pub values: Map<String, J>,
    pub instance: Map<String, J>,
    pub size_name: Option<String>,
    pub offset: Option<f64>,
    pub width: f64,
    pub height: f64,
    pub sill: Option<f64>,
    pub hand: String,
    pub face: String,
    pub guid: Option<String>,
    pub opening_guid: Option<String>,
    /// `detail`: None = undefined (a new element), Some(None) = null (a copy of one that has none)
    pub detail: Option<Option<J>>,
    pub style: Option<String>,
    /// a Library door or window (not handled)
    pub library: bool,
}

/// `rangeProblem(fam, values)`: the first value given that is outside its range, else None.
pub fn range_problem(fam: &Family, values: &Map<String, J>) -> Option<FamErr> {
    if fam.script.is_some() {
        return None;
    }
    for p in &fam.params {
        if p.min.is_none() && p.max.is_none() {
            continue;
        }
        let Some(v) = values.get(&p.key).filter(|v| !v.is_null()) else { continue };
        if p.formula.is_some() {
            continue;
        }
        let n = kinds::js_number(v);
        let (lo, hi) = (p.min, p.max);
        if !n.is_finite() || !(lo.is_some_and(|l| n < l - 1e-6) || hi.is_some_and(|h| n > h + 1e-6)) {
            continue;
        }
        let fmt = |x: f64| -> String {
            let r = if x.is_finite() { format!("{x:.11e}").parse::<f64>().unwrap_or(x) } else { x };
            let s = crate::js::num_str(if r == 0.0 { 0.0 } else { r });
            s + if p.kind == "length" {
                " mm"
            } else if p.kind == "angle" {
                "\u{b0}"
            } else {
                ""
            }
        };
        let name = p.label.clone().unwrap_or_else(|| p.key.clone());
        let mut fill = Map::new();
        fill.insert("name".into(), J::String(name));
        let key = match (lo, hi) {
            (None, Some(h)) => {
                fill.insert("max".into(), J::String(fmt(h)));
                "fam.err.range.max"
            }
            (Some(l), None) => {
                fill.insert("min".into(), J::String(fmt(l)));
                "fam.err.range.min"
            }
            (Some(l), Some(h)) => {
                fill.insert("min".into(), J::String(fmt(l)));
                fill.insert("max".into(), J::String(fmt(h)));
                "fam.err.range"
            }
            (None, None) => continue,
        };
        return Some(FamErr { key: key.into(), fill: J::Object(fill) });
    }
    None
}

fn tail_of(w: &mut W<'_>, ty: &StarterOpening, hand_b: bool, wd: f64, ht: f64) -> Vec<JV> {
    let mut tail = vec![JV::Num(round6(w.u(ht))), JV::Num(round6(w.u(wd)))];
    if w.v4 {
        if ty.door {
            tail.extend([JV::s("DOOR"), JV::s(ty.op[usize::from(hand_b)]), JV::Null]);
        } else {
            tail.extend([JV::s("WINDOW"), JV::s(ty.part), JV::Null]);
        }
    }
    tail
}

/// `addOpening(w, spec)` → (id, guid, opening guid)
pub fn add_opening(w: &mut W<'_>, s: &NewOpening17) -> R<(Id, String, String)> {
    if s.library {
        return Err(fail("model.err.libopening"));
    }
    let mut type_key = s.type_key.clone();
    let fam0 = if s.family.is_empty() { None } else { family_for(w, Some(&s.family))? };
    if let Some(f0) = &fam0
        && f0.host == "wall"
        && starter_opening(&f0.base).is_some()
    {
        type_key = f0.base.clone();
    }
    let ty = match starter_opening(&type_key) {
        Some(t) if !t.roof => t,
        _ => return Err(fail("model.err.opentype")),
    };
    let walls = read_model_walls(w, None)?;
    let host = walls.into_iter().find(|x| x.base.guid == s.wall).ok_or_else(|| fail("model.err.nowall"))?;
    let wd = if s.width > 0.0 { s.width } else { ty.width };
    let ht = if s.height > 0.0 { s.height } else { ty.height };
    let sl = if ty.door { door_sill(w, &host, s.sill.unwrap_or(f64::NAN))? } else { s.sill.filter(|v| v.is_finite()).unwrap_or(ty.sill) };
    let off = fit_offset(host.base.len, wd, s.offset.filter(|v| v.is_finite()).unwrap_or((host.base.len - wd) / 2.0), 0.0)
        .ok_or_else(|| fail("model.err.nofit"))?;
    if sl - if ty.door { 0.0 } else { raised(&host) } + ht > host.base.height + 1.0 {
        return Err(fail("model.err.tootall"));
    }
    let og = w.gid(s.opening_guid.as_deref());
    let hf = host_frame(&taper_row(&host), host.bulge, off, wd);
    let olp = w.place_at(Some(host.base.lp), hf.0, hf.1, sl - host.base.base_offset, hf.2)?;
    let oh = w.owner_history();
    let mut args = vec![w.gid_jv(&og), oh, w.l(&t0("model.opening")), JV::Null, JV::Null, JV::H(olp), JV::Null, JV::Null];
    if w.v4 {
        args.push(JV::s("OPENING"));
    }
    let opening = w.make("IFCOPENINGELEMENT", args)?;
    w.note_guid(&og, opening);
    let gg = w.guid();
    let oh = w.owner_history();
    w.make("IFCRELVOIDSELEMENT", vec![gg, oh, JV::Null, JV::Null, JV::H(host.base.id), JV::H(opening)])?;
    let g = w.gid(s.guid.as_deref());
    let lp = w.place_at(Some(olp), 0.0, 0.0, 0.0, 0.0)?;
    let key = if s.family.is_empty() { type_key.clone() } else { s.family.clone() };
    let mut fam = opening_family(w, &key, &ty)?.ok_or_else(|| type_err("fam"))?;
    let given = j_map(&s.values, &s.instance, wd, ht);
    if let Some(e) = range_problem(&fam, &given) {
        return Err(fam_err(&e));
    }
    let name = w.l(&fam.name);
    let hand_b = s.hand == "b";
    let tail = tail_of(w, &ty, hand_b, wd, ht);
    let oh = w.owner_history();
    let mark = next_mark(w, ty.door)?;
    let mut args = vec![w.gid_jv(&g), oh, name.clone(), JV::Null, name, JV::H(lp), JV::Null, w.t("IFCIDENTIFIER", P::s(&mark))];
    args.extend(tail);
    let id = w.make(if ty.door { "IFCDOOR" } else { "IFCWINDOW" }, args)?;
    w.note_guid(&g, id);
    let gg = w.guid();
    let oh = w.owner_history();
    w.make("IFCRELFILLSELEMENT", vec![gg, oh, JV::Null, JV::Null, JV::H(opening), JV::H(id)])?;
    let storey = host.base.storey.ok_or_else(|| type_err("storey"))?;
    w.contain(id, storey)?;
    let mut sv = s.values.clone();
    sv.insert("Width".into(), num_j(wd));
    sv.insert("Height".into(), num_j(ht));
    if ty.tiltturn {
        sv.insert("RightHand".into(), num_j(if hand_b { 1.0 } else { 0.0 }));
    }
    let vals: Map<String, J> = size_values(&fam, Some(&sv)).into_iter().map(|(k, v)| (k, pv_json(&v))).collect();
    let tid = size_type_for(w, &mut fam, Some(&vals), s.size_name.as_deref(), None)?;
    w.relate_type(id, tid)?;
    let detail_raw: Option<&J> = match &s.detail {
        Some(Some(d)) => Some(d),
        _ => None,
    };
    let detail = clean_detail(Some(&ty), detail_raw, s.detail != Some(None));
    let style = match &s.style {
        Some(st) if read_styles(w)?.iter().any(|x| x.id == *st && x.kind == (if ty.door { "door" } else { "window" })) => Some(st.clone()),
        _ => None,
    };
    let inst: Map<String, J> = instance_values(&fam, Some(&s.instance)).into_iter().map(|(k, v)| (k, pv_json(&v))).collect();
    let mut op = OpSpec17 {
        door: ty.door,
        type_key,
        family: fam.key.clone(),
        values: vals,
        width: wd,
        height: ht,
        sill: sl,
        hand: if hand_b { "b".into() } else { "a".into() },
        face: if s.face == "right" { "right".into() } else { "left".into() },
        offset: off,
        detail,
        style,
        instance: inst.clone(),
        shade: None,
        project: None,
        guid: g.clone(),
    };
    write_opening(w, id, opening, &mut op, &host)?;
    write_instance(w, id, &fam, Some(&inst))?;
    Ok((id, g, og))
}

fn drop_rel(w: &mut W<'_>, rid: Id) -> R<()> {
    w.touch_only(rid)?;
    w.api.delete(rid);
    Ok(())
}
/// `retype(w, id, typeId)`: move an element to another type.
fn retype(w: &mut W<'_>, id: Id, type_id: Id) -> R<()> {
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let r = w.must(rid)?;
        if !r.a("RelatedObjects").hrefs().contains(&id) {
            continue;
        }
        if r.a("RelatingType").href() == Some(type_id) {
            return Ok(());
        }
        let rest: Vec<JV> = match r.a("RelatedObjects") {
            JV::L(l) => l.iter().filter(|h| h.href() != Some(id)).cloned().collect(),
            _ => Vec::new(),
        };
        let mut l = w.touch(rid)?;
        if !rest.is_empty() {
            l.set("RelatedObjects", JV::L(rest));
            w.write(&mut l)?;
        } else {
            drop_rel(w, rid)?;
        }
    }
    w.relate_type(id, type_id)?;
    Ok(())
}
fn move_containment(w: &mut W<'_>, id: Id, storey: Id) -> R<()> {
    for rid in w.ids("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
        let r = w.must(rid)?;
        if !r.a("RelatedElements").hrefs().contains(&id) {
            continue;
        }
        let rest: Vec<JV> = match r.a("RelatedElements") {
            JV::L(l) => l.iter().filter(|h| h.href() != Some(id)).cloned().collect(),
            _ => Vec::new(),
        };
        let mut l = w.touch(rid)?;
        if !rest.is_empty() {
            l.set("RelatedElements", JV::L(rest));
            w.write(&mut l)?;
        } else {
            drop_rel(w, rid)?;
        }
    }
    w.contain(id, storey)?;
    Ok(())
}

/// What an opening change asks for (`updateOpening` changes). `shade` / `project` / `detail`: None = not asked, Some(None) = take it off.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OpeningChange17 {
    pub offset: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub sill: Option<f64>,
    pub type_key: Option<String>,
    pub family: Option<String>,
    pub values: Option<Map<String, J>>,
    pub instance: Option<Map<String, J>>,
    pub size_name: Option<String>,
    pub hand: Option<String>,
    pub face: Option<String>,
    pub wall: Option<String>,
    pub detail: Option<Option<J>>,
    /// `style`: Some(None) = null (free the element)
    pub style: Option<Option<String>>,
    pub shade: Option<Option<RawShade>>,
    pub project: Option<Option<Project>>,
}

/// `updateOpening(w, guid, changes)` → the host walls (GlobalIds).
pub fn update_opening(w: &mut W<'_>, guid: &str, ch: &OpeningChange17) -> R<Vec<String>> {
    let walls = read_model_walls(w, None)?;
    let all = read_openings(w, None, &walls)?;
    let cur = all.into_iter().find(|x| x.guid == guid).ok_or_else(|| fail("model.err.noopening"))?;
    if cur.library {
        return Err(fail("model.err.libopening"));
    }
    let mut host = walls.iter().find(|x| x.base.id == cur.wall).cloned().ok_or_else(|| type_err("host"))?;
    let mut touched = vec![host.base.guid.clone()];
    let mut op = OpSpec17 {
        door: cur.door,
        type_key: cur.type_key.clone(),
        family: cur.family.clone(),
        values: cur.values.clone(),
        width: cur.width,
        height: cur.height,
        sill: cur.sill,
        hand: cur.hand.clone(),
        face: cur.face.clone(),
        offset: cur.offset,
        detail: cur.detail.clone(),
        style: cur.style.clone(),
        instance: cur.instance.clone(),
        shade: cur.shade.clone(),
        project: cur.project.clone(),
        guid: cur.guid.clone(),
    };
    if (ch.offset.is_some_and(|o| o.is_finite() && (o - cur.offset).abs() > 1e-6))
        || ch.wall.as_ref().is_some_and(|g| !g.is_empty() && *g != host.base.guid)
    {
        crate::pin_core::pin_guard(w, cur.id).map_err(|e| JsErr(e.msg))?;
    }
    if let Some(v) = ch.width.filter(|v| v.is_finite() && *v >= 0.0) {
        op.width = v;
    }
    if let Some(v) = ch.height.filter(|v| v.is_finite() && *v >= 0.0) {
        op.height = v;
    }
    if let Some(v) = ch.sill.filter(|v| v.is_finite() && *v >= 0.0) {
        op.sill = v;
    }
    if op.door {
        op.sill = cur.sill;
    }
    if let Some(tk) = ch.type_key.as_ref().filter(|k| !k.is_empty())
        && starter_opening(tk).is_some_and(|t| t.door == op.door)
    {
        op.type_key = tk.clone();
        op.family = tk.clone();
        op.values = Map::new();
    }
    if let Some(fk) = ch.family.as_ref().filter(|k| !k.is_empty())
        && let Some(f) = family_for(w, Some(fk))?
        && f.host == "wall"
        && starter_opening(&f.base).is_some_and(|b| b.door == op.door)
    {
        op.family = f.key.clone();
        op.type_key = f.base.clone();
        if ch.values.is_none() {
            op.values = Map::new();
        }
        let sv: Map<String, J> =
            size_values(&f, Some(ch.values.as_ref().unwrap_or(&Map::new()))).into_iter().map(|(k, v)| (k, pv_json(&v))).collect();
        if !ch.width.is_some_and(|v| v > 0.0) {
            op.width = sv.get("Width").map_or(f64::NAN, kinds::js_number);
        }
        if !ch.height.is_some_and(|v| v > 0.0) {
            op.height = sv.get("Height").map_or(f64::NAN, kinds::js_number);
        }
    }
    if let Some(vs) = &ch.values {
        for (k, v) in vs {
            op.values.insert(k.clone(), v.clone());
        }
        if let Some(wv) = vs.get("Width").map(kinds::js_number).filter(|v| v.is_finite())
            && !ch.width.is_some_and(|v| v > 0.0)
        {
            op.width = wv;
        }
        if let Some(hv) = vs.get("Height").map(kinds::js_number).filter(|v| v.is_finite())
            && !ch.height.is_some_and(|v| v > 0.0)
        {
            op.height = hv;
        }
    }
    if let Some(h) = ch.hand.as_ref().filter(|h| *h == "a" || *h == "b") {
        op.hand = h.clone();
    }
    let kind_s = if op.door { "door" } else { "window" };
    if ch.detail.is_some() || op.type_key != cur.type_key {
        let mut merged = cur.detail.as_ref().map_or_else(|| J::Object(Map::new()), Detail::to_json);
        if let Some(Some(J::Object(extra))) = &ch.detail
            && let Some(mo) = merged.as_object_mut()
        {
            for (k, v) in extra {
                mo.insert(k.clone(), v.clone());
            }
        }
        op.detail = clean_detail(starter_opening(&op.type_key).as_ref(), Some(&merged), op.type_key != cur.type_key);
    }
    match &ch.style {
        Some(Some(sid)) => {
            let st = read_styles(w)?.into_iter().find(|x| x.id == *sid);
            let Some(st) = st.filter(|s| s.kind == kind_s) else { return Err(fail("ostyle.err.none")) };
            if st.type_key != cur.type_key {
                op.type_key = st.type_key.clone();
                op.family = st.type_key.clone();
                op.values = Map::new();
            }
            let raw = st.detail.as_ref().map(Detail::to_json);
            op.detail = clean_detail(starter_opening(&st.type_key).as_ref(), raw.as_ref(), true);
            op.style = Some(st.id);
        }
        Some(None) => op.style = None,
        None => {
            if ch.type_key.is_some() || ch.family.is_some() || ch.detail.is_some() {
                op.style = None;
            }
        }
    }
    if let Some(sh) = &ch.shade
        && !op.door
    {
        op.shade = ss::clean_shade(sh.as_ref());
    }
    if let Some(pj) = &ch.project
        && !op.door
    {
        op.project = pj.clone();
    }
    if let Some(f) = ch.face.as_ref().filter(|f| *f == "left" || *f == "right") {
        op.face = f.clone();
    }
    if !(op.width >= FLOOR && op.height >= FLOOR) {
        return Err(fail("model.err.small"));
    }
    if let Some(to_g) = ch.wall.as_ref().filter(|g| !g.is_empty() && **g != host.base.guid) {
        let to = walls.iter().find(|x| x.base.guid == *to_g).cloned().ok_or_else(|| fail("model.err.nowall"))?;
        for rid in w.ids("IFCRELVOIDSELEMENT") {
            let r = w.must(rid)?;
            if r.a("RelatedOpeningElement").href() != Some(cur.opening_id) {
                continue;
            }
            let mut l = w.touch(rid)?;
            l.set("RelatingBuildingElement", JV::H(to.base.id));
            w.write(&mut l)?;
        }
        let olp = w.must(cur.opening_id)?.a("ObjectPlacement").href().ok_or_else(|| type_err("ObjectPlacement"))?;
        let mut pl = w.touch(olp)?;
        pl.set("PlacementRelTo", JV::H(to.base.lp));
        w.write(&mut pl)?;
        if to.base.storey != host.base.storey
            && let Some(st) = to.base.storey
        {
            move_containment(w, cur.id, st)?;
        }
        touched.push(to.base.guid.clone());
        host = to;
    }
    if op.door {
        op.sill = door_sill(w, &host, op.sill)?;
    }
    let off = fit_offset(host.base.len, op.width, ch.offset.filter(|v| v.is_finite()).unwrap_or(op.offset), 0.0)
        .ok_or_else(|| fail("model.err.nofit"))?;
    if op.sill - if op.door { 0.0 } else { raised(&host) } + op.height > host.base.height + 1.0 {
        return Err(fail("model.err.tootall"));
    }
    op.offset = off;
    if let Some(Some(pj)) = &ch.project
        && op.project.is_some()
    {
        let win = PWin { width: op.width, height: op.height, face_right: op.face == "right" };
        let no = with_pwall(&host, op.face == "right", op.width, |wall| pw::refusal(pj, &win, Some(wall)));
        if let Some(no) = no {
            return Err(JsErr(if no.why == "curve" { "model.err.proj.clear".into() } else { "model.err.proj".into() }));
        }
        let fitted = with_pwall(&host, op.face == "right", op.width, |wall| {
            pw::fit_project(&op.project.clone().unwrap_or_default(), &win, Some(wall))
        });
        op.project = fitted.0;
    }
    let olp = w.must(cur.opening_id)?.a("ObjectPlacement").href().ok_or_else(|| type_err("ObjectPlacement"))?;
    let hf = host_frame(&taper_row(&host), host.bulge, off, op.width);
    w.move_placement(olp, hf.0, hf.1, op.sill - host.base.base_offset, hf.2)?;
    let ty = starter_opening(&op.type_key).ok_or_else(|| type_err("type"))?;
    let key = if op.family.is_empty() { op.type_key.clone() } else { op.family.clone() };
    let mut fam = opening_family(w, &key, &ty)?.ok_or_else(|| type_err("fam"))?;
    op.family = fam.key.clone();
    let mut given = ch.values.clone().unwrap_or_default();
    for (k, v) in ch.instance.clone().unwrap_or_default() {
        given.insert(k, v);
    }
    if ch.width.is_some_and(|v| v.is_finite()) {
        given.insert("Width".into(), num_j(op.width));
    }
    if ch.height.is_some_and(|v| v.is_finite()) {
        given.insert("Height".into(), num_j(op.height));
    }
    if let Some(e) = range_problem(&fam, &given) {
        return Err(fam_err(&e));
    }
    let mut sv = op.values.clone();
    sv.insert("Width".into(), num_j(op.width));
    sv.insert("Height".into(), num_j(op.height));
    if ty.tiltturn {
        sv.insert("RightHand".into(), num_j(if op.hand == "b" { 1.0 } else { 0.0 }));
    }
    op.values = size_values(&fam, Some(&sv)).into_iter().map(|(k, v)| (k, pv_json(&v))).collect();
    let tid = size_type_for(w, &mut fam, Some(&op.values), ch.size_name.as_deref(), None)?;
    if Some(tid) != cur.type_id {
        retype(w, cur.id, tid)?;
    }
    if fam.key != cur.family || op.type_key != cur.type_key {
        let nm = w.l(&fam.name);
        let mut l = w.touch(cur.id)?;
        l.set("Name", nm.clone());
        l.set("ObjectType", nm);
        w.write(&mut l)?;
    }
    let mut inst_in = cur.instance.clone();
    for (k, v) in ch.instance.clone().unwrap_or_default() {
        inst_in.insert(k, v);
    }
    op.instance = instance_values(&fam, Some(&inst_in)).into_iter().map(|(k, v)| (k, pv_json(&v))).collect();
    write_opening(w, cur.id, cur.opening_id, &mut op, &host)?;
    write_instance(w, cur.id, &fam, Some(&op.instance))?;
    Ok(touched)
}

/// `deleteOpenings(w, guids)` → the host walls (GlobalIds).
pub fn delete_openings(w: &mut W<'_>, guids: &[String]) -> R<Vec<String>> {
    let walls = read_model_walls(w, None)?;
    let all = read_openings(w, None, &walls)?;
    let mut list = Vec::new();
    let mut hosts: Vec<String> = Vec::new();
    for g in guids {
        let Some(o) = all.iter().find(|x| x.guid == *g) else { continue };
        list.push(o.id);
        list.push(o.opening_id);
        if !hosts.contains(&o.wall_guid) {
            hosts.push(o.wall_guid.clone());
        }
    }
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(hosts)
}

/// `regenOpenings(w, wall, all)`: every opening a wall hosts made again for the new thickness (the niches of the wall are not made again: see the module notes).
pub fn regen_openings(w: &mut W<'_>, wall: &ModelWall, all: Option<Vec<Opening17>>) -> R<usize> {
    let all = match all {
        Some(a) => a,
        None => {
            let walls = read_model_walls(w, None)?;
            read_openings(w, None, &walls)?
        }
    };
    let list: Vec<Opening17> = all.into_iter().filter(|o| o.wall == wall.base.id).collect();
    for o in &list {
        let hf = host_frame(&taper_row(wall), wall.bulge, o.offset, o.width);
        let olp = w.must(o.opening_id)?.a("ObjectPlacement").href().ok_or_else(|| type_err("ObjectPlacement"))?;
        w.move_placement(olp, hf.0, hf.1, o.sill - wall.base.base_offset, hf.2)?;
        let mut op = OpSpec17 {
            door: o.door,
            type_key: o.type_key.clone(),
            family: o.family.clone(),
            values: o.values.clone(),
            width: o.width,
            height: o.height,
            sill: o.sill,
            hand: o.hand.clone(),
            face: o.face.clone(),
            offset: o.offset,
            detail: o.detail.clone(),
            style: o.style.clone(),
            instance: o.instance.clone(),
            shade: o.shade.clone(),
            project: o.project.clone(),
            guid: o.guid.clone(),
        };
        write_opening(w, o.id, o.opening_id, &mut op, wall)?;
    }
    Ok(list.len())
}

/// `keepPlaceOnMove(w, wallBefore, aAfter)`: hosted openings follow a wall whose start moved along its own line.
pub fn keep_place_on_move(a_before: V2, b_before: V2, a_after: V2) -> f64 {
    let l0 = m::hypot(b_before[0] - a_before[0], b_before[1] - a_before[1]);
    let l = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
    let u = [(b_before[0] - a_before[0]) / l, (b_before[1] - a_before[1]) / l];
    (a_after[0] - a_before[0]) * u[0] + (a_after[1] - a_before[1]) * u[1]
}

// ------------------------------------------------------------------------------------------------------- plan symbols

/// `openingSymbol(op, wall)`: lines (heavy), arcs and thin lines (swing), dashed, poly (the area a click picks). Plan millimetres.
pub fn opening_symbol(op: &OpSpec17, wall: &ModelWall) -> Symbol {
    let ty = starter_opening(&op.type_key).unwrap_or_else(|| if op.door { door_types().remove(0) } else { window_types().remove(0) });
    let (wa, wb) = (wall.base.a, wall.base.b);
    let l0 = m::hypot(wb[0] - wa[0], wb[1] - wa[1]);
    let l = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
    let u = [(wb[0] - wa[0]) / l, (wb[1] - wa[1]) / l];
    let n = [-u[1], u[0]];
    let (t, c, _, _) = opening_fit(wall, op.offset, op.width);
    let curved = !(wall.bulge == 0.0 || wall.bulge.is_nan());
    let g = wall_geom(wa, wb, wall.bulge);
    let pf =
        |x: f64, y: f64| -> V2 { if curved { g.at(x, y) } else { [wa[0] + u[0] * x + n[0] * (y + c), wa[1] + u[1] * x + n[1] * (y + c)] } };
    let seg = |p: V2, q: V2| -> [f64; 4] { [p[0], p[1], q[0], q[1]] };
    let right = op.face == "right";
    let s = if right { -1.0 } else { 1.0 };
    let (x0, x1, wd) = (op.offset, op.offset + op.width, op.width);
    let row = taper_row(wall);
    let tapered = taper_of(&row).is_some();
    let (j0, j1) = if c != 0.0 || tapered {
        let f0 = faces_at(&row, x0, None);
        let f1 = faces_at(&row, x1, None);
        ([f0.1 - c, f0.0 - c], [f1.1 - c, f1.0 - c])
    } else {
        ([-t / 2.0, t / 2.0], [-t / 2.0, t / 2.0])
    };
    let mut out = Symbol { poly: vec![pf(x0, j0[0]), pf(x1, j1[0]), pf(x1, j1[1]), pf(x0, j0[1])], ..Symbol::default() };
    out.lines.push(seg(pf(x0, j0[0]), pf(x0, j0[1])));
    out.lines.push(seg(pf(x1, j1[0]), pf(x1, j1[1])));
    let ang = |v: V2| m::atan2(v[1], v[0]);
    let kd = KindOp { door: op.door, width: op.width, height: op.height, face_right: right, hand_b: op.hand == "b" };
    let own = if op.door { kind_symbol(Some(&ty), &kd, t, op.detail.as_ref()) } else { None };
    let short = |a0: f64, a1: f64| -> f64 {
        let mut d = a1 - a0;
        while d > std::f64::consts::PI {
            d -= 2.0 * std::f64::consts::PI;
        }
        while d < -std::f64::consts::PI {
            d += 2.0 * std::f64::consts::PI;
        }
        d
    };
    if let Some(own) = own {
        let at = |p: [f64; 2]| -> V2 { pf(x0 + p[0], p[1]) };
        for k in &own.lines {
            out.lines.push(seg(at([k[0], k[1]]), at([k[2], k[3]])));
        }
        for k in &own.thin {
            out.thin.push(seg(at([k[0], k[1]]), at([k[2], k[3]])));
        }
        for k in &own.dashed {
            out.dashed.push(seg(at([k[0], k[1]]), at([k[2], k[3]])));
        }
        for a in &own.arcs {
            let cc = at(a.c);
            if let (Some(f), Some(to)) = (a.from, a.to) {
                let (p0, p1) = (at(f), at(to));
                let a0 = ang([p0[0] - cc[0], p0[1] - cc[1]]);
                let d = short(a0, ang([p1[0] - cc[0], p1[1] - cc[1]]));
                out.arcs.push(Arc { c: cc, r: a.r, a0, a1: a0 + d });
            } else {
                let turn = ang(u);
                out.arcs.push(Arc { c: cc, r: a.r, a0: turn + a.a0, a1: turn + a.a1 });
            }
        }
        if let Some(r) = own.reach {
            out.poly = vec![pf(x0, r[0]), pf(x1, r[0]), pf(x1, r[1]), pf(x0, r[1])];
        }
    } else if op.door {
        let f = m::min(FRAME, wd / 6.0);
        let face = s * t / 2.0;
        let hb = op.hand == "b";
        if ty.slide {
            let half = (wd - 2.0 * f) / 2.0 + 25.0;
            out.lines.push(seg(pf(x0 + f, -LEAF / 2.0), pf(x0 + f + half, -LEAF / 2.0)));
            out.lines.push(seg(pf(x1 - f - half, LEAF / 2.0), pf(x1 - f, LEAF / 2.0)));
            out.thin.push(seg(pf(x0 + f, -LEAF), pf(x0 + f + half, -LEAF)));
            out.thin.push(seg(pf(x1 - f - half, LEAF), pf(x1 - f, LEAF)));
        } else if ty.pocket {
            let into = if hb { [x1 - f, x1 + wd - 2.0 * f] } else { [x0 + f - (wd - 2.0 * f), x0 + f] };
            out.lines.push(seg(pf(x0 + f, 0.0), pf(x1 - f, 0.0)));
            out.dashed.push(seg(pf(into[0], 0.0), pf(into[1], 0.0)));
        } else if ty.bifold {
            let pwid = (wd - 2.0 * f) / 4.0;
            let a = std::f64::consts::PI / 6.0;
            for (hx, dir) in [(x0 + f, 1.0), (x1 - f, -1.0)] {
                let p0 = pf(hx, face);
                let p1 = pf(hx + dir * pwid * m::cos(a), face + s * pwid * m::sin(a));
                let p2 = pf(hx + dir * 2.0 * pwid * m::cos(a), face);
                out.lines.push(seg(p0, p1));
                out.lines.push(seg(p1, p2));
            }
            out.poly = vec![pf(x0, -s * t / 2.0), pf(x1, -s * t / 2.0), pf(x1, face + s * pwid), pf(x0, face + s * pwid)];
        } else if ty.barn {
            let yb = face + s * LEAF;
            out.lines.push(seg(pf(x0 - 50.0, yb), pf(x1 + 50.0, yb)));
            let into = if hb { [x0 - wd, x0 - 50.0] } else { [x1 + 50.0, x1 + wd] };
            out.dashed.push(seg(pf(into[0], yb), pf(into[1], yb)));
        } else if ty.sidelites != 0.0 {
            let sl = m::min(ty.sidelites, wd / 4.0);
            let d0 = x0 + f + sl + f;
            let d1 = x1 - f - sl - f;
            let r = d1 - d0;
            out.thin.push(seg(pf(x0 + f, 0.0), pf(x0 + f + sl, 0.0)));
            out.thin.push(seg(pf(x1 - f - sl, 0.0), pf(x1 - f, 0.0)));
            out.lines.push(seg(pf(x0 + f + sl, -t / 2.0), pf(x0 + f + sl, t / 2.0)));
            out.lines.push(seg(pf(x1 - f - sl, -t / 2.0), pf(x1 - f - sl, t / 2.0)));
            let hx = if hb { d1 } else { d0 };
            let dir = if hb { -1.0 } else { 1.0 };
            let hh = pf(hx, face);
            let open = pf(hx, face + s * r);
            let shut = pf(hx + dir * r, face);
            out.lines.push(seg(hh, open));
            let a0 = ang([open[0] - hh[0], open[1] - hh[1]]);
            let a1 = ang([shut[0] - hh[0], shut[1] - hh[1]]);
            out.arcs.push(Arc { c: hh, r, a0, a1: a0 + short(a0, a1) });
            out.poly = vec![pf(x0, -s * t / 2.0), pf(x1, -s * t / 2.0), pf(x1, face + s * r), pf(x0, face + s * r)];
        } else {
            let leaves: Vec<(f64, f64, f64)> = if ty.leaves == 2 {
                vec![(x0 + f, 1.0, (wd - 2.0 * f) / 2.0), (x1 - f, -1.0, (wd - 2.0 * f) / 2.0)]
            } else {
                vec![(if hb { x1 - f } else { x0 + f }, if hb { -1.0 } else { 1.0 }, wd - 2.0 * f)]
            };
            for (hx, dir, r) in leaves {
                let hh = pf(hx, face);
                let open = pf(hx, face + s * r);
                let shut = pf(hx + dir * r, face);
                out.lines.push(seg(hh, open));
                let a0 = ang([open[0] - hh[0], open[1] - hh[1]]);
                let a1 = ang([shut[0] - hh[0], shut[1] - hh[1]]);
                out.arcs.push(Arc { c: hh, r, a0, a1: a0 + short(a0, a1) });
            }
            let reach = if ty.leaves == 2 { (wd - 2.0 * f) / 2.0 } else { wd - 2.0 * f };
            let ext = pf(x0, face + s * reach);
            let ext2 = pf(x1, face + s * reach);
            out.poly = vec![pf(x0, -s * t / 2.0), pf(x1, -s * t / 2.0), ext2, ext];
        }
    } else if let Some(pj) = op.project.as_ref().filter(|pj| {
        let win = PWin { width: op.width, height: op.height, face_right: right };
        !with_pwall(wall, right, op.width, |wl| pw::project_plan(pj, &win, wl)).outline.is_empty()
    }) {
        let win = PWin { width: op.width, height: op.height, face_right: right };
        let plan = with_pwall(wall, right, op.width, |wl| pw::project_plan(pj, &win, wl));
        let (mut qx, mut centre): (f64, Option<(V2, V2)>) = (x0, None);
        if curved {
            let sc = x0 + wd / 2.0;
            centre = Some((g.at(sc, 0.0), g.tan(sc)));
            qx = 0.0;
        }
        let q = |a: f64, b: f64| -> V2 {
            match centre {
                Some((mm, tg)) => [mm[0] + tg[0] * (a - wd / 2.0) - tg[1] * b, mm[1] + tg[1] * (a - wd / 2.0) + tg[0] * b],
                None => pf(a, b),
            }
        };
        let line = |sg: &[[f64; 2]; 2]| -> [f64; 4] { seg(q(qx + sg[0][0], sg[0][1]), q(qx + sg[1][0], sg[1][1])) };
        out.lines.extend(plan.outline.iter().map(line));
        out.lines.extend(plan.legs.iter().map(line));
        out.thin.extend(plan.glass.iter().map(line));
        out.thin.extend(plan.seat.iter().map(line));
        out.lines.extend(plan.sill.iter().map(line));
        let mut poly = vec![pf(x0, -s * t / 2.0), pf(x1, -s * t / 2.0), pf(x1, s * t / 2.0)];
        let rev: Vec<V2> = plan
            .outline
            .iter()
            .map(|sg| sg[1])
            .take(plan.outline.len().saturating_sub(1))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|[a, b]| if curved { q(a, b) } else { pf(x0 + a, b) })
            .collect();
        poly.extend(rev);
        poly.push(pf(x0, s * t / 2.0));
        out.poly = poly;
    } else {
        let d = m::min(WDEPTH, t);
        let yf = if s > 0.0 { t / 2.0 - d } else { -t / 2.0 };
        let yb = yf + d;
        let gy = (yf + yb) / 2.0;
        out.lines.push(seg(pf(x0, yf), pf(x1, yf)));
        out.lines.push(seg(pf(x0, yb), pf(x1, yb)));
        if ty.stile {
            out.thin.push(seg(pf(x0, gy - 8.0), pf(x0 + wd / 2.0 + 10.0, gy - 8.0)));
            out.thin.push(seg(pf(x1 - wd / 2.0 - 10.0, gy + 8.0), pf(x1, gy + 8.0)));
        } else if ty.rail {
            out.thin.push(seg(pf(x0, gy - 8.0), pf(x1, gy - 8.0)));
            out.thin.push(seg(pf(x0, gy + 8.0), pf(x1, gy + 8.0)));
        } else {
            out.thin.push(seg(pf(x0, gy), pf(x1, gy)));
        }
        if ty.casement {
            let hb = op.hand == "b";
            let hx = if hb { x1 } else { x0 };
            let dir = if hb { -1.0 } else { 1.0 };
            let face = s * t / 2.0;
            let hh = pf(hx, face);
            let open = pf(hx + dir * wd * m::cos(std::f64::consts::PI / 6.0), face + s * wd * m::sin(std::f64::consts::PI / 6.0));
            out.thin.push(seg(hh, open));
        }
    }
    if !op.door
        && let Some(sh) = &op.shade
    {
        let win = ShadeWin { width: op.width, height: op.height, face_right: right, offset: x0 };
        let raw = ss::raw_of(sh);
        for ring in ss::shade_plan(Some(&raw), &win, wall.base.t) {
            let ring: Vec<[f64; 2]> = ring.iter().map(|[a, b]| [a - x0, *b]).collect();
            for i in 0..ring.len() {
                let nx = ring[(i + 1) % ring.len()];
                out.dashed.push(seg(pf(x0 + ring[i][0], ring[i][1]), pf(x0 + nx[0], nx[1])));
            }
        }
    }
    if ty.well {
        let [wx0, wx1, near, far, ..] = window_well(op.width, op.height, t);
        let a = pf(x0 + wx0, s * near);
        let b = pf(x0 + wx0, s * far);
        let cc = pf(x0 + wx1, s * far);
        let d = pf(x0 + wx1, s * near);
        out.dashed.push(seg(a, b));
        out.dashed.push(seg(b, cc));
        out.dashed.push(seg(cc, d));
    }
    out
}
