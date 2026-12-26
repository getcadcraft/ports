//! acis/geom.js — the surfaces and curves cc-acis draws, as maps between 3D and their own (u, v) (docs/ACIS-READER.md
//! § 6). Ported from `modelcraft-v0.16.0/app/acis/geom.js` (shipped unchanged by CadCraft, ModelCraft and PartCraft).
//! Our own parameterisations (for display only; they need not be ACIS's).
//!
//! The JS returns objects holding closures (`eval`, `inv`, `normal`); here [`Surf`] holds the same data and has them as
//! methods. [`AcisSurface`] is what `model.js` `decode` gives for a surface record (the decoder itself is not ported).

use crate::js;
use crate::jsmath::JsMath;

pub type V3 = [f64; 3];
pub const TAU: f64 = 2.0 * core::f64::consts::PI;

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `Math.hypot(a0, a1, a2)`.
pub fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
pub fn dist(a: V3, b: V3) -> f64 {
    js::hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}
/// The unit vector, or None for a zero (shorter than 1e-300) vector.
pub fn unit(a: V3) -> Option<V3> {
    let l = len(a);
    if l > 1e-300 { Some([a[0] / l, a[1] / l, a[2] / l]) } else { None }
}
/// A unit vector at right angles to n.
pub fn perp(n: V3) -> Option<V3> {
    let a = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(n, a))
}
/// u (unit or None) made at right angles to n, else any perpendicular.
fn ortho(n: V3, u: Option<V3>) -> V3 {
    if let Some(u) = u {
        if let Some(w) = unit(sub(u, mul(n, dot(u, n)))) {
            return w;
        }
    }
    // (the JS would throw on a null here; n is a unit vector at every call, so perp is never null)
    perp(n).unwrap_or([0.0; 3])
}

/// A bs3_surface / bs3_curve: `ctrl` are [x, y, z, w] (surfaces u-major); curves have no `deg_v`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bs3 {
    pub rational: bool,
    pub deg_u: usize,
    pub deg_v: Option<usize>,
    pub knots_u: Vec<f64>,
    pub knots_v: Vec<f64>,
    pub ctrl: Vec<[f64; 4]>,
    pub nu: usize,
    pub nv: usize,
}

/// A surface as `decode` returns it (docs § 4): `normal`, `major`, … as in model.js.
#[derive(Clone, Debug, PartialEq)]
pub enum AcisSurface {
    Plane { root: V3, normal: V3, udir: Option<V3>, reverse_v: bool },
    Cone { centre: V3, normal: V3, major: V3, ratio: f64, sin: f64, cos: f64, u_scale: Option<f64>, reverse_u: bool },
    Sphere { centre: V3, radius: f64, origin: Option<V3>, pole: Option<V3>, reverse_v: bool },
    Torus { centre: V3, normal: V3, major: f64, minor: f64, origin: Option<V3>, reverse_v: bool },
    Spline { reversed: bool, bs: Option<Bs3>, subtype: String },
    Other { name: String },
}

impl AcisSurface {
    /// The JS `type` string.
    pub fn type_name(&self) -> &'static str {
        match self {
            AcisSurface::Plane { .. } => "plane",
            AcisSurface::Cone { .. } => "cone",
            AcisSurface::Sphere { .. } => "sphere",
            AcisSurface::Torus { .. } => "torus",
            AcisSurface::Spline { .. } => "spline",
            AcisSurface::Other { .. } => "other",
        }
    }
}

