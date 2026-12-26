//! io/ifc-graft.js `buildMeshes` (and `meshOf`, the weld it runs per shape) against the JavaScript's own results.
//!
//! The oracle: `tests/data/ifc_graft_oracle.json`, written by `node gen-graft.mjs` (a script that imports a copy of
//! `modelcraft-0.16.0/app/io/ifc-graft.js` with `export { meshOf }` added): cubes with duplicated and shared corners, a flat quad,
//! points 0.004 mm apart, only degenerate triangles, no triangles, folds of 29 and 31 degrees (the sharp limit is 30), two spheres,
//! tiny and negative coordinates, a fin of three triangles on one edge. Meshes are compared by the same summary the other readers use.

use cc_io_m3d::ifc_graft::{IfcShape, build_meshes, mesh_of};
use serde_json::Value;

mod common;
use common::{mesh_summary, same};

const ORACLE: &str = include_str!("data/ifc_graft_oracle.json");

fn shape(s: &Value) -> IfcShape {
    IfcShape {
        pos: s["pos"].as_array().expect("pos").iter().map(|x| x.as_f64().expect("n")).collect(),
        idx: s["idx"].as_array().expect("idx").iter().map(|x| x.as_u64().expect("i") as usize).collect(),
    }
}

#[test]
fn mesh_of_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().expect("name");
        let got = mesh_summary(&mesh_of(&shape(&c["shape"])));
        if let Err(e) = same(&c["r"]["ok"], &got, name) {
            panic!("{e}");
        }
    }
}

#[test]
fn build_meshes_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let shapes: Vec<IfcShape> = o["cases"].as_array().expect("cases").iter().map(|c| shape(&c["shape"])).collect();
    let mut seen = Vec::new();
    let mut progress = |i: usize, n: usize| seen.push((i, n));
    let meshes = build_meshes(&shapes, Some(&mut progress), None).expect("built");
    assert_eq!(meshes.len(), shapes.len());
    assert_eq!(seen.last(), Some(&(shapes.len(), shapes.len())));
    for (i, m) in meshes.iter().enumerate() {
        if let Err(e) = same(&o["build"][i], &mesh_summary(m), &format!("build {i}")) {
            panic!("{e}");
        }
    }
    // an abort stops the run and gives nothing
    let stop = || true;
    assert!(build_meshes(&shapes, None, Some(&stop)).is_none());
    assert!(build_meshes(&[], None, Some(&stop)).is_some());
}
