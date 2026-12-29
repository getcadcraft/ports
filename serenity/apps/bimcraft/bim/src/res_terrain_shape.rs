//! res-terrain-shape.js (MW.1535, the JavaScript 0.17.0 `app/res-terrain-shape.js`): the ground's plain geometry. Pure: no model, no
//! tin. Points are `{ x, y, z }` (model mm), faces `[a, b, c]` index them, counter-clockwise in plan.
//!
//! `ring_problem` checks a boundary a person drew; `add_point` / `remove_point` / `move_point` edit the triangulation (a refused edit is
//! `None`); `layer_solids` makes one closed solid per layer of the ground, top first.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::{HashMap, HashSet};

use crate::js;

/// A ground point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
pub type Face = [usize; 3];

const TOL: f64 = 1.0; // mm
const NAN_PT: Pt = Pt { x: f64::NAN, y: f64::NAN, z: f64::NAN };

fn at(pts: &[Pt], i: usize) -> Pt {
    pts.get(i).copied().unwrap_or(NAN_PT)
}
fn orient(a: Pt, b: Pt, c: Pt) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}
/// `Math.sign`
fn sgn(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `ringProblem(ring)`: `None` | `"few"` | `"cross"` | `"small"`: a boundary a person drew (`[[x, y]…]`)
pub fn ring_problem(ring: &[[f64; 2]]) -> Option<&'static str> {
    let n0 = ring.len();
    let p: Vec<[f64; 2]> = ring
        .iter()
        .enumerate()
        .filter(|(i, q)| {
            let n = ring[(i + 1) % n0];
            (q[0] - n[0]).hypot(q[1] - n[1]) > TOL
        })
        .map(|(_, q)| *q)
        .collect();
    if p.len() < 3 {
        return Some("few");
    }
    let n = p.len();
    let o = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| sgn((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, d) = (p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]);
            if o(a, b, c) * o(a, b, d) <= 0.0 && o(c, d, a) * o(c, d, b) <= 0.0 && (truthy(o(a, b, c)) || truthy(o(a, b, d))) {
                return Some("cross");
            }
        }
    }
    let mut area = 0.0;
    for i in 0..n {
        area += p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1];
    }
    if area.abs() / 2.0 < 1e5 { Some("small") } else { None }
}

/// `addPoint(pts, faces, p)`: the faces and the new point's number (`p` is pushed onto `pts`, its triangle split); `None` = outside
pub fn add_point(pts: &mut Vec<Pt>, faces: &[Face], p: Pt) -> Option<(Vec<Face>, usize)> {
    let mut hit: Option<usize> = None;
    for (k, f) in faces.iter().enumerate() {
        let (a, b, c) = (at(pts, f[0]), at(pts, f[1]), at(pts, f[2]));
        let s = {
            let g = sgn(orient(a, b, c));
            if truthy(g) { g } else { 1.0 }
        };
        let inside = [(a, b), (b, c), (c, a)].iter().all(|(u, v)| s * orient(*u, *v, p) >= -TOL * (v.x - u.x).hypot(v.y - u.y));
        if inside {
            hit = Some(k);
            break;
        }
    }
    let hit = hit?;
    let i = pts.len();
    pts.push(Pt { x: p.x, y: p.y, z: p.z });
    let f = *faces.get(hit)?;
    let on = (0..3usize).find(|&k| {
        let (u, v) = (at(pts, f[k]), at(pts, f[(k + 1) % 3]));
        orient(u, v, p).abs() <= TOL * (v.x - u.x).hypot(v.y - u.y)
    });
    let mut out: Vec<Face> = faces.iter().enumerate().filter(|(k, _)| *k != hit).map(|(_, f)| *f).collect();
    match on {
        None => out.extend([[f[0], f[1], i], [f[1], f[2], i], [f[2], f[0], i]]),
        Some(on) => {
            let (u, v, w) = (f[on], f[(on + 1) % 3], f[(on + 2) % 3]);
            out.push([u, i, w]);
            out.push([i, v, w]);
            if let Some(k2) = out.iter().position(|g| g.contains(&u) && g.contains(&v) && !g.contains(&i)) {
                if let Some(x) = out[k2].iter().copied().find(|&q| q != u && q != v) {
                    out.splice(k2..=k2, [[v, i, x], [i, u, x]]);
                }
            }
        }
    }
    Some((out, i))
}

