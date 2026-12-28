//! sheet-loft.js — 0.16 MW.1431: Lofted sheet. A wall between two profiles on different planes, made of flat strips and
//! bends to a chord tolerance, and its development (DOM-free; no kernel).
//!
//! * [`loft_profile`]: one chain of lines, arcs, circles and splines, in 3D.
//! * [`build_loft`]: panels, bends (in wall order), mesh, surfaces, chords, fans, reliefs and the outline.
//!
//! Matching: each profile is cut at its corners into spans. Same number of spans: span to span in order. Different
//! numbers: by share of length, and a corner that meets the inside of a curve gets a fan. An arc is cut into the least
//! number of chords within the tolerance. The wall: a flat four-sided piece when its four points lie in one plane within a
//! hundredth of the tolerance, else two triangles; a fold of half a degree or more is a bend of the sheet's inside radius.
//! The flat: the pieces are laid one after another in the plane with the bend allowance between them.
//!
//! Refusals are an `Err(LoftErr)` with the code (and fills) `sheet-mesh.js` puts in words.
//!
//! Not ported: an ellipse or other non-spline curved sketch entity (`curveBS` of sketch.js has no Rust twin; the profile
//! is refused with the code `ellipse`) and sketch block instances (`sketch-block.js` is not in the tree; refused with
//! `blocks`).

use crate::js;
use crate::jv;
use crate::kernel::{surf_cylinder, surf_other, surf_plane};
use crate::sketch::{self, Ent};
use crate::spline::{self, P2};
use crate::vec::{self as v, Frame, V3};
use serde_json::Value;
use std::rc::Rc;

const DEG: f64 = core::f64::consts::PI / 180.0;
const TAU: f64 = 2.0 * core::f64::consts::PI;
/// A smaller fold (degrees) is no bend.
pub const LOFT_MERGE: f64 = 0.5;
pub const LOFT_CHORDS_MAX: f64 = 720.0;

/// A refusal: the code and its fills (`{ max }`, `{ relief }`).
#[derive(Clone, Debug, PartialEq)]
pub struct LoftErr {
    pub code: String,
    pub params: Vec<(String, f64)>,
}

fn refuse<T>(code: &str) -> Result<T, LoftErr> {
    Err(LoftErr { code: code.to_string(), params: vec![] })
}
fn refuse_with<T>(code: &str, k: &str, x: f64) -> Result<T, LoftErr> {
    Err(LoftErr { code: code.to_string(), params: vec![(k.to_string(), x)] })
}

fn wrap(x: f64) -> f64 {
    ((x % TAU) + TAU) % TAU
}
fn d2(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}

// ================================================================ profiles

/// The kind of a profile segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegTy {
    Line,
    Arc,
    Curve,
}

/// One segment of a profile: its kind, radius (arcs), length and the point at the fraction `f`.
#[derive(Clone)]
pub struct Seg {
    pub ty: SegTy,
    pub r: f64,
    pub len: f64,
    at_fn: Rc<dyn Fn(f64) -> V3>,
}

impl Seg {
    pub fn at(&self, f: f64) -> V3 {
        (self.at_fn)(f)
    }
}

