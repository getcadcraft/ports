//! lib/vectorfx blend.js and clipmask.js (CadCraft 0.17.0, VX.6): blend modes and clipping masks. Pure data and geometry.
//!
//! An object keeps its blend mode as extended data under the APPID `CADCRAFT_BLEND` (`e.xd.CADCRAFT_BLEND = [[1000, 'multiply']]`,
//! or `ByBlock`); a layer keeps it as `layer.bm`. A clipping mask is a record on the objects themselves (`CADCRAFT_CLIP`: three rows
//! per mask the object is in: id, role, flags); nesting is derived from it, not stored.
//!
//! `planMasks` groups the objects of one level; the JavaScript keys them by object identity, so here they are indices into the
//! list that was given ([`Plan::chain`] and [`Plan::shape_of`] take an index).

use cc_cad::entity::Entity;
use cc_cad::js;
use serde_json::{Value, json};

pub const BLEND_APP: &str = "CADCRAFT_BLEND";
pub const BY_BLOCK: &str = "ByBlock";
pub const BLEND_MODES: [&str; 16] = [
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}
/// A mode name in its one spelling, or None for normal and for anything that is not a mode (`cleanMode`).
pub fn clean_mode(v: &Value) -> Option<String> {
    let Value::String(raw) = v else { return None };
    let t = js::trim(raw).to_lowercase();
    let mut s = String::new();
    let mut in_run = false;
    for c in t.chars() {
        if is_space(c) || c == '_' {
            if !in_run {
                s.push('-');
            }
            in_run = true;
        } else {
            s.push(c);
            in_run = false;
        }
    }
    let flat = s.replace('-', "");
    let k = if BLEND_MODES.contains(&s.as_str()) {
        Some(s.clone())
    } else {
        BLEND_MODES.iter().find(|m| m.replace('-', "") == flat).map(|m| (*m).to_string())
    };
    k.filter(|k| k != "normal")
}

