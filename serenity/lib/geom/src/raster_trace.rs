//! raster/trace.js (0.17.0) — the auto trace for scanned drawings: black-and-white pixels in, lines and arcs out. Classic image
//! processing only: connected pieces → text-sized pieces set aside → thinning to centre lines (Zhang and Suen, 1984) →
//! centre-line graph → chains → lines and arcs fitted to a tolerance (a line first, then a circle by least squares (Kåsa),
//! else split at the worst point; neighbours re-fitted together) → collinear runs joined, nearly level / plumb lines squared,
//! corners closed, short bits dropped, hatching set aside. Also the outer outlines of the ink pieces ([`outlines`],
//! [`simplify_outward`], [`crack`]).
//!
//! The arithmetic is the JS's, in `f64`, in the same order. Coordinates are pixels, y down, a pixel's centre at (x + .5, y + .5).

#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use crate::raster_util::{Bitmap, MAX_TRACE_PIXELS, RasterError, label, refuse};

/// Clockwise from north.
const NB: [[i64; 2]; 8] = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]];

fn g8(v: &[u8], i: i64) -> u8 {
    if i < 0 { 0 } else { v.get(i as usize).copied().unwrap_or(0) }
}
fn gi(v: &[i32], i: i64) -> i32 {
    if i < 0 { 0 } else { v.get(i as usize).copied().unwrap_or(0) }
}
fn s8(v: &mut [u8], i: usize, x: u8) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}
fn si(v: &mut [i32], i: usize, x: i32) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}
fn pt(p: &[[f64; 2]], i: usize) -> [f64; 2] {
    p.get(i).copied().unwrap_or([f64::NAN, f64::NAN])
}
fn hyp(a: f64, b: f64) -> f64 {
    a.hypot(b)
}
fn or1(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 1.0 }
}

// ------------------------------------------------------------------------------------------------ thinning

/// `thin(sk, W, H)`: Zhang–Suen, but only the pixels that can change are looked at.
fn thin(sk: &mut [u8], w: usize, h: usize) {
    let n_all = w * h;
    let wi = w as i64;
    let mut ink = 0usize;
    for p in 0..n_all {
        ink += g8(sk, p as i64) as usize;
    }
    if ink == 0 {
        return;
    }
    let mut in_list = vec![0u8; n_all];
    let mut cand = vec![0i32; ink.max(16)];
    let mut next = vec![0i32; ink.max(16)];
    let mut dels = vec![0i32; ink.max(16)];
    let mut n = 0usize;
    for y in 0..h {
        for x in 0..w {
            let p = (y * w + x) as i64;
            if g8(sk, p) == 0 {
                continue;
            }
            let edge = x == 0
                || y == 0
                || x == w - 1
                || y == h - 1
                || g8(sk, p - 1) == 0
                || g8(sk, p + 1) == 0
                || g8(sk, p - wi) == 0
                || g8(sk, p + wi) == 0
                || g8(sk, p - wi - 1) == 0
                || g8(sk, p - wi + 1) == 0
                || g8(sk, p + wi - 1) == 0
                || g8(sk, p + wi + 1) == 0;
            if edge {
                si(&mut cand, n, p as i32);
                n += 1;
                s8(&mut in_list, p as usize, 1);
            }
        }
    }
    let (mut quiet, mut iter) = (0, 0);
    while n > 0 && quiet < 2 && {
        iter += 1;
        iter - 1 < 2000
    } {
        for step in 0..2 {
            let mut nd = 0usize;
            for i in 0..n {
                let p = gi(&cand, i as i64) as i64;
                let y = p / wi;
                let x = p - y * wi;
                let (up, dn, lf, rt) = (y > 0, y < h as i64 - 1, x > 0, x < wi - 1);
                let v = |c: bool, off: i64| -> i32 { if c { i32::from(g8(sk, p + off)) } else { 0 } };
                let p2 = v(up, -wi);
                let p3 = v(up && rt, -wi + 1);
                let p4 = v(rt, 1);
                let p5 = v(dn && rt, wi + 1);
                let p6 = v(dn, wi);
                let p7 = v(dn && lf, wi - 1);
                let p8 = v(lf, -1);
                let p9 = v(up && lf, -wi - 1);
                let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                if !(2..=6).contains(&b) {
                    continue;
                }
                let t = |a: i32, c: i32| i32::from(a == 0 && c != 0);
                let a = t(p2, p3) + t(p3, p4) + t(p4, p5) + t(p5, p6) + t(p6, p7) + t(p7, p8) + t(p8, p9) + t(p9, p2);
                if a != 1 {
                    continue;
                }
                let skip = if step == 0 { p2 * p4 * p6 != 0 || p4 * p6 * p8 != 0 } else { p2 * p4 * p8 != 0 || p2 * p6 * p8 != 0 };
                if skip {
                    continue;
                }
                si(&mut dels, nd, p as i32);
                nd += 1;
            }
            if nd > 0 {
                quiet = 0;
            } else {
                quiet += 1;
            }
            // the survivors, then the neighbours the deletions uncover
            let mut m = 0usize;
            for k in 0..nd {
                s8(sk, gi(&dels, k as i64) as usize, 0);
            }
            for i in 0..n {
                let p = gi(&cand, i as i64);
                if g8(sk, i64::from(p)) != 0 {
                    si(&mut next, m, p);
                    m += 1;
                } else {
                    s8(&mut in_list, p as usize, 0);
                }
            }
            for k in 0..nd {
                let p = gi(&dels, k as i64) as i64;
                let y = p / wi;
                let x = p - y * wi;
                for dy in -1i64..=1 {
                    let yy = y + dy;
                    if yy < 0 || yy >= h as i64 {
                        continue;
                    }
                    for dx in -1i64..=1 {
                        let xx = x + dx;
                        if xx < 0 || xx >= wi {
                            continue;
                        }
                        let q = yy * wi + xx;
                        if g8(sk, q) != 0 && g8(&in_list, q) == 0 {
                            s8(&mut in_list, q as usize, 1);
                            si(&mut next, m, q as i32);
                            m += 1;
                        }
                    }
                }
            }
            std::mem::swap(&mut cand, &mut next);
            n = m;
        }
    }
}

/// How many 8-connected groups the ring of 8 neighbours forms, for every ring mask (bit k = NB[k] set).
fn ring_table() -> [u8; 256] {
    let mut ring = [0u8; 256];
    for (m, slot) in ring.iter_mut().enumerate() {
        let (mut seen, mut groups) = (0usize, 0u8);
        for k in 0..8 {
            if (m >> k) & 1 == 0 || (seen >> k) & 1 == 1 {
                continue;
            }
            groups += 1;
            let mut q = vec![k];
            seen |= 1 << k;
            while let Some(c) = q.pop() {
                let nc = NB.get(c).copied().unwrap_or([0, 0]);
                for (j, nj) in NB.iter().enumerate() {
                    if (m >> j) & 1 == 1 && (seen >> j) & 1 == 0 && (nc[0] - nj[0]).abs() <= 1 && (nc[1] - nj[1]).abs() <= 1 {
                        seen |= 1 << j;
                        q.push(j);
                    }
                }
            }
        }
        *slot = groups;
    }
    ring
}

/// `tidy(sk, W, H)`: stair pixels: a pixel whose neighbours already touch each other adds nothing to the line (corner pixels,
/// 2-pixel stairs); line ends and the middle of a T or cross stay.
fn tidy(sk: &mut [u8], w: usize, h: usize) {
    let ring = ring_table();
    let wi = w as i64;
    for _pass in 0..3 {
        let mut n = 0;
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let p = (y * w + x) as i64;
                if g8(sk, p) == 0 {
                    continue;
                }
                let mut m = 0usize;
                for (k, nb) in NB.iter().enumerate() {
                    if g8(sk, p + nb[1] * wi + nb[0]) != 0 {
                        m |= 1 << k;
                    }
                }
                let c = m.count_ones();
                if !(2..=3).contains(&c) || ring.get(m).copied() != Some(1) {
                    continue;
                }
                // three neighbours with two opposite each other is a T: keep
                if c == 3
                    && ((m & 1 != 0 && m & 16 != 0)
                        || (m & 2 != 0 && m & 32 != 0)
                        || (m & 4 != 0 && m & 64 != 0)
                        || (m & 8 != 0 && m & 128 != 0))
                {
                    continue;
                }
                s8(sk, p as usize, 0);
                n += 1;
            }
        }
        if n == 0 {
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ chains

/// One chain of centre-line points between two node clusters.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub pts: Vec<[f64; 2]>,
    /// cluster ids (1-based; −1 for a closed loop with no node, −2 for a free end)
    pub a: i64,
    pub b: i64,
    pub len: usize,
    pub closed: bool,
}

