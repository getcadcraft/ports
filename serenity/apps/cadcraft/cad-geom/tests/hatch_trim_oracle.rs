//! hatch_trim.rs (hatch-trim.js: `hatchBoundary`, `xorLoops`, `loopsArea`, `trimHatchLoops`, `trimHatchAt`; CadCraft 0.17.0)
//! against the JavaScript. `tests/data/hatch_trim_oracle.json` was made by `node hatch_trim_oracle.mjs <0.17.0 app dir>
//! > data/hatch_trim_oracle.json`: boundaries with runs of collinear and doubled points, XORs of overlapping, nested, equal
//! and disjoint areas, trims by lines, circles and nothing, and TRIM on a drawing (Quick mode, chosen edges, a locked layer,
//! a hatch with nothing to cut it, an object that is no hatch).

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::hatch_trim::*;
use cc_geom::P2;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length {x:?} vs {y:?}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}
fn loops(v: &Value) -> Vec<Vec<f64>> {
    v.as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).collect()
}
fn pt(v: &Value) -> P2 {
    P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())
}

#[test]
fn hatch_trim_matches() {
    let o: Value = serde_json::from_str(include_str!("data/hatch_trim_oracle.json")).unwrap();
    for c in o["boundary"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let e = if name == "not-hatch" {
            Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }))
        } else {
            Entity::from_value(&json!({ "type": "hatch", "loops": c["loops"] }))
        };
        let got: Vec<Value> = hatch_boundary(&e).iter().map(|p| p.to_value()).collect();
        let want = c["r"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "boundary {name}");
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g["type"], "poly");
            assert_eq!(g["closed"], w["closed"], "boundary {name} closed");
            same(&g["pts"], &w["pts"], &format!("boundary {name}"));
        }
    }
    for c in o["xor"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let (a, b) = (loops(&c["a"]), loops(&c["b"]));
        same(&json!(xor_loops(&a, &b)), &c["r"], &format!("xor {name}"));
        same(&json!(loops_area(&a)), &c["area"], &format!("area {name}"));
    }
    let (mut kept, mut errors) = (0, 0);
    for c in o["trim"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let ents: Vec<Entity> = c["cutters"].as_array().unwrap().iter().map(Entity::from_value).collect();
        let refs: Vec<&Entity> = ents.iter().collect();
        let r = trim_hatch_loops(&loops(&c["loops"]), &refs, pt(&c["pick"]), None);
        match (&r, c["r"].get("error")) {
            (Err(e), Some(w)) => {
                errors += 1;
                assert_eq!(*e, w.as_str().unwrap(), "trim {name}");
            }
            (Ok(l), None) => {
                kept += 1;
                same(&json!(l), &c["r"]["loops"], &format!("trim {name}"));
            }
            _ => panic!("trim {name}: {r:?} vs {}", c["r"]),
        }
    }
    assert!(kept >= 5 && errors >= 4, "{kept} {errors}");
    let mk = || {
        let mut d = Doc::new();
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| json!([x0, y0, x1, y0, x1, y1, x0, y1]);
        d.load(&json!({ "layers": [{ "name": "0" }, { "name": "Locked", "locked": true }], "entities": [
            { "type": "hatch", "layer": "0", "loops": [rect(0.0, 0.0, 10.0, 10.0)] },
            { "type": "line", "layer": "0", "x1": 5, "y1": -1, "x2": 5, "y2": 11 },
            { "type": "line", "layer": "0", "x1": -1, "y1": 7, "x2": 11, "y2": 7 },
            { "type": "line", "layer": "0", "x1": 100, "y1": 0, "x2": 100, "y2": 10 },
            { "type": "hatch", "layer": "Locked", "loops": [rect(30.0, 0.0, 40.0, 10.0)] },
            { "type": "line", "layer": "0", "x1": 35, "y1": -1, "x2": 35, "y2": 11 },
            { "type": "text", "layer": "0", "x": 1, "y": 1, "text": "x", "h": 1 },
        ] }));
        d
    };
    let want_ids: Vec<u64> = o["ids"].as_array().unwrap().iter().map(|i| i["id"].as_u64().unwrap()).collect();
    let got_ids: Vec<u64> = mk().all().iter().map(|e| e.id.unwrap()).collect();
    assert_eq!(got_ids, want_ids, "ids");
    let mut done = 0;
    for c in o["at"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut d = mk();
        let before = d.undo_stack.len();
        let edges: Option<Vec<u64>> = c["edges"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap()).collect());
        let r = trim_hatch_at(&mut d, c["id"].as_u64().unwrap(), pt(&c["pt"]), edges.as_deref());
        match &c["r"] {
            Value::Null => assert_eq!(r, HatchTrim::NotHatch, "at {name}"),
            w if w.get("ok").is_some() => {
                done += 1;
                assert_eq!(r, HatchTrim::Done, "at {name}");
            }
            w => assert_eq!(r, HatchTrim::Error(w["error"].as_str().unwrap().to_string().leak()), "at {name}"),
        }
        assert_eq!((d.undo_stack.len() - before) as u64, c["undo"].as_u64().unwrap(), "at {name} undo steps");
        assert_eq!(d.all().len() as u64, c["n"].as_u64().unwrap(), "at {name} objects");
        let got = d.get(c["id"].as_u64().unwrap()).map(|e| e.to_value()["loops"].clone());
        match (got, &c["loops"]) {
            (None, Value::Null) => {}
            (Some(Value::Null), Value::Null) => {}
            (Some(g), w) => same(&g, w, &format!("at {name} loops")),
            (None, w) => panic!("at {name}: gone, want {w}"),
        }
    }
    assert_eq!(done, 4);
}
