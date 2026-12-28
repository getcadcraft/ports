//! hardware-mesh.js (0.17.0), the parts of the mesh kernel's Printed hardware that work on plain triangle lists: the wall a magnet pocket
//! leaves (rays cast through the part) and the two ways pieces are put side by side without a boolean. The builders in
//! `installHardwareMesh` need the Manifold kernel and are listed in the ledger. Also magnet-shape.js's hexagon helpers, which the rays stand on.

use crate::js;
use crate::vec::{self as v, V3};
use std::collections::HashMap;

/// `cornerRadius(size, shape)` (magnet-shape.js): the radius of a pocket's corners.
pub fn corner_radius(size: f64, hex: bool) -> f64 {
    if hex { size / js::sqrt(3.0) } else { size / 2.0 }
}
/// `hexOutline(size, turn)`: the six corners of the hexagon, counterclockwise.
pub fn hex_outline(size: f64, turn: f64) -> [[f64; 2]; 6] {
    let r = corner_radius(size, true);
    let a0 = turn * std::f64::consts::PI / 180.0;
    std::array::from_fn(|i| {
        let a = a0 + i as f64 * std::f64::consts::PI / 3.0;
        [r * js::cos(a), r * js::sin(a)]
    })
}
/// `hexReach(size, turn, a)`: how far the hexagon's side lies from the axis in the direction `a` (radians).
pub fn hex_reach(size: f64, turn: f64, a: f64) -> f64 {
    let s = std::f64::consts::PI / 3.0;
    let d = a - turn * std::f64::consts::PI / 180.0;
    let m = ((d % s) + s) % s;
    size / 2.0 / js::cos(m - s / 2.0)
}
/// A ray: where it starts and which way it looks.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
}
/// `hexRays(size, turn, along, fan)`: where to look straight out of the hexagon's side for the wall left.
pub fn hex_rays(size: f64, turn: f64, along: usize, fan: usize) -> Vec<Ray> {
    let p = hex_outline(size, turn);
    let a0 = turn * std::f64::consts::PI / 180.0;
    let pi = std::f64::consts::PI;
    let mut out = Vec::new();
    for i in 0..6 {
        let [x0, y0] = p[i];
        let [x1, y1] = p[(i + 1) % 6];
        let n = a0 + i as f64 * pi / 3.0 + pi / 6.0;
        for k in 1..along {
            out.push(Ray {
                x: x0 + (x1 - x0) * k as f64 / along as f64,
                y: y0 + (y1 - y0) * k as f64 / along as f64,
                dx: js::cos(n),
                dy: js::sin(n),
            });
        }
        for k in 0..=fan {
            let d = a0 + i as f64 * pi / 3.0 - pi / 6.0 + (pi / 3.0) * k as f64 / fan as f64 + 1.3e-4;
            out.push(Ray { x: x0, y: y0, dx: js::cos(d), dy: js::sin(d) });
        }
    }
    out
}

fn at(p: &[f64], i: usize) -> f64 {
    p.get(i).copied().unwrap_or(f64::NAN)
}
/// `castWall(P, I, s, list, o, dir)`: how far the ray from `o` along `dir` runs inside the part before it leaves it (0: it does not
/// start inside). `list` = the first index of each triangle tried; `s` is -1 for a mirrored frame.
pub fn cast_wall(p: &[f64], idx: &[usize], s: f64, list: &[usize], o: V3, dir: V3) -> f64 {
    let (mut best, mut way) = (f64::INFINITY, 0.0);
    for &t in list {
        let vi = |k: usize| idx.get(t + k).map_or(f64::NAN, |x| *x as f64) * 3.0;
        let (a, b, c) = (vi(0), vi(1), vi(2));
        let g = |base: f64, k: f64| if base.is_nan() { f64::NAN } else { at(p, (base + k) as usize) };
        let (e1x, e1y, e1z) = (g(b, 0.0) - g(a, 0.0), g(b, 1.0) - g(a, 1.0), g(b, 2.0) - g(a, 2.0));
        let (e2x, e2y, e2z) = (g(c, 0.0) - g(a, 0.0), g(c, 1.0) - g(a, 1.0), g(c, 2.0) - g(a, 2.0));
        let (px, py, pz) = (dir[1] * e2z - dir[2] * e2y, dir[2] * e2x - dir[0] * e2z, dir[0] * e2y - dir[1] * e2x);
        let det = e1x * px + e1y * py + e1z * pz;
        if det.abs() < 1e-12 {
            continue;
        }
        let (tx, ty, tz) = (o[0] - g(a, 0.0), o[1] - g(a, 1.0), o[2] - g(a, 2.0));
        let x = (tx * px + ty * py + tz * pz) / det;
        if x < -1e-9 || x > 1.0 + 1e-9 {
            continue;
        }
        let (qx, qy, qz) = (ty * e1z - tz * e1y, tz * e1x - tx * e1z, tx * e1y - ty * e1x);
        let y = (dir[0] * qx + dir[1] * qy + dir[2] * qz) / det;
        if y < -1e-9 || x + y > 1.0 + 1e-9 {
            continue;
        }
        let d = (e2x * qx + e2y * qy + e2z * qz) / det;
        if d < -1e-5 || d >= best {
            continue;
        }
        best = d;
        way = s * (dir[0] * (e1y * e2z - e1z * e2y) + dir[1] * (e1z * e2x - e1x * e2z) + dir[2] * (e1x * e2y - e1y * e2x));
    }
    if best < f64::INFINITY && way > 0.0 { js::max(0.0, best) } else { 0.0 }
}

