//! plainbearing.js (0.17.0) against the JS:
//! `node tests/plainbearing_oracle.mjs <partcraft-0.17.0>/app > tests/data/plainbearing_oracle.json`; every case is replayed (floats 1e-9).

mod common;

use cc_part::jv;
use cc_part::plainbearing as pb;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/plainbearing_oracle.json");

#[test]
fn plain_bearing_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let f = &c["f"];
        let got: Result<Value, String> = match op {
            "plainGeometry" => Ok(pb::plain_geometry(f).to_json()),
            "plainSections" => {
                Ok(json!(pb::plain_sections(f).map(|s| s.iter().map(|p| [jv::num(p[0]), jv::num(p[1])]).collect::<Vec<_>>())))
            }
            "plainProblem" => Ok(pb::plain_problem(f).map_or(Value::Null, |(k, v)| if v.is_null() { json!([k]) } else { json!([k, v]) })),
            "plainFacts" => Ok(pb::plain_facts(f)),
            "plainSizeOf" => Ok(json!(pb::plain_size_of(f))),
            "plainSizeId" => {
                let s = jv::arr(f.get("s"));
                Ok(json!(pb::plain_size_id(&[
                    jv::n(&json!({"a": s[0]}), "a"),
                    jv::n(&json!({"a": s[1]}), "a"),
                    jv::n(&json!({"a": s[2]}), "a")
                ])))
            }
            "consts" => Ok(
                json!({"PLAIN_MIN_GAP": pb::PLAIN_MIN_GAP, "PLAIN_MIN_BEHIND": pb::PLAIN_MIN_BEHIND, "PLAIN_DEFAULTS": pb::plain_defaults(), "PLAIN_SIZES": pb::PLAIN_SIZES}),
            ),
            "usesPlainBearing" => Ok(json!(pb::uses_plain_bearing(f))),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
