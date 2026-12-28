//! conic.js (CadCraft 0.17.0): the conic arc: ONE spline object, a rational quadratic Bezier piece (degree 2, three control points
//! start / apex / end, clamped knots [0 0 0 1 1 1], weights 1, w, 1). `rho` is the "shoulder" number: M the middle of the chord,
//! S the point of the curve on the line from M to the apex A, rho = |MS| / |MA| = w / (1 + w) (< 0.5 an ellipse piece, 0.5 a
//! parabola, > 0.5 a hyperbola piece).

use cc_cad::entity::{Obj, pt};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

use crate::spline::{cv_spline, valid};

pub const RHO_MIN: f64 = 0.001;
pub const RHO_MAX: f64 = 0.999;
const EPS: f64 = 1e-12;

fn sub(a: P2, b: P2) -> P2 {
    P2::new(a.x - b.x, a.y - b.y)
}
fn cross(a: P2, b: P2) -> f64 {
    a.x * b.y - a.y * b.x
}
fn dot(a: P2, b: P2) -> f64 {
    a.x * b.x + a.y * b.y
}
fn len(a: P2) -> f64 {
    js::hypot(a.x, a.y)
}

pub fn rho_to_w(rho: f64) -> f64 {
    rho / (1.0 - rho)
}
pub fn w_to_rho(w: f64) -> f64 {
    w / (1.0 + w)
}
/// 'parabola' (w within 1e-9 of 1), 'ellipse' (w below) or 'hyperbola'.
pub fn kind_of_w(w: f64) -> &'static str {
    if (w - 1.0).abs() < 1e-9 {
        "parabola"
    } else if w < 1.0 {
        "ellipse"
    } else {
        "hyperbola"
    }
}

/// The weight of the conic through q (barycentric coordinates of q on the triangle P0, A, P2), or None when q is outside the
/// span of the curve.
pub fn w_through(p0: P2, apex: P2, p2: P2, q: P2) -> Option<f64> {
    let d = cross(sub(apex, p0), sub(p2, p0));
    if d.abs() < EPS {
        return None;
    }
    let b = cross(sub(q, p0), sub(p2, p0)) / d;
    let c = cross(sub(apex, p0), sub(q, p0)) / d;
    let a = 1.0 - b - c;
    if !(a > 1e-9 && b > 1e-9 && c > 1e-9) {
        return None;
    }
    let w = b / (2.0 * (a * c).sqrt());
    let rho = w_to_rho(w);
    if (RHO_MIN..=RHO_MAX).contains(&rho) { Some(w) } else { None }
}

/// How `make_conic` fixes the weight: the shoulder number, the weight itself, or a point the curve passes through.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConicSpec {
    pub rho: Option<f64>,
    pub w: Option<f64>,
    pub through: Option<P2>,
}

/// `makeConic(p0, apex, p2, { rho, w, through })` → the spline, or the error word: 'same' | 'collinear' | 'rho' | 'through'.
pub fn make_conic(p0: P2, apex: P2, p2: P2, spec: ConicSpec) -> Result<Obj, &'static str> {
    let size = js::max(js::max(len(sub(apex, p0)), len(sub(p2, apex))), 1e-9);
    if len(sub(p2, p0)) < 1e-9 * size {
        return Err("same");
    }
    if cross(sub(apex, p0), sub(p2, p0)).abs() < 1e-9 * size * size {
        return Err("collinear");
    }
    let ww = if let Some(q) = spec.through {
        w_through(p0, apex, p2, q).ok_or("through")?
    } else if let Some(w) = spec.w {
        w
    } else {
        let r = spec.rho.unwrap_or(0.5);
        if !(RHO_MIN..=RHO_MAX).contains(&r) {
            return Err("rho");
        }
        rho_to_w(r)
    };
    if !(ww > 0.0) || !ww.is_finite() {
        return Err("rho");
    }
    cv_spline(&[p0, apex, p2], 2.0, false, Some(&[1.0, ww, 1.0])).ok_or("collinear")
}

/// What `conicOf` reads off a conic spline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conic {
    pub p0: P2,
    pub apex: P2,
    pub p2: P2,
    pub w: f64,
    pub rho: f64,
    pub kind: &'static str,
    pub shoulder: P2,
}

fn pt_at(e: &Obj, k: &str, i: usize) -> Option<P2> {
    let o = e.get(k)?.as_array()?.get(i)?.as_object()?;
    Some(P2::new(o.get("x")?.as_f64()?, o.get("y")?.as_f64()?))
}
fn num_at(e: &Obj, k: &str, i: usize) -> Option<f64> {
    e.get(k)?.as_array()?.get(i)?.as_f64()
}

