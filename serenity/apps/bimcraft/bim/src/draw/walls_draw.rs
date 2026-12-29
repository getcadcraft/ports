//! walls/draw.js — the Draw recipes of the wall tool (0.9 WT.2): plan millimetres in, centre-line paths out; no DOM, no model.
//!
//! A path is `{ points, bulges (one per segment: tan(theta / 4), + anticlockwise, 0 straight), closed }` ([`Path`]).
//! seg_of ([`segs_of`]), path_area, rectangle, rotated_rectangle, polygon, arc_by_centre, tangent_arc, end_tangent, line_at, chain_from,
//! outline_around, offset_path. Errors: `walls.err.small` (a side under [`MIN`] mm), `walls.err.sides`, `walls.err.open`, `walls.err.tangent`.

use crate::draw::m::{self, V2};
use crate::draw::walls_cut::WallsErr;

pub const MIN: f64 = 10.0;
/// The most one curved wall may turn (BimCraft's BULGE_MAX is 270°); a longer sweep is cut in equal pieces.
pub const MAX_TURN: f64 = 270.0 * std::f64::consts::PI / 180.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;

/// `{ points, bulges, closed, smooth }`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub points: Vec<V2>,
    pub bulges: Vec<f64>,
    pub closed: bool,
    /// curve-fit.js: a smooth chain of arcs
    pub smooth: bool,
}
/// `{ a, b, bulge }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
}
/// A line to pick (`{ a, b, bulge? }`).
pub type Line = Seg;

fn unit(v: V2) -> V2 {
    let l = m::len(v);
    if l > 0.0 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] }
}
fn fail<T>(key: &str) -> Result<T, WallsErr> {
    Err(WallsErr::key(key))
}
fn closed_path(points: Vec<V2>) -> Path {
    let bulges = points.iter().map(|_| 0.0).collect();
    Path { points, bulges, closed: true, smooth: false }
}
fn or0(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}

/// `segsOf(path)`: `[{ a, b, bulge }]` in drawing order (a closed path ends at its first point).
pub fn segs_of(path: &Path) -> Vec<Seg> {
    let p = &path.points;
    let n = p.len();
    let cnt = if path.closed { n } else { n.saturating_sub(1) };
    (0..cnt).map(|i| Seg { a: p[i], b: p[(i + 1) % n], bulge: or0(path.bulges.get(i).copied().unwrap_or(0.0)) }).collect()
}
/// `pathArea(path)`: a path's signed area (anticlockwise > 0), straight sides only.
pub fn path_area(path: &Path) -> f64 {
    let p = &path.points;
    let mut s = 0.0;
    for i in 0..p.len() {
        s += m::cross(p[i], p[(i + 1) % p.len()]);
    }
    s / 2.0
}

pub fn rectangle(p: V2, q: V2) -> Result<Path, WallsErr> {
    if (q[0] - p[0]).abs() < MIN || (q[1] - p[1]).abs() < MIN {
        return fail("walls.err.small");
    }
    let (x0, x1) = (m::min(p[0], q[0]), m::max(p[0], q[0]));
    let (y0, y1) = (m::min(p[1], q[1]), m::max(p[1], q[1]));
    Ok(closed_path(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]))
}

pub fn rotated_rectangle(p: V2, q: V2, r: V2) -> Result<Path, WallsErr> {
    let l = m::dist(p, q);
    if l < MIN {
        return fail("walls.err.small");
    }
    let u = unit(m::sub(q, p));
    let n = m::left(u);
    let w = m::dot(m::sub(r, p), n);
    if w.abs() < MIN {
        return fail("walls.err.small");
    }
    let off = m::mul(n, w);
    let mut pts = vec![p, q, m::add(q, off), m::add(p, off)];
    if !(w > 0.0) {
        pts.reverse(); // anticlockwise either way
    }
    Ok(closed_path(pts))
}

