//! cam-offset.js — the 2D curve core of PartCraft's CAM (DOM-free): exact lines and circular arcs (no faceting) so
//! toolpaths are written as G1 lines and G2/G3 arcs. This is the prim core slice PAR-005 needs for the lead helpers
//! (`cam-lead.js`), the tab helpers (`cam-tabs.js`) and the later machine-model queries: the prim record
//!
//!   prim  {k:'L', s, e}                       line s → e (points [x, y])
//!         {k:'A', s, e, c, r, a0, sw}         arc about c, radius r, from angle a0 through signed sweep sw
//!                                             (sw > 0 counter-clockwise); s/e are its end points
//!   loop  [prim…] each prim's e is the next one's s, closed
//!
//! with [`line`], [`arc`], [`circle`], [`length_of`], [`point_at`], [`tangent_at`], [`reverse_prim`],
//! [`reverse_loop`], [`loop_length`], [`sub_prim`], [`arc_param`], [`dist_to_prim`], [`closest_on_prim`] and
//! [`split_at_lengths`]. The offsetting half follows: [`intersect`] (with `llx`, `lax`, `aax`), [`raw_offset`], [`split_all`],
//! [`offset_region`], [`offset_open`], [`drop_opposed`], [`chain`], [`merge_loop`], [`start_nearest`],
//! [`orient_region`], [`winding`], [`inside`], [`loop_area`], [`box_of`], [`box_of_loops`], [`dist_to_loops`],
//! [`limit_arcs`], [`sample_prim`]. Prims are JSON values, as the rest of the CAM modules keep them. Where the JS
//! compared two points with `===` (object identity) the Rust compares the coordinates, which agrees for every prim
//! the module itself builds (`circle()` shares one point object for both ends).

use crate::js;
use crate::jv;
use serde_json::Value;

/// `TAU`: a full turn in radians.
pub const TAU: f64 = std::f64::consts::TAU;
/// `EPS`: parameter tolerance.
pub const EPS: f64 = 1e-9;
/// `TOL`: mm, distance tolerance for trimming.
pub const TOL: f64 = 1e-6;
/// `JOIN`: mm, end points closer than this are the same point when chaining.
pub const JOIN: f64 = 1e-5;

fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn pt2_of(v: &Value) -> [f64; 2] {
    pt(Some(v))
}
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn unit(a: [f64; 2]) -> [f64; 2] {
    let l = js::hypot2(a[0], a[1]);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    [a[0] / l, a[1] / l]
}
fn polar(c: [f64; 2], r: f64, a: f64) -> [f64; 2] {
    [c[0] + r * js::cos(a), c[1] + r * js::sin(a)]
}
/// `mod(a, m) = ((a % m) + m) % m` (the JS `mod`).
pub fn md(a: f64, m: f64) -> f64 {
    ((a % m) + m) % m
}
fn kind(p: &Value) -> &str {
    p.get("k").and_then(Value::as_str).unwrap_or("")
}
fn num(p: &Value, k: &str) -> f64 {
    jv::n(p, k)
}

/// `line(s, e)`: a straight prim.
pub fn line(s: [f64; 2], e: [f64; 2]) -> Value {
    jv::obj(vec![("k", "L".into()), ("s", jv::pt2(s)), ("e", jv::pt2(e))])
}

/// `arc(c, r, a0, sw, s, e)`: an arc about c; missing end points lie on the arc.
pub fn arc(c: [f64; 2], r: f64, a0: f64, sw: f64, s: Option<[f64; 2]>, e: Option<[f64; 2]>) -> Value {
    let s = s.unwrap_or_else(|| polar(c, r, a0));
    let e = e.unwrap_or_else(|| polar(c, r, a0 + sw));
    jv::obj(vec![
        ("k", "A".into()),
        ("c", jv::pt2(c)),
        ("r", jv::num(r)),
        ("a0", jv::num(a0)),
        ("sw", jv::num(sw)),
        ("s", jv::pt2(s)),
        ("e", jv::pt2(e)),
    ])
}

/// `circle(c, r, ccw, a0)`: a full circle as one prim, starting at angle a0.
pub fn circle(c: [f64; 2], r: f64, ccw: bool, a0: f64) -> Value {
    let s = polar(c, r, a0);
    arc(c, r, a0, if ccw { TAU } else { -TAU }, Some(s), Some(s))
}

/// `lengthOf(p)`: a line's length, or an arc's `|sw| · r`.
pub fn length_of(p: &Value) -> f64 {
    if kind(p) == "L" {
        dist(pt2_of(p.get("s").unwrap_or(&Value::Null)), pt2_of(p.get("e").unwrap_or(&Value::Null)))
    } else {
        num(p, "sw").abs() * num(p, "r")
    }
}

/// `pointAt(p, t)`: the point at share t of a prim (t clamped to its ends).
pub fn point_at(p: &Value, t: f64) -> [f64; 2] {
    if t <= 0.0 {
        return pt2_of(p.get("s").unwrap_or(&Value::Null));
    }
    if t >= 1.0 {
        return pt2_of(p.get("e").unwrap_or(&Value::Null));
    }
    let s = pt2_of(p.get("s").unwrap_or(&Value::Null));
    let e = pt2_of(p.get("e").unwrap_or(&Value::Null));
    if kind(p) == "L" {
        [s[0] + (e[0] - s[0]) * t, s[1] + (e[1] - s[1]) * t]
    } else {
        let c = pt2_of(p.get("c").unwrap_or(&Value::Null));
        polar(c, num(p, "r"), num(p, "a0") + num(p, "sw") * t)
    }
}

