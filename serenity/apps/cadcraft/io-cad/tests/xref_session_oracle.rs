//! xref_session.rs (xref-inplace.js: openLinkEdit, the follow hook, sessionEdits, keepLinkEdit, discardLinkEdit; CadCraft 0.17.0)
//! against the JavaScript. `tests/data/xref_session_oracle.json` was made by
//! `node xref_session_oracle.mjs <0.17.0 app dir> > data/xref_session_oracle.json`: three sessions (keep, discard, keep with the
//! written drawing) on a drawing with a link, a host layer and a host block that the session's objects use.

use cc_cad::doc::{Block, Doc, Layer, install_op_hook};
use cc_cad::entity::Entity;
use cc_io_cad::xref_session::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/xref_session_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

const KEYS: [&str; 21] =
    ["id", "type", "layer", "color", "x", "y", "h", "s", "rot", "block", "sx", "sy", "x1", "y1", "x2", "y2", "cx", "cy", "r", "a0", "a1"];
fn pick(e: &Entity) -> Value {
    let v = e.to_value();
    let mut m = serde_json::Map::new();
    for k in KEYS {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            m.insert(k.into(), x.clone());
        }
    }
    Value::Object(m)
}

fn mk() -> Doc {
    let mut d = Doc::new();
    d.load(&json!({
        "entities": [
            { "type": "insert", "block": "Plan", "x": 100, "y": 50, "sx": 2, "sy": 2, "rot": 0.5, "layer": "0" },
            { "type": "line", "x1": 0, "y1": 0, "x2": 5, "y2": 5, "layer": "Foo" },
        ],
        "layers": [{ "name": "Plan|Walls", "color": 1 }, { "name": "Foo", "color": 4 }, { "name": "Bar", "color": 6 }],
        "blocks": [
            { "name": "Plan", "base": { "x": 1, "y": 2 }, "xref": { "src": "plan.dwg" }, "entities": [
                { "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0, "layer": "Plan|Walls", "color": 3 },
                { "type": "circle", "cx": 4, "cy": 4, "r": 2, "layer": "0" },
                { "type": "line", "x1": 1, "y1": 1, "x2": 2, "y2": 3, "layer": "Plan|Walls" }] },
            { "name": "Door", "base": { "x": 0, "y": 0 }, "entities": [{ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0, "layer": "Bar" }] },
        ],
    }));
    d.mark_saved();
    d
}

fn snap(doc: &Doc) -> Value {
    let model: Vec<Value> = doc.model().map(pick).collect();
    let layers: Vec<Value> = doc.layers.values().map(|l: &Layer| json!([l.name, l.to_value()["color"], l.on])).collect();
    let blocks: Vec<Value> = doc
        .blocks
        .values()
        .map(|b: &Block| json!({ "name": b.name, "base": { "x": b.base.x, "y": b.base.y }, "xref": b.xref.is_some(), "ents": b.entities.iter().map(pick).collect::<Vec<_>>() }))
        .collect();
    let re = doc.ref_edit.as_ref().map(|r| {
        json!({ "ids": r.ids.iter().collect::<Vec<_>>(), "n": r.link.as_ref().map_or(0, |l| l.items.len()), "name": r.name, "ref": r.ref_id })
    });
    let hidden: Vec<Value> =
        doc.model().map(|e| json!([e.id, doc.ref_hidden(e), doc.ref_faded(e), doc.visible(e), doc.editable(e)])).collect();
    json!({
        "model": model, "layers": layers, "blocks": blocks, "undo": doc.undo_stack.len(), "redo": doc.redo_stack.len(),
        "wall": doc.undo_stack.last().and_then(|s| s.wall.clone()), "dirty": doc.dirty(), "current": doc.layer_state().current,
        "ref": re, "hidden": hidden,
    })
}

fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap()
}

#[test]
fn sessions_match_the_javascript() {
    install_op_hook(follow);
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let written = o["written"].clone();
    for run in o["runs"].as_array().unwrap() {
        let name = run["name"].as_str().unwrap();
        let mut doc = mk();
        for (i, s) in run["steps"].as_array().unwrap().iter().enumerate() {
            let at = format!("{name} step {i} ({})", s["op"]);
            let a = &s["args"];
            let r: Value = match s["op"].as_str().unwrap() {
                "open" => {
                    let n = open_link_edit(&mut doc, 1, a["wall"].as_str().unwrap()).unwrap();
                    n.map_or(Value::Null, |n| json!({ "n": n }))
                }
                "add" => {
                    doc.change("ADD", |d| d.add(Entity::from_value(&a["e"])).map(|_| ())).unwrap();
                    json!(1)
                }
                "update" if a["patch"].is_object() => {
                    let id = a["id"].as_u64().unwrap();
                    doc.change("MOVE", |d| {
                        let mut e = d.get(id).cloned().unwrap();
                        let mut v = e.to_value();
                        v["x1"] = json!(v["x1"].as_f64().unwrap() + 5.0);
                        e = Entity::from_value(&v);
                        d.update(id, e).map(|_| ())
                    })
                    .unwrap();
                    json!(1)
                }
                "update" => {
                    doc.change("X", |_| Ok(())).unwrap();
                    json!(1)
                }
                "remove" => {
                    doc.change("ERASE", |d| d.remove(a["id"].as_u64().unwrap())).unwrap();
                    json!(1)
                }
                "edits" => {
                    let e = session_edits_of(&doc).unwrap();
                    json!({ "entities": e.entities, "removed": e.removed, "changed": e.changed.iter().map(|(i, c)| json!({ "i": i, "entity": c })).collect::<Vec<_>>(), "added": e.added })
                }
                "undo" => doc.undo().map_or(Value::Null, Value::String),
                "keep" => {
                    let w = (a.get("written").is_some()).then_some(&written);
                    keep_link_edit(&mut doc, a["wall"].as_str().unwrap(), w).unwrap();
                    json!(1)
                }
                "discard" => {
                    discard_link_edit(&mut doc);
                    json!(1)
                }
                other => panic!("{other}"),
            };
            same(&r, &s["r"], &format!("{at} result"));
            same(&snap(&doc), &s["snap"], &at);
        }
    }
    let _ = num(&json!({"a": 1}), "a");
}
