//! outline-svg.js (0.17.0, 0.14 MW.231): a flat outline (a picked face, a sketch, or the part seen from above) for a laser cutter,
//! as SVG or DXF parts, with optional stencil bridges. DOM-free; mm in the outline's own plane, y up.
//!
//! An outline is `Outline { loops: [OLoop { closed, segs }] }`; a segment is a line, an arc (`a0`, `sweep` in radians, > 0 = counter
//! clockwise) or a cubic Bézier. A whole circle is one arc of 2π (written as a circle).
//!
//! Ported: `polyOf`, `chain`, `fromLoops` (+ `loopCircles` of faces.js, which the Rust `faces` did not have), `faceWithMiddles`,
//! `cubicsOf`, `fromSketch`, `topLoops`, `BridgeError`, `withBridges` (+ `stripAt`, `placeOn`, `opened`, `measured`, `locate`,
//! `placeAt`, `rayHit`, `lineHits`, `nearest`, `overlaps`), `boundsOf`, `svgText`, `dxfParts`, and the small helpers (`bezAt`,
//! `bezSplit`, `bezTable`, `segLen`, `paramAt`, `lengthAt`, `segAt`, `segPart`, `reversed`, `reversePath`, `mergeArcs`, `areaOf`,
//! `circleSeg`, `linesOf`, `loopSegs`, `escapeXml`, `element`, `isCircle`).
//! The B-spline form of a conic or an ellipse is rational and `spline::Curve` has no weights: `cubics_of` takes a local
//! [`RatCurve`] (the same de Boor code as `sketch-spline.js` with the weights of its rational branch) and builds the two forms itself.
//! `mergeArcs` compares an arc's centre by value (the JS by object identity: the same for the pieces of one arc, which is all
//! `opened` and `chain` hand it).

use crate::faces::{self, Group, Mesh};
use crate::js;
use crate::jv;
use crate::sketch::{self, Ent};
use crate::sketch_curves;
use crate::sketch_text;
use crate::spline as sp;
use crate::vec::{self as v, Frame};
use serde_json::Value;
use std::collections::BTreeMap;

pub type P2 = [f64; 2];

const TAU: f64 = 2.0 * std::f64::consts::PI;
/// mm: cubics against the curve they stand for.
pub const FIT_TOL: f64 = 0.01;
const MAX_ARC_WRITE: f64 = 170.0 * std::f64::consts::PI / 180.0;
const BEZ_N: usize = 64;

/// One piece of an outline.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line { a: P2, b: P2 },
    Arc { c: P2, r: f64, a0: f64, sweep: f64 },
    Bez { p: [P2; 4] },
}

/// One loop of an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct OLoop {
    pub closed: bool,
    pub segs: Vec<Seg>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Outline {
    pub loops: Vec<OLoop>,
}

/// `outer` or `inner` (how deep the path lies; open paths by whether they lie inside a closed one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Outer,
    Inner,
}

impl Part {
    pub fn id(self) -> &'static str {
        match self {
            Part::Outer => "outer",
            Part::Inner => "inner",
        }
    }
}

/// A path to write.
#[derive(Clone, Debug, PartialEq)]
pub struct OPath {
    pub segs: Vec<Seg>,
    pub closed: bool,
    pub group: Part,
}

/// `withBridges` result.
#[derive(Clone, Debug, PartialEq)]
pub struct Bridged {
    pub paths: Vec<OPath>,
    pub outlines: usize,
    pub bridges: usize,
}

/// `BridgeError`: `code` is always `bridge`; `width` is the asked width, `at` the first point of the outline that has no room.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeError {
    pub width: f64,
    pub at: P2,
}

impl BridgeError {
    pub fn code(&self) -> &'static str {
        "bridge"
    }
}

fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn on_circle(c: P2, r: f64, a: f64) -> P2 {
    [c[0] + r * js::cos(a), c[1] + r * js::sin(a)]
}
fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn sgn(x: f64) -> f64 {
    js::sign(x)
}
fn pt_at(l: &[P2], i: usize) -> P2 {
    l.get(i).copied().unwrap_or([f64::NAN; 2])
}

// ---------------------------------------------------------------- segments

/// `bezAt(P, t)`.
pub fn bez_at(p: &[P2; 4], t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0], a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1]]
}

/// `bezSplit(P, t)`.
pub fn bez_split(p: &[P2; 4], t: f64) -> ([P2; 4], [P2; 4]) {
    let a = lerp(p[0], p[1], t);
    let b = lerp(p[1], p[2], t);
    let c = lerp(p[2], p[3], t);
    let d = lerp(a, b, t);
    let e = lerp(b, c, t);
    let m = lerp(d, e, t);
    ([p[0], a, d, m], [m, e, c, p[3]])
}

/// `bezTable(s)`: cumulative chord length at `BEZ_N` equal steps of the parameter (BEZ_N + 1 entries).
pub fn bez_table(p: &[P2; 4]) -> Vec<f64> {
    let mut tab = vec![0.0];
    let mut prev = p[0];
    for i in 1..=BEZ_N {
        let q = bez_at(p, js::f(i) / js::f(BEZ_N));
        let last = tab.last().copied().unwrap_or(0.0);
        tab.push(last + dist(prev, q));
        prev = q;
    }
    tab
}

/// `segLen(s)`.
pub fn seg_len(s: &Seg) -> f64 {
    match s {
        Seg::Line { a, b } => dist(*a, *b),
        Seg::Arc { r, sweep, .. } => r * sweep.abs(),
        Seg::Bez { p } => bez_table(p).get(BEZ_N).copied().unwrap_or(f64::NAN),
    }
}

/// `paramAt(s, d)`: the parameter (0..1) at arc length `d` along a segment.
pub fn param_at(s: &Seg, d: f64) -> f64 {
    let l = seg_len(s);
    let Seg::Bez { p } = s else {
        return if l > 0.0 { d / l } else { 0.0 };
    };
    let tab = bez_table(p);
    let mut i = 1;
    while i < BEZ_N && tab[i] < d {
        i += 1;
    }
    let step = tab[i] - tab[i - 1];
    (js::f(i - 1) + if step > 0.0 { (d - tab[i - 1]) / step } else { 0.0 }) / js::f(BEZ_N)
}

/// `lengthAt(s, t)`.
pub fn length_at(s: &Seg, t: f64) -> f64 {
    let Seg::Bez { p } = s else { return seg_len(s) * t };
    let tab = bez_table(p);
    let x = t * js::f(BEZ_N);
    let i = js::min(js::f(BEZ_N - 1), x.floor());
    let i0 = if i >= 0.0 { js::usize_of(js::i64_of(i)) } else { 0 };
    tab[i0] + (tab[i0 + 1] - tab[i0]) * (x - i)
}

/// `segAt(s, t)`.
pub fn seg_at(s: &Seg, t: f64) -> P2 {
    match s {
        Seg::Line { a, b } => lerp(*a, *b, t),
        Seg::Arc { c, r, a0, sweep } => on_circle(*c, *r, a0 + sweep * t),
        Seg::Bez { p } => bez_at(p, t),
    }
}
pub fn seg_start(s: &Seg) -> P2 {
    seg_at(s, 0.0)
}
pub fn seg_end(s: &Seg) -> P2 {
    seg_at(s, 1.0)
}

