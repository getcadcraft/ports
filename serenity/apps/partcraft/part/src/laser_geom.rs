//! laser/laser-geom.js (0.17.0) — the geometry a laser job needs: flattening arcs, areas, which loop lies in which, scan-line
//! hatching of closed shapes, ordering paths, where a closed cut starts and its leads, offsetting closed polygons (kerf, offset
//! fill) and the places of tabs. Units are the caller's (mm in a job). The arithmetic is the JS's, in `f64`, in the same order.
//!
//! A path is a list of points [`Pt`]; `b` is the DXF-style bulge of the segment that STARTS at that point (tan(sweep / 4), + =
//! counter-clockwise). A closed path wraps from its last point back to its first.

use std::collections::HashMap;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

const DEG: f64 = PI / 180.0;
/// mm: points closer than this are one point.
const SAME: f64 = 1e-6;

/// A point `{ x, y, b? }`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    /// The bulge of the segment that starts here (0 = straight).
    pub b: f64,
}
impl Pt {
    /// A plain point.
    pub fn new(x: f64, y: f64) -> Self {
        Pt { x, y, b: 0.0 }
    }
}

/// A loop or path of a job: `{ pts, closed, fixed? }` (`fixed`: a closed one keeps its start).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LLoop {
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub fixed: bool,
}

/// `{ x0, y0, x1, y1 }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box2 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

fn at<T: Copy + Default>(v: &[T], i: usize) -> T {
    v.get(i).copied().unwrap_or_default()
}
fn hyp(a: Pt, b: Pt) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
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

/// `flatten(path, closed, tol)`: arcs as chords whose sag is at most `tol` (default 0.01).
pub fn flatten(path: &[Pt], closed: bool, tol: f64) -> Vec<Pt> {
    let mut out = Vec::new();
    let n = path.len();
    let last = if closed { n } else { n.saturating_sub(1) };
    for i in 0..n {
        let p = at(path, i);
        out.push(Pt::new(p.x, p.y));
        if i >= last {
            continue;
        }
        let q = at(path, (i + 1) % n);
        let b = p.b;
        if b == 0.0 || b.is_nan() {
            continue;
        }
        let th = 4.0 * b.atan();
        let ch = hyp(p, q);
        if ch < 1e-12 {
            continue;
        }
        let r = ch / (2.0 * (th.abs() / 2.0).sin());
        let steps = 1f64.max((th.abs() / (2.0 * (-1f64).max(1f64.min(1.0 - tol.min(r) / r)).acos())).ceil());
        let (mx, my, ux, uy) = ((p.x + q.x) / 2.0, (p.y + q.y) / 2.0, (q.x - p.x) / ch, (q.y - p.y) / ch);
        let d = r * (th / 2.0).cos() * sign(th);
        let (cx, cy) = (mx - uy * d, my + ux * d);
        let a0 = (p.y - cy).atan2(p.x - cx);
        let mut k = 1.0;
        while k < steps {
            let a = a0 + th * k / steps;
            out.push(Pt::new(cx + r * a.cos(), cy + r * a.sin()));
            k += 1.0;
        }
    }
    out
}

/// `area(pts)`: signed area (counter-clockwise +).
pub fn area(pts: &[Pt]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (p, q) = (at(pts, i), at(pts, (i + 1) % pts.len()));
        a += p.x * q.y - q.x * p.y;
    }
    a / 2.0
}

