//! `countmarker.js` against the JS module run under node. Oracle data: tests/data/countmarker_oracle.json, made with
//! `node cm.mjs > countmarker_oracle.json` (a script that imports app/countmarker.js and calls markerKey, markerPx,
//! markerPdfRadius, crowding and pageMarkerRadius on hostile keys, user units and point sets; Infinity written as "inf").

use cc_takeoff::countmarker::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/countmarker_oracle.json")).unwrap_or(Value::Null)
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "inf" => f64::INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn same(a: f64, b: f64) -> bool {
    (a == b) || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().map(|l| l.iter().map(|p| [num(&p[0]), num(&p[1])]).collect()).unwrap_or_default()
}

#[test]
fn keys_and_radii() {
    let o = oracle();
    let list = o["keys"].as_array().cloned().unwrap_or_default();
    assert!(list.len() >= 10);
    for c in &list {
        let k = c["k"].as_str().unwrap_or("");
        assert_eq!(marker_key(k), c["key"].as_str().unwrap_or("?"), "key of {k:?}");
        assert!(same(marker_px(k), num(&c["px"])), "px of {k:?}");
        for (i, u) in [1.0, 0.0, -1.0, 2.0, 0.5].iter().enumerate() {
            assert!(same(marker_pdf_radius(k, *u), num(&c["pdf"][i])), "pdf radius of {k:?} at {u}");
        }
    }
}

#[test]
fn crowding_and_page_radius() {
    let o = oracle();
    let crowd = o["crowd"].as_array().cloned().unwrap_or_default();
    assert!(crowd.len() >= 27);
    for c in &crowd {
        let want = num(&c["v"]);
        let got = crowding(&pts(&c["pts"]), num(&c["same"]));
        assert!(same(got, want), "crowding {} same {}: {got} vs {want}", c["name"], c["same"]);
    }
    let page = o["page"].as_array().cloned().unwrap_or_default();
    assert!(page.len() >= 100);
    for c in &page {
        let got = page_marker_radius(c["k"].as_str().unwrap_or(""), &pts(&c["pts"]), num(&c["u"]));
        assert!(same(got, num(&c["v"])), "page radius {} {} {}: {got}", c["name"], c["k"], c["u"]);
    }
}

#[test]
fn the_constants() {
    let o = oracle();
    assert_eq!(MARKER_DEFAULT, o["consts"][0].as_str().unwrap_or(""));
    assert!(same(PT_PER_PX, num(&o["consts"][1])));
    assert!(same(OUTLINE, num(&o["consts"][2])));
    assert!(same(SELECTED, num(&o["consts"][3])));
    for (k, px) in MARKER_SIZES {
        assert!(same(px, num(&o["consts"][4][k])), "{k}");
    }
}
