//! Shared by the FP18 m4 oracle tests: compare a Rust-built JSON value with the Node oracle's, floats to a
//! relative 1e-9 (never exactly, so the tests also pass on macOS and Windows).
#![allow(dead_code)]
use serde_json::Value;

pub fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

/// `null` in the oracle stands for a JS value that JSON cannot hold (NaN, Infinity, undefined).
pub fn same(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            assert!(close(a, b), "{at}: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {a:?} vs {b:?}");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let ka: Vec<&String> = a.keys().collect();
            for k in b.keys() {
                assert!(a.contains_key(k), "{at}: missing key {k} (have {ka:?})");
            }
            for k in a.keys() {
                assert!(b.contains_key(k), "{at}: extra key {k}");
            }
            for (k, y) in b {
                if let Some(x) = a.get(k) {
                    same(x, y, &format!("{at}.{k}"));
                }
            }
        }
        _ => assert_eq!(got, want, "{at}"),
    }
}

pub fn oracle(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}
