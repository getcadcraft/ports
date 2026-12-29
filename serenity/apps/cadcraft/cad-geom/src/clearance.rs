//! clearance.js: the smallest gap between objects (MW.351; CadCraft 0.17.0).
//!
//! Our own geometry over the line and arc primitives `geom::prims` gives every object (polyline bulges, circles, ellipses and
//! splines already sampled, hatch boundaries, block contents transformed and nested; text, dimensions and attribute text as
//! their boxes, marked `boxed`): [`clearance_between`] (one pair, exact for lines and arcs), [`clearance_pairs`] (every pair
//! no farther apart than a gap, nearest first) and [`cloud_frame`] (a closed outline for a revision cloud round a pair). A grid
//! index on the boxes picks the candidates; no pair is compared blindly.

use std::collections::{HashMap, HashSet};

use cc_cad::entity::{Entity, Geo};
use cc_cad::js::{self, hypot, max, min, num_to_string};

use crate::geom::{Blocks, Bounds, K, Prim, prims};
use crate::jsmath::JsMath;
use crate::pick::{empty_bounds, prim_bounds, valid_bounds};

const TAU: f64 = std::f64::consts::PI * 2.0;
const TOUCH: f64 = 1e-9;

/// `norm(a)`: `a %= TAU; a < 0 ? a + TAU : a`.
fn norm(a: f64) -> f64 {
    let a = a % TAU;
    if a < 0.0 { a + TAU } else { a }
}

/// A point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}
fn dist(p: Pt, q: Pt) -> f64 {
    hypot(p.x - q.x, p.y - q.y)
}

fn on_arc(p: &Prim, x: f64, y: f64) -> bool {
    if p.full {
        return true;
    }
    let sweep = p.a1 - p.a0;
    if sweep >= TAU - 1e-12 {
        return true;
    }
    norm((y - p.cy).jatan2(x - p.cx) - p.a0) <= sweep + 1e-12
}
fn arc_end(p: &Prim, t: f64) -> Pt {
    let a = p.a0 + (p.a1 - p.a0) * t;
    Pt { x: p.cx + p.r * a.jcos(), y: p.cy + p.r * a.jsin() }
}

/// Closest point of segment `p` to `q`.
fn near_on_seg(p: &Prim, q: Pt) -> Pt {
    let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
    let l = dx * dx + dy * dy;
    let t = if l < 1e-30 { 0.0 } else { max(0.0, min(1.0, ((q.x - p.x1) * dx + (q.y - p.y1) * dy) / l)) };
    Pt { x: p.x1 + dx * t, y: p.y1 + dy * t }
}
/// Closest point of arc `p` to `q`.
fn near_on_arc(p: &Prim, q: Pt) -> Pt {
    let (vx, vy) = (q.x - p.cx, q.y - p.cy);
    let m = hypot(vx, vy);
    if m > 1e-15 && on_arc(p, q.x, q.y) {
        return Pt { x: p.cx + (vx / m) * p.r, y: p.cy + (vy / m) * p.r };
    }
    let (s, e) = (arc_end(p, 0.0), arc_end(p, 1.0));
    if p.full || m <= 1e-15 {
        return if m <= 1e-15 && !p.full { if dist(q, s) <= dist(q, e) { s } else { e } } else { Pt { x: p.cx + p.r, y: p.cy } };
    }
    if dist(q, s) <= dist(q, e) { s } else { e }
}
fn near(p: &Prim, q: Pt) -> Pt {
    if p.k == K::L { near_on_seg(p, q) } else { near_on_arc(p, q) }
}

