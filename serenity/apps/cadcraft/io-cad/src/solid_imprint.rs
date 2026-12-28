//! solid-imprint.js (CadCraft 0.17.0): IMPRINT and XEDGES on the drawing's own solids (MW.1361), no screen. The commands
//! (solid-cmd.js) ask for a curve and a solid; this is the model side.
//!
//! - [`curve_paths`]: a 2D object (drawing units, `k` = metres per unit) -> paths in space, or None when it is not a curve.
//! - [`imprint_paths`]: splits a solid's flat faces along paths; an error leaves the model as it was.
//! - [`imprint_solid`]: the same along the curves where another solid meets this one.
//! - [`solid_edges`]: a solid's edges (all, or those of picked faces / edges) as chains in metres.
//! - [`edge_entities`]: shapes -> CadCraft objects, placed in the world.
//!
//! How a face is split: the path is cut to the faces of the plane it lies on, its pieces are drawn as edges (`add_edge`) and
//! the plane's faces are worked out again from its edges (`reface`). The result is kept only when every edge of the solid
//! still has a face on each side, so a curve that ends inside a face is refused.
//!
//! Not kept from the JS: `def.rev` (a cache counter the Rust kernel has no use for).
#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::collections::{HashMap, HashSet};

use cc_cad::entity::{Entity, Geo, Obj, num};
use cc_cad::js;
use cc_cad_geom::geom::{bulge_arc, ellipse_points};
use cc_cad_geom::jsmath::{JsMath, hypot3};
use cc_cad_geom::spline;
use cc_geom::P2;
use cc_m3d::def::{Def, EdgeKey, e_remove, edge_faces, ef_get, face_normal, face_plane, face_tris, key};
use cc_m3d::edges::{EdgeOpts, add_edge, reface, remove_loose_verts};
use cc_m3d::model::{Model, SnapRef};
use cc_m3d::omap::{IdSet, kb};
use cc_m3d::ops::tag_curve;
use cc_m3d::vec::{EPS, M4, P3, Plane, add, apply, cross, dist, dot, frame, invert, len, mmul, mul, norm, same_plane, sub, to2};
use serde_json::{Value, json};

const TAU: f64 = core::f64::consts::PI * 2.0;
const PER_TURN: f64 = 48.0;
/// Points on a straight run are exact splits of it (float noise only).
const STRAIGHT: f64 = 5e-9;
/// How far a corner may sit off its curve (a boolean rounds to 1 um).
const FIT: f64 = 1.5e-6;

fn deg31() -> f64 {
    (31.0 * core::f64::consts::PI) / 180.0
}
fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn at3(p: &[P3], i: usize) -> P3 {
    p.get(i).copied().unwrap_or([f64::NAN; 3])
}
fn at2(p: &[[f64; 2]], i: usize) -> [f64; 2] {
    p.get(i).copied().unwrap_or([f64::NAN; 2])
}
fn k_of(v: f64) -> u64 {
    kb(v)
}

// ---------------------------------------------------------------------------
// 2D object -> paths in space

/// A path in space: points in metres, closed or not, and what curve it is (`circle`, `arc`, `curve`) or none.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub pts: Vec<P3>,
    pub closed: bool,
    pub kind: Option<String>,
}

fn unit3(v: P3) -> Option<P3> {
    let l = hypot3(v[0], v[1], v[2]);
    if l > 0.0 { Some([v[0] / l, v[1] / l, v[2] / l]) } else { None }
}
fn cross3(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// ocs.js `ocsAxes(n)`: the OCS axes of an extrusion direction (Arbitrary Axis Algorithm), or None for a missing / zero one.
/// (Only what this module needs of ocs.js.)
pub fn ocs_axes(n: P3) -> Option<(P3, P3, P3)> {
    if !n.iter().all(|v| v.is_finite()) {
        return None;
    }
    let z = unit3(n)?;
    let x =
        unit3(if z[0].abs() < 1.0 / 64.0 && z[1].abs() < 1.0 / 64.0 { cross3([0.0, 1.0, 0.0], z) } else { cross3([0.0, 0.0, 1.0], z) })?;
    Some((x, cross3(z, x), z))
}

/// `placer(e)`: points of a 2D object's plane -> world (drawing units): its elevation, and its own axes when it lies on a tilted plane.
fn placer(e: &Obj) -> impl Fn(f64, f64) -> P3 {
    let z = e.get("z").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0);
    let axes = e.get("ext").and_then(Value::as_array).and_then(|a| {
        let g = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
        ocs_axes([g(0), g(1), g(2)])
    });
    move |x, y| match axes {
        None => [x, y, z],
        Some((ax, ay, az)) => [x * ax[0] + y * ay[0] + z * az[0], x * ax[1] + y * ay[1] + z * az[1], x * ax[2] + y * ay[2] + z * az[2]],
    }
}

fn arc_points(cx: f64, cy: f64, r: f64, a0: f64, sweep: f64) -> Vec<[f64; 2]> {
    let n = js::max(2.0, (sweep.abs() / (TAU / PER_TURN) - 1e-9).ceil());
    let n = if n.is_finite() && n < 1e7 { n as usize } else { 2 };
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = a0 + (sweep * i as f64) / n as f64;
        out.push([cx + r * a.jcos(), cy + r * a.jsin()]);
    }
    out
}

fn nv(e: &Obj, k: &str) -> f64 {
    match e.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => match s.as_str() {
            "$NaN" => f64::NAN,
            "$Inf" => f64::INFINITY,
            "$-Inf" => f64::NEG_INFINITY,
            _ => js::str_to_number(s),
        },
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}
fn pt_xy(v: &Value) -> (f64, f64, f64) {
    let g = |k: &str| match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    (
        g("x"),
        g("y"),
        match v.get("b") {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            _ => 0.0,
        },
    )
}

