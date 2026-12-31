//! guides.js 0.17 (MW.606 circle guides, MW.1092 arc guides): the circle and arc half of the guide maths that `arch_guides.rs`
//! (the line half) does not carry: `clean_circle` / `clean_arc` (untrusted saved rows), `arc_through`, `arc_points`, `in_arc`,
//! `cross_circle`, `cross_arc`, `on_circle`, `on_arc`, `arc_polyline`, `arc_by`, `circle_polyline`, `radius_to`, `circle_of`,
//! `bisector` and `snap_view` (a view's snap with circle and arc guides). No DOM.
//!
//! A circle is `Circle { c, r }`; an arc is `Arc { c, r, a0, a1 }` (radians, counter-clockwise from `a0` in [0, 2π) to
//! `a1 = a0 + sweep`, 0 < sweep <= 2π). Saved rows are `{ id, scope, level | view, c, r }` and `{ id, scope, level | view, arc }`;
//! [`arc_of`] reads the three forms of an arc the JavaScript reads (a saved row, a view row with `c r a0 a1`, the data itself).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::collections::HashSet;

use serde_json::Value as J;

use crate::arch_guides::{self as ag, Guide, PD, Snap2d};
use crate::jsv::{self, num, sval};

pub const MAX_ROWS: usize = 500;
pub const TAU: f64 = 2.0 * std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub c: [f64; 2],
    pub r: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub c: [f64; 2],
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
}

/// A saved circle guide row.
#[derive(Debug, Clone, PartialEq)]
pub struct CircleGuide {
    pub id: String,
    pub scope: String,
    pub level: String,
    pub view: Option<String>,
    pub c: [f64; 2],
    pub r: f64,
}

/// A saved arc guide row.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcGuide {
    pub id: String,
    pub scope: String,
    pub level: String,
    pub view: Option<String>,
    pub arc: Arc,
}

/// What a line or a circle or an arc is crossed with.
#[derive(Debug, Clone)]
pub enum Other {
    Line(PD),
    Circle(Circle),
    Arc(Arc),
}

fn fin(v: f64) -> bool {
    v.is_finite()
}

/// `pt(p)`: an array of at least two entries whose first two are finite numbers.
pub fn pt_of(v: Option<&J>) -> Option<[f64; 2]> {
    let a = v?.as_array()?;
    if a.len() < 2 {
        return None;
    }
    let (x, y) = (num(a.first()), num(a.get(1)));
    if fin(x) && fin(y) { Some([x, y]) } else { None }
}

fn norm(d: [f64; 2]) -> Option<[f64; 2]> {
    let l = d[0].hypot(d[1]);
    if l > 1e-12 { Some([d[0] / l, d[1] / l]) } else { None }
}

/// `a0of(a)`: the angle in [0, 2π).
pub fn a0of(a: f64) -> f64 {
    ((a % TAU) + TAU) % TAU
}

fn view_re_ok(v: &str) -> bool {
    let rest = v.strip_prefix("elevation:").or_else(|| v.strip_prefix("section:"));
    let Some(r) = rest else { return false };
    let n = r.chars().count();
    (1..=60).contains(&n) && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '-'))
}

/// The row's id: `String(x.id == null ? '' : x.id)` with other characters dropped, cut to 24; a blank or a seen id gets a fresh one.
fn take_id(x: &J, seen: &mut HashSet<String>, next_id: &mut dyn FnMut() -> String) -> String {
    let mut id: String = sval(x.get("id")).chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).take(24).collect();
    if id.is_empty() || seen.contains(&id) {
        id = next_id();
    }
    seen.insert(id.clone());
    id
}

fn scope_level(x: &J) -> (String, String) {
    let scope = if x.get("scope").and_then(J::as_str) == Some("model") { "model" } else { "level" };
    let level = if scope == "level" { js16(&sval(x.get("level")), 80) } else { String::new() };
    (scope.to_string(), level)
}

