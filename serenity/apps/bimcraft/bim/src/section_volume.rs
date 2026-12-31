//! `section-volume.js` (0.5 WL.1): free-form section volumes, DOM-free. A volume is a UNION of convex cells; what is
//! inside any cell is kept. A cell is a box with each face tilted on its own and extra planes cutting it further.
//!
//! Untrusted input ([`clean_cell`], [`clean_volume`]), the planes of a cell ([`cell_planes`]), the tests
//! [`inside`] / [`inside_any`], the cell's outline ([`polyhedron`]), [`plane_from_point`], the clip specs
//! ([`model_spec`], [`cap_spec`], [`spec_key`], [`clip_glsl`]) and the box grips ([`box_grips`], [`drag_delta`],
//! [`drag_box`]). IFC axes (X east, Y north, Z up), metres.

use std::collections::BTreeSet;

use serde_json::Value as J;

use crate::js::hypot3;
use crate::jsv::{fin, get};

type V3 = [f64; 3];

pub const FACES: [&str; 6] = ["x0", "x1", "y0", "y1", "z0", "z1"];
pub const MAX_TILT: f64 = 80.0;
pub const MAX_CELLS: usize = 8;
pub const MAX_PLANES: usize = 6;
const EPS: f64 = 1e-7;

/// The two in-plane axes each face leans along (0 = X, 1 = Y, 2 = Z).
pub fn face_axes(face: &str) -> [usize; 2] {
    match face {
        "x0" | "x1" => [1, 2],
        "y0" | "y1" => [0, 2],
        _ => [0, 1],
    }
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// geom-vec.js `unit3`: a / |a|, a zero (or NaN) length divides by 1.
fn unit(a: V3) -> V3 {
    let l = hypot3(a[0], a[1], a[2]);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    crate::js::max(lo, crate::js::min(hi, v))
}
fn rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}
fn deg(r: f64) -> f64 {
    r * 180.0 / std::f64::consts::PI
}

/// An extra plane: outward direction by azimuth (° from +X towards +Y) and elevation (° up), `off` metres from the
/// box's centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtraPlane {
    pub az: f64,
    pub el: f64,
    pub off: f64,
}

/// An axis-aligned box, metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxM {
    pub min: V3,
    pub max: V3,
}

/// A cell: a box, the tilt `[a, b]` (degrees) of the faces that have one (in `FACES` order) and extra planes.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub b: BoxM,
    pub tilt: Vec<(&'static str, [f64; 2])>,
    pub planes: Vec<ExtraPlane>,
}

/// One plane of a cell: outward unit normal, a point on it, and which face (or extra plane) it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    pub n: V3,
    pub p: V3,
    pub face: Option<&'static str>,
    pub extra: Option<usize>,
}

/// `v?.[k]` on a JSON value as JavaScript reads it: an array's item, a string's UTF-16 unit, an object's key.
fn at(v: Option<&J>, k: usize) -> Option<J> {
    match v? {
        J::Array(a) => a.get(k).cloned(),
        J::String(s) => s.encode_utf16().nth(k).map(|u| J::String(String::from_utf16_lossy(&[u]))),
        J::Object(m) => m.get(&k.to_string()).cloned(),
        _ => None,
    }
}

