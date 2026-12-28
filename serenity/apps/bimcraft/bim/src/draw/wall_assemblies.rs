//! wall-assemblies.js — the project's layered types (wall, floor, roof, ceiling): validate one recipe, read the records of a
//! file, write one back (an IfcWallType / IfcSlabType / IfcCoveringType with its layer set and its `CadCraft_*Type` set).
//! With the small modules it stands on, ported whole where they are pure data: record-contract.js (the versioned record
//! errors), project-materials.js (the project's material library and the layers written from it), the through-show.js
//! cleaners (`cleanShowOn`, `cleanShowAs`, `showOnText`), `lod.js` `isLod`, roof-eaves.js `cleanEaves`, res-gutters-set.js
//! `cleanGutters` / `typeGutters` and quantities/typedata.js `cleanTypeData`.
//!
//! Records are plain JSON values (as the JS objects are); a failure is an [`AsmErr`] (the message the JS `Error` carries and
//! its `recordIssue`). Words are the JS catalog keys (`contract.*`, `wall.err.*`).

use std::collections::HashMap;

use cc_io_ifc::model::Id;
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::tr::t0;
use crate::draw::writer::{Row, W, row};
use crate::hatch_patterns::{PatLine, is_pat_name, read_patterns, swatch_svg};
use crate::js::len16;
use crate::libitem::js_stringify;
use crate::wapi::{JV, P};

pub const ASSEMBLY_PSET: &str = "CadCraft_WallType";
pub const MATERIAL_PSET: &str = "CadCraft_MaterialLibrary";
pub const LOD_PROPERTY: &str = "LOD";
pub const LOD_SCALE: [i64; 6] = [100, 200, 300, 350, 400, 500];
pub const SHOW_AS: [&str; 3] = ["lighter", "cut", "outline"];
pub const LAYER_FUNCTIONS: [&str; 5] = ["finish", "substrate", "structure", "insulation", "membrane"];
pub const FILLS: [&str; 4] = ["none", "solid", "diagonal", "crosshatch"];
pub const VENTILATION: [&str; 3] = ["unspecified", "unventilated", "ventilated"];

/// One kind of layered type (`ASSEMBLY_KINDS[kind]`).
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub name: &'static str,
    pub prefix: &'static str,
    pub cls: &'static str,
    pub pset: &'static str,
    pub predefined: &'static str,
}

pub const ASSEMBLY_KINDS: [Kind; 4] = [
    Kind { name: "wall", prefix: "wall-", cls: "IFCWALLTYPE", pset: ASSEMBLY_PSET, predefined: "STANDARD" },
    Kind { name: "floor", prefix: "floor-", cls: "IFCSLABTYPE", pset: "CadCraft_FloorType", predefined: "FLOOR" },
    Kind { name: "roof", prefix: "roof-", cls: "IFCSLABTYPE", pset: "CadCraft_RoofType", predefined: "ROOF" },
    Kind { name: "ceiling", prefix: "ceiling-", cls: "IFCCOVERINGTYPE", pset: "CadCraft_CeilingType", predefined: "CEILING" },
];

/// `ASSEMBLY_KINDS[kind]`
pub fn kind_of(name: &str) -> Option<&'static Kind> {
    ASSEMBLY_KINDS.iter().find(|k| k.name == name)
}

/// What the JS throws: its message, and the `recordIssue` of a record error.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmErr {
    pub message: String,
    pub issue: Option<String>,
}

impl From<AsmErr> for JsErr {
    fn from(e: AsmErr) -> JsErr {
        JsErr(e.message)
    }
}
impl From<JsErr> for AsmErr {
    fn from(e: JsErr) -> AsmErr {
        AsmErr { message: e.0, issue: None }
    }
}

type A<T> = Result<T, AsmErr>;

fn fail<T>(key: &str) -> A<T> {
    Err(AsmErr { message: t0(key), issue: None })
}

// ------------------------------------------------------------------------------------------------ JS value helpers

/// A JSON value as the JS value it was (an object is `Obj`).
pub(crate) fn vp(v: &J) -> P {
    match v {
        J::Null => P::Null,
        J::Bool(b) => P::Bool(*b),
        J::Number(n) => P::Num(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => P::s(s),
        J::Array(a) => P::Arr(a.iter().map(vp).collect()),
        J::Object(_) => P::Obj,
    }
}
/// `String(v)` (`None` = undefined)
fn js_str(v: Option<&J>) -> String {
    v.map_or_else(|| "undefined".to_string(), |v| vp(v).string())
}
/// `String(v ?? '')`
fn str0(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => String::new(),
        Some(v) => vp(v).string(),
    }
}
/// `String(v || '')`
fn str_or(v: Option<&J>) -> String {
    match v {
        Some(v) if truthy(v) => vp(v).string(),
        _ => String::new(),
    }
}
fn truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        J::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn is_null(v: Option<&J>) -> bool {
    matches!(v, None | Some(J::Null))
}
/// `Number(v)`
fn num_of(v: Option<&J>) -> f64 {
    match v {
        None => f64::NAN,
        Some(v) => vp(v).number(),
    }
}
/// `typeof v === 'number' && Number.isFinite(v)` → the number
fn finite(v: Option<&J>) -> Option<f64> {
    v.and_then(J::as_f64).filter(|x| x.is_finite())
}
fn get<'a>(o: &'a J, k: &str) -> Option<&'a J> {
    o.as_object().and_then(|m| m.get(k))
}
/// `o[k]` of a value that may be null (a TypeError in the JS)
fn get_checked<'a>(o: &'a J, k: &str) -> A<Option<&'a J>> {
    match o {
        J::Null => Err(AsmErr { message: format!("Cannot read properties of null (reading '{k}')"), issue: None }),
        _ => Ok(get(o, k)),
    }
}
fn is_integer(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}
fn js_num(x: f64) -> J {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9e15 { J::from(x as i64) } else { crate::js::jn(x) }
}
fn r3(x: f64) -> f64 {
    crate::js::round(x * 1000.0) / 1000.0
}

// ------------------------------------------------------------------------------------------------ record-contract.js

/// `recordError(kind, reason)`: the message and the `recordIssue`.
pub fn record_error(kind: &str, reason: &str) -> AsmErr {
    AsmErr {
        message: format!("{}: {} {}", t0(&format!("contract.{kind}")), t0(&format!("contract.{reason}")), t0("contract.recovery")),
        issue: Some(reason.to_string()),
    }
}

/// `checkRecordVersion(value, kind, legacy)`: only absence means legacy; an explicit other version is refused.
pub fn check_record_version(value: &J, kind: &str, legacy: bool) -> A<()> {
    let J::Object(o) = value else { return Err(record_error(kind, "corrupt")) };
    let v = o.get("version");
    if v.and_then(J::as_f64) == Some(1.0) && matches!(v, Some(J::Number(_))) || (legacy && !o.contains_key("version")) {
        return Ok(());
    }
    if kind == "assembly" && matches!(v, Some(J::Number(_))) && v.and_then(J::as_f64) == Some(2.0) {
        return Ok(());
    }
    Err(record_error(kind, "unsupported"))
}

/// `parseRecord(raw, kind, legacy)`
pub fn parse_record(raw: &P, kind: &str, legacy: bool) -> A<J> {
    let Ok(value) = serde_json::from_str::<J>(&raw.string()) else { return Err(record_error(kind, "corrupt")) };
    check_record_version(&value, kind, legacy)?;
    Ok(value)
}

