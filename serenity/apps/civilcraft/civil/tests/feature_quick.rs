//! feature-quick.js and the 0.17 additions of feature-templates.js (cleanRanges, cleanFeatureTemplate) against the modules run under Node.
//! Oracle: `node --import <stub for delaunator and robust-predicates> scratch/fq_oracle.mjs > tests/data/feature_quick_oracle.json`
//! (the project is a stub with `state`, `refPoints` and `featureTemplateRig`; elements are polylines).
mod oracle_util;
use cc_civil::alignment::{Pi, build_alignment};
use cc_civil::feature_quick::*;
use cc_civil::feature_templates_17::Rig;
use cc_civil::feature_templates_17::*;
use cc_civil::geo::P3;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::sync::Arc;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/feature_quick_oracle.json")).unwrap_or(Value::Null)
}
struct Env {
    state: Value,
    lines: Value,
    rig_ok: bool,
    pis: Vec<Pi>,
}
impl QuickEnv for Env {
    fn state(&self) -> &Value {
        &self.state
    }
    fn ref_points(&self, id: &str) -> Vec<P3> {
        self.lines[id]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|p| P3 {
                x: p["x"].as_f64().unwrap_or(f64::NAN),
                y: p["y"].as_f64().unwrap_or(f64::NAN),
                z: p["z"].as_f64().unwrap_or(f64::NAN),
            })
            .collect()
    }
    fn feature_template_rig(&mut self, _ft: &Value) -> Rig {
        if self.rig_ok {
            Rig {
                ok: true,
                problems: Vec::new(),
                al: Some(Arc::new(build_alignment(&self.pis, 0.0))),
                prof: None,
                asm: None,
                length: 0.0,
                line: Value::Null,
            }
        } else {
            Rig { ok: false, problems: vec!["bad rig".to_string()], al: None, prof: None, asm: None, length: 0.0, line: Value::Null }
        }
    }
}
fn env(o: &Value, units: &str, rig_ok: bool, pis: Option<&Value>) -> Env {
    let mut state = o["state"].clone();
    state["units"] = json!(units);
    let pis: Vec<Pi> = match pis {
        Some(p) => p
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|q| Pi {
                x: q["x"].as_f64().unwrap_or(0.0),
                y: q["y"].as_f64().unwrap_or(0.0),
                r: q["r"].as_f64().unwrap_or(0.0),
                ..Pi::default()
            })
            .collect(),
        None => vec![Pi { x: 0.0, y: 0.0, ..Pi::default() }, Pi { x: 200.0, y: 0.0, ..Pi::default() }],
    };
    Env { state, lines: o["line"].clone(), rig_ok, pis }
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().cloned().unwrap_or_default().iter().map(|s| s.as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn outside_boundaries_and_quick_templates_match_the_javascript() {
    let o = oracle();
    for row in o["ob"].as_array().cloned().unwrap_or_default() {
        let e = env(&o, row[0].as_str().unwrap_or("ft"), true, None);
        assert_same(&row[2], &outside_boundary(&e, &strs(&row[1])), &format!("outsideBoundary {}", row[1]));
    }
    for row in o["qt"].as_array().cloned().unwrap_or_default() {
        let bad = row[4]["bad"].is_number();
        let mut e = env(&o, row[0].as_str().unwrap_or("ft"), !bad, row[4].get("pis"));
        let got = quick_template(&mut e, row[1].as_str().unwrap_or(""), &strs(&row[2]), row[3].as_str().unwrap_or(""));
        assert_same(&row[5], &got, &format!("quickTemplate {} {}", row[1], row[2]));
    }
    let e = env(&o, "ft", true, None);
    let names: Vec<Value> = ["f1", "f2", "f7", "a1", "zz"].iter().map(|id| json!(element_name(&e, id))).collect();
    assert_same(&o["misc"]["names"], &Value::Array(names), "elementName");
    let tpls = [
        Value::Null,
        json!({}),
        json!({ "points": [] }),
        o["state"]["templates"][0].clone(),
        o["state"]["templates"][3].clone(),
        json!({ "points": [{ "top": true, "kind": "tie", "code": "X" }] }),
        json!({ "points": [{ "top": true, "kind": "slope", "code": "A" }, { "top": false, "kind": "slope", "code": "B" }] }),
    ];
    let got: Vec<Value> = tpls.iter().map(|t| outermost_top(if t.is_null() { None } else { Some(t) }).unwrap_or(Value::Null)).collect();
    assert_same(&o["misc"]["top"], &Value::Array(got), "outermostTop");
}

#[test]
fn feature_template_records_of_0_17_match_the_javascript() {
    let o = oracle();
    let ins = o["misc"]["rangesIn"].as_array().cloned().unwrap_or_default();
    for (i, inp) in ins.iter().enumerate() {
        let list =
            if inp["repeat"].is_number() { json!(vec![json!({ "code": "EP", "from": 0, "to": 1, "off": 1 }); 100]) } else { inp.clone() };
        let got = clean_ranges(if list.is_null() { None } else { Some(&list) });
        assert_same(&o["misc"]["ranges"][i], &Value::Array(got), &format!("cleanRanges {i}"));
    }
    for row in o["misc"]["fts"].as_array().cloned().unwrap_or_default() {
        let inp = if row[0].is_null() { None } else { Some(&row[0]) };
        // Node has no catalog: the JS gives the key where the Rust catalog gives the sentence
        let words = |v: &Value| {
            let mut v = v.clone();
            if v["name"] == json!("ft.name.default") {
                v["name"] = json!(cc_civil::i18n::t("ft.name.default", &[]));
            }
            v
        };
        assert_same(
            &words(&row[1]),
            &clean_feature_template_17(inp, false).unwrap_or(Value::Null),
            &format!("cleanFeatureTemplate {}", row[0]),
        );
        assert_same(
            &words(&row[2]),
            &clean_feature_template_17(inp, true).unwrap_or(Value::Null),
            &format!("cleanFeatureTemplate draft {}", row[0]),
        );
    }
    assert_eq!((just("m"), just("ft"), MAX_KEYS, MAX_RANGES), (0.02, 0.05, 200, 40));
}
