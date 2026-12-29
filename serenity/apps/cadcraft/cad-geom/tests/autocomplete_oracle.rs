//! autocomplete.rs (autocomplete.js; CadCraft 0.17.0) against the JavaScript. `tests/data/autocomplete_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node autocomplete_oracle.mjs > autocomplete_oracle.json` (41 drawings through suggestionsFor, picks with
//! dismissed ones, applySuggestion on a recording drawing, recentEntities with hidden and locked layers, 23 point lists for nextPoint).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_cad::doc::Doc;
use cc_cad::entity::{Entity, Geo, Line};
use cc_cad_geom::autocomplete::*;
use cc_geom::P2;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

const ORACLE: &str = include_str!("data/autocomplete_oracle.json");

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
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
/// The oracle writes NaN as "NaN"; the port's JSON model writes "$NaN".
fn fix_in(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => Value::String("$NaN".into()),
        Value::Array(a) => Value::Array(a.iter().map(fix_in).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), fix_in(x))).collect()),
        _ => v.clone(),
    }
}
fn ents(v: &Value) -> Vec<Entity> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let made = Entity::from_value(&fix_in(e));
            // the entity model reads no NaN from JSON: such a line is built from its numbers
            if matches!(made.geo, Geo::Other) && e["type"] == "line" {
                let f = |k: &str| if e[k] == "NaN" { f64::NAN } else { e[k].as_f64().unwrap() };
                let mut l = Entity::with(
                    Geo::Line(Line { x1: f("x1"), y1: f("y1"), x2: f("x2"), y2: f("y2") }),
                    e["layer"].as_str().map(str::to_string),
                    None,
                );
                l.id = e["id"].as_u64();
                return l;
            }
            made
        })
        .collect()
}
fn sug_json(s: &Suggestion) -> Value {
    let mut m = Map::new();
    m.insert("key".into(), json!(s.key));
    m.insert("kind".into(), json!(s.kind));
    m.insert("score".into(), json!(s.score));
    m.insert("ghosts".into(), Value::Array(s.ghosts.iter().map(Entity::to_value).collect()));
    m.insert("adds".into(), Value::Array(s.adds.iter().map(Entity::to_value).collect()));
    m.insert("updates".into(), Value::Array(s.updates.iter().map(|(id, e)| json!({ "id": id, "entity": e.to_value() })).collect()));
    m.insert("box".into(), s.bbox.map_or(Value::Null, |b| json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })));
    for (k, v) in [("step", s.step), ("groups", s.groups), ("size", s.size), ("period", s.period), ("sides", s.sides)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    Value::Object(m)
}

#[test]
fn suggestions_for_drawings() {
    let o = oracle();
    let mut kinds = HashSet::new();
    for w in o["scenarios"].as_array().unwrap() {
        let recent = ents(&w["recent"]);
        let got: Vec<Value> = suggestions_for(&recent).iter().map(sug_json).collect();
        for g in &got {
            kinds.insert(g["kind"].as_str().unwrap().to_string());
        }
        let want = fix_back(&w["r"]);
        // `key` is text made of the ghosts' JSON: the JS keeps its objects' key order, the port writes its own, so the parts are
        // compared as JSON values, not as characters
        let split = |k: &Value| -> (String, Vec<Value>) {
            let t = k.as_str().unwrap();
            let (kind, rest) = t.split_once(':').unwrap();
            (kind.to_string(), rest.split('|').filter(|p| !p.is_empty()).map(|p| serde_json::from_str::<Value>(p).unwrap()).collect())
        };
        let (mut got2, mut want2) = (got.clone(), want.as_array().unwrap().clone());
        for (g, w2) in got2.iter_mut().zip(want2.iter_mut()) {
            assert_eq!(split(&g["key"]), split(&w2["key"]), "key of scenario {}", w["name"]);
            g.as_object_mut().unwrap().remove("key");
            w2.as_object_mut().unwrap().remove("key");
        }
        same(&Value::Array(got2), &Value::Array(want2), &format!("scenario {}", w["name"]));
    }
    assert_eq!(kinds.len(), 3);
}
fn fix_back(v: &Value) -> Value {
    fix_in(v)
}

