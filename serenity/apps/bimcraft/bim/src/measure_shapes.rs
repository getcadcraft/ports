//! `measure-shapes.js` (MW.1733): the geometry of Measure's slope, two faces, volume and radius. Pure; lengths in
//! metres. A "soup" is a flat list of triangles, nine numbers each.
//!
//! [`slope_of`], [`two_faces`], [`solid_volume`], [`round_fit`], [`arc_fit`], [`nearest_triangle`], [`arc_path`],
//! [`circle_path`] and the helpers they stand on (the welded mesh, the plane of a soup, the Jacobi eigen solver,
//! [`lsq`], the circle fit, [`even_steps`], [`fit_tris`]).

use std::collections::{HashMap, HashSet};

use crate::js::hypot3;

type V3 = [f64; 3];

const WELD: f64 = 1e-4;
const DEG: f64 = 180.0 / std::f64::consts::PI;

fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul3(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len3(a: V3) -> f64 {
    hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let l = len3(a);
    if l > 0.0 { mul3(a, 1.0 / l) } else { [0.0, 0.0, 0.0] }
}
fn corner(t: &[f64], tri: usize, k: usize) -> V3 {
    let at = |o: usize| t.get(tri * 9 + k * 3 + o).copied().unwrap_or(f64::NAN);
    [at(0), at(1), at(2)]
}

/// What `slopeOf` returns: `kind` is "vertical", "level" or "slope".
#[derive(Debug, Clone, PartialEq)]
pub struct Slope {
    pub kind: &'static str,
    pub deg: f64,
    pub pct: f64,
    pub run: f64,
}

/// `slopeOf(delta)`: the slope of a delta `[dX, dY, dZ]` in IFC axes (Z up).
pub fn slope_of(delta: V3) -> Slope {
    let run = delta[0].hypot(delta[1]);
    let rise = delta[2].abs();
    if rise < 0.0005 {
        return Slope { kind: "level", deg: 0.0, pct: 0.0, run: f64::INFINITY };
    }
    if run < 0.0005 {
        return Slope { kind: "vertical", deg: 90.0, pct: f64::INFINITY, run: 0.0 };
    }
    Slope { kind: "slope", deg: rise.atan2(run) * DEG, pct: rise / run * 100.0, run: run / rise }
}

/// A map that iterates in first-insertion order, like a JS `Map`.
struct OrdMap<K, V> {
    keys: Vec<K>,
    vals: Vec<V>,
    at: HashMap<K, usize>,
}
impl<K: std::hash::Hash + Eq + Copy, V> OrdMap<K, V> {
    fn new() -> Self {
        OrdMap { keys: Vec::new(), vals: Vec::new(), at: HashMap::new() }
    }
    fn slot(&mut self, k: K, make: impl FnOnce() -> V) -> &mut V {
        let i = match self.at.get(&k) {
            Some(&i) => i,
            None => {
                self.keys.push(k);
                self.vals.push(make());
                self.at.insert(k, self.keys.len() - 1);
                self.keys.len() - 1
            }
        };
        &mut self.vals[i]
    }
    fn get(&self, k: &K) -> Option<&V> {
        self.at.get(k).and_then(|&i| self.vals.get(i))
    }
    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.keys.iter().zip(self.vals.iter())
    }
}

/// A soup with its corners joined (within WELD) and a unit normal and area per triangle.
pub struct Mesh {
    pub n: usize,
    pub ids: Vec<usize>,
    pub p: Vec<V3>,
    pub nrm: Vec<V3>,
    pub area: Vec<f64>,
    pub ok: Vec<bool>,
}

