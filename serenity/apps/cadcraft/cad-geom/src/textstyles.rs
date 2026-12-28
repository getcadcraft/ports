//! textstyles.js (0.17.0, 0.9 FX.92; command STYLE): text styles. A style is `{ font, h, wf, obl }` (and `big`, `ann`) in
//! `doc.text_styles` (the file's STYLE table). `font` is a family name ("Courier New") or '' for CadCraft's own face; `h` 0 = ask for
//! the height each time, else every new text has that height; `wf` the width factor; `obl` the oblique angle in radians. The current
//! style is `doc.current.text_style` (Standard when unset). New text takes the current style's font, width factor and slant and
//! carries the style's name (`style`). Changing a style changes the text that uses it, in one undo step.
//!
//! Differences: `list_styles` sorts names by lower case, then lower case first (the JS uses `localeCompare`: the same for plain
//! letters and digits).

use crate::anno_scale_cad::{anno_scale_of, is_annotative, with_annotative};
use crate::font::font_name;
use crate::units::mm_per_drawing_unit;
use cc_cad::doc::StyleTable;
use cc_cad::entity::{Entity, Geo, Obj, num};
use cc_cad::{Doc, js};
use serde_json::Value;

pub const STANDARD: &str = "Standard";
fn key(n: &str) -> String {
    n.to_lowercase()
}
fn blank() -> Obj {
    let mut o = Obj::new();
    o.insert("font".into(), Value::String(String::new()));
    o.insert("h".into(), num(0.0));
    o.insert("wf".into(), num(1.0));
    o.insert("obl".into(), num(0.0));
    o
}

/// `currentName(doc)`
pub fn current_name(doc: &Doc) -> String {
    find_name(doc, doc.current.text_style.as_deref()).unwrap_or_else(|| STANDARD.to_string())
}
/// `findName(doc, name)`: the table's own spelling of a name (case-insensitive), or None.
pub fn find_name(doc: &Doc, name: Option<&str>) -> Option<String> {
    let name = name.filter(|n| !n.is_empty())?;
    for n in doc.text_styles.keys() {
        if key(n) == key(name) {
            return Some(n.clone());
        }
    }
    if key(name) == key(STANDARD) { Some(STANDARD.to_string()) } else { None }
}
/// `styleOf(doc, name)`: `{ ...BLANK, ...style }`, or None for a name that is not a style.
pub fn style_of(doc: &Doc, name: &str) -> Option<Obj> {
    let n = find_name(doc, Some(name))?;
    let mut o = blank();
    if let Some(s) = doc.text_styles.get(&n) {
        for (k, v) in s {
            o.insert(k.clone(), v.clone());
        }
    }
    Some(o)
}
fn style_name_of(e: &Entity) -> Option<&str> {
    e.extra.get("style").and_then(Value::as_str).filter(|s| !s.is_empty())
}
/// `uses(doc, name)`: entities that use a style: text with that `style`, or (Standard) without one.
pub fn uses(doc: &Doc, name: &str) -> Vec<Entity> {
    doc.all()
        .into_iter()
        .filter(|e| {
            matches!(e.geo, Geo::Text(_))
                && match style_name_of(e) {
                    Some(s) => key(s) == key(name),
                    None => key(name) == key(STANDARD),
                }
        })
        .collect()
}

