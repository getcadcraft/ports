//! JS-oracle test for `cc_m3d::nurbs_to3dm` (nurbs/to3dm.js of the 0.17.0 tree, run under Node): boxes, cylinders, cones, spheres and tori
//! as one B-rep with shared edges, a solid whose faces were only sewn, curves, plain and trimmed surfaces (holes, a round trim, a curved
//! patch), layers, colours, hidden items and user text, the default layer's name clash, and an empty document. Expected values are Node
//! output (`data/nurbs_to3dm_oracle.json`), made with
//!   node oracle_to3dm.mjs > tests/data/nurbs_to3dm_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{CAPS, from_json};
use cc_m3d::nurbs_to3dm::to3dm;
use nurbs_g3_util::*;

const ORACLE: &str = include_str!("data/nurbs_to3dm_oracle.json");

#[test]
fn objects_for_a_3dm_writer_match_js() {
    let w = parse(ORACLE);
    let cases = list(&w["cases"]);
    assert!(cases.len() >= 16);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("?");
        let doc = from_json(&c["doc"].to_string(), &CAPS).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        let got = to3dm(&doc).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        same(name, &got, &c["r"]["ok"]);
    }
}
