//! sheet-drawn.js (BimCraft 0.17.0, MW.1507): the views a sheet draws from plain numbers: the site plan, the roof plan and a build-up detail.
//! No DOM, no IFC. A view is `{ ref, title, scales, boundsAt(ratio) → { x0, y0, x1, y1 } mm, items(P, k) → sheet items, label?(ratio) }`; `P` maps
//! the view's millimetres to sheet millimetres, `k` = 1 / ratio. The sheet items are JSON objects (`{ t: 'line' | 'fill' | 'text', .. }`) as
//! the sheet composer takes them. The data is read from the model by sheet-drawn-data.js (not in this module).
//!
//! The input `d` of each view is the JSON the JavaScript reads; the words (`len`, `setback`, `line`, `total`, `side`) are the caller's.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J};

use crate::dim_ends::Active;
use crate::js;
use crate::jsv::{self, jnum, jobj, jstr, sstr, sval};
use crate::plan_turn::north_arrow;

/// A point in sheet millimetres.
const PT: f64 = 25.4 / 72.0;
type Pt = [f64; 2];
/// The view's millimetres → sheet millimetres.
pub type Proj<'a> = &'a dyn Fn(Pt) -> Pt;

/// `{ x0, y0, x1, y1 }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    pub fn to_json(&self) -> J {
        jobj(vec![("x0", jnum(self.x0)), ("y0", jnum(self.y0)), ("x1", jnum(self.x1)), ("y1", jnum(self.y1))])
    }
}

/// The words a view prints: the caller's translations.
pub struct Words<'a> {
    pub len: &'a dyn Fn(f64) -> String,
    pub setback: &'a dyn Fn(&str) -> String,
    pub line: &'a dyn Fn(&str) -> String,
    pub total: &'a dyn Fn(&str) -> String,
    pub side: &'a dyn Fn(&str) -> String,
}

/// `scalesOf(kind, metric)`: the ratios a kind of view is drawn at, largest drawing first.
pub fn scales_of(kind: &str, metric: bool) -> Vec<f64> {
    let (m, i): (&[f64], &[f64]) = match kind {
        "site" => (&[100.0, 200.0, 500.0, 1000.0], &[120.0, 240.0, 480.0, 1200.0]),
        "roof" => (&[50.0, 100.0, 200.0, 500.0], &[48.0, 96.0, 192.0, 384.0]),
        "buildup" => (&[5.0, 10.0, 20.0], &[4.0, 8.0, 16.0]),
        _ => (&[], &[]),
    };
    (if metric { m } else { i }).to_vec()
}

fn us_label(r: f64) -> &'static str {
    if r == 4.0 {
        "3\" = 1'-0\""
    } else if r == 8.0 {
        "1 1/2\" = 1'-0\""
    } else if r == 16.0 {
        "3/4\" = 1'-0\""
    } else {
        ""
    }
}

fn empty() -> Bounds {
    Bounds { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY }
}
fn grow(b: &mut Bounds, pts: &[Pt]) {
    for [x, y] in pts {
        if *x < b.x0 {
            b.x0 = *x;
        }
        if *x > b.x1 {
            b.x1 = *x;
        }
        if *y < b.y0 {
            b.y0 = *y;
        }
        if *y > b.y1 {
            b.y1 = *y;
        }
    }
}
fn pad_by(b: &Bounds, p: f64) -> Bounds {
    Bounds { x0: b.x0 - p, y0: b.y0 - p, x1: b.x1 + p, y1: b.y1 + p }
}
fn mid(a: Pt, b: Pt) -> Pt {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}
/// `along(a, b)`: the angle of a line in degrees, turned to read upright (-90 to 90).
pub fn along(a: Pt, b: Pt) -> f64 {
    let mut d = (b[1] - a[1]).atan2(b[0] - a[0]) * 180.0 / std::f64::consts::PI;
    if d > 90.01 {
        d -= 180.0;
    }
    if d <= -89.99 {
        d += 180.0;
    }
    d
}
fn hypot(a: Pt, b: Pt) -> f64 {
    js::hypot3(b[0] - a[0], b[1] - a[1], 0.0)
}
fn pt_json(p: Pt) -> J {
    J::Array(vec![jnum(p[0]), jnum(p[1])])
}
fn pts_json(pts: &[Pt]) -> J {
    J::Array(pts.iter().map(|p| pt_json(*p)).collect())
}
fn proj_all(p: Proj, pts: &[Pt]) -> Vec<Pt> {
    pts.iter().map(|q| p(*q)).collect()
}