/// `tangentAt(p, t)`: the unit direction of travel at t.
pub fn tangent_at(p: &Value, t: f64) -> [f64; 2] {
    if kind(p) == "L" {
        let s = pt2_of(p.get("s").unwrap_or(&Value::Null));
        let e = pt2_of(p.get("e").unwrap_or(&Value::Null));
        return unit(sub(e, s));
    }
    let a = num(p, "a0") + num(p, "sw") * t;
    let g = js::sign(num(p, "sw"));
    [-js::sin(a) * g, js::cos(a) * g]
}

/// `reversePrim(p)`: the same curve travelled the other way.
pub fn reverse_prim(p: &Value) -> Value {
    if kind(p) == "L" {
        return line(pt2_of(p.get("e").unwrap_or(&Value::Null)), pt2_of(p.get("s").unwrap_or(&Value::Null)));
    }
    let c = pt2_of(p.get("c").unwrap_or(&Value::Null));
    let r = num(p, "r");
    let a0 = num(p, "a0");
    let sw = num(p, "sw");
    arc(c, r, a0 + sw, -sw, Some(pt2_of(p.get("e").unwrap_or(&Value::Null))), Some(pt2_of(p.get("s").unwrap_or(&Value::Null))))
}

/// `reverseLoop(l)`: the loop reversed and every prim reversed.
pub fn reverse_loop(l: &[Value]) -> Vec<Value> {
    l.iter().rev().map(reverse_prim).collect()
}

/// `loopLength(l)`: the sum of the prims' lengths.
pub fn loop_length(l: &[Value]) -> f64 {
    l.iter().map(length_of).sum()
}

/// `subPrim(p, t0, t1, s, e)`: the part of p between parameters t0 < t1; end points may be given to keep shared
/// points identical.
pub fn sub_prim(p: &Value, t0: f64, t1: f64, s: Option<[f64; 2]>, e: Option<[f64; 2]>) -> Value {
    let s = s.unwrap_or_else(|| point_at(p, t0));
    let e = e.unwrap_or_else(|| point_at(p, t1));
    if kind(p) == "L" {
        return line(s, e);
    }
    let c = pt2_of(p.get("c").unwrap_or(&Value::Null));
    let a0 = num(p, "a0");
    let sw = num(p, "sw");
    arc(c, num(p, "r"), a0 + sw * t0, sw * (t1 - t0), Some(s), Some(e))
}

/// `arcParam(p, a, eps)`: is angle a on the arc? → parameter t in [0, 1] or −1.
pub fn arc_param(p: &Value, a: f64, eps: f64) -> f64 {
    let a0 = num(p, "a0");
    let sw = num(p, "sw");
    let span = sw.abs();
    if span >= TAU - eps {
        return md((a - a0) * js::sign(sw), TAU) / TAU;
    }
    let mut u = if sw > 0.0 { md(a - a0, TAU) } else { md(a0 - a, TAU) };
    if u > span + eps {
        if u > TAU - eps {
            u = 0.0;
        } else {
            return -1.0;
        }
    }
    js::min(1.0, u / span)
}

/// `distToPrim(q, p)`: closest distance from point q to a prim.
pub fn dist_to_prim(q: [f64; 2], p: &Value) -> f64 {
    if kind(p) == "L" {
        let s = pt2_of(p.get("s").unwrap_or(&Value::Null));
        let e = pt2_of(p.get("e").unwrap_or(&Value::Null));
        let d = sub(e, s);
        let l2 = dot(d, d);
        let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, dot(sub(q, s), d) / l2)) } else { 0.0 };
        return dist(q, [s[0] + d[0] * t, s[1] + d[1] * t]);
    }
    let c = pt2_of(p.get("c").unwrap_or(&Value::Null));
    let v = sub(q, c);
    let rho = js::hypot2(v[0], v[1]);
    if rho < 1e-300 || arc_param(p, js::atan2(v[1], v[0]), 1e-12) >= 0.0 {
        return (rho - num(p, "r")).abs();
    }
    js::min(dist(q, pt2_of(p.get("s").unwrap_or(&Value::Null))), dist(q, pt2_of(p.get("e").unwrap_or(&Value::Null))))
}

/// `closestOnPrim(q, p)`: the closest point of a prim to q → `{t, p, d}`.
pub fn closest_on_prim(q: [f64; 2], p: &Value) -> Value {
    if kind(p) == "L" {
        let s = pt2_of(p.get("s").unwrap_or(&Value::Null));
        let e = pt2_of(p.get("e").unwrap_or(&Value::Null));
        let d = sub(e, s);
        let l2 = dot(d, d);
        let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, dot(sub(q, s), d) / l2)) } else { 0.0 };
        let x = point_at(p, t);
        return jv::obj(vec![("t", jv::num(t)), ("p", jv::pt2(x)), ("d", jv::num(dist(q, x)))]);
    }
    let c = pt2_of(p.get("c").unwrap_or(&Value::Null));
    let v = sub(q, c);
    let t = arc_param(p, js::atan2(v[1], v[0]), 1e-12);
    if t >= 0.0 {
        let x = point_at(p, t);
        return jv::obj(vec![("t", jv::num(t)), ("p", jv::pt2(x)), ("d", jv::num(dist(q, x)))]);
    }
    let s = pt2_of(p.get("s").unwrap_or(&Value::Null));
    let e = pt2_of(p.get("e").unwrap_or(&Value::Null));
    let ds = dist(q, s);
    let de = dist(q, e);
    if ds <= de {
        jv::obj(vec![("t", jv::num(0.0)), ("p", jv::pt2(s)), ("d", jv::num(ds))])
    } else {
        jv::obj(vec![("t", jv::num(1.0)), ("p", jv::pt2(e)), ("d", jv::num(de))])
    }
}