/// The conic a spline is (degree 2, three control points, clamped, weights 1, w, 1), or None.
pub fn conic_of(e: &Obj) -> Option<Conic> {
    if e.get("type").and_then(Value::as_str) != Some("spline") || !valid(e) || e.get("degree").and_then(Value::as_f64) != Some(2.0) {
        return None;
    }
    if e.get("ctrl").and_then(Value::as_array)?.len() != 3 || js::truthy(e.get("closed")) || js::truthy(e.get("periodic")) {
        return None;
    }
    let k: Vec<f64> = (0..6).filter_map(|i| num_at(e, "knots", i)).collect();
    let kk = |i: usize| k.get(i).copied().unwrap_or(f64::NAN);
    if !(kk(0) == kk(1) && kk(1) == kk(2) && kk(3) == kk(4) && kk(4) == kk(5) && kk(3) > kk(2)) {
        return None;
    }
    let wt: [f64; 3] = if js::truthy(e.get("weights")) {
        [num_at(e, "weights", 0)?, num_at(e, "weights", 1)?, num_at(e, "weights", 2)?]
    } else {
        [1.0, 1.0, 1.0]
    };
    if (wt[0] - 1.0).abs() > 1e-9 || (wt[2] - 1.0).abs() > 1e-9 {
        return None;
    }
    let (p0, apex, p2) = (pt_at(e, "ctrl", 0)?, pt_at(e, "ctrl", 1)?, pt_at(e, "ctrl", 2)?);
    let w = wt[1];
    if cross(sub(apex, p0), sub(p2, p0)).abs() < 1e-12 {
        return None;
    }
    let rho = w_to_rho(w);
    let m = P2::new((p0.x + p2.x) / 2.0, (p0.y + p2.y) / 2.0);
    Some(Conic { p0, apex, p2, w, rho, kind: kind_of_w(w), shoulder: P2::new(m.x + (apex.x - m.x) * rho, m.y + (apex.y - m.y) * rho) })
}

fn with_spline(e: &Obj, r: Result<Obj, &'static str>) -> Obj {
    match r {
        Ok(s) => {
            let mut o = e.clone();
            for k in ["ctrl", "knots", "weights"] {
                match s.get(k) {
                    Some(v) => o.insert(k.into(), v.clone()),
                    None => o.shift_remove(k),
                };
            }
            o
        }
        Err(_) => e.clone(),
    }
}

/// `withRho(e, rho)`: the conic with another shoulder number (`e` itself when it is no conic or rho is out of range).
pub fn with_rho(e: &Obj, rho: f64) -> Obj {
    let Some(c) = conic_of(e) else { return e.clone() };
    if !(RHO_MIN..=RHO_MAX).contains(&rho) {
        return e.clone();
    }
    with_spline(e, make_conic(c.p0, c.apex, c.p2, ConicSpec { rho: Some(rho), ..ConicSpec::default() }))
}

/// `moveConicPoint(e, which, to)`: 'p0', 'ap' or 'p2' moved (keeps w); collinear or equal points: `e` unchanged.
pub fn move_conic_point(e: &Obj, which: &str, to: P2) -> Obj {
    let Some(c) = conic_of(e) else { return e.clone() };
    let (mut a, mut b, mut d) = (c.p0, c.apex, c.p2);
    match which {
        "p0" => a = to,
        "ap" => b = to,
        "p2" => d = to,
        _ => {}
    }
    with_spline(e, make_conic(a, b, d, ConicSpec { w: Some(c.w), ..ConicSpec::default() }))
}

/// `conicGrips(e)`: the start, apex, end and the shoulder (`rho`) as `[(point, key)]`.
pub fn conic_grips(e: &Obj) -> Option<Vec<(P2, &'static str)>> {
    let c = conic_of(e)?;
    Some(vec![(c.p0, "p0"), (c.apex, "ap"), (c.p2, "p2"), (c.shoulder, "rho")])
}

/// `conicGripMove(e, key, to)`: the changed spline, or None for a spline that is no conic or a key that is no grip.
pub fn conic_grip_move(e: &Obj, key: &str, to: P2) -> Option<Obj> {
    let c = conic_of(e)?;
    if key == "rho" {
        let m = P2::new((c.p0.x + c.p2.x) / 2.0, (c.p0.y + c.p2.y) / 2.0);
        let ma = sub(c.apex, m);
        let l2 = dot(ma, ma);
        if l2 < EPS {
            return Some(e.clone());
        }
        let rho = js::min(RHO_MAX, js::max(RHO_MIN, dot(sub(to, m), ma) / l2));
        return Some(with_rho(e, rho));
    }
    if matches!(key, "p0" | "ap" | "p2") { Some(move_conic_point(e, key, to)) } else { None }
}

/// A conic's point as JSON `{x, y}` (what the grips and `conicOf` report).
pub fn conic_json(c: &Conic) -> Value {
    serde_json::json!({"p0": pt(c.p0), "apex": pt(c.apex), "p2": pt(c.p2), "w": c.w, "rho": c.rho, "kind": c.kind, "shoulder": pt(c.shoulder)})
}