#[allow(clippy::cast_possible_truncation)]
fn mesh(t: &[f64]) -> Mesh {
    let n = t.len() / 9;
    let mut ids = vec![0usize; n * 3];
    let mut p: Vec<V3> = Vec::new();
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut nrm = vec![[0.0; 3]; n];
    let mut area = vec![0.0; n];
    let mut ok = vec![false; n];
    for tri in 0..n {
        for k in 0..3 {
            let pt = corner(t, tri, k);
            let g = [(pt[0] / (WELD * 2.0)).floor() as i64, (pt[1] / (WELD * 2.0)).floor() as i64, (pt[2] / (WELD * 2.0)).floor() as i64];
            let mut found = None;
            'search: for dx in -1..=1i64 {
                for dy in -1..=1i64 {
                    for dz in -1..=1i64 {
                        let key = (g[0].saturating_add(dx), g[1].saturating_add(dy), g[2].saturating_add(dz));
                        for &i in cells.get(&key).map(Vec::as_slice).unwrap_or(&[]) {
                            let q = p[i];
                            if (q[0] - pt[0]).abs() <= WELD && (q[1] - pt[1]).abs() <= WELD && (q[2] - pt[2]).abs() <= WELD {
                                found = Some(i);
                                break 'search;
                            }
                        }
                    }
                }
            }
            let i = match found {
                Some(i) => i,
                None => {
                    p.push(pt);
                    let i = p.len() - 1;
                    cells.entry((g[0], g[1], g[2])).or_default().push(i);
                    i
                }
            };
            ids[tri * 3 + k] = i;
        }
        let a = corner(t, tri, 0);
        let c = cross3(sub3(corner(t, tri, 1), a), sub3(corner(t, tri, 2), a));
        let l = len3(c);
        area[tri] = l / 2.0;
        nrm[tri] = if l > 0.0 { mul3(c, 1.0 / l) } else { [0.0; 3] };
        let (i0, i1, i2) = (ids[tri * 3], ids[tri * 3 + 1], ids[tri * 3 + 2]);
        ok[tri] = l > 1e-10 && i0 != i1 && i1 != i2 && i0 != i2;
    }
    Mesh { n, ids, p, nrm, area, ok }
}

fn edge_key(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// edge "lo,hi" → the triangles on it (in first-seen order)
fn edge_map(m: &Mesh) -> OrdMap<(usize, usize), Vec<usize>> {
    let mut e: OrdMap<(usize, usize), Vec<usize>> = OrdMap::new();
    for t in 0..m.n {
        if !m.ok[t] {
            continue;
        }
        for j in 0..3 {
            let a = m.ids[t * 3 + j];
            let b = m.ids[t * 3 + (j + 1) % 3];
            e.slot(edge_key(a, b), Vec::new).push(t);
        }
    }
    e
}

struct Plane {
    n: V3,
    c: V3,
    mid: V3,
}

fn plane(t: &[f64]) -> Option<Plane> {
    let mut best = 0.0;
    let mut n: Option<V3> = None;
    let mut c = [0.0; 3];
    let mut total = 0.0;
    let mut mid = [0.0; 3];
    let mut tri = 0;
    while tri * 9 + 8 < t.len() {
        let a = corner(t, tri, 0);
        let b = corner(t, tri, 1);
        let d = corner(t, tri, 2);
        let x = cross3(sub3(b, a), sub3(d, a));
        let l = len3(x);
        if l > best {
            best = l;
            n = Some(mul3(x, 1.0 / l));
            c = a;
        }
        total += l;
        mid = add3(mid, mul3(add3(add3(a, b), d), l / 3.0));
        tri += 1;
    }
    match n {
        Some(n) if total > 0.0 => Some(Plane { n, c, mid: mul3(mid, 1.0 / total) }),
        _ => None,
    }
}

fn on_plane(p: V3, f: &Plane) -> V3 {
    sub3(p, mul3(f.n, dot3(sub3(p, f.c), f.n)))
}

/// What `twoFaces` returns.
#[derive(Debug, Clone, PartialEq)]
pub enum TwoFaces {
    /// Parallel faces: the distance, the point on the first face and its foot on the second.
    Gap { value: f64, a: V3, b: V3 },
    /// Faces that meet: the angle in degrees, the corner, a point along each face, the two clicks and their distance.
    Angle { value: f64, center: V3, s1: V3, s2: V3, p1: V3, p2: V3, dist: f64 },
}

/// `twoFaces(t1, p1, t2, p2, parallelDeg = 0.5)`: two flat faces (soups) and the point clicked on each.
pub fn two_faces(t1: &[f64], p1: V3, t2: &[f64], p2: V3, parallel_deg: f64) -> Option<TwoFaces> {
    let f = plane(t1)?;
    let g = plane(t2)?;
    let a = on_plane(p1, &f);
    let b = on_plane(p2, &g);
    let k = dot3(f.n, g.n);
    if k.abs() >= (parallel_deg / DEG).cos() {
        let foot = on_plane(a, &g);
        return Some(TwoFaces::Gap { value: len3(sub3(a, foot)), a, b: foot });
    }
    let m = mul3(add3(a, b), 0.5);
    let r1 = dot3(f.n, sub3(f.c, m));
    let r2 = dot3(g.n, sub3(g.c, m));
    let det = 1.0 - k * k;
    let x = add3(m, add3(mul3(f.n, (r1 - k * r2) / det), mul3(g.n, (r2 - k * r1) / det)));
    let d = unit(cross3(f.n, g.n));
    let from = |p: V3, mid: V3| -> V3 {
        let mut u = sub3(p, x);
        u = sub3(u, mul3(d, dot3(u, d)));
        if len3(u) > 1e-3 {
            return u;
        }
        let v = sub3(mid, x);
        sub3(v, mul3(d, dot3(v, d)))
    };
    let u1 = from(a, f.mid);
    let u2 = from(b, g.mid);
    let e1 = unit(u1);
    let e2 = unit(u2);
    let nz = |v: V3| {
        let l = len3(v);
        l != 0.0 && !l.is_nan()
    };
    if !nz(e1) || !nz(e2) {
        return None;
    }
    let r = (len3(u1).min(len3(u2)) * 0.8).max(0.05).min(2.0);
    Some(TwoFaces::Angle {
        value: dot3(e1, e2).clamp(-1.0, 1.0).acos() * DEG,
        center: x,
        s1: add3(x, mul3(e1, r)),
        s2: add3(x, mul3(e2, r)),
        p1: a,
        p2: b,
        dist: len3(sub3(b, a)),
    })
}

/// What `solidVolume` returns: `volume` is 0 unless the soup is a closed solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidVolume {
    pub closed: bool,
    pub volume: f64,
}

