//! site3d-design.js (0.17.0, FX.1021): the 3D view's "Proposed surface" and "Existing ground clipped". Both are cut out of the two
//! surfaces the view already has, by one rule: a triangle's middle point is compared with the other surface at the same plan place.
//! Where the proposed surface (the graded surface) is higher or lower than the existing ground by more than `tol`, or there is no
//! existing ground, the design lies there. With `rings` (the design objects' outlines, s-3212) the ground is cut along them instead,
//! so the edge of a hole is the outline itself.

use crate::js::JsHypot;
use std::collections::{HashMap, HashSet};

use crate::geo::P2;
use crate::js::{G, round, sort_by};
use crate::site3d_clip::in_ring;
use crate::tin::Surface;

/// `DESIGN_MAX_TRIANGLES`.
pub const DESIGN_MAX_TRIANGLES: usize = 300_000;
/// `DESIGN_TOL`: project units; a difference smaller than this is the same ground.
pub const DESIGN_TOL: f64 = 0.005;

/// `designSplit`'s result.
#[derive(Debug, Default)]
pub struct DesignSplit {
    pub ok: bool,
    /// `'nosurface'` | `'large'` when not ok
    pub why: Option<&'static str>,
    pub proposed: Option<Surface>,
    pub clipped: Option<Surface>,
    pub n_proposed: usize,
    pub n_clipped: usize,
    pub n_kept: usize,
}

fn pick(s: &Surface, keep: &[bool]) -> Option<Surface> {
    let mut out: Vec<u32> = Vec::new();
    let mut t = 0;
    while t + 2 < s.tris.len() {
        if keep.get(t / 3).copied().unwrap_or(false) {
            out.extend_from_slice(&[s.tris.g(t), s.tris.g(t + 1), s.tris.g(t + 2)]);
        }
        t += 3;
    }
    if out.is_empty() {
        return None;
    }
    Some(Surface::new(s.x.to_vec(), s.y.to_vec(), s.z.to_vec(), out, s.ox, s.oy))
}

/// For each triangle of `a`: does the surface `b` differ from it at its middle? (true also where b has no ground there when `missing`)
fn differs(a: &Surface, b: &Surface, tol: f64, missing: bool) -> Vec<bool> {
    let n = a.tris.len() / 3;
    (0..n)
        .map(|t| {
            let (i, j, k) = (a.tris.g(3 * t) as usize, a.tris.g(3 * t + 1) as usize, a.tris.g(3 * t + 2) as usize);
            let cx = (a.x.g(i) + a.x.g(j) + a.x.g(k)) / 3.0;
            let cy = (a.y.g(i) + a.y.g(j) + a.y.g(k)) / 3.0;
            let cz = (a.z.g(i) + a.z.g(j) + a.z.g(k)) / 3.0;
            match b.elevation_at(cx + a.ox, cy + a.oy, 1e-6).filter(|z| z.is_finite()) {
                Some(z) => (z - cz).abs() > tol,
                None => missing,
            }
        })
        .collect()
}

