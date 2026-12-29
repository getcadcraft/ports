//! boundarycut.js (CadCraft 0.17.0): cut objects at a boundary and keep what is inside or outside it (BOUNDARYCUT). No DOM:
//! boundarycut-cmd.js (prompts) is in the engine.
//!
//! - [`boundary_from_points`] / [`boundary_from_object`] / [`boundary_from_rect`] → [`Boundary`] or the error word
//!   `'few' | 'cross' | 'area' | 'open'`; [`inside_boundary`] (arc sides are exact), [`on_boundary`], [`ring_of`].
//! - [`cut_entity`] (`keep` 'in' | 'out') → [`CutResult`]; [`cut_region`]; [`plan_cut`] → [`Plan`].
//! - Lines, arcs, circles and polylines are split where the boundary's lines and arcs cross them; ellipses and splines where they
//!   change side (sampled, then bisected), so an elliptical arc stays an elliptical arc and a spline stays the same curve (knot
//!   insertion, [`spline_piece`]). Hatches go through the 2D region boolean (region2d.rs), which keeps the boundary's arcs.
//! - 3D (points are `[x, y, z]`, `d` a unit direction the boundary is pushed along): [`prism_polys`], [`prism_relation`],
//!   [`clip_tris_by_prism`], [`across_view`].
//!
//! Entities travel as [`Entity`]; a spline is an `Obj` inside it. Where the JS throws on a malformed object the Rust skips it.

use std::collections::HashSet;

use cc_cad::entity::{Arc, Entity, Geo, Obj, Poly, Vertex, num};
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Value, json};

use crate::earcut::earcut;
use crate::edit::sub_entity;
use crate::geom::{
    Blocks, Prim, TAU, arc_range, bulge_arc, dist, dist_to_prim, ellipse_points, intersect, norm_angle, on_sweep, poly_prims, prim_param,
    prim_point, prims,
};
use crate::jsmath::JsMath;
use crate::pick::{entity_bounds, valid_bounds};
use crate::region2d::{region_boolean, region_key};
use crate::spline;
use crate::xclip::inside_poly;

/// Types that stay whole and go or stay by their insertion (or definition) point.
const WHOLE: [&str; 11] = ["text", "mtext", "dim", "mleader", "leader", "insert", "image", "table", "tolerance", "attdef", "point"];

fn seg_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let o = |p: P2, q: P2, r: P2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}

/// A boundary: the closed polyline, turned counter-clockwise, its primitives and the tolerances.
#[derive(Clone, Debug)]
pub struct Boundary {
    pub pts: Vec<Vertex>,
    pub poly: Entity,
    pub prims: Vec<Prim>,
    pub ext: f64,
    pub tol: f64,
}

fn make_poly(v: &[Vertex]) -> Entity {
    Entity::new(Geo::Poly(Poly { pts: v.to_vec(), closed: Some(true) }))
}

/// The boundary's outline as short straight pieces (arcs finely), for self-crossing checks and the 3D prism.
pub fn ring_of(b: &Boundary, per_turn: f64) -> Vec<P2> {
    ring_of_prims(&b.prims, per_turn)
}
fn ring_of_prims(ps: &[Prim], per_turn: f64) -> Vec<P2> {
    let mut out = Vec::new();
    for q in ps {
        if q.is_l() {
            out.push(P2::new(q.x1, q.y1));
            continue;
        }
        let n = js::max(2.0, (per_turn * (q.a1 - q.a0) / TAU).ceil());
        let mut i = 0.0;
        while i < n {
            let t = i / n;
            out.push(prim_point(q, if q.rev() { 1.0 - t } else { t }));
            i += 1.0;
        }
    }
    out
}

pub fn signed_area(pts: &[P2]) -> f64 {
    let mut s = 0.0;
    for (i, a) in pts.iter().enumerate() {
        let Some(b) = pts.get((i + 1) % pts.len()) else { continue };
        s += a.x * b.y - b.x * a.y;
    }
    s / 2.0
}

/// Closed polyline points → a boundary, turned counter-clockwise; refused (`'few' | 'cross' | 'area'`) when it crosses itself or
/// encloses nothing.
pub fn boundary_from_points(points: &[Vertex]) -> Result<Boundary, &'static str> {
    let mut pts: Vec<Vertex> = points.iter().map(|p| Vertex::new(p.x, p.y, p.bulge())).collect();
    if pts.is_empty() || !pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return Err("few");
    }
    let (x0, y0) = pts.first().map_or((0.0, 0.0), |p| (p.x, p.y));
    let mut ext = 1e-9;
    for p in &pts {
        ext = js::max(js::max(ext, (p.x - x0).abs()), (p.y - y0).abs());
    }
    let tol = ext * 1e-9;
    let keepv: Vec<bool> = (0..pts.len())
        .map(|i| match (pts.get(i), pts.get(i + 1)) {
            (Some(p), Some(n)) => dist(p.p(), n.p()) > tol,
            _ => true,
        })
        .collect();
    let mut k = keepv.iter();
    pts.retain(|_| *k.next().unwrap_or(&true));
    if pts.len() > 1
        && let (Some(a), Some(b)) = (pts.first(), pts.last())
        && dist(a.p(), b.p()) <= tol
    {
        pts.pop();
    }
    if pts.len() < 2 || (pts.len() == 2 && pts.iter().all(|p| p.bulge() == 0.0)) {
        return Err("few");
    }
    let make = |v: Vec<Vertex>| -> Boundary {
        let poly = make_poly(&v);
        let prims = poly_prims(&v, true);
        Boundary { pts: v, poly, prims, ext: 0.0, tol: 0.0 }
    };
    let mut b = make(pts.clone());
    let ring = ring_of(&b, 48.0);
    let n = ring.len();
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if let (Some(a0), Some(a1), Some(c0), Some(c1)) = (ring.get(i), ring.get((i + 1) % n), ring.get(j), ring.get((j + 1) % n))
                && seg_cross(*a0, *a1, *c0, *c1)
            {
                return Err("cross");
            }
        }
    }
    let area = signed_area(&ring_of(&b, 180.0));
    if !(area.abs() > ext * ext * 1e-9) {
        return Err("area");
    }
    if area < 0.0 {
        let len = pts.len();
        let rev: Vec<Vertex> = (0..len)
            .filter_map(|i| {
                let j = (len - i) % len;
                let k = (j + len - 1) % len;
                let (pj, pk) = (pts.get(j)?, pts.get(k)?);
                let nb = -pk.bulge();
                Some(Vertex::new(pj.x, pj.y, if nb == 0.0 || nb.is_nan() { 0.0 } else { nb }))
            })
            .collect();
        b = make(rev);
    }
    b.ext = ext;
    b.tol = js::max(ext * 1e-8, 1e-12);
    Ok(b)
}

pub fn boundary_from_rect(a: P2, b: P2) -> Result<Boundary, &'static str> {
    boundary_from_points(&[Vertex::new(a.x, a.y, 0.0), Vertex::new(b.x, a.y, 0.0), Vertex::new(b.x, b.y, 0.0), Vertex::new(a.x, b.y, 0.0)])
}

