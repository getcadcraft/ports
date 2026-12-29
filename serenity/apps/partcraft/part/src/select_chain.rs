//! select-chain.js (0.17.0, 0.15 ORS4.34): picking by how faces and edges run into each other — the turn between the two faces of
//! an edge (`turn_angles`), the edges that carry on without a corner (`tangent_edges`), the faces joined smoothly (`tangent_faces`),
//! the loop an edge is on (`loop_edges`) and the edges sharper than a limit (`sharp_edges`). Geometry only; no words.
//!
//! A [`Body`] is what the rebuilds write: faces `{ name, type, n? }`, edges `{ faces: [A, B], a, b, at, type, circ?, pts? }` and
//! optionally the built mesh `{ positions, indices }` with `triFace` (the face index of each triangle). A point is read as three
//! numbers; a missing or non-number coordinate reads as NaN (as arithmetic on `undefined` does in JS).

use crate::jv;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub type V3 = [f64; 3];

pub fn sub(p: V3, q: V3) -> V3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
pub fn add(p: V3, q: V3) -> V3 {
    [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
}
pub fn mul(p: V3, k: f64) -> V3 {
    [p[0] * k, p[1] * k, p[2] * k]
}
pub fn dot(p: V3, q: V3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}
pub fn cross(u: V3, v: V3) -> V3 {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}
pub fn len(v: V3) -> f64 {
    crate::js::hypot3(v[0], v[1], v[2])
}
/// `unit(v)`: the unit vector, None for a zero (or NaN) length.
pub fn unit(v: V3) -> Option<V3> {
    let l = len(v);
    if l > 0.0 { Some([v[0] / l, v[1] / l, v[2] / l]) } else { None }
}
/// Angle between two vectors in degrees.
pub fn angle_of(u: V3, v: V3) -> f64 {
    crate::js::atan2(len(cross(u, v)), dot(u, v)) * 180.0 / std::f64::consts::PI
}

fn pt(v: Option<&Value>) -> Option<V3> {
    let a = jv::as_arr(v)?;
    Some([0, 1, 2].map(|k| jv::as_num(a.get(k)).unwrap_or(f64::NAN)))
}

/// A face of a body.
#[derive(Debug, Clone, Default)]
pub struct Face {
    pub name: Option<String>,
    pub kind: String,
    /// Outward normal of a plane (`Array.isArray(f.n)`).
    pub n: Option<V3>,
    /// A cylinder's or cone's axis `{ o, d }`.
    pub axis: Option<(V3, V3)>,
    pub area: Option<f64>,
    pub at: Option<V3>,
    pub o: Option<V3>,
}

/// A circle edge's `{ c, n, r }`.
#[derive(Debug, Clone)]
pub struct Circ {
    pub c: V3,
    pub n: V3,
    pub r: f64,
}

/// An edge of a body.
#[derive(Debug, Clone, Default)]
pub struct Edge {
    /// `e.faces` (None when the edge has no `faces` array); a name that is not a string reads as None.
    pub faces: Option<Vec<Option<String>>>,
    pub a: Option<V3>,
    pub b: Option<V3>,
    pub len: Option<f64>,
    pub kind: String,
    pub circ: Option<Circ>,
    pub at: Option<V3>,
    pub pts: Option<Vec<V3>>,
}

/// The mesh the build wrote: `positions` (x, y, z, …) and `indices` (three per triangle).
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub positions: Vec<f64>,
    pub indices: Vec<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Body {
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    pub mesh: Option<Mesh>,
    pub tri_face: Option<Vec<f64>>,
}

fn name_of(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::to_string)
}