struct Chains {
    chains: Vec<Chain>,
    skeleton: usize,
}

fn walk(sk: &[u8], cl: &[i32], vis: &mut [u8], w: usize, h: usize, start: i64, from_cluster: i32) -> (Vec<[f64; 2]>, i32) {
    let wi = w as i64;
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let (mut prev, mut cur) = (start, start);
    loop {
        let x = cur % wi;
        let y = (cur - x) / wi;
        pts.push([x as f64 + 0.5, y as f64 + 0.5]);
        s8(vis, cur as usize, 1);
        let mut nxt: i64 = -1;
        for nb in &NB {
            let (xx, yy) = (x + nb[0], y + nb[1]);
            if xx < 0 || yy < 0 || xx >= wi || yy >= h as i64 {
                continue;
            }
            let q = yy * wi + xx;
            if g8(sk, q) == 0 || q == prev {
                continue;
            }
            let c = gi(cl, q);
            if c != 0 {
                if c != from_cluster || pts.len() >= 3 {
                    nxt = q;
                    break;
                }
                continue; // reached a node (not the one we left, unless we came round)
            }
            if g8(vis, q) == 0 && nxt < 0 {
                nxt = q;
            }
        }
        if nxt < 0 {
            return (pts, -1);
        }
        let c = gi(cl, nxt);
        if c != 0 {
            return (pts, c);
        }
        prev = cur;
        cur = nxt;
    }
}

/// `chainsOf(sk, W, H)`.
fn chains_of(sk: &[u8], w: usize, h: usize) -> Chains {
    let n = w * h;
    let wi = w as i64;
    let mut nb = vec![0u8; n];
    let mut skeleton = 0usize;
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            if g8(sk, p as i64) == 0 {
                continue;
            }
            skeleton += 1;
            let mut c = 0u8;
            for d in &NB {
                let (xx, yy) = (x as i64 + d[0], y as i64 + d[1]);
                if xx >= 0 && yy >= 0 && xx < wi && yy < h as i64 && g8(sk, yy * wi + xx) != 0 {
                    c += 1;
                }
            }
            s8(&mut nb, p, c);
        }
    }
    // nodes: pixels that are not on a plain run (ends, junctions, isolated); clusters of touching nodes
    let mut cl = vec![0i32; n];
    let mut stack = vec![0i32; n.max(16)];
    let (mut cx, mut cy) = (Vec::<f64>::new(), Vec::<f64>::new());
    let mut ncl = 0i32;
    for s in 0..n {
        if g8(sk, s as i64) == 0 || g8(&nb, s as i64) == 2 || gi(&cl, s as i64) != 0 {
            continue;
        }
        ncl += 1;
        let (mut sp, mut sx, mut sy, mut cnt) = (0usize, 0.0f64, 0.0f64, 0.0f64);
        si(&mut stack, sp, s as i32);
        sp += 1;
        si(&mut cl, s, ncl);
        while sp > 0 {
            sp -= 1;
            let p = gi(&stack, sp as i64) as i64;
            let x = p % wi;
            let y = (p - x) / wi;
            sx += x as f64 + 0.5;
            sy += y as f64 + 0.5;
            cnt += 1.0;
            for d in &NB {
                let (xx, yy) = (x + d[0], y + d[1]);
                if xx < 0 || yy < 0 || xx >= wi || yy >= h as i64 {
                    continue;
                }
                let q = yy * wi + xx;
                if g8(sk, q) != 0 && g8(&nb, q) != 2 && gi(&cl, q) == 0 {
                    si(&mut cl, q as usize, ncl);
                    si(&mut stack, sp, q as i32);
                    sp += 1;
                }
            }
        }
        cx.push(sx / cnt);
        cy.push(sy / cnt);
    }
    let mut vis = vec![0u8; n];
    let mut chains: Vec<Chain> = Vec::new();
    let centre = |c: i32| -> [f64; 2] {
        [cx.get((c - 1) as usize).copied().unwrap_or(f64::NAN), cy.get((c - 1) as usize).copied().unwrap_or(f64::NAN)]
    };
    for s in 0..n {
        let cs = gi(&cl, s as i64);
        if cs == 0 {
            continue;
        }
        let x = s as i64 % wi;
        let y = (s as i64 - x) / wi;
        for d in &NB {
            let (xx, yy) = (x + d[0], y + d[1]);
            if xx < 0 || yy < 0 || xx >= wi || yy >= h as i64 {
                continue;
            }
            let q = yy * wi + xx;
            if g8(sk, q) == 0 || gi(&cl, q) != 0 || g8(&vis, q) != 0 {
                continue;
            }
            let (rpts, end) = walk(sk, &cl, &mut vis, w, h, q, cs);
            let (a, b) = (cs, end);
            if b == a && rpts.len() < 3 {
                continue;
            }
            let mut pts = vec![centre(a)];
            pts.extend(rpts.iter().copied());
            if b > 0 {
                pts.push(centre(b));
            }
            chains.push(Chain { pts, a: i64::from(a), b: if b > 0 { i64::from(b) } else { -2 }, len: rpts.len(), closed: false });
        }
    }
    // loops with no node at all (a circle)
    for s in 0..n {
        if g8(sk, s as i64) == 0 || g8(&vis, s as i64) != 0 || gi(&cl, s as i64) != 0 {
            continue;
        }
        let (mut rpts, _) = walk(sk, &cl, &mut vis, w, h, s as i64, 0);
        if rpts.len() >= 6 {
            let first = pt(&rpts, 0);
            rpts.push(first);
            let len = rpts.len();
            chains.push(Chain { pts: rpts, a: -1, b: -1, len, closed: true });
        }
    }
    Chains { chains, skeleton }
}

// ------------------------------------------------------------------------------------------------ fitting

/// A fitted piece of a chain's points `i..=j`.
#[derive(Debug, Clone, PartialEq)]
pub enum Fit {
    /// a line: the feet of the first and last points on the best line
    Line { dev: f64, x1: f64, y1: f64, x2: f64, y2: f64, ux: f64, uy: f64, mx: f64, my: f64 },
    /// an arc round (cx, cy), from angle a0 to a1 > a0
    Arc { dev: f64, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, sweep: f64 },
}
/// A fit and the points it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub fit: Fit,
    pub i: usize,
    pub j: usize,
}

