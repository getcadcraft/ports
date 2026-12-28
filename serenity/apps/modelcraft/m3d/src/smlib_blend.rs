//! kernel-smlib/blend.js — a blend of ONE edge made as a tool solid that the kernel then adds or takes away, for what SMLib's own
//! filleter does not say (two chamfer distances, a distance and an angle) or fails on (a round wider than the strip before a hole,
//! a round much larger than the part, a chamfer that reaches the axis). Ported from `modelcraft-0.17.0/app/kernel-smlib/blend.js`
//! (shipped unchanged by ModelCraft and PartCraft).
//!
//! It applies to an edge whose two faces are swept the same way as the edge itself, so one section holds for all of it: a straight
//! edge between planes and cylinders that run along it (the tool is extruded), or a circle between planes, cylinders, cones,
//! spheres and tori about its own axis (the tool is revolved). The section of each face is a line or a circle taken from the
//! kernel's exact surface record; the tool's profile is lines and arcs. Everything else is refused with `krn.err.failed`
//! `{ cause: "blend_<why>" }`.
//!
//! The engine calls the JavaScript makes through its `api` argument (`topology`, `feature`, `boolean`, `measure`, `dispose`,
//! `shells`, `faces`, `primitive`) are the [`BlendApi`] trait. Nothing in this tree implements it: its implementation is the
//! SMLib WebAssembly engine (see `smlib_index`). Everything else, the section of the two faces, the blend curve, the tool's
//! profile and the checks on the result, is ported and runs against any implementation.

use serde_json::{Value, json};

use crate::js;
use crate::smlib_topo::*;

const PAR: f64 = 1e-9;

fn no(why: &str, vars: Value) -> KernelError {
    KernelError::failed(&format!("blend_{why}"), vars)
}
fn no0(why: &str) -> KernelError {
    no(why, json!({}))
}
fn no_kind(why: &str, k: SKind) -> KernelError {
    no(why, json!({ "kind": k.name() }))
}

// ------------------------------------------------------------------------------------------------ the engine's calls

/// A face of a tool built from surfaces: a planar one bounded by loops of curves, or a B-spline surface.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolFace {
    Planar { loops: Vec<Vec<ProfCurve>> },
    Bspline { deg_u: usize, deg_v: usize, knots_u: Vec<f64>, knots_v: Vec<f64>, cps: Vec<Vec<V3>>, w: Vec<Vec<f64>> },
}

impl ToolFace {
    pub fn to_json(&self) -> Value {
        match self {
            ToolFace::Planar { loops } => {
                json!({ "kind": "planar", "loops": loops.iter().map(|l| l.iter().map(ProfCurve::to_json).collect::<Vec<_>>()).collect::<Vec<_>>() })
            }
            ToolFace::Bspline { deg_u, deg_v, knots_u, knots_v, cps, w } => {
                json!({ "kind": "bspline", "degU": deg_u, "degV": deg_v, "knotsU": knots_u, "knotsV": knots_v, "cps": cps, "w": w })
            }
        }
    }
}

/// What `api.boolean` returns: the solid and the number of its shells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlendResult {
    pub solid: Handle,
    pub shells: usize,
    /// `fittedBlend`: the blend is a fitted (skinned) surface, not an exact one.
    pub fitted_blend: bool,
}

/// One face of `api.faces(solid).faces`: its name and the name it was made from.
#[derive(Clone, Debug, Default)]
pub struct FaceRow {
    pub name: String,
    pub base: Option<String>,
}

/// The calls `sectionBlend`, `acrossBlend` and `coneBlend` make of the engine (the JavaScript's `api`).
pub trait BlendApi {
    /// `api.topology(solid)`.
    fn topology(&mut self, solid: Handle) -> Result<Topo, KernelError>;
    /// `api.measure(solid).volume`.
    fn volume(&mut self, solid: Handle) -> Result<f64, KernelError>;
    /// `api.feature('extrude', null, { profile, direction, distance, name }).solid`.
    fn extrude(&mut self, profile: Vec<ProfCurve>, direction: V3, distance: f64, name: &str) -> Result<Handle, KernelError>;
    /// `api.feature('revolve', null, { profile, base, axis, angle, name }).solid`.
    fn revolve(&mut self, profile: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, name: &str) -> Result<Handle, KernelError>;
    /// `api.feature('loft', null, { sections, degree, name }).solid`.
    fn loft(&mut self, sections: Vec<Vec<ProfCurve>>, degree: usize, name: &str) -> Result<Handle, KernelError>;
    /// `api.feature('surfaceSolid', null, { faces, name }).solid`.
    fn surface_solid(&mut self, faces: Vec<ToolFace>, name: &str) -> Result<Handle, KernelError>;
    /// `api.primitive('cone', { base, axis, radius, radius2, height, name })`.
    #[allow(clippy::too_many_arguments)]
    fn cone(&mut self, base: V3, axis: V3, radius: f64, radius2: f64, height: f64, name: &str) -> Result<Handle, KernelError>;
    /// `api.boolean(a, b, 'subtract' | 'union')` (`subtract`: true for the first).
    fn boolean(&mut self, a: Handle, b: Handle, subtract: bool) -> Result<BlendResult, KernelError>;
    /// `api.shells(solid)`.
    fn shells(&mut self, solid: Handle) -> Result<usize, KernelError>;
    /// `api.faces(solid).faces`.
    fn faces(&mut self, solid: Handle) -> Result<Vec<FaceRow>, KernelError>;
    /// `api.dispose(solid)`.
    fn dispose(&mut self, solid: Handle) -> Result<(), KernelError>;
}

// ------------------------------------------------------------------------------------------------ 2-D helpers

