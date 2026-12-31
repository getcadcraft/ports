//! magnet.js (0.17.0): 2-D magnetostatics with permanent magnets and saturating steel (SG.7+). DOM-free; SI units (m, A, T, Wb/m, J/m per
//! metre of depth). Currents along z, A = A_z(x, y), B = (∂A/∂y, −∂A/∂x), H = ν(|B|²)·(B − Br). Linear triangles (one B per element),
//! Newton–Raphson with the exact tangent, the linear systems by a banded Cholesky factorisation (nodes in the mesh's own order).
//! Materials: `linear(μr)`, `brauer(k1, k2, k3)` and `table(points)` (a measured B–H curve, a monotone cubic, extended linearly past the last
//! at the vacuum slope). Forces and torque: the Maxwell stress tensor round the boundary of a set of elements (`maxwell`).
//!
//! The order of every sum is the JS's (the edges of `maxwell` are met in the order the elements first name them), so the figures agree to the
//! last digits. Differences: a grid axis whose step never reaches its end (a step of 0 or one that points away) ends the JS in a loop that does
//! not stop; here `graded_axis` / `graded_zone` answer an error after 10 000 000 lines. A region with no material is the JS's TypeError (its
//! message is kept). A fixed node outside the mesh is an error (the JS writes past the typed array and goes on).

use std::collections::HashMap;
use std::rc::Rc;

/// `MU0`.
pub const MU0: f64 = 4e-7 * std::f64::consts::PI;
const AXIS_LIMIT: usize = 10_000_000;
const NO_MATERIAL: &str = "Cannot read properties of undefined (reading 'nu')";

/// A tensor-product triangle mesh: nodes (x, y per node), tris (three node numbers per triangle), nx, ny.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub nodes: Vec<f64>,
    pub tris: Vec<usize>,
    pub nx: usize,
    pub ny: usize,
}

/// `gridMesh(xs, ys)`: from grid lines (each strictly increasing).
pub fn grid_mesh(xs: &[f64], ys: &[f64]) -> Mesh {
    let (nx, ny) = (xs.len(), ys.len());
    let mut nodes = vec![0.0; 2 * nx * ny];
    for (j, y) in ys.iter().enumerate() {
        for (i, x) in xs.iter().enumerate() {
            nodes[2 * (i + nx * j)] = *x;
            nodes[2 * (i + nx * j) + 1] = *y;
        }
    }
    let mut tris = Vec::new();
    for j in 0..ny.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            let a = i + nx * j;
            let (b, c) = (a + 1, a + nx);
            let d = c + 1;
            if (i + j) % 2 == 0 {
                tris.extend([a, b, d, a, d, c]);
            } else {
                tris.extend([a, b, c, b, d, c]);
            }
        }
    }
    Mesh { nodes, tris, nx, ny }
}

/// A `Set` of numbers in insertion order.
fn push_unique(v: &mut Vec<f64>, x: f64) {
    if !v.iter().any(|y| *y == x || (x.is_nan() && y.is_nan())) {
        v.push(x);
    }
}
fn sorted_filtered(mut pts: Vec<f64>, min_gap: impl Fn(f64) -> bool) -> Vec<f64> {
    pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for (i, v) in pts.iter().enumerate() {
        if i == 0 || min_gap(*v - pts[i - 1]) {
            out.push(*v);
        }
    }
    out
}

