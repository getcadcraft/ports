//! estatic2d.js (0.17.0) against the JS: `node tests/oracle_js/estatic2d.mjs <partcraft-0.17.0>/app > tests/data/estatic2d_oracle.json`.
//! Structured meshes with plates, a floating conductor, oil, axisymmetric and skewed meshes, and every refusal; the capacitance matrix,
//! voltages, fields, energy, peak, surface field and the Maxwell-stress force. Long geometry arrays are compared as count, sum, first, last.

mod p1common;

use cc_part::estatic2d::{Conductor, Mesh2d, Outer, Spec, maxwell_force, solve_electrostatic};
use cc_part::{js, jv};
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DATA: &str = include_str!("data/estatic2d_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn ints(v: Option<&Value>) -> Vec<i32> {
    jv::arr(v).iter().map(|x| x.as_i64().and_then(|i| i32::try_from(i).ok()).unwrap_or(0)).collect()
}
fn summ(a: &[f64]) -> Value {
    json!({"n": a.len(), "sum": jv::num(a.iter().fold(0.0, |s, v| s + v)), "first": a.first().copied().map(jv::num), "last": a.last().copied().map(jv::num)})
}
fn rows(a: &[Vec<f64>]) -> Value {
    Value::Array(a.iter().map(|r| jv::nums(r)).collect())
}

#[test]
fn estatic2d_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut solved, mut refused, mut forces) = (0, 0, 0);
    for c in jv::arr(Some(&root)) {
        let name = c["name"].as_str().unwrap_or("");
        let m = &c["mesh"];
        let mesh = Mesh2d {
            nodes: nums(m.get("nodes")),
            tris: jv::arr(m.get("tris")).iter().map(|x| usize::try_from(x.as_u64().unwrap_or(0)).unwrap_or(0)).collect(),
            region: ints(m.get("region")),
        };
        let s = &c["spec"];
        let mut epsr = BTreeMap::new();
        if let Some(o) = s.get("epsr").and_then(Value::as_object) {
            for (k, v) in o {
                if let (Ok(k), Some(v)) = (k.parse::<i32>(), v.as_f64()) {
                    epsr.insert(k, v);
                }
            }
        }
        let conductors = jv::arr(s.get("conductors"))
            .iter()
            .map(|x| Conductor {
                region: x["region"].as_i64().and_then(|i| i32::try_from(i).ok()).unwrap_or(0),
                volts: match x.get("volts") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(t)) => Some(js::str_num(t)),
                    Some(v) => v.as_f64(),
                },
            })
            .collect();
        let spec = Spec {
            region: s.get("region").map(|r| ints(Some(r))),
            epsr,
            conductors,
            outer: if s["outer"] == "ground" { Outer::Ground } else { Outer::Insulated },
            axisym: s["axisym"].as_bool().unwrap_or(false),
        };
        let want = &c["out"];
        match (solve_electrostatic(&mesh, &spec), want.get("threw")) {
            (Err(e), Some(w)) => {
                refused += 1;
                assert_eq!(Some(e), w.as_str(), "{name}");
            }
            (Ok(r), None) => {
                solved += 1;
                let g = &r.geom;
                let got = json!({
                    "V": jv::nums(&r.v), "Ex": jv::nums(&r.ex), "Ey": jv::nums(&r.ey), "Emag": jv::nums(&r.emag), "C": rows(&r.c), "Cindex": r.c_index,
                    "Cfull": rows(&r.c_full), "floating": r.floating.iter().map(|f| json!({"index": f.index, "region": f.region, "volts": jv::num(f.volts)})).collect::<Vec<_>>(),
                    "volts": jv::nums(&r.volts), "energy": jv::num(r.energy),
                    "peak": {"value": jv::num(r.peak.value), "at": jv::nums(&r.peak.at), "region": r.peak.region, "where": r.peak.whence},
                    "elementPeak": {"value": jv::num(r.element_peak.0), "at": jv::nums(&r.element_peak.1)}, "surfList": jv::nums(&r.surf_list),
                    "geom": {"area": summ(&g.area), "wt": summ(&g.wt), "cx": summ(&g.cx), "cy": summ(&g.cy), "gx": summ(&g.gx), "gy": summ(&g.gy), "er": summ(&g.er)},
                    "region": summ(&r.region.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()), "charge": jv::nums(&r.charge), "surfaceE": jv::nums(&r.surface_e),
                    "nodeCond": r.node_cond, "iterations": r.iterations,
                });
                same(&want["ok"], &got, name, &mut bad);
                for (i, b) in jv::arr(c.get("force")).iter().enumerate() {
                    let b = nums(Some(b));
                    let inside = |x: f64, y: f64| x > b[0] && x < b[1] && y > b[2] && y < b[3];
                    let f = maxwell_force(&mesh, &r, &inside, spec.axisym).expect("force");
                    forces += 1;
                    let got = json!({"fx": jv::num(f.fx), "fy": jv::num(f.fy), "edges": f.edges});
                    same(&want["force"][i], &got, &format!("{name} force {i}"), &mut bad);
                }
            }
            (a, b) => bad.push(format!("{name}: Rust {:?} against JS {b:?}", a.map(|_| "solved"))),
        }
    }
    assert!(solved >= 15 && refused >= 2 && forces >= 8, "{solved} {refused} {forces}");
    report("estatic2d", &bad);
}
