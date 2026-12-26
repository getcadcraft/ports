//! model-info.js (0.7.1 71.13) — what Model info… reads and keeps, the plain-logic half: the file's `info` and `format`
//! keys checked on open, the counts for Statistics, the file version Save writes, and the component list. The new-model
//! template is the page's (`localStorage`). `save_version` knows meshes only: this model has no sheets or filaments.

use std::cmp::Ordering;

use serde_json::{Map, Value};

use crate::file::MESH_FILE_VERSION;
use crate::js::trim;
use crate::model::Model;

pub const INFO_KEYS: [&str; 3] = ["author", "org", "description"];
pub const FRACTIONS: [f64; 7] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];

fn info_limit(k: &str) -> usize {
    match k {
        "description" => 4000,
        _ => 200,
    }
}

/// `x.slice(0, n)` by UTF-16 code units (a cut surrogate pair cannot be held in a Rust string: it becomes U+FFFD).
fn slice_units(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.len() <= n {
        return s.to_string();
    }
    String::from_utf16_lossy(&units[..n])
}

/// `cleanInfo(v)`: a file's `info`, checked: {author?, org?, description?} or None when there is nothing.
pub fn clean_info(v: &Value) -> Option<Value> {
    let obj = v.as_object()?;
    let mut out = Map::new();
    for k in INFO_KEYS {
        let Some(s) = obj.get(k).and_then(Value::as_str) else { continue };
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let s: String = s.chars().filter(|c| !matches!(*c as u32, 0..=8 | 0x0B..=0x1F | 0x7F)).collect();
        let s = slice_units(trim(&s), info_limit(k));
        if !s.is_empty() {
            out.insert(k.to_string(), Value::String(s));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

fn integer(v: Option<&Value>) -> Option<f64> {
    let x = v?.as_f64()?;
    (x.is_finite() && x.fract() == 0.0).then_some(x)
}

/// `cleanFormat(v)`: a file's `format`, checked: {precision?, dimSize?, textHeight?} or None.
pub fn clean_format(v: &Value) -> Option<Value> {
    let obj = v.as_object()?;
    let mut out = Map::new();
    if let Some(p) = integer(obj.get("precision")) {
        if (0.0..=64.0).contains(&p) && (p <= 6.0 || FRACTIONS.contains(&p)) {
            out.insert("precision".into(), obj["precision"].clone());
        }
    }
    if let Some(d) = integer(obj.get("dimSize")) {
        if (8.0..=32.0).contains(&d) {
            out.insert("dimSize".into(), obj["dimSize"].clone());
        }
    }
    if let Some(h) = obj.get("textHeight").and_then(Value::as_f64) {
        if h.is_finite() && h > 0.0 && h <= 1000.0 {
            out.insert("textHeight".into(), obj["textHeight"].clone());
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `saveVersion(model)`: the file version Save writes (2 when a definition is a mesh, else 1).
pub fn save_version(model: &Model) -> f64 {
    if model.defs.values().any(|d| d.mesh.is_some()) { MESH_FILE_VERSION } else { 1.0 }
}

/// The counts of Model info › Statistics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub faces: f64,
    pub edges: f64,
    pub curves: f64,
    pub meshes: f64,
    pub mesh_faces: f64,
    pub groups: f64,
    pub components: f64,
    pub placements: f64,
    pub unused: f64,
    pub dims: f64,
    pub guides: f64,
    pub lights: f64,
    pub sections: f64,
    pub scenes: f64,
    pub tags: f64,
    pub storeys: f64,
    pub materials: f64,
    pub images: f64,
}

/// `modelStats(model, extra)`: faces and edges counted once per definition (as stored), meshes by their own faces.
/// `extra` = the materials and images counts the page knows (images: None = the model's own).
pub fn model_stats(model: &Model, materials: Option<f64>, images: Option<f64>) -> Stats {
    let mut s = Stats {
        dims: model.dims.len() as f64,
        guides: model.guides.len() as f64,
        lights: model.lights.len() as f64,
        sections: model.sections.len() as f64,
        scenes: model.scenes.len() as f64,
        tags: model.tags.len() as f64,
        storeys: model.storeys.len() as f64,
        materials: crate::js::or(materials.unwrap_or(0.0), 0.0),
        images: images.unwrap_or(model.images.len() as f64),
        ..Stats::default()
    };
    let used = model.instance_counts();
    for d in model.defs.values() {
        s.placements += d.insts.len() as f64;
        if d.kind != "root" {
            if d.kind == "component" {
                s.components += 1.0;
            } else if d.kind == "group" {
                s.groups += 1.0;
            }
            if !crate::js::truthy(used.get(&d.id).copied().unwrap_or(0.0)) {
                s.unused += 1.0;
            }
        }
        if let Some(m) = &d.mesh {
            s.meshes += 1.0;
            s.mesh_faces += m.face_count() as f64;
            continue;
        }
        s.faces += d.faces.len() as f64;
        s.edges += d.edges.len() as f64;
        s.curves += d.splines.len() as f64;
    }
    s
}

/// A component in `component_list`.
#[derive(Clone, Debug, PartialEq)]
pub struct Comp {
    pub id: String,
    pub name: String,
    pub n: f64,
}

/// The collation weight of one character under the default ICU/CLDR root order, for the ASCII range: spaces and
/// punctuation, then symbols, then digits, then letters (case-insensitive at the first level). Other characters follow
/// the letters in code order.
fn weight(c: char) -> (u8, u32) {
    const PUNCT: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    if let Some(i) = PUNCT.find(c) {
        return (0, i as u32);
    }
    if c.is_ascii_digit() {
        return (1, c as u32);
    }
    if c.is_ascii_alphabetic() {
        return (2, c.to_ascii_lowercase() as u32);
    }
    (3, c as u32)
}

/// `a.localeCompare(b)` for names of ASCII letters, digits and punctuation (lowercase before uppercase on a tie).
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    let primary = a.chars().map(weight).cmp(b.chars().map(weight));
    if primary != Ordering::Equal {
        return primary;
    }
    // tertiary: at the first difference of case the lowercase letter comes first
    for (x, y) in a.chars().zip(b.chars()) {
        if x != y {
            return if x.is_ascii_lowercase() { Ordering::Less } else { Ordering::Greater };
        }
    }
    Ordering::Equal
}

/// `componentList(model)`: each component definition with how many placements it has, most used first (name order on ties).
pub fn component_list(model: &Model) -> Vec<Comp> {
    let used = model.instance_counts();
    let mut v: Vec<Comp> = model
        .defs
        .values()
        .filter(|d| d.kind == "component")
        .map(|d| Comp { id: d.id.clone(), name: d.name.clone(), n: used.get(&d.id).copied().unwrap_or(0.0) })
        .collect();
    v.sort_by(|a, b| b.n.partial_cmp(&a.n).unwrap_or(Ordering::Equal).then_with(|| locale_compare(&a.name, &b.name)));
    v
}