/// A triangle divided by a cut can leave its neighbour whole: give the neighbour the new corners on its sides, or the side reads as a loose edge.
fn stitch(x: &mut Vec<f64>, y: &mut Vec<f64>, z: &mut Vec<f64>, tris: &[u32], added: &[usize], cell: f64) -> Vec<u32> {
    if added.is_empty() {
        return tris.to_vec();
    }
    let mut half: HashSet<(u32, u32)> = HashSet::new();
    let mut t = 0;
    while t + 2 < tris.len() {
        for k in 0..3 {
            half.insert((tris.g(t + k), tris.g(t + (k + 1) % 3)));
        }
        t += 3;
    }
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let at = |v: f64| (v / cell).floor() as i64;
    for &i in added {
        grid.entry((at(x.g(i)), at(y.g(i)))).or_default().push(i);
    }
    let on = |a: usize, b: usize, x: &[f64], y: &[f64]| -> Vec<usize> {
        let (dx, dy) = (x.g(b) - x.g(a), y.g(b) - y.g(a));
        let len = dx.hypot2(dy);
        if !(len > 2e-4) {
            return Vec::new();
        }
        let mut found: Vec<(f64, usize)> = Vec::new();
        for cx in at(x.g(a).min(x.g(b)) - 1e-4)..=at(x.g(a).max(x.g(b)) + 1e-4) {
            for cy in at(y.g(a).min(y.g(b)) - 1e-4)..=at(y.g(a).max(y.g(b)) + 1e-4) {
                for &i in grid.get(&(cx, cy)).map(Vec::as_slice).unwrap_or(&[]) {
                    let d = ((x.g(i) - x.g(a)) * dx + (y.g(i) - y.g(a)) * dy) / len;
                    if d > 1e-4 && d < len - 1e-4 && ((x.g(i) - x.g(a)) * dy - (y.g(i) - y.g(a)) * dx).abs() / len < 1e-4 {
                        found.push((d, i));
                    }
                }
            }
        }
        sort_by(&mut found, |p, q| p.0 - q.0);
        found.into_iter().map(|f| f.1).collect()
    };
    let mut out: Vec<u32> = Vec::new();
    let mut t = 0;
    while t + 2 < tris.len() {
        let tri = [tris.g(t), tris.g(t + 1), tris.g(t + 2)];
        let mut ring: Vec<u32> = Vec::new();
        let mut extra = false;
        for k in 0..3 {
            let (a, b) = (tri.g(k), tri.g((k + 1) % 3));
            let mid = if half.contains(&(b, a)) { Vec::new() } else { on(a as usize, b as usize, x, y) };
            ring.push(a);
            if !mid.is_empty() {
                extra = true;
            }
            ring.extend(mid.iter().map(|m| *m as u32));
        }
        if !extra {
            out.extend_from_slice(&tri);
        } else {
            let (t0, t1, t2) = (tri.g(0) as usize, tri.g(1) as usize, tri.g(2) as usize);
            let c = x.len() as u32;
            x.push((x.g(t0) + x.g(t1) + x.g(t2)) / 3.0);
            y.push((y.g(t0) + y.g(t1) + y.g(t2)) / 3.0);
            z.push((z.g(t0) + z.g(t1) + z.g(t2)) / 3.0);
            for (k, a) in ring.iter().enumerate() {
                out.extend_from_slice(&[c, *a, ring.g((k + 1) % ring.len())]);
            }
        }
        t += 3;
    }
    out
}

#[derive(Clone, Copy)]
struct DV {
    i: Option<u32>,
    p: [f64; 3],
}
fn split_dv(poly: &[DV], side: &dyn Fn(&[f64; 3]) -> f64) -> Vec<Vec<DV>> {
    let d: Vec<f64> = poly.iter().map(|v| side(&v.p)).collect();
    if !d.iter().any(|v| *v > 1e-7) || !d.iter().any(|v| *v < -1e-7) {
        return vec![poly.to_vec()];
    }
    let (mut a, mut b): (Vec<DV>, Vec<DV>) = (Vec::new(), Vec::new());
    for (i, vi) in poly.iter().enumerate() {
        let j = (i + 1) % poly.len();
        let (di, dj) = (d.g(i), d.g(j));
        if di >= 0.0 {
            a.push(*vi);
        }
        if di <= 0.0 {
            b.push(*vi);
        }
        if ((di > 0.0 && dj < 0.0) || (di < 0.0 && dj > 0.0))
            && let Some(vj) = poly.get(j)
        {
            let t = di / (di - dj);
            let mut p = [0.0; 3];
            for (k, o) in p.iter_mut().enumerate() {
                *o = vi.p[k] + (vj.p[k] - vi.p[k]) * t;
            }
            let q = DV { i: None, p };
            a.push(q);
            b.push(q);
        }
    }
    [a, b].into_iter().filter(|p| p.len() >= 3).collect()
}

struct RingEdge {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    len: f64,
}

