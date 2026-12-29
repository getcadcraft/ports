//! nurbs/loftcenter.js — cc-nurbs: a loft that follows a centerline between its sections. Every section gets a station (where the
//! centerline crosses its plane, else the point nearest its middle); every section is written in the least-turning frame at its
//! station and the outlines are blended there as a plain loft would blend them; copies of the blended outline are placed along the
//! curve (at most 15 degrees of turn apart, then doubled until the surface is within `tol` of a copy placed halfway) and the surface
//! is interpolated through them, in pieces that meet at the joints where the curve's curvature jumps. Ported from
//! `modelcraft-v0.17.0/app/nurbs/loftcenter.js`: [`loft_center`] with `shape`, `measure`, `joints`, `station`, `align`, `join_v`
//! and `off_v`.

use std::collections::HashMap;

use crate::js;
use crate::nurbs_construct::{self as k_, Frame, LoftOpts, LoftRows};
use crate::nurbs_continuity as g;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_loftends::{self as le, EndReport, EndSpec, LoftEndsOpts, Section};
use crate::nurbs_match::{self as m, MatchOpts};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

const DEG: f64 = 180.0 / std::f64::consts::PI;
const CORNER: f64 = 0.5;
const TURN: f64 = 15.0;
const AT_END: f64 = 0.001;
const BLEND: f64 = 0.3;
const FD: f64 = 1e-5;

fn e(code: &'static str) -> Fail {
    Fail::new(code)
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    v::dot(&a, &b)
}
fn len(a: P3) -> f64 {
    v::len(&a)
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn angle(a: P3, b: P3) -> f64 {
    v::angle(&a, &b)
}
fn fixed(x: f64, d: usize) -> f64 {
    js::str_num(&js::to_fixed(x, d))
}
fn xyz(p: P3) -> Vec<(&'static str, FailVar)> {
    vec![("x", FailVar::Num(fixed(p[0], 3))), ("y", FailVar::Num(fixed(p[1], 3))), ("z", FailVar::Num(fixed(p[2], 3)))]
}
fn maxf(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, js::max)
}

fn samples(cv: &Curve, n: usize) -> Vec<P3> {
    let (a, b) = c::domain(cv);
    (0..=n).map(|i| c::point(cv, a + (b - a) * i as f64 / n as f64)).collect()
}
fn mean(pts: &[P3]) -> P3 {
    mul(pts.iter().fold([0.0, 0.0, 0.0], |s2, p| add(s2, *p)), 1.0 / pts.len() as f64)
}
fn closed_curve(cv: &Curve, size: f64) -> bool {
    let (a, b) = c::ends_of(cv);
    dist(a, b) <= 1e-6 * size + 1e-9
}

struct Shape {
    mid: P3,
    r: f64,
    plane: Option<P3>,
}

/// Middle, size and (when it has one) plane of a section.
fn shape(cv: &Curve) -> Shape {
    let mut pts = samples(cv, 96);
    if dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
        pts.pop();
    }
    let mid = mean(&pts);
    let r = maxf(pts.iter().map(|p| dist(*p, mid)));
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..pts.len() {
        n = add(n, v::cross(sub(pts[i], mid), sub(pts[(i + 1) % pts.len()], mid)));
    }
    let mut plane = None;
    if len(n) > 1e-6 * r * r {
        n = norm(n);
        if maxf(pts.iter().map(|p| dot(sub(*p, mid), n).abs())) <= 1e-3 * r + 1e-9 {
            plane = Some(n);
        }
    }
    Shape { mid, r, plane }
}

/// Arc length along the curve, both ways, from a table.
struct Measure {
    a: f64,
    b: f64,
    u: Vec<f64>,
    s: Vec<f64>,
    length: f64,
}

fn find(list: &[f64], x: f64) -> usize {
    let (mut lo, mut hi) = (0usize, list.len().saturating_sub(1));
    while hi - lo > 1 {
        let m2 = (lo + hi) >> 1;
        if list[m2] <= x {
            lo = m2;
        } else {
            hi = m2;
        }
    }
    lo
}

