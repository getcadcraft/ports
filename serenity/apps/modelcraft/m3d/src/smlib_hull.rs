//! kernel-smlib/hull.js — convex hulls and the Minkowski sum of convex flat-faced solids: which faces bound the hull (flat
//! polygons; ruled developable patches between two circles). The kernel makes the faces and sews the solid; this file only
//! works out the faces. Ported from `modelcraft-0.17.0/app/kernel-smlib/hull.js` (shipped unchanged by PartCraft).
//! `hull_of_points` -> `hullOfPoints`, `minkowski_points` -> `minkowskiPoints`, `hull_of_circles` -> `hullOfCircles`
//! (a refused hull is `None`, as the JavaScript returns `null`).

use crate::js;
use crate::smlib_topo::*;

/// The most points a hull is worked out for (every plane through three of them is tried).
pub const HULL_POINTS: usize = 400;

/// The flat faces of a point hull and the size (largest distance from the first point).
#[derive(Clone, Debug, PartialEq)]
pub struct PointHull {
    /// The corners of each flat face, counter-clockwise seen from outside.
    pub faces: Vec<Vec<V3>>,
    pub size: f64,
}

struct Plane {
    n: V3,
    d: f64,
}

/// The convex hull of points as its flat faces; `None` when they span no volume or there are too many.
pub fn hull_of_points(input: &[V3]) -> Option<PointHull> {
    let first = *input.first()?;
    // `Math.max(...input.map(...)) || 0`
    let size = js::or(input.iter().map(|p| len(sub(*p, first))).fold(f64::NEG_INFINITY, js::max), 0.0);
    if !(size > 0.0) || input.len() > HULL_POINTS {
        return None;
    }
    let eps = 1e-9 * size;
    let mut p: Vec<V3> = Vec::new();
    for q in input {
        if !p.iter().any(|o| len(sub(*q, *o)) <= eps) {
            p.push(*q);
        }
    }
    let n = p.len();
    let mut planes: Vec<Plane> = Vec::new();
    for i in 0..n {
        for j in (i + 1)..n {
            for k in (j + 1)..n {
                let (pi, pj, pk) = (p[i], p[j], p[k]);
                let mut m = cross(sub(pj, pi), sub(pk, pi));
                let l = len(m);
                if l <= 1e-12 * size * size {
                    continue;
                }
                m = mul(m, 1.0 / l);
                let (mut above, mut below) = (false, false);
                let mut q = 0;
                while q < n && !(above && below) {
                    let d = dot(sub(p[q], pi), m);
                    if d > eps {
                        above = true;
                    } else if d < -eps {
                        below = true;
                    }
                    q += 1;
                }
                if above && below {
                    continue;
                }
                if !above && !below {
                    return None;
                }
                if above {
                    m = mul(m, -1.0);
                }
                let d = dot(m, pi);
                if !planes.iter().any(|pl| dot(pl.n, m) > 1.0 - 1e-12 && (pl.d - d).abs() <= eps) {
                    planes.push(Plane { n: m, d });
                }
            }
        }
    }
    if planes.len() < 4 {
        return None;
    }
    let mut faces = Vec::new();
    for pl in &planes {
        let on: Vec<V3> = p.iter().copied().filter(|q| (dot(pl.n, *q) - pl.d).abs() <= eps).collect();
        let x = unit(cross(if pl.n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, pl.n));
        let y = cross(pl.n, x);
        let c = mul(on.iter().fold([0.0, 0.0, 0.0], |a, b| add(a, *b)), 1.0 / on.len() as f64);
        let mut at: Vec<(V3, f64)> =
            on.iter().map(|q| (*q, dot(sub(*q, c), y).atan2(dot(sub(*q, c), x)))).collect();
        at.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let at: Vec<V3> = at.into_iter().map(|o| o.0).collect();
        let m = at.len();
        let corners: Vec<V3> = (0..m)
            .filter_map(|i| {
                let (q, a, b) = (at[i], at[(i + m - 1) % m], at[(i + 1) % m]);
                (dot(cross(sub(q, a), sub(b, q)), pl.n) > 1e-12 * size * size).then_some(q)
            })
            .collect();
        if corners.len() < 3 {
            return None;
        }
        faces.push(corners);
    }
    Some(PointHull { faces, size })
}

