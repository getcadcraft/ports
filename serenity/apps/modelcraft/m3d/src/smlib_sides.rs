//! kernel-smlib/sides.js — cc-kernel-smlib (MW.1443): a solid grown (`d > 0`) or shrunk (`d < 0`) SIDEWAYS only, its height
//! along `axis` kept. Plain data in and out (the topology shape of `bind_topo.cpp`). Ported from
//! `modelcraft-0.17.0/app/kernel-smlib/sides.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! The rule: every level section of the result (square to the axis) is the section of the source offset by `d` in its
//! plane. Each face is rebuilt: a plane moved along its normal by `d sqrt(1 - (n.a)^2)`; a cylinder parallel to the axis with
//! radius + d; a cone parallel to the axis with its apex moved; a cylinder square to the axis on one side only moved
//! sideways; a torus about the axis on one side of its tube only (major radius +- d); a sphere not covering its own top or
//! bottom point as an exact rational surface of revolution; anything else by points moved along their normals and a cubic
//! B-spline surface fitted to them (held to `max(|d| / 100, 0.001)`). Neighbouring faces are met by lengthening: each corner is
//! solved on all its new faces, each edge point on both.

use std::cell::OnceCell;

use crate::smlib_topo::*;

/// `SidesRefused(why, face)`: `why` is 'faces' (a face would be lost or added), 'turned' (a face turns over), 'cuts' (a wall
/// would cross another), 'fit' (no surface within the tolerance), 'whole' (a whole sphere or torus) or 'args'.
#[derive(Clone, Debug, PartialEq)]
pub struct SidesRefused {
    pub why: &'static str,
    pub face: String,
}

impl SidesRefused {
    pub fn new(why: &'static str, face: &str) -> SidesRefused {
        SidesRefused { why, face: face.to_string() }
    }
    /// The message the JavaScript error carries: `sides_<why>`.
    pub fn message(&self) -> String {
        format!("sides_{}", self.why)
    }
}

type R<T> = Result<T, SidesRefused>;

fn perp_to(z: V3) -> V3 {
    unit0(cross(z, if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))
}

/// `p - o` split along the axis `z`: `h`, `rho` and `e` (the unit radial direction; `None` on the axis).
struct Polar {
    h: f64,
    rho: f64,
    e: Option<V3>,
}
fn polar(p: V3, o: V3, z: V3) -> Polar {
    let d = sub(p, o);
    let h = dot(d, z);
    let r = sub(d, mul(z, h));
    let rho = len(r);
    Polar { h, rho, e: if rho > 1e-12 { Some(mul(r, 1.0 / rho)) } else { None } }
}

/// A flat array's element, `NaN` past the end (JavaScript's `undefined` read as a number).
fn g(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn gi(v: &[f64], i: i64) -> f64 {
    if i < 0 { f64::NAN } else { g(v, i as usize) }
}

// ------------------------------------------------------------------------------------------------ B-spline evaluation

/// The span of knot vector `k` (degree `p`, `n` control points) for `u`; outside the range the end span.
pub fn span_of(k: &[f64], p: usize, n: usize, u: f64) -> usize {
    let mut i = p;
    while i + 1 < n && u >= g(k, i + 1) {
        i += 1;
    }
    i
}
/// The non-zero basis functions of degree `p` at `u` on span `k`.
pub fn basis(kn: &[f64], p: usize, k: usize, u: f64) -> Vec<f64> {
    let mut n = vec![0.0; p + 1];
    n[0] = 1.0;
    let mut left = vec![0.0; p + 2];
    let mut right = vec![0.0; p + 2];
    for j in 1..=p {
        left[j] = u - gi(kn, k as i64 + 1 - j as i64);
        right[j] = g(kn, k + j) - u;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let t = if den != 0.0 { n[r] / den } else { 0.0 };
            n[r] = saved + right[r + 1] * t;
            saved = left[j - r] * t;
        }
        n[j] = saved;
    }
    n
}
/// A point of a B-spline surface record at `(u, v)`.
pub fn surface_point(s: &Surf, u: f64, v: f64) -> V3 {
    let (du, dv, nu, nv) = (s.du, s.dv, s.nu, s.nv);
    let a = span_of(&s.ku, du, nu, u);
    let b = span_of(&s.kv, dv, nv, v);
    let nu_b = basis(&s.ku, du, a, u);
    let nv_b = basis(&s.kv, dv, b, v);
    let (mut x, mut y, mut z, mut ww) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..=du {
        for j in 0..=dv {
            let k = (a as i64 - du as i64 + i as i64) * nv as i64 + (b as i64 - dv as i64 + j as i64);
            let wt = if !s.w.is_empty() { gi(&s.w, k) } else { 1.0 };
            let f = nu_b[i] * nv_b[j] * wt;
            x += f * gi(&s.cps, 3 * k);
            y += f * gi(&s.cps, 3 * k + 1);
            z += f * gi(&s.cps, 3 * k + 2);
            ww += f;
        }
    }
    [x / ww, y / ww, z / ww]
}

// ------------------------------------------------------------------------------------------------ source surfaces

/// A surface record as `{ uv(p), at(u, v), normal(u, v), periodic }`.
pub struct Param {
    s: Surf,
    x: V3,
    y: V3,
    z: V3,
    grid: OnceCell<Vec<(f64, f64, V3)>>,
    pub periodic: [bool; 2],
}

