//! `cc_m3d_tools::four_views` (niceLength, planViews with its fitCorner, shadeView) against four-views.js (0.16.0).
//! Expected values are the Node output (`node o_fv.mjs`: 21 lengths × 3 unit settings, 7 boxes × 6 option sets, 8 synthetic
//! depth/normal pictures shaded; the shaded bytes are compared exactly). Numbers 1e-9 relative.

use cc_m3d_tools::camera::Box3;
use cc_m3d_tools::four_views::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/four_views_oracle.json");

fn nf(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => match s.as_str() {
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            other => other.parse().unwrap_or(f64::NAN),
        },
        _ => f64::NAN,
    }
}
fn same(got: &Value, want: &Value, path: &str) {
    match (got, want) {
        (Value::Number(_), Value::Number(_)) => {
            let (a, b) = (nf(got), nf(want));
            assert!(a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{path}: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            for (k, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{path}[{k}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let mut ka: Vec<_> = a.keys().collect();
            let mut kb: Vec<_> = b.keys().collect();
            ka.sort();
            kb.sort();
            assert_eq!(ka, kb, "{path}: keys");
            for (k, x) in a {
                same(x, &b[k], &format!("{path}.{k}"));
            }
        }
        // the camera's JSON writes non-finite numbers as "$NaN", "$Inf"; the oracle as "NaN", "Infinity"
        (Value::String(a), Value::String(b)) if a.starts_with('$') => {
            let canon = |s: &str| {
                match s {
                    "$NaN" => "NaN",
                    "$Inf" => "Infinity",
                    "$-Inf" => "-Infinity",
                    o => o,
                }
                .to_string()
            };
            assert_eq!(&canon(a), b, "{path}");
        }
        // serde_json writes a non-finite f64 as null
        (Value::Null, Value::String(b)) if matches!(b.as_str(), "NaN" | "Infinity" | "-Infinity") => {}
        _ => assert_eq!(got, want, "{path}"),
    }
}
fn p3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    [nf(&a[0]), nf(&a[1]), nf(&a[2])]
}
fn opt(v: Option<[f64; 2]>) -> Value {
    v.map_or(Value::Null, |x| json!(x))
}

#[test]
fn nice_lengths() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["nice"].as_array().unwrap() {
        let imp = c[1].as_bool().unwrap_or(false);
        let got = nice_length(nf(&c[0]), imp);
        let want = nf(&c[2]);
        assert!(got == want || (got - want).abs() <= 1e-12 * want.abs(), "niceLength({}, {imp}): {got} vs {want}", c[0]);
    }
}

#[test]
fn plans_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["plans"].as_array().unwrap() {
        let bb = Box3 { min: p3(&c["bb"]["min"]), max: p3(&c["bb"]["max"]) };
        let mut po = PlanOpts::default();
        let g = &c["o"];
        if let Some(x) = g["width"].as_f64() {
            po.width = x;
        }
        if let Some(x) = g["height"].as_f64() {
            po.height = x;
        }
        if let Some(x) = g["corner"].as_str() {
            po.corner = x.to_string();
        }
        if let Some(x) = g["persp"].as_bool() {
            po.persp = x;
        }
        if let Some(x) = g["names"].as_bool() {
            po.names = x;
        }
        if let Some(x) = g["scaleBar"].as_bool() {
            po.scale_bar = x;
        }
        let p = plan_views(&bb, &po);
        let r = |x: &Rect| json!({"x": x.x, "y": x.y, "w": x.w, "h": x.h});
        let cells: Vec<Value> = p.cells.iter().map(|c| json!({
            "id": c.id, "x": c.x, "y": c.y, "w": c.w, "h": c.h, "box": r(&c.box_), "flat": c.flat, "ext": opt(c.ext), "label": c.label.map_or(Value::Null, |l| json!({"x": l[0], "y": l[1]})),
            "bar": c.bar.map_or(Value::Null, |b| json!({"x": b.x, "y": b.y, "want": b.want, "scale": b.scale})),
            "cam": c.cam, "near": c.near, "far": c.far, "pxPerM": c.px_per_m,
        })).collect();
        let got = json!({"width": p.width, "height": p.height, "cells": cells, "scale": p.scale, "gap": p.gap, "margin": p.margin, "radius": p.radius, "centre": p.centre, "labelH": p.label_h, "barH": p.bar_h});
        same(&got, &c["r"], &format!("planViews {} {}", c["bb"], g));
    }
}