/// `gradedAxis(lo, hi, focus, h0, grow, hMax)`: grid lines from lo to hi with spacing h0 at `focus` growing by `grow` per cell away from it.
pub fn graded_axis(lo: f64, hi: f64, focus: f64, h0: f64, grow: f64, h_max: f64) -> Result<Vec<f64>, String> {
    let mut pts = vec![focus];
    for dir in [1.0, -1.0] {
        let (mut x, mut h) = (focus, h0);
        loop {
            x += dir * h;
            if if dir > 0.0 { x >= hi } else { x <= lo } {
                break;
            }
            push_unique(&mut pts, x);
            h = js_min(h_max, h * grow);
            if pts.len() > AXIS_LIMIT {
                return Err("the grid axis does not reach its end".to_string());
            }
        }
    }
    push_unique(&mut pts, lo);
    push_unique(&mut pts, hi);
    Ok(sorted_filtered(pts, |d| d > 1e-12))
}
/// `gradedZone(lo, hi, z0, z1, h0, grow, hMax)`: spacing h0 inside [z0, z1] (nodes on both ends), growing outside it up to hMax.
pub fn graded_zone(lo: f64, hi: f64, z0: f64, z1: f64, h0: f64, grow: f64, h_max: f64) -> Result<Vec<f64>, String> {
    let mut pts: Vec<f64> = Vec::new();
    let nz = crate::js::max(1.0, ((z1 - z0) / h0).round_ties_up());
    let mut i = 0.0;
    while i <= nz {
        push_unique(&mut pts, z0 + (z1 - z0) * i / nz);
        i += 1.0;
        if pts.len() > AXIS_LIMIT {
            return Err("the grid axis does not reach its end".to_string());
        }
    }
    for (x0, dir) in [(z1, 1.0), (z0, -1.0)] {
        let (mut x, mut h) = (x0, h0);
        loop {
            x += dir * h;
            if if dir > 0.0 { x >= hi } else { x <= lo } {
                break;
            }
            push_unique(&mut pts, x);
            h = js_min(h_max, h * grow);
            if pts.len() > AXIS_LIMIT {
                return Err("the grid axis does not reach its end".to_string());
            }
        }
    }
    push_unique(&mut pts, lo);
    push_unique(&mut pts, hi);
    Ok(sorted_filtered(pts, |d| d > 1e-9 * (hi - lo)))
}
fn js_min(a: f64, b: f64) -> f64 {
    crate::js::min(a, b)
}
/// `Math.round` (half up).
trait RoundUp {
    fn round_ties_up(self) -> f64;
}
impl RoundUp for f64 {
    fn round_ties_up(self) -> f64 {
        (self + 0.5).floor()
    }
}

// ---------------------------------------------------------------------------------------------------- materials