/// A circle, closed polyline (arcs kept), closed ellipse or closed spline as a boundary.
pub fn boundary_from_object(e: Option<&Entity>) -> Result<Boundary, &'static str> {
    let Some(e) = e else { return Err("open") };
    match &e.geo {
        Geo::Circle(c) if c.r > 0.0 => boundary_from_points(&[Vertex::new(c.cx + c.r, c.cy, 1.0), Vertex::new(c.cx - c.r, c.cy, 1.0)]),
        Geo::Poly(p) if p.is_closed() => boundary_from_points(&p.pts),
        Geo::Ellipse(el) if el.t1 - el.t0 >= TAU - 1e-9 => {
            let mut pts = ellipse_points(e, 720.0);
            pts.pop();
            let v: Vec<Vertex> = pts.iter().map(|p| Vertex::new(p.x, p.y, 0.0)).collect();
            boundary_from_points(&v)
        }
        _ if e.typ() == "spline" && js::truthy(e.get("closed")) => {
            let o = e.to_obj();
            if !spline::valid(&o) {
                return Err("few");
            }
            let pts = spline::polyline(&o, 24.0);
            if pts.len() >= 3 {
                let v: Vec<Vertex> = pts.iter().map(|p| Vertex::new(p.x, p.y, 0.0)).collect();
                boundary_from_points(&v)
            } else {
                Err("few")
            }
        }
        _ => Err("open"),
    }
}

pub fn on_boundary(b: &Boundary, p: P2, tol: f64) -> bool {
    b.prims.iter().any(|q| dist_to_prim(q, p) <= tol)
}

/// True when p is inside the boundary or on it (arc sides are exact).
pub fn inside_boundary(b: &Boundary, p: P2) -> bool {
    if on_boundary(b, p, b.tol) {
        return true;
    }
    // the chord polygon, flipped once for every arc segment whose cap (between chord and arc) holds p
    let poly: Vec<P2> = b.pts.iter().map(Vertex::p).collect();
    let mut inside = inside_poly(p, &poly);
    let n = b.pts.len();
    for i in 0..n {
        let (Some(a), Some(c)) = (b.pts.get(i), b.pts.get((i + 1) % n)) else { continue };
        if a.bulge().abs() <= 1e-12 {
            continue;
        }
        let arc = bulge_arc(a.p(), c.p(), a.bulge());
        if js::hypot(p.x - arc.cx, p.y - arc.cy) >= arc.r {
            continue;
        }
        // a positive bulge swings to the right of a → b
        let side = (c.x - a.x) * (p.y - a.y) - (c.y - a.y) * (p.x - a.x);
        if side * a.bulge() < 0.0 {
            inside = !inside;
        }
    }
    inside
}

// ---------------------------------------------------------------------------
// Curves: find the crossing parameters, then keep or drop each run between them

/// A curve object: `max` its parameter range, `at(t)` a point, `cuts` where it crosses the boundary, `piece(a, b)` the part.
struct Curve<'a> {
    max: f64,
    closed: bool,
    at: Box<dyn Fn(f64) -> P2 + 'a>,
    cuts: Vec<f64>,
    piece: Box<dyn Fn(f64, f64) -> Option<Entity> + 'a>,
}

enum Runs {
    Uniform(bool),
    Parts { kept: Vec<(f64, f64)>, gone: Vec<(f64, f64)> },
}

struct Part {
    t0: f64,
    t1: f64,
    stays: bool,
}

fn runs(c: &Curve, b: &Boundary, keep: &str) -> Runs {
    let max = c.max;
    let want = keep == "in";
    let mut ts: Vec<f64> = c
        .cuts
        .iter()
        .map(|t| if c.closed { ((t % max) + max) % max } else { *t })
        .filter(|t| t.is_finite() && *t >= 0.0 && *t <= max)
        .collect();
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = &c.at;
    let mut uniq: Vec<f64> = Vec::new();
    for t in ts {
        let push = match uniq.last() {
            None => true,
            Some(l) => dist(at(t), at(*l)) > b.tol * 10.0 || t - l > max / 16.0,
        };
        if push {
            uniq.push(t);
        }
    }

    let marks: Vec<f64> = if c.closed {
        if uniq.len() > 1
            && let (Some(f), Some(l)) = (uniq.first().copied(), uniq.last().copied())
            && dist(at(f), at(l)) <= b.tol * 10.0
            && f + max - l < max / 16.0
        {
            uniq.pop();
        }
        match uniq.first() {
            Some(f) => {
                let mut m = uniq.clone();
                m.push(f + max);
                m
            }
            None => vec![0.0, max],
        }
    } else {
        let mut m = vec![0.0];
        m.extend(uniq.iter().copied().filter(|t| dist(at(*t), at(0.0)) > b.tol * 10.0 || *t > max / 16.0));
        m.push(max);
        while m.len() > 2 {
            let Some(k) = m.get(m.len() - 2).copied() else { break };
            if dist(at(k), at(max)) <= b.tol * 10.0 && max - k < max / 16.0 {
                m.remove(m.len() - 2);
            } else {
                break;
            }
        }
        m
    };
    let mut parts: Vec<Part> = Vec::new();
    for w in marks.windows(2) {
        let (t0, t1) = match w {
            [a, b] => (*a, *b),
            _ => continue,
        };
        if !(t1 - t0 > 0.0) {
            continue;
        }
        // three probes: the middle alone could sit where the curve only touches the boundary
        let (mut in_n, mut on_n) = (0, 0);
        for f in [0.5, 0.23, 0.79] {
            let p = at(t0 + (t1 - t0) * f);
            if on_boundary(b, p, b.tol * 10.0) {
                on_n += 1;
            } else if inside_boundary(b, p) {
                in_n += 1;
            }
        }
        let inside = if on_n == 3 { true } else { in_n * 2 > 3 - on_n };
        let stays = inside == want;
        match parts.last_mut() {
            Some(l) if l.stays == stays => l.t1 = t1,
            _ => parts.push(Part { t0, t1, stays }),
        }
    }
    if c.closed && parts.len() > 1 && parts.first().map(|p| p.stays) == parts.last().map(|p| p.stays) {
        let first = parts.remove(0);
        if let Some(l) = parts.last_mut() {
            l.t1 = first.t1 + max;
        }
    }
    if parts.iter().all(|p| p.stays) {
        return Runs::Uniform(true);
    }
    if parts.iter().all(|p| !p.stays) {
        return Runs::Uniform(false);
    }
    Runs::Parts {
        kept: parts.iter().filter(|p| p.stays).map(|p| (p.t0, p.t1)).collect(),
        gone: parts.iter().filter(|p| !p.stays).map(|p| (p.t0, p.t1)).collect(),
    }
}

/// Where a line / arc / circle / polyline crosses the boundary, in its own parameter.
fn exact_cuts(e: &Entity, b: &Boundary) -> Vec<f64> {
    let own = prims(e, None);
    let mut cuts = Vec::new();
    for p in &own {
        for q in &b.prims {
            let mut hits = intersect(p, q, false, false);
            // ends of a boundary side lying on the object (a side along it gives no crossing point of its own)
            for end in [prim_point(q, 0.0), prim_point(q, 1.0)] {
                if dist_to_prim(p, end) <= b.tol * 10.0 {
                    hits.push(end);
                }
            }
            for x in hits {
                let mut u = prim_param(p, x, true);
                match &e.geo {
                    Geo::Circle(c) => u = norm_angle((x.y - c.cy).jatan2(x.x - c.cx)) / TAU,
                    Geo::Poly(_) => {
                        let seg = p.seg.unwrap_or(0) as f64;
                        u = seg + if p.rev() { 1.0 - u } else { u };
                    }
                    _ => {}
                }
                cuts.push(u);
            }
        }
    }
    cuts
}