/// Every sum of a vertex of one convex polytope and a vertex of the other: their hull is the Minkowski sum.
pub fn minkowski_points(v: &[V3], w: &[V3]) -> Vec<V3> {
    v.iter().flat_map(|a| w.iter().map(move |b| add(*a, *b))).collect()
}

// ------------------------------------------------------------------------------------------------ two circles

/// A circle: centre, two perpendicular unit vectors spanning its plane, and the radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullCircle {
    pub c: V3,
    pub x: V3,
    pub y: V3,
    pub r: f64,
}

/// A face of the hull of two circles, as `surface.js` takes it.
#[derive(Clone, Debug, PartialEq)]
pub enum CircleFace {
    /// A ruled cubic-by-linear B-spline patch: `knots_u` (cubic), `cps` rows of the two control points of each ruling end.
    Bspline { knots_u: Vec<f64>, cps: Vec<[V3; 2]> },
    /// A planar face bounded by one circle (the disk).
    Disk(HullCircle),
}

/// The result of `hullOfCircles`.
#[derive(Clone, Debug)]
pub struct CircleHull {
    pub faces: Vec<CircleFace>,
    pub size: f64,
    pub samples: Vec<V3>,
    a: Circ,
    b: Circ,
}

impl CircleHull {
    /// `support(n)`: the largest extent of the hull along `n`.
    pub fn support(&self, n: V3) -> f64 {
        js::max(support(&self.a, n), support(&self.b, n))
    }
}

#[derive(Clone, Copy, Debug)]
struct Circ {
    c: V3,
    x: V3,
    y: V3,
    r: f64,
    a: V3,
}

fn support(c: &Circ, n: V3) -> f64 {
    let k = dot(n, c.a);
    let w = js::max(0.0, 1.0 - k * k).sqrt();
    dot(n, c.c) + c.r * w
}

fn support_point(c: &Circ, n: V3) -> Option<V3> {
    let q = sub(n, mul(c.a, dot(n, c.a)));
    let l = len(q);
    if l < 1e-9 { None } else { Some(add(c.c, mul(q, c.r / l))) }
}

/// Cubic B-spline through the points at the parameters k / n (averaged knots, The NURBS Book 9.2.1): `(knots, cps)`.
fn interpolate(points: &[V3]) -> (Vec<f64>, Vec<V3>) {
    let n = points.len() - 1;
    let p = 3usize;
    let u: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
    let mut knots = vec![0.0; 4];
    for j in 1..=(n - p) {
        knots.push((u[j] + u[j + 1] + u[j + 2]) / 3.0);
    }
    knots.extend([1.0; 4]);
    let basis = |span: usize, t: f64| -> [f64; 4] {
        let mut nn = [1.0, 0.0, 0.0, 0.0];
        let (mut left, mut right) = ([0.0; 4], [0.0; 4]);
        for j in 1..=p {
            left[j] = t - knots[span + 1 - j];
            right[j] = knots[span + j] - t;
            let mut saved = 0.0;
            for r in 0..j {
                let tmp = nn[r] / (right[r + 1] + left[j - r]);
                nn[r] = saved + right[r + 1] * tmp;
                saved = left[j - r] * tmp;
            }
            nn[j] = saved;
        }
        nn
    };
    let mut a: Vec<Vec<f64>> = (0..=n).map(|_| vec![0.0; n + 1]).collect();
    let mut b: Vec<V3> = points.to_vec();
    for k in 0..=n {
        let mut span = p;
        if u[k] >= 1.0 {
            span = n;
        } else {
            while span < n && knots[span + 1] <= u[k] {
                span += 1;
            }
        }
        let nn = basis(span, u[k]);
        for j in 0..=p {
            a[k][span - p + j] = nn[j];
        }
    }
    for c in 0..=n {
        let mut piv = c;
        for r in (c + 1)..=n.min(c + 4) {
            if a[r][c].abs() > a[piv][c].abs() {
                piv = r;
            }
        }
        if piv != c {
            a.swap(c, piv);
            b.swap(c, piv);
        }
        for r in (c + 1)..=n.min(c + 4) {
            let f = a[r][c] / a[c][c];
            if !js::truthy(f) {
                continue;
            }
            for k in c..=n.min(c + 4) {
                let v = a[c][k];
                a[r][k] -= f * v;
            }
            for k in 0..3 {
                let v = b[c][k];
                b[r][k] -= f * v;
            }
        }
    }
    for c in (0..=n).rev() {
        for k in (c + 1)..=n.min(c + 4) {
            for d in 0..3 {
                let v = b[k][d];
                b[c][d] -= a[c][k] * v;
            }
        }
        for d in 0..3 {
            b[c][d] /= a[c][c];
        }
    }
    (knots, b)
}

