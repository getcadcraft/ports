//! saddle.js — a round tube's end cut to sit on another round tube (a saddle cut, a "fish mouth"). No DOM. Millimeters, degrees.
//!
//! The cut is kept on the member with numbers of its own, so it does not depend on the other tube staying in the model:
//!   `{ kind: 'saddle', end, d, angle, turn, offset, shift, gap }`
//!     d       the outside diameter of the tube it sits on
//!     angle   between this member's axis, looking into it from the end, and the other tube's as `turn` points it: 20 to 160
//!     turn    which way the other tube runs, about this member's axis: 0 along the section's u, 90 along its v
//!     offset  how far the other tube's axis passes from this member's axis (0: they cross)
//!     shift   where the axes cross, along the member from its end point, over 0 into the member
//!     gap     left between the cut and the other tube's wall, for the weld
//! In a member's own coordinates (x along it, u and v across, from the section's middle) the other tube is a cylinder of radius
//! R = d/2 + gap about a line through P along A; the cut end is where each line of the tube's wall meets that cylinder.

use crate::js::{acos, atan2, cos, hypot_n, max, min, round, sin, to_number};
use serde_json::Value;

pub const SADDLE_MIN_ANGLE: f64 = 20.0;
const R2D: f64 = 180.0 / std::f64::consts::PI;
const D2R: f64 = std::f64::consts::PI / 180.0;
type V3 = [f64; 3];

