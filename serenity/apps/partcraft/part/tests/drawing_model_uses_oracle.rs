//! drawing-model.js (0.17.0) file-version tests against the JS run under node (tests/drawing_model_uses_oracle.mjs).
use cc_part::drawing_model_uses as dm;
use serde_json::Value;

#[test]
fn drawing_model_file_version_tests_match_the_js_under_node() {
    let raw = include_str!("data/drawing_model_uses_oracle.json");
    let want: Value = serde_json::from_str(raw).expect("saved answers");
    let mut bad: Vec<String> = Vec::new();
    for (i, q) in dm::view_scales().iter().enumerate() {
        let w = want["scales"][i].as_f64().unwrap_or(f64::NAN);
        if (q - w).abs() > 1e-12 {
            bad.push(format!("scale {i}: {q} != {w}"));
        }
    }
    let undef = |v: &Value| -> Option<Value> { if v.as_str() == Some("$undef") { None } else { Some(v.clone()) } };
    for c in want["cases"].as_array().expect("cases") {
        let d = undef(&c["d"]);
        let got = [
            ("detail", dm::uses_detail_shapes(d.as_ref())),
            ("free", dm::uses_free_views(d.as_ref())),
            ("grid", dm::uses_sheet_copy_grid(d.as_ref())),
            ("typed", dm::uses_typed_scale(d.as_ref())),
        ];
        for (k, g) in got {
            if c["uses"][k].as_bool() != Some(g) {
                bad.push(format!("{k} of {}: {g} != {}", c["d"], c["uses"][k]));
            }
        }
    }
    for c in want["std"].as_array().expect("std") {
        let s = undef(&c["s"]);
        let s = match s.as_ref().and_then(Value::as_str) {
            Some("$NaN") => Some(Value::from(f64::NAN)),
            _ => s,
        };
        let g = dm::standard_scale(s.as_ref());
        if c["std"].as_bool() != Some(g) {
            bad.push(format!("standardScale({}): {g} != {}", c["s"], c["std"]));
        }
    }
    for c in want["same"].as_array().expect("same") {
        let g = dm::same_scale(c["a"].as_f64().unwrap_or(f64::NAN), c["b"].as_f64().unwrap_or(f64::NAN));
        if c["same"].as_bool() != Some(g) {
            bad.push(format!("sameScale({}, {}): {g} != {}", c["a"], c["b"], c["same"]));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