/// The ground with the design's outlines cut out of it → (surface, number of triangles cut). With `whole` (one flag per triangle) it is
/// the other half: the parts INSIDE the outlines are kept, and the flagged triangles whole.
fn cut_outside(eg: &Surface, rings: &[Vec<P2>], whole: Option<&[bool]>) -> (Option<Surface>, usize) {
    let local: Vec<Vec<[f64; 2]>> = rings.iter().map(|r| r.iter().map(|p| [p.x - eg.ox, p.y - eg.oy]).collect()).collect();
    let bbox: Vec<[f64; 4]> = local
        .iter()
        .map(|r| {
            let xs = r.iter().map(|p| p[0]);
            let ys = r.iter().map(|p| p[1]);
            [
                xs.clone().fold(f64::INFINITY, f64::min),
                ys.clone().fold(f64::INFINITY, f64::min),
                xs.fold(f64::NEG_INFINITY, f64::max),
                ys.fold(f64::NEG_INFINITY, f64::max),
            ]
        })
        .collect();
    let x0 = bbox.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min);
    let y0 = bbox.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let w = bbox.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max) - x0;
    let h = bbox.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max) - y0;
    let cell = crate::js::max(crate::js::max(w, h), 1.0) / 128.0;
    let at = |v: f64, o: f64| ((v - o) / cell).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut edges: Vec<RingEdge> = Vec::new();
    for r in &local {
        for (i, a) in r.iter().enumerate() {
            let Some(b) = r.get((i + 1) % r.len()) else { continue };
            let len = (b[0] - a[0]).hypot2(b[1] - a[1]);
            if !(len > 1e-9) {
                continue;
            }
            let e = RingEdge {
                x0: a[0].min(b[0]),
                x1: a[0].max(b[0]),
                y0: a[1].min(b[1]),
                y1: a[1].max(b[1]),
                ax: a[0],
                ay: a[1],
                bx: b[0],
                by: b[1],
                len,
            };
            let idx = edges.len();
            for cx in at(e.x0, x0)..=at(e.x1, x0) {
                for cy in at(e.y0, y0)..=at(e.y1, y0) {
                    grid.entry((cx, cy)).or_default().push(idx);
                }
            }
            edges.push(e);
        }
    }
    let mut x = eg.x.to_vec();
    let mut y = eg.y.to_vec();
    let mut z = eg.z.to_vec();
    let mut made: HashMap<(i64, i64), usize> = HashMap::new();
    let mut made_order: Vec<usize> = Vec::new();
    let mut out: Vec<u32> = Vec::new();
    let mut n_clipped = 0usize;
    let mut t = 0;
    while t + 2 < eg.tris.len() {
        let tri: Vec<DV> = (0..3)
            .map(|m| {
                let i = eg.tris.g(t + m);
                DV { i: Some(i), p: [eg.x.g(i as usize), eg.y.g(i as usize), eg.z.g(i as usize)] }
            })
            .collect();
        if whole.is_some_and(|w| w.get(t / 3).copied().unwrap_or(false)) {
            out.extend(tri.iter().map(|v| v.i.unwrap_or(0)));
            t += 3;
            continue;
        }
        let ax = tri.iter().map(|v| v.p[0]).fold(f64::INFINITY, f64::min);
        let bx = tri.iter().map(|v| v.p[0]).fold(f64::NEG_INFINITY, f64::max);
        let ay = tri.iter().map(|v| v.p[1]).fold(f64::INFINITY, f64::min);
        let by = tri.iter().map(|v| v.p[1]).fold(f64::NEG_INFINITY, f64::max);
        let mut near: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        for cx in at(ax, x0).max(0)..=at(bx, x0).min(128) {
            for cy in at(ay, y0).max(0)..=at(by, y0).min(128) {
                for &e in grid.get(&(cx, cy)).map(Vec::as_slice).unwrap_or(&[]) {
                    if seen.insert(e) {
                        near.push(e);
                    }
                }
            }
        }
        let mut parts: Vec<Vec<DV>> = vec![tri];
        for n in near {
            let Some(e) = edges.get(n) else { continue };
            if e.x0 <= bx && e.x1 >= ax && e.y0 <= by && e.y1 >= ay {
                let side = |p: &[f64; 3]| ((e.bx - e.ax) * (p[1] - e.ay) - (e.by - e.ay) * (p[0] - e.ax)) / e.len;
                parts = parts.iter().flat_map(|q| split_dv(q, &side)).collect();
            }
        }
        let mut lost = false;
        for q in parts {
            let m = q.len() as f64;
            let cx = q.iter().fold(0.0, |s, v| s + v.p[0]) / m;
            let cy = q.iter().fold(0.0, |s, v| s + v.p[1]) / m;
            let inside = local.iter().enumerate().any(|(k, r)| {
                let b = bbox.get(k).copied().unwrap_or([0.0; 4]);
                cx >= b[0] && cx <= b[2] && cy >= b[1] && cy <= b[3] && in_ring(cx, cy, r)
            });
            if inside != whole.is_some() {
                lost = true;
                continue;
            }
            let ids: Vec<u32> = q
                .iter()
                .map(|v| match v.i {
                    Some(i) => i,
                    None => {
                        let key = (round(v.p[0] * 1e5) as i64, round(v.p[1] * 1e5) as i64);
                        *made.entry(key).or_insert_with(|| {
                            x.push(v.p[0]);
                            y.push(v.p[1]);
                            z.push(v.p[2]);
                            made_order.push(x.len() - 1);
                            x.len() - 1
                        }) as u32
                    }
                })
                .collect();
            for m in 1..ids.len().saturating_sub(1) {
                let (i0, im, in1) = (ids.g(0), ids.g(m), ids.g(m + 1));
                if i0 != im && im != in1 && i0 != in1 {
                    out.extend_from_slice(&[i0, im, in1]);
                }
            }
        }
        if lost {
            n_clipped += 1;
        }
        t += 3;
    }
    let tris = stitch(&mut x, &mut y, &mut z, &out, &made_order, cell);
    let surface = if tris.is_empty() { None } else { Some(Surface::new(x, y, z, tris, eg.ox, eg.oy)) };
    (surface, n_clipped)
}