fn line_seg(a: V3, b: V3) -> Seg {
    Seg { ty: SegTy::Line, r: f64::NAN, len: v::len(v::sub(b, a)), at_fn: Rc::new(move |f| v::add(a, v::mul(v::sub(b, a), f))) }
}
fn arc_seg(frame: Frame, c: P2, r: f64, a0: f64, sw: f64) -> Seg {
    Seg {
        ty: SegTy::Arc,
        r,
        len: r * sw.abs(),
        at_fn: Rc::new(move |f| v::to_world(&frame, c[0] + r * js::cos(a0 + sw * f), c[1] + r * js::sin(a0 + sw * f))),
    }
}
fn poly_seg(pts: Vec<V3>) -> Seg {
    let mut cum = vec![0.0];
    for i in 1..pts.len() {
        cum.push(cum[i - 1] + v::len(v::sub(pts[i], pts[i - 1])));
    }
    let len = cum[cum.len() - 1];
    Seg {
        ty: SegTy::Curve,
        r: f64::NAN,
        len,
        at_fn: Rc::new(move |f| {
            let s = js::max(0.0, js::min(1.0, f)) * len;
            let (mut lo, mut hi) = (0usize, cum.len() - 1);
            while hi - lo > 1 {
                let m = (lo + hi) >> 1;
                if cum[m] <= s {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let d = cum[hi] - cum[lo];
            let k = (s - cum[lo]) / if d == 0.0 || d.is_nan() { 1.0 } else { d };
            v::add(pts[lo], v::mul(v::sub(pts[hi], pts[lo]), k))
        }),
    }
}
fn sub_seg(s: &Seg, f0: f64, f1: f64) -> Seg {
    let inner = s.clone();
    Seg { ty: s.ty, r: s.r, len: s.len * (f1 - f0), at_fn: Rc::new(move |f| inner.at(f0 + (f1 - f0) * f)) }
}
fn rev_seg(s: &Seg) -> Seg {
    let inner = s.clone();
    Seg { ty: s.ty, r: s.r, len: s.len, at_fn: Rc::new(move |f| inner.at(1.0 - f)) }
}
fn reversed(segs: &[Seg]) -> Vec<Seg> {
    segs.iter().rev().map(rev_seg).collect()
}
fn length_of(segs: &[Seg]) -> f64 {
    segs.iter().fold(0.0, |s, x| s + x.len)
}

/// `pointAlong(segs, s)`: the point at length `s` along the chain.
fn point_along(segs: &[Seg], s: f64) -> Option<V3> {
    let mut x = 0.0;
    for (i, g) in segs.iter().enumerate() {
        if s <= x + g.len || i == segs.len() - 1 {
            return Some(g.at(js::max(0.0, js::min(1.0, (s - x) / g.len))));
        }
        x += g.len;
    }
    None
}
fn pa(segs: &[Seg], s: f64) -> V3 {
    point_along(segs, s).unwrap_or([f64::NAN; 3])
}

/// `cutOut(segs, from, len)`: the chain from length `from`, `len` long (a closed chain runs round).
fn cut_out(segs: &[Seg], from: f64, len: f64) -> Vec<Seg> {
    let total = length_of(segs);
    let eps = 1e-9 * total;
    let mut start = ((from % total) + total) % total;
    let mut left = len;
    let mut x = 0.0;
    let mut i = 0usize;
    if segs.len() == 1 {
        let g = segs[0].clone();
        return vec![Seg {
            ty: g.ty,
            r: g.r,
            len,
            at_fn: Rc::new(move |f| {
                let u = (start + len * f) / total;
                g.at(if u > 1.0 { u - 1.0 } else { u })
            }),
        }];
    }
    while i < segs.len() && start >= x + segs[i].len - eps {
        x += segs[i].len;
        i += 1;
    }
    if i >= segs.len() {
        i = 0;
        x = 0.0;
        start = 0.0;
    }
    let mut off = start - x;
    let mut out = Vec::new();
    let mut n = 0usize;
    while left > eps && n <= segs.len() + 1 {
        let g = &segs[i];
        let take = js::min(left, g.len - off);
        if take > eps {
            out.push(if off <= eps && take >= g.len - eps { g.clone() } else { sub_seg(g, off / g.len, (off + take) / g.len) });
        }
        left -= take;
        off = 0.0;
        n += 1;
        i = (i + 1) % segs.len();
    }
    out
}

/// A loft profile: its chain, whether it is closed and the plane it lies in.
#[derive(Clone)]
pub struct Profile {
    pub segs: Vec<Seg>,
    pub closed: bool,
    pub plane_o: V3,
    pub plane_n: V3,
}

enum Raw {
    Whole(Seg),
    Chain { a: P2, b: P2, seg: Box<dyn Fn(bool) -> Seg> },
}

/// `loftProfile(sketch, frame, tol)`: the sketch's curves as one chain. `tol`: how close a spline is followed.
pub fn loft_profile(sk: &Value, frame: &Frame, tol: f64) -> Result<Profile, LoftErr> {
    if !jv::arr(sk.get("blocks")).is_empty() {
        return refuse("blocks");
    }
    let mut raw: Vec<Raw> = Vec::new();
    let fr = *frame;
    for e in jv::arr(sk.get("entities")) {
        let ty = jv::s(e, "type");
        if jv::truthy(e.get("construction")) || ty == "point" || ty == "text" {
            continue;
        }
        if ty == "line" {
            let a = sketch::pxy(sk, jv::s(e, "p1"));
            let b = sketch::pxy(sk, jv::s(e, "p2"));
            raw.push(Raw::Chain {
                a,
                b,
                seg: Box::new(move |fwd| {
                    let (pa_, pb_) = (v::to_world(&fr, a[0], a[1]), v::to_world(&fr, b[0], b[1]));
                    if fwd { line_seg(pa_, pb_) } else { line_seg(pb_, pa_) }
                }),
            });
        } else if ty == "arc" || ty == "circle" {
            let c = sketch::pxy(sk, jv::s(e, "c"));
            if ty == "circle" {
                raw.push(Raw::Whole(arc_seg(fr, c, jv::n(e, "r"), 0.0, TAU)));
                continue;
            }
            let s = sketch::pxy(sk, jv::s(e, "s"));
            let en = sketch::pxy(sk, jv::s(e, "e"));
            let r = d2(s, c);
            let a0 = js::atan2(s[1] - c[1], s[0] - c[0]);
            let mut sw = wrap(js::atan2(en[1] - c[1], en[0] - c[0]) - a0);
            if sw < 1e-9 {
                sw = TAU;
            }
            raw.push(Raw::Chain {
                a: s,
                b: en,
                seg: Box::new(move |fwd| if fwd { arc_seg(fr, c, r, a0, sw) } else { arc_seg(fr, c, r, a0 + sw, -sw) }),
            });
        } else {
            if ty != "spline" {
                return refuse("ellipse");
            }
            let Ok(curve) = sketch::spline_curve(sk, &Ent::E(e)) else { return refuse("chain") };
            let pts = spline::tessellate_tol(&curve, js::max(tol / 4.0, 1e-4));
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            let seg = poly_seg(pts.iter().map(|p| v::to_world(&fr, p[0], p[1])).collect());
            if d2(a, b) < 1e-7 {
                raw.push(Raw::Whole(seg));
            } else {
                raw.push(Raw::Chain { a, b, seg: Box::new(move |fwd| if fwd { seg.clone() } else { rev_seg(&seg) }) });
            }
        }
    }
    if raw.is_empty() {
        return refuse("empty");
    }
    let whole: Vec<&Seg> = raw.iter().filter_map(|x| if let Raw::Whole(s) = x { Some(s) } else { None }).collect();
    let (mut segs, closed): (Vec<Seg>, bool);
    if !whole.is_empty() {
        if raw.len() > 1 {
            return refuse("chain");
        }
        segs = vec![whole[0].clone()];
        closed = true;
    } else {
        let ends_of: Vec<(P2, P2, &dyn Fn(bool) -> Seg)> = raw
            .iter()
            .filter_map(|x| if let Raw::Chain { a, b, seg } = x { Some((*a, *b, &**seg as &dyn Fn(bool) -> Seg)) } else { None })
            .collect();
        let tol2 = 1e-6 * js::max(1.0, js::max_of(ends_of.iter().flat_map(|(a, b, _)| [js::hypot2(a[0], a[1]), js::hypot2(b[0], b[1])])));
        let same = |a: P2, b: P2| d2(a, b) <= tol2;
        let degree = |p: P2| ends_of.iter().fold(0, |k, s| k + i32::from(same(s.0, p)) + i32::from(same(s.1, p)));
        if ends_of.iter().any(|s| degree(s.0) > 2 || degree(s.1) > 2 || same(s.0, s.1)) {
            return refuse("chain");
        }
        let ends: Vec<P2> = ends_of.iter().flat_map(|s| [s.0, s.1]).filter(|p| degree(*p) == 1).collect();
        if !ends.is_empty() && ends.len() != 2 {
            return refuse("chain");
        }
        closed = ends.is_empty();
        let near =
            |list: Vec<P2>| list.into_iter().reduce(|q, p| if js::hypot2(p[0], p[1]) < js::hypot2(q[0], q[1]) - tol2 { p } else { q });
        let all: Vec<P2> = ends_of.iter().flat_map(|s| [s.0, s.1]).collect();
        let Some(mut cur) = near(if closed { all } else { ends }) else { return refuse("chain") };
        let mut used = vec![false; ends_of.len()];
        segs = Vec::new();
        while used.iter().any(|u| !u) {
            let Some(i) = ends_of.iter().enumerate().position(|(k, s)| !used[k] && (same(s.0, cur) || same(s.1, cur))) else {
                return refuse("chain");
            };
            used[i] = true;
            let fwd = same(ends_of[i].0, cur);
            segs.push((ends_of[i].2)(fwd));
            cur = if fwd { ends_of[i].1 } else { ends_of[i].0 };
        }
    }
    if segs.iter().any(|s| !(s.len > 1e-6)) {
        segs.retain(|s| s.len > 1e-6);
    }
    if closed {
        let l = length_of(&segs);
        let pts: Vec<P2> = (0..180).map(|i| v::to_plane(frame, pa(&segs, l * js::f(i) / 180.0))).collect();
        let area = pts.iter().enumerate().fold(0.0, |s, (i, p)| {
            let q = pts[(i + 1) % pts.len()];
            s + p[0] * q[1] - q[0] * p[1]
        });
        if area < 0.0 {
            segs = reversed(&segs);
        }
    }
    Ok(Profile { segs, closed, plane_o: frame.o, plane_n: v::norm(v::cross(frame.x, frame.y)) })
}

/// `loftPointAt(profile, share)`: the point at that share of the profile's length.
pub fn loft_point_at(p: &Profile, share: f64) -> V3 {
    pa(&p.segs, length_of(&p.segs) * share)
}

/// `loftShareOf(profile, p)`: the share of a profile's length nearest to the point `p`.
pub fn loft_share_of(segs: &[Seg], p: V3) -> f64 {
    let l = length_of(segs);
    let look = |from: f64, to: f64, n: usize, mut best: f64, mut far: f64| -> (f64, f64) {
        for i in 0..=n {
            let s = from + (to - from) * js::f(i) / js::f(n);
            let d = v::len(v::sub(pa(segs, ((s % l) + l) % l), p));
            if d < far - 1e-12 {
                far = d;
                best = s;
            }
        }
        (best, far)
    };
    let (b0, f0) = look(0.0, l, 720, 0.0, f64::INFINITY);
    let (best, _) = look(b0 - l / 720.0, b0 + l / 720.0, 200, b0, f0);
    (((best % l) + l) % l) / l
}

// ================================================================ matching

fn tangent(seg: &Seg, at0: bool) -> V3 {
    v::norm(if at0 { v::sub(seg.at(1e-5), seg.at(0.0)) } else { v::sub(seg.at(1.0), seg.at(1.0 - 1e-5)) })
}

#[derive(Clone)]
struct Part {
    g: Seg,
    from: f64,
    to: f64,
}

struct Shares {
    l: f64,
    parts: Vec<Part>,
    corners: Vec<f64>,
    segs: Vec<Seg>,
}

impl Shares {
    fn at(&self, s: f64) -> V3 {
        pa(&self.segs, s * self.l)
    }
}

fn shares(segs: &[Seg]) -> Shares {
    let l = length_of(segs);
    let mut parts = Vec::new();
    let mut corners = Vec::new();
    let mut x = 0.0;
    for (i, g) in segs.iter().enumerate() {
        parts.push(Part { g: g.clone(), from: x / l, to: (x + g.len) / l });
        if i > 0 && v::dot(tangent(&segs[i - 1], false), tangent(g, true)) < js::cos(DEG) {
            corners.push(x / l);
        }
        x += g.len;
    }
    Shares { l, parts, corners, segs: segs.to_vec() }
}

fn part_at(p: &Shares, s: f64) -> Part {
    p.parts.iter().find(|x| s < x.to).or(p.parts.last()).cloned().unwrap_or(Part { g: line_seg([0.0; 3], [0.0; 3]), from: 0.0, to: 0.0 })
}

/// `curvedRun(P, s)`: the stretch of curves (no corner inside) holding share `s`, or none when `s` is on a straight piece.
fn curved_run(p: &Shares, s: f64) -> Option<[f64; 2]> {
    let i = p.parts.iter().position(|x| s > x.from + 1e-7 && s < x.to - 1e-7);
    let j = match i {
        Some(i) => Some(i),
        None => p.parts.iter().position(|x| (s - x.to).abs() <= 1e-7),
    }?;
    if p.parts[j].g.ty == SegTy::Line {
        return None;
    }
    if i.is_none() && p.parts.get(j + 1).is_none_or(|n| n.g.ty == SegTy::Line) {
        return None;
    }
    let cut = |k: usize| p.corners.iter().any(|c| (c - p.parts[k].from).abs() < 1e-9);
    let (mut a, mut b) = (j, j);
    while a > 0 && !cut(a) && p.parts[a - 1].g.ty != SegTy::Line {
        a -= 1;
    }
    while b + 1 < p.parts.len() && !cut(b + 1) && p.parts[b + 1].g.ty != SegTy::Line {
        b += 1;
    }
    Some([p.parts[a].from, p.parts[b].to])
}

#[derive(Clone, Copy)]
struct Ev {
    s: f64,
    a: bool,
    pair: Option<[f64; 2]>,
}

fn match_knots(a: &Shares, b: &Shares) -> (Vec<[f64; 2]>, usize) {
    if a.corners.len() == b.corners.len() {
        let mut k = vec![[0.0, 0.0]];
        k.extend(a.corners.iter().zip(&b.corners).map(|(x, y)| [*x, *y]));
        k.push([1.0, 1.0]);
        return (k, 0);
    }
    let mut events: Vec<Ev> = a
        .corners
        .iter()
        .map(|s| Ev { s: *s, a: true, pair: None })
        .chain(b.corners.iter().map(|s| Ev { s: *s, a: false, pair: None }))
        .collect();
    events.sort_by(|x, y| x.s.partial_cmp(&y.s).unwrap_or(core::cmp::Ordering::Equal));
    let mut i = 0;
    while i + 1 < events.len() {
        let (e0, e1) = (events[i], events[i + 1]);
        let both_a = e0.a && e1.a && e0.pair.is_none() && e1.pair.is_none();
        let both_b = !e0.a && !e1.a && e0.pair.is_none() && e1.pair.is_none();
        if e1.s - e0.s < 1e-3 && !both_a && !both_b {
            let (x, y) = if e0.a { (e0, e1) } else { (e1, e0) };
            events.splice(i..i + 2, [Ev { s: x.s, a: false, pair: Some([x.s, y.s]) }]);
        }
        i += 1;
    }
    let mut knots: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    let mut fans = 0;
    for i in 0..events.len() {
        let ev = events[i];
        let prev = if i > 0 { events[i - 1].s } else { 0.0 };
        let next = if i + 1 < events.len() { events[i + 1].s } else { 1.0 };
        let last = knots[knots.len() - 1];
        if let Some(p) = ev.pair {
            knots.push(p);
            continue;
        }
        let q = if ev.a { b } else { a };
        let run = curved_run(q, ev.s);
        let mut put = |p: f64, qq: f64| knots.push(if ev.a { [p, qq] } else { [qq, p] });
        let Some(run) = run else {
            put(ev.s, ev.s);
            continue;
        };
        let had = if ev.a { last[1] } else { last[0] };
        let q0 = js::max(js::max(had, run[0]), if i > 0 { (prev + ev.s) / 2.0 } else { 0.0 });
        let q1 = js::min(run[1], if i + 1 < events.len() { (ev.s + next) / 2.0 } else { 1.0 });
        put(ev.s, js::min(q0, ev.s));
        put(ev.s, js::max(q1, ev.s));
        fans += 1;
    }
    knots.push([1.0, 1.0]);
    (knots, fans)
}

/// `chordCount(seg, f0, f1, tol)`: how many chords a piece of a segment needs to stand no further than `tol` from it.
pub fn chord_count(seg: &Seg, f0: f64, f1: f64, tol: f64) -> f64 {
    if seg.ty == SegTy::Line {
        return 1.0;
    }
    let portion = f1 - f0;
    let len = seg.len * portion;
    if seg.ty == SegTy::Arc {
        let angle = len / seg.r;
        let quarter = (angle / (core::f64::consts::PI / 2.0) - 1e-9).ceil();
        let half = js::acos(js::max(-1.0, 1.0 - tol / seg.r));
        return js::max(js::max(1.0, quarter), (angle / (2.0 * half) - 1e-9).ceil());
    }
    for n in 1..256usize {
        let nf = js::f(n);
        let mut worst: f64 = 0.0;
        let mut i = 0usize;
        while i < n && worst <= tol {
            let a = seg.at(f0 + portion * js::f(i) / nf);
            let b = seg.at(f0 + portion * js::f(i + 1) / nf);
            let ab = v::sub(b, a);
            let l0 = v::len(ab);
            let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
            for k in 1..8usize {
                let q = v::sub(seg.at(f0 + portion * (js::f(i) + js::f(k) / 8.0) / nf), a);
                worst = js::max(worst, v::len(v::cross(q, ab)) / l);
            }
            i += 1;
        }
        if worst <= tol {
            return nf;
        }
    }
    256.0
}

fn match_points(a: &Shares, b: &Shares, knots: &[[f64; 2]], tol: f64) -> Result<Vec<[V3; 2]>, LoftErr> {
    let mut out = vec![[a.at(0.0), b.at(0.0)]];
    for i in 0..knots.len().saturating_sub(1) {
        let [a0, b0] = knots[i];
        let [a1, b1] = knots[i + 1];
        let (da, db) = (a1 - a0, b1 - b0);
        if da < 1e-9 && db < 1e-9 {
            continue;
        }
        let mut us = vec![0.0, 1.0];
        for (p, s0, ds) in [(a, a0, da), (b, b0, db)] {
            if ds > 1e-9 {
                for part in &p.parts {
                    let u = (part.to - s0) / ds;
                    if u > 1e-7 && u < 1.0 - 1e-7 {
                        us.push(u);
                    }
                }
            }
        }
        us.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
        let reach = js::max(da * a.l, db * b.l);
        let least = if reach > 0.0 { js::min(0.2, tol / reach) } else { 0.0 };
        let mut k = us.len() as isize - 2;
        while k > 0 {
            let ku = k as usize;
            if us[ku + 1] - us[ku] < least || us[ku] < least {
                us.remove(ku);
            }
            k -= 1;
        }
        for k in 0..us.len().saturating_sub(1) {
            let (u0, u1) = (us[k], us[k + 1]);
            if u1 - u0 < 1e-7 {
                continue;
            }
            let mut n = 1.0;
            for (p, s0, ds) in [(a, a0, da), (b, b0, db)] {
                if ds <= 1e-9 {
                    continue;
                }
                let x = s0 + ds * u0;
                let y = s0 + ds * u1;
                let part = part_at(p, (x + y) / 2.0);
                let w = part.to - part.from;
                n = js::max(n, chord_count(&part.g, js::max(0.0, (x - part.from) / w), js::min(1.0, (y - part.from) / w), tol));
            }
            if js::f(out.len()) + n > LOFT_CHORDS_MAX + 1.0 {
                return refuse_with("too_fine", "max", LOFT_CHORDS_MAX);
            }
            for j in 1..=js::usize_of(js::i64_of(n)) {
                let u = u0 + (u1 - u0) * js::f(j) / n;
                out.push([a.at(js::min(1.0, a0 + da * u)), b.at(js::min(1.0, b0 + db * u))]);
            }
        }
    }
    Ok(out)
}

// ================================================================ the two paths

fn samples(segs: &[Seg], n: usize) -> Vec<V3> {
    let l = length_of(segs);
    (0..=n).map(|i| pa(segs, l * js::f(i) / js::f(n))).collect()
}
fn centroid(pts: &[V3]) -> V3 {
    v::mul(pts.iter().fold([0.0; 3], |s, p| v::add(s, *p)), 1.0 / js::f(pts.len()))
}
fn newell(pts: &[V3]) -> V3 {
    let c = centroid(pts);
    pts.iter().enumerate().fold([0.0; 3], |s, (i, p)| v::add(s, v::cross(v::sub(*p, c), v::sub(pts[(i + 1) % pts.len()], c))))
}

/// The seam of a closed loft: the share of profile A's length it starts at, and the gap.
#[derive(Clone, Copy, Debug)]
pub struct Seam {
    pub at: f64,
    pub gap: f64,
}

/// The options of [`build_loft`].
pub struct LoftOpts<'a> {
    pub id: String,
    pub tol: f64,
    /// sheet thickness
    pub t: f64,
    /// inside radius as drawn
    pub r: f64,
    pub reverse: bool,
    pub formed: bool,
    pub seam: Option<Seam>,
    pub start_a: Option<f64>,
    pub start_b: Option<f64>,
    pub flip_b: bool,
    /// size of the round relief at a fan corner, mm
    pub relief: f64,
    /// `allow(theta)` → `{ ba, deduction, from }`
    pub allow: &'a dyn Fn(f64) -> Value,
    /// `segCount(theta)`
    pub seg_count: &'a dyn Fn(f64) -> f64,
}

fn paths(a_: &Profile, b_: &Profile, o: &LoftOpts) -> Result<(Vec<Seg>, Vec<Seg>), LoftErr> {
    if a_.closed != b_.closed {
        return refuse("kinds");
    }
    let mut a = a_.segs.clone();
    let mut b = b_.segs.clone();
    if v::dot(a_.plane_n, b_.plane_n).abs() > 1.0 - 1e-9 && v::dot(v::sub(b_.plane_o, a_.plane_o), a_.plane_n).abs() < 1e-6 {
        return refuse("one_plane");
    }
    if a_.closed {
        let Some(seam) = o.seam else { return refuse("seam") };
        if !(seam.gap > 0.0) {
            return refuse("gap");
        }
        let (la, lb) = (length_of(&a), length_of(&b));
        let gap = seam.gap;
        if !(gap < 0.5 * js::min(la, lb)) {
            return refuse("gap_long");
        }
        let mut pa_ = samples(&a, 180);
        pa_.pop();
        let mut pb_ = samples(&b, 180);
        pb_.pop();
        if v::dot(newell(&pa_), newell(&pb_)) < 0.0 {
            b = reversed(&b);
        }
        if o.flip_b {
            b = reversed(&b);
        }
        let at = seam.at * la;
        let b_at = if let Some(sb) = o.start_b {
            sb * lb
        } else {
            let target = v::add(v::sub(pa(&a, at), centroid(&pa_)), centroid(&pb_));
            loft_share_of(&b, target) * lb
        };
        return Ok((cut_out(&a, at + gap / 2.0, la - gap), cut_out(&b, b_at + gap / 2.0, lb - gap)));
    }
    let chord = |s: &[Seg]| v::sub(pa(s, length_of(s)), pa(s, 0.0));
    if v::dot(chord(&a), chord(&b)) < 0.0 {
        b = reversed(&b);
    }
    if o.start_a.is_some_and(|x| x >= 0.5) {
        a = reversed(&a);
    }
    if o.start_b.is_some_and(|x| x >= 0.5) {
        b = reversed(&b);
    }
    if o.flip_b {
        b = reversed(&b);
    }
    Ok((a, b))
}

fn seg_dist(p1: V3, q1: V3, p2: V3, q2: V3) -> f64 {
    let (u, vv, w) = (v::sub(q1, p1), v::sub(q2, p2), v::sub(p1, p2));
    let (a, b, c, d, e) = (v::dot(u, u), v::dot(u, vv), v::dot(vv, vv), v::dot(u, w), v::dot(vv, w));
    let dd = a * c - b * b;
    let clamp = |x: f64| js::max(0.0, js::min(1.0, x));
    let nz = |x: f64| if x == 0.0 || x.is_nan() { 1.0 } else { x };
    let mut s = if dd > 1e-12 * a * c { clamp((b * e - c * d) / dd) } else { 0.0 };
    let t = clamp((b * s + e) / nz(c));
    s = clamp((b * t - d) / nz(a));
    v::len(v::sub(v::add(p1, v::mul(u, s)), v::add(p2, v::mul(vv, t))))
}

fn crossed(pairs: &[[V3; 2]]) -> bool {
    let mut sum = 0.0;
    let size = js::max(1.0, js::max_of(pairs.iter().map(|[a, b]| v::len(v::sub(*a, *b)))));
    for i in 0..pairs.len().saturating_sub(1) {
        let da = v::sub(pairs[i + 1][0], pairs[i][0]);
        let db = v::sub(pairs[i + 1][1], pairs[i][1]);
        let l = v::len(da) * v::len(db);
        if l > 1e-12 {
            let c = v::dot(da, db) / l;
            sum += c * js::min(v::len(da), v::len(db));
            if c < -0.5 {
                return true;
            }
        }
    }
    if sum < 0.0 {
        return true;
    }
    let ends = |x: V3, y: V3| v::len(v::sub(x, y)) < 1e-6 * size;
    for i in 0..pairs.len() {
        for j in (i + 2)..pairs.len() {
            let [a, b] = pairs[i];
            let [c, d] = pairs[j];
            if ends(a, c) || ends(b, d) {
                continue;
            }
            if seg_dist(a, b, c, d) < 1e-6 * size {
                return true;
            }
        }
    }
    false
}

// ================================================================ the flat pieces

/// A flat piece between matched chord ends: point ids of its entry and exit lines, its corners and its normal.
#[derive(Clone, Debug)]
struct Facet {
    inn: [usize; 2],
    out: [usize; 2],
    verts: Vec<V3>,
    n: V3,
}

fn key3(p: V3) -> [i64; 3] {
    [0, 1, 2].map(|i| js::i64_of(js::round(p[i] * 1e6)))
}

fn facets_of(pairs: &[[V3; 2]], tol: f64) -> (Vec<V3>, Vec<Facet>) {
    let mut pts: Vec<V3> = Vec::new();
    let mut keys: Vec<([i64; 3], usize)> = Vec::new();
    let mut id = |p: V3, pts: &mut Vec<V3>| -> usize {
        let k = key3(p);
        if let Some((_, i)) = keys.iter().find(|(kk, _)| *kk == k) {
            return *i;
        }
        let i = pts.len();
        pts.push(p);
        keys.push((k, i));
        i
    };
    let mut line: Vec<[V3; 2]> = pairs.to_vec();
    for i in 0..line.len().saturating_sub(1) {
        let [a0, b0] = line[i];
        let [a1, b1] = line[i + 1];
        if v::len(v::sub(a1, a0)) < 1e-6 || v::len(v::sub(b1, b0)) < 1e-6 {
            continue;
        }
        let n = v::norm(v::cross(v::sub(a1, a0), v::sub(b0, a0)));
        let d = v::dot(v::sub(b1, a0), n);
        if d.abs() <= tol / 100.0 || d.abs() > tol {
            continue;
        }
        let short = v::len(v::sub(b1, a0)) <= v::len(v::sub(a1, b0));
        let [p, q, x] = if short { [a0, b1, b0] } else { [a1, b0, a0] };
        let e = v::norm(v::sub(q, p));
        let n1 = v::norm(v::cross(e, v::sub(x, p)));
        let n2 = v::norm(v::cross(e, v::sub(if short { a1 } else { b1 }, p)));
        if v::dot(n1, n2).abs() < js::cos(LOFT_MERGE * DEG) {
            continue;
        }
        line[i + 1] = [a1, v::sub(b1, v::mul(n, d))];
    }
    let ids: Vec<[usize; 2]> = line.iter().map(|[a, b]| [id(*a, &mut pts), id(*b, &mut pts)]).collect();
    let mut facets: Vec<Facet> = Vec::new();
    let push = |inn: [usize; 2], out: [usize; 2], pts: &Vec<V3>, facets: &mut Vec<Facet>| {
        let mut uniq: Vec<usize> = Vec::new();
        for i in [inn[0], out[0], out[1], inn[1]] {
            if !uniq.contains(&i) {
                uniq.push(i);
            }
        }
        let verts: Vec<V3> = uniq.iter().map(|i| pts[*i]).collect();
        if verts.len() < 3 || v::len(newell(&verts)) < 1e-9 {
            return;
        }
        let n = v::norm(newell(&verts));
        facets.push(Facet { inn, out, verts, n });
    };
    for i in 0..ids.len().saturating_sub(1) {
        let [a0, b0] = ids[i];
        let [a1, b1] = ids[i + 1];
        if a0 == a1 && b0 == b1 {
            continue;
        }
        if a0 == a1 || b0 == b1 {
            push([a0, b0], [a1, b1], &pts, &mut facets);
            continue;
        }
        let (pa0, pa1, pb0, pb1) = (pts[a0], pts[a1], pts[b0], pts[b1]);
        let n = v::norm(v::cross(v::sub(pa1, pa0), v::sub(pb0, pa0)));
        let flat = v::dot(v::sub(pb1, pa0), n).abs() <= tol / 100.0;
        let turn = |p: V3, q: V3, r: V3| v::dot(v::cross(v::sub(q, p), v::sub(r, q)), n) > 0.0;
        if flat
            && turn(pa0, pa1, pb1) == turn(pa1, pb1, pb0)
            && turn(pb1, pb0, pa0) == turn(pb0, pa0, pa1)
            && turn(pa0, pa1, pb1) == turn(pb0, pa0, pa1)
        {
            push([a0, b0], [a1, b1], &pts, &mut facets);
            continue;
        }
        if v::len(v::sub(pb1, pa0)) <= v::len(v::sub(pa1, pb0)) {
            push([a0, b0], [a0, b1], &pts, &mut facets);
            push([a0, b1], [a1, b1], &pts, &mut facets);
        } else {
            push([a0, b0], [a1, b0], &pts, &mut facets);
            push([a1, b0], [a1, b1], &pts, &mut facets);
        }
    }
    (pts, facets)
}

// ================================================================ the wall

/// `meet(p, d, q, e)`: where two lines of a plane meet: `p + s*d` and `q + t*e` (2D), or none.
fn meet(p: P2, d: P2, q: P2, e: P2) -> Option<P2> {
    let den = d[0] * e[1] - d[1] * e[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let s = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / den;
    Some([p[0] + d[0] * s, p[1] + d[1] * s])
}

fn area2(l: &[P2]) -> f64 {
    l.iter().enumerate().fold(0.0, |s, (i, p)| {
        let q = l[(i + 1) % l.len()];
        s + p[0] * q[1] - q[0] * p[1]
    }) / 2.0
}

/// `ears(poly)`: ears cut from a simple polygon → triples of indices (counter-clockwise when the polygon is).
pub fn ears(poly: &[P2]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut out: Vec<[usize; 3]> = Vec::new();
    let sign = if area2(poly) < 0.0 { -1.0 } else { 1.0 };
    let cr = |a: P2, b: P2, c: P2| sign * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
    let mut guard: i64 = 4 * poly.len() as i64 + 10;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let mut best: Option<usize> = None;
        let mut score = 0.0;
        for k in 0..idx.len() {
            let i0 = idx[(k + idx.len() - 1) % idx.len()];
            let i1 = idx[k];
            let i2 = idx[(k + 1) % idx.len()];
            let (a, b, c) = (poly[i0], poly[i1], poly[i2]);
            let area = cr(a, b, c);
            if area <= 1e-12 {
                continue;
            }
            if idx.iter().any(|&j| {
                j != i0 && j != i1 && j != i2 && cr(a, b, poly[j]) >= -1e-10 && cr(b, c, poly[j]) >= -1e-10 && cr(c, a, poly[j]) >= -1e-10
            }) {
                continue;
            }
            let q = area / (d2(a, b).powi(2) + d2(b, c).powi(2) + d2(c, a).powi(2));
            if q > score {
                score = q;
                best = Some(k);
            }
        }
        let Some(best) = best else { break };
        out.push([idx[(best + idx.len() - 1) % idx.len()], idx[best], idx[(best + 1) % idx.len()]]);
        idx.remove(best);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    if sign > 0.0 { out } else { out.into_iter().map(|t| [t[0], t[2], t[1]]).collect() }
}

/// `crossesItself(loop, eps)`: does the closed outline (2D points) cross itself?
pub fn crosses_itself(lp: &[P2], eps: f64) -> bool {
    let n = lp.len();
    let side = |a: P2, b: P2, p: P2| {
        let l0 = d2(a, b);
        let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
        let vv = ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l;
        if vv.abs() <= eps { 0.0 } else { js::sign(vv) }
    };
    let bx: Vec<[f64; 4]> = lp
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = lp[(i + 1) % n];
            [js::min(a[0], b[0]), js::max(a[0], b[0]), js::min(a[1], b[1]), js::max(a[1], b[1])]
        })
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| (bx[i][0] - bx[j][0]).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    for x in 0..n {
        let mut y = x + 1;
        while y < n && bx[order[y]][0] <= bx[order[x]][1] {
            let (i, j) = (order[x], order[y]);
            y += 1;
            let dif = i.abs_diff(j);
            if dif <= 1 || dif == n - 1 || bx[i][2] > bx[j][3] || bx[j][2] > bx[i][3] {
                continue;
            }
            let (a, b, c, d) = (lp[i], lp[(i + 1) % n], lp[j], lp[(j + 1) % n]);
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                return true;
            }
        }
    }
    false
}

