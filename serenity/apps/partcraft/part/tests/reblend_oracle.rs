//! reblend.js (0.17.0) against the JS: `node tests/oracle_js/reblend.mjs <partcraft-0.17.0>/app > tests/data/reblend_oracle.json`.
//! The JS throws the language key as the message (it runs without the catalog); here the message is `t(key, { name })`.

mod p1common;

use cc_part::i18n::{F, t};
use cc_part::readers::Ctx;
use cc_part::reblend as r;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/reblend_oracle.json");

fn arr3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

#[test]
fn reblend_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    same(&root["max"], &json!(r::MAX_REBLEND_FACES), "max", &mut bad);
    same(&root["base"]["reblend"], &json!(r::REBLEND_BASE), "base", &mut bad);
    for (i, c) in root["problem"].as_array().unwrap().iter().enumerate() {
        let mut f = c["f"].clone();
        if c["nan"].as_bool() == Some(true) {
            f["size"] = json!("NaN");
        }
        // a JS NaN / Infinity reaches Rust as the marks `jv` reads
        let f = cc_part::jv::canon_marks(&f);
        same(&c["r"]["r"], &r::reblend_problem(&f).map_or(Value::Null, |k| json!(k)), &format!("problem[{i}] {}", c["f"]), &mut bad);
    }
    for (i, c) in root["chamfer"].as_array().unwrap().iter().enumerate() {
        let p = &c["p"];
        let probe = r::Probe {
            n: arr3(&p["n"]),
            n_a: arr3(&p["nA"]).unwrap(),
            n_b: arr3(&p["nB"]).unwrap(),
            width: p["width"].as_f64().unwrap(),
            width_a: p["widthA"].as_f64().unwrap(),
            width_b: p["widthB"].as_f64().unwrap(),
        };
        let name = if c["undef"].as_bool() == Some(true) || c["name"].is_null() { None } else { Some(&c["name"]) };
        same(&c["r"]["r"], &json!(r::is_chamfer(&probe, name)), &format!("chamfer[{i}] {} {}", c["p"], c["name"]), &mut bad);
    }
    let ids: HashSet<String> = ["f1", "f2", "f3"].iter().map(|s| s.to_string()).collect();
    let types: HashMap<String, String> = HashMap::new();
    let ctx = Ctx { ids: &ids, types: &types, any_id: false };
    for (i, c) in root["read"].as_array().unwrap().iter().enumerate() {
        let mut g = json!({"id": "f5", "type": "reblend", "name": "Reblend 1", "faces": [], "kind": "", "size": 0});
        let got = r::read_reblend(&c["f"], &mut g, &ctx);
        let tag = format!("read[{i}] {}", c["f"]);
        match (c["r"].get("threw").and_then(Value::as_str), got) {
            (Some(key), Err(e)) => same(&json!(t(key, &[("name", F::S("Reblend 1".into()))])), &json!(e), &tag, &mut bad),
            (None, Ok(())) => same(&c["r"]["r"], &g, &tag, &mut bad),
            (w, got) => bad.push(format!("{tag}: JS threw {w:?}, Rust {got:?}")),
        }
    }
    for (i, c) in root["uses"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(r::uses_reblend(&c["part"])), &format!("uses[{i}]"), &mut bad);
    }
    report("reblend", &bad);
}
