//! weld-joints.js — the joints between the bodies of a part and the weld beads on them (DOM-free; 0.17.0): fillet, edge, lap and
//! flare joints (`findJoints`), the spans of tacks, stitches, spots and seams along them, the places of projection welds, the
//! openings of plug and slot welds, stud places, and the plain topology (`PrismSpec`: what the JS hands to the exact kernel's
//! prism writer) of every kind of bead.
//!
//! A body is [`Body`] (all its triangles and its faces); a face is [`Face`]. The exact kernel's prism writer is not in this
//! tree: the `*_topo` functions return the [`PrismSpec`] they would hand it (`useShapes` has no counterpart; the caller
//! writes the prism and names its faces from the segment tags). `shapedTopo` and `sheetContact` are in [`crate::weld_sheets`].

use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, norm, sub};
use crate::weld_sheets::{self, SheetPair};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

pub const WELD_MAX_JOINTS: usize = 200;
pub const WELD_MAX_BEADS: usize = 500;
pub const WELD_MAX_FACES: usize = 1500;
pub const WELD_MAX_BODIES: usize = 100;
pub const WELD_FLARE_MIN: f64 = 0.5;
pub const WELD_SPOT_MAX_DEPTH: f64 = 50.0;
pub const WELD_SEAM_MAX_LINES: usize = 17;
pub const WELD_STUD_DIAMETER: [f64; 2] = [1.0, 50.0];
pub const WELD_STUD_LENGTH: [f64; 2] = [1.0, 500.0];

const MIN_TURN: f64 = 25.0;
const MAX_TURN: f64 = 155.0;
const TOL: f64 = 1e-3;
const EPS: f64 = 4e-3;
const SHORT: f64 = 0.05;
const TURN: f64 = 2.0 * std::f64::consts::PI;

pub type Iv = [f64; 2];
type Box3 = [V3; 2];

// ---------------------------------------------------------------- data

/// A round face (a cylinder): see the head of `roundLap`.
#[derive(Clone, Debug)]
pub struct Round {
    pub o: V3,
    pub d: V3,
    pub r: f64,
    pub out: bool,
    pub circles: Vec<V3>,
    pub lines: Vec<V3>,
    pub mid: V3,
    pub area: f64,
    pub plain: bool,
}

/// One edge of a face outline: a line (`a`, `b`) or an arc (`a`, `b`, `c` the centre, `r`, `sweep`).
#[derive(Clone, Debug)]
pub struct Curve {
    pub arc: bool,
    pub a: V3,
    pub b: V3,
    pub c: V3,
    pub r: f64,
    pub sweep: f64,
}

#[derive(Debug)]
pub struct Face {
    pub name: String,
    pub n: V3,
    pub o: V3,
    pub tris: Vec<[V3; 3]>,
    pub edges: Vec<[V3; 2]>,
    pub flat: bool,
    pub round: Option<Round>,
    pub curves: Vec<Curve>,
    /// a spherical face (weld-sheets.js)
    pub ball: Option<(V3, f64)>,
    pub bx: Box3,
    pub(crate) info: std::cell::OnceCell<weld_sheets::FaceInfo>,
}

impl Face {
    pub fn new(name: &str, n: V3, o: V3, tris: Vec<[V3; 3]>, edges: Vec<[V3; 2]>, flat: bool) -> Face {
        let bx = box_of(tris.iter().flat_map(|t| t.iter().copied()));
        Face {
            name: name.to_string(),
            n,
            o,
            tris,
            edges,
            flat,
            round: None,
            curves: Vec::new(),
            ball: None,
            bx,
            info: std::cell::OnceCell::new(),
        }
    }
}

#[derive(Debug)]
pub struct Body {
    pub id: String,
    pub tris: Vec<[V3; 3]>,
    pub faces: Vec<Rc<Face>>,
    pub bx: Box3,
}

impl Body {
    pub fn new(id: &str, tris: Vec<[V3; 3]>, faces: Vec<Face>) -> Body {
        let bx = box_of(tris.iter().flat_map(|t| t.iter().copied()));
        Body { id: id.to_string(), tris, faces: faces.into_iter().map(Rc::new).collect(), bx }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Fillet,
    Edge,
    Lap,
    FlareBevel,
    FlareV,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Fillet => "fillet",
            Kind::Edge => "edge",
            Kind::Lap => "lap",
            Kind::FlareBevel => "flarebevel",
            Kind::FlareV => "flarev",
        }
    }
}

/// The lap of two round faces (`roundLap`).
#[derive(Clone, Debug, Default)]
pub struct RoundLap {
    pub o: V3,
    pub d: V3,
    pub x: V3,
    pub y: V3,
    pub r_in: f64,
    pub r_out: f64,
    pub rc: f64,
    pub u0: f64,
    pub u1: f64,
    pub th0: f64,
    pub span: f64,
    pub full: bool,
    pub edge: String,
    pub inner: String,
    pub outer: String,
}

/// A stretch of a joint (all the kinds share one record; the fields a kind does not use stay zero).
#[derive(Clone, Debug)]
pub struct Stretch {
    pub kind: Kind,
    pub q: V3,
    pub e: V3,
    pub t0: f64,
    pub t1: f64,
    pub u: V3,
    pub v: V3,
    pub du: f64,
    pub dv: f64,
    pub n: V3,
    pub m: V3,
    pub gap: f64,
    pub inward: V3,
    pub fa: Option<Rc<Face>>,
    pub fb: Option<Rc<Face>>,
    pub side: V3,
    pub r: f64,
    pub fill: f64,
    pub cut: bool,
    pub top: f64,
    pub r1: f64,
    pub r2: f64,
    pub round: Option<RoundLap>,
    pub place: Option<V3>,
}

