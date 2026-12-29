//! curves/round.js (cc-curves, 0.17.0): volumes and areas of circles, cylinders and holes from the TRUE curves while the shape
//! stays faceted. The rule: a number is only worked out from a curve when the shape still says which edges are that circle
//! (`curve: "circle:N"` edge tags) AND the geometry still agrees: every such rim is a closed, evenly spaced polygon on one
//! circle, and what joins it to the other rim is a straight band of quads. Anything else (a moved corner, a slanted cut, a
//! cylinder partly cut away, some other faceted curved surface) gives `None`.
//!
//! [`exact_solid`] / [`exact_def`] work on a model definition's `verts`, `faces`, `edges`; [`shape_sig`], [`is_planar`],
//! [`refine_round`] and [`find_rim`] are for a boolean that cuts into a circle (boolean3d.js). `exactDef`'s mesh branch (a
//! mesh made round by the Shapes shelf: `d.shape.id`, `d.mods`, …) is not here: the Rust `Def` keeps a mesh in its half-edge
//! `Mesh` and has none of those fields; such a definition gives `None`.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_m3d::def::{Def, Edge, Face};
use cc_m3d::omap::IdMap;
use cc_m3d::vec::P3;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

pub fn circle_area(r: f64) -> f64 {
    PI * r * r
}
pub fn polygon_area(n: f64, r: f64) -> f64 {
    (n / 2.0) * r * r * ((2.0 * PI) / n).sin()
}
pub fn polygon_length(n: f64, r: f64) -> f64 {
    2.0 * n * r * (PI / n).sin()
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: P3) -> f64 {
    cc_m3d::js::hypot3(a[0], a[1], a[2])
}
fn unit(a: P3) -> P3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn newell(p: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}
type Key = (u64, u64);
/// `key(a, b)`: the same for both directions of an edge.
fn key(a: f64, b: f64) -> Key {
    if a < b { (a.to_bits(), b.to_bits()) } else { (b.to_bits(), a.to_bits()) }
}
/// How far a corner may sit off its circle: 2 µm (a boolean rounds to 1 µm) plus a hair for big radii. Metres.
fn tol_of(r: f64) -> f64 {
    2e-6 + r * 1e-7
}
/// Two neighbouring faces that bend by less than this (and more than flat) read as facets of a curved surface.
fn facet_max() -> f64 {
    (25.0 * PI / 180.0).cos()
}
fn flat() -> f64 {
    (0.2 * PI / 180.0).cos()
}
fn v3(verts: &IdMap<P3>, id: f64) -> P3 {
    verts.get(id).copied().unwrap_or([f64::NAN; 3])
}
fn pts_of(verts: &IdMap<P3>, l: &[f64]) -> Vec<P3> {
    l.iter().map(|&v| v3(verts, v)).collect()
}
fn is_curve(e: &Edge) -> bool {
    e.curve.as_deref().is_some_and(|c| !c.is_empty())
}

/// A circle a shape knows: centre, unit axis, radius, number of sides (`{c, axis, r, n}`).
#[derive(Clone, Debug, PartialEq)]
pub struct Circle {
    pub c: P3,
    pub axis: P3,
    pub r: f64,
    pub n: f64,
}

/// What `exactSolid` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Exact {
    pub volume: f64,
    /// `None` for a figure kept by a boolean (the JavaScript's `null`)
    pub area: Option<f64>,
    pub bands: f64,
    pub circles: Vec<Circle>,
}

/// A figure a boolean kept with a shape that has no rims left (`def.exactCut`): the true volume, and the shape's signature.
#[derive(Clone, Debug, PartialEq)]
pub struct ExactCut {
    pub v: f64,
    pub sig: String,
}