/// A curve as `decode` returns it.
#[derive(Clone, Debug, PartialEq)]
pub enum AcisCurve {
    Straight { root: V3, dir: V3 },
    Ellipse { centre: V3, normal: V3, major: V3, ratio: f64 },
    Intcurve { reversed: bool, bs: Option<Bs3>, subtype: String },
    Other { name: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfType {
    Plane,
    Cone,
    Sphere,
    Torus,
    Spline,
}

impl SurfType {
    pub fn name(self) -> &'static str {
        match self {
            SurfType::Plane => "plane",
            SurfType::Cone => "cone",
            SurfType::Sphere => "sphere",
            SurfType::Torus => "torus",
            SurfType::Spline => "spline",
        }
    }
}

/// The per-kind data of a [`Surf`].
#[derive(Clone, Debug)]
enum Data {
    Plane { o: V3, u: V3, v: V3, n: V3 },
    Cone { c: V3, x: V3, y: V3, n: V3, r: f64, rm: f64, t: f64 },
    Sphere { c: V3, x: V3, y: V3, z: V3, r: f64, inside: f64 },
    Torus { c: V3, x: V3, y: V3, n: V3, a: f64, b: f64, inside: f64 },
    Spline { bs: Bs3, u0: f64, u1: f64, v0: f64, v1: f64, grid: Vec<(f64, f64, V3)>, du: f64, dv: f64, reversed: bool },
}

/// A surface as a map between 3D and its own (u, v): `eval`, `inv`, `normal`, with `periodic_u` / `periodic_v` (0 or
/// 2π), `poles` ([vLow, vHigh]; `None` entries are null), `curved`, `scale_u` / `scale_v` (length per unit of u / v) and,
/// for a spline, `domain` [u0, u1, v0, v1] and `size`.
#[derive(Clone, Debug)]
pub struct Surf {
    pub kind: SurfType,
    pub curved: bool,
    pub periodic_u: f64,
    pub periodic_v: f64,
    /// `Some([lo, hi])` where a pole / apex exists (each end may be null); None = JS `null`.
    pub poles: Option<[Option<f64>; 2]>,
    pub scale_u: f64,
    pub scale_v: f64,
    pub domain: Option<[f64; 4]>,
    pub size: f64,
    data: Data,
}

impl Surf {
    pub fn eval(&self, u: f64, v: f64) -> V3 {
        match &self.data {
            Data::Plane { o, u: uu, v: vv, .. } => {
                [o[0] + uu[0] * u + vv[0] * v, o[1] + uu[1] * u + vv[1] * v, o[2] + uu[2] * u + vv[2] * v]
            }
            Data::Cone { c, x, y, n, r, rm, t } => {
                let q = 1.0 + (v * t) / r;
                let cc = u.jcos() * r * q;
                let d = u.jsin() * rm * q;
                [c[0] + x[0] * cc + y[0] * d + n[0] * v, c[1] + x[1] * cc + y[1] * d + n[1] * v, c[2] + x[2] * cc + y[2] * d + n[2] * v]
            }
            Data::Sphere { c, x, y, z, r, .. } => {
                let cv = v.jcos() * r;
                let a = u.jcos() * cv;
                let b = u.jsin() * cv;
                let zz = v.jsin() * r;
                [c[0] + x[0] * a + y[0] * b + z[0] * zz, c[1] + x[1] * a + y[1] * b + z[1] * zz, c[2] + x[2] * a + y[2] * b + z[2] * zz]
            }
            Data::Torus { c, x, y, n, a, b, .. } => {
                let w = a + b * v.jcos();
                let aa = u.jcos() * w;
                let bb = u.jsin() * w;
                let z = b * v.jsin();
                [c[0] + x[0] * aa + y[0] * bb + n[0] * z, c[1] + x[1] * aa + y[1] * bb + n[1] * z, c[2] + x[2] * aa + y[2] * bb + n[2] * z]
            }
            Data::Spline { bs, u0, u1, v0, v1, .. } => bs_surf_eval(bs, js::min(*u1, js::max(*u0, u)), js::min(*v1, js::max(*v0, v))),
        }
    }

    /// The (u, v) of a 3D point (the nearest, for a spline).
    pub fn inv(&self, p: V3) -> [f64; 2] {
        match &self.data {
            Data::Plane { o, u, v, .. } => {
                let d = sub(p, *o);
                [dot(d, *u), dot(d, *v)]
            }
            Data::Cone { c, x, y, n, r, rm, .. } => {
                let d = sub(p, *c);
                let h = dot(d, *n);
                [(dot(d, *y) / rm).jatan2(dot(d, *x) / r), h]
            }
            Data::Sphere { c, x, y, z, .. } => {
                let d = sub(p, *c);
                let (xx, yy, zz) = (dot(d, *x), dot(d, *y), dot(d, *z));
                [yy.jatan2(xx), zz.jatan2(js::hypot2(xx, yy))]
            }
            Data::Torus { c, x, y, n, a, .. } => {
                let d = sub(p, *c);
                let (xx, yy, zz) = (dot(d, *x), dot(d, *y), dot(d, *n));
                let q = js::hypot2(xx, yy);
                [yy.jatan2(xx), zz.jatan2(q - a)]
            }
            Data::Spline { u0, u1, v0, v1, grid, .. } => {
                let Some(first) = grid.first() else { return [f64::NAN, f64::NAN] };
                let mut best = first;
                let mut bd = f64::INFINITY;
                for g in grid {
                    let d = dist(g.2, p);
                    if d < bd {
                        bd = d;
                        best = g;
                    }
                }
                let (mut u, mut v) = (best.0, best.1);
                // Newton on the distance (Gauss–Newton with the partials)
                for _ in 0..30 {
                    let pp = self.eval(u, v);
                    let [a, b] = self.partials(u, v);
                    let r = sub(p, pp);
                    let (aa, ab, bb, ra, rb) = (dot(a, a), dot(a, b), dot(b, b), dot(r, a), dot(r, b));
                    let det = aa * bb - ab * ab;
                    if !(det.abs() > 1e-300) {
                        break;
                    }
                    let su = (ra * bb - rb * ab) / det;
                    let sv = (rb * aa - ra * ab) / det;
                    u = js::min(*u1, js::max(*u0, u + su));
                    v = js::min(*v1, js::max(*v0, v + sv));
                    if su.abs() < (u1 - u0) * 1e-12 && sv.abs() < (v1 - v0) * 1e-12 {
                        break;
                    }
                }
                [u, v]
            }
        }
    }