/// `cleanCell(raw, size)`: a cell from untrusted input; `size` = the model's size [X, Y, Z] (m): the box is kept inside
/// [0, size] (an infinite or missing size leaves it free up to 1e9).
pub fn clean_cell(raw: &J, size: V3) -> Cell {
    let empty = serde_json::Map::new();
    let r = raw.as_object().unwrap_or(&empty);
    let b = r.get("box").and_then(J::as_object).unwrap_or(&empty);
    let mut min = [0.0; 3];
    let mut max = [0.0; 3];
    for k in 0..3 {
        let sk = size[k];
        let s = if sk.is_finite() { sk.max(0.0) } else { f64::INFINITY };
        let top = if s.is_finite() { s } else { 1e9 };
        let lo = clamp(fin(at(b.get("min"), k).as_ref(), 0.0), 0.0, top);
        let hi = clamp(fin(at(b.get("max"), k).as_ref(), if s.is_finite() { s } else { lo }), 0.0, top);
        min[k] = lo.min(hi);
        max[k] = lo.max(hi);
    }
    let mut tilt: Vec<(&'static str, [f64; 2])> = Vec::new();
    if let Some(t) = r.get("tilt").and_then(J::as_object) {
        for f in FACES {
            if let Some(J::Array(v)) = t.get(f) {
                let a = clamp(fin(v.first(), 0.0), -MAX_TILT, MAX_TILT);
                let c = clamp(fin(v.get(1), 0.0), -MAX_TILT, MAX_TILT);
                if a != 0.0 || c != 0.0 {
                    tilt.push((f, [a, c]));
                }
            }
        }
    }
    let mut planes = Vec::new();
    if let Some(J::Array(list)) = r.get("planes") {
        for p in list.iter().take(MAX_PLANES) {
            let pv = match p {
                J::Object(_) | J::Array(_) => p,
                _ => continue,
            };
            let g = |k: &str| fin(get(pv, k), 0.0);
            planes.push(ExtraPlane {
                az: ((g("az") % 360.0) + 360.0) % 360.0,
                el: clamp(g("el"), -90.0, 90.0),
                off: clamp(g("off"), -1e6, 1e6),
            });
        }
    }
    Cell { b: BoxM { min, max }, tilt, planes }
}

/// `cleanVolume(raw, size)`: a list of cells (at least one when `size` is given: the whole model).
pub fn clean_volume(raw: &J, size: Option<V3>) -> Vec<Cell> {
    let sz = size.unwrap_or([f64::INFINITY; 3]);
    let mut list: Vec<Cell> = match raw {
        J::Array(a) => a.iter().take(MAX_CELLS).map(|c| clean_cell(c, sz)).collect(),
        _ => Vec::new(),
    };
    if list.is_empty() {
        if let Some(size) = size {
            let max: Vec<J> = size.iter().map(|v| if v.is_finite() { serde_json::json!(v) } else { J::Null }).collect();
            // a non-finite size is not a number to the JavaScript either (the box falls back to its own default)
            let cell = clean_cell(&serde_json::json!({"box": {"min": [0, 0, 0], "max": max}}), size);
            list.push(cell);
        }
    }
    list
}

/// `centreOf(box)`.
pub fn centre_of(b: &BoxM) -> V3 {
    [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0]
}

/// `cellPlanes(cell)`: outward normal and point of each plane bounding the cell.
pub fn cell_planes(cell: &Cell) -> Vec<Plane> {
    let (min, max) = (cell.b.min, cell.b.max);
    let c = centre_of(&cell.b);
    let mut out = Vec::new();
    for f in FACES {
        let k = match f.as_bytes().first() {
            Some(b'x') => 0,
            Some(b'y') => 1,
            _ => 2,
        };
        let hi = f.ends_with('1');
        let mut n0 = [0.0; 3];
        n0[k] = if hi { 1.0 } else { -1.0 };
        let mut p = c;
        p[k] = if hi { max[k] } else { min[k] };
        let [ta, tb] = cell.tilt.iter().find(|t| t.0 == f).map_or([0.0, 0.0], |t| t.1);
        let mut n = n0;
        if ta != 0.0 || tb != 0.0 {
            let [u, v] = face_axes(f);
            n = n0;
            n[u] += rad(ta).tan();
            n[v] += rad(tb).tan();
            n = unit(n);
        }
        out.push(Plane { n, p, face: Some(f), extra: None });
    }
    for (i, q) in cell.planes.iter().enumerate() {
        let n = unit([rad(q.el).cos() * rad(q.az).cos(), rad(q.el).cos() * rad(q.az).sin(), rad(q.el).sin()]);
        out.push(Plane { n, p: add(c, mul(n, q.off)), face: None, extra: Some(i) });
    }
    out
}

/// `inside(planes, p, eps = 1e-6)`: on or inside every plane.
pub fn inside(planes: &[Plane], p: V3, eps: f64) -> bool {
    planes.iter().all(|q| dot(q.n, sub(p, q.p)) <= eps)
}
/// `insideAny(cellsPlanes, p, eps)`: inside any cell (the union).
pub fn inside_any(cells_planes: &[Vec<Plane>], p: V3, eps: f64) -> bool {
    cells_planes.iter().any(|pl| inside(pl, p, eps))
}

/// The point where three planes meet, or None when two are (nearly) parallel.
fn meet(a: &Plane, b: &Plane, c: &Plane) -> Option<V3> {
    let bc = cross(b.n, c.n);
    let d = dot(a.n, bc);
    if d.abs() < 1e-9 {
        return None;
    }
    let (da, db, dc) = (dot(a.n, a.p), dot(b.n, b.p), dot(c.n, c.p));
    Some(mul(add(add(mul(bc, da), mul(cross(c.n, a.n), db)), mul(cross(a.n, b.n), dc)), 1.0 / d))
}

/// What `polyhedron` returns: corners, each plane's face as a loop of corner indices and the edges (pairs, once each).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Polyhedron {
    pub verts: Vec<V3>,
    pub loops: Vec<Vec<usize>>,
    pub edges: Vec<[usize; 2]>,
}

