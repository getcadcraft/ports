//! tetmesh.js (0.17.0), first half: the triangle bounding-volume hierarchy `buildBVH` (nearest point, ray hits, inside test),
//! the exact-face helpers (`exactFace`, `projectToFace`, `projectToFaces`) and the tet quality measures. The mesher
//! itself is in [`crate::tetmesh`].

use crate::js;
use crate::surfaces::{Projector, Surface, closest_on_surface};
use serde_json::Value;

pub type V3 = [f64; 3];

/// A triangle mesh as the mesher reads it: `positions` (3 per vertex), `indices` (3 per triangle), `tri_face` (the B-rep face of
/// each triangle), `edge_segs` (6 numbers per B-rep edge segment).
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Option<Vec<i32>>,
    pub edge_segs: Option<Vec<f64>>,
}

/// A B-rep face record (`regen.faces[i]`): type, plane `n`/`o`, cylinder `axis`/`r`, and a surfaces.js record.
#[derive(Clone, Debug, Default)]
pub struct Face {
    pub ty: String,
    pub n: Option<V3>,
    pub o: Option<V3>,
    pub axis: Option<(V3, V3)>,
    pub r: f64,
    pub surf: Option<Surface>,
}

fn v3_of(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([crate::jv::as_num(a.first())?, crate::jv::as_num(a.get(1))?, crate::jv::as_num(a.get(2))?])
}

impl Face {
    /// A face record from the regenerated model's JSON (`surf` through the checked reader). Spec gap: a plane or axis that is
    /// not three numbers counts as missing (the JS would compute with whatever is there).
    pub fn from_value(f: &Value) -> Face {
        Face {
            ty: f.get("type").and_then(Value::as_str).unwrap_or("").to_string(),
            n: v3_of(f.get("n")),
            o: v3_of(f.get("o")),
            axis: f.get("axis").and_then(|a| Some((v3_of(a.get("o"))?, v3_of(a.get("d"))?))),
            r: crate::jv::as_num(f.get("r")).unwrap_or(0.0),
            surf: f.get("surf").filter(|s| s.is_object()).and_then(crate::surfaces::read_surface),
        }
    }
}

/// `exactFace(f)`: does the face record have an exact surface (plane, cylinder, or a surfaces.js record)?
pub fn exact_face(f: Option<&Face>) -> bool {
    f.is_some_and(|f| {
        (f.ty == "plane" && f.n.is_some() && f.o.is_some()) || (f.ty == "cylinder" && f.axis.is_some() && f.r > 0.0) || f.surf.is_some()
    })
}

// ───────────────────────────────────────────────────────────────────────────────────── the BVH

/// What `closest` answers: squared distance, the triangle (−1 for none) and the point.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    pub d2: f64,
    pub tri: isize,
    pub p: V3,
}

/// A bounding-volume hierarchy over a triangle mesh.
pub struct Bvh {
    pos: Vec<f64>,
    idx: Vec<usize>,
    nt: usize,
    order: Vec<usize>,
    bx: Vec<f64>,
    left: Vec<i32>,
    right: Vec<i32>,
    start: Vec<usize>,
    count: Vec<usize>,
    pad: f64,
    /// The box diagonal (0 for an empty mesh).
    pub diag: f64,
    /// The mesh's box.
    pub bbox: Option<(V3, V3)>,
}

fn pv(p: &[f64], i: usize) -> f64 {
    p.get(i).copied().unwrap_or(f64::NAN)
}

