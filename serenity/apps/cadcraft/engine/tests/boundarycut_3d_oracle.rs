//! boundarycut_3d.rs (plan3d, run3d, sheetFaces, placeSheet, closedTree, worldPoint of boundarycut-cmd.js, 0.17.0) against the
//! JavaScript: `tests/data/boundarycut_3d_oracle.json` came from `boundarycut_3d_oracle.mjs`. The model is the JavaScript's own
//! snapshot, restored here for every case; plans and the model after the jobs ran are compared.
use cc_cad::entity::Vertex;
use cc_cad_geom::boundarycut::{V3, boundary_from_points};
use cc_cad_geom::boundarycut_faces::Face;
use cc_engine::boundarycut_3d::*;
use cc_engine::cmd::solid3d::bool3d::solid_triangles;
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use cc_m3d::solids::solid_info;
use serde_json::{Value, json};
use std::rc::Rc;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        (Value::Null, Value::String(s)) if s == "NaN" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn p3(v: &Value) -> V3 {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn inf(f: f64) -> Value {
    if f == f64::INFINITY {
        json!("Infinity")
    } else if f == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(f)
    }
}
fn face_json(f: &Face) -> Value {
    let mut o = json!({ "loops": f.loops });
    if let Some(c) = &f.color {
        o["color"] = c.clone();
    }
    o
}
fn act_name(a: Act) -> &'static str {
    match a {
        Act::Keep => "keep",
        Act::Drop => "drop",
        Act::Cut => "cut",
        Act::Clip => "clip",
        Act::Sheet => "sheet",
        Act::None => "none",
        Act::Locked => "locked",
    }
}
fn summary(m: &Model) -> Value {
    let root = m.root().unwrap();
    let mut rows: Vec<(f64, Value)> = root
        .insts
        .iter()
        .map(|(iid, i)| {
            let d0 = m.def(&i.def).unwrap();
            // a mesh definition's faces are those its mesh gives
            let shown = d0.mesh.as_ref().map(|x| cc_m3d::mesh_def::mesh_geometry(x).unwrap());
            let d = shown.as_ref().unwrap_or(d0);
            let tris = if d0.mesh.is_some() {
                cc_m3d::def::with_plain_face_tris(|| d.faces.values().flat_map(|f| cc_m3d::def::face_tris(d, f)).map(|t| t.map(|v| cc_m3d::vec::apply(&i.m, d.v(v)))).collect::<Vec<_>>())
            } else {
                solid_triangles(m, iid)
            };
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for t in &tris {
                for p in t {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
            (
                iid,
                json!({ "iid": iid, "name": d0.name, "kind": d0.kind, "faces": d.faces.len(), "verts": d.verts.len(), "soft": d.edges.values().filter(|e| e.soft).count(),
                    "edges": d.edges.len(), "insts": d.insts.len(), "tris": tris.len(), "lo": lo.map(inf), "hi": hi.map(inf), "iname": i.name, "m": i.m }),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    Value::Array(rows.into_iter().map(|r| r.1).collect())
}

#[test]
fn boundarycut_3d_match() {
    let w: Value = serde_json::from_str(include_str!("data/boundarycut_3d_oracle.json")).unwrap();
    let k = w["K"].as_f64().unwrap();
    let ids = w["ids"].as_object().unwrap();
    let load = || {
        let mut m = Model::new();
        m.restore(&SnapRef::Str(Rc::from(w["snap"].as_str().unwrap()))).unwrap();
        m
    };
    let locked = ids["locked"].as_f64().unwrap();
    let sets: [(&str, &[&str]); 5] = [
        ("all", &["cross", "inside", "outside", "sheet", "nest", "mesh", "wire", "locked", "mirror"]),
        ("nocut", &["inside", "outside", "sheet", "nest", "mesh", "wire", "locked", "mirror"]),
        ("sheets", &["sheet", "nest"]),
        ("cut", &["cross"]),
        ("none", &[]),
    ];
    let mut ran = 0;
    for c in w["cases"].as_array().unwrap() {
        let what = format!("{} {} {} {}", c["b"], c["d"], c["keep"], c["set"]);
        let pts: Vec<Vertex> = w["bounds"][c["b"].as_str().unwrap()]["pts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Vertex::new(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["b"].as_f64().unwrap()))
            .collect();
        let b = boundary_from_points(&pts).unwrap();
        let d = p3(&w["dirs"][c["d"].as_str().unwrap()]);
        let keep = c["keep"].as_str().unwrap();
        let set = sets.iter().find(|s| s.0 == c["set"].as_str().unwrap()).unwrap().1;
        let iids: Vec<f64> = set.iter().map(|n| ids[*n].as_f64().unwrap()).collect();
        let mut m = load();
        let plan = plan_3d(&m, k, &iids, &b, d, keep, &|i| i == locked);
        if c["plan"].is_null() {
            assert!(plan.is_err(), "{what}: edge-on");
            continue;
        }
        let plan = plan.unwrap();
        let jobs: Vec<Value> = plan
            .jobs
            .iter()
            .map(|j| {
                json!({ "iid": j.iid, "act": act_name(j.act), "name": if j.name.is_empty() { Value::Null } else { json!(j.name) }, "mesh": j.mesh,
                    "ntris": if j.r.is_some() || j.tris.is_empty() { Value::Null } else { json!(j.tris.len()) },
                    "r": j.r.as_ref().map(|r| json!({ "faces": r.faces.iter().map(face_json).collect::<Vec<_>>(), "clipped": r.clipped, "removed": r.removed })),
                    "soft": if j.r.is_some() { json!(j.soft.iter().map(|(a, b, s)| json!([a, b, s])).collect::<Vec<_>>()) } else { Value::Null } })
            })
            .collect();
        same(&json!({ "ring": plan.ring, "jobs": jobs }), &c["plan"], &format!("{what} plan"));
        if c["after"].is_null() {
            continue;
        }
        let mut count = Count::default();
        run_3d(&mut m, &plan, d, keep, &mut count, &mut |_, _| Cutted::Failed);
        same(
            &json!({ "solids": count.solids, "mesh": count.mesh, "gone3d": count.gone3d, "locked": count.locked, "nothing": count.nothing, "sheets": count.sheets,
                "faceCut": count.face_cut, "faceGone": count.face_gone, "failed": count.failed }),
            &c["count"],
            &format!("{what} count"),
        );
        same(&summary(&m), &c["after"], &format!("{what} after"));
        ran += 1;
    }
    assert!(ran > 30);
    let m = load();
    for c in w["closed"].as_array().unwrap() {
        let iid = ids[c["n"].as_str().unwrap()].as_f64().unwrap();
        let def = m.def(&m.root().unwrap().insts.get(iid).unwrap().def).unwrap();
        assert_eq!(closed_tree(&m, def, 0), c["r"].as_bool().unwrap(), "closedTree {c}");
        let _ = solid_info(def);
    }
    let fr = &w["frame"];
    let frame = Frame { o: p3(&fr["o"]), x: p3(&fr["x"]), y: p3(&fr["y"]), z: p3(&fr["z"]) };
    for c in w["wp"].as_array().unwrap() {
        let p = c["p"].as_array().unwrap();
        let q = [p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), p.get(2).and_then(Value::as_f64).unwrap_or(0.0)];
        // the frame is used only on the 3D tab with the UCS on a face
        let on = c["on"].as_bool().unwrap() && c["frame"].as_bool().unwrap();
        let r = world_point(if on { Some(&frame) } else { None }, q);
        same(&json!({ "x": r[0], "y": r[1], "z": r[2] }), &c["r"], &format!("worldPoint {c}"));
    }
}
