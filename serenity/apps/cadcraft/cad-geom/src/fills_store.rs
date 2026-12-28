//! fills-store.js (CadCraft 0.17.0): the browser's own lists of fills: "Your patterns" (localStorage "cadcraft.hatchlib", the hatch
//! library's store) and "Your gradients" ("cadcraft.hatchgrads", at most 50). Data read back is checked: nothing odd gets through.
//!
//! The storage itself (`localStorage.getItem` / `setItem`, and the true / false it answers) is the host's. What is here is what is
//! decided about the text: [`load_mine_patterns`] / [`load_grads`] read the stored text, [`mine_patterns_text`] / [`grads_text`] make
//! the text to store.
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::entity::Obj;
use cc_cad::js;
use serde_json::Value;

use crate::geom::js_keys;
use crate::hatch_gradient::{clean_gradient, to_value};
use crate::hatch_real::clean_real;

pub const PATTERN_KEY: &str = "cadcraft.hatchlib";
pub const GRAD_KEY: &str = "cadcraft.hatchgrads";
pub const MAX_MINE: usize = 200;
/// `MAX_GRADS` of drawing-content.js
pub const MAX_GRADS: usize = 50;

/// `Object.entries(JSON.parse(text || '{}'))`; empty when the text does not parse (or has no entries).
fn entries(stored: Option<&str>) -> Vec<(String, Value)> {
    let text = match stored {
        Some(t) if !t.is_empty() => t,
        _ => "{}",
    };
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    match v {
        Value::Object(o) => js_keys(&o).into_iter().filter_map(|k| o.get(k).map(|x| (k.clone(), x.clone()))).collect(),
        Value::Array(a) => a.into_iter().enumerate().map(|(i, x)| (i.to_string(), x)).collect(),
        Value::String(s) => {
            s.encode_utf16().enumerate().map(|(i, u)| (i.to_string(), Value::String(String::from_utf16_lossy(&[u])))).collect()
        }
        _ => Vec::new(),
    }
}

/// `loadMinePatterns()`: name → `{ description, lines, real? }`, in the order the text gives them.
pub fn load_mine_patterns(stored: Option<&str>) -> Vec<(String, Obj)> {
    let mut out: Vec<(String, Obj)> = Vec::new();
    for (k, v) in entries(stored) {
        let Some(lines) = v.get("lines").filter(|l| l.is_array()) else { continue };
        let real = v.get("real").filter(|r| js::truthy(Some(r))).and_then(clean_real);
        let mut o = Obj::new();
        o.insert(
            "description".into(),
            Value::String(v.get("description").filter(|d| js::truthy(Some(d))).map_or_else(String::new, js::to_js_string)),
        );
        o.insert("lines".into(), lines.clone());
        if let Some(r) = real {
            o.insert("real".into(), Value::Object(r));
        }
        match out.iter_mut().find(|(n, _)| *n == k) {
            Some(slot) => slot.1 = o,
            None => out.push((k, o)),
        }
    }
    out
}

/// `saveMinePatterns(map)`: the text stored (at most [`MAX_MINE`] patterns).
pub fn mine_patterns_text(m: &[(String, Obj)]) -> String {
    let mut o = Obj::new();
    for (k, v) in m.iter().take(MAX_MINE) {
        o.insert(k.clone(), Value::Object(v.clone()));
    }
    js::json_stringify(&Value::Object(js_ordered(o)))
}

/// `loadGrads()`: name → the cleaned gradient (as stored), at most [`MAX_GRADS`], names that are not empty.
pub fn load_grads(stored: Option<&str>) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for (k, v) in entries(stored) {
        let Some(g) = clean_gradient(&v) else { continue };
        if k.is_empty() || out.len() >= MAX_GRADS {
            continue;
        }
        match out.iter_mut().find(|(n, _)| *n == k) {
            Some(slot) => slot.1 = to_value(&g),
            None => out.push((k, to_value(&g))),
        }
    }
    out
}

/// `saveGrads(map)`: the text stored (at most [`MAX_GRADS`] gradients).
pub fn grads_text(m: &[(String, Value)]) -> String {
    let mut o = Obj::new();
    for (k, v) in m.iter().take(MAX_GRADS) {
        o.insert(k.clone(), v.clone());
    }
    js::json_stringify(&Value::Object(js_ordered(o)))
}

/// An object as JS orders its keys (whole numbers ascending first), which `Object.fromEntries` gives.
fn js_ordered(o: Obj) -> Obj {
    let mut out = Obj::new();
    for k in js_keys(&o) {
        if let Some(v) = o.get(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}
