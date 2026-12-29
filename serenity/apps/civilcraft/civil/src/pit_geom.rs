//! pit-geom.js (0.17.0): the geometry of an open pit built from the block model (0.8 EG.27): the outline of every
//! bench, a haul ramp that winds down the pit wall at a set grade and width, and the pit cut into a ground. SI inside
//! (metres). A planning aid: the ramp is a sketch of where a road could go on the block model's stepped walls.

use crate::js::{JsMath, hypot, max, min, sort_by};
use crate::mining::Model;
use std::collections::HashMap;

/// One closed bench outline `{ pts, area, perimeter }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub pts: Vec<[f64; 2]>,
    pub area: f64,
    pub perimeter: f64,
}

fn turn(dx: i64, dy: i64, ex: i64, ey: i64) -> i32 {
    let c = dx * ey - dy * ex;
    if c > 0 {
        0
    } else if c == 0 {
        1
    } else {
        2
    }
}
fn simplify(ring: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let n = ring.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q, r) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        if (q.0 - p.0) * (r.1 - q.1) - (q.1 - p.1) * (r.0 - q.0) != 0 {
            out.push(q);
        }
    }
    out
}

/// `benchLoops(model, mined, k)`: the boundary edges between mined and unmined cells of layer k joined into closed loops
/// (counter-clockwise, interior on the left): outer loops first (largest first), holes after.
pub fn bench_loops(model: &Model, mined: &[u8], k: usize) -> Vec<Loop> {
    let (nx, ny) = (model.nx as i64, model.ny as i64);
    let is = |i: i64, j: i64| -> bool {
        i >= 0 && j >= 0 && i < nx && j < ny && mined.get(model.index(i as usize, j as usize, k)).copied() == Some(1)
    };
    // edges [a0, b0, a1, b1] and a "used" flag; the start vertices in the order the JavaScript's Map holds them
    let mut edges: Vec<[i64; 4]> = Vec::new();
    let mut used: Vec<bool> = Vec::new();
    let mut order: Vec<Vec<usize>> = Vec::new();
    let mut key_of: HashMap<(i64, i64), usize> = HashMap::new();
    let mut add = |a0: i64, b0: i64, a1: i64, b1: i64| {
        let slot = *key_of.entry((a0, b0)).or_insert_with(|| {
            order.push(Vec::new());
            order.len() - 1
        });
        edges.push([a0, b0, a1, b1]);
        used.push(false);
        order[slot].push(edges.len() - 1);
    };
    for j in 0..ny {
        for i in 0..nx {
            if !is(i, j) {
                continue;
            }
            if !is(i, j - 1) {
                add(i, j, i + 1, j);
            }
            if !is(i + 1, j) {
                add(i + 1, j, i + 1, j + 1);
            }
            if !is(i, j + 1) {
                add(i + 1, j + 1, i, j + 1);
            }
            if !is(i - 1, j) {
                add(i, j + 1, i, j);
            }
        }
    }
    let mut loops: Vec<Loop> = Vec::new();
    for list in &order {
        for &e0 in list {
            if used[e0] {
                continue;
            }
            let mut ring: Vec<(i64, i64)> = Vec::new();
            let mut e = Some(e0);
            let mut guard = 0usize;
            while let Some(ei) = e {
                if used[ei] || guard >= 1_000_000 {
                    break;
                }
                guard += 1;
                used[ei] = true;
                let ed = edges[ei];
                ring.push((ed[0], ed[1]));
                let next: &[usize] = key_of.get(&(ed[2], ed[3])).map_or(&[], |&s| order[s].as_slice());
                let (dx, dy) = (ed[2] - ed[0], ed[3] - ed[1]);
                let mut free: Vec<usize> = next.iter().copied().filter(|&n| !used[n]).collect();
                free.sort_by_key(|&n| turn(dx, dy, edges[n][2] - edges[n][0], edges[n][3] - edges[n][1]));
                e = free.first().copied();
            }
            if ring.len() < 4 {
                continue;
            }
            let pts: Vec<[f64; 2]> = simplify(&ring)
                .iter()
                .map(|&(a, b)| [model.origin[0] + a as f64 * model.size[0], model.origin[1] + b as f64 * model.size[1]])
                .collect();
            let (mut area, mut perimeter) = (0.0, 0.0);
            for i in 0..pts.len() {
                let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                area += p[0] * q[1] - q[0] * p[1];
                perimeter += hypot(q[0] - p[0], q[1] - p[1]);
            }
            loops.push(Loop { pts, area: area / 2.0, perimeter });
        }
    }
    sort_by(&mut loops, |a, b| if (a.area > 0.0) == (b.area > 0.0) { b.area.abs() - a.area.abs() } else { b.area - a.area });
    loops
}