impl Bvh {
    /// `buildBVH(mesh)`.
    pub fn new(mesh: &Mesh) -> Bvh {
        let pos = mesh.positions.clone();
        let idx = mesh.indices.clone();
        let nt = idx.len() / 3;
        let mut cen = vec![0.0; nt * 3];
        let mut tb = vec![0.0; nt * 6];
        for t in 0..nt {
            let (mut x0, mut y0, mut z0, mut x1, mut y1, mut z1) =
                (f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for c in 0..3 {
                let v = 3 * idx[3 * t + c];
                let (x, y, z) = (pv(&pos, v), pv(&pos, v + 1), pv(&pos, v + 2));
                if x < x0 {
                    x0 = x;
                }
                if x > x1 {
                    x1 = x;
                }
                if y < y0 {
                    y0 = y;
                }
                if y > y1 {
                    y1 = y;
                }
                if z < z0 {
                    z0 = z;
                }
                if z > z1 {
                    z1 = z;
                }
            }
            tb[6 * t..6 * t + 6].copy_from_slice(&[x0, y0, z0, x1, y1, z1]);
            cen[3 * t] = (x0 + x1) / 2.0;
            cen[3 * t + 1] = (y0 + y1) / 2.0;
            cen[3 * t + 2] = (z0 + z1) / 2.0;
        }
        let mut order: Vec<usize> = (0..nt).collect();
        let cap = 2 * nt + 1;
        let mut b = Builder {
            cen: &cen,
            tb: &tb,
            order: &mut order,
            bx: vec![0.0; 6 * cap],
            left: vec![0; cap],
            right: vec![0; cap],
            start: vec![0; cap],
            count: vec![0; cap],
            nn: 0,
        };
        if nt > 0 {
            b.build(0, nt);
        }
        let (bx, left, right, start, count) = (b.bx, b.left, b.right, b.start, b.count);
        let mut diag = 0.0;
        if nt > 0 {
            diag = js::hypot3(bx[3] - bx[0], bx[4] - bx[1], bx[5] - bx[2]);
        }
        let bbox = if nt > 0 { Some(([bx[0], bx[1], bx[2]], [bx[3], bx[4], bx[5]])) } else { None };
        Bvh { pos, idx, nt, order, bx, left, right, start, count, pad: 1e-9 * diag, diag, bbox }
    }

    fn box_d2(&self, n: usize, x: f64, y: f64, z: f64) -> f64 {
        let b = 6 * n;
        let mut d = 0.0;
        let mut t = self.bx[b] - x;
        if t > 0.0 {
            d += t * t;
        }
        t = x - self.bx[b + 3];
        if t > 0.0 {
            d += t * t;
        }
        t = self.bx[b + 1] - y;
        if t > 0.0 {
            d += t * t;
        }
        t = y - self.bx[b + 4];
        if t > 0.0 {
            d += t * t;
        }
        t = self.bx[b + 2] - z;
        if t > 0.0 {
            d += t * t;
        }
        t = z - self.bx[b + 5];
        if t > 0.0 {
            d += t * t;
        }
        d
    }

    /// Closest point on triangle t to (x, y, z) → (squared distance, point) (Ericson 5.1.5).
    fn tri_closest(&self, t: usize, x: f64, y: f64, z: f64) -> (f64, V3) {
        let p = &self.pos;
        let (a, b, c) = (3 * self.idx[3 * t], 3 * self.idx[3 * t + 1], 3 * self.idx[3 * t + 2]);
        let (ax, ay, az) = (pv(p, a), pv(p, a + 1), pv(p, a + 2));
        let (abx, aby, abz) = (pv(p, b) - ax, pv(p, b + 1) - ay, pv(p, b + 2) - az);
        let (acx, acy, acz) = (pv(p, c) - ax, pv(p, c + 1) - ay, pv(p, c + 2) - az);
        let (apx, apy, apz) = (x - ax, y - ay, z - az);
        let d1 = abx * apx + aby * apy + abz * apz;
        let d2 = acx * apx + acy * apy + acz * apz;
        let (u, v);
        if d1 <= 0.0 && d2 <= 0.0 {
            u = 0.0;
            v = 0.0;
        } else {
            let (bpx, bpy, bpz) = (x - pv(p, b), y - pv(p, b + 1), z - pv(p, b + 2));
            let d3 = abx * bpx + aby * bpy + abz * bpz;
            let d4 = acx * bpx + acy * bpy + acz * bpz;
            let (cpx, cpy, cpz) = (x - pv(p, c), y - pv(p, c + 1), z - pv(p, c + 2));
            let d5 = abx * cpx + aby * cpy + abz * cpz;
            let d6 = acx * cpx + acy * cpy + acz * cpz;
            let vc = d1 * d4 - d3 * d2;
            let vb = d5 * d2 - d1 * d6;
            let va = d3 * d6 - d5 * d4;
            if d3 >= 0.0 && d4 <= d3 {
                u = 1.0;
                v = 0.0;
            } else if d6 >= 0.0 && d5 <= d6 {
                u = 0.0;
                v = 1.0;
            } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                u = d1 / (d1 - d3);
                v = 0.0;
            } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                u = 0.0;
                v = d2 / (d2 - d6);
            } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
                let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                u = 1.0 - w;
                v = w;
            } else {
                let den = 1.0 / (va + vb + vc);
                u = vb * den;
                v = vc * den;
            }
        }
        let q = [ax + abx * u + acx * v, ay + aby * u + acy * v, az + abz * u + acz * v];
        ((x - q[0]) * (x - q[0]) + (y - q[1]) * (y - q[1]) + (z - q[2]) * (z - q[2]), q)
    }

    /// Nearest point of the mesh (optionally only triangles where `filter(t)`), within `max_d2`.
    pub fn closest(&self, p: V3, filter: Option<&dyn Fn(usize) -> bool>, max_d2: f64) -> Nearest {
        let (x, y, z) = (p[0], p[1], p[2]);
        let mut best = max_d2;
        let mut bt: isize = -1;
        let mut bp = [f64::NAN; 3];
        if self.nt == 0 {
            return Nearest { d2: f64::INFINITY, tri: -1, p: bp };
        }
        let mut stack: Vec<usize> = vec![0];
        while let Some(n) = stack.pop() {
            if self.box_d2(n, x, y, z) >= best {
                continue;
            }
            if self.left[n] < 0 {
                for i in self.start[n]..self.start[n] + self.count[n] {
                    let t = self.order[i];
                    if let Some(f) = filter {
                        if !f(t) {
                            continue;
                        }
                    }
                    let (d, q) = self.tri_closest(t, x, y, z);
                    if d < best {
                        best = d;
                        bt = t as isize;
                        bp = q;
                    }
                }
                continue;
            }
            let (l, r) = (self.left[n] as usize, self.right[n] as usize);
            let (dl, dr) = (self.box_d2(l, x, y, z), self.box_d2(r, x, y, z));
            if dl < dr {
                stack.push(r);
                stack.push(l);
            } else {
                stack.push(l);
                stack.push(r);
            }
        }
        Nearest { d2: best, tri: bt, p: bp }
    }

    /// Is any triangle within r of p?
    pub fn near(&self, p: V3, r: f64) -> bool {
        let (x, y, z) = (p[0], p[1], p[2]);
        let r2 = r * r;
        if self.nt == 0 {
            return false;
        }
        let mut stack: Vec<usize> = vec![0];
        while let Some(n) = stack.pop() {
            if self.box_d2(n, x, y, z) > r2 {
                continue;
            }
            if self.left[n] < 0 {
                for i in self.start[n]..self.start[n] + self.count[n] {
                    if self.tri_closest(self.order[i], x, y, z).0 <= r2 {
                        return true;
                    }
                }
                continue;
            }
            stack.push(self.left[n] as usize);
            stack.push(self.right[n] as usize);
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn ray_box(&self, n: usize, ox: f64, oy: f64, oz: f64, ix: f64, iy: f64, iz: f64, tmax: f64) -> bool {
        let b = 6 * n;
        let (mut t0, mut t1) = (0.0, tmax);
        for (lo, hi, o, inv) in
            [(self.bx[b], self.bx[b + 3], ox, ix), (self.bx[b + 1], self.bx[b + 4], oy, iy), (self.bx[b + 2], self.bx[b + 5], oz, iz)]
        {
            let mut a = (lo - self.pad - o) * inv;
            let mut c = (hi + self.pad - o) * inv;
            if a > c {
                std::mem::swap(&mut a, &mut c);
            }
            if a > t0 {
                t0 = a;
            }
            if c < t1 {
                t1 = c;
            }
            if t0 > t1 {
                return false;
            }
        }
        t0 <= t1
    }

    /// Ray–triangle (Möller–Trumbore, both sides) → (kind 1 or 2 (on an edge), t); None for no hit.
    fn ray_tri(&self, t: usize, o: V3, d: V3, tol_b: f64) -> Option<(u8, f64)> {
        let p = &self.pos;
        let (a, b, c) = (3 * self.idx[3 * t], 3 * self.idx[3 * t + 1], 3 * self.idx[3 * t + 2]);
        let (e1x, e1y, e1z) = (pv(p, b) - pv(p, a), pv(p, b + 1) - pv(p, a + 1), pv(p, b + 2) - pv(p, a + 2));
        let (e2x, e2y, e2z) = (pv(p, c) - pv(p, a), pv(p, c + 1) - pv(p, a + 1), pv(p, c + 2) - pv(p, a + 2));
        let (dx, dy, dz) = (d[0], d[1], d[2]);
        let (px, py, pz) = (dy * e2z - dz * e2y, dz * e2x - dx * e2z, dx * e2y - dy * e2x);
        let det = e1x * px + e1y * py + e1z * pz;
        let scale = js::hypot3(e1x, e1y, e1z) * js::hypot3(e2x, e2y, e2z) * js::hypot3(dx, dy, dz);
        if det.abs() <= 1e-14 * scale {
            return None;
        }
        let inv = 1.0 / det;
        let (sx, sy, sz) = (o[0] - pv(p, a), o[1] - pv(p, a + 1), o[2] - pv(p, a + 2));
        let u = (sx * px + sy * py + sz * pz) * inv;
        if u < -tol_b || u > 1.0 + tol_b {
            return None;
        }
        let (qx, qy, qz) = (sy * e1z - sz * e1y, sz * e1x - sx * e1z, sx * e1y - sy * e1x);
        let v = (dx * qx + dy * qy + dz * qz) * inv;
        if v < -tol_b || u + v > 1.0 + tol_b {
            return None;
        }
        let th = (e2x * qx + e2y * qy + e2z * qz) * inv;
        Some((if u < 1e-9 || v < 1e-9 || u + v > 1.0 - 1e-9 { 2 } else { 1 }, th))
    }

    fn walk_tol(&self, o: V3, d: V3, tmin: f64, tmax: f64, tol_b: f64, f: &mut dyn FnMut(usize, u8, f64) -> bool) {
        if self.nt == 0 {
            return;
        }
        let (ix, iy, iz) = (1.0 / d[0], 1.0 / d[1], 1.0 / d[2]);
        let mut stack: Vec<usize> = vec![0];
        while let Some(n) = stack.pop() {
            if !self.ray_box(n, o[0], o[1], o[2], ix, iy, iz, tmax) {
                continue;
            }
            if self.left[n] < 0 {
                for i in self.start[n]..self.start[n] + self.count[n] {
                    let t = self.order[i];
                    if let Some((k, th)) = self.ray_tri(t, o, d, tol_b) {
                        if th > tmin && th <= tmax && f(t, k, th) {
                            return;
                        }
                    }
                }
                continue;
            }
            stack.push(self.left[n] as usize);
            stack.push(self.right[n] as usize);
        }
    }

    /// Walk the triangles whose boxes the ray meets: `f(t, kind, th)` per triangle hit with th in (tmin, tmax]; true stops.
    pub fn walk(&self, o: V3, d: V3, tmin: f64, tmax: f64, f: &mut dyn FnMut(usize, u8, f64) -> bool) {
        self.walk_tol(o, d, tmin, tmax, 1e-12, f)
    }

    /// First hit of o + t·d, t in (tmin, tmax] → (t, triangle).
    pub fn first_hit(&self, o: V3, d: V3, tmax: f64, tmin: f64) -> Option<(f64, usize)> {
        let (mut bt, mut btri) = (f64::INFINITY, -1isize);
        self.walk_tol(o, d, tmin, tmax, 1e-7, &mut |t, _k, th| {
            if th < bt {
                bt = th;
                btri = t as isize;
            }
            false
        });
        if btri < 0 { None } else { Some((bt, btri as usize)) }
    }

    /// Inside the closed mesh? Parity of crossings along skewed rays; an edge-grazing ray is retried; majority of the clean ones.
    pub fn inside(&self, p: V3) -> bool {
        const DIRS: [V3; 3] = [[0.8017, 0.4423, 0.4019], [-0.3612, 0.8221, -0.4401], [0.2713, -0.5197, 0.8101]];
        let (mut votes, mut clean) = (0, 0);
        for dd in DIRS {
            let (mut cnt, mut amb) = (0usize, false);
            let l = 4.0 * self.diag + 1.0;
            let d = [dd[0] * l, dd[1] * l, dd[2] * l];
            self.walk(p, d, 0.0, 1.0, &mut |_t, k, _th| {
                if k == 2 {
                    amb = true;
                    return true;
                }
                cnt += 1;
                false
            });
            if amb {
                continue;
            }
            clean += 1;
            if cnt & 1 == 1 {
                votes += 1;
            }
            if clean == 2 && (votes == 0 || votes == 2) {
                break;
            }
        }
        clean > 0 && votes * 2 > clean
    }

    /// `triN(t)`: the unit normal of triangle t.
    pub fn tri_n(&self, t: usize) -> V3 {
        let p = &self.pos;
        let (a, b, c) = (3 * self.idx[3 * t], 3 * self.idx[3 * t + 1], 3 * self.idx[3 * t + 2]);
        let (ux, uy, uz) = (pv(p, b) - pv(p, a), pv(p, b + 1) - pv(p, a + 1), pv(p, b + 2) - pv(p, a + 2));
        let (wx, wy, wz) = (pv(p, c) - pv(p, a), pv(p, c + 1) - pv(p, a + 1), pv(p, c + 2) - pv(p, a + 2));
        let (nx, ny, nz) = (uy * wz - uz * wy, uz * wx - ux * wz, ux * wy - uy * wx);
        let l0 = js::hypot3(nx, ny, nz);
        let l = if l0 != 0.0 { l0 } else { 1.0 };
        [nx / l, ny / l, nz / l]
    }
}

struct Builder<'a> {
    cen: &'a [f64],
    tb: &'a [f64],
    order: &'a mut Vec<usize>,
    bx: Vec<f64>,
    left: Vec<i32>,
    right: Vec<i32>,
    start: Vec<usize>,
    count: Vec<usize>,
    nn: usize,
}