/// `bounds(pts)`.
pub fn bounds(pts: &[Pt]) -> Box2 {
    let mut b = Box2 { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for p in pts {
        if p.x < b.x0 {
            b.x0 = p.x;
        }
        if p.y < b.y0 {
            b.y0 = p.y;
        }
        if p.x > b.x1 {
            b.x1 = p.x;
        }
        if p.y > b.y1 {
            b.y1 = p.y;
        }
    }
    b
}

/// `length(pts, closed)`: total length.
pub fn length(pts: &[Pt], closed: bool) -> f64 {
    let mut l = 0.0;
    for i in 0..pts.len().saturating_sub(1) {
        l += hyp(at(pts, i), at(pts, i + 1));
    }
    if closed && pts.len() > 1 {
        l += hyp(at(pts, pts.len() - 1), at(pts, 0));
    }
    l
}

/// `inside(pt, pts)`: true when `pt` is inside the closed polygon (even-odd).
pub fn inside(pt: Pt, pts: &[Pt]) -> bool {
    let mut o = false;
    let mut j = pts.len().wrapping_sub(1);
    for i in 0..pts.len() {
        let (a, b) = (at(pts, i), at(pts, j));
        if (a.y > pt.y) != (b.y > pt.y) && pt.x < (b.x - a.x) * (pt.y - a.y) / (b.y - a.y) + a.x {
            o = !o;
        }
        j = i;
    }
    o
}

/// `depths(loops)`: how many other loops contain each loop (0 = outermost; an island in a hole = 2).
pub fn depths(polys: &[Vec<Pt>]) -> Vec<usize> {
    let boxes: Vec<Box2> = polys.iter().map(|p| bounds(p)).collect();
    let sizes: Vec<f64> = polys.iter().map(|q| area(q).abs()).collect();
    (0..polys.len())
        .map(|i| {
            let p = polys.get(i).map(|v| v.as_slice()).unwrap_or(&[]);
            let probe = |k: usize| {
                let (a, b) = (at(p, k % p.len().max(1)), at(p, (k + 1) % p.len().max(1)));
                Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
            };
            let probes = [probe(0), probe(p.len() / 2)];
            let Pt { x, y, .. } = probes[0];
            let mut n = 0;
            for j in 0..polys.len() {
                let b = at_box(&boxes, j);
                let (sj, si) = (at(&sizes, j), at(&sizes, i));
                if j == i || x < b.x0 || x > b.x1 || y < b.y0 || y > b.y1 || !(sj > si) {
                    continue;
                }
                let pj = polys.get(j).map(|v| v.as_slice()).unwrap_or(&[]);
                if probes.iter().all(|pt| inside(*pt, pj)) {
                    n += 1;
                }
            }
            n
        })
        .collect()
}
fn at_box(v: &[Box2], i: usize) -> Box2 {
    v.get(i).copied().unwrap_or(Box2 { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY })
}

/// `rotate(p, deg)`: about the origin.
pub fn rotate(p: Pt, deg: f64) -> Pt {
    let (c, s) = ((-deg * DEG).cos(), (-deg * DEG).sin());
    Pt::new(p.x * c - p.y * s, p.x * s + p.y * c)
}
/// `unrotate(p, deg)`.
pub fn unrotate(p: Pt, deg: f64) -> Pt {
    let (c, s) = ((deg * DEG).cos(), (deg * DEG).sin());
    Pt::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// One scan line of [`hatch`]: its `y` and the spans of the even-odd region.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    pub y: f64,
    pub spans: Vec<[f64; 2]>,
}

/// `hatch(loops, { interval, angle, offset })`: the scan lines of the even-odd region of every loop, in the frame rotated by
/// −angle; lines lie on (k + 0.5) × interval + offset. Defaults: interval 0.1, angle 0, offset 0.
pub fn hatch(loops: &[Vec<Pt>], interval: f64, angle: f64, offset: f64) -> Vec<Scan> {
    let polys: Vec<Vec<Pt>> =
        loops.iter().map(|l| l.iter().map(|p| rotate(*p, angle)).collect::<Vec<_>>()).filter(|p| p.len() >= 3).collect();
    if polys.is_empty() || !(interval > 0.0) {
        return Vec::new();
    }
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for pl in &polys {
        for p in pl {
            if p.y < y0 {
                y0 = p.y;
            }
            if p.y > y1 {
                y1 = p.y;
            }
        }
    }
    let mut out = Vec::new();
    let k0 = ((y0 - offset) / interval - 0.5).floor();
    let k1 = ((y1 - offset) / interval - 0.5).ceil();
    let mut k = k0;
    while k <= k1 {
        let y = (k + 0.5) * interval + offset;
        k += 1.0;
        if y < y0 || y > y1 {
            continue;
        }
        let mut xs: Vec<f64> = Vec::new();
        for pl in &polys {
            for i in 0..pl.len() {
                let (a, b) = (at(pl, i), at(pl, (i + 1) % pl.len()));
                if (a.y <= y) != (b.y <= y) {
                    xs.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)); // half-open: a vertex on the line counts once
                }
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
        let mut spans = Vec::new();
        let mut i = 0;
        while i + 1 < xs.len() {
            let (a, b) = (at(&xs, i), at(&xs, i + 1));
            if b - a > 1e-9 {
                spans.push([a, b]);
            }
            i += 2;
        }
        if !spans.is_empty() {
            out.push(Scan { y, spans });
        }
    }
    out
}

/// `orderPaths(paths, start)`: reordered by nearest neighbour from `start`; a closed one is turned to begin at its vertex nearest
/// the head (unless `fixed`), an open one may be reversed.
pub fn order_paths(paths: &[LLoop], start: Pt) -> Vec<LLoop> {
    order_paths_idx(paths, start).into_iter().map(|(_, l)| l).collect()
}

/// [`order_paths`] that also says which of the given paths each result is (the JS result keeps the other fields of its path).
pub fn order_paths_idx(paths: &[LLoop], start: Pt) -> Vec<(usize, LLoop)> {
    let mut left: Vec<(usize, LLoop)> = paths.iter().cloned().enumerate().collect();
    let mut out = Vec::new();
    let mut head = start;
    let d2 = |a: Pt, b: Pt| (a.x - b.x).powi(2) + (a.y - b.y).powi(2);
    while !left.is_empty() {
        // (index, distance, start vertex, reversed)
        let mut best: Option<(usize, f64, usize, bool)> = None;
        for (i, (_, p)) in left.iter().enumerate() {
            let pts = &p.pts;
            if p.closed && p.fixed {
                let d = d2(head, at(pts, 0));
                if best.is_none_or(|b| d < b.1) {
                    best = Some((i, d, 0, false));
                }
            } else if p.closed {
                for k in 0..pts.len() {
                    let d = d2(head, at(pts, k));
                    if best.is_none_or(|b| d < b.1) {
                        best = Some((i, d, k, false));
                    }
                }
            } else {
                let a = d2(head, at(pts, 0));
                let b = d2(head, at(pts, pts.len().wrapping_sub(1)));
                if best.is_none_or(|bb| a < bb.1) {
                    best = Some((i, a, 0, false));
                }
                if best.is_some_and(|bb| b < bb.1) {
                    best = Some((i, b, 0, true));
                }
            }
        }
        let Some((bi, _, bk, rev)) = best else { break };
        let (orig, p) = left.remove(bi);
        let mut pts = p.pts.clone();
        if p.closed && bk > 0 {
            let k = bk.min(pts.len());
            pts.rotate_left(k);
        }
        if rev {
            pts.reverse();
        }
        head = if p.closed { at(&pts, 0) } else { at(&pts, pts.len().wrapping_sub(1)) };
        out.push((orig, LLoop { pts, closed: p.closed, fixed: p.fixed }));
    }
    out
}

/// What [`nearest_on_loop`] finds: the distance, the segment (from `pts[i]`), the position `t` (0–1) along it and the point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Near {
    pub dist: f64,
    pub i: usize,
    pub t: f64,
    pub x: f64,
    pub y: f64,
}

