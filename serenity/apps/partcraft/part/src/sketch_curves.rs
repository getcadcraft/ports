//! sketch-curves.js (0.17.0): ellipses and conics as the sketch stores them, and `tessCurve` / the kernel's `freeCurve`: the corners
//! of a spline, ellipse or conic as the profile cuts it.
//!
//! The B-spline forms of an ellipse and a conic (`ellipseCurve`, `conicCurve`) are rational curves; `spline::Curve` has no
//! weights, so a conic is tessellated here from its rational Bézier form (the same points: one span, `n` equal steps of the
//! parameter) and an ellipse from its own point function, as `tessCurve` does.

use crate::i18n::t;
use crate::js;
use crate::sketch::{self, Ent};
use crate::sketch_dims::{Ellipse, ellipse_of};
use crate::spline::P2;

pub const TAU: f64 = 2.0 * std::f64::consts::PI;
pub const RHO_MIN: f64 = 0.001;
pub const RHO_MAX: f64 = 0.999;

/// `ellipsePoint(el, t)`.
pub fn ellipse_point(el: &Ellipse, t: f64) -> P2 {
    let (co, si) = (js::cos(el.phi), js::sin(el.phi));
    let (u, v) = (el.a * js::cos(t), el.b * js::sin(t));
    [el.c[0] + co * u - si * v, el.c[1] + si * u + co * v]
}
/// `ellipseLocal(el, q)`: q in the ellipse's own axes.
pub fn ellipse_local(el: &Ellipse, q: P2) -> P2 {
    let (co, si) = (js::cos(el.phi), js::sin(el.phi));
    let (x, y) = (q[0] - el.c[0], q[1] - el.c[1]);
    [co * x + si * y, co * y - si * x]
}
fn or_tiny(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1e-300 } else { x }
}
/// `ellipseAngle(el, q)`: the eccentric angle of the point of the ellipse on the same ray as q.
pub fn ellipse_angle(el: &Ellipse, q: P2) -> f64 {
    let [u, v] = ellipse_local(el, q);
    js::atan2(v / or_tiny(el.b), u / or_tiny(el.a))
}
/// `ellipseResidual(el, q)`: zero on the ellipse, in length units near it.
pub fn ellipse_residual(el: &Ellipse, q: P2) -> f64 {
    let [u, v] = ellipse_local(el, q);
    (js::hypot2(u / or_tiny(el.a), v / or_tiny(el.b)) - 1.0) * js::min(el.a, el.b)
}
/// `sweepOf(t0, t1)`: counter-clockwise sweep from eccentric angle t0 to t1, in (0, 2π].
pub fn sweep_of(t0: f64, t1: f64) -> f64 {
    let mut s = (t1 - t0) % TAU;
    if s <= 1e-12 {
        s += TAU;
    }
    s
}
/// `rhoToW(rho)`.
pub fn rho_to_w(rho: f64) -> f64 {
    rho / (1.0 - rho)
}
/// `conicKind(rho)`.
pub fn conic_kind(rho: f64) -> &'static str {
    if (rho - 0.5).abs() < 1e-9 {
        "parabola"
    } else if rho < 0.5 {
        "ellipse"
    } else {
        "hyperbola"
    }
}

/// `ellipseRange(sk, e)`: `(el, t0, sweep, full)`: the part of an ellipse an entity draws.
pub fn ellipse_range(sk: &serde_json::Value, e: &Ent) -> (Ellipse, f64, f64, bool) {
    let el = ellipse_of(sk, e);
    if e.str("s").is_empty() {
        return (el, 0.0, TAU, true);
    }
    let t0 = ellipse_angle(&el, sketch::pxy(sk, e.str("s")));
    let sweep = sweep_of(t0, ellipse_angle(&el, sketch::pxy(sk, e.str("e"))));
    (el, t0, sweep, false)
}

/// A conic's points, `n` steps of the rational quadratic Bézier through `p0`, the apex and `p1` (weight `rho / (1 - rho)` at the apex),
/// and the end: what `SP.tessellate(conicCurve(...), n)` gives.
pub fn conic_points(p0: P2, apex: P2, p1: P2, rho: f64, n: usize) -> Vec<P2> {
    let w = rho_to_w(rho);
    let at = |u: f64| -> P2 {
        let (a, b, c) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u) * w, u * u);
        let d = a + b + c;
        [(a * p0[0] + b * apex[0] + c * p1[0]) / d, (a * p0[1] + b * apex[1] + c * p1[1]) / d]
    };
    let mut out: Vec<P2> = (0..n).map(|i| at(js::f(i) / js::f(n))).collect();
    out.push(p1);
    out
}

/// `tessCurve(sk, e, segFull)`: a spline, conic or ellipse as corners. Err = the JS's thrown message.
pub fn tess_curve(sk: &serde_json::Value, e: &Ent, seg_full: f64) -> Result<Vec<P2>, String> {
    if e.ty() == "spline" {
        return sketch::tess_spline(sk, e, js::max(4.0, (seg_full / 8.0).ceil()) as usize);
    }
    if e.ty() == "conic" {
        let (a, b) = (sketch::pxy(sk, e.str("p0")), sketch::pxy(sk, e.str("p1")));
        if !(js::hypot2(b[0] - a[0], b[1] - a[1]) > 0.0) {
            return Err(t("model.sketch.conic_ends", &[]));
        }
        let n = js::max(8.0, (seg_full / 2.0).ceil()) as usize;
        return Ok(conic_points(a, sketch::pxy(sk, e.str("a")), b, e.num("rho"), n));
    }
    let (el, t0, sweep, _) = ellipse_range(sk, e);
    let n = js::max(1.0, (sweep / TAU * seg_full - 1e-9).ceil()) as usize;
    Ok((0..=n).map(|i| ellipse_point(&el, t0 + sweep * js::f(i) / js::f(n))).collect())
}

/// kernel.js `freeCurve(sk, e, res = 64)` (MW.944): the corners of a spline, ellipse or conic as `profile()` cuts it.
pub fn free_curve(sk: &serde_json::Value, e: &Ent, res: f64) -> Result<Vec<P2>, String> {
    if e.ty() == "spline" { sketch::tess_spline(sk, e, js::max(4.0, (res / 8.0).ceil()) as usize) } else { tess_curve(sk, e, res) }
}
