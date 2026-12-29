//! load-takedown.js — gravity load takedown (MW.573): which support carries which part of each floor, and what arrives at
//! each footing. No DOM and no IFC: plain numbers in, plain numbers out. An aid until an engineer has reviewed it, not a
//! design check.
//!
//!   takedown(input) → result
//!
//! The sharing rule: each floor is cut into square cells and every cell goes to the nearest support under that floor;
//! where two or more are equally near, the cell is split equally. A beam passes what it gets to what is under it by the
//! lever rule. Codes of the findings: 'floor-no-support', 'no-support', 'wall-part', 'beam-end', 'loop'.

use std::collections::HashMap;

use serde_json::Value as J;

use crate::js;
use crate::jsv::{get, num, sval, truthy};

pub const CELL: f64 = 100.0;
pub const MAX_CELLS: f64 = 250_000.0;
const UNDER_GAP: f64 = 800.0;
const OVER: f64 = 100.0;
const PLAN_TOL: f64 = 200.0;
const TIE: f64 = 0.01;
const MIN_SPAN: f64 = 200.0;

pub type Pt = [f64; 2];

#[derive(Clone, Debug, Default)]
pub struct Floor {
    pub id: String,
    pub level: String,
    pub outline: Vec<Pt>,
    pub holes: Vec<Vec<Pt>>,
    pub top: f64,
    pub thickness: f64,
    pub dead: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Support {
    pub id: String,
    /// 'column' | 'wall' | 'beam'
    pub kind: String,
    pub level: String,
    pub a: Pt,
    pub b: Pt,
    pub z0: f64,
    pub z1: f64,
    pub size: f64,
    pub self_weight: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Room {
    pub level: String,
    pub outline: Vec<Pt>,
    pub holes: Vec<Vec<Pt>>,
    pub use_name: String,
}
#[derive(Clone, Debug, Default)]
pub struct Footing {
    pub id: String,
    pub level: String,
    pub at: Pt,
    pub width: f64,
    pub length: f64,
    pub angle: f64,
    pub top: f64,
    pub kind: String,
}
#[derive(Clone, Debug, Default)]
pub struct TakedownInput {
    pub floors: Vec<Floor>,
    pub supports: Vec<Support>,
    pub rooms: Vec<Room>,
    pub uses: Vec<(String, f64)>,
    pub live: f64,
    pub dead: f64,
    pub footings: Vec<Footing>,
    /// 0 = not given
    pub cell: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SupportOut {
    pub area: f64,
    pub dead: f64,
    pub live: f64,
    pub total_dead: f64,
    pub total_live: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct FootingOut {
    pub id: String,
    pub dead: f64,
    pub live: f64,
    pub total: f64,
    pub pressure: Option<f64>,
}
#[derive(Clone, Debug)]
pub struct FloorOut {
    pub id: String,
    pub level: String,
    pub area: f64,
    pub shared: f64,
    pub cell: f64,
    pub cell_y: f64,
    pub x0: f64,
    pub y0: f64,
    pub nx: usize,
    pub ny: usize,
    pub owner: Vec<i32>,
    pub support_ids: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub id: String,
    pub level: String,
    pub kn: Option<f64>,
    pub at: Option<Pt>,
}
#[derive(Clone, Debug)]
pub struct TakedownResult {
    /// the Map of the JavaScript, in insertion order, one row per distinct id
    pub supports: Vec<(String, SupportOut)>,
    pub footings: Vec<FootingOut>,
    pub floors: Vec<FloorOut>,
    pub findings: Vec<Finding>,
}

fn dist(p: Pt, q: Pt) -> f64 {
    (p[0] - q[0]).hypot(p[1] - q[1])
}
/// Nearest point of segment a–b to p: [distance, t 0…1].
pub fn to_segment(p: Pt, a: Pt, b: Pt) -> [f64; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    [(p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy), t]
}
pub fn in_polygon(p: Pt, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}
pub fn polygon_area(p: &[Pt]) -> f64 {
    let mut s = 0.0;
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    s.abs() / 2.0
}
pub fn near_polygon(p: Pt, poly: &[Pt], tol: f64) -> bool {
    in_polygon(p, poly) || poly.iter().enumerate().any(|(i, a)| to_segment(p, *a, poly[(i + 1) % poly.len()])[0] <= tol)
}
fn in_area(p: Pt, outline: &[Pt], holes: &[Vec<Pt>]) -> bool {
    in_polygon(p, outline) && !holes.iter().any(|h| in_polygon(p, h))
}
fn is_line(s: &Support) -> bool {
    s.kind != "column"
}
pub fn plan_dist(p: Pt, s: &Support) -> f64 {
    if is_line(s) { to_segment(p, s.a, s.b)[0] } else { dist(p, s.a) }
}
fn half(s: &Support) -> f64 {
    let n = s.size;
    (if n.is_nan() { 0.0 } else { n }) / 2.0
}
/// Does the top of `s` reach up to height z (a floor's underside, the base of what stands on it)? `top` defaults to z.
pub fn reaches(s: &Support, z: f64, top: f64) -> bool {
    s.z1 >= z - UNDER_GAP && s.z1 <= top + OVER
}
fn is_under(s: &Support, f: &Floor) -> bool {
    reaches(s, f.top - f.thickness, f.top) && s.z0 < f.top - f.thickness - 1.0
}
/// A support is under a floor when some point of it is inside the floor's outline or at its edge.
pub fn meets_plan(s: &Support, f: &Floor) -> bool {
    let tol = half(s) + PLAN_TOL;
    if !is_line(s) {
        return near_polygon(s.a, &f.outline, tol);
    }
    let n = js::max(2.0, (dist(s.a, s.b) / 250.0).ceil());
    let n = if n.is_finite() { n.min(1e6) as usize } else { 2 };
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let p = [s.a[0] + (s.b[0] - s.a[0]) * i as f64 / n as f64, s.a[1] + (s.b[1] - s.a[1]) * i as f64 / n as f64];
        let _ = t;
        if near_polygon(p, &f.outline, tol) {
            return true;
        }
    }
    false
}

pub struct Cell {
    pub p: Pt,
    pub near: Vec<usize>,
}
pub struct Shared {
    pub net: f64,
    pub cells: Vec<Cell>,
    pub a: f64,
    pub owner: Vec<i32>,
    pub x0: f64,
    pub y0: f64,
    pub nx: usize,
    pub ny: usize,
    pub cx: f64,
    pub cy: f64,
}

fn fold_min(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, js::min)
}
fn fold_max(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, js::max)
}

/// The floor cut into cells, each given to the nearest support (`cell_asked` 0 = not given).
pub fn share_floor(floor: &Floor, under: &[&Support], cell_asked: f64) -> Shared {
    let x0 = fold_min(floor.outline.iter().map(|p| p[0]));
    let y0 = fold_min(floor.outline.iter().map(|p| p[1]));
    let wd = fold_max(floor.outline.iter().map(|p| p[0])) - x0;
    let ht = fold_max(floor.outline.iter().map(|p| p[1])) - y0;
    let asked = if cell_asked != 0.0 && !cell_asked.is_nan() { cell_asked } else { CELL };
    let cell = js::max(asked, (wd * ht / MAX_CELLS).sqrt());
    let nx = js::max(1.0, js::round(wd / cell));
    let ny = js::max(1.0, js::round(ht / cell));
    let (nx, ny) = (if nx.is_finite() { nx as usize } else { 1 }, if ny.is_finite() { ny as usize } else { 1 });
    let (cx, cy) = (wd / nx as f64, ht / ny as f64);
    let net = polygon_area(&floor.outline) - floor.holes.iter().map(|h| polygon_area(h)).fold(0.0, |s, x| s + x);
    let mut owner = vec![-1i32; nx.saturating_mul(ny)];
    let mut cells: Vec<Cell> = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let p = [x0 + (i as f64 + 0.5) * cx, y0 + (j as f64 + 0.5) * cy];
            if !in_area(p, &floor.outline, &floor.holes) {
                continue;
            }
            let mut best = f64::INFINITY;
            let mut near: Vec<usize> = Vec::new();
            for (k, s) in under.iter().enumerate() {
                let d = plan_dist(p, s);
                if d < best - TIE {
                    best = d;
                    near = vec![k];
                } else if d <= best + TIE {
                    near.push(k);
                    if d < best {
                        best = d;
                    }
                }
            }
            if !near.is_empty() {
                if let Some(slot) = owner.get_mut(j * nx + i) {
                    *slot = near[(i + j) % near.len()] as i32;
                }
            }
            cells.push(Cell { p, near });
        }
    }
    let mut a = cx * cy;
    if !cells.is_empty() && (net / (cells.len() as f64 * a) - 1.0).abs() < 0.02 {
        a = net / cells.len() as f64;
    }
    Shared { net, cells, a, owner, x0, y0, nx, ny, cx, cy }
}

