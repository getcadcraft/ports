//! JS-oracle tests for `cc_m3d::anim_shapes` (anim/shapes.js) and `cc_m3d::anim_weights` (anim/weights.js) on a 5×4
//! grid mesh with one dead vertex. Expected values are the Node output of the 0.16.0 JavaScript with its own `mesh.js`
//! (`data/anim_shapes_weights_oracle.json`; `node o_shw.mjs`): positions, every layer and the dead flags after each
//! step, including hostile ids, a short position list, an edit that adds a vertex, and a dab with radius 0.

use cc_m3d::anim_rig::{Bone, Rig};
use cc_m3d::anim_shapes::*;
use cc_m3d::anim_weights::*;
use cc_m3d::mesh_ws::Mesh;
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_shapes_weights_oracle.json");
const TOL: f64 = 1e-9;

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn vecf(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn near(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: length");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x.is_nan() && y.is_nan() {
            continue;
        }
        assert!((x - y).abs() <= TOL * (1.0 + y.abs()), "{what}[{i}]: {x} vs {y}");
    }
}
fn mk(o: &Value) -> Mesh {
    let pts: Vec<[f64; 3]> = o["pts"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect();
    let faces: Vec<Vec<i32>> =
        o["faces"].as_array().unwrap().iter().map(|q| q.as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect()).collect();
    let mut m = Mesh::from_lists(&pts, &faces).unwrap();
    m.remove_faces(&[0], false);
    m
}
fn check(m: &Mesh, want: &Value, what: &str) {
    assert_eq!(m.nv as f64, f(&want["nv"]), "{what}: nv");
    let p: Vec<f64> = (0..m.nv).flat_map(|v| m.pos(v as i32)).collect();
    near(&p, &vecf(&want["P"]), &format!("{what} P"));
    let dead: Vec<f64> = (0..m.nv).map(|v| if m.vert_dead(v as i32) { 1.0 } else { 0.0 }).collect();
    near(&dead, &vecf(&want["dead"]), &format!("{what} dead"));
    let names = m.attr_names();
    let wn: Vec<&String> = want["attrs"].as_object().unwrap().keys().collect();
    assert_eq!(names.iter().collect::<Vec<_>>(), wn, "{what}: layer names");
    for n in &names {
        let size = m.attr_info(n).unwrap().size;
        let got = &m.attr_array(n).unwrap()[..m.nv * size];
        near(got, &vecf(&want["attrs"][n.as_str()]), &format!("{what} layer {n}"));
    }
}
fn rig(o: &Value) -> Rig {
    Rig {
        id: "r".into(),
        name: "r".into(),
        def: "d".into(),
        mode: "lbs".into(),
        bones: o["rig"]["bones"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                let v3 = |k: &str| [f(&b[k][0]), f(&b[k][1]), f(&b[k][2])];
                Bone {
                    id: b["id"].as_str().unwrap().into(),
                    name: b["name"].as_str().unwrap().into(),
                    parent: b["parent"].as_str().unwrap().into(),
                    head: v3("head"),
                    tail: v3("tail"),
                    roll: 0.0,
                    deform: b["deform"].as_bool().unwrap(),
                }
            })
            .collect(),
    }
}

