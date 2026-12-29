//! JS-oracle test for `cc_m3d::nurbs_thicken` (`thicken`, `thickenSheet`, and through them `snapEdge`, `refineSurface`). The expected
//! values are the Node output of the real 0.17.0 JS (`data/nurbs_thicken_oracle.json`):
//!   node tests/nurbs_thicken_oracle.mjs <modelcraft-0.17.0 app folder> > tests/data/nurbs_thicken_oracle.json
//! Numbers agree to 1e-9 (relative); error codes and variables exactly.

use cc_m3d::nurbs_construct as k;
use cc_m3d::nurbs_curve as c;
use cc_m3d::nurbs_doc::{self as d, Doc, Geom, new_doc};
use cc_m3d::nurbs_solid as so;
use cc_m3d::nurbs_thicken as th;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_thicken_oracle.json");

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

fn report_json(r: &th::ThickenReport) -> Value {
    json!({
        "thickness": jnum(r.thickness), "side": jnum(r.side), "second": jnum(r.second), "symmetric": r.symmetric,
        "sides": r.sides, "fit": jnum(r.fit), "offset": jnum(r.offset), "minRadius": opt(r.min_radius), "volume": jnum(r.volume),
        "area": jnum(r.area), "closed": r.closed, "faces": r.faces, "tol": jnum(r.tol), "sheet": r.sheet, "angle": opt(r.angle),
        "least": opt(r.least), "most": opt(r.most),
    })
}

fn digest(t: &th::Thickened) -> Value {
    let faces = so::faces_of(&t.doc, &t.id).unwrap();
    let fs: Vec<so::SewFace> = faces
        .iter()
        .map(|i| so::SewFace {
            item: cc_m3d::nurbs_brep::Item { surface: i.surface().unwrap().clone(), trim: i.trim.clone() },
            id: i.id.clone(),
            open_at: None,
        })
        .collect();
    let s = so::sew(&fs, &so::SewOpts { tol: 0.05, ..so::SewOpts::default() }).unwrap();
    json!({
        "faces": faces.len(), "items": t.doc.items.len(),
        "sew": { "closed": s.closed, "volume": s.volume, "area": s.area, "tris": s.triangles },
        "report": report_json(&t.report),
    })
}

fn opts_of(o: &Value) -> th::ThickenOpts {
    let mut x = th::ThickenOpts::default();
    let g = |k: &str| o.get(k).and_then(|v| v.as_f64());
    if let Some(v) = g("thickness") {
        x.thickness = v;
    }
    if let Some(v) = g("side") {
        x.side = v;
    }
    if let Some(v) = g("second") {
        x.second = v;
    }
    x.symmetric = o.get("symmetric").and_then(|v| v.as_bool()).unwrap_or(false);
    x
}

fn the_doc() -> Doc {
    let flat = |x0: f64, x1: f64| k::planar_patch([x0, 0.0, 0.0], [x1, 0.0, 0.0], [x1, 10.0, 0.0], [x0, 10.0, 0.0]);
    let pipe = |a0: f64, a1: f64| k::extrude(&c::arc([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 10.0, a0, a1).unwrap(), [0.0, 0.0, 8.0]);
    let pi = std::f64::consts::PI;
    let mut doc = new_doc();
    for (s, name) in [
        (flat(0.0, 10.0), "flat"),
        (flat(10.0, 20.0), "flat2"),
        (pipe(0.0, pi / 2.0), "pipeA"),
        (pipe(pi / 2.0, pi), "pipeB"),
        (k::planar_patch([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]), "crease1"),
        (k::planar_patch([10.0, 0.0, 0.0], [10.0, 0.0, 10.0], [10.0, 10.0, 10.0], [10.0, 10.0, 0.0]), "crease2"),
    ] {
        doc = d::add(&doc, Geom::Surface(s), name, None).0;
    }
    doc
}

#[test]
fn thicken_and_thicken_sheet_match_the_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let doc = the_doc();
    let ids: Vec<String> = doc.items.iter().map(|i| i.id.clone()).collect();
    assert_eq!(json!(ids), o["ids"]);
    let (mut ok, mut refused) = (0, 0);
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let opts = opts_of(&c["o"]);
        let res = if let Some(id) = c.get("id").and_then(|v| v.as_str()) {
            th::thicken(&doc, id, &opts)
        } else {
            let list: Vec<String> = c["ids"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
            th::thicken_sheet(&doc, &list, &opts)
        };
        let got = match res {
            Ok(t) => json!({ "ok": digest(&t) }),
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
    assert!(ok >= 10 && refused >= 6, "ran {ok} ok and {refused} refused");
}
