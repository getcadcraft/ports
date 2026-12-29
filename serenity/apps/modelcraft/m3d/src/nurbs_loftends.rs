//! nurbs/loftends.js — cc-nurbs (0.14 MW.408): how a loft leaves its first and last section. The end derivatives of the skinning
//! interpolation are chosen from the condition (`free`, `normal`, `direction`, `tangent`, `curvature`, `G3`, `field`); the
//! neighbour's frame comes from `nurbs_match::target_frame`. MW.1633: a loft that ends in a point (`Section::Point`, sharp or rounded
//! tip). Ported from `modelcraft-v0.17.0/app/nurbs/loftends.js`: [`loft_ends`] with its helpers `plain`, `plane_of`, `end_rows`,
//! `round_rows` and `point_sections`.

use std::cell::RefCell;

use crate::js;
use crate::nurbs_basis as ba;
use crate::nurbs_construct::{self as k_, LoftCtx, LoftOpts, LoftRows};
use crate::nurbs_continuity::{self as g, EDGES};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_match::{self as m, MatchOpts};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

const KINDS: [&str; 7] = ["free", "normal", "direction", "tangent", "curvature", "G3", "field"];
const MEETS: [&str; 3] = ["tangent", "curvature", "G3"];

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
fn dehom(q: &[f64; 4]) -> P3 {
    [q[0] / q[3], q[1] / q[3], q[2] / q[3]]
}

/// One end condition of a loft (`start` / `end` of `loftEnds`'s options).
#[derive(Clone, Default)]
pub struct EndSpec<'a> {
    /// 'free' | 'normal' | 'direction' | 'tangent' | 'curvature' | 'G3' | 'field' (`None`: 'free')
    pub kind: Option<&'a str>,
    /// `None` (undefined or null): 1
    pub strength: Option<f64>,
    pub dir: Option<[f64; 3]>,
    pub surface: Option<&'a Surface>,
    pub edge: Option<&'a str>,
    /// `field`: the direction at every point of the section, given the point and the section's tangent
    pub at: Option<&'a dyn Fn(P3, P3) -> P3>,
    pub speed: f64,
    /// `field`: the second derivative there, given the point, the tangent and the first derivative
    pub bend: Option<&'a dyn Fn(P3, P3, P3) -> P3>,
}

struct Plain<'a> {
    kind: &'a str,
    strength: f64,
    dir: Option<[f64; 3]>,
    surface: Option<&'a Surface>,
    edge: Option<&'a str>,
    at: Option<&'a dyn Fn(P3, P3) -> P3>,
    speed: f64,
    bend: Option<&'a dyn Fn(P3, P3, P3) -> P3>,
}

fn plain<'a>(spec: Option<&EndSpec<'a>>) -> Result<Option<Plain<'a>>, Fail> {
    let Some(spec) = spec else { return Ok(None) };
    let kind = spec.kind.filter(|k| !k.is_empty()).unwrap_or("free");
    if !KINDS.contains(&kind) {
        return Err(e("nurbs.err.loft_end_kind"));
    }
    let strength = spec.strength.unwrap_or(1.0);
    if !strength.is_finite() || strength < 0.0 {
        return Err(e("nurbs.err.loft_end_strength"));
    }
    if kind == "free" || strength == 0.0 {
        return Ok(None);
    }
    if kind == "direction" && !spec.dir.is_some_and(|d| d.iter().all(|x| x.is_finite()) && len(d) > 1e-12) {
        return Err(e("nurbs.err.loft_end_dir"));
    }
    if MEETS.contains(&kind) && !(spec.surface.is_some() && spec.edge.is_some_and(|x| EDGES.contains(&x))) {
        return Err(e("nurbs.err.loft_end_need"));
    }
    if kind == "field" && !(spec.at.is_some() && spec.speed > 0.0) {
        return Err(e("nurbs.err.loft_end_need"));
    }
    if spec.bend.is_some() && kind != "field" {
        return Err(e("nurbs.err.loft_end_need"));
    }
    Ok(Some(Plain {
        kind,
        strength,
        dir: spec.dir,
        surface: spec.surface,
        edge: spec.edge,
        at: spec.at,
        speed: spec.speed,
        bend: spec.bend,
    }))
}