/// A point `[x, y]` read the way the JavaScript reads it (`undefined` is NaN).
fn pt_of(v: &J) -> Pt {
    match v {
        J::Array(a) => [jsv::num(a.first()), jsv::num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pts_of(v: Option<&J>) -> Vec<Pt> {
    match v {
        Some(J::Array(a)) => a.iter().map(pt_of).collect(),
        _ => Vec::new(),
    }
}
fn polys_of(v: Option<&J>) -> Vec<Vec<Pt>> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| pts_of(Some(p))).collect(),
        _ => Vec::new(),
    }
}
fn list_of(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}

fn line(out: &mut Vec<J>, p: Proj, pts: &[Pt], w: f64, more: Vec<(&str, J)>) {
    let mut m = Map::new();
    m.insert("t".into(), jstr("line"));
    m.insert("pts".into(), pts_json(&proj_all(p, pts)));
    m.insert("w".into(), jnum(w));
    m.insert("g".into(), jnum(0.0));
    for (k, v) in more {
        m.insert(k.to_string(), v);
    }
    out.push(J::Object(m));
}
fn ring(out: &mut Vec<J>, p: Proj, poly: &[Pt], w: f64, more: Vec<(&str, J)>) {
    let mut v = poly.to_vec();
    if let Some(f) = poly.first() {
        v.push(*f);
    }
    line(out, p, &v, w, more);
}
fn text(out: &mut Vec<J>, at: Pt, s: &J, size: f64, more: Vec<(&str, J)>) {
    let mut m = Map::new();
    m.insert("t".into(), jstr("text"));
    m.insert("s".into(), s.clone());
    m.insert("x".into(), jnum(at[0]));
    m.insert("y".into(), jnum(at[1]));
    m.insert("size".into(), jnum(size));
    m.insert("align".into(), jstr("center"));
    for (k, v) in more {
        m.insert(k.to_string(), v);
    }
    out.push(J::Object(m));
}
fn fill(out: &mut Vec<J>, polys: &[Vec<Pt>], g: f64, extra: Option<J>) {
    let mut m = Map::new();
    m.insert("t".into(), jstr("fill"));
    m.insert("polys".into(), J::Array(polys.iter().map(|p| pts_json(p)).collect()));
    m.insert("g".into(), jnum(g));
    if let Some(e) = extra {
        m.insert("lh".into(), e);
    }
    out.push(J::Object(m));
}
fn centre(poly: &[Pt]) -> Pt {
    let n = poly.len() as f64;
    poly.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n])
}
fn floats(v: &[f64]) -> J {
    J::Array(v.iter().map(|x| jnum(*x)).collect())
}

/// A north mark at sheet point `at`.
fn north(out: &mut Vec<J>, at: Pt, dir: Pt) {
    let (shaft, head, letter) = north_arrow(dir);
    let r = 5.0;
    let q = |p: Pt| [at[0] + p[0] * r, at[1] + p[1] * r];
    let sh: Vec<Pt> = shaft.iter().map(|p| q(*p)).collect();
    let hd: Vec<Pt> = head.iter().map(|p| q(*p)).collect();
    let mut m = Map::new();
    m.insert("t".into(), jstr("line"));
    m.insert("pts".into(), pts_json(&sh));
    m.insert("w".into(), jnum(0.35));
    m.insert("g".into(), jnum(0.0));
    out.push(J::Object(m));
    fill(out, &[hd], 0.0, None);
    let l = q(letter);
    text(out, [l[0], l[1] - 1.0], &jstr("N"), 8.0, vec![("bold", J::Bool(true))]);
}