#[test]
fn shapes_steps() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let log = o["shapes"].as_array().unwrap();
    let mut m = mk(&o);
    let pos: Vec<f64> =
        o["pts"].as_array().unwrap().iter().enumerate().flat_map(|(i, p)| [f(&p[0]) + 0.1 * i as f64, f(&p[1]), f(&p[2]) + 0.25]).collect();
    let mut i = 0;
    let mut step = |m: &Mesh, got: Value| {
        let e = &log[i];
        i += 1;
        assert_eq!(got, e[1], "step {}: {}", i, e[0]);
        check(m, &e[2], e[0].as_str().unwrap());
    };
    let b = |x: Result<bool, &'static str>| Value::Bool(x.unwrap());
    let r = add_shape(&mut m, "k1");
    step(&m, b(r));
    let r = add_shape(&mut m, "k1");
    step(&m, b(r));
    let r = add_shape(&mut m, "kx");
    step(&m, b(r));
    let r = add_shape(&mut m, "k12345");
    step(&m, b(r));
    let r = add_shape(&mut m, "k10");
    step(&m, b(r));
    let r = add_shape(&mut m, "k2");
    step(&m, b(r));
    let r = add_shape(&mut m, "k");
    step(&m, b(r));
    step(&m, serde_json::json!(shape_ids(&m)));
    step(&m, serde_json::json!(next_shape_id(&m)));
    let r = set_from_positions(&mut m, "k2", &pos[..10]);
    step(&m, b(r));
    let r = set_from_positions(&mut m, "k2", &pos);
    step(&m, b(r));
    let r = set_from_positions(&mut m, "k3", &pos);
    step(&m, b(r));
    let r = set_from_positions(&mut m, "zz", &pos);
    step(&m, b(r));
    // `null` positions: not a list at all
    let r = set_from_positions(&mut m, "k2", &[]);
    step(&m, b(r));
    step(&m, serde_json::json!(shape_ids(&m)));
    step(&m, serde_json::json!(next_shape_id(&m)));
    let ws: Vec<Vec<(String, f64)>> =
        vec![vec![], vec![("k2".into(), 0.5)], vec![("k2".into(), 1.0), ("k3".into(), -0.25), ("nope".into(), 3.0), ("k1".into(), 0.0)]];
    for (k, w) in ws.iter().enumerate() {
        let got: Vec<f64> = blend_shapes(&m, w, None).iter().map(|x| f64::from(*x)).collect();
        near(&got, &vecf(&o["blend"][k]), &format!("blend {k}"));
    }
    let got: Vec<f64> = blend_shapes(&m, &[], None).iter().map(|x| f64::from(*x)).collect();
    near(&got, &vecf(&o["blend"][3]), "blend null weights");
    let reuse = blend_shapes(&m, &[("k2".into(), 1.0)], Some(vec![0f32; 100]));
    assert_eq!(reuse.len(), 100);
    let got: Vec<f64> = reuse[..m.nv * 3].iter().map(|x| f64::from(*x)).collect();
    near(&got, &vecf(&o["blendReuse"]), "blend reuse");
    step(&m, serde_json::json!(editing(&m)));
    let r = begin_edit(&mut m, "k9");
    step(&m, b(r));
    let r = begin_edit(&mut m, "k2");
    step(&m, b(r));
    let r = begin_edit(&mut m, "k3");
    step(&m, b(r));
    step(&m, serde_json::json!(editing(&m)));
    m.set_pos(7, 5.0, 5.0, 5.0);
    m.set_pos(8, 1.25, 2.5, -1.0);
    let nv = m.add_vertex(9.0, 9.0, 9.0);
    step(&m, serde_json::json!(nv));
    let r = finish_edit(&mut m).unwrap();
    step(&m, serde_json::json!(r));
    step(&m, serde_json::json!(editing(&m)));
    let r = finish_edit(&mut m).unwrap();
    step(&m, serde_json::json!(r));
    let r = begin_edit(&mut m, "k1");
    step(&m, b(r));
    m.set_pos(3, 0.0, 0.0, 7.0);
    let r = cancel_edit(&mut m);
    step(&m, Value::Bool(r));
    let r = cancel_edit(&mut m);
    step(&m, Value::Bool(r));
    let r = remove_shape(&mut m, "k10");
    step(&m, Value::Bool(r));
    let r = remove_shape(&mut m, "k10");
    step(&m, Value::Bool(r));
    assert_eq!(i, log.len());
}

