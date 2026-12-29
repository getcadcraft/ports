//! seatpad-mesh.js (0.17.0) against the JS: `node tests/seatpad_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/seatpad_mesh_oracle.json`.
//! The solids were built under node on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area.
//! The oracle runs without a catalog, so a refusal or a note is its message key: the Rust is given the same wording.

mod p1common;

use cc_manifold::Manifold;
use cc_part::i18n::F;
use cc_part::jv;
use cc_part::kernel::Ctx;
use cc_part::seatpad_mesh::seatpad_tools_with;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};
use std::rc::Rc;

const DATA: &str = include_str!("data/seatpad_mesh_oracle.json");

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
fn key_only(key: &str, _vars: &[(&str, F)]) -> String {
    key.to_string()
}
fn f3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)]
}

#[test]
fn seatpad_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let bodies: Vec<Option<Rc<Manifold>>> = root["bodies"]
        .as_array()
        .expect("bodies")
        .iter()
        .map(|b| {
            let boxes: Vec<Manifold> = jv::arr(b.get("boxes"))
                .iter()
                .map(|x| {
                    let t = f3(&x["turn"]);
                    Manifold::cube(f3(&x["size"]), false).translate(f3(&x["at"])).rotate(t[0], t[1], t[2])
                })
                .collect();
            if boxes.is_empty() { None } else { Some(Rc::new(Manifold::union(&boxes))) }
        })
        .collect();
    let mut bad = Vec::new();
    let (mut made, mut refused) = (0, 0);
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        let f = un(&c["f"]);
        let part = json!({"resolution": c["res"]});
        let mut ctx = Ctx::new(&part);
        ctx.body = bodies[c["body"].as_u64().unwrap_or(0) as usize].clone();
        let id = format!("#{n} body {} res {} {f}", c["body"], c["res"]);
        let got = seatpad_tools_with(&f, &mut ctx, &key_only);
        let want = &c["out"];
        match (want.get("threw"), got) {
            (Some(w), Err(g)) => {
                refused += 1;
                same(w, &json!(g), &format!("{id} refusal"), &mut bad);
            }
            (Some(w), Ok(_)) => bad.push(format!("{id}: JS refused with {w}, Rust built it")),
            (None, Err(g)) => bad.push(format!("{id}: JS built it, Rust refused with {g}")),
            (None, Ok(out)) => {
                made += 1;
                let tools = out.tools.unwrap_or_default();
                let have = json!({
                    "tools": tools.iter().map(|q| json!({"op": q.op, "surfs": q.surfs, "s": solid_summary(&q.m)})).collect::<Vec<_>>(),
                    "info": out.info,
                    "warning": out.warning,
                    "cand": ctx.candidates.get(jv::s(&f, "id")).is_some(),
                });
                same(want, &have, &id, &mut bad);
            }
        }
    }
    assert!(made >= 60 && refused >= 30, "compared {made} solids and {refused} refusals");
    report("seatpad-mesh", &bad);
}
