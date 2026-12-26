//! print-hollow.js — hollow a closed body to a wall thickness (0.7 LC.21 item 4): an exact inward offset when it is
//! clean, else the signed distance to the outside on a grid and the surface at −wall by marching tetrahedra; plus the
//! drain hole. Same order of floating-point operations as the JS; the grid values are `Float32Array`s there, so they
//! are rounded to `f32` here.
//!
//! Spec gap (the JS throws a `RangeError` on a mesh without triangles in the field path): that case returns the
//! unhollowed mesh with method "none".

use std::collections::HashMap;

use cc_m3d::js;

use crate::jsx::{cos, sin};
use crate::print_geom::{RayHit, TriMesh, nearest_dist, ray_nearest, tri_mesh, tri_point_dist2};
use crate::print3d::{CheckOpts, Mesh, Tri, mesh_from_triangles, print_check};

fn at(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}
fn ix(t: &TriMesh, k: usize) -> usize {
    (t.i.get(k).copied().unwrap_or(0) as usize).saturating_mul(3)
}
fn f32r(x: f64) -> f64 {
    f64::from(x as f32)
}

/// A mesh as positions and indices (what the JS passes around as `{positions, indices}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Soup {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
}

/// `moveFor(dirs)`: m with n·m = 1 for every face direction n (least squares beyond three); None when no such move.
pub fn move_for(dirs: &[[f64; 3]]) -> Option<[f64; 3]> {
    if dirs.is_empty() {
        return None;
    }
    if dirs.len() == 1 {
        return Some(dirs[0]);
    }
    if dirs.len() == 2 {
        let c = dirs[0][0] * dirs[1][0] + dirs[0][1] * dirs[1][1] + dirs[0][2] * dirs[1][2];
        let s = 1.0 / (1.0 + c);
        return Some([s * (dirs[0][0] + dirs[1][0]), s * (dirs[0][1] + dirs[1][1]), s * (dirs[0][2] + dirs[1][2])]);
    }
    let mut m = [[0.0f64; 3]; 3];
    let mut r = [0.0f64; 3];
    for n in dirs {
        for i in 0..3 {
            r[i] += n[i];
            for j in 0..3 {
                m[i][j] += n[i] * n[j];
            }
        }
    }
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let cube = (dirs.len() as f64).powi(3);
    if det.abs() < 1e-9 * cube {
        let mut s = [0.0f64; 3];
        for n in dirs {
            for k in 0..3 {
                s[k] += n[k];
            }
        }
        let l = js::hypot(&s);
        if l == 0.0 || l.is_nan() {
            return None;
        }
        let u = [s[0] / l, s[1] / l, s[2] / l];
        let mut cmin = f64::INFINITY;
        for n in dirs {
            cmin = js::min(cmin, n[0] * u[0] + n[1] * u[1] + n[2] * u[2]);
        }
        return if cmin > 1e-3 { Some([u[0] / cmin, u[1] / cmin, u[2] / cmin]) } else { None };
    }
    let (a, b, c, d, e, f, g, h, i) = (m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]);
    let cc = [
        e * i - f * h,
        c * h - b * i,
        b * f - c * e,
        f * g - d * i,
        a * i - c * g,
        c * d - a * f,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    Some([0, 1, 2].map(|k| (cc[k * 3] * r[0] + cc[k * 3 + 1] * r[1] + cc[k * 3 + 2] * r[2]) / det))
}

/// Why an offset was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Spike,
    Flipped,
    Close,
    Crossing,
}
impl Why {
    pub fn name(self) -> &'static str {
        match self {
            Why::Spike => "spike",
            Why::Flipped => "flipped",
            Why::Close => "close",
            Why::Crossing => "crossing",
        }
    }
}