    /// The partials of a spline surface by central differences.
    fn partials(&self, u: f64, v: f64) -> [V3; 2] {
        if let Data::Spline { u0, u1, v0, v1, du, dv, .. } = &self.data {
            let _ = (u0, u1, v0, v1);
            return [
                mul(sub(self.eval(u + du, v), self.eval(u - du, v)), 1.0 / (2.0 * du)),
                mul(sub(self.eval(u, v + dv), self.eval(u, v - dv)), 1.0 / (2.0 * dv)),
            ];
        }
        [[0.0; 3]; 2]
    }

    /// The outward normal, the surface's natural side.
    pub fn normal(&self, u: f64, v: f64) -> V3 {
        match &self.data {
            Data::Plane { n, .. } => *n,
            Data::Cone { x, y, n, r, rm, t, .. } => {
                let q = 1.0 + (v * t) / r;
                let pu = add(mul(*x, -u.jsin() * r * q), mul(*y, u.jcos() * rm * q));
                let ph = add(*n, mul(add(mul(*x, u.jcos() * r), mul(*y, u.jsin() * rm)), t / r));
                let Some(mut nn) = unit(cross(pu, ph)) else { return *n };
                let radial = add(mul(*x, u.jcos()), mul(*y, u.jsin()));
                if dot(nn, radial) * js::sign(js::or(q, 1.0)) < 0.0 {
                    nn = mul(nn, -1.0);
                }
                nn
            }
            Data::Sphere { x, y, z, inside, .. } => {
                mul(add(add(mul(*x, u.jcos() * v.jcos()), mul(*y, u.jsin() * v.jcos())), mul(*z, v.jsin())), *inside)
            }
            Data::Torus { x, y, n, inside, .. } => {
                mul(add(add(mul(*x, u.jcos() * v.jcos()), mul(*y, u.jsin() * v.jcos())), mul(*n, v.jsin())), *inside)
            }
            Data::Spline { reversed, .. } => {
                let [a, b] = self.partials(u, v);
                let nn = unit(cross(a, b)).unwrap_or([0.0, 0.0, 1.0]);
                if *reversed { mul(nn, -1.0) } else { nn }
            }
        }
    }

    /// A cone's radius at height h (`radiusAt`); 0 for the others.
    pub fn radius_at(&self, h: f64) -> f64 {
        match &self.data {
            Data::Cone { r, t, .. } => r * (1.0 + (h * t) / r).abs(),
            _ => 0.0,
        }
    }