/// Flat neighbours as one face (a boolean leaves triangles), except across a circle's rim → (group, loops) in the order the
/// groups first appear, or `None` when that is not one polygon.
fn flat_faces(verts: &IdMap<P3>, faces: &IdMap<Face>, edges: &IdMap<Edge>) -> Option<Vec<(usize, Vec<Vec<f64>>)>> {
    let mut rim: HashSet<Key> = HashSet::new();
    for e in edges.values() {
        if is_curve(e) {
            rim.insert(key(e.a, e.b));
        }
    }
    let list: Vec<&Face> = faces.values().collect();
    let normal: Vec<P3> = list.iter().map(|f| unit(newell(&pts_of(verts, f.loops.first().map_or(&[][..], Vec::as_slice))))).collect();
    let mut up: Vec<usize> = (0..list.len()).collect();
    let find = |up: &mut Vec<usize>, mut i: usize| -> usize {
        while up[i] != i {
            let g = up[up[i]];
            up[i] = g;
            i = g;
        }
        i
    };
    let mut seen: HashMap<Key, usize> = HashMap::new();
    for (i, f) in list.iter().enumerate() {
        for l in &f.loops {
            for j in 0..l.len() {
                let k = key(l[j], l[(j + 1) % l.len()]);
                match seen.get(&k) {
                    None => {
                        seen.insert(k, i);
                    }
                    Some(&o) => {
                        if !rim.contains(&k) && dot(normal[i], normal[o]) > 1.0 - 1e-9 {
                            let a = find(&mut up, i);
                            let b = find(&mut up, o);
                            up[a] = b;
                        }
                    }
                }
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..list.len() {
        let g = find(&mut up, i);
        groups.entry(g).or_insert_with(|| {
            order.push(g);
            Vec::new()
        });
        groups.entry(g).or_default().push(i);
    }
    let mut out = Vec::new();
    for g in order {
        let members = groups.get(&g).cloned().unwrap_or_default();
        if members.len() == 1 {
            out.push((g, list[g].loops.clone()));
            continue;
        }
        let mut half: Vec<(f64, f64)> = Vec::new();
        let mut half_set: HashSet<Key2> = HashSet::new();
        for &i in &members {
            for l in &list[i].loops {
                for j in 0..l.len() {
                    let h = (l[j], l[(j + 1) % l.len()]);
                    if half_set.insert((h.0.to_bits(), h.1.to_bits())) {
                        half.push(h);
                    }
                }
            }
        }
        let mut next_order: Vec<f64> = Vec::new();
        let mut next: HashMap<u64, f64> = HashMap::new();
        for &(a, b) in &half {
            if half_set.contains(&(b.to_bits(), a.to_bits())) {
                continue;
            }
            if next.contains_key(&a.to_bits()) {
                return None;
            }
            next.insert(a.to_bits(), b);
            next_order.push(a);
        }
        let mut loops: Vec<Vec<f64>> = Vec::new();
        for &start in &next_order {
            if !next.contains_key(&start.to_bits()) {
                continue;
            }
            let mut l = Vec::new();
            let mut v = start;
            while next.contains_key(&v.to_bits()) {
                l.push(v);
                let Some(w) = next.remove(&v.to_bits()) else { break };
                v = w;
            }
            loops.push(l);
        }
        let turn: Vec<f64> = loops.iter().map(|l| dot(newell(&pts_of(verts, l)), normal[g])).collect();
        if turn.iter().filter(|t| **t > 0.0).count() != 1 {
            return None;
        }
        let first = turn.iter().position(|t| *t > 0.0)?;
        let mut ordered = vec![loops[first].clone()];
        for (i, l) in loops.iter().enumerate() {
            if i != first {
                ordered.push(l.clone());
            }
        }
        out.push((g, ordered));
    }
    Some(out)
}
type Key2 = (u64, u64);

/// The circle through a closed rim: `{c, axis, r, n}`, or `None` when it is not an evenly spaced polygon on one circle.
fn rim_circle(p: &[P3]) -> Option<Circle> {
    let n = p.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let mut c = [0.0; 3];
    for q in p {
        c[0] += q[0] / nf;
        c[1] += q[1] / nf;
        c[2] += q[2] / nf;
    }
    let axis = unit(newell(p));
    let r = len(sub(p[0], c));
    let tol = tol_of(r);
    let side = len(sub(p[1], p[0]));
    if !(r > tol) {
        return None;
    }
    for i in 0..n {
        let d = sub(p[i], c);
        if (len(d) - r).abs() > tol || dot(d, axis).abs() > tol {
            return None;
        }
        if (len(sub(p[(i + 1) % n], p[i])) - side).abs() > 2.0 * tol {
            return None;
        }
    }
    // once round, not twice (a star has equal sides too)
    if (side - 2.0 * r * (PI / nf).sin()).abs() > 2.0 * tol {
        return None;
    }
    Some(Circle { c, axis, r, n: nf })
}

/// `exactSolid(def)`: the shape's true volume and area from its circles (`fromCurves`), or the figure a boolean kept with it
/// (`fromCut`, when `cut` carries this shape's signature). `None`: not a closed solid, no circular band in it, or the curves
/// cannot be trusted.
pub fn exact_solid(verts: &IdMap<P3>, faces: &IdMap<Face>, edges: &IdMap<Edge>, cut: Option<&ExactCut>) -> Option<Exact> {
    from_curves(verts, faces, edges).or_else(|| match cut {
        Some(c) if c.sig == shape_sig(verts, faces) => Some(Exact { volume: c.v, area: None, bands: 0.0, circles: Vec::new() }),
        _ => None,
    })
}

/// The figure a boolean kept with a definition (`def.exactCut`).
pub fn cut_of(d: &Def) -> Option<ExactCut> {
    d.exact_cut.as_ref().map(|c| ExactCut { v: c.v, sig: c.sig.clone() })
}

/// `exactDef(d)` for a definition that is not a mesh (a group with placements inside gives `None`).
pub fn exact_def(d: &Def, cut: Option<&ExactCut>) -> Option<Exact> {
    if !d.insts.is_empty() || d.mesh.is_some() {
        return None;
    }
    exact_solid(&d.verts, &d.faces, &d.edges, cut)
}

/// The mesh recipes (`MeshDef.shape.id`) whose ends are circles: the Shapes shelf's cylinder and tube, and the Mesh workspace's cylinder.
pub const ROUND_MESHES: [&str; 3] = ["cylinder", "tube", "meshCylinder"];

/// `exactDef(d)` for a mesh definition: a mesh made round by one of the [`ROUND_MESHES`] recipes (`shape_id` is its
/// `d.shape.id`; `None`, or a mesh with modifiers, a curve object, a soft shape or a grown one, has no true figure: the caller
/// answers `None` for those, the Rust `Def` keeps none of them). Its own z is the axis: the rims are where a face lying level
/// meets one that does not.
pub fn exact_mesh(mesh: &cc_m3d::mesh_ws::Mesh, shape_id: Option<&str>) -> Option<Exact> {
    if !shape_id.is_some_and(|s| ROUND_MESHES.contains(&s)) {
        return None;
    }
    let g = cc_m3d::mesh_def::mesh_geometry(mesh).ok()?;
    let mut level: HashMap<Key, Vec<bool>> = HashMap::new();
    for f in g.faces.values() {
        let flat = unit(newell(&pts_of(&g.verts, f.loops.first().map_or(&[][..], Vec::as_slice))))[2].abs() > 1.0 - 1e-9;
        for l in &f.loops {
            for (i, &a) in l.iter().enumerate() {
                let b = l.get((i + 1) % l.len()).copied().unwrap_or(f64::NAN);
                level.entry(key(a, b)).or_default().push(flat);
            }
        }
    }
    let mut tagged: IdMap<Edge> = IdMap::new();
    for (id, e) in g.edges.iter() {
        let rim = level.get(&key(e.a, e.b)).is_some_and(|at| at.first() != at.get(1));
        tagged.set(
            id,
            if rim {
                Edge { a: e.a, b: e.b, soft: false, curve: Some("circle:1".into()), hidden: false }
            } else {
                Edge { a: e.a, b: e.b, soft: e.soft, curve: None, hidden: false }
            },
        );
    }
    exact_solid(&g.verts, &g.faces, &tagged, None)
}

/// What a shape looked like when a figure was kept for it: any corner moved or face changed makes another.
pub fn shape_sig(verts: &IdMap<P3>, faces: &IdMap<Face>) -> String {
    let mut h: i32 = 0;
    for p in verts.values() {
        for c in p {
            let t = f64::from(h.wrapping_mul(31)) + (c * 1e6 + 0.5).floor();
            h = to_int32(t);
        }
    }
    format!("{}:{}:{}", verts.len(), faces.len(), radix36(h.cast_unsigned()))
}
/// `x | 0`
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let u = m as u32;
    u.cast_signed()
}
fn radix36(mut n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}

/// Flat faces only, as far as the shape can say: no curve tag, no soft edge, no two faces bending like facets of a curve.
pub fn is_planar(verts: &IdMap<P3>, faces: &IdMap<Face>, edges: &IdMap<Edge>) -> bool {
    if edges.values().any(|e| e.soft || (is_curve(e) && !e.curve.as_deref().unwrap_or("").starts_with("polygon:"))) {
        return false;
    }
    let mut seen: HashMap<Key, P3> = HashMap::new();
    for f in faces.values() {
        let n = unit(newell(&pts_of(verts, f.loops.first().map_or(&[][..], Vec::as_slice))));
        for l in &f.loops {
            for i in 0..l.len() {
                let k = key(l[i], l[(i + 1) % l.len()]);
                let Some(o) = seen.get(&k) else {
                    seen.insert(k, n);
                    continue;
                };
                let d = dot(*o, n);
                if d < flat() && d > facet_max() {
                    return false;
                }
            }
        }
    }
    true
}

/// The triangles of a solid with its true circles (world) drawn 2^levels times finer: every chord of a circle is halved at a
/// point on the circle, both triangles that share it alike, so the solid stays closed.
pub fn refine_round(tris: &[[P3; 3]], circles: &[Circle], levels: u32) -> Vec<[P3; 3]> {
    let mut out: Vec<[P3; 3]> = tris.to_vec();
    for level in 0..levels {
        struct At {
            q: Circle,
            u: P3,
            w: P3,
            step: f64,
        }
        let at: Vec<At> = circles
            .iter()
            .map(|q| {
                let u = unit(cross(if q.axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }, q.axis));
                let w = cross(q.axis, u);
                At { q: q.clone(), u, w, step: (2.0 * PI) / q.n / 2f64.powi(i32::try_from(level).unwrap_or(i32::MAX)) }
            })
            .collect();
        let mid = |a: P3, b: P3| -> Option<P3> {
            for q in &at {
                let (da, db, tol) = (sub(a, q.q.c), sub(b, q.q.c), tol_of(q.q.r));
                let (ha, hb) = (dot(da, q.q.axis), dot(db, q.q.axis));
                if (cc_m3d::js::hypot2(dot(da, q.u), dot(da, q.w)) - q.q.r).abs() > tol
                    || (cc_m3d::js::hypot2(dot(db, q.u), dot(db, q.w)) - q.q.r).abs() > tol
                {
                    continue;
                }
                let mut turn = (dot(da, q.w).atan2(dot(da, q.u)) - dot(db, q.w).atan2(dot(db, q.u))).abs();
                if turn > PI {
                    turn = 2.0 * PI - turn;
                }
                if turn < q.step / 2.0 || turn > q.step * 1.01 {
                    continue;
                }
                let m = [(da[0] + db[0]) / 2.0, (da[1] + db[1]) / 2.0, (da[2] + db[2]) / 2.0];
                let h = (ha + hb) / 2.0;
                let radial = [m[0] - h * q.q.axis[0], m[1] - h * q.q.axis[1], m[2] - h * q.q.axis[2]];
                let k = q.q.r / len(radial);
                return Some([0, 1, 2].map(|i| q.q.c[i] + h * q.q.axis[i] + radial[i] * k));
            }
            None
        };
        let mut next: Vec<[P3; 3]> = Vec::with_capacity(out.len());
        for &[a, b, c] in &out {
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            match (ab, bc, ca) {
                (Some(ab), Some(bc), Some(ca)) => next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]),
                (Some(ab), Some(bc), None) => next.extend([[a, ab, c], [ab, bc, c], [ab, b, bc]]),
                (None, Some(bc), Some(ca)) => next.extend([[b, bc, a], [bc, ca, a], [bc, c, ca]]),
                (Some(ab), None, Some(ca)) => next.extend([[c, ca, b], [ca, ab, b], [ca, a, ab]]),
                (Some(ab), None, None) => next.extend([[a, ab, c], [ab, b, c]]),
                (None, Some(bc), None) => next.extend([[b, bc, a], [bc, c, a]]),
                (None, None, Some(ca)) => next.extend([[c, ca, b], [ca, a, b]]),
                (None, None, None) => next.push([a, b, c]),
            }
        }
        out = next;
    }
    out
}