/// `polygon(c, p, n, { fit, level })`: a regular polygon of n sides about c (`n` as the JS number: not an integer in 3..64 is refused).
pub fn polygon(c: V2, p: V2, n: f64, fit: &str, level: bool) -> Result<Path, WallsErr> {
    let ok = n.is_finite() && n.fract() == 0.0 && n >= 3.0 && n <= 64.0;
    if !ok {
        return fail("walls.err.sides");
    }
    let r = m::dist(c, p);
    if r < MIN {
        return fail("walls.err.small");
    }
    let a0 = m::atan2(p[1] - c[1], p[0] - c[0]);
    let pi = std::f64::consts::PI;
    let circ = fit == "circumscribed";
    let big_r = if circ { r / m::cos(pi / n) } else { r };
    let mut start = if circ { a0 - pi / n } else { a0 };
    if level {
        start = -pi / 2.0 - pi / n;
    }
    let k = n as usize;
    let mut pts = Vec::with_capacity(k);
    for i in 0..k {
        let f = start + (i as f64) * TAU / n;
        pts.push([c[0] + big_r * m::cos(f), c[1] + big_r * m::sin(f)]);
    }
    Ok(closed_path(pts))
}

/// Cut a sweep in equal pieces of at most [`MAX_TURN`].
fn arc_pieces(c: V2, r: f64, f0: f64, sweep: f64) -> Vec<Seg> {
    let k = m::max(1.0, (sweep.abs() / MAX_TURN - 1e-9).ceil());
    let step = sweep / k;
    let at = |f: f64| [c[0] + r * m::cos(f), c[1] + r * m::sin(f)];
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < k {
        out.push(Seg { a: at(f0 + step * i), b: at(f0 + step * (i + 1.0)), bulge: m::tan(step / 4.0) });
        i += 1.0;
    }
    out
}
fn path_of_pieces(segs: &[Seg], closed: bool) -> Path {
    let mut points: Vec<V2> = segs.iter().map(|x| x.a).collect();
    if !closed && let Some(l) = segs.last() {
        points.push(l.b);
    }
    Path { points, bulges: segs.iter().map(|x| x.bulge).collect(), closed, smooth: false }
}
/// `arcByCentre(c, s, e, { ccw })`: ccw `None` = the shorter way.
pub fn arc_by_centre(c: V2, s: V2, e: V2, ccw: Option<bool>) -> Result<Path, WallsErr> {
    let r = m::dist(c, s);
    if r < MIN || m::dist(c, e) < 1e-9 {
        return fail("walls.err.small");
    }
    let f0 = m::atan2(s[1] - c[1], s[0] - c[0]);
    let f1 = m::atan2(e[1] - c[1], e[0] - c[0]);
    let mut sweep = ((f1 - f0) % TAU + TAU) % TAU; // anticlockwise, 0..2π
    let whole = sweep < 1e-9;
    if whole {
        sweep = if ccw == Some(false) { -TAU } else { TAU }; // the end back at the start: the whole circle
    } else if ccw == Some(false) || (ccw.is_none() && sweep > std::f64::consts::PI) {
        sweep -= TAU; // the other way round
    }
    if sweep.abs() * r < MIN {
        return fail("walls.err.small");
    }
    let segs = arc_pieces(c, r, f0, sweep);
    let full = (sweep.abs() - TAU).abs() < 1e-9;
    Ok(path_of_pieces(&segs, full))
}

