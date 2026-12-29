//! anno-symbols.js (BimCraft 0.17.0, MW.748): your own annotation symbols and door / window tag heads. Both are families drawn in PAPER
//! millimetres round their origin, so they are the same size on paper at every scale. The geometry is the plain 2D items of a family's
//! symbol ([`SymItem`]); `turn`, `scale` and the bounds are pure. The symbols kept with an elevation or a section are read from the project's
//! `CadCraft_ViewSymbols`; the ops that add, change and remove them run through `op` (model-ops.js, `draw/wall_ops.rs`).

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use serde_json::{Map, Value as J, json};

use crate::api::R;
use crate::display_units::fmt_len;
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{W, key_err};
use crate::family_model::{ParamValue, family_index};
use crate::family_symbol::SymItem;
use crate::js::round;
use crate::jsv::{get, jnum, sval, truthy};

pub const SYMBOL_CATEGORY: &str = "annotation_symbol";
pub const TAG_CATEGORY: &str = "annotation_tag";
/// the instance text parameter a placed symbol can say its own words with
pub const SYMBOL_TEXT: &str = "Text";
pub const SYMBOL_TEXT_MAX: usize = 40;
pub const TAG_FIELDS: [&str; 6] = ["Mark", "Type", "Width", "Height", "Size", "Info"];
pub const VIEW_SYMBOLS_PSET: &str = "CadCraft_ViewSymbols";

/// `FAMILY_KEY_RE`: 1 to 64 of letters, digits and `_ . : -`.
pub fn family_key_re(s: &str) -> bool {
    let n = s.chars().count();
    (1..=64).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}

/// `symbolFamilies(w)` / `tagHeadFamilies(w)` (`familiesOf`): `(key, name)` of the families of a category.
pub fn families_of(w: &mut W, category: &str) -> R<Vec<(String, String)>> {
    let idx = family_index(w)?;
    Ok(idx
        .groups
        .iter()
        .filter(|(_, g)| g.fam.as_ref().and_then(|f| f.category.as_deref()) == Some(category))
        .map(|(k, g)| (k.clone(), g.fam.as_ref().map_or_else(String::new, |f| f.name.clone())))
        .collect())
}
pub fn symbol_families(w: &mut W) -> R<Vec<(String, String)>> {
    families_of(w, SYMBOL_CATEGORY)
}
pub fn tag_head_families(w: &mut W) -> R<Vec<(String, String)>> {
    families_of(w, TAG_CATEGORY)
}

/// `symbolLookup(w)`: `(key, words)` → the family's geometry in paper mm, or None (the family is gone or draws nothing). Read once per key.
pub struct SymbolLookup {
    seen: HashMap<String, Option<Vec<SymItem>>>,
    index: Option<crate::family_model::FamilyIndex>,
}
impl SymbolLookup {
    pub fn new() -> SymbolLookup {
        SymbolLookup { seen: HashMap::new(), index: None }
    }
    pub fn get(&mut self, w: &mut W, key: &str, words: Option<&str>) -> Option<Vec<SymItem>> {
        let words = words.filter(|s| !s.is_empty());
        let id = match words {
            Some(x) => format!("{key}\n{x}"),
            None => key.to_string(),
        };
        if let Some(g) = self.seen.get(&id) {
            return g.clone();
        }
        if self.index.is_none() {
            self.index = family_index(w).ok();
        }
        let mut values = Map::new();
        if let Some(x) = words {
            values.insert(SYMBOL_TEXT.into(), J::String(x.to_string()));
        }
        let g = self
            .index
            .as_ref()
            .and_then(|i| i.groups.iter().find(|(k, _)| k == key))
            .and_then(|(_, grp)| grp.fam.as_ref())
            .and_then(|f| crate::anno_heads::head_geometry(f, Some(&values)));
        self.seen.insert(id, g.clone());
        g
    }
}
impl Default for SymbolLookup {
    fn default() -> Self {
        Self::new()
    }
}

/// `symbolTextOf(w, key)`: the text a family's symbol says when the placed symbol has none of its own, or None: the family has no text of
/// its own to type.
pub fn symbol_text_of(w: &mut W, key: &str) -> R<Option<String>> {
    let idx = family_index(w)?;
    let fam = idx.groups.iter().find(|(k, _)| k == key).and_then(|(_, g)| g.fam.as_ref());
    Ok(fam.and_then(|f| {
        f.params.iter().find(|p| p.key == SYMBOL_TEXT && p.kind == "text" && p.instance).map(|p| match &p.value {
            ParamValue::Num(n) => crate::js::num_str(*n),
            ParamValue::Word(t) => t.clone(),
        })
    }))
}

