//! wrap-outline.js (CadCraft 0.17.0): the engine of WRAPOUTLINE: closed polylines drawn round picked objects, or in the gaps
//! between them. Pure.
//!
//! [`outlines`] `(entities, mode, dist, blocks)`:
//! - `tight`: the outside outline of each group of objects that close something (arcs stay arcs)
//! - `gaps`: every enclosed area whose edge is made of pieces of two or more objects
//! - `distance`: round everything that lies within `dist` of an object, one outline per group, round corners
//! - `hull`: the one convex outline round every line end and curve
//!
//! Text, points, hatches, dimensions, leaders and viewports are never outlined (as in BOUNDARY). The polylines come back as the JSON
//! `{ type: "poly", closed: true, pts: [{ x, y, b }] }`.

use std::collections::HashMap;

use cc_cad::entity::{Entity, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Value, json};

use crate::draft_small::{circles_of, loop_to_poly};
use crate::geom::{Blocks, Prim, TAU, intersect, m_translate, poly_prims, prim_point, prims};
use crate::hatch::BoundaryError;
use crate::hatch::planar_graph;
use crate::jsmath::JsMath;
use crate::region2d::{Link, chain_to_poly, inside_edges};
use crate::tx::tx_entity;

pub const MODES: [&str; 4] = ["tight", "gaps", "distance", "hull"];
/// Lines and half circles the outline is cut from.
pub const MAX_DIST_EDGES: usize = 6000;
const MAX_DIST_PIECES: usize = 6000;
/// Arcs and circles: a point at least this often (the hull is within 0.01 % of the radius).
const HULL_STEP: f64 = TAU / 256.0;
const SKIP: [&str; 6] = ["text", "point", "hatch", "dim", "mleader", "viewport"];

/// Why no outline: `{ error: 'large' | 'dist' | 'flat' | 'failed' | 'empty' }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapError {
    Large,
    Dist,
    Flat,
    Failed,
    Empty,
}
impl WrapError {
    pub fn code(self) -> &'static str {
        match self {
            WrapError::Large => "large",
            WrapError::Dist => "dist",
            WrapError::Flat => "flat",
            WrapError::Failed => "failed",
            WrapError::Empty => "empty",
        }
    }
}

/// `{ polys, nothing }`: the outlines and the number of objects that are in none.
#[derive(Clone, Debug, PartialEq)]
pub struct Outlines {
    pub polys: Vec<Value>,
    pub nothing: usize,
}

fn skipped(e: &Entity) -> bool {
    SKIP.contains(&e.typ())
}

/// The pieces of one object that can bound an outline: no text boxes; `endless` keeps construction lines and rays.
pub fn pieces_of(e: &Entity, blocks: Option<&Blocks>, endless: bool) -> Vec<Prim> {
    if skipped(e) {
        return Vec::new();
    }
    prims(e, blocks).into_iter().filter(|p| !p.boxed && (endless || !p.inf)).collect()
}

/// A point near the objects: the work is done round it, so drawings far from 0,0 keep their precision.
fn origin_of(entities: &[Entity], blocks: Option<&Blocks>) -> P2 {
    for e in entities {
        if let Some(p) = pieces_of(e, blocks, false).first() {
            return if p.is_l() { P2::new(js::round(p.x1), js::round(p.y1)) } else { P2::new(js::round(p.cx), js::round(p.cy)) };
        }
    }
    P2::new(0.0, 0.0)
}

fn in_ring(q: P2, ring: &[P2]) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (Some(a), Some(b)) = (ring.get(i), ring.get(j)) else { break };
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// A stable merge sort that takes the comparator the way `Array.prototype.sort` does (never panics on an inconsistent one).
fn sort_js<T: Clone>(v: &mut [T], cmp: &dyn Fn(&T, &T) -> f64) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let mid = n / 2;
    let (mut l, mut r) = (v.get(..mid).map(<[T]>::to_vec).unwrap_or_default(), v.get(mid..).map(<[T]>::to_vec).unwrap_or_default());
    sort_js(&mut l, cmp);
    sort_js(&mut r, cmp);
    let (mut i, mut j) = (0, 0);
    for slot in v.iter_mut() {
        let take_right = match (l.get(i), r.get(j)) {
            (Some(a), Some(b)) => cmp(a, b) > 0.0,
            (None, Some(_)) => true,
            _ => false,
        };
        let src = if take_right {
            j += 1;
            r.get(j - 1)
        } else {
            i += 1;
            l.get(i - 1)
        };
        if let Some(x) = src {
            *slot = x.clone();
        }
    }
}