/// `splitAtLengths(loop, cuts)`: split a loop at arc lengths (sorted, 0..total) → the prim lists between them.
pub fn split_at_lengths(loop_: &[Value], cuts: &[f64]) -> Vec<Vec<Value>> {
    let mut out: Vec<Vec<Value>> = vec![Vec::new()];
    let mut acc = 0.0;
    let mut ci = 0usize;
    for p0 in loop_ {
        let mut p = p0.clone();
        let mut l = length_of(&p);
        let mut base = acc;
        while ci < cuts.len() && cuts[ci] < base + l - JOIN {
            if cuts[ci] <= base + JOIN {
                if !out.last().is_some_and(Vec::is_empty) {
                    out.push(Vec::new());
                }
                ci += 1;
                continue;
            }
            let t = (cuts[ci] - base) / l;
            let x = point_at(&p, t);
            let pstart = pt2_of(p.get("s").unwrap_or(&Value::Null));
            let pend = pt2_of(p.get("e").unwrap_or(&Value::Null));
            out.last_mut().unwrap().push(sub_prim(&p, 0.0, t, Some(pstart), Some(x)));
            out.push(Vec::new());
            p = sub_prim(&p, t, 1.0, Some(x), Some(pend));
            base = cuts[ci];
            l = length_of(&p);
            ci += 1;
        }
        out.last_mut().unwrap().push(p);
        acc += length_of(p0);
    }
    out
}

// ---------------------------------------------------------------- bounding boxes, area, distances

fn ps(p: &Value) -> [f64; 2] {
    pt2_of(p.get("s").unwrap_or(&Value::Null))
}
fn pe(p: &Value) -> [f64; 2] {
    pt2_of(p.get("e").unwrap_or(&Value::Null))
}
fn pc(p: &Value) -> [f64; 2] {
    pt2_of(p.get("c").unwrap_or(&Value::Null))
}
fn crs(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn left(t: [f64; 2]) -> [f64; 2] {
    [-t[1], t[0]]
}
fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: [f64; 2], s: f64) -> [f64; 2] {
    [a[0] * s, a[1] * s]
}
fn clamp01(t: f64) -> f64 {
    js::max(0.0, js::min(1.0, t))
}

/// `boxOf(p)`: bounding box `[minx, miny, maxx, maxy]` of a prim (arcs: their end points plus the axis extremes they pass).
pub fn box_of(p: &Value) -> [f64; 4] {
    let (s, e) = (ps(p), pe(p));
    let mut x0 = js::min(s[0], e[0]);
    let mut y0 = js::min(s[1], e[1]);
    let mut x1 = js::max(s[0], e[0]);
    let mut y1 = js::max(s[1], e[1]);
    if kind(p) == "A" {
        for k in 0..4 {
            let a = js::f(k) * std::f64::consts::PI / 2.0;
            if arc_param(p, a, 1e-12) < 0.0 {
                continue;
            }
            let q = polar(pc(p), num(p, "r"), a);
            x0 = js::min(x0, q[0]);
            y0 = js::min(y0, q[1]);
            x1 = js::max(x1, q[0]);
            y1 = js::max(y1, q[1]);
        }
    }
    [x0, y0, x1, y1]
}

/// `boxOfLoops(loops)`: the box of all prims (`[inf, inf, -inf, -inf]` for none).
pub fn box_of_loops(loops: &[Vec<Value>]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for l in loops {
        for p in l {
            let q = box_of(p);
            b[0] = js::min(b[0], q[0]);
            b[1] = js::min(b[1], q[1]);
            b[2] = js::max(b[2], q[2]);
            b[3] = js::max(b[3], q[3]);
        }
    }
    b
}

/// `loopArea(l)`: signed area (counter-clockwise positive), exact for arcs.
pub fn loop_area(l: &[Value]) -> f64 {
    let mut s = 0.0;
    for p in l {
        if kind(p) == "L" {
            s += crs(ps(p), pe(p));
        } else {
            let (c, r, a0, sw) = (pc(p), num(p, "r"), num(p, "a0"), num(p, "sw"));
            let a1 = a0 + sw;
            s += r * c[0] * (js::sin(a1) - js::sin(a0)) - r * c[1] * (js::cos(a1) - js::cos(a0)) + r * r * sw;
        }
    }
    s / 2.0
}

/// `distToLoops(q, loops, stopBelow)`: the shortest distance from q to any prim; stops early once it is below `stop_below`.
pub fn dist_to_loops(q: [f64; 2], loops: &[Vec<Value>], stop_below: f64) -> f64 {
    let mut m = f64::INFINITY;
    for l in loops {
        for p in l {
            let d = dist_to_prim(q, p);
            if d < m {
                m = d;
                if m < stop_below {
                    return m;
                }
            }
        }
    }
    m
}

/// `distToLineInf(q, p)`: distance from q to the infinite line through a line prim.
pub fn dist_to_line_inf(q: [f64; 2], p: &Value) -> f64 {
    let u = unit(sub(pe(p), ps(p)));
    crs(u, sub(q, ps(p))).abs()
}

// ---------------------------------------------------------------- winding

/// One monotone-in-y piece of an arc (`monotonePieces`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// start point
    pub s: [f64; 2],
    /// end point
    pub e: [f64; 2],
    /// start angle
    pub a0: f64,
    /// signed sweep
    pub sw: f64,
}