/// A text's angle kept readable from the bottom or the right of the sheet: never upside down.
fn readable(a: f64) -> f64 {
    let n = ((a % 360.0) + 360.0) % 360.0;
    if n > 90.001 && n <= 270.001 {
        n - 180.0
    } else if n > 180.0 {
        n - 360.0
    } else {
        n
    }
}

/// `turnGeometry(geometry, degrees)`: the geometry turned anticlockwise about its origin.
pub fn turn_geometry(geom: &[SymItem], degrees: f64) -> Vec<SymItem> {
    let d = if degrees.is_nan() { 0.0 } else { degrees };
    if d == 0.0 {
        return geom.to_vec();
    }
    let a = d * std::f64::consts::PI / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let point = |p: [f64; 2]| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    geom.iter()
        .map(|it| {
            let mut o = it.clone();
            if it.kind == "text" {
                o.rot = readable(it.rot + d);
                o.at = point(it.at);
            } else {
                o.pts = it.pts.iter().map(|p| point(*p)).collect();
            }
            o
        })
        .collect()
}

/// `scaleGeometry(geometry, k)`.
pub fn scale_geometry(geom: &[SymItem], k: f64) -> Vec<SymItem> {
    geom.iter()
        .map(|it| {
            let mut o = it.clone();
            if it.kind == "text" {
                o.h = it.h * k;
                o.at = [it.at[0] * k, it.at[1] * k];
            } else {
                o.pts = it.pts.iter().map(|p| [p[0] * k, p[1] * k]).collect();
            }
            o
        })
        .collect()
}

/// `geometryBounds(geometry)`: the box round the drawing, paper mm `[x0, y0, x1, y1]`; a text counts by about its drawn width. Never
/// empty: at least 2 mm round the origin.
pub fn geometry_bounds(geom: &[SymItem]) -> [f64; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (-1.0_f64, -1.0_f64, 1.0_f64, 1.0_f64);
    let mut add = |x: f64, y: f64| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for it in geom {
        if it.kind != "text" {
            for p in &it.pts {
                add(p[0], p[1]);
            }
            continue;
        }
        let w = it.text.encode_utf16().count() as f64 * it.h * 0.62 / 2.0;
        let h = it.h / 2.0;
        let a = it.rot * std::f64::consts::PI / 180.0;
        let (c, s) = (a.cos(), a.sin());
        for (u, v) in [(-w, -h), (w, -h), (w, h), (-w, h)] {
            add(it.at[0] + u * c - v * s, it.at[1] + u * s + v * c);
        }
    }
    [x0, y0, x1, y1]
}

/// `tagWords(o, info, unit)`: what a tag head's fields say for one door or window; `o` = `{ mark, typeName, width, height (mm) }`.
pub fn tag_words(o: &J, info: &str, unit: &str) -> J {
    let num = |k: &str| match get(o, k) {
        Some(v) => cc_cad::js::to_number(v),
        None => f64::NAN,
    };
    let (w, h) = (num("width"), num("height"));
    let len = |v: f64| if v > 0.0 { fmt_len(v, unit, false) } else { String::new() };
    let mark = if truthy(get(o, "mark")) { sval(get(o, "mark")) } else { String::new() };
    let ty = if truthy(get(o, "typeName")) { sval(get(o, "typeName")) } else { String::new() };
    let size = if w > 0.0 && h > 0.0 { format!("{} \u{d7} {}", len(w), len(h)) } else { String::new() };
    json!({ "Mark": mark, "Label": mark, "Type": ty, "Width": len(w), "Height": len(h), "Size": size, "Info": info })
}

