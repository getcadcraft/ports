//! pattern-moved.js (0.16 MW.1263): move single copies of a pattern (DOM-free). `lpattern` / `cpattern` / `pointpattern` /
//! `pathpattern` gain `moved { "<copy number>": [along, across, up] }` (mm), measured in the pattern's own directions at that copy.
//! The copy numbers are those of the skip list (pattern-skip.js).

use crate::pattern_extent::{Bx, Say, SayVar, square_axis};
use crate::vec::{M4, V3, add, apply_mat, cross, dot, len, mul, norm, sub};
use crate::{js, jv};
use serde_json::{Map, Value};

/// `MOVE_MAX`.
pub const MOVE_MAX: f64 = 1e6;
/// `NUMBER_MAX`.
pub const NUMBER_MAX: f64 = 100_000.0;
const PATTERNS: [&str; 4] = ["lpattern", "cpattern", "pointpattern", "pathpattern"];

fn can_move(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str).is_some_and(|t| PATTERNS.contains(&t))
}
/// `hasMoved(f)`: `!!f.moved && Object.keys(f.moved).length > 0`.
pub fn has_moved(f: &Value) -> bool {
    match f.get("moved") {
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::String(s)) => !s.is_empty(),
        _ => false,
    }
}
/// `usesPatternMoved(part)`.
pub fn uses_pattern_moved(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| can_move(f) && has_moved(f))
}

/// `goodOffset(v)`: three finite numbers, none beyond `MOVE_MAX`.
pub fn good_offset(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|x| x.as_f64().is_some_and(|n| n.is_finite() && n.abs() <= MOVE_MAX)))
}
/// `goodNumber(n)`: a whole copy number 1 .. 100000.
pub fn good_number(n: f64) -> bool {
    js::is_integer(n) && n >= 1.0 && n <= NUMBER_MAX
}

