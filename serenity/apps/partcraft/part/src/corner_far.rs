//! corner-cut.js and hole-far.js (0.17.0): the Corner chamfer's corner finder, shape and tool; and a hole's far-side counterbore or
//! countersink with the ray test that says where a hole's axis leaves the material.

use crate::faces::Mesh;
use crate::js;
use crate::jv;
use crate::meshfaces::{EdgeRec, FaceRec};
use crate::vec::{self as v, V3};
use serde_json::Value;

// ---------------------------------------------------------------- corner-cut.js

/// One end of an edge at a corner: the edge's index, the edge and its other end.
#[derive(Clone, Debug)]
pub struct End<'a> {
    pub ei: usize,
    pub e: &'a EdgeRec,
    pub other: V3,
}
/// A point where edges end.
#[derive(Clone, Debug)]
pub struct CornerPoint<'a> {
    pub p: V3,
    pub ends: Vec<End<'a>>,
}

fn tol_of(edges: &[EdgeRec]) -> f64 {
    1e-6 * edges.iter().fold(1.0, |m, e| js::max(m, v::len(e.a)))
}

/// `cornerPoints(edges)`: the points where edges end.
pub fn corner_points(edges: &[EdgeRec]) -> Vec<CornerPoint<'_>> {
    let tol = tol_of(edges);
    let mut out: Vec<CornerPoint> = Vec::new();
    for (ei, e) in edges.iter().enumerate() {
        for (p, other) in [(e.a, e.b), (e.b, e.a)] {
            let at = out.iter().position(|x| v::len(v::sub(x.p, p)) <= tol);
            let k = at.unwrap_or_else(|| {
                out.push(CornerPoint { p, ends: Vec::new() });
                out.len() - 1
            });
            out[k].ends.push(End { ei, e: &edges[ei], other });
        }
    }
    out
}

/// The sorted distinct face names at a corner point.
pub fn names_of(c: &CornerPoint) -> Vec<String> {
    let mut n: Vec<String> = Vec::new();
    for x in &c.ends {
        for f in &x.e.faces {
            if !n.contains(f) {
                n.push(f.clone());
            }
        }
    }
    n.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    n
}

/// `cornerNear(points, p, tol)`: the corner point nearest `p` (within `tol`), or None.
pub fn corner_near<'a, 'b>(points: &'b [CornerPoint<'a>], p: V3, tol: f64) -> Option<&'b CornerPoint<'a>> {
    let mut best = None;
    let mut bd = tol;
    for c in points {
        let d = v::len(v::sub(c.p, p));
        if d <= bd {
            bd = d;
            best = Some(c);
        }
    }
    best
}

/// `cornerRef(v)`: what a part keeps for a picked corner.
pub fn corner_ref(c: &CornerPoint) -> Value {
    jv::obj(vec![("faces", jv::strs(&names_of(c))), ("at", Value::Array(c.p.iter().map(|&x| jv::num(js::fixed_num(x, 6))).collect()))])
}

/// `findCornerPoint(points, ref)`: the point a kept corner stands at now (`ref_faces`, `ref_at`).
pub fn find_corner_point<'a, 'b>(points: &'b [CornerPoint<'a>], ref_faces: &[String], ref_at: Option<V3>) -> Option<&'b CornerPoint<'a>> {
    let mut want: Vec<String> = ref_faces.to_vec();
    want.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let pick = |test: &dyn Fn(&[String]) -> bool| -> Option<&'b CornerPoint<'a>> {
        let mut best = None;
        let mut bd = f64::INFINITY;
        for c in points {
            if !test(&names_of(c)) {
                continue;
            }
            let d = ref_at.map_or(0.0, |a| v::len(v::sub(c.p, a)));
            if d < bd {
                bd = d;
                best = Some(c);
            }
        }
        best
    };
    pick(&|n| n.len() == 3 && n.iter().zip(&want).all(|(a, b)| a == b))
        .or_else(|| pick(&|n| n.len() > 3 && want.iter().all(|x| n.contains(x))))
}

