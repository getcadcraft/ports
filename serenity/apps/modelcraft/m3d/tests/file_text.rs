//! JS-oracle tests for `cc_m3d::file_text` (file-text.js at modelcraft-v0.16.0, Node): `prettyJson` and `fileText` on 24
//! values (empty and nested lists, lists of numbers on one line, mixed lists, escapes, unicode, exponent forms), and
//! `fileTextChecked` on a model file with a mesh (the text and the mesh's slot hash as the text reads back). Oracle:
//! `node ft.mjs > data/file_text_oracle.json`.

mod m4common;
use cc_m3d::file_text::*;
use m4common::oracle;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/file_text_oracle.json");

#[test]
fn pretty() {
    let o = oracle(ORACLE);
    for r in o["pretty"].as_array().cloned().unwrap_or_default() {
        let v: Value = serde_json::from_str(r[0].as_str().unwrap_or("null")).expect("input");
        assert_eq!(json!(pretty_json(&v)), r[1], "prettyJson {}", r[0]);
        assert_eq!(json!(file_text(&v)), r[2], "fileText {}", r[0]);
    }
}

#[test]
fn checked() {
    let o = oracle(ORACLE);
    let c = &o["checked"];
    let (text, slots) = file_text_checked(&c["j"]);
    assert_eq!(json!(text), c["text"], "text");
    assert_eq!(Value::Object(slots), c["slots"], "slots");
}
