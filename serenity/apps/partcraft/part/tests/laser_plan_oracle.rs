//! laser/laser-plan.js (0.17.0) against the JS: `plan(job, input)` on 86 jobs (every mode, extra operations, leads, tabs, kerf, starts,
//! order, offset fill, pictures with dither / mask / depth, plasma, Z, rotary, place, register, hostile input) and `placer` /
//! `unplacer`. `tests/data/laser_plan_oracle.mjs` ran them under node (`tests/data/laser_plan_oracle.json`); the result objects
//! are compared whole: numbers at 1e-9 (relative), keys as sets, arrays in order.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser_plan as lp;
use serde_json::Value;

const DATA: &str = include_str!("data/laser_plan_oracle.json");

/// The JSON `JSON.stringify` writes: a non-finite number is null.
fn plain(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('\u{F8FF}') => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        _ => v.clone(),
    }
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
fn plan_matches_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let plans = data["plans"].as_array().unwrap();
    assert!(plans.len() >= 80);
    let mut bad = Vec::new();
    for (i, c) in plans.iter().enumerate() {
        let got = plain(&lp::plan(&c["job"], &c["input"]).to_json());
        close(&got, &c["out"], &format!("#{i}"), &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn placer_and_unplacer_match_the_js() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in data["places"].as_array().unwrap().iter().enumerate() {
        let p = &c["p"];
        let g = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (f, u) =
            (lp::placer(g("dx"), g("dy"), g("turn"), g("cx"), g("cy")), lp::unplacer(g("dx"), g("dy"), g("turn"), g("cx"), g("cy")));
        for (j, q) in c["pts"].as_array().unwrap().iter().enumerate() {
            let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
            let (a, b) = (f.at(x, y), u.at(x, y));
            for (name, got, want) in [("at", a, &q["at"]), ("back", b, &q["back"])] {
                let w = serde_json::json!({"x": got.x, "y": got.y});
                close(&w, want, &format!("#{i}.{j} {name}"), &mut bad);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