/// The body a corner is measured on: the named faces and edges, and the mesh with each triangle's face (the kernel's).
pub struct CornerBody<'a> {
    pub faces: &'a [FaceRec],
    pub mesh: Option<(&'a Mesh, &'a [i32])>,
}

/// `into(body, fi, n, a, d, L)`: the direction in face `fi`, square to the edge a→a+d, pointing into the face.
pub fn into(mesh: &Mesh, tri_face: &[i32], fi: usize, n: V3, a: V3, d: V3, len: f64) -> Option<V3> {
    let (p, ix) = (&mesh.positions, &mesh.indices);
    let tol = 1e-5 * js::max(1.0, len);
    let u = v::norm(v::cross(d, n));
    for ti in 0..ix.len() / 3 {
        if tri_face.get(ti).copied() != i32::try_from(fi).ok() {
            continue;
        }
        let vs: Vec<V3> = (0..3)
            .map(|q| {
                let i = ix[ti * 3 + q] as usize;
                [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]
            })
            .collect();
        let off: Vec<f64> = vs
            .iter()
            .map(|&x| {
                let w = v::sub(x, a);
                v::len(v::sub(w, v::mul(d, v::dot(w, d))))
            })
            .collect();
        if off.iter().filter(|&&x| x <= tol).count() != 2 {
            continue;
        }
        let k = off.iter().position(|&x| x > tol)?;
        let far = vs[k];
        return Some(if v::dot(v::sub(far, a), u) < 0.0 { v::mul(u, -1.0) } else { u });
    }
    None
}

/// One edge of a corner in its order.
#[derive(Clone, Debug, PartialEq)]
pub struct CornerEdge {
    pub ei: usize,
    pub u: V3,
    pub len: f64,
}
/// `cornerShape`'s answer: the shape, or why the point cannot be cut (`count`, `curved`, `concave`).
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Error(&'static str),
    Ok { p: V3, edges: Vec<CornerEdge> },
}

/// `cornerShape(body, v)`: whether the point can be cut, and its shape.
pub fn corner_shape(body: &CornerBody, c: &CornerPoint) -> Shape {
    let curved = c.ends.iter().any(|x| x.e.ty != "line");
    if c.ends.len() != 3 {
        return Shape::Error(if curved { "curved" } else { "count" });
    }
    if curved {
        return Shape::Error("curved");
    }
    let names = names_of(c);
    if names.len() != 3 {
        return Shape::Error("count");
    }
    let faces: Vec<Option<&FaceRec>> = names.iter().map(|n| body.faces.iter().find(|f| f.name.as_deref() == Some(n.as_str()))).collect();
    if faces.iter().any(|f| f.is_none_or(|f| f.ty != "plane")) {
        return Shape::Error("curved");
    }
    let mut ends: Vec<&End> = c.ends.iter().collect();
    ends.sort_by(|a, b| {
        let (ka, kb) = (a.e.faces.join("|"), b.e.faces.join("|"));
        // JS: (a < b ? -1 : 1), a comparator that never answers 0
        if ka.encode_utf16().lt(kb.encode_utf16()) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }
    });
    let list: Vec<(&End, V3, f64)> = ends
        .iter()
        .map(|x| {
            let d = v::sub(x.other, c.p);
            let len = v::len(d);
            (*x, v::mul(d, 1.0 / len), len)
        })
        .collect();
    for (x, u, len) in &list {
        let Some(oi) = names.iter().position(|n| !x.e.faces.contains(n)) else { return Shape::Error("concave") };
        let Some(opp) = faces[oi].and_then(|f| f.n) else { return Shape::Error("concave") };
        if !(v::dot(*u, opp) < -1e-9) {
            return Shape::Error("concave");
        }
        if let Some((mesh, tri_face)) = body.mesh {
            let find = |n: &String| body.faces.iter().position(|f| f.name.as_deref() == Some(n.as_str()));
            let (Some(fa), Some(fb)) = (find(&x.e.faces[0]), find(&x.e.faces[1])) else { return Shape::Error("concave") };
            let Some(na) = body.faces[fa].n else { return Shape::Error("curved") };
            let Some(ua) = into(mesh, tri_face, fa, na, c.p, *u, *len) else { return Shape::Error("curved") };
            let Some(nb) = body.faces[fb].n else { return Shape::Error("concave") };
            if !(v::dot(ua, nb) < 0.0) {
                return Shape::Error("concave");
            }
        }
    }
    Shape::Ok { p: c.p, edges: list.iter().map(|(x, u, len)| CornerEdge { ei: x.ei, u: *u, len: *len }).collect() }
}

