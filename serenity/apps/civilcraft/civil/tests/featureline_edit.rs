//! featureline-edit.js (0.17.0) against the module run under Node.
//! Oracle: `node scratch/fe_oracle.mjs > tests/data/featureline_edit_oracle.json` (crossings, reverse, break, trim, extend, join,
//! flatten and elevation points on lines, arcs, closed outlines and hostile inputs; features are the JS objects).
mod oracle_util;
use cc_civil::featureline_edit::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/featureline_edit_oracle.json")).unwrap_or(Value::Null)
}
fn f<'a>(o: &'a Value, k: &str) -> &'a Value {
    if o["F"].get(k).is_some() { &o["F"][k] } else { &o["tails"][k] }
}

#[test]
fn crossings_reverse_break_and_elevations_match_the_javascript() {
    let o = oracle();
    for row in o["crossings"].as_array().cloned().unwrap_or_default() {
        let (a, b) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or(""));
        let fa = if a == "empty" { json!({ "pts": [] }) } else { f(&o, a).clone() };
        let got: Vec<Value> = crossings(&fa, f(&o, b)).iter().map(Crossing::to_value).collect();
        assert_same(&row[2], &Value::Array(got), &format!("crossings {a} {b}"));
    }
    for (k, want) in o["reverse"].as_object().cloned().unwrap_or_default() {
        let src = if k == "one" { json!({ "pts": [{ "x": 1, "y": 2, "z": 3 }] }) } else { o["F"][&k].clone() };
        assert_same(&want, &reverse_feature(&src), &format!("reverse {k}"));
    }
    for row in o["brk"].as_array().cloned().unwrap_or_default() {
        let k = row[0].as_str().unwrap_or("");
        let got = break_feature(&o["F"][k], row[1].as_f64().unwrap_or(f64::NAN)).map_or(Value::Null, Value::Array);
        assert_same(&row[2], &got, &format!("break {k} {}", row[1]));
    }
    for row in o["flat"].as_array().cloned().unwrap_or_default() {
        let k = row[0].as_str().unwrap_or("");
        let to = if row[1] == json!("NaN") {
            json!(f64::NAN)
        } else if row[1].is_null() {
            Value::Null
        } else {
            row[1].clone()
        };
        let got = flatten_elevations(&o["F"][k], &to, row[2].as_f64(), row[3].as_f64());
        assert_same(&row[4], &got, &format!("flatten {k} {}", row[1]));
    }
    for row in o["elev"].as_array().cloned().unwrap_or_default() {
        let k = row[0].as_str().unwrap_or("");
        assert_same(
            &row[2],
            &add_elevation_point(&o["F"][k], row[1].as_f64().unwrap_or(f64::NAN)),
            &format!("elevation point {k} {}", row[1]),
        );
    }
}

#[test]
fn trim_extend_and_join_match_the_javascript() {
    let o = oracle();
    for row in o["trim"].as_array().cloned().unwrap_or_default() {
        let (a, b) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or(""));
        let pick = (row[2].as_f64().unwrap_or(0.0), row[3].as_f64().unwrap_or(0.0));
        let got = if a == "null" { trim_feature(None, Some(f(&o, b)), pick) } else { trim_feature(Some(f(&o, a)), Some(f(&o, b)), pick) };
        assert_same(&row[4], &got, &format!("trim {a} {b} {pick:?}"));
    }
    assert_same(&o["trimSame"], &trim_feature(Some(f(&o, "h")), Some(f(&o, "h")), (1.0, 1.0)), "trim same");
    for row in o["ext"].as_array().cloned().unwrap_or_default() {
        let (a, b) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or(""));
        let pick = (row[2].as_f64().unwrap_or(0.0), row[3].as_f64().unwrap_or(0.0));
        let got =
            if a == "null" { extend_feature(None, Some(f(&o, b)), pick) } else { extend_feature(Some(f(&o, a)), Some(f(&o, b)), pick) };
        assert_same(&row[4], &got, &format!("extend {a} {b} {pick:?}"));
    }
    assert_same(&o["extSame"], &extend_feature(Some(f(&o, "h")), Some(f(&o, "h")), (1.0, 1.0)), "extend same");
    for row in o["join"].as_array().cloned().unwrap_or_default() {
        let (a, b) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or(""));
        let got = join_features(Some(f(&o, a)), Some(f(&o, b)), row[2].as_f64().unwrap_or(1e-3));
        assert_same(&row[3], &got, &format!("join {a} {b}"));
    }
    assert_same(&o["joinNull"], &join_features(None, Some(f(&o, "h")), 1e-3), "join null");
    assert_same(&o["joinSame"], &join_features(Some(f(&o, "h")), Some(f(&o, "h")), 1e-3), "join same");
}
