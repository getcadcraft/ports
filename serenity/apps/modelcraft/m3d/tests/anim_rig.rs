//! JS-oracle tests for `cc_m3d::anim_math`, `anim_rig` and `anim_constraints` (anim/rig.js, anim/constraints.js,
//! anim/deform.js `rigWorld`, anim/skin-gpu.js `packBones`, and the matrix helpers of render/anim.js). Expected values
//! are the Node output of the 0.16.0 JavaScript (`data/anim_rig_oracle.json`; the script is
//! `node o_rig.mjs > anim_rig_oracle.json`, importing the modules under `apps-src/modelcraft-0.16.0/app/`).

use std::collections::HashMap;

use cc_m3d::anim_constraints::*;
use cc_m3d::anim_math::*;
use cc_m3d::anim_rig::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_rig_oracle.json");
const TOL: f64 = 1e-9;

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn vecf(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn flat(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().flat_map(vecf).collect()
}
fn v3(v: &Value) -> V3 {
    let a = vecf(v);
    [a[0], a[1], a[2]]
}
fn m16(v: &Value) -> M16 {
    let a = vecf(v);
    let mut m = [0.0; 16];
    m.copy_from_slice(&a);
    m
}
fn near(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: length");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!((x - y).abs() <= TOL * (1.0 + y.abs()), "{what}[{i}]: {x} vs {y}");
    }
}
fn mat_map(v: &Value) -> HashMap<String, M16> {
    v.as_object().unwrap().iter().map(|(k, m)| (k.clone(), m16(m))).collect()
}
fn check_map(got: &HashMap<String, M16>, want: &Value, what: &str) {
    let w = mat_map(want);
    assert_eq!(got.len(), w.len(), "{what}: keys");
    for (k, m) in &w {
        near(&got[k], m, &format!("{what}.{k}"));
    }
}
fn rig(o: &Value) -> Rig {
    let r = &o["rig"];
    Rig {
        id: r["id"].as_str().unwrap().into(),
        name: r["name"].as_str().unwrap().into(),
        def: r["def"].as_str().unwrap().into(),
        mode: r["mode"].as_str().unwrap().into(),
        bones: r["bones"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| Bone {
                id: b["id"].as_str().unwrap().into(),
                name: b["name"].as_str().unwrap().into(),
                parent: b["parent"].as_str().unwrap().into(),
                head: v3(&b["head"]),
                tail: v3(&b["tail"]),
                roll: f(&b["roll"]),
                deform: b["deform"].as_bool().unwrap(),
            })
            .collect(),
    }
}
fn poses() -> HashMap<String, Pose> {
    let mut m = HashMap::new();
    m.insert("b2".to_string(), Pose { rotation: Some([10.0, 20.0, 30.0]), ..Default::default() });
    m.insert("b3".to_string(), Pose { location: Some([0.1, 0.0, 0.0]), rotation: Some([0.0, 45.0, -10.0]), scale: Some([1.0, 1.2, 1.0]) });
    m.insert("b4".to_string(), Pose { rotation: Some([90.0, 0.0, 0.0]), ..Default::default() });
    m
}
fn target(v: &Value) -> Option<Target> {
    if v.is_null() {
        return None;
    }
    Some(match v["kind"].as_str().unwrap() {
        "point" => Target::Point(v3(&v["p"])),
        "bone" => Target::Bone { rig: v["rig"].as_str().unwrap().into(), bone: v["bone"].as_str().unwrap().into() },
        _ => Target::Obj(vecf(&v["path"])),
    })
}
fn range3(v: &Value) -> Option<[Option<[f64; 2]>; 3]> {
    let a = v.as_array()?;
    let g = |i: usize| a.get(i).and_then(|x| x.as_array()).map(|r| [f(&r[0]), f(&r[1])]);
    Some([g(0), g(1), g(2)])
}
fn cons(v: &Value) -> Constraint {
    let mix = &v["mix"];
    let b = |k: &str| mix[k].as_bool().unwrap_or(false);
    Constraint {
        id: v["id"].as_str().unwrap().into(),
        owner: v["owner"].as_str().unwrap().into(),
        on: v["on"].as_bool().unwrap(),
        kind: v["type"].as_str().unwrap().into(),
        influence: v["influence"].as_f64().unwrap_or(f64::NAN),
        target: target(&v["target"]),
        pole: target(&v["pole"]),
        chain: v["chain"].as_u64().unwrap_or(0) as usize,
        iterations: v["iterations"].as_u64().map(|x| x as usize),
        axis: v["axis"].as_str().map(String::from),
        up: v["up"].as_str().map(String::from),
        mix: [b("location"), b("rotation"), b("scale")],
        limits: Limits {
            location: range3(&v["limits"]["location"]),
            rotation: range3(&v["limits"]["rotation"]),
            scale: range3(&v["limits"]["scale"]),
        },
        inverse: v["inverse"].as_array().map(|_| m16(&v["inverse"])),
        offset: v["offset"].as_f64().unwrap_or(f64::NAN),
        follow: v["follow"].as_bool().unwrap_or(false),
    }
}
fn pose_of(p: &HashMap<String, Pose>) -> impl Fn(&str) -> Option<Pose> + '_ {
    move |id| p.get(id).copied()
}