/// `outlines(entities, { mode, dist, blocks })`.
pub fn outlines(entities: &[Entity], mode: &str, dist: f64, blocks: Option<&Blocks>) -> Result<Outlines, WrapError> {
    if mode == "distance" && !(dist > 0.0 && dist.is_finite()) {
        return Err(WrapError::Dist);
    }
    let o = origin_of(entities, blocks);
    let m = m_translate(-o.x, -o.y);
    let local: Vec<Entity> = entities.iter().map(|e| if skipped(e) { e.clone() } else { tx_entity(e, &m) }).collect();
    let r = match mode {
        "distance" => around(&local, dist, blocks)?,
        "hull" => hull(&local, blocks)?,
        _ => traced(&local, mode == "gaps", blocks)?,
    };
    let polys = r
        .polys
        .iter()
        .map(|p| {
            let pts: Vec<Value> = p
                .get("pts")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|v| {
                            let x = js::to_number_opt(v.get("x"));
                            let y = js::to_number_opt(v.get("y"));
                            let b = v.get("b").filter(|b| js::truthy(Some(b))).map_or(0.0, js::to_number);
                            json!({"x": x + o.x, "y": y + o.y, "b": b})
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({"type": "poly", "closed": true, "pts": pts})
        })
        .collect();
    Ok(Outlines { polys, nothing: r.nothing })
}

// ---------------------------------------------------------------------------
// Tight and Gaps: the faces of the graph BOUNDARY searches

fn traced(entities: &[Entity], gaps: bool, blocks: Option<&Blocks>) -> Result<Outlines, WrapError> {
    let refs: Vec<&Entity> = entities.iter().collect();
    let g = match planar_graph(&refs, blocks, None, true) {
        Ok(g) => g,
        Err(BoundaryError::Large) => return Err(WrapError::Large),
        Err(_) => return Ok(Outlines { polys: Vec::new(), nothing: entities.len() }),
    };
    let rings: Vec<Vec<P2>> = g.faces.iter().map(|f| g.ring_points(f)).collect();
    let faces: Vec<usize> = if gaps {
        (0..g.faces.len()).filter(|&i| g.faces.get(i).is_some_and(|f| f.area > 0.0 && f.owners.len() >= 2)).collect()
    } else {
        let outer: Vec<usize> = (0..g.faces.len()).filter(|&i| g.faces.get(i).is_some_and(|f| f.area < 0.0)).collect();
        outer
            .iter()
            .copied()
            .filter(|&f| {
                let (Some(fa), Some(fr)) = (g.faces.get(f), rings.get(f)) else { return false };
                !outer.iter().any(|&h| {
                    h != f
                        && g.faces.get(h).is_some_and(|ha| ha.area < fa.area)
                        && fr.first().is_some_and(|q| rings.get(h).is_some_and(|hr| in_ring(*q, hr)))
                })
            })
            .collect()
    };
    let mut ext = 1.0;
    for &f in &faces {
        for p in rings.get(f).map_or(&[][..], Vec::as_slice) {
            ext = js::max(js::max(ext, p.x.abs()), p.y.abs());
        }
    }
    let circles = circles_of(&refs, blocks);
    let polys: Vec<Value> = faces
        .iter()
        .filter_map(|&f| {
            let flat: Vec<f64> = rings.get(f)?.iter().flat_map(|p| [p.x, p.y]).collect();
            loop_to_poly(&flat, &circles, ext * 4e-6)
        })
        .collect();
    Ok(Outlines { polys, nothing: entities.len().saturating_sub(g.used.len()) })
}

// ---------------------------------------------------------------------------
// Distance: the outline is made of the points exactly `d` from the nearest object. Every object gives its two offset sides and a
// circle at each end; these are cut where they cross, the parts nearer than `d` to anything are thrown away and the rest is chained.
// Holes are dropped, so what is left goes round each group.

fn at(cx: f64, cy: f64, r: f64, a: f64) -> P2 {
    P2::new(cx + r * a.jcos(), cy + r * a.jsin())
}
fn sweep_of(p: &Prim) -> f64 {
    let s = ((p.a1 - p.a0) % TAU + TAU) % TAU;
    if p.full || s < 1e-12 { TAU } else { s }
}
fn ends(p: &Prim) -> [P2; 2] {
    if p.is_l() { [P2::new(p.x1, p.y1), P2::new(p.x2, p.y2)] } else { [at(p.cx, p.cy, p.r, p.a0), at(p.cx, p.cy, p.r, p.a0 + sweep_of(p))] }
}
/// Where q is along an arc piece: the angle past its start, 0 … 2π.
fn turn(p: &Prim, q: P2) -> f64 {
    (((q.y - p.cy).jatan2(q.x - p.cx) - p.a0) % TAU + TAU) % TAU
}
/// Parameter 0 … 1 of the point of p nearest q.
fn near_t(p: &Prim, q: P2) -> f64 {
    if p.is_l() {
        let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
        let l2 = dx * dx + dy * dy;
        return if l2 != 0.0 && !l2.is_nan() { js::max(0.0, js::min(1.0, ((q.x - p.x1) * dx + (q.y - p.y1) * dy) / l2)) } else { 0.0 };
    }
    let sw = sweep_of(p);
    let t = turn(p, q);
    if t <= sw {
        t / sw
    } else if t - sw < TAU - t {
        1.0
    } else {
        0.0
    }
}
fn point_at(p: &Prim, t: f64) -> P2 {
    if p.is_l() { P2::new(p.x1 + (p.x2 - p.x1) * t, p.y1 + (p.y2 - p.y1) * t) } else { at(p.cx, p.cy, p.r, p.a0 + (p.a1 - p.a0) * t) }
}
fn gap(p: &Prim, q: P2) -> f64 {
    let n = point_at(p, near_t(p, q));
    js::hypot(n.x - q.x, n.y - q.y)
}
fn part_of(p: &Prim, t0: f64, t1: f64) -> Prim {
    if p.is_l() {
        Prim::l(p.x1 + (p.x2 - p.x1) * t0, p.y1 + (p.y2 - p.y1) * t0, p.x1 + (p.x2 - p.x1) * t1, p.y1 + (p.y2 - p.y1) * t1)
    } else {
        Prim { a0: p.a0 + (p.a1 - p.a0) * t0, a1: p.a0 + (p.a1 - p.a0) * t1, ..*p }
    }
}
type BBox = [f64; 4];
fn box_of(p: &Prim, grow: f64) -> BBox {
    if p.is_l() {
        [js::min(p.x1, p.x2) - grow, js::min(p.y1, p.y2) - grow, js::max(p.x1, p.x2) + grow, js::max(p.y1, p.y2) + grow]
    } else {
        [p.cx - p.r - grow, p.cy - p.r - grow, p.cx + p.r + grow, p.cy + p.r + grow]
    }
}
fn meet(a: &BBox, b: &BBox) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}
/// For every box, the indexes of the boxes that meet it (a sweep along x).
fn neighbours(boxes: &[BBox]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    let x0 = |i: &usize| boxes.get(*i).map_or(f64::NAN, |b| b[0]);
    sort_js(&mut order, &|i, j| x0(i) - x0(j));
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); boxes.len()];
    for a in 0..order.len() {
        let Some(&i) = order.get(a) else { continue };
        let Some(bi) = boxes.get(i) else { continue };
        let mut b = a + 1;
        while let Some(&j) = order.get(b) {
            let Some(bj) = boxes.get(j) else { break };
            if !(bj[0] <= bi[2]) {
                break;
            }
            if meet(bi, bj) {
                if let Some(o) = out.get_mut(i) {
                    o.push(j);
                }
                if let Some(o) = out.get_mut(j) {
                    o.push(i);
                }
            }
            b += 1;
        }
    }
    out
}

