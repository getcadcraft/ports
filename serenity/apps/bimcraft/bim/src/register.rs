//! register.js (0.17.0) — registering several scans: rigid 4 x 4 transforms (row-major), Horn's closed-form fit from point
//! pairs, a bucket grid (nearest and k nearest), surface normals, ICP (point to point, point to plane) and the registration
//! `Session` with its project file. No DOM. Ported from `bimcraft-0.17.0/app/register.js` (CadCraft carries the same file).
//!
//! Differences from the JavaScript, all on the host side: `icpRun` and `Session.icp` are synchronous (the JavaScript yields to
//! the page between steps); Stop is the `abort` closure (`signal.aborted`); `onIteration` is a closure; a time stamp
//! (`new Date().toISOString()`) is passed in as `now`; a point set whose grid cannot be sized (the JavaScript would fail later
//! on an undefined cell) is `RegError` `grid`; a NaN coordinate falls in cell 0. `fileHead` (File and WebCrypto) is not here.

use serde_json::{Value, json};

use crate::js;

pub const PROJECT_FORMAT: &str = "cadcraft-scan-registration";
pub const MAX_SCANS: usize = 200;
pub const MAX_PAIRS: usize = 2000;
pub const MAX_HISTORY: usize = 50;

/// A row-major rigid 4 x 4.
pub type M4 = [f64; 16];
pub type V3 = [f64; 3];

/// `fail(code, extra)`: the code and the extra the JavaScript attaches (`n`, `matched`, `why`).
#[derive(Clone, Debug, PartialEq)]
pub struct RegError {
    pub code: String,
    pub n: Option<f64>,
    pub why: Option<String>,
}

fn fail(code: &str) -> RegError {
    RegError { code: code.to_string(), n: None, why: None }
}
fn fail_n(code: &str, n: f64) -> RegError {
    RegError { code: code.to_string(), n: Some(n), why: None }
}

// --------------------------------------------------------------------- 4 x 4, row-major
pub fn i4() -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

pub fn mul4(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[r * 4 + k] * b[k * 4 + c];
            }
            o[r * 4 + c] = s;
        }
    }
    o
}

pub fn apply4(m: &M4, p: V3) -> V3 {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}

/// The inverse of a rigid transform.
pub fn inv4(m: &M4) -> M4 {
    let r = [m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]];
    let t = [
        -(r[0] * m[3] + r[1] * m[7] + r[2] * m[11]),
        -(r[3] * m[3] + r[4] * m[7] + r[5] * m[11]),
        -(r[6] * m[3] + r[7] * m[7] + r[8] * m[11]),
    ];
    [r[0], r[1], r[2], t[0], r[3], r[4], r[5], t[1], r[6], r[7], r[8], t[2], 0.0, 0.0, 0.0, 1.0]
}

/// `M` expressed in coordinates shifted by `o` (local = absolute - o); `back` undoes it.
pub fn shift_m(m: &M4, o: V3, back: bool) -> M4 {
    let rows = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    let ro: Vec<f64> = rows.iter().map(|r| r[0] * o[0] + r[1] * o[1] + r[2] * o[2]).collect();
    let t: Vec<f64> = [m[3], m[7], m[11]]
        .iter()
        .enumerate()
        .map(|(k, v)| {
            let (r, ok) = (ro[k], o[k]);
            if back { v - r + ok } else { v + r - ok }
        })
        .collect();
    [m[0], m[1], m[2], t[0], m[4], m[5], m[6], t[1], m[8], m[9], m[10], t[2], 0.0, 0.0, 0.0, 1.0]
}

/// Is `m` a rigid transform (orthonormal rotation, determinant 1, last row 0 0 0 1)? `m` must be 16 finite numbers.
pub fn is_rigid(m: &[f64], tol: f64) -> bool {
    if m.len() != 16 || !m.iter().all(|v| v.is_finite()) {
        return false;
    }
    if m[12].abs() > tol || m[13].abs() > tol || m[14].abs() > tol || (m[15] - 1.0).abs() > tol {
        return false;
    }
    let r = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    for a in 0..3 {
        for b in a..3 {
            let d = r[a][0] * r[b][0] + r[a][1] * r[b][1] + r[a][2] * r[b][2];
            if (d - if a == b { 1.0 } else { 0.0 }).abs() > tol {
                return false;
            }
        }
    }
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1]) - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    (det - 1.0).abs() <= tol
}

/// A rotation of `angle` radians about the (unit) axis, as a 4 x 4.
pub fn rotation4(axis: V3, angle: f64, centre: V3) -> M4 {
    let [x, y, z] = axis;
    let (c, s) = (angle.cos(), angle.sin());
    let k = 1.0 - c;
    let r = [
        c + x * x * k,
        x * y * k - z * s,
        x * z * k + y * s,
        y * x * k + z * s,
        c + y * y * k,
        y * z * k - x * s,
        z * x * k - y * s,
        z * y * k + x * s,
        c + z * z * k,
    ];
    let t: Vec<f64> = (0..3).map(|q| centre[q] - (r[q * 3] * centre[0] + r[q * 3 + 1] * centre[1] + r[q * 3 + 2] * centre[2])).collect();
    [r[0], r[1], r[2], t[0], r[3], r[4], r[5], t[1], r[6], r[7], r[8], t[2], 0.0, 0.0, 0.0, 1.0]
}

/// Rotation angle (degrees) and translation length of a rigid transform.
pub fn describe_m(m: &M4) -> (f64, f64) {
    let tr = m[0] + m[5] + m[10];
    (js::min(1.0, js::max(-1.0, (tr - 1.0) / 2.0)).acos() * 180.0 / std::f64::consts::PI, js::hypot3(m[3], m[7], m[11]))
}

