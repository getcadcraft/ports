//! anno-heads.js (BimCraft 0.17.0, MW.698): your own grid, level and section heads. A head is a family of the category
//! `annotation_head` (lines, shapes, fills and text in PAPER millimetres round its origin); a head type says which head stands at each end
//! of a grid line, a level line or a section line (`builtin`, `none` or a head family's key). Types, and which line, level or section uses
//! which, are one JSON record on the IfcProject (`CadCraft_HeadTypes.Data`); nothing assigned = the built-in heads.
//!
//! `saveHeadType`, `removeHeadType`, `setHeadUse` and `gridUseChanged` write the project through `op` (model-ops.js, `draw/wall_ops.rs`).

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use serde_json::{Map, Value as J, json};

use crate::anno_symbols::{family_key_re, geometry_json};
use crate::api::{JsErr, R};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{W, key_err};
use crate::family_categories::is_paper_category;
use crate::family_model::{EvalCtx, Family, evaluate_family, family_index};
use crate::family_symbol::{SymItem, symbol_geometry};
use crate::js::{round, slice16, trim};
use crate::jsv::{get, jnum, sval, truthy};
use crate::wapi::P;

pub const HEAD_CATEGORY: &str = "annotation_head";
pub const HEAD_PSET: &str = "CadCraft_HeadTypes";
pub const HEAD_KINDS: [&str; 3] = ["grid", "level", "section"];
pub const LABEL_FIELDS: [&str; 4] = ["Label", "Elevation", "Sheet", "View"];

/// `PATTERNS[name]`: the dash pattern (mm on paper) of a grid line's type; `Some(None)` is solid, None an unknown name.
pub fn pattern(name: &str) -> Option<Option<&'static [f64]>> {
    match name {
        "dashdot" => Some(Some(&[5.0, 1.0, 0.6, 1.0])),
        "solid" => Some(None),
        "dashed" => Some(Some(&[3.0, 1.5])),
        "dotted" => Some(Some(&[0.6, 1.0])),
        _ => None,
    }
}

/// `isHeadFamily(fam)`.
pub fn is_head_family(fam: &Family) -> bool {
    fam.category.as_deref() == Some(HEAD_CATEGORY)
}

/// `defaultType(kind)`: a new type of this kind, as the dialog starts it.
pub fn default_type(kind: &str) -> J {
    json!({ "id": "", "kind": kind, "name": "", "start": if kind == "level" { "none" } else { "builtin" }, "end": "builtin", "pattern": "dashdot", "color": "", "gap": 0 })
}