/// `solidVolume(soup)`: whether the triangles close up into a solid, and its volume in m³.
pub fn solid_volume(t: &[f64]) -> SolidVolume {
    let m = mesh(t);
    let mut net: OrdMap<(usize, usize), i64> = OrdMap::new();
    let mut count = |a: usize, b: usize, k: i64| {
        if a == b {
            return;
        }
        *net.slot(edge_key(a, b), || 0) += if a < b { k } else { -k };
    };
    let mut v = 0.0;
    let mut tris = 0usize;
    let rf = m.p.first().copied().unwrap_or([0.0; 3]);
    for tri in 0..m.n {
        let i = [m.ids[tri * 3], m.ids[tri * 3 + 1], m.ids[tri * 3 + 2]];
        if i[0] == i[1] || i[1] == i[2] || i[0] == i[2] {
            continue;
        }
        tris += 1;
        for j in 0..3 {
            count(i[j], i[(j + 1) % 3], 1);
        }
        let a = sub3(corner(t, tri, 0), rf);
        let b = sub3(corner(t, tri, 1), rf);
        let c = sub3(corner(t, tri, 2), rf);
        v += dot3(a, cross3(b, c)) / 6.0;
    }
    let mut open: Vec<((usize, usize), i64)> = net.iter().filter(|(_, k)| **k != 0).map(|(a, k)| (*a, *k)).collect();
    if !open.is_empty() && open.len() <= 3000 {
        let mut ends: Vec<usize> = Vec::new();
        let mut seen = HashSet::new();
        for ((a, b), _) in &open {
            for x in [*a, *b] {
                if seen.insert(x) {
                    ends.push(x);
                }
            }
        }
        let mut again: OrdMap<(usize, usize), i64> = OrdMap::new();
        for (key, k) in &open {
            *again.slot(*key, || 0) = *k;
        }
        for ((a, b), k) in &open {
            let (a, b, k) = (*a, *b, *k);
            let pa = m.p[a];
            let d = sub3(m.p[b], pa);
            let l2 = dot3(d, d);
            let mut on: Vec<(f64, usize)> = Vec::new();
            for &i in &ends {
                if i == a || i == b {
                    continue;
                }
                let s = dot3(sub3(m.p[i], pa), d) / l2;
                if s > 0.0 && s < 1.0 && len3(sub3(m.p[i], add3(pa, mul3(d, s)))) <= WELD * 2.0 {
                    on.push((s, i));
                }
            }
            if on.is_empty() {
                continue;
            }
            on.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
            *again.slot((a, b), || 0) -= k;
            let mut chain = vec![a];
            chain.extend(on.iter().map(|p| p.1));
            chain.push(b);
            for w in chain.windows(2) {
                let (p, q) = (w[0], w[1]);
                *again.slot(edge_key(p, q), || 0) += if p < q { k } else { -k };
            }
        }
        open = again.iter().filter(|(_, k)| **k != 0).map(|(a, k)| (*a, *k)).collect();
    }
    let closed = tris >= 4 && open.is_empty() && v.abs() > 1e-9;
    SolidVolume { closed, volume: if closed { v.abs() } else { 0.0 } }
}

