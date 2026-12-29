//! lisp/curve.js (CadCraft 0.17.0, MW.173): the geometry behind LISP's curve functions, `vlax-curve-…`. A CadCraft object is a
//! parametric curve ([`curve_of`]); [`curve_call`] answers one function. The parameter of each kind is what routines count on:
//!
//! - line: 0 … its length · arc: its angle, start … end (end > start), radians · circle: 0 … 2π · ellipse: its own parameter angle
//! - polyline: the vertex number, 0 … segments, the fraction being the share of that segment's length · spline: its knot parameter
//!
//! Distances on ellipses and splines use the same chords as MEASURE and DIVIDE (the walker of `draft-small.js`). Points are world
//! coordinates; an object's elevation is its `z`. Objects are the JSON objects `Doc` holds ([`Obj`]); a spline has no typed form.

use crate::draft_small::walker;
use crate::edit::entity_area;
use crate::geom::{K, Prim, TAU, arc_range, ellipse_points, norm_angle, poly_prims_of, prim_length};
use crate::jsmath::{JsMath, hypot3};
use crate::spline;
use cc_cad::entity::{Entity, Geo, Obj};
use cc_cad::js;
use serde_json::Value;

/// The error text routines test for (`NOT_A_CURVE`).
pub const NOT_A_CURVE: &str = "Automation Error. Not applicable";

type P3 = [f64; 3];
fn nz(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}
fn pt3(x: f64, y: f64, z: f64) -> P3 {
    [nz(x), nz(y), nz(z)]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn dist(a: P3, b: P3) -> f64 {
    hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}
const ZERO: P3 = [0.0, 0.0, 0.0];

/// `lastAtOrBelow(list, v)`: index of the last entry of an ascending list that is <= v (0 when all are above).
fn last_at_or_below(list: &[f64], v: f64) -> usize {
    let (mut lo, mut hi) = (0usize, list.len().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if list.get(mid).is_some_and(|x| *x <= v) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// A nearest place: the parameter, the point and the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub t: f64,
    pub pt: P3,
    pub d: f64,
}

/// Distance ↔ parameter over chords (the walker's rule).
#[derive(Clone, Debug)]
struct ChordTable {
    ts: Vec<f64>,
    pts: Vec<(f64, f64)>,
    s: Vec<f64>,
    length: f64,
}
fn chord_table(ts: Vec<f64>, pts: Vec<(f64, f64)>) -> ChordTable {
    let mut s = vec![0.0];
    for i in 1..pts.len() {
        if let (Some(a), Some(b), Some(p)) = (pts.get(i), pts.get(i - 1), s.get(i - 1).copied()) {
            s.push(p + js::hypot(a.0 - b.0, a.1 - b.1));
        }
    }
    let last = ts.len().saturating_sub(1);
    let length = s.get(last).copied().unwrap_or(f64::NAN);
    ChordTable { ts, pts, s, length }
}
impl ChordTable {
    fn g(v: &[f64], i: usize) -> f64 {
        v.get(i).copied().unwrap_or(f64::NAN)
    }
    fn dist_at(&self, t: f64) -> f64 {
        let last = self.ts.len().saturating_sub(1);
        if t >= Self::g(&self.ts, last) {
            return Self::g(&self.s, last);
        }
        let i = last.saturating_sub(1).min(last_at_or_below(&self.ts, t));
        let d = Self::g(&self.ts, i + 1) - Self::g(&self.ts, i);
        let den = if d == 0.0 || d.is_nan() { 1.0 } else { d };
        Self::g(&self.s, i) + (Self::g(&self.s, i + 1) - Self::g(&self.s, i)) * clamp((t - Self::g(&self.ts, i)) / den, 0.0, 1.0)
    }
    fn param_at(&self, d: f64) -> f64 {
        let last = self.ts.len().saturating_sub(1);
        if d >= Self::g(&self.s, last) {
            return Self::g(&self.ts, last);
        }
        let i = last.saturating_sub(1).min(last_at_or_below(&self.s, d));
        let (s0, s1) = (Self::g(&self.s, i), Self::g(&self.s, i + 1));
        Self::g(&self.ts, i)
            + (Self::g(&self.ts, i + 1) - Self::g(&self.ts, i)) * if s1 > s0 { clamp((d - s0) / (s1 - s0), 0.0, 1.0) } else { 0.0 }
    }
    /// The nearest place on the chords themselves (where pointAtDist puts a spline's points): (distance, parameter).
    fn nearest(&self, q: P3, z: f64) -> Option<(f64, f64)> {
        let last = self.ts.len().saturating_sub(1);
        let mut best: Option<(f64, f64)> = None;
        for i in 0..last {
            let (Some(a), Some(b)) = (self.pts.get(i), self.pts.get(i + 1)) else { continue };
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            let u = if l2 > 0.0 { clamp(((q[0] - a.0) * dx + (q[1] - a.1) * dy) / l2, 0.0, 1.0) } else { 0.0 };
            let d = hypot3(a.0 + dx * u - q[0], a.1 + dy * u - q[1], z - q[2]);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, Self::g(&self.ts, i) + (Self::g(&self.ts, i + 1) - Self::g(&self.ts, i)) * u));
            }
        }
        best
    }
}