impl Param {
    pub fn new(s: &Surf) -> R<Param> {
        let (x, y) = (unit0(s.x), unit0(s.y));
        let periodic = match s.kind {
            SKind::Nurbs | SKind::Plane => [false, false],
            SKind::Cylinder | SKind::Cone | SKind::Sphere => [true, false],
            SKind::Torus => [true, true],
            SKind::Other => return Err(SidesRefused::new("faces", "")),
        };
        Ok(Param { s: s.clone(), x, y, z: unit0(cross(x, y)), grid: OnceCell::new(), periodic })
    }
    fn radial(&self, u: f64) -> V3 {
        add(mul(self.x, cos(u)), mul(self.y, sin(u)))
    }
    fn ang(&self, e: V3) -> f64 {
        libm::atan2(dot(e, self.y), dot(e, self.x))
    }
    fn nat(&self, u: f64, v: f64) -> V3 {
        add(mul(self.radial(u), cos(v)), mul(self.z, sin(v)))
    }
    fn nurbs_ranges(&self) -> (f64, f64, f64, f64) {
        let s = &self.s;
        (g(&s.ku, s.du), g(&s.ku, s.nu), g(&s.kv, s.dv), g(&s.kv, s.nv))
    }
    pub fn at(&self, u: f64, v: f64) -> V3 {
        let s = &self.s;
        match s.kind {
            SKind::Nurbs => surface_point(s, u, v),
            SKind::Plane => add(s.o, add(mul(self.x, u), mul(self.y, v))),
            SKind::Cylinder => add(s.o, add(mul(self.z, v), mul(self.radial(u), s.r))),
            SKind::Cone => add(s.o, add(mul(self.z, v), mul(self.radial(u), v * libm::tan(s.a)))),
            SKind::Sphere => add(s.o, mul(self.nat(u, v), s.r)),
            _ => add(add(s.o, mul(self.radial(u), s.big_r)), mul(self.nat(u, v), s.r)),
        }
    }
    pub fn normal(&self, u: f64, v: f64) -> V3 {
        let s = &self.s;
        match s.kind {
            SKind::Nurbs => {
                let (u0, u1, v0, v1) = self.nurbs_ranges();
                let (hu, hv) = ((u1 - u0) * 1e-6, (v1 - v0) * 1e-6);
                unit0(cross(sub(self.at(u + hu, v), self.at(u - hu, v)), sub(self.at(u, v + hv), self.at(u, v - hv))))
            }
            SKind::Plane => unit0(cross(self.x, self.y)),
            SKind::Cylinder => self.radial(u),
            SKind::Cone => sub(mul(self.radial(u), cos(s.a)), mul(self.z, sin(s.a))),
            _ => self.nat(u, v),
        }
    }
    pub fn uv(&self, p: V3) -> V2 {
        let s = &self.s;
        match s.kind {
            SKind::Nurbs => self.nurbs_uv(p),
            SKind::Plane => [dot(sub(p, s.o), self.x), dot(sub(p, s.o), self.y)],
            SKind::Cylinder | SKind::Cone => {
                let q = polar(p, s.o, self.z);
                [q.e.map_or(0.0, |e| self.ang(e)), q.h]
            }
            SKind::Sphere => {
                let q = polar(p, s.o, self.z);
                [q.e.map_or(0.0, |e| self.ang(e)), libm::atan2(q.h, q.rho)]
            }
            _ => {
                let q = polar(p, s.o, self.z);
                [q.e.map_or(0.0, |e| self.ang(e)), libm::atan2(q.h, q.rho - s.big_r)]
            }
        }
    }
    fn nurbs_uv(&self, p: V3) -> V2 {
        let (u0, u1, v0, v1) = self.nurbs_ranges();
        let (hu, hv) = ((u1 - u0) * 1e-6, (v1 - v0) * 1e-6);
        let grid = self.grid.get_or_init(|| {
            let mut gr = Vec::new();
            for i in 0..=32 {
                for j in 0..=32 {
                    let u = u0 + ((u1 - u0) * i as f64) / 32.0;
                    let v = v0 + ((v1 - v0) * j as f64) / 32.0;
                    gr.push((u, v, self.at(u, v)));
                }
            }
            gr
        });
        let mut best = grid[0];
        let mut bd = f64::INFINITY;
        for gp in grid {
            let d = dist(gp.2, p);
            if d < bd {
                bd = d;
                best = *gp;
            }
        }
        let (mut u, mut v) = (best.0, best.1);
        for _ in 0..30 {
            let q = self.at(u, v);
            let su = mul(sub(self.at(u + hu, v), self.at(u - hu, v)), 0.5 / hu);
            let sv = mul(sub(self.at(u, v + hv), self.at(u, v - hv)), 0.5 / hv);
            let r = sub(p, q);
            let (a, b, c) = (dot(su, su), dot(su, sv), dot(sv, sv));
            let det = a * c - b * b;
            if !(det > 1e-20 * (a * c + 1e-20)) {
                break;
            }
            let du = (c * dot(su, r) - b * dot(sv, r)) / det;
            let dv = (a * dot(sv, r) - b * dot(su, r)) / det;
            u += du;
            v += dv;
            if du.abs() < 1e-12 * (u1 - u0) && dv.abs() < 1e-12 * (v1 - v0) {
                break;
            }
        }
        [u, v]
    }
}

// ------------------------------------------------------------------------------------------------ fitting

/// The narrowest range of angles holding every angle of the list (radians): `[lo, hi]`, or `[0, TAU]` when they go round.
pub fn arc_range(list: &[f64]) -> V2 {
    let mut a: Vec<f64> = list.iter().map(|x| ((x % TAU) + TAU) % TAU).collect();
    a.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    if a.is_empty() {
        return [f64::NAN, f64::NAN];
    }
    let n = a.len();
    let mut gap = a[0] + TAU - a[n - 1];
    let mut at = 0usize;
    for i in 1..n {
        if a[i] - a[i - 1] > gap {
            gap = a[i] - a[i - 1];
            at = i;
        }
    }
    if gap < 0.3 {
        return [0.0, TAU];
    }
    let lo = a[at];
    let hi = if at > 0 { a[at - 1] + TAU } else { a[n - 1] };
    [lo, hi]
}

/// Break points of one direction: the range cut at the given inner breaks, each piece in `n` equal cells.
pub fn cells(lo: f64, hi: f64, breaks: &[f64], n: usize) -> Vec<f64> {
    let mut inner: Vec<f64> = breaks.iter().copied().filter(|b| *b > lo + 1e-9 && *b < hi - 1e-9).collect();
    inner.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut marks = vec![lo];
    marks.extend(inner);
    marks.push(hi);
    let mut out = vec![lo];
    for i in 0..marks.len() - 1 {
        let m = 1f64.max(((n as f64 * (marks[i + 1] - marks[i])) / (hi - lo)).ceil()) as usize;
        for k in 1..=m {
            out.push(marks[i] + ((marks[i + 1] - marks[i]) * k as f64) / m as f64);
        }
    }
    out
}

pub fn hermite_knots(b: &[f64]) -> Vec<f64> {
    let first = b[0];
    let last = b[b.len() - 1];
    let mut out = vec![first, first, first, first];
    for x in &b[1..b.len() - 1] {
        out.extend([*x, *x, *x]);
    }
    out.extend([last, last, last, last]);
    out
}

/// A piecewise cubic surface through `f` at the break points, with `f`'s derivatives taken inside each cell (so a crease on a
/// break stays a crease).
pub fn hermite_surface(f: &dyn Fn(f64, f64) -> V3, uu: &[f64], vv: &[f64]) -> Surf {
    let nu = 3 * (uu.len() - 1) + 1;
    let nv = 3 * (vv.len() - 1) + 1;
    let mut cps = vec![0.0; nu * nv * 3];
    let mut put = |i: i64, j: i64, p: V3| {
        let k = ((i * nv as i64 + j) * 3) as usize;
        if k + 2 < cps.len() {
            cps[k] = p[0];
            cps[k + 1] = p[1];
            cps[k + 2] = p[2];
        }
    };
    for a in 0..uu.len() - 1 {
        for b in 0..vv.len() - 1 {
            let (hu, hv) = (uu[a + 1] - uu[a], vv[b + 1] - vv[b]);
            let (eu, ev) = (hu * 1e-4, hv * 1e-4);
            for i in 0..2usize {
                for j in 0..2usize {
                    let (u, v) = (uu[a + i], vv[b + j]);
                    let su = if i == 1 { -1.0 } else { 1.0 };
                    let sv = if j == 1 { -1.0 } else { 1.0 };
                    // one-sided second-order differences, into the cell
                    let p = f(u, v);
                    let u1 = f(u + su * eu, v);
                    let u2 = f(u + 2.0 * su * eu, v);
                    let v1 = f(u, v + sv * ev);
                    let v2 = f(u, v + 2.0 * sv * ev);
                    let du = mul(add(add(mul(p, -3.0), mul(u1, 4.0)), mul(u2, -1.0)), su / (2.0 * eu));
                    let dv = mul(add(add(mul(p, -3.0), mul(v1, 4.0)), mul(v2, -1.0)), sv / (2.0 * ev));
                    let (cu, cv) = (eu * 10.0, ev * 10.0);
                    let duv =
                        mul(add(sub(f(u + su * cu, v + sv * cv), f(u + su * cu, v)), sub(p, f(u, v + sv * cv))), (su * sv) / (cu * cv));
                    let bu = mul(du, (su * hu) / 3.0);
                    let bv = mul(dv, (sv * hv) / 3.0);
                    let buv = mul(duv, (su * sv * hu * hv) / 9.0);
                    let ii = 3 * a as i64 + 3 * i as i64;
                    let jj = 3 * b as i64 + 3 * j as i64;
                    let (sui, svi) = (su as i64, sv as i64);
                    put(ii, jj, p);
                    put(ii + sui, jj, add(p, bu));
                    put(ii, jj + svi, add(p, bv));
                    put(ii + sui, jj + svi, add(add(p, bu), add(bv, buv)));
                }
            }
        }
    }
    Surf { kind: SKind::Nurbs, du: 3, dv: 3, nu, nv, ku: hermite_knots(uu), kv: hermite_knots(vv), cps, ..Surf::default() }
}