    /// A sphere's `atPole(p)`: p lies on its axis.
    pub fn at_pole(&self, p: V3) -> bool {
        match &self.data {
            Data::Sphere { c, x, y, r, .. } => {
                let d = sub(p, *c);
                js::hypot2(dot(d, *x), dot(d, *y)) < r * 1e-9
            }
            _ => false,
        }
    }
}

/// The surface record as a map between 3D and its (u, v) (`surfaceOf(s, sign)`); None where it has no usable shape.
pub fn surface_of(s: &AcisSurface, sign: f64) -> Option<Surf> {
    match s {
        AcisSurface::Plane { root, normal, udir, .. } => {
            let n = unit(*normal)?;
            let u = ortho(n, udir.and_then(unit));
            let v = cross(n, u);
            Some(Surf {
                kind: SurfType::Plane,
                curved: false,
                periodic_u: 0.0,
                periodic_v: 0.0,
                poles: None,
                scale_u: 1.0,
                scale_v: 1.0,
                domain: None,
                size: 0.0,
                data: Data::Plane { o: *root, u, v, n },
            })
        }
        AcisSurface::Cone { centre, normal, major, ratio, sin, cos, .. } => {
            // base ellipse: centre C, axis N, major axis M (|M| = R), minor = ratio·R along N × M; the radius grows by
            // tan(angle) per unit along the axis — with `sign` = ±1 because the angle's sign convention is a spec gap
            let n = unit(*normal)?;
            let r = len(*major);
            if !(r > 1e-300) || !(ratio.abs() > 1e-12) {
                return None;
            }
            let x = ortho(n, unit(*major));
            let y = cross(n, x);
            let rm = r * ratio;
            if !(cos.abs() > 1e-12) {
                return None;
            }
            let t = sign * sin / cos;
            let cyl = t.abs() < 1e-12;
            let apex = if cyl { None } else { Some(-r / t) };
            let poles = match apex {
                None => None,
                Some(a) if a < 0.0 => Some([Some(a), None]),
                Some(a) => Some([None, Some(a)]),
            };
            Some(Surf {
                kind: SurfType::Cone,
                curved: true,
                periodic_u: TAU,
                periodic_v: 0.0,
                poles,
                scale_u: r,
                scale_v: 1.0,
                domain: None,
                size: 0.0,
                data: Data::Cone { c: *centre, x, y, n, r, rm, t },
            })
        }
        AcisSurface::Sphere { centre, radius, origin, pole, .. } => {
            let r = radius.abs();
            if !(r > 1e-300) {
                return None;
            }
            let z = unit(pole.unwrap_or([0.0, 0.0, 1.0])).unwrap_or([0.0, 0.0, 1.0]);
            let x = ortho(z, origin.and_then(unit));
            let y = cross(z, x);
            let inside = if *radius < 0.0 { -1.0 } else { 1.0 };
            Some(Surf {
                kind: SurfType::Sphere,
                curved: true,
                periodic_u: TAU,
                periodic_v: 0.0,
                poles: Some([Some(-core::f64::consts::FRAC_PI_2), Some(core::f64::consts::FRAC_PI_2)]),
                scale_u: r,
                scale_v: r,
                domain: None,
                size: 0.0,
                data: Data::Sphere { c: *centre, x, y, z, r, inside },
            })
        }
        AcisSurface::Torus { centre, normal, major, minor, origin, .. } => {
            let n = unit(*normal)?;
            let (a, b) = (major.abs(), minor.abs());
            if !(b > 1e-300) {
                return None;
            }
            let x = ortho(n, origin.and_then(unit));
            let y = cross(n, x);
            let inside = if *minor < 0.0 { -1.0 } else { 1.0 };
            Some(Surf {
                kind: SurfType::Torus,
                curved: true,
                periodic_u: TAU,
                periodic_v: TAU,
                poles: None,
                scale_u: a + b,
                scale_v: b,
                domain: None,
                size: 0.0,
                data: Data::Torus { c: *centre, x, y, n, a, b, inside },
            })
        }
        AcisSurface::Spline { reversed, bs, .. } => {
            let bs = bs.as_ref()?;
            let deg_v = bs.deg_v?;
            let u0 = *bs.knots_u.get(bs.deg_u)?;
            let u1 = *bs.knots_u.get(bs.knots_u.len().checked_sub(1 + bs.deg_u)?)?;
            let v0 = *bs.knots_v.get(deg_v)?;
            let v1 = *bs.knots_v.get(bs.knots_v.len().checked_sub(1 + deg_v)?)?;
            if !(u1 > u0) || !(v1 > v0) {
                return None;
            }
            let ev = |u: f64, v: f64| bs_surf_eval(bs, js::min(u1, js::max(u0, u)), js::min(v1, js::max(v0, v)));
            // a sample grid for the first guess of the inverse and for the size
            let g = 24usize;
            let mut grid: Vec<(f64, f64, V3)> = Vec::new();
            let mut size = 0.0f64;
            for i in 0..=g {
                for j in 0..=g {
                    let u = u0 + ((u1 - u0) * i as f64) / g as f64;
                    let v = v0 + ((v1 - v0) * j as f64) / g as f64;
                    grid.push((u, v, ev(u, v)));
                }
            }
            let first = grid.first().map(|x| x.2)?;
            for gp in &grid {
                size = js::max(size, dist(gp.2, first));
            }
            let (du, dv) = ((u1 - u0) * 1e-6, (v1 - v0) * 1e-6);
            let len_u = js::max(1e-12, dist(ev(u0, (v0 + v1) / 2.0), ev(u1, (v0 + v1) / 2.0))) / (u1 - u0);
            let len_v = js::max(1e-12, dist(ev((u0 + u1) / 2.0, v0), ev((u0 + u1) / 2.0, v1))) / (v1 - v0);
            Some(Surf {
                kind: SurfType::Spline,
                curved: true,
                periodic_u: 0.0,
                periodic_v: 0.0,
                poles: None,
                scale_u: len_u,
                scale_v: len_v,
                domain: Some([u0, u1, v0, v1]),
                size,
                data: Data::Spline { bs: bs.clone(), u0, u1, v0, v1, grid, du, dv, reversed: *reversed },
            })
        }
        AcisSurface::Other { .. } => None,
    }
}

fn knot(u: &[f64], i: usize) -> f64 {
    u.get(i).copied().unwrap_or(f64::NAN)
}

/// Knot span index for t (clamped vector, degree p, n control points).
fn span(u: &[f64], p: usize, n: usize, t: f64) -> usize {
    if t >= knot(u, n) {
        return n.saturating_sub(1);
    }
    if t <= knot(u, p) {
        return p;
    }
    let (mut lo, mut hi) = (p, n);
    while hi > lo + 1 {
        let m = (lo + hi) >> 1;
        if t < knot(u, m) {
            hi = m;
        } else {
            lo = m;
        }
    }
    lo
}

/// de Boor (Piegl–Tiller A2.1 / A4.1) on homogeneous points [x w, y w, z w, w].
fn de_boor(u: &[f64], p: usize, pts: &[[f64; 4]], k: usize, t: f64) -> [f64; 4] {
    let mut d: Vec<[f64; 4]> = Vec::with_capacity(p + 1);
    for j in 0..=p {
        let q = (k + j).checked_sub(p).and_then(|i| pts.get(i)).copied().unwrap_or([f64::NAN; 4]);
        d.push([q[0] * q[3], q[1] * q[3], q[2] * q[3], q[3]]);
    }
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let den = knot(u, i + p - r + 1) - knot(u, i);
            let a = if den > 0.0 { (t - knot(u, i)) / den } else { 0.0 };
            let x = d[j - 1];
            let y = d[j];
            d[j] = [(1.0 - a) * x[0] + a * y[0], (1.0 - a) * x[1] + a * y[1], (1.0 - a) * x[2] + a * y[2], (1.0 - a) * x[3] + a * y[3]];
        }
    }
    d[p]
}

