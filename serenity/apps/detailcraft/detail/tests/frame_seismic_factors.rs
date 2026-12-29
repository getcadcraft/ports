//! frame-loads-panel.js `seismicFactors`, `SPEED_UNITS` and `DEFAULT_LOADS` against the JS run under node. Oracle data:
//! tests/data/frame_seismic_factors_oracle.json, made with `JSAPP=<0.17.0 DetailCraft app folder> node sf.mjs` (sf.mjs imports
//! frame/frame-loads-panel.js and runs `seismicFactors` on 13 inputs, hostile ones included); every expected value is what the JS returned.

mod common;
use cc_detail::frame_panel as fp;
use common::{arr, deq};
use serde_json::{Value, json};

#[test]
fn seismic_factors_speed_units_and_default_loads() {
    let o: Value = serde_json::from_str(include_str!("data/frame_seismic_factors_oracle.json")).unwrap_or(Value::Null);
    for (i, c) in arr(&o["cases"]).iter().enumerate() {
        let input = if c["in"] == json!("@undef") { None } else { Some(&c["in"]) };
        deq(&fp::seismic_factors(input), &c["out"]["ok"], &format!("seismicFactors {i}"));
    }
    for (k, v) in fp::SPEED_UNITS {
        deq(&json!(v), &o["speed"][k], k);
    }
    deq(&fp::default_loads(), &o["def"], "DEFAULT_LOADS");
}