/// A cubic B-spline curve through `f(t)` at the break points: `(curve, [t0, tn])` as the topology writes an edge's curve.
pub fn hermite_curve(f: &dyn Fn(f64) -> R<V3>, tt: &[f64]) -> R<(Curve, V2)> {
    let mut cps: Vec<f64> = Vec::new();
    for a in 0..tt.len() - 1 {
        let (t0, t1) = (tt[a], tt[a + 1]);
        let h = t1 - t0;
        let e = h * 1e-4;
        let p0 = f(t0)?;
        let p1 = f(t1)?;
        let d0 = mul(add(add(mul(p0, -3.0), mul(f(t0 + e)?, 4.0)), mul(f(t0 + 2.0 * e)?, -1.0)), 1.0 / (2.0 * e));
        let d1 = mul(add(add(mul(p1, 3.0), mul(f(t1 - e)?, -4.0)), f(t1 - 2.0 * e)?), 1.0 / (2.0 * e));
        if a == 0 {
            cps.extend(p0);
        }
        cps.extend(add(p0, mul(d0, h / 3.0)));
        cps.extend(sub(p1, mul(d1, h / 3.0)));
        cps.extend(p1);
    }
    let c = Curve { kind: CKind::Nurbs, degree: 3, knots: hermite_knots(tt), cps, ..Curve::default() };
    Ok((c, [tt[0], tt[tt.len() - 1]]))
}

/// A sphere moved sideways: the meridian arc (radius `r` about `(R, 0)`, `R = +- d` off the axis) turned about the axis,
/// written exactly as a rational B-spline surface.
#[allow(clippy::too_many_arguments)]
pub fn revolved_arc(o: V3, z: V3, x: V3, big_r: f64, r: f64, u0: f64, u1: f64, v0: f64, v1: f64) -> Surf {
    let y = cross(z, x);
    struct Pt {
        t: f64,
        k: f64,
        w: f64,
    }
    let arc_cps = |a: f64, b: f64| {
        let n = 1f64.max(((b - a) / (std::f64::consts::PI / 2.0) - 1e-9).ceil()) as usize;
        let step = (b - a) / n as f64;
        let wm = cos(step / 2.0);
        let mut out: Vec<Pt> = Vec::new();
        let mut knots = vec![a, a, a];
        for i in 0..=n {
            let t = a + step * i as f64;
            out.push(Pt { t, k: 1.0, w: 1.0 });
            if i < n {
                out.push(Pt { t: t + step / 2.0, k: 1.0 / wm, w: wm });
                knots.push(a + step * (i + 1) as f64);
                knots.push(a + step * (i + 1) as f64);
            }
        }
        knots.push(b);
        (out, knots)
    };
    let (up, uk) = arc_cps(u0, u1);
    let (vp, vk) = arc_cps(v0, v1);
    let mut cps = Vec::new();
    let mut w = Vec::new();
    for u in &up {
        for v in &vp {
            let rho = big_r + r * v.k * cos(v.t);
            let h = r * v.k * sin(v.t);
            let e = add(mul(x, cos(u.t)), mul(y, sin(u.t)));
            cps.extend(add(o, add(mul(z, h), mul(e, rho * u.k))));
            w.push(u.w * v.w);
        }
    }
    Surf { kind: SKind::Nurbs, du: 2, dv: 2, nu: up.len(), nv: vp.len(), ku: uk, kv: vk, cps, w, ..Surf::default() }
}

// ------------------------------------------------------------------------------------------------ one face

type MapFn = Box<dyn Fn(V3) -> V3>;
type FootFn = Box<dyn Fn(V3) -> (V3, V3)>;

/// A face's new surface: `rec`, `out`, `path`, `dev` (fitted faces), `map(p)` (the point `p` of the source face goes to) and
/// `foot(q)` (the point of the new surface under `q` and its normal).
pub struct NewFace {
    pub rec: Surf,
    pub out: f64,
    pub path: &'static str,
    pub dev: Option<f64>,
    pub map: MapFn,
    pub foot: FootFn,
}

fn radial_map(o: V3, ax: V3, k: f64) -> MapFn {
    Box::new(move |p| match polar(p, o, ax).e {
        Some(e) => add(p, mul(e, k)),
        None => p,
    })
}
fn plane_foot(o: V3, n: V3) -> FootFn {
    Box::new(move |q| (sub(q, mul(n, dot(sub(q, o), n))), n))
}
fn cyl_foot(o: V3, z: V3, r: f64) -> FootFn {
    Box::new(move |q| {
        let c = polar(q, o, z);
        let e = c.e.unwrap_or_else(|| perp_to(z));
        (add(o, add(mul(z, c.h), mul(e, r))), e)
    })
}
fn ring_foot(o: V3, z: V3, big_r: f64, r: f64) -> FootFn {
    Box::new(move |q| {
        let c = polar(q, o, z);
        let e = c.e.unwrap_or_else(|| perp_to(z));
        let m = add(o, mul(e, big_r));
        let n = unit0(sub(q, m));
        (add(m, mul(n, r)), n)
    })
}

