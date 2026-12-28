//! JS-oracle test for `cc_m3d::nurbs_scatter` (nurbs/scatter.js of the 0.17.0 tree, run under Node): `fit_surface_scattered` on
//! points over a wave, a plane, a dome, a rotated and a steep patch, with each option, and its refusals (too few or too many
//! points, a line, a fold, a bad option, a non-finite or huge value). Expected values are Node output
//! (`data/nurbs_scatter_oracle.json`), made with
//!   node oracle_scatter.mjs > tests/data/nurbs_scatter_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_json::surface_json;
use cc_m3d::nurbs_scatter::*;
use cc_m3d::nurbs_trim::FailVar;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_scatter_oracle.json");

#[test]
fn fit_surface_scattered_matches_js() {
    let w = parse(ORACLE);
    let mut n = 0;
    for c in list(&w["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let pts: Vec<[f64; 3]> = list(&c["pts"]).iter().map(|p| [num(&p[0]), num(&p[1]), num(&p[2])]).collect();
        let mut o = ScatterOpts::default();
        let ow = &c["o"];
        if let Some(x) = ow["du"].as_u64() {
            o.du = x as usize;
        }
        if let Some(x) = ow["dv"].as_u64() {
            o.dv = x as usize;
        }
        if let Some(x) = ow["smooth"].as_f64() {
            o.smooth = x;
        }
        if let Some(x) = ow["tol"].as_f64() {
            o.tol = x;
        }
        if let Some(x) = ow["maxCvs"].as_u64() {
            o.max_cvs = x as usize;
        }
        if let Some(x) = ow["maxPoints"].as_u64() {
            o.max_points = x as usize;
        }
        let got = match fit_surface_scattered(&pts, &o) {
            Ok((s, d)) => json!({ "ok": { "surface": surface_json(&s), "deviation": { "max": d.max, "mean": d.mean, "at": d.at } } }),
            Err(e) => {
                let vars: serde_json::Map<String, Value> = e
                    .vars
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.to_string(),
                            match v {
                                FailVar::Num(x) => json!(x),
                                FailVar::Text(t) => json!(t),
                            },
                        )
                    })
                    .collect();
                json!({ "err": e.code, "vars": vars })
            }
        };
        let mut want = c["r"].clone();
        if want.get("err").is_some() && want["vars"].is_null() {
            want["vars"] = json!({});
        }
        same(&format!("scatter {name}"), &got, &want);
        n += 1;
    }
    assert!(n >= 20);
}
