//! kernel-smlib/index.js — cc-kernel-smlib (0.12 KRN.1 phase 4): the `smlib` engine of the kernel contract. The engine wraps
//! NVIDIA SMLib built to WebAssembly (`tools/kernel-smlib/build.sh`); this file holds what stands alone in it: the constants,
//! the capability table (`capsOf`), the kernel's error ([`KernelError`], in `smlib_topo`), and the pure helpers at the foot of
//! the module — `tidy`, `seated`, `nurbsAt`, `along3`, `exactCircle`, `meshCheck` and `tangentChain`.
//!
//! NOT ported: `createSmlibEngine` itself (the 2,300-line closure over the WebAssembly module `M`: `ready`, `primitive`,
//! `sheet`, `boolean`, `tessellate`, `measure`, `faces`, `edges`, `exportSolid`, `importSolid`, `feature`, `transform`, `heal`,
//! `dispose`, the crash/`spare` takeover and the measure consensus). Every one of its calls goes into the SMLib kernel
//! (`bind_*.cpp` compiled to wasm), which is not in this tree, so there is nothing for a Rust engine to call.
//! `smlib_profile_solid`, `smlib_blend` and `smlib_offset` state the calls they make of that engine as traits instead.

pub use crate::smlib_topo::KernelError;
use crate::smlib_topo::*;
use serde_json::{Value, json};
use std::collections::HashMap;

/// `CONTRACT`: the kernel contract the engine speaks.
pub const CONTRACT: u32 = 1;
pub const VERSION: &str = "0.12.0";
/// Relative accuracy asked of the kernel's integrals (volume, area, centroid).
pub const MEASURE_ACCURACY: f64 = 1e-9;
/// Default angle a curve or surface may turn within one tessellation step (radians): 15 degrees.
pub const TESS_ANGLE: f64 = std::f64::consts::PI / 12.0;
/// How near two integrals of one solid must come before the number is called verified (relative).
pub const MEASURE_AGREE: f64 = 5e-7;
/// Measure consensus: how close orientations must be to count as the same number, and how many must be.
pub const CONSENSUS_AGREE: f64 = 1e-8;
pub const CONSENSUS: usize = 4;
/// Tolerance x area over volume above which a measure is also held against one with closer-fitted trim curves.
pub const THIN_FIT: f64 = 1e-4;
/// The time one arrangement of sheets (`bind_arrange.cpp`) may take before it is given up and the next way is tried, ms.
pub const ARRANGE_BUDGET_MS: u32 = 20000;

pub const FEATURES: [&str; 20] = [
    "fillet",
    "chamfer",
    "shell",
    "offset",
    "thicken",
    "extrude",
    "revolve",
    "sweep",
    "loft",
    "draft",
    "surfaceSolid",
    "screw",
    "sweepSolid",
    "deleteFaces",
    "moveFaces",
    "offsetFaces",
    "sew",
    "scale",
    "hull",
    "minkowski",
];
pub const PRIMS: [&str; 5] = ["box", "cylinder", "cone", "sphere", "torus"];
/// `OPS`: the Boolean operations by name, as the kernel numbers them.
pub fn op_number(name: &str) -> Option<u8> {
    match name {
        "union" => Some(0),
        "subtract" => Some(1),
        "intersect" => Some(2),
        _ => None,
    }
}

/// `isNum(x)`: a finite number.
pub fn is_num(v: &Value) -> bool {
    v.as_f64().is_some_and(f64::is_finite)
}
/// `isVec(p)`: an array of three finite numbers.
pub fn is_vec(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(is_num))
}

/// `capsOf(loaded, hasNurbs, hasHeal)`: the engine's capability table.
pub fn caps_of(loaded: bool, has_nurbs: bool, has_heal: bool) -> Value {
    let primitives: serde_json::Map<String, Value> = PRIMS.iter().map(|k| (k.to_string(), json!("exact"))).collect();
    json!({
        "loaded": loaded, "async": false,
        "primitives": primitives,
        "surfaces": { "plane": "exact", "cylinder": "exact", "cone": "exact", "sphere": "exact", "torus": "exact", "nurbs": "approximate" },
        "boolean": "exact",
        "measure": if has_nurbs { "exact" } else { "approximate" },
        "tessellate": "approximate", "faces": "exact", "edges": "exact",
        "stepWrite": "none", "stepRead": "none", "transform": "exact",
        "heal": if has_heal { "exact" } else { "none" },
        "features": FEATURES.to_vec(),
        "exports": if has_nurbs { json!(["krn.smlib", "krn.nurbs", "mesh"]) } else { json!(["krn.smlib", "mesh"]) },
        "imports": if has_nurbs { json!(["krn.smlib", "krn.nurbs", "krn.topo"]) } else { json!(["krn.smlib", "krn.topo"]) },
    })
}