/// `recordProperties(w, pset, kind)`: one value per name; a repeated or unreadable name is corrupt.
pub fn record_properties(w: &W<'_>, pset: &crate::wapi::Line, kind: &str) -> A<HashMap<String, P>> {
    let mut props = HashMap::new();
    for h in pset.a("HasProperties").hrefs() {
        let p = w.line(h)?;
        let name = p.as_ref().map(|l| l.a("Name").val());
        let Some(name) = name.and_then(|n| n.as_str().map(|s| s.into_owned())) else { return Err(record_error(kind, "corrupt")) };
        if props.contains_key(&name) {
            return Err(record_error(kind, "corrupt"));
        }
        props.insert(name, p.map(|l| l.a("NominalValue").val()).unwrap_or(P::Undef));
    }
    Ok(props)
}

/// `readRecordPset(w, id, name, kind)`: the properties of the one set `name` of the element (None: no such set).
pub fn read_record_pset(w: &mut W<'_>, id: Id, name: &str, kind: &str) -> A<Option<HashMap<String, P>>> {
    let mut sets = Vec::new();
    for (d, _) in w.defs(id)? {
        if let Some(l) = w.line(d)?
            && l.a("Name").val_str().as_deref() == Some(name)
        {
            sets.push(l);
        }
    }
    if sets.len() > 1 {
        return Err(record_error(kind, "corrupt"));
    }
    match sets.first() {
        Some(s) => Ok(Some(record_properties(w, s, kind)?)),
        None => Ok(None),
    }
}

// ------------------------------------------------------------------------------------------------ small cleaners

/// walls/lod.js `isLod(v)`
pub fn is_lod(v: &J) -> bool {
    v.as_f64().is_some_and(|x| matches!(v, J::Number(_)) && LOD_SCALE.iter().any(|&l| l as f64 == x))
}

