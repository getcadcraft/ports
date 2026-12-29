//! io/step/geom.js (0.17.0): the geometry of a STEP file: placements, curves and surfaces, each evaluated and (for surfaces)
//! inverted, for the tessellator. Parameters of conics and of the angle surfaces are in radians (the reader converts a file's
//! plane-angle unit first).
//!
//! The JavaScript's objects of closures are structs with `at` / `project` methods here; a surface keeps the metadata the
//! tessellator reads (`kind`, `F`, `r`, `R`, `k`, `ru`, `rv`, `P`, `swapped`, `scale`, `flat`, periods).

use std::cell::OnceCell;
use std::rc::Rc;

use cc_m3d::js::{hypot3, max, min, truthy};
use cc_m3d::jsmath::JsMath;

pub type P3 = [f64; 3];
pub const TAU: f64 = 2.0 * std::f64::consts::PI;

pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: P3) -> f64 {
    hypot3(a[0], a[1], a[2])
}
pub fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
}

/// An axis2_placement_3d as origin and axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: P3,
    pub x: P3,
    pub y: P3,
    pub z: P3,
}

/// `frame(o, axis, ref)` (Part 42 build_axes: x is ref_direction made square to z; defaults (1,0,0) / (0,1,0)).
pub fn frame(o: P3, axis: Option<P3>, rf: Option<P3>) -> Frame {
    let z = axis.map_or([0.0, 0.0, 1.0], norm);
    let mut r = match rf {
        Some(r) => r,
        None => {
            if (z[0] - 1.0).abs() < 1e-12 && z[1].abs() < 1e-12 && z[2].abs() < 1e-12 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            }
        }
    };
    let mut x = sub(r, mul(z, dot(r, z)));
    if len(x) < 1e-12 {
        r = if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        x = sub(r, mul(z, dot(r, z)));
    }
    let x = norm(x);
    Frame { o, x, y: cross(z, x), z }
}
fn local(f: &Frame, p: P3) -> P3 {
    let d = sub(p, f.o);
    [dot(d, f.x), dot(d, f.y), dot(d, f.z)]
}
fn world(f: &Frame, a: f64, b: f64, c: f64) -> P3 {
    [
        f.o[0] + f.x[0] * a + f.y[0] * b + f.z[0] * c,
        f.o[1] + f.x[1] * a + f.y[1] * b + f.z[1] * c,
        f.o[2] + f.x[2] * a + f.y[2] * b + f.z[2] * c,
    ]
}

/// The angle nearest `near` that is congruent to a (mod period).
pub fn wrap_near(a: f64, near: f64, period: f64) -> f64 {
    if truthy(period) { a + cc_m3d::js::round((near - a) / period) * period } else { a }
}

fn rem_pos(t: f64, p: f64) -> f64 {
    ((t % p) + p) % p
}

// ---- curves ---------------------------------------------------------------------------------------------------------------

/// The kinds of curve.
#[derive(Clone, Debug)]
pub enum CKind {
    Line { p: P3, d: P3 },
    Circle { f: Frame, r: f64 },
    Ellipse { f: Frame, a: f64, b: f64 },
    Polyline { pts: Vec<P3> },
    Bspline(Box<Bs>),
}

/// A B-spline curve's data.
#[derive(Clone, Debug)]
pub struct Bs {
    pub p: usize,
    pub pts: Vec<P3>,
    pub u: Vec<f64>,
    pub w: Option<Vec<f64>>,
}

/// `{ kind, at(t), range, period, project(p) }`.
#[derive(Clone, Debug)]
pub struct Curve {
    pub kind: CKind,
    /// `null` (unbounded) is `None`
    pub range: Option<[f64; 2]>,
    pub period: f64,
}

pub fn line(p: P3, dir: P3) -> Curve {
    Curve { kind: CKind::Line { p, d: norm(dir) }, range: None, period: 0.0 }
}
pub fn circle(f: Frame, r: f64) -> Curve {
    Curve { kind: CKind::Circle { f, r }, range: Some([0.0, TAU]), period: TAU }
}
pub fn ellipse(f: Frame, a: f64, b: f64) -> Curve {
    Curve { kind: CKind::Ellipse { f, a, b }, range: Some([0.0, TAU]), period: TAU }
}
pub fn polyline(pts: Vec<P3>) -> Curve {
    let n = pts.len();
    Curve { kind: CKind::Polyline { pts }, range: Some([0.0, n as f64 - 1.0]), period: 0.0 }
}

