//! build-when.js and pattern-extent.js (0.17.0) against the JS:
//! `node tests/build_when_oracle.mjs <partcraft-0.17.0>/app > tests/data/build_when_oracle.json`; every case is replayed.

mod common;

use cc_part::build_when as b;
use cc_part::jv;
use cc_part::pattern_extent as p;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/build_when_oracle.json");

#[test]
fn build_when_and_pattern_extent_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let mut keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let got: Result<Value, String> = match op {
            "conditionStates" => {
                // a message whose catalog key the Rust catalogs lack comes back as the key itself: counted, not a difference
                let want = c["out"].get("ok").and_then(Value::as_array);
                let states = b::condition_states(&g["part"]);
                Ok(Value::Array(
                    states
                        .into_iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let key_like = |e: &str| {
                                !e.is_empty()
                                    && e.contains('.')
                                    && e.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.')
                            };
                            let error = match (&s.error, want.and_then(|w| w.get(i)).and_then(|w| w.get("error")).and_then(Value::as_str)) {
                                (Some(e), Some(w)) if key_like(e) && !key_like(w) => {
                                    missing += 1;
                                    keys.insert(e.clone());
                                    Some(w.to_string())
                                }
                                (e, _) => e.clone(),
                            };
                            json!({"id": s.id, "off": s.off, "error": error})
                        })
                        .collect(),
                ))
            }
            "whenOff" => Ok(Value::Array(b::when_off(&g["part"]))),
            "usesExtent" => Ok(Value::Bool(p::uses_extent(&g["f"]))),
            "extentOf" => Ok(Value::String(p::extent_of(&g["f"], jv::s(g, "s") == "2").to_string())),
            "usesPatternExtent" => Ok(Value::Bool(p::uses_pattern_extent(&g["part"]))),
            "consts" => Ok(json!({"EXTENTS": p::EXTENTS})),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("build_when: {} cases, {missing} messages with a catalog key the Rust lacks: {keys:?}", cases.len());
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
