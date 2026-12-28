//! model-walls.js 0.17, the write side: the wall types (`wallType`, `typeAt`, `typeName`, `wallTypeLine`), the location line
//! (`locationOffset`, `locationLine`), `addWall`, `updateWall` (taper, curve, location line, joined walls squared with the solver
//! of walls/square.js, pins), `deleteWalls`, `setJoinStyleRecord`, the shape of a wall in the file (`storedShape`, `writeWallShape`,
//! `regenWalls`, `regenAttached`, `staleWallStoreys`) and the openings converted from another program's walls (`stretchAdopted`,
//! `moveAdoptedOpenings`).
//!
//! The 0.5 versions in `walls.rs` stay as they were; `walls.rs` calls these (see its header). The host callbacks of the JavaScript
//! are parameters here: the project's starter LOD policy (`new-policy.js starterLod`), the wall-shape hooks (`SHAPE_HOOKS`, set by
//! wall-shape.js) as the [`ShapeHooks`] trait, and the quantity hook (`setWallQuantityHook`) as [`QuantityHook`].

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J};

use crate::api::{JsErr, R};
use crate::draw::arc_write::{arc_axis_curve, profile_curve};
use crate::draw::levels::{Level, read_levels};
use crate::draw::m::{self, V2, add, cross, dist, mul, sub};
use crate::draw::niche_recess::{NicheWall, foreign_niche};
use crate::draw::opening_heads::opening_area;
use crate::draw::qty_rules::{QOpening, wall_side};
use crate::draw::tr::{t, t0};
use crate::draw::wall_assemblies::{clean_show_as, has_core, normalize_layer, read_assemblies, show_on_text, write_material_layers};
use crate::draw::wall_model::{JUSTIFICATIONS, ModelWall, StackMark, join_groups, read_join_records, read_model_walls, rival_walls};
use crate::draw::wall_outlines::{Off, Outline, WallSpec, arc_length, arc_of, profile_key_points, wall_geom, wall_outlines};
use crate::draw::wall_square as sq;
use crate::draw::wall_taper::{CleanTaper, RawNum, centre_shift, clean_taper, fixed_side_for, layers_at_ends, mean_thickness};
use crate::draw::walls::{WALL_PSET, Wall, ps_num, wall_height};
use crate::draw::writer::{HostIndex, QRow, Row, W, key_err, round_d, round6, row};
use crate::js::OMap;
use crate::pin_core::{pin_guard, pin_guard_props};
use crate::wapi::{JV, P};

pub const WALLTYPE_PSET: &str = "CadCraft_WallType";
pub const CORELESS_LINE: [(&str, &str); 3] = [("coreCenter", "center"), ("coreExterior", "exterior"), ("coreInterior", "interior")];
/// Below the 0.005 mm F02 bound; the separate 1 mm join tolerance is unchanged.
pub const SHAPE_TOL_MM: f64 = 0.001;
const IN: f64 = 25.4;

fn coreless_line(just: &str) -> Option<&'static str> {
    CORELESS_LINE.iter().find(|(k, _)| *k == just).map(|(_, v)| *v)
}

// ------------------------------------------------------------------------------------------------------------- wall types

/// The starter types: key, exterior, LOD tag, layers exterior to interior (`WALL_TYPES`).
pub const WALL_TYPES: [(&str, bool, Option<i64>, &[(&str, f64)]); 11] = [
    ("ext-2x6", true, None, &[("siding", 0.75 * IN), ("osb", 0.5 * IN), ("studs", 5.5 * IN), ("gypsum", 0.5 * IN)]),
    ("ext-2x4", true, None, &[("siding", 0.75 * IN), ("osb", 0.5 * IN), ("studs", 3.5 * IN), ("gypsum", 0.5 * IN)]),
    ("brick-2x4", true, None, &[("brick", 3.625 * IN), ("air", 1.0 * IN), ("osb", 0.5 * IN), ("studs", 3.5 * IN), ("gypsum", 0.5 * IN)]),
    ("int-2x4", false, None, &[("gypsum", 0.5 * IN), ("studs", 3.5 * IN), ("gypsum", 0.5 * IN)]),
    ("int-2x6", false, None, &[("gypsum", 0.5 * IN), ("studs", 5.5 * IN), ("gypsum", 0.5 * IN)]),
    ("cmu-8", true, None, &[("cmu", 7.625 * IN)]),
    ("concrete-200", true, None, &[("concrete", 200.0)]),
    ("ext-300", true, None, &[("render", 15.0), ("insulation", 100.0), ("block", 175.0), ("plaster", 10.0)]),
    ("int-100", false, None, &[("gypsum", 12.5), ("studs", 75.0), ("gypsum", 12.5)]),
    ("generic-200", true, Some(200), &[("generic", 200.0)]),
    ("generic-100", false, Some(200), &[("generic", 100.0)]),
];

fn jn(v: f64) -> J {
    crate::js::jn(v)
}
fn jget<'a>(o: &'a J, k: &str) -> Option<&'a J> {
    o.get(k)
}
fn jnum(v: Option<&J>) -> f64 {
    v.and_then(J::as_f64).unwrap_or(f64::NAN)
}
fn jtruthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn jstr<'a>(v: Option<&'a J>) -> &'a str {
    v.and_then(J::as_str).unwrap_or("")
}
fn layers_of(ty: &J) -> Vec<J> {
    ty.get("layers").and_then(J::as_array).cloned().unwrap_or_default()
}

/// `wallType(key, source)`: a project type by key, else a starter, or a starter at another thickness ("<starter>@<mm>"): the thickest
/// layer takes up the difference. `starter_lod` = the LOD tag the project's Default Policies give starter types (`starterLod()`).
pub fn wall_type(w: &mut W<'_>, key: &str, starter_lod: Option<i64>) -> R<Option<J>> {
    let custom = read_assemblies(w, "wall")?;
    if let Some(r) = custom.iter().find(|r| matches!(&r.key, P::Str(_)) && r.key.string() == key) {
        return Ok(Some(r.to_json()));
    }
    Ok(starter_type(key, starter_lod))
}
/// The starter part of `wallType` (no project types).
pub fn starter_type(key: &str, starter_lod: Option<i64>) -> Option<J> {
    let base_key = key.split('@').next().unwrap_or("");
    let (bk, exterior, lod, layers) = WALL_TYPES.iter().find(|(k, ..)| *k == base_key).copied()?;
    let core_index = layers.iter().position(|(m, _)| ["studs", "block", "cmu", "concrete", "generic"].contains(m));
    let ci = core_index.map_or(-1_i64, |i| i as i64);
    let core_at = if ci < 0 { 0_i64 } else { ci };
    let mut recipe_layers: Vec<J> = Vec::new();
    for (i, (mat, th)) in layers.iter().enumerate() {
        let mut o = Map::new();
        o.insert("mat".into(), J::from(*mat));
        o.insert("t".into(), jn(*th));
        o.insert("core".into(), J::Bool(i as i64 == core_at));
        let f = if i as i64 == ci {
            "structure"
        } else if *mat == "osb" {
            "substrate"
        } else if *mat == "insulation" {
            "insulation"
        } else {
            "finish"
        };
        o.insert("function".into(), J::from(f));
        recipe_layers.push(normalize_layer(&J::Object(o)));
    }
    let mut rec = Map::new();
    rec.insert("key".into(), J::from(bk));
    rec.insert("exterior".into(), J::Bool(exterior));
    if let Some(l) = lod {
        rec.insert("lod".into(), J::from(l));
    }
    rec.insert("layers".into(), J::Array(recipe_layers.clone()));
    if let Some(l) = starter_lod
        && lod.is_none()
    {
        rec.insert("lod".into(), J::from(l));
    }
    if !key.contains('@') {
        return Some(J::Object(rec));
    }
    let want = crate::js::str_num(key.split('@').nth(1).unwrap_or(""));
    let total = layers.iter().fold(0.0, |s, l| s + l.1);
    let rest = total - m::max_of(layers.iter().map(|l| l.1));
    if !(want > rest + 1.0 && want <= 2000.0) {
        return None;
    }
    let mut core = 0usize;
    for (i, l) in layers.iter().enumerate() {
        if l.1 > layers.get(core).map_or(f64::NEG_INFINITY, |c| c.1) {
            core = i;
        }
    }
    let mut out = rec;
    out.insert("key".into(), J::from(key));
    out.insert("base".into(), J::from(bk));
    let new_layers: Vec<J> = recipe_layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i == core {
                let mut o = l.as_object().cloned().unwrap_or_default();
                o.insert("t".into(), jn(want - rest));
                J::Object(o)
            } else {
                l.clone()
            }
        })
        .collect();
    out.insert("layers".into(), J::Array(new_layers));
    Some(J::Object(out))
}
/// `typeThickness(type)`: no type (a type saved a moment ago, not read yet): 0.
pub fn type_thickness(ty: Option<&J>) -> f64 {
    ty.map_or(0.0, |t| layers_of(t).iter().fold(0.0, |s, l| s + jnum(l.get("t"))))
}
/// `typeName(type)`
pub fn type_name(ty: &J) -> String {
    if jtruthy(ty.get("name")) {
        return jstr(ty.get("name")).to_string();
    }
    if jtruthy(ty.get("base")) {
        let base = jstr(ty.get("base"));
        return t(
            "model.wt.custom",
            &[("name", &t0(&format!("model.wt.{base}"))), ("t", &crate::js::num_str(m::round(type_thickness(Some(ty)))))],
        );
    }
    t0(&format!("model.wt.{}", jstr(ty.get("key"))))
}
/// `typeAt(typeKey, mm)`: the key of `type` made `mm` thick (None when its other layers alone are thicker than that).
pub fn type_at(typ: &str, mm: f64, starter_lod: Option<i64>) -> Option<String> {
    let base = starter_type(typ.split('@').next().unwrap_or(""), starter_lod)?;
    let bk = jstr(base.get("key")).to_string();
    if (type_thickness(Some(&base)) - mm).abs() < 0.05 {
        return Some(bk);
    }
    let k = format!("{}@{}", bk, crate::js::num_str(m::round(mm * 10.0) / 10.0));
    starter_type(&k, starter_lod).map(|_| k)
}

