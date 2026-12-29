//! clash-fix.js of 0.17.0 (bolt clashes, the review of a clash check by assembly and cause, the fixes tried on a copy, and applying them) against the JS run
//! under node. Oracle data: tests/data/clash_fix_017_oracle.json, made with `node --import ./reg.mjs o_fix.mjs clash_fix_017_oracle.json` (o_fix.mjs imports model.js,
//! build.js, marks.js, clash.js and clash-fix.js of DetailCraft 0.17.0 and runs them on 18 small models: bare beam and brace ends, crossing braces, loose bolts).

mod common;

use cc_detail::build::build_017;
use cc_detail::clash::clash_check;
use cc_detail::clash_fix::{FClash, Fix, apply_fixes, bolt_clashes, fix_of, fixes_of, review_clashes};
use cc_detail::marks::mark_parts;
use cc_detail::model::{Model, read_model_json};
use common::{close, n};
use serde_json::Value;
use std::collections::HashMap;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: {} items vs {}", x.len(), y.len());
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"));
            }
        }
        (Value::Number(_), _) | (_, Value::Number(_)) => assert!(close(n(a), n(b)), "{path}: {a} vs {b}"),
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn clash_fixes_say_what_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/clash_fix_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert!(cases.len() >= 18, "{}", cases.len());
    let (mut fixes_seen, mut bolts_seen) = (0usize, 0usize);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        assert!(c.get("error").is_none(), "{name}: the JS failed: {}", c["error"]);
        let text = c["text"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(text) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        let marks = mark_parts(&built, 1.0, false);
        let cl = clash_check(&state, &built, 1.0, None).0;
        assert_eq!(cl.len() as u64, c["clashes"].as_u64().unwrap_or(0), "{name}: clashes");
        let bc = bolt_clashes(&state, &built, 1.0, None, None);
        let want_b = c["bolts"].as_array().cloned().unwrap_or_default();
        assert_eq!(bc.len(), want_b.len(), "{name}: bolt clashes");
        bolts_seen += bc.len();
        for (g, w) in bc.iter().zip(&want_b) {
            assert_eq!(g.bolt.map(|x| x as u64), w["bolt"].as_u64(), "{name}: bolt");
            assert_eq!(g.how, w["how"].as_str(), "{name}: how");
            assert_eq!(g.b_part, w["bPart"].as_str().unwrap_or(""), "{name}: bPart");
            assert_eq!(g.a_part.as_deref(), w["aPart"].as_str(), "{name}: aPart");
            assert!(close(g.depth, n(&w["depth"])), "{name}: bolt depth");
        }
        let mut all: Vec<FClash> = cl.iter().map(FClash::from).collect();
        all.extend(bc);
        let review = review_clashes(&state, &built, &marks, &HashMap::new(), &all, 1.0, 5.0);
        let want_g = c["groups"].as_array().cloned().unwrap_or_default();
        assert_eq!(review.groups.len(), want_g.len(), "{name}: groups");
        let mut places = Vec::new();
        for (g, w) in review.groups.iter().zip(&want_g) {
            assert_eq!(
                g.marks,
                w["marks"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect::<Vec<_>>(),
                "{name}: marks"
            );
            assert_eq!(g.cause, w["cause"].as_str().unwrap_or(""), "{name}: cause");
            assert_eq!(g.count as u64, w["count"].as_u64().unwrap_or(0), "{name}: count");
            assert!(close(g.depth, n(&w["depth"])), "{name}: depth");
            assert_eq!(serde_json::to_value(&g.parts).unwrap_or(Value::Null), w["parts"], "{name}: parts");
            for (x, y) in g.at.iter().zip(w["at"].as_array().cloned().unwrap_or_default()) {
                assert!(close(*x, n(&y)), "{name}: at");
            }
            let wp = w["places"].as_array().cloned().unwrap_or_default();
            assert_eq!(g.places.len(), wp.len(), "{name}: places");
            for (p, q) in g.places.iter().zip(&wp) {
                assert_eq!(serde_json::to_value(&p.asm).unwrap_or(Value::Null), q["asm"], "{name}: asm");
                assert_eq!(p.clashes.len() as u64, q["n"].as_u64().unwrap_or(0), "{name}: n");
                assert_eq!(p.cause, q["cause"].as_str().unwrap_or(""), "{name}: place cause");
                let causes: Vec<Value> = p.all.iter().map(|x| serde_json::json!([x.0.a_part, x.0.b_part, x.1.cause, x.0.depth])).collect();
                same(&Value::Array(causes), &q["causes"], &format!("{name}: causes"));
                let f = fix_of(&review, p).map_or(Value::Null, |f| f.j());
                same(&f, &q["fix"], &format!("{name}: fix"));
                places.push(p);
            }
        }
        let fixes = fixes_of(&review, &places);
        let want_f = c["fixes"].as_array().cloned().unwrap_or_default();
        same(&Value::Array(fixes.iter().map(Fix::j).collect()), &Value::Array(want_f.clone()), &format!("{name}: fixes"));
        fixes_seen += fixes.len();
        let mut m = Model::new(read_model_json(text).map(|x| x.0).unwrap_or_default());
        let r = m.change("fix", |tx| apply_fixes(tx, &fixes));
        assert_eq!(r.is_err(), !c["thrown"].is_null(), "{name}: thrown {r:?}");
        if c["thrown"].is_null() {
            let st = m.state.to_value();
            let members: Vec<Value> = st["members"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|x| serde_json::json!({ "id": x["id"], "start": x["start"], "end": x["end"], "holes": x["holes"] }))
                .collect();
            same(&Value::Array(members), &c["applied"]["members"], &format!("{name}: applied members"));
            same(&st["connections"], &c["applied"]["connections"], &format!("{name}: applied connections"));
        }
    }
    assert!(fixes_seen >= 5 && bolts_seen >= 5, "{fixes_seen} fixes, {bolts_seen} bolt clashes");
}
