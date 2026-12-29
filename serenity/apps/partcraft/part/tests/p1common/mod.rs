//! Shared by the FP21 slice p1 oracle tests: a Rust answer against what the 0.17.0 JS answered (floats to 1e-9; a JS NaN/Infinity is the
//! string "NaN"/"Inf"/"-Inf" in the saved JSON; a Rust non-finite mark is spelled the same way before comparing).
#![allow(dead_code)]

use cc_part::jv;
use serde_json::Value;

pub fn norm(v: &Value) -> Value {
    match v {
        Value::String(_) => match jv::nonfinite(v) {
            Some(x) if x.is_nan() => Value::String("NaN".into()),
            Some(x) if x > 0.0 => Value::String("Inf".into()),
            Some(_) => Value::String("-Inf".into()),
            None => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
        other => other.clone(),
    }
}

/// Compare `want` (the JS) with `got` (the Rust, any non-finite marks allowed).
pub fn same(want: &Value, got: &Value, path: &str, bad: &mut Vec<String>) {
    cmp(want, &norm(got), path, bad);
}

fn cmp(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: JS {x} != Rust {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length JS {} != Rust {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                cmp(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => cmp(v, w, &format!("{path}.{k}"), bad),
                    None if v.is_null() => {}
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for (k, v) in y {
                if !x.contains_key(k) && !v.is_null() {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        // a JS `undefined` (saved as null) meets a Rust NaN (a missing number)
        (Value::Null, Value::String(t)) if t == "NaN" => {}
        _ => {
            if a != b {
                bad.push(format!("{path}: JS {a} != Rust {b}"));
            }
        }
    }
}

pub fn report(name: &str, bad: &[String]) {
    assert!(bad.is_empty(), "{name}: {} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