fn id_ok(s: &str) -> bool {
    s.strip_prefix('h').is_some_and(|r| (1..=6).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_digit()))
}
fn color_ok(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn control_to_space(s: &str) -> String {
    s.chars().map(|c| if ('\u{0}'..='\u{1f}').contains(&c) || c == '\u{7f}' { ' ' } else { c }).collect()
}

/// `cleanType(t)`: a head type checked, or None.
pub fn clean_type(t: &J) -> Option<J> {
    let kind = get(t, "kind").and_then(J::as_str).filter(|k| HEAD_KINDS.contains(k))?;
    let d = default_type(kind);
    let head = |k: &str| -> J {
        match get(t, k).and_then(J::as_str) {
            Some(v) if family_key_re(v) => J::String(v.to_string()),
            _ => d[k].clone(),
        }
    };
    let gap = get(t, "gap").map_or(f64::NAN, cc_cad::js::to_number);
    let id = match get(t, "id") {
        Some(J::String(s)) if id_ok(s) => s.clone(),
        _ => String::new(),
    };
    let name = match get(t, "name") {
        None | Some(J::Null) => String::new(),
        Some(v) => slice16(trim(&control_to_space(&sval(Some(v)))), 60),
    };
    let pat = get(t, "pattern").and_then(J::as_str).filter(|p| pattern(p).is_some()).unwrap_or("dashdot");
    let color = match get(t, "color") {
        Some(J::String(s)) if color_ok(s) => s.to_lowercase(),
        _ => String::new(),
    };
    Some(json!({ "id": id, "kind": kind, "name": name, "start": head("start"), "end": head("end"), "pattern": pat, "color": color,
        "gap": if gap.is_finite() && gap > 0.0 { jnum(gap.min(10000.0)) } else { json!(0) } }))
}

/// `cleanData(o)`: the head record `{ v: 1, types, use: { grid, level, section } }`, checked.
pub fn clean_data(o: Option<&J>) -> J {
    let mut types: Vec<J> = Vec::new();
    if let Some(a) = o.and_then(|x| get(x, "types")).and_then(J::as_array) {
        for t in a.iter().take(200) {
            if let Some(c) = clean_type(t)
                && truthy(get(&c, "id"))
                && truthy(get(&c, "name"))
                && !types.iter().any(|x| get(x, "id") == get(&c, "id"))
            {
                types.push(c);
            }
        }
    }
    let mut used = Map::new();
    for k in HEAD_KINDS {
        let mut m = Map::new();
        if let Some(u) = o.and_then(|x| get(x, "use")).and_then(|u| get(u, k)).and_then(J::as_object) {
            for (key, id) in u.iter().take(5000) {
                if key != "__proto__" && types.iter().any(|t| get(t, "id") == Some(id) && get(t, "kind").and_then(J::as_str) == Some(k)) {
                    m.insert(key.clone(), id.clone());
                }
            }
        }
        used.insert(k.to_string(), J::Object(m));
    }
    json!({ "v": 1, "types": types, "use": used })
}

/// `readHeadData(w)`: the project's head record (the empty one when it has none or it is unreadable).
pub fn read_head_data(w: &mut W) -> J {
    let p = w.ids("IFCPROJECT").first().copied();
    let text =
        p.and_then(|p| w.read_pset(p, HEAD_PSET).ok().flatten()).and_then(|s| s.get("Data").filter(|d| d.truthy()).map(|d| d.string()));
    let parsed = text.and_then(|t| serde_json::from_str::<J>(&t).ok());
    clean_data(parsed.as_ref())
}

/// `headGeometry(fam, values)`: a head family drawn: its parts' plain geometry in paper mm, or None when it has nothing to draw.
pub fn head_geometry(fam: &Family, values: Option<&Map<String, J>>) -> Option<Vec<SymItem>> {
    if !is_paper_category(fam.category.as_deref()) {
        return None;
    }
    let ev = evaluate_family(fam, values, &EvalCtx::default()).ok()?;
    let sym = ev.symbol?;
    if sym.is_empty() {
        return None;
    }
    Some(symbol_geometry(&sym, None))
}

/// `headFamilies(w)`: the head families of the file, `(key, name)`.
pub fn head_families(w: &mut W) -> R<Vec<(String, String)>> {
    Ok(family_index(w)?
        .groups
        .iter()
        .filter(|(_, g)| g.fam.as_ref().is_some_and(is_head_family))
        .map(|(k, g)| (k.clone(), g.fam.as_ref().map_or_else(String::new, |f| f.name.clone())))
        .collect())
}

/// What a head type shows at one end of a line.
#[derive(Debug, Clone, PartialEq)]
pub enum HeadShape {
    Builtin,
    None,
    Geometry(Vec<SymItem>),
}
impl HeadShape {
    pub fn to_json(&self) -> J {
        match self {
            HeadShape::Builtin => json!("builtin"),
            HeadShape::None => json!("none"),
            HeadShape::Geometry(g) => geometry_json(g),
        }
    }
}
/// A head style: `{ name, start, end, pattern, color, gap }`.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadStyle {
    pub name: String,
    pub start: HeadShape,
    pub end: HeadShape,
    pub pattern: String,
    pub color: String,
    pub gap: f64,
}

