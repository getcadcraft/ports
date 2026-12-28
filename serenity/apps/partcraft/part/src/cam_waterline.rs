//! cam-waterline.js (0.17.0): the pure parts of PartCraft's 3D waterline finishing (DOM-free): the grid of tip heights, the
//! outlines at a height, the steep pieces, how loops of one height go on into the next, and the heights cut. The operation
//! `opWaterline` itself needs the operation context and the path recorder and is not ported here.
//!
//! A drop cutter ([`CutDropper`]) tells the lowest height the tool tip may have over a point.

use crate::cam_finish::CutDropper;
use crate::js;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
const DEG: f64 = std::f64::consts::PI / 180.0;

/// `epsOf(tol)`.
pub fn eps_of(tol: f64) -> f64 {
    js::max(1e-4, tol / 4.0)
}

fn at(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}
fn pt(v: &[P2], k: usize) -> P2 {
    v.get(k).copied().unwrap_or([f64::NAN, f64::NAN])
}

/// The tip heights at the nodes of a grid over the model.
#[derive(Clone, Debug)]
pub struct TipGrid {
    pub nx: usize,
    pub ny: usize,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
    pub c: f64,
}

/// A loop or a line of points.
#[derive(Clone, Debug)]
pub struct Outline {
    pub pts: Vec<P2>,
    pub closed: bool,
}

/// `outlineGrid(dr, model, cell)`: the tip heights at the nodes of a grid over the model's box (`min`, `max`); `cell` None is
/// `dr.R / 4`.
pub fn outline_grid(dr: &dyn CutDropper, min: [f64; 3], max: [f64; 3], cell: Option<f64>) -> TipGrid {
    let w = max[0] - min[0];
    let h = max[1] - min[1];
    let mut c = js::max(0.02, cell.unwrap_or(dr.r() / 4.0));
    while (w / c + 1.0) * (h / c + 1.0) > 1e6 {
        c *= 1.25;
    }
    let nx = js::max(1.0, (w / c - 1e-9).ceil()) as usize;
    let ny = js::max(1.0, (h / c - 1e-9).ceil()) as usize;
    // the outer nodes sit a hair inside the box so that a point on the model's rim still finds the surface under it
    let e = js::min(js::min(1e-6, w / 4.0), h / 4.0);
    let x: Vec<f64> = (0..=nx).map(|i| min[0] + e + ((w - 2.0 * e) * i as f64) / nx as f64).collect();
    let y: Vec<f64> = (0..=ny).map(|j| min[1] + e + ((h - 2.0 * e) * j as f64) / ny as f64).collect();
    let mut z = vec![0.0; (nx + 1) * (ny + 1)];
    for j in 0..=ny {
        for i in 0..=nx {
            if let Some(s) = z.get_mut(j * (nx + 1) + i) {
                *s = dr.tip(at(&x, i), at(&y, j));
            }
        }
    }
    TipGrid { nx, ny, c: js::max(w / nx as f64, h / ny as f64), x, y, z }
}

/// `bisect(high, a, b, near)`: halve a to b (a at or below the level, b above it) until they are within `near`; the low-side point.
fn bisect(high: &dyn Fn(P2) -> bool, a: P2, b: P2, near: f64) -> P2 {
    let (mut lo, mut hi) = (a, b);
    let mut k = 0;
    while k < 30 && js::hypot2(hi[0] - lo[0], hi[1] - lo[1]) > near {
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        if high(m) {
            hi = m;
        } else {
            lo = m;
        }
        k += 1;
    }
    lo
}

/// Insertion-ordered map of the crossings (a JS `Map`).
struct Ordered {
    order: Vec<usize>,
    to: HashMap<usize, usize>,
}