/// Knots expanded by their multiplicities.
pub fn expand_knots(knots: &[f64], mults: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    for (i, &k) in knots.iter().enumerate() {
        let m = mults.get(i).copied().unwrap_or(0.0);
        let mut c = 0.0;
        while c < m {
            out.push(k);
            c += 1.0;
        }
    }
    out
}

/// The span index i with U[i] ≤ t < U[i+1] (the last non-empty one at the end).
fn span(u: &[f64], p: usize, n: usize, t: f64) -> usize {
    if t >= u[n + 1] {
        return n;
    }
    if t <= u[p] {
        return p;
    }
    let (mut lo, mut hi) = (p, n + 1);
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if t < u[mid] { hi = mid } else { lo = mid }
    }
    lo
}

/// The p + 1 non-zero basis functions at t in span i (Cox–de Boor, the triangular table).
fn basis(u: &[f64], p: usize, i: usize, t: f64, out: &mut [f64; 26]) {
    let mut left = [0.0f64; 26];
    let mut right = [0.0f64; 26];
    out[0] = 1.0;
    for j in 1..=p {
        left[j] = t - u[i + 1 - j];
        right[j] = u[i + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let tmp = if den != 0.0 { out[r] / den } else { 0.0 };
            out[r] = saved + right[r + 1] * tmp;
            saved = left[j - r] * tmp;
        }
        out[j] = saved;
    }
}

/// `bsplineCurve(p, P, U, W, closed)`; the JavaScript throws 'step.bad_bspline' when the knots do not fit (`None` here).
pub fn bspline_curve(p: usize, pts: Vec<P3>, u: Vec<f64>, w: Option<Vec<f64>>, closed: bool) -> Option<Curve> {
    if pts.is_empty() || p > 25 || u.len() != pts.len() + 1 + p {
        return None;
    }
    let n = pts.len() - 1;
    let range = [u[p], u[n + 1]];
    let bs = Bs { p, pts, u, w };
    let ends = [bs.eval(range[0]), bs.eval(range[1])];
    let mut ext = 0.0f64;
    for q in &bs.pts {
        ext = max(ext, len(*q));
    }
    let tol = 1e-9 * max(1.0, ext);
    let per = if len(sub(ends[0], ends[1])) < tol || (closed && len(sub(bs.pts[0], bs.pts[n])) < tol) { range[1] - range[0] } else { 0.0 };
    Some(Curve { kind: CKind::Bspline(Box::new(bs)), range: Some(range), period: per })
}

impl Bs {
    fn eval(&self, t: f64) -> P3 {
        let n = self.pts.len() - 1;
        let mut nb = [0.0f64; 26];
        let i = span(&self.u, self.p, n, t);
        basis(&self.u, self.p, i, t, &mut nb);
        let (mut x, mut y, mut z, mut w) = (0.0, 0.0, 0.0, 0.0);
        for r in 0..=self.p {
            let k = i - self.p + r;
            let b = nb[r] * self.w.as_ref().map_or(1.0, |w| w[k]);
            x += b * self.pts[k][0];
            y += b * self.pts[k][1];
            z += b * self.pts[k][2];
            w += b;
        }
        if self.w.is_some() { [x / w, y / w, z / w] } else { [x, y, z] }
    }
}

impl Curve {
    /// `at(t)`.
    pub fn at(&self, t: f64) -> P3 {
        match &self.kind {
            CKind::Line { p, d } => add(*p, mul(*d, t)),
            CKind::Circle { f, r } => world(f, r * t.jcos(), r * t.jsin(), 0.0),
            CKind::Ellipse { f, a, b } => world(f, a * t.jcos(), b * t.jsin(), 0.0),
            CKind::Polyline { pts } => {
                let n = pts.len() as f64;
                let i = max(0.0, min(n - 2.0, t.floor()));
                let f = t - i;
                let ii = i as usize;
                match (pts.get(ii), pts.get(ii + 1)) {
                    (Some(a), Some(b)) => add(mul(*a, 1.0 - f), mul(*b, f)),
                    _ => [f64::NAN; 3],
                }
            }
            CKind::Bspline(bs) => {
                let range = self.range.unwrap_or([0.0, 0.0]);
                let t = if truthy(self.period) { range[0] + rem_pos(t - range[0], self.period) } else { max(range[0], min(range[1], t)) };
                bs.eval(t)
            }
        }
    }

