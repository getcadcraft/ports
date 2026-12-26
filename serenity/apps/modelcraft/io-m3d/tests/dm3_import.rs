//! io/3dm-import.js (import3dm, importMessage, and `msg` of 3dm/messages.js) against the JavaScript's own results. The
//! importer takes what cc-3dm's reader returns, so the scenes are made by hand; the reader (`io/3dm/*.js`) is not in the
//! Rust tree and `read_3dm_file` says so.
//!
//! The oracle: `tests/data/dm3_import_oracle.json` (`node gen-dm3.mjs 3dm > dm3_import_oracle.json`), made with the 0.16
//! sources (`i18n.js` initialised with `lang/en.json`, a `Model`): 17 scenes: a mesh with colours, uvs, a paint and
//! smoothing groups; one with normals; empty / all-degenerate / unnamed meshes; every unit (metres 1, 0.0254, 0, negative,
//! infinite: the last three fall back to millimetres); curves grouped per layer and hidden flag (zero-length pieces, one
//! point, a missing layer); layers as tags (hidden, blank, same name in another case, 200 characters, control characters,
//! none, past the list); blocks with nested placements, a block inside itself, two blocks inside each other, a missing
//! block, a 20-deep chain cut at 16; cc-3dm notes and the report; the 1,000 tag cap. Plus `msg` over 12 keys and fills and
//! `importMessage` over 4 reports.
//!
//! In the JSON an infinite `units.metres` arrives as `null`; the test turns it back into infinity.

mod common;

use cc_io_m3d::dm3_import::{Block3dm, Item3dm, Kind3dm, Layer3dm, Scene3dm, UserText, import_3dm, import_message, msg, read_3dm_file};
use cc_m3d::Model;
use cc_m3d::js;
use common::{mesh_summary, same};
use serde_json::{Map, Value, json};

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

fn item(v: &Value) -> Item3dm {
    let kind = match v["kind"].as_str() {
        Some("mesh") => Kind3dm::Mesh,
        Some("curve") => Kind3dm::Curve,
        Some("instance") => Kind3dm::Instance,
        _ => Kind3dm::Other,
    };
    let mut it = Item3dm::new(kind);
    it.name = v["name"].as_str().map(str::to_string);
    it.layer = v["layer"].as_i64().unwrap_or(-1);
    it.hidden = v["hidden"].as_bool().unwrap_or(false);
    it.user_text = v["userText"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| UserText {
                    key: x["key"].as_str().unwrap_or("").into(),
                    value: x["value"].as_str().unwrap_or("").into(),
                    on: x["on"].as_str().map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default();
    it.positions = nums(&v["positions"]);
    it.indices = nums(&v["indices"]);
    it.colors = opt_nums(&v["colors"]);
    it.uvs = opt_nums(&v["uvs"]);
    it.normals = opt_nums(&v["normals"]);
    it.tri_face = opt_nums(&v["triFace"]);
    it.color = v["color"].as_str().map(str::to_string);
    it.pts = v["pts"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN), p[2].as_f64().unwrap_or(f64::NAN)])
                .collect()
        })
        .unwrap_or_default();
    it.block = match &v["block"] {
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        _ => String::new(),
    };
    it.xform = nums(&v["xform"]);
    it
}

fn scene(v: &Value) -> Scene3dm {
    let ours: Vec<f64> =
        v["report"]["surfaces"]["ours"].as_object().map(|o| o.values().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
    Scene3dm {
        metres: v["units"]["metres"].as_f64().unwrap_or(f64::INFINITY),
        layers: v["layers"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|l| Layer3dm { name: l["name"].as_str().unwrap_or("").into(), visible: l["visible"].as_bool().unwrap_or(false) })
                    .collect()
            })
            .unwrap_or_default(),
        items: v["items"].as_array().map(|a| a.iter().map(item).collect()).unwrap_or_default(),
        blocks: v["blocks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|b| {
                        (
                            js::num_str(b[0].as_f64().unwrap_or(f64::NAN)),
                            Block3dm {
                                name: b[1]["name"].as_str().unwrap_or("").into(),
                                items: b[1]["items"].as_array().map(|x| x.iter().map(item).collect()).unwrap_or_default(),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        cached: v["report"]["surfaces"]["cached"].as_f64().unwrap_or(0.0),
        ours,
        notes: v["notes"]
            .as_array()
            .map(|a| a.iter().map(|n| (n["key"].as_str().unwrap_or("").to_string(), fills(&n["vars"]))).collect())
            .unwrap_or_default(),
    }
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

#[test]
fn import_3dm_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/dm3_import_oracle.json")).expect("oracle");
    let cases = o["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 17);
    for c in cases {
        let name = c["name"].as_str().expect("name");
        let sc = scene(&c["scene"]);
        let mut model = Model::new();
        let r = import_3dm(&mut model, &sc, c["importName"].as_str().expect("n"));
        let ok = &c["res"]["ok"];
        assert!(c["res"]["err"].is_null(), "{name}: the JavaScript failed");
        check(&ok["report"], &Value::Object(r.report.clone()), &format!("{name} report"));
        let tags: Vec<Value> = model.tags.iter().map(|g| json!({"name": g.name, "hidden": g.hidden})).collect();
        check(&ok["tags"], &Value::Array(tags), &format!("{name} tags"));
        assert_eq!(ok["msg"].as_str(), Some(import_message("f.3dm", &r.report).as_str()), "{name}: status line");
        if c["digest"].as_bool() == Some(true) {
            let d = model.def(&r.def).expect("def");
            assert_eq!(ok["digest"]["insts"].as_u64(), Some(d.insts.len() as u64), "{name}");
            assert_eq!(ok["digest"]["defs"].as_u64(), Some(model.defs.len() as u64), "{name}");
        } else {
            check(&ok["tree"], &def_sum(&model, &r.def, 0), &format!("{name} model"));
        }
    }
}

#[test]
fn msg_and_status_line() {
    let o: Value = serde_json::from_str(include_str!("data/dm3_import_oracle.json")).expect("oracle");
    for c in o["msgCases"].as_array().expect("msg") {
        assert_eq!(c["text"].as_str(), Some(msg(c["key"].as_str().expect("k"), &fills(&c["vars"])).as_str()), "{c}");
    }
    for c in o["imsg"].as_array().expect("imsg") {
        let r: Map<String, Value> = c["report"].as_object().expect("r").clone();
        assert_eq!(c["text"].as_str(), Some(import_message("a \"b\".3dm", &r).as_str()), "{c}");
    }
}

#[test]
fn the_reader_is_not_here() {
    assert!(read_3dm_file(b"3D Geometry File Format").is_err());
}
