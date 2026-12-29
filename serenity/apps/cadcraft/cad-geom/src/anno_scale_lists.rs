//! anno-scale-cad.js (CadCraft 0.17.0), the rest of the file after the part `anno_scale_cad.rs` holds: changing the
//! drawing's annotation scale (`setAnnoScale`), an object's list of annotation scales (ORS.26: `e.asl`), "show all", what a
//! viewport or the model shows ([`anno_view`], [`anno_hidden`]), the paper size of an annotative object, and what a new
//! dimension takes from an annotative dimension style.
//!
//! The page-wide flag `annoMulti` (set once a drawing has used scale lists or switched "show all" off) is an [`AnnoMulti`] the
//! caller keeps. The JS keeps two weak caches (`curCache`, `sized`): not kept here (pure recomputation, same results).
//! `viewportScale` needs the sheet scale rule of cc-io-cad and is in cc-engine (`anno_viewport.rs`); `annoTextHeight`
//! stands on office-cad.js (the office standard), which has no Rust form yet.

use crate::anno_scale_cad::{anno_scale_of, is_anno_type, is_annotative, valid_ratio};
use crate::units::mm_per_drawing_unit;
use cc_cad::doc::DIM_DEFAULTS;
use cc_cad::entity::{Entity, Obj, num};
use cc_cad::{Doc, DocError, MODEL, js};
use serde_json::Value;

/// `MAX_OBJECT_SCALES`
pub const MAX_OBJECT_SCALES: usize = 32;

/// `annoMulti`: "set when a drawing in this page has used scale lists or switched show all off".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnoMulti {
    pub on: bool,
}
impl AnnoMulti {
    /// `noteAnnoMulti()`
    pub fn note(&mut self) {
        self.on = true;
    }
}

/// `sameScale(a, b)`
pub fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * js::max(a.abs(), b.abs())
}
fn same_v(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| same_scale(a, b))
}
fn rescale(size: Option<f64>, from: f64, to: f64) -> f64 {
    match size {
        Some(s) if s.is_finite() && valid_ratio(from) && valid_ratio(to) => js::round(s * to / from * 1e9) / 1e9,
        _ => f64::NAN,
    }
}
fn as_of(e: &Entity, fallback: f64) -> f64 {
    match e.extra.get("as").and_then(Value::as_f64) {
        Some(a) if valid_ratio(a) => a,
        _ => fallback,
    }
}
fn unit_mm(doc: &Doc) -> f64 {
    let lunits = doc.meta.get("lunits").and_then(Value::as_f64).unwrap_or(2.0);
    let units = doc.meta.get("units").and_then(Value::as_str).unwrap_or("");
    mm_per_drawing_unit(lunits, units).filter(|v| *v != 0.0).unwrap_or(1.0)
}
/// `a === b` for the values a key can hold.
fn same_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// `cleanScaleList(list)`: clean, sorted, unique, at most [`MAX_OBJECT_SCALES`]; None when it holds nothing usable.
pub fn clean_scale_list(list: Option<&Value>) -> Option<Vec<f64>> {
    let mut out: Vec<f64> = Vec::new();
    if let Some(Value::Array(a)) = list {
        for v in a {
            if let Some(n) = v.as_f64().filter(|n| valid_ratio(*n))
                && !out.iter().any(|x| same_scale(*x, n))
            {
                out.push(n);
            }
        }
    }
    out.sort_by(f64::total_cmp);
    if out.is_empty() {
        return None;
    }
    out.truncate(MAX_OBJECT_SCALES);
    Some(out)
}
/// `scaleListOf(doc, e)`: the annotation scales an annotative object supports.
pub fn scale_list_of(doc: &Doc, e: &Entity) -> Vec<f64> {
    if !is_annotative(e) || !is_anno_type(e) {
        return Vec::new();
    }
    let own = as_of(e, anno_scale_of(doc));
    let mut l = clean_scale_list(e.extra.get("asl")).unwrap_or_default();
    if !l.iter().any(|n| same_scale(*n, own)) {
        l.push(own);
    }
    l.sort_by(f64::total_cmp);
    l
}
/// `listsScale(doc, e, n)`
pub fn lists_scale(doc: &Doc, e: &Entity, n: f64) -> bool {
    scale_list_of(doc, e).iter().any(|x| same_scale(*x, n))
}
/// `annoShowAll(doc)`: `meta.annoAll !== false`
pub fn anno_show_all(doc: &Doc) -> bool {
    doc.meta.get("annoAll") != Some(&Value::Bool(false))
}