// --------------------------------------------------------------------- symmetric eigenproblem (Jacobi, n <= 4)
/// Eigenvalues (descending) and eigenvectors (each as an array, same order) of a symmetric matrix.
pub fn eigen_sym(a0: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a0.len();
    let mut a: Vec<Vec<f64>> = a0.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..60 {
        let mut off = 0.0;
        for i in 0..n {
            for j in (i + 1)..n {
                off += a[i][j] * a[i][j];
            }
        }
        if off < 1e-300 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = sign(if truthy(th) { th } else { 1.0 }) / (th.abs() + (th * th + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for r in v.iter_mut() {
                    let (vkp, vkq) = (r[p], r[q]);
                    r[p] = c * vkp - s * vkq;
                    r[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|x, y| js_order(a[*y][*y] - a[*x][*x]));
    (order.iter().map(|i| a[*i][*i]).collect(), order.iter().map(|i| v.iter().map(|r| r[*i]).collect()).collect())
}

fn sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { x } else { x.signum() }
}
fn js_order(c: f64) -> std::cmp::Ordering {
    if c < 0.0 {
        std::cmp::Ordering::Less
    } else if c > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

// --------------------------------------------------------------------- the rigid fit from pairs
/// What `fitRigid` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub m: M4,
    pub rms: f64,
    pub residuals: Vec<f64>,
}

/// Horn's closed form: the rotation is the top eigenvector (a quaternion) of a 4 x 4 built from the cross-covariance.
/// Errors `few` (< 3 pairs) and `collinear`.
pub fn fit_rigid(src: &[V3], dst: &[V3]) -> Result<Fit, RegError> {
    let n = src.len().min(dst.len());
    if n < 3 {
        return Err(fail_n("few", n as f64));
    }
    let nf = n as f64;
    let (mut cs, mut cd) = ([0.0; 3], [0.0; 3]);
    for i in 0..n {
        for a in 0..3 {
            cs[a] += src[i][a] / nf;
            cd[a] += dst[i][a] / nf;
        }
    }
    let mut s_m = [[0.0; 3]; 3];
    let mut c_m = [[0.0; 3]; 3];
    for i in 0..n {
        let s = [src[i][0] - cs[0], src[i][1] - cs[1], src[i][2] - cs[2]];
        let d = [dst[i][0] - cd[0], dst[i][1] - cd[1], dst[i][2] - cd[2]];
        for a in 0..3 {
            for b in 0..3 {
                s_m[a][b] += s[a] * d[b];
                c_m[a][b] += s[a] * s[b];
            }
        }
    }
    let cv: Vec<Vec<f64>> = c_m.iter().map(|r| r.to_vec()).collect();
    let ev = eigen_sym(&cv).0;
    if !(ev[0] > 0.0) || ev[1] < 1e-9 * ev[0] {
        return Err(fail("collinear"));
    }
    let [sxx, sxy, sxz] = s_m[0];
    let [syx, syy, syz] = s_m[1];
    let [szx, szy, szz] = s_m[2];
    let nn = vec![
        vec![sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        vec![syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        vec![szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        vec![sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let q = eigen_sym(&nn).1;
    let (w, x, y, z) = (q[0][0], q[0][1], q[0][2], q[0][3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - w * z),
        2.0 * (x * z + w * y),
        2.0 * (x * y + w * z),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - w * x),
        2.0 * (x * z - w * y),
        2.0 * (y * z + w * x),
        1.0 - 2.0 * (x * x + y * y),
    ];
    let t: Vec<f64> = (0..3).map(|q| cd[q] - (r[q * 3] * cs[0] + r[q * 3 + 1] * cs[1] + r[q * 3 + 2] * cs[2])).collect();
    let m = [r[0], r[1], r[2], t[0], r[3], r[4], r[5], t[1], r[6], r[7], r[8], t[2], 0.0, 0.0, 0.0, 1.0];
    let mut residuals = Vec::with_capacity(n);
    let mut ss = 0.0;
    for i in 0..n {
        let p = apply4(&m, src[i]);
        let rr = js::hypot3(p[0] - dst[i][0], p[1] - dst[i][1], p[2] - dst[i][2]);
        residuals.push(rr);
        ss += rr * rr;
    }
    Ok(Fit { m, rms: (ss / nf).sqrt(), residuals })
}

// --------------------------------------------------------------------- a bucket grid: nearest and k nearest
/// Points (flat triples) in a dense grid of cells, sized so a cell holds about 6 points on average.
#[derive(Clone, Debug)]
pub struct Grid {
    pub pts: Vec<f64>,
    pub n: usize,
    pub lo: V3,
    pub hi: V3,
    pub diag: f64,
    pub cell: f64,
    pub dims: [usize; 3],
    start: Vec<usize>,
    order: Vec<usize>,
}

fn cell_idx(v: f64, lo: f64, cell: f64, dim: usize) -> usize {
    let f = ((v - lo) / cell).floor();
    let c = js::min(dim as f64 - 1.0, js::max(0.0, f));
    if c.is_nan() { 0 } else { c as usize }
}

impl Grid {
    /// The grid of `pts` (error `grid` when no cell size gives at most 4e6 cells).
    pub fn new(pts: &[f64]) -> Result<Grid, RegError> {
        let n = pts.len() / 3;
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in 0..n {
            for a in 0..3 {
                let v = pts[i * 3 + a];
                if v < lo[a] {
                    lo[a] = v;
                }
                if v > hi[a] {
                    hi[a] = v;
                }
            }
        }
        if n == 0 {
            lo = [0.0; 3];
            hi = [0.0; 3];
        }
        let ext: Vec<f64> = (0..3).map(|a| js::max(hi[a] - lo[a], 1e-9)).collect();
        let diag = js::hypot3(ext[0], ext[1], ext[2]);
        let mut cell = ((ext[0] * ext[1] * ext[2]) / js::max(1.0, n as f64 / 6.0)).cbrt();
        cell = js::max(cell, diag / 1500.0);
        for round in 0..12 {
            let dims: Vec<usize> = ext.iter().map(|e| js::max(1.0, (e / cell).ceil()) as usize).collect();
            let cells_f = dims[0] as f64 * dims[1] as f64 * dims[2] as f64;
            if cells_f > 4e6 {
                cell *= 1.4;
                continue;
            }
            let cells = dims[0] * dims[1] * dims[2];
            let idx = |x: f64, y: f64, z: f64| {
                (cell_idx(z, lo[2], cell, dims[2]) * dims[1] + cell_idx(y, lo[1], cell, dims[1])) * dims[0]
                    + cell_idx(x, lo[0], cell, dims[0])
            };
            let mut counts = vec![0usize; cells + 1];
            for i in 0..n {
                counts[idx(pts[i * 3], pts[i * 3 + 1], pts[i * 3 + 2]) + 1] += 1;
            }
            let used = counts.iter().skip(1).filter(|c| **c != 0).count();
            if n > 0 && used > 0 && (n as f64 / used as f64) < 4.0 && round < 11 {
                cell *= 1.4;
                continue;
            }
            for c in 0..cells {
                counts[c + 1] += counts[c];
            }
            let mut order = vec![0usize; n];
            let mut fill: Vec<usize> = counts[..cells].to_vec();
            for i in 0..n {
                let c = idx(pts[i * 3], pts[i * 3 + 1], pts[i * 3 + 2]);
                order[fill[c]] = i;
                fill[c] += 1;
            }
            return Ok(Grid { pts: pts.to_vec(), n, lo, hi, diag, cell, dims: [dims[0], dims[1], dims[2]], start: counts, order });
        }
        Err(fail("grid"))
    }

    fn cell_of(&self, v: f64, a: usize) -> usize {
        cell_idx(v, self.lo[a], self.cell, self.dims[a])
    }

    /// Visit every point in the cells at Chebyshev distance exactly `r` from the cell (cx, cy, cz).
    fn ring(&self, cx: usize, cy: usize, cz: usize, r: i64, f: &mut dyn FnMut(usize)) {
        let [nx, ny, nz] = self.dims.map(|d| d as i64);
        let (cx, cy, cz) = (cx as i64, cy as i64, cz as i64);
        for dz in -r..=r {
            let z = cz + dz;
            if z < 0 || z >= nz {
                continue;
            }
            for dy in -r..=r {
                let y = cy + dy;
                if y < 0 || y >= ny {
                    continue;
                }
                let edge = dz.abs() == r || dy.abs() == r;
                let step = if edge || r == 0 { 1 } else { 2 * r };
                let mut dx = -r;
                while dx <= r {
                    let x = cx + dx;
                    dx += step;
                    if x < 0 || x >= nx {
                        continue;
                    }
                    let c = ((z * ny + y) * nx + x) as usize;
                    for k in self.start[c]..self.start[c + 1] {
                        f(self.order[k]);
                    }
                }
            }
        }
    }

    /// Index of the point nearest (x, y, z) within `max_r`, else -1, and the distance found.
    pub fn nearest(&self, x: f64, y: f64, z: f64, max_r: f64) -> (i64, f64) {
        let (cx, cy, cz) = (self.cell_of(x, 0), self.cell_of(y, 1), self.cell_of(z, 2));
        let big = self.dims.iter().copied().max().unwrap_or(1) as f64;
        let rr = js::min((max_r / self.cell).ceil(), big);
        let rmax = if rr.is_nan() { 0 } else { rr as i64 };
        let (mut best, mut bd) = (-1i64, f64::INFINITY);
        let p = &self.pts;
        for r in 0..=rmax {
            self.ring(cx, cy, cz, r, &mut |i| {
                let (dx, dy, dz) = (p[i * 3] - x, p[i * 3 + 1] - y, p[i * 3 + 2] - z);
                let d = dx * dx + dy * dy + dz * dz;
                if d < bd {
                    bd = d;
                    best = i as i64;
                }
            });
            if best >= 0 && bd.sqrt() <= r as f64 * self.cell {
                break;
            }
        }
        let d = bd.sqrt();
        (if best >= 0 && d <= max_r { best } else { -1 }, d)
    }

    /// The `k` nearest points' indices (fewer when the grid has fewer), nearest first.
    pub fn knn(&self, x: f64, y: f64, z: f64, k: usize) -> Vec<usize> {
        let (cx, cy, cz) = (self.cell_of(x, 0), self.cell_of(y, 1), self.cell_of(z, 2));
        let rmax = self.dims.iter().copied().max().unwrap_or(1) as i64;
        let (mut bi, mut bd): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
        let p = &self.pts;
        for r in 0..=rmax {
            self.ring(cx, cy, cz, r, &mut |i| {
                let (dx, dy, dz) = (p[i * 3] - x, p[i * 3 + 1] - y, p[i * 3 + 2] - z);
                let d = dx * dx + dy * dy + dz * dz;
                if bi.len() == k && d >= bd[k - 1] {
                    return;
                }
                let mut at = bi.len();
                while at > 0 && bd[at - 1] > d {
                    at -= 1;
                }
                bi.insert(at, i);
                bd.insert(at, d);
                if bi.len() > k {
                    bi.pop();
                    bd.pop();
                }
            });
            if bi.len() == k && k > 0 && bd[k - 1].sqrt() <= r as f64 * self.cell {
                break;
            }
        }
        bi
    }
}

/// Surface normals (float32, as the JavaScript keeps them) and which points have one.
#[derive(Clone, Debug, PartialEq)]
pub struct Normals {
    pub normals: Vec<f32>,
    pub ok: Vec<u8>,
}

impl Normals {
    pub fn new(n: usize) -> Normals {
        Normals { normals: vec![0.0; n * 3], ok: vec![0; n] }
    }
}

/// Normals of points `from..to` by the smallest axis of their `k` nearest neighbours; left unset where the points are
/// too few (< 5) or lie on a line.
pub fn estimate_normals(grid: &Grid, k: usize, into: &mut Normals, from: usize, to: usize) {
    let p = &grid.pts;
    for i in from..to.min(grid.n) {
        let nb = grid.knn(p[i * 3], p[i * 3 + 1], p[i * 3 + 2], k);
        if nb.len() < 5 {
            continue;
        }
        let nbf = nb.len() as f64;
        let mut c = [0.0; 3];
        for j in &nb {
            for a in 0..3 {
                c[a] += p[j * 3 + a] / nbf;
            }
        }
        let mut cm = vec![vec![0.0; 3]; 3];
        for j in &nb {
            let d = [p[j * 3] - c[0], p[j * 3 + 1] - c[1], p[j * 3 + 2] - c[2]];
            for a in 0..3 {
                for b in 0..3 {
                    cm[a][b] += d[a] * d[b];
                }
            }
        }
        let (vals, vecs) = eigen_sym(&cm);
        if !(vals[0] > 0.0) || vals[1] < 1e-6 * vals[0] {
            continue;
        }
        let v = &vecs[2];
        into.normals[i * 3] = v[0] as f32;
        into.normals[i * 3 + 1] = v[1] as f32;
        into.normals[i * 3 + 2] = v[2] as f32;
        into.ok[i] = 1;
    }
}

/// `estimateNormals(grid, k)` over every point.
pub fn estimate_normals_all(grid: &Grid, k: usize) -> Normals {
    let mut n = Normals::new(grid.n);
    estimate_normals(grid, k, &mut n, 0, grid.n);
    n
}

/// Solve A x = b (n x n, Gaussian elimination with partial pivoting); `None` when singular.
fn solve_linear(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a.iter().enumerate().map(|(i, r)| r.iter().copied().chain([b[i]]).collect()).collect();
    for c in 0..n {
        let mut p = c;
        for r in (c + 1)..n {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        if m[p][c].abs() < 1e-300 {
            return None;
        }
        m.swap(c, p);
        for r in (c + 1)..n {
            let f = m[r][c] / m[c][c];
            for k in c..=n {
                let v = m[c][k];
                m[r][k] -= f * v;
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let mut s = m[r][n];
        for k in (r + 1)..n {
            s -= m[r][k] * x[k];
        }
        x[r] = s / m[r][r];
    }
    Some(x)
}

/// Every `stride`-th triple, so at most `max` points (`max` may be infinite).
pub fn decimate(pts: &[f64], max: f64) -> Vec<f64> {
    let n = (pts.len() / 3) as f64;
    if n <= max {
        return pts.to_vec();
    }
    let stride = n / max;
    let m = max.floor() as usize;
    let mut out = vec![0.0; m * 3];
    for k in 0..m {
        let i = (k as f64 * stride).floor() as usize;
        out[k * 3] = pts[i * 3];
        out[k * 3 + 1] = pts[i * 3 + 1];
        out[k * 3 + 2] = pts[i * 3 + 2];
    }
    out
}

/// `transformPts(pts, M)`.
pub fn transform_pts(pts: &[f64], m: &M4) -> Vec<f64> {
    let mut o = vec![0.0; pts.len()];
    let mut i = 0;
    while i + 2 < pts.len() {
        let (x, y, z) = (pts[i], pts[i + 1], pts[i + 2]);
        o[i] = m[0] * x + m[1] * y + m[2] * z + m[3];
        o[i + 1] = m[4] * x + m[5] * y + m[6] * z + m[7];
        o[i + 2] = m[8] * x + m[9] * y + m[10] * z + m[11];
        i += 3;
    }
    o
}

// --------------------------------------------------------------------- ICP
/// The options of `icpRun` (the JavaScript's defaults in `Default`).
#[derive(Clone, Debug)]
pub struct IcpOpts {
    /// `p2p`, `plane` or `both`.
    pub mode: String,
    pub p2p_iterations: f64,
    pub plane_iterations: f64,
    pub moving_points: f64,
    pub fixed_points: f64,
    /// `None`: 5% of the fixed scans' size.
    pub max_distance: Option<f64>,
    pub tolerance: f64,
}

impl Default for IcpOpts {
    fn default() -> Self {
        IcpOpts {
            mode: "both".into(),
            p2p_iterations: 20.0,
            plane_iterations: 20.0,
            moving_points: 20000.0,
            fixed_points: 60000.0,
            max_distance: None,
            tolerance: 1e-5,
        }
    }
}

/// One ICP step's record.
#[derive(Clone, Debug, PartialEq)]
pub struct Iteration {
    pub n: usize,
    pub phase: String,
    pub rms: f64,
    pub plane_rms: Option<f64>,
    pub matched: usize,
    pub of: usize,
}

/// What `icpRun` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct IcpRun {
    pub m: M4,
    pub iterations: Vec<Iteration>,
    pub converged: bool,
    pub stopped: bool,
    pub rms: Option<f64>,
    pub plane_rms: Option<f64>,
}

/// Iterative closest point of `moving` (local points) against `fixed` (local, in the registered frame) from `m0`
/// (local to registered, row-major). `abort` is Stop; `on_iteration` gets each step's record and the transform so far.
pub fn icp_run(
    moving: &[f64],
    fixed: &[f64],
    m0: &M4,
    o: &IcpOpts,
    abort: &dyn Fn() -> bool,
    on_iteration: &mut dyn FnMut(&Iteration, &M4),
) -> Result<IcpRun, RegError> {
    let mode = o.mode.as_str();
    let p2p_n = if mode == "plane" { 0.0 } else { o.p2p_iterations };
    let plane_n = if mode == "p2p" { 0.0 } else { o.plane_iterations };
    let src = decimate(moving, o.moving_points);
    let dst = decimate(fixed, o.fixed_points);
    if src.len() < 9 || dst.len() < 9 {
        return Err(fail("empty"));
    }
    let grid = Grid::new(&dst)?;
    let max_d0 = match o.max_distance {
        Some(d) if d > 0.0 => d,
        _ => 0.05 * grid.diag,
    };
    let tol = o.tolerance;
    let mut nrm: Option<Normals> = None;
    if plane_n != 0.0 {
        let mut nm = Normals::new(grid.n);
        let mut from = 0;
        while from < grid.n {
            if abort() {
                return Ok(IcpRun { m: *m0, iterations: vec![], converged: false, stopped: true, rms: None, plane_rms: None });
            }
            estimate_normals(&grid, 10, &mut nm, from, grid.n.min(from + 8000));
            from += 8000;
        }
        nrm = Some(nm);
    }
    let mut t = *m0;
    let mut its: Vec<Iteration> = Vec::new();
    let mut cut = max_d0;
    let (mut stopped, mut converged, mut n) = (false, false, 0usize);
    let n_src = src.len() / 3;
    for (phase, count) in [("p2p", p2p_n), ("plane", plane_n)] {
        let mut prev = f64::INFINITY;
        let mut settled = false;
        let mut it = 0.0;
        while it < count {
            it += 1.0;
            if abort() {
                stopped = true;
                break;
            }
            let (mut pp, mut qq, mut nn): (Vec<f64>, Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
            let (mut ss, mut sp, mut matched) = (0.0, 0.0, 0usize);
            for i in 0..n_src {
                let (x, y, z) = (src[i * 3], src[i * 3 + 1], src[i * 3 + 2]);
                let px = t[0] * x + t[1] * y + t[2] * z + t[3];
                let py = t[4] * x + t[5] * y + t[6] * z + t[7];
                let pz = t[8] * x + t[9] * y + t[10] * z + t[11];
                let (j, hd) = grid.nearest(px, py, pz, cut);
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if phase == "plane" && nrm.as_ref().is_none_or(|m| m.ok[j] == 0) {
                    continue;
                }
                matched += 1;
                ss += hd * hd;
                pp.extend([px, py, pz]);
                qq.extend([dst[j * 3], dst[j * 3 + 1], dst[j * 3 + 2]]);
                if let Some(nm) = &nrm {
                    let (nx, ny, nz) = (f64::from(nm.normals[j * 3]), f64::from(nm.normals[j * 3 + 1]), f64::from(nm.normals[j * 3 + 2]));
                    nn.extend([nx, ny, nz]);
                    let d = (px - dst[j * 3]) * nx + (py - dst[j * 3 + 1]) * ny + (pz - dst[j * 3 + 2]) * nz;
                    sp += d * d;
                }
            }
            if matched < 6 {
                return Err(fail_n("no_overlap", matched as f64));
            }
            let mf = matched as f64;
            let rms = (ss / mf).sqrt();
            let plane_rms = nrm.as_ref().map(|_| (sp / mf).sqrt());
            let d4: M4;
            if phase == "p2p" {
                let a: Vec<V3> = (0..matched).map(|k| [pp[k * 3], pp[k * 3 + 1], pp[k * 3 + 2]]).collect();
                let b: Vec<V3> = (0..matched).map(|k| [qq[k * 3], qq[k * 3 + 1], qq[k * 3 + 2]]).collect();
                d4 = fit_rigid(&a, &b).map_err(|_| fail("degenerate"))?.m;
            } else {
                let mut c = [0.0; 3];
                for k in 0..matched {
                    for a in 0..3 {
                        c[a] += pp[k * 3 + a] / mf;
                    }
                }
                let mut am = vec![vec![0.0; 6]; 6];
                let mut bb = [0.0; 6];
                for k in 0..matched {
                    let p = [pp[k * 3] - c[0], pp[k * 3 + 1] - c[1], pp[k * 3 + 2] - c[2]];
                    let nv = [nn[k * 3], nn[k * 3 + 1], nn[k * 3 + 2]];
                    let row = [p[1] * nv[2] - p[2] * nv[1], p[2] * nv[0] - p[0] * nv[2], p[0] * nv[1] - p[1] * nv[0], nv[0], nv[1], nv[2]];
                    let r =
                        (pp[k * 3] - qq[k * 3]) * nv[0] + (pp[k * 3 + 1] - qq[k * 3 + 1]) * nv[1] + (pp[k * 3 + 2] - qq[k * 3 + 2]) * nv[2];
                    for u in 0..6 {
                        for v in 0..6 {
                            am[u][v] += row[u] * row[v];
                        }
                        bb[u] -= row[u] * r;
                    }
                }
                let mut tr = 0.0;
                for (i, r) in am.iter().enumerate() {
                    tr += r[i];
                }
                for (u, r) in am.iter_mut().enumerate() {
                    r[u] += 1e-9 * tr / 6.0 + 1e-300;
                }
                let x = solve_linear(&am, &bb).filter(|x| x.iter().all(|v| v.is_finite())).ok_or_else(|| fail("degenerate"))?;
                let ang = js::hypot3(x[0], x[1], x[2]);
                let rm = if ang < 1e-15 { i4() } else { rotation4([x[0] / ang, x[1] / ang, x[2] / ang], ang, [0.0; 3]) };
                let mut d = rm;
                let rc = [
                    rm[0] * c[0] + rm[1] * c[1] + rm[2] * c[2],
                    rm[4] * c[0] + rm[5] * c[1] + rm[6] * c[2],
                    rm[8] * c[0] + rm[9] * c[1] + rm[10] * c[2],
                ];
                d[3] = c[0] - rc[0] + x[3];
                d[7] = c[1] - rc[1] + x[4];
                d[11] = c[2] - rc[2] + x[5];
                d4 = d;
            }
            t = mul4(&d4, &t);
            n += 1;
            let rec = Iteration { n, phase: phase.to_string(), rms, plane_rms, matched, of: n_src };
            its.push(rec.clone());
            on_iteration(&rec, &t);
            cut = js::min(max_d0, js::max(2.5 * rms, 1e-6 * grid.diag));
            let metric = if phase == "plane" { plane_rms.unwrap_or(f64::NAN) } else { rms };
            let done = (prev - metric).abs() <= tol * js::max(metric, 1e-12) || metric < 1e-12;
            prev = metric;
            if done {
                settled = true;
                break;
            }
        }
        if stopped {
            break;
        }
        if count != 0.0 && !count.is_nan() {
            converged = settled;
        }
    }
    let last = its.last();
    Ok(IcpRun { m: t, rms: last.map(|l| l.rms), plane_rms: last.and_then(|l| l.plane_rms), iterations: its, converged, stopped })
}

// --------------------------------------------------------------------- the session
/// The part of `loadCloud`'s result the session reads: the point count, float32 positions relative to `origin`.
#[derive(Clone, Debug, Default)]
pub struct ScanCloud {
    pub n: usize,
    pub pos: Vec<f32>,
    pub origin: V3,
}

/// A point of a scan and where it must land.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub p: V3,
    pub target: Option<V3>,
}

#[derive(Clone, Debug)]
pub struct Scan {
    pub name: String,
    pub size: f64,
    pub head: String,
    pub cloud: ScanCloud,
    pub m: M4,
    pub hist: Vec<(M4, String)>,
    pub pairs: Vec<Pair>,
    pub work: Vec<f64>,
}

/// One line of the session log.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub scan: usize,
    pub method: String,
    pub rms: Option<f64>,
    pub plane_rms: Option<f64>,
    pub pairs: Option<usize>,
    pub iterations: Option<usize>,
    pub stopped: Option<bool>,
    pub when: String,
}

/// What `solvePairs` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub m: M4,
    pub rms: f64,
    pub residuals: Vec<Option<f64>>,
    pub used: usize,
}

/// A scan of a checked project file.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectScan {
    pub name: String,
    pub size: f64,
    pub head: String,
    pub matrix: M4,
    pub pairs: Vec<Pair>,
}

/// A checked project.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub created: String,
    pub scans: Vec<ProjectScan>,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub scans: Vec<Scan>,
    pub work_points: f64,
    pub origin: Option<V3>,
    pub log: Vec<LogEntry>,
}

impl Default for Session {
    fn default() -> Self {
        Session::new(200000.0)
    }
}

fn pair_json(q: &Pair) -> Value {
    json!({ "p": q.p, "target": q.target })
}

impl Session {
    pub fn new(work_points: f64) -> Session {
        Session { scans: Vec::new(), work_points, origin: None, log: Vec::new() }
    }

    fn origin_or_zero(&self) -> V3 {
        self.origin.unwrap_or([0.0; 3])
    }

    pub fn add_scan(&mut self, name: &str, size: f64, head: &str, cloud: ScanCloud) -> Result<usize, RegError> {
        if self.scans.len() >= MAX_SCANS {
            return Err(fail("too_many_scans"));
        }
        if self.origin.is_none() {
            self.origin = Some(cloud.origin.map(js::round));
        }
        let o = self.origin_or_zero();
        let n = cloud.n as f64;
        let stride = js::max(1.0, (n / self.work_points).ceil());
        let m = ((n + stride - 1.0) / stride).floor() as usize;
        let mut work = vec![0.0; m * 3];
        for k in 0..m {
            let i = (k as f64 * stride) as usize;
            let g = |a: usize| f64::from(cloud.pos.get(i * 3 + a).copied().unwrap_or(f32::NAN));
            work[k * 3] = g(0) + cloud.origin[0] - o[0];
            work[k * 3 + 1] = g(1) + cloud.origin[1] - o[1];
            work[k * 3 + 2] = g(2) + cloud.origin[2] - o[2];
        }
        self.scans.push(Scan {
            name: name.to_string(),
            size,
            head: head.to_string(),
            cloud,
            m: i4(),
            hist: Vec::new(),
            pairs: Vec::new(),
            work,
        });
        Ok(self.scans.len() - 1)
    }

    pub fn remove_scan(&mut self, i: usize) {
        if i < self.scans.len() {
            self.scans.remove(i);
        }
    }

    pub fn matrix(&self, i: usize) -> Option<M4> {
        self.scans.get(i).map(|s| s.m)
    }

    /// The transform in the working (origin-shifted) frame.
    pub fn local(&self, i: usize) -> Option<M4> {
        Some(shift_m(&self.scans.get(i)?.m, self.origin_or_zero(), false))
    }

    pub fn set_matrix(&mut self, i: usize, m: &M4, label: &str) -> Result<(), RegError> {
        if !is_rigid(m, 1e-6) {
            return Err(fail("bad_matrix"));
        }
        let s = self.scans.get_mut(i).ok_or_else(|| fail("no_scan"))?;
        s.hist.push((s.m, label.to_string()));
        if s.hist.len() > MAX_HISTORY {
            s.hist.remove(0);
        }
        s.m = *m;
        Ok(())
    }

    pub fn undo(&mut self, i: usize) -> bool {
        let Some(s) = self.scans.get_mut(i) else { return false };
        match s.hist.pop() {
            Some(h) => {
                s.m = h.0;
                true
            }
            None => false,
        }
    }

    pub fn reset(&mut self, i: usize) -> Result<(), RegError> {
        self.set_matrix(i, &i4(), "reset")
    }

    /// Scan `i`'s decimated points in the registered frame, working coordinates.
    pub fn world(&self, i: usize, max: f64) -> Vec<f64> {
        match (self.scans.get(i), self.local(i)) {
            (Some(s), Some(l)) => transform_pts(&decimate(&s.work, max), &l),
            _ => Vec::new(),
        }
    }

    /// Absolute coordinates of a registered point of scan `i`.
    pub fn world_abs(&self, i: usize, p: V3) -> Option<V3> {
        Some(apply4(&self.scans.get(i)?.m, p))
    }

    pub fn add_pair(&mut self, i: usize, p: V3, target: Option<V3>) -> Result<usize, RegError> {
        let s = self.scans.get_mut(i).ok_or_else(|| fail("no_scan"))?;
        if s.pairs.len() >= MAX_PAIRS {
            return Err(fail("too_many_pairs"));
        }
        s.pairs.push(Pair { p, target });
        Ok(s.pairs.len() - 1)
    }

    pub fn set_target(&mut self, i: usize, k: usize, target: Option<V3>) {
        if let Some(q) = self.scans.get_mut(i).and_then(|s| s.pairs.get_mut(k)) {
            q.target = target;
        }
    }

    pub fn remove_pair(&mut self, i: usize, k: usize) {
        if let Some(s) = self.scans.get_mut(i) {
            if k < s.pairs.len() {
                s.pairs.remove(k);
            }
        }
    }

    pub fn pairs(&self, i: usize) -> Vec<Pair> {
        self.scans.get(i).map(|s| s.pairs.clone()).unwrap_or_default()
    }

    /// Residuals of the pairs under the scan's present transform (`None` for a pair without a target).
    pub fn pair_residuals(&self, i: usize) -> Vec<Option<f64>> {
        let Some(s) = self.scans.get(i) else { return Vec::new() };
        s.pairs
            .iter()
            .map(|q| {
                q.target.map(|t| {
                    let a = apply4(&s.m, q.p);
                    js::hypot3(a[0] - t[0], a[1] - t[1], a[2] - t[2])
                })
            })
            .collect()
    }

    /// Place scan `i` from its pairs that have a target.
    pub fn solve_pairs(&mut self, i: usize, now: &str) -> Result<Solved, RegError> {
        let s = self.scans.get(i).ok_or_else(|| fail("no_scan"))?;
        let idx: Vec<usize> =
            s.pairs.iter().enumerate().filter(|(_, q)| q.target.is_some_and(|t| t.iter().all(|v| v.is_finite()))).map(|(k, _)| k).collect();
        let src: Vec<V3> = idx.iter().map(|k| s.pairs[*k].p).collect();
        let dst: Vec<V3> = idx.iter().map(|k| s.pairs[*k].target.unwrap_or([f64::NAN; 3])).collect();
        let total = s.pairs.len();
        let r = fit_rigid(&src, &dst)?;
        self.set_matrix(i, &r.m, "pairs")?;
        let mut residuals = vec![None; total];
        for (j, k) in idx.iter().enumerate() {
            residuals[*k] = Some(r.residuals[j]);
        }
        self.log.push(LogEntry {
            scan: i,
            method: "pairs".into(),
            rms: Some(r.rms),
            plane_rms: None,
            pairs: Some(idx.len()),
            iterations: None,
            stopped: None,
            when: now.to_string(),
        });
        Ok(Solved { m: r.m, rms: r.rms, residuals, used: idx.len() })
    }

    /// Refine scan `i` against the scans in `against`. Never changes a point.
    pub fn icp(
        &mut self,
        i: usize,
        against: &[usize],
        opts: &IcpOpts,
        now: &str,
        abort: &dyn Fn() -> bool,
        on_iteration: &mut dyn FnMut(&Iteration, &M4),
    ) -> Result<IcpRun, RegError> {
        if against.is_empty() || against.contains(&i) || i >= self.scans.len() {
            return Err(fail("no_reference"));
        }
        let mut all: Vec<f64> = Vec::new();
        for j in against {
            all.extend(self.world(*j, f64::INFINITY));
        }
        let origin = self.origin_or_zero();
        let local = self.local(i).ok_or_else(|| fail("no_scan"))?;
        let work = self.scans[i].work.clone();
        let s = &mut self.scans[i];
        s.hist.push((s.m, "icp".to_string()));
        if s.hist.len() > MAX_HISTORY {
            s.hist.remove(0);
        }
        let before = s.m;
        let mut live = s.m;
        let run = icp_run(&work, &all, &local, opts, abort, &mut |r, m| {
            live = shift_m(m, origin, true);
            on_iteration(r, &live);
        });
        let fail_back = |s: &mut Scan, e: RegError| {
            s.m = before;
            s.hist.pop();
            e
        };
        match run {
            Err(e) => Err(fail_back(&mut self.scans[i], e)),
            Ok(run) => {
                let fin = shift_m(&run.m, origin, true);
                self.scans[i].m = fin;
                if !is_rigid(&fin, 1e-6) {
                    return Err(fail_back(&mut self.scans[i], fail("degenerate")));
                }
                self.log.push(LogEntry {
                    scan: i,
                    method: format!("icp-{}", opts.mode),
                    rms: run.rms,
                    plane_rms: run.plane_rms,
                    pairs: None,
                    iterations: Some(run.iterations.len()),
                    stopped: Some(run.stopped),
                    when: now.to_string(),
                });
                Ok(IcpRun { m: fin, ..run })
            }
        }
    }

    /// What `scan-export.js` writes: name, cloud and transform of each scan.
    pub fn registered(&self) -> Vec<(&str, &ScanCloud, M4)> {
        self.scans.iter().map(|s| (s.name.as_str(), &s.cloud, s.m)).collect()
    }

    // ---- the project file
    pub fn to_project(&self, now: &str) -> Value {
        let skip = self.log.len().saturating_sub(200);
        json!({
            "format": PROJECT_FORMAT, "version": 1, "created": now,
            "scans": self.scans.iter().map(|s| json!({
                "file": { "name": s.name, "size": s.size, "head": s.head }, "matrix": s.m,
                "pairs": s.pairs.iter().map(pair_json).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "log": self.log.iter().skip(skip).map(|l| json!({
                "scan": l.scan, "method": l.method, "rms": l.rms, "planeRms": l.plane_rms, "pairs": l.pairs,
                "iterations": l.iterations, "stopped": l.stopped, "when": l.when })).collect::<Vec<_>>() })
    }

    /// Check a project file read from outside: a trimmed copy, or code `project` with the reason (`why`).
    pub fn check_project(obj: &Value) -> Result<Project, RegError> {
        let bad = |why: &str| RegError { code: "project".into(), n: None, why: Some(why.to_string()) };
        let o = obj.as_object().filter(|o| o.get("format").and_then(Value::as_str) == Some(PROJECT_FORMAT)).ok_or_else(|| bad("format"))?;
        if o.get("version").and_then(Value::as_f64) != Some(1.0) {
            return Err(bad("version"));
        }
        let scans_v = match o.get("scans") {
            Some(Value::Array(a)) if !a.is_empty() && a.len() <= MAX_SCANS => a,
            _ => return Err(bad("scans")),
        };
        let v3 = |a: Option<&Value>| -> Option<V3> {
            let a = a?.as_array()?;
            if a.len() != 3 {
                return None;
            }
            let f = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
            Some([f(0)?, f(1)?, f(2)?])
        };
        let mut scans = Vec::new();
        for s in scans_v {
            let f = s.get("file");
            let name = f.and_then(|f| f.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty() && js::len16(n) <= 260);
            let size = f.and_then(|f| f.get("size")).and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= 0.0);
            let (Some(name), Some(size)) = (name, size) else { return Err(bad("file")) };
            let matrix: Option<Vec<f64>> =
                s.get("matrix").and_then(Value::as_array).and_then(|a| a.iter().map(|x| x.as_f64().filter(|v| v.is_finite())).collect());
            let matrix = matrix.filter(|m| is_rigid(m, 1e-5)).ok_or_else(|| bad("matrix"))?;
            let pairs_v: &[Value] = match s.get("pairs") {
                Some(Value::Array(a)) => a,
                _ => &[],
            };
            if pairs_v.len() > MAX_PAIRS {
                return Err(bad("pairs"));
            }
            let pairs = pairs_v
                .iter()
                .filter_map(|q| {
                    let p = v3(q.get("p"))?;
                    match q.get("target") {
                        Some(Value::Null) => Some(Pair { p, target: None }),
                        t => v3(t).map(|t| Pair { p, target: Some(t) }),
                    }
                })
                .collect();
            let mut m = [0.0; 16];
            m.copy_from_slice(&matrix);
            let head = f.and_then(|f| f.get("head")).and_then(Value::as_str).map(|h| js::slice16(h, 64)).unwrap_or_default();
            scans.push(ProjectScan { name: name.to_string(), size, head, matrix: m, pairs });
        }
        let created = o.get("created").and_then(Value::as_str).map(|c| js::slice16(c, 40)).unwrap_or_default();
        Ok(Project { created, scans })
    }

    /// Put a checked project's transforms and pairs on the scans already added (matched by name and size, the head hash
    /// when both have one): the project scan indices matched and missing (`bad_matrix` if a matrix is refused).
    pub fn apply_project(&mut self, project: &Project) -> Result<(Vec<usize>, Vec<usize>), RegError> {
        let (mut matched, mut missing) = (Vec::new(), Vec::new());
        let mut used: Vec<usize> = Vec::new();
        for (k, ps) in project.scans.iter().enumerate() {
            let found = self.scans.iter().enumerate().position(|(j, s)| {
                !used.contains(&j)
                    && s.name == ps.name
                    && (!truthy(s.size) || !truthy(ps.size) || s.size == ps.size)
                    && (s.head.is_empty() || ps.head.is_empty() || s.head == ps.head)
            });
            let Some(i) = found else {
                missing.push(k);
                continue;
            };
            used.push(i);
            // a checked project's matrix is rigid to 1e-5: `set_matrix` (1e-6) can still refuse it, as the JavaScript's does
            self.set_matrix(i, &ps.matrix, "project")?;
            self.scans[i].pairs = ps.pairs.clone();
            matched.push(k);
        }
        Ok((matched, missing))
    }
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
