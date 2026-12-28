//! geom.js, 0.17.0: block references measured through the boxes of their parts (PERF.9, Jordanalexz PR #14). Picking under the
//! pointer ran `prims()` on every move and a stage of 4.3 million points took 1.8 s a move; these functions answer the same as the
//! nearest of `prims()` without making them all: the point goes into the block's own coordinates and only the parts whose box is
//! nearer than the best distance so far are measured, nearest box first.
//!
//! The boxes the JS keeps per block object (a WeakMap) are made afresh on each call here (pure functions). Not ported: the
//! `solids` a block may keep (the Rust `Block` has none) and a parametric block's parts (`bpParts`: such a block is measured the
//! old way, through `prims`).

#[allow(unused_imports)]
use crate::jsmath::JsMath;
use cc_cad::Block;
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_geom::P2;

use crate::geom::*;
use crate::geom_snap::{min_stretch, similarity_scale};
use crate::pick::{empty_bounds, entity_bounds, grow_pt, prim_bounds, valid_bounds};

/// What `blockBox` keeps: the box of each of a block's objects (in the block's coordinates) and of all of them. `boxes` / `all`
/// reach the centres of arcs and circles too (a centre snap is there, off the curve); `ext_boxes` / `ext` are the objects' own
/// extents.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockBox {
    pub boxes: Vec<Bounds>,
    pub all: Bounds,
    pub ext_boxes: Vec<Bounds>,
    pub ext: Bounds,
}

fn moved(ib: &Bounds, mm: &M, c: &Entity, nb: &Block) -> Bounds {
    let mut r = empty_bounds();
    if valid_bounds(ib) {
        for (x, y) in [(ib.min_x, ib.min_y), (ib.max_x, ib.min_y), (ib.max_x, ib.max_y), (ib.min_x, ib.max_y)] {
            let q = m_apply(mm, p(x, y));
            grow_pt(&mut r, q.x, q.y);
        }
    }
    if let Geo::Insert(ins) = &c.geo {
        for t in attr_texts(ins, Some(nb), false) {
            for pr in prims(&t, None) {
                for q in tx_prim(&pr, mm) {
                    prim_bounds(&q, &mut r);
                }
            }
        }
    }
    r
}

/// `blockBox(blk, blocks, depth)`: the box of each of a block's objects, or None (parametric parts, nested too deep).
pub fn block_box(blk: &Block, blocks: &Blocks, depth: u32) -> Option<BlockBox> {
    if depth > 16 || blk.bp.is_some() {
        return None;
    }
    let mut boxes = Vec::new();
    let mut ext_boxes = Vec::new();
    let mut all = empty_bounds();
    let mut ext = empty_bounds();
    for c in &blk.entities {
        let (b, eb);
        if let Geo::Insert(ins) = &c.geo {
            let nb = blocks.get(&ins.block);
            let inner = nb.filter(|n| n.bp.is_none()).and_then(|n| block_box(n, blocks, depth + 1));
            if let (Some(inner), Some(nb)) = (inner, nb) {
                let mm = insert_matrix(ins, nb);
                b = moved(&inner.all, &mm, c, nb);
                eb = moved(&inner.ext, &mm, c, nb);
            } else {
                b = entity_bounds(c, Some(blocks));
                eb = b;
            }
        } else {
            // its box, grown to the centres of its arcs and circles (a centre snap is there, off the curve)
            let e0 = entity_bounds(c, Some(blocks));
            let mut grown = e0;
            for pr in prims_d(c, Some(blocks), depth + 1) {
                if !pr.is_l() {
                    grow_pt(&mut grown, pr.cx, pr.cy);
                }
            }
            b = grown;
            eb = e0;
        }
        boxes.push(b);
        ext_boxes.push(eb);
        if valid_bounds(&b) {
            grow_pt(&mut all, b.min_x, b.min_y);
            grow_pt(&mut all, b.max_x, b.max_y);
        }
        if valid_bounds(&eb) {
            grow_pt(&mut ext, eb.min_x, eb.min_y);
            grow_pt(&mut ext, eb.max_x, eb.max_y);
        }
    }
    Some(BlockBox { boxes, all, ext_boxes, ext })
}

