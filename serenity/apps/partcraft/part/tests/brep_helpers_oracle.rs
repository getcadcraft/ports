//! The small pure helpers of the exact-kernel files (brep.js, brep-draw.js, brep-xcaf.js, part-kernels.js, 0.17.0) against
//! the Node oracle: `tests/data/brep_helpers_oracle.json` was made by
//!   node tests/brep_helpers_oracle.mjs <partcraft-0.17.0/app dir> tests/data/brep_helpers_oracle.json
//! from the modules as shipped. Every case is replayed and compared (1e-9 relative).

use cc_part::brep_helpers::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/brep_helpers_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: keys differ"));
                return;
            }
            for (k, v) in x {
                close(v, y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"), bad);
            }
        }
        (x, y) => {
            if x != y {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
    }
}

fn finite_or_null(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}

#[test]
fn brep_helpers_match_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let cases = d["cases"].as_array().expect("cases");
    for (ci, c) in cases.iter().enumerate() {
        let i = &c["input"];
        let got: Value = match c["fn"].as_str().unwrap_or("") {
            "refName" => json!({ "ok": ref_name(i) }),
            "hashText" => json!({ "ok": hash_text(i.as_str().unwrap_or("")) }),
            "innerPoint" => {
                let poly: Vec<[f64; 2]> = i
                    .as_array()
                    .expect("poly")
                    .iter()
                    .map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)])
                    .collect();
                json!({ "ok": inner_point(&poly).map(|p| vec![finite_or_null(p[0]), finite_or_null(p[1])]) })
            }
            "onceOnly" => {
                let segs: Vec<[f64; 4]> = i
                    .as_array()
                    .expect("segs")
                    .iter()
                    .map(|s| {
                        [
                            s[0].as_f64().unwrap_or(0.0),
                            s[1].as_f64().unwrap_or(0.0),
                            s[2].as_f64().unwrap_or(0.0),
                            s[3].as_f64().unwrap_or(0.0),
                        ]
                    })
                    .collect();
                json!({ "ok": once_only(&segs).iter().map(|s| s.to_vec()).collect::<Vec<_>>() })
            }
            "productName" => json!({ "ok": product_name(i.as_str()) }),
            "kernelInUse" => {
                let t = match i {
                    Value::Null | Value::Bool(false) => false,
                    Value::String(s) => !s.is_empty(),
                    Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
                    _ => true,
                };
                json!({ "ok": kernel_in_use(t) })
            }
            other => panic!("no fn {other}"),
        };
        close(&c["out"], &got, &format!("#{ci} {} {}", c["fn"], i.to_string().chars().take(50).collect::<String>()), &mut bad);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
