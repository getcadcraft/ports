//! sheet-projcut.js — 0.16 MW.1801: Projected cut (DOM-free). The closed loops of a sketch are projected along the
//! sketch's normal onto the walls of a sheet; what they cover on the face they meet first is cut through the thickness.
//!
//! Ported here: the flat-pattern helpers ([`fit_run`], [`snap_to_projected`], [`on_projected`]), the loop helpers
//! ([`area2`], [`ccw`], [`divided`], [`ccw_probe`], [`point_in`]) and the band geometry of bends and rolls
//! ([`Band`], [`bend_band`], [`roll_bands`], [`roll_band`], [`band_point`], [`silhouettes`], [`edge_on_at`], [`hit_band`],
//! [`roll_radius`]).
//!
//! Also here: [`patches_of`] (a wall's patches and the lines seen edge-on) and [`curved_shadow`] (the shadow of a bend along
//! a curved edge). Not ported: `installSheetProjcut`, which builds the cutting tool through `refineToLength` of the manifold.

use crate::js;
use crate::jv;
use crate::sheet_flatcut::wall_point;
use crate::sheet_mesh::{clip_keep, panel_point, sec_dirs};
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;

const TAU: f64 = 2.0 * core::f64::consts::PI;

/// `area2(l)`: the signed area of a loop.
pub fn area2(l: &[P2]) -> f64 {
    l.iter().enumerate().fold(0.0, |s, (i, p)| s + p[0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * p[1]) / 2.0
}

/// `ccw(l)`: the loop counter-clockwise.
pub fn ccw(l: &[P2]) -> Vec<P2> {
    if area2(l) < 0.0 { l.iter().rev().copied().collect() } else { l.to_vec() }
}

/// `divided(loop, max)`: a closed loop with straight steps no longer than `max`.
pub fn divided(lp: &[P2], max: f64) -> Vec<P2> {
    crate::sheet_flatcut::divided(lp, max)
}

/// A band of a cylinder or cone about an axis: the frame, the span along the axis and the radii at its ends.
#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub o: V3,
    pub a: V3,
    pub e1: V3,
    pub e2: V3,
    pub z0: f64,
    pub z1: f64,
    pub r0: f64,
    pub r1: f64,
}

impl Band {
    /// The JSON the JS builds (`{ O, A, e1, e2, z0, z1, r0, r1 }`).
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("O", jv::pt3(self.o)),
            ("A", jv::pt3(self.a)),
            ("e1", jv::pt3(self.e1)),
            ("e2", jv::pt3(self.e2)),
            ("z0", jv::num(self.z0)),
            ("z1", jv::num(self.z1)),
            ("r0", jv::num(self.r0)),
            ("r1", jv::num(self.r1)),
        ])
    }
}

fn p3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}

/// `bendBand(pc, th, h)`: the bend's cross-section frame as a surface of revolution about its axis, for the face at depth
/// `h` from face A. `pc` is the bend piece (`sec.{o,v,e,u}`, `aIsV`, `r3`, `s0`, `s1`).
pub fn bend_band(pc: &Value, th: f64, h: f64) -> Band {
    let s = pc.get("sec").unwrap_or(&Value::Null);
    let m = if jv::is_true(pc.get("aIsV")) { h } else { th - h };
    let rho = jv::n(pc, "r3") + m;
    Band {
        o: v::add(p3(s.get("o")), v::mul(p3(s.get("v")), jv::n(pc, "r3"))),
        a: p3(s.get("e")),
        e1: v::mul(p3(s.get("v")), -1.0),
        e2: p3(s.get("u")),
        z0: jv::n(pc, "s0"),
        z1: jv::n(pc, "s1"),
        r0: rho,
        r1: rho,
    }
}

/// `rollBands(pc)`: the bands of a roll: each cut of its section, arcs divided into cones within 0.002 mm → `(y0, y1)`.
pub fn roll_bands(pc: &Value) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for c in jv::arr(pc.get("cuts")) {
        let mut n = 1.0;
        for key in ["a", "b"] {
            let s = c.get(key).unwrap_or(&Value::Null);
            if jv::s(s, "type") != "line" {
                let r = jv::n(s, "r");
                n = js::max(n, (jv::n(s, "sw").abs() / (2.0 * js::acos(js::max(-1.0, 1.0 - 0.002 / r)))).ceil());
            }
        }
        let (s0, len) = (jv::n(c, "s0"), jv::n(c, "len"));
        for j in 0..js::usize_of(js::i64_of(n)) {
            let jf = js::f(j);
            out.push([s0 + len * jf / n, s0 + len * (jf + 1.0) / n]);
        }
    }
    out.into_iter().filter(|b| b[1] - b[0] > 1e-9).collect()
}

