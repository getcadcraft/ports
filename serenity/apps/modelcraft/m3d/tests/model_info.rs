//! JS-oracle tests for `cc_m3d::model_info` (model-info.js at modelcraft-v0.16.0, Node): `cleanInfo` on 24 values
//! (control characters, CR and CRLF, limits of 200 and 4000 characters, non-ASCII spaces, emoji), `cleanFormat` on 29,
//! `modelStats` on a model of 25 components, two groups and placements through seven `extra` objects, `saveVersion` and
//! `componentList` (names with case, digits, spaces and punctuation; the Rust order is ICU's for ASCII names only).
//! Oracle: `node info.mjs > data/model_info_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::model::place;
use cc_m3d::model_info::*;
use cc_m3d::vec::{IDENT, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/model_info_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn info_and_format() {
    let o = oracle(ORACLE);
    for r in list(&o["info"]) {
        same(&clean_info(&r[0]).unwrap_or(Value::Null), &r[1], &format!("cleanInfo {}", r[0]));
    }
    for r in list(&o["format"]) {
        same(&clean_format(&r[0]).unwrap_or(Value::Null), &r[1], &format!("cleanFormat {}", r[0]));
    }
}

fn model() -> Model {
    let mut m = Model::new();
    m.change("s", |m| {
        let g1 = build_shape(m, "box", "g1")?;
        let g2 = build_shape(m, "sphere", "g2")?;
        let names = [
            "b", "B", "a", "A", "a b", "a-b", "a_b", "a1", "a10", "a2", "Z", "z", "10", "2", "ab", "aB", "Ab", "a.b", "a,b", "a b c",
            "(x)", "[x]", "$", "#1", "1a",
        ];
        let mut comps = Vec::new();
        for (i, n) in names.iter().enumerate() {
            let c = m.new_def("component", Some(n));
            place(m.def_mut(&c).ok_or(cc_m3d::Error::Type)?, &g1, &translation([i as f64, 0.0, 0.0]));
            comps.push(c);
        }
        place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &g2, &IDENT);
        for (i, c) in comps.iter().enumerate() {
            for k in 0..(i % 4) {
                place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, c, &translation([i as f64, k as f64, 0.0]));
            }
        }
        m.add_tag("t1");
        m.add_tag("t2");
        m.add_section([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], "s1");
        m.add_section([0.0, 0.0, 2.0], [1.0, 0.0, 0.0], "s2");
        Ok(())
    })
    .expect("model");
    m
}

#[test]
fn stats_list_version() {
    let o = oracle(ORACLE);
    let m = model();
    for r in list(&o["stats"]) {
        let (mat, img) = (r[0]["materials"].as_f64(), if r[0]["images"].is_null() { None } else { r[0]["images"].as_f64() });
        let mat = if r[0].get("materials").is_some_and(|v| v.is_null()) { Some(f64::NAN) } else { mat };
        let s = model_stats(&m, mat, img);
        let got = json!({"faces": s.faces, "edges": s.edges, "curves": s.curves, "meshes": s.meshes, "meshFaces": s.mesh_faces, "groups": s.groups,
            "components": s.components, "placements": s.placements, "unused": s.unused, "dims": s.dims, "guides": s.guides, "lights": s.lights,
            "sections": s.sections, "scenes": s.scenes, "tags": s.tags, "storeys": s.storeys, "materials": s.materials, "images": s.images});
        same(&got, &r[1], &format!("modelStats {}", r[0]));
    }
    let got: Vec<Value> = component_list(&m).iter().map(|c| json!({"id": c.id, "name": c.name, "n": c.n})).collect();
    same(&Value::Array(got), &o["list"], "componentList");
    same(&json!([save_version(&m), save_version(&Model::new())]), &o["version"], "saveVersion");
}
