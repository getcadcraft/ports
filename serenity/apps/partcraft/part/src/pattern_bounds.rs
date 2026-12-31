//! pattern-bounds.js (0.16 MW.1242, MW.1306): copies kept inside a sketched outline, and a size step from copy to copy (DOM-free).
//! `lpattern` / `cpattern` gain `bounds { sketch, margin }`, `sizeStep` (percent, -50 .. 100), `sizeStep2` (a second direction),
//! `angleStep` (circular). On features (JSON objects).

use crate::js;
use crate::jv;
use crate::pattern_extent::{Bx, Say, SayVar, box_center, cell_of, layer_cell, rings_of};
use crate::sketch::{inside_loops, profile};
use crate::vec::{M4, V3, apply_mat, cross, dot, mat_mul, mul, norm, sub};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

/// `STEP_MIN`.
pub const STEP_MIN: f64 = -50.0;
/// `STEP_MAX`.
pub const STEP_MAX: f64 = 100.0;
/// `MARGIN_MAX`.
pub const MARGIN_MAX: f64 = 1000.0;
/// `SIZE_MIN`: the smallest copy, as a part of the original.
pub const SIZE_MIN: f64 = 0.01;
/// `SIZE_MAX`: the largest copy, times the original.
pub const SIZE_MAX: f64 = 100.0;

fn is_type(f: &Value, t: &str) -> bool {
    jv::is_str(f.get("type"), t)
}
/// `isPattern(f)`.
pub fn is_pattern(f: &Value) -> bool {
    is_type(f, "lpattern") || is_type(f, "cpattern")
}
fn is_second(f: &Value) -> bool {
    is_type(f, "lpattern") && jv::int(f.get("count2")).is_some_and(|c| c > 1.0)
}
fn step(f: &Value, key: &str) -> f64 {
    match f.get(key).and_then(Value::as_f64) {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 0.0,
    }
}
/// `sizeStepsOf(f)`: the size steps that act, `[first, second]`.
pub fn size_steps_of(f: &Value) -> [f64; 2] {
    [if is_pattern(f) { step(f, "sizeStep") } else { 0.0 }, if is_second(f) { step(f, "sizeStep2") } else { 0.0 }]
}
/// `hasSizeStep(f)`.
pub fn has_size_step(f: &Value) -> bool {
    size_steps_of(f).iter().any(|s| *s != 0.0)
}
/// `usesPatternBounds(part)`.
pub fn uses_pattern_bounds(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| {
        is_pattern(f)
            && (jv::truthy(f.get("bounds")) || ["sizeStep", "sizeStep2", "spacingStep", "spacingStep2"].iter().any(|k| f.get(*k).is_some()))
    })
}
/// `usesAngleOrBodyStep(part)`.
pub fn uses_angle_or_body_step(part: &Value) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| is_pattern(f) && (f.get("angleStep").is_some() || (!jv::arr(f.get("bodies")).is_empty() && f.get("sizeStep").is_some())))
}

/// `readPatternBounds(f, g, ids)`: part.js `readPart`: damaged values are refused in words.
pub fn read_pattern_bounds(f: &Value, g: &mut Value, ids: &HashSet<String>) -> Result<(), Say> {
    let name = || match g.get("name") {
        Some(Value::String(s)) => s.clone(),
        Some(v) => jv::stringify(v),
        None => "undefined".to_string(),
    };
    let fail = |n: String| Say { key: "pattern.bounds.err.file", vars: vec![("name", SayVar::S(n))] };
    let num = |v: Option<&Value>, lo: f64, hi: f64| v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= lo && x <= hi);
    let mut set: Vec<(&str, Value)> = Vec::new();
    if let Some(b) = f.get("bounds").filter(|b| !b.is_null()) {
        let sk = b.get("sketch").and_then(Value::as_str);
        if !(b.is_object() && sk.is_some_and(|s| ids.contains(s))) || !(b.get("margin").is_none() || num(b.get("margin"), 0.0, MARGIN_MAX))
        {
            return Err(fail(name()));
        }
        let margin = match b.get("margin").and_then(Value::as_f64) {
            Some(m) if m != 0.0 => m,
            _ => 0.0,
        };
        set.push(("bounds", serde_json::json!({"sketch": sk.unwrap_or(""), "margin": jv::num(margin)})));
    }
    let keys: &[&str] =
        if is_type(g, "lpattern") { &["spacingStep", "spacingStep2", "sizeStep", "sizeStep2"] } else { &["sizeStep", "angleStep"] };
    for k in keys {
        let Some(v) = f.get(*k) else { continue };
        if !num(Some(v), STEP_MIN, STEP_MAX) {
            return Err(fail(name()));
        }
        if v.as_f64() != Some(0.0) && (!k.ends_with('2') || is_second(g)) {
            set.push((k, v.clone()));
        }
    }
    for (k, v) in set {
        jv::set(g, k, v);
    }
    Ok(())
}

