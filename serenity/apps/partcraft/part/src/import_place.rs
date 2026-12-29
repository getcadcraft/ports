//! import-place.js (0.17.0) — an imported mesh put where it belongs: a rigid move `q = r·p + t` (`r` row by row) applied after
//! an import step's units and up axis. Also the sums behind "Place a scan": typed move and turn, three point pairs, a flat
//! area of a scan onto a plane. `fitPlane` / `eigen3` (refgeom.js) are here too, because `flatRegion` stands on them.

use crate::js;
use crate::vec::{self as v, V3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const IDENTITY: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
const LIMIT: f64 = 1e7;
const TOL: f64 = 1e-6;
const DEG: f64 = std::f64::consts::PI / 180.0;
const PLANE_SAMPLES: usize = 3000;

/// `{ r: [9], t: [3] }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub r: [f64; 9],
    pub t: V3,
}
impl Place {
    pub fn to_json(&self) -> Value {
        serde_json::json!({"r": self.r.iter().map(|x| crate::jv::num(*x)).collect::<Vec<_>>(), "t": self.t.iter().map(|x| crate::jv::num(*x)).collect::<Vec<_>>()})
    }
    /// The place as the JS reads its fields without checking (`p.r`, `p.t` numbers): None when the fields are not numbers.
    pub fn from_json(p: &Value) -> Option<Place> {
        let r = nums(p.get("r"), 9)?;
        let t = nums(p.get("t"), 3)?;
        let mut rr = [0.0; 9];
        rr.copy_from_slice(&r);
        Some(Place { r: rr, t: [t[0], t[1], t[2]] })
    }
}

fn nums(a: Option<&Value>, n: usize) -> Option<Vec<f64>> {
    let a = a?.as_array()?;
    if a.len() != n {
        return None;
    }
    a.iter().map(|x| x.as_f64().filter(|f| f.is_finite())).collect()
}

/// `noPlace()`.
pub fn no_place() -> Place {
    Place { r: IDENTITY, t: [0.0; 3] }
}
/// `isZero(p)`: no placement, or the identity.
pub fn is_zero(p: Option<&Place>) -> bool {
    match p {
        None => true,
        Some(p) => p.r.iter().zip(IDENTITY.iter()).all(|(a, b)| (a - b).abs() < 1e-12) && p.t.iter().all(|x| x.abs() < 1e-12),
    }
}

fn tidy(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        0.0
    } else if (x - 1.0).abs() < 1e-12 {
        1.0
    } else if (x + 1.0).abs() < 1e-12 {
        -1.0
    } else {
        x
    }
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul_s(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 { mul_s(a, 1.0 / l) } else { [0.0; 3] }
}

/// `turn(r, p)`: r·p (a point or a direction).
pub fn turn(r: &[f64; 9], p: V3) -> V3 {
    [r[0] * p[0] + r[1] * p[1] + r[2] * p[2], r[3] * p[0] + r[4] * p[1] + r[5] * p[2], r[6] * p[0] + r[7] * p[1] + r[8] * p[2]]
}
fn mat_mul(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut o = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            o[i * 3 + j] = a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j];
        }
    }
    o
}
/// `transpose(r)`.
pub fn transpose(r: &[f64; 9]) -> [f64; 9] {
    [r[0], r[3], r[6], r[1], r[4], r[7], r[2], r[5], r[8]]
}
fn det(r: &[f64; 9]) -> f64 {
    r[0] * (r[4] * r[8] - r[5] * r[7]) - r[1] * (r[3] * r[8] - r[5] * r[6]) + r[2] * (r[3] * r[7] - r[4] * r[6])
}
fn tidy9(r: [f64; 9]) -> [f64; 9] {
    r.map(tidy)
}

