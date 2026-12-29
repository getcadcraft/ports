//! swsketch_read.rs (readSwExport of swsketch.js; CadCraft 0.17.0) against the JavaScript. `tests/data/swsketch_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node swsketch_oracle.mjs > swsketch_oracle.json` with the app's translator given a catalog whose every
//! swsketch message reads "<key> v={version} n={name} w={what}", so the key and the fills of each error are in the text the JS made.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_io_cad::swsketch_read::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/swsketch_oracle.json");

/// The app's fill: "{name}" stays as it is when no value is given.
fn text_of(e: &SwError) -> String {
    let mut s = format!("{} v={{version}} n={{name}} w={{what}}", e.key);
    for (k, v) in &e.fills {
        let val = match v {
            Fill::Text(t) => t.clone(),
            Fill::Msg(m) => text_of(m),
        };
        s = s.replace(&format!("{{{k}}}"), &val);
    }
    s
}
fn pt(id: &str) -> Value {
    json!({ "id": id, "x": 0, "y": 0 })
}
fn generated(name: &str) -> Value {
    match name {
        "tooManyFeatures" => {
            let mut o: Value = serde_json::from_str(include_str!("data/swsketch_oracle.json")).unwrap();
            let good = o["cases"][0]["input"].take();
            let mut g = good;
            g["features"] = Value::Array((0..5001).map(|_| json!({ "type": "other" })).collect());
            g
        }
        "tooManyPts" => {
            let o: Value = serde_json::from_str(ORACLE).unwrap();
            let mut g = o["cases"][0]["input"].clone();
            g["features"][0]["points"] = Value::Array((0..50001).map(|i| pt(&format!("q{i}"))).collect());
            g
        }
        _ => panic!("unknown generated input {name}"),
    }
}

#[test]
fn read_sw_export_against_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let (mut ok, mut err) = (0, 0);
    for w in o["cases"].as_array().unwrap() {
        let name = w["name"].as_str().unwrap();
        let input = if w["input"].get("gen").is_some() { w["input"].clone() } else { w["input"].clone() };
        let got = if name == "bigString" {
            read_sw_export_text(&"x".repeat(50_000_001))
        } else if input.get("gen").is_some() {
            read_sw_export(&generated(name))
        } else if let Some(s) = input.as_str() {
            read_sw_export_text(s)
        } else {
            read_sw_export(&input)
        };
        let want = &w["r"];
        match got {
            Ok(r) => {
                ok += 1;
                assert_eq!(want["ok"], json!(true), "{name}: the JS refused: {want}");
                let sk: Vec<Value> = r
                    .sketches
                    .iter()
                    .map(|s| {
                        let mut m = serde_json::Map::new();
                        m.insert("name".into(), json!(s.name));
                        m.insert("suppressed".into(), json!(s.suppressed));
                        if let Some(p) = &s.plane {
                            m.insert("plane".into(), p.clone());
                        }
                        m.insert("points".into(), json!(s.points));
                        m.insert("segments".into(), json!(s.segments));
                        m.insert("relations".into(), json!(s.relations));
                        m.insert("dimensions".into(), json!(s.dimensions));
                        Value::Object(m)
                    })
                    .collect();
                assert_eq!(Value::Array(sk), want["sketches"], "{name}: sketches");
                assert!(r.exp.is_object(), "{name}");
            }
            Err(e) => {
                err += 1;
                assert_eq!(want["ok"], json!(false), "{name}: the JS accepted it");
                assert_eq!(json!(text_of(&e)), want["error"], "{name}");
            }
        }
    }
    assert!(ok >= 10 && err >= 40, "{ok} {err}");
    assert_eq!(ang(-1.0, 0.0), 1.5 * std::f64::consts::PI);
    assert_eq!(ang(1.0, 0.0), std::f64::consts::FRAC_PI_2);
}
