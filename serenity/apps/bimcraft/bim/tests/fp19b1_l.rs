//! layoutMm and zAtOf of fence-bim.js (draw/fence_bim.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/fp19b1_l_oracle.json by:
//!   node tests/fp19b1_l_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw::fence_bim as fb;
use serde_json::Value as J;

const DOC: &str = include_str!("data/fp19b1_l_oracle.json");

#[test]
fn fp19b1_fence_layout_units_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    for (i, c) in doc["layout"].as_array().expect("layout").iter().enumerate() {
        if let Err(e) = fp19f_common::same(&fb::layout_mm(&c["l"]), &c["out"], &format!("layout#{i}")) {
            panic!("{e}");
        }
    }
    let ground = |x: f64, y: f64| -> Option<f64> {
        if x > 5000.0 {
            None
        } else if x > 4000.0 {
            None
        } else {
            Some(x / 10.0 + y / 100.0)
        }
    };
    for z in doc["z"].as_array().expect("z") {
        let (x, y) = (z["x"].as_f64().unwrap_or(f64::NAN), z["y"].as_f64().unwrap_or(f64::NAN));
        if z.get("none").is_some() {
            assert_eq!(fb::z_at_of(None, x, y), z["none"].as_f64());
        } else {
            let got = fb::z_at_of(Some(&ground), x, y).map_or(J::Null, |v| serde_json::json!(v));
            if let Err(e) = fp19f_common::same(&got, &z["ground"], "z") {
                panic!("{e}");
            }
        }
    }
}