impl Measure {
    fn new(cl: &Curve) -> Measure {
        let (a, b) = c::domain(cl);
        let mut us: Vec<f64> = vec![a, b];
        for &k in &cl.knots {
            if k > a && k < b {
                us.push(k);
            }
        }
        for i in 1..256 {
            us.push(a + (b - a) * i as f64 / 256.0);
        }
        us.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        us.dedup();
        let mut s2 = vec![0.0];
        for i in 1..us.len() {
            let prev = s2[i - 1];
            s2.push(prev + c::arc_length(cl, Some(us[i - 1]), Some(us[i])));
        }
        let length = s2[s2.len() - 1];
        Measure { a, b, u: us, s: s2, length }
    }
    fn at(&self, cl: &Curve, x: f64) -> f64 {
        let i = find(&self.u, x);
        self.s[i] + if x > self.u[i] { c::arc_length(cl, Some(self.u[i]), Some(x)) } else { 0.0 }
    }
    fn param(&self, cl: &Curve, len2: f64) -> f64 {
        if len2 <= 0.0 {
            return self.a;
        }
        if len2 >= self.length {
            return self.b;
        }
        let i = find(&self.s, len2);
        let (mut lo, mut hi) = (self.u[i], self.u[i + 1]);
        let ds = self.s[i + 1] - self.s[i];
        let mut x = lo + (hi - lo) * (len2 - self.s[i]) / (if js::truthy(ds) { ds } else { 1.0 });
        for _ in 0..20 {
            let f = self.s[i] + c::arc_length(cl, Some(self.u[i]), Some(x)) - len2;
            if f.abs() <= 1e-12 * self.length {
                break;
            }
            if f > 0.0 {
                hi = x;
            } else {
                lo = x;
            }
            let sp = len(c::derivs(cl, x, 1)[1]);
            let mut next = if sp > 1e-300 { x - f / sp } else { (lo + hi) / 2.0 };
            if !(next > lo && next < hi) {
                next = (lo + hi) / 2.0;
            }
            x = next;
        }
        x
    }
}

/// Joints of the centerline: a corner is refused; where only the curvature jumps the surface is built in two pieces.
fn joints(cl: &Curve, size: f64) -> Result<Vec<f64>, Fail> {
    let (a, b) = c::domain(cl);
    let eps = (b - a) * 1e-9;
    let mut breaks = Vec::new();
    let mut seen: Vec<f64> = Vec::new();
    for &k in &cl.knots {
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        if !(k > a + eps && k < b - eps) {
            continue;
        }
        let turn = angle(c::tangent(cl, k - eps), c::tangent(cl, k + eps)) * DEG;
        if turn > CORNER {
            let mut vars = xyz(c::point(cl, k));
            vars.push(("deg", FailVar::Num(fixed(turn, 1))));
            return Err(Fail::with("nurbs.err.center_corner", vars));
        }
        if dist(c::curvature_vector(cl, k - eps), c::curvature_vector(cl, k + eps)) * size > 1e-3 {
            breaks.push(k);
        }
    }
    Ok(breaks)
}

/// Where on the centerline a section belongs (a curve parameter).
fn station(cl: &Curve, sh: &Shape, n: usize) -> Result<f64, Fail> {
    let mut u: Option<f64> = None;
    let mut best = f64::INFINITY;
    if let Some(plane) = sh.plane {
        let (a, b) = c::domain(cl);
        let nn = 1024usize;
        let f = |x: f64| dot(sub(c::point(cl, x), sh.mid), plane);
        let zero = 1e-7 * sh.r + 1e-9;
        let mut take = |x: f64| {
            let d = dist(c::point(cl, x), sh.mid);
            if d < best {
                best = d;
                u = Some(x);
            }
        };
        let mut x0 = a;
        let mut f0 = f(a);
        if f0.abs() <= zero {
            take(a);
        }
        for i in 1..=nn {
            let x1 = if i == nn { b } else { a + (b - a) * i as f64 / nn as f64 };
            let f1 = f(x1);
            if f1.abs() <= zero {
                take(x1);
            } else if f0.abs() > zero && f0 * f1 < 0.0 {
                let (mut lo, mut hi) = (x0, x1);
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if f(mid) * f0 > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                take((lo + hi) / 2.0);
            }
            x0 = x1;
            f0 = f1;
        }
    } else {
        let near = c::closest_param(cl, sh.mid, None);
        u = Some(near.0);
        best = near.2;
    }
    match u {
        Some(x) if !(best > 2.0 * sh.r + 1e-6) => Ok(x),
        _ => Err(Fail::with("nurbs.err.center_miss", vec![("n", FailVar::Num(n as f64))])),
    }
}

/// A local frame: origin and the three axes.
fn to_local(cv: &Curve, f: &Frame) -> Curve {
    Curve {
        deg: cv.deg,
        knots: cv.knots.clone(),
        w: cv.w.clone(),
        cvs: cv
            .cvs
            .iter()
            .map(|p| {
                let d = sub(*p, f.o);
                [dot(d, f.r), dot(d, f.s), dot(d, f.t)]
            })
            .collect(),
    }
}
fn to_world(cv: &Curve, f: &Frame) -> Curve {
    Curve {
        deg: cv.deg,
        knots: cv.knots.clone(),
        w: cv.w.clone(),
        cvs: cv.cvs.iter().map(|p| add(f.o, add(add(mul(f.r, p[0]), mul(f.s, p[1])), mul(f.t, p[2])))).collect(),
    }
}