fn js16(s: &str, n: usize) -> String {
    crate::js::slice16(s, n)
}

/// `isCircle(g)`: a row with a `c` array.
pub fn is_circle(g: &J) -> bool {
    g.get("c").is_some_and(J::is_array)
}

/// `isArc(g)`: a row whose `arc` is an object with a `c` array.
pub fn is_arc(g: &J) -> bool {
    g.get("arc").is_some_and(|a| a.is_object() && a.get("c").is_some_and(J::is_array))
}

/// `isLine(g)`.
pub fn is_line(g: &J) -> bool {
    jsv::truthy(Some(g)) && !is_circle(g) && arc_of(g).is_none()
}

/// `arcOf(g)`: the arc data of a saved row (`{ arc }`), a view row (`{ c, r, a0, a1 }`) or the data itself; None for anything else.
pub fn arc_of(g: &J) -> Option<Arc> {
    if !jsv::truthy(Some(g)) {
        return None;
    }
    let src = if is_arc(g) {
        g.get("arc")?
    } else if is_circle(g) && g.get("a0").is_some_and(J::is_number) && g.get("a1").is_some_and(J::is_number) {
        g
    } else {
        return None;
    };
    let c = src.get("c")?.as_array()?;
    Some(Arc { c: [num(c.first()), num(c.get(1))], r: num(src.get("r")), a0: num(src.get("a0")), a1: num(src.get("a1")) })
}

/// `cleanCircle(x, seen)`: a saved circle row, or None.
pub fn clean_circle(x: &J, seen: &mut HashSet<String>, next_id: &mut dyn FnMut() -> String) -> Option<CircleGuide> {
    let c = pt_of(x.get("c"))?;
    let r = num(x.get("r"));
    if !(r > 0.0) || r > 1e9 || c[0].abs() > 1e9 || c[1].abs() > 1e9 {
        return None;
    }
    if x.get("scope").and_then(J::as_str) == Some("view") {
        let v = sval(x.get("view"));
        if !view_re_ok(&v) {
            return None;
        }
        let id = take_id(x, seen, next_id);
        return Some(CircleGuide { id, scope: "view".into(), level: String::new(), view: Some(v), c, r });
    }
    let (scope, level) = scope_level(x);
    if scope == "level" && level.is_empty() {
        return None;
    }
    let id = take_id(x, seen, next_id);
    Some(CircleGuide { id, scope, level, view: None, c, r })
}

/// `cleanArc(x, seen)`: a saved arc row, or None. The angles are brought to `a0` in [0, 2π) and a sweep of at most 2π.
pub fn clean_arc(x: &J, seen: &mut HashSet<String>, next_id: &mut dyn FnMut() -> String) -> Option<ArcGuide> {
    let a = x.get("arc")?;
    if !a.is_object() {
        return None;
    }
    let c = pt_of(a.get("c"))?;
    let (r, s0, s1) = (num(a.get("r")), num(a.get("a0")), num(a.get("a1")));
    let sweep = s1 - s0;
    if !(r > 0.0)
        || r > 1e9
        || c[0].abs() > 1e9
        || c[1].abs() > 1e9
        || !fin(s0)
        || !fin(s1)
        || !(sweep > 1e-9)
        || sweep > TAU + 1e-9
        || s0.abs() > 1e6
    {
        return None;
    }
    let k = a0of(s0);
    let one = Arc { c, r, a0: k, a1: k + sweep.min(TAU) };
    let id = take_id(x, seen, next_id);
    if x.get("scope").and_then(J::as_str) == Some("view") {
        let v = sval(x.get("view"));
        if !view_re_ok(&v) {
            return None;
        }
        return Some(ArcGuide { id, scope: "view".into(), level: String::new(), view: Some(v), arc: one });
    }
    let (scope, level) = scope_level(x);
    if scope == "level" && level.is_empty() {
        return None;
    }
    Some(ArcGuide { id, scope, level, view: None, arc: one })
}

