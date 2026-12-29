//! res-terrain-brush.js (MW.290, the JavaScript 0.17.0 `app/res-terrain-brush.js`): shape the ground with a brush. Pure: no model, no
//! tin. Points are in the ground's own length unit (the model's mm), faces `[a, b, c]` index them.
//!
//! * [`brush_weight`]: 1 up to `r·(1 − falloff)`, then a cosine bell down to 0 at `r`.
//! * [`brush_stroke`]: the points whose height a stroke changes (`raise`, `lower`, `flatten`, `smooth`, `slope`).
//! * [`dabs_along`] (MW.626): the dabs of a dragged stroke.
//! * [`densify`]: splits the triangles under the brush whose edges are longer than `spacing`, until `limit` points.
//! * [`stroke_cut_fill`]: the volume cut and filled between two height lists, exact for the sign split ([`slice_parts`]).
//!
//! The JavaScript keeps a per-array point grid (a `WeakMap`); here it is a [`GridCache`] the caller keeps across the strokes over one
//! point list, and tells about points added at its end ([`grid_add`]). The neighbour sets of `smooth` are worked out on each call (the
//! JavaScript caches them by the face list's identity, which only matters when a face list is edited in place).

#![allow(clippy::arithmetic_side_effects)]

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::res_terrain_shape::{Face, Pt};

/// `BRUSH_MODES`
pub const BRUSH_MODES: [&str; 5] = ["raise", "lower", "flatten", "smooth", "slope"];

/// `brushWeight(d, r, falloff)`: 0..1; falloff 0 = hard edge, 1 = full bell
pub fn brush_weight(d: f64, r: f64, falloff: f64) -> f64 {
    if !(r > 0.0) || d >= r {
        return 0.0;
    }
    let f = js::max(0.0, js::min(1.0, falloff));
    let inner = r * (1.0 - f);
    if d <= inner {
        return 1.0;
    }
    let u = (d - inner) / (r - inner);
    0.5 * (1.0 + (std::f64::consts::PI * u).cos())
}

fn in_poly(x: f64, y: f64, poly: &[[f64; 2]]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if ((a[1] > y) != (b[1] > y)) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// The point grid of a point list: cell size and the point numbers in each cell.
#[derive(Clone, Debug, Default)]
pub struct GridCache {
    cell: f64,
    map: HashMap<(i64, i64), Vec<usize>>,
    built: bool,
}
fn cell_of(v: f64, cell: f64) -> Option<i64> {
    let f = (v / cell).floor();
    if f.is_finite() { Some(f as i64) } else { None }
}
impl GridCache {
    pub fn new() -> GridCache {
        GridCache::default()
    }
    fn of(&mut self, points: &[Pt], cell: f64) {
        if self.built && self.cell == cell {
            return;
        }
        self.map.clear();
        for (i, p) in points.iter().enumerate() {
            if let (Some(a), Some(b)) = (cell_of(p.x, cell), cell_of(p.y, cell)) {
                self.map.entry((a, b)).or_default().push(i);
            }
        }
        self.cell = cell;
        self.built = true;
    }
}
/// `gridAdd(points, from)` (MW.626): points added to the END of `points` (a live stroke densifies in place) join the cached grid
pub fn grid_add(cache: &mut GridCache, points: &[Pt], from: usize) {
    if !cache.built {
        return;
    }
    for (i, p) in points.iter().enumerate().skip(from) {
        if let (Some(a), Some(b)) = (cell_of(p.x, cache.cell), cell_of(p.y, cache.cell)) {
            cache.map.entry((a, b)).or_default().push(i);
        }
    }
}
/// Point indexes within `rad` of (x, y).
fn near(cache: &mut GridCache, points: &[Pt], x: f64, y: f64, rad: f64, cell: f64) -> Vec<usize> {
    cache.of(points, cell);
    let mut out = Vec::new();
    let (Some(i0), Some(i1), Some(j0), Some(j1)) =
        (cell_of(x - rad, cell), cell_of(x + rad, cell), cell_of(y - rad, cell), cell_of(y + rad, cell))
    else {
        return out;
    };
    for i in i0..=i1 {
        for j in j0..=j1 {
            if let Some(list) = cache.map.get(&(i, j)) {
                for &k in list {
                    if let Some(p) = points.get(k) {
                        if (p.x - x).hypot(p.y - y) <= rad {
                            out.push(k);
                        }
                    }
                }
            }
        }
    }
    out
}
fn neighbours(n: usize, tri: &[Face]) -> Vec<Vec<usize>> {
    let mut nb: Vec<Vec<usize>> = vec![Vec::new(); n];
    for f in tri {
        for k in 0..3 {
            for o in [f[(k + 1) % 3], f[(k + 2) % 3]] {
                if let Some(set) = nb.get_mut(f[k]) {
                    if !set.contains(&o) {
                        set.push(o);
                    }
                }
            }
        }
    }
    nb
}

/// `target` of a stroke: a height (flatten) or the two heights of a slope.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Height(f64),
    List(Vec<f64>),
}
/// The points a stroke never moves.
pub enum Fixed<'a> {
    None,
    Set(&'a HashSet<usize>),
    Fn(&'a dyn Fn(usize, &Pt) -> bool),
}
/// The stroke's settings (`o`).
pub struct BrushOpts<'a> {
    pub mode: String,
    pub at: Vec<[f64; 2]>,
    pub r: f64,
    pub amount: f64,
    pub falloff: f64,
    pub target: Option<Target>,
    pub boundary: Option<Vec<[f64; 2]>>,
    pub fixed: Fixed<'a>,
}
impl Default for BrushOpts<'_> {
    fn default() -> Self {
        BrushOpts { mode: "raise".into(), at: vec![], r: 0.0, amount: 0.0, falloff: 1.0, target: None, boundary: None, fixed: Fixed::None }
    }
}

