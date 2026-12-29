//! hatch.js (0.17.0), the landscape and paving patterns (0.13 FX.721): GRASS, GRAVEL, PLANTING, MULCH, BARK, RUNBOND12,
//! RUNBOND13, STACKBOND, BASKETWEAVE, HERRINGBONE, ASHLAR, FLAGSTONE, SETTS and HEXAGON. Each is a repeating tile drawn on a small
//! integer grid (polygons, or loose strokes) over a lattice `U`, `V`; [`tile_lines`] turns the tile into pattern line families
//! (every unique tile edge becomes one family, dashed so only the edge is inked). The "random" ones use [`SeededRandom`]
//! (mulberry32), so they are the same every run.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js;
use std::collections::HashSet;
use std::sync::OnceLock;

/// One pattern line family (angle in degrees, base point, offsets, dashes), as hatch.js `L` / `edgeFamilies` make them.
#[derive(Clone, Debug, PartialEq)]
pub struct PatFamily {
    pub angle: f64,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub dashes: Vec<f64>,
}

/// A tile definition (`PATTERN_TILES[name]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub u: [f64; 2],
    pub v: [f64; 2],
    /// the grid is `scale` mm a step
    pub scale: f64,
    /// y is stretched by this
    pub aspect: f64,
    pub polys: Vec<Vec<[f64; 2]>>,
    pub strokes: Vec<[f64; 4]>,
    /// the polygons fill the plane exactly
    pub tiling: bool,
}

/// The names, in the order hatch.js builds them (`LANDSCAPE_ORDER`).
pub const LANDSCAPE_ORDER: [&str; 14] = [
    "GRASS",
    "GRAVEL",
    "PLANTING",
    "MULCH",
    "BARK",
    "RUNBOND12",
    "RUNBOND13",
    "STACKBOND",
    "BASKETWEAVE",
    "HERRINGBONE",
    "ASHLAR",
    "FLAGSTONE",
    "SETTS",
    "HEXAGON",
];

/// `seededRandom(seed)`: mulberry32, the same numbers every run.
pub struct SeededRandom {
    s: u32,
}
/// `seededRandom(seed)`.
pub fn seeded_random(seed: f64) -> SeededRandom {
    // `seed >>> 0`
    let s = if seed.is_finite() { (seed.trunc().rem_euclid(4294967296.0)) as u32 } else { 0 };
    SeededRandom { s }
}
impl SeededRandom {
    /// The next number in [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        self.s = self.s.wrapping_add(0x6D2B_79F5);
        let mut t = self.s;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    let mut guard = 0;
    while b != 0.0 && guard < 10_000 {
        let r = a % b;
        a = b;
        b = r;
        guard += 1;
    }
    a
}
/// `[g >= 0, s, t]` with a s + b t = g.
fn egcd(a: f64, b: f64) -> [f64; 3] {
    let (mut r0, mut r1, mut s0, mut s1, mut t0, mut t1) = (a, b, 1.0, 0.0, 0.0, 1.0);
    let mut guard = 0;
    while r1 != 0.0 && guard < 10_000 {
        let q = (r0 / r1).trunc();
        (r0, r1) = (r1, r0 - q * r1);
        (s0, s1) = (s1, s0 - q * s1);
        (t0, t1) = (t1, t0 - q * t1);
        guard += 1;
    }
    if r0 < 0.0 { [-r0, -s0, -t0] } else { [r0, s0, t0] }
}

type Key = (i64, i64, i64, i64);
fn key(a: f64, b: f64, c: f64, d: f64) -> Key {
    (a as i64, b as i64, c as i64, d as i64)
}

