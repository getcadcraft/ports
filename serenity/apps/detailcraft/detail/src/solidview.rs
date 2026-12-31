//! solidview.js — a close view of a few parts with hidden lines removed, for detail drawings (field connections).
//! No DOM. Millimetres.
//!
//!   part_solid(part) / bolt_solids(bolt) → solids      from the built model (build.rs)
//!   view_of(solids, { o, R, U, N, win, near }) → { lines, cut, breaks }
//!     o        the point of the model at (0, 0) of the view; R right, U up, N toward the eye (R × U = N)
//!     win      [x0, x1, y0, y1], what the view shows, mm from o
//!     near     cutting plane, mm from o along N: what stands in front is taken away, and what it cuts goes in `cut`
//!     lines    the edges that can be seen, [x, y] in the view; breaks: where the window cuts a member short
//!
//! A solid is an extrusion: a ring (and its holes) at one end, the same ring at the other, joined by plane faces. An edge
//! is sampled along its length and each change from seen to hidden is then found by halving, so it ends where it
//! should within a hundredth of a millimetre on paper. Meant for a connection at a time, not for a whole building.

use crate::build::Part;
use crate::connections::Bolt;
use crate::geom::{V3, add, cross, dot, len, mul, norm, sub, to_world};
use crate::js::{cos, hypot, max, min, num_to_string, ord, round, sin};
use serde_json::Value;
use std::f64::consts::PI;

/// One face of a solid: rings (outline, then holes) and its plane (normal, offset).
#[derive(Clone, Debug)]
pub struct Face {
    pub loops: Vec<Vec<V3>>,
    pub n: V3,
    pub d: f64,
}
/// One edge: its ends and the two faces it bounds.
#[derive(Clone, Debug)]
pub struct Edge {
    pub a: V3,
    pub b: V3,
    pub f: [usize; 2],
    pub sharp: bool,
}
/// An extruded solid.
#[derive(Clone, Debug)]
pub struct Solid {
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    /// a part solid (`{ part }` / `{ part, plate }` in the JS); a bolt solid has no part
    pub has_part: bool,
    pub plate: bool,
}

fn face(loops: Vec<Vec<V3>>) -> Face {
    let l = loops.first().cloned().unwrap_or_default();
    let mut n: V3 = [0.0, 0.0, 0.0];
    let mut i = 1usize;
    while i + 1 < l.len() {
        n = add(n, cross(sub(l[i], l[0]), sub(l[i + 1], l[0])));
        i += 1;
    }
    let n = norm(n);
    let d = dot(n, l.first().copied().unwrap_or([0.0; 3]));
    Face { loops, n, d }
}

/// `extrude(a, b, { round, part, plate, bolt })`.
pub fn extrude(a: &[Vec<V3>], b: &[Vec<V3>], round: bool, has_part: bool, plate: bool) -> Solid {
    let ends = [face(a.to_vec()), face(b.to_vec())];
    let mut faces = ends.to_vec();
    let mut edges: Vec<Edge> = Vec::new();
    for (k, ring) in a.iter().enumerate() {
        let to = b.get(k).cloned().unwrap_or_default();
        let n = ring.len();
        let mut sides: Vec<usize> = Vec::with_capacity(n);
        for i in 0..n {
            let p = ring[i];
            let t = to.get(i).copied().unwrap_or(p);
            let p2 = ring[(i + 1) % n];
            let t2 = to.get((i + 1) % n).copied().unwrap_or(p2);
            sides.push(faces.len());
            faces.push(face(vec![vec![p, p2, t2, t]]));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            let after = sides[i];
            let before = sides[(i + n - 1) % n];
            let (ti, tj) = (to.get(i).copied().unwrap_or(ring[i]), to.get(j).copied().unwrap_or(ring[j]));
            edges.push(Edge { a: ring[i], b: ring[j], f: [0, after], sharp: true });
            edges.push(Edge { a: ti, b: tj, f: [1, after], sharp: true });
            let bn = faces[before].n;
            let an = faces[after].n;
            edges.push(Edge { a: ring[i], b: ti, f: [before, after], sharp: !round && dot(bn, an).abs() < 0.9 });
        }
    }
    Solid { faces, edges, has_part, plate }
}

