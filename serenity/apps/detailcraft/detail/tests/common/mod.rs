//! Shared helpers of the oracle tests: the JS side writes NaN and infinities as "@nan", "@inf", "@-inf".
#![allow(dead_code)]

use serde_json::Value;

pub fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
pub fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
pub fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
pub fn v3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
pub fn pts(v: &Value) -> Vec<[f64; 3]> {
    arr(v).iter().map(v3).collect()
}
/// Deep equality, numbers to 1e-9; a NaN is null on the Rust side and "@nan" on the JS side; a key the JS leaves out may be null here.
pub fn deq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), w) => assert!(close(a.as_f64().unwrap_or(f64::NAN), n(w)), "{at}: {got} vs {want}"),
        (Value::Null, Value::String(s)) if s.starts_with('@') => {}
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {got} vs {want}");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                deq(x, y, &format!("{at}/{i}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let ka: Vec<&String> = a.keys().filter(|k| !a[*k].is_null() || b.contains_key(*k)).collect();
            let kb: Vec<&String> = b.keys().collect();
            assert_eq!(ka.len(), kb.len(), "{at}: keys {ka:?} vs {kb:?}");
            for k in kb {
                deq(a.get(k).unwrap_or(&Value::Null), &b[k], &format!("{at}/{k}"));
            }
        }
        (a, b) => assert_eq!(a, b, "{at}"),
    }
}
