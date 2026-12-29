//! res-roofshape.js (the shape settings, the enclosing rectangle, the band clip, the area) and the text rules of classify-propose.js
//! (draw/res_roofshape.rs, draw/classify_propose.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/fp19b1_g_oracle.json by:
//!   node tests/fp19b1_g_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw::{classify_propose as cp, res_roofshape as rs};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_g_oracle.json");

fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
        .unwrap_or_default()
}
fn pj(p: &[[f64; 2]]) -> J {
    J::Array(p.iter().map(|q| json!([q[0], q[1]])).collect())
}
/// JS `String(v ?? '')`
fn text(v: &J) -> String {
    match v {
        J::Null => String::new(),
        J::String(s) => s.clone(),
        o => o.to_string(),
    }
}

#[test]
fn fp19b1_roofshape_and_proposal_text_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let (f, a) = (c["fn"].as_str().unwrap_or(""), &c["args"]);
        let want = &c["out"]["ok"];
        let got: J = match f {
            "readShape" => rs::read_shape(Some(&a[0])).unwrap_or(J::Null),
            "shapeText" => J::String(rs::shape_text(Some(&a[0]).filter(|s| !s.is_null()))),
            "enclosingRect" => rs::enclosing_rect(&pts(&a[0])).map_or(J::Null, |r| pj(&r)),
            "polyArea" => json!(rs::poly_area(&pts(&a[0]))),
            "clipBand" => {
                let ax = a[1].as_u64().unwrap_or(0) as usize;
                pj(&rs::clip_band(&pts(&a[0]), &move |p| p[ax], a[2].as_f64().unwrap_or(f64::NAN), a[3].as_f64().unwrap_or(f64::NAN)))
            }
            "plain" => J::String(cp::plain(&text(&a[0]), a[1].as_u64().unwrap_or(0) as usize)),
            "address" => J::String(cp::address(&text(&a[0]))),
            "proposalKey" => J::String(cp::proposal_key(a[0]["system"].as_str().unwrap_or(""), a[0]["guid"].as_str().unwrap_or(""))),
            "splitKey" => {
                let k = if a[0].is_null() { "null".to_string() } else { text(&a[0]) };
                cp::split_key(&k).map_or(J::Null, |(s, g)| json!({ "system": s, "guid": g }))
            }
            other => panic!("unknown case {other}"),
        };
        if let Err(e) = fp19f_common::same(&got, want, &format!("case#{i} {f} {a}")) {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(10).collect::<Vec<_>>());
}