/// `offsetCavity(T, wall)`: every corner moves inward so each face around it moves by `wall`.
pub fn offset_cavity(t: &TriMesh, wall: f64) -> Result<Soup, Why> {
    let nv = t.p.len() / 3;
    let nt = t.nt;
    let mut fans: Vec<Vec<usize>> = vec![Vec::new(); nv];
    for tr in 0..nt {
        if at(&t.a, tr) != 0.0 {
            for k in 0..3 {
                if let Some(f) = fans.get_mut(t.i.get(tr * 3 + k).copied().unwrap_or(0) as usize) {
                    f.push(tr);
                }
            }
        }
    }
    let mut q = vec![0f64; nv * 3];
    for v in 0..nv {
        let mut dirs: Vec<[f64; 3]> = Vec::new();
        for &tr in &fans[v] {
            let n = [at(&t.n, tr * 3), at(&t.n, tr * 3 + 1), at(&t.n, tr * 3 + 2)];
            if !dirs.iter().any(|d| d[0] * n[0] + d[1] * n[1] + d[2] * n[2] > 1.0 - 1e-9) {
                dirs.push(n);
            }
        }
        let m = match move_for(&dirs) {
            Some(m) if !(js::hypot(&m) > 3.0) => m,
            _ => return Err(Why::Spike),
        };
        for k in 0..3 {
            q[v * 3 + k] = at(&t.p, v * 3 + k) - wall * m[k];
        }
    }
    let mut iq = vec![0u32; nt * 3];
    for tr in 0..nt {
        iq[tr * 3] = t.i[tr * 3];
        iq[tr * 3 + 1] = t.i[tr * 3 + 2];
        iq[tr * 3 + 2] = t.i[tr * 3 + 1];
    }
    for tr in 0..nt {
        if at(&t.a, tr) == 0.0 {
            continue;
        }
        let (a, b, c) = (ix(t, tr * 3), ix(t, tr * 3 + 1), ix(t, tr * 3 + 2));
        let (ux, uy, uz) = (q[b] - q[a], q[b + 1] - q[a + 1], q[b + 2] - q[a + 2]);
        let (vx, vy, vz) = (q[c] - q[a], q[c + 1] - q[a + 1], q[c + 2] - q[a + 2]);
        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        if !(nx * at(&t.n, tr * 3) + ny * at(&t.n, tr * 3 + 1) + nz * at(&t.n, tr * 3 + 2) > 1e-12) {
            return Err(Why::Flipped);
        }
    }
    for v in 0..nv {
        if nearest_dist(t, q[v * 3], q[v * 3 + 1], q[v * 3 + 2], wall) < wall * 0.95 {
            return Err(Why::Close);
        }
    }
    Ok(Soup { positions: q, indices: iq })
}

const TETS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];

/// What `fieldCavity` returns.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub soup: Soup,
    pub cell: f64,
}

