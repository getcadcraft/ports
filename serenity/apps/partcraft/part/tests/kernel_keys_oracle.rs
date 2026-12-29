//! kernel.js (0.17.0) `prefixKeys` against the JS: `tests/kernel_keys_oracle.mjs` ran it under node (the real picture-params, path-joined,
//! fill-surfaces and pattern-values readers' answers are recorded per part and handed to the Rust as the outside keys):
//! `node tests/kernel_keys_oracle.mjs <partcraft-0.17.0>/app > tests/data/kernel_keys_oracle.json`.

mod common;

use cc_part::jv;
use cc_part::kernel_keys::{OutsideKeys, prefix_keys};
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/kernel_keys_oracle.json");

fn case(a: &Value) -> Result<Value, String> {
    let mut part = a["part"].clone();
    let rec = &a["ext"];
    let pick = |k: &str, key: &str| rec[k][key].as_str().unwrap_or("?").to_string();
    let picture = |_: &Value, name: &str| pick("picture", name);
    let curves = |_: &Value, v: &Value| pick("curves", &jv::stringify(v));
    let surfaces = |_: &Value, v: &Value| pick("surfaces", &jv::stringify(v));
    let values = |_: &Value, f: &Value| pick("values", f["id"].as_str().unwrap_or(""));
    let ext = OutsideKeys { picture: &picture, curves: &curves, surfaces: &surfaces, values: &values };
    let keys = prefix_keys(&mut part, &ext);
    let solved: Vec<Value> = jv::arr(part.get("features")).iter().filter(|f| f["type"] == "sketch").map(|f| f["sketch"].clone()).collect();
    Ok(json!({"keys": keys, "solved": solved}))
}

#[test]
fn prefix_keys_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        compare(i, "prefixKeys", &c["out"], case(&c["args"]), &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(10)]);
    assert!(cases.len() >= 25, "{} cases", cases.len());
}
