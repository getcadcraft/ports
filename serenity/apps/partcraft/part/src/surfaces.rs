//! surfaces.js (0.17.0) — exact B-rep surfaces for the tet mesher: sphere, cone, torus, surface of revolution, extrusion and
//! B-spline records (what brep-surf.js writes into `regen.faces[i].surf`), their closest points and curvature radii. Records
//! are plain numbers (mm, unit directions); a record read from an untrusted source goes through [`read_surface`] (sizes and
//! numbers checked). The closest point is analytic for the sphere, cone and torus (the face's trim is not applied);
//! revolution and extrusion by a 1-D Newton on the profile, B-spline by a 2-D Newton (Gauss–Newton when the Hessian is not
//! positive definite, step halving on the distance) from the nearest of a grid of samples over the trimmed box.
//!
//! Spec gaps: a numeric string where the JS compares with `>` (`"5" > 0`) is refused by [`read_surface`]; a B-spline whose grid
//! has no finite sample makes the JS throw a TypeError, [`Projector::project`] answers NaN there.

use crate::js;
use crate::jv;
use serde_json::Value;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
/// A knot or pole read: out of range is NaN (`undefined` in the JS arithmetic).
fn g(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn perp(d: V3) -> V3 {
    let a = if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let c = cross(d, a);
    let l = len(c);
    [c[0] / l, c[1] / l, c[2] / l]
}
/// `x − (x·d) d`.
fn across(x: V3, d: V3) -> V3 {
    let t = dot(x, d);
    [x[0] - t * d[0], x[1] - t * d[1], x[2] - t * d[2]]
}

/// `EXACT_TYPES`.
pub const EXACT_TYPES: [&str; 6] = ["sphere", "cone", "torus", "revolution", "extrusion", "bspline"];

// ───────────────────────────────────────────────────────────────────────────────────────────── records

/// A profile or sweep curve (parameters as OCCT's).
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line {
        o: V3,
        d: V3,
    },
    Circle {
        c: V3,
        x: V3,
        y: V3,
        r: f64,
    },
    Ellipse {
        c: V3,
        x: V3,
        y: V3,
        a: f64,
        b: f64,
    },
    /// `deg`, knot vector `k`, poles `p` (3 per pole), weights `w` (None = polynomial).
    Nurbs {
        deg: usize,
        k: Vec<f64>,
        p: Vec<f64>,
        w: Option<Vec<f64>>,
    },
}

/// A B-spline surface: degrees, pole counts, full knot vectors, poles `p` (3·nu·nv, row i·nv + j), weights.
#[derive(Clone, Debug, PartialEq)]
pub struct BSpline {
    pub ud: usize,
    pub vd: usize,
    pub nu: usize,
    pub nv: usize,
    pub uk: Vec<f64>,
    pub vk: Vec<f64>,
    pub p: Vec<f64>,
    pub w: Option<Vec<f64>>,
}

/// The kinds of surface record.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Sphere {
        c: V3,
        r: f64,
    },
    /// `o` a point on the axis, `d` the axis, `r0` the radius at o, `k` the tan of the half-angle.
    Cone {
        o: V3,
        d: V3,
        r0: f64,
        k: f64,
    },
    /// Axis to tube centre `big_r`, tube `r`.
    Torus {
        c: V3,
        d: V3,
        big_r: f64,
        r: f64,
    },
    Revolution {
        o: V3,
        d: V3,
        curve: Curve,
    },
    Extrusion {
        d: V3,
        curve: Curve,
    },
    BSpline(Box<BSpline>),
}

/// A surface record: the kind and the face's trimmed parameter box `[u0, u1, v0, v1]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub kind: Kind,
    pub range: [f64; 4],
}