/// `cornerDistances(f)`: the distances of a Corner chamfer, one per edge in order.
pub fn corner_distances(f: &Value) -> [f64; 3] {
    let d = |k: &str| jv::as_num(f.get(k)).unwrap_or(f64::NAN);
    if jv::truthy(f.get("three")) { [d("d"), d("d2"), d("d3")] } else { [d("d"), d("d"), d("d")] }
}

/// `cornerTool(c, dist)`: the three points back along the edges and the four points of the tool (their convex hull).
pub fn corner_tool(p: V3, edges: &[CornerEdge], dist: &[f64; 3]) -> ([V3; 3], Vec<V3>) {
    let q: Vec<V3> = edges.iter().enumerate().map(|(i, x)| v::add(p, v::mul(x.u, dist[i]))).collect();
    let mid = v::mul(v::add(v::add(q[0], q[1]), q[2]), 1.0 / 3.0);
    let eps = 0.01 * js::min_of(dist.iter().copied());
    let apex = edges.iter().fold(p, |a, x| v::sub(a, v::mul(x.u, eps)));
    let mut pts = vec![apex];
    pts.extend(q.iter().map(|&a| v::add(a, v::mul(v::sub(a, mid), 0.01))));
    ([q[0], q[1], q[2]], pts)
}

// ---------------------------------------------------------------- hole-far.js

/// `FAR_KINDS`.
pub const FAR_KINDS: [&str; 3] = ["none", "cbore", "csink"];
/// `farApplies(f)`.
pub fn far_applies(f: &Value) -> bool {
    (jv::is_str(f.get("far"), "cbore") || jv::is_str(f.get("far"), "csink")) && !jv::is_str(f.get("kind"), "tapped")
}
/// `usesFarSide(part)`.
pub fn uses_far_side(part: &Value) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| jv::is_str(f.get("type"), "hole") && (jv::is_str(f.get("far"), "cbore") || jv::is_str(f.get("far"), "csink")))
}
/// `sinkDepth(D, d, angle)`: how deep a countersink of diameter D with the angle goes into a hole of diameter d.
pub fn sink_depth(big: f64, d: f64, angle: f64) -> f64 {
    (big - d) / 2.0 / js::tan(angle * std::f64::consts::PI / 360.0)
}

/// `readFar(f, g, need)`: written only when a far side is set; Err = the message key `need` was given.
pub fn read_far(f: &Value, g: &mut Value) -> Result<(), &'static str> {
    const KEY: &str = "model.file.bad.the_far_side";
    let opt = |k: &str| !jv::nullish(f.get(k));
    let len =
        |k: &str| matches!(f.get(k), Some(Value::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && (1e-6..=1e6).contains(&x)));
    if opt("far") && !f.get("far").and_then(Value::as_str).is_some_and(|s| FAR_KINDS.contains(&s)) {
        return Err(KEY);
    }
    let angle_ok = !opt("farAngle") || jv::as_num(f.get("farAngle")).is_some_and(|a| a == 90.0 || a == 82.0);
    if !((!opt("farD") || len("farD")) && (!opt("farDepth") || len("farDepth")) && angle_ok) {
        return Err(KEY);
    }
    let n = |k: &str, d: f64| jv::num(jv::as_num(f.get(k)).filter(|_| opt(k)).unwrap_or(d));
    if jv::is_str(f.get("far"), "cbore") {
        jv::set(g, "far", "cbore".into());
        jv::set(g, "farD", n("farD", 11.0));
        jv::set(g, "farDepth", n("farDepth", 4.0));
    } else if jv::is_str(f.get("far"), "csink") {
        jv::set(g, "far", "csink".into());
        jv::set(g, "farD", n("farD", 12.0));
        jv::set(g, "farAngle", n("farAngle", 90.0));
    }
    Ok(())
}

