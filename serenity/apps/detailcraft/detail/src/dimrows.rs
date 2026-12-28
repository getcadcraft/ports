//! dimrows.js — a row of dimensions on a part or assembly drawing that stays readable when the stations sit close together. No DOM.
//!
//!   `spacings(vals, group)` → [{ a, b, n, label, each }]   the spaces between sorted positions: equal ones in a row become one, "3 @ 75 = 225"
//!   `spread(at, gap, lo, hi)` → [number]            the same places pushed apart to at least `gap`, each as near its own as it can be
//!   `row_h(draw, o)` / `row_v(draw, o)` → number    draws the row; returns how far out it reaches (paper mm), for what comes after it
//!     draw = a [`Draw`] (P, T, rec, dim, begin, end)
//!     o = a [`Row`] { vals (model mm, sorted), at (model → paper), line (the dimension line), from (the extension lines' start), ord, lo, hi }
//!     ord: `always` | `need` = running positions from the first station under the row, always or only when a figure has no room
//!
//! A figure with no room between its ticks is left out of the chain, never printed over its neighbour; the running positions then
//! give it. The figures of a chain add up to its overall length: each is the difference of two rounded positions. A repeated space
//! that is not a whole number keeps one decimal ("3 @ 63.5 = 190.5").

use crate::dim_adjust::sig_of;
use crate::dim_style::{dim_style, row_ord, spread as far};
use crate::js::{max_of, min, num_to_string, round, str_to_number};
use crate::pdf::text_width;
use crate::sheet_units::{ftin, len_text};
use serde_json::{Map, Value};

const THIN: f64 = 0.18;
const TICK: f64 = 0.35;
/// mm: spaces this close are the same space
const SAME: f64 = 0.3;

fn fig() -> f64 {
    dim_style().h
}
fn gap_of() -> f64 {
    fig() + 0.5
}
fn one(v: f64) -> String {
    if ftin() { len_text(v) } else { num_to_string(round(v * 10.0) / 10.0) }
}

/// One space (or run of equal spaces) of a row.
#[derive(Clone, Debug)]
pub struct Spacing {
    pub a: f64,
    pub b: f64,
    pub n: f64,
    pub each: f64,
    /// the figure of a single space (`v` is undefined for a run)
    pub v: Option<f64>,
    pub label: String,
}
/// `spacings(vals, group)`: the spaces between sorted positions; the JS default for `group` is the style's `group`.
pub fn spacings(vals: &[f64], group: bool) -> Vec<Spacing> {
    let mut out = Vec::new();
    let Some(&zero) = vals.first() else { return out };
    let pos = |v: f64| round(v - zero);
    let mut i = 1;
    while i < vals.len() {
        let d = vals[i] - vals[i - 1];
        let mut j = i;
        while j + 1 < vals.len() && (vals[j + 1] - vals[j] - d).abs() <= SAME {
            j += 1;
        }
        let n = (j - i + 1) as f64;
        let (a, b) = (vals[i - 1], vals[j]);
        let each = (b - a) / n;
        let whole = (each - round(each)).abs() < 0.05;
        if group && (n >= 3.0 || (n == 2.0 && !whole)) {
            let label = format!(
                "{} @ {} = {}",
                num_to_string(n),
                if whole { len_text(round(each)) } else { one(each) },
                if whole { len_text(round(each) * n) } else { one(b - a) }
            );
            out.push(Spacing { a, b, n, each, v: None, label });
            i = j + 1;
        } else {
            let v = pos(vals[i]) - pos(a);
            out.push(Spacing { a, b: vals[i], n: 1.0, each: d, v: Some(v), label: len_text(v) });
            i += 1;
        }
    }
    out
}