/// Every ring of n verts that lies on the cylinder (centre, axis, r), one per level along the axis → [[vid…] in order round the
/// axis]. A level with another number of verts on the circle is left out (that rim is no longer whole).
pub fn find_rim(verts: &IdMap<P3>, q: &Circle) -> Vec<Vec<f64>> {
    let tol = tol_of(q.r);
    let mut levels: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    let u = unit(cross(if q.axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }, q.axis));
    let w = cross(q.axis, u);
    for (id, p) in verts.iter() {
        let d = sub(*p, q.c);
        let h = dot(d, q.axis);
        if (cc_m3d::js::hypot2(dot(d, u), dot(d, w)) - q.r).abs() > tol {
            continue;
        }
        let a = dot(d, w).atan2(dot(d, u));
        match levels.iter_mut().find(|l| (l.0 - h).abs() <= tol) {
            Some(l) => l.1.push((id, a)),
            None => levels.push((h, vec![(id, a)])),
        }
    }
    levels
        .into_iter()
        .filter(|l| l.1.len() as f64 == q.n)
        .map(|mut l| {
            l.1.sort_by(|x, y| x.1.total_cmp(&y.1));
            l.1.into_iter().map(|x| x.0).collect()
        })
        .collect()
}

struct Side {
    fid: usize,
    a: f64,
    b: f64,
    a2: f64,
    b2: f64,
    h: f64,
}

