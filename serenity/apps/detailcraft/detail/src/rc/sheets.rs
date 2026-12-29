//! sheets.js — reinforcement shop drawings as display lists (cc-rc, 0.9 RC.1): for each element an elevation (or a plan for a slab) with every bar,
//! its mark, the stirrup / tie zones and the laps dimensioned, and a section; then bar-bending sheets over the whole structure (mark, size, shape
//! sketch with its dimensions, number, cut length, weight). Nothing is stored. The words come through the caller's `w(key, vars)`; `vars` are
//! (name, text) pairs in the order the JS gives them.
//!
//! A sheet is `{ w, h, paper, items: [{ k: 'path' | 'text' | 'circle', … }], dims: [{ dir, value, label }], title, kind, scale?, labels?, rows? }`,
//! the same item vocabulary as `drawings` and `shop`.

use crate::js;
use crate::rc::barlaps::plane_normal;
use crate::rc::bars::{Rc, tessellate};
use crate::rc::elements::{beam_frame, column_frame, panel_frame};
use serde_json::{Value, json};

type V3 = [f64; 3];

pub const SCALES: [f64; 13] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 200.0, 250.0, 500.0];

/// The sheet's paper: size, key and the scale factor of its text (`k`).
#[derive(Clone, Debug)]
pub struct Paper {
    pub w: f64,
    pub h: f64,
    pub key: String,
    pub k: f64,
}
/// A bar of the table: its diameter and cross-section (mm, mm²).
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub db: f64,
    pub area: f64,
}
/// `o` of the sheet functions.
pub struct Opts<'a> {
    pub paper: Paper,
    pub text_width: &'a dyn Fn(&str, f64, bool) -> f64,
    /// `w(key, vars)`
    pub w: &'a dyn Fn(&str, &[(&str, String)]) -> String,
    pub model: String,
    pub ref_: String,
    pub date: String,
    pub bar: &'a dyn Fn(&str) -> Option<Bar>,
    pub bar_label: &'a dyn Fn(&str) -> String,
    pub shape_code: &'a dyn Fn(&str) -> String,
    /// `scheduleDims(shape, dims)` → { A, B, C }
    pub schedule_dims: &'a dyn Fn(&str, &Value) -> [Option<f64>; 3],
    pub code_name: String,
    pub codes_name: String,
    pub first: f64,
    pub total: Option<f64>,
    pub sub: Option<String>,
    /// `label(row)`: the last column's text
    pub label: Option<&'a dyn Fn(&Value) -> String>,
    pub fittings: Vec<Value>,
    pub lap_arc: Option<f64>,
}