/// A grid cell index (`Math.round` / `Math.floor` of a coordinate; NaN keeps one key of its own).
fn cell(v: f64) -> i64 {
    if v.is_nan() {
        return i64::MIN;
    }
    #[allow(clippy::cast_possible_truncation)]
    let i = v.clamp(-9.0e18, 9.0e18) as i64;
    i
}

/// `sides(source, d)`: the lines and arcs the outline at distance d can be made of.
pub fn sides(source: &[Prim], d: f64) -> Vec<Prim> {
    let mut out: Vec<Prim> = Vec::new();
    let mut caps: HashMap<(i64, i64), ()> = HashMap::new();
    let same = d * 1e-7;
    let mut circle_at = |out: &mut Vec<Prim>, x: f64, y: f64| {
        let (gx, gy) = (cell(js::round(x / same)), cell(js::round(y / same)));
        for i in -1i64..=1 {
            for j in -1i64..=1 {
                if caps.contains_key(&(gx.wrapping_add(i), gy.wrapping_add(j))) {
                    return;
                }
            }
        }
        caps.insert((gx, gy), ());
        out.push(Prim::a(x, y, d, 0.0, TAU));
    };
    for p in source {
        if p.is_l() {
            let l = js::hypot(p.x2 - p.x1, p.y2 - p.y1);
            if l > same {
                let nx = -(p.y2 - p.y1) / l * d;
                let ny = (p.x2 - p.x1) / l * d;
                out.push(Prim::l(p.x1 - nx, p.y1 - ny, p.x2 - nx, p.y2 - ny));
                out.push(Prim::l(p.x2 + nx, p.y2 + ny, p.x1 + nx, p.y1 + ny));
            }
        } else {
            let a1 = p.a0 + sweep_of(p);
            out.push(Prim::a(p.cx, p.cy, p.r + d, p.a0, a1));
            if p.r - d > same {
                out.push(Prim::a(p.cx, p.cy, p.r - d, p.a0, a1));
            }
            if sweep_of(p) >= TAU {
                continue;
            }
        }
        for e in ends(p) {
            circle_at(&mut out, e.x, e.y);
        }
    }
    out
}

