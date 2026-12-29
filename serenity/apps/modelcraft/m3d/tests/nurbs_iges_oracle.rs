//! JS-oracle test for `cc_m3d::nurbs_iges` (nurbs/iges.js of the 0.17.0 tree, run under Node): the 20 documents of the
//! `nurbs_step_write_oracle` (empty, box, cylinder, cone, sphere, torus, box with a hole, box with a void, crossing cylinders, drilled
//! sphere, cut cone, solids with no topology, loose surfaces, a trimmed surface, curves, sheets) written (default, no seams, no
//! topology) and read back. Expected values are the Node output (`data/nurbs_iges_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> STEPW=tests/data/nurbs_step_write_oracle.json node g_iges.mjs > tests/data/nurbs_iges_oracle.json
//! The written text is compared line by line (all lines of a small file, a sample of a large one) with every number to 1e-9; the
//! report and the document read back (items, trims, sums of control points and knots, the topology) to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc as nd;
use cc_m3d::nurbs_iges as ig;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_iges_oracle.json");
const STEPW: &str = include_str!("data/nurbs_step_write_oracle.json");

fn tok_eq(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let f = |s: &str| s.trim().replace(['D', 'd'], "E").parse::<f64>().ok();
    match (f(a), f(b)) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * y.abs().max(1.0),
        _ => false,
    }
}

fn line_eq(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    // the sequence number and section letter at columns 73-80 are exact; the body is compared token by token
    if a.len() != b.len() {
        return false;
    }
    let (ab, at) = a.split_at(72.min(a.len()));
    let (bb, bt) = b.split_at(72.min(b.len()));
    if at != bt {
        return false;
    }
    let sp = |s: &str| s.split([',', ';', ' ']).map(str::to_string).collect::<Vec<_>>();
    let (x, y) = (sp(ab), sp(bb));
    x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| tok_eq(p, q))
}

fn sum(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Array(a) => a.iter().map(sum).sum(),
        _ => 0.0,
    }
}

fn doc_sum(doc: &nd::Doc) -> Value {
    let j = nd::to_json(doc);
    let items: Vec<Value> = list(&j["items"])
        .iter()
        .map(|it| {
            let g = if it["kind"] == "curve" {
                let c = &it["curve"];
                json!({ "deg": c["deg"], "n": c["cvs"].as_array().map_or(0, |a| a.len()), "w": !c["w"].is_null(), "s": sum(&c["cvs"]), "k": sum(&c["knots"]) })
            } else {
                let s = &it["surface"];
                json!({ "du": s["degU"], "dv": s["degV"], "n": s["cvs"].as_array().map_or(0, |a| a.len()),
                    "m": s["cvs"][0].as_array().map_or(0, |a| a.len()), "w": !s["w"].is_null(), "s": sum(&s["cvs"]),
                    "k": sum(&s["knotsU"]) + sum(&s["knotsV"]) })
            };
            json!({ "id": it["id"], "name": it["name"], "kind": it["kind"], "trim": it["trim"], "g": g })
        })
        .collect();
    let solids: Vec<Value> = list(&j["solids"])
        .iter()
        .map(|b| {
            let brep = if b["brep"].is_null() {
                Value::Null
            } else {
                let br = &b["brep"];
                let edges = list(&br["edges"]);
                let faces = list(&br["faces"]);
                json!({
                    "surfaces": list(&br["surfaces"]).iter().map(|r| r["kind"].clone()).collect::<Vec<_>>(),
                    "nv": br["vertices"].as_array().map_or(0, |a| a.len()),
                    "ne": edges.len(),
                    "ek": edges.iter().map(|e| e["c"]["kind"].as_str().unwrap_or("")).collect::<Vec<_>>().join(","),
                    "et": edges.iter().map(|e| num(&e["t"][0]) + 2.0 * num(&e["t"][1])).sum::<f64>(),
                    "ev": edges.iter().map(|e| num(&e["v"][0]) + 3.0 * num(&e["v"][1])).sum::<f64>(),
                    "nf": faces.len(),
                    "fl": faces.iter().map(|f| json!([f["s"], f["out"], list(&f["loops"]).iter().map(|l| l.as_array().map_or(0, |a| a.len())).collect::<Vec<_>>()])).collect::<Vec<_>>(),
                    "fsum": faces.iter().map(|f| sum(&f["loops"])).sum::<f64>(),
                    "sig": br["sig"],
                    "tol": br["tol"],
                    "fitted": edges.iter().filter(|e| e["c"]["kind"] == "bspline").map(|e| e["c"]["dev"].clone()).collect::<Vec<_>>(),
                })
            };
            json!({ "id": b["id"], "name": b["name"], "faces": b["faces"], "brep": brep })
        })
        .collect();
    json!({ "items": items, "solids": solids })
}

