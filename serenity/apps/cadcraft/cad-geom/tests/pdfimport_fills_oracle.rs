//! pdfimport_fills.rs (pdfimport-fills.js) and hatch_tiles_pdf.rs (hatch.js tileLines; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/pdfimport_fills_oracle.json` was made by `CC_APP=<0.17.0 app folder> node pdfimport_fills_oracle.mjs >
//! pdfimport_fills_oracle.json` (651 shadings x maps x loops, 441 tiling cells, fewStops, gridEdges, linesOver, nine tiles, gcd, egcd).
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::type_complexity)]

use cc_cad_geom::hatch_tiles_pdf::*;
use cc_cad_geom::pdf_vector::{CellMarks, CellOut, Pattern, Shading};
use cc_cad_geom::pdfimport_fills::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/pdfimport_fills_oracle.json");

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
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        v => v.as_f64().unwrap(),
    }
}
fn fs(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn mat(v: &Value) -> [f64; 6] {
    let a = fs(v);
    [a[0], a[1], a[2], a[3], a[4], a[5]]
}
fn loops_of(v: &Value) -> Vec<Vec<f64>> {
    v.as_array().unwrap().iter().map(fs).collect()
}
fn stops_of(v: &Value) -> Vec<(f64, String)> {
    v.as_array().unwrap().iter().map(|s| (f(&s[0]), s[1].as_str().unwrap().to_string())).collect()
}
fn grad_json(r: Option<Option<(String, Vec<(i64, String)>)>>) -> Value {
    match r {
        None => Value::Null,
        Some(None) => json!({}),
        Some(Some((color, rows))) => {
            json!({ "solid": true, "color": color, "xd": { "CADCRAFT_GRAD": rows.iter().map(|(c, s)| json!([c, s])).collect::<Vec<_>>() } })
        }
    }
}
fn fam_json(x: &Family) -> Value {
    json!({ "angle": x.angle, "x": x.x, "y": x.y, "dx": x.dx, "dy": x.dy, "dashes": x.dashes })
}

#[test]
fn shadings() {
    let o = oracle();
    let loopsets = o["loopsets"].as_array().unwrap();
    let (mut some, mut empty) = (0, 0);
    for w in o["shading"].as_array().unwrap() {
        let name = format!("{} map {} loops {}", w["name"], w["m"], w["li"]);
        let sh = if w["s"].is_null() {
            None
        } else {
            let s = &w["s"];
            Some(Shading {
                kind: if s["kind"] == "radial" { "radial" } else { "axial" },
                p0: [f(&s["p0"][0]), f(&s["p0"][1])],
                p1: [f(&s["p1"][0]), f(&s["p1"][1])],
                r0: f(&s["r0"]),
                r1: f(&s["r1"]),
                stops: stops_of(&s["stops"]),
            })
        };
        let loops = loops_of(&loopsets[w["li"].as_u64().unwrap() as usize]);
        let got = grad_json(hatch_from_shading(sh.as_ref(), &mat(&w["m"]), &loops));
        if w["r"].get("threw").is_some() {
            assert!(got.is_null(), "{name}: JS throws, Rust gave {got}");
            continue;
        }
        match &got {
            Value::Null => {}
            Value::Object(m) if m.is_empty() => empty += 1,
            _ => some += 1,
        }
        same(&got, &w["r"], &name);
    }
    assert!(some > 100 && empty > 10);
}

#[test]
fn few_stops_and_grid() {
    let o = oracle();
    for w in o["few"].as_array().unwrap() {
        let s = stops_of(&w["s"]);
        if w["r"].get("threw").is_some() {
            continue;
        }
        let got: Vec<Value> = few_stops(&s).iter().map(|(t, c)| json!([t, c])).collect();
        same(&Value::Array(got), &w["r"], &format!("few {}", w["n"]));
    }
    for w in o["grid"].as_array().unwrap() {
        let segs: Vec<[f64; 4]> = w["segs"].as_array().unwrap().iter().map(|s| [f(&s[0]), f(&s[1]), f(&s[2]), f(&s[3])]).collect();
        let b = fs(&w["box"]);
        let got = grid_edges(&segs, &[b[0], b[1], b[2], b[3]], f(&w["xs"]), f(&w["ys"]), w["flip"].as_bool().unwrap());
        same(&json!(got), &w["r"], &format!("grid {} {}", w["name"], w["flip"]));
    }
    for w in o["lines"].as_array().unwrap() {
        let fams: Vec<Family> = w["f"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| Family { angle: 0.0, x: 0.0, y: 0.0, dx: 0.0, dy: f(&x["dy"]), dashes: vec![] })
            .collect();
        same(&json!(lines_over(&fams, f(&w["d"]))), &w["r"], "linesOver");
    }
}

fn pattern_of(p: &Value) -> Option<Pattern> {
    let c = p.get("cell").filter(|c| c.is_object())?;
    let marks = match c["marks"].as_str().unwrap() {
        "dots" => "dots",
        "picture" => "picture",
        "curves" => "curves",
        _ => "lines",
    };
    let b = fs(&c["box"]);
    let at = c.get("at").and_then(Value::as_array).map(|a| a.iter().map(|q| [f(&q[0]), f(&q[1])]).collect());
    let segs = c.get("segs").and_then(Value::as_array).map(|a| a.iter().map(|s| [f(&s[0]), f(&s[1]), f(&s[2]), f(&s[3])]).collect());
    Some(Pattern {
        cell: Some(CellOut {
            marks: CellMarks { marks, bx: [b[0], b[1], b[2], b[3]], at, segs, color: None },
            m: mat(&c["m"]),
            xs: f(&c["xs"]),
            ys: f(&c["ys"]),
        }),
        ..Pattern::default()
    })
}

#[test]
fn cells() {
    let o = oracle();
    let loopsets = o["loopsets"].as_array().unwrap();
    let (mut dots, mut custom) = (0, 0);
    for w in o["cell"].as_array().unwrap() {
        let name = format!("{} map {} loops {} n {}", w["name"], w["m"], w["li"], w["n"]);
        let pat = if w["p"].is_null() { None } else { pattern_of(&w["p"]).or(Some(Pattern::default())) };
        let loops = loops_of(&loopsets[w["li"].as_u64().unwrap() as usize]);
        let n = w["n"].as_f64().unwrap_or(1.0);
        let got = match hatch_from_cell(pat.as_ref(), &mat(&w["m"]), &loops, n) {
            None => Value::Null,
            Some(CellHatch::Dots { pscale, ox, oy }) => {
                dots += 1;
                json!({ "kind": "dots", "fields": { "solid": false, "pattern": "DOTS", "pscale": pscale, "pangle": 0, "piso": true, "ox": ox, "oy": oy } })
            }
            Some(CellHatch::Custom { pattern, patlines }) => {
                custom += 1;
                json!({ "kind": "custom", "fields": { "solid": false, "pattern": pattern, "pscale": 1, "pangle": 0, "patlines": patlines.iter().map(fam_json).collect::<Vec<_>>() } })
            }
        };
        if w["r"].get("threw").is_some() {
            continue;
        }
        same(&got, &w["r"], &name);
    }
    assert!(dots > 10 && custom > 40);
}

#[test]
fn tiles_and_lattice_helpers() {
    let o = oracle();
    for w in o["tiles"].as_array().unwrap() {
        let t = &w["t"];
        let polys = t
            .get("polys")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |a| a.iter().map(|p| p.as_array().unwrap().iter().map(|q| [f(&q[0]), f(&q[1])]).collect()).collect());
        let strokes = t
            .get("strokes")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |a| a.iter().map(|s| [f(&s[0]), f(&s[1]), f(&s[2]), f(&s[3])]).collect());
        let (u, v) = (fs(&t["U"]), fs(&t["V"]));
        let tile = Tile { u: [u[0], u[1]], v: [v[0], v[1]], scale: f(&t["scale"]), aspect: t.get("aspect").map_or(1.0, f), polys, strokes };
        let got: Vec<Value> = tile_lines(&tile).iter().map(fam_json).collect();
        same(&Value::Array(got), &w["r"], &format!("tile {t}"));
    }
    for w in o["tileEdges"].as_array().unwrap() {
        let polys: Vec<Vec<[f64; 2]>> =
            w["polys"].as_array().unwrap().iter().map(|p| p.as_array().unwrap().iter().map(|q| [f(&q[0]), f(&q[1])]).collect()).collect();
        let (u, v) = (fs(&w["U"]), fs(&w["V"]));
        same(&json!(tile_edges(&polys, [u[0], u[1]], [v[0], v[1]])), &w["r"], "tileEdges");
    }
    for w in o["gcd"].as_array().unwrap() {
        let (a, b) = (f(&w["a"]), f(&w["b"]));
        same(&json!(gcd(a, b)), &w["r"], "gcd");
        let (g, s, t) = egcd(a, b);
        same(&json!([g, s, t]), &w["e"], &format!("egcd {a} {b}"));
    }
}