fn samples(cv: &Curve, n: usize) -> Vec<P3> {
    let (a, b) = c::domain(cv);
    (0..=n).map(|i| c::point(cv, a + (b - a) * i as f64 / n as f64)).collect()
}
fn centroid(pts: &[P3]) -> P3 {
    let sum = pts.iter().fold([0.0, 0.0, 0.0], |s, p| add(s, *p));
    mul(sum, 1.0 / pts.len() as f64)
}

struct PlaneOf {
    n: P3,
    c: P3,
    dev: f64,
    r: f64,
}

/// Unit normal of the best-fit plane of a closed or open run of points (area-weighted, Newell) and how far the points lie off it.
fn plane_of(pts: &[P3]) -> Result<PlaneOf, Fail> {
    let cc = centroid(pts);
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..pts.len() {
        n = add(n, v::cross(sub(pts[i], cc), sub(pts[(i + 1) % pts.len()], cc)));
    }
    let r = pts.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, dist(*p, cc)));
    if !(len(n) > 1e-12 * js::max(r * r, 1e-300)) || !(r > 0.0) {
        return Err(e("nurbs.err.loft_end_flat"));
    }
    n = norm(n);
    let dev = pts.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, dot(sub(*p, cc), n).abs()));
    Ok(PlaneOf { n, c: cc, dev, r })
}

/// What an end condition reports about its rows (`info`): the direction it ran along, or a rounded tip's axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EndInfo {
    pub dir: Option<P3>,
    pub axis: Option<P3>,
}

struct Rows {
    rows: Vec<[f64; 4]>,
    info: EndInfo,
    second: Option<Vec<[f64; 4]>>,
}

fn rows4(r: &[Vec<f64>]) -> Vec<[f64; 4]> {
    r.iter().map(|x| [x[0], x[1], x[2], x.get(3).copied().unwrap_or(0.0)]).collect()
}