/// The object's own mode: a mode name, `ByBlock`, or None (by layer) (`blendOf`).
pub fn blend_of(e: &Entity) -> Option<String> {
    let rows = e.get("xd")?.get(BLEND_APP)?.as_array()?;
    for r in rows {
        let Some(r) = r.as_array() else { continue };
        if r.first().and_then(Value::as_f64) != Some(1000.0) {
            continue;
        }
        let Some(Value::String(s)) = r.get(1) else { continue };
        if s == BY_BLOCK {
            return Some(BY_BLOCK.to_string());
        }
        if let Some(m) = clean_mode(&Value::String(s.clone())) {
            return Some(m);
        }
    }
    None
}
/// The `xd` map of an object as the JavaScript's `{ ...(e.xd || {}) }` copies it.
fn xd_copy(e: &Entity) -> cc_cad::Obj {
    e.get("xd").and_then(Value::as_object).cloned().unwrap_or_default()
}
fn set_xd(e: &Entity, xd: cc_cad::Obj) -> Entity {
    let mut o = e.clone();
    if xd.is_empty() {
        o.extra.remove("xd");
    } else {
        o.extra.insert("xd".into(), Value::Object(xd));
    }
    o
}
/// A copy of the object with `mode` set; None or 'normal' takes the data away (`withBlend`).
pub fn with_blend(e: &Entity, mode: &Value) -> Entity {
    let m = if mode.as_str() == Some(BY_BLOCK) { Some(BY_BLOCK.to_string()) } else { clean_mode(mode) };
    let mut xd = xd_copy(e);
    match m {
        Some(m) => {
            xd.insert(BLEND_APP.into(), json!([[1000, m]]));
        }
        None => {
            xd.remove(BLEND_APP);
        }
    }
    set_xd(e, xd)
}
/// `pdfName(mode)`.
pub fn pdf_name(mode: &Value) -> String {
    let Some(m) = clean_mode(mode) else { return "Normal".to_string() };
    match m.as_str() {
        "color-dodge" => "ColorDodge".into(),
        "color-burn" => "ColorBurn".into(),
        "hard-light" => "HardLight".into(),
        "soft-light" => "SoftLight".into(),
        _ => {
            let mut c = m.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    }
}
/// `cssName(mode)`.
pub fn css_name(mode: &Value) -> String {
    clean_mode(mode).unwrap_or_else(|| "normal".into())
}
/// `canvasOp(mode)`.
pub fn canvas_op(mode: &Value) -> String {
    clean_mode(mode).unwrap_or_else(|| "source-over".into())
}
/// The mode that draws an object: its own, else (`ByBlock`) the reference's, else its layer's; None = normal (`effective`).
pub fn effective(obj_mode: &Value, layer_mode: &Value, block_mode: &Value) -> Option<String> {
    if obj_mode.as_str() == Some(BY_BLOCK) {
        return clean_mode(block_mode);
    }
    clean_mode(obj_mode).or_else(|| clean_mode(layer_mode))
}

// ---- clipping masks ---------------------------------------------------------------------------------------------------

pub const CLIP_APP: &str = "CADCRAFT_CLIP";
pub const MAX_DEPTH: usize = 16;

/// One mask an object is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: String,
    /// true: a shape ('S'), false: a member ('M')
    pub shape: bool,
    pub show: bool,
}
/// `clipsOf(e)`.
pub fn clips_of(e: &Entity) -> Vec<Clip> {
    let Some(rows) = e.get("xd").and_then(|x| x.get(CLIP_APP)).and_then(Value::as_array) else { return Vec::new() };
    let row = |i: usize| rows.get(i).and_then(Value::as_array);
    let tag = |r: Option<&Vec<Value>>, t: f64| r.is_some_and(|r| r.first().and_then(Value::as_f64) == Some(t));
    let mut out: Vec<Clip> = Vec::new();
    let mut i = 0;
    while i + 1 < rows.len() {
        let cur = row(i);
        let id = match cur.and_then(|r| (r.first().and_then(Value::as_f64) == Some(1000.0)).then(|| r.get(1)).flatten()) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        let Some(id) = id else {
            i += 1;
            continue;
        };
        let role = if tag(row(i + 1), 1070.0) { row(i + 1).and_then(|r| r.get(1)).and_then(Value::as_f64) } else { None };
        if role != Some(0.0) && role != Some(1.0) {
            i += 1;
            continue;
        }
        let has_flags = tag(row(i + 2), 1070.0);
        let fl = if has_flags { row(i + 2).and_then(|r| r.get(1)).map_or(0.0, |v| js::int32(js::to_number(v))) } else { 0.0 };
        i += if has_flags { 2 } else { 1 };
        if !out.iter().any(|o| o.id == id) {
            out.push(Clip { id, shape: role == Some(1.0), show: (fl as i64) & 1 != 0 });
        }
        i += 1;
    }
    out
}
/// `withClips(e, list)`.
pub fn with_clips(e: &Entity, list: &[Clip]) -> Entity {
    let mut xd = xd_copy(e);
    if list.is_empty() {
        xd.remove(CLIP_APP);
    } else {
        let rows: Vec<Value> = list
            .iter()
            .flat_map(|c| [json!([1000, js::slice16(&c.id, 60)]), json!([1070, i32::from(c.shape)]), json!([1070, i32::from(c.show)])])
            .collect();
        xd.insert(CLIP_APP.into(), Value::Array(rows));
    }
    set_xd(e, xd)
}
/// `setClip(e, id, role, show)`.
pub fn set_clip(e: &Entity, id: &str, shape: bool, show: bool) -> Entity {
    let mut l: Vec<Clip> = clips_of(e).into_iter().filter(|c| c.id != id).collect();
    l.push(Clip { id: id.to_string(), shape, show });
    with_clips(e, &l)
}
/// `dropClip(e, id)`.
pub fn drop_clip(e: &Entity, id: &str) -> Entity {
    let l: Vec<Clip> = clips_of(e).into_iter().filter(|c| c.id != id).collect();
    with_clips(e, &l)
}
/// `newMaskId(taken)`: `CM` and 7 letters or digits; `random` is `Math.random`.
pub fn new_mask_id(taken: &[String], random: &mut dyn FnMut() -> f64) -> String {
    const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    loop {
        let mut s = String::from("CM");
        for _ in 0..7 {
            let i = (random() * A.len() as f64).floor();
            s.push(A.get(i as usize).map_or('?', |b| char::from(*b)));
        }
        if !taken.contains(&s) {
            return s;
        }
    }
}