impl CircleGuide {
    pub fn to_json(&self) -> J {
        let mut v = serde_json::json!({ "id": self.id, "scope": self.scope, "level": self.level, "c": self.c, "r": self.r });
        if let (Some(w), Some(m)) = (&self.view, v.as_object_mut()) {
            m.insert("view".into(), J::String(w.clone()));
        }
        v
    }
}

impl ArcGuide {
    pub fn to_json(&self) -> J {
        let a = &self.arc;
        let mut v = serde_json::json!({ "id": self.id, "scope": self.scope, "level": self.level, "arc": { "c": a.c, "r": a.r, "a0": a.a0, "a1": a.a1 } });
        if let (Some(w), Some(m)) = (&self.view, v.as_object_mut()) {
            m.insert("view".into(), J::String(w.clone()));
        }
        v
    }
}

fn pt_at(a: &Arc, ang: f64) -> [f64; 2] {
    [a.c[0] + a.r * ang.cos(), a.c[1] + a.r * ang.sin()]
}

/// `arcThrough(a, m, b)`: the arc from a through m (a point on it between) to b, counter-clockwise from a0 to a1; None when two
/// points coincide or the three are on one line.
pub fn arc_through(a: &J, m: &J, b: &J) -> Option<Arc> {
    let (pa, pm, pb) = (pt_of(Some(a))?, pt_of(Some(m))?, pt_of(Some(b))?);
    let (ax, mx, bx) = (pa, pm, pb);
    let ab = (bx[0] - ax[0]).hypot(bx[1] - ax[1]);
    let am = (mx[0] - ax[0]).hypot(mx[1] - ax[1]);
    let mb = (bx[0] - mx[0]).hypot(bx[1] - mx[1]);
    let big = ab.max(am).max(mb);
    let small = ab.min(am).min(mb);
    if !(big > 0.0) || small < 1e-9 * big || small < 1e-6 {
        return None;
    }
    let cr = (mx[0] - ax[0]) * (bx[1] - ax[1]) - (mx[1] - ax[1]) * (bx[0] - ax[0]);
    if cr.abs() / 2.0 < 1e-6 * big * big {
        return None;
    }
    let d = 2.0 * (ax[0] * (mx[1] - bx[1]) + mx[0] * (bx[1] - ax[1]) + bx[0] * (ax[1] - mx[1]));
    let a2 = ax[0] * ax[0] + ax[1] * ax[1];
    let m2 = mx[0] * mx[0] + mx[1] * mx[1];
    let b2 = bx[0] * bx[0] + bx[1] * bx[1];
    let c = [
        (a2 * (mx[1] - bx[1]) + m2 * (bx[1] - ax[1]) + b2 * (ax[1] - mx[1])) / d,
        (a2 * (bx[0] - mx[0]) + m2 * (ax[0] - bx[0]) + b2 * (mx[0] - ax[0])) / d,
    ];
    let r = (ax[0] - c[0]).hypot(ax[1] - c[1]);
    if !(r > 0.0) || !fin(r) || !fin(c[0]) || !fin(c[1]) {
        return None;
    }
    let ccw = (mx[0] - ax[0]) * (bx[1] - mx[1]) - (mx[1] - ax[1]) * (bx[0] - mx[0]) > 0.0;
    let (s, e) = if ccw { (ax, bx) } else { (bx, ax) };
    let k = a0of((s[1] - c[1]).atan2(s[0] - c[0]));
    let mut sw = a0of((e[1] - c[1]).atan2(e[0] - c[0]) - k);
    if sw < 1e-9 {
        sw = TAU;
    }
    Some(Arc { c, r, a0: k, a1: k + sw })
}

/// The three points of an arc: start, middle and end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcPoints {
    pub start: [f64; 2],
    pub mid: [f64; 2],
    pub end: [f64; 2],
}