/// `monotonePieces(p)`: an arc cut at the angles π/2 + kπ (k from −8 to 8) so each piece is monotone in y.
pub fn monotone_pieces(p: &Value) -> Vec<Piece> {
    let (a0, sw) = (num(p, "a0"), num(p, "sw"));
    let mut cuts: Vec<f64> = Vec::new();
    for k in -8..=8 {
        let a = std::f64::consts::PI / 2.0 + f64::from(k) * std::f64::consts::PI;
        let t = (a - a0) / sw;
        if t > 1e-12 && t < 1.0 - 1e-12 {
            cuts.push(t);
        }
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    cuts.push(1.0);
    let mut out = Vec::new();
    let (mut t0, mut s) = (0.0, ps(p));
    for t in cuts {
        let e = if t == 1.0 { pe(p) } else { polar(pc(p), num(p, "r"), a0 + sw * t) };
        out.push(Piece { s, e, a0: a0 + sw * t0, sw: sw * (t - t0) });
        t0 = t;
        s = e;
    }
    out
}

/// `winding(loops, q)`: the winding number of the loops about q (ray to +x; arcs split at their top and bottom).
pub fn winding(loops: &[Vec<Value>], q: [f64; 2]) -> i64 {
    let mut w: i64 = 0;
    let mut seg = |a: [f64; 2], b: [f64; 2], w: &mut i64| {
        if a[1] <= q[1] && b[1] > q[1] {
            if crs(sub(b, a), sub(q, a)) > 0.0 {
                *w += 1;
            }
        } else if b[1] <= q[1] && a[1] > q[1] && crs(sub(b, a), sub(q, a)) < 0.0 {
            *w -= 1;
        }
    };
    for l in loops {
        for p in l {
            if kind(p) == "L" {
                seg(ps(p), pe(p), &mut w);
                continue;
            }
            let (c, r) = (pc(p), num(p, "r"));
            for m in monotone_pieces(p) {
                let (ys, ye) = (m.s[1], m.e[1]);
                let up = ye > ys;
                if !(if up { ys <= q[1] && ye > q[1] } else { ye <= q[1] && ys > q[1] }) {
                    continue;
                }
                let dy = q[1] - c[1];
                let h = js::sqrt(js::max(0.0, r * r - dy * dy));
                let x = c[0] + if js::cos(m.a0 + m.sw / 2.0) >= 0.0 { h } else { -h };
                if x > q[0] {
                    w += if up { 1 } else { -1 };
                }
            }
        }
    }
    w
}

/// `inside(loops, q)`: is q inside (nonzero winding)?
pub fn inside(loops: &[Vec<Value>], q: [f64; 2]) -> bool {
    winding(loops, q) != 0
}

/// `orientRegion(loops)`: orient loops by nesting (even depth = outer → counter-clockwise, odd = hole → clockwise).
pub fn orient_region(loops: &[Vec<Value>]) -> Vec<Vec<Value>> {
    let probe: Vec<[f64; 2]> = loops.iter().map(|l| l.first().map_or([f64::NAN, f64::NAN], |p| point_at(p, 0.5))).collect();
    loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut depth = 0;
            for (j, m) in loops.iter().enumerate() {
                if j != i && winding(std::slice::from_ref(m), probe[i]).abs() % 2 == 1 {
                    depth += 1;
                }
            }
            let ccw = loop_area(l) > 0.0;
            if (depth % 2 == 0) == ccw { l.clone() } else { reverse_loop(l) }
        })
        .collect()
}

// ---------------------------------------------------------------- intersections

/// One intersection: parameters on each prim and the point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// parameter on the first prim
    pub ta: f64,
    /// parameter on the second prim
    pub tb: f64,
    /// the point
    pub p: [f64; 2],
}

/// `intersect(A, B)`: intersections of two prims (overlapping collinear/concentric pieces give their overlap ends).
pub fn intersect(a: &Value, b: &Value) -> Vec<Hit> {
    let (ka, kb) = (kind(a) == "L", kind(b) == "L");
    if ka && kb {
        llx(a, b)
    } else if ka {
        lax(a, b)
    } else if kb {
        lax(b, a).into_iter().map(|x| Hit { ta: x.tb, tb: x.ta, p: x.p }).collect()
    } else {
        aax(a, b)
    }
}

/// `llx(A, B)`: line–line.
pub fn llx(a: &Value, b: &Value) -> Vec<Hit> {
    let (as_, ae, bs, be) = (ps(a), pe(a), ps(b), pe(b));
    let r = sub(ae, as_);
    let s = sub(be, bs);
    let den = crs(r, s);
    let qp = sub(bs, as_);
    let lr = js::hypot2(r[0], r[1]);
    let ls = js::hypot2(s[0], s[1]);
    if lr < 1e-15 || ls < 1e-15 {
        return Vec::new();
    }
    if den.abs() <= 1e-12 * lr * ls {
        if crs(qp, r).abs() / lr > TOL * 0.1 {
            return Vec::new();
        }
        let t_a = |q: [f64; 2]| dot(sub(q, as_), r) / (lr * lr);
        let t_b = |q: [f64; 2]| dot(sub(q, bs), s) / (ls * ls);
        let mut out = Vec::new();
        for q in [bs, be] {
            let t = t_a(q);
            if t > -EPS && t < 1.0 + EPS {
                out.push(Hit { ta: clamp01(t), tb: t_b(q), p: q });
            }
        }
        for q in [as_, ae] {
            let t = t_b(q);
            if t > -EPS && t < 1.0 + EPS {
                out.push(Hit { ta: t_a(q), tb: clamp01(t), p: q });
            }
        }
        return out.into_iter().map(|x| Hit { ta: clamp01(x.ta), tb: clamp01(x.tb), p: x.p }).collect();
    }
    let ta = crs(qp, s) / den;
    let tb = crs(qp, r) / den;
    let ea = EPS + TOL * 0.01 / lr;
    let eb = EPS + TOL * 0.01 / ls;
    if ta < -ea || ta > 1.0 + ea || tb < -eb || tb > 1.0 + eb {
        return Vec::new();
    }
    vec![Hit { ta: clamp01(ta), tb: clamp01(tb), p: [as_[0] + r[0] * ta, as_[1] + r[1] * ta] }]
}