fn seg_seg(a: &Prim, b: &Prim) -> Option<Pt> {
    let (rx, ry, sx, sy) = (a.x2 - a.x1, a.y2 - a.y1, b.x2 - b.x1, b.y2 - b.y1);
    let den = rx * sy - ry * sx;
    if den.abs() > 1e-18 {
        let t = ((b.x1 - a.x1) * sy - (b.y1 - a.y1) * sx) / den;
        let u = ((b.x1 - a.x1) * ry - (b.y1 - a.y1) * rx) / den;
        if t >= -1e-12 && t <= 1.0 + 1e-12 && u >= -1e-12 && u <= 1.0 + 1e-12 {
            return Some(Pt { x: a.x1 + rx * t, y: a.y1 + ry * t });
        }
    }
    None
}
/// Where a segment meets a circle's arc: a point, or `None`.
fn seg_arc_hit(s: &Prim, c: &Prim) -> Option<Pt> {
    let (dx, dy, fx, fy) = (s.x2 - s.x1, s.y2 - s.y1, s.x1 - c.cx, s.y1 - c.cy);
    let a = dx * dx + dy * dy;
    let b = 2.0 * (fx * dx + fy * dy);
    let cc = fx * fx + fy * fy - c.r * c.r;
    if a < 1e-30 {
        return None;
    }
    let d = b * b - 4.0 * a * cc;
    if d < 0.0 {
        return None;
    }
    let sq = d.sqrt();
    for t in [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] {
        if t < -1e-12 || t > 1.0 + 1e-12 {
            continue;
        }
        let (x, y) = (s.x1 + dx * t, s.y1 + dy * t);
        if on_arc(c, x, y) {
            return Some(Pt { x, y });
        }
    }
    None
}
fn arc_arc_hit(a: &Prim, b: &Prim) -> Option<Pt> {
    let (dx, dy) = (b.cx - a.cx, b.cy - a.cy);
    let d = hypot(dx, dy);
    if d < 1e-15 || d > a.r + b.r + 1e-12 || d < (a.r - b.r).abs() - 1e-12 {
        return None;
    }
    let x = (a.r * a.r - b.r * b.r + d * d) / (2.0 * d);
    let h2 = a.r * a.r - x * x;
    let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
    let (mx, my) = (a.cx + (dx * x) / d, a.cy + (dy * x) / d);
    for sg in [1.0, -1.0] {
        let (px, py) = (mx - (sg * dy * h) / d, my + (sg * dx * h) / d);
        if on_arc(a, px, py) && on_arc(b, px, py) {
            return Some(Pt { x: px, y: py });
        }
    }
    None
}

/// The nearest pair of points of two primitives: `d` and the points (`None` when nothing was found).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub d: f64,
    pub a: Option<Pt>,
    pub b: Option<Pt>,
}

/// `primDistance(p, q)`: nearest pair of points of two primitives (lines and arcs / circles).
pub fn prim_distance(p: &Prim, q: &Prim) -> Near {
    let hit = if p.k == K::L && q.k == K::L {
        seg_seg(p, q)
    } else if p.k == K::L {
        seg_arc_hit(p, q)
    } else if q.k == K::L {
        seg_arc_hit(q, p)
    } else {
        arc_arc_hit(p, q)
    };
    if let Some(h) = hit {
        return Near { d: 0.0, a: Some(h), b: Some(h) };
    }
    // no meeting: the nearest is at one of the stationary points: an end of either, or the foot of a centre on a line, or the
    // line of centres
    let mut cands: Vec<(Option<Pt>, Option<Pt>)> = Vec::new();
    let ends = |r: &Prim| -> Vec<Pt> {
        if r.k == K::L {
            vec![Pt { x: r.x1, y: r.y1 }, Pt { x: r.x2, y: r.y2 }]
        } else if r.full {
            Vec::new()
        } else {
            vec![arc_end(r, 0.0), arc_end(r, 1.0)]
        }
    };
    for e in ends(p) {
        cands.push((Some(e), None));
    }
    for e in ends(q) {
        cands.push((None, Some(e)));
    }
    if p.k == K::L && q.k == K::A {
        cands.push((Some(near_on_seg(p, Pt { x: q.cx, y: q.cy })), None));
    }
    if q.k == K::L && p.k == K::A {
        cands.push((None, Some(near_on_seg(q, Pt { x: p.cx, y: p.cy }))));
    }
    if p.k == K::A && q.k == K::A {
        let (dx, dy) = (q.cx - p.cx, q.cy - p.cy);
        let d = hypot(dx, dy);
        if d > 1e-15 {
            for s in [1.0, -1.0] {
                cands.push((Some(Pt { x: p.cx + (s * dx / d) * p.r, y: p.cy + (s * dy / d) * p.r }), None));
                cands.push((None, Some(Pt { x: q.cx - (s * dx / d) * q.r, y: q.cy - (s * dy / d) * q.r })));
            }
        } else {
            // concentric: the gap is the radii's difference everywhere both sweep
            cands.push((Some(Pt { x: p.cx + p.r, y: p.cy }), None));
        }
    }
    let mut best = Near { d: f64::INFINITY, a: None, b: None };
    for (pa, qb) in cands {
        let a = pa.filter(|pa| !(p.k == K::A && !on_arc(p, pa.x, pa.y)));
        let b = qb.filter(|qb| !(q.k == K::A && !on_arc(q, qb.x, qb.y)));
        if let Some(a) = a {
            let b2 = near(q, a);
            let d = dist(a, b2);
            if d < best.d {
                best = Near { d, a: Some(a), b: Some(b2) };
            }
        }
        if let Some(b) = b {
            let a2 = near(p, b);
            let d = dist(a2, b);
            if d < best.d {
                best = Near { d, a: Some(a2), b: Some(b) };
            }
        }
    }
    best
}