/// `barLength(ratio, metric)`: a scale bar's length, about 40 mm on paper, a round number of metres or feet: `(mm, n, unit)`.
pub fn bar_length(ratio: f64, metric: bool) -> (f64, f64, &'static str) {
    let want = 40.0 * ratio;
    let unit = if metric { 1000.0 } else { 304.8 };
    let steps = [1.0, 2.0, 4.0, 8.0, 10.0, 20.0, 40.0, 80.0, 100.0, 200.0, 400.0];
    let mut n = steps[0];
    for s in steps {
        if s * unit <= want * 1.25 {
            n = s;
        }
    }
    (n * unit, n, if metric { "m" } else { "ft" })
}

/// A scale bar with its left end at sheet point `at`: four equal parts of a round length.
fn scale_bar(out: &mut Vec<J>, at: Pt, k: f64, metric: bool) {
    let (bmm, bn, bunit) = bar_length(1.0 / k, metric);
    let w = bmm * k;
    let [x, y] = at;
    for i in 0..4 {
        let a = x + (w * f64::from(i)) / 4.0;
        let c = x + (w * f64::from(i + 1)) / 4.0;
        let mut m = Map::new();
        m.insert("t".into(), jstr("line"));
        m.insert("pts".into(), pts_json(&[[a, y], [c, y], [c, y + 1.6], [a, y + 1.6], [a, y]]));
        m.insert("w".into(), jnum(0.18));
        m.insert("g".into(), jnum(0.0));
        out.push(J::Object(m));
        if i % 2 == 0 {
            fill(out, &[vec![[a, y], [c, y], [c, y + 1.6], [a, y + 1.6]]], 0.0, None);
        }
    }
    text(out, [x, y + 2.6], &jstr("0"), 6.0, vec![]);
    text(out, [x + w, y + 2.6], &jstr(&format!("{} {}", js::num_str(bn), bunit)), 6.0, vec![]);
}

// ------------------------------------------------------------------------------------------------------------ the site plan

/// `siteView(d, words)`: `d` = `{ ref, title, outline: [[x, y]], footprint: [poly], eaves: [poly], lines: [{ pts, closed, dashed, label }],
/// setbacks: [mm per outline side], north: [x, y], metric }`. Its bounds are its own: everything drawn, dashed lines too.
pub struct SiteView {
    pub d: J,
    all: Bounds,
}

