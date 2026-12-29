//! walk.js `mm2`, `pdfOut`, `tooSmall` and drawing-content.js `checkNoLoop` (CadCraft 0.17.0) against the JavaScript.
//! Not exported by the 0.17.0 files: `tests/data/walk_reasoned_oracle.mjs` runs copies with an added export line.
//! `tests/data/walk_reasoned_oracle.json` is its output (node, the real 0.17.0 modules).

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::drawing_content::check_no_loop;
use cc_cad_geom::geom::{Prim, prims};
use cc_cad_geom::walk_more::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/walk_reasoned_oracle.json");

fn near(a: f64, b: f64, what: &str) {
    assert!(a == b || (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}
fn nums(v: &Value) -> Option<[f64; 6]> {
    let a = v.as_array()?;
    let mut m = [0.0; 6];
    for (i, x) in a.iter().enumerate().take(6) {
        m[i] = x.as_f64()?;
    }
    Some(m)
}
fn prim_json(p: &Prim) -> Value {
    if p.is_l() {
        json!({"k": "L", "x1": p.x1, "y1": p.y1, "x2": p.x2, "y2": p.y2})
    } else {
        let mut m = json!({"k": "A", "cx": p.cx, "cy": p.cy, "r": p.r, "a0": p.a0, "a1": p.a1});
        if p.full {
            m["full"] = json!(true);
        }
        if let Some(r) = p.rev {
            m["rev"] = json!(r);
        }
        m
    }
}
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => near(x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN), path),
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            // the JavaScript's primitives carry fields the Rust ones do not write (seg, boxed): compare the geometry
            let skip = |k: &&String| !matches!(k.as_str(), "seg" | "boxed" | "inf" | "dext");
            let mut kx: Vec<&String> = x.keys().filter(skip).collect();
            let mut ky: Vec<&String> = y.keys().filter(skip).collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn mm2_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (i, c) in o["mm2"].as_array().unwrap().iter().enumerate() {
        let e = Entity::from_value(&c["e"]);
        let ps = prims(&e, None);
        let got: Vec<Value> = mm2(&ps, nums(&c["m"]).as_ref()).iter().map(prim_json).collect();
        if c["r"].is_string() {
            continue;
        }
        same(&Value::Array(got), &c["r"], &format!("mm2 case {i}"));
    }
}

#[test]
fn pdf_out_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let cases = o["pdf"].as_array().unwrap();
    assert!(cases.len() > 50);
    for (i, c) in cases.iter().enumerate() {
        let e = Entity::from_value(&c["e"]);
        let alpha = c["o"].get("alpha").and_then(Value::as_f64);
        let p = pdf_out(&e, nums(&c["m"]).as_ref(), alpha).unwrap();
        let r = &c["r"];
        let w = format!("pdfOut case {i}");
        near(p.alpha, r["alpha"].as_f64().unwrap(), &format!("{w} alpha"));
        near(p.contrast, r["contrast"].as_f64().unwrap_or_else(|| f64::NAN), &format!("{w} contrast"));
        assert_eq!(p.clipped, r["clipped"].as_bool().unwrap(), "{w} clipped");
        assert_eq!(p.mono, r["mono"].as_bool().unwrap(), "{w} mono");
        same(&json!(p.m), &r["m"], &format!("{w} m"));
        same(&json!(p.clip), &r["clip"], &format!("{w} clip"));
        same(&p.layers, &r["layers"], &format!("{w} layers"));
        assert_eq!(p.file, r["file"].clone(), "{w} file");
    }
}

#[test]
fn too_small_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let ln = |x1: i32, y1: i32, x2: i32, y2: i32| json!({"type": "line", "layer": "0", "x1": x1, "y1": y1, "x2": x2, "y2": y2});
    let blocks = json!([
        {"name": "B", "base": {"x": 0, "y": 0}, "entities": [ln(0, 0, 1, 1)]},
        {"name": "E", "base": {"x": 0, "y": 0}, "entities": []},
        {"name": "W", "base": {"x": 0, "y": 0}, "entities": [ln(0, 0, 10, 0)]},
        {"name": "N", "base": {"x": 0, "y": 0}, "entities": [{"type": "insert", "layer": "0", "block": "B", "x": 5, "y": 5}]},
        {"name": "C", "base": {"x": 0, "y": 0}, "entities": [{"type": "circle", "layer": "0", "cx": 0, "cy": 0, "r": 2}]},
        {"name": "P", "base": {"x": 0, "y": 0}, "entities": [ln(0, 0, 0, 0)]},
    ]);
    let mut blocks = blocks;
    blocks[2]["entities"][0]["y2"] = json!(0.1);
    let mut d = Doc::new();
    d.load(&json!({"layers": [], "entities": [], "blocks": blocks}));
    let cases = o["small"].as_array().unwrap();
    assert!(cases.len() > 200);
    for c in cases {
        let n = c["b"].as_str().unwrap().to_string();
        let b = d.blocks.get(&n).unwrap();
        let m = nums(&c["m"]).unwrap();
        let cull = c["cull"].as_f64().unwrap();
        assert_eq!(too_small(&d, b, &m, cull), c["r"].as_bool().unwrap(), "tooSmall {c}");
    }
}

#[test]
fn check_no_loop_matches_the_javascript() {
    use cc_cad::doc::Block;
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let ins = |b: &str| Entity::from_value(&json!({"type": "insert", "block": b, "x": 0, "y": 0}));
    let mut d = Doc::new();
    let mut add = |n: &str, es: Vec<Entity>| {
        d.blocks.insert(n.to_string(), Block::new(n, Default::default(), es));
    };
    add("A", vec![ins("B")]);
    add("B", vec![ins("C"), ins("A")]);
    add("C", vec![]);
    add("D", vec![ins("C"), ins("Missing")]);
    add("S", vec![ins("S")]);
    add("T", vec![ins("U"), ins("U")]);
    add(
        "U",
        vec![
            ins("V"),
            Entity::from_value(&json!({"type": "insert"})),
            Entity::from_value(&json!({"type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1})),
        ],
    );
    add("V", vec![]);
    for c in o["loop"].as_array().unwrap() {
        let n = c["n"].as_str().unwrap();
        let got = check_no_loop(&d, n);
        match c["r"].as_object() {
            Some(r) => {
                assert_eq!(c["r"]["msg"], json!("content.loop"));
                assert_eq!(got, Err(r["block"].as_str().unwrap().to_string()), "checkNoLoop {n}");
            }
            None => assert_eq!(got, Ok(()), "checkNoLoop {n}"),
        }
    }
}
