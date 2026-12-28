//! kernel-smlib/profile-solid.js — offsets, walls and thickened sheets of the two shapes whose 3D distance is a 2D one: a
//! solid (or sheet) of revolution and a right extrusion, of lines and circle arcs. Read off the body's exact faces, worked in
//! the plane (`smlib_profile2d`: exact, the faces that cross or vanish trimmed away), revolved or extruded again by SMLib.
//! Every result still goes through the caller's own checks against the source; a body that is not one of the two shapes is
//! left alone (`None`). Ported from `modelcraft-0.17.0/app/kernel-smlib/profile-solid.js` (shipped unchanged by ModelCraft and
//! PartCraft).
//!
//! The JavaScript's `createProfileOps(K)` takes the engine's `call`; here the calls it makes are the [`ProfileEngine`] trait
//! (`topology`, `revolve`, `extrude`, `boolean`, `dispose`, `facesDistance`, `setFaceName`, `fillet`, `curveList`) and
//! [`ProfileOps`] is the object `createProfileOps` returns (`offset`, `wall`, `thicken`, `read`). Nothing in this tree
//! implements [`ProfileEngine`]: its implementation is the SMLib WebAssembly engine (see `smlib_index`).

use crate::js;
use crate::smlib_profile2d::{
    C2, Near, Piece, arc, dist2, inside, line, meet, merged, nearest, piece_from, piece_heading, piece_to, point_at, region, tangent_at,
    wrap_angle,
};
use crate::smlib_topo::*;

/// The engine calls `createProfileOps` makes (`call(name, ...)` of the JavaScript's `K`).
pub trait ProfileEngine {
    /// `call('topology', h, false)`: the solid's topology with a point `at` on each face and `mid` on each edge.
    fn topology(&mut self, h: Handle) -> Result<Topo, KernelError>;
    /// `call('revolve', curves, base, axis, angle, tag).solid`.
    fn revolve(&mut self, profile: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, tag: &str) -> Result<Handle, KernelError>;
    /// `call('extrude', curves, direction, distance, tag).solid`.
    fn extrude(&mut self, profile: Vec<ProfCurve>, direction: V3, distance: f64, tag: &str) -> Result<Handle, KernelError>;
    /// `call('boolean', a, b, op, false).solid` (`op`: 0 union, 1 subtract, 2 intersect).
    fn boolean(&mut self, a: Handle, b: Handle, op: u8) -> Result<Handle, KernelError>;
    /// `call('dispose', h)`.
    fn dispose(&mut self, h: Handle) -> Result<(), KernelError>;
    /// `call('facesDistance', h, faces, pts).d`: for each point, its distance to each of the faces.
    fn faces_distance(&mut self, h: Handle, faces: &[usize], pts: &[V3]) -> Result<Vec<Vec<f64>>, KernelError>;
    /// `call('setFaceName', h, face, name)`.
    fn set_face_name(&mut self, h: Handle, face: usize, name: &str) -> Result<(), KernelError>;
    /// `call('fillet', h, edges, radius, mode, tag).solid`.
    fn fillet(&mut self, h: Handle, edges: &[usize], radius: f64, mode: i32, tag: &str) -> Result<Handle, KernelError>;
    /// `K.curveList(list, arg)`: the curves as the engine's native ones (a refusal is `krn.err.args`).
    fn curve_list(&mut self, list: Vec<ProfCurve>, arg: &str) -> Result<Vec<ProfCurve>, KernelError>;
}

pub fn parallel(a: V3, b: V3) -> bool {
    len(cross(a, b)) <= 1e-9
}
pub fn wrap(a: f64) -> f64 {
    wrap_angle(a)
}

/// `sizeOfTopo(t)`: the length of the diagonal of the box holding the topology's points, circles and round surfaces.
pub fn size_of_topo(t: &Topo) -> f64 {
    let mut lo: [f64; 3] = [1e300; 3];
    let mut hi: [f64; 3] = [-1e300; 3];
    let pts = t.vertices.iter().copied().chain(t.faces.iter().map(|f| f.at));
    for p in pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    for e in &t.edges {
        if e.c.kind == CKind::Circle {
            for k in 0..3 {
                lo[k] = lo[k].min(e.c.c[k] - e.c.a);
                hi[k] = hi[k].max(e.c.c[k] + e.c.a);
            }
        }
    }
    for f in &t.faces {
        if f.s.r > 0.0 {
            for k in 0..3 {
                let r = (if f.s.big_r.is_finite() && f.s.big_r != 0.0 { f.s.big_r } else { 0.0 }) + f.s.r;
                lo[k] = lo[k].min(f.s.o[k] - r);
                hi[k] = hi[k].max(f.s.o[k] + r);
            }
        }
    }
    1e-9f64.max(len(sub(hi, lo)))
}