impl Surface {
    /// The record's `type` word.
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            Kind::Sphere { .. } => "sphere",
            Kind::Cone { .. } => "cone",
            Kind::Torus { .. } => "torus",
            Kind::Revolution { .. } => "revolution",
            Kind::Extrusion { .. } => "extrusion",
            Kind::BSpline(_) => "bspline",
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────── B-spline basis

/// `findSpan(n, p, u, U)`: knot span index of u (n = poles − 1, degree p, knot vector U).
pub fn find_span(n: usize, p: usize, u: f64, uk: &[f64]) -> usize {
    if u >= g(uk, n + 1) {
        let mut i = n;
        while i > p && g(uk, i) >= g(uk, n + 1) {
            i -= 1;
        }
        return i;
    }
    if u <= g(uk, p) {
        let mut i = p;
        while i < n && g(uk, i + 1) <= g(uk, p) {
            i += 1;
        }
        return i;
    }
    let (mut lo, mut hi) = (p, n + 1);
    let mut mid = (lo + hi) >> 1;
    while u < g(uk, mid) || u >= g(uk, mid + 1) {
        if u < g(uk, mid) {
            hi = mid;
        } else {
            lo = mid;
        }
        let next = (lo + hi) >> 1;
        if next == mid {
            break;
        }
        mid = next;
    }
    mid
}

/// `dersBasis(i, u, p, nd, U)`: basis functions and their derivatives up to nd at u in span i → `ders[k][j]` (A2.3).
pub fn ders_basis(i: usize, u: f64, p: usize, nd: usize, uk: &[f64]) -> Vec<Vec<f64>> {
    let mut ndu = vec![vec![0.0; p + 1]; p + 1];
    let (mut left, mut right) = (vec![0.0; p + 1], vec![0.0; p + 1]);
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = u - g(uk, (i + 1).wrapping_sub(j));
        right[j] = g(uk, i + j) - u;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right[r + 1] + left[j - r];
            let t = ndu[r][j - 1] / ndu[j][r];
            ndu[r][j] = saved + right[r + 1] * t;
            saved = left[j - r] * t;
        }
        ndu[j][j] = saved;
    }
    let mut ders = vec![vec![0.0; p + 1]; nd + 1];
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let mut a = [vec![0.0; p + 1], vec![0.0; p + 1]];
    for r in 0..=p {
        let (mut s1, mut s2) = (0usize, 1usize);
        a[0][0] = 1.0;
        for k in 1..=nd {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = p as isize - k as isize;
            if r >= k {
                a[s2][0] = a[s1][0] / ndu[(pk + 1) as usize][rk as usize];
                d = a[s2][0] * ndu[rk as usize][pk as usize];
            }
            let j1: isize = if rk >= -1 { 1 } else { -rk };
            let j2: isize = if (r as isize) - 1 <= pk { k as isize - 1 } else { p as isize - r as isize };
            let mut j = j1;
            while j <= j2 {
                let ju = j as usize;
                a[s2][ju] = (a[s1][ju] - a[s1][ju - 1]) / ndu[(pk + 1) as usize][(rk + j) as usize];
                d += a[s2][ju] * ndu[(rk + j) as usize][pk as usize];
                j += 1;
            }
            if (r as isize) <= pk {
                a[s2][k] = -a[s1][k - 1] / ndu[(pk + 1) as usize][r];
                d += a[s2][k] * ndu[r][pk as usize];
            }
            ders[k][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut r = p as f64;
    for k in 1..=nd {
        for j in 0..=p {
            ders[k][j] *= r;
        }
        r *= p as f64 - k as f64;
    }
    ders
}

/// `nurbsCurveD2(c, t)`: a NURBS curve's point and first two derivatives at t (t clamped to the knot range).
pub fn nurbs_curve_d2(deg: usize, uk: &[f64], poles: &[f64], w: Option<&[f64]>, t: f64) -> [V3; 3] {
    let p = deg;
    let n = (poles.len() / 3).saturating_sub(1);
    let t = js::max(g(uk, p), js::min(g(uk, n + 1), t));
    let span = find_span(n, p, t, uk);
    let nb = ders_basis(span, t, p, p.min(2), uk);
    let mut acc = [[0.0; 4]; 3];
    for k in 0..=p.min(2) {
        for j in 0..=p {
            let i = (span + j).wrapping_sub(p);
            let wi = w.map_or(1.0, |w| g(w, i));
            let b = nb[k][j] * wi;
            acc[k][0] += b * g(poles, 3 * i);
            acc[k][1] += b * g(poles, 3 * i + 1);
            acc[k][2] += b * g(poles, 3 * i + 2);
            acc[k][3] += b;
        }
    }
    let wt = acc[0][3];
    let c = [acc[0][0] / wt, acc[0][1] / wt, acc[0][2] / wt];
    let c1 = [0, 1, 2].map(|a| (acc[1][a] - acc[1][3] * c[a]) / wt);
    let c2 = [0, 1, 2].map(|a| (acc[2][a] - 2.0 * acc[1][3] * c1[a] - acc[2][3] * c[a]) / wt);
    [c, c1, c2]
}

/// `curveD2(c, t)`: a curve record's point and derivatives at t → [C, C', C''].
pub fn curve_d2(c: &Curve, t: f64) -> [V3; 3] {
    match c {
        Curve::Nurbs { deg, k, p, w } => nurbs_curve_d2(*deg, k, p, w.as_deref(), t),
        Curve::Line { o, d } => [[o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]], *d, [0.0, 0.0, 0.0]],
        Curve::Circle { c, x, y, r } => conic(*c, *x, *y, *r, *r, t),
        Curve::Ellipse { c, x, y, a, b } => conic(*c, *x, *y, *a, *b, t),
    }
}
fn conic(c: V3, x: V3, y: V3, a: f64, b: f64, t: f64) -> [V3; 3] {
    let (cs, sn) = (js::cos(t), js::sin(t));
    let p = [0, 1, 2].map(|i| c[i] + a * cs * x[i] + b * sn * y[i]);
    [p, [0, 1, 2].map(|i| -a * sn * x[i] + b * cs * y[i]), [0, 1, 2].map(|i| -a * cs * x[i] - b * sn * y[i])]
}

/// What `bsplineD2` answers: the point and derivatives to order 2.
#[derive(Clone, Copy, Debug)]
pub struct D2 {
    pub p: V3,
    pub su: V3,
    pub sv: V3,
    pub suu: V3,
    pub suv: V3,
    pub svv: V3,
}

const BIN: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 2.0, 1.0]];