/// The loops of points d away from the pieces in `source`; None when they do not close.
fn level_loops(source: &[Prim], d: f64) -> Option<Vec<Vec<Vertex>>> {
    let mut ext = d;
    for p in source {
        for v in box_of(p, 0.0) {
            ext = js::max(ext, v.abs());
        }
    }
    let eps = js::max(d * 1e-10, ext * 1e-12);
    let join = js::max(d * 1e-6, ext * 1e-9);
    let cand = sides(source, d);
    let cand_boxes: Vec<BBox> = cand.iter().map(|p| box_of(p, join)).collect();
    let near = neighbours(&cand_boxes);
    let src_boxes: Vec<BBox> = source.iter().map(|p| box_of(p, d)).collect();
    // the source pieces that can come within d of each candidate
    let all: Vec<BBox> = cand_boxes.iter().chain(src_boxes.iter()).copied().collect();
    let nc = cand.len();
    let reach: Vec<Vec<usize>> =
        neighbours(&all).into_iter().take(nc).map(|l| l.into_iter().filter(|&j| j >= nc).map(|j| j - nc).collect()).collect();
    let mut frags: Vec<Prim> = Vec::new();
    let mut seen: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
    for (i, c) in cand.iter().enumerate() {
        let full = !c.is_l() && c.a1 - c.a0 >= TAU - 1e-12;
        let mut ts: Vec<f64> = if full { vec![0.0, 0.5, 1.0] } else { vec![0.0, 1.0] };
        let cut = |ts: &mut Vec<f64>, x: P2| {
            let t = near_t(c, x);
            let y = point_at(c, t);
            if js::hypot(y.x - x.x, y.y - x.y) <= join {
                ts.push(t);
            }
        };
        for &j in near.get(i).map_or(&[][..], Vec::as_slice) {
            let Some(q) = cand.get(j) else { continue };
            for x in intersect(c, q, false, false) {
                cut(&mut ts, x);
            }
            for x in ends(q) {
                cut(&mut ts, x);
            }
        }
        sort_js(&mut ts, &|a, b| a - b);
        let len = if c.is_l() { js::hypot(c.x2 - c.x1, c.y2 - c.y1) } else { c.r * (c.a1 - c.a0) };
        let mut from = 0.0;
        for &t in &ts {
            if (t - from) * len <= join * 0.5 {
                continue;
            }
            let f = part_of(c, from, t);
            let m = point_at(c, (from + t) / 2.0);
            from = t;
            if reach.get(i).map_or(&[][..], Vec::as_slice).iter().any(|&k| source.get(k).is_some_and(|s| gap(s, m) < d - eps)) {
                continue;
            }
            // the same piece met twice (two objects lying along each other)
            let (gx, gy) = (cell((m.x / join).floor()), cell((m.y / join).floor()));
            let mut twice = false;
            'scan: for a in -1i64..=1 {
                for b in -1i64..=1 {
                    if let Some(l) = seen.get(&(gx.wrapping_add(a), gy.wrapping_add(b)))
                        && l.iter().any(|n| js::hypot(n.x - m.x, n.y - m.y) <= join)
                    {
                        twice = true;
                        break 'scan;
                    }
                }
            }
            if twice {
                continue;
            }
            seen.entry((gx, gy)).or_default().push(m);
            frags.push(f);
        }
    }
    // chain: each time on to the piece whose end is nearest
    let tips: Vec<[P2; 2]> = frags.iter().map(|f| ends(&Prim { full: false, ..*f })).collect();
    let cell_w = join * 4.0;
    let mut grid: HashMap<(i64, i64), Vec<(usize, usize)>> = HashMap::new();
    for (i, t) in tips.iter().enumerate() {
        for (e, q) in t.iter().enumerate() {
            grid.entry((cell((q.x / cell_w).floor()), cell((q.y / cell_w).floor()))).or_default().push((i, e));
        }
    }
    let mut used = vec![false; frags.len()];
    let mut loops: Vec<Vec<Vertex>> = Vec::new();
    for s in 0..frags.len() {
        if used.get(s).copied().unwrap_or(true) {
            continue;
        }
        if let Some(u) = used.get_mut(s) {
            *u = true;
        }
        let (Some(f0), Some(t0)) = (frags.get(s), tips.get(s)) else { continue };
        let mut chain: Vec<Link> = vec![Link { f: *f0, rev: false }];
        let start = t0[0];
        let mut cur = t0[1];
        let mut closed = false;
        for _guard in 0..=frags.len() {
            let mut best: Option<(usize, usize)> = None;
            let mut bd = join * 4.0;
            let (gx, gy) = (cell((cur.x / cell_w).floor()), cell((cur.y / cell_w).floor()));
            for a in -1i64..=1 {
                for b in -1i64..=1 {
                    for &(i, e) in grid.get(&(gx.wrapping_add(a), gy.wrapping_add(b))).map_or(&[][..], Vec::as_slice) {
                        if used.get(i).copied().unwrap_or(true) {
                            continue;
                        }
                        let Some(q) = tips.get(i).and_then(|t| t.get(e)) else { continue };
                        let h = js::hypot(q.x - cur.x, q.y - cur.y);
                        if h < bd {
                            bd = h;
                            best = Some((i, e));
                        }
                    }
                }
            }
            let home = js::hypot(cur.x - start.x, cur.y - start.y);
            if home < join * 4.0 && (best.is_none() || home <= bd) {
                closed = true;
                break;
            }
            let Some((i, e)) = best else { break };
            if let Some(u) = used.get_mut(i) {
                *u = true;
            }
            if let Some(f) = frags.get(i) {
                chain.push(Link { f: *f, rev: e == 1 });
            }
            match tips.get(i).and_then(|t| t.get(1 - e)) {
                Some(q) => cur = *q,
                None => break,
            }
        }
        if !closed {
            return None;
        }
        if let Some(poly) = chain_to_poly(&chain)
            && poly.len() >= 2
        {
            loops.push(poly);
        }
    }
    Some(loops)
}

