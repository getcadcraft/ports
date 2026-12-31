//! mline_copy.rs (mledit-cmd.js mlineCopyHook, CadCraft 0.17.0) against the JavaScript. `tests/data/mline_copy_oracle.json` was made by
//! `node tests/oracle_js/mline_copy_oracle.mjs <0.17.0 app dir> > tests/data/mline_copy_oracle.json`: eleven changes that copy, erase and alter
//! multiline objects; Math.random is a fixed sequence there and here, so the new ids repeat exactly (`mark_id_from` = toString(36).slice(2, 12)).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_cad::Doc;
use cc_cad::doc::MODEL;
use cc_cad::entity::Entity;
use cc_cad_geom::clip_cad::with_random;
use cc_cad_geom::mline_copy::{install_hooks, mark_id_from};
use cc_cad_geom::mline_edit::{Mark, with_marks};
use serde_json::{Value, json};

fn lcg() -> Box<dyn FnMut() -> f64> {
    let mut seed = 12345.0_f64;
    Box::new(move || {
        seed = (seed * 1_103_515_245.0 + 12345.0) % 2_147_483_648.0;
        seed / 2_147_483_648.0
    })
}
fn line(y: f64, marks: &[(&str, i32)]) -> Value {
    let e = Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": y, "x2": 5, "y2": y }));
    let m: Vec<Mark> = marks.iter().map(|(id, n)| Mark { id: (*id).into(), n: *n }).collect();
    with_marks(&e, &m).to_value()
}
fn mk() -> Doc {
    let mut d = Doc::new();
    d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [
        line(1.0, &[("ml_a", 2)]), line(2.0, &[("ml_a", 2)]),
        line(10.0, &[("ml_b", 3)]), line(11.0, &[("ml_b", 3)]), line(12.0, &[("ml_b", 3), ("ml_a", 2)]),
        { "type": "line", "layer": "0", "x1": 0, "y1": 50, "x2": 5, "y2": 50 },
        line(20.0, &[("ml_solo", 1)]),
    ] }));
    d.undo_stack.clear();
    d
}
fn cp(d: &Doc, id: u64, dx: f64) -> Entity {
    let mut v = d.get_in(MODEL, id).unwrap().to_value();
    let o = v.as_object_mut().unwrap();
    o.remove("id");
    for k in ["x1", "x2"] {
        let x = o[k].as_f64().unwrap();
        o.insert(k.into(), json!(x + dx));
    }
    Entity::from_value(&v)
}

#[test]
fn mline_copy_hook_like_the_javascript() {
    install_hooks();
    let all: Value = serde_json::from_str(include_str!("data/mline_copy_oracle.json")).unwrap();
    assert_eq!(mark_id_from(0.5), "mli");
    for (name, want) in all.as_object().unwrap() {
        let mut doc = mk();
        with_random(lcg(), || {
            doc.change("copy", |d| {
                match name.as_str() {
                    "whole_set" => (1..=2).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?,
                    "two_sets" => {
                        for k in [1.0, 2.0] {
                            for id in 1..=2 {
                                d.add(cp(d, id, 100.0 * k))?;
                            }
                        }
                    }
                    "other_multiline" => (3..=5).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?,
                    "lone_member" => {
                        d.add(cp(d, 1, 100.0))?;
                    }
                    "odd_count" => (3..=4).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?,
                    "solo" => {
                        d.add(cp(d, 7, 100.0))?;
                    }
                    "unmarked" => {
                        d.add(cp(d, 6, 100.0))?;
                    }
                    "copy_and_erase" => {
                        (1..=2).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?;
                        d.remove(2)?;
                    }
                    "copy_and_alter" => {
                        (1..=2).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?;
                        let mut v = d.get_in(MODEL, 1).unwrap().to_value();
                        v["x2"] = json!(3);
                        d.update_in(1, Entity::from_value(&v), MODEL)?;
                    }
                    "copy_then_move" => {
                        d.add(cp(d, 1, 100.0))?;
                        let b = d.add(cp(d, 2, 100.0))?;
                        let id = b.id.unwrap();
                        let mut v = d.get_in(MODEL, id).unwrap().to_value();
                        v["y1"] = json!(9);
                        d.update_in(id, Entity::from_value(&v), MODEL)?;
                    }
                    "both" => (1..=5).try_for_each(|id| d.add(cp(d, id, 100.0)).map(|_| ()))?,
                    other => panic!("scenario {other}"),
                }
                Ok(())
            })
            .unwrap();
        });
        let got: Vec<Value> = doc
            .all()
            .iter()
            .map(|e| json!([e.id.unwrap(), e.get("xd").and_then(|x| x.get("CADCRAFT_MLINE")).cloned().unwrap_or(Value::Null)]))
            .collect();
        assert_eq!(Value::Array(got), want["marks"], "{name}");
        assert_eq!(doc.undo_stack.len() as u64, want["steps"].as_u64().unwrap(), "{name}: steps");
    }
}
