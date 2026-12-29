//! dims.rs wired to dimkinds.rs against the JavaScript: `tests/data/dims_kinds_wired_oracle.json` was made by
//! `node dims_kinds_wired_oracle.mjs <0.17.0 app dir> > data/dims_kinds_wired_oracle.json` (ordinate and arc dimensions
//! measured, written and drawn; a linear jog, an inspection frame and breaks on a dimension).

use cc_cad::entity::Entity;
use cc_cad_geom::dims::{DIM_KINDS, dim_geometry, dim_measure, dim_text};
use serde_json::Value;

const ORACLE: &str = include_str!("data/dims_kinds_wired_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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

#[test]
fn kinds_are_the_eight() {
    assert_eq!(DIM_KINDS, ["linear", "aligned", "angular", "radius", "diameter", "ordinate", "arc", "jogged"]);
}

#[test]
fn ordinate_arc_and_extras_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (i, c) in o.as_array().unwrap().iter().enumerate() {
        let e = Entity::from_value(&c["e"]);
        same(&serde_json::json!(dim_measure(&e)), &c["measure"], &format!("case {i} measure"));
        assert_eq!(dim_text(&e), c["text"].as_str().unwrap(), "case {i} text");
        let g: Vec<Value> = dim_geometry(&e).iter().map(Entity::to_value).collect();
        same(&Value::Array(g), &c["geo"], &format!("case {i} geo"));
    }
}
