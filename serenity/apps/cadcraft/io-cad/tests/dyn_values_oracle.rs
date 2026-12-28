//! dyn_values.rs (dyn-values.js; CadCraft 0.17.0) against the JavaScript. `tests/data/dyn_values_oracle.json`: `node dv_oracle.mjs`
//! (a drawing with a dynamic block whose objects are built with the app's BitWriter, loaded in the app's own Doc; parameter lists,
//! value changes in sequences, flips, grips, preview blocks and their purge; every expected value is what dyn-values.js returned).
mod h3common;
use cc_cad::{Doc, Entity};
use cc_geom::P2;
use cc_io_cad::dyn_values::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn load(input: &Value) -> Doc {
    let mut d = Doc::new();
    d.load(input);
    d
}
fn ids(d: &Doc) -> Vec<u64> {
    d.entities().filter_map(|e| e.id).collect()
}
/// The entity as the JS dumps it: no `key`, a null colour left out on both sides.
fn ent(e: &Entity) -> Value {
    let mut v = e.to_value();
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        if o.get("color") == Some(&Value::Null) {
            o.remove("color");
        }
    }
    v
}
fn want_ent(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        if o.get("color") == Some(&Value::Null) {
            o.remove("color");
        }
    }
    v
}
fn blocks(d: &Doc) -> Value {
    Value::Array(
        d.blocks
            .values()
            .map(|b| {
                let ents: Vec<Value> = b
                    .entities
                    .iter()
                    .map(|e| {
                        let mut v = e.to_value();
                        if let Some(o) = v.as_object_mut() {
                            o.remove("id");
                            o.remove("key");
                            if o.get("color") == Some(&Value::Null) {
                                o.remove("color");
                            }
                        }
                        v
                    })
                    .collect();
                let mut o = json!({ "name": b.name, "base": { "x": b.base.x, "y": b.base.y }, "entities": ents });
                if let Some(a) = &b.attdefs {
                    o["attdefs"] = Value::Array(a.clone());
                }
                if let Some(x) = &b.dyn_ {
                    o["dyn"] = x.clone();
                }
                o
            })
            .collect(),
    )
}
fn want_blocks(v: &Value) -> Value {
    Value::Array(
        v.as_array()
            .unwrap()
            .iter()
            .map(|b| {
                let mut b = b.clone();
                if let Some(es) = b.get_mut("entities").and_then(Value::as_array_mut) {
                    for e in es {
                        if let Some(o) = e.as_object_mut()
                            && o.get("color") == Some(&Value::Null)
                        {
                            o.remove("color");
                        }
                    }
                }
                b
            })
            .collect(),
    )
}
fn res(r: &SetDyn) -> Value {
    match r {
        SetDyn::Ok { block, same } => {
            if *same {
                json!({ "ok": true, "block": block, "same": true })
            } else {
                json!({ "ok": true, "block": block })
            }
        }
        SetDyn::Err(e) => json!({ "error": e }),
    }
}
fn changes(v: &Value) -> Vec<(String, f64)> {
    v.as_object().unwrap().iter().map(|(k, x)| (k.clone(), fl(x))).collect()
}

