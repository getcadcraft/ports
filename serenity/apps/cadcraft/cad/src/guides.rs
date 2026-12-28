//! rulers/guides.js (CadCraft 0.17.0; lib/rulers, VX.1): guide lines for any drawing app. Pure data and geometry.
//!
//! A guide is an infinite horizontal or vertical line in a space's own coordinates. The set of all guides is kept with the drawing
//! and saved in its file: `{ model: [{ id, axis: 'h'|'v', at }], sheets: { '<sheet name>': [...] }, locked, origins: { '<space>':
//! { x, y } } }`. Every function returns NEW data (the old set is never changed), so an app can keep the old one for undo.
#![allow(clippy::arithmetic_side_effects)]

use serde_json::Value;

use crate::entity::{Obj, num};
use crate::js;

const MAX_GUIDES: usize = 2000;
const MAX_TEXT: usize = 400_000;
const CHUNK: usize = 230;
const PAYLOAD: &str = "rulers-guides";

/// One guide: `id` (g1, g2, ...), `axis` ('h' or 'v') and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub id: String,
    pub axis: char,
    pub at: f64,
}

/// The set of all guides. Sheets and origins keep the order a JS object would give their keys (whole-number names first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuideSet {
    pub model: Vec<Guide>,
    pub sheets: Vec<(String, Vec<Guide>)>,
    pub locked: bool,
    pub origins: Vec<(String, (f64, f64))>,
}

/// `emptySet()`.
pub fn empty_set() -> GuideSet {
    GuideSet::default()
}
/// `spaceKey(sheetName)`: 'model' for no name, else the name.
pub fn space_key(sheet_name: Option<&str>) -> String {
    match sheet_name {
        None | Some("") => "model".into(),
        Some(s) => s.into(),
    }
}

fn is_index(k: &str) -> Option<u32> {
    if k == "0" {
        return Some(0);
    }
    if k.starts_with('0') || k.is_empty() || !k.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    k.parse::<u32>().ok().filter(|n| *n != u32::MAX)
}
/// A JS object's key order: whole-number keys ascending first, then the others as they were put in.
fn js_order<T>(mut v: Vec<(String, T)>) -> Vec<(String, T)> {
    let mut idx: Vec<(u32, (String, T))> = Vec::new();
    let mut rest: Vec<(String, T)> = Vec::new();
    for (k, x) in v.drain(..) {
        match is_index(&k) {
            Some(n) => idx.push((n, (k, x))),
            None => rest.push((k, x)),
        }
    }
    idx.sort_by_key(|(n, _)| *n);
    idx.into_iter().map(|(_, p)| p).chain(rest).collect()
}
/// `Object.keys(x)` of an object or an array, with the values.
fn entries(v: &Value) -> Vec<(String, &Value)> {
    match v {
        Value::Object(o) => crate::guides::ordered(o),
        Value::Array(a) => a.iter().enumerate().map(|(i, x)| (i.to_string(), x)).collect(),
        _ => Vec::new(),
    }
}
fn ordered(o: &Obj) -> Vec<(String, &Value)> {
    let (idx, rest): (Vec<_>, Vec<_>) = o.iter().partition(|(k, _)| is_index(k).is_some());
    let mut idx: Vec<(u32, (&String, &Value))> = idx.into_iter().map(|p| (is_index(p.0).unwrap_or(0), p)).collect();
    idx.sort_by_key(|(n, _)| *n);
    idx.into_iter().map(|(_, p)| p).chain(rest).map(|(k, v)| (k.clone(), v)).collect()
}

fn key_ok(k: &str) -> bool {
    let n = k.encode_utf16().count();
    (1..=255).contains(&n) && !k.chars().any(|c| (c as u32) < 0x20)
}
fn id_ok(s: &str) -> bool {
    s.len() >= 2 && s.len() <= 10 && s.starts_with('g') && s.bytes().skip(1).all(|b| b.is_ascii_digit())
}
fn id_num(id: &str) -> f64 {
    id.get(1..).and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0)
}