/// `layerSetOf(w, typeId)`: the layer set a type id carries.
pub fn layer_set_of(w: &mut W<'_>, type_id: Id) -> R<Option<Id>> {
    Ok(w.material_rel(type_id)?.and_then(|m| m.1))
}

/// The wall type line: (id, layer set, the type)
pub struct TypeLine {
    pub id: Id,
    pub set: Option<Id>,
    pub ty: J,
}

/// `wallTypeLine(w, key)`: the IfcWallType for a type: found by its CadCraft_WallType Key, else made with its layer set.
pub fn wall_type_line(w: &mut W<'_>, key: &str, starter_lod: Option<i64>) -> R<TypeLine> {
    let ty = wall_type(w, key, starter_lod)?.ok_or_else(|| key_err("model.err.walltype"))?;
    for id in w.ids("IFCWALLTYPE") {
        let tl = w.must(id)?;
        for h in tl.a("HasPropertySets").hrefs() {
            let Some(ps) = w.line(h)? else { continue };
            if ps.a("Name").val_str().as_deref() != Some(WALLTYPE_PSET) {
                continue;
            }
            for p in ps.a("HasProperties").hrefs() {
                if let Some(pl) = w.line(p)?
                    && pl.a("Name").val_str().as_deref() == Some("Key")
                    && pl.a("NominalValue").val_str().as_deref() == Some(key)
                {
                    let set = layer_set_of(w, id)?;
                    return Ok(TypeLine { id, set, ty });
                }
            }
        }
    }
    let layers = write_material_layers(w, &layers_of(&ty))?;
    let tn = type_name(&ty);
    let mut args = vec![JV::L(layers.iter().map(|&x| JV::H(x)).collect()), w.l(&tn)];
    if w.v4 {
        args.push(JV::Null);
    }
    let set = w.make("IFCMATERIALLAYERSET", args)?;
    let ps = w.pset(
        WALLTYPE_PSET,
        &[
            row("Key", "IFCIDENTIFIER", P::s(key)),
            row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(type_thickness(Some(&ty)))))),
        ],
    )?;
    let g = w.guid();
    let oh = w.owner_history();
    let id = w.make(
        "IFCWALLTYPE",
        vec![g, oh, w.l(&tn), JV::Null, JV::Null, JV::L(vec![JV::H(ps)]), JV::Null, JV::Null, w.l(&tn), JV::s("STANDARD")],
    )?;
    w.associate_material(id, set)?;
    Ok(TypeLine { id, set: Some(set), ty })
}

// ------------------------------------------------------------------------------------------------------------ location line

/// `locationOffset(just, t, extSide, assembly)`: how far the location line is from the centre line, to the wall's left (mm); None where
/// the type has no such line (a core line with no core, a layer boundary that does not exist).
pub fn location_offset(just: &str, th: f64, ext_side: &str, assembly: Option<&J>) -> Option<f64> {
    let layers: Vec<J> = assembly.map(layers_of).unwrap_or_default();
    let sign = if ext_side == "right" { -1.0 } else { 1.0 };
    // FX.1266: 'layer<k>' = the boundary after the first k layers, counted from the exterior side
    if let Some(rest) = just.strip_prefix("layer")
        && !rest.is_empty()
        && rest.len() <= 2
        && rest.chars().all(|c| c.is_ascii_digit())
        && !rest.starts_with('0')
    {
        let k = rest.parse::<usize>().unwrap_or(0);
        if k >= layers.len() {
            return None;
        }
        let s: f64 = layers.iter().take(k).fold(0.0, |s, l| s + jnum(l.get("t")));
        return Some(sign * (th / 2.0 - s));
    }
    if just.starts_with("core") {
        let first = layers.iter().position(|l| jtruthy(l.get("core")));
        let last = layers.iter().rposition(|l| jtruthy(l.get("core")));
        let (Some(first), Some(last)) = (first, last) else { return None };
        let outer: f64 = layers.iter().take(first).fold(0.0, |s, l| s + jnum(l.get("t")));
        let inner: f64 = layers.iter().take(last + 1).fold(0.0, |s, l| s + jnum(l.get("t")));
        let at = if just == "coreExterior" {
            outer
        } else if just == "coreInterior" {
            inner
        } else {
            (outer + inner) / 2.0
        };
        return Some(sign * (th / 2.0 - at));
    }
    let ext = if ext_side == "right" { -th / 2.0 } else { th / 2.0 };
    Some(match just {
        "left" => th / 2.0,
        "right" => -th / 2.0,
        "exterior" => ext,
        "interior" => -ext,
        _ => 0.0,
    })
}
/// The location line of a wall: its two ends, bulge and offset.
#[derive(Clone, Debug, PartialEq)]
pub struct LocLine {
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
    pub off: f64,
}
/// `locationLine(wall)`: the location line of a wall (for the plan); a curved wall's stays concentric.
pub fn location_line(wall: &ModelWall) -> LocLine {
    let off = location_offset(wall.justification, wall.base.t, &wall.base.ext_side, wall.assembly.as_ref());
    match off {
        Some(o) if o != 0.0 && !o.is_nan() => {
            let g = wall_geom(wall.base.a, wall.base.b, wall.bulge);
            LocLine { a: g.at(0.0, o), b: g.at(g.l(), o), bulge: wall.bulge, off: o }
        }
        _ => LocLine { a: wall.base.a, b: wall.base.b, bulge: wall.bulge, off: 0.0 },
    }
}

// --------------------------------------------------------------------------------------------------- levels a wall passes

/// `wallSpan(wall, levels)` → (baseZ, topZ) world mm
pub fn wall_span(wall: &ModelWall, levels: &[Level]) -> (f64, f64) {
    let base = levels.iter().find(|l| Some(l.id) == wall.base.storey);
    let base_z = base.map_or(0.0, |l| l.elevation) + wall.base.base_offset;
    (base_z, base_z + wall.base.height)
}
/// `wallLevelsPassed(wall, levels)`: the levels (above its own) whose floor the wall goes up past
pub fn wall_levels_passed<'a>(wall: &ModelWall, levels: &'a [Level]) -> Vec<&'a Level> {
    let (base_z, top_z) = wall_span(wall, levels);
    levels.iter().filter(|l| Some(l.id) != wall.base.storey && l.elevation > base_z + 1.0 && l.elevation < top_z - 1.0).collect()
}
/// `wallsThrough(walls, levels, levelId, cutZ)`: the walls of OTHER levels the plan of `levelId` cuts at `cutZ` above its floor
pub fn walls_through<'a>(walls: &'a [ModelWall], levels: &[Level], level_id: Id, cut_z: f64) -> Vec<&'a ModelWall> {
    let Some(lv) = levels.iter().find(|l| l.id == level_id) else { return Vec::new() };
    let abs = lv.elevation + cut_z;
    walls
        .iter()
        .filter(|w| {
            if w.base.storey == Some(level_id) {
                return false;
            }
            let (b, t) = wall_span(w, levels);
            b + 1.0 < abs && abs < t - 1.0
        })
        .collect()
}
/// `topLevelChoices(levels, storeyId)`: the levels a wall starting on `storeyId` can go up to, nearest first
pub fn top_level_choices(levels: &[Level], storey_id: Id) -> Vec<&Level> {
    match levels.iter().position(|l| l.id == storey_id) {
        Some(i) => levels.iter().skip(i + 1).collect(),
        None => Vec::new(),
    }
}
/// `boundingWalls(list)`: the walls that close rooms and buildings: every wall but the half walls that were not asked to
pub fn bounding_walls(list: &[ModelWall]) -> Vec<&ModelWall> {
    list.iter().filter(|x| x.half.as_ref().is_none_or(|h| h.bounds)).collect()
}

// ------------------------------------------------------------------------------------------------------------------ writing

/// `validWallChanges(changes)`: what a change may carry (`a` / `b`: two finite numbers; the numbers finite).
#[derive(Clone, Debug, Default)]
pub struct WallChanges {
    pub a: Option<Vec<f64>>,
    pub b: Option<Vec<f64>>,
    pub bulge: Option<f64>,
    pub justification: Option<String>,
    pub type_key: Option<String>,
    pub refresh_type: bool,
    pub taper: TaperChange,
    pub taper_flip: bool,
    pub ext_side: Option<String>,
    pub base_offset: Option<f64>,
    /// `{ a: bool, b: bool }` (each may be missing)
    pub join_allowed: Option<(Option<bool>, Option<bool>)>,
    /// `topLevel` (None = not given; the JavaScript's `|| ''` makes a null one '')
    pub top_level: Option<String>,
    pub show_on: Option<J>,
    pub show_as: Option<J>,
    pub top_offset: Option<f64>,
    pub height: Option<f64>,
}
/// `changes.taper`: not given, `null` (back to the type's one thickness) or `{ ts, te, fix }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum TaperChange {
    #[default]
    Unset,
    Clear,
    Set {
        ts: RawNum,
        te: RawNum,
        fix: Option<String>,
    },
}
fn invalid() -> JsErr {
    JsErr(t0("contract.wallinvalid"))
}
fn valid_pair(v: &Option<Vec<f64>>) -> R<()> {
    if let Some(p) = v
        && (p.len() != 2 || !p.iter().all(|x| x.is_finite()))
    {
        return Err(invalid());
    }
    Ok(())
}
pub fn valid_wall_changes(c: &WallChanges) -> R<()> {
    valid_pair(&c.a)?;
    valid_pair(&c.b)?;
    for v in [c.bulge, c.height, c.base_offset, c.top_offset].into_iter().flatten() {
        if !v.is_finite() {
            return Err(invalid());
        }
    }
    Ok(())
}
fn pair(v: &[f64]) -> V2 {
    [v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN)]
}
/// `checkBulge(bulge)`
pub fn check_bulge(bulge: f64) -> R<()> {
    if !bulge.is_finite() || bulge.abs() > crate::arch_profiles::BULGE_MAX + 1e-9 {
        return Err(key_err("comforts.err.arc"));
    }
    Ok(())
}
fn usage(w: &mut W<'_>, set: Option<Id>, th: f64, ext_side: &str) -> R<Id> {
    let right = ext_side == "right";
    let mut args = vec![
        set.map_or(JV::Null, JV::H),
        JV::s("AXIS2"),
        JV::s(if right { "POSITIVE" } else { "NEGATIVE" }),
        JV::Num(round6(w.u(if right { -th / 2.0 } else { th / 2.0 }))),
    ];
    if w.v4 {
        args.push(JV::Null);
    }
    w.make("IFCMATERIALLAYERSETUSAGE", args)
}

