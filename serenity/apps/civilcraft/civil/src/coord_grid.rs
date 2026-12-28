//! coord-grid.js (0.17.0): the coordinate grid over the plan: lines of equal northing and easting, or small crosses where
//! they meet, at a typed or automatic spacing, labelled just outside the box it covers. Northing and easting are the
//! project's own y and x. Sizes on paper (text, crosses) are in mm.

use cc_cad::js::{max, to_fixed};
use serde_json::{Map, Value};

use crate::js::{self, fin, jnum, pow};

pub const LAYER: &str = "V-GRID-COOR";
pub const MAX_LINES: f64 = 400.0;
/// A cross, end to end, on paper.
pub const CROSS_MM: f64 = 4.0;
/// From the covered box to a label.
pub const GAP_MM: f64 = 1.5;
pub const DEF_TEXT_MM: f64 = 2.5;
const MAX_COORD: f64 = 1e9;

/// A box in plan units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}
impl Box2 {
    pub fn to_json(&self) -> Value {
        crate::jo! { "minX" => self.min_x, "maxX" => self.max_x, "minY" => self.min_y, "maxY" => self.max_y }
    }
}

fn coord(v: Option<&Value>) -> Option<f64> {
    fin(v).filter(|x| x.abs() < MAX_COORD)
}

/// `cleanWindow(w)`: `{ minE, maxE, minN, maxN }` with max above min, or None.
pub fn clean_window(w: &Value) -> Option<Value> {
    if !w.is_object() {
        return None;
    }
    let (min_e, max_e, min_n, max_n) = (coord(w.get("minE"))?, coord(w.get("maxE"))?, coord(w.get("minN"))?, coord(w.get("maxN"))?);
    if !(max_e > min_e) || !(max_n > min_n) {
        return None;
    }
    Some(crate::jo! { "minE" => min_e, "maxE" => max_e, "minN" => min_n, "maxN" => max_n })
}

/// `cleanGrid(o)`: `{ show, style, auto, spacing, textMm, labels, cover, window }` from untrusted input; always complete.
pub fn clean_grid(o: &Value) -> Value {
    let empty = Value::Object(Map::new());
    let g = if o.is_object() { o } else { &empty };
    let spacing = fin(g.get("spacing")).filter(|s| *s >= 1e-4 && *s < MAX_COORD);
    let win = clean_window(g.get("window").unwrap_or(&Value::Null));
    let text_mm = fin(g.get("textMm")).filter(|t| *t >= 0.5 && *t <= 20.0).unwrap_or(DEF_TEXT_MM);
    crate::jo! {
        "show" => g.get("show") == Some(&Value::Bool(true)), "style" => if g.get("style").and_then(Value::as_str) == Some("crosses") { "crosses" } else { "lines" },
        "auto" => spacing.is_none() || g.get("auto") != Some(&Value::Bool(false)), "spacing" => spacing, "textMm" => text_mm,
        "labels" => if g.get("labels").and_then(Value::as_str) == Some("bare") { "bare" } else { "ne" },
        "cover" => if g.get("cover").and_then(Value::as_str) == Some("window") && win.is_some() { "window" } else { "extents" }, "window" => win,
    }
}

/// `coverBox(grid, extents)`: the box a grid covers: its typed window, else the extents given (None when there are none).
pub fn cover_box(grid: &Value, extents: Option<Box2>) -> Option<Box2> {
    if grid.get("cover").and_then(Value::as_str) == Some("window") {
        if let Some(w) = grid.get("window").filter(|w| w.is_object()) {
            let f = |k: &str| js::numf(w.get(k));
            return Some(Box2 { min_x: f("minE"), max_x: f("maxE"), min_y: f("minN"), max_y: f("maxN") });
        }
    }
    extents.filter(|e| [e.min_x, e.max_x, e.min_y, e.max_y].iter().all(|v| v.is_finite()))
}

fn span(b: &Box2) -> f64 {
    max(b.max_x - b.min_x, b.max_y - b.min_y)
}