fn rim_key(ring: &[f64]) -> String {
    let mut r = ring.to_vec();
    r.sort_by(f64::total_cmp);
    r.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

fn from_curves(verts: &IdMap<P3>, drawn: &IdMap<Face>, edges: &IdMap<Edge>) -> Option<Exact> {
    if drawn.is_empty() || !edges.values().any(|e| e.curve.as_deref().is_some_and(|c| c.starts_with("circle:"))) {
        return None;
    }
    let faces = flat_faces(verts, drawn, edges)?;
    let mut edge_faces: HashMap<Key, Vec<usize>> = HashMap::new();
    let mut loops_of: HashMap<usize, Vec<Vec<P3>>> = HashMap::new();
    let (mut vol, mut area) = (0.0, 0.0);
    for (fid, loops) in &faces {
        for (li, l) in loops.iter().enumerate() {
            let p = pts_of(verts, l);
            for i in 0..l.len() {
                edge_faces.entry(key(l[i], l[(i + 1) % l.len()])).or_default().push(*fid);
            }
            loops_of.entry(*fid).or_default().push(p.clone());
            // divergence theorem over a fan: holes run the other way round, so they take themselves off
            let mut i = 1;
            while i + 1 < p.len() {
                vol += dot(p[0], cross(p[i], p[i + 1])) / 6.0;
                i += 1;
            }
            area += (if li > 0 { -1.0 } else { 1.0 }) * len(newell(&p)) / 2.0;
        }
    }
    if edge_faces.values().any(|fs| fs.len() != 2) {
        return None;
    }
    let outward = if vol < 0.0 { -1.0 } else { 1.0 };
    let face_loops: HashMap<usize, &Vec<Vec<f64>>> = faces.iter().map(|(g, l)| (*g, l)).collect();

    // the circles the shape still knows about
    let mut curve_order: Vec<&str> = Vec::new();
    let mut curves: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in edges.values() {
        if !is_curve(e) {
            continue;
        }
        let c = e.curve.as_deref().unwrap_or("");
        let kind = c.split(':').next().unwrap_or("");
        if kind == "polygon" {
            continue; // a polygon is exactly its straight sides
        }
        if kind != "circle" {
            return None; // arcs and splines: not worked out here
        }
        if !curves.contains_key(c) {
            curve_order.push(c);
        }
        curves.entry(c).or_default().push(e);
    }
    if curves.is_empty() {
        return None;
    }
    let mut rims: Vec<Vec<f64>> = Vec::new();
    for c in &curve_order {
        let list = &curves[c];
        let mut next_order: Vec<f64> = Vec::new();
        let mut next: HashMap<u64, Vec<f64>> = HashMap::new();
        for e in list {
            if !edge_faces.contains_key(&key(e.a, e.b)) {
                return None;
            }
            for (x, y) in [(e.a, e.b), (e.b, e.a)] {
                if !next.contains_key(&x.to_bits()) {
                    next_order.push(x);
                }
                next.entry(x.to_bits()).or_default().push(y);
            }
        }
        // one tag may cover several rings (a copy of a face with holes): each must close
        let mut seen: HashSet<u64> = HashSet::new();
        for &start in &next_order {
            if seen.contains(&start.to_bits()) {
                continue;
            }
            let mut ring = Vec::new();
            let mut prev: Option<f64> = None;
            let mut v = start;
            loop {
                let to = next.get(&v.to_bits())?;
                if to.len() != 2 || seen.contains(&v.to_bits()) {
                    return None;
                }
                seen.insert(v.to_bits());
                ring.push(v);
                let w = if Some(to[0]) == prev { to[1] } else { to[0] };
                prev = Some(v);
                v = w;
                if v == start {
                    break;
                }
            }
            rims.push(ring);
        }
    }

    let mut done: HashSet<String> = HashSet::new();
    let mut uprights: HashSet<Key> = HashSet::new();
    let (mut bands, mut d_vol, mut d_area) = (0.0, 0.0, 0.0);
    let mut circles: Vec<Circle> = Vec::new();
    let mut queue: Vec<Vec<f64>> = rims;
    while let Some(ring) = queue.pop() {
        let k = rim_key(&ring);
        if !done.insert(k.clone()) {
            continue;
        }
        let p = pts_of(verts, &ring);
        let circle = rim_circle(&p)?;
        circles.push(circle.clone());
        let Circle { c, axis, r, n } = circle;
        let tol = tol_of(r);
        let nn = ring.len();
        let d_c = circle_area(r) - polygon_area(n, r);
        let mut sides: [Vec<Side>; 2] = [Vec::new(), Vec::new()];
        for i in 0..nn {
            let (a, b) = (ring[i], ring[(i + 1) % nn]);
            for &fid in edge_faces.get(&key(a, b)).map_or(&[][..], Vec::as_slice) {
                let f = face_loops.get(&fid)?;
                if f.iter().all(|l| l.iter().all(|&v| dot(sub(v3(verts, v), c), axis).abs() <= tol)) {
                    // a flat face in the rim's own plane (the circle is its outline or its hole, or it is one of the quads round a
                    // tube's end): the material lies to the left of the edge as that face runs it, towards the middle (+) or away
                    // from it (−)
                    if i == 0 {
                        let l = f.iter().find(|x| x.iter().enumerate().any(|(j, &v)| v == a && x[(j + 1) % x.len()] == b));
                        let (pp, qq) = if l.is_some() { (v3(verts, a), v3(verts, b)) } else { (v3(verts, b), v3(verts, a)) };
                        let left = cross(unit(newell(&loops_of[&fid][0])), sub(qq, pp));
                        let m = [(pp[0] + qq[0]) / 2.0, (pp[1] + qq[1]) / 2.0, (pp[2] + qq[2]) / 2.0];
                        d_area += if dot(left, sub(c, m)) > 0.0 { d_c } else { -d_c };
                    }
                    continue;
                }
                if f.len() != 1 || f[0].len() != 4 {
                    return None;
                }
                let q = &f[0];
                if q.iter().filter(|&&v| v != a && v != b).count() != 2 {
                    return None;
                }
                let at = q.iter().position(|&v| v == a);
                let idx = |v: f64| q.iter().position(|&x| x == v).unwrap_or(0);
                let beside = |v: f64| {
                    let other = if v == a { b } else { a };
                    if q[(idx(v) + 1) % 4] == other { q[(idx(v) + 3) % 4] } else { q[(idx(v) + 1) % 4] }
                };
                at?;
                let (a2, b2) = (beside(a), beside(b));
                let va = sub(v3(verts, a2), v3(verts, a));
                let vb = sub(v3(verts, b2), v3(verts, b));
                let h = dot(va, axis);
                if h.abs() <= tol || len(sub(va, [axis[0] * h, axis[1] * h, axis[2] * h])) > 2.0 * tol || len(sub(va, vb)) > 2.0 * tol {
                    return None;
                }
                sides[usize::from(h > 0.0)].push(Side { fid, a, b, a2, b2, h: h.abs() });
            }
        }
        for mut side in sides {
            if side.is_empty() {
                continue;
            }
            if side.len() != nn {
                return None;
            }
            let h = side[0].h;
            if side.iter().any(|s| (s.h - h).abs() > 2.0 * tol) {
                return None;
            }
            let at = |v: f64| ring.iter().position(|&x| x == v).map_or(-1.0, |i| i as f64);
            side.sort_by(|x, y| at(x.a).total_cmp(&at(y.a)));
            let partner: Vec<f64> = side.iter().map(|s| s.a2).collect();
            for i in 0..nn {
                if partner[(i + 1) % nn] != side[i].b2 {
                    return None;
                }
            }
            let mut bk = [k.clone(), rim_key(&partner)];
            bk.sort();
            let band = bk.join("/");
            for s in &side {
                uprights.insert(key(s.a, s.a2));
                uprights.insert(key(s.b, s.b2));
            }
            queue.push(partner);
            if done.contains(&band) {
                continue;
            }
            done.insert(band);
            // does the material sit inside the circle (a cylinder) or outside it (a hole)?
            let q = &loops_of[&side[0].fid][0];
            let mut mid = [0.0; 3];
            for pt in q {
                mid[0] += pt[0] / 4.0;
                mid[1] += pt[1] / 4.0;
                mid[2] += pt[2] / 4.0;
            }
            let radial = sub(mid, c);
            let along = dot(radial, axis);
            let s =
                if outward * dot(newell(q), sub(radial, [axis[0] * along, axis[1] * along, axis[2] * along])) > 0.0 { 1.0 } else { -1.0 };
            d_vol += s * d_c * h;
            d_area += (2.0 * PI * r - polygon_length(n, r)) * h;
            bands += 1.0;
        }
    }
    if bands == 0.0 {
        return None;
    }

    // anything else that looks faceted and curved (a sphere, a turned profile, a cylinder that lost its circle) keeps the whole
    // shape unsure
    let mut smooth: HashSet<Key> = HashSet::new();
    for e in edges.values() {
        if e.soft && !is_curve(e) {
            smooth.insert(key(e.a, e.b));
        }
    }
    for (k, fs) in &edge_faces {
        if uprights.contains(k) || fs[0] == fs[1] {
            continue;
        }
        let d = dot(unit(newell(&loops_of[&fs[0]][0])), unit(newell(&loops_of[&fs[1]][0])));
        if d < flat() && (d > facet_max() || smooth.contains(k)) {
            return None;
        }
    }
    Some(Exact { volume: vol.abs() + d_vol, area: Some(area + d_area), bands, circles })
}