// the homogeneous spline form
type Hc = [f64; 3];
struct Hom {
    ctrl: Vec<Hc>,
    knots: Vec<f64>,
    p: usize,
}
fn de_boor(c: &Hom, u: f64) -> Hc {
    let n = c.ctrl.len();
    let p = c.p;
    let kn = |i: usize| c.knots.get(i).copied().unwrap_or(f64::NAN);
    let mut span = p;
    while span < n.saturating_sub(1) && u >= kn(span + 1) {
        span += 1;
    }
    let mut d: Vec<Hc> = (0..=p).map(|j| (span + j).checked_sub(p).and_then(|k| c.ctrl.get(k)).copied().unwrap_or([f64::NAN; 3])).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = span + j - p;
            let den = kn(i + p - r + 1) - kn(i);
            let a = if den == 0.0 { 0.0 } else { (u - kn(i)) / den };
            let (Some(prev), Some(cur)) = (d.get(j - 1).copied(), d.get(j).copied()) else { continue };
            if let Some(slot) = d.get_mut(j) {
                let mut o = [0.0; 3];
                for ((o, p), c) in o.iter_mut().zip(prev).zip(cur) {
                    *o = (1.0 - a) * p + a * c;
                }
                *slot = o;
            }
        }
    }
    d.get(p).copied().unwrap_or([f64::NAN; 3])
}
fn derived(c: &Hom) -> Option<Hom> {
    if c.p < 1 || c.ctrl.len() < 2 {
        return None;
    }
    let p = c.p;
    let mut q = Vec::new();
    for i in 0..c.ctrl.len() - 1 {
        let den = c.knots.get(i + p + 1).copied().unwrap_or(f64::NAN) - c.knots.get(i + 1).copied().unwrap_or(f64::NAN);
        let (a, b) = (c.ctrl.get(i).copied().unwrap_or([f64::NAN; 3]), c.ctrl.get(i + 1).copied().unwrap_or([f64::NAN; 3]));
        let mut r = [0.0; 3];
        for ((r, a), b) in r.iter_mut().zip(a).zip(b) {
            *r = if den == 0.0 { 0.0 } else { p as f64 * (b - a) / den };
        }
        q.push(r);
    }
    let kl = c.knots.len();
    Some(Hom { ctrl: q, knots: if kl >= 2 { c.knots.get(1..kl - 1).unwrap_or(&[]).to_vec() } else { vec![] }, p: p - 1 })
}

enum Kind {
    Line {
        a: P3,
        b: P3,
        u: P3,
        l: f64,
    },
    Round {
        cx: f64,
        cy: f64,
        r: f64,
        z: f64,
        full: bool,
    },
    Poly {
        segs: Vec<Prim>,
        len: Vec<f64>,
        s0: Vec<f64>,
        z: f64,
        ent: Entity,
    },
    Ellipse {
        u: [f64; 2],
        v: [f64; 2],
        cx: f64,
        cy: f64,
        z: f64,
        ma: f64,
        ratio: f64,
        table: ChordTable,
    },
    Spline {
        z: f64,
        h: Hom,
        h1: Option<Hom>,
        h2: Option<Hom>,
        table: ChordTable,
        us: Vec<f64>,
        ctrl_n: usize,
        degree: usize,
        knots: Vec<f64>,
        spline: Obj,
        walker_len: f64,
    },
}
/// A CadCraft object as a parametric curve.
pub struct Curve {
    pub t0: f64,
    pub t1: f64,
    pub length: f64,
    pub closed: bool,
    pub periodic: bool,
    kind: Kind,
}

fn num_of(o: &Obj, k: &str) -> f64 {
    match o.get(k) {
        None | Some(Value::Null) => f64::NAN,
        Some(v) => js::to_number(v),
    }
}
/// `a ?? b` of two keys as a number (None when both are absent or null).
fn nn_of(o: &Obj, k: &str) -> Option<f64> {
    match o.get(k) {
        None | Some(Value::Null) => None,
        Some(v) => Some(js::to_number(v)),
    }
}
/// `e.z || 0`
fn z_of(o: &Obj) -> f64 {
    let v = nn_of(o, "z").unwrap_or(0.0);
    if v == 0.0 || v.is_nan() { 0.0 } else { v }
}
fn from_obj(o: &Obj) -> Entity {
    Entity::from_value(&Value::Object(o.clone()))
}

