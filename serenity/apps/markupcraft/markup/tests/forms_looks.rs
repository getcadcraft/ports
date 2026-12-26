//! `giveButtonLooks`'s drawing (forms.js) and `selectionPaint` / `readHandlesSetting` (handles-layer.js) against the JS run under
//! node. Oracle data: tests/data/formlooks_oracle.json (`node fb.mjs`: runs the JS lines that build the two streams for 8 widget
//! sizes, check box and radio) and tests/data/handles_layer_oracle.json (`node hl.mjs`: imports app/handles-layer.js).

use cc_markup::forms::{button_look, button_on_name, button_picked};
use cc_markup::handles_layer::{read_handles_setting, selection_paint};
use serde_json::{Value, json};

fn load(s: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

#[test]
fn button_looks_match() {
    let rows = load(include_str!("data/formlooks_oracle.json"));
    assert_eq!(rows.len(), 16);
    for r in &rows {
        let (o, m) = button_look(r["radio"].as_bool().unwrap_or(false), r["w"].as_f64().unwrap_or(0.0), r["h"].as_f64().unwrap_or(0.0));
        assert_eq!(o, r["v"]["outline"].as_str().unwrap_or("?"), "{r}");
        assert_eq!(m, r["v"]["mark"].as_str().unwrap_or("?"), "{r}");
    }
    assert_eq!(button_on_name(true, 3, "x"), "3");
    assert_eq!(button_on_name(false, 0, "Off"), "Yes");
    assert_eq!(button_on_name(false, 0, ""), "Yes");
    assert_eq!(button_on_name(false, 0, "On1"), "On1");
    assert!(button_picked(true, "2", "2") && !button_picked(true, "1", "2"));
    assert!(button_picked(false, "Yes", "Yes") && !button_picked(false, "Off", "Yes") && !button_picked(false, "", "Yes"));
}

#[test]
fn selection_paint_matches() {
    let o: Value = serde_json::from_str(include_str!("data/handles_layer_oracle.json")).unwrap_or(Value::Null);
    let color = |l: &str| {
        match l {
            "A" => "#ff0000",
            "B" => "#ffffff",
            "C" => "#000000",
            "D" => "red",
            "E" => "rgb(10,20,30)",
            _ => "#123456",
        }
        .to_string()
    };
    let rows = o["paint"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 8 * 5 * 3);
    for r in &rows {
        let layer = r["layer"].as_str().filter(|s| *s != "@undef").unwrap_or("");
        let on = if r["on"] == json!("@undef") { None } else { Some(r["on"].clone()) };
        let got = selection_paint(&color, layer, on.as_ref(), r["bg"].as_str().unwrap_or(""), "NORMAL");
        assert_eq!(got, r["v"].as_str().unwrap_or("?"), "{r}");
    }
    for r in o["setting"].as_array().cloned().unwrap_or_default() {
        assert_eq!(read_handles_setting(r["s"].as_str()), r["v"].as_bool().unwrap_or(false), "{r}");
    }
}
