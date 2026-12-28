//! powerline/pack.js (0.17.0): rule set + library packs. A pack is one JSON file (`.cclinepack.json`): a rule set (load
//! cases, limits, clearances, spacing) and a library (conductors, cables, supports, equipment, trench types) that people
//! make for their country, network operator or company and share. Nothing tied to one country is built in, and every
//! pack says it is to be checked against the standard that applies.
//!
//! [`write_pack`] gives the file's object; [`read_pack`] reads an untrusted one (a plain rule set or a plain library is
//! read too: the part it lacks comes back empty). Library rows that are not objects are left out of a written pack (the
//! JS would stop on them).

use serde_json::{Map, Value};

use crate::i18n::{self, F};
use crate::js::{self, truthy};
use crate::powerline_library as lib;
use crate::powerline_model::{clean_rules, str_of};

pub const PACK_FORMAT: &str = "cadcraft-line-pack";
pub const PACK_VERSION: f64 = 1.0;

/// `spdx(v)`: a licence id of 1 to 40 letters, digits and `.+-`, else `CC0-1.0`.
pub fn spdx(v: Option<&Value>) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-')) => {
            s.to_string()
        }
        _ => "CC0-1.0".to_string(),
    }
}
fn or_unnamed(s: String) -> String {
    if s.is_empty() { i18n::t0("pl.pack.unnamed") } else { s }
}

/// `writePack({ name, region, description, author, license, rules, items })`: the file's object.
pub fn write_pack(args: &Value) -> Value {
    let g = |k: &str| args.get(k);
    let items: Vec<Map<String, Value>> = js::arr(g("items")).iter().filter_map(|x| x.as_object().cloned()).collect();
    let name = or_unnamed(str_of(g("name"), 80));
    let name_arg = Value::String(str_of(g("name"), 80));
    crate::jo! {
        "format" => PACK_FORMAT, "version" => PACK_VERSION, "name" => name, "region" => str_of(g("region"), 80), "description" => str_of(g("description"), 1000),
        "author" => str_of(g("author"), 80), "license" => spdx(g("license")), "checkAgainst" => i18n::t0("pl.pack.check"),
        "rules" => clean_rules(g("rules").unwrap_or(&Value::Null)), "library" => lib::library_to_json(&items, Some(&name_arg), None),
    }
}

fn not_pack() -> Value {
    crate::jo! { "ok" => false, "notes" => Value::Array(vec![crate::jo! { "why" => i18n::t0("pl.pack.notpack") }]) }
}

/// `readPack(obj)` (untrusted): `{ ok, name, region, description, author, license, rules, items, notes }`; `ok` is
/// false (with `notes[0].why`) when it is not a pack.
pub fn read_pack(obj: &Value) -> Value {
    if !obj.is_object() {
        return not_pack();
    }
    let g = |k: &str| obj.get(k);
    let items_json = |items: &[Map<String, Value>]| Value::Array(items.iter().map(|m| Value::Object(m.clone())).collect());
    let format = js::as_str(g("format"));
    if format == Some(PACK_FORMAT) {
        if g("version").and_then(Value::as_f64) != Some(PACK_VERSION) {
            let v = js::string_of(g("version"));
            return crate::jo! { "ok" => false, "notes" => Value::Array(vec![crate::jo! { "why" => i18n::t("pl.pack.version", &[("v", F::S(v))]) }]) };
        }
        let (items, notes) = if truthy(g("library")) { lib::read_library(g("library").unwrap_or(&Value::Null)) } else { (vec![], vec![]) };
        return crate::jo! {
            "ok" => true, "name" => or_unnamed(str_of(g("name"), 80)), "region" => str_of(g("region"), 80), "description" => str_of(g("description"), 1000),
            "author" => str_of(g("author"), 80), "license" => spdx(g("license")), "rules" => (if truthy(g("rules")) { clean_rules(g("rules").unwrap_or(&Value::Null)) } else { Value::Null }),
            "items" => items_json(&items), "notes" => Value::Array(notes),
        };
    }
    if format == Some("cadcraft-line-rules") || (truthy(g("cases")) && truthy(g("clearances"))) {
        let rules = clean_rules(if truthy(g("rules")) { g("rules").unwrap_or(obj) } else { obj });
        return crate::jo! {
            "ok" => true, "name" => rules.get("name").cloned(), "region" => "", "description" => "", "author" => "", "license" => "CC0-1.0", "rules" => rules,
            "items" => Value::Array(vec![]), "notes" => Value::Array(vec![]),
        };
    }
    if format == Some("cadcraft-lines") {
        let (items, notes) = lib::read_library(obj);
        return crate::jo! {
            "ok" => true, "name" => or_unnamed(str_of(g("name"), 80)), "region" => "", "description" => str_of(g("description"), 1000), "author" => "", "license" => "CC0-1.0",
            "rules" => Value::Null, "items" => items_json(&items), "notes" => Value::Array(notes),
        };
    }
    not_pack()
}
