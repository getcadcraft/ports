//! slice-query.js (0.17.0) against the JS: `tests/oracle_js/slice_query_oracle.mjs` ran it under node on chosen meshes (open, nested, touching,
//! non-finite and with bad indices too), planes and heights (no language catalog: a message is its key):
//! `node tests/oracle_js/slice_query_oracle.mjs <partcraft-0.17.0>/app > tests/data/slice_query_oracle.json`. Every case is replayed.

mod common;

use cc_part::jv;
use cc_part::slice_query as q;
use common::close;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/slice_query_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn opt_nums(v: Option<&Value>) -> Option<Vec<f64>> {
    v.filter(|x| x.is_array()).map(|x| nums(Some(x)))
}
fn spec_of(v: &Value) -> q::PlaneSpec<'_> {
    q::PlaneSpec {
        plane: v.get("plane").and_then(Value::as_str).unwrap_or("top"),
        normal: opt_nums(v.get("normal")),
        point: opt_nums(v.get("point")),
        // a NaN or an infinity is a null in the saved JSON
        height: match v.get("height") {
            None => 0.0,
            Some(h) => h.as_f64().unwrap_or(f64::NAN),
        },
    }
}

#[test]
fn slice_query_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut meshes: HashMap<String, (Vec<f64>, Vec<usize>)> = HashMap::new();
    for (k, m) in root["meshes"].as_object().expect("meshes") {
        let idx =
            jv::arr(m.get("indices")).iter().map(|x| x.as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(usize::MAX)).collect();
        meshes.insert(k.clone(), (nums(m.get("positions")), idx));
    }
    let mesh_of = |n: &str| meshes.get(n).map(|(p, i)| q::Mesh { positions: p, indices: i });
    let cases = jv::arr(root.get("cases"));
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let got: Result<Value, String> = match op {
            "slice" => {
                let name = a(0).as_str().unwrap_or("").to_string();
                q::slice_plane(&spec_of(&a(1)))
                    .and_then(|pl| q::slice_part(mesh_of(&name), &pl).map(|r| json!({"plane": {"n": pl.n, "c": pl.c}, "r": r.to_json()})))
            }
            "slicePlane" => q::slice_plane(&spec_of(&a(0))).map(|p| json!({"n": p.n, "c": p.c})),
            "slicer" => {
                let name = a(0).as_str().unwrap_or("").to_string();
                let c0 = a(2).as_f64().unwrap_or(f64::NAN);
                // the JS cut the same meshes at several heights from one slicer
                q::slicer(mesh_of(&name), &nums(Some(&a(1)))).and_then(|s| s.at(c0)).map(|r| r.to_json())
            }
            "slicer_nomesh" => q::slicer(None, &nums(Some(&a(0)))).and_then(|s| s.at(1.0)).map(|r| r.to_json()),
            "slicer_badnormal" => q::slicer(mesh_of("cube"), &nums(Some(&a(0)))).and_then(|s| s.at(1.0)).map(|r| r.to_json()),
            "toWorld" => {
                let spec = a(0);
                let pl = q::slice_plane(&spec_of(&spec)).map_err(|e| e.to_string());
                pl.and_then(|pl| q::slice_part(mesh_of("sphere"), &pl)).map(|r| {
                    let p = nums(Some(&a(1)));
                    json!(q::to_world(&r.frame, [p[0], p[1]]))
                })
            }
            "sliceHeights" => {
                let g = |k: usize| a(k).as_f64().unwrap_or(f64::NAN);
                q::slice_heights(g(0), g(1), g(2)).map(|v| json!(v))
            }
            "consts" => Ok(
                json!({"MAX_ROWS": q::MAX_ROWS, "SLICE_PLANES": {"front": q::slice_plane_normal("front"), "top": q::slice_plane_normal("top"), "right": q::slice_plane_normal("right")}}),
            ),
            other => {
                bad.push(format!("#{i}: op {other} has no Rust answer"));
                continue;
            }
        };
        common::compare(i, op, &c["out"], got, &mut bad, &mut 0);
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(cases.len() > 250);
}