/// `lineFit(P, i, j)`.
pub fn line_fit(p: &[[f64; 2]], i: usize, j: usize) -> Fit {
    let n = (j + 1 - i.min(j + 1)) as f64;
    let (mut mx, mut my) = (0.0, 0.0);
    for k in i..=j {
        mx += pt(p, k)[0];
        my += pt(p, k)[1];
    }
    mx /= n;
    my /= n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for k in i..=j {
        let dx = pt(p, k)[0] - mx;
        let dy = pt(p, k)[1] - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (ux, uy) = (th.cos(), th.sin());
    let mut dev = 0.0f64;
    for k in i..=j {
        let dx = pt(p, k)[0] - mx;
        let dy = pt(p, k)[1] - my;
        let d = (-dx * uy + dy * ux).abs();
        if d > dev {
            dev = d;
        }
    }
    // orient from the first point to the last
    let f = (pt(p, j)[0] - pt(p, i)[0]) * ux + (pt(p, j)[1] - pt(p, i)[1]) * uy;
    let s = if f < 0.0 { -1.0 } else { 1.0 };
    let (dxu, dyu) = (ux * s, uy * s);
    // the ends are the first and last points' feet on the line
    let tf = (pt(p, i)[0] - mx) * dxu + (pt(p, i)[1] - my) * dyu;
    let tl = (pt(p, j)[0] - mx) * dxu + (pt(p, j)[1] - my) * dyu;
    Fit::Line { dev, x1: mx + dxu * tf, y1: my + dyu * tf, x2: mx + dxu * tl, y2: my + dyu * tl, ux: dxu, uy: dyu, mx, my }
}

fn fit_dev(f: &Fit) -> f64 {
    match f {
        Fit::Line { dev, .. } | Fit::Arc { dev, .. } => *dev,
    }
}

/// `circleFit(P, i, j, tol, maxR)`: a circle by least squares (Kåsa), a few Gauss–Newton steps, then checked for being one arc.
pub fn circle_fit(p: &[[f64; 2]], i: usize, j: usize, tol: f64, max_r: f64) -> Option<Fit> {
    let n = (j + 1 - i.min(j + 1)) as f64;
    if n < 5.0 {
        return None;
    }
    let (mut mx, mut my) = (0.0, 0.0);
    for k in i..=j {
        mx += pt(p, k)[0];
        my += pt(p, k)[1];
    }
    mx /= n;
    my /= n;
    let (mut suu, mut suv, mut svv, mut suuu, mut svvv, mut suvv, mut svuu) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for k in i..=j {
        let u = pt(p, k)[0] - mx;
        let v = pt(p, k)[1] - my;
        suu += u * u;
        suv += u * v;
        svv += v * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-9 {
        return None;
    }
    let b1 = 0.5 * (suuu + suvv);
    let b2 = 0.5 * (svvv + svuu);
    let uc = (b1 * svv - b2 * suv) / det;
    let vc = (b2 * suu - b1 * suv) / det;
    let mut cx = mx + uc;
    let mut cy = my + vc;
    let mut r = (uc * uc + vc * vc + (suu + svv) / n).sqrt();
    if !(r > 2.0 * tol) || r > max_r || !r.is_finite() {
        return None;
    }
    // Kåsa's fit leans on short arcs: a few Gauss–Newton steps on the true distances (cx, cy, r)
    for _it in 0..6 {
        let (mut a11, mut a12, mut a13, mut a22, mut a23, mut a33, mut g1, mut g2, mut g3) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for k in i..=j {
            let dx = pt(p, k)[0] - cx;
            let dy = pt(p, k)[1] - cy;
            let d = or1_small(hyp(dx, dy));
            let (ux, uy) = (dx / d, dy / d);
            let e = d - r;
            a11 += ux * ux;
            a12 += ux * uy;
            a13 += ux;
            a22 += uy * uy;
            a23 += uy;
            a33 += 1.0;
            g1 += -ux * e;
            g2 += -uy * e;
            g3 += e;
        }
        let dd = a11 * (a22 * a33 - a23 * a23) - a12 * (a12 * a33 - a23 * a13) + a13 * (a12 * a23 - a22 * a13);
        if dd.abs() < 1e-12 {
            break;
        }
        let (b1, b2, b3) = (-g1, -g2, -g3);
        let dcx = (b1 * (a22 * a33 - a23 * a23) - a12 * (b2 * a33 - a23 * b3) + a13 * (b2 * a23 - a22 * b3)) / dd;
        let dcy = (a11 * (b2 * a33 - a23 * b3) - b1 * (a12 * a33 - a23 * a13) + a13 * (a12 * b3 - b2 * a13)) / dd;
        let dr = (a11 * (a22 * b3 - b2 * a23) - a12 * (a12 * b3 - b2 * a13) + b1 * (a12 * a23 - a22 * a13)) / dd;
        if !(dcx + dcy + dr).is_finite() {
            break;
        }
        cx += dcx;
        cy += dcy;
        r += dr;
    }
    if !(r > 2.0 * tol) || r > max_r || !r.is_finite() {
        return None;
    }
    let mut dev = 0.0f64;
    let mut prev = (pt(p, i)[1] - cy).atan2(pt(p, i)[0] - cx);
    let mut total = 0.0f64;
    let back = 2.0 * tol / r;
    let mut steps: Vec<f64> = Vec::new();
    for k in i..=j {
        let d = (hyp(pt(p, k)[0] - cx, pt(p, k)[1] - cy) - r).abs();
        if d > dev {
            dev = d;
        }
        if dev > tol {
            return None;
        }
        if k > i {
            let mut da = (pt(p, k)[1] - cy).atan2(pt(p, k)[0] - cx) - prev;
            while da > PI {
                da -= 2.0 * PI;
            }
            while da < -PI {
                da += 2.0 * PI;
            }
            steps.push(da);
            total += da;
            prev += da;
        }
    }
    let sgn = if total < 0.0 { -1.0 } else { 1.0 };
    let sweep = total.abs();
    for da in &steps {
        if da * sgn < -back {
            return None; // doubles back: not one arc
        }
    }
    if sweep < 0.12 || sweep > 2.0 * PI + 0.35 {
        return None;
    }
    if r * (1.0 - (sweep.min(PI) / 2.0).cos()) < 2.5 * tol {
        return None; // barely bent: that is a line with a ragged end, not an arc
    }
    let a0 = (pt(p, i)[1] - cy).atan2(pt(p, i)[0] - cx);
    let (b0, b1a) = if sgn > 0.0 { (a0, a0 + sweep) } else { (a0 - sweep, a0) };
    Some(Fit::Arc { dev, cx, cy, r, a0: b0, a1: b1a, sweep })
}
/// `Math.hypot(...) || 1e-9`.
fn or1_small(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 1e-9 }
}

/// `findCorners(P, w, minTurn, loop)`: indices where a chain turns sharply (more than `minTurn` radians over ±w steps), the
/// sharpest of each bunch.
pub fn find_corners(p: &[[f64; 2]], w: usize, min_turn: f64, is_loop: bool) -> Vec<usize> {
    let n = if is_loop { p.len().saturating_sub(1) } else { p.len() };
    let mut out = Vec::new();
    if n < 2 * w + 1 {
        return out;
    }
    let at = |k: i64| -> [f64; 2] {
        if is_loop {
            let ni = n as i64;
            pt(p, (((k % ni) + ni) % ni) as usize)
        } else {
            pt(p, k.max(0) as usize)
        }
    };
    let wi = w as i64;
    let mut turn = vec![0.0f64; n];
    let (lo, hi) = if is_loop { (0, n) } else { (w, n - w) };
    for k in lo..hi {
        let (pp, q, r) = (at(k as i64 - wi), at(k as i64), at(k as i64 + wi));
        let mut d = (r[1] - q[1]).atan2(r[0] - q[0]) - (q[1] - pp[1]).atan2(q[0] - pp[0]);
        while d > PI {
            d -= 2.0 * PI;
        }
        while d < -PI {
            d += 2.0 * PI;
        }
        if let Some(t) = turn.get_mut(k) {
            *t = d.abs();
        }
    }
    let tg = |j: usize| turn.get(j).copied().unwrap_or(f64::NAN);
    for k in lo..hi {
        if tg(k) < min_turn {
            continue;
        }
        let mut best = true;
        let mut m = -wi;
        while m <= wi && best {
            let ni = n as i64;
            let j = if is_loop { ((k as i64 + m) % ni + ni) % ni } else { k as i64 + m };
            if j >= 0 && j < ni && j != k as i64 {
                let ju = j as usize;
                if tg(ju) > tg(k) || (tg(ju) == tg(k) && ju < k) {
                    best = false;
                }
            }
            m += 1;
        }
        if best {
            out.push(k);
        }
    }
    out
}

/// `fitRange(P, i, j, tol, arcs, maxR, out)`: fit chain points P[i..j] (inclusive) as lines and arcs → pieces appended to `out`.
pub fn fit_range(p: &[[f64; 2]], i: usize, j: usize, tol: f64, arcs: bool, max_r: f64, out: &mut Vec<Piece>) {
    let mut stack: Vec<(usize, usize)> = vec![(i, j)];
    let mut pieces: Vec<Piece> = Vec::new();
    while let Some((a, b)) = stack.pop() {
        if b < a + 1 {
            continue;
        }
        if b - a == 1 {
            pieces.push(Piece { fit: line_fit(p, a, b), i: a, j: b });
            continue;
        }
        let lf = line_fit(p, a, b);
        if fit_dev(&lf) <= tol {
            pieces.push(Piece { fit: lf, i: a, j: b });
            continue;
        }
        if arcs && let Some(cf) = circle_fit(p, a, b, tol, max_r) {
            pieces.push(Piece { fit: cf, i: a, j: b });
            continue;
        }
        // split at the point farthest from the chord
        let cx = pt(p, b)[0] - pt(p, a)[0];
        let cy = pt(p, b)[1] - pt(p, a)[1];
        let cl = or1(hyp(cx, cy));
        let (mut m, mut md) = (a + 1, -1.0f64);
        for k in a + 1..b {
            let d = if cl > 1e-9 {
                ((pt(p, k)[0] - pt(p, a)[0]) * cy - (pt(p, k)[1] - pt(p, a)[1]) * cx).abs() / cl
            } else {
                hyp(pt(p, k)[0] - pt(p, a)[0], pt(p, k)[1] - pt(p, a)[1])
            };
            if d > md {
                md = d;
                m = k;
            }
        }
        stack.push((m, b));
        stack.push((a, m));
    }
    pieces.sort_by_key(|q| q.i);
    // neighbours that fit as one: join them (an arc cut in two by a noisy split, a line cut by a bump)
    let mut again = true;
    while again && pieces.len() > 1 {
        again = false;
        let mut k = 0;
        while k + 1 < pieces.len() {
            let (pi, qj) = (
                pieces.get(k).map(|x| (x.i, matches!(x.fit, Fit::Arc { .. }))),
                pieces.get(k + 1).map(|x| (x.j, matches!(x.fit, Fit::Arc { .. }))),
            );
            let (Some((pi, p_arc)), Some((qj, q_arc))) = (pi, qj) else { break };
            let lf = line_fit(p, pi, qj);
            if fit_dev(&lf) <= tol {
                pieces.splice(k..k + 2, [Piece { fit: lf, i: pi, j: qj }]);
                again = true;
                break;
            }
            if arcs
                && (p_arc || q_arc)
                && let Some(cf) = circle_fit(p, pi, qj, tol, max_r)
            {
                pieces.splice(k..k + 2, [Piece { fit: cf, i: pi, j: qj }]);
                again = true;
                break;
            }
            k += 1;
        }
    }
    out.extend(pieces);
}

// ------------------------------------------------------------------------------------------------ the whole trace

/// A traced line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}
/// A traced arc: from angle a0 to a1 > a0 (atan2(dy, dx) in the y-down space), start (sx, sy) to end (ex, ey).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
    pub sx: f64,
    pub sy: f64,
    pub ex: f64,
    pub ey: f64,
}
/// A region left as raster (text-sized piece or hatching): box and the number of pixels / lines in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub n: f64,
}
/// `left`: regions left as raster.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left {
    pub text: Vec<Region>,
    pub hatch: Vec<Region>,
}
/// `report`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub win: [f64; 4],
    pub tol_px: f64,
    pub ink: f64,
    pub skeleton: f64,
    pub chains: f64,
    pub spurs: f64,
    pub lines: f64,
    pub arcs: f64,
    pub text_pieces: f64,
    pub text_pixels: f64,
    pub hatch_groups: f64,
    pub hatch_lines: f64,
    pub merged: f64,
}
/// What `trace` returns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traced {
    pub lines: Vec<Line>,
    pub arcs: Vec<Arc>,
    pub left: Left,
    pub report: Report,
}