fn new_face(face: &Face, pts: &[V3], a: V3, d: f64, size: f64) -> R<NewFace> {
    let s = &face.s;
    let out = face.out;
    let name = face.name.as_str();
    let tol = (d.abs() / 100.0).max(1e-3);
    let par = Param::new(s)?;
    let outward = |p: V3| {
        let uv = par.uv(p);
        mul(par.normal(uv[0], uv[1]), out)
    };
    let horiz = |n: V3| sub(n, mul(a, dot(n, a)));
    let shifted = |shift: V3| {
        let mut r = s.clone();
        r.o = add(r.o, shift);
        r
    };
    let exact = |rec: Surf, map: MapFn, foot: FootFn, path: &'static str| NewFace { rec, out, path, dev: None, map, foot };

    if s.kind == SKind::Plane {
        let n = unit0(s.n.unwrap_or([0.0, 0.0, 0.0]));
        let nat = mul(unit0(cross(s.x, s.y)), out);
        let k = len(horiz(nat));
        let shift = if k > 1e-9 { mul(nat, d * k) } else { [0.0, 0.0, 0.0] };
        let moved = shifted(shift);
        let o2 = moved.o;
        return Ok(exact(moved, Box::new(move |p| add(p, shift)), plane_foot(o2, n), if k > 1e-9 { "plane moved" } else { "plane kept" }));
    }
    if matches!(s.kind, SKind::Cylinder | SKind::Cone | SKind::Torus | SKind::Sphere) {
        let z = unit0(cross(s.x, s.y));
        let along = dot(z, a).abs() > 1.0 - 1e-9;
        let square = dot(z, a).abs() < 1e-9;
        if s.kind == SKind::Cylinder && along {
            let r = s.r + out * d;
            if !(r > 1e-6) {
                return Err(SidesRefused::new("turned", name));
            }
            let mut rec = s.clone();
            rec.r = r;
            return Ok(exact(rec, radial_map(s.o, z, out * d), cyl_foot(s.o, z, r), "cylinder radius"));
        }
        if s.kind == SKind::Cone && along {
            let o = sub(s.o, mul(z, (out * d) / libm::tan(s.a)));
            let ang = s.a;
            let foot: FootFn = Box::new(move |q| {
                let c = polar(q, o, z);
                let e = c.e.unwrap_or_else(|| perp_to(z));
                let n = sub(mul(e, cos(ang)), mul(z, sin(ang)));
                (sub(q, mul(n, c.rho * cos(ang) - c.h * sin(ang))), n)
            });
            let mut rec = s.clone();
            rec.o = o;
            return Ok(exact(rec, radial_map(s.o, z, out * d), foot, "cone, apex moved"));
        }
        if s.kind == SKind::Cylinder && square {
            let u = unit0(cross(a, z));
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in pts {
                let k = dot(outward(*p), u);
                lo = lo.min(k);
                hi = hi.max(k);
            }
            if lo > -1e-6 || hi < 1e-6 {
                let shift = mul(u, d * if lo > -1e-6 { 1.0 } else { -1.0 });
                let rec = shifted(shift);
                let o2 = rec.o;
                return Ok(exact(rec, Box::new(move |p| add(p, shift)), cyl_foot(o2, z, s.r), "cylinder moved sideways"));
            }
        }
        if s.kind == SKind::Torus && along {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in pts {
                let c = polar(*p, s.o, z);
                if let Some(e) = c.e {
                    let k = dot(outward(*p), e);
                    lo = lo.min(k);
                    hi = hi.max(k);
                }
            }
            if lo > -1e-6 || hi < 1e-6 {
                let k = if lo > -1e-6 { d } else { -d };
                let big_r = s.big_r + k;
                if !(big_r > s.r * (1.0 + 1e-9)) {
                    return Err(SidesRefused::new("cuts", name));
                }
                let mut rec = s.clone();
                rec.big_r = big_r;
                return Ok(exact(rec, radial_map(s.o, z, k), ring_foot(s.o, z, big_r, s.r), "torus major radius"));
            }
        }
        if s.kind == SKind::Sphere && !face.pole_inside {
            // the sphere's own top or bottom point strictly inside the face (poleInside): the sideways rule would tear it there
            let big_r = out * d;
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut x = None;
            for p in pts {
                let c = polar(*p, s.o, a);
                if let Some(e) = c.e {
                    if c.rho > s.r * 0.3 {
                        x = Some(e);
                        break;
                    }
                }
            }
            let x = x.unwrap_or_else(|| perp_to(a));
            let y = cross(a, x);
            let mut angs = Vec::new();
            for p in pts {
                let c = polar(*p, s.o, a);
                let ph = libm::atan2(c.h, c.rho);
                lo = lo.min(ph);
                hi = hi.max(ph);
                if let Some(e) = c.e {
                    if c.rho > 1e-6 * s.r {
                        angs.push(libm::atan2(dot(e, y), dot(e, x)));
                    }
                }
            }
            let [u0, u1] = arc_range(&angs);
            let q = std::f64::consts::PI / 2.0;
            hi = if hi > q - 0.02 { q } else { q.min(hi + 0.1) };
            lo = if lo < -q + 0.02 { -q } else { (-q).max(lo - 0.1) };
            if big_r < 0.0 && (big_r + s.r * cos(hi) < -1e-9 || big_r + s.r * cos(lo) < -1e-9) {
                return Err(SidesRefused::new("cuts", name));
            }
            let rec = revolved_arc(s.o, a, x, big_r, s.r, u0, u1, lo, hi);
            return Ok(NewFace {
                rec,
                out,
                path: "sphere moved sideways (exact rational surface)",
                dev: None,
                map: radial_map(s.o, a, big_r),
                foot: ring_foot(s.o, a, big_r, s.r),
            });
        }
    }

    // ---- everything else: each point moved along its normal, and a surface fitted to that
    let uvs: Vec<V2> = pts.iter().map(|p| par.uv(*p)).collect();
    let eps = 0.05f64.min(tol / (2.0 * d.abs()));
    let amount = move |k: f64| ((k * k + eps * eps).sqrt() - eps) / ((1.0 + eps * eps).sqrt() - eps);
    let mv = move |p: V3, n: V3| add(p, mul(n, d * amount(len(sub(n, mul(a, dot(n, a)))))));
    let f = |u: f64, v: f64| mv(par.at(u, v), mul(par.normal(u, v), out));
    let mut range = [[0.0f64; 2]; 2];
    for k in 0..2 {
        range[k] = if par.periodic[k] {
            arc_range(&uvs.iter().map(|q| q[k]).collect::<Vec<_>>())
        } else {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for q in &uvs {
                lo = lo.min(q[k]);
                hi = hi.max(q[k]);
            }
            if s.kind == SKind::Nurbs {
                let (kk, p, n) = if k == 1 { (&s.kv, s.dv, s.nv) } else { (&s.ku, s.du, s.nu) };
                let e = (g(kk, n) - g(kk, p)) * 0.02;
                [g(kk, p) - e, g(kk, n) + e]
            } else {
                let pad = if s.kind == SKind::Sphere { 0.02 } else { 2.0 * d.abs() + 0.02 * size };
                if s.kind == SKind::Sphere {
                    [(-std::f64::consts::PI / 2.0).max(lo - pad), (std::f64::consts::PI / 2.0).min(hi + pad)]
                } else {
                    [lo - pad, hi + pad]
                }
            }
        };
    }
    // creases: where the normal goes through the axis direction, the amount |n across the axis| has its corner (or its pole)
    let mut breaks: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    if matches!(s.kind, SKind::Cylinder | SKind::Cone) {
        let x = unit0(s.x);
        let y = unit0(s.y);
        let z = unit0(cross(x, y));
        let across = unit0(cross(a, z));
        if len(cross(a, z)) > 1e-9 && s.kind == SKind::Cylinder && dot(a, z).abs() < 1e-9 {
            let t = libm::atan2(dot(across, y), dot(across, x)) + std::f64::consts::PI / 2.0;
            for k in -4..=4 {
                for w in [0.0, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0] {
                    let sides: &[f64] = if w != 0.0 { &[-1.0, 1.0] } else { &[1.0] };
                    for side in sides {
                        breaks[0].push(t + k as f64 * std::f64::consts::PI + side * w * eps);
                    }
                }
            }
        }
    }
    // a face that goes all the way round starts at its own seam
    if par.periodic[0] && range[0][1] - range[0][0] >= TAU - 1e-9 {
        if let Some(sa) = face.seam_at {
            let u = par.uv(sa)[0];
            range[0] = [u, u + TAU];
        }
    }
    if s.kind == SKind::Nurbs {
        for k in 0..2 {
            let kk = if k == 1 { &s.kv } else { &s.ku };
            let mut uniq: Vec<f64> = Vec::new();
            for x in kk {
                if !uniq.iter().any(|y| y == x || (y.is_nan() && x.is_nan())) {
                    uniq.push(*x);
                }
            }
            breaks[k] = uniq;
        }
    }
    let mut rec: Option<Surf> = None;
    let mut dev = f64::INFINITY;
    let round = matches!(s.kind, SKind::Cylinder | SKind::Cone);
    for n in [12usize, 24, 48, 96] {
        let uu = cells(range[0][0], range[0][1], &breaks[0], if round { 4 * n } else { n });
        let vv = cells(range[1][0], range[1][1], &breaks[1], if round { 2 } else { n });
        if uu.len() * vv.len() > 6000 {
            break;
        }
        let r = hermite_surface(&f, &uu, &vv);
        dev = 0.0;
        for i in 0..uu.len() - 1 {
            for j in 0..vv.len() - 1 {
                for (p, q) in [(0.5, 0.5), (0.25, 0.75), (0.75, 0.25)] {
                    let u = uu[i] + (uu[i + 1] - uu[i]) * p;
                    let v = vv[j] + (vv[j + 1] - vv[j]) * q;
                    dev = dev.max(dist(surface_point(&r, u, v), f(u, v)));
                }
            }
        }
        rec = Some(r);
        if dev <= 1e-6 {
            break;
        }
    }
    let rec = rec.ok_or_else(|| SidesRefused::new("fit", name))?;
    // how far the fit is from the rule as written (the rounded-off spot included): the number that is held to the tolerance
    let mut worst = dev;
    for i in 0..=96 {
        for j in 0..=24 {
            let u = range[0][0] + ((range[0][1] - range[0][0]) * i as f64) / 96.0;
            let v = range[1][0] + ((range[1][1] - range[1][0]) * j as f64) / 24.0;
            let n = mul(par.normal(u, v), out);
            let hn = sub(n, mul(a, dot(n, a)));
            worst = worst.max(dist(f(u, v), add(par.at(u, v), mul(n, d * len(hn)))) + dev);
        }
    }
    if !(worst <= tol) {
        return Err(SidesRefused::new("fit", name));
    }
    let dev = worst;
    let fitted = Param::new(&rec)?;
    let mid = uvs.get(uvs.len() / 2).copied().unwrap_or([f64::NAN; 2]);
    let m = {
        let p = par.at(mid[0], mid[1]);
        let uv = par.uv(p);
        let n = mul(par.normal(uv[0], uv[1]), out);
        mv(p, n)
    };
    let fuv = fitted.uv(m);
    let nat = fitted.normal(fuv[0], fuv[1]);
    let out_sign = if dot(nat, mul(par.normal(mid[0], mid[1]), out)) >= 0.0 { 1.0 } else { -1.0 };
    let par_map = Param::new(s)?;
    let fitted_foot = Param::new(&rec)?;
    Ok(NewFace {
        rec,
        out: out_sign,
        path: "fitted",
        dev: Some(dev),
        map: Box::new(move |p| {
            let uv = par_map.uv(p);
            let n = mul(par_map.normal(uv[0], uv[1]), out);
            mv(p, n)
        }),
        foot: Box::new(move |q| {
            let w = fitted_foot.uv(q);
            (fitted_foot.at(w[0], w[1]), fitted_foot.normal(w[0], w[1]))
        }),
    })
}

