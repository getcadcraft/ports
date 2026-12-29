// Oracle test for the model half of model-grids.js (BimCraft 0.17.0): the grid written, changed, moved, removed, replayed step by step on
// data/fp19f4_ops_base.ifc. Expected values come from the JavaScript, run through the real `op` of model-ops.js:
//   node tests/fp19b1_f_oracle.mjs tests/data <bimcraft-0.17.0 folder>
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::levels::read_levels;
use cc_bim::draw::model_grids as mg;
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_f_oracle.json");
const BASE: &str = include_str!("data/fp19f4_ops_base.ifc");

fn strs(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
/// ids and the grid's own (random) GlobalId are the writer's
fn strip(v: &J) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "ids" | "journal" | "guid"))
                .map(|(k, x)| (k.clone(), strip(x)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(strip).collect()),
        o => o.clone(),
    }
}

#[test]
fn fp19b1_grid_operations_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let lv = read_levels(&mut w).expect("levels")[0].clone();
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let (a, f) = (&s["args"], s["fn"].as_str().unwrap_or(""));
        let got = w
            .run(|w| {
                let mut hooks = mg::GridHooks::default();
                match f {
                    "changeGrid" => {
                        mg::change_grid(w, a[0]["bubbles"].as_str(), a[0]["dims"].as_bool(), a[0]["jog"].as_bool()).map(|o| o.to_json())
                    }
                    "removeGridAxes" => mg::remove_grid_axes(w, &strs(&a[0]), &mut hooks).map(|o| o.to_json()),
                    "placeGrid" => mg::place_grid(w, a[0]["storey"].as_str(), a[0]["axes"].as_array().map(Vec::as_slice).unwrap_or(&[]))
                        .map(|o| o.to_json()),
                    "changeGridAxis" => mg::change_grid_axis_in(w, a[0].as_str().unwrap_or(""), &a[1], &mut hooks).map(|o| o.to_json()),
                    "moveGridAxes" => {
                        let moves: Vec<(String, f64, f64)> = a[0]
                            .as_array()
                            .map(|l| {
                                l.iter()
                                    .map(|m| {
                                        (
                                            m["tag"].as_str().unwrap_or("").to_string(),
                                            m["d"][0].as_f64().unwrap_or(f64::NAN),
                                            m["d"][1].as_f64().unwrap_or(f64::NAN),
                                        )
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        mg::move_grid_axes(w, &moves, a[1]["storey"].as_str(), a[1]["copy"].as_bool().unwrap_or(false), &mut hooks)
                            .map(|o| o.to_json())
                    }
                    "mergeGridAxesIn" => {
                        mg::merge_grid_axes_in(w, lv.id, &strs(&a[0]["remove"]), a[0]["add"].as_array().map(Vec::as_slice).unwrap_or(&[]))
                            .map(|m| json!({ "made": m }))
                    }
                    other => panic!("unknown step {other}"),
                }
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {f}: refused with {k}, JS {want}"));
                }
            }
            (Ok(v), None) => {
                if let Err(e) = fp19f_common::same(&strip(v), &strip(&s["out"]), &format!("step#{i} {f}.out")) {
                    bad.push(e);
                }
            }
            (g, t) => bad.push(format!("step#{i} {f}: Rust {g:?}, JS throws {t:?}")),
        }
        let grids = mg::read_grids(&mut w).expect("grids");
        let plan = mg::to_plan(&mut w, lv.id, &grids).expect("plan");
        let want = &s["state"];
        let to = |g: &[mg::Grid]| J::Array(g.iter().map(mg::Grid::to_json).collect());
        for (k, v) in [("grids", to(&grids)), ("plan", to(&plan))] {
            if let Err(e) = fp19f_common::same(&strip(&v), &strip(&want[k]), &format!("step#{i} {f}.{k}")) {
                bad.push(e);
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(12).collect::<Vec<_>>());
}
