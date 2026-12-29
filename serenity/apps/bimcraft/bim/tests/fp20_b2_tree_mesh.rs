//! tree-mesh.js (BimCraft 0.17.0): expected values come from the JavaScript, recorded in data/fp20_b2_tree_mesh_oracle.json by:
//!   node tests/fp20_b2_tree_mesh_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::tree_mesh as tm;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn spec_json(s: &tm::Spec) -> J {
    json!({"height": s.height, "crown": s.crown, "shape": s.shape, "trunkClear": s.trunk_clear, "trunkDia": s.trunk_dia, "leaf": s.leaf})
}
fn input(rec: &J) -> Option<&J> {
    if rec["undef"] == true { None } else { Some(&rec["o"]) }
}
fn spec_of(o: &J) -> tm::Spec {
    tm::tree_spec(Some(o)).unwrap()
}

#[test]
fn specs_are_checked_as_the_javascript_checks_them() {
    let d = load("fp20_b2_tree_mesh_oracle.json");
    for s in d["specs"].as_array().unwrap() {
        let got = tm::tree_spec(input(s)).unwrap();
        close(&spec_json(&got), &s["result"], &format!("spec {}", s["o"]));
    }
    assert!(tm::tree_spec(Some(&J::Null)).is_err() && d["nullThrows"] == true);
    assert_eq!(json!(tm::SHAPES), d["consts"]["SHAPES"]);
    assert_eq!((json!(tm::CROWN_MAX), json!(tm::TREE_MAX)), (d["consts"]["CROWN_MAX"].clone(), d["consts"]["TREE_MAX"].clone()));
}

#[test]
fn meshes_are_made_as_the_javascript_makes_them() {
    let d = load("fp20_b2_tree_mesh_oracle.json");
    for m in d["meshes"].as_array().unwrap() {
        let spec = spec_of(&m["o"]);
        let seed = m["seed"].as_f64().unwrap();
        let got = tm::tree_mesh(&spec, seed);
        let tag = format!("mesh {} seed {seed}", m["o"]);
        let pos: Vec<f64> = got.pos.iter().map(|v| f64::from(*v)).collect();
        close(&json!(pos), &m["pos"], &tag);
        assert_eq!(json!(got.idx), m["idx"], "{tag} idx");
        assert_eq!(
            (got.trunk_tris, got.crown_tris),
            (m["trunkTris"].as_u64().unwrap() as usize, m["crownTris"].as_u64().unwrap() as usize),
            "{tag}"
        );
        assert!(got.trunk_tris + got.crown_tris <= tm::TREE_MAX || spec.leaf, "{tag}");
    }
    let bare = spec_of(&json!({"leaf": false}));
    let pos: Vec<f64> = tm::tree_mesh(&bare, 1.0).pos.iter().map(|v| f64::from(*v)).collect();
    close(&json!(pos), &d["defaults"]["mesh"], "default seed");
}

#[test]
fn keys_plans_and_outlines_match_the_javascript() {
    let d = load("fp20_b2_tree_mesh_oracle.json");
    for k in d["keys"].as_array().unwrap() {
        let spec = tm::tree_spec(input(k)).unwrap();
        assert_eq!(json!(tm::tree_key(&spec, k["seed"].as_f64().unwrap())), k["key"], "key {} {}", k["o"], k["seed"]);
    }
    assert_eq!(tm::tree_key(&spec_of(&json!({"leaf": false})), 1.0), d["defaults"]["key"].as_str().unwrap());
    for p in d["plans"].as_array().unwrap() {
        let spec = tm::tree_spec(input(p)).unwrap();
        let (r, ring) = tm::tree_plan(&spec, p["n"].as_u64().unwrap() as usize);
        close(&json!({"r": r, "ring": ring}), &p["result"], &format!("plan {}", p["o"]));
    }
    assert_eq!(tm::tree_plan(&spec_of(&json!({"crown": 3})), 24).1.len() as u64, d["defaults"]["plan"].as_u64().unwrap());
    for o in d["outlines"].as_array().unwrap() {
        let spec = tm::tree_spec(input(o)).unwrap();
        let (trunk, crown) = tm::tree_outline(&spec);
        close(&json!({"trunk": trunk, "crown": crown}), &o["result"], &format!("outline {}", o["o"]));
    }
}