/// `cleanMoved(raw)`: the map as the file keeps it (numbers in order; a copy with no offset is left out), or `None` when there is nothing.
pub fn clean_moved(raw: Option<&Value>) -> Option<Value> {
    let Some(Value::Object(o)) = raw else { return None };
    let mut ns: Vec<f64> = o.keys().map(|k| js::str_num(k)).filter(|n| good_number(*n)).collect();
    ns.sort_by(f64::total_cmp);
    let mut out = Map::new();
    for n in ns {
        let key = js::num_str(n);
        if let Some(v) = o.get(&key) {
            if good_offset(v) && v.as_array().is_some_and(|a| a.iter().any(|x| x.as_f64() != Some(0.0))) {
                out.insert(key, v.clone());
            }
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `readMoved(f, g)`: part.js `readPart`: a damaged entry is refused in words, not dropped.
pub fn read_moved(f: &Value, g: &mut Value) -> Result<(), Say> {
    let Some(m) = f.get("moved") else { return Ok(()) };
    let ok = match m {
        Value::Object(o) => o.iter().all(|(k, v)| good_number(js::str_num(k)) && good_offset(v)),
        _ => false,
    };
    if !ok {
        let name = match g.get("name") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => jv::stringify(v),
            None => "undefined".to_string(),
        };
        return Err(Say { key: "patternmove.err.file", vars: vec![("name", SayVar::S(name))] });
    }
    if let Some(c) = clean_moved(Some(m)) {
        jv::set(g, "moved", c);
    }
    Ok(())
}

/// A frame `{ along, across, up }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame3 {
    /// The direction the copies run.
    pub along: V3,
    /// Across it.
    pub across: V3,
    /// Up.
    pub up: V3,
}

/// `signed(v)`: the world axis `up` is flipped on; `None` when `v` is zero or not a number.
fn signed(v: V3) -> Option<usize> {
    let s = v[0].abs() + v[1].abs() + v[2].abs();
    if s == 0.0 || s.is_nan() {
        return None;
    }
    Some([2usize, 1, 0].into_iter().fold(2, |s, k| if v[k].abs() > v[s].abs() + 1e-9 { k } else { s }))
}

/// `straightFrame(dir, dir2)`: from the direction of travel and, when the pattern has one, a second direction.
pub fn straight_frame(dir: V3, dir2: Option<V3>) -> Frame3 {
    let along = norm(dir);
    let mut up = dir2.map(|d| cross(along, norm(d)));
    if let Some(u) = up.filter(|u| len(*u) > 1e-6) {
        let mut u = norm(u);
        if signed(u).is_some_and(|k| u[k] < 0.0) {
            u = mul(u, -1.0);
        }
        up = Some(u);
    } else {
        let a = match square_axis(along) {
            'x' => [1.0, 0.0, 0.0],
            'y' => [0.0, 1.0, 0.0],
            _ => [0.0, 0.0, 1.0],
        };
        let q = dot(a, along);
        up = Some(norm(sub(a, mul(along, q))));
    }
    let up = up.unwrap_or([0.0, 0.0, 1.0]);
    Frame3 { along, across: cross(up, along), up }
}

/// `linearFrames(pl, dir2)`: a linear pattern (`spacing` and `dir` as `patternPlaces` gives them); every copy has the same frame.
pub fn linear_frames(spacing: f64, dir: V3, dir2: Option<V3>) -> impl Fn(f64) -> Frame3 {
    let fr = straight_frame(if spacing < 0.0 { mul(dir, -1.0) } else { dir }, dir2);
    move |_| fr
}

/// `circleFrames(o, d, at, boxes, reverse)`: a circular pattern about the axis `(o, d)`; `at(k)` the copy's matrix, `boxes()` the
/// original's, `reverse` the pattern's direction.
pub fn circle_frames<'a>(
    o: V3,
    d: V3,
    at: &'a dyn Fn(f64) -> M4,
    boxes: &'a dyn Fn() -> Vec<Bx>,
    reverse: bool,
) -> impl FnMut(f64) -> Frame3 + 'a {
    let up = norm(d);
    let mut reference: Option<V3> = None;
    move |k| {
        let r = *reference.get_or_insert_with(|| {
            let bs = boxes();
            [0, 1, 2].map(|c| (js::min_of(bs.iter().map(|b| b.min[c])) + js::max_of(bs.iter().map(|b| b.max[c]))) / 2.0)
        });
        let m = at(k);
        let rel = sub(apply_mat(&m, r), o);
        let mut out = sub(rel, mul(up, dot(rel, up)));
        if len(out) < 1e-6 {
            let u = straight_frame(up, None).up;
            out = sub(apply_mat(&m, add(o, u)), apply_mat(&m, o));
        }
        let across = norm(out);
        Frame3 { along: mul(cross(up, across), if reverse { -1.0 } else { 1.0 }), across, up }
    }
}

/// `sketchFrames(frame)`: a Point pattern: the sketch's frame (`x`, `y`, `n`).
pub fn sketch_frames(x: V3, y: V3, n: V3) -> impl Fn(f64) -> Frame3 {
    let fr = Frame3 { along: norm(x), across: norm(y), up: norm(n) };
    move |_| fr
}

/// `movedAt(f, at, frameAt)`: `at(k)` with the copy's offset added; a pattern without moved copies gets `at` back unchanged.
pub fn moved_at<'a>(f: &'a Value, at: &'a dyn Fn(f64) -> M4, frame_at: &'a dyn Fn(f64) -> Frame3) -> Box<dyn Fn(f64) -> M4 + 'a> {
    if !has_moved(f) {
        return Box::new(at);
    }
    Box::new(move |k| {
        let m4 = at(k);
        let off = match f.get("moved") {
            Some(Value::Object(o)) => o.get(&js::num_str(k)),
            // a damaged file's list: `f.moved[k]` indexes it
            Some(Value::Array(a)) if js::is_integer(k) && k >= 0.0 => a.get(k as usize),
            _ => None,
        };
        let Some(m) = off.and_then(Value::as_array) else { return m4 };
        let fr = frame_at(k);
        let mut out = m4;
        let g = |i: usize| m.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
        for c in 0..3 {
            out[12 + c] += fr.along[c] * g(0) + fr.across[c] * g(1) + fr.up[c] * g(2);
        }
        out
    })
}
