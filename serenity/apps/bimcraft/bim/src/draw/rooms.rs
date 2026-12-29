//! model-rooms.js — rooms and the building's outline found from the walls' joined outlines: every edge split where
//! others cross or touch it, the pieces with a wall on one side only walked into loops (anticlockwise: a room;
//! clockwise: a building's outside or an island in a room).

use std::collections::HashMap;

use crate::draw::m::{self, V2, at, cross, dot, nx, pv, sub};

pub use crate::draw::m::{area, in_poly, perim};

const EPS: f64 = 1e-6;

/// A room: its loop, holes (free-standing walls inside), area, perimeter, centroid.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub poly: Vec<V2>,
    pub holes: Vec<Vec<V2>>,
    pub area: f64,
    pub perimeter: f64,
    pub centroid: V2,
}

/// A building outline (anticlockwise outer faces).
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub poly: Vec<V2>,
    pub area: f64,
    pub perimeter: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Loops {
    pub rooms: Vec<Room>,
    pub outlines: Vec<Outline>,
}

/// A loop `loopAt` can pick: poly, holes, area.
pub trait AsLoop {
    fn poly(&self) -> &[V2];
    fn holes(&self) -> &[Vec<V2>];
    fn area(&self) -> f64;
}
impl AsLoop for Room {
    fn poly(&self) -> &[V2] {
        &self.poly
    }
    fn holes(&self) -> &[Vec<V2>] {
        &self.holes
    }
    fn area(&self) -> f64 {
        self.area
    }
}
impl AsLoop for Outline {
    fn poly(&self) -> &[V2] {
        &self.poly
    }
    fn holes(&self) -> &[Vec<V2>] {
        &[]
    }
    fn area(&self) -> f64 {
        self.area
    }
}

/// `Math.round(x)` as an integer key part (JS keys are its decimal text).
fn rkey(x: f64) -> String {
    crate::js::num_str(m::round(x))
}

struct OutEdge {
    to: usize,
    ang: f64,
    used: bool,
}

/// The corner welds and extra cuts `nearTouch` finds (FX.1107).
struct Near {
    welds: Vec<(V2, V2)>,
    cuts: Vec<(usize, f64)>,
}

/// `NEAR_TOUCH` of model-rooms.js: how far a corner may stand off another wall's outline and still be welded to it (mm).
pub const NEAR_TOUCH: f64 = 5.0;
const FACET_TOL_MAX: f64 = 30.0;