/// `rollBand(pc, th, h, b)`: one band of a roll at depth `h`.
pub fn roll_band(pc: &Value, th: f64, h: f64, b: [f64; 2]) -> Band {
    let g = crate::sheet_roll::RollG::from_json(pc.get("g").unwrap_or(&Value::Null));
    let at = |y: f64| {
        let d = v::sub(wall_point(pc, th, 0.0, y, h), g.o);
        [v::dot(d, g.er), v::dot(d, g.a)]
    };
    let e = js::min(1e-7, (b[1] - b[0]) * 1e-6);
    let [r0, z0] = at(b[0] + e);
    let [r1, z1] = at(b[1] - e);
    Band { o: g.o, a: g.a, e1: g.er, e2: g.et, z0, z1, r0, r1 }
}

/// `bandPoint(S, th, tau)`: the point of a band at the angle `th` and the fraction `tau` along it.
pub fn band_point(s: &Band, th: f64, tau: f64) -> V3 {
    v::add(
        v::add(s.o, v::mul(s.a, s.z0 + (s.z1 - s.z0) * tau)),
        v::mul(v::add(v::mul(s.e1, js::cos(th)), v::mul(s.e2, js::sin(th))), s.r0 + (s.r1 - s.r0) * tau),
    )
}

/// `silhouettes(S, d, a, b)`: the angles in (a, b) where the band is seen edge-on along `d`.
pub fn silhouettes(s: &Band, d: V3, a: f64, b: f64) -> Vec<f64> {
    let (dz, dr) = (s.z1 - s.z0, s.r1 - s.r0);
    let l = js::hypot2(dz, dr);
    let (c, sn) = (v::dot(s.e1, d), v::dot(s.e2, d));
    let r = js::hypot2(c, sn);
    if !(l > 0.0) || r < 1e-6 || dz.abs() / l < 1e-6 {
        return vec![];
    }
    let cc = dr * v::dot(s.a, d) / (dz * r);
    if cc.abs() > 1.0 + 1e-9 {
        return vec![];
    }
    let base = js::atan2(sn, c);
    let w = js::acos(js::max(-1.0, js::min(1.0, cc)));
    let mut out: Vec<f64> = Vec::new();
    for x in [base + w, base - w] {
        for k in -2_i32..=2 {
            let q = x + f64::from(k) * TAU;
            if q > a + 1e-7 && q < b - 1e-7 && !out.iter().any(|o| (o - q).abs() < 1e-7) {
                out.push(q);
            }
        }
    }
    out.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    out
}

/// `edgeOnAt(S, d, th)`: is the band edge-on at the angle `th`?
pub fn edge_on_at(s: &Band, d: V3, th: f64) -> bool {
    let (dz, dr) = (s.z1 - s.z0, s.r1 - s.r0);
    let l = js::hypot2(dz, dr);
    l > 0.0 && (dz * v::dot(v::add(v::mul(s.e1, js::cos(th)), v::mul(s.e2, js::sin(th))), d) - dr * v::dot(s.a, d)).abs() / l < 1e-4
}

/// Where `hitBand` found the line: the angle, the fraction along the band, the line's parameter and the miss.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub th: f64,
    pub tau: f64,
    pub lam: f64,
    pub off: f64,
}

