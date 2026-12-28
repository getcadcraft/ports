//! sketch3d-arc.js (0.17.0): the geometry of an arc or a circle in space. An arc runs counter-clockwise about its unit
//! normal `n` from `a` to `b` round the centre `c`; a circle is a centre, a radius and a normal. Lengths in mm, 64-bit.
//! Every function follows the JavaScript's order of operations so the numbers agree.

use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, norm, sub};
use cc_m3d::nurbs_curve::{self as crv, Curve};

const TAU: f64 = 2.0 * std::f64::consts::PI;

/// `turn(v, k, ang)`: `v` turned about the unit axis `k` by `ang` radians.
pub fn turn(v: V3, k: V3, ang: f64) -> V3 {
    add(add(mul(v, js::cos(ang)), mul(cross(k, v), js::sin(ang))), mul(k, dot(k, v) * (1.0 - js::cos(ang))))
}

/// The frame of a normal: `x`, `y` square to it and to each other (the DXF arbitrary axis rule).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalFrame {
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

/// `frameOfNormal(n)`.
pub fn frame_of_normal(n: V3) -> NormalFrame {
    let z = norm(n);
    let x = norm(if z[0].abs() < 1.0 / 64.0 && z[1].abs() < 1.0 / 64.0 { cross([0.0, 1.0, 0.0], z) } else { cross([0.0, 0.0, 1.0], z) });
    NormalFrame { x, y: cross(z, x), z }
}

/// `sweepOf(c, n, a, b)`: how far an arc turns from `a` to `b` about `n`, radians in (0, 2 pi].
pub fn sweep_of(c: V3, n: V3, a: V3, b: V3) -> f64 {
    let u = sub(a, c);
    let v = sub(b, c);
    let z = norm(n);
    let mut s = js::atan2(dot(cross(u, v), z), dot(u, v));
    if s <= 1e-12 {
        s += TAU;
    }
    s
}

/// `arcCurve(c, n, a, b)`: the arc as a rational curve (the `nurbs/curve.js` form).
pub fn arc_curve(c: V3, n: V3, a: V3, b: V3) -> Result<Curve, &'static str> {
    let x = norm(sub(a, c));
    let y = norm(cross(norm(n), x));
    crv::arc(c, x, y, len(sub(a, c)), 0.0, sweep_of(c, n, a, b))
}

/// `circleCurve(c, n, r)`.
pub fn circle_curve(c: V3, n: V3, r: f64) -> Result<Curve, &'static str> {
    let f = frame_of_normal(n);
    crv::arc(c, f.x, f.y, r, 0.0, TAU)
}

/// The circle through three points, `{ c, r, n }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Through3 {
    pub c: V3,
    pub r: f64,
    pub n: V3,
}

/// `through3(a, b, via)`: the circle through three points with `a` to `b` counter-clockwise about `n` passing `via`;
/// `None` when they are in line.
pub fn through3(a: V3, b: V3, via: V3) -> Option<Through3> {
    let u = sub(via, a);
    let v = sub(b, a);
    let w = cross(u, v);
    let w2 = dot(w, w);
    if !(w2 > 1e-18 * dot(u, u) * dot(v, v)) || !(w2 > 0.0) {
        return None;
    }
    let c = add(a, mul(add(mul(cross(w, u), dot(v, v)), mul(cross(v, w), dot(u, u))), 1.0 / (2.0 * w2)));
    let mut n = norm(cross(sub(a, c), sub(via, c)));
    if len(cross(sub(a, c), sub(via, c))) < 1e-12 {
        n = norm(w);
    }
    if sweep_of(c, n, a, via) > sweep_of(c, n, a, b) {
        n = mul(n, -1.0);
    }
    Some(Through3 { c, r: len(sub(a, c)), n })
}

/// `quarters(c, n, r, a, b)`: the quarter points of a circle, or those of an arc's circle that lie on the arc.
pub fn quarters(c: V3, n: V3, r: f64, ab: Option<(V3, V3)>) -> Vec<V3> {
    let f = frame_of_normal(n);
    let mut out = Vec::new();
    for k in 0..4 {
        let t = f64::from(k) * TAU / 4.0;
        let p = add(c, add(mul(f.x, r * js::cos(t)), mul(f.y, r * js::sin(t))));
        match ab {
            Some((a, b)) => {
                if sweep_of(c, n, a, p) <= sweep_of(c, n, a, b) + 1e-9 {
                    out.push(p);
                }
            }
            None => out.push(p),
        }
    }
    out
}