/// `levelOutlines(dr, grid, z, {tol})`: the outlines at height z, directed with the higher side on the left, closed or ending
/// at the grid's edge.
pub fn level_outlines(dr: &dyn CutDropper, grid: &TipGrid, z: f64, tol: f64) -> Vec<Outline> {
    let (nx, ny) = (grid.nx, grid.ny);
    let w = nx + 1;
    let eps = eps_of(tol);
    let lim = z + eps;
    let high = |p: P2| dr.tip(p[0], p[1]) > lim;
    let mut next = Ordered { order: Vec::new(), to: HashMap::new() };
    let mut into: HashSet<usize> = HashSet::new();
    let mut crossing: HashMap<usize, P2> = HashMap::new();
    let node = |i: usize, j: usize| at(&grid.z, j * w + i) > lim;
    let mut cross = |key: usize, i0: usize, j0: usize, i1: usize, j1: usize| {
        if crossing.contains_key(&key) {
            return;
        }
        let a = [at(&grid.x, i0), at(&grid.y, j0)];
        let b = [at(&grid.x, i1), at(&grid.y, j1)];
        let p = if node(i0, j0) { bisect(&high, b, a, tol / 8.0) } else { bisect(&high, a, b, tol / 8.0) };
        crossing.insert(key, p);
    };
    for j in 0..ny {
        for i in 0..nx {
            let v = [node(i, j), node(i + 1, j), node(i + 1, j + 1), node(i, j + 1)];
            if v[0] == v[1] && v[1] == v[2] && v[2] == v[3] {
                continue;
            }
            let keys = [2 * (j * w + i), 2 * (j * w + i + 1) + 1, 2 * ((j + 1) * w + i), 2 * (j * w + i) + 1];
            let ends = [[i, j, i + 1, j], [i + 1, j, i + 1, j + 1], [i, j + 1, i + 1, j + 1], [i, j, i, j + 1]];
            // round the cell counter-clockwise: each crossing either leaves the high side or enters it
            let mut xs: Vec<(usize, bool)> = Vec::new();
            for e in 0..4 {
                if v[e] != v[(e + 1) % 4] {
                    cross(keys[e], ends[e][0], ends[e][1], ends[e][2], ends[e][3]);
                    xs.push((keys[e], v[e]));
                }
            }
            let centre_high =
                xs.len() == 4 && high([(at(&grid.x, i) + at(&grid.x, i + 1)) / 2.0, (at(&grid.y, j) + at(&grid.y, j + 1)) / 2.0]);
            for (k, x) in xs.iter().enumerate() {
                if !x.1 {
                    continue;
                }
                let step = if xs.len() == 4 && !centre_high { xs.len() - 1 } else { 1 };
                let Some(to) = xs.get((k + step) % xs.len()) else { continue };
                if !next.to.contains_key(&x.0) {
                    next.order.push(x.0);
                }
                next.to.insert(x.0, to.0);
                into.insert(to.0);
            }
        }
    }
    let mut chains: Vec<(Vec<usize>, bool)> = Vec::new();
    let mut done: HashSet<usize> = HashSet::new();
    let mut walk = |start: usize, done: &mut HashSet<usize>| -> (Vec<usize>, bool) {
        let mut keys = Vec::new();
        let mut k = Some(start);
        while let Some(c) = k {
            if done.contains(&c) {
                break;
            }
            done.insert(c);
            keys.push(c);
            k = next.to.get(&c).copied();
        }
        (keys, k == Some(start))
    };
    for &k in &next.order {
        if !into.contains(&k) {
            chains.push(walk(k, &mut done));
        }
    }
    for &k in &next.order {
        if !done.contains(&k) {
            chains.push(walk(k, &mut done));
        }
    }
    let mut out = Vec::new();
    for (keys, closed) in chains {
        let all: Vec<P2> = keys.iter().map(|k| crossing.get(k).copied().unwrap_or([f64::NAN, f64::NAN])).collect();
        let mut pts: Vec<P2> = all
            .iter()
            .enumerate()
            .filter(|(i, p)| *i == 0 || js::hypot2(p[0] - pt(&all, i - 1)[0], p[1] - pt(&all, i - 1)[1]) > tol / 8.0)
            .map(|(_, p)| *p)
            .collect();
        if closed && pts.len() > 1 {
            let (f, l) = (pt(&pts, 0), pt(&pts, pts.len() - 1));
            if js::hypot2(f[0] - l[0], f[1] - l[1]) <= tol / 8.0 {
                pts.pop();
            }
        }
        if pts.len() < 2 || (closed && pts.len() < 3) {
            continue;
        }
        pts = refine(&high, &pts, closed, tol);
        if length_of(&pts, closed) < grid.c / 2.0 {
            continue;
        }
        out.push(Outline { pts, closed });
    }
    out
}

