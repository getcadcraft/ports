//! pline-grips.js (CadCraft 0.17.0, MW.191): grips on a polyline's sides and ends. Every function returns a new entity.
//!
//! - [`pline_grips`]: `'v<i>'` a vertex, then `'m<i>'` the middle of segment i (drawn as a bar); no middle grips above [`MAX_MIDDLE`]
//!   vertices
//! - [`pline_grip_move`]: a middle grip dragged: a straight side moves parallel to itself, an arc takes `to` on it
//! - [`grip_modes`]: what this grip can do, the plain drag (`stretch`) first
//! - [`apply_grip`], [`typed_value`], [`apply_typed`]
//!
//! A polyline's widths (`sw`, `ew` on a vertex are those of the segment that starts there), closed flag, elevation and layer are carried
//! over. The JavaScript's last two lines hang these on `geom.polyGrip`; the Rust engine calls them directly. A key whose number is not a
//! vertex or segment of the polyline throws in the JavaScript (a read of `undefined`); here it is refused as `why: "key"`.

use cc_cad::entity::{Entity, Geo, Vertex, num};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

use crate::geom::{TAU, bulge_arc};
use crate::jsmath::JsMath;

/// Above this many vertices a polyline shows its vertex grips only.
pub const MAX_MIDDLE: usize = 500;
/// A neighbor this close to parallel with the moved side cannot be slid along: its corner moves with the side (sin 1°).
fn parallel() -> f64 {
    (std::f64::consts::PI / 180.0).jsin()
}
/// A bulge under this is a straight segment (as geom.polyPrims reads it).
const FLAT: f64 = 1e-12;
const TINY: f64 = 1e-9;

fn len(a: P2, b: P2) -> f64 {
    js::hypot(b.x - a.x, b.y - a.y)
}
fn eps(a: P2, b: P2) -> f64 {
    TINY * js::max(js::max(js::max(js::max(1.0, a.x.abs()), a.y.abs()), b.x.abs()), b.y.abs()) * 1e-3 + 1e-12
}
fn same(a: P2, b: P2) -> bool {
    len(a, b) <= eps(a, b)
}
/// `mod(a)`: an angle in 0 … 2π.
pub fn mod_tau(a: f64) -> f64 {
    ((a % TAU) + TAU) % TAU
}

/// One grip: `{ x, y, key, pl, bar? }` (`bar` = the angle the middle grip's bar lies at).
#[derive(Clone, Debug, PartialEq)]
pub struct PGrip {
    pub x: f64,
    pub y: f64,
    pub key: String,
    pub bar: Option<f64>,
}