/// `lax(L, C)`: line–arc.
pub fn lax(l: &Value, c: &Value) -> Vec<Hit> {
    let d = sub(pe(l), ps(l));
    let cc = pc(c);
    let cr = num(c, "r");
    let f = sub(ps(l), cc);
    let a = dot(d, d);
    let b = 2.0 * dot(f, d);
    let cq = dot(f, f) - cr * cr;
    if a < 1e-30 {
        return Vec::new();
    }
    let mut disc = b * b - 4.0 * a * cq;
    let ld = js::sqrt(a);
    if disc < 0.0 {
        if disc > -4.0 * a * (2.0 * cr * TOL * 0.01) {
            disc = 0.0;
        } else {
            return Vec::new();
        }
    }
    let sq = js::sqrt(disc);
    let ts = if disc == 0.0 { vec![-b / (2.0 * a)] } else { vec![(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] };
    let mut out = Vec::new();
    let e = EPS + TOL * 0.01 / ld;
    for t in ts {
        if t < -e || t > 1.0 + e {
            continue;
        }
        let p = point_at(l, clamp01(t));
        let tb = arc_param(c, js::atan2(p[1] - cc[1], p[0] - cc[0]), EPS + TOL * 0.01 / cr);
        if tb < 0.0 {
            continue;
        }
        out.push(Hit { ta: clamp01(t), tb, p });
    }
    out
}

/// `aax(A, B)`: arc–arc.
pub fn aax(a: &Value, b: &Value) -> Vec<Hit> {
    let (ac, bc, ar, br) = (pc(a), pc(b), num(a, "r"), num(b, "r"));
    let d = dist(ac, bc);
    let mut out = Vec::new();
    if d < 1e-12 * js::max(1.0, ar) {
        if (ar - br).abs() > TOL * 0.1 {
            return Vec::new();
        }
        let (bs, be, as_, ae) = (ps(b), pe(b), ps(a), pe(a));
        for q in [bs, be] {
            let t = arc_param(a, js::atan2(q[1] - ac[1], q[0] - ac[0]), EPS);
            if t >= 0.0 {
                out.push(Hit { ta: t, tb: if q == bs { 0.0 } else { 1.0 }, p: q });
            }
        }
        for q in [as_, ae] {
            let t = arc_param(b, js::atan2(q[1] - bc[1], q[0] - bc[0]), EPS);
            if t >= 0.0 {
                out.push(Hit { ta: if q == as_ { 0.0 } else { 1.0 }, tb: t, p: q });
            }
        }
        return out;
    }
    if d > ar + br + TOL * 0.01 || d < (ar - br).abs() - TOL * 0.01 {
        return Vec::new();
    }
    let aa = (ar * ar - br * br + d * d) / (2.0 * d);
    let h2 = ar * ar - aa * aa;
    let h = if h2 > 0.0 { js::sqrt(h2) } else { 0.0 };
    let u = mul(sub(bc, ac), 1.0 / d);
    let m = add(ac, mul(u, aa));
    let n = left(u);
    let pts = if h > 1e-12 { vec![add(m, mul(n, h)), sub(m, mul(n, h))] } else { vec![m] };
    for p in pts {
        let ta = arc_param(a, js::atan2(p[1] - ac[1], p[0] - ac[0]), EPS + TOL * 0.01 / ar);
        let tb = arc_param(b, js::atan2(p[1] - bc[1], p[0] - bc[0]), EPS + TOL * 0.01 / br);
        if ta >= 0.0 && tb >= 0.0 {
            out.push(Hit { ta, tb, p });
        }
    }
    out
}

// ---------------------------------------------------------------- offsetting

/// `rawOffset(loop, d, open)`: raw offset pieces of one loop, d to its left (continuous closed curve; an open chain
/// has no corner after its last prim).
pub fn raw_offset(loop_: &[Value], d: f64, open: bool) -> Vec<Value> {
    let mut out = Vec::new();
    let n = loop_.len();
    for (i, p) in loop_.iter().enumerate() {
        let t0 = tangent_at(p, 0.0);
        let t1 = tangent_at(p, 1.0);
        let s = add(ps(p), mul(left(t0), d));
        let e = add(pe(p), mul(left(t1), d));
        if kind(p) == "L" {
            out.push(line(s, e));
        } else {
            let (r, a0, sw) = (num(p, "r"), num(p, "a0"), num(p, "sw"));
            let r2 = if sw > 0.0 { r - d } else { r + d };
            if r2 > 1e-9 {
                out.push(arc(pc(p), r2, a0, sw, Some(s), Some(e)));
            } else if r2 < -1e-9 {
                out.push(arc(pc(p), -r2, a0 + std::f64::consts::PI, sw, Some(s), Some(e)));
            }
        }
        if open && i == n - 1 {
            continue;
        }
        let q = &loop_[(i + 1) % n];
        let ta = t1;
        let tb = tangent_at(q, 0.0);
        let turn = js::atan2(crs(ta, tb), dot(ta, tb));
        if turn.abs() > 1e-12 {
            let v = pe(p);
            let na = left(ta);
            out.push(arc(v, d, js::atan2(na[1], na[0]), turn, Some(e), Some(add(ps(q), mul(left(tb), d)))));
        }
    }
    out.into_iter().filter(|p| length_of(p) > 1e-12).collect()
}

/// `splitAll(pieces)`: split every piece at its intersections with the others → sub-pieces.
pub fn split_all(pieces: &[Value]) -> Vec<Value> {
    let boxes: Vec<[f64; 4]> = pieces.iter().map(box_of).collect();
    let mut cuts: Vec<Vec<(f64, [f64; 2])>> = vec![Vec::new(); pieces.len()];
    let pad = JOIN;
    for i in 0..pieces.len() {
        let bi = boxes[i];
        for j in (i + 1)..pieces.len() {
            let bj = boxes[j];
            if bi[0] > bj[2] + pad || bj[0] > bi[2] + pad || bi[1] > bj[3] + pad || bj[1] > bi[3] + pad {
                continue;
            }
            for x in intersect(&pieces[i], &pieces[j]) {
                cuts[i].push((x.ta, x.p));
                cuts[j].push((x.tb, x.p));
            }
        }
    }
    let mut out = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let l = length_of(p);
        let mut ts: Vec<(f64, [f64; 2])> = cuts[i].iter().copied().filter(|(t, _)| t * l > JOIN && (1.0 - t) * l > JOIN).collect();
        ts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        let (mut t0, mut s) = (0.0, ps(p));
        for (t, q) in ts {
            if (t - t0) * l <= JOIN {
                continue;
            }
            out.push(sub_prim(p, t0, t, Some(s), Some(q)));
            t0 = t;
            s = q;
        }
        out.push(sub_prim(p, t0, 1.0, Some(s), Some(pe(p))));
    }
    out
}

