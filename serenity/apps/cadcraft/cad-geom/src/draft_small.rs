//! draft-small.js (CadCraft 0.17.0): the engines behind the small drafting commands (DIVIDE, MEASURE, BOUNDARY, BLEND, CHSPACE,
//! BLOCKREPLACE, PASTEBLOCK's block name, MINSERT). No questions are asked here (draft-small-cmd.js does that).
//!
//! `pasteAsBlock` stands on the clipboard (`clipboard.js` `pasteClip`, in cc-engine's `clip`): it is `cc_engine::draft_small`.
//! Not ported: the per-entity helper `normA` is inlined ([`norm_a`]).

use cc_cad::Block;
use cc_cad::doc::{Doc, MODEL, SpaceId};
use cc_cad::entity::{Entity, Geo, Obj, pt};
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Value, json};

use crate::geom::{Blocks, M, Prim, TAU, dist, ellipse_points, m_inverse, prim_length, prim_point, prims, viewport_matrix};
use crate::hatch::boundary_at;
use crate::jsmath::JsMath;
use crate::spline::cv_spline;
use crate::tx::tx_entity;

/// The objects DIVIDE and MEASURE walk along.
pub const WALKABLE: [&str; 6] = ["line", "arc", "circle", "poly", "spline", "ellipse"];
pub const MAX_MARKS: f64 = 32767.0;
/// MINSERT's most references.
pub const MINSERT_MAX: f64 = 10000.0;

/// A point on a walked curve and the direction of travel there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub x: f64,
    pub y: f64,
    pub ang: f64,
}

struct Seg {
    p: Prim,
    s0: f64,
    l: f64,
}

/// `walker(e)`: an object walked by distance along it (lines, arcs, circles and polylines are exact; splines and ellipses go by
/// short chords).
pub struct Walker {
    pub len: f64,
    pub closed: bool,
    pub exact: bool,
    segs: Vec<Seg>,
}

/// `walker(e)`, or None for an object that cannot be walked (or has no length).
pub fn walker(e: &Entity) -> Option<Walker> {
    if !WALKABLE.contains(&e.typ()) {
        return None;
    }
    let ps: Vec<Prim> = if let Geo::Ellipse(_) = e.geo {
        let pts = ellipse_points(e, 2880.0);
        pts.windows(2).filter_map(|w| Some(Prim::l(w.first()?.x, w.first()?.y, w.get(1)?.x, w.get(1)?.y))).collect()
    } else {
        prims(e, None)
    };
    let mut segs = Vec::new();
    let mut len = 0.0;
    for p in ps {
        let l = prim_length(&p);
        if l > 1e-12 {
            segs.push(Seg { p, s0: len, l });
            len += l;
        }
    }
    if segs.is_empty() || !(len > 0.0) || !len.is_finite() {
        return None;
    }
    let first = segs.first()?;
    let last = segs.last()?;
    let closed = match &e.geo {
        Geo::Circle(_) => true,
        Geo::Poly(pl) => pl.is_closed(),
        Geo::Ellipse(el) => el.t1 - el.t0 >= TAU - 1e-9,
        _ => false,
    } || (e.typ() == "spline"
        && (js::truthy(e.extra.get("closed")) || dist(prim_point(&first.p, 0.0), prim_point(&last.p, 1.0)) < len * 1e-9));
    let exact = e.typ() != "spline" && e.typ() != "ellipse";
    Some(Walker { len, closed, exact, segs })
}