/// `polyhedron(planes)`: the convex polyhedron the planes bound (loops counter-clockwise seen from outside; empty when
/// the plane does not touch the cell). An empty cell has no verts.
pub fn polyhedron(planes: &[Plane]) -> Polyhedron {
    let mut verts: Vec<V3> = Vec::new();
    let mut on: Vec<BTreeSet<usize>> = Vec::new();
    let scale =
        planes.iter().fold(1.0f64, |m, q| crate::js::max(m, crate::js::max(q.p[0].abs(), crate::js::max(q.p[1].abs(), q.p[2].abs()))));
    let tol = scale * 1e-7 + EPS;
    let n = planes.len();
    for i in 0..n {
        for j in (i + 1)..n {
            for k in (j + 1)..n {
                let Some(x) = meet(&planes[i], &planes[j], &planes[k]) else { continue };
                if !inside(planes, x, tol * 10.0) {
                    continue;
                }
                let mut at = verts.iter().position(|v| hypot3(v[0] - x[0], v[1] - x[1], v[2] - x[2]) <= tol * 100.0);
                if at.is_none() {
                    verts.push(x);
                    on.push(BTreeSet::new());
                    at = Some(verts.len() - 1);
                }
                if let Some(s) = at.and_then(|a| on.get_mut(a)) {
                    s.extend([i, j, k]);
                }
            }
        }
    }
    let loops: Vec<Vec<usize>> = planes
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let ids: Vec<usize> = verts
                .iter()
                .enumerate()
                .filter(|(vi, v)| on[*vi].contains(&i) || dot(q.n, sub(**v, q.p)).abs() <= tol * 100.0)
                .map(|(vi, _)| vi)
                .collect();
            if ids.len() < 3 {
                return Vec::new();
            }
            let c = mul(ids.iter().fold([0.0; 3], |s, &vi| add(s, verts[vi])), 1.0 / ids.len() as f64);
            let u = unit(sub(verts[ids[0]], c));
            let w = cross(q.n, u);
            let mut v: Vec<(usize, f64)> = ids
                .iter()
                .map(|&vi| {
                    let d = sub(verts[vi], c);
                    (vi, dot(d, w).atan2(dot(d, u)))
                })
                .collect();
            v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            v.into_iter().map(|x| x.0).collect()
        })
        .collect();
    let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut edges = Vec::new();
    for l in &loops {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            if seen.insert(if a < b { (a, b) } else { (b, a) }) {
                edges.push([a, b]);
            }
        }
    }
    Polyhedron { verts, loops, edges }
}

/// `planeFromPoint(n, p, box)`: a plane through point p with outward normal n, as an extra plane of a cell whose box is `b`.
pub fn plane_from_point(n: V3, p: V3, b: &BoxM) -> ExtraPlane {
    let u = unit(n);
    let c = centre_of(b);
    ExtraPlane { az: ((deg(u[1].atan2(u[0])) % 360.0) + 360.0) % 360.0, el: deg(clamp(u[2], -1.0, 1.0).asin()), off: dot(u, sub(p, c)) }
}