/// `curvePaths(e, k)`: a 2D object -> paths in space (metres), or None when it is not a curve.
pub fn curve_paths(e: &Obj, k: f64) -> Option<Vec<Path>> {
    let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
    if ty == "line" {
        let z = |key: &str| {
            let v = nv(e, key);
            if truthy(v) { v } else { 0.0 }
        };
        return Some(vec![Path {
            pts: vec![[nv(e, "x1") * k, nv(e, "y1") * k, z("z1") * k], [nv(e, "x2") * k, nv(e, "y2") * k, z("z2") * k]],
            closed: false,
            kind: None,
        }]);
    }
    let at = placer(e);
    let path = |list: &[[f64; 2]], closed: bool, kind: Option<&str>| Path {
        pts: list
            .iter()
            .map(|q| {
                let w = at(q[0], q[1]);
                [w[0] * k, w[1] * k, w[2] * k]
            })
            .collect(),
        closed,
        kind: kind.map(str::to_string),
    };
    match ty {
        "circle" => {
            let mut p = arc_points(nv(e, "cx"), nv(e, "cy"), nv(e, "r"), 0.0, TAU);
            p.pop();
            Some(vec![path(&p, true, Some("circle"))])
        }
        "arc" => {
            let mut sw = nv(e, "a1") - nv(e, "a0");
            let mut guard = 0;
            while sw <= 1e-12 && guard < 1000 {
                sw += TAU;
                guard += 1;
            }
            Some(vec![path(&arc_points(nv(e, "cx"), nv(e, "cy"), nv(e, "r"), nv(e, "a0"), sw), false, Some("arc"))])
        }
        "ellipse" => {
            let (t0, t1) = (nv(e, "t0"), nv(e, "t1"));
            let full = t1 - t0 >= TAU - 1e-9 || (!truthy(t0) && !truthy(t1));
            let mut o = e.clone();
            if full {
                o.insert("t0".into(), json!(0));
                o.insert("t1".into(), num(TAU));
            }
            let ent = Entity::from_value(&Value::Object(o));
            if !matches!(ent.geo, Geo::Ellipse(_)) {
                return None;
            }
            let mut p: Vec<[f64; 2]> = ellipse_points(&ent, 96.0).iter().map(|q| [q.x, q.y]).collect();
            if full {
                p.pop();
            }
            Some(vec![path(&p, full, Some("curve"))])
        }
        "spline" => {
            let ctrl: Vec<(f64, f64)> = e
                .get("ctrl")?
                .as_array()?
                .iter()
                .map(|q| {
                    let (x, y, _) = pt_xy(q);
                    (x, y)
                })
                .collect();
            let c0 = *ctrl.first()?;
            // Math.max(...dists, 1e-9)
            let mut m = f64::NEG_INFINITY;
            for q in &ctrl {
                m = js::max(m, js::hypot(q.0 - c0.0, q.1 - c0.1));
            }
            let size = js::max(m, 1e-9);
            let pts = spline::points(e, size / 2000.0);
            let mut p: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.y]).collect();
            if p.len() < 2 {
                return None;
            }
            let (f0, l0) = (at2(&p, 0), at2(&p, p.len() - 1));
            let closed = p.len() > 2 && js::hypot(f0[0] - l0[0], f0[1] - l0[1]) <= size * 1e-7;
            if closed {
                p.pop();
            }
            let sc = e.get("closed").is_some_and(|v| js::truthy(Some(v)));
            Some(vec![path(&p, closed || sc, Some("curve"))])
        }
        "poly" => {
            let pts: Vec<(f64, f64, f64)> =
                e.get("pts").and_then(Value::as_array).map(|a| a.iter().map(pt_xy).collect()).unwrap_or_default();
            let n = pts.len();
            if n < 2 {
                return None;
            }
            let closed = e.get("closed").is_some_and(|v| js::truthy(Some(v)));
            let mut out: Vec<Path> = Vec::new();
            let mut run: Vec<[f64; 2]> = Vec::new();
            let flush = |run: &mut Vec<[f64; 2]>, out: &mut Vec<Path>| {
                if run.len() > 1 {
                    out.push(path(run, false, None));
                }
                run.clear();
            };
            let upto = if closed { n } else { n - 1 };
            for i in 0..upto {
                let (Some(p), Some(q)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
                let arc = if truthy(p.2) { Some(bulge_arc(P2::new(p.0, p.1), P2::new(q.0, q.1), p.2)) } else { None };
                let Some(arc) = arc else {
                    if run.is_empty() {
                        run.push([p.0, p.1]);
                    }
                    run.push([q.0, q.1]);
                    continue;
                };
                flush(&mut run, &mut out);
                let mut pp = arc_points(arc.cx, arc.cy, arc.r, (p.1 - arc.cy).jatan2(p.0 - arc.cx), 4.0 * p.2.jatan());
                if let Some(f) = pp.first_mut() {
                    *f = [p.0, p.1];
                }
                if let Some(l) = pp.last_mut() {
                    *l = [q.0, q.1];
                }
                out.push(path(&pp, false, Some("arc")));
            }
            flush(&mut run, &mut out);
            Some(out)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Faces and clipping

/// `segDist2d(p, a, b)`
fn seg_dist_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if truthy(l2) { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    js::hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)
}

type Loop2 = Vec<[f64; 2]>;

fn inside_loops(p: [f64; 2], loops: &[Loop2]) -> bool {
    let mut inside = false;
    for l in loops {
        let n = l.len();
        if n == 0 {
            continue;
        }
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (at2(l, i), at2(l, j));
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + ((p[1] - a[1]) * (b[0] - a[0])) / (b[1] - a[1]) {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

fn sort_cuts(c: &mut [f64]) {
    c.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
}

/// The pieces of segment a-b (2D) strictly inside the face (loops); `on` is set when a piece runs along its outline.
pub fn clip(a: [f64; 2], b: [f64; 2], loops: &[Loop2], tol: f64) -> (Vec<(f64, f64)>, bool) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = js::hypot(d[0], d[1]);
    let mut out = Vec::new();
    let mut on = false;
    if !(l > tol) {
        return (out, on);
    }
    let mut cuts = vec![0.0, 1.0];
    for lp in loops {
        let n = lp.len();
        for i in 0..n {
            let (p, q) = (at2(lp, i), at2(lp, (i + 1) % n));
            let w = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * w[1] - d[1] * w[0];
            let ap = [p[0] - a[0], p[1] - a[1]];
            if den.abs() > 1e-12 * l * js::hypot(w[0], w[1]) {
                let s = (ap[0] * w[1] - ap[1] * w[0]) / den;
                let t = (ap[0] * d[1] - ap[1] * d[0]) / den;
                let wl = js::hypot(w[0], w[1]);
                let et = tol / (if truthy(wl) { wl } else { 1.0 });
                if s > 0.0 && s < 1.0 && t >= -et && t <= 1.0 + et {
                    cuts.push(s);
                }
            }
            let s = (ap[0] * d[0] + ap[1] * d[1]) / (l * l);
            if s > 0.0 && s < 1.0 && js::hypot(p[0] - a[0] - s * d[0], p[1] - a[1] - s * d[1]) <= tol {
                cuts.push(s);
            }
        }
    }
    sort_cuts(&mut cuts);
    for i in 0..cuts.len().saturating_sub(1) {
        let (c0, c1) = (cuts.get(i).copied().unwrap_or(f64::NAN), cuts.get(i + 1).copied().unwrap_or(f64::NAN));
        if (c1 - c0) * l <= tol {
            continue;
        }
        let s = (c0 + c1) / 2.0;
        let m = [a[0] + d[0] * s, a[1] + d[1] * s];
        let near = loops.iter().any(|lp| lp.iter().enumerate().any(|(j, p)| seg_dist_2d(m, *p, at2(lp, (j + 1) % lp.len())) <= tol));
        if near {
            on = true;
            continue;
        }
        if inside_loops(m, loops) {
            out.push((c0, c1));
        }
    }
    (out, on)
}

/// `clipEdges(a, b, outline, tol)`: clip() against a loose list of outline edges (the faces of one plane taken together).
pub fn clip_edges(a: [f64; 2], b: [f64; 2], outline: &[([f64; 2], [f64; 2])], tol: f64) -> (Vec<(f64, f64)>, bool) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = js::hypot(d[0], d[1]);
    let mut out = Vec::new();
    let mut on = false;
    if !(l > tol) {
        return (out, on);
    }
    let mut cuts = vec![0.0, 1.0];
    for (p, q) in outline {
        let w = [q[0] - p[0], q[1] - p[1]];
        let ww = js::hypot(w[0], w[1]);
        let den = d[0] * w[1] - d[1] * w[0];
        let ap = [p[0] - a[0], p[1] - a[1]];
        if den.abs() > 1e-12 * l * ww {
            let s = (ap[0] * w[1] - ap[1] * w[0]) / den;
            let t = (ap[0] * d[1] - ap[1] * d[0]) / den;
            if s > 0.0 && s < 1.0 && t >= -tol / ww && t <= 1.0 + tol / ww {
                cuts.push(s);
            }
        }
        let s = (ap[0] * d[0] + ap[1] * d[1]) / (l * l);
        if s > 0.0 && s < 1.0 && js::hypot(p[0] - a[0] - s * d[0], p[1] - a[1] - s * d[1]) <= tol {
            cuts.push(s);
        }
    }
    sort_cuts(&mut cuts);
    for i in 0..cuts.len().saturating_sub(1) {
        let (c0, c1) = (cuts.get(i).copied().unwrap_or(f64::NAN), cuts.get(i + 1).copied().unwrap_or(f64::NAN));
        if (c1 - c0) * l <= tol {
            continue;
        }
        let s = (c0 + c1) / 2.0;
        let m = [a[0] + d[0] * s, a[1] + d[1] * s];
        if outline.iter().any(|(p, q)| seg_dist_2d(m, *p, *q) <= tol) {
            on = true;
            continue;
        }
        let mut inside = false;
        for (p, q) in outline {
            if (p[1] > m[1]) != (q[1] > m[1]) && m[0] < p[0] + ((m[1] - p[1]) * (q[0] - p[0])) / (q[1] - p[1]) {
                inside = !inside;
            }
        }
        if inside {
            out.push((c0, c1));
        }
    }
    (out, on)
}

/// Why a split was refused. [`ImprintError::key`] is the JS's `error` word.
#[derive(Clone, Debug, PartialEq)]
pub enum ImprintError {
    Open,
    Mesh,
    OffFace,
    Curved,
    Nothing,
    Ends,
    /// the kernel refused (a snapshot could not be put back)
    Model(String),
}
impl ImprintError {
    pub fn key(&self) -> &str {
        match self {
            ImprintError::Open => "open",
            ImprintError::Mesh => "mesh",
            ImprintError::OffFace => "offface",
            ImprintError::Curved => "curved",
            ImprintError::Nothing => "nothing",
            ImprintError::Ends => "ends",
            ImprintError::Model(s) => s,
        }
    }
}

/// `closedDef(def)`: every edge has a face on each side.
pub fn closed_def(def: &Def) -> bool {
    let ef = edge_faces(def);
    def.edges.values().all(|e| ef_get(&ef, e.a, e.b).len() == 2)
}

fn face_size(def: &Def) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in def.verts.values() {
        lo = [js::min(lo[0], p[0]), js::min(lo[1], p[1]), js::min(lo[2], p[2])];
        hi = [js::max(hi[0], p[0]), js::max(hi[1], p[1]), js::max(hi[2], p[2])];
    }
    js::max(dist(lo, hi), 0.0)
}

/// `curvedFaces(def)`: a face that is one facet of a curved surface: a smooth edge leads to a face that turns away from it.
fn curved_faces(def: &Def) -> HashSet<u64> {
    let ef = edge_faces(def);
    let mut out = HashSet::new();
    for e in def.edges.values() {
        if !e.soft {
            continue;
        }
        let fs = ef_get(&ef, e.a, e.b);
        let (Some(&f0), Some(&f1)) = (fs.first(), fs.get(1)) else { continue };
        if fs.len() != 2 {
            continue;
        }
        let (Some(fa), Some(fb)) = (def.faces.get(f0), def.faces.get(f1)) else { continue };
        let (a, b) = (face_plane(def, fa), face_plane(def, fb));
        if dot(a.n, b.n) < 1.0 - 1e-6 {
            out.insert(k_of(f0));
            out.insert(k_of(f1));
        }
    }
    out
}

/// `joinFlat(def, plane, tol)`: coplanar faces joined by smooth edges (what a boolean leaves) read as one face: make them one.
fn join_flat(def: &mut Def, plane: &Plane, tol: f64) {
    let ef = edge_faces(def);
    let mut drop = Vec::new();
    for (eid, e) in def.edges.iter() {
        if !e.soft {
            continue;
        }
        let fs = ef_get(&ef, e.a, e.b);
        if fs.len() != 2 {
            continue;
        }
        let same = fs.iter().all(|&f| def.faces.get(f).is_some_and(|fc| same_plane(&face_plane(def, fc), plane)));
        if same && (dot(plane.n, def.v(e.a)) - plane.d).abs() <= tol {
            drop.push(eid);
        }
    }
    if drop.is_empty() {
        return;
    }
    for eid in drop {
        e_remove(def, eid);
    }
    reface(def, plane, &IdSet::new(), None);
    remove_loose_verts(def);
}

/// `planesOf(def)`: the distinct face planes.
pub fn planes_of(def: &Def) -> Vec<Plane> {
    let mut out: Vec<Plane> = Vec::new();
    for f in def.faces.values() {
        let p = face_plane(def, f);
        if truthy(len(p.n)) && !out.iter().any(|q| same_plane(q, &p) && dot(q.n, p.n) > 0.0) {
            out.push(p);
        }
    }
    out
}

fn edge_along(def: &Def, a: P3, b: P3, tol: f64) -> bool {
    def.edges.values().any(|e| {
        let (ea, eb) = (def.v(e.a), def.v(e.b));
        (dist(ea, a) <= tol && dist(eb, b) <= tol) || (dist(ea, b) <= tol && dist(eb, a) <= tol)
    })
}

/// `splitDef(def, paths, tol)`: split the faces of `def` along paths given in the definition's coordinates. Works on the
/// definition itself; the caller restores on error. -> the number of faces added.
pub fn split_def(def: &mut Def, paths: &[Path], tol: f64) -> Result<usize, ImprintError> {
    let curved = curved_faces(def);
    let planes = planes_of(def);
    let mut segs: Vec<(P3, P3)> = Vec::new();
    for path in paths {
        let n = path.pts.len();
        let mut i = 0;
        while i + usize::from(!path.closed) < n {
            segs.push((at3(&path.pts, i), at3(&path.pts, (i + 1) % n)));
            i += 1;
        }
    }
    let on_pl = |pl: &Plane, p: P3| (dot(pl.n, p) - pl.d).abs() <= tol;
    if segs.iter().any(|(a, b)| !planes.iter().any(|pl| on_pl(pl, *a) && on_pl(pl, *b))) {
        return Err(ImprintError::OffFace);
    }
    let mut todo: Vec<(Plane, Vec<(P3, P3)>)> = Vec::new();
    let mut on_edge = false;
    let mut hit_curved = false;
    for pl in &planes {
        let mine: Vec<&(P3, P3)> = segs.iter().filter(|(a, b)| on_pl(pl, *a) && on_pl(pl, *b)).collect();
        if mine.is_empty() {
            continue;
        }
        let fr = frame(pl.n);
        let faces: Vec<(f64, Vec<Vec<f64>>)> = def
            .faces
            .iter()
            .filter(|(_, f)| same_plane(&face_plane(def, f), pl) && dot(face_normal(def, f), pl.n) > 0.0)
            .map(|(id, f)| (id, f.loops.clone()))
            .collect();
        // smooth neighbours in one plane are one face: their shared edges do not stop the curve
        let soft: HashSet<EdgeKey> = def.edges.values().filter(|e| e.soft).map(|e| key(e.a, e.b)).collect();
        let mut half: Vec<(f64, f64)> = Vec::new();
        let mut half_set: HashSet<(u64, u64)> = HashSet::new();
        for (_, ls) in &faces {
            for l in ls {
                for i in 0..l.len() {
                    let (a, b) = (l.get(i).copied().unwrap_or(f64::NAN), l.get((i + 1) % l.len()).copied().unwrap_or(f64::NAN));
                    if half_set.insert((k_of(a), k_of(b))) {
                        half.push((a, b));
                    }
                }
            }
        }
        let mut outline: Vec<([f64; 2], [f64; 2])> = Vec::new();
        for &(a, b) in &half {
            if half_set.contains(&(k_of(b), k_of(a))) && soft.contains(&key(a, b)) {
                continue;
            }
            outline.push((to2(&fr, def.v(a)), to2(&fr, def.v(b))));
        }
        let face_loops2: Vec<(f64, Vec<Loop2>)> =
            faces.iter().map(|(id, ls)| (*id, ls.iter().map(|l| l.iter().map(|&v| to2(&fr, def.v(v))).collect()).collect())).collect();
        let mut pieces: Vec<(P3, P3)> = Vec::new();
        for &&(a, b) in &mine {
            let (aa, bb) = (to2(&fr, a), to2(&fr, b));
            let (out, on) = clip_edges(aa, bb, &outline, tol);
            on_edge = on_edge || on;
            for (s0, s1) in out {
                let p = add(a, mul(sub(b, a), s0));
                let q = add(a, mul(sub(b, a), s1));
                let flat = |v: P3| sub(v, mul(pl.n, dot(pl.n, v) - pl.d));
                let mid = to2(&fr, mul(add(p, q), 0.5));
                if face_loops2.iter().any(|(fid, ls)| curved.contains(&k_of(*fid)) && inside_loops(mid, ls)) {
                    hit_curved = true;
                }
                pieces.push((flat(p), flat(q)));
            }
        }
        if !pieces.is_empty() {
            todo.push((*pl, pieces));
        }
    }
    if hit_curved {
        return Err(ImprintError::Curved);
    }
    if todo.is_empty() {
        return Err(if on_edge { ImprintError::Nothing } else { ImprintError::OffFace });
    }
    let before = def.faces.len();
    let old: HashSet<EdgeKey> = def.edges.values().map(|e| key(e.a, e.b)).collect();
    for (pl, pieces) in &todo {
        join_flat(def, pl, tol);
        let mut fresh = IdSet::new();
        for (p, q) in pieces {
            for id in add_edge(def, *p, *q, EdgeOpts { no_faces: true, hint: None }) {
                fresh.add(id);
            }
        }
        let extra: Vec<f64> = def
            .edges
            .iter()
            .filter(|(_, e)| !old.contains(&key(e.a, e.b)) && on_pl(pl, def.v(e.a)) && on_pl(pl, def.v(e.b)))
            .map(|(id, _)| id)
            .collect();
        for id in extra {
            fresh.add(id);
        }
        reface(def, pl, &fresh, None);
    }
    if !closed_def(def) {
        return Err(ImprintError::Ends);
    }
    if def.faces.len() <= before {
        return Err(ImprintError::Nothing);
    }
    // the curve stays a curve: its edges are tagged, so volumes and XEDGES see the true shape
    for path in paths {
        let Some(kind) = &path.kind else { continue };
        let n = path.pts.len();
        let m = if path.closed { n } else { n.saturating_sub(1) };
        let mut whole = true;
        let mut i = 0;
        while i < m && whole {
            let p = at3(&path.pts, i);
            whole = planes.iter().any(|pl| on_pl(pl, p)) && edge_along(def, p, at3(&path.pts, (i + 1) % n), tol);
            i += 1;
        }
        let kind = if kind == "circle" && !whole { "arc" } else { kind.as_str() };
        tag_curve(def, &path.pts, kind, path.closed);
    }
    Ok(def.faces.len().saturating_sub(before))
}

struct Target {
    def_id: String,
    inv: M4,
}
fn target(model: &Model, iid: f64) -> Result<(Target, &Def), ImprintError> {
    let inst = model.root().and_then(|r| r.insts.get(iid));
    let def = inst.and_then(|i| model.def(&i.def));
    let (Some(inst), Some(def)) = (inst, def) else { return Err(ImprintError::Open) };
    if def.mesh.is_some() {
        return Err(ImprintError::Mesh);
    }
    if def.faces.is_empty() || !closed_def(def) {
        return Err(ImprintError::Open);
    }
    Ok((Target { def_id: inst.def.clone(), inv: invert(&inst.m) }, def))
}

/// `apply1(model, iid, make)`: run a split in one model change; a refusal puts everything back.
fn apply1(
    model: &mut Model,
    iid: f64,
    make: impl FnOnce(&Target, &Def, f64) -> Result<Vec<Path>, ImprintError>,
) -> Result<usize, ImprintError> {
    let (t, tol, paths) = {
        let (t, def) = target(model, iid)?;
        let tol = js::max(2.0 * EPS, face_size(def) * 1e-6);
        let paths = make(&t, def, tol)?;
        (t, tol, paths)
    };
    // the JS keeps `model.snapshot()` (the whole model as text): a restore from it reloads every definition, which is right
    // after an in-place edit of one
    let keep = SnapRef::Str(std::rc::Rc::from(model.snapshot().as_str()));
    let mut res: Result<usize, ImprintError> = Err(ImprintError::Open);
    let changed = model.change("IMPRINT", |m| {
        let r = match m.def_mut(&t.def_id) {
            Some(d) => split_def(d, &paths, tol),
            None => Err(ImprintError::Open),
        };
        if r.is_err() {
            m.restore(&keep)?;
        }
        res = r;
        Ok(())
    });
    if let Err(e) = changed {
        return Err(ImprintError::Model(format!("{e:?}")));
    }
    res
}

/// `imprintPaths(model, iid, paths)`: splits the solid's flat faces along the paths (world, metres) -> the faces added.
pub fn imprint_paths(model: &mut Model, iid: f64, paths: &[Path]) -> Result<usize, ImprintError> {
    apply1(model, iid, |t, _, _| {
        Ok(paths
            .iter()
            .map(|p| Path { pts: p.pts.iter().map(|q| apply(&t.inv, *q)).collect(), closed: p.closed, kind: p.kind.clone() })
            .collect())
    })
}

// ---- the curves where two solids meet ----

fn kp(p: P3, tol4: f64) -> String {
    p.iter().map(|x| js::num_to_string(js::round(*x / tol4))).collect::<Vec<_>>().join(",")
}

/// `sections(tris, pl, tol)`: where the triangles of another solid cross a plane: segments.
pub fn sections(tris: &[[P3; 3]], pl: &Plane, tol: f64) -> Vec<[P3; 2]> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for t in tris {
        let d: Vec<f64> = t.iter().map(|p| dot(pl.n, *p) - pl.d).map(|v| if v.abs() <= tol { 0.0 } else { v }).collect();
        let g = |i: usize| d.get(i).copied().unwrap_or(f64::NAN);
        if g(0) == 0.0 && g(1) == 0.0 && g(2) == 0.0 {
            continue;
        }
        let mut hit: Vec<P3> = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            if g(i) == 0.0 {
                hit.push(t.get(i).copied().unwrap_or([f64::NAN; 3]));
            } else if g(i) * g(j) < 0.0 {
                let (ti, tj) = (t.get(i).copied().unwrap_or([f64::NAN; 3]), t.get(j).copied().unwrap_or([f64::NAN; 3]));
                hit.push(add(ti, mul(sub(tj, ti), g(i) / (g(i) - g(j)))));
            }
        }
        if hit.len() != 2 || dist(at3(&hit, 0), at3(&hit, 1)) <= tol {
            continue;
        }
        let a = kp(at3(&hit, 0), tol * 4.0);
        let b = kp(at3(&hit, 1), tol * 4.0);
        let k = if a < b { format!("{a} {b}") } else { format!("{b} {a}") };
        if seen.insert(k) {
            out.push([at3(&hit, 0), at3(&hit, 1)]);
        }
    }
    out
}

