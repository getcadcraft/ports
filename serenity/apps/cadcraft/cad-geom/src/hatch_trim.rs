//! hatch-trim.js: a hatch's boundary as polylines again, and TRIM cutting a hatch (1.0 ORS.29; CadCraft 0.17.0).
//!
//! [`hatch_boundary`] (one closed polyline per loop of the hatch), [`trim_hatch_loops`] (the cutting edges split the hatched
//! area into pieces; the piece the pick is in is taken away), [`trim_hatch_at`] (one undo step) and [`xor_loops`] (the area in
//! one set of loops or the other, not both, with the edges they share removed).
//!
//! Errors are the JavaScript's codes: `outside` (the pick is not on the hatched area), `nocut` (no cutting edge splits the
//! hatch there), `all` (nothing would be left: erase the hatch instead), `large`, `locked`.

// Every index below is one made from the length of the same vector (a loop's `l.len() / 2` points, a vertex or edge id that
// the code itself pushed), as in the JavaScript.
#![allow(clippy::indexing_slicing)]

use std::collections::HashMap;

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo, Poly, Vertex};
use cc_cad::js::{self, hypot, max, min, num_to_string};
use cc_geom::P2;

use crate::boundarycut::unlink_hatch;
use crate::hatch::boundary_at;
use crate::pick::{entity_bounds, valid_bounds};

/// `NOT_EDGES`: what never cuts a hatch.
fn not_edge(e: &Entity) -> bool {
    matches!(e.geo.type_name(), Some("hatch" | "text" | "point" | "dim" | "mleader" | "viewport" | "xline" | "ray"))
}

struct Ext {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}
/// A point of a flat loop `[x0, y0, x1, y1, …]`.
fn at(l: &[f64], i: usize) -> (f64, f64) {
    (l.get(i.saturating_mul(2)).copied().unwrap_or(f64::NAN), l.get(i.saturating_mul(2).saturating_add(1)).copied().unwrap_or(f64::NAN))
}

fn extent_of(loops: &[&Vec<f64>]) -> Ext {
    let mut e = Ext { min_x: f64::INFINITY, min_y: f64::INFINITY, max_x: f64::NEG_INFINITY, max_y: f64::NEG_INFINITY };
    for l in loops {
        for i in 0..l.len() / 2 {
            let (x, y) = at(l, i);
            e.min_x = min(e.min_x, x);
            e.max_x = max(e.max_x, x);
            e.min_y = min(e.min_y, y);
            e.max_y = max(e.max_y, y);
        }
    }
    e
}

