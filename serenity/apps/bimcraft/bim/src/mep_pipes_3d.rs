//! mep/pipes-3d.js (BimCraft 0.17.0, FX.1078): the geometry of drawing and editing pipe and duct runs in the 3D view. DOM-free. A run is the
//! same object the plan tool makes: points `[x, y, z]` in its level's plan mm (z above the level); nothing here writes the model.
//!
//! `ray_z`, `ray_line_param`, `ray_height` (where a pointer ray meets a plane, a line, a vertical line), `land_points`, `riser_points`,
//! `preview` (the legs a click would add), `move_vertex`, `leg_kind`, `slide_dir`, `slide_leg` (a leg moved keeping its neighbours square),
//! `release_ends` (an end fixed to a port is let go when its point moved off it), `pick_nearest` and `nearest_on_polyline` (the candidate or the
//! point of a polyline nearest the pointer on screen). A ray is `{ o, d }` (mm, z up).

#![allow(clippy::arithmetic_side_effects)]

use crate::js;

pub type V3 = [f64; 3];

/// A pointer ray: origin and direction.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub o: V3,
    pub d: V3,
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
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> Option<V3> {
    let l = len(a);
    if l > 1e-9 { Some(mul(a, 1.0 / l)) } else { None }
}
fn finite(v: &[V3]) -> bool {
    v.iter().all(|a| a.iter().all(|x| x.is_finite()))
}
fn r3(q: V3) -> V3 {
    let f = |x: f64| js::round(x * 1000.0) / 1000.0;
    [f(q[0]), f(q[1]), f(q[2])]
}

/// `rayZ(ray, z)`: where a pointer ray meets the plane at height z.
pub fn ray_z(ray: &Ray, z: f64) -> Option<[f64; 2]> {
    let (o, d) = (ray.o, ray.d);
    let l = len(d);
    if !finite(&[o, d]) || d[2].abs() / (if l == 0.0 || l.is_nan() { 1.0 } else { l }) < 0.05 {
        return None; // looking along the plane
    }
    let s = (z - o[2]) / d[2];
    if !(s > 0.0) {
        return None;
    }
    Some([o[0] + d[0] * s, o[1] + d[1] * s])
}

/// `rayLineParam(ray, p, dir)`: the parameter t along the line p + t·dir (dir a unit vector) that is nearest the ray; None when they run parallel.
pub fn ray_line_param(ray: &Ray, p: V3, dir: V3) -> Option<f64> {
    let (o, d) = (ray.o, ray.d);
    if !finite(&[o, d, p, dir]) {
        return None;
    }
    let w = sub(o, p);
    let (a, b, e, f) = (dot(d, d), dot(d, dir), dot(dir, w), dot(d, w));
    let den = a - b * b;
    if !(den > 1e-9 * a) || !(a > 0.0) {
        return None;
    }
    Some((a * e - b * f) / den)
}

/// `rayHeight(ray, x, y)`: the height on the vertical line at (x, y) nearest the ray.
pub fn ray_height(ray: &Ray, x: f64, y: f64) -> Option<f64> {
    ray_line_param(ray, [x, y, 0.0], [0.0, 0.0, 1.0])
}

/// `landPoints(pts, at)`: the points that put a run's end on `at` (a port, another run): a corner at the last height, then the vertical leg the
/// plan tool adds.
pub fn land_points(pts: &[V3], at: V3) -> Vec<V3> {
    let Some(last) = pts.last() else {
        return vec![at];
    };
    let q = at;
    let mut out = Vec::new();
    let h = js::hypot3(q[0] - last[0], q[1] - last[1], 0.0);
    if h > 1.0 {
        if (last[2] - q[2]).abs() > 1.0 {
            out.push([q[0], q[1], last[2]]);
        }
        out.push(q);
    } else if (last[2] - q[2]).abs() > 1.0 {
        out.push(q);
    }
    out
}

/// `riserPoints(pts, z)`: a vertical leg at the last point up or down to z.
pub fn riser_points(pts: &[V3], z: f64) -> Vec<V3> {
    match pts.last() {
        Some(last) if z.is_finite() && (last[2] - z).abs() > 1.0 => vec![[last[0], last[1], z]],
        _ => Vec::new(),
    }
}

/// What a click would add: `Corner([x, y])` (a horizontal leg at the last height), `Riser(z)`, `Land([x, y, z])`.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    Corner([f64; 2]),
    Riser(f64),
    Land(V3),
}

/// `preview(pts, mode, target)`: the legs a click would add, for the overlay.
pub fn preview(pts: &[V3], target: Option<Target>) -> Vec<[V3; 2]> {
    let (Some(last), Some(t)) = (pts.last(), target) else {
        return Vec::new();
    };
    let added: Vec<V3> = match t {
        Target::Corner(c) => vec![[c[0], c[1], last[2]]],
        Target::Riser(z) => riser_points(pts, z),
        Target::Land(q) => land_points(pts, q),
    };
    let mut legs = Vec::new();
    let mut p = *last;
    for q in added {
        legs.push([p, q]);
        p = q;
    }
    legs
}

/// `moveVertex(pts, i, to)`: a corner or end moved (a copy).
pub fn move_vertex(pts: &[V3], i: usize, to: V3) -> Vec<V3> {
    let mut out = pts.to_vec();
    if let Some(p) = out.get_mut(i) {
        *p = to;
    }
    out
}