/// `joinSegments(segs, tol)`: loose segments -> paths: joined end to end, straight runs made one segment, round runs named circles.
pub fn join_segments(segs: &[[P3; 2]], tol: f64) -> Vec<Path> {
    let kf = |p: P3| kp(p, tol * 4.0);
    let mut order: Vec<String> = Vec::new();
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    let mut pos: HashMap<String, P3> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for p in s {
            let k = kf(*p);
            pos.insert(k.clone(), *p);
            let e = at.entry(k.clone()).or_insert_with(|| {
                order.push(k.clone());
                Vec::new()
            });
            e.push(i);
        }
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut paths: Vec<Path> = Vec::new();
    let walk = |start: String, first: usize, used: &mut HashSet<usize>| -> Vec<String> {
        let mut keys = vec![start.clone()];
        let mut cur = start;
        let mut i = Some(first);
        while let Some(ix) = i {
            if used.contains(&ix) {
                break;
            }
            used.insert(ix);
            let Some(s) = segs.get(ix) else { break };
            let (a, b) = (kf(s[0]), kf(s[1]));
            cur = if a == cur { b } else { a };
            keys.push(cur.clone());
            let Some(list) = at.get(&cur) else { break };
            if list.len() != 2 {
                break;
            }
            i = list.iter().copied().find(|j| !used.contains(j));
        }
        keys
    };
    let push = |mut keys: Vec<String>, paths: &mut Vec<Path>| {
        let closed = keys.len() > 3 && keys.first() == keys.last();
        if closed {
            keys.pop();
        }
        let p: Vec<P3> = keys.iter().map(|k| pos.get(k).copied().unwrap_or([f64::NAN; 3])).collect();
        let p = straighten(&p, closed);
        let c = if p.len() >= 8 && closed { circle_fit(&p, FIT) } else { None };
        paths.push(Path { pts: p, closed, kind: c.map(|_| "circle".to_string()) });
    };
    for k in &order {
        let Some(list) = at.get(k) else { continue };
        if list.len() != 2 {
            for &i in list {
                if !used.contains(&i) {
                    let keys = walk(k.clone(), i, &mut used);
                    push(keys, &mut paths);
                }
            }
        }
    }
    for (i, s) in segs.iter().enumerate() {
        if !used.contains(&i) {
            let keys = walk(kf(s[0]), i, &mut used);
            push(keys, &mut paths);
        }
    }
    paths
}

