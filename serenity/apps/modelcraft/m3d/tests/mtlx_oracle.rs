//! shading/mtlx.js (0.17.0) against the JS under node. Oracle data: tests/data/mtlx_oracle.json, made with
//! `JSAPP=<ModelCraft 0.17.0 app folder> node mtlx_oracle.mjs > mtlx_oracle.json` (the script reads eight MaterialX documents with
//! `readMaterialX` (a resolver that fails for file names with "missing"), parses 20 XML strings with `parseXmlLite`, runs `ident`,
//! and writes three baked materials (layers from a formula, a height field) in both flavours with `writeMaterialX`; the PNG files
//! are compared by name, length and an Adler-style checksum). Every expected value is what the JS returned.

use cc_m3d::js;
use cc_m3d::jsmath::fd_sin;
use cc_m3d::mtlx::{MtlxBake, XmlEl, ident, parse_xml_lite, read_material_x, write_material_x};
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/mtlx_oracle.json")).unwrap_or(Value::Null)
}
fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn deq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            assert!(close(a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN)), "{at}: {got} vs {want}")
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {got} vs {want}");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                deq(x, y, &format!("{at}/{i}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let (mut ka, mut kb): (Vec<&String>, Vec<&String>) = (a.keys().collect(), b.keys().collect());
            ka.sort();
            kb.sort();
            assert_eq!(ka, kb, "{at}: keys");
            for k in kb {
                deq(&a[k], &b[k], &format!("{at}/{k}"));
            }
        }
        (a, b) => assert_eq!(a, b, "{at}"),
    }
}
/// The 0.17 output node has `stretch_x/y/z` and `stretch_link` parameters (MW.1585) that `shading_nodes.rs` (0.16 node set,
/// pinned by the older tests/shading_graph.rs oracle) does not have yet: the expected graph is compared without them.
fn without_stretch(mut g: Value) -> Value {
    if let Some(nodes) = g.get_mut("nodes").and_then(Value::as_array_mut) {
        for n in nodes {
            if let Some(p) = n.get_mut("params").and_then(Value::as_object_mut) {
                for k in ["stretch_x", "stretch_y", "stretch_z", "stretch_link"] {
                    p.remove(k);
                }
            }
        }
    }
    g
}
fn tree(e: &XmlEl) -> Value {
    let attrs: Map<String, Value> = e.attrs.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({"name": e.name, "attrs": attrs, "children": e.children.iter().map(tree).collect::<Vec<_>>()})
}

