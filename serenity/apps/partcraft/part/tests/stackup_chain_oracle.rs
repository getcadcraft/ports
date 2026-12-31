//! stackup.js (0.17.0) chains with turns against the JS: `node tests/oracle_js/stackup_chain.mjs <partcraft-0.17.0>/app > tests/data/stackup_chain_oracle.json`.
//! Twenty stacks (hand case, three-dimensional with swings and turns, planar, with specs and margins, fixed, long) made by the JS reader:
//! the chain's inputs and exact ends, `analyzeChain`, `analyzeVector` with turns, `inputTable`, `guaranteedRange` over directions and
//! margins, `unturn`; floats to 1e-9.

mod p1common;

use cc_part::jv;
use cc_part::stackup::{analyze_vector, is_vector};
use cc_part::stackup_chain::*;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/stackup_chain_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

#[test]
fn stackup_chain_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut chains, mut ranges) = (0, 0);
    for c in root["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        if c.get("missing").is_some() {
            continue;
        }
        let s = &c["stack"];
        let at = |what: &str| format!("{name} {what}");
        if is_vector(s) != c["isVector"].as_bool().unwrap_or(false) {
            bad.push(at("isVector"));
        }
        if has_angles(s) != c["hasAngles"].as_bool().unwrap_or(false) {
            bad.push(at("hasAngles"));
        }
        same(&c["chainInputs"], &Value::Array(chain_inputs(s)), &at("chainInputs"), &mut bad);
        same(&c["endNominal"], &jv::nums(&chain_end(s, None)), &at("endNominal"), &mut bad);
        for e in c["ends"].as_array().expect("ends") {
            let vals: Vec<f64> = e["v"].as_array().map_or(vec![], |a| a.iter().map(num).collect());
            same(&e["end"], &jv::nums(&chain_end(s, Some(&vals))), &at("end"), &mut bad);
        }
        if let Some(w) = c["analyzeChain"].get("v") {
            chains += 1;
            same(w, &analyze_chain(s), &at("analyzeChain"), &mut bad);
        }
        if let Some(w) = c["analyzeVector"].get("v") {
            same(w, &analyze_vector(s), &at("analyzeVector"), &mut bad);
            if let Some(t) = c["inputTable"].get("v") {
                same(t, &Value::Array(input_table(s, w)), &at("inputTable"), &mut bad);
            }
        }
        for r in c["ranges"].as_array().expect("ranges") {
            let mg = if r["mg"] == "undef" || r["mg"].is_null() { f64::NAN } else { num(&r["mg"]) };
            let g = guaranteed_range(s, v3(&r["d"]), mg).to_json();
            if let Some(w) = r["want"].get("v") {
                ranges += 1;
                same(w, &g, &at(&format!("range {} {}", r["d"], r["mg"])), &mut bad);
            }
        }
        for u in c["unturn"].as_array().expect("unturn") {
            let got = unturn(s, u["id"].as_str().unwrap_or(""), v3(&u["v"]));
            if let Some(w) = u["want"].get("v") {
                same(w, &json!(got), &at(&format!("unturn {} {}", u["id"], u["v"])), &mut bad);
            }
        }
    }
    assert!(chains >= 18 && ranges >= 100, "{chains} chains, {ranges} ranges");
    report("stackup chains", &bad);
}
