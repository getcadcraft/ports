//! wall-adopt-shape.js — the elevation of a wall another program wrote, as the top and base lines of a wall profile
//! (wall-adopt.js). Plain numbers in the wall's own frame, mm: s along the centre line, d to its left, z up.
//!
//! - [`clipped_lines`]: an upright extrusion (flat top at `top`) cut by planes.
//! - [`outline_lines`]: a closed elevation outline `[[s, z]…]` extruded through the wall.
//!
//! Both give `Ok(Lines)` (s rising, z absolute) or `Err('clipPlan' | 'clipAcross' | 'clipBase' | 'clipShape' |
//! 'outline')`, the refusal words of wall-adopt.js.

use crate::draw::m::{self, V2};

/// How far (mm) a height may differ across the thickness, or from a straight line, before it counts.
const TOL: f64 = 0.5;
/// A step in a top or base line is written as two points this far apart (the profile's points must run along the wall).
pub const STEP: f64 = 0.5;
/// As walls/shape.js: no part of a shaped wall lower than this.
const MIN_H: f64 = 10.0;

fn r3(v: f64) -> f64 {
    m::round(v * 1000.0) / 1000.0
}

/// A top line and a base line of a wall profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    pub top: Vec<V2>,
    pub bottom: Vec<V2>,
}

/// One plane cut: `o` a point on it `[s, d, z]`, `n` pointing INTO the part cut away, `poly` the plan outline the cut
/// is limited to (None = everywhere).
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub o: [f64; 3],
    pub n: [f64; 3],
    pub poly: Option<Vec<V2>>,
}

