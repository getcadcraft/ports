//! lib/walls/cut.js (CadCraft 0.17.0): the Cut recipes of the wall tool (0.9 WT.4). Host-free: a wall `{ guid, a, b, bulge, t }` in, the parts
//! out; the host writes them (the first part keeps the wall's id and everything it holds, each other part is a new wall of the same type) and
//! runs its join solver. [`split_at`], [`delete_segment`], [`crossing_at`], [`station`], [`can_rejoin`], [`openings_after`], [`wall_length`].
//! Curved walls are split along their arc: each part keeps the same circle (its bulge for its own turn). Refusals are catalog keys:
//! `walls.err.cutend` (a cut within [`MIN_PART`] of an end), `walls.err.cutgap` (a gap that leaves less than that), `walls.err.small`,
//! `walls.err.all`. BimCraft has its own copy of these recipes (apps do not share code); this is the one CadCraft's plan walls use.
//!
//! Also here: the three helpers of walls-tools.js that make the parts into drawing objects: [`style_fits`], [`clone_wall`] and
//! [`write_parts_plan`] (what `writeParts` writes; the caller does the writing and the join solver).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js;
use serde_json::Value;

use crate::plan2d_walls::{CornerWall, WallModel, canonical, corner_ends};

/// the shortest part a cut may leave, mm
pub const MIN_PART: f64 = 50.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;
/// `{ key }` the JavaScript throws
pub type Key = &'static str;

type V = [f64; 2];
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: V, b: V) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dist(a: V, b: V) -> f64 {
    js::hypot(a[0] - b[0], a[1] - b[1])
}
/// `Number(bulge) || 0`
fn or0(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
/// `((x % TAU) + TAU) % TAU`
fn wrap(x: f64) -> f64 {
    ((x % TAU) + TAU) % TAU
}

/// A wall as the recipes read it.
#[derive(Clone, Debug, PartialEq)]
pub struct CutWall {
    pub guid: String,
    pub a: V,
    pub b: V,
    pub bulge: f64,
    pub t: f64,
    pub type_key: Option<String>,
    /// `joinOff`: `{ a, b }`
    pub join_off: [bool; 2],
}
/// A part of a cut wall: `{ a, b, bulge, keep, joinOff }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub a: V,
    pub b: V,
    pub bulge: f64,
    pub keep: bool,
    pub join_off: [bool; 2],
}
/// `{ parts, cut: [s0, s1] }`
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub parts: Vec<Part>,
    pub cut: [f64; 2],
}
/// `{ a, b, bulge }` of the one wall two parts make again.
#[derive(Clone, Debug, PartialEq)]
pub struct Rejoined {
    pub a: V,
    pub b: V,
    pub bulge: f64,
}
/// `{ s, off }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub s: f64,
    pub off: f64,
}

/// The circle of a curved wall.
#[derive(Clone, Copy, Debug)]
struct Arc {
    c: V,
    r: f64,
    theta: f64,
    sg: f64,
    a0: f64,
    len: f64,
}
fn arc_of(a: V, b: V, bulge: f64) -> Option<Arc> {
    let bg = or0(bulge);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let c = js::hypot(dx, dy);
    if !(bg.abs() > 1e-9) || c < 1e-9 {
        return None;
    }
    let theta = 4.0 * bg.atan();
    let nl = [-dy / c, dx / c];
    let h = bg * c / 2.0;
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let mid = [m[0] - nl[0] * h, m[1] - nl[1] * h];
    let r = ((c / 2.0).powi(2) + h * h) / (2.0 * h.abs());
    let sg = sign(theta);
    let cc = [mid[0] + nl[0] * r * sg, mid[1] + nl[1] * r * sg];
    Some(Arc { c: cc, r, theta, sg, a0: (a[1] - cc[1]).atan2(a[0] - cc[0]), len: r * theta.abs() })
}
/// `wallLength(w)`
pub fn wall_length(w: &CutWall) -> f64 {
    arc_of(w.a, w.b, w.bulge).map_or_else(|| dist(w.a, w.b), |k| k.len)
}
/// `along(w)`: the length, and the part from s0 to s1 as `(a, b, bulge)`.
fn part_of(w: &CutWall, s0: f64, s1: f64) -> (V, V, f64) {
    match arc_of(w.a, w.b, w.bulge) {
        None => {
            let l = dist(w.a, w.b);
            let u = [(w.b[0] - w.a[0]) / l, (w.b[1] - w.a[1]) / l];
            ([w.a[0] + u[0] * s0, w.a[1] + u[1] * s0], [w.a[0] + u[0] * s1, w.a[1] + u[1] * s1], 0.0)
        }
        Some(k) => {
            let at = |s: f64| {
                let f = k.a0 + k.sg * s / k.r;
                [k.c[0] + k.r * f.cos(), k.c[1] + k.r * f.sin()]
            };
            (at(s0), at(s1), (k.sg * (s1 - s0) / k.r / 4.0).tan())
        }
    }
}

