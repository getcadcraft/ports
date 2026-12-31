//! clip_cad.rs `clip_copy_hook` (clip-cad.js clipCopyHook, CadCraft 0.17.0) against the JavaScript. `tests/data/clip_copy_oracle.json` was made by
//! `node tests/oracle_js/clip_copy_oracle.mjs <0.17.0 app dir> > tests/data/clip_copy_oracle.json`: eight changes that add copies to a drawing with
//! two masks, and every object's clip record after each. Math.random is a fixed sequence there and here, so the new mask ids repeat.
use cc_cad::Doc;
use cc_cad::doc::MODEL;
use cc_cad::entity::Entity;
use cc_cad_geom::clip_cad::{Made, install_hooks, make_mask, with_random};
use cc_cad_geom::vectorfx::CLIP_APP;
use serde_json::{Value, json};

fn lcg() -> Box<dyn FnMut() -> f64> {
    let mut seed = 12345.0_f64;
    Box::new(move || {
        seed = (seed * 1_103_515_245.0 + 12345.0) % 2_147_483_648.0;
        seed / 2_147_483_648.0
    })
}

fn mk() -> Doc {
    let mut doc = Doc::new();
    let line = |y: f64| json!({ "type": "line", "layer": "0", "x1": 0, "y1": y, "x2": 5, "y2": y });
    let circle = |cx: f64, r: f64| json!({ "type": "circle", "layer": "0", "cx": cx, "cy": 0, "r": r });
    doc.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [circle(0.0, 10.0), circle(50.0, 5.0), line(1.0), line(2.0), line(3.0), line(4.0)] }));
    let mut rnd = lcg();
    // the JavaScript's Doc draws twice on Math.random when it is made (the sequence then goes on from its third number)
    rnd();
    rnd();
    for (shape, members) in [(1u64, vec![3u64, 4]), (2, vec![5])] {
        let r = make_mask(&mut doc, shape, &members, false, MODEL, &mut rnd).unwrap();
        assert!(matches!(r, Made::Mask { .. }));
    }
    doc.undo_stack.clear();
    doc
}

fn cp(doc: &Doc, id: u64, dx: f64) -> Entity {
    let mut v = doc.get_in(MODEL, id).unwrap().to_value();
    let o = v.as_object_mut().unwrap();
    o.remove("id");
    for k in ["x1", "x2", "cx"] {
        if let Some(x) = o.get(k).and_then(Value::as_f64) {
            o.insert(k.into(), json!(x + dx));
        }
    }
    Entity::from_value(&v)
}

#[test]
fn clip_copy_hook_like_the_javascript() {
    install_hooks();
    let all: Value = serde_json::from_str(include_str!("data/clip_copy_oracle.json")).unwrap();
    for (name, want) in all.as_object().unwrap() {
        let mut doc = mk();
        with_random(lcg(), || {
            doc.change("copy", |d| {
                match name.as_str() {
                    "whole_set" => {
                        for id in [1, 3, 4] {
                            d.add(cp(d, id, 100.0))?;
                        }
                    }
                    "two_sets" => {
                        for k in [1.0, 2.0] {
                            for id in [1, 3, 4] {
                                d.add(cp(d, id, 100.0 * k))?;
                            }
                        }
                    }
                    "lone_member" => {
                        d.add(cp(d, 3, 100.0))?;
                    }
                    "partial_set" => {
                        d.add(cp(d, 1, 100.0))?;
                        d.add(cp(d, 3, 100.0))?;
                    }
                    "both_masks" => {
                        for id in [1, 3, 4, 2, 5] {
                            d.add(cp(d, id, 100.0))?;
                        }
                    }
                    "member_pairs" => {
                        for k in [1.0, 2.0, 3.0] {
                            d.add(cp(d, 2, 100.0 * k))?;
                            d.add(cp(d, 5, 100.0 * k))?;
                        }
                    }
                    "member_then_move" => {
                        d.add(cp(d, 2, 100.0))?;
                        let b = d.add(cp(d, 5, 100.0))?;
                        let id = b.id.unwrap();
                        let mut v = d.get_in(MODEL, id).unwrap().to_value();
                        v["y1"] = json!(9);
                        d.update_in(id, Entity::from_value(&v), MODEL)?;
                    }
                    "not_a_copy" => {
                        d.add(Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1 })))?;
                    }
                    other => panic!("scenario {other}"),
                }
                Ok(())
            })
            .unwrap();
        });
        let got: Vec<Value> = doc
            .all()
            .iter()
            .map(|e| json!([e.id.unwrap(), e.get("xd").and_then(|x| x.get(CLIP_APP)).cloned().unwrap_or(Value::Null)]))
            .collect();
        assert_eq!(Value::Array(got), want["clips"], "{name}");
        assert_eq!(doc.undo_stack.len() as u64, want["steps"].as_u64().unwrap(), "{name}: steps");
    }
}