fn pbox(p: &Prim) -> Bounds {
    let mut b = empty_bounds();
    prim_bounds(p, &mut b);
    b
}
fn box_gap(a: &Bounds, b: &Bounds) -> f64 {
    hypot(max(0.0, max(a.min_x - b.max_x, b.min_x - a.max_x)), max(0.0, max(a.min_y - b.max_y, b.min_y - a.max_y)))
}

struct Shape {
    id: u64,
    items: Vec<(Prim, Bounds)>,
    bx: Bounds,
    by_box: bool,
}

/// An object as primitives with their boxes.
fn shape_of(e: &Entity, blocks: Option<&Blocks>) -> Shape {
    let ps = prims(e, blocks);
    let id = e.id.unwrap_or(0);
    let mut items = Vec::new();
    let mut bx = empty_bounds();
    let mut by_box = false;
    for p in ps {
        let b = pbox(&p);
        if !valid_bounds(&b) {
            continue;
        }
        if p.boxed {
            by_box = true;
        }
        bx.min_x = min(bx.min_x, b.min_x);
        bx.min_y = min(bx.min_y, b.min_y);
        bx.max_x = max(bx.max_x, b.max_x);
        bx.max_y = max(bx.max_y, b.max_y);
        items.push((p, b));
    }
    if items.is_empty()
        && let Geo::Point(q) = &e.geo
    {
        let b = Bounds { min_x: q.x, min_y: q.y, max_x: q.x, max_y: q.y };
        return Shape { id, items: vec![(Prim::l(q.x, q.y, q.x, q.y), b.clone())], bx: b, by_box: false };
    }
    Shape { id, items, bx, by_box }
}

fn between(sa: &Shape, sb: &Shape, cap: f64) -> Near {
    let mut best = Near { d: f64::INFINITY, a: None, b: None };
    for (px, bx) in &sa.items {
        if box_gap(bx, &sb.bx) >= min(best.d, cap) {
            continue;
        }
        for (py, by) in &sb.items {
            if box_gap(bx, by) >= min(best.d, cap) {
                continue;
            }
            let r = prim_distance(px, py);
            if r.d < best.d {
                best = r;
                if best.d <= TOUCH {
                    return best;
                }
            }
        }
    }
    best
}

fn rnd9(x: f64) -> f64 {
    js::round(x * 1e9) / 1e9
}
fn pt9(p: Option<Pt>) -> Pt {
    let p = p.unwrap_or(Pt { x: f64::NAN, y: f64::NAN });
    Pt { x: rnd9(p.x), y: rnd9(p.y) }
}

/// One measured pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub a: u64,
    pub b: u64,
    pub distance: f64,
    pub point_a: Pt,
    pub point_b: Pt,
    pub touching: bool,
    /// measured on a box (text, a dimension) rather than on geometry
    pub boxed: bool,
}

fn out(sa: &Shape, sb: &Shape, r: &Near) -> Pair {
    let d = if r.d <= TOUCH { 0.0 } else { rnd9(r.d) };
    Pair { a: sa.id, b: sb.id, distance: d, point_a: pt9(r.a), point_b: pt9(r.b), touching: d == 0.0, boxed: sa.by_box || sb.by_box }
}

