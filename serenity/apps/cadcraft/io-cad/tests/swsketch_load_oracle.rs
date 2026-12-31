//! swsketch_load.rs (swsketch.js `loadSwSketch`, CadCraft 0.17.0) against the JavaScript. `tests/data/swsketch_load_oracle.json` was made by
//! `node tests/oracle_js/swsketch_load_oracle.mjs <0.17.0 app dir> > tests/data/swsketch_load_oracle.json`: 22 exports opened as the drawing
//! (relations of every kind, dimensions, the origin, construction geometry, shared points, names taken or reserved, global variables and
//! equations, several sketches, exports refused); the objects, layers, meta, constraints, parameters and notes read back.
//! The catalog is `en.json` laid under 0.12.1's, as the JavaScript's oracle has it.
use cc_cad::Doc;
use cc_cad::i18n::Catalog;
use cc_io_cad::swsketch_load::{load_sw_sketch, message};
use serde_json::{Map, Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().filter(|k| !x[*k].is_null()).collect();
            let mut ky: Vec<&String> = y.keys().filter(|k| !y[*k].is_null()).collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn catalog() -> Catalog {
    let mut all = Map::new();
    for text in [include_str!("../../../../assets/lang/cadcraft/en.json"), include_str!("../../../../assets/lang/cadcraft/0.12.1/en.json")]
    {
        let v: Value = serde_json::from_str(text).unwrap();
        for (k, t) in v.as_object().unwrap() {
            all.insert(k.clone(), t.clone());
        }
    }
    Catalog::new(&Value::Object(all))
}

#[test]
fn load_sw_sketch_like_the_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/swsketch_load_oracle.json")).unwrap();
    let tr = catalog();
    assert!(all.as_object().unwrap().len() >= 22);
    for (name, c) in all.as_object().unwrap() {
        let mut doc = Doc::new();
        let got = load_sw_sketch(&mut doc, &c["input"], c["pick"].as_str().unwrap(), &tr);
        let want = &c["result"];
        match got {
            Err(e) => {
                assert_eq!(want["ok"], json!(false), "{name}: refused, the JavaScript opens it");
                assert_eq!(json!(message(&e, &tr)), want["error"], "{name} error");
            }
            Ok(l) => {
                assert_eq!(want["ok"], json!(true), "{name}: opened, the JavaScript refuses with {}", want["error"]);
                assert_eq!(l.sketch, want["sketch"].as_str().unwrap(), "{name} sketch");
                assert_eq!(json!(l.notes), want["report"]["notes"], "{name} notes");
                assert_eq!(json!(l.read), want["report"]["read"], "{name} read");
                assert_eq!(json!(l.constraints), want["report"]["constraints"], "{name} constraints made");
                let ents: Vec<Value> = doc
                    .all()
                    .iter()
                    .map(|e| {
                        let mut v = e.to_value();
                        if let Some(o) = v.as_object_mut() {
                            o.remove("id");
                            o.remove("key");
                        }
                        v
                    })
                    .collect();
                same(&Value::Array(ents), &c["ents"], &format!("{name} entities"));
                let cons: Vec<Value> = doc.constraints.iter().map(cc_cad::constraint::Con::to_value).collect();
                same(&Value::Array(cons), &c["constraints"], &format!("{name} constraint objects"));
                same(&doc.params, &c["params"], &format!("{name} params"));
                assert_eq!(json!([doc.undo_stack.len(), doc.redo_stack.len()]), c["undo"], "{name} history");
                assert_eq!(json!(doc.meta.get("name")), json!(c["meta"]["name"]), "{name} meta name");
                assert_eq!(json!(doc.meta.get("source")), json!(c["meta"]["source"]), "{name} meta source");
                assert_eq!(json!(doc.meta.get("format")), json!(c["meta"]["format"]), "{name} meta format");
            }
        }
    }
}