/// A fold between two facets.
#[derive(Clone, Debug)]
struct Fold {
    p: usize,
    q: usize,
    pp: V3,
    e: V3,
    u1: V3,
    theta: f64,
    bend: bool,
    sb: f64,
    ba: f64,
    v: V3,
    inner: bool,
    al: Value,
}

#[derive(Clone, Copy)]
struct Map {
    o: V3,
    x: V3,
    y: V3,
    c: P2,
}

fn to2(m: &Map, q: V3) -> P2 {
    let d = v::sub(q, m.o);
    [m.c[0] + v::dot(d, m.x), m.c[1] + v::dot(d, m.y)]
}
fn dir2(m: &Map, d: V3) -> P2 {
    [v::dot(d, m.x), v::dot(d, m.y)]
}

#[derive(Clone, Copy)]
struct Line {
    p: P2,
    d: P2,
    a: P2,
    s: f64,
}

/// A corner of a piece's boundary: the flat point, the two vertex ids (face A and the back), and where it sits.
#[derive(Clone, Copy, Debug)]
struct Cn {
    p: P2,
    a: usize,
    b: usize,
    arc: bool,
    side: char,
    j: usize,
    at: &'static str,
}

#[derive(Clone, Copy)]
struct Link {
    p: P2,
    arc: bool,
}

