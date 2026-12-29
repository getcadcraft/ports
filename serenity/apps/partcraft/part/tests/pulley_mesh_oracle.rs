//! pulley-mesh.js (0.17.0) against the JS: `node tests/pulley_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/pulley_mesh_oracle.json`.
//! The solids were built under node on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area.

mod p1common;

use cc_part::hardware::screw;
use cc_part::jv;
use cc_part::pulley::{Groove, tooth_groove};
use cc_part::pulley_mesh as m;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/pulley_mesh_oracle.json");

fn tap(name: &str) -> Option<f64> {
    screw(name).map(|s| s.tap)
}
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

#[test]
fn pulley_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut solids = 0;
    for o in root["feats"].as_array().expect("feats") {
        let f = un(&o["f"]);
        let id = format!("{}", f);
        let g: Groove = tooth_groove(&f);
        let teeth = jv::s(&f, "groove") == "teeth";
        if !o["outline16"].is_null() {
            same(&o["outline16"], &pts(&m::pulley_outline(&f, 16.0)), &format!("outline {id}"), &mut bad);
            same(&o["side16"], &pts(&m::groove_side(&f, &g, 16.0)), &format!("side {id}"), &mut bad);
        }
        if !teeth {
            same(&o["section16"], &pts(&m::pulley_section(&f, 16.0)), &format!("section {id}"), &mut bad);
        }
        for res in [16usize, 64] {
            let want = &o[format!("solid{res}")];
            if want.get("threw").is_some() {
                continue;
            }
            solids += 1;
            same(want, &solid_summary(&m::pulley_solid(&f, res, 1e-3, &tap)), &format!("solid {res} {id}"), &mut bad);
        }
    }
    assert!(solids >= 50, "only {solids} solids compared");
    for b in root["belts"].as_array().expect("belts") {
        let (r1, r2, c) = (b["r1"].as_f64().unwrap_or(0.0), b["r2"].as_f64().unwrap_or(0.0), b["C"].as_f64().unwrap_or(0.0));
        let p = m::belt_path(r1, r2, c);
        let id = format!("belt {r1} {r2} {c}");
        same(&b["total"], &json!(p.total), &format!("{id} total"), &mut bad);
        same(&b["th1"], &json!(p.th1), &format!("{id} th1"), &mut bad);
        same(&b["thb"], &json!(p.thb), &format!("{id} thb"), &mut bad);
        same(&b["al"], &json!(p.al), &format!("{id} al"), &mut bad);
        same(&b["S"], &json!(p.s), &format!("{id} S"), &mut bad);
        for (i, q) in b["segs"].as_array().expect("segs").iter().enumerate() {
            let s = &p.segs[i];
            let have = json!({"len": s.len, "s0": s.s0, "r": s.r, "a0": s.a0, "sweep": s.sweep, "a": s.a, "from": s.from, "c": s.c});
            for k in ["len", "s0"] {
                same(&q[k], &have[k], &format!("{id} seg{i}.{k}"), &mut bad);
            }
            if s.arc {
                for k in ["r", "a0", "sweep", "c"] {
                    same(&q[k], &have[k], &format!("{id} seg{i}.{k}"), &mut bad);
                }
            } else {
                same(&q["a"], &have["a"], &format!("{id} seg{i}.a"), &mut bad);
                same(&q["from"], &have["from"], &format!("{id} seg{i}.from"), &mut bad);
            }
        }
        for a in b["at"].as_array().expect("at") {
            let got = p.at(a["s"].as_f64().unwrap_or(0.0));
            same(&a["v"], &json!(got.map(jv::num)), &format!("{id} at {}", a["s"]), &mut bad);
        }
    }
    report("pulley-mesh", &bad);
}