#[test]
fn pose_order_skin_and_points() {
    let o = oracle();
    let r = rig(&o);
    let p = poses();
    let pm = pose_matrices(&r, &pose_of(&p));
    check_map(&pm.world, &o["pose"]["world"], "world");
    check_map(&pm.skin, &o["pose"]["skin"], "skin");
    check_map(&pm.rest, &o["pose"]["rest"], "rest");
    let ord: Vec<&str> = order(&r).iter().map(|b| b.id.as_str()).collect();
    let want: Vec<&str> = o["order"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert_eq!(ord, want);
    let arr = skin_matrix_array(&r, &pm.skin);
    near(&arr, &vecf(&o["skinArray"]), "skinArray");
    for (bp, w) in bone_points(&r, &pm.world).iter().zip(o["bonePoints"].as_array().unwrap()) {
        assert_eq!(bp.id, w["id"].as_str().unwrap());
        near(&bp.head, &vecf(&w["head"]), "head");
        near(&bp.tail, &vecf(&w["tail"]), "tail");
    }
    near(&inv(&[1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]), &vecf(&o["inv"][0]), "singular inverse");
    near(&inv(&pm.world["b3"]), &vecf(&o["inv"][1]), "inverse");
    near(&dual_quats(&arr, 5), &vecf(&o["dq"]), "dual quats");
    // weights → packed → skinned points
    let w: Vec<(&str, [f32; 6])> = vec![
        ("b1", [1.0, 0.5, 0.0, 0.0, 0.0, 0.0]),
        ("b2", [0.0, 0.5, 1.0, 0.3, 0.0, 0.0]),
        ("b3", [0.0, 0.0, 0.0, 0.7, 0.5, 0.0]),
        ("b4", [0.0, 0.0, 0.0, 0.0, 0.5, 0.0]),
        ("b5", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
    ];
    let mut mesh = cc_m3d::mesh_ws::Mesh::new();
    for i in 0..6 {
        mesh.add_vertex(i as f64, 0.0, 0.0);
    }
    for (id, vals) in &w {
        let name = format!("weight.{id}");
        mesh.add_attr(&name, cc_m3d::mesh_ws::Domain::Vertex, 1, cc_m3d::mesh_ws::AttrType::F32, 0.0).unwrap();
        for (v, x) in vals.iter().enumerate() {
            mesh.set_attr(&name, v as i32, &[f64::from(*x)]).unwrap();
        }
    }
    let packed = pack_weights(&mesh, &r, 4);
    let wj: Vec<i32> = o["packed"]["joints"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect();
    assert_eq!(packed.joints, wj);
    for (a, b) in packed.weights.iter().zip(vecf(&o["packed"]["weights"])) {
        assert!((f64::from(*a) - b).abs() < 1e-7, "{a} vs {b}");
    }
    let p0 = [0.0, 0.0, 0.5, 0.1, 0.0, 1.2, 0.0, 0.5, 1.8, 0.5, 0.5, 2.2, 1.4, 0.6, 2.5, 5.0, 5.0, 5.0];
    for mode in ["lbs", "dqs"] {
        let mut pts = p0.to_vec();
        skin_points(6, &packed, &arr, mode, &mut pts);
        near(&pts, &vecf(&o[format!("skin_{mode}")]), mode);
    }
    assert_eq!(pack_bones(&arr, "lbs").len() as f64, f(&o["packBones"][0]));
    let dq: Vec<f64> = pack_bones(&arr, "dqs").iter().map(|x| f64::from(*x)).collect();
    near(&dq, &vecf(&o["packBones"][1]), "packBones dqs");
}

#[test]
fn matrix_helpers() {
    let o = oracle();
    for (d, w) in o["decompose"].as_array().unwrap().iter().enumerate() {
        let m = match d {
            0 => &o["pose"]["world"]["b2"],
            1 => &o["pose"]["world"]["b3"],
            _ => &Value::Null,
        };
        let m = if m.is_null() { [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 4.0, 5.0, 6.0, 1.0] } else { m16(m) };
        let t = decompose(&m);
        near(&t.t, &vecf(&w["t"]), "t");
        near(&t.q, &vecf(&w["q"]), "q");
        near(&t.s, &vecf(&w["s"]), "s");
        near(&compose_trs(&t), &vecf(&o["compose"][d]), "compose");
    }
    let s = &o["slerp"];
    near(&slerp([0.0, 0.0, 0.0, 1.0], [0.0, 0.7071067811865476, 0.0, 0.7071067811865476], 0.3), &vecf(&s[0]), "slerp");
    near(&slerp([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, -1.0], 0.5), &vecf(&s[1]), "slerp neg");
    near(&slerp([0.0, 0.0, 0.0, 1.0], [0.001, 0.0, 0.0, 0.9999995], 0.5), &vecf(&s[2]), "slerp near");
    for e in o["euler"].as_array().unwrap() {
        let ang = v3(&e["e"]);
        near(&euler_to_quat(ang), &vecf(&e["q"]), "euler_to_quat");
        near(&quat_to_euler(euler_to_quat(ang), None), &vecf(&e["back"]), "quat_to_euler");
        near(&quat_to_euler(euler_to_quat(ang), Some([ang[0] + 360.0, ang[1], ang[2] - 360.0])), &vecf(&e["near"]), "quat_to_euler near");
    }
    assert_eq!(path_key(&[1.0, 22.0, 3.0]), "1/22/3");
}

#[test]
fn ik_helpers() {
    let o = oracle();
    let pairs = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, -1.0, 0.0]),
    ];
    for (i, (u, v)) in pairs.iter().enumerate() {
        near(&swing(*u, *v), &vecf(&o["swing"][i]), "swing");
    }
    let tb = |key: &str, got: (V3, V3)| {
        near(&got.0, &vecf(&o[key]["elbow"]), key);
        near(&got.1, &vecf(&o[key]["end"]), key);
    };
    tb("twoBone", two_bone_ik([0.0; 3], 1.0, 1.0, [1.2, 0.3, 0.4], Some([0.0, 1.0, 0.0])));
    tb("twoBone2", two_bone_ik([0.0; 3], 1.0, 1.0, [0.0, 0.0, 5.0], None));
    tb("twoBone3", two_bone_ik([0.0; 3], 2.0, 0.5, [0.0; 3], Some([0.0, 0.0, 1.0])));
    let fl = |v: Vec<V3>| -> Vec<f64> { v.into_iter().flatten().collect() };
    let j4 = [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0], [0.0, 0.0, 3.0]];
    near(&fl(fabrik(&j4, &[1.0, 1.0, 1.0], [1.0, 1.0, 1.5], 12)), &flat(&o["fabrik"]), "fabrik");
    near(&fl(fabrik(&j4[..3], &[1.0, 1.0], [0.0, 0.0, 9.0], 12)), &flat(&o["fabrik2"]), "fabrik reach");
    let line = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 2.0, 0.0, 1.0, 2.0, 3.0];
    let ks = [0.0, 0.25, 0.5, 1.0, 1.5, -1.0];
    let want = o["alongPath"].as_array().unwrap();
    for (i, k) in ks.iter().enumerate() {
        let (p, d) = along_path(&line, false, *k).unwrap();
        near(&p, &vecf(&want[i]["p"]), "alongPath p");
        near(&d, &vecf(&want[i]["d"]), "alongPath d");
    }
    let (p, d) = along_path(&line, true, 0.9).unwrap();
    near(&p, &vecf(&want[6]["p"]), "closed p");
    near(&d, &vecf(&want[6]["d"]), "closed d");
    assert!(along_path(&[0.0, 0.0, 0.0], false, 0.5).is_none() && want[7].is_null());
    let (p, d) = along_path(&[1.0, 1.0, 1.0, 1.0, 1.0, 1.0], false, 0.5).unwrap();
    near(&p, &vecf(&want[8]["p"]), "zero length p");
    near(&d, &vecf(&want[8]["d"]), "zero length d");
}

