//! The Corner chamfer (kernel.js `cornerTools`, 0.17.0) against the JS: `tests/kernel_corner_oracle.mjs` rebuilt boxes and an L block
//! with kernel.js on the real manifold-3d wasm; the Rust kernel rebuilds the same parts and must agree on each step's status,
//! message, `corners` and `info`, and on the volume, area, bounding box and the named faces:
//! `node tests/kernel_corner_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/kernel_corner_oracle.json`.

mod common;

use cc_part::{js, jv, kernel};
use common::close;
use serde_json::Value;

const DATA: &str = include_str!("data/kernel_corner_oracle.json");

#[test]
fn corner_chamfer_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap_or("");
        let r = kernel::regenerate(&c["part"], None);
        let mut results = serde_json::Map::new();
        for (k, v) in r.results.iter() {
            let mut v = v.clone();
            if let Some(m) = v.as_object_mut() {
                m.shift_remove("lost");
                m.shift_remove("solve");
            }
            results.insert(k.to_string(), v);
        }
        close(&c["results"], &Value::Object(results), &format!("{name} results"), &mut bad);
        let mut faces: Vec<String> =
            jv::arr(r.faces.as_ref()).iter().map(|f| format!("{}|{}", js::str_of(f.get("name")), js::str_of(f.get("type")))).collect();
        faces.sort_by(|a, b| js::cmp16(a, b));
        close(&c["faces"], &Value::Array(faces.into_iter().map(Value::String).collect()), &format!("{name} faces"), &mut bad);
        let want = &c["stats"];
        match (&r.stats, want.is_null()) {
            (Some(s), false) => {
                for k in ["volume", "area", "bodies", "faces"] {
                    close(&want[k], &s[k], &format!("{name} stats.{k}"), &mut bad);
                }
                close(&want["bbox"], &s["bbox"], &format!("{name} stats.bbox"), &mut bad);
            }
            (None, true) => {}
            _ => bad.push(format!("{name}: stats present on one side only")),
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 15, "{} cases", cases.len());
}
