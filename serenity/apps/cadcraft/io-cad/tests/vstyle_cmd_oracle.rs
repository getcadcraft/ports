//! vstyle_cmd.rs (vstyle-cmd.js; CadCraft 0.17.0) against the JavaScript. `tests/data/vstyle_cmd_oracle.json` was made by
//! `node vstyle_cmd_oracle.mjs > vstyle_cmd_oracle.json` (labels from a small catalog, and the style shown for documents and
//! hosts of every shape).

use cc_cad::i18n::Catalog;
use cc_io_cad::vstyle_cmd::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/vstyle_cmd_oracle.json");

#[test]
fn labels_and_shown_key_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let cat = Catalog::new(&o["strings"]);
    for l in o["labels"].as_array().unwrap() {
        let k = l["k"].as_str().unwrap();
        assert_eq!(ready_label(&cat, k), l["ready"].as_str().unwrap(), "ready {k}");
        assert_eq!(key_label(&cat, k), l["key"].as_str().unwrap(), "key {k}");
    }
    for s in o["shown"].as_array().unwrap() {
        assert_eq!(shown_key(s["current"].as_str().unwrap(), s["hostKey"].as_str()), s["r"].as_str().unwrap(), "{s}");
    }
}
