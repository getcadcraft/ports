//! Helpers of the `smlib_*` oracle tests: the comparison of a Rust result with the JavaScript's JSON (floats to 1e-9), and
//! `summ`, the same summary of long number arrays the Node scripts apply (`{ n, sum, first, last }` for more than 40 numbers).
#![allow(dead_code)]

use serde_json::{Value, json};

pub const TOL: f64 = 1e-9;

pub fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

pub fn summ(x: &Value) -> Value {
    match x {
        Value::Array(a) => {
            if a.len() > 40 && a.iter().all(|v| v.is_number()) {
                let s: f64 = a.iter().map(|v| v.as_f64().unwrap_or(0.0)).sum();
                let n = a.len();
                return json!({ "n": n, "sum": s, "first": a[..3], "last": a[n - 3..] });
            }
            Value::Array(a.iter().map(summ).collect())
        }
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), summ(v))).collect()),
        _ => x.clone(),
    }
}

/// Every key of `exp` must be in `got` with an equal value (numbers to `TOL`, relative above 1). Returns the first difference.
pub fn diff(path: &str, exp: &Value, got: &Value) -> Option<String> {
    match (exp, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() <= TOL * a.abs().max(1.0) { None } else { Some(format!("{path}: expected {a}, got {b}")) }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected {} items, got {}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (x, y))| diff(&format!("{path}[{i}]"), x, y))
        }
        (Value::Object(a), Value::Object(b)) => a.iter().find_map(|(k, x)| match b.get(k) {
            Some(y) => diff(&format!("{path}.{k}"), x, y),
            None => Some(format!("{path}: key {k} missing")),
        }),
        (Value::String(a), Value::Null) if matches!(a.as_str(), "NaN" | "Infinity" | "-Infinity") => None,
        (a, b) => {
            if a == b {
                None
            } else {
                Some(format!("{path}: expected {a}, got {b}"))
            }
        }
    }
}

pub fn assert_same(path: &str, exp: &Value, got: &Value) {
    if let Some(d) = diff(path, exp, got) {
        panic!("{d}");
    }
}