#[test]
fn shaded_pictures_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["shades"].as_array().unwrap() {
        let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
        let kind = c["kind"].as_str().unwrap();
        // the same synthetic picture as the JS side builds
        let (mut packed, mut color) = (vec![0u8; w * h * 4], vec![0u8; w * h * 4]);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let (mut v, mut nx, mut ny) = (65535i64, 0.0f64, 0.0f64);
                let (xf, yf, wf, hf) = (x as f64, y as f64, w as f64, h as f64);
                match kind {
                    "sphere" => {
                        let (dx, dy) = (xf - wf / 2.0, yf - hf / 2.0);
                        let r = wf.min(hf) * 0.38;
                        let d2 = dx * dx + dy * dy;
                        if d2 < r * r {
                            let zz = (r * r - d2).sqrt();
                            v = cc_m3d::js::round((1.0 - zz / r) * 0.6 * 65534.0) as i64 + 6000;
                            nx = dx / r;
                            ny = -dy / r;
                        }
                    }
                    "steps" => {
                        if x > 4 && x < w - 4 && y > 4 && y < h - 4 {
                            let front = xf > wf / 2.0 && yf > hf / 3.0;
                            v = if front { 12000 } else { 30000 };
                            if !front && yf > hf / 2.0 {
                                v = 30000 + ((xf - 4.0) * 150.0) as i64;
                                nx = 0.5;
                                ny = 0.3;
                            }
                        }
                    }
                    _ => {
                        if x > 3 && x < w - 3 && y > 3 && y < h - 3 {
                            v = 20000 + ((xf - wf / 2.0).abs() * 80.0) as i64;
                            nx = if xf < wf / 2.0 { -0.6 } else { 0.6 };
                        }
                    }
                }
                packed[i] = (v >> 8) as u8;
                packed[i + 1] = (v & 255) as u8;
                packed[i + 2] = cc_m3d::js::round((0.5 + nx / 2.0) * 255.0) as u8;
                packed[i + 3] = cc_m3d::js::round((0.5 + ny / 2.0) * 255.0) as u8;
                color[i] = ((x * 7 + y * 3) & 255) as u8;
                color[i + 1] = ((x * 2 + 90) & 255) as u8;
                color[i + 2] = ((y * 5 + 40) & 255) as u8;
                color[i + 3] = 255;
            }
        }
        let mut s = ShadeIn::new(&color, &packed, w, h);
        s.zmin = 1.0;
        s.range = 10.0;
        let g = &c["o"];
        s.px_per_m = nf(&g["pxPerM"]);
        s.radius = nf(&g["radius"]);
        if let Some(x) = g["persp"].as_bool() {
            s.persp = x;
        }
        if let Some(x) = g["midZ"].as_f64() {
            s.mid_z = x;
        }
        if let Some(x) = g["line"].as_f64() {
            s.line = x;
        }
        if let Some(x) = g["strength"].as_f64() {
            s.strength = x;
        }
        if let Some(a) = g["ink"].as_array() {
            s.ink = [nf(&a[0]), nf(&a[1]), nf(&a[2])];
        }
        let got = shade_view(&s);
        assert_eq!(got.covered as f64, nf(&c["covered"]), "{kind} {g}: covered");
        let want: Vec<u8> = c["rgba"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        let bad = got.rgba.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(bad, 0, "{kind} {g}: {bad} bytes differ of {}", want.len());
        assert_eq!(got.rgba.len(), want.len());
    }
}