/// What a new wall is (`addWall(w, spec)`).
#[derive(Clone, Debug)]
pub struct NewWall {
    pub storey: Id,
    pub a: V2,
    pub b: V2,
    pub type_key: String,
    pub base_offset: f64,
    pub top_level: String,
    pub top_offset: f64,
    pub height: f64,
    pub ext_side: String,
    pub guid: Option<String>,
    pub bulge: f64,
    pub justification: String,
    /// `{ a, b }` Disallow join at an end
    pub join_off: Option<(bool, bool)>,
    pub show_on: Option<J>,
    pub show_as: Option<J>,
    /// `{ ts, te, fix }`
    pub taper: Option<(RawNum, RawNum, Option<String>)>,
}
impl NewWall {
    /// The defaults of `addWall`'s parameter object.
    pub fn new(storey: Id, a: V2, b: V2) -> NewWall {
        NewWall {
            storey,
            a,
            b,
            type_key: "ext-2x6".into(),
            base_offset: 0.0,
            top_level: String::new(),
            top_offset: 0.0,
            height: 0.0,
            ext_side: "left".into(),
            guid: None,
            bulge: 0.0,
            justification: "center".into(),
            join_off: None,
            show_on: None,
            show_as: None,
            taper: None,
        }
    }
}

/// `addWall(w, spec)` → (id, guid)
pub fn add_wall(w: &mut W<'_>, s: &NewWall, starter_lod: Option<i64>) -> R<(Id, String)> {
    if !(s.a.iter().chain(s.b.iter()).all(|v| v.is_finite())
        && [s.bulge, s.height, s.base_offset, s.top_offset].iter().all(|v| v.is_finite()))
    {
        return Err(invalid());
    }
    if !(dist(s.a, s.b) >= 1.0) {
        return Err(key_err("model.err.short"));
    }
    check_bulge(s.bulge)?;
    let big_l = arc_length(s.a, s.b, s.bulge);
    let st = w.line(s.storey)?;
    let Some(st) = st.filter(|x| x.class.to_ascii_lowercase().contains("buildingstorey")) else {
        return Err(JsErr(t0("place.err.pick_storey")));
    };
    let tl = wall_type_line(w, &s.type_key, starter_lod)?;
    let mut th = type_thickness(Some(&tl.ty));
    let mut tap: Option<(f64, f64, &'static str)> = None;
    if let Some((rts, rte, rfix)) = &s.taper {
        if s.bulge != 0.0 {
            return Err(JsErr(t0("wall.taper.err.arc")));
        }
        if jget(&tl.ty, "mayVary") == Some(&J::Bool(false)) {
            return Err(JsErr(t0("wall.taper.err.locked")));
        }
        let fix = match rfix.as_deref() {
            Some(f) if !f.is_empty() => f.to_string(),
            _ => fixed_side_for(Some(&s.justification), Some(&s.ext_side)).to_string(),
        };
        let layers = layers_of(&tl.ty);
        match clean_taper(Some((*rts, *rte, Some(&fix))), Some(&layers)) {
            CleanTaper::Error(e) => return Err(JsErr(t0(e))),
            CleanTaper::Value { ts, te, fix } => {
                tap = Some((ts, te, fix));
                th = mean_thickness(ts, te);
            }
            CleanTaper::None => {}
        }
    }
    let ang = m::atan2(s.b[1] - s.a[1], s.b[0] - s.a[0]) * 180.0 / std::f64::consts::PI;
    let stp = st.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'value')".into()))?;
    let lp = w.place_at(Some(stp), s.a[0], s.a[1], s.base_offset, ang)?;
    let g = w.gid(s.guid.as_deref());
    let name = type_name(&tl.ty);
    let oh = w.owner_history();
    let mut args = vec![w.gid_jv(&g), oh, w.l(&name), JV::Null, w.l(&name), JV::H(lp), JV::Null, JV::Null];
    if w.v4 {
        args.push(JV::s("STANDARD"));
    }
    let id = w.make("IFCWALL", args)?;
    w.note_guid(&g, id);
    w.contain(id, s.storey)?;
    w.relate_type(id, tl.id)?;
    let us = usage(w, tl.set, th, &s.ext_side)?;
    w.associate_material(id, us)?;
    let u = |w: &W<'_>, v: f64| P::Num(round6(w.u(v)));
    let mut rows: Vec<Row> = vec![
        row("TypeKey", "IFCIDENTIFIER", P::s(&s.type_key)),
        row("Length", "IFCPOSITIVELENGTHMEASURE", u(w, big_l)),
        row("Thickness", "IFCPOSITIVELENGTHMEASURE", u(w, th)),
        row("Height", "IFCPOSITIVELENGTHMEASURE", u(w, if s.height > 0.0 { s.height } else { 2438.4 })),
        row("BaseOffset", "IFCLENGTHMEASURE", u(w, s.base_offset)),
        row("TopLevel", "IFCIDENTIFIER", P::s(&s.top_level)),
        row("TopOffset", "IFCLENGTHMEASURE", u(w, s.top_offset)),
        row("ExteriorSide", "IFCLABEL", P::s(&s.ext_side)),
    ];
    if let Some((ts, te, fix)) = tap {
        rows.push(row("ThicknessStart", "IFCPOSITIVELENGTHMEASURE", u(w, ts)));
        rows.push(row("ThicknessEnd", "IFCPOSITIVELENGTHMEASURE", u(w, te)));
        rows.push(row("TaperFixed", "IFCLABEL", P::s(fix)));
    }
    if s.bulge != 0.0 {
        rows.push(row("Bulge", "IFCREAL", P::Num(round_d(s.bulge, 9))));
    }
    if !s.justification.is_empty() && s.justification != "center" {
        let j = if JUSTIFICATIONS.contains(&s.justification.as_str()) { s.justification.as_str() } else { "center" };
        rows.push(row("Justification", "IFCLABEL", P::s(j)));
    }
    if let Some((ja, jb)) = s.join_off
        && (ja || jb)
    {
        rows.push(row("JoinOff", "IFCIDENTIFIER", P::s(&format!("{}{}", if ja { "a" } else { "" }, if jb { "b" } else { "" }))));
    }
    let so = show_on_text(s.show_on.as_ref());
    if !so.is_empty() {
        rows.push(row("ShowOn", "IFCTEXT", P::s(&so)));
    }
    let sa = clean_show_as(s.show_as.as_ref());
    if !sa.is_empty() {
        rows.push(row("ShowAs", "IFCLABEL", P::s(&sa)));
    }
    w.upsert_pset(id, WALL_PSET, &rows)?;
    w.upsert_pset(
        id,
        "Pset_WallCommon",
        &[
            row("Reference", "IFCIDENTIFIER", P::s(&name)),
            row("IsExternal", "IFCBOOLEAN", P::Bool(jtruthy(tl.ty.get("exterior")))),
            row("LoadBearing", "IFCBOOLEAN", P::Bool(false)),
        ],
    )?;
    Ok((id, g))
}

// ------------------------------------------------------------------------------------------------------------- updateWall

thread_local! {
    static LINE_FALLBACKS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// `takeLineFallbacks()`: the location lines walls fell back to because their new type has no core; reading empties the list.
pub fn take_line_fallbacks() -> Vec<String> {
    LINE_FALLBACKS.with(|l| std::mem::take(&mut *l.borrow_mut()))
}
fn add_line_fallback(s: &str) {
    LINE_FALLBACKS.with(|l| {
        let mut l = l.borrow_mut();
        if !l.iter().any(|x| x == s) {
            l.push(s.to_string());
        }
    });
}

/// `peersOf(walls, wall)` of design-option-read.js: the walls `wall` may be joined to and may carry along.
pub fn peers_of(walls: &[ModelWall], wall: &ModelWall) -> Vec<ModelWall> {
    let own: Vec<ModelWall> =
        if wall.opt.is_some() { walls.iter().filter(|x| !rival_walls(wall, x)).cloned().collect() } else { walls.to_vec() };
    // MW.823: a step of a stacked wall carries and is carried by the same step only (a plain wall: the lowest)
    if own.iter().any(|x| x.join_off.step.is_some()) {
        let ws = wall.join_off.step.unwrap_or(0.0);
        own.into_iter().filter(|x| x.base.guid == wall.base.guid || x.join_off.step.unwrap_or(0.0) == ws).collect()
    } else {
        own
    }
}

fn meet(p1: V2, d1: V2, p2: V2, d2: V2) -> Option<V2> {
    let c = cross(d1, d2);
    if c.abs() < 1e-9 {
        return None;
    }
    Some(add(p1, mul(d1, cross(sub(p2, p1), d2) / c)))
}
fn degrees(a: V2, b: V2) -> f64 {
    m::atan2(b[1] - a[1], b[0] - a[0]) * 180.0 / std::f64::consts::PI
}
fn storey_lp(w: &mut W<'_>, wall: &ModelWall) -> R<Id> {
    let sid = wall.base.storey.ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'ObjectPlacement')".into()))?;
    let st = w.must(sid)?;
    st.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'value')".into()))
}

