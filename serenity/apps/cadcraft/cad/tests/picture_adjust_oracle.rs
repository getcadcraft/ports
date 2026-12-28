//! picture_adjust.rs and highlight.rs (picture-adjust.js, highlight.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/picture_adjust_oracle.json` was made by running the references under node: `node pa_oracle.mjs >
//! picture_adjust_oracle.json` (the script calls each exported function on the inputs recorded in the file).

use cc_cad::highlight::*;
use cc_cad::picture_adjust::*;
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

fn obj(v: &Value) -> serde_json::Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}
fn adj_json(a: &Adjust) -> Value {
    json!({"brightness": a.brightness, "contrast": a.contrast, "fade": a.fade, "saturation": a.saturation, "hue": a.hue})
}
fn strokes(s: &[Stroke]) -> Value {
    Value::Array(s.iter().map(|s| json!({"slot": s.slot, "lw": s.lw, "alpha": s.alpha})).collect())
}

#[test]
fn picture_adjust_and_highlight_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/picture_adjust_oracle.json")).unwrap();
    assert!(cases.len() > 200);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let a = || Adjust::of_value(c.get("a"));
        let h = || {
            let v = c.get("h").unwrap();
            let o = obj(v);
            let colors: [String; 5] = core::array::from_fn(|i| o[COLOR_KEYS[i]].as_str().unwrap().to_string());
            Highlight {
                colors,
                width: o["width"].as_f64().unwrap(),
                strength: o["strength"].as_f64().unwrap(),
                soft: o["soft"].as_bool().unwrap(),
            }
        };
        let got: Value = match name {
            "adjustOf" => adj_json(&adjust_of(c["a"].as_object().cloned().as_ref())),
            "isNeutral" => json!(is_neutral(&a())),
            "colourNeutral" => json!(colour_neutral(&a())),
            "adjustKey" => json!(adjust_key(&a())),
            "colourMatrix" => {
                let (m, t) = colour_matrix(&a());
                json!({"A": m, "t": t})
            }
            "colourFn" => {
                let f = colour_fn(&a());
                Value::Array(
                    c["cols"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| json!(f(x[0].as_f64().unwrap(), x[1].as_f64().unwrap(), x[2].as_f64().unwrap())))
                        .collect(),
                )
            }
            "adjustPixels" => {
                let mut d: Vec<u8> = (0..64u32).map(|i| ((i * 37 + 11) % 256) as u8).collect();
                adjust_pixels(&mut d, &a());
                json!(d)
            }
            "checkValue" => json!(check_value(c["k"].as_str().unwrap(), &c["v"])),
            "withAdjust" => Value::Object(with_adjust(&obj(&c["pic"]), &obj(&c["patch"]))),
            "cleanHighlight" => Value::Object(highlight_value(&clean_highlight(Some(&c["s"])))),
            "highlightColors" => {
                let t = &c["th"];
                let vc = ViewColors {
                    select: t["select"].as_str().unwrap_or(""),
                    action: t["action"].as_str().unwrap(),
                    snap: t["snap"].as_str().unwrap(),
                };
                let r = highlight_colors(Some(&h()), &vc);
                json!({"hover": r.hover, "sel": r.sel, "grip": r.grip, "gripHot": r.grip_hot, "gripPick": r.grip_pick})
            }
            "selectionStrokes" => strokes(&selection_strokes(Some(&h()))),
            "haloStrokes" => strokes(&halo_strokes(Some(&h()), c["slot"].as_str().unwrap())),
            "hoverFill" => json!(hover_fill(Some(&h()))),
            "selectionFill" => json!(selection_fill(Some(&h()))),
            "nohigh" => {
                let vc = ViewColors { select: "#1", action: "#2", snap: "#3" };
                let r = highlight_colors(None, &vc);
                json!({"ss": strokes(&selection_strokes(None)), "hs": strokes(&halo_strokes(None, "x")), "hf": hover_fill(None), "sf": selection_fill(None), "hc": {"hover": r.hover, "sel": r.sel, "grip": r.grip, "gripHot": r.grip_hot, "gripPick": r.grip_pick}})
            }
            "gripUnder" => {
                let grips = vec![
                    GripAt { x: 1.0, y: 1.0, key: "a".into() },
                    GripAt { x: 1.4, y: 1.2, key: "b".into() },
                    GripAt { x: 10.0, y: 10.0, key: "c".into() },
                ];
                let cc = &c["c"];
                let r = grip_under(
                    &grips,
                    (cc["x"].as_f64().unwrap(), cc["y"].as_f64().unwrap()),
                    &|x, y| (x * 2.0 + 1.0, -y * 2.0),
                    c["tol"].as_f64().unwrap(),
                );
                r.map_or(Value::Null, |g| json!(g.key))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, want, &format!("#{n} {name}"));
    }
}