/// `fieldCavity(T, wall, maxCells)`: the surface where the signed distance equals −wall, by marching tetrahedra.
pub fn field_cavity(t: &TriMesh, wall: f64, max_cells: f64) -> Field {
    let (size, lo) = (t.size, t.lo);
    let mut h = js::min(wall / 2.5, js::max(js::max(size[0], size[1]), size[2]) / 24.0);
    let dims = |hh: f64| -> [f64; 3] { [(size[0] / hh).ceil() + 5.0, (size[1] / hh).ceil() + 5.0, (size[2] / hh).ceil() + 5.0] };
    let mut guard = 0;
    while dims(h)[0] * dims(h)[1] * dims(h)[2] > max_cells && guard < 10000 {
        h *= 1.15;
        guard += 1;
    }
    let d = dims(h);
    if !(d[0] >= 1.0 && d[1] >= 1.0 && d[2] >= 1.0 && (d[0] * d[1] * d[2]).is_finite()) {
        return Field { soup: Soup::default(), cell: h };
    }
    let (nx, ny, nz) = (d[0] as usize, d[1] as usize, d[2] as usize);
    let n = nx * ny * nz;
    let (ox, oy, oz) = (lo[0] - 2.0 * h, lo[1] - 2.0 * h, lo[2] - 2.0 * h);
    let id = |i: usize, j: usize, k: usize| (k * ny + j) * nx + i;
    let b = wall + 2.0 * h;
    let b2 = b * b;
    let mut d2 = vec![f32r(b2); n];
    for tr in 0..t.nt {
        let bo = tr * 6;
        let bx = &t.boxes;
        let i0 = js::max(0.0, ((at(bx, bo) - b - ox) / h).floor());
        let i1 = js::min(nx as f64 - 1.0, ((at(bx, bo + 3) + b - ox) / h).ceil());
        let j0 = js::max(0.0, ((at(bx, bo + 1) - b - oy) / h).floor());
        let j1 = js::min(ny as f64 - 1.0, ((at(bx, bo + 4) + b - oy) / h).ceil());
        let k0 = js::max(0.0, ((at(bx, bo + 2) - b - oz) / h).floor());
        let k1 = js::min(nz as f64 - 1.0, ((at(bx, bo + 5) + b - oz) / h).ceil());
        if !(i0.is_finite() && i1.is_finite() && j0.is_finite() && j1.is_finite() && k0.is_finite() && k1.is_finite()) {
            continue;
        }
        for k in k0 as usize..=k1 as usize {
            for j in j0 as usize..=j1 as usize {
                for i in i0 as usize..=i1 as usize {
                    let q = id(i, j, k);
                    let v = tri_point_dist2(t, tr, ox + i as f64 * h, oy + j as f64 * h, oz + k as f64 * h);
                    if v < d2[q] {
                        d2[q] = f32r(v);
                    }
                }
            }
        }
    }
    let mut phi = vec![0f64; n];
    let mut hit = RayHit::default();
    let mut xs: Vec<f64> = Vec::new();
    let dy = h * 1.2345e-4;
    let dz = h * 2.3456e-4;
    let far = size[0] + 8.0 * h;
    for k in 0..nz {
        for j in 0..ny {
            let y = oy + j as f64 * h + dy;
            let z = oz + k as f64 * h + dz;
            xs.clear();
            let mut from = 0.0;
            for _ in 0..10000 {
                let dd = ray_nearest(t, [ox - h, y, z], [1.0, 0.0, 0.0], from, far, None, Some(&mut hit));
                if dd < 0.0 {
                    break;
                }
                xs.push(ox - h + dd);
                from = dd + 1e-9 * h;
            }
            let mut c = 0usize;
            for i in 0..nx {
                let x = ox + i as f64 * h;
                while c < xs.len() && xs[c] <= x {
                    c += 1;
                }
                let q = id(i, j, k);
                let dist = d2[q].sqrt();
                let v = (if c % 2 == 1 { -dist } else { dist }) + wall;
                phi[q] = f32r(if v == 0.0 { 1e-7 } else { v });
            }
        }
    }
    let mut pts: Vec<f64> = Vec::new();
    let mut tris: Vec<u32> = Vec::new();
    let mut on_edge: HashMap<u64, u32> = HashMap::new();
    let corner = |c: usize, i: usize, j: usize, k: usize| id(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1));
    let coord = |q: usize| -> [f64; 3] {
        let i = q % nx;
        let j = ((q - i) / nx) % ny;
        let k = (q - i - j * nx) / (nx * ny);
        [ox + i as f64 * h, oy + j as f64 * h, oz + k as f64 * h]
    };
    let nn = n as u64;
    let mut vert = |a: usize, bb: usize, pts: &mut Vec<f64>| -> u32 {
        let key = if a < bb { a as u64 * nn + bb as u64 } else { bb as u64 * nn + a as u64 };
        if let Some(v) = on_edge.get(&key) {
            return *v;
        }
        let s = js::min(0.999, js::max(0.001, phi[a] / (phi[a] - phi[bb])));
        let (pa, pb) = (coord(a), coord(bb));
        let v = (pts.len() / 3) as u32;
        pts.push(pa[0] + (pb[0] - pa[0]) * s);
        pts.push(pa[1] + (pb[1] - pa[1]) * s);
        pts.push(pa[2] + (pb[2] - pa[2]) * s);
        on_edge.insert(key, v);
        v
    };
    let face = |a: u32, bb: u32, c: u32, in_pt: [f64; 3], out_pt: [f64; 3], pts: &[f64], tris: &mut Vec<u32>| {
        let p = |v: u32| [at(pts, v as usize * 3), at(pts, v as usize * 3 + 1), at(pts, v as usize * 3 + 2)];
        let (a3, b3, c3) = (p(a), p(bb), p(c));
        let u = [b3[0] - a3[0], b3[1] - a3[1], b3[2] - a3[2]];
        let w = [c3[0] - a3[0], c3[1] - a3[1], c3[2] - a3[2]];
        let nrm = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let g = [in_pt[0] - out_pt[0], in_pt[1] - out_pt[1], in_pt[2] - out_pt[2]];
        if nrm[0] * g[0] + nrm[1] * g[1] + nrm[2] * g[2] >= 0.0 {
            tris.extend_from_slice(&[a, bb, c]);
        } else {
            tris.extend_from_slice(&[a, c, bb]);
        }
    };
    for k in 0..nz.saturating_sub(1) {
        for j in 0..ny.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let (mut neg, mut pos) = (0, 0);
                for c in 0..8 {
                    if phi[corner(c, i, j, k)] < 0.0 {
                        neg += 1;
                    } else {
                        pos += 1;
                    }
                }
                if neg == 0 || pos == 0 {
                    continue;
                }
                for tet in &TETS {
                    let q: Vec<usize> = tet.iter().map(|c| corner(*c, i, j, k)).collect();
                    let ins: Vec<usize> = q.iter().copied().filter(|x| phi[*x] < 0.0).collect();
                    let outs: Vec<usize> = q.iter().copied().filter(|x| phi[*x] >= 0.0).collect();
                    if ins.is_empty() || outs.is_empty() {
                        continue;
                    }
                    let (pin, pout) = (coord(ins[0]), coord(outs[0]));
                    if ins.len() == 1 {
                        let (a, bb, c) =
                            (vert(ins[0], outs[0], &mut pts), vert(ins[0], outs[1], &mut pts), vert(ins[0], outs[2], &mut pts));
                        face(a, bb, c, pin, pout, &pts, &mut tris);
                    } else if ins.len() == 3 {
                        let (a, bb, c) =
                            (vert(outs[0], ins[0], &mut pts), vert(outs[0], ins[1], &mut pts), vert(outs[0], ins[2], &mut pts));
                        face(a, bb, c, pin, pout, &pts, &mut tris);
                    } else {
                        let a = vert(ins[0], outs[0], &mut pts);
                        let bb = vert(ins[0], outs[1], &mut pts);
                        let c = vert(ins[1], outs[1], &mut pts);
                        let dd = vert(ins[1], outs[0], &mut pts);
                        face(a, bb, c, pin, pout, &pts, &mut tris);
                        face(a, c, dd, pin, pout, &pts, &mut tris);
                    }
                }
            }
        }
    }
    Field { soup: Soup { positions: pts, indices: tris }, cell: h }
}

