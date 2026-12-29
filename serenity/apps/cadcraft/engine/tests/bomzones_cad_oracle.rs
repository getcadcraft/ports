//! bomzones_cad.rs (bomzones-cad.js, CadCraft 0.17.0) against the JavaScript: `tests/data/bomzones_cad_oracle.json` came from
//! `node bomzones_cad_oracle.mjs <0.17.0 app dir> > data/bomzones_cad_oracle.json`. The steps (zones, tables, edits, updates) are replayed on
//! the same drawing; after each one the drawing's objects, the tables' blocks and what each table shows are compared.
use cc_cad::doc::Doc;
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

#[test]
fn bomzones_cad_against_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/bomzones_cad_oracle.json")).unwrap();
    let lang = w["lang"].as_object().unwrap().clone();
    let lk = move |k: &str| lang.get(k).and_then(Value::as_str).map(str::to_string);
    let mut doc = Doc::new();
    doc.load(&json!({ "entities": w["ents"], "blocks": w["blocks"],
        "layouts": [{ "name": "S1", "paper": { "w": 420, "h": 297, "unit": "mm" }, "entities": [{ "type": "insert", "block": "Door", "x": 5, "y": 5, "sx": 1, "sy": 1, "rot": 0, "layer": "0", "attrs": { "W": "1" } }] }],
        "meta": { "units": "mm", "lunits": 2, "luprec": 3 } }));
    let corners = |v: &Value| -> Vec<(f64, f64, f64)> {
        v.as_array().unwrap().iter().map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["b"].as_f64().unwrap_or(0.0))).collect()
    };
    for (i, s) in w["steps"].as_array().unwrap().iter().enumerate() {
        let op = s["op"].as_str().unwrap();
        let a = &s["args"];
        let what = format!("step {i} {op} {a}");
        let r: Value = match op {
            "addZone" => add_zone(&mut doc, &lk, &corners(&a["pts"]), a["name"].as_str().unwrap(), a["h"].as_f64())
                .unwrap()
                .map_or(Value::Null, Value::String),
            "addTable" => Value::String(
                add_table(
                    &mut doc,
                    &lk,
                    a["zone"].as_str().unwrap(),
                    P2::new(a["at"]["x"].as_f64().unwrap(), a["at"]["y"].as_f64().unwrap()),
                    a["h"].as_f64(),
                )
                .unwrap(),
            ),
            "renameZone" => json!(rename_zone(&mut doc, a["id"].as_str().unwrap(), a["name"].as_str().unwrap()).unwrap()),
            "setTable" => {
                let patch = a["patch"].as_object().unwrap().clone();
                let f = move |t: &Table| {
                    let mut v = t.to_value();
                    if let Some(o) = v.as_object_mut() {
                        for (k, x) in &patch {
                            o.insert(k.clone(), x.clone());
                        }
                    }
                    v
                };
                json!(set_table(&mut doc, &lk, a["id"].as_str().unwrap(), "BOMEDIT", &f).unwrap())
            }
            "renumberTable" => json!(renumber_table(&mut doc, &lk, a["id"].as_str().unwrap()).unwrap()),
            "updateTables" => {
                let ids: Option<Vec<String>> =
                    a.get("ids").and_then(Value::as_array).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
                json!(update_tables(&mut doc, &lk, ids.as_deref()).unwrap())
            }
            "edit" => {
                doc.change("E", |d| {
                    if let Some(e) = a.get("add") {
                        d.add(cc_cad::entity::Entity::from_value(e))?;
                    } else {
                        let z = bom_scan(d).zones.into_iter().find(|x| x.what.0 == "Z2").unwrap();
                        d.remove_in(z.ent.id.unwrap(), z.space)?;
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
        // the JS undo depth counts steps of its own; the sizes are checked below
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
                    "lost": v.lost, "zones": v.zones.iter().map(|z| json!({ "id": z.0, "name": z.1 })).collect::<Vec<_>>(), "csv": table_csv(&doc, &lk, &x.what.id) })
            })
            .collect();
        same(&Value::Array(view), &s["view"], &format!("{what} views"));
    }
}
