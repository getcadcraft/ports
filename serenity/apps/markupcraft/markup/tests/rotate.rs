//! `rotate.js` against the JS run under node. Oracle data: tests/data/rotate_oracle.json, made with `node ro.mjs >
//! rotate_oracle.json` (a script that imports app/rotate.js and runs turnable, rotateCenter and rotatePatch on 17 markups (lines,
//! an area with a cut-out, boxes, text, a callout, a locked one, ones with nothing to turn) at 21 angles (quarter turns, near
//! quarter turns, negative, huge, NaN, ±Infinity) about the markup's own centre and two given centres).

use cc_markup::json::markup_from_value;
use cc_markup::rotate::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rotate_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            assert!(near(x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN)), "{path}: {x} vs {y}");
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
fn how_a_markup_turns() {
    let o = oracle();
    let rows = list(&o["turnable"]);
    assert_eq!(rows.len(), 17);
    for r in &rows {
        let m = markup_from_value(&r["m"]);
        assert_eq!(turnable(&m), r["v"].as_str(), "turnable {}", r["m"]["id"]);
    }
}

#[test]
fn centers_and_patches() {
    let o = oracle();
    let all: Vec<_> = list(&o["turnable"]).iter().map(|r| markup_from_value(&r["m"])).collect();
    for c in &list(&o["center"]) {
        let ids: Vec<&str> = c["ids"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let picked: Vec<&_> = ids.iter().filter_map(|id| all.iter().find(|m| m.id == *id)).collect();
        let got = rotate_center(&picked);
        let want = list(&c["v"]);
        assert!(
            near(got[0], want[0].as_f64().unwrap_or(f64::NAN)) && near(got[1], want[1].as_f64().unwrap_or(f64::NAN)),
            "center of {ids:?}"
        );
    }
    let rows = list(&o["patch"]);
    assert_eq!(rows.len(), 17 * 21 * 3);
    for r in &rows {
        let m = all.iter().find(|m| Some(m.id.as_str()) == r["id"].as_str());
        let Some(m) = m else { panic!("markup {}", r["id"]) };
        let deg = match &r["deg"] {
            Value::String(s) if s == "@NaN" => f64::NAN,
            Value::String(s) if s == "@Inf" => f64::INFINITY,
            Value::String(s) if s == "@-Inf" => f64::NEG_INFINITY,
            other => other.as_f64().unwrap_or(f64::NAN),
        };
        let c = r["c"].as_array().map(|l| [l[0].as_f64().unwrap_or(0.0), l[1].as_f64().unwrap_or(0.0)]);
        let got = rotate_patch(m, deg, c).unwrap_or(Value::Null);
        same(&got, &r["v"], &format!("{} at {} about {}", r["id"], r["deg"], r["c"]));
    }
}
