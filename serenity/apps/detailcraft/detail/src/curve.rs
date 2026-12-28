//! curve.js — a member rolled to a circular arc. No DOM. Millimeters.
//!
//! A member keeps its straight line from start to end: that is the arc's chord. `member.curve = { rise, axis }`:
//!   rise  the arc's height at mid-chord (mm), signed: + toward the section's +v (strong axis) or +u (weak axis)
//!   axis  `strong` (rolled in the plane of the web: the depth bends) | `weak` (rolled in the plane of the flanges)
//! The rise is kept under half the chord (less than a half circle).
//!
//! A part cut from a curved member gets `part.curve = { R, rise, axis, x0, dev }`: R the radius of the member's center line, x0
//! where the chord's midpoint is along the part (part x), dev the part's length measured along the curved center line.

use crate::geom::{Frame, V3, frame, to_world};
use crate::js::{asin, atan2, cos, hypot, max, min, round, sin, to_number};
use serde_json::Value;

/// `{ rise, axis }`: a member's curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub rise: f64,
    pub axis: &'static str,
}
/// `{ R, rise, axis, x0, dev }`: a part's curve.
#[derive(Clone, Debug, PartialEq)]
pub struct PartCurve {
    pub r: f64,
    pub rise: f64,
    pub axis: &'static str,
    pub x0: f64,
    pub dev: f64,
}
fn axis_of(v: Option<&Value>) -> &'static str {
    if v.and_then(Value::as_str) == Some("weak") { "weak" } else { "strong" }
}
/// `cleanCurve(c)`: a member's curve from untrusted input, or None (straight).
pub fn clean_curve(c: &Value) -> Option<Curve> {
    let o = c.as_object()?;
    let rise = round(o.get("rise").map_or(f64::NAN, to_number) * 1000.0) / 1000.0;
    if !rise.is_finite() || rise.abs() < 0.5 || rise.abs() > 1e6 {
        return None;
    }
    Some(Curve { rise, axis: axis_of(o.get("axis")) })
}
/// `radiusOf(chord, rise)`: the radius of an arc of this chord and rise (both mm, rise > 0).
pub fn radius_of(chord: f64, rise: f64) -> f64 {
    let s = rise.abs();
    (chord * chord / 4.0 + s * s) / (2.0 * s)
}
/// `riseFits(chord, rise)`: does the rise fit the chord (less than a half circle)?
pub fn rise_fits(chord: f64, rise: f64) -> bool {
    rise.abs() < chord / 2.0 - 1e-6
}
/// `riseOfRadius(chord, R)`: the rise of the arc of this radius over a chord (both mm), less than a half circle; None when the
/// radius is under half the chord.
pub fn rise_of_radius(chord: f64, r: f64) -> Option<f64> {
    let h = chord / 2.0;
    if r > h + 1e-6 { Some(r - (r * r - h * h).sqrt()) } else { None }
}
/// What `arcThrough` finds: `{ rise, axis, rotation }`, or the reason there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum ArcThrough {
    Arc {
        rise: f64,
        axis: &'static str,
        rotation: f64,
    },
    /// `line`, `between` or `half`
    Error(&'static str),
}
/// `arcThrough(start, end, rotation, axis, p)`: the arc through a member's two ends and a third point p.
pub fn arc_through(start: V3, end: V3, rotation: f64, axis: &str, p: V3) -> ArcThrough {
    let f = frame(start, end, rotation);
    let w = [p[0] - start[0], p[1] - start[1], p[2] - start[2]];
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (px, pu, pv) = (dot(w, f.x), dot(w, f.u), dot(w, f.v));
    let h = hypot(pu, pv);
    let c = f.len;
    if !(h >= 0.5) {
        return ArcThrough::Error("line");
    }
    if !(px > 0.0 && px < c) {
        return ArcThrough::Error("between");
    }
    let k = ((px - c / 2.0).powi(2) + h * h - (c / 2.0).powi(2)) / (2.0 * h); // the center, from the chord toward p: under 0, on the other side
    if !(k < -1e-6) {
        return ArcThrough::Error("half");
    }
    let rise = hypot(c / 2.0, k) + k;
    let weak = axis == "weak";
    let in_plane = (if weak { pv } else { pu }).abs() <= 1.0;
    let turn = if in_plane { 0.0 } else { (if weak { atan2(pv, pu) } else { atan2(-pu, pv) }) * 180.0 / std::f64::consts::PI };
    let r3 = |v: f64| round(v * 1000.0) / 1000.0 + 0.0;
    let rot = if rotation.is_nan() || rotation == 0.0 { 0.0 } else { rotation };
    ArcThrough::Arc {
        rise: r3((if in_plane && (if weak { pu } else { pv }) < 0.0 { -1.0 } else { 1.0 }) * rise),
        axis: if weak { "weak" } else { "strong" },
        rotation: r3((((rot + turn) % 360.0) + 360.0) % 360.0),
    }
}
/// `cutLength(part)`: the length a part is cut to: a rolled one is cut along its center line, longer than the straight line
/// between its ends.
pub fn cut_length(length: f64, curve: Option<&PartCurve>) -> f64 {
    curve.map_or(length, |c| c.dev)
}
/// The angle (rad) of the center line's point over part x (a chord position), from the chord's midpoint.
fn angle_at(c: &PartCurve, x: f64) -> f64 {
    asin(max(-1.0, min(1.0, (x - c.x0) / c.r)))
}
/// `arcBetween(c, a, b)`: the developed length from part x = a to x = b, along the center line.
pub fn arc_between(c: &PartCurve, a: f64, b: f64) -> f64 {
    c.r * (angle_at(c, b) - angle_at(c, a))
}
/// `partCurve(curve, L0, a, len)`: the part's curve, for build.js: member chord L0, the part's start at chord position a, its
/// chord length len.
pub fn part_curve(curve: Option<&Curve>, l0: f64, a: f64, len: f64) -> Option<PartCurve> {
    let curve = curve?;
    if !rise_fits(l0, curve.rise) {
        return None;
    }
    let r = radius_of(l0, curve.rise);
    let mut c = PartCurve { r, rise: curve.rise, axis: curve.axis, x0: l0 / 2.0 - a, dev: 0.0 };
    c.dev = arc_between(&c, 0.0, len);
    Some(c)
}
/// `bendPoint(c, u, v, x)`: a point of the straight part (u, v across; x along the chord) moved onto the arc → `[u, v, x]`.
pub fn bend_point(c: &PartCurve, u: f64, v: f64, x: f64) -> V3 {
    let k = if c.rise >= 0.0 { 1.0 } else { -1.0 };
    let s = c.rise.abs();
    let th = angle_at(c, x);
    let off = if c.axis == "weak" { u * k } else { v * k }; // across, toward the arc's outside
    let along = c.x0 + (c.r + off) * sin(th);
    let up = (c.r + off) * cos(th) - (c.r - s);
    if c.axis == "weak" { [up * k, v, along] } else { [u, up * k, along] }
}
/// `rolledPoint(part, x, u, v)`: a point of a rolled part (part x along the chord, u, v across) on its arc, in the world; past an
/// end cut at an angle it is brought back onto the cut. `end_x(end, u, v)` is geom.js `endX` of the part.
pub fn rolled_point(c: &PartCurve, f: &Frame, voff: f64, end_x: &dyn Fn(&str, f64, f64) -> f64, x: f64, u: f64, v: f64) -> V3 {
    let xx = min(max(x, end_x("start", u, v)), end_x("end", u, v));
    let [uu, vv, xp] = bend_point(c, u, v, xx);
    to_world(f, xp, uu, vv, voff)
}
/// `turnAt(c, x)`: the angle (rad) the section is turned at part x: about u (strong axis) or about v (weak axis), as three.js turns.
pub fn turn_at(c: &PartCurve, x: f64) -> f64 {
    let k = if c.rise >= 0.0 { 1.0 } else { -1.0 };
    let th = angle_at(c, x) * k;
    if c.axis == "weak" { -th } else { th }
}
/// `stations(c, a, b)`: stations along the part (part x) close enough that the arc drawn through them is within ~0.5 mm of the
/// true arc.
pub fn stations(c: &PartCurve, a: f64, b: f64) -> Vec<f64> {
    let sweep = (angle_at(c, b) - angle_at(c, a)).abs();
    let n = max(2.0, min(96.0, (sweep / (2.0 * crate::js::acos(max(0.0, 1.0 - 0.5 / c.r)))).ceil()));
    let mut out = Vec::new();
    let mut i = 0.0;
    while i <= n {
        out.push(c.x0 + c.r * sin(angle_at(c, a) + (angle_at(c, b) - angle_at(c, a)) * i / n));
        i += 1.0;
    }
    out
}
/// `alongPart(part, x)`: a place x along a part, measured along its center line; past a rolled part's ends as far past them.
pub fn along_part(length: f64, curve: Option<&PartCurve>, x: f64) -> f64 {
    match curve {
        None => x,
        Some(_) if x <= 0.0 => x,
        Some(c) if x >= length => x - length + c.dev,
        Some(c) => arc_between(c, 0.0, x),
    }
}
/// What `rollData` gives: the shop's figures to roll a part.
#[derive(Clone, Debug, PartialEq)]
pub struct RollData {
    pub r: f64,
    pub chord: f64,
    pub rise: f64,
    pub dev: f64,
    pub axis: &'static str,
    pub side: f64,
}
/// `rollData(part)`: what the shop needs to roll it: radius, rise and chord of the part itself, rounded to the mm, and the side
/// the outside of the bend is on (+ toward +v, or +u about the weak axis).
pub fn roll_data(length: f64, curve: Option<&PartCurve>) -> Option<RollData> {
    let c = curve?;
    let (a, b) = (angle_at(c, 0.0), angle_at(c, length));
    let chord = 2.0 * c.r * sin((b - a) / 2.0);
    Some(RollData {
        r: round(c.r),
        chord: round(chord),
        rise: round(c.r * (1.0 - cos((b - a) / 2.0))),
        dev: round(c.dev),
        axis: c.axis,
        side: if c.rise < 0.0 { -1.0 } else { 1.0 },
    })
}