fn prism(c: V3, axis: V3, h: f64, r: f64, n: usize) -> Solid {
    let z = norm(axis);
    let e1 = norm(cross(z, if z[2].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] }));
    let e2 = cross(z, e1);
    let ring = |p: V3| -> Vec<V3> {
        (0..n)
            .map(|i| {
                let t = (i as f64 + 0.5) * 2.0 * PI / n as f64;
                add(p, add(mul(e1, r * cos(t)), mul(e2, r * sin(t))))
            })
            .collect()
    };
    let a = vec![ring(c)];
    let b = vec![ring(add(c, mul(z, h)))];
    extrude(&a, &b, n > 8, false, false)
}

/// The part as JSON for `plate_shape::world_loops` / `world_corners` (the outline with its profile b and t).
pub fn part_value(p: &Part) -> Value {
    serde_json::json!({
        "length": p.length,
        "profile": { "b": p.profile.b(), "t": p.profile.t(), "kind": p.profile.kind },
        "frame": crate::build::frame_json(&p.frame),
        "voff": p.voff,
        "outline": p.outline.clone().unwrap_or(Value::Null)
    })
}

/// A ring cut by a level line: what is under v = at (keep -1) or over it (keep 1).
fn keep_side(ring: &[[f64; 2]], at: f64, keep: f64) -> Vec<[f64; 2]> {
    let inn = |p: &[f64; 2]| (p[1] - at) * keep >= 0.0;
    let mut out = Vec::new();
    for (i, a) in ring.iter().enumerate() {
        let Some(b) = ring.get((i + 1) % ring.len()) else { continue };
        if inn(a) {
            out.push(*a);
        }
        if inn(a) != inn(b) {
            out.push([a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]), at]);
        }
    }
    out
}
fn cope_of(c: &crate::state::Cut) -> crate::cope::Cope {
    crate::cope::Cope { length: c.length, depth: c.depth, depth_in: c.depth_in, r: c.r }
}
/// A member with copes: its whole section between them, and what each cope leaves of it out to the end.
fn coped_solid(part: &Part, copes: &[&crate::state::Cut]) -> Solid {
    let l = part.length;
    let h = part.profile.depth / 2.0;
    let ring: Vec<[f64; 2]> = part.profile.loops.first().cloned().unwrap_or_default();
    let at = |x: f64, r: &[[f64; 2]]| -> Vec<Vec<V3>> { vec![r.iter().map(|&[u, v]| to_world(&part.frame, x, u, v, part.voff)).collect()] };
    let (mut faces, mut edges): (Vec<Face>, Vec<Edge>) = (Vec::new(), Vec::new());
    let stops = |end: &str| -> Vec<f64> {
        let mut v: Vec<f64> = Vec::new();
        for c in copes.iter().filter(|c| c.end == end) {
            let x = min(c.length, l / 2.0);
            if !v.contains(&x) {
                v.push(x);
            }
        }
        v.sort_by(|a, b| ord(a - b));
        v
    };
    // pieces from the start to the end: [x0, x1, ring]; copes of two lengths at one end make two steps
    let (left, right) = (stops("start"), stops("end"));
    let mut xs = vec![0.0];
    xs.extend(left);
    xs.extend(right.iter().map(|x| l - x).rev());
    xs.push(l);
    let top = |c: &crate::state::Cut| c.side == "top";
    let cut_v = |c: &crate::state::Cut, x: f64| -> f64 {
        (if top(c) { h } else { -h })
            - (if top(c) { 1.0 } else { -1.0 }) * crate::cope::cope_depth_at(&cope_of(c), if c.end == "start" { x } else { l - x })
    };
    let in_cope = |c: &crate::state::Cut, x: f64| if c.end == "start" { x < c.length } else { x > l - c.length };
    let rings: Vec<Vec<[f64; 2]>> = (0..xs.len().saturating_sub(1))
        .map(|i| {
            let mid = (xs[i] + xs[i + 1]) / 2.0;
            copes
                .iter()
                .fold(ring.clone(), |r, c| if in_cope(c, mid) { keep_side(&r, cut_v(c, mid), if top(c) { -1.0 } else { 1.0 }) } else { r })
        })
        .collect();
    // each piece's ring at its two ends: a sloped cut's points slid to where the cut is there
    let slid = |r: &[[f64; 2]], i: usize, x: f64| -> Vec<[f64; 2]> {
        let mid = (xs[i] + xs[i + 1]) / 2.0;
        let mut q: Vec<[f64; 2]> = r.to_vec();
        for c in copes {
            if crate::cope::cope_sloped(&cope_of(c)) && in_cope(c, mid) {
                let (v0, v1) = (cut_v(c, mid), cut_v(c, x));
                q = q.iter().map(|p| if (p[1] - v0).abs() < 1e-6 { [p[0], v1] } else { *p }).collect();
            }
        }
        q
    };
    let on_ring = |p: [f64; 2], r: &[[f64; 2]]| -> bool {
        r.iter().enumerate().any(|(i, a)| {
            let b = r[(i + 1) % r.len()];
            let d = [b[0] - a[0], b[1] - a[1]];
            let q = if hypot(d[0], d[1]) != 0.0 { hypot(d[0], d[1]) } else { 1.0 };
            let k = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / q;
            k > -0.01 && k < q + 0.01 && ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / q < 0.01
        })
    };
    for (i, r) in rings.iter().enumerate() {
        if r.len() < 3 {
            continue;
        }
        let s = extrude(&at(xs[i], &slid(r, i, xs[i])), &at(xs[i + 1], &slid(r, i, xs[i + 1])), false, true, false);
        let n = r.len();
        let off = faces.len();
        faces.extend(s.faces);
        // three edges a side: at its start, at its end, along it; where two pieces meet, a side that goes on has no edge
        for (k, e) in s.edges.into_iter().enumerate() {
            let (j, side) = (k % 3, k / 3);
            let next = match j {
                0 => i.checked_sub(1).and_then(|p| rings.get(p)),
                1 => rings.get(i + 1),
                _ => None,
            };
            let (a, b) = (r[side], r[(side + 1) % n]);
            if next.is_some_and(|nx| on_ring([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], nx)) {
                continue;
            }
            edges.push(Edge { f: [e.f[0] + off, e.f[1] + off], ..e });
        }
    }
    Solid { faces, edges, has_part: true, plate: false }
}
/// A rolled member (curve.js): its section carried through stations along it, a piece of plane faces between each two. The pieces' rings are edges only at
/// the part's two ends; along it, the edges where the faces turn sharply.
fn rolled_solid(part: &Part, c: &crate::curve::PartCurve) -> Solid {
    let xs = crate::curve::stations(c, 0.0, part.length);
    let end_x = |e: &str, u: f64, v: f64| part.end_x(e, u, v);
    let ring = |x: f64| -> Vec<Vec<V3>> {
        part.profile
            .loops
            .iter()
            .map(|l| l.iter().map(|&[u, v]| crate::curve::rolled_point(c, &part.frame, part.voff, &end_x, x, u, v)).collect())
            .collect()
    };
    let last = xs.len().saturating_sub(2);
    let (mut faces, mut edges): (Vec<Face>, Vec<Edge>) = (Vec::new(), Vec::new());
    if xs.len() < 2 {
        return Solid { faces, edges, has_part: true, plate: false };
    }
    for i in 0..=last {
        let s = extrude(&ring(xs[i]), &ring(xs[i + 1]), false, true, false);
        // its faces: the two ends, then the sides; its edges: at the start, at the end and along, for each side
        let mut map: Vec<Option<usize>> = vec![None; s.faces.len()];
        // the sides, then the first end (at the start), then the last (at the end)
        let order = (2..s.faces.len()).chain(if i == 0 { Some(0) } else { None }).chain(if i == last { Some(1) } else { None });
        for k in order {
            if let (Some(f), Some(slot)) = (s.faces.get(k), map.get_mut(k)) {
                *slot = Some(faces.len());
                faces.push(f.clone());
            }
        }
        for (k, e) in s.edges.iter().enumerate() {
            let on = if k % 3 == 0 {
                i == 0
            } else if k % 3 == 1 {
                i == last
            } else {
                e.sharp
            };
            if on && let (Some(Some(a)), Some(Some(b))) = (map.get(e.f[0]), map.get(e.f[1])) {
                edges.push(Edge { f: [*a, *b], ..e.clone() });
            }
        }
    }
    Solid { faces, edges, has_part: true, plate: false }
}

