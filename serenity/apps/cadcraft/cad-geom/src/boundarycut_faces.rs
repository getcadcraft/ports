//! boundarycut-faces.js (CadCraft 0.17.0): BOUNDARYCUT on open surfaces: face sheets, polygon / polyface meshes and tessellated
//! surfaces cut at the boundary pushed along `d`. Points are `[x, y, z]` in metres; a face is `{ loops: [outer, ...holes], color? }`.
//!
//! - [`face_triangles`]: a face as triangles (the outer loop with its holes, ear-cut in its own plane)
//! - [`cut_faces`]: `keep` `"in"` | `"out"`. A face wholly kept is returned as it is; one the boundary crosses is clipped to flat faces
//!   (in its own plane, so no inner edges are made); nothing is ever capped.
//! - [`mesh_item_faces`]: the faces of a kept POLYLINE_MESH / POLYLINE_PFACE (vertices in drawing units × k)
//! - [`acis_triangles`]: the triangles of tessellated ACIS bodies
//!
//! Where the JS throws on a face with no outer loop, the Rust reads it as having no triangles (the face is kept as it is).

use crate::boundarycut::{V3, across_view, clip_tris_by_prism, prism_relation};
use crate::earcut::earcut;
use crate::jsmath::hypot3;
use crate::region2d::region_boolean;
use crate::xclip::inside_poly;
use cc_cad::entity::{Entity, Geo, Poly, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

/// A face: its loops (the first is the outer one, the others holes) and its colour when it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub loops: Vec<Vec<V3>>,
    pub color: Option<Value>,
}
impl Face {
    pub fn new(loops: Vec<Vec<V3>>) -> Face {
        Face { loops, color: None }
    }
    fn with_color(&self, loops: Vec<Vec<V3>>) -> Face {
        Face { loops, color: self.color.clone().filter(|c| js::truthy(Some(c))) }
    }
}
/// What [`cut_faces`] answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub faces: Vec<Face>,
    pub clipped: usize,
    pub removed: usize,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Newell normal (unit) of a ring.
fn normal(ring: &[V3]) -> V3 {
    let mut n = [0.0, 0.0, 0.0];
    let Some(o) = ring.first().copied() else { return unit(n) };
    for (i, p) in ring.iter().enumerate() {
        let q = ring.get((i + 1) % ring.len()).copied().unwrap_or(o);
        let (a, b) = (sub(*p, o), sub(q, o));
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    unit(n)
}
/// Axes u, v in the plane with normal n, u × v = n.
fn axes(n: V3) -> (V3, V3) {
    let u = unit(cross(if n[2].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] }, n));
    (u, cross(n, u))
}

/// `faceTriangles(face)`: triangles `[[a, b, c], ...]`.
pub fn face_triangles(face: &Face) -> Vec<[V3; 3]> {
    let Some(outer) = face.loops.first() else { return Vec::new() };
    let Some(o) = outer.first().copied() else { return Vec::new() };
    let n = normal(outer);
    let (u, v) = axes(n);
    let (mut all, mut flat, mut holes): (Vec<V3>, Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
    for (i, l) in face.loops.iter().enumerate() {
        if i > 0 {
            holes.push(all.len());
        }
        for p in l {
            all.push(*p);
            let q = sub(*p, o);
            flat.push(dot(q, u));
            flat.push(dot(q, v));
        }
    }
    let idx = earcut(&flat, &holes);
    let mut out = Vec::new();
    for t in idx.chunks_exact(3) {
        let at = |k: usize| t.get(k).and_then(|i| all.get(*i)).copied().unwrap_or([f64::NAN; 3]);
        out.push([at(0), at(1), at(2)]);
    }
    out
}

fn size_of(outer: &[V3], o: V3) -> f64 {
    outer.iter().fold(0.0, |s, p| js::max(s, len(sub(*p, o))))
}
fn is_flat(face: &Face, n: V3) -> bool {
    let Some(outer) = face.loops.first() else { return true };
    let Some(o) = outer.first().copied() else { return true };
    let tol = js::max(1e-9, size_of(outer, o) * 1e-6);
    face.loops.iter().all(|l| l.iter().all(|p| dot(n, sub(*p, o)).abs() <= tol))
}

fn area2(pts: &[P2]) -> f64 {
    let mut s = 0.0;
    for (i, a) in pts.iter().enumerate() {
        let b = pts.get((i + 1) % pts.len()).copied().unwrap_or(*a);
        s += a.x * b.y - b.x * a.y;
    }
    s / 2.0
}

/// Loops in one plane → `[[outer, ...holes]]` by containment (even depth = outer), outer counter-clockwise, holes clockwise.
fn nest(loops: Vec<Vec<P2>>) -> Vec<Vec<Vec<P2>>> {
    struct L {
        pts: Vec<P2>,
        a: f64,
        depth: usize,
        parent: Option<usize>,
    }
    let mut list: Vec<L> = loops
        .into_iter()
        .map(|pts| L { a: area2(&pts).abs(), pts, depth: 0, parent: None })
        .filter(|l| l.pts.len() >= 3 && l.a > 0.0)
        .collect();
    list.sort_by(|a, b| b.a.total_cmp(&a.a));
    for i in 0..list.len() {
        let m = match (list.get(i).and_then(|l| l.pts.first()), list.get(i).and_then(|l| l.pts.get(1))) {
            (Some(p), Some(q)) => P2::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0),
            _ => continue,
        };
        let around: Vec<usize> = (0..i).filter(|j| list.get(*j).is_some_and(|o| inside_poly(m, &o.pts))).collect();
        if let Some(l) = list.get_mut(i) {
            l.depth = around.len();
            l.parent = around.last().copied();
        }
    }
    let mut out: Vec<Vec<Vec<P2>>> = Vec::new();
    let mut ring_of: Vec<Option<usize>> = vec![None; list.len()];
    for (i, l) in list.iter().enumerate() {
        let ccw = area2(&l.pts) > 0.0;
        let hole = l.depth % 2 == 1;
        let pts: Vec<P2> = if ccw == hole { l.pts.iter().rev().copied().collect() } else { l.pts.clone() };
        if !hole {
            if let Some(slot) = ring_of.get_mut(i) {
                *slot = Some(out.len());
            }
            out.push(vec![pts]);
        } else if let Some(r) = l.parent.and_then(|p| ring_of.get(p).copied().flatten()).and_then(|k| out.get_mut(k)) {
            r.push(pts);
        }
    }
    out
}

