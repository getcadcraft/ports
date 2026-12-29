//! The frame-panel code lives in cc-cad (shared with PartCraft); `cleanLoads` there checks the seismic system id against a list of ids
//! it holds itself. This keeps that list equal to seismic-asce7.js's table (`SYSTEMS`) as DetailCraft has it.

use cc_detail::seismic_asce7::systems;
use serde_json::Value;

#[test]
fn shared_system_ids_equal_the_systems_table() {
    let ids: Vec<String> = systems().iter().filter_map(|s| s.get("id").and_then(Value::as_str).map(str::to_string)).collect();
    let shared: Vec<String> = cc_cad::frame_panel::SEISMIC_SYSTEM_IDS.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(ids, shared);
}