/// Turn the local outline `cv` (and, closed, move its start) so that it runs the same way as `prev`: no twist and no fold.
fn align(cv: &Curve, prev: &Curve) -> Result<Curve, Fail> {
    let sc = shape(cv);
    let size = js::max(sc.r, 1e-9);
    let area = |q: &Curve| -> f64 {
        let p = samples(q, 96);
        let m2 = mean(&p[..p.len() - 1]);
        let mut z = 0.0;
        for i in 0..p.len() - 1 {
            z += (p[i][0] - m2[0]) * (p[i + 1][1] - m2[1]) - (p[i][1] - m2[1]) * (p[i + 1][0] - m2[0]);
        }
        z
    };
    let (es, ee) = c::ends_of(cv);
    let (fs, fe) = c::ends_of(prev);
    let rel = |p: P3, m2: P3| -> P3 { [p[0] - m2[0], p[1] - m2[1], 0.0] };
    let pm = shape(prev).mid;
    if !closed_curve(cv, size) || !closed_curve(prev, size) {
        let a = dist(rel(es, sc.mid), rel(fs, pm)) + dist(rel(ee, sc.mid), rel(fe, pm));
        let b = dist(rel(ee, sc.mid), rel(fs, pm)) + dist(rel(es, sc.mid), rel(fe, pm));
        return Ok(if b < a - 1e-9 { c::reverse(cv) } else { cv.clone() });
    }
    let out = if area(cv) * area(prev) < 0.0 { c::reverse(cv) } else { cv.clone() };
    let want = rel(fs, pm);
    let have = rel(c::ends_of(&out).0, sc.mid);
    if len(want) < 1e-9 || len(have) < 1e-9 || angle(want, have) * DEG <= 45.0 {
        return Ok(out);
    }
    let (a, b) = c::domain(&out);
    let target = norm(want);
    let facing = |u: f64| angle(rel(c::point(&out, u), sc.mid), target);
    let mut count: Vec<(f64, usize)> = Vec::new();
    for &k in &out.knots {
        if k > a && k < b {
            match count.iter_mut().find(|x| x.0 == k) {
                Some(x) => x.1 += 1,
                None => count.push((k, 1)),
            }
        }
    }
    let corners: Vec<f64> = count
        .iter()
        .filter(|(k, m2)| *m2 >= out.deg && angle(c::tangent(&out, k - (b - a) * 1e-9), c::tangent(&out, k + (b - a) * 1e-9)) * DEG > 5.0)
        .map(|(k, _)| *k)
        .collect();
    let cands: Vec<f64> =
        if corners.is_empty() { (0..719).map(|i| a + (b - a) * (i + 1) as f64 / 720.0).collect() } else { corners.clone() };
    let mut at = f64::NAN;
    let mut best = f64::INFINITY;
    for &u in &cands {
        let d = facing(u);
        if d < best {
            best = d;
            at = u;
        }
    }
    if corners.is_empty() {
        let mut step = (b - a) / 720.0;
        for _ in 0..40 {
            step /= 2.0;
            for u in [at - step, at + step] {
                if u > a && u < b && facing(u) < facing(at) {
                    at = u;
                }
            }
        }
        for (k, _) in &count {
            if (k - at).abs() < (b - a) * 1e-6 {
                at = *k;
            }
        }
    }
    let (head, tail) = c::split(&out, at).map_err(e)?;
    c::join(&[tail, head], 1e-6 * size + 1e-9).map_err(e)
}

/// Pieces that meet end to end in v made one surface (the shared row once).
fn join_v(pieces: Vec<Surface>) -> Result<Surface, Fail> {
    let mut it = pieces.into_iter();
    let Some(mut out) = it.next() else { return Err(e("nurbs.err.cv_count")) };
    for mut b in it {
        let p = out.deg_v.max(b.deg_v);
        if out.deg_v < p {
            out = s::elevate(&out, 'v', p - out.deg_v).map_err(e)?;
        }
        if b.deg_v < p {
            b = s::elevate(&b, 'v', p - b.deg_v).map_err(e)?;
        }
        let rational = out.w.is_some() || b.w.is_some();
        let ones = |sf: &Surface| -> Vec<Vec<f64>> {
            sf.w.clone().unwrap_or_else(|| sf.cvs.iter().map(|row| row.iter().map(|_| 1.0).collect()).collect())
        };
        let mut kv: Vec<f64> = out.knots_v[..out.knots_v.len() - 1].to_vec();
        kv.extend_from_slice(&b.knots_v[p + 1..]);
        let cvs: Vec<Vec<P3>> = out
            .cvs
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut r = row.clone();
                r.extend_from_slice(&b.cvs[i][1..]);
                r
            })
            .collect();
        let w = if rational {
            let (x, y) = (ones(&out), ones(&b));
            Some(
                x.iter()
                    .enumerate()
                    .map(|(i, row)| {
                        let mut r = row.clone();
                        r.extend_from_slice(&y[i][1..]);
                        r
                    })
                    .collect(),
            )
        } else {
            None
        };
        out = Surface { deg_u: out.deg_u, deg_v: p, knots_u: out.knots_u.clone(), knots_v: kv, cvs, w };
    }
    Ok(out)
}

