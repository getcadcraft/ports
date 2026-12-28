//! viewport-types.js (MW.1529) — a placed view on a sheet: its viewport type (what is drawn round it) and its own
//! crop: the built-in types, `cleanType`, `typeOf`, `cleanCrop`, `cropBounds`, `dragCrop` and `uncrop`. No DOM
//! (the JavaScript 0.17.0 `app/viewport-types.js`).

use serde_json::Value as J;

use crate::js;
use crate::jsv::{get, jobj, jstr, num, sval};
use crate::plan_turn::{norm_deg, turn_pt, unturn_pt};

pub const MAX_TYPES: usize = 40;
pub const TYPE_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct VpType {
    pub name: String,
    pub key: &'static str,
    pub title: bool,
    pub line: bool,
    pub scale: bool,
    pub frame: bool,
}
/// `BUILTIN_TYPES`.
pub fn builtin_types() -> Vec<VpType> {
    let t = |name: &str, key, title, line, scale, frame| VpType { name: name.to_string(), key, title, line, scale, frame };
    vec![
        t("", "line", true, true, true, false),
        t("title-only", "only", true, false, false, false),
        t("no-title", "none", false, false, false, false),
        t("framed", "framed", true, true, true, true),
    ]
}
fn builtin(name: &str) -> Option<VpType> {
    let want = js::trim(name).to_lowercase();
    builtin_types().into_iter().find(|b| b.name.to_lowercase() == want)
}

/// `cleanType(t)` → `{ name, title, line, scale, frame }`, or None (no name, or a built-in's).
pub fn clean_type(t: Option<&J>) -> Option<J> {
    let name = js::slice16(js::trim(&sval(t.and_then(|x| get(x, "name")))), TYPE_NAME);
    if name.is_empty() || builtin(&name).is_some() {
        return None;
    }
    let flag = |k: &str, off: bool| -> bool {
        let v = t.and_then(|x| get(x, k));
        if off { v != Some(&J::Bool(false)) } else { v == Some(&J::Bool(true)) }
    };
    Some(jobj(vec![
        ("name", jstr(&name)),
        ("title", J::Bool(flag("title", true))),
        ("line", J::Bool(flag("line", true))),
        ("scale", J::Bool(flag("scale", true))),
        ("frame", J::Bool(flag("frame", false))),
    ]))
}
/// `typeOf(own, name)`: an unknown name draws as the default.
pub fn type_of(own: &[VpType], name: &str) -> VpType {
    let b = builtin_types();
    if name.is_empty() {
        return b[0].clone();
    }
    own.iter().find(|x| x.name == name).cloned().or_else(|| b.iter().find(|x| x.name == name).cloned()).unwrap_or_else(|| b[0].clone())
}

fn r1(v: f64) -> f64 {
    js::round(v * 10.0) / 10.0
}
/// `cleanCrop(c)`: [x0, y0, x1, y1] ordered (to 0.1), or None. Only real numbers count (a numeric string does not).
pub fn clean_crop(c: Option<&J>) -> Option<[f64; 4]> {
    let a = match c {
        Some(J::Array(a)) if a.len() == 4 => a,
        _ => return None,
    };
    let mut v = [0.0; 4];
    for (i, x) in a.iter().enumerate() {
        match x {
            J::Number(n) if n.as_f64().is_some_and(f64::is_finite) => v[i] = n.as_f64().unwrap_or(0.0),
            _ => return None,
        }
    }
    let out = [r1(js::min(v[0], v[2])), r1(js::min(v[1], v[3])), r1(js::max(v[0], v[2])), r1(js::max(v[1], v[3]))];
    if out[2] - out[0] >= 1.0 && out[3] - out[1] >= 1.0 { Some(out) } else { None }
}
/// A box { x0, y0, x1, y1 }.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bb {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `cropBounds(full, crop)`: the part of the view that is drawn.
pub fn crop_bounds(full: Option<Bb>, crop: Option<&J>) -> Option<Bb> {
    let c = clean_crop(crop)?;
    let f = full?;
    let (x0, y0, x1, y1) = (js::max(f.x0, c[0]), js::max(f.y0, c[1]), js::min(f.x1, c[2]), js::min(f.y1, c[3]));
    if x1 - x0 >= 1.0 && y1 - y0 >= 1.0 { Some(Bb { x0, y0, x1, y1 }) } else { None }
}
fn mid(b: &Bb) -> [f64; 2] {
    [(b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0]
}
/// The middle on the sheet of the part `to` of a view whose part `from` has its middle at `at`.
fn moved(at: [f64; 2], from: &Bb, to: &Bb, ratio: f64, turn: f64) -> [f64; 2] {
    let (a, b) = (mid(from), mid(to));
    let d = turn_pt([(b[0] - a[0]) / ratio, (b[1] - a[1]) / ratio], norm_deg(turn));
    [js::round((at[0] + d[0]) * 1000.0) / 1000.0, js::round((at[1] + d[1]) * 1000.0) / 1000.0]
}
/// The result of `dragCrop`: the new crop (None = the whole view) and the new middle.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub crop: Option<[f64; 4]>,
    pub at: [f64; 2],
}
/// `dragCrop({ bb, full, ratio, turn, at, handle, point, min })`.
pub fn drag_crop(bb: Bb, full: Bb, ratio: f64, turn: f64, at: [f64; 2], handle: &str, point: [f64; 2], min: f64) -> Drag {
    let local = unturn_pt([point[0] - at[0], point[1] - at[1]], norm_deg(turn));
    let m = mid(&bb);
    let p = [m[0] + local[0] * ratio, m[1] + local[1] * ratio];
    let least = min * ratio;
    let mut c = bb;
    let clamp = |v: f64, lo: f64, hi: f64| js::max(lo, js::min(hi, v));
    if handle.contains('w') {
        c.x0 = clamp(p[0], full.x0, js::max(full.x0, c.x1 - least));
    }
    if handle.contains('e') {
        c.x1 = clamp(p[0], js::min(full.x1, c.x0 + least), full.x1);
    }
    if handle.contains('s') {
        c.y0 = clamp(p[1], full.y0, js::max(full.y0, c.y1 - least));
    }
    if handle.contains('n') {
        c.y1 = clamp(p[1], js::min(full.y1, c.y0 + least), full.y1);
    }
    let whole =
        (c.x0 - full.x0).abs() < 1.0 && (c.y0 - full.y0).abs() < 1.0 && (c.x1 - full.x1).abs() < 1.0 && (c.y1 - full.y1).abs() < 1.0;
    let crop =
        if whole { None } else { clean_crop(Some(&J::Array([c.x0, c.y0, c.x1, c.y1].iter().map(|v| crate::jsv::jnum(*v)).collect()))) };
    Drag { crop, at: moved(at, &bb, &c, ratio, turn) }
}
/// `uncrop({ bb, full, ratio, turn, at })`: the new middle once the crop is taken off.
pub fn uncrop(bb: Bb, full: Bb, ratio: f64, turn: f64, at: [f64; 2]) -> [f64; 2] {
    moved(at, &bb, &full, ratio, turn)
}
#[allow(dead_code)]
fn _unused() -> f64 {
    num(None)
}