/// `setFar(f, kind)`: the panel's Far side choice: sizes start from the near side's where they fit the hole.
pub fn set_far(f: &mut Value, kind: &str) {
    let num = |f: &Value, k: &str| jv::as_num(f.get(k));
    let d = num(f, "d").unwrap_or(f64::NAN);
    let wide = |vals: [Option<f64>; 2]| vals.into_iter().flatten().find(|&x| x > d).unwrap_or_else(|| js::fixed_num(d * 2.0, 3));
    if kind == "cbore" {
        let w = wide([num(f, "farD"), num(f, "cboreD")]);
        jv::set(f, "farD", jv::num(w));
        if jv::nullish(f.get("farDepth")) {
            let cd = num(f, "cboreDepth");
            let val = match cd {
                Some(x) if x > 0.0 => x,
                _ => js::fixed_num(d, 3),
            };
            jv::set(f, "farDepth", jv::num(val));
        }
        jv::del(f, "farAngle");
    } else if kind == "csink" {
        let w = wide([num(f, "farD"), num(f, "csinkD")]);
        jv::set(f, "farD", jv::num(w));
        if jv::nullish(f.get("farAngle")) {
            let a = num(f, "csinkAngle").unwrap_or(90.0);
            jv::set(f, "farAngle", jv::num(a));
        }
        jv::del(f, "farDepth");
    } else {
        for k in ["far", "farD", "farDepth", "farAngle"] {
            jv::del(f, k);
        }
        return;
    }
    jv::set(f, "far", kind.into());
}

const RING: usize = 128;

/// A mesh as manifold gives it: interleaved vertex properties and triangle corners.
pub struct RayMesh<'a> {
    pub vert_properties: &'a [f32],
    pub num_prop: usize,
    pub tri_verts: &'a [u32],
}

/// `rayHits(mesh, o, ex, ey, din, R)`: the triangles in the view; ask with [`RayTris::at`] for the crossings of one line.
pub struct RayTris {
    uvw: Vec<f64>,
    tris: Vec<[usize; 4]>,
    area: Vec<f64>,
}
/// `rayHits`.
pub fn ray_hits(mesh: &RayMesh, o: V3, ex: V3, ey: V3, din: V3, r: f64) -> RayTris {
    let np = mesh.num_prop;
    let nv = mesh.vert_properties.len().checked_div(np).unwrap_or(0);
    let mut uvw = vec![0.0; nv * 3];
    for i in 0..nv {
        let x = f64::from(mesh.vert_properties[i * np]) - o[0];
        let y = f64::from(mesh.vert_properties[i * np + 1]) - o[1];
        let z = f64::from(mesh.vert_properties[i * np + 2]) - o[2];
        uvw[i * 3] = x * ex[0] + y * ex[1] + z * ex[2];
        uvw[i * 3 + 1] = x * ey[0] + y * ey[1] + z * ey[2];
        uvw[i * 3 + 2] = x * din[0] + y * din[1] + z * din[2];
    }
    let mut tris = Vec::new();
    let mut area = Vec::new();
    for c in mesh.tri_verts.chunks_exact(3) {
        let (a, b, cc) = (c[0] as usize * 3, c[1] as usize * 3, c[2] as usize * 3);
        let (u0, u1, u2) = (uvw[a], uvw[b], uvw[cc]);
        if js::min(js::min(u0, u1), u2) > r || js::max(js::max(u0, u1), u2) < -r {
            continue;
        }
        let (v0, v1, v2) = (uvw[a + 1], uvw[b + 1], uvw[cc + 1]);
        if js::min(js::min(v0, v1), v2) > r || js::max(js::max(v0, v1), v2) < -r {
            continue;
        }
        let ar = (uvw[b] - uvw[a]) * (uvw[cc + 1] - uvw[a + 1]) - (uvw[cc] - uvw[a]) * (uvw[b + 1] - uvw[a + 1]);
        if ar.abs() > 1e-12 {
            tris.push([a, b, cc, 0]);
            area.push(ar);
        }
    }
    RayTris { uvw, tris, area }
}
impl RayTris {
    /// The crossings of the line through (u, v): `(distance along din, whether the line leaves the material there)`.
    pub fn at(&self, u: f64, vv: f64) -> Vec<(f64, bool)> {
        let w = &self.uvw;
        let eps = -1e-7;
        let mut out = Vec::new();
        for (t, &ar) in self.tris.iter().zip(&self.area) {
            let [a, b, c, _] = *t;
            let wa = ((w[b] - u) * (w[c + 1] - vv) - (w[c] - u) * (w[b + 1] - vv)) / ar;
            let wb = ((w[c] - u) * (w[a + 1] - vv) - (w[a] - u) * (w[c + 1] - vv)) / ar;
            let wc = 1.0 - wa - wb;
            if wa < eps || wb < eps || wc < eps {
                continue;
            }
            out.push((wa * w[a + 2] + wb * w[b + 2] + wc * w[c + 2], ar > 0.0));
        }
        out
    }
}

