//! `cc_m3d::anim_rig_view` (nearestBone, invDir, placementsOf of anim/rig-view.js, 0.16.0) against the JS under Node
//! (`node o_rv.mjs`, data in `data/anim_rig_view_oracle.json`; the three functions were copied verbatim out of the file, which
//! imports the page's tools and cannot be loaded as a whole). Numbers 1e-9 relative.

use cc_m3d::Model;
use cc_m3d::anim_rig_view::*;
use cc_m3d::vec::{IDENT, M4};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/anim_rig_view_oracle.json");

fn nf(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn arr(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(nf).collect()
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}

#[test]
fn nearest_bone_matches_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let b = |a: [f64; 2], c: [f64; 2], rig: &str, bone: &str| ScreenBone { a, b: c, rig: rig.into(), bone: bone.into() };
    let bones = vec![
        b([0., 0.], [100., 0.], "r1", "a"),
        b([100., 0.], [100., 80.], "r1", "b"),
        b([50., 50.], [50., 50.], "r2", "dot"),
        b([10., 10.], [10., 12.], "r2", "c"),
        b([0., 0.], [100., 0.], "r3", "dup"),
    ];
    for c in o["nearest"].as_array().unwrap() {
        let px = if c["px"].is_null() { 10.0 } else { nf(&c["px"]) };
        let got = nearest_bone(&bones, nf(&c["x"]), nf(&c["y"]), px).map(|s| s.bone.as_str());
        assert_eq!(got, c["r"].as_str(), "nearestBone({}, {}, {})", c["x"], c["y"], c["px"]);
    }
    assert!(o["nearestEmpty"].as_bool().unwrap());
    assert!(nearest_bone(&[], 1.0, 2.0, 10.0).is_none());
}

#[test]
fn inv_dir_and_placements_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["inv"].as_array().unwrap() {
        let mut m: M4 = IDENT;
        m.copy_from_slice(&arr(&c["m"]));
        let d = arr(&c["d"]);
        let got = inv_dir(&m, [d[0], d[1], d[2]]);
        for (a, b) in got.iter().zip(arr(&c["r"])) {
            close(*a, b, &format!("invDir({}, {})", c["m"], c["d"]));
        }
    }
    let quads = |s: f64| -> Vec<Value> {
        vec![json!([[0., 0., 0.], [0., s, 0.], [s, s, 0.], [s, 0., 0.]]), json!([[0., 0., s], [s, 0., s], [s, s, s], [0., s, s]])]
    };
    let mut model = Model::new();
    let (mut a_id, mut b_id) = (String::new(), String::new());
    let _ = model.change("setup", |m| {
        let root = m.context(&[]).map(|c| c.def).unwrap_or_default();
        a_id = cc_m3d::mesh::mesh_def(m, &quads(1.0), Some("A"), "group", &[]);
        b_id = cc_m3d::mesh::mesh_def(m, &quads(2.0), Some("B"), "group", &[]);
        let tr = |x: f64, y: f64, z: f64| {
            let mut t = IDENT;
            t[12] = x;
            t[13] = y;
            t[14] = z;
            t
        };
        if let Some(b) = m.defs.get_mut(&b_id) {
            cc_m3d::model::place(b, &a_id, &tr(0.5, 0.0, 0.0));
            cc_m3d::model::place(b, &a_id, &tr(0.0, 0.5, 0.0));
        }
        if let Some(r) = m.defs.get_mut(&root) {
            cc_m3d::model::place(r, &b_id, &tr(5.0, 0.0, 0.0));
            cc_m3d::model::place(r, &a_id, &[2., 0., 0., 0., 0., 2., 0., 0., 0., 0., 2., 0., 0., 0., 3., 1.]);
            let i3 = cc_m3d::model::place(r, &b_id, &tr(9.0, 9.0, 9.0));
            if let Some(i) = r.insts.get_mut(i3) {
                i.hidden = true;
            }
        }
        Ok(())
    });
    assert_eq!((a_id.as_str(), b_id.as_str()), (o["ids"]["a"].as_str().unwrap(), o["ids"]["b"].as_str().unwrap()));
    for (id, key) in [(a_id.as_str(), "a"), (b_id.as_str(), "b"), ("zzz", "none")] {
        let got = placements_of(&model, id);
        let want = o["places"][key].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "placementsOf({key})");
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.path, arr(&w["path"]), "{key} path");
            for (a, b) in g.m.iter().zip(arr(&w["m"])) {
                close(*a, b, "placementsOf matrix");
            }
        }
    }
}
