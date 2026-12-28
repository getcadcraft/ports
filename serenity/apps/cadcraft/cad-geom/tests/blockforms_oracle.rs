//! blockforms.rs (blockforms.js; CadCraft 0.17.0) against the JavaScript. `tests/data/blockforms_oracle.json`: node bf_oracle.mjs
//! (dotFor, lodLevel imported from the module); `tests/data/blockforms_dashes_oracle.json`: node bf_dash_oracle.mjs (drawsDashes
//! is not exported, so the script runs a copy of blockforms.js with `export` added to it, on drawings it builds from the specs
//! recorded in the file).
mod h3common;
use cc_cad::doc::{Block, Doc, Layer};
use cc_cad::entity::Entity;
use cc_cad::omap::OMap;
use cc_cad_geom::blockforms::*;
use h3common::{fl, same};
use serde_json::{Value, json};

#[test]
fn dot_for_and_lod_level() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/blockforms_oracle.json")).unwrap();
    assert!(cases.len() > 100);
    for (n, c) in cases.iter().enumerate() {
        let got = match c["name"].as_str().unwrap() {
            "dotFor" => json!(dot_for(fl(&c["segs"]), fl(&c["hand"]))),
            _ => json!(lod_level(fl(&c["t0"]), fl(&c["k"]), fl(&c["dot"]))),
        };
        same(&got, &c["out"], &format!("#{n}"));
    }
}

#[test]
fn ok_box_and_cl() {
    let b = |x0, y0, x1, y1| Box4 { x0, y0, x1, y1 };
    assert!(ok_box(&b(0.0, 0.0, 1.0, 1.0)));
    assert!(ok_box(&b(1.0, 1.0, 1.0, 1.0)));
    assert!(!ok_box(&b(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY)));
    assert!(!ok_box(&b(0.0, 0.0, f64::NAN, 1.0)));
    // cl: (v < 0 ? 0 : v >= n ? n - 1 : v | 0)
    assert_eq!(cl(-3.0, 64), 0);
    assert_eq!(cl(0.0, 64), 0);
    assert_eq!(cl(12.9, 64), 12);
    assert_eq!(cl(64.0, 64), 63);
    assert_eq!(cl(1e9, 64), 63);
    assert_eq!(cl(f64::NAN, 64), 0);
    assert_eq!(grid_n(), 64);
}

#[test]
fn draws_dashes_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/blockforms_dashes_oracle.json")).unwrap();
    assert_eq!(cases.len(), 4);
    for c in &cases {
        let sp = &c["spec"];
        let mut doc = Doc::new();
        doc.layers = OMap::new();
        doc.linetypes = OMap::new();
        doc.blocks = OMap::new();
        for l in sp["layers"].as_array().unwrap() {
            let name = l[0].as_str().unwrap();
            doc.layers.insert(name.to_string(), Layer::from_value(&json!({"name": name, "linetype": l[1]})));
        }
        for l in sp["lts"].as_array().unwrap() {
            let name = l[0].as_str().unwrap().to_string();
            let pattern: Vec<f64> = l[1].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            doc.linetypes.insert(name.clone(), cc_cad::doc::Linetype { name, description: String::new(), pattern });
        }
        for (name, es) in sp["blocks"].as_object().unwrap() {
            let ents: Vec<Entity> = es.as_array().unwrap().iter().map(Entity::from_value).collect();
            doc.blocks.insert(name.clone(), Block::new(name, cc_geom::P2::new(0.0, 0.0), ents));
        }
        let mut st = DashStore::default();
        let got: Vec<Value> = sp["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| json!(draws_dashes(&doc, &mut st, call[2].as_str(), call[1].as_str().unwrap(), call[0].as_str().unwrap())))
            .collect();
        same(&Value::Array(got), &c["out"], sp["name"].as_str().unwrap());
    }
}