/// `blockChildBoxes(blk, blocks)`: the box of each of a block's objects in its own coordinates, or None.
pub fn block_child_boxes(blk: Option<&Block>, blocks: &Blocks) -> Option<Vec<Bounds>> {
    let b = blk.filter(|b| b.bp.is_none()).and_then(|b| block_box(b, blocks, 0))?;
    Some(b.boxes)
}

/// `blockExtents(blk, blocks)`: the box of all a block's objects in its own coordinates, or None.
pub fn block_extents(blk: Option<&Block>, blocks: &Blocks) -> Option<Bounds> {
    blk.and_then(|b| block_box(b, blocks, 0)).map(|b| b.ext)
}

/// `boxDist(b, p)`: how far a point is from a box (infinite for no box).
pub fn box_dist(b: Option<&Bounds>, q: P2) -> f64 {
    match b {
        Some(b) if valid_bounds(b) => {
            js::hypot(js::max(js::max(b.min_x - q.x, 0.0), q.x - b.max_x), js::max(js::max(b.min_y - q.y, 0.0), q.y - b.max_y))
        }
        _ => f64::INFINITY,
    }
}

/// A grid over a block's part boxes: about 4 parts a cell, each part in every cell its box touches (a part spanning more than a
/// quarter of the grid is 'loose', always measured).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxGrid {
    pub nx: usize,
    pub ny: usize,
    pub cw: f64,
    pub ch: f64,
    pub x0: f64,
    pub y0: f64,
    pub cells: Vec<Vec<usize>>,
    pub loose: Vec<usize>,
}

/// `boxGrid(box)`: None when the block has no valid box.
pub fn box_grid(bx: &BlockBox) -> Option<BoxGrid> {
    let all = &bx.all;
    let n = bx.boxes.len();
    if !valid_bounds(all) {
        return None;
    }
    let w = js::max(all.max_x - all.min_x, 1e-9);
    let h = js::max(all.max_y - all.min_y, 1e-9);
    let side = (w * h / js::max(1.0, f(n) / 4.0)).sqrt();
    let nx = js::max(1.0, js::min(2048.0, (w / side).ceil())) as usize;
    let ny = js::max(1.0, js::min(2048.0, (h / side).ceil())) as usize;
    let (cw, ch) = (w / f(nx), h / f(ny));
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); nx.saturating_mul(ny)];
    let mut loose = Vec::new();
    for (k, b) in bx.boxes.iter().enumerate() {
        if !valid_bounds(b) {
            loose.push(k);
            continue;
        }
        let i0 = js::max(0.0, ((b.min_x - all.min_x) / cw).floor()) as usize;
        let i1 = js::min(f(nx) - 1.0, ((b.max_x - all.min_x) / cw).floor()) as usize;
        let j0 = js::max(0.0, ((b.min_y - all.min_y) / ch).floor()) as usize;
        let j1 = js::min(f(ny) - 1.0, ((b.max_y - all.min_y) / ch).floor()) as usize;
        let span = f(i1.saturating_add(1).saturating_sub(i0)) * f(j1.saturating_add(1).saturating_sub(j0));
        if span > js::max(16.0, f(nx) * f(ny) / 16.0) {
            loose.push(k);
            continue;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                if let Some(c) = cells.get_mut(j * nx + i) {
                    c.push(k);
                }
            }
        }
    }
    Some(BoxGrid { nx, ny, cw, ch, x0: all.min_x, y0: all.min_y, cells, loose })
}

/// distBlock: a block with more parts than this measures them through a grid of their boxes, not one by one.
pub const GRID_MIN: usize = 512;

fn attr_best(e: &Entity, blk: &Block, mm: &M, q: P2, mut best: f64) -> f64 {
    if let Geo::Insert(ins) = &e.geo {
        for t in attr_texts(ins, Some(blk), false) {
            for pr in prims(&t, None) {
                for r in tx_prim(&pr, mm) {
                    best = js::min(best, dist_to_prim(&r, q));
                }
            }
        }
    }
    best
}

