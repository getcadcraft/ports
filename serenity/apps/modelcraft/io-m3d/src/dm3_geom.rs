//! `io/3dm/geom.js` (cc-3dm): points on the curves and surfaces `dm3_objects` reads, and curves as polylines. B-splines by
//! de Boor's algorithm; a plane's extents, a revolution's angle range and the like map as openNURBS's `Evaluate()` does.
//! Knot vectors are openNURBS's (order + count − 2 knots: no end knots), control points homogeneous when rational.
//! Where the JavaScript reads past an array (an `undefined`, so `NaN`) so does this port: out of range gives `NaN`.

use crate::dm3_objects::{NurbsCurve, NurbsSurface, Obj};

pub type P3 = [f64; 3];

fn at(a: &[f64], i: i64) -> f64 {
    if i < 0 { f64::NAN } else { a.get(i as usize).copied().unwrap_or(f64::NAN) }
}

use cc_m3d::js::hypot3;
pub use cc_m3d::js::{max as jmax, min as jmin};
use cc_m3d::jsmath::{fd_cos, fd_sin};

/// `span(K, order, n, t)`: the span index with K[i] ≤ t < K[i+1]; t clamped into the domain.
fn span(k: &[f64], order: usize, n: usize, t: f64) -> i64 {
    let lo = order as i64 - 2;
    let hi = n as i64 - 1;
    if t <= at(k, lo) {
        let mut i = lo;
        while i < hi - 1 && at(k, i + 1) <= at(k, lo) {
            i += 1;
        }
        return i;
    }
    if t >= at(k, hi) {
        let mut i = hi - 1;
        while i > lo && at(k, i) >= at(k, hi) {
            i -= 1;
        }
        return i;
    }
    let (mut a, mut b) = (lo, hi);
    while b - a > 1 {
        let m = (a + b) >> 1;
        if t < at(k, m) {
            b = m;
        } else {
            a = m;
        }
    }
    a
}

/// de Boor on `size`-wide control points (`cv(i)` gives point i), openNURBS knots.
fn de_boor(k: &[f64], order: usize, n: usize, size: usize, cv: &dyn Fn(i64) -> Vec<f64>, t: f64) -> Vec<f64> {
    let p = order as i64 - 1;
    let s = span(k, order, n, t);
    let first = s - p + 1;
    let mut d = vec![0.0; order * size];
    for j in 0..order {
        let q = cv(first + j as i64);
        for kk in 0..size {
            d[j * size + kk] = q.get(kk).copied().unwrap_or(f64::NAN);
        }
    }
    for r in 1..=p {
        let mut j = p;
        while j >= r {
            let i = first + j;
            let a0 = at(k, i - 1);
            let a1 = at(k, i + p - r);
            let den = a1 - a0;
            let a = if den != 0.0 { (t - a0) / den } else { 0.0 };
            for kk in 0..size {
                let (ju, ku) = (j as usize, kk);
                d[ju * size + ku] = (1.0 - a) * d[(ju - 1) * size + ku] + a * d[ju * size + ku];
            }
            j -= 1;
        }
    }
    let pu = p as usize;
    d[pu * size..pu * size + size].to_vec()
}

fn homog(q: &[f64], dim: usize, rat: bool) -> P3 {
    let g = |i: usize| q.get(i).copied().unwrap_or(f64::NAN);
    if !rat {
        return [g(0), if dim > 1 { g(1) } else { 0.0 }, if dim > 2 { g(2) } else { 0.0 }];
    }
    let w0 = g(dim);
    let w = if w0 == 0.0 || w0.is_nan() { 1.0 } else { w0 };
    [g(0) / w, if dim > 1 { g(1) / w } else { 0.0 }, if dim > 2 { g(2) / w } else { 0.0 }]
}

fn cv_slice(cvs: &[f64], start: i64, size: usize) -> Vec<f64> {
    (0..size as i64).map(|k| at(cvs, start + k)).collect()
}

/// `nurbsCurveAt(c, t)`
pub fn nurbs_curve_at(c: &NurbsCurve, t: f64) -> P3 {
    let size = c.dim + usize::from(c.rat);
    let q = de_boor(&c.knots, c.order, c.n, size, &|i| cv_slice(&c.cvs, i * size as i64, size), t);
    homog(&q, c.dim, c.rat)
}