/// One row of [`list_styles`].
#[derive(Clone, Debug, PartialEq)]
pub struct StyleRow {
    pub name: String,
    pub current: bool,
    pub uses: usize,
    pub style: Obj,
}
/// `listStyles(doc)`: Standard first, then by name.
pub fn list_styles(doc: &Doc) -> Vec<StyleRow> {
    let mut names: Vec<String> = vec![STANDARD.to_string()];
    for n in doc.text_styles.keys() {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
    names.sort_by(|a, b| {
        if a == STANDARD {
            return if b == STANDARD { core::cmp::Ordering::Equal } else { core::cmp::Ordering::Less };
        }
        if b == STANDARD {
            return core::cmp::Ordering::Greater;
        }
        key(a).cmp(&key(b)).then_with(|| b.cmp(a))
    });
    let cur = key(&current_name(doc));
    names
        .into_iter()
        .map(|name| StyleRow {
            current: key(&name) == cur,
            uses: uses(doc, &name).len(),
            style: style_of(doc, &name).unwrap_or_default(),
            name,
        })
        .collect()
}

/// `newTextProps(doc)`: what a new text object takes from the current style (merged into the entity).
pub fn new_text_props(doc: &Doc) -> Obj {
    let name = current_name(doc);
    let s = style_of(doc, &name).unwrap_or_else(blank);
    let font = font_name(&s.get("font").map(js::to_js_string).unwrap_or_default());
    let mut out = Obj::new();
    if js::truthy(s.get("ann")) {
        // MW.568: new text in an annotative style goes the way the Properties tick does
        out = with_annotative(doc, &Entity::new(Geo::Other), true).extra.into_obj();
    }
    if key(&name) != key(STANDARD) {
        out.insert("style".into(), Value::String(name));
    }
    if let Some(f) = font {
        out.insert("font".into(), Value::String(f));
    }
    let wf = s.get("wf").and_then(Value::as_f64).unwrap_or(f64::NAN);
    if wf != 0.0 && !wf.is_nan() && wf != 1.0 {
        out.insert("wf".into(), num(wf));
    }
    let obl = s.get("obl").and_then(Value::as_f64).unwrap_or(f64::NAN);
    if obl != 0.0 && !obl.is_nan() {
        out.insert("obl".into(), num(obl));
    }
    out
}

fn unit_mm(doc: &Doc) -> f64 {
    let lunits = doc.meta.get("lunits").and_then(Value::as_f64).unwrap_or(2.0);
    let units = doc.meta.get("units").and_then(Value::as_str).unwrap_or("");
    mm_per_drawing_unit(lunits, units).filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(1.0)
}
/// `modelHeightOf(doc, st, h, scale)`: MW.568: the model height of a style's fixed height `h` (None: the style's own): on paper when
/// the style is annotative (h mm at the drawing's annotation scale), else h itself.
pub fn model_height_of(doc: &Doc, st: &Obj, h: Option<f64>, scale: Option<f64>) -> f64 {
    let h = h.unwrap_or_else(|| st.get("h").and_then(Value::as_f64).filter(|v| *v != 0.0).unwrap_or(0.0));
    if !js::truthy(st.get("ann")) || !(h > 0.0) {
        return h;
    }
    h / unit_mm(doc) * js::or(scale, anno_scale_of(doc))
}
/// `fixedHeight(doc)`: the fixed height the current style gives new text (model units), 0 = ask.
pub fn fixed_height(doc: &Doc) -> f64 {
    match style_of(doc, &current_name(doc)) {
        Some(s) => model_height_of(doc, &s, None, None),
        None => 0.0,
    }
}

/// `valid(v)`: a style's values cleaned.
pub fn valid(v: &Obj) -> Obj {
    let mut o = Obj::new();
    let font: String = v
        .get("font")
        .filter(|x| !x.is_null())
        .map(js::to_js_string)
        .unwrap_or_default()
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '"' | '{' | '}' | ';' | '|'))
        .collect();
    o.insert("font".into(), Value::String(js::slice16(js::trim(&font), 80)));
    let h = v.get("h").and_then(Value::as_f64).filter(|h| h.is_finite() && *h >= 0.0).unwrap_or(0.0);
    o.insert("h".into(), num(h));
    let wf = v.get("wf").and_then(Value::as_f64).filter(|w| w.is_finite() && (0.1..=10.0).contains(w)).unwrap_or(1.0);
    o.insert("wf".into(), num(wf));
    let obl =
        v.get("obl").and_then(Value::as_f64).filter(|o| o.is_finite() && o.abs() <= (85.0 * core::f64::consts::PI) / 180.0).unwrap_or(0.0);
    o.insert("obl".into(), num(obl));
    if v.get("ann") == Some(&Value::Bool(true)) {
        o.insert("ann".into(), Value::Bool(true));
    }
    o
}
fn good_name(n: &str) -> Option<String> {
    let n = js::trim(n);
    (!n.is_empty()
        && n.encode_utf16().count() <= 255
        && !n.chars().any(|c| matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | ',' | '=' | '`')))
    .then(|| n.to_string())
}

/// The answer of the STYLE operations: `error` None = ok.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleOut {
    pub error: Option<&'static str>,
    pub name: Option<String>,
    pub n: Option<usize>,
    pub uses: Option<usize>,
}
fn err(e: &'static str) -> StyleOut {
    StyleOut { error: Some(e), ..Default::default() }
}

