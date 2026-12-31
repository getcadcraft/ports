//! xrec_dwg.rs (xrec.js `xrecFromDwg` and `linkXrec`, CadCraft 0.17.0) against the JavaScript. `tests/data/xrec_dwg_oracle.json` was made by
//! `node tests/oracle_js/xrec_dwg_oracle.mjs <0.17.0 app dir> > tests/data/xrec_dwg_oracle.json`: models with good, reserved, damaged and hostile
//! records (the records read and the entries left out), and entities linked to dictionaries of their own (the objects to write).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::HashMap;

use cc_io_cad::jsv;
use cc_io_cad::xrec_dwg::{link_xrec, xrec_from_dwg};
use cc_io_dwg::value::{Obj, V};
use serde_json::Value;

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
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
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
fn obj(v: &Value) -> Obj {
    match jsv::from_json(v) {
        V::Obj(o) => o,
        _ => Obj::new(),
    }
}

#[test]
fn xrec_from_dwg_like_the_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/xrec_dwg_oracle.json")).unwrap();
    for c in all["from"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let objs: Vec<V> = c["objs"].as_array().unwrap().iter().map(jsv::from_json).collect();
        let by_h: HashMap<String, &V> = objs
            .iter()
            .map(|o| {
                (
                    jsv::to_str(match o {
                        V::Obj(o) => o.get("handle"),
                        _ => None,
                    }),
                    o,
                )
            })
            .collect();
        let (records, skipped) = xrec_from_dwg(&obj(&c["e"]), &by_h);
        let want = &c["result"];
        same(&records.unwrap_or(Value::Null), &want["records"], name);
        assert_eq!(skipped as f64, want["skipped"].as_f64().unwrap(), "{name}: skipped");
    }
}

#[test]
fn link_xrec_like_the_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/xrec_dwg_oracle.json")).unwrap();
    for c in all["link"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut ents: Vec<Obj> = c["pending"].as_array().unwrap().iter().map(|p| obj(&p[0])).collect();
        let xrecs: Vec<Value> = c["pending"].as_array().unwrap().iter().map(|p| p[1].clone()).collect();
        let objects: Vec<V> = c["objects"].as_array().unwrap().iter().map(jsv::from_json).collect();
        let before = objects.clone();
        let mut pending: Vec<(&mut Obj, &Value)> = ents.iter_mut().zip(&xrecs).collect();
        let out = link_xrec(&mut pending, &objects);
        assert_eq!(objects, before, "{name}: the objects given are not changed");
        let got: Vec<Value> = out.iter().map(jsv::to_json).collect();
        same(&Value::Array(got), &c["result"], name);
        let got_e: Vec<Value> = ents.iter().map(|e| jsv::to_json(&V::Obj(e.clone()))).collect();
        same(&Value::Array(got_e), &c["entities"], &format!("{name}: entities"));
        assert_eq!(c["objectsUntouched"], true);
    }
}