/// `bsplineD2(s, u, v)`: a B-spline surface's point and derivatives to order 2 at (u, v) (rational by A4.4).
pub fn bspline_d2(s: &BSpline, u: f64, v: f64) -> D2 {
    let (p, q) = (s.ud, s.vd);
    let (nu, nv) = (s.nu.saturating_sub(1), s.nv.saturating_sub(1));
    let u = js::max(g(&s.uk, p), js::min(g(&s.uk, nu + 1), u));
    let v = js::max(g(&s.vk, q), js::min(g(&s.vk, nv + 1), v));
    let su = find_span(nu, p, u, &s.uk);
    let sv = find_span(nv, q, v, &s.vk);
    let nbu = ders_basis(su, u, p, p.min(2), &s.uk);
    let nbv = ders_basis(sv, v, q, q.min(2), &s.vk);
    let mut a = [[[0.0; 4]; 3]; 3];
    for k in 0..=2usize {
        for l in 0..=(2 - k) {
            let mut out = [0.0; 4];
            if k <= p.min(2) && l <= q.min(2) {
                for aa in 0..=p {
                    let i = (su + aa).wrapping_sub(p);
                    let ba = nbu[k][aa];
                    if ba == 0.0 {
                        continue;
                    }
                    for b in 0..=q {
                        let j = (sv + b).wrapping_sub(q);
                        let idx = i.wrapping_mul(s.nv).wrapping_add(j);
                        let w = s.w.as_deref().map_or(1.0, |w| g(w, idx));
                        let f = ba * nbv[l][b] * w;
                        out[0] += f * g(&s.p, 3usize.wrapping_mul(idx));
                        out[1] += f * g(&s.p, 3usize.wrapping_mul(idx).wrapping_add(1));
                        out[2] += f * g(&s.p, 3usize.wrapping_mul(idx).wrapping_add(2));
                        out[3] += f;
                    }
                }
            }
            a[k][l] = out;
        }
    }
    let w = a[0][0][3];
    let mut sm = [[[0.0; 3]; 3]; 3];
    for k in 0..=2usize {
        for l in 0..=(2 - k) {
            let mut v3 = [0.0; 3];
            for (ax, slot) in v3.iter_mut().enumerate() {
                let mut x = a[k][l][ax];
                for j in 1..=l {
                    x -= BIN[l][j] * a[0][j][3] * sm[k][l - j][ax];
                }
                for i in 1..=k {
                    x -= BIN[k][i] * a[i][0][3] * sm[k - i][l][ax];
                    let mut t = 0.0;
                    for j in 1..=l {
                        t += BIN[l][j] * a[i][j][3] * sm[k - i][l - j][ax];
                    }
                    x -= BIN[k][i] * t;
                }
                *slot = x / w;
            }
            sm[k][l] = v3;
        }
    }
    D2 { p: sm[0][0], su: sm[1][0], sv: sm[0][1], suu: sm[2][0], suv: sm[1][1], svv: sm[0][2] }
}

// ───────────────────────────────────────────────────────────────────────────────────── closest points

/// What `closestOnSurface` answers: the closest point, the unit normal (unoriented), the distance and the parameters.
#[derive(Clone, Copy, Debug)]
pub struct Closest {
    pub p: V3,
    pub n: V3,
    pub d: f64,
    pub uv: Option<[f64; 2]>,
}

/// A surface's projector (`makeProjector`): built once, asked for many points. For a B-spline it holds the sample grid.
pub struct Projector {
    s: Surface,
    grid: Vec<f64>,
    mu: usize,
    mv: usize,
    size: f64,
    u_closed: bool,
    v_closed: bool,
}

/// `closestOnSurface(s, p)` (builds the projector each call: keep a [`Projector`] to ask for many points).
pub fn closest_on_surface(s: &Surface, p: V3) -> Closest {
    Projector::new(s).project(p)
}

