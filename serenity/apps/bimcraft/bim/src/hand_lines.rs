//! hand-lines.js (MW.69) — hand-drawn line styles for a view's drawing: a ruled line becomes an uneven one (a slow
//! sideways waver, a little overshoot at each end, for some hands a second pass). The waver comes from a hash of the
//! line's own rounded coordinates and the view key, so the same line gives the same path on every redraw. No DOM
//! (the JavaScript 0.17.0 `app/hand-lines.js`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::indexing_slicing)]

use serde_json::{Map, Value as J};

use crate::js::{self, num_str};
use crate::jsv::{get, jnum, jstr, num, truthy};

#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub rel: f64,
    pub cap: f64,
    pub over: f64,
    pub second: bool,
    pub wvar: f64,
    pub shift: f64,
}
pub const HAND_KEYS: [&str; 4] = ["steady", "loose", "pencil", "ink"];
/// `HANDS[name]`.
pub fn hands(name: &str) -> Option<Hand> {
    let h = |rel, cap, over, second, wvar, shift| Some(Hand { rel, cap, over, second, wvar, shift });
    match name {
        "steady" => h(0.006, 0.6, 1.5, false, 0.0, 0.0),
        "loose" => h(0.02, 1.8, 3.0, false, 0.0, 0.0),
        "pencil" => h(0.01, 0.9, 1.5, true, 0.3, 0.35),
        "ink" => h(0.005, 0.45, 0.8, false, 0.2, 0.0),
        _ => None,
    }
}
/// `HANDS[name]` is truthy in JavaScript for the names every object inherits too ('constructor', 'toString', …).
fn hands_truthy(name: &str) -> bool {
    hands(name).is_some()
        || matches!(
            name,
            "constructor"
                | "__proto__"
                | "toString"
                | "valueOf"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable"
                | "toLocaleString"
                | "__defineGetter__"
                | "__defineSetter__"
                | "__lookupGetter__"
                | "__lookupSetter__"
        )
}
pub const SHORT: f64 = 4.0;
const STEP: f64 = 2.0;
const KNOT: f64 = 18.0;

/// FNV-1a of a string (UTF-16 units) → 32 bits.
fn hash(s: &str) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x01000193);
    }
    h
}
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}
fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}
/// `clampS(s)`: a strength held to 0 to 1 (not a positive number = 0).
pub fn clamp_s(s: f64) -> f64 {
    if s > 0.0 { js::min(1.0, s) } else { 0.0 }
}
fn q(v: f64) -> f64 {
    js::round(v * 10.0) / 10.0
}
/// `maxDev(hand, strength, lenPaper)`: the largest sideways distance from the true line, in paper mm.
pub fn max_dev(hand: &str, strength: f64, len_paper: f64) -> f64 {
    let Some(h) = hands(hand) else { return if hands_truthy(hand) { f64::NAN } else { 0.0 } };
    clamp_s(strength) * js::min(h.cap, h.rel * len_paper) * if h.second { 2.0 } else { 1.0 }
}
fn wave(r: &mut Rng, n: usize, closed: bool) -> impl Fn(f64) -> f64 {
    let mut v: Vec<f64> = (0..n).map(|_| r.next() * 2.0 - 1.0).collect();
    if closed {
        if let Some(f) = v.first().copied() {
            v.push(f);
        }
    }
    move |t: f64| {
        let x = js::min(js::max(t, 0.0), 1.0) * (v.len() as f64 - 1.0);
        let i = js::min(x.floor(), v.len() as f64 - 2.0) as usize;
        let (a, b) = (v.get(i).copied().unwrap_or(0.0), v.get(i + 1).copied().unwrap_or(0.0));
        a + (b - a) * smooth(x - i as f64)
    }
}
/// `polylineCount(lenPaper)`.
pub fn polyline_count(len_paper: f64) -> usize {
    js::max(1.0, js::round(len_paper / KNOT)) as usize
}
fn samples(len_paper: f64) -> usize {
    js::max(2.0, (len_paper / STEP).ceil()) as usize
}
/// The options of a stroke: the view key and paper mm per model unit.
#[derive(Clone, Copy, Debug)]
pub struct Opts<'a> {
    pub key: &'a str,
    pub paper: f64,
}
impl Opts<'_> {
    fn paper(&self) -> f64 {
        if self.paper > 0.0 { self.paper } else { 1.0 }
    }
}
type Poly = Vec<[f64; 2]>;

