//! JS-oracle test for `cc_m3d::nurbs_iges::read_iges_report` on damaged and unusual texts (nurbs/iges.js of the 0.17.0 tree under
//! Node): not IGES at all, every unit flag, bad pointers, entity types, numbers, degrees and counts, CRLF line ends, a trimmed
//! surface with a bad boundary pointer or none, a solid with a bad shell pointer, a reversed shell, a face used the other way.
//! Expected values are the Node output (`data/nurbs_iges_hostile_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> STEPW=tests/data/nurbs_step_write_oracle.json node g_iges_h.mjs > tests/data/nurbs_iges_hostile_oracle.json
//! The error code is compared exactly, the document (items, trims, sums, solids) and the per-solid findings to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc as nd;
use cc_m3d::nurbs_iges as ig;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_iges_hostile_oracle.json");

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
            let brep = if b["brep"].is_null() { Value::Null } else { json!({ "n": b["brep"]["edges"].as_array().map_or(0, |a| a.len()) }) };
            json!({ "id": b["id"], "name": b["name"], "faces": b["faces"], "brep": brep })
        })
        .collect();
    json!({ "items": items, "solids": solids })
}

fn solid_json(s: &ig::IgesSolidRead) -> Value {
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
fn hostile_iges_reads_match_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let text = c["text"].as_str().unwrap_or("");
        match ig::read_iges_report(text) {
            Err(e) => assert_eq!(c["r"]["err"].as_str(), Some(e.code), "{name}: error"),
            Ok(r) => {
                assert!(c["r"]["err"].is_null(), "{name}: JS failed with {}", c["r"]["err"]);
                same(&format!("{name}: doc"), &doc_sum(&r.doc), &c["r"]["doc"]);
                let gs: Vec<Value> = r.solids.iter().map(solid_json).collect();
                same(&format!("{name}: solids"), &Value::Array(gs), &c["r"]["solids"]);
            }
        }
        n += 1;
    }
    assert_eq!(n, 26);
}