/// `setGeom(w, wall, a, b)`: a pinned wall does not move, turn, stretch or trim, nor is it dragged by a joined wall's edit.
fn set_geom(w: &mut W<'_>, wall: &ModelWall, a: V2, b: V2) -> R<()> {
    pin_guard(w, wall.base.id)?;
    let ang = degrees(a, b);
    let stp = storey_lp(w, wall)?;
    let mm = w.rel_matrix(stp, wall.base.lp)?;
    w.move_placement(wall.base.lp, a[0], a[1], mm[14], ang)?;
    let bg = wall.bulge;
    let has_bulge = w.read_pset(wall.base.id, WALL_PSET)?.is_some_and(|p| p.get("Bulge").is_some_and(|v| !matches!(v, P::Undef)));
    let mut rows = vec![row("Length", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(arc_length(a, b, bg)))))];
    if bg != 0.0 || has_bulge {
        rows.push(row("Bulge", "IFCREAL", P::Num(round_d(bg, 9))));
    }
    w.upsert_pset(wall.base.id, WALL_PSET, &rows)?;
    Ok(())
}
fn set_usage(w: &mut W<'_>, wall_id: Id, set: Option<Id>, th: f64, ext_side: &str) -> R<()> {
    match w.material_rel(wall_id)? {
        Some((rel, def)) => {
            let mut r = w.touch(rel)?;
            let us = usage(w, set, th, ext_side)?;
            r.set("RelatingMaterial", JV::H(us));
            w.write(&mut r)?;
            if let Some(d) = def
                && let Some(old) = w.line(d)?
                && old.class.to_ascii_uppercase().ends_with("USAGE")
            {
                w.touch_only(d)?;
                w.api.delete(d);
            }
        }
        None => {
            let us = usage(w, set, th, ext_side)?;
            w.associate_material(wall_id, us)?;
        }
    }
    Ok(())
}
fn dedupe(rows: Vec<Row>) -> Vec<Row> {
    let mut order: Vec<String> = Vec::new();
    let mut by: HashMap<String, Row> = HashMap::new();
    for r in rows {
        if !by.contains_key(&r.0) {
            order.push(r.0.clone());
        }
        by.insert(r.0.clone(), r);
    }
    order.into_iter().filter_map(|k| by.remove(&k)).collect()
}

/// What `planTaper` answers: the pset rows, the move of the centre line to the left (mm), the mean thickness and a derived type key.
#[derive(Clone, Debug)]
pub struct TaperPlan {
    pub rows: Vec<Row>,
    pub shift: f64,
    pub mean: f64,
    pub type_key: Option<String>,
}
/// `planTaper(w, wall, changes, just)` (FX.1069): what a taper change does. Refuses with `wall.taper.err.*`.
pub fn plan_taper(w: &mut W<'_>, wall: &ModelWall, ch: &WallChanges, just: &str, starter_lod: Option<i64>) -> R<TaperPlan> {
    let fail = |key: &str| -> JsErr { JsErr(t0(key)) };
    if wall.bulge != 0.0 || ch.bulge.is_some_and(|b| b != 0.0 && !b.is_nan()) {
        return Err(fail("wall.taper.err.arc"));
    }
    let tk = match ch.type_key.as_deref() {
        Some(k) if !k.is_empty() => k.to_string(),
        _ => wall.base.type_key.clone(),
    };
    let ty: Option<J> = match wall_type(w, &tk, starter_lod)? {
        Some(t) => Some(t),
        None => wall.assembly.clone(),
    };
    let type_t = type_thickness(ty.as_ref());
    let u = |w: &W<'_>, v: f64| P::Num(round6(w.u(v)));
    let zero = |w: &W<'_>| {
        let _ = w;
        vec![row("ThicknessStart", "IFCPOSITIVELENGTHMEASURE", P::Num(0.0)), row("ThicknessEnd", "IFCPOSITIVELENGTHMEASURE", P::Num(0.0))]
    };
    let fix_of = |wf: Option<&'static str>| wf.unwrap_or("left");
    match &ch.taper {
        TaperChange::Clear => {
            if wall.ts.is_none() || wall.ts == Some(0.0) {
                return Ok(TaperPlan { rows: vec![], shift: 0.0, mean: wall.base.t, type_key: None });
            }
            let mut rows = zero(w);
            rows.push(row("Thickness", "IFCPOSITIVELENGTHMEASURE", u(w, type_t)));
            Ok(TaperPlan { rows, shift: centre_shift(fix_of(wall.fix), wall.base.t, type_t), mean: type_t, type_key: None })
        }
        TaperChange::Set { ts, te, fix } => {
            let layers: Option<Vec<J>> = ty.as_ref().map(layers_of);
            if ty.as_ref().and_then(|t| t.get("mayVary")) == Some(&J::Bool(false)) {
                return Err(fail("wall.taper.err.locked"));
            }
            let want_fix = match fix.as_deref() {
                Some("right") => "right",
                Some("left") => "left",
                _ => match wall.fix {
                    Some(f) => f,
                    None => {
                        fixed_side_for(Some(just), Some(ch.ext_side.as_deref().filter(|s| !s.is_empty()).unwrap_or(&wall.base.ext_side)))
                    }
                },
            };
            match clean_taper(Some((*ts, *te, Some(want_fix))), layers.as_deref()) {
                CleanTaper::Error(e) => Err(fail(e)),
                CleanTaper::None => {
                    // equal ends: one thickness again (the derived type of that thickness)
                    let mm = m::round(ts.n * 10.0) / 10.0;
                    let base_key = if ch.type_key.as_deref().is_some_and(|k| !k.is_empty()) {
                        ch.type_key.clone().unwrap_or_default()
                    } else {
                        wall.base.type_key.clone()
                    };
                    let key = type_at(&base_key, mm, starter_lod).ok_or_else(|| fail("wall.taper.err.layers"))?;
                    let mean0 = wall.base.t;
                    let mut rows = zero(w);
                    rows.push(row("Thickness", "IFCPOSITIVELENGTHMEASURE", u(w, mm)));
                    Ok(TaperPlan {
                        rows,
                        shift: centre_shift(wall.fix.unwrap_or(want_fix), mean0, mm),
                        mean: mm,
                        type_key: if key == wall.base.type_key { None } else { Some(key) },
                    })
                }
                CleanTaper::Value { ts: cts, te: cte, fix: cfix } => {
                    let mean = mean_thickness(cts, cte);
                    let rows = vec![
                        row("ThicknessStart", "IFCPOSITIVELENGTHMEASURE", u(w, cts)),
                        row("ThicknessEnd", "IFCPOSITIVELENGTHMEASURE", u(w, cte)),
                        row("TaperFixed", "IFCLABEL", P::s(cfix)),
                        row("Thickness", "IFCPOSITIVELENGTHMEASURE", u(w, mean)),
                    ];
                    Ok(TaperPlan { rows, shift: centre_shift(cfix, wall.base.t, mean), mean, type_key: None })
                }
            }
        }
        TaperChange::Unset => Err(JsErr("TypeError: Cannot read properties of undefined (reading 'ts')".into())),
    }
}

/// How `updateWall` is asked.
#[derive(Clone, Debug)]
pub struct UpdateOpts {
    /// walls whose end sat on a moved end move with it (default true)
    pub carry_joined: bool,
    /// the type the wall had (a project type being edited): the location line is kept against it
    pub previous_type: Option<J>,
}
impl Default for UpdateOpts {
    fn default() -> Self {
        UpdateOpts { carry_joined: true, previous_type: None }
    }
}

