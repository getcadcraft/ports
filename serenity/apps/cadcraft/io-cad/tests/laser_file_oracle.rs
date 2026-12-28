//! laser-file.js (laser_file.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/laser_file_oracle.json` was made by running the reference under node:
//! `node ccfiles_oracle.mjs <dir>` (cleanJob is the Laser model's: the oracle records its answers and the test hands them in).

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
use cc_io_cad::laser_file::*;
use serde_json::{Value, json};

#[test]
fn laser_file_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/laser_file_oracle.json")).unwrap();
    let cleans = all["cleans"].as_array().unwrap();
    // cleanJob stand-in: the answer node's cleanJob gave for exactly this input
    let clean = |j: &Value| -> Value { cleans.iter().find(|c| same_json(&c["in"], j)).map_or(Value::Null, |c| c["out"].clone()) };
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() > 25);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let job = || if c["job"] == "undef" { Value::Null } else { c["job"].clone() };
        let got = match name {
            "keptJob" => kept_job(&job(), &clean).unwrap_or(Value::Null),
            "laserPayload" => {
                let mut d = Doc::new();
                if c["job"] != "undef" {
                    d.meta.insert("laser".into(), c["job"].clone());
                }
                laser_payload(&d, &clean).map_or(Value::Null, |p| json!(p))
            }
            "laserFromPayload" => laser_from_payload(c["ents"].as_array().map_or(&[][..], Vec::as_slice), &clean).unwrap_or(Value::Null),
            "isLaserBlock" => json!(c["n"].as_str().is_some_and(is_laser_block)),
            other => panic!("unknown {other}"),
        };
        // a job the stand-in does not know (an input the oracle did not record) would show here as a Null
        same(&got, &c["out"], &tag);
    }
}

fn same_json(a: &Value, b: &Value) -> bool {
    a == b
}