/// A mask of a level.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub id: String,
    /// indices into the list given to [`plan_masks`]
    pub shapes: Vec<usize>,
    pub members: Vec<usize>,
    pub show: bool,
    pub depth: usize,
    pub parent: Option<String>,
    pub first: Option<usize>,
}
/// How one level's objects fall into masks.
#[derive(Clone, Debug)]
pub struct Plan {
    /// in the order the masks were first met
    pub masks: Vec<Mask>,
    in_mask: Vec<(usize, Vec<String>)>,
    shape_map: Vec<(usize, Vec<String>)>,
}
impl Plan {
    pub fn mask(&self, id: &str) -> Option<&Mask> {
        self.masks.iter().find(|m| m.id == id)
    }
    /// Every valid mask the object is a member of, outer first.
    pub fn chain(&self, e: usize) -> Vec<&Mask> {
        let ids = self.in_mask.iter().find(|(i, _)| *i == e).map_or(&[][..], |(_, v)| v.as_slice());
        let mut v: Vec<&Mask> = ids.iter().filter_map(|x| self.mask(x)).collect();
        v.sort_by_key(|m| m.depth);
        v
    }
    /// Valid masks the object is a shape of.
    pub fn shape_of(&self, e: usize) -> Vec<&Mask> {
        let ids = self.shape_map.iter().find(|(i, _)| *i == e).map_or(&[][..], |(_, v)| v.as_slice());
        ids.iter().filter_map(|x| self.mask(x)).collect()
    }
    /// The innermost mask the object is a member of (where it is drawn).
    pub fn level(&self, e: usize) -> Option<&Mask> {
        self.chain(e).last().copied()
    }
    pub fn is_shape(&self, e: usize) -> bool {
        self.shape_map.iter().any(|(i, _)| *i == e)
    }
}
fn push_to(map: &mut Vec<(usize, Vec<String>)>, k: usize, id: &str) {
    match map.iter_mut().find(|(i, _)| *i == k) {
        Some((_, v)) => v.push(id.to_string()),
        None => map.push((k, vec![id.to_string()])),
    }
}
/// `planMasks(list)`: group the objects of one level (one space, or one block's contents) into masks; None when none is in a mask.
pub fn plan_masks(list: &[&Entity]) -> Option<Plan> {
    let mut masks: Vec<Mask> = Vec::new();
    for (k, e) in list.iter().enumerate() {
        if !e.get("xd").and_then(|x| x.get(CLIP_APP)).is_some_and(|v| js::truthy(Some(v))) {
            continue;
        }
        for c in clips_of(e) {
            let at = match masks.iter().position(|m| m.id == c.id) {
                Some(p) => p,
                None => {
                    masks.push(Mask {
                        id: c.id.clone(),
                        shapes: Vec::new(),
                        members: Vec::new(),
                        show: false,
                        depth: 0,
                        parent: None,
                        first: None,
                    });
                    masks.len() - 1
                }
            };
            let Some(m) = masks.get_mut(at) else { continue };
            if c.shape {
                m.shapes.push(k);
                if c.show {
                    m.show = true;
                }
                if m.first.is_none() {
                    m.first = Some(k);
                }
            } else {
                m.members.push(k);
            }
        }
    }
    if masks.is_empty() {
        return None;
    }
    masks.retain(|m| !m.shapes.is_empty()); // no shape: not a mask, its members draw as they are
    if masks.is_empty() {
        return None;
    }
    // nesting: a mask whose shape is a member of another mask is inside it
    let mut in_mask: Vec<(usize, Vec<String>)> = Vec::new();
    for m in &masks {
        for e in &m.members {
            push_to(&mut in_mask, *e, &m.id);
        }
    }
    let ids: Vec<String> = masks.iter().map(|m| m.id.clone()).collect();
    let members_of = |masks: &[Mask], id: &str| masks.iter().find(|m| m.id == id).map_or(0, |m| m.members.len());
    let mut parents: Vec<Option<String>> = vec![None; masks.len()];
    for (mi, m) in masks.iter().enumerate() {
        for s in &m.shapes {
            let outer: Vec<&String> = in_mask
                .iter()
                .find(|(i, _)| i == s)
                .map_or(Vec::new(), |(_, v)| v.iter().filter(|x| **x != m.id && ids.contains(x)).collect());
            if let Some(first) = outer.first() {
                let mut best: &String = first;
                for x in outer.iter().skip(1) {
                    if members_of(&masks, x) < members_of(&masks, best) {
                        best = x;
                    }
                }
                if let Some(p) = parents.get_mut(mi) {
                    *p = Some(best.clone());
                }
                break; // the nearest one: the smallest set around this shape
            }
        }
    }
    for (m, p) in masks.iter_mut().zip(parents) {
        m.parent = p;
    }
    fn depth_of(masks: &[Mask], m: &Mask, seen: usize) -> usize {
        let Some(parent) = &m.parent else { return 0 };
        if seen > MAX_DEPTH {
            return 0;
        }
        masks.iter().find(|x| &x.id == parent).map_or(0, |p| 1 + depth_of(masks, p, seen + 1))
    }
    // one mask at a time: a mask whose chain is too deep loses its parent before the next depth is measured
    for i in 0..masks.len() {
        let Some(m) = masks.get(i) else { continue };
        let d = depth_of(&masks, m, 0);
        if let Some(m) = masks.get_mut(i) {
            m.depth = d;
            if d > MAX_DEPTH {
                m.parent = None;
            }
        }
    }
    let mut shape_map: Vec<(usize, Vec<String>)> = Vec::new();
    for m in &masks {
        for s in &m.shapes {
            push_to(&mut shape_map, *s, &m.id);
        }
    }
    Some(Plan { masks, in_mask, shape_map })
}