/// `offsetRegion(loops, d, {tol})`: offset a region (loops oriented region-on-left) by d: d > 0 shrinks, d < 0 grows.
/// Empty when nothing is left.
pub fn offset_region(loops: &[Vec<Value>], d: f64, tol: f64) -> Vec<Vec<Value>> {
    if loops.is_empty() {
        return Vec::new();
    }
    if d.abs() < 1e-12 {
        return loops.to_vec();
    }
    let grow = d < 0.0;
    let a = d.abs();
    let src: Vec<Vec<Value>> = if grow { loops.iter().map(|l| reverse_loop(l)).collect() } else { loops.to_vec() };
    let mut raw = Vec::new();
    for l in &src {
        raw.extend(raw_offset(l, a, false));
    }
    let parts = split_all(&raw);
    let mut kept = Vec::new();
    for p in parts {
        let m = point_at(&p, 0.5);
        if dist_to_loops(m, loops, a - tol) < a - tol {
            continue;
        }
        if inside(loops, m) == grow {
            continue;
        }
        kept.push(p);
    }
    let clean = drop_opposed(&kept);
    let mut out: Vec<Vec<Value>> =
        chain(&clean).iter().map(|l| merge_loop(l)).filter(|l| !l.is_empty() && loop_area(l).abs() > 1e-10).collect();
    if grow {
        out = out.iter().map(|l| reverse_loop(l)).collect();
    }
    out
}

/// `offsetOpen(chainPrims, d)` (0.14 MW.308): an open chain offset d to the LEFT of its direction of travel. →
/// `Ok(path)` or `Err("vanishes" | "broken")`.
pub fn offset_open(chain_prims: &[Value], d: f64) -> Result<Vec<Value>, &'static str> {
    if chain_prims.is_empty() {
        return Err("vanishes");
    }
    if d < 1e-12 {
        return Ok(chain_prims.to_vec());
    }
    let raw = raw_offset(chain_prims, d, true);
    let parts = split_all(&raw);
    let one = [chain_prims.to_vec()];
    let keep: Vec<Value> = parts.into_iter().filter(|p| dist_to_loops(point_at(p, 0.5), &one, d - TOL) >= d - TOL).collect();
    if keep.is_empty() {
        return Err("vanishes");
    }
    let first = &chain_prims[0];
    let start = add(ps(first), mul(left(tangent_at(first, 0.0)), d));
    let last_p = &chain_prims[chain_prims.len() - 1];
    let end = add(pe(last_p), mul(left(tangent_at(last_p, 1.0)), d));
    let mut used = vec![false; keep.len()];
    let mut cur: Option<usize> = keep.iter().position(|p| dist(ps(p), start) < JOIN * 4.0);
    if cur.is_none() {
        return Err("broken");
    }
    let mut path: Vec<Value> = Vec::new();
    while let Some(c) = cur {
        used[c] = true;
        path.push(keep[c].clone());
        let e = pe(&keep[c]);
        if dist(e, end) < JOIN * 4.0 && used.iter().all(|u| *u) {
            break;
        }
        let mut best: Option<usize> = None;
        let mut bt = f64::NEG_INFINITY;
        let a = tangent_at(&keep[c], 1.0);
        for (j, q) in keep.iter().enumerate() {
            if used[j] || dist(ps(q), e) > JOIN * 4.0 {
                continue;
            }
            let b = tangent_at(q, 0.0);
            let tn = js::atan2(crs(a, b), dot(a, b));
            if tn > bt {
                bt = tn;
                best = Some(j);
            }
        }
        cur = best;
    }
    let last_e = path.last().map_or([f64::NAN, f64::NAN], pe);
    if !used.iter().all(|u| *u) || dist(last_e, end) > JOIN * 4.0 {
        return Err("broken");
    }
    for k in 1..path.len() {
        let pend = pe(&path[k - 1]);
        let q = path[k].clone();
        path[k] = rejoin(&q, pend, pe(&q));
    }
    Ok(path)
}

