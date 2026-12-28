//! Helpers shared by the FP19 g3 oracle tests: JSON readers for the patch set's records and a JSON comparer that checks
//! numbers to 1e-9 (relative to the value, at least 1) and everything else exactly.
#![allow(dead_code)]

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_surface::Surface;
use serde_json::Value;

pub const NUM_TOL: f64 = 1e-9;

pub fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}
pub fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
pub fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
pub fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
pub fn surf(v: &Value) -> Surface {
    cc_m3d::nurbs_json::clean_surface(v, 1_000_000).unwrap_or_else(|e| panic!("surface: {}", e.code))
}
pub fn curve(v: &Value) -> Curve {
    cc_m3d::nurbs_json::clean_curve(v, 1_000_000).unwrap_or_else(|e| panic!("curve: {}", e.code))
}

/// The differences between two JSON values: numbers to 1e-9, `null` and the strings "NaN" / "Infinity" as equals.
pub fn diff(path: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if !((a - b).abs() <= NUM_TOL * b.abs().max(1.0)) {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: length {} != {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{i}]"), x, y, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => diff(&format!("{path}.{k}"), x, y, out),
                    None => {
                        if !y.is_null() {
                            out.push(format!("{path}.{k}: missing (want {y})"));
                        }
                    }
                }
            }
            for (k, x) in a {
                if !b.contains_key(k) && !x.is_null() {
                    out.push(format!("{path}.{k}: extra ({x})"));
                }
            }
        }
        (Value::Null, Value::Null) => {}
        (a, b) => {
            if a != b {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// Assert two JSON values agree; prints up to 20 differences.
pub fn same(what: &str, got: &Value, want: &Value) {
    let mut out = Vec::new();
    diff(what, got, want, &mut out);
    assert!(out.is_empty(), "{} differences:\n{}", out.len(), out.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
