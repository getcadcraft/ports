//! xlink-file.js and xref.js `ifcFromRecord` (xlink_file.rs; CadCraft 0.17.0) against the JavaScript. `tests/data/xlink_file_oracle.json`
//! was made by running the reference under node: `node ccfiles_oracle.mjs <dir>` (headers, hostile texts, restoreLinks on small block lists).

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

use cc_io_cad::xlink_file::*;
use serde_json::{Value, json};

fn head_json(h: Option<XlinkHead>) -> Value {
    match h {
        None => Value::Null,
        Some(h) => json!({"root": h.root, "parts": h.parts, "links": h.links.iter().map(|(n, l)| {
            let mut o = json!({"path": l.path, "link": {"state": l.state}});
            if let (Some(i), Some(m)) = (&l.ifc, o.as_object_mut()) {
                m.insert("ifc".into(), Value::Object(i.clone()));
            }
            json!([n, o])
        }).collect::<Vec<_>>()}),
    }
}
fn blocks_of(v: &Value) -> Vec<LinkBlock> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|b| LinkBlock {
            name: b["name"].as_str().unwrap().into(),
            entities: b["entities"].as_array().unwrap().clone(),
            xref: b.get("xref").and_then(Value::as_object).cloned(),
        })
        .collect()
}
fn blocks_json(b: &[LinkBlock]) -> Value {
    Value::Array(
        b.iter()
            .map(|x| {
                let mut o = json!({"name": x.name, "entities": x.entities});
                if let (Some(xr), Some(m)) = (&x.xref, o.as_object_mut()) {
                    m.insert("xref".into(), Value::Object(xr.clone()));
                }
                o
            })
            .collect(),
    )
}
fn text(v: &Value) -> Value {
    if v == "undef" { Value::Null } else { v.clone() }
}

#[test]
fn xlink_file_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/xlink_file_oracle.json")).unwrap();
    assert!(cases.len() > 50);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name}");
        let got = match name {
            "xlinkHeader" => {
                let parts: Vec<String> = c["parts"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().into()).collect();
                let links = c["links"].as_object().cloned().unwrap_or_default();
                json!(xlink_header(c["root"].as_str().unwrap(), &parts, &links))
            }
            "xlinkFromText" => head_json(xlink_from_text(&text(&c["t"]))),
            "ifcFromRecord" => ifc_from_record(&text(&c["t"])).map_or(Value::Null, Value::Object),
            "isXlinkBlock" => json!(c["n"].as_str().is_some_and(is_xlink_block)),
            "restoreLinks" => {
                let mut blocks = blocks_of(&c["blocks"]);
                let heads: Vec<(XlinkHead, usize)> = c["heads"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|h| {
                        let hd = &h["head"];
                        let links = hd["links"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|l| {
                                let v = &l[1];
                                (
                                    l[0].as_str().unwrap().to_string(),
                                    LinkInfo {
                                        path: v["path"].as_str().unwrap().into(),
                                        state: v["state"].as_str().unwrap().into(),
                                        ifc: v.get("ifc").and_then(Value::as_object).cloned(),
                                    },
                                )
                            })
                            .collect();
                        (
                            XlinkHead {
                                root: hd["root"].as_str().unwrap().into(),
                                parts: hd["parts"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().into()).collect(),
                                links,
                            },
                            h["blk"].as_u64().unwrap() as usize,
                        )
                    })
                    .collect();
                restore_links(&mut blocks, &heads);
                blocks_json(&blocks)
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