#[test]
fn solve_rig_matches() {
    let o = oracle();
    let r = rig(&o);
    let p = poses();
    let all: Vec<Constraint> = o["cons"].as_array().unwrap().iter().map(cons).collect();
    for s in o["solve"].as_array().unwrap() {
        let sel: Vec<Constraint> = s["set"].as_array().unwrap().iter().map(|i| all[i.as_u64().unwrap() as usize].clone()).collect();
        let got = solve_rig(&r, &pose_of(&p), &sel, &NoCtx);
        check_map(&got.world, &s["world"], &format!("world {}", s["set"]));
        check_map(&got.skin, &s["skin"], &format!("skin {}", s["set"]));
        check_map(&got.locals, &s["locals"], &format!("locals {}", s["set"]));
    }
    let ac: Vec<Constraint> = o["aimCons"].as_array().unwrap().iter().map(cons).collect();
    for (i, c) in ac.iter().enumerate() {
        let got = solve_rig(&r, &pose_of(&p), std::slice::from_ref(c), &NoCtx);
        check_map(&got.world, &o["aim"][i], "aim");
    }
    let rw = rig_world(&r, &all[..2], &pose_of(&p), None);
    check_map(&rw.world, &o["rigWorld"]["world"], "rigWorld");
    check_map(&rw.skin, &o["rigWorld"]["skin"], "rigWorld skin");
    // no constraint of this rig: the plain pose
    let plain = rig_world(&r, &[], &pose_of(&p), None);
    check_map(&plain.world, &o["pose"]["world"], "plain");
}