/// `signedVolume(P, I)`.
pub fn signed_volume(p: &[f64], i: &[u32]) -> f64 {
    let mut v = 0.0;
    for t in 0..i.len() / 3 {
        let (a, b, c) = ((i[t * 3] as usize) * 3, (i[t * 3 + 1] as usize) * 3, (i[t * 3 + 2] as usize) * 3);
        v += (at(p, a) * (at(p, b + 1) * at(p, c + 2) - at(p, b + 2) * at(p, c + 1))
            - at(p, a + 1) * (at(p, b) * at(p, c + 2) - at(p, b + 2) * at(p, c))
            + at(p, a + 2) * (at(p, b) * at(p, c + 1) - at(p, b + 1) * at(p, c)))
            / 6.0;
    }
    v
}

/// `join(m1, m2)`: the two soups in one, the second's corners renumbered.
pub fn join(m1: &Soup, m2: &Soup) -> Soup {
    let n1 = (m1.positions.len() / 3) as u32;
    let mut positions = m1.positions.clone();
    positions.extend_from_slice(&m2.positions);
    let mut indices = m1.indices.clone();
    indices.extend(m2.indices.iter().map(|i| i.wrapping_add(n1)));
    Soup { positions, indices }
}

/// `asTris(m)`: the triangles as corner triples.
pub fn as_tris(m: &Soup) -> Vec<Tri> {
    let mut out = Vec::with_capacity(m.indices.len() / 3);
    for t in 0..m.indices.len() / 3 {
        let p = |k: usize| {
            let v = (m.indices[t * 3 + k] as usize) * 3;
            [at(&m.positions, v), at(&m.positions, v + 1), at(&m.positions, v + 2)]
        };
        out.push(Tri { p: [p(0), p(1), p(2)], color: None });
    }
    out
}

/// `hollowMesh` options (JS defaults in [`Default`]); `method` is "auto", "offset" or "field".
#[derive(Clone, Debug)]
pub struct HollowOpts {
    pub wall: f64,
    pub method: String,
    pub max_cells: f64,
}
impl Default for HollowOpts {
    fn default() -> Self {
        Self { wall: 2.0, method: "auto".into(), max_cells: 2e6 }
    }
}

#[derive(Clone, Debug)]
pub struct Hollow {
    pub method: &'static str,
    pub why: Option<Why>,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub cavity: Option<Soup>,
    pub cavity_volume: f64,
    pub volume: f64,
    pub cell: f64,
}