/// `distInsert(e, q, blocks, best, depth)`: the distance from q to a block reference, the same as the nearest of its `prims()` but
/// without making them all. `best` is the distance so far (infinite at the start).
pub fn dist_insert(e: &Entity, q: P2, blocks: &Blocks, best: f64, depth: u32) -> f64 {
    let Geo::Insert(ins) = &e.geo else { return best };
    let Some(blk) = blocks.get(&ins.block) else { return best };
    if depth > 16 {
        return best;
    }
    dist_block(e, blk, &insert_matrix(ins, blk), q, blocks, best, depth)
}

/// `distFlat(e, blk, box, M, q, blocks, best, depth)`: distBlock through a transform that flattens (a scale of 0 one way: AutoCAD
/// draws such a reference as a line): each part's box goes out to the world instead and only parts whose box there is nearer than
/// the best are measured, in the world.
#[allow(clippy::too_many_arguments)]
fn dist_flat(e: &Entity, blk: &Block, bx: &BlockBox, mx: &M, q: P2, blocks: &Blocks, mut best: f64, depth: u32) -> f64 {
    let ents = &blk.entities;
    let mut order: Vec<(f64, usize)> = Vec::new();
    for i in 0..ents.len() {
        let Some(b) = bx.boxes.get(i).filter(|b| valid_bounds(b)) else {
            order.push((0.0, i));
            continue;
        };
        let mut w = empty_bounds();
        for (x, y) in [(b.min_x, b.min_y), (b.max_x, b.min_y), (b.max_x, b.max_y), (b.min_x, b.max_y)] {
            grow_pt(&mut w, mx[0] * x + mx[2] * y + mx[4], mx[1] * x + mx[3] * y + mx[5]);
        }
        let d = box_dist(Some(&w), q);
        if d < best {
            order.push((d, i));
        }
    }
    order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    for (d, i) in order {
        if d >= best {
            break;
        }
        let Some(c) = ents.get(i) else { continue };
        let nb = match &c.geo {
            Geo::Insert(ci) => blocks.get(&ci.block),
            _ => None,
        };
        if let (Some(nb), Geo::Insert(ci)) = (nb, &c.geo)
            && depth < 16
        {
            best = js::min(best, dist_block(c, nb, &m_mul(mx, &insert_matrix(ci, nb)), q, blocks, best, depth + 1));
            continue;
        }
        if matches!(c.geo, Geo::Insert(_)) {
            continue;
        }
        for pr in prims_d(c, Some(blocks), depth + 1) {
            for t in tx_prim(&pr, mx) {
                best = js::min(best, dist_to_prim(&t, q));
            }
        }
    }
    attr_best(e, blk, mx, q, best)
}