/// The prim q with new end points (`line(s, e)` or `arc(q.c, q.r, q.a0, q.sw, s, e)`).
fn rejoin(q: &Value, s: [f64; 2], e: [f64; 2]) -> Value {
    if kind(q) == "L" { line(s, e) } else { arc(pc(q), num(q, "r"), num(q, "a0"), num(q, "sw"), Some(s), Some(e)) }
}

/// `dropOpposed(pieces)`: remove pairs of coincident pieces running opposite ways (zero-width remains) and duplicates.
pub fn drop_opposed(pieces: &[Value]) -> Vec<Value> {
    let mut gone = vec![false; pieces.len()];
    let boxes: Vec<[f64; 4]> = pieces.iter().map(box_of).collect();
    for i in 0..pieces.len() {
        if gone[i] {
            continue;
        }
        for j in (i + 1)..pieces.len() {
            if gone[j] {
                continue;
            }
            let (bi, bj) = (boxes[i], boxes[j]);
            if (bi[0] - bj[0]).abs() > JOIN || (bi[1] - bj[1]).abs() > JOIN || (bi[2] - bj[2]).abs() > JOIN || (bi[3] - bj[3]).abs() > JOIN
            {
                continue;
            }
            let (a, b) = (&pieces[i], &pieces[j]);
            if kind(a) != kind(b) {
                continue;
            }
            let same = dist(ps(a), ps(b)) < JOIN && dist(pe(a), pe(b)) < JOIN;
            let opp = dist(ps(a), pe(b)) < JOIN && dist(pe(a), ps(b)) < JOIN;
            if !same && !opp {
                continue;
            }
            if dist_to_prim(point_at(b, 0.5), a) > JOIN {
                continue;
            }
            if same {
                gone[j] = true;
            } else {
                gone[i] = true;
                gone[j] = true;
                break;
            }
        }
    }
    pieces.iter().enumerate().filter(|(i, _)| !gone[*i]).map(|(_, p)| p.clone()).collect()
}

/// `chain(pieces)`: chain directed pieces end → start into closed loops (sharpest left turn at a junction).
pub fn chain(pieces: &[Value]) -> Vec<Vec<Value>> {
    use std::collections::HashMap;
    let mut used = vec![false; pieces.len()];
    let mut loops: Vec<Vec<Value>> = Vec::new();
    let g = JOIN * 10.0;
    let key = |x: f64| -> u64 { (js::round(x) + 0.0).to_bits() };
    let cell = |p: [f64; 2]| -> (f64, f64) { (js::round(p[0] / g) + 0.0, js::round(p[1] / g) + 0.0) };
    let mut starts: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        let (a, b) = cell(ps(p));
        starts.entry((key(a), key(b))).or_default().push(i);
    }
    let turn = |p: &Value, q: &Value| -> f64 {
        let a = tangent_at(p, 1.0);
        let b = tangent_at(q, 0.0);
        js::atan2(crs(a, b), dot(a, b))
    };
    for i0 in 0..pieces.len() {
        if used[i0] {
            continue;
        }
        let mut lp = vec![pieces[i0].clone()];
        used[i0] = true;
        let mut closed = false;
        for _guard in 0..100000 {
            let cur = lp[lp.len() - 1].clone();
            let cur_e = pe(&cur);
            let home = dist(cur_e, ps(&lp[0])) < JOIN * 4.0;
            let mut best: Option<usize> = None;
            let mut bt = if home { turn(&cur, &lp[0]) } else { f64::NEG_INFINITY };
            let (a, b) = cell(cur_e);
            let mut cands = Vec::new();
            for i in -1..=1 {
                for j in -1..=1 {
                    if let Some(v) = starts.get(&(key(a + f64::from(i)), key(b + f64::from(j)))) {
                        for &k in v {
                            if !used[k] && dist(ps(&pieces[k]), cur_e) < JOIN * 4.0 {
                                cands.push(k);
                            }
                        }
                    }
                }
            }
            for j in cands {
                let t = turn(&cur, &pieces[j]);
                if t > bt {
                    bt = t;
                    best = Some(j);
                }
            }
            match best {
                None => {
                    closed = home;
                    break;
                }
                Some(b) => {
                    used[b] = true;
                    lp.push(pieces[b].clone());
                }
            }
        }
        if !closed {
            continue;
        }
        let n = lp.len();
        for k in 0..n {
            let pe_ = pe(&lp[k]);
            let j = (k + 1) % n;
            let q = lp[j].clone();
            let e = if j == k { pe_ } else { pe(&q) };
            lp[j] = rejoin(&q, pe_, e);
        }
        loops.push(lp);
    }
    loops
}