/// `nearTouch(edges, own)` of model-rooms.js (FX.1107): a corner of one wall's outline within a few millimetres of another wall's
/// outline edge (but not on it) is welded to the nearest point of that edge, and that edge is cut there.
fn near_touch(edges: &[(V2, V2)], own: &[usize]) -> Near {
    let mut res = Near { welds: Vec::new(), cuts: Vec::new() };
    let n = own.len();
    if n < 2 {
        return res;
    }
    let ed = |i: usize| edges.get(i).copied().unwrap_or(([0.0; 2], [0.0; 2]));
    let o_of = |i: usize| own.get(i).copied().unwrap_or(0);
    let nown = own.iter().copied().max().map_or(0, |m| m.wrapping_add(1));
    let mut first = vec![0usize; nown];
    let mut last = vec![0usize; nown];
    for i in 0..n {
        if i == 0 || o_of(i.wrapping_sub(1)) != o_of(i) {
            if let Some(f) = first.get_mut(o_of(i)) {
                *f = i;
            }
        }
        if let Some(l) = last.get_mut(o_of(i)) {
            *l = i;
        }
    }
    let turn = |i: usize, j: usize| {
        let (ei, ej) = (ed(i), ed(j));
        let (u, v) = (sub(ei.1, ei.0), sub(ej.1, ej.0));
        m::atan2(cross(u, v), dot(u, v)).abs()
    };
    let tol: Vec<f64> = (0..n)
        .map(|i| {
            let o = o_of(i);
            let (fo, la) = (first.get(o).copied().unwrap_or(0), last.get(o).copied().unwrap_or(0));
            let prev = if i == fo { la } else { i.wrapping_sub(1) };
            let next = if i == la { fo } else { i.wrapping_add(1) };
            if prev == i || next == i {
                return NEAR_TOUCH;
            }
            let e = ed(i);
            let l = m::hypot(e.1[0] - e.0[0], e.1[1] - e.0[1]);
            let th = m::max(turn(prev, i), turn(i, next));
            if th > 1e-4 && th < 0.5 && l < 3000.0 { m::max(NEAR_TOUCH, m::min(FACET_TOL_MAX, 1.25 * l * th / 8.0)) } else { NEAR_TOUCH }
        })
        .collect();
    // (the JavaScript tests only the pairs whose boxes, grown by the largest tolerance, meet: the pairs left out are ones the gap test turns down)
    let mut best: Vec<(V2, V2, usize, f64, f64)> = Vec::new();
    let mut index: HashMap<(u64, u64, usize), usize> = HashMap::new();
    for i in 0..n {
        for j in i.wrapping_add(1)..n {
            if o_of(i) == o_of(j) {
                continue;
            }
            for (e, f) in [(i, j), (j, i)] {
                for k in 0..2usize {
                    let v = if k == 0 { ed(e).0 } else { ed(e).1 };
                    let (c, d) = ed(f);
                    let sg = sub(d, c);
                    let l2 = dot(sg, sg);
                    if l2 < 1e-12 {
                        continue;
                    }
                    let t = m::max(0.0, m::min(1.0, dot(sub(v, c), sg) / l2));
                    let foot = [c[0] + sg[0] * t, c[1] + sg[1] * t];
                    let gap = m::hypot(v[0] - foot[0], v[1] - foot[1]);
                    if !(gap > 1e-4 && gap <= tol.get(f).copied().unwrap_or(NEAR_TOUCH)) {
                        continue;
                    }
                    let kv = ((v[0] + 0.0).to_bits(), (v[1] + 0.0).to_bits(), o_of(f));
                    match index.get(&kv).copied() {
                        Some(ix) => {
                            if let Some(slot) = best.get_mut(ix)
                                && gap < slot.4
                            {
                                *slot = (v, foot, f, t, gap);
                            }
                        }
                        None => {
                            index.insert(kv, best.len());
                            best.push((v, foot, f, t, gap));
                        }
                    }
                }
            }
        }
    }
    for (v, foot, f, t, _) in best {
        res.welds.push((v, foot));
        if t > EPS && t < 1.0 - EPS {
            res.cuts.push((f, t));
        }
    }
    res
}

/// A loop that ran out along a line that ends in the open and back again: the way out and back is taken off.
fn unspur(mut q: Vec<V2>) -> Vec<V2> {
    let mut again = true;
    while again && q.len() >= 3 {
        again = false;
        let n = q.len();
        for i in 0..n {
            let a = at(&q, pv(i, n));
            let c = at(&q, nx(i, n));
            if m::hypot(a[0] - c[0], a[1] - c[1]) > 1e-6 {
                continue;
            }
            if i.wrapping_add(1) < n {
                q.drain(i..i.wrapping_add(2));
            } else {
                q.remove(i);
                q.remove(0);
            }
            again = true;
            break;
        }
    }
    q
}

/// `planLoops(polys, { snap })`
pub fn plan_loops(polys: &[Vec<V2>]) -> Loops {
    plan_loops_snap(polys, 1e-3)
}

pub fn plan_loops_snap(polys: &[Vec<V2>], snap: f64) -> Loops {
    plan_loops_opts(polys, snap, &[], true)
}

