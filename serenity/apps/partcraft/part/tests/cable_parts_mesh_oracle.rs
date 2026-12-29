//! cable-parts-mesh.js (0.17.0) against the JS: `node tests/cable_parts_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/cable_parts_mesh_oracle.json`.
//! The solids were built by the JS on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area. A chain with
//! end brackets is compared by volume, bounds and area only: the JS simplifies the bracket (`Manifold.simplify`), which this tree's kernel does not have.

mod p1common;

use cc_part::cable_parts::channel_plan;
use cc_part::cable_parts_mesh as m;
use cc_part::hw_lib::Lib;
use cc_part::jv;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cable_parts_mesh_oracle.json");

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
fn pts(v: &[[f64; 2]]) -> Value {
    json!(v.iter().map(|q| q.map(jv::num)).collect::<Vec<_>>())
}
/// The summary without the counts (a chain with end brackets).
fn loose(v: &Value) -> Value {
    let mut o = v.clone();
    if let Some(m) = o.as_object_mut() {
        m.remove("numTri");
        m.remove("numVert");
    }
    o
}
fn close(want: &Value, got: &Value, id: &str, bad: &mut Vec<String>) {
    let (w, g) = (loose(want), loose(got));
    // the same numbers to 1e-6 (the simplified JS bracket against the unsimplified one)
    let rel = |a: f64, b: f64| (a - b).abs() <= 1e-6 * 1.0_f64.max(a.abs()).max(b.abs());
    for k in ["volume", "area"] {
        let (a, b) = (w[k].as_f64().unwrap_or(f64::NAN), g[k].as_f64().unwrap_or(f64::NAN));
        if !rel(a, b) {
            bad.push(format!("{id}.{k}: JS {a} != Rust {b}"));
        }
    }
    for k in ["lo", "hi"] {
        for i in 0..3 {
            let (a, b) = (w[k][i].as_f64().unwrap_or(f64::NAN), g[k][i].as_f64().unwrap_or(f64::NAN));
            if !rel(a, b) {
                bad.push(format!("{id}.{k}[{i}]: JS {a} != Rust {b}"));
            }
        }
    }
}

#[test]
fn cable_parts_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut solids, mut runs) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let f = un(&c["f"]);
        let res = c["res"].as_f64().unwrap_or(64.0);
        let lib = Lib::new(res);
        let id = format!("{} res {res}", jv::s(&f, "kind"));
        let id = format!("{id} {}", f);
        let want = &c["out"];
        if want.get("threw").is_some() {
            continue;
        }
        if jv::s(&f, "fitting") == "path" {
            runs += 1;
            let run = match m::path_channel(&f, &lib) {
                Ok(r) => r,
                Err(e) => {
                    bad.push(format!("{id}: Rust refused: {e}"));
                    continue;
                }
            };
            let got_list: Vec<Value> = run.list.iter().map(|x| json!({"role": x.role, "i": x.i, "s": solid_summary(&x.m)})).collect();
            let got = json!({"seated": run.seated, "planar": run.planar, "pieces": run.pieces, "list": got_list});
            same(want, &got, &id, &mut bad);
        } else {
            solids += 1;
            let m_ = m::cable_solid(&f, &lib);
            let ended = jv::s(&f, "kind") == "cablechain" && matches!(jv::s(&f, "ends"), "both" | "fixed" | "moving");
            if ended {
                close(want, &solid_summary(&m_), &id, &mut bad);
            } else {
                same(want, &solid_summary(&m_), &id, &mut bad);
            }
        }
    }
    assert!(solids >= 30 && runs >= 30, "solids {solids} runs {runs}");
    for (i, o) in jv::arr(root.get("outlines")).iter().enumerate() {
        let f = un(&o["f"]);
        let p = channel_plan(&f);
        same(&o["channel"], &pts(&m::channel_outline(&f, &p)), &format!("channelOutline #{i}"), &mut bad);
        same(&o["channelDefault"], &pts(&m::channel_outline(&f, &channel_plan(&f))), &format!("channelOutline default #{i}"), &mut bad);
        same(&o["lid"], &pts(&m::lid_outline(&f, &p, false)), &format!("lidOutline #{i}"), &mut bad);
        same(&o["lidBeads"], &pts(&m::lid_outline(&f, &p, true)), &format!("lidOutline beads #{i}"), &mut bad);
        same(&o["lidDefault"], &pts(&m::lid_outline(&f, &p, true)), &format!("lidOutline default #{i}"), &mut bad);
    }
    report("cable-parts-mesh", &bad);
}