/// `farExit`'s answer, all measured along din from the origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub axis: Option<f64>,
    pub reference: f64,
    pub hi: f64,
    pub entry: f64,
}

/// `farExit(mesh, o, ex, ey, din, radii, box)`: where the line through `o` along `din` leaves the mesh, looked at over the far
/// feature's whole circle. None when nothing is left to leave.
pub fn far_exit(mesh: &RayMesh, o: V3, ex: V3, ey: V3, din: V3, radii: &[f64], boxd: Option<f64>) -> Option<Exit> {
    let hits = ray_hits(mesh, o, ex, ey, din, js::max_of(radii.iter().copied()));
    let snap = |w: f64| match boxd {
        Some(b) if (w - b).abs() <= 4e-7 * js::max(js::max(1.0, b.abs()), js::hypot(&o)) => b,
        _ => w,
    };
    let on_axis = hits.at(0.0, 0.0);
    let exits: Vec<f64> = on_axis.iter().filter(|(w, out)| *out && *w > 1e-6).map(|x| x.0).collect();
    let axis = if exits.is_empty() { None } else { Some(js::max_of(exits.iter().copied())) };
    let mut rf = axis.unwrap_or(f64::INFINITY);
    let mut hi = axis.unwrap_or(f64::NEG_INFINITY);
    for &r in radii {
        for k in 0..RING {
            let a = 2.0 * std::f64::consts::PI * k as f64 / RING as f64;
            let list: Vec<f64> =
                hits.at(r * js::cos(a), r * js::sin(a)).into_iter().filter(|(w, out)| *out && *w > 1e-6).map(|x| x.0).collect();
            if list.is_empty() {
                continue;
            }
            let w = match axis {
                None => js::max_of(list.iter().copied()),
                Some(ax) => list.iter().copied().reduce(|p, q| if (q - ax).abs() < (p - ax).abs() { q } else { p }).unwrap_or(f64::NAN),
            };
            rf = js::min(rf, w);
            hi = js::max(hi, w);
        }
    }
    if !rf.is_finite() {
        return None;
    }
    let entries: Vec<f64> = on_axis.iter().filter(|(w, out)| !*out && *w < rf - 1e-6).map(|x| x.0).collect();
    let entry = if entries.is_empty() { 0.0 } else { js::max(0.0, js::max_of(entries.iter().copied())) };
    Some(Exit { axis: axis.map(snap), reference: snap(rf), hi: snap(hi), entry })
}