/// `imprintSolid(model, iid, otherIid)`: the same along the curves where another solid meets this one.
pub fn imprint_solid(model: &mut Model, iid: f64, other_iid: f64) -> Result<usize, ImprintError> {
    let mut tris: Vec<[P3; 3]> = Vec::new();
    fn visit(model: &Model, def: Option<&Def>, m: &M4, depth: u32, tris: &mut Vec<[P3; 3]>) {
        let Some(def) = def else { return };
        if depth > 32 {
            return;
        }
        for f in def.faces.values() {
            for t in face_tris(def, f) {
                tris.push([apply(m, def.v(t[0])), apply(m, def.v(t[1])), apply(m, def.v(t[2]))]);
            }
        }
        for s in def.insts.values() {
            visit(model, model.def(&s.def), &mmul(m, &s.m), depth + 1, tris);
        }
    }
    if other_iid != iid
        && let Some(other) = model.root().and_then(|r| r.insts.get(other_iid))
    {
        visit(model, model.def(&other.def), &other.m, 0, &mut tris);
    }
    apply1(model, iid, |t, def, tol| {
        let local: Vec<[P3; 3]> = tris.iter().map(|tr| [apply(&t.inv, tr[0]), apply(&t.inv, tr[1]), apply(&t.inv, tr[2])]).collect();
        let mut paths = Vec::new();
        let mut done: Vec<Plane> = Vec::new();
        for pl in planes_of(def) {
            if done.iter().any(|q| same_plane(q, &pl)) {
                continue;
            }
            done.push(pl);
            // only the parts over this plane's faces count
            let fr = frame(pl.n);
            let loops: Vec<Vec<Loop2>> = def
                .faces
                .values()
                .filter(|f| same_plane(&face_plane(def, f), &pl))
                .map(|f| f.loops.iter().map(|l| l.iter().map(|&v| to2(&fr, def.v(v))).collect()).collect())
                .collect();
            for path in join_segments(&sections(&local, &pl, tol), tol) {
                let n = path.pts.len();
                let mut touches = false;
                let mut i = 0;
                while i + usize::from(!path.closed) < n && !touches {
                    let (a, b) = (to2(&fr, at3(&path.pts, i)), to2(&fr, at3(&path.pts, (i + 1) % n)));
                    touches = loops.iter().any(|l| !clip(a, b, l, tol).0.is_empty());
                    i += 1;
                }
                if touches {
                    paths.push(path);
                }
            }
        }
        if paths.is_empty() { Err(ImprintError::OffFace) } else { Ok(paths) }
    })
}