impl Body {
    /// A body from its JSON (`None` when `faces` or `edges` is not an array, the case select-rules refuses with `rule.err.no_body`;
    /// select-chain itself reads a missing list as empty — [`Body::from_json_lenient`]).
    pub fn from_json(v: &Value) -> Option<Body> {
        if !matches!(v.get("faces"), Some(Value::Array(_))) || !matches!(v.get("edges"), Some(Value::Array(_))) {
            return None;
        }
        Some(Self::from_json_lenient(v))
    }
    pub fn from_json_lenient(v: &Value) -> Body {
        let faces = jv::arr(v.get("faces"))
            .iter()
            .map(|f| Face {
                name: name_of(f.get("name")),
                kind: jv::as_str(f.get("type")).unwrap_or("").to_string(),
                n: if matches!(f.get("n"), Some(Value::Array(_))) { pt(f.get("n")) } else { None },
                axis: f
                    .get("axis")
                    .filter(|a| a.is_object())
                    .map(|a| (pt(a.get("o")).unwrap_or([f64::NAN; 3]), pt(a.get("d")).unwrap_or([f64::NAN; 3]))),
                area: jv::as_num(f.get("area")),
                at: pt(f.get("at")),
                o: pt(f.get("o")),
            })
            .collect();
        let edges = jv::arr(v.get("edges"))
            .iter()
            .map(|e| Edge {
                faces: jv::as_arr(e.get("faces")).map(|a| a.iter().map(|x| name_of(Some(x))).collect()),
                a: pt(e.get("a")),
                b: pt(e.get("b")),
                len: jv::as_num(e.get("len")),
                kind: jv::as_str(e.get("type")).unwrap_or("").to_string(),
                circ: e.get("circ").filter(|c| c.is_object()).map(|c| Circ {
                    c: pt(c.get("c")).unwrap_or([f64::NAN; 3]),
                    n: pt(c.get("n")).unwrap_or([f64::NAN; 3]),
                    r: jv::as_num(c.get("r")).unwrap_or(f64::NAN),
                }),
                at: pt(e.get("at")),
                pts: jv::as_arr(e.get("pts")).map(|a| a.iter().map(|p| pt(Some(p)).unwrap_or([f64::NAN; 3])).collect()),
            })
            .collect();
        let mesh = v.get("mesh").filter(|m| jv::truthy(Some(m))).map(|m| Mesh {
            positions: jv::arr(m.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
            indices: jv::arr(m.get("indices")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
        });
        let tri_face = jv::as_arr(v.get("triFace")).map(|a| a.iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect());
        Body { faces, edges, mesh, tri_face }
    }
}

pub fn is_flat(f: &Face) -> bool {
    f.kind == "plane" && f.n.is_some()
}

/// The nearest point of triangle (a, b, c) to p (Ericson, Real-Time Collision Detection).
pub fn closest(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, mul(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * den), mul(ac, vc * den)))
}

/// Triangle numbers of each face index (`tris()`).
type ByFace = HashMap<i64, Vec<usize>>;

fn face_key(x: f64) -> i64 {
    // a face index is a small integer; anything else gets a key no face has
    if x.is_finite() && x.trunc() == x { x as i64 } else { i64::MIN }
}

/// The outward normal of face `fi` at the point p, from the triangles of the mesh that belong to it; None when there are none.
pub fn mesh_normal(body: &Body, by_face: &ByFace, fi: usize, p: V3) -> Option<V3> {
    let list = by_face.get(&(fi as i64))?;
    if list.is_empty() {
        return None;
    }
    let mesh = body.mesh.as_ref()?;
    let vert = |t: usize, k: usize| -> V3 {
        let i = mesh.indices.get(t * 3 + k).copied().unwrap_or(f64::NAN) * 3.0;
        let g =
            |o: f64| if i.is_finite() && i >= 0.0 { mesh.positions.get((i + o) as usize).copied().unwrap_or(f64::NAN) } else { f64::NAN };
        [g(0.0), g(1.0), g(2.0)]
    };
    let mut best: Option<[V3; 3]> = None;
    let mut bd = f64::INFINITY;
    for &t in list {
        let v = [vert(t, 0), vert(t, 1), vert(t, 2)];
        let q = closest(p, v[0], v[1], v[2]);
        let d = len(sub(p, q));
        if d < bd {
            bd = d;
            best = Some(v);
        }
    }
    best.and_then(|v| unit(cross(sub(v[1], v[0]), sub(v[2], v[0]))))
}

/// `turnAngles(body)`: the turn (degrees) of every edge, `None` where it is not known; `exact[i]` is set for flat-to-flat edges.
#[derive(Debug, Clone, Default)]
pub struct Turns {
    pub angles: Vec<Option<f64>>,
    pub exact: Vec<bool>,
}

fn index_of(faces: &[Face]) -> HashMap<String, usize> {
    // `new Map(faces.map((f, i) => [f.name, i]))`: a later face of the same name wins
    let mut m = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        if let Some(n) = &f.name {
            m.insert(n.clone(), i);
        }
    }
    m
}

