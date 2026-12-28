//! plot-windows.js (plot_windows.rs; CadCraft 0.17.0) against the JavaScript. `tests/data/plot_windows_oracle.json` was made by running
//! the reference under node: `node plotwin_oracle.mjs > plot_windows_oracle.json` (frames of every kind on a layer, blocks with and
//! without extent, ordering of windows into rows, the sheets of several windows on several papers and scales).

use cc_cad::doc::Doc;
use cc_cad_geom::geom::Bounds;
use cc_engine::plot_windows::*;
use cc_io_cad::pagesetup::{Margins, SheetOptions, SheetPaper};
use cc_io_cad::plot::{make_paper, unit_mm};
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

fn bounds(v: &Value) -> Bounds {
    let f = |k: &str| match &v[k] {
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    };
    Bounds { min_x: f("minX"), min_y: f("minY"), max_x: f("maxX"), max_y: f("maxY") }
}
fn bl(l: &[Bounds]) -> Value {
    Value::Array(l.iter().map(|b| json!({"minX": b.min_x, "minY": b.min_y, "maxX": b.max_x, "maxY": b.max_y})).collect())
}
fn doc_of(all: &Value, ents: &Value, name: Option<&str>) -> Doc {
    let mut d = Doc::new();
    d.load(&json!({"entities": ents, "blocks": all["blocks"], "layers": all["layers"]}));
    if let Some(n) = name {
        d.meta.insert("name".into(), json!(n));
    }
    d
}
fn options(o: &Value) -> SheetOptions {
    let key = o["paper"].as_str().unwrap();
    let p = make_paper(key, o["portrait"] == true);
    let k = unit_mm(&p.unit).unwrap_or(1.0);
    let m = |k: &str, d: f64| o["margins"].get(k).and_then(Value::as_f64).unwrap_or(d);
    let margins = Margins { left: m("left", 5.0), bottom: m("bottom", 5.0), right: m("right", 5.0), top: m("top", 5.0) };
    SheetOptions {
        paper: SheetPaper { key: p.key.clone(), unit: "mm".into(), w: p.w * k, h: p.h * k, x0: 0.0, y0: 0.0, margins },
        n: o["n"].as_f64(),
        margins,
        offset: o.get("offset").filter(|v| v.is_object()).map(|v| (v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())),
    }
}
fn sheets(v: Vec<cc_io_cad::plot::Sheet>) -> Value {
    Value::Array(
        v.iter()
            .map(|s| {
                json!({"w": s.w, "h": s.h, "name": s.name,
                    "views": s.views.iter().map(|v| json!({"clip": v.clip.as_ref().map(|c| c.iter().map(|p| json!({"x": p.x, "y": p.y})).collect::<Vec<_>>()), "m": v.m, "n": v.entities.len()})).collect::<Vec<_>>(),
                    "scale": s.scale.as_ref().map(|c| json!({"s": c.s, "n": c.n, "label": c.label, "fits": c.fits}))})
            })
            .collect(),
    )
}

#[test]
fn plot_windows_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/plot_windows_oracle.json")).unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() > 60);
    let doc = doc_of(&all, &all["ents"], None);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("#{n} {name} {}", c.get("k").unwrap_or(&Value::Null));
        let got = match name {
            "framesOnLayer" => {
                let f = if let Some(e) = c.get("ents") {
                    frames_on_layer(&doc_of(&all, e, None), c["layer"].as_str().unwrap())
                } else {
                    frames_on_layer(&doc, c["layer"].as_str().unwrap())
                };
                json!({"windows": bl(&f.windows), "turned": f.turned, "other": f.other})
            }
            "framesOfBlock" => {
                let f = frames_of_block(&doc, c["block"].as_str().unwrap());
                json!({"windows": bl(&f.windows), "empty": f.empty})
            }
            "frameSources" => {
                let (l, b) = frame_sources(&doc);
                json!({"layers": l, "blocks": b})
            }
            "orderWindows" => {
                let list: Vec<Bounds> = c["list"].as_array().unwrap().iter().map(bounds).collect();
                let how = if c["how"] == "picked" || c["how"] == "other" { Order::Picked } else { Order::Rows };
                bl(&order_windows(&list, how))
            }
            "windowSheets" => {
                let wins: Vec<Bounds> = c["wins"].as_array().unwrap().iter().map(bounds).collect();
                let d = if c["named"] == true { doc_of(&all, &all["ents"], Some("My Plan")) } else { doc_of(&all, &all["ents"], None) };
                sheets(window_sheets(&d, &wins, &options(&c["opts"])))
            }
            "consts" => json!({"MAX_WINDOWS": MAX_WINDOWS, "EDGE_MM": EDGE_MM}),
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