/// The JavaScript `\s`.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{b}'
            | '\u{c}'
            | '\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    ) || ('\u{2000}'..='\u{200a}').contains(&c)
}
/// `s.replace(/\s+/g, ' ').trim()`.
fn ws_collapse(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if is_js_space(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    out
}

/// `fillTagFields(geometry, fields)`: the geometry with an element's words written into its text. A field with no value is left empty; an
/// unknown code stays as typed.
pub fn fill_tag_fields(geom: &[SymItem], fields: &J) -> Vec<SymItem> {
    let codes = ["Mark", "Type", "Width", "Height", "Size", "Info", "Label"];
    geom.iter()
        .map(|it| {
            if it.kind != "text" {
                return it.clone();
            }
            let mut o = it.clone();
            let chars: Vec<char> = it.text.chars().collect();
            let mut out = String::new();
            let mut i = 0;
            while i < chars.len() {
                if chars[i] == '{'
                    && let Some(end) = chars[i + 1..].iter().position(|c| *c == '}')
                {
                    let name: String = chars[i + 1..i + 1 + end].iter().collect();
                    if codes.contains(&name.as_str()) {
                        let v = match get(fields, &name) {
                            None | Some(J::Null) => String::new(),
                            Some(x) => sval(Some(x)),
                        };
                        out.push_str(&ws_collapse(&v));
                        i += end + 2;
                        continue;
                    }
                }
                out.push(chars[i]);
                i += 1;
            }
            o.text = out;
            o
        })
        .collect()
}

/// A symbol item as the JavaScript's plain geometry object (kind, rule, pen, pts, at, h, rot, text, fill).
pub fn item_json(it: &SymItem) -> J {
    if it.kind == "text" {
        json!({ "kind": "text", "rule": it.rule, "pen": jnum(it.pen), "at": it.at, "h": jnum(it.h), "rot": jnum(it.rot), "text": it.text })
    } else if it.kind == "ring" {
        json!({ "kind": "ring", "rule": it.rule, "pen": jnum(it.pen), "pts": it.pts, "fill": it.fill })
    } else {
        json!({ "kind": it.kind, "rule": it.rule, "pen": jnum(it.pen), "pts": it.pts })
    }
}
pub fn geometry_json(g: &[SymItem]) -> J {
    J::Array(g.iter().map(item_json).collect())
}
/// The reverse of [`geometry_json`] (what a primitive's `geom` carries); unknown fields are dropped.
pub fn geometry_of(v: Option<&J>) -> Vec<SymItem> {
    let p2 = |p: Option<&J>| -> [f64; 2] {
        let f = |i: usize| p.and_then(|x| x.get(i)).map_or(f64::NAN, cc_cad::js::to_number);
        [f(0), f(1)]
    };
    v.and_then(J::as_array)
        .map(|a| {
            a.iter()
                .map(|it| {
                    let kind: &'static str = match get(it, "kind").and_then(J::as_str) {
                        Some("text") => "text",
                        Some("ring") => "ring",
                        _ => "line",
                    };
                    let rule: &'static str = match get(it, "rule").and_then(J::as_str) {
                        Some("cut") => "cut",
                        Some("above") => "above",
                        Some("below") => "below",
                        _ => "plain",
                    };
                    SymItem {
                        kind,
                        rule,
                        pen: get(it, "pen").map_or(0.0, cc_cad::js::to_number),
                        pts: get(it, "pts").and_then(J::as_array).map(|a| a.iter().map(|p| p2(Some(p))).collect()).unwrap_or_default(),
                        at: p2(get(it, "at")),
                        h: get(it, "h").map_or(0.0, cc_cad::js::to_number),
                        rot: get(it, "rot").map_or(0.0, cc_cad::js::to_number),
                        text: get(it, "text").map(|t| sval(Some(t))).unwrap_or_default(),
                        fill: get(it, "fill").and_then(J::as_str).unwrap_or("").to_string(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------------------------- symbols in elevations and sections
/// `VIEW_RE`: `elevation:(north|east|south|west)` or `section:` and a 22 character GlobalId.
fn view_key_ok(s: &str) -> bool {
    if let Some(r) = s.strip_prefix("elevation:") {
        return matches!(r, "north" | "east" | "south" | "west");
    }
    s.strip_prefix("section:")
        .is_some_and(|r| r.chars().count() == 22 && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$')))
}
fn coord(v: Option<&J>) -> Option<f64> {
    let n = v.map_or(f64::NAN, cc_cad::js::to_number);
    (n.is_finite() && n.abs() <= 1e9).then(|| round(n * 100.0) / 100.0)
}
/// `clean(o)` of the view symbols: a symbol kept with a view, checked.
pub fn clean_view_symbol(o: &J) -> Option<J> {
    let (x, y) = (coord(get(o, "x")), coord(get(o, "y")));
    let rot = match get(o, "rot") {
        Some(v) => {
            let n = cc_cad::js::to_number(v);
            if n.is_nan() || n == 0.0 { 0.0 } else { n }
        }
        None => 0.0,
    };
    let view = if truthy(get(o, "view")) { sval(get(o, "view")) } else { String::new() };
    let family = if truthy(get(o, "family")) { sval(get(o, "family")) } else { String::new() };
    let (x, y) = (x?, y?);
    if !rot.is_finite() || !view_key_ok(&view) || !family_key_re(&family) {
        return None;
    }
    Some(json!({ "view": view, "x": x, "y": y, "rot": ((rot % 360.0) + 360.0) % 360.0, "family": family }))
}

/// `readViewSymbols(w, key)`: `[{ id, view, x, y, rot, family }]` (x, y in view mm), oldest first; `key` keeps one view's.
pub fn read_view_symbols(w: &mut W, key: Option<&str>) -> Vec<J> {
    let mut out: Vec<(f64, J)> = Vec::new();
    let Some(p) = w.ids("IFCPROJECT").first().copied() else { return Vec::new() };
    let Ok(Some(set)) = w.read_pset(p, VIEW_SYMBOLS_PSET) else { return Vec::new() };
    // the property order of the JS object: the file's order is not kept by the map, so the sort below decides
    for (name, raw) in &set {
        let Some(n) = name.strip_prefix("symbol-") else { continue };
        if n.is_empty() || n.len() > 7 || !n.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<J>(&raw.string()) else { continue };
        let Some(mut s) = clean_view_symbol(&v) else { continue };
        if key.is_some_and(|k| get(&s, "view").and_then(J::as_str) != Some(k)) {
            continue;
        }
        if let Some(o) = s.as_object_mut() {
            o.insert("id".into(), J::String(name.clone()));
        }
        out.push((n.parse::<f64>().unwrap_or(0.0), s));
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, s)| s).collect()
}

// ------------------------------------------------------------------------------------------------- the ops (over model-ops.js `op`)

fn project_id(w: &mut W) -> R<cc_io_ifc::model::Id> {
    w.ids("IFCPROJECT").first().copied().ok_or_else(|| crate::api::JsErr("TypeError: no project".into()))
}
/// `write(w, id, spec)`: a view symbol kept on the project (`''` = removed: the reader skips it).
fn write_view_symbol(w: &mut W, id: &str, spec: Option<&J>) -> R<()> {
    let p = project_id(w)?;
    let text = match spec {
        Some(s) => serde_json::to_string(s).map_err(|e| crate::api::JsErr(e.to_string()))?,
        None => String::new(),
    };
    w.upsert_pset(p, VIEW_SYMBOLS_PSET, &[(id.to_string(), "IFCTEXT".to_string(), crate::wapi::P::s(&text))])?;
    Ok(())
}
fn symbol_result(id: &str) -> J {
    json!({ "id": null, "ids": [], "symbol": id })
}
fn symbol_number(id: &str) -> f64 {
    id.get(7..).and_then(|n| n.parse::<f64>().ok()).unwrap_or(f64::NAN)
}

/// `addViewSymbol(spec)`: a symbol put in an elevation or a section.
pub fn add_view_symbol(w: &mut W, ctx: &mut Ctx<'_>, spec: &J) -> R<J> {
    let s = clean_view_symbol(spec);
    op(w, ctx, |w, _| {
        let Some(s) = s else { return Err(key_err("annos.err.invalid")) };
        let mut n = 1.0_f64;
        for x in read_view_symbols(w, None) {
            n = n.max(symbol_number(get(&x, "id").and_then(J::as_str).unwrap_or("")) + 1.0);
        }
        let id = format!("symbol-{}", crate::js::num_str(n));
        write_view_symbol(w, &id, Some(&s))?;
        Ok(symbol_result(&id))
    })
}

/// `changeViewSymbol(id, change)`: a symbol moved, turned or given another family.
pub fn change_view_symbol(w: &mut W, ctx: &mut Ctx<'_>, id: &str, change: &J) -> R<J> {
    op(w, ctx, |w, _| {
        let Some(old) = read_view_symbols(w, None).into_iter().find(|x| get(x, "id").and_then(J::as_str) == Some(id)) else {
            return Err(key_err("model.err.gone"));
        };
        let mut merged = old;
        if let (Some(m), Some(c)) = (merged.as_object_mut(), change.as_object()) {
            for (k, v) in c {
                m.insert(k.clone(), v.clone());
            }
        }
        let Some(s) = clean_view_symbol(&merged) else { return Err(key_err("annos.err.invalid")) };
        write_view_symbol(w, id, Some(&s))?;
        Ok(symbol_result(id))
    })
}

/// `removeViewSymbol(id)`: a symbol taken out of its view.
pub fn remove_view_symbol(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        if !read_view_symbols(w, None).iter().any(|x| get(x, "id").and_then(J::as_str) == Some(id)) {
            return Err(key_err("model.err.gone"));
        }
        write_view_symbol(w, id, None)?;
        Ok(symbol_result(id))
    })
}