/// `hitBand(S, q, d, a, b)`: the point of the band [a, b] that the line `q + lam * d` meets. A line just past the edge of
/// the shadow takes the nearest point.
pub fn hit_band(s: &Band, q: V3, d: V3, a: f64, b: f64) -> Option<Hit> {
    let dz = s.z1 - s.z0;
    let rel = v::sub(q, s.o);
    let qa = v::dot(rel, s.a);
    let da = v::dot(d, s.a);
    let qw = v::sub(rel, v::mul(s.a, qa));
    let dw = v::sub(d, v::mul(s.a, da));
    let mut roots: Vec<f64> = Vec::new();
    if dz.abs() < 1e-9 {
        if da.abs() > 1e-12 {
            roots.push((s.z0 - qa) / da);
        }
    } else {
        let m = (s.r1 - s.r0) / dz;
        let r = s.r0 + m * (qa - s.z0);
        let rd = m * da;
        let aa = v::dot(dw, dw) - rd * rd;
        let bb = 2.0 * (v::dot(qw, dw) - r * rd);
        let cc = v::dot(qw, qw) - r * r;
        if aa.abs() < 1e-14 {
            if bb.abs() > 1e-14 {
                roots.push(-cc / bb);
            }
        } else {
            let disc = bb * bb - 4.0 * aa * cc;
            let sq = js::sqrt(js::max(0.0, disc));
            roots.push((-bb - sq) / (2.0 * aa));
            roots.push((-bb + sq) / (2.0 * aa));
        }
    }
    let mut best: Option<Hit> = None;
    for lam in roots {
        let w = v::add(qw, v::mul(dw, lam));
        let z = qa + da * lam;
        let mut th = js::atan2(v::dot(w, s.e2), v::dot(w, s.e1));
        let mid = (a + b) / 2.0;
        while th - mid > core::f64::consts::PI {
            th -= TAU;
        }
        while mid - th > core::f64::consts::PI {
            th += TAU;
        }
        let tau = if dz.abs() < 1e-9 { (v::len(w) - s.r0) / (s.r1 - s.r0) } else { (z - s.z0) / dz };
        let off = js::max(0.0, js::max(a - th, th - b)) * js::max(s.r0, s.r1)
            + js::max(0.0, js::max(-tau, tau - 1.0)) * js::hypot2(dz, s.r1 - s.r0);
        if best.as_ref().is_none_or(|bb| off < bb.off - 1e-9) {
            best = Some(Hit { th: js::min(b, js::max(a, th)), tau: js::min(1.0, js::max(0.0, tau)), lam, off });
        }
    }
    best
}

/// `rollRadius(pc)`: the radius a roll's angle is measured with in its parameter plane.
pub fn roll_radius(pc: &Value) -> f64 {
    let mut xs: Vec<f64> = Vec::new();
    for c in jv::arr(pc.get("cuts")) {
        for key in ["a", "b"] {
            let s = c.get(key).unwrap_or(&Value::Null);
            if jv::s(s, "type") == "line" {
                xs.push(jv::as_num(jv::arr(s.get("a")).first()).unwrap_or(f64::NAN));
                xs.push(jv::as_num(jv::arr(s.get("b")).first()).unwrap_or(f64::NAN));
            } else {
                let cx = jv::as_num(jv::arr(s.get("c")).first()).unwrap_or(f64::NAN);
                xs.push(cx + jv::n(s, "r"));
                xs.push(cx - jv::n(s, "r"));
            }
        }
    }
    js::max_of(xs)
}

/// `ccwProbe(loop)`: a point a little inside the loop's centre of its points (where the map of the patch is regular).
pub fn ccw_probe(lp: &[P2]) -> P2 {
    let n = js::f(lp.len());
    let c = lp.iter().fold([0.0, 0.0], |s, q| [s[0] + q[0] / n, s[1] + q[1] / n]);
    let p = lp[lp.len() / 3];
    [p[0] + (c[0] - p[0]) * 0.01, p[1] + (c[1] - p[1]) * 0.01]
}

