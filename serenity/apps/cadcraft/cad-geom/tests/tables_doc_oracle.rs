//! tables_doc.rs (CadCraft 0.17.0 tables-cad.js on a drawing) against the JavaScript. `tests/data/tables_doc_oracle.json`:
//! `node dd_oracle.mjs` runs the real tables-cad.js on the real Doc (with its edit hook installed and a field evaluator that
//! turns each "%<..>%" into `g<generation><row><col>`, and "boom" into an error) through seven scenarios, each a list of steps that
//! this test replays on the Rust drawing: add a table, edit it, give it a record through the hook, erase, undo, redo, copy,
//! redraw the tables with fields, and write them as DWG table objects. After each step the objects, the blocks and the tables
//! of the drawing are compared. The JS `key` of an object (random) is left out; a big table's strings are summed (their count
//! and characters), because a whole one is megabytes. Objects are compared in id order: after an undo of an erase the JavaScript
//! puts the object back where it sat in the draw order (ORS.4), the Rust Doc puts it last. Expected values come from the JavaScript.
mod h3common;
use std::sync::atomic::{AtomicUsize, Ordering};

use cc_cad::doc::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::tables::{self, Rec, clean_table};
use cc_cad_geom::tables_doc::*;
use cc_geom::P2;
use h3common::same;
use serde_json::{Map, Value, json};

static GEN: AtomicUsize = AtomicUsize::new(0);
fn field(_d: &Doc, text: &str, _t: &Entity, r: usize, c: usize) -> Result<String, ()> {
    if text.contains("boom") {
        return Err(());
    }
    let g = GEN.load(Ordering::SeqCst);
    let b: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b.get(i) == Some(&'%') && b.get(i + 1) == Some(&'<') {
            let mut j = i + 2;
            while j < b.len() && b.get(j) != Some(&'>') {
                j += 1;
            }
            if b.get(j) == Some(&'>') && b.get(j + 1) == Some(&'%') {
                out.push_str(&format!("g{g}{r}{c}"));
                i = j + 2;
                continue;
            }
        }
        out.push(b.get(i).copied().unwrap_or(' '));
        i += 1;
    }
    Ok(out)
}

/// Objects without their null members and random keys.
fn norm(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter().filter(|(k, x)| !x.is_null() && k.as_str() != "key").map(|(k, x)| (k.clone(), norm(x))).collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        other => other.clone(),
    }
}
fn chars(it: &[Value]) -> usize {
    it.iter().map(|x| x.get(1).and_then(Value::as_str).map_or(0, |s| s.encode_utf16().count())).sum()
}
fn xd_sum(e: &Value) -> Value {
    let mut e = e.clone();
    let it = e.get("xd").and_then(|x| x.get("CADCRAFT_TABLE")).and_then(Value::as_array).cloned();
    if let Some(it) = it {
        let n = chars(&it);
        if n > 2000
            && let Some(x) = e.get_mut("xd").and_then(Value::as_object_mut)
        {
            x.insert("CADCRAFT_TABLE".into(), json!({ "n": it.len(), "chars": n }));
        }
    }
    e
}
fn blk_sum(b: &Value) -> Value {
    let ents = b["entities"].as_array().cloned().unwrap_or_default();
    if ents.len() <= 60 {
        let mut b = b.clone();
        b["entities"] = Value::Array(ents.iter().map(xd_sum).collect());
        return b;
    }
    let mut types = Map::new();
    let (mut ch, mut carry) = (0, 0);
    for e in &ents {
        let t = e["type"].as_str().unwrap_or("").to_string();
        let k = types.get(&t).and_then(Value::as_u64).unwrap_or(0) + 1;
        types.insert(t, json!(k));
        if let Some(it) = e.get("xd").and_then(|x| x.get("CADCRAFT_TABLE")).and_then(Value::as_array) {
            carry += 1;
            ch += chars(it);
        }
    }
    json!({ "name": b["name"], "base": b["base"], "n": ents.len(), "types": types, "carry": carry, "chars": ch })
}
fn rec_sum(r: &Rec) -> Value {
    if r.rows.len() > 60 {
        let cells = Value::Array(r.cells.iter().map(|x| Value::Array(x.clone())).collect());
        json!({ "rows": r.rows.len(), "cols": r.cols.len(), "chars": cc_cad::js::json_stringify(&cells).encode_utf16().count() })
    } else {
        r.to_value()
    }
}
fn ent_ret(e: Option<Entity>) -> Value {
    e.map_or(Value::Null, |e| xd_sum(&e.to_value()))
}
fn big(rows: usize, cols: usize, tail: &str) -> Value {
    json!({ "cols": vec![if cols == 30 { 12 } else { 9 }; cols], "rows": vec![5; rows],
            "cells": (0..rows).map(|r| (0..cols).map(|c| format!("r{r}c{c} data{tail}")).collect::<Vec<_>>()).collect::<Vec<_>>() })
}

