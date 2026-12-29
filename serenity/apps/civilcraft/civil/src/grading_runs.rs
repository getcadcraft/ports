//! grading.js (0.17.0), the helpers `gradedSurface` and the volume code lean on: `starRegion` (the part of a surface a breakline
//! shapes, 0.10.1 #1970), `outsideRuns` (what is left of a breakline when a region replaces the surface there, 0.10.1 #1977),
//! `keepTerrainSupport` (an authored overlay replaces the elevations of the generated terrain edges it touches) and `nearLine`.

use crate::geo::{P2, P3};
use crate::grading::proper_cross;
use crate::js::{hypot, max, min};
use crate::tin::{Breakline, Surface, poly_area};
use std::collections::HashMap;

/// `nearLine(p, line, tol)`: the place is within `tol` of the (open) line.
pub fn near_line(p: &P3, line: &[P3], tol: f64) -> bool {
    for w in line.windows(2) {
        let [a, b] = w else { continue };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = dx * dx + dy * dy;
        let u = if l != 0.0 { max(0.0, min(1.0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l)) } else { 0.0 };
        if hypot(p.x - a.x - dx * u, p.y - a.y - dy * u) <= tol {
            return true;
        }
    }
    false
}

fn crosses_poly(line: &[P3], poly: &[P3]) -> bool {
    let n = poly.len();
    for w in line.windows(2) {
        let [p, q] = w else { continue };
        for j in 0..n {
            let (Some(a), Some(b)) = (poly.get(j), poly.get((j + 1) % n)) else { continue };
            if proper_cross((p.x, p.y), (q.x, q.y), (a.x, a.y), (b.x, b.y)) {
                return true;
            }
        }
    }
    false
}

/// `keepTerrainSupport(line, overlays, on)`: the pieces of a generated terrain edge that no overlay line touches (`on` = a ground
/// point on an overlay line); the line itself when every piece stays.
pub fn keep_terrain_support(line: &Breakline, overlays: &[Breakline], on: &dyn Fn(&P3) -> bool) -> Vec<Breakline> {
    let mut kept: Vec<[P3; 2]> = Vec::new();
    for w in line.pts.windows(2) {
        let [a, b] = w else { continue };
        let segment = [*a, *b];
        let touched = on(a)
            || on(b)
            || overlays.iter().any(|o| {
                o.pts.iter().enumerate().any(|(j, p)| {
                    near_line(p, &segment, 1e-3)
                        || (j > 0 && o.pts.get(j - 1).is_some_and(|q| proper_cross((a.x, a.y), (b.x, b.y), (q.x, q.y), (p.x, p.y))))
                })
            });
        if touched {
            continue;
        }
        kept.push(segment);
    }
    if kept.len() as isize == line.pts.len() as isize - 1 {
        return vec![line.clone()];
    }
    kept.into_iter().map(|s| Breakline { pts: s.to_vec(), ..line.clone() }).collect()
}