/// `\s` of a JS regular expression.
fn is_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}
fn ns(x: f64) -> String {
    js::num_to_string(x)
}
fn fmt(v: f64) -> String {
    ns(js::round(v))
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn v3(v: &Value) -> V3 {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn nu(v: &Value) -> f64 {
    js::num(Some(v))
}
fn rc_of(v: &Value) -> Rc {
    match v.as_array() {
        Some(a) => Rc::Each(a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()),
        None => Rc::One(v.as_f64().unwrap_or(0.0)),
    }
}
fn pts_of(v: &Value) -> Vec<V3> {
    v.as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}

/// The style of one item: `{ w, dash, closed, fill, align, rot, bold }`.
#[derive(Clone, Copy, Default)]
pub struct St {
    pub w: Option<f64>,
    pub dash: bool,
    pub closed: bool,
    pub fill: bool,
    pub align: Option<&'static str>,
    pub rot: f64,
    pub bold: bool,
}
const THIN: St = St { w: Some(0.18), dash: false, closed: false, fill: false, align: None, rot: 0.0, bold: false };
fn sw(w: f64) -> St {
    St { w: Some(w), ..St::default() }
}

/// `sheetKit(o)`: the item list, the dimension list and the drawing helpers.
pub struct Kit<'a> {
    pub s: Paper,
    pub items: Vec<Value>,
    pub dims: Vec<Value>,
    o: &'a Opts<'a>,
}
impl<'a> Kit<'a> {
    pub fn new(o: &'a Opts<'a>) -> Self {
        Kit { s: o.paper.clone(), items: Vec::new(), dims: Vec::new(), o }
    }
    pub fn p(&mut self, pts: &[[f64; 2]], st: St) {
        self.items.push(json!({ "k": "path", "pts": pts, "w": st.w.unwrap_or(0.35), "dash": if st.dash { json!([2, 1]) } else { Value::Null }, "closed": st.closed, "fill": st.fill }));
    }
    pub fn t(&mut self, s: &str, x: f64, y: f64, h: f64, st: St) {
        self.items.push(
            json!({ "k": "text", "s": s, "x": x, "y": y, "h": h, "align": st.align.unwrap_or("left"), "rot": st.rot, "bold": st.bold }),
        );
    }
    pub fn c(&mut self, c: [f64; 2], r: f64, st: St) {
        self.items.push(json!({ "k": "circle", "c": c, "r": r, "w": st.w.unwrap_or(0.3), "fill": st.fill }));
    }
    pub fn dim_h(&mut self, x1: f64, x2: f64, y: f64, from: f64, value: f64, label: Option<String>) {
        let label = label.unwrap_or_else(|| fmt(value));
        self.p(&[[x1, from], [x1, y - 1.5]], THIN);
        self.p(&[[x2, from], [x2, y - 1.5]], THIN);
        self.p(&[[x1, y], [x2, y]], THIN);
        for x in [x1, x2] {
            self.p(&[[x - 0.9, y - 0.9], [x + 0.9, y + 0.9]], sw(0.35));
        }
        let tw = (self.o.text_width)(&label, 2.2, false);
        let dy = if (x2 - x1).abs() >= tw + 1.0 { 0.8 } else { -3.2 };
        self.t(&label, (x1 + x2) / 2.0, y + dy, 2.2, St { align: Some("center"), ..St::default() });
        self.dims.push(json!({ "dir": "h", "value": js::round(value), "label": label }));
    }
    pub fn dim_v(&mut self, y1: f64, y2: f64, x: f64, from: f64, value: f64, label: Option<String>) {
        let label = label.unwrap_or_else(|| fmt(value));
        self.p(&[[from, y1], [x + 1.5, y1]], THIN);
        self.p(&[[from, y2], [x + 1.5, y2]], THIN);
        self.p(&[[x, y1], [x, y2]], THIN);
        for y in [y1, y2] {
            self.p(&[[x - 0.9, y - 0.9], [x + 0.9, y + 0.9]], sw(0.35));
        }
        self.t(&label, x - 0.8, (y1 + y2) / 2.0, 2.2, St { align: Some("center"), rot: core::f64::consts::PI / 2.0, ..St::default() });
        self.dims.push(json!({ "dir": "v", "value": js::round(value), "label": label }));
    }
    fn w(&self, key: &str, vars: &[(&str, String)]) -> String {
        (self.o.w)(key, vars)
    }
    pub fn frame_and_title(&mut self, title: &str, sub2: Option<&str>, n: f64, total: f64) {
        let (sw_, sh) = (self.s.w, self.s.h);
        self.p(
            &[[10.0, 10.0], [sw_ - 10.0, 10.0], [sw_ - 10.0, sh - 10.0], [10.0, sh - 10.0]],
            St { w: Some(0.5), closed: true, ..St::default() },
        );
        let tb = [sw_ - 190.0, 10.0, sw_ - 10.0, 46.0];
        self.p(&[[tb[0], tb[1]], [tb[2], tb[1]], [tb[2], tb[3]], [tb[0], tb[3]]], St { w: Some(0.5), closed: true, ..St::default() });
        self.p(&[[tb[0], tb[1] + 18.0], [tb[2], tb[1] + 18.0]], THIN);
        self.p(&[[tb[0] + 90.0, tb[1] + 6.0], [tb[0] + 90.0, tb[3]]], THIN);
        self.p(&[[tb[0], tb[1] + 6.0], [tb[2], tb[1] + 6.0]], THIN);
        let bold = St { bold: true, ..St::default() };
        let (a, b, c, d, e) = (
            self.w("rc.sheet.tb.drawing", &[]),
            self.w("rc.sheet.tb.model", &[]),
            self.w("rc.sheet.tb.ref", &[]),
            self.w("rc.sheet.tb.date", &[]),
            self.w("rc.sheet.tb.check", &[]),
        );
        self.t(&a, tb[0] + 2.0, tb[3] - 4.0, 1.9, St::default());
        self.t(title, tb[0] + 2.0, tb[3] - 9.5, 3.0, bold);
        self.t(&b, tb[0] + 92.0, tb[3] - 4.0, 1.9, St::default());
        let model = self.o.model.clone();
        self.t(&model, tb[0] + 92.0, tb[3] - 9.5, 2.6, St::default());
        self.t(&c, tb[0] + 2.0, tb[1] + 14.0, 1.9, St::default());
        let rf = self.o.ref_.clone();
        self.t(&rf, tb[0] + 2.0, tb[1] + 9.0, 2.6, St::default());
        self.t(&d, tb[0] + 92.0, tb[1] + 14.0, 1.9, St::default());
        let sheet_w = self.w("rc.sheet.tb.sheet", &[("n", ns(n)), ("total", ns(total))]);
        let dated = format!("{}   {}", self.o.date, sheet_w);
        self.t(&dated, tb[0] + 92.0, tb[1] + 9.0, 2.6, St::default());
        self.t(&e, tb[0] + 2.0, tb[1] + 2.0, 1.9, St::default());
        let key = self.s.key.clone();
        self.t(&key, tb[2] - 2.0, tb[1] + 2.0, 1.9, St { align: Some("right"), ..St::default() });
        self.t(title, 30.0, sh - 22.0, 5.0, bold);
        if let Some(s2) = sub2.filter(|s| !s.is_empty()) {
            self.t(s2, 30.0, sh - 29.0, 3.0, St::default());
        }
    }
}

/// `placer()`: labels placed without overlapping each other: returns the y used.
#[derive(Default)]
pub struct Placer {
    used: Vec<(f64, f64, f64)>,
}
impl Placer {
    pub fn place(&mut self, x: f64, y: f64, wdt: f64, h: f64) -> f64 {
        let mut yy = y;
        for _ in 0..40 {
            if !self.used.iter().any(|u| (u.0 - x).abs() < (u.2 + wdt) / 2.0 + 1.0 && (u.1 - yy).abs() < h) {
                break;
            }
            yy += h;
        }
        self.used.push((x, yy, wdt));
        yy
    }
}

fn is_tie(shape: &str) -> bool {
    shape == "T" || shape == "T90" || shape == "CT"
}
fn scale_for(ok: impl Fn(f64) -> bool, none: f64) -> f64 {
    SCALES.iter().copied().find(|n| ok(*n)).unwrap_or(none)
}
fn k_of(p: &Paper) -> f64 {
    if p.k == 0.0 || p.k.is_nan() { 1.0 } else { p.k }
}

/// A shape's sketch in a box (x, y bottom-left, w × h).
fn sketch(k: &mut Kit, shape: &str, x: f64, y: f64, wdt: f64, h: f64) {
    let m = 1.2;
    let (l, r, b, t2) = (x + m, x + wdt - m, y + m, y + h - m);
    let st = sw(0.35);
    match shape {
        "S" => k.p(&[[l, (b + t2) / 2.0], [r, (b + t2) / 2.0]], st),
        "L" => k.p(&[[l, b], [r, b], [r, t2]], st),
        "U" => k.p(&[[l, t2], [l, b], [r, b], [r, t2]], st),
        "CT" => k.p(&[[l + 2.5, t2 - 3.0], [l, (b + t2) / 2.0 - 1.0], [l, b], [r, b], [r, t2 - 2.0]], st),
        "T90" => k.p(&[[l + 4.0, t2], [l, t2], [l, b], [r, b], [r, t2 - 1.0], [l + 0.8, t2 - 1.0], [l + 0.8, t2 - 5.0]], st),
        "T" => {
            k.p(&[[l + 2.0, b], [r, b], [r, t2], [l, t2], [l, b + 1.0], [l + 2.0, b]], st);
            k.p(&[[l, t2], [l + 2.5, t2 - 2.5]], st);
            k.p(&[[l + 0.6, t2], [l + 3.1, t2 - 2.5]], st);
        }
        _ => k.p(&[[l, b], [(l + r) / 2.0, t2], [r, b]], st),
    }
}

/// The views of a centre line: one (its own plane), or for a bar out of plane two — the plane of its first legs and a view square to that.
#[derive(Clone, Debug)]
pub struct Views {
    pub space: bool,
    /// each view as the two axes the points are projected on
    pub axes: Vec<[V3; 2]>,
}
impl Views {
    pub fn project(&self, i: usize, p: V3) -> [f64; 2] {
        match self.axes.get(i) {
            Some([u, v]) => [dot(p, *u), dot(p, *v)],
            None => [f64::NAN, f64::NAN],
        }
    }
}
/// `barViews(pts)`. The first view of a flat bar is (x, y): its axes are the unit x and y.
pub fn bar_views(pts: &[V3]) -> Views {
    let n0 = plane_normal(pts);
    if let Some(n) = n0
        && n[2] == 1.0
        && pts.iter().all(|p| p[2].abs() <= 1e-6)
    {
        return Views { space: false, axes: vec![[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]] };
    }
    let unit = |a: V3| {
        let l = js::hypot_n(&a);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let cr = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = unit(sub(pts[1.min(pts.len().saturating_sub(1))], pts[0]));
    let mut n = n0;
    let mut i = 2;
    while n.is_none() && i < pts.len() {
        let q = cr(u, sub(pts[i], pts[i - 1]));
        if js::hypot_n(&q) > 1.0 {
            n = Some(unit(q));
        }
        i += 1;
    }
    let n = n.unwrap_or([0.0, 0.0, 1.0]);
    let v = cr(n, u);
    let mut axes = vec![[u, v]];
    if n0.is_none() {
        axes.push([u, n]);
    }
    Views { space: n0.is_none(), axes }
}
struct Extent {
    u0: f64,
    v0: f64,
    uu: f64,
    vv: f64,
}
fn extent(list: &[[f64; 2]]) -> Extent {
    let u0 = js::min_of(list.iter().map(|p| p[0]));
    let v0 = js::min_of(list.iter().map(|p| p[1]));
    let (u1, v1) = (js::max_of(list.iter().map(|p| p[0])), js::max_of(list.iter().map(|p| p[1])));
    Extent { u0, v0, uu: js::max(1.0, u1 - u0), vv: js::max(1.0, v1 - v0) }
}

/// `endWords(row, o)`: the hooks (angle and tail) and cranks (offset / length @ place) of a row, as words.
pub fn end_words(row: &Value, o: &Opts) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (i, e) in row.get("ends").and_then(Value::as_array).into_iter().flatten().enumerate() {
        if e.get("kind").and_then(Value::as_str) == Some("hook") {
            let tail = match e.get("tail") {
                Some(t) if !t.is_null() => js::to_js_string(t),
                _ => "?".to_string(),
            };
            let a = e.get("angle").map_or_else(|| "undefined".to_string(), js::to_js_string);
            parts.push((o.w)(if i > 0 { "rc.sheet.hook.end" } else { "rc.sheet.hook.start" }, &[("a", a), ("tail", tail)]));
        }
    }
    for c in row.get("cranks").and_then(Value::as_array).into_iter().flatten() {
        parts.push((o.w)(
            "rc.sheet.crank",
            &[("offset", fmt(nu(&c["offset"]))), ("length", fmt(nu(&c["length"]))), ("at", fmt(nu(&c["at"])))],
        ));
    }
    parts.retain(|s| !s.is_empty());
    parts.join("  ")
}
/// `fitWords(f, o)`: one fitting row in words.
pub fn fit_words(f: &Value, o: &Opts) -> String {
    let q = |k: &str| match f.get(k) {
        Some(v) if !v.is_null() => js::to_js_string(v),
        _ => "?".to_string(),
    };
    let kind = f.get("kind").and_then(Value::as_str).unwrap_or("");
    let size = match kind {
        "headed" => (o.w)("rc.fit.size.headed", &[("side", q("side")), ("thick", q("thick"))]),
        "coupler" => (o.w)("rc.fit.size.coupler", &[("length", q("length")), ("dia", q("dia"))]),
        _ => (o.w)("rc.fit.size.threaded", &[("length", q("length"))]),
    };
    format!("{} {}", (o.w)(&format!("rc.fit.kind.{kind}"), &[]), size)
}

/// `curveSketch(K, row, o, x, y, wdt, h)`: the true shape of a curved or non-planar piece in its cell, each radius written.
fn curve_sketch(k: &mut Kit, row: &Value, o: &Opts, x: f64, y: f64, wdt: f64, h: f64) {
    let pts = pts_of(&row["curve"]["pts"]);
    let rc_v = &row["curve"]["rc"];
    let rc = rc_of(rc_v);
    let v = bar_views(&pts);
    let line = tessellate(&pts, rc, 4);
    let bw = wdt / v.axes.len() as f64;
    for i in 0..v.axes.len() {
        let q: Vec<[f64; 2]> = line.iter().map(|p| v.project(i, *p)).collect();
        let e = extent(&q);
        let sc = js::min((bw - 3.0) / e.uu, (h - 7.0) / e.vv);
        let x0 = x + i as f64 * bw + (bw - e.uu * sc) / 2.0;
        let y0 = y + 6.0 + (h - 7.0 - e.vv * sc) / 2.0;
        let path: Vec<[f64; 2]> = q.iter().map(|p| [x0 + (p[0] - e.u0) * sc, y0 + (p[1] - e.v0) * sc]).collect();
        k.p(&path, sw(0.35));
    }
    // the hooks and cranks with their numbers
    let said = end_words(row, o);
    if !said.is_empty() {
        k.t(&said, x + 0.5, y + 5.4, 1.7, St::default());
    }
    let mut radii: Vec<f64> = Vec::new();
    if let Some(a) = rc_v.as_array() {
        for r in a {
            let r = js::round(nu(r));
            if !radii.iter().any(|q| *q == r || (q.is_nan() && r.is_nan())) {
                radii.push(r);
            }
        }
    }
    if js::truthy(row.get("radii")) && !radii.is_empty() {
        let s = radii.iter().take(4).map(|r| format!("R{}", ns(*r))).collect::<Vec<_>>().join(" ");
        k.t(&s, x + 0.5, y + 3.2, 1.9, St::default());
    }
    if v.space {
        let s = (o.w)("rc.sheet.space", &[]);
        k.t(&s, x + 0.5, y + 0.6, 1.7, St::default());
    }
}

/// `barArea(name, barOf)`: a bar's cross-section (mm²): from the table (barOf), or π d²/4 where the name is a bare diameter.
pub fn bar_area(name: &str, bar_of: Option<&dyn Fn(&str) -> Option<Bar>>) -> f64 {
    if let Some(b) = bar_of.and_then(|f| f(name))
        && b.area != 0.0
        && !b.area.is_nan()
    {
        return b.area;
    }
    let rest = name.strip_prefix('Ø').unwrap_or(name);
    let ok = !rest.is_empty()
        && rest.chars().next().is_some_and(|c| c.is_ascii_digit())
        && rest.chars().last().is_some_and(|c| c.is_ascii_digit())
        && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
        && rest.matches('.').count() <= 1;
    if ok { core::f64::consts::PI * js::str_to_number(rest).powi(2) / 4.0 } else { 0.0 }
}
/// `rowVolume(r, barOf)`: steel volume of one schedule row (all its bars), dm³.
pub fn row_volume(r: &Value, bar_of: Option<&dyn Fn(&str) -> Option<Bar>>) -> f64 {
    bar_area(r.get("bar").and_then(Value::as_str).unwrap_or("undefined"), bar_of) * nu(&r["totalLength"]) / 1e6
}
/// One size's line of `sizeTotals`.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeTotal {
    pub bar: String,
    pub count: f64,
    pub m: f64,
    pub v: f64,
    pub kg: f64,
}
/// `sizeTotals(rows, barOf)`: totals per bar size, smallest first, and the grand total (as written: m to 0.01, dm³ to 0.001, kg to 0.1).
pub fn size_totals(rows: &[Value], bar_of: Option<&dyn Fn(&str) -> Option<Bar>>) -> (Vec<SizeTotal>, SizeTotal) {
    let mut by: Vec<SizeTotal> = Vec::new();
    for r in rows {
        let bar = r.get("bar").and_then(Value::as_str).unwrap_or("undefined").to_string();
        let i = by.iter().position(|s| s.bar == bar).unwrap_or_else(|| {
            by.push(SizeTotal { bar: bar.clone(), count: 0.0, m: 0.0, v: 0.0, kg: 0.0 });
            by.len() - 1
        });
        if let Some(s) = by.get_mut(i) {
            s.count += nu(&r["count"]);
            s.m += nu(&r["totalLength"]) / 1000.0;
            s.v += row_volume(r, bar_of);
            s.kg += nu(&r["totalWeight"]);
        }
    }
    let round = |x: f64, d: i32| js::round(x * 10f64.powi(d)) / 10f64.powi(d);
    by.sort_by(|p, q| {
        let (a, b) = (bar_area(&p.bar, bar_of), bar_area(&q.bar, bar_of));
        a.partial_cmp(&b)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| js::locale_compare(&p.bar, &q.bar).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal))
    });
    for s in &mut by {
        s.m = round(s.m, 2);
        s.v = round(s.v, 3);
        s.kg = round(s.kg, 1);
    }
    let sum = |f: &dyn Fn(&SizeTotal) -> f64| by.iter().fold(0.0, |a, s| a + f(s));
    let total = SizeTotal {
        bar: String::new(),
        count: sum(&|s| s.count),
        m: round(sum(&|s| s.m), 2),
        v: round(sum(&|s| s.v), 3),
        kg: round(sum(&|s| s.kg), 1),
    };
    (by, total)
}