/// `pointIn(loop, p)`: even-odd containment.
pub fn point_in(lp: &[P2], p: P2) -> bool {
    let mut inside = false;
    let mut j = lp.len().wrapping_sub(1);
    for (i, a) in lp.iter().enumerate() {
        let b = lp[j];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// One arc or line of [`fit_run`]'s answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    Line { a: P2, b: P2 },
    Arc { c: P2, r: f64, sweep: f64, from: P2, to: P2 },
}

impl Fit {
    /// The JSON `fitRun` builds.
    pub fn to_json(&self) -> Value {
        match self {
            Fit::Line { a, b } => jv::obj(vec![("type", "line".into()), ("a", jv::pt2(*a)), ("b", jv::pt2(*b))]),
            Fit::Arc { c, r, sweep, from, to } => jv::obj(vec![
                ("type", "arc".into()),
                ("c", jv::pt2(*c)),
                ("r", jv::num(*r)),
                ("sweep", jv::num(*sweep)),
                ("from", jv::pt2(*from)),
                ("to", jv::pt2(*to)),
            ]),
        }
    }
}

struct Circ {
    c: P2,
    r: f64,
}

fn circle3(a: P2, b: P2, c: P2) -> Option<Circ> {
    let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    if d.abs() < 1e-12 {
        return None;
    }
    let x = (cy * (bx * bx + by * by) - by * (cx * cx + cy * cy)) / d;
    let y = (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by)) / d;
    Some(Circ { c: [a[0] + x, a[1] + y], r: js::hypot2(x, y) })
}

/// `fitRun(pts, tol)`: arcs and lines through a run of points, every point within `tol` of what is drawn.
pub fn fit_run(pts: &[P2], tol: f64) -> Vec<Fit> {
    let fits = |i: usize, j: usize| -> Option<(Circ, f64)> {
        let k = circle3(pts[i], pts[(i + j) >> 1], pts[j])?;
        if k.r > 1e5 || k.r.is_nan() {
            return None;
        }
        let mut sweep = 0.0;
        for n in i..=j {
            if (js::hypot2(pts[n][0] - k.c[0], pts[n][1] - k.c[1]) - k.r).abs() > tol {
                return None;
            }
            if n == j {
                break;
            }
            let a = [pts[n][0] - k.c[0], pts[n][1] - k.c[1]];
            let b = [pts[n + 1][0] - k.c[0], pts[n + 1][1] - k.c[1]];
            let step = js::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
            if step * sweep < 0.0 || k.r * (1.0 - js::cos(step / 2.0)) > tol {
                return None;
            }
            sweep += step;
        }
        if sweep.abs() < 1.9 * core::f64::consts::PI { Some((k, sweep)) } else { None }
    };
    let straight = |i: usize, j: usize| -> bool {
        let (a, b) = (pts[i], pts[j]);
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        for p in pts.iter().take(j).skip(i + 1) {
            if !(l > 0.0) || ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / l > js::min(tol, 1e-3) {
                return false;
            }
        }
        true
    };
    let longest = |i: usize, ok: &dyn Fn(usize, usize) -> bool| -> usize {
        let mut lo = i + 1;
        let mut step = 1usize;
        while lo + step < pts.len() && ok(i, lo + step) {
            lo += step;
            step *= 2;
        }
        while step >= 1 {
            if lo + step < pts.len() && ok(i, lo + step) {
                lo += step;
            }
            step >>= 1;
        }
        lo
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < pts.len() {
        let line = longest(i, &straight);
        let arc = if i + 2 < pts.len() && fits(i, i + 2).is_some() { longest(i, &|a, b| b - a >= 2 && fits(a, b).is_some()) } else { i };
        if arc > line && arc - i >= 4 {
            if let Some((k, sweep)) = fits(i, arc) {
                out.push(Fit::Arc { c: k.c, r: k.r, sweep, from: pts[i], to: pts[arc] });
            }
            i = arc;
        } else {
            out.push(Fit::Line { a: pts[i], b: pts[line] });
            i = line;
        }
    }
    out
}

/// `snapToProjected(c, piece, p, tol)`: for the flat pattern: a point of a piece's face A within `tol` of that piece's part
/// of a projected outline, put on it. `segs` is `c.by[piece].segs`, or none when the piece has none.
pub fn snap_to_projected(segs: Option<&[(P2, P2)]>, p: P2, tol: f64) -> P2 {
    let Some(segs) = segs else { return p };
    let mut best: Option<P2> = None;
    let mut bd = tol;
    for (a, b) in segs {
        if js::min(a[0], b[0]) - tol > p[0]
            || js::max(a[0], b[0]) + tol < p[0]
            || js::min(a[1], b[1]) - tol > p[1]
            || js::max(a[1], b[1]) + tol < p[1]
        {
            continue;
        }
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let l2 = ex * ex + ey * ey;
        let s = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / l2)) } else { 0.0 };
        let q = [a[0] + ex * s, a[1] + ey * s];
        let d = js::hypot2(p[0] - q[0], p[1] - q[1]);
        if d <= bd {
            bd = d;
            best = Some(q);
        }
    }
    best.unwrap_or(p)
}