pub fn a2(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn s2(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn m2(a: V2, s: f64) -> V2 {
    [a[0] * s, a[1] * s]
}
/// The 2-D dot product (the JavaScript's `d2`).
pub fn d2(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn l2(a: V2) -> f64 {
    js::hypot2(a[0], a[1])
}
pub fn u2(a: V2) -> V2 {
    m2(a, 1.0 / l2(a))
}
pub fn perp2(a: V2) -> V2 {
    [-a[1], a[0]]
}
/// `angleBetween(a, b)`: the signed angle from `a` to `b`.
pub fn angle_between(a: V2, b: V2) -> f64 {
    libm::atan2(a[0] * b[1] - a[1] * b[0], d2(a, b))
}

/// A curve of an edge's section: a line `{ p, d }` or a circle `{ c, r }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SecCurve {
    pub line: bool,
    pub p: V2,
    pub d: V2,
    pub c: V2,
    pub r: f64,
}

impl SecCurve {
    pub fn line(p: V2, d: V2) -> SecCurve {
        SecCurve { line: true, p, d, c: [f64::NAN; 2], r: f64::NAN }
    }
    pub fn circle(c: V2, r: f64) -> SecCurve {
        SecCurve { line: false, p: [f64::NAN; 2], d: [f64::NAN; 2], c, r }
    }
    pub fn to_json(&self) -> Value {
        if self.line { json!({ "line": true, "p": self.p, "d": self.d }) } else { json!({ "line": false, "c": self.c, "r": self.r }) }
    }
}

/// The unit normal of a section curve at a point of it (either sense).
pub fn curve_normal(k: &SecCurve, p: V2) -> V2 {
    if k.line { perp2(k.d) } else { u2(s2(p, k.c)) }
}
/// Is the point on the curve? (how far off it is)
pub fn off_curve(k: &SecCurve, p: V2) -> f64 {
    if k.line { d2(s2(p, k.p), perp2(k.d)).abs() } else { (l2(s2(p, k.c)) - k.r).abs() }
}
/// The point of curve `k` at straight distance `d` from `P` (on `k`), setting out in the direction `into`.
pub fn chord_point(k: &SecCurve, p: V2, into: V2, d: f64) -> Result<V2, KernelError> {
    if k.line {
        let t = if d2(into, k.d) >= 0.0 { 1.0 } else { -1.0 };
        return Ok(a2(p, m2(k.d, t * d)));
    }
    if !(d <= 2.0 * k.r * (1.0 + 1e-12)) {
        return Err(no0("too_far"));
    }
    let r = s2(p, k.c);
    let turn = if d2(perp2(r), into) >= 0.0 { 1.0 } else { -1.0 };
    let a = turn * 2.0 * libm::asin(js::min(1.0, d / (2.0 * k.r)));
    Ok(a2(k.c, [r[0] * cos(a) - r[1] * sin(a), r[0] * sin(a) + r[1] * cos(a)]))
}
/// The curve's unit tangent at `q`, turned so that it agrees with `into` carried from `P`.
pub fn tangent_at(k: &SecCurve, q: V2, p: V2, into: V2) -> V2 {
    if k.line {
        return m2(k.d, if d2(into, k.d) >= 0.0 { 1.0 } else { -1.0 });
    }
    let turn = if d2(perp2(s2(p, k.c)), into) >= 0.0 { 1.0 } else { -1.0 };
    u2(m2(perp2(s2(q, k.c)), turn))
}
/// Intersections of two section curves.
pub fn meet(a: &SecCurve, b: &SecCurve) -> Vec<V2> {
    if a.line && b.line {
        let den = d2(a.d, perp2(b.d));
        if den.abs() < 1e-12 {
            return Vec::new();
        }
        return vec![a2(a.p, m2(a.d, d2(s2(b.p, a.p), perp2(b.d)) / den))];
    }
    if a.line != b.line {
        let (l, c) = if a.line { (a, b) } else { (b, a) };
        let f = a2(l.p, m2(l.d, d2(s2(c.c, l.p), l.d)));
        let h = l2(s2(c.c, f));
        let mut w = c.r * c.r - h * h;
        if w < -1e-9 * c.r * c.r {
            return Vec::new();
        }
        w = js::max(0.0, w).sqrt();
        return if w <= 1e-9 * c.r { vec![f] } else { vec![a2(f, m2(l.d, w)), a2(f, m2(l.d, -w))] };
    }
    let v = s2(b.c, a.c);
    let dd = l2(v);
    if !(dd > 0.0) {
        return Vec::new();
    }
    let x = (dd * dd + a.r * a.r - b.r * b.r) / (2.0 * dd);
    let mut y = a.r * a.r - x * x;
    if y < -1e-9 * a.r * a.r {
        return Vec::new();
    }
    y = js::max(0.0, y).sqrt();
    let e = m2(v, 1.0 / dd);
    let f = a2(a.c, m2(e, x));
    if y <= 1e-9 * a.r { vec![f] } else { vec![a2(f, m2(perp2(e), y)), a2(f, m2(perp2(e), -y))] }
}
/// The point of the list nearest `p` (the first of equals).
pub fn nearest(list: &[V2], p: V2) -> Option<V2> {
    let mut best: Option<V2> = None;
    for q in list {
        match best {
            Some(b) if !(l2(s2(*q, p)) < l2(s2(b, p))) => {}
            _ => best = Some(*q),
        }
    }
    best
}
/// Curve `k` moved by `r` towards the side `n` (unit normal at the point `P` of `k`).
pub fn offset_curve(k: &SecCurve, p: V2, n: V2, r: f64) -> Result<SecCurve, KernelError> {
    if k.line {
        return Ok(SecCurve::line(a2(k.p, m2(n, r)), k.d));
    }
    let out = if d2(n, u2(s2(p, k.c))) > 0.0 { 1.0 } else { -1.0 };
    let rr = k.r + out * r;
    if !(rr.abs() > 1e-9 * k.r) && rr >= -1e-9 * k.r {
        return Ok(SecCurve::circle(k.c, 0.0));
    }
    if rr < 0.0 {
        return Err(no0("radius_over_face"));
    }
    Ok(SecCurve::circle(k.c, rr))
}
pub fn foot_on(k: &SecCurve, p: V2) -> V2 {
    if k.line { a2(k.p, m2(k.d, d2(s2(p, k.p), k.d))) } else { a2(k.c, m2(u2(s2(p, k.c)), k.r)) }
}

// ------------------------------------------------------------------------------------------------ the section of an edge

/// The point and unit tangent of an edge record at the middle of its range.
#[derive(Clone, Copy, Debug)]
pub struct Mid {
    pub p: V3,
    pub t: V3,
}

/// `edgeMid(e)`.
pub fn edge_mid(e: &Edge) -> Result<Mid, KernelError> {
    let c = &e.c;
    let t = (e.t[0] + e.t[1]) / 2.0;
    match c.kind {
        CKind::Line => Ok(Mid { p: add(c.p, mul(c.d, t)), t: c.d }),
        CKind::Circle => {
            Ok(Mid { p: add(c.c, add(mul(c.x, c.a * cos(t)), mul(c.y, c.a * sin(t)))), t: add(mul(c.x, -sin(t)), mul(c.y, cos(t))) })
        }
        _ => Err(no("edge_shape", json!({ "kind": c.kind.name() }))),
    }
}

/// A face's outward unit normal at a point on it.
pub fn outward_at(face: &Face, p: V3) -> Result<V3, KernelError> {
    let s = &face.s;
    if !js::truthy(face.out) {
        return Err(no0("face"));
    }
    let n = if s.kind == SKind::Plane {
        s.n.unwrap_or(s.z)
    } else {
        let q = sub(p, s.o);
        let radial = sub(q, mul(s.z, dot(q, s.z)));
        match s.kind {
            SKind::Cylinder => unit(radial),
            SKind::Cone => sub(mul(unit(radial), cos(s.a)), mul(s.z, sin(s.a))),
            SKind::Sphere => unit(q),
            SKind::Torus => unit(sub(p, add(s.o, mul(unit(radial), s.big_r)))),
            k => return Err(no_kind("surface", k)),
        }
    };
    Ok(mul(n, face.out))
}

/// How the tool is swept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweep {
    Extrude { dir: V3 },
    Revolve { axis: V3, base: V3 },
}

/// The section of the two faces in the edge's section plane.
#[derive(Clone, Debug)]
pub struct Section {
    pub m: Mid,
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub w: V3,
    pub p: V2,
    pub curves: Vec<SecCurve>,
    pub sweep: Sweep,
}

impl Section {
    pub fn to2(&self, p: V3) -> V2 {
        let q = sub(p, self.origin);
        [dot(q, self.u), dot(q, self.v)]
    }
    pub fn to3(&self, a: V2) -> V3 {
        add(self.origin, add(mul(self.u, a[0]), mul(self.v, a[1])))
    }
}

/// `section(edge, faces, size)`.
pub fn section(edge: &Edge, faces: &[&Face], size: f64) -> Result<Section, KernelError> {
    let m = edge_mid(edge)?;
    let c = &edge.c;
    let tol = 1e-7 * size;
    let (u, v, origin, w, sweep);
    if c.kind == CKind::Line {
        let d = unit(c.d);
        u = unit(cross(if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, d));
        v = cross(d, u);
        origin = m.p;
        w = d;
        sweep = Sweep::Extrude { dir: d };
    } else {
        let axis = unit(cross(c.x, c.y));
        let radial = unit(sub(m.p, c.c));
        u = radial;
        v = axis;
        origin = c.c;
        w = cross(u, v);
        sweep = Sweep::Revolve { axis, base: c.c };
    }
    let to2 = |p: V3| {
        let q = sub(p, origin);
        [dot(q, u), dot(q, v)]
    };
    let para = |a: V3, b: V3| len(cross(a, b)) < PAR;
    let mut curves: Vec<SecCurve> = Vec::new();
    for f in faces {
        let s = &f.s;
        let k = match sweep {
            Sweep::Extrude { .. } => match s.kind {
                SKind::Plane => {
                    let n = s.n.unwrap_or(s.z);
                    if dot(n, w).abs() > PAR {
                        return Err(no0("face_across"));
                    }
                    let cw = cross(w, n);
                    SecCurve::line(to2(m.p), u2([dot(cw, u), dot(cw, v)]))
                }
                SKind::Cylinder => {
                    if !para(s.z, w) {
                        return Err(no0("face_across"));
                    }
                    SecCurve::circle(to2(s.o), s.r)
                }
                k => return Err(no_kind("face_across", k)),
            },
            Sweep::Revolve { axis, .. } => {
                let on_axis = |p: V3| len(cross(sub(p, c.c), axis)) <= tol;
                let z = |p: V3| dot(sub(p, c.c), axis);
                if s.kind == SKind::Plane {
                    if !para(s.n.unwrap_or(s.z), axis) {
                        return Err(no0("face_across"));
                    }
                    SecCurve::line([to2(m.p)[0], z(s.o)], [1.0, 0.0])
                } else {
                    if !on_axis(s.o) || (s.kind != SKind::Sphere && !para(s.z, axis)) {
                        return Err(no_kind("face_across", s.kind));
                    }
                    match s.kind {
                        SKind::Cylinder => SecCurve::line([s.r, 0.0], [0.0, 1.0]),
                        SKind::Cone => {
                            let sg = js::sign(dot(s.z, axis));
                            SecCurve::line([0.0, z(s.o)], [sin(s.a), sg * cos(s.a)])
                        }
                        SKind::Sphere => SecCurve::circle([0.0, z(s.o)], s.r),
                        SKind::Torus => SecCurve::circle([s.big_r, z(s.o)], s.r),
                        k => return Err(no_kind("face_across", k)),
                    }
                }
            }
        };
        curves.push(k);
    }
    let p = to2(m.p);
    Ok(Section { m, origin, u, v, w, p, curves, sweep })
}

/// An edge carried by a spline between two surfaces about one axis IS a circle about that axis.
pub fn circle_between(topo: &Topo, e: &Edge, faces: &[&Face]) -> Option<Edge> {
    let surf: Vec<&Surf> = faces.iter().map(|f| &f.s).collect();
    let axes: Vec<&Surf> = surf.iter().copied().filter(|s| matches!(s.kind, SKind::Cylinder | SKind::Cone | SKind::Torus)).collect();
    let balls: Vec<&Surf> = surf.iter().copied().filter(|s| s.kind == SKind::Sphere).collect();
    let planes: Vec<&Surf> = surf.iter().copied().filter(|s| s.kind == SKind::Plane).collect();
    let mid = e.mid?;
    let (o, z);
    if let Some(a) = axes.first() {
        o = a.o;
        z = a.z;
    } else if balls.len() == 2 && len(sub(balls[1].o, balls[0].o)) > 1e-9 {
        o = balls[0].o;
        z = unit(sub(balls[1].o, o));
    } else if balls.len() == 1 && planes.len() == 1 {
        o = balls[0].o;
        z = unit(planes[0].n.unwrap_or(planes[0].z));
    } else {
        return None;
    }
    let off = |p: V3| len(cross(sub(p, o), z));
    let eps = 1e-8 * (1.0 + len(sub(mid, o)));
    for s in axes.iter().skip(1) {
        if len(cross(s.z, z)) > 1e-9 || off(s.o) > eps {
            return None;
        }
    }
    for s in &balls {
        if off(s.o) > eps {
            return None;
        }
    }
    for s in &planes {
        if len(cross(s.n.unwrap_or(s.z), z)) > 1e-9 {
            return None;
        }
    }
    let h = dot(sub(mid, o), z);
    let c = add(o, mul(z, h));
    let r = off(mid);
    let pa = *topo.vertices.get(e.v[0])?;
    let pb = *topo.vertices.get(e.v[1])?;
    if !(r > eps) || [pa, pb].iter().any(|p| (dot(sub(*p, o), z) - h).abs() > eps || (off(*p) - r).abs() > eps) {
        return None;
    }
    let x = unit(sub(pa, c));
    let ang = |p: V3, y: V3| {
        let q = sub(p, c);
        let t = libm::atan2(dot(q, y), dot(q, x));
        if t < 0.0 { t + TAU } else { t }
    };
    let mut y = cross(z, x);
    let mut end = TAU;
    if len(sub(pa, pb)) > eps {
        end = ang(pb, y);
        if ang(mid, y) > end {
            y = mul(y, -1.0);
            end = ang(pb, y);
        }
    }
    Some(Edge { c: Curve::circle(c, x, y, r, r), t: [0.0, end], v: e.v, mid: None, faces: Vec::new() })
}

/// One side of the blend: the face's curve in the section, its outward normal at `P`, the direction into the face.
#[derive(Clone, Debug)]
pub struct Side {
    pub curve: SecCurve,
    pub n: V2,
    pub into: V2,
    pub name: String,
}

/// Everything about the edge's section: the two sides, convex or not.
#[derive(Clone, Debug)]
pub struct Geo {
    pub e: Edge,
    pub sec: Section,
    pub s: Vec<Side>,
    pub convex: bool,
    pub size: f64,
    /// Names of faces the blend swallows (`sidesAcross`).
    pub skip: Vec<String>,
}

/// Which face `d1` is measured on: its index or its name.
#[derive(Clone, Debug, PartialEq)]
pub enum SideRef {
    Index(usize),
    Name(String),
}

fn faces_using(topo: &Topo, edge_index: usize) -> Vec<(usize, i64)> {
    let mut out = Vec::new();
    for (i, f) in topo.faces.iter().enumerate() {
        for l in &f.loops {
            for q in l {
                if (q.unsigned_abs() as usize).wrapping_sub(1) == edge_index {
                    out.push((i, if *q > 0 { 1 } else { -1 }));
                }
            }
        }
    }
    out
}

fn vertex_ranges(topo: &Topo) -> f64 {
    let mut r = [0.0; 3];
    for (k, rk) in r.iter_mut().enumerate() {
        let hi = topo.vertices.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, js::max);
        let lo = topo.vertices.iter().map(|p| p[k]).fold(f64::INFINITY, js::min);
        *rk = hi - lo;
    }
    js::hypot3(r[0], r[1], r[2])
}

