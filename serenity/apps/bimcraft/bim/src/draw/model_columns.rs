//! model-columns.js (BimCraft 0.17.0): columns placed on the plan (0.6 DF.16), their steel sections, materials and base offsets (0.12 FX.478),
//! "Base: On the ground" (MW.516), which other plans show a column (MW.711), and the follow-ups after a level or the ground moved.
//!
//! A column is an IfcColumn (IFC4 .COLUMN.) contained in its level, placed at its centre relative to the level and turned by its angle; its body
//! is the section extruded up from its base offset by its length; it is defined by an IfcColumnType of its size (struct_types.rs). The sets are
//! Pset_ColumnCommon, Qto_ColumnBaseQuantities and CadCraft_Column. Plan millimetres in the storey's own axes.
//!
//! The JavaScript's `advise('column', columnAdvice(c, h), ...)` after the checks only queues a warning for the advice list of the window
//! (draw-advice.js keeps it in memory); it does not touch the model, and is not ported. `addGroundFollower(rebuildColumnsOnGround)` is a
//! registration of the host's follower list: the host calls [`rebuild_columns_on_ground`].

use cc_io_ifc::model::{Id, id_key};
use serde_json::Value as J;
use std::collections::HashMap;

use crate::api::{JsErr, R};
use crate::draw::levels::{Level, level_above, read_levels};
use crate::draw::struct_types::{
    MATERIALS, MemberIn, MemberSpec, material_name, member_profiles, member_spec, profile_def, profile_key, set_typing_spec, set_weight,
};
use crate::draw::wall_assemblies::{clean_show_as, clean_show_on, show_on_text};
use crate::draw::wall_openings::ground_lookup;
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{QRow, Row, W, key_err, round_d, round6, row};
use crate::wapi::{JV, P};

pub const COLUMN_PSET: &str = "CadCraft_Column";
const IN: f64 = 25.4;
const FLOOR: f64 = 10.0;

