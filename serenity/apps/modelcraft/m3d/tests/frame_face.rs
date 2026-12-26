//! JS-oracle tests for `cc_m3d::frame_face` (frame-face.js at modelcraft-v0.16.0, Node, on a real `Model`): faceAxes
//! of every face (and a missing one), alignFrameToFace for each face, alignFrameToAxes for three axis sets,
//! resetFrame from two placements, the refusals (root, missing, empty, stacked, dyn, no placement) and
//! axesOfPlacement. The model state compared after each is the vertex sums and every placement matrix.
//! Oracle: `node frame.mjs > data/frame_face_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::def::{Dyn, GroupMods};
use cc_m3d::frame_face::*;
use cc_m3d::model::place;
use cc_m3d::ops::{add_polygon, push_pull};
use cc_m3d::vec::{ident, mmul, rotation, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/frame_face_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn m16(v: &Value) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = v[i].as_f64().unwrap_or(f64::NAN);
    }
    m
}
fn last_face(def: &cc_m3d::Def) -> f64 {
    def.faces.keys().last().expect("a face")
}
fn build() -> (Model, [String; 4]) {
    let mut m = Model::new();
    let mut ids: Vec<String> = Vec::new();
    m.change("b", |m| {
        let g = m.new_def("group", Some("G"));
        let (c, s) = ((std::f64::consts::PI / 6.0).cos(), (std::f64::consts::PI / 6.0).sin());
        {
            let d = m.defs.get_mut(&g).ok_or(cc_m3d::Error::Type)?;
            add_polygon(d, &[[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 2.0 * c, 2.0 * s], [0.0, 2.0 * c, 2.0 * s]], None)?;
            let f = last_face(d);
            push_pull(d, f, 0.5);
            add_polygon(d, &[[5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 1.0, 0.0], [5.0, 1.0, 0.0]], None)?;
            let f = last_face(d);
            push_pull(d, f, 2.0);
        }
        let e = m.new_def("group", Some("Empty"));
        let st = m.new_def("group", Some("Stacked"));
        let dy = m.new_def("group", Some("Dyn"));
        for id in [&st, &dy] {
            let d = m.defs.get_mut(id).ok_or(cc_m3d::Error::Type)?;
            add_polygon(d, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], None)?;
        }
        if let Some(d) = m.defs.get_mut(&st) {
            d.mods = Some(GroupMods { src: "d1".into(), ops: vec![] });
        }
        if let Some(d) = m.defs.get_mut(&dy) {
            d.dyn_ = Some(Dyn { src: "d1".into(), size: vec![1.0, 1.0, 1.0], values: None });
        }
        let root = m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?;
        place(root, &g, &translation([1.0, 2.0, 3.0]));
        place(root, &g, &mmul(&rotation([0.0, 0.0, 1.0], 0.7, [0.0; 3]), &translation([-4.0, 0.0, 1.0])));
        place(root, &e, &ident());
        ids.extend([g, e, st, dy]);
        Ok(())
    })
    .expect("build");
    let a: [String; 4] = [ids[0].clone(), ids[1].clone(), ids[2].clone(), ids[3].clone()];
    (m, a)
}
fn state(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| {
                let (mut s, mut w, mut k) = ([0.0f64; 3], 0.0f64, 0.0f64);
                for p in d.verts.values() {
                    for i in 0..3 {
                        s[i] += p[i];
                    }
                    k += 1.0;
                    w += k * (p[0] + 2.0 * p[1] + 3.0 * p[2]);
                }
                json!({"id": d.id, "nv": d.verts.len(), "s": s.to_vec(), "w": w, "insts": d.insts.values().map(|i| json!([i.def, i.m.to_vec()])).collect::<Vec<_>>()})
            })
            .collect(),
    )
}
fn axes_json(a: &Axes) -> Value {
    json!({"x": a.x.to_vec(), "y": a.y.to_vec(), "z": a.z.to_vec()})
}
fn res<T>(r: Result<T, FrameErr>, ok: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(v) => ok(v),
        Err(e) => json!({"code": e.0}),
    }
}

#[test]
fn axes_and_matrices() {
    let o = oracle(ORACLE);
    let (m, ids) = build();
    let g = m.defs.get(&ids[0]).expect("G");
    for r in o["axes"].as_array().cloned().unwrap_or_default() {
        let fid = r[0].as_f64().unwrap_or(0.0);
        same(&res(face_axes(g, fid), |a| axes_json(&a)), &r[1], &format!("faceAxes {fid}"));
    }
    same(&json!(frame_matrix([1.0, 2.0, 3.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).to_vec()), &o["fm"], "frameMatrix");
    for r in o["placement"].as_array().cloned().unwrap_or_default() {
        same(&axes_json(&axes_of_placement(&m16(&r[0]))), &r[1], "axesOfPlacement");
    }
}

#[test]
fn aligning() {
    let o = oracle(ORACLE);
    for r in o["align"].as_array().cloned().unwrap_or_default() {
        let (mut m, ids) = build();
        let got = res(align_frame_to_face(&mut m, &ids[0], r[0].as_f64().unwrap_or(0.0)), |_| json!(true));
        same(&json!([r[0], got, state(&m)]), &r, "alignFrameToFace");
    }
    for r in o["axesAligned"].as_array().cloned().unwrap_or_default() {
        let (mut m, ids) = build();
        let ax = Axes { x: v3(&r[0]["x"]), y: v3(&r[0]["y"]), z: v3(&r[0]["z"]) };
        let got = res(align_frame_to_axes(&mut m, &ids[0], &ax), |_| json!(true));
        same(&json!([got, state(&m)]), &json!([r[1], r[2]]), &format!("alignFrameToAxes {}", r[0]));
    }
    for r in o["reset"].as_array().cloned().unwrap_or_default() {
        let (mut m, ids) = build();
        let idx = r[0].as_u64().unwrap_or(0) as usize;
        let mat = m.defs.get("root").and_then(|d| d.insts.values().nth(idx).map(|i| i.m));
        let got = res(reset_frame(&mut m, &ids[0], mat.as_ref()), |_| json!(true));
        same(&json!([got, state(&m)]), &json!([r[1], r[2]]), "resetFrame");
    }
}

#[test]
fn refusals() {
    let o = oracle(ORACLE);
    let ax = Axes { x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
    for r in o["refuse"].as_array().cloned().unwrap_or_default() {
        let (mut m, ids) = build();
        let before = state(&m);
        let name = r[0].as_str().unwrap_or("");
        let got = match name {
            "root" => align_frame_to_axes(&mut m, "root", &ax),
            "nodef" => align_frame_to_axes(&mut m, "nope", &ax),
            "empty" => align_frame_to_axes(&mut m, &ids[1], &ax),
            "stacked" => align_frame_to_axes(&mut m, &ids[2], &ax),
            "dyn" => align_frame_to_axes(&mut m, &ids[3], &ax),
            "resetNoInst" => reset_frame(&mut m, &ids[0], None),
            _ => align_frame_to_face(&mut m, "nope", 1.0),
        };
        same(&res(got, |_| json!(true)), &r[1], name);
        assert_eq!(state(&m), before, "{name} left the model alone");
    }
}
