//! cam-deburr.js (0.17.0, MW.1783): the geometry of Deburr that does not need the part's model: where the cutter stands to break
//! an edge ([`place_at`]), edges joined into chains ([`chain_edges`], [`chain_path`]), the trimming against the rest of the part
//! ([`surface_guard`], [`split_path`]) and the cutter check ([`deburr_cutter`]). `edgeLine`, `findDeburr`, `chainOfEdge`,
//! `leftOut` and `opDeburr` read the machine model (`machineModel` of cam.js) or the operation context and are not ported here.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashMap;

/// A point or a vector in space.
pub type P3 = [f64; 3];
const DEG: f64 = std::f64::consts::PI / 180.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;
/// How much deeper than the break the tool may touch the part anywhere else (mm).
pub const EXTRA: f64 = 0.02;
/// `DEBURR_MAX`: points along the edges, samples over the surface.
pub const DEBURR_MAX_POINTS: f64 = 200_000.0;
pub const DEBURR_MAX_SAMPLES: f64 = 600_000.0;

pub(crate) fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn mul(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(crate) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn len(a: P3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
pub(crate) fn unit(a: P3) -> P3 {
    let l = len(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 0.0] }
}
pub(crate) fn clamp(v: f64, a: f64, b: f64) -> f64 {
    js::max(a, js::min(b, v))
}
fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn nan3() -> P3 {
    [f64::NAN; 3]
}
fn at3(v: &[P3], k: usize) -> P3 {
    v.get(k).copied().unwrap_or_else(nan3)
}

/// `circleThrough(a, b, d)`: the circle through three points in space: centre, radius and the axis (turning from a through b to d).
pub fn circle_through(a: P3, b: P3, d: P3) -> Option<(P3, f64, P3)> {
    let (u, v) = (sub(b, a), sub(d, a));
    let w = cross(u, v);
    let w2 = dot(w, w);
    if w2 < 1e-18 {
        return None;
    }
    let c = add(a, mul(add(mul(cross(v, w), dot(u, u)), mul(cross(w, u), dot(v, v))), 1.0 / (2.0 * w2)));
    Some((c, len(sub(a, c)), unit(w)))
}

/// `closestOnTri(p, a, b, c)`: the point of a triangle nearest to p.
pub fn closest_on_tri(p: P3, a: P3, b: P3, c: P3) -> P3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, mul(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return add(b, mul(sub(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * den), mul(ac, vc * den)))
}

/// The cutter as [`place_at`] wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cutter {
    Ball { r: f64 },
    Chamfer { beta: f64, rt: f64, tip_offset: f64 },
}

/// The answer of [`place_at`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// `'vertical' | 'under' | 'shallow'`.
    Why(&'static str),
    /// The tool tip, how far from the edge the cut reaches, the depth.
    At { t: P3, l: f64, depth: f64 },
}