fn below_of(s: &[Side], p: V2, h: f64) -> Result<f64, KernelError> {
    let q = chord_point(&s[1].curve, p, s[1].into, h)?;
    let qa = chord_point(&s[0].curve, p, s[0].into, h)?;
    Ok(d2(s2(q, qa), s[0].n))
}

fn face_at(topo: &Topo, i: usize) -> Result<&Face, KernelError> {
    topo.faces.get(i).ok_or_else(|| no0("edge_faces"))
}

/// `sides(topo, edgeIndex, sideName)` (exported as `edgeSection`): the section of an edge and its two faces.
pub fn sides(topo: &Topo, edge_index: usize, side: Option<&SideRef>) -> Result<Geo, KernelError> {
    let mut e = topo.edges.get(edge_index).cloned().ok_or_else(|| no0("edge"))?;
    let mut uses = faces_using(topo, edge_index);
    if uses.len() != 2 || uses[0].0 == uses[1].0 {
        return Err(no0("edge_faces"));
    }
    if let Some(sn) = side {
        let is = |u: &(usize, i64)| match sn {
            SideRef::Index(i) => u.0 == *i,
            SideRef::Name(n) => topo.faces.get(u.0).is_some_and(|f| &f.name == n),
        };
        if is(&uses[1]) && !is(&uses[0]) {
            uses.reverse();
        } else if !is(&uses[0]) {
            return Err(no0("side"));
        }
    }
    let fs: Vec<&Face> = uses.iter().map(|u| face_at(topo, u.0)).collect::<Result<_, _>>()?;
    let rng = vertex_ranges(topo);
    let size = if js::truthy(rng) { rng } else { 2.0 * (if js::truthy(e.c.a) { e.c.a } else { 1.0 }) };
    if e.c.kind != CKind::Line && e.c.kind != CKind::Circle && e.mid.is_some() {
        if let Some(c) = circle_between(topo, &e, &fs) {
            e = c;
        }
    }
    let reach = js::max(size, if js::truthy(e.c.a) { 2.0 * e.c.a } else { 0.0 });
    let sec = section(&e, &fs, reach)?;
    let m = sec.m;
    let mut s: Vec<Side> = Vec::new();
    for (k, u) in uses.iter().enumerate() {
        let f = fs[k];
        let n3 = outward_at(f, m.p)?;
        let into3 = cross(n3, mul(m.t, u.1 as f64));
        let n = u2([dot(n3, sec.u), dot(n3, sec.v)]);
        let into = u2([dot(into3, sec.u), dot(into3, sec.v)]);
        let curve = sec.curves[k];
        if off_curve(&curve, sec.p) > 1e-6 * reach {
            return Err(no0("section_off"));
        }
        s.push(Side { curve, n, into, name: f.name.clone() });
    }
    let h = 1e-2 * s.iter().map(|q| if q.curve.line { reach } else { q.curve.r }).fold(reach, js::min);
    let below = below_of(&s, sec.p, h)?;
    if below.abs() <= 1e-9 * h {
        return Err(no0("smooth_edge"));
    }
    Ok(Geo { e, sec, s, convex: below < 0.0, size: reach, skip: Vec::new() })
}