// ---- loops ------------------------------------------------------------------------------------------------------------

fn g(l: &[f64], i: usize) -> f64 {
    l.get(i).copied().unwrap_or(f64::NAN)
}
fn area2(l: &[f64]) -> f64 {
    let n = l.len();
    let mut a = 0.0;
    let mut i = 0;
    while i + 1 < n {
        let j = (i + 2) % n;
        a += g(l, i) * g(l, j + 1) - g(l, j) * g(l, i + 1);
        i += 2;
    }
    a
}
fn reverse(l: &[f64]) -> Vec<f64> {
    let mut o = Vec::with_capacity(l.len());
    let mut i = l.len() as i64 - 2;
    while i >= 0 {
        o.push(g(l, i as usize));
        o.push(g(l, i as usize + 1));
        i -= 2;
    }
    o
}
fn even_odd_in(l: &[f64], x: f64, y: f64) -> bool {
    let n = l.len();
    let mut c = false;
    let mut i = 0;
    let mut j = n.wrapping_sub(2);
    while i + 1 < n {
        let (xi, yi, xj, yj) = (g(l, i), g(l, i + 1), g(l, j), g(l, j + 1));
        if (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
        i += 2;
    }
    c
}
/// `normalizeLoops(perObject)`: rings oriented so that a non-zero fill is the union of the shapes with their holes cut out.
pub fn normalize_loops(per_object: &[Vec<Vec<f64>>]) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    for loops in per_object {
        let ls: Vec<&Vec<f64>> = loops.iter().filter(|l| l.len() >= 6).collect();
        for (i, li) in ls.iter().enumerate() {
            let mut depth = 0;
            for (j, lj) in ls.iter().enumerate() {
                if j != i && even_odd_in(lj, g(li, 0), g(li, 1)) && area2(lj).abs() > area2(li).abs() {
                    depth += 1;
                }
            }
            let ccw = area2(li) > 0.0;
            out.push(if (depth % 2 == 0) == ccw { (*li).clone() } else { reverse(li) });
        }
    }
    out
}
/// `pointInLoops(loops, x, y)`: non-zero winding test of rings from [`normalize_loops`].
pub fn point_in_loops(loops: &[Vec<f64>], x: f64, y: f64) -> bool {
    let mut w = 0i64;
    for l in loops {
        let n = l.len();
        let mut i = 0;
        while i + 1 < n {
            let j = (i + 2) % n;
            let (x0, y0, x1, y1) = (g(l, i), g(l, i + 1), g(l, j), g(l, j + 1));
            if y0 <= y {
                if y1 > y && (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0) > 0.0 {
                    w += 1;
                }
            } else if y1 <= y && (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0) < 0.0 {
                w -= 1;
            }
            i += 2;
        }
    }
    w != 0
}
/// `loopsPathD(loops, f)`: an SVG path of the rings; `f` formats a number (the JavaScript default is `+n.toFixed(4)`).
pub fn loops_path_d(loops: &[Vec<f64>], f: &dyn Fn(f64) -> String) -> String {
    let mut out = String::new();
    for l in loops.iter().filter(|l| l.len() >= 6) {
        out.push_str(&format!("M{} {}", f(g(l, 0)), f(g(l, 1))));
        let mut i = 2;
        while i + 1 < l.len() {
            out.push_str(&format!("L{} {}", f(g(l, i)), f(g(l, i + 1))));
            i += 2;
        }
        out.push('Z');
    }
    out
}
/// The default number format of `loopsPathD`: `+n.toFixed(4)`.
pub fn fixed4(n: f64) -> String {
    if !n.is_finite() || n.abs() >= 1e21 {
        return js::num_to_string(n);
    }
    let v: f64 = format!("{n:.4}").parse().unwrap_or(n);
    js::num_to_string(if v == 0.0 { 0.0 } else { v })
}
/// `loopsBox(loops)` → (x0, y0, x1, y1).
pub fn loops_box(loops: &[Vec<f64>]) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in loops {
        let mut i = 0;
        while i + 1 < l.len() {
            let (x, y) = (g(l, i), g(l, i + 1));
            if x < x0 {
                x0 = x;
            }
            if x > x1 {
                x1 = x;
            }
            if y < y0 {
                y0 = y;
            }
            if y > y1 {
                y1 = y;
            }
            i += 2;
        }
    }
    (x0, y0, x1, y1)
}
