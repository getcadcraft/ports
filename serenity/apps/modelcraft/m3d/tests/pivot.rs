//! JS-oracle tests for `cc_m3d::pivot` (pivot.js at modelcraft-v0.16.0, Node): 63 combinations of seven placement
//! matrices (one squashed flat, one nearly flat, one tiny), three boxes (incl. none) and three pivots (incl. none).
//! The JS refusal text is the key `m3d.pivot.flat` (no catalog is loaded under Node); Rust returns the catalog text.
//! Oracle: `node pivot.mjs > data/pivot_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::pivot::*;
use cc_m3d::vec::BBox;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/pivot_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn m16(v: &Value) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = v[i].as_f64().unwrap_or(f64::NAN);
    }
    m
}

#[test]
fn pivots() {
    let o = oracle(ORACLE);
    let rows = o.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 63);
    for r in rows {
        let m = m16(&r["m"]);
        let b = r["b"].is_object().then(|| BBox { min: v3(&r["b"]["min"]), max: v3(&r["b"]["max"]) });
        let pv = r["pv"].is_array().then(|| v3(&r["pv"]));
        let ctx = format!("{} {} {}", r["m"], r["b"], r["pv"]);
        same(&json!(default_pivot(b.as_ref()).to_vec()), &r["dp"], &ctx);
        same(&json!(pivot_local(pv, b.as_ref()).to_vec()), &r["pl"], &ctx);
        same(&json!(pivot_in(&m, pv, b.as_ref()).to_vec()), &r["pi"], &ctx);
        match (set_pivot_from(&m, [1.0, 2.0, 3.0]), r["sp"].is_object()) {
            (Ok(p), false) => same(&json!(p.to_vec()), &r["sp"], &ctx),
            (Err(e), true) => assert!(!e.is_empty(), "{ctx}"),
            (got, _) => panic!("{ctx}: {got:?} vs {}", r["sp"]),
        }
        same(&json!(move_to(&m, pv, b.as_ref(), [10.0, 20.0, 30.0]).to_vec()), &r["mt"], &ctx);
        let t = [
            turn_about(&m, pv, b.as_ref(), [0.0, 0.0, 1.0], std::f64::consts::PI / 3.0),
            turn_about(&m, pv, b.as_ref(), [1.0, 1.0, 0.0], -2.5),
        ];
        same(&json!([t[0].to_vec(), t[1].to_vec()]), &r["ta"], &ctx);
    }
}
