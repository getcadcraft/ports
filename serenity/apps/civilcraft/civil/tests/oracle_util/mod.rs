//! Shared by the FP19 oracle tests: JSON equality with a float tolerance (1e-9, relative for big values).
#![allow(dead_code)]
use serde_json::Value;

pub fn same(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            let tol = 1e-9 * (1.0 + x.abs().max(y.abs()));
            if !((x - y).abs() <= tol) {
                out.push(format!("{path}: {x} vs {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{path}: length {} vs {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"), out);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => same(v, w, &format!("{path}.{k}"), out),
                    None => out.push(format!("{path}.{k}: missing on the right")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    out.push(format!("{path}.{k}: missing on the left"));
                }
            }
        }
        _ => {
            if a != b {
                out.push(format!("{path}: {a} vs {b}"));
            }
        }
    }
}

/// Asserts `left` (the JavaScript's value) equals `right` (the Rust value) to 1e-9.
pub fn assert_same(left: &Value, right: &Value, what: &str) {
    let mut out = Vec::new();
    same(left, right, what, &mut out);
    assert!(out.is_empty(), "{} differences, first: {:?}", out.len(), &out[..out.len().min(8)]);
}