#[derive(Clone, Copy)]
struct Load {
    at: f64,
    p: Pt,
    d: f64,
    l: f64,
}
struct BeamUnder {
    s: f64,
    h: usize,
    p: Pt,
}
enum Plan {
    Empty,
    Column { to: Option<usize>, foot: Option<usize> },
    Wall { pieces: Vec<(Pt, Option<usize>, Option<usize>)>, held: bool },
    Beam { under: Vec<BeamUnder>, ends: [bool; 2], len: f64 },
}

/// Gravity load takedown of `input`.
pub fn takedown(input: &TakedownInput) -> TakedownResult {
    let supports = &input.supports;
    let mut findings: Vec<Finding> = Vec::new();
    // one slot per distinct id (the Map of the JavaScript)
    let mut slot_of: HashMap<&str, usize> = HashMap::new();
    let mut ids: Vec<&str> = Vec::new();
    let mut slots: Vec<usize> = Vec::with_capacity(supports.len());
    for s in supports {
        let n = ids.len();
        let k = *slot_of.entry(s.id.as_str()).or_insert(n);
        if k == n {
            ids.push(s.id.as_str());
        }
        slots.push(k);
    }
    let mut out: Vec<SupportOut> = vec![SupportOut::default(); ids.len()];
    let mut inbox: Vec<Vec<Load>> = vec![Vec::new(); ids.len()];
    let boxed: Vec<(&Room, f64, f64, f64, f64)> = input
        .rooms
        .iter()
        .map(|r| {
            (
                r,
                fold_min(r.outline.iter().map(|p| p[0])),
                fold_max(r.outline.iter().map(|p| p[0])),
                fold_min(r.outline.iter().map(|p| p[1])),
                fold_max(r.outline.iter().map(|p| p[1])),
            )
        })
        .collect();
    let live_at = |p: Pt, level: &str| -> f64 {
        let r = boxed.iter().find(|(x, x0, x1, y0, y1)| {
            x.level == level && p[0] >= *x0 && p[0] <= *x1 && p[1] >= *y0 && p[1] <= *y1 && in_area(p, &x.outline, &x.holes)
        });
        match r {
            Some((x, ..)) if !x.use_name.is_empty() && input.uses.iter().any(|(k, _)| *k == x.use_name) => {
                input.uses.iter().rev().find(|(k, _)| *k == x.use_name).map_or(0.0, |u| u.1)
            }
            _ => input.live,
        }
    };
    let live_over = |p: Pt, level: &str, w: f64, h: f64| -> f64 {
        let mid = live_at(p, level);
        if boxed.is_empty()
            || [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
                .iter()
                .all(|ij: &[f64; 2]| live_at([p[0] + ij[0] * w * 0.4999, p[1] + ij[1] * h * 0.4999], level) == mid)
        {
            return mid;
        }
        let mut sum = 0.0;
        for i in 0..10 {
            for j in 0..10 {
                sum += live_at([p[0] + ((i as f64 + 0.5) / 10.0 - 0.5) * w, p[1] + ((j as f64 + 0.5) / 10.0 - 0.5) * h], level);
            }
        }
        sum / 100.0
    };

    // 1. the floors
    let mut floor_out: Vec<FloorOut> = Vec::new();
    for f in &input.floors {
        if f.outline.len() < 3 {
            continue;
        }
        let under: Vec<usize> = (0..supports.len()).filter(|&i| is_under(&supports[i], f) && meets_plan(&supports[i], f)).collect();
        let under_refs: Vec<&Support> = under.iter().map(|&i| &supports[i]).collect();
        let sh = share_floor(f, &under_refs, input.cell);
        if under.is_empty() {
            findings.push(Finding { code: "floor-no-support", id: f.id.clone(), level: f.level.clone(), kn: None, at: None });
        }
        let q = f.dead + input.dead;
        let mut shared = 0.0;
        for c in &sh.cells {
            if c.near.is_empty() {
                continue;
            }
            let part = sh.a / c.near.len() as f64;
            let m2 = part / 1e6;
            let live = live_over(c.p, &f.level, sh.cx, sh.cy);
            for &k in &c.near {
                let si = under[k];
                let s = &supports[si];
                let sl = slots[si];
                let o = &mut out[sl];
                o.area += part;
                shared += part;
                o.dead += q * m2;
                o.live += live * m2;
                let at = if s.kind == "beam" { to_segment(c.p, s.a, s.b)[1] * dist(s.a, s.b) } else { 0.0 };
                inbox[sl].push(Load { at, p: c.p, d: q * m2, l: live * m2 });
            }
        }
        floor_out.push(FloorOut {
            id: f.id.clone(),
            level: f.level.clone(),
            area: sh.net,
            shared,
            cell: sh.cx,
            cell_y: sh.cy,
            x0: sh.x0,
            y0: sh.y0,
            nx: sh.nx,
            ny: sh.ny,
            owner: sh.owner,
            support_ids: under_refs.iter().map(|s| s.id.clone()).collect(),
        });
    }

    // 2. self weight
    for (si, s) in supports.iter().enumerate() {
        let w = if s.self_weight.is_nan() { 0.0 } else { s.self_weight };
        if !(w > 0.0) {
            continue;
        }
        let sl = slots[si];
        out[sl].dead += w;
        if s.kind == "beam" {
            let l = dist(s.a, s.b);
            for i in 0..20 {
                let at = (i as f64 + 0.5) / 20.0 * l;
                inbox[sl].push(Load { at, p: s.a, d: w / 20.0, l: 0.0 });
            }
        } else if s.kind == "wall" {
            let n = js::max(1.0, (dist(s.a, s.b) / 100.0).ceil());
            let n = if n.is_finite() { n.min(1e6) as usize } else { 1 };
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                inbox[sl].push(Load {
                    at: 0.0,
                    p: [s.a[0] + (s.b[0] - s.a[0]) * t, s.a[1] + (s.b[1] - s.a[1]) * t],
                    d: w / n as f64,
                    l: 0.0,
                });
            }
        } else {
            inbox[sl].push(Load { at: 0.0, p: s.a, d: w, l: 0.0 });
        }
    }

    // 3. what each support rests on
    let lowest = supports.iter().fold(f64::INFINITY, |z, s| if s.kind == "beam" { z } else { js::min(z, s.z0) });
    let footings = &input.footings;
    let footing_under = |p: Pt, z: f64| -> Option<usize> {
        footings.iter().position(|f| {
            if !(f.top >= z - UNDER_GAP - 200.0 && f.top <= z + OVER) {
                return false;
            }
            let a = -f.angle * std::f64::consts::PI / 180.0;
            let (dx, dy) = (p[0] - f.at[0], p[1] - f.at[1]);
            (dx * a.cos() - dy * a.sin()).abs() <= f.width / 2.0 + 1.0 && (dx * a.sin() + dy * a.cos()).abs() <= f.length / 2.0 + 1.0
        })
    };
    let holder = |p: Pt, z: f64, from: usize| -> Option<usize> {
        let fr = &supports[from];
        let mut best: Option<usize> = None;
        let mut score = f64::INFINITY;
        for (i, s) in supports.iter().enumerate() {
            if s.id == fr.id {
                continue;
            }
            let rank = if s.kind == "column" {
                0.0
            } else if s.kind == "wall" {
                1.0
            } else {
                2.0
            };
            if rank == 2.0 {
                let lim = z + if fr.kind == "beam" { half(s) + 500.0 } else { OVER };
                if !(s.z1 >= z - UNDER_GAP && s.z1 <= lim) {
                    continue;
                }
            } else if !(reaches(s, z, if fr.kind == "beam" { fr.z1 } else { z }) && s.z0 < z - 1.0) {
                continue;
            }
            let d = plan_dist(p, s);
            if d > half(s) + if fr.kind == "beam" { PLAN_TOL } else { js::max(0.0, 100.0 - half(s)) } {
                continue;
            }
            let v = rank * 1e9 + d + (s.z1 - z).abs() / 1e3;
            if v < score {
                score = v;
                best = Some(i);
            }
        }
        best
    };

    let mut feet: Vec<(f64, f64)> = vec![(0.0, 0.0); footings.len()];
    let mut foot_slot: HashMap<&str, usize> = HashMap::new();
    for (i, f) in footings.iter().enumerate() {
        foot_slot.insert(f.id.as_str(), i);
    }
    let mut plans: Vec<Option<Plan>> = (0..ids.len()).map(|_| None).collect();
    let mut plan_order: Vec<usize> = Vec::new();
    for (si, s) in supports.iter().enumerate() {
        let sl = slots[si];
        let plan = if s.kind == "column" {
            let h = holder(s.a, s.z0, si);
            let foot = match h {
                Some(hi) if supports[hi].kind != "beam" => None,
                _ => footing_under(s.a, s.z0),
            };
            Plan::Column { to: h, foot }
        } else if s.kind == "wall" {
            let l = dist(s.a, s.b);
            let n = js::max(1.0, (l / 100.0).ceil());
            let n = if n.is_finite() { n.min(1e6) as usize } else { 1 };
            let mut pieces = Vec::with_capacity(n);
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let p = [s.a[0] + (s.b[0] - s.a[0]) * t, s.a[1] + (s.b[1] - s.a[1]) * t];
                let h = holder(p, s.z0, si);
                let foot = match h {
                    Some(hi) if supports[hi].kind != "beam" => None,
                    _ => footing_under(p, s.z0),
                };
                pieces.push((p, h, foot));
            }
            let held = pieces.iter().any(|x| x.1.is_some() || x.2.is_some());
            Plan::Wall { pieces, held }
        } else {
            let l = dist(s.a, s.b);
            if !(l > 0.0) {
                Plan::Empty
            } else {
                let u = [(s.b[0] - s.a[0]) / l, (s.b[1] - s.a[1]) / l];
                let along = |p: Pt| (p[0] - s.a[0]) * u[0] + (p[1] - s.a[1]) * u[1];
                let mut under: Vec<BeamUnder> = Vec::new();
                let ha = holder(s.a, s.z1, si);
                let hb = holder(s.b, s.z1, si);
                if let Some(h) = ha {
                    under.push(BeamUnder { s: 0.0, h, p: s.a });
                }
                for (ci, c) in supports.iter().enumerate() {
                    if c.kind == "beam" || !reaches(c, s.z1, s.z1) || c.z0 >= s.z1 - 1.0 {
                        continue;
                    }
                    let mut p: Option<Pt> = None;
                    if c.kind == "column" {
                        if to_segment(c.a, s.a, s.b)[0] <= half(c) + PLAN_TOL {
                            p = Some(c.a);
                        }
                    } else {
                        let n = js::max(2.0, (dist(c.a, c.b) / 100.0).ceil());
                        let n = if n.is_finite() { n.min(1e6) as usize } else { 2 };
                        let mut best = f64::INFINITY;
                        for i in 0..=n {
                            let q = [c.a[0] + (c.b[0] - c.a[0]) * i as f64 / n as f64, c.a[1] + (c.b[1] - c.a[1]) * i as f64 / n as f64];
                            let d = to_segment(q, s.a, s.b)[0];
                            if d < best {
                                best = d;
                                p = Some(q);
                            }
                        }
                        if best > half(c) + 100.0 {
                            p = None;
                        }
                    }
                    let Some(p) = p else { continue };
                    let at = along(p);
                    if at <= half(c) + PLAN_TOL || at >= l - half(c) - PLAN_TOL {
                        continue;
                    }
                    if under.iter().all(|x| (x.s - at).abs() > MIN_SPAN) {
                        under.push(BeamUnder { s: at, h: ci, p });
                    }
                }
                if let Some(h) = hb {
                    under.push(BeamUnder { s: l, h, p: s.b });
                }
                under.sort_by(|x, y| x.s.partial_cmp(&y.s).unwrap_or(std::cmp::Ordering::Equal));
                Plan::Beam { under, ends: [ha.is_some(), hb.is_some()], len: l }
            }
        };
        if plans[sl].is_none() {
            plan_order.push(sl);
        }
        plans[sl] = Some(plan);
    }

    let targets = |plan: &Plan| -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        let mut add = |h: usize, v: &mut Vec<usize>| {
            let k = slots[h];
            if !v.contains(&k) {
                v.push(k);
            }
        };
        match plan {
            Plan::Empty => {}
            Plan::Column { to, .. } => {
                if let Some(h) = to {
                    add(*h, &mut v);
                }
            }
            Plan::Wall { pieces, .. } => {
                for x in pieces {
                    if let Some(h) = x.1 {
                        add(h, &mut v);
                    }
                }
            }
            Plan::Beam { under, .. } => {
                for x in under {
                    add(x.h, &mut v);
                }
            }
        }
        v
    };

    // 4. from the top down
    let mut waiting: Vec<i64> = vec![0; ids.len()];
    let tg: Vec<Vec<usize>> = (0..ids.len()).map(|sl| plans[sl].as_ref().map(&targets).unwrap_or_default()).collect();
    for &id in &plan_order {
        for &t in &tg[id] {
            if t != id {
                waiting[t] += 1;
            }
        }
    }
    let mut ready: Vec<usize> = (0..supports.len()).map(|i| slots[i]).filter(|&sl| waiting[sl] == 0).collect();
    let mut done: Vec<bool> = vec![false; ids.len()];
    // the support that made each slot's plan (the last one with that id)
    let mut owner_of: Vec<usize> = vec![0; ids.len()];
    for (si, &sl) in slots.iter().enumerate() {
        owner_of[sl] = si;
    }
    let mut feet_ref = feet.clone();
    let mut i = 0;
    while i < ready.len() {
        let id = ready[i];
        i += 1;
        let loads = inbox[id].clone();
        let sum = loads.iter().fold((0.0, 0.0), |t, q| (t.0 + q.d, t.1 + q.l));
        out[id].total_dead = sum.0;
        out[id].total_live = sum.1;
        done[id] = true;
        let s = &supports[owner_of[id]];
        let mut send = |to: usize, p: Pt, d: f64, l: f64, inbox: &mut Vec<Vec<Load>>| {
            let t = &supports[to];
            let at = if t.kind == "beam" { to_segment(p, t.a, t.b)[1] * dist(t.a, t.b) } else { 0.0 };
            inbox[slots[to]].push(Load { at, p, d, l });
        };
        if let Some(plan) = plans[id].as_ref() {
            match plan {
                Plan::Empty => {}
                Plan::Column { to, foot } => {
                    if let Some(t) = to {
                        send(*t, s.a, sum.0, sum.1, &mut inbox);
                    } else if let Some(ft) = foot {
                        feet_ref[*ft].0 += sum.0;
                        feet_ref[*ft].1 += sum.1;
                    } else if s.z0 > lowest + 500.0 {
                        findings.push(Finding {
                            code: "no-support",
                            id: s.id.clone(),
                            level: s.level.clone(),
                            kn: Some(sum.0 + sum.1),
                            at: None,
                        });
                    }
                }
                Plan::Wall { pieces, held } => {
                    let n = pieces.len();
                    let mut lost = 0.0;
                    for q in &loads {
                        let k = js::max(0.0, js::min((n - 1) as f64, (to_segment(q.p, s.a, s.b)[1] * n as f64).floor()));
                        let k = if k.is_finite() { k as usize } else { 0 };
                        let Some(x) = pieces.get(k) else { continue };
                        if let Some(h) = x.1 {
                            send(h, x.0, q.d, q.l, &mut inbox);
                        } else if let Some(ft) = x.2 {
                            feet_ref[ft].0 += q.d;
                            feet_ref[ft].1 += q.l;
                        } else {
                            lost += q.d + q.l;
                        }
                    }
                    if s.z0 > lowest + 500.0 && lost > 1e-9 {
                        findings.push(Finding {
                            code: if *held { "wall-part" } else { "no-support" },
                            id: s.id.clone(),
                            level: s.level.clone(),
                            kn: Some(lost),
                            at: None,
                        });
                    }
                }
                Plan::Beam { under, ends, len } => {
                    let l = *len;
                    let mut got: Vec<(f64, f64)> = vec![(0.0, 0.0); under.len()];
                    let mut missing = [0.0f64; 2];
                    for q in &loads {
                        if under.len() >= 2 {
                            let mut k = 0;
                            while k < under.len() - 2 && q.at > under[k + 1].s {
                                k += 1;
                            }
                            let r = (q.at - under[k].s) / (under[k + 1].s - under[k].s);
                            got[k].0 += q.d * (1.0 - r);
                            got[k].1 += q.l * (1.0 - r);
                            got[k + 1].0 += q.d * r;
                            got[k + 1].1 += q.l * r;
                        } else if under.len() == 1 {
                            let far = if under[0].s <= l / 2.0 { l } else { 0.0 };
                            let den = far - under[0].s;
                            let den = if den == 0.0 || den.is_nan() { 1.0 } else { den };
                            let r = js::max(0.0, js::min(1.0, (q.at - under[0].s) / den));
                            got[0].0 += q.d * (1.0 - r);
                            got[0].1 += q.l * (1.0 - r);
                            missing[usize::from(far != 0.0)] += (q.d + q.l) * r;
                        } else {
                            missing[0] += (q.d + q.l) * (1.0 - q.at / l);
                            missing[1] += (q.d + q.l) * q.at / l;
                        }
                    }
                    for (k, x) in under.iter().enumerate() {
                        send(x.h, x.p, got[k].0, got[k].1, &mut inbox);
                    }
                    for k in 0..2 {
                        if !ends[k] {
                            findings.push(Finding {
                                code: "beam-end",
                                id: s.id.clone(),
                                level: s.level.clone(),
                                kn: Some(missing[k]),
                                at: Some(if k == 0 { s.a } else { s.b }),
                            });
                        }
                    }
                }
            }
        }
        for &t in &tg[id] {
            waiting[t] -= 1;
            if waiting[t] == 0 && !done[t] {
                ready.push(t);
            }
        }
    }
    for (si, s) in supports.iter().enumerate() {
        let sl = slots[si];
        if done[sl] {
            continue;
        }
        findings.push(Finding { code: "loop", id: s.id.clone(), level: s.level.clone(), kn: None, at: None });
        let sum = inbox[sl].iter().fold((0.0, 0.0), |t, q| (t.0 + q.d, t.1 + q.l));
        out[sl].total_dead = sum.0;
        out[sl].total_live = sum.1;
    }

    let feet_out: Vec<FootingOut> = footings
        .iter()
        .map(|f| {
            let k = foot_slot.get(f.id.as_str()).copied().unwrap_or(0);
            let (dead, live) = feet_ref.get(k).copied().unwrap_or((0.0, 0.0));
            let total = dead + live;
            let m2 = f.width * f.length / 1e6;
            FootingOut {
                id: f.id.clone(),
                dead,
                live,
                total,
                pressure: if f.kind == "pilecap" || !(m2 > 0.0) { None } else { Some(total / m2) },
            }
        })
        .collect();
    let _ = &mut feet;
    TakedownResult {
        supports: ids.iter().zip(out).map(|(i, o)| (i.to_string(), o)).collect(),
        footings: feet_out,
        floors: floor_out,
        findings,
    }
}