impl Builder<'_> {
    fn c(&self, i: usize, ax: usize) -> f64 {
        match self.order.get(i) {
            Some(&t) => pv(self.cen, 3 * t + ax),
            None => f64::NAN,
        }
    }
    /// Quickselect order[lo..hi) so order[k] has the k-th centroid along ax.
    fn select(&mut self, mut lo: usize, mut hi: usize, k: usize, ax: usize) {
        while hi - lo > 1 {
            let pvt = self.c((lo + hi) >> 1, ax);
            let (mut i, mut j) = (lo as isize, hi as isize - 1);
            while i <= j {
                while self.c(i as usize, ax) < pvt {
                    i += 1;
                }
                while j >= 0 && self.c(j as usize, ax) > pvt {
                    j -= 1;
                }
                if i <= j {
                    self.order.swap(i as usize, j as usize);
                    i += 1;
                    j -= 1;
                }
            }
            if (k as isize) <= j {
                hi = (j + 1) as usize;
            } else if (k as isize) >= i {
                lo = i as usize;
            } else {
                return;
            }
        }
    }
    fn build(&mut self, lo: usize, hi: usize) -> usize {
        let n = self.nn;
        self.nn += 1;
        let b = 6 * n;
        self.bx[b] = f64::INFINITY;
        self.bx[b + 1] = f64::INFINITY;
        self.bx[b + 2] = f64::INFINITY;
        self.bx[b + 3] = f64::NEG_INFINITY;
        self.bx[b + 4] = f64::NEG_INFINITY;
        self.bx[b + 5] = f64::NEG_INFINITY;
        let mut c0 = [f64::INFINITY; 3];
        let mut c1 = [f64::NEG_INFINITY; 3];
        for i in lo..hi {
            let t = self.order[i];
            for a in 0..3 {
                if self.tb[6 * t + a] < self.bx[b + a] {
                    self.bx[b + a] = self.tb[6 * t + a];
                }
                if self.tb[6 * t + 3 + a] > self.bx[b + 3 + a] {
                    self.bx[b + 3 + a] = self.tb[6 * t + 3 + a];
                }
                let c = self.cen[3 * t + a];
                if c < c0[a] {
                    c0[a] = c;
                }
                if c > c1[a] {
                    c1[a] = c;
                }
            }
        }
        if hi - lo <= 4 {
            self.left[n] = -1;
            self.start[n] = lo;
            self.count[n] = hi - lo;
            return n;
        }
        let ext = [c1[0] - c0[0], c1[1] - c0[1], c1[2] - c0[2]];
        let ax = if ext[0] >= ext[1] && ext[0] >= ext[2] {
            0
        } else if ext[1] >= ext[2] {
            1
        } else {
            2
        };
        let mid = (lo + hi) >> 1;
        self.select(lo, hi, mid, ax);
        let l = self.build(lo, mid);
        let r = self.build(mid, hi);
        self.left[n] = l as i32;
        self.right[n] = r as i32;
        n
    }
}

