//! own-section.js (0.17.0) against the JS: `tests/own_section_oracle.mjs` ran `cleanName`, `cleanOwn`, `ownFromSketch`, `loadOwn` and
//! `saveOwn` under node on good and hostile inputs:
//! `node tests/own_section_oracle.mjs <partcraft-0.17.0>/app > tests/data/own_section_oracle.json`.

mod common;

use cc_part::own_section as os;
use common::compare;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/own_section_oracle.json");

#[derive(Default)]
struct Mem {
    m: HashMap<String, String>,
    refuse: bool,
}
impl os::OwnStore for Mem {
    fn get_item(&self, key: &str) -> Option<String> {
        self.m.get(key).cloned()
    }
    fn set_item(&mut self, key: &str, value: &str) -> bool {
        if self.refuse {
            return false;
        }
        self.m.insert(key.to_string(), value.to_string());
        true
    }
}
fn names(v: &[Value]) -> Value {
    Value::Array(v.iter().map(|x| x["name"].clone()).collect())
}
fn store_case() -> Value {
    let sq = json!([[0, 0], [1, 0], [1, 1]]);
    let o = |n: &str| json!({"name": n, "loops": [sq.clone()]});
    let mut seq: Vec<Value> = Vec::new();
    let mut st = Mem::default();
    seq.push(json!(os::load_own(Some(&st)).len()));
    for n in ["a", "b", "c", "a"] {
        seq.push(json!(os::save_own(Some(&mut st), &o(n))));
    }
    seq.push(names(&os::load_own(Some(&st))));
    for i in 0..60 {
        os::save_own(Some(&mut st), &o(&format!("n{i}")));
    }
    let l = os::load_own(Some(&st));
    seq.push(json!(l.len()));
    seq.push(l[0]["name"].clone());
    seq.push(l[49]["name"].clone());
    let mut full = Mem { refuse: true, ..Default::default() };
    seq.push(json!(os::save_own(Some(&mut full), &o("z"))));
    seq.push(json!(os::save_own(None, &o("z"))));
    seq.push(json!(os::save_own(None, &o("z"))));
    seq.push(Value::Array(os::load_own(None)));
    seq.push(Value::Array(os::load_own(None)));
    let with = |text: &str| {
        let mut m = Mem::default();
        m.m.insert(os::OWN_KEY.to_string(), text.to_string());
        m
    };
    seq.push(Value::Array(os::load_own(Some(&with("{not json")))));
    seq.push(Value::Array(os::load_own(Some(&with("{\"a\":1}")))));
    seq.push(Value::Array(os::load_own(Some(&with("")))));
    let mixed = serde_json::to_string(&json!([o("a"), {"name": ""}, null, 5, o("b")])).unwrap_or_default();
    seq.push(names(&os::load_own(Some(&with(&mixed)))));
    let many = serde_json::to_string(&(0..70).map(|i| o(&format!("m{i}"))).collect::<Vec<_>>()).unwrap_or_default();
    seq.push(json!(os::load_own(Some(&with(&many))).len()));
    let mut st2 = with(&serde_json::to_string(&json!([o("a"), {"name": "bad"}])).unwrap_or_default());
    seq.push(json!(os::save_own(Some(&mut st2), &o("b"))));
    let saved: Value = serde_json::from_str(st2.m.get(os::OWN_KEY).map_or("[]", String::as_str)).unwrap_or(Value::Null);
    seq.push(Value::Array(saved.as_array().map(|a| a.iter().map(|x| x["name"].clone()).collect()).unwrap_or_default()));
    Value::Array(seq)
}

#[test]
fn own_section_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "own" => Ok(os::own_from_sketch(&a["sk"], &a["name"])),
            "clean" => Ok(os::clean_own(a).unwrap_or(Value::Null)),
            "store" => Ok(store_case()),
            "consts" => Ok(json!([
                os::OWN_FAMILY,
                os::OWN_KEY,
                os::MAX_OWN,
                os::MAX_LOOPS,
                os::MAX_POINTS,
                os::MIN_SIZE,
                os::MAX_SIZE,
                os::clean_name(None),
                os::clean_name(Some(&Value::Null)),
                os::clean_name(Some(&json!("  Q\u{7}R  "))),
                os::clean_name(Some(&json!(12))),
                os::clean_name(Some(&json!({})))
            ])),
            other => Err(format!("unknown op {other}")),
        };
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 35, "{} cases", cases.len());
}
