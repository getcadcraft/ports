//! io/obj.js `exportObj` / `exportObjFile` / `brushedOf` and mesh/paint-export.js `brushedTriangles` against the JavaScript's own
//! results.
//!
//! The oracle: `tests/data/obj_export_oracle.json`, written by `node gen-obj.mjs` (a script that imports a copy of
//! `modelcraft-0.16.0/app/io/obj.js` with `export { brushedOf }` added, and `mesh/paint-export.js`): push/pull components placed
//! several times (coloured, mirrored, hidden, inside groups, library materials, PNG / WebP image paints), mesh definitions (plain,
//! with uv, image paint with no uv, brushed colour layers that make faces split, a placement colour over them, stand-in face
//! paints, a palette of 36 colours that is brought down to 16, a mirrored placement sharing one brushed set), a model with no paint
//! at all (no .mtl), an empty model, odd base names, the Up axis choice; and seven meshes for `brushedTriangles` (white corners,
//! corners never written, the 0.999 limit, a base colour that is not a colour, stand-in faces).

use cc_io_m3d::obj_export::{brushed_of, brushed_triangles, export_obj_up};
use cc_m3d::Model;
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/obj_export_oracle.json");

fn load(o: &Value, key: &str) -> Model {
    let mut m = Model::new();
    m.load(&o["models"][key]["model"], false).expect("load");
    m.set_images(&o["models"][key]["images"]);
    m
}

fn fnv16(s: &str) -> f64 {
    let mut h = 2_166_136_261u32;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(16_777_619);
    }
    f64::from(h)
}

fn fnv_bytes(b: &[u8]) -> f64 {
    let mut h = 2_166_136_261u32;
    for x in b {
        h ^= u32::from(*x);
        h = h.wrapping_mul(16_777_619);
    }
    f64::from(h)
}

#[test]
fn export_obj_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    assert_eq!(o["cases"].as_array().expect("cases").len(), 8);
    for c in o["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        let model = load(&o, c["key"].as_str().expect("key"));
        let base = c["opts"]["base"].as_str().unwrap_or("model");
        let up = c["opts"]["up"].as_str().unwrap_or("auto");
        let x = export_obj_up(&model, base, up).expect("export");
        let ok = &c["r"]["ok"];
        let got = json!({
            "objLen": x.obj.encode_utf16().count(), "objFnv": fnv16(&x.obj),
            "obj": if ok["obj"].is_null() { Value::Null } else { json!(x.obj) },
            "mtl": x.mtl, "mtlName": x.mtl_name,
            "images": x.images.iter().map(|(n, b)| json!({"name": n, "len": b.len(), "fnv": fnv_bytes(b)})).collect::<Vec<_>>(),
            "report": {"objects": x.report.objects, "faces": x.report.faces, "textures": x.report.textures, "brushed": x.report.brushed},
        });
        if let Err(e) = same(ok, &got, label) {
            panic!("{e}");
        }
    }
}

#[test]
fn brushed_of_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for (key, want) in o["brushedOf"].as_object().expect("brushedOf") {
        let model = load(&o, key);
        // the key of the JavaScript starts with the mesh's own number; what follows its colon is the placement colour
        let got: Vec<Value> = brushed_of(&model)
            .iter()
            .map(|(k, b)| json!({"key": k.split_once(':').map_or("", |x| x.1), "n": b.t.n, "hex": b.hex}))
            .collect();
        let want: Vec<Value> = want
            .as_array()
            .expect("list")
            .iter()
            .map(|w| json!({"key": w["key"].as_str().and_then(|k| k.split_once(':')).map_or("", |x| x.1), "n": w["n"], "hex": w["hex"]}))
            .collect();
        if let Err(e) = same(&Value::Array(want), &Value::Array(got), key) {
            panic!("{e}");
        }
    }
}

#[test]
fn brushed_triangles_match() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let model = load(&o, "bt");
    let cases = o["brushedTriangles"].as_array().expect("bt");
    assert_eq!(cases.len(), 7);
    for c in cases {
        let label = c["label"].as_str().expect("label");
        let def = model.defs.values().find(|d| d.name == label).expect("def");
        let mesh = def.mesh.as_ref().expect("mesh");
        let base = |f: i32| -> Option<String> {
            match label {
                "brush with base" => match f {
                    0 => Some("#808080".into()),
                    1 => Some("bad".into()),
                    _ => None,
                },
                "brush base white" => Some("#ffffff".into()),
                _ => None,
            }
        };
        let got = brushed_triangles(mesh, &base)
            .map_or(Value::Null, |b| json!({"n": b.t.n, "tri": b.t.tri[..b.t.n * 3], "face": b.t.face[..b.t.n], "hex": b.hex}));
        if let Err(e) = same(&c["r"], &got, label) {
            panic!("{e}");
        }
    }
}