/// `isPlainBox(cell)`: an untilted box with no extra planes.
pub fn is_plain_box(cell: &Cell) -> bool {
    cell.tilt.is_empty() && cell.planes.is_empty()
}

/// A clip spec: `groups` (plane indices) and `clauses` (each an OR of groups, optionally negated).
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub groups: Vec<Vec<usize>>,
    pub clauses: Vec<Vec<Lit>>,
}
/// One literal of a clause: group `g`, negated when `neg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lit {
    pub g: usize,
    pub neg: bool,
}

/// `modelSpec(groups)`: keep what is in ANY cell.
pub fn model_spec(groups: &[Vec<usize>]) -> Spec {
    Spec { groups: groups.to_vec(), clauses: vec![(0..groups.len()).map(|g| Lit { g, neg: false }).collect()] }
}

/// `capSpec(groups, c, i)`: the cut face of plane i of cell c → (order of plane indices to hand the material, spec).
/// None when `c` is not a cell (the JavaScript throws).
pub fn cap_spec(groups: &[Vec<usize>], c: usize, i: usize) -> Option<(Vec<usize>, Spec)> {
    let own: Vec<usize> = groups.get(c)?.iter().copied().filter(|p| *p != i).collect();
    let others: Vec<&Vec<usize>> = groups.iter().enumerate().filter(|(g, _)| *g != c).map(|(_, v)| v).collect();
    let mut order = own.clone();
    for g in &others {
        order.extend(g.iter());
    }
    let mut out: Vec<Vec<usize>> = vec![(0..own.len()).collect()];
    let mut at = own.len();
    for g in &others {
        out.push((0..g.len()).map(|k| at + k).collect());
        at += g.len();
    }
    let mut clauses = vec![vec![Lit { g: 0, neg: false }]];
    clauses.extend((0..others.len()).map(|k| vec![Lit { g: k + 1, neg: true }]));
    Some((order, Spec { groups: out, clauses }))
}

/// `specKey(s)`: the spec as `JSON.stringify` writes it ('' for none).
pub fn spec_key(s: Option<&Spec>) -> String {
    let Some(s) = s else { return String::new() };
    let groups: Vec<J> = s.groups.iter().map(|g| J::Array(g.iter().map(|i| serde_json::json!(i)).collect())).collect();
    let clauses: Vec<J> = s
        .clauses
        .iter()
        .map(|cl| {
            J::Array(
                cl.iter().map(|l| if l.neg { serde_json::json!({"g": l.g, "neg": true}) } else { serde_json::json!({"g": l.g}) }).collect(),
            )
        })
        .collect();
    serde_json::json!({"groups": groups, "clauses": clauses}).to_string()
}

/// `clipGlsl(spec)`: GLSL for three.js's `#include <clipping_planes_fragment>`.
pub fn clip_glsl(spec: &Spec) -> String {
    let mut lines: Vec<String> = vec!["#if NUM_CLIPPING_PLANES > 0".into(), "{".into()];
    for (k, g) in spec.groups.iter().enumerate() {
        let terms: Vec<String> =
            g.iter().map(|i| format!("!( dot( vClipPosition, clippingPlanes[ {i} ].xyz ) > clippingPlanes[ {i} ].w )")).collect();
        lines.push(format!("\tbool ccIn{k} = {};", if terms.is_empty() { "true".to_string() } else { terms.join(" && ") }));
    }
    for cl in &spec.clauses {
        let j = cl.iter().map(|l| format!("{}ccIn{}", if l.neg { "!" } else { "" }, l.g)).collect::<Vec<_>>().join(" || ");
        lines.push(format!("\tif ( !( {} ) ) discard;", if j.is_empty() { "true".to_string() } else { j }));
    }
    lines.push("}".into());
    lines.push("#endif".into());
    lines.join("\n")
}

/// A grip on a box: id ('x1' a face, 'x1y0' an edge, 'x1y0z1' a corner), kind, point, the faces (axis, side 0 = min /
/// 1 = max) it moves and the axes it moves along.
#[derive(Debug, Clone, PartialEq)]
pub struct Grip {
    pub id: String,
    pub kind: &'static str,
    pub p: V3,
    pub faces: Vec<(usize, u8)>,
    pub axes: Vec<usize>,
}