fn line_curve(e: &Obj) -> Option<Curve> {
    let z = nn_of(e, "z").unwrap_or(0.0);
    let a = [num_of(e, "x1"), num_of(e, "y1"), nn_of(e, "z1").unwrap_or(z)];
    let b = [num_of(e, "x2"), num_of(e, "y2"), nn_of(e, "z2").unwrap_or(z)];
    let l = dist(a, b);
    let u = if l > 0.0 { [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l] } else { ZERO };
    Some(Curve { t0: 0.0, t1: l, length: l, closed: false, periodic: false, kind: Kind::Line { a, b, u, l } })
}
fn round_curve(e: &Obj, full: bool) -> Option<Curve> {
    let (t0, t1) = if full { (0.0, TAU) } else { arc_range(num_of(e, "a0"), num_of(e, "a1")) };
    let (cx, cy, r) = (num_of(e, "cx"), num_of(e, "cy"), num_of(e, "r"));
    Some(Curve { t0, t1, length: r * (t1 - t0), closed: full, periodic: full, kind: Kind::Round { cx, cy, r, z: z_of(e), full } })
}
fn poly_curve(e: &Obj) -> Option<Curve> {
    let ent = from_obj(e);
    let Geo::Poly(pl) = &ent.geo else { return None };
    if e.get("pts").and_then(Value::as_array).is_none_or(|a| a.len() < 2) {
        return None;
    }
    let _ = pl;
    let segs = poly_prims_of(&ent);
    let n = segs.len();
    let len: Vec<f64> = segs.iter().map(prim_length).collect();
    let mut s0 = vec![0.0];
    for i in 0..n {
        s0.push(s0.get(i).copied().unwrap_or(f64::NAN) + len.get(i).copied().unwrap_or(f64::NAN));
    }
    let l = s0.get(n).copied().unwrap_or(f64::NAN);
    let closed = js::truthy(e.get("closed"));
    Some(Curve { t0: 0.0, t1: n as f64, length: l, closed, periodic: false, kind: Kind::Poly { segs, len, s0, z: z_of(e), ent } })
}
fn ellipse_curve(e: &Obj) -> Option<Curve> {
    let (cx, cy, mx, my, ratio, et0, et1) =
        (num_of(e, "cx"), num_of(e, "cy"), num_of(e, "mx"), num_of(e, "my"), num_of(e, "ratio"), num_of(e, "t0"), num_of(e, "t1"));
    let ma = js::hypot(mx, my);
    if !(ma > 0.0) || !(ratio > 0.0) {
        return None;
    }
    let full = et1 - et0 >= TAU - 1e-9;
    let (t0, t1) = if full { (0.0, TAU) } else { arc_range(et0, et1) };
    let u = [mx, my];
    let v = [-my * ratio, mx * ratio];
    let chords = ellipse_points(&from_obj(e), 2880.0);
    let n = chords.len().saturating_sub(1);
    let ts: Vec<f64> = (0..chords.len()).map(|i| if i == n { t1 } else { t0 + (t1 - t0) * i as f64 / n as f64 }).collect();
    let table = chord_table(ts, chords.iter().map(|p| (p.x, p.y)).collect());
    Some(Curve {
        t0,
        t1,
        length: table.length,
        closed: full,
        periodic: full,
        kind: Kind::Ellipse { u, v, cx, cy, z: z_of(e), ma, ratio, table },
    })
}
fn spline_curve(e: &Obj) -> Option<Curve> {
    if !spline::valid(e) {
        return None;
    }
    let ent = from_obj(e);
    let w = walker(&ent)?;
    let (t0, t1) = spline::domain(e);
    let ctrl: Vec<(f64, f64)> = e
        .get("ctrl")?
        .as_array()?
        .iter()
        .map(|q| (q.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), q.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN)))
        .collect();
    let knots: Vec<f64> = e.get("knots")?.as_array()?.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
    let weights: Option<Vec<f64>> = e
        .get("weights")
        .filter(|v| js::truthy(Some(v)))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect());
    let degree = e.get("degree").and_then(Value::as_f64).filter(|d| *d >= 0.0 && d.fract() == 0.0)? as usize;
    let h = Hom {
        ctrl: ctrl
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let k = match &weights {
                    Some(w) => w.get(i).copied().unwrap_or(f64::NAN),
                    None => 1.0,
                };
                [q.0 * k, q.1 * k, k]
            })
            .collect(),
        knots: knots.clone(),
        p: degree,
    };
    let h1 = derived(&h);
    let h2 = h1.as_ref().and_then(derived);
    let (pts, us) = spline::sampled(e);
    let table = chord_table(us.clone(), pts.iter().map(|p| (p.x, p.y)).collect());
    let h = Hom { ctrl: h.ctrl, knots: h.knots, p: h.p };
    Some(Curve {
        t0,
        t1,
        length: w.len,
        closed: w.closed,
        periodic: js::truthy(e.get("periodic")),
        kind: Kind::Spline { z: z_of(e), h, h1, h2, table, us, ctrl_n: ctrl.len(), degree, knots, spline: e.clone(), walker_len: w.len },
    })
}