impl SiteView {
    pub fn new(d: &J) -> SiteView {
        let mut all = empty();
        grow(&mut all, &pts_of(jsv::get(d, "outline")));
        for p in polys_of(jsv::get(d, "footprint")).iter().chain(polys_of(jsv::get(d, "eaves")).iter()) {
            grow(&mut all, p);
        }
        for l in list_of(jsv::get(d, "lines")) {
            grow(&mut all, &pts_of(jsv::get(l, "pts")));
        }
        SiteView { d: d.clone(), all }
    }
    pub fn metric(&self) -> bool {
        jsv::truthy(jsv::get(&self.d, "metric"))
    }
    pub fn scales(&self) -> Vec<f64> {
        scales_of("site", self.metric())
    }
    pub fn bounds_at(&self, r: f64) -> Bounds {
        let b = pad_by(&self.all, 8.0 * r);
        Bounds { x0: b.x0, y0: b.y0 - 8.0 * r, x1: b.x1 + 12.0 * r, y1: b.y1 }
    }
    pub fn items(&self, p: Proj, k: f64, words: &Words, active: &Active) -> Vec<J> {
        let d = &self.d;
        let mut out: Vec<J> = Vec::new();
        let o = pts_of(jsv::get(d, "outline"));
        let c = centre(&o);
        let mm = 1.0 / k;
        ring(&mut out, p, &o, 0.6, vec![("dash", active.dash_for("property", &floats(&[8.0, 1.5, 1.0, 1.5]))), ("lk", jstr("property"))]);
        let inward = |a: Pt, b: Pt| -> Pt {
            let l0 = hypot(a, b);
            let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
            let mut n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let m = mid(a, b);
            if n[0] * (c[0] - m[0]) + n[1] * (c[1] - m[1]) < 0.0 {
                n = [-n[0], -n[1]];
            }
            n
        };
        let setbacks = jsv::get(d, "setbacks");
        for (i, a) in o.iter().enumerate() {
            let a = *a;
            let b = o[(i + 1) % o.len()];
            let l = hypot(a, b);
            let m = mid(a, b);
            let n = inward(a, b);
            let rot = along(a, b);
            text(&mut out, p([m[0] - n[0] * 3.5 * mm, m[1] - n[1] * 3.5 * mm]), &jstr(&(words.len)(l)), 7.0, vec![("rot", jnum(rot))]);
            let s = match setbacks {
                Some(J::Array(v)) => v.get(i).map_or(f64::NAN, |x| jsv::num(Some(x))),
                _ => f64::NAN,
            };
            if s > 0.0 {
                let m = [a[0] + (b[0] - a[0]) * 0.3, a[1] + (b[1] - a[1]) * 0.3];
                let to = [m[0] + n[0] * s, m[1] + n[1] * s];
                let ll = if l == 0.0 || l.is_nan() { 1.0 } else { l };
                let t = [(b[0] - a[0]) / ll, (b[1] - a[1]) / ll];
                line(&mut out, p, &[m, to], 0.18, vec![]);
                for q in [m, to] {
                    line(
                        &mut out,
                        p,
                        &[[q[0] - (t[0] + n[0]) * mm, q[1] - (t[1] + n[1]) * mm], [q[0] + (t[0] + n[0]) * mm, q[1] + (t[1] + n[1]) * mm]],
                        0.35,
                        vec![],
                    );
                }
                let label = (words.setback)(&(words.len)(s));
                text(
                    &mut out,
                    p([m[0] + n[0] * s / 2.0 + t[0] * 2.0 * mm, m[1] + n[1] * s / 2.0 + t[1] * 2.0 * mm]),
                    &jstr(&label),
                    6.0,
                    vec![("align", jstr("left"))],
                );
            }
        }
        for l in list_of(jsv::get(d, "lines")) {
            let pts = pts_of(jsv::get(l, "pts"));
            let mut shown = pts.clone();
            if jsv::truthy(jsv::get(l, "closed")) {
                if let Some(f) = pts.first() {
                    shown.push(*f);
                }
            }
            let dash = if jsv::truthy(jsv::get(l, "dashed")) { active.dash_for("site", &floats(&[3.0, 1.5])) } else { floats(&[0.6, 1.0]) };
            line(&mut out, p, &shown, 0.25, vec![("dash", dash), ("lk", jstr("site"))]);
            let label = jsv::get(l, "label");
            if !jsv::truthy(label) {
                continue;
            }
            let (mut best, mut len) = (0usize, 0.0f64);
            for i in 0..pts.len().saturating_sub(1) {
                let x = hypot(pts[i], pts[i + 1]);
                if x > len {
                    len = x;
                    best = i;
                }
            }
            let (Some(a), Some(b)) = (pts.get(best).copied(), pts.get(best + 1).copied()) else {
                continue;
            };
            let q = [a[0] + (b[0] - a[0]) * 0.3, a[1] + (b[1] - a[1]) * 0.3];
            text(&mut out, p([q[0], q[1] + 1.2 * mm]), label.unwrap_or(&J::Null), 6.0, vec![("rot", jnum(along(a, b)))]);
        }
        for e in polys_of(jsv::get(d, "eaves")) {
            ring(&mut out, p, &e, 0.18, vec![("dash", active.dash_for("eaves", &floats(&[2.0, 1.2]))), ("lk", jstr("eaves"))]);
        }
        for f in polys_of(jsv::get(d, "footprint")) {
            let lh = jobj(vec![
                ("g", jnum(0.0)),
                ("key", jstr("sd|footprint")),
                ("nameKey", jstr("fill.footprint")),
                ("gray", jnum(0.82)),
                ("k", jnum(k)),
            ]);
            fill(&mut out, &[proj_all(p, &f)], 0.82, Some(lh));
            ring(&mut out, p, &f, 0.5, vec![("lk", jstr("cut-wall"))]);
        }
        let b = self.bounds_at(mm);
        let tr = p([b.x1, b.y1]);
        let bl = p([self.all.x0, b.y0]);
        north(&mut out, [tr[0] - 6.0, tr[1] - 8.0], pt_of(jsv::get(d, "north").unwrap_or(&J::Null)));
        scale_bar(&mut out, [bl[0], bl[1] + 1.0], k, self.metric());
        out
    }
}

