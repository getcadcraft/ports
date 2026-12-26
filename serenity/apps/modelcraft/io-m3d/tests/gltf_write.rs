//! io/gltf-write.js `exportGltf` (the 0.16 writer: lights, cameras, game set) against the JavaScript's own .glb files.
//!
//! The oracle: `tests/data/gltf_write_oracle.json`, written by `node gen-gltf.mjs` (a script that imports
//! `modelcraft-0.16.0/app/io/gltf-write.js` and runs `exportGltf` on models it builds, saved to JSON and loaded again before
//! the export): push/pull components placed several times (mirrored, coloured, hidden, named with markup characters), library
//! materials, colours, image paints of PNG, WebP and JPEG (and one of an image that is not there), soft edges, six kinds of mesh
//! definition (corner uv, second uv set only, both sets with a colour layer, image paint with no uv, colour layer only,
//! plain), a game set (`Rock_LOD0` with levels and collision shapes, some on a hidden tag, a lone level, names that look like
//! levels but are not), points / spots / area / switched-off lamps, perspective, orthographic, straight-down and rolled
//! cameras, and a 300 × 300 grid of 90,601 vertices (wide indices). Each case compares the whole JSON chunk text (the hash
//! and length when it is over 60,000 characters), the binary chunk's (with its header) length and hash, and the report.

use cc_io_m3d::gltf_write::{GltfOpts, export_gltf};
use cc_m3d::Model;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::vec::IDENT;
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/gltf_write_oracle.json");

fn fnv(b: &[u8]) -> f64 {
    let mut h = 2_166_136_261u32;
    for x in b {
        h ^= u32::from(*x);
        h = h.wrapping_mul(16_777_619);
    }
    f64::from(h)
}

fn grid(n: usize) -> Mesh {
    let nv = (n + 1) * (n + 1);
    let mut p = vec![0.0; nv * 3];
    for j in 0..=n {
        for i in 0..=n {
            let k = (j * (n + 1) + i) * 3;
            p[k] = i as f64 * 0.01;
            p[k + 1] = j as f64 * 0.01;
            p[k + 2] = (i as f64 * 0.05).sin() * (j as f64 * 0.07).cos() * 0.3;
        }
    }
    let mut fi = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = (j * (n + 1) + i) as i32;
            fi.extend_from_slice(&[a, a + 1, a + n as i32 + 2, a + n as i32 + 1]);
        }
    }
    let mut m = Mesh::new();
    m.bulk(&p, nv, &vec![4; n * n], &fi).expect("bulk");
    m
}

fn load(o: &Value, key: &str) -> Model {
    let mut m = Model::new();
    m.load(&o["models"][key]["model"], false).expect("load");
    m.set_images(&o["models"][key]["images"]);
    m
}

#[test]
fn export_gltf_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    assert_eq!(o["cases"].as_array().expect("cases").len(), 10);
    for c in o["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        let key = c["key"].as_str().expect("key");
        let model = if key == "big" {
            let mut m = load(&o, "plain");
            let id = m.new_mesh_def(grid(300), Some("Grid"));
            let root = m.root_mut().expect("root");
            cc_m3d::model::place(root, &id, &IDENT);
            m
        } else {
            load(&o, key)
        };
        let op = &c["opts"];
        let opts = GltfOpts {
            lights: op["lights"].as_bool().unwrap_or(true),
            cameras: op["cameras"].as_bool().unwrap_or(true),
            game_set: op["gameSet"].as_bool(),
        };
        let out = export_gltf(&model, &opts).expect("export");
        let b = &out.bytes;
        let jl = u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize;
        let jbytes = &b[20..20 + jl];
        let json = std::str::from_utf8(jbytes).expect("utf8");
        let bin = &b[20 + jl..];
        let ok = &c["r"]["ok"];
        let mut skipped = serde_json::Map::new();
        for (k, n) in &out.report.skipped {
            skipped.insert(k.clone(), json!(n));
        }
        let got = json!({
            "total": b.len(), "declared": u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            "jsonLen": json.encode_utf16().count(), "jsonFnv": fnv(jbytes),
            "json": if ok["json"].is_null() { Value::Null } else { json!(json) },
            "binLen": bin.len(), "binFnv": if bin.is_empty() { 0.0 } else { fnv(bin) }, "fnv": fnv(b),
            "report": {
                "meshes": out.report.meshes, "triangles": out.report.triangles, "materials": out.report.materials, "textures": out.report.textures,
                "lights": out.report.lights, "cameras": out.report.cameras, "skipped": skipped,
            },
        });
        if let Err(e) = same(ok, &got, label) {
            panic!("{e}");
        }
    }
}
