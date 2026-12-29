//! splarcs.js (0.17.0): a spline as a polyline of arcs (ORS2.4). SPLINEDIT > Convert to polyline and PEDIT on a spline give a
//! polyline with bulges (arc segments) instead of many short lines when PLINECONVERTMODE is 1. Each piece of the curve is
//! replaced by a biarc (two circular arcs leaving the piece's first point along the curve's tangent, arriving at its last point
//! along the curve's tangent and meeting with one common tangent); a piece is split in two until its biarc stays within the
//! tolerance of the true curve (31 sample points against 85 % of the tolerance).
//!
//! The spline is the JSON object of [`crate::spline`]. A malformed spline gives no segments (the JS throws on some).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::spline::{domain, point_at, valid};
use cc_cad::entity::Obj;
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

const EPS: f64 = 1e-12;
const SAMPLES: usize = 32;
const MARGIN: f64 = 0.85;

/// `{ a, b, bulge }`: a line or an arc segment from `a` to `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcSeg {
    pub a: P2,
    pub b: P2,
    pub bulge: f64,
}

/// `{ x, y, b }`: a polyline vertex with the bulge of the segment that leaves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlinePt {
    pub x: f64,
    pub y: f64,
    pub b: f64,
}

/// `splineToArcs`' result.
#[derive(Clone, Debug, PartialEq)]
pub struct Arcs {
    pub segs: Vec<ArcSeg>,
    pub closed: bool,
    pub tol: f64,
    pub at_limit: bool,
}

/// `deviation`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deviation {
    pub max: f64,
    pub curve_to_arcs: f64,
    pub arcs_to_curve: f64,
}

fn dist(a: P2, b: P2) -> f64 {
    js::hypot(a.x - b.x, a.y - b.y)
}
fn unit(v: P2) -> Option<P2> {
    let l = js::hypot(v.x, v.y);
    if l > EPS { Some(P2::new(v.x / l, v.y / l)) } else { None }
}
fn cross(a: P2, b: P2) -> f64 {
    a.x * b.y - a.y * b.x
}
fn dot(a: P2, b: P2) -> f64 {
    a.x * b.x + a.y * b.y
}
fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn ctrl_of(e: &Obj) -> Vec<P2> {
    e.get("ctrl")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|q| P2::new(num(q.get("x")), num(q.get("y")))).collect())
        .unwrap_or_default()
}

/// Knot spans with some length.
fn spans(e: &Obj) -> Vec<(f64, f64)> {
    let knots: Vec<f64> = e.get("knots").and_then(Value::as_array).map(|a| a.iter().map(|k| num(Some(k))).collect()).unwrap_or_default();
    let p = num(e.get("degree"));
    let n = e.get("ctrl").and_then(Value::as_array).map_or(0, Vec::len);
    let mut out = Vec::new();
    if p.fract() != 0.0 || !(0.0..=1e6).contains(&p) {
        return out;
    }
    let p = p as usize;
    for i in p..n {
        if let (Some(a), Some(b)) = (knots.get(i), knots.get(i + 1))
            && b - a > EPS
        {
            out.push((*a, *b));
        }
    }
    out
}

/// `defaultTol(e)`: a tolerance when none is given (0.01 % of the spline's size, never below 1e-9).
pub fn default_tol(e: &Obj) -> f64 {
    let c = ctrl_of(e);
    let w = js::max_of(c.iter().map(|q| q.x)) - js::min_of(c.iter().map(|q| q.x));
    let h = js::max_of(c.iter().map(|q| q.y)) - js::min_of(c.iter().map(|q| q.y));
    let size = js::max(js::max(w, h), 1e-9);
    js::max(size * 1e-4, 1e-9)
}

/// Unit tangent of the curve at u, one-sided inside [lo, hi] (three-point formula): dir +1 looks forward, -1 backward.
fn tangent_at(e: &Obj, u: f64, dir: f64, h: f64) -> Option<P2> {
    let (f0, f1, f2) = (point_at(e, u), point_at(e, u + dir * h), point_at(e, u + dir * 2.0 * h));
    unit(P2::new(dir * (-3.0 * f0.x + 4.0 * f1.x - f2.x), dir * (-3.0 * f0.y + 4.0 * f1.y - f2.y)))
}

/// `bulgeOf`: the arc from `from` to `to` leaving along `tangent`: tan(theta/2), theta the angle from the tangent to the chord.
fn bulge_of(tangent: P2, from: P2, to: P2) -> Option<f64> {
    let c = P2::new(to.x - from.x, to.y - from.y);
    let th = cross(tangent, c).atan2(dot(tangent, c));
    if th.abs() > std::f64::consts::PI * 0.97 {
        return None;
    }
    let b = (th / 2.0).tan();
    Some(if b.abs() < 1e-10 { 0.0 } else { b })
}