/// `boxGrips(box)`: 6 faces, 12 edges (move the two faces meeting there), 8 corners (all three).
pub fn box_grips(b: &BoxM) -> Vec<Grip> {
    let mid = centre_of(b);
    let at = |k: usize, side: u8| if side != 0 { b.max[k] } else { b.min[k] };
    let mut out = Vec::new();
    let mut make = |faces: Vec<(usize, u8)>| {
        let mut p = mid;
        for &(k, side) in &faces {
            p[k] = at(k, side);
        }
        let kind = match faces.len() {
            1 => "face",
            2 => "edge",
            _ => "corner",
        };
        let id: String = faces.iter().map(|&(k, s)| format!("{}{s}", ["x", "y", "z"][k])).collect();
        let axes = faces.iter().map(|f| f.0).collect();
        out.push(Grip { id, kind, p, faces, axes });
    };
    for k in 0..3 {
        for s in [0u8, 1] {
            make(vec![(k, s)]);
        }
    }
    for a in 0..3 {
        for bb in (a + 1)..3 {
            for sa in [0u8, 1] {
                for sb in [0u8, 1] {
                    make(vec![(a, sa), (bb, sb)]);
                }
            }
        }
    }
    for sx in [0u8, 1] {
        for sy in [0u8, 1] {
            for sz in [0u8, 1] {
                make(vec![(0, sx), (1, sy), (2, sz)]);
            }
        }
    }
    out
}

/// `dragDelta(ray, start, axes, view)`: how far a grip that started at `start` moves for a pointer ray `{ o, d }`, free
/// along `axes` (IFC rel. space); None when the ray misses (parallel, or the plane is behind the eye).
pub fn drag_delta(ray_o: V3, ray_d: V3, start: V3, axes: &[usize], view: V3) -> Option<V3> {
    let d = unit(ray_d);
    let o = ray_o;
    let e = |k: usize| {
        let mut v = [0.0; 3];
        if let Some(x) = v.get_mut(k) {
            *x = 1.0;
        }
        v
    };
    let on_plane = |n: V3| -> Option<V3> {
        let den = dot(n, d);
        if den.abs() < 1e-9 {
            return None;
        }
        let t = dot(n, sub(start, o)) / den;
        if t < 0.0 { None } else { Some(sub(add(o, mul(d, t)), start)) }
    };
    let only = |v: V3| -> V3 { [0, 1, 2].map(|k| if axes.contains(&k) { v[k] } else { 0.0 }) };
    if axes.len() == 1 {
        let u = e(axes[0]);
        let w0 = sub(start, o);
        let b = dot(u, d);
        let den = 1.0 - b * b;
        if den < 1e-9 {
            return None;
        }
        let t = (b * dot(d, w0) - dot(u, w0)) / den;
        return Some(mul(u, t));
    }
    if axes.len() == 2 {
        let n = e((0..3).find(|k| !axes.contains(k)).unwrap_or(usize::MAX));
        if dot(n, d).abs() > 0.15 {
            return on_plane(n).map(only);
        }
    }
    on_plane(unit(view)).map(only)
}

/// `dragBox(box, faces, delta, size, minSize = 0.01)`: the box with these faces moved by delta (per axis), kept inside
/// [0, size] and at least `min_size` thick.
pub fn drag_box(b: &BoxM, faces: &[(usize, u8)], delta: V3, size: V3, min_size: f64) -> BoxM {
    let (mut min, mut max) = (b.min, b.max);
    for &(k, side) in faces {
        if k > 2 {
            continue;
        }
        let top = if size[k].is_finite() { size[k] } else { f64::INFINITY };
        if side != 0 {
            max[k] = clamp(max[k] + delta[k], crate::js::min(top, min[k] + min_size), top);
        } else {
            min[k] = clamp(min[k] + delta[k], 0.0, crate::js::max(0.0, max[k] - min_size));
        }
    }
    BoxM { min, max }
}