/// Distance of `p` from the surface along the line `u = const`, started at `vv`.
fn off_v(surface: &Surface, u: f64, vv: f64, p: P3) -> f64 {
    let mut x = vv;
    let mut best = dist(s::point(surface, u, vv), p);
    for _ in 0..8 {
        let d = s::derivs(surface, u, x, 1);
        let (q, dv) = (d[0][0], d[0][1]);
        let l = dot(dv, dv);
        best = js::min(best, dist(q, p));
        if l < 1e-20 {
            break;
        }
        let next = js::min(1.0, js::max(0.0, x - dot(sub(q, p), dv) / l));
        if (next - x).abs() < 1e-12 {
            break;
        }
        x = next;
    }
    js::min(best, dist(s::point(surface, u, x), p))
}

/// `K.frames(cl, ts)` as the JavaScript makes it: every parameter (the fine grid and `ts`) is a step of its own, looked up exactly.
fn frames_exact(rail: &Curve, ts: &[f64]) -> Vec<Frame> {
    let (a, b) = c::domain(rail);
    let n = 64usize.max(ts.len() * 8);
    let mut all: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
    all.extend_from_slice(ts);
    all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    all.dedup();
    let t0 = c::tangent(rail, all[0]);
    let kv = c::curvature_vector(rail, all[0]);
    let mut r = if len(kv) > 1e-9 { norm(kv) } else { crate::nurbs_vec::perp(t0) };
    let mut out: HashMap<u64, Frame> = HashMap::new();
    let mut x = c::point(rail, all[0]);
    let mut t = t0;
    out.insert(all[0].to_bits(), Frame { o: x, t, r, s: v::cross(t, r) });
    for &u in all.iter().skip(1) {
        let x1 = c::point(rail, u);
        let t1 = c::tangent(rail, u);
        let v1 = sub(x1, x);
        let c1 = dot(v1, v1);
        if c1 > 1e-300 {
            let rl = sub(r, mul(v1, 2.0 / c1 * dot(v1, r)));
            let tl = sub(t, mul(v1, 2.0 / c1 * dot(v1, t)));
            let v2 = sub(t1, tl);
            let c2 = dot(v2, v2);
            r = if c2 > 1e-300 { sub(rl, mul(v2, 2.0 / c2 * dot(v2, rl))) } else { rl };
        }
        r = norm(sub(r, mul(t1, dot(r, t1))));
        x = x1;
        t = t1;
        out.insert(u.to_bits(), Frame { o: x1, t: t1, r, s: v::cross(t1, r) });
    }
    ts.iter()
        .map(|u| out.get(&u.to_bits()).copied().unwrap_or(Frame { o: [f64::NAN; 3], t: [f64::NAN; 3], r: [f64::NAN; 3], s: [f64::NAN; 3] }))
        .collect()
}

/// The options of [`loft_center`] (`{ start, end, degree = 3, tol = 0.01, maxSections = 256 }`).
#[derive(Clone)]
pub struct LoftCenterOpts<'a> {
    pub start: Option<EndSpec<'a>>,
    pub end: Option<EndSpec<'a>>,
    pub degree: usize,
    pub tol: f64,
    pub max_sections: usize,
}
impl Default for LoftCenterOpts<'_> {
    fn default() -> Self {
        LoftCenterOpts { start: None, end: None, degree: 3, tol: 0.01, max_sections: 256 }
    }
}

/// `report` of [`loft_center`].
#[derive(Clone, Debug)]
pub struct CenterReport {
    pub deviation: f64,
    pub sections: usize,
    pub copies: usize,
    pub reversed: bool,
    pub params: Vec<f64>,
    pub tol: f64,
    pub start: EndReport,
    pub end: EndReport,
}

/// The result of [`loft_center`].
#[derive(Clone, Debug)]
pub struct LoftCenter {
    pub surface: Surface,
    pub report: CenterReport,
}

fn loft_fail(code: &'static str) -> Fail {
    if code == "nurbs.err.sections" { Fail::with(code, vec![("min", FailVar::Num(2.0))]) } else { Fail::new(code) }
}

struct Built {
    surface: Surface,
    deviation: f64,
    start: Option<EndReport>,
    end: Option<EndReport>,
}