/// `partSolid(part)`: a plate with its outline and holes (a slot as its own ring), a member with its section and cut ends, a member with copes of a one-ring
/// section with them cut out, a rolled member along its arc.
pub fn part_solid(part: &Part) -> Solid {
    if let Some(c) = &part.shaped.curve {
        return rolled_solid(part, c);
    }
    if part.profile.kind == "PL" {
        let t = part.profile.t() / 2.0;
        let holes: Vec<&crate::build::Hole> = part.holes.iter().filter(|h| h.face == "plate").collect();
        let ring_at = |h: &crate::build::Hole, v: f64| -> Vec<V3> {
            let pts: Vec<[f64; 2]> = match h.slot {
                Some(s) => crate::slot::slot_ring([h.x, h.y], h.d / 2.0, s.run / 2.0, crate::slot::slot_dir(s), 8),
                None => (0..16)
                    .map(|i| {
                        let a = i as f64 * PI / 8.0;
                        [h.x + h.d / 2.0 * cos(a), h.y + h.d / 2.0 * sin(a)]
                    })
                    .collect(),
            };
            pts.iter().map(|&[x, y]| to_world(&part.frame, x, y, v, part.voff)).collect()
        };
        let mut a = crate::plate_shape::world_loops(&part_value(part), -t, 7.5);
        let mut b = crate::plate_shape::world_loops(&part_value(part), t, 7.5);
        for h in &holes {
            a.push(ring_at(h, -t));
            b.push(ring_at(h, t));
        }
        return extrude(&a, &b, false, true, true);
    }
    let copes: Vec<&crate::state::Cut> = part.cuts.iter().filter(|c| c.kind == "cope" && c.length > 0.0).collect();
    if !copes.is_empty() && part.profile.loops.len() == 1 && part.end_cuts.is_none() {
        return coped_solid(part, &copes);
    }
    let end = |e: &str| -> Vec<Vec<V3>> {
        part.profile
            .loops
            .iter()
            .map(|l| l.iter().map(|&[u, v]| to_world(&part.frame, part.end_x(e, u, v), u, v, part.voff)).collect())
            .collect()
    };
    extrude(&end("start"), &end("end"), false, true, false)
}