fn end_rows(side: &str, spec: &Plain, ctx: &LoftCtx) -> Result<Rows, Fail> {
    let last = ctx.cs.len() - 1;
    let (k, o) = if side == "start" { (0, 1) } else { (last, last - 1) };
    let cv = &ctx.cs[k];
    let cvs = &ctx.h[k];
    let w: Vec<f64> = cvs.iter().map(|q| q[3]).collect();
    let ck = centroid(&cvs.iter().map(dehom).collect::<Vec<_>>());
    let co = centroid(&ctx.h[o].iter().map(dehom).collect::<Vec<_>>());
    let along = if side == "start" { sub(co, ck) } else { sub(ck, co) };
    let mag = spec.strength * dist(ck, co) / (ctx.t[k] - ctx.t[o]).abs();
    let sec = samples(cv, 64);
    let mut info = EndInfo::default();
    let mut second = None;
    let rows: Vec<[f64; 4]>;
    if spec.kind == "normal" {
        let p = plane_of(&sec)?;
        if p.dev > 1e-3 * p.r + 1e-9 {
            return Err(e("nurbs.err.loft_end_flat"));
        }
        let n = if dot(p.n, along) < 0.0 { mul(p.n, -1.0) } else { p.n };
        rows = w
            .iter()
            .map(|wi| {
                let r = mul(n, mag * wi);
                [r[0], r[1], r[2], 0.0]
            })
            .collect();
        info.dir = Some(n);
    } else if spec.kind == "direction" {
        let d = norm(spec.dir.unwrap_or([f64::NAN; 3]));
        rows = w
            .iter()
            .map(|wi| {
                let r = mul(d, mag * wi);
                [r[0], r[1], r[2], 0.0]
            })
            .collect();
        info.dir = Some(d);
    } else {
        let field = spec.kind == "field";
        let tc = if field {
            None
        } else {
            Some(s::edge_curve(spec.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?, spec.edge.unwrap_or("")).map_err(e)?)
        };
        if let Some(tc) = &tc {
            for p in samples(cv, 32) {
                if dist(c::closest_param(tc, p, None).1, p) > g::TOL.g0 {
                    return Err(e("nurbs.err.loft_end_edge"));
                }
            }
        }
        let n = cvs.len();
        let u = &cv.knots;
        let p = cv.deg;
        let gre = ba::greville(u, p, n);
        let a: Vec<Vec<f64>> = gre
            .iter()
            .map(|&gr| {
                let span = ba::find_span(n - 1, p, gr, u);
                let nb = ba::basis_funs(span, gr, p, u);
                let mut row = vec![0.0; n];
                for (j, val) in nb.iter().enumerate() {
                    if let Some(cell) = row.get_mut((span + j).wrapping_sub(p)) {
                        *cell = *val;
                    }
                }
                row
            })
            .collect();
        let sign = if side == "start" { 1.0 } else { -1.0 };
        let wg_of = |j: usize| a[j].iter().enumerate().fold(0.0, |s2, (i, val)| s2 + val * w[i]);
        let mut want: Vec<Vec<f64>> = Vec::with_capacity(gre.len());
        for (j, &gr) in gre.iter().enumerate() {
            let pt = c::point(cv, gr);
            let wg = wg_of(j);
            let r = if field {
                let at = spec.at.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                mul(at(pt, c::tangent(cv, gr)), spec.speed * wg)
            } else {
                let tcv = tc.as_ref().ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                let f = m::target_frame(spec.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?, spec.edge.unwrap_or(""), tcv, pt)?;
                mul(f.d, sign * mag * wg)
            };
            want.push(r.to_vec());
        }
        let solved = v::solve(&a, &want).ok_or_else(|| e("nurbs.err.fit_singular"))?;
        rows = rows4(&solved);
        if field {
            if let Some(bend) = spec.bend {
                let at = spec.at.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
                let want2: Vec<Vec<f64>> = gre
                    .iter()
                    .enumerate()
                    .map(|(j, &gr)| {
                        let pt = c::point(cv, gr);
                        let tan = c::tangent(cv, gr);
                        let wg = wg_of(j);
                        mul(bend(pt, tan, mul(at(pt, tan), spec.speed)), wg).to_vec()
                    })
                    .collect();
                let sec2 = v::solve(&a, &want2).ok_or_else(|| e("nurbs.err.fit_singular"))?;
                second = Some(rows4(&sec2));
            }
        }
    }
    Ok(Rows { rows, info, second })
}

/// MW.1633: the rows of a rounded tip at `side`: in the plane square to the axis, towards each control point of the neighbour section.
fn round_rows(side: &str, fullness: f64, middle: P3, ctx: &LoftCtx) -> (Vec<[f64; 4]>, EndInfo) {
    let last = ctx.h.len() - 1;
    let (k, o) = if side == "start" { (0, 1) } else { (last, last - 1) };
    let t = dehom(&[ctx.h[k][0][0], ctx.h[k][0][1], ctx.h[k][0][2], ctx.h[k][0][3]]);
    let pts: Vec<P3> = ctx.h[o].iter().map(dehom).collect();
    let axis = norm(sub(t, middle));
    let speed = 2.0 * fullness * (if side == "start" { 1.0 } else { -1.0 }) / (ctx.t[k] - ctx.t[o]).abs();
    let rows = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let d = sub(*p, t);
            let r = mul(sub(d, mul(axis, dot(d, axis))), speed * ctx.h[k][i][3]);
            [r[0], r[1], r[2], 0.0]
        })
        .collect();
    (rows, EndInfo { dir: None, axis: Some(axis) })
}

/// A section of a loft: a curve, or (first or last only) a point that the loft ends in.
#[derive(Clone, Debug)]
pub enum Section {
    Curve(Curve),
    /// `{ point, tip, fullness }`: tip 'sharp' (default) or 'rounded'; fullness 1 by default
    Point {
        point: [f64; 3],
        tip: String,
        fullness: f64,
    },
}

impl Section {
    /// A point section with the defaults (sharp tip, fullness 1).
    pub fn point(p: [f64; 3]) -> Section {
        Section::Point { point: p, tip: "sharp".into(), fullness: 1.0 }
    }
    fn is_point(&self) -> bool {
        matches!(self, Section::Point { .. })
    }
}