// ------------------------------------------------------------------------------------------------------------ the roof plan

/// `roofView(d, words)`: `d` = `{ ref, title, metric, roofs: [{ eave, faces: [{ poly, down: [x, y], slope: text, at? }], lines: [{ kind, a, b }],
/// walls: [poly], openings: [poly] }], segs? }`.
pub struct RoofView {
    pub d: J,
    all: Bounds,
}

impl RoofView {
    pub fn new(d: &J) -> RoofView {
        let mut all = empty();
        for r in list_of(jsv::get(d, "roofs")) {
            grow(&mut all, &pts_of(jsv::get(r, "eave")));
            for w in polys_of(jsv::get(r, "walls")) {
                grow(&mut all, &w);
            }
        }
        RoofView { d: d.clone(), all }
    }
    pub fn scales(&self) -> Vec<f64> {
        scales_of("roof", jsv::truthy(jsv::get(&self.d, "metric")))
    }
    pub fn bounds_at(&self, r: f64) -> Bounds {
        pad_by(&self.all, 6.0 * r)
    }
    pub fn items(&self, p: Proj, k: f64, words: &Words) -> Vec<J> {
        let d = &self.d;
        let mut out: Vec<J> = Vec::new();
        let mm = 1.0 / k;
        for r in list_of(jsv::get(d, "roofs")) {
            for w in polys_of(jsv::get(r, "walls")) {
                ring(&mut out, p, &w, 0.25, vec![("dash", floats(&[2.0, 1.2]))]);
            }
            for f in list_of(jsv::get(r, "faces")) {
                let poly = pts_of(jsv::get(f, "poly"));
                ring(&mut out, p, &poly, 0.25, vec![]);
                let down = jsv::get(f, "down");
                if !jsv::truthy(down) {
                    continue;
                }
                let c = if jsv::truthy(jsv::get(f, "at")) { pt_of(jsv::get(f, "at").unwrap_or(&J::Null)) } else { centre(&poly) };
                let u = pt_of(down.unwrap_or(&J::Null));
                let n = [-u[1], u[0]];
                let mut room = 0.0f64;
                for q in &poly {
                    room = js::max(room, (q[0] - c[0]) * u[0] + (q[1] - c[1]) * u[1]);
                }
                let l = js::min(9.0 * mm, js::max(3.0 * mm, room * 0.7));
                let a = [c[0] - u[0] * l / 2.0, c[1] - u[1] * l / 2.0];
                let b = [c[0] + u[0] * l / 2.0, c[1] + u[1] * l / 2.0];
                line(&mut out, p, &[a, b], 0.25, vec![]);
                let head = [
                    b,
                    [b[0] - u[0] * 2.4 * mm + n[0] * mm, b[1] - u[1] * 2.4 * mm + n[1] * mm],
                    [b[0] - u[0] * 2.4 * mm - n[0] * mm, b[1] - u[1] * 2.4 * mm - n[1] * mm],
                ];
                fill(&mut out, &[proj_all(p, &head)], 0.0, None);
                text(
                    &mut out,
                    p([c[0] + n[0] * 2.4 * mm, c[1] + n[1] * 2.4 * mm]),
                    jsv::get(f, "slope").unwrap_or(&J::Null),
                    7.0,
                    vec![("rot", jnum(along(a, b)))],
                );
            }
            for l in list_of(jsv::get(r, "lines")) {
                let (a, b) = (pt_of(jsv::get(l, "a").unwrap_or(&J::Null)), pt_of(jsv::get(l, "b").unwrap_or(&J::Null)));
                let kind = jsv::get(l, "kind");
                line(&mut out, p, &[a, b], if kind == Some(&jstr("ridge")) { 0.6 } else { 0.4 }, vec![]);
                let m = mid(a, b);
                if hypot(a, b) * k > 12.0 {
                    text(&mut out, p([m[0], m[1] + 0.8 * mm]), &jstr(&(words.line)(&sval(kind))), 5.5, vec![("rot", jnum(along(a, b)))]);
                }
            }
            ring(&mut out, p, &pts_of(jsv::get(r, "eave")), 0.6, vec![]);
            for o in polys_of(jsv::get(r, "openings")) {
                ring(&mut out, p, &o, 0.35, vec![]);
                // `[o[0], o[2] || o[o.length - 1]]`
                let far = o.get(2).or(o.last()).copied().unwrap_or([f64::NAN, f64::NAN]);
                line(&mut out, p, &[o.first().copied().unwrap_or([f64::NAN, f64::NAN]), far], 0.13, vec![]);
            }
        }
        let q: Vec<f64> = list_of(jsv::get(d, "segs")).iter().map(|x| jsv::num(Some(x))).collect();
        let mut i = 0;
        while i + 3 < q.len() {
            line(&mut out, p, &[[q[i], q[i + 1]], [q[i + 2], q[i + 3]]], 0.35, vec![]);
            i += 4;
        }
        out
    }
}