/// `planLoops(polys, { snap, lines, near })` of model-rooms.js (0.17): `lines` are boundaries with no thickness (room separators): a
/// line bounds on both of its sides; `near` welds a corner that stands a hair off another wall's outline (FX.1107).
pub fn plan_loops_opts(polys: &[Vec<V2>], snap: f64, lines: &[[V2; 2]], weld: bool) -> Loops {
    let mut edges: Vec<(V2, V2)> = Vec::new();
    let mut own: Vec<usize> = Vec::new();
    for (pi, p) in polys.iter().enumerate() {
        let n = p.len();
        for i in 0..n {
            let (a, b) = (at(p, i), at(p, nx(i, n)));
            if m::hypot(b[0] - a[0], b[1] - a[1]) > EPS {
                edges.push((a, b));
                own.push(pi);
            }
        }
    }
    let wall_edges = edges.len();
    let near = if weld { near_touch(&edges, &own) } else { Near { welds: Vec::new(), cuts: Vec::new() } };
    for l in lines {
        let (a, b) = (l[0], l[1]);
        if m::hypot(b[0] - a[0], b[1] - a[1]) > EPS {
            edges.push((a, b));
        }
    }
    let mut cuts: Vec<Vec<f64>> = edges.iter().map(|_| vec![0.0, 1.0]).collect();
    for &(f, t) in &near.cuts {
        if let Some(cu) = cuts.get_mut(f) {
            cu.push(t);
        }
    }
    let ne = edges.len();
    for i in 0..ne {
        for j in i.wrapping_add(1)..ne {
            let (Some(&(a, b)), Some(&(c, d))) = (edges.get(i), edges.get(j)) else { continue };
            let r = sub(b, a);
            let s = sub(d, c);
            let den = cross(r, s);
            let ca = sub(c, a);
            if den.abs() < 1e-12 * m::len(r) * m::len(s) {
                if cross(ca, r).abs() > 1e-6 * m::len(r) {
                    continue;
                }
                let rr = dot(r, r);
                let ss = dot(s, s);
                for q in [c, d] {
                    let t = dot(sub(q, a), r) / rr;
                    if t > EPS
                        && t < 1.0 - EPS
                        && let Some(cu) = cuts.get_mut(i)
                    {
                        cu.push(t);
                    }
                }
                for q in [a, b] {
                    let t = dot(sub(q, c), s) / ss;
                    if t > EPS
                        && t < 1.0 - EPS
                        && let Some(cu) = cuts.get_mut(j)
                    {
                        cu.push(t);
                    }
                }
                continue;
            }
            let t = cross(ca, s) / den;
            let u = cross(ca, r) / den;
            if t < -EPS || t > 1.0 + EPS || u < -EPS || u > 1.0 + EPS {
                continue;
            }
            if t > EPS
                && t < 1.0 - EPS
                && let Some(cu) = cuts.get_mut(i)
            {
                cu.push(t);
            }
            if u > EPS
                && u < 1.0 - EPS
                && let Some(cu) = cuts.get_mut(j)
            {
                cu.push(u);
            }
        }
    }
    // FX.610: nodes merge by distance, not by a rounded key: a grid of cells snap wide; a point joins the first node within snap in its
    // own or a neighbouring cell
    let mut pts: Vec<V2> = Vec::new();
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut redirect: HashMap<usize, usize> = HashMap::new();
    let cell_of = |p: V2| ((p[0] / snap).floor() as i64, (p[1] / snap).floor() as i64);
    let node = |p: V2, pts: &mut Vec<V2>, cells: &mut HashMap<(i64, i64), Vec<usize>>, redirect: &HashMap<usize, usize>| -> usize {
        let (cx, cy) = cell_of(p);
        for dx in -1..=1i64 {
            for dy in -1..=1i64 {
                for &k in cells.get(&(cx.wrapping_add(dx), cy.wrapping_add(dy))).map(Vec::as_slice).unwrap_or(&[]) {
                    let q = pts.get(k).copied().unwrap_or([f64::NAN; 2]);
                    if (q[0] - p[0]).abs() <= snap && (q[1] - p[1]).abs() <= snap {
                        return redirect.get(&k).copied().unwrap_or(k);
                    }
                }
            }
        }
        let k = pts.len();
        pts.push(p);
        cells.entry((cx, cy)).or_default().push(k);
        k
    };
    for &(v, foot) in &near.welds {
        let main = node(foot, &mut pts, &mut cells, &redirect);
        let k = pts.len();
        pts.push(v);
        redirect.insert(k, main);
        cells.entry(cell_of(v)).or_default().push(k);
    }
    // pieces: (node p, node q, is a line, p, q), in the order they were first seen
    let mut pieces: Vec<(usize, usize, bool, V2, V2)> = Vec::new();
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    for (i, &(a, b)) in edges.iter().enumerate() {
        let mut ts: Vec<f64> = Vec::new();
        for &x in cuts.get(i).map(Vec::as_slice).unwrap_or(&[]) {
            let r = m::round(x * 1e9) / 1e9;
            if !ts.contains(&r) {
                ts.push(r);
            }
        }
        ts.sort_by(|x, y| crate::js::sign_ord(x - y));
        for k in 0..ts.len().saturating_sub(1) {
            let (Some(&t0), Some(&t1)) = (ts.get(k), ts.get(k.wrapping_add(1))) else { continue };
            let p = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
            let q = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
            let kp = node(p, &mut pts, &mut cells, &redirect);
            let kq = node(q, &mut pts, &mut cells, &redirect);
            if kp == kq {
                continue;
            }
            let id = if kp < kq { (kp, kq) } else { (kq, kp) };
            if seen.insert(id) {
                pieces.push((kp, kq, i >= wall_edges, p, q));
            }
        }
    }
    let inside = |x: f64, y: f64| polys.iter().any(|p| in_poly(x, y, p));
    let mut out_order: Vec<usize> = Vec::new();
    let mut out: HashMap<usize, Vec<OutEdge>> = HashMap::new();
    let mut push = |from: usize, to: usize, pts: &[V2], out_order: &mut Vec<usize>, out: &mut HashMap<usize, Vec<OutEdge>>| {
        let (Some(&a), Some(&b)) = (pts.get(from), pts.get(to)) else { return };
        out.entry(from)
            .or_insert_with(|| {
                out_order.push(from);
                Vec::new()
            })
            .push(OutEdge { to, ang: m::atan2(b[1] - a[1], b[0] - a[0]), used: false });
    };
    for &(kp, kq, line, p, q) in &pieces {
        let d = sub(q, p);
        let l = m::len(d);
        let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        let n = [-d[1] / l, d[0] / l];
        let h = m::min(0.5, l / 4.0);
        let left = inside(mid[0] + n[0] * h, mid[1] + n[1] * h);
        let right = inside(mid[0] - n[0] * h, mid[1] - n[1] * h);
        if line {
            if !left {
                push(kp, kq, &pts, &mut out_order, &mut out);
            }
            if !right {
                push(kq, kp, &pts, &mut out_order, &mut out);
            }
            continue;
        }
        if left == right {
            continue;
        }
        if left {
            push(kq, kp, &pts, &mut out_order, &mut out);
        } else {
            push(kp, kq, &pts, &mut out_order, &mut out);
        }
    }
    // walk the loops
    let mut loops: Vec<Vec<V2>> = Vec::new();
    let two_pi = 2.0 * std::f64::consts::PI;
    for &start in &out_order {
        let count = out.get(&start).map_or(0, Vec::len);
        for e0 in 0..count {
            if out.get(&start).and_then(|v| v.get(e0)).is_none_or(|e| e.used) {
                continue;
            }
            let mut lp: Vec<usize> = vec![start];
            let mut cur = start;
            let mut e: Option<(usize, usize)> = Some((start, e0));
            let mut guard = 0u32;
            let mut closed = false;
            while let Some((ek, ei)) = e {
                let Some(edge) = out.get_mut(&ek).and_then(|v| v.get_mut(ei)) else { break };
                if edge.used || guard >= 100_000 {
                    break;
                }
                guard = guard.saturating_add(1);
                edge.used = true;
                let at_k = edge.to;
                if at_k == start {
                    closed = true;
                    break;
                }
                lp.push(at_k);
                let (Some(&pc), Some(&pa)) = (pts.get(cur), pts.get(at_k)) else { break };
                let back = m::atan2(pc[1] - pa[1], pc[0] - pa[0]);
                let mut best: Option<usize> = None;
                let mut best_a = f64::INFINITY;
                if let Some(list) = out.get(&at_k) {
                    for (ci, c) in list.iter().enumerate() {
                        if c.used {
                            continue;
                        }
                        let mut a = back - c.ang;
                        let mut g = 0u32;
                        while a <= 1e-9 && g < 64 {
                            a += two_pi;
                            g = g.saturating_add(1);
                        }
                        while a > two_pi + 1e-9 && g < 128 {
                            a -= two_pi;
                            g = g.saturating_add(1);
                        }
                        if a < best_a {
                            best_a = a;
                            best = Some(ci);
                        }
                    }
                }
                cur = at_k;
                e = best.map(|b| (at_k, b));
            }
            if lp.len() >= 3 && closed {
                let poly: Vec<V2> = lp.iter().filter_map(|k| pts.get(*k).copied()).collect();
                loops.push(clean(&if edges.len() > wall_edges { unspur(poly) } else { poly }));
            }
        }
    }
    let mut rooms: Vec<Room> = Vec::new();
    let mut islands: Vec<Vec<V2>> = Vec::new();
    let mut outlines: Vec<Outline> = Vec::new();
    for l in loops {
        if l.len() < 3 {
            continue;
        }
        let a = area(&l);
        if a > 1.0 {
            let (p, c) = (perim(&l), centroid(&l));
            rooms.push(Room { poly: l, holes: Vec::new(), area: a, perimeter: p, centroid: c });
        } else if a < -1.0 {
            islands.push(l);
        }
    }
    for l in islands {
        let p0 = at(&l, 0);
        let mut hosts: Vec<usize> = (0..rooms.len()).filter(|&i| rooms.get(i).is_some_and(|r| in_poly(p0[0], p0[1], &r.poly))).collect();
        hosts.sort_by(|&x, &y| crate::js::sign_ord(rooms.get(x).map_or(0.0, |r| r.area) - rooms.get(y).map_or(0.0, |r| r.area)));
        let host = hosts.first().copied();
        let la = area(&l).abs();
        match host.and_then(|h| rooms.get_mut(h)).filter(|r| la < r.area) {
            Some(r) => {
                let mut rev = l.clone();
                rev.reverse();
                r.holes.push(rev);
            }
            None => {
                let mut o = l.clone();
                o.reverse();
                let (a, p) = (area(&o), perim(&o));
                outlines.push(Outline { poly: o, area: a, perimeter: p });
            }
        }
    }
    for r in &mut rooms {
        if r.holes.is_empty() {
            continue;
        }
        r.area -= r.holes.iter().fold(0.0, |s, h| s + area(h));
        r.perimeter += r.holes.iter().fold(0.0, |s, h| s + perim(h));
    }
    rooms.sort_by(|a, b| {
        let d = a.centroid[1] - b.centroid[1];
        let d = if d != 0.0 && !d.is_nan() { d } else { a.centroid[0] - b.centroid[0] };
        crate::js::sign_ord(d)
    });
    Loops { rooms, outlines }
}

