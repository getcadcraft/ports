//! grading.js (0.17.0) helpers `nearLine`, `keepTerrainSupport`, `outsideRuns` and `starRegion` against the module run under Node
//! (the private helpers are exported from a temporary copy of grading.js; the surfaces for starRegion are dumped from the JS TIN).
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs gr_oracle.mjs > tests/data/grading_runs_oracle.json`.
mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::grading_runs::*;
use cc_civil::tin::{Breakline, Surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/grading_runs_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn p3(v: &Value) -> P3 {
    P3 { x: v["x"].as_f64().unwrap_or(f64::NAN), y: v["y"].as_f64().unwrap_or(f64::NAN), z: v["z"].as_f64().unwrap_or(0.0) }
}
fn pts(v: &Value) -> Vec<P3> {
    list(v).iter().map(p3).collect()
}
fn bl(v: &Value) -> Breakline {
    Breakline { name: v["name"].as_str().unwrap_or("").to_string(), pts: pts(&v["pts"]), from_group: false, terrain_support: false }
}
fn bl_json(b: &Breakline) -> Value {
    json!({ "pts": b.pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<_>>() })
}
fn strip(v: &Value) -> Value {
    // the JS result lines carry name / terrainSupport; only the points are compared
    json!({ "pts": v["pts"] })
}

#[test]
fn near_line_keep_support_and_outside_runs_match_the_javascript() {
    let o = oracle();
    let line = vec![P3 { x: 0.0, y: 0.0, z: 0.0 }, P3 { x: 10.0, y: 0.0, z: 0.0 }, P3 { x: 10.0, y: 10.0, z: 0.0 }];
    for w in list(&o["near"]) {
        let l = if w["line"].is_null() { line.clone() } else { pts(&w["line"]) };
        assert_eq!(w["r"], json!(near_line(&p3(&w["p"]), &l, w["tol"].as_f64().unwrap_or(0.0))), "nearLine {w}");
    }
    for w in list(&o["keep"]) {
        let on_x30 = w["onKind"] == "x30";
        let on = move |p: &P3| on_x30 && p.x == 30.0;
        let overlays: Vec<Breakline> = list(&w["ov"]).iter().map(bl).collect();
        let got = keep_terrain_support(&bl(&w["line"]), &overlays, &on);
        let got: Vec<Value> = got.iter().map(bl_json).collect();
        let want: Vec<Value> = list(&w["r"]).iter().map(strip).collect();
        assert_same(&json!(want), &json!(got), &format!("keepTerrainSupport {} {}", w["k"], w["onKind"]));
    }
    let region = vec![
        P3 { x: 10.0, y: -5.0, z: 0.0 },
        P3 { x: 20.0, y: -5.0, z: 0.0 },
        P3 { x: 20.0, y: 5.0, z: 0.0 },
        P3 { x: 10.0, y: 5.0, z: 0.0 },
    ];
    let inside = |p: &P3| p.x >= 10.0 && p.x <= 20.0 && p.y >= -5.0 && p.y <= 5.0;
    for w in list(&o["runs"]) {
        let got: Vec<Value> = outside_runs(&bl(&w["b"]), &inside, &region).iter().map(bl_json).collect();
        let want: Vec<Value> = list(&w["r"]).iter().map(strip).collect();
        assert_same(&json!(want), &json!(got), &format!("outsideRuns {}", w["k"]));
    }
}

#[test]
fn star_region_is_the_largest_outline_round_the_triangles_a_line_touches() {
    let o = oracle();
    let cases = list(&o["star"]);
    assert!(cases.len() >= 27);
    for w in cases {
        let f = |k: &str| list(&w["s"][k]).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>();
        let tris: Vec<u32> = list(&w["s"]["tris"]).iter().map(|v| v.as_u64().unwrap_or(0) as u32).collect();
        let s = Surface::new(f("x"), f("y"), f("z"), tris, w["s"]["ox"].as_f64().unwrap_or(0.0), w["s"]["oy"].as_f64().unwrap_or(0.0));
        let lines: Vec<Breakline> = list(&w["lines"]).iter().map(bl).collect();
        let got =
            star_region(&s, &lines).map_or(Value::Null, |p| json!(p.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>()));
        assert_same(&w["r"], &got, &format!("starRegion {} {}", w["sk"], w["lk"]));
    }
}