/// `arcPoints(g)`.
pub fn arc_points(a: &Arc) -> ArcPoints {
    ArcPoints { start: pt_at(a, a.a0), mid: pt_at(a, (a.a0 + a.a1) / 2.0), end: pt_at(a, a.a1) }
}

/// `inArc(g, p)`: is the direction from the centre to p inside the sweep (across the zero direction too)?
pub fn in_arc(a: &Arc, p: [f64; 2]) -> bool {
    let sw = a.a1 - a.a0;
    if sw >= TAU - 1e-9 {
        return true;
    }
    let (dx, dy) = (p[0] - a.c[0], p[1] - a.c[1]);
    if dx.hypot(dy) < 1e-12 {
        return false;
    }
    let t = a0of(dy.atan2(dx) - a.a0);
    t <= sw + 1e-9 || t >= TAU - 1e-9
}

/// `crossCircle(ci, o)`: the points where a circle meets a line or another circle (none, one when they touch, two).
pub fn cross_circle(ci: &Circle, o: &Other) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    match o {
        Other::Circle(oc) => {
            let (dx, dy) = (oc.c[0] - ci.c[0], oc.c[1] - ci.c[1]);
            let dd = dx.hypot(dy);
            if dd < 1e-9 || dd > ci.r + oc.r + 1e-9 || dd < (ci.r - oc.r).abs() - 1e-9 {
                return out;
            }
            let a = (ci.r * ci.r - oc.r * oc.r + dd * dd) / (2.0 * dd);
            let h = (ci.r * ci.r - a * a).max(0.0).sqrt();
            let (mx, my) = (ci.c[0] + dx * a / dd, ci.c[1] + dy * a / dd);
            out.push([mx - dy * h / dd, my + dx * h / dd]);
            if h > 1e-9 {
                out.push([mx + dy * h / dd, my - dx * h / dd]);
            }
            out
        }
        Other::Line(l) => {
            let f = ag::foot(l, ci.c);
            let k = (f[0] - ci.c[0]).hypot(f[1] - ci.c[1]);
            if k > ci.r + 1e-9 {
                return out;
            }
            let h = (ci.r * ci.r - k * k).max(0.0).sqrt();
            out.push([f[0] - l.d[0] * h, f[1] - l.d[1] * h]);
            if h > 1e-9 {
                out.push([f[0] + l.d[0] * h, f[1] + l.d[1] * h]);
            }
            out
        }
        // an arc is crossed as its circle (see `cross_arc`)
        Other::Arc(a) => cross_circle(ci, &Other::Circle(Circle { c: a.c, r: a.r })),
    }
}

/// `crossArc(g, o)`: where a line, a circle or another arc meets the arc: the circle's crossings kept inside the sweep(s).
pub fn cross_arc(a: &Arc, o: &Other) -> Vec<[f64; 2]> {
    let (other, oa) = match o {
        Other::Arc(x) => (Other::Circle(Circle { c: x.c, r: x.r }), Some(*x)),
        o => (o.clone(), None),
    };
    cross_circle(&Circle { c: a.c, r: a.r }, &other)
        .into_iter()
        .filter(|q| in_arc(a, *q) && oa.as_ref().is_none_or(|b| in_arc(b, *q)))
        .collect()
}

/// `onCircle(ci, p)`: the rim point nearest p.
pub fn on_circle(ci: &Circle, p: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = (p[0] - ci.c[0], p[1] - ci.c[1]);
    let l = dx.hypot(dy);
    if l < 1e-9 { [ci.c[0] + ci.r, ci.c[1]] } else { [ci.c[0] + dx / l * ci.r, ci.c[1] + dy / l * ci.r] }
}

/// `onArc(g, p)`: the rim point nearest p when inside the sweep, else the nearer end.
pub fn on_arc(a: &Arc, p: [f64; 2]) -> [f64; 2] {
    if in_arc(a, p) {
        return on_circle(&Circle { c: a.c, r: a.r }, p);
    }
    let e = arc_points(a);
    if (p[0] - e.start[0]).hypot(p[1] - e.start[1]) <= (p[0] - e.end[0]).hypot(p[1] - e.end[1]) { e.start } else { e.end }
}