/// `sidesAcross(topo, faceIndex, pair)`: the same for the edge that is NOT there: the faces beyond two parallel straight edges of
/// one face (which the blend swallows) run on to where their own sections meet, and that line stands for the edge between them.
pub fn sides_across(topo: &Topo, face_index: usize, pair: [usize; 2]) -> Result<Geo, KernelError> {
    let f0 = topo.faces.get(face_index);
    let es: Vec<Option<&Edge>> = pair.iter().map(|i| topo.edges.get(*i)).collect();
    let (Some(f0), Some(e0), Some(e1)) = (f0, es[0], es[1]) else { return Err(no0("across_edge")) };
    if e0.c.kind != CKind::Line || e1.c.kind != CKind::Line {
        return Err(no0("across_edge"));
    }
    let es = [e0, e1];
    // a plain strip: the two edges and its two ends, nothing else on it
    if f0.loops.len() != 1 || f0.loops[0].len() != 4 {
        return Err(no0("across_face"));
    }
    let d = unit(es[0].c.d);
    if len(cross(d, unit(es[1].c.d))) > PAR {
        return Err(no0("across_edge"));
    }
    let beyond = |ei: usize| -> Result<usize, KernelError> {
        let use_: Vec<usize> = faces_using(topo, ei).iter().map(|u| u.0).collect();
        if use_.len() != 2 || use_[0] == use_[1] || !use_.contains(&face_index) {
            return Err(no0("edge_faces"));
        }
        Ok(if use_[0] == face_index { use_[1] } else { use_[0] })
    };
    let fi = [beyond(pair[0])?, beyond(pair[1])?];
    if fi[0] == fi[1] {
        return Err(no0("across_edge"));
    }
    let fs = [face_at(topo, fi[0])?, face_at(topo, fi[1])?];
    let size = vertex_ranges(topo);
    let vtx = |i: usize| topo.vertices.get(i).copied().unwrap_or([f64::NAN; 3]);
    let mids: Vec<V3> = es.iter().map(|e| mul(add(vtx(e.v[0]), vtx(e.v[1])), 0.5)).collect();
    // each face's section about its own edge, carried to one frame (the frames differ only in their origins: one direction)
    let mut own: Vec<Section> = Vec::new();
    for k in 0..2 {
        let edge = Edge { c: Curve::line(mids[k], d), t: [0.0, 0.0], v: [0, 0], mid: None, faces: Vec::new() };
        own.push(section(&edge, &[fs[k]], size)?);
    }
    let curves: Vec<SecCurve> = own
        .iter()
        .map(|o| {
            let c = o.curves[0];
            if c.line { SecCurve::line(own[0].to2(o.to3(c.p)), c.d) } else { SecCurve::circle(own[0].to2(o.to3(c.c)), c.r) }
        })
        .collect();
    let hits = meet(&curves[0], &curves[1]);
    if hits.is_empty() {
        return Err(no0("across_apart"));
    }
    let x_hit = nearest(&hits, m2(own[0].to2(mids[1]), 0.5)).ok_or_else(|| no0("across_apart"))?;
    let x = own[0].to3(x_hit);
    let along = |p: V3| dot(sub(p, x), d);
    let tol = 1e-7 * size;
    let r: Vec<[f64; 2]> = es.iter().map(|e| [along(vtx(e.v[0])), along(vtx(e.v[1]))]).collect();
    let lo = js::min(r[0][0], r[0][1]);
    let hi = js::max(r[0][0], r[0][1]);
    if (js::min(r[1][0], r[1][1]) - lo).abs() > tol || (js::max(r[1][0], r[1][1]) - hi).abs() > tol || !(hi - lo > tol) {
        return Err(no0("across_edge"));
    }
    let ev = if r[0][0] <= r[0][1] { es[0].v } else { [es[0].v[1], es[0].v[0]] };
    let e = Edge { c: Curve::line(x, d), t: [lo, hi], v: ev, mid: None, faces: Vec::new() };
    let sec = section(&e, &fs, size)?;
    let mut s: Vec<Side> = Vec::new();
    for (k, f) in fs.iter().enumerate() {
        let n3 = outward_at(f, sec.m.p)?;
        let n = u2([dot(n3, sec.u), dot(n3, sec.v)]);
        let curve = sec.curves[k];
        if off_curve(&curve, sec.p) > 1e-6 * size {
            return Err(no0("section_off"));
        }
        // into the face: along its section, towards its own edge
        let to = s2(sec.to2(mids[k]), sec.p);
        let t = if curve.line { curve.d } else { u2(perp2(s2(sec.p, curve.c))) };
        if !(d2(to, t).abs() > 1e-12 * size) {
            return Err(no0("across_edge"));
        }
        s.push(Side { curve, n, into: m2(t, if d2(to, t) > 0.0 { 1.0 } else { -1.0 }), name: f.name.clone() });
    }
    let h = 1e-2 * s.iter().map(|q| if q.curve.line { size } else { q.curve.r }).fold(size, js::min);
    let below = below_of(&s, sec.p, h)?;
    if below.abs() <= 1e-9 * h {
        return Err(no0("smooth_edge"));
    }
    Ok(Geo { e, sec, s, convex: below < 0.0, size, skip: vec![f0.name.clone()] })
}

// ------------------------------------------------------------------------------------------------ the blend and its tool

