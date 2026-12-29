//! drawing.js (0.17.0) against the module run under Node: every shape kind on a set of clicked places (open, closed, with and without
//! z and a ground), the preview, move / rotate / centre, the offsets on both sides and in and out, and the conversions.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs dw_oracle.mjs > tests/data/drawing_oracle.json`.
mod oracle_util;
use cc_civil::drawing::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/drawing_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn z_at(x: f64, y: f64) -> Option<f64> {
    if x > 50.0 { None } else { Some(0.1 * x + 0.2 * y) }
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

#[test]
fn shapes_are_built_and_previewed_as_the_javascript_does() {
    let o = oracle();
    let b = list(&o["build"]);
    assert!(b.len() > 300);
    for (i, w) in b.iter().enumerate() {
        let f: &dyn Fn(f64, f64) -> Option<f64> = &z_at;
        let got = build_shape(s(&w["k"]), &list(&w["s"]), w["closed"] == true, if w["z"] == true { Some(f) } else { None });
        assert_same(&w["r"], &got, &format!("build {i} {} {}", w["k"], w["s"]));
    }
    for (i, w) in list(&o["preview"]).iter().enumerate() {
        let c = if w["c"].is_null() { None } else { Some(&w["c"]) };
        let got = json!(preview_path(s(&w["k"]), &list(&w["s"]), c));
        assert_same(&w["r"], &got, &format!("preview {i} {} {}", w["k"], w["s"]));
    }
    assert_eq!(o["need"]["arc"], json!(need("arc")));
    assert_eq!(o["need"]["rect"], json!(need("rect")));
    assert_eq!(o["need"]["line"], json!(need("line")));
    assert_eq!(o["need"]["circle"], json!(need("circle")));
    assert_eq!(need("polyline"), None);
}

#[test]
fn moves_turns_offsets_and_conversions_match_the_javascript() {
    let o = oracle();
    let feats = o["F"].as_object().cloned().unwrap_or_default();
    for w in list(&o["xform"]) {
        let k = s(&w["k"]);
        let f = &feats[k];
        assert_same(&w["move"], &move_shape(f, 3.5, -2.0), &format!("move {k}"));
        assert_same(&w["rot"], &rotate_shape(f, 1.0, 2.0, 0.7), &format!("rotate {k}"));
        assert_same(&w["rot2"], &rotate_shape(f, 0.0, 0.0, std::f64::consts::PI / 2.0), &format!("rotate quarter {k}"));
        let c = centre_of(f);
        assert_same(&w["centre"], &json!({ "x": c.0, "y": c.1 }), &format!("centre {k}"));
    }
    for w in list(&o["offset"]) {
        let k = s(&w["k"]);
        for c in list(&w["offs"]) {
            let d: f64 = s(&c["d"]).parse().unwrap_or(f64::NAN);
            assert_same(&c["r"], &offset_shape(&feats[k], d, s(&c["side"])), &format!("offset {k} {} {}", c["d"], c["side"]));
        }
    }
    for w in list(&o["conv"]) {
        let k = s(&w["k"]);
        let f = &feats[k];
        assert_same(&w["pad"], &to_pad_points(f).map_or(Value::Null, Value::Array), &format!("pad {k}"));
        assert_same(&w["parcel"], &to_parcel_points(f).map_or(Value::Null, Value::Array), &format!("parcel {k}"));
        assert_same(&w["data"], &to_feature_data(f, None, "ft"), &format!("data {k}"));
        let zf: &dyn Fn(f64, f64) -> Option<f64> = &z_at;
        assert_same(&w["dataZ"], &to_feature_data(f, Some(zf), "m"), &format!("dataZ {k}"));
    }
    for w in list(&o["is"]) {
        let name = s(&w[0]);
        let got = match name {
            "none" => is_drawn(&Value::Null),
            "plain" => is_drawn(&json!({ "pts": [] })),
            "bogus" => is_drawn(&json!({ "shape": "spline" })),
            k => is_drawn(&feats[k]),
        };
        assert_eq!(w[1], json!(got), "isDrawn {name}");
    }
    let ids: Vec<Value> =
        drawn_shapes(&json!({ "features": [feats["line"], { "pts": [] }, feats["rect"]] })).iter().map(|f| f["id"].clone()).collect();
    assert_eq!(o["drawn"], json!(ids));
    assert_same(&o["nodata"], &to_feature_data(&json!({ "pts": [] }), None, "ft"), "no points");
}