/// `nearestOnLoop(pts, at)`: the nearest point of the closed loop to `at`.
pub fn nearest_on_loop(pts: &[Pt], p_at: Pt) -> Option<Near> {
    let mut best: Option<Near> = None;
    for i in 0..pts.len() {
        let (a, b) = (at(pts, i), at(pts, (i + 1) % pts.len()));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { 0f64.max(1f64.min(((p_at.x - a.x) * dx + (p_at.y - a.y) * dy) / l2)) } else { 0.0 };
        let (x, y) = (a.x + dx * t, a.y + dy * t);
        let dist = (p_at.x - x).hypot(p_at.y - y);
        if best.is_none_or(|b| dist < b.dist) {
            best = Some(Near { dist, i, t, x, y });
        }
    }
    best
}

/// `rotateTo(pts, near)`: the closed loop turned to begin at the point `near` found (splitting a segment when it is not at a vertex).
pub fn rotate_to(pts: &[Pt], near: &Near) -> Vec<Pt> {
    let n = pts.len();
    let (a, b) = (at(pts, near.i), at(pts, (near.i + 1) % n.max(1)));
    let eps = 1e-9;
    let turned = |k: usize| -> Vec<Pt> {
        let k = k.min(n);
        let mut v = pts.get(k..).unwrap_or(&[]).to_vec();
        v.extend_from_slice(pts.get(..k).unwrap_or(&[]));
        v
    };
    if near.t <= eps {
        return turned(near.i);
    }
    if near.t >= 1.0 - eps {
        return turned((near.i + 1) % n.max(1));
    }
    let mid = Pt::new(a.x + (b.x - a.x) * near.t, a.y + (b.y - a.y) * near.t);
    let mut v = vec![mid];
    v.extend_from_slice(pts.get(near.i + 1..).unwrap_or(&[]));
    v.extend_from_slice(pts.get(..(near.i + 1).min(n)).unwrap_or(&[]));
    v
}

/// `reverseLoop(pts)`: the loop run the other way, still beginning at `pts[0]`.
pub fn reverse_loop(pts: &[Pt]) -> Vec<Pt> {
    let mut v = vec![at(pts, 0)];
    v.extend(pts.iter().skip(1).rev().copied());
    v
}

/// `orient(pts, dir)`: 'cw' / 'ccw' turn the loop to run that way (by the sign of its area); anything else leaves it as drawn.
pub fn orient(pts: &[Pt], dir: &str) -> Vec<Pt> {
    let a = area(pts);
    if (dir == "cw" && a > 0.0) || (dir == "ccw" && a < 0.0) {
        return reverse_loop(pts);
    }
    pts.to_vec()
}

/// What [`walk_loop`] returns: the points passed on the way (the last is the end) and the tangent there.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    pub pts: Vec<Pt>,
    pub tangent: Option<Pt>,
}

/// `walkLoop(pts, dist)`: the point `dist` along the closed loop from `pts[0]`.
pub fn walk_loop(pts: &[Pt], dist: f64) -> Walk {
    let mut out = Vec::new();
    let mut left = dist;
    let mut tan: Option<Pt> = None;
    let n = pts.len();
    let mut i = 0;
    while i < n && left > 1e-12 {
        let (a, b) = (at(pts, i), at(pts, (i + 1) % n));
        let l = hyp(a, b);
        i += 1;
        if l < 1e-12 {
            continue;
        }
        let t = Pt::new((b.x - a.x) / l, (b.y - a.y) / l);
        tan = Some(t);
        if l <= left + 1e-12 {
            out.push(Pt::new(b.x, b.y));
            left -= l;
        } else {
            out.push(Pt::new(a.x + t.x * left, a.y + t.y * left));
            left = 0.0;
        }
    }
    Walk { pts: out, tangent: tan }
}

/// `startTangent(pts)`: unit tangent leaving `pts[0]` along a closed loop (the first segment that has length).
pub fn start_tangent(pts: &[Pt]) -> Pt {
    for i in 0..pts.len() {
        let (a, b) = (at(pts, i), at(pts, (i + 1) % pts.len()));
        let l = hyp(a, b);
        if l > 1e-12 {
            return Pt::new((b.x - a.x) / l, (b.y - a.y) / l);
        }
    }
    Pt::new(1.0, 0.0)
}

/// `smoothStartTangent(pts)`: the tangent at `pts[0]` of a closed loop: along the first edge at a real corner, the average of the
/// two edges where the loop only bends gently (a flattened arc).
pub fn smooth_start_tangent(pts: &[Pt]) -> Pt {
    let n = pts.len();
    let b = at(pts, 0);
    let mut ti: Option<Pt> = None;
    let mut i = 1;
    while i < n && ti.is_none() {
        let a = at(pts, n - i);
        let l = hyp(a, b);
        if l > 1e-12 {
            ti = Some(Pt::new((b.x - a.x) / l, (b.y - a.y) / l));
        }
        i += 1;
    }
    let to = start_tangent(pts);
    let Some(ti) = ti else { return to };
    if ti.x * to.x + ti.y * to.y < (25.0 * DEG).cos() {
        return to;
    }
    let (x, y) = (ti.x + to.x, ti.y + to.y);
    let l = x.hypot(y);
    if l > 1e-12 { Pt::new(x / l, y / l) } else { to }
}

