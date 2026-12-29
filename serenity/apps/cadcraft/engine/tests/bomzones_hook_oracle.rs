//! bomzones_cad.rs `bom_hook` (bomzones-cad.js, CadCraft 0.17.0) against the JavaScript with its hook installed:
//! `tests/data/bomzones_hook_oracle.json` came from `node bomzones_hook_oracle.mjs <0.17.0 app dir> > data/bomzones_hook_oracle.json`. The
//! steps (zones, tables, edits that the hook answers) are replayed on the same drawing; after each one the drawing's objects, the tables' blocks and what each table shows are compared.
use cc_cad::doc::{Doc, DocError, EntOp};
use cc_cad_geom::bomzones::Table;
use cc_engine::bomzones_cad::*;
use cc_geom::P2;
use serde_json::{Map, Value, json};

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
const KEYS: [&str; 21] = [
    "id", "type", "layer", "x", "y", "h", "s", "ha", "va", "rot", "block", "sx", "sy", "xd", "closed", "pts", "x1", "y1", "x2", "y2",
    "attrs",
];
fn pick(e: &Value) -> Value {
    Value::Object(
        KEYS.iter().filter_map(|k| e.get(*k).filter(|v| !v.is_null()).map(|v| (k.to_string(), v.clone()))).collect::<Map<String, Value>>(),
    )
}
fn snap(doc: &Doc) -> Value {
    let lay = doc.layouts.first().map(|l| l.space);
    let blocks: Vec<Value> = doc
        .blocks
        .iter()
        .filter(|(n, _)| n.starts_with("CC-BOM-"))
        .map(|(n, b)| json!({ "n": n, "base": {"x": b.base.x, "y": b.base.y}, "ents": b.entities.iter().map(|e| pick(&e.to_value())).collect::<Vec<_>>() }))
        .collect();
    json!({ "model": doc.model().map(|e| pick(&e.to_value())).collect::<Vec<_>>(),
        "layout": lay.map(|s| doc.space_entities(s).map(|e| pick(&e.to_value())).collect::<Vec<_>>()).unwrap_or_default(),
        "blocks": blocks, "layers": doc.layers.keys().collect::<Vec<_>>(), "undo": doc.undo_stack.len() })
}

static LANG: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
fn lookup(k: &str) -> Option<String> {
    LANG.get()?.get(k).and_then(Value::as_str).map(str::to_string)
}
fn hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    bom_hook(doc, &lookup, ops, false)
}
fn find_space(doc: &Doc, id: u64) -> u64 {
    let mut spaces = vec![cc_cad::doc::MODEL];
    spaces.extend(doc.layouts.iter().map(|l| l.space));
    spaces.into_iter().find(|s| doc.get_in(*s, id).is_some()).unwrap()
}

#[test]
fn bomzones_hook_against_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/bomzones_hook_oracle.json")).unwrap();
    let _ = LANG.set(w["lang"].as_object().unwrap().clone());
    cc_cad::doc::install_op_hook(hook);
    let lk = lookup;
    let mut doc = Doc::new();
    doc.load(&json!({ "entities": w["ents"], "blocks": w["blocks"],
        "layouts": [{ "name": "S1", "paper": { "w": 420, "h": 297, "unit": "mm" }, "entities": [{ "type": "insert", "block": "Door", "x": 5, "y": 5, "sx": 1, "sy": 1, "rot": 0, "layer": "0", "attrs": { "W": "1" } }] }],
        "meta": { "units": "mm", "lunits": 2, "luprec": 3 } }));
    let sq = |x0: f64, y0: f64, x1: f64, y1: f64| vec![(x0, y0, 0.0), (x1, y0, 0.0), (x1, y1, 0.0), (x0, y1, 0.0)];
    for (i, s) in w["steps"].as_array().unwrap().iter().enumerate() {
        let op = s["op"].as_str().unwrap();
        let a = &s["args"];
        let what = format!("step {i} {op} {a}");
        let r: Value = match op {
            "addZone" => add_zone(&mut doc, &lk, &sq(0.0, 0.0, 5.0, 5.0), "Rooms", None).unwrap().map_or(Value::Null, Value::String),
            "addTable" => {
                let first = i == 1;
                Value::String(
                    add_table(&mut doc, &lk, if first { "Z1" } else { "" }, P2::new(50.0, if first { 50.0 } else { -50.0 }), None).unwrap(),
                )
            }
            "setTable" => {
                let f = |t: &Table| {
                    let mut v = t.to_value();
                    v["frozen"] = json!(true);
                    v["objects"] = json!(true);
                    v
                };
                json!(set_table(&mut doc, &lk, "T2", "BOMEDIT", &f).unwrap())
            }
            "updateTables" => json!(update_tables(&mut doc, &lk, None).unwrap()),
            "edit" => {
                // the ids in the steps are the drawing's own (both sides number objects alike)
                let ops = a.as_array().unwrap().clone();
                doc.change("E", |d| {
                    for o in &ops {
                        if let Some(e) = o.get("add") {
                            d.add(cc_cad::entity::Entity::from_value(e))?;
                        } else if let Some(id) = o.get("update").and_then(Value::as_u64) {
                            let sp = find_space(d, id);
                            let mut v = d.get_in(sp, id).unwrap().to_value();
                            for (k, x) in o["patch"].as_object().unwrap() {
                                v[k] = x.clone();
                            }
                            d.update_in(id, cc_cad::entity::Entity::from_value(&v), sp)?;
                        } else if let Some(id) = o.get("remove").and_then(Value::as_u64) {
                            let sp = find_space(d, id);
                            d.remove_in(id, sp)?;
                        } else if let Some(id) = o.get("copy").and_then(Value::as_u64) {
                            let sp = find_space(d, id);
                            let mut v = d.get_in(sp, id).unwrap().to_value();
                            v.as_object_mut().unwrap().remove("id");
                            let (dx, dy) = (o["dx"].as_f64().unwrap(), o["dy"].as_f64().unwrap());
                            if let Some(p) = v.get_mut("pts").and_then(Value::as_array_mut) {
                                for q in p {
                                    q["x"] = json!(q["x"].as_f64().unwrap() + dx);
                                    q["y"] = json!(q["y"].as_f64().unwrap() + dy);
                                }
                            } else {
                                v["x"] = json!(v["x"].as_f64().unwrap() + dx);
                                v["y"] = json!(v["y"].as_f64().unwrap() + dy);
                            }
                            d.add_in(cc_cad::entity::Entity::from_value(&v), sp)?;
                        }
                    }
                    Ok(())
                })
                .unwrap();
                json!(1)
            }
            _ => unreachable!(),
        };
        same(&r, &s["r"], &format!("{what} result"));
        let mut got = snap(&doc);
        let mut want = s["snap"].clone();
        got["undo"] = Value::Null;
        want["undo"] = Value::Null;
        same(&got, &want, &format!("{what} drawing"));
        let reg = bom_scan(&doc);
        let view: Vec<Value> = reg
            .tables
            .iter()
            .map(|x| {
                let v = table_view(&doc, &lk, &x.what.id).unwrap();
                json!({ "id": v.id, "table": v.table.to_value(), "result": v.result.as_ref().map(|r| r.to_value()), "zone": v.zone.as_ref().map(|z| json!({ "id": z.0, "name": z.1 })),
                    "lost": v.lost, "csv": table_csv(&doc, &lk, &x.what.id) })
            })
            .collect();
        same(&Value::Array(view), &s["view"], &format!("{what} views"));
    }
}
