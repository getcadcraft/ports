//! io/step/*.js (part21, geom, csg, tess, read; 0.17.0) against the JavaScript's own results: `readStep` on 33 STEP files (OpenCascade
//! and other exporters' solids, assemblies, mapped items, colours, a void, faceted and tessellated bodies, CSG trees, wires, a
//! material with a density), with and without `wires`, `treesOnly`, `placementsOnly`, a given tolerance, a file cut at 60 %, and
//! hostile texts (empty, garbage, damaged lines, an unclosed string, a byte order mark); and Part 21's `parseParams` on
//! escapes, numbers, refs, enums, typed values and malformed lists.
//!
//! The oracle `tests/data/step_read_oracle.json` and the files under `tests/data/step/` (the first 25 are the projects' own
//! fixtures; `syn_*.step` are written by the script):
//! `node gen-step.mjs` (scratch script of this task: it imports `app/io/step/read.js` and `part21.js` of ModelCraft 0.17.0, runs
//! every file in `tests/data/step/`, and writes the summaries: counts, notes, trees, per solid sum / weighted sum / first and
//! last six of positions, indices, faces; the elementary surfaces; the placements and colours).

mod common;

use cc_io_m3d::step_csg::{Node, Tree};
use cc_io_m3d::step_part21::{V, parse_params, scan_step};
use cc_io_m3d::step_read::{PathStep, ReadOpts, ReadOut, StepReadError, SurfSpec, read_step, read_step_material};
use cc_m3d::js;
use common::{arr, arr64, same, unhex};
use serde_json::{Map, Value, json};

fn numeric_key(k: &str) -> bool {
    matches!(k, "n" | "max" | "mb")
}
fn vars_json(v: &[(String, String)]) -> Value {
    let mut m = Map::new();
    for (k, x) in v {
        m.insert(k.clone(), if numeric_key(k) { json!(js::str_num(x)) } else { json!(x) });
    }
    Value::Object(m)
}
fn node_json(n: &Node) -> Value {
    match n {
        Node::Op { op, a, b } => json!({"op": op, "a": node_json(a), "b": node_json(b)}),
        Node::Shape { shape, sizes, place, name } => {
            let mut s = Map::new();
            for (k, v) in sizes {
                s.insert((*k).to_string(), json!(v));
            }
            json!({"shape": shape, "sizes": s, "place": place, "name": name})
        }
        Node::Unread(t) => json!({"unread": t}),
    }
}
fn tree_json(t: &Tree) -> Value {
    let mut m = Map::new();
    m.insert("name".into(), json!(t.name));
    m.insert("unitMm".into(), json!(t.unit_mm));
    m.insert("root".into(), t.root.as_ref().map_or(Value::Null, node_json));
    if let Some(r) = &t.refused {
        m.insert("refused".into(), json!(r));
        m.insert("vars".into(), vars_json(&t.vars));
    }
    Value::Object(m)
}
fn path_json(p: &[PathStep]) -> Value {
    if p.is_empty() {
        return Value::Null;
    }
    Value::Array(
        p.iter()
            .map(|s| {
                let mut m = Map::new();
                m.insert("k".into(), json!(s.k));
                m.insert("rep".into(), json!(s.rep));
                if let Some(n) = &s.n {
                    m.insert("n".into(), json!(n));
                    if s.full {
                        m.insert("full".into(), json!(true));
                    }
                }
                Value::Object(m)
            })
            .collect(),
    )
}
fn surf_json(s: &Option<SurfSpec>) -> Value {
    match s {
        None => Value::Null,
        Some(SurfSpec::Plane { n, o }) => json!({"type": "plane", "n": n, "o": o}),
        Some(SurfSpec::Cylinder { o, d, r }) => json!({"type": "cylinder", "o": o, "d": d, "r": r}),
        Some(SurfSpec::Cone { o, d, k }) => json!({"type": "cone", "o": o, "d": d, "k": k}),
        Some(SurfSpec::Sphere { c, r }) => json!({"type": "sphere", "c": c, "r": r}),
        Some(SurfSpec::Torus { c, d, big_r, r }) => json!({"type": "torus", "c": c, "d": d, "R": big_r, "r": r}),
    }
}