/// `tidy(v)`: every number of a JSON value under 1e-12 in size made 0.
pub fn tidy(v: &Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(x) if x.abs() < 1e-12 => json!(0),
            _ => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(tidy).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), tidy(x))).collect()),
        _ => v.clone(),
    }
}

// ------------------------------------------------------------------------------------------------ helpers

pub fn sub3(a: V3, b: V3) -> V3 {
    sub(a, b)
}
pub fn dot3(a: V3, b: V3) -> f64 {
    dot(a, b)
}
pub fn cross3(a: V3, b: V3) -> V3 {
    cross(a, b)
}
pub fn len3(a: V3) -> f64 {
    len(a)
}
/// `unit3`: a zero vector is divided by 1.
pub fn unit3(a: V3) -> V3 {
    let l = len3(a);
    let l = if l != 0.0 { l } else { 1.0 };
    [a[0] / l, a[1] / l, a[2] / l]
}
/// `along3(a, d, t)`: `a + d t`.
pub fn along3(a: V3, d: V3, t: f64) -> V3 {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
}

/// Each corner put exactly on the surfaces of its own offset faces (the kernel leaves it up to 2e-7 mm off where a round face
/// runs tangent into a flat one, more than its own import takes), and the lines and curve ends made to meet the corner. A
/// corner that would move more than 1e-4 mm is left alone. Returns the new vertices and edges.
pub fn seated(vertices: &[V3], edges: &[Edge], faces: &[Face]) -> (Vec<V3>, Vec<Edge>) {
    let mut on: Vec<Vec<usize>> = vertices.iter().map(|_| Vec::new()).collect();
    for (fi, f) in faces.iter().enumerate() {
        for lp in &f.loops {
            for ce in lp {
                if let Some(e) = edges.get((ce.unsigned_abs() as usize).wrapping_sub(1)) {
                    for v in e.v {
                        if let Some(slot) = on.get_mut(v) {
                            if !slot.contains(&fi) {
                                slot.push(fi);
                            }
                        }
                    }
                }
            }
        }
    }
    let onto = |p: V3, s: &Surf| -> V3 {
        match s.kind {
            SKind::Plane => {
                let n = unit3(s.n.unwrap_or([f64::NAN; 3]));
                along3(p, n, dot3(sub3(s.o, p), n))
            }
            SKind::Sphere => along3(s.o, unit3(sub3(p, s.o)), s.r),
            SKind::Cylinder => {
                let z = unit3(s.z);
                let a = along3(s.o, z, dot3(sub3(p, s.o), z));
                along3(a, unit3(sub3(p, a)), s.r)
            }
            _ => p,
        }
    };
    let moved: Vec<V3> = vertices
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut q = *p;
            // planes last: they land exactly
            let mut list: Vec<&Surf> = on[i].iter().map(|k| &faces[*k].s).collect();
            list.sort_by_key(|s| s.kind == SKind::Plane);
            for _ in 0..8 {
                for s in &list {
                    q = onto(q, s);
                }
            }
            if len3(sub3(q, *p)) <= 1e-4 { q } else { *p }
        })
        .collect();
    let new_edges = edges
        .iter()
        .map(|e| {
            if on.get(e.v[0]).is_none_or(|s| s.is_empty()) {
                return e.clone();
            }
            let a = moved[e.v[0]];
            let b = moved.get(e.v[1]).copied().unwrap_or([f64::NAN; 3]);
            if e.c.kind == CKind::Line {
                let l = len3(sub3(b, a));
                return if l > 0.0 {
                    let mut ne = e.clone();
                    ne.c.p = a;
                    ne.c.d = unit3(sub3(b, a));
                    ne.t = [0.0, l];
                    ne
                } else {
                    e.clone()
                };
            }
            if e.c.kind != CKind::Nurbs || e.c.w.is_some() {
                return e.clone();
            }
            let mut ne = e.clone();
            let n = ne.c.cps.len();
            if n >= 3 {
                for k in 0..3 {
                    ne.c.cps[k] = a[k];
                    ne.c.cps[n - 3 + k] = b[k];
                }
            }
            ne
        })
        .collect();
    (moved, new_edges)
}