/// `columnFloors(model, mined)`: the bottom of the lowest mined block of each column (index i + nx * j), NaN where nothing is mined.
pub fn column_floors(model: &Model, mined: &[u8]) -> Vec<f64> {
    let mut f = vec![f64::NAN; model.nx * model.ny];
    for j in 0..model.ny {
        for i in 0..model.nx {
            for k in 0..model.nz {
                if mined.get(model.index(i, j, k)).is_some_and(|m| *m != 0) {
                    f[i + model.nx * j] = model.origin[2] + k as f64 * model.size[2];
                    break;
                }
            }
        }
    }
    f
}

/// `slopeWithRamp(slope, benchHeight, width)`: the overall slope (radians) with a ramp lane on every bench.
pub fn slope_with_ramp(slope: f64, bench_height: f64, width: f64) -> f64 {
    (bench_height / (bench_height / slope.jtan() + max(0.0, width))).jatan()
}

fn unit(x: f64, y: f64) -> [f64; 2] {
    let h = hypot(x, y);
    let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    [x / l, y / l]
}
/// `inset(pts, d)`: the loop moved `d` to its inside (left of travel). Rectilinear loops only.
pub fn inset(pts: &[[f64; 2]], d: f64) -> Vec<[f64; 2]> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (p, q, r) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (a, b) = (unit(q[0] - p[0], q[1] - p[1]), unit(r[0] - q[0], r[1] - q[1]));
            let (n0, n1) = ([-a[1], a[0]], [-b[1], b[0]]);
            let den = 1.0 + n0[0] * n1[0] + n0[1] * n1[1];
            let s = if den > 1e-9 { d / den } else { d };
            [q[0] + (n0[0] + n1[0]) * s, q[1] + (n0[1] + n1[1]) * s]
        })
        .collect()
}

/// The nearest point on a closed loop: distance along the loop, the point, its distance.
#[derive(Clone, Copy, Debug)]
struct Near {
    d: f64,
    p: [f64; 2],
    dist: f64,
}
fn nearest_on(pts: &[[f64; 2]], x: f64, y: f64) -> Option<Near> {
    let mut best: Option<Near> = None;
    let mut acc = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let l = hypot(b[0] - a[0], b[1] - a[1]);
        if l > 0.0 {
            let u = max(0.0, min(1.0, ((x - a[0]) * (b[0] - a[0]) + (y - a[1]) * (b[1] - a[1])) / (l * l)));
            let p = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            let dist = hypot(p[0] - x, p[1] - y);
            if best.is_none_or(|bb| dist < bb.dist) {
                best = Some(Near { d: acc + u * l, p, dist });
            }
        }
        acc += l;
    }
    best
}
fn loop_length(pts: &[[f64; 2]]) -> f64 {
    pts.iter().enumerate().fold(0.0, |s, (i, p)| {
        let q = pts[(i + 1) % pts.len()];
        s + hypot(q[0] - p[0], q[1] - p[1])
    })
}
/// `walk(pts, d, from, to, out)`: appends the loop's vertices from distance `from` to `to` (to > from), end points included.
fn walk(pts: &[[f64; 2]], from: f64, to: f64, out: &mut Vec<[f64; 2]>) {
    let per = loop_length(pts);
    let at = |s: f64| -> [f64; 2] {
        let s = ((s % per) + per) % per;
        let mut acc = 0.0;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let l = hypot(b[0] - a[0], b[1] - a[1]);
            if s <= acc + l || i == pts.len() - 1 {
                let u = if l != 0.0 && !l.is_nan() { (s - acc) / l } else { 0.0 };
                return [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            }
            acc += l;
        }
        pts.first().copied().unwrap_or([f64::NAN, f64::NAN])
    };
    out.push(at(from));
    let mut lap = (from / per).floor();
    let last = (to / per).floor();
    while lap <= last {
        let mut acc = lap * per;
        for i in 0..pts.len() {
            if acc > from + 1e-9 && acc < to - 1e-9 {
                out.push(pts[i]);
            }
            let q = pts[(i + 1) % pts.len()];
            acc += hypot(q[0] - pts[i][0], q[1] - pts[i][1]);
        }
        lap += 1.0;
    }
    out.push(at(to));
}

fn poly_area(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let q = p[(i + 1) % p.len()];
        a += p[i][0] * q[1] - q[0] * p[i][1];
    }
    a / 2.0
}
fn bbox_extent(p: &[[f64; 2]]) -> [f64; 2] {
    let ext = |c: usize| {
        let mx = p.iter().fold(f64::NEG_INFINITY, |m, q| max(m, q[c]));
        let mn = p.iter().fold(f64::INFINITY, |m, q| min(m, q[c]));
        mx - mn
    };
    [ext(0), ext(1)]
}

