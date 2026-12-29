//! ifc-native.js (0.7.1) pure functions against the module run under Node: `hash64`, `hash64Parts`, `entityNumbers`, `diffElements`,
//! `decide` and `reconcile` (the file-reading ones need an IFC reader and compression and are not here). Oracle: the script reads the
//! module's text, takes its imports off and runs these functions (`APP=<0.17.0 app folder> node --import ./loader.mjs in_oracle.mjs`).
mod oracle_util;
use cc_civil::ifc_native::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/ifc_native_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn some(v: &Value) -> Option<&Value> {
    (!v.is_null()).then_some(v)
}

#[test]
fn hashes_are_the_javascripts() {
    let o = oracle();
    for w in list(&o["hash"]) {
        assert_eq!(w[1].as_str(), Some(hash64(w[0].as_str().unwrap_or("")).as_str()), "hash64 {}", w[0]);
    }
    for w in list(&o["parts"]) {
        let parts: Vec<String> = list(&w[0]).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect();
        let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
        assert_eq!(w[1].as_str(), Some(hash64_parts(&refs).as_str()), "hash64Parts {}", w[0]);
        assert_eq!(w[2].as_str(), Some(hash64_parts(&refs).as_str()), "hash64Parts = hash64 of the joined text {}", w[0]);
    }
}

#[test]
fn entity_numbers_sum_what_an_entity_reaches() {
    let o = oracle();
    let map = |id: f64| -> (f64, f64) {
        match id as i64 {
            12 => (10.0, 2.0),
            13 => (-1.5, 1.0),
            1 => (3.0, 3.0),
            5 => (0.25, 1.0),
            3 => (7.0, 1.0),
            _ => (0.0, 0.0),
        }
    };
    for w in list(&o["num"]) {
        let line = w["line"].as_str().unwrap_or("");
        let (s, e) = if line == "window" { (2, 8) } else { (0, line.len()) };
        let text = if line == "window" { "(1,22,333,4444)" } else { line };
        let got = entity_numbers(text.as_bytes(), s, e, &mut |id| map(id));
        match (got, w["r"].get("err").and_then(Value::as_str)) {
            (Err(m), Some(want)) => assert_eq!(m, want, "{line}"),
            (Err(m), None) => panic!("{line}: {m}"),
            (Ok(_), Some(want)) => panic!("{line}: read, the JavaScript failed with {want}"),
            (Ok((sum, n)), None) => {
                assert_same(&w["r"], &json!({ "sum": sum, "n": n }), line);
            }
        }
    }
}

#[test]
fn diffs_decisions_and_reconciliations_match_the_javascript() {
    let o = oracle();
    for (i, w) in list(&o["diff"]).iter().enumerate() {
        assert_same(&w["r"], &diff_elements(some(&w["native"]), &w["current"]), &format!("diffElements {i}"));
    }
    let cases = list(&o["decide"]);
    assert!(cases.len() >= 20);
    for (i, w) in cases.iter().enumerate() {
        assert_same(&w["r"], &decide(some(&w["ifc"]), some(&w["json"])), &format!("decide {i}"));
    }
    for w in list(&o["reconcile"]) {
        let reads = list(&w["reads"]);
        assert_same(&w["r"], &reconcile(w["obj"].clone(), &w["diff"], &reads), &format!("reconcile {}", w["name"]));
    }
}
