//! units.js (0.17.0) `readLength` and its helpers against the module run under Node. Expected values are the JavaScript's own:
//!   node.sh ul_oracle.mjs > tests/data/units_length_oracle.json   (typed lengths in feet, metres and an unknown unit, with the
//!   English catalog loaded).

mod oracle_util;
use cc_civil::js::jnum;
use cc_civil::units_length as ul;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/units_length_oracle.json")).expect("oracle")
}
fn show(r: Result<f64, String>) -> Value {
    match r {
        Ok(v) => json!({"ok": true, "value": jnum(v)}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

#[test]
fn typed_lengths() {
    let o = oracle();
    let texts: Vec<Value> = o["in"]["texts"].as_array().expect("texts").clone();
    let text = |t: &Value| -> Option<String> {
        match t {
            Value::String(s) if s == "$undefined" => None,
            Value::String(s) => Some(s.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        }
    };
    for unit in ["ft", "m", "x"] {
        let got: Vec<Value> = texts.iter().map(|t| show(ul::read_length(text(t).as_deref(), unit))).collect();
        assert_same(&o["read"][unit], &Value::Array(got), &format!("readLength {unit}"));
    }
    // unit omitted = feet
    let got: Vec<Value> = texts.iter().take(12).map(|t| show(ul::read_length(text(t).as_deref(), "ft"))).collect();
    assert_same(&o["default"], &Value::Array(got), "readLength default unit");
}

#[test]
fn helpers() {
    assert_eq!(ul::new_project_units(None), "ft");
    assert_eq!(ul::new_project_units(Some("m")), "m");
    assert_eq!(ul::new_project_units(Some("km")), "m");
    assert_eq!(ul::new_project_units(Some("usft")), "ft");
    assert_eq!(ul::new_project_units(Some("yd")), "ft");
    assert_eq!(ul::new_project_units(Some("nonsense")), "ft");
    assert!((ul::table_length("3 ch", "ft").expect("ch") - 197.999604).abs() < 1e-9);
    assert!(ul::table_length("3 zz", "ft").is_none());
    assert!((ul::one_length("450 mm", "m").expect("mm") - 0.45).abs() < 1e-12);
    assert!(ul::one_length("zz", "m").is_none());
}
