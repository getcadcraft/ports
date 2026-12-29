//! region2d.js (CadCraft 0.17.0): 2D regions. Ported here, because boundarycut.js stands on them: [`region_key`] / [`is_region`]
//! (with the `groupsOf` reading of the CADCRAFT_GROUP data it needs), [`inside_edges`], [`region_boolean`], [`chain_to_poly`].
//!
//! Not ported here: `loopOf`, `closedLoops` (need joinEntities), `loopIntegrals`, `massProps` (section properties) and
//! region2d-cmd.js; they are other rows of the missing-function list.
//!
//! A region is one or more closed loops (closed polylines, arcs kept as bulges); a loop inside an odd number of the others is a hole.

use cc_cad::entity::{Entity, Geo, Poly, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

use crate::geom::{Prim, TAU, dist, intersect, poly_prims, prim_length, prim_param, prim_point};
use crate::jsmath::JsMath;
use crate::pick::{empty_bounds, prim_bounds};

pub const REGION_PREFIX: &str = "*R";
const MAX_EDGES: usize = 6000;
const APP: &str = "CADCRAFT_GROUP";

/// The names of the groups an object is in (`groupsOf(e)` names, in order, without repeats).
pub fn group_names(e: &Entity) -> Vec<String> {
    let rows = match e.extra.get("xd").and_then(Value::as_object).and_then(|x| x.get(APP)).and_then(Value::as_array) {
        Some(r) => r,
        None => return Vec::new(),
    };
    let code = |v: Option<&Value>| v.and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_f64);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < rows.len() {
        let r = rows.get(i).and_then(Value::as_array);
        let name = r
            .filter(|r| r.first().and_then(Value::as_f64) == Some(1000.0))
            .and_then(|r| r.get(1))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        if let Some(name) = name {
            if code(rows.get(i + 1)) == Some(1070.0) {
                i += 1;
                if code(rows.get(i + 1)) == Some(1000.0)
                    && rows
                        .get(i + 1)
                        .and_then(Value::as_array)
                        .and_then(|a| a.get(1))
                        .map(js::to_js_string)
                        .is_some_and(|s| s.starts_with('='))
                {
                    i += 1;
                }
            }
            if !out.iter().any(|o| o == name) {
                out.push(name.to_string());
            }
        }
        i += 1;
    }
    out
}

/// The *R… group name of a region's loop (a closed polyline in such a group), else None.
pub fn region_key(e: &Entity) -> Option<String> {
    let closed = matches!(&e.geo, Geo::Poly(p) if p.is_closed());
    if !closed {
        return None;
    }
    group_names(e).into_iter().find(|g| g.starts_with(REGION_PREFIX))
}
pub fn is_region(e: &Entity) -> bool {
    region_key(e).is_some()
}

fn p0(f: &Prim) -> P2 {
    prim_point(f, 0.0)
}
fn p1(f: &Prim) -> P2 {
    prim_point(f, 1.0)
}
fn sub(p: &Prim, t0: f64, t1: f64) -> Prim {
    if p.is_l() {
        Prim::l(p.x1 + (p.x2 - p.x1) * t0, p.y1 + (p.y2 - p.y1) * t0, p.x1 + (p.x2 - p.x1) * t1, p.y1 + (p.y2 - p.y1) * t1)
    } else {
        Prim::a(p.cx, p.cy, p.r, p.a0 + (p.a1 - p.a0) * t0, p.a0 + (p.a1 - p.a0) * t1)
    }
}

const RAY_ANGLES: [f64; 12] = [0.3217, 1.1071, 2.0344, 2.7611, 3.6052, 4.4429, 5.1760, 5.9341, 0.7123, 1.6190, 3.1001, 4.0127];

/// Is q inside the loops (even-odd)? A ray is cast; one that grazes a corner or a tangent is cast again another way.
pub fn inside_edges(q: P2, edges: &[Prim], ext: f64) -> bool {
    let tol = ext * 1e-9;
    let mut count = 0usize;
    for ang in RAY_ANGLES {
        let ray = Prim::l(q.x, q.y, q.x + ang.jcos() * ext * 4.0, q.y + ang.jsin() * ext * 4.0);
        let (ux, uy) = (ang.jcos(), ang.jsin());
        let mut bad = false;
        count = 0;
        for e in edges {
            let xs = intersect(&ray, e, false, false);
            if xs.is_empty() {
                // a near miss of an end or of an arc's side still spoils the count
                if !e.is_l() {
                    let d = ((e.cx - q.x) * uy - (e.cy - q.y) * ux).abs();
                    if (d - e.r).abs() < tol && (e.cx - q.x) * ux + (e.cy - q.y) * uy > 0.0 {
                        bad = true;
                        break;
                    }
                }
                continue;
            }
            for x in &xs {
                if dist(*x, p0(e)) < tol * 10.0 || dist(*x, p1(e)) < tol * 10.0 {
                    bad = true;
                    break;
                }
            }
            if bad {
                break;
            }
            if !e.is_l() && xs.len() == 1 {
                let d = ((e.cx - q.x) * uy - (e.cy - q.y) * ux).abs();
                if (d - e.r).abs() < tol * 10.0 {
                    bad = true;
                    break;
                }
            }
            if e.is_l() {
                let (dx, dy) = (e.x2 - e.x1, e.y2 - e.y1);
                let l = js::hypot(dx, dy);
                if (dx * uy - dy * ux).abs() < 1e-9 * l {
                    bad = true;
                    break;
                }
            }
            count += xs.len();
        }
        if !bad {
            return count % 2 == 1;
        }
    }
    count % 2 == 1
}