fn poly(pts: Vec<P2>) -> Entity {
    Entity::new(Geo::Poly(Poly { pts: pts.iter().map(|p| Vertex::new(p.x, p.y, 0.0)).collect(), closed: Some(true) }))
}
/// A flat face the boundary crosses, cut in its own plane → faces, or None when that cannot be done (seen edge-on).
fn cut_flat(face: &Face, n: V3, ring: &[V3], d: V3, keep: &str) -> Option<Vec<Face>> {
    let nd = dot(n, d);
    if nd.abs() < 1e-3 || !is_flat(face, n) {
        return None;
    }
    let (u, v) = axes(n);
    let outer = face.loops.first()?;
    let o = outer.first().copied()?;
    // the 2D region boolean has tolerances sized for drawing units: a face a few millimetres across (given in metres) is scaled up
    let size = size_of(outer, o);
    let s = 1000.0 / if size == 0.0 || size.is_nan() { 1.0 } else { size };
    let to2d = |p: V3| {
        let q = sub(p, o);
        P2::new(dot(q, u) * s, dot(q, v) * s)
    };
    let along: Vec<P2> = ring
        .iter()
        .map(|p| {
            let t = dot(n, sub(o, *p)) / nd;
            to2d([p[0] + d[0] * t, p[1] + d[1] * t, p[2] + d[2] * t])
        })
        .collect();
    let a: Vec<Entity> = face.loops.iter().map(|l| poly(l.iter().map(|p| to2d(*p)).collect())).collect();
    let r = match region_boolean(if keep == "in" { "intersect" } else { "subtract" }, &a, &[poly(along)]) {
        Ok(r) => r,
        Err("apart" | "nothing") => return Some(Vec::new()),
        Err(_) => return None,
    };
    let back = |p: &P2| -> V3 {
        [o[0] + (u[0] * p.x + v[0] * p.y) / s, o[1] + (u[1] * p.x + v[1] * p.y) / s, o[2] + (u[2] * p.x + v[2] * p.y) / s]
    };
    let loops: Vec<Vec<P2>> = r
        .iter()
        .map(|l| match &l.geo {
            Geo::Poly(pl) => pl.pts.iter().map(|v| P2::new(v.x, v.y)).collect(),
            _ => Vec::new(),
        })
        .collect();
    Some(nest(loops).into_iter().map(|rings| face.with_color(rings.iter().map(|r| r.iter().map(back).collect()).collect())).collect())
}

/// `cutFaces(faces, ring, d, keep)`: `keep` is `"in"` or `"out"`.
pub fn cut_faces(faces: &[Face], ring: &[V3], d: V3, keep: &str) -> Cut {
    let mut out = Cut { faces: Vec::new(), clipped: 0, removed: 0 };
    if across_view(ring, d).is_none() {
        out.faces = faces.to_vec();
        return out;
    }
    for face in faces {
        let tris = face_triangles(face);
        if tris.is_empty() {
            out.faces.push(face.clone());
            continue;
        }
        let rel = prism_relation(&tris, ring, d);
        if rel == keep {
            out.faces.push(face.clone());
            continue;
        }
        if rel != "cross" {
            out.removed += 1;
            continue;
        }
        let flat = cut_flat(face, normal(face.loops.first().map_or(&[][..], Vec::as_slice)), ring, d, keep)
            .unwrap_or_else(|| clip_tris_by_prism(&tris, ring, d, keep).into_iter().map(|t| face.with_color(vec![t.to_vec()])).collect());
        if flat.is_empty() {
            out.removed += 1;
            continue;
        }
        out.clipped += 1;
        out.faces.extend(flat);
    }
    out
}

