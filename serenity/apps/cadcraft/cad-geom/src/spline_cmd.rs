//! spline-cmd.js (0.17.0): SPLINE, SPLINEDIT and PEDIT, the parts that are not prompts: a line, an arc or a spline as a polyline
//! ([`to_poly`]), a spline as polyline vertices in lines or arcs ([`convert_pts`], with [`crate::splarcs`]), a polyline's fit or
//! spline curve and back ([`curve_poly`], [`decurve_poly`]), reversing a polyline ([`reverse_poly`]), the corner points a curve
//! passes ([`poly_vertices`]) and the small helpers the commands share ([`nearest`], [`unit`], [`fmt_num`]).
//!
//! Not here (they ask the person, preview and write undo steps): the SPLINE, SPLINEDIT, PEDIT, PLINECONVERTMODE and
//! PLINECONVERTTOL commands, `fromObjects`, `fitData`, `vertexData` and `askConvert`. Objects are the JSON objects of
//! [`crate::spline`] (`Obj`); where the JS throws on a malformed object these return it unchanged.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::splarcs::{PlinePt, segs_to_pts, spline_to_arcs};
use crate::spline::{cv_spline, fit_spline, polyline};
use cc_cad::entity::{Obj, num};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

/// `how` of `convertPts`: `{ mode, precision, tol }`; mode 0 lines (`precision` segments per knot span), 1 arcs within `tol`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvertHow {
    pub mode: u8,
    pub precision: f64,
    pub tol: f64,
}
impl Default for ConvertHow {
    /// `{ mode: 0, precision: 10 }`
    fn default() -> Self {
        ConvertHow { mode: 0, precision: 10.0, tol: 0.0 }
    }
}

fn nv(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, |x| match x {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    })
}
fn pt_value(x: f64, y: f64, b: Option<f64>) -> Value {
    let mut m = Obj::new();
    m.insert("x".into(), num(x));
    m.insert("y".into(), num(y));
    if let Some(b) = b {
        m.insert("b".into(), num(b));
    }
    Value::Object(m)
}
fn pts_value(p: &[PlinePt]) -> Value {
    Value::Array(p.iter().map(|q| pt_value(q.x, q.y, Some(q.b))).collect())
}

/// `dist(a, b)`.
pub fn dist(a: P2, b: P2) -> f64 {
    js::hypot(a.x - b.x, a.y - b.y)
}

/// `nearest(list, p)`: the index of the point nearest to `p` in a list (-1 for an empty list).
pub fn nearest(list: &[P2], p: P2) -> i64 {
    let (mut bi, mut bd) = (-1i64, f64::INFINITY);
    for (i, q) in list.iter().enumerate() {
        let d = dist(*q, p);
        if d < bd {
            bd = d;
            bi = i as i64;
        }
    }
    bi
}

/// `unit(v)`: the unit vector, or None for one shorter than 1e-12.
pub fn unit(v: P2) -> Option<P2> {
    let l = js::hypot(v.x, v.y);
    if l > 1e-12 { Some(P2::new(v.x / l, v.y / l)) } else { None }
}

/// `fmtNum(x)`: `String(Number(Number(x).toPrecision(4)))`.
pub fn fmt_num(x: f64) -> String {
    if !x.is_finite() {
        return js::num_to_string(x);
    }
    let s = js::to_exponential_exact(x, 3);
    js::num_to_string(js::str_to_number(&s))
}

/// `polyVertices(e)`: the corner points of a polyline as a curve should pass them: the frame it was fitted from when it has one.
pub fn poly_vertices(e: &Obj) -> Vec<P2> {
    let src = e.get("frame").filter(|f| js::truthy(Some(f))).or_else(|| e.get("pts"));
    src.and_then(Value::as_array).map(|a| a.iter().map(|p| P2::new(nv(p.get("x")), nv(p.get("y")))).collect()).unwrap_or_default()
}

/// `convertPts(e, how)`: the polyline vertices for a spline: lines (`precision` per span) or arcs within `tol`.
pub fn convert_pts(e: &Obj, how: ConvertHow) -> Vec<PlinePt> {
    if how.mode == 1 {
        let arcs = spline_to_arcs(e, how.tol, 16.0);
        return segs_to_pts(&arcs.segs, js::truthy(e.get("closed")));
    }
    let pr = if how.precision == 0.0 || how.precision.is_nan() { 10.0 } else { how.precision };
    polyline(e, pr).into_iter().map(|p| PlinePt { x: p.x, y: p.y, b: 0.0 }).collect()
}

fn poly_base(e: &Obj) -> Obj {
    let mut b = Obj::new();
    b.insert("type".into(), "poly".into());
    b.insert("layer".into(), e.get("layer").cloned().unwrap_or(Value::Null));
    b.insert("color".into(), e.get("color").cloned().unwrap_or(Value::Null));
    if let Some(lt) = e.get("lt").filter(|v| js::truthy(Some(v))) {
        b.insert("lt".into(), lt.clone());
    }
    if let Some(lw) = e.get("lw") {
        b.insert("lw".into(), lw.clone());
    }
    b
}