/// `biarc(P0, T0, P1, T1)`: two arcs from P0 (unit tangent T0) to P1 (unit tangent T1), or None.
pub fn biarc(p0: P2, t0: P2, p1: P2, t1: P2) -> Option<[ArcSeg; 2]> {
    let v = P2::new(p1.x - p0.x, p1.y - p0.y);
    let vv = dot(v, v);
    if vv < EPS {
        return None;
    }
    let t = P2::new(t0.x + t1.x, t0.y + t1.y);
    let k = 1.0 - dot(t0, t1);
    let vt = dot(v, t);
    let d = if k < 1e-12 {
        if vt <= EPS {
            return None;
        }
        vv / (2.0 * vt)
    } else {
        let disc = vt * vt + 2.0 * k * vv;
        (-vt + disc.sqrt()) / (2.0 * k)
    };
    if !(d > 0.0) || !d.is_finite() {
        return None;
    }
    let q0 = P2::new(p0.x + d * t0.x, p0.y + d * t0.y);
    let q1 = P2::new(p1.x - d * t1.x, p1.y - d * t1.y);
    let j = P2::new((q0.x + q1.x) / 2.0, (q0.y + q1.y) / 2.0);
    let b1 = bulge_of(t0, p0, j)?;
    let b2r = bulge_of(P2::new(-t1.x, -t1.y), p1, j)?;
    Some([ArcSeg { a: p0, b: j, bulge: b1 }, ArcSeg { a: j, b: p1, bulge: -b2r }])
}

/// `distToSeg(p, a, b, bulge)`: distance from a point to a line or arc segment.
pub fn dist_to_seg(p: P2, a: P2, b: P2, bulge: f64) -> f64 {
    let (cx, cy) = (b.x - a.x, b.y - a.y);
    let l = js::hypot(cx, cy);
    if l < EPS {
        return dist(p, a);
    }
    if bulge.abs() < 1e-12 {
        let t = js::max(0.0, js::min(1.0, ((p.x - a.x) * cx + (p.y - a.y) * cy) / (l * l)));
        return js::hypot(p.x - (a.x + t * cx), p.y - (a.y + t * cy));
    }
    let th = 4.0 * bulge.atan();
    let r = (l / (2.0 * (th / 2.0).sin())).abs();
    let off = (l / 2.0) / (th / 2.0).tan();
    let ctr = P2::new((a.x + b.x) / 2.0 - (cy / l) * off, (a.y + b.y) / 2.0 + (cx / l) * off);
    let a0 = (a.y - ctr.y).atan2(a.x - ctr.x);
    let ap = (p.y - ctr.y).atan2(p.x - ctr.x);
    let tau = std::f64::consts::PI * 2.0;
    let norm = |x: f64| ((x % tau) + tau) % tau;
    let inside = if th > 0.0 { norm(ap - a0) <= th } else { norm(a0 - ap) <= -th };
    if inside { (dist(p, ctr) - r).abs() } else { js::min(dist(p, a), dist(p, b)) }
}

/// `segTangents(seg)`: `(start, end)` unit tangent directions.
pub fn seg_tangents(seg: &ArcSeg) -> (P2, P2) {
    let c = unit(P2::new(seg.b.x - seg.a.x, seg.b.y - seg.a.y)).unwrap_or(P2::new(1.0, 0.0));
    let th = 4.0 * seg.bulge.atan();
    let rot = |v: P2, a: f64| P2::new(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
    (rot(c, -th / 2.0), rot(c, th / 2.0))
}

struct Ctx<'a> {
    e: &'a Obj,
    eps: f64,
    max_depth: f64,
    segs: Vec<ArcSeg>,
    at_limit: bool,
}
impl Ctx<'_> {
    fn piece(&mut self, u0: f64, u1: f64, depth: f64) {
        let (a, b) = (point_at(self.e, u0), point_at(self.e, u1));
        let h = (u1 - u0) * 1e-5;
        let t0 = tangent_at(self.e, u0, 1.0, h);
        let t1 = tangent_at(self.e, u1, -1.0, h);
        let pair = match (t0, t1) {
            (Some(x), Some(y)) => biarc(a, x, b, y),
            _ => None,
        };
        if let Some(pair) = pair {
            let mut worst = 0.0f64;
            let mut i = 1;
            while i < SAMPLES && worst <= self.eps * MARGIN {
                let q = point_at(self.e, u0 + (u1 - u0) * i as f64 / SAMPLES as f64);
                let d = js::min(dist_to_seg(q, pair[0].a, pair[0].b, pair[0].bulge), dist_to_seg(q, pair[1].a, pair[1].b, pair[1].bulge));
                worst = js::max(worst, d);
                i += 1;
            }
            if worst <= self.eps * MARGIN {
                for s in pair {
                    if dist(s.a, s.b) > EPS {
                        self.segs.push(s);
                    }
                }
                return;
            }
        }
        if depth >= self.max_depth {
            self.at_limit = true;
            if dist(a, b) > EPS {
                self.segs.push(ArcSeg { a, b, bulge: 0.0 });
            }
            return;
        }
        let m = (u0 + u1) / 2.0;
        self.piece(u0, m, depth + 1.0);
        self.piece(m, u1, depth + 1.0);
    }
}

