//! linetypes.js: linetypes and lineweights. A layer has `linetype` ('Continuous' by default) and `lineweight` (mm;
//! -3 default); an object may have `lt` (a name or 'ByBlock'; absent = by layer), `lw` (mm, -2 by block, -3 default)
//! and `lts` (its own linetype scale). `doc.linetypes` holds a file's patterns; `meta.ltscale` is LTSCALE.
//!
//! CadCraft 0.14.0 added to linetypes.js, and it is here under the same names: the dashes of a pattern centred on each
//! run as AutoCAD lays a linetype out ([`dash_spans`], [`dash_laid`], [`point_on`]), and the shapes and texts of a
//! complex linetype ([`LtShape`], [`clean_lt_shapes`], [`lt_shape_strokes`], [`shapes_of`], [`shape_marks`]). The
//! display walk still cuts its dashes with [`dash_prims`], the 0.12.1 layout: the drawing keeps no shapes yet
//! (`cc_cad::doc::Linetype` is name, description and pattern), and the change of every dashed line on screen and paper
//! belongs with the walk's own 0.14.0 changes.

#[allow(unused_imports)]
use cc_cad::entity::Entity;
use cc_cad::omap::OMap;
use cc_cad::{Doc, Layer, js};
use serde_json::Value;

use crate::jsmath::JsMath;

/// A layer table (doc.layers, or a viewport's overridden copy).
pub type Layers = OMap<String, Layer>;

use crate::geom::{PI, Prim};
use crate::hatch::hatch_is_metric_doc;

const BASE: [(&str, &[f64]); 8] = [
    ("DASHED", &[0.5, -0.25]),
    ("HIDDEN", &[0.25, -0.125]),
    ("CENTER", &[1.25, -0.25, 0.25, -0.25]),
    ("PHANTOM", &[1.25, -0.25, 0.25, -0.25, 0.25, -0.25]),
    ("DOT", &[0.0, -0.25]),
    ("DASHDOT", &[0.5, -0.25, 0.0, -0.25]),
    ("BORDER", &[0.5, -0.25, 0.5, -0.25, 0.0, -0.25]),
    ("DIVIDE", &[0.5, -0.25, 0.0, -0.25, 0.0, -0.25]),
];
pub const LINEWEIGHTS: [f64; 24] =
    [0.0, 0.05, 0.09, 0.13, 0.15, 0.18, 0.2, 0.25, 0.3, 0.35, 0.4, 0.5, 0.53, 0.6, 0.7, 0.8, 0.9, 1.0, 1.06, 1.2, 1.4, 1.58, 2.0, 2.11];
pub const DEFAULT_LW: f64 = 0.25;
const MAX_DASHES: f64 = 20000.0;

/// The standard linetype (inches) by upper-case name: NAME, NAME2 (half size), NAMEX2 (double size).
pub fn standard(name: &str) -> Option<Vec<f64>> {
    for (n, pat) in BASE {
        if name == n {
            return Some(pat.to_vec());
        }
        if name.strip_prefix(n) == Some("2") {
            return Some(pat.iter().map(|v| v * 0.5).collect());
        }
        if name.strip_prefix(n) == Some("X2") {
            return Some(pat.iter().map(|v| v * 2.0).collect());
        }
    }
    None
}
/// Every standard name in the JS order.
pub fn standard_names() -> Vec<String> {
    BASE.iter().flat_map(|(n, _)| [n.to_string(), format!("{n}2"), format!("{n}X2")]).collect()
}

/// `linetypeNames(doc)`: Continuous, the drawing's own linetypes, then the standard ones a name of the drawing does
/// not already spell (names compare without case).
pub fn linetype_names(doc: &Doc) -> Vec<String> {
    let mut out = vec!["Continuous".to_string()];
    for n in doc.linetypes.keys() {
        if !out.iter().any(|x| x.to_uppercase() == n.to_uppercase()) {
            out.push(n.clone());
        }
    }
    for n in standard_names() {
        if !out.iter().any(|x| x.to_uppercase() == n) {
            out.push(n);
        }
    }
    out
}