/// `distBlock(e, blk, M, q, blocks, best, depth)`: distInsert for reference e of blk through M (blk's coordinates -> world, nested
/// references included): q goes into the block's coordinates, a part's box nearer than the best so far (through M's smallest
/// stretch) is measured, nearest first. Through a similarity a part is measured in the block's coordinates; a reference scaled
/// unevenly measures only those parts' prims in the world, instead of all of them.
#[allow(clippy::too_many_arguments)]
pub fn dist_block(e: &Entity, blk: &Block, mx: &M, q: P2, blocks: &Blocks, mut best: f64, depth: u32) -> f64 {
    let sc = similarity_scale(mx);
    let smin = sc.unwrap_or_else(|| min_stretch(mx));
    let inv = if smin > 1e-12 && blk.bp.is_none() { m_inverse(mx) } else { None };
    let bx = if blk.bp.is_none() { block_box(blk, blocks, 0) } else { None };
    if let (Some(b), None) = (&bx, &inv) {
        return dist_flat(e, blk, b, mx, q, blocks, best, depth);
    }
    let (Some(bx), Some(inv)) = (bx, inv) else {
        // parametric parts: its prims, through what is above it
        let up = if depth > 0 {
            match &e.geo {
                Geo::Insert(ins) => Some(m_mul(mx, &m_inverse(&insert_matrix(ins, blk)).unwrap_or(IDENTITY))),
                _ => None,
            }
        } else {
            None
        };
        for pr in prims_d(e, Some(blocks), depth) {
            match &up {
                None => best = js::min(best, dist_to_prim(&pr, q)),
                Some(u) => {
                    for t in tx_prim(&pr, u) {
                        best = js::min(best, dist_to_prim(&t, q));
                    }
                }
            }
        }
        return best;
    };
    let qb = m_apply(&inv, q);
    let ents = &blk.entities;
    // measure part i
    let measure = |i: usize, best: &mut f64| {
        let Some(c) = ents.get(i) else { return };
        let nb = match &c.geo {
            Geo::Insert(ci) => blocks.get(&ci.block),
            _ => None,
        };
        if let (Some(nb), Geo::Insert(ci)) = (nb, &c.geo)
            && depth < 16
        {
            *best = js::min(*best, dist_block(c, nb, &m_mul(mx, &insert_matrix(ci, nb)), q, blocks, *best, depth + 1));
            return;
        }
        if matches!(c.geo, Geo::Insert(_)) {
            return;
        }
        if let Some(s) = sc {
            for pr in prims_d(c, Some(blocks), depth + 1) {
                *best = js::min(*best, dist_to_prim(&pr, qb) * s);
            }
        } else {
            for pr in prims_d(c, Some(blocks), depth + 1) {
                for t in tx_prim(&pr, mx) {
                    *best = js::min(*best, dist_to_prim(&t, q));
                }
            }
        }
    };
    let grid = if ents.len() > GRID_MIN { box_grid(&bx) } else { None };
    if let Some(g) = grid {
        // a block of many parts: the parts in the grid cells round qb, ring by ring, until a ring is farther than the best so far
        let mut seen = vec![false; bx.boxes.len()];
        let mut visit = |i: usize, best: &mut f64| {
            if seen.get(i).copied().unwrap_or(true) {
                return;
            }
            if let Some(s) = seen.get_mut(i) {
                *s = true;
            }
            let d = box_dist(bx.boxes.get(i), qb) * smin;
            if d < *best {
                measure(i, best);
            }
        };
        for &i in &g.loose {
            visit(i, &mut best);
        }
        let ci = js::max(0.0, js::min(f(g.nx) - 1.0, ((qb.x - g.x0) / g.cw).floor())) as usize;
        let cj = js::max(0.0, js::min(f(g.ny) - 1.0, ((qb.y - g.y0) / g.ch).floor())) as usize;
        let outside = js::hypot(
            js::max(js::max(g.x0 - qb.x, 0.0), qb.x - (g.x0 + f(g.nx) * g.cw)),
            js::max(js::max(g.y0 - qb.y, 0.0), qb.y - (g.y0 + f(g.ny) * g.ch)),
        );
        let max_r = ci.max(g.nx - 1 - ci).max(cj).max(g.ny - 1 - cj);
        for r in 0..=max_r {
            if js::max(outside, (f(r) - 1.0) * js::min(g.cw, g.ch)) * smin >= best {
                break;
            }
            let (ri, ci_i, cj_i) = (r as i64, ci as i64, cj as i64);
            for j in (cj_i - ri)..=(cj_i + ri) {
                if j < 0 || j >= g.ny as i64 {
                    continue;
                }
                let edge = j == cj_i - ri || j == cj_i + ri;
                let step = if edge || r == 0 { 1 } else { 2 * ri };
                let mut i = ci_i - ri;
                while i <= ci_i + ri {
                    if i >= 0 && i < g.nx as i64 {
                        let cell: Vec<usize> = g.cells.get(j as usize * g.nx + i as usize).cloned().unwrap_or_default();
                        for k in cell {
                            visit(k, &mut best);
                        }
                    }
                    i += step;
                }
            }
        }
    } else {
        let mut order: Vec<(f64, usize)> = Vec::new();
        for i in 0..ents.len() {
            let d = box_dist(bx.boxes.get(i), qb) * smin;
            if d < best {
                order.push((d, i));
            }
        }
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        for (d, i) in order {
            if d >= best {
                break;
            }
            measure(i, &mut best);
        }
    }
    attr_best(e, blk, mx, q, best)
}