fn pts(v: Option<&J>) -> Vec<Pt> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect(),
        _ => Vec::new(),
    }
}
fn pt(v: Option<&J>) -> Pt {
    [num(v.and_then(|p| p.get(0))), num(v.and_then(|p| p.get(1)))]
}
fn holes(v: Option<&J>) -> Vec<Vec<Pt>> {
    match v {
        Some(J::Array(a)) => a.iter().map(|h| pts(Some(h))).collect(),
        _ => Vec::new(),
    }
}
fn or0(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x }
}

impl TakedownInput {
    /// The input record of the JavaScript (as load-takedown-read.js makes it) as a [`TakedownInput`].
    pub fn from_json(v: &J) -> TakedownInput {
        let list = |k: &str| -> Vec<J> {
            match get(v, k) {
                Some(J::Array(a)) => a.clone(),
                _ => Vec::new(),
            }
        };
        TakedownInput {
            floors: list("floors")
                .iter()
                .map(|f| Floor {
                    id: sval(get(f, "id")),
                    level: sval(get(f, "level")),
                    outline: pts(get(f, "outline")),
                    holes: holes(get(f, "holes")),
                    top: num(get(f, "top")),
                    thickness: if truthy(get(f, "thickness")) { num(get(f, "thickness")) } else { 0.0 },
                    dead: if truthy(get(f, "dead")) { num(get(f, "dead")) } else { 0.0 },
                })
                .collect(),
            supports: list("supports")
                .iter()
                .map(|s| Support {
                    id: sval(get(s, "id")),
                    kind: sval(get(s, "kind")),
                    level: sval(get(s, "level")),
                    a: pt(get(s, "a")),
                    b: pt(get(s, "b")),
                    z0: num(get(s, "z0")),
                    z1: num(get(s, "z1")),
                    size: or0(num(get(s, "size"))),
                    self_weight: or0(num(get(s, "self"))),
                })
                .collect(),
            rooms: list("rooms")
                .iter()
                .map(|r| Room {
                    level: sval(get(r, "level")),
                    outline: pts(get(r, "outline")),
                    holes: holes(get(r, "holes")),
                    use_name: sval(get(r, "use")),
                })
                .collect(),
            uses: match get(v, "uses") {
                Some(J::Object(m)) => m.iter().map(|(k, x)| (k.clone(), num(Some(x)))).collect(),
                _ => Vec::new(),
            },
            live: if truthy(get(v, "live")) { num(get(v, "live")) } else { 0.0 },
            dead: if truthy(get(v, "dead")) { num(get(v, "dead")) } else { 0.0 },
            footings: list("footings")
                .iter()
                .map(|f| Footing {
                    id: sval(get(f, "id")),
                    level: sval(get(f, "level")),
                    at: pt(get(f, "at")),
                    width: num(get(f, "width")),
                    length: num(get(f, "length")),
                    angle: if truthy(get(f, "angle")) { num(get(f, "angle")) } else { 0.0 },
                    top: num(get(f, "top")),
                    kind: sval(get(f, "kind")),
                })
                .collect(),
            cell: if truthy(get(v, "cell")) { num(get(v, "cell")) } else { 0.0 },
        }
    }
}
