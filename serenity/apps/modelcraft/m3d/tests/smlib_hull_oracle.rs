//! JS-oracle test for `cc_m3d::smlib_hull` (kernel-smlib/hull.js of the 0.17.0 tree, run under Node). Expected values are in
//! `data/smlib_hull_oracle.json`, made with `node tests/oracle_js/o_smlib_hull.mjs > tests/data/smlib_hull_oracle.json`
//! (`MC_APP` names the app folder). Floats to 1e-9; number arrays over 40 entries are `{ n, sum, first, last }`.

mod smlib_support;

use cc_m3d::smlib_hull::*;
use cc_m3d::smlib_topo::V3;
use serde_json::{Value, json};
use smlib_support::*;

const ORACLE: &str = include_str!("data/smlib_hull_oracle.json");

fn v3(v: &Value) -> V3 {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn pts(v: &Value) -> Vec<V3> {
    v.as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}
fn flat3(a: &[V3]) -> Vec<f64> {
    a.iter().flatten().copied().collect()
}

#[test]
fn hull_of_points_matches_js() {
    let o = parse(ORACLE);
    for (name, case) in o["points"].as_object().unwrap().iter() {
        let input = if name == "many" {
            (0..401).map(|i| [f64::from(i), f64::from(i * i % 7), f64::from(i % 3)]).collect()
        } else {
            pts(&case["input"])
        };
        let got = match hull_of_points(&input) {
            None => Value::Null,
            Some(h) => json!({ "faces": h.faces, "size": h.size }),
        };
        assert_same(name, &case["r"], &got);
    }
}

#[test]
fn minkowski_matches_js() {
    let o = parse(ORACLE);
    for name in ["boxTet", "empty"] {
        let c = &o["minkowski"][name];
        assert_same(name, &c["r"], &json!(minkowski_points(&pts(&c["v"]), &pts(&c["w"]))));
    }
    let all = minkowski_points(&pts(&o["points"]["box"]["input"]), &pts(&o["points"]["oct"]["input"]));
    let h = hull_of_points(&all).unwrap();
    assert_same("hullBoxOct", &o["minkowski"]["hullBoxOct"], &json!({ "faces": h.faces, "size": h.size }));
}

fn circ(v: &Value) -> HullCircle {
    HullCircle { c: v3(&v["c"]), x: v3(&v["x"]), y: v3(&v["y"]), r: v["r"].as_f64().unwrap_or(f64::NAN) }
}

#[test]
fn hull_of_circles_matches_js() {
    let o = parse(ORACLE);
    let s2 = std::f64::consts::FRAC_1_SQRT_2;
    let normals = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [s2, 0.0, s2], [-0.6, 0.8, 0.0]];
    for (name, case) in o["circles"].as_object().unwrap().iter() {
        let got = match hull_of_circles(&circ(&case["a"]), &circ(&case["b"]), 24) {
            None => Value::Null,
            Some(h) => {
                let faces: Vec<Value> = h
                    .faces
                    .iter()
                    .map(|f| match f {
                        CircleFace::Bspline { knots_u, cps } => {
                            let all: Vec<f64> = cps.iter().flat_map(|r| flat3(r)).collect();
                            json!({ "k": "b", "knots": knots_u, "cps": summ(&json!(all)) })
                        }
                        CircleFace::Disk(c) => json!({ "k": "d", "c": c.c, "x": c.x, "y": c.y, "r": c.r }),
                    })
                    .collect();
                json!({ "size": h.size, "faces": faces, "samples": summ(&json!(flat3(&h.samples))),
                        "support": normals.iter().map(|n| h.support(*n)).collect::<Vec<_>>() })
            }
        };
        assert_same(name, &case["r"], &got);
    }
}
