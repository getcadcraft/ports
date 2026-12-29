//! floor-falls.js, the "heights you set" way (0.15 MW.152 follow-up, MW.1655 shaped slabs; the JavaScript 0.17.0
//! `app/floor-falls.js`): a finish whose thickness is given at the corners, at points and along fold lines, as a mesh of
//! triangles. Pure: no DOM, no model, plan millimetres. The drains way is in `arch_floor_falls.rs`.
//!
//!   check_heights(f, outline, openings, range) → Ok(HeightsClean) | Err(HeightsErr { key, what, n })
//!   edge_slope_corners(outline, edge, high, fall, least, limit) · edge_slope_arrow(outline, openings, edge, fall)
//!   clean_slope(s, n) · mode_of(f) · ref_point(points, outline, r)
//!   heights_build(outline, openings, falls) → HeightsBuild · slab_build · surface_z(b, p) · locate_z(b, p)
//!   heights_mesh(outline, openings, falls) → HeightsMesh · heights_at(falls, p, outline, openings)

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};

use serde_json::Value as J;

use crate::arch_floor_falls::{
    FALL_RANGE, LEAST_RANGE, ON, Ring, SAME, area2, bridge, corners, cross, dist, ear_clip, edges_of, in_ring, on_floor, seg_cross,
    seg_point, to_ring, turned,
};
use crate::js::{max, min, round};
use crate::jsv::{get, num, truthy};

pub const HEIGHTS_EDGE: f64 = 40.0;
pub const HEIGHTS_EDGE_IMPERIAL: f64 = 1.5 * 25.4;
pub const MAX_POINTS: usize = 60;
pub const MAX_LINES: usize = 80;
const APART: f64 = 25.0;
const DEFAULT_LEAST: f64 = 20.0;
const DEFAULT_LIMIT: f64 = 100.0;

