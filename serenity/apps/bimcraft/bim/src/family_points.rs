//! family-points.js (MW.1657, the JavaScript 0.17.0 `app/family-points.js`): families placed by several points. No DOM, no IFC:
//! the point list of a recipe, the values formulas read (`p2.x`, `dist_1_2`), the two solids that follow points (a bar between two
//! points, a panel through three or four) as closed meshes, and the move between an element's own axes and its level's.
//! Points are mm; a placed element keeps its points relative to point 1, in the element's axes.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Value as J, json};

use crate::family_model::FamErr;
use crate::js;
use crate::jsv::{jnum, num};

pub const MAX_POINTS: usize = 12;
pub const POINT_OPS: [&str; 2] = ["span", "panel"];
pub const SHAPES: [&str; 3] = ["rect", "round", "outline"];
pub const SIDES: [&str; 3] = ["front", "back", "middle"];
/// mm: nearer than this is the same place; four corners within this of one plane are flat
const TOL: f64 = 1.0;
pub type V3 = [f64; 3];
type V2 = [f64; 2];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    mul(a, 1.0 / if l == 0.0 || l.is_nan() { 1.0 } else { l })
}
fn fail<T>(key: &str, name: &str) -> Result<T, FamErr> {
    Err(FamErr { key: key.into(), fill: json!({ "name": name }) })
}

