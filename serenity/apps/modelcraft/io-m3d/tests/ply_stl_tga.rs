//! io/ply.js (readPly, importPly), io/stl.js (readStl, importStl) and io/tga.js (decodeTga, tgaToPng) against the
//! JavaScript's own results on chosen and hostile inputs.
//!
//! The oracle: `tests/data/ply_stl_tga_oracle.json`, written by running the 0.16.0 JavaScript under node over the
//! inputs listed in it (hex): `node gen-ply.mjs` (a script that imports `io/ply.js`, `io/stl.js`, `io/tga.js` and
//! `model.js` from `modelcraft-0.16.0/app`, initialises `i18n.js` with `lang/en.json`, and writes readPly / readStl
//! summaries, `importPly` / `importStl` reports with the model's mesh summaries, and decodeTga / tgaToPng results).

mod common;

use cc_io_m3d::ply::{Ply, export_ply, import_ply, read_ply};
use cc_io_m3d::stl::{Stl, import_stl, read_stl};
use cc_io_m3d::tga::{decode_tga, tga_to_png};
use cc_m3d::Model;
use common::{arr, model_summary, opt_arr, same, unhex, wrap};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/ply_stl_tga_oracle.json");

fn ply_summary(p: &Ply) -> Value {
    json!({
        "vertices": p.vertices, "faces": p.faces,
        "positions": p.positions.as_ref().map_or(Value::Null, |v| common::arr64(v)),
        "normals": opt_arr(&p.normals), "colors": opt_arr(&p.colors), "uvs": opt_arr(&p.uvs),
        "faceStart": opt_arr(&p.face_start), "faceIndex": opt_arr(&p.face_index), "faceColors": opt_arr(&p.face_colors),
        "comments": p.comments, "notes": p.notes,
    })
}
fn stl_summary(s: &Stl) -> Value {
    json!({"ascii": s.ascii, "name": s.name, "triangles": s.triangles, "positions": arr(&s.positions),
        "colors": opt_arr(&s.colors), "convention": s.convention})
}

fn check(name: &str, want: &Value, got: Value) {
    if let Err(e) = same(want, &got, name) {
        panic!("{e}");
    }
}

#[test]
fn ply_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o["cases"].as_array().expect("cases") {
        if c["kind"] != "ply" {
            continue;
        }
        let name = c["name"].as_str().expect("name");
        let b = unhex(c["hex"].as_str().expect("hex"));
        check(&format!("read {name}"), &c["read"], wrap(read_ply(&b).map(|p| ply_summary(&p))));
        let imp = read_ply(&b).map(|p| {
            let mut model = Model::new();
            let r = import_ply(&mut model, &p, "my ply");
            json!({"report": r.report, "model": model_summary(&model, &r.def)})
        });
        check(&format!("import {name}"), &c["imp"], wrap(imp));
        n += 1;
    }
    assert!(n >= 40, "{n}");
}

#[test]
fn stl_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o["cases"].as_array().expect("cases") {
        if c["kind"] != "stl" {
            continue;
        }
        let name = c["name"].as_str().expect("name");
        let b = unhex(c["hex"].as_str().expect("hex"));
        check(&format!("read {name}"), &c["read"], wrap(read_stl(&b).map(|s| stl_summary(&s))));
        for unit in ["mm", "in", "zz"] {
            let imp = read_stl(&b).map(|s| {
                let mut model = Model::new();
                let r = import_stl(&mut model, &s, if unit == "zz" { "" } else { "my stl" }, unit);
                json!({"report": r.report, "model": model_summary(&model, &r.def)})
            });
            check(&format!("import {unit} {name}"), &c["imps"][unit], wrap(imp));
        }
        n += 1;
    }
    assert!(n >= 25, "{n}");
}

#[test]
fn tga_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o["cases"].as_array().expect("cases") {
        if c["kind"] != "tga" {
            continue;
        }
        let name = c["name"].as_str().expect("name");
        let b = unhex(c["hex"].as_str().expect("hex"));
        let dec = match decode_tga(&b) {
            None => Value::Null,
            Some(r) => {
                let hexall =
                    if r.rgba.len() <= 64 { Value::String(r.rgba.iter().map(|x| format!("{x:02x}")).collect()) } else { Value::Null };
                json!({"width": r.width, "height": r.height, "rgba": arr(&r.rgba), "hexall": hexall})
            }
        };
        check(&format!("decode {name}"), &c["dec"], json!({"ok": dec}));
        let png = match tga_to_png(&b) {
            None => Value::Null,
            Some(p) => {
                let hx = if p.len() <= 400 { Value::String(p.iter().map(|x| format!("{x:02x}")).collect()) } else { Value::Null };
                json!({"len": p.len(), "hex": hx, "sum": p.iter().map(|x| f64::from(*x)).sum::<f64>()})
            }
        };
        check(&format!("png {name}"), &c["png"], json!({"ok": png}));
        n += 1;
    }
    assert!(n >= 20, "{n}");
}

#[test]
fn ply_export_round() {
    // a model with one imported mesh writes a PLY this reader reads back with the same counts
    let mut model = Model::new();
    let b = unhex(&hex_of(b"ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n4 0 1 2 3\n"));
    let p = read_ply(&b).expect("read");
    let r = import_ply(&mut model, &p, "q");
    if let Some(root) = model.def_mut("root") {
        cc_m3d::model::place(root, &r.def, &cc_m3d::vec::IDENT);
    }
    let out = export_ply(&model, "auto");
    assert_eq!((out.vertices, out.faces), (4, 1));
    let back = read_ply(&out.bytes).expect("back");
    assert_eq!((back.vertices, back.faces), (4, 1));
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
