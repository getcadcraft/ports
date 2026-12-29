//! select-filter.js `filterMembers` and `combine` of 0.17.0 against the JS under node, on a model made with the model's own operations (3 columns, 4 beams and
//! a brace of several profiles, materials and phases, three connections, two locked members) built and marked: 153 filters over 50 criteria, hidden phases,
//! a selection to look in, with and without the build and marks, and the five ways of combining. Oracle: `DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import
//! ./reg.mjs o_select_filter.mjs ../data/select_filter_oracle.json` in tests/oracle_js.

mod common;
use cc_detail::build::build_017;
use cc_detail::marks::mark_parts_kept;
use cc_detail::model::{Model, starter_state};
use cc_detail::select_filter::{FilterOpts, combine, filter_members};
use common::{arr, deq};
use serde_json::{Value, json};
use std::collections::HashSet;

#[test]
fn members_are_picked_by_properties() {
    let o: Value = serde_json::from_str(include_str!("data/select_filter_oracle.json")).unwrap_or(Value::Null);
    let mut m = Model::new(starter_state("S"));
    for op in arr(&o["ops"]) {
        let a = arr(&op);
        let name = a[0].as_str().unwrap_or("").to_string();
        let args: Vec<Value> = a.iter().skip(1).cloned().collect();
        let n2 = name.clone();
        m.change(&name, move |tx| tx.call(&n2, &args)).expect(&name);
    }
    let state = m.state.to_value();
    let built = build_017(&m.state).expect("build");
    let marks = mark_parts_kept(&built, 1.0, true, &[]);
    let (mut nonempty, mut nulls, mut by_mark, mut by_len) = (0, 0, 0, 0);
    for (i, c) in arr(&o["cases"]).iter().enumerate() {
        let within: Option<HashSet<String>> =
            c["within"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        let use_built = c["useBuilt"] == json!(true);
        let opts = FilterOpts {
            built: use_built.then_some(&built),
            marks: use_built.then_some(&marks),
            hidden: arr(&c["hidden"]).iter().filter_map(Value::as_f64).collect(),
            within: within.as_ref(),
        };
        let got = filter_members(&state, &c["crit"], &opts).map(|v| Value::Array(v.iter().map(|x| x["id"].clone()).collect()));
        let want = if c["r"].is_null() { None } else { Some(c["r"].clone()) };
        assert_eq!(got, want, "case {i}: {}", c["crit"]);
        match &got {
            None => nulls += 1,
            Some(v) if !arr(v).is_empty() => {
                nonempty += 1;
                if c["crit"].get("mark").is_some() && use_built {
                    by_mark += 1;
                }
                if c["crit"].get("min").is_some() || c["crit"].get("max").is_some() {
                    by_len += 1;
                }
            }
            _ => {}
        }
    }
    assert!(nonempty > 60 && nulls > 10 && by_mark > 3 && by_len > 3, "{nonempty} {nulls} {by_mark} {by_len}");
    let sel = arr(&o["sel"]);
    let found: Vec<Value> = arr(&o["found"])
        .iter()
        .map(|id| state["members"].as_array().and_then(|l| l.iter().find(|x| x["id"] == *id)).cloned().unwrap_or(Value::Null))
        .collect();
    for c in arr(&o["combines"]) {
        let mode = c["mode"].as_str().unwrap_or("");
        let cur: &[Value] = if c.get("empty").is_some() { &[] } else { &sel };
        let fnd: &[Value] = if c.get("none").is_some() { &[] } else { &found };
        deq(&Value::Array(combine(cur, fnd, mode)), &c["r"], &format!("combine {mode}"));
    }
}