// ---------------------------------------------------------------------------
// Edges -> objects

/// `straighten(P0, closed)`: drop the points in the middle of a straight run: a run goes on while every point passed stays on its chord.
pub fn straighten(p0: &[P3], closed: bool) -> Vec<P3> {
    let n0 = p0.len();
    if n0 < 3 {
        return p0.to_vec();
    }
    let on_chord = |p: P3, a: P3, b: P3| {
        let u = sub(b, a);
        let l = len(u);
        l > STRAIGHT && len(cross(u, sub(p, a))) / l <= STRAIGHT && dot(sub(p, a), sub(b, p)) > 0.0
    };
    let mut p: Vec<P3> = p0.to_vec();
    if closed {
        // start at a corner, so a run is not cut in two where the loop was opened
        let at = (0..n0).find(|&i| !on_chord(at3(&p, i), at3(&p, (i + n0 - 1) % n0), at3(&p, (i + 1) % n0)));
        if let Some(at) = at.filter(|&a| a > 0) {
            p.rotate_left(at);
        }
        let f = at3(&p, 0);
        p.push(f);
    }
    let mut out = vec![at3(&p, 0)];
    let mut a = 0usize;
    for i in 2..p.len() {
        let mut straight = true;
        let mut j = a + 1;
        while j < i && straight {
            straight = on_chord(at3(&p, j), at3(&p, a), at3(&p, i));
            j += 1;
        }
        if !straight {
            a = i - 1;
            out.push(at3(&p, a));
        }
    }
    out.push(at3(&p, p.len() - 1));
    if closed {
        out.pop();
    }
    out
}

/// A circle through points: centre, unit normal, radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircleFit {
    pub c: P3,
    pub n: P3,
    pub r: f64,
}

/// `circleFit(P, tol)`: the circle through every point, or None.
pub fn circle_fit(p: &[P3], tol: f64) -> Option<CircleFit> {
    let m = p.len();
    if m < 3 {
        return None;
    }
    let third = m / 3;
    let a = at3(p, 0);
    let b = at3(p, if third != 0 { third } else { 1 });
    let c = at3(p, (2 * m) / 3);
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if !(nn > 1e-24) {
        return None;
    }
    let cc = add(a, mul(add(mul(cross(n, ab), dot(ac, ac)), mul(cross(ac, n), dot(ab, ab))), 1.0 / (2.0 * nn)));
    let r = dist(cc, a);
    let nrm = norm(n);
    let t = js::max(tol, r * 1e-6);
    if !p.iter().all(|q| (dist(*q, cc) - r).abs() <= t && dot(sub(*q, cc), nrm).abs() <= t) {
        return None;
    }
    Some(CircleFit { c: cc, n: nrm, r })
}

/// `turn(a, b, c)`: the turn at b on the way a -> b -> c (radians).
fn turn(a: P3, b: P3, c: P3) -> f64 {
    let (u, v) = (sub(b, a), sub(c, b));
    len(cross(u, v)).jatan2(dot(u, v))
}
/// `maxTurn(P, closed)`
pub fn max_turn(p: &[P3], closed: bool) -> f64 {
    let n = p.len();
    let mut m = 0.0;
    let (lo, hi) = if closed { (0, n) } else { (1, n.saturating_sub(1)) };
    for i in lo..hi {
        m = js::max(m, turn(at3(p, (i + n - 1) % n), at3(p, i), at3(p, (i + 1) % n)));
    }
    m
}
/// `newellN(P)`
pub fn newell_n(p: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let (a, b) = (at3(p, i), at3(p, (i + 1) % p.len()));
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    norm(n)
}