/// `splineToArcs(e, { tol, maxDepth })`: `tol` 0 (or less) takes [`default_tol`]; the JS's `maxDepth` default is 16.
pub fn spline_to_arcs(e: &Obj, tol: f64, max_depth: f64) -> Arcs {
    let closed = js::truthy(e.get("closed"));
    if !valid(e) {
        return Arcs { segs: Vec::new(), closed, tol: 0.0, at_limit: false };
    }
    let eps = if tol > 0.0 { tol } else { default_tol(e) };
    let mut c = Ctx { e, eps, max_depth, segs: Vec::new(), at_limit: false };
    for (a, b) in spans(e) {
        c.piece(a, b, 0.0);
    }
    for i in 1..c.segs.len() {
        c.segs[i].a = c.segs[i - 1].b;
    }
    Arcs { segs: c.segs, closed, tol: eps, at_limit: c.at_limit }
}

/// `segsToPts(segs, closed)`: the polyline vertices (poly entity `pts`).
pub fn segs_to_pts(segs: &[ArcSeg], closed: bool) -> Vec<PlinePt> {
    let Some(last_seg) = segs.last() else { return Vec::new() };
    let mut pts: Vec<PlinePt> = segs.iter().map(|s| PlinePt { x: s.a.x, y: s.a.y, b: s.bulge }).collect();
    let last = last_seg.b;
    let first = segs.first().map_or(last, |s| s.a);
    if !(closed && dist(last, first) < 1e-9) {
        pts.push(PlinePt { x: last.x, y: last.y, b: 0.0 });
    }
    pts
}

/// `deviation(e, segs)`: how far the arcs are from the curve and the curve from the arcs (dense samples).
pub fn deviation(e: &Obj, segs: &[ArcSeg]) -> Deviation {
    let (mut curve_to_arcs, mut arcs_to_curve) = (0.0f64, 0.0f64);
    let sp = spans(e);
    let mut dense: Vec<P2> = Vec::new();
    for (a, b) in &sp {
        for i in 0..=200 {
            dense.push(point_at(e, a + (b - a) * f64::from(i) / 200.0));
        }
    }
    for q in &dense {
        let mut m = f64::INFINITY;
        for s in segs {
            let d = dist_to_seg(*q, s.a, s.b, s.bulge);
            if d < m {
                m = d;
            }
        }
        if m > curve_to_arcs {
            curve_to_arcs = m;
        }
    }
    let mut us: Vec<f64> = Vec::new();
    let mut step = 0.0f64;
    for (a, b) in &sp {
        step = js::max(step, (b - a) / 200.0);
        for i in 0..=200 {
            us.push(a + (b - a) * f64::from(i) / 200.0);
        }
    }
    let (d0, d1) = domain(e);
    let dd = |p: P2| -> f64 {
        let (mut bi, mut bd) = (0usize, f64::INFINITY);
        for (i, q) in dense.iter().enumerate() {
            let d = dist(p, *q);
            if d < bd {
                bd = d;
                bi = i;
            }
        }
        let u = us.get(bi).copied().unwrap_or(f64::NAN);
        let (mut lo, mut hi) = (js::max(d0, u - step), js::min(d1, u + step));
        let f = |x: f64| dist(p, point_at(e, x));
        for _ in 0..60 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            if f(m1) < f(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        js::min(bd, f((lo + hi) / 2.0))
    };
    for s in segs {
        let l = dist(s.a, s.b);
        for i in 0..=64 {
            let f = f64::from(i) / 64.0;
            let p = if s.bulge.abs() < 1e-12 {
                P2::new(s.a.x + (s.b.x - s.a.x) * f, s.a.y + (s.b.y - s.a.y) * f)
            } else {
                let th = 4.0 * s.bulge.atan();
                let off = (l / 2.0) / (th / 2.0).tan();
                let (cy, cx) = (s.b.y - s.a.y, s.b.x - s.a.x);
                let ctr = P2::new((s.a.x + s.b.x) / 2.0 - (cy / l) * off, (s.a.y + s.b.y) / 2.0 + (cx / l) * off);
                let a0 = (s.a.y - ctr.y).atan2(s.a.x - ctr.x);
                let r = dist(s.a, ctr);
                P2::new(ctr.x + r * (a0 + th * f).cos(), ctr.y + r * (a0 + th * f).sin())
            };
            let d = dd(p);
            if d > arcs_to_curve {
                arcs_to_curve = d;
            }
        }
    }
    Deviation { max: js::max(curve_to_arcs, arcs_to_curve), curve_to_arcs, arcs_to_curve }
}