/// What `magnetGeometry` gives `pocketWalls`: the pocket, its glue well, and the depths.
#[derive(Clone, Copy, Debug)]
pub struct PocketG {
    pub hex: bool,
    pub pocket: f64,
    pub well: f64,
    pub well_h: f64,
    pub top: f64,
    pub seat: f64,
    pub depth: f64,
    pub turn: f64,
}
/// `pocketWalls(P, I, g, s)` (0.14 MW.187): the wall left round a magnet pocket, measured in the part before the cut → (beside, under) in mm.
pub fn pocket_walls(p: &[f64], idx: &[usize], g: &PocketG, s: f64) -> (f64, f64) {
    let pi = std::f64::consts::PI;
    let rp = corner_radius(g.pocket, g.hex);
    let rw = if g.well_h > 0.0 { g.well / 2.0 } else { g.pocket / 2.0 };
    let e = 1e-3;
    let cast = |list: &[usize], o: V3, dir: V3| cast_wall(p, idx, s, list, o, dir);
    let range = |t: usize, k: usize| {
        let vals: Vec<f64> = (0..3).map(|j| idx.get(t + j).map_or(f64::NAN, |x| at(p, x * 3 + k))).collect();
        let lo = vals.iter().fold(f64::INFINITY, |a, b| js::min(a, *b));
        let hi = vals.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b));
        (lo, hi)
    };
    let all: Vec<usize> = (0..idx.len()).step_by(3).collect();
    let below: Vec<usize> = all
        .iter()
        .copied()
        .filter(|&t| {
            let (u, vv) = (range(t, 0), range(t, 1));
            u.0 <= rp && u.1 >= -rp && vv.0 <= rp && vv.1 >= -rp && range(t, 2).1 >= g.seat - 1e-5
        })
        .collect();
    let mut under = f64::INFINITY;
    let mut disc = |under: &mut f64, depth: f64, radii: &[f64]| {
        for &r in radii {
            for i in 0..(if r > 0.0 { 48 } else { 1 }) {
                let a = 2.0 * pi * (i as f64 + 0.5) / 48.0 + 0.0011;
                let o = if r > 0.0 { [r * js::cos(a), r * js::sin(a), depth] } else { [1.3e-4, 0.7e-4, depth] };
                *under = js::min(*under, cast(&below, o, [0.0, 0.0, 1.0]));
            }
        }
    };
    if g.hex && !(g.well_h > 0.0) {
        disc(&mut under, g.depth, &[0.0]);
        for k in [0.5, 1.0 - 1e-3] {
            for i in 0..48 {
                let a = g.turn * pi / 180.0 + 2.0 * pi * i as f64 / 48.0 + 1.1e-4;
                let r = k * hex_reach(g.pocket, g.turn, a);
                under = js::min(under, cast(&below, [r * js::cos(a), r * js::sin(a), g.depth], [0.0, 0.0, 1.0]));
            }
        }
    } else {
        disc(&mut under, g.depth, &[0.0, rw / 2.0, rw - js::min(e, rw / 4.0)]);
    }
    if g.well_h > 0.0 && !g.hex {
        let (a, b) = (js::min(e, (rp - rw) / 4.0), js::min(e, (rp - rw) / 4.0));
        disc(&mut under, g.seat, &[rw + a, (rw + rp) / 2.0, rp - b]);
    }
    if g.well_h > 0.0 && g.hex {
        for i in 0..48 {
            let a = g.turn * pi / 180.0 + 2.0 * pi * i as f64 / 48.0 + 1.1e-4;
            let out = hex_reach(g.pocket, g.turn, a);
            let step = js::min(e, (out - rw) / 4.0);
            for r in [rw + step, (rw + out) / 2.0, out - step] {
                under = js::min(under, cast(&below, [r * js::cos(a), r * js::sin(a), g.seat], [0.0, 0.0, 1.0]));
            }
        }
    }
    let sides: Vec<Ray> = if g.hex {
        hex_rays(g.pocket, g.turn, 12, 24)
    } else {
        (0..72)
            .map(|i| {
                let a = 2.0 * pi * (i as f64 + 0.5) / 72.0 + 0.0007;
                let (c, sn) = (js::cos(a), js::sin(a));
                Ray { x: rp * c, y: rp * sn, dx: c, dy: sn }
            })
            .collect()
    };
    let mut beside = f64::INFINITY;
    let h = g.seat - g.top;
    let ie = js::min(e, h / 4.0);
    for d in [g.top + ie, g.top + h / 4.0, g.top + h / 2.0, g.top + 3.0 * h / 4.0, g.seat - ie] {
        let near: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&t| {
                let (lo, hi) = range(t, 2);
                lo <= d && hi >= d
            })
            .collect();
        let (mut least, mut most) = (f64::INFINITY, 0.0);
        for q in &sides {
            let w = cast(&near, [q.x, q.y, d], [q.dx, q.dy, 0.0]);
            least = js::min(least, w);
            most = js::max(most, w);
        }
        if under <= 0.0 && most <= 0.0 {
            continue;
        }
        beside = js::min(beside, least);
    }
    (if beside < f64::INFINITY { beside } else { 0.0 }, under)
}