/// A section given by its Bezier control points between the two faces (`spec.section`).
#[derive(Clone, Debug, Default)]
pub struct BlendSection {
    pub controls: Option<Vec<[f64; 2]>>,
    pub rho: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendKind {
    Chamfer,
    Fillet,
}

/// `spec` of `sectionBlend`: `{ kind, d1, d2?, angle?, d1End?, radius, radii?, section?, side? }` (a number the JavaScript leaves
/// undefined is `NaN` for `d1` and `radius`, `None` elsewhere).
#[derive(Clone, Debug)]
pub struct Spec {
    pub kind: BlendKind,
    pub d1: f64,
    pub d2: Option<f64>,
    pub angle: Option<f64>,
    pub d1_end: Option<f64>,
    pub radius: f64,
    pub radii: Option<Vec<[f64; 2]>>,
    pub section: Option<BlendSection>,
    pub side: Option<SideRef>,
}

impl Spec {
    pub fn chamfer(d1: f64) -> Spec {
        Spec { kind: BlendKind::Chamfer, d1, d2: None, angle: None, d1_end: None, radius: f64::NAN, radii: None, section: None, side: None }
    }
    pub fn fillet(radius: f64) -> Spec {
        Spec { kind: BlendKind::Fillet, d1: f64::NAN, d2: None, angle: None, d1_end: None, radius, radii: None, section: None, side: None }
    }
}

/// The blend's own curve in the section, from a point `t1` on face A to `t2` on face B.
#[derive(Clone, Debug)]
pub struct BlendCurve {
    pub t1: V2,
    pub t2: V2,
    pub o: Option<V2>,
    pub r: f64,
    pub cps: Option<Vec<V2>>,
    pub w: Vec<f64>,
}

/// `blendCurve(G, spec)`.
pub fn blend_curve(g: &Geo, spec: &Spec) -> Result<BlendCurve, KernelError> {
    let p = g.sec.p;
    let (a, b) = (&g.s[0], &g.s[1]);
    let plain = |t1: V2, t2: V2| BlendCurve { t1, t2, o: None, r: f64::NAN, cps: None, w: Vec::new() };
    if spec.kind == BlendKind::Fillet {
        if let Some(s) = &spec.section {
            // a section given by its Bezier control points between the two faces (straight in the section plane)
            if !a.curve.line || !b.curve.line {
                return Err(no0("section_curved_face"));
            }
            let at = |x: f64, y: f64| a2(p, a2(m2(a.into, x), m2(b.into, y)));
            let d1 = spec.d1;
            let d2v = spec.d2.unwrap_or(d1);
            let mut w: Vec<f64> = Vec::new();
            let cps: Vec<V2> = if let Some(ctl) = &s.controls {
                ctl.iter().map(|c| at(c[0], c[1])).collect()
            } else if let Some(rho) = s.rho {
                w = vec![1.0, rho / (1.0 - rho), 1.0];
                vec![at(d1, 0.0), p, at(0.0, d2v)]
            } else {
                vec![at(d1, 0.0), at(d1 / 2.0, 0.0), p, at(0.0, d2v / 2.0), at(0.0, d2v)]
            };
            let (Some(first), Some(last)) = (cps.first().copied(), cps.last().copied()) else {
                return Err(no0("section_curved_face"));
            };
            return Ok(BlendCurve { t1: first, t2: last, o: None, r: f64::NAN, cps: Some(cps), w });
        }
    }
    if spec.kind == BlendKind::Fillet {
        let r = spec.radius;
        let side = if g.convex { -1.0 } else { 1.0 };
        let oa = offset_curve(&a.curve, p, m2(a.n, side), r)?;
        let ob = offset_curve(&b.curve, p, m2(b.n, side), r)?;
        let guess = a2(p, m2(a2(a2(a.into, b.into), m2(a2(a.n, b.n), side)), r / 2.0));
        let o = if !oa.line && oa.r == 0.0 {
            Some(oa.c)
        } else if !ob.line && ob.r == 0.0 {
            Some(ob.c)
        } else {
            nearest(&meet(&oa, &ob), guess)
        };
        let Some(o) = o else { return Err(no0("radius_too_large")) };
        let t1 = foot_on(&a.curve, o);
        let t2 = foot_on(&b.curve, o);
        if (l2(s2(t1, o)) - r).abs() > 1e-7 * r || (l2(s2(t2, o)) - r).abs() > 1e-7 * r {
            return Err(no0("radius_no_center"));
        }
        if d2(s2(t1, p), a.into) <= 0.0 || d2(s2(t2, p), b.into) <= 0.0 {
            return Err(no0("radius_wrong_side"));
        }
        return Ok(BlendCurve { t1, t2, o: Some(o), r, cps: None, w: Vec::new() });
    }
    let t1 = chord_point(&a.curve, p, a.into, spec.d1)?;
    let t2;
    if let Some(angle) = spec.angle {
        let back = m2(tangent_at(&a.curve, t1, p, a.into), -1.0);
        // the outward normal carried from P to T1 along the curve
        let n1 = if !a.curve.line {
            let s = if d2(a.n, u2(s2(p, a.curve.c))) > 0.0 { 1.0 } else { -1.0 };
            m2(u2(s2(t1, a.curve.c)), s)
        } else {
            a.n
        };
        let to = m2(n1, if g.convex { -1.0 } else { 1.0 });
        let (c, s) = (cos(angle), sin(angle));
        let ray = SecCurve::line(t1, a2(m2(back, c), m2(to, s)));
        let mut hits: Vec<V2> = meet(&ray, &b.curve).into_iter().filter(|q| d2(s2(*q, t1), ray.d) > 1e-9 * spec.d1).collect();
        hits.sort_by(|x, y| l2(s2(*x, t1)).partial_cmp(&l2(s2(*y, t1))).unwrap_or(std::cmp::Ordering::Equal));
        match hits.first() {
            Some(h) => t2 = *h,
            None => return Err(no0("angle_misses")),
        }
    } else {
        t2 = chord_point(&b.curve, p, b.into, spec.d2.unwrap_or(spec.d1))?;
    }
    Ok(plain(t1, t2))
}

/// The tool's profile: the blend curve and the path round the corner kept clear of both faces.
#[derive(Clone, Debug)]
pub struct Profile {
    pub start: V2,
    pub end: V2,
    pub o: Option<V2>,
    pub r: f64,
    pub cps: Option<Vec<V2>>,
    pub w: Vec<f64>,
    pub path: Vec<V2>,
}

/// `toolProfile(G, K)`: the tool's profile as 2-D pieces: the blend curve and then a way round the corner kept `h` clear of both
/// faces (outside the solid for a convex edge, inside it for a concave one).
pub fn tool_profile(g: &Geo, k: &BlendCurve) -> Result<Profile, KernelError> {
    let p = g.sec.p;
    let (a, b) = (&g.s[0], &g.s[1]);
    let sgn = if g.convex { 1.0 } else { -1.0 };
    let chord = l2(s2(k.t1, k.t2));
    let h = 0.05 * js::max(chord, l2(s2(k.t1, p)) * 0.5);
    let normal_at = |s: &Side, q: V2| -> V2 {
        if s.curve.line {
            return s.n;
        }
        let gg = if d2(s.n, u2(s2(p, s.curve.c))) > 0.0 { 1.0 } else { -1.0 };
        m2(u2(s2(q, s.curve.c)), gg)
    };
    // points beside face s from the blend's end T back to the edge, h clear of it
    let beside = |s: &Side, t: V2| -> Result<Vec<V2>, KernelError> {
        let mut out = Vec::new();
        let mut steps = 1.0;
        if !s.curve.line {
            let ang = angle_between(s2(t, s.curve.c), s2(p, s.curve.c)).abs();
            let ok = libm::acos(js::max(-1.0, 1.0 - (0.4 * h) / (s.curve.r + h)));
            steps = js::max(1.0, (ang / (2.0 * ok)).ceil());
        }
        // (the JavaScript would run on for ever, or out of memory, past this)
        if steps > 1e7 {
            return Err(no0("profile"));
        }
        let mut i = 0.0;
        while i <= steps {
            let q = if s.curve.line {
                a2(t, m2(s2(p, t), i / steps))
            } else {
                let r0 = s2(t, s.curve.c);
                let ang = angle_between(r0, s2(p, s.curve.c)) * (i / steps);
                a2(s.curve.c, [r0[0] * cos(ang) - r0[1] * sin(ang), r0[0] * sin(ang) + r0[1] * cos(ang)])
            };
            out.push(a2(q, m2(normal_at(s, q), sgn * h)));
            i += 1.0;
        }
        Ok(out)
    };
    let (mut start, mut end) = (k.t1, k.t2);
    let bent = k.o.is_some() || k.cps.is_some();
    if !bent {
        // a straight blend is run on past both faces
        let u = u2(s2(k.t1, k.t2));
        let ext = h;
        start = a2(k.t1, m2(u, ext));
        end = a2(k.t2, m2(u, -ext));
    }
    let tail = |v: Vec<V2>| -> Vec<V2> { v.into_iter().skip(1).collect() };
    let pa: Vec<V2> = if bent {
        beside(a, k.t1)?
    } else {
        let mut v = vec![a2(start, m2(normal_at(a, k.t1), sgn * h))];
        v.extend(tail(beside(a, k.t1)?));
        v
    };
    let pb: Vec<V2> = if bent {
        beside(b, k.t2)?
    } else {
        let mut v = vec![a2(end, m2(normal_at(b, k.t2), sgn * h))];
        v.extend(tail(beside(b, k.t2)?));
        v
    };
    // round the corner: where the two clearances meet; on a knife edge (the normals opposed) they never do
    let together = 1.0 + d2(a.n, b.n);
    let corner = |s: &Side| a2(p, m2(s2(m2(s.n, sgn), s.into), h));
    let round: Vec<V2> = if together > 0.3 { vec![a2(p, m2(a2(a.n, b.n), (sgn * h) / together))] } else { vec![corner(b), corner(a)] };
    let init = |v: &[V2]| -> Vec<V2> { v.iter().take(v.len().saturating_sub(1)).copied().collect() };
    let mut path = vec![end];
    path.extend(init(&pb));
    path.extend(round);
    let mut back = init(&pa);
    back.reverse();
    path.extend(back);
    path.push(start);
    Ok(Profile { start, end, o: k.o, r: k.r, cps: k.cps.clone(), w: k.w.clone(), path })
}

/// Cut a closed polygon (2-D) to the half plane `u >= 0` (a revolved tool may not cross its axis).
pub fn clip_loop(v: &[V2], eps: f64) -> Vec<V2> {
    let mut out = Vec::new();
    for i in 0..v.len() {
        let p = v[i];
        let q = v[(i + 1) % v.len()];
        let pin = p[0] >= -eps;
        let qin = q[0] >= -eps;
        if pin {
            out.push([if p[0] > eps { p[0] } else { 0.0 }, p[1]]);
        }
        if pin != qin && (p[0] - q[0]).abs() > eps {
            out.push([0.0, p[1] + (q[1] - p[1]) * (p[0] / (p[0] - q[0]))]);
        }
    }
    out
}

/// No point twice, and no point between two others on the same straight run (on the axis).
pub fn tidy(v: &[V2], tol: f64, closed: bool) -> Vec<V2> {
    let mut out: Vec<V2> = v.iter().enumerate().filter(|(i, p)| *i == 0 || l2(s2(**p, v[*i - 1])) > tol).map(|(_, p)| *p).collect();
    if closed && out.len() > 1 && l2(s2(out[0], out[out.len() - 1])) <= tol {
        out.pop();
    }
    let mut again = true;
    while again && out.len() > 3 {
        again = false;
        let n = out.len();
        let (from, to) = if closed { (0, n) } else { (1, n - 1) };
        for i in from..to {
            let p = out[(i + n - 1) % n];
            let q = out[i];
            let r = out[(i + 1) % n];
            if q[0] == 0.0 && p[0] == 0.0 && r[0] == 0.0 {
                out.remove(i);
                again = true;
                break;
            }
        }
    }
    out
}

fn seg(g: &Geo, mv: V3, a: V2, b: V2) -> ProfCurve {
    ProfCurve::Line { a: add(g.sec.to3(a), mv), b: add(g.sec.to3(b), mv) }
}

/// `curves3(G, prof, move, flip)`: the profile as curves in space, the blend's own curve first; `flip` runs the loop the other
/// way round.
pub fn curves3(g: &Geo, prof: &Profile, mv: V3, flip: bool) -> Result<Vec<ProfCurve>, KernelError> {
    let to3 = |p: V2| add(g.sec.to3(p), mv);
    let rev = matches!(g.sec.sweep, Sweep::Revolve { .. });
    let tol = 1e-9 * g.size;
    let mut list: Vec<ProfCurve> = Vec::new();
    if let Some(cps) = &prof.cps {
        let n = cps.len().wrapping_sub(1);
        let mut knots = vec![0.0; n.wrapping_add(1)];
        knots.extend(vec![1.0; n.wrapping_add(1)]);
        list.push(ProfCurve::Nurbs { degree: n, knots, cps: cps.iter().map(|q| to3(*q)).collect(), w: prof.w.clone() });
        let pts = tidy(&prof.path, tol, false);
        for i in 0..pts.len().saturating_sub(1) {
            list.push(seg(g, mv, pts[i], pts[i + 1]));
        }
    } else if let Some(o) = prof.o {
        let x = unit(sub(to3(prof.start), to3(o)));
        let a = angle_between(s2(prof.start, o), s2(prof.end, o));
        let z = mul(cross(g.sec.u, g.sec.v), js::sign(a));
        list.push(ProfCurve::Arc { c: to3(o), x, y: cross(z, x), r: prof.r, t0: 0.0, t1: a.abs() });
        let pts = tidy(&prof.path, tol, false);
        for i in 0..pts.len().saturating_sub(1) {
            list.push(seg(g, mv, pts[i], pts[i + 1]));
        }
    } else {
        let mut v: Vec<V2> = vec![prof.start, prof.end];
        if prof.path.len() > 2 {
            v.extend_from_slice(&prof.path[1..prof.path.len() - 1]);
        }
        if rev {
            v = clip_loop(&v, tol);
            // begin with the blend's own segment: the one that runs along the line start -> end
            let u = u2(s2(prof.end, prof.start));
            let on = |p: V2| d2(s2(p, prof.start), perp2(u)).abs() <= 10.0 * tol;
            let n = v.len();
            let k = (0..n).find(|i| {
                let p = v[*i];
                let q = v[(*i + 1) % n];
                on(p) && on(q) && l2(s2(p, q)) > tol && d2(s2(q, p), u) > 0.0
            });
            let Some(k) = k else { return Err(no0("profile")) };
            v.rotate_left(k);
        }
        let v = tidy(&v, tol, true);
        for i in 0..v.len() {
            list.push(seg(g, mv, v[i], v[(i + 1) % v.len()]));
        }
    }
    if !flip {
        return Ok(list);
    }
    list.reverse();
    Ok(list
        .into_iter()
        .map(|c| match c {
            ProfCurve::Line { a, b } => ProfCurve::Line { a: b, b: a },
            ProfCurve::Nurbs { degree, knots, mut cps, mut w } => {
                cps.reverse();
                w.reverse();
                ProfCurve::Nurbs { degree, knots, cps, w }
            }
            ProfCurve::Arc { c, x, y, r, t1, .. } => {
                ProfCurve::Arc { c, x: add(mul(x, cos(t1)), mul(y, sin(t1))), y: add(mul(x, sin(t1)), mul(y, -cos(t1))), r, t0: 0.0, t1 }
            }
        })
        .collect())
}

fn sweep_dir(g: &Geo) -> V3 {
    match g.sec.sweep {
        Sweep::Extrude { dir } => dir,
        Sweep::Revolve { .. } => [f64::NAN; 3],
    }
}

fn edge_at(topo: &Topo, q: i64) -> Result<&Edge, KernelError> {
    topo.edges.get((q.unsigned_abs() as usize).wrapping_sub(1)).ok_or_else(|| no0("edge"))
}

/// `overrun(topo, G, edgeIndex, end, want)`: how far a straight tool may run on past an end of its edge: only where every other
/// face there closes the edge off.
pub fn overrun(topo: &Topo, g: &Geo, edge_index: usize, end: usize, want: f64) -> Result<f64, KernelError> {
    let v = g.e.v[end];
    let out = mul(sweep_dir(g), if end != 0 { 1.0 } else { -1.0 });
    let mut named: Vec<&str> = g.s.iter().map(|s| s.name.as_str()).collect();
    named.extend(g.skip.iter().map(|s| s.as_str()));
    let vp = topo.vertices.get(v).copied().unwrap_or([f64::NAN; 3]);
    let mut any = false;
    for f in &topo.faces {
        let mut touches = false;
        for l in &f.loops {
            for q in l {
                let k = edge_at(topo, *q)?;
                if k.v.contains(&v) && (q.unsigned_abs() as usize).wrapping_sub(1) != edge_index {
                    touches = true;
                }
            }
        }
        if !touches || named.contains(&f.name.as_str()) {
            continue;
        }
        if dot(outward_at(f, vp)?, out) <= 0.2 {
            return Ok(0.0);
        }
        any = true;
    }
    Ok(if any { want } else { 0.0 })
}

/// At this end of the edge every other face turns away from it, so a tool may run past.
pub fn closed_off(topo: &Topo, g: &Geo, edge_index: usize, end: usize) -> Result<bool, KernelError> {
    let e = &g.e;
    let v = e.v[end];
    let p = topo.vertices.get(v).copied().unwrap_or([f64::NAN; 3]);
    let axis = cross(e.c.x, e.c.y);
    let out = mul(unit(cross(axis, sub(p, e.c.c))), if end != 0 { 1.0 } else { -1.0 });
    let named: Vec<&str> = g.s.iter().map(|s| s.name.as_str()).collect();
    let mut any = false;
    for f in &topo.faces {
        let mut touches = false;
        for l in &f.loops {
            for q in l {
                if (q.unsigned_abs() as usize).wrapping_sub(1) != edge_index && edge_at(topo, *q)?.v.contains(&v) {
                    touches = true;
                }
            }
        }
        if !touches || named.contains(&f.name.as_str()) {
            continue;
        }
        if dot(outward_at(f, p)?, out) <= 0.2 {
            return Ok(false);
        }
        any = true;
    }
    Ok(any)
}

/// `turnCurve(c, o, k, a)`: the curve turned by `a` about the axis through `o` along `k`.
pub fn turn_curve(c: &ProfCurve, o: V3, k: V3, a: f64) -> ProfCurve {
    let (cc, s) = (cos(a), sin(a));
    let rv = |v: V3| add(add(mul(v, cc), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - cc)));
    let rp = |p: V3| add(o, rv(sub(p, o)));
    match c {
        ProfCurve::Line { a, b } => ProfCurve::Line { a: rp(*a), b: rp(*b) },
        ProfCurve::Nurbs { degree, knots, cps, w } => {
            ProfCurve::Nurbs { degree: *degree, knots: knots.clone(), cps: cps.iter().map(|p| rp(*p)).collect(), w: w.clone() }
        }
        ProfCurve::Arc { c, x, y, r, t0, t1 } => ProfCurve::Arc { c: rp(*c), x: rv(*x), y: rv(*y), r: *r, t0: *t0, t1: *t1 },
    }
}

