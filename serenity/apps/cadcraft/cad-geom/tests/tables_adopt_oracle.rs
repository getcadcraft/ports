//! tables_doc.rs `adopt_file_table` (one reference of CadCraft 0.17.0 tables-cad.js `adoptFileTables`, which `Doc.load` runs)
//! against the JavaScript. `tests/data/tables_adopt_oracle.json`: `node ad_oracle.mjs` loads seventeen drawings on the real Doc, each
//! with references the readers marked `_tblFile` (a table another program wrote), with and without CadCraft's own record, with
//! a block of the file, none, or a table too big for one piece. The test hands each reference to the Rust function and compares the
//! objects and blocks with what the JavaScript's drawing holds after the load. A big record's strings are summed.
mod h3common;
use cc_cad::Block;
use cc_cad::doc::Doc;
use cc_cad_geom::tables_cad::free_block;
use cc_cad_geom::tables_doc::adopt_file_table;
use h3common::same;
use serde_json::{Map, Value, json};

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
fn sum(e: &Value) -> Value {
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
fn blk(b: &Value) -> Value {
    let ents = b["entities"].as_array().cloned().unwrap_or_default();
    if ents.len() > 60 {
        return json!({ "name": b["name"], "n": ents.len(), "carry": ents.iter().filter(|x| x.get("xd").is_some()).count() });
    }
    let mut b = b.clone();
    b["entities"] = Value::Array(ents.iter().map(sum).collect());
    b
}

#[test]
fn adopt_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tables_adopt_oracle.json")).unwrap();
    let rows = 120;
    let big = json!({ "cols": vec![12; 30], "rows": vec![5; rows],
                      "cells": (0..rows).map(|r| (0..30).map(|c| format!("r{r}c{c} data")).collect::<Vec<_>>()).collect::<Vec<_>>() });
    for c in d["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut input = c["input"].clone();
        if let Some(a) = input.get_mut("entities").and_then(Value::as_array_mut) {
            for e in a {
                if e.get("_tblFile") == Some(&json!("big")) {
                    e["_tblFile"] = big.clone();
                }
            }
        }
        let mut doc = Doc::new();
        doc.load(&input);
        let ents: Vec<_> = doc.model().cloned().collect();
        let mut model = Vec::new();
        let mut added: Vec<(String, Vec<Value>)> = Vec::new();
        for e in &ents {
            let has = |n: &str| doc.blocks.contains_key(n) || added.iter().any(|(a, _)| a == n);
            let taken: Vec<String> = added.iter().map(|(n, _)| n.clone()).collect();
            let free = || free_block(&|n| doc.blocks.contains_key(n) || taken.iter().any(|t| t == n), None);
            match adopt_file_table(e, &has, Some(&doc), &free) {
                Some(a) => {
                    model.push(sum(&a.ent.to_value()));
                    if let Some(b) = a.block {
                        added.push(b);
                    }
                }
                None => model.push(sum(&e.to_value())),
            }
        }
        let mut blocks: Vec<Value> = doc.blocks.values().map(|b| blk(&b.to_value())).collect();
        for (n, es) in &added {
            blocks.push(blk(
                &Block::new(n, cc_geom::P2::new(0.0, 0.0), es.iter().map(cc_cad::entity::Entity::from_value).collect()).to_value()
            ));
        }
        same(&norm(&json!({ "model": model, "blocks": blocks })), &norm(&json!({ "model": c["model"], "blocks": c["blocks"] })), name);
    }
}