/// `arcPolyline(g, perDeg)`: the arc as an open polyline, a segment at least every `per_deg` (at most 2) degrees.
pub fn arc_polyline(a: &Arc, per_deg: f64) -> Vec<[f64; 2]> {
    let steps = ((a.a1 - a.a0) * 180.0 / std::f64::consts::PI / 2f64.min(per_deg)).ceil().max(2.0);
    // the JavaScript loops to n; a result that is not finite or absurdly long (a hostile arc) is refused as an empty line
    if !steps.is_finite() || steps > 1e7 {
        return Vec::new();
    }
    let n = steps as usize;
    (0..=n).map(|i| pt_at(a, a.a0 + (a.a1 - a.a0) * (i as f64) / steps)).collect()
}

/// `arcBy(g, which, to)`: the arc through its three points with one of them ('start' | 'mid' | 'end') moved to `to`; None when
/// that is no arc.
pub fn arc_by(a: &Arc, which: &str, to: &J) -> Option<Arc> {
    let mut e = arc_points(a);
    let t = pt_of(Some(to))?;
    match which {
        "start" => e.start = t,
        "mid" => e.mid = t,
        "end" => e.end = t,
        _ => return None,
    }
    let j = |p: [f64; 2]| serde_json::json!(p);
    arc_through(&j(e.start), &j(e.mid), &j(e.end))
}

/// `circleOf(c, r)`.
pub fn circle_of(c: &J, r: &J) -> Option<Circle> {
    let c = pt_of(Some(c))?;
    let r = num(Some(r));
    if r > 0.0 && fin(r) { Some(Circle { c, r }) } else { None }
}

/// `radiusTo(ci, toward)`: the circle with the radius from the centre to `toward`.
pub fn radius_to(ci: &Circle, toward: [f64; 2]) -> Circle {
    let r = (toward[0] - ci.c[0]).hypot(toward[1] - ci.c[1]);
    if r > 1e-9 { Circle { c: ci.c, r } } else { *ci }
}

/// `circlePolyline(ci, n)`: the rim as a closed polyline for snapping.
pub fn circle_polyline(ci: &Circle, n: usize) -> Vec<[f64; 2]> {
    (0..=n)
        .map(|i| {
            let a = i as f64 / n as f64 * 2.0 * std::f64::consts::PI;
            if i == n { [ci.c[0] + ci.r, ci.c[1]] } else { [ci.c[0] + ci.r * a.cos(), ci.c[1] + ci.r * a.sin()] }
        })
        .collect()
}

/// A line for `bisector`: a wall centre line or grid line `{ a, b }`, or a guide `{ p, d }`.
fn line_of(l: &J) -> Option<PD> {
    if jsv::truthy(l.get("p")) && jsv::truthy(l.get("d")) {
        return Some(PD { p: pt_of(l.get("p"))?, d: norm(pt_of(l.get("d"))?)? });
    }
    if !(jsv::truthy(l.get("a")) && jsv::truthy(l.get("b"))) {
        return None;
    }
    let (a, b) = (pt_of(l.get("a"))?, pt_of(l.get("b"))?);
    Some(PD { p: a, d: norm([b[0] - a[0], b[1] - a[1]])? })
}