struct PointSections {
    sections: Vec<Curve>,
    start: Option<(f64, P3)>,
    end: Option<(f64, P3)>,
}

/// MW.1633: turn point sections at the ends into curve sections collapsed on the point.
fn point_sections(input: &[Section]) -> Result<PointSections, Fail> {
    let n = input.len();
    let at: Vec<bool> = input.iter().map(Section::is_point).collect();
    let curves = |i: usize| -> Option<Curve> {
        match &input[i] {
            Section::Curve(cv) => Some(cv.clone()),
            Section::Point { .. } => None,
        }
    };
    let mut out_secs: Vec<Option<Curve>> = (0..n).map(curves).collect();
    let mut tips = PointSections { sections: Vec::new(), start: None, end: None };
    if at.iter().any(|x| *x) {
        if n > 2 && at[1..n - 1].iter().any(|x| *x) {
            return Err(e("nurbs.err.loft_point_middle"));
        }
        if at[0] && at[n - 1] && n > 1 {
            return Err(e("nurbs.err.loft_point_both"));
        }
        if n < 2 {
            return Err(e("nurbs.err.loft_point_alone"));
        }
        for (side, k, o) in [("start", 0usize, 1usize), ("end", n - 1, n - 2)] {
            if !at[k] {
                continue;
            }
            let Section::Point { point, tip, fullness } = &input[k] else { continue };
            let Section::Curve(cv) = &input[o] else { return Err(e("nurbs.err.loft_point_both")) };
            if !point.iter().all(|x| x.is_finite()) {
                return Err(e("nurbs.err.loft_point_xyz"));
            }
            if tip != "sharp" && tip != "rounded" {
                return Err(e("nurbs.err.loft_point_tip"));
            }
            let f = *fullness;
            if !(f > 0.0 && f <= 100.0) {
                return Err(e("nurbs.err.loft_point_fullness"));
            }
            let mut pts = samples(cv, 64);
            if dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
                pts.pop();
            }
            let mid = centroid(&pts);
            let r = pts.iter().fold(f64::NEG_INFINITY, |m2, p| js::max(m2, dist(*p, mid)));
            let plane = plane_of(&pts).ok();
            if let Some(pl) = &plane {
                if pl.dev <= 1e-6 * pl.r + 1e-9 && dot(sub(*point, pl.c), pl.n).abs() <= 1e-6 * r + 1e-9 {
                    return Err(e("nurbs.err.loft_point_flat"));
                }
            } else {
                let a = pts[0];
                let d = norm(sub(pts[pts.len() - 1], a));
                let w = sub(*point, a);
                if len(sub(w, mul(d, dot(w, d)))) <= 1e-6 * r + 1e-9 {
                    return Err(e("nurbs.err.loft_point_flat"));
                }
            }
            out_secs[k] =
                Some(Curve { deg: cv.deg, knots: cv.knots.clone(), cvs: cv.cvs.iter().map(|_| *point).collect(), w: cv.w.clone() });
            if tip == "rounded" {
                if !(dist(*point, mid) > 1e-6 * r + 1e-9) {
                    return Err(e("nurbs.err.loft_point_flat"));
                }
                if side == "start" {
                    tips.start = Some((f, mid));
                } else {
                    tips.end = Some((f, mid));
                }
            }
        }
    }
    tips.sections = out_secs.into_iter().flatten().collect();
    Ok(tips)
}

/// The options of [`loft_ends`] (`{ start, end, degree = 3, params, kind = 'chord', d0, d1, inner }`).
#[derive(Clone)]
pub struct LoftEndsOpts<'a> {
    pub start: Option<EndSpec<'a>>,
    pub end: Option<EndSpec<'a>>,
    pub degree: usize,
    pub params: Option<&'a [f64]>,
    pub kind: &'a str,
    /// derivative rows the caller already knows (loftcenter.js), for an end given no condition
    pub d0: Option<&'a [[f64; 4]]>,
    pub d1: Option<&'a [[f64; 4]]>,
    pub inner: Option<&'a [(usize, [f64; 3])]>,
}
impl Default for LoftEndsOpts<'_> {
    fn default() -> Self {
        LoftEndsOpts { start: None, end: None, degree: 3, params: None, kind: "chord", d0: None, d1: None, inner: None }
    }
}