/// `loopAt(loops, p)`: the smallest loop containing p (not inside one of its holes).
pub fn loop_at<T: AsLoop>(loops: &[T], p: V2) -> Option<&T> {
    let mut hits: Vec<&T> =
        loops.iter().filter(|l| in_poly(p[0], p[1], l.poly()) && !l.holes().iter().any(|h| in_poly(p[0], p[1], h))).collect();
    hits.sort_by(|a, b| crate::js::sign_ord(a.area().abs() - b.area().abs()));
    hits.first().copied()
}

/// The index of `loopAt`'s loop (rooms are told apart by identity in the JS).
pub fn loop_index<T: AsLoop>(loops: &[T], p: V2) -> Option<usize> {
    let mut hits: Vec<usize> = (0..loops.len())
        .filter(|&i| loops.get(i).is_some_and(|l| in_poly(p[0], p[1], l.poly()) && !l.holes().iter().any(|h| in_poly(p[0], p[1], h))))
        .collect();
    hits.sort_by(|&a, &b| crate::js::sign_ord(loops.get(a).map_or(0.0, |l| l.area().abs()) - loops.get(b).map_or(0.0, |l| l.area().abs())));
    hits.first().copied()
}

pub fn centroid(p: &[V2]) -> V2 {
    let n = p.len();
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (pa, pb) = (at(p, i), at(p, nx(i, n)));
        let c = pa[0] * pb[1] - pb[0] * pa[1];
        a += c;
        x += (pa[0] + pb[0]) * c;
        y += (pa[1] + pb[1]) * c;
    }
    if a.abs() < 1e-9 { at(p, 0) } else { [x / (3.0 * a), y / (3.0 * a)] }
}