/// `placeAt(E, tan, n1, n2, u1, u2, width, cutter)`: where the cutter stands to break the edge at `e` (tangent `tan`; face
/// normals `n1`, `n2`; ways into the faces `u1`, `u2`).
#[allow(clippy::too_many_arguments)]
pub fn place_at(e: P3, tan: P3, n1: P3, n2: P3, u1: P3, u2: P3, width: f64, cutter: Cutter) -> Place {
    let flat = js::hypot2(tan[0], tan[1]);
    if flat < 0.1 {
        return Place::Why("vertical");
    }
    let b = unit(add(n1, n2));
    if b[2] < -1e-6 {
        return Place::Why("under");
    }
    match cutter {
        Cutter::Ball { r } => {
            let turn = js::acos(clamp(dot(n1, n2), -1.0, 1.0));
            let (c, s) = (js::cos(turn / 2.0), js::sin(turn / 2.0));
            let root = r * r - width * width * c * c;
            if !(root > 0.0) {
                return Place::Why("shallow");
            }
            let h = -width * s + js::sqrt(root);
            let cc = add(e, mul(b, h));
            let t = [cc[0], cc[1], cc[2] - r];
            let rho = js::hypot2(e[0] - t[0], e[1] - t[1]);
            let depth = if rho < r { e[2] - (cc[2] - js::sqrt(r * r - rho * rho)) } else { 0.0 };
            Place::At { t, l: width, depth: js::max(0.0, depth) }
        }
        Cutter::Chamfer { beta, rt, tip_offset } => {
            let (cb, sb) = (js::cos(beta), js::sin(beta));
            let k = (-(sb / cb) * tan[2]) / flat;
            if k.abs() > 1.0 {
                return Place::Why("shallow");
            }
            let psi = js::atan2(tan[1], tan[0]);
            let dphi = js::acos(clamp(k, -1.0, 1.0));
            let mut n: Option<P3> = None;
            for phi in [psi + dphi, psi - dphi] {
                let q = [cb * js::cos(phi), cb * js::sin(phi), sb];
                if n.is_none_or(|m| dot(q, b) > dot(m, b)) {
                    n = Some(q);
                }
            }
            let n = n.unwrap_or_else(nan3);
            // the break must leave both faces: its normal lies between theirs
            let (e1, e2) = (-dot(n, u1), -dot(n, u2));
            if e1 < 0.05 || e2 < 0.05 {
                return Place::Why("shallow");
            }
            let delta = width * if n1[2] >= n2[2] { e1 } else { e2 };
            let reach = delta / js::min(e1, e2);
            if reach > 4.0 * width + 1e-9 {
                return Place::Why("shallow");
            }
            let a = rt + tip_offset * (sb / cb);
            let m = [n[0] / cb, n[1] / cb];
            let c = (rt * cb - delta - a * cb) / sb;
            let t = [e[0] + a * m[0], e[1] + a * m[1], e[2] + c];
            let rho = js::hypot2(e[0] - t[0], e[1] - t[1]);
            let depth = e[2] - t[2] - if rho > rt { (rho - rt) * (cb / sb) } else { 0.0 };
            Place::At { t, l: reach, depth: js::max(0.0, depth) }
        }
    }
}

/// `pointOnPrim(q, u)`: a point of a line or arc primitive at share `u`.
pub fn point_on_prim(q: &Value, u: f64) -> [f64; 2] {
    let n = |k: &str| jv::as_num(q.get(k)).unwrap_or(f64::NAN);
    let p2 = |k: &str| {
        let a = jv::arr(q.get(k));
        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
    };
    if jv::s(q, "k") == "L" {
        let (s, e) = (p2("s"), p2("e"));
        return [s[0] + (e[0] - s[0]) * u, s[1] + (e[1] - s[1]) * u];
    }
    let a = n("a0") + n("sw") * u;
    let c = p2("c");
    [c[0] + n("r") * js::cos(a), c[1] + n("r") * js::sin(a)]
}

/// `loopArea(lp)`: the signed area of a loop of primitives, each sampled at eight points.
pub fn loop_area(lp: &[Value]) -> f64 {
    let pts: Vec<[f64; 2]> = lp.iter().flat_map(|q| (0..8).map(move |s| point_on_prim(q, f64::from(s) / 8.0))).collect();
    let mut s = 0.0;
    for (k, p) in pts.iter().enumerate() {
        let q = pts.get((k + 1) % pts.len()).copied().unwrap_or([f64::NAN; 2]);
        s += p[0] * q[1] - q[0] * p[1];
    }
    s / 2.0
}

/// What [`place_at`] found at one point of an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub t: P3,
    pub l: f64,
    pub depth: f64,
}

/// An edge that gets a break: its index, its line and where the cutter stands at each point (None: cannot be reached).
#[derive(Clone, Debug, PartialEq)]
pub struct DebEdge {
    pub i: usize,
    pub line: Vec<P3>,
    pub at: Vec<Option<Placed>>,
}