impl Walker {
    /// The point at distance `s` along the curve (clamped to its ends) and the direction of travel.
    pub fn at(&self, s: f64) -> Mark {
        let s = js::max(0.0, js::min(self.len, s));
        let (mut lo, mut hi) = (0usize, self.segs.len().saturating_sub(1));
        while lo < hi {
            let mid = (lo + hi + 1) >> 1;
            if self.segs.get(mid).is_some_and(|g| g.s0 <= s) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let Some(g) = self.segs.get(lo) else { return Mark { x: f64::NAN, y: f64::NAN, ang: f64::NAN } };
        let p = &g.p;
        let u = js::max(0.0, js::min(1.0, (s - g.s0) / g.l));
        let rev = p.rev == Some(true);
        let tt = if rev { 1.0 - u } else { u };
        let q = prim_point(p, tt);
        let ang = if p.is_l() {
            (p.y2 - p.y1).jatan2(p.x2 - p.x1)
        } else {
            p.a0 + (p.a1 - p.a0) * tt + if rev { -core::f64::consts::FRAC_PI_2 } else { core::f64::consts::FRAC_PI_2 }
        };
        Mark { x: q.x, y: q.y, ang }
    }
    /// The length of the end piece (an exact curve: its end segment; else a hundredth of the whole).
    pub fn end_len(&self, at_end: bool) -> f64 {
        if self.exact {
            let g = if at_end { self.segs.last() } else { self.segs.first() };
            g.map_or(f64::NAN, |g| g.l)
        } else {
            self.len / 100.0
        }
    }
}

fn mk_p(m: Mark) -> P2 {
    P2::new(m.x, m.y)
}

/// `dividePoints(e, n)`: n equal parts (n − 1 marks on an open object, n on a closed one). Error words: 'type' | 'count'.
pub fn divide_points(e: &Entity, n: f64) -> Result<Vec<Mark>, &'static str> {
    let w = walker(e).ok_or("type")?;
    if !(n.fract() == 0.0 && n.is_finite()) || n < 2.0 || n > MAX_MARKS {
        return Err("count");
    }
    let mut out = Vec::new();
    let mut i = if w.closed { 0.0 } else { 1.0 };
    while i < n {
        out.push(w.at(w.len * i / n));
        i += 1.0;
    }
    Ok(out)
}

/// `measurePoints(e, d, pick)`: a mark every d, from the end nearest `pick` (a closed object: from its start). Error words:
/// 'type' | 'distance' | 'long' | 'many'.
pub fn measure_points(e: &Entity, d: f64, pick: Option<P2>) -> Result<Vec<Mark>, &'static str> {
    let w = walker(e).ok_or("type")?;
    if !(d > 0.0) || !d.is_finite() {
        return Err("distance");
    }
    if d > w.len * (1.0 + 1e-12) {
        return Err("long");
    }
    if w.len / d > MAX_MARKS {
        return Err("many");
    }
    let from_end = !w.closed && pick.is_some_and(|p| dist(p, mk_p(w.at(w.len))) < dist(p, mk_p(w.at(0.0))));
    let mut out = Vec::new();
    let eps = w.len * 1e-9;
    let mut i = 1.0;
    while i * d < w.len - eps || (w.closed && i * d <= w.len + eps) {
        let s = i * d;
        let q = if from_end { w.at(w.len - s) } else { w.at(s) };
        out.push(if from_end { Mark { x: q.x, y: q.y, ang: q.ang + core::f64::consts::PI } } else { q });
        i += 1.0;
    }
    Ok(out)
}

fn norm_a(a: f64) -> f64 {
    let mut a = a % TAU;
    if a < 0.0 {
        a += TAU;
    }
    if (a - TAU).abs() < 1e-12 { 0.0 } else { a }
}

/// attrs.js `defaultAttrs(blk)`: each variable definition's default (`def || ''`).
pub fn default_attrs(blk: Option<&Block>) -> Obj {
    let mut out = Obj::new();
    for d in blk.and_then(|b| b.attdefs.as_ref()).map_or(&[][..], Vec::as_slice) {
        if js::truthy(d.get("constant")) {
            continue;
        }
        let tag = d.get("tag").map_or_else(|| "undefined".to_string(), js::to_js_string);
        let def = d.get("def").filter(|v| js::truthy(Some(v))).cloned().unwrap_or_else(|| Value::String(String::new()));
        out.insert(tag, def);
    }
    out
}

