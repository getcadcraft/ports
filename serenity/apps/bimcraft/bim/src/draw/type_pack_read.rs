//! type-pack.js `readTypePack` (the format check of a type pack), with `SYSTEM_IDS`, `cleanCode` and `cleanTitle` of classify/classify.js.
//! Every refusal says where and why in plain words: the texts are the catalog's `typepack.v.*` keys (the 0.17.0 key `typepack.v.values` too).

use serde_json::{Map, Value as J, json};
use std::collections::HashSet;

use crate::draw::element_types::{type_ifc, type_total};
use crate::draw::tr::{CATALOG_0170, fill, has, t};
use crate::draw::type_pack::{MAX_BYTES, MAX_MATERIALS, MAX_TYPES, TYPE_PACK_FORMAT, r3, text};
use crate::draw::type_values::{MAX_VALUE_TYPES, MAX_VALUES, TypeValue, clean_type_values, list_type_values, values_problem};
use crate::draw::wall_assemblies::{ASSEMBLY_KINDS, assembly_kind, validate_assembly, validate_material};
use crate::family_model::read_family;
use crate::family_ops::FAMILY_LIBRARY_MAX;
use crate::jsv::{get, sstr, sval};

/// `SYSTEM_IDS` (classify/classify.js): the classification systems a code can belong to
pub const SYSTEM_IDS: [&str; 3] = ["uniclass", "omniclass", "uniformat"];
/// `strip(s, n)`: control characters as spaces, runs of white space as one, trimmed, at most `n` UTF-16 units
fn strip(v: Option<&J>, n: usize) -> String {
    text(&sval(v), n)
}
/// `cleanCode(s)`: at most 60 characters
pub fn clean_code(v: Option<&J>) -> String {
    strip(v, 60)
}
/// `cleanTitle(s)`: at most 255 characters
pub fn clean_title(v: Option<&J>) -> String {
    strip(v, 255)
}

const TOP: [&str; 9] = ["format", "version", "name", "made", "unit", "materials", "types", "families", "typeValues"];
const TYPE_KEYS: [&str; 6] = ["kind", "ifc", "recipe", "thickness", "classification", "guessed"];
const MATERIAL_KEYS: [&str; 9] = ["id", "name", "legacyName", "category", "defaultThickness", "color", "fill", "fillColor", "notes"];

/// `msg(key, fills)`: the catalog's sentence (the English text of the 0.17.0 catalog for a key only that one has)
fn msg(key: &str, fills: &[(&str, &str)]) -> String {
    let k = format!("typepack.v.{key}");
    if has(&k) {
        return t(&k, fills);
    }
    match CATALOG_0170.get(&k) {
        Some(J::String(s)) => fill(s, fills),
        _ => k,
    }
}

/// What `readTypePack` gives: `ok`, the checked and cleaned pack, and the errors (at most 40, each "where: why").
#[derive(Clone, Debug)]
pub struct ReadPack {
    pub ok: bool,
    pub pack: Option<J>,
    pub errors: Vec<String>,
}
impl ReadPack {
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("ok".into(), J::Bool(self.ok));
        if let Some(p) = &self.pack {
            o.insert("pack".into(), p.clone());
        }
        o.insert("errors".into(), json!(self.errors));
        J::Object(o)
    }
}
fn fail(why: &str) -> ReadPack {
    ReadPack { ok: false, pack: None, errors: vec![format!("{why}")] }
}
/// `Object.keys(x || {})`
fn own_keys(v: Option<&J>) -> Vec<String> {
    match v {
        Some(J::Object(m)) => m.keys().cloned().collect(),
        Some(J::Array(a)) => (0..a.len()).map(|i| i.to_string()).collect(),
        Some(J::String(s)) => (0..crate::js::len16(s)).map(|i| i.to_string()).collect(),
        _ => Vec::new(),
    }
}
/// `/^\d{4}-\d\d-\d\d$/`
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}
/// JS `String(n)` of a count
fn n_text(n: usize) -> String {
    n.to_string()
}