type Pt = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct HPoint {
    pub p: Pt,
    pub h: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HLine {
    pub a: String,
    pub b: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Slope {
    pub edge: usize,
    pub fall: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HeightsClean {
    pub fall: f64,
    pub least: f64,
    pub limit: f64,
    pub grid: f64,
    pub edge: f64,
    pub points: Vec<HPoint>,
    /// one per corner; None = the edge height
    pub corners: Vec<Option<f64>>,
    pub lines: Vec<HLine>,
    pub slope: Option<Slope>,
}
/// `{ err: { key, what, n } }` of checkHeights.
#[derive(Clone, Debug, PartialEq)]
pub struct HeightsErr {
    pub key: &'static str,
    pub what: &'static str,
    pub n: usize,
}

fn bad(key: &'static str, what: &'static str, n: usize) -> HeightsErr {
    HeightsErr { key, what, n }
}
fn within(v: f64, r: [f64; 2]) -> bool {
    v.is_finite() && v >= r[0] - 1e-12 && v <= r[1] + 1e-12
}
fn pt_of(q: Option<&J>) -> Option<Pt> {
    match q {
        Some(J::Array(a)) if a.len() == 2 => match (&a[0], &a[1]) {
            (J::Number(x), J::Number(y)) => {
                let (x, y) = (x.as_f64()?, y.as_f64()?);
                (x.is_finite() && y.is_finite()).then_some([x, y])
            }
            _ => None,
        },
        _ => None,
    }
}
fn num_only(q: Option<&J>) -> Option<f64> {
    match q {
        Some(J::Number(n)) => n.as_f64().filter(|v| v.is_finite()),
        _ => None,
    }
}
/// `refIndex(r)`: `/^[pc]\d+$/` → (letter, number).
pub fn ref_index(r: &str) -> Option<(char, f64)> {
    let mut it = r.chars();
    let c = it.next()?;
    let rest = it.as_str();
    if (c == 'p' || c == 'c') && !rest.is_empty() && rest.chars().all(|d| d.is_ascii_digit()) {
        Some((c, rest.parse::<f64>().unwrap_or(f64::NAN)))
    } else {
        None
    }
}
fn at_index<T: Copy>(v: &[T], i: f64) -> Option<T> {
    if i >= 0.0 && i < v.len() as f64 { v.get(i as usize).copied() } else { None }
}
/// Where a reference sits.
pub fn ref_point(points: &[HPoint], outline: &[Pt], r: &str) -> Option<Pt> {
    let (c, i) = ref_index(r)?;
    if c == 'p' { points.get(if i < points.len() as f64 { i as usize } else { return None }).map(|q| q.p) } else { at_index(outline, i) }
}
fn line_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let (o1, o2, o3, o4) = (cross(a, b, c), cross(a, b, d), cross(c, d, a), cross(c, d, b));
    ((o1 > 1e-7 && o2 < -1e-7) || (o1 < -1e-7 && o2 > 1e-7)) && ((o3 > 1e-7 && o4 < -1e-7) || (o3 < -1e-7 && o4 > 1e-7))
}
/// `{ mode }` → "heights" or "drains".
pub fn mode_of(f: Option<&J>) -> &'static str {
    if f.and_then(|v| get(v, "mode")).and_then(J::as_str) == Some("heights") { "heights" } else { "drains" }
}
/// The slope record, when it still names an edge of a floor with `n` corners.
pub fn clean_slope(s: Option<&J>, n: usize) -> Option<Slope> {
    let s = s.filter(|v| truthy(Some(v)))?;
    let e = get(s, "edge")?.as_f64()?;
    let fall = num(get(s, "fall"));
    (e == e.trunc() && e >= 0.0 && e < n as f64 && fall > 0.0).then(|| Slope { edge: e as usize, fall })
}

/// The heights settings checked against the floor. `outline` None = no floor to check against (corner count from
/// `f.corners`); `range` = (lo, hi), MW.1655: a shaped slab, up or down from the slab's top.
pub fn check_heights(f: &J, outline: Option<&[Pt]>, openings: &[Vec<Pt>], range: Option<(f64, f64)>) -> Result<HeightsClean, HeightsErr> {
    if !truthy(Some(f)) || get(f, "mode").and_then(J::as_str) != Some("heights") {
        return Err(bad("model.err.heights.mode", "edge", 0));
    }
    let field = |k: &str, d: f64| match get(f, k) {
        None => d,
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    };
    let fall = field("fall", 1.0 / 80.0);
    let mut least = field("least", DEFAULT_LEAST);
    let limit = field("limit", DEFAULT_LIMIT);
    let grid = field("grid", 150.0);
    if range.is_none() && !within(least, LEAST_RANGE) {
        return Err(bad("model.err.falls.least", "edge", 0));
    }
    if range.is_none() && !within(limit, [1.0, 2000.0]) {
        return Err(bad("model.err.falls.limit", "edge", 0));
    }
    if let Some(r) = range {
        least = r.0;
    }
    let hi = range.map_or(2000.0, |r| r.1);
    let edge = num_only(get(f, "edge")).unwrap_or_else(|| max(HEIGHTS_EDGE, least));
    if !(edge >= least - 1e-9) || edge > hi {
        return Err(bad("model.err.heights.below", "edge", 0));
    }
    let empty: Vec<J> = Vec::new();
    let pts = match get(f, "points") {
        Some(J::Array(a)) => a,
        _ => &empty,
    };
    if pts.len() > MAX_POINTS {
        return Err(bad("model.err.heights.many", "point", 0));
    }
    let mut points: Vec<HPoint> = Vec::new();
    for (i, q) in pts.iter().enumerate() {
        let (Some(p), Some(h)) = (pt_of(get(q, "p")), num_only(get(q, "h"))) else {
            return Err(bad("model.err.heights.point", "point", i + 1));
        };
        if !(h >= least - 1e-9) || h > hi {
            return Err(bad("model.err.heights.below", "point", i + 1));
        }
        if let Some(o) = outline {
            if !on_floor(p, o, openings) {
                return Err(bad("model.err.heights.off", "point", i + 1));
            }
        }
        for j in 0..i {
            if dist(p, points[j].p) < APART {
                return Err(bad("model.err.heights.same", "point", i + 1));
            }
        }
        if let Some(o) = outline {
            if o.iter().any(|c| dist(*c, p) < APART) {
                return Err(bad("model.err.heights.same", "point", i + 1));
            }
        }
        points.push(HPoint { p, h });
    }
    let fc = match get(f, "corners") {
        Some(J::Array(a)) => Some(a),
        _ => None,
    };
    let n = match outline {
        Some(o) => o.len(),
        None => fc.map_or(0, Vec::len),
    };
    let mut corner_h: Vec<Option<f64>> = Vec::new();
    for i in 0..n {
        let h = fc.and_then(|a| a.get(i));
        match h {
            None | Some(J::Null) => corner_h.push(None),
            Some(v) => {
                let Some(hv) = num_only(Some(v)) else {
                    return Err(bad("model.err.heights.point", "corner", i + 1));
                };
                if hv > hi {
                    return Err(bad("model.err.heights.point", "corner", i + 1));
                }
                if !(hv >= least - 1e-9) {
                    return Err(bad("model.err.heights.below", "corner", i + 1));
                }
                corner_h.push(Some(hv));
            }
        }
    }
    let raw = match get(f, "lines") {
        Some(J::Array(a)) => a,
        _ => &empty,
    };
    if raw.len() > MAX_LINES {
        return Err(bad("model.err.heights.many", "line", 0));
    }
    let mut lines: Vec<HLine> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (i, l) in raw.iter().enumerate() {
        let (a, b) = (get(l, "a").and_then(J::as_str), get(l, "b").and_then(J::as_str));
        let bad_line = || bad("model.err.heights.line", "line", i + 1);
        let (Some(a), Some(b)) = (a, b) else { return Err(bad_line()) };
        let (Some(ia), Some(ib)) = (ref_index(a), ref_index(b)) else { return Err(bad_line()) };
        let (pa, pb) = match outline {
            Some(o) => (ref_point(&points, o, a), ref_point(&points, o, b)),
            None => (Some([0.0, 0.0]), Some([1.0, 1.0])),
        };
        let (Some(pa), Some(pb)) = (pa, pb) else { return Err(bad_line()) };
        if (ia.0 == 'c' && ia.1 >= n as f64) || (ib.0 == 'c' && ib.1 >= n as f64) {
            return Err(bad_line());
        }
        let mut ab = [a.to_string(), b.to_string()];
        ab.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
        let k = ab.join("-");
        if a == b || seen.contains(&k) || (outline.is_some() && dist(pa, pb) < APART) {
            return Err(bad_line());
        }
        seen.insert(k);
        lines.push(HLine { a: a.to_string(), b: b.to_string() });
    }
    if let Some(o) = outline {
        for i in 0..lines.len() {
            for j in 0..i {
                let refs: HashSet<&str> =
                    [lines[i].a.as_str(), lines[i].b.as_str(), lines[j].a.as_str(), lines[j].b.as_str()].into_iter().collect();
                if refs.len() < 4 {
                    continue;
                }
                let p = |r: &str| ref_point(&points, o, r).unwrap_or([f64::NAN, f64::NAN]);
                if line_cross(p(&lines[i].a), p(&lines[i].b), p(&lines[j].a), p(&lines[j].b)) {
                    return Err(bad("model.err.heights.cross", "line", i + 1));
                }
            }
        }
    }
    let slope = clean_slope(get(f, "slope"), n);
    Ok(HeightsClean { fall, least, limit, grid, edge, points, corners: corner_h, lines, slope })
}

/// `{ err: 'edge' | 'fall' | 'limit' | 'below', n }`, or the corner heights.
#[derive(Clone, Debug, PartialEq)]
pub enum SlopeCorners {
    Corners(Vec<f64>),
    Err { err: &'static str, n: usize },
}

/// The unit normal of edge i that points into the outline (either winding).
fn inward(outline: &[Pt], i: usize) -> Pt {
    let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
    let l = dist(a, b);
    let s = if area2(outline) > 0.0 { 1.0 } else { -1.0 };
    [-(b[1] - a[1]) / l * s, (b[0] - a[0]) / l * s]
}
/// A slope from one edge of the outline (edge i runs from corner i to corner i+1): every corner's height is `high` less
/// `fall` times its distance square to the line of that edge; a corner behind the line takes `high`.
pub fn edge_slope_corners(outline: &[Pt], edge_index: usize, high: f64, fall: f64, least: f64, limit: f64) -> SlopeCorners {
    let (Some(&a), Some(&b)) = (outline.get(edge_index), outline.get((edge_index + 1) % outline.len().max(1))) else {
        return SlopeCorners::Err { err: "edge", n: 0 };
    };
    if dist(a, b) < 1.0 {
        return SlopeCorners::Err { err: "edge", n: 0 };
    }
    if !(fall >= FALL_RANGE[0] - 1e-12 && fall <= FALL_RANGE[1] + 1e-12) {
        return SlopeCorners::Err { err: "fall", n: 0 };
    }
    if !high.is_finite() || high > limit + 1e-9 || high > 2000.0 {
        return SlopeCorners::Err { err: "limit", n: 0 };
    }
    if !(high >= least - 1e-9) {
        return SlopeCorners::Err { err: "below", n: 0 };
    }
    let n = inward(outline, edge_index);
    let mut out = Vec::new();
    for (i, c) in outline.iter().enumerate() {
        let d = (c[0] - a[0]) * n[0] + (c[1] - a[1]) * n[1];
        let h = round((high - fall * max(0.0, d)) * 1e6) / 1e6;
        if !(h >= least - 1e-9) {
            return SlopeCorners::Err { err: "below", n: i + 1 };
        }
        out.push(h);
    }
    SlopeCorners::Corners(out)
}
#[derive(Clone, Debug, PartialEq)]
pub struct SlopeArrow {
    pub at: Pt,
    pub dir: Pt,
    pub fall: f64,
    pub reach: f64,
    pub drain: i32,
}
/// The plan arrow of such a slope: square to the edge, down the fall, on the floor.
pub fn edge_slope_arrow(outline: &[Pt], openings: &[Vec<Pt>], edge_index: usize, fall: f64) -> Option<SlopeArrow> {
    let (&a, &b) = (outline.get(edge_index)?, outline.get((edge_index + 1) % outline.len().max(1))?);
    if dist(a, b) < 1.0 {
        return None;
    }
    let n = inward(outline, edge_index);
    let deep = outline.iter().fold(0.0, |m, c| max(m, (c[0] - a[0]) * n[0] + (c[1] - a[1]) * n[1]));
    for along in [0.5, 0.25, 0.75] {
        for out in [0.5, 0.25, 0.1] {
            let at = [a[0] + (b[0] - a[0]) * along + n[0] * deep * out, a[1] + (b[1] - a[1]) * along + n[1] * deep * out];
            if on_floor(at, outline, openings) {
                return Some(SlopeArrow { at, dir: n, fall, reach: max(deep, 600.0), drain: -1 });
            }
        }
    }
    None
}

// ------------------------------------------------------------------------------------------------ the triangle mesh
fn tkey(a: usize, b: usize) -> i64 {
    a as i64 * 10_000_000 + b as i64
}
fn fix_key(a: usize, b: usize) -> i64 {
    if a < b { a as i64 * 10_000_000 + b as i64 } else { b as i64 * 10_000_000 + a as i64 }
}

/// The 0.17 triangle mesh: like the drains way's, but `insert` answers the point's number, and edges a fold line lies on
/// are never flipped.
pub struct Tri {
    pub tris: Vec<[usize; 3]>,
    edge: HashMap<i64, usize>,
    fixed: HashSet<i64>,
}
impl Tri {
    fn new() -> Self {
        Tri { tris: Vec::new(), edge: HashMap::new(), fixed: HashSet::new() }
    }
    fn set(&mut self, t: usize, v: [usize; 3]) {
        if t >= self.tris.len() {
            self.tris.resize(t + 1, [0, 0, 0]);
        }
        self.tris[t] = v;
        for k in 0..3 {
            self.edge.insert(tkey(v[k], v[(k + 1) % 3]), t);
        }
    }
    fn unset(&mut self, t: usize) {
        if let Some(&v) = self.tris.get(t) {
            for k in 0..3 {
                self.edge.remove(&tkey(v[k], v[(k + 1) % 3]));
            }
        }
    }
    fn third(&self, t: usize, a: usize, b: usize) -> Option<usize> {
        self.tris.get(t)?.iter().find(|v| **v != a && **v != b).copied()
    }
    fn in_circle(p: &[Pt], a: usize, b: usize, c: usize, d: usize) -> bool {
        let (Some(&pa), Some(&pb), Some(&pc), Some(&pd)) = (p.get(a), p.get(b), p.get(c), p.get(d)) else {
            return false;
        };
        let (ax, ay, bx, by, cx, cy) = (pa[0] - pd[0], pa[1] - pd[1], pb[0] - pd[0], pb[1] - pd[1], pc[0] - pd[0], pc[1] - pd[1]);
        let (aa, bb, cc) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
        let det = ax * (by * cc - bb * cy) - ay * (bx * cc - bb * cx) + aa * (bx * cy - by * cx);
        det > 1e-9 * (aa + bb + cc) * (aa + bb + cc)
    }
    fn legalize(&mut self, p: &[Pt], stack: &mut Vec<(usize, usize)>) {
        let mut guard = 200_000;
        while !stack.is_empty() && guard > 0 {
            guard -= 1;
            let Some((a, b)) = stack.pop() else { break };
            let (t, u) = (self.edge.get(&tkey(a, b)).copied(), self.edge.get(&tkey(b, a)).copied());
            let (Some(t), Some(u)) = (t, u) else { continue };
            if !self.fixed.is_empty() && self.fixed.contains(&fix_key(a, b)) {
                continue;
            }
            let (Some(c), Some(d)) = (self.third(t, a, b), self.third(u, a, b)) else { continue };
            if !Self::in_circle(p, a, b, c, d) {
                continue;
            }
            let (Some(&p_a), Some(&p_d), Some(&p_b), Some(&p_c)) = (p.get(a), p.get(d), p.get(b), p.get(c)) else { continue };
            if cross(p_a, p_d, p_c) <= 1e-6 || cross(p_b, p_c, p_d) <= 1e-6 {
                continue;
            }
            self.unset(t);
            self.unset(u);
            self.set(t, [a, d, c]);
            self.set(u, [b, c, d]);
            stack.extend([(a, d), (d, b), (b, c), (c, a)]);
        }
    }
    /// Add a point: split the triangle (or the edge, and the triangle across it) it lands on. -1 when it is off the mesh.
    fn insert(&mut self, p: &mut Vec<Pt>, pt: Pt) -> isize {
        let mut best: isize = -1;
        let mut best_in = f64::NEG_INFINITY;
        for t in 0..self.tris.len() {
            let v = self.tris[t];
            let mut m = f64::INFINITY;
            for (i, j) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                let (Some(&pi), Some(&pj)) = (p.get(i), p.get(j)) else { continue };
                let d = dist(pi, pj);
                let d = if d != 0.0 { d } else { 1.0 };
                m = min(m, cross(pi, pj, pt) / d);
                if m < best_in {
                    break;
                }
            }
            if m > best_in {
                best_in = m;
                best = t as isize;
                if m > 0.02 {
                    break;
                }
            }
        }
        if best < 0 || best_in < -ON - 0.5 {
            return -1;
        }
        let best = best as usize;
        let v = self.tris[best];
        if let Some(&s) = v.iter().find(|&&i| p.get(i).is_some_and(|&q| dist(q, pt) < SAME)) {
            return s as isize;
        }
        p.push(pt);
        let n = p.len() - 1;
        let mut on: isize = -1;
        for k in 0..3 {
            let (pa, pb) = (p[v[k]], p[v[(k + 1) % 3]]);
            if dist(pt, seg_point(pt, pa, pb)) < 0.05 {
                on = k as isize;
            }
        }
        if on < 0 {
            let [a, b, c] = v;
            self.unset(best);
            self.set(best, [a, b, n]);
            let t = self.tris.len();
            self.set(t, [b, c, n]);
            let t = self.tris.len();
            self.set(t, [c, a, n]);
            self.legalize(p, &mut vec![(a, b), (b, c), (c, a)]);
            return n as isize;
        }
        let on = on as usize;
        let (a, b, c) = (v[on], v[(on + 1) % 3], v[(on + 2) % 3]);
        let u = self.edge.get(&tkey(b, a)).copied();
        self.unset(best);
        let d = u.and_then(|ui| self.third(ui, a, b));
        if let Some(ui) = u {
            self.unset(ui);
        }
        self.set(best, [a, n, c]);
        let t = self.tris.len();
        self.set(t, [n, b, c]);
        if let (Some(ui), Some(d)) = (u, d) {
            self.set(ui, [b, n, d]);
            let t = self.tris.len();
            self.set(t, [n, a, d]);
        }
        let mut stack = if d.is_none() { vec![(c, a), (b, c)] } else { vec![(c, a), (b, c), (a, d.unwrap_or(0)), (d.unwrap_or(0), b)] };
        self.legalize(p, &mut stack);
        n as isize
    }
    /// The directed edges with no triangle on the other side.
    pub fn rim(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for v in &self.tris {
            for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                if !self.edge.contains_key(&tkey(b, a)) {
                    out.push((a, b));
                }
            }
        }
        out
    }
    /// The triangles round vertex v, each as [v, p, q] anticlockwise.
    fn around(&self, v: usize) -> Vec<[usize; 3]> {
        self.tris
            .iter()
            .filter(|t| t.contains(&v))
            .filter_map(|t| {
                let k = t.iter().position(|x| *x == v)?;
                Some([v, t[(k + 1) % 3], t[(k + 2) % 3]])
            })
            .collect()
    }
    fn has(&self, a: usize, b: usize) -> bool {
        self.edge.contains_key(&tkey(a, b)) || self.edge.contains_key(&tkey(b, a))
    }
}