fn in_tri(p: Pt, a: Pt, b: Pt, c: Pt) -> bool {
    orient(a, b, p) >= -1e-6 && orient(b, c, p) >= -1e-6 && orient(c, a, p) >= -1e-6
}
/// `minAngle(a, b, c)`: the smallest of a triangle's three angles
pub fn min_angle(a: Pt, b: Pt, c: Pt) -> f64 {
    let ang = |p: Pt, q: Pt, r: Pt| {
        let (x1, y1, x2, y2) = (q.x - p.x, q.y - p.y, r.x - p.x, r.y - p.y);
        (x1 * y2 - y1 * x2).abs().atan2(x1 * x2 + y1 * y2)
    };
    js::min(js::min(ang(a, b, c), ang(b, c, a)), ang(c, a, b))
}
/// Triangles filling the simple counter-clockwise ring of point numbers (the best-shaped ear first); `open`: stop when no ear is left.
fn ear_clip(pts: &[Pt], ring: &[usize], open: bool) -> (Vec<Face>, Vec<usize>) {
    let mut r: Vec<usize> = ring.to_vec();
    let mut out: Vec<Face> = Vec::new();
    while r.len() >= 3 {
        let n = r.len();
        let (mut best, mut score): (Option<usize>, f64) = (None, -1.0);
        for k in 0..n {
            if open && (k == 0 || k == n - 1) {
                continue;
            }
            let (i, j, l) = (r[(k + n - 1) % n], r[k], r[(k + 1) % n]);
            let (a, b, c) = (at(pts, i), at(pts, j), at(pts, l));
            if orient(a, b, c) <= 1e-6 {
                continue;
            }
            if r.iter().any(|&q| q != i && q != j && q != l && in_tri(at(pts, q), a, b, c)) {
                continue;
            }
            let s = min_angle(a, b, c);
            if s > score {
                score = s;
                best = Some(k);
            }
        }
        let Some(best) = best else { break };
        out.push([r[(best + n - 1) % n], r[best], r[(best + 1) % n]]);
        r.remove(best);
    }
    (out, r)
}

/// `removePoint(pts, faces, i)`: the triangles round point i closed up again without it; `None` = refused
pub fn remove_point(pts: &[Pt], faces: &[Face], i: usize) -> Option<Vec<Face>> {
    let star: Vec<&Face> = faces.iter().filter(|f| f.contains(&i)).collect();
    if star.is_empty() {
        return None;
    }
    // a Map: first-insertion order, a later set of the same key replaces its value
    let mut next: Vec<(usize, usize)> = Vec::new();
    let mut has: HashSet<usize> = HashSet::new();
    for f in &star {
        let k = f.iter().position(|&q| q == i)?;
        let (a, b) = (f[(k + 1) % 3], f[(k + 2) % 3]);
        match next.iter_mut().find(|(x, _)| *x == a) {
            Some(e) => e.1 = b,
            None => next.push((a, b)),
        }
        has.insert(b);
    }
    let get = |a: usize| next.iter().find(|(x, _)| *x == a).map(|(_, b)| *b);
    let start = next.iter().map(|(a, _)| *a).find(|a| !has.contains(a));
    let first = start.or_else(|| next.first().map(|(a, _)| *a))?;
    let mut chain = vec![first];
    while let Some(n) = chain.last().copied().and_then(get) {
        if chain.len() > next.len() {
            break;
        }
        if n == first {
            break;
        }
        chain.push(n);
    }
    if chain.len() < next.len() {
        return None; // the point pinches two parts of the ground together
    }
    let open = start.is_some();
    let (tris, left) = ear_clip(pts, &chain, open);
    if !open && left.len() >= 3 {
        return None;
    }
    let mut out: Vec<Face> = faces.iter().filter(|f| !f.contains(&i)).copied().collect();
    out.extend(tris);
    if out.is_empty() { None } else { Some(out) }
}