/// `holders(pt, loops)`: how many of the closed `loops` contain the point.
pub fn holders(pt: Pt, loops: &[LLoop]) -> usize {
    loops.iter().filter(|lp| lp.closed && inside(pt, &lp.pts)).count()
}

/// `scrapNormal(t, sgn, depth)`: unit normal on the scrap side at a point where a loop of area sign `sgn` runs along tangent `t`.
pub fn scrap_normal(t: Pt, sgn: f64, depth: f64) -> Pt {
    let l = Pt::new(-t.y, t.x);
    let k = (if depth % 2.0 == 0.0 { -1.0 } else { 1.0 }) * (if sgn >= 0.0 { 1.0 } else { -1.0 });
    Pt::new(l.x * k, l.y * k)
}

/// `leadPoints(p, t, n, kind, len, out, tol)`: a lead meeting the loop at `p` (tangent `t`, scrap-side normal `n`): points in
/// travel order. `kind` 'arc': a quarter circle of radius `len` tangent to the path at p; 'line': a straight run of `len` that
/// meets the path at 45°. `out` false → the points before p (p not included); true → the points after p.
pub fn lead_points(p: Pt, t: Pt, n: Pt, kind: &str, len: f64, out: bool, tol: f64) -> Vec<Pt> {
    if !(len > 0.0) || (kind != "arc" && kind != "line") {
        return Vec::new();
    }
    if kind == "line" {
        let c = FRAC_1_SQRT_2;
        return if out {
            vec![Pt::new(p.x + (t.x + n.x) * c * len, p.y + (t.y + n.y) * c * len)]
        } else {
            vec![Pt::new(p.x + (-t.x + n.x) * c * len, p.y + (-t.y + n.y) * c * len)]
        };
    }
    let steps = 2f64.max((FRAC_PI_2 / (2.0 * (-1f64).max(1f64.min(1.0 - tol.min(len) / len)).acos())).ceil());
    let (cx, cy) = (p.x + n.x * len, p.y + n.y * len);
    let mut pts = Vec::new();
    // C + len·(−n cosθ + t sinθ): θ = 0 is p, increasing θ runs along t
    let mut k = if out { 1.0 } else { 0.0 };
    while if out { k <= steps } else { k < steps } {
        let th = (if out { k } else { k - steps }) * FRAC_PI_2 / steps;
        pts.push(Pt::new(cx + len * (-n.x * th.cos() + t.x * th.sin()), cy + len * (-n.y * th.cos() + t.y * th.sin())));
        k += 1.0;
    }
    pts
}