#[derive(Clone, Copy)]
enum Pick {
    Whole,
    /// One of the two roots of a fold pair (0 lower, 1 upper).
    Fold(u8),
}

struct Branch {
    s0: f64,
    s1: f64,
    pick: Pick,
    closed: bool,
    fold0: bool,
    fold1: bool,
}

struct Ctx {
    a: Circ,
    b: Circ,
}

impl Ctx {
    fn p1(&self, s: f64) -> V3 {
        let a = &self.a;
        add(a.c, add(mul(a.x, a.r * cos(s)), mul(a.y, a.r * sin(s))))
    }
    fn e1(&self, s: f64) -> V3 {
        add(mul(self.a.x, cos(s)), mul(self.a.y, sin(s)))
    }
    fn normal(&self, s: f64, al: f64) -> V3 {
        add(mul(self.e1(s), cos(al)), mul(self.a.a, sin(al)))
    }
    fn f(&self, s: f64, al: f64) -> f64 {
        let n = self.normal(s, al);
        support(&self.b, n) - dot(n, self.p1(s))
    }
    fn root_between(&self, s: f64, mut lo: f64, mut hi: f64) -> f64 {
        let flo = self.f(s, lo);
        for _ in 0..90 {
            let m = (lo + hi) / 2.0;
            if (self.f(s, m) < 0.0) == (flo < 0.0) {
                lo = m;
            } else {
                hi = m;
            }
        }
        (lo + hi) / 2.0
    }
    /// The least value of F(s, ·): `(angle, value)`.
    fn least(&self, s: f64, h: f64) -> (f64, f64) {
        let (mut best, mut fb) = (0.0, f64::INFINITY);
        let k = 180.0;
        for i in 0..=180 {
            let a = -h + 2.0 * h * f64::from(i) / k;
            let f = self.f(s, a);
            if f < fb {
                fb = f;
                best = a;
            }
        }
        let (mut lo, mut hi) = (best - 2.0 * h / k, best + 2.0 * h / k);
        let g = (5f64.sqrt() - 1.0) / 2.0;
        for _ in 0..90 {
            let a = hi - g * (hi - lo);
            let b = lo + g * (hi - lo);
            if self.f(s, a) < self.f(s, b) {
                hi = b;
            } else {
                lo = a;
            }
        }
        let a = js::max(-h, js::min(h, (lo + hi) / 2.0));
        (a, self.f(s, a))
    }
    fn pick(&self, p: Pick, s: f64, h: f64) -> f64 {
        match p {
            Pick::Whole => self.root_between(s, -h, h),
            Pick::Fold(k) => {
                let (ma, mf) = self.least(s, h);
                if mf >= 0.0 {
                    ma
                } else if k == 1 {
                    self.root_between(s, ma, h)
                } else {
                    self.root_between(s, -h, ma)
                }
            }
        }
    }
    /// The ruling at `(s, al)`: its two ends and the angle of the far end on the second circle.
    fn ruling(&self, s: f64, al: f64) -> Option<(V3, V3, f64)> {
        let q = support_point(&self.b, self.normal(s, al))?;
        let d = sub(q, self.b.c);
        Some((self.p1(s), q, dot(d, self.b.y).atan2(dot(d, self.b.x))))
    }
}