pub fn turn_angles(body: &Body) -> Turns {
    let (faces, edges) = (&body.faces, &body.edges);
    let idx = index_of(faces);
    let mut by_face: Option<ByFace> = None;
    let mut exact = vec![false; edges.len()];
    let mut angles = Vec::with_capacity(edges.len());
    for (i, e) in edges.iter().enumerate() {
        let (a, b) = match &e.faces {
            Some(f) => (f.first().cloned().flatten(), f.get(1).cloned().flatten()),
            None => (None, None),
        };
        let Some(an) = a.clone() else {
            angles.push(None);
            continue;
        };
        if a == b {
            angles.push(None);
            continue;
        }
        let ia = idx.get(&an).copied();
        let ib = b.as_ref().and_then(|n| idx.get(n)).copied();
        let (Some(ia), Some(ib)) = (ia, ib) else {
            angles.push(None);
            continue;
        };
        let (fa, fb) = (&faces[ia], &faces[ib]);
        if is_flat(fa) && is_flat(fb) {
            exact[i] = true;
            angles.push(Some(angle_of(fa.n.unwrap_or([f64::NAN; 3]), fb.n.unwrap_or([f64::NAN; 3]))));
            continue;
        }
        let Some(tri_face) = body.tri_face.as_ref().filter(|_| body.mesh.is_some()) else {
            angles.push(None);
            continue;
        };
        let p = e.at.or_else(|| match (e.a, e.b) {
            (Some(a), Some(b)) => Some(mul(add(a, b), 0.5)),
            _ => None,
        });
        let Some(p) = p else {
            angles.push(None);
            continue;
        };
        let tris = by_face.get_or_insert_with(|| {
            let mut m: ByFace = HashMap::new();
            for (t, f) in tri_face.iter().enumerate() {
                m.entry(face_key(*f)).or_default().push(t);
            }
            m
        });
        let na = if is_flat(fa) { fa.n.and_then(unit) } else { mesh_normal(body, tris, ia, p) };
        let nb = if is_flat(fb) { fb.n.and_then(unit) } else { mesh_normal(body, tris, ib, p) };
        angles.push(match (na, nb) {
            (Some(x), Some(y)) => Some(angle_of(x, y)),
            _ => None,
        });
    }
    Turns { angles, exact }
}

/// A turn this small counts as running on smoothly: 1 degree between two flat faces; 5 where a curved face's normal was read from the mesh.
pub const SMOOTH_FLAT: f64 = 1.0;
pub const SMOOTH_MESH: f64 = 5.0;
pub fn is_smooth(turns: &Turns, i: usize) -> bool {
    match turns.angles.get(i).copied().flatten() {
        Some(a) => a <= if turns.exact.get(i).copied().unwrap_or(false) { SMOOTH_FLAT } else { SMOOTH_MESH },
        None => false,
    }
}

/// `sharpEdges(body, minDeg, only)`: every edge whose turn is more than `min_deg` (and in `only`, when given).
pub fn sharp_edges(body: &Body, min_deg: f64, only: Option<&BTreeSet<usize>>) -> Vec<usize> {
    let turns = turn_angles(body);
    turns
        .angles
        .iter()
        .enumerate()
        .filter(|(i, a)| a.is_some_and(|a| a > min_deg) && only.is_none_or(|s| s.contains(i)))
        .map(|(i, _)| i)
        .collect()
}

// ---------------------------------------------------------------- chains of edges

fn chain_size(body: &Body) -> f64 {
    let mut m = 0.0_f64;
    for e in &body.edges {
        for p in [e.a, e.b].into_iter().flatten() {
            m = crate::js::max(crate::js::max(crate::js::max(m, crate::js::abs(p[0])), crate::js::abs(p[1])), crate::js::abs(p[2]));
        }
    }
    crate::js::max(m, 1.0)
}
fn near(p: V3, q: V3, tol: f64) -> bool {
    len(sub(p, q)) <= tol
}

/// The unit direction leading from the end p of edge e into the edge; None when it cannot be said.
pub fn leaving(e: &Edge, p: V3, tol: f64) -> Option<V3> {
    let (ea, eb) = (e.a?, e.b?);
    let at_a = near(p, ea, tol);
    let at_b = near(p, eb, tol);
    if !at_a && !at_b {
        return None;
    }
    if e.kind == "line" {
        return unit(sub(if at_a { eb } else { ea }, p));
    }
    if let Some(pts) = e.pts.as_ref().filter(|v| v.len() >= 2) {
        let list: Vec<V3> = if at_a { pts.clone() } else { pts.iter().rev().copied().collect() };
        return list.into_iter().find(|x| len(sub(*x, p)) > tol * 10.0).and_then(|q| unit(sub(q, p)));
    }
    if e.kind == "circle" {
        if let Some(c) = &e.circ {
            let t = unit(cross(c.n, sub(p, c.c)))?;
            let mid = e.at.unwrap_or(c.c);
            return Some(if dot(sub(mid, p), t) < 0.0 { mul(t, -1.0) } else { t });
        }
    }
    None
}

