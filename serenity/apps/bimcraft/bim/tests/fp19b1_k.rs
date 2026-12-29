//! compareTypePacks of type-pack.js (draw/type_pack.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/fp19b1_k_oracle.json by:
//!   node tests/fp19b1_k_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
use cc_bim::draw::type_pack::{compare_type_packs, r3, text};
use serde_json::Value as J;

const DOC: &str = include_str!("data/fp19b1_k_oracle.json");

#[test]
fn fp19b1_type_packs_compare_as_the_javascript_compares_them() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let want: Vec<String> =
            c["out"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        assert_eq!(compare_type_packs(&c["a"], &c["b"]), want, "case {i}");
    }
}
#[test]
fn fp19b1_type_pack_text_and_rounding() {
    assert_eq!(text("  a \u{0}\t b\u{85}c  ", 60), "a b c");
    assert_eq!(text("abcdef", 3), "abc");
    assert!((r3(1.23456) - 1.235).abs() < 1e-12);
}