/// `readTypePack(textOrObject)`: the format check. Every refusal says where and why in plain words.
pub fn read_type_pack(input: &J) -> ReadPack {
    let mut errors: Vec<String> = Vec::new();
    macro_rules! bad {
        ($where_:expr, $why:expr) => {{
            let why: String = $why;
            if errors.len() < 40 {
                errors.push(format!("{}: {}", $where_, why));
            }
        }};
    }
    let parsed;
    let j: &J = if let J::String(s) = input {
        if crate::js::len16(s) > MAX_BYTES {
            return fail(&format!("file: {}", msg("big", &[])));
        }
        let head = crate::js::slice16(s, 4096);
        if head.chars().any(|c| matches!(c, '\u{0}'..='\u{8}' | '\u{e}'..='\u{1f}')) {
            return fail(&format!("file: {}", msg("nottext", &[])));
        }
        let body = s.strip_prefix('\u{feff}').unwrap_or(s);
        match crate::jsv::parse(body) {
            Some(v) => {
                parsed = v;
                &parsed
            }
            None => return fail(&format!("file: {}", msg("notjson", &[]))),
        }
    } else {
        input
    };
    let Some(top) = j.as_object() else { return fail(&format!("file: {}", msg("notobject", &[]))) };
    if top.get("format").and_then(J::as_str) != Some(TYPE_PACK_FORMAT) {
        return fail(&format!("format: {}", msg("format", &[("value", TYPE_PACK_FORMAT)])));
    }
    if top.get("version").and_then(J::as_f64) != Some(1.0) {
        return fail(&format!("version: {}", msg("version", &[])));
    }
    for k in top.keys() {
        if !TOP.contains(&k.as_str()) {
            bad!(k, msg("unknown", &[]));
        }
    }
    if top.contains_key("unit") && top.get("unit").and_then(J::as_str) != Some("mm") {
        bad!("unit", msg("unit", &[]));
    }
    if top.contains_key("made") && !is_date(&sstr(top.get("made"))) {
        bad!("made", msg("date", &[]));
    }
    let mut materials: Vec<J> = Vec::new();
    let mut mat_ids: HashSet<String> = HashSet::new();
    match top.get("materials") {
        Some(J::Array(list)) if list.len() > MAX_MATERIALS => bad!("materials", msg("many", &[("n", &n_text(MAX_MATERIALS))])),
        Some(J::Array(list)) => {
            for (i, m) in list.iter().enumerate() {
                let r: Result<J, String> = (|| {
                    for k in own_keys(Some(m)) {
                        if !MATERIAL_KEYS.contains(&k.as_str()) {
                            return Err(format!("{k} {}", msg("unknown", &[])));
                        }
                    }
                    let v = validate_material(m).map_err(|e| e.message)?;
                    let id = sval(get(&v, "id"));
                    if mat_ids.contains(&id) {
                        return Err(msg("idtwice", &[("id", &id)]));
                    }
                    mat_ids.insert(id);
                    Ok(v)
                })();
                match r {
                    Ok(v) => materials.push(v),
                    Err(e) => bad!(&format!("materials[{i}]"), e),
                }
            }
        }
        _ => bad!("materials", msg("list", &[])),
    }
    let mut types: Vec<J> = Vec::new();
    let mut keys: HashSet<String> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    match top.get("types") {
        Some(J::Array(list)) if list.len() > MAX_TYPES => bad!("types", msg("many", &[("n", &n_text(MAX_TYPES))])),
        Some(J::Array(list)) => {
            for (i, t_) in list.iter().enumerate() {
                let p = format!("types[{i}]");
                let Some(to) = t_.as_object() else {
                    bad!(&p, msg("object", &[]));
                    continue;
                };
                for k in to.keys() {
                    if !TYPE_KEYS.contains(&k.as_str()) {
                        bad!(&format!("{p}.{k}"), msg("unknown", &[]));
                    }
                }
                let Some(kind) = to.get("kind").and_then(J::as_str).filter(|k| ASSEMBLY_KINDS.iter().any(|a| a.name == *k)) else {
                    bad!(&format!("{p}.kind"), msg("kind", &[]));
                    continue;
                };
                let Some((cls, predefined)) = type_ifc(kind) else { continue };
                let ifc_class = to.get("ifc").and_then(|x| get(x, "class")).and_then(J::as_str);
                if ifc_class != Some(cls) {
                    bad!(&format!("{p}.ifc.class"), msg("ifc", &[("cls", cls)]));
                }
                let recipe = match validate_assembly(to.get("recipe").unwrap_or(&J::Null)) {
                    Ok(r) => r,
                    Err(e) => {
                        bad!(&format!("{p}.recipe"), e.message);
                        continue;
                    }
                };
                if assembly_kind(get(&recipe, "key")) != Some(kind) {
                    bad!(&format!("{p}.recipe.key"), msg("kindkey", &[("kind", kind)]));
                    continue;
                }
                let rkey = sval(get(&recipe, "key"));
                if keys.contains(&rkey) {
                    bad!(&format!("{p}.recipe.key"), msg("keytwice", &[("key", &rkey)]));
                    continue;
                }
                let rname = sval(get(&recipe, "name"));
                if names.contains(&rname.to_lowercase()) {
                    bad!(&format!("{p}.recipe.name"), msg("nametwice", &[("name", &rname)]));
                    continue;
                }
                keys.insert(rkey);
                names.insert(rname.to_lowercase());
                if let Some(layers) = get(&recipe, "layers").and_then(J::as_array) {
                    for (li, l) in layers.iter().enumerate() {
                        if get(l, "kind").and_then(J::as_str) == Some("material") {
                            let id = sval(get(l, "materialId"));
                            if !mat_ids.contains(&id) {
                                bad!(&format!("{p}.recipe.layers[{li}]"), msg("nomaterial", &[("id", &id)]));
                            }
                        }
                    }
                }
                let th = r3(type_total(&recipe));
                if let Some(x) = to.get("thickness") {
                    let ok = x.as_f64().is_some_and(|v| v.is_finite() && (v - th).abs() < 0.01);
                    if !ok {
                        bad!(&format!("{p}.thickness"), msg("thickness", &[("n", &crate::js::num_str(th))]));
                    }
                }
                let mut classification = Map::new();
                if let Some(c) = to.get("classification") {
                    match c.as_object() {
                        None => bad!(&format!("{p}.classification"), msg("object", &[])),
                        Some(cm) => {
                            for (s, c) in cm {
                                if !SYSTEM_IDS.contains(&s.as_str()) {
                                    bad!(&format!("{p}.classification.{s}"), msg("oneof", &[("list", &SYSTEM_IDS.join(", "))]));
                                    continue;
                                }
                                let code = clean_code(get(c, "code"));
                                if code.is_empty() {
                                    bad!(&format!("{p}.classification.{s}.code"), msg("required", &[]));
                                    continue;
                                }
                                classification.insert(s.clone(), json!({"code": code, "title": clean_title(get(c, "title"))}));
                            }
                        }
                    }
                }
                let mut out = Map::new();
                out.insert("kind".into(), kind.into());
                out.insert("ifc".into(), json!({"class": cls, "predefined": predefined}));
                out.insert("recipe".into(), recipe);
                out.insert("thickness".into(), crate::jsv::jnum(th));
                if !classification.is_empty() {
                    out.insert("classification".into(), J::Object(classification));
                }
                if to.get("guessed") == Some(&J::Bool(true)) {
                    out.insert("guessed".into(), J::Bool(true));
                }
                types.push(J::Object(out));
            }
        }
        _ => bad!("types", msg("list", &[])),
    }
    let mut families: Vec<J> = Vec::new();
    if let Some(f) = top.get("families") {
        match f {
            J::Array(list) if list.len() > FAMILY_LIBRARY_MAX => bad!("families", msg("many", &[("n", &n_text(FAMILY_LIBRARY_MAX))])),
            J::Array(list) => {
                for (i, fam) in list.iter().enumerate() {
                    let why = if fam.is_object() {
                        let r = read_family(fam);
                        if r.ok { None } else { Some(r.errors.first().map(|e| e.key.clone()).unwrap_or_default()) }
                    } else {
                        Some("fam.err.notfamily".to_string())
                    };
                    match why {
                        Some(w) => bad!(&format!("families[{i}]"), msg("family", &[("why", &w)])),
                        None => families.push(fam.clone()),
                    }
                }
            }
            _ => bad!("families", msg("list", &[])),
        }
    }
    let mut type_values: Vec<J> = Vec::new();
    if let Some(tv) = top.get("typeValues") {
        match tv {
            J::Array(list) if list.len() > MAX_VALUE_TYPES => bad!("typeValues", msg("many", &[("n", &n_text(MAX_VALUE_TYPES))])),
            J::Array(list) => {
                for (i, v) in list.iter().enumerate() {
                    // nothing is dropped quietly: an entry the app would not keep whole refuses the pack
                    let kept = list_type_values(&clean_type_values(Some(&J::Array(vec![v.clone()])))).into_iter().next();
                    let whole = kept.as_ref().filter(|k| {
                        let n_in = get(v, "values").and_then(J::as_array).map(Vec::len);
                        let kept_vals: Vec<TypeValue> = k["values"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .map(|x| TypeValue { name: sval(x.get("name")), expr: sval(x.get("expr")), unit: sval(x.get("unit")) })
                                    .collect()
                            })
                            .unwrap_or_default();
                        n_in.is_some_and(|n| n <= MAX_VALUES && n == kept_vals.len())
                            && values_problem(k["kind"].as_str().unwrap_or(""), &kept_vals).is_none()
                    });
                    match whole {
                        Some(k) => type_values.push(k.clone()),
                        None => bad!(&format!("typeValues[{i}]"), msg("values", &[])),
                    }
                }
            }
            _ => bad!("typeValues", msg("list", &[])),
        }
    }
    if types.is_empty() && families.is_empty() && type_values.is_empty() && errors.is_empty() {
        bad!("types", msg("empty", &[]));
    }
    if !errors.is_empty() {
        return ReadPack { ok: false, pack: None, errors };
    }
    let mut pack = Map::new();
    pack.insert("format".into(), TYPE_PACK_FORMAT.into());
    pack.insert("version".into(), 1.into());
    pack.insert("name".into(), text(&sval(top.get("name")), 120).into());
    pack.insert("made".into(), if top.contains_key("made") { sstr(top.get("made")) } else { String::new() }.into());
    pack.insert("unit".into(), "mm".into());
    pack.insert("materials".into(), J::Array(materials));
    pack.insert("types".into(), J::Array(types));
    if !families.is_empty() {
        pack.insert("families".into(), J::Array(families));
    }
    if !type_values.is_empty() {
        pack.insert("typeValues".into(), J::Array(type_values));
    }
    ReadPack { ok: true, pack: Some(J::Object(pack)), errors: Vec::new() }
}
