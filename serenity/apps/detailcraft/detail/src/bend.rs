//! bend.js — a plate bent on a press brake. No DOM. Millimeters, degrees in the model.
//!
//! A rectangular plate member keeps its line from start to end: that is the flat plate, as cut (its length the flat length,
//! measured on the line at mid-thickness). `member.bends = [{ at, angle, r }]`, up to `MAX_BENDS`, each across the full width:
//!   at     where the bend line is along the flat plate (mm from the start): the middle of the bend
//!   angle  how far the plate past it turns (degrees, 1 to 179, signed): + toward the plate's +v face, − toward its −v face
//!   r      the inside radius (mm, 0 or more); the plate's thickness when left out
//! The flat length of a bend is taken on the plate's mid-thickness (a K factor of 0.5): (r + t/2) × the angle in radians.
//! The first leg stays on the member's line; each bend turns what comes after it about the bend line (parallel to u).

use crate::js::{cos, hypot, max, round, sign, sin, to_number};
use serde_json::Value;

pub const MAX_BENDS: usize = 8;
const RAD: f64 = std::f64::consts::PI / 180.0;

type V2 = [f64; 2];

/// `{ at, angle, r? }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub at: f64,
    pub angle: f64,
    pub r: Option<f64>,
}
fn k3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}
/// `cleanBends(list)`: untrusted bends, in order along the plate, without those that are not one; the checks that need the
/// plate's size are in [`check`].
pub fn clean_bends(list: &Value) -> Vec<Bend> {
    let Some(a) = list.as_array() else { return vec![] };
    let mut out = Vec::new();
    for b in a.iter().take(MAX_BENDS) {
        let Some(o) = b.as_object() else { continue };
        let at = o.get("at").map_or(f64::NAN, to_number);
        let angle = o.get("angle").map_or(f64::NAN, to_number);
        let own = !matches!(o.get("r"), None | Some(Value::Null)) && o.get("r") != Some(&Value::String(String::new()));
        let r = o.get("r").map_or(f64::NAN, to_number);
        if !at.is_finite() || !angle.is_finite() || angle.abs() < 1.0 || angle.abs() > 179.0 || (own && !(r >= 0.0 && r < f64::INFINITY)) {
            continue;
        }
        out.push(Bend { at: k3(at), angle: k3(angle), r: if own { Some(k3(r)) } else { None } });
    }
    out.sort_by(|a, b| (a.at - b.at).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}
/// `rOf(b, t)`: each bend's inside radius: as typed, else the plate's thickness.
pub fn r_of(b: &Bend, t: f64) -> f64 {
    b.r.unwrap_or(t)
}
/// `zoneOf(b, t)`: the stretch of flat plate a bend takes: `[from, to]` along the flat.
pub fn zone_of(b: &Bend, t: f64) -> [f64; 2] {
    let z = (r_of(b, t) + t / 2.0) * b.angle.abs() * RAD;
    [b.at - z / 2.0, b.at + z / 2.0]
}
/// `check(bends, L, t)`: do the bends fit a flat plate of length L and thickness t? None, or the reason's key suffix (`bend.err.*`).
pub fn check(bends: &[Bend], l: f64, t: f64) -> Option<&'static str> {
    let mut last = 0.0;
    for b in bends {
        if r_of(b, t) > 50.0 * t {
            return Some("radius");
        }
        let [a, c] = zone_of(b, t);
        if a < last + 1e-6 || c > l - 1e-6 {
            return Some("room");
        }
        last = c;
    }
    None
}
/// One bend as `layout` lays it out.
#[derive(Clone, Copy, Debug)]
pub struct BendAt {
    pub s0: f64,
    pub s1: f64,
    pub sg: f64,
    pub rho: f64,
    pub th: f64,
    pub p: V2,
    pub c: V2,
    pub d: V2,
    pub n: V2,
    pub angle: f64,
    pub r: f64,
    pub at: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct EndAt {
    pub p: V2,
    pub d: V2,
    pub n: V2,
    pub s: f64,
}
#[derive(Clone, Debug)]
pub struct Layout {
    pub bends: Vec<BendAt>,
    pub end: EndAt,
}
fn rot(th: f64, v: V2) -> V2 {
    [cos(th) * v[0] - sin(th) * v[1], sin(th) * v[0] + cos(th) * v[1]]
}
/// `layout(bends, t, off)`: the bends of a part, ready to place points; P / d / n the neutral point where the bend starts, the
/// direction along and the normal (+v) there, all in the (x, v) plane. `off`: where the part starts on the member's line (0
/// for a plate member).
pub fn layout(bends: &[Bend], t: f64, off: f64) -> Layout {
    let (mut p, mut d, mut n, mut s) = ([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], 0.0);
    let mut out = Vec::new();
    for b in bends {
        let [a, c] = zone_of(b, t);
        let th = b.angle * RAD;
        let sg = sign(th);
        let rho = r_of(b, t) + t / 2.0;
        let (s0, s1) = (a - off, c - off);
        p = [p[0] + d[0] * (s0 - s), p[1] + d[1] * (s0 - s)];
        let cc = [p[0] + n[0] * rho * sg, p[1] + n[1] * rho * sg];
        out.push(BendAt { s0, s1, sg, rho, th, p, c: cc, d, n, angle: b.angle, r: r_of(b, t), at: b.at - off });
        let q = rot(th, [p[0] - cc[0], p[1] - cc[1]]);
        p = [cc[0] + q[0], cc[1] + q[1]];
        d = rot(th, d);
        n = rot(th, n);
        s = s1;
    }
    Layout { bends: out, end: EndAt { p, d, n, s } }
}
struct After {
    p: V2,
    d: V2,
    n: V2,
}
fn layout_after(b: &BendAt) -> After {
    let q = rot(b.th, [b.p[0] - b.c[0], b.p[1] - b.c[1]]);
    After { p: [b.c[0] + q[0], b.c[1] + q[1]], d: rot(b.th, b.d), n: rot(b.th, b.n) }
}
/// `formed(L, v, x)`: a point of the flat plate (v across the thickness from its middle, x along the flat) where it is after
/// bending → `[v, x]`.
pub fn formed(l: &Layout, v: f64, x: f64) -> V2 {
    let mut at = (EndAt { p: [0.0, 0.0], d: [1.0, 0.0], n: [0.0, 1.0], s: 0.0 }, ());
    for b in &l.bends {
        if x <= b.s0 {
            break;
        }
        if x < b.s1 {
            // in the bend: turned about its center by the part of the angle reached
            let a = b.sg * (x - b.s0) / b.rho;
            let q = rot(a, [b.p[0] + b.n[0] * v - b.c[0], b.p[1] + b.n[1] * v - b.c[1]]);
            return [b.c[1] + q[1], b.c[0] + q[0]];
        }
        let k = layout_after(b);
        at = (EndAt { p: k.p, d: k.d, n: k.n, s: b.s1 }, ());
    }
    let at = at.0;
    let px = at.p[0] + at.d[0] * (x - at.s) + at.n[0] * v;
    let pv = at.p[1] + at.d[1] * (x - at.s) + at.n[1] * v;
    [pv, px]
}
/// `turnAt(L, x)`: how far the plate has turned at flat x (rad, + toward +v).
pub fn turn_at(l: &Layout, x: f64) -> f64 {
    let mut a = 0.0;
    for b in &l.bends {
        if x <= b.s0 {
            break;
        }
        if x < b.s1 {
            return a + b.sg * (x - b.s0) / b.rho;
        }
        a += b.th;
    }
    a
}
/// `breaks(L)`: stations along the flat plate where the formed solid needs an edge: each bend split in steps of at most 10 degrees.
pub fn breaks(l: &Layout) -> Vec<f64> {
    let mut out = Vec::new();
    for b in &l.bends {
        let n = max(2.0, (b.angle.abs() / 10.0).ceil());
        let mut i = 0.0;
        while i <= n {
            out.push(b.s0 + (b.s1 - b.s0) * i / n);
            i += 1.0;
        }
    }
    out
}
/// `sideLoop(L, t, len)`: the formed plate seen along its bend lines: one closed loop `[x, v]` (its two faces), the stations from
/// 0 to len.
pub fn side_loop(l: &Layout, t: f64, len: f64) -> Vec<V2> {
    let mut xs = vec![0.0];
    xs.extend(breaks(l).into_iter().filter(|x| *x > 0.0 && *x < len));
    xs.push(len);
    let top: Vec<V2> = xs.iter().map(|x| formed(l, t / 2.0, *x)).collect();
    let bot: Vec<V2> = xs.iter().map(|x| formed(l, -t / 2.0, *x)).rev().collect();
    let lp: Vec<V2> = top.into_iter().chain(bot).map(|[v, x]| [x, v]).collect();
    let n = lp.len();
    lp.iter()
        .enumerate()
        .filter(|(i, q)| {
            let p = lp[(if *i == 0 { n } else { *i }) - 1];
            hypot(q[0] - p[0], q[1] - p[1]) > 1e-6
        })
        .map(|(_, q)| *q)
        .collect()
}