/// The point of a B-spline curve at t.
pub fn bs_eval(bs: &Bs3, t: f64) -> V3 {
    let n = bs.nu;
    let p = bs.deg_u;
    let u = &bs.knots_u;
    let h = de_boor(u, p, &bs.ctrl, span(u, p, n, t), t);
    let w = js::or(h[3], 1.0);
    [h[0] / w, h[1] / w, h[2] / w]
}

/// The point of a B-spline surface at (u, v).
pub fn bs_surf_eval(bs: &Bs3, u: f64, v: f64) -> V3 {
    let (nu, nv) = (bs.nu, bs.nv);
    let p = bs.deg_u;
    let q = bs.deg_v.unwrap_or(0);
    let (uu, vv) = (&bs.knots_u, &bs.knots_v);
    let ku = span(uu, p, nu, u);
    let kv = span(vv, q, nv, v);
    // first along v for each of the p + 1 rows that matter, then along u
    let mut rows: Vec<[f64; 4]> = vec![[f64::NAN; 4]; ku + 1];
    for i in ku.saturating_sub(p)..=ku {
        let row: Vec<[f64; 4]> = bs.ctrl.iter().skip(i * nv).take(nv).copied().collect();
        let h = de_boor(vv, q, &row, kv, v);
        let w = js::or(h[3], 1.0);
        if let Some(slot) = rows.get_mut(i) {
            *slot = [h[0] / w, h[1] / w, h[2] / w, h[3]];
        }
    }
    let h = de_boor(uu, p, &rows, ku, u);
    let w = js::or(h[3], 1.0);
    [h[0] / w, h[1] / w, h[2] / w]
}

/// The B-spline surface with its control points read the other way round (v-major), for the order check (§ 4).
pub fn bs_transposed(bs: &Bs3) -> Bs3 {
    let mut ctrl = vec![[f64::NAN; 4]; bs.nu * bs.nv];
    // the file's list has nu·nv points; read as nv rows of nu: point (i, j) of the u-major view is file[j·nu + i]
    for i in 0..bs.nu {
        for j in 0..bs.nv {
            if let (Some(slot), Some(src)) = (ctrl.get_mut(i * bs.nv + j), bs.ctrl.get(j * bs.nu + i)) {
                *slot = *src;
            }
        }
    }
    Bs3 { ctrl, ..bs.clone() }
}