/// `designSplit(eg, fg, { tol, rings })`: `rings` are the design objects' outlines in project coordinates.
pub fn design_split(eg: Option<&Surface>, fg: Option<&Surface>, tol: f64, rings: Option<&[Vec<P2>]>) -> DesignSplit {
    let (Some(eg), Some(fg)) = (eg, fg) else { return DesignSplit { ok: false, why: Some("nosurface"), ..DesignSplit::default() } };
    if (eg.tris.len() + fg.tris.len()) / 3 > DESIGN_MAX_TRIANGLES {
        return DesignSplit { ok: false, why: Some("large"), ..DesignSplit::default() };
    }
    let designed = differs(fg, eg, tol, true);
    let replaced = differs(eg, fg, tol, false);
    let keep_eg: Vec<bool> = replaced.iter().map(|v| !*v).collect();
    let count = |a: &[bool]| a.iter().filter(|v| **v).count();
    let outlines: Vec<Vec<P2>> = rings.unwrap_or(&[]).iter().filter(|r| r.len() >= 3).cloned().collect();
    if !outlines.is_empty() {
        let (clipped, n_clipped) = cut_outside(eg, &outlines, None);
        let proposed = cut_outside(fg, &outlines, Some(&designed)).0;
        return DesignSplit {
            ok: true,
            why: None,
            proposed,
            clipped,
            n_proposed: count(&designed),
            n_clipped,
            n_kept: eg.tris.len() / 3 - n_clipped,
        };
    }
    let proposed = pick(fg, &designed);
    let clipped = pick(eg, &keep_eg);
    DesignSplit {
        ok: true,
        why: None,
        proposed,
        clipped,
        n_proposed: count(&designed),
        n_clipped: eg.tris.len() / 3 - count(&keep_eg),
        n_kept: count(&keep_eg),
    }
}