/// The faces of the convex hull of two circles (`n` rulings per patch; the JavaScript's default is 96). `None` when refused:
/// circles in one plane, touching the other's plane, or too close to those for the tracing.
pub fn hull_of_circles(c1: &HullCircle, c2: &HullCircle, n: usize) -> Option<CircleHull> {
    if n < 3 {
        return None; // a cubic needs four points (the JavaScript's own default is 96)
    }
    let mk = |c: &HullCircle| Circ { c: c.c, x: c.x, y: c.y, r: c.r, a: unit(cross(c.x, c.y)) };
    let (a, b) = (mk(c1), mk(c2));
    let size = len(sub(a.c, b.c)) + a.r + b.r;
    let sin_g = len(cross(a.a, b.a));
    if sin_g < 1e-6 && dot(a.a, sub(b.c, a.c)).abs() < 1e-9 * size {
        return None;
    }
    let cx = Ctx { a, b };
    let up = cx.f(0.0, std::f64::consts::FRAC_PI_2);
    let down = cx.f(0.0, -std::f64::consts::FRAC_PI_2);
    let tiny = 1e-7 * size;
    if up.abs() < tiny || down.abs() < tiny {
        return None;
    }
    let up_b = support(&a, b.a) - dot(b.a, b.c);
    let down_b = support(&a, mul(b.a, -1.0)) + dot(b.a, b.c);
    if up_b.abs() < tiny || down_b.abs() < tiny {
        return None;
    }
    let h = std::f64::consts::FRAC_PI_2 - 1e-9;
    let mut branches: Vec<Branch> = Vec::new();
    let whole = (up < 0.0) != (down < 0.0);
    if whole {
        branches.push(Branch { s0: 0.0, s1: TAU, pick: Pick::Whole, closed: true, fold0: false, fold1: false });
    } else {
        let m = 720usize;
        let has: Vec<bool> = (0..m).map(|i| cx.least(TAU * i as f64 / m as f64, h).1 < 0.0).collect();
        if has.iter().all(|x| *x) || !has.iter().any(|x| *x) {
            return None;
        }
        let edge = |i: f64, j: f64| -> f64 {
            let (mut lo, mut hi) = (TAU * i / m as f64, TAU * j / m as f64);
            for _ in 0..70 {
                let mid = (lo + hi) / 2.0;
                if cx.least(mid, h).1 < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (lo + hi) / 2.0
        };
        for i in 0..m {
            if !has[i] || has[(i + m - 1) % m] {
                continue;
            }
            let mut j = i;
            while has[(j + 1) % m] {
                j += 1;
            }
            let s0 = edge(i as f64, i as f64 - 1.0);
            let s1 = edge(j as f64, j as f64 + 1.0);
            for k in [0u8, 1] {
                branches.push(Branch { s0, s1, pick: Pick::Fold(k), closed: false, fold0: true, fold1: true });
            }
        }
    }
    let mut faces: Vec<CircleFace> = Vec::new();
    let mut samples: Vec<V3> = Vec::new();
    let patch = |br: &Branch, sa: f64, sb: f64, fold_a: bool, fold_b: bool, faces: &mut Vec<CircleFace>, samples: &mut Vec<V3>| -> bool {
        let s_of = |w: f64| {
            if fold_a && fold_b {
                sa + (sb - sa) * (1.0 - cos(std::f64::consts::PI * w)) / 2.0
            } else if fold_a {
                sa + (sb - sa) * w * w
            } else if fold_b {
                sb - (sb - sa) * (1.0 - w) * (1.0 - w)
            } else {
                sa + (sb - sa) * w
            }
        };
        let (mut rail1, mut rail2) = (Vec::new(), Vec::new());
        for k in 0..=n {
            let s = s_of(k as f64 / n as f64);
            let al = cx.pick(br.pick, s, h);
            match cx.ruling(s, al) {
                Some((p, q, _)) => {
                    rail1.push(p);
                    rail2.push(q);
                }
                None => return false,
            }
        }
        let (knots, c1s) = interpolate(&rail1);
        let (_, c2s) = interpolate(&rail2);
        faces.push(CircleFace::Bspline { knots_u: knots, cps: c1s.iter().zip(&c2s).map(|(p, q)| [*p, *q]).collect() });
        let mut k = 0;
        while k <= n {
            samples.push(rail1[k]);
            samples.push(rail2[k]);
            k += 4;
        }
        true
    };
    for br in &branches {
        let m = 360usize;
        let span = br.s1 - br.s0;
        let mut ts: Vec<(f64, f64)> = Vec::new();
        for i in 0..=m {
            let s = br.s0
                + span * if br.fold0 || br.fold1 { (i as f64 + 0.5) / (m as f64 + 1.0) } else { i as f64 / m as f64 };
            let al = cx.pick(br.pick, s, h);
            let r = cx.ruling(s, al)?;
            ts.push((s, r.2));
        }
        for i in 1..ts.len() {
            let mut d = ts[i].1 - ts[i - 1].1;
            d -= TAU * js::round(d / TAU);
            ts[i].1 = ts[i - 1].1 + d;
        }
        let t_at = |s: f64| -> f64 {
            let al = cx.pick(br.pick, s, h);
            let t0 = cx.ruling(s, al).map_or(f64::NAN, |r| r.2);
            let mut near = ts[0];
            for x in &ts {
                if (x.0 - s).abs() < (near.0 - s).abs() {
                    near = *x;
                }
            }
            t0 + TAU * js::round((near.1 - t0) / TAU)
        };
        let mut cuts: Vec<f64> = Vec::new();
        for i in 1..ts.len().saturating_sub(1) {
            let d0 = ts[i].1 - ts[i - 1].1;
            let d1 = ts[i + 1].1 - ts[i].1;
            if (d0 > 0.0) == (d1 > 0.0) {
                continue;
            }
            let sign = if d0 > 0.0 { -1.0 } else { 1.0 };
            let g = (5f64.sqrt() - 1.0) / 2.0;
            let (mut lo, mut hi) = (ts[i - 1].0, ts[i + 1].0);
            for _ in 0..80 {
                let a = hi - g * (hi - lo);
                let b = lo + g * (hi - lo);
                if sign * t_at(a) < sign * t_at(b) {
                    hi = b;
                } else {
                    lo = a;
                }
            }
            cuts.push((lo + hi) / 2.0);
        }
        let mut stops = vec![br.s0];
        stops.extend(&cuts);
        stops.push(br.s1);
        if br.closed && stops.len() < 4 {
            stops = vec![0.0, TAU / 3.0, 2.0 * TAU / 3.0, TAU];
        }
        for i in 0..stops.len() - 1 {
            if !patch(br, stops[i], stops[i + 1], i == 0 && br.fold0, i + 2 == stops.len() && br.fold1, &mut faces, &mut samples)
            {
                return None;
            }
        }
    }
    if whole {
        faces.push(CircleFace::Disk(*c1));
    }
    if (up_b < 0.0) != (down_b < 0.0) {
        faces.push(CircleFace::Disk(*c2));
    }
    for c in [&a, &b] {
        for i in 0..48 {
            let s = TAU * f64::from(i) / 48.0;
            samples.push(add(c.c, add(mul(c.x, c.r * cos(s)), mul(c.y, c.r * sin(s)))));
        }
    }
    Some(CircleHull { faces, size, samples, a, b })
}