fn summ(r: &ReadOut) -> Value {
    if let Some(p) = &r.placements {
        return json!({"placements": p.iter().map(|x| json!({"solid": x.solid, "T": x.t, "path": x.path.as_ref().map_or(Value::Null, |p| Value::Array(path_json(p).as_array().cloned().unwrap_or_default()))})).collect::<Vec<_>>()});
    }
    let notes: Vec<Value> = r.notes.iter().map(|(k, v)| json!({"key": k, "vars": vars_json(v)})).collect();
    let c = &r.counts;
    let treesonly = r.solids.is_empty() && r.tol == 0.0;
    let mut counts = Map::new();
    counts.insert("entities".into(), json!(c.entities));
    if !treesonly {
        for (k, v) in [
            ("solids", c.solids),
            ("instances", c.instances),
            ("faces", c.faces),
            ("failedFaces", c.failed_faces),
            ("triangles", c.triangles),
            ("coloured", c.coloured),
        ] {
            counts.insert(k.into(), json!(v));
        }
        if let Some(w) = c.wires {
            counts.insert("wires".into(), json!(w));
        }
    }
    let solids: Vec<Value> = r
        .solids
        .iter()
        .map(|s| {
            json!({"name": s.name, "kind": s.kind, "pos": arr64(&s.positions), "idx": arr(&s.indices), "tf": arr(&s.tri_face), "faces": s.faces,
                "failedFaces": s.failed_faces,
                "faceIds": arr64(&s.face_ids.iter().map(|x| x.map_or(0.0, |v| v as f64)).collect::<Vec<_>>()),
                "faceNames": s.face_names, "solid": s.solid, "T": s.t, "path": path_json(&s.path), "colour": s.colour, "alpha": s.alpha,
                "faceColours": s.face_colours, "ownColour": s.own_colour, "surfs": s.surfs.iter().map(surf_json).collect::<Vec<_>>()})
        })
        .collect();
    let mut m = Map::new();
    m.insert("schema".into(), json!(r.schema));
    m.insert("schemaName".into(), json!(r.schema_name));
    m.insert("unitMm".into(), json!(r.unit_mm));
    m.insert("angle".into(), json!(r.angle));
    if !treesonly {
        m.insert("uncertainty".into(), json!(r.uncertainty));
        m.insert("tol".into(), json!(r.tol));
    } else {
        m.insert("uncertainty".into(), Value::Null);
    }
    m.insert("size".into(), if treesonly { Value::Null } else { json!(r.size) });
    m.insert("notes".into(), json!(notes));
    m.insert("counts".into(), Value::Object(counts));
    m.insert(
        "material".into(),
        r.material.as_ref().map_or(Value::Null, |x| match x.density {
            Some(d) => json!({"name": x.name, "density": d}),
            None => json!({"name": x.name}),
        }),
    );
    m.insert("trees".into(), json!(r.trees.iter().map(tree_json).collect::<Vec<_>>()));
    m.insert("solids".into(), json!(solids));
    m.insert("wires".into(), json!(r.wires.iter().map(|w| arr64(&w.points)).collect::<Vec<_>>()));
    Value::Object(m)
}

fn err_json(e: &StepReadError) -> Value {
    let trees = if e.code == "step.err.no_solids" || e.code == "step.err.no_faces_built" {
        json!(e.trees.iter().map(tree_json).collect::<Vec<_>>())
    } else {
        Value::Null
    };
    json!({"err": e.code, "vars": vars_json(&e.vars), "trees": trees})
}