/// `loftCenter(sections, centerline, { start, end, degree, tol, maxSections })`.
pub fn loft_center(input: &[Section], centerline: &Curve, o: &LoftCenterOpts) -> Result<LoftCenter, Fail> {
    if input.len() < 2 {
        return Err(Fail::with("nurbs.err.sections", vec![("min", FailVar::Num(2.0))]));
    }
    let count = input.len();
    let points: Vec<bool> = input.iter().map(|x| matches!(x, Section::Point { .. })).collect();
    if count > 2 && points[1..count - 1].iter().any(|x| *x) {
        return Err(e("nurbs.err.loft_point_middle"));
    }
    if points[0] && points[count - 1] {
        return Err(e("nurbs.err.loft_point_both"));
    }
    let not_free = |x: &Option<EndSpec>| x.as_ref().is_some_and(|x| x.kind != Some("free"));
    if (not_free(&o.start) && points[0]) || (not_free(&o.end) && points[count - 1]) {
        return Err(e("nurbs.err.loft_point_cond"));
    }
    let mut cl = c::reparam(centerline, 0.0, 1.0);
    for sec in input {
        if let Section::Curve(cv) = sec {
            if c::same_curve(cv, &cl, 1e-6, 32) && c::same_curve(&cl, cv, 1e-6, 32) {
                return Err(e("nurbs.err.center_is_section"));
            }
        }
    }
    let mut len_m = Measure::new(&cl);
    if !(len_m.length > 1e-9) || closed_curve(&cl, len_m.length) {
        return Err(e("nurbs.err.center_closed"));
    }
    let shapes: Vec<Option<Shape>> = input
        .iter()
        .map(|x| match x {
            Section::Curve(cv) => Some(shape(cv)),
            Section::Point { .. } => None,
        })
        .collect();
    let size = maxf(shapes.iter().map(|x| x.as_ref().map_or(0.0, |s2| s2.r)));
    let mut breaks = joints(&cl, size)?;

    // stations, as lengths along the curve; all running the same way
    let mut at: Vec<f64> = Vec::with_capacity(count);
    for (k, sec) in input.iter().enumerate() {
        match sec {
            Section::Curve(_) => {
                let sh = shapes[k].as_ref().ok_or_else(|| e("nurbs.err.center_miss"))?;
                at.push(len_m.at(&cl, station(&cl, sh, k + 1)?));
            }
            Section::Point { point, .. } => {
                if !point.iter().all(|x| x.is_finite()) {
                    return Err(e("nurbs.err.loft_point_xyz"));
                }
                let (es, ee) = c::ends_of(&cl);
                let (a, b) = (dist(*point, es), dist(*point, ee));
                if js::min(a, b) > AT_END {
                    return Err(Fail::with("nurbs.err.center_point", vec![("d", FailVar::Num(fixed(js::min(a, b), 3)))]));
                }
                at.push(if a <= b { 0.0 } else { len_m.length });
            }
        }
    }
    let down = at.iter().enumerate().all(|(k, s2)| k == 0 || *s2 < at[k - 1] - 1e-6 * len_m.length);
    let up = at.iter().enumerate().all(|(k, s2)| k == 0 || *s2 > at[k - 1] + 1e-6 * len_m.length);
    if !up && !down {
        return Err(e("nurbs.err.center_order"));
    }
    if down {
        at = at.iter().map(|s2| len_m.length - s2).collect();
        cl = c::reverse(&cl);
        breaks = breaks.iter().map(|u| 1.0 - u).collect();
        len_m = Measure::new(&cl);
    }
    let cl = cl;
    let s0 = at[0];
    let span = at[count - 1] - s0;
    let mut vs: Vec<f64> = at.iter().map(|s2| (s2 - s0) / span).collect();
    vs[0] = 0.0;
    vs[count - 1] = 1.0;
    let u_along = |a: f64| len_m.param(&cl, s0 + a);
    let u_of = |vv: f64| u_along(vv * span);

    // frames: one walk for everything a pass needs, so that copies and their derivatives agree
    let grid: Vec<f64> = (0..=256).map(|i| i as f64 / 256.0).collect();
    let frames_at = |us: &[f64]| -> Vec<Frame> {
        let mut ts = grid.clone();
        ts.extend_from_slice(us);
        frames_exact(&cl, &ts).split_off(grid.len())
    };

    // the outlines in the frame at their stations, running the same way, blended there as a plain loft blends them
    let home = {
        let us: Vec<f64> = vs.iter().map(|x| u_of(*x)).collect();
        frames_at(&us)
    };
    let mut local: Vec<Option<Curve>> = vec![None; count];
    for k in 0..count {
        let Section::Curve(cv) = &input[k] else { continue };
        let mut lc = to_local(&c::reparam(cv, 0.0, 1.0), &home[k]);
        if let Some(prev) = local.iter().flatten().last() {
            lc = align(&lc, prev)?;
        }
        local[k] = Some(lc);
    }
    let local_list: Vec<Curve> = local.iter().flatten().cloned().collect();
    let made = k_::compatible(&local_list).map_err(loft_fail)?;
    let mut j = 0;
    let mut outlines: Vec<Section> = Vec::with_capacity(count);
    for (k, sec) in input.iter().enumerate() {
        let along = at[k] - s0;
        match sec {
            Section::Curve(_) => {
                let m2 = &made[j];
                j += 1;
                outlines.push(Section::Curve(Curve {
                    deg: m2.deg,
                    knots: m2.knots.clone(),
                    w: m2.w.clone(),
                    cvs: m2.cvs.iter().map(|p| [p[0], p[1], p[2] + along]).collect(),
                }));
            }
            Section::Point { point, tip, fullness } => {
                let d = sub(*point, home[k].o);
                outlines.push(Section::Point {
                    point: [dot(d, home[k].r), dot(d, home[k].s), dot(d, home[k].t) + along],
                    tip: tip.clone(),
                    fullness: *fullness,
                });
            }
        }
    }
    let deg = o.degree.clamp(1, 15);
    let flow = le::loft_ends(&outlines, &LoftEndsOpts { degree: deg, params: Some(&vs), ..LoftEndsOpts::default() })?;
    let v_dir = s::edge_params(&flow.surface, "v0").map_err(e)?.dir;
    let rounded = matches!(flow.start, EndReport::Round { .. }) || matches!(flow.end, EndReport::Round { .. });
    let iso = |vv: f64| s::iso_curve(&flow.surface, v_dir, vv);
    // How far along the curve the outline at v stands: evenly, but following the outline where a rounded tip slows down.
    let along_at = |vv: f64| -> f64 {
        if !rounded || vs.contains(&vv) {
            return vv * span;
        }
        let cv = iso(vv);
        js::min(span, js::max(0.0, cv.cvs.iter().fold(0.0, |t, p| t + p[2]) / cv.cvs.len() as f64))
    };
    // The copies at the parameters in `list`, placed on the curve.
    let place = |list: &[f64]| -> (Vec<Frame>, Vec<Curve>) {
        let arcs: Vec<f64> = list.iter().map(|x| along_at(*x)).collect();
        let us: Vec<f64> = arcs.iter().map(|a| u_along(*a)).collect();
        let fs = frames_at(&us);
        let curves = list
            .iter()
            .enumerate()
            .map(|(i, vv)| {
                let cv = iso(*vv);
                to_world(
                    &Curve {
                        deg: cv.deg,
                        knots: cv.knots.clone(),
                        w: cv.w.clone(),
                        cvs: cv.cvs.iter().map(|p| [p[0], p[1], p[2] - arcs[i]]).collect(),
                    },
                    &fs[i],
                )
            })
            .collect();
        (fs, curves)
    };
    let v_of_arc = |a: f64| -> f64 {
        if !rounded {
            return a / span;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let m2 = (lo + hi) / 2.0;
            if along_at(m2) < a {
                lo = m2;
            } else {
                hi = m2;
            }
        }
        (lo + hi) / 2.0
    };
    let mut break_v: Vec<f64> =
        breaks.iter().map(|u| len_m.at(&cl, *u) - s0).filter(|a| *a > 1e-6 * span && *a < span * (1.0 - 1e-6)).map(v_of_arc).collect();
    break_v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // the curve must not bend tighter than the outline reaches towards the inside of the bend
    {
        let mut list: Vec<f64> = (0..=96).map(|i| i as f64 / 96.0).collect();
        list.extend_from_slice(&vs);
        let (pf, pc) = place(&list);
        for (i, vv) in list.iter().enumerate() {
            let kv = c::curvature_vector(&cl, u_along(along_at(*vv)));
            let k = len(kv);
            if !(k > 1e-9) {
                continue;
            }
            let n = mul(kv, 1.0 / k);
            let org = pf[i].o;
            for p in samples(&pc[i], 48) {
                if dot(sub(p, org), n) * k >= 1.0 - 1e-9 {
                    let mut vars = xyz(org);
                    vars.push(("r", FailVar::Num(fixed(1.0 / k, 3))));
                    return Err(Fail::with("nurbs.err.center_tight", vars));
                }
            }
        }
    }

    // end conditions. Square to a section that already is square to the curve is what the copies do by themselves.
    let given: [&Option<EndSpec>; 2] = [&o.start, &o.end];
    let mut spec: [Option<EndSpec>; 2] = [None, None];
    let mut told: [Option<EndReport>; 2] = [None, None];
    let mut zone = [0.0f64; 2];
    for side in 0..2 {
        let Some(x) = given[side] else { continue };
        let kind = x.kind.unwrap_or("");
        let k = if side == 1 { count - 1 } else { 0 };
        if kind.is_empty() || kind == "free" {
            continue;
        }
        let strength = x.strength.unwrap_or(1.0);
        if kind == "normal" && strength == 1.0 {
            if let Some(plane) = shapes[k].as_ref().and_then(|s2| s2.plane) {
                let t = c::tangent(&cl, u_of(vs[k]));
                if dot(t, plane).abs() > (0.5 / DEG).cos() {
                    let dir = if dot(plane, t) < 0.0 { mul(plane, -1.0) } else { plane };
                    told[side] = Some(EndReport::Cond {
                        kind: "normal".into(),
                        strength,
                        info: le::EndInfo { dir: Some(dir), axis: None },
                        meet: None,
                    });
                    continue;
                }
            }
        }
        if strength != 0.0 {
            let mut sp = x.clone();
            if kind == "curvature" || kind == "G3" {
                sp.kind = Some("tangent");
            }
            spec[side] = Some(sp);
            zone[side] = BLEND * (if side == 1 { 1.0 - vs[count - 2] } else { vs[1] });
        }
    }
    let in_zone = |vv: f64, wide: f64| (spec[0].is_some() && vv < wide * zone[0]) || (spec[1].is_some() && vv > 1.0 - wide * zone[1]);

    // where the copies stand: the sections, the joints, never more than TURN degrees of turn apart, four steps between sections
    let piece_ends: Vec<f64> = if deg >= 3 { break_v.clone() } else { Vec::new() };
    let mut fixed_v: Vec<f64> = vs.clone();
    fixed_v.extend_from_slice(&break_v);
    fixed_v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    fixed_v.dedup();
    let fixed_v: Vec<f64> = fixed_v.iter().enumerate().filter(|(i, vv)| *i == 0 || **vv - fixed_v[i - 1] > 1e-9).map(|(_, x)| *x).collect();
    let mut stops: Vec<f64> = vec![0.0];
    for i in 0..fixed_v.len().saturating_sub(1) {
        let (a, b) = (fixed_v[i], fixed_v[i + 1]);
        let mut turn = 0.0;
        let mut prev = c::tangent(&cl, u_of(a));
        for k in 1..=64 {
            let t = c::tangent(&cl, u_of(a + (b - a) * k as f64 / 64.0));
            turn += angle(prev, t) * DEG;
            prev = t;
        }
        let nn =
            js::max(js::max(1.0, (turn / TURN - 1e-6).ceil()), (4.0 * (b - a) / js::min(1.0, 1.0 / (count as f64 - 1.0))).ceil()) as usize;
        for k in 1..=nn {
            stops.push(if k == nn { b } else { a + (b - a) * k as f64 / nn as f64 });
        }
    }
    let keep = |vv: f64| vs.contains(&vv) || piece_ends.contains(&vv) || !in_zone(vv, 1.0);
    stops.retain(|x| keep(*x));

    let build = |list: &[f64]| -> Result<Built, Fail> {
        let mut cuts = vec![0.0];
        cuts.extend_from_slice(&piece_ends);
        cuts.push(1.0);
        let mut want: Vec<f64> = list.to_vec();
        let mut ends: Vec<(f64, f64, f64, usize)> = Vec::new();
        for i in 0..cuts.len() - 1 {
            let (a, b) = (cuts[i], cuts[i + 1]);
            let h = js::min(FD, (b - a) / 10.0);
            ends.push((a, b, h, want.len()));
            want.extend_from_slice(&[a + h, a + 2.0 * h, b - h, b - 2.0 * h]);
        }
        let copies = place(&want).1;
        let mut measured: [Option<EndReport>; 2] = [None, None];
        let mut pieces: Vec<Surface> = Vec::new();
        let n_ends = ends.len();
        for (i, &(a, b, h, n)) in ends.iter().enumerate() {
            let mine: Vec<usize> = (0..list.len()).filter(|&k| list[k] >= a - 1e-12 && list[k] <= b + 1e-12).collect();
            let hh = |k: usize| c::hcvs(&copies[k]);
            let first = hh(mine[0]);
            let last = hh(mine[mine.len() - 1]);
            let span1 = b - a;
            let rows = |c0: &[[f64; 4]], c1: &[[f64; 4]], c2: &[[f64; 4]], sign: f64| -> Vec<[f64; 4]> {
                c0.iter()
                    .enumerate()
                    .map(|(k, q)| {
                        let mut r = [0.0; 4];
                        for d in 0..4 {
                            r[d] = sign * span1 * (-3.0 * q[d] + 4.0 * c1[k][d] - c2[k][d]) / (2.0 * h);
                        }
                        r
                    })
                    .collect()
            };
            let mut params: Vec<f64> = mine.iter().map(|&k| (list[k] - a) / span1).collect();
            let pl = params.len();
            params[0] = 0.0;
            params[pl - 1] = 1.0;
            let secs: Vec<Curve> = mine.iter().map(|&k| copies[k].clone()).collect();
            let sa = if i == 0 { spec[0].as_ref() } else { None };
            let sb = if i == n_ends - 1 { spec[1].as_ref() } else { None };
            let d0 = if deg >= 3 && sa.is_none() { Some(rows(&first, &hh(n), &hh(n + 1), 1.0)) } else { None };
            let d1 = if deg >= 3 && sb.is_none() { Some(rows(&last, &hh(n + 2), &hh(n + 3), -1.0)) } else { None };
            let surface;
            if sa.is_some() || sb.is_some() {
                let sections: Vec<Section> = secs.into_iter().map(Section::Curve).collect();
                let r = le::loft_ends(
                    &sections,
                    &LoftEndsOpts {
                        degree: deg,
                        params: Some(&params),
                        start: sa.cloned(),
                        end: sb.cloned(),
                        d0: d0.as_deref(),
                        d1: d1.as_deref(),
                        ..LoftEndsOpts::default()
                    },
                )?;
                if sa.is_some() {
                    measured[0] = Some(r.start.clone());
                }
                if sb.is_some() {
                    measured[1] = Some(r.end.clone());
                }
                surface = r.surface;
            } else {
                let r = k_::loft_opts(
                    &secs,
                    &LoftOpts {
                        degree: deg,
                        params: Some(&params),
                        d0: d0.as_deref().map_or(LoftRows::None, LoftRows::Rows),
                        d1: d1.as_deref().map_or(LoftRows::None, LoftRows::Rows),
                        ..LoftOpts::default()
                    },
                )
                .map_err(loft_fail)?;
                surface = r.surface;
            }
            pieces.push(s::reparam(&surface, (0.0, 1.0), (a, b)));
        }
        let mut surface = join_v(pieces)?;
        for side in 0..2 {
            let Some(x) = given[side] else { continue };
            let Some(_) = &spec[side] else { continue };
            let edge_name = if side == 1 { "v1" } else { "v0" };
            let edge = x.edge.unwrap_or("");
            if x.kind == Some("curvature") {
                let target = x.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                surface =
                    m::match_surface(&surface, edge_name, target, edge, &MatchOpts { continuity: "G2".into(), ..MatchOpts::default() })?
                        .surface;
            }
            // MW.1713: the rows that change stay between this end and the nearest section
            if x.kind == Some("G3") {
                let target = x.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                let keep_at = if side == 1 { 1.0 - vs[count - 2] } else { vs[1] };
                surface = m::match_surface(
                    &surface,
                    edge_name,
                    target,
                    edge,
                    &MatchOpts { continuity: "G3".into(), keep: Some(keep_at), ..MatchOpts::default() },
                )?
                .surface;
            }
        }
        let mut deviation = 0.0;
        let mut mids: Vec<f64> = Vec::new();
        for i in 0..list.len().saturating_sub(1) {
            let vv = (list[i] + list[i + 1]) / 2.0;
            if !in_zone(list[i], 2.0) && !in_zone(list[i + 1], 2.0) {
                mids.push(vv);
            }
        }
        let halfway = place(&mids).1;
        for (i, vv) in mids.iter().enumerate() {
            let sec = &halfway[i];
            let (a, b) = c::domain(sec);
            let (ua, ub) = s::domain_u(&surface);
            for k in 0..=16 {
                deviation = js::max(
                    deviation,
                    off_v(&surface, ua + (ub - ua) * k as f64 / 16.0, *vv, c::point(sec, a + (b - a) * k as f64 / 16.0)),
                );
            }
        }
        let [ms, me] = measured;
        Ok(Built { surface, deviation, start: ms, end: me })
    };

    let mut out: Built;
    loop {
        out = build(&stops)?;
        if out.deviation <= o.tol || stops.len() >= o.max_sections {
            break;
        }
        let mut more: Vec<f64> = Vec::new();
        for i in 0..stops.len() - 1 {
            more.push(stops[i]);
            let vv = (stops[i] + stops[i + 1]) / 2.0;
            if keep(vv) && more.len() + (stops.len() - i - 1) < o.max_sections {
                more.push(vv);
            }
        }
        more.push(1.0);
        if more.len() == stops.len() {
            break;
        }
        stops = more;
    }

    let surface = crate::nurbs_cage::clean(out.surface.clone())?;
    let mut reports = [EndReport::Free, EndReport::Free];
    for side in 0..2 {
        let name = if side == 1 { "end" } else { "start" };
        let x = given[side];
        let k = if side == 1 { count - 1 } else { 0 };
        let flow_rep = if side == 1 { &flow.end } else { &flow.start };
        if points[k] && matches!(flow_rep, EndReport::Round { .. }) {
            if let EndReport::Round { fullness, .. } = flow_rep {
                let mut axis = c::tangent(&cl, u_of(vs[k]));
                if side == 0 {
                    axis = mul(axis, -1.0);
                }
                reports[side] = EndReport::Round { fullness: *fullness, axis: Some(axis) };
            }
        } else if let Some(t) = &told[side] {
            reports[side] = t.clone();
        } else if spec[side].is_some() {
            let measured = if side == 1 { &out.end } else { &out.start };
            if let (Some(EndReport::Cond { strength, info, .. }), Some(x)) = (measured, x) {
                reports[side] = EndReport::Cond { kind: x.kind.unwrap_or("").to_string(), strength: *strength, info: *info, meet: None };
            }
        }
        let _ = name;
        if let (Some(x), true) = (x, told[side].is_some() || spec[side].is_some()) {
            if matches!(x.kind, Some("tangent") | Some("curvature") | Some("G3")) {
                let t = x.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                let mm = g::surface_edge(&surface, if side == 1 { "v1" } else { "v0" }, t, x.edge.unwrap_or(""), 33, &g::TOL).map_err(e)?;
                if let EndReport::Cond { meet, .. } = &mut reports[side] {
                    *meet = Some(le::EndMeet {
                        gap: mm.gap,
                        angle: mm.angle,
                        dk: mm.dk.max,
                        rel: mm.rel,
                        measured: if x.kind == Some("G3") { mm.level } else { mm.cls },
                        dk3: mm.dk3.max,
                        rel3: mm.rel3,
                        level: mm.level,
                    });
                }
            }
        }
    }
    let copies = stops.iter().filter(|x| !vs.contains(x)).count();
    let [start, end] = reports;
    Ok(LoftCenter {
        surface,
        report: CenterReport { deviation: out.deviation, sections: count, copies, reversed: down, params: vs, tol: o.tol, start, end },
    })
}