/// `markEntities(pts, { block, blk, align })`: points, or references to a block (attributes at their defaults; turned to the curve
/// when `align`).
pub fn mark_entities(pts: &[Mark], block: Option<&str>, blk: Option<&Block>, align: bool) -> Vec<Entity> {
    let Some(block) = block.filter(|b| !b.is_empty()) else {
        return pts
            .iter()
            .map(|p| Entity::from_value(&json!({"type": "point", "x": cc_cad::entity::num(p.x), "y": cc_cad::entity::num(p.y)})))
            .collect();
    };
    let attrs = blk.filter(|b| b.attdefs.as_ref().is_some_and(|a| !a.is_empty())).map(|b| default_attrs(Some(b)));
    pts.iter()
        .map(|p| {
            let mut o = Obj::new();
            o.insert("type".into(), "insert".into());
            o.insert("block".into(), block.into());
            o.insert("x".into(), cc_cad::entity::num(p.x));
            o.insert("y".into(), cc_cad::entity::num(p.y));
            o.insert("sx".into(), 1.into());
            o.insert("sy".into(), 1.into());
            o.insert("rot".into(), cc_cad::entity::num(if align { norm_a(p.ang) } else { 0.0 }));
            if let Some(a) = &attrs {
                o.insert("attrs".into(), Value::Object(a.clone()));
            }
            Entity::from_value(&Value::Object(o))
        })
        .collect()
}

/// A circle `{cx, cy, r}` the objects' arcs lie on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circ {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

