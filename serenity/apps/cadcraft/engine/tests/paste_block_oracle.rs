//! `paste_as_block` (draft-small.js `pasteAsBlock`, CadCraft 0.17.0) against the JavaScript. `tests/data/paste_block_oracle.json`:
//! `node pb_oracle.mjs` loads each drawing in the real Doc, runs `pasteAsBlock` inside `doc.change('PASTEBLOCK')` with the clip,
//! and records the result, the blocks, the model objects, the layer names and the undo labels. Expected values are the JavaScript's (the random `key` the JavaScript gives a new object is removed from the file).
use cc_cad::Doc;
use cc_engine::clip::{paste_as_block, read_clip};
use cc_engine::lang::Lang;
use cc_geom::P2;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
/// The port writes `color: null` for an object with no colour of its own; the JavaScript leaves the key out for objects that never went through `doc.add`.
fn bare(v: &mut Value) {
    match v {
        Value::Object(o) => {
            if o.get("color").is_some_and(Value::is_null) {
                o.remove("color");
            }
            o.values_mut().for_each(bare);
        }
        Value::Array(a) => a.iter_mut().for_each(bare),
        _ => {}
    }
}
fn p(v: &Value) -> P2 {
    P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())
}

#[test]
fn paste_as_block_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/paste_block_oracle.json")).unwrap();
    let lang = Lang::new(&Value::Null);
    for c in d.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut doc = Doc::new();
        doc.load(&c["doc"]);
        if let Some(l) = c["cur"].as_str() {
            doc.current.layer = l.to_string();
        }
        let clip = read_clip(&c["clip"].to_string(), &lang).unwrap_or_else(|e| panic!("{name}: clip refused: {e}"));
        let r = doc
            .change("PASTEBLOCK", |t| paste_as_block(t, &clip, p(&c["at"]), p(&c["base"]), &lang))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let want = &c["r"];
        assert_eq!(json!(r.id), want["id"], "{name} id");
        assert_eq!(json!(r.name), want["name"], "{name} name");
        assert_eq!(json!(r.n), want["n"], "{name} n");
        assert_eq!(json!(r.layers), want["layers"], "{name} layers");
        assert_eq!(json!(r.renamed), want["renamed"], "{name} renamed");
        assert_eq!(r.note.is_empty(), want["note"] == "", "{name} note");
        let snap = doc.snapshot();
        let (mut blocks, mut want_blocks) = (snap["blocks"].clone(), c["blocks"].clone());
        bare(&mut blocks);
        bare(&mut want_blocks);
        same(&blocks, &want_blocks, &format!("{name} blocks"));
        same(&snap["model"], &c["model"], &format!("{name} model"));
        let layers: Vec<&str> = snap["layers"].as_array().unwrap().iter().map(|l| l["name"].as_str().unwrap()).collect();
        let want_layers: Vec<&str> = c["layers"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        assert_eq!(layers, want_layers, "{name} layer names");
        assert_eq!(snap["undo"], c["undo"], "{name} undo");
    }
}