/// A chain of edges joined end to end.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub closed: bool,
    pub parts: Vec<DebEdge>,
}

fn turned(e: &DebEdge, rev: bool) -> DebEdge {
    if rev {
        let mut line = e.line.clone();
        line.reverse();
        let mut at = e.at.clone();
        at.reverse();
        DebEdge { i: e.i, line, at }
    } else {
        e.clone()
    }
}

/// `chainEdges(edges, tol)`: edges joined end to end into chains (closed where they close), going straight on where edges branch.
pub fn chain_edges(edges: &[DebEdge], tol: f64) -> Vec<Chain> {
    let same = |a: P3, b: P3| len(sub(a, b)) <= tol;
    let ends: Vec<(P3, P3)> = edges.iter().map(|e| (at3(&e.line, 0), at3(&e.line, e.line.len().wrapping_sub(1)))).collect();
    let mut used = vec![false; edges.len()];
    let meets = |p: P3, skip: usize| -> usize {
        let mut n = 0;
        for (k, e) in ends.iter().enumerate() {
            if k != skip {
                n += usize::from(same(e.0, p)) + usize::from(same(e.1, p));
            }
        }
        n
    };
    let walk = |start: usize, rev: bool, used: &mut Vec<bool>| -> Chain {
        let mut parts = vec![turned(&edges[start], rev)];
        if let Some(u) = used.get_mut(start) {
            *u = true;
        }
        let first = at3(&parts[0].line, 0);
        loop {
            let cur = &parts[parts.len() - 1].line;
            let end = at3(cur, cur.len().wrapping_sub(1));
            if same(end, first) {
                return Chain { closed: true, parts };
            }
            let dir = unit(sub(end, at3(cur, cur.len().wrapping_sub(2))));
            let (mut best, mut best_rev, mut bs) = (None, false, f64::NEG_INFINITY);
            for (k, e) in edges.iter().enumerate() {
                if used.get(k).copied().unwrap_or(true) {
                    continue;
                }
                for r in [false, true] {
                    let en = ends.get(k).map_or(nan3(), |x| if r { x.1 } else { x.0 });
                    if !same(en, end) {
                        continue;
                    }
                    let n = e.line.len();
                    let (i1, i0) = if r { (n.wrapping_sub(2), n.wrapping_sub(1)) } else { (1, 0) };
                    let s = dot(dir, unit(sub(at3(&e.line, i1), at3(&e.line, i0))));
                    if s > bs {
                        bs = s;
                        best = Some(k);
                        best_rev = r;
                    }
                }
            }
            let Some(b) = best else { return Chain { closed: false, parts } };
            if let Some(u) = used.get_mut(b) {
                *u = true;
            }
            parts.push(turned(&edges[b], best_rev));
        }
    };
    let mut out = Vec::new();
    // open ends first, then what is left (loops)
    for k in 0..edges.len() {
        if used.get(k).copied().unwrap_or(true) {
            continue;
        }
        let (e0, e1) = ends.get(k).copied().unwrap_or((nan3(), nan3()));
        if meets(e0, k) == 0 && !same(e0, e1) {
            out.push(walk(k, false, &mut used));
        } else if meets(e1, k) == 0 && !same(e0, e1) {
            out.push(walk(k, true, &mut used));
        }
    }
    for k in 0..edges.len() {
        if !used.get(k).copied().unwrap_or(true) {
            out.push(walk(k, false, &mut used));
        }
    }
    out
}

/// `crossing(a, b, c, d)`: where segment a-b crosses segment c-d (xy), with the height averaged; None when they do not.
pub fn crossing(a: P3, b: P3, c: P3, d: P3) -> Option<P3> {
    let (rx, ry, sx, sy) = (b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]);
    let den = rx * sy - ry * sx;
    if den.abs() < 1e-14 {
        return None;
    }
    let u = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
    let v = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
    if u < -1e-9 || u > 1.0 + 1e-9 || v < -1e-9 || v > 1.0 + 1e-9 {
        return None;
    }
    Some([a[0] + rx * u, a[1] + ry * u, (a[2] + (b[2] - a[2]) * u + c[2] + (d[2] - c[2]) * v) / 2.0])
}