/// `solve(M, v)`: a small linear system (Gauss with pivoting), or None.
fn solve(m: &[Vec<f64>], v: &[f64]) -> Option<Vec<f64>> {
    let n = v.len();
    let mut a: Vec<Vec<f64>> = m
        .iter()
        .enumerate()
        .map(|(i, r)| r.iter().copied().chain(core::iter::once(v.get(i).copied().unwrap_or(f64::NAN))).collect())
        .collect();
    let g = |a: &Vec<Vec<f64>>, r: usize, c: usize| a.get(r).and_then(|x| x.get(c)).copied().unwrap_or(f64::NAN);
    for c in 0..n {
        let mut p = c;
        for r in (c + 1)..n {
            if g(&a, r, c).abs() > g(&a, p, c).abs() {
                p = r;
            }
        }
        if g(&a, p, c).abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        for r in 0..n {
            if r != c {
                let f = g(&a, r, c) / g(&a, c, c);
                for k in c..=n {
                    let sub_v = f * g(&a, c, k);
                    if let Some(x) = a.get_mut(r).and_then(|row| row.get_mut(k)) {
                        *x -= sub_v;
                    }
                }
            }
        }
    }
    Some((0..n).map(|i| g(&a, i, n) / g(&a, i, i)).collect())
}

/// The ellipse through a flat chain.
#[derive(Clone, Debug, PartialEq)]
pub struct EllipseFit {
    pub c: P3,
    pub major: P3,
    pub n: P3,
    pub ratio: f64,
    pub params: Vec<f64>,
}

/// `ellipseFit(P, n)`: the ellipse through every point of a flat chain, or None.
pub fn ellipse_fit(p: &[P3], n: P3) -> Option<EllipseFit> {
    if p.len() < 6 {
        return None;
    }
    let fr = frame(n);
    let q: Vec<[f64; 2]> = p.iter().map(|x| to2(&fr, *x)).collect();
    let h = dot(n, at3(p, 0));
    let cnt = q.len() as f64;
    let mx = q.iter().fold(0.0, |s, v| s + v[0]) / cnt;
    let my = q.iter().fold(0.0, |s, v| s + v[1]) / cnt;
    let sc = js::max_of(q.iter().map(|v| js::hypot(v[0] - mx, v[1] - my)));
    if !(sc > 0.0) {
        return None;
    }
    let r: Vec<[f64; 2]> = q.iter().map(|v| [(v[0] - mx) / sc, (v[1] - my) / sc]).collect();
    // A x^2 + B xy + (1 - A) y^2 + D x + E y + F = 0, least squares
    let rows: Vec<[f64; 5]> = r.iter().map(|&[x, y]| [x * x - y * y, x * y, x, y, 1.0]).collect();
    let rhs: Vec<f64> = r.iter().map(|&[_, y]| -y * y).collect();
    let rc = |rw: &[f64; 5], i: usize| rw.get(i).copied().unwrap_or(f64::NAN);
    let nmat: Vec<Vec<f64>> = (0..5).map(|i| (0..5).map(|j| rows.iter().fold(0.0, |s, rw| s + rc(rw, i) * rc(rw, j))).collect()).collect();
    let rv: Vec<f64> =
        (0..5).map(|i| rows.iter().enumerate().fold(0.0, |s, (k, rw)| s + rc(rw, i) * rhs.get(k).copied().unwrap_or(f64::NAN))).collect();
    let sol = solve(&nmat, &rv)?;
    let s = |i: usize| sol.get(i).copied().unwrap_or(f64::NAN);
    let (a, b, d, e, f) = (s(0), s(1), s(2), s(3), s(4));
    let c = 1.0 - a;
    let det = 4.0 * a * c - b * b;
    if !(det > 1e-9) {
        return None;
    }
    let x0 = (b * e - 2.0 * c * d) / det;
    let y0 = (b * d - 2.0 * a * e) / det;
    let f0 = f + (d * x0 + e * y0) / 2.0;
    let th = 0.5 * b.jatan2(a - c);
    let (ct, st) = (th.jcos(), th.jsin());
    let l1 = a * ct * ct + b * ct * st + c * st * st;
    let l2 = a + c - l1;
    let mut ma = (-f0 / l1).sqrt();
    let mut mb = (-f0 / l2).sqrt();
    if !(ma > 0.0 && mb > 0.0) {
        return None;
    }
    let mut u = [ct, st];
    if mb > ma {
        core::mem::swap(&mut ma, &mut mb);
        u = [-st, ct];
    }
    let mut params = Vec::with_capacity(r.len());
    for &[x, y] in &r {
        let px = (x - x0) * u[0] + (y - y0) * u[1];
        let py = -(x - x0) * u[1] + (y - y0) * u[0];
        let t = (py / mb).jatan2(px / ma);
        if js::hypot(px - ma * t.jcos(), py - mb * t.jsin()) > 2e-5 {
            return None;
        }
        params.push(t);
    }
    let back = |x: f64, y: f64| add(add(mul(fr.u, x), mul(fr.v, y)), mul(n, h));
    let cen = back(x0 * sc + mx, y0 * sc + my);
    let major = sub(back((x0 + u[0] * ma) * sc + mx, (y0 + u[1] * ma) * sc + my), cen);
    Some(EllipseFit { c: cen, major, n, ratio: mb / ma, params })
}

/// A shape of one chain of edges, in metres.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line { a: P3, b: P3 },
    Circle { c: P3, r: f64, n: P3 },
    Arc { c: P3, r: f64, n: P3, a: P3, m: P3, b: P3 },
    Ellipse { fit: EllipseFit, closed: bool, pts: Vec<P3> },
    Spline { pts: Vec<P3>, closed: bool, n: P3 },
}

fn arc_of(q: &[P3], shut: bool, c: &CircleFit) -> Shape {
    if shut {
        return Shape::Circle { c: c.c, r: c.r, n: c.n };
    }
    let onto = |p: P3| add(c.c, mul(norm(sub(p, c.c)), c.r));
    Shape::Arc { c: c.c, r: c.r, n: c.n, a: onto(at3(q, 0)), m: onto(at3(q, q.len() / 2)), b: onto(at3(q, q.len().saturating_sub(1))) }
}

/// `shapesOf(P0, closed, kind)`: one chain of edges (points in metres) -> shapes.
pub fn shapes_of(p0: &[P3], closed: bool, kind: Option<&str>) -> Vec<Shape> {
    let lines = |p: &[P3], c: bool| {
        let mut out = Vec::new();
        let mut i = 0;
        while i + usize::from(!c) < p.len() {
            out.push(Shape::Line { a: at3(p, i), b: at3(p, (i + 1) % p.len()) });
            i += 1;
        }
        out
    };
    let p = straighten(p0, closed);
    if p.len() < 3 {
        return vec![Shape::Line { a: at3(&p, 0), b: at3(&p, p.len().wrapping_sub(1)) }];
    }
    let round = kind == Some("circle") || kind == Some("arc");
    let smooth = max_turn(&p, closed) < deg31();
    let n = newell_n(&p);
    let p0v = at3(&p, 0);
    let flat = p.iter().all(|q| dot(sub(*q, p0v), n).abs() <= FIT);
    if !flat || (!round && kind != Some("curve") && !smooth) {
        return lines(&p, closed);
    }
    let enough = p.len()
        >= (if closed {
            8
        } else if round {
            3
        } else {
            5
        });
    let mut c = if enough { circle_fit(&p, FIT) } else { None };
    // an arc cut off part way along a chord: its ends lie just inside the circle
    if c.is_none() && !closed && round && p.len() >= 5 {
        let inner = circle_fit(p.get(1..p.len() - 1).unwrap_or(&[]), FIT);
        let sag = inner.map_or(0.0, |i| i.r * (1.0 - (core::f64::consts::PI / PER_TURN).jcos()));
        if let Some(i) = inner
            && [at3(&p, 0), at3(&p, p.len() - 1)].iter().all(|q| dist(*q, i.c) <= i.r + FIT && dist(*q, i.c) >= i.r - sag - FIT)
        {
            c = Some(i);
        }
    }
    if let Some(c) = c {
        return vec![arc_of(&p, closed, &c)];
    }
    if flat
        && (kind == Some("curve") || (closed && p.len() >= 12 && smooth))
        && let Some(el) = ellipse_fit(&p, n)
    {
        return vec![Shape::Ellipse { fit: el, closed, pts: p }];
    }
    if kind == Some("curve") {
        return vec![Shape::Spline { pts: p, closed, n }];
    }
    if round {
        return lines(&p, closed);
    }
    // lines and arcs in one smooth run (a filleted outline): take the longest round stretch from each point
    let mut q = p.clone();
    if closed {
        q.push(at3(&p, 0));
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < q.len() {
        let mut j = i + 4;
        let mut best: Option<CircleFit> = None;
        let mut end = i;
        while j < q.len() {
            let run = q.get(i..=j).unwrap_or(&[]);
            let Some(f) = circle_fit(run, FIT) else { break };
            best = Some(f);
            end = j;
            j += 1;
        }
        if let Some(b) = best {
            out.push(arc_of(q.get(i..=end).unwrap_or(&[]), false, &b));
            i = end;
        } else {
            out.push(Shape::Line { a: at3(&q, i), b: at3(&q, i + 1) });
            i += 1;
        }
    }
    out
}

/// One chain of hard edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub ids: Vec<f64>,
    pub pts: Vec<P3>,
    pub closed: bool,
    pub kind: Option<String>,
}