/// `curveOf(e)`: a CadCraft object as a parametric curve, or None when it is not one.
pub fn curve_of(e: &Obj) -> Option<Curve> {
    match e.get("type").and_then(Value::as_str)? {
        "line" => line_curve(e),
        "arc" => round_curve(e, false),
        "circle" => round_curve(e, true),
        "poly" => poly_curve(e),
        "ellipse" => ellipse_curve(e),
        "spline" => spline_curve(e),
        _ => None,
    }
}

fn derivs(h: &Hom, h1: &Option<Hom>, h2: &Option<Hom>, u: f64) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let hom = |c: &Option<Hom>| c.as_ref().map_or(ZERO, |c| de_boor(c, u));
    let a = de_boor(h, u);
    let (b, d) = (hom(h1), hom(h2));
    let c = [a[0] / a[2], a[1] / a[2]];
    let c1 = [(b[0] - b[2] * c[0]) / a[2], (b[1] - b[2] * c[1]) / a[2]];
    let c2 = [(d[0] - 2.0 * b[2] * c1[0] - d[2] * c[0]) / a[2], (d[1] - 2.0 * b[2] * c1[1] - d[2] * c[1]) / a[2]];
    (c, c1, c2)
}

impl Curve {
    /// The point at parameter `t`.
    pub fn point(&self, t: f64) -> P3 {
        match &self.kind {
            Kind::Line { a, u, .. } => pt3(a[0] + u[0] * t, a[1] + u[1] * t, a[2] + u[2] * t),
            Kind::Round { cx, cy, r, z, .. } => pt3(cx + r * t.jcos(), cy + r * t.jsin(), *z),
            Kind::Poly { segs, z, .. } => {
                let (i, u) = split(t, segs.len());
                poly_at(segs, i, u, *z)
            }
            Kind::Ellipse { u, v, cx, cy, z, .. } => {
                pt3(cx + u[0] * t.jcos() + v[0] * t.jsin(), cy + u[1] * t.jcos() + v[1] * t.jsin(), *z)
            }
            Kind::Spline { z, spline: e, .. } => {
                let q = spline::point_at(e, t);
                pt3(q.x, q.y, *z)
            }
        }
    }
    /// The first derivative at `t`.
    pub fn d1(&self, t: f64) -> P3 {
        match &self.kind {
            Kind::Line { u, .. } => pt3(u[0], u[1], u[2]),
            Kind::Round { r, .. } => pt3(-r * t.jsin(), r * t.jcos(), 0.0),
            Kind::Poly { segs, .. } => poly_deriv(segs, t, 1),
            Kind::Ellipse { u, v, .. } => pt3(-u[0] * t.jsin() + v[0] * t.jcos(), -u[1] * t.jsin() + v[1] * t.jcos(), 0.0),
            Kind::Spline { h, h1, h2, .. } => {
                let r = derivs(h, h1, h2, t).1;
                pt3(r[0], r[1], 0.0)
            }
        }
    }
    /// The second derivative at `t`.
    pub fn d2(&self, t: f64) -> P3 {
        match &self.kind {
            Kind::Line { .. } => ZERO,
            Kind::Round { r, .. } => pt3(-r * t.jcos(), -r * t.jsin(), 0.0),
            Kind::Poly { segs, .. } => poly_deriv(segs, t, 2),
            Kind::Ellipse { u, v, .. } => pt3(-u[0] * t.jcos() - v[0] * t.jsin(), -u[1] * t.jcos() - v[1] * t.jsin(), 0.0),
            Kind::Spline { h, h1, h2, .. } => {
                let r = derivs(h, h1, h2, t).2;
                pt3(r[0], r[1], 0.0)
            }
        }
    }
    /// The distance along the curve at parameter `t`.
    pub fn dist_at(&self, t: f64) -> f64 {
        match &self.kind {
            Kind::Line { .. } => t,
            Kind::Round { r, .. } => r * (t - self.t0),
            Kind::Poly { segs, len, s0, .. } => {
                let (i, u) = split(t, segs.len());
                ChordTable::g(s0, i) + ChordTable::g(len, i) * u
            }
            Kind::Ellipse { table, .. } => table.dist_at(t),
            Kind::Spline { table, walker_len, .. } => {
                if t >= self.t1 {
                    *walker_len
                } else {
                    table.dist_at(t)
                }
            }
        }
    }
    /// The parameter at distance `s`.
    pub fn param_at(&self, s: f64) -> f64 {
        match &self.kind {
            Kind::Line { .. } => s,
            Kind::Round { r, .. } => self.t0 + s / r,
            Kind::Poly { segs, len, s0, .. } => {
                let n = segs.len();
                let l = self.length;
                if s >= l {
                    return n as f64;
                }
                let mut i = n.saturating_sub(1).min(last_at_or_below(s0, s));
                while i + 1 < n && !(ChordTable::g(len, i) > 0.0) {
                    i += 1;
                }
                let li = ChordTable::g(len, i);
                let t = i as f64 + if li > 0.0 { (s - ChordTable::g(s0, i)) / li } else { 0.0 };
                if (t - js::round(t)).abs() < 1e-12 { js::round(t) } else { t }
            }
            Kind::Ellipse { table, .. } => table.param_at(s),
            Kind::Spline { table, walker_len, .. } => {
                if s >= *walker_len {
                    self.t1
                } else {
                    table.param_at(s)
                }
            }
        }
    }
    /// `pointAtDist` where the kind has one of its own (a spline: exactly where MEASURE puts its mark).
    pub fn point_at_dist(&self, s: f64, e: &Obj) -> Option<P3> {
        match &self.kind {
            Kind::Spline { z, .. } => {
                let w = walker(&from_obj(e))?;
                let q = w.at(s);
                Some(pt3(q.x, q.y, *z))
            }
            _ => None,
        }
    }
    /// The area the curve encloses (closed in a straight line when open).
    pub fn area(&self) -> f64 {
        match &self.kind {
            Kind::Line { .. } => 0.0,
            Kind::Round { r, full, .. } => {
                let (t0, t1) = (self.t0, self.t1);
                if *full { std::f64::consts::PI * r * r } else { r * r * ((t1 - t0) - (t1 - t0).jsin()) / 2.0 }
            }
            Kind::Poly { ent, .. } => {
                let Geo::Poly(pl) = &ent.geo else { return 0.0 };
                let Some(o) = pl.pts.first() else { return 0.0 };
                let (ox, oy) = (o.x, o.y);
                let mut shifted = ent.clone();
                if let Geo::Poly(p2) = &mut shifted.geo {
                    for q in &mut p2.pts {
                        q.x -= ox;
                        q.y -= oy;
                    }
                }
                entity_area(&shifted).map_or(0.0, |a| a.0)
            }
            Kind::Ellipse { ma, ratio, .. } => ma * ma * ratio * ((self.t1 - self.t0) - (self.t1 - self.t0).jsin()) / 2.0,
            Kind::Spline { h, h1, h2, ctrl_n, degree, knots, .. } => {
                const GX: [f64; 4] = [0.1834346424956498, 0.525_532_409_916_329, 0.7966664774136267, 0.9602898564975363];
                const GW: [f64; 4] = [0.362_683_783_378_362, 0.3137066458778873, 0.2223810344533745, 0.1012285362903763];
                let o = derivs(h, h1, h2, self.t0).0;
                let mut sum = 0.0;
                for i in *degree..*ctrl_n {
                    let (k0, k1) = (ChordTable::g(knots, i), ChordTable::g(knots, i + 1));
                    if !(k1 > k0) {
                        continue;
                    }
                    for part in 0..4 {
                        let hh = (k1 - k0) / 8.0;
                        let mid = k0 + (k1 - k0) * (f64::from(part) + 0.5) / 4.0;
                        for g in 0..4 {
                            for sign in [-1.0, 1.0] {
                                let r = derivs(h, h1, h2, mid + sign * hh * GX.get(g).copied().unwrap_or(0.0));
                                sum += GW.get(g).copied().unwrap_or(0.0) * hh * ((r.0[0] - o[0]) * r.1[1] - (r.0[1] - o[1]) * r.1[0]);
                            }
                        }
                    }
                }
                (sum / 2.0).abs()
            }
        }
    }
    /// The nearest place to `q` (`extend`: past the ends of an open curve).
    pub fn closest(&self, q: P3, extend: bool) -> Hit {
        match &self.kind {
            Kind::Line { a, u, l, .. } => {
                let mut t = dot(sub(q, *a), *u);
                if !extend {
                    t = clamp(t, 0.0, *l);
                }
                let pt = self.point(t);
                Hit { t, pt, d: dist(pt, q) }
            }
            Kind::Round { cx, cy, full, .. } => {
                let (dx, dy) = (q[0] - cx, q[1] - cy);
                let (t0, t1) = (self.t0, self.t1);
                let mut t = if dx == 0.0 && dy == 0.0 { t0 } else { t0 + norm_angle(dy.jatan2(dx) - t0) };
                if *full && TAU - t < 1e-12 {
                    t = 0.0;
                }
                if !extend && !*full && t > t1 {
                    t = if dist(self.point(t0), q) <= dist(self.point(t1), q) { t0 } else { t1 };
                }
                let pt = self.point(t);
                Hit { t, pt, d: dist(pt, q) }
            }
            Kind::Poly { segs, .. } => {
                let n = segs.len();
                let closed = self.closed;
                let mut best: Option<Hit> = None;
                for i in 0..n {
                    let c = self.nearest_on(i, q, extend && !closed && i == 0, extend && !closed && i + 1 == n);
                    if best.is_none_or(|b| c.d < b.d - 1e-12 * (1.0 + b.d)) {
                        best = Some(c);
                    }
                }
                best.unwrap_or(Hit { t: f64::NAN, pt: [f64::NAN; 3], d: f64::NAN })
            }
            Kind::Ellipse { table, .. } => {
                let (t0, t1) = (self.t0, self.t1);
                let (lo, hi) = if extend { (t0, t0 + TAU) } else { (t0, t1) };
                let m = js::max(16.0, (180.0 * (hi - lo) / TAU).ceil());
                let ts: Vec<f64> = (0..=m as usize).map(|i| if i as f64 == m { hi } else { lo + (hi - lo) * i as f64 / m }).collect();
                let _ = table;
                let r = nearest_smooth(self, q, &ts);
                if self.closed && (t1 - r.t) < 1e-9 {
                    let p0 = self.point(t0);
                    return Hit { t: t0, pt: p0, d: dist(p0, q) };
                }
                r
            }
            Kind::Spline { us, .. } => nearest_smooth(self, q, us),
        }
    }
    /// The nearest place on segment `i`; `back` / `on` let it run past its start / end.
    fn nearest_on(&self, i: usize, q: P3, back: bool, on: bool) -> Hit {
        let Kind::Poly { segs, z, .. } = &self.kind else { return Hit { t: f64::NAN, pt: [f64::NAN; 3], d: f64::NAN } };
        let Some(p) = segs.get(i) else { return Hit { t: f64::NAN, pt: [f64::NAN; 3], d: f64::NAN } };
        let mut u;
        if p.k == K::L {
            let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
            let l2 = dx * dx + dy * dy;
            u = if l2 > 0.0 { ((q[0] - p.x1) * dx + (q[1] - p.y1) * dy) / l2 } else { 0.0 };
            if !back && u < 0.0 {
                u = 0.0;
            }
            if !on && u > 1.0 {
                u = 1.0;
            }
        } else {
            let sweep = p.a1 - p.a0;
            let ang = (q[1] - p.cy).jatan2(q[0] - p.cx);
            let mut k = norm_angle(if p.rev == Some(true) { p.a1 - ang } else { ang - p.a0 });
            if TAU - k < 1e-12 {
                k = 0.0;
            }
            u = k / sweep;
            if u > 1.0 {
                let before = u - TAU / sweep;
                if back && !on {
                    u = before;
                } else if !back && !on {
                    u = if dist(poly_at(segs, i, 0.0, *z), q) <= dist(poly_at(segs, i, 1.0, *z), q) { 0.0 } else { 1.0 };
                } else if back && on {
                    u = if before.abs() < u - 1.0 { before } else { u };
                }
            }
        }
        let pt = poly_at(segs, i, u, *z);
        Hit { t: i as f64 + u, pt, d: dist(pt, q) }
    }
    fn sloped(&self) -> bool {
        matches!(&self.kind, Kind::Line { a, b, .. } if a[2] != b[2])
    }
    fn is_spline(&self) -> bool {
        matches!(&self.kind, Kind::Spline { .. })
    }
}

