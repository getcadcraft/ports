//! opening-heads.js — MW.266: the shaped head of a wall opening (a hole with no door or window). A head is `{ kind: 'flat' | 'arch' |
//! 'halfround' | 'rounded' | 'circle' | 'outline', rise (arch), radius (rounded: the two upper corners), pts (outline) }`; everything is
//! in the wall's face plane, mm: x along the wall from the opening's near edge (0..w), y up from its sill (0..h). A point of an outline or
//! path is `[x, y, bulge]` with a bulge of 0 meaning none (`tan` of a quarter of the arc's turn).

use serde_json::Value as J;

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::writer::W;
use cc_io_ifc::model::Id;

pub const HEAD_KINDS: [&str; 6] = ["flat", "arch", "halfround", "rounded", "circle", "outline"];
pub const SHAPE_PSET: &str = "CadCraft_OpeningShape";
/// `HEAD_STEP`: 4 degrees
pub const HEAD_STEP: f64 = 4.0 * std::f64::consts::PI / 180.0;
/// the smallest rise or corner radius (mm)
pub const HEAD_MIN: f64 = 10.0;
const EPS: f64 = 1e-6;
/// tan(22.5 degrees): a quarter turn
const QUARTER: f64 = std::f64::consts::SQRT_2 - 1.0;

/// A point of a path: `[x, y, bulge]`.
pub type PtB = [f64; 3];

/// A head as `cleanHead` leaves it: only what its kind uses (`rise` / `radius` / `pts` are NaN / None when the kind does not use them).
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub kind: String,
    pub rise: f64,
    pub radius: f64,
    pub pts: Option<Vec<PtB>>,
}

/// What a caller holds before cleaning: any kind word and settings (`Number(undefined)` is NaN).
#[derive(Clone, Debug, PartialEq)]
pub struct RawHead {
    pub kind: String,
    pub rise: f64,
    pub radius: f64,
    pub pts: Option<Vec<PtB>>,
}
impl RawHead {
    pub fn new(kind: &str) -> RawHead {
        RawHead { kind: kind.to_string(), rise: f64::NAN, radius: f64::NAN, pts: None }
    }
}

fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `cleanHead(head)`: the head with only what its kind uses, or None for a flat one (or no head, or an unknown kind).
pub fn clean_head(head: Option<&RawHead>) -> Option<Head> {
    let h = head?;
    if !HEAD_KINDS.contains(&h.kind.as_str()) || h.kind == "flat" {
        return None;
    }
    let mut q = Head { kind: h.kind.clone(), rise: f64::NAN, radius: f64::NAN, pts: None };
    match h.kind.as_str() {
        "arch" => q.rise = h.rise,
        "rounded" => q.radius = h.radius,
        "outline" => match &h.pts {
            Some(p) if p.len() >= 2 => q.pts = Some(p.clone()),
            _ => return None,
        },
        _ => {}
    }
    Some(q)
}

/// `headProblem(head, w, h)`: None or a lang key saying what is wrong.
pub fn head_problem(head: Option<&RawHead>, w: f64, h: f64) -> Option<&'static str> {
    let q = clean_head(head)?;
    if q.kind == "arch" {
        if !(q.rise >= HEAD_MIN) {
            return Some("wshape.err.risesmall");
        }
        if q.rise > w / 2.0 + EPS {
            return Some("wshape.err.rise");
        }
        if q.rise > h + EPS {
            return Some("wshape.err.risehigh");
        }
    }
    if q.kind == "halfround" && w / 2.0 > h + EPS {
        return Some("wshape.err.halfround");
    }
    if q.kind == "rounded" {
        if !(q.radius >= HEAD_MIN) {
            return Some("wshape.err.radiussmall");
        }
        if q.radius > m::min(w, h) / 2.0 + EPS {
            return Some("wshape.err.radius");
        }
    }
    if q.kind == "circle" && (w - h).abs() > 0.5 {
        return Some("wshape.err.circle");
    }
    None
}

/// `riseOf(q, w)`: the rise of the curved top: an arch's own, half the width for a half round, else 0.
pub fn rise_of(q: Option<&Head>, w: f64) -> f64 {
    match q {
        Some(q) if q.kind == "arch" => m::min(q.rise, w / 2.0),
        Some(q) if q.kind == "halfround" => w / 2.0,
        _ => 0.0,
    }
}
/// `archCircle(w, h, f)`: the arch's circle: radius and centre height above the sill, for a rise f over a width w.
pub fn arch_circle(w: f64, h: f64, f: f64) -> (f64, f64) {
    let r = (w * w / 4.0 + f * f) / (2.0 * f);
    (r, h - r)
}