/// The options of `trace` (`None` = the JS default).
#[derive(Debug, Clone, Default)]
pub struct TraceOpts {
    /// `win` [x0, y0, x1, y1] (default all)
    pub win: Option<[f64; 4]>,
    /// px, default 1.5: how far a fitted line or arc may lie from the centre line (at least 0.5)
    pub tol: Option<f64>,
    pub min_len: Option<f64>,
    pub square_deg: Option<f64>,
    pub join_gap: Option<f64>,
    /// `arcs !== false`
    pub arcs: Option<bool>,
    pub text_max: Option<f64>,
    pub spur: Option<f64>,
    /// `hatch !== false`
    pub hatch: Option<bool>,
    pub hatch_len: Option<f64>,
    pub hatch_gap: Option<f64>,
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    hyp(a[0] - b[0], a[1] - b[1])
}

struct HatchItem {
    k: usize,
    off: f64,
    t0: f64,
    t1: f64,
}

/// `trace(bitmap, opts)`: lines and arcs from the ink of a bitmap (1 = ink). Refusals: `empty` (the window is under 3 pixels
/// either way), `trace_big` (over [`MAX_TRACE_PIXELS`]).
pub fn trace(bm: &Bitmap, opts: &TraceOpts) -> Result<Traced, RasterError> {
    let tol = f64::max(0.5, opts.tol.unwrap_or(1.5));
    let (wx0, wy0, wx1, wy1) = match opts.win {
        Some(w) => (
            f64::max(0.0, w[0].floor()),
            f64::max(0.0, w[1].floor()),
            f64::min(bm.w as f64, w[2].ceil()),
            f64::min(bm.h as f64, w[3].ceil()),
        ),
        None => (0.0, 0.0, bm.w as f64, bm.h as f64),
    };
    let (ww, hh) = (wx1 - wx0, wy1 - wy0);
    if ww < 3.0 || hh < 3.0 || ww.is_nan() || hh.is_nan() {
        return refuse("empty", "");
    }
    if ww * hh > MAX_TRACE_PIXELS {
        return refuse("trace_big", &format!("{}x{}", ww, hh));
    }
    let (w, h) = (ww as usize, hh as usize);
    let (ox, oy) = (wx0 as usize, wy0 as usize);
    let min_len = opts.min_len.unwrap_or(8.0);
    let square_deg = opts.square_deg.unwrap_or(2.0);
    let join_gap = opts.join_gap.unwrap_or(2.0 * tol + 3.0);
    let arcs = opts.arcs != Some(false);
    let text_max = opts.text_max.unwrap_or_else(|| js_round(0.03 * f64::max(ww, hh)).clamp(16.0, 160.0));
    let spur_len = opts.spur.unwrap_or_else(|| f64::max(4.0, js_round(2.5 * tol + 2.0)));
    let max_r = 4.0 * f64::max(ww, hh);
    let mut rep = Report { win: [wx0, wy0, wx1, wy1], tol_px: tol, ..Default::default() };
    let mut left = Left::default();

    // the window's ink, text-sized pieces set aside
    let mut sk = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let v = g8(&bm.data, ((y + oy) * bm.w + x + ox) as i64);
            s8(&mut sk, y * w + x, v);
            rep.ink += f64::from(v);
        }
    }
    let sub = Bitmap { w, h, data: sk.clone() };
    let lb = label(&sub);
    let mut text = vec![0u8; lb.count + 1];
    for c in 0..lb.count {
        let o = lb.piece(c);
        let bw = f64::from(o[3] - o[1] + 1);
        let bh = f64::from(o[4] - o[2] + 1);
        if bw <= text_max && bh <= text_max {
            s8(&mut text, c + 1, 1);
            rep.text_pieces += 1.0;
            rep.text_pixels += f64::from(o[0]);
            left.text.push(Region {
                x0: f64::from(o[1]) + wx0,
                y0: f64::from(o[2]) + wy0,
                x1: f64::from(o[3] + 1) + wx0,
                y1: f64::from(o[4] + 1) + wy0,
                n: f64::from(o[0]),
            });
        }
    }
    if rep.text_pieces > 0.0 {
        for p in 0..w * h {
            let l = gi(&lb.lab, p as i64);
            if l != 0 && g8(&text, i64::from(l)) != 0 {
                s8(&mut sk, p, 0);
            }
        }
    }

    thin(&mut sk, w, h);
    tidy(&mut sk, w, h);
    let Chains { chains, skeleton } = chains_of(&sk, w, h);
    rep.skeleton = skeleton as f64;

    // spurs: a short free end hanging on a junction
    let mut deg: HashMap<i64, i64> = HashMap::new();
    fn bump(deg: &mut HashMap<i64, i64>, c: i64, d: i64) {
        if c > 0 {
            *deg.entry(c).or_insert(0) += d;
        }
    }
    for c in &chains {
        bump(&mut deg, c.a, 1);
        bump(&mut deg, c.b, 1);
    }
    let mut alive: Vec<Chain> = Vec::new();
    for c in chains {
        let free_a = c.a > 0 && deg.get(&c.a) == Some(&1);
        let free_b = c.b > 0 && deg.get(&c.b) == Some(&1);
        let big = |n: i64| deg.get(&n).is_some_and(|d| *d >= 3);
        if (c.len as f64) < spur_len && ((free_a && c.b > 0 && big(c.b)) || (free_b && c.a > 0 && big(c.a))) {
            bump(&mut deg, c.a, -1);
            bump(&mut deg, c.b, -1);
            rep.spurs += 1.0;
            continue;
        }
        alive.push(c);
    }
    // through a node with exactly two chains: one chain
    let mut at_keys: Vec<i64> = Vec::new();
    let mut at: HashMap<i64, Vec<usize>> = HashMap::new();
    for (k, c) in alive.iter().enumerate() {
        for e in [c.a, c.b] {
            if e > 0 {
                if !at.contains_key(&e) {
                    at_keys.push(e);
                }
                at.entry(e).or_default().push(k);
            }
        }
    }
    let mut gone: HashSet<usize> = HashSet::new();
    for node in at_keys {
        let list = at.get(&node).cloned().unwrap_or_default();
        let ls: Vec<usize> = list.into_iter().filter(|k| !gone.contains(k)).collect();
        if ls.len() != 2 || deg.get(&node) != Some(&2) {
            continue;
        }
        let (Some(&i0), Some(&i1)) = (ls.first(), ls.get(1)) else { continue };
        if i0 == i1 {
            continue;
        }
        let (Some(ca), Some(cb)) = (alive.get(i0).cloned(), alive.get(i1).cloned()) else { continue };
        // orient: A ends at node, B starts at node
        let (pa, ea) = if ca.b == node { (ca.pts.clone(), ca.a) } else { (ca.pts.iter().rev().copied().collect(), ca.b) };
        let (pb, eb): (Vec<[f64; 2]>, i64) =
            if cb.a == node { (cb.pts.clone(), cb.b) } else { (cb.pts.iter().rev().copied().collect(), cb.a) };
        if let Some(a) = alive.get_mut(i0) {
            let mut pts = pa;
            pts.extend(pb.iter().skip(1).copied());
            a.pts = pts;
            a.a = ea;
            a.b = eb;
            a.len += cb.len;
            if ea == eb && ea > 0 {
                a.closed = true;
            }
        }
        gone.insert(i1);
        // chains that ended at B's far end now end at A's: keep the index lists honest
        if let Some(far) = at.get_mut(&eb) {
            for m in far.iter_mut() {
                if *m == i1 {
                    *m = i0;
                }
            }
        }
    }
    let alive: Vec<Chain> = alive.into_iter().enumerate().filter(|(k, _)| !gone.contains(k)).map(|(_, c)| c).collect();
    rep.chains = alive.len() as f64;

    // fit
    let mut pieces: Vec<Piece> = Vec::new();
    for c in &alive {
        let p = &c.pts;
        if p.len() < 2 {
            continue;
        }
        let is_loop = c.closed || (c.a > 0 && c.a == c.b) || (p.len() > 6 && dist(pt(p, 0), pt(p, p.len() - 1)) < 1.5);
        let mut out: Vec<Piece> = Vec::new();
        let cw = f64::max(5.0, js_round(3.0 * tol + 2.0)) as usize;
        let cor = find_corners(p, cw, 0.6, is_loop && p.len() > 8);
        if is_loop && p.len() > 8 {
            let full = if arcs && cor.is_empty() { circle_fit(p, 0, p.len() - 1, tol, max_r) } else { None };
            let full = full.filter(|f| matches!(f, Fit::Arc { sweep, .. } if *sweep > 2.0 * PI - 0.5));
            if let Some(Fit::Arc { dev, cx, cy, r, a0, sweep, .. }) = full {
                out.push(Piece { fit: Fit::Arc { dev, cx, cy, r, a0, a1: a0 + 2.0 * PI, sweep }, i: 0, j: p.len() - 1 });
            } else {
                // a closed run: start it at a corner (or at the point farthest from the first), and cut it at every corner
                let mut rr: Vec<[f64; 2]> = p.clone();
                let mut cut: Vec<usize> = Vec::new();
                if let Some(&c0) = cor.first() {
                    let core: Vec<[f64; 2]> = p.iter().take(p.len() - 1).copied().collect();
                    rr = core.iter().skip(c0).chain(core.iter().take(c0)).copied().collect();
                    rr.push(pt(&core, c0));
                    cut = cor.iter().map(|k| (k + core.len() - c0) % core.len()).collect();
                    cut.sort_unstable();
                    if !cut.is_empty() {
                        cut.remove(0);
                    }
                } else {
                    let (mut far, mut fd) = (1usize, -1.0f64);
                    for k in 1..p.len() - 1 {
                        let d = dist(pt(p, k), pt(p, 0));
                        if d > fd {
                            fd = d;
                            far = k;
                        }
                    }
                    cut.push(far);
                }
                let mut idx = vec![0usize];
                idx.extend(cut);
                idx.push(rr.len() - 1);
                for w2 in idx.windows(2) {
                    if let [a, b] = w2 {
                        fit_range(&rr, *a, *b, tol, arcs, max_r, &mut out);
                    }
                }
            }
        } else {
            let mut idx = vec![0usize];
            idx.extend(cor.iter().copied());
            idx.push(p.len() - 1);
            for w2 in idx.windows(2) {
                if let [a, b] = w2 {
                    fit_range(p, *a, *b, tol, arcs, max_r, &mut out);
                }
            }
        }
        pieces.extend(out);
    }
    let mut ls: Vec<Line> = pieces
        .iter()
        .filter_map(|q| match q.fit {
            Fit::Line { x1, y1, x2, y2, .. } => Some(Line { x1, y1, x2, y2 }),
            Fit::Arc { .. } => None,
        })
        .collect();
    struct A0 {
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
    }
    let mut arcs_v: Vec<A0> = pieces
        .iter()
        .filter_map(|q| match q.fit {
            Fit::Arc { cx, cy, r, a0, a1, .. } => Some(A0 { cx, cy, r, a0, a1 }),
            Fit::Line { .. } => None,
        })
        .collect();

    // hatching: short parallel lines packed closely in a bundle
    if opts.hatch != Some(false) && ls.len() >= 5 {
        let hatch_len = opts.hatch_len.unwrap_or_else(|| f64::max(60.0, 12.0 * text_max));
        let hatch_gap = opts.hatch_gap.unwrap_or_else(|| f64::max(8.0, 6.0 * tol + 4.0));
        struct Cand {
            k: usize,
            ang: f64,
        }
        let mut cand: Vec<Cand> = Vec::new();
        for (k, l) in ls.iter().enumerate() {
            let len = hyp(l.x2 - l.x1, l.y2 - l.y1);
            if len <= hatch_len && len >= min_len {
                cand.push(Cand { k, ang: (((l.y2 - l.y1).atan2(l.x2 - l.x1) % PI) + PI) % PI });
            }
        }
        let mut bin_keys: Vec<i64> = Vec::new();
        let mut bins: HashMap<i64, Vec<Cand>> = HashMap::new();
        for c in cand {
            let b = (js_round(c.ang / (3.0 * PI / 180.0)) as i64) % 60;
            if !bins.contains_key(&b) {
                bin_keys.push(b);
            }
            bins.entry(b).or_default().push(c);
        }
        let mut hatch_set: HashSet<usize> = HashSet::new();
        struct Group {
            x0: f64,
            y0: f64,
            x1: f64,
            y1: f64,
            ang: f64,
        }
        let mut groups: Vec<Group> = Vec::new();
        for key in &bin_keys {
            let Some(list) = bins.get(key) else { continue };
            if list.len() < 5 {
                continue;
            }
            let lang = list.iter().fold(0.0, |s2, c| s2 + c.ang) / list.len() as f64;
            let mut items: Vec<HatchItem> = list
                .iter()
                .map(|c| {
                    let l = ls.get(c.k).copied().unwrap_or(Line { x1: f64::NAN, y1: f64::NAN, x2: f64::NAN, y2: f64::NAN });
                    let a = c.ang;
                    let (nx, ny, ux, uy) = (-a.sin(), a.cos(), a.cos(), a.sin());
                    HatchItem {
                        k: c.k,
                        off: (l.x1 + l.x2) / 2.0 * nx + (l.y1 + l.y2) / 2.0 * ny,
                        t0: f64::min(l.x1 * ux + l.y1 * uy, l.x2 * ux + l.y2 * uy),
                        t1: f64::max(l.x1 * ux + l.y1 * uy, l.x2 * ux + l.y2 * uy),
                    }
                })
                .collect();
            sort_stable(&mut items, |p, q| p.off - q.off);
            let flush = |run: &[HatchItem], hatch_set: &mut HashSet<usize>, left: &mut Left, rep: &mut Report, groups: &mut Vec<Group>| {
                if run.len() >= 5 {
                    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                    for it in run {
                        hatch_set.insert(it.k);
                        let l = ls.get(it.k).copied().unwrap_or(Line { x1: f64::NAN, y1: f64::NAN, x2: f64::NAN, y2: f64::NAN });
                        x0 = crate::raster_trace::fmin(crate::raster_trace::fmin(x0, l.x1), l.x2);
                        y0 = fmin(fmin(y0, l.y1), l.y2);
                        x1 = fmax(fmax(x1, l.x1), l.x2);
                        y1 = fmax(fmax(y1, l.y1), l.y2);
                    }
                    left.hatch.push(Region { x0: x0 + wx0, y0: y0 + wy0, x1: x1 + wx0, y1: y1 + wy0, n: run.len() as f64 });
                    rep.hatch_groups += 1.0;
                    groups.push(Group { x0, y0, x1, y1, ang: lang });
                }
            };
            let mut it = items.into_iter();
            let Some(first) = it.next() else { continue };
            let mut run: Vec<HatchItem> = vec![first];
            for item in it {
                let Some(prev) = run.last() else { break };
                if item.off - prev.off <= hatch_gap
                    && item.off - prev.off > 1.0
                    && fmin(item.t1, prev.t1) - fmax(item.t0, prev.t0) > -hatch_gap
                {
                    run.push(item);
                } else {
                    flush(&run, &mut hatch_set, &mut left, &mut rep, &mut groups);
                    run = vec![item];
                }
            }
            flush(&run, &mut hatch_set, &mut left, &mut rep, &mut groups);
        }
        if !hatch_set.is_empty() {
            // the rest of the bundle: lines of the same direction inside a group's box, which the fitting broke into pieces too short to count
            for g in &groups {
                let e = hatch_gap * 2.0;
                for (k, l) in ls.iter().enumerate() {
                    if hatch_set.contains(&k) {
                        continue;
                    }
                    let a = (((l.y2 - l.y1).atan2(l.x2 - l.x1) % PI) + PI) % PI;
                    let mut da = (a - g.ang).abs();
                    if da > PI / 2.0 {
                        da = PI - da;
                    }
                    let (mx, my) = ((l.x1 + l.x2) / 2.0, (l.y1 + l.y2) / 2.0);
                    if da < 0.07
                        && mx >= g.x0 - e
                        && mx <= g.x1 + e
                        && my >= g.y0 - e
                        && my <= g.y1 + e
                        && hyp(l.x2 - l.x1, l.y2 - l.y1) <= hatch_len
                    {
                        hatch_set.insert(k);
                    }
                }
            }
            rep.hatch_lines = hatch_set.len() as f64;
            ls = ls.into_iter().enumerate().filter(|(k, _)| !hatch_set.contains(k)).map(|(_, l)| l).collect();
        }
    }

    // join collinear runs that a junction cut apart
    let before = ls.len();
    ls = join_collinear(ls, tol, join_gap);
    rep.merged = (before - ls.len()) as f64;
    // square: nearly level or plumb lines become level or plumb, and lines of one wall share a coordinate
    square_lines(&mut ls, tol, square_deg);
    // corners: an end that stops short of another line runs to it
    ls.retain(|l| hyp(l.x2 - l.x1, l.y2 - l.y1) >= min_len); // the nicks the thinning leaves at corners go first
    close_corners(&mut ls, join_gap);
    arcs_v.retain(|a| a.r * (a.a1 - a.a0).abs() >= min_len);

    let lines: Vec<Line> = ls.iter().map(|l| Line { x1: l.x1 + wx0, y1: l.y1 + wy0, x2: l.x2 + wx0, y2: l.y2 + wy0 }).collect();
    let arcs_out: Vec<Arc> = arcs_v
        .iter()
        .map(|a| Arc {
            cx: a.cx + wx0,
            cy: a.cy + wy0,
            r: a.r,
            a0: a.a0,
            a1: a.a1,
            sx: a.cx + wx0 + a.r * a.a0.cos(),
            sy: a.cy + wy0 + a.r * a.a0.sin(),
            ex: a.cx + wx0 + a.r * a.a1.cos(),
            ey: a.cy + wy0 + a.r * a.a1.sin(),
        })
        .collect();
    rep.lines = lines.len() as f64;
    rep.arcs = arcs_out.len() as f64;
    Ok(Traced { lines, arcs: arcs_out, left, report: rep })
}