fn in_loops(q: P2, loops: &[Vec<f64>]) -> bool {
    let mut inside = false;
    for l in loops {
        let n = l.len() >> 1;
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            let (ax, ay) = at(l, i);
            let (bx, by) = at(l, j);
            if (ay > q.y) != (by > q.y) && q.x < (bx - ax) * (q.y - ay) / (by - ay) + ax {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

fn loop_area(l: &[f64]) -> f64 {
    let mut a = 0.0;
    let n = l.len() >> 1;
    for i in 0..n {
        let j = (i + 1) % n;
        let ((xi, yi), (xj, yj)) = (at(l, i), at(l, j));
        a += xi * yj - xj * yi;
    }
    a / 2.0
}

/// `loopsArea(loops)`: even-odd area of a set of loops (a loop inside an odd number of others is a hole).
pub fn loops_area(loops: &[Vec<f64>]) -> f64 {
    let mut area = 0.0;
    for (i, l) in loops.iter().enumerate() {
        if l.len() < 6 {
            continue;
        }
        let first = P2::new(l[0], l[1]);
        let depth = loops.iter().enumerate().filter(|(j, o)| *j != i && o.len() >= 6 && in_loops(first, std::slice::from_ref(*o))).count();
        area += (if depth % 2 == 1 { -1.0 } else { 1.0 }) * loop_area(l).abs();
    }
    area.abs()
}

/// `tidy(l, tol)`: a flat loop without doubled points and without the points in the middle of a straight run.
fn tidy(l: &[f64], tol: f64) -> Vec<[f64; 2]> {
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for i in 0..l.len() / 2 {
        let (x, y) = at(l, i);
        let keep = match pts.last() {
            None => true,
            Some(p) => hypot(x - p[0], y - p[1]) > tol,
        };
        if keep {
            pts.push([x, y]);
        }
    }
    if let (Some(f), Some(z)) = (pts.first(), pts.last())
        && pts.len() > 1
        && hypot(f[0] - z[0], f[1] - z[1]) <= tol
    {
        pts.pop();
    }
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        let mut i: isize = 0;
        while (i as usize) < pts.len() && pts.len() > 3 {
            let n = pts.len();
            let k = i as usize;
            let a = pts[(k + n - 1) % n];
            let b = pts[k];
            let c = pts[(k + 1) % n];
            let ll = hypot(c[0] - a[0], c[1] - a[1]);
            let off = if ll > 0.0 { ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / ll } else { 0.0 };
            let along = (b[0] - a[0]) * (c[0] - a[0]) + (b[1] - a[1]) * (c[1] - a[1]);
            if off <= tol && along >= 0.0 && along <= ll * ll {
                pts.remove(k);
                changed = true;
                i -= 1;
            }
            i += 1;
        }
    }
    pts
}

fn poly_of(pts: Vec<Vertex>) -> Entity {
    Entity::new(Geo::Poly(Poly { pts, closed: Some(true) }))
}

/// `hatchBoundary(e)`: the hatch's loops as closed polylines (no id: the caller adds them). Curves come back as the short
/// straight pieces the hatch keeps; points in a straight run are merged.
pub fn hatch_boundary(e: &Entity) -> Vec<Entity> {
    let Geo::Hatch(h) = &e.geo else { return Vec::new() };
    let refs: Vec<&Vec<f64>> = h.loops.iter().collect();
    let b = extent_of(&refs);
    let tol = max(max(b.max_x - b.min_x, b.max_y - b.min_y), 1e-9) * 1e-10;
    let mut out = Vec::new();
    for l in &h.loops {
        let pts = tidy(l, tol);
        if pts.len() >= 3 {
            out.push(poly_of(pts.iter().map(|p| Vertex::new(p[0], p[1], 0.0)).collect()));
        }
    }
    out
}

type Seg = [f64; 4];

struct V {
    x: f64,
    y: f64,
    segs: Vec<usize>,
}
struct Edge {
    a: usize,
    b: usize,
    used: bool,
}

/// `xorLoops(a, b)`: a XOR b as loops, the edges both have taken out.
pub fn xor_loops(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let all: Vec<&Vec<f64>> = a.iter().chain(b.iter()).collect();
    let ext = extent_of(&all);
    let size = max(max(ext.max_x - ext.min_x, ext.max_y - ext.min_y), 1e-9);
    let tol = size * 4e-6;
    let segs_of = |loops: &[Vec<f64>]| -> Vec<Seg> {
        let mut s = Vec::new();
        for l in loops {
            let n = l.len() >> 1;
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let j = (i + 1) % n;
                let ((xi, yi), (xj, yj)) = (at(l, i), at(l, j));
                if hypot(xi - xj, yi - yj) > tol * 1e-3 {
                    s.push([xi, yi, xj, yj]);
                }
            }
        }
        s
    };
    let (sa, sb) = (segs_of(a), segs_of(b));
    // what of each segment the other set covers (lying along it): intervals of its own 0…1
    let cover = |s: &[Seg], t: &[Seg]| -> Vec<Vec<[f64; 2]>> {
        s.iter()
            .map(|s| {
                let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
                let l = hypot(dx, dy);
                let mut iv: Vec<[f64; 2]> = Vec::new();
                let (min_x, max_x) = (min(s[0], s[2]) - tol, max(s[0], s[2]) + tol);
                let (min_y, max_y) = (min(s[1], s[3]) - tol, max(s[1], s[3]) + tol);
                for q in t {
                    if max(q[0], q[2]) < min_x || min(q[0], q[2]) > max_x || max(q[1], q[3]) < min_y || min(q[1], q[3]) > max_y {
                        continue;
                    }
                    let d1 = ((q[0] - s[0]) * dy - (q[1] - s[1]) * dx).abs() / l;
                    let d2 = ((q[2] - s[0]) * dy - (q[3] - s[1]) * dx).abs() / l;
                    if d1 > tol || d2 > tol {
                        continue;
                    }
                    let mut u1 = ((q[0] - s[0]) * dx + (q[1] - s[1]) * dy) / (l * l);
                    let mut u2 = ((q[2] - s[0]) * dx + (q[3] - s[1]) * dy) / (l * l);
                    if u1 > u2 {
                        std::mem::swap(&mut u1, &mut u2);
                    }
                    u1 = max(0.0, u1);
                    u2 = min(1.0, u2);
                    if u2 - u1 > tol / l {
                        iv.push([u1, u2]);
                    }
                }
                iv
            })
            .collect()
    };
    let keep = |s: &[Seg], covers: Vec<Vec<[f64; 2]>>| -> Vec<Seg> {
        let mut out: Vec<Seg> = Vec::new();
        for (sg, mut iv) in s.iter().zip(covers) {
            iv.sort_by(|p, q| {
                (p[0] - q[0])
                    .partial_cmp(&0.0)
                    .map_or(std::cmp::Ordering::Equal, |_| p[0].partial_cmp(&q[0]).unwrap_or(std::cmp::Ordering::Equal))
            });
            let l = hypot(sg[2] - sg[0], sg[3] - sg[1]);
            let mut at = 0.0;
            let mut piece = |u: f64, v: f64| {
                if (v - u) * l > tol {
                    out.push([
                        sg[0] + (sg[2] - sg[0]) * u,
                        sg[1] + (sg[3] - sg[1]) * u,
                        sg[0] + (sg[2] - sg[0]) * v,
                        sg[1] + (sg[3] - sg[1]) * v,
                    ]);
                }
            };
            for [u, v] in iv {
                if u > at {
                    piece(at, u);
                }
                at = max(at, v);
            }
            if at < 1.0 {
                piece(at, 1.0);
            }
        }
        out
    };
    let mut segs = keep(&sa, cover(&sa, &sb));
    segs.extend(keep(&sb, cover(&sb, &sa)));
    // chain what is left into closed loops
    let snap = tol * 2.0;
    let mut grid: HashMap<String, Vec<usize>> = HashMap::new();
    let mut verts: Vec<V> = Vec::new();
    let mut vertex = |x: f64, y: f64| -> usize {
        let (gx, gy) = (js::round(x / snap), js::round(y / snap));
        for i in -1..=1 {
            for j in -1..=1 {
                let k = format!("{},{}", num_to_string(gx + f64::from(i)), num_to_string(gy + f64::from(j)));
                for &v in grid.get(&k).map_or(&[][..], Vec::as_slice) {
                    if hypot(verts[v].x - x, verts[v].y - y) <= snap {
                        return v;
                    }
                }
            }
        }
        let v = verts.len();
        verts.push(V { x, y, segs: Vec::new() });
        grid.entry(format!("{},{}", num_to_string(gx), num_to_string(gy))).or_default().push(v);
        v
    };
    let mut edges: Vec<Edge> = Vec::new();
    for s in &segs {
        let (ea, eb) = (vertex(s[0], s[1]), vertex(s[2], s[3]));
        if ea != eb {
            edges.push(Edge { a: ea, b: eb, used: false });
        }
    }
    for (i, e) in edges.iter().enumerate() {
        verts[e.a].segs.push(i);
        verts[e.b].segs.push(i);
    }
    let mut loops: Vec<Vec<f64>> = Vec::new();
    for i in 0..edges.len() {
        if edges[i].used {
            continue;
        }
        let start = edges[i].a;
        let mut ring: Vec<f64> = Vec::new();
        let (mut at, mut ei, mut guard) = (start, i, 0usize);
        loop {
            edges[ei].used = true;
            ring.push(verts[at].x);
            ring.push(verts[at].y);
            at = if edges[ei].a == at { edges[ei].b } else { edges[ei].a };
            if at == start {
                break;
            }
            let next = verts[at].segs.iter().copied().find(|&k| !edges[k].used);
            guard += 1;
            match next {
                Some(n) if guard <= edges.len() => ei = n,
                _ => {
                    ring.clear();
                    break;
                }
            }
        }
        if ring.len() >= 6 && loop_area(&ring).abs() > tol * tol {
            loops.push(ring);
        }
    }
    loops
}

/// `trimHatchLoops(loops, cutters, pick, blocks)`: the cutting edges split the hatched area into pieces; the piece the pick is
/// in is taken away → the loops left, or the error code.
pub fn trim_hatch_loops(
    loops: &[Vec<f64>],
    cutters: &[&Entity],
    pick: P2,
    blocks: Option<&crate::geom::Blocks>,
) -> Result<Vec<Vec<f64>>, &'static str> {
    if !in_loops(pick, loops) {
        return Err("outside");
    }
    let polys: Vec<Entity> = loops
        .iter()
        .filter(|l| l.len() >= 6)
        .map(|l| poly_of((0..l.len() / 2).map(|i| Vertex::new(l[2 * i], l[2 * i + 1], 0.0)).collect()))
        .collect();
    let edges: Vec<&Entity> = cutters.iter().copied().filter(|e| !not_edge(e)).collect();
    if edges.is_empty() {
        return Err("nocut");
    }
    let all: Vec<&Entity> = polys.iter().chain(edges.iter().copied()).collect();
    let r = boundary_at(&all, pick, blocks, None).map_err(|e| if e.code() == "large" { "large" } else { "nocut" })?;
    let (whole, part) = (loops_area(loops), loops_area(&r));
    if !(part > 0.0) || part >= whole * (1.0 - 1e-9) {
        return Err("nocut");
    }
    let out = xor_loops(loops, &r);
    if out.is_empty() || loops_area(&out) <= whole * 1e-12 {
        return Err("all");
    }
    Ok(out)
}