/// `edgesOfFace(f)`: the edge indices a face's loops use, once each, in order of first use.
pub fn edges_of_face(f: &Face) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for c in f.loops.iter().flatten() {
        let k = (c.unsigned_abs() as usize).wrapping_sub(1);
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// A piece of the meridian (or section) and the faces that lie on it.
#[derive(Clone, Debug)]
pub struct Seg {
    pub c: C2,
    pub faces: Vec<usize>,
    /// `thicken`: which side of the piece is thickened.
    pub side: f64,
    pub mirror: bool,
}

/// The body read off a topology: a body of revolution (its meridian) or a right extrusion (its section).
#[derive(Clone, Debug)]
pub enum Body {
    Revolve { segs: Vec<Seg>, size: f64, o: V3, e1: V3, z: V3 },
    Prism { segs: Vec<Seg>, size: f64, caps: Vec<usize>, e1: V3, e2: V3, d: V3, z0: f64, z1: f64 },
}

impl Body {
    pub fn segs(&self) -> &[Seg] {
        match self {
            Body::Revolve { segs, .. } | Body::Prism { segs, .. } => segs,
        }
    }
    pub fn size(&self) -> f64 {
        match self {
            Body::Revolve { size, .. } | Body::Prism { size, .. } => *size,
        }
    }
    pub fn is_revolve(&self) -> bool {
        matches!(self, Body::Revolve { .. })
    }
    /// `body.point(p, h)`: a 2D point of the section back in 3D (`h` the height of an extrusion, default its start).
    pub fn point(&self, p: V2, h: Option<f64>) -> V3 {
        match self {
            Body::Revolve { o, e1, z, .. } => add(add(*o, mul(*e1, p[0])), mul(*z, p[1])),
            Body::Prism { e1, e2, d, z0, .. } => add(add(mul(*e1, p[0]), mul(*e2, p[1])), mul(*d, h.unwrap_or(*z0))),
        }
    }
    /// `body.flat(v)`: a 3D vector in the section's plane.
    pub fn flat(&self, v: V3) -> V2 {
        match self {
            Body::Revolve { e1, z, .. } => [dot(v, *e1), dot(v, *z)],
            Body::Prism { e1, e2, .. } => [dot(v, *e1), dot(v, *e2)],
        }
    }
    /// `body.md(p)` of a revolution: a point as `[radius, height]` about the axis.
    pub fn md(&self, p: V3) -> V2 {
        match self {
            Body::Revolve { o, z, .. } => {
                let h = dot(sub(p, *o), *z);
                [len(sub(sub(p, *o), mul(*z, h))), h]
            }
            Body::Prism { .. } => [f64::NAN; 2],
        }
    }
}

/// Add a meridian piece, faces on the same piece gathered (a surface split at its seams is one).
pub fn put(segs: &mut Vec<Seg>, c: C2, face: usize, tol: f64) {
    let (a, b, m) = (point_at(&c, 0.0), point_at(&c, 1.0), point_at(&c, 0.5));
    for s in segs.iter_mut() {
        let (sa, sb) = (point_at(&s.c, 0.0), point_at(&s.c, 1.0));
        if dist2(point_at(&s.c, 0.5), m) <= tol
            && ((dist2(sa, a) <= tol && dist2(sb, b) <= tol) || (dist2(sa, b) <= tol && dist2(sb, a) <= tol))
        {
            s.faces.push(face);
            return;
        }
    }
    segs.push(Seg { c, faces: vec![face], side: f64::NAN, mirror: false });
}

/// Every end off the axis must be shared by two pieces (a sheet: one or two).
pub fn chained(segs: &[Seg], tol: f64, sheet: bool, off_axis: &dyn Fn(V2) -> bool) -> bool {
    let mut ends: Vec<V2> = Vec::new();
    for s in segs {
        if matches!(s.c, C2::A { sw, .. } if sw >= TAU - 1e-9) {
            continue;
        }
        ends.push(point_at(&s.c, 0.0));
        ends.push(point_at(&s.c, 1.0));
    }
    ends.iter().all(|p| {
        if !off_axis(*p) {
            return true;
        }
        let n = ends.iter().filter(|q| dist2(*p, **q) <= tol).count();
        n == 2 || (sheet && n == 1)
    })
}

/// The meridian of a body of revolution, or `None`.
fn revolved(t: &Topo, sheet: bool) -> Option<Body> {
    let mut candidates: Vec<(V3, V3)> = Vec::new();
    let mut tried: Vec<(V3, V3)> = Vec::new();
    for f in &t.faces {
        if matches!(f.s.kind, SKind::Cylinder | SKind::Cone | SKind::Torus) {
            candidates.push((f.s.o, f.s.z));
        }
    }
    if candidates.is_empty() {
        for e in &t.edges {
            if e.c.kind == CKind::Circle {
                candidates.push((e.c.c, unit(cross(e.c.x, e.c.y))));
            }
        }
        for f in &t.faces {
            if f.s.kind == SKind::Sphere {
                candidates.push((f.s.o, f.s.z));
            }
        }
    }
    // a sphere's or a seam's circle names no axis of its own: each direction is tried until the whole body is one about it
    for (o, z) in candidates {
        if !(len(z) > 0.0) {
            continue;
        }
        let u = unit(z);
        if tried.iter().any(|(p, d)| parallel(*d, u) && len(cross(sub(o, *p), u)) <= 1e-9 * (1.0 + len(*p))) {
            continue;
        }
        tried.push((o, u));
        if let Some(r) = meridian_about(t, sheet, o, u) {
            return Some(r);
        }
    }
    None
}

/// `meridianAbout(t, sheet, o, z1)`: the meridian of the body about the axis through `o` along `z1`, or `None`.
pub fn meridian_about(t: &Topo, sheet: bool, o: V3, z1: V3) -> Option<Body> {
    let size = size_of_topo(t);
    let tol = 1e-7 * size;
    let height = |p: V3| dot(sub(p, o), z1);
    let radius = |p: V3| len(sub(sub(p, o), mul(z1, height(p))));
    let on_axis = |p: V3| radius(p) <= tol;
    let md = |p: V3| [radius(p), height(p)];
    let mut rings: Vec<(usize, V2)> = Vec::new();
    for (i, e) in t.edges.iter().enumerate() {
        if e.c.kind == CKind::Circle && parallel(unit(cross(e.c.x, e.c.y)), z1) && on_axis(e.c.c) {
            rings.push((i, [e.c.a, height(e.c.c)]));
        }
    }
    let ring = |k: usize| rings.iter().find(|(i, _)| *i == k).map(|(_, p)| *p);
    // every edge of a turned body is a circle about the axis or lies in one plane through it (a seam): else this is not the axis
    let away = |p: V3| {
        let q = sub(p, o);
        let v = sub(q, mul(z1, dot(q, z1)));
        if len(v) > tol { Some(unit(v)) } else { None }
    };
    for (k, e) in t.edges.iter().enumerate() {
        if ring(k).is_some() {
            continue;
        }
        let mids: Vec<V3> = e.mid.into_iter().collect();
        if mids.is_empty() && e.c.kind != CKind::Line {
            return None;
        }
        let mut dirs: Vec<V3> = Vec::new();
        for v in e.v {
            if let Some(d) = t.vertices.get(v).copied().and_then(away) {
                dirs.push(d);
            }
        }
        for m in &mids {
            if let Some(d) = away(*m) {
                dirs.push(d);
            }
        }
        if dirs.iter().any(|d| len(sub(*d, dirs[0])) > 1e-6) {
            return None;
        }
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (i, f) in t.faces.iter().enumerate() {
        let s = &f.s;
        let at = md(f.at);
        let mut pts: Vec<V2> = Vec::new();
        for k in edges_of_face(f) {
            if let Some(p) = ring(k) {
                if !pts.iter().any(|q| dist2(p, *q) <= tol) {
                    pts.push(p);
                }
            }
        }
        match s.kind {
            SKind::Plane => {
                let n = s.n.unwrap_or([f64::NAN; 3]);
                if !parallel(n, z1) || pts.is_empty() || pts.len() > 2 {
                    return None;
                }
                let h = height(s.o);
                let mut radii: Vec<f64> = pts.iter().map(|p| p[0]).collect();
                radii.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                if radii.len() == 1 {
                    radii.insert(0, 0.0);
                }
                put(&mut segs, line([radii[0], h], [radii[1], h]), i, tol);
            }
            SKind::Cylinder => {
                if !parallel(s.z, z1) || !on_axis(s.o) || pts.len() != 2 {
                    return None;
                }
                put(&mut segs, line([s.r, pts[0][1]], [s.r, pts[1][1]]), i, tol);
            }
            SKind::Cone => {
                if !parallel(s.z, z1) || !on_axis(s.o) || pts.is_empty() || pts.len() > 2 {
                    return None;
                }
                let ends = if pts.len() == 2 { [pts[0], pts[1]] } else { [pts[0], [0.0, height(s.o)]] };
                put(&mut segs, line(ends[0], ends[1]), i, tol);
            }
            SKind::Sphere => {
                if !on_axis(s.o) {
                    return None;
                }
                let h0 = height(s.o);
                let ang = |p: V2| libm::atan2(p[1] - h0, p[0]);
                let mut cuts = vec![-std::f64::consts::PI / 2.0];
                cuts.extend(pts.iter().map(|p| ang(*p)));
                cuts.push(std::f64::consts::PI / 2.0);
                cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let a = ang(at);
                let (mut lo, mut hi) = (-std::f64::consts::PI / 2.0, std::f64::consts::PI / 2.0);
                for c in cuts {
                    if c <= a && c > lo {
                        lo = c;
                    }
                    if c >= a && c < hi {
                        hi = c;
                    }
                }
                put(&mut segs, arc([0.0, h0], s.r, wrap(lo), hi - lo), i, tol);
            }
            SKind::Torus => {
                if !parallel(s.z, z1) || !on_axis(s.o) || !(s.big_r > s.r) {
                    return None;
                }
                let h0 = height(s.o);
                let ang = |p: V2| wrap(libm::atan2(p[1] - h0, p[0] - s.big_r));
                let cuts: Vec<f64> = pts.iter().map(|p| ang(*p)).collect();
                if cuts.len() < 2 {
                    put(&mut segs, arc([s.big_r, h0], s.r, 0.0, TAU), i, tol);
                } else {
                    let a = ang(at);
                    let mut lo = cuts[0];
                    let (mut back, mut fwd) = (f64::INFINITY, f64::INFINITY);
                    for c in &cuts {
                        let b = wrap(a - c);
                        if b < back {
                            back = b;
                            lo = *c;
                        }
                        fwd = fwd.min(wrap(c - a));
                    }
                    put(&mut segs, arc([s.big_r, h0], s.r, lo, back + fwd), i, tol);
                }
            }
            _ => return None,
        }
    }
    if segs.is_empty() || !chained(&segs, tol * 4.0, sheet, &|p| p[0].abs() > tol * 4.0) {
        return None;
    }
    let e1 = perpendicular(z1);
    Some(Body::Revolve { segs, size, o, e1, z: z1 })
}

/// `extrudedAlong(t, D, sheet)`: the section of a right extrusion along `D`, or `None`. A solid has two caps; a sheet none.
pub fn extruded_along(t: &Topo, d_dir: V3, sheet: bool) -> Option<Body> {
    let size = size_of_topo(t);
    let tol = 1e-7 * size;
    let heights: Vec<f64> = t.vertices.iter().map(|p| dot(*p, d_dir)).collect();
    let z0 = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let z1 = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(z1 - z0 > tol) || heights.iter().any(|h| h - z0 > tol && z1 - h > tol) {
        return None;
    }
    let mut caps: Vec<usize> = Vec::new();
    let mut sides: Vec<usize> = Vec::new();
    for (i, f) in t.faces.iter().enumerate() {
        let s = &f.s;
        if s.kind == SKind::Plane && parallel(s.n.unwrap_or([f64::NAN; 3]), d_dir) {
            caps.push(i);
        } else if s.kind == SKind::Plane && dot(unit(s.n.unwrap_or([f64::NAN; 3])), d_dir).abs() <= 1e-9 {
            sides.push(i);
        } else if s.kind == SKind::Cylinder && parallel(s.z, d_dir) {
            sides.push(i);
        } else {
            return None;
        }
    }
    if sides.is_empty() || caps.len() != if sheet { 0 } else { 2 } {
        return None;
    }
    if !sheet {
        let h: Vec<f64> = caps.iter().map(|i| dot(t.faces[*i].s.o, d_dir)).collect();
        if (h[0] - h[1]).abs() <= tol {
            return None;
        }
        if h[0] > h[1] {
            caps.reverse();
        }
    }
    let e1 = perpendicular(d_dir);
    let e2 = cross(d_dir, e1);
    let flat = |v: V3| [dot(v, e1), dot(v, e2)];
    let low: Vec<usize> = t
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.v.iter().all(|v| t.vertices.get(*v).is_some_and(|p| dot(*p, d_dir) - z0 <= tol)) && e.c.kind != CKind::Other)
        .map(|(i, _)| i)
        .collect();
    let mut segs: Vec<Seg> = Vec::new();
    let bottom: Option<Vec<usize>> = if sheet { None } else { Some(edges_of_face(&t.faces[caps[0]])) };
    for &i in &sides {
        let mut found = 0;
        for k in edges_of_face(&t.faces[i]) {
            if !low.contains(&k) || bottom.as_ref().is_some_and(|b| !b.contains(&k)) {
                continue;
            }
            let e = &t.edges[k];
            let c = &e.c;
            found += 1;
            if c.kind == CKind::Line {
                let p0 = t.vertices.get(e.v[0]).copied().unwrap_or([f64::NAN; 3]);
                let p1 = t.vertices.get(e.v[1]).copied().unwrap_or([f64::NAN; 3]);
                put(&mut segs, line(flat(p0), flat(p1)), i, tol);
            } else if c.kind == CKind::Circle && parallel(cross(c.x, c.y), d_dir) {
                let at = |u: f64| add(c.c, add(mul(c.x, c.a * cos(u)), mul(c.y, c.a * sin(u))));
                let centre = flat(c.c);
                let [t0, t1] = e.t;
                let sweep = TAU.min(t1 - t0);
                // counter-clockwise in (e1, e2): the circle's own turn, or against it
                let ccw = dot(cross(c.x, c.y), d_dir) > 0.0;
                let start = flat(at(if ccw { t0 } else { t1 }));
                put(
                    &mut segs,
                    arc(
                        centre,
                        c.a,
                        wrap(libm::atan2(start[1] - centre[1], start[0] - centre[0])),
                        if sweep >= TAU - 1e-9 { TAU } else { sweep },
                    ),
                    i,
                    tol,
                );
            } else {
                return None;
            }
        }
        if found == 0 {
            return None;
        }
    }
    if !chained(&segs, tol * 4.0, sheet, &|_| true) {
        return None;
    }
    Some(Body::Prism { segs, size, caps, e1, e2, d: d_dir, z0, z1 })
}

fn extruded(t: &Topo, sheet: bool) -> Option<Body> {
    let mut tried: Vec<V3> = Vec::new();
    let mut candidates: Vec<V3> = Vec::new();
    for f in &t.faces {
        if f.s.kind == SKind::Cylinder {
            candidates.push(f.s.z);
        }
    }
    let planes: Vec<V3> = t.faces.iter().filter(|f| f.s.kind == SKind::Plane).map(|f| unit(f.s.n.unwrap_or([f64::NAN; 3]))).collect();
    if sheet {
        for i in 0..planes.len() {
            for j in i + 1..planes.len() {
                if !parallel(planes[i], planes[j]) {
                    candidates.push(cross(planes[i], planes[j]));
                }
            }
        }
    } else {
        candidates.extend(planes);
    }
    for c in candidates {
        let d = unit(c);
        if tried.iter().any(|x| parallel(*x, d)) {
            continue;
        }
        tried.push(d);
        if let Some(r) = extruded_along(t, d, sheet) {
            return Some(r);
        }
    }
    None
}

/// `perpendicular(a)` of profile-solid.js: the cross with the first axis not nearly along `a`.
pub fn perpendicular_to(a: V3) -> V3 {
    perpendicular(a)
}

// ------------------------------------------------------------------------------------------------ the operations

/// `how` of `name(...)`: how a face of a result is named after the faces of its source.
pub struct How<'a> {
    pub tag: &'a str,
    pub open: &'a [usize],
    pub thick: &'a dyn Fn(usize) -> f64,
    pub copy: Option<&'a str>,
    pub keep: bool,
    pub fresh: &'a str,
}

