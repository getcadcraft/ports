//! hardware.js (0.17.0) magnetGeometry (shape and turn), magnetFacts and the magnet pocket's problem against the JS: `node
//! tests/hardware_magnet_oracle.mjs <partcraft-0.17.0>/app > tests/data/hardware_magnet_oracle.json`; every case is replayed.

mod common;

use cc_part::hardware as h;
use cc_part::jv;
use common::compare;
use serde_json::Value;

const DATA: &str = include_str!("data/hardware_magnet_oracle.json");

#[test]
fn the_magnet_pocket_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let f = &c["args"]["f"];
        let got: Result<Value, String> = match op {
            "magnetGeometry" => Ok(h::magnet_geometry_17(f)),
            "magnetFacts" => Ok(h::magnet_facts_17(f)),
            "problem" => match h::hardware_problem(f) {
                Ok(p) => Ok(p.map_or(Value::Null, |p| p.to_json())),
                Err(e) => Err(format!("unported {e:?}")),
            },
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(20).collect::<Vec<_>>());
    eprintln!("hardware_magnet: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}
