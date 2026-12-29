//! `Manifold::simplify(tolerance)` against the manifold-3d 3.5.4 wasm: the meshes ModelCraft 0.17.0's stamp-and-die hands to `simplify(1.5e-6)`
//! (a cube's die and stamp with keys and sockets, in four option sets) and the counts, volume, area and genus the wasm gives back.
//! tests/simplify.json: made with `MC_APP=<modelcraft-0.17.0>/app node o_simp.mjs out.json <manifold-3d>/manifold.js`, which wraps
//! Manifold.prototype.simplify while mold-solid.js's stampAndDie runs (the script lives with the ModelCraft oracles, not in this crate).

use cc_manifold::{Manifold, Mesh};
use serde_json::Value;

#[test]
fn simplify_matches_the_wasm() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("simplify.json")).unwrap_or_default();
    assert_eq!(cases.len(), 4);
    for (k, c) in cases.iter().enumerate() {
        let v: Vec<f32> = c["v"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN) as f32).collect()).unwrap_or_default();
        let t: Vec<u32> = c["t"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_default();
        let m = Manifold::from_mesh(&Mesh::new(3, v, t)).expect("closed");
        assert_eq!(m.num_tri() as f64, c["before"]["numTri"].as_f64().unwrap_or(-1.0), "case {k}: the mesh before");
        let s = m.simplify(c["tol"].as_f64().unwrap_or(0.0));
        let a = &c["after"];
        assert_eq!(s.num_tri() as f64, a["numTri"].as_f64().unwrap_or(-1.0), "case {k}: triangles");
        assert_eq!(s.num_vert() as f64, a["numVert"].as_f64().unwrap_or(-1.0), "case {k}: vertices");
        assert_eq!(s.genus() as f64, a["genus"].as_f64().unwrap_or(-1.0), "case {k}: genus");
        let (vol, area) = (a["volume"].as_f64().unwrap_or(f64::NAN), a["area"].as_f64().unwrap_or(f64::NAN));
        assert!((s.volume() - vol).abs() <= 1e-9 * vol.abs() + 1e-15, "case {k}: volume {} vs {vol}", s.volume());
        assert!((s.surface_area() - area).abs() <= 1e-6 * area, "case {k}: area {} vs {area}", s.surface_area());
    }
}
