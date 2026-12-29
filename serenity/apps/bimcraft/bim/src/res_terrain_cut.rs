//! res-terrain-cut.js (MW.1655, the JavaScript 0.17.0 `app/res-terrain-cut.js`): the ground's triangles with its regions taken out:
//! inside a region the ground's top is lowered to the region's underside, so the ground and the regions do not overlap. The step is a
//! slope 1 mm wide inside the outline, which keeps the top one surface (the layers and walls of `res_terrain_shape::layer_solids`
//! work on it as they are). No model, millimetres.
//!
//! The plan clipping it rests on (`poly-clip.js`: `ccw`, `half`, `intersectConvex`, `subtract`, `triangles`, `weld`) is private here.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use crate::js;
use crate::res_terrain_shape::{Face, Pt};

type V2 = [f64; 2];
const STEP: f64 = 1.0;

/// The ground: points, faces, the height before pads at each point (`g0`) and the underside at each point (`base`).
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    pub pts: Vec<Pt>,
    pub faces: Vec<Face>,
    pub g0: Vec<f64>,
    pub base: Vec<f64>,
}
/// A region taken out of the ground: its outline and the depth to cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub points: Vec<V2>,
    pub cut: f64,
}

// ---------------------------------------------------------------------------------------------------------- poly-clip.js
fn area_of(p: &[V2]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
fn ccw(p: &[V2]) -> Vec<V2> {
    let mut v = p.to_vec();
    if area_of(p) < 0.0 {
        v.reverse();
    }
    v
}
/// The part of the convex polygon on the left (keep = 1) or right (keep = -1) of the line a → b.
fn half(poly: &[V2], a: V2, b: V2, keep: f64) -> Vec<V2> {
    let side = |p: V2| keep * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]));
    let n = poly.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp > 0.0 && sq < 0.0) || (sp < 0.0 && sq > 0.0) {
            let k = sp / (sp - sq);
            out.push([p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k]);
        }
    }
    out
}
/// poly ∩ cut (both convex, either winding) → a polygon, or empty when they share no area.
fn intersect_convex(poly: &[V2], cut: &[V2]) -> Vec<V2> {
    let mut r = ccw(poly);
    let c = ccw(cut);
    let mut i = 0;
    while i < c.len() && r.len() >= 3 {
        r = half(&r, c[i], c[(i + 1) % c.len()], 1.0);
        i += 1;
    }
    if r.len() >= 3 && area_of(&r).abs() > 0.5 { r } else { vec![] }
}
/// poly − cut (both convex) → polygons.
fn subtract(poly: &[V2], cut: &[V2]) -> Vec<Vec<V2>> {
    let c = ccw(cut);
    let mut out = Vec::new();
    let mut rest = ccw(poly);
    let mut i = 0;
    while i < c.len() && rest.len() >= 3 {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        let outer = half(&rest, a, b, -1.0);
        if outer.len() >= 3 && area_of(&outer).abs() > 0.5 {
            out.push(outer);
        }
        rest = half(&rest, a, b, 1.0);
        i += 1;
    }
    out
}
fn orient(a: V2, b: V2, c: V2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// A simple polygon as triangles (ear clipping).
fn triangles(ring: &[V2]) -> Vec<Vec<V2>> {
    let mut r = ccw(ring);
    let mut out: Vec<Vec<V2>> = Vec::new();
    let mut guard = 4000;
    while r.len() > 3 && guard > 0 {
        guard -= 1;
        let n = r.len();
        let mut found = false;
        for i in 0..n {
            let (ia, ic) = ((i + n - 1) % n, (i + 1) % n);
            let (a, b, c) = (r[ia], r[i], r[ic]);
            if orient(a, b, c) <= 1e-9 {
                continue;
            }
            if r.iter()
                .enumerate()
                .any(|(k, &p)| k != ia && k != i && k != ic && orient(a, b, p) >= 0.0 && orient(b, c, p) >= 0.0 && orient(c, a, p) >= 0.0)
            {
                continue;
            }
            out.push(vec![a, b, c]);
            r.remove(i);
            found = true;
            break;
        }
        if !found {
            r.remove(0);
        }
    }
    if r.len() == 3 && area_of(&r).abs() > 1e-9 {
        out.push(r);
    }
    out
}
fn key1(v: f64) -> u64 {
    (v + 0.0).to_bits()
}
/// Convex polygons (overlapping nowhere) → one triangle mesh with shared points: points closer than 0.01 mm are one, and a point of one
/// polygon that lies on another's edge is put into that edge, so no seam is left open.
fn weld(polys: &[Vec<V2>]) -> (Vec<V2>, Vec<[usize; 3]>) {
    const CELL: f64 = 500.0;
    let mut points: Vec<V2> = Vec::new();
    let mut at: HashMap<(u64, u64), usize> = HashMap::new();
    let mut cell: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let mut id = |p: V2, points: &mut Vec<V2>| -> usize {
        let (x, y) = (js::round(p[0] * 100.0), js::round(p[1] * 100.0));
        let k = (key1(x), key1(y));
        if let Some(i) = at.get(&k) {
            return *i;
        }
        points.push([x / 100.0, y / 100.0]);
        let i = points.len() - 1;
        at.insert(k, i);
        cell.entry((key1((x / 100.0 / CELL).floor()), key1((y / 100.0 / CELL).floor()))).or_default().push(i);
        i
    };
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for p in polys {
        let ids: Vec<usize> = p.iter().map(|q| id(*q, &mut points)).collect();
        let n = ids.len();
        let r: Vec<usize> = ids.iter().enumerate().filter(|(i, v)| **v != ids[(i + 1) % n]).map(|(_, v)| *v).collect();
        if r.len() >= 3 {
            rings.push(r);
        }
    }
    let pt = |points: &[V2], i: usize| points.get(i).copied().unwrap_or([f64::NAN, f64::NAN]);
    let on_edge = |points: &[V2], cell: &HashMap<(u64, u64), Vec<usize>>, a: usize, b: usize| -> Vec<usize> {
        let (pa, pb) = (pt(points, a), pt(points, b));
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let l2 = dx * dx + dy * dy;
        let mut found: Vec<(f64, usize)> = Vec::new();
        let (i0, i1) = ((js::min(pa[0], pb[0]) - 1.0) / CELL, (js::max(pa[0], pb[0]) + 1.0) / CELL);
        let (j0, j1) = ((js::min(pa[1], pb[1]) - 1.0) / CELL, (js::max(pa[1], pb[1]) + 1.0) / CELL);
        let (i0, i1, j0, j1) = (i0.floor(), i1.floor(), j0.floor(), j1.floor());
        if !(i0.is_finite() && i1.is_finite() && j0.is_finite() && j1.is_finite()) {
            return vec![];
        }
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                if let Some(list) = cell.get(&(key1(i), key1(j))) {
                    for &k in list {
                        if k == a || k == b {
                            continue;
                        }
                        let p = pt(points, k);
                        let t = ((p[0] - pa[0]) * dx + (p[1] - pa[1]) * dy) / l2;
                        if t <= 0.0 || t >= 1.0 {
                            continue;
                        }
                        if ((p[0] - pa[0]) * dy - (p[1] - pa[1]) * dx).abs() / l2.sqrt() < 0.02 {
                            found.push((t, k));
                        }
                    }
                }
                j += 1.0;
            }
            i += 1.0;
        }
        found.sort_by(|p, q| js::num_cmp(p.0, q.0));
        found.into_iter().map(|x| x.1).collect()
    };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for r in &rings {
        let mut full: Vec<usize> = Vec::new();
        let mut extra = false;
        for (i, &a) in r.iter().enumerate() {
            let m = on_edge(&points, &cell, a, r[(i + 1) % r.len()]);
            if !m.is_empty() {
                extra = true;
            }
            full.push(a);
            full.extend(m);
        }
        if full.len() == 3 {
            tris.push([full[0], full[1], full[2]]);
            continue;
        }
        if !extra {
            for k in 1..full.len().saturating_sub(1) {
                tris.push([full[0], full[k], full[k + 1]]);
            }
            continue;
        }
        let n = r.len() as f64;
        let mid = [r.iter().fold(0.0, |s, &i| s + pt(&points, i)[0]) / n, r.iter().fold(0.0, |s, &i| s + pt(&points, i)[1]) / n];
        points.push(mid);
        let m = points.len() - 1;
        for k in 0..full.len() {
            tris.push([m, full[k], full[(k + 1) % full.len()]]);
        }
    }
    let kept = tris.into_iter().filter(|t| orient(pt(&points, t[0]), pt(&points, t[1]), pt(&points, t[2])).abs() > 1e-6).collect();
    (points, kept)
}