/// `brushStroke(points, tri, o)`: `(i, z)` for the points whose height the stroke changes (the new height)
pub fn brush_stroke(cache: &mut GridCache, points: &[Pt], tri: &[Face], o: &BrushOpts) -> Vec<(usize, f64)> {
    let r = o.r;
    let at: Vec<[f64; 2]> = o.at.iter().filter(|q| q[0].is_finite() && q[1].is_finite()).copied().collect();
    if !BRUSH_MODES.contains(&o.mode.as_str()) || !(r > 0.0) || at.is_empty() || points.is_empty() {
        return vec![];
    }
    let mut cur: Vec<(usize, f64)> = Vec::new();
    let mut idx: HashMap<usize, usize> = HashMap::new();
    let z_of = |cur: &[(usize, f64)], idx: &HashMap<usize, usize>, i: usize| -> f64 {
        match idx.get(&i) {
            Some(&k) => cur.get(k).map_or(f64::NAN, |c| c.1),
            None => points.get(i).map_or(f64::NAN, |p| p.z),
        }
    };
    let locked = |i: usize| -> bool {
        let Some(p) = points.get(i) else { return false };
        let fx = match &o.fixed {
            Fixed::Set(s) => s.contains(&i),
            Fixed::Fn(f) => f(i, p),
            Fixed::None => false,
        };
        fx || o.boundary.as_ref().is_some_and(|b| b.len() >= 3 && !in_poly(p.x, p.y, b))
    };
    let set = |cur: &mut Vec<(usize, f64)>, idx: &mut HashMap<usize, usize>, i: usize, z: f64| {
        if z.is_finite() {
            match idx.get(&i) {
                Some(&k) => {
                    if let Some(c) = cur.get_mut(k) {
                        c.1 = z;
                    }
                }
                None => {
                    idx.insert(i, cur.len());
                    cur.push((i, z));
                }
            }
        }
    };
    let cell = js::max(r, 1.0);
    if o.mode == "slope" {
        let Some(Target::List(t)) = &o.target else { return vec![] };
        if at.len() < 2 || !t.iter().all(|v| v.is_finite()) {
            return vec![];
        }
        let (a, b) = (at[0], at[at.len() - 1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let (z0, z1) = (t.first().copied().unwrap_or(f64::NAN), t.get(1).copied().unwrap_or(f64::NAN));
        if !(l2 != 0.0 && !l2.is_nan()) {
            return vec![];
        }
        let l = l2.sqrt();
        let tol = 0.5 / l;
        let (mx, my) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        for i in near(cache, points, mx, my, l / 2.0 + r, cell) {
            let Some(p) = points.get(i).copied() else { continue };
            let tt = ((p.x - a[0]) * dx + (p.y - a[1]) * dy) / l2;
            if tt < -tol || tt > 1.0 + tol || locked(i) {
                continue;
            }
            let w = brush_weight(((p.x - a[0]) * dy - (p.y - a[1]) * dx).abs() / l, r, o.falloff);
            if w > 0.0 {
                set(&mut cur, &mut idx, i, p.z + (z0 + (z1 - z0) * tt - p.z) * w);
            }
        }
    } else {
        let nb = if o.mode == "smooth" { Some(neighbours(points.len(), tri)) } else { None };
        for q in &at {
            let hit = near(cache, points, q[0], q[1], r, cell);
            let mut next: Vec<(usize, f64)> = Vec::new();
            for i in hit {
                if locked(i) {
                    continue;
                }
                let Some(p) = points.get(i) else { continue };
                let w = brush_weight((p.x - q[0]).hypot(p.y - q[1]), r, o.falloff);
                if w <= 0.0 {
                    continue;
                }
                let z = z_of(&cur, &idx, i);
                match o.mode.as_str() {
                    "raise" => next.push((i, z + o.amount * w)),
                    "lower" => next.push((i, z - o.amount * w)),
                    "flatten" => {
                        if let Some(Target::Height(t)) = &o.target {
                            if t.is_finite() {
                                next.push((i, z + (t - z) * w));
                            }
                        }
                    }
                    _ => {
                        let n: &[usize] = nb.as_ref().and_then(|v| v.get(i)).map_or(&[], |v| v.as_slice());
                        if !n.is_empty() {
                            let sum = n.iter().fold(0.0, |s, &k| s + z_of(&cur, &idx, k));
                            next.push((i, z + (sum / n.len() as f64 - z) * w));
                        }
                    }
                }
            }
            for (i, z) in next {
                set(&mut cur, &mut idx, i, z);
            }
        }
    }
    cur.into_iter().filter(|(i, z)| points.get(*i).is_none_or(|p| *z != p.z)).collect()
}

/// `dabsAlong(path, step)` (MW.626): points along a polyline laid out `step` apart (the first and the last included)
pub fn dabs_along(path: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let p: Vec<[f64; 2]> = path.iter().filter(|q| q[0].is_finite() && q[1].is_finite()).copied().collect();
    if p.is_empty() {
        return vec![];
    }
    if !(step > 0.0) || p.len() == 1 {
        return vec![p[0]];
    }
    let mut out = vec![p[0]];
    let mut carry = 0.0;
    for i in 1..p.len() {
        let (a, b) = (p[i - 1], p[i]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l == 0.0 || l.is_nan() {
            continue;
        }
        let mut s = step - carry;
        while s <= l {
            out.push([a[0] + (b[0] - a[0]) * s / l, a[1] + (b[1] - a[1]) * s / l]);
            s += step;
        }
        carry = l - (s - step);
    }
    let l = p[p.len() - 1];
    let e = out[out.len() - 1];
    if (l[0] - e[0]).hypot(l[1] - e[1]) > step / 20.0 {
        out.push(l);
    }
    out
}

/// What `densify` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Densified {
    pub points: Vec<Pt>,
    pub faces: Vec<Face>,
    pub added: usize,
    pub capped: bool,
}
fn edge_key(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}
/// `densify(points, tri, at, r, spacing, limit)`: splits triangles under the brush whose edges are longer than `spacing` (edge midpoints,
/// neighbours follow, so the mesh stays whole), new points on the existing surface, until `limit` points. Works on a copy.
pub fn densify(points: &[Pt], tri: &[Face], at: &[[f64; 2]], r: f64, spacing: f64, limit: f64) -> Densified {
    let mut p = points.to_vec();
    let (faces, added, capped) = densify_core(&mut p, tri, at, r, spacing, limit);
    Densified { points: p, faces, added, capped }
}
/// `densify(…, { inPlace: true })` (MW.626): a live stroke grows its own working surface; the new points join the grid cache
pub fn densify_in_place(
    cache: &mut GridCache,
    points: &mut Vec<Pt>,
    tri: &[Face],
    at: &[[f64; 2]],
    r: f64,
    spacing: f64,
    limit: f64,
) -> (Vec<Face>, usize, bool) {
    let from = points.len();
    let (faces, added, capped) = densify_core(points, tri, at, r, spacing, limit);
    if added > 0 {
        grid_add(cache, points, from);
    }
    (faces, added, capped)
}
fn densify_core(p: &mut Vec<Pt>, tri: &[Face], at: &[[f64; 2]], r: f64, spacing: f64, limit: f64) -> (Vec<Face>, usize, bool) {
    let mut added = 0usize;
    let mut capped = false;
    let centres: Vec<[f64; 2]> = at.iter().filter(|q| q[0].is_finite()).copied().collect();
    let mut faces: Vec<Face> = tri.to_vec();
    if !(spacing > 0.0) || centres.is_empty() || !(r > 0.0) {
        return (faces, added, capped);
    }
    let pt = |p: &[Pt], i: usize| p.get(i).copied().unwrap_or(Pt { x: f64::NAN, y: f64::NAN, z: f64::NAN });
    for _round in 0..8 {
        if capped {
            break;
        }
        let mut split: HashMap<(usize, usize), usize> = HashMap::new();
        let mut want: Vec<(usize, usize)> = Vec::new();
        for f in &faces {
            let (a, b, c) = (pt(p, f[0]), pt(p, f[1]), pt(p, f[2]));
            let x0 = js::min(js::min(a.x, b.x), c.x) - r;
            let x1 = js::max(js::max(a.x, b.x), c.x) + r;
            let y0 = js::min(js::min(a.y, b.y), c.y) - r;
            let y1 = js::max(js::max(a.y, b.y), c.y) + r;
            if !centres.iter().any(|q| q[0] >= x0 && q[0] <= x1 && q[1] >= y0 && q[1] <= y1) {
                continue;
            }
            for k in 0..3 {
                let (u, v) = (f[k], f[(k + 1) % 3]);
                let (pu, pv) = (pt(p, u), pt(p, v));
                if (pu.x - pv.x).hypot(pu.y - pv.y) > spacing {
                    want.push((u, v));
                }
            }
        }
        if want.is_empty() {
            break;
        }
        let fresh: HashSet<(usize, usize)> = want.iter().map(|&(u, v)| edge_key(u, v)).collect();
        if (p.len() + fresh.len()) as f64 > limit {
            capped = true;
            break;
        }
        for &(u, v) in &want {
            let k = edge_key(u, v);
            if split.contains_key(&k) {
                continue;
            }
            split.insert(k, p.len());
            let (pu, pv) = (pt(p, u), pt(p, v));
            p.push(Pt { x: (pu.x + pv.x) / 2.0, y: (pu.y + pv.y) / 2.0, z: (pu.z + pv.z) / 2.0 });
            added += 1;
        }
        let mut out: Vec<Face> = Vec::new();
        for f in &faces {
            let m: [Option<usize>; 3] = [0, 1, 2].map(|k| split.get(&edge_key(f[k], f[(k + 1) % 3])).copied());
            let n = m.iter().filter(|x| x.is_some()).count();
            if n == 0 {
                out.push(*f);
                continue;
            }
            if n == 3 {
                let (m0, m1, m2) = (m[0].unwrap_or(0), m[1].unwrap_or(0), m[2].unwrap_or(0));
                out.extend([[f[0], m0, m2], [m0, f[1], m1], [m2, m1, f[2]], [m0, m1, m2]]);
                continue;
            }
            if n == 1 {
                let k = m.iter().position(|x| x.is_some()).unwrap_or(0);
                let (a, b, c) = (f[k], f[(k + 1) % 3], f[(k + 2) % 3]);
                let mk = m[k].unwrap_or(0);
                out.extend([[a, mk, c], [mk, b, c]]);
                continue;
            }
            let k0 = m.iter().position(|x| x.is_none()).unwrap_or(0);
            let (a, b, c) = (f[k0], f[(k0 + 1) % 3], f[(k0 + 2) % 3]);
            let (mb, mc) = (m[(k0 + 1) % 3].unwrap_or(0), m[(k0 + 2) % 3].unwrap_or(0));
            out.push([mb, c, mc]);
            let (pa, pb, pmb, pmc) = (pt(p, a), pt(p, b), pt(p, mb), pt(p, mc));
            let d1 = (pa.x - pmb.x).hypot(pa.y - pmb.y);
            let d2 = (pb.x - pmc.x).hypot(pb.y - pmc.y);
            if d1 <= d2 {
                out.extend([[a, b, mb], [a, mb, mc]]);
            } else {
                out.extend([[a, b, mc], [b, mb, mc]]);
            }
        }
        faces = out;
    }
    (faces, added, capped)
}

/// `sliceParts(A, d)`: ∫ max(f, 0) over a triangle whose linear function f has vertex values `d` (area `a`) → `(pos, neg)` (both ≥ 0)
pub fn slice_parts(a: f64, d: [f64; 3]) -> (f64, f64) {
    let total = a * (d[0] + d[1] + d[2]) / 3.0;
    if d[0] >= 0.0 && d[1] >= 0.0 && d[2] >= 0.0 {
        return (total, 0.0);
    }
    if d[0] <= 0.0 && d[1] <= 0.0 && d[2] <= 0.0 {
        return (0.0, -total);
    }
    let bc: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut poly: Vec<([f64; 3], f64)> = Vec::new();
    for i in 0..3 {
        let j = (i + 1) % 3;
        if d[i] >= 0.0 {
            poly.push((bc[i], d[i]));
        }
        if (d[i] > 0.0 && d[j] < 0.0) || (d[i] < 0.0 && d[j] > 0.0) {
            let t = d[i] / (d[i] - d[j]);
            let b = [0, 1, 2].map(|k| bc[i][k] + (bc[j][k] - bc[i][k]) * t);
            poly.push((b, 0.0));
        }
    }
    let mut pos = 0.0;
    for k in 1..poly.len().saturating_sub(1) {
        let (p, q, s) = (poly[0].0, poly[k].0, poly[k + 1].0);
        let det = ((q[0] - p[0]) * (s[1] - p[1]) - (s[0] - p[0]) * (q[1] - p[1])).abs();
        pos += a * det * (poly[0].1 + poly[k].1 + poly[k + 1].1) / 3.0;
    }
    (pos, pos - total)
}
/// `strokeCutFill(before, after, tri, { changed })`: `before` = points, `after` = heights by index (the same length) → `(cut, fill)`:
/// volume (unit³) between two height lists over the triangles that touch a changed point
pub fn stroke_cut_fill(before: &[Pt], after: &[f64], tri: &[Face], changed: Option<&HashSet<usize>>) -> (f64, f64) {
    let (mut cut, mut fill) = (0.0, 0.0);
    let bp = |i: usize| before.get(i).copied().unwrap_or(Pt { x: f64::NAN, y: f64::NAN, z: f64::NAN });
    for f in tri {
        if let Some(ch) = changed {
            if !(ch.contains(&f[0]) || ch.contains(&f[1]) || ch.contains(&f[2])) {
                continue;
            }
        }
        let (a, b, c) = (bp(f[0]), bp(f[1]), bp(f[2]));
        let area = ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0;
        if area == 0.0 {
            continue;
        }
        let d = f.map(|i| after.get(i).copied().unwrap_or(f64::NAN) - bp(i).z);
        let (pos, neg) = slice_parts(area, d);
        fill += pos;
        cut += neg;
    }
    (cut, fill)
}