/// A projected cut kept for the flat pattern: its outline loops and its tolerance (`proj` is true).
#[derive(Clone, Debug, Default)]
pub struct ProjCut {
    pub proj: bool,
    pub loops: Vec<Vec<P2>>,
    pub tol: f64,
}

/// `onProjected(flatCuts, a, b, tol)`: the projected outline an edge of the flat lies on → its fit tolerance, or none.
pub fn on_projected(flat_cuts: &[ProjCut], a: P2, b: P2, tol: f64) -> Option<f64> {
    let near = |c: &ProjCut, p: P2| {
        c.loops.iter().any(|l| {
            l.iter().enumerate().any(|(i, q)| {
                let r = l[(i + 1) % l.len()];
                let (ex, ey) = (r[0] - q[0], r[1] - q[1]);
                let l2 = ex * ex + ey * ey;
                let s = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - q[0]) * ex + (p[1] - q[1]) * ey) / l2)) } else { 0.0 };
                js::hypot2(p[0] - q[0] - ex * s, p[1] - q[1] - ey * s) <= tol
            })
        })
    };
    for c in flat_cuts {
        if c.proj && near(c, a) && near(c, b) && near(c, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]) {
            return Some(c.tol);
        }
    }
    None
}

/// `flipSign(map)`: +1 or -1: whether a map of the parameter plane keeps the sense of turning.
pub fn flip_sign(map: &dyn Fn(P2) -> P2) -> f64 {
    let o = map([0.0, 0.0]);
    let a = map([1e-3, 0.0]);
    let b = map([0.0, 1e-3]);
    if (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) < 0.0 { -1.0 } else { 1.0 }
}

/// `paramSense(p, loop)`: whether a patch's map from sketch coordinates to parameters mirrors: +1 keeps the loop's sense,
/// -1 reverses it. `back(q)` is the patch's `back(q).p`, or none when the point misses the patch.
pub fn param_sense(back: &dyn Fn(P2) -> Option<P2>, lp: &[P2]) -> f64 {
    let l = ccw_probe(lp);
    let (Some(a), Some(b), Some(c)) = (back(l), back([l[0] + 1e-3, l[1]]), back([l[0], l[1] + 1e-3])) else { return 1.0 };
    if (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) < 0.0 { -1.0 } else { 1.0 }
}

// ---------------------------------------------------------------- the pieces of the sheet as patches

const EDGE_ON: f64 = 1e-6;

/// The sketch's frame the cut is projected from: origin and the two axes.
#[derive(Clone, Copy, Debug)]
pub struct Frame3 {
    pub o: V3,
    pub x: V3,
    pub y: V3,
}

/// `nameOf(pc)`: `pc.bendName || pc.name || pc.id`.
pub fn name_of(pc: &Value) -> String {
    for k in ["bendName", "name", "id"] {
        if jv::truthy(pc.get(k)) {
            return js::str_of(pc.get(k));
        }
    }
    String::new()
}

/// Where a patch's map from the sketch plane lands: its parameters and the distance along the projection.
#[derive(Clone, Copy, Debug)]
pub struct Back {
    pub p: P2,
    pub lam: f64,
}

/// One patch of a wall: its shadow in sketch coordinates, the fill rule, and the map back onto the patch.
pub struct Patch<'a> {
    pub step: f64,
    pub shadow: Vec<Vec<P2>>,
    /// `'EvenOdd'` or `'NonZero'`.
    pub rule: &'static str,
    pub back: Box<dyn Fn(P2) -> Option<Back> + 'a>,
}

/// A line of a wall seen edge-on, in sketch coordinates.
#[derive(Clone, Copy, Debug)]
pub struct EdgeOn {
    pub a: P2,
    pub b: P2,
}

