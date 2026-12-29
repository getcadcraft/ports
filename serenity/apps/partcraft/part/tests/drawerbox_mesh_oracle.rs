//! drawerbox-mesh.js (0.17.0) against the JS: `node tests/drawerbox_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/drawerbox_mesh_oracle.json`.
//! The solids were built by the JS on the real manifold-3d wasm: volume, triangle and vertex counts, bounds and surface area, the facts, where the drawer
//! lies, and the named faces (saved for the coarse resolution only: they do not depend on it).

mod p1common;

use cc_part::drawerbox_mesh::drawer_solid;
use cc_part::hw_lib::Lib;
use cc_part::jv;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawerbox_mesh_oracle.json");

#[test]
fn drawerbox_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut built = 0;
    for c in jv::arr(root.get("calls")) {
        let f = c["f"].clone();
        let res = c["res"].as_f64().unwrap_or(64.0);
        let id = format!("{res} {f}");
        let want = &c["out"];
        let d = drawer_solid(&f, &Lib::new(res));
        built += 1;
        let at = |q: [f64; 3]| [q[0] + 1.0, q[1] - 2.0, q[2] + 3.0];
        let dir = |v: [f64; 3]| [v[2], v[0], v[1]];
        let surfs = if res == 16.0 { Value::Array(d.surfs(&at, &dir)) } else { Value::Null };
        let got = json!({"s": solid_summary(&d.m), "info": d.info, "drawerAt": d.drawer_at, "surfs": surfs});
        same(want, &got, &id, &mut bad);
    }
    assert!(built >= 70, "built {built}");
    report("drawerbox-mesh", &bad);
}