#[test]
fn tables_doc_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tables_doc_oracle.json")).unwrap();
    let mut recs: Map<String, Value> = d["recs"].as_object().unwrap().clone();
    recs.insert("big".into(), big(120, 30, ""));
    recs.insert("tooBig".into(), big(2000, 200, " long text here"));
    set_field_evaluator(Some(field));
    install();
    let mut n_steps = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap();
        let mut doc = Doc::new();
        GEN.store(0, Ordering::SeqCst);
        for (i, (o, want)) in sc["ops"].as_array().unwrap().iter().zip(sc["steps"].as_array().unwrap()).enumerate() {
            let tag = format!("{name} step {i} {o}");
            let id = o["id"].as_u64().unwrap_or(0);
            let rec = |k: &str| recs.get(o[k].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null);
            let (mut ret, mut extra) = (Value::Null, Value::Null);
            match o["op"].as_str().unwrap() {
                "add" => {
                    let at = P2 { x: o["at"][0].as_f64().unwrap(), y: o["at"][1].as_f64().unwrap() };
                    ret = ent_ret(add_table(&mut doc, &rec("rec"), at, o["rot"].as_f64().unwrap(), None, "TABLE").unwrap());
                }
                "editCol" => {
                    let (c, w) = (o["c"].as_f64().unwrap() as usize, o["w"].as_f64().unwrap());
                    ret = ent_ret(edit_table(&mut doc, id, |r| tables::set_col_width(r, c as i64, w), "TABLEDIT").unwrap());
                }
                "editCell" => {
                    let (r0, c, t) = (o["r"].as_i64().unwrap(), o["c"].as_i64().unwrap(), o["t"].as_str().unwrap().to_string());
                    ret = ent_ret(edit_table(&mut doc, id, |r| tables::set_cell(r, r0, c, Some(&t), None), "TABLEDIT").unwrap());
                }
                "editNone" => ret = ent_ret(edit_table(&mut doc, id, |_| None, "TABLEDIT").unwrap()),
                "editMissing" => ret = ent_ret(edit_table(&mut doc, id, |r| Some(r.clone()), "TABLEDIT").unwrap()),
                "setTable" => ret = ent_ret(set_table(&mut doc, id, &rec("rec"), "TABLEDIT").unwrap()),
                "setBad" => ret = ent_ret(set_table(&mut doc, id, &recs["bad"], "TABLEDIT").unwrap()),
                "undo" => {
                    doc.undo();
                }
                "redo" => {
                    doc.redo();
                }
                "hook" | "hookBad" => {
                    let v = if o["op"] == "hook" { rec("rec") } else { recs["bad"].clone() };
                    doc.change("X", |dd| {
                        let mut e = dd.get_in(0, id).cloned().unwrap();
                        e.extra.insert("_tbl".into(), v);
                        dd.update_in(id, e, 0).map(|_| ())
                    })
                    .unwrap();
                }
                "erase" => doc.change("E", |dd| dd.remove_in(id, 0)).unwrap(),
                "copy" => {
                    let e = doc.get_in(0, id).cloned().unwrap();
                    ret = doc
                        .change("C", |dd| {
                            let mut c = e.clone();
                            c.id = None;
                            c.extra.remove("id");
                            dd.add(c)
                        })
                        .map(|e| xd_sum(&e.to_value()))
                        .unwrap();
                }
                "loose" => {
                    let e = Entity::from_value(
                        &json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "xd": { "CADCRAFT_TABLE": [[1000, "x"]], "OTHER": [[1000, "y"]] } }),
                    );
                    ret = doc.change("L", |dd| dd.add(e)).map(|e| e.to_value()).unwrap();
                }
                "place" => {
                    let mut e = doc.get_in(0, id).cloned().unwrap();
                    let mut v = e.to_value();
                    for (k, x) in o["p"].as_object().unwrap() {
                        v[k] = x.clone();
                    }
                    e = Entity::from_value(&v);
                    doc.change("P", |dd| dd.update_in(id, e, 0).map(|_| ())).unwrap();
                }
                "refresh" => ret = json!(refresh_tables(&mut doc, o["all"].as_bool().unwrap()).unwrap()),
                "gen" => GEN.store(o["n"].as_u64().unwrap() as usize, Ordering::SeqCst),
                "dwg" => {
                    let (mut objs, mut keys) = (Vec::new(), Vec::new());
                    let e = doc.get_in(0, id).cloned().unwrap();
                    ret = dwg_table_entity(&doc, &e, &mut objs, &mut keys).unwrap_or(Value::Null);
                    extra = Value::Array(objs);
                }
                "dwgLine" => {
                    let (mut objs, mut keys) = (Vec::new(), Vec::new());
                    let e = Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }));
                    ret = dwg_table_entity(&doc, &e, &mut objs, &mut keys).unwrap_or(Value::Null);
                    extra = Value::Array(objs);
                }
                other => panic!("{tag}: {other}"),
            }
            let model: Vec<Value> = doc.model().map(|e| xd_sum(&e.to_value())).collect();
            let blocks: Vec<Value> = doc.blocks.values().map(|b| blk_sum(&b.to_value())).collect();
            let tables_v: Vec<Value> = tables_of(&doc).iter().map(|t| json!({ "id": t.ent.id, "rec": rec_sum(&t.rec) })).collect();
            let got = json!({ "ret": ret, "extra": extra, "model": model, "blocks": blocks, "tables": tables_v });
            // the draw order after an undo of an erase differs: the JavaScript puts the object back where it was (ORS.4), the Rust Doc at the end
            let (mut got, mut want) = (norm(&got), norm(want));
            for v in [&mut got, &mut want] {
                for k in ["model", "tables"] {
                    if let Some(a) = v.get_mut(k).and_then(Value::as_array_mut) {
                        a.sort_by_key(|x| x.get("id").and_then(Value::as_u64).unwrap_or(0));
                    }
                }
            }
            same(&got, &want, &tag);
            n_steps += 1;
        }
    }
    assert!(n_steps > 50);
    let _ = (clean_table as fn(&Value) -> Option<Rec>,);
}
