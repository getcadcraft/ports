//! stdlib.js, the parts list: `partsList(doc)`, `partsCsv(rows)` and `partsTable(rows, at, h)` of the Standard tab (CadCraft 0.17.0).
//!
//! Every block reference that carries `CC-PART-*` attributes (library parts and steel sections) is one line of the list; equal
//! parts are grouped, their quantities added and their item numbers gathered.
//!
//! Not here: the section and part cards (`standardCards`, `cardItem`, `cardDefaults`, `placeMember`, `memberPolys`) read the
//! shared shape tables (`shapes/sections.js`, `parts.js`, `items.js`), which live in other apps' crates that `cc-engine` does not
//! depend on.
//!
//! Spec gap: JavaScript's `localeCompare` (the browser's collation) is `compare::locale_compare_numeric` here, a rough copy.

#![allow(clippy::arithmetic_side_effects)]

use crate::compare::locale_compare_numeric;
use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo, Text};
use cc_cad::js;
use cc_geom::P2;
use cc_io_cad::jsv::parse_float;
use serde_json::Value;

/// `PART_TAGS`: the attributes every standard item carries.
pub const TAG_TYPE: &str = "CC-PART-TYPE";
pub const TAG_STD: &str = "CC-PART-STD";
pub const TAG_SIZE: &str = "CC-PART-SIZE";
pub const TAG_LENGTH: &str = "CC-PART-LENGTH";
pub const TAG_MATERIAL: &str = "CC-PART-MATERIAL";

/// One line of the parts list.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    pub numbers: Vec<String>,
    pub qty: f64,
    pub type_: String,
    pub std: String,
    pub size: String,
    pub length: String,
    pub material: String,
    pub mass_each: Option<f64>,
}

/// `a[tag] || ''` of a block reference's attributes.
fn text_of(a: Option<&serde_json::Map<String, Value>>, tag: &str) -> String {
    match a.and_then(|a| a.get(tag)) {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => String::new(),
    }
}
fn num_of(a: Option<&serde_json::Map<String, Value>>, tag: &str) -> f64 {
    match a.and_then(|a| a.get(tag)) {
        Some(v) => parse_float(&js::to_js_string(v)),
        None => f64::NAN,
    }
}

/// `partsList(doc)`: every placed part and section, grouped (references in the model and on sheets).
pub fn parts_list(doc: &Doc) -> Vec<PartRow> {
    let mut rows: Vec<PartRow> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for e in doc.every_entity() {
        let Geo::Insert(i) = &e.geo else { continue };
        let a = i.attrs.as_ref();
        if text_of(a, TAG_TYPE).is_empty() && text_of(a, TAG_SIZE).is_empty() {
            continue;
        }
        let (type_, std, size, length, material) =
            (text_of(a, TAG_TYPE), text_of(a, TAG_STD), text_of(a, TAG_SIZE), text_of(a, TAG_LENGTH), text_of(a, TAG_MATERIAL));
        let key = [type_.as_str(), &std, &size, &length, &material].join("\u{1}");
        let at = match keys.iter().position(|k| *k == key) {
            Some(p) => p,
            None => {
                let w = num_of(a, "CC-WEIGHT-KG");
                keys.push(key);
                rows.push(PartRow {
                    numbers: Vec::new(),
                    qty: 0.0,
                    type_,
                    std,
                    size,
                    length,
                    material,
                    mass_each: if w > 0.0 { Some(w) } else { None },
                });
                rows.len() - 1
            }
        };
        let q = num_of(a, "CC-QTY");
        let n = match a.and_then(|a| a.get("CC-ITEM")) {
            Some(Value::Null) | None => String::new(),
            Some(v) => js::trim(&js::to_js_string(v)).to_string(),
        };
        if let Some(r) = rows.get_mut(at) {
            r.qty += if q > 0.0 { q } else { 1.0 };
            if !n.is_empty() && !r.numbers.contains(&n) {
                r.numbers.push(n);
            }
        }
    }
    for r in &mut rows {
        r.numbers.sort_by(|x, y| locale_compare_numeric(x, y));
    }
    rows.sort_by(|x, y| {
        let nx = x.numbers.first().map_or("~", String::as_str);
        let ny = y.numbers.first().map_or("~", String::as_str);
        locale_compare_numeric(nx, ny)
            .then_with(|| locale_compare_numeric(&x.type_, &y.type_))
            .then_with(|| locale_compare_numeric(&x.size, &y.size))
    });
    rows
}