/// One eigenpair of a symmetric 3×3 matrix.
#[derive(Debug, Clone, Copy)]
pub struct Eigen {
    pub value: f64,
    pub vector: V3,
}

/// Eigenvalues and vectors of a symmetric 3×3 matrix (Jacobi), smallest first.
pub fn eigen(s: &[[f64; 3]; 3]) -> [Eigen; 3] {
    let mut a = *s;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..30 {
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-30 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let sign = if th.is_nan() || th == 0.0 { 1.0 } else { th.signum() };
            let t = sign / (th.abs() + th.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let sn = t * c;
            for row in a.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - sn * y;
                row[q] = sn * x + c * y;
            }
            for i in 0..3 {
                let (x, y) = (a[p][i], a[q][i]);
                a[p][i] = c * x - sn * y;
                a[q][i] = sn * x + c * y;
            }
            for row in v.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - sn * y;
                row[q] = sn * x + c * y;
            }
        }
    }
    let mut out: Vec<Eigen> = (0..3).map(|i| Eigen { value: a[i][i], vector: [v[0][i], v[1][i], v[2][i]] }).collect();
    out.sort_by(|x, y| x.value.partial_cmp(&y.value).unwrap_or(std::cmp::Ordering::Equal));
    [out[0], out[1], out[2]]
}

/// `lsq(rows, n)`: linear least squares through the normal equations → the solution, or `None` when singular.
/// Each row is its coefficients and the right-hand side.
pub fn lsq(rows: &[(Vec<f64>, f64)], n: usize) -> Option<Vec<f64>> {
    let mut a = vec![vec![0.0f64; n + 1]; n];
    for (c, y) in rows {
        for i in 0..n {
            for j in 0..n {
                a[i][j] += c[i] * c[j];
            }
            a[i][n] += c[i] * y;
        }
    }
    for i in 0..n {
        let mut p = i;
        for r in (i + 1)..n {
            if a[r][i].abs() > a[p][i].abs() {
                p = r;
            }
        }
        a.swap(i, p);
        if !(a[i][i].abs() > 1e-14) {
            return None;
        }
        for r in 0..n {
            if r == i {
                continue;
            }
            let f = a[r][i] / a[i][i];
            for j in i..=n {
                let w = a[i][j];
                a[r][j] -= f * w;
            }
        }
    }
    Some(a.iter().enumerate().map(|(i, r)| r[n] / r[i]).collect())
}