/// `station(wall, p)`: how far along the wall the point is (mm from a), and how far off it.
pub fn station(w: &CutWall, p: V) -> Station {
    match arc_of(w.a, w.b, w.bulge) {
        None => {
            let l = dist(w.a, w.b);
            let u = [(w.b[0] - w.a[0]) / l, (w.b[1] - w.a[1]) / l];
            let r = sub(p, w.a);
            Station { s: dot(r, u), off: cross(u, r) }
        }
        Some(k) => {
            let mut d = ((p[1] - k.c[1]).atan2(p[0] - k.c[0]) - k.a0) * k.sg;
            d = wrap(d);
            if d > k.theta.abs() + (TAU - k.theta.abs()) / 2.0 {
                d -= TAU;
            }
            Station { s: k.r * d, off: (k.r - dist(p, k.c)) * k.sg }
        }
    }
}

/// `splitAt(wall, s, { gap, free })`
pub fn split_at(wall: &CutWall, s: f64, gap: f64, free: bool) -> Result<Cut, Key> {
    let l = wall_length(wall);
    let half = js::max(0.0, gap) / 2.0;
    let (s0, s1) = (s - half, s + half);
    if !(s > MIN_PART && s < l - MIN_PART) {
        return Err("walls.err.cutend");
    }
    if s0 < MIN_PART || s1 > l - MIN_PART {
        return Err("walls.err.cutgap");
    }
    let nogap = !(gap != 0.0 && !gap.is_nan());
    let (a0, b0, g0) = part_of(wall, 0.0, s0);
    let (a1, b1, g1) = part_of(wall, s1, l);
    Ok(Cut {
        parts: vec![
            Part { a: a0, b: b0, bulge: g0, keep: true, join_off: [wall.join_off[0], free && nogap] },
            Part { a: a1, b: b1, bulge: g1, keep: false, join_off: [free && nogap, wall.join_off[1]] },
        ],
        cut: [s0, s1],
    })
}

/// `deleteSegment(wall, s0, s1)`: remove the piece between s0 and s1 (one or two parts; none left is refused).
pub fn delete_segment(wall: &CutWall, s0: f64, s1: f64) -> Result<Cut, Key> {
    let l = wall_length(wall);
    let mut lo = js::max(0.0, js::min(s0, s1));
    let mut hi = js::min(l, js::max(s0, s1));
    if lo < MIN_PART {
        lo = 0.0;
    }
    if hi > l - MIN_PART {
        hi = l;
    }
    if hi - lo < 1.0 {
        return Err("walls.err.small");
    }
    if lo == 0.0 && hi == l {
        return Err("walls.err.all");
    }
    let mut parts = Vec::new();
    if lo > 0.0 {
        let (a, b, bulge) = part_of(wall, 0.0, lo);
        parts.push(Part { a, b, bulge, keep: true, join_off: [wall.join_off[0], false] });
    }
    if hi < l {
        let (a, b, bulge) = part_of(wall, hi, l);
        let keep = parts.is_empty();
        parts.push(Part { a, b, bulge, keep, join_off: [false, wall.join_off[1]] });
    }
    Ok(Cut { parts, cut: [lo, hi] })
}