/// `movePoint(pts, faces, i, p)`: a new point takes i's place (pushed onto `pts`); refused (`None`) when the ground would fold
pub fn move_point(pts: &mut Vec<Pt>, faces: &[Face], i: usize, p: Pt) -> Option<(Vec<Face>, usize)> {
    let star: Vec<&Face> = faces.iter().filter(|f| f.contains(&i)).collect();
    if star.is_empty() {
        return None;
    }
    let pick = |k: usize| if k == i { p } else { at(pts, k) };
    if star.iter().all(|f| orient(pick(f[0]), pick(f[1]), pick(f[2])) > 1.0) {
        // the triangles round it stay the right way up: only the point changes
        let n = pts.len();
        pts.push(Pt { x: p.x, y: p.y, z: p.z });
        let out = faces.iter().map(|f| if f.contains(&i) { f.map(|k| if k == i { n } else { k }) } else { *f }).collect();
        return Some((out, n));
    }
    let gone = remove_point(pts, faces, i)?;
    add_point(pts, &gone, p)
}

/// Split every triangle where `d` (a value at each point) changes sign, so that min / max of the two surfaces are flat on each piece.
/// `cols` are further per-point values interpolated to each new point.
fn split_at_zero(p: &mut Vec<Pt>, faces: &[Face], d: &mut Vec<f64>, cols: &mut [&mut Vec<f64>]) -> Vec<Face> {
    let mut cut: HashMap<(usize, usize), usize> = HashMap::new();
    let mut out: Vec<Face> = Vec::new();
    fn val(v: &[f64], i: usize) -> f64 {
        v.get(i).copied().unwrap_or(f64::NAN)
    }
    for f in faces {
        let sign = |d: &[f64], i: usize| -> i32 {
            let x = val(d, i);
            if x > 0.01 {
                1
            } else if x < -0.01 {
                -1
            } else {
                0
            }
        };
        let s: Vec<i32> = f.iter().map(|&i| sign(d, i)).collect();
        if !(s.contains(&1) && s.contains(&-1)) {
            out.push(*f);
            continue;
        }
        let mut poly: Vec<usize> = Vec::new();
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            poly.push(a);
            if s[k] * s[(k + 1) % 3] < 0 {
                let key = (a.min(b), a.max(b));
                let n = match cut.get(&key) {
                    Some(n) => *n,
                    None => {
                        let t = val(d, a) / (val(d, a) - val(d, b));
                        let n = p.len();
                        let (pa, pb) = (at(p, a), at(p, b));
                        p.push(Pt { x: pa.x + (pb.x - pa.x) * t, y: pa.y + (pb.y - pa.y) * t, z: pa.z + (pb.z - pa.z) * t });
                        for c in cols.iter_mut() {
                            let (ca, cb) = (val(c, a), val(c, b));
                            c.push(ca + (cb - ca) * t);
                        }
                        d.push(0.0);
                        cut.insert(key, n);
                        n
                    }
                };
                poly.push(n);
            }
        }
        let z: Vec<i32> = poly.iter().map(|&i| sign(d, i)).collect();
        let first = z.iter().position(|&v| v == 0);
        let second = first.and_then(|fi| z.iter().skip(fi + 1).position(|&v| v == 0).map(|q| q + fi + 1));
        let half = |from: usize, to: usize| -> Vec<usize> {
            let mut q = Vec::new();
            let mut k = from;
            loop {
                q.push(poly[k]);
                if k == to {
                    return q;
                }
                k = (k + 1) % poly.len();
            }
        };
        let parts: Vec<Vec<usize>> = match (first, second) {
            (Some(a), Some(b)) => vec![half(a, b), half(b, a)],
            _ => vec![poly.clone()],
        };
        for q in parts {
            for k in 1..q.len().saturating_sub(1) {
                out.push([q[0], q[k], q[k + 1]]);
            }
        }
    }
    out
}

