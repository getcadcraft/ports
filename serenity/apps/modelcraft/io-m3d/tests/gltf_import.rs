//! io/gltf-import.js (importGltfScene and the helpers it stands on) against the JavaScript's own results.
//!
//! The oracle: `tests/data/gltf_import_oracle.json`, written by `node gen-gltf.mjs`: a script that builds 14 small glTF
//! documents (a quad with a degenerate triangle, a cube placed twice under a node hierarchy, textured materials with
//! KHR_texture_transform and a second UV set, triangle strips and fans, points and lines, a skin, morph targets, lights,
//! cameras, EXT_mesh_gpu_instancing, nameless and control-character names), reads each with `io/gltf-read.js`, imports it
//! with `io/gltf-import.js` into a `Model` (`i18n.js` initialised with `lang/en.json`) and writes the report, the
//! nesting of the group with every matrix and mesh summary, the lamps, the scenes and the maps.

mod common;

use cc_io_m3d::gltf_import::import_gltf_scene;
use cc_io_m3d::gltf_read::{Opts, read_gltf};
use cc_m3d::Model;
use cc_m3d::file::light_value;
use common::{mesh_summary, same, unhex};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/gltf_import_oracle.json");

fn insts(model: &Model, def: &str, depth: usize) -> Value {
    let d = model.def(def).expect("def");
    let mut out = Vec::new();
    for (_, i) in d.insts.iter() {
        let sd = model.def(&i.def).expect("sub");
        out.push(json!({"name": i.name, "m": i.m, "def": {"name": sd.name, "kind": sd.kind,
            "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary),
            "insts": if depth < 8 { insts(model, &i.def, depth + 1) } else { json!([]) }}}));
    }
    Value::Array(out)
}

#[test]
fn import_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() >= 14);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().expect("name");
        let b = unhex(c["hex"].as_str().expect("hex"));
        let scene = read_gltf(&b, &Opts::default()).expect("read");
        let mut model = Model::new();
        let imp_name = if name.len() % 2 == 1 { format!("imp {name}") } else { String::new() };
        let r = import_gltf_scene(&mut model, &scene, &imp_name).expect("import");
        let top = model.def(&r.def).expect("top");
        let lights: Vec<Value> = model.lights.iter().map(|(_, l)| light_value(l)).collect();
        let scenes: Vec<Value> = model
            .scenes
            .iter()
            .map(|s| json!({"name": s.name, "cam": {"eye": s.eye, "target": s.target, "fov": s.fov, "persp": s.persp, "height": s.height}}))
            .collect();
        let mut maps = Vec::new();
        for (id, m) in &r.maps {
            maps.push(json!({"name": model.def(id).expect("d").name, "maps": m}));
        }
        let got = json!({"ok": {"report": r.report, "top": {"name": top.name, "insts": insts(&model, &r.def, 0)}, "lights": lights, "scenes": scenes, "maps": maps}});
        // the JavaScript's cleanScene also writes a style: compare the camera only
        let mut want = c["res"].clone();
        if let Some(a) = want["ok"]["scenes"].as_array_mut() {
            for s in a.iter_mut() {
                if let Some(cam) = s["cam"].as_object_mut() {
                    cam.retain(|k, _| ["eye", "target", "fov", "persp", "height"].contains(&k.as_str()));
                }
            }
        }
        if let Err(e) = same(&want, &got, &format!("case {n} {name}")) {
            panic!("{e}");
        }
    }
}
