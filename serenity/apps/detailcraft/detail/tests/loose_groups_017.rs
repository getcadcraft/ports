//! rc-detail.js looseGroups of DetailCraft 0.17.0 (MW.1645: a corner radius of its own, a bar out of plane, the bends in words) against
//! the JS run under node. Oracle data: tests/data/loose_groups_017_oracle.json, made with
//!   DC_APP=<DetailCraft 0.17.0 app folder> node --import ./reg-key.mjs o_rc017.mjs <out dir> <dir of the 0.16 data files>
//! (reg-key.mjs replaces the app's i18n module by a key echo). Every expected value is what the JS returned; numbers compare to 1e-9.
//! The 0.16 inline test of rc_detail.rs expected no `bends` key; it now carries `"bends": ""` as the 0.17 JS gives.

mod common;
use cc_detail::rc_detail::loose_groups;
use common::{arr, deq};
use serde_json::Value;

#[test]
fn loose_groups_017() {
    let o: Value = serde_json::from_str(include_str!("data/loose_groups_017_oracle.json")).unwrap_or(Value::Null);
    let got = loose_groups(&o["list"]);
    assert_eq!(got.len(), arr(&o["groups"]).len());
    deq(&Value::Array(got.clone()), &o["groups"], "groups");
    // the curved bar and the out-of-plane bars are groups of their own
    assert!(got.iter().any(|g| g["form"].as_str().is_some_and(|f| f.starts_with('R'))));
    assert!(got.iter().any(|g| g["space"] == serde_json::json!(true)));
}
