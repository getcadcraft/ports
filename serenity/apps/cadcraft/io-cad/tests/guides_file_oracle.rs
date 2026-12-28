//! guides-file.js (guides_file.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/guides_file_oracle.json` was made by running the reference under node:
//! `node ccfiles_oracle.mjs <dir>` (payloads, shuffled pieces, hostile records).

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
use cc_io_cad::guides_file::*;
use serde_json::{Value, json};

fn ents(v: &Value) -> Vec<Value> {
    if v == "BIG" {
        return vec![json!({"cc": [format!("CCGUIDES:1:x{}", "y".repeat(499_999))]})];
    }
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn guides_file_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/guides_file_oracle.json")).unwrap();
    assert!(cases.len() > 40);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "guidesPayload" => {
                let mut d = Doc::new();
                if c["guides"] != "undef" {
                    d.meta.insert("guides".into(), c["guides"].clone());
                }
                guides_payload(&d).map_or(Value::Null, |p| json!(p))
            }
            "guidesFromPayload" => guides_from_payload(&ents(&c["ents"])).map_or(Value::Null, |s| s.to_value()),
            "isGuidesBlock" => json!(c["n"].as_str().is_some_and(is_guides_block)),
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
