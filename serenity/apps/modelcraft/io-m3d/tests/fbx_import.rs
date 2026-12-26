//! io/fbx-import.js (readFbxScene, importFbx and the helpers it stands on: props70, geometricMatrix, addCamera, the
//! layer readers, skins, materials, lights) against the JavaScript's own results.
//!
//! The oracle: `tests/data/fbx_import_oracle.json`, written by `node gen-fbxi.mjs > fbx_import_oracle.json`: a script
//! that writes 25 FBX files (ASCII ones by hand: a cube of quads with normals, two UV sets, vertex colours and materials
//! by polygon; Z-up and flipped and contradictory axes with a unit; small faces and an open polygon; indices out of range
//! and fractional; a Properties70 template over a hierarchy with pivots, pre / post rotation, every rotation order and a
//! geometric transform, one geometry shared by three models; embedded, resolved, TGA and missing textures with normal /
//! occlusion maps on a second UV set; four light and three camera kinds; a skin with six clusters, a bad cluster and a
//! fractional index; duplicate and unknown ids; short, indexed and all-same layers; odd material indices; and three
//! binary files writeFbx made), reads each with `io/fbx-parse.js` and `io/fbx-import.js` (`i18n.js` initialised with
//! `lang/en.json`) into a `Model` and writes the scene's objects, the report, the nesting of the group with every matrix
//! and mesh summary, the lamps, the scenes, the pictures and the maps.

mod common;

use cc_io_m3d::fbx_import::{FbxImportError, import_fbx, read_fbx_scene};
use cc_io_m3d::fbx_parse::parse_fbx;
use cc_m3d::Model;
use cc_m3d::file::light_value;
use common::{mesh_summary, same, unhex};
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/fbx_import_oracle.json");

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
    assert!(cases.len() == 25);
    let mut imported = 0;
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().expect("name");
        let tag = format!("case {n} {name}");
        let bytes = unhex(c["hex"].as_str().expect("hex"));
        let resolve_map: std::collections::HashMap<String, Vec<u8>> =
            c["resolve"].as_object().expect("resolve").iter().map(|(k, v)| (k.clone(), unhex(v.as_str().expect("h")))).collect();
        let mut asked: Vec<String> = Vec::new();
        let mut resolve = |f: &str| -> Option<Vec<u8>> {
            asked.push(f.to_string());
            resolve_map.get(f).cloned()
        };
        let tree = match parse_fbx(&bytes) {
            Ok(t) => t,
            Err(e) => {
                assert_eq!(c["readErr"].as_str(), Some(e.message.as_str()), "{tag}");
                continue;
            }
        };
        let scene = match read_fbx_scene(tree, Some(&mut resolve)) {
            Ok(s) => s,
            Err(e) => {
                assert_eq!(c["readErr"].as_str(), Some(e.message.as_str()), "{tag}");
                continue;
            }
        };
        assert!(c["readErr"].is_null(), "{tag}: the JavaScript refused it");
        assert_eq!(c["resolved"], json!(asked), "{tag}: files asked for");
        let s = &scene.settings;
        let mut notes = Map::new();
        for (k, v) in &scene.notes {
            notes.insert(k.clone(), json!(v));
        }
        let objs: Vec<Value> = scene
            .objects
            .iter()
            .map(|ob| {
                let mut keys: Vec<&String> = ob.props.keys().collect();
                keys.sort();
                let mut v = json!({"id": ob.id, "type": ob.ty, "name": ob.name,
                    "children": ob.children.iter().map(|i| scene.objects[*i].id.clone()).collect::<Vec<_>>(),
                    "links": ob.links.iter().map(|(i, p)| json!([scene.objects[*i].id, p])).collect::<Vec<_>>(),
                    "props": keys, "image": ob.image.as_ref().map_or(Value::Null, |im| json!({"name": im.name, "mime": im.mime, "len": im.bytes.len()}))});
                if ob.ty != "Root" {
                    v["sub"] = json!(ob.sub); // the JavaScript's root object has none
                }
                v
            })
            .collect();
        let got_scene = json!({"version": scene.version, "binary": scene.binary,
            "settings": {"up": s.up, "upSign": s.up_sign, "front": s.front, "frontSign": s.front_sign, "coord": s.coord, "coordSign": s.coord_sign, "unit": s.unit},
            "notes": notes, "objects": objs});
        if let Err(e) = same(&c["scene"], &got_scene, &format!("{tag} scene")) {
            panic!("{e}");
        }
        let imp_name = if name.len() % 3 == 0 { String::new() } else { format!("imp::{name}") };
        let mut model = Model::new();
        let got = match import_fbx(&mut model, &scene, &imp_name) {
            Ok(r) => {
                imported += 1;
                let top = model.def(&r.def).expect("top");
                let lights: Vec<Value> = model.lights.iter().map(|(_, l)| light_value(l)).collect();
                let scenes: Vec<Value> = model
                    .scenes
                    .iter()
                    .map(|s| json!({"name": s.name, "cam": {"eye": s.eye, "target": s.target, "fov": s.fov, "persp": s.persp, "height": s.height}}))
                    .collect();
                let maps: Vec<Value> = r.maps.iter().map(|(id, m)| json!({"name": model.def(id).expect("d").name, "maps": m})).collect();
                let images: Vec<Value> = model
                    .images
                    .iter()
                    .map(|(id, im)| json!({"id": id, "name": im.name, "mime": im.mime, "avg": im.avg, "len": im.data.len()}))
                    .collect();
                json!({"ok": {"report": r.report, "top": {"name": top.name, "insts": insts(&model, &r.def, 0)}, "lights": lights, "scenes": scenes, "maps": maps, "images": images}})
            }
            Err(FbxImportError::Fbx(e)) => json!({"err": e.message}),
            Err(FbxImportError::Model(cc_m3d::Error::Type)) => json!({"err": "Cannot read properties of undefined (reading 'push')"}),
            Err(FbxImportError::Model(e)) => json!({"err": e.to_string()}),
        };
        // the JavaScript's cleanScene also writes a style: compare the camera only
        let mut want = c["res"].clone();
        if let Some(a) = want.get_mut("ok").and_then(|o| o.get_mut("scenes")).and_then(Value::as_array_mut) {
            for s in a.iter_mut() {
                if let Some(cam) = s["cam"].as_object_mut() {
                    cam.retain(|k, _| ["eye", "target", "fov", "persp", "height"].contains(&k.as_str()));
                }
            }
        }
        if let Err(e) = same(&want, &got, &tag) {
            panic!("{e}");
        }
    }
    assert!(imported >= 20, "{imported} imported");
}