/// `surfaceDistance(s, p)`.
pub fn surface_distance(s: &Surface, p: V3) -> f64 {
    closest_on_surface(s, p).d
}

/// `minimise1D(fd, a, b, nSamples)`: 1-D Newton minimiser of f on [a, b] from samples; fd(t) = [f, f', f''].
fn minimise_1d(fd: &dyn Fn(f64) -> [f64; 3], a: f64, b: f64, n_samples: usize) -> f64 {
    let (mut b1, mut f1, mut b2, mut f2) = (a, f64::INFINITY, a, f64::INFINITY);
    for i in 0..=n_samples {
        let t = a + (b - a) * i as f64 / n_samples as f64;
        let f = fd(t)[0];
        if f < f1 {
            b2 = b1;
            f2 = f1;
            b1 = t;
            f1 = f;
        } else if f < f2 {
            b2 = t;
            f2 = f;
        }
    }
    let _ = f2;
    let step = (b - a) / n_samples as f64;
    let t1 = newton_1d(fd, a, b, b1, step);
    let t2 = newton_1d(fd, a, b, b2, step);
    if fd(t2)[0] < fd(t1)[0] { t2 } else { t1 }
}

fn newton_1d(fd: &dyn Fn(f64) -> [f64; 3], a: f64, b: f64, t0: f64, step: f64) -> f64 {
    let mut t = t0;
    for _ in 0..60 {
        let [f, gr, h] = fd(t);
        let mut dt = if h > 0.0 { -gr / h } else { -js::sign(gr) * step };
        if dt.abs() > step {
            dt = js::sign(dt) * step;
        }
        let mut tn = js::max(a, js::min(b, t + dt));
        let mut fnn = fd(tn)[0];
        let mut k = 0;
        let small = h > 0.0 && dt.abs() < 1e-6 * step;
        while !small && fnn > f && k < 40 {
            k += 1;
            dt /= 2.0;
            tn = js::max(a, js::min(b, t + dt));
            fnn = fd(tn)[0];
        }
        if !small && fnn > f {
            break;
        }
        let moved = (tn - t).abs();
        t = tn;
        if moved <= 1e-15 * ((b - a).abs() + t.abs()) {
            break;
        }
    }
    t
}

fn curve_samples(c: &Curve) -> usize {
    match c {
        Curve::Nurbs { p, .. } => js::min(400.0, js::max(16.0, 4.0 * (p.len() / 3) as f64)) as usize,
        _ => 32,
    }
}

fn unit_or(w: V3, l: f64, alt: V3) -> V3 {
    if l > 1e-300 { [w[0] / l, w[1] / l, w[2] / l] } else { alt }
}

impl Projector {
    /// `makeProjector(s)`.
    pub fn new(s: &Surface) -> Projector {
        let mut pj = Projector { s: s.clone(), grid: Vec::new(), mu: 0, mv: 0, size: 0.0, u_closed: false, v_closed: false };
        if let Kind::BSpline(b) = &s.kind {
            let [u0, u1, v0, v1] = s.range;
            let spans = |uk: &[f64], deg: usize, a: f64, bb: f64| -> f64 {
                let mut c = 0usize;
                for i in 1..uk.len() {
                    if uk[i] > uk[i - 1] && uk[i] > a && uk[i - 1] < bb {
                        c += 1;
                    }
                }
                (c.max(1) * (deg + 1)) as f64
            };
            let mu = js::min(48.0, js::max(8.0, 2.0 * spans(&b.uk, b.ud, u0, u1))) as usize;
            let mv = js::min(48.0, js::max(8.0, 2.0 * spans(&b.vk, b.vd, v0, v1))) as usize;
            let mut grid = vec![0.0; 3 * (mu + 1) * (mv + 1)];
            for i in 0..=mu {
                for j in 0..=mv {
                    let pp = bspline_d2(b, u0 + (u1 - u0) * i as f64 / mu as f64, v0 + (v1 - v0) * j as f64 / mv as f64).p;
                    let k = 3 * (i * (mv + 1) + j);
                    grid[k] = pp[0];
                    grid[k + 1] = pp[1];
                    grid[k + 2] = pp[2];
                }
            }
            let mut size = 0.0_f64;
            let mut k = 3;
            while k < grid.len() {
                size = js::max(
                    size,
                    js::max((grid[k] - grid[0]).abs(), js::max((grid[k + 1] - grid[1]).abs(), (grid[k + 2] - grid[2]).abs())),
                );
                k += 3;
            }
            let tol = 1e-10 * if size != 0.0 && !size.is_nan() { size } else { 1.0 };
            let meets = |f: &dyn Fn(bool, f64) -> V3| -> bool {
                [0.1, 0.5, 0.9].iter().all(|&t| {
                    let (a, bb) = (f(false, t), f(true, t));
                    js::hypot3(a[0] - bb[0], a[1] - bb[1], a[2] - bb[2]) <= tol
                })
            };
            pj.u_closed = meets(&|e, t| bspline_d2(b, if e { u1 } else { u0 }, v0 + t * (v1 - v0)).p);
            pj.v_closed = meets(&|e, t| bspline_d2(b, u0 + t * (u1 - u0), if e { v1 } else { v0 }).p);
            pj.grid = grid;
            pj.mu = mu;
            pj.mv = mv;
            pj.size = size;
        }
        pj
    }