/// `crossingAt(wall, other)`: where another wall's centre line crosses this one, as s along this wall (None when it does not).
pub fn crossing_at(wall: &CutWall, other: &CutWall) -> Option<f64> {
    if or0(wall.bulge) != 0.0 || or0(other.bulge) != 0.0 {
        return None;
    }
    let r = sub(wall.b, wall.a);
    let q = sub(other.b, other.a);
    let den = cross(r, q);
    if den.abs() < 1e-9 * js::hypot(r[0], r[1]) * js::hypot(q[0], q[1]) {
        return None;
    }
    let d = sub(other.a, wall.a);
    let t = cross(d, q) / den;
    let u = cross(d, r) / den;
    let lq = js::hypot(q[0], q[1]);
    let slack = or0(other.t) / 2.0 / lq;
    if u < -slack || u > 1.0 + slack || t <= 0.0 || t >= 1.0 {
        return None;
    }
    Some(t * js::hypot(r[0], r[1]))
}

/// `canRejoin(w1, w2, { tol, maxGap })`: two parts of one wall: in line, same type, ends meeting or a gap between them.
pub fn can_rejoin(w1: &CutWall, w2: &CutWall, tol: f64, max_gap: f64) -> Option<Rejoined> {
    let both_typed = w1.type_key.as_deref().is_some_and(|k| !k.is_empty()) && w2.type_key.as_deref().is_some_and(|k| !k.is_empty());
    if w1.guid == w2.guid || (both_typed && w1.type_key != w2.type_key) || (or0(w1.t) - or0(w2.t)).abs() > 0.5 {
        return None;
    }
    if or0(w1.bulge) != 0.0 || or0(w2.bulge) != 0.0 {
        let k1 = arc_of(w1.a, w1.b, w1.bulge)?;
        let k2 = arc_of(w2.a, w2.b, w2.bulge)?;
        if dist(k1.c, k2.c) > tol || (k1.r - k2.r).abs() > tol || k1.sg != k2.sg {
            return None;
        }
        let ang = |from: V, to: V| wrap(((to[1] - k1.c[1]).atan2(to[0] - k1.c[0]) - (from[1] - k1.c[1]).atan2(from[0] - k1.c[0])) * k1.sg);
        // the order going round the way they turn: p, then q after p's end
        let (p, q, kp) = if ang(w1.a, w2.a) >= k1.theta.abs() - 1e-6 { (w1, w2, k1) } else { (w2, w1, k2) };
        let th = ang(p.a, q.b);
        if th < kp.theta.abs() || th > 1.5 * std::f64::consts::PI + 1e-9 || ang(p.b, q.a) * k1.r > max_gap {
            return None;
        }
        return Some(Rejoined { a: p.a, b: q.b, bulge: (k1.sg * th / 4.0).tan() });
    }
    let u = sub(w1.b, w1.a);
    let l = js::hypot(u[0], u[1]);
    let e = [u[0] / l, u[1] / l];
    let off = |p: V| cross(e, sub(p, w1.a)).abs();
    if off(w2.a) > tol || off(w2.b) > tol {
        return None;
    }
    if cross(e, sub(w2.b, w2.a)).abs() > tol {
        return None;
    }
    let s = |p: V| dot(sub(p, w1.a), e);
    let mut ends = [(0.0, w1.a), (l, w1.b), (s(w2.a), w2.a), (s(w2.b), w2.b)];
    // `Array.prototype.sort` is stable
    ends.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut s2 = [s(w2.a), s(w2.b)];
    s2.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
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
    Some(Rejoined { a: ends[0].1, b: ends[3].1, bulge: 0.0 })
}

/// One door or window as the recipes read it: `{ guid, offset, width }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub guid: usize,
    pub offset: f64,
    pub width: f64,
}
/// `openingsAfter(openings, cut)`
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    pub stay: Vec<usize>,
    /// `{ guid, offset }`
    pub moved: Vec<(usize, f64)>,
    /// those the cut would pass through: the host refuses the change
    pub cut: Vec<usize>,
}
pub fn openings_after(openings: &[Opening], cut: [f64; 2]) -> After {
    let [s0, s1] = cut;
    let mut out = After { stay: Vec::new(), moved: Vec::new(), cut: Vec::new() };
    for o in openings {
        let (o0, o1) = (o.offset, o.offset + o.width);
        if o1 <= s0 + 0.5 {
            out.stay.push(o.guid);
        } else if o0 >= s1 - 0.5 {
            out.moved.push((o.guid, o0 - s1));
        } else {
            out.cut.push(o.guid);
        }
    }
    out
}

// ---------------------------------------------------------------------------- walls-tools.js helpers