/// `segPart(s, t0, t1)`: the piece of a segment between parameters t0 < t1.
pub fn seg_part(s: &Seg, t0: f64, t1: f64) -> Seg {
    match s {
        Seg::Line { a, b } => Seg::Line { a: lerp(*a, *b, t0), b: lerp(*a, *b, t1) },
        Seg::Arc { c, r, a0, sweep } => Seg::Arc { c: *c, r: *r, a0: a0 + sweep * t0, sweep: sweep * (t1 - t0) },
        Seg::Bez { p } => {
            let mut q = *p;
            if t1 < 1.0 {
                q = bez_split(&q, t1).0;
            }
            if t0 > 0.0 {
                q = bez_split(&q, t0 / t1).1;
            }
            Seg::Bez { p: q }
        }
    }
}

/// `reversed(s)`.
pub fn reversed(s: &Seg) -> Seg {
    match s {
        Seg::Line { a, b } => Seg::Line { a: *b, b: *a },
        Seg::Arc { c, r, a0, sweep } => Seg::Arc { c: *c, r: *r, a0: a0 + sweep, sweep: -sweep },
        Seg::Bez { p } => Seg::Bez { p: [p[3], p[2], p[1], p[0]] },
    }
}

/// `reversePath(segs)`.
pub fn reverse_path(segs: &[Seg]) -> Vec<Seg> {
    segs.iter().rev().map(reversed).collect()
}

/// `mergeArcs(segs)`: consecutive pieces of one circle become one arc again.
pub fn merge_arcs(segs: &[Seg]) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for s in segs {
        if let (Some(Seg::Arc { c: pc, r: pr, a0: pa, sweep: ps }), Seg::Arc { c, r, sweep, .. }) = (out.last().cloned(), s)
            && pr == *r
            && pc == *c
            && sgn(ps) == sgn(*sweep)
            && (ps + sweep).abs() < TAU - 1e-9
            && out.last().is_some_and(|p| dist(seg_end(p), seg_start(s)) < 1e-7)
        {
            let n = out.len();
            out[n - 1] = Seg::Arc { c: pc, r: pr, a0: pa, sweep: ps + sweep };
        } else {
            out.push(s.clone());
        }
    }
    out
}

/// `polyOf(segs)`: points along a path (arcs at least every 2 degrees, curves in 32 steps).
pub fn poly_of(segs: &[Seg]) -> Vec<P2> {
    let mut out = Vec::new();
    for s in segs {
        let n = match s {
            Seg::Line { .. } => 1.0,
            Seg::Arc { sweep, .. } => js::max(4.0, (sweep.abs() / (std::f64::consts::PI / 90.0)).ceil()),
            Seg::Bez { .. } => 32.0,
        };
        let n = js::usize_of(js::i64_of(n));
        for i in 0..n {
            out.push(seg_at(s, js::f(i) / js::f(n)));
        }
    }
    out
}