/// `bendingPages(rows, paper)`: the schedule's rows over as many pages as they need; a curved or non-planar piece takes three lines. Pages are
/// lists of row numbers.
pub fn bending_pages(rows: &[Value], paper: &Paper) -> Vec<Vec<usize>> {
    let per_page = js::max(8.0, ((paper.h - 110.0) / 9.0).floor()) as usize;
    let mut pages: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0usize;
    for (i, r) in rows.iter().enumerate() {
        let n = if js::truthy(r.get("curve")) { 3 } else { 1 };
        if used + n > per_page {
            pages.push(Vec::new());
            used = 0;
        }
        if let Some(p) = pages.last_mut() {
            p.push(i);
        }
        used += n;
    }
    // the size totals (5 mm a line) stand above the title block, on a page of their own if the last one is full
    let mut sizes: Vec<String> = Vec::new();
    for r in rows.iter().filter(|r| !js::truthy(r.get("fit"))) {
        let b = r.get("bar").and_then(Value::as_str).unwrap_or("undefined").to_string();
        if !sizes.contains(&b) {
            sizes.push(b);
        }
    }
    if used > 0 && 9.0 * used as f64 + 5.0 * (sizes.len() as f64 + 1.0) > paper.h - 96.5 {
        pages.push(Vec::new());
    }
    pages
}

