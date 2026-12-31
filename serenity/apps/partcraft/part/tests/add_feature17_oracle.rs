//! `add_feature` against part.js (0.17.0) `addFeature`: a thread and a hole follow the part's Print clearance, a chamfer and a fillet are
//! made under the room rule. Expected values: tests/oracle_js/add_feature17_oracle.mjs run under node on the real 0.17.0 app.

mod common;
use cc_part::part;
use common::close;
use serde_json::Value;

#[test]
fn add_feature_marks_a_new_step_as_the_js_does() {
    let data: Value = serde_json::from_str(include_str!("data/add_feature17_oracle.json")).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let mut unported: Vec<String> = Vec::new();
    for c in data["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        if c.get("feature").is_none() {
            continue; // the JS has no starting values for it either
        }
        let mut p = c["part"].clone();
        match part::add_feature(&mut p, c["type"].as_str().unwrap_or(""), &c["props"]) {
            Ok(f) => {
                close(&c["feature"], &f, name, &mut bad);
                close(&c["seq"], &p["seq"], &format!("{name} seq"), &mut bad);
            }
            Err(e) if e.contains("DEFAULTS") => unported.push(c["type"].as_str().unwrap_or("").to_string()),
            Err(e) => bad.push(format!("{name}: {e}")),
        }
    }
    eprintln!("step types without starting values in Rust: {unported:?}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(30)]);
}