/// `circlesOf(entities, blocks)`: the circles the objects' arcs lie on (for putting arcs back into a traced boundary).
pub fn circles_of(entities: &[&Entity], blocks: Option<&Blocks>) -> Vec<Circ> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for e in entities {
        if matches!(e.typ(), "text" | "point" | "hatch" | "dim" | "mleader" | "viewport") {
            continue;
        }
        for p in prims(e, blocks) {
            if p.is_l() || p.boxed {
                continue;
            }
            let k = format!("{},{},{}", js::to_exponential(p.cx, 11), js::to_exponential(p.cy, 11), js::to_exponential(p.r, 11));
            if seen.insert(k) {
                out.push(Circ { cx: p.cx, cy: p.cy, r: p.r });
            }
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Edge {
    ci: usize,
    da: f64,
}

#[derive(Clone, Copy)]
struct Vx {
    x: f64,
    y: f64,
    b: f64,
}

fn d_ang(c: &Circ, p: P2, q: P2) -> f64 {
    let mut da = (q.y - c.cy).jatan2(q.x - c.cx) - (p.y - c.cy).jatan2(p.x - c.cx);
    while da > core::f64::consts::PI {
        da -= TAU;
    }
    while da < -core::f64::consts::PI {
        da += TAU;
    }
    da
}

fn nearest(cands: &[P2], v: P2) -> Option<P2> {
    let mut best: Option<P2> = None;
    for q in cands {
        best = match best {
            Some(b) if !(js::hypot(q.x - v.x, q.y - v.y) < js::hypot(b.x - v.x, b.y - v.y)) => Some(b),
            _ => Some(*q),
        };
    }
    best
}
fn line_circle(a: P2, b: P2, c: &Circ) -> Vec<P2> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = js::hypot(dx, dy);
    if l < 1e-12 {
        return Vec::new();
    }
    let (ux, uy) = (dx / l, dy / l);
    let t0 = (c.cx - a.x) * ux + (c.cy - a.y) * uy;
    let (px, py) = (a.x + ux * t0, a.y + uy * t0);
    let h2 = c.r * c.r - ((px - c.cx).powi(2) + (py - c.cy).powi(2));
    if h2 < 0.0 {
        return vec![P2::new(px, py)];
    }
    let h = h2.sqrt();
    vec![P2::new(px + ux * h, py + uy * h), P2::new(px - ux * h, py - uy * h)]
}
fn circle_circle(c1: &Circ, c2: &Circ) -> Vec<P2> {
    let d = js::hypot(c2.cx - c1.cx, c2.cy - c1.cy);
    if d < 1e-12 || d > c1.r + c2.r || d < (c1.r - c2.r).abs() {
        return Vec::new();
    }
    let a = (c1.r * c1.r - c2.r * c2.r + d * d) / (2.0 * d);
    let h = js::max(0.0, c1.r * c1.r - a * a).sqrt();
    let (ux, uy) = ((c2.cx - c1.cx) / d, (c2.cy - c1.cy) / d);
    let (mx, my) = (c1.cx + ux * a, c1.cy + uy * a);
    vec![P2::new(mx - uy * h, my + ux * h), P2::new(mx + uy * h, my - ux * h)]
}

/// `loopToPoly(flat, circles, tol)`: a flat loop `[x, y, …]` as a closed polyline (JSON); runs of short pieces on one of `circles`
/// become arc segments (bulges). None for fewer than two points.
pub fn loop_to_poly(flat: &[f64], circles: &[Circ], tol: f64) -> Option<Value> {
    let mut pts: Vec<P2> = flat.chunks_exact(2).filter_map(|c| Some(P2::new(*c.first()?, *c.get(1)?))).collect();
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let p_at = |v: &[P2], i: usize| v.get(i).copied().unwrap_or(P2::new(f64::NAN, f64::NAN));
    let step = TAU / 128.0 * 1.02;
    let sag = 1.0 - (TAU / 256.0).jcos();
    let classify = |p: P2, q: P2| -> Option<Edge> {
        for (ci, c) in circles.iter().enumerate() {
            let t = tol + c.r * 1e-9;
            let lo = c.r * (1.0 - sag * 1.05) - t;
            let hi = c.r + t;
            let dp = js::hypot(p.x - c.cx, p.y - c.cy);
            let dq = js::hypot(q.x - c.cx, q.y - c.cy);
            if dp < lo || dp > hi || dq < lo || dq > hi {
                continue;
            }
            let da = d_ang(c, p, q);
            if da.abs() > step || da.abs() < 1e-12 {
                continue;
            }
            return Some(Edge { ci, da });
        }
        None
    };
    let mut edge: Vec<Option<Edge>> = (0..n).map(|i| classify(p_at(&pts, i), p_at(&pts, (i + 1) % n))).collect();
    let circ = |i: usize| circles.get(i).copied().unwrap_or(Circ { cx: f64::NAN, cy: f64::NAN, r: f64::NAN });
    let fixed: Vec<P2> = (0..n)
        .map(|i| {
            let v = p_at(&pts, i);
            let a = edge.get((i + n - 1) % n).copied().flatten();
            let b = edge.get(i).copied().flatten();
            if a.is_none() && b.is_none() {
                return v;
            }
            let same_run = matches!((a, b), (Some(x), Some(y)) if x.ci == y.ci);
            let c = circ(b.or(a).map_or(0, |e| e.ci));
            if same_run || (js::hypot(v.x - c.cx, v.y - c.cy) - c.r).abs() <= tol * 1e-3 {
                return v;
            }
            let q = if let (Some(x), Some(y)) = (a, b) {
                nearest(&circle_circle(&circ(x.ci), &circ(y.ci)), v)
            } else if a.is_some() {
                nearest(&line_circle(v, p_at(&pts, (i + 1) % n), &c), v)
            } else {
                nearest(&line_circle(p_at(&pts, (i + n - 1) % n), v, &c), v)
            };
            match q {
                Some(q) if js::hypot(q.x - v.x, q.y - v.y) <= c.r * 0.05 + tol => q,
                _ => v,
            }
        })
        .collect();
    pts = fixed;
    for i in 0..n {
        if let Some(Some(e)) = edge.get_mut(i) {
            e.da = d_ang(&circ(e.ci), p_at(&pts, i), p_at(&pts, (i + 1) % n));
        }
    }
    let same = |a: Option<Edge>, b: Option<Edge>| matches!((a, b), (Some(x), Some(y)) if x.ci == y.ci && (x.da > 0.0) == (y.da > 0.0));
    let edge_at = |i: usize| edge.get(i % n).copied().flatten();
    let start = (0..n).find(|&i| !same(edge_at((i + n - 1) % n), edge_at(i)));
    let vx = |p: P2, b: f64| json!({"x": cc_cad::entity::num(p.x), "y": cc_cad::entity::num(p.y), "b": cc_cad::entity::num(b)});
    let Some(start) = start else {
        let Some(e0) = edge_at(0) else { return None };
        let c = circ(e0.ci);
        let b = if e0.da > 0.0 { 1.0 } else { -1.0 };
        let a = (p_at(&pts, 0).y - c.cy).jatan2(p_at(&pts, 0).x - c.cx);
        return Some(
            json!({"type": "poly", "closed": true, "pts": [vx(p_at(&pts, 0), b), vx(P2::new(c.cx - c.r * a.jcos(), c.cy - c.r * a.jsin()), b)]}),
        );
    };
    let mut out: Vec<Vx> = Vec::new();
    let mut k = 0usize;
    while k < n {
        let i = (start + k) % n;
        let pi = p_at(&pts, i);
        let Some(ed) = edge_at(i) else {
            out.push(Vx { x: pi.x, y: pi.y, b: 0.0 });
            k += 1;
            continue;
        };
        let mut sweep = 0.0;
        let mut m = 0usize;
        while k + m < n && same(Some(ed), edge_at((start + k + m) % n)) {
            sweep += edge_at((start + k + m) % n).map_or(0.0, |e| e.da);
            m += 1;
        }
        if m < 2 && sweep.abs() < step / 4.0 {
            out.push(Vx { x: pi.x, y: pi.y, b: 0.0 });
            k += 1;
            continue;
        }
        if sweep.abs() > TAU * 0.75 {
            let c = circ(ed.ci);
            let a = (pi.y - c.cy).jatan2(pi.x - c.cx) + sweep / 2.0;
            let b = (sweep / 8.0).jtan();
            out.push(Vx { x: pi.x, y: pi.y, b });
            out.push(Vx { x: c.cx + c.r * a.jcos(), y: c.cy + c.r * a.jsin(), b });
        } else {
            out.push(Vx { x: pi.x, y: pi.y, b: (sweep / 4.0).jtan() });
        }
        k += m;
    }
    let on = out.len();
    let keep: Vec<Vx> = out
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let a = out.get((i + on - 1) % on).copied().unwrap_or(**p);
            let b = out.get((i + 1) % on).copied().unwrap_or(**p);
            if a.b != 0.0 || p.b != 0.0 || on < 4 {
                return true;
            }
            let cr = (p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x);
            let dt = (p.x - a.x) * (b.x - p.x) + (p.y - a.y) * (b.y - p.y);
            let d = js::hypot(b.x - a.x, b.y - a.y);
            !(cr.abs() <= tol * (if d == 0.0 || d.is_nan() { 1.0 } else { d }) && dt > 0.0)
        })
        .map(|(_, p)| *p)
        .collect();
    let use_ = if keep.len() >= 2 { keep } else { out };
    Some(json!({"type": "poly", "closed": true, "pts": use_.iter().map(|p| vx(P2::new(p.x, p.y), p.b)).collect::<Vec<_>>()}))
}