/// `areaOf(p)`.
pub fn area_of(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let a = pt_at(p, i);
        let b = pt_at(p, (i + 1) % p.len());
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

// ---------------------------------------------------------------- sources

fn take_end(left: &mut Vec<Seg>, p: P2, tol: f64) -> Option<Seg> {
    for i in 0..left.len() {
        if dist(seg_start(&left[i]), p) <= tol {
            return Some(left.remove(i));
        }
        if dist(seg_end(&left[i]), p) <= tol {
            return Some(reversed(&left.remove(i)));
        }
    }
    None
}

/// `chain(segs, tol)`: join loose segments end to end (closed where the ends meet, open where they do not).
pub fn chain(segs: &[Seg], tol: f64) -> Vec<OLoop> {
    let mut left: Vec<Seg> = segs.iter().filter(|s| seg_len(s) > tol).cloned().collect();
    let mut loops = Vec::new();
    while !left.is_empty() {
        let mut path = vec![left.remove(0)];
        let closed_now = |path: &[Seg]| match (path.last(), path.first()) {
            (Some(l), Some(f)) => dist(seg_end(l), seg_start(f)) <= tol,
            _ => false,
        };
        let mut pass = 0;
        while pass < 2 && !closed_now(&path) {
            while !closed_now(&path) {
                let Some(end) = path.last().map(seg_end) else { break };
                match take_end(&mut left, end, tol) {
                    Some(s) => path.push(s),
                    None => break,
                }
            }
            if !closed_now(&path) {
                path = reverse_path(&path);
            }
            pass += 1;
        }
        loops.push(OLoop { closed: closed_now(&path), segs: path });
    }
    loops
}

/// `circleSeg(c, r)`.
pub fn circle_seg(c: P2, r: f64) -> Seg {
    Seg::Arc { c, r, a0: 0.0, sweep: TAU }
}

/// `linesOf(pts, closed)`.
pub fn lines_of(pts: &[P2], closed: bool) -> Vec<Seg> {
    let n = pts.len();
    let skip = usize::from(!closed);
    pts.iter().skip(skip).enumerate().map(|(i, p)| Seg::Line { a: pt_at(pts, if closed { (i + n - 1) % n } else { i }), b: *p }).collect()
}

fn turn_of(c: P2, a: P2, b: P2) -> f64 {
    let u = [a[0] - c[0], a[1] - c[1]];
    let w = [b[0] - c[0], b[1] - c[1]];
    js::atan2(u[0] * w[1] - u[1] * w[0], u[0] * w[0] + u[1] * w[1])
}

type Edge = Option<(usize, f64)>;

fn same_edge(a: Edge, b: Edge) -> bool {
    matches!((a, b), (Some((k, d)), Some((k2, d2))) if k == k2 && sgn(d) == sgn(d2))
}

struct PartRun {
    at: Vec<usize>,
    arc: Option<(P2, f64)>,
}

/// `loopSegs(loop, cyls, tol)`: one polyline loop of a face as lines and arcs: runs of its points on a cylinder square to the plane
/// are that circle's arc.
pub fn loop_segs(lp: &[P2], cyls: &[(P2, f64)], tol: f64) -> Vec<Seg> {
    let n = lp.len();
    if n == 0 {
        return Vec::new();
    }
    let edge: Vec<Edge> = (0..n)
        .map(|i| {
            let (a, b) = (lp[i], lp[(i + 1) % n]);
            for (k, &(c, r)) in cyls.iter().enumerate() {
                if (dist(a, c) - r).abs() > tol || (dist(b, c) - r).abs() > tol {
                    continue;
                }
                let d = turn_of(c, a, b);
                if d.abs() > 0.5 || d.abs() < 1e-9 {
                    continue;
                }
                return Some((k, d));
            }
            None
        })
        .collect();
    let from = (0..n).find(|&i| !same_edge(edge[i], edge[(i + n - 1) % n])).unwrap_or(0);
    let mut runs: Vec<(Edge, Vec<usize>)> = Vec::new();
    for m in 0..n {
        let i = (from + m) % n;
        let e = edge[i];
        match runs.last_mut() {
            Some(last) if same_edge(last.0, e) => last.1.push(i),
            _ => runs.push((e, vec![i])),
        }
    }
    let mut parts: Vec<PartRun> = Vec::new();
    for (e, at) in &runs {
        let Some((k, _)) = e else {
            for &i in at {
                parts.push(PartRun { at: vec![i], arc: None });
            }
            continue;
        };
        let mut ds: Vec<f64> = at.iter().map(|&i| edge[i].map_or(f64::NAN, |x| x.1.abs())).collect();
        ds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = ds.get((at.len() - 1) / 2).copied().unwrap_or(f64::NAN);
        let cyl = cyls.get(*k).copied();
        let mut cur: Vec<usize> = Vec::new();
        let close = |cur: &mut Vec<usize>, parts: &mut Vec<PartRun>| {
            if cur.len() >= 2 {
                parts.push(PartRun { at: std::mem::take(cur), arc: cyl });
            } else {
                for &i in cur.iter() {
                    parts.push(PartRun { at: vec![i], arc: None });
                }
                cur.clear();
            }
        };
        for &i in at {
            if edge[i].map_or(f64::NAN, |x| x.1.abs()) > 1.6 * med {
                close(&mut cur, &mut parts);
                parts.push(PartRun { at: vec![i], arc: None });
            } else {
                cur.push(i);
            }
        }
        close(&mut cur, &mut parts);
    }
    let mut pts: Vec<P2> = lp.to_vec();
    for p in &parts {
        let (Some((c, r)), Some(&first), Some(&last)) = (p.arc, p.at.first(), p.at.last()) else { continue };
        for i in [first, (last + 1) % n] {
            let d = dist(lp[i], c);
            pts[i] = [c[0] + (lp[i][0] - c[0]) * r / d, c[1] + (lp[i][1] - c[1]) * r / d];
        }
    }
    parts
        .iter()
        .filter_map(|p| {
            let (&first, &last) = (p.at.first()?, p.at.last()?);
            let (i, j) = (first, (last + 1) % n);
            Some(match p.arc {
                None => Seg::Line { a: pts[i], b: pts[j] },
                Some((c, r)) => Seg::Arc {
                    c,
                    r,
                    a0: js::atan2(lp[i][1] - c[1], lp[i][0] - c[0]),
                    sweep: p.at.iter().fold(0.0, |s, &x| s + edge[x].map_or(f64::NAN, |e| e.1)),
                },
            })
        })
        .collect()
}

fn v3_of(x: Option<&Value>) -> v::V3 {
    let g = |i: usize| jv::as_num(x.and_then(|a| a.get(i))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// The cylinders of `faces` (JSON `{ type: 'cylinder', axis: { o, d }, r }`) square to the frame's plane: centre in the plane and radius.
fn cylinders(frame: &Frame, faces: &[Value]) -> Vec<(P2, f64)> {
    faces
        .iter()
        .filter(|f| {
            f.is_object()
                && jv::is_str(f.get("type"), "cylinder")
                && f.get("axis").is_some_and(|a| jv::truthy(Some(a)))
                && jv::n(f, "r") > 0.0
                && v::dot(v3_of(f.get("axis").and_then(|a| a.get("d"))), frame.n).abs() > 1.0 - 1e-9
        })
        .map(|f| (v::to_plane(frame, v3_of(f.get("axis").and_then(|a| a.get("o")))), jv::n(f, "r")))
        .collect()
}

fn span_of(loops: &[Vec<P2>]) -> f64 {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in loops {
        for p in l {
            x0 = js::min(x0, p[0]);
            y0 = js::min(y0, p[1]);
            x1 = js::max(x1, p[0]);
            y1 = js::max(y1, p[1]);
        }
    }
    if loops.is_empty() { 0.0 } else { js::hypot2(x1 - x0, y1 - y0) }
}

/// `loopCircles(frame, loops, faces)` (faces.js): per loop, the circle it runs once round on a cylinder square to the plane, or none.
pub fn loop_circles(frame: &Frame, loops: &[Vec<P2>], faces: &[Value]) -> Vec<Option<(P2, f64)>> {
    let cyls = cylinders(frame, faces);
    let tol = 4e-6 * span_of(loops) + 1e-6;
    loops
        .iter()
        .map(|l| {
            if l.len() < 8 {
                return None;
            }
            for &(c, r) in &cyls {
                if !l.iter().all(|p| (js::hypot2(p[0] - c[0], p[1] - c[1]) - r).abs() <= tol) {
                    continue;
                }
                let mut turn = 0.0;
                for i in 0..l.len() {
                    turn += turn_of(c, l[i], l[(i + 1) % l.len()]);
                }
                if (turn.abs() - TAU).abs() < 1e-6 {
                    return Some((c, r));
                }
            }
            None
        })
        .collect()
}

/// `fromLoops(frame, loops, faces)`: a face's polylines; runs on a cylinder square to the plane become true arcs.
pub fn from_loops(frame: &Frame, loops: &[Vec<P2>], faces: &[Value]) -> Outline {
    let cyls = cylinders(frame, faces);
    let circles = loop_circles(frame, loops, faces);
    let tol = 4e-6 * span_of(loops) + 1e-6;
    Outline {
        loops: loops
            .iter()
            .enumerate()
            .map(|(i, l)| OLoop {
                closed: true,
                segs: match circles.get(i).copied().flatten() {
                    Some((c, r)) => vec![circle_seg(c, r)],
                    None => loop_segs(l, &cyls, tol),
                },
            })
            .collect(),
    }
}

/// `faceWithMiddles(mesh, groups, i)`: a picked flat face with the middles (the flat faces of its plane standing inside its holes).
pub fn face_with_middles(mesh: &Mesh, groups: &[Group], i: usize) -> Option<(Frame, Vec<Vec<P2>>)> {
    let g = groups.get(i)?;
    let (frame, first, _) = faces::face_loops_2d(mesh, g);
    let mut loops = first.clone();
    let mut rest: Vec<&Group> = groups
        .iter()
        .enumerate()
        .filter(|(k, h)| *k != i && v::dot(h.n, g.n) > 1.0 - 1e-9 && (h.d - g.d).abs() <= 1e-5 * (1.0 + g.d.abs()))
        .map(|(_, h)| h)
        .collect();
    let mut holes: Vec<Vec<P2>> = loops.iter().skip(1).cloned().collect();
    while !holes.is_empty() && !rest.is_empty() {
        let mut next: Vec<Vec<P2>> = Vec::new();
        for k in (0..rest.len()).rev() {
            let (_, fl, _) = faces::face_loops_2d(mesh, rest[k]);
            let Some(p0) = fl.first().and_then(|l| l.first()).copied() else { continue };
            if !holes.iter().any(|h| crate::cutter::in_poly(p0, h)) {
                continue;
            }
            loops.extend(fl.iter().cloned());
            next.extend(fl.iter().skip(1).cloned());
            rest.remove(k);
        }
        holes = next;
    }
    Some((frame, loops))
}

// ---------------------------------------------------------------- curves

/// A flat B-spline, rational when `w` is set (`sketch-spline.js`: `{ deg, knots, poles, w? }`).
#[derive(Clone, Debug, Default)]
pub struct RatCurve {
    pub deg: usize,
    pub knots: Vec<f64>,
    pub poles: Vec<P2>,
    pub w: Option<Vec<f64>>,
}

impl RatCurve {
    fn of(c: &sp::Curve) -> RatCurve {
        RatCurve { deg: c.deg, knots: c.knots.clone(), poles: c.poles.clone(), w: None }
    }
    /// `domain(c)`.
    pub fn domain(&self) -> [f64; 2] {
        [self.knots.get(self.deg).copied().unwrap_or(f64::NAN), self.knots.get(self.poles.len()).copied().unwrap_or(f64::NAN)]
    }
    /// `spans(c)`.
    pub fn spans(&self) -> Vec<[f64; 2]> {
        let kv = |i: usize| self.knots.get(i).copied().unwrap_or(f64::NAN);
        (self.deg..self.poles.len()).filter(|&k| kv(k + 1) > kv(k)).map(|k| [kv(k), kv(k + 1)]).collect()
    }
    /// `pointAt(c, u)`.
    pub fn point_at(&self, u: f64) -> P2 {
        let p = self.deg;
        let k = sp::find_span(&self.knots, p, self.poles.len(), u);
        let nn = sp::basis_funs(k, u, p, &self.knots);
        let (mut x, mut y, mut h) = (0.0, 0.0, 0.0);
        for j in 0..=p {
            let idx = k + j;
            let idx = idx.saturating_sub(p);
            let q = self.poles.get(idx).copied().unwrap_or([f64::NAN; 2]);
            let b = nn.get(j).copied().unwrap_or(f64::NAN);
            if let Some(w) = &self.w {
                let f = b * w.get(idx).copied().unwrap_or(f64::NAN);
                x += f * q[0];
                y += f * q[1];
                h += f;
            } else {
                x += b * q[0];
                y += b * q[1];
            }
        }
        if self.w.is_some() { [x / h, y / h] } else { [x, y] }
    }
    /// `derivsAt(c, u, n)`: [C(u), C′(u), …].
    pub fn derivs_at(&self, u: f64, n: usize) -> Vec<P2> {
        let p = self.deg;
        let k = sp::find_span(&self.knots, p, self.poles.len(), u);
        let d = sp::ders_basis_funs(k, u, p, n.min(p), &self.knots);
        let dv = |i: usize, j: usize| d.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f64::NAN);
        let pole = |j: usize| self.poles.get((k + j).saturating_sub(p)).copied().unwrap_or([f64::NAN; 2]);
        let Some(w) = &self.w else {
            return (0..=n)
                .map(|i| {
                    let (mut x, mut y) = (0.0, 0.0);
                    if i <= p {
                        for j in 0..=p {
                            let q = pole(j);
                            x += dv(i, j) * q[0];
                            y += dv(i, j) * q[1];
                        }
                    }
                    [x, y]
                })
                .collect();
        };
        let mut a: Vec<P2> = Vec::new();
        let mut h: Vec<f64> = Vec::new();
        for i in 0..=n {
            let (mut x, mut y, mut hh) = (0.0, 0.0, 0.0);
            if i <= p {
                for j in 0..=p {
                    let q = pole(j);
                    let f = dv(i, j) * w.get((k + j).saturating_sub(p)).copied().unwrap_or(f64::NAN);
                    x += f * q[0];
                    y += f * q[1];
                    hh += f;
                }
            }
            a.push([x, y]);
            h.push(hh);
        }
        let mut out: Vec<P2> = Vec::new();
        for i in 0..=n {
            let (mut x, mut y, mut bin) = (a[i][0], a[i][1], 1.0);
            for j in 1..=i {
                bin = bin * js::f(i - j + 1) / js::f(j);
                x -= bin * h[j] * out[i - j][0];
                y -= bin * h[j] * out[i - j][1];
            }
            out.push([x / h[0], y / h[0]]);
        }
        out
    }
}

/// The exact rational arc of a unit circle (`nurbs/curve.js arc` with the unit axes, `r = 1`, from `a0` to `a1`); `None` where the JS fails (`nurbs.err.arc`).
fn unit_arc(a0: f64, a1: f64) -> Option<(Vec<f64>, Vec<P2>, Vec<f64>)> {
    let mut th = a1 - a0;
    if !(th.abs() > 1e-12) {
        return None;
    }
    if th.abs() > TAU {
        th = sgn(th) * TAU;
    }
    let pi = std::f64::consts::PI;
    let narcs = if th.abs() <= pi / 2.0 {
        1
    } else if th.abs() <= pi {
        2
    } else if th.abs() <= 1.5 * pi {
        3
    } else {
        4
    };
    let dth = th / js::f(narcs);
    let w1 = js::cos(dth / 2.0);
    let at = |ang: f64| -> P2 { [js::cos(ang), js::sin(ang)] };
    let tan = |ang: f64| -> P2 { [-js::sin(ang), js::cos(ang)] };
    let mut cvs = vec![at(a0)];
    let mut w = vec![1.0];
    let mut ang = a0;
    let (mut p0, mut t0) = (at(a0), tan(a0));
    for _ in 1..=narcs {
        ang += dth;
        let (p2, t2) = (at(ang), tan(ang));
        let k = js::tan(dth / 2.0);
        let p1 = [p0[0] + t0[0] * k, p0[1] + t0[1] * k];
        cvs.push(p1);
        cvs.push(p2);
        w.push(w1);
        w.push(1.0);
        p0 = p2;
        t0 = t2;
    }
    let mut knots = vec![0.0, 0.0, 0.0];
    for i in 1..narcs {
        let k = js::f(i) / js::f(narcs);
        knots.push(k);
        knots.push(k);
    }
    knots.extend([1.0, 1.0, 1.0]);
    Some((knots, cvs, w))
}

/// `ellipseCurve(el, t0, sweep)`: the rational B-spline of an ellipse; `None` where the arc fails.
pub fn ellipse_curve(el: &crate::sketch_dims::Ellipse, t0: f64, sweep: f64) -> Option<RatCurve> {
    let (knots, cvs, w) = unit_arc(t0, t0 + sweep)?;
    let (co, si) = (js::cos(el.phi), js::sin(el.phi));
    let poles =
        cvs.iter().map(|q| [el.c[0] + co * el.a * q[0] - si * el.b * q[1], el.c[1] + si * el.a * q[0] + co * el.b * q[1]]).collect();
    Some(RatCurve { deg: 2, knots, poles, w: Some(w) })
}

/// `conicCurve(p0, apex, p1, rho)`.
pub fn conic_curve(p0: P2, apex: P2, p1: P2, rho: f64) -> RatCurve {
    RatCurve {
        deg: 2,
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        poles: vec![p0, apex, p1],
        w: Some(vec![1.0, sketch_curves::rho_to_w(rho), 1.0]),
    }
}

fn fit_cubics(curve: &RatCurve, u0: f64, u1: f64, depth: usize, tol: f64, out: &mut Vec<[P2; 4]>) {
    let h = u1 - u0;
    let eps = h * 1e-9;
    let d0 = curve.derivs_at(u0 + eps, 1);
    let d1 = curve.derivs_at(u1 - eps, 1);
    let (p0, d0) = (d0[0], d0[1]);
    let d1 = d1[1];
    let a = if depth == 0 { curve.point_at(u0) } else { p0 };
    let b = curve.point_at(u1);
    let pp = [a, [a[0] + d0[0] * h / 3.0, a[1] + d0[1] * h / 3.0], [b[0] - d1[0] * h / 3.0, b[1] - d1[1] * h / 3.0], b];
    let finite = |p: &[P2; 4]| p.iter().all(|q| q.iter().all(|x| x.is_finite()));
    let mut bad = !finite(&pp);
    let mut i = 1;
    while i < 12 && !bad {
        let t = js::f(i) / 12.0;
        bad = dist(bez_at(&pp, t), curve.point_at(u0 + h * t)) > tol;
        i += 1;
    }
    if bad && depth < 14 {
        let m = u0 + h / 2.0;
        fit_cubics(curve, u0, m, depth + 1, tol, out);
        fit_cubics(curve, m, u1, depth + 1, tol, out);
        return;
    }
    out.push(if finite(&pp) { pp } else { [a, lerp(a, b, 1.0 / 3.0), lerp(a, b, 2.0 / 3.0), b] });
}

/// `cubicsOf(curve, tol)`: a curve in B-spline form as cubic Béziers, each within `tol` of it.
pub fn cubics_of(curve: &RatCurve, tol: f64) -> Vec<Seg> {
    let mut out: Vec<[P2; 4]> = Vec::new();
    let [lo, hi] = curve.domain();
    for [u0, u1] in curve.spans() {
        fit_cubics(curve, js::max(lo, u0), js::min(hi, u1), 0, tol, &mut out);
    }
    for i in 1..out.len() {
        out[i][0] = out[i - 1][3];
    }
    out.into_iter().map(|p| Seg::Bez { p }).collect()
}

/// `curveBS(sk, e)` for a spline, conic or ellipse; `None` where the JS throws (the caller skips the entity).
fn curve_bs(sk: &Value, e: &Ent) -> Option<RatCurve> {
    match e.ty() {
        "spline" => sketch::spline_curve(sk, e).ok().map(|c| RatCurve::of(&c)),
        "conic" => {
            let (a, b) = (sketch::pxy(sk, e.str("p0")), sketch::pxy(sk, e.str("p1")));
            if !(js::hypot2(b[0] - a[0], b[1] - a[1]) > 0.0) {
                return None;
            }
            Some(conic_curve(a, sketch::pxy(sk, e.str("a")), b, e.num("rho")))
        }
        _ => {
            let (el, t0, sweep, _) = sketch_curves::ellipse_range(sk, e);
            if !(el.a > 0.0) || !(el.b > 0.0) {
                return None;
            }
            ellipse_curve(&el, t0, sweep)
        }
    }
}

fn flat_pairs(a: Option<&Value>, map: &dyn Fn(f64, f64) -> P2) -> Vec<P2> {
    let a = jv::arr(a);
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < a.len() {
        out.push(map(jv::as_num(a.get(i)).unwrap_or(f64::NAN), jv::as_num(a.get(i + 1)).unwrap_or(f64::NAN)));
        i += 2;
    }
    out
}

/// `allTextStrokes(sk)` (sketch-text.js): the strokes of every single-line text of a sketch, placed.
pub fn all_text_strokes(sk: &Value) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    for rec in jv::arr(sk.get("texts")) {
        if !jv::is_str(rec.get("font"), "single") {
            continue;
        }
        if jv::truthy(rec.get("path")) && jv::truthy(rec.get("placed")) {
            for f in jv::arr(rec.get("placed")) {
                out.push(flat_pairs(Some(f), &|x, y| [x, y]));
            }
        } else {
            let ang = jv::n(rec, "angle");
            let a = (if ang == 0.0 || ang.is_nan() { 0.0 } else { ang }) * std::f64::consts::PI / 180.0;
            let (c, s) = (js::cos(a), js::sin(a));
            let (x0, y0) = (jv::n(rec, "x"), jv::n(rec, "y"));
            for f in jv::arr(rec.get("strokes")) {
                out.push(flat_pairs(Some(f), &|x, y| [x0 + x * c - y * s, y0 + x * s + y * c]));
            }
        }
    }
    out
}

/// `fromSketch(sk)`: a sketch's outlines; construction lines and loose points are not for cutting.
pub fn from_sketch(sk: &Value) -> Outline {
    let mut loops: Vec<OLoop> = Vec::new();
    let mut loose: Vec<Seg> = Vec::new();
    for ev in sketch::entities(sk) {
        let e = Ent::E(ev);
        if e.construction() {
            continue;
        }
        match e.ty() {
            "line" => loose.push(Seg::Line { a: sketch::pxy(sk, e.str("p1")), b: sketch::pxy(sk, e.str("p2")) }),
            "circle" => loops.push(OLoop { closed: true, segs: vec![circle_seg(sketch::pxy(sk, e.str("c")), e.num("r"))] }),
            "arc" => {
                let (c, r, a0, sweep) = sketch::arc_angles(sk, &e);
                loose.push(Seg::Arc { c, r, a0, sweep });
            }
            "spline" | "conic" | "ellipse" => {
                if let Some(c) = curve_bs(sk, &e) {
                    loose.extend(cubics_of(&c, FIT_TOL));
                }
            }
            _ => {}
        }
    }
    loops.extend(chain(&loose, 1e-6));
    for t in sketch_text::all_text_loops(sk) {
        loops.push(OLoop { closed: true, segs: lines_of(&t.points, true) });
    }
    for l in all_text_strokes(sk) {
        loops.push(OLoop { closed: false, segs: lines_of(&l, false) });
    }
    Outline { loops }
}

/// `topLoops(M, mesh)`: the part seen from above (down −Y, the Top plane): the union of every triangle that faces up as the mesh
/// library's 2D boolean makes it: the silhouette, and what stays empty inside it is what goes right through.
pub fn top_loops(mesh: &Mesh) -> Vec<Vec<P2>> {
    let Some(fr) = v::base_plane("top") else { return Vec::new() };
    let mut tris: Vec<Vec<P2>> = Vec::new();
    for t in 0..mesh.tri_count() {
        let c: Vec<P2> = (0..3).map(|k| v::to_plane(&fr, mesh.point(mesh.corner(t, k)))).collect();
        let (a, b, cc) = (c[0], c[1], c[2]);
        let twice = (b[0] - a[0]) * (cc[1] - a[1]) - (cc[0] - a[0]) * (b[1] - a[1]);
        let long = js::max(js::max(dist(a, b), dist(b, cc)), dist(cc, a));
        if twice > long * 1e-6 {
            tris.push(vec![a, b, cc]);
        }
    }
    if tris.is_empty() {
        return Vec::new();
    }
    let cs = cc_manifold::CrossSection::new(&tris, cc_manifold::FillRule::Positive).simplify(1e-5);
    cs.to_polygons().iter().map(|l| faces::drop_collinear(l, 1e-5)).filter(|l| l.len() >= 3 && area_of(l).abs() > 1e-4).collect()
}

// ---------------------------------------------------------------- stencil bridges

/// A closed counter-clockwise outline measured by its arc length.
struct Measured {
    segs: Vec<Seg>,
    at: Vec<f64>,
    per: f64,
    poly: Vec<P2>,
}

fn measured(segs: &[Seg]) -> Measured {
    let mut at = vec![0.0];
    for s in segs {
        let last = at.last().copied().unwrap_or(0.0);
        at.push(last + seg_len(s));
    }
    let per = at.get(segs.len()).copied().unwrap_or(0.0);
    Measured { segs: segs.to_vec(), at, per, poly: poly_of(segs) }
}

fn locate(l: &Measured, s: f64) -> (usize, f64) {
    let r = ((s % l.per) + l.per) % l.per;
    let mut i = 0;
    while i + 1 < l.segs.len() && l.at[i + 1] < r {
        i += 1;
    }
    (i, l.segs.get(i).map_or(f64::NAN, |g| param_at(g, r - l.at[i])))
}

/// `placeAt(L, s)`: the point at arc length `s` with the outward unit normal there.
fn place_at(l: &Measured, s: f64) -> (P2, P2) {
    let (i, t) = locate(l, s);
    let Some(g) = l.segs.get(i) else { return ([f64::NAN; 2], [f64::NAN; 2]) };
    let a = seg_at(g, js::max(0.0, t - 1e-6));
    let b = seg_at(g, js::min(1.0, t + 1e-6));
    let d = dist(a, b);
    let len = if d == 0.0 || d.is_nan() { 1.0 } else { d };
    (seg_at(g, t), [(b[1] - a[1]) / len, -(b[0] - a[0]) / len])
}

fn ray_hit(p: P2, n: P2, poly: &[P2]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let den = n[0] * ey - n[1] * ex;
        if den.abs() < 1e-14 {
            continue;
        }
        let (wx, wy) = (a[0] - p[0], a[1] - p[1]);
        let s = (wx * ey - wy * ex) / den;
        let u = (wx * n[1] - wy * n[0]) / den;
        if s > 1e-9 && u >= -1e-9 && u <= 1.0 + 1e-9 && best.is_none_or(|b| s < b) {
            best = Some(s);
        }
    }
    best
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    lambda: f64,
    s: f64,
    p: P2,
}

