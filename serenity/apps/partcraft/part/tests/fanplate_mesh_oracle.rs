//! fanplate-mesh.js (0.17.0) against the JS: `node tests/fanplate_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/fanplate_mesh_oracle.json`.
//! The solids were built by the JS on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area; a refusal is
//! compared by its catalog key (the JS ran with no catalog).

mod p1common;

use cc_manifold::Manifold;
use cc_part::fanplate_mesh::fanplate_solid;
use cc_part::hw_lib::Lib;
use cc_part::i18n::F;
use cc_part::jv;
use cc_part::vec::Frame;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/fanplate_mesh_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
/// The JS saved an empty solid's bounds as +-Infinity; `solid_summary` writes null for them.
fn finite(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "Inf" || t == "-Inf" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(finite).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), finite(x))).collect()),
        other => other.clone(),
    }
}
fn key(k: &str, _: &[(&str, F)]) -> String {
    k.to_string()
}
fn body_of(boxes: &Value) -> Option<Manifold> {
    let list = jv::arr(Some(boxes));
    if list.is_empty() {
        return None;
    }
    let v3 = |x: &Value| {
        let a = jv::arr(Some(x));
        [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)]
    };
    let ms: Vec<Manifold> = list
        .iter()
        .map(|b| {
            let t = v3(&b["turn"]);
            Manifold::cube(v3(&b["size"]), false).translate(v3(&b["at"])).rotate(t[0], t[1], t[2])
        })
        .collect();
    Some(Manifold::union(&ms))
}

#[test]
fn fanplate_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut solids, mut refused) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let f = un(&c["f"]);
        let res = c["res"].as_f64().unwrap_or(64.0);
        let lib = Lib::new(res);
        let fr = Frame::from_json(&root["frames"][jv::s(c, "frame")]);
        let body = body_of(&root["bodies"][jv::s(c, "body")]);
        let id = format!("{} {} {} res {res}", jv::s(&f, "kind"), jv::s(c, "body"), jv::s(c, "frame"));
        let id = format!("{id} {f}");
        let got = fanplate_solid(&f, &lib, body.as_ref(), &fr, &key);
        let want = &c["out"];
        match (got, want.get("threw")) {
            (Ok(r), None) => {
                solids += 1;
                let g = json!({"s": solid_summary(&r.m), "info": r.info.unwrap_or(Value::Null), "warn": r.warn.map_or(Value::Null, Value::String)});
                same(&finite(want), &g, &id, &mut bad);
            }
            (Err(e), Some(t)) => {
                refused += 1;
                if t.as_str() != Some(e.as_str()) {
                    bad.push(format!("{id}: JS refused with {t}, Rust with {e}"));
                }
            }
            (Ok(_), Some(t)) => bad.push(format!("{id}: JS refused with {t}, Rust built it")),
            (Err(e), None) => bad.push(format!("{id}: Rust refused with {e}, JS built it")),
        }
    }
    assert!(solids >= 60 && refused >= 20, "solids {solids} refused {refused}");
    report("fanplate-mesh", &bad);
}