/// `boundaryPolys(entities, pt, blocks, { within, islands })`: closed polylines round the area that holds `pt` (the outline first,
/// then its islands when asked) and the loops they came from; the error word ('none' | 'open' | 'large') otherwise.
pub fn boundary_polys(
    entities: &[&Entity],
    at: P2,
    blocks: Option<&Blocks>,
    within: Option<&crate::geom::Bounds>,
    islands: bool,
) -> Result<(Vec<Value>, Vec<Vec<f64>>), &'static str> {
    let loops = boundary_at(entities, at, blocks, within).map_err(crate::hatch::BoundaryError::code)?;
    let mut ext = 1.0;
    for l in &loops {
        for v in l {
            ext = js::max(ext, v.abs());
        }
    }
    let circles = circles_of(entities, blocks);
    let take = if islands { loops.len() } else { loops.len().min(1) };
    let polys: Vec<Value> = loops.iter().take(take).filter_map(|l| loop_to_poly(l, &circles, ext * 4e-6)).collect();
    if polys.is_empty() { Err("open") } else { Ok((polys, loops)) }
}

/// What `endInfo` finds: the end point of an open curve, the unit direction it would go on in, and its curvature there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndInfo {
    pub p: P2,
    pub dir: P2,
    pub k: f64,
}

/// `endInfo(e, pick)`: the end of an open curve nearest `pick`: outward unit direction, curvature (1 / radius; + when it turns
/// left going outward). None for a closed curve or one that cannot be walked.
pub fn end_info(e: &Entity, pick: P2) -> Option<EndInfo> {
    let w = walker(e)?;
    if w.closed {
        return None;
    }
    let (a, b) = (w.at(0.0), w.at(w.len));
    let at_end = dist(pick, mk_p(b)) < dist(pick, mk_p(a));
    let q = if at_end { b } else { a };
    let ang = if at_end { q.ang } else { q.ang + core::f64::consts::PI };
    let h = js::min(w.end_len(at_end), w.len) / 2.0;
    let s = |d: f64| if at_end { w.at(w.len - d) } else { w.at(d) };
    let (pa, pb, pc) = (mk_p(s(h)), mk_p(s(h / 2.0)), mk_p(q));
    let cr = (pb.x - pa.x) * (pc.y - pb.y) - (pb.y - pa.y) * (pc.x - pb.x);
    let (la, lb, lc) = (dist(pa, pb), dist(pb, pc), dist(pa, pc));
    let k = if la > 0.0 && lb > 0.0 && lc > 0.0 { 2.0 * cr / (la * lb * lc) } else { 0.0 };
    Some(EndInfo { p: pc, dir: P2::new(ang.jcos(), ang.jsin()), k: if k.abs() < 1e-12 { 0.0 } else { k } })
}