// ------------------------------------------------------------------------------------------------ curves of the source edges

/// A point of an edge's curve record at `t`.
pub fn curve_point(c: &Curve, t: f64) -> V3 {
    match c.kind {
        CKind::Line => add(c.p, mul(c.d, t)),
        CKind::Circle | CKind::Ellipse => add(c.c, add(mul(c.x, c.a * cos(t)), mul(c.y, c.b * sin(t)))),
        _ => {
            let p = c.degree;
            let n = c.cps.len() / 3;
            let k = span_of(&c.knots, p, n, t);
            let nn = basis(&c.knots, p, k, t);
            let (mut x, mut y, mut z, mut w) = (0.0, 0.0, 0.0, 0.0);
            for (i, bi) in nn.iter().enumerate().take(p + 1) {
                let j = k as i64 - p as i64 + i as i64;
                let f = bi
                    * match &c.w {
                        Some(ws) if !ws.is_empty() => gi(ws, j),
                        _ => 1.0,
                    };
                x += f * gi(&c.cps, 3 * j);
                y += f * gi(&c.cps, 3 * j + 1);
                z += f * gi(&c.cps, 3 * j + 2);
                w += f;
            }
            [x / w, y / w, z / w]
        }
    }
}

/// A curve the topology only gives as points along it (a seam the kernel holds as a curve on its surface): the line or circle
/// they lie on, else the straight pieces between them taken as cubics through each point. Returns `(curve, t)`.
pub fn sampled_curve(flat: &[f64]) -> R<(Curve, V2)> {
    let mut pts: Vec<V3> = Vec::new();
    let mut i = 0;
    while i + 2 < flat.len() {
        pts.push([flat[i], flat[i + 1], flat[i + 2]]);
        i += 3;
    }
    let n = pts.len();
    if n == 0 {
        return Err(SidesRefused::new("faces", ""));
    }
    let (a, b) = (pts[0], pts[n - 1]);
    if dist(a, b) > 1e-9 {
        let u = unit0(sub(b, a));
        if pts.iter().all(|p| len(cross(sub(*p, a), u)) < 1e-7) {
            return Ok((Curve::line(a, u), [0.0, dist(a, b)]));
        }
    }
    let circle = if n > 6 { circle_through(&pts, dist(a, b) < 1e-9) } else { None };
    if let Some(c) = circle {
        return Ok(c);
    }
    let at = |s: f64| -> R<V3> {
        let x = 0f64.max((n as f64 - 1.0 - 1e-9).min(s));
        let i = x.floor() as usize;
        let u = x - i as f64;
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[(i + 1).min(n - 1)];
        let p3 = pts[(i + 2).min(n - 1)];
        let mut r = [0.0; 3];
        for k in 0..3 {
            r[k] = p1[k]
                + 0.5
                    * u
                    * (p2[k] - p0[k] + u * (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k] + u * (3.0 * (p1[k] - p2[k]) + p3[k] - p0[k])));
        }
        Ok(r)
    };
    let tt: Vec<f64> = (0..n).map(|i| i as f64).collect();
    hermite_curve(&at, &tt)
}

/// One row of a Gauss-Newton step: `g` the gradient, `r` what `g . step` should be.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub g: V3,
    pub r: f64,
}