/// `headBook(w)`: the types, the use, and the styles of a grid line (by label), a level or a section (by GlobalId).
pub struct HeadBook {
    pub types: Vec<J>,
    pub used: J,
    families: HashMap<String, Option<Vec<SymItem>>>,
    index: Option<crate::family_model::FamilyIndex>,
}
impl HeadBook {
    pub fn read(w: &mut W) -> HeadBook {
        let data = read_head_data(w);
        HeadBook {
            types: data.get("types").and_then(J::as_array).cloned().unwrap_or_default(),
            used: data.get("use").cloned().unwrap_or(json!({})),
            families: HashMap::new(),
            index: None,
        }
    }
    fn head(&mut self, w: &mut W, v: &str) -> HeadShape {
        match v {
            "builtin" => return HeadShape::Builtin,
            "none" => return HeadShape::None,
            _ => {}
        }
        if !self.families.contains_key(v) {
            if self.index.is_none() {
                self.index = family_index(w).ok();
            }
            let g = self
                .index
                .as_ref()
                .and_then(|i| i.groups.iter().find(|(k, _)| k == v))
                .and_then(|(_, g)| g.fam.as_ref())
                .and_then(|f| head_geometry(f, None));
            self.families.insert(v.to_string(), g);
        }
        match self.families.get(v).cloned().flatten() {
            Some(g) => HeadShape::Geometry(g),
            None => HeadShape::Builtin,
        }
    }
    fn style(&mut self, w: &mut W, kind: &str, key: &str) -> Option<HeadStyle> {
        let id = self.used.get(kind).and_then(J::as_object).and_then(|u| u.get(key)).cloned()?;
        let t = self.types.iter().find(|x| get(x, "id") == Some(&id) && truthy(Some(&id)))?.clone();
        let s = |k: &str| get(&t, k).and_then(J::as_str).unwrap_or("").to_string();
        let start = self.head(w, &s("start"));
        let end = self.head(w, &s("end"));
        Some(HeadStyle {
            name: s("name"),
            start,
            end,
            pattern: s("pattern"),
            color: s("color"),
            gap: get(&t, "gap").map_or(0.0, cc_cad::js::to_number),
        })
    }
    /// `grid(tag)`, `level(guid)` and `section(guid)`.
    pub fn grid(&mut self, w: &mut W, tag: &str) -> Option<HeadStyle> {
        self.style(w, "grid", tag)
    }
    pub fn level(&mut self, w: &mut W, guid: &str) -> Option<HeadStyle> {
        self.style(w, "level", guid)
    }
    pub fn section(&mut self, w: &mut W, guid: &str) -> Option<HeadStyle> {
        self.style(w, "section", guid)
    }
}

/// `gridEnds(x)`: what a scene's grid line shows at its two ends: its type's heads, else the grid's own `bubbles` setting
/// (`builtin` or None at each end; a style's own geometry is given as its [`HeadShape`]).
pub fn grid_ends(style: Option<&HeadStyle>, bubbles: Option<&str>) -> (Option<HeadShape>, Option<HeadShape>) {
    if let Some(s) = style {
        let f = |h: &HeadShape| if *h == HeadShape::None { None } else { Some(h.clone()) };
        return (f(&s.start), f(&s.end));
    }
    let b = bubbles;
    (
        (b != Some("none") && b != Some("end")).then_some(HeadShape::Builtin),
        (b != Some("none") && b != Some("start")).then_some(HeadShape::Builtin),
    )
}

/// `gapSegments(a, b, gap)`: the line a to b with its middle left out (a gap in the same units); whole when the gap is nothing.
pub fn gap_segments(a: [f64; 2], b: [f64; 2], gap: f64) -> Vec<[[f64; 2]; 2]> {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    if !(gap > 0.0) || l == 0.0 || l.is_nan() {
        return vec![[a, b]];
    }
    let g = gap.min(l * 0.9);
    let k0 = (l - g) / 2.0 / l;
    let k1 = 1.0 - k0;
    let at = |k: f64| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    vec![[a, at(k0)], [at(k1), b]]
}