/// `boltSolids(b)`: head, shank and nut.
pub fn bolt_solids(b: &Bolt) -> Vec<Solid> {
    let z = norm(b.axis);
    let r = 0.8 * b.d / cos(PI / 6.0);
    vec![
        prism(b.head, mul(z, -1.0), 0.62 * b.d, r, 6),
        prism(b.head, z, b.length, b.d / 2.0, 16),
        prism(add(b.head, mul(z, b.grip)), z, 0.9 * b.d, r, 6),
    ]
}

fn inside(x: f64, y: f64, loops: &[Vec<V3>]) -> bool {
    let mut r = false;
    for l in loops {
        let n = l.len();
        let mut i = 0usize;
        let mut j = n.saturating_sub(1);
        while i < n {
            if (l[i][1] > y) != (l[j][1] > y) && x < (l[j][0] - l[i][0]) * (y - l[i][1]) / (l[j][1] - l[i][1]) + l[i][0] {
                r = !r;
            }
            j = i;
            i += 1;
        }
    }
    r
}

/// The part of a → b inside the window: [t0, t1] or null.
fn within(a: &V3, b: &V3, win: &[f64; 4]) -> Option<(f64, f64)> {
    let (mut s, mut e) = (0.0, 1.0);
    for (k, lo, hi) in [(0usize, win[0], win[1]), (1usize, win[2], win[3])] {
        let d = b[k] - a[k];
        if d.abs() < 1e-9 {
            if a[k] < lo || a[k] > hi {
                return None;
            }
            continue;
        }
        let p = (lo - a[k]) / d;
        let q = (hi - a[k]) / d;
        s = max(s, min(p, q));
        e = min(e, max(p, q));
    }
    if e - s > 1e-9 { Some((s, e)) } else { None }
}