/// One solid's mesh as the Manifold kernel hands it out: `numProp` values per vertex (the first three are x, y, z) and the triangle corners.
#[derive(Clone, Debug)]
pub struct SolidMesh {
    pub num_prop: usize,
    pub vert_properties: Vec<f32>,
    pub tri_verts: Vec<u32>,
}
fn append(list: &[SolidMesh], p: &mut Vec<f32>, i: &mut Vec<u32>) {
    for m in list {
        let np = m.num_prop.max(1);
        let base = (p.len() / 3) as u32;
        let mut k = 0;
        while k < m.vert_properties.len() {
            for j in 0..3 {
                p.push(m.vert_properties.get(k + j).copied().unwrap_or(f32::NAN));
            }
            k += np;
        }
        i.extend(m.tri_verts.iter().map(|x| base + x));
    }
}
/// `sideBySide(M, list)` (0.16 MW.904): solids that touch, kept as separate shells: their triangles side by side, no boolean → (positions, triangle corners).
pub fn side_by_side(list: &[SolidMesh]) -> (Vec<f32>, Vec<u32>) {
    let (mut p, mut i) = (Vec::new(), Vec::new());
    append(list, &mut p, &mut i);
    (p, i)
}
/// What `facedSideBySide` builds: the mesh, the face of each triangle, and the name of each face.
#[derive(Clone, Debug, Default)]
pub struct Faced {
    pub positions: Vec<f32>,
    pub tri_verts: Vec<u32>,
    pub face: Vec<u32>,
    pub surfs: Vec<String>,
}
/// `facedSideBySide(M, list, names, other)` (0.16 MW.1629): solids side by side as one, each solid's triangles that meet at under 25 degrees one face;
/// `names[k]` begins the face names of solid k.
pub fn faced_side_by_side(list: &[SolidMesh], names: &[String]) -> Faced {
    let mut out = Faced::default();
    let smooth = js::cos(25.0 * std::f64::consts::PI / 180.0);
    for (k, m) in list.iter().enumerate() {
        let base = (out.positions.len() / 3) as u32;
        let t_all = &m.tri_verts;
        let nt = t_all.len() / 3;
        let mut single = Vec::new();
        append(std::slice::from_ref(m), &mut single, &mut Vec::new());
        out.positions.extend_from_slice(&single);
        out.tri_verts.extend(t_all.iter().map(|x| base + x));
        let pos = |vi: u32| -> V3 {
            let b = (base + vi) as usize * 3;
            let g = |j: usize| out.positions.get(b + j).map_or(f64::NAN, |x| f64::from(*x));
            [g(0), g(1), g(2)]
        };
        let normal: Vec<Option<V3>> = (0..nt)
            .map(|t| {
                let c = |j: usize| pos(t_all.get(t * 3 + j).copied().unwrap_or(u32::MAX));
                let n = v::cross(v::sub(c(1), c(0)), v::sub(c(2), c(0)));
                let l = v::len(n);
                if l > 0.0 { Some(v::mul(n, 1.0 / l)) } else { None }
            })
            .collect();
        let tv = |i: usize| t_all.get(i).copied().unwrap_or(u32::MAX);
        let mut edge: HashMap<(u32, u32), usize> = HashMap::new();
        for t in 0..nt {
            for j in 0..3 {
                edge.insert((tv(t * 3 + j), tv(t * 3 + (j + 1) % 3)), t);
            }
        }
        let mut of = vec![-1_i64; nt];
        for seed in 0..nt {
            if of[seed] >= 0 {
                continue;
            }
            let id = out.surfs.len() as i64;
            out.surfs.push(format!("{}:{id}", names.get(k).cloned().unwrap_or_else(|| "undefined".into())));
            let mut todo = vec![seed];
            of[seed] = id;
            while let Some(t) = todo.pop() {
                for j in 0..3 {
                    let Some(&u) = edge.get(&(tv(t * 3 + (j + 1) % 3), tv(t * 3 + j))) else { continue };
                    if of[u] >= 0 {
                        continue;
                    }
                    if let (Some(a), Some(b)) = (normal[t], normal[u])
                        && v::dot(a, b) < smooth
                    {
                        continue;
                    }
                    of[u] = id;
                    todo.push(u);
                }
            }
        }
        out.face.extend(of.iter().map(|x| *x as u32));
    }
    out
}