/// `cleanPlace(p)`: a placement from a file or a script; None when it is damaged or not a rigid move.
pub fn clean_place(p: &Value) -> Option<Place> {
    if !p.is_object() {
        return None;
    }
    let pl = Place::from_json(p)?;
    if pl.t.iter().any(|x| x.abs() > LIMIT) {
        return None;
    }
    let rr = mat_mul(&pl.r, &transpose(&pl.r));
    if rr.iter().zip(IDENTITY.iter()).any(|(a, b)| (a - b).abs() > TOL) || (det(&pl.r) - 1.0).abs() > TOL {
        return None;
    }
    Some(Place { r: tidy9(pl.r), t: pl.t.map(|x| if x.abs() < 1e-12 { 0.0 } else { x }) })
}

/// `point(place, p)`.
pub fn point(place: Option<&Place>, p: V3) -> V3 {
    match place {
        Some(pl) if !is_zero(Some(pl)) => add(turn(&pl.r, p), pl.t),
        _ => [p[0], p[1], p[2]],
    }
}
/// `direction(place, d)`.
pub fn direction(place: Option<&Place>, d: V3) -> V3 {
    match place {
        Some(pl) if !is_zero(Some(pl)) => turn(&pl.r, d),
        _ => [d[0], d[1], d[2]],
    }
}

/// `movePositions(P, place)`: positions moved in place (a no-op without a placement).
pub fn move_positions(p: &mut [f32], place: Option<&Place>) {
    let Some(pl) = place.filter(|x| !is_zero(Some(x))) else { return };
    let (r, t) = (pl.r, pl.t);
    for c in p.chunks_exact_mut(3) {
        let (x, y, z) = (f64::from(c[0]), f64::from(c[1]), f64::from(c[2]));
        c[0] = (r[0] * x + r[1] * y + r[2] * z + t[0]) as f32;
        c[1] = (r[3] * x + r[4] * y + r[5] * z + t[1]) as f32;
        c[2] = (r[6] * x + r[7] * y + r[8] * z + t[2]) as f32;
    }
}

/// `stepMaps(f, scale)`: the two maps (`at` for points, `dir` for directions) of an import step: its units, its up axis, then
/// its placement.
pub struct StepMaps {
    zup: bool,
    scale: f64,
    place: Option<Place>,
}
impl StepMaps {
    pub fn at(&self, x: f64, y: f64, z: f64) -> V3 {
        let s = self.scale;
        let q = if self.zup { [x * s, z * s, -y * s] } else { [x * s, y * s, z * s] };
        match &self.place {
            Some(p) => add(turn(&p.r, q), p.t),
            None => q,
        }
    }
    pub fn dir(&self, x: f64, y: f64, z: f64) -> V3 {
        let q = if self.zup { [x, z, -y] } else { [x, y, z] };
        match &self.place {
            Some(p) => turn(&p.r, q),
            None => q,
        }
    }
}
/// `stepMaps(f, scale)` for an import step `f` (its `up` and `place`).
pub fn step_maps(f: &Value, scale: f64) -> StepMaps {
    let zup = f.get("up").and_then(Value::as_str) != Some("y");
    let pl = f.get("place").and_then(Place::from_json);
    StepMaps { zup, scale, place: pl.filter(|p| !is_zero(Some(p))) }
}

/// `compose(a, b)`: b first, then a.
pub fn compose(a: &Place, b: &Place) -> Place {
    Place { r: tidy9(mat_mul(&a.r, &b.r)), t: add(turn(&a.r, b.t), a.t) }
}
/// `inverse(p)`.
pub fn inverse(p: &Place) -> Place {
    let r = transpose(&p.r);
    Place { r, t: mul_s(turn(&r, p.t), -1.0) }
}
/// `matrix4(p)`: a 4×4 matrix, column by column.
pub fn matrix4(p: &Place) -> [f64; 16] {
    [p.r[0], p.r[3], p.r[6], 0.0, p.r[1], p.r[4], p.r[7], 0.0, p.r[2], p.r[5], p.r[8], 0.0, p.t[0], p.t[1], p.t[2], 1.0]
}
/// `usesImportPlace(part)`: an import step with a placement that moves something.
pub fn uses_import_place(part: &Value) -> bool {
    crate::jv::arr(part.get("features")).iter().any(|f| {
        f.is_object()
            && crate::jv::is_str(f.get("type"), "import")
            && f.get("place").and_then(Place::from_json).is_some_and(|p| !is_zero(Some(&p)))
    })
}

