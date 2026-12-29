//! JS-oracle test for `cc_io_m3d::nurbs_from3dm` (nurbs/from3dm.js of the 0.17.0 tree, run under Node on the `.3dm` files of
//! `tests/data/dm3`: a showcase file with mixed objects (B-reps, extrusions, blocks, hidden objects), CadCraft-written files with
//! trimmed surfaces, open and failed bodies). Each file is converted with five option sets (`tol`, `maxSolidFaces`). The digest per
//! run is the report, every item (id, name, kind, layer, colour, hidden, user text, degrees, control-point sums, trim sums), the layers,
//! the solids and the document's user text. Expected values are Node output (`data/nurbs_from3dm_oracle.json`), made with
//! (the script loads nurbs/index.js first, as the app does: it hooks step.js into solid.js, so solids get their topology)
//!   DM3DIR=<tests/data/dm3> JSAPP=<app folder of the 0.17.0 JS> node g_from3dm.mjs > tests/data/nurbs_from3dm_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

use cc_io_m3d::dm3_read::read_3dm;
use cc_io_m3d::nurbs_from3dm::*;
use cc_m3d::nurbs_doc::{self as d, Doc, Geom};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_from3dm_oracle.json");

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/dm3/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default()
}

fn sum_cv(v: &[f64], n: usize) -> Value {
    json!({ "n": n, "s": v.iter().sum::<f64>() })
}
fn flat3(c: &[[f64; 3]]) -> Vec<f64> {
    c.iter().flatten().copied().collect()
}
fn trim_sum(t: &Option<cc_m3d::nurbs_trim::Trim>) -> Value {
    let Some(t) = t else { return Value::Null };
    let ls = |l: &Vec<[f64; 2]>| json!({ "n": l.len(), "s": l.iter().flatten().sum::<f64>() });
    json!({ "outer": t.outer.as_ref().map(ls), "holes": t.holes.iter().map(ls).collect::<Vec<_>>() })
}

fn digest(doc: &Doc) -> Value {
    let dj = d::to_json(doc);
    let items: Vec<Value> = doc
        .items
        .iter()
        .enumerate()
        .map(|(k, it)| {
            let j = &dj["items"][k];
            let surface = match &it.geom {
                Geom::Surface(sf) => {
                    let cv: Vec<f64> = sf.cvs.iter().flat_map(|r| flat3(r)).collect();
                    let n = sf.cvs.len();
                    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "nu": n, "nv": sf.cvs[0].len(), "ku": sum_cv(&sf.knots_u, 1), "kv": sum_cv(&sf.knots_v, 1),
                        "cv": sum_cv(&cv, n),
                        "w": sf.w.as_ref().map(|w| json!({ "n": w.len(), "s": w.iter().flatten().sum::<f64>() })),
                        "c00": sf.cvs[0][0], "cEnd": sf.cvs[n - 1][sf.cvs[n - 1].len() - 1] })
                }
                _ => Value::Null,
            };
            let curve = match &it.geom {
                Geom::Curve(c) => json!({ "deg": c.deg, "k": sum_cv(&c.knots, 1), "cv": json!({ "n": c.cvs.len(), "s": flat3(&c.cvs).iter().sum::<f64>() }),
                    "w": c.w.as_ref().map(|w| json!({ "n": w.len(), "s": w.iter().sum::<f64>() })), "c0": c.cvs[0], "cEnd": c.cvs[c.cvs.len() - 1] }),
                _ => Value::Null,
            };
            json!({ "id": it.id, "name": it.name, "kind": it.kind(), "layer": j.get("layer").cloned().unwrap_or(Value::Null),
                "color": j.get("color").cloned().unwrap_or(Value::Null), "hidden": it.hidden, "userText": j.get("userText").cloned().unwrap_or(Value::Null),
                "surface": surface, "curve": curve, "trim": trim_sum(&it.trim) })
        })
        .collect();
    json!({
        "items": items,
        "layers": dj.get("layers").cloned().unwrap_or(Value::Null),
        "solids": doc.solids.iter().flatten().map(|s| json!({ "id": s.id, "name": s.name, "faces": s.faces, "brep": s.brep.as_ref().map(|b| json!({ "nf": b.faces.len(), "ne": b.edges.len() })) })).collect::<Vec<_>>(),
        "userText": dj.get("userText").cloned().unwrap_or(Value::Null),
    })
}

fn report_json(r: &From3dmReport) -> Value {
    json!({ "surfaces": r.surfaces, "trimmed": r.trimmed, "curves": r.curves, "solids": r.solids, "openBodies": r.open_bodies, "unstitched": r.unstitched,
        "meshes": r.meshes, "failed": r.failed, "hidden": r.hidden, "mitered": r.mitered, "other": r.other, "truncated": r.truncated })
}

/// Numbers to 1e-9 (relative to the value, at least 1), everything else exactly; `null` equals a missing key.
fn diff(path: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() > 1e-9 * b.abs().max(1.0) || a.is_nan() != b.is_nan() {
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
        (a, b) => {
            if a != b {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

#[test]
fn from3dm_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let runs = w["runs"].as_array().cloned().unwrap_or_default();
    assert!(runs.len() >= 30);
    let mut bad: Vec<String> = Vec::new();
    for (n, run) in runs.iter().enumerate() {
        let file = run["file"].as_str().unwrap_or("");
        let model = read_3dm(&bytes(file), None).unwrap_or_else(|e| panic!("{file}: {}", e.code));
        let mut o = From3dmOpts::default();
        if let Some(t) = run["opts"]["tol"].as_f64() {
            o.tol = t;
        }
        if let Some(m) = run["opts"]["maxSolidFaces"].as_u64() {
            o.max_solid_faces = m as usize;
        }
        let got = match from3dm(&model, &o) {
            Ok((doc, rep)) => {
                let mut v = digest(&doc);
                v["report"] = report_json(&rep);
                json!({ "ok": v })
            }
            Err(e) => json!({ "err": e.code }),
        };
        diff(&format!("run {n} ({file} {})", run["opts"]), &got, &run["r"], &mut bad);
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