/// What an end met (the neighbour's edge, measured on the finished surface).
#[derive(Clone, Debug, PartialEq)]
pub struct EndMeet {
    pub gap: f64,
    pub angle: f64,
    pub dk: f64,
    pub rel: f64,
    pub measured: &'static str,
    pub dk3: f64,
    pub rel3: f64,
    pub level: &'static str,
}

/// `report.start` / `report.end`.
#[derive(Clone, Debug, PartialEq)]
pub enum EndReport {
    Free,
    Round { fullness: f64, axis: Option<P3> },
    Cond { kind: String, strength: f64, info: EndInfo, meet: Option<EndMeet> },
}

/// The result of [`loft_ends`]: `report = { exact, params, start, end }`.
#[derive(Clone, Debug)]
pub struct LoftEnds {
    pub surface: Surface,
    pub params: Vec<f64>,
    pub start: EndReport,
    pub end: EndReport,
}

fn rows_or_none(r: Option<&[[f64; 4]]>) -> LoftRows<'_> {
    r.map_or(LoftRows::None, LoftRows::Rows)
}

fn loft_fail(code: &'static str) -> Fail {
    if code == "nurbs.err.sections" { Fail::with(code, vec![("min", FailVar::Num(2.0))]) } else { Fail::new(code) }
}

