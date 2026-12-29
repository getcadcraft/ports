//! cutters-shape.js — the Cutting solid's shape as flat geometry (MW.375): its convex prisms, their slice by a plane, and what a slice takes out of a
//! drawn plan or section face. No DOM, no model writing.
//!
//! Ported: `hull`, `convexParts`, `outlineOf`, `prismsOf`, `slice`, `slicesOf`, `outlinesOf`, `shadow`, `cutFlat`, `cutPaths`, `keepFlat`, `keepPaths`,
//! `unionRings` (with the `wallPlanEdges` of wall-plan-graphics.js it stands on, the plain small-group path: the JS's grid-indexed path for big groups
//! gives the same lines in the same order), `featuresOf`, `changes`, `joinRow`, `grown`. The model-reading ones (`addedPrism`, `solidsByHost`) are in
//! solids-model.js (not ported: see the ledger); `cutSectionFaces` is here on the JSON view the page draws.

use serde_json::{Map, Value as J, json};

use crate::draw::cutters_model::{Shape, profile_points};
use crate::draw::cutters_solid::{Tri, V3, section_loops, section_pieces};
use crate::draw::m::{self, V2};
use crate::draw::section_cut_priority::{segment_outside, subtract_convex};
use crate::jsv::jnum;
use crate::util::{M4, apply4};

/// `ROUND_SIDES`: a cylinder is a polygon of this many sides
pub const ROUND_SIDES: usize = 32;

