//! The reading half of cutters-model.js (draw/cutters_read.rs): cutting solids, building masses, sources, the element a type names.
//! Expected values come from the JavaScript (BimCraft 0.17.0) reading the same text (data/fp19b1_h_base.ifc), recorded in
//! data/fp19b1_h_oracle.json by:
//!   node tests/fp19b1_h_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::cutters_read as cr;
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_h_oracle.json");
const BASE: &str = include_str!("data/fp19b1_h_base.ifc");

#[test]
fn fp19b1_cutters_are_read_as_the_javascript_reads_them() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut bad: Vec<String> = Vec::new();
    let cutters = cr::read_cutters(&mut w).expect("cutters");
    let got = J::Array(cutters.iter().map(cr::Cutter::to_json).collect());
    if let Err(e) = fp19f_common::same(&got, &doc["cutters"], "cutters") {
        bad.push(e);
    }
    let masses: Vec<String> = cr::masses_of(&mut w).expect("masses").into_iter().map(|m| m.1).collect();
    if let Err(e) = fp19f_common::same(&json!(masses), &doc["masses"], "masses") {
        bad.push(e);
    }
    let sources = cr::sources_of(&mut w).expect("sources");
    let sj: Vec<J> = sources.iter().map(|s| json!([s.1, s.2])).collect();
    if let Err(e) = fp19f_common::same(&J::Array(sj), &doc["sources"], "sources") {
        bad.push(e);
    }
    let mut so: Vec<J> = Vec::new();
    for s in &sources {
        so.push(cr::source_of(&mut w, &s.1).expect("source").map_or(J::Null, |x| json!(x.2)));
    }
    for g in ["nope", ""] {
        so.push(cr::source_of(&mut w, g).expect("source").map_or(J::Null, |x| json!(x.2)));
    }
    if let Err(e) = fp19f_common::same(&J::Array(so), &doc["sourceOf"], "sourceOf") {
        bad.push(e);
    }
    // the elements the JavaScript looked up: every wall, then every piece of furniture, then a GlobalId nobody has
    let mut guids: Vec<String> = Vec::new();
    for cls in ["IFCWALL", "IFCFURNITURE"] {
        for id in w.ids(cls) {
            guids.push(w.must(id).expect("line").a("GlobalId").val_str().unwrap_or_default());
        }
    }
    let mut any: Vec<J> = Vec::new();
    let mut free: Vec<J> = Vec::new();
    for g in guids.iter().map(String::as_str).chain(["none"]) {
        let id = cr::any_element(&mut w, g).expect("any");
        any.push(match id {
            Some(i) => json!(w.must(i).expect("line").a("GlobalId").val_str().unwrap_or_default()),
            None => J::Null,
        });
        if g != "none" {
            free.push(cr::free_solid_of(&mut w, g).expect("free").map_or(J::Null, |x| json!(x.1)));
        }
    }
    for (k, v) in [("anyElement", J::Array(any)), ("freeSolid", J::Array(free))] {
        if let Err(e) = fp19f_common::same(&v, &doc[k], k) {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "{} differences: {:#?}", bad.len(), bad);
}