fn clean_list(arr: Option<&Value>) -> Vec<Guide> {
    let mut out: Vec<(Option<String>, char, f64)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for g in arr.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let Some(o) = g.as_object() else { continue };
        let axis = match o.get("axis").and_then(Value::as_str) {
            Some("h") => 'h',
            Some("v") => 'v',
            _ => continue,
        };
        let Some(at) = o.get("at").and_then(Value::as_f64).filter(|a| a.is_finite() && a.abs() <= 1e15) else { continue };
        let mut id = o.get("id").and_then(Value::as_str).filter(|s| id_ok(s)).map(str::to_string);
        if id.as_ref().is_some_and(|i| seen.contains(i)) {
            id = None;
        }
        if let Some(i) = &id {
            seen.push(i.clone());
        }
        out.push((id, axis, at));
        if out.len() >= MAX_GUIDES {
            break;
        }
    }
    let mut n = 0.0f64;
    for (id, _, _) in &out {
        if let Some(i) = id {
            n = js::max(n, id_num(i));
        }
    }
    out.into_iter()
        .map(|(id, axis, at)| {
            let id = id.unwrap_or_else(|| {
                n += 1.0;
                format!("g{}", js::num_to_string(n))
            });
            Guide { id, axis, at }
        })
        .collect()
}