fn at(a: &V3, b: &V3, k: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

fn rnd(x: f64) -> String {
    num_to_string(round(x) + 0.0)
}

/// Lines on paper (the depth is dropped), those that lie on each other made one: a box's back edge behind its front one.
fn merge(lines: Vec<[V3; 2]>) -> Vec<[[f64; 2]; 2]> {
    // insertion-ordered buckets by key (d0, d1, offset)
    let mut by: Vec<(String, [f64; 2], f64, Vec<[f64; 2]>)> = Vec::new();
    for [p, q] in lines {
        let mut d = [q[0] - p[0], q[1] - p[1]];
        let l = hypot(d[0], d[1]);
        if l < 1e-6 {
            continue;
        }
        d = [d[0] / l, d[1] / l];
        if d[0] < -1e-6 || (d[0].abs() <= 1e-6 && d[1] < 0.0) {
            d = [-d[0], -d[1]];
        }
        let off = d[0] * p[1] - d[1] * p[0];
        let key = format!("{},{}|{}", rnd(d[0] * 2000.0), rnd(d[1] * 2000.0), rnd(off * 5.0));
        let mut s = [p[0] * d[0] + p[1] * d[1], q[0] * d[0] + q[1] * d[1]];
        s.sort_by(|a, b| ord(a - b));
        match by.iter_mut().find(|x| x.0 == key) {
            Some(e) => e.3.push(s),
            None => by.push((key, d, off, vec![s])),
        }
    }
    let mut out: Vec<[[f64; 2]; 2]> = Vec::new();
    for (_, d, off, mut runs) in by {
        let at_s = |s: f64| -> [f64; 2] { [d[0] * s - d[1] * off, d[1] * s + d[0] * off] };
        runs.sort_by(|a, b| ord(a[0] - b[0]));
        let mut run: Option<[f64; 2]> = None;
        for s in runs {
            if let Some(r) = run.as_mut()
                && s[0] <= r[1] + 0.05
            {
                r[1] = max(r[1], s[1]);
                continue;
            }
            if let Some(r) = run {
                out.push([at_s(r[0]), at_s(r[1])]);
            }
            run = Some(s);
        }
        if let Some(r) = run {
            out.push([at_s(r[0]), at_s(r[1])]);
        }
    }
    out
}

/// A view of a few solids: the model point at the view origin, the axes, the window and the cutting plane.
#[derive(Clone, Copy, Debug)]
pub struct ViewInput {
    pub o: V3,
    pub r: V3,
    pub u: V3,
    pub n: V3,
    pub win: [f64; 4],
    pub near: f64,
}
/// What a view draws: visible lines, cut lines and break lines (paper-plane pairs, mm from the view origin's axes).
#[derive(Clone, Debug, Default)]
pub struct ViewOut {
    pub lines: Vec<[[f64; 2]; 2]>,
    pub cut: Vec<[[f64; 2]; 2]>,
    pub breaks: Vec<[[f64; 2]; 2]>,
}

#[derive(Clone, Debug)]
struct PFace {
    loops: Vec<Vec<V3>>,
    n: V3,
    d: f64,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    z0: f64,
    z1: f64,
}

/// `viewOf(solids, { o, R, U, N, win, near })`.
pub fn view_of(solids: &[Solid], v: &ViewInput) -> ViewOut {
    view_of_step(solids, v, 5.0)
}
/// `viewOf(solids, { o, R, U, N, win, near, step })` of 0.17: `step` is how far apart an edge is tried for something in front of it, mm (a whole member at 1:50
/// needs no 5 mm).
pub fn view_of_step(solids: &[Solid], v: &ViewInput, step: f64) -> ViewOut {
    let proj = |p: V3| -> V3 {
        let q = sub(p, v.o);
        [dot(q, v.r), dot(q, v.u), dot(q, v.n)]
    };
    let mut lines: Vec<[V3; 2]> = Vec::new();
    let mut cut: Vec<[V3; 2]> = Vec::new();
    let mut breaks: Vec<[[f64; 2]; 2]> = Vec::new();
    let list: Vec<(&Solid, Vec<PFace>)> = solids
        .iter()
        .map(|s| {
            let faces: Vec<PFace> = s
                .faces
                .iter()
                .map(|f| {
                    let loops: Vec<Vec<V3>> = f.loops.iter().map(|l| l.iter().map(|&p| proj(p)).collect()).collect();
                    let n = [dot(f.n, v.r), dot(f.n, v.u), dot(f.n, v.n)];
                    let d = f.d - dot(f.n, v.o);
                    let all = loops.iter().flatten().copied();
                    let x0 = all.clone().map(|p| p[0]).fold(f64::INFINITY, f64::min);
                    let x1 = all.clone().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
                    let y0 = all.clone().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                    let y1 = all.clone().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                    let z0 = all.clone().map(|p| p[2]).fold(f64::INFINITY, f64::min);
                    let z1 = all.map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
                    PFace { loops, n, d, x0, x1, y0, y1, z0, z1 }
                })
                .collect();
            (s, faces)
        })
        .collect();
    let covers: Vec<PFace> = list
        .iter()
        .flat_map(|(_, fs)| fs.iter())
        .filter(|f| f.n[2].abs() > 0.02 && f.x1 > v.win[0] && f.x0 < v.win[1] && f.y1 > v.win[2] && f.y0 < v.win[3])
        .cloned()
        .collect();
    let covered = |x: f64, y: f64, z: f64| -> bool {
        if y.is_nan() || x.is_nan() || z.is_nan() {
            return false;
        }
        covers.iter().any(|f| {
            if f.z1 < z || x < f.x0 || x > f.x1 || y < f.y0 || y > f.y1 {
                return false;
            }
            let d = (f.d - f.n[0] * x - f.n[1] * y) / f.n[2];
            d > z + 0.5 && d < v.near - 1e-6 && inside(x, y, &f.loops)
        })
    };
    let trace = |a: V3, b: V3, out: &mut Vec<[V3; 2]>| {
        let Some((mut s0, mut s1)) = within(&a, &b, &v.win) else { return };
        if a[2] > v.near - 1e-6 && b[2] > v.near - 1e-6 {
            return;
        }
        if a[2] > v.near || b[2] > v.near {
            let k = (v.near - a[2]) / (b[2] - a[2]);
            if a[2] > v.near {
                s0 = max(s0, k);
            } else {
                s1 = min(s1, k);
            }
        }
        let l = hypot(b[0] - a[0], b[1] - a[1]);
        let long = l * (s1 - s0);
        if long < 0.5 {
            return;
        }
        let nx = -(b[1] - a[1]) / l * 0.25;
        let ny = (b[0] - a[0]) / l * 0.25;
        let seen = |k: f64| -> bool {
            let q = at(&a, &b, k);
            !covered(q[0] + nx, q[1] + ny, q[2]) || !covered(q[0] - nx, q[1] - ny, q[2])
        };
        let nf = max(2.0, (long / step).ceil());
        let n = if nf.is_finite() && nf >= 0.0 { nf as usize } else { 2 };
        let (mut from, mut was, mut k0) = (None::<f64>, None::<bool>, s0);
        for i in 0..n {
            let k = s0 + (s1 - s0) * (i as f64 + 0.5) / n as f64;
            let now = seen(k);
            if was.is_none() {
                if now {
                    from = Some(s0);
                }
            } else if Some(now) != was {
                let (mut p, mut q) = (k0, k);
                let w = was.unwrap_or(false);
                for _ in 0..8 {
                    let m = (p + q) / 2.0;
                    if seen(m) == w {
                        p = m;
                    } else {
                        q = m;
                    }
                }
                if now {
                    from = Some(q);
                } else {
                    if let Some(f) = from {
                        out.push([at(&a, &b, f), at(&a, &b, p)]);
                    }
                    from = None;
                }
            }
            was = Some(now);
            k0 = k;
        }
        if let Some(f) = from {
            out.push([at(&a, &b, f), at(&a, &b, s1)]);
        }
    };
    for (s, faces) in &list {
        let mut own: Vec<[V3; 2]> = Vec::new();
        let mut own_cut: Vec<[V3; 2]> = Vec::new();
        for e in &s.edges {
            let f = faces.get(e.f[0]).map_or(0.0, |q| q.n[2]);
            let g = faces.get(e.f[1]).map_or(0.0, |q| q.n[2]);
            if !e.sharp && (f > 1e-6) == (g > 1e-6) {
                continue;
            }
            trace(proj(e.a), proj(e.b), &mut own);
        }
        let has_front = faces.iter().any(|f| f.z1 > v.near);
        let has_back = faces.iter().any(|f| f.z0 < v.near);
        if has_front && has_back {
            for f in faces {
                if f.n[2].abs() > 0.9999 {
                    continue;
                }
                let mut xs: Vec<V3> = Vec::new();
                for l in &f.loops {
                    let n = l.len();
                    for i in 0..n {
                        let a = l[i];
                        let b = l[(i + 1) % n];
                        if (a[2] > v.near) != (b[2] > v.near) {
                            xs.push(at(&a, &b, (v.near - a[2]) / (b[2] - a[2])));
                        }
                    }
                }
                xs.sort_by(|p, q| ord((q[0] - p[0]) * f.n[1] + (p[1] - q[1]) * f.n[0]));
                let mut i = 0usize;
                while i + 1 < xs.len() {
                    if let Some((t0, t1)) = within(&xs[i], &xs[i + 1], &v.win) {
                        own_cut.push([at(&xs[i], &xs[i + 1], t0), at(&xs[i], &xs[i + 1], t1)]);
                    }
                    i += 2;
                }
            }
        }
        lines.extend(own.iter().copied());
        cut.extend(own_cut.iter().copied());
        if !s.has_part || s.plate {
            continue;
        }
        let ext = [
            faces.iter().map(|f| f.x0).fold(f64::INFINITY, f64::min),
            faces.iter().map(|f| f.x1).fold(f64::NEG_INFINITY, f64::max),
            faces.iter().map(|f| f.y0).fold(f64::INFINITY, f64::min),
            faces.iter().map(|f| f.y1).fold(f64::NEG_INFINITY, f64::max),
        ];
        for i in 0..4usize {
            if if i % 2 == 1 { ext[i] < v.win[i] + 1.0 } else { ext[i] > v.win[i] - 1.0 } {
                continue;
            }
            let k = if i < 2 { 0 } else { 1 };
            let on: Vec<f64> = own
                .iter()
                .chain(own_cut.iter())
                .flat_map(|seg| seg.iter())
                .filter(|p| (p[k] - v.win[i]).abs() < 0.5)
                .map(|p| p[1 - k])
                .collect();
            if on.len() < 2 {
                continue;
            }
            let lo = on.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = on.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if hi - lo > 8.0 {
                if k == 1 {
                    breaks.push([[lo, v.win[i]], [hi, v.win[i]]]);
                } else {
                    breaks.push([[v.win[i], lo], [v.win[i], hi]]);
                }
            }
        }
    }
    let _ = len;
    ViewOut { lines: merge(lines), cut: merge(cut), breaks }
}