/// `headPath(head, w, h)`: the outline counter-clockwise, arcs as bulges.
pub fn head_path(head: Option<&RawHead>, w: f64, h: f64) -> Vec<PtB> {
    let Some(q) = clean_head(head) else { return vec![[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]] };
    if q.kind == "outline" {
        return q.pts.unwrap_or_default();
    }
    if q.kind == "circle" {
        return vec![[0.0, h / 2.0, 1.0], [w, h / 2.0, 1.0]];
    }
    let pts: Vec<PtB> = if q.kind == "rounded" {
        let r = q.radius;
        vec![[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h - r, QUARTER], [w - r, h, 0.0], [r, h, QUARTER], [0.0, h - r, 0.0]]
    } else {
        let f = rise_of(Some(&q), w);
        vec![[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h - f, 2.0 * f / w], [0.0, h - f, 0.0]]
    };
    // an edge of no length (a half round as high as half its width, corners that meet) is not written
    let n = pts.len();
    pts.iter()
        .enumerate()
        .filter(|(i, p)| {
            let nx = pts[(i + 1) % n];
            truthy(p[2]) || m::hypot(nx[0] - p[0], nx[1] - p[1]) > EPS
        })
        .map(|(_, p)| *p)
        .collect()
}

/// `arcBetween(p, q, b, step)`: the points of the arc from p to q with bulge b, without its ends.
fn arc_between(p: PtB, q: PtB, b: f64, step: f64) -> Vec<V2> {
    let turn = 4.0 * m::atan(b);
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let c = m::hypot(dx, dy);
    let r = c / (2.0 * m::sin(turn.abs() / 2.0));
    let k = (c / 2.0) / m::tan(turn / 2.0);
    let cc = [(p[0] + q[0]) / 2.0 - dy / c * k, (p[1] + q[1]) / 2.0 + dx / c * k];
    let a0 = m::atan2(p[1] - cc[1], p[0] - cc[0]);
    let n = m::max(2.0, 2.0 * (turn.abs() / (2.0 * step) - EPS).ceil());
    let mut out = Vec::new();
    let mut i = 1.0;
    while i < n {
        let a = a0 + turn * i / n;
        out.push([cc[0] + r * m::cos(a), cc[1] + r * m::sin(a)]);
        i += 1.0;
    }
    out
}

/// `outlinePoints(pts, step)`: the outline's points with its arcs faceted (step: angle per piece).
pub fn outline_points(pts: &[PtB], step: f64) -> Vec<V2> {
    let mut out = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        out.push([p[0], p[1]]);
        if truthy(p[2]) {
            out.extend(arc_between(*p, pts[(i + 1) % pts.len()], p[2], step));
        }
    }
    out
}

/// `headOutline(kind, w, h, { rise, radius, dia, pts }, step)`: closed, arcs faceted by an angle step.
pub fn head_outline(kind: &str, w: f64, h: f64, rise: f64, radius: f64, dia: f64, pts: Option<&[PtB]>, step: f64) -> R<Vec<V2>> {
    if kind == "outline" {
        let p = pts.ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined (reading 'forEach')".into()))?;
        return Ok(outline_points(p, step));
    }
    let big = kind == "circle" && dia > 0.0;
    let (ww, hh) = if big { (dia, dia) } else { (w, h) };
    let raw = RawHead { kind: kind.to_string(), rise, radius, pts: None };
    let path = head_path(Some(&raw), ww, hh);
    let mut out = Vec::new();
    for (i, p) in path.iter().enumerate() {
        out.push([p[0], p[1]]);
        if truthy(p[2]) {
            out.extend(arc_between(*p, path[(i + 1) % path.len()], p[2], step));
        }
    }
    Ok(out)
}