/// What `applyGrip` and its kin answer: the new entity, or why not (`min` for a radius under half the chord).
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum GripResult {
    E(Entity),
    Why { why: &'static str, min: Option<f64> },
}
fn why(w: &'static str) -> GripResult {
    GripResult::Why { why: w, min: None }
}

fn poly_of(e: &Entity) -> (&[Vertex], bool) {
    match &e.geo {
        Geo::Poly(p) => (p.pts.as_slice(), p.is_closed()),
        _ => (&[], false),
    }
}
fn with_pts(e: &Entity, pts: Vec<Vertex>) -> Entity {
    let mut o = e.clone();
    if let Geo::Poly(p) = &mut o.geo {
        p.pts = pts;
    }
    o
}
/// A change to one vertex: the keys the JavaScript's `{ ...p, ...change }` sets.
#[derive(Clone, Copy, Debug, Default)]
struct Ch {
    x: Option<f64>,
    y: Option<f64>,
    b: Option<f64>,
}
fn set_pt(e: &Entity, changes: &[(usize, Ch)]) -> Entity {
    let (pts, _) = poly_of(e);
    let mut out: Vec<Vertex> = pts.to_vec();
    for (i, c) in changes {
        // a later entry for the same index wins, key by key (an object literal with two equal computed keys)
        if let Some(p) = out.get_mut(*i) {
            if let Some(x) = c.x {
                p.x = x;
            }
            if let Some(y) = c.y {
                p.y = y;
            }
            if let Some(b) = c.b {
                p.b = Some(b);
            }
        }
    }
    with_pts(e, out)
}
fn vp(e: &Entity, i: usize) -> Option<(P2, &Vertex)> {
    poly_of(e).0.get(i).map(|v| (v.p(), v))
}

/// `segCount(e)`.
pub fn seg_count(e: &Entity) -> i64 {
    let (pts, closed) = poly_of(e);
    let n = i64::try_from(pts.len()).unwrap_or(0);
    if closed { n } else { n - 1 }
}
fn next(e: &Entity, i: usize) -> usize {
    let n = poly_of(e).0.len();
    if n == 0 { 0 } else { (i + 1) % n }
}
/// `isArcSeg(e, i)`: a bulge on the vertex that is not a zero-length side.
pub fn is_arc_seg(e: &Entity, i: usize) -> bool {
    let (Some((a, v)), Some((c, _))) = (vp(e, i), vp(e, next(e, i))) else { return false };
    v.bulge().abs() > FLAT && !same(a, c)
}
fn is_end(e: &Entity, i: usize) -> bool {
    let (pts, closed) = poly_of(e);
    !closed && (i == 0 || i + 1 == pts.len())
}

/// `segMiddle(e, i)`: the middle of segment i: half way along the line or the arc.
pub fn seg_middle(e: &Entity, i: usize) -> Option<P2> {
    let (a, va) = vp(e, i)?;
    let (c, _) = vp(e, next(e, i))?;
    let b = if is_arc_seg(e, i) { va.b.unwrap_or(0.0) } else { 0.0 };
    Some(P2::new((a.x + c.x) / 2.0 + (c.y - a.y) * b / 2.0, (a.y + c.y) / 2.0 - (c.x - a.x) * b / 2.0))
}

/// `segRadius(e, i)`: the radius of an arc side, else None.
pub fn seg_radius(e: &Entity, i: usize) -> Option<f64> {
    if !is_arc_seg(e, i) {
        return None;
    }
    let (a, va) = vp(e, i)?;
    let (c, _) = vp(e, next(e, i))?;
    Some(bulge_arc(a, c, va.b.unwrap_or(0.0)).r)
}

/// `plineGrips(e)`.
pub fn pline_grips(e: &Entity) -> Vec<PGrip> {
    let (pts, _) = poly_of(e);
    let mut out: Vec<PGrip> = pts.iter().enumerate().map(|(i, p)| PGrip { x: p.x, y: p.y, key: format!("v{i}"), bar: None }).collect();
    if pts.len() > MAX_MIDDLE {
        return out;
    }
    for i in 0..usize::try_from(seg_count(e).max(0)).unwrap_or(0) {
        let (Some((a, _)), Some((b, _))) = (vp(e, i), vp(e, next(e, i))) else { continue };
        if same(a, b) {
            continue;
        }
        if let Some(m) = seg_middle(e, i) {
            out.push(PGrip { x: m.x, y: m.y, key: format!("m{i}"), bar: Some((b.y - a.y).jatan2(b.x - a.x)) });
        }
    }
    out
}

/// `offsetSegment(e, i, to)`: a straight side i moved sideways so that its line passes through `to`; each end slides along its straight
/// neighbor.
pub fn offset_segment(e: &Entity, i: usize, to: P2) -> Entity {
    let (pts, closed) = poly_of(e);
    let n = pts.len();
    let j = next(e, i);
    let (Some((a, _)), Some((b, _))) = (vp(e, i), vp(e, j)) else { return e.clone() };
    let l = len(a, b);
    if !(l > 0.0) {
        return e.clone();
    }
    let (nx, ny) = (-(b.y - a.y) / l, (b.x - a.x) / l);
    let d = (to.x - a.x) * nx + (to.y - a.y) * ny;
    if !d.is_finite() || d == 0.0 {
        return e.clone();
    }
    // where the corner `v` goes: far = the neighbor's other vertex, arc = the neighbor is an arc (it keeps its bulge)
    let corner = |v: P2, far: Option<P2>, arc: bool| -> P2 {
        if let (Some(far), false) = (far, arc) {
            let l = len(far, v);
            if l > 0.0 {
                let (ux, uy) = ((v.x - far.x) / l, (v.y - far.y) / l);
                let s = ux * nx + uy * ny;
                if s.abs() >= parallel() {
                    return P2::new(v.x + ux * d / s, v.y + uy * d / s);
                }
            }
        }
        P2::new(v.x + nx * d, v.y + ny * d)
    };
    let has_prev = closed || i > 0;
    let has_next = closed || j + 1 < n;
    let pi = (i + n - 1) % n;
    let k = (j + 1) % n;
    let pa = if has_prev { vp(e, pi).map(|x| x.0) } else { None };
    let pb = if has_next { vp(e, k).map(|x| x.0) } else { None };
    let ca = corner(a, pa, has_prev && is_arc_seg(e, pi));
    let cb = corner(b, pb, has_next && is_arc_seg(e, j));
    set_pt(e, &[(i, Ch { x: Some(ca.x), y: Some(ca.y), b: None }), (j, Ch { x: Some(cb.x), y: Some(cb.y), b: None })])
}

/// `bulgeThrough(a, b, p)`: the bulge of the arc from a to b that passes through p; None when no arc does (p on the line beyond an
/// end, or on an end).
pub fn bulge_through(a: P2, b: P2, p: P2) -> Option<f64> {
    let (ax, ay, bx, by) = (a.x - p.x, a.y - p.y, b.x - p.x, b.y - p.y);
    let cr = ax * by - ay * bx;
    let dot = ax * bx + ay * by;
    let ll = js::hypot(ax, ay) * js::hypot(bx, by);
    if !(ll > 0.0) {
        return None;
    }
    let den = ll - dot; // |bulge| = sin φ / (1 − cos φ), φ = the angle a–p–b
    if !(den > ll * 1e-6) {
        return None;
    }
    let v = -cr / den;
    v.is_finite().then_some(v)
}

/// `arcThrough(e, i, p)`: segment i bent through p (unchanged when no arc passes there).
pub fn arc_through(e: &Entity, i: usize, p: P2) -> Entity {
    let (Some((a, _)), Some((c, _))) = (vp(e, i), vp(e, next(e, i))) else { return e.clone() };
    match bulge_through(a, c, p) {
        None => e.clone(),
        Some(b) => set_pt(e, &[(i, Ch { b: Some(if b.abs() > FLAT { b } else { 0.0 }), ..Ch::default() })]),
    }
}

/// `withRadius(e, i, r, p)`: segment i with radius r between the same ends: it bulges to the side it bulged to (or, for a straight side,
/// the side of p) and stays under or over a half circle as it was. `why: "radius"` with `min` when r is under half the chord.
pub fn with_radius(e: &Entity, i: usize, r: f64, p: Option<P2>) -> GripResult {
    let (Some((a, va)), Some((c, _))) = (vp(e, i), vp(e, next(e, i))) else { return why("key") };
    let h = len(a, c) / 2.0;
    if !(h > 0.0) || !r.is_finite() || !(r >= h * (1.0 - 1e-12)) {
        return GripResult::Why { why: "radius", min: Some(h) };
    }
    let (mut side, mut major) = (1.0, false);
    if is_arc_seg(e, i) {
        let b = va.b.unwrap_or(0.0);
        side = js::sign(b);
        major = b.abs() > 1.0 + 1e-12;
    } else if let Some(p) = p {
        side = if (c.x - a.x) * (p.y - a.y) - (c.y - a.y) * (p.x - a.x) > 0.0 { -1.0 } else { 1.0 };
    }
    let q = js::max(0.0, (r - h) * (r + h)).sqrt();
    let b = side * if major { (r + q) / h } else { h / (r + q) };
    GripResult::E(set_pt(e, &[(i, Ch { b: Some(b), ..Ch::default() })]))
}

/// `addVertex(e, i, p)`: a new vertex in segment i: at p on a straight side, at the nearest point of the arc on a curved one (same
/// circle). `why: "outside"` | `"onvertex"`.
pub fn add_vertex(e: &Entity, i: usize, p: P2) -> GripResult {
    let j = next(e, i);
    let (Some((a, va)), Some((c, _))) = (vp(e, i), vp(e, j)) else { return why("key") };
    let (mut x, mut y, mut b1, mut b2) = (p.x, p.y, 0.0, 0.0);
    let t;
    if is_arc_seg(e, i) {
        let ab = va.b.unwrap_or(0.0);
        let g = bulge_arc(a, c, ab);
        let s = js::sign(ab);
        let sweep = 4.0 * ab.abs().jatan();
        let from = (a.y - g.cy).jatan2(a.x - g.cx);
        let at = mod_tau(s * ((p.y - g.cy).jatan2(p.x - g.cx) - from));
        if !(at > 1e-9 && at < sweep - 1e-9) {
            return why("outside");
        }
        t = at / sweep;
        x = g.cx + g.r * (from + s * at).jcos();
        y = g.cy + g.r * (from + s * at).jsin();
        b1 = s * (at / 4.0).jtan();
        b2 = s * ((sweep - at) / 4.0).jtan();
    } else {
        let l = len(a, c);
        t = if l > 0.0 { js::min(1.0, js::max(0.0, ((p.x - a.x) * (c.x - a.x) + (p.y - a.y) * (c.y - a.y)) / (l * l))) } else { 0.5 };
    }
    let at = P2::new(x, y);
    if same(at, a) || same(at, c) {
        return why("onvertex");
    }
    let mut first = va.clone();
    first.b = Some(b1);
    let mut added = Vertex { x, y, b: Some(b2), extra: Default::default() };
    if let Some(z) = va.extra.get("z") {
        added.extra.insert("z".into(), z.clone());
    }
    // a tapering segment: the new vertex takes the width at that point of the taper
    if va.extra.contains_key("sw") || va.extra.contains_key("ew") {
        let w = e.get("w").and_then(Value::as_f64).unwrap_or(0.0);
        let sw = va.num("sw").unwrap_or(w);
        let ew = va.num("ew").unwrap_or(w);
        let mid = sw + (ew - sw) * t;
        first.extra.insert("sw".into(), num(sw));
        first.extra.insert("ew".into(), num(mid));
        added.extra.insert("sw".into(), num(mid));
        added.extra.insert("ew".into(), num(ew));
    }
    let mut pts = poly_of(e).0.to_vec();
    pts.splice(i..=i, [first, added]);
    GripResult::E(with_pts(e, pts))
}

/// `removeVertex(e, i)`: vertex i taken out; the two sides that met there become one straight side. `why: "closed"` | `"open"`.
pub fn remove_vertex(e: &Entity, i: usize) -> GripResult {
    let (pts, closed) = poly_of(e);
    let n = pts.len();
    if closed && n <= 3 {
        return why("closed");
    }
    if !closed && n <= 2 {
        return why("open");
    }
    let gone = pts.get(i);
    let mut out = pts.to_vec();
    if closed || i > 0 {
        let k = (i + n - 1) % n;
        let mut prev = gone_prev(&out, k);
        prev.b = Some(0.0);
        if closed || i + 1 < n {
            // the JavaScript reads `gone.ew` here: a vertex that is not there throws
            let Some(gone) = gone else { return why("key") };
            if prev.extra.contains_key("sw") || gone.extra.contains_key("ew") {
                let w = e.get("w").and_then(Value::as_f64).unwrap_or(0.0);
                prev.extra.insert("ew".into(), num(gone.num("ew").unwrap_or(w)));
            }
        }
        if let Some(slot) = out.get_mut(k) {
            *slot = prev;
        }
    }
    if i < out.len() {
        out.remove(i);
    }
    GripResult::E(with_pts(e, out))
}
fn gone_prev(v: &[Vertex], k: usize) -> Vertex {
    v.get(k).cloned().unwrap_or(Vertex::new(f64::NAN, f64::NAN, 0.0))
}

/// An open polyline's end i, seen from the vertex next to it: (index of that vertex, the anchor, the end, the bulge from the anchor to
/// the end).
fn end_of(e: &Entity, i: usize) -> Option<(usize, P2, P2, f64)> {
    let n = poly_of(e).0.len();
    let j = if i == 0 { 1 } else { n.checked_sub(2)? };
    let (a, va) = vp(e, j)?;
    let (en, ve) = vp(e, i)?;
    let bulge = if i == 0 { -ve.bulge() } else { va.bulge() };
    let b = if bulge.abs() > FLAT && !same(a, en) { bulge } else { 0.0 };
    Some((j, a, en, b))
}
fn set_end(e: &Entity, i: usize, j: usize, p: P2, b: f64) -> Entity {
    if i == 0 {
        // `-b || 0`
        let nb = if -b == 0.0 || (-b).is_nan() { 0.0 } else { -b };
        set_pt(e, &[(0, Ch { x: Some(p.x), y: Some(p.y), b: Some(nb) })])
    } else {
        set_pt(e, &[(i, Ch { x: Some(p.x), y: Some(p.y), b: None }), (j, Ch { b: Some(b), ..Ch::default() })])
    }
}

/// How an end is lengthened: by a length (negative shortens) or to the pointer.
#[derive(Clone, Copy, Debug)]
pub enum How {
    By(f64),
    To(P2),
}

/// `lengthenEnd(e, i, how)`: end i of an open polyline drawn out or in along its last segment: the line's own direction, or the arc's own
/// circle. `why: "short" | "full" | "zero"`.
pub fn lengthen_end(e: &Entity, i: usize, how: How) -> GripResult {
    let Some((j, a, en, b)) = end_of(e, i) else { return why("key") };
    let chord = len(a, en);
    if !(chord > 0.0) {
        return why("zero");
    }
    if b == 0.0 {
        let (ux, uy) = ((en.x - a.x) / chord, (en.y - a.y) / chord);
        let l = match how {
            How::To(t) => (t.x - a.x) * ux + (t.y - a.y) * uy,
            How::By(by) => chord + by,
        };
        if !(l > chord * 1e-9) {
            return why("short");
        }
        return GripResult::E(set_end(e, i, j, P2::new(a.x + ux * l, a.y + uy * l), 0.0));
    }
    let g = bulge_arc(a, en, b);
    let s = js::sign(b);
    let sweep = 4.0 * b.abs().jatan();
    let from = (a.y - g.cy).jatan2(a.x - g.cx);
    let nu = match how {
        How::To(t) => mod_tau(s * ((t.y - g.cy).jatan2(t.x - g.cx) - from)),
        How::By(by) => sweep + by / g.r,
    };
    if !(nu > 1e-6) {
        return why("short");
    }
    if !(nu < TAU - 1e-3) {
        return why("full");
    }
    let p = P2::new(g.cx + g.r * (from + s * nu).jcos(), g.cy + g.r * (from + s * nu).jsin());
    GripResult::E(set_end(e, i, j, p, s * (nu / 4.0).jtan()))
}

/// `parse(key)`: the kind letter and the index (None when the number is not an index).
fn parse(key: &str) -> (char, Option<usize>) {
    let kind = key.chars().next().unwrap_or('\0');
    let rest: String = key.chars().skip(1).collect();
    let n = js::str_to_number(&rest);
    let i = (n.fract() == 0.0 && (0.0..1.0e9).contains(&n)).then(|| format!("{n}").parse::<usize>().ok()).flatten();
    (kind, i)
}
/// `segOfVertex(e, i)`: the segment a vertex's "Add vertex" splits: the one after it, or the last one for the end of an open polyline.
pub fn seg_of_vertex(e: &Entity, i: usize) -> usize {
    let (pts, closed) = poly_of(e);
    if !closed && i + 1 == pts.len() { i.saturating_sub(1) } else { i }
}

/// `gripModes(e, key)`: what this grip can do, the plain drag (`stretch`) first.
pub fn grip_modes(e: &Entity, key: &str) -> Vec<&'static str> {
    let (kind, i) = parse(key);
    let Some(i) = i else { return Vec::new() };
    match kind {
        'm' => vec!["stretch", "addv", if is_arc_seg(e, i) { "toline" } else { "toarc" }],
        'v' if is_end(e, i) => vec!["stretch", "lengthen", "addv", "removev"],
        'v' => vec!["stretch", "addv", "removev"],
        _ => Vec::new(),
    }
}