struct Run {
    pts: Vec<Option<P3>>,
    line: Vec<P3>,
}

fn join_runs(runs: &mut [Run], ia: usize, ib: usize) {
    let last = |r: &Run| r.pts.last().copied().flatten();
    let (Some(ta), Some(tb)) = (runs.get(ia).and_then(last), runs.get(ib).and_then(|r| r.pts.first().copied().flatten())) else { return };
    let Some(v) = runs.get(ib).map(|r| at3(&r.line, 0)) else { return };
    if len(sub(ta, tb)) < 1e-6 {
        if let Some(r) = runs.get_mut(ib) {
            if !r.pts.is_empty() {
                r.pts.remove(0);
            }
            if !r.line.is_empty() {
                r.line.remove(0);
            }
        }
        return;
    }
    // inside corner: the two offset lines cross; cut both there
    let reach = 2.0 * (js::hypot2(ta[0] - v[0], ta[1] - v[1]) + js::hypot2(tb[0] - v[0], tb[1] - v[1])) + 1.0;
    let pa = |runs: &[Run], i: usize| runs.get(ia).and_then(|r| r.pts.get(i).copied().flatten());
    let pb = |runs: &[Run], j: usize| runs.get(ib).and_then(|r| r.pts.get(j).copied().flatten());
    let mut i = runs.get(ia).map_or(0, |r| r.pts.len()).wrapping_sub(1);
    while i > 0 && i < usize::MAX / 2 {
        let (Some(ai), Some(ai1)) = (pa(runs, i), pa(runs, i - 1)) else { break };
        if js::hypot2(ai[0] - v[0], ai[1] - v[1]) > reach {
            break;
        }
        let mut j = 1usize;
        loop {
            let blen = runs.get(ib).map_or(0, |r| r.pts.len());
            if j >= blen {
                break;
            }
            let (Some(bj), Some(bj1)) = (pb(runs, j), pb(runs, j - 1)) else { break };
            if js::hypot2(bj1[0] - v[0], bj1[1] - v[1]) > reach {
                break;
            }
            if let Some(x) = crossing(ai1, ai, bj1, bj) {
                if let Some(r) = runs.get_mut(ia) {
                    r.pts.truncate(i);
                    r.pts.push(Some(x));
                }
                if let Some(r) = runs.get_mut(ib) {
                    let cut = j.min(r.pts.len());
                    r.pts.drain(..cut);
                }
                return;
            }
            j += 1;
        }
        i -= 1;
    }
    // outside corner: round the vertex
    let (ra, rb) = (js::hypot2(ta[0] - v[0], ta[1] - v[1]), js::hypot2(tb[0] - v[0], tb[1] - v[1]));
    if ra < 1e-6 || rb < 1e-6 {
        return;
    }
    let aa = js::atan2(ta[1] - v[1], ta[0] - v[0]);
    let mut d = js::atan2(tb[1] - v[1], tb[0] - v[0]) - aa;
    d -= TAU * js::round(d / TAU);
    let step = js::min(0.2, 2.0 * js::acos(js::max(-1.0, 1.0 - 0.005 / js::max(ra, rb))));
    let count = js::max(1.0, (d.abs() / step).ceil());
    let mut s = 1.0;
    while s < count {
        let u = s / count;
        let r = ra + (rb - ra) * u;
        if let Some(run) = runs.get_mut(ia) {
            run.pts.push(Some([v[0] + r * js::cos(aa + d * u), v[1] + r * js::sin(aa + d * u), ta[2] + (tb[2] - ta[2]) * u]));
        }
        s += 1.0;
    }
}

