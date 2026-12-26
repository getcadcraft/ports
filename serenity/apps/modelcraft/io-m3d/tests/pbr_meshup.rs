//! io/pbr.js (gltfToOpenPBR, openPBRToGltf, fbxToOpenPBR) and io/mesh-up.js against the JavaScript's own results.
//!
//! The oracle: `tests/data/pbr_oracle.json`, written by `node gen-pbr.mjs`: a script that imports `io/gltf-read.js`,
//! `io/pbr.js` and `io/mesh-up.js` from `modelcraft-0.16.0/app`, reads 20 small glTF documents (their bytes are in the
//! file, hex) and maps each material, maps 40 OpenPBR parameter sets back to glTF, 24 FBX Properties70 sets (with
//! hostile values: strings, short arrays, nulls), and tabulates upFor / toY / follows / cleanUp.

mod common;

use cc_io_m3d::gltf_read::{Opts, TexRef, read_gltf};
use cc_io_m3d::meshup::{clean_up, follows, to_y, up_for};
use cc_io_m3d::pbr::{fbx_to_open_pbr, gltf_to_open_pbr, open_pbr_to_gltf};
use common::{same, unhex, wrap};
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/pbr_oracle.json");

fn tex_json(t: &TexRef) -> Value {
    let mut m = Map::new();
    m.insert("texture".into(), json!(t.texture));
    m.insert("texCoord".into(), json!(t.tex_coord));
    m.insert(
        "transform".into(),
        t.transform.as_ref().map_or(Value::Null, |x| json!({"offset": x.offset, "rotation": x.rotation, "scale": x.scale})),
    );
    if let Some(s) = t.scale {
        m.insert("scale".into(), json!(s));
    }
    if let Some(s) = t.strength {
        m.insert("strength".into(), json!(s));
    }
    Value::Object(m)
}

#[test]
fn gltf_to_openpbr() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["gltf"].as_array().expect("gltf");
    assert!(cases.len() >= 20);
    for (i, c) in cases.iter().enumerate() {
        let b = unhex(c["doc"].as_str().expect("doc"));
        let got = read_gltf(&b, &Opts::default()).map_err(|e| e.message).and_then(|s| {
            let m = s.materials.first().ok_or("no material".to_string())?;
            let r = gltf_to_open_pbr(m);
            let tex: Map<String, Value> = r.textures.iter().map(|(k, t)| ((*k).to_string(), tex_json(t))).collect();
            Ok(json!({"params": r.params, "textures": tex}))
        });
        if let Err(e) = same(&c["r"], &wrap(got), &format!("gltf[{i}]")) {
            panic!("{e}");
        }
    }
}

#[test]
fn openpbr_to_gltf() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["open"].as_array().expect("open");
    assert!(cases.len() >= 40);
    for (i, c) in cases.iter().enumerate() {
        let p = c["p"].as_object().expect("p");
        let r = open_pbr_to_gltf(p);
        let got = json!({"material": r.material, "extensionsUsed": r.extensions_used});
        // the order of the keys is the JavaScript's: compare it too
        let want_keys: Vec<&String> = c["r"]["ok"]["material"].as_object().expect("m").keys().collect();
        let got_keys: Vec<&String> = r.material.keys().collect();
        assert_eq!(want_keys, got_keys, "open[{i}] key order");
        if let Err(e) = same(&c["r"], &json!({"ok": got}), &format!("open[{i}]")) {
            panic!("{e}");
        }
    }
}

#[test]
fn fbx_to_openpbr() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["fbx"].as_array().expect("fbx");
    assert!(cases.len() >= 20);
    for (i, c) in cases.iter().enumerate() {
        let p = c["p"].as_object().expect("p");
        let r = fbx_to_open_pbr(p);
        let want_keys: Vec<&String> = c["r"]["ok"]["params"].as_object().expect("m").keys().collect();
        let got_keys: Vec<&String> = r.keys().collect();
        assert_eq!(want_keys, got_keys, "fbx[{i}] key order");
        if let Err(e) = same(&c["r"], &json!({"ok": {"params": r}}), &format!("fbx[{i}]")) {
            panic!("{e}");
        }
    }
}

#[test]
fn mesh_up() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["up"].as_array().expect("up") {
        let kind = c["kind"].as_str().expect("kind");
        let ch = c["ch"].as_str().unwrap_or("undefined");
        assert_eq!(c["upFor"].as_str(), Some(up_for(kind, ch)), "{kind} {ch}");
        assert_eq!(c["toY"].as_bool(), Some(to_y(kind, ch)), "{kind} {ch}");
        assert_eq!(c["follows"].as_bool(), Some(follows(kind)), "{kind}");
    }
    for p in o["cleanUp"].as_array().expect("cleanUp") {
        assert_eq!(p[1].as_str(), Some(clean_up(p[0].as_str().expect("v"))));
    }
}
