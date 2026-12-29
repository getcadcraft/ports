//! `cc_m3d_tools::render_mc_017::body_closed` against `bodyClosed` of render-mc.js of ModelCraft 0.17.0 (the file imports three.js, so its two lines are run
//! as written in a scratch script beside the real model.js of 0.17.0: `MC_APP=<0.17.0 app folder> node --import ./reg.mjs o_body.mjs
//! data/render_mc_body_017_oracle.json`): seven bodies made by meshDef: closed, a face short, a face on an edge that has two, two boxes, a box and an open
//! one, a lone square. `has_inside` is the prefix test of `hasInside`.

use cc_m3d::Model;
use cc_m3d_tools::render_mc_017::{body_closed, has_inside};
use serde_json::Value;

#[test]
fn closed_bodies_as_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/render_mc_body_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(cases.len(), 7);
    let mut model = Model::new();
    let mut made: Vec<(String, String, bool)> = Vec::new();
    let _ = model.change("setup", |m| {
        for c in &cases {
            let name = c["name"].as_str().unwrap_or("").to_string();
            let quads: Vec<Value> = c["quads"].as_array().cloned().unwrap_or_default();
            let id = cc_m3d::mesh::mesh_def(m, &quads, Some(&name), "group", &[]);
            made.push((name, id, c["closed"].as_bool().unwrap_or(false)));
        }
        Ok(())
    });
    let mut closed = 0;
    for (name, id, want) in &made {
        let d = model.defs.get(id).expect("def");
        assert_eq!(body_closed(d), *want, "{name}");
        closed += usize::from(*want);
    }
    assert_eq!(closed, 2);
}

#[test]
fn looks_with_an_inside() {
    let inside = |id: &str| id == "glass";
    assert!(has_inside("mat:glass", &inside));
    assert!(!has_inside("mat:brick", &inside));
    assert!(!has_inside("#112233", &inside));
    assert!(!has_inside("glass", &inside));
}