/// A point well inside a polygon (for a label).
pub fn label_point(p: &[V2]) -> V2 {
    let c = centroid(p);
    if in_poly(c[0], c[1], p) {
        return c;
    }
    let n = p.len();
    let mut xs: Vec<f64> = Vec::new();
    for i in 0..n {
        let (a, b) = (at(p, i), at(p, nx(i, n)));
        if (a[1] > c[1]) != (b[1] > c[1]) {
            xs.push(a[0] + (c[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
        }
    }
    xs.sort_by(|a, b| crate::js::sign_ord(a - b));
    let mut best: Option<(f64, f64)> = None;
    let mut i = 0usize;
    while i.wrapping_add(1) < xs.len() {
        let (Some(&x0), Some(&x1)) = (xs.get(i), xs.get(i.wrapping_add(1))) else { break };
        if best.is_none_or(|b| x1 - x0 > b.1 - b.0) {
            best = Some((x0, x1));
        }
        i = i.wrapping_add(2);
    }
    match best {
        Some(b) => [(b.0 + b.1) / 2.0, c[1]],
        None => c,
    }
}

/// Drop repeated and collinear points of a loop.
fn clean(p: &[V2]) -> Vec<V2> {
    let mut q: Vec<V2> = Vec::new();
    for (i, v) in p.iter().enumerate() {
        if i == 0 {
            q.push(*v);
            continue;
        }
        let pr = at(p, i.wrapping_sub(1));
        if m::hypot(v[0] - pr[0], v[1] - pr[1]) > 1e-6 {
            q.push(*v);
        }
    }
    if q.len() > 1 {
        let (f, l) = (at(&q, 0), at(&q, q.len().wrapping_sub(1)));
        if m::hypot(f[0] - l[0], f[1] - l[1]) <= 1e-6 {
            q.pop();
        }
    }
    let mut changed = true;
    while changed && q.len() > 3 {
        changed = false;
        let n = q.len();
        for i in 0..n {
            let a = at(&q, pv(i, n));
            let b = at(&q, i);
            let c = at(&q, nx(i, n));
            let ab = sub(b, a);
            let bc = sub(c, b);
            if cross(ab, bc).abs() <= 1e-7 * (m::len(ab) * m::len(bc) + 1e-12) && dot(ab, bc) > 0.0 {
                q.remove(i);
                changed = true;
                break;
            }
        }
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_of_walls_is_one_room_and_one_outline() {
        // a 6 × 4 m room of 200 mm walls (outlines as the joins make them)
        let o = crate::draw::walls::wall_outlines(
            &[[0.0, 0.0], [6000.0, 0.0], [6000.0, 4000.0], [0.0, 4000.0]]
                .iter()
                .enumerate()
                .map(|(i, p)| crate::draw::walls::Seg {
                    key: format!("W{i}"),
                    a: *p,
                    b: [[0.0, 0.0], [6000.0, 0.0], [6000.0, 4000.0], [0.0, 4000.0]][(i + 1) % 4],
                    t: 200.0,
                })
                .collect::<Vec<_>>(),
            1.0,
        );
        let polys: Vec<Vec<V2>> = o.into_iter().map(|(_, p)| p).collect();
        let l = plan_loops(&polys);
        assert_eq!(l.rooms.len(), 1);
        assert_eq!(l.outlines.len(), 1);
        assert!((l.rooms[0].area - 5800.0 * 3800.0).abs() < 1e-6);
        assert!((l.outlines[0].area - 6200.0 * 4200.0).abs() < 1e-6);
    }
}