fn cross(o: V2, a: V2, b: V2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `hull(points)`: the convex hull, counter-clockwise (empty under three points or when it degenerates).
pub fn hull(points: &[V2]) -> Vec<V2> {
    let mut p: Vec<V2> = points.to_vec();
    p.sort_by(|a, b| {
        let d = a[0] - b[0];
        let d = if d != 0.0 && !d.is_nan() { d } else { a[1] - b[1] };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    if p.len() < 3 {
        return Vec::new();
    }
    let half = |list: &[V2]| {
        let mut h: Vec<V2> = Vec::new();
        for q in list {
            while h.len() > 1 && cross(h[h.len() - 2], h[h.len() - 1], *q) <= 1e-9 {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut out = half(&p);
    let rev: Vec<V2> = p.iter().rev().copied().collect();
    out.extend(half(&rev));
    if out.len() >= 3 { out } else { Vec::new() }
}
fn is_convex(p: &[V2]) -> bool {
    let mut s = 0.0;
    for i in 0..p.len() {
        let z = cross(p[i], p[(i + 1) % p.len()], p[(i + 2) % p.len()]);
        if z.abs() < 1e-9 {
            continue;
        }
        if s == 0.0 {
            s = m::sign(z);
        } else if m::sign(z) != s {
            return false;
        }
    }
    true
}
/// `convexParts(p)`: a counter-clockwise outline as convex pieces (itself, or ear-clipped triangles).
pub fn convex_parts(p: &[V2]) -> Vec<Vec<V2>> {
    if is_convex(p) {
        return vec![p.to_vec()];
    }
    let mut rest: Vec<V2> = p.to_vec();
    let mut out: Vec<Vec<V2>> = Vec::new();
    let in_tri = |q: V2, a: V2, b: V2, c: V2| cross(a, b, q) > 1e-9 && cross(b, c, q) > 1e-9 && cross(c, a, q) > 1e-9;
    let mut guard = 0;
    while rest.len() > 3 && guard < 500 {
        let mut cut = false;
        let n = rest.len();
        let mut i = 0;
        while i < n && !cut {
            let (ia, ic) = ((i + n - 1) % n, (i + 1) % n);
            let (a, b, c) = (rest[ia], rest[i], rest[ic]);
            let blocked =
                cross(a, b, c) <= 1e-9 || rest.iter().enumerate().any(|(k, q)| k != ia && k != i && k != ic && in_tri(*q, a, b, c));
            if !blocked {
                out.push(vec![a, b, c]);
                rest.remove(i);
                cut = true;
            }
            i += 1;
        }
        if !cut {
            break;
        }
        guard += 1;
    }
    if rest.len() == 3 {
        out.push(rest);
    }
    out
}
/// The input `prismsOf` and `outlineOf` read of a cutter: its size, and for a solid made from another one its mesh in the cutter's axes.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub shape: Shape,
    /// `c.mesh` (shape "solid")
    pub mesh: Vec<Tri>,
    /// `c.solid.problem` ("", "missing", "open", "empty")
    pub problem: String,
}
impl Default for Shape {
    fn default() -> Shape {
        Shape { shape: "box".into(), width: 0.0, depth: 0.0, height: 0.0, diameter: 0.0, points: Vec::new() }
    }
}
/// `outlineOf(c)`: the solid's outline in its own X/Y, counter-clockwise (a cylinder as a polygon of `ROUND_SIDES` sides).
pub fn outline_of(c: &Shape) -> Vec<V2> {
    if c.shape != "cylinder" {
        return profile_points(c);
    }
    (0..ROUND_SIDES)
        .map(|i| {
            let a = (i as f64 / ROUND_SIDES as f64) * 2.0 * std::f64::consts::PI;
            [m::cos(a) * c.diameter / 2.0, m::sin(a) * c.diameter / 2.0]
        })
        .collect()
}
/// One convex prism (or, for a solid made from another one, its whole mesh).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prism {
    pub solid: bool,
    pub missing: bool,
    pub tris: Vec<Tri>,
    pub bottom: Vec<V3>,
    pub top: Vec<V3>,
    /// "cut", "keep", "add" or "" (not set yet)
    pub mode: String,
    pub group: String,
    pub layer: Option<f64>,
}
/// `prismsOf(c, M)`: the solid as convex prisms, in the axes `mat` leads into.
pub fn prisms_of(c: &Source, mat: &M4) -> Vec<Prism> {
    if c.shape.shape == "solid" {
        if c.mesh.is_empty() {
            return Vec::new();
        }
        let tris: Vec<Tri> = c.mesh.iter().map(|t| t.map(|p| apply4(mat, p[0], p[1], p[2]))).collect();
        let bottom: Vec<V3> = tris.iter().flatten().copied().collect();
        return vec![Prism { solid: true, missing: c.problem == "missing", tris, bottom, ..Prism::default() }];
    }
    convex_parts(&outline_of(&c.shape))
        .iter()
        .map(|p| Prism {
            bottom: p.iter().map(|q| apply4(mat, q[0], q[1], 0.0)).collect(),
            top: p.iter().map(|q| apply4(mat, q[0], q[1], c.shape.height)).collect(),
            ..Prism::default()
        })
        .collect()
}
fn edges_of(pr: &Prism) -> Vec<(V3, V3)> {
    let mut out = Vec::new();
    for (i, b) in pr.bottom.iter().enumerate() {
        let j = (i + 1) % pr.bottom.len();
        let top_i = pr.top.get(i).copied().unwrap_or([f64::NAN; 3]);
        let top_j = pr.top.get(j).copied().unwrap_or([f64::NAN; 3]);
        out.push((*b, pr.bottom[j]));
        out.push((top_i, top_j));
        out.push((*b, top_i));
    }
    out
}
/// `slice(prism, o, n, ex, ey)`: where the plane (point `o`, normal `n`) cuts one convex prism, in (ex, ey) coordinates.
pub fn slice(pr: &Prism, o: V3, n: V3, ex: V3, ey: V3) -> Vec<V2> {
    let d = |p: V3| dot3([p[0] - o[0], p[1] - o[1], p[2] - o[2]], n);
    let mut pts: Vec<V3> = Vec::new();
    for (a, b) in edges_of(pr) {
        let (da, db) = (d(a), d(b));
        if (da > 1e-7 && db > 1e-7) || (da < -1e-7 && db < -1e-7) {
            continue;
        }
        let flat = (da - db).abs() < 1e-9;
        let t = if flat { 0.0 } else { da / (da - db) };
        let ss: Vec<f64> = if flat { vec![0.0, 1.0] } else { vec![t] };
        for s in ss {
            pts.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s]);
        }
    }
    hull(&pts.iter().map(|p| [dot3(*p, ex), dot3(*p, ey)]).collect::<Vec<_>>())
}
/// `slicesOf(pr, o, n, ex, ey)`: where the plane cuts one piece of the solid, as convex polygons.
pub fn slices_of(pr: &Prism, o: V3, n: V3, ex: V3, ey: V3) -> Vec<Vec<V2>> {
    if pr.solid {
        return if pr.missing { Vec::new() } else { section_pieces(&pr.tris, o, n, ex, ey) };
    }
    let one = slice(pr, o, n, ex, ey);
    if one.len() >= 3 { vec![one] } else { Vec::new() }
}
/// `outlinesOf(pr, o, n, ex, ey)`: the same cut as outlines (holes and hollows kept), for drawing.
pub fn outlines_of(pr: &Prism, o: V3, n: V3, ex: V3, ey: V3) -> Vec<Vec<V2>> {
    if pr.solid {
        return if pr.missing { Vec::new() } else { section_loops(&pr.tris, o, n, ex, ey) };
    }
    slices_of(pr, o, n, ex, ey)
}
/// `shadow(prism, ex, ey)`: the whole prism projected on (ex, ey).
pub fn shadow(pr: &Prism, ex: V3, ey: V3) -> Vec<V2> {
    hull(&pr.bottom.iter().chain(pr.top.iter()).map(|p| [dot3(*p, ex), dot3(*p, ey)]).collect::<Vec<_>>())
}

/// `box(p)`: [x0, y0, x1, y1] of a polygon
pub fn box_of(p: &[V2]) -> [f64; 4] {
    p.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| {
        [m::min(b[0], q[0]), m::min(b[1], q[1]), m::max(b[2], q[0]), m::max(b[3], q[1])]
    })
}
fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] - 1e-6 && b[0] < a[2] - 1e-6 && a[1] < b[3] - 1e-6 && b[1] < a[3] - 1e-6
}
/// `cutFlat(polys, cuts)`: polys less every convex cut.
pub fn cut_flat(polys: &[Vec<V2>], cuts: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let mut list: Vec<Vec<V2>> = polys.to_vec();
    for c in cuts {
        if c.len() < 3 {
            continue;
        }
        let cb = box_of(c);
        let mut next: Vec<Vec<V2>> = Vec::new();
        for p in &list {
            if meet(box_of(p), cb) {
                next.extend(subtract_convex(p, c));
            } else {
                next.push(p.clone());
            }
        }
        list = next;
    }
    list
}
/// `cutPaths(paths, cuts)`: the parts of polylines outside every cut.
pub fn cut_paths(paths: &[Vec<V2>], cuts: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let mut list: Vec<Vec<V2>> = paths.to_vec();
    for c in cuts {
        if c.len() < 3 {
            continue;
        }
        let mut next: Vec<Vec<V2>> = Vec::new();
        for path in &list {
            for i in 0..path.len().saturating_sub(1) {
                next.extend(segment_outside([path[i], path[i + 1]], c).into_iter().map(|s| s.to_vec()));
            }
        }
        list = next;
    }
    list
}