fn run(bytes: &[u8], opts: ReadOpts) -> Value {
    match read_step(bytes, opts) {
        Ok(r) => json!({"ok": summ(&r)}),
        Err(e) => err_json(&e),
    }
}

fn check(want: &Value, got: &Value, tag: &str) {
    if let Err(e) = same(want, got, tag) {
        panic!("{e}");
    }
}

fn v_json(v: &V) -> Value {
    match v {
        V::Null => Value::Null,
        V::Derived => json!({"derived": true}),
        V::Num(x) => json!(x),
        V::Str(s) => json!(s),
        V::Ref(n) => json!({"ref": n}),
        V::Enum(e) => json!({"enum": e}),
        V::Bin(b) => json!({"bin": b}),
        V::Typed(n, x) => json!({"typed": n, "value": v_json(x)}),
        V::List(l) => Value::Array(l.iter().map(v_json).collect()),
    }
}

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/step_read_oracle.json")).expect("oracle")
}

fn file_bytes(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/step/{name}", env!("CARGO_MANIFEST_DIR"))).expect("fixture")
}

#[test]
fn files_read_like_the_javascript() {
    let o = oracle();
    let files = o["files"].as_array().expect("files");
    assert!(files.len() >= 30);
    for f in files {
        let name = f["file"].as_str().expect("name");
        let bytes = file_bytes(name);
        check(&f["def"], &run(&bytes, ReadOpts::default()), &format!("{name} default"));
        check(&f["wires"], &run(&bytes, ReadOpts { wires: true, ..ReadOpts::default() }), &format!("{name} wires"));
        if !f["trees"].is_null() {
            check(&f["trees"], &run(&bytes, ReadOpts { trees_only: true, ..ReadOpts::default() }), &format!("{name} treesOnly"));
        }
        if !f["place"].is_null() {
            check(&f["place"], &run(&bytes, ReadOpts { placements_only: true, ..ReadOpts::default() }), &format!("{name} placements"));
        }
        if !f["tol"].is_null() {
            check(&f["tol"], &run(&bytes, ReadOpts { tol: Some(0.5), ..ReadOpts::default() }), &format!("{name} tol"));
        }
        if !f["cut60"].is_null() {
            let cut = &bytes[..bytes.len() * 6 / 10];
            check(&f["cut60"], &run(cut, ReadOpts::default()), &format!("{name} cut"));
        }
    }
}

#[test]
fn hostile_texts_refuse_like_the_javascript() {
    let o = oracle();
    for t in o["text"].as_array().expect("text") {
        let name = t["name"].as_str().expect("name");
        let bytes = unhex(t["hex"].as_str().expect("hex"));
        check(&t["res"], &run(&bytes, ReadOpts::default()), name);
    }
}

#[test]
fn part21_parameters_parse_like_the_javascript() {
    let o = oracle();
    for t in o["parse"].as_array().expect("parse") {
        let text = t["text"].as_str().expect("text");
        let got = match scan_step(text.as_bytes()) {
            Ok(ix) => {
                if ix.count == 0 {
                    json!({"ok": "none", "errors": ix.errors.len()})
                } else {
                    match parse_params(text.as_bytes(), ix.starts[0], ix.ends[0]) {
                        Ok(p) => json!({"ok": p.iter().map(v_json).collect::<Vec<_>>(), "errors": ix.errors.len()}),
                        Err(e) => json!({"err": e.0}),
                    }
                }
            }
            Err(e) => json!({"err": e.0}),
        };
        check(&t["res"], &got, text);
    }
}

#[test]
fn material_alone_is_the_one_of_the_full_read() {
    let b = file_bytes("syn_material.step");
    let p = read_step_material(&b);
    let m = p.material.expect("material");
    assert_eq!(m.name, "Steel 1018");
    assert!((m.density.unwrap_or(0.0) - 7.87).abs() < 1e-9);
    assert!(!p.no_unit);
    assert_eq!(p.count, 1);
    assert_eq!(read_step_material(b"nope").count, 0);
}
