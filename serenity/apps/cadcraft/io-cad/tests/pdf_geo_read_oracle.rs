//! pdf_geo_read.rs (pdf-geo-read.js; CadCraft 0.17.0) against the JavaScript. `tests/data/pdf_geo_read_oracle.json` was made by
//! running the reference under node: `node pdfgeo_oracle.mjs > pdf_geo_read_oracle.json` (small PDF texts built by the script,
//! well formed and hostile; each byte is the character of the same number).

use cc_io_cad::pdf_geo_read::*;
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
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn pdf_geo_read_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/pdf_geo_read_oracle.json")).unwrap();
    assert!(cases.len() > 60);
    for (n, c) in cases.iter().enumerate() {
        let bytes: Vec<u8> = c["s"].as_str().unwrap().chars().map(|ch| ch as u32 as u8).collect();
        let got = match read_pdf_location(&bytes, c["page"].as_f64().unwrap()) {
            PdfLocation::None => Value::Null,
            PdfLocation::Unreadable => json!({"unreadable": true}),
            PdfLocation::Found { epsg, wkt, points } => {
                let mut o = serde_json::Map::new();
                if let Some(e) = epsg {
                    o.insert("epsg".into(), json!(e));
                } else {
                    o.insert("wkt".into(), json!(wkt));
                }
                o.insert(
                    "points".into(),
                    Value::Array(points.iter().map(|p| json!({"px": p.px, "py": p.py, "lat": p.lat, "lon": p.lon})).collect()),
                );
                Value::Object(o)
            }
        };
        same(&got, &c["out"], &format!("#{n} {}", c["k"]));
    }
}