/// `cleanSet(obj)`: a set worth keeping from untrusted data, or None when it holds nothing (no guides and not locked).
pub fn clean_set(obj: &Value) -> Option<GuideSet> {
    if !(obj.is_object() || obj.is_array()) {
        return None;
    }
    let mut set = GuideSet { model: clean_list(obj.get("model")), ..GuideSet::default() };
    if let Some(sh) = obj.get("sheets").filter(|s| s.is_object() || s.is_array()) {
        for (k, v) in entries(sh).into_iter().take(500) {
            if !key_ok(&k) || k == "model" {
                continue;
            }
            let l = clean_list(Some(v));
            if !l.is_empty() {
                match set.sheets.iter_mut().find(|(x, _)| *x == k) {
                    Some(slot) => slot.1 = l,
                    None => set.sheets.push((k, l)),
                }
            }
        }
    }
    set.sheets = js_order(set.sheets);
    set.locked = obj.get("locked") == Some(&Value::Bool(true));
    if let Some(or) = obj.get("origins").filter(|s| s.is_object() || s.is_array()) {
        for (k, o) in entries(or).into_iter().take(500) {
            let Some(oo) = o.as_object() else { continue };
            let (Some(x), Some(y)) = (oo.get("x").and_then(Value::as_f64), oo.get("y").and_then(Value::as_f64)) else { continue };
            if key_ok(&k) && x.is_finite() && y.is_finite() && x.abs() < 1e15 && y.abs() < 1e15 && (x != 0.0 || y != 0.0) {
                match set.origins.iter_mut().find(|(a, _)| *a == k) {
                    Some(slot) => slot.1 = (x, y),
                    None => set.origins.push((k, (x, y))),
                }
            }
        }
    }
    set.origins = js_order(set.origins);
    // ids must be unique over the whole set
    let mut n = 0.0f64;
    for l in std::iter::once(&set.model).chain(set.sheets.iter().map(|(_, l)| l)) {
        for g in l {
            n = js::max(n, id_num(&g.id));
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let renumber = |l: &mut Vec<Guide>, seen: &mut Vec<String>, n: &mut f64| {
        for g in l.iter_mut() {
            if seen.contains(&g.id) {
                *n += 1.0;
                g.id = format!("g{}", js::num_to_string(*n));
            }
            seen.push(g.id.clone());
        }
    };
    renumber(&mut set.model, &mut seen, &mut n);
    for (_, l) in &mut set.sheets {
        renumber(l, &mut seen, &mut n);
    }
    if !set.model.is_empty() || !set.sheets.is_empty() || !set.origins.is_empty() || set.locked { Some(set) } else { None }
}

impl GuideSet {
    /// The set as the JSON an app saves.
    pub fn to_value(&self) -> Value {
        let gv = |l: &[Guide]| {
            Value::Array(l.iter().map(|g| serde_json::json!({"id": g.id, "axis": g.axis.to_string(), "at": num(g.at)})).collect())
        };
        let mut sheets = Obj::new();
        for (k, l) in &self.sheets {
            sheets.insert(k.clone(), gv(l));
        }
        let mut origins = Obj::new();
        for (k, (x, y)) in &self.origins {
            origins.insert(k.clone(), serde_json::json!({"x": num(*x), "y": num(*y)}));
        }
        let mut o = Obj::new();
        o.insert("model".into(), gv(&self.model));
        o.insert("sheets".into(), Value::Object(sheets));
        o.insert("locked".into(), Value::Bool(self.locked));
        o.insert("origins".into(), Value::Object(origins));
        Value::Object(o)
    }
}

/// `listOf(set, key)`: the guides of a space ('model' or no key: the model's).
pub fn list_of(set: &GuideSet, key: Option<&str>) -> Vec<Guide> {
    match key {
        None | Some("model") => set.model.clone(),
        Some(k) => set.sheets.iter().find(|(x, _)| x == k).map(|(_, l)| l.clone()).unwrap_or_default(),
    }
}

fn next_id(set: &GuideSet) -> String {
    let mut n = 0.0f64;
    for l in std::iter::once(&set.model).chain(set.sheets.iter().map(|(_, l)| l)) {
        for g in l {
            let v = id_num(&g.id);
            n = js::max(n, if v == 0.0 || v.is_nan() { 0.0 } else { v });
        }
    }
    format!("g{}", js::num_to_string(n + 1.0))
}

/// `addGuide(set, key, axis, at)`: the new set and the new guide's id (None, and the set as it was, for a bad axis or position or a
/// full list).
pub fn add_guide(set: &GuideSet, key: Option<&str>, axis: char, at: f64) -> (GuideSet, Option<String>) {
    if (axis != 'h' && axis != 'v') || !at.is_finite() {
        return (set.clone(), None);
    }
    let mut s = set.clone();
    let id = next_id(&s);
    let list: &mut Vec<Guide> = match key {
        None | Some("model") => &mut s.model,
        Some(k) => {
            if !s.sheets.iter().any(|(x, _)| x == k) {
                s.sheets.push((k.to_string(), Vec::new()));
                s.sheets = js_order(std::mem::take(&mut s.sheets));
            }
            match s.sheets.iter_mut().find(|(x, _)| x == k) {
                Some((_, l)) => l,
                None => return (set.clone(), None),
            }
        }
    };
    if list.len() >= MAX_GUIDES {
        return (set.clone(), None);
    }
    list.push(Guide { id: id.clone(), axis, at });
    (s, Some(id))
}

/// `findGuide(set, id)`: the space key ('model' or the sheet's name) and the guide.
pub fn find_guide(set: &GuideSet, id: &str) -> Option<(String, Guide)> {
    std::iter::once(("model", &set.model))
        .chain(set.sheets.iter().map(|(k, l)| (k.as_str(), l)))
        .find_map(|(k, l)| l.iter().find(|g| g.id == id).map(|g| (k.to_string(), g.clone())))
}

/// `moveGuide(set, id, at)`.
pub fn move_guide(set: &GuideSet, id: &str, at: f64) -> GuideSet {
    if !at.is_finite() || find_guide(set, id).is_none() {
        return set.clone();
    }
    let mut s = set.clone();
    for l in std::iter::once(&mut s.model).chain(s.sheets.iter_mut().map(|(_, l)| l)) {
        if let Some(g) = l.iter_mut().find(|g| g.id == id) {
            g.at = at;
            break;
        }
    }
    s
}

/// `removeGuide(set, id)`: the guide gone (a sheet left with none is dropped).
pub fn remove_guide(set: &GuideSet, id: &str) -> GuideSet {
    if find_guide(set, id).is_none() {
        return set.clone();
    }
    let mut s = set.clone();
    s.model.retain(|g| g.id != id);
    for (_, l) in &mut s.sheets {
        l.retain(|g| g.id != id);
    }
    s.sheets.retain(|(_, l)| !l.is_empty());
    s
}

/// `clearGuides(set, key)`: no key: every space.
pub fn clear_guides(set: &GuideSet, key: Option<&str>) -> GuideSet {
    let mut s = set.clone();
    match key {
        None => {
            s.model.clear();
            s.sheets.clear();
        }
        Some("model") => s.model.clear(),
        Some(k) => s.sheets.retain(|(x, _)| x != k),
    }
    s
}

/// `setLocked(set, locked)`.
pub fn set_locked(set: &GuideSet, locked: bool) -> GuideSet {
    GuideSet { locked, ..set.clone() }
}

/// `renameSheet(set, from, to)`.
pub fn rename_sheet(set: &GuideSet, from: &str, to: &str) -> GuideSet {
    let has_sheet = set.sheets.iter().any(|(k, _)| k == from);
    let has_origin = set.origins.iter().any(|(k, _)| k == from);
    if (!has_sheet && !has_origin) || from == to {
        return set.clone();
    }
    let mut s = set.clone();
    if let Some(i) = s.sheets.iter().position(|(k, _)| k == from) {
        let (_, l) = s.sheets.remove(i);
        match s.sheets.iter_mut().find(|(k, _)| k == to) {
            Some(slot) => slot.1 = l,
            None => s.sheets.push((to.to_string(), l)),
        }
        s.sheets = js_order(std::mem::take(&mut s.sheets));
    }
    if let Some(i) = s.origins.iter().position(|(k, _)| k == from) {
        let (_, o) = s.origins.remove(i);
        match s.origins.iter_mut().find(|(k, _)| k == to) {
            Some(slot) => slot.1 = o,
            None => s.origins.push((to.to_string(), o)),
        }
        s.origins = js_order(std::mem::take(&mut s.origins));
    }
    s
}

/// `originOf(set, key)`: where a space's rulers count zero.
pub fn origin_of(set: &GuideSet, key: Option<&str>) -> (f64, f64) {
    let k = key.unwrap_or("model");
    set.origins.iter().find(|(x, _)| x == k).map_or((0.0, 0.0), |(_, o)| *o)
}

/// `setOrigin(set, key, pt)`: `None` (or 0, 0) counts from the space's own zero again.
pub fn set_origin(set: &GuideSet, key: Option<&str>, pt: Option<(f64, f64)>) -> GuideSet {
    let mut s = set.clone();
    let k = key.unwrap_or("model").to_string();
    let zero = |v: f64| v == 0.0 || v.is_nan();
    match pt {
        Some((x, y)) if !(zero(x) && zero(y)) && x.is_finite() && y.is_finite() => {
            match s.origins.iter_mut().find(|(a, _)| *a == k) {
                Some(slot) => slot.1 = (x, y),
                None => s.origins.push((k, (x, y))),
            }
            s.origins = js_order(std::mem::take(&mut s.origins));
        }
        _ => s.origins.retain(|(a, _)| *a != k),
    }
    s
}

/// `hitGuide(list, p, tol)`: the guide within `tol` of point p, nearest first (the last of equals).
pub fn hit_guide(list: &[Guide], p: (f64, f64), tol: f64) -> Option<Guide> {
    let mut best: Option<&Guide> = None;
    let mut bd = tol;
    for g in list {
        let d = (if g.axis == 'v' { p.0 - g.at } else { p.1 - g.at }).abs();
        if d <= bd {
            best = Some(g);
            bd = d;
        }
    }
    best.cloned()
}

/// A snap candidate: a point on a guide (`kind` 'guide', with the guide's id) or the crossing of a horizontal and a vertical one ('gint').
#[derive(Clone, Debug, PartialEq)]
pub struct GuideSnap {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub id: Option<String>,
}

/// `snapPoints(list, p, r)`.
pub fn snap_points(list: &[Guide], p: (f64, f64), r: f64) -> Vec<GuideSnap> {
    let (mut out, mut vs, mut hs) = (Vec::new(), Vec::new(), Vec::new());
    for g in list {
        if g.axis == 'v' {
            if (p.0 - g.at).abs() <= r {
                out.push(GuideSnap { kind: "guide", x: g.at, y: p.1, id: Some(g.id.clone()) });
            }
            vs.push(g);
        } else {
            if (p.1 - g.at).abs() <= r {
                out.push(GuideSnap { kind: "guide", x: p.0, y: g.at, id: Some(g.id.clone()) });
            }
            hs.push(g);
        }
    }
    for v in &vs {
        for h in &hs {
            if js::hypot(v.at - p.0, h.at - p.1) <= r {
                out.push(GuideSnap { kind: "gint", x: v.at, y: h.at, id: None });
            }
        }
    }
    out
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            out.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// `toChunks(set)`: the set as short text pieces (a DWG / DXF file keeps text in pieces of about 230 characters), or None when it
/// holds nothing.
pub fn to_chunks(set: &Value) -> Option<Vec<String>> {
    let c = clean_set(set)?;
    let mut top = Obj::new();
    top.insert("format".into(), PAYLOAD.into());
    top.insert("version".into(), 1.into());
    top.insert("guides".into(), c.to_value());
    let text: Vec<u16> = esc(&js::json_stringify(&Value::Object(top))).encode_utf16().collect();
    Some(text.chunks(CHUNK).map(String::from_utf16_lossy).collect())
}

/// `fromChunks(chunks)`: the set the pieces make, or None.
pub fn from_chunks(chunks: &[String]) -> Option<GuideSet> {
    if chunks.is_empty() {
        return None;
    }
    let text: String = chunks.concat();
    if text.encode_utf16().count() > MAX_TEXT {
        return None;
    }
    let o: Value = serde_json::from_str(&text).ok()?;
    if o.get("format") == Some(&Value::String(PAYLOAD.into())) && o.get("version").and_then(Value::as_f64) == Some(1.0) {
        clean_set(o.get("guides")?)
    } else {
        None
    }
}