/// The tool solid and what to do with it.
struct Tool {
    solid: Handle,
    convex: bool,
    fitted: bool,
}

fn jsign_or_one(x: f64) -> f64 {
    let s = js::sign(x);
    if js::truthy(s) { s } else { 1.0 }
}

fn spec_with_radius(spec: &Spec, radius: f64) -> Spec {
    Spec { radius, ..spec.clone() }
}

/// `makeTool(api, topo, edgeIndex, spec, flip, across)`.
fn make_tool<A: BlendApi>(
    api: &mut A,
    topo: &Topo,
    edge_index: usize,
    spec: &Spec,
    flip: bool,
    across: Option<(usize, [usize; 2])>,
) -> Result<Tool, KernelError> {
    let g = match across {
        Some((face, pair)) => sides_across(topo, face, pair)?,
        None => sides(topo, edge_index, spec.side.as_ref())?,
    };
    let k = blend_curve(&g, spec)?;
    // about an axis, a contact point across the axis is no point of its face
    if matches!(g.sec.sweep, Sweep::Revolve { .. }) && [k.t1, k.t2].iter().any(|q| q[0] < -1e-9 * g.size) {
        return Err(no0("too_far"));
    }
    let prof = tool_profile(&g, &k)?;
    let name = if spec.kind == BlendKind::Fillet { "fillet" } else { "chamfer" };
    let e = &g.e;
    let vtx = |i: usize| topo.vertices.get(i).copied().unwrap_or([f64::NAN; 3]);
    let tool: Handle;
    match g.sec.sweep {
        Sweep::Extrude { .. } => {
            let dir = unit(e.c.d);
            let length = e.t[1] - e.t[0];
            let want = 2.0 * js::max(l2(s2(k.t1, g.sec.p)), l2(s2(k.t2, g.sec.p)));
            let mut ext = [0.0; 2];
            for (end, x) in ext.iter_mut().enumerate() {
                *x = if g.convex { overrun(topo, &g, edge_index, end, want)? } else { 0.0 };
            }
            let mid = g.sec.m.p;
            let from = sub(vtx(e.v[0]), mul(dir, ext[0]));
            let mv = mul(dir, dot(sub(from, mid), dir));
            let along_at = |f: f64| mul(dir, dot(sub(add(vtx(e.v[0]), mul(dir, f * length)), mid), dir));
            if let (BlendKind::Fillet, Some(radii)) = (spec.kind, &spec.radii) {
                // a radius law along the edge, [[fraction of the edge from its start, radius]], linear between the stops
                if !g.s.iter().all(|q| q.curve.line) {
                    return Err(no0("variable_curved_face"));
                }
                if let Some(none) = radii.iter().position(|r| r[1] == 0.0) {
                    // the radius runs out to nothing at one end of the edge: the tool is the cone over the far end's profile
                    // with its apex at the corner
                    if radii.len() != 2 {
                        return Err(no0("variable_round_edge"));
                    }
                    let open = 1 - none;
                    let over = ext[open];
                    let r_open = radii[open][1] * (length + over) / length;
                    let kk = blend_curve(&g, &spec_with_radius(spec, r_open))?;
                    let curves =
                        curves3(&g, &tool_profile(&g, &kk)?, along_at(if open != 0 { 1.0 + over / length } else { -over / length }), flip)?;
                    let apex = add(g.sec.to3(g.sec.p), along_at(none as f64));
                    let mut faces = vec![ToolFace::Planar { loops: vec![curves.clone()] }];
                    for c in &curves {
                        match c {
                            ProfCurve::Line { a, b } => {
                                faces.push(ToolFace::Planar {
                                    loops: vec![vec![c.clone(), ProfCurve::Line { a: *b, b: apex }, ProfCurve::Line { a: apex, b: *a }]],
                                });
                            }
                            ProfCurve::Arc { c: cc, x, y, r, t0, t1 } if t1 - t0 < std::f64::consts::PI * 0.99 => {
                                let h = (t1 - t0) / 2.0;
                                let w = cos(h);
                                let at = |t: f64, rr: f64| add(*cc, add(mul(*x, rr * cos(t)), mul(*y, rr * sin(t))));
                                faces.push(ToolFace::Bspline {
                                    deg_u: 2,
                                    deg_v: 1,
                                    knots_u: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                                    knots_v: vec![0.0, 0.0, 1.0, 1.0],
                                    cps: vec![vec![at(*t0, *r), apex], vec![at(t0 + h, r / w), apex], vec![at(*t1, *r), apex]],
                                    w: vec![vec![1.0, 1.0], vec![w, w], vec![1.0, 1.0]],
                                });
                            }
                            _ => return Err(no0("variable_round_edge")),
                        }
                    }
                    let solid = api.surface_solid(faces, name)?;
                    return Ok(Tool { solid, convex: g.convex, fitted: false });
                }
                let mut sections = Vec::new();
                for r in radii {
                    let kk = blend_curve(&g, &spec_with_radius(spec, r[1]))?;
                    sections.push(curves3(&g, &tool_profile(&g, &kk)?, along_at(r[0]), flip)?);
                }
                tool = api.loft(sections, 1, name)?;
            } else if let (BlendKind::Chamfer, Some(d1_end)) = (spec.kind, spec.d1_end) {
                // the distance on face A runs linearly along the edge: a ruled loft between the two end profiles
                let slope = (d1_end - spec.d1) / length;
                let sec_at = |s: f64| -> Result<Vec<ProfCurve>, KernelError> {
                    let kk = blend_curve(&g, &Spec { d1: spec.d1 + slope * s, ..spec.clone() })?;
                    curves3(&g, &tool_profile(&g, &kk)?, mul(dir, dot(sub(add(vtx(e.v[0]), mul(dir, s)), mid), dir)), flip)
                };
                let first = sec_at(-ext[0])?;
                let second = sec_at(length + ext[1])?;
                tool = api.loft(vec![first, second], 1, name)?;
            } else {
                let profile = curves3(&g, &prof, mv, flip)?;
                tool = api.extrude(profile, dir, length + ext[0] + ext[1], name)?;
            }
            Ok(Tool { solid: tool, convex: g.convex, fitted: false })
        }
        Sweep::Revolve { axis, base } => {
            if spec.d1_end.is_some() || spec.radii.is_some() {
                let solid = variable_revolved(api, topo, &g, edge_index, spec, flip, name)?;
                return Ok(Tool { solid, convex: g.convex, fitted: true });
            }
            let sweep = e.t[1] - e.t[0];
            let mut profile = curves3(&g, &prof, [0.0; 3], flip)?;
            // the profile stands at the edge's middle: turned back to its start
            let back = -sweep / 2.0;
            let sense = jsign_or_one(dot(cross(e.c.x, e.c.y), axis));
            if sweep < TAU * (1.0 - 1e-9) {
                profile = profile.iter().map(|c| turn_curve(c, base, axis, back * sense)).collect();
            }
            let solid = api.revolve(profile, base, axis, js::min(TAU, sweep), name)?;
            Ok(Tool { solid, convex: g.convex, fitted: false })
        }
    }
}