/// `nurbsSurfaceAt(s, u, v)`
pub fn nurbs_surface_at(s: &NurbsSurface, u: f64, v: f64) -> P3 {
    let size = s.dim + usize::from(s.rat);
    let (ou, ov) = (s.order[0], s.order[1]);
    let (nu, nv) = (s.n[0], s.n[1]);
    let su = span(&s.knots[0], ou, nu, u);
    let first = su - ou as i64 + 2;
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for j in 0..ou as i64 {
        let i = first + j;
        let row = |k: i64| cv_slice(&s.cvs, (i * nv as i64 + k) * size as i64, size);
        rows.push(de_boor(&s.knots[1], ov, nv, size, &row, v));
    }
    let q = de_boor(&s.knots[0], ou, nu, size, &|i| rows.get((i - first) as usize).cloned().unwrap_or_default(), u);
    homog(&q, s.dim, s.rat)
}

// ------------------------------------------------------------------------------------------------------ curves

/// `curveDomain(c)`
pub fn curve_domain(c: &Obj) -> [f64; 2] {
    match c {
        Obj::NurbsCurve(n) => [at(&n.knots, n.order as i64 - 2), at(&n.knots, n.n as i64 - 1)],
        Obj::LineCurve(l) => l.t,
        Obj::ArcCurve(a) => a.t,
        Obj::PolylineCurve(p) => match (p.t.first(), p.t.last()) {
            (Some(a), Some(b)) => [*a, *b],
            _ => [0.0, 1.0],
        },
        Obj::PolyCurve(p) => [at(&p.t, 0), at(&p.t, p.t.len() as i64 - 1)],
        _ => [0.0, 1.0],
    }
}

fn lerp(a: &P3, b: &P3, s: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s]
}
fn map(t: f64, a: [f64; 2], b: [f64; 2]) -> f64 {
    if a[1] == a[0] { b[0] } else { b[0] + (t - a[0]) * (b[1] - b[0]) / (a[1] - a[0]) }
}

/// `curveAt(c, t)`
pub fn curve_at(c: &Obj, t: f64) -> P3 {
    match c {
        Obj::NurbsCurve(n) => nurbs_curve_at(n, t),
        Obj::LineCurve(l) => lerp(&l.a, &l.b, if l.t[1] == l.t[0] { 0.0 } else { (t - l.t[0]) / (l.t[1] - l.t[0]) }),
        Obj::ArcCurve(a) => {
            let ang = map(t, a.t, a.angle);
            let (o, x, y) = (&a.plane.o, &a.plane.x, &a.plane.y);
            let r = a.radius;
            let (ca, sa) = (fd_cos(ang) * r, fd_sin(ang) * r);
            [o[0] + ca * x[0] + sa * y[0], o[1] + ca * x[1] + sa * y[1], o[2] + ca * x[2] + sa * y[2]]
        }
        Obj::PolylineCurve(pc) => {
            let (p, tt) = (&pc.pts, &pc.t);
            if p.len() < 2 || tt.len() != p.len() {
                return p.first().copied().unwrap_or([0.0, 0.0, 0.0]);
            }
            let mut i = 0;
            while i < p.len() - 2 && t > tt[i + 1] {
                i += 1;
            }
            lerp(&p[i], &p[i + 1], if tt[i + 1] == tt[i] { 0.0 } else { (t - tt[i]) / (tt[i + 1] - tt[i]) })
        }
        Obj::PolyCurve(pc) => {
            let tt = &pc.t;
            let mut i = 0;
            while i + 1 < pc.segs.len() && t > at(tt, i as i64 + 1) {
                i += 1;
            }
            match pc.segs.get(i) {
                Some(s) => curve_at(s, map(t, [at(tt, i as i64), at(tt, i as i64 + 1)], curve_domain(s))),
                None => [f64::NAN; 3],
            }
        }
        _ => [0.0, 0.0, 0.0],
    }
}

fn dist(a: &P3, b: &P3) -> f64 {
    hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}

