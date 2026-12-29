//! boardopenings.js (0.17.0): openings cut through a Perforated board between its holes (or slots), DOM-free, millimetres, 64-bit. Every opening is
//! a convex polygon: a whole cell of the lattice (or of a seeded Voronoi pattern) cut back by straight lines until it keeps `ring` from everything.

use crate::cellgrid::{clip_half, poisson_points, rng, voronoi_polys};
use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const OPENING_KINDS: [&str; 3] = ["diamond", "octagon", "random"];
pub const OPENING_MAX: f64 = 2000.0;
pub const OPENING_LEAST: f64 = 2.0;
pub const OPENING_MIN_RIB: f64 = 0.8;
pub const OPENING_MIN_RING: f64 = 0.4;
pub const OPENING_MIN_SIZE: f64 = 3.0;
const E: f64 = 1e-9;
type P2 = [f64; 2];
type Poly = Vec<P2>;

/// `OPENING_DEFAULTS`.
pub fn opening_defaults() -> Value {
    json!({"rib": 2, "size": 12, "ring": 3, "seed": 1})
}

fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot2(a, b)
}

/// `polyArea(p)`: the signed area.
pub fn poly_area(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
/// `polyWidth(p)`: the least, over the edges, of the farthest vertex from that edge's line.
pub fn poly_width(p: &[P2]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = hyp(dx, dy);
        if l < 1e-7 {
            continue;
        }
        let mut far = 0.0;
        for q in p {
            far = js::max(far, js::abs((dx * (q[1] - a[1]) - dy * (q[0] - a[0])) / l));
        }
        best = js::min(best, far);
    }
    if best.is_finite() { best } else { 0.0 }
}
fn tidy(p: Poly) -> Poly {
    let mut q: Poly = Vec::new();
    for v in p {
        let keep = match q.last() {
            None => true,
            Some(l) => hyp(v[0] - l[0], v[1] - l[1]) > 0.05,
        };
        if keep {
            q.push(v);
        }
    }
    while q.len() > 1 && hyp(q[0][0] - q[q.len() - 1][0], q[0][1] - q[q.len() - 1][1]) <= 0.05 {
        q.pop();
    }
    q
}
fn big(p: &[P2]) -> bool {
    p.len() >= 3 && poly_area(p) > E && poly_width(p) >= OPENING_LEAST - 1e-7
}
fn centroid(p: &[P2]) -> P2 {
    let n = p.len() as f64;
    [p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n]
}
/// A convex counter-clockwise polygon with every side moved in by d.
fn inset(p: &[P2], d: f64) -> Poly {
    let mut q: Poly = p.to_vec();
    for i in 0..p.len() {
        if q.len() < 3 {
            break;
        }
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = hyp(dx, dy);
        if l < 1e-9 {
            continue;
        }
        let (nx, ny) = (dy / l, -dx / l);
        q = clip_half(&q, nx, ny, nx * a[0] + ny * a[1] - d);
    }
    tidy(q)
}
/// `nearOn(a, b, q)`: nearest point to q on the segment a-b.
pub fn near_on(a: P2, b: P2, q: P2) -> P2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2)) } else { 0.0 };
    [a[0] + t * dx, a[1] + t * dy]
}
/// `polySegDist(p, a, b)`: least distance from a convex polygon (counter-clockwise) to the segment a-b (0 when they meet).
pub fn poly_seg_dist(p: &[P2], a: P2, b: P2) -> f64 {
    let inside = |q: P2| {
        p.iter().enumerate().all(|(i, u)| {
            let v = p[(i + 1) % p.len()];
            (v[0] - u[0]) * (q[1] - u[1]) - (v[1] - u[1]) * (q[0] - u[0]) >= 0.0
        })
    };
    if inside(a) || inside(b) {
        return 0.0;
    }
    let cr = |o: P2, s: P2, r: P2| (s[0] - o[0]) * (r[1] - o[1]) - (s[1] - o[1]) * (r[0] - o[0]);
    let mut best = f64::INFINITY;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        if cr(u, v, a) * cr(u, v, b) < 0.0 && cr(a, b, u) * cr(a, b, v) < 0.0 {
            return 0.0;
        }
        for (x, c) in [(u, near_on(a, b, u)), (a, near_on(u, v, a)), (b, near_on(u, v, b))] {
            best = js::min(best, hyp(x[0] - c[0], x[1] - c[1]));
        }
    }
    best
}
/// `keepOff(p, a, b, R)`: the polygon cut back until it keeps R from the segment a-b, by one straight line in the direction that leaves the most of it.
pub fn keep_off(p: &[P2], a: P2, b: P2, r: f64) -> Poly {
    if poly_seg_dist(p, a, b) >= r - 1e-9 {
        return p.to_vec();
    }
    let c = centroid(p);
    let near = near_on(a, b, c);
    let mut dirs: Vec<P2> = Vec::new();
    let d = hyp(c[0] - near[0], c[1] - near[1]);
    if d > 1e-6 {
        dirs.push([(c[0] - near[0]) / d, (c[1] - near[1]) / d]);
    }
    for k in 0..8 {
        let t = std::f64::consts::PI * f64::from(k) / 4.0;
        dirs.push([js::cos(t), js::sin(t)]);
    }
    let mut best: Option<Poly> = None;
    let mut area = 0.0;
    for [nx, ny] in dirs {
        let h = js::max(nx * a[0] + ny * a[1], nx * b[0] + ny * b[1]) + r;
        let q = tidy(clip_half(p, -nx, -ny, -h));
        let s = if q.len() >= 3 { poly_area(&q) } else { 0.0 };
        if s > area + 1e-9 {
            best = Some(q);
            area = s;
        }
    }
    best.unwrap_or_default()
}

