//! io/sheet-pdf.js `sheetsPdf` against the JavaScript's own results (byte count, FNV-1a of the file, the missing-glyph count,
//! the first 700 and last 500 bytes as text), with the repo's Inter-Regular font.
//!
//! The oracle: `tests/data/sheet_pdf_oracle.json`, written by `node gen-pdf.mjs` (imports `modelcraft-0.16.0/app/io/sheet-pdf.js`
//! and `report/pdf-font.js`): 4 page sets (every path, text and image kind, dashes, round caps, three opacities, clips that
//! repeat and change, anchors, an angle, a fitted width, text the font lacks, a combining mark, empty text, NaN numbers; an empty
//! list of pages; an empty page; pages of other sizes) × with and without a deflate (a byte reversal stands in on both sides)
//! × two titles (one with a character past the BMP, which the title drops).

use cc_io_m3d::pdf_font::read_ttf;
use cc_io_m3d::sheet_export::{Cmd, Item, Page};
use cc_io_m3d::sheet_pdf::{PdfImage, sheets_pdf};
use serde_json::Value;

const ORACLE: &str = include_str!("data/sheet_pdf_oracle.json");
const FONT: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}
fn clip(v: &Value) -> Option<[f64; 4]> {
    v.as_array().map(|a| [n(&a[0]), n(&a[1]), n(&a[2]), n(&a[3])])
}
fn item(i: &Value) -> Item {
    let layer = i["layer"].as_str().unwrap_or("").to_string();
    match i["kind"].as_str().expect("kind") {
        "path" => Item::Path {
            cmds: i["cmds"]
                .as_array()
                .expect("cmds")
                .iter()
                .map(|c| match c[0].as_str().expect("op") {
                    "M" => Cmd::M(n(&c[1]), n(&c[2])),
                    "L" => Cmd::L(n(&c[1]), n(&c[2])),
                    "C" => Cmd::C([n(&c[1]), n(&c[2]), n(&c[3]), n(&c[4]), n(&c[5]), n(&c[6])]),
                    _ => Cmd::Z,
                })
                .collect(),
            circle: None,
            fill: opt_str(&i["fill"]),
            stroke: opt_str(&i["stroke"]),
            width: n(&i["width"]),
            dash: i["dash"].as_array().map(|a| a.iter().map(n).collect()),
            cap: i["cap"].as_str().unwrap_or("").to_string(),
            opacity: n(&i["opacity"]),
            layer,
            clip: clip(&i["clip"]),
        },
        "text" => Item::Text {
            x: n(&i["x"]),
            y: n(&i["y"]),
            size: n(&i["size"]),
            anchor: i["anchor"].as_str().unwrap_or("").to_string(),
            angle: n(&i["angle"]),
            fit: i["fit"].as_f64(),
            text: i["text"].as_str().unwrap_or("").to_string(),
            fill: i["fill"].as_str().unwrap_or("").to_string(),
            layer,
            clip: clip(&i["clip"]),
        },
        _ => Item::Image {
            x: n(&i["x"]),
            y: n(&i["y"]),
            w: n(&i["w"]),
            h: n(&i["h"]),
            href: i["href"].as_str().unwrap_or("").to_string(),
            layer,
            clip: clip(&i["clip"]),
        },
    }
}
fn latin1(b: &[u8]) -> String {
    b.iter().map(|&x| char::from(x)).collect()
}
fn fnv(b: &[u8]) -> u64 {
    let mut h = 2_166_136_261u32;
    for &x in b {
        h ^= u32::from(x);
        h = h.wrapping_mul(16_777_619);
    }
    u64::from(h)
}

#[test]
fn sheets_pdf_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let font = read_ttf(FONT).expect("font");
    let rev = |b: &[u8]| -> Vec<u8> { b.iter().rev().copied().collect() };
    for c in o["cases"].as_array().expect("cases") {
        let label = format!("{} deflate={} title={:?}", c["set"], c["deflate"], c["title"]);
        let pages: Vec<Page> = c["pages"]
            .as_array()
            .expect("pages")
            .iter()
            .map(|p| Page { w: n(&p["w"]), h: n(&p["h"]), items: p["items"].as_array().expect("items").iter().map(item).collect() })
            .collect();
        let mut image = |href: &str| match href {
            "a.png" => Some(PdfImage { w: 2.0, h: 1.0, rgb: vec![255, 0, 0, 0, 0, 255] }),
            "b.png" => Some(PdfImage { w: 1.0, h: 1.0, rgb: vec![9, 8, 7] }),
            _ => None,
        };
        let deflate: Option<cc_io_m3d::pdf_font::Pack<'_>> = if c["deflate"].as_bool().expect("deflate") { Some(&rev) } else { None };
        let r = sheets_pdf(&pages, &font, &mut image, deflate, c["title"].as_str().expect("title")).expect(&label);
        let want = &c["r"]["ok"];
        assert_eq!(r.bytes.len() as u64, want["len"].as_u64().expect("len"), "{label}: length");
        assert_eq!(r.missing as u64, want["missing"].as_u64().expect("missing"), "{label}: missing");
        assert_eq!(latin1(&r.bytes[..700.min(r.bytes.len())]), want["head"].as_str().expect("head"), "{label}: head");
        assert_eq!(latin1(&r.bytes[r.bytes.len() - 500..]), want["tail"].as_str().expect("tail"), "{label}: tail");
        assert_eq!(fnv(&r.bytes), want["fnv"].as_u64().expect("fnv"), "{label}: hash");
    }
}