/// What [`build_loft`] makes.
#[derive(Clone, Debug)]
pub struct LoftOut {
    /// `{ o, x, y, nB, region, flat, j }` per flat piece
    pub panels: Vec<Value>,
    /// `{ facet, sec, r3, theta, aIsV, al, ba, s0, s1, fm, nseg, j }` per bend, in wall order
    pub bends: Vec<Value>,
    pub verts: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub face_id: Vec<usize>,
    pub surfs: Vec<Value>,
    pub outline: Option<Vec<P2>>,
    pub chords: usize,
    pub fans: usize,
    pub reliefs: usize,
    pub closed: bool,
}

struct Mesh {
    id: String,
    verts: Vec<V3>,
    vkey: Vec<([i64; 3], usize)>,
    tris: Vec<[usize; 3]>,
    face_id: Vec<usize>,
    surfs: Vec<Value>,
    surf_id: Vec<(String, usize)>,
    flat_edges: Vec<[P2; 2]>,
}

impl Mesh {
    fn vid(&mut self, p: V3) -> usize {
        let k = key3(p);
        if let Some((_, i)) = self.vkey.iter().find(|(kk, _)| *kk == k) {
            return *i;
        }
        let i = self.verts.len();
        self.verts.push(p);
        self.vkey.push((k, i));
        i
    }
    fn surf(&mut self, name: &str, make: impl FnOnce(&str) -> Value) -> usize {
        if let Some((_, i)) = self.surf_id.iter().find(|(n, _)| n == name) {
            return *i;
        }
        let i = self.surfs.len();
        self.surfs.push(make(&format!("{}.{}", self.id, name)));
        self.surf_id.push((name.to_string(), i));
        i
    }
    fn tri(&mut self, a: usize, b: usize, c: usize, s: usize) {
        if a != b && b != c && c != a {
            self.tris.push([a, b, c]);
            self.face_id.push(s);
        }
    }
    /// The thickness along one boundary step of face A (the sheet on its left in the flat).
    fn rim(&mut self, c0: &Cn, c1: &Cn, name: &str) {
        if c0.a == c1.a && c0.b == c1.b {
            return;
        }
        let (pa_, pb_, qa, qb) = (self.verts[c0.a], self.verts[c1.a], self.verts[c0.b], self.verts[c1.b]);
        let mut nn = v::cross(v::sub(pb_, pa_), v::sub(qa, pa_));
        if v::len(nn) < 1e-9 {
            nn = v::cross(v::sub(qb, qa), v::sub(pa_, qa));
        }
        let s = self.surf(name, |nm| if v::len(nn) > 1e-9 { surf_plane(nm, nn, pa_) } else { surf_other(nm) });
        self.tri(c1.a, c0.a, c0.b, s);
        self.tri(c1.a, c0.b, c1.b, s);
        self.flat_edges.push([c0.p, c1.p]);
    }
}

