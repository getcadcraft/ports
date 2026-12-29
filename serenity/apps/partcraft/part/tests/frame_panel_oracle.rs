//! frame/frame-panel.js (0.17.0) against the JS: `node tests/frame_panel_oracle.mjs <partcraft-0.17.0>/app > tests/data/frame_panel_oracle.json`.
//! `dirKey`, `six`, `flags`, `fin`, `txt` and `vec3` are not exported by the JS: the oracle evaluates their source lines as they stand. The settings
//! cleaners of other frame modules (design, concrete, loads, dynamics) are not in this crate: the test gives `cleanDesign`'s answer for an
//! absent value as the JS made it, and none for the others (the oracle's inputs carry no such blocks). `partResults` is checked on a frame the JS
//! solved: the test hands back the extremes the JS computed for each piece.

mod common;

use cc_part::frame_panel as fp;
use common::{close, plain};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/frame_panel_oracle.json");

fn opt(c: &Value, k: &str) -> Option<Value> {
    if c.get("undef").is_some_and(|u| u == &json!(true)) { None } else { Some(c[k].clone()) }
}

#[test]
fn frame_panel_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let design = cases.iter().find(|c| c["op"] == "default").map(|c| c["design"].clone()).expect("design");
    let design_fn = |_: Option<&Value>| design.clone();
    let none_fn = |_: Option<&Value>| -> Option<Value> { None };
    let cleaners = fp::Cleaners { design: &design_fn, concrete: &none_fn, loads: &none_fn, dynamics: &none_fn };
    let mut bad = Vec::new();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let tag = format!("#{n} {op} {}", c["name"].as_str().unwrap_or(""));
        let got: Value = match op {
            "default" => fp::default_analysis(&|k| format!("«{k}»"), &design_fn),
            "dirKey" => json!(fp::dir_key(c["d"].as_str().unwrap_or(""))),
            "consts" => json!({ "MODES": fp::MODES, "DIRS": fp::DIRS }),
            "fin" => {
                let v = opt(c, "v");
                let v = v.as_ref();
                json!([fp::fin(v, -1e12, 1e12), fp::fin(v, 0.0, 10.0), fp::fin(v, -100.0, 100.0)])
            }
            "arrays" => {
                let v = c["a"].clone();
                let v = if c["a"].is_null() && c.get("a").is_some() && false { None } else { Some(&v) };
                // an absent array (undefined) and null both fail `Array.isArray`
                json!([fp::vec3(v), fp::six(v), fp::flags(v)])
            }
            "txt" => json!(fp::txt(opt(c, "s").as_ref(), c["max"].as_u64().unwrap_or(60) as usize)),
            "clean" => fp::clean_analysis(&c["a"], &cleaners).unwrap_or(Value::Null),
            "results" => {
                let parts: Vec<(String, Vec<fp::Piece>)> = c["parts"]
                    .as_array()
                    .expect("parts")
                    .iter()
                    .map(|p| {
                        let id = p[0].as_str().unwrap_or("").to_string();
                        let list = p[1]
                            .as_array()
                            .expect("list")
                            .iter()
                            .map(|q| fp::Piece {
                                k: q["k"].as_u64().unwrap_or(0) as usize,
                                s0: q["s0"].as_f64().unwrap_or(0.0),
                                s1: q["s1"].as_f64().unwrap_or(0.0),
                            })
                            .collect();
                        (id, list)
                    })
                    .collect();
                let ex = &c["extremes"];
                let out = fp::part_results(&parts, c["has"] == json!(true), &|k| ex[k.to_string()].clone());
                Value::Array(out.into_iter().map(|(id, v)| json!([id, v])).collect())
            }
            other => panic!("unknown op {other}"),
        };
        close(&c["out"], &plain(&got), &tag, &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(25)]);
}