/// the eight documents, extracted from the oracle script's text: they are in the JSON as results only, so they are repeated here
fn docs() -> Vec<(&'static str, String)> {
    let src = include_str!("data/mtlx_docs.json");
    let v: Value = serde_json::from_str(src).unwrap_or(Value::Null);
    v.as_object()
        .map(|o| ["std", "pbr", "gltf", "disp", "math", "attrs"].iter().map(|k| (*k, o[*k].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
}

#[test]
fn reader_agrees_with_the_js() {
    let o = oracle();
    for (k, text) in docs() {
        let mut resolve = |file: &str, info: &cc_m3d::mtlx::FileInfo| -> Option<String> {
            if file.contains("missing") { None } else { Some(format!("pic:{file}|{}|{}", info.ty.unwrap_or("undefined"), info.colorspace)) }
        };
        let want = &o["read"][k];
        match read_material_x(&text, &mut resolve) {
            Ok(r) => {
                assert!(want["error"].is_null(), "{k}: JS threw {}", want["error"]);
                let ms = want["materials"].as_array().cloned().unwrap_or_default();
                assert_eq!(r.materials.len(), ms.len(), "{k}: materials");
                for (i, (m, w)) in r.materials.iter().zip(ms.iter()).enumerate() {
                    assert_eq!(m.name.as_deref(), w["name"].as_str(), "{k}/{i}: name");
                    assert_eq!(json!(m.notes), w["notes"], "{k}/{i}: notes");
                    deq(&m.graph, &without_stretch(w["graph"].clone()), &format!("{k}/{i}"));
                }
                assert_eq!(json!(r.notes), want["notes"], "{k}: notes");
            }
            Err(e) => assert_eq!(e.message, want["error"].as_str().unwrap_or(""), "{k}"),
        }
    }
}

#[test]
fn xml_reader_agrees_with_the_js() {
    let o = oracle();
    let xml = o["xml"].as_object().cloned().unwrap_or_default();
    let mut n = 0;
    for (text, want) in &xml {
        if text == "max3" {
            let r = parse_xml_lite("<materialx><a/><b/><c/></materialx>", 3);
            assert_eq!(r.is_err(), want.is_object(), "max3");
            assert_eq!(r.err().map(|e| e.message), want["error"].as_str().map(str::to_string));
            continue;
        }
        n += 1;
        match parse_xml_lite(text, 200000) {
            Ok(e) => deq(&tree(&e), want, text),
            Err(e) => {
                assert_eq!(json!(e.message), want["error"], "{text}");
                assert_eq!(want["code"], "bad_xml");
            }
        }
    }
    assert_eq!(n, 19);
}

#[test]
fn ident_agrees_with_the_js() {
    let o = oracle();
    for (k, want) in o["ident"].as_object().cloned().unwrap_or_default() {
        // the JS also took undefined, null and 0 (all "M"); a Rust string argument is always a string
        if matches!(k.as_str(), "undefined" | "null" | "0") {
            assert_eq!(ident(""), "M");
            continue;
        }
        assert_eq!(json!(ident(&k)), want, "ident({k:?})");
    }
}

fn lay(a: usize, b: usize) -> Vec<u8> {
    (0..512 * 512 * 4).map(|i| ((i * a + (i >> 9) * b + 3) & 255) as u8).collect()
}
fn hh(side: usize) -> Vec<f64> {
    (0..side * side).map(|i| f64::from((fd_sin(i as f64 * 0.37) * 2.0 + (i % 7) as f64 * 0.25) as f32)).collect()
}
fn pbr(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}
fn bake(f: impl FnOnce(&mut MtlxBake)) -> MtlxBake {
    let mut b =
        MtlxBake { size: [1.0, 1.0], flags_rough: true, flags_metal: true, flags_opacity: true, flags_normal: true, ..Default::default() };
    f(&mut b);
    b
}
fn sum(u: &[u8]) -> u32 {
    let (mut a, mut b) = (0u64, 0u64);
    for x in u {
        a = (a + u64::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    (b * 65536 + a) as u32
}

#[test]
fn writer_agrees_with_the_js() {
    let o = oracle();
    for (flavor, standard) in [("open_pbr", false), ("standard_surface", true)] {
        let mut list = vec![
            (
                "Wood 1".to_string(),
                bake(|b| {
                    b.size = [0.5, 2.0];
                    b.stretch = Some([2.0, 1.0, 1.0]);
                    b.base = Some(lay(7, 3));
                    b.data = Some(lay(11, 5));
                    b.emit = Some(lay(13, 1));
                    b.linked = vec!["base_color".into()];
                    b.height = Some(hh(64));
                    b.displacement_scale = 0.5;
                    b.normal_strength = Some(0.7);
                    b.pbr = pbr(json!({"base_weight": 1, "base_color": [0.5, 0.25, 0.1], "specular_roughness": 0.4, "specular_ior": 1.5,
                        "emission_luminance": 3, "emission_color": [0.2, -0.1, 0.3], "thin_film_thickness": 0.5, "geometry_opacity": 1,
                        "geometry_thin_walled": true}));
                }),
            ),
            (
                "Wood 1".to_string(),
                bake(|b| {
                    b.mapping = 1.0;
                    b.flags_rough = false;
                    b.pbr = pbr(json!({"base_metalness": 0.5, "coat_weight": 0.25, "fuzz_color": [1, 1, 1]}));
                }),
            ),
            (
                "3 x".to_string(),
                bake(|b| {
                    b.size = [3.0, 3.0];
                    b.base = Some(lay(5, 5));
                    b.linked = vec!["base_color".into()];
                    b.pbr = pbr(json!({"subsurface_radius": [1, 2, 3], "emission_luminance": 2, "thin_film_thickness": 0.2}));
                    b.height = Some(hh(16));
                    b.displacement_scale = 1.0;
                }),
            ),
        ];
        let w = &o["write"][flavor];
        let r = write_material_x(&mut list, standard);
        assert_eq!(json!(r.xml), w["xml"], "{flavor}: xml");
        assert_eq!(json!(r.notes), w["notes"], "{flavor}: notes");
        let files = w["files"].as_array().cloned().unwrap_or_default();
        assert_eq!(r.files.len(), files.len(), "{flavor}: file count");
        for ((name, data), f) in r.files.iter().zip(files.iter()) {
            assert_eq!(json!(name), f[0], "{flavor}: file name");
            assert_eq!(json!(data.len()), f[1], "{flavor}: {name} length");
            assert_eq!(json!(sum(data)), f[2], "{flavor}: {name} checksum");
        }
        let dr = w["dispRange"].as_array().cloned().unwrap_or_default();
        for (i, (_, b)) in list.iter().enumerate() {
            if dr[i].is_null() {
                continue;
            }
            assert!(close(b.disp_range[0], dr[i][0].as_f64().unwrap_or(f64::NAN)), "{flavor}: dispRange lo");
            assert!(close(b.disp_range[1], dr[i][1].as_f64().unwrap_or(f64::NAN)), "{flavor}: dispRange span");
        }
    }
    assert!(js::truthy(1.0));
}