    /// `project(p)`: the parameter of the closest point.
    pub fn project(&self, q: P3) -> f64 {
        match &self.kind {
            CKind::Line { p, d } => dot(sub(q, *p), *d),
            CKind::Circle { f, .. } => {
                let l = local(f, q);
                let mut a = l[1].jatan2(l[0]);
                if a < 0.0 {
                    a += TAU;
                }
                a
            }
            CKind::Ellipse { f, a, b } => {
                let l = local(f, q);
                let mut t = (l[1] / b).jatan2(l[0] / a);
                for _ in 0..8 {
                    let x = a * t.jcos();
                    let y = b * t.jsin();
                    let dx = -a * t.jsin();
                    let dy = b * t.jcos();
                    let fv = (x - l[0]) * dx + (y - l[1]) * dy;
                    let df = dx * dx + dy * dy + (x - l[0]) * -x + (y - l[1]) * -y;
                    if !(df.abs() > 1e-30) {
                        break;
                    }
                    t -= fv / df;
                }
                if t < 0.0 {
                    t += TAU;
                }
                t % TAU
            }
            CKind::Polyline { pts } => {
                let n = pts.len();
                let (mut best, mut bd) = (0.0, f64::INFINITY);
                for i in 0..n.saturating_sub(1) {
                    let d = sub(pts[i + 1], pts[i]);
                    let l2 = dot(d, d);
                    let mut f = if l2 > 0.0 { dot(sub(q, pts[i]), d) / l2 } else { 0.0 };
                    f = max(0.0, min(1.0, f));
                    let e = len(sub(add(pts[i], mul(d, f)), q));
                    if e < bd {
                        bd = e;
                        best = i as f64 + f;
                    }
                }
                best
            }
            CKind::Bspline(bs) => {
                let range = self.range.unwrap_or([0.0, 0.0]);
                let per = self.period;
                let n = bs.pts.len() - 1;
                let m = max(32.0, 8.0 * (n as f64 + 1.0));
                let span0 = if truthy(range[1] - range[0]) { range[1] - range[0] } else { 1.0 };
                let (mut best, mut bd) = (range[0], f64::INFINITY);
                let mut k = 0.0;
                while k <= m {
                    let t = range[0] + span0 * k / m;
                    let d = len(sub(self.at(t), q));
                    if d < bd {
                        bd = d;
                        best = t;
                    }
                    k += 1.0;
                }
                let lim = |t: f64| if truthy(per) { t } else { max(range[0], min(range[1], t)) };
                let mut step = span0 / m;
                let mut it = 0;
                while it < 200 && step > 1e-13 * span0 {
                    let a = lim(best - step);
                    let b = lim(best + step);
                    let da = len(sub(self.at(a), q));
                    let db = len(sub(self.at(b), q));
                    if da < bd && da <= db {
                        bd = da;
                        best = a;
                    } else if db < bd {
                        bd = db;
                        best = b;
                    } else {
                        step /= 2.0;
                    }
                    it += 1;
                }
                if truthy(per) { range[0] + rem_pos(best - range[0], per) } else { best }
            }
        }
    }

    /// Curve kind name as the JavaScript spells it.
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            CKind::Line { .. } => "line",
            CKind::Circle { .. } => "circle",
            CKind::Ellipse { .. } => "ellipse",
            CKind::Polyline { .. } => "polyline",
            CKind::Bspline(_) => "bspline",
        }
    }
}

// ---- surfaces ------------------------------------------------------------------------------------------------------------

/// The kinds of surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Bspline,
    Revolution,
    Extrusion,
    Offset,
}

/// A B-spline surface's data (as given; `swapped` surfaces are evaluated with u and v exchanged).
#[derive(Debug)]
pub struct BsSurf {
    pu: usize,
    pv: usize,
    pts: Vec<Vec<P3>>,
    u: Vec<f64>,
    v: Vec<f64>,
    w: Option<Vec<Vec<f64>>>,
    ru: [f64; 2],
    rv: [f64; 2],
    period_u: f64,
    period_v: f64,
    grid_n: usize,
    col_u0: bool,
    col_u1: bool,
    col_v0: bool,
    col_v1: bool,
    poles: Vec<P3>,
    ptol: f64,
    swapped: bool,
    grid: OnceCell<Vec<(f64, f64, P3)>>,
}

