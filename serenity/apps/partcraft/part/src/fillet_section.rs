//! fillet-section.js: the cross section of a history Fillet on the mesh kernel (circular, conic, curvature, tangent). Points are
//! slices of the same length (3 for an edge, 2 for a rim's radial plane).

use crate::jv;
use serde_json::Value;

pub const FILLET_SECTIONS: [&str; 4] = ["circular", "conic", "curvature", "tangent"];
pub const RHO_MIN: f64 = 0.05;
pub const RHO_MAX: f64 = 0.95;
pub const RHO_DEFAULT: f64 = 0.5;
pub const WEIGHT_MIN: f64 = 0.2;
pub const WEIGHT_MAX: f64 = 3.0;
pub const WEIGHT_DEFAULT: f64 = 1.0;
pub const TANGENT_H_MAX: f64 = 0.98;

/// `weightOf(f)`.
pub fn weight_of(f: &Value) -> f64 {
    match jv::finite(f.get("weight")) {
        Some(w) => crate::js::min(WEIGHT_MAX, crate::js::max(WEIGHT_MIN, w)),
        None => WEIGHT_DEFAULT,
    }
}
/// `rhoOf(f)`.
pub fn rho_of(f: &Value) -> f64 {
    match jv::finite(f.get("rho")) {
        Some(w) => crate::js::min(RHO_MAX, crate::js::max(RHO_MIN, w)),
        None => RHO_DEFAULT,
    }
}
/// `sectionOf(f)`: anything unknown is circular.
pub fn section_of(f: &Value) -> &'static str {
    let s = f.get("section").and_then(Value::as_str);
    FILLET_SECTIONS.iter().copied().find(|k| Some(*k) == s).unwrap_or("circular")
}

/// The handles of a tangent section: `h`, `m` and the largest weight this corner takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handle {
    pub h: f64,
    pub m: f64,
    pub max_weight: f64,
}

/// `tangentHandle(turn, weight)`.
pub fn tangent_handle(turn: f64, weight: f64) -> Handle {
    let sharp = turn > 100.0 * std::f64::consts::PI / 180.0 + 1e-9;
    let c = (turn / 2.0).cos();
    let hc = if turn < 1e-6 {
        2.0 / 3.0
    } else if sharp {
        2.0 * c / (1.0 + 2.0 * c)
    } else {
        (4.0 / 3.0) * (turn / 4.0).tan() / (turn / 2.0).tan()
    };
    Handle {
        h: crate::js::min(TANGENT_H_MAX, weight * hc),
        m: if sharp { (1.0 + 2.0 * c) / 3.0 } else { 1.0 },
        max_weight: TANGENT_H_MAX / hc,
    }
}

fn hypot(v: &[f64]) -> f64 {
    crate::js::hypot(v)
}

/// `turnAt(tA, X, tB)`: the angle the round turns through at a corner (0 for faces in line).
pub fn turn_at(ta: &[f64], x: &[f64], tb: &[f64]) -> f64 {
    let a: Vec<f64> = ta.iter().zip(x).map(|(p, q)| p - q).collect();
    let b: Vec<f64> = tb.iter().zip(x).map(|(p, q)| p - q).collect();
    let dot = a.iter().zip(&b).fold(0.0, |s, (p, q)| s + p * q) / (hypot(&a) * hypot(&b));
    std::f64::consts::PI - crate::js::max(-1.0, crate::js::min(1.0, dot)).acos()
}

/// A rational Bezier section: control points and weights.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub cvs: Vec<Vec<f64>>,
    pub w: Vec<f64>,
}

fn lin(pts: &[&[f64]], w: &[f64]) -> Vec<f64> {
    let n = pts.first().map_or(0, |p| p.len());
    (0..n).map(|k| pts.iter().zip(w).fold(0.0, |s, (p, wi)| s + p.get(k).copied().unwrap_or(f64::NAN) * wi)).collect()
}

/// `sectionCurve(tA, X, tB, section, rho)`.
pub fn section_curve(ta: &[f64], x: &[f64], tb: &[f64], section: &str, rho: f64) -> Curve {
    if section == "conic" {
        return Curve { cvs: vec![ta.to_vec(), x.to_vec(), tb.to_vec()], w: vec![1.0, rho / (1.0 - rho), 1.0] };
    }
    let at = |p: &[f64], f: f64| lin(&[p, x], &[1.0 - f, f]);
    if section == "tangent" {
        let hd = tangent_handle(turn_at(ta, x, tb), rho);
        return Curve { cvs: vec![ta.to_vec(), at(ta, hd.h), at(tb, hd.h), tb.to_vec()], w: vec![1.0, hd.m, hd.m, 1.0] };
    }
    Curve {
        cvs: vec![ta.to_vec(), at(ta, 1.65 / 5.0), at(ta, 3.3 / 5.0), at(tb, 3.3 / 5.0), at(tb, 1.65 / 5.0), tb.to_vec()],
        w: vec![1.0; 6],
    }
}

/// `sectionPoint(curve, u)`: the point at u (0 at tA, 1 at tB).
pub fn section_point(curve: &Curve, u: f64) -> Vec<f64> {
    let n = curve.cvs.len().saturating_sub(1);
    let mut c = 1.0;
    let mut b = Vec::with_capacity(curve.cvs.len());
    for (i, w) in curve.w.iter().enumerate().take(curve.cvs.len()) {
        b.push(c * u.powf(i as f64) * (1.0 - u).powf(n.saturating_sub(i) as f64) * w);
        c = c * (n.saturating_sub(i) as f64) / (i as f64 + 1.0);
    }
    let sum = b.iter().fold(0.0, |s, x| s + x);
    let ws: Vec<f64> = b.iter().map(|x| x / sum).collect();
    let refs: Vec<&[f64]> = curve.cvs.iter().map(Vec::as_slice).collect();
    lin(&refs, &ws)
}

/// `sectionPoints(tA, X, tB, section, rho, count)`: the points between the two ends, ends left out.
pub fn section_points(ta: &[f64], x: &[f64], tb: &[f64], section: &str, rho: f64, count: usize) -> Vec<Vec<f64>> {
    let curve = section_curve(ta, x, tb, section, rho);
    (1..count).map(|i| section_point(&curve, i as f64 / count as f64)).collect()
}