// ------------------------------------------------------------- typed move and turn

fn cs(d: f64) -> [f64; 2] {
    let m = ((d % 360.0) + 360.0) % 360.0;
    if m == 0.0 {
        [1.0, 0.0]
    } else if m == 90.0 {
        [0.0, 1.0]
    } else if m == 180.0 {
        [-1.0, 0.0]
    } else if m == 270.0 {
        [0.0, -1.0]
    } else {
        [js::cos(d * DEG), js::sin(d * DEG)]
    }
}
/// `fromAngles([ax, ay, az])`: turns about X, then Y, then Z (degrees) → rotation. Quarter turns are exact.
pub fn from_angles(a: [f64; 3]) -> [f64; 9] {
    let [cx, sx] = cs(a[0]);
    let [cy, sy] = cs(a[1]);
    let [cz, sz] = cs(a[2]);
    tidy9(mat_mul(
        &[cz, -sz, 0.0, sz, cz, 0.0, 0.0, 0.0, 1.0],
        &mat_mul(&[cy, 0.0, sy, 0.0, 1.0, 0.0, -sy, 0.0, cy], &[1.0, 0.0, 0.0, 0.0, cx, -sx, 0.0, sx, cx]),
    ))
}
/// `anglesOf(r)`.
pub fn angles_of(r: &[f64; 9]) -> [f64; 3] {
    let sy = (-r[6]).clamp(-1.0, 1.0);
    let out = if sy.abs() > 1.0 - 1e-12 {
        [js::atan2(sy * r[1], sy * r[2]), js::asin(sy), 0.0]
    } else {
        [js::atan2(r[7], r[8]), js::asin(sy), js::atan2(r[3], r[0])]
    };
    out.map(|a| {
        let d = a / DEG;
        if d.abs() < 1e-9 { 0.0 } else { d }
    })
}
/// `typedOf(place, pivot)` → `(move, angles)`.
pub fn typed_of(place: Option<&Place>, pivot: V3) -> (V3, [f64; 3]) {
    let p = place.copied().unwrap_or_else(no_place);
    let mv = sub(point(Some(&p), pivot), pivot).map(|x| if x.abs() < 1e-9 { 0.0 } else { x });
    (mv, angles_of(&p.r))
}
/// `fromTyped({ move, angles }, pivot)`.
pub fn from_typed(mv: V3, angles: [f64; 3], pivot: V3) -> Place {
    let r = from_angles(angles);
    Place { r, t: sub(add(pivot, mv), turn(&r, pivot)).map(|x| if x.abs() < 1e-12 { 0.0 } else { x }) }
}
/// `turnAngle(r)`: the turn (degrees, 0 to 180) of a placement.
pub fn turn_angle(r: &[f64; 9]) -> f64 {
    js::acos(((r[0] + r[4] + r[8] - 1.0) / 2.0).clamp(-1.0, 1.0)) / DEG
}

// ------------------------------------------------------------- three point pairs

/// `inLine(pts)`: true when the points lie on one line (or on each other).
pub fn in_line(pts: &[V3; 3]) -> bool {
    let [a, b, c] = *pts;
    let (u, w) = (sub(b, a), sub(c, a));
    let big = js::max(js::max(len(u), len(w)), len(sub(c, b)));
    !(big > 1e-9) || len(cross(u, w)) <= 1e-3 * big * big
}

fn js_sign(x: f64) -> f64 {
    let t = if x == 0.0 || x.is_nan() { 1.0 } else { x };
    js::sign(t)
}