/// `resized(e, from, to)`: the object sized for another annotation scale (text: height and wrap width; a dimension: its overall scale).
pub fn resized(e: &Entity, from: f64, to: f64) -> Entity {
    let mut o = e.to_obj();
    if e.typ() == "text" {
        let h = rescale(o.get("h").and_then(Value::as_f64), from, to);
        o.insert("h".into(), num(h));
        if let Some(ww) = o.get("ww").and_then(Value::as_f64).filter(|w| *w > 0.0) {
            o.insert("ww".into(), num(rescale(Some(ww), from, to)));
        }
    } else {
        let mut st = o.get("st").and_then(Value::as_object).cloned().unwrap_or_default();
        let dflt = DIM_DEFAULTS.iter().find(|(k, _)| *k == "scale").map_or(1.0, |(_, v)| *v);
        let sc =
            st.get("scale").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(if dflt == 0.0 { 1.0 } else { dflt });
        st.insert("scale".into(), num(rescale(Some(sc), from, to)));
        o.insert("st".into(), Value::Object(st));
        o.remove("block");
    }
    Entity::from_value(&Value::Object(o))
}

/// What `setAnnoScale` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SetAnno {
    /// `{ error: 'scale' }`
    Scale,
    Done {
        changed: usize,
        from: f64,
        to: f64,
    },
}
/// `setAnnoScale(doc, to)`: every annotative object resized by new ÷ old, in one undo step ('ANNOSCALE').
pub fn set_anno_scale(doc: &mut Doc, to: f64) -> Result<SetAnno, DocError> {
    if !valid_ratio(to) {
        return Ok(SetAnno::Scale);
    }
    let cur = anno_scale_of(doc);
    let list: Vec<Entity> = crate::anno_scale_cad::annotatives(doc).into_iter().cloned().collect();
    let mut changed = 0usize;
    doc.change("ANNOSCALE", |doc| {
        for e in &list {
            if let Some(a) = e.extra.get("asl").and_then(Value::as_array)
                && !a.iter().any(|n| same_v(n, to))
            {
                continue;
            }
            let from = as_of(e, cur);
            let mut n = if from == to { e.clone() } else { resized(e, from, to) };
            if to != 1.0 || e.extra.get("asl").is_some_and(Value::is_array) {
                n.extra.insert("as".into(), num(to));
            } else {
                n.extra.remove("as");
            }
            if from == to && same_value(e.extra.get("as"), n.extra.get("as")) {
                continue;
            }
            if let Some(id) = e.id {
                doc.update_in(id, n, MODEL)?;
            }
            if from != to {
                changed += 1;
            }
        }
        if !doc.meta.get("annoScale").is_some_and(|v| v.as_f64() == Some(to)) {
            let mut p = Obj::new();
            p.insert("annoScale".into(), num(to));
            doc.set_meta(&p)?;
        }
        Ok(())
    })?;
    Ok(SetAnno::Done { changed, from: cur, to })
}

/// `paperSizeOf(doc, e)`: an annotative object's size on paper, mm (text height; a dimension's text height).
pub fn paper_size_of(doc: &Doc, e: &Entity) -> Option<f64> {
    if !is_annotative(e) || !is_anno_type(e) {
        return None;
    }
    let s = as_of(e, anno_scale_of(doc));
    let get = |o: Option<&Obj>, k: &str, d: f64| match o.and_then(|o| o.get(k)) {
        Some(v) => js::to_number(v),
        None => d,
    };
    if e.typ() == "text" {
        let h = e.to_obj().get("h").map_or(f64::NAN, js::to_number);
        return Some(h * unit_mm(doc) / s);
    }
    let st = e.to_obj().get("st").and_then(Value::as_object).cloned();
    let dflt = |k: &str| DIM_DEFAULTS.iter().find(|(n, _)| *n == k).map_or(f64::NAN, |(_, v)| *v);
    let txt = get(st.as_ref(), "txt", dflt("txt"));
    let sc = get(st.as_ref(), "scale", dflt("scale"));
    let sc = if sc == 0.0 || sc.is_nan() { 1.0 } else { sc };
    Some(txt * sc * unit_mm(doc) / s)
}

