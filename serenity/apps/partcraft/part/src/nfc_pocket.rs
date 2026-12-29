//! nfc-pocket.js (0.17.0): the Printed hardware NFC tag pocket (DOM-free): sizes, checks, the pause height for dropping the tag in, the metal-word
//! test and the metal and pause wording. The pass that runs after a rebuild (`nfcAfter`, `metalItems`) is not here: see the ledger.
//! `metalNamed` splits a name into words of letters and marks: Rust's `is_alphabetic` and the combining ranges stand for `\p{L}\p{M}`.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const NFC_SIZE_KEYS: [&str; 7] = ["r25", "r30", "r35", "s25", "c25", "c30", "custom"];
pub const NFC_SHAPES: [&str; 2] = ["round", "square"];
pub const NFC_KINDS: [&str; 1] = ["nfcpocket"];
pub const NFC_FIELDS: [&str; 8] = ["tagD", "tagT", "clearance", "headroom", "coverLayers", "layer", "metalGap", "wall"];
pub const NFC_MAX_LAYERS: f64 = 100.0;
const METAL_WORDS: [&str; 14] = [
    "metal",
    "metallic",
    "steel",
    "stainless",
    "aluminium",
    "aluminum",
    "brass",
    "copper",
    "bronze",
    "iron",
    "titanium",
    "zinc",
    "nickel",
    "magnet",
];
const METAL_MATERIALS: [&str; 4] = ["steel", "ss304", "al6061", "ti64"];