/// `blendCurve(a, pickA, b, pickB, { smooth })`: a spline from the end of `a` nearest pickA to the end of `b` nearest pickB.
/// Tangent: a cubic; smooth: degree 5, with the curves' curvature at both ends too. Error words: 'type' | 'same'.
pub fn blend_curve(a: &Entity, pick_a: P2, b: &Entity, pick_b: P2, smooth: bool) -> Result<Obj, &'static str> {
    let (ia, ib) = (end_info(a, pick_a), end_info(b, pick_b));
    let (Some(ia), Some(ib)) = (ia, ib) else { return Err("type") };
    let l = dist(ia.p, ib.p);
    if !(l > 1e-9) {
        return Err("same");
    }
    let pp = |o: &EndInfo, m: f64, n: f64| P2::new(o.p.x + o.dir.x * m - o.dir.y * n, o.p.y + o.dir.y * m + o.dir.x * n);
    let sp = if !smooth {
        let m = l * 0.4;
        cv_spline(&[ia.p, pp(&ia, m, 0.0), pp(&ib, m, 0.0), ib.p], 3.0, false, None)
    } else {
        let m = l * 0.3;
        cv_spline(
            &[ia.p, pp(&ia, m, 0.0), pp(&ia, 2.0 * m, 1.25 * ia.k * m * m), pp(&ib, 2.0 * m, 1.25 * ib.k * m * m), pp(&ib, m, 0.0), ib.p],
            5.0,
            false,
            None,
        )
    };
    sp.ok_or("same")
}

/// `chspaceScale(vp, toModel)`: how much objects grow going through the viewport (model → sheet: its scale; sheet → model: one over it).
pub fn chspace_scale(vp_s: f64, to_model: bool) -> f64 {
    if to_model { 1.0 / vp_s } else { vp_s }
}

/// `chspaceEntities(ents, vp, toModel)`: the objects moved through a viewport so they look the same from the other side
/// (viewports stay on their sheet). Empty for a `vp` that is no viewport or has no positive scale.
pub fn chspace_entities(ents: &[Entity], vp: &Entity, to_model: bool) -> Vec<Entity> {
    let Geo::Viewport(v) = &vp.geo else { return Vec::new() };
    if !(v.s > 0.0) {
        return Vec::new();
    }
    let m: M = viewport_matrix(v.x, v.y, v.cx, v.cy, v.s, v.tw);
    let m = if to_model {
        match m_inverse(&m) {
            Some(i) => i,
            None => return Vec::new(),
        }
    } else {
        m
    };
    ents.iter().filter(|e| !matches!(e.geo, Geo::Viewport(_))).map(|e| tx_entity(e, &m)).collect()
}

/// `blockKey(doc, name)` (exported as `findBlock`): the block whose name equals `name` ignoring case and surrounding space.
pub fn block_key(doc: &Doc, name: &str) -> Option<String> {
    let u = js::trim(name).to_uppercase();
    doc.blocks.keys().find(|k| k.to_uppercase() == u).cloned()
}