/// `chordDev(p, a, b)`: the distance of p from the segment a–b.
pub fn chord_dev(p: &P3, a: &P3, b: &P3) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let l = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if l == 0.0 {
        return hypot3(ap[0], ap[1], ap[2]);
    }
    let s = jmax(0.0, jmin(1.0, (ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l));
    hypot3(ap[0] - s * ab[0], ap[1] - s * ab[1], ap[2] - s * ab[2])
}

/// Parameters where a curve may kink: knots of a NURBS curve (distinct, inside), polyline corners, poly curve joins.
fn breaks(c: &Obj, t0: f64, t1: f64) -> Vec<f64> {
    let mut out: Vec<f64> = vec![t0, t1];
    let mut add = |t: f64, out: &mut Vec<f64>| {
        if t > t0 && t < t1 {
            out.push(t);
        }
    };
    match c {
        Obj::NurbsCurve(n) => {
            let mut k = n.order as i64 - 1;
            while k < n.n as i64 - 1 {
                add(at(&n.knots, k), &mut out);
                k += 1;
            }
        }
        Obj::PolylineCurve(p) => {
            for t in &p.t {
                add(*t, &mut out);
            }
        }
        Obj::PolyCurve(p) => {
            for t in &p.t {
                add(*t, &mut out);
            }
            for (i, s) in p.segs.iter().enumerate() {
                let d = curve_domain(s);
                for u in breaks(s, d[0], d[1]) {
                    add(map(u, d, [at(&p.t, i as i64), at(&p.t, i as i64 + 1)]), &mut out);
                }
            }
        }
        Obj::ArcCurve(a) => {
            let n = ((a.angle[1] - a.angle[0]).abs() / (std::f64::consts::PI / 2.0)).ceil();
            let mut k = 1.0;
            while k < n {
                add(t0 + (t1 - t0) * k / n, &mut out);
                k += 1.0;
            }
        }
        _ => {}
    }
    // a Set (NaN equals NaN, -0 equals 0), sorted ascending
    let mut seen = std::collections::HashSet::new();
    let mut set: Vec<f64> = Vec::new();
    for x in out {
        let key = if x.is_nan() {
            u64::MAX
        } else if x == 0.0 {
            0
        } else {
            x.to_bits()
        };
        if seen.insert(key) {
            set.push(x);
        }
    }
    cc_m3d::js::sort_by(&mut set, |a, b| a - b);
    set
}

/// Options of `sampleCurve`.
#[derive(Clone, Copy, Debug)]
pub struct SampleOpts {
    pub max_depth: u32,
    pub min_pieces: usize,
}

impl Default for SampleOpts {
    fn default() -> Self {
        SampleOpts { max_depth: 10, min_pieces: 1 }
    }
}

/// The polyline `sampleCurve` returns.
#[derive(Clone, Debug, Default)]
pub struct Sampled {
    pub pts: Vec<P3>,
    pub ts: Vec<f64>,
}

/// `sampleCurve(c, tol, range)`: a polyline within `tol` of the curve between t0 and t1 (default its domain): every break
/// point kept, each piece cut in half while its middle (and quarter points) lie farther than `tol` from the chord.
pub fn sample_curve(c: &Obj, tol: f64, range: Option<[f64; 2]>) -> Sampled {
    sample_curve_with(c, tol, range, SampleOpts::default())
}

