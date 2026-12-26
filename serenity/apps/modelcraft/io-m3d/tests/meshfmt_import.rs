//! io/meshfmt-import.js `sceneExts`, `toPly` and `importScene` (and `extOf` of meshfmt/index.js, the test `readScene`'s
//! reader choice starts with) against the JavaScript's own results.
//!
//! The oracle: `tests/data/meshfmt_import_oracle.json`, written by `node gen-scene.mjs` (a script that imports a copy of
//! `modelcraft-0.16.0/app/io/meshfmt-import.js` with `export { toPly }` added and runs it on scenes: meshes with vertex or face
//! colours in each up axis and unit, faces with fewer than three corners, notes that merge with the PLY importer's, point
//! clouds with and without colours, a count of zero, one point, 200-letter names; 12 `toPly` conversions; 16 file names).

use cc_io_m3d::meshfmt_import::{Scene, SceneMesh, ScenePoints, ext_of, import_scene, scene_exts, to_ply};
use serde_json::{Map, Value, json};

mod common;
use common::{arr, mesh_summary, same};

const ORACLE: &str = include_str!("data/meshfmt_import_oracle.json");

fn nums(v: &Value) -> Option<Vec<f64>> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect())
}
fn f32s(v: &Value) -> Option<Vec<f32>> {
    nums(v).map(|a| a.into_iter().map(|x| x as f32).collect())
}
fn i32s(v: &Value) -> Vec<i32> {
    nums(v).unwrap_or_default().into_iter().map(|x| x as i32).collect()
}
fn mesh(m: &Value) -> SceneMesh {
    SceneMesh {
        name: m["name"].as_str().unwrap_or("").to_string(),
        p: nums(&m["P"]).unwrap_or_default(),
        counts: i32s(&m["counts"]),
        idx: i32s(&m["idx"]),
        colors: f32s(&m["colors"]),
        face_colors: f32s(&m["faceColors"]),
    }
}
fn scene(s: &Value) -> Scene {
    Scene {
        format: s["format"].as_str().unwrap_or("").to_string(),
        up: s["up"].as_str().unwrap_or("").to_string(),
        unit: s["unit"].as_f64(),
        meshes: s["meshes"].as_array().map(|a| a.iter().map(mesh).collect()).unwrap_or_default(),
        points: s["points"].as_object().map(|p| ScenePoints {
            p: f32s(&p["P"]).unwrap_or_default(),
            c: nums(&p["C"]).map(|a| a.into_iter().map(|x| x as u8).collect()),
            count: p["count"].as_f64().unwrap_or(0.0),
            of: p["of"].as_f64().unwrap_or(0.0),
        }),
        notes: s["notes"].as_object().cloned().unwrap_or_else(Map::new),
    }
}

#[test]
fn scene_exts_and_ext_of() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let want: Vec<&str> = o["exts"].as_array().expect("exts").iter().map(|x| x.as_str().expect("ext")).collect();
    assert_eq!(scene_exts(), want.as_slice());
    for c in o["extOf"].as_array().expect("extOf") {
        assert_eq!(ext_of(c[0].as_str().expect("name")), c[1].as_str().expect("ext"), "{}", c[0]);
    }
}

#[test]
fn to_ply_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["toPly"].as_array().expect("toPly") {
        let p = to_ply(&mesh(&c["mesh"]), c["up"].as_str().expect("up"), c["scale"].as_f64().expect("scale"));
        let ia: Vec<f64> = p.face_index.as_deref().unwrap_or(&[]).iter().map(|x| f64::from(*x)).collect();
        let sa: Vec<f64> = p.face_start.as_deref().unwrap_or(&[]).iter().map(|x| f64::from(*x)).collect();
        let got = json!({
            "vertices": p.vertices, "faces": p.faces, "positions": arr(p.positions.as_deref().unwrap_or(&[])),
            "colors": p.colors.as_deref().map_or(Value::Null, arr), "faceIndex": common::arr64(&ia), "faceStart": common::arr64(&sa),
            "faceColors": p.face_colors.as_deref().map_or(Value::Null, arr), "normals": Value::Null, "uvs": Value::Null,
            "comments": [], "notes": {},
        });
        if let Err(e) = same(&c["r"], &got, &format!("toPly {} {}", c["up"], c["scale"])) {
            panic!("{e}");
        }
    }
}

#[test]
fn import_scene_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        let mut model = cc_m3d::Model::new();
        let r = import_scene(&mut model, &scene(&c["S"]), c["name"].as_str().unwrap_or(""));
        let def = model.def(&r.def).expect("def");
        let insts: Vec<Value> = def
            .insts
            .iter()
            .map(|(_, i)| {
                let sd = model.def(&i.def).expect("sub");
                json!({"name": sd.name, "kind": sd.kind, "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary)})
            })
            .collect();
        let got = json!({"ok": {"name": def.name, "kind": def.kind, "insts": insts, "report": Value::Object(r.report)}});
        if let Err(e) = same(&c["r"], &got, label) {
            panic!("{e}");
        }
    }
}
