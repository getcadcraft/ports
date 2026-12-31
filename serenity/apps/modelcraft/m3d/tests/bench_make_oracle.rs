//! compute/bench-make.js (0.17.0) `makeScenes()` against the JS (`tests/oracle_js/bench_make_oracle.mjs`, data in
//! `tests/data/bench_make_oracle.json`): the seven scenes; a mesh by its counts, sums, index-weighted sums, first and last values
//! (numbers at 1e-9, relative), everything else of a scene whole.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_m3d::bench_make::make_scenes;
use serde_json::{Value, json};

fn summary(a: &Value) -> Value {
    let v: Vec<f64> = a.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let n = v.len();
    json!({
        "n": n, "sum": v.iter().sum::<f64>(), "wsum": v.iter().enumerate().map(|(i, x)| (i as f64 + 1.0) * x).sum::<f64>(),
        "first": v.iter().take(6).collect::<Vec<_>>(), "last": v.iter().skip(n.saturating_sub(6)).collect::<Vec<_>>(),
    })
}
fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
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
                close(p, q, &format!("{path}/{i}"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, p) in x {
                close(p, &y[k], &format!("{path}/{k}"), bad);
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

#[test]
fn make_scenes_matches_the_js_under_node() {
    let want: Value = serde_json::from_str(include_str!("data/bench_make_oracle.json")).unwrap();
    let got = make_scenes();
    assert_eq!(got.len(), 7);
    let mut bad = Vec::new();
    for (name, s) in &got {
        let mut s = s.clone();
        let meshes: Vec<Value> = s["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| json!({ "name": m["name"], "positions": summary(&m["positions"]), "indices": summary(&m["indices"]) }))
            .collect();
        s["meshes"] = Value::Array(meshes);
        close(&s, &want[name.as_str()], name, &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
