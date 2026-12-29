//! poly-clip.js (BimCraft 0.17.0): small plan clipping for triangle meshes (MW.1655): the overlay of a triangle with another
//! (floor-shape.js) and of the ground's triangles with a region. Points are [x, y] in mm. Same floating-point order as the JavaScript.

use crate::js::round;
use std::collections::HashMap;

pub type Pt = [f64; 2];

/// `areaOf(p)`: the signed area (positive anticlockwise).
pub fn area_of(p: &[Pt]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
/// `ccw(p)`: a copy, reversed when it runs clockwise.
pub fn ccw(p: &[Pt]) -> Vec<Pt> {
    let mut v = p.to_vec();
    if area_of(p) < 0.0 {
        v.reverse();
    }
    v
}
/// The part of the convex polygon `poly` on the left (keep = 1) or right (keep = -1) of the line a → b.
fn half(poly: &[Pt], a: Pt, b: Pt, keep: f64) -> Vec<Pt> {
    let side = |p: Pt| keep * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]));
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
/// `intersectConvex(poly, cut)`: poly ∩ cut (both convex, either winding) → a polygon, or empty when they share no area.
pub fn intersect_convex(poly: &[Pt], cut: &[Pt]) -> Vec<Pt> {
    let mut r = ccw(poly);
    let c = ccw(cut);
    let mut i = 0;
    while i < c.len() && r.len() >= 3 {
        r = half(&r, c[i], c[(i + 1) % c.len()], 1.0);
        i += 1;
    }
    if r.len() >= 3 && area_of(&r).abs() > 0.5 { r } else { Vec::new() }
}
/// `subtract(poly, cut)`: poly − cut (both convex) → polygons.
pub fn subtract(poly: &[Pt], cut: &[Pt]) -> Vec<Vec<Pt>> {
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
fn orient(a: Pt, b: Pt, c: Pt) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// `triangles(ring)`: a simple polygon as triangles (ear clipping).
pub fn triangles(ring: &[Pt]) -> Vec<[Pt; 3]> {
    let mut r = ccw(ring);
    let mut out = Vec::new();
    let mut guard = 4000;
    while r.len() > 3 && guard > 0 {
        guard -= 1;
        let n = r.len();
        let mut found = false;
        for i in 0..n {
            let ia = (i + n - 1) % n;
            let ic = (i + 1) % n;
            let (a, b, c) = (r[ia], r[i], r[ic]);
            if orient(a, b, c) <= 1e-9 {
                continue;
            }
            let blocked = r.iter().enumerate().any(|(k, p)| {
                k != ia && k != i && k != ic && orient(a, b, *p) >= 0.0 && orient(b, c, *p) >= 0.0 && orient(c, a, *p) >= 0.0
            });
            if blocked {
                continue;
            }
            out.push([a, b, c]);
            r.remove(i);
            found = true;
            break;
        }
        if !found {
            r.remove(0);
        }
    }
    if r.len() == 3 && area_of(&r).abs() > 1e-9 {
        out.push([r[0], r[1], r[2]]);
    }
    out
}
/// What `weld` returns: points and triangles of indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<Pt>,
    pub tris: Vec<[usize; 3]>,
}
/// `weld(polys)`: convex polygons (overlapping nowhere) → one triangle mesh with shared points: points closer than 0.01 mm are one,
/// and a point of one polygon that lies on another's edge is put into that edge, so no seam is left open.
pub fn weld(polys: &[Vec<Pt>]) -> Mesh {
    const CELL: f64 = 500.0;
    let mut points: Vec<Pt> = Vec::new();
    let mut at: HashMap<(i64, i64), usize> = HashMap::new();
    let mut cell: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut id = |p: Pt, points: &mut Vec<Pt>| -> usize {
        let (x, y) = (round(p[0] * 100.0), round(p[1] * 100.0));
        let k = (x as i64, y as i64);
        if let Some(i) = at.get(&k) {
            return *i;
        }
        points.push([x / 100.0, y / 100.0]);
        let i = points.len() - 1;
        at.insert(k, i);
        let c = ((x / 100.0 / CELL).floor() as i64, (y / 100.0 / CELL).floor() as i64);
        cell.entry(c).or_default().push(i);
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
    let on_edge = |a: usize, b: usize, points: &Vec<Pt>| -> Vec<usize> {
        let (pa, pb) = (points[a], points[b]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let l2 = dx * dx + dy * dy;
        let mut found: Vec<(f64, usize)> = Vec::new();
        let i0 = ((pa[0].min(pb[0]) - 1.0) / CELL).floor() as i64;
        let i1 = ((pa[0].max(pb[0]) + 1.0) / CELL).floor() as i64;
        let j0 = ((pa[1].min(pb[1]) - 1.0) / CELL).floor() as i64;
        let j1 = ((pa[1].max(pb[1]) + 1.0) / CELL).floor() as i64;
        for i in i0..=i1 {
            for j in j0..=j1 {
                if let Some(list) = cell.get(&(i, j)) {
                    for &k in list {
                        if k == a || k == b {
                            continue;
                        }
                        let p = points[k];
                        let t = ((p[0] - pa[0]) * dx + (p[1] - pa[1]) * dy) / l2;
                        if t <= 0.0 || t >= 1.0 {
                            continue;
                        }
                        if ((p[0] - pa[0]) * dy - (p[1] - pa[1]) * dx).abs() / l2.sqrt() < 0.02 {
                            found.push((t, k));
                        }
                    }
                }
            }
        }
        found.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
        found.into_iter().map(|x| x.1).collect()
    };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for r in &rings {
        let mut full: Vec<usize> = Vec::new();
        let mut extra = false;
        for (i, &a) in r.iter().enumerate() {
            let m = on_edge(a, r[(i + 1) % r.len()], &points);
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
            for k in 1..full.len() - 1 {
                tris.push([full[0], full[k], full[k + 1]]);
            }
            continue;
        }
        let mx = r.iter().fold(0.0, |s, &i| s + points[i][0]) / r.len() as f64;
        let my = r.iter().fold(0.0, |s, &i| s + points[i][1]) / r.len() as f64;
        points.push([mx, my]);
        let m = points.len() - 1;
        for k in 0..full.len() {
            tris.push([m, full[k], full[(k + 1) % full.len()]]);
        }
    }
    let tris = tris.into_iter().filter(|t| orient(points[t[0]], points[t[1]], points[t[2]]).abs() > 1e-6).collect();
    Mesh { points, tris }
}
