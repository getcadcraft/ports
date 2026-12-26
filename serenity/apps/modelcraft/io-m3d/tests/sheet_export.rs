//! io/sheet-export.js (sheetItems, pickSheets) and sheet-dxf.js (clipLoop) against the JavaScript's own results.
//!
//! The oracle: `tests/data/sheet_export_oracle.json`, written by `node gen-sheet.mjs`: a script that imports
//! `io/sheet-export.js` from `modelcraft-0.16.0/app` (and `io/sheet-dxf.js` with `export { clipLoop }` added, as the file does
//! not export it) and runs them over 14 pages of SVG (shapes, layers, transforms, nested svg with clip and pictures, colour
//! forms, character references, hostile and broken markup, two code points past U+10FFFF that make the JavaScript throw),
//! 24 sheet lists, and 4 loops against 7 boxes.

use cc_io_m3d::sheet_export::{Cmd, Item, clip_loop, pick_sheets, sheet_items};
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/sheet_export_oracle.json");

fn cmd(c: &Cmd) -> Value {
    match c {
        Cmd::M(x, y) => json!(["M", x, y]),
        Cmd::L(x, y) => json!(["L", x, y]),
        Cmd::C(v) => json!(["C", v[0], v[1], v[2], v[3], v[4], v[5]]),
        Cmd::Z => json!(["Z"]),
    }
}
fn item(i: &Item) -> Value {
    match i {
        Item::Path { cmds, circle, fill, stroke, width, dash, cap, opacity, layer, clip } => {
            let mut o = json!({"kind": "path", "cmds": cmds.iter().map(cmd).collect::<Vec<_>>(), "fill": fill, "stroke": stroke, "width": width, "dash": dash, "cap": cap, "opacity": opacity, "layer": layer, "clip": clip});
            if let (Some(c), Some(m)) = (circle, o.as_object_mut()) {
                m.insert("circle".into(), json!({"x": c[0], "y": c[1], "r": c[2]}));
            }
            o
        }
        Item::Text { x, y, size, anchor, angle, fit, text, fill, layer, clip } => {
            json!({"kind": "text", "x": x, "y": y, "size": size, "anchor": anchor, "angle": angle, "fit": fit, "text": text, "fill": fill, "layer": layer, "clip": clip})
        }
        Item::Image { x, y, w, h, href, layer, clip } => {
            json!({"kind": "image", "x": x, "y": y, "w": w, "h": h, "href": href, "layer": layer, "clip": clip})
        }
    }
}

#[test]
fn sheet_items_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().expect("name");
        let r = sheet_items(c["svg"].as_str().expect("svg"));
        if let Some(e) = c["res"].get("err") {
            assert_eq!(r.err().as_deref(), e.as_str(), "{name}");
            continue;
        }
        let p = r.unwrap_or_else(|e| panic!("{name}: {e}"));
        let got = json!({"w": p.w, "h": p.h, "items": p.items.iter().map(item).collect::<Vec<_>>()});
        if let Err(e) = same(&c["res"]["ok"], &got, name) {
            panic!("{e}");
        }
    }
}

#[test]
fn pick_sheets_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["picks"].as_array().expect("picks") {
        let count = c["c"].as_f64().unwrap_or(f64::NAN);
        let got = pick_sheets(c["w"].as_str().expect("w"), count);
        let want: Option<Vec<usize>> = c["res"].as_array().map(|a| a.iter().map(|v| v.as_u64().expect("u") as usize).collect());
        assert_eq!(got, want, "{c}");
    }
}

#[test]
fn clip_loop_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["clips"].as_array().expect("clips") {
        let lp: Vec<[f64; 2]> = o["loops"][c["n"].as_str().expect("n")]
            .as_array()
            .expect("l")
            .iter()
            .map(|p| [p[0].as_f64().expect("x"), p[1].as_f64().expect("y")])
            .collect();
        let bx = c["b"].as_array().map(|b| [0, 1, 2, 3].map(|i| b[i].as_f64().expect("b")));
        let got = json!(clip_loop(&lp, bx));
        if let Err(e) = same(&c["res"]["ok"], &got, &format!("{} {}", c["n"], c["b"])) {
            panic!("{e}");
        }
    }
}
