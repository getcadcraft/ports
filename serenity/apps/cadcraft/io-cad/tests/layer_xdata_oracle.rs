//! layer-xdata.js (layer_xdata.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/layer_xdata_oracle.json` was made by running the reference under node:
//! `node misc1_oracle.mjs <dir>` (layers, fades, hostile and cut-up strings, and the URI escapes).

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

use cc_cad::js::{decode_uri_component, encode_uri_component};
use cc_io_cad::layer_xdata::*;
use serde_json::{Value, json};

fn fade(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) if s == "undef" => None,
        Value::String(s) if s == "NaN" => Some(f64::NAN),
        Value::String(s) if s == "Infinity" => Some(f64::INFINITY),
        x => x.as_f64(),
    }
}

#[test]
fn layer_xdata_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/layer_xdata_oracle.json")).unwrap();
    assert!(cases.len() > 200);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "layerRows" => {
                json!(layer_rows(c["layer"].as_object().unwrap(), fade(&c["fade"])).iter().map(|(k, s)| json!([k, s])).collect::<Vec<_>>())
            }
            "readLayerRows" => {
                let strings: Vec<String> = c["strings"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
                Value::Object(read_layer_rows(&strings, fade(&c["ff"]).unwrap_or(0.0)))
            }
            "encodeURIComponent" => json!(encode_uri_component(c["s"].as_str().unwrap())),
            "decodeURIComponent" => decode_uri_component(c["s"].as_str().unwrap()).map_or(Value::Null, |s| json!(s)),
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