    /// The closest point of the surface to p.
    pub fn project(&self, p: V3) -> Closest {
        match &self.s.kind {
            Kind::Sphere { c, r } => {
                let q = sub(p, *c);
                let l = len(q);
                let n = if l > 1e-300 { [q[0] / l, q[1] / l, q[2] / l] } else { [1.0, 0.0, 0.0] };
                Closest { p: [c[0] + r * n[0], c[1] + r * n[1], c[2] + r * n[2]], n, d: (l - r).abs(), uv: None }
            }
            Kind::Torus { c, d, big_r, r } => {
                let q = sub(p, *c);
                let t = dot(q, *d);
                let w = [q[0] - t * d[0], q[1] - t * d[1], q[2] - t * d[2]];
                let wl = len(w);
                let e = unit_or(w, wl, perp(*d));
                let m = [c[0] + big_r * e[0], c[1] + big_r * e[1], c[2] + big_r * e[2]];
                let gv = sub(p, m);
                let gl = len(gv);
                let n = unit_or(gv, gl, e);
                Closest { p: [m[0] + r * n[0], m[1] + r * n[1], m[2] + r * n[2]], n, d: (gl - r).abs(), uv: None }
            }
            Kind::Cone { o, d, r0, k } => {
                let q = sub(p, *o);
                let t = dot(q, *d);
                let w = [q[0] - t * d[0], q[1] - t * d[1], q[2] - t * d[2]];
                let rho = len(w);
                let e = unit_or(w, rho, perp(*d));
                let mut tau = ((rho - r0) * k + t) / (1.0 + k * k);
                if r0 + k * tau < 0.0 {
                    tau = -r0 / k;
                }
                let rr = r0 + k * tau;
                let pp = [0, 1, 2].map(|a| o[a] + tau * d[a] + rr * e[a]);
                let nl = js::hypot2(1.0, *k);
                let n = [0, 1, 2].map(|a| (e[a] - k * d[a]) / nl);
                Closest { p: pp, n, d: len(sub(p, pp)), uv: None }
            }
            Kind::Revolution { o, d, curve } => self.revolution(p, *o, *d, curve),
            Kind::Extrusion { d, curve } => self.extrusion(p, *d, curve),
            Kind::BSpline(b) => self.bspline(p, b),
        }
    }

    fn revolution(&self, p: V3, o: V3, d: V3, curve: &Curve) -> Closest {
        let (v0, v1) = (self.s.range[2], self.s.range[3]);
        let ns = curve_samples(curve);
        let q = sub(p, o);
        let tp = dot(q, d);
        let wp = [q[0] - tp * d[0], q[1] - tp * d[1], q[2] - tp * d[2]];
        let rp = len(wp);
        let e = unit_or(wp, rp, perp(d));
        let fd = |v: f64| -> [f64; 3] {
            let [cc, c1, c2] = curve_d2(curve, v);
            let c = sub(cc, o);
            let t = dot(c, d);
            let t1 = dot(c1, d);
            let t2 = dot(c2, d);
            let w = [c[0] - t * d[0], c[1] - t * d[1], c[2] - t * d[2]];
            let w1 = [c1[0] - t1 * d[0], c1[1] - t1 * d[1], c1[2] - t1 * d[2]];
            let w2 = [c2[0] - t2 * d[0], c2[1] - t2 * d[1], c2[2] - t2 * d[2]];
            let r = js::max(len(w), 1e-300);
            let r1 = dot(w, w1) / r;
            let r2 = (dot(w1, w1) + dot(w, w2)) / r - js::pow(dot(w, w1), 2.0) / js::pow(r, 3.0);
            [
                0.5 * ((r - rp) * (r - rp) + (t - tp) * (t - tp)),
                (r - rp) * r1 + (t - tp) * t1,
                r1 * r1 + (r - rp) * r2 + t1 * t1 + (t - tp) * t2,
            ]
        };
        let v = minimise_1d(&fd, v0, v1, ns);
        let [cc, c1, _] = curve_d2(curve, v);
        let c = sub(cc, o);
        let t = dot(c, d);
        let w = [c[0] - t * d[0], c[1] - t * d[1], c[2] - t * d[2]];
        let r = len(w);
        let pp = [0, 1, 2].map(|a| o[a] + t * d[a] + r * e[a]);
        let t1 = dot(c1, d);
        let r1 = if r > 0.0 { dot(w, [c1[0] - t1 * d[0], c1[1] - t1 * d[1], c1[2] - t1 * d[2]]) / r } else { 0.0 };
        let nl0 = js::hypot2(t1, r1);
        let nl = if nl0 != 0.0 { nl0 } else { 1.0 };
        let pd = perp(d);
        Closest {
            p: pp,
            n: [0, 1, 2].map(|a| (t1 * e[a] - r1 * d[a]) / nl),
            d: len(sub(p, pp)),
            uv: Some([js::atan2(dot(e, cross(d, pd)), dot(e, pd)), v]),
        }
    }

