//! JS-oracle test for `cc_m3d::nurbs_blend_edges` / `cc_m3d::nurbs_setback` at a notch (the inside corner of three concave edges:
//! the sphere-by-trim retry, the inside-corner build `buildInside`, set-back and chamfer there), on the mesh engine
//! `cc_io_m3d::nurbs_engine::ManifoldEngine`. The expected values are the Node output of the real JS on the real manifold-3d 3.5.4 wasm
//! (`data/nurbs_fillet_inside_oracle.json`):
//!   node tests/nurbs_fillet_inside_oracle.mjs <modelcraft-0.17.0 app folder> <manifold-3d folder> > tests/data/nurbs_fillet_inside_oracle.json
//! Numbers agree to 1e-9 (relative); error codes and variables exactly.

use cc_io_m3d::nurbs_engine::ManifoldEngine;
use cc_m3d::nurbs_blend_edges as be;
use cc_m3d::nurbs_doc::{Doc, new_doc};
use cc_m3d::nurbs_solid as so;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_fillet_inside_oracle.json");

fn diff(path: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if !matches!((a - b).abs().partial_cmp(&(1e-9 * b.abs().max(1.0))), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal))
            {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: length {} != {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{i}]"), x, y, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => diff(&format!("{path}.{k}"), x, y, out),
                    None if !y.is_null() => out.push(format!("{path}.{k}: missing (want {y})")),
                    None => {}
                }
            }
            for (k, x) in a {
                if !b.contains_key(k) && !x.is_null() {
                    out.push(format!("{path}.{k}: extra ({x})"));
                }
            }
        }
        (Value::Null, Value::Null) => {}
        (a, b) => {
            if a != b {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn jnum(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jnum)
}

fn err_json(e: &Fail) -> Value {
    let mut vars = serde_json::Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(n) => jnum(*n),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    json!({ "err": e.code, "vars": Value::Object(vars) })
}

fn sew_of(doc: &Doc, id: &str) -> Value {
    let faces = so::faces_of(doc, id).unwrap();
    let fs: Vec<so::SewFace> = faces
        .iter()
        .map(|i| so::SewFace {
            item: cc_m3d::nurbs_brep::Item { surface: i.surface().unwrap().clone(), trim: i.trim.clone() },
            id: i.id.clone(),
            open_at: None,
        })
        .collect();
    let s = so::sew(&fs, &so::SewOpts { tol: 0.05, ..so::SewOpts::default() }).unwrap();
    json!({ "closed": s.closed, "volume": s.volume, "area": s.area, "tris": s.triangles })
}

fn digest(r: &be::EdgesOut) -> Value {
    let sol = so::solid(&r.doc, &r.id).unwrap();
    let cs: Vec<Value> = r
        .corners
        .iter()
        .map(|c| {
            json!({ "kind": c.kind, "edges": c.edges, "radius": jnum(c.radius), "point": c.point, "taken": opt(c.taken), "nface": c.face.as_ref().map(|f| f.len()),
                "setbacks": c.setbacks, "gap": opt(c.gap), "angle": opt(c.angle), "flat": c.flat, "patches": c.patches, "folded": c.folded })
        })
        .collect();
    json!({
        "faces": sol.faces.len(), "sew": sew_of(&r.doc, &r.id), "method": r.boolean.as_ref().map(|b| b.method()), "volume": jnum(r.volume),
        "edges": r.edges, "corners": cs, "nfillets": r.fillets.len(),
        "topology": json!({ "ok": r.topology.ok, "why": r.topology.why }),
    })
}

fn opts_of(o: &Value) -> be::EdgesOpts {
    let mut x = be::EdgesOpts::default();
    let g = |k: &str| o.get(k).and_then(|v| v.as_f64());
    if let Some(v) = g("radius") {
        x.radius = v;
    }
    x.corners = o.get("corners").and_then(|v| v.as_bool()).unwrap_or(true);
    x.chamfer = o.get("chamfer").and_then(|v| v.as_bool()).unwrap_or(false);
    x.chain = o.get("chain").and_then(|v| v.as_bool()).unwrap_or(false);
    if let Some(sbs) = o.get("setbacks").and_then(|v| v.as_array()) {
        x.setbacks = Some(
            sbs.iter()
                .map(|s| be::SetbackWant {
                    faces: s["faces"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().to_string()).collect(),
                    distance: s.get("distance").and_then(|v| v.as_f64()),
                    each: Vec::new(),
                })
                .collect(),
        );
    }
    x
}

#[test]
fn filleting_a_notch_matches_the_js_on_the_wasm_engine() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let (d0, a, _, _) = so::box_(&new_doc(), [0.0; 3], [30.0, 30.0, 30.0], "big").unwrap();
    let (d1, b, _, _) = so::box_(&d0, [-5.0, -5.0, 15.0], [20.0, 20.0, 20.0], "cut").unwrap();
    let nb = cc_m3d::nurbs_solid_mesh::boolean(Some(&ManifoldEngine), &d1, &a, &b, "subtract", &Default::default()).unwrap();
    assert_eq!(nb.report.method(), o["method"].as_str().unwrap());
    let f = so::solid(&nb.doc, &nb.id).unwrap().faces.clone();
    assert_eq!(f.len() as u64, o["n"].as_u64().unwrap());
    let n = f.len();
    let (mut ok, mut refused) = (0, 0);
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let edges: Vec<be::EdgeSpec> = c["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| be::EdgeSpec::new(&f[e[0].as_u64().unwrap() as usize], &f[e[1].as_u64().unwrap() as usize]))
            .collect();
        let mut opts = opts_of(&c["o"]);
        if let Some(sbs) = &mut opts.setbacks {
            for s in sbs.iter_mut() {
                s.faces = vec![f[n - 3].clone(), f[n - 2].clone(), f[n - 1].clone()];
            }
        }
        let got = match be::fillet_edges(Some(&ManifoldEngine), &nb.doc, &nb.id, &edges, &opts) {
            Ok(r) => json!({ "ok": digest(&r) }),
            Err(e) => err_json(&e),
        };
        if c["r"].get("ok").is_some() {
            ok += 1
        } else {
            refused += 1
        }
        let mut out = Vec::new();
        diff(name, &got, &c["r"], &mut out);
        assert!(out.is_empty(), "{} differences:\n{}", out.len(), out.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
    }
    assert!(ok >= 5 && refused >= 1, "ran {ok} ok and {refused} refused");
}
