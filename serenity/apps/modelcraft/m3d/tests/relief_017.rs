//! `mesh/relief.js` of ModelCraft 0.17.0 against the JS run under Node: the roof tile pattern (MW.1699: its period and heights on a grid), the finer limits of every pattern
//! (coarseLimit, levelsFor), and `relief` in the lay Down the slope on seven height-field meshes (gable, hip, lean-to, steep, shallow, flat, a standing wall) with seven
//! pattern settings each. Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_relief17.mjs tests/data/relief_017_oracle.json`.
//! (The `material` pattern is not here: its heights come from relief-material.js.)

mod m4common;
use cc_m3d::mesh_relief::{PATTERNS_017, coarse_limit, height, levels_for, period, relief};
use cc_m3d::mesh_ws::Mesh;
use m4common::same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn patterns_heights_and_limits() {
    let o: Value = serde_json::from_str(include_str!("data/relief_017_oracle.json")).expect("oracle");
    assert_eq!(json!(PATTERNS_017), o["patterns"]);
    for p in list(&o["period"]) {
        let name = p[0].as_str().unwrap_or("");
        same(&json!(period(name)), &p[1], &format!("period {name}"));
    }
    for h in list(&o["heights"]) {
        let name = h[0].as_str().unwrap_or("");
        let got = height(name, f(&h[2]), f(&h[3]), f(&h[1]), 1, None);
        same(&json!(got), &h[4], &format!("height {name} {} {}", h[2], h[3]));
    }
    let mut levels = 0;
    for r in list(&o["fine"]) {
        let (name, size) = (r[0].as_str().unwrap_or(""), f(&r[1]));
        if r.as_array().map_or(0, Vec::len) == 3 {
            same(&json!(coarse_limit(name, size)), &r[2], &format!("coarse {name} {size}"));
        } else {
            let want = r[4].as_f64().unwrap_or(f64::NAN);
            assert_eq!(f64::from(levels_for(f(&r[2]), name, size, f(&r[3]))), want, "levels {name} {size} {} {}", r[2], r[3]);
            levels += 1;
        }
    }
    assert_eq!(levels, 88);
}

#[test]
fn down_the_slope() {
    let o: Value = serde_json::from_str(include_str!("data/relief_017_oracle.json")).expect("oracle");
    let mut done = 0;
    for r in list(&o["relief"]) {
        let name = r["mesh"].as_str().unwrap_or("");
        let g = &o["meshes"][name];
        let pts: Vec<[f64; 3]> = list(&g["pts"]).iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect();
        let faces: Vec<Vec<i32>> =
            list(&g["faces"]).iter().map(|q| list(q).iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect()).collect();
        let m = Mesh::from_lists(&pts, &faces).expect("mesh");
        let out = relief(&m, &r["p"], None);
        let p: Vec<f64> = (0..out.mesh.nv).flat_map(|v| out.mesh.pos(v as i32)).collect();
        let at = format!("{name} {}", r["p"]);
        same(&json!(p), &r["P"], &at);
        same(&json!(out.edge), &r["edge"], &at);
        same(&json!(out.longest), &r["longest"], &at);
        done += 1;
    }
    assert_eq!(done, 49);
}