fn cells(kind: &str, rib: f64, size: f64, seed: f64, w: f64, h: f64) -> Option<Vec<Poly>> {
    let mut list: Vec<Poly> = Vec::new();
    if kind == "random" {
        let d = size + rib;
        if w * h / (d * d) > 3.0 * OPENING_MAX {
            return None;
        }
        let pts = poisson_points(seed, [-w / 2.0 - d, w / 2.0 + d, -h / 2.0 - d, h / 2.0 + d], d, &|_| true, Some(5.0 * OPENING_MAX), None);
        for cell in voronoi_polys(&pts, d) {
            let mut q = cell.clone();
            for i in 0..cell.len() {
                if q.len() < 3 {
                    break;
                }
                let (a, b) = (cell[i], cell[(i + 1) % cell.len()]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = hyp(dx, dy);
                if l < 1e-9 {
                    continue;
                }
                let (nx, ny) = (dy / l, -dx / l);
                q = clip_half(&q, nx, ny, nx * a[0] + ny * a[1] - rib / 2.0);
            }
            list.push(q);
        }
        return Some(list);
    }
    if kind == "diamond" {
        let s = size / std::f64::consts::SQRT_2;
        let step = s + rib;
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let n = ((w + h) * r / 2.0 / step).ceil() + 1.0;
        if (2.0 * n + 1.0).powi(2) > 8.0 * OPENING_MAX {
            return None;
        }
        let n = n as i64;
        for j in -n..=n {
            for i in -n..=n {
                let (x, y) = ((i - j) as f64 * step * r, (i + j) as f64 * step * r);
                let hh = size / 2.0;
                if js::abs(x) < w / 2.0 + hh && js::abs(y) < h / 2.0 + hh {
                    list.push(vec![[x + hh, y], [x, y + hh], [x - hh, y], [x, y - hh]]);
                }
            }
        }
        return Some(list);
    }
    let step = size + rib;
    let nxf = (w / 2.0 / step).ceil() + 1.0;
    let nyf = (h / 2.0 / step).ceil() + 1.0;
    if (2.0 * nxf + 1.0) * (2.0 * nyf + 1.0) > 4.0 * OPENING_MAX {
        return None;
    }
    let (nx, ny) = (nxf as i64, nyf as i64);
    let rr = size / 2.0 / js::cos(std::f64::consts::PI / 8.0);
    for j in -ny..=ny {
        for i in -nx..=nx {
            let (x, y) = (i as f64 * step, j as f64 * step);
            if js::abs(x) < w / 2.0 + size / 2.0 && js::abs(y) < h / 2.0 + size / 2.0 {
                list.push(
                    (0..8)
                        .map(|k| {
                            let t = std::f64::consts::PI / 8.0 + f64::from(k) * std::f64::consts::PI / 4.0;
                            [x + rr * js::cos(t), y + rr * js::sin(t)]
                        })
                        .collect(),
                );
            }
        }
    }
    Some(list)
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn bad(key: &str, vals: Option<Value>) -> Value {
    match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    }
}
/// `openingsProblem(o)`: `[message key, values]` or none.
pub fn openings_problem(o: &Value) -> Option<Value> {
    if !o.is_object() || !OPENING_KINDS.contains(&jv::s(o, "kind")) {
        return Some(bad("hardware.err.kind", None));
    }
    if !(n(o, "rib").is_finite() && n(o, "rib") >= OPENING_MIN_RIB - E) {
        return Some(bad("hardware.err.open_rib", Some(json!({"min": OPENING_MIN_RIB}))));
    }
    if !(n(o, "size").is_finite() && n(o, "size") >= OPENING_MIN_SIZE - E) {
        return Some(bad("hardware.err.open_size", Some(json!({"min": OPENING_MIN_SIZE}))));
    }
    if !(n(o, "ring").is_finite() && n(o, "ring") >= OPENING_MIN_RING - E) {
        return Some(bad("hardware.err.open_ring", Some(json!({"min": OPENING_MIN_RING}))));
    }
    let seed = n(o, "seed");
    if jv::s(o, "kind") == "random" && !(js::is_integer(seed) && seed >= 0.0 && seed <= 1e9) {
        return Some(bad("hardware.err.open_seed", None));
    }
    None
}

/// The board's own facts the openings keep clear of.
pub struct At {
    pub radius: f64,
    pub sides: f64,
    pub holes: Vec<P2>,
    pub half: P2,
    pub rs: f64,
    pub bosses: Vec<P2>,
    pub boss_r: f64,
    pub cuts_x: Vec<f64>,
    pub cuts_y: Vec<f64>,
}
/// What `boardOpenings` made.
pub struct Openings {
    pub openings: Vec<Poly>,
    pub area: f64,
}
struct Obstacle {
    a: P2,
    b: P2,
    r: f64,
}

/// `boardOpenings(o, f, at)`: `Err([key, values])` or the openings and their area. `o` the openings, `f` the board (width, height).
pub fn board_openings(o: &Value, f: &Value, at: &At) -> Result<Openings, Value> {
    if let Some(b) = openings_problem(o) {
        return Err(b);
    }
    let too_many = || bad("hardware.err.open_many", Some(json!({"max": OPENING_MAX})));
    let (w, h, ring) = (n(f, "width"), n(f, "height"), n(o, "ring"));
    let size = n(o, "size");
    let list = cells(jv::s(o, "kind"), n(o, "rib"), size, n(o, "seed"), w, h).ok_or_else(too_many)?;
    let r = at.radius;
    let nn = js::max(3.0, at.sides / 4.0);
    let corner = r * js::cos(std::f64::consts::PI / (4.0 * nn)) - ring;
    let mut obstacles: Vec<Obstacle> = Vec::new();
    let [hx, hy] = at.half;
    for [x, y] in &at.holes {
        obstacles.push(Obstacle { a: [x - hx, y - hy], b: [x + hx, y + hy], r: at.rs + ring });
    }
    for s in &at.bosses {
        obstacles.push(Obstacle { a: *s, b: *s, r: at.boss_r + ring });
    }
    let reach = obstacles.iter().fold(1.0, |m, q| js::max(m, q.r + js::max(hx, hy)));
    let bin = js::max(2.0 * reach, size);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, q) in obstacles.iter().enumerate() {
        let key = (((q.a[0] + q.b[0]) / 2.0 / bin).floor() as i64, ((q.a[1] + q.b[1]) / 2.0 / bin).floor() as i64);
        grid.entry(key).or_default().push(k);
    }
    let mut out: Vec<Poly> = Vec::new();
    let mut area = 0.0;
    for mut p in list {
        if p.len() < 3 {
            continue;
        }
        for (a, b, c) in [(1.0, 0.0, w / 2.0 - ring), (-1.0, 0.0, w / 2.0 - ring), (0.0, 1.0, h / 2.0 - ring), (0.0, -1.0, h / 2.0 - ring)]
        {
            p = clip_half(&p, a, b, c);
        }
        if r > 0.0 && p.len() >= 3 {
            for sx in [1.0, -1.0] {
                for sy in [1.0, -1.0] {
                    let (cx, cy) = (sx * (w / 2.0 - r), sy * (h / 2.0 - r));
                    let far = corner * js::cos(std::f64::consts::PI / 32.0);
                    if !p.iter().any(|[x, y]| (x - cx) * sx > 0.0 && (y - cy) * sy > 0.0 && hyp(x - cx, y - cy) > far) {
                        continue;
                    }
                    for k in 0..8 {
                        if p.len() < 3 {
                            break;
                        }
                        let t = std::f64::consts::PI / 2.0 * (f64::from(k) + 0.5) / 8.0;
                        let (ux, uy) = (sx * js::cos(t), sy * js::sin(t));
                        p = clip_half(&p, ux, uy, ux * cx + uy * cy + js::max(0.0, corner) * js::cos(std::f64::consts::PI / 32.0));
                    }
                }
            }
        }
        p = tidy(p);
        if !big(&p) {
            continue;
        }
        let mut parts: Vec<Poly> = vec![p];
        for (cuts, nx, ny) in [(&at.cuts_x, 1.0, 0.0), (&at.cuts_y, 0.0, 1.0)] {
            for &c in cuts {
                let mut next: Vec<Poly> = Vec::new();
                for q in parts {
                    let proj = |v: &P2| v[0] * nx + v[1] * ny;
                    let lo = q.iter().map(proj).fold(f64::INFINITY, f64::min);
                    let hi = q.iter().map(proj).fold(f64::NEG_INFINITY, f64::max);
                    if hi <= c - ring + E || lo >= c + ring - E {
                        next.push(q);
                    } else {
                        for piece in [tidy(clip_half(&q, nx, ny, c - ring)), tidy(clip_half(&q, -nx, -ny, -(c + ring)))] {
                            if big(&piece) {
                                next.push(piece);
                            }
                        }
                    }
                }
                parts = next;
            }
        }
        for mut q in parts {
            let fold = |sel: fn(&P2) -> f64, init: f64, f2: fn(f64, f64) -> f64| q.iter().map(sel).fold(init, f2);
            let (xmin, xmax) = (fold(|v| v[0], f64::INFINITY, f64::min), fold(|v| v[0], f64::NEG_INFINITY, f64::max));
            let (ymin, ymax) = (fold(|v| v[1], f64::INFINITY, f64::min), fold(|v| v[1], f64::NEG_INFINITY, f64::max));
            let i0 = ((xmin - reach) / bin).floor() as i64;
            let i1 = ((xmax + reach) / bin).floor() as i64;
            let j0 = ((ymin - reach) / bin).floor() as i64;
            let j1 = ((ymax + reach) / bin).floor() as i64;
            let mut i = i0;
            while i <= i1 && !q.is_empty() {
                let mut j = j0;
                while j <= j1 && !q.is_empty() {
                    for &k in grid.get(&(i, j)).map_or(&[][..], Vec::as_slice) {
                        if q.len() < 3 {
                            break;
                        }
                        if let Some(s) = obstacles.get(k) {
                            q = tidy(keep_off(&q, s.a, s.b, s.r));
                        }
                    }
                    j += 1;
                }
                i += 1;
            }
            if !big(&q) {
                continue;
            }
            let hair = 0.002 + 0.03 * rng(out.len() as f64)();
            q = inset(&q, hair);
            if !big(&q) {
                continue;
            }
            area += poly_area(&q);
            out.push(q);
            if out.len() as f64 > OPENING_MAX {
                return Err(too_many());
            }
        }
    }
    Ok(Openings { openings: out, area: r6(area) })
}
