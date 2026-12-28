//! addons-file.js (addons_file.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/addons_file_oracle.json` was made by running the reference under node:
//! `node ccfiles_oracle.mjs <dir>` (cleaning, payloads, ids in a drawing).

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

use cc_cad::doc::Doc;
use cc_io_cad::addons_file::*;
use serde_json::{Value, json};

fn ents(v: &Value) -> Vec<Value> {
    if v == "BIG" {
        return vec![json!({"cc": [format!("CCADDONS:1:{}", " ".repeat(200_001))]})];
    }
    v.as_array().cloned().unwrap_or_default()
}
fn line(extra: &Value) -> Value {
    let mut e = json!({"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1});
    if let (Some(m), Some(x)) = (e.as_object_mut(), extra.as_object()) {
        for (k, v) in x {
            m.insert(k.clone(), v.clone());
        }
    }
    e
}

#[test]
fn addons_file_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/addons_file_oracle.json")).unwrap();
    assert!(cases.len() > 40);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "cleanAddons" => clean_addons(&if c["o"] == "undef" { Value::Null } else { c["o"].clone() }).map_or(Value::Null, Value::Object),
            "addonsPayload" => {
                let mut d = Doc::new();
                if c["o"] != "undef" {
                    d.meta.insert("addons".into(), c["o"].clone());
                }
                addons_payload(&d).map_or(Value::Null, |p| json!(p))
            }
            "addonsFromPayload" => addons_from_payload(&ents(&c["ents"])).map_or(Value::Null, Value::Object),
            "isAddonsBlock" => json!(c["n"].as_str().is_some_and(is_addons_block)),
            "addonIdsIn" => {
                let d = &c["doc"];
                let model: Vec<Value> = d["model"].as_array().unwrap().iter().map(line).collect();
                let layouts: Vec<Value> = d["layouts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .map(|(i, l)| json!({"name": format!("L{i}"), "entities": l.as_array().unwrap().iter().map(line).collect::<Vec<_>>()}))
                    .collect();
                let mut doc = Doc::new();
                doc.load(&json!({"entities": model, "layouts": layouts}));
                if let Some(m) = d["meta"].as_object() {
                    for (k, v) in m {
                        doc.meta.insert(k.clone(), v.clone());
                    }
                }
                json!(addon_ids_in(&doc))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
