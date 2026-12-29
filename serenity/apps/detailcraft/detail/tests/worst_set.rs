//! foundation.js `worstSet` of 0.17.0 against the JS under node: five footings (sizes, concretes, one f'c that cannot be read), eight groups of load sets (service
//! and strength, tilted, lifting the footing, tied, one set, none), five soils, both kinds. Oracle: `DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import
//! ./reg.mjs o_worstset.mjs ../data/worstset_oracle.json` in tests/oracle_js.

mod common;
use cc_detail::foundation_worst::worst_set;
use cc_detail::rebar::clean_footing;
use common::arr;
use serde_json::{Value, json};

#[test]
fn the_worst_set_of_loads() {
    let o: Value = serde_json::from_str(include_str!("data/worstset_oracle.json")).unwrap_or(Value::Null);
    let footings: Vec<_> = arr(&o["footings"]).iter().map(|f| clean_footing(f).expect("footing")).collect();
    let sets = arr(&o["setsList"]);
    let soils = arr(&o["soils"]);
    let (mut worst_ix, mut uplifted) = (std::collections::HashSet::new(), 0);
    for (n, c) in arr(&o["cases"]).iter().enumerate() {
        let f = &footings[c["f"].as_u64().unwrap_or(0) as usize];
        let group = arr(&sets[c["sets"].as_u64().unwrap_or(0) as usize]);
        let soil = &soils[c["soil"].as_u64().unwrap_or(0) as usize];
        let soil = if soil == &json!("@undef") { None } else { Some(soil) };
        let got = worst_set(f, &group, soil, c["kind"].as_str().unwrap_or(""));
        assert_eq!(got.i, c["r"]["i"].as_i64().unwrap_or(-9), "case {n}: {c}");
        assert_eq!(json!(got.uplift), c["r"]["uplift"], "case {n} uplift");
        worst_ix.insert(got.i);
        if !got.uplift.is_empty() {
            uplifted += 1;
        }
    }
    assert!(worst_ix.len() >= 3 && uplifted > 5, "{worst_ix:?} {uplifted}");
}