impl Stretch {
    fn new(kind: Kind, q: V3, e: V3, t0: f64, t1: f64) -> Stretch {
        Stretch {
            kind,
            q,
            e,
            t0,
            t1,
            u: [0.0; 3],
            v: [0.0; 3],
            du: 0.0,
            dv: 0.0,
            n: [0.0; 3],
            m: [0.0; 3],
            gap: 0.0,
            inward: [0.0; 3],
            fa: None,
            fb: None,
            side: [0.0; 3],
            r: 0.0,
            fill: 0.0,
            cut: false,
            top: 0.0,
            r1: 0.0,
            r2: 0.0,
            round: None,
            place: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub key: String,
    pub kind: Kind,
    pub round: bool,
    pub bodies: [String; 2],
    pub faces: [String; 2],
    pub stretches: Vec<Stretch>,
    pub length: f64,
    /// flare joints: the key without its direction word
    pub pair: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JointOpts {
    pub gap: f64,
    pub leg: f64,
    pub width: f64,
    pub height: f64,
    pub laps: bool,
    pub round: bool,
    pub flares: bool,
    pub fill: f64,
}

impl Default for JointOpts {
    fn default() -> JointOpts {
        JointOpts { gap: 0.5, leg: 4.0, width: 6.0, height: 2.0, laps: false, round: false, flares: false, fill: 6.0 }
    }
}

// ---------------------------------------------------------------- small helpers

pub fn box_of(points: impl Iterator<Item = V3>) -> Box3 {
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            if p[k] < mn[k] {
                mn[k] = p[k];
            }
            if p[k] > mx[k] {
                mx[k] = p[k];
            }
        }
    }
    [mn, mx]
}

fn near(a: &Box3, b: &Box3, pad: f64) -> bool {
    for k in 0..3 {
        if a[0][k] > b[1][k] + pad || b[0][k] > a[1][k] + pad {
            return false;
        }
    }
    true
}

fn sort_f(v: &mut [f64]) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

fn jsmin(a: f64, b: f64) -> f64 {
    js::min(a, b)
}
fn jsmax(a: f64, b: f64) -> f64 {
    js::max(a, b)
}

/// `Math.round(x * k) / k || 0`
fn rounded(x: f64, k: f64) -> f64 {
    let r = js::round(x * k) / k;
    if r == 0.0 || r.is_nan() { 0.0 } else { r }
}

/// A direction as part of a joint's name.
pub fn dir_word(v: V3) -> String {
    v.iter().map(|x| js::num_str(rounded(*x, 1000.0))).collect::<Vec<_>>().join(",")
}

/// The stable name of the joint between two faces of two bodies.
pub fn joint_key(kind: &str, a: &str, fa: &str, b: &str, fb: &str) -> String {
    format!("{kind}|{a}|{fa}|{b}|{fb}")
}

// ---------------------------------------------------------------- intervals

pub fn union(list: &[Iv]) -> Vec<Iv> {
    let mut s: Vec<Iv> = list.iter().copied().filter(|x| x[1] > x[0]).collect();
    s.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Iv> = Vec::new();
    for [a, b] in s {
        match out.last_mut() {
            Some(last) if a <= last[1] + TOL => last[1] = jsmax(last[1], b),
            _ => out.push([a, b]),
        }
    }
    out
}

pub fn intersect(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let mut out = Vec::new();
    for x in a {
        for y in b {
            let lo = jsmax(x[0], y[0]);
            let hi = jsmin(x[1], y[1]);
            if hi - lo > SHORT {
                out.push([lo, hi]);
            }
        }
    }
    union(&out)
}

pub fn minus(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let mut out: Vec<Iv> = a.to_vec();
    for [c, d] in b {
        let (c, d) = (*c, *d);
        let mut next = Vec::new();
        for [a, b] in &out {
            let (a, b) = (*a, *b);
            if d <= a || c >= b {
                next.push([a, b]);
            } else {
                for x in [[a, jsmin(b, c)], [jsmax(a, d), b]] {
                    if x[1] - x[0] > SHORT {
                        next.push(x);
                    }
                }
            }
        }
        out = next;
    }
    out
}

// ---------------------------------------------------------------- faces and bodies along a line

/// Where the line q + t·e (in the face's plane) runs over the face.
pub fn cover(face: &Face, q: V3, e: V3) -> Vec<Iv> {
    let side = cross(face.n, e);
    let mut got = Vec::new();
    for tri in &face.tris {
        let xy: Vec<[f64; 2]> = tri
            .iter()
            .map(|p| {
                let d = sub(*p, q);
                [dot(d, e), dot(d, side)]
            })
            .collect();
        if xy.iter().all(|p| p[1] > 0.0) || xy.iter().all(|p| p[1] < 0.0) {
            continue;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for i in 0..3 {
            let (Some(a), Some(b)) = (xy.get(i), xy.get((i + 1) % 3)) else { continue };
            if (a[1] > 0.0 && b[1] > 0.0) || (a[1] < 0.0 && b[1] < 0.0) {
                continue;
            }
            let xs = if a[1] == b[1] { vec![a[0], b[0]] } else { vec![a[0] + (b[0] - a[0]) * a[1] / (a[1] - b[1])] };
            for x in xs {
                lo = jsmin(lo, x);
                hi = jsmax(hi, x);
            }
        }
        if hi > lo {
            got.push([lo, hi]);
        }
    }
    union(&got)
}

/// Ray (p, d) against a triangle: the distance along the ray.
pub fn hit(p: V3, d: V3, t: &[V3; 3]) -> Option<f64> {
    let [a, b, c] = *t;
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let pv = cross(d, e2);
    let det = dot(e1, pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let tv = sub(p, a);
    let u = dot(tv, pv) / det;
    if u < -1e-9 || u > 1.0 + 1e-9 {
        return None;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) / det;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    Some(dot(e2, qv) / det)
}

fn skew() -> V3 {
    norm([0.5377, 0.6213, 0.5693])
}

pub fn inside(body: &Body, p: V3) -> bool {
    let d = skew();
    let mut ts: Vec<f64> = body.tris.iter().filter_map(|t| hit(p, d, t)).filter(|s| *s > 0.0).collect();
    sort_f(&mut ts);
    let mut n = 0usize;
    let mut prev: Option<f64> = None;
    for s in &ts {
        if prev.map_or(true, |q| s - q > 1e-7) {
            n += 1;
        }
        prev = Some(*s);
    }
    n % 2 == 1
}

/// Where the line q + t·e, t in [lo, hi], is inside the body.
pub fn within(body: &Body, q: V3, e: V3, lo: f64, hi: f64) -> Vec<Iv> {
    let [mn, mx] = body.bx;
    let (mut a, mut b) = (lo, hi);
    for k in 0..3 {
        if e[k].abs() < 1e-12 {
            if q[k] < mn[k] || q[k] > mx[k] {
                return Vec::new();
            }
            continue;
        }
        let x = (mn[k] - q[k]) / e[k];
        let y = (mx[k] - q[k]) / e[k];
        a = jsmax(a, jsmin(x, y));
        b = jsmin(b, jsmax(x, y));
    }
    if !(b > a) {
        return Vec::new();
    }
    let mut cuts = vec![a, b];
    for t in &body.tris {
        if let Some(s) = hit(q, e, t) {
            if s > a && s < b {
                cuts.push(s);
            }
        }
    }
    sort_f(&mut cuts);
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        let (c0, c1) = (w[0], w[1]);
        if c1 - c0 <= 1e-7 {
            continue;
        }
        if inside(body, add(q, mul(e, (c1 + c0) / 2.0))) {
            out.push([c0, c1]);
        }
    }
    union(&out)
}

/// The straight edges of a face that run along e: how far each lies from q towards `dir`.
fn offsets(face: &Face, q: V3, e: V3, dir: V3) -> Vec<f64> {
    face.edges.iter().filter(|[a, b]| len(cross(sub(*b, *a), e)) <= 1e-6 * len(sub(*b, *a))).map(|[a, _]| dot(sub(*a, q), dir)).collect()
}

struct Reach {
    d: f64,
    i: Vec<Iv>,
}

fn reach(face: &Face, q: V3, e: V3, dir: V3, gap: f64) -> Option<Reach> {
    let mut cand = vec![0.0];
    cand.extend(offsets(face, q, e, dir).into_iter().filter(|s| *s > -TOL && *s <= gap + TOL).map(|s| jsmax(0.0, s)));
    sort_f(&mut cand);
    for (i, c) in cand.iter().enumerate() {
        if i > 0 && c - cand[i - 1] < TOL {
            continue;
        }
        let iv = cover(face, add(q, mul(dir, c + EPS)), e);
        if !iv.is_empty() {
            return Some(Reach { d: if *c < TOL { 0.0 } else { *c }, i: iv });
        }
    }
    None
}

/// Stretch ends worked out from triangles are moved onto the corner of a face they stand for.
fn snap(t: f64, marks: &[f64]) -> f64 {
    let mut best = t;
    let mut bd = 2e-3;
    for m in marks {
        let d = (m - t).abs();
        if d < bd {
            bd = d;
            best = *m;
        }
    }
    best
}

fn marks_of(faces: &[&Face], q: V3, e: V3) -> Vec<f64> {
    faces.iter().flat_map(|f| f.edges.iter().flat_map(|ed| ed.iter())).map(|p| dot(sub(*p, q), e)).collect()
}

// ---------------------------------------------------------------- joints

/// The point of the line two planes share that is nearest the origin, and its direction.
pub fn planes_line(fa: &Face, fb: &Face) -> (V3, V3) {
    let c = dot(fa.n, fb.n);
    let ha = dot(fa.n, fa.o);
    let hb = dot(fb.n, fb.o);
    let k = 1.0 - c * c;
    (add(mul(fa.n, (ha - c * hb) / k), mul(fb.n, (hb - c * ha) / k)), norm(cross(fa.n, fb.n)))
}

/// One direction of a line for both ways round it: the first component that is not zero is positive.
pub fn forward(e: V3) -> V3 {
    let first = if e[0].abs() > 1e-9 {
        e[0]
    } else if e[1].abs() > 1e-9 {
        e[1]
    } else {
        e[2]
    };
    if first < 0.0 { mul(e, -1.0) } else { e }
}

fn clear_line(mut i: Vec<Iv>, bodies: &[Rc<Body>], p: V3, e: V3) -> Vec<Iv> {
    for body in bodies {
        if let (Some(f), Some(l)) = (i.first(), i.last()) {
            let (lo, hi) = (f[0] - 1.0, l[1] + 1.0);
            i = minus(&i, &within(body, p, e, lo, hi));
        }
    }
    i
}

pub fn fillet_stretches(fa: &Face, fb: &Face, gap: f64, bodies: &[Rc<Body>], leg: f64) -> Vec<Stretch> {
    let (q, e0) = planes_line(fa, fb);
    let e = forward(e0);
    let c = dot(fa.n, fb.n);
    let u = norm(sub(fb.n, mul(fa.n, c)));
    let v = norm(sub(fa.n, mul(fb.n, c)));
    let Some(a) = reach(fa, q, e, u, gap) else { return Vec::new() };
    let Some(b) = reach(fb, q, e, v, gap) else { return Vec::new() };
    if js::hypot2(a.d, b.d) > gap + TOL {
        return Vec::new();
    }
    let mut i = intersect(&a.i, &b.i);
    if i.is_empty() {
        return Vec::new();
    }
    let leg_u = leg + a.d;
    let leg_v = leg + b.d;
    for [x, y] in [[0.031, 0.029], [0.9, 0.047], [0.051, 0.9], [0.33, 0.31], [0.52, 0.43]] {
        let p = add(q, add(mul(u, x * leg_u), mul(v, y * leg_v)));
        i = clear_line(i, bodies, p, e);
    }
    let mut faces: Vec<&Face> = vec![fa, fb];
    for b in bodies {
        for f in &b.faces {
            faces.push(f);
        }
    }
    let marks = marks_of(&faces, q, e);
    i.iter()
        .map(|[s, t]| {
            let mut st = Stretch::new(Kind::Fillet, q, e, snap(*s, &marks), snap(*t, &marks));
            st.u = u;
            st.v = v;
            st.du = a.d;
            st.dv = b.d;
            st
        })
        .collect()
}

pub fn edge_stretches(fa: &Face, fb: &Face, gap: f64, bodies: &[Rc<Body>], width: f64, height: f64) -> Vec<Stretch> {
    let mut out = Vec::new();
    let n = fa.n;
    for [a0, a1] in &fa.edges {
        let (a0, a1) = (*a0, *a1);
        let la = len(sub(a1, a0));
        if !(la > SHORT) {
            continue;
        }
        let e = forward(norm(sub(a1, a0)));
        for [b0, b1] in &fb.edges {
            let (b0, b1) = (*b0, *b1);
            let lb = len(sub(b1, b0));
            if !(lb > SHORT) || len(cross(sub(b1, b0), e)) > 1e-6 * lb {
                continue;
            }
            let mut m = sub(b0, a0);
            m = sub(m, mul(e, dot(m, e)));
            m = sub(m, mul(n, dot(m, n)));
            let d = len(m);
            if d > gap + TOL {
                continue;
            }
            let span = |p0: V3, p1: V3| {
                let x = dot(sub(p0, a0), e);
                let y = dot(sub(p1, a0), e);
                vec![[jsmin(x, y), jsmax(x, y)]]
            };
            let mut i = intersect(&span(a0, a1), &span(b0, b1));
            if i.is_empty() {
                continue;
            }
            let over = |f: &Face, p: V3, dir: V3, i: &[Iv]| intersect(&cover(f, add(p, mul(dir, EPS)), e), i);
            let pb = add(a0, mul(m, 1.0));
            let mut way: Option<V3> = None;
            let ways: Vec<V3> = if d > TOL {
                vec![mul(m, 1.0 / d)]
            } else {
                let c = norm(cross(n, e));
                vec![c, mul(c, -1.0)]
            };
            for s in ways {
                let a = over(fa, a0, mul(s, -1.0), &i);
                if a.is_empty() || !over(fa, a0, s, &i).is_empty() {
                    continue;
                }
                let b = over(fb, pb, s, &i);
                if b.is_empty() || !over(fb, pb, mul(s, -1.0), &i).is_empty() {
                    continue;
                }
                way = Some(s);
                i = intersect(&a, &b);
                break;
            }
            let Some(way) = way else { continue };
            if i.is_empty() {
                continue;
            }
            let g = if d > TOL { d } else { 0.0 };
            let q = add(a0, mul(way, g / 2.0));
            let w = width + g;
            for [x, y] in [[0.41, 0.06], [-0.41, 0.06], [0.013, 0.52], [0.13, 0.31]] {
                let p = add(q, add(mul(way, x * w), mul(n, y * height)));
                i = clear_line(i, bodies, p, e);
            }
            for [s, t] in &i {
                let mut st = Stretch::new(Kind::Edge, q, e, *s, *t);
                st.n = n;
                st.m = way;
                st.gap = g;
                out.push(st);
            }
        }
    }
    out
}

/// The point p moved along the plane's normal onto a face's plane.
pub fn onto(f: &Face, p: V3) -> V3 {
    sub(p, mul(f.n, dot(f.n, sub(p, f.o))))
}

/// The overlap of two faces lying on each other (facing opposite ways, `d` apart).
pub fn lap_stretches(fa: &Rc<Face>, fb: &Rc<Face>, d: f64) -> Vec<Stretch> {
    let mut out = Vec::new();
    for (f, g) in [(fa, fb), (fb, fa)] {
        for [a0, a1] in &f.edges {
            let (a0, a1) = (*a0, *a1);
            let la = len(sub(a1, a0));
            if !(la > SHORT) {
                continue;
            }
            let e = forward(norm(sub(a1, a0)));
            let x = dot(sub(a1, a0), e);
            let span = vec![[jsmin(0.0, x), jsmax(0.0, x)]];
            let side = norm(cross(f.n, e));
            for inward in [side, mul(side, -1.0)] {
                let p = add(a0, mul(inward, EPS));
                let mut i = intersect(&span, &cover(f, p, e));
                if i.is_empty() {
                    continue;
                }
                i = intersect(&i, &cover(g, onto(g, p), e));
                for [t0, t1] in &i {
                    let mut st = Stretch::new(Kind::Lap, onto(fa, a0), e, *t0, *t1);
                    st.n = fa.n;
                    st.inward = inward;
                    st.gap = jsmax(0.0, d);
                    st.fa = Some(fa.clone());
                    st.fb = Some(fb.clone());
                    out.push(st);
                }
                break;
            }
        }
    }
    out
}

/// What two stretches share: the same section on the same line. → the other's t range on this one's line.
pub fn same_line(x: &Stretch, y: &Stretch) -> Option<Iv> {
    if x.kind != y.kind || len(cross(x.e, y.e)) > 1e-6 {
        return None;
    }
    let d = sub(y.q, x.q);
    let off = sub(d, mul(x.e, dot(d, x.e)));
    if len(off) > 2e-3 {
        return None;
    }
    match x.kind {
        Kind::Lap => {
            if len(sub(x.n, y.n)) > 1e-4 || len(sub(x.inward, y.inward)) > 1e-4 {
                return None;
            }
        }
        Kind::Fillet => {
            let has = |w: V3| len(sub(w, y.u)) < 1e-4 || len(sub(w, y.v)) < 1e-4;
            if !has(x.u) || !has(x.v) {
                return None;
            }
        }
        _ => {
            if len(sub(x.n, y.n)) > 1e-4 {
                return None;
            }
        }
    }
    let k = dot(d, x.e);
    let s = if dot(y.e, x.e) < 0.0 { -1.0 } else { 1.0 };
    Some([k + s * (if s < 0.0 { y.t1 } else { y.t0 }), k + s * (if s < 0.0 { y.t0 } else { y.t1 })])
}

/// Every straight joint between the bodies → (joints, capped). `covers`: the bodies that can stand in a joint's way.
pub fn find_joints(bodies: &[Rc<Body>], covers: &[Rc<Body>], o: &JointOpts) -> (Vec<Joint>, bool) {
    let mut joints: Vec<Joint> = Vec::new();
    let mut done: Vec<Stretch> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut capped = false;
    let flats: Vec<Vec<Rc<Face>>> = bodies
        .iter()
        .map(|b| {
            let f: Vec<Rc<Face>> = b.faces.iter().filter(|x| x.flat && !x.tris.is_empty()).cloned().collect();
            if f.len() > WELD_MAX_FACES {
                capped = true;
            }
            f.into_iter().take(WELD_MAX_FACES).collect()
        })
        .collect();
    let lo = (MIN_TURN * std::f64::consts::PI / 180.0).cos();
    let hi = (MAX_TURN * std::f64::consts::PI / 180.0).cos();
    for (i, bi) in bodies.iter().enumerate() {
        for (j, bj) in bodies.iter().enumerate().skip(i + 1) {
            let (Some(fi), Some(fj)) = (flats.get(i), flats.get(j)) else { continue };
            for fa in fi {
                for fb in fj {
                    if !near(&fa.bx, &fb.bx, o.gap + 2.0 * TOL) {
                        continue;
                    }
                    let c = dot(fa.n, fb.n);
                    let mut found: Vec<Stretch> = Vec::new();
                    if c <= lo && c >= hi {
                        found = fillet_stretches(fa, fb, o.gap, covers, o.leg);
                    } else if c > 1.0 - 1e-9 && dot(fa.n, sub(fb.o, fa.o)).abs() <= 0.01 {
                        found = edge_stretches(fa, fb, o.gap, covers, o.width, o.height);
                    } else if o.laps && c < -1.0 + 1e-9 {
                        let d = dot(fa.n, sub(fb.o, fa.o));
                        if d >= -0.01 && d <= o.gap + TOL {
                            found = lap_stretches(fa, fb, d);
                        }
                    }
                    let Some(first) = found.first() else { continue };
                    let pair_key = joint_key(first.kind.as_str(), &bi.id, &fa.name, &bj.id, &fb.name);
                    for s in &found {
                        let key = if s.kind == Kind::Lap { format!("{pair_key}|{}", dir_word(s.inward)) } else { pair_key.clone() };
                        let mut iv: Vec<Iv> = vec![[s.t0, s.t1]];
                        for od in &done {
                            if let Some(r) = same_line(s, od) {
                                iv = minus(&iv, &[r]);
                            }
                        }
                        for [t0, t1] in iv {
                            let idx = match by_key.get(&key) {
                                Some(k) => *k,
                                None => {
                                    if joints.len() >= WELD_MAX_JOINTS {
                                        capped = true;
                                        continue;
                                    }
                                    joints.push(Joint {
                                        key: key.clone(),
                                        kind: s.kind,
                                        round: false,
                                        bodies: [bi.id.clone(), bj.id.clone()],
                                        faces: [fa.name.clone(), fb.name.clone()],
                                        stretches: Vec::new(),
                                        length: 0.0,
                                        pair: None,
                                    });
                                    by_key.insert(key.clone(), joints.len() - 1);
                                    joints.len() - 1
                                }
                            };
                            let mut x = s.clone();
                            x.t0 = t0;
                            x.t1 = t1;
                            if let Some(jt) = joints.get_mut(idx) {
                                jt.stretches.push(x.clone());
                                jt.length += t1 - t0;
                            }
                            done.push(x);
                        }
                    }
                }
            }
        }
    }
    if o.laps && o.round {
        for (i, bi) in bodies.iter().enumerate() {
            for (j, bj) in bodies.iter().enumerate().skip(i + 1) {
                for fa in &bi.faces {
                    if !fa.round.as_ref().is_some_and(|r| r.plain) {
                        continue;
                    }
                    for fb in &bj.faces {
                        if !fb.round.as_ref().is_some_and(|r| r.plain) || !near(&fa.bx, &fb.bx, o.gap + 2.0 * TOL) {
                            continue;
                        }
                        for (edge, stretch) in round_lap(fa, fb, o.gap) {
                            if joints.len() >= WELD_MAX_JOINTS {
                                capped = true;
                                continue;
                            }
                            let a_out = fa.round.as_ref().is_some_and(|r| r.out);
                            let (inner, outer) = if a_out { (bi, bj) } else { (bj, bi) };
                            let mut st = stretch;
                            if let Some(r) = st.round.as_mut() {
                                r.inner = inner.id.clone();
                                r.outer = outer.id.clone();
                            }
                            let length = st.t1 - st.t0;
                            joints.push(Joint {
                                key: format!("{}|{}", joint_key("lap", &bi.id, &fa.name, &bj.id, &fb.name), edge),
                                kind: Kind::Lap,
                                round: true,
                                bodies: [bi.id.clone(), bj.id.clone()],
                                faces: [fa.name.clone(), fb.name.clone()],
                                stretches: vec![st],
                                length,
                                pair: None,
                            });
                        }
                    }
                }
            }
        }
    }
    if o.flares {
        for jt in flare_joints(bodies, &flats, o.gap, o.fill, covers) {
            if joints.len() >= WELD_MAX_JOINTS {
                capped = true;
                break;
            }
            joints.push(jt);
        }
    }
    (joints, capped)
}

// ---------------------------------------------------------------- flare grooves beside round faces

struct Bar {
    o: V3,
    d: V3,
    r: f64,
    name: String,
    tris: Vec<[V3; 3]>,
}

fn round_bars(body: &Body) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    for f in &body.faces {
        let Some(r) = &f.round else { continue };
        if !r.out || !(r.r >= WELD_FLARE_MIN - TOL) || f.tris.is_empty() {
            continue;
        }
        let d = forward(norm(r.d));
        let o = sub(r.o, mul(d, dot(r.o, d)));
        let idx = out.iter().position(|x| (x.r - r.r).abs() <= TOL && len(cross(x.d, d)) <= 1e-6 && len(sub(x.o, o)) <= TOL);
        let idx = match idx {
            Some(i) => i,
            None => {
                out.push(Bar { o, d, r: r.r, name: f.name.clone(), tris: Vec::new() });
                out.len() - 1
            }
        };
        if let Some(bar) = out.get_mut(idx) {
            bar.tris.extend(f.tris.iter().copied());
            if f.name < bar.name {
                bar.name = f.name.clone();
            }
        }
    }
    out
}

fn run_of(bar: &Bar, from: V3, e: V3) -> Vec<Iv> {
    let l: Vec<Iv> = bar
        .tris
        .iter()
        .map(|t| {
            let x: Vec<f64> = t.iter().map(|p| dot(sub(*p, from), e)).collect();
            [x.iter().copied().fold(f64::INFINITY, f64::min), x.iter().copied().fold(f64::NEG_INFINITY, f64::max)]
        })
        .collect();
    union(&l)
}

fn reaches(bar: &Bar, c: V3, dir: V3) -> bool {
    bar.tris.iter().any(|t| hit(c, dir, t).is_some_and(|s| s > 0.9 * bar.r && s < 1.01 * bar.r))
}

fn arc_there(bar: &Bar, c: V3, down: V3, side: V3, w: f64) -> bool {
    let a = (1.0f64).min(w / bar.r).asin();
    [0.08, 0.5, 0.92].iter().all(|k| reaches(bar, c, add(mul(down, js::cos(k * a)), mul(side, js::sin(k * a)))))
}

fn clear_groove(mut i: Vec<Iv>, e: V3, points: &[V3], bodies: &[Rc<Body>]) -> Vec<Iv> {
    for p in points {
        i = clear_line(i, bodies, *p, e);
    }
    i
}

const PROBES: [f64; 3] = [0.45, 0.7, 0.93];

fn flare_joints(bodies: &[Rc<Body>], flats: &[Vec<Rc<Face>>], gap: f64, fill: f64, covers: &[Rc<Body>]) -> Vec<Joint> {
    let mut joints = Vec::new();
    let bars: Vec<Vec<Bar>> = bodies.iter().map(|b| round_bars(b)).collect();
    let make = |joints: &mut Vec<Joint>, kind: Kind, key: String, ids: [String; 2], names: [String; 2], stretches: Vec<Stretch>| {
        let pair = key.rfind('|').map(|k| key[..k].to_string());
        let length = stretches.iter().fold(0.0, |n, x| n + (x.t1 - x.t0));
        joints.push(Joint { key, kind, round: false, bodies: ids, faces: names, stretches, length, pair });
    };
    let sin01 = (0.01 * std::f64::consts::PI / 180.0).sin();
    for (i, bi) in bodies.iter().enumerate() {
        let Some(bi_bars) = bars.get(i) else { continue };
        for bar in bi_bars {
            for (j, bj) in bodies.iter().enumerate() {
                if i == j {
                    continue;
                }
                let Some(fj) = flats.get(j) else { continue };
                for f in fj {
                    let n = f.n;
                    if dot(bar.d, n).abs() > sin01 {
                        continue;
                    }
                    let h = dot(n, sub(bar.o, f.o));
                    if h < bar.r - TOL || h > bar.r + gap + TOL {
                        continue;
                    }
                    let e = bar.d;
                    let q = sub(bar.o, mul(n, h));
                    let g = if h - bar.r > TOL { h - bar.r } else { 0.0 };
                    let run = run_of(bar, bar.o, e);
                    let w = jsmax(WELD_FLARE_MIN, jsmin(fill, bar.r));
                    let top = g + bar.r - (bar.r * bar.r - w * w).sqrt();
                    for side in [norm(cross(n, e)), norm(cross(e, n))] {
                        let mut iv = intersect(&run, &cover(f, add(q, mul(side, EPS)), e));
                        iv.retain(|[a, b]| arc_there(bar, add(bar.o, mul(e, (a + b) / 2.0)), mul(n, -1.0), side, w));
                        let points: Vec<V3> = PROBES
                            .iter()
                            .flat_map(|k| {
                                let x = k * w;
                                let y = g + bar.r - (bar.r * bar.r - x * x).sqrt();
                                [0.15, 0.55, 0.9].map(|v| add(q, add(mul(side, x), mul(n, v * jsmax(y, 0.01)))))
                            })
                            .collect();
                        iv = clear_groove(iv, e, &points, covers);
                        if iv.is_empty() {
                            continue;
                        }
                        let key = format!("{}|{}", joint_key("flarebevel", &bi.id, &bar.name, &bj.id, &f.name), dir_word(side));
                        let stretches = iv
                            .iter()
                            .map(|[a, b]| {
                                let mut s = Stretch::new(Kind::FlareBevel, q, e, *a, *b);
                                s.n = n;
                                s.side = side;
                                s.r = bar.r;
                                s.gap = g;
                                s.fill = w;
                                s.cut = fill > bar.r + TOL;
                                s.top = top;
                                s
                            })
                            .collect();
                        make(
                            &mut joints,
                            Kind::FlareBevel,
                            key,
                            [bi.id.clone(), bj.id.clone()],
                            [bar.name.clone(), f.name.clone()],
                            stretches,
                        );
                    }
                }
            }
        }
    }
    for (i, bi) in bodies.iter().enumerate() {
        for (j, bj) in bodies.iter().enumerate().skip(i + 1) {
            let (Some(bai), Some(baj)) = (bars.get(i), bars.get(j)) else { continue };
            for a in bai {
                for b in baj {
                    if len(cross(a.d, b.d)) > sin01 {
                        continue;
                    }
                    let e = a.d;
                    let mut w = sub(b.o, a.o);
                    w = sub(w, mul(e, dot(w, e)));
                    let dd = len(w);
                    if dd < a.r + b.r - TOL || dd > a.r + b.r + gap + TOL {
                        continue;
                    }
                    let u = mul(w, 1.0 / dd);
                    let g = if dd - a.r - b.r > TOL { dd - a.r - b.r } else { 0.0 };
                    let q = add(a.o, mul(u, a.r + g / 2.0));
                    let small = jsmin(a.r, b.r);
                    let ww = jsmax(WELD_FLARE_MIN, jsmin(fill, small));
                    let run = intersect(&run_of(a, a.o, e), &run_of(b, a.o, e));
                    let shift = dot(sub(b.o, a.o), e);
                    for side in [norm(cross(e, u)), norm(cross(u, e))] {
                        let i0: Vec<Iv> = run
                            .iter()
                            .copied()
                            .filter(|[x, y]| {
                                arc_there(a, add(a.o, mul(e, (x + y) / 2.0)), u, side, ww)
                                    && arc_there(b, add(b.o, mul(e, (x + y) / 2.0 - shift)), mul(u, -1.0), side, ww)
                            })
                            .collect();
                        let points: Vec<V3> = PROBES
                            .iter()
                            .flat_map(|k| {
                                let y = k * ww;
                                let xa = -(a.r + g / 2.0) + (a.r * a.r - y * y).sqrt();
                                let xb = b.r + g / 2.0 - (b.r * b.r - y * y).sqrt();
                                [0.1, 0.5, 0.9].map(|v| add(q, add(mul(u, xa + v * (xb - xa)), mul(side, y))))
                            })
                            .collect();
                        let iv = clear_groove(i0, e, &points, covers);
                        if iv.is_empty() {
                            continue;
                        }
                        let key = format!("{}|{}", joint_key("flarev", &bi.id, &a.name, &bj.id, &b.name), dir_word(side));
                        let stretches = iv
                            .iter()
                            .map(|[x, y]| {
                                let mut s = Stretch::new(Kind::FlareV, q, e, *x, *y);
                                s.u = u;
                                s.side = side;
                                s.r1 = a.r;
                                s.r2 = b.r;
                                s.gap = g;
                                s.fill = ww;
                                s.cut = fill > small + TOL;
                                s
                            })
                            .collect();
                        make(&mut joints, Kind::FlareV, key, [bi.id.clone(), bj.id.clone()], [a.name.clone(), b.name.clone()], stretches);
                    }
                }
            }
        }
    }
    joints
}

// ---------------------------------------------------------------- the plain topology handed to the prism writer

/// A segment tag (`i` or `id` of the JS segment).
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Num(f64),
    Str(String),
    None,
}

