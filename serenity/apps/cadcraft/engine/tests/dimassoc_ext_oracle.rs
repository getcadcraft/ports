//! dimassoc_ext.rs (dims-assoc.js 0.17.0: ties to walls, block references and 3D solids, `followSolids`, `hostAt`) against the
//! JavaScript. `tests/data/dimassoc_ext_oracle.json` came from `node dimassoc_ext_oracle.mjs <0.17.0 app dir> >
//! data/dimassoc_ext_oracle.json`: the scripts are replayed on a Rust drawing with the engine's hooks installed; after every step the
//! dimensions (points, ties named by the id of their host), the objects' positions and the notes are compared.
use cc_cad::dimassoc::{self, token_of};
use cc_cad::doc::{Block, Doc, MODEL};
use cc_cad::entity::{Entity, Geo};
use cc_engine::dimassoc_ext::*;
use cc_geom::P2;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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

const COORDS: [&str; 8] = ["x", "y", "x1", "y1", "x2", "y2", "cx", "cy"];
const POINTS: [&str; 5] = ["p1", "p2", "c", "loc", "tp"];

fn translate(e: &Entity, dx: f64, dy: f64) -> Entity {
    let mut v = e.to_value();
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
        for k in COORDS {
            if let Some(n) = o.get(k).and_then(Value::as_f64) {
                let d = if k.starts_with('x') || k == "cx" { dx } else { dy };
                o.insert(k.into(), json!(n + d));
            }
        }
        for k in POINTS {
            if let Some(p) = o.get_mut(k).and_then(Value::as_object_mut) {
                let (x, y) = (p.get("x").and_then(Value::as_f64).unwrap_or(0.0), p.get("y").and_then(Value::as_f64).unwrap_or(0.0));
                p.insert("x".into(), json!(x + dx));
                p.insert("y".into(), json!(y + dy));
            }
        }
    }
    Entity::from_value(&v)
}

fn canon_assoc(doc: &Doc, d: &Entity) -> Value {
    let mut hosts: BTreeMap<String, u64> = BTreeMap::new();
    for e in doc.space_entities(MODEL) {
        if let (Some(t), Some(id)) = (token_of(e), e.id) {
            hosts.insert(t, id);
        }
    }
    let mut out = Map::new();
    for (k, l) in dimassoc::assoc_links(d) {
        let host = match hosts.get(&l.t) {
            Some(id) => json!(id),
            None if l.t.starts_with('i') && l.t[1..].starts_with(|c: char| c.is_ascii_digit()) => json!(format!("solid:{}", l.t)),
            None => Value::Null,
        };
        let mut o = Map::new();
        o.insert("g".into(), l.g.map_or(Value::Null, Value::String));
        o.insert("host".into(), host);
        for (xk, xv) in l.extras {
            o.insert(xk, xv);
        }
        out.insert(k, Value::Object(o));
    }
    Value::Object(out)
}

fn state(doc: &Doc) -> Value {
    let (mut dims, mut ents) = (Vec::new(), Vec::new());
    for e in doc.space_entities(MODEL) {
        let v = e.to_value();
        let Some(id) = e.id else { continue };
        if let Geo::Dim(_) = e.geo {
            let mut o = Map::new();
            o.insert("id".into(), json!(id));
            o.insert("kind".into(), v.get("kind").cloned().unwrap_or(Value::Null));
            o.insert("assoc".into(), canon_assoc(doc, e));
            for k in POINTS {
                if let Some(p) = v.get(k).filter(|p| p.is_object()) {
                    o.insert(k.into(), p.clone());
                }
            }
            dims.push(Value::Object(o));
        } else {
            let mut o = Map::new();
            o.insert("id".into(), json!(id));
            o.insert("type".into(), v.get("type").cloned().unwrap_or(Value::Null));
            o.insert("hostTok".into(), json!(token_of(e).is_some()));
            for k in COORDS.iter().chain(["rot"].iter()) {
                if let Some(n) = v.get(*k).filter(|n| n.is_number()) {
                    o.insert((*k).into(), n.clone());
                }
            }
            ents.push(Value::Object(o));
        }
    }
    let by_id = |v: &mut Vec<Value>| v.sort_by_key(|x| x["id"].as_u64().unwrap_or(0));
    by_id(&mut dims);
    by_id(&mut ents);
    json!({ "dims": dims, "ents": ents, "notes": doc.notes.clone() })
}

