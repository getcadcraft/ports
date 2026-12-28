//! rulesets.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node rs_oracle.mjs > tests/data/rulesets_oracle.json
//! (rule sets cleaned: rows without a source or in the wrong range dropped, duplicate materials, limits with and without a
//! source, ids, more rows than allowed; return periods, material n, the rainfall row for a duration inside, between and
//! outside the ranges; a rule set applied to a network's settings; the .ccrules.json file written and read; a rule set made
//! from a network). The file holds the inputs the script used.

mod oracle_util;
use cc_civil::rulesets as rs;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rulesets_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn cleaning_and_lookup() {
    let o = oracle();
    let sets = list(&o["in"]["sets"]);
    let clean: Vec<Value> = sets
        .iter()
        .map(|s| {
            let (r, d) = rs::clean_ruleset(s);
            json!({"rs": r, "dropped": d})
        })
        .collect();
    assert_same(&o["clean"], &Value::Array(clean), "clean");
    let set = &o["in"]["rs"];
    let rp = |v: &Value| json!(rs::return_periods(v));
    assert_same(
        &o["rp"],
        &json!([
            rp(set),
            rp(&Value::Null),
            rp(&json!({})),
            rp(&json!({"rainfall": [{"ret": 5}, {"ret": 1}, {"ret": 5}, {"ret": 20}, {"ret": 3}]}))
        ]),
        "return periods",
    );
    let n = |v: &Value, k: &str| rs::material_n(v, k);
    assert_same(
        &o["mat"],
        &json!([n(set, "pvc"), n(set, "conc"), n(set, "zz"), n(&Value::Null, "pvc"), n(&json!({"materials": [{"key": "q"}]}), "q")]),
        "material n",
    );
    let mut rf = Vec::new();
    for ret in [Some(10.0), Some(2.0), Some(100.0), Some(7.0), None] {
        for tc in [0.0, 3.0, 5.0, 30.0, 60.0, 61.0, 1440.0, 2000.0, f64::NAN] {
            rf.push(ret.and_then(|r| rs::rainfall_for(set, r, tc)).unwrap_or(Value::Null));
        }
    }
    assert_same(&o["rf"], &Value::Array(rf), "rainfall for");
    assert_same(
        &o["rf0"],
        &json!([rs::rainfall_for(&Value::Null, 10.0, 5.0), rs::rainfall_for(&json!({}), 10.0, 5.0)]),
        "rainfall for none",
    );
}

#[test]
fn applying_files_and_networks() {
    let o = oracle();
    let (set, hydro, rules, nolim) = (&o["in"]["rs"], &o["in"]["hydro"], &o["in"]["rules"], &o["in"]["nolim"]);
    let ap = |h: &Value, r: &Value, s: &Value, ret: Option<f64>| {
        let (a, b) = rs::apply_ruleset(h, r, s, ret);
        json!({"hydro": a, "rules": b})
    };
    let mut no_id = set.clone();
    if let Some(m) = no_id.as_object_mut() {
        m.remove("id");
    }
    let got = json!([
        ap(hydro, rules, set, Some(10.0)),
        ap(hydro, rules, set, Some(2.0)),
        ap(hydro, rules, set, Some(99.0)),
        ap(hydro, rules, nolim, Some(10.0)),
        ap(&json!({}), &json!({}), set, Some(100.0)),
        ap(hydro, rules, &json!({"rainfall": []}), Some(10.0)),
        ap(hydro, rules, &no_id, None),
        ap(hydro, rules, &json!({"limits": {"minDrop": 0.2}}), None)
    ]);
    assert_same(&o["apply"], &got, "apply");
    assert_same(&o["file"], &json!([rs::ruleset_file(&[set.clone(), nolim.clone()]), rs::ruleset_file(&[])]), "file");
    let read: Vec<Value> = list(&o["in"]["files"])
        .iter()
        .map(|f| {
            let (sets, notes) = rs::read_ruleset_file(f);
            if sets.len() > 10 { json!({"n": sets.len(), "notes": notes}) } else { json!({"rulesets": sets, "notes": notes}) }
        })
        .collect();
    assert_same(&o["read"], &Value::Array(read), "read");
    let nets: Vec<Value> = list(&o["in"]["nets"]).iter().map(|n| rs::rule_from_network(n, "Mine")).collect();
    assert_same(&o["net"], &Value::Array(nets), "from network");
    assert_same(&o["consts"], &json!([rs::RS_FORMAT, rs::RS_VERSION, rs::RS_EXT, rs::MAX_RULESETS, rs::MAX_ROWS, rs::MAX_MATS]), "consts");
}