/// A column as `readColumns` returns it and `writeColumn` takes it (the JavaScript's plain object; `COLUMN_DEFAULTS` is [`Column::default`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// None = a column not yet made
    pub id: Option<Id>,
    pub guid: Option<String>,
    pub storey: Option<Id>,
    pub at: [f64; 2],
    pub shape: String,
    pub profile_id: String,
    pub width: f64,
    pub depth: f64,
    pub angle: f64,
    pub top_level: String,
    pub top_offset: f64,
    /// the fixed height
    pub height: f64,
    pub base_offset: f64,
    pub section: String,
    pub material: String,
    pub type_name: String,
    pub on_ground: bool,
    /// the height used (to the top level or the fixed one)
    pub h: f64,
    /// `showOn` (MW.711): 'home' | 'all' | [guid…] | ''; None = not set on the column
    pub show_on: Option<J>,
    pub show_as: Option<String>,
    /// what its type says (`typeShow`)
    pub type_show: Option<(J, String)>,
}
impl Default for Column {
    fn default() -> Self {
        Column {
            id: None,
            guid: None,
            storey: None,
            at: [0.0, 0.0],
            shape: "rect".into(),
            profile_id: String::new(),
            width: 12.0 * IN,
            depth: 12.0 * IN,
            angle: 0.0,
            top_level: String::new(),
            top_offset: 0.0,
            height: 3000.0,
            base_offset: 0.0,
            section: String::new(),
            material: "concrete".into(),
            type_name: String::new(),
            on_ground: false,
            h: 0.0,
            show_on: None,
            show_as: None,
            type_show: None,
        }
    }
}
/// What a change or a placement overrides (a key the caller left out stays).
#[derive(Clone, Debug, Default)]
pub struct ColumnChange {
    pub at: Option<[f64; 2]>,
    pub shape: Option<String>,
    pub profile_id: Option<String>,
    pub width: Option<f64>,
    pub depth: Option<f64>,
    pub angle: Option<f64>,
    pub top_level: Option<String>,
    pub top_offset: Option<f64>,
    pub height: Option<f64>,
    pub base_offset: Option<f64>,
    pub section: Option<String>,
    pub material: Option<String>,
    pub on_ground: Option<bool>,
    pub show_on: Option<J>,
    pub show_as: Option<String>,
}
impl Column {
    /// `{ ...c, ...ch }`
    pub fn with(&self, ch: &ColumnChange) -> Column {
        let mut c = self.clone();
        if let Some(v) = ch.at {
            c.at = v;
        }
        macro_rules! set {
            ($f:ident) => {
                if let Some(v) = &ch.$f {
                    c.$f = v.clone();
                }
            };
        }
        set!(shape);
        set!(profile_id);
        set!(width);
        set!(depth);
        set!(angle);
        set!(top_level);
        set!(top_offset);
        set!(height);
        set!(base_offset);
        set!(section);
        set!(material);
        set!(on_ground);
        if ch.show_on.is_some() {
            c.show_on = ch.show_on.clone();
        }
        if ch.show_as.is_some() {
            c.show_as = ch.show_as.clone();
        }
        c
    }
}
fn num0(p: Option<&P>) -> f64 {
    let n = p.map_or(f64::NAN, P::number);
    if n.is_nan() || n == 0.0 { 0.0 } else { n }
}
fn text_or(p: Option<&P>) -> String {
    match p {
        Some(x) if x.truthy() => x.string(),
        _ => String::new(),
    }
}
fn is_str(p: Option<&P>, s: &str) -> bool {
    p.is_some_and(|x| matches!(x, P::Str(_)) && x.string() == s)
}
fn p_json(p: Option<&P>) -> Option<J> {
    match p {
        None | Some(P::Undef) => None,
        Some(x) => Some(match x {
            P::Num(n) => crate::jsv::jnum(*n),
            P::Bool(b) => J::Bool(*b),
            P::Null => J::Null,
            other => J::String(other.string()),
        }),
    }
}
/// `readColumns(w, storey)`: the columns of the file (all, or one level's)
pub fn read_columns(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<Column>> {
    let mut out = Vec::new();
    let so = w.storey_of()?;
    let levels = read_levels(w)?;
    let types = column_type_shows(w)?;
    let mm = w.unit_mm;
    for id in w.ids("IFCCOLUMN") {
        let Some(ps) = w.read_pset(id, COLUMN_PSET)? else { continue };
        let st = so.get(&id_key(id)).copied();
        if let Some(want) = storey
            && st.is_none_or(|s| id_key(s) != id_key(want))
        {
            continue;
        }
        let line = w.must(id)?;
        let lp = line.a("ObjectPlacement").href();
        let m = match (lp, st) {
            (Some(lp), Some(st)) => {
                let sp = w.must(st)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: no placement".into()))?;
                w.rel_matrix(sp, lp)?
            }
            _ => [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        };
        let shape = if is_str(ps.get("Shape"), "round") {
            "round"
        } else if is_str(ps.get("Shape"), "steel") {
            "steel"
        } else if is_str(ps.get("Shape"), "profile") {
            "profile"
        } else {
            "rect"
        };
        let mat_p = ps.get("Material").map(P::string);
        let material = match &mat_p {
            Some(m) if MATERIALS.contains(&m.as_str()) && matches!(ps.get("Material"), Some(P::Str(_))) => m.clone(),
            _ => if shape == "steel" { "steel" } else { "concrete" }.to_string(),
        };
        let mut c = Column {
            id: Some(id),
            guid: line.a("GlobalId").val_str(),
            storey: st,
            at: [m[12], m[13]],
            shape: shape.into(),
            profile_id: text_or(ps.get("ProfileId")),
            width: ps.get("Width").map_or(f64::NAN, P::number) * mm,
            depth: ps.get("Depth").map_or(f64::NAN, P::number) * mm,
            angle: num0(ps.get("Angle")),
            top_level: text_or(ps.get("TopLevel")),
            top_offset: num0(ps.get("TopOffset")) * mm,
            height: num0(ps.get("Height")) * mm,
            base_offset: num0(ps.get("BaseOffset")) * mm,
            section: text_or(ps.get("Section")),
            material,
            type_name: w.read_pset(id, "Pset_ColumnCommon")?.map(|p| text_or(p.get("Reference"))).unwrap_or_default(),
            on_ground: matches!(ps.get("OnGround"), Some(P::Bool(true))) || is_str(ps.get("OnGround"), "true"),
            ..Column::default()
        };
        c.h = height_of(&levels, &c);
        if ps.get("ShowOn").is_some_and(P::truthy) || ps.get("ShowAs").is_some_and(P::truthy) {
            c.show_on = Some(clean_show_on(p_json(ps.get("ShowOn")).as_ref()));
            c.show_as = Some(clean_show_as(p_json(ps.get("ShowAs")).as_ref()));
        }
        if let Some(t) = types.get(&c.type_name) {
            c.type_show = Some(t.clone());
        }
        out.push(c);
    }
    Ok(out)
}
/// A column type's CadCraft_Column set: its line and its properties by name (property line, value).
pub struct TypeSet {
    pub id: Id,
    pub props: HashMap<String, (Id, P)>,
}
/// `typeSet(w, typeId)`: the COLUMN_PSET of a column type line (a type carries its sets in HasPropertySets), or None
pub fn type_set(w: &mut W<'_>, type_id: Id) -> R<Option<TypeSet>> {
    for h in w.must(type_id)?.a("HasPropertySets").hrefs() {
        let Some(set) = w.line(h)? else { continue };
        if set.a("Name").val_str().as_deref() != Some(COLUMN_PSET) {
            continue;
        }
        let mut props = HashMap::new();
        for p in set.a("HasProperties").hrefs() {
            if let Some(l) = w.line(p)? {
                props.insert(l.a("Name").val().string(), (p, l.a("NominalValue").val()));
            }
        }
        return Ok(Some(TypeSet { id: h, props }));
    }
    Ok(None)
}
/// `columnTypeShows(w)` (MW.711): type name → (showOn, showAs) for the column types that carry a choice
pub fn column_type_shows(w: &mut W<'_>) -> R<HashMap<String, (J, String)>> {
    let mut out = HashMap::new();
    for id in w.ids("IFCCOLUMNTYPE") {
        if let Some(set) = type_set(w, id)? {
            let name = w.must(id)?.a("Name").val();
            let name = if name.truthy() { name.string() } else { String::new() };
            let g = |k: &str| set.props.get(k).and_then(|p| p_json(Some(&p.1)));
            out.insert(name, (clean_show_on(g("ShowOn").as_ref()), clean_show_as(g("ShowAs").as_ref())));
        }
    }
    Ok(out)
}
/// What `setColumnShow` / `setColumnTypeShow` change: showOn and showAs (None = leave).
#[derive(Clone, Debug, Default)]
pub struct ShowChange {
    pub show_on: Option<J>,
    pub show_as: Option<J>,
}
/// `showRows(ch)`
pub fn show_rows(ch: &ShowChange) -> Vec<Row> {
    let mut r = Vec::new();
    if let Some(v) = &ch.show_on {
        r.push(row("ShowOn", "IFCTEXT", P::s(&show_on_text(Some(v)))));
    }
    if let Some(v) = &ch.show_as {
        r.push(row("ShowAs", "IFCLABEL", P::s(&clean_show_as(Some(v)))));
    }
    r
}
/// `setColumnShow(guids, ch)` inside an open writer (MW.711): Show on levels / Drawn there of picked columns ('' = by type); only these two values are written
pub fn set_column_show_in(w: &mut W<'_>, guids: &[String], ch: &ShowChange) -> R<(Option<Id>, Vec<Id>)> {
    let list: Vec<Column> = read_columns(w, None)?.into_iter().filter(|x| x.guid.as_ref().is_some_and(|g| guids.contains(g))).collect();
    if list.is_empty() {
        return Err(key_err("model.err.nowall"));
    }
    for c in &list {
        if let Some(id) = c.id {
            w.upsert_pset(id, COLUMN_PSET, &show_rows(ch))?;
        }
    }
    Ok((list[0].id, list.iter().filter_map(|c| c.id).collect()))
}
/// `setColumnShow` as an op
pub fn set_column_show(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String], ch: &ShowChange) -> R<(Option<Id>, Vec<Id>)> {
    op(w, ctx, |w, _| set_column_show_in(w, guids, ch))
}
/// `setColumnTypeShow(typeName, ch)` inside an open writer (MW.711): the same on a column type
pub fn set_column_type_show_in(w: &mut W<'_>, type_name: &str, ch: &ShowChange) -> R<Id> {
    let mut type_id = None;
    for id in w.ids("IFCCOLUMNTYPE") {
        if w.must(id)?.a("Name").val_str().as_deref() == Some(type_name) {
            type_id = Some(id);
            break;
        }
    }
    let type_id = type_id.ok_or_else(|| key_err("model.err.nowall"))?;
    let set = type_set(w, type_id)?;
    let mut add: Vec<Row> = Vec::new();
    for r in show_rows(ch) {
        match set.as_ref().and_then(|s| s.props.get(&r.0)) {
            Some((pid, _)) => {
                let mut l = w.touch(*pid)?;
                let v = w.t(&r.1, r.2.clone());
                l.set("NominalValue", v);
                w.write(&mut l)?;
            }
            None => add.push(r),
        }
    }
    if !add.is_empty() {
        match &set {
            Some(s) => {
                let mut l = w.touch(s.id)?;
                let mut list = match l.a("HasProperties") {
                    JV::L(v) => v.clone(),
                    _ => Vec::new(),
                };
                list.extend(w.prop_lines(&add)?);
                l.set("HasProperties", JV::L(list));
                w.write(&mut l)?;
            }
            None => {
                let ps = w.pset(COLUMN_PSET, &add)?;
                let mut l = w.touch(type_id)?;
                let mut list = match l.a("HasPropertySets") {
                    JV::L(v) => v.clone(),
                    _ => Vec::new(),
                };
                list.push(JV::H(ps));
                l.set("HasPropertySets", JV::L(list));
                w.write(&mut l)?;
            }
        }
    }
    Ok(type_id)
}
/// `setColumnTypeShow` as an op
pub fn set_column_type_show(w: &mut W<'_>, ctx: &mut Ctx<'_>, type_name: &str, ch: &ShowChange) -> R<Id> {
    op(w, ctx, |w, _| set_column_type_show_in(w, type_name, ch))
}
/// `heightOf(levels, c)`: the height a column has: to its top level (+ offset), else its fixed height
pub fn height_of(levels: &[Level], c: &Column) -> f64 {
    let me = levels.iter().find(|l| c.storey.is_some_and(|s| id_key(s) == id_key(l.id)));
    let top = if c.top_level.is_empty() { None } else { levels.iter().find(|l| l.guid.as_deref() == Some(c.top_level.as_str())) };
    if let (Some(me), Some(top)) = (me, top)
        && top.elevation > me.elevation
    {
        return top.elevation - me.elevation + if c.top_offset.is_nan() { 0.0 } else { c.top_offset };
    }
    if c.height > 0.0 { c.height } else { 3000.0 }
}
fn member_in(c: &Column) -> MemberIn {
    MemberIn {
        shape: c.shape.clone(),
        width: c.width,
        depth: c.depth,
        section: c.section.clone(),
        material: c.material.clone(),
        profile_id: c.profile_id.clone(),
    }
}
/// `writeColumn(w, c)`: a column's placement, shape, quantities and sets (a new one when c.id is None)
pub fn write_column(w: &mut W<'_>, c0: &Column) -> R<Id> {
    let mut c = c0.clone();
    let spec: MemberSpec = member_spec(&member_in(&c), Some(w))?;
    if spec.shape == "steel" {
        c.width = spec.width;
        c.depth = spec.depth;
        c.section = spec.section.clone();
        c.material = "steel".into();
    }
    if spec.shape == "profile" {
        c.width = spec.width;
        c.depth = spec.depth;
        c.material = spec.material.clone();
    }
    if !(c.width >= FLOOR) || (c.shape != "round" && !(c.depth >= FLOOR)) {
        return Err(key_err("model.err.col.size"));
    }
    let levels = read_levels(w)?;
    let h = height_of(&levels, &c);
    let mut base = if c.base_offset.is_finite() { c.base_offset } else { 0.0 };
    if c.on_ground
        && let Some(look) = ground_lookup(w, c.storey)?
        && let Some(gz) = look(c.at[0], c.at[1])
        && gz.is_finite()
    {
        base = crate::js::round(gz * 100.0) / 100.0;
    }
    let len = h - base;
    if !(h >= FLOOR) || !(len >= FLOOR) {
        return Err(key_err("model.err.col.height"));
    }
    let storey = c.storey.ok_or_else(|| JsErr("TypeError: undefined storey".into()))?;
    let st_place = w.must(storey)?.a("ObjectPlacement").href();
    let id = match c.id {
        None => {
            let name = if c.shape == "steel" {
                spec.name.as_str()
            } else if c.shape == "round" {
                "Column, round"
            } else {
                "Column"
            };
            let guid = match c.guid.as_deref().filter(|g| !g.is_empty()) {
                Some(g) => JV::s(g),
                None => w.guid(),
            };
            let oh = w.owner_history();
            let n = w.l(name);
            let lp = w.place_at(st_place, c.at[0], c.at[1], 0.0, c.angle)?;
            let mut args = vec![guid, oh, n, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null];
            if w.v4 {
                args.push(JV::e("COLUMN"));
            }
            let id = w.make("IFCCOLUMN", args)?;
            w.contain(id, storey)?;
            id
        }
        Some(id) => {
            if let Some(lp) = w.must(id)?.a("ObjectPlacement").href() {
                w.move_placement(lp, c.at[0], c.at[1], 0.0, c.angle)?;
            }
            id
        }
    };
    let prof = if c.shape == "steel" || c.shape == "profile" {
        profile_def(w, &spec)?
    } else if c.shape == "round" {
        let p = w.point2(0.0, 0.0)?;
        let a = w.make("IFCAXIS2PLACEMENT2D", vec![JV::H(p), JV::Null])?;
        let r = round6(w.u(c.width / 2.0));
        w.make("IFCCIRCLEPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(a), JV::Num(r)])?
    } else {
        let (hw, hd) = (c.width / 2.0, c.depth / 2.0);
        w.profile(&[[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]], None)?
    };
    let solid = w.extrude(prof, base, len)?;
    let rep = w.rep("body", "Body", "SweptSolid", &[solid])?;
    w.set_shape(id, &[rep])?;
    set_typing_spec(w, id, "IFCCOLUMNTYPE", "COLUMN", &spec.name, Some(&spec), &spec.material, 5.0)?;
    let area = spec.area;
    w.upsert_pset(
        id,
        "Pset_ColumnCommon",
        &[
            row("Reference", "IFCIDENTIFIER", P::s(&spec.name)),
            row("IsExternal", "IFCBOOLEAN", P::Bool(false)),
            row("LoadBearing", "IFCBOOLEAN", P::Bool(true)),
        ],
    )?;
    let q = |n: &str, k: &'static str, v: f64| -> QRow { (n.to_string(), k, v) };
    w.upsert_qto(
        id,
        "Qto_ColumnBaseQuantities",
        &[q("Length", "length", len), q("CrossSectionArea", "area", area), q("NetVolume", "volume", area * len)],
    )?;
    if spec.mass > 0.0 {
        set_weight(w, id, "Qto_ColumnBaseQuantities", spec.mass * len / 1000.0)?;
    }
    let u = |w: &W<'_>, mm: f64| P::Num(round6(w.u(mm)));
    let mut rows: Vec<Row> = Vec::new();
    if let Some(v) = &c.show_on {
        rows.push(row("ShowOn", "IFCTEXT", P::s(&show_on_text(Some(v)))));
    }
    if let Some(v) = &c.show_as {
        rows.push(row("ShowAs", "IFCLABEL", P::s(&clean_show_as(Some(&J::String(v.clone()))))));
    }
    rows.push(row("Shape", "IFCLABEL", P::s(&c.shape)));
    if let Some(p) = &spec.profile {
        rows.push(row("ProfileId", "IFCLABEL", P::s(&spec.profile_id)));
        rows.push(row("ProfileKey", "IFCTEXT", P::s(&profile_key(p))));
    }
    rows.push(row("Width", "IFCLENGTHMEASURE", u(w, c.width)));
    rows.push(row("Depth", "IFCLENGTHMEASURE", u(w, if c.shape == "round" { c.width } else { c.depth })));
    rows.push(row("Angle", "IFCREAL", P::Num(round_d(or0(c.angle), 6))));
    rows.push(row("TopLevel", "IFCLABEL", P::s(&c.top_level)));
    rows.push(row("TopOffset", "IFCLENGTHMEASURE", u(w, or0(c.top_offset))));
    rows.push(row("Height", "IFCLENGTHMEASURE", u(w, if c.height != 0.0 && !c.height.is_nan() { c.height } else { h })));
    rows.push(row("UsedHeight", "IFCLENGTHMEASURE", u(w, h)));
    rows.push(row("BaseOffset", "IFCLENGTHMEASURE", u(w, base)));
    rows.push(row("OnGround", "IFCBOOLEAN", P::Bool(c.on_ground)));
    rows.push(row("Section", "IFCLABEL", P::s(&spec.section)));
    rows.push(row("Material", "IFCLABEL", P::s(&spec.material)));
    w.upsert_pset(id, COLUMN_PSET, &rows)?;
    Ok(id)
}
fn or0(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
/// `remakeColumn(w, c)` (0.12 FX.479): a column made again inside a writer (model-footings.js takes a column's base down to its footing)
pub fn remake_column(w: &mut W<'_>, c: &Column) -> R<Id> {
    write_column(w, c)
}
/// `raiseColumnIn(w, c, dz)` (MW.819): a column moved up or down by dz mm: base and top go together, so its length stays
pub fn raise_column_in(w: &mut W<'_>, c: &Column, dz: f64) -> R<Id> {
    let levels = read_levels(w)?;
    let me = levels.iter().find(|l| c.storey.is_some_and(|s| id_key(s) == id_key(l.id)));
    let top = if c.top_level.is_empty() { None } else { levels.iter().find(|l| l.guid.as_deref() == Some(c.top_level.as_str())) };
    let follows = matches!((me, top), (Some(m), Some(t)) if t.elevation > m.elevation);
    let mut n = c.clone();
    n.base_offset = c.base_offset + dz;
    if follows {
        n.top_offset = or0(c.top_offset) + dz;
    } else {
        n.height = height_of(&levels, c) + dz;
    }
    write_column(w, &n)
}
/// `copyColumn(w, c, dx, dy, guid)`: a copy of a column moved by (dx, dy), inside a writer (D8.3 Copy)
pub fn copy_column(w: &mut W<'_>, c: &Column, dx: f64, dy: f64, guid: Option<&str>) -> R<Id> {
    let mut n = c.clone();
    n.id = None;
    n.guid = guid.map(String::from);
    n.at = [c.at[0] + dx, c.at[1] + dy];
    write_column(w, &n)
}
/// What `placeColumns` gives back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    /// guid → id
    pub made: Vec<(String, Id)>,
}
/// `placeColumns(spec)` inside an open writer: `spec` over the defaults (the guids are handed out fresh, or those in `guids`)
pub fn place_columns_in(w: &mut W<'_>, storey: &str, spec: &ColumnChange, points: &[[f64; 2]], guids: Option<&[String]>) -> R<Placed> {
    let s = Column::default().with(spec);
    let st = w.by_guid(storey)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let mut made = Vec::new();
    let mut out = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let g = match guids.and_then(|g| g.get(i)) {
            Some(g) => g.clone(),
            None => w.guid().val_str().unwrap_or_default(),
        };
        let mut c = s.clone();
        c.id = None;
        c.guid = Some(g.clone());
        c.storey = Some(st);
        c.at = *p;
        let id = write_column(w, &c)?;
        made.push((g, id));
        out.push(id);
    }
    Ok(Placed { id: out.first().copied(), ids: out, made })
}
/// `placeColumns(spec)` as an op
pub fn place_columns(w: &mut W<'_>, ctx: &mut Ctx<'_>, storey: &str, spec: &ColumnChange, points: &[[f64; 2]]) -> R<Placed> {
    op(w, ctx, |w, _| place_columns_in(w, storey, spec, points, None))
}
/// `changeColumn(guid, ch)` inside an open writer: a pinned column does not move or turn, and keeps its heights (MW.315)
pub fn change_column_in(w: &mut W<'_>, guid: &str, c: &ColumnChange) -> R<Id> {
    let cur = read_columns(w, None)?.into_iter().find(|x| x.guid.as_deref() == Some(guid)).ok_or_else(|| key_err("model.err.nowall"))?;
    let cur_id = cur.id.ok_or_else(|| JsErr("TypeError: no id".into()))?;
    if c.at.is_some() || c.angle.is_some_and(f64::is_finite) {
        crate::pin_core::pin_guard(w, cur_id)?;
    }
    let mut props: Vec<&str> = Vec::new();
    if c.base_offset.is_some_and(|b| b.is_finite() && (b - cur.base_offset).abs() > 1e-6) {
        props.push("baseOffset");
    }
    if c.top_level.as_ref().is_some_and(|t| *t != cur.top_level) {
        props.push("topLevel");
    }
    if c.top_offset.is_some_and(|b| b.is_finite() && (b - cur.top_offset).abs() > 1e-6) {
        props.push("topOffset");
    }
    if c.height.is_some_and(|b| b.is_finite() && (b - cur.height).abs() > 1e-6) {
        props.push("height");
    }
    crate::pin_core::pin_guard_props(w, cur_id, &props)?;
    write_column(w, &cur.with(c))
}
/// `changeColumn(guid, ch)` as an op
pub fn change_column(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &ColumnChange) -> R<Id> {
    op(w, ctx, |w, _| change_column_in(w, guid, c))
}
/// `removeColumns(guids)` inside an open writer
pub fn remove_columns_in(w: &mut W<'_>, guids: &[String]) -> R<()> {
    let mut list = Vec::new();
    for g in guids {
        if let Some(id) = w.by_guid(g)? {
            list.push(id);
        }
    }
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(())
}
/// `removeColumns(guids)` as an op
pub fn remove_columns(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    op(w, ctx, |w, _| remove_columns_in(w, guids))
}
/// `syncColumns(w, storey)`: columns whose height no longer matches (or whose drawn profile changed) are made again → how many
pub fn sync_columns(w: &mut W<'_>, _storey: Option<Id>) -> R<usize> {
    let Ok(cols) = read_columns(w, None) else { return Ok(0) };
    let mut n = 0;
    let mut profiles: Option<Vec<crate::arch_profiles::Profile>> = None;
    let mm = w.unit_mm;
    for c in &cols {
        let Some(id) = c.id else { continue };
        let ps = w.read_pset(id, COLUMN_PSET)?;
        let used = ps.as_ref().and_then(|p| p.get("UsedHeight")).map_or(f64::NAN, P::number) * mm;
        let mut changed = false;
        if c.shape == "profile" {
            if profiles.is_none() {
                profiles = Some(member_profiles(w)?);
            }
            let p = profiles.as_ref().and_then(|l| l.iter().find(|x| x.id == c.profile_id));
            let key = text_or(ps.as_ref().and_then(|p| p.get("ProfileKey")));
            changed = p.is_some_and(|p| profile_key(p) != key);
        }
        if changed || (used - c.h).abs() > 0.5 {
            write_column(w, c)?;
            n += 1;
        }
    }
    let _ = level_above;
    Ok(n)
}
/// `rebuildColumnsOnGround(w)` (MW.516): columns flagged OnGround are made again on the ground as it is now → how many
pub fn rebuild_columns_on_ground(w: &mut W<'_>) -> R<usize> {
    let Ok(cols) = read_columns(w, None) else { return Ok(0) };
    let mut n = 0;
    for c in cols.iter().filter(|c| c.on_ground) {
        write_column(w, c)?;
        n += 1;
    }
    Ok(n)
}