/// `loopOf(edges)`: the boundary steps chained into one loop of points, or none.
fn loop_of(edges: &[[P2; 2]]) -> Option<Vec<P2>> {
    let key = |p: P2| (js::i64_of(js::round(p[0] * 1e4)), js::i64_of(js::round(p[1] * 1e4)));
    let mut from: Vec<((i64, i64), [P2; 2])> = Vec::new();
    for e in edges.iter().filter(|[a, b]| key(*a) != key(*b)) {
        let k = key(e[0]);
        if let Some(slot) = from.iter_mut().find(|(kk, _)| *kk == k) {
            slot.1 = *e;
        } else {
            from.push((k, *e));
        }
    }
    let first = from.first()?.1;
    let mut out = Vec::new();
    let mut e = Some(first);
    while let Some(cur) = e {
        if out.len() > from.len() {
            break;
        }
        out.push(cur[0]);
        if key(cur[1]) == key(first[0]) {
            return Some(out);
        }
        e = from.iter().find(|(kk, _)| *kk == key(cur[1])).map(|(_, x)| *x);
    }
    None
}

/// An id-keyed map that keeps its insertion order (a JS `Map`).
#[derive(Default)]
struct OMap(Vec<(usize, f64)>);

impl OMap {
    fn get(&self, k: usize) -> Option<f64> {
        self.0.iter().find(|(kk, _)| *kk == k).map(|(_, x)| *x)
    }
    fn has(&self, k: usize) -> bool {
        self.get(k).is_some()
    }
    fn set(&mut self, k: usize, x: f64) {
        if let Some(s) = self.0.iter_mut().find(|(kk, _)| *kk == k) {
            s.1 = x;
        } else {
            self.0.push((k, x));
        }
    }
}

