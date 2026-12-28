//! sheet-flatcut.js — 0.16 MW.1523: a cut drawn on the flat pattern and wrapped back onto the sheet (DOM-free).
//!
//! Ported here: the wall of a roll piece in space ([`wall_point`]), the mesh fineness ([`fineness`]), the pieces a cut can
//! be drawn on ([`flat_pieces`]), a drawn sketch's loops, circles, lines and corners ([`drawn`]), the divided loop
//! ([`divided`]), the region of loops ([`region`]), the coverage of an angle by triangles ([`coverage`]) and the two
//! flat-pattern helpers [`snap_to_cuts`] and [`cut_circle`].
//!
//! Not ported: `wrapped` (warps a solid through a map: needs `refineToLength` of the manifold, not in cc-manifold),
//! `convertRound` and `installSheetFlatcut` (they stand on the sheet-mesh kernel helper set that is not complete here).

use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::sheet_roll::{RollG, space};
use crate::sketch;
use crate::spline::P2;
use crate::vec::V3;
use cc_manifold::{CrossSection, FillRule};
use serde_json::Value;

const TAU: f64 = 2.0 * core::f64::consts::PI;

fn wrap(x: f64) -> f64 {
    ((x % TAU) + TAU) % TAU
}

/// A section curve at the fraction `f` (a line runs on past its ends): `curveAt(s, f)` on the JSON of a cut's curve.
pub fn curve_at(s: &Value, f: f64) -> P2 {
    let pt = |k: &str| {
        let a = jv::arr(s.get(k));
        [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
    };
    if jv::s(s, "type") == "line" {
        let (a, b) = (pt("a"), pt("b"));
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    } else {
        let (c, r, a0, sw) = (pt("c"), jv::n(s, "r"), jv::n(s, "a0"), jv::n(s, "sw"));
        [c[0] + r * js::cos(a0 + sw * f), c[1] + r * js::sin(a0 + sw * f)]
    }
}

/// `wallPoint(pc, th, phi, y, h)`: the point of a roll's wall: angle `phi`, developed length `y`, depth `h` from the drawn
/// face toward the other. `pc` is the roll piece (`g`, `cuts`).
pub fn wall_point(pc: &Value, th: f64, phi: f64, y: f64, h: f64) -> V3 {
    let cuts = jv::arr(pc.get("cuts"));
    let c = cuts.iter().find(|q| y <= jv::n(q, "s0") + jv::n(q, "len")).or(cuts.last()).cloned().unwrap_or(Value::Null);
    let len = jv::n(&c, "len");
    let f = if len > 0.0 { (y - jv::n(&c, "s0")) / len } else { 0.0 };
    let a = curve_at(c.get("a").unwrap_or(&Value::Null), f);
    let b = curve_at(c.get("b").unwrap_or(&Value::Null), f);
    let k = h / th;
    space(&RollG::from_json(pc.get("g").unwrap_or(&Value::Null)), phi, a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k)
}

/// `fineness(radius)`: the mesh step of a wrapped solid.
pub fn fineness(radius: f64) -> f64 {
    js::max(0.4, js::min(4.0, js::sqrt(8.0 * 0.004 * radius)))
}

/// `flatPieces(state)`: the pieces a cut can be drawn on: rolls first, then flat panels.
pub fn flat_pieces(state: &Value) -> Vec<Value> {
    let ps = jv::arr(state.get("pieces"));
    ps.iter().filter(|p| jv::s(p, "k") == "roll").chain(ps.iter().filter(|p| jv::s(p, "k") == "panel")).cloned().collect()
}

/// What `drawn(sketch)` finds: the loops of a sketch with their circles, lines and corners.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub loops: Vec<Vec<P2>>,
    /// `(centre, radius)`
    pub circles: Vec<(P2, f64)>,
    pub lines: Vec<(P2, P2)>,
    pub corners: Vec<P2>,
}

/// `drawn(sketch, fail)`: loops (polygons) of a sketch with their lines and circles. The error is the message `fail` is
/// given.
pub fn drawn(sk: &Value) -> Result<Drawn, String> {
    let pr = match sketch::profile(sk, 720.0) {
        Ok(p) => p,
        Err(e) => return Err(e.error),
    };
    if pr.loops.is_empty() {
        return Err(t("sheet.flatcut.err.empty", &[]));
    }
    let mut out = Drawn { loops: pr.loops, ..Default::default() };
    for e in jv::arr(sk.get("entities")) {
        if jv::truthy(e.get("construction")) {
            continue;
        }
        match jv::s(e, "type") {
            "circle" => out.circles.push((sketch::pxy(sk, jv::s(e, "c")), jv::n(e, "r"))),
            "arc" => {
                let c = sketch::pxy(sk, jv::s(e, "c"));
                let s = sketch::pxy(sk, jv::s(e, "s"));
                out.circles.push((c, js::hypot2(s[0] - c[0], s[1] - c[1])));
                out.corners.push(s);
                out.corners.push(sketch::pxy(sk, jv::s(e, "e")));
            }
            "line" => {
                let a = sketch::pxy(sk, jv::s(e, "p1"));
                let b = sketch::pxy(sk, jv::s(e, "p2"));
                out.lines.push((a, b));
                out.corners.push(a);
                out.corners.push(b);
            }
            _ => {}
        }
    }
    Ok(out)
}

/// `divided(loop, max)`: straight steps no longer than `max`.
pub fn divided(lp: &[P2], max: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for (i, p) in lp.iter().enumerate() {
        let q = lp[(i + 1) % lp.len()];
        let n = js::max(1.0, (js::hypot2(q[0] - p[0], q[1] - p[1]) / max).ceil());
        for j in 0..js::usize_of(js::i64_of(n)) {
            let jf = js::f(j);
            out.push([p[0] + (q[0] - p[0]) * jf / n, p[1] + (q[1] - p[1]) * jf / n]);
        }
    }
    out
}

