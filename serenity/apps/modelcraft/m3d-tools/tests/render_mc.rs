//! `cc_m3d_tools::render_mc` (mcSun, camSpec, mcColors, mcFlatColors, walkPosed, keyOf, tileOf) against render-mc.js (0.16.0).
//! The JS file imports three.js and cannot be loaded under Node as a whole, so the bodies of those seven functions were cut out
//! of it verbatim into a scratch module (imports made absolute) and run there: `node o_rmc.mjs`, data in
//! `data/render_mc_oracle.json`. The model is a root with floors, a scaled box with a nested part, a tagged "Scene" tree, a hidden
//! placement, a turned floor and a tilted floor, built the same way on both sides. Numbers 1e-9 relative.

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::vec::{IDENT, M4};
use cc_m3d_tools::render_mc::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/render_mc_oracle.json");

fn nf(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: f64, b: f64, what: &str) {
    assert!(a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn arr(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(nf).collect()
}
fn box_quads(o: [f64; 3], s: [f64; 3]) -> Vec<Value> {
    let p = |i: f64, j: f64, k: f64| json!([o[0] + i * s[0], o[1] + j * s[1], o[2] + k * s[2]]);
    vec![
        json!([p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)]),
        json!([p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)]),
        json!([p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)]),
        json!([p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.), p(1., 1., 0.)]),
        json!([p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.), p(0., 1., 0.)]),
        json!([p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)]),
    ]
}
fn translation(x: f64, y: f64, z: f64) -> M4 {
    let mut m = IDENT;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

fn build() -> (Model, Vec<f64>) {
    let mat_id = cc_m3d::materials::materials().first().map(|m| m.id.clone()).unwrap_or_default();
    let mut model = Model::new();
    let mut ids: Vec<f64> = Vec::new();
    let _ = model.change("setup", |m| {
        let root = m.context(&[]).map(|c| c.def).unwrap_or_default();
        let mk = |m: &mut Model, name: &str, quads: Vec<Value>, colors: &[Option<String>]| -> String {
            let id = cc_m3d::mesh::mesh_def(m, &quads, Some(name), "group", &[]);
            if let Some(d) = m.defs.get_mut(&id) {
                for (k, f) in d.faces.values_mut().enumerate() {
                    if let Some(c) = &colors[k % colors.len()] {
                        f.color = Some(c.clone());
                    }
                }
            }
            id
        };
        let s = |x: &str| Some(x.to_string());
        let floor = mk(m, "Floor", box_quads([0., 0., 0.], [4., 4., 0.1]), &[None]);
        let boxd = mk(
            m,
            "Box",
            box_quads([0., 0., 0.], [1., 1., 1.]),
            &[s("#112233"), s("#ABC"), None, s("#112233"), Some(format!("mat:{mat_id}")), s("mat:zzz")],
        );
        let tree = mk(m, "Tree", box_quads([0., 0., 0.], [0.5, 0.5, 2.]), &[s("#00aa00")]);
        let sub = mk(m, "Inner", box_quads([0., 0., 0.], [0.2, 0.2, 0.2]), &[s("#ff0000")]);
        if let Some(b) = m.defs.get_mut(&boxd) {
            cc_m3d::model::place(b, &sub, &translation(0.4, 0.4, 1.0));
        }
        let place =
            |m: &mut Model, def: &str, mt: M4| -> f64 { m.defs.get_mut(&root).map_or(f64::NAN, |r| cc_m3d::model::place(r, def, &mt)) };
        let f = place(m, &floor, translation(0., 0., 0.));
        let b = place(m, &boxd, [2., 0., 0., 0., 0., 2., 0., 0., 0., 0., 2., 0., 5., 0., 0., 1.]);
        let t = place(m, &tree, translation(8., 0., 0.));
        let h = place(m, &tree, translation(9., 0., 0.));
        if let Some(r) = m.defs.get_mut(&root) {
            if let Some(i) = r.insts.get_mut(f) {
                i.color = s("#aabbcc");
            }
            if let Some(i) = r.insts.get_mut(t) {
                i.tag = s("Scene Trees");
            }
            if let Some(i) = r.insts.get_mut(h) {
                i.hidden = true;
            }
        }
        let r = place(m, &floor, [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 3., 3., 0., 1.]);
        let k = place(m, &floor, [1., 0., 0., 0., 0., 0.8, 0.6, 0., 0., -0.6, 0.8, 0., 0., 0., 0., 1.]);
        ids = vec![f, b, t, h, r, k];
        Ok(())
    });
    (model, ids)
}

#[test]
fn colours_and_walks_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let (model, ids) = build();
    let w = &o["ids"];
    assert_eq!(ids, vec![nf(&w["f"]), nf(&w["b"]), nf(&w["t"]), nf(&w["h"]), nf(&w["r"]), nf(&w["k"])]);
    let want: Vec<(String, f64)> =
        o["colors"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap().to_string(), nf(&c["faces"]))).collect();
    assert_eq!(mc_colors(&model), want, "mcColors");
    let pairs = |v: &Value| -> Vec<(String, f64)> {
        v.as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap().to_string(), nf(&c["area"]))).collect()
    };
    for c in o["flat"].as_array().unwrap() {
        let got = mc_flat_colors(&model, nf(&c["a"]));
        let want = pairs(&c["r"]);
        assert_eq!(got.len(), want.len(), "mcFlatColors({})", c["a"]);
        for (g, e) in got.iter().zip(&want) {
            assert_eq!(g.0, e.0);
            close(g.1, e.1, "area");
        }
    }
    assert_eq!(mc_flat_colors(&model, 1.0).len(), pairs(&o["flatDefault"]).len());

    let walk = |poses: Option<&HashMap<String, M4>>| -> Vec<Value> {
        let mut l = Vec::new();
        walk_posed(&model, poses, &mut |def, m, path, color| {
            l.push(json!({"def": def.name, "m": m.to_vec(), "path": path, "color": color}))
        });
        l
    };
    let check = |got: Vec<Value>, want: &Value, what: &str| {
        let want = want.as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{what}: length");
        for (g, e) in got.iter().zip(want) {
            assert_eq!(g["def"], e["def"], "{what}");
            assert_eq!(arr(&g["path"]), arr(&e["path"]), "{what}");
            assert_eq!(g["color"], e["color"], "{what}");
            for (a, b) in arr(&g["m"]).iter().zip(arr(&e["m"])) {
                close(*a, b, what);
            }
        }
    };
    check(walk(None), &o["walk"], "walkPosed without poses");
    let mut poses: HashMap<String, M4> = HashMap::new();
    poses.insert(format!("{}", ids[1]), translation(100., 0., 0.));
    poses.insert(format!("{}/1", ids[1]), translation(0., 0., 9.));
    poses.insert(format!("{}", ids[0]), [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -1., -1., -1., 1.]);
    check(walk(Some(&poses)), &o["walkPosed"], "walkPosed with poses");
}