// ───────────────────────────────────────────────────────────────────────────────────── exact faces

/// `projectToFace(p, f, fi, bvh, triFace)`: p onto the B-rep face (plane / cylinder / surfaces.js record exactly; else the face's
/// tessellation through the BVH). `proj` is the face's projector when it has a surfaces.js record.
pub fn project_to_face(p: V3, f: Option<&Face>, fi: usize, bvh: &Bvh, tri_face: Option<&[i32]>, proj: Option<&Projector>) -> V3 {
    if let Some(f) = f {
        if f.ty == "plane" {
            if let (Some(n), Some(o)) = (f.n, f.o) {
                let d = (p[0] - o[0]) * n[0] + (p[1] - o[1]) * n[1] + (p[2] - o[2]) * n[2];
                return [p[0] - d * n[0], p[1] - d * n[1], p[2] - d * n[2]];
            }
        }
        if f.ty == "cylinder" && f.r > 0.0 {
            if let Some((o, a)) = f.axis {
                let (qx, qy, qz) = (p[0] - o[0], p[1] - o[1], p[2] - o[2]);
                let t = qx * a[0] + qy * a[1] + qz * a[2];
                let (rx, ry, rz) = (qx - t * a[0], qy - t * a[1], qz - t * a[2]);
                let rl = js::hypot3(rx, ry, rz);
                if rl > 1e-12 {
                    return [o[0] + t * a[0] + f.r * rx / rl, o[1] + t * a[1] + f.r * ry / rl, o[2] + t * a[2] + f.r * rz / rl];
                }
            }
        }
        if let Some(s) = &f.surf {
            return match proj {
                Some(pj) => pj.project(p).p,
                None => closest_on_surface(s, p).p,
            };
        }
    }
    let filter = |t: usize| tri_face.is_some_and(|tf| tf.get(t).copied() == Some(fi as i32));
    let c = if tri_face.is_some() { bvh.closest(p, Some(&filter), f64::INFINITY) } else { bvh.closest(p, None, f64::INFINITY) };
    if c.tri >= 0 { c.p } else { p }
}