fn refine_rec(high: &dyn Fn(P2) -> bool, a: P2, b: P2, depth: usize, tol: f64, out: &mut Vec<P2>) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = js::hypot2(dx, dy);
    if depth >= 8 || l <= 2.0 * tol {
        return;
    }
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let n = [-dy / l, dx / l];
    let above = high(m);
    let s = if above { -l / 2.0 } else { l / 2.0 };
    let far = [m[0] + n[0] * s, m[1] + n[1] * s];
    if high(far) == above {
        return;
    }
    let p = if above { bisect(high, far, m, tol / 8.0) } else { bisect(high, m, far, tol / 8.0) };
    if js::hypot2(p[0] - m[0], p[1] - m[1]) <= tol / 2.0 {
        return;
    }
    refine_rec(high, a, p, depth + 1, tol, out);
    out.push(p);
    refine_rec(high, p, b, depth + 1, tol, out);
}

/// `refine(high, pts, closed, tol)`: put points on chords that stray from the outline.
fn refine(high: &dyn Fn(P2) -> bool, pts: &[P2], closed: bool, tol: f64) -> Vec<P2> {
    let mut out = Vec::new();
    let n = if closed { pts.len() } else { pts.len() - 1 };
    for k in 0..n {
        out.push(pt(pts, k));
        refine_rec(high, pt(pts, k), pt(pts, (k + 1) % pts.len()), 0, tol, &mut out);
    }
    if !closed {
        out.push(pt(pts, pts.len() - 1));
    }
    out
}

/// `lengthOf(pts, closed)`.
pub fn length_of(pts: &[P2], closed: bool) -> f64 {
    let mut s = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            let q = pt(pts, i - 1);
            s += js::hypot2(p[0] - q[0], p[1] - q[1]);
        } else if closed {
            let q = pt(pts, pts.len() - 1);
            s += js::hypot2(p[0] - q[0], p[1] - q[1]);
        }
    }
    s
}

/// `distSeg(p, a, b)`: the distance from p to the segment a-b.
pub fn dist_seg(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let u = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    js::hypot2(p[0] - a[0] - dx * u, p[1] - a[1] - dy * u)
}

/// `thin(pts, closed, eps)`: drop points within eps of the chord (Douglas-Peucker), open lines and closed loops.
pub fn thin(pts: &[P2], closed: bool, eps: f64) -> Vec<P2> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    if closed {
        let (mut far, mut d) = (0usize, 0.0);
        let f = pt(pts, 0);
        for (i, p) in pts.iter().enumerate() {
            let q = js::hypot2(p[0] - f[0], p[1] - f[1]);
            if q > d {
                d = q;
                far = i;
            }
        }
        let mut a = thin(pts.get(..=far).unwrap_or(&[]), false, eps);
        a.pop();
        let mut tail: Vec<P2> = pts.get(far..).unwrap_or(&[]).to_vec();
        tail.push(f);
        let mut b = thin(&tail, false, eps);
        b.pop();
        a.extend(b);
        return a;
    }
    let mut keep = vec![false; pts.len()];
    if let Some(f) = keep.first_mut() {
        *f = true;
    }
    if let Some(l) = keep.last_mut() {
        *l = true;
    }
    let mut todo = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (mut best, mut hit) = (eps, None);
        for k in a + 1..b {
            let d = dist_seg(pt(pts, k), pt(pts, a), pt(pts, b));
            if d > best {
                best = d;
                hit = Some(k);
            }
        }
        if let Some(k) = hit {
            if let Some(s) = keep.get_mut(k) {
                *s = true;
            }
            todo.push((a, k));
            todo.push((k, b));
        }
    }
    pts.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// `steepPieces(dr, loop, limit, tol, cell)`: only the pieces of a loop where the tip's own surface is at least `limit` degrees
