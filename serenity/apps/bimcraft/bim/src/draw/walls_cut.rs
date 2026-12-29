//! walls/cut.js — the Cut recipes of the wall tool (0.9 WT.4): a wall `{ a, b, bulge, t }` in, the parts out; the host writes them.
//! Host-free: no model. Curved walls are split along their arc (each part keeps the same circle, its bulge for its own turn).
//!
//! splitAt, deleteSegment, crossingAt, station, canRejoin, openingsAfter, wallLength, MIN_PART. Errors: `walls.err.cutend` (a cut within
//! [`MIN_PART`] of an end), `walls.err.cutgap` (a gap that leaves less than that), `walls.err.small`, `walls.err.all`.

use crate::draw::m::{self, V2};

/// The one error of the wall library: a catalog key, with the hold that broke (hold.js) or the radius (curve-fit.js) when it names one.
#[derive(Clone, Debug, PartialEq)]
pub struct WallsErr {
    pub key: String,
    /// `err.hold`: the stored hold the change would break (`null` for none)
    pub hold: Option<serde_json::Value>,
    /// `err.r`: the radius, mm
    pub r: Option<f64>,
}
impl WallsErr {
    pub fn key(key: &str) -> WallsErr {
        WallsErr { key: key.to_string(), hold: None, r: None }
    }
}
impl std::fmt::Display for WallsErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.key)
    }
}
impl From<crate::api::JsErr> for WallsErr {
    fn from(e: crate::api::JsErr) -> WallsErr {
        WallsErr::key(&e.0)
    }
}
impl From<WallsErr> for crate::api::JsErr {
    fn from(e: WallsErr) -> crate::api::JsErr {
        crate::api::JsErr(e.key)
    }
}

pub const MIN_PART: f64 = 50.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;

fn fail<T>(key: &str) -> Result<T, WallsErr> {
    Err(WallsErr::key(key))
}
/// JS truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
/// `x || 0`
fn or0(x: f64) -> f64 {
    if truthy(x) { x } else { 0.0 }
}

/// A wall as the recipes read it.
#[derive(Clone, Debug, PartialEq)]
pub struct CutWall {
    pub guid: String,
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
    pub t: f64,
    pub type_key: Option<String>,
    /// `wall.joinOff` as `(a, b)`
    pub join_off: (bool, bool),
}
impl CutWall {
    pub fn new(guid: &str, a: V2, b: V2, bulge: f64, t: f64) -> CutWall {
        CutWall { guid: guid.to_string(), a, b, bulge, t, type_key: None, join_off: (false, false) }
    }
}
/// A part of a cut wall (`{ a, b, bulge, keep, joinOff }`).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
    pub keep: bool,
    pub join_off: (bool, bool),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub parts: Vec<Part>,
    pub cut: [f64; 2],
}
/// `{ a, b, bulge }` of a wall made again.
#[derive(Clone, Debug, PartialEq)]
pub struct Rejoined {
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
}
/// The circle of a curved wall (`arcOf`).
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    pub c: V2,
    pub r: f64,
    pub theta: f64,
    pub sg: f64,
    pub a0: f64,
    pub len: f64,
}

/// `arcOf(a, b, bulge)`: the circle of a curved wall (null when straight).
pub fn arc_of(a: V2, b: V2, bulge: f64) -> Option<Arc> {
    let bg = or0(bulge);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let c = m::hypot(dx, dy);
    if !(bg.abs() > 1e-9) || c < 1e-9 {
        return None;
    }
    let theta = 4.0 * m::atan(bg);
    let nl = [-dy / c, dx / c];
    let h = bg * c / 2.0;
    let mid_p = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let mid = [mid_p[0] - nl[0] * h, mid_p[1] - nl[1] * h];
    let r = ((c / 2.0).powi(2) + h * h) / (2.0 * h.abs());
    let sg = m::sign(theta);
    let cc = [mid[0] + nl[0] * r * sg, mid[1] + nl[1] * r * sg];
    Some(Arc { c: cc, r, theta, sg, a0: m::atan2(a[1] - cc[1], a[0] - cc[0]), len: r * theta.abs() })
}
/// `wallLength(w)`
pub fn wall_length(a: V2, b: V2, bulge: f64) -> f64 {
    match arc_of(a, b, bulge) {
        Some(k) => k.len,
        None => m::dist(a, b),
    }
}