/// `fillLabels(text, fields)`: `{Label}`, `{Elevation}`, `{Sheet}` and `{View}` replaced by the fields' words.
pub fn fill_labels(text: &str, fields: &J) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{'
            && let Some(end) = chars[i + 1..].iter().position(|c| *c == '}')
        {
            let name: String = chars[i + 1..i + 1 + end].iter().collect();
            if LABEL_FIELDS.contains(&name.as_str()) {
                match get(fields, &name) {
                    None | Some(J::Null) => {}
                    Some(v) => out.push_str(&sval(Some(v))),
                }
                i += end + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// How far the head reaches from its origin back towards the line (mm): that much it stands past the line's end.
fn reach(geom: &[SymItem], dir: [f64; 2]) -> f64 {
    let mut r: Option<f64> = None;
    for it in geom.iter().filter(|it| it.kind != "text") {
        for p in &it.pts {
            let v = -(p[0] * dir[0] + p[1] * dir[1]);
            r = Some(r.map_or(v, |x| if x.is_nan() || v.is_nan() { f64::NAN } else { x.max(v) }));
        }
    }
    r.unwrap_or_else(|| geom.iter().fold(0.0_f64, |m, it| m.max(it.h)))
}

/// `headItems(geometry, at, dir, fields, { centered, color })`: sheet items in paper mm (y up): the head standing just past the line end
/// `at`, going the unit way `dir`, upright.
pub fn head_items(geom: &[SymItem], at: [f64; 2], dir: [f64; 2], fields: &J, centered: bool, color: &str) -> Vec<J> {
    let r = if centered { 0.0 } else { reach(geom, dir) };
    let c = [at[0] + dir[0] * r, at[1] + dir[1] * r];
    let pp = |p: [f64; 2]| [c[0] + p[0], c[1] + p[1]];
    let ink = |m: &mut Map<String, J>| {
        if !color.is_empty() {
            m.insert("color".into(), J::String(color.to_string()));
        }
    };
    let mut out: Vec<J> = Vec::new();
    for it in geom {
        if it.kind == "text" {
            let s = fill_labels(&it.text, fields);
            if trim(&s).is_empty() {
                continue;
            }
            let a = it.rot * std::f64::consts::PI / 180.0;
            let q = pp(it.at);
            let drop = 0.35 * it.h;
            let mut m = Map::new();
            for (k, v) in [
                ("t", json!("text")),
                ("s", json!(s)),
                ("x", jnum(q[0] + a.sin() * drop)),
                ("y", jnum(q[1] - a.cos() * drop)),
                ("size", jnum(it.h * 72.0 / 25.4)),
                ("h", jnum(it.h)),
                ("mid", json!([jnum(q[0]), jnum(q[1])])),
                ("rot", jnum(a)),
                ("bold", json!(true)),
                ("align", json!("center")),
            ] {
                m.insert(k.into(), v);
            }
            ink(&mut m);
            out.push(J::Object(m));
            continue;
        }
        let pts: Vec<[f64; 2]> = it.pts.iter().map(|p| pp(*p)).collect();
        let w = round(0.085 * it.pen * 1000.0) / 1000.0;
        let pj = |p: &[[f64; 2]]| J::Array(p.iter().map(|q| json!([jnum(q[0]), jnum(q[1])])).collect());
        if it.kind == "ring" {
            let solid = it.fill == "solid";
            let mut m = Map::new();
            m.insert("t".into(), json!("fill"));
            m.insert("polys".into(), J::Array(vec![pj(&pts)]));
            m.insert("g".into(), json!(if solid { 0 } else { 1 }));
            if solid {
                ink(&mut m);
            }
            out.push(J::Object(m));
            let mut closed = pts.clone();
            if let Some(f) = pts.first() {
                closed.push(*f);
            }
            let mut l = Map::new();
            l.insert("t".into(), json!("line"));
            l.insert("pts".into(), pj(&closed));
            l.insert("w".into(), jnum(w));
            l.insert("g".into(), json!(0));
            ink(&mut l);
            out.push(J::Object(l));
        } else {
            let mut l = Map::new();
            l.insert("t".into(), json!("line"));
            l.insert("pts".into(), pj(&pts));
            l.insert("w".into(), jnum(w));
            l.insert("g".into(), json!(0));
            ink(&mut l);
            out.push(J::Object(l));
        }
    }
    // drawn in layers, whatever the order of the parts: the paper under closed shapes, solid fills, lines, then the words
    let layer = |it: &J| -> u8 {
        match get(it, "t").and_then(J::as_str) {
            Some("fill") => {
                if get(it, "g").and_then(J::as_i64) == Some(1) {
                    0
                } else {
                    1
                }
            }
            Some("line") => 2,
            _ => 3,
        }
    };
    out.sort_by_key(|it| layer(it));
    out
}

// ------------------------------------------------------------------------------------------------- the ops (over model-ops.js `op`)

/// `none` of the ops: nothing made, nothing to select.
fn none() -> J {
    json!({ "id": null, "ids": [] })
}

/// `writeData(w, data)`: the head record kept on the IfcProject, checked by `cleanData` first.
pub fn write_data(w: &mut W, data: &J) -> R<()> {
    let p = w.ids("IFCPROJECT").first().copied().ok_or_else(|| JsErr("TypeError: no project".into()))?;
    let text = serde_json::to_string(&clean_data(Some(data))).map_err(|e| JsErr(e.to_string()))?;
    w.upsert_pset(p, HEAD_PSET, &[("Data".to_string(), "IFCTEXT".to_string(), P::s(&text))])?;
    Ok(())
}

fn types_of(data: &J) -> Vec<J> {
    get(data, "types").and_then(J::as_array).cloned().unwrap_or_default()
}
fn set_types(data: &mut J, types: Vec<J>) {
    if let Some(o) = data.as_object_mut() {
        o.insert("types".into(), J::Array(types));
    }
}
fn s_of<'a>(v: &'a J, k: &str) -> &'a str {
    get(v, k).and_then(J::as_str).unwrap_or("")
}

/// `saveHeadType(type)`: a head type made (no id) or changed.
pub fn save_head_type(w: &mut W, ctx: &mut Ctx<'_>, ty: &J) -> R<J> {
    op(w, ctx, |w, _| {
        let mut data = read_head_data(w);
        let Some(mut c) = clean_type(ty).filter(|c| !s_of(c, "name").is_empty()) else { return Err(key_err("heads.err.name")) };
        let mut types = types_of(&data);
        let (kind, cid, lower) = (s_of(&c, "kind").to_string(), s_of(&c, "id").to_string(), s_of(&c, "name").to_lowercase());
        if types.iter().any(|x| s_of(x, "kind") == kind && s_of(x, "id") != cid && s_of(x, "name").to_lowercase() == lower) {
            return Err(key_err("heads.err.taken"));
        }
        if cid.is_empty() {
            let mut n = 1;
            while types.iter().any(|x| s_of(x, "id") == format!("h{n}")) {
                n += 1;
            }
            if let Some(o) = c.as_object_mut() {
                o.insert("id".into(), J::String(format!("h{n}")));
            }
            types.push(c);
        } else {
            let Some(i) = types.iter().position(|x| s_of(x, "id") == cid) else { return Err(key_err("heads.err.gone")) };
            types[i] = c;
        }
        set_types(&mut data, types);
        write_data(w, &data)?;
        Ok(none())
    })
}

/// `removeHeadType(id)`: a head type taken out (what used it goes back to the built-in heads).
pub fn remove_head_type(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let mut data = read_head_data(w);
        let kept: Vec<J> = types_of(&data).into_iter().filter(|x| s_of(x, "id") != id).collect();
        set_types(&mut data, kept);
        write_data(w, &data)?;
        Ok(none())
    })
}

