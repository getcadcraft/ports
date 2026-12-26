//! abc.js (half, axisAngle, metaParse), fbx-import.js (axisMatrix, mapSlot, Ry), fbx-export.js (hex3), gltf-write.js (aim) and
//! ifc-graft.js (classInfo, TAG_WORDS, tagMode, classWord) against the JavaScript's own results.
//!
//! The oracle: `tests/data/formats_small_oracle.json`, written by `node gen-small.mjs`: a script that imports those files from
//! `modelcraft-0.16.0/app` (copies with `export { … }` added for the private functions) and runs each over normal and hostile
//! values (all 16-bit float classes, zero and NaN axes, contradictory file axes, prefixes and case of texture slots, hex colours
//! with `0x`, a sign or spaces, a straight-up and a zero view direction); `classWord` takes the texts of the JavaScript's own
//! English catalog from the same file.

use cc_io_m3d::formats_small::*;
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/formats_small_oracle.json");

fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Inf" => f64::INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn ck(name: &str, want: &Value, got: Value) {
    if let Err(e) = same(want, &got, name) {
        panic!("{e}");
    }
}

#[test]
fn abc_helpers() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["halves"].as_array().expect("halves") {
        ck(&format!("half {}", c["h"]), &c["res"], json!(half(c["h"].as_i64().expect("h") as i32)));
    }
    for c in o["axes"].as_array().expect("axes") {
        ck(&format!("axisAngle {} {}", c["a"], c["d"]), &c["res"], json!(axis_angle(p3(&c["a"]), f(&c["d"]))));
    }
    for c in o["metas"].as_array().expect("metas") {
        let mut m = serde_json::Map::new();
        for (k, v) in meta_parse(c["s"].as_str().expect("s")) {
            m.insert(k, json!(v));
        }
        if c["s"].as_str() == Some("__proto__=1") {
            continue; // the JavaScript sets the object's prototype for this key
        }
        ck(&format!("metaParse {}", c["s"]), &c["res"], Value::Object(m));
    }
}

#[test]
fn fbx_helpers() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["ax"].as_array().expect("ax") {
        let s = &c["s"];
        let a = FbxAxes {
            up: f(&s["up"]),
            up_sign: f(&s["upSign"]),
            front: f(&s["front"]),
            front_sign: f(&s["frontSign"]),
            coord: f(&s["coord"]),
            coord_sign: f(&s["coordSign"]),
            unit: f(&s["unit"]),
        };
        ck(&format!("axisMatrix {s}"), &c["res"], json!(axis_matrix(&a)));
    }
    for c in o["slots"].as_array().expect("slots") {
        assert_eq!(map_slot(c["p"].as_str().expect("p")), c["res"].as_str(), "{}", c["p"]);
    }
    for c in o["ry"].as_array().expect("ry") {
        ck(&format!("Ry {}", c["a"]), &c["res"], json!(ry(f(&c["a"]))));
    }
    for c in o["hexes"].as_array().expect("hexes") {
        ck(&format!("hex3 {}", c["h"]), &c["res"], json!(hex3(c["h"].as_str().expect("h"))));
    }
}

#[test]
fn gltf_aim_and_ifc_classes() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["aims"].as_array().expect("aims") {
        ck(&format!("aim {} {}", c["p"], c["d"]), &c["res"], json!(aim(p3(&c["p"]), p3(&c["d"]))));
    }
    let words: Vec<&str> = o["words"].as_array().expect("w").iter().filter_map(Value::as_str).collect();
    assert_eq!(tag_words(), words);
    for c in o["allClasses"].as_array().expect("all") {
        let got = class_info(c["c"].as_str().expect("c"));
        let want = c["info"].as_array().expect("info");
        assert_eq!(got.map(|g| g.0), want[0].as_str(), "{}", c["c"]);
        assert_eq!(got.and_then(|g| g.1), want[1].as_str(), "{}", c["c"]);
    }
    let tags = o["tags"].as_object().expect("tags");
    let t = |k: &str| k.strip_prefix("ifc.in.tag.").and_then(|w| tags.get(w)).and_then(Value::as_str).unwrap_or("").to_string();
    for c in o["classes"].as_array().expect("classes") {
        let cls = c["c"].as_str().expect("c");
        assert_eq!(class_info(cls).is_some(), !c["info"].is_null(), "{cls}");
        assert_eq!(Some(class_word(cls, &t).as_str()), c["word"]["ok"].as_str(), "{cls}");
    }
    for c in o["modes"].as_array().expect("modes") {
        assert_eq!(Some(tag_mode(c["m"].as_str().expect("m"))), c["res"].as_str());
    }
}