/// A closed solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub coords: Vec<[f64; 3]>,
    pub tris: Vec<[usize; 3]>,
    /// mm³
    pub volume: f64,
}
/// A closed solid between `top` and `bot` over the faces with any thickness: top, underside and the walls round their outline.
fn solid(p: &[Pt], faces: &[Face], top: &[f64], bot: &[f64]) -> Solid {
    let mut coords: Vec<[f64; 3]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let (mut up, mut down): (HashMap<usize, usize>, HashMap<usize, usize>) = (HashMap::new(), HashMap::new());
    let v = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    let mut volume = 0.0;
    let used: Vec<&Face> = faces.iter().filter(|f| f.iter().any(|&i| v(top, i) - v(bot, i) > 0.5)).collect();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    let mut add = |e: (usize, usize), edges: &mut Vec<(usize, usize)>| {
        if edge_set.insert(e) {
            edges.push(e);
        }
    };
    macro_rules! vu {
        ($i:expr) => {{
            let i: usize = $i;
            match up.get(&i) {
                Some(n) => *n,
                None => {
                    let pt = at(p, i);
                    coords.push([pt.x, pt.y, v(top, i)]);
                    let n = coords.len() - 1;
                    up.insert(i, n);
                    n
                }
            }
        }};
    }
    macro_rules! vd {
        ($i:expr) => {{
            let i: usize = $i;
            if v(top, i) - v(bot, i) <= 0.5 {
                vu!(i)
            } else {
                match down.get(&i) {
                    Some(n) => *n,
                    None => {
                        let pt = at(p, i);
                        coords.push([pt.x, pt.y, v(bot, i)]);
                        let n = coords.len() - 1;
                        down.insert(i, n);
                        n
                    }
                }
            }
        }};
    }
    for f in &used {
        let (a, b, c) = (f[0], f[1], f[2]);
        let t = [vu!(a), vu!(b), vu!(c)];
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            tris.push(t);
        }
        let t = [vd!(a), vd!(c), vd!(b)];
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            tris.push(t);
        }
        volume += orient(at(p, a), at(p, b), at(p, c)).abs() / 2.0
            * (v(top, a) - v(bot, a) + v(top, b) - v(bot, b) + v(top, c) - v(bot, c))
            / 3.0;
        add((a, b), &mut edges);
        add((b, c), &mut edges);
        add((c, a), &mut edges);
    }
    for &(a, b) in &edges {
        if !edge_set.contains(&(b, a)) {
            let t = [vu!(b), vu!(a), vd!(a)];
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                tris.push(t);
            }
            let t = [vu!(b), vd!(a), vd!(b)];
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                tris.push(t);
            }
        }
    }
    Solid { coords, tris, volume }
}

/// `layerSolids({ pts, faces, g0, base, thick })`: one closed solid per layer, top first. `pts` = the finished ground, `g0` = the height
/// of the ground before pads at each point, `base` = the underside at each point, `thick` = `[t1 … tn−1]` (mm; the last layer takes the rest).
pub fn layer_solids(pts: &[Pt], faces: &[Face], g0: &[f64], base: &[f64], thick: &[f64]) -> Vec<Solid> {
    let mut p: Vec<Pt> = pts.to_vec();
    let mut g: Vec<f64> = g0.to_vec();
    let mut b: Vec<f64> = base.to_vec();
    let mut f: Vec<Face> = faces.to_vec();
    let mut depths: Vec<f64> = Vec::new();
    let mut c = 0.0;
    for t in thick {
        c += t;
        depths.push(c);
    }
    for dp in &depths {
        let mut d: Vec<f64> = p.iter().enumerate().map(|(i, q)| q.z - (g.get(i).copied().unwrap_or(f64::NAN) - dp)).collect();
        f = split_at_zero(&mut p, &f, &mut d, &mut [&mut g, &mut b]);
    }
    let gv = |i: usize| g.get(i).copied().unwrap_or(f64::NAN);
    let bv = |i: usize| b.get(i).copied().unwrap_or(f64::NAN);
    let mut lines: Vec<Vec<f64>> = vec![p.iter().map(|q| q.z).collect()];
    for dk in &depths {
        lines.push(p.iter().enumerate().map(|(i, q)| js::max(bv(i), js::min(q.z, gv(i) - dk))).collect());
    }
    lines.push((0..p.len()).map(bv).collect());
    (0..lines.len() - 1).map(|k| solid(&p, &f, &lines[k], &lines[k + 1])).collect()
}