#[test]
fn dyn_values_against_js() {
    let top: Value = serde_json::from_str(include_str!("data/dyn_values_oracle.json")).unwrap();
    let inputs = top["inputs"].as_array().unwrap();
    let cases = top["cases"].as_array().unwrap();
    assert!(cases.len() > 100);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let at = format!("#{n} {name}");
        let input = &inputs[c["input"].as_u64().unwrap() as usize];
        let mut d = load(input);
        let all_ids = ids(&d);
        match name {
            "modelOf" => {
                let def = d.blocks.get("DEF").unwrap();
                let m = dyn_model_of(&d, def).unwrap();
                let got = json!({ "spec": m.spec.to_value(), "params": m.model.params, "acts": m.model.acts });
                same(&got, &c["out"], &at);
            }
            "refParams" => {
                let id = all_ids[all_ids.iter().position(|i| Some(*i) == c["ref"].as_u64()).unwrap_or(0)];
                let got = dyn_ref_params(&d, d.get(id).unwrap()).map_or(Value::Null, Value::Array);
                same(&got, &c["out"], &at);
            }
            "gripActions" => {
                let id = c["ref"].as_u64().unwrap();
                let got = dyn_grip_actions(&d, d.get(id).unwrap());
                same(&json!(got), &c["out"], &at);
            }
            "setValues" => {
                let id = c["ref"].as_u64().unwrap();
                for (i, ch) in c["seq"].as_array().unwrap().iter().enumerate() {
                    let r = set_dyn_values(&mut d, id, &changes(ch));
                    same(&res(&r), &c["res"][i], &format!("{at} step {i}"));
                }
                same(&ent(d.get(id).unwrap()), &want_ent(&c["ref_after"]), &format!("{at} ref"));
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
                let got = dyn_ref_params(&d, d.get(id).unwrap()).map_or(Value::Null, Value::Array);
                same(&got, &c["params"], &format!("{at} params"));
            }
            "setValues2" => {
                let refs: Vec<u64> = c["refs"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
                let r1 = set_dyn_values(&mut d, refs[0], &changes(&json!({"D10": 14})));
                let r2 = set_dyn_values(&mut d, refs[1], &changes(&json!({"D10": 14})));
                same(&json!([res(&r1), res(&r2)]), &c["res"], &at);
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
                same(
                    &json!([ent(d.get(refs[0]).unwrap()), ent(d.get(refs[1]).unwrap())]),
                    &json!([want_ent(&c["e"][0]), want_ent(&c["e"][1])]),
                    &format!("{at} refs"),
                );
            }
            "setValuesPlain" => {
                let id = c["ref"].as_u64().unwrap();
                let r = set_dyn_values(&mut d, id, &changes(&json!({"D10": 1})));
                same(&res(&r), &c["res"], &at);
            }
            "setValuesChanged" => {
                let id = c["ref"].as_u64().unwrap();
                let mut b = d.blocks.get("DEF").cloned().unwrap();
                let mut es: Vec<Entity> = b.entities.iter().cloned().collect();
                es.pop();
                b.entities = es.into();
                d.blocks.insert("DEF".to_string(), b);
                let r = set_dyn_values(&mut d, id, &changes(&json!({"D10": 14})));
                same(&res(&r), &c["res"], &at);
            }
            "flip" => {
                let id = c["ref"].as_u64().unwrap();
                let r = dyn_flip(&mut d, id, fl(&c["node"]));
                same(&res(&r), &c["res"], &at);
                same(&ent(d.get(id).unwrap()), &want_ent(&c["ref_after"]), &format!("{at} ref"));
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
            }
            "flip2" => {
                let id = c["ref"].as_u64().unwrap();
                let r1 = dyn_flip(&mut d, id, 13.0);
                let r2 = dyn_flip(&mut d, id, 13.0);
                same(&json!([res(&r1), res(&r2)]), &c["res"], &at);
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
            }
            "gripTo" => {
                let id = c["ref"].as_u64().unwrap();
                let e = d.get(id).cloned().unwrap();
                let to = P2::new(fl(&c["to"]["x"]), fl(&c["to"]["y"]));
                let r = dyn_grip_to(&mut d, &e, c["key"].as_str().unwrap(), to);
                same(&r.as_ref().map_or(Value::Null, ent), &want_ent(&c["out"]), &format!("{at} {}", c["key"]));
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
            }
            "purge" => {
                let id = all_ids[0];
                for to in [(118.0, 62.0), (140.0, 90.0)] {
                    let e = d.get(id).cloned().unwrap();
                    dyn_grip_to(&mut d, &e, "dyn:10:p2", P2::new(to.0, to.1));
                }
                same(&blocks(&d), &want_blocks(&c["before"]), &format!("{at} before"));
                purge_dyn_previews(&mut d);
                same(&blocks(&d), &want_blocks(&c["after"]), &format!("{at} after"));
            }
            "purgeThenSet" => {
                let id = all_ids[0];
                for to in [(118.0, 62.0), (140.0, 90.0)] {
                    let e = d.get(id).cloned().unwrap();
                    dyn_grip_to(&mut d, &e, "dyn:10:p2", P2::new(to.0, to.1));
                }
                let r = set_dyn_values(&mut d, id, &changes(&json!({"D10": 14})));
                same(&res(&r), &c["res"], &at);
                same(&blocks(&d), &want_blocks(&c["blocks"]), &format!("{at} blocks"));
            }
            other => panic!("{other}"),
        }
    }
}