/// `handPath(seg, hand, strength, opts)`: [polyline…].
pub fn hand_path(seg: [f64; 4], hand: &str, strength: f64, opts: &Opts) -> Vec<Poly> {
    let [x0, y0, x1, y1] = seg;
    let s = clamp_s(strength);
    let Some(h) = hands(hand).filter(|_| s != 0.0) else { return vec![vec![[x0, y0], [x1, y1]]] };
    let paper = opts.paper();
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = js::hypot3(dx, dy, 0.0);
    let lp = len * paper;
    if !(lp >= SHORT) {
        return vec![vec![[x0, y0], [x1, y1]]];
    }
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let seed = hash(&format!("{}|{},{},{},{}", opts.key, num_str(q(x0)), num_str(q(y0)), num_str(q(x1)), num_str(q(y1))));
    let amp = s * js::min(h.cap, h.rel * lp) / paper;
    let mut r = Rng(seed);
    let o0 = s * h.over * (0.4 + 0.6 * r.next()) / paper;
    let o1 = s * h.over * (0.4 + 0.6 * r.next()) / paper;
    let pass = |r2: &mut Rng| -> Poly {
        let w = wave(r2, polyline_count(lp) + 1, false);
        let n = samples(lp);
        let (a, b) = (-o0, len + o1);
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let along = a + (b - a) * t;
                let off = amp * w(t);
                [x0 + ux * along + nx * off, y0 + uy * along + ny * off]
            })
            .collect()
    };
    let mut out = vec![pass(&mut r)];
    if h.second {
        let mut r2 = Rng(seed ^ 0x9e3779b9);
        out.push(pass(&mut r2));
    }
    out
}