/// A point of a `nurbs` curve record (flat cps, optional weights) at parameter `u` (de Boor).
pub fn nurbs_at(c: &Curve, u: f64) -> V3 {
    let p = c.degree;
    let kn = &c.knots;
    let n = c.cps.len() / 3;
    let kv = |i: usize| kn.get(i).copied().unwrap_or(f64::NAN);
    let mut k = p;
    while k + 1 < n && u >= kv(k + 1) {
        k += 1;
    }
    let mut d: Vec<[f64; 4]> = Vec::new();
    for j in 0..=p {
        let i = k + j;
        let i = i.wrapping_sub(p);
        let w = match &c.w {
            Some(w) => w.get(i).copied().unwrap_or(f64::NAN),
            None => 1.0,
        };
        let cp = |o: usize| c.cps.get(3 * i + o).copied().unwrap_or(f64::NAN);
        d.push([cp(0) * w, cp(1) * w, cp(2) * w, w]);
    }
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = (k + j).wrapping_sub(p);
            let den = kv((i + p + 1).wrapping_sub(r)) - kv(i);
            let a = if den != 0.0 { (u - kv(i)) / den } else { 0.0 };
            let prev = d[j - 1];
            for q in 0..4 {
                d[j][q] = (1.0 - a) * prev[q] + a * d[j][q];
            }
        }
    }
    let l = d[p];
    [l[0] / l[3], l[1] / l[3], l[2] / l[3]]
}

/// The kernel writes the round edges of an offset as fitted splines. Such an edge that is really a circle (or an arc) is given
/// back as one: found from the samples, then taken from the exact faces beside it (a plane's normal and height, a cylinder's
/// axis and radius), so it carries no fitting error. The edge with a circle record, or `None` when it is not a circle.
pub fn exact_circle(edge: &Edge, faces: &[Face]) -> Option<Edge> {
    let [t0, t1] = edge.t;
    let nn = 48usize;
    let pts: Vec<V3> = (0..=nn).map(|i| nurbs_at(&edge.c, t0 + ((t1 - t0) * i as f64) / nn as f64)).collect();
    let a = pts[0];
    let b = pts[nn / 3];
    let cc = pts[(2 * nn) / 3];
    let ab = sub3(b, a);
    let ac = sub3(cc, a);
    let n0 = cross3(ab, ac);
    let nnn = dot3(n0, n0);
    if !(nnn > 1e-18 * dot3(ab, ab) * dot3(ac, ac)) {
        return None;
    }
    let u = cross3(n0, ab);
    let v = cross3(ac, n0);
    let mut c = along3(along3(a, u, dot3(ac, ac) / (2.0 * nnn)), v, dot3(ab, ab) / (2.0 * nnn));
    let mut n = unit3(n0);
    let mut r = len3(sub3(a, c));
    let beside: Vec<&Surf> = edge.faces.iter().filter_map(|i| faces.get(*i).map(|f| &f.s)).collect();
    let parallel = |a: V3, b: V3| len3(cross3(unit3(a), unit3(b))) < 1e-5;
    for s in &beside {
        if s.kind == SKind::Plane {
            let sn = s.n.unwrap_or([f64::NAN; 3]);
            if parallel(sn, n) {
                let m = unit3(sn);
                let k = if dot3(m, n) < 0.0 { -1.0 } else { 1.0 };
                n = [m[0] * k, m[1] * k, m[2] * k];
                c = along3(c, m, dot3(sub3(s.o, c), m));
            }
        }
    }
    for s in &beside {
        if s.kind == SKind::Cylinder && parallel(s.z, n) {
            let z = unit3(s.z);
            let on = along3(s.o, z, dot3(sub3(c, s.o), z));
            if len3(sub3(on, c)) < 1e-4 && (s.r - r).abs() < 1e-4 {
                c = on;
                r = s.r;
            }
        }
    }
    for p in &pts {
        let d = sub3(*p, c);
        if dot3(d, n).abs() > 1e-4 || (len3(d) - r).abs() > 1e-4 {
            return None;
        }
    }
    let ac0 = sub3(a, c);
    let k = dot3(ac0, n);
    let x = unit3(sub3(ac0, [n[0] * k, n[1] * k, n[2] * k]));
    let y = cross3(n, x);
    let (mut turn, mut prev) = (0.0, 0.0);
    for p in &pts[1..] {
        let d = sub3(*p, c);
        let ang = libm::atan2(dot3(d, y), dot3(d, x));
        let mut step = ang - prev;
        while step <= -std::f64::consts::PI {
            step += 2.0 * std::f64::consts::PI;
        }
        while step > std::f64::consts::PI {
            step -= 2.0 * std::f64::consts::PI;
        }
        turn += step;
        prev = ang;
    }
    if !(turn > 0.0) {
        return None;
    }
    let full = edge.v[0] == edge.v[1];
    let mut out = edge.clone();
    out.c = Curve::circle(c, x, y, r, r);
    out.t = [0.0, if full { 2.0 * std::f64::consts::PI } else { turn }];
    Some(out)
}

