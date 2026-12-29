//! family-loft.js (MW.1735, the JavaScript 0.17.0 `app/family-loft.js`): a loft, a solid through two or more drawn sections that
//! follows a guide path. No DOM, no IFC.
//!
//! A section is `{ at: 0…1 along the guide, profile: [[u, v]…] }` in its own plane, square to the guide there; the guide passes
//! through the plane's (0, 0). The outlines are turned one way round, started at matching places and given points at the same
//! fractions of their length. They are carried along the guide on frames that turn only as much as the guide does. `smooth`: the
//! guide is rounded through its points and the shape runs roundly through every section; else straight runs with mitred corners.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Value as J, json};

use crate::family_model::FamErr;
use crate::family_points::{Mesh, V3, cross, dot, ear_clip, mesh_volume, unit};
use crate::js;
use crate::jsv::{get, num, truthy};

pub const MIN_SECTIONS: usize = 2;
pub const MAX_SECTIONS: usize = 12;
pub const MIN_OUTLINE: usize = 3;
pub const MAX_OUTLINE: usize = 64;
pub const MIN_PATH: usize = 2;
pub const MAX_PATH: usize = 32;
const GUIDE_STEPS: usize = 12;
const BLEND_STEPS: usize = 8;
type V2 = [f64; 2];