/// `spread(at, gap, lo, hi)`: the same places pushed apart to at least `gap`, each as near its own as it can be. Pass
/// `f64::NEG_INFINITY` and `f64::INFINITY` for the JS defaults of `lo` and `hi`.
pub fn spread(at: &[f64], gap: f64, lo: f64, hi: f64) -> Vec<f64> {
    if at.is_empty() {
        return vec![];
    }
    let g = if (hi - lo).is_finite() && at.len() > 1 { min(gap, (hi - lo) / (at.len() as f64 - 1.0)) } else { gap };
    // { n, sum of (place − its offset) }
    let mut groups: Vec<(f64, f64)> = Vec::new();
    for &v in at {
        groups.push((1.0, v));
        while groups.len() > 1 {
            let q = groups[groups.len() - 1];
            let p = groups[groups.len() - 2];
            if p.1 / p.0 + p.0 * g <= q.1 / q.0 + 1e-9 {
                break;
            }
            groups.pop();
            let k = groups.len() - 1;
            groups[k].1 += q.1 - q.0 * p.0 * g;
            groups[k].0 += q.0;
        }
    }
    let mut out = Vec::new();
    for q in &groups {
        let mut i = 0.0;
        while i < q.0 {
            out.push(q.1 / q.0 + i * g);
            i += 1.0;
        }
    }
    let n = out.len();
    for (i, o) in out.iter_mut().enumerate() {
        *o = crate::js::max(*o, lo + i as f64 * g);
    }
    for i in (0..n).rev() {
        out[i] = min(out[i], hi - (n - 1 - i) as f64 * g);
    }
    out
}

/// What a sheet builder gives a row to draw with (`draw`).
pub trait Draw {
    /// `P(points, style)`: a path of the given pen width
    fn p(&mut self, pts: Vec<[f64; 2]>, w: f64);
    /// `T(text, x, y, h, opts)`: `opts` = align, rot and whatever `dim` gave
    fn t(&mut self, s: &str, x: f64, y: f64, h: f64, align: &str, rot: f64, extra: Option<Map<String, Value>>);
    /// `rec(value, extra)`: record what a figure measures
    fn rec(&mut self, value: f64, extra: Map<String, Value>);
    /// `dim?.(dir, from, line, a, b, value)`: the options that make the figure a DIMENSION (None: the draw has no `dim`)
    fn dim(&mut self, _dir: &str, _from: f64, _line: f64, _a: f64, _b: f64, _value: f64) -> Option<Map<String, Value>> {
        None
    }
    /// `begin?.(dir, from, sig)` (dim-adjust.js)
    fn begin(&mut self, _dir: &str, _from: f64, _sig: &str) {}
    /// `end?.()`
    fn end(&mut self) {}
}
/// A row to draw.
pub struct Row<'a> {
    /// model mm, sorted
    pub vals: &'a [f64],
    /// model → paper
    pub at: &'a dyn Fn(f64) -> f64,
    /// the dimension line
    pub line: f64,
    /// the extension lines' start
    pub from: f64,
    /// `always` | `need`
    pub ord: &'a str,
    pub lo: f64,
    pub hi: f64,
}

