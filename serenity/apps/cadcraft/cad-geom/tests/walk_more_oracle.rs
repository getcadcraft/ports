//! walk_more.rs (walk.js; CadCraft 0.17.0: polyBands with a linetype and corners, polyWide, clockwise, vpLtScale, byLayerRuns)
//! against the JavaScript. `tests/data/walk_more_oracle.json` was made by `node walk_more_oracle.mjs > walk_more_oracle.json`.
//! `mm2`, `tooSmall` and `pdfOut` are not exported by the JavaScript: their tests use values worked out by hand from its source.

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::{K, Prim};
use cc_cad_geom::walk_more::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/walk_more_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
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
fn strip(v: &Value) -> Value {
    // the JavaScript's primitives carry fields the Rust ones do not write (seg, boxed): compare the geometry
    match v {
        Value::Object(m) => Value::Object(
            m.iter().filter(|(k, _)| !matches!(k.as_str(), "seg" | "boxed" | "inf" | "dext")).map(|(k, x)| (k.clone(), strip(x))).collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(strip).collect()),
        _ => v.clone(),
    }
}

#[test]
fn wide_clockwise_and_bands_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let ents: std::collections::HashMap<String, Entity> =
        o["ents"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), Entity::from_value(v))).collect();
    for (k, w) in o["wide"].as_object().unwrap() {
        assert_eq!(poly_wide(&ents[k]), w.as_bool().unwrap(), "polyWide {k}");
    }
    for c in o["clockwise"].as_array().unwrap() {
        let r: Vec<f64> = c["r"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let want: Vec<f64> = c["o"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let got = clockwise(&r);
        assert_eq!(got.len(), want.len());
        for (a, b) in got.iter().zip(&want) {
            assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "clockwise {c}");
        }
    }
    for b in o["bands"].as_array().unwrap() {
        let (ek, dk) = (b["e"].as_str().unwrap(), b["d"].as_str().unwrap());
        let dash = match dk {
            "none" => None,
            "d1" => Some(PolyDash { pattern: vec![4.0, -2.0], scale: 1.0, each: false, at: vec![] }),
            "d1e" => Some(PolyDash { pattern: vec![4.0, -2.0], scale: 1.0, each: true, at: vec![] }),
            "d2" => Some(PolyDash { pattern: vec![6.0, -2.0, 0.0, -2.0], scale: 0.5, each: false, at: vec![1, 2] }),
            "d3" => Some(PolyDash { pattern: vec![20.0, -10.0], scale: 1.0, each: false, at: vec![] }),
            "fine" => Some(PolyDash { pattern: vec![0.0001, -0.0001], scale: 1.0, each: false, at: vec![] }),
            "zero" => Some(PolyDash { pattern: vec![0.0, 0.0], scale: 1.0, each: false, at: vec![] }),
            "badscale" => Some(PolyDash { pattern: vec![4.0, -2.0], scale: 0.0, each: false, at: vec![] }),
            "empty" => Some(PolyDash { pattern: vec![], scale: 1.0, each: false, at: vec![] }),
            "marks" => Some(PolyDash { pattern: vec![3.0, -1.0, 0.5, -1.0], scale: 1.0, each: true, at: vec![0, 2] }),
            other => panic!("{other}"),
        };
        let got = poly_bands_dashed(&ents[ek], dash.as_ref());
        let want = &b["r"];
        let tag = format!("{ek}/{dk}");
        match got {
            None => assert!(want.is_null(), "{tag}: expected {want}"),
            Some(g) => {
                let gj = json!({"loops": g.loops, "plain": g.plain.iter().map(prim_json).collect::<Vec<_>>(),
                    "marks": g.marks.iter().map(|m| json!({"el": m.el, "x": m.x, "y": m.y, "a": m.a})).collect::<Vec<_>>()});
                let mut w = strip(want);
                // marks come back as { el, i, f, x, y, a }: compare el, x, y, a
                if let Some(ms) = w["marks"].as_array_mut() {
                    for m in ms.iter_mut() {
                        *m = json!({"el": m["el"], "x": m["x"], "y": m["y"], "a": m["a"]});
                    }
                }
                same(&gj, &w, &tag);
            }
        }
    }
}

fn doc_of(src: &Value) -> Doc {
    let mut d = Doc::new();
    d.load(src);
    d
}