/// `outlineOf(sk)`: the closed outlines of a sketch as loops in its own plane.
pub fn outline_of(sk: &Value) -> Result<Vec<Vec<[f64; 2]>>, String> {
    match profile(sk, 128.0) {
        Err(e) => Err(e.error),
        Ok(pr) if pr.loops.is_empty() => Err("pattern.bounds.err.no_outline".to_string()),
        Ok(pr) => Ok(pr.loops),
    }
}

/// `edgeDistance(loops, p)`: the distance from a point to the nearest side of any loop.
pub fn edge_distance(loops: &[Vec<[f64; 2]>], p: [f64; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for lp in loops {
        let n = lp.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            let (a, b) = (lp[j], lp[i]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx * dx + dy * dy;
            let u = if l > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l)) } else { 0.0 };
            best = js::min(best, js::hypot2(p[0] - a[0] - u * dx, p[1] - a[1] - u * dy));
            j = i;
        }
    }
    best
}

/// `insideList(places, loops, margin)`: the copy numbers to leave out. `places[k]` is the middle of copy k in the sketch plane (k = 0, the
/// original, is never listed). A middle on the outline counts as inside with margin 0.
pub fn inside_list(places: &[[f64; 2]], loops: &[Vec<[f64; 2]>], margin: f64) -> Vec<i64> {
    let mut out = Vec::new();
    for (k, p) in places.iter().enumerate().skip(1) {
        let d = edge_distance(loops, *p);
        let tol = 1e-7;
        let inside = if d <= tol { margin <= tol } else { inside_loops(loops, *p) && d >= margin - tol };
        if !inside {
            out.push(k as i64);
        }
    }
    out
}

/// `seedMiddle(boxes)`.
pub fn seed_middle(boxes: &[Bx]) -> V3 {
    box_center(boxes)
}
/// `onPlane(frame, p)`: a world point as `[x, y]` in a sketch frame (dropped along its normal).
pub fn on_plane(o: V3, x: V3, y: V3, p: V3) -> [f64; 2] {
    let d = sub(p, o);
    [dot(d, x), dot(d, y)]
}

/// `sizeFactor(f, k, ring)`: how much copy `k` is scaled. `ring` (circular pattern with rings): the copies of each ring.
pub fn size_factor(f: &Value, k: f64, ring: Option<&[f64]>) -> f64 {
    let [a, b] = size_steps_of(f);
    if a == 0.0 && b == 0.0 {
        return 1.0;
    }
    let (mut i, mut j) = (0.0, 0.0);
    if is_type(f, "lpattern") {
        (i, j) = cell_of(f, layer_cell(f, k).0);
    } else if let (Some(ring), true) = (ring, rings_of(f) > 1.0) {
        let per: f64 = ring.iter().sum();
        i = k % per;
        for c in ring {
            if i < *c {
                break;
            }
            i -= c;
        }
    } else {
        i = layer_cell(f, k).0;
    }
    js::pow(1.0 + a / 100.0, i.abs()) * js::pow(1.0 + b / 100.0, j.abs())
}

/// One end of [`size_range`]: the copy number and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KS {
    /// Copy number.
    pub k: f64,
    /// Scale.
    pub s: f64,
}
/// `sizeRange(f, total, ring)`: the smallest and largest copy over places 0 .. total - 1.
pub fn size_range(f: &Value, total: f64, ring: Option<&[f64]>) -> (KS, KS) {
    let (mut min, mut max) = (KS { k: 0.0, s: 1.0 }, KS { k: 0.0, s: 1.0 });
    let mut k = 1.0;
    while k < total {
        let s = size_factor(f, k, ring);
        if s < min.s - 1e-12 {
            min = KS { k, s };
        }
        if s > max.s + 1e-12 {
            max = KS { k, s };
        }
        k += 1.0;
    }
    (min, max)
}

/// `scaleAbout(c, s)`: column-major: scale by `s` about the point `c`.
pub fn scale_about(c: V3, s: f64) -> M4 {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, c[0] * (1.0 - s), c[1] * (1.0 - s), c[2] * (1.0 - s), 1.0]
}

/// A sketch's frame as the kernels hold it.
#[derive(Debug, Clone, Copy)]
pub struct SketchFrame {
    /// Origin.
    pub o: V3,
    /// X axis.
    pub x: V3,
    /// Y axis.
    pub y: V3,
}

/// What a kernel hands [`pattern_plan`] (`h`).
pub struct Hold<'a> {
    /// The part (`features`).
    pub part: &'a Value,
    /// Sketch frames by sketch id.
    pub frames: &'a HashMap<String, SketchFrame>,
    /// Places in all.
    pub total: f64,
    /// `at(k)`: the 4x4 of place k.
    pub at: &'a dyn Fn(f64) -> M4,
    /// The original's boxes.
    pub boxes: &'a dyn Fn() -> Vec<Bx>,
    /// The copies of each ring.
    pub ring: Option<&'a [f64]>,
}