/// What heightsBuild answers.
pub struct HeightsBuild {
    pub p: Vec<Pt>,
    pub m: Tri,
    pub z: Vec<f64>,
    pub refs: Vec<Option<String>>,
    pub ox: f64,
    pub oy: f64,
    pub out: Vec<Pt>,
    pub holes: Vec<Vec<Pt>>,
    pub ridges: Vec<[usize; 2]>,
    pub ids: HashMap<String, isize>,
}

/// The height at point p (local coordinates) of the build, None when off its triangles.
pub fn locate_z(b: &HeightsBuild, p: Pt) -> Option<f64> {
    let mut best: isize = -1;
    let mut best_in = f64::NEG_INFINITY;
    for (t, &[a, bb, c]) in b.m.tris.iter().enumerate() {
        let area = cross(b.p[a], b.p[bb], b.p[c]);
        if area <= 0.0 {
            continue;
        }
        let m = min(min(cross(b.p[a], b.p[bb], p), cross(b.p[bb], b.p[c], p)), cross(b.p[c], b.p[a], p)) / area;
        if m > best_in {
            best_in = m;
            best = t as isize;
        }
    }
    if best < 0 {
        return None;
    }
    let [a, bb, c] = b.m.tris[best as usize];
    let area = cross(b.p[a], b.p[bb], b.p[c]);
    let wa = cross(p, b.p[bb], b.p[c]) / area;
    let wb = cross(b.p[a], p, b.p[c]) / area;
    let wc = 1.0 - wa - wb;
    Some(wa * b.z[a] + wb * b.z[bb] + wc * b.z[c])
}