/// An outer loop with the holes inside it.
struct Lump {
    outer: Vec<Piece>,
    holes: Vec<Vec<Piece>>,
    a: f64,
}

/// A clip of an outward wall: the curve the wall runs on to and not past, and which side of it is "past".
enum Clip {
    Line { curve: C2, m: V2, n: V2, side: f64, seg: usize },
    Circle { curve: C2, c: V2, r: f64, within: bool, seg: usize },
}

impl Clip {
    fn curve(&self) -> C2 {
        match self {
            Clip::Line { curve, .. } | Clip::Circle { curve, .. } => *curve,
        }
    }
    fn seg(&self) -> usize {
        match self {
            Clip::Line { seg, .. } | Clip::Circle { seg, .. } => *seg,
        }
    }
    fn past(&self, p: V2) -> bool {
        match self {
            Clip::Line { m, n, side, .. } => side * ((p[0] - m[0]) * n[0] + (p[1] - m[1]) * n[1]) < 0.0,
            Clip::Circle { c, r, within, .. } => {
                if *within {
                    dist2(p, *c) > *r
                } else {
                    dist2(p, *c) < *r
                }
            }
        }
    }
}

/// One kept curve of a wall, run on past its openings.
struct Run {
    s: usize,
    c: C2,
    caps: Vec<u8>,
    flush: Vec<u8>,
}

