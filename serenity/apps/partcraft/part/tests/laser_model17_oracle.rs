//! The 0.17 changes of laser/laser-model.js against the JS: `kept` on an off layer (MW.1341), `job.kerfGrid` (MW.1796), and `putBack` /
//! `onlyThis` that bring a layer back as what it kept; also `cleanJob`, `jobFor`, `turnAllOff`, `putBack`, `onlyThis` on the 0.17.0 module.
//! `tests/data/laser_model17_oracle.mjs` ran them under node (`tests/data/laser_model17_oracle.json`); every case is replayed and compared,
//! numbers at 1e-9 (relative); object keys compared as sets and in order.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser as l;
use serde_json::Value;

const DATA: &str = include_str!("data/laser_model17_oracle.json");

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
            let (kx, ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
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
fn laser_model_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert!(cases.len() > 100);
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let a = c["args"].as_array().unwrap();
        let name = format!("#{i} {}", c["fn"]);
        let mem = |v: &Value| if v.is_null() { None } else { Some(v.clone()) };
        match c["fn"].as_str().unwrap() {
            "cleanJob" => close(&l::clean_job(Some(&a[0])), &c["out"], &name, &mut bad),
            "jobFor" => {
                let names: Vec<Value> = a[1].as_array().unwrap().clone();
                close(&l::job_for(&a[0], &names), &c["out"], &name, &mut bad);
            }
            "turnAllOff" => {
                let mut j = a[0].clone();
                let r = l::turn_all_off(&mut j);
                close(&r, &c["out"], &name, &mut bad);
                close(&j, &c["after"], &format!("{name} after"), &mut bad);
            }
            "putBack" => {
                let mut j = a[0].clone();
                let m = mem(&a[1]);
                let r = l::put_back(&mut j, m.as_ref(), a[2].as_bool().unwrap_or(false));
                close(&serde_json::json!(r), &c["out"], &name, &mut bad);
                close(&j, &c["after"], &format!("{name} after"), &mut bad);
            }
            "onlyThis" => {
                let mut j = a[0].clone();
                let m = mem(&a[2]);
                let r = l::only_this(&mut j, &a[1], m.as_ref());
                close(&r, &c["out"], &name, &mut bad);
                close(&j, &c["after"], &format!("{name} after"), &mut bad);
            }
            other => panic!("unknown {other}"),
        }
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}
