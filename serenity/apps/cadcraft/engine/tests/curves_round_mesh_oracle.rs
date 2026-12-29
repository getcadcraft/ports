//! curves_round.rs `exact_mesh` (curves/round.js `exactDef`, the mesh branch: a mesh a round Shapes-shelf recipe made has its
//! volume and area from true circles; CadCraft 0.17.0) against the JavaScript. `tests/data/curves_round_mesh_oracle.json` was
//! made by `node curves_round_mesh_oracle.mjs <0.17.0 app dir> > data/curves_round_mesh_oracle.json`: mesh definitions of
//! cylinders and a box, with and without a round recipe id. The Rust `Def` keeps no `shape` of a mesh, so the recipe id comes
//! from the oracle; the recipe's other conditions (no modifiers, curve object, soft shape or grown one) hold for these meshes.

use cc_engine::curves_round::exact_mesh;
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use serde_json::Value;
use std::rc::Rc;

fn close(x: f64, y: f64, what: &str) {
    assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}

#[test]
fn mesh_exact_figures_match() {
    let o: Value = serde_json::from_str(include_str!("data/curves_round_mesh_oracle.json")).unwrap();
    let mut round = 0;
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut m = Model::new();
        m.restore(&SnapRef::Str(Rc::from(c["snap"].as_str().unwrap()))).unwrap();
        let d = m.def(c["def"].as_str().unwrap()).unwrap();
        let mesh = d.mesh.as_ref().unwrap_or_else(|| panic!("{name}: not a mesh"));
        let got = exact_mesh(mesh, c["shape"].as_str());
        match c["exact"].as_object() {
            None => assert!(got.is_none(), "{name}: exact where the JavaScript has none"),
            Some(w) => {
                let g = got.unwrap_or_else(|| panic!("{name}: no exact"));
                round += 1;
                close(g.volume, w["volume"].as_f64().unwrap(), &format!("{name} volume"));
                close(g.area.unwrap(), w["area"].as_f64().unwrap(), &format!("{name} area"));
                assert_eq!(g.bands, w["bands"].as_f64().unwrap(), "{name} bands");
                assert_eq!(g.circles.len() as u64, w["circles"].as_u64().unwrap(), "{name} circles");
            }
        }
    }
    assert_eq!(round, 3);
}
