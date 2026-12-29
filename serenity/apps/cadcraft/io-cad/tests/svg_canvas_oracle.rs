//! cvt2d/svg.js (0.17.0): `Canvas` poly, polys, circle, arc, path, rawPath, text and toSvg against the JS, on ordinary and hostile
//! arguments. `tests/data/svg_canvas_oracle.mjs` ran the same calls under node (`tests/data/svg_canvas_oracle.json`); the SVG text, the
//! item count and `empty` must be identical.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_io_cad::cvt_svg::{Attrs, Canvas, TextOpts};
use serde_json::Value;

const DATA: &str = include_str!("data/svg_canvas_oracle.json");

fn at(stroke: Option<&str>, fill: Option<&str>, rule: Option<&str>) -> Attrs {
    Attrs { stroke: stroke.map(String::from), fill: fill.map(String::from), rule: rule.map(String::from) }
}
fn plain() -> Attrs {
    Attrs::default()
}
const NAN: f64 = f64::NAN;

fn build(name: &str) -> Canvas {
    let mm = match name {
        "empty" | "polys" | "arc" | "text" | "layers" | "bounds small" => 1.0,
        "poly" => 0.025,
        "circle" => 2.0,
        "path" => 0.5,
        "rawPath" => 0.3528,
        "bounds big" => 7.5,
        "rounding" => 0.1,
        other => panic!("{other}"),
    };
    let mut c = Canvas::new(mm);
    match name {
        "poly" => {
            c.poly("Pen 1", &[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]], true, &at(Some("#000000"), Some("#ff0000"), None));
            c.poly("Pen 1", &[[1.0, 1.0], [2.123456789, -3.5]], false, &plain());
            c.poly("Pen 2", &[[0.0, 0.0]], false, &plain());
            c.poly("Pen 2", &[[0.0, 0.0], [NAN, 1.0]], false, &plain());
            c.poly("P", &[], false, &plain());
            c.poly("Pen 3", &[[0.0, 0.0], [5.0, 5.0]], false, &at(None, None, None));
            c.poly("Pen 3", &[[0.0, 0.0], [5.0, 5.0]], false, &at(Some(""), Some(""), None));
        }
        "polys" => {
            c.polys(
                "F",
                &[vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], vec![[2.0, 2.0], [3.0, 2.0], [3.0, 3.0]], vec![[1.0, 1.0]]],
                true,
                &at(Some("#000000"), Some("#00ff00"), None),
            );
            c.polys("F", &[vec![[0.0, 0.0], [10.0, 0.0]]], false, &at(None, Some("#000"), None));
            c.polys("F", &[], true, &plain());
            c.polys("F", &[vec![[0.0, 0.0], [1.0, 1.0]]], true, &at(Some("#000000"), Some("#111"), Some("nonzero")));
        }
        "circle" => {
            c.circle("C", 1.0, 2.0, 3.0, &plain());
            c.circle("C", 1.0, 2.0, 0.0, &plain());
            c.circle("C", 1.0, 2.0, -1.0, &plain());
            c.circle("C", NAN, 2.0, 1.0, &plain());
            c.circle("C", 0.0, 0.0, 1.23456789, &at(None, Some("#abc"), None));
        }
        "arc" => {
            let p = plain();
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 90.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 90.0, false, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 90.0, 0.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 360.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 10.0, 10.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 200.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 90.0, true, Some(-120.0), &p);
            c.arc("A", 0.0, 0.0, 10.0, 0.0, 90.0, true, Some(400.0), &p);
            c.arc("A", 0.0, 0.0, 10.0, 45.0, 45.0, true, Some(1e-12), &p);
            c.arc("A", 0.0, 0.0, 0.0, 0.0, 90.0, true, None, &p);
            c.arc("A", 0.0, 0.0, 5.0, NAN, 90.0, true, None, &p);
            c.arc("A", 3.0, 4.0, 5.0, -30.0, 725.0, false, None, &at(Some("#123"), None, None));
        }
        "path" => {
            let p = plain();
            for d in [
                "M 0 0 L 10 0 L 10 10 Z",
                "M0 0C1 2 3 4 5 6L7 8",
                "m 0 0 l 1 1 c 1 1 2 2 3 3 z",
                "M 1e2 -2.5e-1 3.5 4E1",
                "M 1 2 3 4 5 6",
                "M 1",
                "M 1 2 C 1 2 3",
                "",
                "Z",
                "1 2 3",
                "M -.5 .5 L .5. 5",
                "M 1-2 L 3-4",
                "M 1 2 X 3 4 L 5 6",
                "M 12abc 34",
                "M 1.5.5 2",
                "M 1e 2 3",
            ] {
                c.path("P", d, &p);
            }
            c.path("P", "M 1e- 2 3 4", &at(Some("#000000"), Some("#fff"), None));
        }
        "rawPath" => {
            c.raw_path("R", "M0 0L10 -5C1 2 3 4 5 6Z", &at(None, Some("#000"), Some("nonzero")));
            for d in ["M1e21 2L3 4", "MNaN NaN", "M-0.5 .25 L 1e-7 2", "", "M 1"] {
                c.raw_path("R", d, &plain());
            }
        }
        "text" => {
            let o = |h: f64, rot: f64, width: f64, fill: &str| TextOpts { h, rot, width, fill: fill.into() };
            c.text("T", 1.0, 2.0, "hello", &o(2.0, 0.0, 10.0, "#000000"));
            c.text("T", 1.0, 2.0, "a<b>&\"c", &o(1.0, 30.0, 5.0, "#f00"));
            c.text("T", 1.0, 2.0, "", &o(1.0, 0.0, 0.0, "#000000"));
            c.text("T", 1.0, 2.0, "x", &o(0.0, 0.0, 0.0, "#000000"));
            c.text("T", 1.0, NAN, "x", &TextOpts::default());
            c.text("T", 0.0, 0.0, "rot", &o(1.0, -45.5, 0.0, "#000000"));
            c.text("T", 0.0, 0.0, "5", &TextOpts::default());
        }
        "layers" => {
            for l in ["Layer one!", "a b<c>&\"d\"", "", "ok_name.1:x-y"] {
                c.poly(l, &[[0.0, 0.0], [1.0, 1.0]], false, &plain());
            }
            c.poly("Layer one!", &[[2.0, 2.0], [3.0, 3.0]], false, &plain());
            c.poly("  ", &[[0.0, 0.0], [1.0, 1.0]], false, &plain());
        }
        "bounds small" => c.poly("S", &[[5.0, 5.0], [5.0, 5.0001]], false, &plain()),
        "bounds big" => {
            c.poly("S", &[[-1e6, 3e5], [2e6, -1e6]], false, &plain());
            c.circle("S", 0.0, 0.0, 5.0, &plain());
        }
        "rounding" => c.poly("S", &[[0.123455, 0.000005], [1.000005, 2.5e-6], [-0.000004, 99999.999996]], false, &plain()),
        _ => {}
    }
    c
}

#[test]
fn canvas_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert_eq!(cases.len(), 12);
    let mut bad = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        let cv = build(name);
        if c["svg"].as_str() != Some(cv.to_svg().as_str()) {
            bad.push(format!("{name}:\n got  {}\n want {}", cv.to_svg(), c["svg"]));
        }
        if c["count"].as_u64() != Some(cv.count as u64) || c["empty"].as_bool() != Some(cv.empty()) {
            bad.push(format!("{name}: count {} empty {} vs {} {}", cv.count, cv.empty(), c["count"], c["empty"]));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