/// Only the loops that lie in no other loop (the loops never cross each other).
fn outer_only(loops: Vec<Vec<Vertex>>) -> Vec<Vec<Vertex>> {
    struct Item {
        ps: Vec<Prim>,
        b: BBox,
    }
    let set: Vec<Item> = loops
        .iter()
        .map(|l| {
            let ps = poly_prims(l, true);
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for p in &ps {
                let c = box_of(p, 0.0);
                b = [js::min(b[0], c[0]), js::min(b[1], c[1]), js::max(b[2], c[2]), js::max(b[3], c[3])];
            }
            Item { ps, b }
        })
        .collect();
    let area = |b: &BBox| (b[2] - b[0]) * (b[3] - b[1]);
    let mut out = Vec::new();
    for (ai, (l, a)) in loops.into_iter().zip(set.iter()).enumerate() {
        let Some(first) = a.ps.first() else {
            out.push(l);
            continue;
        };
        let q = prim_point(first, 0.5);
        let inside = set.iter().enumerate().any(|(ci, c)| {
            ci != ai
                && area(&c.b) > area(&a.b)
                && meet(&a.b, &c.b)
                && inside_edges(q, &c.ps, c.b.iter().fold(1.0, |m, v| js::max(m, v.abs())))
        });
        if !inside {
            out.push(l);
        }
    }
    out
}