    fn extrusion(&self, p: V3, d: V3, curve: &Curve) -> Closest {
        let (u0, u1) = (self.s.range[0], self.s.range[1]);
        let ns = curve_samples(curve);
        let fd = |u: f64| -> [f64; 3] {
            let [cc, c1, c2] = curve_d2(curve, u);
            let w = across(sub(p, cc), d);
            let w1 = across(c1, d).map(|x| -x);
            let w2 = across(c2, d).map(|x| -x);
            [0.5 * dot(w, w), dot(w, w1), dot(w1, w1) + dot(w, w2)]
        };
        let u = minimise_1d(&fd, u0, u1, ns);
        let [cc, c1, _] = curve_d2(curve, u);
        let v = dot(sub(p, cc), d);
        let pp = [0, 1, 2].map(|a| cc[a] + v * d[a]);
        let n = cross(c1, d);
        let nl0 = len(n);
        let nl = if nl0 != 0.0 { nl0 } else { 1.0 };
        Closest { p: pp, n: n.map(|x| x / nl), d: len(sub(p, pp)), uv: Some([u, v]) }
    }

    fn put(x: f64, a: f64, b: f64, closed: bool) -> f64 {
        if closed { a + ((((x - a) % (b - a)) + (b - a)) % (b - a)) } else { js::max(a, js::min(b, x)) }
    }

    /// The 2-D Newton of the B-spline projector → (u, v, D, f).
    fn newton(&self, b: &BSpline, p: V3, u_in: f64, v_in: f64) -> (f64, f64, D2, f64) {
        let [u0, u1, v0, v1] = self.s.range;
        let du = (u1 - u0) / self.mu as f64;
        let dv = (v1 - v0) / self.mv as f64;
        let (mut u, mut v) = (u_in, v_in);
        let mut dd = bspline_d2(b, u, v);
        let mut r = sub(dd.p, p);
        let mut f = dot(r, r);
        for _it in 0..80 {
            let g0 = dot(dd.su, r);
            let g1 = dot(dd.sv, r);
            let mut a = dot(dd.su, dd.su) + dot(dd.suu, r);
            let mut bb = dot(dd.su, dd.sv) + dot(dd.suv, r);
            let mut c = dot(dd.sv, dd.sv) + dot(dd.svv, r);
            let mut det = a * c - bb * bb;
            if !(a > 0.0 && det > 1e-300 * a * c) {
                a = dot(dd.su, dd.su);
                bb = dot(dd.su, dd.sv);
                c = dot(dd.sv, dd.sv);
                det = a * c - bb * bb;
            }
            let (mut su, mut sv);
            if det > 0.0 {
                su = -(c * g0 - bb * g1) / det;
                sv = -(a * g1 - bb * g0) / det;
            } else {
                su = -g0 / if a != 0.0 { a } else { 1.0 };
                sv = -g1 / if c != 0.0 { c } else { 1.0 };
            }
            let sc = js::max(js::max(su.abs() / (2.0 * du), sv.abs() / (2.0 * dv)), 1.0);
            su /= sc;
            sv /= sc;
            let mut un = Self::put(u + su, u0, u1, self.u_closed);
            let mut vn = Self::put(v + sv, v0, v1, self.v_closed);
            let mut dn = bspline_d2(b, un, vn);
            let mut rn = sub(dn.p, p);
            let mut fnn = dot(rn, rn);
            let mut k = 0;
            let small = det > 0.0 && sc == 1.0 && su.abs() < 1e-6 * du && sv.abs() < 1e-6 * dv;
            if small {
                u = un;
                v = vn;
                dd = dn;
                r = rn;
                f = fnn;
                if su.abs() < 1e-15 * (u1 - u0) && sv.abs() < 1e-15 * (v1 - v0) {
                    break;
                }
                continue;
            }
            while fnn > f && k < 40 {
                k += 1;
                su /= 2.0;
                sv /= 2.0;
                un = Self::put(u + su, u0, u1, self.u_closed);
                vn = Self::put(v + sv, v0, v1, self.v_closed);
                dn = bspline_d2(b, un, vn);
                rn = sub(dn.p, p);
                fnn = dot(rn, rn);
            }
            if fnn > f {
                break;
            }
            let ru = u1 - u0;
            let rv = v1 - v0;
            let moved = su.abs() / if ru != 0.0 { ru } else { 1.0 } + sv.abs() / if rv != 0.0 { rv } else { 1.0 };
            u = un;
            v = vn;
            dd = dn;
            r = rn;
            f = fnn;
            if moved < 1e-16 || f < js::pow(1e-15 * self.size, 2.0) {
                break;
            }
        }
        (u, v, dd, f)
    }