/// The point s mm along the wall (`along(w).at`), and a part from s0 to s1.
struct Along {
    l: f64,
    k: Option<Arc>,
    a: V2,
    u: V2,
}
impl Along {
    fn of(a: V2, b: V2, bulge: f64) -> Along {
        match arc_of(a, b, bulge) {
            None => {
                let l = m::dist(a, b);
                Along { l, k: None, a, u: [(b[0] - a[0]) / l, (b[1] - a[1]) / l] }
            }
            Some(k) => Along { l: k.len, k: Some(k), a, u: [0.0, 0.0] },
        }
    }
    fn at(&self, s: f64) -> V2 {
        match &self.k {
            None => [self.a[0] + self.u[0] * s, self.a[1] + self.u[1] * s],
            Some(k) => {
                let f = k.a0 + k.sg * s / k.r;
                [k.c[0] + k.r * m::cos(f), k.c[1] + k.r * m::sin(f)]
            }
        }
    }
    /// `{ a, b, bulge }` of the stretch s0..s1
    fn part(&self, s0: f64, s1: f64) -> (V2, V2, f64) {
        match &self.k {
            None => (self.at(s0), self.at(s1), 0.0),
            Some(k) => (self.at(s0), self.at(s1), m::tan(k.sg * (s1 - s0) / k.r / 4.0)),
        }
    }
}

/// `{ s, off }` of `station`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub s: f64,
    pub off: f64,
}
/// `station(wall, p)`: how far along the wall the point p is (mm from a), and how far off it.
pub fn station(a: V2, b: V2, bulge: f64, p: V2) -> Station {
    match arc_of(a, b, bulge) {
        None => {
            let l = m::dist(a, b);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let r = m::sub(p, a);
            Station { s: m::dot(r, u), off: m::cross(u, r) }
        }
        Some(k) => {
            let mut d = (m::atan2(p[1] - k.c[1], p[0] - k.c[0]) - k.a0) * k.sg;
            d = ((d % TAU) + TAU) % TAU;
            if d > k.theta.abs() + (TAU - k.theta.abs()) / 2.0 {
                d -= TAU;
            }
            Station { s: k.r * d, off: (k.r - m::dist(p, k.c)) * k.sg }
        }
    }
}

/// `splitAt(wall, s, { gap, free })`: cut at s mm along the wall (from a).
pub fn split_at(wall: &CutWall, s: f64, gap: f64, free: bool) -> Result<Cut, WallsErr> {
    let g = Along::of(wall.a, wall.b, wall.bulge);
    let l = g.l;
    let half = m::max(0.0, gap) / 2.0;
    let (s0, s1) = (s - half, s + half);
    let inside = s > MIN_PART && s < l - MIN_PART;
    if !inside {
        return fail("walls.err.cutend");
    }
    if s0 < MIN_PART || s1 > l - MIN_PART {
        return fail("walls.err.cutgap");
    }
    let nogap = !truthy(gap);
    let (fa, fb, fbulge) = g.part(0.0, s0);
    let first = Part { a: fa, b: fb, bulge: fbulge, keep: true, join_off: (wall.join_off.0, free && nogap) };
    let (sa, sb, sbulge) = g.part(s1, l);
    let second = Part { a: sa, b: sb, bulge: sbulge, keep: false, join_off: (free && nogap, wall.join_off.1) };
    Ok(Cut { parts: vec![first, second], cut: [s0, s1] })
}

/// `deleteSegment(wall, s0, s1)`: remove the piece between s0 and s1 (one or two parts left; none is refused).
pub fn delete_segment(wall: &CutWall, s0: f64, s1: f64) -> Result<Cut, WallsErr> {
    let g = Along::of(wall.a, wall.b, wall.bulge);
    let l = g.l;
    let mut lo = m::max(0.0, m::min(s0, s1));
    let mut hi = m::min(l, m::max(s0, s1));
    if lo < MIN_PART {
        lo = 0.0;
    }
    if hi > l - MIN_PART {
        hi = l;
    }
    let small = hi - lo < 1.0;
    if small {
        return fail("walls.err.small");
    }
    if lo == 0.0 && hi == l {
        return fail("walls.err.all");
    }
    let mut parts: Vec<Part> = Vec::new();
    if lo > 0.0 {
        let (a, b, bulge) = g.part(0.0, lo);
        parts.push(Part { a, b, bulge, keep: true, join_off: (wall.join_off.0, false) });
    }
    if hi < l {
        let (a, b, bulge) = g.part(hi, l);
        let keep = parts.is_empty();
        parts.push(Part { a, b, bulge, keep, join_off: (false, wall.join_off.1) });
    }
    Ok(Cut { parts, cut: [lo, hi] })
}