/// A surface of revolution's data.
#[derive(Debug)]
pub struct RevSurf {
    curve: Rc<Curve>,
    o: P3,
    z: P3,
    ex: P3,
    ey: P3,
    rmax: f64,
}

/// A surface of linear extrusion's data.
#[derive(Debug)]
pub struct ExtSurf {
    curve: Rc<Curve>,
    vec: P3,
    d: P3,
    m: f64,
}

#[derive(Clone, Debug)]
enum Geo {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Bs(Rc<BsSurf>),
    Rev(Rc<RevSurf>),
    Ext(Rc<ExtSurf>),
    Offset(Rc<Surface>, f64),
}

/// `{ kind, at(u, v), project(p, hint?), periodU, periodV, scale, singular(p), flat }` and the fields the tessellator reads.
#[derive(Clone, Debug)]
pub struct Surface {
    pub kind: SKind,
    /// the placement of an elementary surface
    pub f: Option<Frame>,
    /// cylinder, sphere and torus (minor) radius
    pub r: f64,
    /// cone's radius at v = 0, torus' major radius
    pub big_r: f64,
    /// cone's radius per unit of v
    pub k: f64,
    pub period_u: f64,
    pub period_v: f64,
    pub scale: [f64; 2],
    pub flat: bool,
    pub ru: Option<[f64; 2]>,
    pub rv: Option<[f64; 2]>,
    /// B-spline control net (of the swapped surface when `swapped`)
    pub net_rows: Option<usize>,
    pub net_cols: Option<usize>,
    pub swapped: bool,
    geo: Geo,
}

fn base(kind: SKind, geo: Geo) -> Surface {
    Surface {
        kind,
        f: None,
        r: 0.0,
        big_r: 0.0,
        k: 0.0,
        period_u: 0.0,
        period_v: 0.0,
        scale: [1.0, 1.0],
        flat: false,
        ru: None,
        rv: None,
        net_rows: None,
        net_cols: None,
        swapped: false,
        geo,
    }
}

fn same_pt(a: P3, b: P3) -> bool {
    len(sub(a, b)) < 1e-7 * max(1.0, len(a))
}

/// `bsplineSurface(...)`; `None` where the JavaScript throws 'step.bad_bspline'.
#[allow(clippy::too_many_arguments)]
pub fn bspline_surface(
    pu: usize,
    pv: usize,
    p: Vec<Vec<P3>>,
    uk: Vec<f64>,
    vk: Vec<f64>,
    w: Option<Vec<Vec<f64>>>,
    _closed_u: bool,
    _closed_v: bool,
) -> Option<Surface> {
    if p.is_empty() || p[0].is_empty() || pu > 25 || pv > 25 {
        return None;
    }
    let nu = p.len() - 1;
    let nv = p[0].len() - 1;
    if uk.len() != nu + pu + 2 || vk.len() != nv + pv + 2 || p.iter().any(|row| row.len() != nv + 1) {
        return None;
    }
    let ru = [uk[pu], uk[nu + 1]];
    let rv = [vk[pv], vk[nv + 1]];
    let col = |row: &[P3]| row.iter().all(|q| same_pt(*q, row[0]));
    let meet = |a: &[P3], b: &[P3]| a.iter().zip(b).all(|(q, r)| same_pt(*q, *r));
    let c_u0 = p.iter().map(|r| r[0]).collect::<Vec<_>>();
    let c_un = p.iter().map(|r| r[nv]).collect::<Vec<_>>();
    let (col_u0, col_u1) = (col(&p[0]), col(&p[nu]));
    let (col_v0, col_v1) = (col(&c_u0), col(&c_un));
    let period_u = if meet(&p[0], &p[nu]) && !col_u0 { ru[1] - ru[0] } else { 0.0 };
    let period_v = if meet(&c_u0, &c_un) && !col_v0 { rv[1] - rv[0] } else { 0.0 };
    let (mut lu, mut lv) = (0.0, 0.0);
    for a in 0..nu {
        for b in 0..=nv {
            lu += len(sub(p[a + 1][b], p[a][b]));
        }
    }
    for row in p.iter().take(nu + 1) {
        for b in 0..nv {
            lv += len(sub(row[b + 1], row[b]));
        }
    }
    let dru = if truthy(ru[1] - ru[0]) { ru[1] - ru[0] } else { 1.0 };
    let drv = if truthy(rv[1] - rv[0]) { rv[1] - rv[0] } else { 1.0 };
    let su = max(1e-9, lu / (nv as f64 + 1.0) / dru);
    let sv = max(1e-9, lv / (nu as f64 + 1.0) / drv);
    let grid_n = (48usize).min((8usize).max(3 * nu.max(nv)));
    let mut poles = Vec::new();
    if col_u0 {
        poles.push(p[0][0]);
    }
    if col_u1 {
        poles.push(p[nu][0]);
    }
    let poles_across_u = (col_u0 || col_u1) && !(col_v0 || col_v1);
    if col_v0 {
        poles.push(p[0][0]);
    }
    if col_v1 {
        poles.push(p[0][nv]);
    }
    let mut mx = 1.0f64;
    for row in &p {
        for q in row {
            mx = max(mx, len(*q));
        }
    }
    let ptol = 1e-6 * mx;
    let rows = p.len();
    let cols = p[0].len();
    let bs = Rc::new(BsSurf {
        pu,
        pv,
        pts: p,
        u: uk,
        v: vk,
        w,
        ru,
        rv,
        period_u,
        period_v,
        grid_n,
        col_u0,
        col_u1,
        col_v0,
        col_v1,
        poles,
        ptol,
        swapped: poles_across_u,
        grid: OnceCell::new(),
    });
    let mut s = base(SKind::Bspline, Geo::Bs(bs));
    if poles_across_u {
        s.period_u = period_v;
        s.period_v = period_u;
        s.scale = [sv, su];
        s.ru = Some(rv);
        s.rv = Some(ru);
        s.swapped = true;
        s.net_rows = Some(cols);
        s.net_cols = Some(rows);
    } else {
        s.period_u = period_u;
        s.period_v = period_v;
        s.scale = [su, sv];
        s.ru = Some(ru);
        s.rv = Some(rv);
        s.net_rows = Some(rows);
        s.net_cols = Some(cols);
    }
    Some(s)
}