/// `crossesLoops(pts, loops, at, skip, adjacent)`: true when the polyline `pts` crosses any edge of `loops` anywhere but within
/// `skip` of the point `at` where it joins (and, with `adjacent`, off the edges that end at `at`).
pub fn crosses_loops(pts: &[Pt], loops: &[LLoop], p_at: Pt, skip: f64, adjacent: bool) -> bool {
    let boxes: Vec<Box2> = loops.iter().map(|l| bounds(&l.pts)).collect();
    for i in 0..pts.len().saturating_sub(1) {
        let (a, b) = (at(pts, i), at(pts, i + 1));
        let (x0, x1, y0, y1) = (a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
        for (li, lp) in loops.iter().enumerate() {
            let q = &lp.pts;
            let bb = at_box(&boxes, li);
            if bb.x1 < x0 - 1e-9 || bb.x0 > x1 + 1e-9 || bb.y1 < y0 - 1e-9 || bb.y0 > y1 + 1e-9 {
                continue;
            }
            let m = if lp.closed { q.len() } else { q.len().saturating_sub(1) };
            for j in 0..m {
                let (c, d) = (at(q, j), at(q, (j + 1) % q.len()));
                if adjacent && (hyp(p_at, c) <= 1e-9 || hyp(p_at, d) <= 1e-9) {
                    continue; // the outline's own two edges at the join
                }
                let (rx, ry, sx, sy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
                let den = rx * sy - ry * sx;
                if den.abs() < 1e-14 {
                    continue;
                }
                let u = ((c.x - a.x) * sy - (c.y - a.y) * sx) / den;
                let v = ((c.x - a.x) * ry - (c.y - a.y) * rx) / den;
                if u < -1e-9 || u > 1.0 + 1e-9 || v < -1e-9 || v > 1.0 + 1e-9 {
                    continue;
                }
                if (a.x + rx * u - p_at.x).hypot(a.y + ry * u - p_at.y) <= skip {
                    continue;
                }
                return true;
            }
        }
    }
    false
}

// ---- MW.186: offsetting closed polygons (kerf, offset fill) and the places of tabs ----

#[derive(Debug, Clone, Copy)]
struct Seg {
    a: Pt,
    b: Pt,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}
fn seg_of(a: Pt, b: Pt) -> Seg {
    Seg { a, b, x0: a.x.min(b.x), x1: a.x.max(b.x), y0: a.y.min(b.y), y1: a.y.max(b.y) }
}
fn edges_of(loops: &[Vec<Pt>]) -> Vec<Seg> {
    let mut out = Vec::new();
    for pl in loops {
        for i in 0..pl.len() {
            let (a, b) = (at(pl, i), at(pl, (i + 1) % pl.len()));
            if hyp(a, b) > SAME {
                out.push(seg_of(a, b));
            }
        }
    }
    out
}
/// Pairs (i < j) of segments whose boxes touch: swept along x, so far-apart segments are never compared. `f` returns false to stop.
fn near_pairs(segs: &[Seg], mut f: impl FnMut(usize, usize) -> bool) {
    let mut by: Vec<usize> = (0..segs.len()).collect();
    by.sort_by(|&i, &j| {
        let (a, b) = (segs.get(i).map(|s| s.x0).unwrap_or(0.0), segs.get(j).map(|s| s.x0).unwrap_or(0.0));
        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
    });
    for p in 0..by.len() {
        let Some(sa) = by.get(p).and_then(|&i| segs.get(i)) else { continue };
        for q in p + 1..by.len() {
            let Some(sb) = by.get(q).and_then(|&i| segs.get(i)) else { continue };
            if sb.x0 > sa.x1 + SAME {
                break;
            }
            if sb.y0 > sa.y1 + SAME || sa.y0 > sb.y1 + SAME {
                continue;
            }
            if !f(at_us(&by, p), at_us(&by, q)) {
                return;
            }
        }
    }
}
fn at_us(v: &[usize], i: usize) -> usize {
    v.get(i).copied().unwrap_or(0)
}
fn seg(segs: &[Seg], i: usize) -> Seg {
    segs.get(i).copied().unwrap_or_else(|| seg_of(Pt::default(), Pt::default()))
}

/// `loopsCross(loops)`: do any two edges of these closed polygons cross (not merely touch end to end)?
pub fn loops_cross(loops: &[Vec<Pt>]) -> bool {
    let segs = edges_of(loops);
    let mut found = false;
    near_pairs(&segs, |i, j| {
        let (sa, sb) = (seg(&segs, i), seg(&segs, j));
        let (rx, ry, sx, sy) = (sa.b.x - sa.a.x, sa.b.y - sa.a.y, sb.b.x - sb.a.x, sb.b.y - sb.a.y);
        let den = rx * sy - ry * sx;
        if den.abs() < 1e-14 {
            return true;
        }
        let t = ((sb.a.x - sa.a.x) * sy - (sb.a.y - sa.a.y) * sx) / den;
        let u = ((sb.a.x - sa.a.x) * ry - (sb.a.y - sa.a.y) * rx) / den;
        if t > 1e-9 && t < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9 {
            found = true;
            return false;
        }
        true
    });
    found
}

/// One directed piece of an offset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub a: Pt,
    pub b: Pt,
}

/// The raw offset of one polygon, `d` to its left: each edge moved over, and a rounded join where the path turns right.
fn raw_offset(pl: &[Pt], d: f64, tol: f64, out: &mut Vec<Piece>) {
    let pts: Vec<Pt> = pl.iter().enumerate().filter(|(i, p)| hyp(**p, at(pl, (i + 1) % pl.len())) > SAME).map(|(_, p)| *p).collect();
    let n = pts.len();
    if n < 2 {
        return;
    }
    let dir: Vec<Pt> = (0..n)
        .map(|i| {
            let (a, b) = (at(&pts, i), at(&pts, (i + 1) % n));
            let l = hyp(a, b);
            Pt::new((b.x - a.x) / l, (b.y - a.y) / l)
        })
        .collect();
    let half = (d / (d + tol)).acos();
    let push = |out: &mut Vec<Piece>, a: Pt, b: Pt| {
        if hyp(a, b) > SAME {
            out.push(Piece { a, b });
        }
    };
    let starts: Vec<Pt> = (0..n).map(|i| Pt::new(at(&pts, i).x - at(&dir, i).y * d, at(&pts, i).y + at(&dir, i).x * d)).collect();
    for i in 0..n {
        let j = (i + 1) % n;
        let (u, v, p) = (at(&dir, i), at(&dir, j), at(&pts, j));
        let end = Pt::new(p.x - u.y * d, p.y + u.x * d);
        push(out, at(&starts, i), end);
        let turn = (u.x * v.y - u.y * v.x).atan2(u.x * v.x + u.y * v.y);
        if turn >= -1e-12 {
            continue; // turning left (or straight on): the moved edges cross by themselves
        }
        let k = 1f64.max((-turn / (2.0 * half)).ceil());
        let step = turn / k;
        let r = d / (step / 2.0).cos();
        let a0 = u.x.atan2(-u.y);
        let mut cur = end;
        let mut q = 0.0;
        while q < k {
            let a = a0 + step * (q + 0.5);
            let next = Pt::new(p.x + r * a.cos(), p.y + r * a.sin());
            push(out, cur, next);
            cur = next;
            q += 1.0;
        }
        push(out, cur, at(&starts, j));
    }
}

fn split_pieces(raw: &[Piece]) -> Vec<Piece> {
    let segs: Vec<Seg> = raw.iter().map(|p| seg_of(p.a, p.b)).collect();
    // cuts of each segment: (t, point)
    let mut cuts: Vec<Vec<(f64, Pt)>> = vec![Vec::new(); segs.len()];
    near_pairs(&segs, |i, j| {
        let (sa, sb) = (seg(&segs, i), seg(&segs, j));
        let (rx, ry, sx, sy) = (sa.b.x - sa.a.x, sa.b.y - sa.a.y, sb.b.x - sb.a.x, sb.b.y - sb.a.y);
        let den = rx * sy - ry * sx;
        let (la, lb) = (rx.hypot(ry), sx.hypot(sy));
        let (qx, qy) = (sb.a.x - sa.a.x, sb.a.y - sa.a.y);
        if den.abs() <= 1e-10 * la * lb {
            // parallel: when they lie on one line, cut each where the other ends
            if (qx * ry - qy * rx).abs() / la > SAME {
                return true;
            }
            for q in [sb.a, sb.b] {
                let t = ((q.x - sa.a.x) * rx + (q.y - sa.a.y) * ry) / (la * la);
                if t > 0.0 && t < 1.0 {
                    if let Some(c) = cuts.get_mut(i) {
                        c.push((t, q));
                    }
                }
            }
            for q in [sa.a, sa.b] {
                let t = ((q.x - sb.a.x) * sx + (q.y - sb.a.y) * sy) / (lb * lb);
                if t > 0.0 && t < 1.0 {
                    if let Some(c) = cuts.get_mut(j) {
                        c.push((t, q));
                    }
                }
            }
            return true;
        }
        let t = (qx * sy - qy * sx) / den;
        let u = (qx * ry - qy * rx) / den;
        let (ea, eb) = (SAME / la, SAME / lb);
        if t < -ea || t > 1.0 + ea || u < -eb || u > 1.0 + eb {
            return true;
        }
        let p = Pt::new(sa.a.x + rx * t, sa.a.y + ry * t);
        if let Some(c) = cuts.get_mut(i) {
            c.push((t, p));
        }
        if let Some(c) = cuts.get_mut(j) {
            c.push((u, p));
        }
        true
    });
    let mut out = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let mut cur = s.a;
        let mut list = cuts.get(i).cloned().unwrap_or_default();
        list.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, p) in list {
            if hyp(cur, p) <= SAME || hyp(p, s.b) <= SAME {
                continue;
            }
            out.push(Piece { a: cur, b: p });
            cur = p;
        }
        out.push(Piece { a: cur, b: s.b });
    }
    out
}

