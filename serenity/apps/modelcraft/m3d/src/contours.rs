//! contours.js — outlines of a solid at levels (0.13 MW.57). Every triangle is cut by each level plane, the cuts are
//! chained into loops by the mesh edge each one crosses (never by nearest points), and the loops can be laid flat.
//!
//! Levels: `lowest` starts one spacing above the lowest point; `first` starts there; level k is start + k × spacing (a
//! product, so no drift); generated levels stop below the highest point; an explicit list is cut as given, in order.
//! More than `max` (2000) levels are refused before any work ([`ContourError::TooMany`]). A vertex exactly on the plane
//! counts as above it. Points are welded to 1e-7 of the largest size to find shared edges.
//!
//! Spec gap: the JS `progress` / `stop` callbacks (called every 50 000 triangles) are `progress` / `stop` closures in
//! [`SliceOpts`] with the same cadence; an early `stop` returns an empty list there too.

use std::collections::HashMap;

use crate::anim_math::{M16, V3};
use crate::mesh_ws::Mesh;

pub type Tri = [V3; 3];

/// The errors the JS throws (`code` and the extra fields it attaches).
#[derive(Clone, Debug, PartialEq)]
pub enum ContourError {
    /// 'spacing': spacing must be above zero
    Spacing,
    /// 'first': first level must be a number
    First,
    /// 'axis': axis must be x, y or z
    Axis,
    /// 'too_many': too many levels (count, max)
    TooMany { count: f64, max: f64 },
}

impl ContourError {
    pub fn code(&self) -> &'static str {
        match self {
            ContourError::Spacing => "spacing",
            ContourError::First => "first",
            ContourError::Axis => "axis",
            ContourError::TooMany { .. } => "too_many",
        }
    }
    /// The developer message the JS error carries.
    pub fn message(&self) -> &'static str {
        match self {
            ContourError::Spacing => "spacing must be above zero",
            ContourError::First => "first level must be a number",
            ContourError::Axis => "axis must be x, y or z",
            ContourError::TooMany { .. } => "too many levels",
        }
    }
}