impl BsSurf {
    fn raw_at(&self, u: f64, v: f64) -> P3 {
        let (nu, nv) = (self.pts.len() - 1, self.pts[0].len() - 1);
        let u = max(self.ru[0], min(self.ru[1], u));
        let v = max(self.rv[0], min(self.rv[1], v));
        let i = span(&self.u, self.pu, nu, u);
        let j = span(&self.v, self.pv, nv, v);
        let (mut bu, mut bv) = ([0.0f64; 26], [0.0f64; 26]);
        basis(&self.u, self.pu, i, u, &mut bu);
        basis(&self.v, self.pv, j, v, &mut bv);
        let (mut x, mut y, mut z, mut w) = (0.0, 0.0, 0.0, 0.0);
        for a in 0..=self.pu {
            for b in 0..=self.pv {
                let ka = i - self.pu + a;
                let kb = j - self.pv + b;
                let f = bu[a] * bv[b] * self.w.as_ref().map_or(1.0, |w| w[ka][kb]);
                let q = self.pts[ka][kb];
                x += f * q[0];
                y += f * q[1];
                z += f * q[2];
                w += f;
            }
        }
        if self.w.is_some() { [x / w, y / w, z / w] } else { [x, y, z] }
    }
    fn wrap_u(&self, u: f64) -> f64 {
        if truthy(self.period_u) { self.ru[0] + rem_pos(u - self.ru[0], self.period_u) } else { u }
    }
    fn wrap_v(&self, v: f64) -> f64 {
        if truthy(self.period_v) { self.rv[0] + rem_pos(v - self.rv[0], self.period_v) } else { v }
    }
    fn at_p(&self, u: f64, v: f64) -> P3 {
        self.raw_at(self.wrap_u(u), self.wrap_v(v))
    }
    fn samples(&self) -> &Vec<(f64, f64, P3)> {
        self.grid.get_or_init(|| {
            let g = self.grid_n;
            let mut out = Vec::new();
            for a in 0..=g {
                for b in 0..=g {
                    if (a == 0 && self.col_u0) || (a == g && self.col_u1) || (b == 0 && self.col_v0) || (b == g && self.col_v1) {
                        continue;
                    }
                    let u = self.ru[0] + (self.ru[1] - self.ru[0]) * a as f64 / g as f64;
                    let v = self.rv[0] + (self.rv[1] - self.rv[0]) * b as f64 / g as f64;
                    out.push((u, v, self.raw_at(u, v)));
                }
            }
            out
        })
    }
    fn project(&self, q: P3, hint: Option<[f64; 2]>) -> [f64; 2] {
        let (ru, rv) = (self.ru, self.rv);
        let (mut u, mut v);
        match hint {
            Some(h) => {
                u = h[0];
                v = h[1];
            }
            None => {
                u = f64::NAN;
                v = f64::NAN;
                let mut bd = f64::INFINITY;
                for &(a, b, p) in self.samples() {
                    let d = len(sub(p, q));
                    if d < bd {
                        bd = d;
                        u = a;
                        v = b;
                    }
                }
            }
        }
        let dru = if truthy(ru[1] - ru[0]) { ru[1] - ru[0] } else { 1.0 };
        let drv = if truthy(rv[1] - rv[0]) { rv[1] - rv[0] } else { 1.0 };
        let hu = 1e-6 * dru;
        let hv = 1e-6 * drv;
        for _ in 0..30 {
            let s = self.raw_at(u, v);
            let su = mul(sub(self.raw_at(u + hu, v), self.raw_at(u - hu, v)), 1.0 / (2.0 * hu));
            let sv = mul(sub(self.raw_at(u, v + hv), self.raw_at(u, v - hv)), 1.0 / (2.0 * hv));
            let r = sub(s, q);
            let a11 = dot(su, su);
            let a12 = dot(su, sv);
            let a22 = dot(sv, sv);
            let b1 = -dot(r, su);
            let b2 = -dot(r, sv);
            let det = a11 * a22 - a12 * a12;
            let (mut du, mut dv);
            if det.abs() > 1e-12 * max(1e-30, a11 * a22) {
                du = (b1 * a22 - b2 * a12) / det;
                dv = (a11 * b2 - a12 * b1) / det;
            } else if a22 > 1e-30 && a22 >= a11 {
                du = 0.0;
                dv = b2 / a22;
            } else if a11 > 1e-30 {
                du = b1 / a11;
                dv = 0.0;
            } else {
                break;
            }
            let nu2 = if truthy(self.period_u) { u + du } else { max(ru[0], min(ru[1], u + du)) };
            let nv2 = if truthy(self.period_v) { v + dv } else { max(rv[0], min(rv[1], v + dv)) };
            du = nu2 - u;
            dv = nv2 - v;
            u = nu2;
            v = nv2;
            if du.abs() < 1e-13 * dru && dv.abs() < 1e-13 * drv {
                break;
            }
        }
        if truthy(self.period_u) {
            u = ru[0] + rem_pos(u - ru[0], self.period_u);
        }
        if truthy(self.period_v) {
            v = rv[0] + rem_pos(v - rv[0], self.period_v);
        }
        [u, v]
    }
}