#[test]
fn psltscale_and_bylayer_runs_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let base = |extra: Value| {
        let mut b = json!({"meta": {"psltscale": 1}, "layers": [{"name": "0", "linetype": "Continuous"}, {"name": "D", "linetype": "DASHED"}], "entities": []});
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    let line = |layer: &str, lt: Option<&str>| {
        let mut e = json!({"type": "line", "layer": layer, "x1": 0, "y1": 0, "x2": 1, "y2": 1});
        if let Some(l) = lt {
            e["lt"] = json!(l);
        }
        e
    };
    let docs: Vec<(&str, Value)> = vec![
        ("nopsl", base(json!({"meta": {}}))),
        ("psl0", base(json!({"meta": {"psltscale": 0}}))),
        ("empty", base(json!({}))),
        ("layerdash", base(json!({"entities": [line("D", None)]}))),
        ("layercont", base(json!({"entities": [line("0", None)]}))),
        ("owndash", base(json!({"entities": [line("0", Some("CENTER"))]}))),
        ("owncont", base(json!({"entities": [line("D", Some("Continuous"))]}))),
        ("inblock", base(json!({"blocks": [{"name": "B", "base": {"x": 0, "y": 0}, "entities": [line("D", None)]}]}))),
        ("mydef", base(json!({"linetypes": [{"name": "MINE", "pattern": [1, -1]}], "entities": [line("0", Some("MINE"))]}))),
        ("mybad", base(json!({"linetypes": [{"name": "MINE", "pattern": [0, 0]}], "entities": [line("0", Some("MINE"))]}))),
    ];
    for (k, src) in &docs {
        let d = doc_of(src);
        for c in o["ltdocs"][k].as_array().unwrap() {
            let vp = Entity::from_value(&{
                let mut v = c["vp"].clone();
                v["type"] = json!("viewport");
                v
            });
            let got = vp_lt_scale(&d, &vp);
            same(&json!(got), &c["r"], &format!("{k} {}", c["vp"]));
        }
    }
    let bd = doc_of(
        &json!({"meta": {}, "layers": [{"name": "0", "color": 1}, {"name": "A", "color": "#10a0ff"}, {"name": "B", "color": 300}, {"name": "C", "color": 7.5},
        {"name": "H", "color": "#GGGGGG"}, {"name": "N", "color": 0}, {"name": "Z", "color": 255}], "entities": []}),
    );
    for c in o["by"].as_array().unwrap() {
        let mut e = json!({"type": "mtext", "layer": c["layer"], "x": 0, "y": 0, "h": 1});
        if !c["mt"].is_null() {
            e["mt"] = c["mt"].clone();
        }
        let ent = Entity::from_value(&e);
        let got = by_layer_runs(&bd, &ent, c["parent"].as_str());
        assert_eq!(got.as_deref(), c["r"].as_str(), "byLayerRuns {c}");
    }
}

#[test]
fn matrix_cull_and_underlay_frames() {
    // mm2: through the matrix, as it is without one
    let l = Prim::l(0.0, 0.0, 1.0, 0.0);
    assert_eq!(mm2(&[l], None), vec![l]);
    let m = [2.0, 0.0, 0.0, 2.0, 1.0, 1.0];
    let t = mm2(&[l], Some(&m));
    assert_eq!(t.len(), 1);
    assert!(t[0].k == K::L && (t[0].x1 - 1.0).abs() < 1e-12 && (t[0].x2 - 3.0).abs() < 1e-12 && (t[0].y1 - 1.0).abs() < 1e-12);
    // pdfOut of an underlay with a frame, a fade of 90 (held at 80) and no matrix
    let e = Entity::from_value(&json!({"type": "poly", "closed": true, "pts": [{"x": 0, "y": 0}, {"x": 4, "y": 0}, {"x": 4, "y": 3}],
        "pdf": {"file": "a.pdf", "page": 2, "w": 595, "h": 842, "clipped": 1, "fade": 90, "contrast": "x", "layers": 5}}));
    let p = pdf_out(&e, None, None).unwrap();
    assert_eq!(p.m, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.clip, vec![0.0, 0.0, 4.0, 0.0, 4.0, 3.0]);
    assert!(p.clipped && !p.mono);
    assert_eq!(p.contrast, 50.0);
    assert_eq!(p.layers, json!({}));
    assert!((p.alpha - 0.2).abs() < 1e-12);
    let p2 = pdf_out(&e, Some(&[1.0, 0.0, 0.0, 1.0, 10.0, 0.0]), Some(0.5)).unwrap();
    assert_eq!(p2.clip, vec![10.0, 0.0, 14.0, 0.0, 14.0, 3.0]);
    assert!((p2.alpha - 0.1).abs() < 1e-12);
    // tooSmall: a block 1 x 1 placed at scale 2 is 2 wide: fits a cull of 3, not of 2
    let mut d = Doc::new();
    d.load(&json!({"layers": [], "entities": [], "blocks": [{"name": "B", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1}]},
        {"name": "E", "base": {"x": 0, "y": 0}, "entities": []}]}));
    let b = d.blocks.get(&"B".to_string()).unwrap();
    assert!(too_small(&d, b, &[2.0, 0.0, 0.0, 2.0, 0.0, 0.0], 3.0));
    assert!(!too_small(&d, b, &[2.0, 0.0, 0.0, 2.0, 0.0, 0.0], 2.0));
    let e = d.blocks.get(&"E".to_string()).unwrap();
    assert!(!too_small(&d, e, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 100.0));
}