/// `handArc(cx, cy, r, a0, a1, hand, strength, opts)`: an arc (radians); a full turn comes back closed.
pub fn hand_arc(cx: f64, cy: f64, rad: f64, a0: f64, a1: f64, hand: &str, strength: f64, opts: &Opts) -> Vec<Poly> {
    let h = hands(hand);
    let s = clamp_s(strength);
    let paper = opts.paper();
    let full = (a1 - a0).abs() >= std::f64::consts::PI * 2.0 - 1e-9;
    let span = if full { std::f64::consts::PI * 2.0 } else { a1 - a0 };
    let lp = span.abs() * rad * paper;
    let n = js::max(if full { 12.0 } else { 2.0 }, (lp / STEP).ceil()) as usize;
    let true_arc = || -> Poly {
        let mut o: Poly = (0..=n)
            .map(|i| {
                let a = a0 + span * (i as f64 / n as f64);
                [cx + rad * a.cos(), cy + rad * a.sin()]
            })
            .collect();
        if full {
            o[n] = o[0];
        }
        o
    };
    let Some(h) = h.filter(|_| s != 0.0 && lp >= SHORT) else { return vec![true_arc()] };
    let seed =
        hash(&format!("{}|a{},{},{},{},{}", opts.key, num_str(q(cx)), num_str(q(cy)), num_str(q(rad)), num_str(q(a0)), num_str(q(a1))));
    let amp = s * js::min(h.cap, h.rel * lp) / paper;
    let over = if full { 0.0 } else { s * h.over / paper / rad };
    let pass = |r: &mut Rng| -> Poly {
        let w = wave(r, polyline_count(lp) + 1, full);
        let b0 = a0 - over;
        let bs = span + if span >= 0.0 { 2.0 * over } else { -2.0 * over };
        let mut out: Poly = (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let a = if full { a0 + span * t } else { b0 + bs * t };
                let rr = rad + amp * w(t);
                [cx + rr * a.cos(), cy + rr * a.sin()]
            })
            .collect();
        if full {
            out[n] = out[0];
        }
        out
    };
    let mut out = vec![pass(&mut Rng(seed))];
    if h.second {
        out.push(pass(&mut Rng(seed ^ 0x9e3779b9)));
    }
    out
}
/// `handPoly(pts, closed, hand, strength, opts)`: every edge by `hand_path`.
pub fn hand_poly(pts: &[[f64; 2]], closed: bool, hand: &str, strength: f64, opts: &Opts) -> Vec<Poly> {
    let n = pts.len();
    let mut out = Vec::new();
    let edges = if closed { n } else { n.saturating_sub(1) };
    for i in 0..edges {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.extend(hand_path([a[0], a[1], b[0], b[1]], hand, strength, opts));
    }
    out
}
/// The style one hand-drawn thing is made with (`H = { hand, strength, key, paper }`).
#[derive(Clone, Copy, Debug)]
pub struct Style<'a> {
    pub hand: &'a str,
    pub strength: f64,
    pub key: &'a str,
    pub paper: f64,
}
impl Style<'_> {
    fn opts(&self) -> Opts<'_> {
        Opts { key: self.key, paper: self.paper }
    }
}
fn passes(list: Vec<Poly>) -> Vec<(Poly, usize)> {
    list.into_iter().enumerate().map(|(i, p)| (p, i)).collect()
}
/// `handStrokes(pts, closed, H)`: the strokes of one hand-drawn thing as (points, pass).
pub fn hand_strokes(pts: &[[f64; 2]], closed: bool, h: &Style) -> Vec<(Poly, usize)> {
    let n = pts.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    let mut out = Vec::new();
    for i in 0..edges {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.extend(passes(hand_path([a[0], a[1], b[0], b[1]], h.hand, h.strength, &h.opts())));
    }
    out
}
/// `handSegStrokes(a, H)`: flat segments [x1, y1, x2, y2, …].
pub fn hand_seg_strokes(a: &[f64], h: &Style) -> Vec<(Poly, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < a.len() {
        out.extend(passes(hand_path([a[i], a[i + 1], a[i + 2], a[i + 3]], h.hand, h.strength, &h.opts())));
        i += 4;
    }
    out
}
/// `handArcStrokes(a, H)` for an arc `{ c, r, a0, a1 }`.
pub fn hand_arc_strokes(c: [f64; 2], r: f64, a0: f64, a1: f64, h: &Style) -> Vec<(Poly, usize)> {
    passes(hand_arc(c[0], c[1], r, js::min(a0, a1), js::max(a0, a1), h.hand, h.strength, &h.opts()))
}
/// `fade(v, alpha)`: on paper a pass has no opacity; a lighter line is mixed towards white.
pub fn fade(v: f64, alpha: f64) -> f64 {
    1.0 - (1.0 - v) * alpha
}
/// `passLook(hand, pass)` → (alpha, wMul).
pub fn pass_look(hand: &str, pass: usize) -> (f64, f64) {
    let Some(h) = hands(hand) else { return if hands_truthy(hand) { (f64::NAN, f64::NAN) } else { (1.0, 1.0) } };
    (if pass != 0 { 1.0 - js::max(0.3, h.shift + 0.25) } else { 1.0 - h.shift * 0.4 }, 1.0 - h.wvar * if pass != 0 { 0.4 } else { 0.15 })
}
/// `normHand(h)`: a stored { hand, strength } made safe; None when there is none.
pub fn norm_hand(h: Option<&J>) -> Option<J> {
    let h = h.filter(|x| truthy(Some(x)))?;
    let name = match get(h, "hand") {
        Some(J::String(s)) => s.as_str(),
        _ => "",
    };
    let mk = |hand: &str, s: f64| {
        let mut m = Map::new();
        m.insert("hand".into(), jstr(hand));
        m.insert("strength".into(), jnum(s));
        Some(J::Object(m))
    };
    if name == "ruled" {
        return mk("ruled", 0.0);
    }
    if hands_truthy(name) && matches!(get(h, "hand"), Some(J::String(_))) && num(get(h, "strength")).is_finite() {
        return mk(name, clamp_s(num(get(h, "strength"))));
    }
    None
}
/// `drawnHand(h)`: the style to draw with, or None when the view is ruled → (hand, strength, key).
pub fn drawn_hand(h: Option<&J>) -> Option<(String, J, Option<J>)> {
    let h = h.filter(|x| truthy(Some(x)))?;
    let name = match get(h, "hand") {
        Some(J::String(s)) => s.clone(),
        _ => return None,
    };
    let st = get(h, "strength");
    // `h.strength > 0` compares as numbers (a numeric string counts, null does not)
    let s = match st {
        Some(J::String(t)) => js::str_num(t),
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(J::Bool(true)) => 1.0,
        _ => f64::NAN,
    };
    if hands_truthy(&name) && s > 0.0 {
        return Some((name, get(h, "strength").cloned().unwrap_or(J::Null), get(h, "key").cloned()));
    }
    None
}