/// What `createProfileOps(K)` returns: `offset`, `wall`, `thicken` and `read`, over an engine.
pub struct ProfileOps<'a, K: ProfileEngine> {
    pub k: &'a mut K,
}

fn mirrored(c: &C2) -> C2 {
    match *c {
        C2::L { a, b } => line([-a[0], a[1]], [-b[0], b[1]]),
        C2::A { c, r, a0, sw } => arc([-c[0], c[1]], r, wrap(std::f64::consts::PI - a0 - sw), sw),
    }
}

/// `offsets(c, d)`: the two lines a distance `d` either side of a line, or the circles `d` outside and inside an arc.
pub fn offsets(c: &C2, d: f64) -> Vec<C2> {
    match *c {
        C2::L { a, b } => {
            let u = tangent_at(c, 0.0);
            let n = [-u[1] * d, u[0] * d];
            [1.0, -1.0].iter().map(|k| line([a[0] + k * n[0], a[1] + k * n[1]], [b[0] + k * n[0], b[1] + k * n[1]])).collect()
        }
        C2::A { c: cc, r, a0, sw } => [r + d, r - d].into_iter().filter(|r| *r > 1e-9 * d).map(|r| arc(cc, r, a0, sw)).collect(),
    }
}

/// `rounds(c, d)`: a circle of radius `d` about each end of a curve (none for a whole circle).
pub fn rounds(c: &C2, d: f64) -> Vec<C2> {
    if matches!(*c, C2::A { sw, .. } if sw >= TAU - 1e-9) {
        return Vec::new();
    }
    vec![arc(point_at(c, 0.0), d, 0.0, TAU), arc(point_at(c, 1.0), d, 0.0, TAU)]
}