/// The unique edges of a tile's polygons (integer vertices) on the lattice: shared and repeated edges once, collinear runs joined.
pub fn tile_edges(polys: &[Vec<[f64; 2]>], u: [f64; 2], v: [f64; 2]) -> Vec<[f64; 4]> {
    let det = u[0] * v[1] - u[1] * v[0];
    let mut seen: HashSet<Key> = HashSet::new();
    let mut steps: Vec<[f64; 4]> = Vec::new();
    for p in polys {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let g = gcd(dx, dy);
            if g == 0.0 || !g.is_finite() || g > 100_000.0 {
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
                let kk = key(ax - m * u[0] - n * v[0], ay - m * u[1] - n * v[1], ex, ey);
                if seen.insert(kk) {
                    steps.push([ax, ay, ex, ey]);
                }
                k += 1.0;
            }
        }
    }
    let at: HashSet<Key> = steps.iter().map(|s| key(s[0], s[1], s[2], s[3])).collect();
    let mut edges = Vec::new();
    for s in &steps {
        if at.contains(&key(s[0] - s[2], s[1] - s[3], s[2], s[3])) {
            continue;
        }
        let (mut x, mut y) = (s[0] + s[2], s[1] + s[3]);
        let mut guard = 0;
        while at.contains(&key(x, y, s[2], s[3])) && guard < 1_000_000 {
            x += s[2];
            y += s[3];
            guard += 1;
        }
        edges.push([s[0], s[1], x, y]);
    }
    edges
}

fn is_integer(x: f64) -> bool {
    x.is_finite() && x.floor() == x
}

/// Edges `[x1, y1, x2, y2]` (integer grid) repeating on the lattice `u`, `v` → pattern lines. The grid is `scale` mm a step, y
/// stretched by `aspect`.
pub fn edge_families(edges: &[[f64; 4]], u: [f64; 2], v: [f64; 2], scale: f64, aspect: f64) -> Vec<PatFamily> {
    let det = u[0] * v[1] - u[1] * v[0];
    let r = |x: f64, y: f64| [x * scale, y * scale * aspect];
    edges
        .iter()
        .map(|&[x1, y1, x2, y2]| {
            let (dxx, dyy) = (x2 - x1, y2 - y1);
            let g0 = gcd(dxx, dyy);
            let (px, py) = (dxx / g0, dyy / g0);
            let mut k = 1.0;
            // the shortest multiple of the edge's direction that is a lattice step: the dash period along the line
            while k < det.abs() && !(is_integer(k * (px * v[1] - py * v[0]) / det) && is_integer(k * (u[0] * py - u[1] * px) / det)) {
                k += 1.0;
            }
            let a = px * u[1] - py * u[0];
            let b = px * v[1] - py * v[0];
            let [_, s, t] = egcd(a, b); // the nearest other line of the family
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
            PatFamily {
                angle: uy.atan2(ux) * 180.0 / std::f64::consts::PI,
                x: o[0],
                y: o[1],
                dx: alpha,
                dy: ux * w[1] - uy * w[0],
                dashes: if ell >= beta - 1e-9 { vec![] } else { vec![ell, -(beta - ell)] },
            }
        })
        .collect()
}

