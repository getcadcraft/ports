//! clip.rs `read_clip_with` and `Clipboard::put` (clipboard.js `readClip` with `includeRecords`, the `xrec` field and the records an
//! object's extension dictionary carries; CadCraft 0.17.0) against the JavaScript. `tests/data/clip_records_oracle.json` was made by
//! `node tests/clip_records_oracle.mjs <0.17.0 app dir> > tests/data/clip_records_oracle.json`: 53 clips, each read with and without records.
//! The catalog is empty, so an error is its catalog key.
use cc_cad::entity::Entity;
use cc_engine::Lang;
use cc_engine::clip::{Clip, Clipboard, read_clip_with};
use serde_json::{Value, json};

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

#[test]
fn read_clip_with_records_like_the_javascript() {
    let all: Vec<Value> = serde_json::from_str(include_str!("data/clip_records_oracle.json")).unwrap();
    assert!(all.len() >= 100);
    let lang = Lang::new(&json!({}));
    for c in &all {
        let name = format!("{} (records {})", c["name"], c["include"]);
        let got = read_clip_with(c["raw"].as_str().unwrap(), &lang, c["include"].as_bool().unwrap());
        match (&got, c["out"].get("error")) {
            (Err(e), Some(want)) => assert_eq!(&json!(e), want, "{name}"),
            (Ok(_), Some(want)) => panic!("{name}: read, the JavaScript refuses with {want}"),
            (Err(e), None) => panic!("{name}: refused with {e}, the JavaScript reads it"),
            (Ok(clip), None) => same(&clip.to_value(), &c["out"]["clip"], &name),
        }
    }
}

#[test]
fn a_copy_with_records_the_store_would_refuse_stays_in_memory() {
    let lang = Lang::new(&json!({}));
    let read = |records: Value| -> Clip {
        let line = json!({ "type": "line", "layer": "0", "color": null, "x1": 0, "y1": 0, "x2": 5, "y2": 5, "_dwgXrecords": records });
        let raw = json!({ "format": "cadcraft-clipboard", "version": 1, "id": "a", "time": 1, "units": "", "space": "model", "from": "", "entities": [line], "blocks": [], "layers": [] });
        let mut clip = read_clip_with(&raw.to_string(), &lang, true).unwrap_or_else(|e| panic!("{e}"));
        // a local copy is not checked: put in what the shared format would refuse
        if let Some(e) = clip.entities.first_mut() {
            let mut v = e.to_value();
            v["_dwgXrecords"] = json!({ "records": [{ "name": "ACAD_X", "data": [[1, "x"]] }] });
            *e = Entity::from_value(&v);
        }
        clip
    };
    let good = json!({ "records": [{ "name": "APP", "data": [[1, "x"]] }] });
    let mut cb = Clipboard::default();
    let mut offered = false;
    let shared = cb.put(read(good), |_| {
        offered = true;
        true
    });
    assert!(!shared && !offered, "a record the shared format refuses is not offered to the store");
    assert!(cb.mem.is_some(), "the copy stays");
}
