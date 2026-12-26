//! JS-oracle tests for `cc_m3d::map_under` (map-under.js, tag modelcraft-v0.16.0, Node): the radii, the ground
//! per Mercator metre, `localToLonLat` / `lonLatToLocal` (date line, the pole, huge offsets), `estimateKeptBytes`,
//! `isMapDef`, and `placeSquare` / `placedKeys` / `shownSquares` on a real model.
//! Oracle: `node map_under.mjs > data/map_under_oracle.json` (run in the sandbox; the script imports the JS module).

mod m4common;
use cc_m3d::map_under::*;
use cc_m3d::model::Model;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/map_under_oracle.json");

fn arr(v: &Value) -> &Vec<Value> {
    static EMPTY: Vec<Value> = Vec::new();
    v.as_array().unwrap_or(&EMPTY)
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn radii_and_ground_per_mercator() {
    let o = oracle(ORACLE);
    for r in arr(&o["radii"]) {
        let lat = f(&r[0]);
        let (n, m) = radii_at(lat);
        same(&json!({"N": n, "M": m}), &r[1], "radii");
    }
    for r in arr(&o["gpm"]) {
        let (x, y) = ground_per_mercator(f(&r[0]));
        same(&json!({"x": x, "y": y}), &r[1], "gpm");
    }
}

#[test]
fn lon_lat_both_ways() {
    let o = oracle(ORACLE);
    for r in arr(&o["l2ll"]) {
        let at = (f(&r[0]["lat"]), f(&r[0]["lon"]));
        let got = local_to_lon_lat(at, f(&r[1][0]), f(&r[1][1]));
        let got = got.map_or(Value::Null, |(a, b)| json!([a, b]));
        same(&got, &r[2], "l2ll");
    }
    for r in arr(&o["ll2l"]) {
        let at = (f(&r[0]["lat"]), f(&r[0]["lon"]));
        let (x, y) = lon_lat_to_local(at, f(&r[1][0]), f(&r[1][1]));
        same(&json!([x, y]), &r[2], "ll2l");
    }
    for r in arr(&o["kept"]) {
        same(&json!(estimate_kept_bytes(f(&r[0]))), &r[1], "kept");
    }
    assert!(is_map_def(&{
        let mut d = cc_m3d::Def::new("a", "component", "a");
        d.starter = Some("map-under-x".into());
        d
    }));
    assert!(!is_map_def(&cc_m3d::Def::new("a", "component", "a")));
}

fn state(m: &Model) -> Value {
    let defs: Vec<Value> = m
        .defs
        .values()
        .map(|d| json!([d.id, d.name, d.starter, d.faces.len(), d.verts.len()]))
        .collect();
    let sq: Vec<Value> = shown_squares(m).iter().map(|(k, mm)| json!({"key": k, "m": mm.to_vec()})).collect();
    json!([defs, placed_keys(m), sq])
}

#[test]
fn place_square_on_a_model() {
    let o = oracle(ORACLE);
    let mut m = Model::new();
    m.change("x", |m| place_square(m, "map-under-ab", 500.0, 0.1, "Map")).expect("place");
    same(&state(&m), &o["model"][0], "model0");
    m.change("y", |m| place_square(m, "map-under-cd", 200.0, -2.0, "Map")).expect("place");
    same(&state(&m), &o["model"][1], "model1");
}
