//! sketch-grid.js (0.17.0): a grid on the sketch plane, spaced in the part's unit, with snap (0.15 MW.620). Everything stays
//! millimetres; only the spacing is chosen from the part unit's own whole steps. `units` is `part.sizeUnits` or None:
//! `{ unit: 'mm'|'cm'|'m'|'in'|'ft'|'ftin'|'own', style?, mm?, mark? }`.
//!
//! `draw(ctx, ...)` paints on a canvas and is the UI's; `lines`, `step_for` and `draw_step` are what it asks.

use crate::{js, jv};
use serde_json::Value;

const INCH: f64 = 25.4;
pub const MIN_PX: f64 = 9.0;
/// `GRID_MM`: the least and the most a grid of one's own may step.
pub const GRID_MM: [f64; 2] = [0.001, 100_000.0];
fn clean(x: f64) -> f64 {
    js::prec_num(x, 12) + 0.0
}
fn mul(list: &[f64], k: f64) -> Vec<f64> {
    list.iter().map(|v| clean(v * k)).collect()
}

const MM: [f64; 16] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0];
const CM: [f64; 13] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
const M: [f64; 12] = [0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 2.0, 5.0, 10.0, 50.0, 100.0];
const IN: [f64; 14] =
    [1.0 / 64.0, 1.0 / 32.0, 1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0, 1.0 / 2.0, 1.0, 2.0, 6.0, 12.0, 36.0, 120.0, 480.0, 1200.0];
const IN_DEC: [f64; 14] = [0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 12.0, 36.0, 120.0, 480.0, 1200.0];
const FT: [f64; 14] = [0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 500.0, 1000.0];
const OWN: [f64; 14] = [0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 500.0, 1000.0];

fn unit_of(units: Option<&Value>) -> String {
    match units.and_then(|u| u.get("unit")) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "mm".into(),
    }
}

/// `Number(v)` for a JSON scalar (an array or an object is not coerced here).
fn number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::str_num(s),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}

/// `readGrid(v)`: a spacing of one's own kept with the part, `{ step (mm), every }`, or None. (`Number(v.step)` of an array or an object
/// is not coerced here.)
pub fn read_grid(v: Option<&Value>) -> Option<Value> {
    let v = v.filter(|v| jv::truthy(Some(v)) && jv::is_obj_like(Some(v)) && !v.is_array())?;
    let step = number(v.get("step"));
    let every = if v.get("every").is_none() { 5.0 } else { number(v.get("every")) };
    (step >= GRID_MM[0] && step <= GRID_MM[1] && js::is_integer(every) && (1.0..=64.0).contains(&every))
        .then(|| jv::obj(vec![("step", jv::num(step)), ("every", jv::num(every))]))
}

/// `drawStep(own, pxPerMm)`: the lines drawn for a spacing of one's own: its step, or whole groups of it when too dense.
pub fn draw_step(step: f64, every: f64, px_per_mm: f64) -> f64 {
    let px = if px_per_mm > 0.0 { px_per_mm } else { 1.0 };
    let mut k = 1.0;
    let mut guard = 0;
    while step * k * px < MIN_PX && guard < 4096 {
        k = if k < every { every } else { k * 2.0 };
        guard += 1;
    }
    clean(step * k)
}

/// `stepsFor(units)`: the spacings the unit offers, in millimetres, smallest first.
pub fn steps_for(units: Option<&Value>) -> Vec<f64> {
    let u = unit_of(units);
    let mm = units.and_then(|u| u.get("mm")).and_then(Value::as_f64);
    let style_fraction = units.and_then(|u| u.get("style")).and_then(Value::as_str) == Some("fraction");
    match u.as_str() {
        "ft" => mul(&FT, 304.8),
        "own" if mm.is_some_and(|m| m > 0.0) => mul(&OWN, mm.unwrap_or(1.0)),
        "cm" => mul(&CM, 10.0),
        "m" => mul(&M, 1000.0),
        "in" => mul(if style_fraction { &IN } else { &IN_DEC }, INCH),
        "ftin" => mul(&IN, INCH),
        _ => MM.to_vec(),
    }
}