fn tol(r: f64) -> f64 {
    (0.01 * r).max(0.001)
}
fn mean_of(pts: &[V3]) -> V3 {
    mul3(pts.iter().fold([0.0; 3], |s, p| add3(s, *p)), 1.0 / pts.len() as f64)
}
fn basis(a: V3) -> [V3; 2] {
    let u = unit(cross3(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    [u, cross3(a, u)]
}

struct Circle {
    radius: f64,
    center: V3,
    flat: bool,
    angles: Vec<f64>,
}

/// The circle through points, in the plane square to `axis`.
fn circle_fit(pts: &[V3], axis: V3) -> Option<Circle> {
    let o = mean_of(pts);
    let [u, v] = basis(axis);
    let q: Vec<V3> = pts
        .iter()
        .map(|p| {
            let d = sub3(*p, o);
            [dot3(d, u), dot3(d, v), dot3(d, axis)]
        })
        .collect();
    let rows: Vec<(Vec<f64>, f64)> = q.iter().map(|[x, y, _]| (vec![2.0 * x, 2.0 * y, 1.0], x * x + y * y)).collect();
    let s = lsq(&rows, 3)?;
    let (cx, cy, k) = (s[0], s[1], s[2]);
    let r = (k + cx * cx + cy * cy).max(0.0).sqrt();
    if !(r > 0.0 && r < 1000.0) || q.iter().any(|[x, y, _]| ((x - cx).hypot(y - cy) - r).abs() > tol(r)) {
        return None;
    }
    Some(Circle {
        radius: r,
        center: add3(o, add3(mul3(u, cx), mul3(v, cy))),
        flat: q.iter().all(|p| p[2].abs() <= tol(r)),
        angles: q.iter().map(|[x, y, _]| (y - cy).atan2(x - cx)).collect(),
    })
}

fn gather(m: &Mesh, e: &OrdMap<(usize, usize), Vec<usize>>, seed: usize, deg: f64) -> Vec<usize> {
    let cos = (deg / DEG).cos();
    let mut seen: HashSet<usize> = HashSet::from([seed]);
    let mut order = vec![seed];
    let mut todo = vec![seed];
    while let Some(t) = todo.pop() {
        for j in 0..3 {
            let a = m.ids[t * 3 + j];
            let b = m.ids[t * 3 + (j + 1) % 3];
            for &u in e.get(&edge_key(a, b)).map(Vec::as_slice).unwrap_or(&[]) {
                if !seen.contains(&u) && dot3(m.nrm[t], m.nrm[u]) >= cos {
                    seen.insert(u);
                    order.push(u);
                    todo.push(u);
                }
            }
        }
    }
    order
}

/// How many clearly different directions the normals point in (counted up to 4).
fn directions(m: &Mesh, tris: &[usize]) -> usize {
    let mut found: Vec<V3> = Vec::new();
    for &t in tris {
        if !found.iter().any(|n| dot3(*n, m.nrm[t]) > 0.99985) {
            found.push(m.nrm[t]);
        }
        if found.len() > 3 {
            break;
        }
    }
    found.len()
}

/// `evenSteps(angles)`: are the corners spread evenly round the circle (a tessellated round face), not in pairs (a
/// chamfered square)?
pub fn even_steps(angles: &[f64]) -> bool {
    let mut sorted = angles.to_vec();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let a: Vec<f64> = sorted.iter().enumerate().filter(|(i, x)| *i == 0 || **x - sorted[i - 1] > 0.02).map(|(_, x)| *x).collect();
    let mut steps: Vec<f64> = a.windows(2).map(|w| w[1] - w[0]).collect();
    if let (Some(first), Some(last)) = (a.first(), a.last()) {
        let wrap = first + 2.0 * std::f64::consts::PI - last;
        if wrap > 0.02 && wrap < 1.2 {
            steps.push(wrap);
        }
    }
    let max = steps.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = steps.iter().copied().fold(f64::INFINITY, f64::min);
    steps.len() > 1 && max <= 1.2 * min
}

/// What `roundFit` / `arcFit` find: `shape` is "cylinder", "sphere" or "arc".
#[derive(Debug, Clone, PartialEq)]
pub struct RoundShape {
    pub shape: &'static str,
    pub radius: f64,
    pub center: V3,
    pub axis: V3,
}

/// `fitTris(M, tris, coarse)`: the cylinder or sphere the triangles lie on.
pub fn fit_tris(m: &Mesh, tris: &[usize], coarse: bool) -> Option<RoundShape> {
    if tris.len() < 2 {
        return None;
    }
    let dirs = directions(m, tris);
    if dirs < 3 {
        return None;
    }
    let mut s = [[0.0f64; 3]; 3];
    for &t in tris {
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += m.area[t] * m.nrm[t][i] * m.nrm[t][j];
            }
        }
    }
    let [small, mid, big] = eigen(&s);
    if !(mid.value > 0.002 * big.value) {
        return None;
    }
    let mut seen = HashSet::new();
    let mut pts: Vec<V3> = Vec::new();
    for &t in tris {
        for k in 0..3 {
            let i = m.ids[t * 3 + k];
            if seen.insert(i) {
                pts.push(m.p[i]);
            }
        }
    }
    let axis = unit(small.vector);
    if tris.iter().all(|&t| dot3(m.nrm[t], axis).abs() < 0.05) {
        if let Some(c) = circle_fit(&pts, axis) {
            if !coarse || even_steps(&c.angles) {
                return Some(RoundShape { shape: "cylinder", radius: c.radius, center: c.center, axis });
            }
        }
    }
    if coarse || dirs < 4 || !(small.value > 0.002 * big.value) {
        return None;
    }
    let o = mean_of(&pts);
    let rows: Vec<(Vec<f64>, f64)> = pts
        .iter()
        .map(|p| {
            let d = sub3(*p, o);
            (vec![2.0 * d[0], 2.0 * d[1], 2.0 * d[2], 1.0], dot3(d, d))
        })
        .collect();
    let sol = lsq(&rows, 4)?;
    let c = [sol[0], sol[1], sol[2]];
    let r = (sol[3] + dot3(c, c)).max(0.0).sqrt();
    if !(r > 0.0 && r < 1000.0) || pts.iter().any(|p| (len3(sub3(sub3(*p, o), c)) - r).abs() > tol(r)) {
        return None;
    }
    Some(RoundShape { shape: "sphere", radius: r, center: add3(o, c), axis: [0.0, 1.0, 0.0] })
}