fn ccw(p: &[V2]) -> Vec<V2> {
    let mut a = 0.0;
    for i in 0..p.len() {
        a += p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1];
    }
    let mut v = p.to_vec();
    if a < 0.0 {
        v.reverse();
    }
    v
}
/// A polygon within a convex one (counter-clockwise).
fn within(poly: &[V2], clip: &[V2]) -> Vec<V2> {
    let mut out: Vec<V2> = poly.to_vec();
    let mut i = 0;
    while i < clip.len() && !out.is_empty() {
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let mut next: Vec<V2> = Vec::new();
        for k in 0..out.len() {
            let (p, q) = (out[k], out[(k + 1) % out.len()]);
            let (dp, dq) = (cross(a, b, p), cross(a, b, q));
            if dp >= -1e-9 {
                next.push(p);
            }
            if (dp > 1e-9 && dq < -1e-9) || (dp < -1e-9 && dq > 1e-9) {
                let t = dp / (dp - dq);
                next.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
        }
        out = next;
        i += 1;
    }
    out
}
fn area_of(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for (i, q) in p.iter().enumerate() {
        s += q[0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * q[1];
    }
    s.abs() / 2.0
}
/// `keepFlat(polys, keep)`: each polygon within each of the convex pieces.
pub fn keep_flat(polys: &[Vec<V2>], keep: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let mut out = Vec::new();
    for p in polys {
        for c in keep {
            let w = within(p, &ccw(c));
            if w.len() >= 3 && area_of(&w) > 1e-3 {
                out.push(w);
            }
        }
    }
    out
}
/// `keepPaths(paths, keep)`: the parts of polylines inside any of the convex pieces.
pub fn keep_paths(paths: &[Vec<V2>], keep: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let mut out: Vec<Vec<V2>> = Vec::new();
    for path in paths {
        for i in 0..path.len().saturating_sub(1) {
            let (p, q) = (path[i], path[i + 1]);
            for raw in keep {
                let c = ccw(raw);
                let (mut t0, mut t1) = (0.0f64, 1.0f64);
                let mut k = 0;
                while k < c.len() && t0 < t1 {
                    let (a, b) = (c[k], c[(k + 1) % c.len()]);
                    let (dp, dq) = (cross(a, b, p), cross(a, b, q));
                    if dp < -1e-9 && dq < -1e-9 {
                        t1 = -1.0;
                    } else if dp < -1e-9 {
                        t0 = m::max(t0, dp / (dp - dq));
                    } else if dq < -1e-9 {
                        t1 = m::min(t1, dp / (dp - dq));
                    }
                    k += 1;
                }
                if t1 - t0 > 1e-7 {
                    out.push(vec![
                        [p[0] + (q[0] - p[0]) * t0, p[1] + (q[1] - p[1]) * t0],
                        [p[0] + (q[0] - p[0]) * t1, p[1] + (q[1] - p[1]) * t1],
                    ]);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------- wall-plan-graphics.js wallPlanEdges
fn near(x: V2, y: V2) -> bool {
    m::hypot(x[0] - y[0], x[1] - y[1]) < 1e-7
}
/// `unionEdges(polys)` (wall-plan-graphics.js): the outline edges of the union of polygons, without node-grid quantization.
fn union_edges(polys: &[Vec<V2>]) -> Vec<[V2; 2]> {
    let mut edges: Vec<[V2; 2]> = Vec::new();
    for p in polys {
        for (i, a) in p.iter().enumerate() {
            edges.push([*a, p[(i + 1) % p.len()]]);
        }
    }
    let inside = |p: V2| polys.iter().any(|poly| m::in_poly(p[0], p[1], poly));
    let mut out: Vec<[V2; 2]> = Vec::new();
    for [a, b] in edges.iter().copied() {
        let d = m::sub(b, a);
        let l = m::hypot(d[0], d[1]);
        if l < 1e-9 {
            continue;
        }
        let mut cuts: Vec<f64> = vec![0.0, 1.0];
        for [c, e] in edges.iter().copied() {
            let v = m::sub(e, c);
            let ca = m::sub(c, a);
            let den = m::cross(d, v);
            if den.abs() < 1e-12 * l * m::hypot(v[0], v[1]) {
                if m::cross(ca, d).abs() > 1e-7 * l {
                    continue;
                }
                for q in [c, e] {
                    let t = ((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (l * l);
                    if t > 0.0 && t < 1.0 {
                        cuts.push(t);
                    }
                }
            } else {
                let t = m::cross(ca, v) / den;
                let u = m::cross(ca, d) / den;
                if t > 0.0 && t < 1.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        for i in 0..cuts.len().saturating_sub(1) {
            let (t0, t1) = (cuts[i], cuts[i + 1]);
            if (t1 - t0) * l < 1e-7 {
                continue;
            }
            let mid = [a[0] + d[0] * (t0 + t1) / 2.0, a[1] + d[1] * (t0 + t1) / 2.0];
            let h = m::min(0.001, (t1 - t0) * l / 4.0);
            let n = [-d[1] / l * h, d[0] / l * h];
            if inside([mid[0] + n[0], mid[1] + n[1]]) == inside([mid[0] - n[0], mid[1] - n[1]]) {
                continue;
            }
            let p = [a[0] + d[0] * t0, a[1] + d[1] * t0];
            let q = [a[0] + d[0] * t1, a[1] + d[1] * t1];
            if !out.iter().any(|[x, y]| (near(p, *x) && near(q, *y)) || (near(p, *y) && near(q, *x))) {
                out.push([p, q]);
            }
        }
    }
    out
}
/// `wallPlanEdges(rows)` (wall-plan-graphics.js): union only touching envelope pieces; rings (the piece itself) or two-point boundary paths.
/// `rows` are the `pieces` of each row (a row's `joinFill` already appended).
pub fn wall_plan_edges(pieces: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let boxes: Vec<[f64; 4]> = pieces
        .iter()
        .map(|p| {
            [
                m::min_of(p.iter().map(|q| q[0])),
                m::min_of(p.iter().map(|q| q[1])),
                m::max_of(p.iter().map(|q| q[0])),
                m::max_of(p.iter().map(|q| q[1])),
            ]
        })
        .collect();
    let mut seen = vec![false; pieces.len()];
    let mut out: Vec<Vec<V2>> = Vec::new();
    for i in 0..pieces.len() {
        if seen[i] {
            continue;
        }
        let mut group = vec![i];
        seen[i] = true;
        let mut k = 0;
        while k < group.len() {
            for j in 0..pieces.len() {
                if seen[j] {
                    continue;
                }
                let (a, b) = (boxes[group[k]], boxes[j]);
                // boxes are [x0, y0, x1, y1]
                if a[0] <= b[2] + 1e-6 && a[2] >= b[0] - 1e-6 && a[1] <= b[3] + 1e-6 && a[3] >= b[1] - 1e-6 {
                    seen[j] = true;
                    group.push(j);
                }
            }
            k += 1;
        }
        if group.len() == 1 {
            out.push(pieces[i].clone());
        } else {
            let ps: Vec<Vec<V2>> = group.iter().map(|j| pieces[*j].clone()).collect();
            out.extend(union_edges(&ps).into_iter().map(|e| e.to_vec()));
        }
    }
    out
}
/// `unionRings(polys)`: the outline of the union of polygons, as closed rings.
pub fn union_rings(polys: &[Vec<V2>]) -> Vec<Vec<V2>> {
    if polys.len() < 2 {
        return polys.to_vec();
    }
    let mut rings: Vec<Vec<V2>> = Vec::new();
    let mut open: Vec<Vec<V2>> = Vec::new();
    let same = |a: V2, b: V2| (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05;
    for e in wall_plan_edges(polys) {
        if e.len() > 2 {
            rings.push(e);
        } else {
            open.push(e);
        }
    }
    while let Some(e0) = open.pop() {
        if e0.len() < 2 {
            continue;
        }
        let mut ring: Vec<V2> = e0;
        for _ in 0..10000 {
            let end = ring[ring.len() - 1];
            if ring.len() > 2 && same(end, ring[0]) {
                ring.pop();
                break;
            }
            let Some(i) = open.iter().position(|e| same(e[0], end) || same(e[1], end)) else { break };
            let e = open.remove(i);
            ring.push(if same(e[0], end) { e[1] } else { e[0] });
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    rings
}

// ---------------------------------------------------------------------------------------------------- MW.1522 features
/// One added solid's slice: the layer it was made of (None: the thickest) and its convex pieces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Add {
    pub layer: Option<f64>,
    pub polys: Vec<Vec<V2>>,
}
/// `featuresOf(...)`: what a plane cuts of the prisms, sorted by what each does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    pub adds: Vec<Add>,
    pub keeps: Vec<Vec<Vec<V2>>>,
    pub cuts: Vec<Vec<V2>>,
}
/// `featuresOf(prisms, o, n, ex, ey)`
pub fn features_of(prisms: &[Prism], o: V3, n: V3, ex: V3, ey: V3) -> Features {
    let mut f = Features::default();
    let mut keeps: Vec<(String, Vec<Vec<V2>>)> = Vec::new();
    for pr in prisms {
        let polys = slices_of(pr, o, n, ex, ey);
        if pr.mode == "add" {
            if !polys.is_empty() {
                f.adds.push(Add { layer: pr.layer, polys });
            }
        } else if pr.mode == "keep" {
            match keeps.iter_mut().find(|(g, _)| *g == pr.group) {
                Some((_, v)) => v.extend(polys),
                None => keeps.push((pr.group.clone(), polys)),
            }
        } else {
            f.cuts.extend(polys);
        }
    }
    f.keeps = keeps.into_iter().map(|(_, v)| v).collect();
    f
}
/// `changes(f)`
pub fn changes(f: &Features) -> bool {
    f.adds.len() + f.keeps.len() + f.cuts.len() > 0
}
/// `grown(p, d)`: a convex polygon grown by `d` round its middle (so that its own edges count as inside it).
pub fn grown(p: &[V2], d: f64) -> Vec<V2> {
    let n = p.len() as f64;
    let c = [p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n];
    p.iter()
        .map(|q| {
            let h = m::hypot(q[0] - c[0], q[1] - c[1]);
            let l = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
            [c[0] + (q[0] - c[0]) * (1.0 + d * 1.5 / l), c[1] + (q[1] - c[1]) * (1.0 + d * 1.5 / l)]
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------- JSON rows
fn pt(v: &J) -> V2 {
    [v.get(0).and_then(J::as_f64).unwrap_or(f64::NAN), v.get(1).and_then(J::as_f64).unwrap_or(f64::NAN)]
}
/// A JSON list of polygons (or paths) as points.
pub fn polys_of(v: Option<&J>) -> Vec<Vec<V2>> {
    v.and_then(J::as_array)
        .map(|a| a.iter().map(|p| p.as_array().map(|q| q.iter().map(pt).collect()).unwrap_or_default()).collect())
        .unwrap_or_default()
}
/// The same as JSON.
pub fn polys_json(p: &[Vec<V2>]) -> J {
    J::Array(p.iter().map(|r| J::Array(r.iter().map(|q| json!([jnum(q[0]), jnum(q[1])])).collect())).collect())
}
fn has_len(v: Option<&J>) -> bool {
    v.and_then(J::as_array).is_some_and(|a| !a.is_empty())
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) | Some(J::Bool(false)) => false,
        Some(J::String(s)) => !s.is_empty(),
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        _ => true,
    }
}
/// The page's hatch function: `(polygon, layer) → numbers`.
pub type Hatch<'a> = &'a dyn Fn(&[V2], &J) -> Vec<J>;

/// `joinRow(row, key, f, hatch)`: a drawn wall row (plan: key "pieces"; section: "loops") with solids added (joined to their layer without a seam), kept
/// inside and cut out, in that order (MW.1522). `row` is the row as JSON; `layers` is `[{ index, polys, hatch, fill, ... }]`, `boundaries` is
/// `[{ paths, ... }]`.
pub fn join_row(row: &J, key: &str, f: &Features, hatch: Option<Hatch>) -> J {
    let mut out: Map<String, J> = row.as_object().cloned().unwrap_or_default();
    let mut faces = polys_of(row.get(key));
    let mut layers: Option<Vec<Map<String, J>>> =
        row.get("layers").and_then(J::as_array).map(|a| a.iter().map(|l| l.as_object().cloned().unwrap_or_default()).collect());
    let mut lines: Vec<Map<String, J>> = row
        .get("boundaries")
        .and_then(J::as_array)
        .map(|a| a.iter().map(|l| l.as_object().cloned().unwrap_or_default()).collect())
        .unwrap_or_default();
    let lp = |l: &Map<String, J>| polys_of(l.get("polys"));
    let paths_of = |b: &Map<String, J>| polys_of(b.get("paths"));
    for a in &f.adds {
        let mut nf = cut_flat(&faces, &a.polys);
        nf.extend(a.polys.iter().cloned());
        faces = nf;
        let Some(ls) = layers.as_mut() else { continue };
        let mine_ix = {
            let found = ls.iter().position(|l| match a.layer {
                Some(n) => l.get("index").and_then(J::as_f64) == Some(n),
                None => l.get("index") == Some(&J::Null),
            });
            found.or_else(|| {
                let mut best: Option<usize> = None;
                for (i, l) in ls.iter().enumerate() {
                    if best.is_none_or(|b| lp(l).len() > lp(&ls[b]).len()) {
                        best = Some(i);
                    }
                }
                best
            })
        };
        for l in ls.iter_mut() {
            let np = cut_flat(&lp(l), &a.polys);
            l.insert("polys".into(), polys_json(&np));
        }
        for b in lines.iter_mut() {
            let np = cut_paths(&paths_of(b), &a.polys);
            b.insert("paths".into(), polys_json(&np));
        }
        let Some(mi) = mine_ix else { continue };
        let mut mp = lp(&ls[mi]);
        mp.extend(a.polys.iter().cloned());
        ls[mi].insert("polys".into(), polys_json(&mp));
        // where the added material lies against another layer a line parts them; against its own layer there is none
        let rings: Vec<Vec<V2>> = union_rings(&mp)
            .into_iter()
            .map(|r| {
                let mut r = r;
                if let Some(f0) = r.first().copied() {
                    r.push(f0);
                }
                r
            })
            .collect();
        let grown_polys: Vec<Vec<V2>> = a.polys.iter().map(|p| grown(p, 0.5)).collect();
        let mut b = Map::new();
        b.insert("added".into(), J::Bool(true));
        b.insert("paths".into(), polys_json(&keep_paths(&rings, &grown_polys)));
        lines.push(b);
    }
    for k in &f.keeps {
        faces = keep_flat(&faces, k);
        if let Some(ls) = layers.as_mut() {
            for l in ls.iter_mut() {
                let np = keep_flat(&lp(l), k);
                l.insert("polys".into(), polys_json(&np));
            }
        }
        for b in lines.iter_mut() {
            let np = keep_paths(&paths_of(b), k);
            b.insert("paths".into(), polys_json(&np));
        }
    }
    if !f.cuts.is_empty() {
        faces = cut_flat(&faces, &f.cuts);
        if let Some(ls) = layers.as_mut() {
            for l in ls.iter_mut() {
                let np = cut_flat(&lp(l), &f.cuts);
                l.insert("polys".into(), polys_json(&np));
            }
        }
        for b in lines.iter_mut() {
            let np = cut_paths(&paths_of(b), &f.cuts);
            b.insert("paths".into(), polys_json(&np));
        }
    }
    out.insert(key.into(), polys_json(&faces));
    if let Some(ls) = layers {
        let orig: Vec<J> = row.get("layers").and_then(J::as_array).cloned().unwrap_or_default();
        let mapped: Vec<J> = ls
            .into_iter()
            .map(|mut l| {
                let want = has_len(l.get("hatch")) || (truthy(l.get("fill")) && l.get("fill") != Some(&json!("none")) && hatch.is_some());
                let h: Vec<J> = if want {
                    let had = orig.iter().any(|x| x.get("index") == l.get("index") && has_len(x.get("hatch")));
                    match hatch {
                        Some(hf) if had => {
                            let lj = J::Object(l.clone());
                            lp(&l).iter().flat_map(|p| hf(p, &lj)).collect()
                        }
                        _ => Vec::new(),
                    }
                } else {
                    Vec::new()
                };
                l.insert("hatch".into(), J::Array(h));
                J::Object(l)
            })
            .collect();
        out.insert("layers".into(), J::Array(mapped));
        out.insert("boundaries".into(), J::Array(lines.into_iter().filter(|b| !paths_of(b).is_empty()).map(J::Object).collect()));
    }
    J::Object(out)
}

/// `cutSectionFaces(view, byKey, cut, dir, hatch)`: the section view with the walls' analytic cut faces changed by the solids. `view` is the page's
/// JSON (`cuts: [{ key, source, loops, ... }]`, `lines: [[x0, y0, x1, y1, ...]]`); `cut_o` is `cut.o`'s x and y, `dir` the way it looks (plan).
pub fn cut_section_faces(
    view: &J,
    by_key: &std::collections::HashMap<String, Vec<Prism>>,
    cut_o: Option<V2>,
    dir: V2,
    hatch: Option<Hatch>,
) -> J {
    let cuts = view.get("cuts").and_then(J::as_array);
    let Some(cut_o) = cut_o else { return view.clone() };
    let any = cuts.is_some_and(|cs| cs.iter().any(|c| c.get("key").and_then(J::as_str).is_some_and(|k| by_key.contains_key(k))));
    if by_key.is_empty() || !any {
        return view.clone();
    }
    let cuts = cuts.cloned().unwrap_or_default();
    let right: V3 = [dir[1], -dir[0], 0.0];
    let up: V3 = [0.0, 0.0, 1.0];
    let n: V3 = [dir[0], dir[1], 0.0];
    let o: V3 = [cut_o[0], cut_o[1], 0.0];
    let mut solid_now: Vec<Vec<V2>> = Vec::new(); // the added parts of cut faces: what lies behind them is not seen through them
    let mut new_cuts: Vec<J> = Vec::new();
    for c in &cuts {
        let key = c.get("key").and_then(J::as_str).unwrap_or("");
        let empty: Vec<Prism> = Vec::new();
        let mut f = features_of(by_key.get(key).unwrap_or(&empty), o, n, right, up);
        if c.get("source").and_then(J::as_str) != Some("authored-wall") {
            f.adds = Vec::new(); // a face cut from the mesh has what was added in it already
        }
        if !changes(&f) {
            new_cuts.push(c.clone());
            continue;
        }
        let mut row = join_row(c, "loops", &f, hatch);
        if !f.adds.is_empty() {
            for a in &f.adds {
                solid_now.extend(a.polys.iter().cloned());
            }
            let loops = union_rings(&polys_of(row.get("loops"))); // one outline: no seam between the wall and what was added
            if let Some(o) = row.as_object_mut() {
                o.insert("loops".into(), polys_json(&loops));
            }
        }
        new_cuts.push(row);
    }
    let mut out: Map<String, J> = view.as_object().cloned().unwrap_or_default();
    if !solid_now.is_empty()
        && let Some(lines) = view.get("lines").and_then(J::as_array)
    {
        let mut nl: Vec<J> = Vec::new();
        for l in lines {
            let a = l.as_array().cloned().unwrap_or_default();
            let g = |i: usize| a.get(i).and_then(J::as_f64).unwrap_or(f64::NAN);
            for seg in cut_paths(&[vec![[g(0), g(1)], [g(2), g(3)]]], &solid_now) {
                if seg.len() < 2 {
                    continue;
                }
                let mut r = vec![jnum(seg[0][0]), jnum(seg[0][1]), jnum(seg[1][0]), jnum(seg[1][1])];
                r.extend(a.iter().skip(4).cloned());
                nl.push(J::Array(r));
            }
        }
        out.insert("lines".into(), J::Array(nl));
    }
    out.insert("cuts".into(), J::Array(new_cuts.into_iter().filter(|c| has_len(c.get("loops"))).collect()));
    J::Object(out)
}
