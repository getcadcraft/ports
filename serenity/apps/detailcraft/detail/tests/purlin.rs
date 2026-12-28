//! purlin.js crossings against the JS run under node. Oracle data: tests/data/purlin_oracle.json, made with
//! `node --import ./reg.mjs o_purlin.mjs purlin_oracle.json` (o_purlin.mjs imports purlin.js of DetailCraft 0.17.0 and runs `purlinCrossings`,
//! `freeCrossings` and `similarCrossings` on a flat roof of rafters with channel and tube purlins over them at several heights and turns, one
//! along a rafter, one on a slope, and a sloped roof with turned tubes).

use cc_detail::purlin::{PurlinCrossing, free_crossings, purlin_crossings, similar_crossings};
use cc_detail::state::Mem;
use serde_json::Value;

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn same(got: &[PurlinCrossing], want: &Value, name: &str) {
    let w = arr(want);
    assert_eq!(got.len(), w.len(), "{name}");
    for (g, w) in got.iter().zip(&w) {
        assert_eq!(g.purlin, w["purlin"].as_str().unwrap_or(""), "{name}");
        assert_eq!(g.support, w["support"].as_str().unwrap_or(""), "{name}");
        let gap = w["gap"].as_f64().unwrap_or(f64::NAN);
        assert!((g.gap - gap).abs() <= 1e-9 * (1.0 + gap.abs()), "{name}: gap {} {gap}", g.gap);
    }
}

#[test]
fn purlins_over_beams() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/purlin_oracle.json")).ok().map(|v| arr(&v)).unwrap_or_default();
    assert_eq!(all.len(), 2);
    let mut found = 0;
    for c in &all {
        let ms: Vec<Mem> = arr(&c["state"]["members"]).iter().map(Mem::from_value).collect();
        let cleats: Vec<(String, String)> = arr(&c["state"]["connections"])
            .iter()
            .filter(|k| k["type"] == "purlin")
            .map(|k| (k["purlin"].as_str().unwrap_or("").to_string(), k["support"].as_str().unwrap_or("").to_string()))
            .collect();
        let ids: Vec<String> = arr(&c["ids"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        same(&purlin_crossings(&ms, &[], None), &c["all"], "all");
        same(&purlin_crossings(&ms, &[], Some(&ids)), &c["some"], "some");
        same(&free_crossings(&ms, &[], &cleats, None), &c["free"], "free");
        same(&free_crossings(&ms, &[], &cleats, Some(&ids)), &c["freeIds"], "freeIds");
        let src = &c["simsrc"];
        same(
            &similar_crossings(&ms, &[], &cleats, src["purlin"].as_str().unwrap_or(""), src["support"].as_str().unwrap_or("")),
            &c["sim"],
            "sim",
        );
        found += arr(&c["all"]).len();
    }
    assert!(found >= 15, "{found}");
}