/// `chainPath(chain)`: the tool positions along one chain (None where the edge cannot be reached), corners joined round or
/// trimmed to their crossing.
pub fn chain_path(chain: &Chain) -> Vec<Option<P3>> {
    let mut runs: Vec<Run> =
        chain.parts.iter().map(|p| Run { pts: p.at.iter().map(|r| r.map(|x| x.t)).collect(), line: p.line.clone() }).collect();
    for k in 1..runs.len() {
        join_runs(&mut runs, k - 1, k);
    }
    if chain.closed && runs.len() > 1 {
        let last = runs.len() - 1;
        join_runs(&mut runs, last, 0);
    } else if chain.closed {
        join_runs(&mut runs, 0, 0);
    }
    runs.into_iter().flat_map(|r| r.pts).collect()
}

/// `segDistance(p, a, b)`: the distance from p to the segment a-b in space.
pub fn seg_distance(p: P3, a: P3, b: P3) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let u = if l2 > 0.0 { clamp(dot(sub(p, a), ab) / l2, 0.0, 1.0) } else { 0.0 };
    len(sub(p, add(a, mul(ab, u))))
}

/// A zone of the surface that is the intended cut: the edge's segment and how far the cut reaches.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub a: P3,
    pub b: P3,
    pub l: f64,
}

struct Cell {
    top: f64,
    pts: Vec<f64>,
}

/// What [`surface_guard`] returns.
pub struct SurfaceGuard {
    grid: HashMap<i64, Cell>,
    cell: f64,
    r: f64,
}

fn key(i: f64, j: f64) -> i64 {
    (i * 100_003.0 + j) as i64
}