struct Zs {
    z: Vec<Option<f64>>,
    refs: Vec<Option<String>>,
}
impl Zs {
    fn at(&self, i: usize) -> Option<f64> {
        self.z.get(i).copied().flatten()
    }
    fn set(&mut self, i: isize, z: f64, force: bool, r: Option<&str>) {
        if i < 0 {
            return;
        }
        let i = i as usize;
        if force || self.at(i).is_none() {
            if self.z.len() <= i {
                self.z.resize(i + 1, None);
            }
            self.z[i] = Some(z);
            if let Some(r) = r {
                if self.refs.len() <= i {
                    self.refs.resize(i + 1, None);
                }
                self.refs[i] = Some(r.to_string());
            }
        }
    }
}

/// Put the fold line a → b in as edges: walk from a, split every edge it crosses, fix the edges. false when it could not.
fn constrain(m: &mut Tri, p: &mut Vec<Pt>, a: usize, b: usize, z_along: &dyn Fn(Pt) -> f64, zs: &mut Zs) -> bool {
    let mut cur = a;
    let mut guard = 800;
    while cur != b && guard > 0 {
        guard -= 1;
        let mut moved = false;
        for [_, pp, q] in m.around(cur) {
            if pp == b || q == b {
                m.fixed.insert(fix_key(cur, b));
                cur = b;
                moved = true;
                break;
            }
            let mut through: Option<usize> = None;
            for w in [pp, q] {
                if dist(p[w], p[cur]) > SAME && dist(p[w], seg_point(p[w], p[cur], p[b])) < 0.3 {
                    through = Some(w);
                }
            }
            if let Some(t) = through {
                m.fixed.insert(fix_key(cur, t));
                cur = t;
                moved = true;
                break;
            }
            if cross(p[cur], p[pp], p[b]) > 1e-9 && cross(p[cur], p[q], p[b]) < -1e-9 {
                let r = [p[q][0] - p[pp][0], p[q][1] - p[pp][1]];
                let s = [p[b][0] - p[cur][0], p[b][1] - p[cur][1]];
                let den = r[0] * s[1] - r[1] * s[0];
                if den.abs() < 1e-12 {
                    continue;
                }
                let u = ((p[cur][0] - p[pp][0]) * s[1] - (p[cur][1] - p[pp][1]) * s[0]) / den;
                let x = [p[pp][0] + r[0] * u, p[pp][1] + r[1] * u];
                let k = m.insert(p, x);
                if k < 0 {
                    return false;
                }
                let zk = z_along(p[k as usize]);
                zs.set(k, zk, false, None);
                if !m.has(cur, k as usize) {
                    return false;
                }
                m.fixed.insert(fix_key(cur, k as usize));
                cur = k as usize;
                moved = true;
                break;
            }
        }
        if !moved {
            return false;
        }
    }
    cur == b
}