/// Where a smooth curve f(u), sampled at `us`, crosses the boundary: sign changes of the distance to each side, bisected.
fn sampled_cuts(f: &dyn Fn(f64) -> P2, us: &[f64], b: &Boundary) -> Vec<f64> {
    let pts: Vec<P2> = us.iter().map(|u| f(*u)).collect();
    let mut cuts = Vec::new();
    let Some(p_first) = pts.first() else { return cuts };
    for q in &b.prims {
        let g = |p: P2| -> f64 {
            if q.is_l() {
                let (dx, dy) = (q.x2 - q.x1, q.y2 - q.y1);
                let l = js::hypot(dx, dy);
                let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
                (dx * (p.y - q.y1) - dy * (p.x - q.x1)) / l
            } else {
                js::hypot(p.x - q.cx, p.y - q.cy) - q.r
            }
        };
        let on_side = |p: P2| -> bool {
            if q.is_l() {
                let s = prim_param(q, p, false);
                let l = js::hypot(q.x2 - q.x1, q.y2 - q.y1);
                let e = b.tol * 10.0 / (if l == 0.0 || l.is_nan() { 1.0 } else { l });
                return s >= -e && s <= 1.0 + e;
            }
            on_sweep((p.y - q.cy).jatan2(p.x - q.cx), q.a0, q.a1, 1e-7)
        };
        let mut v0 = g(*p_first);
        for i in 0..pts.len().saturating_sub(1) {
            let (Some(pi), Some(pn), Some(ui), Some(un)) = (pts.get(i), pts.get(i + 1), us.get(i), us.get(i + 1)) else { continue };
            let v1 = g(*pn);
            if v0 == 0.0 && on_side(*pi) {
                cuts.push(*ui);
            } else if v0 * v1 < 0.0 {
                let (mut a, mut bb, mut va) = (*ui, *un, v0);
                for _ in 0..60 {
                    let m = (a + bb) / 2.0;
                    let vm = g(f(m));
                    if va * vm <= 0.0 {
                        bb = m;
                    } else {
                        a = m;
                        va = vm;
                    }
                }
                let m = (a + bb) / 2.0;
                if on_side(f(m)) {
                    cuts.push(m);
                }
            }
            v0 = v1;
        }
    }
    cuts
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn or0(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}

/// A piece of a polyline from t0 to t1 (segment index + local), with the per-vertex widths and elevations carried.
pub fn poly_piece(e: &Entity, t0: f64, t1: f64) -> Option<Entity> {
    let Geo::Poly(pl) = &e.geo else { return None };
    let n = pl.pts.len();
    let open: Entity = if pl.is_closed() {
        let mut pts = pl.pts.clone();
        pts.extend(pl.pts.iter().cloned());
        if let Some(f) = pl.pts.first() {
            pts.push(f.clone());
        }
        Entity { geo: Geo::Poly(Poly { pts, closed: Some(false) }), ..e.clone() }
    } else {
        e.clone()
    };
    let mut r = sub_entity(&open, t0, t1)?;
    if pl.pts.iter().any(|p| p.extra.contains_key("sw") || p.extra.contains_key("ew") || p.extra.contains_key("z")) {
        let open_len = match &open.geo {
            Geo::Poly(o) => o.pts.len(),
            _ => 0,
        };
        let i0 = t0.floor() as i64;
        let i1 = ((t1.ceil() - 1.0) as i64).min(open_len as i64 - 2);
        let Geo::Poly(rp) = &mut r.geo else { return Some(r) };
        let mut i = i0;
        while i <= i1 {
            let (Some(src), Some(nx)) = (pl.pts.get((i.max(0) as usize) % n), pl.pts.get(((i.max(0) as usize) + 1) % n)) else { break };
            let ta = if i == i0 { t0 - i as f64 } else { 0.0 };
            let tb = if i == i1 { t1 - i as f64 } else { 1.0 };
            let idx = (i - i0) as usize;
            let (sw, ew) = (src.num("sw"), src.num("ew"));
            if (src.extra.contains_key("sw") || src.extra.contains_key("ew"))
                && let Some(out) = rp.pts.get_mut(idx)
            {
                out.extra.insert("sw".into(), num(lerp(or0(sw), or0(ew), ta)));
                out.extra.insert("ew".into(), num(lerp(or0(sw), or0(ew), tb)));
            }
            if let Some(z) = src.num("z") {
                let nz = nx.num("z").unwrap_or(z);
                if let Some(out) = rp.pts.get_mut(idx) {
                    out.extra.insert("z".into(), num(lerp(z, nz, ta)));
                }
                if i == i1
                    && let Some(last) = rp.pts.last_mut()
                {
                    last.extra.insert("z".into(), num(lerp(z, nz, tb)));
                }
            }
            i += 1;
        }
    }
    Some(r)
}

fn arr_f(o: &Obj, k: &str) -> Vec<f64> {
    o.get(k).and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

/// The same curve between parameters a < b as a clamped spline of its own: the ends are raised to full multiplicity by knot
/// insertion and the control points between them taken. Fit points do not survive (the piece is edited by its control points).
pub fn spline_piece(e: &Obj, a: f64, b: f64) -> Option<Obj> {
    let p = e.get("degree").and_then(Value::as_f64)?;
    let pu = p as usize;
    let (lo, hi) = spline::domain(e);
    let eps = (hi - lo) * 1e-10;
    let knots0 = arr_f(e, "knots");
    let snap = |u: f64| knots0.iter().copied().find(|k| (k - u).abs() <= eps).unwrap_or(u);
    let a = snap(js::max(lo, a));
    let b = snap(js::min(hi, b));
    if !(b - a > eps) {
        return None;
    }
    let mut s = e.clone();
    for u in [a, b] {
        let mut have = arr_f(&s, "knots").iter().filter(|k| **k == u).count();
        while (have as f64) < p {
            s = spline::insert_knot(&s, u, true);
            have += 1;
        }
    }
    let k = arr_f(&s, "knots");
    let i = k.iter().position(|x| *x == a)?;
    let j = k.iter().position(|x| *x == b)?;
    let cnt_a = k.iter().filter(|x| **x == a).count();
    let from = (i + cnt_a).checked_sub(1 + pu)?;
    let ctrl_all = s.get("ctrl").and_then(Value::as_array)?;
    let ctrl: Vec<Value> = ctrl_all
        .get(from..j.min(ctrl_all.len()))?
        .iter()
        .map(|q| json!({"x": q.get("x").cloned().unwrap_or(Value::Null), "y": q.get("y").cloned().unwrap_or(Value::Null)}))
        .collect();
    let w: Option<Vec<f64>> = if js::truthy(s.get("weights")) {
        {
            let wv = arr_f(&s, "weights");
            wv.get(from..j.min(wv.len())).map(<[f64]>::to_vec)
        }
    } else {
        None
    };
    let inner: Vec<f64> = k.iter().copied().filter(|x| *x > a && *x < b).collect();
    let mut knots: Vec<f64> = vec![a; pu + 1];
    knots.extend(inner);
    knots.extend(vec![b; pu + 1]);
    let mut out = Obj::new();
    for (key, v) in e.iter() {
        if matches!(key.as_str(), "fit" | "st" | "et" | "periodic" | "weights" | "closed" | "ctrl" | "knots") {
            continue;
        }
        out.insert(key.clone(), v.clone());
    }
    out.insert("closed".into(), Value::Bool(false));
    out.insert("ctrl".into(), Value::Array(ctrl));
    out.insert("knots".into(), Value::Array(knots.iter().map(|x| num(*x)).collect()));
    if let Some(w) = w
        && w.iter().any(|x| (x - 1.0).abs() > 1e-12)
    {
        out.insert("weights".into(), Value::Array(w.iter().map(|x| num(*x)).collect()));
    }
    spline::valid(&out).then_some(out)
}

/// Two pieces of one closed spline that meet where it starts, as one spline.
fn join_splines(a: &Obj, b: &Obj) -> Option<Obj> {
    let p = a.get("degree").and_then(Value::as_f64)? as usize;
    let ak = arr_f(a, "knots");
    let bk = arr_f(b, "knots");
    let shift = ak.last()? - bk.first()?;
    let mut ctrl: Vec<Value> = a.get("ctrl").and_then(Value::as_array)?.clone();
    ctrl.extend(b.get("ctrl").and_then(Value::as_array)?.iter().skip(1).cloned());
    let mut knots: Vec<f64> = ak.get(..ak.len() - 1)?.to_vec();
    knots.extend(bk.iter().skip(p + 1).map(|k| k + shift));
    let mut out = a.clone();
    out.insert("ctrl".into(), Value::Array(ctrl));
    out.insert("knots".into(), Value::Array(knots.iter().map(|x| num(*x)).collect()));
    if js::truthy(a.get("weights")) || js::truthy(b.get("weights")) {
        let na = a.get("ctrl").and_then(Value::as_array).map_or(0, Vec::len);
        let nb = b.get("ctrl").and_then(Value::as_array).map_or(0, Vec::len);
        let wa = if js::truthy(a.get("weights")) { arr_f(a, "weights") } else { vec![1.0; na] };
        let wb = if js::truthy(b.get("weights")) { arr_f(b, "weights") } else { vec![1.0; nb] };
        let mut w = wa;
        w.extend(wb.iter().skip(1));
        out.insert("weights".into(), Value::Array(w.iter().map(|x| num(*x)).collect()));
    }
    spline::valid(&out).then_some(out)
}

fn with_geo(e: &Entity, geo: Geo) -> Entity {
    Entity { geo, ..e.clone() }
}

fn set_num(e: &mut Entity, k: &str, v: f64) {
    e.extra.insert(k.to_string(), num(v));
}

/// One curve object as a [`Curve`] or None.
fn curve_of<'a>(e: &'a Entity, b: &'a Boundary) -> Option<Curve<'a>> {
    match &e.geo {
        Geo::Line(l) => {
            let l = l.clone();
            let at = move |t: f64| P2::new(lerp(l.x1, l.x2, t), lerp(l.y1, l.y2, t));
            Some(Curve {
                max: 1.0,
                closed: false,
                at: Box::new(at),
                cuts: exact_cuts(e, b),
                piece: Box::new(move |a, bb| {
                    let mut r = sub_entity(e, a, bb)?;
                    if e.extra.contains_key("z1") || e.extra.contains_key("z2") {
                        let (z1, z2) = (or0(e.num("z1")), or0(e.num("z2")));
                        set_num(&mut r, "z1", lerp(z1, z2, a));
                        set_num(&mut r, "z2", lerp(z1, z2, bb));
                    }
                    Some(r)
                }),
            })
        }
        Geo::Arc(ar) => {
            let (a0, a1) = arc_range(ar.a0, ar.a1);
            let (cx, cy, r) = (ar.cx, ar.cy, ar.r);
            Some(Curve {
                max: 1.0,
                closed: false,
                at: Box::new(move |t| {
                    let a = lerp(a0, a1, t);
                    P2::new(cx + r * a.jcos(), cy + r * a.jsin())
                }),
                cuts: exact_cuts(e, b),
                piece: Box::new(move |a, bb| sub_entity(e, a, bb)),
            })
        }
        Geo::Circle(c) => {
            let (cx, cy, r) = (c.cx, c.cy, c.r);
            Some(Curve {
                max: 1.0,
                closed: true,
                at: Box::new(move |t| P2::new(cx + r * (t * TAU).jcos(), cy + r * (t * TAU).jsin())),
                cuts: exact_cuts(e, b),
                piece: Box::new(move |a, bb| {
                    Some(with_geo(e, Geo::Arc(Arc { cx, cy, r, a0: norm_angle(a * TAU), a1: norm_angle(bb * TAU) })))
                }),
            })
        }
        Geo::Poly(pl) => {
            if pl.pts.len() < 2 {
                return None;
            }
            let n = pl.pts.len();
            let max = if pl.is_closed() { n as f64 } else { n as f64 - 1.0 };
            let closed = pl.is_closed();
            let pts = pl.pts.clone();
            let at = move |t: f64| {
                let mut u = if closed { ((t % max) + max) % max } else { t };
                let i = js::min(max - 1.0, u.floor());
                u -= i;
                let iu = if i >= 0.0 { i as usize } else { 0 };
                let (Some(p), Some(q)) = (pts.get(iu), pts.get((iu + 1) % n)) else { return P2::new(f64::NAN, f64::NAN) };
                if p.bulge().abs() <= 1e-12 || dist(p.p(), q.p()) <= 1e-12 {
                    return P2::new(lerp(p.x, q.x, u), lerp(p.y, q.y, u));
                }
                let arc = bulge_arc(p.p(), q.p(), p.bulge());
                prim_point(&arc, if arc.rev() { 1.0 - u } else { u })
            };
            Some(Curve { max, closed, at: Box::new(at), cuts: exact_cuts(e, b), piece: Box::new(move |a, bb| poly_piece(e, a, bb)) })
        }
        Geo::Ellipse(el) => {
            let closed = el.t1 - el.t0 >= TAU - 1e-9;
            let (t0, t1) = if closed { (0.0, TAU) } else { arc_range(el.t0, el.t1) };
            let ma = js::hypot(el.mx, el.my);
            let mi = ma * el.ratio;
            let (c, s) = (el.mx / ma, el.my / ma);
            let (cx, cy) = (el.cx, el.cy);
            let at = move |u: f64| {
                let t = t0 + (t1 - t0) * u;
                let (x, y) = (ma * t.jcos(), mi * t.jsin());
                P2::new(cx + x * c - y * s, cy + x * s + y * c)
            };
            let us: Vec<f64> = (0..1441).map(|i| f64::from(i) / 1440.0).collect();
            let cuts = sampled_cuts(&at, &us, b);
            let base = el.clone();
            Some(Curve {
                max: 1.0,
                closed,
                at: Box::new(at),
                cuts,
                piece: Box::new(move |a, bb| {
                    let mut x = base.clone();
                    x.t0 = norm_angle(t0 + (t1 - t0) * a);
                    x.t1 = norm_angle(t0 + (t1 - t0) * bb);
                    Some(with_geo(e, Geo::Ellipse(x)))
                }),
            })
        }
        _ if e.typ() == "spline" => {
            let o = e.to_obj();
            if !spline::valid(&o) {
                return None;
            }
            let (lo, hi) = spline::domain(&o);
            let degree = o.get("degree").and_then(Value::as_f64)? as usize;
            let knots = arr_f(&o, "knots");
            let nctrl = o.get("ctrl").and_then(Value::as_array).map_or(0, Vec::len);
            let mut spans: Vec<(f64, f64)> = Vec::new();
            for i in degree..nctrl {
                if let (Some(k0), Some(k1)) = (knots.get(i), knots.get(i + 1))
                    && k1 > k0
                {
                    spans.push((k0 - lo, k1 - lo));
                }
            }
            let per = js::max(32.0, js::min(512.0, (20000.0 / (if spans.is_empty() { 1.0 } else { spans.len() as f64 })).ceil()));
            let mut us = vec![0.0];
            for (a, bb) in &spans {
                let mut i = 1.0;
                while i <= per {
                    us.push(a + (bb - a) * (i / per));
                    i += 1.0;
                }
            }
            let o2 = o.clone();
            let at = move |u: f64| spline::point_at(&o2, lo + u);
            let max = hi - lo;
            let closed = js::truthy(o.get("closed"));
            let cuts = sampled_cuts(&at, &us, b);
            Some(Curve {
                max,
                closed,
                at: Box::new(at),
                cuts,
                piece: Box::new(move |a, bb| {
                    let res = if bb <= max + max * 1e-12 {
                        spline_piece(&o, lo + a, lo + js::min(bb, max))
                    } else {
                        let x = spline_piece(&o, lo + a, hi);
                        let y = spline_piece(&o, lo, lo + bb - max);
                        match (&x, &y) {
                            (Some(x), Some(y)) => join_splines(x, y),
                            _ => x.or(y),
                        }
                    };
                    res.map(|r| Entity::from_value(&Value::Object(r)))
                }),
            })
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Hatches (hatch-assoc.js: linkOf / isLinked / unlinkHatch, the part this needs)

const LINK: &str = "CADCRAFT_HATCH";

/// `linkOf(e)` truthiness: a hatch whose CADCRAFT_HATCH data parses (the link itself is not needed here).
fn has_link(e: &Entity) -> bool {
    if e.typ() != "hatch" {
        return false;
    }
    let Some(x) = e.extra.get("xd").and_then(Value::as_object).and_then(|x| x.get(LINK)).and_then(Value::as_array) else { return false };
    let mut text = String::new();
    for r in x {
        match r {
            Value::Null => return false,
            Value::Array(a) => text.push_str(&a.get(1).map_or_else(|| "undefined".to_string(), js::to_js_string)),
            Value::String(s) => text.push_str(&s.chars().nth(1).map_or_else(|| "undefined".to_string(), |c| c.to_string())),
            Value::Object(o) => text.push_str(&o.get("1").map_or_else(|| "undefined".to_string(), js::to_js_string)),
            _ => text.push_str("undefined"),
        }
    }
    matches!(serde_json::from_str::<Value>(&text), Ok(v) if !v.is_null())
}

/// `isLinked(e)`: `!!e.assoc && !!linkOf(e)`.
pub fn is_linked(e: &Entity) -> bool {
    js::truthy(e.get("assoc")) && has_link(e)
}

/// `unlinkHatch(e)`: the hatch with its link data and `assoc` taken away.
pub fn unlink_hatch(e: &Entity) -> Entity {
    let mut o = e.clone();
    if let Some(Value::Object(xd)) = o.extra.get("xd").cloned() {
        let mut xd = xd;
        xd.remove(LINK);
        if xd.is_empty() {
            o.extra.remove("xd");
        } else {
            o.extra.insert("xd".into(), Value::Object(xd));
        }
    }
    o.extra.remove("assoc");
    o
}

fn poly_ent(pts: Vec<Vertex>) -> Entity {
    Entity::new(Geo::Poly(Poly { pts, closed: Some(true) }))
}
fn poly_pts(e: &Entity) -> Vec<Vertex> {
    match &e.geo {
        Geo::Poly(p) => p.pts.clone(),
        _ => Vec::new(),
    }
}

/// What a cut of one object came to.
#[derive(Clone, Debug)]
pub enum CutResult {
    Same { whole: bool },
    Skip,
    Gone { gone: Vec<Entity>, whole: bool },
    Cut { pieces: Vec<Entity>, gone: Vec<Entity>, untied: bool },
}

impl CutResult {
    pub fn state(&self) -> &'static str {
        match self {
            CutResult::Same { .. } => "same",
            CutResult::Skip => "skip",
            CutResult::Gone { .. } => "gone",
            CutResult::Cut { .. } => "cut",
        }
    }
    /// As the JavaScript's result object.
    pub fn to_value(&self) -> Value {
        let list = |v: &[Entity]| Value::Array(v.iter().map(Entity::to_value).collect());
        let mut m = Obj::new();
        m.insert("state".into(), Value::from(self.state()));
        match self {
            CutResult::Same { whole } => {
                if *whole {
                    m.insert("whole".into(), Value::Bool(true));
                }
            }
            CutResult::Skip => {}
            CutResult::Gone { gone, whole } => {
                m.insert("gone".into(), list(gone));
                if *whole {
                    m.insert("whole".into(), Value::Bool(true));
                }
            }
            CutResult::Cut { pieces, gone, untied } => {
                m.insert("pieces".into(), list(pieces));
                m.insert("gone".into(), list(gone));
                if *untied {
                    m.insert("untied".into(), Value::Bool(true));
                }
            }
        }
        Value::Object(m)
    }
}

fn cut_hatch(e: &Entity, b: &Boundary, keep: &str) -> CutResult {
    let Geo::Hatch(h) = &e.geo else { return CutResult::Skip };
    let loops: Vec<Vec<P2>> = h
        .loops
        .iter()
        .map(|l| {
            let mut pts: Vec<P2> = l.chunks_exact(2).filter_map(|c| Some(P2::new(*c.first()?, *c.get(1)?))).collect();
            while pts.len() > 1 {
                match (pts.first(), pts.last()) {
                    (Some(a), Some(z)) if dist(*a, *z) <= b.tol => {
                        pts.pop();
                    }
                    _ => break,
                }
            }
            pts
        })
        .filter(|pts| pts.len() >= 3)
        .collect();
    if loops.is_empty() {
        return CutResult::Skip;
    }
    let inside_hatch = |p: P2| loops.iter().fold(false, |v, l| if inside_poly(p, l) { !v } else { v });
    // does the boundary touch the hatch's area at all?
    let mut crosses = b.pts.iter().any(|p| inside_hatch(p.p()));
    let mut sides: HashSet<bool> = HashSet::new();
    for l in &loops {
        let n = l.len();
        let mut i = 0;
        while i < n && !crosses {
            if let (Some(a), Some(c)) = (l.get(i), l.get((i + 1) % n)) {
                let seg = Prim::l(a.x, a.y, c.x, c.y);
                if b.prims.iter().any(|q| !intersect(&seg, q, false, false).is_empty()) {
                    crosses = true;
                } else if !on_boundary(b, *a, b.tol) {
                    sides.insert(inside_boundary(b, *a));
                }
            }
            i += 1;
        }
    }
    if !crosses && sides.len() < 2 {
        let here = if sides.contains(&false) { "out" } else { "in" };
        return if here == keep { CutResult::Same { whole: false } } else { CutResult::Gone { gone: vec![e.clone()], whole: false } };
    }
    let as_loops = |ls: &[Vec<P2>]| -> Vec<Entity> {
        ls.iter().map(|pts| poly_ent(pts.iter().map(|p| Vertex::new(p.x, p.y, 0.0)).collect())).collect()
    };
    let src = as_loops(&loops);
    let rl = match region_boolean(if keep == "in" { "intersect" } else { "subtract" }, &src, std::slice::from_ref(&b.poly)) {
        Ok(l) => l,
        Err("apart" | "nothing") => return CutResult::Gone { gone: vec![e.clone()], whole: false },
        Err(_) => return CutResult::Skip,
    };
    let flat = |poly: &Entity| -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        let pts = poly_pts(poly);
        for q in poly_prims(&pts, true) {
            if q.is_l() {
                out.push(q.x1);
                out.push(q.y1);
                continue;
            }
            let n = js::max(2.0, (256.0 * (q.a1 - q.a0) / TAU).ceil());
            let mut i = 0.0;
            while i < n {
                let t = i / n;
                let p = prim_point(&q, if q.rev() { 1.0 - t } else { t });
                out.push(p.x);
                out.push(p.y);
                i += 1.0;
            }
        }
        if let (Some(a), Some(c)) = (out.first().copied(), out.get(1).copied()) {
            out.push(a);
            out.push(c);
        }
        out
    };
    let cut_loops: Vec<Vec<f64>> = rl.iter().filter(|l| poly_pts(l).len() >= 2).map(&flat).filter(|l| l.len() >= 8).collect();
    if cut_loops.is_empty() {
        return CutResult::Gone { gone: vec![e.clone()], whole: false };
    }
    let linked = is_linked(e) || js::truthy(e.get("assoc"));
    let mut piece = if linked { unlink_hatch(e) } else { e.clone() };
    if let Geo::Hatch(ph) = &mut piece.geo {
        ph.loops = cut_loops;
    }
    // what goes, for the preview: the outline of the other part
    let gone: Vec<Entity> = match region_boolean(if keep == "in" { "subtract" } else { "intersect" }, &src, std::slice::from_ref(&b.poly)) {
        Ok(o) => o.iter().map(|l| poly_ent(poly_pts(l))).collect(),
        Err(_) => Vec::new(),
    };
    CutResult::Cut { pieces: vec![piece], gone, untied: linked }
}

// ---------------------------------------------------------------------------
// Regions (the REGION command's result: closed polylines in one named group) are cut as areas, holes kept

/// What cutting one region came to.
#[derive(Clone, Debug)]
pub enum RegionCut {
    Same,
    Skip,
    Gone { gone: Vec<Entity> },
    Cut { loops: Vec<Vec<Vertex>>, gone: Vec<Entity> },
}

impl RegionCut {
    pub fn state(&self) -> &'static str {
        match self {
            RegionCut::Same => "same",
            RegionCut::Skip => "skip",
            RegionCut::Gone { .. } => "gone",
            RegionCut::Cut { .. } => "cut",
        }
    }
    pub fn to_value(&self) -> Value {
        let list = |v: &[Entity]| Value::Array(v.iter().map(Entity::to_value).collect());
        let mut m = Obj::new();
        m.insert("state".into(), Value::from(self.state()));
        match self {
            RegionCut::Gone { gone } => {
                m.insert("gone".into(), list(gone));
            }
            RegionCut::Cut { loops, gone } => {
                m.insert(
                    "loops".into(),
                    Value::Array(loops.iter().map(|l| Value::Array(l.iter().map(Vertex::to_value).collect())).collect()),
                );
                m.insert("gone".into(), list(gone));
            }
            _ => {}
        }
        Value::Object(m)
    }
}

/// `members` = every loop of one region.
pub fn cut_region(members: &[Entity], b: &Boundary, keep: &str) -> RegionCut {
    let loops: Vec<Vec<Vertex>> = members.iter().map(poly_pts).collect();
    let bounds: Vec<Result<Boundary, &'static str>> = loops.iter().map(|l| boundary_from_points(l)).collect();
    if bounds.iter().any(Result::is_err) {
        return RegionCut::Skip;
    }
    let bs: Vec<&Boundary> = bounds.iter().filter_map(|r| r.as_ref().ok()).collect();
    let inside_region = |p: P2| bs.iter().fold(false, |v, bb| if inside_boundary(bb, p) { !v } else { v });
    let mut crosses = b.pts.iter().any(|p| inside_region(p.p()) && !bs.iter().any(|bb| on_boundary(bb, p.p(), bb.tol)));
    let mut sides: HashSet<bool> = HashSet::new();
    for l in &loops {
        for s in poly_prims(l, true) {
            if crosses {
                break;
            }
            for t in [0.0, 0.25, 0.5, 0.75] {
                let p = prim_point(&s, t);
                if !on_boundary(b, p, b.tol * 10.0) {
                    sides.insert(inside_boundary(b, p));
                }
            }
            if b.prims.iter().any(|q| !intersect(&s, q, false, false).is_empty()) {
                crosses = true;
            }
        }
    }
    if !crosses && sides.len() == 1 {
        return if sides.contains(&(keep == "in")) { RegionCut::Same } else { RegionCut::Gone { gone: members.to_vec() } };
    }
    let polys: Vec<Entity> = loops.iter().map(|l| poly_ent(l.clone())).collect();
    let r = match region_boolean(if keep == "in" { "intersect" } else { "subtract" }, &polys, std::slice::from_ref(&b.poly)) {
        Ok(r) => r,
        Err("apart" | "nothing") => return RegionCut::Gone { gone: members.to_vec() },
        Err(_) => return RegionCut::Skip,
    };
    let gone = match region_boolean(if keep == "in" { "subtract" } else { "intersect" }, &polys, std::slice::from_ref(&b.poly)) {
        Ok(o) => o.iter().map(|l| poly_ent(poly_pts(l))).collect(),
        Err(_) => Vec::new(),
    };
    RegionCut::Cut { loops: r.iter().map(poly_pts).collect(), gone }
}

// ---------------------------------------------------------------------------
// The plan

/// `refPoint(e, blocks)`: where a whole-kept object is: its x, y, else its first point, else the middle of its bounds.
pub fn ref_point(e: &Entity, blocks: Option<&Blocks>) -> Option<P2> {
    let o = e.to_obj();
    let fin = |k: &str| js::finite(o.get(k));
    if let (Some(x), Some(y)) = (fin("x"), fin("y")) {
        return Some(P2::new(x, y));
    }
    let pt_in = |v: Option<&Value>| -> Option<P2> {
        let v = v?.as_object()?;
        Some(P2::new(js::finite(v.get("x"))?, js::finite(v.get("y"))?))
    };
    for k in ["p1", "c", "center", "p"] {
        if let Some(p) = pt_in(o.get(k)) {
            return Some(p);
        }
    }
    if let Some(p) = pt_in(o.get("pts").and_then(Value::as_array).and_then(|a| a.first())) {
        return Some(p);
    }
    let bb = entity_bounds(e, blocks);
    valid_bounds(&bb).then(|| P2::new((bb.min_x + bb.max_x) / 2.0, (bb.min_y + bb.max_y) / 2.0))
}

/// Cut one object at the boundary, keeping `keep` ('in' | 'out').
pub fn cut_entity(e: &Entity, b: &Boundary, keep: &str, blocks: Option<&Blocks>) -> CutResult {
    if WHOLE.contains(&e.typ()) {
        let Some(p) = ref_point(e, blocks) else { return CutResult::Skip };
        return if inside_boundary(b, p) == (keep == "in") {
            CutResult::Same { whole: true }
        } else {
            CutResult::Gone { gone: vec![e.clone()], whole: true }
        };
    }
    if e.typ() == "hatch" {
        return cut_hatch(e, b, keep);
    }
    if js::truthy(e.get("ext")) {
        return CutResult::Skip; // an add-on's or another program's own object: never taken apart
    }
    let Some(c) = curve_of(e, b) else { return CutResult::Skip };
    match runs(&c, b, keep) {
        Runs::Uniform(true) => CutResult::Same { whole: false },
        Runs::Uniform(false) => CutResult::Gone { gone: vec![e.clone()], whole: false },
        Runs::Parts { kept, gone } => {
            let make = |list: &[(f64, f64)]| -> Vec<Entity> { list.iter().filter_map(|(a, bb)| (c.piece)(*a, *bb)).collect() };
            let pieces = make(&kept);
            if pieces.is_empty() {
                CutResult::Gone { gone: vec![e.clone()], whole: false }
            } else {
                CutResult::Cut { pieces, gone: make(&gone), untied: false }
            }
        }
    }
}

/// What the plan holds for one object (or one region).
#[derive(Clone, Debug)]
pub enum PlanResult {
    Cut(CutResult),
    Region(RegionCut),
}
#[derive(Clone, Debug)]
pub struct PlanItem {
    pub e: Entity,
    pub members: Option<Vec<Entity>>,
    pub r: PlanResult,
}
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub cut: usize,
    pub erased: usize,
    pub whole_kept: usize,
    pub whole_erased: usize,
    pub untied: usize,
    pub skipped: usize,
    pub regions: usize,
}

impl Plan {
    /// As the JavaScript's plan object.
    pub fn to_value(&self) -> Value {
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|it| {
                let mut m = Obj::new();
                m.insert("e".into(), it.e.to_value());
                if let Some(ms) = &it.members {
                    m.insert("members".into(), Value::Array(ms.iter().map(Entity::to_value).collect()));
                }
                m.insert(
                    "r".into(),
                    match &it.r {
                        PlanResult::Cut(c) => c.to_value(),
                        PlanResult::Region(r) => r.to_value(),
                    },
                );
                Value::Object(m)
            })
            .collect();
        json!({"items": items, "cut": self.cut, "erased": self.erased, "wholeKept": self.whole_kept, "wholeErased": self.whole_erased,
               "untied": self.untied, "skipped": self.skipped, "regions": self.regions})
    }
}

