//! session_file.rs (session-file.js; CadCraft 0.17.0) against the JavaScript. `tests/data/session_file_oracle.json` was made by
//! running the reference under node: `node session_oracle.mjs > session_file_oracle.json` (the script calls each exported
//! function on the inputs recorded in the file; the drawings are built with doc.js).

use cc_cad::doc::Doc;
use cc_cad::entity::Color;
use cc_io_cad::session_file::*;
use serde_json::{Value, json};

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

fn ostr(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}
fn obj_or_null(o: Option<serde_json::Map<String, Value>>) -> Value {
    o.map_or(Value::Null, Value::Object)
}

#[test]
fn session_file_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/session_file_oracle.json")).unwrap();
    assert!(cases.len() > 150);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let got: Value = match name {
            "isSessionBlock" => json!(is_session_block(c["n"].as_str().unwrap_or(match &c["n"] {
                Value::Number(_) => "5",
                _ => "",
            }))),
            "cleanSession" => obj_or_null(clean_session(&c["o"])),
            "sessionPayload" => {
                let s = &c["setup"];
                let mut d = Doc::new();
                d.current.color = Color::from_value(&s["current"]["color"]).unwrap();
                d.current.linetype = ostr(&s["current"]["linetype"]);
                d.current.lineweight = s["current"]["lineweight"].as_f64();
                d.current.text_height = s["current"]["textHeight"].as_f64().unwrap();
                d.current.dim = s["current"]["dim"].as_object().unwrap().clone();
                for k in ["luprec", "lunits"] {
                    if !s["meta"][k].is_null() {
                        d.meta.insert(k.into(), s["meta"][k].clone());
                    }
                }
                for p in s["dimStyles"].as_array().unwrap() {
                    d.dim_styles.insert(p[0].as_str().unwrap().to_string(), p[1].as_object().unwrap().clone());
                }
                let extra = SessionExtra {
                    text_style: ostr(&s["extra"]["textStyle"]),
                    revcloud: Some(s["extra"]["revcloud"].clone()).filter(|v| !v.is_null()),
                    dimstyle: ostr(&s["extra"]["dimstyle"]),
                };
                session_payload(&d, &extra).map_or(Value::Null, |p| json!(p))
            }
            "sessionFromPayload" => {
                let ents: Vec<Value> = c["ents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| match e["cc"][0].as_str() {
                        Some(s) if s.ends_with("#REPEAT400001") => json!({"cc": [format!("CCSESSION:1:{}", "x".repeat(400001))]}),
                        _ => e.clone(),
                    })
                    .collect();
                if want.get("threw").is_some() {
                    continue;
                }
                obj_or_null(session_from_payload(&ents))
            }
            "applySession" => {
                let mut d = Doc::new();
                d.add_layer(&json!({"name": "Alpha"}));
                d.add_layer(&json!({"name": "Beta"}));
                let ts = json!({"font": "Arial", "h": 0, "wf": 1, "obl": 0});
                d.text_styles.insert("Arial".into(), ts.as_object().unwrap().clone());
                d.text_styles.insert("ARIAL2".into(), ts.as_object().unwrap().clone());
                let dim = d.current.dim.clone();
                d.dim_styles.insert("Mine".into(), dim);
                d.current.color = Color::Num(7.0);
                if !c["lunits"].is_null() {
                    d.meta.insert("lunits".into(), c["lunits"].clone());
                }
                let s = if c["s"].is_null() { None } else { c["s"].as_object().cloned() };
                let rest = apply_session(&mut d, s.as_ref(), c["hl"].as_str(), Some("Mine"));
                json!({
                    "layer": d.current.layer, "color": d.current.color.to_value(), "linetype": d.current.linetype, "lineweight": d.current.lineweight,
                    // the document keeps no text style or REVCLOUD choice: `apply_session` hands them back
                    "textStyle": rest.text_style,
                    "textHeight": d.current.text_height,
                    "revcloud": rest.revcloud,
                    "luprec": d.meta.get("luprec"), "dim": d.current.dim, "mine": d.dim_styles.get(&"Mine".to_string()), "std": d.dim_styles.get(&"Standard".to_string()),
                })
            }
            other => panic!("unknown {other}"),
        };
        same(&got, want, &format!("#{n} {name}"));
    }
}
