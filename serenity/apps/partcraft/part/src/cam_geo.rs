//! cam.js — the geometry helpers behind `machineModel` (0.17.0): `circum`, `arcThrough`, `snapLoop`, `chainLine`,
//! `chainOpen`, `crossDist`, `stockLoop` and `smallestBlock`. The JS decides "already joined" by array identity
//! (`p.e !== q.s`); prims held as values have no identity, so a joint is always rebuilt from the previous end, which yields
//! the same numbers (identical arrays are equal) and is what the JS does for every joint that is not one shared array.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];

fn pt(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn s_of(p: &Value) -> P2 {
    pt(p.get("s"))
}
fn e_of(p: &Value) -> P2 {
    pt(p.get("e"))
}
/// `mod(a, m)`: the JS modulo that keeps the sign of m.
pub fn modulo(a: f64, m: f64) -> f64 {
    ((a % m) + m) % m
}

/// `circum(a, b, c)`: the circle through three points `{c, r}`, None for collinear points.
pub fn circum(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let (ax, ay, bx, by, cx, cy) = (a[0], a[1], b[0], b[1], c[0], c[1]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-14 {
        return None;
    }
    let (a2, b2, c2) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    let ux = (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d;
    let uy = (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d;
    Some(([ux, uy], js::hypot2(ax - ux, ay - uy)))
}

fn ang(c: P2, p: P2) -> f64 {
    (p[1] - c[1]).atan2(p[0] - c[0])
}

/// `arcThrough(c, r, s, m, e)`: the arc about c from s to e passing through m.
pub fn arc_through(c: P2, r: f64, s: P2, m: P2, e: P2) -> Value {
    let (a0, am, a1) = (ang(c, s), ang(c, m), ang(c, e));
    let ccw = modulo(am - a0, o::TAU) < modulo(a1 - a0, o::TAU) || dist(s, e) < 1e-12;
    let mut sw = if ccw { modulo(a1 - a0, o::TAU) } else { -modulo(a0 - a1, o::TAU) };
    if sw.abs() < 1e-12 {
        sw = if ccw { o::TAU } else { -o::TAU };
    }
    o::arc(c, r, a0, sw, Some(s), Some(e))
}

/// `crossDist(p, a, b)`: signed distance of p from the line a b (the distance to a for a point-line).
pub fn cross_dist(p: P2, a: P2, b: P2) -> f64 {
    let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
    if l < 1e-15 {
        return js::hypot2(p[0] - a[0], p[1] - a[1]);
    }
    ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l
}

/// A circle of a model's edge as `snapLoop` reads it: centre, radius, the two ends `a` `b` and a point `at` on it.
#[derive(Clone, Copy, Debug)]
pub struct EdgeCircle {
    pub c: P2,
    pub r: f64,
    pub a: P2,
    pub b: P2,
    pub at: P2,
}

/// Rebuild a prim so that it starts at `from` (and ends at `to` when given): the JS's joining step.
fn rejoin(q: &Value, from: P2, to: Option<P2>) -> Value {
    let end = to.unwrap_or_else(|| e_of(q));
    if jv::s(q, "k") == "L" {
        o::line(from, end)
    } else {
        o::arc(pt(q.get("c")), jv::n(q, "r"), jv::n(q, "a0"), jv::n(q, "sw"), Some(from), Some(end))
    }
}

/// `snapLoop(pts, zEnds, zCirc, tol)`: a mesh boundary loop (2D points) as exact prims: corners snapped to edge ends, arcs
/// onto edge circles.
pub fn snap_loop(pts: &[P2], z_ends: &[P2], z_circ: &[EdgeCircle], tol: f64) -> Vec<Value> {
    let n = pts.len();
    let corner: Vec<Option<P2>> = pts
        .iter()
        .map(|p| {
            let mut best = None;
            let mut bd = tol;
            for q in z_ends {
                let d = js::hypot2(p[0] - q[0], p[1] - q[1]);
                if d < bd {
                    bd = d;
                    best = Some(*q);
                }
            }
            best
        })
        .collect();
    let ci: Vec<usize> = (0..n).filter(|&i| corner[i].is_some()).collect();
    let on_c = |p: P2, c: &EdgeCircle| (js::hypot2(p[0] - c.c[0], p[1] - c.c[1]) - c.r).abs() < tol;
    if ci.is_empty() {
        return (0..n).map(|i| o::line(pts[i], pts[(i + 1) % n])).collect();
    }
    let mut out: Vec<Value> = Vec::new();
    for k in 0..ci.len() {
        let (i, j) = (ci[k], ci[(k + 1) % ci.len()]);
        let span = if j > i { j - i } else { j + n - i };
        let mids: Vec<P2> = (1..span).map(|s| pts[(i + s) % n]).collect();
        let (Some(s), Some(e)) = (corner[i], corner[j]) else { continue };
        let cand = if !mids.is_empty() {
            z_circ.iter().find(|c| on_c(s, c) && on_c(e, c) && mids.iter().all(|&p| on_c(p, c)))
        } else {
            z_circ.iter().find(|c| {
                dist(s, e) > tol
                    && ((dist(c.a, s) < tol && dist(c.b, e) < tol) || (dist(c.a, e) < tol && dist(c.b, s) < tol))
                    && cross_dist(c.at, s, e).abs() > tol
            })
        };
        if let Some(c) = cand {
            let m = if mids.is_empty() { c.at } else { mids[mids.len() / 2] };
            out.push(arc_through(c.c, c.r, s, m, e));
        } else if !mids.is_empty() && !mids.iter().all(|&p| cross_dist(p, s, e).abs() < tol) {
            let mut prev = s;
            for &p in &mids {
                out.push(o::line(prev, p));
                prev = p;
            }
            out.push(o::line(prev, e));
        } else if dist(s, e) > 1e-12 {
            out.push(o::line(s, e));
        }
    }
    let m = out.len();
    for k in 0..m {
        let p = out[k].clone();
        let q = out[(k + 1) % m].clone();
        let same = m == 1;
        out[(k + 1) % m] = if jv::s(&q, "k") == "L" {
            o::line(e_of(&p), e_of(&q))
        } else {
            rejoin(&q, e_of(&p), Some(if same { e_of(&p) } else { e_of(&q) }))
        };
    }
    out
}

/// `chainLine(prims, tol)`: order and orient prims into one open line (no branch, no gap), joined end to start, or None. The
/// first pick's end comes first.
pub fn chain_line(prims: &[Value], tol: f64) -> Option<Vec<Value>> {
    let n = prims.len();
    struct End {
        i: usize,
        s: bool,
        p: P2,
    }
    let ends: Vec<End> =
        prims.iter().enumerate().flat_map(|(i, p)| [End { i, s: true, p: s_of(p) }, End { i, s: false, p: e_of(p) }]).collect();
    let cnt = |q: P2| ends.iter().filter(|x| dist(x.p, q) < tol).count();
    let free: Vec<&End> = ends.iter().filter(|x| cnt(x.p) == 1).collect();
    if free.len() != 2 || ends.iter().any(|x| cnt(x.p) > 2) {
        return None;
    }
    let mut cur = free.iter().find(|x| x.i == 0).copied().unwrap_or(free[0]);
    let mut used = vec![false; n];
    let mut out: Vec<Value> = Vec::new();
    for _ in 0..n {
        let p = &prims[cur.i];
        used[cur.i] = true;
        let q = if cur.s { p.clone() } else { o::reverse_prim(p) };
        out.push(q.clone());
        let qe = e_of(&q);
        match ends.iter().find(|x| !used[x.i] && dist(x.p, qe) < tol) {
            Some(nx) => cur = nx,
            None => break,
        }
    }
    if out.len() != n {
        return None;
    }
    for k in 1..n {
        let (p, q) = (out[k - 1].clone(), out[k].clone());
        out[k] = if jv::s(&q, "k") == "L" { o::line(e_of(&p), e_of(&q)) } else { rejoin(&q, e_of(&p), Some(e_of(&q))) };
    }
    Some(out)
}

/// `chainOpen(prims, tol)`: order and orient prims into one closed loop (prims may come in any direction), or None.
pub fn chain_open(prims: &[Value], tol: f64) -> Option<Vec<Value>> {
    if prims.len() == 1 {
        return if dist(s_of(&prims[0]), e_of(&prims[0])) < tol { Some(vec![prims[0].clone()]) } else { None };
    }
    let mut left: Vec<Value> = prims[1..].to_vec();
    let mut lp: Vec<Value> = vec![prims[0].clone()];
    let mut reversed = false;
    while !left.is_empty() {
        let end = e_of(lp.last()?);
        let mut k = left.iter().position(|p| dist(s_of(p), end) < tol);
        let mut rev = false;
        if k.is_none() {
            k = left.iter().position(|p| dist(e_of(p), end) < tol);
            rev = true;
        }
        let Some(k) = k else {
            if lp.len() == 1 && !reversed {
                // the first prim may lie the wrong way round: turn it once. (The JS turns it again and again when neither of
                // its ends meets another prim, and never returns; here that is None.)
                reversed = true;
                lp[0] = o::reverse_prim(&lp[0]);
                continue;
            }
            return None;
        };
        let p = left.remove(k);
        lp.push(if rev { o::reverse_prim(&p) } else { p });
    }
    if dist(e_of(lp.last()?), s_of(&lp[0])) > tol {
        return None;
    }
    let m = lp.len();
    for k in 0..m {
        let p = lp[k].clone();
        let q = lp[(k + 1) % m].clone();
        lp[(k + 1) % m] = if jv::s(&q, "k") == "L" { o::line(e_of(&p), e_of(&q)) } else { rejoin(&q, e_of(&p), Some(e_of(&q))) };
    }
    Some(lp)
}

/// `stockLoop(model, grow)`: the stock's outline in the work XY plane as a region (counter-clockwise). `stock` is the model's
/// stock: `{kind, c, r}` for a cylinder, `{min, max}` for a box.
pub fn stock_loop(stock: &Value, grow: f64) -> Vec<Value> {
    if jv::s(stock, "kind") == "cylinder" {
        return vec![o::circle(pt(stock.get("c")), jv::n(stock, "r") + grow, true, 0.0)];
    }
    let (mn, mx) = (jv::arr(stock.get("min")), jv::arr(stock.get("max")));
    let g = |a: &[Value], k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    let (x0, y0, x1, y1) = (g(mn, 0) - grow, g(mn, 1) - grow, g(mx, 0) + grow, g(mx, 1) + grow);
    vec![o::line([x0, y0], [x1, y0]), o::line([x1, y0], [x1, y1]), o::line([x1, y1], [x0, y1]), o::line([x0, y1], [x0, y0])]
}

/// The result of `smallestBlock`: the block as it lies (None when none holds the part) and how many entries were understood.
#[derive(Clone, Debug)]
pub struct Block {
    pub size: Option<[f64; 3]>,
    pub read: usize,
}

fn js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// One `"100 x 50 x 20"` entry (`x`, `X`, `×` or `*` between the numbers) → its three numbers.
fn read_entry(entry: &str) -> Option<[f64; 3]> {
    let cs: Vec<char> = entry.chars().collect();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < cs.len() && js_space(cs[*i]) {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Option<f64> {
        let st = *i;
        while *i < cs.len() && cs[*i].is_ascii_digit() {
            *i += 1;
        }
        if *i == st {
            return None;
        }
        if *i + 1 < cs.len() && cs[*i] == '.' && cs[*i + 1].is_ascii_digit() {
            *i += 1;
            while *i < cs.len() && cs[*i].is_ascii_digit() {
                *i += 1;
            }
        }
        cs[st..*i].iter().collect::<String>().parse().ok()
    };
    let mut v = [0.0; 3];
    skip(&mut i);
    for (k, slot) in v.iter_mut().enumerate() {
        *slot = number(&mut i)?;
        skip(&mut i);
        if k < 2 {
            if i < cs.len() && matches!(cs[i], 'x' | 'X' | '\u{d7}' | '*') {
                i += 1;
            } else {
                return None;
            }
            skip(&mut i);
        }
    }
    if i == cs.len() { Some(v) } else { None }
}

/// `smallestBlock(box, stock, text)`: the smallest of the person's own blocks that holds the part with the stock's margins
/// (side on X and Y, top and bottom on Z). A block may be laid either way round on the table.
pub fn smallest_block(box_min: [f64; 3], box_max: [f64; 3], side: f64, top: f64, bottom: f64, text: &str) -> Block {
    let need = [box_max[0] - box_min[0] + 2.0 * side, box_max[1] - box_min[1] + 2.0 * side, box_max[2] - box_min[2] + top + bottom];
    let mut size: Option<[f64; 3]> = None;
    let mut read = 0;
    for entry in text.split(['\n', ';', ',']).filter(|e| !e.is_empty()) {
        let Some([a, b, c]) = read_entry(entry) else { continue };
        if ![a, b, c].iter().all(|&v| (0.1..=5000.0).contains(&v)) {
            continue;
        }
        read += 1;
        for s in [[a, b, c], [b, a, c]] {
            let fits = (0..3).all(|k| s[k] >= need[k] - 1e-9);
            if fits && size.is_none_or(|z| s[0] * s[1] * s[2] < z[0] * z[1] * z[2]) {
                size = Some(s);
            }
        }
    }
    Block { size, read }
}
