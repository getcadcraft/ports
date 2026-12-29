//! stdlib_parts.rs (`partsList`, `partsCsv`, `partsTable` of stdlib.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/stdlib_parts_oracle.json` was made by `node stdlib_parts_oracle.mjs <0.17.0 app dir> > data/stdlib_parts_oracle.json`:
//! block references with and without part attributes, equal parts grouped, quantities and masses of odd shapes, item numbers
//! sorted by value ("A2" before "A11"), cells that need quoting or a leading quote, and two tables. (The words are the catalog
//! keys: the catalog is not loaded in the JavaScript run, and the Rust takes the words from a closure.)

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_engine::stdlib_parts::*;
use cc_geom::P2;
use serde_json::Value;

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}

#[test]
fn parts_match() {
    let o: Value = serde_json::from_str(include_str!("data/stdlib_parts_oracle.json")).unwrap();
    let tv = |k: &str| k.to_string();
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut doc = Doc::new();
        doc.change("t", |d| {
            for e in c["ents"].as_array().unwrap() {
                d.add(Entity::from_value(e))?;
            }
            Ok(())
        })
        .unwrap();
        let rows = parts_list(&doc);
        let w = c["rows"].as_array().unwrap();
        assert_eq!(rows.len(), w.len(), "{name} rows");
        for (r, v) in rows.iter().zip(w) {
            let nums: Vec<&str> = v["numbers"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
            assert_eq!(r.numbers.iter().map(String::as_str).collect::<Vec<_>>(), nums, "{name} numbers");
            close(r.qty, v["qty"].as_f64().unwrap(), &format!("{name} qty"));
            assert_eq!(r.type_, v["type"].as_str().unwrap(), "{name} type");
            assert_eq!(r.std, v["std"].as_str().unwrap(), "{name} std");
            assert_eq!(r.size, v["size"].as_str().unwrap(), "{name} size");
            assert_eq!(r.length, v["length"].as_str().unwrap(), "{name} length");
            assert_eq!(r.material, v["material"].as_str().unwrap(), "{name} material");
            assert_eq!(r.mass_each, v["massEach"].as_f64(), "{name} mass");
        }
        assert_eq!(parts_csv(&rows, &tv), c["csv"].as_str().unwrap(), "{name} csv");
        for t in c["tables"].as_array().unwrap() {
            let at = P2::new(t["at"]["x"].as_f64().unwrap(), t["at"]["y"].as_f64().unwrap());
            let got = parts_table(&rows, at, t["h"].as_f64().unwrap(), &tv);
            let want = t["ents"].as_array().unwrap();
            assert_eq!(got.len(), want.len(), "{name} table entities");
            for (g, v) in got.iter().zip(want) {
                let gv = g.to_value();
                assert_eq!(gv["type"], v["type"], "{name} type");
                for k in ["x1", "y1", "x2", "y2", "x", "y", "h", "rot", "wf"] {
                    if let Some(x) = v.get(k).and_then(Value::as_f64) {
                        close(gv[k].as_f64().unwrap(), x, &format!("{name} {k}"));
                    }
                }
                for k in ["s", "ha", "va"] {
                    if let Some(x) = v.get(k) {
                        assert_eq!(&gv[k], x, "{name} {k}");
                    }
                }
            }
        }
    }
}
