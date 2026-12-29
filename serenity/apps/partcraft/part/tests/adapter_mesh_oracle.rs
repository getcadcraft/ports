//! adapter-mesh.js (0.17.0) against the JS: `node tests/adapter_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/adapter_mesh_oracle.json`.
//! The solids were built by the JS on the real manifold-3d wasm: volume, triangle and vertex counts, bounds and surface area, the facts, the named faces,
//! and the words of a refusal.

mod p1common;

use cc_part::adapter_mesh::adapter_solid;
use cc_part::i18n::{F, fill, t};
use cc_part::jv;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/adapter_mesh_oracle.json");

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

#[test]
fn adapter_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    // the JS module registers its own English words (`ADAPTER_EN`); the catalogs here do not carry the refusals yet
    let en = root["en"].clone();
    let say = |k: &str, v: &[(&str, F)]| match en.get(k).and_then(Value::as_str) {
        Some(w) => fill(w, v),
        None => t(k, v),
    };
    let mut bad = Vec::new();
    let (mut built, mut refused) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let f = un(&c["f"]);
        let res = c["res"].as_f64().unwrap_or(64.0);
        let id = format!("{res} {f}");
        let want = &c["out"];
        match (adapter_solid(&f, res, &say), want.get("threw")) {
            (Ok(p), None) => {
                built += 1;
                let at = |q: [f64; 3]| [q[0] + 1.0, q[1] - 2.0, q[2] + 3.0];
                let dir = |d: [f64; 3]| [d[2], d[0], d[1]];
                let got = json!({"s": solid_summary(&p.m), "info": p.info, "surfs": p.surfs(&at, &dir)});
                same(want, &got, &id, &mut bad);
            }
            (Err(e), Some(w)) => {
                refused += 1;
                if w.as_str() != Some(e.as_str()) {
                    bad.push(format!("{id}: JS threw {w}, Rust {e}"));
                }
            }
            (Ok(_), Some(w)) => bad.push(format!("{id}: JS threw {w}, Rust built it")),
            (Err(e), None) => bad.push(format!("{id}: Rust refused with {e}, JS built it")),
        }
    }
    assert!(built >= 60 && refused >= 4, "built {built}, refused {refused}");
    report("adapter-mesh", &bad);
}