#[test]
fn picks_and_apply() {
    let o = oracle();
    let by_name = |name: &str| -> Vec<Suggestion> {
        let w = o["scenarios"].as_array().unwrap().iter().find(|w| w["name"] == name).unwrap();
        suggestions_for(&ents(&w["recent"]))
    };
    for w in o["picks"].as_array().unwrap() {
        let list = by_name(w["name"].as_str().unwrap());
        let dis: Option<HashSet<String>> = w["dismissed"].as_str().map(|k| [k.to_string()].into());
        let c = P2::new(w["cursor"]["x"].as_f64().unwrap(), w["cursor"]["y"].as_f64().unwrap());
        let got = pick_suggestion(&list, c, w["reach"].as_f64().unwrap(), dis.as_ref());
        assert_eq!(got.map(|i| i as u64), w["idx"].as_u64(), "{w}");
    }
    for w in o["apply"].as_array().unwrap() {
        let name = w["name"].as_str().unwrap();
        let scen = o["scenarios"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap();
        let list = by_name(name);
        let s = &list[w["i"].as_u64().unwrap() as usize];
        let mut doc = Doc::new();
        let initial = ents(&scen["recent"]);
        doc.change("setup", |d| {
            for e in &initial {
                let mut e = e.clone();
                e.id = None;
                d.add(e)?;
            }
            Ok(())
        })
        .unwrap();
        let ids = apply_suggestion(&mut doc, s, "AC").unwrap();
        assert_eq!(json!(ids), w["ids"], "{name} ids");
        for want in w["map"].as_array().unwrap() {
            let id = want["id"].as_u64().unwrap();
            let got = doc.get(id).unwrap().to_value();
            same(&strip_null(&got), &strip_null(&fix_in(want)), &format!("{name} #{} entity {id}", w["i"]));
        }
    }
}
/// A null `color` / `lt` is an absent key in the port's entity model.
fn strip_null(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter().filter(|(k, x)| !(x.is_null() && matches!(k.as_str(), "color"))).map(|(k, x)| (k.clone(), strip_null(x))).collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(strip_null).collect()),
        _ => v.clone(),
    }
}

#[test]
fn recent_and_next_point() {
    let o = oracle();
    let rec = ents(&o["recentDoc"]);
    for w in o["recent"].as_array().unwrap() {
        let mut doc = Doc::new();
        doc.add_layer(&json!({ "name": "A" }));
        doc.add_layer(&json!({ "name": "Off", "on": false }));
        doc.add_layer(&json!({ "name": "Lock", "locked": true }));
        let src = if w.get("empty").is_some() { Vec::new() } else { rec.clone() };
        doc.change("setup", |d| {
            for e in &src {
                let mut e = e.clone();
                e.id = None;
                d.add(e)?;
            }
            Ok(())
        })
        .unwrap();
        let got: Vec<u64> = recent_entities(&doc, w["ids"].as_u64().unwrap() as usize, w["want"].as_u64().unwrap() as usize)
            .iter()
            .map(|e| e.id.unwrap())
            .collect();
        assert_eq!(json!(got), w["r"], "{w}");
    }
    assert_eq!(o["consts"], json!([LOOK_IDS, LOOK_ENTS, MAX_PERIOD]));
    for w in o["next"].as_array().unwrap() {
        let pts: Vec<P2> = w["pts"].as_array().map_or_else(Vec::new, |a| {
            a.iter()
                .map(|p| {
                    let f = |v: &Value| if v == "NaN" { f64::NAN } else { v.as_f64().unwrap() };
                    P2::new(f(&p["x"]), f(&p["y"]))
                })
                .collect()
        });
        let got = next_point(&pts).map_or(Value::Null, |n| json!({ "x": n.x, "y": n.y, "kind": n.kind }));
        same(&got, &w["r"], &format!("next {}", w["name"]));
    }
}
