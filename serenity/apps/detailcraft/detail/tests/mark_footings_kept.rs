//! `markFootings(footings, { perPhase, kept })` (marks.js) against the JS run under node. Oracle data:
//! tests/data/mark_footings_kept_oracle.json, made with `node --import ./reg.mjs o_footk.mjs mark_footings_kept_oracle.json`
//! (o_footk.mjs imports app/marks.js and app/kept-marks.js of DetailCraft 0.17.0): fifteen cases of five footings, each with the
//! marks kept from a first numbering and then the model changed (one resized, removed, added, all resized, split, merged, phased
//! with and without `perPhase`, hand-written records, a record of another kind, repeated ids); expected marks are what the JS gave.

use cc_detail::jv::JVal;
use cc_detail::kept_marks::clean_kept;
use cc_detail::marks::mark_footings_kept;
use serde_json::Value;

#[test]
fn kept_marks_stay_on_their_footings() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/mark_footings_kept_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(cases.len(), 15);
    let mut moved = 0;
    for c in &cases {
        let list: Vec<JVal> = c["footings"].as_array().map(|a| a.iter().map(JVal::from).collect()).unwrap_or_default();
        let kept: Vec<_> = c["kept"].as_array().map(|a| a.iter().filter_map(clean_kept).collect()).unwrap_or_default();
        let got = mark_footings_kept(&list, c["per"] == Value::Bool(true), &kept);
        let want: Vec<(String, String)> = c["r"]
            .as_array()
            .map(|a| a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        assert_eq!(got, want, "{}", c["name"]);
        if !kept.is_empty() {
            moved += 1;
        }
    }
    assert_eq!(moved, 13);
}