#[derive(Clone, Debug)]
struct Seg {
    s: Spacing,
    p: f64,
    q: f64,
    tw: f64,
    fits: bool,
    /// `s.out`: false is 0 here (both are falsy)
    out: f64,
    beside: f64,
}
struct Plan {
    segs: Vec<Seg>,
    h: f64,
    running: bool,
}
/// What both directions share: which figures fit, and whether the running positions are drawn.
fn plan(o: &Row) -> Plan {
    let h = fig();
    let ord = row_ord(o.ord);
    let st = dim_style();
    let chain = st.style != "running";
    let mut segs: Vec<Seg> = spacings(o.vals, st.group)
        .into_iter()
        .map(|s| {
            let (p, q) = ((o.at)(s.a), (o.at)(s.b));
            let tw = text_width(&s.label, h, false);
            Seg { s, p, q, tw, fits: false, out: 0.0, beside: 0.0 }
        })
        .collect();
    for s in segs.iter_mut() {
        s.fits = (s.q - s.p).abs() >= s.tw + 1.4;
    }
    let n = segs.len();
    let last = n as isize - 1;
    for (i, s) in segs.iter_mut().enumerate() {
        // the first and the last may stand outside the row
        s.out = if !s.fits && n > 1 {
            if i == 0 {
                -1.0
            } else if i as isize == last {
                1.0
            } else {
                0.0
            }
        } else {
            0.0
        };
    }
    // a repeated space too short for its figure: the figure stands in the space beside it when that one has room to spare
    for i in 0..n {
        let (sn, sfits, stw) = (segs[i].s.n, segs[i].fits, segs[i].tw);
        if sn < 2.0 || sfits {
            continue;
        }
        let room = |o: Option<&Seg>| o.is_some_and(|o| o.fits && (o.q - o.p).abs() >= o.tw + 2.0 * (stw + 2.4));
        let side = if room(segs.get(i + 1)) {
            1.0
        } else if i > 0 && room(segs.get(i - 1)) {
            -1.0
        } else {
            0.0
        };
        if side != 0.0 {
            segs[i].beside = side;
            segs[i].out = 0.0;
        }
    }
    let tight = segs.iter().any(|s| !s.fits && s.out == 0.0 && s.beside == 0.0);
    let running = o.vals.len() > 2 && (!chain || ord == "always" || (ord == "need" && tight));
    Plan { segs: if chain { segs } else { vec![] }, h, running }
}
/// What makes a figure of the row a DIMENSION in DWG and DXF (dwgout.js), where the sheet asks for it: it carries what it measures.
fn measured(draw: &mut dyn Draw, s: &Seg, dir: &str, from: f64, line: f64) -> Option<Map<String, Value>> {
    if s.s.n == 1.0 && (str_to_number(&s.s.label) - (s.s.b - s.s.a)).abs() > 0.5 {
        return None; // a figure rounded with its chain (up to 1 off its own space) stays text
    }
    draw.dim(dir, from, line, s.p, s.q, s.s.b - s.s.a)
}
fn record(draw: &mut dyn Draw, s: &Seg) {
    let mut i = 0.0;
    while i < s.s.n {
        if s.s.n > 1.0 {
            let mut m = Map::new();
            m.insert("run".into(), Value::String(s.s.label.clone()));
            draw.rec(round(s.s.each), m);
        } else {
            draw.rec(s.s.v.unwrap_or_else(|| str_to_number(&s.s.label)), Map::new());
        }
        i += 1.0;
    }
}
/// Where a figure's middle goes along the line; None = no room for it.
fn place(s: &Seg) -> Option<f64> {
    if s.fits {
        return Some((s.p + s.q) / 2.0);
    }
    let side = if s.out != 0.0 { s.out } else { s.beside };
    if side == 0.0 {
        None
    } else if side < 0.0 {
        Some(s.p - s.tw / 2.0 - 1.2)
    } else {
        Some(s.q + s.tw / 2.0 + 1.2)
    }
}
fn tracked(draw: &mut dyn Draw, dir: &str, o: &Row, f: fn(&mut dyn Draw, &Row) -> f64) -> f64 {
    draw.begin(dir, o.from, &format!("r{}", sig_of(o.vals)));
    let r = f(draw, o);
    draw.end();
    r
}
/// `rowH(draw, o)`: a row under a view: `line` and `from` are paper y, line below from.
pub fn row_h(draw: &mut dyn Draw, o: &Row) -> f64 {
    tracked(draw, "h", o, row_h0)
}
/// `rowV(draw, o)`: a row beside a view: `line` and `from` are paper x; it grows away from the view, to either side.
pub fn row_v(draw: &mut dyn Draw, o: &Row) -> f64 {
    tracked(draw, "v", o, row_v0)
}
fn text_of(vals: &[f64]) -> Vec<String> {
    let z = vals.first().copied().unwrap_or(f64::NAN);
    vals.iter().map(|v| len_text(round(v - z))).collect()
}
fn row_h0(draw: &mut dyn Draw, o: &Row) -> f64 {
    let Plan { segs, running, h } = plan(o);
    let (vals, at, y, from) = (o.vals, o.at, o.line, o.from);
    for &v in vals {
        draw.p(vec![[at(v), from], [at(v), y - 1.5]], THIN);
        draw.p(vec![[at(v) - 0.9, y - 0.9], [at(v) + 0.9, y + 0.9]], TICK);
    }
    let (v0, v1) = (vals.first().copied().unwrap_or(f64::NAN), vals.last().copied().unwrap_or(f64::NAN));
    draw.p(vec![[at(v0), y], [at(v1), y]], THIN);
    for s in &segs {
        record(draw, s);
        if let Some(c) = place(s) {
            let extra = measured(draw, s, "h", from, y);
            draw.t(&s.s.label, c, y + 0.8, h, "center", 0.0, extra);
        }
    }
    if !running {
        return y - 1.5;
    }
    let text = text_of(vals);
    if segs.is_empty() {
        // positions only: they are what is dimensioned
        for s in text.iter().skip(1) {
            let mut m = Map::new();
            m.insert("from".into(), serde_json::json!(0));
            draw.rec(str_to_number(s), m);
        }
    }
    let pts: Vec<f64> = vals.iter().map(|v| at(*v)).collect();
    let xs = spread(&pts, gap_of(), o.lo, o.hi);
    let (a, b) = (far(3.7), far(4.2));
    for (i, v) in vals.iter().enumerate() {
        draw.p(vec![[at(*v), y - 1.5], [xs[i], y - a]], THIN);
        draw.t(&text[i], xs[i] + far(0.8), y - b, h, "right", std::f64::consts::PI / 2.0, None);
    }
    y - b - max_of(text.iter().map(|s| text_width(s, h, false)))
}
fn row_v0(draw: &mut dyn Draw, o: &Row) -> f64 {
    let Plan { segs, running, h } = plan(o);
    let (vals, at, x, from) = (o.vals, o.at, o.line, o.from);
    let sg = if x < from { -1.0 } else { 1.0 };
    for &v in vals {
        draw.p(vec![[from, at(v)], [x + sg * 1.5, at(v)]], THIN);
        draw.p(vec![[x - 0.9, at(v) - 0.9], [x + 0.9, at(v) + 0.9]], TICK);
    }
    let (v0, v1) = (vals.first().copied().unwrap_or(f64::NAN), vals.last().copied().unwrap_or(f64::NAN));
    draw.p(vec![[x, at(v0)], [x, at(v1)]], THIN);
    for s in &segs {
        record(draw, s);
        if let Some(c) = place(s) {
            let extra = measured(draw, s, "v", from, x);
            draw.t(&s.s.label, x - 0.8, c, h, "center", std::f64::consts::PI / 2.0, extra);
        }
    }
    if !running {
        return x + sg * 1.5;
    }
    let text = text_of(vals);
    if segs.is_empty() {
        for s in text.iter().skip(1) {
            let mut m = Map::new();
            m.insert("from".into(), serde_json::json!(0));
            draw.rec(str_to_number(s), m);
        }
    }
    let pts: Vec<f64> = vals.iter().map(|v| at(*v)).collect();
    let ys = spread(&pts, gap_of(), o.lo, o.hi);
    let (a, b) = (far(3.7), far(4.2));
    for (i, v) in vals.iter().enumerate() {
        draw.p(vec![[x + sg * 1.5, at(*v)], [x + sg * a, ys[i]]], THIN);
        draw.t(&text[i], x + sg * b, ys[i] - far(0.8), h, if sg < 0.0 { "right" } else { "left" }, 0.0, None);
    }
    x + sg * (b + max_of(text.iter().map(|s| text_width(s, h, false))))
}
