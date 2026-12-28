//! corner-meet-words.js and rim-corners-words.js (0.17.0) against the JS:
//! `node tests/corner_words_oracle.mjs <partcraft-0.17.0>/app > tests/data/corner_words_oracle.json`; every case is replayed.

mod common;

use cc_part::corner_meet_words as c;
use cc_part::i18n::F;
use cc_part::jv;
use cc_part::rim_corners_words as r;
use common::compare;
use serde_json::Value;

const DATA: &str = include_str!("data/corner_words_oracle.json");

fn vars_of(v: &Value) -> Vec<(String, F)> {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, x)| {
                    let f = match x {
                        Value::Number(n) => F::N(n.as_f64().unwrap_or(f64::NAN)),
                        other => F::S(other.as_str().unwrap_or_default().to_string()),
                    };
                    (k.clone(), f)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn corner_words_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, case) in cases.iter().enumerate() {
        let op = jv::s(case, "op");
        let g = &case["args"];
        let owned = vars_of(&g["vars"]);
        let vars: Vec<(&str, F)> = owned.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let got: Result<Value, String> = match op {
            "cornerWords" => Ok(Value::String(c::corner_words(jv::s(g, "key"), &vars))),
            "rimWords" => Ok(Value::String(r::rim_words(jv::s(g, "key"), &vars))),
            "cornerWordsTable" => {
                Ok(Value::Object(c::CORNER_MEET_WORDS.iter().map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string()))).collect()))
            }
            "rimWordsTable" => {
                Ok(Value::Object(r::RIM_CORNER_WORDS.iter().map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string()))).collect()))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &case["out"], got, &mut bad, &mut missing);
    }
    eprintln!("corner_words: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