/// from level (0 = all of it).
pub fn steep_pieces(dr: &dyn CutDropper, lp: &Outline, limit: f64, tol: f64, cell: f64) -> Vec<Outline> {
    if !(limit > 0.0) {
        return vec![lp.clone()];
    }
    let (pts, closed) = (&lp.pts, lp.closed);
    let n = pts.len();
    let d = js::min(cell / 2.0, js::max(0.03, 3.0 * tol));
    let min = js::tan(js::min(limit, 89.9) * DEG) - 1e-3;
    let steep: Vec<bool> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let a = pt(pts, if closed { (i + n - 1) % n } else { i.saturating_sub(1) });
            let b = pt(pts, if closed { (i + 1) % n } else { js::min(n as f64 - 1.0, (i + 1) as f64) as usize });
            let hl = js::hypot2(b[0] - a[0], b[1] - a[1]);
            let l = if hl == 0.0 { 1.0 } else { hl };
            let (nx, ny) = (-(b[1] - a[1]) / l, (b[0] - a[0]) / l);
            let up = dr.tip(p[0] + nx * d, p[1] + ny * d);
            let down = dr.tip(p[0] - nx * d, p[1] - ny * d);
            (up - down) / (2.0 * d) >= min
        })
        .collect();
    let sb = |k: usize| steep.get(k).copied().unwrap_or(false);
    // one odd point among steep ones does not break the loop
    let keep: Vec<bool> =
        steep.iter().enumerate().map(|(i, s)| *s || ((closed || (i > 0 && i + 1 < n)) && sb((i + n - 1) % n) && sb((i + 1) % n))).collect();
    if keep.iter().all(|k| *k) {
        return vec![lp.clone()];
    }
    let start = if closed { keep.iter().position(|k| !*k).unwrap_or(0) } else { 0 };
    let mut out = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    let end = |run: &mut Vec<P2>, out: &mut Vec<Outline>| {
        if run.len() > 1 && length_of(run, false) >= cell / 2.0 {
            out.push(Outline { pts: run.clone(), closed: false });
        }
        run.clear();
    };
    for k in 0..n {
        let i = (start + k) % n;
        if keep.get(i).copied().unwrap_or(false) {
            run.push(pt(pts, i));
        } else {
            end(&mut run, &mut out);
        }
    }
    end(&mut run, &mut out);
    out
}

/// `areaSign(pts)`: the way round a loop (+1 anticlockwise, -1 clockwise, 0 flat).
pub fn area_sign(pts: &[P2]) -> f64 {
    let mut s = 0.0;
    for (i, p) in pts.iter().enumerate() {
        let q = pt(pts, (i + 1) % pts.len());
        s += p[0] * q[1] - q[0] * p[1];
    }
    js::sign(s)
}

/// `arcParam(pts, closed, from)`: a loop by the share of the way round.
#[derive(Clone, Debug)]
pub struct ArcParam {
    pub length: f64,
    pub shares: Vec<f64>,
    s: Vec<f64>,
    list: Vec<P2>,
}

/// `arcParam(pts, closed, from)`.
pub fn arc_param(pts: &[P2], closed: bool, from: usize) -> ArcParam {
    let n = pts.len();
    let list: Vec<P2> = if closed { (0..=n).map(|k| pt(pts, (from + k) % n)).collect() } else { pts.to_vec() };
    let mut s = vec![0.0];
    for i in 1..list.len() {
        let (a, b) = (pt(&list, i), pt(&list, i - 1));
        s.push(at(&s, i - 1) + js::hypot2(a[0] - b[0], a[1] - b[1]));
    }
    let last = s.last().copied().unwrap_or(0.0);
    let l = if last == 0.0 || last.is_nan() { 1.0 } else { last };
    ArcParam { length: l, shares: s.iter().map(|v| v / l).collect(), s, list }
}

impl ArcParam {
    /// `point(u)`.
    pub fn point(&self, u: f64) -> P2 {
        let want = js::max(0.0, js::min(1.0, u)) * self.length;
        let (mut lo, mut hi) = (0usize, self.s.len().saturating_sub(1));
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if at(&self.s, m) <= want {
                lo = m;
            } else {
                hi = m;
            }
        }
        let d = at(&self.s, hi) - at(&self.s, lo);
        let q = (want - at(&self.s, lo)) / if d == 0.0 { 1.0 } else { d };
        let (a, b) = (pt(&self.list, lo), pt(&self.list, hi));
        [a[0] + (b[0] - a[0]) * q, a[1] + (b[1] - a[1]) * q]
    }
}

/// A loop as `relate` looks at it.
#[derive(Clone, Debug)]
pub struct RLoop {
    pub pts: Vec<P2>,
    pub closed: bool,
    pub sense: f64,
}

/// `samples(loop)`: up to 48 points spread evenly along a loop.
fn samples(lp: &RLoop) -> Vec<P2> {
    let a = arc_param(&lp.pts, lp.closed, 0);
    (0..48).map(|k| a.point((k as f64 + 0.5) / 48.0)).collect()
}

/// `distTo(p, loop)`.
fn dist_to(p: P2, lp: &RLoop) -> f64 {
    let n = if lp.closed { lp.pts.len() } else { lp.pts.len().saturating_sub(1) };
    let mut best = f64::INFINITY;
    for i in 0..n {
        best = js::min(best, dist_seg(p, pt(&lp.pts, i), pt(&lp.pts, (i + 1) % lp.pts.len())));
    }
    best
}

/// One group of loops of two heights that go on into each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub up: Vec<usize>,
    pub down: Vec<usize>,
}