/// One bench of a ramp.
#[derive(Clone, Debug, PartialEq)]
pub struct RampBench {
    pub level: usize,
    pub run: f64,
    pub perimeter: f64,
    pub laps: f64,
    pub ring_ok: bool,
    pub width_ok: bool,
    pub z_top: f64,
    pub z_bot: f64,
}
/// What `rampRoute` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct RampRoute {
    pub pts: Vec<[f64; 3]>,
    pub length: f64,
    pub drop: f64,
    pub benches: Vec<RampBench>,
    pub flags: Vec<String>,
    /// absent when the route is the early 'noRamp' answer
    pub grade: Option<f64>,
    pub width: Option<f64>,
}

/// The JavaScript throws a TypeError when the lane has no edge with a length (`nearestOn` answers null): the Err.
pub const NO_NEAREST: &str = "nearestOn: the lane has no edge with a length";

/// `rampRoute(model, mined, { grade, width, start })`: a ramp from the rim to the floor, down the wall of each bench for the
/// run the grade needs, then in to the next bench's wall. Flags: 'wraps', 'ring-narrow', 'noRamp', 'floor-narrow'.
pub fn ramp_route(model: &Model, mined: &[u8], grade: f64, width: f64, start: Option<(f64, f64)>) -> Result<RampRoute, &'static str> {
    let mut flags: Vec<String> = Vec::new();
    let dz = model.size[2];
    let mut levels: Vec<usize> = Vec::new();
    for k in (0..model.nz).rev() {
        let mut any = false;
        'scan: for j in 0..model.ny {
            for i in 0..model.nx {
                if mined.get(model.index(i, j, k)).is_some_and(|m| *m != 0) {
                    any = true;
                    break 'scan;
                }
            }
        }
        if any {
            levels.push(k);
        }
    }
    if levels.is_empty() || !(grade > 0.0) {
        return Ok(RampRoute {
            pts: Vec::new(),
            length: 0.0,
            drop: 0.0,
            benches: Vec::new(),
            flags: vec!["noRamp".into()],
            grade: None,
            width: None,
        });
    }
    let mut loops: HashMap<usize, Loop> = HashMap::new();
    for &k in &levels {
        if let Some(o) = bench_loops(model, mined, k).into_iter().find(|l| l.area > 0.0) {
            loops.insert(k, o);
        }
    }
    let run = dz / grade;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut benches: Vec<RampBench> = Vec::new();
    let mut cur: Option<[f64; 2]> = None;
    for (li, &k) in levels.iter().enumerate() {
        let Some(l) = loops.get(&k) else { continue };
        let lane = inset(&l.pts, width / 2.0);
        let area = poly_area(&lane);
        let ext = bbox_extent(&l.pts);
        let width_ok = area > 0.0 && l.area > 0.0 && min(ext[0], ext[1]) >= width;
        let s0 = if let Some(c) = cur {
            nearest_on(&lane, c[0], c[1]).ok_or(NO_NEAREST)?.d
        } else if let Some(s) = start {
            nearest_on(&lane, s.0, s.1).ok_or(NO_NEAREST)?.d
        } else {
            let mut bi = 0usize;
            for (i, p) in lane.iter().enumerate() {
                if p[1] < lane[bi][1] - 1e-9 || ((p[1] - lane[bi][1]).abs() < 1e-9 && p[0] < lane[bi][0]) {
                    bi = i;
                }
            }
            lane.iter().take(bi).enumerate().fold(0.0, |s, (i, p)| s + hypot(lane[i + 1][0] - p[0], lane[i + 1][1] - p[1]))
        };
        let per = loop_length(&lane);
        let z_top = model.origin[2] + (k + 1) as f64 * dz;
        let z_bot = model.origin[2] + k as f64 * dz;
        let mut seg: Vec<[f64; 2]> = Vec::new();
        walk(&lane, s0, s0 + run, &mut seg);
        let mut acc = 0.0;
        for i in 0..seg.len() {
            if i > 0 {
                acc += hypot(seg[i][0] - seg[i - 1][0], seg[i][1] - seg[i - 1][1]);
            }
            let rr = if run == 0.0 || run.is_nan() { 1.0 } else { run };
            pts.push([seg[i][0], seg[i][1], z_top - dz * min(1.0, acc / rr)]);
        }
        let mut ring_ok = true;
        if k > 0 {
            let lower = k - 1;
            for p in &seg {
                let i = ((p[0] - model.origin[0]) / model.size[0]).floor();
                let j = ((p[1] - model.origin[1]) / model.size[1]).floor();
                if i >= 0.0
                    && j >= 0.0
                    && i < model.nx as f64
                    && j < model.ny as f64
                    && mined.get(model.index(i as usize, j as usize, lower)).is_some_and(|m| *m != 0)
                {
                    ring_ok = false;
                    break;
                }
            }
        }
        let laps = if per > 0.0 { run / per } else { f64::INFINITY };
        if laps > 1.0 + 1e-9 && !flags.iter().any(|f| f == "wraps") {
            flags.push("wraps".into());
        }
        if !ring_ok && !flags.iter().any(|f| f == "ring-narrow") {
            flags.push("ring-narrow".into());
        }
        let is_last = li == levels.len() - 1;
        if is_last && !width_ok {
            flags.push("floor-narrow".into());
        }
        benches.push(RampBench {
            level: k,
            run,
            perimeter: per,
            laps,
            ring_ok,
            width_ok: if is_last { width_ok } else { true },
            z_top,
            z_bot,
        });
        cur = seg.last().copied();
    }
    let mut length = 0.0;
    for i in 1..pts.len() {
        length += crate::js::hypot3(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1], pts[i][2] - pts[i - 1][2]);
    }
    let drop = if pts.is_empty() { 0.0 } else { pts[0][2] - pts[pts.len() - 1][2] };
    Ok(RampRoute { pts, length, drop, benches, flags, grade: Some(grade), width: Some(width) })
}

