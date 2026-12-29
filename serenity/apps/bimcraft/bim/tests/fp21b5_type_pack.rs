//! type-pack.js `readTypePack` of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b5_tp_oracle.json, made by tests/fp21b5_tp_oracle.mjs:
//! a pack made by the release's `makeTypePack` on the base model, then changed in many ways, hostile ones too):
//!   node tests/fp21b5_tp_oracle.mjs tests/data <scratch dir> <release folder> > tests/data/fp21b5_tp_oracle.json
mod common_e;
use cc_bim::draw::type_pack_read::read_type_pack;
use common_e::{close, load};
use serde_json::Value as J;

#[test]
fn read_type_pack_matches() {
    let o = load("fp21b5_tp_oracle.json");
    let cases = o["cases"].as_array().unwrap();
    assert!(cases.len() >= 80);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let input = if c.get("big").is_some() { J::String("x".repeat(4 * 1024 * 1024 + 1)) } else { c["input"].clone() };
        let got = read_type_pack(&input).to_json();
        close(&got, &c["r"], name);
    }
}
