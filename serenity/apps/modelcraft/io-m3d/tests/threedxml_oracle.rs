//! JS-oracle test for `cc_io_m3d::threedxml` (convert/threedxml.js of the 0.17.0 tree, run under Node). The archives are built by
//! the script (`tests/oracle_js/o_threedxml.mjs`, stored and deflated members, assemblies, damaged zips) and travel in the JSON as
//! base64 with what the JS read from them: parts, notes and counts, or the error code and variables. Floats to 1e-9; a NaN is
//! `null` in the JSON.

use cc_io_m3d::threedxml::read_3dxml;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/threedxml_oracle.json");

fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes() {
        if let Some(v) = val(c) {
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((acc >> bits) & 255) as u8);
            }
        }
    }
    out
}

fn num(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}

fn near(path: &str, exp: &Value, got: &Value) -> Option<String> {
    match (exp, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            ((a - b).abs() > 1e-9 * a.abs().max(1.0)).then(|| format!("{path}: expected {a}, got {b}"))
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected {} items, got {}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (x, y))| near(&format!("{path}[{i}]"), x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: key sets differ"));
            }
            a.iter()
                .find_map(|(k, x)| b.get(k).map_or_else(|| Some(format!("{path}: {k} missing")), |y| near(&format!("{path}.{k}"), x, y)))
        }
        (a, b) => (a != b).then(|| format!("{path}: expected {a}, got {b}")),
    }
}

#[test]
fn archives_read_like_the_javascript() {
    let cases: Vec<Value> = serde_json::from_str(ORACLE).unwrap_or_default();
    assert!(cases.len() > 25);
    let mut failures = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("?");
        let bytes = unb64(c["b64"].as_str().unwrap_or(""));
        let got = match read_3dxml(&bytes) {
            Ok(r) => {
                let parts: Vec<Value> = r
                    .parts
                    .iter()
                    .map(|p| {
                        let faces: Vec<Value> = p.faces.iter().map(|f| json!({ "loops": [f.iter().map(|q| q.iter().map(|x| num(*x)).collect::<Vec<_>>()).collect::<Vec<_>>()] })).collect();
                        let colour = p.colour.map_or(Value::Null, |c| json!(c.iter().map(|x| num(*x)).collect::<Vec<_>>()));
                        json!({ "name": p.name, "solid": p.solid, "colour": colour, "faces": faces })
                    })
                    .collect();
                json!({ "r": { "parts": parts, "notes": r.notes, "counts": { "parts": r.counts.parts, "occurrences": r.counts.occurrences, "triangles": r.counts.triangles } } })
            }
            Err(e) => json!({ "err": e.code, "vars": e.vars }),
        };
        let mut exp = json!({});
        for k in ["r", "err", "vars"] {
            if let Some(v) = c.get(k) {
                exp[k] = v.clone();
            }
        }
        if let Some(d) = near(name, &exp, &got) {
            failures.push(d);
        }
    }
    assert!(failures.is_empty(), "{} of {} archives differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}
