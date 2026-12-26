//! `lapPlace` (rc/laps.js, MW.631) against the JS run under node. Oracle data: tests/data/lap_place_oracle.json, made with
//! `node lp.mjs` (a script that imports app/rc/laps.js and drags a lap from five places to twenty wishes, for four roles, over a
//! bar with free zones and two other laps). NaN and Infinity (not JSON) are given as the texts "x" and "Infinity".

use cc_detail::rc::laps::lap_place;
use serde_json::Value;

#[test]
fn laps_stop_where_the_js_stops() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/lap_place_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 5 * 20 * 4);
    for r in &rows {
        let mut o = r["o"].clone();
        if let Some(m) = o.as_object_mut() {
            match m.get("want").and_then(Value::as_str) {
                Some("@undef") => {
                    m.remove("want");
                }
                Some("@nan") => {
                    m.insert("want".into(), Value::from("x"));
                }
                Some("@inf") => {
                    m.insert("want".into(), Value::from("Infinity"));
                }
                _ => {}
            }
            if m.get("role").and_then(Value::as_str) == Some("@undef") {
                m.remove("role");
            }
        }
        let got = lap_place(&o);
        let at = got["at"].as_f64().unwrap_or(f64::NAN);
        let w = r["v"]["at"].as_f64().unwrap_or(f64::NAN);
        assert!((at - w).abs() <= 1e-9 * (1.0 + w.abs()), "{o}: at {at} vs {w}");
        assert_eq!(got["stop"], r["v"]["stop"], "{o}");
    }
}