pub fn sample_curve_with(c: &Obj, tol: f64, range: Option<[f64; 2]>, o: SampleOpts) -> Sampled {
    let [t0, t1] = range.unwrap_or_else(|| curve_domain(c));
    let (lo, hi) = (jmin(t0, t1), jmax(t0, t1));
    let mut b = breaks(c, lo, hi);
    if b.len() - 1 < o.min_pieces {
        b = (0..=o.min_pieces).map(|k| lo + (hi - lo) * k as f64 / o.min_pieces as f64).collect();
    }
    let straight = matches!(c, Obj::LineCurve(_) | Obj::PolylineCurve(_)) || matches!(c, Obj::NurbsCurve(n) if n.order == 2);
    let mut s = Sampled { ts: vec![b[0]], pts: vec![curve_at(c, b[0])] };
    #[allow(clippy::too_many_arguments)]
    fn rec(c: &Obj, a: f64, pa: P3, b: f64, pb: P3, depth: u32, tol: f64, straight: bool, max_depth: u32, s: &mut Sampled) {
        if !straight && depth < max_depth {
            let m = (a + b) / 2.0;
            let pm = curve_at(c, m);
            let q1 = curve_at(c, a + (b - a) * 0.25);
            let q3 = curve_at(c, a + (b - a) * 0.75);
            if chord_dev(&pm, &pa, &pb) > tol
                || chord_dev(&q1, &pa, &pb) > tol
                || chord_dev(&q3, &pa, &pb) > tol
                || (depth < 2 && dist(&pa, &pb) == 0.0 && dist(&pm, &pa) > tol)
            {
                rec(c, a, pa, m, pm, depth + 1, tol, straight, max_depth, s);
                rec(c, m, pm, b, pb, depth + 1, tol, straight, max_depth, s);
                return;
            }
        }
        s.ts.push(b);
        s.pts.push(pb);
    }
    for k in 0..b.len().saturating_sub(1) {
        let pa = s.pts.last().copied().unwrap_or([f64::NAN; 3]);
        let pb = curve_at(c, b[k + 1]);
        rec(c, b[k], pa, b[k + 1], pb, 0, tol, straight, o.max_depth, &mut s);
    }
    if t0 > t1 {
        s.ts.reverse();
        s.pts.reverse();
    }
    s
}

// ---------------------------------------------------------------------------------------------------- surfaces

/// `surfaceDomain(s)`
pub fn surface_domain(s: &Obj) -> [[f64; 2]; 2] {
    match s {
        Obj::NurbsSurface(n) => [
            [at(&n.knots[0], n.order[0] as i64 - 2), at(&n.knots[0], n.n[0] as i64 - 1)],
            [at(&n.knots[1], n.order[1] as i64 - 2), at(&n.knots[1], n.n[1] as i64 - 1)],
        ],
        Obj::PlaneSurface(p) => p.domain,
        Obj::RevSurface(r) => {
            let a = r.t;
            let b = r.curve.as_deref().map(curve_domain).unwrap_or([0.0, 1.0]);
            if r.transposed { [b, a] } else { [a, b] }
        }
        Obj::SumSurface(s) => {
            [s.curves[0].as_deref().map(curve_domain).unwrap_or([0.0, 1.0]), s.curves[1].as_deref().map(curve_domain).unwrap_or([0.0, 1.0])]
        }
        _ => [[0.0, 1.0], [0.0, 1.0]],
    }
}

/// Rotate p about the line (o, unit axis z) by angle a (right hand).
fn rotate(p: &P3, o: &P3, z: &P3, a: f64) -> P3 {
    let v = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
    let (c, s) = (fd_cos(a), fd_sin(a));
    let d = v[0] * z[0] + v[1] * z[1] + v[2] * z[2];
    let x = [z[1] * v[2] - z[2] * v[1], z[2] * v[0] - z[0] * v[2], z[0] * v[1] - z[1] * v[0]];
    [0, 1, 2].map(|k| o[k] + v[k] * c + x[k] * s + z[k] * d * (1.0 - c))
}

/// `surfaceAt(s, u, v)`
pub fn surface_at(s: &Obj, u: f64, v: f64) -> P3 {
    match s {
        Obj::NurbsSurface(n) => nurbs_surface_at(n, u, v),
        Obj::PlaneSurface(p) => {
            let a = map(u, p.domain[0], p.extents[0]);
            let b = map(v, p.domain[1], p.extents[1]);
            let (o, x, y) = (&p.plane.o, &p.plane.x, &p.plane.y);
            [o[0] + a * x[0] + b * y[0], o[1] + a * x[1] + b * y[1], o[2] + a * x[2] + b * y[2]]
        }
        Obj::RevSurface(r) => {
            let Some(curve) = r.curve.as_deref() else { return [0.0, 0.0, 0.0] };
            let (mut a, mut t) = (u, v);
            if r.transposed {
                a = v;
                t = u;
            }
            let ang = map(a, r.t, r.angle);
            let (o, e) = (&r.axis[0], &r.axis[1]);
            let d = [e[0] - o[0], e[1] - o[1], e[2] - o[2]];
            let hl = hypot3(d[0], d[1], d[2]);
            let l = if hl == 0.0 || hl.is_nan() { 1.0 } else { hl };
            rotate(&curve_at(curve, t), o, &[d[0] / l, d[1] / l, d[2] / l], ang)
        }
        Obj::SumSurface(sm) => {
            let (Some(c0), Some(c1)) = (sm.curves[0].as_deref(), sm.curves[1].as_deref()) else { return [0.0, 0.0, 0.0] };
            let p = curve_at(c0, u);
            let q = curve_at(c1, v);
            [p[0] + q[0] + sm.base[0], p[1] + q[1] + sm.base[1], p[2] + q[2] + sm.base[2]]
        }
        _ => [0.0, 0.0, 0.0],
    }
}

