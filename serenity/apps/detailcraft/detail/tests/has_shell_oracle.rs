//! frame/plate-solve.js (0.17.0) `hasShell` against the JS (`tests/oracle_js/has_shell_oracle.mjs`, data in `tests/data/has_shell_oracle.json`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_detail::plate_solve::has_shell;
use serde_json::Value;

#[test]
fn has_shell_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/has_shell_oracle.json")).unwrap();
    assert!(cases.len() >= 15);
    for c in &cases {
        assert_eq!(Some(has_shell(&c["model"])), c["out"].as_bool(), "{}", c["model"]);
    }
}