pub fn plane(f: Frame) -> Surface {
    let mut s = base(SKind::Plane, Geo::Plane);
    s.f = Some(f);
    s.flat = true;
    s
}
pub fn cylinder(f: Frame, r: f64) -> Surface {
    let mut s = base(SKind::Cylinder, Geo::Cylinder);
    s.f = Some(f);
    s.r = r;
    s.period_u = TAU;
    s.scale = [r, 1.0];
    s
}
/// Cone: radius R at v = 0, growing by tan(semi) per unit of v along z (Part 42). The apex (radius 0) is a pole.
pub fn cone(f: Frame, r0: f64, semi: f64) -> Surface {
    let mut s = base(SKind::Cone, Geo::Cone);
    let k = semi.jtan();
    s.f = Some(f);
    s.big_r = r0;
    s.k = k;
    s.period_u = TAU;
    s.scale = [max(r0.abs(), 1e-6), cc_m3d::js::hypot2(k, 1.0)];
    s
}
pub fn sphere(f: Frame, r: f64) -> Surface {
    let mut s = base(SKind::Sphere, Geo::Sphere);
    s.f = Some(f);
    s.r = r;
    s.period_u = TAU;
    s.scale = [r, r];
    s
}
pub fn torus(f: Frame, big: f64, r: f64) -> Surface {
    let mut s = base(SKind::Torus, Geo::Torus);
    s.f = Some(f);
    s.big_r = big;
    s.r = r;
    s.period_u = TAU;
    s.period_v = TAU;
    s.scale = [big + r, r];
    s
}

fn curve_start(c: &Curve) -> f64 {
    c.range.map_or(0.0, |r| r[0])
}
fn curve_len(c: &Curve, span: f64, m: i32) -> f64 {
    let t0 = curve_start(c);
    let mut l = 0.0;
    let mut prev = c.at(t0);
    for i in 1..=m {
        let q = c.at(t0 + span * f64::from(i) / f64::from(m));
        l += len(sub(q, prev));
        prev = q;
    }
    l
}