/// `replacedRef(e, toBlk)`: a reference to `to_blk` in the place of `e`: same point, scale and rotation; values of the attributes
/// both blocks have are kept.
pub fn replaced_ref(e: &Entity, to_blk: &Block) -> Entity {
    let mut o = match e.to_value() {
        Value::Object(o) => o,
        _ => Obj::new(),
    };
    o.insert("block".into(), Value::String(to_blk.name.clone()));
    o.shift_remove("attrs");
    o.shift_remove("attloc");
    let tags: Vec<String> = to_blk
        .attdefs
        .iter()
        .flatten()
        .filter(|d| !js::truthy(d.get("constant")))
        .map(|d| d.get("tag").map_or_else(|| "undefined".to_string(), js::to_js_string))
        .collect();
    if !tags.is_empty() {
        let mut attrs = default_attrs(Some(to_blk));
        if let Some(Value::Object(old)) = e.to_value().get("attrs") {
            for (tag, v) in old {
                if tags.contains(tag) {
                    attrs.insert(tag.clone(), v.clone());
                }
            }
        }
        o.insert("attrs".into(), Value::Object(attrs));
        if let Some(Value::Object(old)) = e.to_value().get("attloc") {
            let loc: Obj = old.iter().filter(|(t, _)| tags.contains(t)).map(|(t, v)| (t.clone(), v.clone())).collect();
            if !loc.is_empty() {
                o.insert("attloc".into(), Value::Object(loc));
            }
        }
    }
    Entity::from_value(&Value::Object(o))
}

/// What BLOCKREPLACE would do.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplacePlan {
    pub from: String,
    pub to: String,
    /// how many references (in the drawing's spaces and inside other blocks)
    pub refs: usize,
    /// the blocks that hold references
    pub in_blocks: Vec<String>,
    /// the attribute tags whose values would be lost
    pub lost: Vec<String>,
}

fn all_spaces(doc: &Doc) -> Vec<SpaceId> {
    let mut v = vec![MODEL];
    v.extend(doc.layouts.iter().map(|l| l.space));
    v
}

/// `planBlockReplace(doc, from, to)`: what BLOCKREPLACE would do, or the error word ('nofrom' | 'noto' | 'same' | 'xref' | 'cycle').
/// Refuses a replacement that would put a block inside itself.
pub fn plan_block_replace(doc: &Doc, from: &str, to: &str) -> Result<ReplacePlan, &'static str> {
    let a = block_key(doc, from).ok_or("nofrom")?;
    let b = block_key(doc, to).ok_or("noto")?;
    if a == b {
        return Err("same");
    }
    let (Some(ba), Some(bb)) = (doc.blocks.get(&a), doc.blocks.get(&b)) else { return Err("nofrom") };
    if ba.xref.is_some() || bb.xref.is_some() {
        return Err("xref");
    }
    fn holds(doc: &Doc, name: &str, a: &str, b: &str, seen: &mut Vec<String>) -> bool {
        if seen.iter().any(|s| s == name) {
            return false;
        }
        seen.push(name.to_string());
        for e in doc.blocks.get(&name.to_string()).map_or(&[][..], |b| &b.entities[..]) {
            let Geo::Insert(i) = &e.geo else { continue };
            let r = if i.block == a { b } else { i.block.as_str() };
            if r == b || holds(doc, r, a, b, seen) {
                return true;
            }
        }
        false
    }
    if holds(doc, &b, &a, &b, &mut Vec::new()) {
        return Err("cycle");
    }
    let tags: Vec<String> = bb
        .attdefs
        .iter()
        .flatten()
        .filter(|d| !js::truthy(d.get("constant")))
        .map(|d| d.get("tag").map_or_else(|| "undefined".to_string(), js::to_js_string))
        .collect();
    let mut refs = 0usize;
    let mut lost: Vec<String> = Vec::new();
    let mut see = |e: &Entity| -> bool {
        if let Geo::Insert(i) = &e.geo
            && i.block == a
        {
            refs += 1;
            if let Some(at) = &i.attrs {
                for tag in at.keys() {
                    if !tags.contains(tag) && !lost.contains(tag) {
                        lost.push(tag.clone());
                    }
                }
            }
            return true;
        }
        false
    };
    for e in doc.every_entity() {
        see(e);
    }
    let mut in_blocks = Vec::new();
    for blk in doc.blocks.values() {
        let mut n = 0;
        for e in blk.entities.iter() {
            if see(e) {
                n += 1;
            }
        }
        if n > 0 {
            in_blocks.push(blk.name.clone());
        }
    }
    Ok(ReplacePlan { from: a, to: b, refs, in_blocks, lost })
}