fn area_of(l: &[P2]) -> f64 {
    l.iter().enumerate().fold(0.0, |s, (i, p)| s + p[0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * p[1]) / 2.0
}

/// `region(ctx, loops)`: the loops as one region: overlapping loops join, a loop wholly inside another leaves an island.
pub fn region(loops: &[Vec<P2>]) -> Option<CrossSection> {
    let inside = |a: &[P2], b: &Vec<P2>| a.iter().all(|p| sketch::inside_loops(std::slice::from_ref(b), *p));
    let depth: Vec<usize> = loops
        .iter()
        .enumerate()
        .map(|(i, a)| loops.iter().enumerate().filter(|(j, b)| *j != i && area_of(b).abs() > area_of(a).abs() && inside(a, b)).count())
        .collect();
    let top = depth.iter().copied().max().unwrap_or(0);
    let mut out: Option<CrossSection> = None;
    for level in 0..=top {
        for (i, l) in loops.iter().enumerate() {
            if depth[i] != level {
                continue;
            }
            let poly: Vec<P2> = if area_of(l) < 0.0 { l.iter().rev().copied().collect() } else { l.clone() };
            let cs = CrossSection::new(&[poly], FillRule::Positive);
            out = Some(match out {
                None => cs,
                Some(o) if level % 2 == 1 => o.subtract(&cs),
                Some(o) => o.add(&cs),
            });
        }
    }
    out
}

/// The mesh step in angle and the covered arcs of a set of triangles about an axis (`coverage`): `angle_of(p)` in radians.
/// Returns `(step, gaps)`.
pub fn coverage(tris: &[Vec<V3>], angle_of: &dyn Fn(V3) -> f64) -> (f64, Vec<[f64; 2]>) {
    let mut spans: Vec<[f64; 2]> = Vec::new();
    let mut step = 0.0;
    for ps in tris {
        let a0 = angle_of(ps[0]);
        let rel: Vec<f64> = ps
            .iter()
            .map(|p| {
                let mut d = wrap(angle_of(*p) - a0);
                if d > core::f64::consts::PI {
                    d -= TAU;
                }
                d
            })
            .collect();
        let (mn, mx) = (js::min_of(rel.iter().copied()), js::max_of(rel.iter().copied()));
        let lo = a0 + mn;
        let w = mx - mn;
        step = js::max(step, w);
        let from = wrap(lo);
        if from + w > TAU {
            spans.push([from, TAU]);
            spans.push([0.0, from + w - TAU]);
        } else {
            spans.push([from, from + w]);
        }
    }
    spans.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(core::cmp::Ordering::Equal));
    let mut gaps: Vec<[f64; 2]> = Vec::new();
    let mut end = 0.0;
    for [a, b] in spans {
        if a - end > 2e-4 {
            gaps.push([end, a]);
        }
        end = js::max(end, b);
    }
    if TAU - end > 2e-4 {
        gaps.push([end, TAU]);
    }
    if gaps.len() > 1 && gaps[0][0] == 0.0 && gaps[gaps.len() - 1][1] == TAU {
        if let Some(last) = gaps.pop() {
            gaps[0] = [last[0] - TAU, gaps[0][1]];
        }
    }
    (step, gaps)
}

/// What a piece's drawn cuts hold for the flat pattern (`flatCuts[i]` of sheet-unfold.js).
#[derive(Clone, Debug, Default)]
pub struct FlatCut {
    pub corners: Vec<P2>,
    pub circles: Vec<(P2, f64)>,
    pub lines: Vec<(P2, P2)>,
}

/// `snapToCuts(flatCuts, p, tol)`: for the flat pattern: a point of face A within `tol` of a drawn cut put exactly on it.
pub fn snap_to_cuts(flat_cuts: &[FlatCut], p: P2, tol: f64) -> P2 {
    for c in flat_cuts {
        for q in &c.corners {
            if js::hypot2(p[0] - q[0], p[1] - q[1]) <= tol {
                return *q;
            }
        }
    }
    for c in flat_cuts {
        for (kc, kr) in &c.circles {
            let (dx, dy) = (p[0] - kc[0], p[1] - kc[1]);
            let l = js::hypot2(dx, dy);
            if l > 0.0 && (l - kr).abs() <= tol {
                return [kc[0] + dx * kr / l, kc[1] + dy * kr / l];
            }
        }
        for (a, b) in &c.lines {
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let l2 = ex * ex + ey * ey;
            let s = ((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / l2;
            if s > 0.0 && s < 1.0 && ((p[0] - a[0]) * ey - (p[1] - a[1]) * ex).abs() / js::sqrt(l2) <= tol {
                return [a[0] + ex * s, a[1] + ey * s];
            }
        }
    }
    p
}

/// `cutCircle(flatCuts, a, b)`: the drawn circle both ends of an edge lie on, or none: `(centre, radius)`.
pub fn cut_circle(flat_cuts: &[FlatCut], a: P2, b: P2) -> Option<(P2, f64)> {
    for c in flat_cuts {
        for (kc, kr) in &c.circles {
            let on = |p: P2| (js::hypot2(p[0] - kc[0], p[1] - kc[1]) - kr).abs() <= 1e-6 * js::max(1.0, *kr);
            let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
            if l > 0.0 && l < *kr && on(a) && on(b) {
                return Some((*kc, *kr));
            }
        }
    }
    None
}
