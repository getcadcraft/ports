//! gear-hypoid.js (0.17.0) against the JS: `node tests/gear_hypoid_oracle.mjs <partcraft-0.17.0>/app > tests/data/gear_hypoid_oracle.json`.
//! Every case is replayed on five pairs and fourteen refused ones: `hypoidDims`, `wheelFlank`, `contactAt`, `pinionBlank`, `pinionFlank`
//! with `hypoidCheck`, `hypoidBuild` (flank grids, check, readout, `wheelRim`, `hypoidMatrix`, both meshes summarised by count, sum,
//! first and last numbers, tag counts and volume) and the problems.

mod common;

use cc_part::gear_hypoid as h;
use common::{close, plain};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/gear_hypoid_oracle.json");

fn arr(a: &[f64]) -> Value {
    let n = a.len();
    json!({ "n": n, "sum": a.iter().fold(0.0, |s, v| s + v), "first": a.iter().take(6).collect::<Vec<_>>(), "last": a[n.saturating_sub(6)..].to_vec() })
}
fn mesh_sum(m: &h::HypMesh) -> Value {
    let mut tags = serde_json::Map::new();
    for t in &m.tags {
        let c = tags.get(*t).and_then(Value::as_u64).unwrap_or(0) + 1;
        tags.insert((*t).to_string(), json!(c));
    }
    let tri: Vec<f64> = m.tri.iter().map(|x| f64::from(*x)).collect();
    json!({ "pos": arr(&m.pos), "tri": arr(&tri), "tags": tags, "volume": m.volume })
}
fn readout(p: &Value) -> Value {
    match h::hypoid_readout(p) {
        Ok(v) => v,
        Err(e) => json!({ "problem": e.to_json() }),
    }
}

#[test]
fn hypoid_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    assert!(cases.len() > 30);
    let mut bad = Vec::new();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let p = &c["p"];
        let tag = format!("#{n} {op} {}", c["name"].as_str().unwrap_or(""));
        let got: Value = match op {
            "dims" => {
                let dims = match h::hypoid_dims(p) {
                    Ok(d) => d.to_json(),
                    Err(e) => json!({ "problem": e.to_json() }),
                };
                json!({ "dims": dims, "problem": h::hypoid_problem(p).map_or(Value::Null, |e| e.to_json()) })
            }
            "wheelFlank" => {
                let (l, r) = h::wheel_flank(p, 6, 4).expect("a pair");
                let flat = |g: &Vec<Vec<h::FlankAt>>| -> Vec<f64> {
                    g.iter().flatten().flat_map(|c| c.p.iter().chain(c.n.iter()).copied()).collect()
                };
                let corner: Vec<f64> = [l[0][0].p, l[0][0].n].concat();
                json!({ "left": arr(&flat(&l)), "right": arr(&flat(&r)), "corner": corner })
            }
            "contactAt" => {
                let d = h::hypoid_dims(p).expect("pair");
                Value::Array(
                    c["pts"]
                        .as_array()
                        .expect("pts")
                        .iter()
                        .map(|q| {
                            h::contact_at(
                                &d,
                                q["side"].as_f64().unwrap_or(1.0),
                                q["rho"].as_f64().unwrap_or(0.0),
                                q["eta"].as_f64().unwrap_or(0.0),
                                None,
                            )
                            .map_or(Value::Null, |x| x.to_json())
                        })
                        .collect(),
                )
            }
            "blank" => {
                let d = h::hypoid_dims(p).expect("pair");
                Value::Array(
                    c["zs"]
                        .as_array()
                        .expect("zs")
                        .iter()
                        .map(|z| {
                            let (tip, root) = h::pinion_blank(&d, z.as_f64().unwrap_or(0.0));
                            json!({ "tip": tip, "root": root })
                        })
                        .collect(),
                )
            }
            "flank" => {
                let d = h::hypoid_dims(p).expect("pair");
                match h::pinion_flank(&d, 6, 4) {
                    None => Value::Null,
                    Some(fl) => {
                        let mut o = fl.to_json();
                        jv_set(&mut o, "check", h::hypoid_check(&d, &fl, 12, 0.0).to_json());
                        jv_set(&mut o, "lead", h::hypoid_check(&d, &fl, 12, 0.05).to_json());
                        o
                    }
                }
            }
            "build" => match h::hypoid_build(p) {
                Err(e) => json!({ "problem": e.to_json() }),
                Ok(b) => json!({
                    "flank": b.flank.to_json(), "check": b.check.to_json(), "readout": readout(p), "rim": h::wheel_rim(&b.d).to_json(),
                    "matrix": h::hypoid_matrix(&b.d), "pinion": mesh_sum(&h::pinion_mesh(&b)), "wheel": mesh_sum(&h::wheel_mesh(&b)),
                }),
            },
            other => panic!("unknown op {other}"),
        };
        if op == "build" && c.get("readout").is_some() {
            close(&c["readout"], &plain(&readout(p)), &format!("{tag} readout"), &mut bad);
        }
        close(&c["out"], &plain(&got), &tag, &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first: {:?}", bad.len(), &bad[..bad.len().min(12)]);
}

fn jv_set(o: &mut Value, k: &str, v: Value) {
    if let Some(m) = o.as_object_mut() {
        m.insert(k.to_string(), v);
    }
}
