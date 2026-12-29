//! Doc undo of an erase puts the objects back in their draw-order place (doc.js ORS.4) — `tests/data/doc_order_oracle.json` came from
//! `node doc_order_oracle.mjs <0.17.0 app dir> > data/doc_order_oracle.json`: the draw order after every step of each script.
use cc_cad::doc::Doc;
use cc_cad::entity::Entity;
use serde_json::{Value, json};

#[test]
fn draw_order_after_undo_matches_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/doc_order_oracle.json")).unwrap();
    for (name, steps) in all.as_object().unwrap() {
        let mut doc = Doc::new();
        let mut mk = 0usize;
        for (i, s) in steps.as_array().unwrap().iter().enumerate() {
            let a = &s["a"];
            match s["op"].as_str().unwrap() {
                "add" => {
                    doc.change("add", |d| {
                        for i in 1..=a.as_u64().unwrap() {
                            d.add(Entity::from_value(&json!({"type":"line","layer":"0","x1":i,"y1":0,"x2":i,"y2":1})))?;
                        }
                        Ok(())
                    })
                    .unwrap();
                }
                "add1" => {
                    doc.change("add1", |d| {
                        d.add(Entity::from_value(&json!({"type":"line","layer":"0","x1":99,"y1":0,"x2":99,"y2":1}))).map(|_| ())
                    })
                    .unwrap();
                }
                "erase" => {
                    doc.change("erase", |d| {
                        for id in a.as_array().unwrap() {
                            d.remove(id.as_u64().unwrap())?;
                        }
                        Ok(())
                    })
                    .unwrap();
                }
                "undo" => {
                    doc.undo();
                }
                "redo" => {
                    doc.redo();
                }
                "mark" => mk = doc.mark(),
                "squash" => doc.squash(mk, "sq"),
                o => panic!("{o}"),
            }
            let got: Vec<u64> = doc.entities().filter_map(|e| e.id).collect();
            let want: Vec<u64> = s["order"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
            assert_eq!(got, want, "{name} step {i} {}", s["op"]);
        }
    }
}