fn solid_json(s: &ig::IgesSolid) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(s.id));
    m.insert("name".into(), json!(s.name));
    m.insert("closed".into(), json!(s.closed));
    if !s.closed {
        m.insert("why".into(), json!(s.why));
        return Value::Object(m);
    }
    if s.topology {
        m.insert("topology".into(), json!(true));
    }
    m.insert("curves".into(), json!(s.curves));
    for (k, v) in [("faces", s.faces), ("edges", s.edges), ("vertices", s.vertices), ("loops", s.loops)] {
        m.insert(k.into(), json!(v));
    }
    m.insert("euler".into(), json!(s.euler));
    if s.topology {
        m.insert("seams".into(), json!(s.seams));
        m.insert("seamless".into(), json!(s.seamless));
        m.insert("fitted".into(), json!(s.fitted));
        m.insert("fitDev".into(), json!(s.fit_dev));
        m.insert("fittedEdges".into(), json!(s.fitted_edges));
        if let Some(k) = s.edge_kinds {
            m.insert("edgeKinds".into(), json!({ "line": k[0], "circle": k[1], "ellipse": k[2], "ssi": k[3], "bspline": k[4] }));
        }
    }
    if let Some(w) = s.topology_why {
        m.insert("topologyWhy".into(), json!(w));
    }
    Value::Object(m)
}

fn read_solid_json(s: &ig::IgesSolidRead) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(s.id));
    m.insert("name".into(), json!(s.name));
    m.insert("faces".into(), json!(s.faces));
    m.insert("topology".into(), json!(s.topology));
    m.insert("curves".into(), json!(s.curves));
    for (k, v) in [("edges", s.edges), ("upgraded", s.upgraded), ("fittedEdges", s.fitted_edges)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(v) = s.upgrade_off {
        m.insert("upgradeOff".into(), json!(v));
    }
    if let Some(v) = s.fit_dev {
        m.insert("fitDev".into(), json!(v));
    }
    if let Some(v) = s.relaid {
        m.insert("relaid".into(), json!(v));
    }
    if let Some(v) = &s.file_why {
        m.insert("fileWhy".into(), json!(v));
    }
    Value::Object(m)
}

#[test]
fn write_and_read_iges_match_js() {
    let want = parse(ORACLE);
    let src = parse(STEPW);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?").to_string();
        let sname = c["src"].as_str().unwrap_or("");
        let sc = list(&src["cases"]).into_iter().find(|x| x["name"] == sname).unwrap_or_else(|| panic!("{name}: no source"));
        let doc = nd::from_json(&sc["doc"].to_string(), &nd::CAPS).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        let o = &c["o"];
        let opts = ig::WriteOpts {
            name: c["wopts"]["name"].as_str().unwrap_or("nurbs").to_string(),
            author: c["wopts"]["author"].as_str().unwrap_or("").to_string(),
            org: c["wopts"]["org"].as_str().unwrap_or("").to_string(),
            time: Some("2026-03-04T05:06:07.123Z".to_string()),
            topology: o["topology"].as_bool().unwrap_or(true),
            seams: o["seams"].as_bool().unwrap_or(true),
        };
        let r = ig::write_iges_report(&doc, &opts).unwrap_or_else(|e| panic!("{name}: {}", e.code));
        let lines: Vec<&str> = r.text.split('\n').collect();
        assert_eq!(lines.len() as u64, c["text"]["n"].as_u64().unwrap_or(0), "{name}: line count");
        assert_eq!(r.text.len() as u64, c["len"].as_u64().unwrap_or(0), "{name}: length");
        if let Some(all) = c["text"]["lines"].as_array() {
            for (i, l) in all.iter().enumerate() {
                assert!(line_eq(lines[i], l.as_str().unwrap_or("")), "{name}: line {i}\n got {}\nwant {}", lines[i], l);
            }
        }
        if let Some(pick) = c["text"]["pick"].as_array() {
            for p in pick {
                let i = p[0].as_u64().unwrap_or(0) as usize;
                assert!(line_eq(lines[i], p[1].as_str().unwrap_or("")), "{name}: line {i}\n got {}\nwant {}", lines[i], p[1]);
            }
        }
        let got: Vec<Value> = r.solids.iter().map(solid_json).collect();
        same(&format!("{name}: solids"), &Value::Array(got), &c["solids"]);
        // read back what Rust wrote
        match ig::read_iges_report(&r.text) {
            Err(e) => assert_eq!(c["read"]["err"].as_str(), Some(e.code), "{name}: read error"),
            Ok(rr) => {
                assert!(c["read"]["err"].is_null(), "{name}: JS read failed with {}", c["read"]["err"]);
                let mut got = doc_sum(&rr.doc);
                let mut exp = c["read"]["doc"].clone();
                // a solid whose faces were laid out again from its topology (`relaid`) has polygon trims sampled from the edges: they agree
                // with the JS to 1e-9 (the items are compared) but a face's fingerprint (`sig`, a hash of the trim's bytes) moves with the
                // last bit of one sample, so it is compared only for the other solids
                for (k, s) in rr.solids.iter().enumerate() {
                    if s.relaid == Some(true) {
                        got["solids"][k]["brep"]["sig"] = Value::Null;
                        exp["solids"][k]["brep"]["sig"] = Value::Null;
                    }
                }
                same(&format!("{name}: read doc"), &got, &exp);
                let gs: Vec<Value> = rr.solids.iter().map(read_solid_json).collect();
                same(&format!("{name}: read solids"), &Value::Array(gs), &c["read"]["solids"]);
            }
        }
        n += 1;
    }
    assert_eq!(n, list(&want["cases"]).len());
}