/// `tangentArc(p, dir, e)`: an arc leaving p along dir and ending at e.
pub fn tangent_arc(p: V2, dir: V2, e: V2) -> Result<Path, WallsErr> {
    let d = unit(dir);
    let ch = m::sub(e, p);
    let l = m::hypot(ch[0], ch[1]);
    if l < MIN {
        return fail("walls.err.small");
    }
    let phi = m::atan2(m::cross(d, ch), m::dot(d, ch)); // from the tangent to the chord, + anticlockwise
    if phi.abs() < 1e-6 || (phi.abs() - std::f64::consts::PI).abs() < 1e-6 {
        return fail("walls.err.tangent");
    }
    let theta = 2.0 * phi;
    if theta.abs() <= MAX_TURN + 1e-9 {
        return Ok(Path { points: vec![p, e], bulges: vec![m::tan(theta / 4.0)], closed: false, smooth: false });
    }
    // over 270°: two pieces about the same centre
    let r = l / (2.0 * m::sin(phi).abs());
    let c = m::add(p, m::mul(m::left(d), m::sign(phi) * r));
    let segs = arc_pieces(c, r, m::atan2(p[1] - c[1], p[0] - c[0]), theta);
    let mut points: Vec<V2> = segs.iter().map(|x| x.a).collect();
    if let Some(l) = segs.last() {
        points.push(l.b);
    }
    Ok(Path { points, bulges: segs.iter().map(|x| x.bulge).collect(), closed: false, smooth: false })
}
/// `endTangent(seg)`: the direction a wall leaves its end b.
pub fn end_tangent(seg: &Seg) -> V2 {
    let u = unit(m::sub(seg.b, seg.a));
    let th = 4.0 * m::atan(or0(seg.bulge));
    if th.abs() < 1e-12 {
        return u;
    }
    let r = th / 2.0;
    let (c, s) = (m::cos(r), m::sin(r));
    [u[0] * c - u[1] * s, u[0] * s + u[1] * c]
}

// ------------------------------------------------------------------------------------------------------------ pick lines
fn seg_dist(p: V2, a: V2, b: V2) -> f64 {
    let ab = m::sub(b, a);
    let l2 = m::dot(ab, ab);
    let t = if l2 > 0.0 { m::max(0.0, m::min(1.0, m::dot(m::sub(p, a), ab) / l2)) } else { 0.0 };
    m::dist(p, m::add(a, m::mul(ab, t)))
}
/// `lineAt(lines, p, tol)`: the index of the line nearest p within tol.
pub fn line_at(lines: &[Line], p: V2, tol: f64) -> Option<usize> {
    let mut best = None;
    let mut bd = tol;
    for (i, l) in lines.iter().enumerate() {
        let d = seg_dist(p, l.a, l.b);
        if d <= bd {
            bd = d;
            best = Some(i);
        }
    }
    best
}
/// What `chainFrom` answers: the path and the lines it used.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub points: Vec<V2>,
    pub bulges: Vec<f64>,
    pub closed: bool,
    pub lines: Vec<usize>,
}
/// `chainFrom(lines, i, { tol })`: the line i and every line joined end to end with it, in order.
pub fn chain_from(lines: &[Line], i: usize, tol: f64) -> Option<Chain> {
    let first = lines.get(i)?;
    let mut used: Vec<usize> = vec![i];
    let mut pts: std::collections::VecDeque<V2> = std::collections::VecDeque::from(vec![first.a, first.b]);
    let mut bul: std::collections::VecDeque<f64> = std::collections::VecDeque::from(vec![or0(first.bulge)]);
    for at_end in [true, false] {
        loop {
            let tip = if at_end { pts.back().copied() } else { pts.front().copied() }?;
            let mut found: Option<(usize, bool)> = None;
            for (j, l) in lines.iter().enumerate() {
                if used.contains(&j) {
                    continue;
                }
                if m::dist(l.a, tip) <= tol {
                    found = Some((j, false));
                    break;
                } else if m::dist(l.b, tip) <= tol {
                    found = Some((j, true));
                    break;
                }
            }
            let Some((j, rev)) = found else { break };
            used.push(j);
            let l = &lines[j];
            let bg = or0(l.bulge);
            if at_end {
                pts.push_back(if rev { l.a } else { l.b });
                bul.push_back(if rev { -bg } else { bg });
            } else {
                pts.push_front(if rev { l.a } else { l.b });
                bul.push_front(if rev { bg } else { -bg });
            }
            let (f, b) = (pts.front().copied()?, pts.back().copied()?);
            if m::dist(f, b) <= tol && pts.len() > 2 {
                break;
            }
        }
    }
    let closed = match (pts.front(), pts.back()) {
        (Some(f), Some(b)) => pts.len() > 3 && m::dist(*f, *b) <= tol,
        _ => false,
    };
    if closed {
        pts.pop_back();
    }
    Some(Chain { points: pts.into_iter().collect(), bulges: bul.into_iter().collect(), closed, lines: used })
}