const COLS: [&str; 8] = ["item", "qty", "part", "standard", "size", "length", "material", "mass"];

fn cells_of(r: &PartRow) -> Vec<String> {
    vec![
        r.numbers.join(", "),
        js::num_to_string(r.qty),
        r.type_.clone(),
        r.std.clone(),
        r.size.clone(),
        r.length.clone(),
        r.material.clone(),
        match r.mass_each {
            Some(m) if m != 0.0 => js::num_to_string(js::round(m * r.qty * 100.0) / 100.0),
            _ => String::new(),
        },
    ]
}

/// `csvCell(v)`: one RFC 4180 cell; a cell starting with `= + - @` tab or CR gets a leading `'`.
fn csv_cell(v: &str) -> String {
    let mut s = v.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// `partsCsv(rows)`: CSV (BOM + CRLF). `tv` gives the catalog's words (`std.parts.col.*`).
pub fn parts_csv(rows: &[PartRow], tv: &dyn Fn(&str) -> String) -> String {
    let mut out: Vec<Vec<String>> = vec![COLS.iter().map(|k| tv(&format!("std.parts.col.{k}"))).collect()];
    out.extend(rows.iter().map(cells_of));
    format!(
        "\u{feff}{}\r\n",
        out.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n")
    )
}

/// `partsTable(rows, at, h)`: the list as a drawn table: lines and text in drawing units, growing down and right from `at`.
pub fn parts_table(rows: &[PartRow], at: P2, h: f64, tv: &dyn Fn(&str) -> String) -> Vec<Entity> {
    let mut data: Vec<Vec<String>> = vec![COLS.iter().map(|k| tv(&format!("std.parts.col.{k}"))).collect()];
    data.extend(rows.iter().map(cells_of));
    let widths: Vec<f64> = (0..COLS.len())
        .map(|j| js::max_of(data.iter().map(|r| r.get(j).map_or(0, |s| s.encode_utf16().count()) as f64)) * 0.62 * h + 1.2 * h)
        .collect();
    let rh = 2.0 * h;
    let w: f64 = widths.iter().sum();
    let big_h = rh * data.len() as f64;
    let mut ents: Vec<Entity> = Vec::new();
    let mut line = |x1: f64, y1: f64, x2: f64, y2: f64| ents.push(Entity::new(Geo::Line(cc_cad::entity::Line { x1, y1, x2, y2 })));
    for i in 0..=data.len() {
        let y = at.y - i as f64 * rh;
        line(at.x, y, at.x + w, y);
    }
    let mut x = at.x;
    for j in 0..=COLS.len() {
        line(x, at.y, x, at.y - big_h);
        if let Some(wj) = widths.get(j) {
            x += wj;
        }
    }
    for (i, r) in data.iter().enumerate() {
        let mut cx = at.x;
        for (j, s) in r.iter().enumerate() {
            if !s.is_empty() {
                ents.push(Entity::new(Geo::Text(Text {
                    x: cx + 0.6 * h,
                    y: at.y - (i + 1) as f64 * rh + 0.6 * h,
                    h,
                    s: s.clone(),
                    rot: Some(0.0),
                    ha: Some("left".into()),
                    va: Some("baseline".into()),
                    wf: Some(1.0),
                    ww: None,
                    ls: None,
                })));
            }
            cx += widths.get(j).copied().unwrap_or(0.0);
        }
    }
    ents
}