struct Node {
    x: f64,
    y: f64,
    out: Vec<usize>,
}
#[derive(Clone, Copy)]
struct Link {
    a: Pt,
    b: Pt,
    from: usize,
    to: usize,
}

/// Directed pieces joined end to start into closed polygons; where several leave one point the sharpest left turn wins. A way
/// that leads nowhere is left out: the walk steps back from it.
fn chain_pieces(pieces: &[Piece]) -> Vec<Vec<Pt>> {
    let g = 1e-4;
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut node = |p: Pt, nodes: &mut Vec<Node>| -> usize {
        let (cx, cy) = (round(p.x / g) as i64, round(p.y / g) as i64);
        for i in -1..=1i64 {
            for j in -1..=1i64 {
                if let Some(list) = cells.get(&(cx + i, cy + j)) {
                    for &k in list {
                        if let Some(nd) = nodes.get(k) {
                            if (nd.x - p.x).hypot(nd.y - p.y) <= 4e-5 {
                                return k;
                            }
                        }
                    }
                }
            }
        }
        cells.entry((cx, cy)).or_default().push(nodes.len());
        nodes.push(Node { x: p.x, y: p.y, out: Vec::new() });
        nodes.len() - 1
    };
    let mut list: Vec<Link> = Vec::new();
    for p in pieces {
        let from = node(p.a, &mut nodes);
        let to = node(p.b, &mut nodes);
        if from != to {
            if let Some(nd) = nodes.get_mut(from) {
                nd.out.push(list.len());
            }
            list.push(Link { a: p.a, b: p.b, from, to });
        }
    }
    let mut used = vec![false; list.len()];
    let mut loops: Vec<Vec<Pt>> = Vec::new();
    let mut atn: Vec<i64> = vec![-1; nodes.len()];
    let turn = |p: &Link, q: &Link| {
        let (ux, uy, vx, vy) = (p.b.x - p.a.x, p.b.y - p.a.y, q.b.x - q.a.x, q.b.y - q.a.y);
        (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
    };
    let lk = |i: usize| list.get(i).copied().unwrap_or(Link { a: Pt::default(), b: Pt::default(), from: 0, to: 0 });
    for first in 0..list.len() {
        if used.get(first).copied().unwrap_or(true) {
            continue;
        }
        if let Some(u) = used.get_mut(first) {
            *u = true;
        }
        let mut path = vec![first];
        if let Some(a) = atn.get_mut(lk(first).from) {
            *a = 0;
        }
        while let Some(&last) = path.last() {
            let cur = lk(last);
            let start = atn.get(cur.to).copied().unwrap_or(-1);
            if start >= 0 {
                // back at a point of the way: that stretch is a loop
                let tail = path.split_off((start as usize).min(path.len()));
                for &k in &tail {
                    if let Some(a) = atn.get_mut(lk(k).from) {
                        *a = -1;
                    }
                }
                loops.push(tail.iter().map(|&k| lk(k).a).collect());
                continue;
            }
            let (mut best, mut bt): (Option<usize>, f64) = (None, f64::NEG_INFINITY);
            for &k in nodes.get(cur.to).map(|n| n.out.as_slice()).unwrap_or(&[]) {
                if used.get(k).copied().unwrap_or(true) {
                    continue;
                }
                let t = turn(&cur, &lk(k));
                if t > bt {
                    bt = t;
                    best = Some(k);
                }
            }
            let Some(best) = best else {
                if let Some(a) = atn.get_mut(cur.from) {
                    *a = -1;
                }
                path.pop();
                continue;
            };
            if let Some(u) = used.get_mut(best) {
                *u = true;
            }
            if let Some(a) = atn.get_mut(cur.to) {
                *a = path.len() as i64;
            }
            path.push(best);
        }
    }
    loops
}

/// Drop repeated points and points in the middle of a straight run.
fn tidy(pts: &[Pt]) -> Vec<Pt> {
    let n0 = pts.len();
    let mut out: Vec<Pt> = pts.iter().enumerate().filter(|(i, p)| hyp(**p, at(pts, (i + 1) % n0)) > SAME).map(|(_, p)| *p).collect();
    let mut i = 0;
    while i < out.len() && out.len() > 3 {
        let n = out.len();
        let (a, p, b) = (at(&out, (i + n - 1) % n), at(&out, i), at(&out, (i + 1) % n));
        let (ux, uy, vx, vy) = (p.x - a.x, p.y - a.y, b.x - p.x, b.y - p.y);
        if ux * vx + uy * vy > 0.0 && (ux * vy - uy * vx).abs() <= 1e-9 * ux.hypot(uy) * vx.hypot(vy) {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// `offsetLoops(loops, d, { tol, bothSides, meter })`: the region of closed polygons offset by `d`: d > 0 shrinks it, d < 0 grows
/// it; outer corners that grow are rounded (within `tol`, default 0.005), inner ones end in a point. The polygons must run with the
/// region on their LEFT (see [`left_region`]); crossing ones need `both_sides`. `meter` is the caller's work counter. → polygons
/// of the result, region on the left; empty when nothing is left.
pub fn offset_loops(loops: &[Vec<Pt>], d: f64, tol: f64, both_sides: bool, meter: Option<&mut f64>) -> Vec<Vec<Pt>> {
    let src: Vec<Vec<Pt>> = loops.iter().filter(|p| p.len() >= 3).cloned().collect();
    let a = d.abs();
    let grow = d < 0.0;
    if src.is_empty() {
        return Vec::new();
    }
    if !(a > SAME) {
        return src;
    }
    let mut raw = Vec::new();
    for pl in &src {
        let way: Vec<Pt> = if grow { pl.iter().rev().copied().collect() } else { pl.clone() };
        raw_offset(&way, a, tol, &mut raw);
        if both_sides {
            let rev: Vec<Pt> = way.iter().rev().copied().collect();
            raw_offset(&rev, a, tol, &mut raw);
        }
    }
    let edges = edges_of(&src);
    let min = a - 1e-7;
    let min2 = min * min;
    let mut kept: Vec<Piece> = Vec::new();
    let split = split_pieces(&raw);
    if let Some(m) = meter {
        *m += (split.len() * edges.len() + raw.len() * 20) as f64; // what a step costs, for the caller's limit
    }
    for p in &split {
        let (x, y) = ((p.a.x + p.b.x) / 2.0, (p.a.y + p.b.y) / 2.0);
        let (mut ok, mut in_reg) = (true, false);
        for e in &edges {
            if (e.a.y > y) != (e.b.y > y) && x < (e.b.x - e.a.x) * (y - e.a.y) / (e.b.y - e.a.y) + e.a.x {
                in_reg = !in_reg;
            }
            if x < e.x0 - min || x > e.x1 + min || y < e.y0 - min || y > e.y1 + min {
                continue;
            }
            let (dx, dy) = (e.b.x - e.a.x, e.b.y - e.a.y);
            let t = 0f64.max(1f64.min(((x - e.a.x) * dx + (y - e.a.y) * dy) / (dx * dx + dy * dy)));
            let (qx, qy) = (x - e.a.x - dx * t, y - e.a.y - dy * t);
            if qx * qx + qy * qy < min2 {
                ok = false;
                break;
            }
        }
        if ok && in_reg != grow {
            kept.push(*p);
        }
    }
    // pieces that lie on each other: the same way twice is one piece, opposite ways is a width of nothing
    let r = |v: f64| round(v * 1e5) as i64;
    let id = |p: Pt, q: Pt| (r(p.x), r(p.y), r(q.x), r(q.y));
    let mut index: HashMap<(i64, i64, i64, i64), usize> = HashMap::new();
    let mut order: Vec<Option<Piece>> = Vec::new();
    for p in &kept {
        let back = id(p.b, p.a);
        if let Some(k) = index.remove(&back) {
            if let Some(slot) = order.get_mut(k) {
                *slot = None;
            }
            continue;
        }
        let key = id(p.a, p.b);
        match index.get(&key) {
            Some(&k) => {
                if let Some(slot) = order.get_mut(k) {
                    *slot = Some(*p);
                }
            }
            None => {
                index.insert(key, order.len());
                order.push(Some(*p));
            }
        }
    }
    let pieces: Vec<Piece> = order.into_iter().flatten().collect();
    let out: Vec<Vec<Pt>> = chain_pieces(&pieces).iter().map(|l| tidy(l)).filter(|p| p.len() >= 3 && area(p).abs() > 1e-8).collect();
    if grow { out.into_iter().map(|p| p.into_iter().rev().collect()).collect() } else { out }
}

fn flip(p: &[Pt]) -> Vec<Pt> {
    p.iter().rev().copied().collect()
}

/// `leftRegion(loops)`: closed polygons turned so the even-odd region is on the left of each: outlines anticlockwise, holes
/// clockwise.
pub fn left_region(loops: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let d = depths(loops);
    loops.iter().enumerate().map(|(i, p)| if (at_us(&d, i) % 2 == 0) == (area(p) > 0.0) { p.clone() } else { flip(p) }).collect()
}

/// One part of [`region_parts`].
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub loops: Vec<Vec<Pt>>,
    pub both_sides: bool,
}

/// `regionParts(loops)`: the closed shapes of a fill split into parts that never meet when they shrink: each outline with the
/// holes directly in it. Crossing shapes stay one part (`both_sides`).
pub fn region_parts(loops: &[Vec<Pt>]) -> Vec<Part> {
    let src: Vec<Vec<Pt>> = loops.iter().filter(|p| p.len() >= 3).cloned().collect();
    if src.is_empty() {
        return Vec::new();
    }
    if loops_cross(&src) {
        return vec![Part { loops: src, both_sides: true }];
    }
    let d = depths(&src);
    let sizes: Vec<f64> = src.iter().map(|p| area(p).abs()).collect();
    let turned: Vec<Vec<Pt>> =
        src.iter().enumerate().map(|(i, p)| if (at_us(&d, i) % 2 == 0) == (area(p) > 0.0) { p.clone() } else { flip(p) }).collect();
    // parts keep the order of their outline's index (a Map of integer keys is walked in insertion order: ascending here)
    let mut parts: Vec<(usize, Part)> = Vec::new();
    for (i, t) in turned.iter().enumerate() {
        if at_us(&d, i) % 2 == 0 {
            parts.push((i, Part { loops: vec![t.clone()], both_sides: false }));
        }
    }
    for (i, p) in src.iter().enumerate() {
        if at_us(&d, i) % 2 == 0 {
            continue;
        }
        let (a, b) = (at(p, 0), at(p, 1));
        let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let mut best: Option<usize> = None;
        for (k, _) in &parts {
            let kk = *k;
            if at_us(&d, kk) + 1 == at_us(&d, i)
                && at(&sizes, kk) > at(&sizes, i)
                && inside(mid, src.get(kk).map(|v| v.as_slice()).unwrap_or(&[]))
                && best.is_none_or(|bst| at(&sizes, kk) < at(&sizes, bst))
            {
                best = Some(kk);
            }
        }
        if let Some(bk) = best {
            if let Some((_, part)) = parts.iter_mut().find(|(k, _)| *k == bk) {
                part.loops.push(turned.get(i).cloned().unwrap_or_default());
            }
        }
    }
    parts.into_iter().map(|(_, p)| p).collect()
}

/// A corner of [`corners`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub x: f64,
    pub y: f64,
    /// Radians.
    pub turn: f64,
}

/// `corners(pts, deg)`: the vertices of a closed polygon where it turns by more than `deg` degrees (default 30).
pub fn corners(pts: &[Pt], deg: f64) -> Vec<Corner> {
    let p = tidy(pts);
    let n = p.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b, c) = (at(&p, (i + n - 1) % n), at(&p, i), at(&p, (i + 1) % n));
        let turn =
            ((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)).atan2((b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y)).abs();
        if turn > deg * DEG {
            out.push(Corner { x: b.x, y: b.y, turn });
        }
    }
    out
}