/// `hollowMesh(mesh, opts)`.
pub fn hollow_mesh(mesh: &Mesh, o: &HollowOpts) -> Hollow {
    let t = tri_mesh(mesh);
    let soup = Soup { positions: mesh.positions.clone(), indices: mesh.indices.clone() };
    let volume = signed_volume(&mesh.positions, &mesh.indices);
    let mut cav: Option<Soup> = None;
    let mut why: Option<Why> = None;
    let mut used = "offset";
    let mut cell = 0.0;
    if o.method != "field" {
        match offset_cavity(&t, o.wall) {
            Err(w) => why = Some(w),
            Ok(c) => {
                let both = join(&soup, &c);
                let r = print_check(
                    &mesh_from_triangles(&as_tris(&both)),
                    &CheckOpts { tol: js::min(1e-4, o.wall * 1e-4), ..CheckOpts::default() },
                );
                let n = |k: &str| r.value.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                if r.ok && n("overlaps") == 0.0 && n("selfIntersections") == 0.0 {
                    cav = Some(c);
                } else {
                    why = Some(Why::Crossing);
                }
            }
        }
    }
    if cav.is_none() && o.method != "offset" {
        used = "field";
        let f = field_cavity(&t, o.wall, o.max_cells);
        cell = f.cell;
        if !f.soup.indices.is_empty() {
            cav = Some(f.soup);
        } else {
            used = "none";
        }
    }
    let Some(cav) = cav else {
        return Hollow {
            method: if o.method == "offset" { "offset" } else { "none" },
            why,
            positions: mesh.positions.clone(),
            indices: mesh.indices.clone(),
            cavity: None,
            cavity_volume: 0.0,
            volume,
            cell,
        };
    };
    let both = join(&soup, &cav);
    let cavity_volume = -signed_volume(&cav.positions, &cav.indices);
    Hollow { method: used, why, positions: both.positions, indices: both.indices, cavity: Some(cav), cavity_volume, volume, cell }
}

/// Where a pick hit the outside: the triangle and the point.
#[derive(Clone, Copy, Debug)]
pub struct At {
    pub tri: usize,
    pub p: [f64; 3],
}

/// `drainHole(T, at, {d, extra, wall})`: a closed 24-sided cylinder along the inward normal under `at`, as triangles
/// (None when nothing is behind that face within 20 walls).
pub fn drain_hole(t: &TriMesh, a: &At, d: f64, extra: f64, wall: f64) -> Option<Vec<[[f64; 3]; 3]>> {
    let tr = a.tri;
    let n = [at(&t.n, tr * 3), at(&t.n, tr * 3 + 1), at(&t.n, tr * 3 + 2)];
    let p = a.p;
    let mut hit = RayHit::default();
    let depth = ray_nearest(
        t,
        [p[0] - n[0] * 1e-4, p[1] - n[1] * 1e-4, p[2] - n[2] * 1e-4],
        [-n[0], -n[1], -n[2]],
        0.0,
        wall * 20.0,
        Some(tr),
        Some(&mut hit),
    );
    if depth < 0.0 {
        return None;
    }
    let ax = if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u0 = [n[1] * ax[2] - n[2] * ax[1], n[2] * ax[0] - n[0] * ax[2], n[0] * ax[1] - n[1] * ax[0]];
    let ul = js::hypot(&u0);
    let u = [u0[0] / ul, u0[1] / ul, u0[2] / ul];
    let w = [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]];
    let r = d / 2.0;
    let top = [p[0] + n[0] * extra, p[1] + n[1] * extra, p[2] + n[2] * extra];
    let bot = [p[0] - n[0] * (depth + extra), p[1] - n[1] * (depth + extra), p[2] - n[2] * (depth + extra)];
    let sides = 24usize;
    let ring = |c: [f64; 3]| -> Vec<[f64; 3]> {
        (0..sides)
            .map(|i| {
                let an = 2.0 * std::f64::consts::PI * i as f64 / sides as f64;
                let (cs, sn) = (cos(an), sin(an));
                [c[0] + r * (cs * u[0] + sn * w[0]), c[1] + r * (cs * u[1] + sn * w[1]), c[2] + r * (cs * u[2] + sn * w[2])]
            })
            .collect()
    };
    let (r1, r0) = (ring(top), ring(bot));
    let mut out: Vec<[[f64; 3]; 3]> = Vec::with_capacity(sides * 4);
    for i in 0..sides {
        let j = (i + 1) % sides;
        out.push([r0[i], r0[j], r1[j]]);
        out.push([r0[i], r1[j], r1[i]]);
        out.push([top, r1[i], r1[j]]);
        out.push([bot, r0[j], r0[i]]);
    }
    let s = out[0];
    let e1 = [s[1][0] - s[0][0], s[1][1] - s[0][1], s[1][2] - s[0][2]];
    let e2 = [s[2][0] - s[0][0], s[2][1] - s[0][1], s[2][2] - s[0][2]];
    let fnv = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let outv = [s[0][0] - bot[0], s[0][1] - bot[1], s[0][2] - bot[2]];
    if fnv[0] * outv[0] + fnv[1] * outv[1] + fnv[2] * outv[2] >= 0.0 {
        Some(out)
    } else {
        Some(out.into_iter().map(|q| [q[0], q[2], q[1]]).collect())
    }
}