/// `applyBlockReplace(doc, from, to)` (inside a document change): every reference to `from`, in every space and inside other
/// blocks, becomes a reference to `to`. → how many (0 when the plan is refused).
pub fn apply_block_replace(doc: &mut Doc, from: &str, to: &str) -> usize {
    let Ok(plan) = plan_block_replace(doc, from, to) else { return 0 };
    let Some(bto) = doc.blocks.get(&plan.to).cloned() else { return 0 };
    let mut n = 0usize;
    for sp in all_spaces(doc) {
        let hits: Vec<(u64, Entity)> = doc
            .space_entities(sp)
            .filter(|e| matches!(&e.geo, Geo::Insert(i) if i.block == plan.from))
            .filter_map(|e| Some((e.id?, replaced_ref(e, &bto))))
            .collect();
        for (id, ne) in hits {
            if doc.update_in(id, ne, sp).is_ok() {
                n += 1;
            }
        }
    }
    let blks: Vec<Block> = doc.blocks.values().cloned().collect();
    for blk in blks {
        if !blk.entities.iter().any(|e| matches!(&e.geo, Geo::Insert(i) if i.block == plan.from)) {
            continue;
        }
        let mut nb = blk.clone();
        nb.entities = blk
            .entities
            .iter()
            .map(|e| {
                if matches!(&e.geo, Geo::Insert(i) if i.block == plan.from) {
                    n += 1;
                    replaced_ref(e, &bto)
                } else {
                    e.clone()
                }
            })
            .collect();
        let _ = doc.define_block(&nb);
    }
    n
}

/// `pasteBlockName(doc)`: a block name nobody uses yet, in the style pasted blocks get: A$C followed by four hex digits at least.
pub fn paste_block_name(doc: &Doc) -> String {
    let have: Vec<String> = doc.blocks.keys().map(|k| k.to_uppercase()).collect();
    let mut i = 1u64;
    loop {
        let name = format!("A$C{i:04X}");
        if !have.contains(&name) {
            return name;
        }
        i += 1;
    }
}

/// `minsertRefs(blk, { block, x, y, sx, sy, rot, rows, cols, dr, dc })`: references to a block in rows and columns (row spacing
/// `dr`, column spacing `dc`, the whole set turned by `rot`). Error word 'count' for a bad count.
#[derive(Clone, Copy, Debug)]
pub struct Minsert<'a> {
    pub block: &'a str,
    pub x: f64,
    pub y: f64,
    pub sx: f64,
    pub sy: f64,
    pub rot: f64,
    pub rows: f64,
    pub cols: f64,
    pub dr: f64,
    pub dc: f64,
}

pub fn minsert_refs(blk: Option<&Block>, s: &Minsert) -> Result<Vec<Entity>, &'static str> {
    let ok = |v: f64| v.fract() == 0.0 && v.is_finite();
    if !ok(s.rows) || !ok(s.cols) || s.rows < 1.0 || s.cols < 1.0 || s.rows * s.cols > MINSERT_MAX {
        return Err("count");
    }
    let (c, sn) = (s.rot.jcos(), s.rot.jsin());
    let attrs = blk.filter(|b| b.attdefs.as_ref().is_some_and(|a| !a.is_empty())).map(|b| default_attrs(Some(b)));
    let mut out = Vec::new();
    let n = cc_cad::entity::num;
    for r in 0..s.rows as u64 {
        for k in 0..s.cols as u64 {
            let (u, v) = (k as f64 * s.dc, r as f64 * s.dr);
            let mut o = Obj::new();
            o.insert("type".into(), "insert".into());
            o.insert("block".into(), s.block.into());
            o.insert("x".into(), n(s.x + c * u - sn * v));
            o.insert("y".into(), n(s.y + sn * u + c * v));
            o.insert("sx".into(), n(s.sx));
            o.insert("sy".into(), n(s.sy));
            o.insert("rot".into(), n(s.rot));
            if let Some(a) = &attrs {
                o.insert("attrs".into(), Value::Object(a.clone()));
            }
            out.push(Entity::from_value(&Value::Object(o)));
        }
    }
    Ok(out)
}

/// A point `{x, y}` as JSON (what [`Mark`] lists are compared as).
pub fn mark_json(m: &Mark) -> Value {
    json!({"x": cc_cad::entity::num(m.x), "y": cc_cad::entity::num(m.y), "ang": cc_cad::entity::num(m.ang)})
}
/// An [`EndInfo`] as JSON.
pub fn end_info_json(e: &EndInfo) -> Value {
    json!({"p": pt(e.p), "dir": pt(e.dir), "k": cc_cad::entity::num(e.k)})
}