/// `updateWall(w, guid, changes, { carryJoined, previousType })` → the walls changed (the page regenerates them and their neighbours).
pub fn update_wall(w: &mut W<'_>, guid: &str, changes: &WallChanges, opts: &UpdateOpts, starter_lod: Option<i64>) -> R<Vec<String>> {
    valid_wall_changes(changes)?;
    let mut ch = changes.clone();
    let all0 = read_model_walls(w, None)?;
    let wall0 = all0.iter().find(|x| x.base.guid == guid).cloned().ok_or_else(|| key_err("model.err.nowall"))?;
    let mut all = peers_of(&all0, &wall0);
    let wi = all.iter().position(|x| x.base.guid == guid).ok_or_else(|| key_err("model.err.nowall"))?;
    let mut wall = all.get(wi).cloned().ok_or_else(|| key_err("model.err.nowall"))?;
    {
        // MW.315: a pinned wall keeps its heights: the base offset, the top level, the top offset and the height are refused
        let mut props: Vec<&str> = Vec::new();
        if ch.base_offset.is_some_and(|v| v.is_finite()) && (ch.base_offset.unwrap_or(0.0) - wall.base.base_offset).abs() > 1e-6 {
            props.push("baseOffset");
        }
        if ch.top_level.as_deref().is_some_and(|t| t != wall.base.top_level) {
            props.push("topLevel");
        }
        if ch.top_offset.is_some_and(|v| v.is_finite()) && (ch.top_offset.unwrap_or(0.0) - wall.base.top_offset).abs() > 1e-6 {
            props.push("topOffset");
        }
        if ch.height.is_some_and(|v| v.is_finite() && v > 0.0) && (ch.height.unwrap_or(0.0) - wall.base.height).abs() > 1e-6 {
            props.push("height");
        }
        pin_guard_props(w, wall.base.id, &props)?;
    }
    let mut touched: Vec<String> = vec![guid.to_string()];
    let carry = opts.carry_joined;
    let mut a: V2 = ch.a.as_deref().map_or(wall.base.a, pair);
    let mut b: V2 = ch.b.as_deref().map_or(wall.base.b, pair);
    let bulge_changed = ch.bulge.is_some_and(|c| (c - wall.bulge).abs() > 1e-12);
    if bulge_changed {
        check_bulge(ch.bulge.unwrap_or(0.0))?;
    }
    let mut just: String = match ch.justification.as_deref() {
        Some(j) if JUSTIFICATIONS.contains(&j) => j.to_string(),
        _ => wall.justification.to_string(),
    };
    // A core location line on a type with no core: the finish line on the same side takes over
    let mut line_was: Option<String> = None;
    if let Some(repl) = coreless_line(&just) {
        let next: Option<J> = match ch.type_key.as_deref() {
            Some(k) if !k.is_empty() => wall_type(w, k, starter_lod)?,
            _ => wall.assembly.clone(),
        };
        if let Some(n) = &next
            && !has_core(n)
        {
            line_was = Some(just.clone());
            just = repl.to_string();
            add_line_fallback(&just);
        }
    }
    let tap: Option<TaperPlan> = if ch.taper != TaperChange::Unset { Some(plan_taper(w, &wall, &ch, &just, starter_lod)?) } else { None };
    if let Some(tp) = &tap
        && let Some(k) = &tp.type_key
    {
        ch.type_key = Some(k.clone());
    }
    let has_ts = wall.ts.is_some_and(|v| v != 0.0 && !v.is_nan());
    if tap.is_none()
        && has_ts
        && let Some(k) = ch.type_key.as_deref().filter(|k| !k.is_empty() && *k != wall.base.type_key)
    {
        let ty = wall_type(w, k, starter_lod)?;
        if ty.as_ref().and_then(|t| t.get("mayVary")) == Some(&J::Bool(false)) {
            return Err(JsErr(t0("wall.taper.err.locked")));
        }
        let ok = match &ty {
            Some(t) => layers_at_ends(&layers_of(t), wall.ts, wall.te).is_some(),
            None => false,
        };
        if !ok {
            return Err(JsErr(t0("wall.taper.err.layers")));
        }
    }
    if ch.a.is_none() && ch.b.is_none() && (just != "center" || line_was.is_some() || tap.as_ref().is_some_and(|t| t.shift.abs() > 1e-6)) {
        let ty: Option<J> = match ch.type_key.as_deref() {
            Some(k) if !k.is_empty() => wall_type(w, k, starter_lod)?,
            _ => None,
        };
        let t_new = if has_ts && tap.is_none() {
            wall.base.t
        } else if let Some(t) = &ty {
            type_thickness(Some(t))
        } else {
            wall.base.t
        };
        let prev = opts.previous_type.as_ref().or(wall.assembly.as_ref());
        let new_ext = ch.ext_side.as_deref().filter(|s| !s.is_empty()).unwrap_or(&wall.base.ext_side).to_string();
        let new_asm = ty.as_ref().or(wall.assembly.as_ref());
        let mut from = location_offset(&just, wall.base.t, &wall.base.ext_side, prev);
        let mut to = location_offset(&just, t_new, &new_ext, new_asm);
        if !(from.is_some_and(f64::is_finite) && to.is_some_and(f64::is_finite)) {
            let alt = coreless_line(&just).unwrap_or("center");
            from = location_offset(alt, wall.base.t, &wall.base.ext_side, None);
            to = location_offset(alt, t_new, &new_ext, None);
        }
        let shift = match &tap {
            Some(t) => t.shift,
            None => from.unwrap_or(f64::NAN) - to.unwrap_or(f64::NAN),
        };
        if shift.abs() > 1e-6 {
            let g = wall_geom(wall.base.a, wall.base.b, wall.bulge);
            a = g.at(0.0, shift);
            b = g.at(g.l(), shift);
            if wall.bulge == 0.0 && !bulge_changed && carry {
                // 0.9 FX.65: the join solver's square move, so the corner follows at an L, at a node of three walls or more, at a T
                let plan = sq::square_move(&sq::rows_of(&all), guid, shift, None)?;
                if let Some(mine) = plan.get(guid) {
                    a = mine.a;
                    b = mine.b;
                }
                apply_plan(w, &mut all, &plan, guid, &mut touched)?;
            } else if wall.bulge == 0.0 && !bulge_changed {
                let ln = dist(a, b);
                let u = mul(sub(b, a), 1.0 / ln);
                let (na, nb) = (a, b);
                for (end, old) in [('a', wall.base.a), ('b', wall.base.b)] {
                    let nbs: Vec<&ModelWall> = all
                        .iter()
                        .filter(|o| {
                            o.base.guid != guid
                                && o.base.storey == wall.base.storey
                                && (dist(o.base.a, old) <= 1.0 || dist(o.base.b, old) <= 1.0)
                        })
                        .collect();
                    if nbs.len() != 1 || nbs[0].bulge != 0.0 {
                        continue;
                    }
                    let o = nbs[0];
                    let od = dist(o.base.a, o.base.b);
                    let dd = mul(sub(o.base.b, o.base.a), 1.0 / if od != 0.0 && !od.is_nan() { od } else { 1.0 });
                    if let Some(x) = meet(na, u, o.base.a, dd)
                        && dist(x, if end == 'a' { na } else { nb }) < 4.0 * m::max(wall.base.t, m::max(t_new, o.base.t))
                    {
                        if end == 'a' {
                            a = x;
                        } else {
                            b = x;
                        }
                    }
                }
            }
        }
    }
    if bulge_changed {
        wall.bulge = ch.bulge.unwrap_or(0.0);
        if let Some(r) = all.get_mut(wi) {
            r.bulge = wall.bulge;
        }
    }
    // 0.10 BK.173: a caller that moves ONE end of a straight wall along its own line gets the join solver's setLength
    let mut carried = false;
    if carry && wall.bulge == 0.0 && !bulge_changed && !ch.refresh_type {
        let ma = dist(a, wall.base.a) > 1e-6;
        let mb = dist(b, wall.base.b) > 1e-6;
        let u0 = sub(wall.base.b, wall.base.a);
        let l0 = m::hypot(u0[0], u0[1]);
        if l0 > 0.0 && ma != mb {
            let e = if mb { 'b' } else { 'a' };
            let to = if mb { b } else { a };
            let fix = if mb { wall.base.a } else { wall.base.b };
            let v = sub(to, fix);
            let l1 = m::hypot(v[0], v[1]);
            let off = (u0[0] * v[1] - u0[1] * v[0]).abs() / (l0 * if l1 != 0.0 && !l1.is_nan() { l1 } else { 1.0 });
            let same = (u0[0] * v[0] + u0[1] * v[1]) * (if mb { 1.0 } else { -1.0 }) > 0.0;
            if l1 >= 1.0 && off < 1e-6 && same {
                let rows = sq::rows_of(&all);
                let plan = if e == 'b' {
                    sq::set_length(&rows, guid, l1, "center")?
                } else {
                    sq::set_length_grow(&rows, guid, l1, "center", "end")?
                };
                carried = true;
                if let Some(mine) = plan.get(guid) {
                    a = mine.a;
                    b = mine.b;
                }
                apply_plan(w, &mut all, &plan, guid, &mut touched)?;
            }
        }
    }
    if dist(a, wall.base.a) > 1e-6 || dist(b, wall.base.b) > 1e-6 || bulge_changed {
        if carry && !carried {
            for (end, old, to) in [('a', wall.base.a, a), ('b', wall.base.b, b)] {
                let _ = end;
                if dist(old, to) <= 1e-6 {
                    continue;
                }
                for k in 0..all.len() {
                    let Some(o) = all.get(k).cloned() else { continue };
                    if o.base.guid == guid || o.base.storey != wall.base.storey {
                        continue;
                    }
                    let hit = if dist(o.base.a, old) <= 1.0 {
                        Some(false)
                    } else if dist(o.base.b, old) <= 1.0 {
                        Some(true)
                    } else {
                        None
                    };
                    if let Some(end_b) = hit {
                        move_end(w, &mut all, k, end_b, to)?;
                        if !touched.contains(&o.base.guid) {
                            touched.push(o.base.guid.clone());
                        }
                    }
                }
            }
        }
        if dist(a, b) < 1.0 {
            return Err(key_err("model.err.short"));
        }
        set_geom(w, &wall, a, b)?;
    }
    let mut rows: Vec<Row> = Vec::new();
    let side_now = ch.ext_side.as_deref().filter(|s| !s.is_empty()).unwrap_or(&wall.base.ext_side).to_string();
    if let Some(tk) = ch.type_key.as_deref().filter(|k| !k.is_empty())
        && (tk != wall.base.type_key || ch.refresh_type)
    {
        let tl = wall_type_line(w, tk, starter_lod)?;
        let th = type_thickness(Some(&tl.ty));
        // the type relation: out of the old one (gone when it is left empty), into the new type's
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            let objs = r.a("RelatedObjects").hrefs();
            if !objs.contains(&wall.base.id) || r.a("RelatingType").href() == Some(tl.id) {
                continue;
            }
            let rest: Vec<JV> = match r.a("RelatedObjects") {
                JV::L(l) => l.iter().filter(|h| h.href() != Some(wall.base.id)).cloned().collect(),
                _ => Vec::new(),
            };
            let mut l = w.touch(rid)?;
            if !rest.is_empty() {
                l.set("RelatedObjects", JV::L(rest));
                w.write(&mut l)?;
            } else {
                w.api.delete(rid);
            }
        }
        w.relate_type(wall.base.id, tl.id)?;
        let name = type_name(&tl.ty);
        let own = !wall.base.type_key.starts_with("wall-im-");
        let mut line = w.touch(wall.base.id)?;
        if own {
            line.set("Name", w.l(&name));
        }
        line.set("ObjectType", w.l(&name));
        w.write(&mut line)?;
        rows.push(row("TypeKey", "IFCIDENTIFIER", P::s(tk)));
        let keep_t = if has_ts && tap.is_none() {
            wall.base.t
        } else if let Some(t) = &tap {
            t.mean
        } else {
            th
        };
        rows.push(row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(keep_t)))));
        if own {
            w.upsert_pset(
                wall.base.id,
                "Pset_WallCommon",
                &[row("Reference", "IFCIDENTIFIER", P::s(&name)), row("IsExternal", "IFCBOOLEAN", P::Bool(jtruthy(tl.ty.get("exterior"))))],
            )?;
        }
        set_usage(w, wall.base.id, tl.set, th, &side_now)?;
    } else if let Some(es) = ch.ext_side.as_deref().filter(|s| !s.is_empty() && *s != wall.base.ext_side)
        && let Some((_, Some(def))) = w.material_rel(wall.base.id)?
        && let Some(u) = w.line(def)?
        && let Some(set) = u.get("ForLayerSet").filter(|v| v.truthy()).and_then(JV::href)
    {
        set_usage(w, wall.base.id, Some(set), wall.base.t, es)?;
    }
    if let Some(tp) = &tap {
        rows.extend(tp.rows.clone());
    } else if ch.taper_flip && has_ts {
        rows.push(row("TaperFixed", "IFCLABEL", P::s(if wall.fix == Some("left") { "right" } else { "left" })));
    }
    if let Some(es) = ch.ext_side.as_deref().filter(|s| !s.is_empty()) {
        rows.push(row("ExteriorSide", "IFCLABEL", P::s(if es == "right" { "right" } else { "left" })));
    }
    if let Some(bo) = ch.base_offset.filter(|v| v.is_finite()) {
        rows.push(row("BaseOffset", "IFCLENGTHMEASURE", P::Num(round6(w.u(bo)))));
        let stp = storey_lp(w, &wall)?;
        let mm = w.rel_matrix(stp, wall.base.lp)?;
        let ang = degrees(a, b);
        if (mm[14] - bo).abs() > 1e-6 {
            w.move_placement(wall.base.lp, a[0], a[1], bo, ang)?;
        }
    }
    if just != wall.justification {
        rows.push(row("Justification", "IFCLABEL", P::s(&just)));
    }
    if let Some((ja, jb)) = ch.join_allowed {
        let mut off = (wall.join_off.a, wall.join_off.b);
        if let Some(v) = ja {
            off.0 = !v;
        }
        if let Some(v) = jb {
            off.1 = !v;
        }
        let s = format!("{}{}", if off.0 { "a" } else { "" }, if off.1 { "b" } else { "" });
        rows.push(row("JoinOff", "IFCIDENTIFIER", P::s(if s.is_empty() { "none" } else { &s })));
    }
    if let Some(tl) = &ch.top_level {
        rows.push(row("TopLevel", "IFCIDENTIFIER", P::s(tl)));
    }
    if let Some(so) = &ch.show_on {
        rows.push(row("ShowOn", "IFCTEXT", P::s(&show_on_text(Some(so)))));
    }
    if let Some(sa) = &ch.show_as {
        rows.push(row("ShowAs", "IFCLABEL", P::s(&clean_show_as(Some(sa)))));
    }
    if let Some(to) = ch.top_offset.filter(|v| v.is_finite()) {
        rows.push(row("TopOffset", "IFCLENGTHMEASURE", P::Num(round6(w.u(to)))));
    }
    if let Some(h) = ch.height.filter(|v| v.is_finite() && *v > 0.0) {
        rows.push(row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(h)))));
        rows.push(row("TopLevel", "IFCIDENTIFIER", P::s("")));
    }
    if !rows.is_empty() {
        w.upsert_pset(wall.base.id, WALL_PSET, &dedupe(rows))?;
    }
    Ok(touched)
}

