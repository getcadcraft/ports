//! `steelUsd` (usd-detailcraft.js) against the JS run under node. Oracle data: tests/data/steel_usd_oracle.json, made with
//! `node su.mjs` (a script that imports app/model.js, build.js, marks.js and usd-detailcraft.js, builds a column, a beam, a rafter and
//! a tube column with a cope, an end plate and a mitre, and writes the `usda` text, the report and the state).

use cc_detail::build::build;
use cc_detail::marks::mark_parts;
use cc_detail::steel_usd::steel_usd;
use cc_detail::store::State;
use serde_json::Value;

#[test]
fn usda_matches() {
    let o: Value = serde_json::from_str(include_str!("data/steel_usd_oracle.json")).unwrap_or(Value::Null);
    let state = State::from_value(o["state"].clone());
    let built = build(&state).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(built.parts.len() as u64, o["parts"].as_u64().unwrap_or(0));
    let marks = mark_parts(&built, 1.0, false);
    let (data, report) = steel_usd(&built, Some(&marks), "usda", "demo").unwrap_or_else(|e| panic!("{e}"));
    let got = String::from_utf8(data).unwrap_or_default();
    let want = o["text"].as_str().unwrap_or("");
    assert_eq!(report.parts as u64, o["report"]["parts"].as_u64().unwrap_or(99));
    assert_eq!(report.assemblies as u64, o["report"]["assemblies"].as_u64().unwrap_or(99));
    assert_eq!(report.notes, vec!["bolts"]);
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    for (i, (a, b)) in g.iter().zip(&w).enumerate() {
        assert_eq!(a, b, "line {}", i + 1);
    }
    assert_eq!(g.len(), w.len());
}
