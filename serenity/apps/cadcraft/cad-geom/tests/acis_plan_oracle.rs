//! acis_plan.rs (acis-plan.js; CadCraft 0.17.0) against the JavaScript. `tests/data/acis_plan_oracle.json` was made by running
//! the reference under node: `node acisplan_oracle.mjs > acis_plan_oracle.json` (meshes, tessellated bodies given to the module
//! through a stand-in reader that hands back the bodies in the item, and the fineness choice).

use cc_cad_geom::acis_plan::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn fl(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap(),
    }
}
fn fix(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" || s == "Infinity" || s == "-Infinity" => cc_cad::entity::num(fl(v)),
        Value::Array(a) => Value::Array(a.iter().map(fix).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), fix(x))).collect()),
        _ => v.clone(),
    }
}
fn bodies(v: &Value) -> Vec<Body> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|b| Body {
            positions: b["positions"].as_array().unwrap().iter().map(fl).collect(),
            triangles: b["triangles"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect(),
            face_of: b.get("faceOf").map(|f| f.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()),
            bbox: b.get("box").map(|x| {
                let a: Vec<f64> = x.as_array().unwrap().iter().map(fl).collect();
                [a[0], a[1], a[2], a[3], a[4], a[5]]
            }),
        })
        .collect()
}
fn wire_json(w: Option<Wire>) -> Value {
    match w {
        None => Value::Null,
        Some(w) => json!({"n": w.n, "segs": w.segs, "box": w.bbox}),
    }
}

#[test]
fn acis_plan_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/acis_plan_oracle.json")).unwrap();
    assert!(cases.len() > 70);
    let mut choice = AcisChoice::default();
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let wire_of_item = |item: &Value| -> Option<Wire> {
            let item = fix(item);
            let bs = item
                .get("acis")
                .and_then(|a| a.get("bodies"))
                .filter(|_| item["acis"].get("boom").is_none() && item["acis"].get("none").is_none())
                .map(bodies);
            // the stand-in reader answers null (no bodies) or throws for these two: no bodies either way
            let bs = if item.get("acis").is_some() && bs.is_none() { Some(Vec::new()) } else { bs };
            wire_of(&item, bs.as_deref())
        };
        let got: Value = match name {
            "meshWire" => wire_json(Some(mesh_wire(&fix(&c["mesh"]), c["type"].as_str().unwrap()))),
            "wireOf" => {
                if c["k"] == "acis no reader" {
                    wire_json(wire_of(&c["item"], None))
                } else if c["item"].is_null() {
                    Value::Null
                } else {
                    wire_json(wire_of_item(&c["item"]))
                }
            }
            "readerReady" => continue,
            "planBoxOf" | "wireBoxPrims" => {
                let wires: Vec<Option<Wire>> = c["items"].as_array().unwrap().iter().map(wire_of_item).collect();
                if name == "planBoxOf" {
                    plan_box_of(&wires).map_or(Value::Null, |b| json!({"minX": b.0, "minY": b.1, "maxX": b.2, "maxY": b.3}))
                } else {
                    Value::Array(
                        wire_box_prims(&wires)
                            .iter()
                            .map(|p| json!({"k": "L", "x1": p.x1, "y1": p.y1, "x2": p.x2, "y2": p.y2, "box": p.boxed}))
                            .collect(),
                    )
                }
            }
            "planCounts" => {
                let k = plan_counts(c["items"].as_array().unwrap());
                json!({"solids": k.solids, "surfaces": k.surfaces, "meshes": k.meshes})
            }
            "setAcisChoice" => {
                let cc = if c["c"] == "undef" { None } else { Some(&c["c"]) };
                let changed = choice.set(cc);
                assert_eq!(changed, c["changed"].as_bool().unwrap(), "#{n} changed");
                let q = match choice.quality() {
                    AcisQuality::Coarse => json!("coarse"),
                    AcisQuality::Normal => json!("normal"),
                    AcisQuality::Fine => json!("fine"),
                    AcisQuality::Custom { angle, sag, max_edge } => json!({"angle": angle, "sag": sag, "maxEdge": max_edge}),
                };
                json!({"choice": choice.to_value(), "quality": q})
            }
            other => panic!("unknown {other}"),
        };
        same(&got, want, &format!("#{n} {name} {}", c.get("k").unwrap_or(&Value::Null)));
    }
}