/// `roundFit(soup, seedTriangle)`: the facets that carry on smoothly from the clicked one (25°; 46° for a coarse, even
/// cylinder such as an 8-sided one). `seed` is a triangle number as the JavaScript takes it (any number).
pub fn round_fit(t: &[f64], seed: f64) -> Option<RoundShape> {
    let m = mesh(t);
    #[allow(clippy::cast_precision_loss)]
    if !(seed >= 0.0 && seed < m.n as f64) || seed.fract() != 0.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let seed = seed as usize;
    if !m.ok[seed] {
        return None;
    }
    let e = edge_map(&m);
    fit_tris(&m, &gather(&m, &e, seed, 25.0), false).or_else(|| fit_tris(&m, &gather(&m, &e, seed, 46.0), true))
}

/// `arcFit(soup, point, sharpDeg = 30)`: the sharp edge through `point` as an arc.
pub fn arc_fit(t: &[f64], point: V3, sharp_deg: f64) -> Option<RoundShape> {
    let m = mesh(t);
    let e = edge_map(&m);
    let cos = (sharp_deg / DEG).cos();
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for ((a, b), tris) in e.iter() {
        if tris.len() == 2 && dot3(m.nrm[tris[0]], m.nrm[tris[1]]) >= cos {
            continue;
        }
        segs.push((*a, *b));
        for (x, y) in [(*a, *b), (*b, *a)] {
            next.entry(x).or_default().push(y);
        }
    }
    let mut start: Option<[usize; 2]> = None;
    let mut best = 0.005;
    for &(a, b) in &segs {
        let pa = m.p[a];
        let d = sub3(m.p[b], pa);
        let dd = dot3(d, d);
        let s = (dot3(sub3(point, pa), d) / if dd != 0.0 && !dd.is_nan() { dd } else { 1.0 }).min(1.0).max(0.0);
        let dist = len3(sub3(point, add3(pa, mul3(d, s))));
        if dist < best {
            best = dist;
            start = Some([a, b]);
        }
    }
    let start = start?;
    let mut chain: Vec<usize> = start.to_vec();
    let mut used: HashSet<usize> = chain.iter().copied().collect();
    let first = len3(sub3(m.p[start[1]], m.p[start[0]]));
    for at_end in [true, false] {
        loop {
            let (i, p) = if at_end { (chain[chain.len() - 1], chain[chain.len() - 2]) } else { (chain[0], chain[1]) };
            let d = unit(sub3(m.p[i], m.p[p]));
            let mut go: Option<usize> = None;
            let mut turn = (46.0 / DEG).cos();
            for &q in next.get(&i).map(Vec::as_slice).unwrap_or(&[]) {
                if used.contains(&q) {
                    continue;
                }
                let ev = sub3(m.p[q], m.p[i]);
                let l = len3(ev);
                let c = dot3(d, unit(ev));
                if c > turn && l < first * 1.5 && l > first / 1.5 {
                    turn = c;
                    go = Some(q);
                }
            }
            let Some(g) = go else { break };
            used.insert(g);
            if at_end {
                chain.push(g);
            } else {
                chain.insert(0, g);
            }
        }
    }
    if chain.len() < 3 {
        return None;
    }
    let pts: Vec<V3> = chain.iter().map(|&i| m.p[i]).collect();
    let o = mean_of(&pts);
    let mut s = [[0.0f64; 3]; 3];
    for p in &pts {
        let d = sub3(*p, o);
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += d[i] * d[j];
            }
        }
    }
    let [small, mid, big] = eigen(&s);
    if !(mid.value > 1e-4 * big.value) {
        return None;
    }
    let axis = unit(small.vector);
    let c = circle_fit(&pts, axis)?;
    if c.flat { Some(RoundShape { shape: "arc", radius: c.radius, center: c.center, axis }) } else { None }
}