pub fn plan_cut(entities: &[Entity], b: &Boundary, keep: &str, blocks: Option<&Blocks>) -> Plan {
    let mut out = Plan::default();
    let mut regions: Vec<(String, Vec<Entity>)> = Vec::new();
    for e in entities {
        if let Some(k) = region_key(e) {
            match regions.iter_mut().find(|(n, _)| *n == k) {
                Some((_, v)) => v.push(e.clone()),
                None => regions.push((k, vec![e.clone()])),
            }
        }
    }
    for (_, members) in &regions {
        let r = cut_region(members, b, keep);
        match &r {
            RegionCut::Skip => out.skipped += members.len(),
            RegionCut::Gone { .. } => out.erased += members.len(),
            RegionCut::Cut { .. } => out.regions += 1,
            RegionCut::Same => {}
        }
        if let Some(first) = members.first() {
            out.items.push(PlanItem { e: first.clone(), members: Some(members.clone()), r: PlanResult::Region(r) });
        }
    }
    for e in entities {
        if region_key(e).is_some() {
            continue;
        }
        let r = cut_entity(e, b, keep, blocks);
        match &r {
            CutResult::Skip => out.skipped += 1,
            CutResult::Same { whole: true } => out.whole_kept += 1,
            CutResult::Gone { whole: true, .. } => out.whole_erased += 1,
            CutResult::Gone { .. } => out.erased += 1,
            CutResult::Cut { untied, .. } => {
                out.cut += 1;
                if *untied {
                    out.untied += 1;
                }
            }
            CutResult::Same { .. } => {}
        }
        out.items.push(PlanItem { e: e.clone(), members: None, r: PlanResult::Cut(r) });
    }
    out
}