fn split(t: f64, n: usize) -> (usize, f64) {
    let hi = n.saturating_sub(1) as f64;
    let i = js::min(hi, js::max(0.0, t.floor()));
    (i as usize, t - i)
}
fn poly_at(segs: &[Prim], i: usize, u: f64, z: f64) -> P3 {
    let Some(p) = segs.get(i) else { return [f64::NAN; 3] };
    if p.k == K::L {
        return pt3(p.x1 + (p.x2 - p.x1) * u, p.y1 + (p.y2 - p.y1) * u, z);
    }
    let a = if p.rev == Some(true) { p.a1 - (p.a1 - p.a0) * u } else { p.a0 + (p.a1 - p.a0) * u };
    pt3(p.cx + p.r * a.jcos(), p.cy + p.r * a.jsin(), z)
}
fn poly_deriv(segs: &[Prim], t: f64, order: u8) -> P3 {
    let (i, u) = split(t, segs.len());
    let Some(p) = segs.get(i) else { return [f64::NAN; 3] };
    if p.k == K::L {
        return if order == 1 { pt3(p.x2 - p.x1, p.y2 - p.y1, 0.0) } else { ZERO };
    }
    let rev = p.rev == Some(true);
    let w = (if rev { -1.0 } else { 1.0 }) * (p.a1 - p.a0);
    let a = (if rev { p.a1 } else { p.a0 }) + w * u;
    if order == 1 { pt3(-p.r * w * a.jsin(), p.r * w * a.jcos(), 0.0) } else { pt3(-p.r * w * w * a.jcos(), -p.r * w * w * a.jsin(), 0.0) }
}

