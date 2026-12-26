//! The project file's later keys against model.js run under node: `toJSON` writes `formatVersion`, bids, awards, bidreqs, the
//! sign-off, the sealed hand-over (`handoverOut`), the working copy's origin, the marks seen, the shell modules' JSON and the
//! accepted problems; `readProject` reads them back (a sign-off or a hand-over is kept only while the figures are the signed ones).
//! Oracle data: tests/data/project_file_oracle.json, made with `node pj.mjs > project_file_oracle.json`: a script that builds
//! takeoffs with model.js and level.js, writes them with toJSON / handoverJSON and reads the files (some changed, some with a bad
//! seal) with readProject, keeping the file, the state and the warnings.

use cc_takeoff::model::{project_json, read_project};
use serde_json::Value;

fn oracle() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("data/project_file_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

/// Same data; numbers to 1e-9; key order is not compared (the Rust state keeps its own insertion order).
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for (k, v) in x {
                same(v, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn files_read_as_the_js_reads_them() {
    let cases = oracle();
    assert_eq!(cases.len(), 9);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("?");
        let r = read_project(&c["file"]).ok();
        assert!(r.is_some(), "{name}: read");
        let Some(r) = r else { continue };
        same(&r.state, &c["state"], &format!("{name}.state"));
        let warns: Vec<&str> = c["warnings"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        assert_eq!(r.warnings.len(), warns.len(), "{name}: warnings {:?}", r.warnings);
        for (got, key) in r.warnings.iter().zip(&warns) {
            assert!(!got.is_empty() && got != key || key.contains(' '), "{name}: the warning {got:?} is the English of {key:?}");
        }
    }
}

#[test]
fn states_are_written_as_the_js_writes_them() {
    let cases = oracle();
    let mut n = 0;
    for c in &cases {
        if c["mem"].is_null() {
            continue;
        }
        n += 1;
        let name = c["name"].as_str().unwrap_or("?");
        let got = project_json(&c["mem"], c["at"].as_str().unwrap_or(""));
        same(&got, &c["file"], &format!("{name}.file"));
    }
    assert_eq!(n, 4);
}