fn fail<T>(key: &str, name: &str, n: Option<usize>) -> Result<T, FamErr> {
    let mut f = json!({ "name": name });
    if let (Some(n), Some(o)) = (n, f.as_object_mut()) {
        o.insert("n".into(), json!(n));
    }
    Err(FamErr { key: key.into(), fill: f })
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
/// `x || 1`
fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

fn area2(p: &[V2]) -> f64 {
    let n = p.len();
    p.iter().enumerate().fold(0.0, |a, (i, q)| {
        let r = p[(i + 1) % n];
        a + q[0] * r[1] - r[0] * q[1]
    }) / 2.0
}
fn side(a: V2, b: V2, c: V2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn on_seg(a: V2, b: V2, p: V2) -> bool {
    side(a, b, p).abs() < 1e-7
        && p[0] >= a[0].min(b[0]) - 1e-9
        && p[0] <= a[0].max(b[0]) + 1e-9
        && p[1] >= a[1].min(b[1]) - 1e-9
        && p[1] <= a[1].max(b[1]) + 1e-9
}
/// Does a closed outline cross or touch itself?
fn self_crosses(p: &[V2]) -> bool {
    let n = p.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b, c, d) = (p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]);
            if (a[0] - c[0]).hypot(a[1] - c[1]) < 1e-6 {
                return true;
            }
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if side(a, b, c) * side(a, b, d) < -1e-9 && side(c, d, a) * side(c, d, b) < -1e-9 {
                return true;
            }
            if on_seg(a, b, c) || on_seg(a, b, d) || on_seg(c, d, a) || on_seg(c, d, b) {
                return true;
            }
        }
    }
    false
}
fn centroid(p: &[V2]) -> V2 {
    let a = area2(p);
    let (mut x, mut y) = (0.0, 0.0);
    for (i, q) in p.iter().enumerate() {
        let r = p[(i + 1) % p.len()];
        let k = q[0] * r[1] - r[0] * q[1];
        x += (q[0] + r[0]) * k;
        y += (q[1] + r[1]) * k;
    }
    [x / (6.0 * a), y / (6.0 * a)]
}
fn fmod1(f: f64) -> f64 {
    ((f % 1.0) + 1.0) % 1.0
}
/// An outline as a function of the fraction of its length, from its first point (moved on by `d`).
struct Ring {
    pts: Vec<V2>,
    acc: Vec<f64>,
    total: f64,
    fr0: Vec<f64>,
    centre: V2,
    radius: f64,
    d: f64,
}
impl Ring {
    fn new(pts: Vec<V2>) -> Ring {
        let n = pts.len();
        let mut acc = vec![0.0];
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            acc.push(acc[i] + (b[0] - a[0]).hypot(b[1] - a[1]));
        }
        let total = acc[n];
        let fr0 = acc[..n].iter().map(|s| s / total).collect();
        Ring { pts, acc, total, fr0, centre: [0.0; 2], radius: 0.0, d: 0.0 }
    }
    fn at(&self, f: f64) -> V2 {
        let f = f + self.d;
        let n = self.pts.len();
        let s = fmod1(f) * self.total;
        let mut i = 0;
        while i < n - 1 && self.acc[i + 1] <= s {
            i += 1;
        }
        let (a, b) = (self.pts[i], self.pts[(i + 1) % n]);
        let k = (s - self.acc[i]) / or1(self.acc[i + 1] - self.acc[i]);
        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
    }
    fn fr(&self) -> Vec<f64> {
        self.fr0.iter().map(|f| fmod1(f - self.d)).collect()
    }
}
/// `bestShift(a, b)`: the shift (a fraction of the length) that lays outline b on outline a (already placed) with the least turning
fn best_shift(a: &Ring, b: &Ring) -> f64 {
    let n = 96usize;
    let (ca, cb, ra, rb) = (a.centre, b.centre, a.radius, b.radius);
    let aa: Vec<V2> = (0..n)
        .map(|i| {
            let p = a.at(i as f64 / n as f64);
            [(p[0] - ca[0]) / ra, (p[1] - ca[1]) / ra]
        })
        .collect();
    let cost = |d: f64| {
        aa.iter().enumerate().fold(0.0, |s, (i, p)| {
            let q = b.at(i as f64 / n as f64 + d);
            s + (p[0] - (q[0] - cb[0]) / rb).powi(2) + (p[1] - (q[1] - cb[1]) / rb).powi(2)
        })
    };
    let mut corners = Vec::new();
    for fa in a.fr() {
        for fb in b.fr() {
            corners.push(fmod1(fb - fa));
        }
    }
    let (mut best, mut bc) = (0.0, f64::INFINITY);
    let step = std::cmp::max(1, corners.len() / 600);
    let mut i = 0;
    while i < corners.len() {
        let c = cost(corners[i]);
        if c < bc - 1e-9 {
            bc = c;
            best = corners[i];
        }
        i += step;
    }
    for i in 0..180 {
        let c = cost(i as f64 / 180.0);
        if c < bc * 0.98 - 1e-9 {
            bc = c;
            best = i as f64 / 180.0;
        }
    }
    best
}
/// Every section's outline as the same number of matching points, or why not.
fn matched(sections: &[Section], name: &str, aligned: bool) -> Result<Vec<Vec<V2>>, FamErr> {
    let mut rings: Vec<Ring> = Vec::new();
    for (k, sec) in sections.iter().enumerate() {
        let mut p: Vec<V2> = sec.profile.clone();
        if p.len() < MIN_OUTLINE || p.len() > MAX_OUTLINE {
            return fail("fam.err.loft.outline", name, Some(k + 1));
        }
        if !(area2(&p).abs() > 1.0) || self_crosses(&p) {
            return fail("fam.err.loft.cross", name, Some(k + 1));
        }
        if area2(&p) < 0.0 {
            let first = p[0];
            let mut rest: Vec<V2> = p[1..].to_vec();
            rest.reverse();
            p = std::iter::once(first).chain(rest).collect();
        }
        let c = centroid(&p);
        let mut r = Ring::new(p);
        r.centre = c;
        r.radius = area2(&r.pts).abs().sqrt();
        let shift = if k > 0 && !aligned { best_shift(&rings[k - 1], &r) } else { 0.0 };
        r.d = shift;
        rings.push(r);
    }
    if aligned && rings.iter().all(|r| r.pts.len() == rings[0].pts.len()) {
        return Ok(rings.into_iter().map(|r| r.pts).collect());
    }
    let mut fr: Vec<f64> = rings.iter().flat_map(|r| r.fr()).collect();
    fr.sort_by(|a, b| js::num_cmp(*a, *b));
    let mut all: Vec<f64> = Vec::new();
    for f in fr {
        if all.is_empty() || f - all[all.len() - 1] > 1e-5 {
            all.push(f);
        }
    }
    if all.len() > 1 && 1.0 - all[all.len() - 1] + all[0] <= 1e-5 {
        all.pop();
    }
    Ok(rings.iter().map(|r| all.iter().map(|f| r.at(*f)).collect()).collect())
}

