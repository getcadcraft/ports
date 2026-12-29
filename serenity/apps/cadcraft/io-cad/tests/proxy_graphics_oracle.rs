//! proxy_graphics.rs (dwg/proxy-graphics.js; CadCraft 0.17.0) against the JavaScript. `tests/data/proxy_graphics_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node proxy_graphics_oracle.mjs > proxy_graphics_oracle.json`: 35 proxy pictures built record by record (every
//! record type, traits, pushed transforms with rotation / scale / mirror, clips, a head, hostile counts, short and cut streams) and ten
//! groups lists for proxyBytesFromDxf.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use cc_io_cad::proxy_graphics::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/proxy_graphics_oracle.json");

fn num(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else if x == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(x)
    }
}
fn p3(p: P3) -> Value {
    Value::Array(p.iter().map(|x| num(*x)).collect())
}
fn item_json(i: &Item) -> Value {
    let mut m = Map::new();
    match &i.shape {
        Shape::Circle { center, r } => {
            m.insert("kind".into(), json!("circle"));
            m.insert("center".into(), p3(*center));
            m.insert("r".into(), num(*r));
        }
        Shape::Arc { center, r, a0, a1 } => {
            m.insert("kind".into(), json!("arc"));
            m.insert("center".into(), p3(*center));
            m.insert("r".into(), num(*r));
            m.insert("a0".into(), num(*a0));
            m.insert("a1".into(), num(*a1));
        }
        Shape::Line { a, b } | Shape::Xline { a, b } | Shape::Ray { a, b } => {
            m.insert(
                "kind".into(),
                json!(match &i.shape {
                    Shape::Line { .. } => "line",
                    Shape::Xline { .. } => "xline",
                    _ => "ray",
                }),
            );
            m.insert("a".into(), p3(*a));
            m.insert("b".into(), p3(*b));
        }
        Shape::Polyline { pts } => {
            m.insert("kind".into(), json!("polyline"));
            m.insert("pts".into(), Value::Array(pts.iter().map(|p| p3(*p)).collect()));
        }
        Shape::Polygon { pts, filled } => {
            m.insert("kind".into(), json!("polygon"));
            m.insert("pts".into(), Value::Array(pts.iter().map(|p| p3(*p)).collect()));
            m.insert("filled".into(), json!(filled));
        }
        Shape::Text { pos, height, rotation, width_factor, oblique, text } => {
            m.insert("kind".into(), json!("text"));
            m.insert("pos".into(), p3(*pos));
            m.insert("height".into(), num(*height));
            m.insert("rotation".into(), num(*rotation));
            m.insert("widthFactor".into(), num(*width_factor));
            m.insert("oblique".into(), num(*oblique));
            m.insert("text".into(), json!(text));
        }
    }
    m.insert("color".into(), json!(i.color));
    for (k, v) in [("layer", i.layer), ("linetype", i.linetype), ("lineweight", i.lineweight)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(t) = i.true_color {
        m.insert("trueColor".into(), json!(t));
    }
    m.insert(
        "clip".into(),
        i.clip.as_ref().map_or(Value::Null, |c| Value::Array(c.iter().map(|p| json!([num(p[0]), num(p[1])])).collect())),
    );
    Value::Object(m)
}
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
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

#[test]
fn pictures() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for w in o["proxies"].as_array().unwrap() {
        let r = read_proxy_graphics(&unhex(w["hex"].as_str().unwrap()));
        let got = json!({
            "items": r.items.iter().map(item_json).collect::<Vec<_>>(),
            "skipped": Value::Object(r.skipped.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()),
            "truncated": r.truncated,
        });
        same(&got, &w["r"], &format!("picture {}", w["name"]));
    }
    // null bytes: the same as none
    assert_eq!(o["nullIn"], json!({ "items": [], "skipped": {}, "truncated": false }));
    assert_eq!(read_proxy_graphics(&[]), Proxy::default());
}

#[test]
fn bytes_from_dxf() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for w in o["dxf"].as_array().unwrap() {
        let groups: Vec<(i64, String)> = w["g"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|g| !g.is_null())
                    .map(|g| {
                        let code = match &g[0] {
                            Value::String(s) => s.parse::<f64>().unwrap() as i64,
                            v => v.as_f64().unwrap() as i64,
                        };
                        let val = match &g[1] {
                            Value::String(s) => s.clone(),
                            v => v.to_string(),
                        };
                        (code, val)
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(json!(proxy_bytes_from_dxf(&groups)), w["r"], "dxf {}", w["name"]);
    }
}
