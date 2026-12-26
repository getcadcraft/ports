//! io/step-import.js (importStep) against the JavaScript's own results. The importer takes what cc-step's reader returns, so
//! the reads are made by hand; the reader (`io/step/*.js`) is not in the Rust tree and `read_step_file` says so.
//!
//! The oracle: `tests/data/step_import_oracle.json` (`node gen-dm3.mjs step > step_import_oracle.json`), made with the
//! 0.16 sources (`i18n.js` initialised with `lang/en.json`, a `Model`): 17 reads: a cube from 24 face corners welded by
//! tolerance, from 8 corners with and without the face of each triangle, two and three solids with names, degenerate
//! triangles, a corner past the positions, tolerances of 1 and 0, schema `other` / AP242, notes with one and many (plural
//! forms), wires (one point, a repeated point, closed, a ragged array), a wire over the 20,000-piece cap, solids with wires,
//! nothing, name cleaning, and a short `triFace`.

mod common;

use cc_io_m3d::step_import::{StepNote, StepRead, StepSolid, StepWire, import_step, read_step_file};
use cc_m3d::Model;
use cc_m3d::js;
use common::{mesh_summary, same};
use serde_json::{Value, json};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn opt_nums(v: &Value) -> Option<Vec<f64>> {
    if v.is_null() { None } else { Some(nums(v)) }
}
fn fills(v: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(o) = v.as_object() {
        for (k, x) in o {
            match x {
                Value::String(s) => out.push((k.clone(), s.clone())),
                Value::Number(n) => out.push((k.clone(), js::num_str(n.as_f64().unwrap_or(f64::NAN)))),
                _ => {}
            }
        }
    }
    out
}

fn def_sum(model: &Model, id: &str, depth: usize) -> Value {
    let d = model.def(id).expect("def");
    let mut curves: Vec<String> =
        if d.mesh.is_some() { Vec::new() } else { d.edges.values().map(|e| e.curve.clone().unwrap_or_default()).collect() };
    curves.sort();
    curves.dedup();
    let mut insts = Vec::new();
    if depth < 12 {
        for (_, i) in d.insts.iter() {
            insts.push(json!({"name": i.name.clone().filter(|n| !n.is_empty()), "tag": i.tag, "hidden": i.hidden, "m": i.m, "def": def_sum(model, &i.def, depth + 1)}));
        }
    }
    json!({"name": d.name, "kind": d.kind, "mesh": d.mesh.as_ref().map_or(Value::Null, mesh_summary),
        "nv": if d.mesh.is_some() { 0 } else { d.verts.len() }, "ne": if d.mesh.is_some() { 0 } else { d.edges.len() }, "nf": if d.mesh.is_some() { 0 } else { d.faces.len() }, "curves": curves, "insts": insts})
}

fn check(want: &Value, got: &Value, tag: &str) {
    if let Err(e) = same(want, got, tag) {
        panic!("{e}");
    }
}

fn step_read(v: &Value) -> StepRead {
    StepRead {
        schema: v["schema"].as_str().unwrap_or("").into(),
        tol: v["tol"].as_f64().unwrap_or(f64::NAN),
        solids: v["solids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| StepSolid {
                        name: s["name"].as_str().unwrap_or("").into(),
                        positions: nums(&s["positions"]),
                        indices: nums(&s["indices"]),
                        tri_face: opt_nums(&s["triFace"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        wires: v["wires"].as_array().map(|a| a.iter().map(|w| StepWire { points: nums(&w["points"]) }).collect()).unwrap_or_default(),
        notes: v["notes"]
            .as_array()
            .map(|a| a.iter().map(|n| StepNote { key: n["key"].as_str().unwrap_or("").into(), vars: fills(&n["vars"]) }).collect())
            .unwrap_or_default(),
    }
}

#[test]
fn import_step_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/step_import_oracle.json")).expect("oracle");
    let cases = o["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 17);
    for c in cases {
        let name = c["name"].as_str().expect("name");
        let mut model = Model::new();
        let r = import_step(&mut model, &step_read(&c["read"]), c["importName"].as_str().expect("n"));
        let ok = &c["res"]["ok"];
        assert!(c["res"]["err"].is_null(), "{name}: the JavaScript failed");
        check(&ok["report"], &Value::Object(r.report.clone()), &format!("{name} report"));
        check(&ok["tree"], &def_sum(&model, &r.def, 0), &format!("{name} model"));
    }
}

#[test]
fn the_reader_is_not_here() {
    assert!(read_step_file(b"ISO-10303-21;").is_err());
}