/// `clearanceBetween(ea, eb, blocks)`: one pair; `None` when one has nothing to measure.
pub fn clearance_between(ea: &Entity, eb: &Entity, blocks: Option<&Blocks>) -> Option<Pair> {
    let (sa, sb) = (shape_of(ea, blocks), shape_of(eb, blocks));
    if sa.items.is_empty() || sb.items.is_empty() {
        return None;
    }
    Some(out(&sa, &sb, &between(&sa, &sb, f64::INFINITY)))
}

/// What `clearancePairs` found.
#[derive(Clone, Debug, PartialEq)]
pub struct Pairs {
    pub pairs: Vec<Pair>,
    pub looked_at: usize,
    pub truncated: bool,
    pub box_measured: Vec<u64>,
    pub candidates: usize,
}

fn grow(bb: &mut Bounds, b: &Bounds) {
    bb.min_x = min(bb.min_x, b.min_x);
    bb.min_y = min(bb.min_y, b.min_y);
    bb.max_x = max(bb.max_x, b.max_x);
    bb.max_y = max(bb.max_y, b.max_y);
}

/// `clearancePairs(A, B, { blocks, minGap, limit })`: every pair (a in A, b in B; or inside A when B is `None`) no farther
/// apart than `min_gap`, nearest first. Without `min_gap` the search widens until `limit` pairs are found or the drawing is
/// covered.
pub fn clearance_pairs(a_set: &[Entity], b_set: Option<&[Entity]>, blocks: Option<&Blocks>, min_gap: Option<f64>, limit: usize) -> Pairs {
    let sa: Vec<Shape> = a_set.iter().map(|e| shape_of(e, blocks)).filter(|s| !s.items.is_empty()).collect();
    let sb_own: Option<Vec<Shape>> = b_set.map(|b| b.iter().map(|e| shape_of(e, blocks)).filter(|s| !s.items.is_empty()).collect());
    let sb_all: &[Shape] = sb_own.as_deref().unwrap_or(&sa);
    let has_b = b_set.is_some();
    let looked_at = sa.len() + if has_b { sb_all.len() } else { 0 };
    let mut candidates = 0usize;
    let mut run = |t: f64| -> Vec<(usize, usize, Near)> {
        let mut all: Vec<(usize, usize, Near)> = Vec::new();
        // grid over the B boxes (cell about t, or the typical size when t is 0)
        let mut bb = empty_bounds();
        for s in sb_all {
            grow(&mut bb, &s.bx);
        }
        if !valid_bounds(&bb) {
            return all;
        }
        let avg = sb_all.iter().fold(0.0, |n, s| n + max(s.bx.max_x - s.bx.min_x, s.bx.max_y - s.bx.min_y)) / sb_all.len() as f64;
        let span = max(max(bb.max_x - bb.min_x, bb.max_y - bb.min_y), 1e-9);
        let cell = max(max(max(t, avg), span / 512.0), 1e-9);
        let mut grid: HashMap<String, Vec<usize>> = HashMap::new();
        let mut big: Vec<usize> = Vec::new();
        let key = |i: f64, j: f64| format!("{},{}", num_to_string(i), num_to_string(j));
        for (idx, s) in sb_all.iter().enumerate() {
            let i0 = ((s.bx.min_x - t) / cell).floor();
            let i1 = ((s.bx.max_x + t) / cell).floor();
            let j0 = ((s.bx.min_y - t) / cell).floor();
            let j1 = ((s.bx.max_y + t) / cell).floor();
            if (i1 - i0 + 1.0) * (j1 - j0 + 1.0) > 400.0 {
                big.push(idx);
                continue;
            }
            let mut i = i0;
            while i <= i1 {
                let mut j = j0;
                while j <= j1 {
                    grid.entry(key(i, j)).or_default().push(idx);
                    j += 1.0;
                }
                i += 1.0;
            }
        }
        for (ia, a) in sa.iter().enumerate() {
            let mut seen: Vec<usize> = Vec::new();
            let mut in_seen: HashSet<usize> = HashSet::new();
            for &i in &big {
                if in_seen.insert(i) {
                    seen.push(i);
                }
            }
            let i0 = (a.bx.min_x / cell).floor();
            let i1 = (a.bx.max_x / cell).floor();
            let j0 = (a.bx.min_y / cell).floor();
            let j1 = (a.bx.max_y / cell).floor();
            if (i1 - i0 + 1.0) * (j1 - j0 + 1.0) > 4000.0 {
                for i in 0..sb_all.len() {
                    if in_seen.insert(i) {
                        seen.push(i);
                    }
                }
            } else {
                let mut i = i0;
                while i <= i1 {
                    let mut j = j0;
                    while j <= j1 {
                        for &idx in grid.get(&key(i, j)).map_or(&[][..], Vec::as_slice) {
                            if in_seen.insert(idx) {
                                seen.push(idx);
                            }
                        }
                        j += 1.0;
                    }
                    i += 1.0;
                }
            }
            for ib in seen {
                let Some(b) = sb_all.get(ib) else { continue };
                if b.id == a.id {
                    continue;
                }
                if !has_b && ib <= ia {
                    continue; // inside one set: each pair once
                }
                if box_gap(&a.bx, &b.bx) > t {
                    continue;
                }
                candidates += 1;
                let r = between(a, b, t);
                if r.d <= t + 1e-12 && r.a.is_some() {
                    all.push((ia, ib, r));
                }
            }
        }
        all
    };
    let mut found;
    if let Some(g) = min_gap {
        found = run(max(0.0, g));
    } else {
        let mut bb = empty_bounds();
        for s in sa.iter().chain(sb_all.iter()) {
            grow(&mut bb, &s.bx);
        }
        let diag = if valid_bounds(&bb) { hypot(bb.max_x - bb.min_x, bb.max_y - bb.min_y) } else { 0.0 };
        let mut t = max(diag / max(1.0, looked_at as f64).sqrt(), diag * 1e-6);
        found = run(t);
        while found.len() < limit && t < diag * 1.000_000_1 {
            t *= 2.0;
            found = run(t);
        }
    }
    // the unordered pair of two sets that share objects is one pair
    let id_of = |sh: &[Shape], i: usize| sh.get(i).map_or(0, |s| s.id);
    found.sort_by(|p, q| {
        p.2.d
            .partial_cmp(&q.2.d)
            .filter(|o| o.is_ne())
            .unwrap_or_else(|| id_of(&sa, p.0).cmp(&id_of(&sa, q.0)).then_with(|| id_of(sb_all, p.1).cmp(&id_of(sb_all, q.1))))
    });
    let mut seen_pair: HashSet<(u64, u64)> = HashSet::new();
    let mut res: Vec<(usize, usize, Near)> = Vec::new();
    for (a, b, r) in found {
        let (ia, ib) = (id_of(&sa, a), id_of(sb_all, b));
        if seen_pair.insert((ia.min(ib), ia.max(ib))) {
            res.push((a, b, r));
        }
    }
    let truncated = res.len() > limit;
    let mut boxed: Vec<u64> = Vec::new();
    let mut note = |id: u64| {
        if !boxed.contains(&id) {
            boxed.push(id);
        }
    };
    let mut pairs = Vec::new();
    for (a, b, r) in res.into_iter().take(limit) {
        if let (Some(a), Some(b)) = (sa.get(a), sb_all.get(b)) {
            if a.by_box {
                note(a.id);
            }
            if b.by_box {
                note(b.id);
            }
            pairs.push(out(a, b, &r));
        }
    }
    for s in sa.iter().chain(sb_all.iter()) {
        if s.by_box {
            note(s.id);
        }
    }
    boxed.sort_unstable();
    Pairs { pairs, looked_at, truncated, box_measured: boxed, candidates }
}

/// `cloudFrame(pa, pb, minHalf)`: a closed outline (a square) of half-size `h` round the middle of two points, big enough to
/// hold both.
pub fn cloud_frame(pa: Pt, pb: Pt, min_half: f64) -> [Pt; 4] {
    let (cx, cy) = ((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
    let h = max(min_half, hypot(pa.x - pb.x, pa.y - pb.y) / 2.0 * 1.5);
    [Pt { x: cx - h, y: cy - h }, Pt { x: cx + h, y: cy - h }, Pt { x: cx + h, y: cy + h }, Pt { x: cx - h, y: cy + h }]
}