/// The swept curve turned about the axis by u; v is the curve's parameter.
pub fn revolution(curve: Rc<Curve>, o: P3, axis: P3) -> Surface {
    let z = norm(axis);
    let p0 = curve.at(curve_start(&curve));
    let d0 = sub(p0, o);
    let r0 = sub(d0, mul(z, dot(d0, z)));
    let ex = if len(r0) > 1e-12 { norm(r0) } else { frame(o, Some(z), None).x };
    let ey = cross(z, ex);
    let span = curve.range.map_or(1.0, |r| r[1] - r[0]);
    let l = curve_len(&curve, span, 16);
    let mut rmax = 1e-6;
    for i in 0..=16 {
        let q = curve.at(curve_start(&curve) + span * f64::from(i) / 16.0);
        let d = sub(q, o);
        rmax = max(rmax, len(sub(d, mul(z, dot(d, z)))));
    }
    let mut s = base(SKind::Revolution, Geo::Rev(Rc::new(RevSurf { curve, o, z, ex, ey, rmax })));
    s.period_u = TAU;
    s.scale = [rmax, l / if truthy(span) { span } else { 1.0 }];
    s
}

pub fn extrusion(curve: Rc<Curve>, vec: P3) -> Surface {
    let d = norm(vec);
    let m = len(vec);
    let span = curve.range.map_or(1.0, |r| r[1] - r[0]);
    let l = curve_len(&curve, span, 16);
    let flat = matches!(curve.kind, CKind::Line { .. } | CKind::Polyline { .. });
    let period = curve.period;
    let mut s = base(SKind::Extrusion, Geo::Ext(Rc::new(ExtSurf { curve, vec, d, m })));
    s.period_u = if truthy(period) { period } else { 0.0 };
    s.scale = [l / if truthy(span) { span } else { 1.0 }, if truthy(m) { m } else { 1.0 }];
    s.flat = flat;
    s
}

/// An offset surface, approximated: the basis moved along its numerical normal by d.
pub fn offset(basis: Surface, d: f64) -> Surface {
    let mut s = basis.clone();
    s.kind = SKind::Offset;
    s.geo = Geo::Offset(Rc::new(basis), d);
    s
}

