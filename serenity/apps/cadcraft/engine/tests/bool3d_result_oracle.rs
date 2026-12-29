//! bool3d.rs `boolean_solids_full` (boolean3d.js `booleanSolids`: `{ iid, faces, volume, closed, curve }`; CadCraft 0.17.0)
//! against the JavaScript. `tests/data/bool3d_result_oracle.json` was made by `node bool3d_result_oracle.mjs <0.17.0 app dir>
//! <manifold-3d dir> > data/bool3d_result_oracle.json`: cylinders with their circles tagged and boxes, unions, subtractions
//! and intersections that keep a circle whole, cut into one (the true volume by refining the circles, 8 and 16 times) or have
//! none. Each case restores the JavaScript's model snapshot.
//!
//! One known difference: the JavaScript keeps the true volume of a cut circle with the new definition (`def.exactCut`); the
//! Rust `Def` has no such field, so `exact_solid` of the stored definition does not know it (`exactVolume` is compared only
//! where the rims are whole).

use cc_engine::cmd::solid3d::bool3d::boolean_solids_full;
use cc_engine::curves_round::exact_solid;
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use cc_m3d::solids::solid_info;
use serde_json::Value;
use std::rc::Rc;

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn ids(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

#[test]
fn boolean_results_match() {
    let o: Value = serde_json::from_str(include_str!("data/bool3d_result_oracle.json")).unwrap();
    let tv = |k: &str, _: &[(&str, String)]| k.to_string();
    let mut n_curve = 0;
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut m = Model::new();
        m.restore(&SnapRef::Str(Rc::from(c["snap"].as_str().unwrap()))).unwrap();
        let r = boolean_solids_full(&mut m, c["op"].as_str().unwrap(), &ids(&c["a"]), &ids(&c["b"]), &tv);
        let w = &c["r"];
        if let Some(e) = w.get("error") {
            assert_eq!(r.unwrap_err(), e.as_str().unwrap(), "{name}");
            continue;
        }
        let got = r.unwrap_or_else(|e| panic!("{name}: {e}"));
        let res = &w["res"];
        assert_eq!(got.iid, res["iid"].as_f64().unwrap(), "{name} iid");
        assert_eq!(got.faces, res["faces"].as_f64().unwrap(), "{name} faces");
        assert_eq!(got.closed, res["closed"].as_bool().unwrap(), "{name} closed");
        assert_eq!(got.curve, res["curve"].as_bool().unwrap(), "{name} curve");
        close(got.volume, res["volume"].as_f64().unwrap(), &format!("{name} volume"));
        n_curve += usize::from(got.curve);
        let def = m.def(&m.root().unwrap().insts.get(got.iid).unwrap().def).unwrap();
        let d = &w["def"];
        assert_eq!(def.verts.len() as u64, d["verts"].as_u64().unwrap(), "{name} verts");
        assert_eq!(def.faces.len() as u64, d["faces"].as_u64().unwrap(), "{name} faces in def");
        assert_eq!(def.edges.len() as u64, d["edges"].as_u64().unwrap(), "{name} edges");
        assert_eq!(def.edges.values().filter(|e| e.curve.is_some()).count() as u64, d["curved"].as_u64().unwrap(), "{name} tagged edges");
        assert_eq!(m.root().unwrap().insts.len() as u64, w["insts"].as_u64().unwrap(), "{name} instances");
        if d["curved"].as_u64().unwrap() > 0 {
            let ex = exact_solid(&def.verts, &def.faces, &def.edges, None).unwrap_or_else(|| panic!("{name}: no exact"));
            close(ex.volume, d["exactVolume"].as_f64().unwrap(), &format!("{name} exact volume"));
        }
        let info = cc_m3d::def::with_plain_face_tris(|| solid_info(def));
        close(info.volume.unwrap_or(f64::NAN), d["info"].as_f64().unwrap(), &format!("{name} facet volume"));
    }
    assert!(n_curve >= 6);
}
