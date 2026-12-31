//! outlines.js (0.14 MW.387, 0.17.0): Solid from outlines (two or three closed sketches on planes that are not parallel, each
//! extruded both ways along its plane normal, the extrusions intersected). This is the part that needs no mesh kernel: the sketches
//! a step depends on, how far each extrusion reaches, what is wrong with the picks, and reading the step from a file.
//! Labels, icons and defaults are UI tables (`OUTLINES_LABELS`, `OUTLINES_ICONS`, `OUTLINES_DEFAULTS`); `OUTLINES_BASE` is here.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec::{self as v, V3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const OUTLINE_MIN: usize = 2;
pub const OUTLINE_MAX: usize = 3;
pub const OUTLINE_OPS: [&str; 4] = ["add", "cut", "intersect", "new"];
/// `OUTLINES_BASE`: the base name of the step.
pub const OUTLINES_BASE: &str = "Outlines";

/// `outlinesDeps(f)`: the sketch ids a feature depends on.
pub fn outlines_deps(f: &Value) -> Vec<String> {
    if !jv::is_str(f.get("type"), "outlines") {
        return Vec::new();
    }
    match f.get("sketches").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
        None => Vec::new(),
    }
}

/// `usesOutlines(part)`: does the part have a Solid from outlines step?
pub fn uses_outlines(part: &Value) -> bool {
    part.get("features").and_then(Value::as_array).is_some_and(|a| a.iter().any(|f| jv::is_str(f.get("type"), "outlines")))
}

/// A sketch's plane frame `{ o, n }`.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V3,
    pub n: V3,
}

/// `outlineHalf(frames, pointsBySketch)`: how far each side of a sketch's plane the extrusion reaches, for planes given as frames and
/// points in world space. Planes square to each other: the farthest corner of any outline from the plane. A plane that is NOT square to
/// another: a point of the solid lies within 2 R of the centre of the corners (R = the farthest corner from it) measured along the
/// sketch's normal, and that grows to 2 R / sin(angle) when a plane meets the best of the others at an angle; the longer is used.
pub fn outline_half(frames: &[Frame], points_by_sketch: &[Vec<V3>]) -> Vec<f64> {
    let all: Vec<V3> = points_by_sketch.iter().flatten().copied().collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &all {
        for k in 0..3 {
            lo[k] = js::min(lo[k], p[k]);
            hi[k] = js::max(hi[k], p[k]);
        }
    }
    let c = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let mut r = 0.0;
    for p in &all {
        r = js::max(r, v::len(v::sub(*p, c)));
    }
    frames
        .iter()
        .enumerate()
        .map(|(i, fr)| {
            let mut m = 0.0;
            for p in &all {
                m = js::max(m, js::abs(v::dot(v::sub(*p, fr.o), fr.n)));
            }
            let mut best = 0.0; // the largest sine of the angle to another sketch's plane
            for (j, g) in frames.iter().enumerate() {
                if j != i {
                    best = js::max(best, v::len(v::cross(fr.n, g.n)));
                }
            }
            // some pair is not square
            let oblique = frames.iter().enumerate().any(|(j, g)| j != i && js::abs(v::dot(fr.n, g.n)) > 1e-6);
            if oblique && best > 1e-6 {
                m = js::max(m, 2.0 * r / best);
            }
            m * 1.01 + 1.0
        })
        .collect()
}

/// A sketch picked for the step.
#[derive(Clone, Debug)]
pub struct PickedSketch {
    pub id: String,
    pub name: String,
    pub frame: Frame,
    pub closed: bool,
}

/// `outlinesProblem(sketches)`: what is wrong with the picks, as `(key, vars)` (a language key under `outlines.err.*`), or None.
pub fn outlines_problem(sketches: &[PickedSketch]) -> Option<(&'static str, Vec<(&'static str, String)>)> {
    if sketches.len() < OUTLINE_MIN || sketches.len() > OUTLINE_MAX {
        return Some(("outlines.err.count", Vec::new()));
    }
    for s in sketches {
        if !s.closed {
            return Some(("outlines.err.open", vec![("sketch", s.name.clone())]));
        }
    }
    for (i, a) in sketches.iter().enumerate() {
        for b in sketches.iter().skip(i + 1) {
            if a.id == b.id {
                return Some(("outlines.err.same", vec![("sketch", a.name.clone())]));
            }
            if v::len(v::cross(a.frame.n, b.frame.n)) < 1e-6 {
                return Some(("outlines.err.parallel", vec![("a", a.name.clone()), ("b", b.name.clone())]));
            }
        }
    }
    None
}

/// What `readOutlines` asks of the part reader: the ids that exist and the type of each.
pub struct ReadCtx<'a> {
    pub ids: &'a HashSet<String>,
    pub types: &'a HashMap<String, String>,
}

/// `readOutlines(f, g, c)`: read the file's step `f` into the feature `g` (changed in place), or the error text.
pub fn read_outlines(f: &Value, g: &mut Value, c: &ReadCtx) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    let bad = || Err(t("outlines.file.bad", &[("name", F::S(name.clone()))]));
    let Some(sk) = f.get("sketches").and_then(Value::as_array).filter(|a| a.len() <= OUTLINE_MAX) else { return bad() };
    let all_sketches = sk.iter().all(|s| s.as_str().is_some_and(|s| c.ids.contains(s) && c.types.get(s).is_some_and(|t| t == "sketch")));
    if !all_sketches {
        return bad();
    }
    let op = f.get("op");
    if !op.and_then(Value::as_str).is_some_and(|o| OUTLINE_OPS.contains(&o)) {
        return bad();
    }
    jv::set(g, "sketches", Value::Array(sk.clone()));
    jv::set(g, "op", op.cloned().unwrap_or(Value::Null));
    Ok(())
}