/// `styleFits(k, n, style, through)`: would the shared rules make this style at this corner (or fall back to mitre: walls in line, a very sharp
/// corner)? `w` and `o` are the two walls' models, `end` and `oend` which end of each is at the corner ('a' | 'b').
pub fn style_fits(k: f64, w: &WallModel, end: char, o: &WallModel, oend: char, style: &str, through: bool) -> bool {
    let d = |m: &WallModel, e: char| {
        let (near, far) = if e == 'a' { (m.a, m.b) } else { (m.b, m.a) };
        let l0 = js::hypot(far.x - near.x, far.y - near.y);
        let l = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
        CornerWall { p: [near.x * k, near.y * k], d: [(far.x - near.x) / l, (far.y - near.y) / l], h: m.t * k / 2.0 }
    };
    corner_ends(&d(w, end), &d(o, oend), style, if through { "a" } else { "b" }, 1.0).style == style
}

/// `cloneWall(e, w, a, b, ops, jo)`: a new wall of the same type as `e`: no id, no joins, no holds (`jo` is the new "do not join" ends; None
/// keeps the wall's own). `new_block` is NEW_BLOCK of plan2d/walls.js.
pub fn clone_wall(
    e: &Value,
    w: &WallModel,
    a: crate::plan2d_walls::P,
    b: crate::plan2d_walls::P,
    ops: Vec<crate::plan2d_walls::Op>,
    jo: Option<&str>,
    new_block: &str,
) -> Value {
    let m = WallModel {
        a,
        b,
        ops,
        g: String::new(),
        jn: Vec::new(),
        jo: jo.map_or_else(|| w.jo.clone(), str::to_string),
        h: Vec::new(),
        ..w.clone()
    };
    let mut v = canonical(e, &m);
    if let Some(o) = v.as_object_mut() {
        o.insert("block".into(), Value::String(new_block.to_string()));
    }
    v
}

/// `NEW_BLOCK` of walls-cmd.js: the block a wall drawn by the tool starts with.
pub const NEW_BLOCK: &str = "*WALLNEW";

/// What `writeParts(c, e, w, k, parts, cut, label)` writes: the wall's own object (updated: the part marked `keep`, or the first) and the new
/// walls for every other part, in order. The doors and windows before the cut stay with the part that starts where the wall did; those after
/// it move by the cut. The caller writes them in one change and runs the join solver (walls-cmd.js `solvedChange`).
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub updated: Value,
    pub added: Vec<Value>,
}
pub fn write_parts_plan(e: &Value, w: &WallModel, k: f64, parts: &[Part], cut: [f64; 2]) -> Option<Written> {
    use crate::plan2d_walls::P;
    let openings: Vec<Opening> =
        w.ops.iter().enumerate().map(|(i, o)| Opening { guid: i, offset: (o.at - o.w / 2.0) * k, width: o.w * k }).collect();
    let after = openings_after(&openings, cut);
    let wl_a = [w.a.x * k, w.a.y * k];
    let stay: Vec<_> = after.stay.iter().filter_map(|i| w.ops.get(*i).cloned()).collect();
    let moved: Vec<_> = after
        .moved
        .iter()
        .filter_map(|(g, off)| {
            let mut o = w.ops.get(*g)?.clone();
            o.at = off / k + o.w / 2.0;
            Some(o)
        })
        .collect();
    let ops_for = |p: &Part| if js::hypot(p.a[0] - wl_a[0], p.a[1] - wl_a[1]) < 1e-6 { stay.clone() } else { moved.clone() };
    let jo_string = |off: [bool; 2]| crate::walls_tools::jo_string(off[0], off[1]);
    let keep = parts.iter().position(|p| p.keep).or(if parts.is_empty() { None } else { Some(0) })?;
    let u = |p: V| P { x: p[0] / k, y: p[1] / k };
    let kp = &parts[keep];
    let updated =
        canonical(e, &WallModel { a: u(kp.a), b: u(kp.b), ops: ops_for(kp), jo: jo_string(kp.join_off).to_string(), ..w.clone() });
    let added = parts
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != keep)
        .map(|(_, p)| clone_wall(e, w, u(p.a), u(p.b), ops_for(p), Some(jo_string(p.join_off)), NEW_BLOCK))
        .collect();
    Some(Written { updated, added })
}
