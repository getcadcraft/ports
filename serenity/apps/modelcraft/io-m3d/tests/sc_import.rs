//! io/sc-import.js `importSc` and `buildBodies` against the JavaScript's own results.
//!
//! The oracle: `tests/data/sc_import_oracle.json`, written by `node gen-sc.mjs` (a script that imports a copy of
//! `modelcraft-0.16.0/app/io/sc-import.js` and runs it on designs of cubes with duplicated corners, open plates, hidden
//! bodies, errors with and without a known code, missing results, notes, degenerate and welded triangles, colours of
//! every kind, 200-letter and control-character names, 2003 bodies (the limit is 2000)). The meshes are compared by the
//! same summary the other importers use (corner hash, positions, paints, sharp half-edges).

use cc_io_m3d::sc_import::{ScBody, ScDesign, ScNote, ScResult, build_bodies, import_sc};
use serde_json::{Value, json};

mod common;
use common::{mesh_summary, same};

const ORACLE: &str = include_str!("data/sc_import_oracle.json");

fn nums(v: &Value) -> Option<Vec<f64>> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect())
}
fn design(d: &Value) -> ScDesign {
    ScDesign {
        name: d["name"].as_str().unwrap_or("").to_string(),
        notes: d["notes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|n| ScNote {
                        key: n["key"].as_str().unwrap_or("").to_string(),
                        vars: n["vars"]
                            .as_object()
                            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.to_string().trim_matches('"').replace("\\\"", "\""))).collect())
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        bodies: d["bodies"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|b| ScBody {
                        name: b["name"].as_str().unwrap_or("").to_string(),
                        hidden: b["hidden"].as_bool().unwrap_or(false),
                        color: nums(&b["color"]),
                        face_colors: b["faceColors"].as_array().map_or(0, Vec::len),
                        bytes: Vec::new(),
                        matrix: None,
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}
fn result(r: &Value) -> Option<ScResult> {
    if r.is_null() {
        return None;
    }
    Some(ScResult {
        positions: nums(&r["positions"]).unwrap_or_default(),
        indices: nums(&r["indices"]).unwrap_or_default().iter().map(|x| *x as usize).collect(),
        tri_face: nums(&r["triFace"]),
        closed: r["closed"].as_bool().unwrap_or(false),
        color: nums(&r["color"]),
        error: r.get("error").filter(|e| !e.is_null()).map(|e| e["code"].as_str().map(str::to_string)),
    })
}

#[test]
fn import_sc_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        if label == "too many" {
            let mut model = cc_m3d::Model::new();
            let n = c["design"]["nBodies"].as_u64().expect("n") as usize;
            let d = ScDesign {
                name: "Many".into(),
                notes: vec![],
                bodies: (0..n).map(|i| ScBody { name: format!("b{i}"), bytes: vec![1, 2, 3], ..ScBody::default() }).collect(),
            };
            let results: Vec<Option<ScResult>> = (0..n)
                .map(|i| {
                    Some(ScResult {
                        positions: vec![0.0, 0.0, i as f64, 1.0, 0.0, i as f64, 0.0, 1.0, i as f64],
                        indices: vec![0, 1, 2],
                        ..ScResult::default()
                    })
                })
                .collect();
            let r = import_sc(&mut model, &d, &results, None);
            if let Err(e) = same(&c["report"], &Value::Object(r.report), label) {
                panic!("{e}");
            }
            assert_eq!(model.def(&r.def).expect("def").insts.len(), c["insts"].as_u64().expect("insts") as usize);
            continue;
        }
        let d = design(&c["design"]);
        let results: Vec<Option<ScResult>> = c["results"].as_array().expect("results").iter().map(result).collect();
        let name = c["name"].as_str();
        let mut model = cc_m3d::Model::new();
        let r = import_sc(&mut model, &d, &results, name);
        let def = model.def(&r.def).expect("def");
        let insts: Vec<Value> = def
            .insts
            .iter()
            .map(|(_, i)| {
                let sd = model.def(&i.def).expect("sub");
                json!({"name": sd.name, "kind": sd.kind, "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary)})
            })
            .collect();
        let got = json!({"ok": {"name": def.name, "kind": def.kind, "insts": insts, "report": Value::Object(r.report)}});
        if let Err(e) = same(&c["r"], &got, label) {
            panic!("{e}");
        }
    }
}

#[test]
fn build_bodies_order() {
    // JavaScript: bodies of 3, 9, 3 and 20 bytes: the run goes 20, 9, 3, 3 (the equal ones in file order), onBody follows each
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let d = ScDesign {
        bodies: [3usize, 9, 3, 20].iter().map(|n| ScBody { bytes: vec![0; *n], ..ScBody::default() }).collect(),
        ..ScDesign::default()
    };
    let mut order: Vec<Value> = Vec::new();
    let log = std::cell::RefCell::new(Vec::new());
    let mut run = |b: &[u8], _m: Option<&[f64]>| {
        log.borrow_mut().push(json!(b.len()));
        ScResult { positions: vec![b.len() as f64], ..ScResult::default() }
    };
    let mut on = |i: usize, r: &ScResult, done: usize| log.borrow_mut().push(json!(["b", i, r.positions[0], done]));
    let res = build_bodies(&d, &mut run, Some(&mut on));
    order.extend(log.borrow().iter().cloned());
    if let Err(e) = same(&o["build"]["order"], &Value::Array(order), "order") {
        panic!("{e}");
    }
    let lens: Vec<f64> = res.iter().map(|r| r.positions[0]).collect();
    assert_eq!(lens, vec![3.0, 9.0, 3.0, 20.0]);
    assert_eq!(o["build"]["results"], json!([{"n": 3}, {"n": 9}, {"n": 3}, {"n": 20}]));
}