/// `outlineBox(pts)`: `[x0, y0, x1, y1]` of an outline, its arcs exact.
pub fn outline_box(pts: &[PtB]) -> [f64; 4] {
    let mut all = outline_points(pts, HEAD_STEP);
    let tau = 2.0 * std::f64::consts::PI;
    for (i, p) in pts.iter().enumerate() {
        if !truthy(p[2]) {
            continue;
        }
        let q = pts[(i + 1) % pts.len()];
        let turn = 4.0 * m::atan(p[2]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let c = m::hypot(dx, dy);
        let r = c / (2.0 * m::sin(turn.abs() / 2.0));
        let k = (c / 2.0) / m::tan(turn / 2.0);
        let cc = [(p[0] + q[0]) / 2.0 - dy / c * k, (p[1] + q[1]) / 2.0 + dx / c * k];
        let a0 = m::atan2(p[1] - cc[1], p[0] - cc[0]);
        for j in 0..4 {
            let a = f64::from(j) * std::f64::consts::PI / 2.0;
            let d = (((if turn > 0.0 { a - a0 } else { a0 - a }) % tau) + tau) % tau;
            if d <= turn.abs() + 1e-12 {
                all.push([cc[0] + r * m::cos(a), cc[1] + r * m::sin(a)]);
            }
        }
    }
    let rr = |v: f64| m::round(v * 1e6) / 1e6;
    [
        rr(m::min_of(all.iter().map(|p| p[0]))),
        rr(m::min_of(all.iter().map(|p| p[1]))),
        rr(m::max_of(all.iter().map(|p| p[0]))),
        rr(m::max_of(all.iter().map(|p| p[1]))),
    ]
}

/// `crossings(poly, axis, v)`: where the faceted polygon crosses the line x = v (axis 0) or y = v (axis 1): the other coordinates, sorted.
fn crossings(poly: &[V2], axis: usize, v: f64) -> Vec<f64> {
    let o = 1 - axis;
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[axis] <= v) == (b[axis] <= v) {
            continue;
        }
        out.push(a[o] + (v - a[axis]) * (b[o] - a[o]) / (b[axis] - a[axis]));
    }
    out.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `outlineSimple(pts)`: can every level and upright line cross the outline only twice?
pub fn outline_simple(pts: &[PtB]) -> bool {
    let poly = outline_points(pts, HEAD_STEP);
    if poly.len() < 3 {
        return false;
    }
    for axis in 0..2 {
        let mut at: Vec<f64> = Vec::new();
        for p in &poly {
            let v = m::round(p[axis] * 1000.0) / 1000.0;
            if !at.contains(&v) {
                at.push(v);
            }
        }
        at.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for i in 0..at.len().saturating_sub(1) {
            if at[i + 1] - at[i] > 0.01 && crossings(&poly, axis, (at[i] + at[i + 1]) / 2.0).len() > 2 {
                return false;
            }
        }
    }
    true
}

/// `outlineSpan(pts, axis, v)`
pub fn outline_span(pts: &[PtB], axis: usize, v: f64) -> Option<[f64; 2]> {
    let poly = outline_points(pts, std::f64::consts::PI / 180.0);
    let b = outline_box(pts);
    let (lo, hi) = (b[axis], b[axis + 2]);
    if v < lo - EPS || v > hi + EPS {
        return None;
    }
    let at = crossings(&poly, axis, m::min(hi - 1e-4, m::max(lo + 1e-4, v)));
    if at.len() >= 2 { Some([at[0], at[at.len() - 1]]) } else { None }
}

/// `outlineArea(pts)`: the exact area of an outline with arcs.
pub fn outline_area(pts: &[PtB]) -> f64 {
    let (mut chord, mut arcs) = (0.0, 0.0);
    for (i, p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        chord += (p[0] * q[1] - q[0] * p[1]) / 2.0;
        if !truthy(p[2]) {
            continue;
        }
        let turn = 4.0 * m::atan(p[2]);
        let r = m::hypot(q[0] - p[0], q[1] - p[1]) / (2.0 * m::sin(turn.abs() / 2.0));
        let t = turn.abs();
        arcs += m::sign(p[2]) * r * r * (t - m::sin(t)) / 2.0;
    }
    (chord + arcs).abs()
}

/// An opening as the wall's drawings read it: its box and head.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleOpening {
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    pub head: Option<Head>,
}

/// `holeOf(o)`: an opening with a drawn outline gets the hole's own box and the outline moved into it; any other is returned as it is.
pub fn hole_of(o: &HoleOpening) -> HoleOpening {
    let Some(h) = o.head.as_ref().filter(|h| h.kind == "outline") else { return o.clone() };
    let Some(pts) = h.pts.as_ref() else { return o.clone() };
    let [x0, y0, x1, y1] = outline_box(pts);
    if x0.abs() < EPS && y0.abs() < EPS && (x1 - o.width).abs() < EPS && (y1 - o.height).abs() < EPS {
        return o.clone();
    }
    let moved: Vec<PtB> =
        pts.iter().map(|p| if truthy(p[2]) { [p[0] - x0, p[1] - y0, p[2]] } else { [p[0] - x0, p[1] - y0, 0.0] }).collect();
    HoleOpening {
        offset: o.offset + x0,
        width: x1 - x0,
        sill: o.sill + y0,
        height: y1 - y0,
        head: Some(Head { kind: "outline".into(), rise: f64::NAN, radius: f64::NAN, pts: Some(moved) }),
    }
}

