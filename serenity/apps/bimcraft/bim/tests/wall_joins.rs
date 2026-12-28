//! joins-model.js, the record and rules (draw/joins_model.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/wall_joins_oracle.json by:
//!   node tests/wall_joins_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::joins_model as jm;
use cc_bim::draw::writer::W;
use common_e::{close, load, read_op, run_op};
use serde_json::{Value as J, json};

fn joins_json(l: &[jm::Join]) -> J {
    J::Array(l.iter().map(|j| json!({ "a": j.a, "b": j.b, "wins": j.wins })).collect())
}
fn joins_of(v: &J) -> Vec<jm::Join> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|j| jm::Join {
            a: j["a"].as_str().unwrap().into(),
            b: j["b"].as_str().unwrap().into(),
            wins: j["wins"].as_str().unwrap().into(),
        })
        .collect()
}
fn pairs(v: &J) -> Vec<(String, String)> {
    v.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_str().unwrap().to_string())).collect()
}
fn el(v: &J) -> Option<jm::JoinElement> {
    if v.is_null() {
        return None;
    }
    let kind = ["wall", "floor", "column", "beam"].into_iter().find(|k| *k == v["kind"].as_str().unwrap()).unwrap();
    Some(jm::JoinElement { id: 0.0, guid: v["guid"].as_str().unwrap().into(), kind, name: String::new() })
}

#[test]
fn the_record_and_the_rules() {
    let d = load("wall_joins_oracle.json");
    let texts = d["texts"].as_object().unwrap();
    let mut elements = 0;
    for op in d["reads"].as_array().unwrap() {
        let text = texts[op["text"].as_str().unwrap()].as_str().unwrap().to_string();
        let name = op["name"].as_str().unwrap().to_string();
        read_op(text, op, |w: &mut W<'_>| {
            if name.starts_with("readJoins") {
                return Ok(joins_json(&jm::read_joins(w)?));
            }
            let list = jm::join_elements(w)?;
            elements += list.len();
            Ok(J::Array(list.iter().map(|e| json!({ "id": e.id, "guid": e.guid, "kind": e.kind, "name": e.name })).collect()))
        });
    }
    assert!(elements >= 20);
    for e in d["cases"].as_array().unwrap() {
        let got = match jm::allowed(el(&e["x"]).as_ref(), el(&e["y"]).as_ref()) {
            Ok(()) => json!({ "ok": null }),
            Err(k) => json!({ "threw": k }),
        };
        close(&got, &e["out"], "allowed");
    }
    let mut threw = 0;
    for op in d["ops"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap().to_string();
        threw += usize::from(op["threw"].is_string());
        let text = texts[op["text"].as_str().unwrap()].as_str().unwrap().to_string();
        run_op(text, op, |w: &mut W<'_>| {
            if name.starts_with("writeJoins") {
                jm::write_joins(w, &joins_of(&op["list"]))?;
                return Ok(json!({ "ok": 1 }));
            }
            let p = pairs(&op["pairs"]);
            if name.starts_with("removeJoins") {
                return Ok(json!({ "n": jm::remove_joins(w, &p)? }));
            }
            if name.ends_with("twice") {
                jm::switch_joins(w, &p)?;
                let back: Vec<(String, String)> = p.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
                return Ok(json!({ "n": jm::switch_joins(w, &back)? }));
            }
            Ok(json!({ "n": jm::switch_joins(w, &p)? }))
        });
    }
    assert!(threw >= 4);
    let l = jm::Join { a: "a".into(), b: "b".into(), wins: "a".into() };
    assert_eq!(jm::loser_of(&l), "b");
    assert_eq!(jm::loser_of(&jm::Join { wins: "b".into(), ..l.clone() }), "a");
    assert!(jm::same_pair(&l, "b", "a") && !jm::same_pair(&l, "a", "c"));
}
