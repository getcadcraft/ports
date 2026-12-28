//! cut-priority.js (draw/cut_priority.rs): the readers and the three write ops. Expected values come from the JavaScript (BimCraft
//! 0.17.0), recorded in data/cut_priority_oracle.json by:
//!   node tests/cut_priority_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::draw::cut_priority as cp;
use cc_bim::draw::writer::W;
use common_e::{f, load, read_op, run_op};
use serde_json::{Map, Value as J, json};

fn text(d: &J, op: &J) -> String {
    d["texts"][op["text"].as_str().unwrap()].as_str().unwrap().to_string()
}
fn obj(pairs: &[(f64, f64)]) -> J {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(format!("{k}"), json!(v));
    }
    J::Object(m)
}
fn cats(c: &[(&str, f64)]) -> J {
    let mut m = Map::new();
    for (k, v) in c {
        m.insert((*k).to_string(), json!(v));
    }
    J::Object(m)
}

#[test]
fn the_readers() {
    let d = load("cut_priority_oracle.json");
    let mut seen = 0;
    for op in d["reads"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap().to_string();
        let kb = op["keyBase"].as_f64().unwrap_or(0.0);
        let tid = op["tid"].as_f64().unwrap_or(0.0);
        read_op(text(&d, op), op, |w: &mut W<'_>| {
            seen += 1;
            Ok(if name.starts_with("readCategoryTable") {
                cats(&cp::read_category_table(w)?)
            } else if name.starts_with("readOwnPriorities") {
                json!(cp::read_own_priorities(w)?.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())
            } else if name.starts_with("typeOfMap") {
                json!(cp::type_of_map(w)?.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())
            } else if name.starts_with("readTypePriority") {
                json!(cp::read_type_priority(w, tid)?)
            } else {
                let r = cp::read_cut_priorities(w, kb)?;
                json!({ "own": obj(&r.own), "typeOf": obj(&r.type_of), "types": obj(&r.types), "cats": cats(&r.cats) })
            })
        });
    }
    assert!(seen > 30);
}

#[test]
fn the_write_ops() {
    let d = load("cut_priority_oracle.json");
    let mut threw = 0;
    for op in d["ops"].as_array().unwrap() {
        if op["name"] == "x" {
            // the JS refused before running (a value the field never lets through)
            threw += 1;
            let n = op["n"].as_f64();
            let mut api = common_e::open(text(&d, op));
            let mut w = W::new(&mut api).unwrap();
            let r = match op["kind"].as_str().unwrap() {
                "own" => cp::set_cut_priority(&mut w, &[f(&op["list"][0])], n).map(|_| ()),
                _ => cp::set_type_priority(&mut w, f(&op["tid"]), n).map(|_| ()),
            };
            assert_eq!(r.unwrap_err().0, op["threw"].as_str().unwrap(), "{op}");
            continue;
        }
        threw += usize::from(op["threw"].is_string());
        let n = op["n"].as_f64();
        run_op(text(&d, op), op, |w: &mut W<'_>| match op["kind"].as_str().unwrap() {
            "own" => {
                let list: Vec<f64> = op["list"].as_array().unwrap().iter().map(f).collect();
                let done = cp::set_cut_priority(w, &list, n)?;
                Ok(json!({ "id": done.first(), "ids": done }))
            }
            "type" => {
                let t = f(&op["tid"]);
                cp::set_type_priority(w, t, n)?;
                Ok(json!({ "id": t, "ids": [t] }))
            }
            _ => {
                let table: HashMap<String, f64> =
                    op["table"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), f(v))).collect()).unwrap_or_default();
                let pj = cp::set_category(w, &table)?;
                Ok(json!({ "id": pj, "ids": [pj] }))
            }
        });
    }
    assert!(threw >= 5);
}
