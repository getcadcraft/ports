//! form-brep.js (0.17.0) `describeReport` against the Node oracle (`tests/data/form_report_oracle.json`), made by
//!   node tests/form_report_oracle.mjs <partcraft-0.17.0/app dir> tests/data/form_report_oracle.json
use cc_part::form_report::describe_report;
use serde_json::Value;

const DATA: &str = include_str!("data/form_report_oracle.json");

#[test]
fn describe_report_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = d["cases"].as_array().expect("cases");
    assert!(cases.len() > 80);
    let mut bad = Vec::new();
    for c in cases {
        let i = &c["input"];
        let g = |k: &str| i[k].as_f64().unwrap_or(f64::NAN);
        let got = describe_report(g("patches"), g("level"), g("exact"), g("approx"), g("irregular"), g("deg"));
        let want = c["out"]["ok"].as_str().unwrap_or("");
        if got != want {
            bad.push(format!("{i}: `{got}` != `{want}`"));
        }
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}