impl Surface {
    /// Kind name as the JavaScript spells it.
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            SKind::Plane => "plane",
            SKind::Cylinder => "cylinder",
            SKind::Cone => "cone",
            SKind::Sphere => "sphere",
            SKind::Torus => "torus",
            SKind::Bspline => "bspline",
            SKind::Revolution => "revolution",
            SKind::Extrusion => "extrusion",
            SKind::Offset => "offset",
        }
    }

    /// The B-spline net's rows and columns (of what `at` evaluates) for the kinds that have one.
    pub fn net(&self) -> Option<(usize, usize)> {
        Some((self.net_rows?, self.net_cols?))
    }

    fn frame(&self) -> Frame {
        self.f.unwrap_or(Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] })
    }

    /// `at(u, v)`.
    pub fn at(&self, u: f64, v: f64) -> P3 {
        match &self.geo {
            Geo::Plane => world(&self.frame(), u, v, 0.0),
            Geo::Cylinder => world(&self.frame(), self.r * u.jcos(), self.r * u.jsin(), v),
            Geo::Cone => {
                let r = self.big_r + v * self.k;
                world(&self.frame(), r * u.jcos(), r * u.jsin(), v)
            }
            Geo::Sphere => {
                let r = self.r;
                world(&self.frame(), r * v.jcos() * u.jcos(), r * v.jcos() * u.jsin(), r * v.jsin())
            }
            Geo::Torus => {
                let c = self.big_r + self.r * v.jcos();
                world(&self.frame(), c * u.jcos(), c * u.jsin(), self.r * v.jsin())
            }
            Geo::Bs(b) => {
                if b.swapped {
                    b.at_p(v, u)
                } else {
                    b.at_p(u, v)
                }
            }
            Geo::Rev(r) => {
                let p = r.curve.at(v);
                let d = sub(p, r.o);
                let h = dot(d, r.z);
                let rr = sub(d, mul(r.z, h));
                let c = u.jcos();
                let s = u.jsin();
                add(add(r.o, mul(r.z, h)), add(mul(rr, c), mul(cross(r.z, rr), s)))
            }
            Geo::Ext(e) => add(e.curve.at(u), mul(e.vec, v)),
            Geo::Offset(b, d) => {
                let (hu, hv) = (1e-6, 1e-6);
                let su = sub(b.at(u + hu, v), b.at(u - hu, v));
                let sv = sub(b.at(u, v + hv), b.at(u, v - hv));
                let n = norm(cross(su, sv));
                add(b.at(u, v), mul(n, *d))
            }
        }
    }

    /// `project(q, hint)`: the (u, v) of the closest point.
    pub fn project(&self, q: P3, hint: Option<[f64; 2]>) -> [f64; 2] {
        match &self.geo {
            Geo::Plane => {
                let l = local(&self.frame(), q);
                [l[0], l[1]]
            }
            Geo::Cylinder => {
                let l = local(&self.frame(), q);
                let mut a = l[1].jatan2(l[0]);
                if a < 0.0 {
                    a += TAU;
                }
                [a, l[2]]
            }
            Geo::Cone => {
                let l = local(&self.frame(), q);
                let mut a = l[1].jatan2(l[0]);
                if a < 0.0 {
                    a += TAU;
                }
                let rho = cc_m3d::js::hypot2(l[0], l[1]);
                let c = cc_m3d::js::hypot2(self.k, 1.0);
                [a, ((rho - self.big_r) * self.k + l[2]) / (c * c)]
            }
            Geo::Sphere => {
                let l = local(&self.frame(), q);
                let mut a = l[1].jatan2(l[0]);
                if a < 0.0 {
                    a += TAU;
                }
                [a, l[2].jatan2(cc_m3d::js::hypot2(l[0], l[1]))]
            }
            Geo::Torus => {
                let l = local(&self.frame(), q);
                let mut a = l[1].jatan2(l[0]);
                if a < 0.0 {
                    a += TAU;
                }
                let mut b = l[2].jatan2(cc_m3d::js::hypot2(l[0], l[1]) - self.big_r);
                if b < 0.0 {
                    b += TAU;
                }
                [a, b]
            }
            Geo::Bs(b) => {
                if b.swapped {
                    let r = b.project(q, hint.map(|h| [h[1], h[0]]));
                    [r[1], r[0]]
                } else {
                    b.project(q, hint)
                }
            }
            Geo::Rev(r) => {
                let d = sub(q, r.o);
                let h = dot(d, r.z);
                let rr = sub(d, mul(r.z, h));
                let mut a = dot(rr, r.ey).jatan2(dot(rr, r.ex));
                if a < 0.0 {
                    a += TAU;
                }
                let back = add(add(r.o, mul(r.z, h)), mul(r.ex, len(rr)));
                [a, r.curve.project(back)]
            }
            Geo::Ext(e) => {
                let m = if truthy(e.m) { e.m } else { 1.0 };
                let mut v = 0.0;
                let mut u = e.curve.project(q);
                for _ in 0..10 {
                    let c = e.curve.at(u);
                    v = dot(sub(q, c), e.d) / m;
                    let nu = e.curve.project(sub(q, mul(e.vec, v)));
                    if (nu - u).abs() < 1e-12 {
                        break;
                    }
                    u = nu;
                }
                [u, v]
            }
            Geo::Offset(b, _) => b.project(q, hint),
        }
    }

    /// `singular(q)`: is the point a pole (a pole line of the (u, v) domain)?
    pub fn singular(&self, q: P3) -> bool {
        match &self.geo {
            Geo::Plane | Geo::Cylinder | Geo::Torus | Geo::Ext(_) => false,
            Geo::Cone => {
                let l = local(&self.frame(), q);
                cc_m3d::js::hypot2(l[0], l[1]) < 1e-9 * max(max(1.0, self.big_r.abs()), l[2].abs())
            }
            Geo::Sphere => {
                let l = local(&self.frame(), q);
                cc_m3d::js::hypot2(l[0], l[1]) < 1e-9 * self.r
            }
            Geo::Bs(b) => !b.poles.is_empty() && b.poles.iter().any(|p| len(sub(*p, q)) <= b.ptol),
            Geo::Rev(r) => {
                let d = sub(q, r.o);
                len(sub(d, mul(r.z, dot(d, r.z)))) < 1e-9 * max(1.0, r.rmax)
            }
            Geo::Offset(b, _) => b.singular(q),
        }
    }
}