/// `nearestSmooth(c, q, ts)`: the nearest place of a smooth curve: every dip of the sampled distances, refined to full precision.
fn nearest_smooth(c: &Curve, q: P3, ts: &[f64]) -> Hit {
    let f = |t: f64| {
        let d = sub(c.point(t), q);
        dot(d, d)
    };
    let tv = |i: usize| ts.get(i).copied().unwrap_or(f64::NAN);
    let v: Vec<f64> = ts.iter().map(|t| f(*t)).collect();
    let vv = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    let mut best = (tv(0), vv(0));
    let gold = (5f64.sqrt() - 1.0) / 2.0;
    let n = ts.len();
    for i in 0..n {
        if vv(i) < best.1 {
            best = (tv(i), vv(i));
        }
        if (i > 0 && vv(i) > vv(i - 1)) || (i + 1 < n && vv(i) > vv(i + 1)) {
            continue;
        }
        let lo = tv(i.saturating_sub(1));
        let hi = tv((i + 1).min(n - 1));
        let (mut a, mut b) = (lo, hi);
        let mut k = 0;
        while k < 48 && b - a > 0.0 {
            let x1 = b - gold * (b - a);
            let x2 = a + gold * (b - a);
            if f(x1) <= f(x2) {
                b = x2;
            } else {
                a = x1;
            }
            k += 1;
        }
        let mut t = (a + b) / 2.0;
        let g = |x: f64| dot(sub(c.point(x), q), c.d1(x));
        for _ in 0..8 {
            let d1 = c.d1(t);
            let h = dot(d1, d1) + dot(sub(c.point(t), q), c.d2(t));
            let g0 = g(t);
            if !(h.abs() > 0.0) || g0 == 0.0 {
                break;
            }
            let next = clamp(t - g0 / h, lo, hi);
            if !(g(next).abs() < g0.abs()) {
                break;
            }
            t = next;
        }
        for x in [t, lo, hi] {
            let fx = f(x);
            if fx < best.1 {
                best = (x, fx);
            }
        }
    }
    Hit { t: best.0, pt: c.point(best.0), d: best.1.sqrt() }
}