// ---------------------------------------------------------------------------------------------------------- res-terrain-cut.js
/// The ring moved `d` inwards (mitred; a sharp corner is held to four times d).
fn inset(ring: &[V2], d: f64) -> Vec<V2> {
    let n = ring.len();
    let normal = |a: V2, b: V2| -> V2 {
        let l0 = (b[0] - a[0]).hypot(b[1] - a[1]);
        let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
        [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
    };
    ring.iter()
        .enumerate()
        .map(|(i, &p)| {
            let a = normal(ring[(i + n - 1) % n], p);
            let b = normal(p, ring[(i + 1) % n]);
            let k = js::max(0.25, 1.0 + a[0] * b[0] + a[1] * b[1]);
            [p[0] + (a[0] + b[0]) * d / k, p[1] + (a[1] + b[1]) * d / k]
        })
        .collect()
}
fn to_ring(p: V2, ring: &[V2]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l20 = dx * dx + dy * dy;
        let l2 = if l20 == 0.0 || l20.is_nan() { 1.0 } else { l20 };
        let t = js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2));
        best = js::min(best, (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t));
    }
    best
}
/// `box(p)`: `[x0, y0, x1, y1]`
pub fn bbox(p: &[V2]) -> [f64; 4] {
    let f = |k: usize, mx: bool| {
        p.iter().map(|q| q[k]).fold(if mx { f64::NEG_INFINITY } else { f64::INFINITY }, if mx { js::max } else { js::min })
    };
    [f(0, false), f(1, false), f(0, true), f(1, true)]
}
fn apart(a: [f64; 4], b: [f64; 4]) -> bool {
    a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1]
}
/// The barycentric weights of a point in a triangle: the face and the three weights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub f: Face,
    pub w: [f64; 3],
}
/// `locator(pts, faces)`: (x, y) → the triangle under a point (the nearest one when it sits on a rim)
pub struct Locator<'a> {
    pts: &'a [Pt],
    faces: &'a [Face],
    all: [f64; 4],
    size: f64,
    grid: HashMap<(u64, u64), Vec<usize>>,
}
fn locator<'a>(pts: &'a [Pt], faces: &'a [Face]) -> Locator<'a> {
    let xy: Vec<V2> = pts.iter().map(|p| [p.x, p.y]).collect();
    let all = bbox(&xy);
    let size = js::max(100.0, ((all[2] - all[0]) * (all[3] - all[1]) / js::max(1.0, faces.len() as f64)).sqrt() * 2.0);
    let mut grid: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let at = |v: f64, o: f64| ((v - o) / size).floor();
    for (k, f) in faces.iter().enumerate() {
        let b = bbox(&f.iter().map(|&i| pts.get(i).map_or([f64::NAN, f64::NAN], |p| [p.x, p.y])).collect::<Vec<_>>());
        let (i0, i1, j0, j1) = (at(b[0] - 1.0, all[0]), at(b[2] + 1.0, all[0]), at(b[1] - 1.0, all[1]), at(b[3] + 1.0, all[1]));
        if !(i0.is_finite() && i1.is_finite() && j0.is_finite() && j1.is_finite()) {
            continue;
        }
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                grid.entry((key1(i), key1(j))).or_default().push(k);
                j += 1.0;
            }
            i += 1.0;
        }
    }
    Locator { pts, faces, all, size, grid }
}
impl Locator<'_> {
    /// the triangle under (x, y) and its weights
    pub fn find(&self, x: f64, y: f64) -> Option<Hit> {
        let at = |v: f64, o: f64| ((v - o) / self.size).floor();
        let mut best: Option<Hit> = None;
        let mut m = f64::NEG_INFINITY;
        let key = (key1(at(x, self.all[0])), key1(at(y, self.all[1])));
        let none = Pt { x: f64::NAN, y: f64::NAN, z: f64::NAN };
        for &k in self.grid.get(&key).map_or(&[][..], |v| v.as_slice()) {
            let Some(f) = self.faces.get(k) else { continue };
            let g = |i: usize| self.pts.get(i).copied().unwrap_or(none);
            let (a, b, c) = (g(f[0]), g(f[1]), g(f[2]));
            let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if area.abs() < 1e-9 {
                continue;
            }
            let wb = ((x - a.x) * (c.y - a.y) - (y - a.y) * (c.x - a.x)) / area;
            let wc = ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / area;
            let w = [1.0 - wb - wc, wb, wc];
            let low = js::min(js::min(w[0], w[1]), w[2]);
            if low > m {
                m = low;
                best = Some(Hit { f: *f, w });
            }
            if low >= -1e-9 {
                break;
            }
        }
        best
    }
}
/// `locator(pts, faces)(x, y)`: the face under a point and its weights
pub fn locate(pts: &[Pt], faces: &[Face], x: f64, y: f64) -> Option<Hit> {
    locator(pts, faces).find(x, y)
}
fn in_ring(x: f64, y: f64, ring: &[V2]) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (p, q) = (ring[i], ring[j]);
        if (p[1] > y) != (q[1] > y) && x < ((q[0] - p[0]) * (y - p[1])) / (q[1] - p[1]) + p[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

struct Reg {
    ring: Vec<V2>,
    inner: Vec<V2>,
    cut: f64,
    bx: [f64; 4],
    outer: Vec<Vec<V2>>,
    inside: Vec<Vec<V2>>,
    band: Vec<Vec<V2>>,
}
/// `cutGround({ pts, faces, g0, base }, regions)`: the ground with each region (`points`, `cut` > 0) taken out
pub fn cut_ground(g: &Ground, regions: &[Cut]) -> Ground {
    let rs: Vec<Reg> = regions
        .iter()
        .filter(|r| r.cut > 0.0 && r.points.len() >= 3)
        .map(|r| {
            let ring = ccw(&r.points);
            let inner = inset(&ring, STEP);
            let n = ring.len();
            Reg {
                bx: bbox(&ring),
                outer: triangles(&ring),
                inside: triangles(&inner),
                band: (0..n).map(|i| vec![ring[i], ring[(i + 1) % n], inner[(i + 1) % n], inner[i]]).collect(),
                cut: r.cut,
                ring,
                inner,
            }
        })
        .collect();
    if rs.is_empty() {
        return g.clone();
    }
    let none = Pt { x: f64::NAN, y: f64::NAN, z: f64::NAN };
    let mut polys: Vec<Vec<V2>> =
        g.faces.iter().map(|f| f.iter().map(|&i| g.pts.get(i).map_or([f64::NAN, f64::NAN], |p| [p.x, p.y])).collect()).collect();
    for r in &rs {
        let mut next: Vec<Vec<V2>> = Vec::new();
        for poly in &polys {
            if apart(bbox(poly), r.bx) {
                next.push(poly.clone());
                continue;
            }
            let mut out: Vec<Vec<V2>> = vec![poly.clone()];
            for t in &r.outer {
                let tb = bbox(t);
                out = out.into_iter().flat_map(|p| if apart(bbox(&p), tb) { vec![p] } else { subtract(&p, t) }).collect();
            }
            next.extend(out);
            for t in r.inside.iter().chain(r.band.iter()) {
                let q = intersect_convex(poly, t);
                if !q.is_empty() {
                    next.push(q);
                }
            }
        }
        polys = next;
    }
    let (wpoints, wtris) = weld(&polys);
    let find = locator(&g.pts, &g.faces);
    let (mut p, mut gg, mut bb) = (Vec::new(), Vec::new(), Vec::new());
    let val = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    let zof = |i: usize| g.pts.get(i).copied().unwrap_or(none).z;
    for [x, y] in wpoints {
        let h = find.find(x, y);
        let mix = |v: &dyn Fn(usize) -> f64| -> f64 {
            match &h {
                Some(h) => h.f.iter().enumerate().fold(0.0, |s, (k, &i)| s + h.w[k] * v(i)),
                None => v(0),
            }
        };
        let z = mix(&zof);
        let under = mix(&|i| val(&g.base, i));
        let mut cut = 0.0;
        for r in &rs {
            let d_in = to_ring([x, y], &r.inner);
            let d_out = to_ring([x, y], &r.ring);
            let k = if d_in < 0.02 || in_ring(x, y, &r.inner) {
                1.0
            } else if d_out < 0.02 || !in_ring(x, y, &r.ring) {
                0.0
            } else {
                d_out / (d_out + d_in)
            };
            cut = js::max(cut, r.cut * k);
        }
        p.push(Pt { x, y, z: js::max(under, z - cut) });
        gg.push(mix(&|i| val(&g.g0, i)));
        bb.push(under);
    }
    Ground { pts: p, faces: wtris, g0: gg, base: bb }
}
