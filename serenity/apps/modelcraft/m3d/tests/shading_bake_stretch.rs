//! shading/bake.js (0.17.0) `bakeMaterial(...).stretch` (MW.1585). Oracle data: tests/data/bake_stretch_oracle.json, made with
//! `node tests/oracle_js/bake_stretch_oracle.mjs <ModelCraft 0.17.0 app folder> > tests/data/bake_stretch_oracle.json`. The
//! stretch of a raw graph (a missing or non-number value is NaN here, undefined or a text there) and of the cleaned graph.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_m3d::shading_bake::bake_material;
use cc_m3d::shading_graph::clean_graph;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}

#[test]
fn stretch_agrees_with_the_js() {
    let o: Value = serde_json::from_str(include_str!("data/bake_stretch_oracle.json")).unwrap();
    let mut seen = 0;
    for (name, c) in o.as_object().unwrap() {
        let raw = bake_material(&c["graph"], 4, None).unwrap_or_else(|e| panic!("{name}: raw bake {e}"));
        for (i, want) in c["raw"].as_array().unwrap().iter().enumerate() {
            match want {
                // undefined in the JS
                Value::Null => assert!(raw.stretch[i].is_nan(), "{name}: raw[{i}] is {}", raw.stretch[i]),
                // a text or a boolean the file carried: not a number here
                Value::String(_) | Value::Bool(_) => assert!(raw.stretch[i].is_nan(), "{name}: raw[{i}]"),
                x => assert!(close(raw.stretch[i], x.as_f64().unwrap()), "{name}: raw[{i}] {} vs {x}", raw.stretch[i]),
            }
        }
        let cleaned = clean_graph(Some(&c["graph"])).graph;
        let b = bake_material(&cleaned, 4, None).unwrap_or_else(|e| panic!("{name}: cleaned bake {e}"));
        for (i, want) in c["cleaned"].as_array().unwrap().iter().enumerate() {
            assert!(close(b.stretch[i], want.as_f64().unwrap()), "{name}: cleaned[{i}] {} vs {want}", b.stretch[i]);
        }
        assert_eq!(raw.mapping, c["mapping"].as_f64().unwrap(), "{name}: mapping");
        assert!(close(raw.size[0], c["size"][0].as_f64().unwrap()) && close(raw.size[1], c["size"][1].as_f64().unwrap()), "{name}: size");
        seen += 1;
    }
    assert_eq!(seen, 7);
}