/// `bounds(segs, pad)`: the box holding the curves, grown by `pad`.
pub fn bounds(segs: &[Seg], pad: f64) -> (V2, V2) {
    let (mut lo, mut hi): ([f64; 2], [f64; 2]) = ([1e300; 2], [-1e300; 2]);
    for s in segs {
        let pts: [V2; 2] = match s.c {
            C2::L { a, b } => [a, b],
            C2::A { c, r, .. } => [[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]],
        };
        for p in pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    ([lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad])
}

fn corners_of(segs: &[Seg]) -> Vec<V2> {
    segs.iter()
        .filter(|s| !matches!(s.c, C2::A { sw, .. } if sw >= TAU - 1e-9))
        .flat_map(|s| [point_at(&s.c, 0.0), point_at(&s.c, 1.0)])
        .collect()
}

/// The meridian with its mirror image (distance to the body is distance to the two); an extrusion's section as it is.
pub fn whole(body: &Body) -> Vec<Seg> {
    match body {
        Body::Revolve { segs, .. } => segs.iter().flat_map(|s| [s.clone(), Seg { c: mirrored(&s.c), mirror: true, ..s.clone() }]).collect(),
        Body::Prism { segs, .. } => segs.clone(),
    }
}

/// `read(t, sheet, prism)`: the meridian of a revolution, or (with `prism`) the section of an extrusion.
pub fn read(t: &Topo, sheet: bool, prism: bool) -> Option<Body> {
    revolved(t, sheet).or_else(|| if prism { extruded(t, sheet) } else { None })
}

/// `area(loop)`: the signed area of a loop of pieces.
pub fn area(lp: &[Piece]) -> f64 {
    let mut a = 0.0;
    for p in lp {
        let mut prev = piece_from(p);
        for i in 1..=16 {
            let u = i as f64 / 16.0;
            let q = point_at(&p.c, if p.back { 1.0 - u } else { u });
            a += prev[0] * q[1] - q[0] * prev[1];
            prev = q;
        }
    }
    a / 2.0
}

/// The distance from `p` to the whole surface of a face record.
pub fn to_surface(s: &Surf, p: V3) -> f64 {
    match s.kind {
        SKind::Plane => dot(sub(p, s.o), unit(s.n.unwrap_or([f64::NAN; 3]))).abs(),
        SKind::Sphere => (len(sub(p, s.o)) - s.r).abs(),
        SKind::Cylinder | SKind::Cone | SKind::Torus => {
            let z = unit(s.z);
            let q = sub(p, s.o);
            let h = dot(q, z);
            let r = len(sub(q, mul(z, h)));
            match s.kind {
                SKind::Cylinder => (r - s.r).abs(),
                SKind::Torus => (js::hypot2(r - s.big_r, h) - s.r).abs(),
                _ => (r * cos(s.a) - h * sin(s.a)).abs(),
            }
        }
        _ => f64::INFINITY,
    }
}

type Loops = Vec<Vec<Piece>>;

/// Sharp corners: an arc about a corner of the source, running tangent from one wall's offset into the next, is replaced by the
/// two run on to where they meet, when that point still keeps its distance (`keeps`).
pub fn sharpen(body: &Body, mut loops: Loops, corners: &[V2], keeps: &dyn Fn(V2) -> bool) -> Loops {
    let tol = 1e-7 * body.size();
    for lp in loops.iter_mut() {
        let mut i = 0usize;
        while i < lp.len() && lp.len() > 2 {
            let p = lp[i];
            let (pc, psw) = match p.c {
                C2::A { c, sw, .. } => (c, sw),
                C2::L { .. } => {
                    i += 1;
                    continue;
                }
            };
            if !corners.iter().any(|v| dist2(*v, pc) <= tol) {
                i += 1;
                continue;
            }
            let n = lp.len();
            let (j, k) = ((i + n - 1) % n, (i + 1) % n);
            let (a, b) = (lp[j], lp[k]);
            let tangent = |x: &Piece, y: &Piece| {
                let h = piece_heading(x, 1.0);
                let g = piece_heading(y, 0.0);
                h[0] * g[0] + h[1] * g[1] > 1.0 - 1e-7
            };
            if !tangent(&a, &p) || !tangent(&p, &b) || psw >= std::f64::consts::PI * 0.999 {
                i += 1;
                continue;
            }
            let x = match meet(&a.c, &b.c, point_at(&p.c, 0.5)) {
                Some(x) if keeps(x) => x,
                _ => {
                    i += 1;
                    continue;
                }
            };
            let run = |piece: &Piece, end: bool| -> Piece {
                match piece.c {
                    C2::L { .. } => Piece { c: if end { line(piece_from(piece), x) } else { line(x, piece_to(piece)) }, back: false },
                    C2::A { c, r, a0, sw } => {
                        let at = libm::atan2(x[1] - c[1], x[0] - c[0]);
                        let at = wrap(at);
                        // which end of the arc moves
                        let at_start = end == piece.back;
                        let nsw = if at_start { wrap(a0 + sw - at) } else { wrap(at - a0) };
                        Piece { c: arc(c, r, if at_start { at } else { a0 }, nsw), back: piece.back }
                    }
                }
            };
            lp[j] = run(&a, true);
            lp[k] = run(&b, false);
            lp.remove(i);
            // (the JavaScript steps back one and then forward one: the same index again)
        }
    }
    loops
}

impl<K: ProfileEngine> ProfileOps<'_, K> {
    pub fn new(k: &mut K) -> ProfileOps<'_, K> {
        ProfileOps { k }
    }

    /// A closed 2D loop as the 3D curves of SMLib's profile.
    pub fn curves(&self, body: &Body, lp: &[Piece], h: Option<f64>) -> Vec<ProfCurve> {
        lp.iter()
            .map(|Piece { c, back }| {
                let point = |p: V2| if body.is_revolve() { body.point(p, None) } else { body.point(p, h) };
                match *c {
                    C2::L { a, b } => ProfCurve::Line { a: point(if *back { b } else { a }), b: point(if *back { a } else { b }) },
                    C2::A { c: cc, r, a0, sw } => {
                        let (x, y) = match body {
                            Body::Revolve { e1, z, .. } => (*e1, *z),
                            Body::Prism { e1, e2, .. } => (*e1, *e2),
                        };
                        let centre = point(cc);
                        if *back {
                            ProfCurve::Arc { c: centre, x, y: mul(y, -1.0), r, t0: -(a0 + sw), t1: -a0 }
                        } else {
                            ProfCurve::Arc { c: centre, x, y, r, t0: a0, t1: a0 + sw }
                        }
                    }
                }
            })
            .collect()
    }

    /// Outer loops each with the holes inside it.
    fn lumps(&self, loops: &[Vec<Piece>]) -> Option<Vec<Lump>> {
        let mut outers: Vec<Lump> =
            loops.iter().filter(|l| area(l) > 0.0).map(|l| Lump { outer: l.clone(), holes: Vec::new(), a: area(l) }).collect();
        for hole in loops.iter().filter(|l| area(l) < 0.0) {
            let p = point_at(&hole.first()?.c, 0.5);
            let mut home: Option<usize> = None;
            for (i, o) in outers.iter().enumerate() {
                let cs: Vec<C2> = o.outer.iter().map(|x| x.c).collect();
                if inside(&cs, p) && home.is_none_or(|h| o.a < outers[h].a) {
                    home = Some(i);
                }
            }
            outers[home?].holes.push(hole.clone());
        }
        if outers.is_empty() { None } else { Some(outers) }
    }

    fn free(&mut self, h: Handle) {
        // (gone already is no matter)
        let _ = self.k.dispose(h);
    }

    /// The solid of the loops: turned about the axis, or extruded from `h0` to `h1`. Several lumps: one body of them all.
    pub fn solid_of(&mut self, body: &Body, loops: &[Vec<Piece>], tag: &str, h0: f64, h1: f64) -> Result<Option<Handle>, KernelError> {
        let Some(groups) = self.lumps(loops) else { return Ok(None) };
        let mut made: Vec<Handle> = Vec::new();
        let res = self.solid_of_inner(body, &groups, tag, h0, h1, &mut made);
        match res {
            Ok(out) => {
                if let Some(i) = made.iter().position(|h| *h == out) {
                    made.remove(i);
                }
                for h in made {
                    self.free(h);
                }
                Ok(Some(out))
            }
            Err(e) => {
                for h in made {
                    self.free(h);
                }
                Err(e)
            }
        }
    }
    fn solid_of_inner(
        &mut self,
        body: &Body,
        groups: &[Lump],
        tag: &str,
        h0: f64,
        h1: f64,
        made: &mut Vec<Handle>,
    ) -> Result<Handle, KernelError> {
        for g in groups {
            let mut list: Vec<ProfCurve> = self.curves(body, &g.outer, Some(h0));
            for h in &g.holes {
                list.extend(self.curves(body, h, Some(h0)));
            }
            let list = self.k.curve_list(list, "profile")?;
            let solid = match body {
                Body::Revolve { o, z, .. } => self.k.revolve(list, *o, *z, TAU, tag)?,
                Body::Prism { d, .. } => self.k.extrude(list, *d, h1 - h0, tag)?,
            };
            made.push(solid);
        }
        let mut out = made[0];
        let n = made.len();
        for i in 1..n {
            out = self.k.boolean(out, made[i], 0)?;
            made.push(out);
        }
        Ok(out)
    }

    /// The region, with a meridian's cut at the axis.
    fn outline(&self, body: &Body, cands: &[C2], pred: &dyn Fn(V2) -> bool, reach: f64) -> Option<Loops> {
        let eps = 1e-9 * body.size();
        let mut cands = cands.to_vec();
        let loops = if body.is_revolve() {
            let (lo, hi) = bounds(&whole(body), reach * 2.0 + body.size());
            cands.push(line([0.0, lo[1]], [0.0, hi[1]]));
            region(&cands, &|q| q[0] > 0.0 && pred(q), eps)?
        } else {
            region(&cands, pred, eps)?
        };
        if loops.is_empty() { None } else { Some(loops.iter().map(|l| merged(l, eps * 16.0)).collect()) }
    }

    /// Names as the kernel's own operations give them: a face on a source face keeps its name (an opened one: rim), a face a
    /// wall's distance from one is its offset copy, any other is new.
    pub fn name(&mut self, h: Handle, source: Handle, t: &Topo, how: &How) -> Result<Handle, KernelError> {
        let res = self.k.topology(h)?.faces;
        let all: Vec<usize> = (0..t.faces.len()).collect();
        let pts: Vec<V3> = res.iter().map(|f| f.at).collect();
        let d = self.k.faces_distance(source, &all, &pts)?;
        let tol = 1e-6 * size_of_topo(t);
        let mut k = 0;
        for (i, rf) in res.iter().enumerate() {
            let row: &[f64] = d.get(i).map(|r| r.as_slice()).unwrap_or(&[]);
            let min = row.iter().copied().fold(f64::INFINITY, js::min);
            let near = row.iter().position(|x| *x == min);
            let mut n: Option<String> = None;
            let near_d = near.and_then(|j| row.get(j).copied());
            if near_d.is_some_and(|x| x <= tol) {
                let near = near.unwrap_or(0);
                let nm = t.faces.get(near).map(|f| f.name.as_str()).unwrap_or("undefined");
                n = Some(if how.open.contains(&near) { format!("{}.rim:{}", how.tag, nm) } else { nm.to_string() });
            } else {
                let p = rf.at;
                let rowj = |j: usize| row.get(j).copied().unwrap_or(f64::NAN);
                let mut from = all.iter().copied().find(|&j| {
                    !how.open.contains(&j) && (rowj(j) - (how.thick)(j)).abs() <= tol && {
                        let ts = to_surface(&t.faces[j].s, p);
                        !((ts - (how.thick)(j)).abs() > tol && ts.is_finite())
                    }
                });
                if from.is_none() {
                    from = all
                        .iter()
                        .copied()
                        .find(|&j| !how.open.contains(&j) && (to_surface(&t.faces[j].s, p) - (how.thick)(j)).abs() <= tol);
                }
                let lies = how.open.iter().copied().find(|&j| t.faces.get(j).is_some_and(|f| to_surface(&f.s, p) <= tol));
                if let (None, Some(l)) = (from, lies) {
                    n = Some(format!("{}.rim:{}", how.tag, t.faces[l].name));
                } else if let (Some(f), Some(copy)) = (from, how.copy) {
                    n = Some(format!("{}.{}:{}", how.tag, copy, t.faces[f].name));
                } else if let (Some(f), true) = (from, how.keep) {
                    n = Some(t.faces[f].name.clone());
                }
            }
            let n = match n {
                Some(n) => n,
                None => {
                    let s = format!("{}.{}#{}", how.tag, how.fresh, k);
                    k += 1;
                    s
                }
            };
            self.k.set_face_name(h, i, &n)?;
        }
        Ok(h)
    }

    /// The solid offset by `d` (> 0 out, < 0 in), corners round or sharp. An extrusion only inward (grown, its cap edges turn).
    pub fn offset(&mut self, source: Handle, t: &Topo, d: f64, sharp: bool, tag: &str) -> Result<Option<Handle>, KernelError> {
        let Some(body) = read(t, false, true) else { return Ok(None) };
        let a = d.abs();
        let segs = whole(&body);
        let cs: Vec<C2> = segs.iter().map(|s| s.c).collect();
        let dist = |p: V2| cs.iter().map(|c| nearest(c, p).d).fold(f64::INFINITY, js::min);
        let pred_in = |p: V2| inside(&cs, p) && dist(p) > a;
        let pred_out = |p: V2| inside(&cs, p) || dist(p) < a;
        let pred: &dyn Fn(V2) -> bool = if d < 0.0 { &pred_in } else { &pred_out };
        let mut cands = cs.clone();
        for c in &cs {
            cands.extend(offsets(c, a));
            cands.extend(rounds(c, a));
        }
        let Some(mut loops) = self.outline(&body, &cands, pred, a) else { return Ok(None) };
        if sharp {
            loops = sharpen(&body, loops, &corners_of(&segs), &|x| dist(x) >= a * (1.0 - 1e-9));
        }
        let thick = move |_: usize| a;
        let how = How { tag, open: &[], thick: &thick, copy: None, keep: true, fresh: "blend" };
        let h: Option<Handle> = match &body {
            Body::Revolve { .. } => self.solid_of(&body, &loops, tag, 0.0, 0.0)?,
            Body::Prism { z0, z1, .. } if d < 0.0 => {
                if !(z1 - z0 > 2.0 * a) {
                    return Ok(None);
                }
                self.solid_of(&body, &loops, tag, z0 + a, z1 - a)?
            }
            Body::Prism { z0, z1, d: dir, size, .. } => {
                // grown: the grown section extruded d past both ends, its two caps' edges then rounded by d. That is the grown
                // body only where shrinking the grown section by d gives the section back (no corner filled, no hole closed)
                if !sharp {
                    let out: Vec<C2> = loops.iter().flatten().map(|x| x.c).collect();
                    let mut cands2 = out.clone();
                    for c in &out {
                        cands2.extend(offsets(c, a));
                        cands2.extend(rounds(c, a));
                    }
                    let back = self.outline(&body, &cands2, &|p| inside(&out, p) && out.iter().all(|c| nearest(c, p).d > a), a);
                    let src = self.outline(&body, &cs, &|p| inside(&cs, p), 0.0);
                    let total = |ls: &Loops| ls.iter().map(|l| area(l)).sum::<f64>();
                    match (back, src) {
                        (Some(back), Some(src)) if (total(&back) - total(&src)).abs() <= 1e-9 * body.size() * body.size() => {}
                        _ => return Ok(None),
                    }
                }
                let Some(hh) = self.solid_of(&body, &loops, tag, z0 - a, z1 + a)? else { return Ok(None) };
                if sharp {
                    return Ok(Some(self.name(hh, source, t, &how)?));
                }
                let at = self.k.topology(hh)?;
                let on = |p: V3, z: f64| (dot(p, *dir) - z).abs() <= 1e-7 * size;
                let mut rims: Vec<usize> = Vec::new();
                for (i, e) in at.edges.iter().enumerate() {
                    let hit = [z0 - a, z1 + a]
                        .iter()
                        .any(|z| e.v.iter().all(|v| at.vertices.get(*v).is_some_and(|p| on(*p, *z))) && e.mid.is_none_or(|m| on(m, *z)));
                    if hit {
                        rims.push(i);
                    }
                }
                // (the source's sharp corners rounded; the grown body is freed once the result is named)
                let r = (|| -> Result<Handle, KernelError> {
                    let out = self.k.fillet(hh, &rims, a, 1, tag)?;
                    self.name(out, source, t, &how)
                })();
                self.free(hh);
                return Ok(Some(r?));
            }
        };
        match h {
            None => Ok(None),
            Some(h) => Ok(Some(self.name(h, source, t, &how)?)),
        }
    }

    /// A wall: every point of the source within a face's thickness of that face (inward), or every point outside within it
    /// (outward), the faces in `open` no walls and their surfaces the end of the wall. Corners sharp.
    pub fn wall(
        &mut self,
        source: Handle,
        t: &Topo,
        open: &[usize],
        thick: &dyn Fn(usize) -> f64,
        inward: bool,
        tag: &str,
    ) -> Result<Option<Handle>, KernelError> {
        let Some(body) = read(t, false, inward) else { return Ok(None) };
        let how = How { tag, open, thick, copy: Some(if inward { "inner" } else { "outer" }), keep: false, fresh: "rim" };
        let (caps, size): (Vec<usize>, f64) = match &body {
            Body::Prism { caps, size, .. } => (caps.clone(), *size),
            Body::Revolve { size, .. } => (Vec::new(), *size),
        };
        let revolve = body.is_revolve();
        let segs = whole(&body);
        let cs: Vec<C2> = segs.iter().map(|s| s.c).collect();
        let is_closed = |s: &Seg| s.faces.iter().all(|f| open.contains(f));
        let kept: Vec<usize> = (0..segs.len()).filter(|i| !is_closed(&segs[*i])).collect();
        let closed: Vec<usize> = (0..segs.len()).filter(|i| is_closed(&segs[*i])).collect();
        // a face half opened
        if segs.iter().enumerate().any(|(i, s)| s.faces.iter().any(|f| open.contains(f)) && !closed.contains(&i)) {
            return Ok(None);
        }
        let of = |s: &Seg| thick(s.faces.first().copied().unwrap_or(usize::MAX));
        if kept.iter().any(|&i| segs[i].faces.iter().any(|f| thick(*f) != of(&segs[i]))) {
            return Ok(None);
        }
        let deep = kept.iter().map(|&i| of(&segs[i])).fold(0.0, f64::max);
        // at an opening a kept face's surface runs on until it meets the opening's: its curve is run on past that end
        let open2d: Vec<V2> = closed.iter().flat_map(|&i| [point_at(&segs[i].c, 0.0), point_at(&segs[i].c, 1.0)]).collect();
        let at_opening = |p: V2| (!revolve || p[0].abs() > 1e-7 * size) && open2d.iter().any(|q| dist2(p, *q) <= 1e-7 * size);
        let far = 4.0 * size;
        // ... unless it is tangent to the opening there and its wall's own side, run on, never comes to the opening's surface (a
        // round that runs out into an opened flat face: the round's inner face curls away under it). The wall then ends at that
        // edge, square to the face, as the kernel's own shell ends it: the points past the end's normal are no part of that
        // face's wall.
        let out_at = |c: &C2, u: u8| {
            let d = tangent_at(c, u as f64);
            if u != 0 { d } else { [-d[0], -d[1]] }
        };
        let flush_at = |c: &C2, u: u8, w: f64| -> bool {
            let p = point_at(c, u as f64);
            let d = out_at(c, u);
            let touched: Vec<&Seg> = closed
                .iter()
                .map(|&i| &segs[i])
                .filter(|o| {
                    [0u8, 1].iter().any(|k| {
                        let q = tangent_at(&o.c, *k as f64);
                        dist2(point_at(&o.c, *k as f64), p) <= 1e-7 * size && (d[0] * q[1] - d[1] * q[0]).abs() <= 1e-9
                    })
                })
                .collect();
            if touched.is_empty() {
                return false;
            }
            let side: Vec<C2> = offsets(c, w).into_iter().filter(|o| inside(&cs, point_at(o, 0.5)) == inward).collect();
            if side.len() != 1 {
                return false;
            }
            let from = point_at(&side[0], u as f64);
            touched.iter().all(|o| match meet(&side[0], &o.c, from) {
                None => true,
                Some(x) => (x[0] - from[0]) * d[0] + (x[1] - from[1]) * d[1] <= 1e-9 * size,
            })
        };
        let mut run: Vec<Run> = Vec::new();
        for &si in &kept {
            let s = &segs[si];
            let c = s.c;
            let at = [at_opening(point_at(&c, 0.0)), at_opening(point_at(&c, 1.0))];
            let flush: Vec<u8> = [0u8, 1].into_iter().filter(|u| at[*u as usize] && flush_at(&c, *u, of(s))).collect();
            let ends = [at[0] && !flush.contains(&0), at[1] && !flush.contains(&1)];
            if !at[0] && !at[1] {
                run.push(Run { s: si, c, caps: vec![0, 1], flush });
                continue;
            }
            let rcaps: Vec<u8> = [0u8, 1].into_iter().filter(|u| !at[*u as usize]).collect();
            if !ends[0] && !ends[1] {
                run.push(Run { s: si, c, caps: rcaps, flush });
                continue;
            }
            let nc = match c {
                C2::L { a, b } => {
                    let u = tangent_at(&c, 0.0);
                    // a meridian's line stops at the axis: the mirror image carries the other side
                    let reach = |p: V2, d: V2| -> V2 {
                        let mut k = far;
                        if revolve && d[0] * p[0] < 0.0 {
                            k = k.min(-p[0] / d[0]);
                        }
                        [p[0] + d[0] * k, p[1] + d[1] * k]
                    };
                    line(if ends[0] { reach(a, [-u[0], -u[1]]) } else { a }, if ends[1] { reach(b, u) } else { b })
                }
                C2::A { c: cc, r, a0, sw } => {
                    let room = TAU - sw;
                    let each = (std::f64::consts::PI / 2.0).min(room / if ends[0] && ends[1] { 2.0 } else { 1.0 });
                    arc(
                        cc,
                        r,
                        wrap(a0 - if ends[0] { each } else { 0.0 }),
                        sw + if ends[0] { each } else { 0.0 } + if ends[1] { each } else { 0.0 },
                    )
                }
            };
            run.push(Run { s: si, c: nc, caps: rcaps, flush });
        }
        // how far p is from a kept curve as its wall counts it: past an end the wall stops square at, it is not near at all
        let reach_of = |k: &Run, p: V2| -> f64 {
            let n = nearest(&k.c, p);
            let sc = &segs[k.s].c;
            if n.end && k.flush.iter().any(|u| *u as f64 == n.u) {
                let e = point_at(sc, n.u);
                let d = out_at(sc, if n.u != 0.0 { 1 } else { 0 });
                if (p[0] - e[0]) * d[0] + (p[1] - e[1]) * d[1] > 1e-9 * size {
                    return f64::INFINITY;
                }
            }
            n.d
        };
        let short = |p: V2| run.iter().any(|k| reach_of(k, p) < of(&segs[k.s]));
        let clear = |p: V2| run.iter().all(|k| reach_of(k, p) >= of(&segs[k.s]) * (1.0 - 1e-9));
        let mut walls: Vec<C2> = Vec::new();
        for k in &run {
            let w = of(&segs[k.s]);
            walls.extend(offsets(&k.c, w));
            for u in &k.caps {
                walls.push(arc(point_at(&segs[k.s].c, *u as f64), w, 0.0, TAU));
            }
            // the square end of a wall: the end's normal, a thickness either way
            for u in &k.flush {
                let e = point_at(&segs[k.s].c, *u as f64);
                let d = out_at(&segs[k.s].c, *u);
                walls.push(line([e[0] + d[1] * w, e[1] - d[0] * w], [e[0] - d[1] * w, e[1] + d[0] * w]));
            }
        }
        // outward: the wall runs on to the opening's whole surface, and not past it, beside the walls that meet it there
        let mut clips: Vec<Clip> = Vec::new();
        if !inward {
            for &si in &closed {
                let s = &segs[si];
                let (blo, bhi) = bounds(&segs, deep * 3.0);
                let c = s.c;
                match c {
                    C2::L { .. } => {
                        let u = tangent_at(&c, 0.0);
                        let rr = dist2(blo, bhi);
                        let m = point_at(&c, 0.5);
                        let n = [-u[1], u[0]];
                        let h = 1e-6 * size;
                        let side = if inside(&cs, [m[0] + n[0] * h, m[1] + n[1] * h]) { 1.0 } else { -1.0 };
                        clips.push(Clip::Line {
                            curve: line([m[0] - u[0] * rr, m[1] - u[1] * rr], [m[0] + u[0] * rr, m[1] + u[1] * rr]),
                            m,
                            n,
                            side,
                            seg: si,
                        });
                    }
                    C2::A { c: cc, r, .. } => {
                        let m = point_at(&c, 0.5);
                        let o = [(m[0] - cc[0]) / r, (m[1] - cc[1]) / r];
                        let h = 1e-6 * size;
                        let within = inside(&cs, [m[0] - o[0] * h, m[1] - o[1] * h]);
                        clips.push(Clip::Circle { curve: arc(cc, r, 0.0, TAU), c: cc, r, within, seg: si });
                    }
                }
            }
        }
        let ends_of = |s: &Seg| [point_at(&s.c, 0.0), point_at(&s.c, 1.0)];
        let meets = |a: usize, b: usize| ends_of(&segs[a]).iter().any(|p| ends_of(&segs[b]).iter().any(|q| dist2(*p, *q) <= 1e-7 * size));
        let clipped =
            |p: V2| clips.iter().any(|c| c.past(p) && run.iter().any(|k| meets(k.s, c.seg()) && reach_of(k, p) < of(&segs[k.s]) * 1.5));
        let pred_in = |p: V2| inside(&cs, p) && short(p);
        let pred_out = |p: V2| !inside(&cs, p) && short(p) && !clipped(p);
        let pred: &dyn Fn(V2) -> bool = if inward { &pred_in } else { &pred_out };
        let mut cands = cs.clone();
        cands.extend(clips.iter().map(|c| c.curve()));
        cands.extend(walls);
        let corners = corners_of(&segs);
        let sharpened =
            |loops: Loops| sharpen(&body, loops, &corners, &|x| clear(x) && (if inward { inside(&cs, x) } else { !inside(&cs, x) }));
        if revolve {
            let Some(loops) = self.outline(&body, &cands, pred, deep) else { return Ok(None) };
            let loops = sharpened(loops);
            // a loop that meets the axis in more than one run rounds a void: made as the source less its cavity instead
            let on_axis = |p: &Piece| matches!(p.c, C2::L { a, b } if a[0].abs() <= 1e-8 * size && b[0].abs() <= 1e-8 * size);
            if !inward || loops.iter().all(|l| area(l) > 0.0 && l.iter().filter(|p| on_axis(p)).count() <= 1) {
                return match self.solid_of(&body, &loops, tag, 0.0, 0.0)? {
                    None => Ok(None),
                    Some(h) => Ok(Some(self.name(h, source, t, &how)?)),
                };
            }
        }
        if !inward {
            return Ok(None);
        }
        // the source less its cavity: the section's cavity, between the walls kept at an extrusion's ends
        let hollow = |p: V2| inside(&cs, p) && !short(p);
        let loops = self.outline(&body, &cands, &hollow, deep);
        let (mut z0, mut z1, mut bz0, mut bz1) = (0.0, 0.0, 0.0, 0.0);
        if let Body::Prism { z0: a0, z1: a1, .. } = &body {
            bz0 = *a0;
            bz1 = *a1;
            z0 = bz0 + if open.contains(&caps[0]) { 0.0 } else { thick(caps[0]) };
            z1 = bz1 - if open.contains(&caps[1]) { 0.0 } else { thick(caps[1]) };
        }
        let Some(outer) = self.outline(&body, &cs, &|p| inside(&cs, p), 0.0) else { return Ok(None) };
        let Some(all) = self.solid_of(&body, &outer, tag, bz0, bz1)? else { return Ok(None) };
        // nothing left to hollow: the walls meet, and the wall is the source itself
        let loops = match loops {
            Some(l) if revolve || z1 - z0 > 1e-9 * size => l,
            _ => return Ok(Some(self.name(all, source, t, &how)?)),
        };
        let loops = sharpened(loops);
        let mut cavity: Option<Handle> = None;
        let r = (|| -> Result<Option<Handle>, KernelError> {
            cavity = self.solid_of(&body, &loops, tag, z0, z1)?;
            let Some(cv) = cavity else { return Ok(None) };
            let cut = self.k.boolean(all, cv, 1)?;
            Ok(Some(self.name(cut, source, t, &how)?))
        })();
        self.free(all);
        if let Some(c) = cavity {
            self.free(c);
        }
        r
    }

    /// A sheet thickened: the points `p + s n`, `p` on the sheet, `n` its normal there, `s` from 0 to the thickness (both: half
    /// each way), faces that cross or turn inside out trimmed away. Corners sharp unless `round`. `normal_of(face)` is a point
    /// of the face's mesh and the normal its triangles face (a sheet's side is the one its mesh's triangles face); it is given the
    /// engine (the JavaScript's closure tessellates through it).
    #[allow(clippy::too_many_arguments)]
    pub fn thicken(
        &mut self,
        _sheet: Handle,
        t: &Topo,
        thickness: f64,
        both: bool,
        round: bool,
        tag: &str,
        normal_of: &mut dyn FnMut(&mut K, usize) -> Result<Option<(V3, V3)>, KernelError>,
    ) -> Result<Option<Handle>, KernelError> {
        let Some(mut body) = read(t, true, true) else { return Ok(None) };
        let a = if both { thickness.abs() / 2.0 } else { thickness.abs() };
        let way = js::sign(thickness);
        let size = body.size();
        // which side of each piece is thickened: its face's normal at a point of the face, seen in the section
        let mut sides: Vec<f64> = Vec::new();
        for s in body.segs() {
            let Some((p, n3)) = normal_of(self.k, s.faces.first().copied().unwrap_or(usize::MAX))? else { return Ok(None) };
            let (n, m): (V2, V2) = match &body {
                Body::Revolve { o, z, .. } => {
                    let radial = sub(sub(p, *o), mul(*z, dot(sub(p, *o), *z)));
                    ([if len(radial) > 1e-9 * size { dot(n3, unit(radial)) } else { 0.0 }, dot(n3, *z)], body.md(p))
                }
                Body::Prism { .. } => (body.flat(n3), body.flat(p)),
            };
            let hit = nearest(&s.c, m);
            let u = tangent_at(&s.c, hit.u);
            let side = js::sign(u[0] * n[1] - u[1] * n[0]);
            if !js::truthy(side) {
                return Ok(None);
            }
            sides.push(side);
        }
        match &mut body {
            Body::Revolve { segs, .. } | Body::Prism { segs, .. } => {
                for (s, side) in segs.iter_mut().zip(&sides) {
                    s.side = *side;
                }
            }
        }
        let segs: Vec<Seg> = match &body {
            Body::Revolve { segs, .. } => segs
                .iter()
                .flat_map(|s| {
                    let line_c = matches!(s.c, C2::L { .. });
                    [s.clone(), Seg { c: mirrored(&s.c), side: if line_c { -s.side } else { s.side }, mirror: true, ..s.clone() }]
                })
                .collect(),
            Body::Prism { segs, .. } => segs.clone(),
        };
        let cs: Vec<C2> = segs.iter().map(|s| s.c).collect();
        let tol = 1e-7 * size;
        let corners = corners_of(&segs);
        let open_end = |p: V2| corners.iter().filter(|q| dist2(p, **q) <= tol).count() == 1;
        let pred = |p: V2| -> bool {
            let mut best = f64::INFINITY;
            let hits: Vec<Near> = segs
                .iter()
                .map(|s| {
                    let n = nearest(&s.c, p);
                    if n.d < best {
                        best = n.d;
                    }
                    n
                })
                .collect();
            if !(best < a) {
                return false;
            }
            segs.iter().enumerate().any(|(i, s)| {
                let n = hits[i];
                if n.d > best + tol {
                    return false;
                }
                let u = tangent_at(&s.c, n.u);
                let v = [p[0] - n.q[0], p[1] - n.q[1]];
                // beyond a free edge
                if n.end && open_end(n.q) && (u[0] * v[0] + u[1] * v[1]).abs() > size * 1e-10 {
                    return false;
                }
                both || s.side * (u[0] * v[1] - u[1] * v[0]) * (if thickness > 0.0 { 1.0 } else { -1.0 }) > 0.0
            })
        };
        let mut caps: Vec<C2> = Vec::new();
        for s in &segs {
            if matches!(s.c, C2::A { sw, .. } if sw >= TAU - 1e-9) {
                continue;
            }
            for u in [0.0, 1.0] {
                let q = point_at(&s.c, u);
                if !open_end(q) {
                    continue;
                }
                let g = tangent_at(&s.c, u);
                let n = [-g[1] * s.side * way * a, g[0] * s.side * way * a];
                caps.push(line([q[0] - if both { n[0] } else { 0.0 }, q[1] - if both { n[1] } else { 0.0 }], [q[0] + n[0], q[1] + n[1]]));
            }
        }
        let mut cands = cs.clone();
        cands.extend(caps);
        for c in &cs {
            cands.extend(offsets(c, a));
            cands.extend(rounds(c, a));
        }
        let Some(mut loops) = self.outline(&body, &cands, &pred, a) else { return Ok(None) };
        if !round {
            loops = sharpen(&body, loops, &corners, &|x| cs.iter().all(|c| nearest(c, x).d >= a * (1.0 - 1e-9)));
        }
        let h = match &body {
            Body::Revolve { .. } => self.solid_of(&body, &loops, tag, 0.0, 0.0)?,
            Body::Prism { z0, z1, .. } => self.solid_of(&body, &loops, tag, *z0, *z1)?,
        };
        let Some(h) = h else { return Ok(None) };
        let n = self.k.topology(h)?.faces.len();
        for i in 0..n {
            self.k.set_face_name(h, i, &format!("{tag}.side#{i}"))?;
        }
        Ok(Some(h))
    }
}