/// `lineHits(L, q, n)`: where the line `q + n·λ` meets an outline.
fn line_hits(l: &Measured, q: P2, n: P2) -> Vec<Hit> {
    let u = [-n[1], n[0]];
    let hu = q[0] * u[0] + q[1] * u[1];
    let f = |p: P2| p[0] * u[0] + p[1] * u[1] - hu;
    let mut hits = Vec::new();
    let mut add = |i: usize, t: f64, hits: &mut Vec<Hit>| {
        if !(t >= -1e-9 && t <= 1.0 + 1e-9) {
            return;
        }
        let c = js::min(1.0, js::max(0.0, t));
        let Some(g) = l.segs.get(i) else { return };
        let p = seg_at(g, c);
        hits.push(Hit { lambda: (p[0] - q[0]) * n[0] + (p[1] - q[1]) * n[1], s: l.at[i] + length_at(g, c), p });
    };
    for (i, g) in l.segs.iter().enumerate() {
        match g {
            Seg::Line { a, b } => {
                let (fa, fb) = (f(*a), f(*b));
                if (fa - fb).abs() > 1e-12 {
                    add(i, fa / (fa - fb), &mut hits);
                }
            }
            Seg::Arc { c, r, a0, sweep } => {
                let k = -f(*c) / r;
                if k.abs() > 1.0 + 1e-12 {
                    continue;
                }
                let phi = js::atan2(u[1], u[0]);
                let w = js::acos(js::min(1.0, js::max(-1.0, k)));
                for th in [phi + w, phi - w] {
                    let mut d = ((th - a0) * sgn(*sweep)) % TAU;
                    if d < -1e-9 {
                        d += TAU;
                    }
                    add(i, d / sweep.abs(), &mut hits);
                }
            }
            Seg::Bez { p } => {
                let mut a = f(p[0]);
                for k in 1..=BEZ_N {
                    let b = f(bez_at(p, js::f(k) / js::f(BEZ_N)));
                    if (a < 0.0) != (b < 0.0) {
                        let (mut lo, mut hi) = (js::f(k - 1) / js::f(BEZ_N), js::f(k) / js::f(BEZ_N));
                        for _ in 0..40 {
                            let m = (lo + hi) / 2.0;
                            if (f(bez_at(p, m)) < 0.0) == (a < 0.0) {
                                lo = m;
                            } else {
                                hi = m;
                            }
                        }
                        add(i, (lo + hi) / 2.0, &mut hits);
                    }
                    a = b;
                }
            }
        }
    }
    hits
}

