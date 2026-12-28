//! `Manifold::refine_to_length` against manifold-3d 3.5.4's wasm: `tests/refine_oracle.mjs` writes `tests/refine.json`
//! (an input mesh, the length and what the wasm's `refineToLength` returns); the same mesh goes in here and the result is
//! compared vertex for vertex and triangle for triangle (positions within 1e-5, the rest exact).

use cc_manifold::{Manifold, Mesh};
use serde_json::Value;

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

#[test]
fn refine_to_length_matches_the_wasm() {
    let cases: Value = serde_json::from_str(include_str!("refine.json")).expect("oracle json");
    let mut bad = Vec::new();
    let mut n = 0;
    for c in cases.as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let vp: Vec<f32> = nums(&c["vp"]).iter().map(|x| *x as f32).collect();
        let tv: Vec<u32> = nums(&c["tv"]).iter().map(|x| *x as u32).collect();
        let m = Manifold::from_mesh(&Mesh::new(3, vp, tv)).expect("solid");
        let r = m.refine_to_length(c["length"].as_f64().unwrap_or(1.0)).get_mesh();
        let want = &c["want"];
        let (wvp, wtv, wface, wrun) = (nums(&want["vp"]), nums(&want["tv"]), nums(&want["face"]), nums(&want["runIndex"]));
        let mut why = Vec::new();
        if r.vert_properties.len() != wvp.len() {
            why.push(format!("{} floats != {}", r.vert_properties.len(), wvp.len()));
        } else if let Some(i) = (0..wvp.len()).find(|&i| (f64::from(r.vert_properties[i]) - wvp[i]).abs() > 1e-5) {
            why.push(format!("position {i}: {} != {}", r.vert_properties[i], wvp[i]));
        }
        let got_tv: Vec<f64> = r.tri_verts.iter().map(|x| f64::from(*x)).collect();
        if got_tv.len() != wtv.len() {
            why.push(format!("{} tri indices != {}", got_tv.len(), wtv.len()));
        } else if let Some(i) = (0..wtv.len()).find(|&i| got_tv[i] != wtv[i]) {
            why.push(format!("triVerts {i}: {} != {}", got_tv[i], wtv[i]));
        }
        let got_face: Vec<f64> = r.face_id.iter().map(|x| f64::from(*x)).collect();
        if got_face != wface {
            let i = (0..got_face.len().min(wface.len())).find(|&i| got_face[i] != wface[i]).unwrap_or(0);
            why.push(format!(
                "faceID differs at {i} ({} vs {}): {:?} vs {:?}",
                got_face.len(),
                wface.len(),
                &got_face[i..(i + 6).min(got_face.len())],
                &wface[i..(i + 6).min(wface.len())]
            ));
        }
        let got_run: Vec<f64> = r.run_index.iter().map(|x| f64::from(*x)).collect();
        if got_run != wrun {
            why.push(format!("runIndex {got_run:?} != {wrun:?}"));
        }
        if why.is_empty() {
            n += 1;
        } else {
            bad.push(format!("{name}: {}", why.join("; ")));
        }
    }
    assert!(bad.is_empty(), "{n} matched; mismatches:\n{}", bad.join("\n"));
    assert!(n > 20);
}

#[test]
fn refine_to_length_refuses_what_is_too_fine() {
    let cube = Manifold::cube([10.0, 10.0, 10.0], false);
    // a length of 0 asks for infinitely many pieces: the result is empty with the size status, not a hang or a panic
    for len in [0.0, 1e-9, -0.0] {
        let r = cube.refine_to_length(len);
        assert!(r.is_empty(), "length {len}");
        assert_eq!(r.status(), cc_manifold::Status::ResultTooLarge);
    }
    // the length is taken without its sign
    assert_eq!(cube.refine_to_length(-5.0).num_tri(), cube.refine_to_length(5.0).num_tri());
    // longer than every edge: the same solid
    assert_eq!(cube.refine_to_length(100.0).num_tri(), 12);
    // a failed or empty solid passes through
    let empty = Manifold::cube([1.0, 1.0, 1.0], false).subtract(&Manifold::cube([2.0, 2.0, 2.0], true));
    assert!(empty.refine_to_length(0.1).is_empty());
}