/// `headArea(head, w, h)`: mm squared, exact.
pub fn head_area(head: Option<&RawHead>, w: f64, h: f64) -> f64 {
    let Some(q) = clean_head(head) else { return w * h };
    if q.kind == "outline" {
        return outline_area(q.pts.as_deref().unwrap_or(&[]));
    }
    if q.kind == "circle" {
        return std::f64::consts::PI * w * w / 4.0;
    }
    if q.kind == "rounded" {
        return w * h - (2.0 - std::f64::consts::PI / 2.0) * q.radius * q.radius;
    }
    let f = rise_of(Some(&q), w);
    let turn = 4.0 * m::atan(2.0 * f / w);
    let (r, _) = arch_circle(w, h, f);
    w * (h - f) + r * r * (turn - m::sin(turn)) / 2.0
}

/// `revealLength(head, w, h)`: mm of outline round the hole, without the sill it stands on (a circle has none).
pub fn reveal_length(head: Option<&RawHead>, w: f64, h: f64) -> f64 {
    let Some(q) = clean_head(head) else { return 2.0 * h + w };
    if q.kind == "outline" {
        let pts = q.pts.as_deref().unwrap_or(&[]);
        let foot = outline_box(pts)[1];
        let mut l = 0.0;
        for (i, p) in pts.iter().enumerate() {
            let n = pts[(i + 1) % pts.len()];
            let c = m::hypot(n[0] - p[0], n[1] - p[1]);
            let t = (4.0 * m::atan(if truthy(p[2]) { p[2] } else { 0.0 })).abs();
            if !truthy(p[2]) && (p[1] - foot).abs() < 0.5 && (n[1] - foot).abs() < 0.5 {
                continue;
            }
            l += if truthy(p[2]) { c / (2.0 * m::sin(t / 2.0)) * t } else { c };
        }
        return l;
    }
    if q.kind == "circle" {
        return std::f64::consts::PI * w;
    }
    if q.kind == "rounded" {
        return 2.0 * (h - q.radius) + (w - 2.0 * q.radius) + std::f64::consts::PI * q.radius;
    }
    let f = rise_of(Some(&q), w);
    let turn = 4.0 * m::atan(2.0 * f / w);
    let (r, _) = arch_circle(w, h, f);
    2.0 * (h - f) + r * turn
}

fn leg(r: f64, d: f64) -> f64 {
    m::max(0.0, r * r - d * d).sqrt()
}

fn no_pts(r: &RawHead) -> R<&[PtB]> {
    r.pts.as_deref().ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'forEach')".into()))
}

/// `headSpanAt(head, w, h, x)`: [lowest, highest] the hole at x along, or None.
pub fn head_span_at(head: Option<&RawHead>, w: f64, h: f64, x: f64) -> R<Option<[f64; 2]>> {
    if let Some(r) = head.filter(|r| r.kind == "outline") {
        return Ok(outline_span(no_pts(r)?, 0, x));
    }
    if x < -EPS || x > w + EPS {
        return Ok(None);
    }
    let Some(q) = clean_head(head) else { return Ok(Some([0.0, h])) };
    if q.kind == "circle" {
        let s = leg(w / 2.0, x - w / 2.0);
        return Ok(Some([h / 2.0 - s, h / 2.0 + s]));
    }
    if q.kind == "rounded" {
        let r = q.radius;
        let d = if x < r {
            r - x
        } else if x > w - r {
            x - (w - r)
        } else {
            0.0
        };
        return Ok(Some([0.0, h - r + leg(r, d)]));
    }
    let f = rise_of(Some(&q), w);
    let (r, cy) = arch_circle(w, h, f);
    Ok(Some([0.0, cy + leg(r, x - w / 2.0)]))
}

