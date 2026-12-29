//! line-limits.js (cleanPlace, cleanTie, cleanLimits, cleanRuled), offset-alignment.js `cleanOffsetAlignment` (lim, tie, stn, stroke,
//! style), featureline.js `cleanFeature` (shape, was, style, shared, link, ruled, slopeFrom, src) and feature-groups.js `cleanGroup`
//! (intersection corridors) of 0.17.0 against the modules run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs cl17_oracle.mjs > ../data/clean17_oracle.json` from `tests/oracle_js_w4_v4`
//! (inputs of every kind, hostile ones too; the long `def` of one group is recreated here: its length is in the oracle).
mod oracle_util;
use cc_civil::{feature_groups, featureline, line_limits, offset_alignment};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/clean17_oracle.json")).unwrap_or(Value::Null)
}
fn input(v: &Value) -> Option<Value> {
    (v != &json!("$undef")).then(|| v.clone())
}
fn rows(o: &Value, k: &str) -> Vec<Value> {
    o[k].as_array().cloned().unwrap_or_default()
}
fn or_null(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

#[test]
fn places_ties_limits_and_ruled_ends_match_the_javascript() {
    let o = oracle();
    for r in rows(&o, "place") {
        let i = input(&r["in"]);
        assert_same(&r["out"], &or_null(line_limits::clean_place(i.as_ref())), &format!("place {}", r["in"]));
    }
    for r in rows(&o, "tie") {
        assert_same(&r["out"], &or_null(line_limits::clean_tie(Some(&r["in"]))), &format!("tie {}", r["in"]));
    }
    for r in rows(&o, "limits") {
        assert_same(&r["out"], &or_null(line_limits::clean_limits(Some(&r["in"]))), &format!("limits {}", r["in"]));
    }
    for r in rows(&o, "ruled") {
        assert_same(&r["out"], &or_null(line_limits::clean_ruled(Some(&r["in"]))), &format!("ruled {}", r["in"]));
    }
}

#[test]
fn offset_alignments_features_and_groups_match_the_javascript() {
    let o = oracle();
    for r in rows(&o, "offset") {
        let got = or_null(offset_alignment::clean_offset_alignment(Some(&r["in"])));
        assert_same(&r["out"], &got, &format!("offset {}", r["in"]));
    }
    for r in rows(&o, "feature") {
        let got = or_null(featureline::clean_feature_value(&r["in"], "m"));
        assert_same(&r["out"], &got, &format!("feature {}", r["in"]));
    }
    for r in rows(&o, "group") {
        let mut i = r["in"].clone();
        if let Some(t) =
            i.pointer("/def/t").and_then(Value::as_str).and_then(|s| s.strip_prefix("$long:")).and_then(|n| n.parse::<usize>().ok())
        {
            i["def"]["t"] = json!("y".repeat(t));
        }
        let got = or_null(feature_groups::clean_group(Some(&i)));
        assert_same(&r["out"], &got, "group");
    }
}
