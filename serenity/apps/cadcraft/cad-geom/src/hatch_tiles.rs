//! hatch.js (0.17.0) `tileLines`: a repeating tile on a small integer grid (polygons or loose strokes) over a lattice U, V turned into
//! pattern line families: every unique tile edge becomes one family whose lines repeat across the lattice, dashed so only the edge is
//! inked ([`tile_lines`], [`tile_edges`], [`edge_families`], with [`gcd`] and [`egcd`]). The tile definitions themselves
//! (`PATTERN_TILES`, the seeded landscape patterns) are not here.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js;
use std::collections::HashSet;

/// One pattern line family of a hatch pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub angle: f64,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub dashes: Vec<f64>,
}

/// A tile: grid polygons and/or strokes `[x1, y1, x2, y2]`, the lattice `u`, `v`, the grid step in mm (`scale`) and the stretch of y.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub u: [f64; 2],
    pub v: [f64; 2],
    pub scale: f64,
    /// `tile.aspect || 1`
    pub aspect: f64,
    pub polys: Vec<Vec<[f64; 2]>>,
    pub strokes: Vec<[f64; 4]>,
}

/// `gcd(a, b)` of the absolute values.
pub fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    let mut guard = 0;
    while b != 0.0 && !b.is_nan() && guard < 10_000 {
        let t = a % b;
        a = b;
        b = t;
        guard += 1;
    }
    a
}

/// `egcd(a, b)`: `(g >= 0, s, t)` with `a s + b t = g`.
pub fn egcd(a: f64, b: f64) -> (f64, f64, f64) {
    let (mut r0, mut r1, mut s0, mut s1, mut t0, mut t1) = (a, b, 1.0, 0.0, 0.0, 1.0);
    let mut guard = 0;
    while r1 != 0.0 && !r1.is_nan() && guard < 10_000 {
        let q = (r0 / r1).trunc();
        (r0, r1) = (r1, r0 - q * r1);
        (s0, s1) = (s1, s0 - q * s1);
        (t0, t1) = (t1, t0 - q * t1);
        guard += 1;
    }
    if r0 < 0.0 { (-r0, -s0, -t0) } else { (r0, s0, t0) }
}

fn key4(a: f64, b: f64, c: f64, d: f64) -> String {
    format!("{},{},{},{}", js::num_to_string(a), js::num_to_string(b), js::num_to_string(c), js::num_to_string(d))
}

/// `tileEdges(polys, U, V)`: the unique edges of a tile's polygons (integer vertices) on the lattice: shared and repeated edges
/// once, collinear runs joined.
pub fn tile_edges(polys: &[Vec<[f64; 2]>], u: [f64; 2], v: [f64; 2]) -> Vec<[f64; 4]> {
    let det = u[0] * v[1] - u[1] * v[0];
    let mut seen: HashSet<String> = HashSet::new();
    let mut steps: Vec<[f64; 4]> = Vec::new();
    for p in polys {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let g = gcd(dx, dy);
            if g == 0.0 || g.is_nan() {
                continue;
            }
            let mut k = 0.0;
            while k < g {
                let (mut ax, mut ay, mut ex, mut ey) = (a[0] + k * dx / g, a[1] + k * dy / g, dx / g, dy / g);
                if ex < 0.0 || (ex == 0.0 && ey < 0.0) {
                    ax += ex;
                    ay += ey;
                    ex = -ex;
                    ey = -ey;
                }
                let m = ((ax * v[1] - ay * v[0]) / det + 1e-9).floor();
                let n = ((u[0] * ay - u[1] * ax) / det + 1e-9).floor();
                let key = key4(ax - m * u[0] - n * v[0], ay - m * u[1] - n * v[1], ex, ey);
                if seen.insert(key) {
                    steps.push([ax, ay, ex, ey]);
                }
                k += 1.0;
            }
        }
    }
    let at: HashSet<String> = steps.iter().map(|s| key4(s[0], s[1], s[2], s[3])).collect();
    let mut edges = Vec::new();
    for s in &steps {
        if at.contains(&key4(s[0] - s[2], s[1] - s[3], s[2], s[3])) {
            continue;
        }
        let (mut x, mut y) = (s[0] + s[2], s[1] + s[3]);
        let mut guard = 0;
        while at.contains(&key4(x, y, s[2], s[3])) && guard < 1_000_000 {
            x += s[2];
            y += s[3];
            guard += 1;
        }
        edges.push([s[0], s[1], x, y]);
    }
    edges
}

/// `edgeFamilies(edges, U, V, scale, aspect)`: edges `[x1, y1, x2, y2]` (integer grid) repeating on the lattice U, V -> pattern lines.
pub fn edge_families(edges: &[[f64; 4]], u: [f64; 2], v: [f64; 2], scale: f64, aspect: f64) -> Vec<Family> {
    let det = u[0] * v[1] - u[1] * v[0];
    let r = |x: f64, y: f64| [x * scale, y * scale * aspect];
    edges
        .iter()
        .map(|&[x1, y1, x2, y2]| {
            let (dxx, dyy) = (x2 - x1, y2 - y1);
            let g0 = gcd(dxx, dyy);
            let (px, py) = (dxx / g0, dyy / g0);
            let mut k = 1.0;
            let is_int = |x: f64| x.is_finite() && x.fract() == 0.0;
            while k < det.abs() && !(is_int(k * (px * v[1] - py * v[0]) / det) && is_int(k * (u[0] * py - u[1] * px) / det)) {
                k += 1.0;
            }
            let (a, b) = (px * u[1] - py * u[0], px * v[1] - py * v[0]);
            let (_, s, t) = egcd(a, b);
            let d = r(px, py);
            let len = js::hypot(d[0], d[1]);
            let (ux, uy) = (d[0] / len, d[1] / len);
            let w = r(s * u[0] + t * v[0], s * u[1] + t * v[1]);
            let beta = len * k;
            let rr = r(dxx, dyy);
            let ell = js::hypot(rr[0], rr[1]);
            let mut alpha = w[0] * ux + w[1] * uy;
            alpha -= beta * (alpha / beta).floor();
            let o = r(x1, y1);
            Family {
                angle: uy.atan2(ux) * 180.0 / std::f64::consts::PI,
                x: o[0],
                y: o[1],
                dx: alpha,
                dy: ux * w[1] - uy * w[0],
                dashes: if ell >= beta - 1e-9 { Vec::new() } else { vec![ell, -(beta - ell)] },
            }
        })
        .collect()
}

/// `tileLines(tile)`: a tile definition -> its pattern line families.
pub fn tile_lines(tile: &Tile) -> Vec<Family> {
    let mut edges: Vec<[f64; 4]> = if tile.polys.is_empty() { Vec::new() } else { tile_edges(&tile.polys, tile.u, tile.v) };
    edges.extend(tile.strokes.iter().copied());
    edge_families(&edges, tile.u, tile.v, tile.scale, if tile.aspect == 0.0 || tile.aspect.is_nan() { 1.0 } else { tile.aspect })
}