/// The other walls of a solver plan are written (the wall itself is the caller's).
fn apply_plan(w: &mut W<'_>, all: &mut [ModelWall], plan: &sq::Plan, guid: &str, touched: &mut Vec<String>) -> R<()> {
    for (g2, mv) in &plan.items {
        if g2 == guid {
            continue;
        }
        let Some(k) = all.iter().position(|x| &x.base.guid == g2) else { continue };
        let Some(o) = all.get(k).cloned() else { continue };
        if dist(o.base.a, mv.a) <= 1e-9 && dist(o.base.b, mv.b) <= 1e-9 {
            continue;
        }
        if dist(mv.a, mv.b) < 1.0 {
            return Err(key_err("model.err.short"));
        }
        set_geom(w, &o, mv.a, mv.b)?;
        if let Some(r) = all.get_mut(k) {
            r.base.a = mv.a;
            r.base.b = mv.b;
        }
        if !touched.contains(g2) {
            touched.push(g2.clone());
        }
    }
    Ok(())
}
fn move_end(w: &mut W<'_>, all: &mut [ModelWall], k: usize, end_b: bool, to: V2) -> R<()> {
    let Some(x) = all.get(k).cloned() else { return Ok(()) };
    let na = if end_b { x.base.a } else { to };
    let nb = if end_b { to } else { x.base.b };
    if dist(na, nb) < 1.0 {
        return Err(key_err("model.err.short"));
    }
    set_geom(w, &x, na, nb)?;
    if let Some(y) = all.get_mut(k) {
        y.base.a = na;
        y.base.b = nb;
    }
    Ok(())
}

/// `deleteWalls(w, guids)`: delete walls with what they host (openings and what fills them) → the storeys touched.
pub fn delete_walls(w: &mut W<'_>, guids: &[String]) -> R<Vec<Id>> {
    let hix = w.host_index()?;
    let mut list = Vec::new();
    let mut storeys: Vec<Option<Id>> = Vec::new();
    let so = w.storey_of()?;
    for g in guids {
        let Some(id) = w.by_guid(g)? else { continue };
        list.push(id);
        let s = so.get(&id_key(id)).copied();
        if !storeys.contains(&s) {
            storeys.push(s);
        }
        for op in hix.voids.get(&id_key(id)).cloned().unwrap_or_default() {
            list.push(op);
            for f in hix.fills.get(&id_key(op)).cloned().unwrap_or_default() {
                list.push(f);
            }
        }
    }
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(storeys.into_iter().flatten().collect())
}

/// `setJoinStyleRecord(w, key, { style, through })` (0.9 WT.5): the style of one join, kept IN its record's name.
pub fn set_join_style_record(w: &mut W<'_>, key: &str, style: &str, through: Option<&str>) -> R<crate::draw::wall_model::Stored> {
    let rec = read_join_records(w)?.into_iter().find(|r| r.join.key == key).ok_or_else(|| key_err("model.err.nojoin"))?;
    let token = crate::draw::wall_outlines::style_token(style, if through == Some(rec.join.b.guid.as_str()) { 2 } else { 1 });
    let mut line = w.touch(rec.rel_id)?;
    let name = format!(
        "{}{}{}",
        crate::draw::wall_model::JOIN_NAME,
        format!(" {}", rec.join.kind),
        if token.is_empty() { String::new() } else { format!(" {token}") }
    );
    line.set("Name", w.l(&name));
    w.write(&mut line)?;
    Ok(rec)
}

// ------------------------------------------------------------------------------------------------------- the wall's shape