/// `setHeadUse(kind, keys, typeId)`: these grid labels / level or section GlobalIds use this type ('' = the built-in heads).
pub fn set_head_use(w: &mut W, ctx: &mut Ctx<'_>, kind: &str, keys: &[String], type_id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let mut data = read_head_data(w);
        if !HEAD_KINDS.contains(&kind) {
            return Err(key_err("heads.err.gone"));
        }
        if let Some(u) = data.get_mut("use").and_then(|u| u.get_mut(kind)).and_then(J::as_object_mut) {
            for k in keys {
                if type_id.is_empty() {
                    u.shift_remove(k);
                } else {
                    u.insert(k.clone(), J::String(type_id.to_string()));
                }
            }
        }
        write_data(w, &data)?;
        Ok(none())
    })
}

/// `gridUseChanged(w, { moves, copies, drops })`: inside a writer, when grid labels change: moves `[old, new]` (a rename), copies
/// `[from, to]` (a copied line), drops `[tag]`.
pub fn grid_use_changed(w: &mut W, moves: &[(String, String)], copies: &[(String, String)], drops: &[String]) -> R<()> {
    let mut data = read_head_data(w);
    let Some(u) = data.get_mut("use").and_then(|u| u.get_mut("grid")).and_then(J::as_object_mut) else { return Ok(()) };
    if u.is_empty() {
        return Ok(());
    }
    let has = |u: &Map<String, J>, k: &str| u.get(k).is_some_and(|v| truthy(Some(v)));
    for (a, b) in copies {
        if has(u, a) {
            let v = u[a].clone();
            u.insert(b.clone(), v);
        }
    }
    for (a, b) in moves {
        if a != b {
            if has(u, a) {
                let v = u[a].clone();
                u.insert(b.clone(), v);
            } else {
                u.shift_remove(b);
            }
            u.shift_remove(a);
        }
    }
    for k in drops {
        u.shift_remove(k);
    }
    write_data(w, &data)
}
