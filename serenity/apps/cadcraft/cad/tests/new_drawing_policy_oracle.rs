//! new-drawing-policy.js (new_drawing_policy.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/new_drawing_policy_oracle.json` was made by running the reference under node:
//! `node misc1_oracle.mjs <dir>` (tables of policies, the hook as a provider, units of every system).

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
use cc_cad::new_drawing_policy::*;
use serde_json::{Value, json};

#[test]
fn new_drawing_policy_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/new_drawing_policy_oracle.json")).unwrap();
    assert!(cases.len() > 400);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let table = c["table"].clone();
        let none = table == "none";
        let get = |id: &str, sys: Option<&str>| -> Option<Value> {
            if none {
                return None;
            }
            let k = format!("{id}|{}", sys.unwrap_or(""));
            table.get(&k).or_else(|| table.get(id)).filter(|v| !v.is_null()).cloned()
        };
        let units = c["units"].as_str().filter(|_| c["units"] != "undef");
        let got = match name {
            "policyUnits" => policy_units(&get).map_or(Value::Null, |s| json!(s)),
            "systemOf" => json!(system_of(units.unwrap_or(""), &get)),
            "policyPaper" => policy_paper(units.unwrap_or(""), &get).map_or(Value::Null, |s| json!(s)),
            "applyNewDrawingPolicy" => {
                let mut d = Doc::new();
                d.meta.clear();
                if let Some(u) = units {
                    d.meta.insert("units".into(), json!(u));
                } else if c["units"].is_null() {
                    d.meta.insert("units".into(), Value::Null);
                }
                d.current.text_height = 2.5;
                let set = apply_new_drawing_policy(&mut d, &get);
                json!({"set": set, "meta": d.meta, "textHeight": d.current.text_height})
            }
            other => panic!("unknown {other}"),
        };
        if name == "policyPaper" || name == "policyUnits" {
            // JS undefined (not set) is None here; the oracle writes it as null
        }
        same(&got, &c["out"], &tag);
    }
}