fn shares_face(o: &Edge, e: &Edge) -> bool {
    let (Some(of), Some(ef)) = (&o.faces, &e.faces) else { return false };
    of.iter().any(|n| ef.contains(n))
}

/// `tangentEdges(body, index, { tolDeg })`: the picked edge and every edge that carries on from it without a corner.
pub fn tangent_edges(body: &Body, index: usize, tol_deg: f64) -> Vec<usize> {
    let edges = &body.edges;
    let tol = chain_size(body) * 1e-5;
    if index >= edges.len() {
        return vec![];
    }
    let cos_tol = crate::js::cos(tol_deg * std::f64::consts::PI / 180.0);
    let mut seen: BTreeSet<usize> = BTreeSet::from([index]);
    let mut queue = vec![index];
    while let Some(ei) = queue.pop() {
        let e = &edges[ei];
        for p in [e.a, e.b].into_iter().flatten() {
            let Some(d0) = leaving(e, p, tol) else { continue };
            for (j, o) in edges.iter().enumerate() {
                if seen.contains(&j) || !shares_face(o, e) {
                    continue;
                }
                let Some(oa) = o.a else { continue };
                // `near(p, o.a) || near(p, o.b)`: o.b of an edge with an a but no b would throw in JS; read as not near
                if !(near(p, oa, tol) || o.b.is_some_and(|ob| near(p, ob, tol))) {
                    continue;
                }
                if let Some(d1) = leaving(o, p, tol) {
                    if -dot(d0, d1) >= cos_tol {
                        seen.insert(j);
                        queue.push(j);
                    }
                }
            }
        }
    }
    seen.into_iter().collect()
}

/// `tangentFaces(body, index)`: the picked face and every face joined to it across an edge the faces run smoothly over.
pub fn tangent_faces(body: &Body, index: usize) -> Vec<usize> {
    if index >= body.faces.len() {
        return vec![];
    }
    let turns = turn_angles(body);
    let idx = index_of(&body.faces);
    let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, e) in body.edges.iter().enumerate() {
        let Some(f) = &e.faces else { continue };
        let look = |k: usize| f.get(k).cloned().flatten().and_then(|n| idx.get(&n).copied());
        let (Some(a), Some(b)) = (look(0), look(1)) else { continue };
        if a == b || !is_smooth(&turns, i) {
            continue;
        }
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut seen: BTreeSet<usize> = BTreeSet::from([index]);
    let mut queue = vec![index];
    while let Some(x) = queue.pop() {
        for &j in next.get(&x).map_or(&[][..], Vec::as_slice) {
            if seen.insert(j) {
                queue.push(j);
            }
        }
    }
    seen.into_iter().collect()
}

/// `loopEdges(body, index, { face })`: the edges of the loop the picked edge is on, on one of its faces.
pub fn loop_edges(body: &Body, index: usize, face: Option<&str>) -> Vec<usize> {
    let edges = &body.edges;
    let Some(seed) = edges.get(index) else { return vec![] };
    let tol = chain_size(body) * 1e-5;
    let flat: HashSet<&str> = body.faces.iter().filter(|f| is_flat(f)).filter_map(|f| f.name.as_deref()).collect();
    let sf: Vec<Option<String>> = seed.faces.clone().unwrap_or_default();
    let name: Option<String> = match face {
        Some(fc) if !fc.is_empty() && sf.iter().any(|n| n.as_deref() == Some(fc)) => Some(fc.to_string()),
        _ => {
            sf.iter().find(|n| n.as_deref().is_some_and(|s| flat.contains(s))).cloned().flatten().or_else(|| sf.first().cloned().flatten())
        }
    };
    let mine: Vec<usize> = edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.faces.as_ref().is_some_and(|f| f.iter().any(|n| n.is_some() && *n == name)))
        .map(|(i, _)| i)
        .collect();
    let mut seen: BTreeSet<usize> = BTreeSet::from([index]);
    let mut queue = vec![index];
    while let Some(ei) = queue.pop() {
        let e = &edges[ei];
        for &j in &mine {
            if seen.contains(&j) {
                continue;
            }
            let o = &edges[j];
            let touches = [e.a, e.b].into_iter().flatten().any(|p| [o.a, o.b].into_iter().flatten().any(|q| near(p, q, tol)));
            if touches {
                seen.insert(j);
                queue.push(j);
            }
        }
    }
    seen.into_iter().collect()
}