/// `isPointFamily(fam)`: `!!fam?.points?.length`
pub fn is_point_family(fam: &J) -> bool {
    match fam.get("points") {
        Some(J::Array(a)) => !a.is_empty(),
        Some(J::String(s)) => !s.is_empty(),
        _ => false,
    }
}
/// `relative(pts)`: the points relative to the first
pub fn relative(pts: &[V3]) -> Vec<V3> {
    match pts.first() {
        Some(p0) => pts.iter().map(|p| sub(*p, *p0)).collect(),
        None => vec![],
    }
}
/// `defaultPoints(fam)` for the family's `points[].at` lists
pub fn default_points(points: &[V3]) -> Vec<V3> {
    relative(points)
}
/// `pointNames(n)`: the names formulas may read in a family of n points
pub fn point_names(n: usize) -> Vec<String> {
    let mut out = Vec::new();
    for i in 1..=n {
        out.push(format!("p{i}.x"));
        out.push(format!("p{i}.y"));
        out.push(format!("p{i}.z"));
        for j in 1..=n {
            if i != j {
                out.push(format!("dist_{i}_{j}"));
            }
        }
    }
    out
}
/// `pointEnv(pts)`: the values of `point_names`, in the order the JavaScript object holds them
pub fn point_env(pts: &[V3]) -> Vec<(String, f64)> {
    let mut env = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        for (a, k) in ["x", "y", "z"].iter().enumerate() {
            env.push((format!("p{}.{k}", i + 1), p[a]));
        }
        for (j, q) in pts.iter().enumerate() {
            if i != j {
                env.push((format!("dist_{}_{}", i + 1, j + 1), len(sub(*q, *p))));
            }
        }
    }
    env
}
/// `samePoints(pts)`: the first two points (from 1) that are in the same place
pub fn same_points(pts: &[V3]) -> Option<(usize, usize)> {
    for i in 0..pts.len() {
        for j in (i + 1)..pts.len() {
            if len(sub(pts[i], pts[j])) < TOL {
                return Some((i + 1, j + 1));
            }
        }
    }
    None
}
/// `cleanPoints(given, n)`: `given` (absolute or relative) as n points relative to the first; `None` when it is not n finite points
pub fn clean_points(given: &J, n: usize) -> Option<Vec<V3>> {
    let a = given.as_array()?;
    if a.len() != n {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for p in a {
        let p = p.as_array()?;
        if p.len() < 3 {
            return None;
        }
        let v: Vec<f64> = p.iter().take(3).map(|x| num(Some(x))).collect();
        if v.iter().any(|x| !x.is_finite() || x.abs() > 1e7) {
            return None;
        }
        out.push([v[0], v[1], v[2]]);
    }
    Some(relative(&out))
}

const D2R: f64 = std::f64::consts::PI / 180.0;
/// `toLevel(origin, rot, local)`: an element's own axes to its level's: turned by rot (degrees) about z, moved to the origin
pub fn to_level(origin: V3, rot: f64, local: &[V3]) -> Vec<V3> {
    let (c, s) = ((rot * D2R).cos(), (rot * D2R).sin());
    local.iter().map(|p| [origin[0] + p[0] * c - p[1] * s, origin[1] + p[0] * s + p[1] * c, origin[2] + p[2]]).collect()
}
/// `toLocal(rot, pts)`
pub fn to_local(rot: f64, pts: &[V3]) -> Vec<V3> {
    let (c, s) = ((rot * D2R).cos(), (rot * D2R).sin());
    pts.iter()
        .map(|p| {
            let d = sub(*p, pts[0]);
            [d[0] * c + d[1] * s, -d[0] * s + d[1] * c, d[2]]
        })
        .collect()
}

fn area2(poly: &[V2]) -> f64 {
    let n = poly.len();
    poly.iter().enumerate().fold(0.0, |a, (i, p)| {
        let q = poly[(i + 1) % n];
        a + p[0] * q[1] - q[0] * p[1]
    }) / 2.0
}
/// `side2(a, b, c)`
pub fn side2(a: V2, b: V2, c: V2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn segs_cross(a: V2, b: V2, c: V2, d: V2) -> bool {
    side2(a, b, c) * side2(a, b, d) < -1e-9 && side2(c, d, a) * side2(c, d, b) < -1e-9
}
/// `earClip(poly)`: triangles (indices) of a simple counter-clockwise polygon, by ear clipping
pub fn ear_clip(poly: &[V2]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut tris = Vec::new();
    let mut guard = (idx.len() * idx.len() + 8) as i64;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let mut cut = false;
        let mut k = 0;
        while k < idx.len() && !cut {
            let n = idx.len();
            let (ia, ib, ic) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            k += 1;
            if side2(a, b, c) <= 1e-9 {
                continue;
            }
            if idx.iter().any(|&j| {
                j != ia && j != ib && j != ic && side2(a, b, poly[j]) >= 0.0 && side2(b, c, poly[j]) >= 0.0 && side2(c, a, poly[j]) >= 0.0
            }) {
                continue;
            }
            tris.push([ia, ib, ic]);
            idx.remove(k - 1);
            cut = true;
        }
        if !cut {
            break;
        }
    }
    for k in 1..idx.len().saturating_sub(1) {
        tris.push([idx[0], idx[k], idx[k + 1]]);
    }
    tris
}

/// A closed mesh: points, faces (polygons, outward), tris (the same surface in triangles).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<V3>,
    pub faces: Vec<Vec<usize>>,
    pub tris: Vec<[usize; 3]>,
}
impl Mesh {
    pub fn to_json(&self) -> J {
        json!({
            "points": self.points.iter().map(|p| json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])).collect::<Vec<_>>(),
            "faces": self.faces,
            "tris": self.tris,
        })
    }
}
fn mesh_of(points: Vec<V3>, faces: Vec<Vec<usize>>, face_tris: Vec<Option<Vec<[usize; 3]>>>) -> Mesh {
    let mut tris = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        let list: Vec<[usize; 3]> = match face_tris.get(i).and_then(|x| x.clone()) {
            Some(l) => l,
            None if f.len() == 3 => vec![[0, 1, 2]],
            None => vec![[0, 1, 2], [0, 2, 3]],
        };
        for t in list {
            // a face index outside the face is not a mesh: skip rather than index
            if let (Some(a), Some(b), Some(c)) = (f.get(t[0]), f.get(t[1]), f.get(t[2])) {
                tris.push([*a, *b, *c]);
            }
        }
    }
    Mesh { points, faces, tris }
}
/// `meshVolume(mesh)`
pub fn mesh_volume(mesh: &Mesh) -> f64 {
    let p = |i: usize| mesh.points.get(i).copied().unwrap_or([f64::NAN; 3]);
    mesh.tris.iter().fold(0.0, |v, t| v + dot(p(t[0]), cross(p(t[1]), p(t[2])))) / 6.0
}

