//! boundarycut_faces.rs (boundarycut-faces.js, 0.17.0) against the JavaScript: `tests/data/boundarycut_faces_oracle.json` came from
//! `boundarycut_faces_oracle.mjs` (`node boundarycut_faces_oracle.mjs <0.17.0 app dir> > data/boundarycut_faces_oracle.json`).

use cc_cad_geom::boundarycut::V3;
use cc_cad_geom::boundarycut_faces::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{what}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            let ks: Vec<&String> = x.keys().chain(y.keys()).collect();
            for k in ks {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what} length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        (Value::Null, Value::String(y)) if y == "NaN" => {}
        _ => assert_eq!(a, b, "{what}"),
    }
}
fn p3(v: &Value) -> V3 {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn face_of(v: &Value) -> Face {
    Face {
        loops: v["loops"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(p3).collect()).collect(),
        color: v.get("color").cloned(),
    }
}
fn face_json(f: &Face) -> Value {
    let mut o = json!({ "loops": f.loops });
    if let Some(c) = &f.color {
        o["color"] = c.clone();
    }
    o
}
fn cut_json(c: &Cut) -> Value {
    json!({ "faces": c.faces.iter().map(face_json).collect::<Vec<_>>(), "clipped": c.clipped, "removed": c.removed })
}

#[test]
fn boundarycut_faces_match() {
    let w: Value = serde_json::from_str(include_str!("data/boundarycut_faces_oracle.json")).unwrap();
    let faces = w["faces"].as_object().unwrap();
    let rings = w["rings"].as_object().unwrap();
    let dirs = w["dirs"].as_object().unwrap();
    let mut n = 0;
    for c in w["cases"].as_array().unwrap() {
        let kind = c["kind"].as_str().unwrap();
        let what = format!("{kind} {}", c.to_string().chars().take(80).collect::<String>());
        match kind {
            "tri" => {
                let f = face_of(&faces[c["face"].as_str().unwrap()]);
                same(&json!(face_triangles(&f)), &c["r"], &what);
            }
            "cut" | "cut1" => {
                let ring: Vec<V3> = rings[c["ring"].as_str().unwrap()].as_array().unwrap().iter().map(p3).collect();
                let d = p3(&dirs[c["d"].as_str().unwrap()]);
                let fs: Vec<Face> =
                    if kind == "cut" { faces.values().map(face_of).collect() } else { vec![face_of(&faces[c["face"].as_str().unwrap()])] };
                same(&cut_json(&cut_faces(&fs, &ring, d, c["keep"].as_str().unwrap())), &c["r"], &what);
            }
            "mesh" => {
                let got: Vec<Value> =
                    mesh_item_faces(&w["items"][c["item"].as_str().unwrap()], c["k"].as_f64().unwrap()).iter().map(face_json).collect();
                same(&json!(got), &c["r"], &what);
            }
            _ => {
                let bodies: Vec<TessBody> = w["bodies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| TessBody {
                        positions: b["positions"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect(),
                        triangles: b["triangles"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect(),
                    })
                    .collect();
                same(&json!(acis_triangles(&bodies, c["k"].as_f64().unwrap())), &c["r"], &what);
            }
        }
        n += 1;
    }
    assert!(n > 400);
}