/// `largest4(A)`: eigenvector of the largest eigenvalue of a symmetric 4×4 matrix (cyclic Jacobi).
pub fn largest4(a: &[[f64; 4]; 4]) -> [f64; 4] {
    let mut m = *a;
    let mut vv = [[0.0; 4]; 4];
    for (i, row) in vv.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..60 {
        let mut off = 0.0;
        for p in 0..4 {
            for q in p + 1..4 {
                off += m[p][q].abs();
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if m[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
                let tn = js_sign(th) / (th.abs() + js::sqrt(th * th + 1.0));
                let c = 1.0 / js::sqrt(tn * tn + 1.0);
                let s = tn * c;
                for k in 0..4 {
                    let (x, y) = (m[k][p], m[k][q]);
                    m[k][p] = c * x - s * y;
                    m[k][q] = s * x + c * y;
                }
                for k in 0..4 {
                    let (x, y) = (m[p][k], m[q][k]);
                    m[p][k] = c * x - s * y;
                    m[q][k] = s * x + c * y;
                }
                for k in 0..4 {
                    let (x, y) = (vv[k][p], vv[k][q]);
                    vv[k][p] = c * x - s * y;
                    vv[k][q] = s * x + c * y;
                }
            }
        }
    }
    let mut best = 0;
    for i in 1..4 {
        if m[i][i] > m[best][best] {
            best = i;
        }
    }
    [vv[0][best], vv[1][best], vv[2][best], vv[3][best]]
}

/// The result of `threePoint(from, to)`.
#[derive(Clone, Debug, PartialEq)]
pub enum ThreePoint {
    /// `why`: `from_line` or `to_line`.
    Failed(&'static str),
    Done {
        place: Place,
        left: [f64; 3],
    },
}

/// `threePoint(from, to)`: the rigid move that brings the three `from` points as near as it can to the three `to` points.
pub fn three_point(from: &[V3; 3], to: &[V3; 3]) -> ThreePoint {
    if in_line(from) {
        return ThreePoint::Failed("from_line");
    }
    if in_line(to) {
        return ThreePoint::Failed("to_line");
    }
    let mid = |l: &[V3; 3]| mul_s(add(add(l[0], l[1]), l[2]), 1.0 / 3.0);
    let (a, b) = (mid(from), mid(to));
    let mut s = [[0.0; 3]; 3];
    for n in 0..3 {
        let p = sub(from[n], a);
        let q = sub(to[n], b);
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += p[i] * q[j];
            }
        }
    }
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = s;
    let [w, x, y, z] = largest4(&[
        [xx + yy + zz, yz - zy, zx - xz, xy - yx],
        [yz - zy, xx - yy - zz, xy + yx, zx + xz],
        [zx - xz, xy + yx, -xx + yy - zz, yz + zy],
        [xy - yx, zx + xz, yz + zy, -xx - yy + zz],
    ]);
    let l = js::hypot(&[w, x, y, z]);
    let (qw, qx, qy, qz) = (w / l, x / l, y / l, z / l);
    let r = tidy9([
        1.0 - 2.0 * (qy * qy + qz * qz),
        2.0 * (qx * qy - qz * qw),
        2.0 * (qx * qz + qy * qw),
        2.0 * (qx * qy + qz * qw),
        1.0 - 2.0 * (qx * qx + qz * qz),
        2.0 * (qy * qz - qx * qw),
        2.0 * (qx * qz - qy * qw),
        2.0 * (qy * qz + qx * qw),
        1.0 - 2.0 * (qx * qx + qy * qy),
    ]);
    let place = Place { r, t: sub(b, turn(&r, a)) };
    let left = [0, 1, 2].map(|n| len(sub(point(Some(&place), from[n]), to[n])));
    ThreePoint::Done { place, left }
}

// ------------------------------------------------------------- a flat area of a scan onto a plane