/// `mergeLoop(loop)`: merge collinear lines and arcs on one circle; drop pieces shorter than the join tolerance.
pub fn merge_loop(loop_: &[Value]) -> Vec<Value> {
    let mut l: Vec<Value> = loop_.iter().filter(|p| length_of(p) > JOIN * 0.1).cloned().collect();
    if l.len() < 2 {
        return l;
    }
    let can = |p: &Value, q: &Value| -> bool {
        if kind(p) != kind(q) {
            return false;
        }
        if kind(p) == "L" {
            let u = unit(sub(pe(p), ps(p)));
            let v = unit(sub(pe(q), ps(q)));
            return dot(u, v) > 0.0 && crs(u, v).abs() < 1e-10 && dist_to_line_inf(pe(q), p) < 1e-9;
        }
        dist(pc(p), pc(q)) < 1e-9
            && (num(p, "r") - num(q, "r")).abs() < 1e-9
            && js::sign(num(p, "sw")) == js::sign(num(q, "sw"))
            && (num(p, "sw") + num(q, "sw")).abs() <= TAU + 1e-12
    };
    let join = |p: &Value, q: &Value| -> Value {
        if kind(p) == "L" {
            line(ps(p), pe(q))
        } else {
            arc(pc(p), num(p, "r"), num(p, "a0"), num(p, "sw") + num(q, "sw"), Some(ps(p)), Some(pe(q)))
        }
    };
    let mut changed = true;
    while changed && l.len() > 1 {
        changed = false;
        let mut out: Vec<Value> = Vec::new();
        for p in &l {
            if let Some(last) = out.last().filter(|last| can(last, p)) {
                let j = join(last, p);
                let n = out.len();
                out[n - 1] = j;
                changed = true;
            } else {
                out.push(p.clone());
            }
        }
        if out.len() > 1 && can(&out[out.len() - 1], &out[0]) {
            out[0] = join(&out[out.len() - 1], &out[0]);
            out.pop();
            changed = true;
        }
        l = out;
    }
    l
}

// ---------------------------------------------------------------- helpers for paths

/// `startNearest(loop, q)`: start a closed loop at the point nearest q (splitting the prim there) → `(loop, d)`;
/// `None` for an empty loop (the JS throws).
pub fn start_nearest(loop_: &[Value], q: [f64; 2]) -> Option<(Vec<Value>, f64)> {
    let mut best: Option<(usize, Value)> = None;
    for (i, p) in loop_.iter().enumerate() {
        let c = closest_on_prim(q, p);
        if best.as_ref().is_none_or(|(_, b)| num(&c, "d") < num(b, "d") - 1e-12) {
            best = Some((i, c));
        }
    }
    let (bi, bc) = best?;
    let (bt, bd) = (num(&bc, "t"), num(&bc, "d"));
    let bp = pt2_of(bc.get("p").unwrap_or(&Value::Null));
    let p = &loop_[bi];
    let l = length_of(p);
    let rest: Vec<Value> = loop_[bi + 1..].iter().chain(loop_[..bi].iter()).cloned().collect();
    if bt * l <= JOIN {
        let mut v = vec![p.clone()];
        v.extend(rest);
        return Some((v, bd));
    }
    if (1.0 - bt) * l <= JOIN {
        let mut v = rest;
        v.push(p.clone());
        return Some((v, bd));
    }
    let x = bp;
    if kind(p) == "A" && num(p, "sw").abs() >= TAU - 1e-12 {
        let c = pc(p);
        let a = js::atan2(x[1] - c[1], x[0] - c[0]);
        let mut v = vec![arc(c, num(p, "r"), a, num(p, "sw"), Some(x), Some(x))];
        v.extend(rest);
        return Some((v, bd));
    }
    let mut v = vec![sub_prim(p, bt, 1.0, Some(x), Some(pe(p)))];
    v.extend(rest);
    v.push(sub_prim(p, 0.0, bt, Some(ps(p)), Some(x)));
    Some((v, bd))
}

/// `limitArcs(loop, maxSweep)`: split arcs so none sweeps more than `max_sweep` (JS default π).
pub fn limit_arcs(l: &[Value], max_sweep: f64) -> Vec<Value> {
    let mut out = Vec::new();
    for p in l {
        let sw = num(p, "sw");
        if kind(p) != "A" || sw.abs() <= max_sweep + 1e-12 {
            out.push(p.clone());
            continue;
        }
        let n = js::count(js::max(0.0, (sw.abs() / max_sweep - 1e-12).ceil()), 100_000);
        let (c, r, a0) = (pc(p), num(p, "r"), num(p, "a0"));
        let mut s = ps(p);
        for i in 0..n {
            let (i_f, n_f) = (js::f(i), js::f(n));
            let e = if i + 1 == n { pe(p) } else { polar(c, r, a0 + sw * (i_f + 1.0) / n_f) };
            out.push(arc(c, r, a0 + sw * i_f / n_f, sw / n_f, Some(s), Some(e)));
            s = e;
        }
    }
    out
}

/// `samplePrim(p, tol, maxStep)`: points along a prim no farther than chord tolerance `tol` from it.
pub fn sample_prim(p: &Value, tol: f64, max_step: f64) -> Vec<[f64; 2]> {
    let l = length_of(p);
    let n = if kind(p) == "L" {
        js::count(js::max(1.0, (l / max_step).ceil()), 2_000_000)
    } else {
        let r = num(p, "r");
        let da = if r > tol { 2.0 * js::acos(js::max(-1.0, 1.0 - tol / r)) } else { std::f64::consts::PI / 2.0 };
        js::count(js::max(2.0, js::max((num(p, "sw").abs() / da).ceil(), (l / max_step).ceil())), 2_000_000)
    };
    (0..=n).map(|i| point_at(p, js::f(i) / js::f(n))).collect()
}