/// `bendingSheets(rows, o)`: bar-bending sheets, as many as the rows need.
pub fn bending_sheets(rows: &[Value], o: &Opts) -> Vec<Value> {
    let mut all: Vec<Value> = rows.to_vec();
    for f in &o.fittings {
        all.push(json!({ "fit": f }));
    }
    let pages = bending_pages(&all, &o.paper);
    let mut out = Vec::new();
    for (pi, page) in pages.iter().enumerate() {
        let mut k = Kit::new(o);
        let (sw_, sh) = (k.s.w, k.s.h);
        let cols: [(&str, f64); 13] = [
            ("mark", 20.0),
            ("size", 16.0),
            ("shape", 30.0),
            ("code", 12.0),
            ("a", 18.0),
            ("b", 18.0),
            ("c", 18.0),
            ("count", 14.0),
            ("cut", 20.0),
            ("total", 22.0),
            ("vol", 20.0),
            ("kg", 20.0),
            ("used", 0.0),
        ];
        let (x0, y_top) = (20.0, sh - 42.0);
        let mut x = x0;
        let xs: Vec<f64> = cols
            .iter()
            .map(|(_, wd)| {
                let v = x;
                x += wd;
                v
            })
            .collect();
        let xx = |i: usize| xs.get(i).copied().unwrap_or(f64::NAN);
        let x_end = sw_ - 20.0;
        let bold = St { bold: true, ..St::default() };
        let title = (o.w)("rc.sheet.bbs.title", &[]);
        k.t(&title, x0, y_top + 6.0, 3.2, bold);
        k.p(&[[x0, y_top], [x_end, y_top]], sw(0.35));
        for (i, (key, _)) in cols.iter().enumerate() {
            let s = (o.w)(&format!("rc.sheet.bbs.{key}"), &[]);
            k.t(&s, xx(i) + 1.0, y_top - 4.5, 2.1, bold);
        }
        k.p(&[[x0, y_top - 6.5], [x_end, y_top - 6.5]], sw(0.25));
        let mut low = y_top - 6.5;
        for &ri in page {
            let Some(r) = all.get(ri) else { continue };
            if let Some(f) = r.get("fit").filter(|f| !f.is_null()) {
                // fittings in rows of their own, under the bars
                let top = low;
                low = top - 9.0;
                let s = (o.w)("rc.sheet.fit", &[]);
                k.t(&s, xx(0) + 1.0, low + 3.0, 2.3, bold);
                let bl = (o.bar_label)(f.get("bar").and_then(Value::as_str).unwrap_or("undefined"));
                k.t(&bl, xx(1) + 1.0, low + 3.0, 2.3, St::default());
                k.t(&fit_words(f, o), xx(2) + 1.0, low + 3.0, 2.3, St::default());
                k.t(&js::to_js_string(&f["count"]), xx(7) + 1.0, low + 3.0, 2.3, St::default());
                let marks = f
                    .get("marks")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(js::to_js_string).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                k.t(&marks, xx(12) + 1.0, low + 3.0, 2.3, St::default());
                k.p(&[[x0, low], [x_end, low]], sw(0.13));
                continue;
            }
            let curved = js::truthy(r.get("curve"));
            let tall = if curved { 27.0 } else { 9.0 };
            let top = low;
            let y = top - 9.0;
            low = top - tall;
            let shape = r.get("shape").and_then(Value::as_str).unwrap_or("undefined");
            let d = (o.schedule_dims)(shape, r.get("dims").unwrap_or(&Value::Null));
            let dim = |v: Option<f64>| v.map_or(String::new(), fmt);
            let tf = |v: f64, n: usize| js::to_fixed(v, n);
            let cells = [
                r.get("mark").map_or_else(|| "undefined".to_string(), js::to_js_string),
                (o.bar_label)(r.get("bar").and_then(Value::as_str).unwrap_or("undefined")),
                String::new(),
                (o.shape_code)(shape),
                dim(d[0]),
                dim(d[1]),
                dim(d[2]),
                js::to_js_string(&r["count"]),
                fmt(nu(&r["length"])),
                tf(nu(&r["totalLength"]) / 1000.0, 2),
                tf(row_volume(r, Some(o.bar)), 3),
                tf(nu(&r["totalWeight"]), 1),
                match o.label {
                    Some(f) => f(r),
                    None => r
                        .get("roles")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().map(js::to_js_string).collect::<Vec<_>>().join("; "))
                        .unwrap_or_default(),
                },
            ];
            for (i, c) in cells.iter().enumerate() {
                if i != 2 {
                    k.t(c, xx(i) + 1.0, y + 3.0, 2.3, St { bold: i == 0, ..St::default() });
                }
            }
            if curved {
                curve_sketch(&mut k, r, o, xx(2) + 1.0, low + 0.5, 28.0, tall - 1.0);
            } else {
                sketch(&mut k, shape, xx(2) + 2.0, y + 0.8, 24.0, 7.0);
            }
            k.p(&[[x0, low], [x_end, low]], sw(0.13));
        }
        if pi + 1 == pages.len() {
            let (sizes, total) = size_totals(rows, Some(o.bar));
            let said = |s: &SizeTotal| {
                [("n", ns(s.count)), ("m", js::to_fixed(s.m, 2)), ("v", js::to_fixed(s.v, 3)), ("kg", js::to_fixed(s.kg, 1))]
            };
            for (i, s) in sizes.iter().enumerate() {
                let mut vars = vec![("size", (o.bar_label)(&s.bar))];
                vars.extend(said(s));
                let t = (o.w)("rc.sheet.bbs.size-total", &vars);
                k.t(&t, x0 + 1.0, low - 5.0 * (i as f64 + 1.0), 2.3, St::default());
            }
            let y = low - 5.0 * (sizes.len() as f64 + 1.0) - 3.0;
            let t = (o.w)("rc.sheet.bbs.totals-volume", &said(&total));
            k.t(&t, x0 + 1.0, y + 3.0, 2.6, bold);
            if rows.is_empty() {
                let t = (o.w)("rc.sheet.bbs.none", &[]);
                k.t(&t, x0 + 1.0, y + 12.0, 2.6, St::default());
            }
        }
        let sub2 = o.sub.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| (o.w)("rc.sheet.bbs.sub", &[("codes", o.codes_name.clone())]));
        let total_pages = o.total.filter(|t| *t != 0.0 && !t.is_nan()).unwrap_or(pages.len() as f64);
        k.frame_and_title(&title, Some(&sub2), o.first + pi as f64 + 1.0, total_pages);
        let marks: Vec<Value> = page
            .iter()
            .filter_map(|&ri| all.get(ri))
            .filter(|r| !js::truthy(r.get("fit")))
            .map(|r| r.get("mark").cloned().unwrap_or(Value::Null))
            .collect();
        out.push(json!({ "w": sw_, "h": sh, "paper": k.s.key, "items": k.items, "dims": k.dims, "title": title, "kind": "rc-bending", "rows": marks }));
    }
    out
}

/// A drawing kept beside an element (a dapped end's or corbel's): its title, check lines and the drawing `{ w, h, paths, circles, texts }`.
#[derive(Clone, Debug)]
pub struct Detail {
    pub title: String,
    pub lines: Vec<String>,
    pub drawing: Value,
}
/// `item` of `elementSheet`: `{ el, res, marks: [{ group, mark }] }` — `marks` name groups by their place in `res.groups`.
pub struct ElementItem<'a> {
    pub el: &'a Value,
    pub res: &'a Value,
    pub marks: Vec<(usize, String)>,
    pub n: f64,
    pub total: f64,
    pub notes: Vec<String>,
    pub details: Vec<Detail>,
}