fn heights_build_in(outline: &[Pt], openings: &[Vec<Pt>], falls: &HeightsClean, no_holes: bool) -> Option<HeightsBuild> {
    if outline.len() < 3 {
        return None;
    }
    let ox = outline.iter().fold(f64::INFINITY, |m, q| min(m, q[0]));
    let oy = outline.iter().fold(f64::INFINITY, |m, q| min(m, q[1]));
    let loc = |q: Pt| [q[0] - ox, q[1] - oy];
    let holes_in: &[Vec<Pt>] = if no_holes { &[] } else { openings };
    let out = turned(&outline.iter().map(|q| loc(*q)).collect::<Vec<_>>(), true);
    let holes: Vec<Vec<Pt>> = holes_in.iter().map(|h| turned(&h.iter().map(|q| loc(*q)).collect::<Vec<_>>(), false)).collect();
    let edge_h = falls.edge;
    let corner_list: Vec<(Pt, f64, String)> = outline
        .iter()
        .enumerate()
        .map(|(i, q)| (loc(*q), falls.corners.get(i).copied().flatten().unwrap_or(edge_h), format!("c{i}")))
        .collect();
    let outer = if holes.is_empty() { None } else { heights_build_in(outline, &[], falls, true) };
    let mut p: Vec<Pt> = Vec::new();
    let add = |p: &mut Vec<Pt>, r: Vec<Pt>| -> Ring {
        r.iter()
            .map(|q| {
                p.push(*q);
                p.len() - 1
            })
            .collect()
    };
    let outer_idx = add(&mut p, corners(&out));
    let hole_idx: Vec<Ring> = holes.iter().map(|h| add(&mut p, corners(h))).collect();
    let bridged = bridge(&mut p, &outer_idx, &hole_idx);
    let first = ear_clip(&p, &bridged);
    let mut m = Tri::new();
    for v in &first {
        let t = m.tris.len();
        m.set(t, *v);
    }
    let mut stack: Vec<(usize, usize)> = first.iter().flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)]).collect();
    m.legalize(&p, &mut stack);
    let mut zs = Zs { z: Vec::new(), refs: Vec::new() };
    for (cp, ch, cr) in &corner_list {
        let k = m.insert(&mut p, *cp);
        zs.set(k, *ch, true, Some(cr));
    }
    for h in &holes {
        for q in h {
            let k = m.insert(&mut p, *q);
            if k >= 0 && zs.at(k as usize).is_none() {
                let z = match &outer {
                    Some(o) => locate_z(o, *q).unwrap_or(edge_h),
                    None => edge_h,
                };
                zs.set(k, z, false, None);
            }
        }
    }
    let mut ids: HashMap<String, isize> = HashMap::new();
    for (cp, _, cr) in &corner_list {
        let k = m.insert(&mut p, *cp);
        ids.insert(cr.clone(), k);
    }
    for (i, q) in falls.points.iter().enumerate() {
        let k = m.insert(&mut p, loc(q.p));
        ids.insert(format!("p{i}"), k);
        zs.set(k, q.h, true, Some(&format!("p{i}")));
    }
    let mut ridges: Vec<[usize; 2]> = Vec::new();
    let hole0: Vec<Vec<Pt>> = holes.iter().map(|h| turned(h, true)).collect();
    let ring_edges: Vec<(Pt, Pt)> = std::iter::once(&out).chain(holes.iter()).flat_map(|r| edges_of(r)).collect();
    let on_the_floor = |q: Pt| (in_ring(q, &out) || to_ring(q, &out) <= ON) && !hole0.iter().any(|h| in_ring(q, h) && to_ring(q, h) > ON);
    for l in &falls.lines {
        let (Some(&ia), Some(&ib)) = (ids.get(&l.a), ids.get(&l.b)) else { continue };
        if ia < 0 || ib < 0 {
            continue;
        }
        let (ia, ib) = (ia as usize, ib as usize);
        let (a, bp) = (p[ia], p[ib]);
        let (ha, hb) = (zs.at(ia).unwrap_or(edge_h), zs.at(ib).unwrap_or(edge_h));
        let len2 = (bp[0] - a[0]).powi(2) + (bp[1] - a[1]).powi(2);
        let t_of = move |q: Pt| max(0.0, min(1.0, ((q[0] - a[0]) * (bp[0] - a[0]) + (q[1] - a[1]) * (bp[1] - a[1])) / len2));
        let z_along = move |q: Pt| ha + (hb - ha) * t_of(q);
        let mut ts: Vec<f64> = vec![0.0, 1.0];
        for (c, d) in &ring_edges {
            if seg_cross(a, bp, *c, *d) {
                let r = [bp[0] - a[0], bp[1] - a[1]];
                let s = [d[0] - c[0], d[1] - c[1]];
                let den = r[0] * s[1] - r[1] * s[0];
                if den.abs() > 1e-12 {
                    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / den;
                    if t > 1e-6 && t < 1.0 - 1e-6 {
                        ts.push(t);
                    }
                }
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let at = move |t: f64| [a[0] + (bp[0] - a[0]) * t, a[1] + (bp[1] - a[1]) * t];
        for k in 0..ts.len().saturating_sub(1) {
            if ts[k + 1] - ts[k] < 1e-6 || dist(at(ts[k]), at(ts[k + 1])) < SAME {
                continue;
            }
            if !on_the_floor(at((ts[k] + ts[k + 1]) / 2.0)) {
                continue;
            }
            let mut end = |t: f64, m: &mut Tri, p: &mut Vec<Pt>, zs: &mut Zs| -> isize {
                if t == 0.0 {
                    return ia as isize;
                }
                if t == 1.0 {
                    return ib as isize;
                }
                let q = at(t);
                let j = m.insert(p, q);
                let base = if j >= 0 { p[j as usize] } else { q };
                zs.set(j, z_along(base), true, None);
                j
            };
            let j0 = end(ts[k], &mut m, &mut p, &mut zs);
            let j1 = end(ts[k + 1], &mut m, &mut p, &mut zs);
            if j0 < 0 || j1 < 0 || j0 == j1 {
                continue;
            }
            if constrain(&mut m, &mut p, j0 as usize, j1 as usize, &z_along, &mut zs) {
                ridges.push([j0 as usize, j1 as usize]);
            }
        }
    }
    let z: Vec<f64> = (0..p.len()).map(|i| zs.at(i).unwrap_or(edge_h)).collect();
    let mut refs = zs.refs;
    refs.resize(p.len(), None);
    Some(HeightsBuild { p, m, z, refs, ox, oy, out, holes: hole0, ridges, ids })
}

/// The triangles of the heights you set, in coordinates relative to the outline's lowest corner (None for fewer than
/// three corners, which the JavaScript has no answer for).
pub fn heights_build(outline: &[Pt], openings: &[Vec<Pt>], falls: &HeightsClean) -> Option<HeightsBuild> {
    heights_build_in(outline, openings, falls, false)
}
/// MW.1655: the same triangles for a shaped slab.
pub fn slab_build(outline: &[Pt], openings: &[Vec<Pt>], falls: &HeightsClean) -> Option<HeightsBuild> {
    heights_build(outline, openings, falls)
}
/// The height of a build at a world point (None off its triangles).
pub fn surface_z(b: &HeightsBuild, p: Pt) -> Option<f64> {
    locate_z(b, [p[0] - b.ox, p[1] - b.oy])
}
/// The height of the finish at p for heights you set (None when p is off the floor's mesh).
pub fn heights_at(falls: &HeightsClean, p: Pt, outline: &[Pt], openings: &[Vec<Pt>]) -> Option<f64> {
    let b = heights_build(outline, openings, falls)?;
    locate_z(&b, [p[0] - b.ox, p[1] - b.oy])
}

#[derive(Clone, Debug)]
pub struct HArrow {
    pub at: Pt,
    pub dir: Pt,
    pub fall: f64,
    pub reach: f64,
    pub drain: i32,
}
#[derive(Clone, Debug)]
pub struct HStats {
    pub at_drain: f64,
    pub thinnest: f64,
    pub thinnest_at: Pt,
    pub thinnest_ref: Option<String>,
    pub thickest: f64,
    pub thickest_at: Pt,
    pub thickest_ref: Option<String>,
    pub highest_at: Pt,
    pub volume: f64,
    pub area: f64,
}
#[derive(Clone, Debug)]
pub struct HeightsMesh {
    pub top_points: Vec<[f64; 3]>,
    pub top_tris: Vec<[usize; 3]>,
    pub closed_points: Vec<[f64; 3]>,
    pub closed_tris: Vec<[usize; 3]>,
    pub stats: HStats,
    pub ridges: Vec<[Pt; 2]>,
    pub arrows: Vec<HArrow>,
}

/// The finish's mesh for heights you set (the same shape the drains way's `falls_mesh` answers).
pub fn heights_mesh(outline: &[Pt], openings: &[Vec<Pt>], falls: &HeightsClean) -> Option<HeightsMesh> {
    let b = heights_build(outline, openings, falls)?;
    let (p, z, ox, oy) = (&b.p, &b.z, b.ox, b.oy);
    let back = |q: Pt| [q[0] + ox, q[1] + oy];
    let tris = b.m.tris.clone();
    let (mut volume, mut area) = (0.0, 0.0);
    for &[a, bb, c] in &tris {
        let s = cross(p[a], p[bb], p[c]) / 2.0;
        area += s;
        volume += s * (z[a] + z[bb] + z[c]) / 3.0;
    }
    let top: Vec<[f64; 3]> = p.iter().enumerate().map(|(i, q)| [q[0] + ox, q[1] + oy, z[i]]).collect();
    let n = top.len();
    let mut closed_points = top.clone();
    closed_points.extend(top.iter().map(|q| [q[0], q[1], 0.0]));
    let mut closed: Vec<[usize; 3]> = Vec::new();
    for &[a, bb, c] in &tris {
        closed.push([a, bb, c]);
        closed.push([n + a, n + c, n + bb]);
    }
    for (a, bb) in b.m.rim() {
        closed.push([n + a, n + bb, bb]);
        closed.push([n + a, bb, a]);
    }
    let mut used: Vec<usize> = Vec::new();
    for t in &tris {
        for &i in t {
            if !used.contains(&i) {
                used.push(i);
            }
        }
    }
    let (&first, rest) = used.split_first()?;
    let (mut lo, mut hi) = (first, first);
    for &i in std::iter::once(&first).chain(rest.iter()) {
        if z[i] < z[lo] {
            lo = i;
        }
        if z[i] > z[hi] {
            hi = i;
        }
    }
    struct A {
        a: f64,
        m: f64,
        at: Pt,
        dir: Pt,
    }
    let mut arrows: Vec<A> = Vec::new();
    for &[a, bb, c] in &tris {
        let aa = cross(p[a], p[bb], p[c]);
        if aa <= 0.0 {
            continue;
        }
        let gx = (z[a] * (p[bb][1] - p[c][1]) + z[bb] * (p[c][1] - p[a][1]) + z[c] * (p[a][1] - p[bb][1])) / aa;
        let gy = (z[a] * (p[c][0] - p[bb][0]) + z[bb] * (p[a][0] - p[c][0]) + z[c] * (p[bb][0] - p[a][0])) / aa;
        let m = gx.hypot(gy);
        let mm = if m != 0.0 { m } else { 1.0 };
        if m > 1.0 / 400.0 && aa / 2.0 > 0.02 * area {
            arrows.push(A {
                a: aa,
                m,
                at: [(p[a][0] + p[bb][0] + p[c][0]) / 3.0, (p[a][1] + p[bb][1] + p[c][1]) / 3.0],
                dir: [-gx / mm, -gy / mm],
            });
        }
    }
    arrows.sort_by(|x, y| y.a.partial_cmp(&x.a).unwrap_or(std::cmp::Ordering::Equal));
    arrows.truncate(12);
    let arrows = arrows.into_iter().map(|a| HArrow { at: back(a.at), dir: a.dir, fall: a.m, reach: a.a.sqrt(), drain: -1 }).collect();
    let stats = HStats {
        at_drain: z[lo],
        thinnest: z[lo],
        thinnest_at: back(p[lo]),
        thinnest_ref: b.refs.get(lo).cloned().flatten(),
        thickest: z[hi],
        thickest_at: back(p[hi]),
        thickest_ref: b.refs.get(hi).cloned().flatten(),
        highest_at: back(p[hi]),
        volume,
        area,
    };
    let ridges = b.ridges.iter().map(|[x, y]| [back(p[*x]), back(p[*y])]).collect();
    Some(HeightsMesh { top_points: top, top_tris: tris, closed_points, closed_tris: closed, stats, ridges, arrows })
}
