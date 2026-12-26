//! `parseLengthCalc` (units.js), `cleanDim`, `cleanScope`, `DIM_TOOLS` (model.js) and `colValue` (csv.js) against the JS run under
//! node. Oracle data: tests/data/lengthcalc_oracle.json, made with `node un.mjs > lengthcalc_oracle.json` (a script that imports
//! app/units.js and app/model.js and runs parseLengthCalc on 48 texts (lengths, arithmetic, unicode marks, refusals, too long,
//! too deep) in 8 units (an `Object.prototype` name and an unknown one among them), and cleanDim / cleanScope on odd values).

use cc_markup::csv::{Cell, CsvColumn, col_value};
use cc_markup::json::markup_from_value;
use cc_markup::model::{DIM_TOOLS, clean_dim, clean_scope};
use cc_markup::units::parse_length_calc;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/lengthcalc_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn typed_lengths_and_arithmetic() {
    let o = oracle();
    let rows = list(&o["calc"]);
    assert_eq!(rows.len(), 48 * 8);
    for r in &rows {
        let t = match r["t"].as_str().unwrap_or("") {
            "@long604x" => format!("{} + 1", "x".repeat(600)),
            "@long121(" => format!("{}1{}", "(".repeat(60), ")".repeat(60)),
            other => other.to_string(),
        };
        let u = r["u"].as_str().unwrap_or("");
        let got = parse_length_calc(&t, u);
        let w = &r["v"];
        let tag = format!("{t:?} in {u}");
        match w["value"].as_f64() {
            Some(v) => assert!(got.value.is_some_and(|g| (g - v).abs() <= 1e-9 * (1.0 + v.abs())), "{tag}: {:?} vs {v}", got.value),
            None => assert_eq!(got.value, None, "{tag}"),
        }
        assert_eq!(got.error.as_deref(), w["error"].as_str(), "{tag}: error");
        assert_eq!(got.pos, w["pos"].as_f64().unwrap_or(f64::NAN), "{tag}: pos");
        if let Some(text) = w["text"].as_str() {
            assert_eq!(got.text, text, "{tag}: text");
        }
    }
}

#[test]
fn dims_scopes_and_columns() {
    let o = oracle();
    for r in &list(&o["dim"]) {
        let v = r["v"].as_str().filter(|s| *s != "@undef");
        assert_eq!(clean_dim(v, r["ty"].as_str().unwrap_or("")).unwrap_or("@undef"), r["r"].as_str().unwrap_or("?"), "{r}");
    }
    for r in &list(&o["scope"]) {
        let v = r["v"].as_str().filter(|s| *s != "@undef");
        assert_eq!(clean_scope(v).unwrap_or("@undef"), r["r"].as_str().unwrap_or("?"), "{r}");
    }
    assert_eq!(
        DIM_TOOLS.map(|(k, v)| (k.to_string(), v.to_string())).to_vec(),
        vec![("lengthnote".to_string(), "length".to_string()), ("areanote".to_string(), "area".to_string())]
    );
    assert_eq!(o["tools"], json!({ "lengthnote": "length", "areanote": "area" }));
    let m = markup_from_value(&json!({ "id": "a", "type": "line", "fields": { "po": "P-17" } }));
    let c = CsvColumn { key: "po".into(), name: "PO".into() };
    assert_eq!(col_value(&c, &m, None), Cell::S("P-17".into()));
    assert_eq!(col_value(&CsvColumn { key: "none".into(), name: "x".into() }, &m, None), Cell::S(String::new()));
    assert_eq!(col_value(&c, &m, Some(&|_| Some(Cell::N(4.5)))), Cell::N(4.5));
    assert_eq!(col_value(&c, &m, Some(&|_| None)), Cell::S(String::new()));
}

#[test]
fn raw_subject_reads_a_language_key() {
    use cc_markup::model::raw_subject;
    assert_eq!(raw_subject(Some(" subject.rect ")), cc_markup::model::type_subject("rect"));
    assert_eq!(raw_subject(Some("subject.foreign")), "subject.foreign");
    assert_eq!(raw_subject(Some("subject.nope")), "subject.nope");
    assert_eq!(raw_subject(Some("subject.Rect")), "subject.Rect");
    assert_eq!(raw_subject(Some("Wall")), "Wall");
    assert_eq!(raw_subject(None), "");
}