/// The pairs `(x, y)` of a path's `M`/`L` commands: `/([ML])\s*(-?[\d.]+)[ ,](-?[\d.]+)/g`.
fn path_points(d: &str) -> Vec<[f64; 2]> {
    let c: Vec<char> = d.chars().collect();
    let num_at = |mut i: usize| -> Option<(String, usize)> {
        let s = i;
        if c.get(i) == Some(&'-') {
            i += 1;
        }
        let d0 = i;
        while c.get(i).is_some_and(|ch| ch.is_ascii_digit() || *ch == '.') {
            i += 1;
        }
        if i == d0 { None } else { Some((c[s..i].iter().collect(), i)) }
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == 'M' || c[i] == 'L' {
            let mut j = i + 1;
            while c.get(j).is_some_and(|ch| is_ws(*ch)) {
                j += 1;
            }
            if let Some((a, j2)) = num_at(j)
                && c.get(j2).is_some_and(|ch| *ch == ' ' || *ch == ',')
                && let Some((b, j3)) = num_at(j2 + 1)
            {
                out.push([js::str_to_number(&a), js::str_to_number(&b)]);
                i = j3;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// `elementSheet(item, o)`: one element's shop drawing.
pub fn element_sheet(item: &ElementItem, o: &Opts) -> Value {
    let mut kit = Kit::new(o);
    let s = kit.s.clone();
    let (el, res) = (item.el, item.res);
    let k = k_of(&s);
    let kind = el.get("kind").and_then(Value::as_str).unwrap_or("");
    let mark_of: std::collections::HashMap<usize, &str> = item.marks.iter().map(|(g, m)| (*g, m.as_str())).collect();
    let kind_word = (o.w)(&format!("rc.kind.{kind}"), &[]);
    let el_name = el.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map_or_else(|| kind_word.clone(), str::to_string);
    let title = format!("{el_name} — {}", (o.w)("rc.sheet.title", &[]));
    let (el_a, el_w, el_h, el_d) = (v3(&el["a"]), nu(&el["w"]), nu(&el["h"]), nu(&el["d"]));
    let (aa, bx, org, uu, vv, sec_a, sec_b, sec_o, sec_u, sec_v, sec_at, sec_n);
    if kind == "beam" {
        let f = beam_frame(el);
        let (ex, ey, ez, l) = (v3(&f["ex"]), v3(&f["ey"]), v3(&f["ez"]), nu(&f["L"]));
        aa = ex;
        bx = ez;
        org = sub(el_a, [ez[0] * el_h, ez[1] * el_h, ez[2] * el_h]);
        uu = l;
        vv = el_h;
        sec_a = ey;
        sec_b = ez;
        sec_at = l / 2.0;
        sec_n = ex;
        sec_u = el_w;
        sec_v = el_h;
        let c = |i: usize| el_a[i] + ex[i] * sec_at - ey[i] * el_w / 2.0 - ez[i] * el_h;
        sec_o = [c(0), c(1), c(2)];
    } else if kind == "column" {
        let f = column_frame(el);
        let (fo, ex, ey, ez, h) = (v3(&f["o"]), v3(&f["ex"]), v3(&f["ey"]), v3(&f["ez"]), nu(&f["H"]));
        aa = ex;
        bx = ez;
        org = [fo[0] - ex[0] * el_w / 2.0, fo[1] - ex[1] * el_w / 2.0, fo[2]];
        uu = el_w;
        vv = h;
        sec_a = ex;
        sec_b = ey;
        sec_at = h / 2.0;
        sec_n = ez;
        sec_u = el_w;
        sec_v = el_d;
        sec_o = [fo[0] - ex[0] * el_w / 2.0 - ey[0] * el_d / 2.0, fo[1] - ex[1] * el_w / 2.0 - ey[1] * el_d / 2.0, fo[2] + sec_at];
    } else {
        let f = panel_frame(el);
        let (eu, ev, en, fo, fu, fv, ft) = (v3(&f["eu"]), v3(&f["ev"]), v3(&f["en"]), v3(&f["O"]), nu(&f["U"]), nu(&f["V"]), nu(&f["t"]));
        let slab = kind == "slab";
        aa = eu;
        bx = ev;
        org = fo;
        uu = fu;
        vv = fv;
        sec_a = if slab { eu } else { en };
        sec_b = if slab { en } else { ev };
        sec_n = if slab { ev } else { eu };
        sec_at = (if slab { fv } else { fu }) / 2.0;
        sec_u = if slab { fu } else { ft };
        sec_v = if slab { ft } else { fv };
        sec_o = if slab {
            [fo[0] + ev[0] * sec_at, fo[1] + ev[1] * sec_at, fo[2]]
        } else {
            [fo[0] + eu[0] * sec_at, fo[1] + eu[1] * sec_at, fo[2]]
        };
    }
    let long = kind == "column" || kind == "wall";
    // room: the elevation on the left two thirds, the section on the right
    let room_w = s.w - 60.0 - 110.0 * js::max(k, 1.0);
    let room_h = s.h - 110.0 * k;
    let det = &item.details;
    let has_det = !det.is_empty();
    let scale_e = scale_for(
        |n| {
            uu / n <= (if has_det && long { room_w * 0.35 } else { room_w })
                && vv / n <= (if has_det && !long { room_h * 0.3 } else { room_h })
        },
        SCALES[SCALES.len() - 1],
    );
    let s_e = 1.0 / scale_e;
    let x0 = if has_det && long { 45.0 } else { 30.0 };
    let y0 = 70.0 * k + if long || has_det { 0.0 } else { js::max(0.0, (room_h - vv * s_e) / 2.0) };
    let ex = |p: V3| x0 + dot(sub(p, org), aa) * s_e;
    let ey = |p: V3| y0 + dot(sub(p, org), bx) * s_e;
    let bold = St { bold: true, ..St::default() };
    let tt =
        (o.w)(if kind == "slab" { "rc.sheet.view.plan" } else { "rc.sheet.view.elevation" }, &[("scale", format!("1:{}", ns(scale_e)))]);
    kit.t(&tt, x0, y0 + vv * s_e + 8.0, 3.0, bold);
    let body = res.get("body").unwrap_or(&Value::Null);
    // outline (+ openings); a dapped beam's notched profile, and the corbels on a column as they stand in this view
    if let Some(profile) = body.get("profile").and_then(Value::as_array).filter(|_| js::truthy(body.get("profile"))) {
        let pts: Vec<[f64; 2]> = profile.iter().map(|p| [x0 + nu(&p[0]) * s_e, y0 + (el_h + nu(&p[1])) * s_e]).collect();
        kit.p(&pts, St { w: Some(0.5), closed: true, ..St::default() });
    } else {
        kit.p(
            &[[x0, y0], [x0 + uu * s_e, y0], [x0 + uu * s_e, y0 + vv * s_e], [x0, y0 + vv * s_e]],
            St { w: Some(0.5), closed: true, ..St::default() },
        );
    }
    if kind == "column" {
        for q in body.get("solids").and_then(Value::as_array).into_iter().flatten() {
            let width = nu(&q["width"]);
            for side in [-width / 2.0, width / 2.0] {
                let (qo, qu, qv, qw) = (v3(&q["o"]), v3(&q["u"]), v3(&q["v"]), v3(&q["w"]));
                let pts: Vec<[f64; 2]> = q["pts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| {
                        let (px, pz) = (nu(&p[0]), nu(&p[1]));
                        let pp = [0, 1, 2].map(|i| qo[i] + qu[i] * px + qv[i] * pz + qw[i] * side);
                        [ex(pp), ey(pp)]
                    })
                    .collect();
                kit.p(&pts, St { w: Some(0.4), closed: true, ..St::default() });
            }
        }
    }
    for q in body.get("openings").and_then(Value::as_array).into_iter().flatten() {
        let (u0, v0, u1, v1) = (nu(&q[0]), nu(&q[1]), nu(&q[2]), nu(&q[3]));
        kit.p(
            &[
                [x0 + u0 * s_e, y0 + v0 * s_e],
                [x0 + u1 * s_e, y0 + v0 * s_e],
                [x0 + u1 * s_e, y0 + v1 * s_e],
                [x0 + u0 * s_e, y0 + v1 * s_e],
            ],
            St { w: Some(0.5), closed: true, ..St::default() },
        );
        kit.p(&[[x0 + u0 * s_e, y0 + v0 * s_e], [x0 + u1 * s_e, y0 + v1 * s_e]], THIN);
        kit.p(&[[x0 + u1 * s_e, y0 + v0 * s_e], [x0 + u0 * s_e, y0 + v1 * s_e]], THIN);
    }
    // bars: every bar projected; a slab's top mat dashed in the plan
    let mut placer = Placer::default();
    let mut labels: Vec<String> = Vec::new();
    let groups: &[Value] = res.get("groups").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    for (gi, g) in groups.iter().enumerate() {
        let role = g.get("role").and_then(Value::as_str).unwrap_or("");
        let shape = g.get("shape").and_then(Value::as_str).unwrap_or("");
        let dashed = kind == "slab" && role.starts_with("top-");
        let polys: Vec<Vec<V3>> = g.get("polys").and_then(Value::as_array).map(|a| a.iter().map(pts_of).collect()).unwrap_or_default();
        for pts in &polys {
            let line: Vec<[f64; 2]> = tessellate(pts, rc_of(&g["rc"]), 3).iter().map(|p| [ex(*p), ey(*p)]).collect();
            kit.p(&line, St { w: Some(if is_tie(shape) { 0.18 } else { 0.35 }), dash: dashed, ..St::default() });
        }
        let mark = mark_of.get(&gi).copied().unwrap_or("");
        if mark.is_empty() || polys.is_empty() {
            continue;
        }
        let pts = &polys[polys.len() / 2];
        let (first, last) = (pts.first().copied().unwrap_or([f64::NAN; 3]), pts.last().copied().unwrap_or([f64::NAN; 3]));
        let mid = [(first[0] + last[0]) / 2.0, (first[1] + last[1]) / 2.0, (first[2] + last[2]) / 2.0];
        let text = format!(
            "{} {} {}",
            js::to_js_string(&g["count"]),
            (o.bar_label)(g.get("bar").and_then(Value::as_str).unwrap_or("undefined")),
            mark
        );
        let x = js::min(js::max(ex(mid), x0 + 2.0), x0 + uu * s_e - 2.0);
        let yy0 = ey(mid);
        let y = placer.place(x, yy0 + 1.2, (o.text_width)(&text, 2.2, false), 3.0);
        if (y - yy0).abs() > 2.0 {
            kit.p(&[[x, yy0], [x, y - 0.6]], sw(0.13));
        }
        kit.t(&text, x, y, 2.2, St { align: Some("center"), ..St::default() });
        labels.push(mark.to_string());
    }
    // welded mesh: each sheet's outline, a diagonal and its mark, the lap dimensioned once each way, the cover in the notes
    let mut mesh_notes: Vec<String> = Vec::new();
    let info = res.get("info").unwrap_or(&Value::Null);
    for lay in info.get("mesh").and_then(Value::as_array).into_iter().flatten() {
        let ty = &lay["type"];
        let pcs: &[Value] = lay.get("pieces").and_then(Value::as_array).map_or(&[], Vec::as_slice);
        let rx = |u: f64| x0 + u * s_e;
        let ry = |v: f64| y0 + v * s_e;
        let dashed = nu(&lay["face"]) == 1.0;
        for p in pcs {
            let r = &p["rect"];
            let (u0, v0, u1, v1) = (nu(&r[0]), nu(&r[1]), nu(&r[2]), nu(&r[3]));
            let rect = |a0: f64, b0: f64, a1: f64, b1: f64| [[rx(a0), ry(b0)], [rx(a1), ry(b0)], [rx(a1), ry(b1)], [rx(a0), ry(b1)]];
            kit.p(&rect(u0, v0, u1, v1), St { w: Some(0.3), closed: true, dash: dashed, ..St::default() });
            for c in p.get("cuts").and_then(Value::as_array).into_iter().flatten() {
                kit.p(&rect(nu(&c[0]), nu(&c[1]), nu(&c[2]), nu(&c[3])), St { w: Some(0.3), closed: true, dash: dashed, ..St::default() });
            }
            kit.p(&[[rx(u0), ry(v0)], [rx(u1), ry(v1)]], St { w: Some(0.13), dash: dashed, ..St::default() });
            let (cx, cy) = (rx((u0 + u1) / 2.0), ry((v0 + v1) / 2.0));
            let mk = p.get("mark").map_or_else(|| "undefined".to_string(), js::to_js_string);
            let tw = (o.text_width)(&mk, 2.4, false);
            if tw < (u1 - u0) * s_e && 2.4 < (v1 - v0) * s_e {
                kit.t(&mk, cx, cy - 0.8, 2.4, St { align: Some("center"), bold: true, ..St::default() });
            }
            if js::truthy(p.get("mark")) && !labels.contains(&mk) {
                labels.push(mk);
            }
        }
        let ov = |a0: f64, a1: f64, b0: f64, b1: f64| js::min(a1, b1) - js::max(a0, b0);
        let (mut done_h, mut done_v) = (false, false);
        'outer: for i in 0..pcs.len() {
            for j in (i + 1)..pcs.len() {
                if done_h && done_v {
                    break 'outer;
                }
                let (a, b) = (&pcs[i]["rect"], &pcs[j]["rect"]);
                let (a0, a1, a2, a3) = (nu(&a[0]), nu(&a[1]), nu(&a[2]), nu(&a[3]));
                let (b0, b1, b2, b3) = (nu(&b[0]), nu(&b[1]), nu(&b[2]), nu(&b[3]));
                let (du, dv) = (ov(a0, a2, b0, b2), ov(a1, a3, b1, b3));
                if !done_h && du > 1.0 && dv > js::min(a3 - a1, b3 - b1) * 0.9 {
                    let lab = (o.w)("rc.sheet.mesh.lap", &[("len", fmt(du))]);
                    kit.dim_h(rx(js::max(a0, b0)), rx(js::min(a2, b2)), y0 + vv * s_e + 14.0, y0 + vv * s_e + 1.0, du, Some(lab));
                    done_h = true;
                } else if !done_v && dv > 1.0 && du > js::min(a2 - a0, b2 - b0) * 0.9 {
                    let lab = (o.w)("rc.sheet.mesh.lap", &[("len", fmt(dv))]);
                    kit.dim_v(ry(js::max(a1, b1)), ry(js::min(a3, b3)), x0 - 20.0, x0 - 1.0, dv, Some(lab));
                    done_v = true;
                }
            }
        }
        let key = lay.get("key").map_or_else(|| "undefined".to_string(), js::to_js_string);
        let layer = (o.w)(&format!("rc.mesh.layer.{key}"), &[]);
        mesh_notes.push((o.w)(
            "rc.sheet.mesh.layer",
            &[
                ("layer", layer),
                ("dl", fmt(nu(&ty["dL"]))),
                ("pl", fmt(nu(&ty["pL"]))),
                ("dc", fmt(nu(&ty["dC"]))),
                ("pc", fmt(nu(&ty["pC"]))),
                ("len", fmt(nu(&ty["length"]))),
                ("wid", fmt(nu(&ty["width"]))),
                ("end", fmt(nu(&lay["lapEnd"]))),
                ("side", fmt(nu(&lay["lapSide"]))),
                ("cover", fmt(nu(&lay["cover"]))),
            ],
        ));
        mesh_notes.push((o.w)(
            "rc.sheet.mesh.heights",
            &[("outer", fmt(nu(&lay["heights"]["outer"]))), ("inner", fmt(nu(&lay["heights"]["inner"])))],
        ));
    }
    // dimensions: overall, zones of stirrups / ties, laps
    if kind != "column" {
        kit.dim_h(x0, x0 + uu * s_e, y0 - 16.0, y0 - 1.0, uu, None);
    }
    if long {
        kit.dim_v(y0, y0 + vv * s_e, x0 - 12.0, x0 - 1.0, vv, None);
    }
    if kind == "slab" {
        kit.dim_v(y0, y0 + vv * s_e, x0 + uu * s_e + 10.0, x0 + uu * s_e + 1.0, vv, None);
    }
    let zl = if kind == "beam" {
        el.get("stir")
    } else if kind == "column" {
        el.get("ties")
    } else {
        None
    }
    .filter(|z| js::truthy(Some(*z)));
    let stations: Vec<f64> = info.get("stations").and_then(Value::as_array).map(|a| a.iter().map(nu).collect()).unwrap_or_default();
    if let Some(zl) = zl.filter(|_| !stations.is_empty()) {
        let (a, b) = (stations[0], stations[stations.len() - 1]);
        let zone_end = js::min(nu(&zl["ends"]["len"]), (b - a) / 2.0);
        let raw = [0.0, a, a + zone_end, b - zone_end, b, if kind == "beam" { uu } else { vv }];
        let chain: Vec<f64> = raw.iter().enumerate().filter(|(i, v)| *i == 0 || **v > raw[*i - 1] + 0.5).map(|(_, v)| *v).collect();
        for i in 1..chain.len() {
            let (v0, v1) = (chain[i - 1], chain[i]);
            let is_end = (v0 >= a - 0.5 && v1 <= a + zone_end + 0.5) || (v0 >= b - zone_end - 0.5 && v1 <= b + 0.5);
            let is_mid = v0 >= a + zone_end - 0.5 && v1 <= b - zone_end + 0.5;
            // the spacing the bars really have where a rule sets them out ('≤' when it varies), the one asked for otherwise
            let at = |typed: f64, rule: Option<&Value>| -> String {
                let g: Vec<f64> = if js::truthy(rule) {
                    stations
                        .windows(2)
                        .map(|w| (w[1] - w[0], (w[1] + w[0]) / 2.0))
                        .filter(|(_, m)| *m > v0 && *m < v1)
                        .map(|(d, _)| d)
                        .collect()
                } else {
                    Vec::new()
                };
                if g.is_empty() {
                    fmt(typed)
                } else {
                    let (mx, mn) = (js::max_of(g.iter().copied()), js::min_of(g.iter().copied()));
                    format!("{}{}", if mx - mn > 1.0 { "≤ " } else { "" }, fmt(mx))
                }
            };
            let lab = if is_end {
                (o.w)("rc.sheet.zone", &[("s", at(nu(&zl["ends"]["s"]), zl["ends"].get("rule"))), ("len", fmt(v1 - v0))])
            } else if is_mid {
                (o.w)("rc.sheet.zone", &[("s", at(nu(&zl["s"]), zl.get("rule"))), ("len", fmt(v1 - v0))])
            } else {
                fmt(v1 - v0)
            };
            if !long {
                kit.dim_h(x0 + v0 * s_e, x0 + v1 * s_e, y0 - 8.0, y0 - 1.0, v1 - v0, Some(lab));
            } else {
                kit.dim_v(y0 + v0 * s_e, y0 + v1 * s_e, x0 - 5.0, x0 - 1.0, v1 - v0, Some(lab));
            }
        }
    }
    for m in res.get("marks").and_then(Value::as_array).into_iter().flatten() {
        let (p0, p1) = (v3(&m["pts"][0]), v3(&m["pts"][1]));
        kit.p(&[[ex(p0), ey(p0)], [ex(p1), ey(p1)]], sw(0.3));
    }
    for (i, l) in res.get("laps").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let text = (o.w)(
            "rc.sheet.lap",
            &[("len", fmt(nu(&l["provided"]))), ("bar", (o.bar_label)(l.get("bar").and_then(Value::as_str).unwrap_or("undefined")))],
        );
        let at = nu(&l["at"]);
        let step = (i % 3) as f64 * 2.8;
        if !long {
            kit.t(&text, x0 + at * s_e, y0 + vv * s_e + 2.0 + step, 2.0, St { align: Some("center"), ..St::default() });
        } else {
            kit.t(&text, x0 + uu * s_e + 3.0, y0 + js::min(at, vv) * s_e + step, 2.0, St::default());
        }
    }
    // section at the middle
    {
        let ns_ = scale_for(|n| sec_u / n <= 80.0 * k && sec_v / n <= 80.0 * k, 500.0);
        let ss = 1.0 / ns_;
        let cx = s.w - 70.0 * js::max(k, 1.0);
        let cy = s.h / 2.0 + 10.0 * k;
        let sx = |p: V3| cx + (dot(sub(p, sec_o), sec_a) - sec_u / 2.0) * ss;
        let sy = |p: V3| cy + (dot(sub(p, sec_o), sec_b) - sec_v / 2.0) * ss;
        let t = (o.w)("rc.sheet.view.section", &[("scale", format!("1:{}", ns(ns_)))]);
        kit.t(&t, cx, cy + sec_v * ss / 2.0 + 8.0, 3.0, St { bold: true, align: Some("center"), ..St::default() });
        kit.p(
            &[
                [cx - sec_u * ss / 2.0, cy - sec_v * ss / 2.0],
                [cx + sec_u * ss / 2.0, cy - sec_v * ss / 2.0],
                [cx + sec_u * ss / 2.0, cy + sec_v * ss / 2.0],
                [cx - sec_u * ss / 2.0, cy + sec_v * ss / 2.0],
            ],
            St { w: Some(0.5), closed: true, ..St::default() },
        );
        let cut_at = dot(sec_o, sec_n) + 0.0;
        let mut near_tie: Option<(Vec<V3>, &Value)> = None;
        let mut near_d = f64::INFINITY;
        let mut cross_ties: Vec<(Vec<V3>, &Value, f64)> = Vec::new();
        for g in groups {
            let b = (o.bar)(g.get("bar").and_then(Value::as_str).unwrap_or("undefined")).map_or(f64::NAN, |b| b.db);
            let shape = g.get("shape").and_then(Value::as_str).unwrap_or("");
            for pts in g.get("polys").and_then(Value::as_array).into_iter().flatten().map(pts_of) {
                if shape == "CT" {
                    cross_ties.push((pts, g, b));
                    continue;
                }
                if is_tie(shape) {
                    // the tie nearest the cut, drawn whole
                    let d = (dot(pts.get(1).copied().unwrap_or([f64::NAN; 3]), sec_n) - cut_at).abs();
                    if d < near_d {
                        near_d = d;
                        near_tie = Some((pts, g));
                    }
                    continue;
                }
                let tp = tessellate(&pts, rc_of(&g["rc"]), 3);
                for i in 1..tp.len() {
                    let (d0, d1) = (dot(tp[i - 1], sec_n) - cut_at, dot(tp[i], sec_n) - cut_at);
                    if (d0 < 0.0) == (d1 < 0.0) || (d1 - d0).abs() < 1e-9 {
                        continue;
                    }
                    let f = d0 / (d0 - d1);
                    let q = [0, 1, 2].map(|c| tp[i - 1][c] + (tp[i][c] - tp[i - 1][c]) * f);
                    kit.c([sx(q), sy(q)], js::max(0.5, b / 2.0 * ss), St { fill: true, ..St::default() });
                }
            }
        }
        if let Some((pts, g)) = &near_tie {
            let line: Vec<[f64; 2]> = tessellate(pts, rc_of(&g["rc"]), 4).iter().map(|p| [sx(*p), sy(*p)]).collect();
            kit.p(&line, sw(0.3));
        }
        for (pts, g, db) in &cross_ties {
            // and the cross-ties lying on it (up to two bar diameters above)
            let up = match &near_tie {
                Some((nt, _)) => {
                    dot(pts.get(1).copied().unwrap_or([f64::NAN; 3]), sec_n) - dot(nt.get(1).copied().unwrap_or([f64::NAN; 3]), sec_n)
                }
                None => -1.0,
            };
            if up > 0.0 && up <= 2.0 * db + 1.0 {
                let line: Vec<[f64; 2]> = tessellate(pts, rc_of(&g["rc"]), 4).iter().map(|p| [sx(*p), sy(*p)]).collect();
                kit.p(&line, sw(0.3));
            }
        }
        kit.dim_h(cx - sec_u * ss / 2.0, cx + sec_u * ss / 2.0, cy - sec_v * ss / 2.0 - 8.0, cy - sec_v * ss / 2.0 - 1.0, sec_u, None);
        kit.dim_v(cy - sec_v * ss / 2.0, cy + sec_v * ss / 2.0, cx - sec_u * ss / 2.0 - 6.0, cx - sec_u * ss / 2.0 - 1.0, sec_v, None);
    }
    if has_det {
        let bx0 = if long { x0 + uu * s_e + 45.0 } else { x0 };
        let bx1 = s.w - 135.0 * js::max(k, 1.0);
        let by0 = if long { 70.0 * k } else { y0 + vv * s_e + 16.0 };
        let by1 = s.h - 36.0;
        let bw = (bx1 - bx0) / det.len() as f64;
        for (i, d) in det.iter().enumerate() {
            let dr = &d.drawing;
            let dx0 = bx0 + i as f64 * bw;
            let text_h = d.lines.len() as f64 * 3.4 + 7.0;
            let f = js::max(js::min((bw - 6.0) / nu(&dr["w"]), (by1 - by0 - text_h) / nu(&dr["h"])), 0.005);
            kit.t(&d.title, dx0, by1 - 2.0, 3.0, bold);
            for (n, l) in d.lines.iter().enumerate() {
                kit.t(l, dx0, by1 - 7.0 - n as f64 * 3.4, 2.2, St::default());
            }
            let top = by1 - text_h;
            let (xf, yf) = (|v: f64| dx0 + v * f, |v: f64| top - v * f);
            for path in dr.get("paths").and_then(Value::as_array).into_iter().flatten() {
                let d_s = path.get("d").map_or_else(|| "undefined".to_string(), js::to_js_string);
                let pts: Vec<[f64; 2]> = path_points(&d_s).iter().map(|p| [xf(p[0]), yf(p[1])]).collect();
                if pts.len() > 1 {
                    let pk = path.get("k").and_then(Value::as_str).unwrap_or("");
                    let closed = d_s.trim_end_matches(is_ws).ends_with(['Z', 'z']);
                    kit.p(
                        &pts,
                        St {
                            w: Some(if pk == "outline" {
                                0.45
                            } else if pk == "dim" {
                                0.13
                            } else {
                                0.3
                            }),
                            dash: pk == "crack",
                            closed,
                            ..St::default()
                        },
                    );
                }
            }
            for c in dr.get("circles").and_then(Value::as_array).into_iter().flatten() {
                kit.c([xf(nu(&c["cx"])), yf(nu(&c["cy"]))], js::max(0.4, nu(&c["r"]) * f), St { fill: true, ..St::default() });
            }
            for x in dr.get("texts").and_then(Value::as_array).into_iter().flatten() {
                let a = x.get("a").and_then(Value::as_str).unwrap_or("");
                let align = if a == "middle" {
                    "center"
                } else if a == "end" {
                    "right"
                } else {
                    "left"
                };
                let sx_ = x.get("s").map_or_else(|| "undefined".to_string(), js::to_js_string);
                kit.t(
                    &sx_,
                    xf(nu(&x["x"])),
                    yf(nu(&x["y"])),
                    js::min(js::max(22.0 * f, 1.5), 2.4),
                    St { align: Some(align), ..St::default() },
                );
            }
        }
    }
    // notes: cover, materials, the check list's state
    for (i, n) in item.notes.iter().chain(mesh_notes.iter()).take(12).enumerate() {
        kit.t(n, 30.0, 58.0 * k - i as f64 * 3.6, 2.3, St::default());
    }
    let sub2 = (o.w)("rc.sheet.sub", &[("kind", kind_word.clone()), ("code", o.code_name.clone())]);
    let (n, total) = (
        if item.n == 0.0 || item.n.is_nan() { 1.0 } else { item.n },
        if item.total == 0.0 || item.total.is_nan() { 1.0 } else { item.total },
    );
    kit.frame_and_title(&title, Some(&sub2), n, total);
    json!({ "w": s.w, "h": s.h, "paper": s.key, "items": kit.items, "dims": kit.dims, "title": title, "kind": "rc-element", "scale": scale_e, "labels": labels })
}

/// `item` of `placedSheet`: a lapped placed bar or set (`rc-ui.js`): its name, the laps of its first bar (`handbars::placed_laps`), its groups (the
/// pieces, `placedGroups`), the mark of each group by its place in `groups`, the notes.
pub struct PlacedItem<'a> {
    pub name: String,
    pub bars: &'a [crate::rc::barlaps::LapResult],
    pub groups: &'a [Value],
    pub marks: Vec<(usize, String)>,
    pub n: f64,
    pub total: f64,
    pub notes: Vec<String>,
}

