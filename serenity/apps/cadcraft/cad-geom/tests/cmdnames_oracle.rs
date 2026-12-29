//! cmdnames.rs (cmdnames.js `labelPairs`; CadCraft 0.17.0) against the JavaScript. `node cn_oracle.mjs > cad-geom/tests/data/cmdnames_oracle.json`
//! (cmdnames.js with its i18n and input-cadcraft imports stubbed and `COMMANDS` passed in): the label table and the pairs for
//! a list of buttons whose selectors are awkward.
use cc_cad_geom::cmdnames::*;
use serde_json::{Value, json};

fn pairs(p: Vec<[String; 2]>) -> Value {
    Value::Array(p.into_iter().map(|[a, b]| json!([a, b])).collect())
}

#[test]
fn cmdnames_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/cmdnames_oracle.json")).unwrap();
    assert_eq!(pairs(ui_labels()), d["ui"]);
    assert_eq!(pairs(label_pairs(&[])), d["plain"]);
    let cmds: Vec<CommandBtn> = d["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| CommandBtn { sel: c["sel"].as_str().map(String::from), label: c["label"].as_str().unwrap().into() })
        .collect();
    assert_eq!(pairs(label_pairs(&cmds)), d["pairs"]);
}