fn p2(v: &Value) -> P2 {
    P2::new(v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn pick_of(v: &Value) -> Pick {
    if let Some(s) = v.get("solid") {
        return Pick::Solid(s.clone());
    }
    Pick::Feature(HostPick {
        id: v["id"].as_u64().unwrap_or(0),
        g: v["g"].as_str().unwrap_or("").to_string(),
        p: v.get("p").and_then(Value::as_array).map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)]),
    })
}

/// One step of a script inside an open change; returns the id an add made.
fn exec(doc: &mut Doc, step: &Value) -> (Option<u64>, Value) {
    let key = step.as_object().and_then(|o| o.keys().next().cloned()).unwrap_or_default();
    let n = |k: &str| step[k].as_f64().unwrap_or(0.0);
    let id = step[key.as_str()].as_u64().unwrap_or(0);
    match key.as_str() {
        "add" => {
            let e = doc.add(Entity::from_value(&step["add"])).unwrap();
            return (e.id, Value::Null);
        }
        "patch" => {
            let mut v = doc.get(id).unwrap().to_value();
            let mut with = step["with"].clone();
            let o = v.as_object_mut().unwrap();
            if let Some(w) = with.as_object_mut().and_then(|w| w.remove("wall")) {
                let mut xd = o.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
                xd.insert("CADCRAFT_WALL".into(), json!([[1000, w.to_string()]]));
                o.insert("xd".into(), Value::Object(xd));
            }
            for (k, x) in with.as_object().unwrap() {
                o.insert(k.clone(), x.clone());
            }
            doc.update(id, Entity::from_value(&v)).unwrap();
        }
        "move" => {
            let e = translate(doc.get(id).unwrap(), n("dx"), n("dy"));
            doc.update(id, e).unwrap();
        }
        "copy" => {
            let e = translate(doc.get(id).unwrap(), n("dx"), n("dy"));
            return (doc.add(e).unwrap().id, Value::Null);
        }
        "erase" => doc.remove(id).unwrap(),
        "tieWalls" => {
            let d = doc.get(id).unwrap().clone();
            let o = tie_to_walls(doc, &d).unwrap();
            doc.update(id, o).unwrap();
        }
        "tieBlocks" => {
            let d = doc.get(id).unwrap().clone();
            let refs: Vec<u64> = step["refs"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
            tie_to_blocks(doc, &d, &refs).unwrap();
        }
        "tieSolids" => {
            let d = doc.get(id).unwrap().clone();
            let zs: Vec<Option<f64>> = step["zs"].as_array().map_or(vec![], |a| a.iter().map(Value::as_f64).collect());
            tie_to_solids(doc, &d, &zs, None).unwrap();
        }
        "m3" => {
            let m = &step["m3"];
            let before: Arc<str> = Arc::from(m["before"].as_str().unwrap());
            let after: Arc<str> = Arc::from(m["after"].as_str().unwrap());
            doc.record_m3d(m["label"].as_str().unwrap(), Some(before), after).unwrap();
        }
        "undo" => {
            doc.undo();
        }
        "redo" => {
            doc.redo();
        }
        "reassoc" => {
            let picks = &step["picks"];
            let ep = if let Some(o) = picks.get("o") {
                match o.get("solid") {
                    Some(s) => ExtPicks::ObjectSolid(s.clone()),
                    None => ExtPicks::ObjectId(o["id"].as_u64().unwrap_or(0)),
                }
            } else {
                let mut list = Vec::new();
                for k in ["p1", "p2", "c"] {
                    if let Some(p) = picks.get(k) {
                        list.push((k.to_string(), pick_of(p)));
                    }
                }
                ExtPicks::Points(list)
            };
            let r = reassociate_ext(doc, id, &ep);
            return (None, if r.ok { json!({ "ok": true, "links": r.links }) } else { json!({ "error": "dim" }) });
        }
        "hostAt" => {
            let at = p2(&step["hostAt"]);
            let r = host_at_in(doc, at, step.get("except").and_then(Value::as_u64));
            return (
                None,
                r.map_or(Value::Null, |h| {
                    let mut o = json!({ "id": h.id, "g": h.g });
                    if let Some(p) = h.p {
                        o["p"] = json!([p[0], p[1]]);
                    }
                    o
                }),
            );
        }
        "features" => {
            let e = doc.get(id).unwrap().clone();
            let f: Vec<Value> = features_in(doc, &e).iter().map(|f| json!({ "g": f.g, "x": f.p.x, "y": f.p.y })).collect();
            return (None, Value::Array(f));
        }
        "point" => {
            let e = doc.get(id).unwrap().clone();
            let p = feature_point_in(doc, &e, step["g"].as_str().unwrap());
            return (None, p.map_or(Value::Null, |p| json!({ "x": p.x, "y": p.y })));
        }
        "disassoc" => {
            let ids: Vec<u64> = step["disassoc"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
            return (None, json!(dimassoc::disassociate(doc, &ids)));
        }
        other => panic!("step {other}"),
    }
    (None, Value::Null)
}

#[test]
fn dimassoc_ext_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/dimassoc_ext_oracle.json")).unwrap();
    let cat: Value = serde_json::from_str(include_str!("../../../../assets/lang/cadcraft/0.17.0/en.json")).unwrap();
    cc_cad::i18n::set_catalog(cc_cad::i18n::Catalog::new(&cat));
    dimassoc::install();
    install();
    for sc in all["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap();
        let mut doc = Doc::new();
        if name == "blocks" {
            for (k, b) in all["blocks"].as_object().unwrap() {
                doc.blocks.insert(k.clone(), Block::from_value(b));
            }
        }
        if name == "solids" {
            let snap: Arc<str> = Arc::from(all["solidsBefore"].as_str().unwrap());
            doc.change("build", |d| d.record_m3d("build", None, snap)).unwrap();
        }
        for (i, s) in sc["steps"].as_array().unwrap().iter().enumerate() {
            let at = format!("{name} step {i} {}", s["step"].to_string().chars().take(100).collect::<String>());
            doc.notes.clear();
            let step = &s["step"];
            let is_change = step.get("group").is_some()
                || ["add", "patch", "move", "copy", "erase", "tieWalls", "tieBlocks", "tieSolids", "m3"]
                    .iter()
                    .any(|k| step.get(*k).is_some());
            let (id, ids, out);
            if let Some(g) = step.get("group").and_then(Value::as_array) {
                let mut v = Vec::new();
                doc.change("g", |d| {
                    for st in g {
                        v.push(exec(d, st).0);
                    }
                    Ok(())
                })
                .unwrap();
                id = None;
                ids = Some(v);
                out = Value::Null;
            } else if is_change {
                let mut r = (None, Value::Null);
                doc.change("s", |d| {
                    r = exec(d, step);
                    Ok(())
                })
                .unwrap();
                (id, out) = r;
                ids = None;
            } else {
                (id, out) = exec(&mut doc, step);
                ids = None;
            }
            assert_eq!(id.map_or(Value::Null, |x| json!(x)), s["id"], "{at}: id");
            if let Some(v) = ids {
                assert_eq!(json!(v), s["ids"], "{at}: ids");
            }
            if !s["out"].is_null() {
                same(&out, &s["out"], &format!("{at}: out"));
            }
            same(&state(&doc), &s["state"], &at);
        }
    }
}
