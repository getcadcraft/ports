//! load-bearing.js (MW.314): the Load-bearing tick on walls, floors, slabs, columns and beams, a default on a type, the Structure switch of a view
//! (Off, Fade others, Hide others), and what carries load. The tick is the standard common property (Pset_WallCommon.LoadBearing and its
//! siblings); a type default (project set CadCraft_LoadBearing, one row per class and type) is followed by the elements of the type until the
//! element is changed by hand (`Own`). The writers (`setLoadBearing`, `setTypeDefault`, `setStructureMode`) are the bodies the caller wraps in its own change.

use serde_json::{Map, Value as J};
use std::collections::{HashMap, HashSet};

use crate::api::{JsErr, R};
use crate::draw::walls::WALL_PSET;
use crate::draw::writer::{W, row};
use crate::wapi::P;
use cc_io_ifc::model::Id;

pub const LB_PSET: &str = "CadCraft_LoadBearing";
pub const VIEWSTRUCT_PSET: &str = "CadCraft_ViewStructure";
pub const STRUCTURE_MODES: [&str; 3] = ["off", "fade", "hide"];
pub const FADE_GREY: &str = "#c9cdd2";
pub const LB_KINDS: [&str; 4] = ["wall", "floor", "column", "beam"];
/// Class → (kind, standard set). Floors are slabs in the file.
const CLASSES: [(&str, &str, &str); 8] = [
    ("IFCWALL", "wall", "Pset_WallCommon"),
    ("IFCWALLSTANDARDCASE", "wall", "Pset_WallCommon"),
    ("IFCSLAB", "floor", "Pset_SlabCommon"),
    ("IFCSLABSTANDARDCASE", "floor", "Pset_SlabCommon"),
    ("IFCCOLUMN", "column", "Pset_ColumnCommon"),
    ("IFCCOLUMNSTANDARDCASE", "column", "Pset_ColumnCommon"),
    ("IFCBEAM", "beam", "Pset_BeamCommon"),
    ("IFCBEAMSTANDARDCASE", "beam", "Pset_BeamCommon"),
];
fn class_entry(cls: &str) -> Option<(&'static str, &'static str)> {
    CLASSES.iter().find(|c| c.0 == cls).map(|c| (c.1, c.2))
}
/// `typeProp(kind, typeKey)`
pub fn type_prop(kind: &str, type_key: &str) -> String {
    format!("{kind}:{type_key}")
}
/// `classOfId(w, id)`
pub fn class_of_id(w: &W<'_>, id: Id) -> String {
    w.line(id).ok().flatten().map(|l| l.class.to_ascii_uppercase()).unwrap_or_default()
}
fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `typeKeyOf(w, id, kind)`: a wall's type key, else its object type text; '' when it has none
pub fn type_key_of(w: &mut W<'_>, id: Id, kind: &str) -> R<String> {
    if kind == "wall"
        && let Some(ps) = w.read_pset(id, WALL_PSET)?
        && let Some(k) = ps.get("TypeKey").filter(|k| k.truthy())
    {
        return Ok(k.string());
    }
    Ok(w.line(id).ok().flatten().and_then(|l| l.a("ObjectType").val_str()).unwrap_or_default())
}
/// `typeDefaults(w)`: 'kind:typeKey' → the tick, in the file's order
pub fn type_defaults(w: &mut W<'_>) -> R<Vec<(String, bool)>> {
    let Some(pj) = project(w) else { return Ok(Vec::new()) };
    let rows = w.read_pset_rows(pj, LB_PSET)?.unwrap_or_default();
    Ok(rows.into_iter().filter_map(|(k, v)| if let P::Bool(b) = v { k.contains(':').then_some((k, b)) } else { None }).collect())
}
fn default_of(defaults: &[(String, bool)], name: &str) -> Option<bool> {
    defaults.iter().rev().find(|(k, _)| k == name).map(|(_, v)| *v)
}
/// What `loadBearingOf` answers: the tick (None = "not set") and where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadBearing {
    pub value: Option<bool>,
    /// 'own' | 'type' | 'file' | 'unset'
    pub source: &'static str,
    pub type_key: String,
    pub kind: &'static str,
}
impl LoadBearing {
    pub fn to_json(&self) -> J {
        serde_json::json!({"value": self.value, "source": self.source, "typeKey": self.type_key, "kind": self.kind})
    }
}
fn read_one(w: &mut W<'_>, id: Id, defaults: &[(String, bool)]) -> R<Option<LoadBearing>> {
    let cls = class_of_id(w, id);
    let Some((kind, std_set)) = class_entry(&cls) else { return Ok(None) };
    let std = w.read_pset(id, std_set)?;
    let type_key = type_key_of(w, id, kind)?;
    let own = matches!(w.read_pset(id, LB_PSET)?.and_then(|p| p.get("Own").cloned()), Some(P::Bool(true)));
    let def = if type_key.is_empty() { None } else { default_of(defaults, &type_prop(kind, &type_key)) };
    let has = match std.as_ref().and_then(|p| p.get("LoadBearing")) {
        Some(P::Bool(b)) => Some(*b),
        _ => None,
    };
    if let Some(d) = def
        && !(own && has.is_some())
    {
        return Ok(Some(LoadBearing { value: Some(d), source: "type", type_key, kind }));
    }
    let Some(v) = has else { return Ok(Some(LoadBearing { value: None, source: "unset", type_key, kind })) };
    Ok(Some(LoadBearing { value: Some(v), source: if own { "own" } else { "file" }, type_key, kind }))
}
/// `loadBearingOf(w, id)`: None when the class has no such tick
pub fn load_bearing_of(w: &mut W<'_>, id: Id) -> R<Option<LoadBearing>> {
    let d = type_defaults(w)?;
    read_one(w, id, &d)
}
fn write_value(w: &mut W<'_>, id: Id, std_set: &str, value: bool) -> R<()> {
    w.upsert_pset(id, std_set, &[row("LoadBearing", "IFCBOOLEAN", P::Bool(value))])?;
    Ok(())
}
/// `writeLoadBearingIn(w, id, value)`: one element's value written by the rules of `setLoadBearing` → true when the element has a Load-bearing
pub fn write_load_bearing_in(w: &mut W<'_>, id: Id, value: Option<bool>) -> R<bool> {
    let cls = class_of_id(w, id);
    let Some((kind, std_set)) = class_entry(&cls) else { return Ok(false) };
    let defaults = type_defaults(w)?;
    let tk = type_key_of(w, id, kind)?;
    let def = if tk.is_empty() { None } else { default_of(&defaults, &type_prop(kind, &tk)) };
    match value {
        None => {
            // back to the type's default (no default: the maker's value stays)
            if let Some(d) = def {
                write_value(w, id, std_set, d)?;
                w.upsert_pset(id, LB_PSET, &[row("Own", "IFCBOOLEAN", P::Bool(false))])?;
            }
        }
        Some(v) => {
            write_value(w, id, std_set, v)?;
            // the element's own value is kept only when it differs from the type's default
            w.upsert_pset(id, LB_PSET, &[row("Own", "IFCBOOLEAN", P::Bool(def.is_none() || def != Some(v)))])?;
        }
    }
    Ok(true)
}
/// The body of `setLoadBearing(guids, value)` → the ids done
pub fn set_load_bearing_in(w: &mut W<'_>, guids: &[String], value: Option<bool>) -> R<Vec<Id>> {
    let mut done = Vec::new();
    for g in guids {
        if let Some(id) = w.by_guid(g)?
            && write_load_bearing_in(w, id, value)?
        {
            done.push(id);
        }
    }
    Ok(done)
}
/// The body of `setTypeDefault(kind, typeKey, value)` → (the project's id, the ids that took the default)
pub fn set_type_default_in(w: &mut W<'_>, kind: &str, type_key: &str, value: Option<bool>) -> R<(Option<Id>, Vec<Id>)> {
    if !LB_KINDS.contains(&kind) || type_key.is_empty() {
        return Err(JsErr("model.err.nolbtype".to_string()));
    }
    let pj = project(w);
    let name = type_prop(kind, type_key);
    let Some(pjid) = pj else { return Err(JsErr("TypeError: undefined".into())) };
    let Some(v) = value else {
        clear_type_default(w, pjid, &name)?;
        return Ok((pj, Vec::new()));
    };
    w.upsert_pset(pjid, LB_PSET, &[row(&name, "IFCBOOLEAN", P::Bool(v))])?;
    let mut moved = Vec::new();
    for (cls, k, std_set) in CLASSES {
        if k != kind {
            continue;
        }
        for id in w.ids(cls) {
            if type_key_of(w, id, kind)? != type_key {
                continue;
            }
            let own = matches!(w.read_pset(id, LB_PSET)?.and_then(|p| p.get("Own").cloned()), Some(P::Bool(true)));
            if own {
                continue; // changed by hand: keeps its own value
            }
            write_value(w, id, std_set, v)?;
            moved.push(id);
        }
    }
    Ok((pj, moved))
}
/// `clearTypeDefault(w, pj, name)`: a default taken away: the row goes (the elements keep the standard value they carry)
fn clear_type_default(w: &mut W<'_>, pj: Id, name: &str) -> R<()> {
    let Some((def, _, line)) = w.def_named(pj, LB_PSET)? else { return Ok(()) };
    let mut keep = Vec::new();
    for h in line.a("HasProperties").hrefs() {
        if let Some(p) = w.line(h)?
            && p.a("Name").truthy()
            && p.a("Name").val_str().as_deref() != Some(name)
        {
            keep.push(W::h(h));
        }
    }
    let mut ps = w.touch(def)?;
    ps.set("HasProperties", crate::wapi::JV::L(keep));
    w.write(&mut ps)
}
/// `hostWallOf(w, id)`: the wall that holds a door, window or opening (None: it counts as others)
pub fn host_wall_of(w: &mut W<'_>, id: Id) -> Option<Id> {
    let fills = w.ids("IFCRELFILLSELEMENT");
    let voids = w.ids("IFCRELVOIDSELEMENT");
    for rid in &fills {
        let Some(r) = w.line(*rid).ok().flatten() else { continue };
        if r.a("RelatedBuildingElement").href() != Some(id) {
            continue;
        }
        let op0 = r.a("RelatingOpeningElement").href();
        for vid in &voids {
            if let Some(v) = w.line(*vid).ok().flatten()
                && v.a("RelatedOpeningElement").href() == op0
            {
                return v.a("RelatingBuildingElement").href();
            }
        }
    }
    for vid in &voids {
        if let Some(v) = w.line(*vid).ok().flatten()
            && v.a("RelatedOpeningElement").href() == Some(id)
        {
            return v.a("RelatingBuildingElement").href();
        }
    }
    None
}
/// `structureSet(w)`: GlobalIds of what carries load now; a door, window or opening follows the wall that holds it
pub fn structure_set(w: &mut W<'_>) -> R<HashSet<String>> {
    let defaults = type_defaults(w)?;
    let mut out = HashSet::new();
    let mut yes: HashSet<u64> = HashSet::new();
    for (cls, _, _) in CLASSES {
        for id in w.ids(cls) {
            if read_one(w, id, &defaults)?.is_some_and(|r| r.value == Some(true)) {
                yes.insert(cc_io_ifc::model::id_key(id));
                if let Some(g) = w.guid_of(id)?.filter(|g| !g.is_empty()) {
                    out.insert(g);
                }
            }
        }
    }
    for cls in ["IFCDOOR", "IFCWINDOW", "IFCOPENINGELEMENT"] {
        for id in w.ids(cls) {
            if let Some(host) = host_wall_of(w, id)
                && yes.contains(&cc_io_ifc::model::id_key(host))
                && let Some(g) = w.guid_of(id)?.filter(|g| !g.is_empty())
            {
                out.insert(g);
            }
        }
    }
    Ok(out)
}
/// `structureMode(w, key)`: 'off' | 'fade' | 'hide' kept in the file per view key
pub fn structure_mode(w: &mut W<'_>, key: &str) -> R<&'static str> {
    let Some(pj) = project(w) else { return Err(JsErr("TypeError: undefined".into())) };
    let v = w.read_pset(pj, VIEWSTRUCT_PSET)?.and_then(|p| p.get(key).cloned());
    Ok(match v {
        Some(P::Str(s)) => STRUCTURE_MODES.iter().find(|m| **m == s.lossy()).copied().unwrap_or("off"),
        _ => "off",
    })
}
/// The body of `setStructureMode(key, mode)` → the project's id
pub fn set_structure_mode_in(w: &mut W<'_>, key: &str, mode: &str) -> R<Option<Id>> {
    if key.is_empty() || !STRUCTURE_MODES.contains(&mode) {
        return Err(JsErr("model.err.pens.view".to_string()));
    }
    let pj = project(w);
    let Some(pjid) = pj else { return Err(JsErr("TypeError: undefined".into())) };
    w.upsert_pset(pjid, VIEWSTRUCT_PSET, &[row(key, "IFCLABEL", P::s(mode))])?;
    Ok(pj)
}
/// `classifyStructure(items, set)`: which of these (each { guid }) carry load → (structure, others)
pub fn classify_structure(items: &[String], set: Option<&HashSet<String>>) -> (Vec<String>, Vec<String>) {
    let mut out = (Vec::new(), Vec::new());
    for g in items {
        if set.is_some_and(|s| s.contains(g)) {
            out.0.push(g.clone());
        } else {
            out.1.push(g.clone());
        }
    }
    out
}
/// `structureKeys(w, keyBase)`: element keys (keyBase + line number) and GlobalIds of what carries load
pub fn structure_keys(w: &mut W<'_>, key_base: f64) -> R<HashSet<StructKey>> {
    let set = structure_set(w)?;
    let mut out: HashSet<StructKey> = set.iter().cloned().map(StructKey::Text).collect();
    for g in &set {
        if let Some(id) = w.by_guid(g)? {
            out.insert(StructKey::num(key_base + id));
        }
    }
    Ok(out)
}
/// `loadBearingWord(w, id, defaults)`: Yes / No for the Color by property field and the schedule column (None = "not set")
pub fn load_bearing_word(w: &mut W<'_>, id: Id, defaults: &[(String, bool)]) -> R<Option<&'static str>> {
    Ok(match read_one(w, id, defaults)?.and_then(|r| r.value) {
        None => None,
        Some(true) => Some("Yes"),
        Some(false) => Some("No"),
    })
}
/// `loadBearingValues(w)`: every element with a Load-bearing: id → 'Yes' | 'No'
pub fn load_bearing_values(w: &mut W<'_>) -> R<Vec<(Id, &'static str)>> {
    let defaults = type_defaults(w)?;
    let mut out = Vec::new();
    for (cls, _, _) in CLASSES {
        for id in w.ids(cls) {
            if let Some(v) = load_bearing_word(w, id, &defaults)? {
                out.push((id, v));
            }
        }
    }
    Ok(out)
}
/// One row of `loadBearingDiffers`
#[derive(Clone, Debug, PartialEq)]
pub struct Differs {
    pub id: Id,
    pub guid: Option<String>,
    pub kind: &'static str,
    pub type_key: String,
    pub value: bool,
    pub type_value: bool,
}
/// `loadBearingDiffers(w)`: elements of a type that has a default, whose own tick is the other way
pub fn load_bearing_differs(w: &mut W<'_>) -> R<Vec<Differs>> {
    let defaults = type_defaults(w)?;
    let mut out = Vec::new();
    for (cls, _, _) in CLASSES {
        for id in w.ids(cls) {
            let Some(r) = read_one(w, id, &defaults)? else { continue };
            if r.source != "own" || r.type_key.is_empty() {
                continue;
            }
            let def = default_of(&defaults, &type_prop(r.kind, &r.type_key));
            if let (Some(d), Some(v)) = (def, r.value)
                && d != v
            {
                out.push(Differs { id, guid: w.guid_of(id)?, kind: r.kind, type_key: r.type_key, value: v, type_value: d });
            }
        }
    }
    Ok(out)
}

/// An element key as a JavaScript `Set` holds it: a GlobalId (text) or a line number plus a base (a number; the Set tells the two apart)
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StructKey {
    Text(String),
    Num(u64),
}
impl StructKey {
    pub fn num(n: f64) -> StructKey {
        StructKey::Num(if n == 0.0 { 0 } else { n.to_bits() })
    }
    fn of(v: &J) -> Option<StructKey> {
        match v {
            J::String(s) => Some(StructKey::Text(s.clone())),
            J::Number(n) => n.as_f64().map(StructKey::num),
            _ => None,
        }
    }
}
fn is_hidden_only(mode: &str) -> bool {
    mode == "hide"
}
fn has_key(set: &HashSet<StructKey>, x: &J, field: &str) -> bool {
    x.get(field).and_then(StructKey::of).is_some_and(|k| set.contains(&k))
}
fn keep(set: &HashSet<StructKey>, x: &J) -> bool {
    !x.is_null() && (has_key(set, x, "guid") || has_key(set, x, "key"))
}
fn pick(x: &J, fields: &[&str]) -> J {
    let mut o = Map::new();
    for f in fields {
        if let Some(v) = x.get(*f) {
            o.insert((*f).to_string(), v.clone());
        }
    }
    J::Object(o)
}
fn with(x: &J, k: &str, v: J) -> J {
    let mut o = x.as_object().cloned().unwrap_or_default();
    o.insert(k.to_string(), v);
    J::Object(o)
}
fn list<'a>(scene: &'a J, k: &str) -> &'a [J] {
    scene.get(k).and_then(J::as_array).map(Vec::as_slice).unwrap_or_default()
}
/// `applyStructure(scene, mode, set)`: the plan scene for a view with the switch on: what carries load keeps its drawing; the rest is drawn
/// thin grey with no fill (fade) or left out (hide). 'off' returns the scene itself. `set` holds GlobalIds and element keys as text.
pub fn apply_structure(scene: &J, mode: &str, set: Option<&HashSet<StructKey>>) -> J {
    let Some(set) = set else { return scene.clone() };
    if scene.is_null() || !matches!(mode, "fade" | "hide") {
        return scene.clone();
    }
    let hide = is_hidden_only(mode);
    let mut out = scene.as_object().cloned().unwrap_or_default();
    out.insert("structure".into(), J::from(mode));
    let walls = list(scene, "walls");
    let faded = |w: &J| {
        let mut o = pick(w, &["key", "guid", "poly", "pieces"]);
        o["faded"] = J::Bool(true);
        o
    };
    out.insert(
        "walls".into(),
        J::Array(walls.iter().filter(|w| keep(set, w) || !hide).map(|w| if keep(set, w) { w.clone() } else { faded(w) }).collect()),
    );
    out.insert(
        "through".into(),
        J::Array(
            list(scene, "through")
                .iter()
                .filter(|w| keep(set, w) || !hide)
                .map(|w| if keep(set, w) { w.clone() } else { with(w, "faded", J::Bool(true)) })
                .collect(),
        ),
    );
    let wall_keys: HashSet<StructKey> =
        walls.iter().filter(|w| keep(set, w)).filter_map(|w| w.get("key").and_then(StructKey::of)).collect();
    let cut_keep = |c: &J| keep(set, c) || c.get("key").and_then(StructKey::of).is_some_and(|k| wall_keys.contains(&k));
    out.insert(
        "cut".into(),
        J::Array(
            list(scene, "cut")
                .iter()
                .filter(|c| cut_keep(c) || !hide)
                .map(|c| {
                    if cut_keep(c) {
                        c.clone()
                    } else {
                        let mut o = pick(c, &["key", "segs"]);
                        o["faded"] = J::Bool(true);
                        o
                    }
                })
                .collect(),
        ),
    );
    let sym_keep = |s: &J| {
        keep(set, s)
            || s.get("wall").and_then(StructKey::of).is_some_and(|k| wall_keys.contains(&k))
            || crate::jsv::truthy(s.get("mark"))
            || crate::jsv::truthy(s.get("callout"))
    };
    out.insert(
        "symbols".into(),
        J::Array(
            list(scene, "symbols")
                .iter()
                .filter(|s| sym_keep(s) || !hide)
                .map(|s| {
                    if sym_keep(s) {
                        s.clone()
                    } else {
                        let mut o = pick(s, &["key", "guid", "lines", "arcs"]);
                        o["thin"] = J::Bool(true);
                        for f in ["dashed", "poly", "box"] {
                            if let Some(v) = s.get(f) {
                                o[f] = v.clone();
                            }
                        }
                        if crate::jsv::truthy(s.get("solid")) {
                            o["solid"] = J::Array(Vec::new());
                        } else if let Some(v) = s.get("solid") {
                            o["solid"] = v.clone();
                        }
                        o["faded"] = J::Bool(true);
                        o
                    }
                })
                .collect(),
        ),
    );
    out.insert("below".into(), if hide { J::Array(Vec::new()) } else { scene.get("below").cloned().unwrap_or(J::Array(Vec::new())) });
    out.insert("above".into(), if hide { J::Array(Vec::new()) } else { scene.get("above").cloned().unwrap_or(J::Array(Vec::new())) });
    if hide && out.get("walls").and_then(J::as_array).is_some_and(Vec::is_empty) {
        out.insert("wallEdges".into(), J::Null);
    }
    J::Object(out)
}
/// `applyStructureView(view, mode, keys)`: a section or elevation drawing with the Structure switch on (`keys` as text: keys and GlobalIds)
pub fn apply_structure_view(view: &J, mode: &str, keys: Option<&HashSet<StructKey>>) -> J {
    let Some(keys) = keys else { return view.clone() };
    if view.is_null() || !matches!(mode, "fade" | "hide") || (view.get("lines").is_none() && view.get("cuts").is_none()) {
        return view.clone();
    }
    let keep_k = |k: Option<&J>| match k {
        None | Some(J::Null) => true,
        Some(x) => StructKey::of(x).is_some_and(|k| keys.contains(&k)),
    };
    let mut out = view.as_object().cloned().unwrap_or_default();
    out.insert("structure".into(), J::from(mode));
    let lines = list(view, "lines");
    let cuts = list(view, "cuts");
    out.insert("lines".into(), J::Array(lines.iter().filter(|l| keep_k(l.get(4))).cloned().collect()));
    out.insert("cuts".into(), J::Array(cuts.iter().filter(|c| keep_k(c.get("key"))).cloned().collect()));
    if let Some(f) = view.get("faces").and_then(J::as_array) {
        out.insert("faces".into(), J::Array(f.iter().filter(|x| keep_k(x.get("key"))).cloned().collect()));
    }
    if mode == "fade" {
        out.insert("fadedLines".into(), J::Array(lines.iter().filter(|l| !keep_k(l.get(4))).cloned().collect()));
        out.insert(
            "fadedCuts".into(),
            J::Array(
                cuts.iter()
                    .filter(|c| !keep_k(c.get("key")))
                    .map(|c| {
                        let mut o = Map::new();
                        o.insert("key".into(), c.get("key").cloned().unwrap_or(J::Null));
                        if let Some(l) = c.get("loops") {
                            o.insert("loops".into(), l.clone());
                        }
                        o.insert("faded".into(), J::Bool(true));
                        J::Object(o)
                    })
                    .collect(),
            ),
        );
    } else {
        out.insert("fadedLines".into(), J::Array(Vec::new()));
        out.insert("fadedCuts".into(), J::Array(Vec::new()));
    }
    J::Object(out)
}
/// Rows of the type defaults as the oracle shows them
pub fn defaults_map(d: &[(String, bool)]) -> HashMap<String, bool> {
    d.iter().cloned().collect()
}
