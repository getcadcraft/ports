//! Shared by the FP22 slice b2 oracle tests: runs the cases of an oracle file (`{ cases: [{ fn, args, out: { ok } | { throws } }] }`)
//! through a Rust dispatcher and compares the results (numbers to 1e-9, null-valued keys as absent).
#![allow(dead_code)]
use serde_json::Value as J;

pub fn same(a: &J, b: &J, path: &str) -> Result<(), String> {
    match (a, b) {
        (J::Number(x), J::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())) { Ok(()) } else { Err(format!("{path}: {x} vs {y}")) }
        }
        (J::Array(x), J::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: length {} vs {}: {a} vs {b}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (J::Object(x), J::Object(y)) => {
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&J::Null), &format!("{path}.{k}"))?;
            }
            for (k, v) in y {
                if !x.contains_key(k) && !v.is_null() {
                    return Err(format!("{path}: key {k} missing on the left"));
                }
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

/// Runs every case through `run(fn, args)`: `Some(Ok(v))` a result, `Some(Err(text))` where the JavaScript throws, `None` no such function.
/// Returns the failures; `min` is the least number of cases that must have run.
pub fn check(oracle: &str, min: usize, run: &dyn Fn(&str, &[J]) -> Option<Result<J, String>>) -> Vec<String> {
    check_doc(oracle, min, &|f, a, _| run(f, a))
}

/// As [`check`], the dispatcher also gets the whole oracle document (for the shared inputs an oracle keeps beside its cases).
pub fn check_doc(oracle: &str, min: usize, run: &dyn Fn(&str, &[J], &J) -> Option<Result<J, String>>) -> Vec<String> {
    let doc: J = serde_json::from_str(oracle).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"].as_array().cloned().unwrap_or_default();
        match run(f, &args, &doc) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                let want = &c["out"];
                match (got, want.get("ok"), want.get("throws")) {
                    (Ok(g), Some(w), _) => {
                        if let Err(e) = same(w, &g, &format!("{f}#{i}")) {
                            bad.push(format!("{e} (args {})", c["args"]));
                        }
                    }
                    (Err(_), None, Some(_)) => {}
                    (Err(e), Some(_), _) => bad.push(format!("{f}#{i}: Rust fails ({e}), the JavaScript returns (args {})", c["args"])),
                    (Ok(g), None, Some(t)) => {
                        bad.push(format!("{f}#{i}: the JavaScript throws ({t}), Rust returns {g} (args {})", c["args"]))
                    }
                    _ => bad.push(format!("{f}#{i}: odd oracle row")),
                }
            }
        }
    }
    assert!(ran >= min, "only {ran} cases ran");
    bad
}