    fn bspline(&self, p: V3, b: &BSpline) -> Closest {
        let [u0, _, v0, _] = self.s.range;
        let du = (self.s.range[1] - u0) / self.mu as f64;
        let dv = (self.s.range[3] - v0) / self.mv as f64;
        let gr = &self.grid;
        let (mut b1, mut f1, mut b2, mut f2) = (-1isize, f64::INFINITY, -1isize, f64::INFINITY);
        let (mut k, mut i) = (0usize, 0isize);
        while k + 2 < gr.len() {
            let f = (gr[k] - p[0]) * (gr[k] - p[0]) + (gr[k + 1] - p[1]) * (gr[k + 1] - p[1]) + (gr[k + 2] - p[2]) * (gr[k + 2] - p[2]);
            if f < f1 {
                b2 = b1;
                f2 = f1;
                b1 = i;
                f1 = f;
            } else if f < f2 {
                b2 = i;
                f2 = f;
            }
            k += 3;
            i += 1;
        }
        let _ = f2;
        let mut best: Option<(f64, f64, D2, f64)> = None;
        for idx in [b1, b2] {
            if idx < 0 {
                continue;
            }
            let idx = idx as usize;
            let r = self.newton(b, p, u0 + du * (idx / (self.mv + 1)) as f64, v0 + dv * (idx % (self.mv + 1)) as f64);
            if best.as_ref().is_none_or(|bb| r.3 < bb.3) {
                best = Some(r);
            }
        }
        let Some((u, v, dd, f)) = best else {
            return Closest { p: [f64::NAN; 3], n: [f64::NAN; 3], d: f64::NAN, uv: None };
        };
        let n = cross(dd.su, dd.sv);
        let nl0 = len(n);
        let nl = if nl0 != 0.0 { nl0 } else { 1.0 };
        Closest { p: dd.p, n: n.map(|x| x / nl), d: f.sqrt(), uv: Some([u, v]) }
    }
}

/// `curvatureRadius(s, p, step)`: the smallest radius of curvature near p (for the mesh size field): exact for the sphere,
/// torus and cone; otherwise from how fast the exact normal turns over a step along three tangent directions 60° apart.
/// Infinity when flat.
pub fn curvature_radius(s: &Surface, p: V3, step: f64) -> f64 {
    curvature_radius_with(&Projector::new(s), p, step)
}

/// `curvatureRadius` with a projector already built.
pub fn curvature_radius_with(pj: &Projector, p: V3, step: f64) -> f64 {
    match &pj.s.kind {
        Kind::Sphere { r, .. } => return *r,
        Kind::Torus { r, .. } => return *r,
        _ => {}
    }
    let c = pj.project(p);
    if let Kind::Cone { o, d, r0, k } = &pj.s.kind {
        let q = sub(c.p, *o);
        let t = dot(q, *d);
        return (r0 + k * t) * js::hypot2(1.0, *k);
    }
    let t1 = perp(c.n);
    let t2 = cross(c.n, t1);
    let mut k = 0.0_f64;
    for a in [0.0, std::f64::consts::PI / 3.0, 2.0 * std::f64::consts::PI / 3.0] {
        let dir = [0, 1, 2].map(|i| js::cos(a) * t1[i] + js::sin(a) * t2[i]);
        let q = pj.project([0, 1, 2].map(|i| c.p[i] + step * dir[i]).into());
        let moved = len(sub(q.p, c.p));
        if moved < 0.2 * step {
            continue;
        }
        let sg = if dot(q.n, c.n) < 0.0 { -1.0 } else { 1.0 };
        k = js::max(k, len(sub(q.n.map(|x| sg * x), c.n)) / moved);
    }
    if k > 0.0 { 1.0 / k } else { f64::INFINITY }
}

// ───────────────────────────────────────────────────────────────────────────────────── reading