/// `legKind(pts, i)`: 'vertical', 'horizontal' or 'sloped'.
pub fn leg_kind(pts: &[V3], i: usize) -> &'static str {
    let (Some(a), Some(b)) = (pts.get(i), pts.get(i + 1)) else {
        return "horizontal";
    };
    let h = js::hypot3(b[0] - a[0], b[1] - a[1], 0.0);
    let v = (b[2] - a[2]).abs();
    if h < 0.5 {
        "vertical"
    } else if v < 0.5 {
        "horizontal"
    } else {
        "sloped"
    }
}

fn dir_of(a: V3, b: V3) -> Option<V3> {
    unit(sub(b, a))
}
fn parallel(u: V3, v: V3) -> bool {
    len(cross(u, v)) < 0.05
}

/// `slideDir(pts, i)`: the direction leg i slides in: the neighbours' own direction when they agree (so they only get longer or shorter and stay
/// square to it), else across the leg in the horizontal plane; a vertical leg with no neighbour to follow goes None (free drag).
pub fn slide_dir(pts: &[V3], i: usize) -> Option<V3> {
    let u = dir_of(*pts.get(i)?, *pts.get(i + 1)?)?;
    let mut nb: Vec<V3> = Vec::new();
    if i > 0 {
        if let Some(a) = dir_of(*pts.get(i - 1)?, *pts.get(i)?) {
            if !parallel(a, u) {
                nb.push(a);
            }
        }
    }
    if i + 2 < pts.len() {
        if let Some(b) = dir_of(*pts.get(i + 1)?, *pts.get(i + 2)?) {
            if !parallel(b, u) {
                nb.push(b);
            }
        }
    }
    let has_nb = usize::from(i > 0) + usize::from(i + 2 < pts.len());
    if !nb.is_empty() && nb.len() == has_nb && (nb.len() == 1 || parallel(nb[0], nb[1])) {
        return Some(nb[0]);
    }
    if js::hypot3(u[0], u[1], 0.0) > 0.05 {
        return unit([-u[1], u[0], 0.0]);
    }
    None
}

/// `slideLeg(pts, i, dir, t)`: leg i (its two corners) moved t along dir (a copy, to the thousandth).
pub fn slide_leg(pts: &[V3], i: usize, dir: V3, t: f64) -> Vec<V3> {
    let mut out = pts.to_vec();
    let v = mul(dir, t);
    for k in [i, i + 1] {
        if let Some(p) = out.get_mut(k) {
            *p = add(*p, v);
        }
    }
    out.into_iter().map(r3).collect()
}

/// `releaseEnds(ends, pts, old, tol)`: ends `[start, end]` (each a fixed port or None): the end whose corner left its port is let go. Returns
/// `(ends, released)`. A list too short to hold the end's point leaves that end as it is.
pub fn release_ends<T: Clone>(ends: Option<&[Option<T>; 2]>, pts: &[V3], old: &[V3], tol: f64) -> ([Option<T>; 2], Vec<usize>) {
    let mut out: [Option<T>; 2] = ends.cloned().unwrap_or([None, None]);
    let mut released = Vec::new();
    for k in 0..2 {
        if out[k].is_none() {
            continue;
        }
        let i = if k == 1 { pts.len().saturating_sub(1) } else { 0 };
        if let (Some(p), Some(o)) = (pts.get(i), old.get(i)) {
            if len(sub(*p, *o)) > tol {
                out[k] = None;
                released.push(k);
            }
        }
    }
    (out, released)
}

/// `pickNearest(cands, project, px, tol)`: the candidate whose screen point is nearest (page px) within tol: `(index, d)`.
pub fn pick_nearest(cands: &[V3], project: &dyn Fn(V3) -> Option<[f64; 2]>, px: [f64; 2], tol: f64) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (i, c) in cands.iter().enumerate() {
        let Some(s) = project(*c) else {
            continue;
        };
        let d = js::hypot3(s[0] - px[0], s[1] - px[1], 0.0);
        if d <= tol && best.is_none_or(|b| d < b.1) {
            best = Some((i, d));
        }
    }
    best
}

/// What `nearestOnPolyline` finds: `d` the screen distance, `i` the leg, `a` how far along it (0 to 1), `p` the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnPolyline {
    pub d: f64,
    pub i: usize,
    pub a: f64,
    pub p: V3,
}

/// `nearestOnPolyline(pl, project, px, tol)`: the nearest point of a 3D polyline to the pointer on screen.
pub fn nearest_on_polyline(pl: &[V3], project: &dyn Fn(V3) -> Option<[f64; 2]>, px: [f64; 2], tol: f64) -> Option<OnPolyline> {
    let mut best: Option<OnPolyline> = None;
    for i in 0..pl.len().saturating_sub(1) {
        let (Some(a), Some(b)) = (project(pl[i]), project(pl[i + 1])) else {
            continue;
        };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let k = if l2 != 0.0 { js::max(0.0, js::min(1.0, ((px[0] - a[0]) * dx + (px[1] - a[1]) * dy) / l2)) } else { 0.0 };
        let d = js::hypot3(a[0] + dx * k - px[0], a[1] + dy * k - px[1], 0.0);
        if d <= tol && best.is_none_or(|x| d < x.d) {
            best = Some(OnPolyline { d, i, a: k, p: add(pl[i], mul(sub(pl[i + 1], pl[i]), k)) });
        }
    }
    best
}
