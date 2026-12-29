//! voxel.js — a solid triangle mesh → a regular grid of cubes (DOM-free), for Simulation and Generative.
//!
//! Grid: element (i,j,k) → e = i + nx·(j + ny·k); node (i,j,k) → n = i + (nx+1)·(j + (ny+1)·k); corners in the order
//! (000)(100)(110)(010)(001)(101)(111)(011). A cube is solid when its centre is inside the mesh (parity of crossings of a ray along
//! +x, retried with another offset when a row is odd); the surface map gives every node of an exposed cube face the B-rep faces
//! nearest to it. The grid itself is [`thermal::Grid`] (what the heat solver reads); the extra fields voxel.js keeps on it
//! (`count`, `oddRows`, the full surface map with normals and distances) are in [`Voxelized`] and [`VSurf`].

use crate::i18n::t;
use crate::thermal::{Grid, Surf, corner_offsets};
use std::collections::{BTreeMap, HashMap};

pub type FR<T> = Result<T, String>;

const TIE: f64 = 1e-3;
const PERTURB: [[f64; 2]; 3] = [[1.2345e-7, 2.71828e-7], [-3.14159e-7, 1.41421e-7], [5.7721e-7, -4.6692e-7]];

/// A triangle mesh: `positions` (x,y,z per vertex), `indices` (3 per triangle), `tri_face` (the B-rep face of each triangle; None = face 0).
#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Option<Vec<f64>>,
}
impl TriMesh {
    fn face(&self, t: usize) -> f64 {
        match &self.tri_face {
            Some(f) => f.get(t).copied().unwrap_or(f64::NAN),
            None => 0.0,
        }
    }
    fn p(&self, v: usize, a: usize) -> f64 {
        self.positions.get(v * 3 + a).copied().unwrap_or(f64::NAN)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct BBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// The surface map of a grid with everything voxel.js keeps on it.
#[derive(Clone, Debug, Default)]
pub struct VSurf {
    pub quads: Vec<usize>,
    pub qdir: Vec<i8>,
    pub nodes: Vec<usize>,
    pub index: HashMap<usize, usize>,
    pub faces: Vec<Vec<f64>>,
    pub normals: Vec<Vec<[f64; 3]>>,
    pub dist: Vec<f64>,
}
/// A grid with the fields voxel.js puts on it besides the ones the heat solver reads.
#[derive(Clone, Debug)]
pub struct Voxelized {
    pub grid: Grid,
    pub count: usize,
    pub odd_rows: usize,
    pub surf: Option<VSurf>,
}

/// `gridDims(bbox, h)` → (nx, ny, nz, origin).
pub fn grid_dims(b: &BBox, h: f64) -> ([f64; 3], [f64; 3]) {
    let mut n = [0.0; 3];
    let mut o = [0.0; 3];
    for a in 0..3 {
        let s = b.max[a] - b.min[a];
        n[a] = crate::js::max(1.0, (s / h - 1e-6).ceil());
        o[a] = (b.min[a] + b.max[a]) / 2.0 - (n[a] * h) / 2.0;
    }
    (n, o)
}
fn dims_usize(n: [f64; 3]) -> [usize; 3] {
    [n[0] as usize, n[1] as usize, n[2] as usize]
}

/// `meshBBox(mesh)`.
pub fn mesh_bbox(m: &TriMesh) -> BBox {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for v in m.positions.chunks_exact(3) {
        for a in 0..3 {
            if v[a] < min[a] {
                min[a] = v[a];
            }
            if v[a] > max[a] {
                max[a] = v[a];
            }
        }
    }
    BBox { min, max }
}

/// What `estimate(volume, bbox, h)` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub elements: f64,
    pub nodes: f64,
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
    pub bytes: f64,
}
/// `estimate(volume, bbox, h)`: rough size of a study before voxelizing.
pub fn estimate(volume: f64, b: &BBox, h: f64) -> Estimate {
    let (n, _) = grid_dims(b, h);
    let (nx, ny, nz) = (n[0], n[1], n[2]);
    let elements = crate::js::round(volume / (h * h * h));
    let nodes =
        crate::js::min((nx + 1.0) * (ny + 1.0) * (nz + 1.0), crate::js::round(elements * 1.3 + 2.0 * (nx * ny + ny * nz + nz * nx)));
    let bytes = (nx + 1.0) * (ny + 1.0) * (nz + 1.0) * 3.0 * 8.0 * 8.0 + nx * ny * nz * 13.0;
    Estimate { elements, nodes, nx, ny, nz, bytes }
}

/// `voxelize(mesh, { h, bbox, surface })`.
pub fn voxelize(mesh: &TriMesh, h: f64, bbox: Option<&BBox>, surface: bool) -> FR<Voxelized> {
    if !(h > 0.0) {
        return Err(t("study.mesh.size_positive", &[]));
    }
    let bx = bbox.copied().unwrap_or_else(|| mesh_bbox(mesh));
    let (nf, origin) = grid_dims(&bx, h);
    if nf[0] * nf[1] * nf[2] > 64e6 {
        return Err(t("study.mesh.too_many", &[]));
    }
    if !(nf[0].is_finite() && nf[1].is_finite() && nf[2].is_finite()) {
        return Err(t("study.mesh.too_many", &[]));
    }
    let [nx, ny, nz] = dims_usize(nf);
    let nt = mesh.indices.len() / 3;
    let mut solid = vec![0u8; nx * ny * nz];
    let mut rows: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for tr in 0..nt {
        let (mut y0, mut y1, mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for c in 0..3 {
            let v = mesh.indices[tr * 3 + c];
            y0 = crate::js::min(y0, mesh.p(v, 1));
            y1 = crate::js::max(y1, mesh.p(v, 1));
            z0 = crate::js::min(z0, mesh.p(v, 2));
            z1 = crate::js::max(z1, mesh.p(v, 2));
        }
        if !(y0.is_finite() && y1.is_finite() && z0.is_finite() && z1.is_finite()) {
            continue;
        }
        let j0 = crate::js::max(0.0, ((y0 - origin[1]) / h - 0.5).floor()) as i64;
        let j1 = crate::js::min(ny as f64 - 1.0, ((y1 - origin[1]) / h - 0.5).ceil()) as i64;
        let k0 = crate::js::max(0.0, ((z0 - origin[2]) / h - 0.5).floor()) as i64;
        let k1 = crate::js::min(nz as f64 - 1.0, ((z1 - origin[2]) / h - 0.5).ceil()) as i64;
        for k in k0..=k1 {
            for j in j0..=j1 {
                rows.entry(j + ny as i64 * k).or_default().push(tr);
            }
        }
    }
    let mut odd_rows = 0usize;
    let mut count = 0usize;
    let mut xs: Vec<f64> = Vec::new();
    for (key, tris) in &rows {
        let j = key % ny as i64;
        let k = (key - j) / ny as i64;
        let mut ok = false;
        let mut attempt = 0;
        while attempt < PERTURB.len() && !ok {
            let y = origin[1] + (j as f64 + 0.5 + PERTURB[attempt][0]) * h;
            let z = origin[2] + (k as f64 + 0.5 + PERTURB[attempt][1]) * h;
            xs.clear();
            for &tr in tris {
                let (a, b, c) = (mesh.indices[tr * 3], mesh.indices[tr * 3 + 1], mesh.indices[tr * 3 + 2]);
                let (ay, az) = (mesh.p(a, 1) - y, mesh.p(a, 2) - z);
                let (by, bz) = (mesh.p(b, 1) - y, mesh.p(b, 2) - z);
                let (cy, cz) = (mesh.p(c, 1) - y, mesh.p(c, 2) - z);
                let w0 = by * cz - bz * cy;
                let w1 = cy * az - cz * ay;
                let w2 = ay * bz - az * by;
                if (w0 > 0.0 && w1 > 0.0 && w2 > 0.0) || (w0 < 0.0 && w1 < 0.0 && w2 < 0.0) {
                    let s = w0 + w1 + w2;
                    xs.push((w0 * mesh.p(a, 0) + w1 * mesh.p(b, 0) + w2 * mesh.p(c, 0)) / s);
                }
            }
            ok = xs.len() % 2 == 0;
            attempt += 1;
        }
        if !ok {
            odd_rows += 1;
            xs.pop();
        }
        if xs.is_empty() {
            continue;
        }
        xs.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
        let mut m = 0;
        while m + 1 < xs.len() {
            let i0 = crate::js::max(0.0, ((xs[m] - origin[0]) / h - 0.5).ceil()) as i64;
            let i1 = crate::js::min(nx as f64 - 1.0, ((xs[m + 1] - origin[0]) / h - 0.5).floor()) as i64;
            for i in i0..=i1 {
                let e = (i + nx as i64 * key) as usize;
                if let Some(s) = solid.get_mut(e) {
                    if *s == 0 {
                        *s = 1;
                        count += 1;
                    }
                }
            }
            m += 2;
        }
    }
    let mut v = Voxelized { grid: Grid { nx, ny, nz, h, origin, solid, surf: None }, count, odd_rows, surf: None };
    if surface {
        let s = surface_map(&v.grid, mesh);
        v.grid.surf = Some(Surf { quads: s.quads.clone(), nodes: s.nodes.clone(), faces: s.faces.clone() });
        v.surf = Some(s);
    }
    Ok(v)
}

/// `boxGrid(bbox, h)`: a solid box grid (every cube inside).
pub fn box_grid(b: &BBox, h: f64) -> Voxelized {
    let (nf, origin) = grid_dims(b, h);
    let [nx, ny, nz] = dims_usize(nf);
    let solid = vec![1u8; nx * ny * nz];
    let count = solid.len();
    Voxelized { grid: Grid { nx, ny, nz, h, origin, solid, surf: None }, count, odd_rows: 0, surf: None }
}

/// `nodeXYZ(g, n)`.
pub fn node_xyz(g: &Grid, n: usize) -> [f64; 3] {
    let nx = g.nx + 1;
    let ny = g.ny + 1;
    let (i, j, k) = (n % nx, (n / nx) % ny, n / (nx * ny));
    [g.origin[0] + i as f64 * g.h, g.origin[1] + j as f64 * g.h, g.origin[2] + k as f64 * g.h]
}
/// `elemCentre(g, e)`.
pub fn elem_centre(g: &Grid, e: usize) -> [f64; 3] {
    let (i, j, k) = (e % g.nx, (e / g.nx) % g.ny, e / (g.nx * g.ny));
    [g.origin[0] + (i as f64 + 0.5) * g.h, g.origin[1] + (j as f64 + 0.5) * g.h, g.origin[2] + (k as f64 + 0.5) * g.h]
}

// the 6 faces of a cube as corner indices (outward order), with axis and side
const CUBE_FACES: [[i32; 6]; 6] =
    [[0, 3, 7, 4, 0, -1], [1, 5, 6, 2, 0, 1], [0, 4, 5, 1, 1, -1], [3, 2, 6, 7, 1, 1], [0, 1, 2, 3, 2, -1], [4, 7, 6, 5, 2, 1]];

/// `exposedQuads(g, isSolid)` → (quads: 4 node ids each, qdir: axis·2 + (side>0)).
pub fn exposed_quads(g: &Grid, is_solid: &dyn Fn(usize) -> bool) -> (Vec<usize>, Vec<i8>) {
    let off = corner_offsets(g);
    let (mut q, mut d) = (Vec::new(), Vec::new());
    let dims = [g.nx as i64, g.ny as i64, g.nz as i64];
    let step = [1i64, g.nx as i64, (g.nx * g.ny) as i64];
    for k in 0..g.nz {
        for j in 0..g.ny {
            for i in 0..g.nx {
                let e = i + g.nx * (j + g.ny * k);
                if !is_solid(e) {
                    continue;
                }
                let n0 = i + (g.nx + 1) * (j + (g.ny + 1) * k);
                let ijk = [i as i64, j as i64, k as i64];
                for f in CUBE_FACES {
                    let (ax, s) = (f[4] as usize, f[5] as i64);
                    let ni = ijk[ax] + s;
                    if ni >= 0 && ni < dims[ax] && is_solid((e as i64 + s * step[ax]) as usize) {
                        continue;
                    }
                    for c in 0..4 {
                        q.push(n0 + off[f[c] as usize]);
                    }
                    d.push((ax * 2 + usize::from(s > 0)) as i8);
                }
            }
        }
    }
    (q, d)
}

/// Closest point on triangle abc to p (Ericson 5.1.5) → squared distance. `a`, `b`, `c` are vertex numbers.
fn tri_dist2(p: [f64; 3], m: &TriMesh, a: usize, b: usize, c: usize) -> f64 {
    let pp = |v: usize, i: usize| m.p(v, i);
    let (ax, ay, az) = (pp(a, 0), pp(a, 1), pp(a, 2));
    let (abx, aby, abz) = (pp(b, 0) - ax, pp(b, 1) - ay, pp(b, 2) - az);
    let (acx, acy, acz) = (pp(c, 0) - ax, pp(c, 1) - ay, pp(c, 2) - az);
    let (apx, apy, apz) = (p[0] - ax, p[1] - ay, p[2] - az);
    let d1 = abx * apx + aby * apy + abz * apz;
    let d2 = acx * apx + acy * apy + acz * apz;
    let at = |u: f64, v: f64| [ax + abx * u + acx * v, ay + aby * u + acy * v, az + abz * u + acz * v];
    let q = if d1 <= 0.0 && d2 <= 0.0 {
        at(0.0, 0.0)
    } else {
        let (bpx, bpy, bpz) = (p[0] - pp(b, 0), p[1] - pp(b, 1), p[2] - pp(b, 2));
        let d3 = abx * bpx + aby * bpy + abz * bpz;
        let d4 = acx * bpx + acy * bpy + acz * bpz;
        let (cpx, cpy, cpz) = (p[0] - pp(c, 0), p[1] - pp(c, 1), p[2] - pp(c, 2));
        let d5 = abx * cpx + aby * cpy + abz * cpz;
        let d6 = acx * cpx + acy * cpy + acz * cpz;
        let vc = d1 * d4 - d3 * d2;
        let vb = d5 * d2 - d1 * d6;
        let va = d3 * d6 - d5 * d4;
        if d3 >= 0.0 && d4 <= d3 {
            at(1.0, 0.0)
        } else if d6 >= 0.0 && d5 <= d6 {
            at(0.0, 1.0)
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            at(d1 / (d1 - d3), 0.0)
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            at(0.0, d2 / (d2 - d6))
        } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            at(1.0 - w, w)
        } else {
            let den = 1.0 / (va + vb + vc);
            at(vb * den, vc * den)
        }
    };
    (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)
}

/// `triangleHash(mesh, cell, pad)`: a spatial hash of triangles.
pub struct TriHash {
    cell: f64,
    map: HashMap<(i64, i64, i64), Vec<usize>>,
}
pub fn triangle_hash(m: &TriMesh, cell: f64, pad: f64) -> TriHash {
    let nt = m.indices.len() / 3;
    let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for tr in 0..nt {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for c in 0..3 {
            for a in 0..3 {
                let v = m.p(m.indices[tr * 3 + c], a);
                if v < lo[a] {
                    lo[a] = v;
                }
                if v > hi[a] {
                    hi[a] = v;
                }
            }
        }
        let c0: Vec<i64> = lo.iter().map(|v| ((v - pad) / cell).floor() as i64).collect();
        let c1: Vec<i64> = hi.iter().map(|v| ((v + pad) / cell).floor() as i64).collect();
        for x in c0[0]..=c1[0] {
            for y in c0[1]..=c1[1] {
                for z in c0[2]..=c1[2] {
                    map.entry((x, y, z)).or_default().push(tr);
                }
            }
        }
    }
    TriHash { cell, map }
}
impl TriHash {
    /// The triangles in the cell of `p`.
    pub fn near(&self, p: [f64; 3]) -> &[usize] {
        let k = ((p[0] / self.cell).floor() as i64, (p[1] / self.cell).floor() as i64, (p[2] / self.cell).floor() as i64);
        self.map.get(&k).map(Vec::as_slice).unwrap_or(&[])
    }
}

/// The result of [`nearest_faces`].
#[derive(Clone, Debug, Default)]
pub struct Nearest {
    pub faces: Vec<Vec<f64>>,
    pub normals: Vec<Vec<[f64; 3]>>,
    pub dist: Vec<f64>,
}
/// `nearestFaces(mesh, points, h, maxDist)`: for each point the nearest faces (ties within TIE·h) within maxDist.
pub fn nearest_faces(m: &TriMesh, points: &[[f64; 3]], h: f64, max_dist: f64) -> Nearest {
    let hash = triangle_hash(m, crate::js::max(2.0 * h, max_dist), max_dist);
    let mut out = Nearest::default();
    let tie2 = (TIE * h).powi(2);
    let tri_n = |tr: usize| -> [f64; 3] {
        let (a, b, c) = (m.indices[tr * 3], m.indices[tr * 3 + 1], m.indices[tr * 3 + 2]);
        let u = [m.p(b, 0) - m.p(a, 0), m.p(b, 1) - m.p(a, 1), m.p(b, 2) - m.p(a, 2)];
        let w = [m.p(c, 0) - m.p(a, 0), m.p(c, 1) - m.p(a, 1), m.p(c, 2) - m.p(a, 2)];
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = crate::js::hypot3(n[0], n[1], n[2]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        [n[0] / l, n[1] / l, n[2] / l]
    };
    for p in points {
        let mut best = f64::INFINITY;
        let cand = hash.near(*p);
        let mut d2s = vec![0.0; cand.len()];
        for (mi, &tr) in cand.iter().enumerate() {
            let d2 = tri_dist2(*p, m, m.indices[tr * 3], m.indices[tr * 3 + 1], m.indices[tr * 3 + 2]);
            d2s[mi] = d2;
            if d2 < best {
                best = d2;
            }
        }
        let (mut fs, mut ns, mut fd): (Vec<f64>, Vec<[f64; 3]>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
        if best <= max_dist * max_dist {
            let lim = crate::js::max(best + tie2, (best.sqrt() + TIE * h).powi(2));
            for (mi, &tr) in cand.iter().enumerate() {
                if d2s[mi] > lim {
                    continue;
                }
                let f = m.face(tr);
                if f < 0.0 {
                    continue;
                }
                match fs.iter().position(|&x| x == f) {
                    None => {
                        fs.push(f);
                        ns.push(tri_n(tr));
                        fd.push(d2s[mi]);
                    }
                    Some(k) if d2s[mi] < fd[k] => {
                        ns[k] = tri_n(tr);
                        fd[k] = d2s[mi];
                    }
                    Some(_) => {}
                }
            }
        }
        out.faces.push(fs);
        out.normals.push(ns);
        out.dist.push(best.sqrt());
    }
    out
}

/// `surfaceMap(g, mesh)`: the surface nodes of a grid and the B-rep faces they lie on.
pub fn surface_map(g: &Grid, mesh: &TriMesh) -> VSurf {
    let solid = |e: usize| g.solid.get(e).copied() == Some(1);
    let (quads, qdir) = exposed_quads(g, &solid);
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut nodes: Vec<usize> = Vec::new();
    for &n in &quads {
        if let std::collections::hash_map::Entry::Vacant(e) = index.entry(n) {
            e.insert(nodes.len());
            nodes.push(n);
        }
    }
    let pts: Vec<[f64; 3]> = nodes.iter().map(|&n| node_xyz(g, n)).collect();
    let nf = nearest_faces(mesh, &pts, g.h, g.h);
    VSurf { quads, qdir, nodes, index, faces: nf.faces, normals: nf.normals, dist: nf.dist }
}

/// `activeNodes(g, isSolid)`: 1 where a node belongs to a solid cube.
pub fn active_nodes(g: &Grid, is_solid: &dyn Fn(usize) -> bool) -> Vec<u8> {
    let mut a = vec![0u8; (g.nx + 1) * (g.ny + 1) * (g.nz + 1)];
    let off = corner_offsets(g);
    for k in 0..g.nz {
        for j in 0..g.ny {
            for i in 0..g.nx {
                if !is_solid(i + g.nx * (j + g.ny * k)) {
                    continue;
                }
                let n0 = i + (g.nx + 1) * (j + (g.ny + 1) * k);
                for o in off {
                    a[n0 + o] = 1;
                }
            }
        }
    }
    a
}

/// What `faceNodes` returns.
#[derive(Clone, Debug, Default)]
pub struct FaceNodes {
    pub nodes: Vec<usize>,
    pub weight: Vec<f64>,
    /// Float32 in the JS: the mean of the picked faces' normals at each node (unit)
    pub normal: Vec<f32>,
    pub normals: Vec<Vec<[f64; 3]>>,
    pub area: f64,
    pub quad_area: f64,
}
fn pack(nodes: Vec<usize>, weight: Vec<f64>, normals: Vec<Vec<[f64; 3]>>, area: f64, quad_area: f64) -> FaceNodes {
    let mut normal = vec![0f32; nodes.len() * 3];
    for (i, ns) in normals.iter().enumerate() {
        let mut s = [0.0f64; 3];
        for n in ns {
            for a in 0..3 {
                s[a] += n[a];
            }
        }
        let l = crate::js::hypot3(s[0], s[1], s[2]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        for a in 0..3 {
            normal[i * 3 + a] = (s[a] / l) as f32;
        }
    }
    FaceNodes { nodes, weight, normal, normals, area, quad_area }
}
fn sub_mesh(mesh: &TriMesh, want: &[f64], keep_face: bool) -> TriMesh {
    let mut sub = TriMesh { positions: mesh.positions.clone(), indices: Vec::new(), tri_face: Some(Vec::new()) };
    for tr in 0..mesh.indices.len() / 3 {
        let f = mesh.face(tr);
        if want.contains(&f) {
            sub.indices.extend_from_slice(&mesh.indices[tr * 3..tr * 3 + 3]);
            if let Some(tf) = &mut sub.tri_face {
                tf.push(if keep_face { f } else { 0.0 });
            }
        }
    }
    sub
}
fn sub_box(sub: &TriMesh, mesh: &TriMesh) -> BBox {
    let mut bb = BBox { min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] };
    for &v in &sub.indices {
        for a in 0..3 {
            bb.min[a] = crate::js::min(bb.min[a], mesh.p(v, a));
            bb.max[a] = crate::js::max(bb.max[a], mesh.p(v, a));
        }
    }
    bb
}

/// `faceNodes(g, mesh, faceIdx, { surfaceOnly })`: nodes of a grid on a set of B-rep faces.
pub fn face_nodes(v: &Voxelized, mesh: &TriMesh, face_idx: &[f64], surface_only: bool) -> FaceNodes {
    let g = &v.grid;
    if surface_only {
        let Some(s) = &v.surf else { return pack(Vec::new(), Vec::new(), Vec::new(), 0.0, 0.0) };
        let mut pick: Vec<(usize, usize)> = Vec::new();
        let mut picked: HashMap<usize, usize> = HashMap::new();
        for (m, &n) in s.nodes.iter().enumerate() {
            if s.faces[m].iter().any(|f| face_idx.contains(f)) {
                picked.insert(n, m);
                pick.push((n, m));
            }
        }
        let mut w: HashMap<usize, f64> = HashMap::new();
        let mut area = 0.0;
        let mut q = 0;
        while q + 3 < s.quads.len() {
            if (0..4).all(|c| picked.contains_key(&s.quads[q + c])) {
                for c in 0..4 {
                    *w.entry(s.quads[q + c]).or_insert(0.0) += g.h * g.h / 4.0;
                }
                area += g.h * g.h;
            }
            q += 4;
        }
        let (mut nodes, mut weight, mut normals) = (Vec::new(), Vec::new(), Vec::new());
        for (n, m) in pick {
            let wt = if area > 0.0 { w.get(&n).copied().unwrap_or(0.0) } else { 1.0 };
            if !(wt > 0.0) {
                continue;
            }
            nodes.push(n);
            weight.push(wt);
            normals.push(s.faces[m].iter().enumerate().filter(|(_, f)| face_idx.contains(f)).map(|(k, _)| s.normals[m][k]).collect());
        }
        let n = nodes.len() as f64;
        return pack(nodes, weight, normals, if area != 0.0 { area } else { n }, area);
    }
    let sub = sub_mesh(mesh, face_idx, true);
    if sub.indices.is_empty() {
        return pack(Vec::new(), Vec::new(), Vec::new(), 0.0, 0.0);
    }
    let solid = |e: usize| g.solid.get(e).copied() == Some(1);
    let active = active_nodes(g, &solid);
    let bb = sub_box(&sub, mesh);
    let r = g.h * 0.5 + 1e-9;
    let dims = [g.nx as f64, g.ny as f64, g.nz as f64];
    let mut lo = [0i64; 3];
    let mut hi = [0i64; 3];
    for a in 0..3 {
        lo[a] = crate::js::max(0.0, ((bb.min[a] - r - g.origin[a]) / g.h).floor()) as i64;
        hi[a] = crate::js::min(dims[a], ((bb.max[a] + r - g.origin[a]) / g.h).ceil()) as i64;
    }
    let mut cand: Vec<usize> = Vec::new();
    for k in lo[2]..=hi[2] {
        for j in lo[1]..=hi[1] {
            for i in lo[0]..=hi[0] {
                let n = i as usize + (g.nx + 1) * (j as usize + (g.ny + 1) * k as usize);
                if active.get(n).copied() == Some(1) {
                    cand.push(n);
                }
            }
        }
    }
    let pts: Vec<[f64; 3]> = cand.iter().map(|&n| node_xyz(g, n)).collect();
    let nf = nearest_faces(&sub, &pts, g.h, r);
    let keep: Vec<usize> = (0..cand.len()).filter(|&i| !nf.faces[i].is_empty()).collect();
    pack(
        keep.iter().map(|&i| cand[i]).collect(),
        keep.iter().map(|_| 1.0).collect(),
        keep.iter().map(|&i| nf.normals[i].clone()).collect(),
        keep.len() as f64,
        0.0,
    )
}

/// `elementsNearFaces(g, mesh, faceIdx, dist)`: elements whose centre is within `dist` of the given faces' triangles.
pub fn elements_near_faces(g: &Grid, mesh: &TriMesh, face_idx: &[f64], dist: f64) -> Vec<u8> {
    let mut out = vec![0u8; g.nx * g.ny * g.nz];
    let sub = sub_mesh(mesh, face_idx, false);
    if sub.indices.is_empty() {
        return out;
    }
    let bb = sub_box(&sub, mesh);
    let dims = [g.nx as f64, g.ny as f64, g.nz as f64];
    let mut lo = [0usize; 3];
    let mut hi = [0i64; 3];
    for a in 0..3 {
        lo[a] = crate::js::max(0.0, ((bb.min[a] - dist - g.origin[a]) / g.h - 0.5).floor()) as usize;
        hi[a] = crate::js::min(dims[a] - 1.0, ((bb.max[a] + dist - g.origin[a]) / g.h - 0.5).ceil()) as i64;
    }
    let mut cand: Vec<usize> = Vec::new();
    for k in lo[2] as i64..=hi[2] {
        for j in lo[1] as i64..=hi[1] {
            for i in lo[0] as i64..=hi[0] {
                cand.push(i as usize + g.nx * (j as usize + g.ny * k as usize));
            }
        }
    }
    let pts: Vec<[f64; 3]> = cand.iter().map(|&e| elem_centre(g, e)).collect();
    let nf = nearest_faces(&sub, &pts, g.h, dist);
    for (i, &e) in cand.iter().enumerate() {
        if !nf.faces[i].is_empty() {
            if let Some(o) = out.get_mut(e) {
                *o = 1;
            }
        }
    }
    out
}