/// `buildLoft(A, B, opts)`: the wall between two profiles and its development.
#[allow(clippy::too_many_lines)]
pub fn build_loft(a_: &Profile, b_: &Profile, o: &LoftOpts) -> Result<LoftOut, LoftErr> {
    let (tol, formed, th) = (o.tol, o.formed, o.t);
    let (sa, sb_) = paths(a_, b_, o)?;
    let (pa_, pb_) = (shares(&sa), shares(&sb_));
    let (knots, fans) = match_knots(&pa_, &pb_);
    let pairs = match_points(&pa_, &pb_, &knots, tol)?;
    if pairs.iter().any(|[a, b]| v::len(v::sub(*a, *b)) < js::max(1e-6, th)) {
        return refuse("touch");
    }
    if crossed(&pairs) {
        return refuse("crossed");
    }
    let (pts, facets) = facets_of(&pairs, tol);
    if facets.is_empty() {
        return refuse("touch");
    }
    let n = facets.len();

    // which side the thickness goes
    let n_a: Vec<V3> = facets.iter().map(|f| f.n).collect();
    for i in 1..n {
        if v::dot(n_a[i], n_a[i - 1]) < -0.985 {
            return refuse("crossed");
        }
    }
    let mut lean = 0.0;
    if a_.closed {
        let mid = centroid(&pts);
        for i in 0..n {
            lean += v::dot(n_a[i], v::sub(mid, centroid(&facets[i].verts)));
        }
    } else {
        for i in 1..n {
            lean += v::dot(n_a[i], v::sub(centroid(&facets[i - 1].verts), centroid(&facets[i].verts)));
        }
    }
    let side = (if lean < -1e-9 { -1.0 } else { 1.0 }) * (if o.reverse { -1.0 } else { 1.0 });
    let n_b: Vec<V3> = n_a.iter().map(|x| v::mul(*x, side)).collect();

    // the folds
    let mut folds: Vec<Fold> = Vec::new();
    let mut u2s: Vec<V3> = Vec::new();
    for i in 0..n - 1 {
        let [p, q] = facets[i].out;
        let pp = pts[p];
        let e = v::norm(v::sub(pts[q], pp));
        let in_plane = |k: usize| v::norm(v::cross(e, n_a[k]));
        let mut u1 = in_plane(i);
        let mut u2 = in_plane(i + 1);
        if v::dot(u1, v::sub(centroid(&facets[i].verts), pp)) > 0.0 {
            u1 = v::mul(u1, -1.0);
        }
        if v::dot(u2, v::sub(centroid(&facets[i + 1].verts), pp)) < 0.0 {
            u2 = v::mul(u2, -1.0);
        }
        let c = js::max(-1.0, js::min(1.0, v::dot(u1, u2)));
        let theta = js::atan2(v::len(v::cross(u1, u2)), c);
        if theta > 170.0 * DEG {
            return refuse("crossed");
        }
        let bend = !formed && theta >= LOFT_MERGE * DEG;
        let mut fold = Fold { p, q, pp, e, u1, theta, bend, sb: 0.0, ba: 0.0, v: [0.0; 3], inner: false, al: Value::Null };
        if bend {
            let vv = v::norm(v::sub(u2, v::mul(u1, c)));
            let inner = v::dot(vv, n_b[i]) < 0.0;
            let al = (o.allow)(theta);
            fold.v = vv;
            fold.inner = inner;
            fold.ba = jv::n(&al, "ba");
            fold.sb = (o.r + if inner { 0.0 } else { th }) * js::tan(theta / 2.0);
            fold.al = al;
        }
        folds.push(fold);
        u2s.push(u2);
    }

    // the development
    let mut maps: Vec<Map> = Vec::new();
    {
        let f = &facets[0];
        let pp = pts[f.inn[0]];
        let x = v::norm(v::sub(pts[f.inn[1]], pp));
        let y = v::norm(v::cross(x, n_b[0]));
        maps.push(Map { o: pp, x, y, c: [0.0, 0.0] });
    }
    for i in 0..n - 1 {
        let f = &folds[i];
        let m = maps[i];
        let p2 = to2(&m, f.pp);
        let e2 = dir2(&m, f.e);
        let u = dir2(&m, f.u1);
        let k = f.ba - 2.0 * f.sb;
        maps.push(Map {
            o: f.pp,
            c: [p2[0] + k * u[0], p2[1] + k * u[1]],
            x: v::add(v::mul(f.e, e2[0]), v::mul(u2s[i], u[0])),
            y: v::add(v::mul(f.e, e2[1]), v::mul(u2s[i], u[1])),
        });
    }

    // each flat piece's lines, and the reliefs where two of them meet
    let stations: Vec<[Line; 2]> = facets
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let m = maps[i];
            let line = |ids: [usize; 2], s: f64| -> Line {
                let a = to2(&m, pts[ids[0]]);
                let b = to2(&m, pts[ids[1]]);
                let l0 = d2(a, b);
                let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
                let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                let mut nn = [-d[1], d[0]];
                let c = to2(&m, centroid(&f.verts));
                if nn[0] * (c[0] - a[0]) + nn[1] * (c[1] - a[1]) < 0.0 {
                    nn = [-nn[0], -nn[1]];
                }
                Line { p: [a[0] + nn[0] * s, a[1] + nn[1] * s], d, a, s }
            };
            [line(f.inn, if i > 0 { folds[i - 1].sb } else { 0.0 }), line(f.out, if i + 1 < n { folds[i].sb } else { 0.0 })]
        })
        .collect();
    let mut rho = OMap::default();
    let mut bends_at = OMap::default();
    if !formed {
        for f in folds.iter().filter(|f| f.bend) {
            for vtx in [f.p, f.q] {
                bends_at.set(vtx, bends_at.get(vtx).unwrap_or(0.0) + 1.0);
            }
        }
        for (i, f) in facets.iter().enumerate() {
            let l = &stations[i];
            if !(l[0].s > 0.0) && !(l[1].s > 0.0) {
                continue;
            }
            let mut common: Vec<usize> = Vec::new();
            for x in f.inn {
                if f.out.contains(&x) && !common.contains(&x) {
                    common.push(x);
                }
            }
            for vtx in common {
                let Some(x) = meet(l[0].p, l[0].d, l[1].p, l[1].d) else { continue };
                let need = d2(x, to2(&maps[i], pts[vtx])) * 1.02 + 0.02;
                rho.set(vtx, js::max(rho.get(vtx).unwrap_or(0.0), need));
            }
        }
        for (vtx, k) in bends_at.0.clone() {
            if k >= 3.0 && rho.has(vtx) {
                rho.set(vtx, js::max(rho.get(vtx).unwrap_or(0.0), o.relief / 2.0));
            }
        }
        for (vtx, x) in rho.0.clone() {
            for f in &facets {
                if !f.inn.contains(&vtx) && !f.out.contains(&vtx) {
                    continue;
                }
                for (a, b, ruling) in
                    [(f.inn[0], f.inn[1], true), (f.out[0], f.out[1], true), (f.inn[0], f.out[0], false), (f.inn[1], f.out[1], false)]
                {
                    if (a != vtx && b != vtx) || a == b {
                        continue;
                    }
                    let l = v::len(v::sub(pts[a], pts[b]));
                    let other = rho.get(if a == vtx { b } else { a }).unwrap_or(0.0);
                    if l > 1e-6 && (if ruling { x > 0.45 * l } else { x + other > 0.95 * l }) {
                        return refuse_with("tight", "relief", js::fixed_num(2.0 * x, 2));
                    }
                }
            }
        }
    }

    // the boundary of each flat piece (2D, flat coordinates)
    struct Chains {
        a: Vec<Link>,
        b: Vec<Link>,
    }
    let mut chains: Vec<Chains> = Vec::new();
    for (i, f) in facets.iter().enumerate() {
        let m = maps[i];
        let l = &stations[i];
        let mut plain: Vec<String> = Vec::new();
        let mut end = |line: &Line, is_in: bool, ids: [usize; 2], k: usize, plain: &mut Vec<String>| -> P2 {
            let vtx = ids[k];
            let v2 = to2(&m, pts[vtx]);
            let other = to2(&m, pts[ids[1 - k]]);
            if let Some(r) = rho.get(vtx) {
                let w = if k == 0 {
                    if vtx == f.inn[0] { f.out[0] } else { f.inn[0] }
                } else if vtx == f.inn[1] {
                    f.out[1]
                } else {
                    f.inn[1]
                };
                if w != vtx {
                    let ww = to2(&m, pts[w]);
                    let c = d2(v2, ww);
                    let u = if c > 1e-9 { Some([(ww[0] - v2[0]) / c, (ww[1] - v2[1]) / c]) } else { None };
                    let y = u.and_then(|u| meet(line.p, line.d, v2, u));
                    if let (Some(y), Some(u)) = (y, u) {
                        if (y[0] - v2[0]) * u[0] + (y[1] - v2[1]) * u[1] >= r && d2(v2, y) < 0.95 * c {
                            plain.push(format!("{}{k}", if is_in { "in" } else { "out" }));
                            return y;
                        }
                    }
                }
                let l0 = d2(v2, other);
                let ll = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
                let d = [(other[0] - v2[0]) / ll, (other[1] - v2[1]) / ll];
                let foot = (v2[0] - line.p[0]) * line.d[0] + (v2[1] - line.p[1]) * line.d[1];
                let q = [line.p[0] + line.d[0] * foot, line.p[1] + line.d[1] * foot];
                let off = d2(q, v2);
                let run = js::sqrt(js::max(0.0, r * r - off * off));
                let s = if d[0] * line.d[0] + d[1] * line.d[1] >= 0.0 { 1.0 } else { -1.0 };
                return [q[0] + s * run * line.d[0], q[1] + s * run * line.d[1]];
            }
            if !(line.s > 0.0) {
                return v2;
            }
            let va = to2(&m, pts[f.inn[k]]);
            let vb = to2(&m, pts[f.out[k]]);
            let ll = d2(va, vb);
            if ll < 1e-9 {
                return v2;
            }
            meet(line.p, line.d, va, [(vb[0] - va[0]) / ll, (vb[1] - va[1]) / ll])
                .unwrap_or([v2[0] + line.p[0] - line.a[0], v2[1] + line.p[1] - line.a[1]])
        };
        let in_a = end(&l[0], true, f.inn, 0, &mut plain);
        let in_b = end(&l[0], true, f.inn, 1, &mut plain);
        let out_a = end(&l[1], false, f.out, 0, &mut plain);
        let out_b = end(&l[1], false, f.out, 1, &mut plain);
        let side_chain = |k: usize, from: P2, to: P2| -> Vec<Link> {
            let vtx = f.inn[k];
            let w = f.out[k];
            let mut out = vec![Link { p: from, arc: false }];
            let arc = |vertex: usize, a: P2, b: P2, out: &mut Vec<Link>| {
                let c = to2(&m, pts[vertex]);
                let r = rho.get(vertex).unwrap_or(f64::NAN);
                let a0 = js::atan2(a[1] - c[1], a[0] - c[0]);
                let mut sw = js::atan2(b[1] - c[1], b[0] - c[0]) - a0;
                while sw > core::f64::consts::PI {
                    sw -= TAU;
                }
                while sw < -core::f64::consts::PI {
                    sw += TAU;
                }
                let steps = js::max(1.0, (sw.abs() / (20.0 * DEG)).ceil());
                for j in 1..=js::usize_of(js::i64_of(steps)) {
                    let jf = js::f(j);
                    out.push(Link {
                        p: if jf == steps {
                            b
                        } else {
                            [c[0] + r * js::cos(a0 + sw * jf / steps), c[1] + r * js::sin(a0 + sw * jf / steps)]
                        },
                        arc: true,
                    });
                }
            };
            if vtx == w {
                if rho.has(vtx) {
                    arc(vtx, from, to, &mut out);
                } else {
                    out.push(Link { p: to, arc: false });
                }
                return out;
            }
            let toward = |a: usize, b: usize| {
                let x = to2(&m, pts[a]);
                let y = to2(&m, pts[b]);
                let ll = d2(x, y);
                let ra = rho.get(a).unwrap_or(f64::NAN);
                [x[0] + (y[0] - x[0]) * ra / ll, x[1] + (y[1] - x[1]) * ra / ll]
            };
            if rho.has(vtx) && !plain.contains(&format!("in{k}")) {
                arc(vtx, from, toward(vtx, w), &mut out);
            }
            if rho.has(w) && !plain.contains(&format!("out{k}")) {
                let q = toward(w, vtx);
                out.push(Link { p: q, arc: false });
                arc(w, q, to, &mut out);
            } else {
                out.push(Link { p: to, arc: false });
            }
            out
        };
        for (a, b) in [(in_a, out_a), (in_b, out_b)] {
            if !(a[0] + a[1] + b[0] + b[1]).is_finite() {
                return refuse_with("tight", "relief", 0.0);
            }
        }
        chains.push(Chains { a: side_chain(0, in_a, out_a), b: side_chain(1, in_b, out_b) });
    }

    // panels, bends and the solid
    let mut me = Mesh {
        id: o.id.clone(),
        verts: vec![],
        vkey: vec![],
        tris: vec![],
        face_id: vec![],
        surfs: vec![],
        surf_id: vec![],
        flat_edges: vec![],
    };
    let mitre = |i: usize| {
        let (a, b) = (n_b[i], n_b[i + 1]);
        v::mul(v::add(a, b), 1.0 / (1.0 + v::dot(a, b)))
    };
    let mut panels: Vec<Value> = Vec::new();
    let mut bends: Vec<Value> = Vec::new();
    struct End {
        in_a: Cn,
        out_a: Cn,
        in_b: Cn,
        out_b: Cn,
    }
    let mut ends: Vec<End> = Vec::new();
    for (i, f) in facets.iter().enumerate() {
        let m = maps[i];
        let c = &chains[i];
        let in_off = if i > 0 && !folds[i - 1].bend { mitre(i - 1) } else { n_b[i] };
        let out_off = if i + 1 < n && !folds[i].bend { mitre(i) } else { n_b[i] };
        let mut chain = |list: &[Link], me: &mut Mesh| -> Vec<Cn> {
            let len = list.len();
            list.iter()
                .enumerate()
                .map(|(j, x)| {
                    let off = if j == 0 {
                        in_off
                    } else if j == len - 1 {
                        out_off
                    } else {
                        n_b[i]
                    };
                    let q = v::add(m.o, v::add(v::mul(m.x, x.p[0] - m.c[0]), v::mul(m.y, x.p[1] - m.c[1])));
                    let a = me.vid(q);
                    let b = me.vid(v::add(q, v::mul(off, th)));
                    Cn { p: x.p, a, b, arc: x.arc, side: 'a', j: 0, at: "" }
                })
                .collect()
        };
        let a = chain(&c.a, &mut me);
        let b = chain(&c.b, &mut me);
        let mark = |list: &[Cn], sd: char| -> Vec<Cn> {
            let len = list.len();
            list.iter()
                .enumerate()
                .map(|(j, x)| Cn {
                    side: sd,
                    j,
                    at: if j == 0 {
                        "in"
                    } else if j == len - 1 {
                        "out"
                    } else {
                        ""
                    },
                    ..*x
                })
                .collect()
        };
        let mut cycle: Vec<Cn> = mark(&a, 'a');
        cycle.extend(mark(&b, 'b').into_iter().rev());
        let cyc_pts = |c: &[Cn]| c.iter().map(|x| x.p).collect::<Vec<P2>>();
        let ccw = area2(&cyc_pts(&cycle)) >= 0.0;
        if !ccw {
            cycle.reverse();
        }
        if area2(&cyc_pts(&cycle)).abs() < 1e-6 {
            return refuse_with("tight", "relief", 0.0);
        }
        if !formed {
            let mut ps = cyc_pts(&cycle);
            let len = ps.len();
            let keep: Vec<P2> = (0..len).filter(|&j| d2(ps[j], ps[(j + len - 1) % len]) > 1e-9).map(|j| ps[j]).collect();
            ps = keep;
            if crosses_itself(&ps, 1e-6) {
                let mx = js::max_of(std::iter::once(0.0).chain(rho.0.iter().map(|(_, x)| *x)));
                return refuse_with("tight", "relief", js::fixed_num(2.0 * mx, 2));
            }
        }
        let a0v = me.verts[cycle[0].a];
        let front = if formed {
            me.surf("wall", surf_other)
        } else {
            me.surf(&format!("face:{i}"), |nm| surf_plane(nm, v::mul(n_b[i], -1.0), a0v))
        };
        let rear = if formed {
            me.surf("back", surf_other)
        } else {
            me.surf(&format!("back:{i}"), |nm| surf_plane(nm, n_b[i], v::add(a0v, v::mul(n_b[i], th))))
        };
        let cl = cycle.len();
        let on_a: Vec<Cn> = (0..cl).filter(|&j| cycle[j].a != cycle[(j + cl - 1) % cl].a).map(|j| cycle[j]).collect();
        for t in ears(&cyc_pts(&on_a)) {
            me.tri(on_a[t[0]].a, on_a[t[1]].a, on_a[t[2]].a, front);
        }
        let on_b: Vec<Cn> = (0..cl).filter(|&j| cycle[j].b != cycle[(j + cl - 1) % cl].b).map(|j| cycle[j]).collect();
        let distinct = {
            let mut s: Vec<usize> = Vec::new();
            for x in &on_b {
                if !s.contains(&x.a) {
                    s.push(x.a);
                }
            }
            s.len()
        };
        let sets: Vec<[Cn; 3]> = if distinct < on_b.len() {
            let k = on_b.iter().position(|x| on_b.iter().filter(|y| y.a == x.a).count() == 1);
            let o2: Vec<Cn> = match k {
                Some(k) => on_b[k..].iter().chain(on_b[..k].iter()).copied().collect(),
                None => on_b[on_b.len() - 1..].iter().chain(on_b[..on_b.len() - 1].iter()).copied().collect(),
            };
            (2..o2.len()).map(|z| [o2[0], o2[z - 1], o2[z]]).collect()
        } else {
            let q: Vec<P2> = on_b.iter().map(|x| to2(&m, me.verts[x.b])).collect();
            ears(&q).into_iter().map(|t| [on_b[t[0]], on_b[t[1]], on_b[t[2]]]).collect()
        };
        for [p0, p1, p2] in sets {
            me.tri(p0.b, p2.b, p1.b, rear);
        }
        for j in 0..cl {
            let x = cycle[j];
            let y = cycle[(j + 1) % cl];
            if x.side == y.side {
                let round = (if x.j > y.j { x } else { y }).arc;
                let name = if formed {
                    format!("edge-{}:0", x.side)
                } else if round {
                    format!(
                        "relief-{}:{i}.{}",
                        x.side,
                        if !x.at.is_empty() {
                            x.at
                        } else if !y.at.is_empty() {
                            y.at
                        } else {
                            "r"
                        }
                    )
                } else {
                    format!("edge-{}:{i}", x.side)
                };
                me.rim(&x, &y, &name);
                continue;
            }
            if x.at == "in" && y.at == "in" && i == 0 {
                me.rim(&x, &y, "start");
            }
            if x.at == "out" && y.at == "out" && i == n - 1 {
                me.rim(&x, &y, "end");
            }
        }
        ends.push(End { in_a: a[0], out_a: a[a.len() - 1], in_b: b[0], out_b: b[b.len() - 1] });
        let region: Vec<P2> = {
            let q: Vec<P2> = cycle.iter().map(|z| [z.p[0] - m.c[0], z.p[1] - m.c[1]]).collect();
            let len = q.len();
            (0..len).filter(|&j| d2(q[j], q[(j + len - 1) % len]) > 1e-9).map(|j| q[j]).collect()
        };
        panels.push(jv::obj(vec![
            ("o", jv::pt3(m.o)),
            ("x", jv::pt3(m.x)),
            ("y", jv::pt3(m.y)),
            ("nB", jv::pt3(n_b[i])),
            ("region", Value::Array(vec![Value::Array(region.iter().map(|p| jv::pt2(*p)).collect())])),
            ("flat", jv::obj(vec![("fo", jv::pt2(m.c)), ("fx", jv::pt2([1.0, 0.0])), ("fy", jv::pt2([0.0, 1.0]))])),
            ("j", jv::pt3(centroid(&f.verts))),
        ]));
    }
    for (i, f) in folds.iter().enumerate() {
        if !f.bend {
            continue;
        }
        let m = maps[i];
        let (e, fe) = (&ends[i], &ends[i + 1]);
        let e2 = dir2(&m, f.e);
        let u = dir2(&m, f.u1);
        let p2 = to2(&m, f.pp);
        let off = v::mul(f.v, if f.inner { 0.0 } else { th });
        let origin = v::add(v::sub(f.pp, v::mul(f.u1, f.sb)), off);
        let fo = [p2[0] - f.sb * u[0], p2[1] - f.sb * u[1]];
        let along = |z: &Cn| (z.p[0] - fo[0]) * e2[0] + (z.p[1] - fo[1]) * e2[1];
        let (s_a0, s_a1, s_b0, s_b1) = (along(&e.out_a), along(&fe.in_a), along(&e.out_b), along(&fe.in_b));
        let nseg = js::i64_of((o.seg_count)(f.theta)) | 1;
        let nsegu = js::usize_of(nseg);
        let r3 = o.r;
        let (ra, rb) = if f.inner { (r3, r3 + th) } else { (r3 + th, r3) };
        let at = |sv: f64, psi: f64, rad: f64| -> V3 {
            v::add(
                origin,
                v::add(
                    v::mul(f.e, sv),
                    v::add(v::mul(f.v, r3), v::add(v::mul(f.u1, rad * js::sin(psi)), v::mul(f.v, -rad * js::cos(psi)))),
                ),
            )
        };
        let stations_of = |k0: f64, k1: f64, e0: Cn, f0: Cn, rad: f64, me: &mut Mesh| -> Vec<Cn> {
            (0..=nsegu)
                .map(|j| {
                    if j == 0 {
                        return e0;
                    }
                    if j == nsegu {
                        return f0;
                    }
                    let q = js::f(j) / js::f(nsegu);
                    let sv = k0 + (k1 - k0) * q;
                    let _ = rad;
                    Cn {
                        p: [fo[0] + sv * e2[0] + f.ba * q * u[0], fo[1] + sv * e2[1] + f.ba * q * u[1]],
                        a: me.vid(at(sv, f.theta * q, ra)),
                        b: me.vid(at(sv, f.theta * q, rb)),
                        arc: false,
                        side: 'a',
                        j: 0,
                        at: "",
                    }
                })
                .collect()
        };
        // JS builds the A stations (both faces) before the B stations
        let sa_ = stations_of(s_a0, s_a1, e.out_a, fe.in_a, ra, &mut me);
        let sb2 = stations_of(s_b0, s_b1, e.out_b, fe.in_b, rb, &mut me);
        let axis = v::add(origin, v::mul(f.v, r3));
        let k = bends.len();
        let front = me.surf(&format!("bend:{k}"), |nm| surf_cylinder(nm, axis, f.e, ra));
        let rear = me.surf(&format!("bendback:{k}"), |nm| surf_cylinder(nm, axis, f.e, rb));
        for j in 0..nsegu {
            let mut quad = [sa_[j], sa_[j + 1], sb2[j + 1], sb2[j]];
            let ccw = area2(&quad.iter().map(|z| z.p).collect::<Vec<_>>()) >= 0.0;
            if !ccw {
                quad.reverse();
            }
            me.tri(quad[0].a, quad[1].a, quad[2].a, front);
            me.tri(quad[0].a, quad[2].a, quad[3].a, front);
            me.tri(quad[0].b, quad[2].b, quad[1].b, rear);
            me.tri(quad[0].b, quad[3].b, quad[2].b, rear);
            if ccw {
                me.rim(&sa_[j], &sa_[j + 1], &format!("bendedge-a:{k}"));
                me.rim(&sb2[j + 1], &sb2[j], &format!("bendedge-b:{k}"));
            } else {
                me.rim(&sa_[j + 1], &sa_[j], &format!("bendedge-a:{k}"));
                me.rim(&sb2[j], &sb2[j + 1], &format!("bendedge-b:{k}"));
            }
        }
        let all = [s_a0, s_a1, s_b0, s_b1];
        bends.push(jv::obj(vec![
            ("facet", jv::unum(i)),
            ("sec", jv::obj(vec![("o", jv::pt3(origin)), ("e", jv::pt3(f.e)), ("u", jv::pt3(f.u1)), ("v", jv::pt3(f.v))])),
            ("r3", jv::num(r3)),
            ("theta", jv::num(f.theta)),
            ("aIsV", f.inner.into()),
            ("al", f.al.clone()),
            ("ba", jv::num(f.ba)),
            ("s0", jv::num(js::min_of(all))),
            ("s1", jv::num(js::max_of(all))),
            ("fm", jv::obj(vec![("fo", jv::pt2(fo)), ("fs", jv::pt2(e2)), ("fd", jv::pt2(u))])),
            ("nseg", jv::num(js::f(nsegu))),
            ("j", jv::pt3(f.pp)),
        ]));
    }

    // the flat must not lie over itself
    let outline = loop_of(&me.flat_edges);
    if outline.as_ref().is_some_and(|l| crosses_itself(l, 1e-6)) {
        return refuse("overlap");
    }
    Ok(LoftOut {
        panels,
        bends,
        verts: me.verts,
        tris: me.tris,
        face_id: me.face_id,
        surfs: me.surfs,
        outline,
        chords: pairs.len() - 1,
        fans,
        reliefs: rho.0.len(),
        closed: a_.closed,
    })
}
