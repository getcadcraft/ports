//! partSolid of solidview.js of 0.17.0 (a member with copes of one ring cut out, a rolled member along its arc, slotted holes of a plate, ends cut on a saddle)
//! against the JS run under node. Oracle data: tests/data/solidview_017_{a,b,c}.json, made with
//! `node --import ./reg.mjs o_solid.mjs conn17_raw.json gusset17_raw.json solidview_017_a.json solidview_017_b.json solidview_017_c.json` (o_solid.mjs imports
//! model.js, build.js and solidview.js of DetailCraft 0.17.0, builds each model and dumps the faces and edges of the solid of some of its parts; the first
//! two files are the models of tests/conn_017.rs and tests/gusset_017.rs, and it adds copes, cut ends, curved members and slotted plates of its own;
//! numbers are rounded to nine decimals in the file).

mod common;

use cc_detail::build::build_017;
use cc_detail::model::read_model_json;
use cc_detail::solidview::part_solid;
use common::{close, n};
use serde_json::Value;

fn v3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn check(file: &str, min_parts: usize) {
    let cases: Vec<Value> = serde_json::from_str::<Value>(file).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    assert!(!cases.is_empty());
    let mut seen = 0usize;
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(c["text"].as_str().unwrap_or("")) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        for p in c["parts"].as_array().cloned().unwrap_or_default() {
            let id = p["id"].as_str().unwrap_or("");
            let part = built.get(id).unwrap_or_else(|| panic!("{name}: no part {id}"));
            let s = part_solid(part);
            let w = &p["solid"];
            let wf = w["faces"].as_array().cloned().unwrap_or_default();
            assert_eq!(s.faces.len(), wf.len(), "{name} {id}: faces");
            for (i, (g, e)) in s.faces.iter().zip(&wf).enumerate() {
                let el = e["loops"].as_array().cloned().unwrap_or_default();
                assert_eq!(g.loops.len(), el.len(), "{name} {id}: face {i} loops");
                for (gl, l) in g.loops.iter().zip(&el) {
                    let l = l.as_array().cloned().unwrap_or_default();
                    assert_eq!(gl.len(), l.len(), "{name} {id}: face {i} ring");
                    for (a, b) in gl.iter().zip(&l) {
                        for (x, y) in a.iter().zip(v3(b)) {
                            assert!((x - y).abs() <= 1e-8 * (1.0 + y.abs()), "{name} {id}: face {i} point {x} vs {y}");
                        }
                    }
                }
                assert!(close(g.d, n(&e["d"])) || (g.d - n(&e["d"])).abs() < 1e-6, "{name} {id}: face {i} d {} vs {}", g.d, e["d"]);
            }
            let we = w["edges"].as_array().cloned().unwrap_or_default();
            assert_eq!(s.edges.len(), we.len(), "{name} {id}: edges");
            for (i, (g, e)) in s.edges.iter().zip(&we).enumerate() {
                let (a, b) = (v3(&e["a"]), v3(&e["b"]));
                for k in 0..3 {
                    assert!(
                        (g.a[k] - a[k]).abs() <= 1e-8 * (1.0 + a[k].abs()) && (g.b[k] - b[k]).abs() <= 1e-8 * (1.0 + b[k].abs()),
                        "{name} {id}: edge {i}"
                    );
                }
                assert_eq!(
                    (g.f[0] as i64, g.f[1] as i64),
                    (e["f"][0].as_i64().unwrap_or(-9), e["f"][1].as_i64().unwrap_or(-9)),
                    "{name} {id}: edge {i} faces"
                );
                assert_eq!(g.sharp, e["sharp"].as_bool().unwrap_or(false), "{name} {id}: edge {i} sharp");
            }
            assert_eq!(
                (s.has_part, s.plate),
                (w["part"].as_bool().unwrap_or(false), w["plate"].as_bool().unwrap_or(false)),
                "{name} {id}: kind"
            );
            seen += 1;
        }
    }
    assert!(seen >= min_parts, "{seen} parts");
}

#[test]
fn part_solids_of_connection_models() {
    check(include_str!("data/solidview_017_a.json"), 10);
}
#[test]
fn part_solids_with_copes_cut_ends_and_slots() {
    check(include_str!("data/solidview_017_b.json"), 7);
}
#[test]
fn part_solids_of_rolled_members() {
    check(include_str!("data/solidview_017_c.json"), 3);
}