/// `bisector(l1, l2, near)`: the guide through the crossing of two lines that halves the angle on the side of `near`; two parallel
/// lines give the middle line; the same line twice, or a bad line, gives None.
pub fn bisector(l1: &J, l2: &J, near: &J) -> Option<PD> {
    let (a, b) = (line_of(l1)?, line_of(l2)?);
    let den = a.d[0] * b.d[1] - a.d[1] * b.d[0];
    if den.abs() < 1e-9 {
        let f = ag::foot(&PD { p: b.p, d: b.d }, a.p);
        let gap = (f[0] - a.p[0]).hypot(f[1] - a.p[1]);
        if gap < 1e-6 {
            return None;
        }
        return ag::through([(a.p[0] + f[0]) / 2.0, (a.p[1] + f[1]) / 2.0], a.d);
    }
    let x = ag::cross(&PD { p: a.p, d: a.d }, &PD { p: b.p, d: b.d })?;
    let s = ag::through(x, [a.d[0] + b.d[0], a.d[1] + b.d[1]]);
    let m = ag::through(x, [a.d[0] - b.d[0], a.d[1] - b.d[1]]);
    let Some(nr) = pt_of(Some(near)) else { return s };
    let Some(v) = norm([nr[0] - x[0], nr[1] - x[1]]) else { return s };
    let al = v[0] * b.d[1] - v[1] * b.d[0];
    let be = a.d[0] * v[1] - a.d[1] * v[0];
    if al * be * den * den >= 0.0 { s } else { m }
}

/// `snapView(p, lines, rings, tol, arcs)`: a view's snap with circle and arc guides: crossings (line × line, line × circle,
/// circle × circle, and the arcs') and centres, ends and middles first, then a line, then the rim.
pub fn snap_view(p: [f64; 2], lines: &[Guide], rings: &[Circle], tol: f64, arcs: &[Arc]) -> Option<Snap2d> {
    if rings.is_empty() && arcs.is_empty() {
        return ag::snap2d(p, lines, tol);
    }
    let mut best: Option<([f64; 2], &'static str, f64)> = None;
    let mut take = |q: [f64; 2], kind: &'static str| {
        let d = (q[0] - p[0]).hypot(q[1] - p[1]);
        if d <= tol && best.as_ref().is_none_or(|b| d < b.2) {
            best = Some((q, kind, d));
        }
    };
    let pd = |l: &Guide| PD { p: l.p, d: l.d };
    for (i, ring) in rings.iter().enumerate() {
        take(ring.c, "center");
        for l in lines {
            for q in cross_circle(ring, &Other::Line(pd(l))) {
                take(q, "int");
            }
        }
        for other in rings.iter().skip(i + 1) {
            for q in cross_circle(ring, &Other::Circle(*other)) {
                take(q, "int");
            }
        }
    }
    for (i, arc) in arcs.iter().enumerate() {
        let e = arc_points(arc);
        take(arc.c, "center");
        take(e.start, "end");
        take(e.end, "end");
        take(e.mid, "mid");
        for l in lines {
            for q in cross_arc(arc, &Other::Line(pd(l))) {
                take(q, "int");
            }
        }
        for c in rings {
            for q in cross_arc(arc, &Other::Circle(*c)) {
                take(q, "int");
            }
        }
        for other in arcs.iter().skip(i + 1) {
            for q in cross_arc(arc, &Other::Arc(*other)) {
                take(q, "int");
            }
        }
    }
    let ln = ag::snap2d(p, lines, tol);
    if let Some(l) = &ln {
        if l.kind == "int" {
            return Some(Snap2d { p: l.p, kind: "int", ids: l.ids.clone() });
        }
    }
    if let Some((q, kind, _)) = best {
        return Some(Snap2d { p: q, kind, ids: Vec::new() });
    }
    if ln.is_some() {
        return ln;
    }
    let mut rim: Option<([f64; 2], f64)> = None;
    for c in rings {
        let d = ((p[0] - c.c[0]).hypot(p[1] - c.c[1]) - c.r).abs();
        if d <= tol && rim.as_ref().is_none_or(|r| d < r.1) {
            rim = Some((on_circle(c, p), d));
        }
    }
    for a in arcs {
        let q = on_arc(a, p);
        let d = (q[0] - p[0]).hypot(q[1] - p[1]);
        if d <= tol && rim.as_ref().is_none_or(|r| d < r.1) {
            rim = Some((q, d));
        }
    }
    rim.map(|(q, _)| Snap2d { p: q, kind: "on", ids: Vec::new() })
}