struct Objs {
    local: HashMap<String, M16>,
}
impl Objs {
    fn mat(&self, t: &Target, cur: &Poses) -> Option<M16> {
        match t {
            Target::Point(p) => Some([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, p[0], p[1], p[2], 1.0]),
            Target::Obj(p) => {
                let k = path_key(p);
                cur.get(&k).copied().or_else(|| self.local.get(&k).copied())
            }
            _ => None,
        }
    }
}
impl ObjCtx for Objs {
    fn local(&self, path: &[f64]) -> Option<M16> {
        self.local.get(&path_key(path)).copied()
    }
    fn parent_world(&self, _: &[f64], _: &Poses) -> M16 {
        IDENT
    }
    fn point(&self, t: &Target, cur: &Poses) -> Option<V3> {
        match t {
            Target::Point(p) => Some(*p),
            _ => self.mat(t, cur).map(|m| [m[12], m[13], m[14]]),
        }
    }
    fn matrix(&self, t: &Target, cur: &Poses) -> Option<M16> {
        self.mat(t, cur)
    }
    fn curve(&self, path: &[f64], _: &Poses) -> Option<Curve> {
        Some(Curve { pts: vec![0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 4.0, 4.0, 0.0, 0.0, 4.0, 0.0], closed: path[0] == 3.0 })
    }
}

#[test]
fn solve_objects_matches() {
    let o = oracle();
    let ob = &o["objects"];
    let cs: Vec<Constraint> = ob["cons"].as_array().unwrap().iter().map(cons).collect();
    let local: HashMap<String, M16> = mat_map(&ob["local"]);
    let ctx = Objs { local };
    let vals: Vals = ob["vals"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), vecf(v))).collect();
    let got = solve_objects(&cs, &Poses::default(), Some(&vals), &ctx);
    let want = ob["result"].as_array().unwrap();
    assert_eq!(got.0.len(), want.len());
    for (g, w) in got.0.iter().zip(want) {
        assert_eq!(g.0, w[0].as_str().unwrap(), "key order");
        near(&g.1, &vecf(&w[1]), &g.0);
    }
    let mut start = Poses::default();
    start.set("1", [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 9.0, 9.0, 9.0, 1.0]);
    let got2 = solve_objects(&cs[..1], &start, None, &ctx);
    let want2 = o["objects2"].as_array().unwrap();
    assert_eq!(got2.0.len(), want2.len());
    for (g, w) in got2.0.iter().zip(want2) {
        near(&g.1, &vecf(&w[1]), &g.0);
    }
    assert!(solve_objects(&[], &Poses::default(), None, &ctx).0.is_empty());
}