/// `setCurrent(doc, name)`
pub fn set_current(doc: &mut Doc, name: &str) -> StyleOut {
    let Some(n) = find_name(doc, Some(name)) else { return err("missing") };
    doc.current.text_style = Some(n.clone());
    StyleOut { name: Some(n), ..Default::default() }
}
/// `newStyle(doc, name, from)`: a new style (a copy of `from`, else blank), made current.
pub fn new_style(doc: &mut Doc, name: &str, from: Option<&str>) -> StyleOut {
    let Some(n) = good_name(name) else { return err("name") };
    if find_name(doc, Some(&n)).is_some() {
        return err("exists");
    }
    let base = from.and_then(|f| style_of(doc, f)).unwrap_or_else(blank);
    let v = Value::Object(valid(&base));
    let _ = doc.change("STYLE", |d| d.set_style(StyleTable::TextStyles, &n, Some(&v)));
    doc.current.text_style = Some(n.clone());
    StyleOut { name: Some(n), ..Default::default() }
}
/// `restyle(doc, e, name, s)`
fn restyle(doc: &Doc, e: &Entity, name: &str, s: &Obj) -> Entity {
    let mut out = e.clone();
    let wf = s.get("wf").and_then(Value::as_f64).filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(1.0);
    if let Geo::Text(t) = &mut out.geo {
        t.wf = Some(wf);
    }
    if key(name) == key(STANDARD) {
        out.extra.remove("style");
    } else {
        out.extra.insert("style".into(), Value::String(name.to_string()));
    }
    match font_name(&s.get("font").map(js::to_js_string).unwrap_or_default()) {
        Some(f) => {
            out.extra.insert("font".into(), Value::String(f));
        }
        None => {
            out.extra.remove("font");
        }
    }
    let obl = s.get("obl").and_then(Value::as_f64).filter(|o| *o != 0.0 && !o.is_nan());
    match obl {
        Some(o) => {
            out.extra.insert("obl".into(), num(o));
        }
        None => {
            out.extra.remove("obl");
        }
    }
    let sh = s.get("h").and_then(Value::as_f64).unwrap_or(f64::NAN);
    if sh > 0.0 {
        let new_h = if is_annotative(e) && js::truthy(s.get("ann")) {
            let a = e.extra.get("as").and_then(Value::as_f64).filter(|a| *a > 0.0).unwrap_or(1.0);
            model_height_of(doc, s, Some(sh), Some(a))
        } else {
            sh
        };
        if let Geo::Text(t) = &mut out.geo {
            t.h = new_h;
        }
    }
    out
}
/// `modifyStyle(doc, name, patch)`: change a style; text that uses it follows (font, width factor, slant, and the height when the
/// style fixes one).
pub fn modify_style(doc: &mut Doc, name: &str, patch: &Obj) -> StyleOut {
    let Some(n) = find_name(doc, Some(name)) else { return err("missing") };
    let mut merged = style_of(doc, &n).unwrap_or_else(blank);
    for (k, v) in patch {
        merged.insert(k.clone(), v.clone());
    }
    let next = valid(&merged);
    let users = uses(doc, &n);
    let nv = Value::Object(next.clone());
    let _ = doc.change("STYLE", |d| {
        d.set_style(StyleTable::TextStyles, &n, Some(&nv))?;
        for e in &users {
            if let Some(id) = e.id {
                let r = restyle(d, e, &n, &next);
                d.update(id, r)?;
            }
        }
        Ok(())
    });
    StyleOut { name: Some(n), n: Some(users.len()), ..Default::default() }
}
/// `deleteStyle(doc, name)`
pub fn delete_style(doc: &mut Doc, name: &str) -> StyleOut {
    let Some(n) = find_name(doc, Some(name)) else { return err("missing") };
    if key(&n) == key(STANDARD) {
        return err("standard");
    }
    let u = uses(doc, &n).len();
    if u > 0 {
        return StyleOut { error: Some("used"), uses: Some(u), ..Default::default() };
    }
    let _ = doc.change("STYLE", |d| d.set_style(StyleTable::TextStyles, &n, None));
    if doc.current.text_style.as_deref().is_some_and(|c| key(c) == key(&n)) {
        doc.current.text_style = Some(STANDARD.to_string());
    }
    StyleOut { name: Some(n), ..Default::default() }
}
/// `applyStyle(doc, ids, name)`: put a style on text objects (ids): its font, width factor and slant replace the object's own.
pub fn apply_style(doc: &mut Doc, ids: &[u64], name: &str) -> StyleOut {
    let Some(n) = find_name(doc, Some(name)) else { return err("missing") };
    let s = style_of(doc, &n).unwrap_or_else(blank);
    let list: Vec<Entity> =
        ids.iter().filter_map(|id| doc.get(*id).cloned()).filter(|e| matches!(e.geo, Geo::Text(_)) && doc.editable(e)).collect();
    if list.is_empty() {
        return err("none");
    }
    let _ = doc.change("STYLE", |d| {
        for e in &list {
            if let Some(id) = e.id {
                let r = restyle(d, e, &n, &s);
                d.update(id, r)?;
            }
        }
        Ok(())
    });
    StyleOut { name: Some(n), n: Some(list.len()), ..Default::default() }
}
/// `makeUsersAnnotative(doc, name)`: MW.568: make the text that uses a style annotative (the Properties tick's own path).
pub fn make_users_annotative(doc: &mut Doc, name: &str) -> StyleOut {
    let Some(n) = find_name(doc, Some(name)) else { return err("missing") };
    let users: Vec<Entity> = uses(doc, &n).into_iter().filter(|e| !is_annotative(e) && doc.editable(e)).collect();
    if users.is_empty() {
        return StyleOut { n: Some(0), ..Default::default() };
    }
    let _ = doc.change("STYLE", |d| {
        for e in &users {
            if let Some(id) = e.id {
                let r = with_annotative(d, e, true);
                d.update(id, r)?;
            }
        }
        Ok(())
    });
    StyleOut { n: Some(users.len()), ..Default::default() }
}
/// `usersNotAnnotative(doc, name)`
pub fn users_not_annotative(doc: &Doc, name: &str) -> usize {
    find_name(doc, Some(name)).map_or(0, |n| uses(doc, &n).iter().filter(|e| !is_annotative(e)).count())
}