/// `toPoly(e, how)`: a line, an arc or a spline as a polyline (a polyline as it is; None for any other object).
pub fn to_poly(e: &Obj, how: ConvertHow) -> Option<Obj> {
    let kind = e.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "poly" {
        return Some(e.clone());
    }
    let mut base = poly_base(e);
    match kind {
        "line" => {
            base.insert("closed".into(), Value::Bool(false));
            let (x1, y1, x2, y2) = (nv(e.get("x1")), nv(e.get("y1")), nv(e.get("x2")), nv(e.get("y2")));
            base.insert("pts".into(), Value::Array(vec![pt_value(x1, y1, Some(0.0)), pt_value(x2, y2, Some(0.0))]));
        }
        "arc" => {
            let a0 = nv(e.get("a0"));
            let mut a1 = nv(e.get("a1"));
            let tau = std::f64::consts::PI * 2.0;
            let mut guard = 0;
            while a1 <= a0 && a1.is_finite() && a0.is_finite() && guard < 100_000 {
                a1 += tau;
                guard += 1;
            }
            let (cx, cy, r) = (nv(e.get("cx")), nv(e.get("cy")), nv(e.get("r")));
            base.insert("closed".into(), Value::Bool(false));
            base.insert(
                "pts".into(),
                Value::Array(vec![
                    pt_value(cx + r * a0.cos(), cy + r * a0.sin(), Some(((a1 - a0) / 4.0).tan())),
                    pt_value(cx + r * a1.cos(), cy + r * a1.sin(), Some(0.0)),
                ]),
            );
        }
        "spline" => {
            base.insert("closed".into(), Value::Bool(js::truthy(e.get("closed"))));
            base.insert("pts".into(), pts_value(&convert_pts(e, how)));
        }
        _ => return None,
    }
    Some(base)
}

/// `curvePoly(e, kind, perSpan)`: fit curve ('fit') / spline curve ('cubic', 'quad') through (or along) a polyline's vertices, as
/// a polyline with many short segments; the corners stay in `frame`. `per_span` is the JS's default 8.
pub fn curve_poly(e: &Obj, kind: &str, per_span: f64) -> Obj {
    let frame: Vec<P2> = poly_vertices(e);
    if frame.len() < 3 {
        return e.clone();
    }
    let closed = js::truthy(e.get("closed"));
    let sp = if kind == "fit" {
        fit_spline(&frame, closed, None, None, 3.0)
    } else {
        cv_spline(&frame, if kind == "quad" { 2.0 } else { 3.0 }, closed, None)
    };
    let Some(sp) = sp else { return e.clone() };
    let pts: Vec<PlinePt> = polyline(&sp, per_span).into_iter().map(|p| PlinePt { x: p.x, y: p.y, b: 0.0 }).collect();
    if pts.len() < 2 {
        return e.clone();
    }
    let mut out = e.clone();
    out.insert("pts".into(), pts_value(&pts));
    out.insert("frame".into(), Value::Array(frame.iter().map(|p| pt_value(p.x, p.y, Some(0.0))).collect()));
    out.insert("curve".into(), kind.into());
    out
}

/// `decurvePoly(e)`: back to the frame's corners (the object itself when it has no frame).
pub fn decurve_poly(e: &Obj) -> Obj {
    let Some(frame) = e.get("frame").filter(|f| js::truthy(Some(f))) else { return e.clone() };
    let mut out = e.clone();
    out.insert("pts".into(), frame.clone());
    out.shift_remove("frame");
    out.shift_remove("curve");
    out
}

fn bulge_of(p: Option<&Value>) -> f64 {
    let b = nv(p.and_then(|p| p.get("b")));
    if b == 0.0 || b.is_nan() { 0.0 } else { b }
}

/// `reversePoly(e)`: the polyline walked the other way (bulges negated and moved to the segment they belong to).
pub fn reverse_poly(e: &Obj) -> Obj {
    let Some(src) = e.get("pts").and_then(Value::as_array) else { return e.clone() };
    let n = src.len();
    let closed = js::truthy(e.get("closed"));
    let pts: Vec<Value> = src
        .iter()
        .rev()
        .enumerate()
        .map(|(j, p)| {
            let b = if closed {
                -bulge_of(src.get((n + n - 2 - j) % n))
            } else if j + 1 < n {
                -bulge_of(src.get(n - 2 - j))
            } else {
                0.0
            };
            let mut q = p.as_object().cloned().unwrap_or_default();
            q.insert("b".into(), num(b));
            Value::Object(q)
        })
        .collect();
    let mut out = e.clone();
    out.insert("pts".into(), Value::Array(pts));
    if let Some(f) = e.get("frame").and_then(Value::as_array) {
        out.insert("frame".into(), Value::Array(f.iter().rev().cloned().collect()));
    }
    out
}
