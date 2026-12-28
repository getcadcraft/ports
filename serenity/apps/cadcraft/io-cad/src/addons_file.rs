//! addons-file.js (CadCraft 0.17.0): which add-ons (`doc.meta.addons`, id → version text) a drawing was made with, kept in an unused
//! block CADCRAFT_ADDONS whose POINTs carry one JSON record as CADCRAFT xdata ("CCADDONS:<n>:<piece>").
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::doc::Doc;
use cc_cad::entity::Obj;
use cc_cad::js;
use cc_cad_geom::geom::js_keys;
use serde_json::Value;

use crate::cc_chunks;

pub const ADDONS_BLOCK: &str = "CADCRAFT_ADDONS";
const PAYLOAD: &str = "cadcraft-addons";
const MAX_TEXT: usize = 200_000;

/// `isAddonsBlock(name)`
pub fn is_addons_block(name: &str) -> bool {
    name.to_uppercase() == ADDONS_BLOCK
}

/// `/^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/`
fn id_ok(s: &str) -> bool {
    let n = s.len();
    s.is_ascii()
        && (1..=80).contains(&n)
        && s.bytes().enumerate().all(|(i, b)| b.is_ascii_alphanumeric() || (i > 0 && matches!(b, b'.' | b'_' | b'-')))
}

/// `cleanAddons(obj)`: id → version text (printable ASCII, at most 40 characters), at most 200 ids; None when none is left.
pub fn clean_addons(obj: &Value) -> Option<Obj> {
    let o = obj.as_object()?;
    let mut out = Obj::new();
    for id in js_keys(o).into_iter().take(200) {
        if !id_ok(id) {
            continue;
        }
        let s = match o.get(id) {
            None | Some(Value::Null) => String::new(),
            Some(v) => js::to_js_string(v),
        };
        let t: String = s.chars().filter(|c| (' '..='~').contains(c)).take(40).collect();
        out.insert(id.clone(), Value::String(t));
    }
    if out.is_empty() { None } else { Some(out) }
}

/// `addonsPayload(doc)`: the POINT texts (one string each) that carry the add-on list, or None when there is none.
pub fn addons_payload(doc: &Doc) -> Option<Vec<Vec<String>>> {
    let a = clean_addons(doc.meta.get("addons")?)?;
    let mut top = Obj::new();
    top.insert("format".into(), PAYLOAD.into());
    top.insert("version".into(), 1.into());
    top.insert("addons".into(), Value::Object(a));
    let text = js::json_stringify(&Value::Object(top));
    Some(cc_chunks::pieces("CCADDONS:", &text).into_iter().map(|p| vec![p]).collect())
}

/// `addonsFromPayload(ents)`: the add-on list an entity list carries, or None.
pub fn addons_from_payload(ents: &[Value]) -> Option<Obj> {
    let parts = cc_chunks::parts(ents, "CCADDONS:");
    if parts.is_empty() {
        return None;
    }
    let text: String = parts.concat();
    if text.encode_utf16().count() > MAX_TEXT {
        return None;
    }
    let o = cc_chunks::record(&text, PAYLOAD)?;
    clean_addons(o.get("addons")?)
}

/// `Object.keys(v)` of an object or array (and of a string when `strings`: its UTF-16 indices); nothing for the rest.
fn keys_of(v: &Value, strings: bool) -> Vec<String> {
    match v {
        Value::Object(o) => js_keys(o).into_iter().cloned().collect(),
        Value::Array(a) => (0..a.len()).map(|i| i.to_string()).collect(),
        Value::String(s) if strings => (0..s.encode_utf16().count()).map(|i| i.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// `addonIdsIn(doc)`: the add-on ids a drawing names: the list kept with it, and the application names of the extended data on its
/// entities (model, then each layout), lower-cased; only well-formed ids.
pub fn addon_ids_in(doc: &Doc) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if !ids.contains(&s) {
            ids.push(s);
        }
    };
    // `Object.keys(doc?.meta?.addons || {})`: an array's or a string's keys are its indices
    if let Some(a) = doc.meta.get("addons").filter(|v| js::truthy(Some(v))) {
        for k in keys_of(a, true) {
            add(k);
        }
    }
    let mut scan = |it: &mut dyn Iterator<Item = &cc_cad::entity::Entity>| {
        for e in it {
            if let Some(x) = e.extra.get("xd") {
                for k in keys_of(x, false) {
                    add(k.to_lowercase());
                }
            }
        }
    };
    scan(&mut doc.model());
    for l in &doc.layouts {
        scan(&mut doc.space_entities(l.space));
    }
    ids.into_iter().filter(|s| id_ok(s)).collect()
}
