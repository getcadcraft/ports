//! `handlecolor.js` and `handles-item-to.js` against the JS run under node (no canvas, as under Node). Oracle data:
//! tests/data/handlecolor_oracle.json, made with `node hc.mjs > handlecolor_oracle.json` (a script that imports both modules and
//! calls contrast / handleColor on 31 colors × 4 backgrounds, handleMode, readHandlesSetting and markHandleColor).

use cc_takeoff::handlecolor::*;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/handlecolor_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn contrast_and_handle_color() {
    let o = oracle();
    let rows = list(&o["contrast"]);
    assert!(rows.len() >= 120);
    for r in &rows {
        let (a, b) = (r["a"].as_str().unwrap_or(""), r["b"].as_str().unwrap_or(""));
        let got = contrast(a, b);
        match r["v"].as_f64() {
            Some(w) => assert!((got - w).abs() <= 1e-9 * (1.0 + w.abs()), "contrast {a:?} on {b:?}: {got} vs {w}"),
            None => assert!(got.is_nan(), "contrast {a:?} on {b:?} should be NaN, got {got}"),
        }
        assert_eq!(handle_color(a, b, "#f0f"), r["h"].as_str().unwrap_or(""), "handle color {a:?} on {b:?}");
    }
}

#[test]
fn the_mode_and_the_setting() {
    let o = oracle();
    for r in list(&o["mode"]) {
        let on = if r["v"] == json!("undef") { None } else { Some(r["v"].clone()) };
        assert_eq!(handle_mode(on.as_ref()), r["r"].as_str().unwrap_or(""), "mode of {}", r["v"]);
    }
    let rows = list(&o["setting"]);
    assert!(rows.len() >= 12);
    for r in &rows {
        assert_eq!(read_handles_setting(r["s"].as_str()), r["v"].as_bool().unwrap_or(false), "setting {}", r["s"]);
    }
}

#[test]
fn a_marks_handle_color() {
    let o = oracle();
    let rows = list(&o["mark"]);
    assert!(rows.len() >= 60);
    for r in &rows {
        let item = if r["it"].is_null() { None } else { Some(r["it"].clone()) };
        let on = if r["on"] == json!("undef") { None } else { Some(r["on"].clone()) };
        let got = mark_handle_color(item.as_ref(), on.as_ref(), r["bg"].as_str().unwrap_or(""), "NORMAL");
        assert_eq!(got, r["v"].as_str().unwrap_or(""), "item {} on {} bg {}", r["it"], r["on"], r["bg"]);
    }
}