/// What `addObjectScale` / `removeObjectScale` answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScaleEdit {
    /// `{ error: 'scale' }`
    Scale,
    /// `full` (add) / `last` (remove) are in `other`.
    Done { changed: usize, refused: usize, other: usize },
}
fn with_list(e: &Entity, own: f64, list: &[f64]) -> Entity {
    let mut n = e.clone();
    n.extra.insert("as".into(), num(own));
    n.extra.insert("asl".into(), Value::Array(list.iter().map(|x| num(*x)).collect()));
    n
}
/// `addObjectScale(doc, ids, n)`: add a scale to the lists of annotative text and dimensions among `ids` ('OBJECTSCALE').
pub fn add_object_scale(doc: &mut Doc, multi: &mut AnnoMulti, ids: &[u64], n: f64) -> Result<ScaleEdit, DocError> {
    if !valid_ratio(n) {
        return Ok(ScaleEdit::Scale);
    }
    let (mut changed, mut refused, mut full) = (0usize, 0usize, 0usize);
    doc.change("OBJECTSCALE", |doc| {
        for id in ids {
            let Some(e) = doc.get(*id).cloned() else {
                refused += 1;
                continue;
            };
            if !is_annotative(&e) || !is_anno_type(&e) {
                refused += 1;
                continue;
            }
            let list = scale_list_of(doc, &e);
            let own = as_of(&e, anno_scale_of(doc));
            if list.iter().any(|x| same_scale(*x, n)) {
                if !e.extra.get("asl").is_some_and(Value::is_array) {
                    doc.update(*id, with_list(&e, own, &list))?;
                }
                continue;
            }
            if list.len() >= MAX_OBJECT_SCALES {
                full += 1;
                continue;
            }
            let mut l = list;
            l.push(n);
            l.sort_by(f64::total_cmp);
            doc.update(*id, with_list(&e, own, &l))?;
            changed += 1;
        }
        Ok(())
    })?;
    if changed > 0 {
        multi.note();
    }
    Ok(ScaleEdit::Done { changed, refused, other: full })
}
/// `removeObjectScale(doc, ids, n)`: take a scale off the lists. The last scale stays; taking off the one an object is sized
/// for sizes it for the nearest one left.
pub fn remove_object_scale(doc: &mut Doc, multi: &mut AnnoMulti, ids: &[u64], n: f64) -> Result<ScaleEdit, DocError> {
    if !valid_ratio(n) {
        return Ok(ScaleEdit::Scale);
    }
    let (mut changed, mut refused, mut last) = (0usize, 0usize, 0usize);
    doc.change("OBJECTSCALE", |doc| {
        for id in ids {
            let Some(e) = doc.get(*id).cloned() else {
                refused += 1;
                continue;
            };
            if !is_annotative(&e) || !is_anno_type(&e) {
                refused += 1;
                continue;
            }
            let list = scale_list_of(doc, &e);
            if !list.iter().any(|x| same_scale(*x, n)) {
                continue;
            }
            if list.len() < 2 {
                last += 1;
                continue;
            }
            let rest: Vec<f64> = list.iter().copied().filter(|x| !same_scale(*x, n)).collect();
            let own = as_of(&e, anno_scale_of(doc));
            let mut next = with_list(&e, own, &rest);
            if same_scale(own, n)
                && let Some(first) = rest.first().copied()
            {
                let to = rest.iter().copied().fold(first, |b, x| if (x / n).ln().abs() < (b / n).ln().abs() { x } else { b });
                let mut r = resized(&e, own, to);
                r.extra.insert("asl".into(), Value::Array(rest.iter().map(|x| num(*x)).collect()));
                r.extra.insert("as".into(), num(to));
                next = r;
            }
            doc.update(*id, next)?;
            changed += 1;
        }
        Ok(())
    })?;
    if changed > 0 {
        multi.note();
    }
    Ok(ScaleEdit::Done { changed, refused, other: last })
}
/// `setAnnoShowAll(doc, on)`: Ok(true) when it changed, Ok(false) when it was already so.
pub fn set_anno_show_all(doc: &mut Doc, multi: &mut AnnoMulti, on: bool) -> Result<bool, DocError> {
    if anno_show_all(doc) == on {
        return Ok(false);
    }
    doc.change("ANNOALLVISIBLE", |doc| {
        let mut p = Obj::new();
        // `annoAll: undefined` in the JS: the key is cleared
        p.insert("annoAll".into(), if on { Value::Null } else { Value::Bool(false) });
        doc.set_meta(&p)
    })?;
    multi.note();
    Ok(true)
}