/// `plineGripMove(e, key, to)`: a middle grip dragged.
pub fn pline_grip_move(e: &Entity, key: &str, to: P2) -> Entity {
    let (kind, i) = parse(key);
    let Some(i) = i else { return e.clone() };
    if kind != 'm' || i64::try_from(i).unwrap_or(i64::MAX) >= seg_count(e) {
        return e.clone();
    }
    if is_arc_seg(e, i) { arc_through(e, i, to) } else { offset_segment(e, i, to) }
}

/// `applyGrip(e, key, mode, p)`: the entity after `mode` with the pointer at p.
pub fn apply_grip(e: &Entity, key: &str, mode: &str, p: P2) -> GripResult {
    let (kind, i) = parse(key);
    let Some(i) = i else { return why("key") };
    match mode {
        "lengthen" => lengthen_end(e, i, How::To(p)),
        "removev" => remove_vertex(e, i),
        "addv" => add_vertex(e, if kind == 'm' { i } else { seg_of_vertex(e, i) }, p),
        "toline" => GripResult::E(set_pt(e, &[(i, Ch { b: Some(0.0), ..Ch::default() })])),
        "toarc" => GripResult::E(arc_through(e, i, p)),
        _ if kind == 'm' => GripResult::E(pline_grip_move(e, key, p)),
        _ => GripResult::E(set_pt(e, &[(i, Ch { x: Some(p.x), y: Some(p.y), b: None })])),
    }
}

/// `typedValue(e, key, mode)`: `"radius"` | `"length"` | None: what a typed number means for this grip.
pub fn typed_value(e: &Entity, key: &str, mode: &str) -> Option<&'static str> {
    let (kind, i) = parse(key);
    if mode == "lengthen" {
        return Some("length");
    }
    if kind == 'm' && (mode == "toarc" || (mode == "stretch" && i.is_some_and(|i| is_arc_seg(e, i)))) {
        return Some("radius");
    }
    None
}

/// `applyTyped(e, key, mode, v, p)`.
pub fn apply_typed(e: &Entity, key: &str, mode: &str, v: f64, p: Option<P2>) -> GripResult {
    let (_, i) = parse(key);
    let Some(i) = i else { return why("key") };
    if typed_value(e, key, mode) == Some("length") { lengthen_end(e, i, How::By(v)) } else { with_radius(e, i, v, p) }
}
