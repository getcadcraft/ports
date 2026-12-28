// Shared by the fp19f_* oracle tests (slice f): compares JSON with floats to 1e-9 and runs the oracle's cases.
#![allow(dead_code)]
use serde_json::Value as J;

/// `a` and `b` are the same JSON: numbers within 1e-9 (relative for large ones), objects by key, arrays in order.
pub fn same(a: &J, b: &J, path: &str) -> Result<(), String> {
    match (a, b) {
        (J::Number(x), J::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())) { Ok(()) } else { Err(format!("{path}: {x} vs {y}")) }
        }
        (J::Array(x), J::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: length {} vs {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (J::Object(x), J::Object(y)) => {
            let kx: Vec<&String> = x.keys().filter(|k| !x[*k].is_null()).collect();
            let ky: Vec<&String> = y.keys().filter(|k| !y[*k].is_null()).collect();
            for k in &kx {
                if !y.contains_key(*k) && !x[*k].is_null() {
                    return Err(format!("{path}: key {k} missing on the right"));
                }
            }
            for k in &ky {
                if !x.contains_key(*k) && !y[*k].is_null() {
                    return Err(format!("{path}: key {k} missing on the left"));
                }
            }
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&J::Null), &format!("{path}.{k}"))?;
            }
            Ok(())
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} vs {b}"))
            }
        }
    }
}
/// Runs every case of the oracle through `run(fn, args)` and returns the failures.
pub fn check(oracle: &str, run: &dyn Fn(&str, &[J]) -> Option<J>) -> Vec<String> {
    let doc: J = serde_json::from_str(oracle).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"].as_array().cloned().unwrap_or_default();
        match run(f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = same(&c["out"], &got, &format!("{f}#{i}")) {
                    bad.push(format!("{e} (args {})", serde_json::to_string(&args).unwrap_or_default()));
                }
            }
        }
    }
    assert!(ran > 0);
    bad
}