/// `chains(def)`: the hard edges of one definition as chains.
pub fn chains(def: &Def) -> Vec<Chain> {
    let hard: Vec<(f64, &cc_m3d::def::Edge)> = def.edges.iter().filter(|(_, e)| !e.soft).collect();
    let mut at: HashMap<u64, Vec<f64>> = HashMap::new();
    for (id, e) in &hard {
        for v in [e.a, e.b] {
            at.entry(k_of(v)).or_default().push(*id);
        }
    }
    let kind_of = |e: &cc_m3d::def::Edge| e.curve.as_deref().map(|c| c.split(':').next().unwrap_or("").to_string());
    let tag = |e: &cc_m3d::def::Edge| e.curve.clone().filter(|_| kind_of(e).as_deref() != Some("polygon"));
    let other = |e: &cc_m3d::def::Edge, v: f64| if e.a == v { e.b } else { e.a };
    // the edge the chain goes on with past vertex v, coming along edge id
    let next = |id: f64, v: f64| -> Option<f64> {
        let list = at.get(&k_of(v))?;
        if list.len() != 2 {
            return None;
        }
        let n = if list.first().copied() == Some(id) { list.get(1).copied()? } else { list.first().copied()? };
        let (e, f) = (def.edges.get(id)?, def.edges.get(n)?);
        if tag(e) != tag(f) {
            return None;
        }
        if tag(e).is_none() && turn(def.v(other(e, v)), def.v(v), def.v(other(f, v))) > deg31() {
            return None;
        }
        Some(n)
    };
    let mut used: HashSet<u64> = HashSet::new();
    let mut out = Vec::new();
    for (first, e0) in &hard {
        let first = *first;
        if used.contains(&k_of(first)) {
            continue;
        }
        // back to one end of the chain (or all the way round)
        let mut id = first;
        let mut v = e0.a;
        let mut guard = 0usize;
        let mut p = next(id, v);
        while let Some(pp) = p {
            if pp == first {
                break;
            }
            let g = guard;
            guard += 1;
            if g >= hard.len() {
                break;
            }
            id = pp;
            v = def.edges.get(id).map_or(f64::NAN, |e| other(e, v));
            p = next(id, v);
        }
        let mut ids = Vec::new();
        let mut verts = vec![v];
        let mut cur = Some(id);
        while let Some(c) = cur {
            if used.contains(&k_of(c)) {
                break;
            }
            used.insert(k_of(c));
            ids.push(c);
            v = def.edges.get(c).map_or(f64::NAN, |e| other(e, v));
            verts.push(v);
            cur = next(c, v);
        }
        let closed = verts.len() > 3 && verts.first() == verts.last();
        if closed {
            verts.pop();
        }
        let Some(t) = ids.first().and_then(|i| def.edges.get(*i)).map(|e| e.curve.clone()) else { continue };
        out.push(Chain {
            ids,
            pts: verts.iter().map(|x| def.v(*x)).collect(),
            closed,
            kind: t.map(|c| c.split(':').next().unwrap_or("").to_string()),
        });
    }
    out
}

/// What `solidEdges` is asked of: an instance id at the top level, or a definition placed by a matrix (a solid inside a group).
#[derive(Clone, Debug)]
pub enum SolidRef {
    Inst(f64),
    Placed { def: String, m: M4 },
}

/// A pick: faces and edges of the solid's own definition.
#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub faces: Vec<f64>,
    pub edges: Vec<f64>,
}

/// `solidEdges(model, iid, pick)`: the edges of a solid as shapes in metres (world). A chain is taken when any of its edges
/// is picked or bounds a picked face, and once however often.
pub fn solid_edges(model: &Model, iid: &SolidRef, pick: Option<&Pick>) -> Vec<Shape> {
    let mut out = Vec::new();
    #[allow(clippy::too_many_arguments)]
    fn visit(model: &Model, def: Option<&Def>, m: &M4, depth: u32, sel: Option<&Pick>, out: &mut Vec<Shape>) {
        let Some(def) = def else { return };
        if depth > 32 {
            return;
        }
        let mut want: Option<HashSet<u64>> = None;
        if let Some(sel) = sel {
            let mut w: HashSet<u64> = sel.edges.iter().map(|e| k_of(*e)).collect();
            let keys: HashMap<EdgeKey, f64> = def.edges.iter().map(|(id, e)| (key(e.a, e.b), id)).collect();
            for fid in &sel.faces {
                for l in def.faces.get(*fid).map(|f| f.loops.as_slice()).unwrap_or(&[]) {
                    for i in 0..l.len() {
                        let (a, b) = (l.get(i).copied().unwrap_or(f64::NAN), l.get((i + 1) % l.len()).copied().unwrap_or(f64::NAN));
                        if let Some(id) = keys.get(&key(a, b)) {
                            w.insert(k_of(*id));
                        }
                    }
                }
            }
            want = Some(w);
        }
        let list = if def.mesh.is_some() { Vec::new() } else { chains(def) };
        for c in list {
            if let Some(w) = &want
                && !c.ids.iter().any(|id| w.contains(&k_of(*id)))
            {
                continue;
            }
            let pts: Vec<P3> = c.pts.iter().map(|p| apply(m, *p)).collect();
            out.extend(shapes_of(&pts, c.closed, c.kind.as_deref()));
        }
        if sel.is_none() {
            for s in def.insts.values() {
                visit(model, model.def(&s.def), &mmul(m, &s.m), depth + 1, None, out);
            }
        }
    }
    match iid {
        SolidRef::Inst(id) => {
            if let Some(inst) = model.root().and_then(|r| r.insts.get(*id)) {
                visit(model, model.def(&inst.def), &inst.m, 0, pick, &mut out);
            }
        }
        SolidRef::Placed { def, m } => visit(model, model.def(def), m, 0, pick, &mut out),
    }
    out
}

