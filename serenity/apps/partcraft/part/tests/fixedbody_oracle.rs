//! fixedbody.js and refimport.js (0.17.0) against the JS: `node tests/fixedbody_oracle.mjs <partcraft-0.17.0>/app > tests/data/fixedbody_oracle.json`
//! ran every function under node on small synthetic builds (a box, round and curved faces, an open and a welded body, colours, imports).

mod common;

use cc_part::{fixedbody as fb, jv, refimport as ri};
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/fixedbody_oracle.json");

fn body_of(part: &Value, regen: &Value) -> Value {
    cc_part::body_export::list_bodies(part, Some(regen))
        .first()
        .map(|b| b.to_json())
        .unwrap_or_else(|| json!({"id": "f1", "name": "none", "tris": [0], "volume": 0, "bbox": {"min": [0, 0, 0], "max": [1, 1, 1]}}))
}
fn put<T: Into<Value>>(r: Result<Value, T>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => json!({"__err": e.into()}),
    }
}
struct E(String);
impl From<E> for Value {
    fn from(e: E) -> Value {
        Value::String(e.0)
    }
}

fn run(c: &Value) -> Value {
    let a = &c["args"];
    match c["op"].as_str().unwrap_or("") {
        "exact" => fb::exact_surface_of(a).unwrap_or(Value::Null),
        "goes" => json!(fb::what_goes(a)),
        "capture" => {
            let body = if a["whole"].is_null() { body_of(&a["part"], &a["regen"]) } else { a["whole"].clone() };
            put(fb::capture_body(&a["part"], &a["regen"], &body, a["free"] == true).map_err(|e| E(e.key.to_string())))
        }
        "plan" => put(fb::plan_drop(&a["part"], &a["regen"]).map_err(|e| E(e.key.to_string()))),
        "add" => {
            let mut part = a["part"].clone();
            let r = fb::add_fixed_body(&mut part, &a["cap"], a["file"].as_str(), a["alone"] == true);
            put(r.map(|f| json!([f, part])).map_err(E))
        }
        "drop" => {
            let mut part = a["part"].clone();
            let plan = fb::plan_drop(&a["part"], &a["regen"]).unwrap_or(Value::Null);
            let r = fb::apply_drop(&mut part, &plan);
            put(r.map(|_| json!([plan, part])).map_err(E))
        }
        "ref" => {
            let p = if a.is_null() { json!({}) } else { a.clone() };
            let layers: Vec<Value> = ri::board_layers(&p).iter().map(|f| f["id"].clone()).collect();
            json!({"uses": ri::uses_reference_import(&p), "layers": layers, "ids": ri::import_reference_ids(&p), "carved": ri::carved_ids(&p),
                "bodies": ri::reference_imports(&p).iter().map(ri::RefBody::to_json).collect::<Vec<_>>()})
        }
        "feat" => {
            if a.is_null() {
                return json!([false, false, [], null, null]);
            }
            json!([ri::is_board_layer(a), ri::is_reference_import(a), ri::carved_solids(a), ri::solid_id(a, 0), ri::solid_id(a, 2)])
        }
        "addmesh" => {
            let list = ri::reference_imports(&a["part"]);
            let m = ri::add_reference_meshes(if a["mesh"].is_null() { None } else { Some(&a["mesh"]) }, &list);
            m.unwrap_or(Value::Null)
        }
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn fixedbody_and_refimport_match_the_js() {
    let _ = jv::num(0.0);
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        let Some(want) = c["out"].get("ok") else {
            continue;
        };
        let got = run(c);
        close(want, &got, &name, &mut bad);
    }
    assert!(cases.len() > 90, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