/// `Math.round`.
fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let r = x.floor();
    if x - r >= 0.5 { r + 1.0 } else { r }
}
/// `Math.min` (NaN wins).
fn fmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}
/// `Math.max` (NaN wins).
fn fmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}
/// A stable sort by a JS-style comparator (difference of numbers).
fn sort_stable<T>(v: &mut [T], mut cmp: impl FnMut(&T, &T) -> f64) {
    v.sort_by(|a, b| cmp(a, b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
}

// ------------------------------------------------------------------------------------------------ clean-up of the vector result

fn ang_of(l: &Line) -> f64 {
    (l.y2 - l.y1).atan2(l.x2 - l.x1)
}

/// `joinCollinear(L, tol, gap)`: lines on one line whose ends meet are one line.
pub fn join_collinear(mut l: Vec<Line>, tol: f64, gap: f64) -> Vec<Line> {
    let (mut changed, mut guard) = (true, 0);
    while changed && {
        guard += 1;
        guard - 1 < 50
    } {
        changed = false;
        let cell = f64::max(32.0, gap * 4.0);
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let key = |x: f64, y: f64| ((x / cell).floor() as i64, (y / cell).floor() as i64);
        for (k, ln) in l.iter().enumerate() {
            for (x, y) in [(ln.x1, ln.y1), (ln.x2, ln.y2)] {
                grid.entry(key(x, y)).or_default().push(k);
            }
        }
        let mut dead: HashSet<usize> = HashSet::new();
        let mut a: i64 = 0;
        while (a as usize) < l.len() {
            let au = a as usize;
            if dead.contains(&au) {
                a += 1;
                continue;
            }
            let Some(la) = l.get(au).copied() else { break };
            let mut merged = false;
            for (ex, ey) in [(la.x1, la.y1), (la.x2, la.y2)] {
                let cx0 = ((ex - gap) / cell).floor() as i64;
                let cx1 = ((ex + gap) / cell).floor() as i64;
                let cy0 = ((ey - gap) / cell).floor() as i64;
                let cy1 = ((ey + gap) / cell).floor() as i64;
                let mut gx = cx0;
                'cells: while gx <= cx1 && !merged {
                    let mut gy = cy0;
                    while gy <= cy1 && !merged {
                        let cands = grid.get(&(gx, gy)).cloned().unwrap_or_default();
                        let la_cur = l.get(au).copied().unwrap_or(la);
                        for b in cands {
                            if b <= au || dead.contains(&b) {
                                continue;
                            }
                            let Some(lb) = l.get(b).copied() else { continue };
                            let la_now = la_cur;
                            let mut da = (ang_of(&la_now) - ang_of(&lb)).abs() % PI;
                            if da > PI / 2.0 {
                                da = PI - da;
                            }
                            if da > 0.026 {
                                continue; // 1.5°
                            }
                            let ends = [[la_now.x1, la_now.y1], [la_now.x2, la_now.y2]];
                            let ends2 = [[lb.x1, lb.y1], [lb.x2, lb.y2]];
                            let mut near = false;
                            for p in &ends {
                                for q in &ends2 {
                                    if hyp(p[0] - q[0], p[1] - q[1]) <= gap {
                                        near = true;
                                    }
                                }
                            }
                            if !near {
                                continue;
                            }
                            // same line? every end of b within tol of a's line
                            let (ux, uy) = (ang_of(&la_now).cos(), ang_of(&la_now).sin());
                            let off = |p: &[f64; 2]| ((p[0] - la_now.x1) * -uy + (p[1] - la_now.y1) * ux).abs();
                            if off(&ends2[0]) > tol * 1.5 || off(&ends2[1]) > tol * 1.5 {
                                continue;
                            }
                            let pts = [ends[0], ends[1], ends2[0], ends2[1]];
                            let t: Vec<f64> = pts.iter().map(|p| (p[0] - la_now.x1) * ux + (p[1] - la_now.y1) * uy).collect();
                            let (mut lo, mut hi) = (0usize, 0usize);
                            let tg = |i: usize| t.get(i).copied().unwrap_or(f64::NAN);
                            for (i, v) in t.iter().enumerate() {
                                if *v < tg(lo) {
                                    lo = i;
                                }
                                if *v > tg(hi) {
                                    hi = i;
                                }
                            }
                            let (plo, phi) = (pts.get(lo).copied().unwrap_or([f64::NAN; 2]), pts.get(hi).copied().unwrap_or([f64::NAN; 2]));
                            if let Some(slot) = l.get_mut(au) {
                                *slot = Line { x1: plo[0], y1: plo[1], x2: phi[0], y2: phi[1] };
                            }
                            dead.insert(b);
                            merged = true;
                            changed = true;
                            break;
                        }
                        gy += 1;
                    }
                    if merged {
                        break 'cells;
                    }
                    gx += 1;
                }
                if merged {
                    break;
                }
            }
            if merged {
                a -= 1; // look again: it may now reach another
            }
            a += 1;
        }
        if !dead.is_empty() {
            l = l.into_iter().enumerate().filter(|(k, _)| !dead.contains(k)).map(|(_, x)| x).collect();
        }
    }
    l
}

/// `squareLines(L, tol, deg)`: nearly level or plumb lines become level or plumb, and lines of one wall share a coordinate.
pub fn square_lines(l: &mut [Line], tol: f64, deg: f64) {
    let lim = deg * PI / 180.0;
    let (mut hs, mut vs): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for (i, ln) in l.iter_mut().enumerate() {
        let (dx, dy) = (ln.x2 - ln.x1, ln.y2 - ln.y1);
        let len = hyp(dx, dy);
        if len < 1e-9 {
            continue;
        }
        let a = dy.atan2(dx);
        let ah = f64::min(a.abs(), PI - a.abs());
        let av = (a.abs() - PI / 2.0).abs();
        if ah <= lim {
            let y = (ln.y1 + ln.y2) / 2.0;
            ln.y1 = y;
            ln.y2 = y;
            if ln.x1 > ln.x2 {
                std::mem::swap(&mut ln.x1, &mut ln.x2);
            }
            hs.push(i);
        } else if av <= lim {
            let x = (ln.x1 + ln.x2) / 2.0;
            ln.x1 = x;
            ln.x2 = x;
            if ln.y1 > ln.y2 {
                std::mem::swap(&mut ln.y1, &mut ln.y2);
            }
            vs.push(i);
        }
    }
    // one coordinate for lines that lie within tolerance of each other (a long line cut into pieces stays one line)
    fn align(l: &mut [Line], list: &mut [usize], tol: f64, horizontal: bool) {
        let get = |l: &[Line], i: usize| l.get(i).map_or(f64::NAN, |x| if horizontal { x.y1 } else { x.x1 });
        sort_stable(list, |p, q| get(l, *p) - get(l, *q));
        let mut i = 0;
        while i < list.len() {
            let (mut j, mut sum, mut w) = (i, 0.0, 0.0);
            while j < list.len() {
                let lj = list.get(j).copied().unwrap_or(usize::MAX);
                let li = list.get(i).copied().unwrap_or(usize::MAX);
                let gj = get(l, lj);
                if gj - get(l, li) > tol * 0.75 {
                    break;
                }
                let x = l.get(lj).copied().unwrap_or(Line { x1: 0.0, y1: 0.0, x2: 0.0, y2: 0.0 });
                let len = (x.x2 - x.x1).abs() + (x.y2 - x.y1).abs();
                sum += gj * len;
                w += len;
                j += 1;
            }
            let m = sum / or1(w);
            for &lk in list.iter().take(j).skip(i) {
                if let Some(x) = l.get_mut(lk) {
                    if horizontal {
                        x.y1 = m;
                        x.y2 = m;
                    } else {
                        x.x1 = m;
                        x.x2 = m;
                    }
                }
            }
            i = j;
        }
    }
    align(l, &mut hs, tol, true);
    align(l, &mut vs, tol, false);
}

/// `closeCorners(L, gap)`: an end that stops short of another line runs to it.
pub fn close_corners(l: &mut [Line], gap: f64) {
    if l.is_empty() {
        return;
    }
    let cell = f64::max(32.0, gap * 6.0);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, ln) in l.iter().enumerate() {
        let x0 = ((f64::min(ln.x1, ln.x2) - gap) / cell).floor() as i64;
        let x1 = ((f64::max(ln.x1, ln.x2) + gap) / cell).floor() as i64;
        let y0 = ((f64::min(ln.y1, ln.y2) - gap) / cell).floor() as i64;
        let y1 = ((f64::max(ln.y1, ln.y2) + gap) / cell).floor() as i64;
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid.entry((x, y)).or_default().push(k);
            }
        }
    }
    for a in 0..l.len() {
        let Some(la) = l.get(a).copied() else { break };
        for end in [1, 2] {
            let (ex, ey, fx, fy) = if end == 1 { (la.x1, la.y1, la.x2, la.y2) } else { (la.x2, la.y2, la.x1, la.y1) };
            let dl = hyp(ex - fx, ey - fy);
            if dl < 1e-9 {
                continue;
            }
            let (ux, uy) = ((ex - fx) / dl, (ey - fy) / dl);
            let mut best: Option<(f64, f64, f64)> = None;
            let cands = grid.get(&((ex / cell).floor() as i64, (ey / cell).floor() as i64)).cloned().unwrap_or_default();
            for b in cands {
                if b == a {
                    continue;
                }
                let Some(lb) = l.get(b).copied() else { continue };
                let (vx, vy) = (lb.x2 - lb.x1, lb.y2 - lb.y1);
                let vl = hyp(vx, vy);
                if vl < 1e-9 {
                    continue;
                }
                let den = ux * vy - uy * vx;
                if den.abs() < 0.05 * vl {
                    continue; // parallel (within ~3°): no corner
                }
                // the point on a's line (e + s·u) that lies on b's line
                let s = ((lb.x1 - ex) * vy - (lb.y1 - ey) * vx) / den;
                let t = ((lb.x1 - ex) * uy - (lb.y1 - ey) * ux) / den;
                if s.abs() > gap {
                    continue; // the end must be near the crossing
                }
                if t < -gap / vl || t > 1.0 + gap / vl {
                    continue; // and the crossing near b's length
                }
                if best.is_none_or(|bst| s.abs() < bst.0) {
                    best = Some((s.abs(), ex + s * ux, ey + s * uy));
                }
            }
            if let (Some((_, x, y)), Some(ln)) = (best, l.get_mut(a)) {
                if end == 1 {
                    ln.x1 = x;
                    ln.y1 = y;
                } else {
                    ln.x2 = x;
                    ln.y2 = y;
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ outlines (0.16 MW.1532)

/// `crack(lab, w, h, id, sx, sy)`: the outer boundary of one labelled piece along the pixel edges (pixel corners, y down),
/// clockwise on screen: pixels that touch only at a corner stay in one outline.
pub fn crack(lab: &[i32], w: usize, h: usize, id: i32, sx: i64, sy: i64) -> Vec<[i64; 2]> {
    let at = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && gi(lab, y * w as i64 + x) == id;
    const DX: [i64; 4] = [1, 0, -1, 0]; // east, south, west, north
    const DY: [i64; 4] = [0, 1, 0, -1];
    // for a heading: the pixel ahead on the right and ahead on the left of the corner reached
    const RIGHT: [[i64; 2]; 4] = [[0, 0], [-1, 0], [-1, -1], [0, -1]];
    const LEFT: [[i64; 2]; 4] = [[0, -1], [0, 0], [-1, 0], [-1, -1]];
    let mut out = vec![[sx, sy]];
    let (mut x, mut y, mut d) = (sx, sy, 0usize);
    let mut guard = 4 * (w as i64) * (h as i64) + 4;
    while guard > 0 {
        let (dx, dy) = (DX.get(d).copied().unwrap_or(0), DY.get(d).copied().unwrap_or(0));
        let (lf, rt) = (LEFT.get(d).copied().unwrap_or([0, 0]), RIGHT.get(d).copied().unwrap_or([0, 0]));
        x += dx;
        y += dy;
        let l = at(x + lf[0], y + lf[1]);
        let r = at(x + rt[0], y + rt[1]);
        let nd = if l {
            (d + 3) % 4
        } else if r {
            d
        } else {
            (d + 1) % 4
        };
        if x == sx && y == sy && nd == 0 {
            return out;
        }
        if nd != d {
            out.push([x, y]);
        }
        d = nd;
        guard -= 1;
    }
    out
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let n = dx * dx + dy * dy;
    let t = if n != 0.0 { fmax(0.0, fmin(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / n)) } else { 0.0 };
    hyp(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)
}

/// `keepClosed(P, tol)`: indices of the points kept by Douglas–Peucker on a closed outline.
pub fn keep_closed(p: &[[f64; 2]], tol: f64) -> Vec<usize> {
    let n = p.len();
    let (mut far, mut best) = (0usize, -1.0f64);
    for i in 1..n {
        let d = dist(pt(p, i), pt(p, 0));
        if d > best {
            best = d;
            far = i;
        }
    }
    let mut keep: Vec<usize> = vec![0, far];
    let mut stack: Vec<(usize, usize)> = vec![(0, far), (far, n)];
    while let Some((a, b)) = stack.pop() {
        let (mut m, mut md): (Option<usize>, f64) = (None, tol);
        for i in a + 1..b {
            let d = seg_dist(pt(p, i), pt(p, a), pt(p, b % n));
            if d > md {
                md = d;
                m = Some(i);
            }
        }
        if let Some(m) = m {
            if !keep.contains(&m) {
                keep.push(m);
            }
            stack.push((a, m));
            stack.push((m, b));
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// `simplifyOutward(P, tol)`: a closed outline (clockwise on screen, as [`crack`] makes it) with fewer points that still holds
/// every point of the original: thinned (Douglas–Peucker, `tol` px), then each side moved outward until no original point of its
/// stretch is outside it. It can grow by about `tol`; it never cuts inward.
pub fn simplify_outward(p: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if p.len() < 4 || !(tol > 0.0) {
        return p.to_vec();
    }
    let idx = keep_closed(p, tol);
    let n = p.len();
    if idx.len() < 3 {
        return p.to_vec();
    }
    struct Ln {
        p: [f64; 2],
        q: [f64; 2],
        dx: f64,
        dy: f64,
        v: [f64; 2],
    }
    let mut lines: Vec<Ln> = Vec::new();
    for (k, &a) in idx.iter().enumerate() {
        let b = if k + 1 < idx.len() { idx.get(k + 1).copied().unwrap_or(0) } else { idx.first().copied().unwrap_or(0) + n };
        let (pp, q) = (pt(p, a), pt(p, b % n));
        let (dx, dy) = (q[0] - pp[0], q[1] - pp[1]);
        let len = or1(hyp(dx, dy));
        let (nx, ny) = (dy / len, -dx / len); // outward
        let mut push = 0.0f64;
        for i in a..=b {
            let s = pt(p, i % n);
            let d = (s[0] - pp[0]) * nx + (s[1] - pp[1]) * ny;
            if d > push {
                push = d;
            }
        }
        lines.push(Ln { p: [pp[0] + nx * push, pp[1] + ny * push], q: [q[0] + nx * push, q[1] + ny * push], dx, dy, v: pp });
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    let ln = lines.len();
    for k in 0..ln {
        let (Some(a), Some(b)) = (lines.get((k + ln - 1) % ln), lines.get(k)) else { continue };
        let den = a.dx * b.dy - a.dy * b.dx;
        let mut m: Option<[f64; 2]> = None;
        if den.abs() > 1e-9 {
            let t = ((b.p[0] - a.p[0]) * b.dy - (b.p[1] - a.p[1]) * b.dx) / den;
            m = Some([a.p[0] + a.dx * t, a.p[1] + a.dy * t]);
        }
        match m {
            Some(m) if hyp(m[0] - b.v[0], m[1] - b.v[1]) <= 3.0 * tol + 2.0 => out.push(m),
            _ => {
                out.push(a.q);
                out.push(b.p);
            }
        }
    }
    out
}

fn in_poly(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (pi, pj) = (pt(poly, i), pt(poly, j));
        if (pi[1] > p[1]) != (pj[1] > p[1]) && p[0] < (pj[0] - pi[0]) * (p[1] - pi[1]) / (pj[1] - pi[1]) + pi[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// One outline of `outlines`.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// pixels, y down, closed, clockwise on screen
    pub points: Vec<[f64; 2]>,
    /// ink pixels
    pub area: f64,
    pub bbox: [f64; 4],
    /// the piece touches the picture's border
    pub edge: bool,
}

/// `outlines(bm, {minArea, tol, max})`: the outer outline of every piece of ink of at least `min_area` pixels, holes filled (a
/// piece lying inside another's outline is dropped), largest area first. JS defaults: minArea 50, tol 0, max 200.
pub fn outlines(bm: &Bitmap, min_area: f64, tol: f64, max: usize) -> Vec<Outline> {
    let (w, h) = (bm.w, bm.h);
    let lb = label(bm);
    struct Q {
        id: i32,
        area: i32,
        bx: [i64; 4],
        edge: bool,
    }
    let mut list: Vec<Q> = Vec::new();
    for c in 0..lb.count {
        let o = lb.piece(c);
        if f64::from(o[0]) >= min_area {
            list.push(Q {
                id: c as i32 + 1,
                area: o[0],
                bx: [i64::from(o[1]), i64::from(o[2]), i64::from(o[3]) + 1, i64::from(o[4]) + 1],
                edge: o[1] <= 0 || o[2] <= 0 || i64::from(o[3]) >= w as i64 - 1 || i64::from(o[4]) >= h as i64 - 1,
            });
        }
    }
    sort_stable(&mut list, |a, b| ((b.bx[2] - b.bx[0]) * (b.bx[3] - b.bx[1]) - (a.bx[2] - a.bx[0]) * (a.bx[3] - a.bx[1])) as f64);
    struct Out {
        raw: Vec<[f64; 2]>,
        o: Outline,
    }
    let mut out: Vec<Out> = Vec::new();
    for q in &list {
        if out.len() >= max {
            break;
        }
        let mut sx = q.bx[0];
        while gi(&lb.lab, q.bx[1] * w as i64 + sx) != q.id && sx < w as i64 {
            sx += 1;
        }
        let raw: Vec<[f64; 2]> = crack(&lb.lab, w, h, q.id, sx, q.bx[1]).iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let probe = [sx as f64 + 0.5, q.bx[1] as f64 + 0.5];
        if out.iter().any(|o| {
            let ob = o.o.bbox;
            q.bx[0] as f64 >= ob[0]
                && q.bx[2] as f64 <= ob[2]
                && q.bx[1] as f64 >= ob[1]
                && q.bx[3] as f64 <= ob[3]
                && in_poly(probe, &o.raw)
        }) {
            continue;
        }
        let points = simplify_outward(&raw, tol);
        out.push(Out {
            raw,
            o: Outline {
                points,
                area: f64::from(q.area),
                bbox: [q.bx[0] as f64, q.bx[1] as f64, q.bx[2] as f64, q.bx[3] as f64],
                edge: q.edge,
            },
        });
    }
    let mut res: Vec<Outline> = out.into_iter().map(|x| x.o).collect();
    sort_stable(&mut res, |a, b| b.area - a.area);
    res
}