/// `relate(upper, lower, reach)`: which loops of one height go on as which of the next: every sample point of a loop goes to the
/// nearest loop of the other height that turns the same way; a pair is related when a fifth of either one's points chose the other.
pub fn relate(upper: &[RLoop], lower: &[RLoop], reach: f64) -> Vec<Group> {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let vote = |from: &[RLoop], to: &[RLoop], swap: bool, pairs: &mut Vec<(usize, usize)>| {
        for (i, a) in from.iter().enumerate() {
            let mut count: Vec<(usize, f64)> = Vec::new();
            for p in samples(a) {
                let (mut best, mut pick) = (reach, None);
                for (j, b) in to.iter().enumerate() {
                    if a.closed && b.closed && a.sense != b.sense {
                        continue;
                    }
                    let d = dist_to(p, b);
                    if d <= best {
                        best = d;
                        pick = Some(j);
                    }
                }
                if let Some(j) = pick {
                    match count.iter_mut().find(|c| c.0 == j) {
                        Some(c) => c.1 += 1.0,
                        None => count.push((j, 1.0)),
                    }
                }
            }
            for (j, c) in count {
                if c >= 48.0 / 5.0 {
                    let key = if swap { (j, i) } else { (i, j) };
                    if !pairs.contains(&key) {
                        pairs.push(key);
                    }
                }
            }
        }
    };
    vote(upper, lower, false, &mut pairs);
    vote(lower, upper, true, &mut pairs);
    let mut groups: Vec<Group> = Vec::new();
    for (i, j) in pairs {
        let hit: Vec<usize> = groups.iter().enumerate().filter(|(_, g)| g.up.contains(&i) || g.down.contains(&j)).map(|(k, _)| k).collect();
        let mut g = Group { up: vec![i], down: vec![j] };
        let mut remove: Vec<usize> = Vec::new();
        for &h in &hit {
            if let Some(o) = groups.get(h) {
                for v in &o.up {
                    if !g.up.contains(v) {
                        g.up.push(*v);
                    }
                }
                for v in &o.down {
                    if !g.down.contains(v) {
                        g.down.push(*v);
                    }
                }
            }
            remove.push(h);
        }
        for h in remove.into_iter().rev() {
            groups.remove(h);
        }
        groups.push(g);
    }
    groups
}

/// `cutHeights(model, top, bottom, step, leave)`: the heights cut, top down: every step, and every flat floor of the model so
/// that each wall ends on its floor. `positions` is flat xyz, `indices` triples.
pub fn cut_heights(positions: &[f64], indices: &[u32], top: f64, bottom: f64, step: f64, leave: f64) -> Vec<f64> {
    let mut floors: Vec<(f64, f64)> = Vec::new();
    let mut keys: HashMap<i64, usize> = HashMap::new();
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize * 3, tri[1] as usize * 3, tri[2] as usize * 3);
        let p = |k: usize| at(positions, k);
        if (p(a + 2) - p(b + 2)).abs() > 1e-4 || (p(a + 2) - p(c + 2)).abs() > 1e-4 {
            continue;
        }
        let area = ((p(b) - p(a)) * (p(c + 1) - p(a + 1)) - (p(c) - p(a)) * (p(b + 1) - p(a + 1))) / 2.0;
        if !(area > 0.0) {
            continue; // facing up only
        }
        let key = js::round(p(a + 2) * 1e3) as i64;
        let slot = *keys.entry(key).or_insert_with(|| {
            floors.push((p(a + 2), 0.0));
            floors.len() - 1
        });
        if let Some(f) = floors.get_mut(slot) {
            f.1 += area;
        }
    }
    let mut big: Vec<(f64, f64)> = floors.into_iter().filter(|f| f.1 >= 1.0).collect();
    big.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    big.truncate(200);
    let mut stops: Vec<f64> = big.iter().map(|f| f.0 + leave).filter(|z| *z < top - 1e-3 && *z > bottom + 1e-3).collect();
    stops.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    stops.push(bottom);
    let mut out = Vec::new();
    let mut from = top;
    for to in stops {
        if !(from > to + 1e-9) {
            continue;
        }
        let n = js::max(1.0, ((from - to) / step - 1e-9).ceil());
        let mut i = 1.0;
        while i <= n {
            out.push(if i == n { to } else { from - ((from - to) * i) / n });
            i += 1.0;
        }
        from = to;
        if out.len() > 2000 {
            break;
        }
    }
    out
}