fn poly_of(e: &Entity) -> &[Vertex] {
    match &e.geo {
        Geo::Poly(p) => &p.pts,
        _ => &[],
    }
}
fn edges_of_loops(loops: &[Entity]) -> Vec<Prim> {
    // `polyPrims(l)`: the polyline as it is (open or closed as the loop says)
    loops
        .iter()
        .flat_map(|l| match &l.geo {
            Geo::Poly(p) => poly_prims(&p.pts, p.is_closed()),
            _ => Vec::new(),
        })
        .collect()
}
fn extent_of(edges: &[Prim]) -> f64 {
    let mut b = empty_bounds();
    for e in edges {
        prim_bounds(e, &mut b);
    }
    js::max_of([b.max_x - b.min_x, b.max_y - b.min_y, b.max_x.abs(), b.min_x.abs(), b.max_y.abs(), b.min_y.abs(), 1e-9])
}

/// A directed piece of a chain.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub f: Prim,
    pub rev: bool,
}

/// `keep(src, { pts })`: a closed polyline with the layer and colour of `src`.
fn keep(src: Option<&Entity>, pts: Vec<Vertex>) -> Entity {
    let (layer, color) = src.map_or((None, None), |s| (s.layer.clone(), s.color.clone()));
    Entity::with(Geo::Poly(Poly { pts, closed: Some(true) }), layer, color)
}

/// union / subtract / intersect of two regions (arrays of loops). Every edge is cut where the other region's edges cross or touch
/// it; a piece stays when the result lies on exactly one side of it; the pieces are then chained into closed loops. Arcs stay arcs.
/// → the loops, or the error word: 'empty' | 'large' | 'apart' | 'nothing' | 'open'.
pub fn region_boolean(op: &str, a: &[Entity], b: &[Entity]) -> Result<Vec<Entity>, &'static str> {
    let ea = edges_of_loops(a);
    let eb = edges_of_loops(b);
    if ea.is_empty() || eb.is_empty() {
        return Err("empty");
    }
    if ea.len() + eb.len() > MAX_EDGES {
        return Err("large");
    }
    let all: Vec<Prim> = ea.iter().chain(eb.iter()).copied().collect();
    let ext = extent_of(&all);
    let tol = ext * 1e-9;
    let eps = ext * 1e-6;
    let rule = |x: bool, y: bool| match op {
        "union" => x || y,
        "intersect" => x && y,
        _ => x && !y,
    };
    let cut = |own: &[Prim], other: &[Prim]| -> Vec<Prim> {
        let mut out = Vec::new();
        for p in own {
            let mut ts = vec![0.0, 1.0];
            for q in other {
                for x in intersect(p, q, false, false) {
                    ts.push(prim_param(p, x, true));
                }
                for end in [p0(q), p1(q)] {
                    if crate::geom::dist_to_prim(p, end) < tol * 100.0 {
                        ts.push(prim_param(p, end, true));
                    }
                }
            }
            let mut u: Vec<f64> = Vec::new();
            for v in ts {
                let v = js::max(0.0, js::min(1.0, v));
                if !u.iter().any(|x| *x == v || (x.is_nan() && v.is_nan())) {
                    u.push(v);
                }
            }
            u.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for w in u.windows(2) {
                if let [t0, t1] = w {
                    let f = sub(p, *t0, *t1);
                    if prim_length(&f) > tol * 100.0 {
                        out.push(f);
                    }
                }
            }
        }
        out
    };
    let mut frags = cut(&ea, &eb);
    frags.extend(cut(&eb, &ea));
    let in_a = |q: P2| inside_edges(q, &ea, ext);
    let in_b = |q: P2| inside_edges(q, &eb, ext);
    let mut kept: Vec<(Prim, P2)> = Vec::new();
    for f in frags {
        let m = prim_point(&f, 0.5);
        let (nx, ny);
        if f.is_l() {
            let l = js::hypot(f.x2 - f.x1, f.y2 - f.y1);
            nx = -(f.y2 - f.y1) / l;
            ny = (f.x2 - f.x1) / l;
        } else {
            nx = (m.x - f.cx) / f.r;
            ny = (m.y - f.cy) / f.r;
        }
        let l = P2::new(m.x + nx * eps, m.y + ny * eps);
        let r = P2::new(m.x - nx * eps, m.y - ny * eps);
        if rule(in_a(l), in_b(l)) == rule(in_a(r), in_b(r)) {
            continue;
        }
        if kept.iter().any(|k| dist(k.1, m) < eps && k.0.k == f.k) {
            continue; // the same piece from both regions (edges that lie on each other)
        }
        kept.push((f, m));
    }
    if kept.is_empty() {
        return Err(if op == "intersect" { "apart" } else { "nothing" });
    }
    // chain the pieces into closed loops
    let join = ext * 1e-6;
    let mut used = vec![false; kept.len()];
    let mut loops: Vec<Vec<Vertex>> = Vec::new();
    for s in 0..kept.len() {
        if used.get(s).copied().unwrap_or(true) {
            continue;
        }
        if let Some(u) = used.get_mut(s) {
            *u = true;
        }
        let Some(first) = kept.get(s).map(|k| k.0) else { continue };
        let mut chain = vec![Link { f: first, rev: false }];
        let start = p0(&first);
        let mut cur = p1(&first);
        let mut closed = false;
        for _guard in 0..=kept.len() {
            if !chain.is_empty() && dist(cur, start) < join && (chain.len() > 1 || !first.is_l()) {
                closed = true;
                break;
            }
            let mut next: Option<usize> = None;
            let mut rev = false;
            for (i, k) in kept.iter().enumerate() {
                if next.is_some() {
                    break;
                }
                if used.get(i).copied().unwrap_or(true) {
                    continue;
                }
                if dist(p0(&k.0), cur) < join {
                    next = Some(i);
                    rev = false;
                } else if dist(p1(&k.0), cur) < join {
                    next = Some(i);
                    rev = true;
                }
            }
            let Some(nx_i) = next else { break };
            if let Some(u) = used.get_mut(nx_i) {
                *u = true;
            }
            let Some(nf) = kept.get(nx_i).map(|k| k.0) else { break };
            chain.push(Link { f: nf, rev });
            cur = if rev { p0(&nf) } else { p1(&nf) };
        }
        if !closed {
            return Err("open");
        }
        if let Some(l) = chain_to_poly(&chain) {
            loops.push(l);
        }
    }
    let src = a.first();
    Ok(loops.into_iter().map(|pts| keep(src, pts)).collect())
}