/// `stepFor(units, pxPerMm)`: the smallest spacing that keeps lines at least MIN_PX apart on screen (the grid follows the zoom).
pub fn step_for(units: Option<&Value>, px_per_mm: f64) -> f64 {
    let list = steps_for(units);
    let px = if px_per_mm > 0.0 { px_per_mm } else { 1.0 };
    list.iter().copied().find(|s| s * px >= MIN_PX).or_else(|| list.last().copied()).unwrap_or(f64::NAN)
}

/// `snapTo(v, step)`: the nearest line, tidied (no 19.049999999999997).
pub fn snap_to(v: f64, step: f64) -> f64 {
    clean(js::round(v / step) * step)
}

fn frac(n: f64) -> (f64, f64) {
    let (mut num, mut den) = (js::round(n * 64.0), 64.0);
    while num % 2.0 == 0.0 && den > 1.0 {
        num /= 2.0;
        den /= 2.0;
    }
    (num, den)
}

/// `stepWords(mm, units)`: "10 mm", "1 cm", "1/4 in", "1 ft" for a button or a tooltip.
pub fn step_words(mm: f64, units: Option<&Value>) -> String {
    let u = unit_of(units);
    let n = |x: f64| js::num_str(x);
    match u.as_str() {
        "mm" => return format!("{} mm", n(clean(mm))),
        "ft" => return format!("{} ft", n(clean(mm / 304.8))),
        "own" => {
            let per = units.and_then(|u| u.get("mm")).and_then(Value::as_f64).unwrap_or(f64::NAN);
            return format!("{} {}", n(clean(mm / per)), js::string_of(units.and_then(|u| u.get("mark"))));
        }
        "cm" => return format!("{} cm", n(clean(mm / 10.0))),
        "m" => return format!("{} m", n(clean(mm / 1000.0))),
        _ => {}
    }
    let inch = mm / INCH;
    let style_fraction = units.and_then(|u| u.get("style")).and_then(Value::as_str) == Some("fraction");
    if u == "ftin" && inch >= 12.0 && js::abs(inch / 12.0 - js::round(inch / 12.0)) < 1e-9 {
        return format!("{} ft", n(clean(inch / 12.0)));
    }
    if u == "in" && !style_fraction {
        return format!("{} in", n(clean(inch)));
    }
    if inch >= 1.0 && js::abs(inch - js::round(inch)) < 1e-9 {
        return format!("{} in", n(js::round(inch)));
    }
    if inch < 1.0 {
        let (a, d) = frac(inch);
        return format!("{}/{} in", n(a), n(d));
    }
    let whole = inch.floor();
    let (a, d) = frac(inch - whole);
    format!("{}{} in", n(whole), if a != 0.0 && !a.is_nan() { format!(" {}/{}", n(a), n(d)) } else { String::new() })
}

/// `lines(step, lo, hi, every = 5)`: the line positions between `lo` and `hi` (mm) and which are major (every fifth): `(v, major)`.
pub fn lines(step: f64, lo: f64, hi: f64, every: f64) -> Vec<(f64, bool)> {
    if !(step > 0.0) || !(hi > lo) {
        return Vec::new();
    }
    let (a, b) = ((lo / step - 1e-9).ceil(), (hi / step + 1e-9).floor());
    if b - a > 4000.0 || !(b >= a) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = a;
    while i <= b {
        out.push((clean(i * step), i % every == 0.0));
        i += 1.0;
    }
    out
}

/// `floorFor(units, own)`: the grid under an empty part, `(step, every)`: the unit's own small step, a heavier line at its large one
/// (10 mm in 100, 1/4 in in 1 in, 1 in in 1 ft); a spacing of one's own, `(step, every)`, wins.
pub fn floor_for(units: Option<&Value>, own: Option<(f64, f64)>) -> (f64, f64) {
    if let Some(o) = own {
        return o;
    }
    match unit_of(units).as_str() {
        "mm" | "cm" | "m" => (10.0, 10.0),
        "in" => (INCH / 4.0, 4.0),
        "ftin" => (INCH, 12.0),
        "ft" => (clean(0.1 * 304.8), 10.0),
        _ => (step_for(units, 1.0), 5.0),
    }
}