/// `autoSpacing(box)`: the round spacing (1, 2 or 5 times a power of ten) that puts about 5 to 12 lines across the longer side.
pub fn auto_spacing(b: &Box2) -> f64 {
    let w = span(b);
    if !(w > 0.0) {
        return 1.0;
    }
    let mut k = (w / 11.0).log10().floor() as i64 - 1;
    loop {
        for m in [1.0, 2.0, 5.0] {
            let s = if k < 0 { m / pow(10.0, (-k) as f64) } else { m * pow(10.0, k as f64) };
            if w / s <= 11.0 {
                return s;
            }
        }
        k += 1;
    }
}

/// `minSpacing(box)`: the smallest spacing (three figures, rounded up) that keeps either direction within `MAX_LINES` lines.
pub fn min_spacing(b: &Box2) -> f64 {
    let raw = span(b) / (MAX_LINES - 1.0);
    if !(raw > 0.0) {
        return 1e-4;
    }
    let k = raw.log10().floor() as i64 - 2;
    let unit = if k < 0 { 1.0 / pow(10.0, (-k) as f64) } else { pow(10.0, k as f64) };
    let v = (raw / unit - 1e-9).ceil() * unit;
    js::str_to_number(&format!("{v:.2e}"))
}

/// `spacingOf(grid, box)`.
pub fn spacing_of(grid: &Value, b: &Box2) -> f64 {
    let auto = js::truthy(grid.get("auto"));
    let sp = fin(grid.get("spacing")).filter(|s| *s != 0.0);
    match (auto, sp) {
        (false, Some(s)) => s,
        _ => auto_spacing(b),
    }
}

/// `decimalsOf(s)`: decimals a spacing needs: 100 gives 0, 2.5 gives 1, 0.05 gives 2.
pub fn decimals_of(s: f64) -> usize {
    for d in 0..6 {
        let v = s * pow(10.0, d as f64);
        if (v - js::round(v)).abs() < 1e-7 * max(1.0, v) {
            return d;
        }
    }
    6
}

/// `multiples(min, max, s)`: `(k0, n)`, how many multiples of s lie in `[min, max]` and the first one's index.
fn multiples(min: f64, mx: f64, s: f64) -> (f64, f64) {
    let eps = 1e-7;
    let k0 = (min / s - eps).ceil();
    let k1 = (mx / s + eps).floor();
    (k0, max(0.0, k1 - k0 + 1.0))
}

/// `lineValues(min, max, s)`.
pub fn line_values(min: f64, mx: f64, s: f64) -> Vec<f64> {
    let (k0, n) = multiples(min, mx, s);
    let d = decimals_of(s);
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < n {
        let v = js::str_to_number(&to_fixed((k0 + i) * s, d));
        out.push(if v == 0.0 || v.is_nan() { 0.0 } else { v });
        i += 1.0;
    }
    out
}

/// `counts(box, s)`: `(nE, nN)`.
pub fn counts(b: &Box2, s: f64) -> (f64, f64) {
    (multiples(b.min_x, b.max_x, s).1, multiples(b.min_y, b.max_y, s).1)
}

/// The grid's scene items and counts.
#[derive(Clone, Debug)]
pub struct GridItems {
    pub items: Vec<Value>,
    pub n_e: f64,
    pub n_n: f64,
    pub spacing: f64,
    pub refused: bool,
    pub min_spacing: Option<f64>,
}
impl GridItems {
    pub fn to_json(&self) -> Value {
        let mut v = crate::jo! { "items" => Value::Array(self.items.clone()), "nE" => self.n_e, "nN" => self.n_n, "spacing" => self.spacing, "refused" => self.refused };
        if let (Some(m), Some(o)) = (self.min_spacing, v.as_object_mut()) {
            o.insert("minSpacing".into(), jnum(m));
        }
        v
    }
}

/// `NE_LABEL(axis, v)`: `N 123` or `E 123`.
pub fn ne_label(axis: &str, v: &str) -> String {
    format!("{}{v}", if axis == "n" { "N " } else { "E " })
}

