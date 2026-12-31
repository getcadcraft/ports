//! outlines.js (0.17.0) against the JS: `node tests/oracle_js/outlines.mjs <partcraft-0.17.0>/app > tests/data/outlines_oracle.json`.
//! The JS throws the language key as the message (it runs without the catalog); here the message is `t(key, vars)`.

mod p1common;

use cc_part::i18n::{F, t};
use cc_part::outlines as o;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/outlines_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    let f = |i: usize| match &a[i] {
        Value::String(s) if s == "NaN" => f64::NAN,
        x => x.as_f64().unwrap(),
    };
    [f(0), f(1), f(2)]
}
fn frame(v: &Value) -> o::Frame {
    o::Frame { o: v3(&v["o"]), n: v3(&v["n"]) }
}

#[test]
fn outlines_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    same(&root["consts"]["min"], &json!(o::OUTLINE_MIN), "min", &mut bad);
    same(&root["consts"]["max"], &json!(o::OUTLINE_MAX), "max", &mut bad);
    same(&root["consts"]["ops"], &json!(o::OUTLINE_OPS), "ops", &mut bad);
    same(&root["consts"]["base"]["outlines"], &json!(o::OUTLINES_BASE), "base", &mut bad);
    for (i, c) in root["deps"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(o::outlines_deps(&c["f"])), &format!("deps[{i}] {}", c["f"]), &mut bad);
    }
    for (i, c) in root["uses"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(o::uses_outlines(&c["part"])), &format!("uses[{i}]"), &mut bad);
    }
    for (i, c) in root["half"].as_array().unwrap().iter().enumerate() {
        let frames: Vec<o::Frame> = c["frames"].as_array().unwrap().iter().map(frame).collect();
        let pts: Vec<Vec<[f64; 3]>> = c["pts"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(v3).collect()).collect();
        same(&c["r"]["r"], &cc_part::jv::nums(&o::outline_half(&frames, &pts)), &format!("half[{i}]"), &mut bad);
    }
    for (i, c) in root["problem"].as_array().unwrap().iter().enumerate() {
        let s: Vec<o::PickedSketch> = c["s"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| o::PickedSketch {
                id: s["id"].as_str().unwrap().into(),
                name: s["name"].as_str().unwrap().into(),
                frame: frame(&s["frame"]),
                closed: s["closed"].as_bool().unwrap(),
            })
            .collect();
        let got = o::outlines_problem(&s).map_or(Value::Null, |(key, vars)| {
            json!({"key": key, "vars": vars.into_iter().map(|(k, v)| (k.to_string(), Value::String(v))).collect::<serde_json::Map<_, _>>()})
        });
        same(&c["r"]["r"], &got, &format!("problem[{i}]"), &mut bad);
    }
    for (i, c) in root["read"].as_array().unwrap().iter().enumerate() {
        let ids: HashSet<String> = c["ctx"]["ids"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
        let types: HashMap<String, String> = c["ctx"]["types"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_str().unwrap().to_string()))
            .collect();
        let mut g = json!({"id": "f1", "type": "outlines", "name": "Out 1"});
        let got = o::read_outlines(&c["f"], &mut g, &o::ReadCtx { ids: &ids, types: &types });
        let tag = format!("read[{i}] {}", c["f"]);
        match (c["r"].get("threw"), got) {
            (Some(_), Err(e)) => same(&json!(t("outlines.file.bad", &[("name", F::S("Out 1".into()))])), &json!(e), &tag, &mut bad),
            (None, Ok(())) => same(&c["r"]["r"], &g, &tag, &mut bad),
            (w, r) => bad.push(format!("{tag}: JS threw {w:?}, Rust {r:?}")),
        }
    }
    report("outlines", &bad);
}