/// `tileLines(tile)`: a tile definition → its pattern line families.
pub fn tile_lines(tile: &Tile) -> Vec<PatFamily> {
    let mut edges = tile_edges(&tile.polys, tile.u, tile.v);
    edges.extend(tile.strokes.iter().copied());
    edge_families(&edges, tile.u, tile.v, tile.scale, tile.aspect)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn chamfer(x: f64, y: f64, w: f64, h: f64, c: f64) -> Vec<[f64; 2]> {
    vec![[x + c, y], [x + w - c, y], [x + w, y + c], [x + w, y + h - c], [x + w - c, y + h], [x + c, y + h], [x, y + h - c], [x, y + c]]
}

/// Seeded scatter of shapes on a periodic N × N cell: each shape's bounding circle keeps `gap` from the others (also across the
/// cell's seam). `make` gets the generator and returns (the shape's points, its radius).
/// One tile piece's maker: its points and its width, drawn with the pattern's random numbers.
type TileMaker<'a> = dyn FnMut(&mut SeededRandom) -> (Vec<[f64; 2]>, f64) + 'a;

fn scatter(seed: f64, n: f64, count: usize, make: &mut TileMaker<'_>, gap: f64) -> Vec<Vec<[f64; 2]>> {
    let mut rnd = seeded_random(seed);
    let mut put: Vec<(f64, f64, f64)> = Vec::new();
    let mut out = Vec::new();
    let mut tries = 0;
    while put.len() < count && tries < 4000 {
        tries += 1;
        let (pts, r) = make(&mut rnd);
        let x = (rnd.next_f64() * n).floor();
        let y = (rnd.next_f64() * n).floor();
        let clash = put.iter().any(|&(qx, qy, qr)| {
            let (dx, dy) = ((qx - x).abs(), (qy - y).abs());
            let (ex, ey) = (js::min(dx, n - dx), js::min(dy, n - dy));
            js::hypot(ex, ey) < qr + r + gap
        });
        if clash {
            continue;
        }
        put.push((x, y, r));
        out.push(pts.iter().map(|p| [x + p[0], y + p[1]]).collect());
    }
    out
}

fn rows(l: f64, h: f64, offs: &[f64]) -> Vec<Vec<[f64; 2]>> {
    offs.iter().enumerate().map(|(i, &o)| rect(o, i as f64 * h, o + l, (i as f64 + 1.0) * h)).collect()
}
fn course(y0: f64, y1: f64, xs: &[f64]) -> Vec<Vec<[f64; 2]>> {
    xs.windows(2).map(|w| rect(w[0], y0, w[1], y1)).collect()
}
fn tile(u: [f64; 2], v: [f64; 2], scale: f64, polys: Vec<Vec<[f64; 2]>>, strokes: Vec<[f64; 4]>, tiling: bool) -> Tile {
    Tile { u, v, scale, aspect: 1.0, polys, strokes, tiling }
}
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `PATTERN_TILES[name]`: the tile of one of the landscape and paving patterns (None for another name).
pub fn pattern_tile(name: &str) -> Option<Tile> {
    let t = match name {
        "RUNBOND12" => tile([4.0, 0.0], [0.0, 4.0], 1.5875, rows(4.0, 2.0, &[0.0, 2.0]), vec![], true),
        "RUNBOND13" => tile([6.0, 0.0], [0.0, 6.0], 1.5875, rows(6.0, 2.0, &[0.0, 2.0, 4.0]), vec![], true),
        "STACKBOND" => tile([4.0, 0.0], [0.0, 2.0], 1.5875, vec![rect(0.0, 0.0, 4.0, 2.0)], vec![], true),
        "BASKETWEAVE" => tile(
            [8.0, 0.0],
            [0.0, 8.0],
            1.5875,
            vec![
                rect(0.0, 0.0, 4.0, 2.0),
                rect(0.0, 2.0, 4.0, 4.0),
                rect(4.0, 0.0, 6.0, 4.0),
                rect(6.0, 0.0, 8.0, 4.0),
                rect(0.0, 4.0, 2.0, 8.0),
                rect(2.0, 4.0, 4.0, 8.0),
                rect(4.0, 4.0, 8.0, 6.0),
                rect(4.0, 6.0, 8.0, 8.0),
            ],
            vec![],
            true,
        ),
        "HERRINGBONE" => tile([8.0, 0.0], [2.0, 2.0], 1.5875, vec![rect(0.0, 0.0, 4.0, 2.0), rect(4.0, -2.0, 6.0, 2.0)], vec![], true),
        "ASHLAR" => {
            let mut polys = course(0.0, 2.0, &[0.0, 5.0, 9.0, 12.0]);
            polys.extend(course(2.0, 5.0, &[0.0, 3.0, 8.0, 12.0]));
            polys.extend(course(5.0, 7.0, &[0.0, 4.0, 7.0, 12.0]));
            tile([12.0, 0.0], [0.0, 7.0], 1.5875, polys, vec![], true)
        }
        "FLAGSTONE" => {
            // irregular flagstones: a jittered 4 × 3 grid of corners, the same jitter every cell
            let mut rnd = seeded_random(7213.0);
            let (mut jx, mut jy) = (vec![vec![0.0; 3]; 4], vec![vec![0.0; 3]; 4]);
            for i in 0..4 {
                for j in 0..3 {
                    jx[i][j] = js_round(rnd.next_f64() * 8.0 - 4.0);
                    jy[i][j] = js_round(rnd.next_f64() * 8.0 - 4.0);
                }
            }
            let pt = |i: i64, j: i64| {
                let (a, b) = (i.rem_euclid(4) as usize, j.rem_euclid(3) as usize);
                [i as f64 * 12.0 + jx[a][b], j as f64 * 12.0 + jy[a][b]]
            };
            let mut polys = Vec::new();
            for j in 0..3 {
                for i in 0..4 {
                    polys.push(vec![pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1)]);
                }
            }
            tile([48.0, 0.0], [0.0, 36.0], 0.5, polys, vec![], true)
        }
        "SETTS" => tile([8.0, 0.0], [4.0, 8.0], 1.0, vec![chamfer(0.0, 0.0, 6.0, 6.0, 2.0)], vec![], false),
        "HEXAGON" => Tile {
            aspect: 3f64.sqrt(),
            ..tile(
                [3.0, 1.0],
                [0.0, 2.0],
                1.5875,
                vec![vec![[2.0, 0.0], [1.0, 1.0], [-1.0, 1.0], [-2.0, 0.0], [-1.0, -1.0], [1.0, -1.0]]],
                vec![],
                true,
            )
        },
        "GRASS" => {
            let mut rnd = seeded_random(1101.0);
            let mut out = Vec::new();
            for j in 0..3 {
                for i in 0..3 {
                    // nine tufts, one in each third of the cell, each of three blades
                    let bx = (f64::from(i) * 10.6 + 2.0 + rnd.next_f64() * 6.0).floor();
                    let by = (f64::from(j) * 10.6 + 2.0 + rnd.next_f64() * 4.0).floor();
                    let h = 3.0 + (rnd.next_f64() * 3.0).floor();
                    out.push([bx, by, bx - h, by + 2.0 * h]);
                    out.push([bx, by, bx, by + 2.0 * h]);
                    out.push([bx, by, bx + h, by + 2.0 * h]);
                }
            }
            tile([32.0, 0.0], [0.0, 32.0], 0.5, vec![], out, false)
        }
        "GRAVEL" => {
            let polys = scatter(
                3141.0,
                48.0,
                16,
                &mut |r| {
                    let w = 3.0 + (r.next_f64() * 4.0).floor();
                    let h = 3.0 + (r.next_f64() * 3.0).floor();
                    (chamfer(0.0, 0.0, w, h, 1.0), js::max(w, h) / 2.0 + 1.0)
                },
                1.0,
            );
            tile([48.0, 0.0], [0.0, 48.0], 0.5, polys, vec![], false)
        }
        "PLANTING" => {
            let polys = scatter(2718.0, 48.0, 5, &mut |_| (chamfer(0.0, 0.0, 8.0, 8.0, 2.0), 6.0), 3.0);
            // a planting symbol also carries a centre cross in each shrub ring
            let strokes = polys
                .iter()
                .flat_map(|q| {
                    let (cx, cy) = (q[0][0] - 2.0 + 4.0, q[0][1] + 4.0);
                    [[cx - 1.0, cy, cx + 1.0, cy], [cx, cy - 1.0, cx, cy + 1.0]]
                })
                .collect();
            tile([48.0, 0.0], [0.0, 48.0], 0.5, polys, strokes, false)
        }
        "MULCH" => {
            let mut rnd = seeded_random(1618.0);
            let dirs = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, -1.0], [2.0, 1.0], [1.0, 2.0], [2.0, -1.0], [1.0, -2.0]];
            let mut out = Vec::new();
            for _ in 0..22 {
                let [dx, dy] = dirs[(rnd.next_f64() * dirs.len() as f64).floor() as usize % dirs.len()];
                let k = 1.0 + (rnd.next_f64() * 2.0).floor();
                let x = (rnd.next_f64() * 32.0).floor();
                let y = (rnd.next_f64() * 32.0).floor();
                out.push([x, y, x + dx * k * 2.0, y + dy * k * 2.0]);
            }
            tile([32.0, 0.0], [0.0, 32.0], 0.4, vec![], out, false)
        }
        "BARK" => {
            let polys = scatter(
                1414.0,
                48.0,
                9,
                &mut |r| {
                    let l = 7.0 + (r.next_f64() * 5.0).floor();
                    let h = 2.0 + (r.next_f64() * 2.0).floor();
                    (vec![[0.0, 0.0], [l, 0.0], [l + 1.0, h], [1.0, h]], l / 2.0 + 1.0)
                },
                1.0,
            );
            tile([48.0, 0.0], [0.0, 48.0], 0.5, polys, vec![], false)
        }
        _ => return None,
    };
    Some(t)
}

/// The line families of one of the landscape and paving patterns, built once (hatch.js `LANDSCAPE`): (name, families) in
/// `LANDSCAPE_ORDER`.
pub fn landscape_patterns() -> &'static [(&'static str, Vec<PatFamily>)] {
    static P: OnceLock<Vec<(&'static str, Vec<PatFamily>)>> = OnceLock::new();
    P.get_or_init(|| LANDSCAPE_ORDER.iter().filter_map(|n| pattern_tile(n).map(|t| (*n, tile_lines(&t)))).collect())
}
