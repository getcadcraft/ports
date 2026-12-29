//! geo-run.js (0.17.0) `runProfile`, `slopeGeometry`, `runSlope` and `runSettlement` against the module run under Node.
//! Oracle: `node --import <loader> scratch/gs_oracle.mjs > tests/data/geo_run_soil_oracle.json` (borings and a probe, two sections, slopes
//! with a search and with a given circle, in both units, a missing section, no ground, ground that stops; settlements with every load
//! option, a probe, a missing boring). The ground is a plane the oracle script wrote: z = 100.5 + 0.02 x - 0.01 y for -5 <= x <= 140
//! (`part`: nothing beyond x = 90). A NaN or infinity is `null` in the JSON.
mod oracle_util;
use cc_civil::geo_run::*;
use oracle_util::assert_same;
use serde_json::Value;

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn js(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" || s == "$Inf" || s == "$-Inf" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(js).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), js(x))).collect()),
        x => x.clone(),
    }
}
fn plane(x: f64, y: f64) -> Option<f64> {
    if !(-5.0..=140.0).contains(&x) { None } else { Some(100.5 + 0.02 * x - 0.01 * y) }
}
fn part(x: f64, y: f64) -> Option<f64> {
    if x > 90.0 { None } else { plane(x, y) }
}
fn ground_of(name: &str) -> Option<&'static dyn Fn(f64, f64) -> Option<f64>> {
    match name {
        "full" => Some(&plane),
        "part" => Some(&part),
        _ => None,
    }
}

#[test]
fn profiles_slopes_and_settlements_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/geo_run_soil_oracle.json")).unwrap_or(Value::Null);
    let geo = &o["geo"];
    for r in list(&o["profile"]) {
        let step = r[2].as_f64();
        let got = run_profile(geo, &r[1], r[0].as_str().unwrap_or("m"), step).unwrap_or(Value::Null);
        assert_same(&r[3], &js(&got), &format!("runProfile {} {}", r[0], r[1]));
    }
    for r in list(&o["slopeGeo"]) {
        let got = slope_geometry(geo, &r[1], r[0].as_str().unwrap_or("m"), ground_of(r[2].as_str().unwrap_or("")));
        assert_same(&r[3], &js(&got), &format!("slopeGeometry {} {}", r[0], r[2]));
    }
    for r in list(&o["slope"]) {
        let got = run_slope(geo, &r[1], r[0].as_str().unwrap_or("m"), ground_of(r[2].as_str().unwrap_or("")), None, 60.0);
        assert_same(&r[3], &js(&got), &format!("runSlope {} {}", r[0], r[2]));
    }
    for r in list(&o["circleRuns"]) {
        let got = run_slope(geo, &r[1], r[0].as_str().unwrap_or("m"), Some(&plane), Some(&r[2]), 40.0);
        assert_same(&r[3], &js(&got), &format!("runSlope circle {} {}", r[0], r[2]));
    }
    for r in list(&o["settle"]) {
        assert_same(&r[2], &js(&run_settlement(geo, &r[1], r[0].as_str().unwrap_or("m"))), &format!("runSettlement {} {}", r[0], r[1]));
    }
}