/// `patchesOf(st, pc, F, d, th)`: the patches of a panel, a straight bend or a roll, and the edges seen edge-on.
pub fn patches_of<'a>(pc: &'a Value, f: Frame3, d: V3, th: f64) -> (Vec<Patch<'a>>, Vec<EdgeOn>) {
    let mut patches: Vec<Patch<'a>> = Vec::new();
    let mut edges: Vec<EdgeOn> = Vec::new();
    let uv = move |p: V3| {
        let r = v::sub(p, f.o);
        [v::dot(r, f.x), v::dot(r, f.y)]
    };
    let origin = move |q: P2| v::add(f.o, v::add(v::mul(f.x, q[0]), v::mul(f.y, q[1])));
    // A line seen edge-on, kept only when some of it lies ahead of the sketch plane.
    let edge = |edges: &mut Vec<EdgeOn>, p: V3, q: V3| {
        if js::max(v::dot(v::sub(p, f.o), d), v::dot(v::sub(q, f.o), d)) > -1e-6 {
            edges.push(EdgeOn { a: uv(p), b: uv(q) });
        }
    };
    let kind = jv::s(pc, "k");
    if kind == "panel" {
        let mut loops: Vec<Vec<P2>> = jv::arr(pc.get("region"))
            .iter()
            .map(|l| {
                jv::arr(Some(l))
                    .iter()
                    .map(|q| {
                        let a = jv::arr(Some(q));
                        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
                    })
                    .collect()
            })
            .collect();
        for c in jv::arr(pc.get("clips")) {
            loops = clip_keep(&loops, c);
        }
        if loops.is_empty() {
            return (patches, edges);
        }
        let nb = p3(pc.get("nB"));
        let nd = v::dot(nb, d);
        if nd.abs() < EDGE_ON {
            for h in [0.0, th] {
                for l in &loops {
                    for (i, p) in l.iter().enumerate() {
                        let q = l[(i + 1) % l.len()];
                        edge(&mut edges, panel_point(pc, p[0], p[1], h), panel_point(pc, q[0], q[1], h));
                    }
                }
            }
            return (patches, edges);
        }
        let h = if nd > 0.0 { 0.0 } else { th };
        let shadow: Vec<Vec<P2>> = loops.iter().map(|l| l.iter().map(|[a, b]| uv(panel_point(pc, *a, *b, h))).collect()).collect();
        let (po, px, py) = (p3(pc.get("o")), p3(pc.get("x")), p3(pc.get("y")));
        patches.push(Patch {
            step: 1e9,
            shadow,
            rule: "EvenOdd",
            back: Box::new(move |q| {
                let o = origin(q);
                let lam = (h - v::dot(v::sub(o, po), nb)) / nd;
                let r = v::sub(v::add(o, v::mul(d, lam)), po);
                Some(Back { p: [v::dot(r, px), v::dot(r, py)], lam })
            }),
        });
        return (patches, edges);
    }
    // the bands: a straight bend is one, a roll one for each of its cut pieces
    struct B<'b> {
        a: f64,
        b: f64,
        at: Box<dyn Fn(f64) -> Band + 'b>,
        param: Box<dyn Fn(f64, f64) -> P2 + 'b>,
    }
    let mut bands: Vec<B<'a>> = Vec::new();
    if kind == "bend" {
        let (theta, s0, s1, ba) = (jv::n(pc, "theta"), jv::n(pc, "s0"), jv::n(pc, "s1"), jv::n(pc, "ba"));
        bands.push(B {
            a: 0.0,
            b: theta,
            at: Box::new(move |h| bend_band(pc, th, h)),
            param: Box::new(move |psi, tau| [s0 + (s1 - s0) * tau, ba * psi / theta]),
        });
    } else {
        let phi = jv::n(pc, "phi");
        let rr = roll_radius(pc);
        for bnd in roll_bands(pc) {
            bands.push(B {
                a: 0.0,
                b: phi,
                at: Box::new(move |h| roll_band(pc, th, h, bnd)),
                param: Box::new(move |ph, tau| [ph * rr, bnd[0] + (bnd[1] - bnd[0]) * tau]),
            });
        }
    }
    let bands: Vec<std::rc::Rc<B<'a>>> = bands.into_iter().map(std::rc::Rc::new).collect();
    for band in &bands {
        let s0b = (band.at)(0.0);
        let mut cuts = vec![band.a];
        cuts.extend(silhouettes(&s0b, d, band.a, band.b));
        cuts.push(band.b);
        for i in 0..cuts.len() - 1 {
            let (a, b) = (cuts[i], cuts[i + 1]);
            let mid = (a + b) / 2.0;
            // the face the projection meets first: A when the way into the metal from A goes along the projection
            let into = v::sub(band_point(&(band.at)(th), mid, 0.5), band_point(&s0b, mid, 0.5));
            let nd = v::dot(into, d) / th;
            if nd.abs() < EDGE_ON {
                for x in [a, mid, b] {
                    edge(&mut edges, band_point(&s0b, x, 0.0), band_point(&s0b, x, 1.0));
                }
                continue;
            }
            let sb = (band.at)(if nd > 0.0 { 0.0 } else { th });
            let n = js::max(24.0, ((b - a) / TAU * 720.0).ceil());
            let nn = js::usize_of(js::i64_of(n));
            // closer steps toward the ends, where a band may turn edge-on
            let angles: Vec<f64> = (0..=nn).map(|k| a + (b - a) * (1.0 - js::cos(core::f64::consts::PI * js::f(k) / n)) / 2.0).collect();
            let mut lp: Vec<P2> = angles.iter().map(|x| uv(band_point(&sb, *x, 0.0))).collect();
            lp.extend(angles.iter().rev().map(|x| uv(band_point(&sb, *x, 1.0))));
            if area2(&lp).abs() < 1e-9 {
                continue;
            }
            let band2 = std::rc::Rc::clone(band);
            patches.push(Patch {
                step: 0.15,
                shadow: vec![lp],
                rule: "NonZero",
                back: Box::new(move |q| {
                    let h = hit_band(&sb, origin(q), d, a, b)?;
                    Some(Back { p: (band2.param)(h.th, h.tau), lam: h.lam })
                }),
            });
        }
        for x in &cuts {
            for h in [0.0, th] {
                let sb = (band.at)(h);
                if edge_on_at(&sb, d, *x) {
                    edge(&mut edges, band_point(&sb, *x, 0.0), band_point(&sb, *x, 1.0));
                }
            }
        }
    }
    (patches, edges)
}