/// `eigen3(m)` (refgeom.js): Jacobi rotations, the eigenvectors of a symmetric 3×3 matrix, smallest eigenvalue first.
pub fn eigen3(m: &[[f64; 3]; 3]) -> [V3; 3] {
    let mut a = *m;
    let mut vv = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() == 0.0 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = js_sign(th) / (th.abs() + js::hypot2(1.0, th));
            let c = 1.0 / js::hypot2(1.0, t);
            let s = t * c;
            for k in 0..3 {
                let (x, y) = (a[k][p], a[k][q]);
                a[k][p] = c * x - s * y;
                a[k][q] = s * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = c * x - s * y;
                a[q][k] = s * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (vv[k][p], vv[k][q]);
                vv[k][p] = c * x - s * y;
                vv[k][q] = s * x + c * y;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| (a[i][i] - a[j][j]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    idx.map(|i| v::norm([vv[0][i], vv[1][i], vv[2][i]]))
}

/// The plane `fitPlane` found: normal, a point on it, and the largest distance of a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub n: V3,
    pub o: V3,
    pub max_dist: f64,
}

/// `fitPlane(pts)` (refgeom.js): the plane that fits points best (least squares of their distances); None when fewer than
/// three or all on one line.
pub fn fit_plane(pts: &[V3]) -> Option<Fit> {
    if pts.len() < 3 {
        return None;
    }
    let mut sum = [0.0; 3];
    for p in pts {
        sum = add(sum, *p);
    }
    let o = mul_s(sum, 1.0 / pts.len() as f64);
    let w: Vec<V3> = pts.iter().map(|p| sub(*p, o)).collect();
    let size = w.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, len(*x)));
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, c) in row.iter_mut().enumerate() {
            *c = w.iter().fold(0.0, |s, x| s + x[i] * x[j]);
        }
    }
    let e = eigen3(&m);
    let (mut n, long) = (e[0], e[2]);
    let spread = w.iter().fold(f64::NEG_INFINITY, |mx, x| js::max(mx, len(sub(*x, mul_s(long, dot(*x, long))))));
    if !(size > 0.0) || spread <= 1e-9 * size {
        return None;
    }
    if pts.len() == 3 {
        n = v::norm(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])));
    }
    let far = w.iter().fold(f64::NEG_INFINITY, |mx, x| js::max(mx, dot(*x, n).abs()));
    Some(Fit { n, o, max_dist: if far > 1e-12 * js::max(1.0, size) { far } else { 0.0 } })
}

/// `welded(P, size)`: corners at the same place are one corner → corner → joined number.
fn welded(p: &[f64], size: f64) -> Vec<usize> {
    let step = js::max(size * 1e-6, 1e-6);
    let mut seen: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let n = p.len() / 3;
    let mut out = vec![0usize; n];
    for (i, o) in out.iter_mut().enumerate() {
        let key = (js::round(p[i * 3] / step) as i64, js::round(p[i * 3 + 1] / step) as i64, js::round(p[i * 3 + 2] / step) as i64);
        let next = seen.len();
        *o = *seen.entry(key).or_insert(next);
    }
    out
}

/// What `flatRegion` found.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatRegion {
    pub tris: Vec<usize>,
    pub o: V3,
    pub n: V3,
    pub area: f64,
    pub rms: f64,
    pub max: f64,
}