// -------------------------------------------------------------------------------------------------------- trace outline
fn sort_nums(v: &mut Vec<f64>) {
    v.sort_by(|a, b| (a - b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
}
/// Cut every line where it meets another (straight lines; a curved one is taken as its chord): the nodes and the edges between them.
fn noded(lines: &[Line], tol: f64) -> (Vec<V2>, Vec<(usize, usize)>) {
    let segs: Vec<(V2, V2)> = lines.iter().map(|l| (l.a, l.b)).filter(|(a, b)| m::dist(*a, *b) > tol).collect();
    let mut cuts: Vec<Vec<f64>> = segs.iter().map(|_| vec![0.0, 1.0]).collect();
    for i in 0..segs.len() {
        for j in (i + 1)..segs.len() {
            let (p, p2) = segs[i];
            let (q, q2) = segs[j];
            let r = m::sub(p2, p);
            let s = m::sub(q2, q);
            let den = m::cross(r, s);
            if den.abs() < 1e-9 {
                continue;
            }
            let t = m::cross(m::sub(q, p), s) / den;
            let u = m::cross(m::sub(q, p), r) / den;
            let et = tol / m::len(r);
            let eu = tol / m::len(s);
            if t < -et || t > 1.0 + et || u < -eu || u > 1.0 + eu {
                continue;
            }
            cuts[i].push(m::max(0.0, m::min(1.0, t)));
            cuts[j].push(m::max(0.0, m::min(1.0, u)));
        }
    }
    let mut nodes: Vec<V2> = Vec::new();
    let mut node_of = |p: V2, nodes: &mut Vec<V2>| -> usize {
        match nodes.iter().position(|n| m::dist(*n, p) <= tol) {
            Some(k) => k,
            None => {
                nodes.push(p);
                nodes.len() - 1
            }
        }
    };
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        let mut ts = cuts[i].clone();
        sort_nums(&mut ts);
        let ts: Vec<f64> = ts.iter().enumerate().filter(|(k, x)| *k == 0 || **x - ts[*k - 1] > 1e-12).map(|(_, x)| *x).collect();
        for k in 1..ts.len() {
            let u = node_of(m::add(*a, m::mul(m::sub(*b, *a), ts[k - 1])), &mut nodes);
            let v = node_of(m::add(*a, m::mul(m::sub(*b, *a), ts[k])), &mut nodes);
            if u != v {
                let e = if u < v { (u, v) } else { (v, u) };
                if !edges.contains(&e) {
                    edges.push(e);
                }
            }
        }
    }
    (nodes, edges)
}
fn poly_area(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        s += m::cross(p[i], p[(i + 1) % p.len()]);
    }
    s / 2.0
}
fn inside(p: &[V2], q: V2) -> bool {
    let mut c = false;
    let n = p.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if (p[i][1] > q[1]) != (p[j][1] > q[1]) && q[0] < (p[j][0] - p[i][0]) * (q[1] - p[i][1]) / (p[j][1] - p[i][1]) + p[i][0] {
            c = !c;
        }
        j = i;
    }
    c
}
/// `outlineAround(lines, p, { tol })`: the smallest closed area the lines make around p → a closed path.
pub fn outline_around(lines: &[Line], p: V2, tol: f64) -> Result<Path, WallsErr> {
    let (nodes, edges) = noded(lines, tol);
    let mut out: Vec<Vec<usize>> = nodes.iter().map(|_| Vec::new()).collect();
    for (u, v) in &edges {
        out[*u].push(*v);
        out[*v].push(*u);
    }
    for u in 0..nodes.len() {
        let nu = nodes[u];
        let ang = |x: usize| m::atan2(nodes[x][1] - nu[1], nodes[x][0] - nu[0]);
        out[u].sort_by(|x, y| (ang(*x) - ang(*y)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    // walk every half-edge keeping the area on its left: each walk is one face of the drawing
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let mut best: Option<(f64, Vec<V2>)> = None;
    let half: Vec<(usize, usize)> = edges.iter().flat_map(|(u, v)| [(*u, *v), (*v, *u)]).collect();
    for (u0, v0) in half {
        if seen.contains(&(u0, v0)) {
            continue;
        }
        let mut face: Vec<usize> = Vec::new();
        let (mut u, mut v) = (u0, v0);
        let mut guard = 0;
        while !seen.contains(&(u, v)) && {
            guard += 1;
            guard - 1 < 100000
        } {
            seen.insert((u, v));
            face.push(u);
            let list = &out[v];
            let k = list.iter().position(|x| *x == u).map(|k| k as i64).unwrap_or(-1);
            let n = list.len() as i64;
            let w = list[(((k - 1) % n + n) % n) as usize];
            u = v;
            v = w;
        }
        if face.len() < 3 {
            continue;
        }
        let pts: Vec<V2> = face.iter().map(|i| nodes[*i]).collect();
        let a = poly_area(&pts);
        if a <= 1e-6 {
            continue; // the outside of a group of lines
        }
        if inside(&pts, p) && best.as_ref().is_none_or(|b| a < b.0) {
            best = Some((a, pts));
        }
    }
    let Some((_, bp)) = best else { return fail("walls.err.open") };
    // straight runs through a node become one side
    let n = bp.len();
    let keep: Vec<V2> = (0..n)
        .filter(|i| {
            let q = bp[*i];
            let a = bp[(i + n - 1) % n];
            let b = bp[(i + 1) % n];
            m::cross(m::sub(q, a), m::sub(b, q)).abs() > 1e-6 * m::dist(a, q) * m::dist(q, b)
        })
        .map(|i| bp[i])
        .collect();
    Ok(closed_path(keep))
}

// -------------------------------------------------------------------------------------------------------- placement offset
/// `offsetPath(path, d)`: the path moved d to its left (+) or right (−), corners mitred.
pub fn offset_path(path: &Path, d: f64) -> Result<Path, WallsErr> {
    if !(d != 0.0 && !d.is_nan()) {
        return Ok(path.clone());
    }
    struct S {
        a: V2,
        u: V2,
    }
    let segs: Vec<S> = segs_of(path)
        .iter()
        .map(|s| {
            let n = m::mul(m::left(unit(m::sub(s.b, s.a))), d);
            S { a: m::add(s.a, n), u: unit(m::sub(s.b, s.a)) }
        })
        .collect();
    let bs: Vec<V2> = segs_of(path).iter().map(|s| m::add(s.b, m::mul(m::left(unit(m::sub(s.b, s.a))), d))).collect();
    let meet = |s: usize, t: usize| -> V2 {
        let c = m::cross(segs[s].u, segs[t].u);
        if c.abs() < 1e-9 {
            return bs[s];
        }
        let k = m::cross(m::sub(segs[t].a, segs[s].a), segs[t].u) / c;
        m::add(segs[s].a, m::mul(segs[s].u, k))
    };
    let n = segs.len();
    let mut pts = Vec::new();
    for i in 0..n {
        let prev = if i > 0 {
            Some(i - 1)
        } else if path.closed {
            Some(n - 1)
        } else {
            None
        };
        pts.push(match prev {
            Some(pv) => meet(pv, i),
            None => segs[i].a,
        });
    }
    if !path.closed {
        // the JS reads `segs[n - 1].b`: a path of fewer than two points is a TypeError there
        match bs.last() {
            Some(b) => pts.push(*b),
            None => return fail("Cannot read properties of undefined (reading 'b')"),
        }
    }
    Ok(Path { points: pts, ..path.clone() })
}