/// How close a given point has to be to count as on the curve.
fn on_tolerance(c: &Curve) -> f64 {
    let a = c.point(c.t0);
    let mag = js::max_of([1.0, a[0].abs(), a[1].abs(), a[2].abs()]);
    1e-9 * js::max(1.0, c.length) + 1e-12 * mag
}
fn param_of_point(c: &Curve, q: P3) -> Option<f64> {
    let tol = on_tolerance(c);
    let r = c.closest(q, false);
    let chord = match &c.kind {
        Kind::Spline { table, z, .. } => table.nearest(q, *z),
        _ => None,
    };
    if let Some((cd, ct)) = chord
        && cd <= tol
        && cd < r.d
    {
        return Some(ct);
    }
    if !(r.d <= tol) {
        return None;
    }
    if c.closed && dist(c.point(c.t0), q) <= tol {
        return Some(c.t0);
    }
    Some(r.t)
}
/// The parameter, brought onto the range when it is only rounding outside it; None when it is outside.
fn in_range(c: &Curve, t: f64) -> Option<f64> {
    let eps = 1e-9 * js::max(1.0, js::max(c.t0.abs(), c.t1.abs()));
    (t >= c.t0 - eps && t <= c.t1 + eps).then(|| clamp(t, c.t0, c.t1))
}
fn in_length(c: &Curve, s: f64) -> Option<f64> {
    let eps = 1e-9 * js::max(1.0, c.length);
    (s >= -eps && s <= c.length + eps).then(|| clamp(s, 0.0, c.length))
}
/// Closest point seen along `dir`: the point is carried along it onto the curve's plane first.
fn closest_along(c: &Curve, q: P3, dir: P3, extend: bool) -> Option<P3> {
    let l = hypot3(dir[0], dir[1], dir[2]);
    if !(l > 0.0) {
        return None;
    }
    let n = [dir[0] / l, dir[1] / l, dir[2] / l];
    if c.sloped() {
        let Kind::Line { a, b, .. } = &c.kind else { return None };
        let flat = |v: P3| {
            let k = dot(v, n);
            [v[0] - n[0] * k, v[1] - n[1] * k, v[2] - n[2] * k]
        };
        let u = flat(sub(*b, *a));
        let l2 = dot(u, u);
        let mut k = if l2 > 0.0 { dot(flat(sub(q, *a)), u) / l2 } else { 0.0 };
        if !extend {
            k = clamp(k, 0.0, 1.0);
        }
        return Some(pt3(a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k));
    }
    let z = c.point(c.t0)[2];
    if n[2].abs() < 1e-12 {
        return None;
    }
    let k = (z - q[2]) / n[2];
    Some(c.closest([q[0] + n[0] * k, q[1] + n[1] * k, z], extend).pt)
}
fn point3(v: Option<&Value>) -> Option<P3> {
    let a = v?.as_array()?;
    if !(a.len() == 2 || a.len() == 3) {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, x) in a.iter().enumerate() {
        let f = x.as_f64().filter(|f| f.is_finite())?;
        if let Some(s) = out.get_mut(i) {
            *s = f;
        }
    }
    Some(out)
}