/// Per-face projectors, built when first asked (the JS caches one per surface record).
pub struct Projectors {
    cache: Vec<Option<Projector>>,
}

impl Projectors {
    pub fn new(n: usize) -> Projectors {
        Projectors { cache: (0..n).map(|_| None).collect() }
    }
    /// The projector of face fi's surface record (None when it has none).
    pub fn get(&mut self, faces: &[Face], fi: usize) -> Option<&Projector> {
        let s = faces.get(fi)?.surf.as_ref()?;
        if self.cache.len() <= fi {
            self.cache.resize_with(fi + 1, || None);
        }
        if self.cache[fi].is_none() {
            self.cache[fi] = Some(Projector::new(s));
        }
        self.cache[fi].as_ref()
    }
}

/// `projectToFaces(p, list, faces, bvh, triFace, iters)`: onto the intersection of two or more faces by alternating projections.
pub fn project_to_faces(
    p: V3,
    list: &[usize],
    faces: &[Face],
    bvh: &Bvh,
    tri_face: Option<&[i32]>,
    projs: &mut Projectors,
    iters: usize,
) -> V3 {
    let mut x = p;
    if list.len() == 1 {
        let pj = projs.get(faces, list[0]);
        return project_to_face(x, faces.get(list[0]), list[0], bvh, tri_face, pj);
    }
    for _ in 0..iters {
        let x0 = x;
        for &fi in list {
            let pj = projs.get(faces, fi);
            x = project_to_face(x, faces.get(fi), fi, bvh, tri_face, pj);
        }
        let dd = if bvh.diag != 0.0 { bvh.diag } else { 1.0 };
        if js::hypot3(x[0] - x0[0], x[1] - x0[1], x[2] - x0[2]) < 1e-12 * dd {
            break;
        }
    }
    x
}