fn is_guid_list(s: &str) -> bool {
    !s.is_empty() && s.split(',').all(|g| g.chars().count() == 22 && g.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$'))
}

/// through-show.js `cleanShowOn(v)`: 'home' | 'all' | [guid…] | '' (by type).
pub fn clean_show_on(v: Option<&J>) -> J {
    if let Some(J::Array(a)) = v {
        let mut l: Vec<String> = Vec::new();
        for x in a {
            let s = vp(x).string();
            if !s.is_empty() && !l.contains(&s) {
                l.push(s);
            }
        }
        return if l.is_empty() { J::from("home") } else { J::Array(l.into_iter().map(J::from).collect()) };
    }
    let s = str0(v);
    let s = crate::js::trim(&s);
    if s == "home" || s == "all" {
        return J::from(s);
    }
    if is_guid_list(s) { J::Array(s.split(',').map(J::from).collect()) } else { J::from("") }
}
/// through-show.js `cleanShowAs(v)`
pub fn clean_show_as(v: Option<&J>) -> String {
    let s = str0(v);
    if SHOW_AS.contains(&s.as_str()) { s } else { String::new() }
}
/// through-show.js `showOnText(v)`: the stored text ('' for by type).
pub fn show_on_text(v: Option<&J>) -> String {
    match clean_show_on(v) {
        J::Array(a) => a.iter().filter_map(J::as_str).collect::<Vec<_>>().join(","),
        J::String(s) => s,
        _ => String::new(),
    }
}

/// roof-eaves.js `cleanEaves(raw)` → the block or null.
pub fn clean_eaves(raw: Option<&J>) -> Option<J> {
    let raw = raw?;
    let o = raw.as_object()?;
    let mut out = Map::new();
    for (k, hi) in [("overhang", 10000.0), ("rake", 10000.0), ("fasciaHeight", 2000.0)] {
        if let Some(v) = finite(o.get(k))
            && (0.0..=hi).contains(&v)
            && matches!(o.get(k), Some(J::Number(_)))
        {
            out.insert(k.to_string(), crate::js::jn(r3(v)));
        }
    }
    if let Some(J::Bool(b)) = o.get("soffit") {
        out.insert("soffit".into(), J::Bool(*b));
    }
    if out.is_empty() { None } else { Some(J::Object(out)) }
}

/// res-gutters-set.js `cleanGutters(raw)`: the setting, or None (off or unreadable).
pub fn clean_gutters(raw: Option<&J>) -> Option<J> {
    let parsed;
    let s = match raw {
        Some(J::String(t)) => {
            parsed = serde_json::from_str::<J>(t).ok()?;
            &parsed
        }
        Some(v) => v,
        None => return None,
    };
    let empty = Map::new();
    let o = match s {
        J::Object(m) => m,
        J::Array(_) => &empty,
        _ => return None,
    };
    if matches!(o.get("on"), Some(J::Bool(false))) {
        return None;
    }
    let num = |v: Option<&J>, lo: f64, hi: f64, d: f64| -> f64 {
        let x = num_of(v);
        if x.is_finite() && !matches!(v, Some(J::String(t)) if t.is_empty()) && !is_null(v) && x >= lo && x <= hi { x } else { d }
    };
    let edges = match o.get("edges") {
        Some(J::Array(a)) => {
            let mut l: Vec<i64> = Vec::new();
            for x in a {
                let n = vp(x).number();
                if is_integer(n) && (0.0..1000.0).contains(&n) && !l.contains(&(n as i64)) {
                    l.push(n as i64);
                }
            }
            J::Array(l.into_iter().map(J::from).collect())
        }
        _ => J::from("all"),
    };
    let mut outlets = Vec::new();
    if let Some(J::Array(a)) = o.get("outlets") {
        for x in a {
            let edge = num_of(x.as_object().and_then(|m| m.get("edge")));
            let t = num_of(x.as_object().and_then(|m| m.get("t")));
            if is_integer(edge) && (0.0..1000.0).contains(&edge) && t.is_finite() && (0.0..=1.0).contains(&t) {
                outlets.push(json!({ "edge": edge as i64, "t": crate::js::jn(crate::js::round(t * 10000.0) / 10000.0) }));
            }
        }
    }
    outlets.truncate(64);
    let pick = |k: &str, list: &[&str], d: &str| -> String {
        match o.get(k) {
            Some(J::String(v)) if list.contains(&v.as_str()) => v.clone(),
            _ => d.to_string(),
        }
    };
    let to = match o.get("to") {
        Some(J::String(v)) if !v.is_empty() && len16(v) < 80 => v.clone(),
        _ => "ground".to_string(),
    };
    Some(json!({
        "on": true,
        "profile": pick("profile", &["half", "box"], "half"),
        "width": crate::js::jn(num(o.get("width"), 50.0, 400.0, 125.0)),
        "fall": crate::js::jn(num(o.get("fall"), 0.0, 0.05, 0.005)),
        "pipe": pick("pipe", &["round", "square"], "round"),
        "pipeSize": crate::js::jn(num(o.get("pipeSize"), 40.0, 250.0, 75.0)),
        "to": to,
        "edges": edges,
        "outlets": outlets,
    }))
}
/// res-gutters-set.js `typeGutters(raw)`: the setting a roof TYPE keeps (no picked edges or outlets).
pub fn type_gutters(raw: Option<&J>) -> Option<J> {
    let mut g = clean_gutters(raw)?;
    if let Some(o) = g.as_object_mut() {
        o.insert("edges".into(), J::from("all"));
        o.insert("outlets".into(), J::Array(Vec::new()));
    }
    Some(g)
}

/// quantities/typedata.js `cleanTypeData(input)` → (data or None, the error codes).
pub fn clean_type_data(input: Option<&J>) -> (Option<J>, Vec<String>) {
    fn text(v: Option<&J>) -> String {
        let s = str0(v);
        let r: String = s.chars().map(|c| if (c as u32) <= 0x1f || c as u32 == 0x7f { ' ' } else { c }).collect();
        crate::js::trim(&r).to_string()
    }
    fn blank(v: Option<&J>) -> bool {
        matches!(v, None | Some(J::Null)) || matches!(v, Some(J::String(s)) if s.is_empty())
    }
    let mut errors: Vec<String> = Vec::new();
    let mut data = Map::new();
    let input = match input {
        None | Some(J::Null) => return (None, errors),
        Some(v) => v,
    };
    let J::Object(inp) = input else { return (None, vec!["format".into()]) };
    // `typeof x === 'object'`: an array is one too, with no fields
    let is_obj = |v: &J| matches!(v, J::Object(_) | J::Array(_));
    // an array has the property `length` (and nothing else of ours)
    let field = |v: &J, k: &str| -> Option<J> {
        match v {
            J::Array(a) if k == "length" => Some(J::from(a.len())),
            _ => v.as_object().and_then(|m| m.get(k)).cloned(),
        }
    };
    if let Some(u) = inp.get("unit").filter(|v| !v.is_null()) {
        if !is_obj(u) {
            errors.push("unit".into());
        } else {
            let name = text(field(u, "name").as_ref());
            let sizes: Vec<Option<J>> = ["length", "height", "width"].iter().map(|k| field(u, k)).collect();
            let waste = field(u, "waste");
            if !name.is_empty() || sizes.iter().any(|v| !blank(v.as_ref())) || !blank(waste.as_ref()) {
                if name.is_empty() || len16(&name) > 100 {
                    errors.push("unit_name".into());
                }
                let mut o = Map::new();
                o.insert("name".into(), J::from(name));
                for (k, v) in ["length", "height", "width"].iter().zip(&sizes) {
                    if blank(v.as_ref()) {
                        continue;
                    }
                    match finite(v.as_ref()) {
                        Some(x) if x > 0.0 && x <= 5000.0 => {
                            o.insert((*k).into(), v.clone().unwrap_or(J::Null));
                        }
                        _ => errors.push("unit_size".into()),
                    }
                }
                if !blank(waste.as_ref()) {
                    match finite(waste.as_ref()) {
                        Some(x) if (0.0..=100.0).contains(&x) => {
                            o.insert("waste".into(), waste.clone().unwrap_or(J::Null));
                        }
                        _ => errors.push("unit_waste".into()),
                    }
                }
                data.insert("unit".into(), J::Object(o));
            }
        }
    }
    if let Some(m) = inp.get("mortar").filter(|v| !v.is_null()) {
        if !is_obj(m) {
            errors.push("mortar".into());
        } else {
            let name = text(field(m, "name").as_ref());
            let (joint, extra) = (field(m, "joint"), field(m, "extra"));
            if !name.is_empty() || !blank(joint.as_ref()) || !blank(extra.as_ref()) {
                if name.is_empty() || len16(&name) > 100 {
                    errors.push("mortar_name".into());
                }
                let mut o = Map::new();
                o.insert("name".into(), J::from(name));
                if !blank(joint.as_ref()) {
                    match finite(joint.as_ref()) {
                        Some(x) if (0.0..=100.0).contains(&x) => {
                            if x > 0.0 {
                                o.insert("joint".into(), joint.clone().unwrap_or(J::Null));
                            }
                        }
                        _ => errors.push("mortar_joint".into()),
                    }
                }
                if !blank(extra.as_ref()) {
                    match finite(extra.as_ref()) {
                        Some(x) if (0.0..=300.0).contains(&x) => {
                            if x > 0.0 {
                                o.insert("extra".into(), extra.clone().unwrap_or(J::Null));
                            }
                        }
                        _ => errors.push("mortar_extra".into()),
                    }
                }
                data.insert("mortar".into(), J::Object(o));
            }
        }
    }
    if let Some(r) = inp.get("rate").filter(|v| !v.is_null()) {
        if !is_obj(r) {
            errors.push("rate".into());
        } else {
            let amount = field(r, "amount");
            let currency_raw = text(field(r, "currency").as_ref());
            if !blank(amount.as_ref()) || !currency_raw.is_empty() {
                let currency = currency_raw.to_uppercase();
                if !finite(amount.as_ref()).is_some_and(|x| (0.0..=1e9).contains(&x)) {
                    errors.push("rate_amount".into());
                }
                if !(currency.chars().count() == 3 && currency.chars().all(|c| c.is_ascii_uppercase())) {
                    errors.push("rate_currency".into());
                }
                let basis = field(r, "basis");
                let ok =
                    basis.as_ref().and_then(J::as_str).is_some_and(|b| ["m2", "ft2", "m", "ft", "each", "unit", "k", "m3"].contains(&b));
                if !ok {
                    errors.push("rate_basis".into());
                }
                let mut o = Map::new();
                if let Some(a) = amount {
                    o.insert("amount".into(), a);
                }
                o.insert("currency".into(), J::from(currency));
                if let Some(b) = basis {
                    o.insert("basis".into(), b);
                }
                data.insert("rate".into(), J::Object(o));
            }
        }
    }
    let mut uniq: Vec<String> = Vec::new();
    for e in errors {
        if !uniq.contains(&e) {
            uniq.push(e);
        }
    }
    if !uniq.is_empty() {
        return (None, uniq);
    }
    (if data.is_empty() { None } else { Some(J::Object(data)) }, Vec::new())
}

// ------------------------------------------------------------------------------------------------ project-materials.js

fn starter(legacy: &str, name: &str, category: &str, thickness: f64, color: &str, fill: &str) -> J {
    json!({
        "id": format!("material-{legacy}"),
        "legacyName": legacy,
        "name": name,
        "category": category,
        "defaultThickness": crate::js::jn(thickness),
        "color": color,
        "fill": fill,
        "fillColor": "#555555",
        "notes": "Generic starting value; verify the product and assembly before use.",
    })
}

/// `STARTER_MATERIALS`
pub fn starter_materials() -> Vec<J> {
    vec![
        starter("gypsum", "Gypsum board", "Board", 12.7, "#e5dfd0", "solid"),
        starter("studs", "Wood framing", "Framing", 139.7, "#c9a675", "diagonal"),
        starter("osb", "OSB sheathing", "Sheathing", 12.7, "#b99862", "crosshatch"),
        starter("plywood", "Plywood", "Sheathing", 12.7, "#c6a77d", "diagonal"),
        starter("siding", "Siding", "Cladding", 19.05, "#e8e4dc", "solid"),
        starter("brick", "Brick veneer", "Masonry", 92.075, "#94503c", "diagonal"),
        starter("cmu", "Concrete masonry unit", "Masonry", 193.675, "#a4a19b", "crosshatch"),
        starter("concrete", "Concrete", "Concrete", 200.0, "#b0ada5", "solid"),
        starter("block", "Masonry block", "Masonry", 175.0, "#a4a19b", "crosshatch"),
        starter("insulation", "Insulation", "Insulation", 100.0, "#e5cf89", "diagonal"),
        starter("render", "Render", "Finish", 15.0, "#d0c6b5", "solid"),
        starter("plaster", "Plaster", "Finish", 10.0, "#e5dfd0", "solid"),
        starter("membrane", "Membrane", "Membrane", 0.0, "#6b747a", "solid"),
    ]
}
/// `EXTRA_MATERIALS`: the generic material and what the floor, roof and ceiling starter types are built of.
pub fn extra_materials() -> Vec<J> {
    vec![
        starter("generic", "Generic (not yet chosen)", "Generic", 200.0, "#ececec", "diagonal"),
        starter("flooring", "Floor finish", "Finish", 15.0, "#c9b08a", "solid"),
        starter("screed", "Screed", "Finish", 50.0, "#c4c0b6", "solid"),
        starter("roofing", "Roof covering", "Cladding", 20.0, "#7d6a5d", "diagonal"),
        starter("ceilingtile", "Ceiling tile", "Board", 15.0, "#eeeeea", "solid"),
    ]
}

/// `legacyMaterialId(name)`
pub fn legacy_material_id(name: Option<&J>) -> String {
    let n = match name {
        None => String::new(),
        Some(v) => vp(v).string(),
    };
    for m in starter_materials().iter().chain(extra_materials().iter()) {
        if m.get("legacyName").and_then(J::as_str) == name.and_then(J::as_str) && name.is_some_and(J::is_string) {
            return m.get("id").and_then(J::as_str).unwrap_or_default().to_string();
        }
    }
    let hex: String = n.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    format!("material-legacy-{hex}")
}

/// `normalizeLayer(layer)`: the layer with its kind, material id and (a cavity's) ventilation settled.
pub fn normalize_layer(layer: &J) -> J {
    let mut o = layer.as_object().cloned().unwrap_or_default();
    let kind = o.get("kind");
    let cavity =
        matches!(kind, Some(J::String(s)) if s == "cavity") || (is_null(kind) && matches!(o.get("mat"), Some(J::String(s)) if s == "air"));
    let material_id = if cavity {
        J::Null
    } else {
        match o.get("materialId") {
            Some(v) if truthy(v) => v.clone(),
            _ => J::from(legacy_material_id(o.get("mat"))),
        }
    };
    o.insert("kind".into(), J::from(if cavity { "cavity" } else { "material" }));
    o.insert("materialId".into(), material_id);
    if cavity {
        let v = match o.get("ventilation") {
            Some(v) if truthy(v) => v.clone(),
            _ => J::from("unspecified"),
        };
        o.insert("ventilation".into(), v);
    }
    J::Object(o)
}

fn is_hex_color(v: Option<&J>) -> bool {
    let s = js_str(v);
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// `validateMaterial(input)`
pub fn validate_material(input: &J) -> A<J> {
    let g = |k: &str| get(input, k);
    let name = crate::js::trim(&str_or(g("name"))).to_string();
    let legacy = {
        let s = str_or(g("legacyName"));
        let s = if s.is_empty() { str_or(g("name")) } else { s };
        crate::js::trim(&s).to_string()
    };
    let mut m = Map::new();
    m.insert("id".into(), g("id").cloned().unwrap_or(J::Null));
    m.insert("name".into(), J::from(name.clone()));
    m.insert("legacyName".into(), J::from(legacy.clone()));
    let category = crate::js::trim(&str_or(g("category"))).to_string();
    m.insert("category".into(), J::from(category.clone()));
    m.insert("defaultThickness".into(), g("defaultThickness").cloned().unwrap_or(J::Null));
    m.insert("color".into(), g("color").cloned().unwrap_or(J::Null));
    m.insert("fill".into(), g("fill").cloned().unwrap_or(J::Null));
    m.insert("fillColor".into(), g("fillColor").cloned().unwrap_or(J::Null));
    let notes = crate::js::trim(&str_or(g("notes"))).to_string();
    m.insert("notes".into(), J::from(notes.clone()));
    // MW.658: a project pattern as the cut fill
    if let Some(p) = g("pattern").filter(|v| truthy(v)) {
        let s = vp(p).string();
        if is_pat_name(&s) {
            m.insert("pattern".into(), J::from(s));
        }
    }
    // MW.706: the surface pattern drawn on the faces an elevation or a section sees
    if let Some(J::String(sp)) = g("surfacePattern")
        && (["diagonal", "cross", "earth"].contains(&sp.as_str()) || sp.strip_prefix("pat:").is_some_and(is_pat_name))
    {
        m.insert("surfacePattern".into(), J::from(sp.clone()));
        let sc = num_of(g("surfaceScale"));
        if sc.is_finite() && (0.1..=100.0).contains(&sc) && sc != 1.0 {
            m.insert("surfaceScale".into(), crate::js::jn(r3(sc)));
        }
        let col = str_or(g("surfaceColor"));
        if col.len() == 7 && col.starts_with('#') && col[1..].chars().all(|c| c.is_ascii_hexdigit()) {
            m.insert("surfaceColor".into(), J::from(col.to_lowercase()));
        }
    }
    let id = js_str(g("id"));
    let id_ok = matches!(g("id"), Some(J::String(_)))
        && id
            .strip_prefix("material-")
            .is_some_and(|r| (1..=800).contains(&len16(r)) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    // the JS tests `m.id || ''` with the regex, which coerces: a non-string with the same text passes too
    let id_ok = id_ok
        || (!matches!(g("id"), Some(J::String(_)))
            && g("id").is_some_and(truthy)
            && id
                .strip_prefix("material-")
                .is_some_and(|r| (1..=800).contains(&len16(r)) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')));
    if !id_ok {
        return fail("wall.err.invalid_material_id");
    }
    if name.is_empty() || len16(&name) > 100 || legacy.is_empty() || len16(&legacy) > 100 {
        return fail("wall.err.enter_a_material_name_up_to_100_characters");
    }
    if len16(&category) > 100 || len16(&notes) > 2000 {
        return fail("wall.err.category_or_notes_are_too_long");
    }
    match finite(g("defaultThickness")) {
        Some(x) if (0.0..=2000.0).contains(&x) => {}
        _ => return fail("wall.err.default_thickness_must_be_between_0_and_2000_mm"),
    }
    let fill_ok = matches!(g("fill"), Some(J::String(f)) if FILLS.contains(&f.as_str()));
    if !is_hex_color(g("color")) || !is_hex_color(g("fillColor")) || !fill_ok {
        return fail("wall.err.choose_valid_colors_and_a_fill_pattern");
    }
    Ok(J::Object(m))
}

fn pat_lines_json(lines: &[PatLine]) -> J {
    J::Array(lines.iter().map(|l| json!({ "angle": crate::js::jn(l.angle), "x": crate::js::jn(l.x), "y": crate::js::jn(l.y), "dx": crate::js::jn(l.dx), "dy": crate::js::jn(l.dy), "dashes": l.dashes.iter().map(|d| crate::js::jn(*d)).collect::<Vec<_>>() })).collect())
}
fn pat_lines_of(v: &J) -> Vec<PatLine> {
    let n = |o: &J, k: &str| o.get(k).and_then(J::as_f64).unwrap_or(0.0);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|l| PatLine {
                    angle: n(l, "angle"),
                    x: n(l, "x"),
                    y: n(l, "y"),
                    dx: n(l, "dx"),
                    dy: n(l, "dy"),
                    dashes: l
                        .get("dashes")
                        .and_then(J::as_array)
                        .map(|d| d.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The layers of every IfcWallType's `Recipe` that parse (`legacyLayers`).
fn legacy_layers(w: &mut W<'_>) -> R<Vec<J>> {
    let mut layers = Vec::new();
    for id in w.ids("IFCWALLTYPE") {
        let line = w.must(id)?;
        for h in line.a("HasPropertySets").hrefs() {
            let Some(ps) = w.line(h)? else { continue };
            if ps.a("Name").val_str().as_deref() != Some(ASSEMBLY_PSET) {
                continue;
            }
            for ph in ps.a("HasProperties").hrefs() {
                let Some(p) = w.line(ph)? else { continue };
                if p.a("Name").val_str().as_deref() != Some("Recipe") {
                    continue;
                }
                let Ok(r) = serde_json::from_str::<J>(&p.a("NominalValue").val().string()) else { continue };
                if r.is_null() {
                    continue;
                }
                let version_ok = match get(&r, "version") {
                    None => true,
                    Some(v) => matches!(v, J::Number(_)) && matches!(v.as_f64(), Some(1.0) | Some(2.0)),
                };
                if version_ok && let Some(J::Array(l)) = get(&r, "layers") {
                    layers.extend(l.iter().cloned());
                }
            }
        }
    }
    Ok(layers)
}

/// `readMaterials(w, additionalLayers)`: the project's material library (the starters when it has none), plus a fallback
/// for every known legacy layer name the wall types use.
pub fn read_materials(w: &mut W<'_>, additional: &[J]) -> A<Vec<J>> {
    let project = w.ids("IFCPROJECT").first().copied();
    let ps = match project {
        Some(p) => read_record_pset(w, p, MATERIAL_PSET, "materials")?,
        None => None,
    };
    let mut materials;
    if let Some(ps) = &ps {
        let raw = ps.get("Library").cloned().unwrap_or(P::Undef);
        let doc = parse_record(&raw, "materials", false)?;
        let list = (|| -> A<Vec<J>> {
            let Some(J::Array(a)) = get(&doc, "materials") else { return Err(record_error("materials", "corrupt")) };
            if a.is_empty() {
                return Err(record_error("materials", "corrupt"));
            }
            let mut out = Vec::new();
            for m in a {
                out.push(validate_material(m).map_err(|_| record_error("materials", "corrupt"))?);
            }
            let mut ids: Vec<&J> = Vec::new();
            for m in &out {
                let id = m.get("id").unwrap_or(&J::Null);
                if ids.contains(&id) {
                    return Err(record_error("materials", "corrupt"));
                }
                ids.push(id);
            }
            Ok(out)
        })();
        materials = list.map_err(|_| record_error("materials", "corrupt"))?;
    } else {
        materials = starter_materials();
    }
    let mut all = legacy_layers(w)?;
    all.extend(additional.iter().cloned());
    for raw in &all {
        let mat = get(raw, "mat");
        let Some(J::String(mat_s)) = mat else { continue };
        if mat_s.trim().is_empty() || len16(mat_s) > 100 {
            continue;
        }
        let Some(t) = finite(get(raw, "t")) else { continue };
        if !(0.0..=2000.0).contains(&t) {
            continue;
        }
        let l = normalize_layer(raw);
        let (kind, mid) = (get(&l, "kind"), get(&l, "materialId"));
        if matches!(kind, Some(J::String(k)) if k == "cavity") || materials.iter().any(|m| m.get("id") == mid) {
            continue;
        }
        // only known legacy names can create a fallback; broken explicit references stay visible
        if mid.and_then(J::as_str) != Some(legacy_material_id(mat).as_str()) {
            continue;
        }
        let extra = extra_materials().into_iter().find(|m| m.get("id") == mid);
        match extra {
            Some(x) => materials.push(x),
            None => materials.push(validate_material(&json!({
                "id": mid.cloned().unwrap_or(J::Null),
                "legacyName": mat_s,
                "name": mat_s,
                "category": "Imported",
                "defaultThickness": raw.get("t").cloned().unwrap_or(J::Null),
                "color": "#d8d3c4",
                "fill": "solid",
                "fillColor": "#555555",
                "notes": "Preserved from an existing wall assembly.",
            }))?),
        }
    }
    // MW.658: a material that names a project pattern carries its lines for the drawing (never written)
    if materials.iter().any(|m| m.get("pattern").is_some_and(truthy) || m.get("surfacePattern").is_some_and(truthy)) {
        let lib = read_patterns(w).unwrap_or_default();
        for m in &mut materials {
            let Some(o) = m.as_object_mut() else { continue };
            if let Some(J::String(p)) = o.get("pattern").cloned()
                && let Some(x) = lib.iter().find(|x| x.name == p)
            {
                o.insert("patternLines".into(), pat_lines_json(&x.lines));
            }
        }
        for m in &mut materials {
            let Some(o) = m.as_object_mut() else { continue };
            if let Some(J::String(p)) = o.get("surfacePattern").cloned()
                && let Some(n) = p.strip_prefix("pat:")
                && let Some(x) = lib.iter().find(|x| x.name == n)
            {
                o.insert("surfaceLines".into(), pat_lines_json(&x.lines));
            }
        }
    }
    Ok(materials)
}

/// `writeMaterials(w, materials)`: the library written to the project (its text kept validated).
pub fn write_materials(w: &mut W<'_>, materials: &[J]) -> R<()> {
    read_materials(w, &[])?;
    let Some(project) = w.ids("IFCPROJECT").first().copied() else {
        return Err(JsErr(t0("wall.err.a_project_is_required_to_save_materials")));
    };
    let mut list = Vec::new();
    for m in materials {
        list.push(validate_material(m)?);
    }
    let text = js_stringify(&json!({ "version": 1, "materials": list }));
    w.upsert_pset(project, MATERIAL_PSET, &[row("Library", "IFCTEXT", P::s(&text))])?;
    Ok(())
}

fn material_props_class(w: &W<'_>) -> &'static str {
    if w.v4 { "IFCMATERIALPROPERTIES" } else { "IFCEXTENDEDMATERIALPROPERTIES" }
}
/// The materials a library entry's `CadCraft_Material` properties name: `p.Properties || p.ExtendedProperties || []`.
fn props_of(p: &crate::wapi::Line) -> Vec<Id> {
    let a = p.a("Properties");
    if a.truthy() { a.hrefs() } else { p.a("ExtendedProperties").hrefs() }
}
fn has_material_id(w: &W<'_>, p: &crate::wapi::Line, id: &str) -> R<bool> {
    for h in props_of(p) {
        if let Some(x) = w.line(h)?
            && x.a("Name").val_str().as_deref() == Some("Id")
            && x.a("NominalValue").val_str().as_deref() == Some(id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `saveMaterial(w, input)`: one material added or changed (its name stays unique); the IFC material of it is renamed.
pub fn save_material(w: &mut W<'_>, input: &J) -> R<J> {
    let m = validate_material(input)?;
    let mut materials = read_materials(w, &[])?;
    let id = m.get("id").cloned().unwrap_or(J::Null);
    let index = materials.iter().position(|x| x.get("id") == Some(&id));
    let lname = m.get("name").and_then(J::as_str).unwrap_or_default().to_lowercase();
    if materials.iter().any(|x| x.get("id") != Some(&id) && x.get("name").and_then(J::as_str).unwrap_or_default().to_lowercase() == lname) {
        return Err(JsErr(t0("wall.err.a_material_with_this_name_already_exists")));
    }
    match index {
        None => materials.push(m.clone()),
        Some(i) => {
            let mut n = m.clone();
            if let (Some(o), Some(old)) = (n.as_object_mut(), materials[i].get("legacyName")) {
                o.insert("legacyName".into(), old.clone());
            }
            materials[i] = n;
        }
    }
    write_materials(w, &materials)?;
    let cls = material_props_class(w);
    let mid = id.as_str().unwrap_or_default().to_string();
    for pid in w.ids(cls) {
        let p = w.must(pid)?;
        if p.a("Name").val_str().as_deref() != Some("CadCraft_Material") {
            continue;
        }
        if !has_material_id(w, &p, &mid)? {
            continue;
        }
        let Some(mat) = p.a("Material").href() else {
            return Err(JsErr("TypeError: Cannot read properties of null (reading 'value')".into()));
        };
        let mut line = w.touch(mat)?;
        line.set("Name", w.l(m.get("name").and_then(J::as_str).unwrap_or_default()));
        if w.v4 {
            line.set("Category", w.l(m.get("category").and_then(J::as_str).unwrap_or_default()));
        }
        w.write(&mut line)?;
    }
    Ok(m)
}

/// `materialEntity(w, material)`: the IfcMaterial of a library entry (made with its `CadCraft_Material` id on first use).
pub fn material_entity(w: &mut W<'_>, material: &J) -> R<Id> {
    let cls = material_props_class(w);
    let mid = material.get("id").and_then(J::as_str).unwrap_or_default().to_string();
    for pid in w.ids(cls) {
        let p = w.must(pid)?;
        if p.a("Name").val_str().as_deref() == Some("CadCraft_Material") && has_material_id(w, &p, &mid)? {
            return p.a("Material").href().ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'value')".into()));
        }
    }
    let name = material.get("name").and_then(J::as_str).unwrap_or_default();
    let category = material.get("category").and_then(J::as_str).unwrap_or_default();
    let mut args = vec![w.l(name)];
    if w.v4 {
        args.extend([JV::Null, w.l(category)]);
    }
    let id = w.make("IFCMATERIAL", args)?;
    let props = w.prop_lines(&[row("Id", "IFCIDENTIFIER", P::s(&mid))])?;
    if w.v4 {
        let n = w.t("IFCIDENTIFIER", P::s("CadCraft_Material"));
        w.make(cls, vec![n, JV::Null, JV::L(props), JV::H(id)])?;
    } else {
        let n = w.l("CadCraft_Material");
        w.make(cls, vec![JV::H(id), JV::L(props), JV::Null, n])?;
    }
    Ok(id)
}

/// `writeMaterialLayers(w, layers)`: the IfcMaterialLayer lines of a recipe's layers (a layer of a material the library lacks
/// is refused); a zero-thickness layer stays in the Recipe only in IFC2X3.
pub fn write_material_layers(w: &mut W<'_>, layers: &[J]) -> R<Vec<Id>> {
    let normalized: Vec<J> = layers.iter().map(normalize_layer).collect();
    let materials = read_materials(w, &normalized)?;
    for l in &normalized {
        if get(l, "kind").and_then(J::as_str) == Some("material") && !materials.iter().any(|m| m.get("id") == get(l, "materialId")) {
            return Err(JsErr(t0("wall.err.a_layer_references_a_missing_material_choose_a_m")));
        }
    }
    write_materials(w, &materials)?;
    let mut out = Vec::new();
    for l in &normalized {
        let t = num_of(get(l, "t"));
        if !(w.v4 || t > 0.0) {
            continue;
        }
        let is_mat = get(l, "kind").and_then(J::as_str) == Some("material");
        let m = if is_mat { materials.iter().find(|m| m.get("id") == get(l, "materialId")).cloned() } else { None };
        let mat = match &m {
            Some(m) => JV::H(material_entity(w, m)?),
            None => JV::Null,
        };
        let vent = get(l, "ventilation").and_then(J::as_str).map(str::to_string);
        let is_cavity = get(l, "kind").and_then(J::as_str) == Some("cavity");
        let logical = if is_cavity && vent.as_deref() != Some("unspecified") {
            w.t("IFCLOGICAL", P::Bool(vent.as_deref() == Some("ventilated")))
        } else {
            JV::Null
        };
        let mut args = vec![mat, JV::Num(w.u(t)), logical];
        if w.v4 {
            let nm = match &m {
                Some(m) => m.get("name").and_then(J::as_str).unwrap_or_default().to_string(),
                None => "Air cavity".to_string(),
            };
            let f = get(l, "function").filter(|v| truthy(v)).map(|v| vp(v).string()).unwrap_or_else(|| "finish".to_string());
            args.extend([w.l(&nm), JV::Null, w.l(&f), JV::Null]);
        }
        out.push(w.make("IFCMATERIALLAYER", args)?);
    }
    Ok(out)
}

/// `encodeURIComponent`
fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `materialBackground(m)`: the CSS background that shows a material's fill.
pub fn material_background(m: Option<&J>) -> String {
    let Some(m) = m else { return "transparent".into() };
    let fill = get(m, "fill").and_then(J::as_str);
    if fill == Some("none") {
        return "transparent".into();
    }
    let base = js_str(get(m, "color"));
    if fill == Some("solid") {
        return base;
    }
    let fc = js_str(get(m, "fillColor"));
    if let Some(pl) = get(m, "patternLines").filter(|v| truthy(v)) {
        let svg = swatch_svg(&pat_lines_of(pl), 48.0, &fc);
        return format!("url(\"data:image/svg+xml,{}\"),{base}", encode_uri_component(&svg));
    }
    let stripe = |angle: i32| format!("repeating-linear-gradient({angle}deg,transparent 0 6px,{fc} 6px 7px,transparent 7px 9px)");
    let head = if fill == Some("crosshatch") { format!("{},", stripe(-45)) } else { String::new() };
    format!("{head}{},{base}", stripe(45))
}

// ------------------------------------------------------------------------------------------------ wall-assemblies.js

/// `assemblyKind(key)`: 'wall' | 'floor' | 'roof' | 'ceiling' from a type key, or None.
pub fn assembly_kind(key: Option<&J>) -> Option<&'static str> {
    let k = str_or(key);
    ASSEMBLY_KINDS.iter().find(|x| k.starts_with(x.prefix)).map(|x| x.name)
}

/// `hasCore(type)`: a layer is marked as the core.
pub fn has_core(ty: &J) -> bool {
    get(ty, "layers").and_then(J::as_array).is_some_and(|l| l.iter().any(|x| get(x, "core").is_some_and(truthy)))
}

fn key_ok(key: &str) -> bool {
    let Some(rest) = ASSEMBLY_KINDS.iter().find_map(|k| key.strip_prefix(k.prefix)) else { return false };
    (1..=80).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `validateAssembly(input)` → the recipe (the stored record), or the refusal.
pub fn validate_assembly(input: &J) -> A<J> {
    check_record_version(input, "assembly", true)?;
    let g = |k: &str| get(input, k);
    if !key_ok(&str_or(g("key"))) {
        return fail("wall.err.invalid_wall_type_key");
    }
    let name = crate::js::trim(&str_or(g("name"))).to_string();
    if name.is_empty() || len16(&name) > 100 {
        return fail("wall.err.enter_a_wall_type_name_up_to_100_characters");
    }
    let Some(J::Array(raw_layers)) = g("layers") else { return fail("wall.err.an_assembly_needs_1_32_layers") };
    if raw_layers.is_empty() || raw_layers.len() > 32 {
        return fail("wall.err.an_assembly_needs_1_32_layers");
    }
    let mut layers: Vec<J> = Vec::new();
    for l in raw_layers {
        let mat = crate::js::trim(&str_or(get_checked(l, "mat")?)).to_string();
        let t = get(l, "t");
        if mat.is_empty() || len16(&mat) > 100 {
            return fail("wall.err.each_layer_needs_a_material_name_up_to_100_chara");
        }
        let Some(tv) = finite(t).filter(|x| (0.0..=2000.0).contains(x)) else {
            return fail("wall.err.layer_thickness_must_be_between_0_and_2000_mm");
        };
        let function = get(l, "function");
        if !matches!(function, Some(J::String(f)) if LAYER_FUNCTIONS.contains(&f.as_str())) {
            return fail("wall.err.choose_a_function_for_each_layer");
        }
        let kind = get(l, "kind");
        if !is_null(kind) && !matches!(kind, Some(J::String(k)) if k == "material" || k == "cavity") {
            return fail("wall.err.choose_a_valid_layer_kind");
        }
        let mut src = l.as_object().cloned().unwrap_or_default();
        src.insert("mat".into(), J::from(mat.clone()));
        src.insert("t".into(), t.cloned().unwrap_or(J::Null));
        src.insert("function".into(), function.cloned().unwrap_or(J::Null));
        src.insert("core".into(), J::Bool(matches!(get(l, "core"), Some(J::Bool(true)))));
        let layer = normalize_layer(&J::Object(src));
        let lkind = get(&layer, "kind").and_then(J::as_str).unwrap_or_default().to_string();
        let lfun = get(&layer, "function").and_then(J::as_str).unwrap_or_default().to_string();
        if tv == 0.0 && (lkind != "material" || lfun != "membrane") {
            return fail("wall.err.only_a_material_layer_with_the_membrane_function");
        }
        if lkind == "cavity" && !matches!(get(&layer, "ventilation"), Some(J::String(v)) if VENTILATION.contains(&v.as_str())) {
            return fail("wall.err.choose_a_valid_cavity_ventilation_setting");
        }
        // 0.9 WT.5: a layer's own junction priority (0..999)
        let prio = get(l, "priority");
        if !is_null(prio) && !finite(prio).is_some_and(|p| is_integer(p) && (0.0..=999.0).contains(&p)) {
            return fail("wall.err.layer_priority_must_be_a_whole_number_from_0_to_999");
        }
        let mut o = Map::new();
        o.insert("mat".into(), J::from(mat));
        o.insert("t".into(), t.cloned().unwrap_or(J::Null));
        o.insert("function".into(), J::from(lfun));
        o.insert("core".into(), get(&layer, "core").cloned().unwrap_or(J::Bool(false)));
        o.insert("kind".into(), J::from(lkind.clone()));
        o.insert("materialId".into(), get(&layer, "materialId").cloned().unwrap_or(J::Null));
        if lkind == "cavity" {
            o.insert("ventilation".into(), get(&layer, "ventilation").cloned().unwrap_or(J::Null));
        }
        if !is_null(prio) {
            o.insert("priority".into(), prio.cloned().unwrap_or(J::Null));
        }
        if matches!(get(l, "masonry"), Some(J::Bool(true))) && lkind == "material" && tv > 0.0 {
            o.insert("masonry".into(), J::Bool(true));
        }
        layers.push(J::Object(o));
    }
    let total: f64 = layers.iter().map(|l| num_of(get(l, "t"))).fold(0.0, |a, b| a + b);
    if total > 2000.0 {
        return fail("wall.err.total_wall_thickness_must_not_exceed_2000_mm");
    }
    if !layers.iter().any(|l| num_of(get(l, "t")) > 0.0) {
        return fail("wall.err.an_assembly_needs_at_least_one_layer_with_physic");
    }
    // a core is optional; the marked layers must hold as one
    let core: Vec<usize> = layers.iter().enumerate().filter(|(_, l)| get(l, "core").is_some_and(truthy)).map(|(i, _)| i).collect();
    if !core.is_empty() && !core.iter().any(|&i| num_of(layers.get(i).and_then(|l| get(l, "t"))) > 0.0) {
        return fail("wall.err.the_core_needs_physical_thickness");
    }
    if let (Some(&a), Some(&b)) = (core.first(), core.last())
        && b - a + 1 != core.len()
    {
        return fail("wall.err.mark_one_contiguous_group_of_layers_as_the_core");
    }
    let lod = g("lod");
    if !is_null(lod) && !lod.is_some_and(is_lod) {
        return fail("wall.err.choose_a_level_of_development_from_the_list");
    }
    let (takeoff, errors) = clean_type_data(g("takeoff"));
    if let Some(e) = errors.first() {
        return Err(AsmErr { message: t0(&format!("wall.err.takeoff.{e}")), issue: None });
    }
    let mut out = Map::new();
    out.insert("version".into(), J::from(if core.is_empty() { 2 } else { 1 }));
    out.insert("key".into(), g("key").cloned().unwrap_or(J::Null));
    out.insert("name".into(), J::from(name));
    out.insert("exterior".into(), J::Bool(matches!(g("exterior"), Some(J::Bool(true)))));
    out.insert("layers".into(), J::Array(layers));
    out.insert("custom".into(), J::Bool(true));
    if matches!(g("mayVary"), Some(J::Bool(false))) {
        out.insert("mayVary".into(), J::Bool(false));
    }
    if !is_null(lod) {
        out.insert("lod".into(), lod.cloned().unwrap_or(J::Null));
    }
    if !show_on_text(g("showOn")).is_empty() {
        out.insert("showOn".into(), clean_show_on(g("showOn")));
    }
    let show_as = clean_show_as(g("showAs"));
    if !show_as.is_empty() {
        out.insert("showAs".into(), J::from(show_as));
    }
    if let Some(d) = takeoff {
        out.insert("takeoff".into(), d);
    }
    let is_roof = str_or(g("key")).starts_with("roof-");
    if is_roof && let Some(gt) = type_gutters(g("gutters")) {
        out.insert("gutters".into(), gt);
    }
    if is_roof && let Some(e) = clean_eaves(g("eaves")) {
        out.insert("eaves".into(), e);
    }
    Ok(J::Object(out))
}

/// One record read from a file: the recipe (when it is sound) with where it came from, or the issue.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmRecord {
    pub id: Id,
    pub guid: P,
    pub pset_id: Id,
    pub key: P,
    pub raw: P,
    pub recipe: Option<J>,
    pub issue: Option<String>,
    pub message: Option<String>,
}

fn p_json(p: &P) -> Option<J> {
    match p {
        P::Undef => None,
        P::Null => Some(J::Null),
        P::Bool(b) => Some(J::Bool(*b)),
        P::Num(n) => Some(crate::js::jn(*n)),
        P::Str(_) => Some(J::from(p.string())),
        _ => Some(J::Null),
    }
}

impl AsmRecord {
    /// The record as the JS object: the recipe's fields, then `id`, `guid`, `psetId`, `key`, `raw` (and the issue).
    pub fn to_json(&self) -> J {
        let mut o = match &self.recipe {
            Some(J::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        o.insert("id".into(), crate::js::jn(self.id));
        // (the oracle's JSON writes an undefined field as null)
        o.insert("guid".into(), p_json(&self.guid).unwrap_or(J::Null));
        o.insert("psetId".into(), crate::js::jn(self.pset_id));
        o.insert("key".into(), p_json(&self.key).unwrap_or(J::Null));
        o.insert("raw".into(), p_json(&self.raw).unwrap_or(J::Null));
        if let Some(i) = &self.issue {
            o.insert("issue".into(), J::from(i.clone()));
        }
        if let Some(m) = &self.message {
            o.insert("message".into(), J::from(m.clone()));
        }
        J::Object(o)
    }
}

/// `readAssemblyRecords(w, kind)`: every type of the kind that carries its record set (a damaged one with its issue).
pub fn read_assembly_records(w: &mut W<'_>, kind: &str) -> R<Vec<AsmRecord>> {
    let Some(k) = kind_of(kind) else { return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'cls')".into())) };
    let mut out: Vec<AsmRecord> = Vec::new();
    for id in w.ids(k.cls) {
        let line = w.must(id)?;
        let mut sets = Vec::new();
        for h in line.a("HasPropertySets").hrefs() {
            if let Some(p) = w.line(h)?
                && p.a("Name").val_str().as_deref() == Some(k.pset)
            {
                sets.push((h, p));
            }
        }
        let n_sets = sets.len();
        for (h, ps) in &sets {
            let mut props: HashMap<String, P> = HashMap::new();
            for ph in ps.a("HasProperties").hrefs() {
                let p = w.line(ph)?;
                let name = p.as_ref().map_or(P::Undef, |l| l.a("Name").val()).string();
                props.insert(name, p.map_or(P::Undef, |l| l.a("NominalValue").val()));
            }
            let guid = line.a("GlobalId").val();
            let key = props.get("Key").cloned().unwrap_or(P::Undef);
            let raw = props.get("Recipe").cloned().unwrap_or(P::Undef);
            let mut rec = AsmRecord { id, guid, pset_id: *h, key: key.clone(), raw: raw.clone(), recipe: None, issue: None, message: None };
            let one = (|| -> A<Option<J>> {
                if n_sets != 1 {
                    return Err(record_error("assembly", "corrupt"));
                }
                record_properties(w, ps, "assembly")?;
                // legacy starter types have no Recipe; custom wall-* types require it
                if kind == "wall" && !props.contains_key("Recipe") && matches!(&key, P::Str(_)) && !key.string().starts_with("wall-") {
                    return Ok(None);
                }
                let parsed = parse_record(&raw, "assembly", true)?;
                let recipe = validate_assembly(&parsed)?;
                let rk = get(&recipe, "key");
                let same = match (&key, rk) {
                    (P::Str(_), Some(r)) => vp(r) == key && matches!(r, J::String(_)),
                    _ => false,
                };
                if !same || assembly_kind(rk) != Some(kind) {
                    return Err(record_error("assembly", "corrupt"));
                }
                Ok(Some(recipe))
            })();
            match one {
                Ok(Some(recipe)) => {
                    rec.recipe = Some(recipe);
                    out.push(rec);
                }
                Ok(None) => {}
                Err(e) => {
                    let issue = e.issue.unwrap_or_else(|| "corrupt".to_string());
                    rec.message = Some(record_error("assembly", &issue).message);
                    rec.issue = Some(issue);
                    out.push(rec);
                }
            }
        }
    }
    // a key or a GlobalId that turns up twice damages every record that has it
    let snapshot: Vec<(P, P)> = out.iter().map(|r| (r.key.clone(), r.guid.clone())).collect();
    for r in &mut out {
        let n = snapshot.iter().filter(|(k, g)| *k == r.key || *g == r.guid).count();
        if n > 1 {
            r.issue = Some("corrupt".into());
            r.message = Some(record_error("assembly", "corrupt").message);
        }
    }
    Ok(out)
}

/// `readAssemblies(w, kind)`: the sound records
pub fn read_assemblies(w: &mut W<'_>, kind: &str) -> R<Vec<AsmRecord>> {
    Ok(read_assembly_records(w, kind)?.into_iter().filter(|r| r.issue.is_none()).collect())
}

/// `assertAssembliesEditable(w)`: every kind's records are sound and their keys are unique.
pub fn assert_assemblies_editable(w: &mut W<'_>) -> R<()> {
    for k in &ASSEMBLY_KINDS {
        let records = read_assembly_records(w, k.name)?;
        if let Some(bad) = records.iter().find(|r| r.issue.is_some()) {
            return Err(record_error("assembly", bad.issue.as_deref().unwrap_or("corrupt")).into());
        }
        let mut distinct: Vec<&P> = Vec::new();
        for r in &records {
            if !distinct.contains(&&r.key) {
                distinct.push(&r.key);
            }
        }
        if distinct.len() != records.len() {
            return Err(record_error("assembly", "corrupt").into());
        }
    }
    Ok(())
}

/// The extra rows of a roof type's eaves: the plain properties other programs read.
fn eaves_rows(w: &W<'_>, e: Option<&J>) -> Vec<Row> {
    let Some(e) = e.filter(|x| !x.is_null()) else { return Vec::new() };
    let mut out = Vec::new();
    for (k, n) in [("overhang", "EavesOverhang"), ("rake", "GableOverhang"), ("fasciaHeight", "FasciaHeight")] {
        if let Some(v) = get(e, k).filter(|v| !v.is_null()) {
            out.push(row(n, "IFCLENGTHMEASURE", P::Num(w.u(vp(v).number()))));
        }
    }
    if let Some(J::Bool(b)) = get(e, "soffit") {
        out.push(row("Soffit", "IFCBOOLEAN", P::Bool(*b)));
    }
    out
}

/// What [`write_assembly`] made: the type line, its layer set and the recipe it kept.
#[derive(Clone, Debug)]
pub struct Written {
    pub id: Id,
    pub set: Id,
    pub ty: J,
}

/// `writeAssembly(w, input, guid)`: the type written (changed in place when the key is already in the file).
pub fn write_assembly(w: &mut W<'_>, input: &J, guid: Option<&str>) -> R<Written> {
    assert_assemblies_editable(w)?;
    let recipe = validate_assembly(input)?;
    let kind = assembly_kind(get(&recipe, "key")).unwrap_or("wall");
    let Some(k) = kind_of(kind) else { return Err(JsErr("TypeError: undefined".into())) };
    let rkey = get(&recipe, "key").cloned().unwrap_or(J::Null);
    let rname = get(&recipe, "name").and_then(J::as_str).unwrap_or_default().to_string();
    let same_key = |r: &AsmRecord| r.key == vp(&rkey);
    let previous = read_assemblies(w, kind)?.into_iter().find(same_key);
    if read_assemblies(w, kind)?.iter().any(|x| {
        !same_key(x)
            && x.recipe.as_ref().and_then(|r| get(r, "name")).and_then(J::as_str).unwrap_or_default().to_lowercase() == rname.to_lowercase()
    }) {
        return Err(JsErr(t0("wall.err.a_wall_type_with_this_name_already_exists")));
    }
    let recipe_layers: Vec<J> = get(&recipe, "layers").and_then(J::as_array).cloned().unwrap_or_default();
    let layers = write_material_layers(w, &recipe_layers)?;
    let mut set_args = vec![JV::L(layers.iter().map(|&i| JV::H(i)).collect()), w.l(&rname)];
    if w.v4 {
        set_args.push(JV::Null);
    }
    let set = w.make("IFCMATERIALLAYERSET", set_args)?;
    let total = recipe_layers.iter().map(|l| num_of(get(l, "t"))).fold(0.0, |a, b| a + b);
    let mut rows: Vec<Row> = vec![
        row("Key", "IFCIDENTIFIER", P::s(&vp(&rkey).string())),
        row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(w.u(total))),
        row("Recipe", "IFCTEXT", P::s(&js_stringify(&recipe))),
    ];
    if let Some(lod) = get(&recipe, "lod").filter(|v| !v.is_null()) {
        rows.push(row(LOD_PROPERTY, "IFCINTEGER", P::Num(vp(lod).number())));
    }
    rows.extend(eaves_rows(w, get(&recipe, "eaves")));
    let ps = w.pset(k.pset, &rows)?;
    let id;
    if let Some(prev) = previous {
        id = prev.id;
        let mut line = w.touch(id)?;
        line.set("Name", w.l(&rname));
        line.set("ElementType", w.l(&rname));
        let mut sets: Vec<JV> = match line.a("HasPropertySets") {
            JV::L(v) => v.iter().filter(|h| h.href() != Some(prev.pset_id)).cloned().collect(),
            _ => Vec::new(),
        };
        sets.push(JV::H(ps));
        line.set("HasPropertySets", JV::L(sets));
        w.write(&mut line)?;
        match w.material_rel(id)? {
            Some((rel, _)) => {
                let mut r = w.touch(rel)?;
                r.set("RelatingMaterial", JV::H(set));
                w.write(&mut r)?;
            }
            None => {
                w.associate_material(id, set)?;
            }
        }
    } else {
        let g = match guid.filter(|g| !g.is_empty()) {
            Some(g) => w.gid_jv(g),
            None => w.guid(),
        };
        let oh = w.owner_history();
        let args =
            vec![g, oh, w.l(&rname), JV::Null, JV::Null, JV::L(vec![JV::H(ps)]), JV::Null, JV::Null, w.l(&rname), JV::s(k.predefined)];
        id = w.make(k.cls, args)?;
        if let Some(gs) = w.guid_of(id)? {
            w.note_guid(&gs, id);
        }
        w.associate_material(id, set)?;
    }
    Ok(Written { id, set, ty: recipe })
}