/// Gauss-Newton with a little damping: the step for the rows. Two surfaces that run tangent have the same gradient: the second
/// says nothing more, and the small difference between a fitted face and an exact one would otherwise slide the point.
pub fn step3(all: &[Row]) -> V3 {
    let mut rows: Vec<Row> = Vec::new();
    for row in all {
        if !rows.iter().any(|o| len(cross(o.g, row.g)) < 1e-4) {
            rows.push(*row);
        }
    }
    let mut a = [[1e-10, 0.0, 0.0], [0.0, 1e-10, 0.0], [0.0, 0.0, 1e-10]];
    let mut b = [0.0; 3];
    for Row { g, r } in &rows {
        for i in 0..3 {
            b[i] += g[i] * r;
            for j in 0..3 {
                a[i][j] += g[i] * g[j];
            }
        }
    }
    for i in 0..3 {
        for k in i + 1..3 {
            let f = a[k][i] / a[i][i];
            for j in i..3 {
                a[k][j] -= f * a[i][j];
            }
            b[k] -= f * b[i];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..3).rev() {
        let mut v = b[i];
        for j in i + 1..3 {
            v -= a[i][j] * x[j];
        }
        x[i] = v / a[i][i];
    }
    x
}
pub fn surface_row(face: &NewFace, q: V3) -> Row {
    let (f, n) = (face.foot)(q);
    Row { g: n, r: dot(n, sub(f, q)) }
}

// ------------------------------------------------------------------------------------------------ the solid

/// What `sidesSolid` hands back.
#[derive(Clone, Debug, Default)]
pub struct SidesResult {
    pub vertices: Vec<V3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// `fit: { faces, dev }`.
    pub fit_faces: usize,
    pub fit_dev: f64,
    /// `paths`: per face its name, the way it was made and (a fitted face) the largest distance.
    pub paths: Vec<(String, String, Option<f64>)>,
}

struct Split {
    by_face: Vec<(usize, usize)>,
    sphere: usize,
    flat: usize,
    center: V3,
    big_r: f64,
}

/// `sidesSolid(topology, { axis, d, facePoints })`.
pub fn sides_solid(topo_in: &Topo, axis: V3, d: f64, face_points: &[Vec<V3>]) -> R<SidesResult> {
    let a = unit0(axis);
    if !(len(a) > 0.5) || !(d.is_finite() && d != 0.0) {
        return Err(SidesRefused::new("args", ""));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in face_points.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let dd = dist(lo, hi);
    let size = if dd != 0.0 && !dd.is_nan() { dd } else { 1.0 };
    if topo_in.faces.iter().any(|f| f.loops.is_empty()) {
        return Err(SidesRefused::new("whole", ""));
    }
    let mut topo = topo_in.clone();
    for e in topo.edges.iter_mut() {
        if e.c.kind == CKind::Other {
            let (c, t) = sampled_curve(&e.c.pts)?;
            e.c = c;
            e.t = t;
        }
    }
    let topo = topo;
    let eidx = |ce: i64| (ce.unsigned_abs() as usize).wrapping_sub(1);
    let tedge = |ce: i64| topo.edges.get(eidx(ce));
    let tvert = |v: usize| topo.vertices.get(v).copied().unwrap_or([f64::NAN; 3]);

    let mut edge_faces: Vec<Vec<usize>> = vec![Vec::new(); topo.edges.len()];
    for (i, f) in topo.faces.iter().enumerate() {
        for lp in &f.loops {
            for &ce in lp {
                if let Some(list) = edge_faces.get_mut(eidx(ce)) {
                    if !list.contains(&i) {
                        list.push(i);
                    }
                }
            }
        }
    }
    let src_at = |i: usize, s: f64| -> V3 {
        let e = &topo.edges[i];
        curve_point(&e.c, e.t[0] + (e.t[1] - e.t[0]) * s)
    };

    // does a sphere face hold its own top or bottom point strictly inside (no corner of it there)?
    let mut face_in: Vec<Face> = Vec::new();
    for (i, face) in topo.faces.iter().enumerate() {
        let mut out = face.clone();
        if face.s.kind == SKind::Sphere {
            let corners: Vec<V3> = face
                .loops
                .iter()
                .flatten()
                .filter_map(|&ce| tedge(ce))
                .flat_map(|e| e.v.iter().map(|&v| tvert(v)).collect::<Vec<_>>())
                .collect();
            for sign in [1.0, -1.0] {
                let top = add(face.s.o, mul(a, sign * face.s.r));
                let mut near = f64::INFINITY;
                for p in face_points.get(i).map(|v| v.as_slice()).unwrap_or(&[]) {
                    near = near.min(dist(*p, top));
                }
                // (a corner at that point is a round corner's tip only where a flat cap meets it there; a dome's seam ends there too)
                let tip = corners.iter().any(|c| dist(*c, top) < 1e-6 * size)
                    && topo.faces.iter().any(|gf| {
                        gf.s.kind == SKind::Plane
                            && len(cross(unit0(gf.s.n.unwrap_or([0.0; 3])), a)) < 1e-9
                            && gf
                                .loops
                                .iter()
                                .flatten()
                                .any(|&ce| tedge(ce).is_some_and(|e| e.v.iter().any(|&v| dist(tvert(v), top) < 1e-6 * size)))
                    });
                if near < face.s.r * 0.2 && !tip {
                    out.pole_inside = true;
                }
            }
        }
        let all: Vec<usize> = face.loops.iter().flatten().map(|&ce| eidx(ce)).collect();
        let seam = all.iter().enumerate().find(|(k, e)| all.iter().position(|x| x == *e) != Some(*k)).map(|(_, e)| *e);
        if let Some(seam) = seam {
            out.seam_at = Some(src_at(seam, 0.5));
        }
        face_in.push(out);
    }

    let mut faces: Vec<NewFace> = Vec::new();
    for (i, f) in face_in.iter().enumerate() {
        let mut pts: Vec<V3> = face_points.get(i).cloned().unwrap_or_default();
        for &ce in f.loops.iter().flatten() {
            let e = eidx(ce);
            for s in [0.0, 0.25, 0.5, 0.75, 1.0] {
                pts.push(src_at(e, s));
            }
        }
        faces.push(new_face(f, &pts, a, d, size)?);
    }

    // ---- an edge whose two faces move its points alike (a tangent join, a seam): its new curve is known point by point
    let tangent: Vec<Option<usize>> = (0..topo.edges.len())
        .map(|i| {
            let f0 = *edge_faces[i].first()?;
            let g0 = edge_faces[i].get(1).copied().unwrap_or(f0);
            for s in [0.137, 0.5, 0.861] {
                if dist((faces[f0].map)(src_at(i, s)), (faces[g0].map)(src_at(i, s))) > 1e-7 * 1f64.max(size / 100.0) {
                    return None;
                }
            }
            Some(f0)
        })
        .collect();
    let tan_c = |i: usize, s: f64| -> V3 {
        match tangent[i] {
            Some(f) => (faces[f].map)(src_at(i, s)),
            None => [f64::NAN; 3],
        }
    };

    // ---- corners
    struct At {
        faces: Vec<usize>,
        edges: Vec<(usize, usize)>,
    }
    let mut at: Vec<At> = topo.vertices.iter().map(|_| At { faces: Vec::new(), edges: Vec::new() }).collect();
    for (i, e) in topo.edges.iter().enumerate() {
        for k in 0..2 {
            let v = e.v[k];
            if let Some(slot) = at.get_mut(v) {
                for fi in edge_faces[i].iter().take(2) {
                    if !slot.faces.contains(fi) {
                        slot.faces.push(*fi);
                    }
                }
                slot.edges.push((i, k));
            }
        }
    }
    let mut vertices: Vec<V3> = Vec::new();
    let mut split: Vec<(usize, Split)> = Vec::new();
    let mut new_v: Vec<i64> = Vec::new();
    for (v, p) in topo.vertices.iter().copied().enumerate() {
        let own = at[v].faces.clone();
        if own.is_empty() {
            new_v.push(-1);
            continue;
        }
        // a round corner's tip: a sphere face whose top (or bottom) point this corner is
        let sphere = own.iter().copied().find(|&k| {
            let s = &topo.faces[k].s;
            s.kind == SKind::Sphere && !face_in[k].pole_inside && len(cross(unit0(sub(p, s.o)), a)) < 1e-6
        });
        if let Some(sphere) = sphere {
            let flat = own
                .iter()
                .copied()
                .find(|&k| topo.faces[k].s.kind == SKind::Plane && len(cross(unit0(topo.faces[k].s.n.unwrap_or([0.0; 3])), a)) < 1e-9);
            let sides: Vec<usize> = own.iter().copied().filter(|&k| k != sphere && Some(k) != flat).collect();
            let flat = match flat {
                Some(f) if sides.len() == 2 => f,
                _ => return Err(SidesRefused::new("faces", &topo.faces[sphere].name)),
            };
            let big_r = topo.faces[sphere].out * d;
            if big_r < 0.0 {
                return Err(SidesRefused::new("cuts", &topo.faces[sphere].name));
            }
            let mut by_face = Vec::new();
            for &k in &sides {
                vertices.push((faces[k].map)(p));
                by_face.push((k, vertices.len() - 1));
            }
            split.push((v, Split { by_face, sphere, flat, center: p, big_r }));
            new_v.push(-2);
            continue;
        }
        let moves: Vec<V3> = own.iter().map(|&k| (faces[k].map)(p)).collect();
        let lines: Vec<(usize, usize)> =
            at[v].edges.iter().copied().filter(|&(i, _)| tangent[i].is_some() && edge_faces[i].len() == 2).collect();
        // where each face alone takes the corner is not yet where they meet; start from the sum of the distinct moves (a square corner)
        let mut distinct: Vec<V3> = Vec::new();
        for m in &moves {
            let mv = sub(*m, p);
            if len(mv) > 1e-12 && !distinct.iter().any(|x| dot(unit(*x), unit(mv)) > 0.999999) {
                distinct.push(mv);
            }
        }
        let mut q = distinct.iter().fold(p, |s, x| add(s, *x));
        let mut worst = f64::INFINITY;
        for _ in 0..80 {
            let mut rows: Vec<Row> = own.iter().filter(|&&k| faces[k].path != "fitted").map(|&k| surface_row(&faces[k], q)).collect();
            for &(i, end) in &lines {
                let h = 1e-6;
                let mut s = end as f64;
                for _ in 0..8 {
                    let t = mul(sub(tan_c(i, s + h), tan_c(i, s - h)), 0.5 / h);
                    let tt = dot(t, t);
                    if !(tt > 0.0) {
                        break;
                    }
                    s += dot(sub(q, tan_c(i, s)), t) / tt;
                }
                let t = unit0(sub(tan_c(i, s + h), tan_c(i, s - h)));
                let e1 = perp_to(t);
                let e2 = cross(t, e1);
                let back = sub(tan_c(i, s), q);
                rows.push(Row { g: e1, r: dot(e1, back) });
                rows.push(Row { g: e2, r: dot(e2, back) });
            }
            for &k in &own {
                if faces[k].path == "fitted" {
                    rows.push(surface_row(&faces[k], q));
                }
            }
            let step = step3(&rows);
            q = add(q, step);
            worst = own.iter().map(|&k| dist((faces[k].foot)(q).0, q)).fold(f64::NEG_INFINITY, f64::max);
            if len(step) < 1e-12 * size && worst < 1e-9 * size {
                break;
            }
        }
        if !(worst < 1e-6) {
            return Err(SidesRefused::new("faces", &topo.faces[own[0]].name));
        }
        vertices.push([0, 1, 2].map(|k| if q[k].abs() < 1e-11 { 0.0 } else { q[k] }));
        new_v.push(vertices.len() as i64 - 1);
    }

    // ---- edges
    let end_vertex = |i: usize, k: usize| -> R<usize> {
        let v = topo.edges[i].v[k];
        if new_v.get(v).copied().unwrap_or(-1) != -2 {
            return Ok(new_v.get(v).copied().unwrap_or(-1) as usize);
        }
        let s = split.iter().find(|(sv, _)| *sv == v).map(|(_, s)| s);
        let s = match s {
            Some(s) => s,
            None => return Err(SidesRefused::new("faces", "")),
        };
        let f = edge_faces[i].iter().find_map(|x| s.by_face.iter().find(|(k, _)| k == x).map(|(_, nv)| *nv));
        f.ok_or_else(|| SidesRefused::new("faces", &topo.faces[s.sphere].name))
    };
    let mut edges: Vec<Edge> = Vec::new();
    for (i, e) in topo.edges.iter().enumerate() {
        let fl = &edge_faces[i];
        if fl.is_empty() {
            return Err(SidesRefused::new("faces", ""));
        }
        let va = end_vertex(i, 0)?;
        let vb = end_vertex(i, 1)?;
        let (pa, pb) = (vertices[va], vertices[vb]);
        let closed = e.v[0] == e.v[1];
        let name = topo.faces[fl[0]].name.as_str();
        let is_line = e.c.kind == CKind::Line;
        if !closed && !(dist(pa, pb) > 1e-7) {
            return Err(SidesRefused::new("faces", name));
        }
        // the new curve as a function of s in [0, 1] (0 and 1 are the two corners)
        let at01: Box<dyn Fn(f64) -> R<V3> + '_> = if tangent[i].is_some() {
            let near = |q: V3, mut s: f64| {
                for _ in 0..20 {
                    let h = 1e-6;
                    let t = mul(sub(tan_c(i, s + h), tan_c(i, s - h)), 0.5 / h);
                    let tt = dot(t, t);
                    if !(tt > 0.0) {
                        break;
                    }
                    let ds = dot(sub(q, tan_c(i, s)), t) / tt;
                    s += ds;
                    if ds.abs() < 1e-12 {
                        break;
                    }
                }
                s
            };
            let s0 = near(pa, 0.0);
            let s1 = if closed { s0 + 1.0 } else { near(pb, 1.0) };
            if !(s1 > s0) {
                return Err(SidesRefused::new("turned", name));
            }
            Box::new(move |s| Ok(tan_c(i, s0 + (s1 - s0) * s)))
        } else {
            let gf = &faces[if fl.len() > 1 { fl[1] } else { fl[0] }];
            let hf = &faces[fl[0]];
            let p0 = src_at(i, 0.0);
            let p1 = src_at(i, 1.0);
            let d0 = sub(pa, p0);
            let d1 = sub(pb, p1);
            Box::new(move |s| {
                let p = src_at(i, s);
                let h = 1e-5;
                let t = unit0(sub(src_at(i, s + h), src_at(i, s - h)));
                let mut q = add(p, add(mul(d0, 1.0 - s), mul(d1, s)));
                let base = q;
                for _ in 0..40 {
                    let (first, second) = if hf.path == "fitted" { (gf, hf) } else { (hf, gf) };
                    let step = step3(&[surface_row(first, q), surface_row(second, q), Row { g: t, r: dot(t, sub(base, q)) }]);
                    q = add(q, step);
                    if len(step) < 1e-12 * size {
                        break;
                    }
                }
                if !(dist((hf.foot)(q).0, q).max(dist((gf.foot)(q).0, q)) < 1e-6) {
                    return Err(SidesRefused::new("faces", name));
                }
                Ok(q)
            })
        };
        if !closed && is_line && dot(sub(pb, pa), sub(src_at(i, 1.0), src_at(i, 0.0))) <= 0.0 {
            return Err(SidesRefused::new("turned", name));
        }
        let mut samples: Vec<V3> = Vec::with_capacity(33);
        for k in 0..=32usize {
            samples.push(if k == 0 {
                pa
            } else if k == 32 && !closed {
                pb
            } else {
                at01(k as f64 / 32.0)?
            });
        }
        // a straight line?
        if !closed {
            let t = unit0(sub(pb, pa));
            if samples.iter().all(|q| len(cross(sub(*q, pa), t)) < 1e-8) {
                edges.push(Edge { c: Curve::line(pa, t), t: [0.0, dist(pa, pb)], v: [va, vb], ..Edge::default() });
                continue;
            }
        }
        // a circle or an arc of one?
        if let Some((c, t)) = circle_through(&samples, closed) {
            edges.push(Edge { c, t, v: [va, vb], ..Edge::default() });
            continue;
        }
        let src = if matches!(e.c.kind, CKind::Circle | CKind::Ellipse) {
            8f64.max((((e.t[1] - e.t[0]) / (std::f64::consts::PI / 2.0)) * 24.0).ceil()) as usize
        } else {
            48
        };
        let (mut curve, t) = hermite_curve(&*at01, &cells(0.0, 1.0, &[], src))?;
        let n = curve.cps.len();
        for k in 0..3 {
            curve.cps[k] = pa[k];
            curve.cps[n - 3 + k] = pb[k];
        }
        edges.push(Edge { c: curve, t, v: [va, vb], ..Edge::default() });
    }

    let mut out: Vec<Face> = faces
        .iter()
        .enumerate()
        .map(|(i, f)| Face {
            name: topo.faces[i].name.clone(),
            s: f.rec.clone(),
            out: f.out,
            loops: topo.faces[i].loops.clone(),
            ..Face::default()
        })
        .collect();
    // ---- the quarter circle at each round corner's tip, put into the sphere face's loop and the flat face's
    for (v, s) in &split {
        let ids: Vec<usize> = s.by_face.iter().map(|(_, nv)| *nv).collect();
        let (p, q, c) = (vertices[ids[0]], vertices[ids[1]], s.center);
        let x = unit0(sub(p, c));
        let n = unit0(cross(x, sub(q, c)));
        let y = cross(n, x);
        let turn = libm::atan2(dot(sub(q, c), y), dot(sub(q, c), x));
        edges.push(Edge { c: Curve::circle(c, x, y, s.big_r, s.big_r), t: [0.0, turn], v: [ids[0], ids[1]], ..Edge::default() });
        let id = edges.len() as i64;
        for k in [s.sphere, s.flat] {
            let mut done = false;
            let nl = out[k].loops.len();
            for li in 0..nl {
                let mut j = 0;
                while j < out[k].loops[li].len() && !done {
                    let lp = &out[k].loops[li];
                    let ce = lp[j];
                    let next = lp[(j + 1) % lp.len()];
                    let end_old = tedge(ce).map(|e| e.v[if ce > 0 { 1 } else { 0 }]);
                    let start_next = tedge(next).map(|e| e.v[if next > 0 { 0 } else { 1 }]);
                    if end_old != Some(*v) || start_next != Some(*v) {
                        j += 1;
                        continue;
                    }
                    let from = edges.get(eidx(ce)).map(|e| e.v[if ce > 0 { 1 } else { 0 }]);
                    out[k].loops[li].insert(j + 1, if from == Some(ids[0]) { id } else { -id });
                    done = true;
                }
            }
            if !done {
                return Err(SidesRefused::new("faces", &topo.faces[s.sphere].name));
            }
        }
    }
    // A fitted surface that closes on itself is taken by the kernel without the seam curve (with it the trimming refuses): a
    // loop holding one edge both ways is cut into the loops on either side of it, and an edge no loop uses any more is left out
    let mut dropped: Vec<usize> = Vec::new();
    for (i, f) in out.iter_mut().enumerate() {
        if faces[i].path != "fitted" {
            continue;
        }
        let mut l = 0usize;
        while l < f.loops.len() {
            let lp = f.loops[l].clone();
            let a0 = lp.iter().position(|ce| lp.contains(&-*ce));
            let a0 = match a0 {
                Some(a0) => a0,
                None => {
                    l += 1;
                    continue;
                }
            };
            let mut turned: Vec<i64> = lp[a0..].to_vec();
            turned.extend_from_slice(&lp[..a0]);
            let b0 = turned.iter().position(|x| *x == -turned[0]).map(|x| x as i64).unwrap_or(-1);
            let (first, second): (Vec<i64>, Vec<i64>) = if b0 >= 0 {
                (turned[1..b0 as usize].to_vec(), turned[b0 as usize + 1..].to_vec())
            } else {
                // indexOf = -1: slice(1, -1) and slice(0)
                (turned[1..turned.len() - 1].to_vec(), turned.clone())
            };
            let parts: Vec<Vec<i64>> = [first, second].into_iter().filter(|x| !x.is_empty()).collect();
            let di = eidx(turned[0]);
            if !dropped.contains(&di) {
                dropped.push(di);
            }
            f.loops.splice(l..l + 1, parts);
        }
    }
    if !dropped.is_empty() {
        let mut id: Vec<Option<i64>> = vec![None; edges.len()];
        let mut n = 0;
        for (i, slot) in id.iter_mut().enumerate() {
            if !dropped.contains(&i) {
                n += 1;
                *slot = Some(n);
            }
        }
        for f in out.iter_mut() {
            let mut loops = Vec::new();
            for l in &f.loops {
                let mut nl = Vec::new();
                for &ce in l {
                    match id.get(eidx(ce)).copied().flatten() {
                        Some(k) => nl.push(ce.signum() * k),
                        None => return Err(SidesRefused::new("faces", &f.name)),
                    }
                }
                loops.push(nl);
            }
            f.loops = loops;
        }
        let kept: Vec<Edge> = edges.iter().enumerate().filter(|(i, _)| !dropped.contains(i)).map(|(_, e)| e.clone()).collect();
        let mut used: Vec<usize> = Vec::new();
        for e in &kept {
            for v in e.v {
                if !used.contains(&v) {
                    used.push(v);
                }
            }
        }
        used.sort_unstable();
        edges = kept
            .into_iter()
            .map(|mut e| {
                e.v = [used.iter().position(|x| *x == e.v[0]).unwrap_or(0), used.iter().position(|x| *x == e.v[1]).unwrap_or(0)];
                e
            })
            .collect();
        vertices = used.iter().map(|&v| vertices[v]).collect();
    }
    let fitted: Vec<&NewFace> = faces.iter().filter(|f| f.path == "fitted").collect();
    let fit_dev = fitted.iter().fold(0.0f64, |m, f| m.max(f.dev.unwrap_or(0.0)));
    let paths = faces.iter().enumerate().map(|(i, f)| (topo.faces[i].name.clone(), f.path.to_string(), f.dev)).collect();
    Ok(SidesResult { vertices, edges, faces: out, fit_faces: fitted.len(), fit_dev, paths })
}

/// Points that lie on one circle, in turning order: `(circle record, t)`, else `None`.
pub fn circle_through(pts: &[V3], closed: bool) -> Option<(Curve, V2)> {
    let n = pts.len();
    if n == 0 {
        return None;
    }
    let a = pts[0];
    let b = pts[n / 3];
    let c = pts[(2 * n) / 3];
    let ab = sub(b, a);
    let ac = sub(c, a);
    let n0 = cross(ab, ac);
    let nn = dot(n0, n0);
    if !(nn > 1e-18 * dot(ab, ab) * dot(ac, ac)) {
        return None;
    }
    let cc = add(a, add(mul(cross(n0, ab), dot(ac, ac) / (2.0 * nn)), mul(cross(ac, n0), dot(ab, ab) / (2.0 * nn))));
    let z = unit0(n0);
    let r = dist(a, cc);
    for p in pts {
        let q = sub(*p, cc);
        if dot(q, z).abs() > 1e-8 || (len(q) - r).abs() > 1e-8 {
            return None;
        }
    }
    let x = unit0(sub(a, cc));
    let y = cross(z, x);
    let (mut turn, mut prev) = (0.0, 0.0);
    for p in &pts[1..] {
        let q = sub(*p, cc);
        let ang = libm::atan2(dot(q, y), dot(q, x));
        let mut step = ang - prev;
        while step <= -std::f64::consts::PI {
            step += TAU;
        }
        while step > std::f64::consts::PI {
            step -= TAU;
        }
        turn += step;
        prev = ang;
    }
    if !(turn > 0.0) {
        return None;
    }
    Some((Curve::circle(cc, x, y, r, r), [0.0, if closed { TAU } else { turn }]))
}

/// A triangle mesh: `positions` (flat), `indices` (three per triangle) and `tri_face` (the face of each triangle).
#[derive(Clone, Debug, Default)]
pub struct FaceMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Vec<usize>,
}