/// `variableRevolved(...)`: a distance that runs linearly with the angle along a circular edge: the chamfer is then ruled between
/// two spirals, which no sweep of the kernel makes. The kernel skins (degree 3) sections taken every few degrees: a FITTED
/// surface, said so by the caller.
pub fn variable_revolved<A: BlendApi>(
    api: &mut A,
    topo: &Topo,
    g: &Geo,
    edge_index: usize,
    spec: &Spec,
    flip: bool,
    name: &str,
) -> Result<Handle, KernelError> {
    let e = &g.e;
    let sweep = e.t[1] - e.t[0];
    let Sweep::Revolve { axis: k, base: o } = g.sec.sweep else { return Err(no0("variable_closed_edge")) };
    if !(sweep < TAU * (1.0 - 1e-9)) {
        return Err(no0("variable_closed_edge"));
    }
    let sense = jsign_or_one(dot(cross(e.c.x, e.c.y), k));
    // the sizes at an angle a from the edge's start (beyond the ends the law runs on): (radius, d1)
    let size = |a: f64| -> Result<(f64, f64), KernelError> {
        if let Some(radii) = &spec.radii {
            if radii.len() != 2 {
                return Err(no0("variable_round_edge"));
            }
            let (r0, r1) = (radii[0][1], radii[1][1]);
            Ok((r0 + ((r1 - r0) * a) / sweep, f64::NAN))
        } else {
            let d1_end = spec.d1_end.unwrap_or(f64::NAN);
            Ok((f64::NAN, spec.d1 + ((d1_end - spec.d1) * a) / sweep))
        }
    };
    let pick = |s: (f64, f64)| if js::truthy(s.0) { s.0 } else { s.1 };
    // run a little past an end where the faces there close the edge off
    let room = js::min(0.15, js::max(pick(size(0.0)?), pick(size(sweep)?)) / e.c.a);
    let mut ext = [0.0; 2];
    for (end, x) in ext.iter_mut().enumerate() {
        *x = if g.convex && closed_off(topo, g, edge_index, end)? { room } else { 0.0 };
    }
    let total = sweep + ext[0] + ext[1];
    let n = js::max(8.0, (total / (std::f64::consts::PI / 48.0)).ceil());
    // (the JavaScript would run on for ever, or out of memory, past this)
    if n > 1e6 {
        return Err(no0("profile"));
    }
    let mut sections = Vec::new();
    let mut i = 0.0;
    while i <= n {
        let a = -ext[0] + (total * i) / n;
        let (rad, d1) = size(a)?;
        let sp = if spec.radii.is_some() { Spec { radius: rad, ..spec.clone() } } else { Spec { d1, ..spec.clone() } };
        let c = blend_curve(g, &sp)?;
        let curves = curves3(g, &tool_profile(g, &c)?, [0.0; 3], flip)?;
        sections.push(curves.iter().map(|q| turn_curve(q, o, k, (a - sweep / 2.0) * sense)).collect());
        i += 1.0;
    }
    api.loft(sections, 3, name)
}

// ------------------------------------------------------------------------------------------------ the entry points

fn drop_with<A: BlendApi>(api: &mut A, solid: Handle, why: &str) -> KernelError {
    match api.dispose(solid) {
        Err(e) => e,
        Ok(()) => no0(why),
    }
}

fn attempt<A: BlendApi>(
    api: &mut A,
    solid: Handle,
    topo: &Topo,
    before: f64,
    edge_index: usize,
    spec: &Spec,
    flip: bool,
    across: Option<(usize, [usize; 2])>,
) -> Result<BlendResult, KernelError> {
    let tool = make_tool(api, topo, edge_index, spec, flip, across)?;
    let made = (|| -> Result<(BlendResult, f64), KernelError> {
        let tool_volume = api.volume(tool.solid)?;
        if !(tool_volume > 0.0) {
            return Err(no0("tool_inside_out"));
        }
        let res = api.boolean(solid, tool.solid, tool.convex)?;
        Ok((res, tool_volume))
    })();
    api.dispose(tool.solid)?;
    let (res, tool_volume) = made?;
    let after = match api.volume(res.solid) {
        Ok(v) => v,
        Err(e) => {
            api.dispose(res.solid)?;
            return Err(e);
        }
    };
    let change = after - before;
    if res.shells != api.shells(solid)? {
        return Err(drop_with(api, res.solid, "pieces"));
    }
    // taken away (added), and never more than the tool holds
    if !(if tool.convex { change < 0.0 } else { change > 0.0 }) || change.abs() > tool_volume * (1.0 + 1e-7) {
        return Err(drop_with(api, res.solid, "volume"));
    }
    let has = api.faces(res.solid)?.iter().any(|f| {
        let n = match &f.base {
            Some(b) if !b.is_empty() => b.as_str(),
            _ => f.name.as_str(),
        };
        n.starts_with("fillet.") || n.starts_with("chamfer.")
    });
    if !has {
        return Err(drop_with(api, res.solid, "no_face"));
    }
    Ok(BlendResult { fitted_blend: tool.fitted, ..res })
}