impl Tag {
    fn json(&self) -> Option<Value> {
        match self {
            Tag::Num(n) => Some(crate::jv::num(*n)),
            Tag::Str(s) => Some(Value::String(s.clone())),
            Tag::None => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Seg {
    Line { a: [f64; 2], b: [f64; 2], i: Tag },
    Arc { a: [f64; 2], b: [f64; 2], c: [f64; 2], r: f64, mid: [f64; 2], i: Tag },
    Circle { c: [f64; 2], r: f64, id: Tag },
}

fn line(a: [f64; 2], b: [f64; 2], i: f64) -> Seg {
    Seg::Line { a, b, i: Tag::Num(i) }
}

#[derive(Clone, Debug)]
pub struct Loop {
    pub segs: Vec<Seg>,
    pub circle_ccw: Option<bool>,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
}

/// What the JS hands to `prism(profile, frame, z0, z1, label)`.
#[derive(Clone, Debug)]
pub struct PrismSpec {
    pub outer: Loop,
    pub holes: Vec<Loop>,
    pub frame: Frame,
    pub z0: f64,
    pub z1: f64,
}

fn p2(a: [f64; 2]) -> Value {
    json!([crate::jv::num(a[0]), crate::jv::num(a[1])])
}
fn p3(a: V3) -> Value {
    json!([crate::jv::num(a[0]), crate::jv::num(a[1]), crate::jv::num(a[2])])
}

impl Seg {
    pub fn json(&self) -> Value {
        let mut m = serde_json::Map::new();
        let put = |m: &mut serde_json::Map<String, Value>, k: &str, v: Value| {
            m.insert(k.to_string(), v);
        };
        match self {
            Seg::Line { a, b, i } => {
                put(&mut m, "type", json!("line"));
                put(&mut m, "a", p2(*a));
                put(&mut m, "b", p2(*b));
                if let Some(t) = i.json() {
                    put(&mut m, "i", t);
                }
            }
            Seg::Arc { a, b, c, r, mid, i } => {
                put(&mut m, "type", json!("arc"));
                put(&mut m, "a", p2(*a));
                put(&mut m, "b", p2(*b));
                put(&mut m, "c", p2(*c));
                put(&mut m, "r", crate::jv::num(*r));
                put(&mut m, "mid", p2(*mid));
                if let Some(t) = i.json() {
                    put(&mut m, "i", t);
                }
            }
            Seg::Circle { c, r, id } => {
                put(&mut m, "type", json!("circle"));
                put(&mut m, "c", p2(*c));
                put(&mut m, "r", crate::jv::num(*r));
                if let Some(t) = id.json() {
                    put(&mut m, "id", t);
                }
            }
        }
        Value::Object(m)
    }
}

impl Loop {
    pub fn json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("segs".into(), Value::Array(self.segs.iter().map(Seg::json).collect()));
        if let Some(c) = self.circle_ccw {
            m.insert("circleCcw".into(), Value::Bool(c));
        }
        Value::Object(m)
    }
}

impl Frame {
    pub fn json(&self) -> Value {
        json!({"o": p3(self.o), "x": p3(self.x), "y": p3(self.y), "n": p3(self.n)})
    }
}

impl PrismSpec {
    pub fn json(&self) -> Value {
        json!({
            "outer": self.outer.json(),
            "holes": self.holes.iter().map(Loop::json).collect::<Vec<_>>(),
            "frame": self.frame.json(),
            "z0": crate::jv::num(self.z0),
            "z1": crate::jv::num(self.z1),
        })
    }
}

fn plain_loop(segs: Vec<Seg>) -> Loop {
    Loop { segs, circle_ccw: None }
}

/// The exact solid of one flare groove weld: stretch s from `from` to `to`.
pub fn flare_topo(s: &Stretch, from: f64, to: f64) -> PrismSpec {
    let w = s.fill;
    let g = s.gap;
    let half = |r: f64| (1.0f64).min(w / r).asin() / 2.0;
    let (x, y, segs);
    if s.kind == Kind::FlareBevel {
        x = s.side;
        y = s.n;
        let r = s.r;
        let top = g + r - (r * r - w * w).sqrt();
        let h = half(r);
        let mut sg = vec![
            line([0.0, 0.0], [w, 0.0], 0.0),
            line([w, 0.0], [w, top], 1.0),
            Seg::Arc { a: [w, top], b: [0.0, g], c: [0.0, r + g], r, mid: [r * js::sin(h), r + g - r * js::cos(h)], i: Tag::Num(2.0) },
        ];
        if g > 0.0 {
            sg.push(line([0.0, g], [0.0, 0.0], 3.0));
        }
        segs = sg;
    } else {
        x = s.u;
        y = s.side;
        let (a, b) = (s.r1, s.r2);
        let ca = -(a + g / 2.0);
        let cb = b + g / 2.0;
        let xa = ca + (a * a - w * w).sqrt();
        let xb = cb - (b * b - w * w).sqrt();
        let ha = half(a);
        let hb = half(b);
        let mut sg = Vec::new();
        if g > 0.0 {
            sg.push(line([-g / 2.0, 0.0], [g / 2.0, 0.0], 0.0));
        }
        sg.push(Seg::Arc {
            a: [g / 2.0, 0.0],
            b: [xb, w],
            c: [cb, 0.0],
            r: b,
            mid: [cb - b * js::cos(hb), b * js::sin(hb)],
            i: Tag::Num(1.0),
        });
        sg.push(line([xb, w], [xa, w], 2.0));
        sg.push(Seg::Arc {
            a: [xa, w],
            b: [-g / 2.0, 0.0],
            c: [ca, 0.0],
            r: a,
            mid: [ca + a * js::cos(ha), a * js::sin(ha)],
            i: Tag::Num(3.0),
        });
        segs = sg;
    }
    let n = cross(x, y);
    let mut o = add(s.q, mul(s.e, s.t0 + from));
    if dot(n, s.e) < 0.0 {
        o = add(s.q, mul(s.e, s.t0 + to));
    }
    PrismSpec { outer: plain_loop(segs), holes: Vec::new(), frame: Frame { o, x, y, n: norm(n) }, z0: 0.0, z1: to - from }
}

// ---------------------------------------------------------------- laps between round faces

fn wrap(a: f64) -> f64 {
    ((a % TURN) + TURN) % TURN
}

fn axis_frame(r: &Round) -> RoundLap {
    let d = forward(norm(r.d));
    let o = sub(r.o, mul(d, dot(r.o, d)));
    let x = norm(cross(d, if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
    RoundLap { o, d, x, y: cross(d, x), ..Default::default() }
}

/// `{ u, th }`: a point unrolled about the frame's axis.
pub fn unroll(f: &RoundLap, p: V3) -> (f64, f64) {
    let w = sub(p, f.o);
    (dot(w, f.d), js::atan2(dot(w, f.y), dot(w, f.x)))
}

pub fn at_radius(f: &RoundLap, u: f64, th: f64, r: f64) -> V3 {
    add(add(f.o, mul(f.d, u)), add(mul(f.x, r * js::cos(th)), mul(f.y, r * js::sin(th))))
}

struct Patch {
    u0: f64,
    u1: f64,
    th0: f64,
    span: f64,
}

fn round_patch(f: &RoundLap, r: &Round) -> Option<Patch> {
    let us: Vec<f64> = r.circles.iter().map(|c| unroll(f, *c).0).collect();
    if us.is_empty() {
        return None;
    }
    let u0 = us.iter().copied().fold(f64::INFINITY, f64::min);
    let u1 = us.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut ths: Vec<f64> = Vec::new();
    for p in &r.lines {
        let th = wrap(unroll(f, *p).1);
        if !ths.iter().any(|a| jsmin(wrap(a - th), wrap(th - a)) < 1e-6) {
            ths.push(th);
        }
    }
    let (mut th0, mut span) = (0.0, TURN);
    if let [a, b] = ths[..] {
        let ab = wrap(b - a);
        let m = wrap(unroll(f, r.mid).1 - a);
        if m < ab {
            th0 = a;
            span = ab;
        } else {
            th0 = b;
            span = TURN - ab;
        }
    } else if !ths.is_empty() {
        return None;
    }
    if !(u1 - u0 > SHORT) || (r.r * span * (u1 - u0) - r.area).abs() > 1e-5 * r.area {
        return None;
    }
    Some(Patch { u0, u1, th0, span })
}

struct Arc2 {
    th0: f64,
    span: f64,
}

fn arcs_shared(a: &Patch, b: &Patch) -> Vec<Arc2> {
    if a.span >= TURN - 1e-9 {
        return vec![Arc2 { th0: b.th0, span: b.span }];
    }
    if b.span >= TURN - 1e-9 {
        return vec![Arc2 { th0: a.th0, span: a.span }];
    }
    let at = wrap(b.th0 - a.th0);
    let mut out = Vec::new();
    for s in [at - TURN, at] {
        let lo = jsmax(0.0, s);
        let hi = jsmin(a.span, s + b.span);
        if hi - lo > 1e-6 {
            out.push(Arc2 { th0: wrap(a.th0 + lo), span: hi - lo });
        }
    }
    out
}

/// The overlap of two round faces about one axis, one convex and one concave, at most `gap` apart: its edges.
pub fn round_lap(fa: &Face, fb: &Face, gap: f64) -> Vec<(String, Stretch)> {
    let (Some(a), Some(b)) = (&fa.round, &fb.round) else { return Vec::new() };
    if a.out == b.out || len(cross(norm(a.d), norm(b.d))) > (0.01 * std::f64::consts::PI / 180.0).sin() {
        return Vec::new();
    }
    let f = axis_frame(a);
    let w = sub(b.o, f.o);
    if len(sub(w, mul(f.d, dot(w, f.d)))) > TOL {
        return Vec::new();
    }
    let (r_in, r_out) = if a.out { (a.r, b.r) } else { (b.r, a.r) };
    if r_out - r_in < -0.01 || r_out - r_in > gap + TOL {
        return Vec::new();
    }
    let (Some(pa), Some(pb)) = (round_patch(&f, a), round_patch(&f, b)) else { return Vec::new() };
    let u0 = jsmax(pa.u0, pb.u0);
    let u1 = jsmin(pa.u1, pb.u1);
    if !(u1 - u0 > SHORT) {
        return Vec::new();
    }
    let rc = (r_in + r_out) / 2.0;
    let mut out = Vec::new();
    let radial = |th: f64| add(mul(f.x, js::cos(th)), mul(f.y, js::sin(th)));
    for (k, arc) in arcs_shared(&pa, &pb).iter().enumerate() {
        let full = arc.span >= TURN - 1e-9;
        let base = RoundLap {
            o: f.o,
            d: f.d,
            x: f.x,
            y: f.y,
            r_in,
            r_out,
            rc,
            u0,
            u1,
            th0: arc.th0,
            span: if full { TURN } else { arc.span },
            full,
            ..Default::default()
        };
        let mut push = |edge: &str, t0: f64, t1: f64, inward: V3, place: Option<V3>| {
            let mut st = Stretch::new(Kind::Lap, [0.0; 3], [0.0; 3], t0, t1);
            st.round = Some(RoundLap { edge: edge.to_string(), ..base.clone() });
            st.inward = inward;
            st.gap = jsmax(0.0, r_out - r_in);
            st.place = place;
            out.push((if k > 0 { format!("{edge}:{k}") } else { edge.to_string() }, st));
        };
        push("u0", 0.0, rc * base.span, f.d, None);
        push("u1", 0.0, rc * base.span, mul(f.d, -1.0), None);
        if full {
            continue;
        }
        let tangent = |th: f64| add(mul(f.x, -js::sin(th)), mul(f.y, js::cos(th)));
        push("a0", u0, u1, tangent(arc.th0), Some(radial(arc.th0)));
        push("a1", u0, u1, mul(tangent(arc.th0 + arc.span), -1.0), Some(radial(arc.th0 + arc.span)));
    }
    out
}

// ---------------------------------------------------------------- tacks, stitches

/// Tacks of `size` at `pitch` spread evenly over a stretch of length L: [[from, to]].
pub fn tack_spans(l: f64, size: f64, pitch: f64, most: usize) -> Vec<Iv> {
    if !(l > size + TOL) {
        return vec![[0.0, l]];
    }
    let step = jsmax(pitch, size);
    let n = jsmin(most as f64, js::trunc((l - size) / step + 1e-9) + 1.0);
    let lead = (l - ((n - 1.0) * step + size)) / 2.0;
    (0..(n.max(0.0) as usize)).map(|k| [lead + k as f64 * step, lead + k as f64 * step + size]).collect()
}

/// Intermittent welds along one stretch (t0 to t1): welds of `length` start at origin + shift, + pitch, … → [[from, to]] in mm from t0.
pub fn stitch_spans(t0: f64, t1: f64, length: f64, pitch: f64, shift: f64, origin: f64, end: f64, most: usize) -> Vec<Iv> {
    if !(t1 - t0 > SHORT) {
        return Vec::new();
    }
    if end - origin <= length + TOL {
        return vec![[0.0, t1 - t0]];
    }
    let step = jsmax(pitch, length);
    let mut out = Vec::new();
    let mut k = 0.0;
    while out.len() < most {
        let a = origin + shift + k * step;
        if a >= t1 - SHORT {
            break;
        }
        let lo = jsmax(a, t0);
        let hi = jsmin(a + length, t1);
        if hi - lo > SHORT {
            out.push([lo - t0, hi - t0]);
        }
        k += 1.0;
    }
    out
}

/// Where a joint runs along its own line: [first, last] of its stretches.
pub fn joint_range(j: &Joint) -> Iv {
    [j.stretches.iter().fold(f64::INFINITY, |m, s| jsmin(m, s.t0)), j.stretches.iter().fold(f64::NEG_INFINITY, |m, s| jsmax(m, s.t1))]
}

#[derive(Clone, Debug)]
pub struct PairSide {
    pub key: String,
    pub origin: f64,
    pub side: u8,
}

/// The two sides of a plate: pairs of fillet joints (see the JS). → [(key, origin, side)] in the order they were set.
pub fn pair_sides(joints: &[Joint], bodies: &[Rc<Body>]) -> Vec<PairSide> {
    let mut out: Vec<PairSide> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let by_id: HashMap<&str, &Rc<Body>> = bodies.iter().map(|b| (b.id.as_str(), b)).collect();
    let fil: Vec<&Joint> = joints.iter().filter(|j| j.kind == Kind::Fillet && !j.stretches.is_empty()).collect();
    for (i, a) in fil.iter().enumerate() {
        if taken.contains(&a.key) {
            continue;
        }
        let Some(sa) = a.stretches.first() else { continue };
        let ra = joint_range(a);
        for b in fil.iter().skip(i + 1) {
            if taken.contains(&b.key) || b.bodies[0] != a.bodies[0] || b.bodies[1] != a.bodies[1] {
                continue;
            }
            let Some(sb) = b.stretches.first() else { continue };
            if len(cross(sa.e, sb.e)) > 1e-6 || dot(sa.e, sb.e) < 0.0 {
                continue;
            }
            let d = sub(sb.q, sa.q);
            let k = dot(d, sa.e);
            let rb = joint_range(b);
            let lo = jsmax(ra[0], k + rb[0]);
            let hi = jsmin(ra[1], k + rb[1]);
            if !(hi - lo > SHORT) {
                continue;
            }
            let off = sub(d, mul(sa.e, k));
            let mut sides = false;
            let mut w = 0;
            while w < 2 && !sides {
                let body = by_id.get(a.bodies[w].as_str());
                if let Some(body) = body {
                    let fa = body.faces.iter().find(|f| f.name == a.faces[w]);
                    let fb = body.faces.iter().find(|f| f.name == b.faces[w]);
                    if let (Some(fa), Some(fb)) = (fa, fb) {
                        if dot(fa.n, fb.n) <= -1.0 + 1e-6 {
                            let slab = dot(fa.n, sub(fa.o, fb.o));
                            if slab > TOL {
                                let mid = add(add(sa.q, mul(sa.e, (lo + hi) / 2.0)), mul(off, 0.5));
                                let [mn, mx] = body.bx;
                                let th = (0..3).map(|c| fa.n[c].abs() * (mx[c] - mn[c])).fold(f64::NEG_INFINITY, f64::max);
                                let g = norm(cross(fa.n, sa.e));
                                if !(slab > th + 2e-3 || !(inside(body, add(mid, mul(g, 0.05))) || inside(body, sub(mid, mul(g, 0.05))))) {
                                    sides = true;
                                }
                            }
                        }
                    }
                }
                w += 1;
            }
            if !sides {
                continue;
            }
            let x0 = jsmin(ra[0], k + rb[0]);
            out.push(PairSide { key: a.key.clone(), origin: x0, side: 0 });
            out.push(PairSide { key: b.key.clone(), origin: x0 - k, side: 1 });
            taken.push(a.key.clone());
            taken.push(b.key.clone());
            break;
        }
    }
    out
}

// ---------------------------------------------------------------- beads

#[derive(Clone, Copy, Debug)]
pub struct BeadSize {
    pub leg: f64,
    pub width: f64,
    pub height: f64,
}

/// The section of a bead and the frame it is extruded in.
pub fn bead_section(s: &Stretch, from: f64, to: f64, size: &BeadSize, pass: usize, passes: usize) -> (Frame, Vec<Seg>) {
    let at = |t: f64| add(s.q, mul(s.e, s.t0 + t));
    let (frame, segs);
    if s.kind == Kind::Fillet {
        let x = s.u;
        let mut n = s.e;
        let mut o = at(from);
        let mut y = cross(n, x);
        if dot(s.v, y) < 0.0 {
            n = mul(n, -1.0);
            o = at(to);
            y = cross(n, x);
        }
        frame = Frame { o, x, y, n };
        let a = size.leg + s.du;
        let b = size.leg + s.dv;
        let p: [[f64; 2]; 3] = [[0.0, 0.0], [a, 0.0], [b * dot(s.v, x), b * dot(s.v, y)]];
        let mut q = p.to_vec();
        if passes > 1 {
            let at1 = |k: usize, pt: [f64; 2]| {
                let f = ((k as f64) / (passes as f64)).sqrt();
                [pt[0] * f, pt[1] * f]
            };
            q = if pass == 1 {
                vec![[0.0, 0.0], at1(1, p[1]), at1(1, p[2])]
            } else {
                vec![at1(pass - 1, p[1]), at1(pass, p[1]), at1(pass, p[2]), at1(pass - 1, p[2])]
            };
        }
        let m = q.len();
        segs = q.iter().enumerate().map(|(i, pt)| line(*pt, q.get((i + 1) % m).copied().unwrap_or(*pt), i as f64)).collect();
    } else {
        let n = s.e;
        let y = s.n;
        let x = cross(y, n);
        frame = Frame { o: at(from), x, y, n };
        let h = jsmin(size.height, (size.width + s.gap) / 2.0);
        let a = (size.width + s.gap) / 2.0;
        let cy = (h * h - a * a) / (2.0 * h);
        segs = vec![
            line([-a, 0.0], [a, 0.0], 0.0),
            Seg::Arc { a: [a, 0.0], b: [-a, 0.0], c: [0.0, cy], r: h - cy, mid: [0.0, h], i: Tag::Num(1.0) },
        ];
    }
    (frame, segs)
}

/// The exact solid of one bead: stretch s from `from` to `to` (mm along it). A fillet laid in `passes` passes: see the JS.
pub fn bead_topo(s: &Stretch, from: f64, to: f64, size: &BeadSize, pass: usize, passes: usize) -> PrismSpec {
    let (frame, segs) = bead_section(s, from, to, size, pass, passes);
    PrismSpec { outer: plain_loop(segs), holes: Vec::new(), frame, z0: 0.0, z1: to - from }
}

// ---------------------------------------------------------------- spot welds

#[derive(Clone, Copy, Debug)]
pub struct SpotSpec<'a> {
    pub diameter: f64,
    pub by: &'a str,
    pub pitch: f64,
    pub count: f64,
    pub ends: f64,
}

#[derive(Clone, Debug)]
pub struct SpotSpans {
    pub at: Vec<f64>,
    pub crowded: f64,
}

/// The spot centers along a stretch of length L, in mm from its start.
pub fn spot_spans(l: f64, sp: &SpotSpec, most: usize) -> SpotSpans {
    let e = jsmax(sp.ends, sp.diameter / 2.0);
    let usable = l - 2.0 * e;
    if usable < -TOL || most < 1 {
        return SpotSpans { at: Vec::new(), crowded: 0.0 };
    }
    let fit = js::trunc(jsmax(0.0, usable) / sp.diameter + 1e-9) + 1.0;
    if sp.by == "count" {
        let n = jsmin(jsmin(sp.count, fit), most as f64);
        let at = if n == 1.0 { vec![l / 2.0] } else { (0..(n.max(0.0) as usize)).map(|k| e + k as f64 * usable / (n - 1.0)).collect() };
        return SpotSpans { at, crowded: jsmax(0.0, sp.count - fit) };
    }
    let step = jsmax(sp.pitch, sp.diameter);
    let all = js::trunc(jsmax(0.0, usable) / step + 1e-9) + 1.0;
    let n = jsmin(all, most as f64);
    let lead = (l - (all - 1.0) * step) / 2.0;
    SpotSpans { at: (0..(n.max(0.0) as usize)).map(|k| lead + k as f64 * step).collect(), crowded: 0.0 }
}

/// Is the point, taken along the face's normal, over the face?
pub fn over(f: &Face, p: V3) -> bool {
    f.tris.iter().any(|t| hit(add(p, f.n), mul(f.n, -1.0), t).is_some())
}

/// How much of the body lies behind the face at p: the first surface met going in.
pub fn depth_at(body: &Body, p: V3, into: V3) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in &body.tris {
        if let Some(s) = hit(p, into, t) {
            if s > 1e-3 && best.map_or(true, |b| s < b) {
                best = Some(s);
            }
        }
    }
    best
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub o: V3,
    pub n: V3,
    pub h: f64,
    pub at: V3,
}

#[derive(Clone, Debug, Default)]
pub struct SpotsOut {
    pub spots: Vec<Spot>,
    pub off: f64,
    pub crowded: f64,
    pub blocked: f64,
    pub deep: bool,
    pub capped: bool,
}

pub type ById = HashMap<String, Rc<Body>>;

#[derive(Clone, Copy, Debug)]
pub struct SpotSize<'a> {
    pub diameter: f64,
    pub inset: f64,
    pub by: &'a str,
    pub pitch: f64,
    pub count: f64,
}

/// The spots of one lap joint J (from findJoints with `laps`).
pub fn place_spots(j: &Joint, by_id: &ById, size: &SpotSize, covers: &[Rc<Body>], placed: &mut Vec<Spot>, most: usize) -> SpotsOut {
    let mut out = SpotsOut::default();
    let (Some(a), Some(b)) = (by_id.get(&j.bodies[0]), by_id.get(&j.bodies[1])) else { return out };
    for s in &j.stretches {
        let (Some(sfa), Some(sfb)) = (&s.fa, &s.fb) else { continue };
        let got = spot_spans(
            s.t1 - s.t0,
            &SpotSpec { diameter: size.diameter, by: size.by, pitch: size.pitch, count: size.count, ends: size.inset },
            WELD_MAX_BEADS,
        );
        out.crowded += got.crowded;
        for t in got.at {
            let p = add(add(s.q, mul(s.e, s.t0 + t)), mul(s.inward, size.inset));
            let pa = onto(sfa, p);
            let pb = onto(sfb, p);
            if !over(sfa, pa) || !over(sfb, pb) {
                out.off += 1.0;
                continue;
            }
            if placed.iter().any(|x| dot(x.n, s.n) > 0.99 && len(sub(x.at, pa)) < size.diameter - TOL) {
                out.crowded += 1.0;
                continue;
            }
            let (Some(mut ta), Some(mut tb)) = (depth_at(a, pa, mul(s.n, -1.0)), depth_at(b, pb, s.n)) else {
                out.off += 1.0;
                continue;
            };
            if ta > WELD_SPOT_MAX_DEPTH || tb > WELD_SPOT_MAX_DEPTH {
                out.deep = true;
                ta = jsmin(ta, WELD_SPOT_MAX_DEPTH);
                tb = jsmin(tb, WELD_SPOT_MAX_DEPTH);
            }
            let o = sub(pa, mul(s.n, ta));
            let h = ta + dot(sub(pb, pa), s.n) + tb;
            if covers
                .iter()
                .any(|x| !Rc::ptr_eq(x, a) && !Rc::ptr_eq(x, b) && !within(x, sub(o, mul(s.n, 0.05)), s.n, 0.0, h + 0.1).is_empty())
            {
                out.blocked += 1.0;
                continue;
            }
            if out.spots.len() >= most {
                out.capped = true;
                return out;
            }
            let spot = Spot { o, n: s.n, h, at: pa };
            out.spots.push(spot.clone());
            placed.push(spot);
        }
    }
    out
}

/// The exact solid of one spot: a round pin of the spot diameter from `spot.o` along its axis.
pub fn spot_topo(spot: &Spot, diameter: f64) -> PrismSpec {
    let n = spot.n;
    let x = norm(cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    PrismSpec {
        outer: Loop { segs: vec![Seg::Circle { c: [0.0, 0.0], r: diameter / 2.0, id: Tag::Str("side".into()) }], circle_ccw: Some(true) },
        holes: Vec::new(),
        frame: Frame { o: spot.o, x, y: cross(n, x), n },
        z0: 0.0,
        z1: spot.h,
    }
}

// ---------------------------------------------------------------- projection welds

/// The key of the overlap of two faces.
pub fn overlap_key(j: &Joint) -> String {
    joint_key("overlap", &j.bodies[0], &j.faces[0], &j.bodies[1], &j.faces[1])
}

#[derive(Clone, Debug)]
pub struct Overlap {
    pub key: String,
    pub bodies: [String; 2],
    pub faces: [String; 2],
    pub round: bool,
    pub joints: Vec<Joint>,
    pub sheet: Option<SheetPair>,
}

/// The lap joints put together by the two faces they are of.
pub fn overlaps(joints: &[Joint]) -> Vec<Overlap> {
    let mut out: Vec<Overlap> = Vec::new();
    for j in joints {
        if j.kind != Kind::Lap {
            continue;
        }
        let key = overlap_key(j);
        let idx = match out.iter().position(|o| o.key == key) {
            Some(i) => i,
            None => {
                out.push(Overlap {
                    key: key.clone(),
                    bodies: j.bodies.clone(),
                    faces: j.faces.clone(),
                    round: j.round,
                    joints: Vec::new(),
                    sheet: None,
                });
                out.len() - 1
            }
        };
        if let Some(o) = out.get_mut(idx) {
            o.joints.push(j.clone());
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct ProjSize<'a> {
    pub shape: &'a str,
    pub diameter: f64,
    pub ring_width: f64,
    pub length: f64,
    pub width: f64,
    pub turn: f64,
    pub into: f64,
}

/// The size of a projection weld across the closest it may sit to another one.
pub fn proj_span(size: &ProjSize) -> f64 {
    if size.shape == "oval" { jsmax(size.length, size.width) } else { size.diameter }
}

/// The long axis of an oval on the contact whose normal is n.
pub fn proj_axis(n: V3, frame: &Frame, turn: f64) -> V3 {
    let mut x = sub(frame.x, mul(n, dot(frame.x, n)));
    if len(x) < 1e-6 {
        x = sub(frame.y, mul(n, dot(frame.y, n)));
    }
    x = norm(x);
    let way = if dot(n, frame.n) < -1e-9 { mul(n, -1.0) } else { n };
    let a = turn * std::f64::consts::PI / 180.0;
    norm(add(mul(x, js::cos(a)), mul(cross(way, x), js::sin(a))))
}

/// Where in the plane of the contact a weld's material is looked at for a body in its way: [[along x, across]].
pub fn proj_probes(size: &ProjSize) -> Vec<[f64; 2]> {
    let four = |a: f64, b: f64| vec![[a, 0.0], [-a, 0.0], [0.0, b], [0.0, -b]];
    if size.shape == "ring" {
        let h = (size.diameter - size.ring_width) / 2.0;
        return four(h, h);
    }
    if size.shape == "oval" {
        let mut v = vec![[0.0, 0.0]];
        v.extend(four(0.45 * jsmax(size.length, size.width), 0.45 * size.width));
        return v;
    }
    let mut v = vec![[0.0, 0.0]];
    v.extend(four(0.45 * size.diameter, 0.45 * size.diameter));
    v
}

#[derive(Clone, Debug)]
pub struct End {
    pub body: Rc<Body>,
    pub face: Option<Rc<Face>>,
    pub depth: f64,
}

#[derive(Clone, Debug)]
pub struct Contact {
    pub at: V3,
    pub n: V3,
    pub far: f64,
    pub gap: f64,
    pub ta: f64,
    pub tb: f64,
    pub ends: Option<(End, End)>,
}

fn find_face(body: &Rc<Body>, name: &str) -> Option<Rc<Face>> {
    body.faces.iter().find(|f| f.name == name).cloned()
}

/// `sheet_radius` of the JS: the sheet's other face about the same axis: the radius there.
pub fn sheet_radius(body: &Body, f: &RoundLap, r: f64, u: f64, th: f64, inward: bool) -> Option<f64> {
    let mut best: Option<f64> = None;
    for face in &body.faces {
        let Some(rd) = &face.round else { continue };
        if rd.out == inward || (if inward { rd.r >= r - TOL } else { rd.r <= r + TOL }) {
            continue;
        }
        if let Some(b) = best {
            if if inward { rd.r <= b } else { rd.r >= b } {
                continue;
            }
        }
        if len(cross(norm(rd.d), f.d)) > 1e-6 {
            continue;
        }
        let w = sub(rd.o, f.o);
        if len(sub(w, mul(f.d, dot(w, f.d)))) > TOL {
            continue;
        }
        let p = at_radius(f, u, th, r);
        let way = mul(sub(at_radius(f, u, th, rd.r), p), 1.0 / (rd.r - r));
        let dir = if inward { mul(way, -1.0) } else { way };
        if face.tris.iter().any(|t| hit(p, dir, t).is_some_and(|s| s > 1e-3 && s < (rd.r - r).abs() + 0.5 + 0.02 * rd.r)) {
            best = Some(rd.r);
        }
    }
    best
}

fn contacts(o: &Overlap, p: V3, by_id: &ById, way: V3, most: f64, bent: &mut bool) -> Vec<Contact> {
    let mut out = Vec::new();
    if let Some(sheet) = &o.sheet {
        let (Some(b0), Some(b1)) = (by_id.get(&o.bodies[0]), by_id.get(&o.bodies[1])) else { return out };
        match weld_sheets::sheet_contact(sheet, &o.bodies, p, way, most, by_id) {
            Some(weld_sheets::SheetContact::Bent) => *bent = true,
            Some(weld_sheets::SheetContact::Hit(c)) => out.push(Contact {
                at: c.at,
                n: c.n,
                far: c.far,
                gap: c.gap,
                ta: c.ta,
                tb: c.tb,
                ends: Some((
                    End { body: b0.clone(), face: Some(c.a.clone()), depth: 0.0 },
                    End { body: b1.clone(), face: Some(c.b.clone()), depth: 0.0 },
                )),
            }),
            None => {}
        }
        return out;
    }
    for j in &o.joints {
        let Some(s) = j.stretches.first() else { break };
        if j.round {
            let Some(f) = &s.round else { break };
            let (Some(inner), Some(outer)) = (by_id.get(&f.inner), by_id.get(&f.outer)) else { break };
            let (u, th) = unroll(f, p);
            if u < f.u0 - TOL || u > f.u1 + TOL || (!f.full && wrap(th - f.th0) > f.span + 1e-6 && wrap(th - f.th0) < TURN - 1e-6) {
                continue;
            }
            let mut ri = sheet_radius(inner, f, f.r_in, u, th, true);
            let ro = sheet_radius(outer, f, f.r_out, u, th, false);
            let at = at_radius(f, u, th, f.r_in);
            let n = norm(sub(at_radius(f, u, th, f.r_out + 1.0), at));
            if ri.is_none() {
                if let Some(deep) = depth_at(inner, at, mul(n, -1.0)) {
                    if deep > 1.5 * f.r_in {
                        ri = Some(0.0);
                    }
                }
            }
            let (Some(ri), Some(ro)) = (ri, ro) else { continue };
            let w = sub(p, f.o);
            let far = (len(sub(w, mul(f.d, dot(w, f.d)))) - f.rc).abs();
            let (in_name, out_name) = if f.inner == j.bodies[0] { (&j.faces[0], &j.faces[1]) } else { (&j.faces[1], &j.faces[0]) };
            out.push(Contact {
                at,
                n,
                far,
                gap: f.r_out - f.r_in,
                ta: f.r_in - ri,
                tb: ro - f.r_out,
                ends: Some((
                    End { body: inner.clone(), face: find_face(inner, in_name), depth: 0.0 },
                    End { body: outer.clone(), face: find_face(outer, out_name), depth: 0.0 },
                )),
            });
        } else {
            let (Some(sfa), Some(sfb)) = (&s.fa, &s.fb) else { break };
            let pa = onto(sfa, p);
            let pb = onto(sfb, p);
            if !over(sfa, pa) || !over(sfb, pb) {
                continue;
            }
            let (Some(b0), Some(b1)) = (by_id.get(&j.bodies[0]), by_id.get(&j.bodies[1])) else { break };
            let (Some(ta), Some(tb)) = (depth_at(b0, pa, mul(s.n, -1.0)), depth_at(b1, pb, s.n)) else { continue };
            out.push(Contact { at: pa, n: s.n, far: dot(s.n, sub(p, pa)).abs(), gap: dot(sub(pb, pa), s.n), ta, tb, ends: None });
        }
        break;
    }
    out
}

#[derive(Clone, Debug)]
pub struct WeldEnds {
    pub lo: End,
    pub hi: End,
}

#[derive(Clone, Debug)]
pub struct ProjWeld {
    pub o: V3,
    pub x: V3,
    pub n: V3,
    pub h: f64,
    pub at: V3,
    pub key: String,
    pub gap: f64,
    pub ends: Option<WeldEnds>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjOut {
    pub welds: Vec<ProjWeld>,
    pub off: f64,
    pub bent: f64,
    pub crowded: f64,
    pub blocked: f64,
    pub deep: bool,
    pub capped: bool,
}

/// A flat face square to the weld's axis: the end on it is flat, and the plain prism is exact.
pub fn flat_on(f: &Face, n: V3) -> bool {
    f.flat && dot(f.n, n).abs() > 1.0 - 1e-9
}

/// One projection weld under each point, on the overlap the point is over (see the JS).
pub fn place_projections(
    points: &[V3],
    list: &[Overlap],
    by_id: &ById,
    size: &ProjSize,
    frame: &Frame,
    most_gap: f64,
    covers: &[Rc<Body>],
    placed: &mut Vec<ProjWeld>,
    most: usize,
) -> ProjOut {
    let mut out = ProjOut::default();
    let span = proj_span(size);
    let part = size.into / 100.0;
    for p in points {
        let mut was_bent = false;
        let mut best: Option<Contact> = None;
        let (mut ba, mut bb): (Option<Rc<Body>>, Option<Rc<Body>>) = (None, None);
        let mut key = String::new();
        for o in list {
            for c in contacts(o, *p, by_id, frame.n, most_gap, &mut was_bent) {
                if best.as_ref().map_or(true, |b| c.far < b.far - TOL) {
                    best = Some(c);
                    ba = by_id.get(&o.bodies[0]).cloned();
                    bb = by_id.get(&o.bodies[1]).cloned();
                    key = o.key.clone();
                }
            }
        }
        let Some(best) = best else {
            if was_bent {
                out.bent += 1.0;
            } else {
                out.off += 1.0;
            }
            continue;
        };
        let (at, n, gap) = (best.at, best.n, best.gap);
        if placed.iter().any(|w| len(sub(w.at, at)) < span - TOL) {
            out.crowded += 1.0;
            continue;
        }
        let (mut ta, mut tb) = (best.ta, best.tb);
        if ta > WELD_SPOT_MAX_DEPTH || tb > WELD_SPOT_MAX_DEPTH {
            out.deep = true;
            ta = jsmin(ta, WELD_SPOT_MAX_DEPTH);
            tb = jsmin(tb, WELD_SPOT_MAX_DEPTH);
        }
        let x = proj_axis(n, frame, if size.shape == "oval" { size.turn } else { 0.0 });
        let y = cross(n, x);
        let lo = -ta * part;
        let h = gap + tb * part - lo;
        let o = add(at, mul(n, lo));
        let probes: Vec<V3> = proj_probes(size).iter().map(|[a, b]| add(add(o, mul(x, *a)), mul(y, *b))).collect();
        let blocked = covers.iter().any(|body| {
            let is_a = ba.as_ref().is_some_and(|a| Rc::ptr_eq(a, body));
            let is_b = bb.as_ref().is_some_and(|b| Rc::ptr_eq(b, body));
            !is_a && !is_b && probes.iter().any(|q| !within(body, sub(*q, mul(n, 0.05)), n, 0.0, h + 0.1).is_empty())
        });
        if blocked {
            out.blocked += 1.0;
            continue;
        }
        if out.welds.len() >= most {
            out.capped = true;
            return out;
        }
        let mut weld = ProjWeld { o, x, n, h, at, key: key.clone(), gap: 0.0, ends: None };
        if let Some((lo_e, hi_e)) = &best.ends {
            if let (Some(lf), Some(hf)) = (&lo_e.face, &hi_e.face) {
                if !(flat_on(lf, n) && flat_on(hf, n)) {
                    weld.gap = gap;
                    weld.ends = Some(WeldEnds {
                        lo: End { body: lo_e.body.clone(), face: lo_e.face.clone(), depth: ta * part },
                        hi: End { body: hi_e.body.clone(), face: hi_e.face.clone(), depth: tb * part },
                    });
                }
            }
        }
        out.welds.push(weld.clone());
        placed.push(weld);
    }
    out
}

/// The exact solid of one projection weld: a round pin, a ring, or a slot with round ends. (Ends that follow the sheets are
/// [`weld_sheets::shaped_topo`]; this is the plain prism, or `None` when the ends are shaped: ask `shaped_topo` first.)
pub fn projection_topo(w_o: V3, w_x: V3, w_n: V3, w_h: f64, size: &ProjSize) -> PrismSpec {
    let frame = Frame { o: w_o, x: w_x, y: cross(w_n, w_x), n: w_n };
    let circle = |r: f64, id: &str| Seg::Circle { c: [0.0, 0.0], r, id: Tag::Str(id.to_string()) };
    let mut holes = Vec::new();
    let outer;
    if size.shape == "oval" && size.length - size.width > 1e-6 {
        let h = (size.length - size.width) / 2.0;
        let r = size.width / 2.0;
        let ln = |a: [f64; 2], b: [f64; 2], i: &str| Seg::Line { a, b, i: Tag::Str(i.to_string()) };
        outer = plain_loop(vec![
            ln([-h, -r], [h, -r], "side0"),
            Seg::Arc { a: [h, -r], b: [h, r], c: [h, 0.0], r, mid: [h + r, 0.0], i: Tag::Str("side1".into()) },
            ln([h, r], [-h, r], "side2"),
            Seg::Arc { a: [-h, r], b: [-h, -r], c: [-h, 0.0], r, mid: [-h - r, 0.0], i: Tag::Str("side3".into()) },
        ]);
    } else {
        outer = Loop {
            segs: vec![circle((if size.shape == "oval" { size.width } else { size.diameter }) / 2.0, "side")],
            circle_ccw: Some(true),
        };
        if size.shape == "ring" {
            holes = vec![Loop { segs: vec![circle(size.diameter / 2.0 - size.ring_width, "hole")], circle_ccw: Some(false) }];
        }
    }
    PrismSpec { outer, holes, frame, z0: 0.0, z1: w_h }
}

// ---------------------------------------------------------------- seam welds

/// How far across a strip is looked at: from one side to the other, about every millimeter.
pub fn seam_offsets(width: f64) -> Vec<f64> {
    let n = jsmin(WELD_SEAM_MAX_LINES as f64, jsmax(5.0, (width).ceil() + 1.0));
    let h = width / 2.0 - EPS;
    (0..(n.max(0.0) as usize)).map(|k| -h + 2.0 * h * k as f64 / (n - 1.0)).collect()
}

#[derive(Clone, Debug)]
pub struct SeamRun {
    pub s: Option<Stretch>,
    pub from: f64,
    pub to: f64,
    pub ta: f64,
    pub tb: f64,
    pub gap: f64,
    pub round: Option<RingRun>,
}

#[derive(Clone, Debug)]
pub struct RingRun {
    pub f: RoundLap,
    pub ua: f64,
    pub ub: f64,
    pub th0: f64,
    pub span: f64,
}

#[derive(Clone, Debug)]
pub enum SeamPlaced {
    Line { c: V3, e: V3, n: V3, lo: f64, hi: f64 },
    Ring { ring: bool, o: V3, d: V3, rc: f64, center: f64, start: f64, lo: f64, hi: f64 },
}

#[derive(Clone, Debug, Default)]
pub struct SeamOut {
    pub runs: Vec<SeamRun>,
    pub off: f64,
    pub blocked: f64,
    pub crowded: f64,
    pub deep: bool,
    pub capped: bool,
}

/// The runs of a seam weld along one lap joint J (from findJoints with `laps`).
pub fn seam_spans(
    j: &Joint,
    by_id: &ById,
    width: f64,
    inset: f64,
    covers: &[Rc<Body>],
    placed: &mut Vec<SeamPlaced>,
    most: usize,
) -> SeamOut {
    let mut out = SeamOut::default();
    if j.round {
        return round_seam_spans(j, by_id, width, inset, covers, placed, most, out);
    }
    let (Some(a), Some(b)) = (by_id.get(&j.bodies[0]), by_id.get(&j.bodies[1])) else { return out };
    for s in &j.stretches {
        let (Some(sfa), Some(sfb)) = (&s.fa, &s.fb) else { continue };
        let across = |k: f64| add(s.q, mul(s.inward, inset + k));
        let mut i: Vec<Iv> = vec![[s.t0, s.t1]];
        for k in seam_offsets(width) {
            if i.is_empty() {
                break;
            }
            i = intersect(&i, &cover(sfa, onto(sfa, across(k)), s.e));
            if !i.is_empty() {
                i = intersect(&i, &cover(sfb, onto(sfb, across(k)), s.e));
            }
        }
        if i.is_empty() {
            out.off += 1.0;
            continue;
        }
        let c0 = across(0.0);
        let mut free = i;
        for x in placed.iter() {
            let SeamPlaced::Line { c, e, n, lo, hi } = x else { continue };
            if len(cross(*e, s.e)) > 1e-6 || dot(*n, s.n) < 0.99 {
                continue;
            }
            let d = sub(*c, c0);
            let off = sub(d, mul(s.e, dot(d, s.e)));
            if len(off) < width - TOL {
                free = minus(&free, &[[lo + dot(d, s.e), hi + dot(d, s.e)]]);
            }
        }
        if free.is_empty() {
            out.crowded += 1.0;
            continue;
        }
        for [lo_a, hi_b] in free {
            let (fa_, fb_) = (lo_a, hi_b);
            let p = add(s.q, mul(s.e, (fa_ + fb_) / 2.0));
            let mid = add(p, mul(s.inward, inset));
            let pa = onto(sfa, mid);
            let pb = onto(sfb, mid);
            let (Some(mut ta), Some(mut tb)) = (depth_at(a, pa, mul(s.n, -1.0)), depth_at(b, pb, s.n)) else {
                out.off += 1.0;
                continue;
            };
            if ta > WELD_SPOT_MAX_DEPTH || tb > WELD_SPOT_MAX_DEPTH {
                out.deep = true;
                ta = jsmin(ta, WELD_SPOT_MAX_DEPTH);
                tb = jsmin(tb, WELD_SPOT_MAX_DEPTH);
            }
            let gap = dot(sub(pb, pa), s.n);
            let mut clear: Vec<Iv> = vec![[fa_, fb_]];
            for x in covers {
                if Rc::ptr_eq(x, a) || Rc::ptr_eq(x, b) {
                    continue;
                }
                for h in [-ta - 0.05, gap / 2.0, gap + tb + 0.05] {
                    for k in seam_offsets(width) {
                        if clear.is_empty() {
                            break;
                        }
                        clear = minus(&clear, &within(x, add(onto(sfa, across(k)), mul(s.n, h)), s.e, fa_ - 1.0, fb_ + 1.0));
                    }
                }
            }
            let single_full = clear.len() == 1 && clear.first().is_some_and(|c| !(c[0] > fa_ + SHORT || c[1] < fb_ - SHORT));
            if !single_full {
                out.blocked += 1.0;
            }
            for [x, y] in clear {
                if out.runs.len() >= most {
                    out.capped = true;
                    return out;
                }
                out.runs.push(SeamRun { s: Some(s.clone()), from: x - s.t0, to: y - s.t0, ta, tb, gap, round: None });
                placed.push(SeamPlaced::Line { c: c0, e: s.e, n: s.n, lo: x, hi: y });
            }
        }
    }
    out
}

/// Parts of [a, b] where no point(t) is in any of the bodies; `step`: the widest gap between the points looked at.
pub fn clear_parts(a: f64, b: f64, step: f64, bodies: &[&Rc<Body>], points: &dyn Fn(f64) -> Vec<V3>) -> Vec<Iv> {
    let busy = |t: f64| {
        points(t).iter().any(|p| {
            bodies.iter().any(|x| {
                let [mn, mx] = x.bx;
                (0..3).all(|k| p[k] >= mn[k] && p[k] <= mx[k]) && inside(x, *p)
            })
        })
    };
    if bodies.is_empty() {
        return vec![[a, b]];
    }
    let n = jsmax(2.0, ((b - a) / step).ceil()) as usize;
    let edge = |mut lo: f64, mut hi: f64, was: bool| {
        for _ in 0..24 {
            let m = (lo + hi) / 2.0;
            if busy(m) == was {
                lo = m;
            } else {
                hi = m;
            }
        }
        (lo + hi) / 2.0
    };
    let mut out: Vec<Iv> = Vec::new();
    let mut prev = busy(a);
    let mut from: Option<f64> = if prev { None } else { Some(a) };
    let mut at = a;
    for i in 1..=n {
        let t = a + (b - a) * i as f64 / n as f64;
        let now = busy(t);
        if now != prev {
            let x = edge(at, t, prev);
            if now {
                out.push([from.unwrap_or(f64::NAN), x]);
            } else {
                from = Some(x);
            }
            prev = now;
        }
        at = t;
    }
    if !prev {
        out.push([from.unwrap_or(f64::NAN), b]);
    }
    out.into_iter().filter(|x| x[1] > x[0]).collect()
}

fn round_seam_spans(
    j: &Joint,
    by_id: &ById,
    width: f64,
    inset: f64,
    covers: &[Rc<Body>],
    placed: &mut Vec<SeamPlaced>,
    most: usize,
    mut out: SeamOut,
) -> SeamOut {
    let Some(s) = j.stretches.first() else { return out };
    let Some(f) = &s.round else { return out };
    let (Some(inner), Some(outer)) = (by_id.get(&f.inner), by_id.get(&f.outer)) else { return out };
    let ring = f.edge == "u0" || f.edge == "u1";
    let room = if ring {
        f.u1 - f.u0
    } else if f.full {
        0.0
    } else {
        f.span * f.rc
    };
    if inset - width / 2.0 < -TOL || inset + width / 2.0 > room + TOL {
        out.off += 1.0;
        return out;
    }
    let sign = if f.edge == "u0" || f.edge == "a0" { 1.0 } else { -1.0 };
    let center = if ring {
        (if sign > 0.0 { f.u0 } else { f.u1 }) + sign * inset
    } else {
        wrap((if sign > 0.0 { f.th0 } else { f.th0 + f.span }) + sign * inset / f.rc)
    };
    let scale = if ring { f.rc } else { 1.0 };
    let start = if ring { f.th0 } else { f.u0 };
    let whole = if ring { f.span } else { f.u1 - f.u0 };
    let mut free: Vec<Iv> = vec![[0.0, whole]];
    for x in placed.iter() {
        let SeamPlaced::Ring { ring: xr, o, d, rc, center: xc, start: xs, lo, hi } = x else { continue };
        if *xr != ring || len(sub(*o, f.o)) > TOL || len(cross(*d, f.d)) > 1e-6 || (rc - f.rc).abs() > TOL {
            continue;
        }
        let apart = if ring { (xc - center).abs() } else { f.rc * jsmin(wrap(xc - center), wrap(center - xc)) };
        if apart >= width - TOL {
            continue;
        }
        let shift = if ring { wrap(xs - start) } else { xs - start };
        let mut cut = vec![[shift + lo, shift + hi]];
        if ring {
            cut.push([shift - TURN + lo, shift - TURN + hi]);
        }
        free = minus(&free, &cut);
    }
    if free.is_empty() {
        out.crowded += 1.0;
        return out;
    }
    for [a, b] in free {
        let mid = (a + b) / 2.0;
        let um = if ring { center } else { start + mid };
        let thm = if ring { start + mid } else { center };
        let mut ri = sheet_radius(inner, f, f.r_in, um, thm, true);
        let ro = sheet_radius(outer, f, f.r_out, um, thm, false);
        if ri.is_none() {
            let p = at_radius(f, um, thm, f.r_in);
            let deep = depth_at(inner, p, mul(sub(at_radius(f, um, thm, 0.0), p), 1.0 / f.r_in));
            if let Some(dp) = deep {
                if dp > 1.5 * f.r_in {
                    ri = Some(0.0);
                }
            }
        }
        let (Some(ri), Some(ro)) = (ri, ro) else {
            out.off += 1.0;
            continue;
        };
        let mut ta = f.r_in - ri;
        let mut tb = ro - f.r_out;
        if ta > WELD_SPOT_MAX_DEPTH || tb > WELD_SPOT_MAX_DEPTH {
            out.deep = true;
            ta = jsmin(ta, WELD_SPOT_MAX_DEPTH);
            tb = jsmin(tb, WELD_SPOT_MAX_DEPTH);
        }
        let radii: Vec<f64> = [f.r_in - ta - 0.05, f.rc, f.r_out + tb + 0.05].into_iter().filter(|r| *r > 0.0).collect();
        let offs = seam_offsets(width);
        let points = |t: f64| -> Vec<V3> {
            offs.iter()
                .flat_map(|k| {
                    radii.iter().map(move |r| {
                        if ring { at_radius(f, center + k, start + t, *r) } else { at_radius(f, start + t, center + k / f.rc, *r) }
                    })
                })
                .collect()
        };
        let others: Vec<&Rc<Body>> = covers.iter().filter(|x| !Rc::ptr_eq(x, inner) && !Rc::ptr_eq(x, outer)).collect();
        let step = if ring { jsmin(std::f64::consts::PI / 180.0, 1.0 / f.rc) } else { 1.0 };
        let clear = clear_parts(a, b, step, &others, &points);
        let whole_run = clear.len() == 1 && clear.first().is_some_and(|c| !((c[0] - a) * scale > SHORT || (b - c[1]) * scale > SHORT));
        if !whole_run {
            out.blocked += 1.0;
        }
        for [lo, hi] in clear {
            if (hi - lo) * scale <= SHORT {
                continue;
            }
            if out.runs.len() >= most {
                out.capped = true;
                return out;
            }
            let run = if ring {
                RingRun { f: f.clone(), ua: center - width / 2.0, ub: center + width / 2.0, th0: start + lo, span: hi - lo }
            } else {
                RingRun { f: f.clone(), ua: start + lo, ub: start + hi, th0: center - width / 2.0 / f.rc, span: width / f.rc }
            };
            out.runs.push(SeamRun { s: None, from: lo * scale, to: hi * scale, ta, tb, gap: s.gap, round: Some(run) });
            placed.push(SeamPlaced::Ring { ring, o: f.o, d: f.d, rc: f.rc, center, start, lo, hi });
        }
    }
    out
}

/// A piece of a ring as an exact solid: between two radii, `span` round the axis from th0, ua to ub along it.
pub fn ring_topo(f: &RoundLap, ua: f64, ub: f64, th0: f64, span: f64, lo: f64, hi: f64) -> PrismSpec {
    let frame = Frame { o: add(f.o, mul(f.d, ua)), x: f.x, y: f.y, n: f.d };
    if span >= TURN - 1e-9 {
        let circle = |r: f64, id: f64| Seg::Circle { c: [0.0, 0.0], r, id: Tag::Num(id) };
        let holes = if lo > TOL { vec![Loop { segs: vec![circle(lo, 1.0)], circle_ccw: Some(false) }] } else { Vec::new() };
        return PrismSpec { outer: Loop { segs: vec![circle(hi, 0.0)], circle_ccw: Some(true) }, holes, frame, z0: 0.0, z1: ub - ua };
    }
    let pt = |r: f64, th: f64| [r * js::cos(th), r * js::sin(th)];
    let th1 = th0 + span;
    let c = [0.0, 0.0];
    let k = (span / (std::f64::consts::PI / 2.0) - 1e-9).ceil() as usize;
    let at = |i: usize| th0 + span * i as f64 / k as f64;
    let arcs = |r: f64, back: bool, tag: &str| -> Vec<Seg> {
        (0..k)
            .map(|j| {
                let i = if back { k - 1 - j } else { j };
                let from = at(if back { i + 1 } else { i });
                let to = at(if back { i } else { i + 1 });
                Seg::Arc { a: pt(r, from), b: pt(r, to), c, r, mid: pt(r, (from + to) / 2.0), i: Tag::Str(format!("{tag}{i}")) }
            })
            .collect()
    };
    let mut segs = arcs(hi, false, "o");
    if lo > TOL {
        segs.push(line(pt(hi, th1), pt(lo, th1), 1.0));
        segs.extend(arcs(lo, true, "n"));
        segs.push(line(pt(lo, th0), pt(hi, th0), 3.0));
    } else {
        segs.push(line(pt(hi, th1), c, 1.0));
        segs.push(line(c, pt(hi, th0), 3.0));
    }
    PrismSpec { outer: plain_loop(segs), holes: Vec::new(), frame, z0: 0.0, z1: ub - ua }
}

#[derive(Clone, Copy, Debug)]
pub struct SeamShow<'a> {
    pub width: f64,
    pub inset: f64,
    pub show: &'a str,
    pub into: f64,
}

/// The exact solid of one seam run: a box along the edge, `width` across.
pub fn seam_topo(run: &SeamRun, sh: &SeamShow) -> Option<PrismSpec> {
    let part = if sh.show == "through" { 1.0 } else { sh.into / 100.0 };
    if let Some(r) = &run.round {
        return Some(ring_topo(&r.f, r.ua, r.ub, r.th0, r.span, r.f.r_in - run.ta * part, r.f.r_out + run.tb * part));
    }
    let s = run.s.as_ref()?;
    let lo = -run.ta * part;
    let hi = run.gap + run.tb * part;
    let x = s.inward;
    let y = s.n;
    let mut n = cross(x, y);
    let mut o = add(s.q, mul(s.e, s.t0 + run.from));
    if dot(n, s.e) < 0.0 {
        o = add(s.q, mul(s.e, s.t0 + run.to));
    }
    n = norm(n);
    let p = [
        [sh.inset - sh.width / 2.0, lo],
        [sh.inset + sh.width / 2.0, lo],
        [sh.inset + sh.width / 2.0, hi],
        [sh.inset - sh.width / 2.0, hi],
    ];
    let segs = p.iter().enumerate().map(|(i, pt)| line(*pt, p[(i + 1) % 4], i as f64)).collect();
    Some(PrismSpec { outer: plain_loop(segs), holes: Vec::new(), frame: Frame { o, x, y, n }, z0: 0.0, z1: run.to - run.from })
}

// ---------------------------------------------------------------- plug and slot welds, studs

/// Two unit vectors in the plane whose normal is n.
pub fn plane_axes(n: V3) -> (V3, V3) {
    let x = norm(cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    (x, cross(n, x))
}

/// The closed loops of a flat face's edges (indices into `curves`).
pub fn loops_of(curves: &[Curve]) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut left: Vec<bool> = vec![true; curves.len()];
    let same = |p: V3, q: V3| len(sub(p, q)) <= 1e-4;
    for first in 0..curves.len() {
        if !left.get(first).copied().unwrap_or(false) {
            continue;
        }
        left[first] = false;
        let mut lp = vec![first];
        let Some(fc) = curves.get(first) else { continue };
        let mut end = fc.b;
        while !same(end, fc.a) {
            let next = (0..curves.len()).find(|&i| left[i] && curves.get(i).is_some_and(|c| same(c.a, end) || same(c.b, end)));
            let Some(nx) = next else { break };
            left[nx] = false;
            lp.push(nx);
            if let Some(c) = curves.get(nx) {
                end = if same(c.a, end) { c.b } else { c.a };
            }
        }
        if same(end, fc.a) {
            out.push(lp);
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub slot: bool,
    pub c: V3,
    pub x: Option<V3>,
    pub diameter: f64,
    pub length: f64,
    pub width: f64,
}

/// A loop that is a full circle or a slot (two half circles joined by two straight lines) → its shape.
pub fn shape_of(lp: &[&Curve]) -> Option<Shape> {
    let arcs: Vec<&&Curve> = lp.iter().filter(|c| c.arc).collect();
    let lines: Vec<&&Curve> = lp.iter().filter(|c| !c.arc).collect();
    if arcs.is_empty() {
        return None;
    }
    struct Cen {
        c: V3,
        r: f64,
        sweep: f64,
    }
    let mut centers: Vec<Cen> = Vec::new();
    for a in &arcs {
        let idx = match centers.iter().position(|x| len(sub(x.c, a.c)) <= 1e-3) {
            Some(i) => i,
            None => {
                centers.push(Cen { c: a.c, r: a.r, sweep: 0.0 });
                centers.len() - 1
            }
        };
        let Some(c) = centers.get_mut(idx) else { continue };
        if (c.r - a.r).abs() > 1e-3 {
            return None;
        }
        c.sweep += a.sweep;
    }
    if centers.len() == 1 {
        let c = centers.first()?;
        if !lines.is_empty() || (c.sweep - 2.0 * std::f64::consts::PI).abs() > 1e-2 {
            return None;
        }
        return Some(Shape { slot: false, c: c.c, x: None, diameter: 2.0 * c.r, length: 0.0, width: 0.0 });
    }
    if centers.len() != 2 || lines.len() < 2 {
        return None;
    }
    let (a, b) = (centers.first()?, centers.get(1)?);
    let span = len(sub(b.c, a.c));
    let r = a.r;
    if (b.r - r).abs() > 1e-3
        || (a.sweep - std::f64::consts::PI).abs() > 1e-2
        || (b.sweep - std::f64::consts::PI).abs() > 1e-2
        || !(span > 1e-3)
    {
        return None;
    }
    let x = mul(sub(b.c, a.c), 1.0 / span);
    let mut total = 0.0;
    for l in &lines {
        let d = sub(l.b, l.a);
        if len(cross(d, x)) > 1e-5 * len(d) {
            return None;
        }
        for p in [l.a, l.b] {
            let w = sub(p, a.c);
            if (len(sub(w, mul(x, dot(w, x)))) - r).abs() > 1e-3 {
                return None;
            }
        }
        total += len(d);
    }
    if (total - 2.0 * span).abs() > 1e-2 {
        return None;
    }
    Some(Shape { slot: true, c: mul(add(a.c, b.c), 0.5), x: Some(x), diameter: 0.0, length: span + 2.0 * r, width: 2.0 * r })
}

/// Points just inside the outline of an opening, and its middle.
pub fn opening_probes(o: &Shape, n: V3) -> Vec<V3> {
    let (ax, ay) = match o.x {
        Some(x) => (x, cross(n, x)),
        None => plane_axes(n),
    };
    let r = (if o.slot { o.width } else { o.diameter }) / 2.0 * 0.98;
    let half = if o.slot { (o.length - o.width) / 2.0 } else { 0.0 };
    let mut out = vec![o.c];
    for k in 0..16 {
        let a = (k as f64 + 0.5) * std::f64::consts::PI / 8.0;
        let (c, s) = (js::cos(a), js::sin(a));
        out.push(add(o.c, add(mul(ax, r * c + if c > 0.0 { half } else { -half }), mul(ay, r * s))));
    }
    out
}

#[derive(Clone, Debug)]
pub struct Opening {
    pub key: String,
    pub slot: bool,
    pub bodies: [String; 2],
    pub c: V3,
    pub x: Option<V3>,
    pub length: f64,
    pub width: f64,
    pub diameter: f64,
    pub up: V3,
    pub full: f64,
    pub gap: f64,
    pub blocked: bool,
}

/// The openings a plug or slot weld fills (see the JS). → (list, capped).
pub fn find_openings(bodies: &[Rc<Body>], gap: f64, covers: &[Rc<Body>], most: usize) -> (Vec<Opening>, bool) {
    let mut list: Vec<Opening> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut capped = false;
    for (i, bi) in bodies.iter().enumerate() {
        for (j, bj) in bodies.iter().enumerate() {
            if i == j {
                continue;
            }
            for fa in &bi.faces {
                if !fa.flat || fa.tris.is_empty() || fa.curves.is_empty() {
                    continue;
                }
                let mut inner: Option<Vec<Shape>> = None;
                for fb in &bj.faces {
                    if !fb.flat || fb.tris.is_empty() || dot(fa.n, fb.n) > -1.0 + 1e-9 {
                        continue;
                    }
                    let d = dot(fa.n, sub(fb.o, fa.o));
                    if d < -0.01 || d > gap + TOL {
                        continue;
                    }
                    if inner.is_none() {
                        let (ax, ay) = plane_axes(fa.n);
                        let area = |lp: &[usize]| {
                            let p: Vec<V3> = lp
                                .iter()
                                .filter_map(|ci| fa.curves.get(*ci))
                                .flat_map(|c| {
                                    if c.arc {
                                        vec![add(c.c, mul(ax, c.r)), sub(c.c, mul(ax, c.r)), add(c.c, mul(ay, c.r)), sub(c.c, mul(ay, c.r))]
                                    } else {
                                        vec![c.a, c.b]
                                    }
                                })
                                .collect();
                            let u: Vec<f64> = p.iter().map(|q| dot(*q, ax)).collect();
                            let v: Vec<f64> = p.iter().map(|q| dot(*q, ay)).collect();
                            let ext = |w: &[f64]| {
                                w.iter().copied().fold(f64::NEG_INFINITY, f64::max) - w.iter().copied().fold(f64::INFINITY, f64::min)
                            };
                            ext(&u) * ext(&v)
                        };
                        let loops = loops_of(&fa.curves);
                        let mut outer: Option<usize> = None;
                        for (li, l) in loops.iter().enumerate() {
                            if outer.map_or(true, |o| area(l) > area(&loops[o])) {
                                outer = Some(li);
                            }
                        }
                        let shapes: Vec<Shape> = loops
                            .iter()
                            .enumerate()
                            .filter(|(li, _)| Some(*li) != outer)
                            .filter_map(|(_, l)| {
                                let cs: Vec<&Curve> = l.iter().filter_map(|ci| fa.curves.get(*ci)).collect();
                                shape_of(&cs)
                            })
                            .collect();
                        inner = Some(shapes);
                    }
                    let Some(shapes) = &inner else { continue };
                    for o in shapes {
                        let up = mul(fa.n, -1.0);
                        let down = |p: V3| sub(p, mul(fb.n, dot(fb.n, sub(p, fb.o))));
                        let probes = opening_probes(o, fa.n);
                        if !probes.iter().all(|p| over(fb, down(*p))) {
                            continue;
                        }
                        let (ax, ay) = match o.x {
                            Some(x) => (x, cross(fa.n, x)),
                            None => plane_axes(fa.n),
                        };
                        let half = (if o.slot { o.width } else { o.diameter }) / 2.0 + 0.05;
                        let t =
                            depth_at(bi, add(o.c, mul(ay, half)), up).or_else(|| depth_at(bi, sub(o.c, mul(ay, half)), up)).or_else(|| {
                                depth_at(bi, add(o.c, mul(ax, (if o.slot { o.length / 2.0 } else { o.diameter / 2.0 }) + 0.05)), up)
                            });
                        let Some(t) = t else { continue };
                        let c = down(o.c);
                        let kind = if o.slot { "slot" } else { "plug" };
                        let key = format!(
                            "{}|{}",
                            joint_key(kind, &bi.id, &fa.name, &bj.id, &fb.name),
                            c.iter().map(|v| js::num_str(rounded(*v, 10.0))).collect::<Vec<_>>().join(",")
                        );
                        if keys.contains(&key) {
                            continue;
                        }
                        keys.push(key.clone());
                        if list.len() >= most {
                            capped = true;
                            continue;
                        }
                        let full = jsmax(0.0, d) + t;
                        let blocked = covers.iter().any(|b| {
                            !Rc::ptr_eq(b, bi)
                                && !Rc::ptr_eq(b, bj)
                                && probes.iter().any(|p| !within(b, add(down(*p), mul(up, 0.02)), up, 0.0, full - 0.04).is_empty())
                        });
                        list.push(Opening {
                            key,
                            slot: o.slot,
                            bodies: [bi.id.clone(), bj.id.clone()],
                            c,
                            x: o.x,
                            length: o.length,
                            width: o.width,
                            diameter: o.diameter,
                            up,
                            full,
                            gap: jsmax(0.0, d),
                            blocked,
                        });
                    }
                }
            }
        }
    }
    (list, capped)
}

/// The exact solid of one plug or slot weld: the opening's outline from the lower sheet up by `depth` mm (0: all of it).
pub fn opening_topo(o: &Opening, depth: f64) -> PrismSpec {
    let h = if depth > 0.0 { jsmin(depth, o.full) } else { o.full };
    let x = o.x.unwrap_or_else(|| plane_axes(o.up).0);
    let size = if o.slot {
        ProjSize { shape: "oval", diameter: 0.0, ring_width: 0.0, length: o.length, width: o.width, turn: 0.0, into: 0.0 }
    } else {
        ProjSize { shape: "round", diameter: o.diameter, ring_width: 0.0, length: 0.0, width: 0.0, turn: 0.0, into: 0.0 }
    };
    projection_topo(o.c, x, o.up, h, &size)
}

#[derive(Clone, Debug)]
pub struct StudAt {
    pub id: String,
    pub p: V3,
    pub n: V3,
    pub body: String,
}

#[derive(Clone, Debug, Default)]
pub struct StudOut {
    pub at: Vec<StudAt>,
    pub off: f64,
    pub blocked: f64,
}

/// Where studs stand: each of the points that lies on a flat face of a body and is not under another body.
pub fn stud_places(bodies: &[Rc<Body>], points: &[(String, V3)], diameter: f64, length: f64) -> StudOut {
    let mut out = StudOut::default();
    for (id, p) in points {
        struct Found {
            n: V3,
            body: String,
            covered: bool,
        }
        let mut found: Option<Found> = None;
        for body in bodies {
            for f in &body.faces {
                if !f.flat || f.tris.is_empty() || dot(f.n, sub(*p, f.o)).abs() > 0.01 || !over(f, *p) {
                    continue;
                }
                let covered = bodies.iter().any(|b| !Rc::ptr_eq(b, body) && inside(b, add(*p, mul(f.n, 0.02))));
                if found.as_ref().map_or(true, |fd| fd.covered && !covered) {
                    found = Some(Found { n: f.n, body: body.id.clone(), covered });
                }
            }
        }
        let Some(found) = found else {
            out.off += 1.0;
            continue;
        };
        let (x, y) = plane_axes(found.n);
        let r = diameter * 0.45;
        let probes: Vec<V3> =
            [[0.0, 0.0], [r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]].iter().map(|[a, b]| add(*p, add(mul(x, *a), mul(y, *b)))).collect();
        if found.covered
            || bodies.iter().any(|b| {
                b.id != found.body && probes.iter().any(|q| !within(b, add(*q, mul(found.n, 0.02)), found.n, 0.0, length - 0.02).is_empty())
            })
        {
            out.blocked += 1.0;
            continue;
        }
        out.at.push(StudAt { id: id.clone(), p: *p, n: found.n, body: found.body });
    }
    out
}

/// The exact solid of one stud: a round body standing on the face at the point.
pub fn stud_topo(s: &StudAt, diameter: f64, length: f64) -> PrismSpec {
    let size = ProjSize { shape: "round", diameter, ring_width: 0.0, length: 0.0, width: 0.0, turn: 0.0, into: 0.0 };
    projection_topo(s.p, plane_axes(s.n).0, s.n, length, &size)
}

// ---------------------------------------------------------------- beads along picked edges

#[derive(Clone, Debug)]
pub struct Picked {
    pub kind: Kind,
    pub stretches: Vec<Stretch>,
    pub bodies: [String; 2],
}

/// The stretches of a bead along the picked straight line p0-p1 (see the JS).
pub fn picked_stretches(bodies: &[Rc<Body>], p0: V3, p1: V3, gap: f64, leg: f64) -> Option<Picked> {
    let l = len(sub(p1, p0));
    if !(l > SHORT) {
        return None;
    }
    let d = mul(sub(p1, p0), 1.0 / l);
    let e = forward(d);
    let q0 = if dot(d, e) > 0.0 { p0 } else { p1 };
    let holds = |f: &Face| f.flat && !f.tris.is_empty() && dot(f.n, e).abs() < 1e-4 && dot(f.n, sub(q0, f.o)).abs() <= gap + TOL;
    let mut faces: Vec<(&Rc<Face>, &Rc<Body>)> = Vec::new();
    for body in bodies {
        for f in &body.faces {
            if holds(f) {
                faces.push((f, body));
            }
        }
    }
    let lo = (MIN_TURN * std::f64::consts::PI / 180.0).cos();
    let hi = (MAX_TURN * std::f64::consts::PI / 180.0).cos();
    let mut best: Option<(Picked, f64)> = None;
    for (i, (fa, ba)) in faces.iter().enumerate() {
        for (fb, bb) in faces.iter().skip(i + 1) {
            let c = dot(fa.n, fb.n);
            if !(c <= lo && c >= hi) {
                continue;
            }
            let mut out = Vec::new();
            for s in fillet_stretches(fa, fb, gap, bodies, leg) {
                let off = sub(q0, s.q);
                let away = len(sub(off, mul(e, dot(off, e))));
                if away > gap + TOL {
                    continue;
                }
                let a = dot(sub(q0, s.q), e);
                for [t0, t1] in intersect(&[[s.t0, s.t1]], &[[a, a + l]]) {
                    let mut x = s.clone();
                    x.t0 = t0;
                    x.t1 = t1;
                    out.push(x);
                }
            }
            let length = out.iter().fold(0.0, |m, s| m + (s.t1 - s.t0));
            let score = length + if ba.id != bb.id { 1e7 } else { 0.0 };
            if length > SHORT && best.as_ref().map_or(true, |b| score > b.1) {
                best = Some((Picked { kind: Kind::Fillet, stretches: out, bodies: [ba.id.clone(), bb.id.clone()] }, score));
            }
        }
    }
    if let Some((b, _)) = best {
        return Some(b);
    }
    let mut one: Option<(f64, &Rc<Face>, V3, &Rc<Body>)> = None;
    for (f, body) in &faces {
        if dot(f.n, sub(q0, f.o)).abs() > 0.01 {
            continue;
        }
        let m = norm(cross(f.n, e));
        let mid = add(q0, mul(e, l / 2.0));
        if !over(f, add(mid, mul(m, EPS))) && !over(f, add(mid, mul(m, -EPS))) {
            continue;
        }
        let area = f.tris.iter().fold(0.0, |s, [a, b, c]| s + len(cross(sub(*b, *a), sub(*c, *a))));
        if one.as_ref().map_or(true, |o| area > o.0) {
            one = Some((area, f, m, body));
        }
    }
    let (_, f, m, body) = one?;
    let mut st = Stretch::new(Kind::Edge, q0, e, 0.0, l);
    st.n = f.n;
    st.m = m;
    st.gap = 0.0;
    Some(Picked { kind: Kind::Edge, stretches: vec![st], bodies: [body.id.clone(), body.id.clone()] })
}

/// What `projectionTopo` returns: the plain prism, or the closed solid whose ends follow the sheets (`shapedTopo`).
#[derive(Clone, Debug)]
pub enum WeldTopo {
    Plain(PrismSpec),
    Shaped(weld_sheets::Topo),
}

/// `projectionTopo(w, size, name)`: a weld with `ends` is made by [`weld_sheets::shaped_topo`] when that succeeds (`name(tag, index)`
/// names its faces), else it is the plain prism.
pub fn projection_weld_topo(w: &ProjWeld, size: &ProjSize, name: &dyn Fn(&str, usize) -> String) -> WeldTopo {
    if w.ends.is_some() {
        if let Some(t) = weld_sheets::shaped_topo(w, size, name) {
            return WeldTopo::Shaped(t);
        }
    }
    WeldTopo::Plain(projection_topo(w.o, w.x, w.n, w.h, size))
}