struct Guide {
    pts: Vec<V3>,
    acc: Vec<f64>,
    total: f64,
    t: Option<Vec<V3>>,
}
/// `guideLine(path, smooth)`: the guide as a fine polyline with its length at each point
fn guide_line(path: &[V3], smooth: bool) -> Guide {
    let mut pts: Vec<V3> = path.to_vec();
    let rounded = smooth && path.len() > 2;
    if rounded {
        let n = path.len();
        let mut pp = vec![sub(mul(path[0], 2.0), path[1])];
        pp.extend_from_slice(path);
        pp.push(sub(mul(path[n - 1], 2.0), path[n - 2]));
        pts = vec![path[0]];
        let lerp = |a: V3, b: V3, ta: f64, tb: f64, t: f64| add(mul(a, (tb - t) / (tb - ta)), mul(b, (t - ta) / (tb - ta)));
        for i in 1..n {
            let (p0, p1, p2, p3) = (pp[i - 1], pp[i], pp[i + 1], pp[i + 2]);
            let t1 = or1(len(sub(p1, p0)).sqrt());
            let t2 = t1 + or1(len(sub(p2, p1)).sqrt());
            let t3 = t2 + or1(len(sub(p3, p2)).sqrt());
            let steps = GUIDE_STEPS * 2;
            for s in 1..=steps {
                let t = t1 + (t2 - t1) * s as f64 / steps as f64;
                let a1 = lerp(p0, p1, 0.0, t1, t);
                let a2 = lerp(p1, p2, t1, t2, t);
                let a3 = lerp(p2, p3, t2, t3, t);
                let b1 = lerp(a1, a2, 0.0, t2, t);
                let b2 = lerp(a2, a3, t1, t3, t);
                pts.push(if s == steps { p2 } else { lerp(b1, b2, t1, t2, t) });
            }
        }
    }
    let mut acc = vec![0.0];
    for i in 1..pts.len() {
        acc.push(acc[i - 1] + len(sub(pts[i], pts[i - 1])));
    }
    if !rounded {
        let total = acc[pts.len() - 1];
        return Guide { pts, acc, total, t: None };
    }
    let dir = |i: usize| unit(sub(pts[i + 1], pts[i]));
    let n = pts.len() - 1;
    let t: Vec<V3> = (0..pts.len())
        .map(|i| {
            unit(if i == 0 {
                sub(mul(dir(0), 1.5), mul(dir(1), 0.5))
            } else if i == n {
                sub(mul(dir(n - 1), 1.5), mul(dir(n - 2), 0.5))
            } else {
                add(dir(i - 1), dir(i))
            })
        })
        .collect();
    let total = acc[n];
    Guide { pts, acc, total, t: Some(t) }
}
struct At {
    p: V3,
    a: V3,
    b: V3,
}
/// `guideAt(g, s)`: the point and the runs before and after it at length s
fn guide_at(g: &Guide, s: f64) -> At {
    let eps = 1e-6 * g.total;
    let dir = |i: usize| unit(sub(g.pts[i + 1], g.pts[i]));
    let last = g.pts.len() - 2;
    let mut i = 0;
    while i < last && g.acc[i + 1] < s - eps {
        i += 1;
    }
    let k = js::min(1.0, js::max(0.0, (s - g.acc[i]) / (g.acc[i + 1] - g.acc[i])));
    let p = add(g.pts[i], mul(sub(g.pts[i + 1], g.pts[i]), k));
    if let Some(t) = &g.t {
        let d = unit(add(mul(t[i], 1.0 - k), mul(t[i + 1], k)));
        return At { p, a: d, b: d };
    }
    if i < last && (s - g.acc[i + 1]).abs() <= eps {
        return At { p, a: dir(i), b: dir(i + 1) };
    }
    At { p, a: dir(i), b: dir(i) }
}
#[derive(Clone, Copy)]
struct Frame {
    right: V3,
    up: V3,
}
/// A frame turned by the smallest rotation that takes direction a to direction b.
fn turn(f: Frame, a: V3, b: V3) -> Frame {
    let axis = cross(a, b);
    let s = len(axis);
    let c = dot(a, b);
    if s < 1e-12 {
        return f;
    }
    let k = mul(axis, 1.0 / s);
    let rot = |v: V3| add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - c)));
    Frame { right: rot(f.right), up: rot(f.up) }
}
/// The first frame: upright guide → u = x, v = y; level guide → v = up, u to the right looking along it.
fn first_frame(t: V3) -> Frame {
    if t[2].abs() >= 0.7 {
        return turn(Frame { right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0] }, [0.0, 0.0, if t[2] < 0.0 { -1.0 } else { 1.0 }], t);
    }
    let up = unit(sub([0.0, 0.0, 1.0], mul(t, t[2])));
    Frame { up, right: cross(t, up) }
}
/// The outline at fraction t of the guide: straight between two sections, or (smooth, three or more) a rounded run through all.
fn blend(at: &[f64], outlines: &[Vec<V2>], t: f64, smooth: bool) -> Vec<V2> {
    let n = at.len();
    let mut i = 0;
    while n >= 2 && i < n - 2 && at[i + 1] < t {
        i += 1;
    }
    let h = at[i + 1] - at[i];
    let k = (t - at[i]) / h;
    let (a, b) = (&outlines[i], &outlines[i + 1]);
    if !smooth || n < 3 {
        return a.iter().enumerate().map(|(j, p)| [p[0] + (b[j][0] - p[0]) * k, p[1] + (b[j][1] - p[1]) * k]).collect();
    }
    let (k2, k3) = (k * k, k * k * k);
    let (h00, h10, h01, h11) = (2.0 * k3 - 3.0 * k2 + 1.0, k3 - 2.0 * k2 + k, -2.0 * k3 + 3.0 * k2, k3 - k2);
    let slope = |m: usize, j: usize, c: usize| {
        let lo = m.saturating_sub(1);
        let hi = std::cmp::min(n - 1, m + 1);
        (outlines[hi][j][c] - outlines[lo][j][c]) / (at[hi] - at[lo])
    };
    a.iter()
        .enumerate()
        .map(|(j, p)| {
            let f = |c: usize| h00 * p[c] + h10 * h * slope(i, j, c) + h01 * b[j][c] + h11 * h * slope(i + 1, j, c);
            [f(0), f(1)]
        })
        .collect()
}

