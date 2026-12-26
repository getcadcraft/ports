//! `cleanLibrary` (profiles.js) against the JS run under node. Oracle data: tests/data/clean_library_oracle.json, made with
//! `node cl.mjs` (a script that imports app/profiles.js and cleans 10 stored lists: not lists, junk entries, names that differ
//! only in case, catalog names, bad sizes, every shape, 260 entries).

use cc_detail::profiles::clean_library;
use serde_json::Value;

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(f64::NAN) - y.as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9,
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn stored_libraries_are_cleaned() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/clean_library_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 10);
    for r in &rows {
        let got = clean_library(&r["c"]);
        let want = r["v"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{}", r["c"].to_string().chars().take(80).collect::<String>());
        for (g, w) in got.iter().zip(&want) {
            assert!(same(g, w), "{g} vs {w}");
        }
    }
}
