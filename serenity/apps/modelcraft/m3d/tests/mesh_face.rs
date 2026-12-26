//! JS-oracle tests for `firstmodel::mesh_shells` and `frame_face::mesh_face_axes` (firstmodel.js, frame-face.js at
//! modelcraft-v0.16.0, Node) on meshes made with `Mesh.fromLists`: a box, an inside-out box (negative volume), two
//! boxes, an open box, a box with a loose square, tilted / bent / L-shaped / sliver / huge faces, and face numbers
//! that are out of range, negative, fractional or NaN. Oracle: `node ms.mjs > data/mesh_face_oracle.json`.

mod m4common;
use cc_m3d::firstmodel::mesh_shells;
use cc_m3d::frame_face::mesh_face_axes;
use cc_m3d::mesh_ws::Mesh;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/mesh_face_oracle.json");

#[test]
fn shells_and_axes() {
    let o = oracle(ORACLE);
    for (name, c) in o.as_object().expect("object") {
        let pts: Vec<[f64; 3]> = c["p"]
            .as_array()
            .expect("p")
            .iter()
            .map(|q| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0), q[2].as_f64().unwrap_or(0.0)])
            .collect();
        let faces: Vec<Vec<i32>> = c["f"]
            .as_array()
            .expect("f")
            .iter()
            .map(|f| f.as_array().expect("face").iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect())
            .collect();
        let m = Mesh::from_lists(&pts, &faces).expect("mesh");
        let shells: Vec<Value> =
            mesh_shells(&m).iter().map(|s| json!({"faces": s.faces, "closed": s.closed, "volume": s.volume})).collect();
        same(&Value::Array(shells), &c["shells"], &format!("{name} meshShells"));
        for a in c["axes"].as_array().expect("axes") {
            let f = a[0].as_f64().unwrap_or(f64::NAN);
            let got = match mesh_face_axes(&m, f) {
                Ok(x) => json!({"x": x.x, "y": x.y, "z": x.z}),
                Err(e) => json!({"err": e.0}),
            };
            same(&got, &a[1], &format!("{name} meshFaceAxes {}", a[0]));
        }
    }
}