/// `{ kind: 'saddle', end, d, angle, turn, offset, shift, gap }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Saddle {
    pub end: String,
    pub d: f64,
    pub angle: f64,
    pub turn: f64,
    pub offset: f64,
    pub shift: f64,
    pub gap: f64,
}
fn num(v: Option<&Value>, d: f64) -> f64 {
    let n = v.map_or(f64::NAN, to_number);
    if n.is_finite() { n } else { d }
}
fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0 + 0.0
}
/// `cleanSaddle(c)`: the cut with every number checked, or None.
pub fn clean_saddle(c: &Value) -> Option<Saddle> {
    let o = c.as_object()?;
    if o.get("kind").and_then(Value::as_str) != Some("saddle") {
        return None;
    }
    let end = o.get("end").and_then(Value::as_str).filter(|e| *e == "start" || *e == "end")?;
    clean_saddle_nums(
        end,
        num(o.get("d"), 0.0),
        num(o.get("angle"), 90.0),
        num(o.get("turn"), 0.0),
        num(o.get("offset"), 0.0),
        num(o.get("shift"), 0.0),
        num(o.get("gap"), 0.0),
    )
}
/// `cleanSaddle` of numbers already read.
pub fn clean_saddle_nums(end: &str, d: f64, angle: f64, turn: f64, offset: f64, shift: f64, gap: f64) -> Option<Saddle> {
    let turn = ((turn % 180.0) + 180.0) % 180.0;
    if !(d >= 10.0 && d <= 5000.0)
        || !(angle >= SADDLE_MIN_ANGLE && angle <= 180.0 - SADDLE_MIN_ANGLE)
        || offset.abs() > 2500.0
        || shift.abs() > 5000.0
        || !(gap >= 0.0 && gap <= 50.0)
    {
        return None;
    }
    Some(Saddle { end: end.to_string(), d: r3(d), angle: r3(angle), turn: r3(turn), offset: r3(offset), shift: r3(shift), gap: r3(gap) })
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V3) -> V3 {
    let l = hypot_n(&a);
    [a[0] / l, a[1] / l, a[2] / l]
}
/// What `saddleFace` returns: `{ R, A, P, s }`.
#[derive(Clone, Copy, Debug)]
pub struct SaddleFace {
    pub r: f64,
    pub a: V3,
    pub p: V3,
    pub s: f64,
}
/// `saddleFace(cut, xE)`: xE is the end point's x; s is 1 at the start, −1 at the end (into the member).
pub fn saddle_face(cut: &Saddle, x_e: f64) -> SaddleFace {
    let s = if cut.end == "start" { 1.0 } else { -1.0 };
    let (th, tu) = (cut.angle * D2R, cut.turn * D2R);
    let a = [s * cos(th), sin(th) * cos(tu), sin(th) * sin(tu)];
    let n = unit(cross(a, [s, 0.0, 0.0]));
    SaddleFace { r: cut.d / 2.0 + cut.gap, a, p: [x_e + s * cut.shift + cut.offset * n[0], cut.offset * n[1], cut.offset * n[2]], s }
}
/// `saddleX(S, u, v)`: x of the cut at the section point (u, v): the outer wall, the inner wall, any point between.
pub fn saddle_x(sd: &SaddleFace, u: f64, v: f64) -> f64 {
    let SaddleFace { a, p, r, s } = *sd;
    let w = [-p[0], u - p[1], v - p[2]];
    let wa = dot(w, a);
    let aa = 1.0 - a[0] * a[0];
    let b = w[0] - wa * a[0];
    let c = dot(w, w) - wa * wa - r * r;
    let disc = b * b - aa * c;
    // the wall's line misses the other tube (this tube is the wider one there): it stops where it passes nearest
    (-b + if disc > 0.0 { s * disc.sqrt() } else { 0.0 }) / aa
}
/// `saddleMisses(S, u, v)`: true where the wall's line at (u, v) passes beside the other tube instead of meeting it.
pub fn saddle_misses(sd: &SaddleFace, u: f64, v: f64) -> bool {
    let SaddleFace { a, p, r, .. } = *sd;
    let w = [-p[0], u - p[1], v - p[2]];
    let wa = dot(w, a);
    let aa = 1.0 - a[0] * a[0];
    let b = w[0] - wa * a[0];
    b * b - aa * (dot(w, w) - wa * wa - r * r) < -aa * 2.0 * r * 0.02 // by 0.02 mm: the sizes of a cut are kept to 0.001
}
/// Member a for `saddleFit`: its end point E, its axes x, u, v and s (1 at the start, −1 at the end).
#[derive(Clone, Copy, Debug)]
pub struct FitA {
    pub e: V3,
    pub x: V3,
    pub u: V3,
    pub v: V3,
    pub s: f64,
}
/// Tube b for `saddleFit`: a point on its axis, its direction, its diameter.
#[derive(Clone, Copy, Debug)]
pub struct FitB {
    pub o: V3,
    pub x: V3,
    pub d: f64,
}
/// `saddleFit(a, b)`: the cut that fits member a's end on member b; None when the two are nearly parallel.
pub fn saddle_fit(a: &FitA, b: &FitB) -> Option<Saddle> {
    let loc = |w: V3| [dot(w, a.x), dot(w, a.u), dot(w, a.v)];
    let xin = [a.s, 0.0, 0.0];
    let mut av = loc(b.x);
    // the other tube's direction has no sense: take the one whose part across this member points to turn 0 up to 180
    if av[2] < -1e-5 || (av[2].abs() <= 1e-5 && av[1] < 0.0) {
        av = [-av[0], -av[1], -av[2]];
    }
    let cs = max(-1.0, min(1.0, dot(av, xin)));
    let angle = acos(cs) * R2D;
    if angle < SADDLE_MIN_ANGLE - 1e-6 || angle > 180.0 - SADDLE_MIN_ANGLE + 1e-6 {
        return None;
    }
    let n = unit(cross(av, xin));
    let q = loc([b.o[0] - a.e[0], b.o[1] - a.e[1], b.o[2] - a.e[2]]);
    let offset = dot(q, n);
    let q1 = [q[0] - offset * n[0], q[1] - offset * n[1], q[2] - offset * n[2]];
    let m = [xin[0] - cs * av[0], xin[1] - cs * av[1], xin[2] - cs * av[2]];
    let turn = atan2(av[2], av[1]) * R2D;
    clean_saddle_nums(
        if a.s > 0.0 { "start" } else { "end" },
        b.d,
        angle,
        if turn >= 180.0 { 0.0 } else { max(0.0, turn) },
        offset,
        dot(q1, m) / (1.0 - cs * cs),
        0.0,
    )
}
/// One row of the template `unroll` gives.
#[derive(Clone, Copy, Debug)]
pub struct UnrollRow {
    pub deg: f64,
    pub arc: f64,
    pub back: f64,
}
/// `unroll(part, end, n)`: the template: n + 1 rows round the outside of the tube, from the top (+v) by the near side of the
/// elevation (−u): arc along the circumference, back from the part's end to the cut. `depth` is the tube's profile depth, `length`
/// the part's, `saddle` the end's saddle face (None: no saddle cut, no rows). The JS default for `n` is 24.
pub fn unroll(depth: f64, length: f64, end: &str, saddle: Option<&SaddleFace>, n: usize) -> Vec<UnrollRow> {
    let Some(sd) = saddle else { return vec![] };
    let r = depth / 2.0;
    (0..=n)
        .map(|i| {
            let f = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
            let x = saddle_x(sd, -r * sin(f), r * cos(f));
            UnrollRow { deg: 360.0 * (i as f64) / (n as f64), arc: r * f, back: max(0.0, if end == "start" { x } else { length - x }) }
        })
        .collect()
}