/// `annoHidden(doc, e)`: is an annotative object left out of the MODEL at the drawing's annotation scale ("show all" off, scale
/// not in its list)?
pub fn anno_hidden(doc: &Doc, multi: &AnnoMulti, e: &Entity) -> bool {
    if !multi.on || !is_annotative(e) || anno_show_all(doc) || !is_anno_type(e) {
        return false;
    }
    let Some(id) = e.id else { return false };
    if doc.space_map(MODEL).and_then(|m| m.get(&id)) != Some(e) {
        return false;
    }
    !lists_scale(doc, e, anno_scale_of(doc))
}

/// `annoVpKey(vp)`: what a viewport carries for [`anno_view`] (None while no drawing uses scale lists).
pub fn anno_vp_key(multi: &AnnoMulti, id: Option<u64>, s: f64) -> Option<(u64, f64)> {
    match id {
        Some(id) if multi.on && s > 0.0 => Some((id, s)),
        _ => None,
    }
}
/// One edit as `annoHook` sees it: `meta` is true for a setting change, `after` the new object (or the settings).
pub struct HookOp<'a> {
    pub meta: bool,
    pub after: Option<&'a Obj>,
}
/// `annoHook(doc, ops)`: an edit that brings in an object with a scale list (a paste, Studio Live) turns the rule on.
pub fn anno_hook(multi: &mut AnnoMulti, ops: &[HookOp]) {
    if multi.on {
        return;
    }
    for op in ops {
        let Some(a) = op.after else { continue };
        if a.get("asl").is_some_and(Value::is_array) || (op.meta && a.get("annoAll") == Some(&Value::Bool(false))) {
            multi.on = true;
            return;
        }
    }
}

/// What [`AnnoView::show`] says about an object.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// as it is
    Same,
    /// a copy sized for the viewport's scale
    Resized(Box<Entity>),
    /// not shown
    Hidden,
}
/// `annoView(doc, frozen)`'s function.
pub struct AnnoView<'a> {
    doc: &'a Doc,
    cur: f64,
    /// Some(n): through a viewport at scale 1:n · None: the model itself
    viewport: Option<f64>,
    all: bool,
}
impl AnnoView<'_> {
    pub fn show(&self, e: &Entity) -> Shown {
        if let Some(n) = self.viewport {
            if !is_annotative(e) || !is_anno_type(e) {
                return Shown::Same;
            }
            let own = as_of(e, self.cur);
            if same_scale(own, n) {
                return Shown::Same;
            }
            if clean_scale_list(e.extra.get("asl")).is_some_and(|l| l.iter().any(|x| same_scale(*x, n))) {
                return Shown::Resized(Box::new(resized(e, own, n)));
            }
            return if self.all { Shown::Same } else { Shown::Hidden };
        }
        let in_model = e.id.is_some_and(|id| self.doc.space_map(MODEL).and_then(|m| m.get(&id)) == Some(e));
        if is_annotative(e) && is_anno_type(e) && in_model && !lists_scale(self.doc, e, self.cur) { Shown::Hidden } else { Shown::Same }
    }
}
/// `annoView(doc, frozen)`: how the top-level objects of the model show, through a viewport (`frozen` = the id and scale
/// `annoVpKey` gave; `viewport_scale(id, s)` is `viewportScale`) or in the model itself. None when nothing changes.
pub fn anno_view<'a>(
    doc: &'a Doc,
    multi: &AnnoMulti,
    frozen: Option<(u64, f64)>,
    viewport_scale: &dyn Fn(u64, f64) -> Option<f64>,
) -> Option<AnnoView<'a>> {
    if !multi.on {
        return None;
    }
    let all = anno_show_all(doc);
    let cur = anno_scale_of(doc);
    if let Some((id, s)) = frozen {
        let n = viewport_scale(id, s).filter(|n| valid_ratio(*n))?;
        return Some(AnnoView { doc, cur, viewport: Some(n), all });
    }
    if all {
        return None;
    }
    Some(AnnoView { doc, cur, viewport: None, all })
}

/// `newDimAnno(doc, st)`: what a NEW dimension takes from the current dimension style when that style is annotative (`st.ann`):
/// the flag, the scale it is sized for, and an overall scale of (the style's scale × the annotation scale). Empty when not annotative.
pub fn new_dim_anno(doc: &Doc, st: &Obj) -> Obj {
    let mut out = Obj::new();
    if !js::truthy(st.get("ann")) {
        return out;
    }
    out.insert("ann".into(), Value::Bool(true));
    let s = anno_scale_of(doc);
    if s != 1.0 {
        out.insert("as".into(), num(s));
    }
    let base = st.get("scale").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0);
    let mut st2 = st.clone();
    st2.insert("scale".into(), num(base * s));
    out.insert("st".into(), Value::Object(st2));
    out
}