/// What `meshCheck` finds in a triangle mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshCheck {
    pub closed: bool,
    pub volume: f64,
    pub open_edges: usize,
    pub flipped_edges: usize,
}

/// Is the mesh a closed, consistently wound surface, and what volume does it hold? Every edge must be used by exactly two
/// triangles, once each way. `open_edges`: edges not used twice; `flipped_edges`: edges used twice the same way (a triangle
/// wound against its neighbour); `volume`: the signed volume (positive when the triangles face outward).
pub fn mesh_check(positions: &[f64], indices: &[usize]) -> MeshCheck {
    let n = positions.len() / 3;
    let g = |i: usize| positions.get(i).copied().unwrap_or(f64::NAN);
    let mut used: HashMap<usize, usize> = HashMap::new();
    let mut volume = 0.0;
    let mut t = 0;
    while t + 2 < indices.len() {
        let (a, b, c) = (indices[t], indices[t + 1], indices[t + 2]);
        volume += (g(a * 3) * (g(b * 3 + 1) * g(c * 3 + 2) - g(b * 3 + 2) * g(c * 3 + 1))
            - g(a * 3 + 1) * (g(b * 3) * g(c * 3 + 2) - g(b * 3 + 2) * g(c * 3))
            + g(a * 3 + 2) * (g(b * 3) * g(c * 3 + 1) - g(b * 3 + 1) * g(c * 3)))
            / 6.0;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *used.entry(u * n + v).or_insert(0) += 1;
        }
        t += 3;
    }
    let (mut open, mut flipped) = (0, 0);
    for (&k, &cnt) in &used {
        let (u, v) = (k / n.max(1), k % n.max(1));
        let back = used.get(&(v * n + u)).copied().unwrap_or(0);
        // an edge used both ways is counted once, from its lower corner
        if back > 0 && u > v {
            continue;
        }
        if cnt + back != 2 {
            open += 1;
        } else if cnt != 1 {
            flipped += 1;
        }
    }
    MeshCheck { closed: open == 0 && flipped == 0 && !indices.is_empty(), volume, open_edges: open, flipped_edges: flipped }
}

/// The edges that continue the picked ones tangentially (lines, circles and ellipses only; a spline edge ends a chain), in
/// the order they were reached. `rows` are the indices of the real edges (the `index` of each row `edges()` lists).
pub fn tangent_chain(topo: &Topo, rows: &[usize], picked: &[usize]) -> Vec<usize> {
    let tangent_at = |e: &Edge, at_start: bool| -> Option<V3> {
        let c = &e.c;
        match c.kind {
            CKind::Line => Some(c.d),
            CKind::Circle | CKind::Ellipse => {
                let t = if at_start { e.t[0] } else { e.t[1] };
                let s = -c.a * sin(t);
                let q = c.b * cos(t);
                let v = [0, 1, 2].map(|k| s * c.x[k] + q * c.y[k]);
                let l = crate::js::hypot3(v[0], v[1], v[2]);
                if l > 0.0 { Some(v.map(|x| x / l)) } else { None }
            }
            _ => None,
        }
    };
    let mut at_vertex: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, e) in topo.edges.iter().enumerate() {
        if !rows.contains(&i) {
            continue;
        }
        let mut seen: Vec<usize> = Vec::new();
        for v in e.v {
            if !seen.contains(&v) {
                seen.push(v);
                at_vertex.entry(v).or_default().push(i);
            }
        }
    }
    let mut out: Vec<usize> = Vec::new();
    for p in picked {
        if !out.contains(p) {
            out.push(*p);
        }
    }
    let mut todo: Vec<usize> = picked.to_vec();
    while let Some(i) = todo.pop() {
        let Some(e) = topo.edges.get(i) else { continue };
        // a closed edge is its own chain
        if e.v[0] == e.v[1] {
            continue;
        }
        for end in 0..2 {
            let Some(d) = tangent_at(e, end == 0) else { continue };
            for &j in at_vertex.get(&e.v[end]).map(|v| v.as_slice()).unwrap_or(&[]) {
                if out.contains(&j) {
                    continue;
                }
                let Some(o) = topo.edges.get(j) else { continue };
                if o.v[0] == o.v[1] {
                    continue;
                }
                let Some(od) = tangent_at(o, o.v[0] == e.v[end]) else { continue };
                if ((d[0] * od[0] + d[1] * od[1] + d[2] * od[2]).abs() - 1.0).abs() < 1e-10 {
                    out.push(j);
                    todo.push(j);
                }
            }
        }
    }
    out
}
