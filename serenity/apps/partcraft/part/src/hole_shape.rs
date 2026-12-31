//! hole-shape.js (0.15 MW.649, 0.17.0): the Print shape of a Hole, a sideways hole that prints without supports. The roof points up
//! the print direction (Y up here; STL and 3MF turn that to the printer's Z). A hole whose axis is within 45 degrees of the print
//! direction is not sideways and stays round. Teardrop = the circle with two straight slopes meeting at a point; flat roof = the same
//! cut off level with the top of the circle. The round part keeps the hole's diameter. `readHoleShape` is in `readers`.

use crate::cellgrid::cell_shape;
use crate::js;
use crate::jv;
use crate::vec::V3;
use serde_json::{Value, json};

pub const PRINT_UP: V3 = [0.0, 1.0, 0.0];
pub const HOLE_SHAPES: [&str; 4] = ["round", "teardrop", "flatroof", "auto"];
pub const ROOF_TIP: f64 = 90.0;
pub const ROOF_MIN: f64 = 60.0;
pub const ROOF_MAX: f64 = 120.0;
pub const ROUND_UP_TO: f64 = 16.0;

/// `usesHoleShape(part)`: does a hole of the part ask for a print shape?
pub fn uses_hole_shape(part: &Value) -> bool {
    part.get("features")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|f| jv::is_str(f.get("type"), "hole") && jv::truthy(f.get("printShape"))))
}

fn shape_of(f: &Value) -> Option<&str> {
    f.get("printShape").filter(|v| jv::truthy(Some(v))).and_then(Value::as_str)
}

/// `holeShapeProblem(f)`: the message key when a print shape cannot go with the rest of the hole, else None.
pub fn hole_shape_problem(f: &Value) -> Option<&'static str> {
    if jv::truthy(f.get("printShape")) && !jv::is_str(f.get("printShape"), "round") {
        if !jv::is_str(f.get("kind"), "simple") {
            return Some("holeshape.err.kind");
        }
        if jv::truthy(f.get("taper")) {
            return Some("holeshape.err.taper");
        }
        if jv::is_str(f.get("far"), "cbore") || jv::is_str(f.get("far"), "csink") {
            return Some("holeshape.err.far");
        }
        let tip = match f.get("roofTip") {
            Some(Value::String(s)) => js::str_num(s),
            Some(v) if !v.is_null() => jv::as_num(Some(v)).unwrap_or(f64::NAN),
            _ => ROOF_TIP,
        };
        if !(tip >= ROOF_MIN && tip <= ROOF_MAX) {
            return Some("holeshape.err.tip");
        }
    }
    None
}

/// The shape a hole gets: `shape` ('round' | 'teardrop' | 'flatroof'), `why` ('round' | 'small' | 'upright' | ''), `point` (degrees in
/// the frame's x-y, where the roof points) and `tip`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeAt {
    pub shape: &'static str,
    pub why: &'static str,
    pub point: f64,
    pub tip: f64,
}
impl ShapeAt {
    pub fn to_json(&self) -> Value {
        json!({"shape": self.shape, "why": self.why, "point": jv::num(self.point), "tip": jv::num(self.tip)})
    }
}

/// An axis frame: `n` the axis, `x` and `y` its sketch directions.
#[derive(Clone, Copy, Debug)]
pub struct AxisFrame {
    pub n: V3,
    pub x: V3,
    pub y: V3,
}

/// `holeShapeAt(f, frame, d)`: the shape a hole with this drawn diameter and axis frame gets. `d` None = the hole's own `d`.
pub fn hole_shape_at(f: &Value, frame: &AxisFrame, d: Option<f64>) -> ShapeAt {
    let round = |why| ShapeAt { shape: "round", why, point: 0.0, tip: ROOF_TIP };
    let Some(ps) = shape_of(f) else { return round("round") };
    if ps == "round" {
        return round("round");
    }
    let d = d.unwrap_or_else(|| jv::as_num(f.get("d")).unwrap_or(f64::NAN));
    let upto = match f.get("roundUpTo") {
        Some(v) if !v.is_null() => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => ROUND_UP_TO,
    };
    if ps == "auto" && d <= upto + 1e-9 {
        return round("small");
    }
    let dot = |a: V3| a[0] * PRINT_UP[0] + a[1] * PRINT_UP[1] + a[2] * PRINT_UP[2];
    if js::abs(dot(frame.n)) > std::f64::consts::FRAC_1_SQRT_2 + 1e-9 {
        return round("upright");
    }
    let tip = match f.get("roofTip") {
        Some(v) if !v.is_null() => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => ROOF_TIP,
    };
    ShapeAt {
        shape: if ps == "flatroof" { "flatroof" } else { "teardrop" },
        why: "",
        point: js::atan2(dot(frame.y), dot(frame.x)) * 180.0 / std::f64::consts::PI,
        tip,
    }
}

/// The outline of a shaped hole round (0, 0): `poly` (counter-clockwise), `flats` (its straight edges) and `reach` (the farthest point
/// from the centre).
#[derive(Clone, Debug)]
pub struct Outline {
    pub poly: Vec<[f64; 2]>,
    pub flats: Vec<[[f64; 2]; 2]>,
    pub reach: f64,
}

/// `holeOutline(s, d, n)`: the outline round (0, 0) of a shaped hole of diameter `d`; `n` = facets per full turn (JS default 64).
pub fn hole_outline(s: &ShapeAt, d: f64, n: f64) -> Outline {
    let r = d / 2.0;
    let half = s.tip * std::f64::consts::PI / 360.0;
    let apex = r / js::sin(half);
    let (poly, _) = cell_shape(&json!({"shape": "teardrop", "size": jv::num(d), "tip": jv::num(s.tip), "point": jv::num(s.point)}), n);
    let nan = [f64::NAN, f64::NAN];
    let first = poly.get(1).copied().unwrap_or(nan);
    let last = poly.last().copied().unwrap_or(nan);
    let apex_pt = poly.first().copied().unwrap_or(nan);
    if s.shape == "teardrop" {
        return Outline { poly, flats: vec![[apex_pt, first], [last, apex_pt]], reach: apex };
    }
    let th = s.point * std::f64::consts::PI / 180.0;
    let (u, v) = ([js::cos(th), js::sin(th)], [-js::sin(th), js::cos(th)]);
    let w = (apex - r) * js::tan(half);
    let at = |k: f64| [r * u[0] + k * w * v[0], r * u[1] + k * w * v[1]];
    let (a, b) = (at(1.0), at(-1.0));
    let mut out = vec![a];
    out.extend(poly.iter().skip(1).copied());
    out.push(b);
    Outline { poly: out, flats: vec![[a, first], [last, b], [b, a]], reach: js::hypot(&[r, w]) }
}

/// `holeShapeArea(s, d)`: area of the shaped outline with true arcs (mm squared).
pub fn hole_shape_area(s: &ShapeAt, d: f64) -> f64 {
    let r = d / 2.0;
    let half = s.tip * std::f64::consts::PI / 360.0;
    let apex = r / js::sin(half);
    if s.shape == "round" {
        return std::f64::consts::PI * r * r;
    }
    let phi = js::acos(r / apex);
    let tear = r * r * (std::f64::consts::PI - phi) + r * (apex * apex - r * r).sqrt();
    if s.shape == "teardrop" {
        return tear;
    }
    tear - (apex - r) * (apex - r) * js::tan(half)
}