fn blend_edge<A: BlendApi>(
    api: &mut A,
    solid: Handle,
    edge_index: usize,
    spec: &Spec,
    across: Option<(usize, [usize; 2])>,
) -> Result<BlendResult, KernelError> {
    let topo = api.topology(solid)?;
    let before = api.volume(solid)?;
    // SMLib's sweeps come out inside out for a profile run one way round (its Boolean then keeps the wrong side): the other way
    // is tried, and whatever comes out is held to the checks before it is handed on.
    let mut first: Option<KernelError> = None;
    for flip in [false, true] {
        match attempt(api, solid, &topo, before, edge_index, spec, flip, across) {
            Ok(r) => return Ok(r),
            Err(e) => {
                if first.is_none() {
                    first = Some(e);
                }
            }
        }
    }
    Err(first.unwrap_or_else(|| no0("edge")))
}

/// `sectionBlend(api, solid, edgeIndex, spec)`: blend one edge; the solid given stays as it is.
pub fn section_blend<A: BlendApi>(api: &mut A, solid: Handle, edge_index: usize, spec: &Spec) -> Result<BlendResult, KernelError> {
    blend_edge(api, solid, edge_index, spec, None)
}

/// `acrossBlend(api, solid, faceIndex, pair, spec)`: round the edge that two parallel straight edges of one face stand in for
/// (see [`sides_across`]): the ball rolls on the faces beyond them and the face between is swallowed. The solid given stays as it
/// is. The caller checks that the face is gone.
pub fn across_blend<A: BlendApi>(
    api: &mut A,
    solid: Handle,
    face_index: usize,
    pair: [usize; 2],
    spec: &Spec,
) -> Result<BlendResult, KernelError> {
    blend_edge(api, solid, pair[0], spec, Some((face_index, pair)))
}

/// `coneBlend(api, solid, edgeIndex, radii, coneName)`: the round a ball rolls along ONE straight edge between two flat faces
/// while its radius runs linearly from one end to the other: the balls' envelope is a right circular cone that touches both faces.
/// The tool is what lies between the two faces and the plane through the two lines of contact, less that cone. Where the faces at
/// an end close the edge off, the tool runs on past it. The solid given stays as it is. `radii`: the radius at each end vertex of
/// the edge, `(vertex index, radius)`.
pub fn cone_blend<A: BlendApi>(
    api: &mut A,
    solid: Handle,
    edge_index: usize,
    radii: &[(usize, f64)],
    cone_name: &str,
) -> Result<BlendResult, KernelError> {
    let topo = api.topology(solid)?;
    let before = api.volume(solid)?;
    let g = sides(&topo, edge_index, None)?;
    if !matches!(g.sec.sweep, Sweep::Extrude { .. }) || !g.s.iter().all(|q| q.curve.line) {
        return Err(no0("variable_curved_face"));
    }
    let e = &g.e;
    let d = unit(e.c.d);
    let ee = |t: f64| add(e.c.p, mul(e.c.d, t));
    let vtx = |i: usize| topo.vertices.get(i).copied().unwrap_or([f64::NAN; 3]);
    let radius_of = |v: usize| radii.iter().find(|(i, _)| *i == v).map(|(_, r)| *r).unwrap_or(f64::NAN);
    let mut ends: Vec<(f64, f64)> = e.v.iter().map(|v| (dot(sub(vtx(*v), e.c.p), d), radius_of(*v))).collect();
    ends.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if ends.len() != 2 || !ends.iter().all(|q| q.1 > 0.0) || !(ends[1].0 - ends[0].0 > 1e-9 * g.size) {
        return Err(no0("edge"));
    }
    let k = (ends[1].1 - ends[0].1) / (ends[1].0 - ends[0].0);
    if k.abs() < 1e-12 {
        return Err(no0("variable_constant"));
    }
    let dir3 = |a: V2| add(mul(g.sec.u, a[0]), mul(g.sec.v, a[1]));
    let ua = dir3(g.s[0].into);
    let ub = dir3(g.s[1].into);
    let phi = libm::acos(js::max(-1.0, js::min(1.0, dot(ua, ub)))) / 2.0;
    if !(sin(phi) > 1e-6 && cos(phi) > 1e-6) {
        return Err(no0("smooth_edge"));
    }
    let w = unit(add(ua, ub));
    let cot = cos(phi) / sin(phi);
    let ts = ends[0].0 - ends[0].1 / k;
    let o = ee(ts);
    let r_at = |t: f64| k * (t - ts);
    let run = add(d, mul(w, k / sin(phi)));
    let ax = mul(unit(run), js::sign(k));
    let tan_a = k.abs() / (dot(run, run) - k * k).sqrt();
    // past an end the faces close off, but never near the apex
    let want = 2.0 * js::max(ends[0].1, ends[1].1) * cot;
    let forward = dot(sub(vtx(e.v[1]), vtx(e.v[0])), d) > 0.0;
    let mut ext = [0.0; 2];
    for (end, x) in ext.iter_mut().enumerate() {
        *x = if g.convex { overrun(&topo, &g, edge_index, if forward { end } else { 1 - end }, want)? } else { 0.0 };
    }
    let span: Vec<f64> = [ends[0].0 - ext[0], ends[1].0 + ext[1]]
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let least = ts + (0.25 * ends[i].1) / k;
            if i == (if k > 0.0 { 0 } else { 1 }) { if k > 0.0 { js::max(*t, least) } else { js::min(*t, least) } } else { *t }
        })
        .collect();
    let tri = |t: f64| {
        let a = ee(t);
        let l = r_at(t) * cot;
        [a, add(a, mul(ua, l)), add(a, mul(ub, l))]
    };
    let tt: Vec<[V3; 3]> = span.iter().map(|t| tri(*t)).collect();
    let heights: Vec<f64> = tt.iter().flatten().map(|p| dot(sub(*p, o), ax)).collect();
    let h1 = 0.5 * heights.iter().copied().fold(f64::INFINITY, js::min);
    let h2 = 1.5 * heights.iter().copied().fold(f64::NEG_INFINITY, js::max);
    if !(h1 > 0.0) {
        return Err(no0("too_far"));
    }
    let make_loop = |q: &[V3; 3], flip: bool| -> Vec<ProfCurve> {
        let l: Vec<ProfCurve> = [[q[0], q[1]], [q[1], q[2]], [q[2], q[0]]].iter().map(|p| ProfCurve::Line { a: p[0], b: p[1] }).collect();
        if flip {
            l.into_iter().rev().map(|c| if let ProfCurve::Line { a, b } = c { ProfCurve::Line { a: b, b: a } } else { c }).collect()
        } else {
            l
        }
    };
    let mut made: Vec<Handle> = Vec::new();
    let mut res: Option<Handle> = None;
    let body = (|| -> Result<BlendResult, KernelError> {
        let mut wedge: Option<Handle> = None;
        for flip in [false, true] {
            let x = api.loft(tt.iter().map(|q| make_loop(q, flip)).collect(), 1, "blendtool")?;
            made.push(x);
            if api.volume(x)? > 0.0 {
                wedge = Some(x);
                break;
            }
        }
        let Some(wedge) = wedge else { return Err(no0("tool_inside_out")) };
        let cone = api.cone(add(o, mul(ax, h1)), ax, h1 * tan_a, h2 * tan_a, h2 - h1, cone_name)?;
        made.push(cone);
        let tool = api.boolean(wedge, cone, true)?.solid;
        made.push(tool);
        let tool_volume = api.volume(tool)?;
        if !(tool_volume > 0.0) {
            return Err(no0("tool_inside_out"));
        }
        let r = api.boolean(solid, tool, g.convex)?;
        res = Some(r.solid);
        let change = api.volume(r.solid)? - before;
        if r.shells != api.shells(solid)? {
            return Err(no0("pieces"));
        }
        if !(if g.convex { change < 0.0 } else { change > 0.0 }) || change.abs() > tool_volume * (1.0 + 1e-7) {
            return Err(no0("volume"));
        }
        res = None;
        Ok(r)
    })();
    // whatever happens, what is left over goes (a failure to free replaces the result, as a throw in `finally` does)
    let mut late: Option<KernelError> = None;
    if let Some(r) = res {
        if let Err(e) = api.dispose(r) {
            late = Some(e);
        }
    }
    for h in made {
        if let Err(e) = api.dispose(h) {
            late = Some(e);
        }
    }
    match late {
        Some(e) => Err(e),
        None => body,
    }
}