/// `curvedShadow(pc, F, th)`: walls a Projected cut does not take: bends along a curved edge → their shadow loops (quads).
pub fn curved_shadow(pc: &Value, f: Frame3, th: f64) -> Vec<Vec<P2>> {
    let uv = |p: V3| {
        let r = v::sub(p, f.o);
        [v::dot(r, f.x), v::dot(r, f.y)]
    };
    let sec = pc.get("sec").unwrap_or(&Value::Null);
    let (r3, theta, s0, s1, length) = (jv::n(pc, "r3"), jv::n(pc, "theta"), jv::n(pc, "s0"), jv::n(pc, "s1"), jv::n(pc, "length"));
    let (so, sv, sa0, sr) = (p3(sec.get("o")), p3(sec.get("v")), p3(sec.get("a0")), jv::n(sec, "R"));
    let at = |s: f64, psi: f64, m: f64, run: f64| -> V3 {
        let rho = r3 + m;
        let u = rho * js::sin(psi) + js::cos(psi) * run;
        let vv = r3 - rho * js::cos(psi) + js::sin(psi) * run;
        let (uu, ww) = sec_dirs(sec, s);
        let radial = v::add(v::mul(sa0, js::cos(s)), v::mul(v::cross(sv, sa0), js::sin(s)));
        let centre = v::add(so, v::mul(radial, sr));
        v::add(centre, v::add(v::mul(uu, u), v::mul(ww, vv)))
    };
    let mut out: Vec<Vec<P2>> = Vec::new();
    let (ns, np) = (48usize, 6usize);
    let cleg = jv::s(pc, "k") == "cleg";
    for m in [0.0, th] {
        for i in 0..ns {
            for j in 0..np {
                let s = |k: usize| s0 + (s1 - s0) * js::f(k) / js::f(ns);
                let q = |k: usize, l: usize| {
                    if cleg {
                        uv(at(s(k), theta, m, length * js::f(l) / js::f(np)))
                    } else {
                        uv(at(s(k), theta * js::f(l) / js::f(np), m, 0.0))
                    }
                };
                let lp = vec![q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1)];
                if area2(&lp).abs() > 1e-9 {
                    out.push(ccw(&lp));
                }
            }
        }
    }
    out
}