fn wmap_check(got: &WeightMap, want: &Value, what: &str) {
    let w = want.as_array().unwrap();
    assert_eq!(got.len(), w.len(), "{what}");
    for (g, e) in got.iter().zip(w) {
        assert_eq!(g.0, e[0].as_str().unwrap());
        near(&g.1, &vecf(&e[1]), &format!("{what} {}", g.0));
    }
}

#[test]
fn auto_weights_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let r = rig(&o);
    let m = mk(&o);
    wmap_check(&auto_weights(&m, &r, "heat", 200), &o["auto"]["heat"], "heat");
    wmap_check(&auto_weights(&m, &r, "envelope", 200), &o["auto"]["envelope"], "envelope");
    wmap_check(&auto_weights(&m, &r, "heat", 5), &o["auto"]["heat5"], "heat5");
    wmap_check(&auto_weights(&m, &r, "heat", 1), &o["auto"]["heat1"], "heat1");
    let only_off = Rig { bones: vec![r.bones[3].clone()], ..r.clone() };
    wmap_check(&auto_weights(&m, &only_off, "heat", 200), &o["auto"]["none"], "no deforming bones");
    let no_bones = Rig { bones: vec![], ..r.clone() };
    assert!(auto_weights(&m, &no_bones, "heat", 200).is_empty() && o["auto"]["empty"].as_array().unwrap().is_empty());
}

#[test]
fn write_dabs_and_joints() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let r = rig(&o);
    let mut m = mk(&o);
    let w = auto_weights(&m, &r, "heat", 200);
    write_weights(&mut m, &r, &w).unwrap();
    check(&m, &o["written"], "written");
    for (i, d) in o["dabs"].as_array().unwrap().iter().enumerate() {
        let bone = d[0].as_str().unwrap();
        let spec = &d[1];
        let mut dab = Dab::new([f(&spec["p"][0]), f(&spec["p"][1]), f(&spec["p"][2])], f(&spec["r"]));
        if let Some(x) = spec["strength"].as_f64() {
            dab.strength = x;
        }
        if let Some(x) = spec["mode"].as_str() {
            dab.mode = x.into();
        }
        if let Some(x) = spec["value"].as_f64() {
            dab.value = x;
        }
        if let Some(x) = spec["normalise"].as_bool() {
            dab.normalise = x;
        }
        let n = paint_dab(&mut m, bone, &dab, Some(&r)).unwrap();
        assert_eq!(n as f64, f(&d[2]), "dab {i}: changed");
        check(&m, &d[3], &format!("dab {i}"));
    }
    // glTF joints and weights
    let mut m = mk(&o);
    use cc_m3d::mesh_ws::{AttrType, Domain};
    m.add_attr("joints", Domain::Vertex, 4, AttrType::I32, 0.0).unwrap();
    m.add_attr("weights", Domain::Vertex, 4, AttrType::F32, 0.0).unwrap();
    for v in 0..m.nv {
        m.set_attr("joints", v as i32, &[(v % 3) as f64, ((v + 1) % 4) as f64, -1.0, 7.0]).unwrap();
        m.set_attr("weights", v as i32, &[0.5, f32r(0.25 + v as f64 * 0.01), f32r(0.9), f32r(0.1)]).unwrap();
    }
    assert!(from_joints(&mut m, &r).unwrap());
    check(&m, &o["fromJoints"][1], "fromJoints");
    let mut m2 = mk(&o);
    assert!(!from_joints(&mut m2, &r).unwrap());
    check(&m2, &o["fromJointsNone"][1], "fromJoints without layers");
    // the helper
    assert_eq!(seg_dist([0.0, 1.0, 0.0], [0.0; 3], [2.0, 0.0, 0.0]), 1.0);
    assert_eq!(seg_dist([5.0, 0.0, 0.0], [0.0; 3], [2.0, 0.0, 0.0]), 3.0);
    assert_eq!(seg_dist([3.0, 4.0, 0.0], [0.0; 3], [0.0; 3]), 5.0);
    assert_eq!(layer("b1"), "weight.b1");
}