struct D {
    is_l: bool,
    s: P2,
    e: P2,
    cx: f64,
    cy: f64,
    r: f64,
    sweep: f64,
}

fn same_line(p: &D, d: &D) -> bool {
    let (ax, ay) = (p.e.x - p.s.x, p.e.y - p.s.y);
    let (bx, by) = (d.e.x - d.s.x, d.e.y - d.s.y);
    (ax * by - ay * bx).abs() <= 1e-12 * js::hypot(ax, ay) * js::hypot(bx, by) && ax * bx + ay * by > 0.0
}
fn same_arc(p: &D, d: &D) -> bool {
    (p.cx - d.cx).abs() + (p.cy - d.cy).abs() + (p.r - d.r).abs() < 1e-9 * (1.0 + p.r)
        && (p.sweep > 0.0) == (d.sweep > 0.0)
        && (p.sweep + d.sweep).abs() < TAU * 0.6
}

/// Directed pieces → a closed polyline's vertices; neighbours on one line or one circle are merged.
pub fn chain_to_poly(chain: &[Link]) -> Option<Vec<Vertex>> {
    let mut merged: Vec<D> = Vec::new();
    for c in chain {
        let f = &c.f;
        let (s, e) = if c.rev { (p1(f), p0(f)) } else { (p0(f), p1(f)) };
        let d = if f.is_l() {
            D { is_l: true, s, e, cx: 0.0, cy: 0.0, r: 0.0, sweep: 0.0 }
        } else {
            D { is_l: false, s, e, cx: f.cx, cy: f.cy, r: f.r, sweep: (if c.rev { -1.0 } else { 1.0 }) * (f.a1 - f.a0) }
        };
        if let Some(p) = merged.last_mut() {
            if p.is_l && d.is_l && same_line(p, &d) {
                p.e = d.e;
                continue;
            }
            if !p.is_l && !d.is_l && same_arc(p, &d) {
                p.e = d.e;
                p.sweep += d.sweep;
                continue;
            }
        }
        merged.push(d);
    }
    if merged.is_empty() {
        return None;
    }
    // the chain may have started in the middle of a line or an arc: its last piece then carries on into its first
    if merged.len() > 2 {
        let n = merged.len();
        let (head, tail) = merged.split_at_mut(1);
        if let (Some(d), Some(p)) = (head.first_mut(), tail.get_mut(n - 2)) {
            if p.is_l && d.is_l && same_line(p, d) {
                d.s = p.s;
                merged.pop();
            } else if !p.is_l && !d.is_l && same_arc(p, d) {
                d.s = p.s;
                d.sweep += p.sweep;
                merged.pop();
            }
        }
    }
    Some(merged.iter().map(|d| Vertex::new(d.s.x, d.s.y, if d.is_l { 0.0 } else { (d.sweep / 4.0).jtan() })).collect())
}

/// The loop polyline's vertices (for callers that hold a loop `Entity`).
pub fn loop_pts(e: &Entity) -> &[Vertex] {
    poly_of(e)
}
