//! cutfill-3d.js (FX.1092): the 3D view's "Cut and fill" colors, exact to the two surfaces — the pure helpers: [`RegionTester`]
//! (point-in-polygons with the edges bucketed by row), [`outside_of`] (the part of a convex polygon outside a triangle, as convex
//! pieces) and [`half_plane`] (Sutherland–Hodgman against one edge), with the limits of the exact way. `cutFillMeshes` itself walks
//! the pieces of the Volume tool (`walkPieces`: the prism method with a callback per piece); the Rust prism method
//! ([`crate::surface_volume`]) has no such callback, so it is not ported here.

use crate::js::{max, min};

/// The exact way is used only up to this many triangles in the two surfaces together.
pub const EXACT_MAX_TRIANGLES: usize = 400_000;
/// ... and up to this many pieces (a piece is one triangle laid over one triangle).
pub const EXACT_MAX_PIECES: usize = 1_200_000;
/// The depth written where a vertex has no color.
pub const OUTSIDE: f64 = 1e9;

struct Poly {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    n: usize,
    h: f64,
    rows: Vec<Vec<f64>>,
}
/// `regionTester(regions)`: point-in-polygons with the edges bucketed by row (regions = `[[(x, y)…]…]`).
pub struct RegionTester {
    polys: Vec<Poly>,
}
/// `regionTester(regions)`.
pub fn region_tester(regions: &[Vec<(f64, f64)>]) -> RegionTester {
    RegionTester::new(regions)
}
impl RegionTester {
    pub fn new(regions: &[Vec<(f64, f64)>]) -> RegionTester {
        let polys = regions
            .iter()
            .filter(|r| r.len() >= 3)
            .map(|r| {
                let (mut y0, mut y1, mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                for p in r {
                    y0 = min(y0, p.1);
                    y1 = max(y1, p.1);
                    x0 = min(x0, p.0);
                    x1 = max(x1, p.0);
                }
                let n = max(1.0, min(512.0, (r.len() as f64 / 4.0).ceil())) as usize;
                let hh = (y1 - y0) / n as f64;
                let h = if hh == 0.0 || hh.is_nan() { 1.0 } else { hh };
                let mut rows: Vec<Vec<f64>> = vec![Vec::new(); n];
                let mut j = r.len() - 1;
                for i in 0..r.len() {
                    let (a, b) = (r[i], r[j]);
                    let lo = max(0.0, ((min(a.1, b.1) - y0) / h).floor());
                    let hi = min(n as f64 - 1.0, ((max(a.1, b.1) - y0) / h).floor());
                    if lo.is_finite() && hi.is_finite() {
                        let mut k = lo as usize;
                        while (k as f64) <= hi {
                            rows[k].extend_from_slice(&[a.0, a.1, b.0, b.1]);
                            k += 1;
                        }
                    }
                    j = i;
                }
                Poly { x0, x1, y0, y1, n, h, rows }
            })
            .collect();
        RegionTester { polys }
    }
    /// Whether (x, y) is inside any of the regions.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        for p in &self.polys {
            if x < p.x0 || x > p.x1 || y < p.y0 || y > p.y1 {
                continue;
            }
            let k = min(p.n as f64 - 1.0, ((y - p.y0) / p.h).floor());
            if !k.is_finite() || k < 0.0 {
                continue;
            }
            let Some(row) = p.rows.get(k as usize) else { continue };
            let mut o = false;
            for e in row.as_chunks::<4>().0 {
                let (ax, ay, bx, by) = (e[0], e[1], e[2], e[3]);
                if (ay > y) != (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax {
                    o = !o;
                }
            }
            if o {
                return true;
            }
        }
        false
    }
}

/// `halfPlane(poly, ax, ay, bx, by, keepLeft)`: Sutherland–Hodgman against one edge a→b: the part on its left (`keep_left`) or right,
/// `None` when fewer than three corners are left. `poly` is `[x, y, …]`.
pub fn half_plane(poly: &[f64], ax: f64, ay: f64, bx: f64, by: f64, keep_left: bool) -> Option<Vec<f64>> {
    let (ex, ey) = (bx - ax, by - ay);
    let n = poly.len() / 2;
    let sg = if keep_left { 1.0 } else { -1.0 };
    let mut out: Vec<f64> = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (px, py, qx, qy) = (poly[2 * i], poly[2 * i + 1], poly[2 * j], poly[2 * j + 1]);
        let fp = sg * (ex * (py - ay) - ey * (px - ax));
        let fq = sg * (ex * (qy - ay) - ey * (qx - ax));
        if fp >= 0.0 {
            out.push(px);
            out.push(py);
        }
        if (fp > 0.0 && fq < 0.0) || (fp < 0.0 && fq > 0.0) {
            let u = fp / (fp - fq);
            out.push(px + (qx - px) * u);
            out.push(py + (qy - py) * u);
        }
    }
    (out.len() >= 6).then_some(out)
}

/// `outsideOf(poly, tri)`: the part of convex polygon `poly` (`[x, y, …]`) outside the counter-clockwise triangle `tri`, as convex
/// pieces (one per edge: outside it, inside the edges before).
pub fn outside_of(poly: &[f64], tri: &[f64; 6]) -> Vec<Vec<f64>> {
    let mut parts: Vec<Vec<f64>> = Vec::new();
    let mut cur: Option<Vec<f64>> = Some(poly.to_vec());
    for e in 0..3 {
        let Some(c) = cur.take().filter(|c| c.len() >= 6) else { break };
        let (ax, ay, bx, by) = (tri[2 * e], tri[2 * e + 1], tri[2 * ((e + 1) % 3)], tri[2 * ((e + 1) % 3) + 1]);
        if let Some(out) = half_plane(&c, ax, ay, bx, by, false) {
            parts.push(out);
        }
        cur = half_plane(&c, ax, ay, bx, by, true);
    }
    parts
}