/// What [`pattern_plan`] answers: the pattern with the copies outside the outline left out (`outside`), `at` with the size step applied,
/// `scaleOf`, and `info`.
pub struct Plan<'a> {
    /// The copies a boundary leaves out (the JS puts this Set on the feature copy).
    pub outside: Option<BTreeSet<i64>>,
    /// `at(k)`.
    pub at: Box<dyn Fn(f64) -> M4 + 'a>,
    /// `scaleOf(k)`.
    pub scale_of: Box<dyn Fn(f64) -> f64 + 'a>,
    /// `info`: `{ bounds: { inside, copies }, sizes: { min, max } }` as present.
    pub info: Value,
    /// A warning (a key).
    pub warning: Option<Say>,
}

fn s(key: &'static str) -> Say {
    Say { key, vars: Vec::new() }
}
/// `patternPlan(f, h)`: what every kernel calls before it places the copies of a linear or circular pattern.
pub fn pattern_plan<'a>(f: &'a Value, h: &Hold<'a>) -> Result<Plan<'a>, Say> {
    let at0 = h.at;
    let mut out = Plan { outside: None, at: Box::new(at0), scale_of: Box::new(|_| 1.0), info: Value::Object(Map::new()), warning: None };
    if !jv::truthy(f.get("bounds")) && !has_size_step(f) {
        return Ok(out);
    }
    let mid = seed_middle(&(h.boxes)());
    if has_size_step(f) {
        let (mn, mx) = size_range(f, h.total, h.ring);
        if mn.s < SIZE_MIN {
            return Err(Say { key: "pattern.bounds.err.small", vars: vec![("n", SayVar::N(mn.k))] });
        }
        if mx.s > SIZE_MAX {
            return Err(Say { key: "pattern.bounds.err.large", vars: vec![("n", SayVar::N(mx.k))] });
        }
        jv::set(
            &mut out.info,
            "sizes",
            serde_json::json!({"min": {"k": jv::num(mn.k), "s": jv::num(mn.s)}, "max": {"k": jv::num(mx.k), "s": jv::num(mx.s)}}),
        );
        // the point that stays put: the original's middle, on the plane of its first sketch
        let mut c = mid;
        if jv::arr(f.get("bodies")).is_empty() {
            for id in jv::arr(f.get("seeds")) {
                let feat = jv::arr(h.part.get("features")).iter().find(|x| jv::strict_eq(x.get("id"), Some(id)));
                let fr = feat.and_then(|x| x.get("sketch")).and_then(Value::as_str).and_then(|k| h.frames.get(k));
                if let Some(fr) = fr {
                    let n = norm(cross(fr.x, fr.y));
                    let d = dot(sub(mid, fr.o), n);
                    c = sub(mid, mul(n, d));
                    break;
                }
            }
        }
        let ring = h.ring;
        let scale_of = move |k: f64| size_factor(f, k, ring);
        out.scale_of = Box::new(scale_of);
        out.at = Box::new(move |k| {
            let sc = scale_of(k);
            if sc == 1.0 { at0(k) } else { mat_mul(&at0(k), &scale_about(c, sc)) }
        });
    }
    if jv::truthy(f.get("bounds")) {
        let feats = jv::arr(h.part.get("features"));
        let at = feats.iter().position(|x| jv::strict_eq(x.get("id"), f.get("id")));
        let sk_id = f.get("bounds").and_then(|b| b.get("sketch"));
        let i = feats.iter().position(|x| jv::strict_eq(x.get("id"), sk_id));
        let sk = i.and_then(|i| feats.get(i));
        let frame = sk_id.and_then(Value::as_str).and_then(|k| h.frames.get(k));
        let (Some(sk), Some(frame)) = (sk, frame) else { return Err(s("pattern.bounds.err.sketch")) };
        if !jv::is_str(sk.get("type"), "sketch") || at.is_some_and(|a| i.is_some_and(|i| i > a)) {
            return Err(s("pattern.bounds.err.sketch"));
        }
        let loops = match outline_of(sk.get("sketch").unwrap_or(&Value::Null)) {
            Ok(l) => l,
            Err(why) => {
                let name = sk.get("name").and_then(Value::as_str).unwrap_or("undefined").to_string();
                return Err(Say { key: "pattern.bounds.err.outline", vars: vec![("name", SayVar::S(name)), ("why", SayVar::S(why))] });
            }
        };
        let mut places: Vec<[f64; 2]> = Vec::new();
        let mut k = 0.0;
        while k < h.total {
            places.push(on_plane(frame.o, frame.x, frame.y, if k != 0.0 { apply_mat(&(h.at)(k), mid) } else { mid }));
            k += 1.0;
        }
        let margin =
            f.get("bounds").and_then(|b| b.get("margin")).and_then(Value::as_f64).filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(0.0);
        let outside: BTreeSet<i64> = inside_list(&places, &loops, margin).into_iter().collect();
        let inside = h.total - 1.0 - outside.len() as f64;
        jv::set(&mut out.info, "bounds", serde_json::json!({"inside": jv::num(inside), "copies": jv::num(h.total - 1.0)}));
        if inside == 0.0 && h.total > 1.0 {
            out.warning = Some(s("pattern.bounds.warn.none"));
        }
        out.outside = Some(outside);
    }
    Ok(out)
}
