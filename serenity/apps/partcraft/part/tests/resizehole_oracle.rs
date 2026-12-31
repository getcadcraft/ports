//! resizehole.js (0.17.0) against the JS: `node tests/oracle_js/resizehole.mjs <partcraft-0.17.0>/app > tests/data/resizehole_oracle.json`.

mod p1common;

use cc_part::resizehole as r;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/resizehole_oracle.json");

#[test]
fn resizehole_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["axes"].as_array().unwrap().iter().enumerate() {
        let d: Vec<f64> = c["d"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let a = r::move_axes([d[0], d[1], d[2]]);
        same(&c["r"], &json!({"u": a.u, "v": a.v, "names": a.names}), &format!("axes[{i}] {}", c["d"]), &mut bad);
    }
    for (i, c) in root["start"].as_array().unwrap().iter().enumerate() {
        let f = if c["undef"].as_bool() == Some(true) || c["f"].is_null() { None } else { Some(&c["f"]) };
        same(&c["r"], &r::resizehole_start(f), &format!("start[{i}] {}", c["f"]), &mut bad);
    }
    for (i, c) in root["problem"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(r::resizehole_problem(&c["f"])), &format!("problem[{i}] {}", c["f"]), &mut bad);
    }
    let ids: HashSet<String> = ["f1", "f2"].iter().map(|s| (*s).to_string()).collect();
    let good = |n: Option<&Value>| {
        n.and_then(Value::as_str).is_some_and(|s| {
            s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    let feats = |n: &str| n.split('.').take(2).map(str::to_string).collect::<Vec<_>>();
    let ctx = r::ReadCtx { good_name: &good, name_features: &feats, ids: &ids };
    for (i, c) in root["read"].as_array().unwrap().iter().enumerate() {
        let mut g = json!({"name": "Resize 1", "type": "resizehole"});
        let res = r::read_resizehole(&c["f"], &mut g, &ctx);
        let threw = c["r"].get("threw").is_some();
        let id = format!("read[{i}] {}", c["f"]);
        if res.is_err() != threw {
            bad.push(format!("{id}: JS threw {threw}, Rust error {res:?}"));
        } else if let (Err(m), Some(w)) = (&res, c["r"]["threw"].as_str()) {
            // the JS ran with no catalog (the key is the message); here the catalog is the app's, so the text of the key is expected
            let want = cc_part::i18n::t(w, &[("name", cc_part::i18n::F::S("Resize 1".into()))]);
            same(&json!(want), &json!(m), &format!("{id} message"), &mut bad);
        }
        same(&c["g"], &g, &format!("{id} g"), &mut bad);
    }
    for (i, c) in root["uses"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(r::uses_resizehole(&c["p"])), &format!("uses[{i}]"), &mut bad);
    }
    same(&root["base"]["resizehole"], &json!(r::BASE), "base", &mut bad);
    report("resizehole", &bad);
}