/// `surfaceGuard(model, zones, R, near)`: sample points of the part's surface the tool must not cut: all but those within a
/// break of a kept edge. `near(x0, y0, x1, y1)` limits the work to where the tool will be.
pub fn surface_guard(
    positions: &[f64],
    indices: &[u32],
    zones: &[Zone],
    r: f64,
    near: &dyn Fn(f64, f64, f64, f64) -> bool,
) -> SurfaceGuard {
    let mut area = 0.0;
    let mut tris: Vec<[P3; 3]> = Vec::new();
    for tri in indices.chunks_exact(3) {
        let v = |e: usize| {
            let k = tri[e] as usize * 3;
            [
                positions.get(k).copied().unwrap_or(f64::NAN),
                positions.get(k + 1).copied().unwrap_or(f64::NAN),
                positions.get(k + 2).copied().unwrap_or(f64::NAN),
            ]
        };
        let vs = [v(0), v(1), v(2)];
        let mn = |i: usize| js::min(js::min(vs[0][i], vs[1][i]), vs[2][i]);
        let mx = |i: usize| js::max(js::max(vs[0][i], vs[1][i]), vs[2][i]);
        if !near(mn(0), mn(1), mx(0), mx(1)) {
            continue;
        }
        area += len(cross(sub(vs[1], vs[0]), sub(vs[2], vs[0]))) / 2.0;
        tris.push(vs);
    }
    let s = js::max(0.15, js::sqrt((2.0 * area) / DEBURR_MAX_SAMPLES));
    let cell = js::max(0.5, r / 2.0);
    let lmax = zones.iter().fold(0.0, |m, z| js::max(m, z.l)) + 0.03;
    let zc = js::max(1.0, 2.0 * lmax);
    let mut zgrid: HashMap<i64, Vec<Zone>> = HashMap::new();
    for z in zones {
        let i0 = ((js::min(z.a[0], z.b[0]) - z.l - 0.03) / zc).floor();
        let i1 = ((js::max(z.a[0], z.b[0]) + z.l + 0.03) / zc).floor();
        let j0 = ((js::min(z.a[1], z.b[1]) - z.l - 0.03) / zc).floor();
        let j1 = ((js::max(z.a[1], z.b[1]) + z.l + 0.03) / zc).floor();
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                zgrid.entry(key(i, j)).or_default().push(*z);
                j += 1.0;
            }
            i += 1.0;
        }
    }
    let intended = |p: P3| {
        zgrid.get(&key((p[0] / zc).floor(), (p[1] / zc).floor())).is_some_and(|l| l.iter().any(|z| seg_distance(p, z.a, z.b) <= z.l + 0.03))
    };
    let mut grid: HashMap<i64, Cell> = HashMap::new();
    let mut put = |p: P3| {
        if !near(p[0], p[1], p[0], p[1]) || intended(p) {
            return;
        }
        let c = grid.entry(key((p[0] / cell).floor(), (p[1] / cell).floor())).or_insert(Cell { top: f64::NEG_INFINITY, pts: Vec::new() });
        if p[2] > c.top {
            c.top = p[2];
        }
        c.pts.extend_from_slice(&p);
    };
    for [a, b, c] in &tris {
        let longest = js::max(js::max(len(sub(*b, *a)), len(sub(*c, *a))), len(sub(*c, *b)));
        let n = js::max(1.0, (longest / s).ceil());
        let nu = js::max(1.0, (len(sub(*b, *a)) / s).ceil());
        let nv = js::max(1.0, (len(sub(*c, *a)) / s).ceil());
        let at = |u: f64, v: f64| add(*a, add(mul(sub(*b, *a), u), mul(sub(*c, *a), v)));
        if nu * nv > 4.0 * n {
            let mut i = 0.0;
            while i <= n {
                let mut j = 0.0;
                while j <= n - i {
                    put(at(i / n, j / n));
                    j += 1.0;
                }
                i += 1.0;
            }
        } else {
            let mut i = 0.0;
            while i <= nu {
                let mut j = 0.0;
                while j <= nv {
                    let (u, v) = (i / nu, j / nv);
                    if u + v <= 1.0 + 1e-9 {
                        put(at(u, v));
                    }
                    j += 1.0;
                }
                i += 1.0;
            }
        }
        if nu * nv <= 4.0 * n {
            let mut i = 0.0;
            while i <= n {
                put(add(*b, mul(sub(*c, *b), i / n)));
                i += 1.0;
            }
        }
    }
    SurfaceGuard { grid, cell, r }
}

impl SurfaceGuard {
    /// `hits(T, h)`: would a tool tip at `t` with cutting-surface height `h(rho)` cut the sampled surface deeper than [`EXTRA`]?
    pub fn hits(&self, t: P3, h: &dyn Fn(f64) -> f64) -> bool {
        let (cell, r) = (self.cell, self.r);
        let i0 = ((t[0] - r) / cell).floor();
        let i1 = ((t[0] + r) / cell).floor();
        let j0 = ((t[1] - r) / cell).floor();
        let j1 = ((t[1] + r) / cell).floor();
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                if let Some(c) = self.grid.get(&key(i, j)) {
                    if !(c.top - t[2] <= EXTRA) {
                        for p in c.pts.chunks_exact(3) {
                            if p[2] - t[2] <= EXTRA {
                                continue;
                            }
                            let rho = js::hypot2(p[0] - t[0], p[1] - t[1]);
                            if rho < r && p[2] - t[2] - h(rho) > EXTRA {
                                return true;
                            }
                        }
                    }
                }
                j += 1.0;
            }
            i += 1.0;
        }
        false
    }
}

/// A piece of a path left after trimming.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub pts: Vec<P3>,
    pub closed: bool,
}