/// `loftEnds(sections, { start, end, degree, params, kind, ... })`.
pub fn loft_ends(input: &[Section], o: &LoftEndsOpts) -> Result<LoftEnds, Fail> {
    let ps = point_sections(input)?;
    let sa = plain(o.start.as_ref())?;
    let sb = plain(o.end.as_ref())?;
    if (sa.is_some() && input.first().is_some_and(Section::is_point)) || (sb.is_some() && input.last().is_some_and(Section::is_point)) {
        return Err(e("nurbs.err.loft_point_cond"));
    }
    let info: RefCell<(Option<EndInfo>, Option<EndInfo>)> = RefCell::new((None, None));
    let curved: RefCell<(Option<Vec<[f64; 4]>>, Option<Vec<[f64; 4]>>)> = RefCell::new((None, None));
    let err: RefCell<Option<Fail>> = RefCell::new(None);
    let cond = |side: &'static str, spec: &Plain, ctx: &LoftCtx| -> Option<Vec<[f64; 4]>> {
        match end_rows(side, spec, ctx) {
            Ok(r) => {
                if side == "start" {
                    info.borrow_mut().0 = Some(r.info);
                    curved.borrow_mut().0 = r.second;
                } else {
                    info.borrow_mut().1 = Some(r.info);
                    curved.borrow_mut().1 = r.second;
                }
                Some(r.rows)
            }
            Err(f) => {
                err.borrow_mut().get_or_insert(f);
                None
            }
        }
    };
    let tip = |side: &'static str, t: (f64, P3), ctx: &LoftCtx| -> Option<Vec<[f64; 4]>> {
        let (rows, i) = round_rows(side, t.0, t.1, ctx);
        if side == "start" {
            info.borrow_mut().0 = Some(i);
        } else {
            info.borrow_mut().1 = Some(i);
        }
        Some(rows)
    };
    let f_d0c = |ctx: &LoftCtx| sa.as_ref().and_then(|sp| cond("start", sp, ctx));
    let f_d1c = |ctx: &LoftCtx| sb.as_ref().and_then(|sp| cond("end", sp, ctx));
    let f_d0t = |ctx: &LoftCtx| ps.start.and_then(|t| tip("start", t, ctx));
    let f_d1t = |ctx: &LoftCtx| ps.end.and_then(|t| tip("end", t, ctx));
    let f_dd0 = |_: &LoftCtx| curved.borrow().0.clone();
    let f_dd1 = |_: &LoftCtx| curved.borrow().1.clone();
    let mut lo =
        LoftOpts { degree: o.degree, params: o.params, kind: o.kind, inner: o.inner.filter(|i| !i.is_empty()), ..LoftOpts::default() };
    lo.d0 = rows_or_none(o.d0);
    lo.d1 = rows_or_none(o.d1);
    if sa.is_some() {
        lo.d0 = LoftRows::With(&f_d0c);
    }
    if sb.is_some() {
        lo.d1 = LoftRows::With(&f_d1c);
    }
    if sa.as_ref().is_some_and(|x| x.bend.is_some()) {
        lo.dd0 = LoftRows::With(&f_dd0);
    }
    if sb.as_ref().is_some_and(|x| x.bend.is_some()) {
        lo.dd1 = LoftRows::With(&f_dd1);
    }
    if ps.start.is_some() {
        lo.d0 = LoftRows::With(&f_d0t);
    }
    if ps.end.is_some() {
        lo.d1 = LoftRows::With(&f_d1t);
    }
    let r = k_::loft_opts(&ps.sections, &lo);
    if let Some(f) = err.borrow_mut().take() {
        return Err(f);
    }
    let r = r.map_err(loft_fail)?;
    let mut surface = r.surface;
    let infos = info.borrow().clone();
    let mut report = [EndReport::Free, EndReport::Free];
    for (idx, t) in [(0usize, ps.start), (1usize, ps.end)] {
        if let Some((fullness, _)) = t {
            let i = if idx == 0 { infos.0 } else { infos.1 };
            report[idx] = EndReport::Round { fullness, axis: i.and_then(|x| x.axis) };
        }
    }
    let specs = [("start", &sa), ("end", &sb)];
    for (idx, (side, spec)) in specs.iter().enumerate() {
        let Some(spec) = spec else { continue };
        let name = if *side == "start" { "v0" } else { "v1" };
        let target = spec.surface.ok_or_else(|| e("nurbs.err.loft_end_need"));
        let short = if spec.kind == "tangent" {
            let t = target?;
            g::surface_edge(&surface, name, t, spec.edge.unwrap_or(""), 33, &g::TOL).map_err(e)?.angle > g::TOL.g1
        } else {
            false
        };
        if spec.kind != "curvature" && spec.kind != "G3" && !short {
            continue;
        }
        let t = &r.params;
        let n = t.len();
        let total = t[n - 1] - t[0];
        let mut keep = Some((if *side == "start" { t[1] - t[0] } else { t[n - 1] - t[n - 2] }) / total);
        let other = if idx == 0 { &sb } else { &sa };
        if n == 2 && other.as_ref().is_some_and(|x| x.kind == "curvature" || x.kind == "G3") {
            keep = Some(0.5);
        }
        if spec.kind == "curvature" && n == 2 {
            keep = None;
        }
        let continuity = if spec.kind == "G3" {
            "G3"
        } else if short {
            "G1"
        } else {
            "G2"
        };
        let mo = MatchOpts { continuity: continuity.to_string(), keep, ..MatchOpts::default() };
        surface =
            m::match_surface(&surface, name, spec.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?, spec.edge.unwrap_or(""), &mo)?
                .surface;
    }
    for (idx, (side, spec)) in specs.iter().enumerate() {
        let Some(spec) = spec else { continue };
        let name = if *side == "start" { "v0" } else { "v1" };
        let inf = if idx == 0 { infos.0 } else { infos.1 }.unwrap_or_default();
        let mut meet = None;
        if MEETS.contains(&spec.kind) {
            let t = spec.surface.ok_or_else(|| e("nurbs.err.loft_end_need"))?;
            let mm = g::surface_edge(&surface, name, t, spec.edge.unwrap_or(""), 33, &g::TOL).map_err(e)?;
            meet = Some(EndMeet {
                gap: mm.gap,
                angle: mm.angle,
                dk: mm.dk.max,
                rel: mm.rel,
                measured: if spec.kind == "G3" { mm.level } else { mm.cls },
                dk3: mm.dk3.max,
                rel3: mm.rel3,
                level: mm.level,
            });
        }
        report[idx] = EndReport::Cond { kind: spec.kind.to_string(), strength: spec.strength, info: inf, meet };
    }
    let [start, end] = report;
    Ok(LoftEnds { surface, params: r.params, start, end })
}