fn is_cont(n: Option<&str>) -> bool {
    n.is_none_or(|s| s.is_empty() || s.eq_ignore_ascii_case("continuous"))
}
fn is_by_layer(n: Option<&str>) -> bool {
    n.is_none_or(|s| s.eq_ignore_ascii_case("bylayer"))
}
fn is_by_block(n: Option<&str>) -> bool {
    n.is_some_and(|s| s.eq_ignore_ascii_case("byblock"))
}

fn usable(p: &[f64]) -> bool {
    p.len() >= 2 && p.iter().all(|v| v.is_finite()) && p.iter().fold(0.0, |s, v| s + v.abs()) > 1e-12 && p.iter().any(|v| *v < 0.0)
}

/// The dash pattern of a linetype in drawing units, or None when it draws continuous.
pub fn pattern_of(doc: &Doc, name: Option<&str>) -> Option<Vec<f64>> {
    if is_cont(name) || is_by_layer(name) || is_by_block(name) {
        return None;
    }
    let name = name.unwrap_or("");
    let up = name.to_uppercase();
    let own = doc.linetypes.get(name).or_else(|| doc.linetypes.values().find(|l| l.name.to_uppercase() == up));
    if let Some(o) = own {
        return usable(&o.pattern).then(|| o.pattern.clone());
    }
    let std = standard(&up)?;
    Some(if hatch_is_metric_doc(None, doc) { std.iter().map(|v| v * 25.4).collect() } else { std })
}