// ------------------------------------------------------------------------------------------------------------ a build-up

const ROW: f64 = 4.6;

/// `buildupView(d, words)`: `d` = `{ ref, title, kind: 'wall' | 'floor' | 'roof' | 'ceiling', metric, layers: [{ name, t, function }] }`, outside
/// (or top) first. A wall is cut across (layers side by side); the others lie flat (layers one under another).
pub struct BuildupView {
    pub d: J,
    wall: bool,
    total: f64,
    labels: Vec<String>,
    label_w: f64,
}

impl BuildupView {
    pub fn new(d: &J, words: &Words) -> BuildupView {
        let wall = jsv::get(d, "kind") == Some(&jstr("wall"));
        let layers = list_of(jsv::get(d, "layers"));
        let total = layers.iter().fold(0.0, |s, l| s + js::max(0.0, jsv::num(jsv::get(l, "t"))));
        let labels: Vec<String> =
            layers.iter().map(|l| format!("{} \u{b7} {}", sstr(jsv::get(l, "name")), (words.len)(jsv::num(jsv::get(l, "t"))))).collect();
        let mut w = 30.0f64;
        for s in &labels {
            w = js::max(w, js::len16(s) as f64 * 6.5 * PT * 0.52);
        }
        BuildupView { d: d.clone(), wall, total, labels, label_w: js::min(90.0, w) }
    }
    pub fn metric(&self) -> bool {
        jsv::truthy(jsv::get(&self.d, "metric"))
    }
    pub fn scales(&self) -> Vec<f64> {
        scales_of("buildup", self.metric())
    }
    /// `label(r)`: the imperial scale's words, else ''.
    pub fn label(&self, r: f64) -> String {
        if self.metric() { String::new() } else { us_label(r).to_string() }
    }
    fn size(&self, r: f64) -> (f64, f64) {
        if self.wall { (self.total, js::max(90.0 * r, self.total * 1.4)) } else { (70.0 * r, self.total) }
    }
    fn n_layers(&self) -> usize {
        list_of(jsv::get(&self.d, "layers")).len()
    }
    pub fn bounds_at(&self, r: f64) -> Bounds {
        let (w, h) = self.size(r);
        let rows = self.n_layers() as f64 * ROW * r;
        Bounds { x0: -10.0 * r, y0: js::min(0.0, h - rows) - 11.0 * r, x1: w + (self.label_w + 14.0) * r, y1: js::max(h, rows) + 8.0 * r }
    }
    pub fn items(&self, p: Proj, k: f64, words: &Words) -> Vec<J> {
        let mut out: Vec<J> = Vec::new();
        let mm = 1.0 / k;
        let (sw, sh) = self.size(mm);
        let wall = self.wall;
        let layers = list_of(jsv::get(&self.d, "layers"));
        let mut at = 0.0;
        let mut rects: Vec<[f64; 4]> = Vec::new();
        for l in layers {
            let t = js::max(0.0, jsv::num(jsv::get(l, "t")));
            rects.push(if wall { [at, 0.0, at + t, sh] } else { [0.0, sh - at - t, sw, sh - at] });
            at += t;
        }
        for (i, [x0, y0, x1, y1]) in rects.iter().copied().enumerate() {
            let l = &layers[i];
            let f = jsv::get(l, "function");
            let fns = f.and_then(J::as_str).unwrap_or("");
            let poly = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let n0 = out.len();
            let name = if jsv::truthy(jsv::get(l, "name")) { sval(jsv::get(l, "name")) } else { String::new() };
            if fns == "finish" {
                fill(&mut out, &[proj_all(p, &poly)], 0.82, None);
            } else if fns == "substrate" {
                fill(&mut out, &[proj_all(p, &poly)], 0.92, None);
            }
            if fns == "structure" {
                hatch(&mut out, p, [x0, y0, x1, y1], 2.2 * mm);
            } else if fns == "insulation" {
                zigzag(&mut out, p, [x0, y0, x1, y1], wall);
            }
            if out.len() > n0 {
                let mut lh = Map::new();
                lh.insert("g".into(), jnum(0.0));
                lh.insert("key".into(), jstr(&format!("sd|{}|{}", name, sstr(f))));
                lh.insert("name".into(), jstr(&name));
                lh.insert("nameKey".into(), jstr("fill.wall"));
                lh.insert("k".into(), jnum(k));
                if fns == "finish" {
                    lh.insert("gray".into(), jnum(0.82));
                } else if fns == "substrate" {
                    lh.insert("gray".into(), jnum(0.92));
                }
                if fns == "structure" {
                    lh.insert(
                        "pat".into(),
                        jobj(vec![("pattern", jstr("diagonal")), ("s", jnum(2.2 * mm * std::f64::consts::FRAC_1_SQRT_2 / 150.0))]),
                    );
                }
                if fns == "insulation" {
                    lh.insert("zig".into(), J::Bool(true));
                }
                if let Some(J::Object(o)) = out.get_mut(n0) {
                    o.insert("lh".into(), J::Object(lh));
                }
            }
            ring(&mut out, p, &poly, 0.3, vec![]);
            if fns == "membrane" {
                let seg =
                    if wall { [[(x0 + x1) / 2.0, y0], [(x0 + x1) / 2.0, y1]] } else { [[x0, (y0 + y1) / 2.0], [x1, (y0 + y1) / 2.0]] };
                line(&mut out, p, &seg, 0.6, vec![]);
            }
        }
        // a name and thickness for each layer on a leader, in the order of the layers from the top of the column
        let top = js::max(sh, layers.len() as f64 * ROW * mm);
        let lx = sw + 10.0 * mm;
        let n = rects.len();
        for (i, [x0, y0, x1, y1]) in rects.iter().copied().enumerate() {
            let y = top - (i as f64 + 0.5) * ROW * mm;
            let from = if wall {
                [(x0 + x1) / 2.0, js::min(sh - 2.0 * mm, js::max(2.0 * mm, y))]
            } else {
                [sw - (n - i) as f64 * 4.0 * mm, (y0 + y1) / 2.0]
            };
            let elbow = if wall { [sw + 4.0 * mm, from[1]] } else { [from[0], (y0 + y1) / 2.0] };
            let pts: Vec<Pt> = if wall { vec![from, elbow, [lx - mm, y]] } else { vec![from, [sw + 4.0 * mm, from[1]], [lx - mm, y]] };
            line(&mut out, p, &pts, 0.13, vec![]);
            let q = p(from);
            fill(&mut out, &[vec![[q[0] - 0.4, q[1]], [q[0], q[1] + 0.4], [q[0] + 0.4, q[1]], [q[0], q[1] - 0.4]]], 0.0, None);
            let lab = self.labels.get(i).map_or(String::new(), Clone::clone);
            text(&mut out, p([lx, y - mm]), &jstr(&lab), 6.5, vec![("align", jstr("left"))]);
        }
        // the two sides and the total
        let total_label = (words.total)(&(words.len)(self.total));
        let bold = |a: &str| vec![("align", jstr(a)), ("bold", J::Bool(true))];
        if wall {
            text(&mut out, p([0.0, sh + 3.0 * mm]), &jstr(&(words.side)("outside")), 7.0, bold("right"));
            text(&mut out, p([sw, sh + 3.0 * mm]), &jstr(&(words.side)("inside")), 7.0, bold("left"));
            dim(&mut out, p, [0.0, -4.0 * mm], [self.total, -4.0 * mm], [0.0, mm], &total_label, 0.0);
        } else {
            text(&mut out, p([0.0, sh + 2.5 * mm]), &jstr(&(words.side)("top")), 7.0, bold("left"));
            text(&mut out, p([0.0, -4.0 * mm]), &jstr(&(words.side)("bottom")), 7.0, bold("left"));
            dim(&mut out, p, [-4.0 * mm, 0.0], [-4.0 * mm, self.total], [mm, 0.0], &total_label, 90.0);
        }
        out
    }
}