/// `normalAt(s, u, v, dom)`: the unit normal (∂u × ∂v) by central differences, stepped back inside the domain at its
/// edges; `None` where it vanishes.
pub fn normal_at(s: &Obj, u: f64, v: f64, dom: Option<[[f64; 2]; 2]>) -> Option<P3> {
    let dom = dom.unwrap_or_else(|| surface_domain(s));
    let nz = |x: f64, d: f64| if x == 0.0 || x.is_nan() { d } else { x };
    let hu = nz((dom[0][1] - dom[0][0]) * 1e-5, 1e-9);
    let hv = nz((dom[1][1] - dom[1][0]) * 1e-5, 1e-9);
    let cu = jmin(jmax(u, dom[0][0] + hu), dom[0][1] - hu);
    let cv = jmin(jmax(v, dom[1][0] + hv), dom[1][1] - hv);
    let a = surface_at(s, cu - hu, cv);
    let b = surface_at(s, cu + hu, cv);
    let c = surface_at(s, cu, cv - hv);
    let d = surface_at(s, cu, cv + hv);
    let du = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let dv = [d[0] - c[0], d[1] - c[1], d[2] - c[2]];
    let n = [du[1] * dv[2] - du[2] * dv[1], du[2] * dv[0] - du[0] * dv[2], du[0] * dv[1] - du[1] * dv[0]];
    let l = hypot3(n[0], n[1], n[2]);
    if l > 0.0 && l.is_finite() { Some([n[0] / l, n[1] / l, n[2] / l]) } else { None }
}

pub const SURFACES_WE_EVALUATE: &[&str] = &["nurbsSurface", "planeSurface", "revSurface", "sumSurface"];
pub const CURVES_WE_EVALUATE: &[&str] = &["nurbsCurve", "lineCurve", "polylineCurve", "arcCurve", "polyCurve"];

/// `curveOk(c)`: every curve inside (a poly curve's segments, a revolution's or sum's curves) is one we evaluate.
pub fn curve_ok(c: Option<&Obj>) -> bool {
    curve_ok_depth(c, 0)
}
fn curve_ok_depth(c: Option<&Obj>, depth: u32) -> bool {
    let Some(c) = c else { return false };
    if depth > 32 || c.unread() || !CURVES_WE_EVALUATE.contains(&c.cls()) {
        return false;
    }
    match c {
        Obj::PolyCurve(p) => !p.segs.is_empty() && p.segs.iter().all(|s| curve_ok_depth(Some(s), depth + 1)),
        Obj::NurbsCurve(n) => n.knots.iter().all(|x| x.is_finite()) && n.cvs.iter().all(|x| x.is_finite()),
        _ => true,
    }
}

/// `surfaceOk(s)`
pub fn surface_ok(s: Option<&Obj>) -> bool {
    let Some(s) = s else { return false };
    if s.unread() || !SURFACES_WE_EVALUATE.contains(&s.cls()) {
        return false;
    }
    match s {
        Obj::RevSurface(r) => curve_ok(r.curve.as_deref()),
        Obj::SumSurface(m) => curve_ok(m.curves[0].as_deref()) && curve_ok(m.curves[1].as_deref()),
        Obj::NurbsSurface(n) => {
            n.knots[0].iter().all(|x| x.is_finite()) && n.knots[1].iter().all(|x| x.is_finite()) && n.cvs.iter().all(|x| x.is_finite())
        }
        _ => true,
    }
}
