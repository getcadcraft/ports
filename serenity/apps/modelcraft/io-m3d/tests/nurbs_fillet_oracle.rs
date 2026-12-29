//! JS-oracle test for `cc_m3d::nurbs_blend_prep` (nurbs/blend.js of the 0.17.0 tree: `fillet`, `edgeMarks`, `chainCheck`,
//! `chainMarks`, and through them `prepare`, `finish`, `chainPlan`) and `cc_m3d::nurbs_solid_mesh::boolean` (solid.js's mesh
//! path), on the mesh engine `cc_io_m3d::nurbs_engine::ManifoldEngine` (cc-manifold, the Rust port of manifold-3d 3.5.4). The expected
//! values are the Node output of the real JS on the real manifold-3d 3.5.4 wasm (`data/nurbs_fillet_oracle.json`):
//!   node tests/nurbs_fillet_oracle.mjs <modelcraft-0.17.0 app folder> <manifold-3d folder> > tests/data/nurbs_fillet_oracle.json
//! Numbers agree to 1e-9 (relative); error codes and variables exactly.

use cc_io_m3d::nurbs_engine::ManifoldEngine;
use cc_m3d::nurbs_blend::RadiusPoint;
use cc_m3d::nurbs_blend_prep as bp;
use cc_m3d::nurbs_doc::{Doc, new_doc};
use cc_m3d::nurbs_solid as so;
use cc_m3d::nurbs_solid_mesh as sm;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_fillet_oracle.json");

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

fn law_json(l: &Option<bp::LawInfo>) -> Value {
    let Some(l) = l else { return Value::Null };
    let mut m = serde_json::Map::new();
    m.insert("law".into(), json!(l.law));
    if let Some(t) = l.taper {
        m.insert("taper".into(), jnum(t));
    }
    if let Some(p) = &l.points {
        m.insert(
            "points".into(),
            Value::Array(p.iter().map(|x| json!({ "t": jnum(x.0), "radius": jnum(x.1), "measured": jnum(x.2) })).collect()),
        );
    }
    if let Some(w) = l.width {
        m.insert("width".into(), jnum(w));
    }
    if let Some(w) = l.min_chord {
        m.insert("minChord".into(), jnum(w));
    }
    if let Some(w) = l.max_chord {
        m.insert("maxChord".into(), jnum(w));
    }
    Value::Object(m)
}

fn boolean_json(b: &sm::BoolReport) -> Value {
    match b {
        sm::BoolReport::Mesh(r) => {
            let mut m = serde_json::Map::new();
            m.insert("method".into(), json!("mesh"));
            m.insert("volume".into(), jnum(r.volume));
            m.insert("faces".into(), json!(r.faces));
            m.insert("triangles".into(), json!(r.triangles));
            m.insert("deviation".into(), jnum(r.deviation));
            m.insert("residual".into(), jnum(r.residual));
            m.insert("meeting".into(), json!(r.meeting));
            m.insert("slivers".into(), json!(r.slivers));
            m.insert("tangentFixed".into(), json!(r.tangent_fixed));
            m.insert("closedAgain".into(), json!(r.closed_again));
            m.insert("volumeAgain".into(), opt(r.volume_again));
            m.insert("why".into(), json!(r.why));
            if let Some(w) = &r.surface_why {
                m.insert("surfaceWhy".into(), json!(w));
            }
            Value::Object(m)
        }
        other => json!({ "method": other.method(), "volume": jnum(other.volume()) }),
    }
}

fn digest(r: &bp::FilletOut) -> Value {
    let sol = so::solid(&r.doc, &r.id).unwrap();
    let f = &r.fillet;
    let topo = match &r.boolean {
        sm::BoolReport::Mesh(m) => match &m.topology {
            Some(t) if t.ok => json!({ "ok": true, "edges": t.edges, "exact": t.exact, "fitted": t.fitted }),
            Some(t) => json!({ "ok": false, "why": t.why }),
            None => Value::Null,
        },
        _ => Value::Null,
    };
    json!({
        "id": r.id, "faces": sol.faces.len(), "hasBrep": sol.brep.is_some(), "sew": sew_of(&r.doc, &r.id),
        "boolean": boolean_json(&r.boolean),
        "fillet": {
            "radius": jnum(f.radius), "radius2": jnum(f.radius2), "convex": f.convex, "length": jnum(f.length), "closedEdge": f.closed_edge,
            "stations": f.stations, "deviation": jnum(f.deviation), "changed": jnum(f.changed), "bound": jnum(f.bound), "tangent": jnum(f.tangent),
            "section": f.section, "rho": opt(f.rho), "weight": opt(f.weight), "weightHeld": opt(f.weight_held), "distance2": opt(f.distance2),
            "curvature": jnum(f.curvature), "faces": f.faces, "nface": f.face.len(), "law": law_json(&f.law), "chain": Value::Null,
        },
        "topology": topo,
    })
}

fn opts_of(o: &Value) -> bp::FilletOpts {
    let mut x = bp::FilletOpts::default();
    let g = |k: &str| o.get(k).and_then(|v| v.as_f64());
    if let Some(v) = g("radius") {
        x.radius = v;
    }
    x.radius2 = g("radius2");
    if let Some(v) = g("tol") {
        x.tol = v;
    }
    if let Some(v) = o.get("section").and_then(|v| v.as_str()) {
        x.section = v.to_string();
    }
    if let Some(v) = g("rho") {
        x.rho = v;
    }
    if let Some(v) = g("weight") {
        x.weight = v;
    }
    x.distance2 = g("distance2");
    x.width = g("width");
    if let Some(p) = o.get("points").and_then(|v| v.as_array()) {
        x.points = Some(
            p.iter()
                .map(|q| RadiusPoint {
                    t: q["t"].as_f64().unwrap_or(f64::NAN),
                    radius: q["radius"].as_f64().unwrap_or(f64::NAN),
                    slope: None,
                })
                .collect(),
        );
    }
    x
}