/// `placedSheet(item, o)` (MW.1514): the shop drawing of a lapped placed bar: the bar in its view (or views, for a bar out of plane), each piece
/// with its mark and length, each lap with its length and station, a radius at each curved corner, the hooks and cranks in words, the fittings.
pub fn placed_sheet(item: &PlacedItem, o: &Opts) -> Value {
    use crate::rc::barlaps::{across_at, beside_piece, point_at};
    use crate::rc::bars::{attach_hooks, tessellate};
    let mut kit = Kit::new(o);
    let s = kit.s.clone();
    let k = k_of(&s);
    let Some(r) = item.bars.first() else { return Value::Null };
    let line = &r.line;
    let all = &line.pts;
    let v = bar_views(all);
    let outline = tessellate(all, line.rc.clone(), 6);
    let boxes: Vec<Extent> = (0..v.axes.len()).map(|i| extent(&outline.iter().map(|p| v.project(i, *p)).collect::<Vec<_>>())).collect();
    let room_w = s.w - 80.0;
    let room_h = s.h - 150.0 * k - 24.0 * (boxes.len() as f64 - 1.0);
    let uu = js::max_of(boxes.iter().map(|b| b.uu));
    let hh: f64 = boxes.iter().map(|b| b.vv).sum();
    let scale = scale_for(|n| uu / n <= room_w && hh / n <= room_h, SCALES[SCALES.len() - 1]);
    let sc = 1.0 / scale;
    // the views stacked, the first (the bar's plane, or the plane of its first legs) on top
    let base = 70.0 * k + js::max(0.0, (room_h - hh * sc) / 2.0);
    let places: Vec<f64> = (0..boxes.len()).map(|i| base + boxes.iter().skip(i + 1).fold(0.0, |t, q| t + q.vv * sc + 24.0)).collect();
    let onto = |i: usize, p: V3| -> [f64; 2] {
        let q = v.project(i, p);
        let (b, pl) = (boxes.get(i), places.get(i));
        match (b, pl) {
            (Some(b), Some(pl)) => [40.0 + (q[0] - b.u0) * sc, pl + (q[1] - b.v0) * sc],
            _ => [f64::NAN, f64::NAN],
        }
    };
    let title = format!("{} — {}", item.name, (o.w)("rc.sheet.title", &[]));
    let g0 = item.groups.first();
    let bar_name = g0.and_then(|g| g.get("bar")).and_then(Value::as_str).unwrap_or("");
    let db = (o.bar)(bar_name).map_or(f64::NAN, |b| b.db);
    let draw = r.plan.draw.as_str();
    let mut labels: Vec<String> = Vec::new();
    let mark_of = |gi: usize| item.marks.iter().find(|(g, _)| *g == gi).map(|(_, m)| m.as_str());
    let bold = St { bold: true, ..St::default() };
    let centre = St { align: Some("center"), ..St::default() };
    for i in 0..v.axes.len() {
        let key = if v.space { if i > 0 { "rc.sheet.view.square" } else { "rc.sheet.view.first" } } else { "rc.sheet.view.elevation" };
        let head = (o.w)(key, &[("scale", format!("1:{}", js::num_to_string(scale)))]);
        let y0 = places.get(i).copied().unwrap_or(f64::NAN) + boxes.get(i).map_or(f64::NAN, |b| b.vv) * sc + 14.0;
        kit.t(&head, 40.0, y0, 3.0, bold);
        for (j, pc) in r.pieces.iter().enumerate() {
            // side by side: the second bar of each lap is drawn beside the first, at least 0.8 mm apart on paper
            let (qpts, qrc) = if draw == "side" && j % 2 == 1 && !pc.cranked {
                let at = j.checked_sub(1).and_then(|p| r.laps.get(p)).map_or(f64::NAN, |l| l.at);
                beside_piece(&pc.pts, Some(&pc.rc), line, js::max(db, 0.8 * scale), "plane", at, o.lap_arc.unwrap_or(20.0) * db)
            } else {
                (pc.pts.clone(), pc.rc.clone())
            };
            let (hp, hrc) = attach_hooks(&qpts, qrc, r.def, pc.hooks);
            let path: Vec<[f64; 2]> = tessellate(&hp, hrc, 3).iter().map(|p| onto(i, *p)).collect();
            kit.p(&path, sw(0.35));
        }
        if draw != "side" {
            for lap in &r.laps {
                let a = point_at(line, lap.at - lap.len / 2.0);
                let b = point_at(line, lap.at + lap.len / 2.0);
                for m in crate::rc::laps::lap_marks(draw, a.p, b.p, across_at(line, lap.at - lap.len / 2.0), js::max(1.5 * db, 1.6 * scale))
                {
                    let (p0, p1) = (v3(&m["pts"][0]), v3(&m["pts"][1]));
                    kit.p(&[onto(i, p0), onto(i, p1)], sw(0.3));
                }
            }
        }
    }
    if v.space {
        let w = (o.w)("rc.sheet.space", &[]);
        kit.t(&w, 40.0, s.h - 36.0, 3.0, bold);
    }
    let mut place = Placer::default();
    for l in &r.laps {
        let [x, y] = onto(0, point_at(line, l.at).p);
        let txt = format!("{} @ {}", (o.w)("rc.sheet.lap", &[("len", fmt(l.len)), ("bar", (o.bar_label)(bar_name))]), fmt(l.at));
        let yy = place.place(x, y + 4.0, (o.text_width)(&txt, 2.2, false), 3.0);
        kit.t(&txt, x, yy, 2.2, centre);
    }
    for (j, pc) in r.pieces.iter().enumerate() {
        let gi = item.groups.iter().position(|q| {
            (nu(&q["length"]) - pc.length).abs() < 0.5
                && q.get("shape").and_then(Value::as_str) == Some(pc.shape.as_str())
                && q.get("pieceAt").and_then(Value::as_f64) == Some(j as f64)
        });
        let mark = gi.and_then(mark_of).unwrap_or("");
        let [x, y] = onto(0, point_at(line, (pc.s0 + pc.s1) / 2.0).p);
        let txt = format!("{}{}", if mark.is_empty() { String::new() } else { format!("{mark}  ") }, fmt(pc.length));
        let yy = place.place(x, y - 4.0, (o.text_width)(&txt, 2.4, false), 3.0);
        kit.t(&txt, x, yy, 2.4, St { align: Some("center"), bold: true, ..St::default() });
        if !mark.is_empty() {
            labels.push(mark.to_string());
        }
    }
    // MW.1645: the radius at each curved corner, when the bar has its own
    if matches!(line.rc, Rc::Each(_)) {
        for b in &line.bends {
            let [x, y] = onto(0, point_at(line, (b.s0 + b.s1) / 2.0).p);
            let txt = format!("R {}", fmt(b.r));
            let yy = place.place(x, y + 9.0, (o.text_width)(&txt, 2.2, false), 3.0);
            kit.t(&txt, x, yy, 2.2, centre);
            kit.dims.push(json!({ "dir": "r", "value": js::round(b.r), "label": txt }));
        }
    }
    // MW.1656: the hooks and cranks in words, and the fittings' bodies
    let any_ends = item.groups.iter().flat_map(|g| g.get("ends").and_then(Value::as_array).into_iter().flatten()).count() > 0;
    let ends: Vec<Value> = if any_ends {
        (0..2)
            .map(|i| {
                item.groups
                    .iter()
                    .filter_map(|g| g.get("ends").and_then(|e| e.get(i)))
                    .find(|e| e.get("kind").and_then(Value::as_str) != Some("plain"))
                    .cloned()
                    .unwrap_or_else(|| json!({ "kind": "plain" }))
            })
            .collect()
    } else {
        Vec::new()
    };
    let cranks: Vec<Value> =
        item.groups.iter().flat_map(|g| g.get("cranks").and_then(Value::as_array).cloned().unwrap_or_default()).collect();
    let said = end_words(&json!({ "ends": ends, "cranks": cranks }), o);
    if !said.is_empty() {
        kit.t(&said, 40.0, 66.0, 2.6, St::default());
    }
    for g in item.groups {
        for f in g.get("fits").and_then(Value::as_array).into_iter().flatten() {
            let (fp, fd) = (v3(&f["p"]), v3(&f["d"]));
            let [x, y] = onto(0, fp);
            let [x2, y2] = onto(0, [fp[0] + fd[0], fp[1] + fd[1], fp[2] + fd[2]]);
            let l = {
                let h = js::hypot(x2 - x, y2 - y);
                if h == 0.0 || h.is_nan() { 1.0 } else { h }
            };
            let u = [(x2 - x) / l, (y2 - y) / l];
            let kind = f.get("kind").and_then(Value::as_str).unwrap_or("");
            let or = |key: &str, d: f64| {
                let v = nu(&f[key]);
                if v == 0.0 || v.is_nan() { d } else { v }
            };
            let lg = (if kind == "headed" { or("thick", db) } else { or("length", 2.0 * db) }) * sc;
            let half = (match kind {
                "headed" => or("side", 3.0 * db),
                "coupler" => or("dia", 1.6 * db),
                _ => db,
            }) * sc
                / 2.0;
            let c = |s: f64, t: f64| [x + u[0] * s - u[1] * t, y + u[1] * s + u[0] * t];
            let s0 = match kind {
                "threaded" => -lg,
                "coupler" => -lg / 2.0,
                _ => 0.0,
            };
            kit.p(&[c(s0, -half), c(s0 + lg, -half), c(s0 + lg, half), c(s0, half), c(s0, -half)], sw(0.25));
            let words = fit_words(f, o);
            kit.t(&words, x, y - half - 3.0, 2.2, centre);
        }
    }
    for (i, n) in item.notes.iter().enumerate() {
        kit.t(n, 40.0, 60.0 - i as f64 * 4.0, 2.6, St::default());
    }
    kit.frame_and_title(&title, Some(""), item.n, item.total);
    json!({ "w": s.w, "h": s.h, "paper": s.key, "items": kit.items, "dims": kit.dims, "title": title, "kind": "rc-element", "scale": scale, "labels": labels })
}