/// `NFC_SIZES[key]`: shape, diameter or side, thickness.
pub fn nfc_size(key: &str) -> Option<(&'static str, f64, f64)> {
    Some(match key {
        "r25" => ("round", 25.0, 1.0),
        "r30" => ("round", 30.0, 1.0),
        "r35" => ("round", 35.0, 1.0),
        "s25" => ("square", 25.0, 1.0),
        "c25" => ("round", 25.0, 2.0),
        "c30" => ("round", 30.0, 2.0),
        _ => return None,
    })
}
/// `NFC_DEFAULTS`.
pub fn nfc_defaults() -> Value {
    json!({"op": "cut", "tagSize": "r25", "tagShape": "round", "tagD": 25, "tagT": 1, "clearance": 0.4, "headroom": 0.2, "coverLayers": 3, "layer": 0.2, "metalGap": 10, "wall": 1.2})
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r9(x: f64) -> f64 {
    js::round(x * 1e9) / 1e9
}
fn mm(x: f64) -> String {
    js::num_str(js::round(x * 1000.0) / 1000.0)
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

/// The pocket's sizes (mm): width, height, the cover over it, the depth of its ceiling (`top`) and floor (`depth`), and its volume.
#[derive(Clone, Copy, Debug)]
pub struct NfcGeom {
    pub width: f64,
    pub h: f64,
    pub cover: f64,
    pub top: f64,
    pub depth: f64,
    pub volume: f64,
}
impl NfcGeom {
    pub fn to_json(&self) -> Value {
        json!({"width": jv::num(self.width), "h": jv::num(self.h), "cover": jv::num(self.cover), "top": jv::num(self.top), "depth": jv::num(self.depth), "volume": jv::num(self.volume)})
    }
}
/// `nfcGeometry(f)`.
pub fn nfc_geometry(f: &Value) -> NfcGeom {
    let width = r9(n(f, "tagD") + n(f, "clearance"));
    let h = r9(n(f, "tagT") + n(f, "headroom"));
    let cover = r9(n(f, "coverLayers") * n(f, "layer"));
    let area = if jv::s(f, "tagShape") == "square" { width * width } else { std::f64::consts::PI / 4.0 * width * width };
    NfcGeom { width, h, cover, top: cover, depth: r9(cover + h), volume: area * h }
}
/// `nfcProblem(f, pos, nn)`: `[message key, values?]` or none.
pub fn nfc_problem(f: &Value) -> Option<Value> {
    if !NFC_SIZE_KEYS.contains(&jv::s(f, "tagSize")) || !NFC_SHAPES.contains(&jv::s(f, "tagShape")) {
        return Some(json!(["hardware.err.kind"]));
    }
    if !(pos(n(f, "tagD"))
        && pos(n(f, "tagT"))
        && nn(n(f, "clearance"))
        && nn(n(f, "headroom"))
        && pos(n(f, "layer"))
        && pos(n(f, "metalGap")))
    {
        return Some(json!(["hardware.err.positive"]));
    }
    let c = n(f, "coverLayers");
    if !(js::is_integer(c) && c >= 1.0 && c <= NFC_MAX_LAYERS) {
        return Some(json!(["hardware.err.nfc_layers", {"max": NFC_MAX_LAYERS}]));
    }
    None
}
/// `nfcPause(z, layer)`: the pause: how many whole layers are printed by then, and whether the ceiling falls on a layer edge.
pub fn nfc_pause(z: f64, layer: f64) -> Value {
    let k = (z / layer + 1e-3).floor();
    json!({"z": jv::num(js::round(z * 1e4) / 1e4), "layer": jv::num(k), "whole": js::abs(z / layer - k) < 1e-3})
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A | 0x064B..=0x065F | 0x0900..=0x0903 | 0x093A..=0x094F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F)
}
/// `metalNamed(name)` with the app-language words given as the comma-separated list `own` (`t('hardware.nfc.metal_words')`).
pub fn metal_named_with(name: Option<&Value>, own: &str) -> bool {
    if !jv::truthy(name) {
        return false;
    }
    let mut all: HashSet<String> = METAL_WORDS.iter().map(|w| (*w).to_string()).collect();
    for w in own.split(',') {
        let w = w.trim().to_lowercase();
        if !w.is_empty() && !w.contains('.') {
            all.insert(w);
        }
    }
    let text = js::string_of(name).to_lowercase();
    text.split(|c: char| !(c.is_alphabetic() || is_mark(c)))
        .filter(|w| !w.is_empty())
        .any(|w| all.contains(w) || (w.ends_with('s') && w.get(..w.len() - 1).is_some_and(|s| all.contains(s))))
}
/// `metalNamed(name)`: whole words (a plural s allowed), in English or in the app's language.
pub fn metal_named(name: Option<&Value>) -> bool {
    metal_named_with(name, &t("hardware.nfc.metal_words", &[]))
}
/// `metalMaterial(m)` with the own-words list.
pub fn metal_material_with(m: Option<&Value>, own: &str) -> bool {
    let Some(m) = m.filter(|m| jv::truthy(Some(m))) else { return false };
    m.get("id").and_then(Value::as_str).is_some_and(|id| METAL_MATERIALS.contains(&id)) || metal_named_with(m.get("name"), own)
}
/// `metalMaterial(m)`.
pub fn metal_material(m: Option<&Value>) -> bool {
    metal_material_with(m, &t("hardware.nfc.metal_words", &[]))
}

/// `nfcMetalWords(i)` as `(key, values)` pairs: `i` = `{ near: [{name, gap}], material, min }`.
pub fn nfc_metal_parts(i: &Value) -> Vec<(&'static str, Vec<(&'static str, F)>)> {
    let mut out: Vec<(&'static str, Vec<(&'static str, F)>)> = Vec::new();
    let near = jv::arr(i.get("near"));
    if let Some(c) = near.first() {
        out.push((
            "hardware.warn.nfc_metal",
            vec![("name", F::S(js::str_of(c.get("name")))), ("gap", F::S(mm(n(c, "gap")))), ("min", F::S(mm(n(i, "min"))))],
        ));
        if near.len() > 1 {
            out.push(("hardware.warn.nfc_metal_more", vec![("n", F::N((near.len() - 1) as f64)), ("min", F::S(mm(n(i, "min"))))]));
        }
    }
    if jv::truthy(i.get("material")) {
        out.push(("hardware.warn.nfc_material", vec![("material", F::S(js::string_of(i.get("material"))))]));
    }
    out
}
/// `nfcMetalWords(i)`: the metal warnings in words.
pub fn nfc_metal_words(i: &Value) -> Vec<String> {
    nfc_metal_parts(i).iter().map(|(k, v)| t(k, v)).collect()
}
/// `nfcPauseWords(p)` as `(key, values)`.
pub fn nfc_pause_parts(p: &Value) -> (&'static str, Vec<(&'static str, F)>) {
    let key = if jv::is_true(p.get("whole")) { "hardware.ui.nfc_pause" } else { "hardware.ui.nfc_pause_between" };
    (key, vec![("at", F::S(mm(n(p, "z")))), ("layer", F::N(n(p, "layer")))])
}
/// `nfcPauseWords(p)`: the pause in words.
pub fn nfc_pause_words(p: &Value) -> String {
    let (k, v) = nfc_pause_parts(p);
    t(k, &v)
}
/// `usesNfcPocket(part)`.
pub fn uses_nfc_pocket(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::s(f, "type") == "hardware" && jv::s(f, "kind") == "nfcpocket")
}