#[test]
fn keys_tiles_sun_camera_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["keyOf"].as_array().unwrap() {
        assert_eq!(key_of(c[0].as_str(), c[1].as_str()), c[2].as_str().unwrap(), "keyOf({}, {})", c[0], c[1]);
    }
    for c in o["tile"].as_array().unwrap() {
        let got = tile_of(c[0].as_str().unwrap());
        for (a, b) in got.iter().zip(arr(&c[1])) {
            close(*a, b, &format!("tileOf({})", c[0]));
        }
    }
    for c in o["sun"].as_array().unwrap() {
        let settings = if c["settings"].is_null() { json!({}) } else { c["settings"].clone() };
        let got = mc_sun(&c["style"], &settings);
        match (got, c["r"].is_null()) {
            (None, true) => {}
            (Some(g), false) => {
                for (a, b) in g.iter().zip(arr(&c["r"])) {
                    close(*a, b, &format!("mcSun({} {})", c["style"], c["settings"]));
                }
            }
            _ => panic!("mcSun presence {c}"),
        }
    }
    for c in o["cam"].as_array().unwrap() {
        let got = cam_spec(&c["s"], nf(&c["r"]), nf(&c["a"]));
        for (a, b) in got.world.iter().zip(arr(&c["out"]["world"])) {
            close(*a, b, "camSpec world");
        }
        for (a, b) in got.proj.iter().zip(arr(&c["out"]["proj"])) {
            close(*a, b, "camSpec proj");
        }
    }
}