// ---------------------------------------------------------------------------
// 3D: the boundary pushed straight through along d

pub type V3 = [f64; 3];
fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit3(a: V3) -> V3 {
    let l = hypot3(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn hypot3(a: V3) -> f64 {
    crate::jsmath::hypot3(a[0], a[1], a[2])
}

/// The ring seen along d.
#[derive(Clone, Debug)]
pub struct AcrossView {
    pub u: V3,
    pub v: V3,
    pub flat: Vec<P2>,
    pub area: f64,
}

/// Two axes across d, and the ring seen along it (None when the boundary is seen edge-on).
pub fn across_view(ring: &[V3], d: V3) -> Option<AcrossView> {
    let u = unit3(cross3(if d[2].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] }, d));
    let v = cross3(d, u);
    let flat: Vec<P2> = ring.iter().map(|p| P2::new(dot3(*p, u), dot3(*p, v))).collect();
    let mut per = 0.0;
    for (i, a) in flat.iter().enumerate() {
        if let Some(b) = flat.get((i + 1) % flat.len()) {
            per += dist(*a, *b);
        }
    }
    let area = signed_area(&flat);
    (area.abs() > per * per * 1e-6).then_some(AcrossView { u, v, flat, area })
}

/// The faces of the closed prism, outward.
pub fn prism_polys(ring: &[V3], d: V3, half: f64) -> Option<Vec<Vec<V3>>> {
    let f = across_view(ring, d)?;
    let r: Vec<V3> = if f.area > 0.0 { ring.to_vec() } else { ring.iter().rev().copied().collect() };
    let r0 = *r.first()?;
    let hi: Vec<V3> = r.iter().map(|p| [p[0] + d[0] * half, p[1] + d[1] * half, p[2] + d[2] * half]).collect();
    let lo: Vec<V3> = r.iter().map(|p| [p[0] - d[0] * half, p[1] - d[1] * half, p[2] - d[2] * half]).collect();
    // the cap corners: all in one plane across d, so each cap is flat even when the ring's points are not
    let level = |p: V3, h: f64| {
        let k = h - dot3(sub3(p, r0), d);
        [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k]
    };
    let top: Vec<V3> = hi.iter().map(|p| level(*p, half)).collect();
    let bot: Vec<V3> = lo.iter().map(|p| level(*p, -half)).collect();
    let mut faces: Vec<Vec<V3>> = vec![top.clone(), bot.iter().rev().copied().collect()];
    for i in 0..r.len() {
        let j = (i + 1) % r.len();
        faces.push(vec![*bot.get(i)?, *bot.get(j)?, *top.get(j)?, *top.get(i)?]);
    }
    Some(faces)
}

