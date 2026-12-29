//! point-create.js 0.17.0 geodesics, ellipsoids, slopes — against the JavaScript.
//! Oracle: `node scratch/pc_oracle.mjs > tests/data/point_create_geo_oracle.json` (imports point-create.js of CivilCraft 0.17.0).
mod oracle_util;
use cc_civil::point_create_geo::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/point_create_geo_oracle.json")).unwrap_or(Value::Null)
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn ground(x: f64, y: f64) -> Option<f64> {
    if !(-100.0..=100.0).contains(&x) || !(-100.0..=100.0).contains(&y) { None } else { Some(0.02 * x + 0.5 * (y / 10.0).sin()) }
}

#[test]
fn geodesics_match_the_javascript() {
    let o = oracle();
    let ins = o["inverseIn"].as_array().cloned().unwrap_or_default();
    let got: Vec<Value> = ins
        .iter()
        .map(|a| {
            let n = nums(a);
            geodetic_inverse(n[0], n[1], n[2], n[3], &GRS80)
        })
        .collect();
    assert_same(&o["inverse"], &Value::Array(got), "inverse");
    let ins = o["directIn"].as_array().cloned().unwrap_or_default();
    let got: Vec<Value> = ins
        .iter()
        .map(|a| {
            let n = nums(a);
            geodetic_direct(n[0], n[1], n[2], n[3], &GRS80)
        })
        .collect();
    assert_same(&o["direct"], &Value::Array(got), "direct");
    assert_same(&o["directSphere"], &geodetic_direct(10.0, 10.0, 45.0, 1000.0, &Ellipsoid { a: 6_371_000.0, f: 0.0 }), "sphere");
    assert_same(&o["directBad"], &geodetic_direct(10.0, 10.0, 45.0, 1000.0, &Ellipsoid { a: -1.0, f: 0.0 }), "bad");
}

#[test]
fn ellipsoids_and_slopes_match_the_javascript() {
    let o = oracle();
    let defs = o["defs"].as_array().cloned().unwrap_or_default();
    let got: Vec<Value> = defs
        .iter()
        .map(|d| match ellipsoid_of(d.as_str().unwrap_or("")) {
            Some(e) => json!({ "a": e.a, "f": e.f }),
            None => Value::Null,
        })
        .collect();
    assert_same(&o["ell"], &Value::Array(got), "ellipsoidOf");
    let sl = o["slIn"].as_array().cloned().unwrap_or_default();
    let got: Vec<Value> = sl.iter().map(|s| slope_ratio(s.as_str().unwrap_or("")).map_or(Value::Null, |v| json!(v))).collect();
    assert_same(&o["slopeRatio"], &Value::Array(got), "slopeRatio");
    #[allow(clippy::type_complexity)]
    let cases: [((f64, f64, f64), f64, f64, &str); 10] = [
        ((0.0, 0.0, 5.0), 0.0, 0.5, "either"),
        ((0.0, 0.0, -5.0), 0.0, 0.25, "either"),
        ((0.0, 0.0, 5.0), 0.0, 0.5, "up"),
        ((0.0, 0.0, 0.0005), 0.0, 1.0, "down"),
        ((0.0, 0.0, 5.0), 0.0, 0.0, "down"),
        ((0.0, 0.0, f64::NAN), 0.0, 1.0, "either"),
        ((500.0, 0.0, 5.0), 0.0, 1.0, "either"),
        ((90.0, 0.0, 50.0), 0.0, 0.1, "either"),
        ((0.0, 0.0, 5.0), 1.0, 0.3, "down"),
        ((0.0, 0.0, 5.0), std::f64::consts::PI, 0.05, "down"),
    ];
    let got: Vec<Value> = cases.iter().map(|(f, t, s, side)| slope_to_ground(*f, *t, *s, side, &ground, &SlopeOpts::new(200.0))).collect();
    assert_same(&o["sg"], &Value::Array(got), "slopeToGround");
    let mut so = SlopeOpts::new(200.0);
    so.step = Some(3.0);
    assert_same(&o["sgStep"], &slope_to_ground((0.0, 0.0, 5.0), 0.3, 0.5, "down", &ground, &so), "step");
    assert_same(&o["sgBadMax"], &slope_to_ground((0.0, 0.0, 5.0), 0.3, 0.5, "down", &ground, &SlopeOpts::new(0.0)), "badmax");
}