/// `nearestTriangle(soup, p)`: the triangle whose middle is nearest `p` (−1 when the soup is empty).
pub fn nearest_triangle(t: &[f64], p: V3) -> i64 {
    let mut best: i64 = -1;
    let mut d = f64::INFINITY;
    let mut tri = 0usize;
    while tri * 9 + 8 < t.len() {
        let mid = mul3(add3(add3(corner(t, tri, 0), corner(t, tri, 1)), corner(t, tri, 2)), 1.0 / 3.0);
        let x = len3(sub3(mid, p));
        if x < d {
            d = x;
            best = i64::try_from(tri).unwrap_or(i64::MAX);
        }
        tri += 1;
    }
    best
}

/// `arcPath(center, a, b, n = 24)`: points from a to b round `center` (less than a half turn).
pub fn arc_path(center: V3, a: V3, b: V3, n: usize) -> Vec<V3> {
    let u = sub3(a, center);
    let w = sub3(b, center);
    let r = len3(u);
    let e = unit(u);
    let th = dot3(e, unit(w)).clamp(-1.0, 1.0).acos();
    let f = unit(sub3(w, mul3(e, dot3(w, e))));
    (0..=n)
        .map(|i| {
            let k = th * i as f64 / n as f64;
            add3(center, add3(mul3(e, r * k.cos()), mul3(f, r * k.sin())))
        })
        .collect()
}

/// `circlePath(center, axisTip, through, n = 64)`: a closed circle through `through`, square to center → axisTip.
pub fn circle_path(center: V3, axis_tip: V3, through: V3, n: usize) -> Vec<V3> {
    let axis = unit(sub3(axis_tip, center));
    let mut d = sub3(through, center);
    d = sub3(d, mul3(axis, dot3(d, axis)));
    let r = len3(sub3(through, center));
    let e = if len3(d) > 1e-9 { unit(d) } else { basis(axis)[0] };
    let f = cross3(axis, e);
    (0..=n)
        .map(|i| {
            let k = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            add3(center, add3(mul3(e, r * k.cos()), mul3(f, r * k.sin())))
        })
        .collect()
}
