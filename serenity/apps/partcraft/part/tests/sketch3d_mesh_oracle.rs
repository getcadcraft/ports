//! sketch3d-mesh.js (0.17.0), `meshPathFeature`, `sketch3dOf` and `stationsOf`, against the Node oracle:
//! `tests/data/sketch3d_mesh_oracle.json` was made by
//!   node tests/sketch3d_mesh_oracle.mjs <partcraft-0.17.0/app dir> tests/data/sketch3d_mesh_oracle.json
//! from the module as shipped. Every case is replayed and compared (1e-9 relative).

use cc_m3d::nurbs_curve::Curve;
use cc_part::sketch3d_mesh::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch3d_mesh_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: keys differ"));
                return;
            }
            for (k, v) in x {
                close(v, y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"), bad);
            }
        }
        (x, y) => {
            if x != y {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn sketch3d_mesh_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = d["cases"].as_array().expect("cases");
    let mut bad: Vec<String> = Vec::new();
    for (ci, c) in cases.iter().enumerate() {
        let i = &c["input"];
        let got: Value = match c["fn"].as_str().unwrap_or("") {
            "meshPathFeature" => json!({ "ok": mesh_path_feature(&i["f"], &i["part"]) }),
            "sketch3dOf" => {
                let features = i["features"].as_array().cloned().unwrap_or_default();
                let results = i["results"].as_object().cloned().unwrap_or_default();
                json!({ "ok": sketch3d_of(&features, &results, &i["it"]) })
            }
            "stationsOf" => {
                let order: Vec<Seg> = i["order"]
                    .as_array()
                    .expect("order")
                    .iter()
                    .map(|s| Seg {
                        a: v3(&s["a"]),
                        b: v3(&s["b"]),
                        curve: if s["curve"].is_null() {
                            None
                        } else {
                            let cv = &s["curve"];
                            Some(Curve {
                                deg: f(&cv["deg"]) as usize,
                                knots: cv["knots"].as_array().expect("knots").iter().map(f).collect(),
                                cvs: cv["cvs"].as_array().expect("cvs").iter().map(v3).collect(),
                                w: if cv["w"].is_null() { None } else { Some(cv["w"].as_array().expect("w").iter().map(f).collect()) },
                            })
                        },
                    })
                    .collect();
                match stations_of(&order) {
                    Ok(st) => json!({ "ok": st.iter().map(|s| json!({ "p": s.p, "t": s.t })).collect::<Vec<_>>() }),
                    Err(e) => json!({ "error": e }),
                }
            }
            other => panic!("no fn {other}"),
        };
        let expected = &c["out"];
        // a JS failure that is not one of the module's own words (a TypeError) only has to be a refusal here too
        if let (Some(e), Some(g)) = (expected["error"].as_str(), got["error"].as_str())
            && (e.starts_with("Cannot ") || e.starts_with("Invalid"))
        {
            let _ = g;
            continue;
        }
        close(expected, &got, &format!("#{ci} {} {}", c["fn"], i["name"]), &mut bad);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