/// A material: ν(|B|²) and dν/d|B|² (the B–H table also keeps `H(B)`, `mu0` and `nu0`).
#[derive(Clone)]
pub struct Material {
    pub nu: Rc<dyn Fn(f64) -> f64>,
    pub dnu: Rc<dyn Fn(f64) -> f64>,
    pub mur: Option<f64>,
    pub h_of_b: Option<Rc<dyn Fn(f64) -> f64>>,
    pub mu0: Option<f64>,
    pub nu0: Option<f64>,
}
impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Material(mur {:?})", self.mur)
    }
}
/// `linear(mur)`.
pub fn linear(mur: f64) -> Material {
    Material { nu: Rc::new(move |_| 1.0 / (MU0 * mur)), dnu: Rc::new(|_| 0.0), mur: Some(mur), h_of_b: None, mu0: None, nu0: None }
}
/// `brauer({ k1, k2, k3 })`: ν = k1·exp(k2·B²) + k3.
pub fn brauer(k1: f64, k2: f64, k3: f64) -> Material {
    Material {
        nu: Rc::new(move |b2| k1 * (k2 * b2).exp() + k3),
        dnu: Rc::new(move |b2| k1 * k2 * (k2 * b2).exp()),
        mur: None,
        h_of_b: None,
        mu0: None,
        nu0: None,
    }
}
/// `table(points)`: a measured curve [[B (T), H (A/m)], …] with B and H rising; ν(B²) = H(B)/B through a monotone cubic (Fritsch–Carlson).
pub fn table(points: &[[f64; 2]]) -> Result<Material, String> {
    let mut p: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    p.extend(points.iter().filter(|q| q[0] > 0.0));
    p.sort_by(|a, b| (a[0] - b[0]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    for i in 1..p.len() {
        if !(p[i][0] > p[i - 1][0] && p[i][1] > p[i - 1][1]) {
            return Err("B–H table: B and H must both rise".to_string());
        }
    }
    let n = p.len();
    if n < 2 {
        return Err("Cannot read properties of undefined (reading '1')".to_string());
    }
    let (mut dx, mut sl) = (Vec::new(), Vec::new());
    for i in 0..n - 1 {
        dx.push(p[i + 1][0] - p[i][0]);
        sl.push((p[i + 1][1] - p[i][1]) / dx[i]);
    }
    let mut m = vec![0.0; n];
    m[0] = sl[0];
    m[n - 1] = sl[n - 2];
    for i in 1..n - 1 {
        m[i] = if sl[i - 1] * sl[i] <= 0.0 { 0.0 } else { 2.0 * sl[i - 1] * sl[i] / (sl[i - 1] + sl[i]) };
    }
    for i in 0..n - 1 {
        if sl[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[i] / sl[i], m[i + 1] / sl[i]);
        let s = a * a + b * b;
        if s > 9.0 {
            let t = 3.0 / s.sqrt();
            m[i] = t * a * sl[i];
            m[i + 1] = t * b * sl[i];
        }
    }
    let (bs, hs) = (p[n - 1][0], p[n - 1][1]);
    let nu0 = p[1][1] / p[1][0];
    let sl0 = sl[0];
    // H(B) and dH/dB
    let hb = move |b: f64| -> (f64, f64) {
        if b >= bs {
            return (hs + (b - bs) / MU0, 1.0 / MU0);
        }
        let (mut lo, mut hi) = (0i64, i64::try_from(n).unwrap_or(2) - 2);
        let at = |k: i64| usize::try_from(k).ok().and_then(|k| p.get(k as usize)).map_or(f64::NAN, |q| q[0]);
        while lo < hi {
            let mid = (lo + hi + 1) >> 1;
            if at(mid) <= b {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let lo = usize::try_from(lo).unwrap_or(0);
        let h = dx[lo];
        let t = (b - p[lo][0]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let val = h00 * p[lo][1] + h10 * h * m[lo] + h01 * p[lo + 1][1] + h11 * h * m[lo + 1];
        let d = ((6.0 * t2 - 6.0 * t) * p[lo][1]
            + (3.0 * t2 - 4.0 * t + 1.0) * h * m[lo]
            + (-6.0 * t2 + 6.0 * t) * p[lo + 1][1]
            + (3.0 * t2 - 2.0 * t) * h * m[lo + 1])
            / h;
        (val, d)
    };
    let hb = Rc::new(hb);
    let (h1, h2, h3) = (hb.clone(), hb.clone(), hb);
    Ok(Material {
        nu: Rc::new(move |b2| {
            let b = b2.sqrt();
            if b < 1e-9 { sl0 } else { h1(b).0 / b }
        }),
        dnu: Rc::new(move |b2| {
            let b = b2.sqrt();
            if b < 1e-9 {
                return 0.0;
            }
            let (h, d) = h2(b);
            (d / b - h / (b * b)) / (2.0 * b)
        }),
        mur: None,
        h_of_b: Some(Rc::new(move |b| h3(b).0)),
        mu0: Some(MU0),
        nu0: Some(nu0),
    })
}

// ---------------------------------------------------------------------------------------------------- banded Cholesky

/// `bandSolve(K, n, bw, rhs)`: `k` is the lower band (`k[i*w + (j − i + bw)]`), factored in place.
pub fn band_solve(k: &mut [f64], n: usize, bw: usize, rhs: &[f64]) -> Result<Vec<f64>, String> {
    let w = bw + 1;
    let ix = |i: usize, j: usize| i * w + j + bw - i; // j >= i - bw
    for i in 0..n {
        let j0 = i.saturating_sub(bw);
        for j in j0..=i {
            let mut s = k[ix(i, j)];
            for kk in j0.max(j.saturating_sub(bw))..j {
                s -= k[ix(i, kk)] * k[ix(j, kk)];
            }
            if i == j {
                if !(s > 0.0) {
                    return Err("magnetostatic matrix is not positive definite (is some node left floating? fix A on the outer boundary)"
                        .to_string());
                }
                k[i * w + bw] = s.sqrt();
            } else {
                k[ix(i, j)] = s / k[j * w + bw];
            }
        }
    }
    let mut y: Vec<f64> = rhs.to_vec();
    for i in 0..n {
        let mut s = y[i];
        for kk in i.saturating_sub(bw)..i {
            s -= k[ix(i, kk)] * y[kk];
        }
        y[i] = s / k[i * w + bw];
    }
    for i in (0..n).rev() {
        let mut s = y[i];
        for kk in i + 1..=(n - 1).min(i + bw) {
            s -= k[ix(kk, i)] * y[kk];
        }
        y[i] = s / k[i * w + bw];
    }
    Ok(y)
}

// ---------------------------------------------------------------------------------------------------- the solver

/// The answer of `elementGeometry`: area and the gradient vectors of the three shape functions, and the centroids.
#[derive(Clone, Debug, Default)]
pub struct Geom {
    pub area: Vec<f64>,
    pub gx: Vec<f64>,
    pub gy: Vec<f64>,
    pub cx: Vec<f64>,
    pub cy: Vec<f64>,
}
/// `elementGeometry(mesh)`.
pub fn element_geometry(mesh: &Mesh) -> Geom {
    let m = mesh.tris.len() / 3;
    let mut g = Geom { area: vec![0.0; m], gx: vec![0.0; 3 * m], gy: vec![0.0; 3 * m], cx: vec![0.0; m], cy: vec![0.0; m] };
    let xs = &mesh.nodes;
    for e in 0..m {
        let (a, b, c) = (mesh.tris[3 * e], mesh.tris[3 * e + 1], mesh.tris[3 * e + 2]);
        let x = [xs[2 * a], xs[2 * b], xs[2 * c]];
        let y = [xs[2 * a + 1], xs[2 * b + 1], xs[2 * c + 1]];
        let d = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
        g.area[e] = d.abs() / 2.0;
        g.cx[e] = (x[0] + x[1] + x[2]) / 3.0;
        g.cy[e] = (y[0] + y[1] + y[2]) / 3.0;
        let b_i = [y[1] - y[2], y[2] - y[0], y[0] - y[1]];
        let c_i = [x[2] - x[1], x[0] - x[2], x[1] - x[0]];
        for i in 0..3 {
            g.gx[3 * e + i] = b_i[i] / d;
            g.gy[3 * e + i] = c_i[i] / d;
        }
    }
    g
}

/// How the elements get their region number.
pub enum Region<'a> {
    /// `region: (cx, cy) → id`.
    Fn(&'a dyn Fn(f64, f64) -> i32),
    /// An `Int32Array`, one per element.
    Ids(Vec<i32>),
}
/// The `spec` of `solveMagnetostatic`.
pub struct Spec<'a> {
    pub region: Region<'a>,
    pub materials: HashMap<i32, Material>,
    pub current: HashMap<i32, f64>,
    pub br: HashMap<i32, [f64; 2]>,
    /// `None`: every node on the mesh's outer boundary is fixed at 0.
    pub fixed: Option<Vec<(usize, f64)>>,
    /// 0 reads as the default (1e-9), as `spec.tol || 1e-9`.
    pub tol: f64,
    /// 0 reads as the default (40).
    pub max_iter: usize,
}
/// The answer of `solveMagnetostatic`.
#[derive(Clone, Debug)]
pub struct Solution {
    pub a: Vec<f64>,
    pub bx: Vec<f64>,
    pub by: Vec<f64>,
    pub bmag: Vec<f64>,
    pub energy: f64,
    pub iterations: usize,
    pub change: f64,
    pub geom: Geom,
    pub region: Vec<i32>,
    pub converged: bool,
}

fn nrm(v: &[f64]) -> f64 {
    let mut q = 0.0;
    for x in v {
        q += x * x;
    }
    q.sqrt()
}

/// `solveMagnetostatic(mesh, spec)`: solve. The unknown A is zero at the fixed nodes; the load is the currents and the magnets.
pub fn solve_magnetostatic(mesh: &Mesh, spec: &Spec) -> Result<Solution, String> {
    let n = mesh.nodes.len() / 2;
    let m = mesh.tris.len() / 3;
    let g = element_geometry(mesh);
    let region: Vec<i32> = match &spec.region {
        Region::Ids(v) => v.clone(),
        Region::Fn(f) => (0..m).map(|e| f(g.cx[e], g.cy[e])).collect(),
    };
    let mats = &spec.materials;
    let mut fixed: Vec<(usize, f64)> = Vec::new();
    match &spec.fixed {
        Some(list) => {
            for (k, v) in list {
                if *k >= n {
                    return Err(format!("fixed node {k} is not in the mesh"));
                }
                match fixed.iter_mut().find(|(i, _)| i == k) {
                    Some(e) => e.1 = *v,
                    None => fixed.push((*k, *v)),
                }
            }
        }
        None => {
            let (mut xl, mut xh, mut yl, mut yh) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for i in 0..n {
                xl = js_min(xl, mesh.nodes[2 * i]);
                xh = crate::js::max(xh, mesh.nodes[2 * i]);
                yl = js_min(yl, mesh.nodes[2 * i + 1]);
                yh = crate::js::max(yh, mesh.nodes[2 * i + 1]);
            }
            let (tx, ty) = (1e-9 * (xh - xl), 1e-9 * (yh - yl));
            for i in 0..n {
                let (x, y) = (mesh.nodes[2 * i], mesh.nodes[2 * i + 1]);
                if x - xl < tx || xh - x < tx || y - yl < ty || yh - y < ty {
                    fixed.push((i, 0.0));
                }
            }
        }
    }
    let mut bw = 0usize;
    for e in 0..m {
        let (a, b, c) = (mesh.tris[3 * e], mesh.tris[3 * e + 1], mesh.tris[3 * e + 2]);
        bw = bw.max(a.abs_diff(b)).max(b.abs_diff(c)).max(a.abs_diff(c));
    }
    let w = bw + 1;
    let mut a = vec![0.0; n];
    for (i, v) in &fixed {
        a[*i] = *v;
    }
    let nonlinear = mats.values().any(|q| (q.nu)(0.5) != (q.nu)(0.0));
    let mat_of = |r: i32| mats.get(&r).ok_or_else(|| NO_MATERIAL.to_string());
    let mut load = vec![0.0; n];
    for e in 0..m {
        let r = region[e];
        let j = spec.current.get(&r).copied().unwrap_or(0.0);
        let br = spec.br.get(&r);
        for i in 0..3 {
            let mut f = j * g.area[e] / 3.0;
            if let Some(br) = br {
                let nu = (mat_of(r)?.nu)(0.0);
                f += nu * (br[0] * g.gy[3 * e + i] - br[1] * g.gx[3 * e + i]) * g.area[e];
            }
            load[mesh.tris[3 * e + i]] += f;
        }
    }
    // the residual load − ∫ν∇A·∇N (zero at the fixed nodes) and, when asked, the tangent in band storage
    let assemble = |av: &[f64], want_k: bool| -> Result<(Vec<f64>, Vec<f64>), String> {
        let mut kk = if want_k { vec![0.0; n * w] } else { Vec::new() };
        let mut r = load.clone();
        for e in 0..m {
            let mat = mat_of(region[e])?;
            let nd = [mesh.tris[3 * e], mesh.tris[3 * e + 1], mesh.tris[3 * e + 2]];
            let ar = g.area[e];
            let (mut ax, mut ay) = (0.0, 0.0);
            for i in 0..3 {
                ax += g.gx[3 * e + i] * av[nd[i]];
                ay += g.gy[3 * e + i] * av[nd[i]];
            }
            let b2 = ax * ax + ay * ay;
            let nu = (mat.nu)(b2);
            let dnu = if want_k && nonlinear { (mat.dnu)(b2) } else { 0.0 };
            for i in 0..3 {
                let (gix, giy) = (g.gx[3 * e + i], g.gy[3 * e + i]);
                r[nd[i]] -= nu * ar * (gix * ax + giy * ay);
                if !want_k {
                    continue;
                }
                for k in 0..3 {
                    if nd[k] > nd[i] {
                        continue;
                    }
                    let (gkx, gky) = (g.gx[3 * e + k], g.gy[3 * e + k]);
                    kk[nd[i] * w + nd[k] + bw - nd[i]] +=
                        ar * (nu * (gix * gkx + giy * gky) + 2.0 * dnu * (gix * ax + giy * ay) * (gkx * ax + gky * ay));
                }
            }
        }
        for (f, _) in &fixed {
            let f = *f;
            r[f] = 0.0;
            if !want_k {
                continue;
            }
            for j in f.saturating_sub(bw)..=(n - 1).min(f + bw) {
                if j == f {
                    continue;
                }
                let (hi, lo) = (f.max(j), f.min(j));
                kk[hi * w + lo + bw - hi] = 0.0;
            }
            kk[f * w + bw] = 1.0;
        }
        Ok((r, kk))
    };
    let (mut it, mut change) = (0usize, f64::INFINITY);
    let (mut cur_r, mut cur_k) = assemble(&a, true)?;
    let mut rn = nrm(&cur_r);
    let max_iter = if spec.max_iter == 0 { 40 } else { spec.max_iter };
    let tol = if spec.tol == 0.0 || spec.tol.is_nan() { 1e-9 } else { spec.tol };
    let load_norm = {
        let l = nrm(&load);
        if l == 0.0 || l.is_nan() { 1.0 } else { l }
    };
    while it < max_iter {
        // the unknown is the correction dA, zero at the fixed nodes (their value is already in A)
        let da = band_solve(&mut cur_k, n, bw, &cur_r)?;
        let mut alpha = 1.0;
        let mut accepted = false;
        if !nonlinear {
            for i in 0..n {
                a[i] += da[i];
            }
            change = 0.0;
            it = 1;
            break;
        }
        for _ in 0..30 {
            let at: Vec<f64> = a.iter().zip(&da).map(|(v, d)| v + alpha * d).collect();
            let (next_r, _) = assemble(&at, false)?;
            let nn = nrm(&next_r);
            if nn.is_finite() && nn < rn {
                a = at;
                accepted = true;
                break;
            }
            alpha /= 2.0;
        }
        if !accepted {
            break;
        }
        let (mut dn, mut an) = (0.0, 0.0);
        for i in 0..n {
            dn += da[i].powi(2);
            an += a[i] * a[i];
        }
        change = (dn / if an == 0.0 || an.is_nan() { 1.0 } else { an }).sqrt();
        let c = assemble(&a, true)?;
        cur_r = c.0;
        cur_k = c.1;
        rn = nrm(&cur_r);
        if change < tol || rn < 1e-14 * load_norm {
            it += 1;
            break;
        }
        it += 1;
    }
    let (mut bx, mut by, mut bmag) = (vec![0.0; m], vec![0.0; m], vec![0.0; m]);
    let mut energy = 0.0;
    for e in 0..m {
        let (mut ax, mut ay) = (0.0, 0.0);
        for i in 0..3 {
            let v = a[mesh.tris[3 * e + i]];
            ax += g.gx[3 * e + i] * v;
            ay += g.gy[3 * e + i] * v;
        }
        bx[e] = ay;
        by[e] = -ax;
        bmag[e] = crate::js::hypot2(ax, ay);
        energy += 0.5 * (mat_of(region[e])?.nu)(bmag[e].powi(2)) * bmag[e].powi(2) * g.area[e];
    }
    Ok(Solution { a, bx, by, bmag, energy, iterations: it, change, geom: g, region, converged: change < tol || !nonlinear })
}

// ---------------------------------------------------------------------------------------------------- forces

/// The answer of `maxwell`: force (N/m), torque (N, about the origin) and the edges counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Force {
    pub fx: f64,
    pub fy: f64,
    pub torque: f64,
    pub edges: usize,
}
/// `maxwell(mesh, res, inside)`: force and torque per metre of depth on whatever lies inside the set of elements `inside(cx, cy)` (it must be
/// wholly surrounded by air).
pub fn maxwell(mesh: &Mesh, res: &Solution, inside: &dyn Fn(f64, f64) -> bool) -> Force {
    let m = mesh.tris.len() / 3;
    let g = &res.geom;
    let xs = &mesh.nodes;
    let side: Vec<u8> = (0..m).map(|e| u8::from(inside(g.cx[e], g.cy[e]))).collect();
    // the edges in the order the elements first name them
    let mut order: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for e in 0..m {
        for k in 0..3 {
            let (a, b) = (mesh.tris[3 * e + k], mesh.tris[3 * e + (k + 1) % 3]);
            let key = if a < b { a as f64 * 4_194_304.0 + b as f64 } else { b as f64 * 4_194_304.0 + a as f64 };
            match at.get(&key.to_bits()) {
                Some(i) => order[*i].1.push(e),
                None => {
                    at.insert(key.to_bits(), order.len());
                    order.push((key, vec![e]));
                }
            }
        }
    }
    let (mut fx, mut fy, mut tq, mut cnt) = (0.0, 0.0, 0.0, 0usize);
    for (key, es) in &order {
        if es.len() != 2 || side[es[0]] == side[es[1]] {
            continue;
        }
        let a = (key / 4_194_304.0).floor() as usize;
        let b = (key % 4_194_304.0) as usize;
        let ein = if side[es[0]] != 0 { es[0] } else { es[1] };
        let (x1, y1, x2, y2) = (xs[2 * a], xs[2 * a + 1], xs[2 * b], xs[2 * b + 1]);
        let dl = crate::js::hypot2(x2 - x1, y2 - y1);
        let (mut nx, mut ny) = ((y2 - y1) / dl, -(x2 - x1) / dl);
        let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
        if nx * (mx - g.cx[ein]) + ny * (my - g.cy[ein]) < 0.0 {
            nx = -nx;
            ny = -ny;
        }
        let bx = (res.bx[es[0]] + res.bx[es[1]]) / 2.0;
        let by = (res.by[es[0]] + res.by[es[1]]) / 2.0;
        let b2 = bx * bx + by * by;
        let tx = ((bx * bx - 0.5 * b2) * nx + bx * by * ny) / MU0;
        let ty = (bx * by * nx + (by * by - 0.5 * b2) * ny) / MU0;
        fx += tx * dl;
        fy += ty * dl;
        tq += (mx * ty - my * tx) * dl;
        cnt += 1;
    }
    Force { fx, fy, torque: tq, edges: cnt }
}