fn the_box() -> (Doc, String) {
    let (d, id, _, _) = so::box_(&new_doc(), [0.0; 3], [20.0, 20.0, 20.0], "blk").unwrap();
    (d, id)
}

fn run(doc: &Doc, sid: &str, a: &str, b: &str, o: &Value) -> Value {
    match bp::fillet(Some(&ManifoldEngine), doc, sid, a, b, &opts_of(o)) {
        Ok(r) => json!({ "ok": digest(&r) }),
        Err(e) => err_json(&e),
    }
}

fn check(what: &str, got: &Value, want: &Value) {
    let mut out = Vec::new();
    diff(what, got, want, &mut out);
    assert!(out.is_empty(), "{} differences:\n{}", out.len(), out.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

#[test]
fn fillets_of_a_box_match_the_js_on_the_wasm_engine() {
    let o = oracle();
    let (doc, sid) = the_box();
    let ids = so::solid(&doc, &sid).unwrap().faces.clone();
    assert_eq!(json!(ids), o["ids"]);
    let mut n = 0;
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if c["a"].is_null() || c["o"].is_null() || ["no-solid"].contains(&name) {
            continue;
        }
        let got = run(&doc, &sid, c["a"].as_str().unwrap(), c["b"].as_str().unwrap(), &c["o"]);
        check(name, &got, &c["r"]);
        n += 1;
    }
    let got = run(&doc, "nope", &ids[1], &ids[5], &json!({ "radius": 1 }));
    let want = o["cases"].as_array().unwrap().iter().find(|c| c["name"] == "no-solid").unwrap();
    check("no-solid", &got, &want["r"]);
    assert!(n >= 14, "ran {n} cases");
}

#[test]
fn edge_marks_and_chains_match_the_js() {
    let o = oracle();
    let (doc, sid) = the_box();
    let f = so::solid(&doc, &sid).unwrap().faces.clone();
    let get = |name: &str| o["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).unwrap()["r"]["ok"].clone();
    let pts = |v: Option<Vec<[f64; 3]>>| v.map_or(Value::Null, |l| json!(l));
    let em = |a: &str, b: &str, ts: &[f64]| pts(bp::edge_marks(&doc, &sid, a, b, ts, 0.05));
    check(
        "edgeMarks",
        &json!([em(&f[1], &f[5], &[0.0, 0.25, 0.5, 1.0]), em(&f[1], &f[1], &[0.0]), em(&f[0], &f[1], &[0.0])]),
        &get("edgeMarks"),
    );
    let e = |a: usize, b: usize| (f[a].clone(), f[b].clone());
    let cc = |list: &[(String, String)]| {
        let r = bp::chain_check(&doc, &sid, list, 0.05);
        match r {
            None => json!({ "run": false }),
            Some(c) => json!({ "run": true, "closed": c.closed, "length": c.length, "edges": c.edges, "tangent": c.tangent,
                "joints": c.joints.iter().map(|j| json!({ "at": j.0, "t": j.1, "angle": j.2 })).collect::<Vec<_>>() }),
        }
    };
    check(
        "chainCheck",
        &json!([cc(&[e(1, 5), e(1, 3)]), cc(&[e(1, 5)]), cc(&[e(1, 5), e(0, 4)]), cc(&[e(1, 5), e(1, 3), e(1, 4), e(1, 2)])]),
        &get("chainCheck"),
    );
    check(
        "chainMarks",
        &json!([
            pts(bp::chain_marks(&doc, &sid, &[e(1, 5), e(1, 3)], &[0.0, 0.3, 0.5, 1.0], 0.05)),
            pts(bp::chain_marks(&doc, &sid, &[e(1, 5), e(0, 4)], &[0.5], 0.05))
        ]),
        &get("chainMarks"),
    );
}

#[test]
fn fillets_of_an_l_shaped_solid_match_the_js_for_every_pair_of_faces() {
    let o = oracle();
    let get = |name: &str| o["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).unwrap()["r"].clone();
    let (d0, a, _, _) = so::box_(&new_doc(), [0.0; 3], [30.0, 20.0, 10.0], "blk").unwrap();
    let (d1, b, _, _) = so::box_(&d0, [0.0, 0.0, 10.0], [10.0, 20.0, 15.0], "blk2").unwrap();
    let un = sm::boolean(Some(&ManifoldEngine), &d1, &a, &b, "union", &sm::BooleanOpts::default()).unwrap();
    check("L-faces", &json!({ "ok": { "sew": sew_of(&un.doc, &un.id), "method": un.report.method() } }), &get("L-faces"));
    let names: Vec<String> = so::solid(&un.doc, &un.id).unwrap().faces.clone();
    let mut pairs = Vec::new();
    for i in 0..names.len() {
        for j in i + 1..names.len() {
            let r = run(&un.doc, &un.id, &names[i], &names[j], &json!({ "radius": 2 }));
            pairs.push(json!({ "a": i, "b": j, "r": r }));
        }
    }
    check("L-all-pairs", &json!({ "ok": pairs }), &get("L-all-pairs"));
}