fn nearest(hits: &[Hit], from: f64) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for h in hits {
        if best.is_none_or(|b| (h.lambda - from).abs() < (b.lambda - from).abs()) {
            best = Some(*h);
        }
    }
    best
}

#[derive(Clone, Copy, Debug)]
struct Gap {
    from: f64,
    len: f64,
}

struct Strip {
    gaps: Vec<(usize, Gap)>,
    ties: Vec<Seg>,
}

fn pick(loops: &[Measured], i: usize) -> Option<&Measured> {
    loops.get(i)
}

/// `stripAt(loops, i, to, s, width)`: one bridge at arc length `s` of `loops[i]`: a strip `width` wide along the outward normal.
/// `to` (when set) is the outline round it: the strip runs across to it and both are opened; else `loops[i]` alone is opened.
fn strip_at(loops: &[Measured], i: usize, to: Option<usize>, s: f64, width: f64) -> Option<Strip> {
    let l = pick(loops, i)?;
    let (p, n) = place_at(l, s);
    let u = [-n[1], n[0]];
    let side = |sign: f64| -> Option<(Hit, Option<Hit>)> {
        let q = [p[0] + u[0] * sign * width / 2.0, p[1] + u[1] * sign * width / 2.0];
        let own = nearest(&line_hits(l, q, n), 0.0)?;
        if own.lambda.abs() > width {
            return None;
        }
        let Some(to) = to else { return Some((own, None)) };
        let mut far: Option<Hit> = None;
        for h in line_hits(pick(loops, to)?, q, n).into_iter().filter(|h| h.lambda > own.lambda + 1e-9) {
            if far.is_none_or(|f| h.lambda < f.lambda) {
                far = Some(h);
            }
        }
        let far = far?;
        for (j, m) in loops.iter().enumerate() {
            if j == i || j == to {
                continue;
            }
            if line_hits(m, q, n).iter().any(|h| h.lambda > own.lambda + 1e-9 && h.lambda < far.lambda - 1e-9) {
                return None;
            }
        }
        Some((own, Some(far)))
    };
    let a = side(-1.0)?;
    let b = side(1.0)?;
    let gap = |m: &Measured, from: Hit, till: Hit| -> Option<Gap> {
        let len = ((till.s - from.s) % m.per + m.per) % m.per;
        if len > 1e-9 && len < m.per / 2.0 { Some(Gap { from: from.s, len }) } else { None }
    };
    let own = gap(l, a.0, b.0)?;
    let Some(to) = to else { return Some(Strip { gaps: vec![(i, own)], ties: Vec::new() }) };
    let (af, bf) = (a.1?, b.1?);
    let far = gap(pick(loops, to)?, af, bf)?;
    Some(Strip { gaps: vec![(i, own), (to, far)], ties: vec![Seg::Line { a: a.0.p, b: af.p }, Seg::Line { a: b.0.p, b: bf.p }] })
}