/// The linetype an object draws with: its own, its block's (ByBlock), or its layer's.
pub fn resolve_lt(layers: &Layers, e: &Entity, by_block: Option<&str>, parent_layer: Option<&str>) -> String {
    let mut n: Option<String> = e.lt.clone().flatten();
    if is_by_block(n.as_deref()) {
        n = Some(by_block.unwrap_or("Continuous").to_string());
    }
    if is_by_layer(n.as_deref()) {
        let ln = match (e.layer.as_deref(), parent_layer) {
            (Some("0"), Some(p)) if !p.is_empty() => p,
            (l, _) => l.unwrap_or(""),
        };
        n = Some(layers.get(ln).and_then(|l| l.linetype.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Continuous".into()));
    }
    n.unwrap_or_else(|| "Continuous".into())
}

/// The lineweight an object draws with (mm; -3 = the default): its own, its block's, or its layer's.
pub fn resolve_lw(layers: &Layers, e: &Entity, by_block: Option<f64>, parent_layer: Option<&str>) -> f64 {
    let mut w: Option<f64> = e.lw.flatten();
    if w == Some(-2.0) {
        w = Some(by_block.unwrap_or(-3.0));
    }
    if w.is_none() || w == Some(-1.0) {
        let ln = match (e.layer.as_deref(), parent_layer) {
            (Some("0"), Some(p)) if !p.is_empty() => p,
            (l, _) => l.unwrap_or(""),
        };
        w = Some(layers.get(ln).and_then(|l| l.lineweight).unwrap_or(-3.0));
    }
    w.filter(|x| x.is_finite()).unwrap_or(-3.0)
}

fn sweep(q: &Prim) -> f64 {
    let mut d = q.a1 - q.a0;
    let mut guard = 0;
    while d <= 0.0 && guard < 1_000_000 {
        d += 2.0 * PI;
        guard += 1;
    }
    d
}
/// The part [f0, f1] (fractions of its length) of one primitive.
pub fn piece(q: &Prim, f0: f64, f1: f64) -> Prim {
    if q.is_l() {
        return Prim::l(q.x1 + (q.x2 - q.x1) * f0, q.y1 + (q.y2 - q.y1) * f0, q.x1 + (q.x2 - q.x1) * f1, q.y1 + (q.y2 - q.y1) * f1);
    }
    let sw = sweep(q);
    if q.rev() {
        let b0 = q.a1 - sw * f1;
        let b1 = q.a1 - sw * f0;
        return Prim { a0: b0, a1: b1, ..*q };
    }
    Prim { a0: q.a0 + sw * f0, a1: q.a0 + sw * f1, ..*q }
}

fn plen(q: &Prim) -> f64 {
    if q.is_l() { js::hypot(q.x2 - q.x1, q.y2 - q.y1) } else { q.r * sweep(q).abs() }
}

/// About how many pieces [`dash_prims`] makes of `prims` (pattern elements × periods along their length).
pub fn dash_count(prims: &[Prim], pattern: &[f64], scale: f64) -> f64 {
    let period = pattern.iter().fold(0.0, |s, v| s + (v * scale).abs());
    if !(period > 1e-12) {
        return 0.0;
    }
    prims.iter().fold(0.0, |s, q| s + plen(q)) / period * crate::geom::f(pattern.len())
}

/// Dashes of primitives (the pattern runs on along a run of primitives), or the primitives as they are when the
/// pattern is too fine to show.
pub fn dash_prims(prims: &[Prim], pattern: Option<&[f64]>, scale: f64) -> Vec<Prim> {
    let Some(pattern) = pattern else { return prims.to_vec() };
    if !(scale > 0.0) || pattern.is_empty() {
        return prims.to_vec();
    }
    let pp: Vec<f64> = pattern.iter().map(|v| v * scale).collect();
    let period = pp.iter().fold(0.0, |s, v| s + v.abs());
    if !(period > 1e-12) {
        return prims.to_vec();
    }
    let total = prims.iter().fold(0.0, |s, q| s + plen(q));
    if total / period * crate::geom::f(pp.len()) > MAX_DASHES {
        return prims.to_vec();
    }
    let dot = period * 0.01;
    let n = pp.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    let at = |i: usize| pp.get(i).copied().unwrap_or(0.0);
    let mut left = at(0).abs();
    for q in prims {
        let len = plen(q);
        let mut s = 0.0;
        while s < len - 1e-12 {
            let v = at(i);
            let step = js::min(left, len - s);
            if v > 0.0 {
                out.push(piece(q, s / len, (s + step) / len));
            } else if v == 0.0 && left == v.abs() {
                out.push(piece(q, s / len, js::min(len, s + dot) / len));
            }
            s += step;
            left -= step;
            if left <= 1e-12 {
                i = (i + 1) % n;
                left = at(i).abs();
                if left == 0.0 {
                    if at(i) == 0.0 && s < len - 1e-12 {
                        out.push(piece(q, s / len, js::min(len, s + dot) / len));
                    }
                    i = (i + 1) % n;
                    left = at(i).abs();
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// CadCraft 0.14.0: dashes centred on each run

/// A dash [`dash_spans`] lays out: the part [f0, f1] (fractions of its length) of primitive `i`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub i: usize,
    pub f0: f64,
    pub f1: f64,
}

/// Where pattern element `el` ends: at fraction `f` of primitive `i`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanMark {
    pub el: usize,
    pub i: usize,
    pub f: f64,
}

/// `dashSpans(lens, pattern, scale, { each, at, marks })`: where the dashes of a pattern fall on runs of lines, as
/// AutoCAD lays a linetype out. A run of length L holds k = floor(L / period) whole patterns, centred on it: it starts
/// and ends in the middle of the pattern's first dash, each end longer by half of what is left over
/// ((L − k·period) / 2), so both ends look alike and a line always begins and ends with a dash. A run shorter than one
/// pattern is drawn whole.
///
/// - `lens`: the length of each primitive, in order
/// - `each`: every primitive is a run of its own (a polyline without linetype generation), else they are one run
/// - `at`: the pattern elements whose ends are wanted (those that carry a shape or a text); they are added to `marks`
///
/// → the dashes in order, or None when the pattern is not drawn (none, or too fine to see: more than 20,000 pieces).
pub fn dash_spans(
    lens: &[f64],
    pattern: Option<&[f64]>,
    scale: f64,
    each: bool,
    at: &[usize],
    marks: &mut Vec<SpanMark>,
) -> Option<Vec<Span>> {
    let pattern = pattern?;
    if !(scale > 0.0) {
        return None;
    }
    let p: Vec<f64> = pattern.iter().map(|v| v * scale).collect();
    let n = p.len();
    let period = p.iter().fold(0.0, |s, v| s + v.abs());
    if !(period > 1e-12) {
        return None;
    }
    let mut total = 0.0;
    for l in lens {
        if *l > 0.0 {
            total += *l;
        }
    }
    if total / period * crate::geom::f(n) > MAX_DASHES {
        return None; // too fine to see: drawn continuous
    }
    let mut lay = Lay { lens, p: &p, at, dot: period * 0.01, eps: period * 1e-9, period, out: Vec::new(), marks };
    if each {
        for (i, l) in lens.iter().enumerate() {
            if *l > 0.0 {
                lay.run(i, i.saturating_add(1), *l);
            }
        }
    } else {
        lay.run(0, lens.len(), total);
    }
    Some(lay.out)
}

/// The state of one [`dash_spans`] call (the reference's closures `put`, `run`, `adv` and `go`).
struct Lay<'a> {
    lens: &'a [f64],
    p: &'a [f64],
    at: &'a [usize],
    dot: f64,
    eps: f64,
    period: f64,
    out: Vec<Span>,
    marks: &'a mut Vec<SpanMark>,
}

/// The pen of one run: the primitive it is on and how far along it.
struct Pen {
    i: usize,
    s: f64,
    to: usize,
    /// the last primitive of the run that has a length
    last: Option<usize>,
}

impl Lay<'_> {
    fn len(&self, i: usize) -> f64 {
        self.lens.get(i).copied().unwrap_or(0.0)
    }
    /// A dash that follows a dash is one dash.
    fn put(&mut self, i: usize, f0: f64, f1: f64) {
        if let Some(b) = self.out.last_mut()
            && b.i == i
            && (b.f1 - f0).abs() < 1e-9
            && f1 > f0
        {
            b.f1 = f1;
            return;
        }
        self.out.push(Span { i, f0, f1 });
    }
    /// Move the pen on to the next primitive that has length left.
    fn adv(&self, pen: &mut Pen) {
        while pen.i < pen.to && (!(self.len(pen.i) > 0.0) || pen.s >= self.len(pen.i) - self.eps) {
            pen.i = pen.i.saturating_add(1);
            pen.s = 0.0;
        }
    }
    /// One pattern element of length `len`: drawn or skipped, and its end marked when it is asked for.
    fn go(&mut self, pen: &mut Pen, el: usize, len: f64, draw: bool, mark: bool) {
        if len <= self.eps {
            // a dot
            self.adv(pen);
            if draw && pen.i < pen.to {
                let l = self.len(pen.i);
                self.out.push(Span { i: pen.i, f0: pen.s / l, f1: js::min(l, pen.s + self.dot) / l });
            } else if draw && let Some(last) = pen.last {
                self.out.push(Span { i: last, f0: js::max(0.0, 1.0 - self.dot / self.len(last)), f1: 1.0 });
            }
        }
        let mut left = len;
        while left > self.eps {
            self.adv(pen);
            if pen.i >= pen.to {
                break;
            }
            let l = self.len(pen.i);
            let step = js::min(left, l - pen.s);
            if draw {
                self.put(pen.i, pen.s / l, (pen.s + step) / l);
            }
            pen.s += step;
            left -= step;
        }
        if mark && self.at.contains(&el) {
            if pen.i < pen.to {
                self.marks.push(SpanMark { el, i: pen.i, f: js::min(1.0, pen.s / self.len(pen.i)) });
            } else if let Some(last) = pen.last {
                self.marks.push(SpanMark { el, i: last, f: 1.0 });
            }
        }
    }
    /// The primitives [from, to) are one run of length `l`.
    fn run(&mut self, from: usize, to: usize, l: f64) {
        let k = (l / self.period + 1e-9).floor();
        if !(k >= 1.0) {
            for i in from..to {
                if self.len(i) > 0.0 {
                    self.out.push(Span { i, f0: 0.0, f1: 1.0 });
                }
            }
            return;
        }
        let p0 = self.p.first().copied().unwrap_or(0.0);
        let half = p0.abs() / 2.0 + js::max(0.0, (l - k * self.period) / 2.0);
        let mut pen = Pen { i: from, s: 0.0, to, last: (from..to).rev().find(|j| self.len(*j) > 0.0) };
        self.go(&mut pen, 0, half, p0 >= 0.0, true);
        // k is at most 20,000 / the pattern's elements (the "too fine to see" test above)
        let mut j = 0.0;
        while j < k {
            for el in 1..self.p.len() {
                let v = self.p.get(el).copied().unwrap_or(0.0);
                self.go(&mut pen, el, v.abs(), v >= 0.0, true);
            }
            let closing = j == k - 1.0;
            self.go(&mut pen, 0, if closing { half } else { p0.abs() }, p0 >= 0.0, !closing);
            j += 1.0;
        }
    }
}

/// Where a pattern element ends on the drawing: the point and the direction (radians) the line runs there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub el: usize,
    pub x: f64,
    pub y: f64,
    pub a: f64,
}

/// `pointOn(q, f)`: the point at fraction `f` of a primitive and the direction (radians) it runs there → (x, y, a).
pub fn point_on(q: &Prim, f: f64) -> (f64, f64, f64) {
    if q.is_l() {
        return (q.x1 + (q.x2 - q.x1) * f, q.y1 + (q.y2 - q.y1) * f, (q.y2 - q.y1).jatan2(q.x2 - q.x1));
    }
    let sw = sweep(q);
    let ang = if q.rev() { q.a1 - sw * f } else { q.a0 + sw * f };
    (q.cx + q.r * ang.jcos(), q.cy + q.r * ang.jsin(), ang + if q.rev() { -PI / 2.0 } else { PI / 2.0 })
}

/// 0.14.0's `dashPrims(prims, pattern, scale, { each, at, marks })`: the dashes of primitives laid out as
/// [`dash_spans`] says (`each`: every primitive its own run), and for the pattern elements in `at` where each one ends
/// and the direction the line runs there. The primitives as they are when the pattern is not drawn.
pub fn dash_laid(prims: &[Prim], pattern: Option<&[f64]>, scale: f64, each: bool, at: &[usize]) -> (Vec<Prim>, Vec<Mark>) {
    let lens: Vec<f64> = prims.iter().map(plen).collect();
    let mut found = Vec::new();
    let Some(sp) = dash_spans(&lens, pattern, scale, each, at, &mut found) else { return (prims.to_vec(), Vec::new()) };
    let marks = found
        .iter()
        .filter_map(|m| {
            let (x, y, a) = point_on(prims.get(m.i)?, m.f);
            Some(Mark { el: m.el, x, y, a })
        })
        .collect();
    let out =
        sp.iter().filter_map(|d| prims.get(d.i).map(|q| if d.f0 <= 0.0 && d.f1 >= 1.0 { *q } else { piece(q, d.f0, d.f1) })).collect();
    (out, marks)
}

// ---------------------------------------------------------------------------------------------------------------------
// CadCraft 0.14.0: shapes and text in a pattern (complex linetypes)

/// What a pattern element carries: a text in a text style, or shape number `n` of a shape file.
#[derive(Clone, Debug, PartialEq)]
pub enum LtItem {
    Text { text: String, style: String },
    Shape { n: u32, file: String },
}

/// One shape or text of a complex linetype: `el` is the position in the pattern of the dash or gap it follows; `x`
/// (along the line) and `y` (to its left) move it, `s` scales it, `r` turns it (radians): from the line, or from the
/// drawing's X axis (`abs`), or from the line but never upside down (`up`).
#[derive(Clone, Debug, PartialEq)]
pub struct LtShape {
    pub el: usize,
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub r: f64,
    pub abs: bool,
    pub up: bool,
    pub item: LtItem,
}

impl LtShape {
    /// The reference's record, its keys in the reference's order: `{ el, x, y, s, r, abs?, up?, text, style }` or
    /// `{ el, …, n, file }`.
    pub fn to_value(&self) -> Value {
        let mut m = cc_cad::Obj::new();
        m.insert("el".into(), Value::from(self.el));
        for (k, v) in [("x", self.x), ("y", self.y), ("s", self.s), ("r", self.r)] {
            m.insert(k.into(), cc_cad::num(v));
        }
        if self.abs {
            m.insert("abs".into(), Value::Bool(true));
        }
        if self.up {
            m.insert("up".into(), Value::Bool(true));
        }
        match &self.item {
            LtItem::Text { text, style } => {
                m.insert("text".into(), Value::String(text.clone()));
                m.insert("style".into(), Value::String(style.clone()));
            }
            LtItem::Shape { n, file } => {
                m.insert("n".into(), Value::from(*n));
                m.insert("file".into(), Value::String(file.clone()));
            }
        }
        Value::Object(m)
    }
}

/// `cleanLtShapes(list)`: a file's shapes and texts of one linetype, cleaned: 64 at most, `el` 0..=63, a text of 64
/// characters and a style or file name of 255 at most, a shape number 1..=65535; None when nothing is left.
pub fn clean_lt_shapes(list: &Value) -> Option<Vec<LtShape>> {
    let fin = |v: Option<&Value>, d: f64| v.and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(d);
    let int = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| x.is_finite() && x.fract() == 0.0);
    let text_of = |v: Option<&Value>, n: usize| v.and_then(Value::as_str).map(|s| js::slice16(s, n));
    let mut out = Vec::new();
    for q in list.as_array()?.iter().take(64) {
        let Some(el) = int(q.get("el")).filter(|e| (0.0..=63.0).contains(e)) else { continue };
        let n = int(q.get("n"));
        let item = match q.get("text").and_then(Value::as_str) {
            Some(t) if !t.is_empty() || n.is_none() => {
                LtItem::Text { text: js::slice16(t, 64), style: text_of(q.get("style"), 255).unwrap_or_default() }
            }
            _ => match n.filter(|n| *n > 0.0 && *n < 65536.0) {
                Some(n) => LtItem::Shape { n: n as u32, file: text_of(q.get("file"), 255).unwrap_or_default() },
                None => continue,
            },
        };
        out.push(LtShape {
            el: el as usize,
            x: fin(q.get("x"), 0.0),
            y: fin(q.get("y"), 0.0),
            s: q.get("s").and_then(Value::as_f64).filter(|s| *s > 0.0 && s.is_finite()).unwrap_or(1.0),
            r: fin(q.get("r"), 0.0),
            abs: js::truthy(q.get("abs")),
            up: js::truthy(q.get("up")),
            item,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// A shape's strokes: polylines `[x, y, x, y, …]` in the shape's own units, from the pen's place at (0, 0).
pub type Strokes = Vec<Vec<f64>>;

/// (file name, shape number) → strokes: the shapes of a loaded shape file.
pub type ShapeSource = fn(&str, u32) -> Option<Strokes>;
static SHAPE_SOURCE: std::sync::OnceLock<ShapeSource> = std::sync::OnceLock::new();
/// `setLtShapeSource(fn)`: where the shapes of a shape file the person loaded come from; it is asked before the
/// built-in ones (once: a later call changes nothing).
pub fn set_lt_shape_source(f: ShapeSource) {
    let _ = SHAPE_SOURCE.set(f);
}

fn round(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: u32) -> Vec<f64> {
    let mut o = Vec::new();
    for i in 0..=n {
        let a = a0 + (a1 - a0) * f64::from(i) / f64::from(n);
        o.push(cx + r * a.jcos());
        o.push(cy + r * a.jsin());
    }
    o
}

/// The shapes complex linetypes usually name, from the shape file every program that draws them brings (ltypeshp).
/// 132 (the square of FENCELINE2) was measured on AutoCAD's screen; the others follow their published definitions.
fn builtin_shape(n: u32) -> Option<Strokes> {
    Some(match n {
        // TRACK1: a tick across the line
        130 => vec![vec![0.0, 0.0, 0.0, 1.0], vec![0.0, 0.0, 0.0, -1.0]],
        // ZIG: up and down again
        131 => vec![vec![0.0, 0.0, 1.0, 1.0, 2.0, 0.0]],
        // BOX: a square two units wide, the line through its middle
        132 => vec![vec![0.0, 0.0, 0.0, 1.0, 2.0, 1.0, 2.0, -1.0, 0.0, -1.0, 0.0, 0.0]],
        // CIRC1: a circle of radius 1, starting at its left
        133 => vec![round(1.0, 0.0, 1.0, PI, -PI, 24)],
        // BAT: one loop of batting
        134 => {
            let mut v = vec![0.0, 0.0];
            v.extend(round(1.0, 2.0, 2.0, PI, 0.0, 12));
            v.extend([2.0, 0.0]);
            vec![v]
        }
        _ => return None,
    })
}

/// Is the file (any folder before its name dropped) the shape file linetypes usually name: `ltypeshp`, `.shx` or `.shp`?
fn is_ltypeshp(file: &str) -> bool {
    let name = file.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    matches!(name.as_str(), "ltypeshp" | "ltypeshp.shx" | "ltypeshp.shp")
}

/// `ltShapeStrokes(file, n)`: the strokes of shape `n` of `file`, or None when nothing knows it.
pub fn lt_shape_strokes(file: &str, n: u32) -> Option<Strokes> {
    if let Some(s) = SHAPE_SOURCE.get().and_then(|f| f(file, n)) {
        return Some(s);
    }
    if is_ltypeshp(file) { builtin_shape(n) } else { None }
}

/// A linetype as 0.14.0 keeps one: `{ name, description, pattern, shapes? }` (no shapes: a plain pattern).
#[derive(Clone, Debug, PartialEq)]
pub struct LtDef {
    pub name: String,
    pub description: String,
    pub pattern: Vec<f64>,
    pub shapes: Vec<LtShape>,
}

impl LtDef {
    /// The reference's record: `shapes` is absent when the linetype has none.
    pub fn to_value(&self) -> Value {
        let mut m = cc_cad::Obj::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("description".into(), Value::String(self.description.clone()));
        m.insert("pattern".into(), Value::Array(self.pattern.iter().map(|v| cc_cad::num(*v)).collect()));
        if !self.shapes.is_empty() {
            m.insert("shapes".into(), Value::Array(self.shapes.iter().map(LtShape::to_value).collect()));
        }
        Value::Object(m)
    }
}

/// `shapesOf(doc, name)`: the shapes and texts of a drawing's own linetype (by its name, then in any capitals), or
/// None (a plain pattern, a standard linetype, Continuous, ByLayer, ByBlock). The drawing's linetypes are handed over
/// as a list because `cc_cad::Doc` keeps none of their shapes yet.
pub fn shapes_of<'a>(linetypes: &'a [LtDef], name: Option<&str>) -> Option<&'a [LtShape]> {
    if is_cont(name) || is_by_layer(name) || is_by_block(name) {
        return None;
    }
    let name = name.unwrap_or("");
    let up = name.to_uppercase();
    let own = linetypes.iter().find(|l| l.name == name).or_else(|| linetypes.iter().find(|l| l.name.to_uppercase() == up))?;
    (!own.shapes.is_empty()).then_some(own.shapes.as_slice())
}

/// A text a complex linetype puts on the line: at (x, y), its scale `k`, turned `rot`.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkText {
    pub x: f64,
    pub y: f64,
    pub k: f64,
    pub rot: f64,
    pub s: String,
    pub style: String,
    pub up: bool,
}

/// `shapeMarks(shapes, marks, scale)`: what a linetype's shapes and texts draw at the marks [`dash_laid`] found
/// (`scale` = the linetype scale the dashes were cut with) → (the lines of the shapes, the texts). A shape or text is
/// put where its pattern element ends, moved by its offset (x along the line, y to its left) and turned with the line
/// (or by its own angle alone: `abs`). A shape nothing knows draws nothing.
pub fn shape_marks(shapes: &[LtShape], marks: &[Mark], scale: f64) -> (Vec<Prim>, Vec<MarkText>) {
    let (mut prims, mut texts) = (Vec::new(), Vec::new());
    for m in marks {
        for q in shapes.iter().filter(|q| q.el == m.el) {
            let (c, s) = (m.a.jcos(), m.a.jsin());
            let ox = m.x + (q.x * c - q.y * s) * scale;
            let oy = m.y + (q.x * s + q.y * c) * scale;
            let rot = if q.abs { q.r } else { m.a + q.r };
            let k = q.s * scale;
            let st = match &q.item {
                LtItem::Text { text, style } => {
                    if !text.is_empty() {
                        texts.push(MarkText { x: ox, y: oy, k, rot, s: text.clone(), style: style.clone(), up: q.up });
                    }
                    continue;
                }
                LtItem::Shape { n, file } => lt_shape_strokes(file, *n),
            };
            let Some(st) = st else { continue };
            let (rc, rs) = (rot.jcos() * k, rot.jsin() * k);
            for line in &st {
                for w in line.windows(4).step_by(2) {
                    if let [x0, y0, x1, y1] = *w {
                        prims.push(Prim::l(ox + x0 * rc - y0 * rs, oy + x0 * rs + y0 * rc, ox + x1 * rc - y1 * rs, oy + x1 * rs + y1 * rc));
                    }
                }
            }
        }
    }
    (prims, texts)
}