/// `headWidthAt(head, w, h, y)`: [from, to] the hole at height y, or None.
pub fn head_width_at(head: Option<&RawHead>, w: f64, h: f64, y: f64) -> R<Option<[f64; 2]>> {
    if let Some(r) = head.filter(|r| r.kind == "outline") {
        return Ok(outline_span(no_pts(r)?, 1, y));
    }
    if y < -EPS || y > h + EPS {
        return Ok(None);
    }
    let Some(q) = clean_head(head) else { return Ok(Some([0.0, w])) };
    if q.kind == "circle" {
        let s = leg(w / 2.0, y - h / 2.0);
        return Ok(Some([w / 2.0 - s, w / 2.0 + s]));
    }
    if q.kind == "rounded" {
        let r = q.radius;
        if y <= h - r {
            return Ok(Some([0.0, w]));
        }
        let s = leg(r, y - (h - r));
        return Ok(Some([r - s, w - r + s]));
    }
    let f = rise_of(Some(&q), w);
    if y <= h - f {
        return Ok(Some([0.0, w]));
    }
    let (r, cy) = arch_circle(w, h, f);
    let s = leg(r, y - cy);
    Ok(Some([w / 2.0 - s, w / 2.0 + s]))
}

/// A cleaned head as a raw one (for the functions that take either).
pub fn raw_of(h: &Head) -> RawHead {
    RawHead { kind: h.kind.clone(), rise: h.rise, radius: h.radius, pts: h.pts.clone() }
}

/// `atCut(opening, cutZ)`: an opening as a level cut finds it: its offset and width there, or None when the cut misses it.
pub fn at_cut(opening: &HoleOpening, cut_z: f64) -> R<Option<HoleOpening>> {
    let o = hole_of(opening);
    let raw = o.head.as_ref().map(raw_of);
    let Some(span) = head_width_at(raw.as_ref(), o.width, o.height, cut_z - o.sill)? else { return Ok(None) };
    Ok(if span[1] - span[0] > EPS { Some(HoleOpening { offset: o.offset + span[0], width: span[1] - span[0], ..o }) } else { None })
}

/// `Number(v)` of a parsed JSON value.
fn number_of(v: &J) -> f64 {
    match v {
        J::Null => 0.0,
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(s) => crate::js::str_num(s),
        J::Array(a) if a.is_empty() => 0.0,
        J::Array(a) if a.len() == 1 => number_of(&a[0]),
        _ => f64::NAN,
    }
}
fn json_truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(truthy),
        J::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// `readHead(w, openingId)`: what the opening's `CadCraft_OpeningShape` says of its head (lengths in the file's unit) → a head or None.
pub fn read_head(w: &mut W<'_>, opening_id: Id) -> R<Option<Head>> {
    let Some(ps) = w.read_pset(opening_id, SHAPE_PSET)? else { return Ok(None) };
    let Some(head) = ps.get("Head").filter(|h| h.truthy()) else { return Ok(None) };
    let mm = |v: Option<&crate::wapi::P>| m::round(v.map_or(f64::NAN, crate::wapi::P::number) * w.unit_mm * 1e6) / 1e6;
    let kind = head.string();
    if kind == "outline" {
        let text = ps.get("Outline").map_or_else(|| "undefined".to_string(), crate::wapi::P::string);
        let pts: Option<Vec<PtB>> = match serde_json::from_str::<J>(&text) {
            Ok(J::Array(a)) if a.len() >= 2 => {
                let mut out = Vec::new();
                for p in &a {
                    let J::Array(c) = p else { return Err(JsErr("TypeError: Cannot read properties of null (reading '2')".into())) };
                    let g = |i: usize| c.get(i).map_or(f64::NAN, number_of);
                    let bulge = c.get(2).filter(|b| json_truthy(b)).map_or(0.0, number_of);
                    out.push([g(0), g(1), bulge]);
                }
                Some(out)
            }
            _ => None,
        };
        return Ok(clean_head(Some(&RawHead { kind: "outline".into(), rise: f64::NAN, radius: f64::NAN, pts })));
    }
    let raw = RawHead { kind, rise: mm(ps.get("Rise")), radius: mm(ps.get("Radius")), pts: None };
    Ok(clean_head(Some(&raw)))
}

/// `openingArea(w, openingId, width, height)`: the area of one hole as the wall's quantities take it off.
pub fn opening_area(w: &mut W<'_>, opening_id: Id, width: f64, height: f64) -> R<f64> {
    let h = read_head(w, opening_id)?;
    let raw = h.as_ref().map(raw_of);
    Ok(head_area(raw.as_ref(), width, height))
}
