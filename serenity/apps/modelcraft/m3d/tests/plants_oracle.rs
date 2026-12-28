//! JS-oracle tests for `cc_m3d::plants` (plants/plants.js of the 0.17.0 tree, run under Node) and for `lencalc::nfd` (against
//! `String.prototype.normalize('NFD')`). Each case in `data/plants_oracle.json` is one call of the JavaScript with its result
//! (or the message of the error it threw); the Rust result must be equal, key for key and in the same key order, numbers to 1e-9.
//! The JavaScript's private helpers (`cleanNames`, `cleanSupply`, `cleanSupplies`, `cleanV2`, `pickList`, `slug`, `clean`) were
//! exported from a copy of the file for the run. Made with
//!   node mkcopy.mjs plants/plants.js cleanNames,cleanSupply,cleanSupplies,cleanV2,pickList,slug,clean
//!   node oracle_plants.mjs > tests/data/plants_oracle.json
//! (`mkcopy.mjs` writes the copy `oracle_plants.mjs` imports; the expected values are what Node printed.)

use cc_m3d::lencalc::nfd;
use cc_m3d::plants::*;
use serde_json::{Value, json};
use std::collections::HashSet;

const ORACLE: &str = include_str!("data/plants_oracle.json");
const TOL: f64 = 1e-9;

/// Equal in both directions, objects with the same keys in the same order, numbers to `TOL`.
fn same(path: &str, a: &Value, b: &Value) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= TOL * x.abs().max(1.0) { Ok(()) } else { Err(format!("{path}: expected {x}, got {y}")) }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: expected {} items, got {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().try_for_each(|(i, (p, q))| same(&format!("{path}[{i}]"), p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            let (kx, ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            if kx != ky {
                return Err(format!("{path}: expected keys {kx:?}, got {ky:?}"));
            }
            x.iter().try_for_each(|(k, p)| same(&format!("{path}.{k}"), p, y.get(k).unwrap_or(&Value::Null)))
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{path}: expected {a}, got {b}")),
    }
}

fn arg(c: &Value, i: usize) -> Value {
    c["args"].get(i).cloned().unwrap_or(Value::Null)
}
fn strs(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn opt(v: &Value) -> Option<&Value> {
    if v.is_null() { None } else { Some(v) }
}
fn ids(v: &Value) -> Option<HashSet<String>> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
}
fn cleaned(c: Cleaned) -> Value {
    json!({ "sp": c.sp.unwrap_or(Value::Null), "why": c.why.map_or(Value::Null, Value::String) })
}

/// The Rust result of one case as the JavaScript's `{ ok }` or `{ err }` record.
fn run(c: &Value) -> Value {
    let op = c["op"].as_str().unwrap_or("");
    let a0 = arg(c, 0);
    let ok = |v: Value| json!({ "ok": v });
    match op {
        "slug" => ok(json!(slug_of(&a0))),
        "clean" => ok(json!(clean(opt(&a0), arg(c, 1).as_u64().unwrap_or(0) as usize))),
        "pickList" => {
            let set: &[&str] = if arg(c, 1) == json!("light") { &LIGHT } else { &SOILS };
            ok(json!(pick_list(opt(&a0), set)))
        }
        "cleanNames" => ok(clean_names(opt(&a0))),
        "cleanSupply" => ok(clean_supply(&a0).unwrap_or(Value::Null)),
        "cleanSupplies" => ok(Value::Array(clean_supplies(opt(&a0)))),
        "cleanV2" => ok(Value::Object(clean_v2(&a0))),
        "cleanSpecies" => ok(cleaned(clean_species(&a0, ids(&arg(c, 1)).as_ref()))),
        "patchSpecies" => {
            let (sp, why) = patch_species(&a0, &arg(c, 1));
            ok(json!({ "sp": sp, "why": why }))
        }
        "duplicateSpecies" => ok(Value::Array(duplicate_species(&strs(&a0), arg(c, 1).as_str().unwrap_or("")))),
        "readPlants" => match read_plants(&a0) {
            Ok(r) => ok(json!({ "library": r.library, "notes": r.notes })),
            Err(e) => json!({ "err": e.message() }),
        },
        "usesV2" => ok(json!(uses_v2(&strs(&a0)))),
        "cultivarOf" => ok(cultivar_of(&a0, arg(c, 1).as_str().unwrap_or("")).cloned().unwrap_or(Value::Null)),
        "suppliesOf" => ok(Value::Array(supplies_of(&a0, arg(c, 1).as_str().unwrap_or("")).to_vec())),
        "supplyOf" => {
            ok(supply_of(&a0, arg(c, 1).as_str().unwrap_or(""), arg(c, 2).as_str().unwrap_or("")).cloned().unwrap_or(Value::Null))
        }
        "supplyLabel" => {
            let w = arg(c, 1);
            let words: Vec<(String, String)> = w
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
                .unwrap_or_default();
            let words: Vec<(&str, &str)> = words.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            ok(json!(supply_label(opt(&a0), &words)))
        }
        "densityToSpacing" => {
            let p = arg(c, 1);
            ok(density_to_spacing(a0.as_f64().unwrap_or(f64::NAN), p.as_str().unwrap_or("triangular")).map_or(Value::Null, |x| json!(x)))
        }
        "readPlantsMany" => {
            let many = json!({ "format": "cadcraft-plants", "version": 1, "name": "T", "sources": [{ "id": "seed", "text": "Seed list" }],
                "species": (0..20003).map(|i| json!({ "botanical": format!("Sp {i}"), "type": if i % 7 == 0 { "bad" } else { "grass" },
                    "size": { "mature": { "h": 1, "s": 1 } }, "key": format!("k{}", i % 3000) })).collect::<Vec<_>>() });
            match read_plants(&many) {
                Ok(r) => {
                    let sp = r.library["species"].as_array().cloned().unwrap_or_default();
                    let key = |i: usize| sp.get(i).map_or(Value::Null, |s| s["key"].clone());
                    ok(json!({ "notes": r.notes.iter().take(6).collect::<Vec<_>>(), "nnotes": r.notes.len(), "n": sp.len(),
                        "keys": [key(0), key(1), key(2999), key(3000), key(sp.len().saturating_sub(1))], "version": r.library["version"] }))
                }
                Err(e) => json!({ "err": e.message() }),
            }
        }
        other => json!({ "err": format!("unknown op {other}") }),
    }
}

#[test]
fn nfd_matches_node_normalize() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let list = o["nfd"].as_array().cloned().unwrap_or_default();
    assert!(list.len() > 150, "{}", list.len());
    for t in &list {
        let (i, e) = (t["in"].as_str().unwrap_or(""), t["out"].as_str().unwrap_or(""));
        assert_eq!(nfd(i), e, "NFD of {i:?}");
    }
}

#[test]
fn plants_match_javascript_case_for_case() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 500, "{}", cases.len());
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let got = run(c);
        if let Err(d) = same(&format!("case {n} {op}"), &c["r"], &got) {
            panic!("{d}\nargs: {}", c["args"].to_string().chars().take(400).collect::<String>());
        }
        *by.entry(op.to_string()).or_insert(0) += 1;
    }
    for op in [
        "cleanSpecies",
        "cleanV2",
        "readPlants",
        "cleanSupply",
        "supplyLabel",
        "patchSpecies",
        "duplicateSpecies",
        "usesV2",
        "supplyOf",
        "suppliesOf",
        "cultivarOf",
        "densityToSpacing",
        "pickList",
        "cleanNames",
        "cleanSupplies",
    ] {
        assert!(by.get(op).copied().unwrap_or(0) >= 5, "{op}: {by:?}");
    }
}