fn overlaps(per: f64, a: Gap, b: Gap) -> bool {
    let inside = |x: f64, g: Gap| ((x - g.from) % per + per) % per <= g.len + 1e-9;
    inside(a.from, b) || inside(b.from, a)
}

type Taken = BTreeMap<usize, Vec<Gap>>;

/// `placeOn(loops, i, parent, to, count, width, taken)`: `count` bridges evenly round `loops[i]`, starting where the outline round it
/// is closest (the cookie cutter's rule).
fn place_on(
    loops: &[Measured],
    i: usize,
    parent: Option<usize>,
    to: Option<usize>,
    count: usize,
    width: f64,
    taken: &Taken,
) -> Option<(Vec<Strip>, Taken)> {
    let l = pick(loops, i)?;
    if width >= l.per / js::f(count) {
        return None;
    }
    let steps = 96usize;
    let mut starts: Vec<(f64, f64)> = Vec::new();
    for k in 0..steps {
        let s = l.per * js::f(k) / js::f(steps);
        let (p, n) = place_at(l, s);
        let d = parent.and_then(|pa| pick(loops, pa)).and_then(|pl| ray_hit(p, n, &pl.poly));
        starts.push((s, d.map_or(f64::INFINITY, |d| js::round(d * 1e6) / 1e6)));
    }
    starts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    for (start, _) in starts {
        let mut made: Vec<Strip> = Vec::new();
        let mut used = taken.clone();
        for k in 0..count {
            let Some(br) = strip_at(loops, i, to, start + l.per * js::f(k) / js::f(count), width) else { break };
            let clash = br
                .gaps
                .iter()
                .any(|(j, g)| used.get(j).is_some_and(|v| v.iter().any(|o| overlaps(pick(loops, *j).map_or(f64::NAN, |m| m.per), *g, *o))));
            if clash {
                break;
            }
            for (j, g) in &br.gaps {
                used.entry(*j).or_default().push(*g);
            }
            made.push(br);
        }
        if made.len() == count {
            return Some((made, used));
        }
    }
    None
}