/// `splitPath(pts, closed, bad, minLen)`: positions with null or cut-too-deep places taken out: the pieces that remain (and
/// whether anything was cut). Short bits left by a cut are dropped.
pub fn split_path(pts: &[Option<P3>], closed: bool, bad: &dyn Fn(P3) -> bool, min_len: f64) -> (Vec<Piece>, bool) {
    let ok: Vec<bool> = pts.iter().map(|p| p.is_some_and(|q| !bad(q))).collect();
    if ok.iter().all(|x| *x) {
        let mut all: Vec<P3> = pts.iter().map(|p| p.unwrap_or_else(nan3)).collect();
        if closed {
            if let Some(f) = all.first().copied() {
                all.push(f);
            }
        }
        return (vec![Piece { pts: all, closed }], false);
    }
    let n = pts.len();
    let mut pieces: Vec<Vec<P3>> = Vec::new();
    let start = if closed { ok.iter().position(|x| !*x).map_or(0, |i| i + 1) } else { 0 };
    let mut cur: Vec<P3> = Vec::new();
    for s in 0..n {
        let k = (start + s) % n;
        if ok.get(k).copied().unwrap_or(false) {
            cur.push(pts.get(k).copied().flatten().unwrap_or_else(nan3));
        } else {
            if !cur.is_empty() {
                pieces.push(std::mem::take(&mut cur));
            }
            cur = Vec::new();
        }
    }
    if !cur.is_empty() {
        pieces.push(cur);
    }
    let long = |p: &[P3]| {
        let mut l = 0.0;
        for k in 1..p.len() {
            l += len(sub(at3(p, k), at3(p, k - 1)));
        }
        l >= min_len
    };
    (pieces.into_iter().filter(|p| long(p)).map(|p| Piece { pts: p, closed: false }).collect(), true)
}

/// `thin(pts, tol)`: fewer points within `tol` of the same line in space.
pub fn thin(pts: &[P3], tol: f64) -> Vec<P3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    if let Some(f) = keep.first_mut() {
        *f = true;
    }
    if let Some(l) = keep.last_mut() {
        *l = true;
    }
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (mut worst, mut wd) = (None, tol);
        for k in a + 1..b {
            let d = seg_distance(at3(pts, k), at3(pts, a), at3(pts, b));
            if d > wd {
                wd = d;
                worst = Some(k);
            }
        }
        if let Some(w) = worst {
            if let Some(s) = keep.get_mut(w) {
                *s = true;
            }
            stack.push((a, w));
            stack.push((w, b));
        }
    }
    pts.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// `deburrCutter(tool, p)`: the cutter as [`place_at`] wants it, checked against the width asked for (`p.breakWidth`,
/// `p.tipOffset`); the JS's thrown message is the `Err`.
pub fn deburr_cutter(tool: &Value, p: &Value) -> Result<Cutter, String> {
    let n = |o: &Value, k: &str| jv::as_num(o.get(k)).unwrap_or(f64::NAN);
    let kind = jv::s(tool, "kind");
    let width = n(p, "breakWidth");
    if kind == "ball" {
        if width > 0.7 * (n(tool, "d") / 2.0) {
            return Err(t("mfg.deburr.ball_small", &[("width", F::S(fmt(width))), ("d", F::S(fmt(n(tool, "d"))))]));
        }
        return Ok(Cutter::Ball { r: n(tool, "d") / 2.0 });
    }
    if kind != "chamfer" {
        return Err(t("mfg.deburr.tool", &[]));
    }
    let beta = (n(tool, "angle") / 2.0) * DEG;
    let rt = n(tool, "tipD") / 2.0;
    let tip = n(p, "tipOffset");
    if rt + width + tip * js::tan(beta) > n(tool, "d") / 2.0 + 1e-9 {
        return Err(t("mfg.chamfer.small", &[("width", F::S(fmt(width))), ("tip", F::S(fmt(tip))), ("d", F::S(fmt(n(tool, "d"))))]));
    }
    Ok(Cutter::Chamfer { beta, rt, tip_offset: tip })
}

/// `joinTol(model)`: how close two edge ends must be to join, from the model's tolerance.
pub fn join_tol(model_tol: f64) -> f64 {
    js::max(1e-3, 10.0 * model_tol)
}