fn dim(out: &mut Vec<J>, p: Proj, a: Pt, b: Pt, tick: Pt, label: &str, rot: f64) {
    line(out, p, &[a, b], 0.18, vec![]);
    for q in [a, b] {
        line(out, p, &[[q[0] - tick[0], q[1] - tick[1]], [q[0] + tick[0], q[1] + tick[1]]], 0.35, vec![]);
    }
    let q = p(mid(a, b));
    let at = if rot != 0.0 { [q[0] - 1.5, q[1]] } else { [q[0], q[1] - 3.0] };
    text(out, at, &jstr(label), 6.5, vec![("rot", jnum(rot))]);
}

/// `hatch(out, P, box, step)`: 45 degree lines inside a box.
pub fn hatch(out: &mut Vec<J>, p: Proj, b: [f64; 4], step: f64) {
    let [x0, y0, x1, y1] = b;
    let mut c = x0 - (y1 - y0) + step;
    // a step that is not positive would never end: the JavaScript would not either, so stop it
    if !(step > 0.0) {
        return;
    }
    let mut guard = 0u32;
    while c < x1 && guard < 1_000_000 {
        let a = js::max(x0, c);
        let e = js::min(x1, c + (y1 - y0));
        if e > a {
            line(out, p, &[[a, y0 + (a - c)], [e, y0 + (e - c)]], 0.13, vec![]);
        }
        c += step;
        guard += 1;
    }
}

/// `zigzag(out, P, box, upright)`: the insulation's zigzag along the layer's length.
pub fn zigzag(out: &mut Vec<J>, p: Proj, b: [f64; 4], upright: bool) {
    let [x0, y0, x1, y1] = b;
    let t = if upright { x1 - x0 } else { y1 - y0 };
    let l = if upright { y1 - y0 } else { x1 - x0 };
    if !(t > 0.0) {
        return;
    }
    let n = js::min(400.0, js::max(2.0, js::round(l / (t * 0.5)))) as usize;
    let mut pts: Vec<Pt> = Vec::new();
    for i in 0..=n {
        let odd = i % 2 == 1;
        let f = l * i as f64 / n as f64;
        pts.push(if upright { [if odd { x1 } else { x0 }, y0 + f] } else { [x0 + f, if odd { y1 } else { y0 }] });
    }
    line(out, p, &pts, 0.13, vec![]);
}