// ───────────────────────────────────────────────────────────────────────────────────── quality

/// `tetVolume(X, a, b, c, d)`: signed volume.
pub fn tet_volume(x: &[f64], a: usize, b: usize, c: usize, d: usize) -> f64 {
    let (ax, ay, az) = (pv(x, 3 * a), pv(x, 3 * a + 1), pv(x, 3 * a + 2));
    let (ux, uy, uz) = (pv(x, 3 * b) - ax, pv(x, 3 * b + 1) - ay, pv(x, 3 * b + 2) - az);
    let (vx, vy, vz) = (pv(x, 3 * c) - ax, pv(x, 3 * c + 1) - ay, pv(x, 3 * c + 2) - az);
    let (wx, wy, wz) = (pv(x, 3 * d) - ax, pv(x, 3 * d + 1) - ay, pv(x, 3 * d + 2) - az);
    (ux * (vy * wz - vz * wy) - uy * (vx * wz - vz * wx) + uz * (vx * wy - vy * wx)) / 6.0
}

const DIH_EDGES: [[usize; 4]; 6] = [[0, 1, 2, 3], [0, 2, 1, 3], [0, 3, 1, 2], [1, 2, 0, 3], [1, 3, 0, 2], [2, 3, 0, 1]];

fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn hyp(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}