/// The wall Shape hooks (`SHAPE_HOOKS` of model-walls.js, handed in by wall-shape.js: 0.9 WT.6): what the Shape tools do while walls are made
/// again. Without them (a run that never loads the Shape tools) a shaped wall is written as its plain extrusion.
pub trait ShapeHooks {
    /// `follow(w, wall, host)`: MW.266, shaped cuts and lintels go through the wall as it is now
    fn follow(&mut self, _w: &mut W<'_>, _wall: &ModelWall, _host: &HostIndex) -> R<()> {
        Ok(())
    }
    /// `write(w, wall, poly, host, cache, forced)`: a shaped wall's body (curved walls too) → wrote?; `begin_storey` resets the cache
    fn write(&mut self, w: &mut W<'_>, wall: &ModelWall, poly: &Outline, host: &HostIndex, forced: bool) -> R<bool>;
    /// a new storey's walls are being made again: what the attached roofs and slabs are is read once for them
    fn begin_storey(&mut self) {}
    /// `curtains(w)` (MW.494): curtain systems attached to a roof are cut again with it → how many
    fn curtains(&mut self, _w: &mut W<'_>) -> R<usize> {
        Ok(0)
    }
}
/// `setWallQuantityHook(fn)` (0.10 BK.42): the pass that measures a level's walls by the project's measurement method.
pub trait QuantityHook {
    fn run(&mut self, w: &mut W<'_>, storey: Id, walls: &[ModelWall], host: &HostIndex) -> R<()>;
}
/// The two hooks a run may carry.
#[derive(Default)]
pub struct Hooks<'h> {
    pub shape: Option<&'h mut dyn ShapeHooks>,
    pub quantity: Option<&'h mut dyn QuantityHook>,
}

/// `toLocal(wall, poly)`: points `[x, y, bulge?]` in the wall's own axes
pub fn to_local3(wall: &ModelWall, poly: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let ang = m::atan2(wall.base.b[1] - wall.base.a[1], wall.base.b[0] - wall.base.a[0]);
    let (c, s) = (m::cos(ang), m::sin(ang));
    let a = wall.base.a;
    poly.iter().map(|p| [(p[0] - a[0]) * c + (p[1] - a[1]) * s, -(p[0] - a[0]) * s + (p[1] - a[1]) * c, p[2]]).collect()
}
fn to_local2(wall: &ModelWall, poly: &[V2]) -> Vec<V2> {
    let t: Vec<[f64; 3]> = poly.iter().map(|p| [p[0], p[1], 0.0]).collect();
    to_local3(wall, &t).iter().map(|p| [p[0], p[1]]).collect()
}
fn same_poly(a: &[V2], b: &[V2]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let n = b.len();
    for k in 0..a.len() {
        if a.iter().enumerate().all(|(i, p)| {
            dist(*p, b.get(i.wrapping_add(k).checked_rem(n).unwrap_or(0)).copied().unwrap_or([f64::NAN, f64::NAN])) < SHAPE_TOL_MM
        }) {
            return true;
        }
    }
    false
}

/// What the wall's shape holds now: its body outline (wall axes, mm, closing point dropped), extrusion depth, axis length.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredShape {
    pub points: Vec<V2>,
    pub depth: Option<f64>,
    pub len: Option<f64>,
}
fn coords_mm(w: &W<'_>, id: Id) -> R<Vec<f64>> {
    let p = w.must(id)?;
    Ok(match p.a("Coordinates") {
        JV::L(l) => l.iter().map(|v| v.val().number() * w.unit_mm).collect(),
        _ => return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'map')".into())),
    })
}
fn first_item(w: &W<'_>, r: &crate::wapi::Line) -> R<Option<crate::wapi::Line>> {
    let first = match r.a("Items") {
        JV::L(l) => l.first().and_then(JV::href),
        _ => None,
    };
    match first {
        Some(i) => w.line(i),
        None => Ok(None),
    }
}
/// `storedShape(w, id)`
pub fn stored_shape(w: &W<'_>, id: Id) -> R<Option<StoredShape>> {
    let Some(rep) = w.line(id)?.and_then(|l| l.a("Representation").href()) else { return Ok(None) };
    let Some(line) = w.line(rep)? else { return Ok(None) };
    let mut points: Option<Vec<V2>> = None;
    let mut depth: Option<f64> = None;
    let mut len: Option<f64> = None;
    for h in line.a("Representations").hrefs() {
        let Some(r) = w.line(h)? else { continue };
        let ident = r.a("RepresentationIdentifier").val_str();
        let Some(item) = first_item(w, &r)? else { continue };
        if ident.as_deref() == Some("Body") && item.get("SweptArea").is_some_and(JV::truthy) {
            depth = Some(item.a("Depth").val().number() * w.unit_mm);
            let sa = match item.a("SweptArea").href() {
                Some(x) => w.line(x)?,
                None => None,
            };
            let curve = match sa.and_then(|s| s.a("OuterCurve").href()) {
                Some(c) => w.line(c)?,
                None => None,
            };
            let mut pts: Vec<V2> = Vec::new();
            if let Some(c) = &curve {
                match c.a("Points") {
                    // a polyline: its points; 0.6 round 2: a curved wall's profile is an IfcIndexedPolyCurve (its point list: corners and the arcs' middles)
                    JV::L(l) => {
                        for p in l.iter().filter_map(JV::href) {
                            let v = coords_mm(w, p)?;
                            pts.push([v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN)]);
                        }
                    }
                    other => {
                        if let Some(list) = other.href().map(|x| w.line(x)).transpose()?.flatten()
                            && let JV::L(rows) = list.a("CoordList")
                        {
                            for q in rows {
                                if let JV::L(vs) = q {
                                    let v: Vec<f64> = vs.iter().map(|x| x.val().number() * w.unit_mm).collect();
                                    pts.push([v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN)]);
                                }
                            }
                        }
                    }
                }
            }
            if pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-6 {
                pts.pop();
            }
            points = Some(pts);
        } else if ident.as_deref() == Some("Axis") && item.get("Points").is_some_and(JV::truthy) {
            let mut pts: Vec<V2> = Vec::new();
            for p in item.a("Points").hrefs() {
                let v = coords_mm(w, p)?;
                pts.push([v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN)]);
            }
            len = Some(if pts.len() > 1 { dist(pts[0], pts[pts.len() - 1]) } else { 0.0 });
        } else if ident.as_deref() == Some("Axis") && item.get("BasisCurve").is_some_and(JV::truthy) {
            // an IfcTrimmedCurve of an IfcCircle: the arc between its two trimming points, the way it runs
            let circ = match item.a("BasisCurve").href() {
                Some(c) => w.line(c)?,
                None => None,
            };
            let rad = circ.as_ref().map_or(f64::NAN, |c| c.a("Radius").val().number() * w.unit_mm);
            let pos = match circ.as_ref().and_then(|c| c.a("Position").href()) {
                Some(p) => w.line(p)?,
                None => None,
            };
            let loc = match pos.as_ref().and_then(|p| p.a("Location").href()) {
                Some(l) => w.line(l)?,
                None => None,
            };
            let cpt: Option<Vec<f64>> = match loc.as_ref().map(|l| l.a("Coordinates")) {
                Some(JV::L(l)) => Some(l.iter().map(|v| v.val().number() * w.unit_mm).collect()),
                _ => None,
            };
            let tp = |tr: &JV| -> R<Option<Vec<f64>>> {
                if let JV::L(l) = tr {
                    for x in l {
                        if let Some(hid) = x.href()
                            && let Some(pl) = w.line(hid)?
                            && pl.get("Coordinates").is_some_and(JV::truthy)
                        {
                            return Ok(Some(coords_mm(w, hid)?));
                        }
                    }
                }
                Ok(None)
            };
            let (p1, p2) = (tp(item.a("Trim1"))?, tp(item.a("Trim2"))?);
            if rad > 0.0
                && let (Some(c), Some(p1), Some(p2)) = (cpt, p1, p2)
            {
                let sa = item.a("SenseAgreement");
                let sense = matches!(sa, JV::Bool(true)) || {
                    let s = sa.val().string().to_ascii_lowercase();
                    matches!(s.as_str(), "t" | ".t" | "t." | ".t." | "true")
                };
                let g = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(f64::NAN);
                let mut d = m::atan2(g(&p2, 1) - g(&c, 1), g(&p2, 0) - g(&c, 0)) - m::atan2(g(&p1, 1) - g(&c, 1), g(&p1, 0) - g(&c, 0));
                let tau = 2.0 * std::f64::consts::PI;
                if sense {
                    while d <= 0.0 {
                        d += tau;
                    }
                } else {
                    while d >= 0.0 {
                        d -= tau;
                    }
                }
                len = Some(rad * d.abs());
            }
        }
    }
    Ok(points.map(|points| StoredShape { points, depth, len }))
}

/// `stretchAdopted(w, id, q, t)` (MW.767): an opening hung on a converted wall (wall-adopt.js) is cut through the wall as thick as it is now.
pub fn stretch_adopted(w: &mut W<'_>, id: Id, q: &HashMap<String, P>, t: f64) -> R<()> {
    if !((q.get("Through").map_or(f64::NAN, P::number) * w.unit_mm - t).abs() > 0.5) {
        return Ok(());
    }
    let wd = q.get("Width").map_or(f64::NAN, P::number) * w.unit_mm;
    let ht = q.get("Height").map_or(f64::NAN, P::number) * w.unit_mm;
    let bx = w.boxx(0.0, -t / 2.0 - 10.0, 0.0, wd, t / 2.0 + 10.0, ht)?;
    let body = w.rep("body", "Body", "SweptSolid", &[bx])?;
    w.set_shape(id, &[body])?;
    w.upsert_pset(id, "CadCraft_Opening", &[row("Through", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(t))))])?;
    Ok(())
}
/// `moveAdoptedOpenings(w, wall, shift)` (MW.767): those openings keep their place when the wall's start slid `shift` mm along its line,
/// and refuse a wall too short for them.
pub fn move_adopted_openings(w: &mut W<'_>, wall: &ModelWall, shift: f64) -> R<()> {
    let hix = w.host_index()?;
    for id in hix.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
        let Some(q) = w.read_pset(id, "CadCraft_Opening")? else { continue };
        if q.get("Kind").and_then(P::as_str).as_deref() != Some("adopted") {
            continue;
        }
        let lp = w
            .must(id)?
            .a("ObjectPlacement")
            .href()
            .ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'value')".into()))?;
        let mm = w.rel_matrix(wall.base.lp, lp)?;
        let x = mm[12] - shift;
        if x < -1.0 || x + q.get("Width").map_or(f64::NAN, P::number) * w.unit_mm > wall.base.len + 1.0 {
            return Err(key_err("model.err.nofit"));
        }
        if shift.abs() > 1e-6 {
            w.move_placement(lp, x, mm[13], mm[14], m::atan2(mm[1], mm[0]) * 180.0 / std::f64::consts::PI)?;
        }
    }
    Ok(())
}

