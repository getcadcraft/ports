//! cutters-solid.js — a Cutting solid made from another solid (a mass, an imported solid): the triangle mesh, whether it is closed, and its
//! section by a plane as outlines and as convex pieces (what the flat cut takes away). No DOM, no model.
//!
//! [`closed_problem`], [`section_loops`], [`section_pieces`], [`feature_edges`]; a `Tris` is a list of triangles, each three `[x, y, z]`.

use std::collections::HashMap;

use cc_io_ifc::geo::tri::triangulate;

use crate::draw::m::{self, V2};

pub type V3 = [f64; 3];
pub type Tri = [V3; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// `crossV(a, b)`
pub fn cross_v(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `Math.hypot(...v) || 1`
fn hyp3_or1(v: V3) -> f64 {
    let h = m::hypot3(v[0], v[1], v[2]);
    if h != 0.0 && !h.is_nan() { h } else { 1.0 }
}
/// a number as JS prints an integer key (`Math.round(x * 100)`): "-0" prints as "0", NaN as "NaN"
fn ikey(x: f64) -> String {
    let r = m::round(x * 100.0);
    if r == 0.0 {
        "0".to_string()
    } else if r.is_nan() {
        "NaN".to_string()
    } else if r.is_infinite() {
        if r > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else {
        format!("{r}")
    }
}
fn key3(p: V3) -> String {
    format!("{},{},{}", ikey(p[0]), ikey(p[1]), ikey(p[2]))
}
fn key2(p: V2) -> String {
    format!("{},{}", ikey(p[0]), ikey(p[1]))
}

/// `closedProblem(tris)`: `""` (closed), `"empty"` or `"open"`: every edge must be shared by exactly two triangles, turned opposite ways.
pub fn closed_problem(tris: &[Tri]) -> &'static str {
    if tris.len() < 4 {
        return "empty";
    }
    let mut edges: HashMap<String, (i32, i32)> = HashMap::new();
    for t in tris {
        let k: Vec<String> = t.iter().map(|p| key3(*p)).collect();
        if k[0] == k[1] || k[1] == k[2] || k[0] == k[2] {
            continue;
        }
        for i in 0..3 {
            let (a, b) = (&k[i], &k[(i + 1) % 3]);
            let fwd = a < b;
            let id = if fwd { format!("{a}|{b}") } else { format!("{b}|{a}") };
            let e = edges.entry(id).or_insert((0, 0));
            e.0 += if fwd { 1 } else { -1 };
            e.1 += 1;
        }
    }
    if edges.is_empty() {
        return "empty";
    }
    if edges.values().any(|(turn, count)| *turn != 0 || *count != 2) {
        return "open";
    }
    ""
}

fn area2(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
fn in_ring(p: V2, ring: &[V2]) -> bool {
    let mut inside = false;
    if ring.is_empty() {
        return false;
    }
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Drop points that lie on the straight line between their neighbours.
fn tidy(ring: &[V2]) -> Vec<V2> {
    let mut out = ring.to_vec();
    let mut i = 0;
    while i < out.len() && out.len() > 3 {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        let cr = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let h = m::hypot(c[0] - a[0], c[1] - a[1]);
        let h = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
        if cr.abs() <= 1e-6 * h {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// `sectionLoops(tris, o, n, ex, ey)`: the outlines where the plane (point `o`, normal `n`) cuts the mesh, in (ex, ey) coordinates.
pub fn section_loops(tris: &[Tri], o: V3, n: V3, ex: V3, ey: V3) -> Vec<Vec<V2>> {
    let len = hyp3_or1(n);
    let nn = [n[0] / len, n[1] / len, n[2] / len];
    let mut segs: Vec<[V2; 2]> = Vec::new();
    for t in tris {
        // a corner exactly on the plane counts as just above it, the same for every triangle that shares it
        let d: Vec<f64> = t
            .iter()
            .map(|p| {
                let v = dot(sub(*p, o), nn);
                if v.abs() < 1e-4 { 1e-4 } else { v }
            })
            .collect();
        let mut pts: Vec<V2> = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (d[i] > 0.0) == (d[j] > 0.0) {
                continue;
            }
            // from the lower-keyed corner, so both triangles of an edge get the very same point
            let (p, q, dp, dq) = if key3(t[i]) < key3(t[j]) { (t[i], t[j], d[i], d[j]) } else { (t[j], t[i], d[j], d[i]) };
            let s = dp / (dp - dq);
            let at = [p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s, p[2] + (q[2] - p[2]) * s];
            pts.push([dot(at, ex), dot(at, ey)]);
        }
        if pts.len() == 2 && key2(pts[0]) != key2(pts[1]) {
            segs.push([pts[0], pts[1]]);
        }
    }
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for p in s {
            at.entry(key2(*p)).or_default().push(i);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut loops: Vec<Vec<V2>> = Vec::new();
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut lp = vec![segs[i][0]];
        let mut end = segs[i][1];
        let start = key2(segs[i][0]);
        while key2(end) != start {
            lp.push(end);
            let next = at.get(&key2(end)).and_then(|l| l.iter().copied().find(|j| !used[*j]));
            let Some(next) = next else { break };
            used[next] = true;
            end = if key2(segs[next][0]) == key2(end) { segs[next][1] } else { segs[next][0] };
        }
        if key2(end) == start && lp.len() >= 3 {
            let r = tidy(&lp);
            if r.len() >= 3 && area2(&r).abs() > 1.0 {
                loops.push(r);
            }
        }
    }
    loops
}

fn convex_at(a: V2, b: V2, c: V2) -> bool {
    let h = m::hypot(c[0] - a[0], c[1] - a[1]);
    let h = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) >= -1e-6 * h
}
/// Join neighbouring triangles while the joined polygon stays convex (fewer pieces: fewer splits in the wall's faces).
fn join_convex(polys: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let mut list: Vec<Vec<V2>> = polys.to_vec();
    let mut joined = list.len() < 600; // a very dense section stays as triangles
    while joined {
        joined = false;
        let mut by: HashMap<String, (usize, usize)> = HashMap::new();
        let mut i = 0;
        while i < list.len() && !joined {
            let mut e = 0;
            while !joined && e < list[i].len() {
                let p = &list[i];
                let a = key2(p[e]);
                let b = key2(p[(e + 1) % p.len()]);
                let Some(&(j, f)) = by.get(&format!("{b}|{a}")) else {
                    by.insert(format!("{a}|{b}"), (i, e));
                    e += 1;
                    continue;
                };
                if j == i {
                    e += 1;
                    continue;
                }
                let q = &list[j];
                // p from the shared edge's end round to its start, then q's corners between them
                let mut merged: Vec<V2> = Vec::new();
                for k in 1..=p.len() {
                    merged.push(p[(e + k) % p.len()]);
                }
                for k in 2..q.len() {
                    merged.push(q[(f + k) % q.len()]);
                }
                let mn = merged.len();
                if !(0..mn).all(|k| convex_at(merged[(k + mn - 1) % mn], merged[k], merged[(k + 1) % mn])) {
                    e += 1;
                    continue;
                }
                list[j] = merged;
                list.remove(i);
                joined = true;
            }
            i += 1;
        }
    }
    list.iter().map(|p| tidy(p)).collect()
}

fn ccw(r: &[V2]) -> Vec<V2> {
    let mut v = r.to_vec();
    if area2(r) < 0.0 {
        v.reverse();
    }
    v
}
fn cw(r: &[V2]) -> Vec<V2> {
    let mut v = r.to_vec();
    if area2(r) > 0.0 {
        v.reverse();
    }
    v
}

/// `sectionPieces(tris, o, n, ex, ey)`: the same area as convex polygons (counter-clockwise; holes left out of it).
pub fn section_pieces(tris: &[Tri], o: V3, n: V3, ex: V3, ey: V3) -> Vec<Vec<V2>> {
    let loops = section_loops(tris, o, n, ex, ey);
    if loops.is_empty() {
        return Vec::new();
    }
    let depth: Vec<usize> =
        loops.iter().enumerate().map(|(i, l)| loops.iter().enumerate().filter(|(j, mm)| *j != i && in_ring(l[0], mm)).count()).collect();
    let mut out: Vec<Vec<V2>> = Vec::new();
    for (i, outer) in loops.iter().enumerate() {
        if depth[i] % 2 == 1 {
            continue;
        }
        let ring = ccw(outer);
        let holes: Vec<Vec<V2>> =
            loops.iter().enumerate().filter(|(j, h)| depth[*j] == depth[i] + 1 && in_ring(h[0], outer)).map(|(_, h)| cw(h)).collect();
        let mut all: Vec<V2> = ring.clone();
        for h in &holes {
            all.extend_from_slice(h);
        }
        let idx = triangulate(&ring, &holes);
        let mut tri: Vec<Vec<V2>> = Vec::new();
        let mut k = 0;
        while k + 2 < idx.len() {
            let pts = [all.get(idx[k]), all.get(idx[k + 1]), all.get(idx[k + 2])];
            if let [Some(a), Some(b), Some(c)] = pts {
                let t = ccw(&[*a, *b, *c]);
                if area2(&t).abs() > 1e-3 {
                    tri.push(t);
                }
            }
            k += 3;
        }
        out.extend(join_convex(&tri));
    }
    out.into_iter().filter(|p| p.len() >= 3).collect()
}

/// `featureEdges(tris, deg)`: the edges where the surface turns by more than `deg` degrees (and the open ones).
pub fn feature_edges(tris: &[Tri], deg: f64) -> Vec<(V3, V3)> {
    let cos = m::cos((deg * std::f64::consts::PI) / 180.0);
    struct E {
        a: V3,
        b: V3,
        n1: V3,
        n2: Option<V3>,
    }
    let mut order: Vec<E> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for t in tris {
        let mm = cross_v(sub(t[1], t[0]), sub(t[2], t[0]));
        let l = m::hypot3(mm[0], mm[1], mm[2]);
        if !(l > 1e-6) {
            continue;
        }
        let nn = [mm[0] / l, mm[1] / l, mm[2] / l];
        let k: Vec<String> = t.iter().map(|p| key3(*p)).collect();
        for i in 0..3 {
            let (a, b) = (&k[i], &k[(i + 1) % 3]);
            let id = if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") };
            if let Some(&ix) = at.get(&id) {
                order[ix].n2 = Some(nn);
            } else {
                at.insert(id, order.len());
                order.push(E { a: t[i], b: t[(i + 1) % 3], n1: nn, n2: None });
            }
        }
    }
    order.into_iter().filter(|e| e.n2.is_none_or(|n2| dot(e.n1, n2) < cos)).map(|e| (e.a, e.b)).collect()
}
