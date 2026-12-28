//! dxf-decode.js (dxf_decode.rs; CadCraft 0.17.0) against the JavaScript. `tests/data/dxf_decode_oracle.json` was made by running the
//! reference under node: `node vault_oracle.mjs <dir>` (files in many code pages and spellings of them, header at odd places, \U+ and
//! \M+ escapes with every code group).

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

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

use cc_io_cad::dxf_decode::*;
use serde_json::{Value, json};

#[test]
fn dxf_decode_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/dxf_decode_oracle.json")).unwrap();
    assert!(cases.len() > 150);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name} {}", c.get("k").unwrap_or(&Value::Null));
        let got = match name {
            "decodeDxfBytes" => {
                let b = unhex(c["hex"].as_str().unwrap());
                let (text, encoding) = decode_dxf_bytes(&b);
                let (version, codepage) = dxf_header_info(&b);
                assert_eq!(json!({"version": version, "codepage": codepage}), c["info"], "{tag} info");
                json!({"text": text, "encoding": encoding})
            }
            "codepageKey" => json!(codepage_key(if c["cp"] == "undef" { "" } else { c["cp"].as_str().unwrap_or("") })),
            "unescapeText" => json!(unescape_text(c["s"].as_str().unwrap(), c["cp"].as_str().filter(|s| *s != "(default)").unwrap_or(""))),
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