/// A node of the cut ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutNode {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub ground: f64,
    pub a: i64,
    pub b: i64,
}
/// What `cutNodes` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct CutNodes {
    pub nodes: Vec<CutNode>,
    /// `box`: x0, y0, x1, y1
    pub bbox: [f64; 4],
    pub dug: f64,
    pub below_top: bool,
    pub nx: i64,
    pub ny: i64,
    pub margin: i64,
}
/// `cutNodes(model, mined, groundAt, { margin })`: the grid of nodes over the pit (and a margin) with the pit cut into the
/// ground: a node's height is the lower of the ground there and the average of its neighbouring columns. `ground_at`
/// gives the ground height or None where it is not known (such nodes are left out).
pub fn cut_nodes(model: &Model, mined: &[u8], ground_at: impl Fn(f64, f64) -> Option<f64>, margin: i64) -> CutNodes {
    let (nx, ny) = (model.nx as i64, model.ny as i64);
    let (size, origin) = (model.size, model.origin);
    let floor = column_floors(model, mined);
    let top_z = origin[2] + model.nz as f64 * size[2];
    let g = |x: f64, y: f64| ground_at(x, y).filter(|z| z.is_finite());
    let mut nodes = Vec::new();
    let (mut dug, mut below_top) = (0.0, false);
    let col = |i: i64, j: i64, gz: f64| -> f64 {
        if i >= 0 && j >= 0 && i < nx && j < ny {
            let f = floor[(i + nx * j) as usize];
            if f.is_finite() {
                return min(gz, f);
            }
        }
        gz
    };
    for b in -margin..=(ny + margin) {
        for a in -margin..=(nx + margin) {
            let x = origin[0] + a as f64 * size[0];
            let y = origin[1] + b as f64 * size[1];
            let Some(gz) = g(x, y) else { continue };
            let vals = [col(a - 1, b - 1, gz), col(a, b - 1, gz), col(a - 1, b, gz), col(a, b, gz)];
            let z = min(gz, vals.iter().fold(0.0, |s, v| s + v) / 4.0);
            nodes.push(CutNode { x, y, z, ground: gz, a, b });
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let f = floor[(i + nx * j) as usize];
            if !f.is_finite() {
                continue;
            }
            let cx = origin[0] + (i as f64 + 0.5) * size[0];
            let cy = origin[1] + (j as f64 + 0.5) * size[1];
            let Some(gz) = g(cx, cy) else { continue };
            dug += max(0.0, gz - min(gz, f)) * size[0] * size[1];
            if gz - top_z > size[2] + 1e-9 {
                below_top = true;
            }
        }
    }
    CutNodes {
        nodes,
        bbox: [
            origin[0] - margin as f64 * size[0],
            origin[1] - margin as f64 * size[1],
            origin[0] + (nx + margin) as f64 * size[0],
            origin[1] + (ny + margin) as f64 * size[1],
        ],
        dug,
        below_top,
        nx: nx + 2 * margin + 1,
        ny: ny + 2 * margin + 1,
        margin,
    }
}