/// One tet's quality: min / max dihedral angle (degrees) and aspect ratio (1 for a regular tet).
#[derive(Clone, Copy, Debug)]
pub struct TetQ {
    pub min_dih: f64,
    pub max_dih: f64,
    pub aspect: f64,
}

/// `tetQuality(X, v)`.
pub fn tet_quality(x: &[f64], v: [usize; 4]) -> TetQ {
    let p: Vec<V3> = v.iter().map(|&i| [pv(x, 3 * i), pv(x, 3 * i + 1), pv(x, 3 * i + 2)]).collect();
    let vol = tet_volume(x, v[0], v[1], v[2], v[3]).abs();
    let sgn = if tet_volume(x, v[0], v[1], v[2], v[3]) >= 0.0 { 1.0 } else { -1.0 };
    const F: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
    let fnn: Vec<V3> = F.iter().map(|&[a, b, c]| cross3(sub3(p[b], p[a]), sub3(p[c], p[a])).map(|q| q * sgn)).collect();
    let area: Vec<f64> = fnn.iter().map(|n| hyp(*n) / 2.0).collect();
    let (mut mn, mut mx) = (180.0, 0.0);
    for [a, b, c, d] in DIH_EDGES {
        let (n1, n2, a1, a2) = (fnn[c], fnn[d], area[c], area[d]);
        let l = hyp(sub3(p[a], p[b]));
        let cs = -(n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2]) / 4.0;
        let sn = 1.5 * vol * l;
        let ang = if a1 > 0.0 && a2 > 0.0 { js::atan2(sn, cs) * 180.0 / std::f64::consts::PI } else { 0.0 };
        if ang < mn {
            mn = ang;
        }
        if ang > mx {
            mx = ang;
        }
    }
    let asum = area[0] + area[1] + area[2] + area[3];
    let rin = 3.0 * vol / if asum != 0.0 { asum } else { 1.0 };
    let mut lmax = 0.0_f64;
    for [a, b, _, _] in DIH_EDGES {
        lmax = js::max(lmax, hyp(sub3(p[a], p[b])));
    }
    TetQ { min_dih: mn, max_dih: mx, aspect: if rin > 0.0 { lmax / (2.0 * 6.0_f64.sqrt() * rin) } else { f64::INFINITY } }
}

/// What `meshQuality` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshQuality {
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    pub max_aspect: f64,
    pub mean_aspect: f64,
    pub under5: usize,
    pub hist: [usize; 10],
}

/// `meshQuality(nodes, tets)`: min/max dihedral, worst/mean aspect ratio, a histogram of min dihedral angles (10° bins).
pub fn mesh_quality(nodes: &[f64], tets: &[usize]) -> MeshQuality {
    let m = tets.len() / 4;
    let mut hist = [0usize; 10];
    let (mut mn, mut mx, mut amax, mut asum, mut bad) = (180.0, 0.0, 0.0, 0.0, 0usize);
    for e in 0..m {
        let q = tet_quality(nodes, [tets[4 * e], tets[4 * e + 1], tets[4 * e + 2], tets[4 * e + 3]]);
        if q.min_dih < mn {
            mn = q.min_dih;
        }
        if q.max_dih > mx {
            mx = q.max_dih;
        }
        if q.aspect > amax {
            amax = q.aspect;
        }
        asum += q.aspect;
        let b = js::min(9.0, (q.min_dih / 10.0).floor());
        if b >= 0.0 {
            hist[b as usize] += 1;
        }
        if q.min_dih < 5.0 {
            bad += 1;
        }
    }
    MeshQuality {
        min_dihedral: if m > 0 { mn } else { 0.0 },
        max_dihedral: if m > 0 { mx } else { 0.0 },
        max_aspect: amax,
        mean_aspect: if m > 0 { asum / m as f64 } else { 0.0 },
        under5: bad,
        hist,
    }
}
