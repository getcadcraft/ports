//! `hatch.js` — hatch fills for closed shapes (WB.1). A hatch is a set of straight lines clipped to the outline (even-odd, so a
//! cut-out stays open), made once and drawn as plain strokes. Lines are anchored to the page origin (not to the shape), so
//! neighbouring shapes with the same hatch line up.
//!
//! `HATCHES`, `clean_hatch(v)` (a known hatch id), `clean_hatch_gap(v)`, `hatch_segments(rings, id, gap)` (the lines inside the
//! rings), `hatch_path(rings, id, gap)` (display-list path data, M/L pairs).

use crate::js::JsMath;
use serde_json::Value;
use std::cmp::Ordering;

pub const HATCHES: [&str; 7] = ["none", "diag", "back", "horiz", "vert", "cross", "xcross"];
pub const HATCH_MAX_LINES: f64 = 1500.0;

/// `ANGLES[id]`: the angles of a known hatch, in degrees (`none` has none, so it draws nothing).
fn angles(id: &str) -> Option<&'static [f64]> {
    match id {
        "diag" => Some(&[45.0]),
        "back" => Some(&[135.0]),
        "horiz" => Some(&[0.0]),
        "vert" => Some(&[90.0]),
        "cross" => Some(&[0.0, 90.0]),
        "xcross" => Some(&[45.0, 135.0]),
        _ => None,
    }
}

/// The names `Object.prototype` gives every JS object: `ANGLES[name]` is truthy for them, so `cleanHatch` lets them through.
const PROTO_NAMES: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

/// `cleanHatch(v)`: a known hatch id, or none (`'none'` and anything else).
///
/// JS quirk kept: `ANGLES[v]` is also truthy for the names every object inherits (`"toString"`, `"constructor"`, `"__proto__"`
/// …), so `cleanHatch` returns those too; `hatch_segments` draws nothing for them (the JS throws there).
pub fn clean_hatch(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    (angles(s).is_some() || PROTO_NAMES.contains(&s)).then(|| s.to_string())
}

/// `cleanHatchGap(v)`: the gap between lines, 1 to 200, or none when `v` is not a finite number (null and '' are not).
pub fn clean_hatch_gap(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    if v.is_null() || v.as_str() == Some("") {
        return None;
    }
    let x = crate::js::to_number(v);
    x.is_finite().then(|| crate::js::max(1.0, crate::js::min(200.0, x)))
}

type Seg = [f64; 4];

/// Lines at `deg` degrees, `gap` apart, clipped to the rings (each ring closed implicitly).
fn one_angle(rings: &[Vec<[f64; 2]>], deg: f64, gap: f64) -> Vec<Seg> {
    let a = (deg * std::f64::consts::PI) / 180.0;
    let (c, s) = (JsMath::jcos(a), JsMath::jsin(a));
    // into the hatch frame: u along the lines, v across them
    let r: Vec<Vec<[f64; 2]>> =
        rings.iter().filter(|r| r.len() > 2).map(|r| r.iter().map(|[x, y]| [x * c + y * s, -x * s + y * c]).collect()).collect();
    if r.is_empty() {
        return Vec::new();
    }
    let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in &r {
        for p in ring {
            if p[1] < v0 {
                v0 = p[1];
            }
            if p[1] > v1 {
                v1 = p[1];
            }
        }
    }
    let mut g = gap;
    if (v1 - v0) / g > HATCH_MAX_LINES {
        g = (v1 - v0) / HATCH_MAX_LINES; // never thousands of strokes for a huge shape
    }
    let mut out: Vec<Seg> = Vec::new();
    if !(v1 - v0).is_finite() || !(g > 0.0) {
        return out;
    }
    // a hair of offset keeps a scan line off a vertex exactly (the half-open rule below handles the rest)
    let mut k = (v0 / g).ceil();
    let mut guard = 0u32;
    while k * g <= v1 && guard < 4000 {
        guard = guard.saturating_add(1);
        let v = k * g + 1e-7;
        let mut xs: Vec<f64> = Vec::new();
        for ring in &r {
            for (i, p) in ring.iter().enumerate() {
                let q = ring.get((i + 1) % ring.len()).copied().unwrap_or(*p);
                if (p[1] <= v && q[1] > v) || (q[1] <= v && p[1] > v) {
                    xs.push(p[0] + ((v - p[1]) / (q[1] - p[1])) * (q[0] - p[0]));
                }
            }
        }
        xs.sort_by(|m, n| (m - n).partial_cmp(&0.0).unwrap_or(Ordering::Equal));
        let mut i = 0usize;
        while i + 1 < xs.len() {
            let (u0, u1) = (xs.get(i).copied().unwrap_or(0.0), xs.get(i + 1).copied().unwrap_or(0.0));
            i += 2;
            if u1 - u0 < 1e-6 {
                continue;
            }
            out.push([u0 * c - v * s, u0 * s + v * c, u1 * c - v * s, u1 * s + v * c]);
        }
        k += 1.0;
    }
    out
}

/// `hatchSegments(rings, id, gap = 6)`: `[[x0, y0, x1, y1], …]` inside the rings. A gap that is 0 or not a number is 6; the
/// smallest is 1.
pub fn hatch_segments(rings: &[Vec<[f64; 2]>], id: &str, gap: f64) -> Vec<[f64; 4]> {
    let Some(angles) = angles(id) else { return Vec::new() };
    if rings.is_empty() {
        return Vec::new();
    }
    let g = crate::js::max(1.0, if gap == 0.0 || gap.is_nan() { 6.0 } else { gap });
    angles.iter().flat_map(|deg| one_angle(rings, *deg, g)).collect()
}

/// `hatchPath(rings, id, gap = 6)`: display-list path data, `('M', x0, y0)` then `('L', x1, y1)` for each line.
pub fn hatch_path(rings: &[Vec<[f64; 2]>], id: &str, gap: f64) -> Vec<(char, f64, f64)> {
    let mut d = Vec::new();
    for [x0, y0, x1, y1] in hatch_segments(rings, id, gap) {
        d.push(('M', x0, y0));
        d.push(('L', x1, y1));
    }
    d
}
