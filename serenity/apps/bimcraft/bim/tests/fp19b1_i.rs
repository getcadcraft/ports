//! readFootings and readPiles of model-footings.js (draw/model_footings.rs). Expected values come from the JavaScript (BimCraft 0.17.0)
//! reading the same text (data/fp19b1_i_base.ifc), recorded in data/fp19b1_i_oracle.json by:
//!   node tests/fp19b1_i_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::levels::read_levels;
use cc_bim::draw::model_footings as mf;
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::Value as J;

const DOC: &str = include_str!("data/fp19b1_i_oracle.json");
const BASE: &str = include_str!("data/fp19b1_i_base.ifc");

#[test]
fn fp19b1_footings_and_piles_are_read_as_the_javascript_reads_them() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let st = read_levels(&mut w).expect("levels")[0].id;
    assert_eq!(st.to_string(), doc["storey"].as_str().unwrap_or(""));
    let arr = |v: Vec<J>| J::Array(v);
    let mut bad = Vec::new();
    let mut check = |name: &str, got: J| {
        if let Err(e) = fp19f_common::same(&got, &doc[name], name) {
            bad.push(e);
        }
    };
    check("footings", arr(mf::read_footings(&mut w, None).expect("footings").iter().map(mf::FootingRec::to_json).collect()));
    check("footingsStorey", arr(mf::read_footings(&mut w, Some(st)).expect("footings").iter().map(mf::FootingRec::to_json).collect()));
    check(
        "footingsNone",
        arr(mf::read_footings(&mut w, Some(w_none(&st))).expect("footings").iter().map(mf::FootingRec::to_json).collect()),
    );
    check("piles", arr(mf::read_piles(&mut w, None).expect("piles").iter().map(mf::PileRec::to_json).collect()));
    check("pilesStorey", arr(mf::read_piles(&mut w, Some(st)).expect("piles").iter().map(mf::PileRec::to_json).collect()));
    assert!(bad.is_empty(), "{} differences: {:#?}", bad.len(), bad);
}
/// an id no level has
fn w_none(_st: &cc_io_ifc::model::Id) -> cc_io_ifc::model::Id {
    999_999.0
}