fn v3_of(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([jv::finite(a.first())?, jv::finite(a.get(1))?, jv::finite(a.get(2))?])
}
fn arr_of(v: Option<&Value>, n: usize) -> Option<Vec<f64>> {
    let a = v?.as_array()?;
    if a.len() != n {
        return None;
    }
    a.iter().map(|x| jv::finite(Some(x))).collect()
}
fn num_of(v: Option<&Value>) -> Option<f64> {
    jv::as_num(v)
}
fn int_of(v: Option<&Value>) -> Option<usize> {
    let x = num_of(v)?;
    if js::is_integer(x) && x >= 0.0 && x < 1e9 { Some(x as usize) } else { None }
}

fn read_curve(c: Option<&Value>) -> Option<Curve> {
    let c = c.filter(|x| x.is_object())?;
    match c.get("kind").and_then(Value::as_str)? {
        "line" => Some(Curve::Line { o: v3_of(c.get("o"))?, d: v3_of(c.get("d"))? }),
        "circle" => {
            let r = num_of(c.get("r")).filter(|r| *r > 0.0)?;
            Some(Curve::Circle { c: v3_of(c.get("c"))?, x: v3_of(c.get("x"))?, y: v3_of(c.get("y"))?, r })
        }
        "ellipse" => {
            let a = num_of(c.get("a")).filter(|r| *r > 0.0)?;
            let b = num_of(c.get("b")).filter(|r| *r > 0.0)?;
            Some(Curve::Ellipse { c: v3_of(c.get("c"))?, x: v3_of(c.get("x"))?, y: v3_of(c.get("y"))?, a, b })
        }
        "nurbs" => {
            let deg = int_of(c.get("deg")).filter(|d| (1..=25).contains(d))?;
            let pl = c.get("P")?.as_array()?.len();
            if pl % 3 != 0 || pl / 3 <= deg || pl > 30000 {
                return None;
            }
            let p = arr_of(c.get("P"), pl)?;
            let k = arr_of(c.get("k"), pl / 3 + deg + 1)?;
            let w = match c.get("W") {
                None | Some(Value::Null) => None,
                Some(_) => Some(arr_of(c.get("W"), pl / 3)?),
            };
            Some(Curve::Nurbs { deg, k, p, w })
        }
        _ => None,
    }
}

/// `readSurface(s)`: a surface record from an untrusted source (sizes and numbers checked) → the record or None.
pub fn read_surface(s: &Value) -> Option<Surface> {
    if !s.is_object() {
        return None;
    }
    let ty = s.get("type").and_then(Value::as_str)?;
    if !EXACT_TYPES.contains(&ty) {
        return None;
    }
    let rg = arr_of(s.get("range"), 4)?;
    let range = [rg[0], rg[1], rg[2], rg[3]];
    let kind = match ty {
        "sphere" => Kind::Sphere { c: v3_of(s.get("c"))?, r: num_of(s.get("r")).filter(|r| *r > 0.0)? },
        "cone" => {
            let k = jv::finite(s.get("k"))?;
            if !(k.abs() > 1e-9) {
                return None;
            }
            Kind::Cone { o: v3_of(s.get("o"))?, d: v3_of(s.get("d"))?, r0: jv::finite(s.get("r0"))?, k }
        }
        "torus" => Kind::Torus {
            c: v3_of(s.get("c"))?,
            d: v3_of(s.get("d"))?,
            big_r: num_of(s.get("R")).filter(|r| *r > 0.0)?,
            r: num_of(s.get("r")).filter(|r| *r > 0.0)?,
        },
        "revolution" => Kind::Revolution { o: v3_of(s.get("o"))?, d: v3_of(s.get("d"))?, curve: read_curve(s.get("curve"))? },
        "extrusion" => Kind::Extrusion { d: v3_of(s.get("d"))?, curve: read_curve(s.get("curve"))? },
        _ => {
            let (ud, vd) = (int_of(s.get("ud")).filter(|d| (1..=25).contains(d))?, int_of(s.get("vd")).filter(|d| (1..=25).contains(d))?);
            let (nu, nv) = (int_of(s.get("nu"))?, int_of(s.get("nv"))?);
            if nu <= ud || nv <= vd || nu * nv > 40000 {
                return None;
            }
            let p = arr_of(s.get("P"), 3 * nu * nv)?;
            let uk = arr_of(s.get("uk"), nu + ud + 1)?;
            let vk = arr_of(s.get("vk"), nv + vd + 1)?;
            let w = match s.get("W") {
                None | Some(Value::Null) => None,
                Some(_) => Some(arr_of(s.get("W"), nu * nv)?),
            };
            Kind::BSpline(Box::new(BSpline { ud, vd, nu, nv, uk, vk, p, w }))
        }
    };
    Some(Surface { kind, range })
}