/// `gridItems(grid, box, unitPerMm, label)`: the grid as scene items. `label(axis 'n'|'e', text)` words a label when
/// `grid.labels` is 'ne'. A spacing that would make more than `MAX_LINES` lines either way draws nothing (`refused`).
pub fn grid_items(grid: &Value, b: &Box2, unit_per_mm: f64, label: &dyn Fn(&str, &str) -> String) -> GridItems {
    let s = spacing_of(grid, b);
    let (n_e, n_n) = counts(b, s);
    if n_e > MAX_LINES || n_n > MAX_LINES {
        return GridItems { items: vec![], n_e, n_n, spacing: s, refused: true, min_spacing: Some(min_spacing(b)) };
    }
    let es = line_values(b.min_x, b.max_x, s);
    let ns = line_values(b.min_y, b.max_y, s);
    let d = decimals_of(s);
    let bare = grid.get("labels").and_then(Value::as_str) == Some("bare");
    let word = |axis: &str, t: &str| if bare { t.to_string() } else { label(axis, t) };
    let mut segs: Vec<Value> = Vec::new();
    let seg = |a: f64, b2: f64, c: f64, d2: f64| Value::Array(vec![jnum(a), jnum(b2), jnum(c), jnum(d2)]);
    if grid.get("style").and_then(Value::as_str) == Some("crosses") {
        let h = (CROSS_MM / 2.0) * unit_per_mm;
        for x in &es {
            for y in &ns {
                segs.push(seg(x - h, *y, x + h, *y));
                segs.push(seg(*x, y - h, *x, y + h));
            }
        }
    } else {
        for x in &es {
            segs.push(seg(*x, b.min_y, *x, b.max_y));
        }
        for y in &ns {
            segs.push(seg(b.min_x, *y, b.max_x, *y));
        }
    }
    let mut items: Vec<Value> = Vec::new();
    if !segs.is_empty() {
        items.push(crate::jo! { "layer" => LAYER, "kind" => "segs", "segs" => Value::Array(segs) });
    }
    let gap = GAP_MM * unit_per_mm;
    let text_mm = fin(grid.get("textMm"));
    let mut text = |x: f64, y: f64, rot: f64, align: &str, value: &str| {
        items.push(crate::jo! { "layer" => LAYER, "kind" => "text", "x" => x, "y" => y, "mm" => text_mm, "rot" => rot, "align" => align, "middle" => true, "text" => value });
    };
    for y in &ns {
        let v = word("n", &to_fixed(*y, d));
        text(b.min_x - gap, *y, 0.0, "right", &v);
        text(b.max_x + gap, *y, 0.0, "left", &v);
    }
    for x in &es {
        let v = word("e", &to_fixed(*x, d));
        text(*x, b.min_y - gap, std::f64::consts::PI / 2.0, "right", &v);
        text(*x, b.max_y + gap, std::f64::consts::PI / 2.0, "left", &v);
    }
    GridItems { items, n_e, n_n, spacing: s, refused: false, min_spacing: None }
}

/// `labelBox(grid, box, unitPerMm)`: the covered box with room around it for the longest label (a plot or export must
/// hold it; zooming to extents does not).
pub fn label_box(grid: &Value, b: &Box2, unit_per_mm: f64) -> Box2 {
    let d = decimals_of(spacing_of(grid, b));
    let mut longest = f64::NEG_INFINITY;
    for v in [b.min_x, b.max_x, b.min_y, b.max_y] {
        longest = max(longest, js::len16(&to_fixed(v, d)) as f64);
    }
    longest += if grid.get("labels").and_then(Value::as_str) == Some("ne") { 2.0 } else { 0.0 };
    let text_mm = js::numf(grid.get("textMm"));
    let room = (GAP_MM + longest * text_mm * 0.85) * unit_per_mm;
    Box2 { min_x: b.min_x - room, min_y: b.min_y - room, max_x: b.max_x + room, max_y: b.max_y + room }
}