/// Do two triangles of faces that share no corner cross? `near` holds the `(i, j)` face pairs that touch by their edges or
/// corners and are not asked. The first crossing pair of face indices, or `None`.
pub fn mesh_crossing(mesh: &FaceMesh, near: &std::collections::HashSet<(usize, usize)>) -> Option<[usize; 2]> {
    struct Tri {
        v: [V3; 3],
        lo: V3,
        hi: V3,
        f: usize,
    }
    let p = &mesh.positions;
    let mut tris: Vec<Tri> = Vec::new();
    for t in 0..mesh.indices.len() / 3 {
        let mut v = [[0.0; 3]; 3];
        for k in 0..3 {
            let i = mesh.indices[3 * t + k] * 3;
            v[k] = [g(p, i), g(p, i + 1), g(p, i + 2)];
        }
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for k in 0..3 {
            lo[k] = v[0][k].min(v[1][k]).min(v[2][k]);
            hi[k] = v[0][k].max(v[1][k]).max(v[2][k]);
        }
        tris.push(Tri { v, lo, hi, f: mesh.tri_face.get(t).copied().unwrap_or(0) });
    }
    tris.sort_by(|a, b| a.lo[0].partial_cmp(&b.lo[0]).unwrap_or(std::cmp::Ordering::Equal));
    let eps = 1e-6;
    let pierces = |a: &Tri, b: &Tri| -> bool {
        let e1 = sub(b.v[1], b.v[0]);
        let e2 = sub(b.v[2], b.v[0]);
        for k in 0..3 {
            let p0 = a.v[k];
            let dir = sub(a.v[(k + 1) % 3], p0);
            let h = cross(dir, e2);
            let det = dot(e1, h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = sub(p0, b.v[0]);
            let u = dot(s, h) / det;
            let q = cross(s, e1);
            let v = dot(dir, q) / det;
            let t = dot(e2, q) / det;
            if u > eps && v > eps && u + v < 1.0 - eps && t > eps && t < 1.0 - eps {
                return true;
            }
        }
        false
    };
    for i in 0..tris.len() {
        let a = &tris[i];
        let mut j = i + 1;
        while j < tris.len() && tris[j].lo[0] <= a.hi[0] {
            let b = &tris[j];
            j += 1;
            if a.f == b.f || b.lo[1] > a.hi[1] || b.hi[1] < a.lo[1] || b.lo[2] > a.hi[2] || b.hi[2] < a.lo[2] {
                continue;
            }
            if near.contains(&(a.f, b.f)) {
                continue;
            }
            if pierces(a, b) || pierces(b, a) {
                return Some([a.f, b.f]);
            }
        }
    }
    None
}