/// `x | 0`
fn to_i32(v: Option<&Value>) -> i32 {
    let f = v.map_or(f64::NAN, js::to_number);
    if !f.is_finite() {
        return 0;
    }
    let m = f.trunc().rem_euclid(4_294_967_296.0);
    if m >= 2_147_483_648.0 { (m - 4_294_967_296.0) as i32 } else { m as i32 }
}

/// `meshItemFaces(item, k)`: the faces of a kept POLYLINE_MESH / POLYLINE_PFACE (`item.mesh`: `vertices` flat, drawing units × k).
pub fn mesh_item_faces(item: &Value, k: f64) -> Vec<Face> {
    let mut faces: Vec<Face> = Vec::new();
    let m = item.get("mesh");
    let v: Vec<f64> = m
        .and_then(|m| m.get("vertices"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|x| js::to_number(x)).collect())
        .unwrap_or_default();
    let nv = v.len() / 3;
    let at = |i: usize| -> V3 {
        let g = |o: usize| v.get(3 * i + o).copied().unwrap_or(f64::NAN) * k;
        [g(0), g(1), g(2)]
    };
    let add = |idx: &[usize], faces: &mut Vec<Face>| {
        let mut pts: Vec<V3> = Vec::new();
        for i in idx {
            let p = at(*i);
            if pts.last().is_none_or(|q| len(sub(p, *q)) > 1e-9) {
                pts.push(p);
            }
        }
        if pts.len() > 1 && pts.first().zip(pts.last()).is_some_and(|(a, b)| len(sub(*a, *b)) <= 1e-9) {
            pts.pop();
        }
        if pts.len() < 3 {
            return;
        }
        // a warped quad goes as its two triangles
        if let [a, b, c, d] = pts.as_slice()
            && !is_flat(&Face::new(vec![pts.clone()]), normal(&pts))
        {
            faces.push(Face::new(vec![vec![*a, *b, *c]]));
            faces.push(Face::new(vec![vec![*a, *c, *d]]));
        } else {
            faces.push(Face::new(vec![pts]));
        }
    };
    if item.get("type").and_then(Value::as_str) == Some("POLYLINE_PFACE") {
        for f in m.and_then(|m| m.get("faces")).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
            let list = f.get("indices").filter(|x| js::truthy(Some(x))).unwrap_or(f);
            let mut idx: Vec<usize> = Vec::new();
            for x in list.as_array().map(Vec::as_slice).unwrap_or_default().iter().take(4) {
                let x = js::to_number(x);
                if x == 0.0 || x.is_nan() {
                    break;
                }
                let i = x.abs() - 1.0;
                if i < nv as f64 {
                    idx.push(i as usize);
                }
            }
            add(&idx, &mut faces);
        }
        return faces;
    }
    let (mm, nn) = (to_i32(m.and_then(|m| m.get("m"))), to_i32(m.and_then(|m| m.get("n"))));
    let flags = to_i32(m.and_then(|m| m.get("flags")));
    let (closed_m, closed_n) = (flags & 1 != 0, flags & 32 != 0);
    if mm < 2 || nn < 2 || i64::from(mm) * i64::from(nn) != nv as i64 {
        return faces;
    }
    let (mm, nn) = (mm as usize, nn as usize);
    for i in 0..(if closed_m && mm > 2 { mm } else { mm - 1 }) {
        for j in 0..(if closed_n && nn > 2 { nn } else { nn - 1 }) {
            let (i1, j1) = ((i + 1) % mm, (j + 1) % nn);
            add(&[i * nn + j, i1 * nn + j, i1 * nn + j1, i * nn + j1], &mut faces);
        }
    }
    faces
}

/// A tessellated ACIS body: vertex positions (flat) and triangle corner indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TessBody {
    pub positions: Vec<f64>,
    pub triangles: Vec<usize>,
}
/// `acisTriangles(bodies, k)`
pub fn acis_triangles(bodies: &[TessBody], k: f64) -> Vec<[V3; 3]> {
    let mut out = Vec::new();
    for b in bodies {
        let at = |i: usize| -> V3 {
            let g = |o: usize| b.positions.get(3 * i + o).copied().unwrap_or(f64::NAN) * k;
            [g(0), g(1), g(2)]
        };
        for t in b.triangles.chunks_exact(3) {
            let c = |j: usize| t.get(j).copied().unwrap_or(usize::MAX);
            out.push([at(c(0)), at(c(1)), at(c(2))]);
        }
    }
    out
}