/// `primsNear(e, blocks, q, r, depth)`: the prims of e that can come within r of q: for a block reference, only the parts whose box
/// does (the same prims `prims()` makes for them, in the same order); everything else as `prims()` has it.
pub fn prims_near(e: &Entity, blocks: Option<&Blocks>, q: P2, r: f64, depth: u32) -> Vec<Prim> {
    let Geo::Insert(ins) = &e.geo else { return prims_d(e, blocks, depth) };
    let Some(bl) = blocks else { return Vec::new() };
    let Some(blk) = bl.get(&ins.block) else { return Vec::new() };
    if depth > 16 {
        return Vec::new();
    }
    let m = insert_matrix(ins, blk);
    let sc = similarity_scale(&m);
    let inv = if sc.is_some() && blk.bp.is_none() { m_inverse(&m) } else { None };
    let bx = if inv.is_some() { block_box(blk, bl, 0) } else { None };
    let (Some(bx), Some(inv), Some(sc)) = (bx, inv, sc) else { return prims_d(e, blocks, depth) };
    let qb = m_apply(&inv, q);
    let rb = r * core::f64::consts::SQRT_2 / sc; // r*sqrt(2): a snap keeps points in the square of side 2r
    let mut out = Vec::new();
    for (i, c) in blk.entities.iter().enumerate() {
        if box_dist(bx.boxes.get(i), qb) <= rb {
            for pr in prims_near(c, blocks, qb, r / sc, depth + 1) {
                out.extend(tx_prim(&pr, &m));
            }
        }
    }
    for t in attr_texts(ins, Some(blk), false) {
        for pr in prims(&t, None) {
            for r2 in tx_prim(&pr, &m) {
                out.push(Prim { boxed: true, ..r2 });
            }
        }
    }
    out
}

/// `entityBoundsSteps(e, blocks)`: `entityBounds` as a generator that pauses inside a big block reference (the display's cache
/// steps); the same box. Here it runs to the end in one call. A block reference square to the axes (no turn, or a quarter turn)
/// gives its box from the block's own boxes moved by the reference; turned any other way each part's box is moved, a little larger
/// than the part.
pub fn entity_bounds_steps(e: &Entity, blocks: Option<&Blocks>) -> Bounds {
    let Geo::Insert(ins) = &e.geo else { return entity_bounds(e, blocks) };
    let mut b = empty_bounds();
    if let Some(blk) = blocks.and_then(|bl| bl.get(&ins.block)) {
        let m = insert_matrix(ins, blk);
        let bb = match blocks {
            Some(bl) if blk.bp.is_none() && similarity_scale(&m).is_some() => block_box(blk, bl, 0),
            _ => None,
        };
        if let Some(bb) = bb {
            let square = m[1].abs() < 1e-12 * m[0].abs() || m[0].abs() < 1e-12 * m[1].abs();
            let corners = |x: &Bounds, b: &mut Bounds| {
                if valid_bounds(x) {
                    for (px, py) in [(x.min_x, x.min_y), (x.max_x, x.min_y), (x.max_x, x.max_y), (x.min_x, x.max_y)] {
                        let q = m_apply(&m, p(px, py));
                        grow_pt(b, q.x, q.y);
                    }
                }
            };
            if square {
                corners(&bb.ext, &mut b);
            } else {
                for x in &bb.ext_boxes {
                    corners(x, &mut b);
                }
            }
            for t in attr_texts(ins, Some(blk), false) {
                for pr in prims(&t, None) {
                    for q in tx_prim(&pr, &m) {
                        prim_bounds(&q, &mut b);
                    }
                }
            }
            if !valid_bounds(&b) {
                grow_pt(&mut b, ins.x, ins.y);
            }
            return b;
        }
        for c in &blk.entities {
            for pr in prims_d(c, blocks, 1) {
                for q in tx_prim(&pr, &m) {
                    prim_bounds(&q, &mut b);
                }
            }
        }
        for t in attr_texts(ins, Some(blk), false) {
            for pr in prims(&t, None) {
                for q in tx_prim(&pr, &m) {
                    prim_bounds(&q, &mut b);
                }
            }
        }
    }
    if !valid_bounds(&b) {
        grow_pt(&mut b, ins.x, ins.y);
    }
    b
}