/// A plane for a flat object with normal n, in drawing units.
pub struct PlaneFor {
    pub level: bool,
    pub ext: Option<P3>,
    pub z: f64,
    pub x_axis: P3,
    pub y_axis: P3,
    pub k: f64,
}
impl PlaneFor {
    pub fn to(&self, q: P3) -> [f64; 2] {
        if self.level { [q[0] / self.k, q[1] / self.k] } else { [dot(q, self.x_axis) / self.k, dot(q, self.y_axis) / self.k] }
    }
}
/// `planeFor(n, p, k)`
pub fn plane_for(n: P3, p: P3, k: f64) -> Option<PlaneFor> {
    if n[0].abs() < 1e-7 && n[1].abs() < 1e-7 {
        return Some(PlaneFor { level: true, ext: None, z: p[2] / k, x_axis: [1.0, 0.0, 0.0], y_axis: [0.0, 1.0, 0.0], k });
    }
    let up = if n[2] < -1e-7 { mul(n, -1.0) } else { n };
    let (ax, ay, az) = ocs_axes(up)?;
    Some(PlaneFor { level: false, ext: Some(az), z: dot(p, az) / k, x_axis: ax, y_axis: ay, k })
}

fn num9(v: f64) -> f64 {
    if v.abs() < 1e-9 { 0.0 } else { js::round(v * 1e9) / 1e9 }
}
fn on_plane_of(mut e: Obj, pl: &PlaneFor) -> Obj {
    if let Some(x) = pl.ext {
        e.insert("ext".into(), Value::Array(x.iter().map(|v| num(num9(*v))).collect()));
    }
    if truthy(num9(pl.z)) {
        e.insert("z".into(), num(num9(pl.z)));
    }
    e
}
fn angle_of(q: [f64; 2], c: [f64; 2]) -> f64 {
    let a = (q[1] - c[1]).jatan2(q[0] - c[0]);
    if a < 0.0 { a + TAU } else { a }
}
fn ccw_from(a: f64, b: f64) -> f64 {
    ((b - a) % TAU + TAU) % TAU
}
fn k5(p: P3) -> String {
    p.iter().map(|x| js::num_to_string(js::round(x * 1e5) + 0.0)).collect::<Vec<_>>().join(",")
}
fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// `edgeEntities(shapes, k)`: shapes (metres) -> CadCraft objects in drawing units, without layer and colour. Each shared edge
/// is in the list once.
pub fn edge_entities(shapes: &[Shape], k: f64) -> Vec<Obj> {
    let mut out: Vec<Obj> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut put = |key: String, e: Obj, out: &mut Vec<Obj>| {
        if seen.insert(key) {
            out.push(e);
        }
    };
    let sorted2 = |a: String, b: String| {
        let mut v = [a, b];
        v.sort();
        v.join(",")
    };
    for s in shapes {
        match s {
            Shape::Line { a: pa, b: pb } => {
                let (a, b) = (pa.map(|v| num9(v / k)), pb.map(|v| num9(v / k)));
                let mut e = obj(json!({ "type": "line" }));
                e.insert("x1".into(), num(a[0]));
                e.insert("y1".into(), num(a[1]));
                e.insert("x2".into(), num(b[0]));
                e.insert("y2".into(), num(b[1]));
                if truthy(a[2]) {
                    e.insert("z1".into(), num(a[2]));
                }
                if truthy(b[2]) {
                    e.insert("z2".into(), num(b[2]));
                }
                put(format!("l{}", sorted2(k5(*pa), k5(*pb))), e, &mut out);
            }
            Shape::Circle { c, r, n } | Shape::Arc { c, r, n, .. } => {
                let Some(pl) = plane_for(*n, *c, k) else { continue };
                let cc = pl.to(*c);
                if let Shape::Circle { .. } = s {
                    let mut e = obj(json!({ "type": "circle" }));
                    e.insert("cx".into(), num(num9(cc[0])));
                    e.insert("cy".into(), num(num9(cc[1])));
                    e.insert("r".into(), num(num9(r / k)));
                    put(format!("c{},{}", k5(*c), k5([*r, 0.0, 0.0])), on_plane_of(e, &pl), &mut out);
                    continue;
                }
                let Shape::Arc { a: sa, m: sm, b: sb, .. } = s else { continue };
                let (mut a0, mut a1) = (angle_of(pl.to(*sa), cc), angle_of(pl.to(*sb), cc));
                if ccw_from(a0, angle_of(pl.to(*sm), cc)) > ccw_from(a0, a1) {
                    core::mem::swap(&mut a0, &mut a1);
                }
                let mut e = obj(json!({ "type": "arc" }));
                e.insert("cx".into(), num(num9(cc[0])));
                e.insert("cy".into(), num(num9(cc[1])));
                e.insert("r".into(), num(num9(r / k)));
                e.insert("a0".into(), num(a0));
                e.insert("a1".into(), num(a1));
                put(format!("a{}{}{}", k5(*c), sorted2(k5(*sa), k5(*sb)), k5(*sm)), on_plane_of(e, &pl), &mut out);
            }
            Shape::Ellipse { .. } | Shape::Spline { .. } => {
                let (n, closed, pts) = match s {
                    Shape::Ellipse { fit, closed, pts } => (fit.n, closed, pts),
                    Shape::Spline { n, closed, pts } => (*n, closed, pts),
                    _ => continue,
                };
                let Some(first) = pts.first() else { continue };
                let Some(pl) = plane_for(n, *first, k) else { continue };
                let mut ks: Vec<String> = pts.iter().map(|p| k5(*p)).collect();
                ks.sort();
                let keyed = format!("e{}", ks.join(";"));
                // an ellipse or spline object lies level; on a slope the edge is kept as a polyline on its plane
                if !pl.level {
                    let mut e = obj(json!({ "type": "poly" }));
                    e.insert("closed".into(), Value::Bool(*closed));
                    e.insert(
                        "pts".into(),
                        Value::Array(
                            pts.iter()
                                .map(|p| {
                                    let q = pl.to(*p);
                                    json!({ "x": num(num9(q[0])), "y": num(num9(q[1])), "b": 0 })
                                })
                                .collect(),
                        ),
                    );
                    put(keyed, on_plane_of(e, &pl), &mut out);
                    continue;
                }
                if let Shape::Ellipse { fit, .. } = s {
                    let c = pl.to(fit.c);
                    let mm = [fit.major[0] / k, fit.major[1] / k];
                    let (mut t0, mut t1) = (0.0, TAU);
                    if !*closed {
                        // the parameter seen from above (+Z), whichever way the fit's plane faced
                        let param = |p: P3| {
                            let q = pl.to(p);
                            let (dx, dy) = (q[0] - c[0], q[1] - c[1]);
                            ((dy * mm[0] - dx * mm[1]) / fit.ratio).jatan2(dx * mm[0] + dy * mm[1])
                        };
                        let mut a0 = param(at3(pts, 0));
                        let mut a1 = param(at3(pts, pts.len() - 1));
                        if ccw_from(a0, param(at3(pts, pts.len() / 2))) > ccw_from(a0, a1) {
                            core::mem::swap(&mut a0, &mut a1);
                        }
                        t0 = ((a0 % TAU) + TAU) % TAU;
                        t1 = t0 + ccw_from(a0, a1);
                    }
                    let mut e = obj(json!({ "type": "ellipse" }));
                    e.insert("cx".into(), num(num9(c[0])));
                    e.insert("cy".into(), num(num9(c[1])));
                    e.insert("mx".into(), num(num9(mm[0])));
                    e.insert("my".into(), num(num9(mm[1])));
                    e.insert("ratio".into(), num(num9(fit.ratio)));
                    e.insert("t0".into(), num(t0));
                    e.insert("t1".into(), num(t1));
                    put(keyed, on_plane_of(e, &pl), &mut out);
                } else {
                    let step = js::max(1.0, (pts.len() as f64 / 64.0).ceil()) as usize;
                    let picked: Vec<P2> = pts
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| i % step == 0 || *i == pts.len() - 1)
                        .map(|(_, p)| {
                            let q = pl.to(*p);
                            P2::new(q[0], q[1])
                        })
                        .collect();
                    if let Some(sp) = spline::fit_spline(&picked, *closed, None, None, 3.0) {
                        put(keyed, on_plane_of(sp, &pl), &mut out);
                    }
                }
            }
        }
    }
    out
}