/// `writeWallShape(w, wall, poly, host)`: the wall's Axis and Body from its outline (plan, mm) and height; quantities with its openings taken off.
pub fn write_wall_shape(w: &mut W<'_>, wall: &ModelWall, poly: &Outline, host: &HostIndex) -> R<()> {
    let local = to_local2(wall, &poly.poly);
    // 0.6 round 2: a curved wall's Axis is an arc (IfcTrimmedCurve of an IfcCircle) and its profile has arc edges
    let curved = arc_of(wall.base.a, wall.base.b, wall.bulge).is_some() && poly.bulged.is_some();
    let axis_item = if curved {
        arc_axis_curve(w, wall.base.a, wall.base.b, wall.bulge)?
    } else {
        w.polyline2(&[[0.0, 0.0], [wall.base.len, 0.0]], false)?
    };
    let axis = w.rep("axis", "Axis", "Curve2D", &[axis_item])?;
    let prof = match (&poly.bulged, curved) {
        (Some(bg), true) => {
            let c = profile_curve(w, &to_local3(wall, bg))?;
            w.make("IFCARBITRARYCLOSEDPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(c)])?
        }
        _ => w.profile(&local, None)?,
    };
    let ex = w.extrude(prof, 0.0, wall.base.height)?;
    let body = w.rep("body", "Body", "SweptSolid", &[ex])?;
    w.set_shape(wall.base.id, &[axis, body])?;
    let foot = crate::draw::wall_outlines::poly_area(&local).abs();
    let mut open_area = 0.0;
    let mut open_vol = 0.0;
    let um = w.unit_mm;
    let nw = NicheWall {
        t: wall.base.t,
        len: wall.base.len,
        height: wall.base.height,
        base_offset: wall.base.base_offset,
        bulge: wall.bulge,
        lp: wall.base.lp,
    };
    for op in host.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
        // MW.46: a niche takes width x height x depth off the volume; the side area is unchanged
        if let Some(nq) = w.read_pset(op, "CadCraft_Niche")? {
            let n = |k: &str| nq.get(k).map_or(f64::NAN, P::number) * um;
            open_vol += n("Width") * n("Height") * n("Depth");
            continue;
        }
        let q = w.read_pset(op, "CadCraft_Opening")?;
        if w.read_pset(op, "CadCraft_JoinOpening")?.is_some() {
            continue;
        }
        if let Some(q) = &q
            && q.get("Kind").and_then(P::as_str).as_deref() == Some("adopted")
        {
            stretch_adopted(w, op, q, wall.base.t)?;
        }
        let Some(q) = q else {
            // MW.46: another program's box recess is a niche too
            let f = if host.fills.contains_key(&id_key(op)) {
                None
            } else {
                let l = w.must(op)?;
                foreign_niche(w, &l, &nw)?
            };
            if let Some(f) = f {
                open_vol += f.width * f.height * f.depth;
            }
            continue;
        };
        let ow = q.get("Width").map_or(f64::NAN, P::number) * um;
        let oh = q.get("Height").map_or(f64::NAN, P::number) * um;
        if ow > 0.0 && oh > 0.0 {
            let a = opening_area(w, op, ow, oh)?;
            open_area += a;
            open_vol += a * wall.base.t;
        }
    }
    let net = wall_side(
        wall.base.len,
        wall.base.height,
        None,
        &[Some(QOpening { id: None, area: Some(open_area), width: 0.0, height: 0.0 })],
        None,
        0.0,
    )
    .m
    .net;
    let q: Vec<QRow> = vec![
        ("Length".into(), "length", wall.base.len),
        ("Width".into(), "length", wall.base.t),
        ("Height".into(), "length", wall.base.height),
        ("GrossFootprintArea".into(), "area", foot),
        ("GrossSideArea".into(), "area", wall.base.len * wall.base.height),
        ("NetSideArea".into(), "area", net),
        ("GrossVolume".into(), "volume", foot * wall.base.height),
        ("NetVolume".into(), "volume", m::max(0.0, foot * wall.base.height - open_vol)),
    ];
    w.upsert_qto(wall.base.id, "Qto_WallBaseQuantities", &q)?;
    let mut rows = vec![
        row("Length", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(wall.base.len)))),
        row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(wall.base.t)))),
    ];
    if !wall.base.top_level.is_empty() {
        rows.push(row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(wall.base.height)))));
    }
    w.upsert_pset(wall.base.id, WALL_PSET, &rows)?;
    Ok(())
}

/// `outlinesByOption(w, walls)`: `wallOutlines` of one storey's walls, with design options kept apart (MW.286).
pub fn outlines_by_option(w: &mut W<'_>, walls: &[ModelWall]) -> R<OMap<String, Option<Outline>>> {
    let of = |list: &[&ModelWall]| -> OMap<String, Option<Outline>> {
        let specs: Vec<WallSpec> = list.iter().map(|x| x.spec()).collect();
        wall_outlines(&specs, 1.0, None)
    };
    let groups = join_groups(w, walls)?;
    let Some(groups) = groups else {
        let all: Vec<&ModelWall> = walls.iter().collect();
        return Ok(of(&all));
    };
    let mut out: OMap<String, Option<Outline>> = OMap::default();
    for g in groups {
        let o = of(&g.around);
        for x in &g.members {
            out.set(x.base.guid.clone(), o.get(&x.base.guid).cloned().flatten());
        }
    }
    Ok(out)
}

/// `regenWalls(w, storey, force)`: bring a storey's walls up to date: every wall whose joined outline, length or height differs from what
/// its shape holds gets a new shape, quantities and pset values; `force` (GlobalIds) are redone anyway (their openings changed). → how many
/// walls were rewritten. Call it after any change to walls, levels or openings.
pub fn regen_walls(w: &mut W<'_>, storey: Option<Id>, force: Option<&[String]>, hooks: &mut Hooks<'_>) -> R<usize> {
    let walls = read_model_walls(w, storey)?;
    if walls.is_empty() {
        return Ok(0);
    }
    crate::draw::wall_model::sync_joins(w, &walls)?;
    let outlines = outlines_by_option(w, &walls)?;
    let forced: Vec<&str> = force.unwrap_or(&[]).iter().map(String::as_str).collect();
    let host = w.host_index()?;
    let mut n = 0usize;
    if let Some(h) = hooks.shape.as_deref_mut() {
        h.begin_storey();
    }
    for wall in &walls {
        let Some(Some(poly)) = outlines.get(&wall.base.guid) else { continue };
        if let Some(h) = hooks.shape.as_deref_mut() {
            h.follow(w, wall, &host)?;
            if wall.shape.is_some() {
                for op in host.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
                    if let Some(q) = w.read_pset(op, "CadCraft_Opening")?
                        && q.get("Kind").and_then(P::as_str).as_deref() == Some("adopted")
                    {
                        stretch_adopted(w, op, &q, wall.base.t)?;
                    }
                }
                if h.write(w, wall, poly, &host, forced.contains(&wall.base.guid.as_str()))? {
                    n += 1;
                }
                continue;
            }
        }
        let local = match &poly.bulged {
            Some(bg) => profile_key_points(&to_local3(wall, bg), w.v4),
            None => {
                let t: Vec<[f64; 3]> = poly.poly.iter().map(|p| [p[0], p[1], 0.0]).collect();
                profile_key_points(&to_local3(wall, &t), w.v4)
            }
        };
        if !forced.contains(&wall.base.guid.as_str())
            && let Some(cur) = stored_shape(w, wall.base.id)?
            && (cur.depth.unwrap_or(0.0) - wall.base.height).abs() < SHAPE_TOL_MM
            && (cur.len.unwrap_or(0.0) - wall.base.len).abs() < SHAPE_TOL_MM
            && same_poly(&cur.points, &local)
        {
            continue;
        }
        write_wall_shape(w, wall, poly, &host)?;
        n += 1;
    }
    if let (Some(q), Some(st)) = (hooks.quantity.as_deref_mut(), storey) {
        q.run(w, st, &walls, &host)?;
    }
    Ok(n)
}

/// `regenAttached(w)` (0.9 WT.6): the storeys whose walls are attached to a roof, slab or ceiling made again (after those changed) → walls rewritten.
pub fn regen_attached(w: &mut W<'_>, hooks: &mut Hooks<'_>) -> R<usize> {
    if hooks.shape.is_none() {
        return Ok(0);
    }
    let mut st: Vec<Option<Id>> = Vec::new();
    for x in read_model_walls(w, None)? {
        if let Some(s) = &x.shape
            && (!s[1].is_empty() || !s[2].is_empty())
            && !st.contains(&x.base.storey)
        {
            st.push(x.base.storey);
        }
    }
    let mut n = 0;
    for s0 in st {
        n += regen_walls(w, s0, None, hooks)?;
    }
    if let Some(h) = hooks.shape.as_deref_mut() {
        n += h.curtains(w)?;
    }
    Ok(n)
}

/// `staleWallStoreys(w)` (FX.1068): the storeys whose walls hold a body that is not the one the walls' corners give now. Read only. Walls
/// with a shape (WT.6) are left out when the Shape hooks are there: their body is written by the shape code.
pub fn stale_wall_storeys(w: &mut W<'_>, has_shape_hooks: bool) -> R<Vec<Id>> {
    let mut out = Vec::new();
    for l in read_levels(w)? {
        let walls = read_model_walls(w, Some(l.id))?;
        if walls.is_empty() {
            continue;
        }
        let outlines = outlines_by_option(w, &walls)?;
        let mut stale = false;
        for wall in &walls {
            let Some(Some(poly)) = outlines.get(&wall.base.guid) else { continue };
            if has_shape_hooks && wall.shape.is_some() {
                continue;
            }
            let Some(cur) = stored_shape(w, wall.base.id)? else { continue };
            let local = match &poly.bulged {
                Some(bg) => profile_key_points(&to_local3(wall, bg), w.v4),
                None => {
                    let t: Vec<[f64; 3]> = poly.poly.iter().map(|p| [p[0], p[1], 0.0]).collect();
                    profile_key_points(&to_local3(wall, &t), w.v4)
                }
            };
            if !((cur.depth.unwrap_or(0.0) - wall.base.height).abs() < SHAPE_TOL_MM
                && (cur.len.unwrap_or(0.0) - wall.base.len).abs() < SHAPE_TOL_MM
                && same_poly(&cur.points, &local))
            {
                stale = true;
                break;
            }
        }
        if stale {
            out.push(l.id);
        }
    }
    Ok(out)
}

/// The stripped wall `writeWall` of wall-adopt.js hands to the shape writers: `{ id, guid, a, b, len, t, height, bulge: 0, topLevel: '',
/// baseOffset, storey, lp }` and nothing else.
#[allow(clippy::too_many_arguments)]
pub fn plain_wall(
    id: Id,
    guid: &str,
    a: V2,
    b: V2,
    len: f64,
    t: f64,
    height: f64,
    base_offset: f64,
    storey: Option<Id>,
    lp: Id,
) -> ModelWall {
    ModelWall {
        base: Wall {
            id,
            guid: guid.to_string(),
            storey,
            a,
            b,
            len,
            t,
            z: 0.0,
            base_offset,
            top_level: String::new(),
            top_offset: 0.0,
            fixed_height: 0.0,
            type_key: String::new(),
            type_name: String::new(),
            ext_side: "left".into(),
            lp,
            name: String::new(),
            height,
        },
        bulge: 0.0,
        justification: "center",
        join_off: Default::default(),
        show_on: None,
        show_as: None,
        mark: None,
        reference_issue: None,
        assembly_layers: None,
        assembly: None,
        ts: None,
        te: None,
        fix: None,
        taper_issue: None,
        half: None,
        shape: None,
        opt: None,
        stack_mark: None,
        stack: false,
        host_tie: None,
        keynote: None,
        joins: None,
    }
}
