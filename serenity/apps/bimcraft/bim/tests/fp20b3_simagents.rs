// Oracle test for sim-agents.js problemsOut: expected values from the JavaScript
// (node tests/fp20b3_simagents_oracle.mjs tests/data/fp20b3_simagents_oracle.json <bimcraft-0.17.0 folder>).
mod fp19f_common;
use serde_json::Value as J;

#[test]
fn fp20b3_problems_out() {
    let doc: J = serde_json::from_str(include_str!("data/fp20b3_simagents_oracle.json")).expect("JSON");
    let cases = doc.as_array().expect("cases");
    assert!(cases.len() >= 8);
    for (i, c) in cases.iter().enumerate() {
        let list = c["list"].as_array().cloned().unwrap_or_default();
        let got = J::Array(cc_bim::sim_agents::problems_out(&list));
        fp19f_common::same(&c["out"], &got, &format!("case {i}")).expect("same as the JavaScript");
    }
}
