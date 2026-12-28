//! cope.js — the inside corner of a cope. No DOM. Millimeters.
//!
//! A cope may carry `r`, the radius of its inside (re-entrant) corner: shops cut copes with a radius there rather than a
//! sharp notch. 0 or missing = a square corner, as before. The outline builders (shop drawings, assembly drawings, NC) list
//! each cope as three points with the inside corner in the middle; [`fillet_loop`] rounds the corners asked for and gives the
//! loop with bulges, as plate outlines carry them (plate.js: `[x, y, b]`, b = tan(included angle / 4), + counter-clockwise).
//!
//! A cope may also carry `depthIn`, its depth at the inside corner when that differs from `depth` (its depth at the part's
//! end): the cope's long cut then runs at an angle, as on a sloped beam coped level to a girder. Missing = the same depth.

use crate::js::{atan2, hypot, max, min};

pub const COPE_R_MAX: f64 = 50.0;

/// What cope.js reads of a cope; a missing number is NaN, as `undefined` is in the JS.
#[derive(Clone, Copy, Debug)]
pub struct Cope {
    pub length: f64,
    pub depth: f64,
    pub depth_in: f64,
    pub r: f64,
}

/// `copeIn(c)`: a cope's depth at its inside corner.
pub fn cope_in(c: &Cope) -> f64 {
    if c.depth_in > 0.0 { c.depth_in } else { c.depth }
}
/// `copeRMax(c)`: the largest radius a cope of this length and depth can take.
pub fn cope_r_max(c: &Cope) -> f64 {
    min(min(min(COPE_R_MAX, c.length), c.depth), cope_in(c))
}
/// `copeDepthAt(c, s)`: a cope's depth s mm in from the part's end (0 = at the end, c.length = at the inside corner).
pub fn cope_depth_at(c: &Cope, s: f64) -> f64 {
    c.depth + (cope_in(c) - c.depth) * max(0.0, min(1.0, s / c.length))
}
/// `copeSloped(c)`: true when the cope's long cut runs at an angle.
pub fn cope_sloped(c: &Cope) -> bool {
    (cope_in(c) - c.depth).abs() > 0.05
}

type Pt = Vec<f64>;
fn dist(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    hypot(b[0] - a[0], b[1] - a[1])
}
fn unit(v: [f64; 2]) -> Option<[f64; 2]> {
    let l = hypot(v[0], v[1]);
    if l > 1e-12 { Some([v[0] / l, v[1] / l]) } else { None }
}
/// `filletLoop(pts, radii)`: pts: a closed loop `[[x, y]]`, radii: the radius to round each corner with (0 = keep it sharp; a
/// shorter list leaves the rest sharp). Each rounded corner P becomes two points, on its two edges, joined by an arc tangent to
/// both. A point that is rounded has the bulge of its arc as a third number.
pub fn fillet_loop(pts: &[[f64; 2]], radii: Option<&[f64]>) -> Vec<Pt> {
    let n = pts.len();
    let mut out: Vec<Pt> = Vec::new();
    for i in 0..n {
        let p = pts[i];
        let r = radii.and_then(|r| r.get(i)).copied().filter(|r| !r.is_nan() && *r != 0.0).unwrap_or(0.0);
        if !(r > 0.0) {
            out.push(vec![p[0], p[1]]);
            continue;
        }
        let a = pts[(i + n - 1) % n];
        let b = pts[(i + 1) % n];
        let (Some(d1), Some(d2)) = (unit([p[0] - a[0], p[1] - a[1]]), unit([b[0] - p[0], b[1] - p[1]])) else {
            out.push(vec![p[0], p[1]]);
            continue;
        };
        let turn = atan2(d1[0] * d2[1] - d1[1] * d2[0], d1[0] * d2[0] + d1[1] * d2[1]);
        if turn.abs() < 1e-9 {
            out.push(vec![p[0], p[1]]);
            continue;
        }
        let tdist = min(min(r * libm::tan(turn.abs() / 2.0), dist(&a, &p)), dist(&p, &b));
        out.push(vec![p[0] - d1[0] * tdist, p[1] - d1[1] * tdist, libm::tan(turn / 4.0)]);
        out.push(vec![p[0] + d2[0] * tdist, p[1] + d2[1] * tdist]);
    }
    out
}
/// `pushNotch(out, rr, c, a, corner, b)`: three points of a cope's notch with the inside corner in the middle, pushed onto out,
/// and their radii onto rr.
pub fn push_notch(out: &mut Vec<[f64; 2]>, rr: &mut Vec<f64>, c: &Cope, a: [f64; 2], corner: [f64; 2], b: [f64; 2]) {
    out.push(a);
    out.push(corner);
    out.push(b);
    rr.push(0.0);
    rr.push(if c.r > 0.0 { c.r } else { 0.0 });
    rr.push(0.0);
}