/// `opened(L, gaps)`: the outline without its gaps: open pieces.
fn opened(l: &Measured, gaps: &[Gap]) -> Vec<Vec<Seg>> {
    let mut list: Vec<Gap> = gaps.iter().map(|g| Gap { from: ((g.from % l.per) + l.per) % l.per, len: g.len }).collect();
    list.sort_by(|a, b| a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal));
    let nseg = l.segs.len();
    (0..list.len())
        .map(|k| {
            let g = list[k];
            let next = list[(k + 1) % list.len()];
            let s0 = g.from + g.len;
            let mut len = ((next.from - s0) % l.per + l.per) % l.per;
            if len < 1e-9 {
                len = 0.0;
            }
            let mut segs: Vec<Seg> = Vec::new();
            let (mut ai, mut at) = locate(l, s0);
            let mut left = len;
            if at > 1.0 - 1e-12 {
                ai = (ai + 1) % nseg;
                at = 0.0;
            }
            let mut guard = 0;
            while left > 1e-9 && guard <= nseg + 1 {
                let sg = &l.segs[ai];
                let whole = seg_len(sg);
                let here = length_at(sg, at);
                let take = js::min(left, whole - here);
                let t1 = if take >= whole - here - 1e-12 { 1.0 } else { param_at(sg, here + take) };
                if take > 1e-9 {
                    segs.push(seg_part(sg, at, t1));
                }
                left -= take;
                ai = (ai + 1) % nseg;
                at = 0.0;
                guard += 1;
            }
            merge_arcs(&segs)
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// `withBridges(outline, bridges)`: the paths to write. Without bridges (`None`, or a count or width that is not above 0) every outline
/// as it is, grouped outer / inner by how deep it lies. With bridges every inner outline is opened at `count` places `width` wide; a
/// middle that stands inside a cut is bridged across to the outline round it. `bridges` is `(count, width)`.
pub fn with_bridges(outline: &Outline, bridges: Option<(f64, f64)>) -> Result<Bridged, BridgeError> {
    struct Closed {
        segs: Vec<Seg>,
        poly: Vec<P2>,
    }
    let closed: Vec<Closed> = outline
        .loops
        .iter()
        .filter(|l| l.closed)
        .map(|l| {
            let poly = poly_of(&l.segs);
            if area_of(&poly) < 0.0 {
                let r = reverse_path(&l.segs);
                let poly = poly_of(&r);
                Closed { segs: r, poly }
            } else {
                Closed { segs: l.segs.clone(), poly }
            }
        })
        .collect();
    let probe: Vec<Vec<P2>> = closed
        .iter()
        .map(|l| {
            if l.poly.len() > 1 {
                let mut p = vec![lerp(l.poly[0], l.poly[1], 0.5)];
                p.extend(l.poly.iter().skip(1).copied());
                p.push(l.poly[0]);
                p
            } else {
                l.poly.clone()
            }
        })
        .collect();
    let nest = crate::cutter::nest_of(&probe);
    let depth: Vec<i64> = jv::arr(nest.get("depth")).iter().map(|x| js::i64_of(x.as_f64().unwrap_or(0.0))).collect();
    let parent: Vec<i64> = jv::arr(nest.get("parent")).iter().map(|x| js::i64_of(x.as_f64().unwrap_or(-1.0))).collect();
    let open: Vec<&OLoop> = outline.loops.iter().filter(|l| !l.closed).collect();
    let as_is = |i: usize, l: &Closed| OPath {
        segs: l.segs.clone(),
        closed: true,
        group: if depth.get(i).copied().unwrap_or(0) != 0 { Part::Inner } else { Part::Outer },
    };
    let (count, width) = match bridges {
        Some((c, w)) => (js::round(c), w),
        None => (0.0, 0.0),
    };
    let mut paths: Vec<OPath> = Vec::new();
    let mut nb = 0usize;
    if !(count > 0.0 && width > 0.0) {
        for (i, l) in closed.iter().enumerate() {
            paths.push(as_is(i, l));
        }
    } else {
        let count_n = js::count(count, 1 << 20);
        let loops: Vec<Measured> = closed.iter().map(|l| measured(&l.segs)).collect();
        let dp = |i: usize| depth.get(i).copied().unwrap_or(0);
        let par = |i: usize| parent.get(i).copied().unwrap_or(-1);
        let middles: Vec<usize> = (0..closed.len()).filter(|&i| dp(i) >= 2 && dp(i) % 2 == 0).collect();
        let holes: Vec<usize> =
            (0..closed.len()).filter(|&i| dp(i) % 2 == 1 && !middles.iter().any(|&m| par(m) == i64::try_from(i).unwrap_or(-2))).collect();
        let mut taken: Taken = BTreeMap::new();
        let mut ties: Vec<Seg> = Vec::new();
        for &i in middles.iter().chain(holes.iter()) {
            let across = dp(i) % 2 == 0;
            let pa = usize::try_from(par(i)).ok();
            let Some((made, used)) = place_on(&loops, i, pa, if across { pa } else { None }, count_n, width, &taken) else {
                return Err(BridgeError { width, at: loops[i].poly.first().copied().unwrap_or([f64::NAN; 2]) });
            };
            taken = used;
            nb += count_n;
            for br in made {
                ties.extend(br.ties);
            }
        }
        let mut cut: Vec<Seg> = Vec::new();
        for (i, l) in closed.iter().enumerate() {
            let Some(gaps) = taken.get(&i) else {
                paths.push(as_is(i, l));
                continue;
            };
            let pieces = opened(&loops[i], gaps);
            if ties.is_empty() {
                for segs in pieces {
                    paths.push(OPath { segs, closed: false, group: Part::Inner });
                }
            } else {
                for p in pieces {
                    cut.extend(p);
                }
            }
        }
        if !cut.is_empty() {
            cut.extend(ties.iter().cloned());
            for piece in chain(&cut, 1e-5) {
                paths.push(OPath { segs: merge_arcs(&piece.segs), closed: piece.closed, group: Part::Inner });
            }
        }
    }
    for l in open {
        let inside = l.segs.first().is_some_and(|s0| {
            let m = seg_at(s0, 0.5);
            closed.iter().any(|c| crate::cutter::in_poly(m, &c.poly))
        });
        paths.push(OPath { segs: l.segs.clone(), closed: false, group: if inside { Part::Inner } else { Part::Outer } });
    }
    Ok(Bridged { paths, outlines: outline.loops.len(), bridges: nb })
}

// ---------------------------------------------------------------- writing

/// `{ x0, y0, x1, y1 }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `boundsOf(paths)`.
pub fn bounds_of(paths: &[OPath]) -> Bounds {
    let mut b = Bounds { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    let add = |b: &mut Bounds, p: P2| {
        b.x0 = js::min(b.x0, p[0]);
        b.y0 = js::min(b.y0, p[1]);
        b.x1 = js::max(b.x1, p[0]);
        b.y1 = js::max(b.y1, p[1]);
    };
    for p in paths {
        for s in &p.segs {
            add(&mut b, seg_start(s));
            add(&mut b, seg_end(s));
            match s {
                Seg::Arc { c, r, a0, sweep } => {
                    for q in 0..4 {
                        let ang = js::f(q) * std::f64::consts::PI / 2.0;
                        let mut d = ((ang - a0) * sgn(*sweep)) % TAU;
                        if d < 0.0 {
                            d += TAU;
                        }
                        if d <= sweep.abs() {
                            add(&mut b, on_circle(*c, *r, ang));
                        }
                    }
                }
                Seg::Bez { p } => {
                    for k in 0..2 {
                        let (p0, p1, p2, p3) = (p[0][k], p[1][k], p[2][k], p[3][k]);
                        let aa = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
                        let bb = 2.0 * (p0 - 2.0 * p1 + p2);
                        let cc = p1 - p0;
                        let roots: Vec<f64> = if aa.abs() < 1e-12 {
                            if bb.abs() > 1e-12 { vec![-cc / bb] } else { vec![] }
                        } else if bb * bb - 4.0 * aa * cc >= 0.0 {
                            let sq = js::sqrt(bb * bb - 4.0 * aa * cc);
                            vec![(-bb + sq) / (2.0 * aa), (-bb - sq) / (2.0 * aa)]
                        } else {
                            vec![]
                        };
                        for t in roots {
                            if t > 0.0 && t < 1.0 {
                                add(&mut b, bez_at(p, t));
                            }
                        }
                    }
                }
                Seg::Line { .. } => {}
            }
        }
    }
    b
}

/// `num(v)`: three decimals, always a dot, never `-0.000`.
fn num(x: f64) -> String {
    let s = js::to_fixed(x, 3);
    if s == "-0.000" { "0.000".to_string() } else { s }
}
fn pt(p: P2) -> String {
    format!("{} {}", num(p[0]), num(p[1]))
}

/// `escapeXml(s)`.
pub fn escape_xml(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// `isCircle(p)`.
pub fn is_circle(p: &OPath) -> bool {
    matches!(p.segs.as_slice(), [Seg::Arc { sweep, .. }] if (sweep.abs() - TAU).abs() < 1e-9)
}

fn element(p: &OPath) -> String {
    if is_circle(p)
        && let Some(Seg::Arc { c, r, .. }) = p.segs.first()
    {
        return format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\"/>", num(c[0]), num(c[1]), num(*r));
    }
    let mut d = format!("M {}", p.segs.first().map_or(String::from("NaN NaN"), |s| pt(seg_start(s))));
    for (i, s) in p.segs.iter().enumerate() {
        match s {
            Seg::Line { b, .. } => {
                if !(p.closed && i + 1 == p.segs.len()) {
                    d.push_str(&format!(" L {}", pt(*b)));
                }
            }
            Seg::Bez { p: q } => d.push_str(&format!(" C {} {} {}", pt(q[1]), pt(q[2]), pt(q[3]))),
            Seg::Arc { r, sweep, .. } => {
                let n = js::max(1.0, (sweep.abs() / MAX_ARC_WRITE - 1e-9).ceil());
                let nn = js::usize_of(js::i64_of(n));
                for k in 1..=nn {
                    d.push_str(&format!(
                        " A {} {} 0 0 {} {}",
                        num(*r),
                        num(*r),
                        if *sweep > 0.0 { 1 } else { 0 },
                        pt(seg_at(s, js::f(k) / n))
                    ));
                }
            }
        }
    }
    format!("<path d=\"{d}{}\"/>", if p.closed { " Z" } else { "" })
}

/// `svgText(paths, { title })`.
pub fn svg_text(paths: &[OPath], title: &str) -> String {
    let b = bounds_of(paths);
    let (w, h) = (num(b.x1 - b.x0), num(b.y1 - b.y0));
    let group = |g: Part, colour: &str| -> String {
        let mut s = format!("<g id=\"{}\" stroke=\"{colour}\">\n", g.id());
        for p in paths.iter().filter(|p| p.group == g) {
            s.push_str(&element(p));
            s.push('\n');
        }
        s.push_str("</g>\n");
        s
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<title>{}</title>\n<g transform=\"matrix(1 0 0 -1 {} {})\" fill=\"none\" stroke-width=\"0.1\">\n{}{}</g>\n</svg>\n",
        escape_xml(title),
        num(-b.x0),
        num(b.y1),
        group(Part::Outer, "#ff0000"),
        group(Part::Inner, "#0000ff")
    )
}

/// One part for `export.js dxfFlat`.
#[derive(Clone, Debug, PartialEq)]
pub enum DxfSeg {
    Circle { c: P2, r: f64 },
    Line { a: P2, b: P2 },
    Arc { c: P2, r: f64, a0: f64, a1: f64 },
    Poly { pts: Vec<P2> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DxfParts {
    pub segs: Vec<DxfSeg>,
    pub bx: Bounds,
}

/// `dxfParts(paths)`: the same paths as `dxfFlat` takes them (LINE, ARC, CIRCLE; a cubic as an open polyline within `FIT_TOL`).
pub fn dxf_parts(paths: &[OPath]) -> DxfParts {
    let mut segs = Vec::new();
    let deg = |a: f64| ((a * 180.0 / std::f64::consts::PI) % 360.0 + 360.0) % 360.0;
    for p in paths {
        if is_circle(p)
            && let Some(Seg::Arc { c, r, .. }) = p.segs.first()
        {
            segs.push(DxfSeg::Circle { c: *c, r: *r });
            continue;
        }
        for s in &p.segs {
            match s {
                Seg::Line { a, b } => segs.push(DxfSeg::Line { a: *a, b: *b }),
                Seg::Arc { c, r, a0, sweep } => segs.push(DxfSeg::Arc {
                    c: *c,
                    r: *r,
                    a0: deg(if *sweep > 0.0 { *a0 } else { a0 + sweep }),
                    a1: deg(if *sweep > 0.0 { a0 + sweep } else { *a0 }),
                }),
                Seg::Bez { p: q } => {
                    let dd = js::max(
                        js::hypot2(q[0][0] - 2.0 * q[1][0] + q[2][0], q[0][1] - 2.0 * q[1][1] + q[2][1]),
                        js::hypot2(q[1][0] - 2.0 * q[2][0] + q[3][0], q[1][1] - 2.0 * q[2][1] + q[3][1]),
                    );
                    let n = js::max(1.0, js::sqrt(3.0 * dd / (4.0 * FIT_TOL)).ceil());
                    let nn = js::usize_of(js::i64_of(n));
                    segs.push(DxfSeg::Poly { pts: (0..=nn).map(|i| bez_at(q, js::f(i) / n)).collect() });
                }
            }
        }
    }
    DxfParts { segs, bx: bounds_of(paths) }
}