fn poly_json(pts: &[Vertex]) -> Value {
    let pts: Vec<Value> = pts.iter().map(|v| json!({"x": v.x, "y": v.y, "b": v.b.unwrap_or(0.0)})).collect();
    json!({"type": "poly", "closed": true, "pts": pts})
}

fn around(entities: &[Entity], d: f64, blocks: Option<&Blocks>) -> Result<Outlines, WrapError> {
    let mut source: Vec<Prim> = Vec::new();
    let mut nothing = 0usize;
    for e in entities {
        let ps = pieces_of(e, blocks, false);
        if ps.is_empty() {
            nothing += 1;
        }
        source.extend(ps);
        if source.len() > MAX_DIST_PIECES {
            return Err(WrapError::Large);
        }
    }
    if source.is_empty() {
        return Err(WrapError::Empty);
    }
    if sides(&source, d).iter().map(|p| if p.is_l() { 1 } else { 2 }).sum::<usize>() > MAX_DIST_EDGES {
        return Err(WrapError::Large);
    }
    // two edges that only just touch can leave a chain open: the distance a hair larger or smaller settles it
    for grow in [0.0, 3e-6, -7e-6] {
        if let Some(loops) = level_loops(&source, d * (1.0 + grow)) {
            let polys = outer_only(loops).iter().map(|l| poly_json(l)).collect();
            return Ok(Outlines { polys, nothing });
        }
    }
    Err(WrapError::Failed)
}

// ---------------------------------------------------------------------------
// Hull

fn hull(entities: &[Entity], blocks: Option<&Blocks>) -> Result<Outlines, WrapError> {
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut nothing = 0usize;
    for e in entities {
        let ps = pieces_of(e, blocks, false);
        if ps.is_empty() {
            nothing += 1;
        }
        for p in &ps {
            if p.is_l() {
                pts.push([p.x1, p.y1]);
                pts.push([p.x2, p.y2]);
                continue;
            }
            let mut sweep = ((p.a1 - p.a0) % TAU + TAU) % TAU;
            if p.full || sweep < 1e-12 {
                sweep = TAU;
            }
            let n = js::max(1.0, (sweep / HULL_STEP - 1e-9).ceil());
            let steps = if n.is_finite() && n < 1.0e7 { n as usize } else { 1 };
            for i in 0..=steps {
                let a = p.a0 + sweep * (i as f64) / n;
                pts.push([p.cx + p.r * a.jcos(), p.cy + p.r * a.jsin()]);
            }
        }
    }
    if pts.is_empty() {
        return Err(WrapError::Empty);
    }
    match convex_outline(&pts) {
        Some(h) => {
            let pts: Vec<Value> = h.iter().map(|p| json!({"x": p[0], "y": p[1], "b": 0})).collect();
            Ok(Outlines { polys: vec![json!({"type": "poly", "closed": true, "pts": pts})], nothing })
        }
        None => Err(WrapError::Flat),
    }
}

/// `convexOutline(points)`: the convex outline of `[x, y]` points, anticlockwise, without points on a straight side; None when they all
/// lie on one line.
pub fn convex_outline(points: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let mut p: Vec<[f64; 2]> = points.to_vec();
    // `a[0] - b[0] || a[1] - b[1]`
    sort_js(&mut p, &|a, b| {
        let d = a[0] - b[0];
        if d == 0.0 || d.is_nan() { a[1] - b[1] } else { d }
    });
    let p0 = *p.first()?;
    let mut ext = 0.0;
    for q in &p {
        ext = js::max(js::max(ext, (q[0] - p0[0]).abs()), (q[1] - p0[1]).abs());
    }
    let flat = ext * ext * 1e-12;
    let near = ext * 1e-9;
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for &q in list {
            if let Some(last) = out.last()
                && (last[0] - q[0]).abs() <= near
                && (last[1] - q[1]).abs() <= near
            {
                continue;
            }
            while out.len() >= 2 {
                let (Some(&a), Some(&b)) = (out.get(out.len() - 2), out.last()) else { break };
                if cross(a, b, q) <= flat {
                    out.pop();
                } else {
                    break;
                }
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut rev = p.clone();
    rev.reverse();
    let mut h = half(&p);
    h.extend(half(&rev));
    if h.len() >= 3 { Some(h) } else { None }
}
