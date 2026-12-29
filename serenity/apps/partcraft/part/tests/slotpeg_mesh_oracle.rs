//! slotpeg-mesh.js (0.17.0) against the JS: `node tests/slotpeg_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/slotpeg_mesh_oracle.json`.
//! The solids were built by the JS on the real manifold-3d wasm: volume, triangle and vertex counts, bounds and surface area, the sizes, and the named faces.

mod p1common;

use cc_part::hw_lib::Lib;
use cc_part::jv;
use cc_part::slotpeg_mesh::slot_peg_solid;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/slotpeg_mesh_oracle.json");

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
fn slotpeg_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut built = 0;
    for c in jv::arr(root.get("calls")) {
        let f = un(&c["f"]);
        let res = c["res"].as_f64().unwrap_or(64.0);
        let id = format!("{res} {f}");
        let lib = Lib::new(res);
        let want = &c["out"];
        match (slot_peg_solid(&f, &lib), want.get("threw")) {
            (Ok(p), None) => {
                built += 1;
                let at = |q: [f64; 3]| [q[0] + 1.0, q[1] - 2.0, q[2] + 3.0];
                let dir = |d: [f64; 3]| [d[2], d[0], d[1]];
                let got = json!({"s": solid_summary(&p.m), "k": p.k.to_json(), "zc": jv::num(p.zc), "faces": p.faces(&at, &dir)});
                same(want, &got, &id, &mut bad);
            }
            (Err(e), Some(t)) => {
                if t.as_str() != Some(e.as_str()) {
                    bad.push(format!("{id}: JS threw {t}, Rust {e}"));
                }
            }
            (Ok(_), Some(t)) => bad.push(format!("{id}: JS threw {t}, Rust built it")),
            (Err(e), None) => bad.push(format!("{id}: Rust refused with {e}, JS built it")),
        }
    }
    assert!(built >= 60, "built {built}");
    report("slotpeg-mesh", &bad);
}