/// What `trimHatchAt` answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HatchTrim {
    /// not a hatch: TRIM goes on as before
    NotHatch,
    Done,
    Error(&'static str),
}

/// `trimHatchAt(doc, id, point, edgeIds)`: one undo step; `edge_ids` `None` = every visible object is a cutting edge (TRIM's
/// Quick mode).
pub fn trim_hatch_at(doc: &mut Doc, id: u64, point: P2, edge_ids: Option<&[u64]>) -> HatchTrim {
    let Some(e) = doc.get(id).cloned() else { return HatchTrim::NotHatch };
    let Geo::Hatch(h) = &e.geo else { return HatchTrim::NotHatch };
    if !doc.editable(&e) {
        return HatchTrim::Error("locked");
    }
    let hb = entity_bounds(&e, Some(&doc.blocks));
    let near = |o: &Entity| {
        let b = entity_bounds(o, Some(&doc.blocks));
        !valid_bounds(&b) || !valid_bounds(&hb) || !(b.max_x < hb.min_x || b.min_x > hb.max_x || b.max_y < hb.min_y || b.min_y > hb.max_y)
    };
    let pool: Vec<Entity> = match edge_ids {
        Some(ids) => ids.iter().filter_map(|k| doc.get(*k).cloned()).collect(),
        None => doc.all(),
    };
    let cutters: Vec<&Entity> = pool.iter().filter(|o| o.id != Some(id) && doc.visible(o) && !not_edge(o) && near(o)).collect();
    let loops = match trim_hatch_loops(&h.loops, &cutters, point, Some(&doc.blocks)) {
        Ok(l) => l,
        Err(c) => return HatchTrim::Error(c),
    };
    let r = doc.change("TRIM", |d| {
        let Some(mut cur) = d.get(id).cloned() else { return Ok(()) };
        if let Geo::Hatch(h) = &mut cur.geo {
            h.loops = loops;
        }
        d.update(id, unlink_hatch(&cur)).map(|_| ())
    });
    if r.is_err() { HatchTrim::Error("locked") } else { HatchTrim::Done }
}