/// Even-odd point in polygon, the JS's own loop (`for (i = 0, j = n - 1; i < n; j = i++)`).
fn inside(p: V2, poly: &[V2]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (m::at(poly, i), m::at(poly, j));
        let (xi, yi, xj, yj) = (a[0], a[1], b[0], b[1]);
        if (yi > p[1]) != (yj > p[1]) && p[0] < (xj - xi) * (p[1] - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// The d values where the line at `s` is inside the footprint, a hair in from each face.
fn across(foot: &[V2], s: f64, y0: f64, y1: f64) -> Vec<f64> {
    [y0 + 0.01, (y0 + y1) / 2.0, y1 - 0.01].into_iter().filter(|d| inside([s, *d], foot)).collect()
}

fn plane_z(c: &Clip, s: f64, d: f64) -> f64 {
    c.o[2] - (c.n[0] * (s - c.o[0]) + c.n[1] * (d - c.o[1])) / c.n[2]
}

/// Sorted, with values closer than 1 mm taken as one (the first and last are kept).
fn breaks(list: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let mut out = vec![lo];
    let mut mid: Vec<f64> = list.iter().copied().filter(|v| *v > lo + 1.0 && *v < hi - 1.0).collect();
    mid.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    for s in mid {
        if s - out.last().copied().unwrap_or(lo) >= 1.0 {
            out.push(s);
        }
    }
    out.push(hi);
    out
}

/// A straight piece of a line over `[a, b]`: heights `za` at `a`, `zb` at `b`.
#[derive(Clone, Copy)]
struct Piece {
    a: f64,
    b: f64,
    za: f64,
    zb: f64,
}

/// Pieces in order → one line: a jump between pieces becomes a step, points in line with their neighbours go.
fn join(pieces: &[Piece]) -> Vec<V2> {
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else { return Vec::new() };
    let mut pts: Vec<V2> = vec![[first.a, first.za]];
    for i in 1..pieces.len() {
        let (p, q) = (pieces[i - 1], pieces[i]);
        if (q.za - p.zb).abs() <= TOL {
            pts.push([q.a, p.zb]);
            continue;
        }
        pts.push([q.a, p.zb]);
        pts.push([q.a + STEP, q.za + (q.zb - q.za) * STEP / (q.b - q.a)]);
    }
    pts.push([last.b, last.zb]);
    let mut i = 1usize;
    while i + 1 < pts.len() {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        if c[0] - a[0] > 1e-9 && (a[1] + (c[1] - a[1]) * (b[0] - a[0]) / (c[0] - a[0]) - b[1]).abs() < 0.02 {
            pts.remove(i);
        } else {
            i += 1;
        }
    }
    pts.into_iter().map(|[s, z]| [r3(s), r3(z)]).collect()
}

/// A straight piece over `[a, b]` from a height function sampled just inside it; an error when it is not straight there.
fn piece(a: f64, b: f64, at: &dyn Fn(f64) -> Result<f64, &'static str>) -> Result<Piece, &'static str> {
    let e = m::min(0.2, (b - a) / 4.0);
    let z1 = at(a + e)?;
    let zm = at((a + b) / 2.0)?;
    let z2 = at(b - e)?;
    if (zm - (z1 + z2) / 2.0).abs() > TOL {
        return Err("clipShape");
    }
    let k = (z2 - z1) / (b - a - 2.0 * e);
    Ok(Piece { a, b, za: z1 - k * e, zb: z2 + k * e })
}

/// An upright extrusion (flat top at `top`, base at `base`, footprint `foot` with faces at `y0` and `y1`) cut by planes.
pub fn clipped_lines(foot: &[V2], y0: f64, y1: f64, base: f64, top: f64, clips: &[Clip]) -> Result<Lines, &'static str> {
    for c in clips {
        let len = m::hypot3(c.n[0], c.n[1], c.n[2]);
        if !(c.n[2].abs() > 1e-6 * len) {
            return Err("clipPlan"); // an upright cut face: it shortens or narrows the wall
        }
        if c.n[2] < 0.0 {
            return Err("clipBase");
        }
    }
    let lo = m::min_of(foot.iter().map(|p| p[0]));
    let hi = m::max_of(foot.iter().map(|p| p[0]));
    let yc = (y0 + y1) / 2.0;
    let mut at: Vec<f64> = foot.iter().map(|p| p[0]).collect();
    let mut lines: Vec<(f64, f64)> = vec![(0.0, top)]; // z = k·s + m along the centre line
    for c in clips {
        lines.push((-c.n[0] / c.n[2], plane_z(c, 0.0, yc)));
        if let Some(poly) = &c.poly {
            for i in 0..poly.len() {
                let p = m::at(poly, i);
                let q = m::at(poly, m::nx(i, poly.len()));
                at.push(p[0]);
                for d in [y0 + 0.01, yc, y1 - 0.01] {
                    if (p[1] - d) * (q[1] - d) < 0.0 {
                        at.push(p[0] + (q[0] - p[0]) * (d - p[1]) / (q[1] - p[1]));
                    }
                }
            }
        }
    }
    for i in 0..lines.len() {
        for j in (i + 1)..lines.len() {
            if (lines[i].0 - lines[j].0).abs() > 1e-9 {
                at.push((lines[j].1 - lines[i].1) / (lines[i].0 - lines[j].0));
            }
        }
    }
    let top_at = |s: f64| -> Result<f64, &'static str> {
        let ds = across(foot, s, y0, y1);
        let ds = if ds.is_empty() { vec![yc] } else { ds };
        let zs: Vec<f64> = ds
            .iter()
            .map(|d| {
                clips.iter().fold(top, |z, c| match &c.poly {
                    Some(poly) if !inside([s, *d], poly) => z,
                    _ => m::min(z, plane_z(c, s, *d)),
                })
            })
            .collect();
        let z = m::min_of(zs.iter().copied());
        let zmax = m::max_of(zs.iter().copied());
        if zmax - z > TOL * 2.0 {
            return Err("clipAcross");
        }
        if z - base < MIN_H {
            return Err("clipPlan");
        }
        Ok((z + zmax) / 2.0)
    };
    let s = breaks(&at, lo, hi);
    let mut pieces = Vec::new();
    for i in 1..s.len() {
        pieces.push(piece(s[i - 1], s[i], &top_at)?);
    }
    Ok(Lines { top: join(&pieces), bottom: vec![[r3(lo), r3(base)], [r3(hi), r3(base)]] })
}

/// A closed elevation outline `[[s, z]…]` extruded through the wall.
pub fn outline_lines(outline: &[V2]) -> Result<Lines, &'static str> {
    let lo = m::min_of(outline.iter().map(|p| p[0]));
    let hi = m::max_of(outline.iter().map(|p| p[0]));
    if !(hi - lo > 1.0) {
        return Err("outline");
    }
    let n = outline.len();
    let edges: Vec<(V2, V2)> = (0..n).map(|i| (m::at(outline, i), m::at(outline, m::nx(i, n)))).collect();
    let xs: Vec<f64> = outline.iter().map(|p| p[0]).collect();
    let s = breaks(&xs, lo, hi);
    let (mut low, mut high) = (Vec::new(), Vec::new());
    for i in 1..s.len() {
        let (a, b) = (s[i - 1], s[i]);
        let mid = (a + b) / 2.0;
        // each edge crossing the middle as (point, slope)
        let mut cut: Vec<(V2, f64)> =
            edges.iter().filter(|(p, q)| (p[0] - mid) * (q[0] - mid) < 0.0).map(|(p, q)| (*p, (q[1] - p[1]) / (q[0] - p[0]))).collect();
        let at = |e: &(V2, f64), x: f64| e.0[1] + e.1 * (x - e.0[0]);
        cut.sort_by(|x, y| (at(x, mid) - at(y, mid)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        if cut.len() != 2 {
            return Err("outline"); // a notch or an overhang: not one height under one height
        }
        low.push(Piece { a, b, za: at(&cut[0], a), zb: at(&cut[0], b) });
        high.push(Piece { a, b, za: at(&cut[1], a), zb: at(&cut[1], b) });
        if [a, b].iter().any(|x| at(&cut[1], *x) - at(&cut[0], *x) < MIN_H) {
            return Err("outline");
        }
    }
    Ok(Lines { top: join(&high), bottom: join(&low) })
}