/// A section: its place along the guide (0…1) and its outline.
#[derive(Clone, Debug)]
pub struct Section {
    pub at: f64,
    pub profile: Vec<V2>,
}
/// The input of `loft_mesh`.
#[derive(Clone, Debug)]
pub struct LoftSpec {
    pub sections: Vec<Section>,
    pub path: Vec<V3>,
    pub smooth: bool,
    pub name: String,
    pub aligned: bool,
}
/// The loft's mesh and the point indices of its first and last ring.
#[derive(Clone, Debug)]
pub struct Loft {
    pub mesh: Mesh,
    pub ends: [Vec<usize>; 2],
}

/// `loftMesh({ sections, path, smooth, name, aligned })`
pub fn loft_mesh(spec: &LoftSpec) -> Result<Loft, FamErr> {
    let (sections, path, smooth, name) = (&spec.sections, &spec.path, spec.smooth, spec.name.as_str());
    if sections.len() < MIN_SECTIONS || sections.len() > MAX_SECTIONS {
        return fail("fam.err.loft.count", name, None);
    }
    if path.len() < MIN_PATH || path.len() > MAX_PATH {
        return fail("fam.err.loft.path", name, None);
    }
    let at: Vec<f64> = sections.iter().map(|s| s.at).collect();
    if at.iter().enumerate().any(|(i, a)| !(*a >= -1e-9 && *a <= 1.0 + 1e-9) || (i > 0 && !(a - at[i - 1] > 1e-4))) {
        return fail("fam.err.loft.order", name, None);
    }
    if path.iter().enumerate().any(|(i, p)| i > 0 && len(sub(*p, path[i - 1])) < 0.01) {
        return fail("fam.err.flat", name, None);
    }
    let outlines = matched(sections, name, spec.aligned)?;
    let g = guide_line(path, smooth);
    let s0 = at[0] * g.total;
    let s1 = at[at.len() - 1] * g.total;
    let mut stops: Vec<f64> = at.iter().map(|a| a * g.total).collect();
    stops.extend(g.acc.iter().filter(|s| **s > s0 && **s < s1));
    if smooth && sections.len() > 2 {
        for i in 0..at.len() - 1 {
            for k in 1..BLEND_STEPS {
                stops.push((at[i] + (at[i + 1] - at[i]) * k as f64 / BLEND_STEPS as f64) * g.total);
            }
        }
    }
    stops.sort_by(|a, b| js::num_cmp(*a, *b));
    let near = f64::max(1e-4, g.total * 1e-5);
    let mut list: Vec<f64> = Vec::new();
    for s in stops {
        if list.is_empty() || s - list[list.len() - 1] > near {
            list.push(s);
        }
    }
    let nl = list.len();
    list[nl - 1] = s1;
    let mut t = guide_at(&g, 0.0).b;
    let mut frame = first_frame(t);
    let mut carry = |to: V3, t: &mut V3, frame: &mut Frame| {
        *frame = turn(*frame, *t, to);
        *t = to;
    };
    let mut i = 1;
    while i + 1 < g.pts.len() && g.acc[i] < s0 - near {
        let to = match &g.t {
            Some(tt) => tt[i],
            None => unit(sub(g.pts[i + 1], g.pts[i])),
        };
        carry(to, &mut t, &mut frame);
        i += 1;
    }
    let m = outlines[0].len();
    let mut points: Vec<V3> = Vec::new();
    let mut centres: Vec<V3> = Vec::new();
    for r in 0..nl {
        let here = guide_at(&g, list[r]);
        let a = if r > 0 { here.a } else { here.b };
        let b = if r == nl - 1 { here.a } else { here.b };
        let bend = dot(a, b);
        if bend < -0.85 {
            return fail("fam.err.loft.bend", name, None);
        }
        let mid = unit(add(a, b));
        carry(mid, &mut t, &mut frame);
        let uv = blend(&at, &outlines, list[r] / g.total, smooth);
        if !(area2(&uv) > 0.5) {
            return fail("fam.err.loft.cross", name, Some(0));
        }
        let across = sub(b, a);
        let stretch = if len(across) > 1e-9 { 1.0 / ((1.0 + bend) / 2.0).sqrt() - 1.0 } else { 0.0 };
        let n1 = unit(across);
        for [u, v] in &uv {
            let mut o = add(mul(frame.right, *u), mul(frame.up, *v));
            if stretch != 0.0 && !stretch.is_nan() {
                o = add(o, mul(n1, dot(o, n1) * stretch));
            }
            points.push(add(here.p, o));
        }
        centres.push(here.p);
        if r > 0 {
            let run = unit(sub(centres[r], centres[r - 1]));
            for j in 0..m {
                if dot(sub(points[r * m + j], points[(r - 1) * m + j]), run) < -1e-6 {
                    return fail("fam.err.loft.bend", name, None);
                }
            }
        }
    }
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let last = (nl - 1) * m;
    for r in 0..nl - 1 {
        for j in 0..m {
            let k = (j + 1) % m;
            let q = [r * m + j, r * m + k, (r + 1) * m + k, (r + 1) * m + j];
            let (pa, pb, pc, pd) = (points[q[0]], points[q[1]], points[q[2]], points[q[3]]);
            let nrm = unit(cross(sub(pb, pa), sub(pc, pa)));
            tris.push([q[0], q[1], q[2]]);
            tris.push([q[0], q[2], q[3]]);
            if dot(sub(pd, pa), nrm).abs() < 1e-6 {
                faces.push(q.to_vec());
            } else {
                faces.push(vec![q[0], q[1], q[2]]);
                faces.push(vec![q[0], q[2], q[3]]);
            }
        }
    }
    let first: Vec<usize> = (0..m).collect();
    let end: Vec<usize> = first.iter().map(|j| last + j).collect();
    let cap0 = ear_clip(&blend(&at, &outlines, at[0], smooth));
    let cap1 = ear_clip(&blend(&at, &outlines, at[at.len() - 1], smooth));
    faces.push(first.iter().rev().copied().collect());
    for c in cap0 {
        tris.push([c[0], c[2], c[1]]);
    }
    faces.push(end.clone());
    for c in cap1 {
        tris.push([last + c[0], last + c[1], last + c[2]]);
    }
    let mut mesh = Mesh { points, faces, tris };
    if mesh_volume(&mesh) < 0.0 {
        mesh.tris = mesh.tris.iter().map(|x| [x[0], x[2], x[1]]).collect();
        mesh.faces = mesh.faces.iter().map(|f| f.iter().rev().copied().collect()).collect();
    }
    if !(mesh_volume(&mesh) > 1.0) {
        return fail("fam.err.flat", name, None);
    }
    Ok(Loft { mesh, ends: [first, end] })
}
/// `loftMesh` on the JavaScript's argument object `{ sections: [{ at, profile }], path: [[x, y, z]], smooth?, name?, aligned? }`
/// → `{ ok, mesh, ends }` / `{ ok: false, error: { key, fill } }`. A section or point that is not a list of numbers refuses as the
/// count / path / outline errors do.
pub fn loft_mesh_json(arg: &J) -> J {
    let name = crate::jsv::sval(get(arg, "name"));
    let err = |key: &str| json!({ "ok": false, "error": { "key": key, "fill": { "name": name } } });
    let secs = match get(arg, "sections").and_then(J::as_array) {
        Some(a) => a,
        None => return err("fam.err.loft.count"),
    };
    let pts_of = |v: &J| -> Option<Vec<V3>> {
        v.as_array()?
            .iter()
            .map(|p| {
                let p = p.as_array()?;
                Some([num(p.first()), num(p.get(1)), num(p.get(2))])
            })
            .collect()
    };
    let Some(path) = get(arg, "path").and_then(pts_of) else { return err("fam.err.loft.path") };
    let mut sections = Vec::new();
    for s in secs {
        let prof: Option<Vec<V2>> = get(s, "profile").and_then(J::as_array).map(|a| {
            a.iter()
                .map(|q| {
                    let q = q.as_array();
                    [num(q.and_then(|x| x.first())), num(q.and_then(|x| x.get(1)))]
                })
                .collect()
        });
        let Some(profile) = prof else { return err("fam.err.loft.outline") };
        sections.push(Section { at: num(get(s, "at")), profile });
    }
    let smooth = get(arg, "smooth").is_none_or(|v| truthy(Some(v)));
    let spec = LoftSpec { sections, path, smooth, name: name.clone(), aligned: truthy(get(arg, "aligned")) };
    match loft_mesh(&spec) {
        Ok(l) => json!({ "ok": true, "mesh": l.mesh.to_json(), "ends": [l.ends[0], l.ends[1]] }),
        Err(e) => json!({ "ok": false, "error": e.to_json() }),
    }
}