/// 'in' | 'out' | 'cross': where triangles lie against the boundary prism.
pub fn prism_relation(tris: &[[V3; 3]], ring: &[V3], d: V3) -> &'static str {
    let Some(f) = across_view(ring, d) else { return "cross" };
    let (u, v, flat) = (f.u, f.v, f.flat);
    let at = |p: V3| P2::new(dot3(p, u), dot3(p, v));
    let mut size = 0.0;
    let f0 = flat.first().copied().unwrap_or(P2::new(0.0, 0.0));
    for p in &flat {
        size = js::max(js::max(size, (p.x - f0.x).abs()), (p.y - f0.y).abs());
    }
    let tol = size * 1e-7;
    let nf = flat.len();
    let near = |p: P2| {
        flat.iter().enumerate().any(|(i, a)| match flat.get((i + 1) % nf) {
            Some(b) => dist_to_prim(&Prim::l(a.x, a.y, b.x, b.y), p) <= tol,
            None => false,
        })
    };
    let (mut saw_in, mut saw_out) = (false, false);
    for t in tris {
        let q: Vec<P2> = t.iter().map(|p| at(*p)).collect();
        let g = |i: usize| q.get(i).copied().unwrap_or(P2::new(f64::NAN, f64::NAN));
        let mut note = |p: P2| {
            if near(p) {
                return;
            }
            if inside_poly(p, &flat) {
                saw_in = true;
            } else {
                saw_out = true;
            }
        };
        for i in 0..3 {
            for j in 0..nf {
                if let (Some(a), Some(c)) = (flat.get(j), flat.get((j + 1) % nf))
                    && seg_cross(g(i), g((i + 1) % 3), *a, *c)
                {
                    return "cross";
                }
            }
            note(g(i));
            note(P2::new((g(i).x + g((i + 1) % 3).x) / 2.0, (g(i).y + g((i + 1) % 3).y) / 2.0));
        }
        note(P2::new((g(0).x + g(1).x + g(2).x) / 3.0, (g(0).y + g(1).y + g(2).y) / 3.0));
        if signed_area(&q).abs() > size * size * 1e-12 && flat.iter().any(|p| !near(*p) && inside_poly(*p, &q)) {
            return "cross";
        }
        if saw_in && saw_out {
            return "cross";
        }
    }
    if saw_out { "out" } else { "in" }
}