/// `crossingAt(wall, other)`: where another wall's centre line crosses this one → s along this wall (None when it does not).
pub fn crossing_at(wall: &CutWall, other: &CutWall) -> Option<f64> {
    if truthy(wall.bulge) || truthy(other.bulge) {
        return None;
    }
    let r = m::sub(wall.b, wall.a);
    let q = m::sub(other.b, other.a);
    let den = m::cross(r, q);
    if den.abs() < 1e-9 * m::len(r) * m::len(q) {
        return None;
    }
    let d = m::sub(other.a, wall.a);
    let t = m::cross(d, q) / den;
    let u = m::cross(d, r) / den;
    let lq = m::len(q);
    let slack = or0(other.t) / 2.0 / lq;
    if u < -slack || u > 1.0 + slack || t <= 0.0 || t >= 1.0 {
        return None;
    }
    Some(t * m::len(r))
}

/// `canRejoin(w1, w2, { tol, maxGap })`: two parts of one wall: in line, same type, ends meeting or a gap between them → the one wall.
pub fn can_rejoin(w1: &CutWall, w2: &CutWall, tol: f64, max_gap: f64) -> Option<Rejoined> {
    let same_key = match (&w1.type_key, &w2.type_key) {
        (Some(x), Some(y)) if !x.is_empty() && !y.is_empty() => x == y,
        _ => true,
    };
    if w1.guid == w2.guid || !same_key || (or0(w1.t) - or0(w2.t)).abs() > 0.5 {
        return None;
    }
    if truthy(w1.bulge) || truthy(w2.bulge) {
        let k1 = arc_of(w1.a, w1.b, w1.bulge)?;
        let k2 = arc_of(w2.a, w2.b, w2.bulge)?;
        if m::dist(k1.c, k2.c) > tol || (k1.r - k2.r).abs() > tol || k1.sg != k2.sg {
            return None;
        }
        let ang = |from: V2, to: V2| -> f64 {
            let f = (m::atan2(to[1] - k1.c[1], to[0] - k1.c[0]) - m::atan2(from[1] - k1.c[1], from[0] - k1.c[0])) * k1.sg;
            ((f % TAU) + TAU) % TAU
        };
        // the order going round the way they turn: p, then q after p's end
        let (p, q, kp) = if ang(w1.a, w2.a) >= k1.theta.abs() - 1e-6 { (w1, w2, k1) } else { (w2, w1, k2) };
        let th = ang(p.a, q.b);
        if th < kp.theta.abs() || th > 1.5 * std::f64::consts::PI + 1e-9 || ang(p.b, q.a) * k1.r > max_gap {
            return None;
        }
        return Some(Rejoined { a: p.a, b: q.b, bulge: m::tan(k1.sg * th / 4.0) });
    }
    let u = m::sub(w1.b, w1.a);
    let l = m::len(u);
    let e = [u[0] / l, u[1] / l];
    let off = |p: V2| m::cross(e, m::sub(p, w1.a)).abs();
    if off(w2.a) > tol || off(w2.b) > tol {
        return None;
    }
    if m::cross(e, m::sub(w2.b, w2.a)).abs() > tol {
        return None;
    }
    let s = |p: V2| m::dot(m::sub(p, w1.a), e);
    let mut ends: Vec<(f64, V2)> = vec![(0.0, w1.a), (l, w1.b), (s(w2.a), w2.a), (s(w2.b), w2.b)];
    ends.sort_by(|x, y| (x.0 - y.0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    // the gap between them (or their overlap) no longer than maxGap
    let mut s2 = [s(w2.a), s(w2.b)];
    s2.sort_by(|x, y| (x - y).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let gap_len = if s2[0] >= l {
        s2[0] - l
    } else if s2[1] <= 0.0 {
        -s2[1]
    } else {
        0.0
    };
    if gap_len > max_gap {
        return None;
    }
    // keep w1's direction
    Some(Rejoined { a: ends[0].1, b: ends[3].1, bulge: 0.0 })
}

/// An opening as `openingsAfter` reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct CutOpening {
    pub guid: String,
    pub offset: f64,
    pub width: f64,
}
/// What `openingsAfter` answers: the doors that stay, those that move (with their new offset) and those the cut passes through.
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    pub stay: Vec<String>,
    pub moved: Vec<(String, f64)>,
    pub cut: Vec<String>,
}
/// `openingsAfter(openings, cut)`
pub fn openings_after(openings: &[CutOpening], cut: [f64; 2]) -> After {
    let [s0, s1] = cut;
    let mut out = After { stay: vec![], moved: vec![], cut: vec![] };
    for o in openings {
        let (o0, o1) = (o.offset, o.offset + o.width);
        if o1 <= s0 + 0.5 {
            out.stay.push(o.guid.clone());
        } else if o0 >= s1 - 0.5 {
            out.moved.push((o.guid.clone(), o0 - s1));
        } else {
            out.cut.push(o.guid.clone());
        }
    }
    out
}
