//! cmdline_keys.rs (cadui-cmdline.js `spaceSends`, 0.17.0) against the JavaScript: `tests/data/cmdline_keys_oracle.json` came from
//! `cmdline_keys_oracle.mjs`.
use cc_engine::cmdline_keys::space_sends;
use serde_json::Value;

#[test]
fn space_sends_matches() {
    let w: Value = serde_json::from_str(include_str!("data/cmdline_keys_oracle.json")).unwrap();
    let rows = w.as_array().unwrap();
    assert!(rows.len() > 10);
    for c in rows {
        let got = if c.get("none").is_some() {
            space_sends(None, false, false)
        } else {
            space_sends(c["expects"].as_str(), c["spaceEnds"].as_bool().unwrap(), c["lisp"].as_bool().unwrap())
        };
        assert_eq!(got, c["r"].as_bool().unwrap(), "{c}");
    }
}