/// A flat convex polygon split by the plane n·p = c → (the part with n·p ≥ c, the part below).
fn split_poly(poly: &[V3], n: V3, c: f64, eps: f64) -> (Option<Vec<V3>>, Option<Vec<V3>>) {
    let s: Vec<f64> = poly.iter().map(|p| dot3(n, *p) - c).collect();
    if s.iter().all(|x| *x >= -eps) {
        return (Some(poly.to_vec()), None);
    }
    if s.iter().all(|x| *x <= eps) {
        return (None, Some(poly.to_vec()));
    }
    let (mut front, mut back): (Vec<V3>, Vec<V3>) = (Vec::new(), Vec::new());
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        let (Some(p), Some(q), Some(si), Some(sj)) = (poly.get(i), poly.get(j), s.get(i), s.get(j)) else { continue };
        if *si >= -eps {
            front.push(*p);
        }
        if *si <= eps {
            back.push(*p);
        }
        if (*si > eps && *sj < -eps) || (*si < -eps && *sj > eps) {
            let t = si / (si - sj);
            let x = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
            front.push(x);
            back.push(x);
        }
    }
    (if front.len() >= 3 { Some(front) } else { None }, if back.len() >= 3 { Some(back) } else { None })
}

/// The triangles inside (`keep` 'in') or outside the prism of the boundary pushed along d (open where cut).
pub fn clip_tris_by_prism(tris: &[[V3; 3]], ring: &[V3], d: V3, keep: &str) -> Vec<[V3; 3]> {
    let Some(f) = across_view(ring, d) else { return Vec::new() };
    let (r, flat): (Vec<V3>, Vec<P2>) = if f.area > 0.0 {
        (ring.to_vec(), f.flat.clone())
    } else {
        (ring.iter().rev().copied().collect(), f.flat.iter().rev().copied().collect())
    };
    let data: Vec<f64> = flat.iter().flat_map(|p| [p.x, p.y]).collect();
    let idx = earcut(&data, &[]);
    let mut size = 0.0;
    let f0 = flat.first().copied().unwrap_or(P2::new(0.0, 0.0));
    for p in &flat {
        size = js::max(js::max(size, (p.x - f0.x).abs()), (p.y - f0.y).abs());
    }
    let eps = size * 1e-9;
    // one convex piece of the prism per ear: three planes that hold the direction d, normals pointing in
    let mut ears: Vec<Vec<(V3, f64)>> = Vec::new();
    for c in idx.chunks_exact(3) {
        let (Some(&i0), Some(&i1), Some(&i2)) = (c.first(), c.get(1), c.get(2)) else { continue };
        let (Some(r0), Some(r1), Some(r2)) = (r.get(i0), r.get(i1), r.get(i2)) else { continue };
        let (Some(f0p), Some(f1p), Some(f2p)) = (flat.get(i0), flat.get(i1), flat.get(i2)) else { continue };
        let mut tri = [*r0, *r1, *r2];
        let a = signed_area(&[*f0p, *f1p, *f2p]);
        if a.abs() <= size * size * 1e-14 {
            continue;
        }
        if a < 0.0 {
            tri = [tri[0], tri[2], tri[1]];
        }
        ears.push(
            [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])]
                .iter()
                .map(|(p, q)| {
                    let n = unit3(cross3(d, sub3(*q, *p)));
                    (n, dot3(n, *p))
                })
                .collect(),
        );
    }
    let mut out: Vec<[V3; 3]> = Vec::new();
    let emit = |out: &mut Vec<[V3; 3]>, poly: &[V3]| {
        for i in 1..poly.len().saturating_sub(1) {
            let (Some(p0), Some(pi), Some(pn)) = (poly.first(), poly.get(i), poly.get(i + 1)) else { continue };
            let c = cross3(sub3(*pi, *p0), sub3(*pn, *p0));
            if hypot3(c) > eps * eps {
                out.push([*p0, *pi, *pn]);
            }
        }
    };
    for t in tris {
        let mut rest: Vec<Vec<V3>> = vec![t.to_vec()];
        for ear in &ears {
            let mut next: Vec<Vec<V3>> = Vec::new();
            for poly0 in &rest {
                let mut poly = Some(poly0.clone());
                let mut outside: Vec<Vec<V3>> = Vec::new();
                for (n, c) in ear {
                    let Some(p) = &poly else { break };
                    let (front, back) = split_poly(p, *n, *c, eps);
                    if let Some(bk) = back {
                        outside.push(bk);
                    }
                    poly = front;
                    if poly.is_none() {
                        break;
                    }
                }
                if let Some(p) = &poly
                    && keep == "in"
                {
                    emit(&mut out, p);
                }
                next.extend(outside);
            }
            rest = next;
        }
        if keep == "out" {
            for poly in &rest {
                emit(&mut out, poly);
            }
        }
    }
    out
}