/// `alongLoop(pts, at)`: how far along the closed polygon (from `pts[0]`) its point nearest `at` lies.
pub fn along_loop(pts: &[Pt], p_at: Pt) -> f64 {
    let Some(near) = nearest_on_loop(pts, p_at) else { return f64::NAN };
    let mut s = 0.0;
    for i in 0..near.i {
        s += hyp(at(pts, i), at(pts, i + 1));
    }
    let (a, b) = (at(pts, near.i), at(pts, (near.i + 1) % pts.len()));
    s + near.t * hyp(a, b)
}

/// `pointAlong(pts, s)`: the point `s` along the closed polygon from `pts[0]` (s is wrapped to its length).
pub fn point_along(pts: &[Pt], s: f64) -> Pt {
    let total = length(pts, true);
    let mut left = ((s % total) + total) % total;
    for i in 0..pts.len() {
        let (a, b) = (at(pts, i), at(pts, (i + 1) % pts.len()));
        let l = hyp(a, b);
        if l > 0.0 && left <= l {
            return Pt::new(a.x + (b.x - a.x) * left / l, a.y + (b.y - a.y) * left / l);
        }
        left -= l;
    }
    let p = at(pts, 0);
    Pt::new(p.x, p.y)
}

/// A blocked range of [`free_place`]: open range from `s − before` to `s + after`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blocked {
    pub s: f64,
    pub before: f64,
    pub after: f64,
}

/// `freePlace(want, L, blocked)`: the place nearest `want` on a loop of length `l` that is not inside any blocked range; `None`
/// when the whole loop is blocked.
pub fn free_place(want: f64, l: f64, blocked: &[Blocked]) -> Option<f64> {
    let wrap = |v: f64| ((v % l) + l) % l;
    let gap = |a: f64, b: f64| {
        let d = (wrap(a) - wrap(b)).abs();
        d.min(l - d)
    };
    let is_free = |v: f64| {
        blocked.iter().all(|q| {
            let a = wrap(v - q.s);
            !(a < q.after - 1e-9 || a > l - q.before + 1e-9)
        })
    };
    if is_free(want) {
        return Some(wrap(want));
    }
    let mut best: Option<f64> = None;
    for q in blocked {
        for v in [wrap(q.s - q.before), wrap(q.s + q.after)] {
            if is_free(v) && best.is_none_or(|b| gap(v, want) < gap(b, want)) {
                best = Some(v);
            }
        }
    }
    best
}