fn axis_index(a: &str) -> Option<usize> {
    match a {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

/// The triangles of a mesh in world coordinates (the matrix, column-major, when given).
pub fn tris_of_mesh(mesh: &Mesh, m: Option<&M16>) -> Vec<Tri> {
    let t = mesh.triangulate(false);
    let at = |h: i32| -> V3 {
        let p = mesh.pos(mesh.half_edge_vertex(h));
        match m {
            Some(m) => [
                m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
                m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
                m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
            ],
            None => p,
        }
    };
    (0..t.n).map(|k| [at(t.tri[k * 3]), at(t.tri[k * 3 + 1]), at(t.tri[k * 3 + 2])]).collect()
}

/// What the level request says. `levels`: an explicit list (kept as given, non-finite ones dropped).
#[derive(Clone, Debug)]
pub struct LevelOpts {
    /// "x" | "y" | "z" (default z)
    pub axis: String,
    pub spacing: f64,
    /// `first`: None = 'lowest' (or not given)
    pub first: Option<f64>,
    pub levels: Option<Vec<f64>>,
    pub max: f64,
}
impl Default for LevelOpts {
    fn default() -> LevelOpts {
        LevelOpts { axis: "z".into(), spacing: f64::NAN, first: None, levels: None, max: 2000.0 }
    }
}

/// How many levels a spacing and start make between the lowest and highest point (no cutting).
pub fn count_levels(lo: f64, hi: f64, o: &LevelOpts) -> Result<f64, ContourError> {
    let sp = o.spacing;
    if !(sp > 0.0) || !sp.is_finite() {
        return Err(ContourError::Spacing);
    }
    let start = o.first.unwrap_or(lo + sp);
    if !start.is_finite() {
        return Err(ContourError::First);
    }
    let eps = 1e-9 * crate::js::max(1.0, (hi - lo).abs());
    Ok(if hi - eps > start { ((hi - eps - start) / sp).floor() + 1.0 } else { 0.0 })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub levels: Vec<f64>,
    pub lo: f64,
    pub hi: f64,
}

/// The levels a request makes, without cutting. Errors: `Axis`, `Spacing`, `First`, `TooMany`.
pub fn plan_levels(tris: &[Tri], o: &LevelOpts) -> Result<Planned, ContourError> {
    let a = axis_index(&o.axis).ok_or(ContourError::Axis)?;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for t in tris {
        for p in t {
            let v = p[a];
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
        }
    }
    if !(lo <= hi) {
        return Ok(Planned { levels: Vec::new(), lo: 0.0, hi: 0.0 });
    }
    if let Some(l) = &o.levels {
        if l.len() as f64 > o.max {
            return Err(ContourError::TooMany { count: l.len() as f64, max: o.max });
        }
        return Ok(Planned { levels: l.iter().copied().filter(|x| x.is_finite()).collect(), lo, hi });
    }
    let count = count_levels(lo, hi, o)?;
    if count > o.max {
        return Err(ContourError::TooMany { count, max: o.max });
    }
    let start = o.first.unwrap_or(lo + o.spacing);
    let levels = (0..count as usize).map(|k| start + k as f64 * o.spacing).collect();
    Ok(Planned { levels, lo, hi })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub pts: Vec<V3>,
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub level: f64,
    pub n: usize,
    pub loops: Vec<Loop>,
}

#[derive(Default)]
pub struct SliceOpts<'a> {
    pub levels: Option<LevelOpts>,
    /// `progress(done, total)`
    pub progress: Option<&'a dyn Fn(usize, usize)>,
    /// `stop()` returning true ends early
    pub stop: Option<&'a dyn Fn() -> bool>,
}

#[derive(Clone)]
struct Hit {
    key: f64,
    p: V3,
}

/// Cut the triangles at the levels.
pub fn slice_levels(tris: &[Tri], lo: &LevelOpts, so: &SliceOpts) -> Result<Vec<Level>, ContourError> {
    let a = axis_index(&lo.axis).ok_or(ContourError::Axis)?;
    let levels = plan_levels(tris, lo)?.levels;
    if levels.is_empty() {
        return Ok(Vec::new());
    }
    let mut size = 0.0f64;
    for t in tris {
        for p in t {
            for c in p {
                size = crate::js::max(size, c.abs());
            }
        }
    }
    let q = 1e-7 * crate::js::max(size, 1e-12);
    let mut ids: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut pos: Vec<V3> = Vec::new();
    fn vid(ids: &mut HashMap<(i64, i64, i64), usize>, pos: &mut Vec<V3>, q: f64, p: V3) -> usize {
        let k = (crate::js::round(p[0] / q) as i64, crate::js::round(p[1] / q) as i64, crate::js::round(p[2] / q) as i64);
        *ids.entry(k).or_insert_with(|| {
            pos.push(p);
            pos.len() - 1
        })
    }
    let mut segs: Vec<Vec<[Hit; 2]>> = levels.iter().map(|_| Vec::new()).collect();
    let l0 = levels[0];
    let dl = if levels.len() > 1 { (levels[levels.len() - 1] - l0) / (levels.len() - 1) as f64 } else { 0.0 };
    let total = tris.len();
    for (ti, t) in tris.iter().enumerate() {
        if let Some(pr) = so.progress {
            if ti % 50000 == 0 {
                pr(ti, total);
                if so.stop.is_some_and(|s| s()) {
                    return Ok(Vec::new());
                }
            }
        }
        let v = [vid(&mut ids, &mut pos, q, t[0]), vid(&mut ids, &mut pos, q, t[1]), vid(&mut ids, &mut pos, q, t[2])];
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let h = [pos[v[0]][a], pos[v[1]][a], pos[v[2]][a]];
        let zmin = crate::js::min(crate::js::min(h[0], h[1]), h[2]);
        let zmax = crate::js::max(crate::js::max(h[0], h[1]), h[2]);
        let (mut k0, mut k1) = (0usize, levels.len() - 1);
        if lo.levels.is_none() && dl > 0.0 {
            k0 = crate::js::max(0.0, ((zmin - l0) / dl).floor() - 1.0) as usize;
            k1 = crate::js::min((levels.len() - 1) as f64, ((zmax - l0) / dl).ceil() + 1.0) as usize;
        }
        for k in k0..=k1 {
            if k >= levels.len() {
                break;
            }
            let l = levels[k];
            if l < zmin || l > zmax {
                continue;
            }
            let up = [h[0] >= l, h[1] >= l, h[2] >= l];
            let n = up.iter().filter(|x| **x).count();
            if n == 0 || n == 3 {
                continue;
            }
            let mut hits: Vec<Hit> = Vec::new();
            for e in 0..3 {
                let (i, j) = (e, (e + 1) % 3);
                if up[i] == up[j] {
                    continue;
                }
                let (aa, bb) = (v[i], v[j]);
                let (lo_i, hi_i) = (aa.min(bb), aa.max(bb));
                let (pa, pb, za, zb) = (pos[aa], pos[bb], h[i], h[j]);
                let s = (l - za) / (zb - za);
                let mut p = if zb == l {
                    pb
                } else if za == l {
                    pa
                } else {
                    [pa[0] + (pb[0] - pa[0]) * s, pa[1] + (pb[1] - pa[1]) * s, pa[2] + (pb[2] - pa[2]) * s]
                };
                p[a] = l;
                hits.push(Hit { key: lo_i as f64 * 4294967296.0 + hi_i as f64, p });
            }
            if hits.len() == 2 {
                let b = hits.pop();
                let a0 = hits.pop();
                if let (Some(a0), Some(b)) = (a0, b) {
                    segs[k].push([a0, b]);
                }
            }
        }
    }
    if let Some(pr) = so.progress {
        pr(total, total);
    }
    let mut out = Vec::new();
    for k in 0..levels.len() {
        if so.stop.is_some_and(|s| s()) {
            break;
        }
        out.push(Level { level: levels[k], n: k + 1, loops: chain(&segs[k]) });
    }
    Ok(out)
}

/// Chain segments into loops through the shared edge keys; open chains start from an edge used once.
fn chain(segs: &[[Hit; 2]]) -> Vec<Loop> {
    // adjacency in the order edge keys first appear (a JS Map)
    let mut order: Vec<u64> = Vec::new();
    let mut adj: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for e in s {
            let k = e.key.to_bits();
            adj.entry(k)
                .or_insert_with(|| {
                    order.push(k);
                    Vec::new()
                })
                .push(i);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut loops: Vec<Option<Loop>> = Vec::new();
    let walk = |i0: usize, start_key: f64, used: &mut Vec<bool>| -> Vec<V3> {
        let mut pts: Vec<V3> = Vec::new();
        let mut i = i0;
        let mut key = start_key;
        loop {
            used[i] = true;
            let s = &segs[i];
            let from = if s[0].key == key { 0 } else { 1 };
            let to = 1 - from;
            if pts.is_empty() {
                pts.push(s[from].p);
            }
            pts.push(s[to].p);
            key = s[to].key;
            let next = adj.get(&key.to_bits()).and_then(|l| l.iter().copied().find(|j| !used[*j]));
            match next {
                Some(n) => i = n,
                None => break,
            }
        }
        pts
    };
    for k in &order {
        let l = &adj[k];
        if l.len() == 1 && !used[l[0]] {
            let pts = walk(l[0], f64::from_bits(*k), &mut used);
            loops.push(finish(&pts, false));
        }
    }
    for i in 0..segs.len() {
        if !used[i] {
            let pts = walk(i, segs[i][0].key, &mut used);
            loops.push(finish(&pts, true));
        }
    }
    loops.into_iter().flatten().collect()
}

fn close_to(l: &V3, p: &V3) -> bool {
    (l[0] - p[0]).abs() + (l[1] - p[1]).abs() + (l[2] - p[2]).abs() <= 1e-12
}

fn finish(pts: &[V3], closed: bool) -> Option<Loop> {
    let mut out: Vec<V3> = Vec::new();
    for p in pts {
        match out.last() {
            Some(l) if close_to(l, p) => {}
            _ => out.push(*p),
        }
    }
    if closed && out.len() > 1 {
        let (f, l) = (out[0], out[out.len() - 1]);
        if close_to(&l, &f) {
            out.pop();
        }
    }
    if out.len() < if closed { 3 } else { 2 } {
        return None;
    }
    Some(Loop { pts: out, closed })
}

fn d3(p: &V3, q: &V3) -> f64 {
    crate::js::hypot(&[p[0] - q[0], p[1] - q[1], p[2] - q[2]])
}

/// Join open chains whose ends are within `tol` (greedy, nearest first, a chain's own ends too) → (loops, open count).
pub fn join_open(loops: &[Loop], tol: f64) -> (Vec<Loop>, usize) {
    let closed: Vec<Loop> = loops.iter().filter(|l| l.closed).cloned().collect();
    let mut chains: Vec<Vec<V3>> = loops.iter().filter(|l| !l.closed).map(|l| l.pts.clone()).collect();
    let mut out: Vec<Loop> = Vec::new();
    while let Some(mut c) = chains.pop() {
        let mut done = false;
        loop {
            if c.len() > 2 && d3(&c[0], &c[c.len() - 1]) <= tol {
                out.push(Loop { pts: c.clone(), closed: true });
                done = true;
                break;
            }
            let mut best: Option<(usize, u8)> = None;
            let mut bd = tol;
            for (i, o) in chains.iter().enumerate() {
                let cases: [(V3, V3, u8); 4] =
                    [(c[c.len() - 1], o[0], 0), (c[c.len() - 1], o[o.len() - 1], 1), (c[0], o[o.len() - 1], 2), (c[0], o[0], 3)];
                for (x, y, how) in cases {
                    let d = d3(&x, &y);
                    if d <= bd {
                        bd = d;
                        best = Some((i, how));
                    }
                }
            }
            let Some((i, how)) = best else { break };
            let o = chains.remove(i);
            let rev: Vec<V3> = o.iter().rev().copied().collect();
            c = match how {
                0 => [c, o].concat(),
                1 => [c, rev].concat(),
                2 => [o, c].concat(),
                _ => [rev, c].concat(),
            };
        }
        if !done {
            out.push(Loop { pts: c, closed: false });
        }
    }
    let fixed: Vec<Loop> = out
        .into_iter()
        .filter_map(|l| {
            if l.closed {
                // `pts.slice(0, d <= 1e-12 ? -1 : undefined)`
                let cut = d3(&l.pts[0], &l.pts[l.pts.len() - 1]) <= 1e-12;
                let end = if cut { l.pts.len() - 1 } else { l.pts.len() };
                finish(&l.pts[..end], true)
            } else {
                Some(l)
            }
        })
        .collect();
    let open = fixed.iter().filter(|l| !l.closed).count();
    let mut all = closed;
    all.extend(fixed);
    (all, open)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: V3,
    pub text: String,
    pub height: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub level: f64,
    pub n: usize,
    pub loops: Vec<Loop>,
    pub label: Label,
    pub min: V3,
    pub max: V3,
}

/// Every level's loops moved to the ground (z = 0), side by side in rows, each level as one piece.
/// Plane coordinates: axis z → (x, y); x → (y, z); y → (x, z). `text_height` 0/None = by rule.
/// An unknown axis name is not an error here (the JS reads `AX[axis]` as `undefined` and takes the x–z plane).
pub fn lay_flat(levels: &[Level], gap: f64, axis: &str, text_height: Option<f64>) -> Vec<Flat> {
    let uv: [usize; 2] = match axis_index(axis) {
        Some(2) => [0, 1],
        Some(0) => [1, 2],
        _ => [0, 2],
    };
    struct Piece<'a> {
        l: &'a Level,
        x0: f64,
        y0: f64,
        w: f64,
        h: f64,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for l in levels {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for lp in &l.loops {
            for p in &lp.pts {
                x0 = crate::js::min(x0, p[uv[0]]);
                x1 = crate::js::max(x1, p[uv[0]]);
                y0 = crate::js::min(y0, p[uv[1]]);
                y1 = crate::js::max(y1, p[uv[1]]);
            }
        }
        if x0 <= x1 {
            pieces.push(Piece { l, x0, y0, w: x1 - x0, h: y1 - y0 });
        }
    }
    if pieces.is_empty() {
        return Vec::new();
    }
    let mut big = f64::NEG_INFINITY;
    for p in &pieces {
        big = crate::js::max(big, crate::js::max(p.w, p.h));
    }
    let th = match text_height {
        Some(t) if t != 0.0 && !t.is_nan() => t,
        _ => crate::js::max(gap * 0.6, big * 0.06),
    };
    let band = th * 1.6;
    let mut area = 0.0;
    for p in &pieces {
        area += (p.w + gap) * (p.h + gap + band);
    }
    let mut maxw = f64::NEG_INFINITY;
    for p in &pieces {
        maxw = crate::js::max(maxw, p.w);
    }
    let row_w = crate::js::max(maxw, area.sqrt() * 1.3);
    let mut out = Vec::new();
    let (mut cx, mut cy, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    for p in &pieces {
        if cx > 0.0 && cx + p.w > row_w {
            cx = 0.0;
            cy += row_h + gap;
            row_h = 0.0;
        }
        let dx = cx - p.x0;
        let dy = cy + band - p.y0;
        let loops =
            p.l.loops
                .iter()
                .map(|l| Loop { closed: l.closed, pts: l.pts.iter().map(|pt| [pt[uv[0]] + dx, pt[uv[1]] + dy, 0.0]).collect() })
                .collect();
        out.push(Flat {
            level: p.l.level,
            n: p.l.n,
            loops,
            label: Label { at: [cx + p.w / 2.0, cy + band * 0.15, 0.0], text: p.l.n.to_string(), height: th },
            min: [cx, cy, 0.0],
            max: [cx + p.w, cy + band + p.h, 0.0],
        });
        cx += p.w + gap;
        row_h = crate::js::max(row_h, p.h + band);
    }
    out
}