/// `outsideRuns(b, inside, region)`: a breakline's runs of two or more points outside the region whose pieces do not cross the region's
/// edge, each carried to within 0.05 of where the line crosses that edge (at the line's own elevation there). A line the region does not
/// touch comes back as it is.
pub fn outside_runs(b: &Breakline, inside: &dyn Fn(&P3) -> bool, region: &[P3]) -> Vec<Breakline> {
    if b.pts.iter().all(|p| !inside(p)) && !crosses_poly(&b.pts, region) {
        return vec![b.clone()];
    }
    const GAP: f64 = 0.05;
    let mut out: Vec<Breakline> = Vec::new();
    let mut run: Vec<P3> = Vec::new();
    let flush = |run: &mut Vec<P3>, out: &mut Vec<Breakline>| {
        if run.len() >= 2 {
            out.push(Breakline { pts: std::mem::take(run), ..b.clone() });
        }
        run.clear();
    };
    // where a→q crosses the region's edge, as fractions along it
    let cuts = |a: &P3, q: &P3| -> Vec<f64> {
        let mut us: Vec<f64> = Vec::new();
        let (dx, dy) = (q.x - a.x, q.y - a.y);
        for j in 0..region.len() {
            let (Some(c), Some(d)) = (region.get(j), region.get((j + 1) % region.len())) else { continue };
            let (ex, ey) = (d.x - c.x, d.y - c.y);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-15 {
                continue;
            }
            let u = ((c.x - a.x) * ey - (c.y - a.y) * ex) / den;
            let v = ((c.x - a.x) * dy - (c.y - a.y) * dx) / den;
            if u > 0.0 && u < 1.0 && v >= 0.0 && v <= 1.0 {
                us.push(u);
            }
        }
        us.sort_by(|m, n| m.partial_cmp(n).unwrap_or(std::cmp::Ordering::Equal));
        us
    };
    // the point of a→q a little short of fraction u (toward `to`: false = back toward a, true = on toward q), still outside the region
    let at = |a: &P3, q: &P3, u: f64, to: bool| -> Option<P3> {
        let l = hypot(q.x - a.x, q.y - a.y);
        let g = if l > 0.0 { GAP / l } else { 0.0 };
        let w = if to { u + g } else { u - g };
        if !(w > 1e-9 && w < 1.0 - 1e-9) {
            return None;
        }
        let p = P3 { x: a.x + (q.x - a.x) * w, y: a.y + (q.y - a.y) * w, z: a.z + (q.z - a.z) * w };
        if inside(&p) { None } else { Some(p) }
    };
    for (i, p) in b.pts.iter().enumerate() {
        let a = if i > 0 { b.pts.get(i - 1) } else { None };
        let us = a.map_or_else(Vec::new, |a| cuts(a, p));
        let a_in = a.is_none_or(|a| inside(a));
        let p_in = inside(p);
        if let (Some(a), false) = (a, us.is_empty()) {
            // the line stops just short of where it goes in, and starts again just past where it last comes out
            if !a_in && !run.is_empty() {
                if let Some(q) = us.first().and_then(|u| at(a, p, *u, false)) {
                    run.push(q);
                }
            }
            flush(&mut run, &mut out);
            if !p_in {
                if let Some(q) = us.last().and_then(|u| at(a, p, *u, true)) {
                    run.push(q);
                }
            }
        } else if p_in || a_in {
            flush(&mut run, &mut out);
        }
        if !p_in {
            run.push(*p);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// `starRegion(surface, lines)`: the part of a surface the lines shape: every triangle with a corner on one of them, as one outline (the
/// largest loop of their outer edges), or None.
pub fn star_region(surface: &Surface, lines: &[Breakline]) -> Option<Vec<P2>> {
    let n = surface.x.len();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in lines {
        for p in &l.pts {
            min_x = min(min_x, p.x);
            min_y = min(min_y, p.y);
            max_x = max(max_x, p.x);
            max_y = max(max_y, p.y);
        }
    }
    let mut on_line = vec![false; n];
    for (i, flag) in on_line.iter_mut().enumerate() {
        let p = P3 { x: surface.x.g(i) + surface.ox, y: surface.y.g(i) + surface.oy, z: 0.0 };
        if p.x < min_x - 1e-3 || p.x > max_x + 1e-3 || p.y < min_y - 1e-3 || p.y > max_y + 1e-3 {
            continue;
        }
        if lines.iter().any(|l| near_line(&p, &l.pts, 1e-4)) {
            *flag = true;
        }
    }
    // an edge of the chosen triangles seen once is on their outline (a JS Map: a removed key comes back at the end)
    let key = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
    let mut order: Vec<Option<(u32, u32)>> = Vec::new();
    let mut at_of: HashMap<(u32, u32), usize> = HashMap::new();
    let mut edge = |a: u32, b: u32| {
        let k = key(a, b);
        match at_of.remove(&k) {
            Some(i) => {
                if let Some(slot) = order.get_mut(i) {
                    *slot = None;
                }
            }
            None => {
                at_of.insert(k, order.len());
                order.push(Some((a, b)));
            }
        }
    };
    let tn = surface.tris.len();
    let mut k = 0;
    while k + 2 < tn {
        let (a, b, c) = (surface.tris.g(k), surface.tris.g(k + 1), surface.tris.g(k + 2));
        let hit = |v: u32| on_line.get(v as usize).copied().unwrap_or(false);
        if hit(a) || hit(b) || hit(c) {
            edge(a, b);
            edge(b, c);
            edge(c, a);
        }
        k += 3;
    }
    let edges: Vec<(u32, u32)> = order.into_iter().flatten().collect();
    if edges.len() < 3 {
        return None;
    }
    let mut next_of: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in &edges {
        next_of.entry(*a).or_default().push(*b);
        next_of.entry(*b).or_default().push(*a);
    }
    let mut used: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    let mut best: Option<Vec<P2>> = None;
    let mut best_a = 0.0;
    for (a0, b0) in &edges {
        if used.contains(&key(*a0, *b0)) {
            continue;
        }
        let mut lp: Vec<u32> = vec![*a0];
        let mut cur = *b0;
        used.insert(key(*a0, *b0));
        let mut guard = 0;
        while guard <= edges.len() && cur != *a0 {
            lp.push(cur);
            let nx = next_of.get(&cur).and_then(|v| v.iter().find(|w| !used.contains(&key(cur, **w))).copied());
            let Some(nx) = nx else { break };
            used.insert(key(cur, nx));
            cur = nx;
            guard += 1;
        }
        if cur != *a0 || lp.len() < 3 {
            continue;
        }
        let poly: Vec<P2> =
            lp.iter().map(|i| P2 { x: surface.x.g(*i as usize) + surface.ox, y: surface.y.g(*i as usize) + surface.oy }).collect();
        let area = poly_area(&poly).abs();
        if area > best_a {
            best_a = area;
            best = Some(poly);
        }
    }
    best
}
