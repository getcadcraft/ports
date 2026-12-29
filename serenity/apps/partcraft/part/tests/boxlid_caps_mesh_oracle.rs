//! boxlid-caps.js (0.17.0), `capSolids`, against the JS: `node tests/boxlid_caps_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js >
//! tests/data/boxlid_caps_mesh_oracle.json`. The neck-carrying box and the cap (volume, triangle and vertex counts, bounds, area) built by the JS on the real
//! manifold-3d wasm; a refusal by its message key.

mod p1common;

use cc_manifold::Manifold;
use cc_part::boxlid_caps_mesh::cap_solids;
use cc_part::jv;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/boxlid_caps_mesh_oracle.json");

#[test]
fn boxlid_caps_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut built, mut refused) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let f = &c["f"];
        let res = jv::n(c, "res");
        let id = format!("res {res} {f}");
        let (len, h) = (jv::n(f, "length"), jv::n(f, "height"));
        let rr = |r: f64| Manifold::cylinder(if r > len / 2.0 + 1.0 { h } else { h + 2.0 }, r, r, res as i32, false);
        let bx = rr(len / 2.0 + 2.0).subtract(&rr(len / 2.0).translate([0.0, 0.0, -1.0]));
        let want = &c["out"];
        match (cap_solids(f, &bx, res), want.get("threw")) {
            (Ok(r), None) => {
                built += 1;
                same(want, &json!({"box": solid_summary(&r.box_), "lid": solid_summary(&r.lid), "past": jv::num(r.past)}), &id, &mut bad);
            }
            (Err(e), Some(w)) => {
                refused += 1;
                if w.as_str() != Some(e.as_str()) {
                    bad.push(format!("{id}: JS threw {w}, Rust {e}"));
                }
            }
            (Ok(_), Some(w)) => bad.push(format!("{id}: JS threw {w}, Rust built it")),
            (Err(e), None) => bad.push(format!("{id}: Rust refused with {e}, JS built it")),
        }
    }
    assert!(built >= 20 && refused >= 2, "built {built}, refused {refused}");
    report("boxlid-caps-mesh", &bad);
}