/// `flatRegion(P, I, seed, angle)`: the flat area of a mesh around triangle `seed`: neighbours whose face points within
/// `angle` degrees of the area's own mean direction, grown edge by edge; a plane is fitted to its corners.
pub fn flat_region(p: &[f64], idx: &[u32], seed: f64, angle: f64) -> Option<FlatRegion> {
    let nt = idx.len() / 3;
    if !js::is_integer(seed) || seed < 0.0 || seed >= nt as f64 {
        return None;
    }
    let seed = seed as usize;
    let mut size = 0.0;
    for x in p {
        size = js::max(size, x.abs());
    }
    let id = welded(p, if size == 0.0 { 1.0 } else { size });
    let corner = |vi: u32| -> V3 {
        let k = vi as usize * 3;
        [p.get(k).copied().unwrap_or(f64::NAN), p.get(k + 1).copied().unwrap_or(f64::NAN), p.get(k + 2).copied().unwrap_or(f64::NAN)]
    };
    let vtx = |t: usize, k: usize| idx.get(t * 3 + k).copied().unwrap_or(0);
    let vec3 = |t: usize| -> V3 {
        let a = corner(vtx(t, 0));
        cross(sub(corner(vtx(t, 1)), a), sub(corner(vtx(t, 2)), a))
    };
    let key = |a: usize, b: usize| if a < b { (a, b) } else { (b, a) };
    let idn = |t: usize, k: usize| id.get(vtx(t, k) as usize).copied().unwrap_or(0);
    let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for t in 0..nt {
        for k in 0..3 {
            edges.entry(key(idn(t, k), idn(t, (k + 1) % 3))).or_default().push(t);
        }
    }
    let limit = js::cos(js::max(0.01, js::min(60.0, angle)) * DEG);
    let mut sum = vec3(seed);
    let mut first = unit(sum);
    if len(sum) == 0.0 || len(sum).is_nan() {
        return None;
    }
    let mut taken = vec![false; nt];
    let mut list = vec![seed];
    let mut queue = vec![seed];
    taken[seed] = true;
    while let Some(t) = queue.pop() {
        for k in 0..3 {
            let others = edges.get(&key(idn(t, k), idn(t, (k + 1) % 3))).cloned().unwrap_or_default();
            for o in others {
                if taken[o] {
                    continue;
                }
                let vv = vec3(o);
                let l = len(vv);
                if !(l > 0.0) || dot(vv, first) < limit * l {
                    continue;
                }
                taken[o] = true;
                list.push(o);
                queue.push(o);
                sum = add(sum, vv);
                first = unit(sum);
            }
        }
    }
    let mut seen_c: HashSet<u32> = HashSet::new();
    let mut all: Vec<u32> = Vec::new();
    for &t in &list {
        for k in 0..3 {
            let c = vtx(t, k);
            if seen_c.insert(c) {
                all.push(c);
            }
        }
    }
    let every = js::max(1.0, (all.len() as f64 / PLANE_SAMPLES as f64).ceil()) as usize;
    let pts: Vec<V3> = all.iter().step_by(every).map(|c| corner(*c)).collect();
    let fit = fit_plane(&pts)?;
    let n = if dot(fit.n, first) < 0.0 { mul_s(fit.n, -1.0) } else { unit(fit.n) };
    let (mut rms, mut max) = (0.0, 0.0);
    for c in &all {
        let d = dot(sub(corner(*c), fit.o), n);
        rms += d * d;
        max = js::max(max, d.abs());
    }
    let area = list.iter().fold(0.0, |s, &t| s + len(vec3(t)) / 2.0);
    Some(FlatRegion { tris: list, o: fit.o, n, area, rms: js::sqrt(rms / all.len() as f64), max })
}

/// `turnOnto(a, b)`: the smallest turn that takes unit vector a onto unit vector b.
pub fn turn_onto(a: V3, b: V3) -> [f64; 9] {
    let c = dot(a, b).clamp(-1.0, 1.0);
    let vv = cross(a, b);
    let s = len(vv);
    let axis = if s > 1e-12 {
        mul_s(vv, 1.0 / s)
    } else if c > 0.0 {
        return IDENTITY;
    } else {
        unit(cross(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))
    };
    let [x, y, z] = axis;
    let k = 1.0 - c;
    tidy9([
        c + x * x * k,
        x * y * k - z * s,
        x * z * k + y * s,
        y * x * k + z * s,
        c + y * y * k,
        y * z * k - x * s,
        z * x * k - y * s,
        z * y * k + x * s,
        c + z * z * k,
    ])
}

/// `ontoPlane(area, plane, { toward, flip })`: the move that lays a flat area `{o, n}` on a plane `{o, n}`. `toward_plane`:
/// 'plane' (a plane has no outside) takes whichever side needs the smaller turn.
pub fn onto_plane(area: (V3, V3), plane: (V3, V3), toward_plane: bool, flip: bool) -> Place {
    let (ao, an) = area;
    let (po, pn) = plane;
    let mut m = unit(pn);
    if toward_plane && dot(an, m) < 0.0 {
        m = mul_s(m, -1.0);
    }
    if flip {
        m = mul_s(m, -1.0);
    }
    let r = turn_onto(an, m);
    let about_t = sub(ao, turn(&r, ao));
    let n = unit(pn);
    let lift = mul_s(n, dot(sub(po, ao), n));
    Place { r, t: add(about_t, lift) }
}