/// The profile fields of a `span` solid.
#[derive(Clone, Debug)]
pub struct ProfileSpec {
    pub shape: String,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub profile: Vec<V2>,
}
/// `profileOf(spec)`: a profile as [across, up] points, counter-clockwise; `None` when it has no area or crosses itself
pub fn profile_of(spec: &ProfileSpec) -> Option<Vec<V2>> {
    let mut pts: Vec<V2> = if spec.shape == "round" {
        (0..24)
            .map(|i| {
                [spec.radius * (i as f64 * std::f64::consts::PI / 12.0).cos(), spec.radius * (i as f64 * std::f64::consts::PI / 12.0).sin()]
            })
            .collect()
    } else if spec.shape == "outline" {
        spec.profile.clone()
    } else {
        let (w, h) = (spec.width / 2.0, spec.height / 2.0);
        vec![[-w, -h], [w, -h], [w, h], [-w, h]]
    };
    if (spec.shape == "rect" && !(spec.width > 0.01 && spec.height > 0.01)) || (spec.shape == "round" && !(spec.radius > 0.01)) {
        return None;
    }
    let a = area2(&pts);
    if !(a.abs() > 1.0) {
        return None;
    }
    let n = pts.len();
    for i in 0..n {
        for j in (i + 2)..n {
            if segs_cross(pts[i], pts[i + 1], pts[j], pts[(j + 1) % n]) {
                return None;
            }
        }
    }
    if a < 0.0 {
        pts.reverse();
    }
    Some(pts)
}
/// The frame of a bar: along, right, up.
#[derive(Clone, Copy, Debug)]
pub struct BarFrame {
    pub u: V3,
    pub right: V3,
    pub up: V3,
}
/// `barFrame(a, b, roll, toward)`: up stays as near world up as it can; an upright bar turns its top toward `toward`
pub fn bar_frame(a: V3, b: V3, roll: f64, toward: &str) -> BarFrame {
    let u = unit(sub(b, a));
    let rf: V3 = if u[2].abs() > 0.9999 { if toward == "y" { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] } } else { [0.0, 0.0, 1.0] };
    let up0 = unit(sub(rf, mul(u, dot(rf, u))));
    let r0 = cross(u, up0);
    let (c, s) = ((roll * D2R).cos(), (roll * D2R).sin());
    BarFrame { u, right: add(mul(r0, c), mul(up0, s)), up: add(mul(up0, c), mul(r0, -s)) }
}
/// The fields of a `span` solid beyond its profile.
#[derive(Clone, Debug)]
pub struct SpanSpec {
    pub profile: ProfileSpec,
    pub start: f64,
    pub end: f64,
    pub roll: f64,
    pub toward: String,
    pub name: String,
}
/// `spanMesh(a, b, spec)`: a bar from point a to point b → (mesh, length)
pub fn span_mesh(a: V3, b: V3, spec: &SpanSpec) -> Result<(Mesh, f64), FamErr> {
    let d = len(sub(b, a));
    if d < TOL {
        return fail("fam.err.pts.short", &spec.name);
    }
    if d - spec.start - spec.end < TOL {
        return fail("fam.err.pts.short", &spec.name);
    }
    let Some(prof) = profile_of(&spec.profile) else { return fail("fam.err.flat", &spec.name) };
    let f = bar_frame(a, b, spec.roll, &spec.toward);
    let n = prof.len();
    let s = add(a, mul(f.u, spec.start));
    let e = sub(b, mul(f.u, spec.end));
    let at = |o: V3| -> Vec<V3> { prof.iter().map(|p| add(o, add(mul(f.right, p[0]), mul(f.up, p[1])))).collect() };
    let mut points = at(s);
    points.extend(at(e));
    let cap = ear_clip(&prof);
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut tris: Vec<Option<Vec<[usize; 3]>>> = Vec::new();
    faces.push((0..n).collect());
    tris.push(Some(cap.clone()));
    faces.push((0..n).map(|i| n + (n - 1 - i)).collect());
    tris.push(Some(cap.iter().map(|t| [n - 1 - t[0], n - 1 - t[2], n - 1 - t[1]]).collect()));
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, n + i, n + j, j]);
        tris.push(None);
    }
    Ok((mesh_of(points, faces, tris), len(sub(e, s))))
}
/// The fields of a `panel` solid.
#[derive(Clone, Debug)]
pub struct PanelSpec {
    pub thickness: f64,
    pub side: String,
    pub name: String,
}
/// What `panel_mesh` makes: the mesh, the surface area and the diagonal a warped four-corner panel is split on (`1-3` / `2-4`).
#[derive(Clone, Debug)]
pub struct Panel {
    pub mesh: Mesh,
    pub area: f64,
    pub split: Option<&'static str>,
}
/// `panelMesh(Q, spec)`: a panel through three or four corners
pub fn panel_mesh(q: &[V3], spec: &PanelSpec) -> Result<Panel, FamErr> {
    let n = q.len();
    if !(spec.thickness > 0.01) {
        return fail("fam.err.flat", &spec.name);
    }
    if n != 3 && n != 4 {
        return fail("fam.err.pts.line", &spec.name);
    }
    let triples: Vec<[usize; 3]> = if n == 3 { vec![[0, 1, 2]] } else { vec![[0, 1, 2], [0, 2, 3], [0, 1, 3], [1, 2, 3]] };
    let mut best = [0.0; 3];
    for t in &triples {
        let c = cross(sub(q[t[1]], q[t[0]]), sub(q[t[2]], q[t[0]]));
        if len(c) > len(best) {
            best = c;
        }
    }
    if len(best) < 100.0 {
        return fail("fam.err.pts.line", &spec.name);
    }
    let mut sum = [0.0; 3];
    for (i, p) in q.iter().enumerate() {
        sum = add(sum, cross(sub(*p, q[0]), sub(q[(i + 1) % n], q[0])));
    }
    let nrm = unit(if len(sum) > len(best) * 0.01 { sum } else { best });
    let mut split: Option<&'static str> = None;
    let mut surface: Vec<[usize; 3]> = vec![[0, 1, 2]];
    let mut flat = true;
    if n == 4 {
        let c0 = mul(q.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / 4.0);
        flat = q.iter().all(|p| dot(sub(*p, c0), nrm).abs() <= TOL);
    }
    let ax = unit(cross(if nrm[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, nrm));
    let ay = cross(nrm, ax);
    let flat2: Vec<V2> = q.iter().map(|p| [dot(sub(*p, q[0]), ax), dot(sub(*p, q[0]), ay)]).collect();
    if n == 4 {
        if segs_cross(flat2[0], flat2[1], flat2[2], flat2[3]) || segs_cross(flat2[1], flat2[2], flat2[3], flat2[0]) {
            return fail("fam.err.pts.cross", &spec.name);
        }
        if flat {
            surface = ear_clip(&flat2);
        } else {
            split = Some(if len(sub(q[2], q[0])) <= len(sub(q[3], q[1])) { "1-3" } else { "2-4" });
            surface = if split == Some("1-3") { vec![[0, 1, 2], [0, 2, 3]] } else { vec![[0, 1, 3], [1, 2, 3]] };
        }
    }
    let area = surface.iter().fold(0.0, |s, t| s + len(cross(sub(q[t[1]], q[t[0]]), sub(q[t[2]], q[t[0]]))) / 2.0);
    let off = mul(nrm, spec.thickness);
    let base: Vec<V3> = if spec.side == "back" {
        q.iter().map(|p| sub(*p, off)).collect()
    } else if spec.side == "middle" {
        q.iter().map(|p| sub(*p, mul(off, 0.5))).collect()
    } else {
        q.to_vec()
    };
    let mut points = base.clone();
    points.extend(base.iter().map(|p| add(*p, off)));
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut tris: Vec<Option<Vec<[usize; 3]>>> = Vec::new();
    if split.is_none() && n == 4 {
        faces.push([0, 1, 2, 3].iter().map(|i| n + i).collect());
        tris.push(Some(surface.clone()));
        faces.push(vec![3, 2, 1, 0]);
        tris.push(Some(surface.iter().map(|t| [3 - t[0], 3 - t[2], 3 - t[1]]).collect()));
    } else {
        for t in &surface {
            faces.push(t.iter().map(|i| n + i).collect());
            tris.push(None);
            faces.push(vec![t[0], t[2], t[1]]);
            tris.push(None);
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, j, n + j, n + i]);
        tris.push(None);
    }
    Ok(Panel { mesh: mesh_of(points, faces, tris), area, split })
}
/// `hull2(points)`: the plan outline of a mesh: the convex hull of its points seen from above
pub fn hull2(points: &[V3]) -> Vec<V2> {
    let mut seen: Vec<((i64, i64), V2)> = Vec::new();
    for p in points {
        let key = ((js::round(p[0] * 10.0)) as i64, (js::round(p[1] * 10.0)) as i64);
        match seen.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = [p[0], p[1]],
            None => seen.push((key, [p[0], p[1]])),
        }
    }
    let mut pp: Vec<V2> = seen.into_iter().map(|(_, v)| v).collect();
    pp.sort_by(|a, b| js::num_cmp(a[0], b[0]).then(js::num_cmp(a[1], b[1])));
    if pp.len() < 3 {
        return pp;
    }
    let half = |list: &[V2]| -> Vec<V2> {
        let mut h: Vec<V2> = Vec::new();
        for p in list {
            while h.len() > 1 && side2(h[h.len() - 2], h[h.len() - 1], *p) <= 1e-6 {
                h.pop();
            }
            h.push(*p);
        }
        h.pop();
        h
    };
    let mut rev = pp.clone();
    rev.reverse();
    let mut out = half(&pp);
    out.extend(half(&rev));
    out
}
