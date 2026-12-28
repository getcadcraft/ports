//! addon-needed.js (addon_needed.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/addon_needed_oracle.json` was made by running the reference under node:
//! `node misc1_oracle.mjs <dir>` (drawings with and without Electrical and P&ID content, every on/off mix, the sentence in three catalogs).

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

use cc_cad::addon_needed::*;
use cc_cad::doc::Doc;
use serde_json::{Value, json};

fn needed(l: &[Needed]) -> Value {
    json!(l.iter().map(|x| json!({"set": x.set, "addon": x.addon, "name": x.name})).collect::<Vec<_>>())
}
fn list(keys: &Value) -> Vec<Needed> {
    keys.as_array()
        .unwrap()
        .iter()
        .filter_map(|k| SYMBOL_SETS.iter().find(|(s, _, _)| Some(*s) == k.as_str()).map(|(s, a, n)| Needed { set: s, addon: a, name: n }))
        .collect()
}

#[test]
fn addon_needed_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/addon_needed_oracle.json")).unwrap();
    assert!(cases.len() > 60);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "addonsNeeded" => {
                let on: Vec<&str> = c["on"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
                let mut d = Doc::new();
                let ents: Vec<Value> = c["ents"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|e| {
                                let mut e = e.clone();
                                if let Some(m) = e.as_object_mut() {
                                    if m.get("type") == Some(&json!("insert")) {
                                        m.entry("x").or_insert(json!(0));
                                        m.entry("y").or_insert(json!(0));
                                    } else {
                                        for (k, v) in [("x1", 0), ("y1", 0), ("x2", 1), ("y2", 1)] {
                                            m.entry(k).or_insert(json!(v));
                                        }
                                    }
                                }
                                e
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                d.load(&json!({"entities": ents}));
                needed(&addons_needed(&d, &|k| on.contains(&k)))
            }
            "neededVars" => Value::Object(needed_vars(&list(&c["keys"]))),
            "neededText" => {
                let cat = c["cat"].as_str().unwrap();
                let t = |k: &str, v: &cc_cad::entity::Obj| -> String {
                    match cat {
                        "none" | "undefined-vars" => k.to_string(),
                        "echo" => String::new(),
                        _ => format!(
                            "CUSTOM {k} {}|{}",
                            v["names"].as_str().unwrap_or("undefined"),
                            v["link"].as_str().unwrap_or("undefined")
                        ),
                    }
                };
                let l = if cat == "undefined-vars" { Vec::new() } else { list(&c["keys"]) };
                json!(needed_text(&t, &l))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
