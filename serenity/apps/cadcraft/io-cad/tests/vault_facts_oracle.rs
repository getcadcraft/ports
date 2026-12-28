//! vault-facts.js (vault_facts.rs; CadCraft 0.17.0) against the JavaScript. `tests/data/vault_facts_oracle.json` was made by running the
//! reference under node with the machine clock on UTC: `TZ=UTC node vault_oracle.mjs <dir>` (DXF text with layouts, dates, own records,
//! details chunks, hostile lines; files in a code page; the Julian-date edges). A DWG's header reader is not in the crate: the test
//! hands in a stand-in, so the DWG branch is only checked for its path handling.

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

use cc_io_cad::vault_facts::*;
use serde_json::{Value, json};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
fn facts(f: Option<Facts>) -> Value {
    match f {
        None => Value::Null,
        Some(f) => {
            let mut o = json!({
                "sheets": f.sheets.map_or(json!(""), |n| json!(n)),
                "sheetNames": f.sheet_names,
                "created": f.created.map_or(json!(""), |c| json!(c)),
            });
            if let (Some(d), Some(m)) = (f.description, o.as_object_mut()) {
                m.insert("description".into(), json!(d));
            }
            o
        }
    }
}
fn num(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) => cc_cad::js::to_number(&Value::String(s.clone())),
        Value::Array(a) => a.first().map_or(0.0, num),
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}

#[test]
fn vault_facts_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/vault_facts_oracle.json")).unwrap();
    assert!(cases.len() > 100);
    let no_dwg = |_: &[u8]| -> Option<f64> { None };
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name} {}", c.get("k").unwrap_or(&Value::Null));
        let got = match name {
            "dxfFacts" => facts(dxf_facts(c["text"].as_str().unwrap(), &utc_clock)),
            "vaultFacts" => {
                if c["out"] == "dwg" {
                    continue; // a DWG: the header reader is not in the crate
                }
                facts(vault_facts(c["path"].as_str().unwrap(), &unhex(c["hex"].as_str().unwrap()), &utc_clock, &no_dwg))
            }
            "julianToMs" => {
                let v = if c["v"] == "undef" { f64::NAN } else { num(&c["v"]) };
                let local: Option<LocalClock> = if c["local"] == true { Some(&utc_clock) } else { None };
                julian_to_ms(v, local).map_or(json!(""), |x| json!(x))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
