//! fills-store.js (fills_store.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/fills_store_oracle.json` was made by running the reference under node:
//! `node hatchreal_oracle.mjs <dir>` (stored texts of every shape, key orders, limits; the storage itself is the host's).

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

use cc_cad::entity::Obj;
use cc_cad_geom::fills_store::*;
use serde_json::{Value, json};

fn stored(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s == "undef" => None,
        Value::String(s) if s == "BIG60" => Some(
            serde_json::to_string(
                &(0..60)
                    .map(|i| {
                        (
                            format!("g{i}"),
                            json!({"s": [{"at": 0, "color": "#ff0000"}, {"at": 1, "color": "#00ff00", "opacity": 0.5}], "f": "radial"}),
                        )
                    })
                    .collect::<serde_json::Map<_, _>>(),
            )
            .unwrap(),
        ),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}
fn pairs<T: Into<Value> + Clone>(l: &[(String, T)]) -> Value {
    Value::Array(l.iter().map(|(k, v)| json!([k, v.clone().into()])).collect())
}

#[test]
fn fills_store_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/fills_store_oracle.json")).unwrap();
    assert!(cases.len() > 25);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "loadMinePatterns" => {
                let l: Vec<(String, Value)> =
                    load_mine_patterns(stored(&c["stored"]).as_deref()).into_iter().map(|(k, o)| (k, Value::Object(o))).collect();
                pairs(&l)
            }
            "saveMinePatterns" => {
                let m: Vec<(String, Obj)> = if c["map"] == "BIG230" {
                    (0..230).map(|i| (format!("p{i}"), json!({"description": "", "lines": []}).as_object().unwrap().clone())).collect()
                } else {
                    c["map"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|e| (e[0].as_str().unwrap().to_string(), e[1].as_object().unwrap().clone()))
                        .collect()
                };
                json!(mine_patterns_text(&m))
            }
            "loadGrads" => pairs(&load_grads(stored(&c["stored"]).as_deref())),
            "saveGrads" => {
                let g2 = json!({"s": [{"at": 0, "color": "#ff0000"}, {"at": 1, "color": "#00ff00", "opacity": 0.5}], "f": "radial"});
                let m: Vec<(String, Value)> = if c["map"] == "BIG60" {
                    (0..60).map(|i| (format!("g{i}"), g2.clone())).collect()
                } else {
                    c["map"].as_array().unwrap().iter().map(|e| (e[0].as_str().unwrap().to_string(), e[1].clone())).collect()
                };
                json!(grads_text(&m))
            }
            "saveMinePatternsFail" => continue, // the storage's own answer
            "consts" => json!({"PATTERN_KEY": PATTERN_KEY, "GRAD_KEY": GRAD_KEY, "MAX_MINE": MAX_MINE}),
            other => panic!("unknown {other}"),
        };
        let want = if name == "saveMinePatterns" || name == "saveGrads" { &c["out"] } else { &c["out"] };
        same(&got, want, &tag);
    }
}