/// What [`curve_call`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Num(f64),
    Point(P3),
    Bool(bool),
    /// LISP nil
    Nil,
    Error(&'static str),
}

/// `curveCall(e, op, args)`: one `vlax-curve-` function on object `e`. `op` is the name after "vlax-curve-" in capitals
/// (GETPOINTATDIST …); `args` are the values after the object (numbers, points `[x, y, z]`, a flag).
pub fn curve_call(e: &Obj, op: &str, args: &[Value]) -> Answer {
    let Some(c) = curve_of(e) else { return Answer::Error(NOT_A_CURVE) };
    let (a, b, x) = (args.first(), args.get(1), args.get(2));
    let num = a.and_then(Value::as_f64).filter(|n| n.is_finite());
    let at_param = |f: &dyn Fn(f64) -> Answer| match num.and_then(|n| in_range(&c, n)) {
        Some(t) => f(t),
        None => Answer::Nil,
    };
    let at_dist = |f: &dyn Fn(f64) -> Answer| match num.and_then(|n| in_length(&c, n)) {
        Some(s) => f(s),
        None => Answer::Nil,
    };
    let at_point = |f: &dyn Fn(f64) -> Answer| match point3(a).and_then(|q| param_of_point(&c, q)) {
        Some(t) => f(t),
        None => Answer::Nil,
    };
    match op {
        "GETSTARTPARAM" => Answer::Num(c.t0),
        "GETENDPARAM" => Answer::Num(c.t1),
        "GETSTARTPOINT" => Answer::Point(c.point(c.t0)),
        "GETENDPOINT" => Answer::Point(c.point(c.t1)),
        "GETPOINTATPARAM" => at_param(&|t| Answer::Point(c.point(t))),
        "GETPARAMATPOINT" => at_point(&Answer::Num),
        "GETPOINTATDIST" => at_dist(&|s| {
            Answer::Point(if c.is_spline() {
                c.point_at_dist(s, e).unwrap_or_else(|| c.point(c.param_at(s)))
            } else {
                c.point(c.param_at(s))
            })
        }),
        "GETDISTATPOINT" => at_point(&|t| Answer::Num(c.dist_at(t))),
        "GETDISTATPARAM" => at_param(&|t| Answer::Num(c.dist_at(t))),
        "GETPARAMATDIST" => at_dist(&|s| Answer::Num(c.param_at(s))),
        "GETFIRSTDERIV" => at_param(&|t| Answer::Point(c.d1(t))),
        "GETSECONDDERIV" => at_param(&|t| Answer::Point(c.d2(t))),
        "GETCLOSESTPOINTTO" => point3(a).map_or(Answer::Nil, |q| Answer::Point(c.closest(q, js::truthy(b)).pt)),
        "GETCLOSESTPOINTTOPROJECTION" => match (point3(a), point3(b)) {
            (Some(q), Some(n)) => closest_along(&c, q, n, js::truthy(x)).map_or(Answer::Nil, Answer::Point),
            _ => Answer::Nil,
        },
        "GETAREA" => Answer::Num(c.area()),
        "ISCLOSED" => Answer::Bool(c.closed),
        "ISPERIODIC" => Answer::Bool(c.periodic),
        "ISPLANAR" => Answer::Bool(true),
        _ => Answer::Error(NOT_A_CURVE),
    }
}
