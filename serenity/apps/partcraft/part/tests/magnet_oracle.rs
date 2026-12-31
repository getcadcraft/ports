//! magnet.js (0.17.0) against the JS: `tests/oracle_js/magnet_oracle.mjs` ran grids, B–H materials and whole solves (a coil, magnets, saturating
//! steel, a measured curve, loose tolerance, capped iterations, fixed nodes, errors) with Maxwell-stress forces under node:
//! `node tests/oracle_js/magnet_oracle.mjs <partcraft-0.17.0>/app > tests/data/magnet_oracle.json`.

mod common;

use cc_part::jv;
use cc_part::magnet as m;
use common::close;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/magnet_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn nums(v: &Value) -> Vec<f64> {
    jv::arr(Some(v)).iter().map(f).collect()
}
/// A JS number into JSON as the oracle saved it (a non-finite one is `{ $n }`).
fn n(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { json!({"$n": if x.is_nan() { "NaN" } else if x > 0.0 { "Infinity" } else { "-Infinity" }}) }
}
fn ns(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| n(*x)).collect())
}
fn material(d: &Value) -> Result<m::Material, String> {
    match d["kind"].as_str().unwrap_or("") {
        "linear" => Ok(m::linear(f(&d["mur"]))),
        "brauer" => Ok(m::brauer(f(&d["k1"]), f(&d["k2"]), f(&d["k3"]))),
        _ => {
            let pts: Vec<[f64; 2]> = jv::arr(d.get("points")).iter().map(|p| [f(&p[0]), f(&p[1])]).collect();
            m::table(&pts)
        }
    }
}
fn rect(v: &Value) -> [f64; 4] {
    let a = nums(v);
    [a[0], a[1], a[2], a[3]]
}

#[test]
fn magnetostatics_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in jv::arr(root.get("cases")).iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = nums(&c["args"]);
        let got: Result<Value, String> = match op {
            "gradedAxis" => {
                m::graded_axis(a[0], a[1], a[2], a[3], a.get(4).copied().unwrap_or(1.15), a.get(5).copied().unwrap_or(f64::INFINITY))
                    .map(|v| json!(v))
            }
            "gradedZone" => {
                m::graded_zone(a[0], a[1], a[2], a[3], a[4], a.get(5).copied().unwrap_or(1.15), a.get(6).copied().unwrap_or(f64::INFINITY))
                    .map(|v| json!(v))
            }
            "gridMesh" => {
                let g = m::grid_mesh(&nums(&c["args"][0]), &nums(&c["args"][1]));
                Ok(json!({"nodes": g.nodes, "tris": g.tris, "nx": g.nx, "ny": g.ny}))
            }
            "material" => material(&c["args"][0]).map(|q| {
                let b2s = [0.0, 1e-20, 1e-6, 0.04, 0.25, 0.5, 1.0, 1.5, 2.25, 3.24, 4.0, 5.0, 9.0, 100.0];
                let h = q
                    .h_of_b
                    .as_ref()
                    .map(|h| [0.0, 0.1, 0.5, 0.75, 1.0, 1.4, 1.8, 2.0, 2.1, 3.0].iter().map(|b| h(*b)).collect::<Vec<f64>>());
                json!({"nu": b2s.iter().map(|b| (q.nu)(*b)).collect::<Vec<_>>(), "dnu": b2s.iter().map(|b| (q.dnu)(*b)).collect::<Vec<_>>(),
                       "H": h, "mu0": q.mu0, "nu0": q.nu0, "mur": q.mur})
            }),
            "solve" => {
                let mesh = m::grid_mesh(&nums(&c["xs"]), &nums(&c["ys"]));
                let mut materials = HashMap::new();
                let mut err = None;
                for (k, d) in c["mats"].as_object().into_iter().flatten() {
                    match material(d) {
                        Ok(q) => {
                            materials.insert(k.parse::<i32>().unwrap_or(0), q);
                        }
                        Err(e) => err = Some(e),
                    }
                }
                let keyed = |v: &Value| -> HashMap<i32, f64> {
                    v.as_object().into_iter().flatten().map(|(k, x)| (k.parse().unwrap_or(0), f(x))).collect()
                };
                let br: HashMap<i32, [f64; 2]> =
                    c["br"].as_object().into_iter().flatten().map(|(k, x)| (k.parse().unwrap_or(0), [f(&x[0]), f(&x[1])])).collect();
                let fixed =
                    c["fixed"].as_object().map(|o| o.iter().map(|(k, x)| (k.parse::<usize>().unwrap_or(0), f(x))).collect::<Vec<_>>());
                let region: Vec<i32> = nums(&c["region"]).iter().map(|x| *x as i32).collect();
                let spec = m::Spec {
                    region: m::Region::Ids(region),
                    materials,
                    current: keyed(&c["cur"]),
                    br,
                    fixed,
                    tol: f(&c["tol"]),
                    max_iter: f(&c["maxIter"]) as usize,
                };
                match err {
                    Some(e) => Err(e),
                    None => m::solve_magnetostatic(&mesh, &spec).map(|r| {
                        let ins = rect(&c["inside"]);
                        let fo = m::maxwell(&mesh, &r, &|x, y| x >= ins[0] && x <= ins[1] && y >= ins[2] && y <= ins[3]);
                        json!({"A": ns(&r.a), "Bx": ns(&r.bx), "By": ns(&r.by), "Bmag": ns(&r.bmag), "energy": n(r.energy), "iterations": r.iterations,
                               "change": n(r.change), "converged": r.converged,
                               "force": {"fx": fo.fx, "fy": fo.fy, "torque": fo.torque, "edges": fo.edges},
                               "area": r.geom.area, "gx": r.geom.gx, "gy": r.geom.gy, "cx": r.geom.cx, "cy": r.geom.cy})
                    }),
                }
            }
            other => {
                bad.push(format!("#{i}: op {other}"));
                continue;
            }
        };
        common::compare(i, op, &c["out"], got, &mut bad, &mut 0);
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    let _ = close;
}
