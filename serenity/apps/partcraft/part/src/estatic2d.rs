//! estatic2d.js (0.14 MW.429): 2-D electrostatics on a triangle mesh (DOM-free, SI units). `div(eps grad V) = 0` with `V` fixed on
//! conductors and `eps = eps0 * eps_r` per region; linear triangles; banded Cholesky on the mesh's own numbering ([`BandSolver`], the
//! JS `bandFactor`); capacitance by raising every conductor in turn to 1 V; floating conductors eliminated by a Schur complement;
//! the surface field from the charge of a boundary node; Maxwell-stress force ([`maxwell_force`]).
//!
//! A mesh that does not hold together (a triangle naming a node that is not there, a region list of another length) is `Err("estatic:bad-mesh")`
//! where the JS goes on with `undefined`.

use crate::js;
use std::collections::{BTreeMap, HashMap};

/// `EPS0`: vacuum permittivity (F/m).
pub const EPS0: f64 = 8.8541878128e-12;

/// A triangle mesh: nodes `x, y, x, y, ...`, triangles three node numbers each, a region number per triangle.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh2d {
    /// Node coordinates, two per node.
    pub nodes: Vec<f64>,
    /// Triangle node numbers, three per triangle.
    pub tris: Vec<usize>,
    /// Region number per triangle (`mesh.region`).
    pub region: Vec<i32>,
}

/// One conductor: the region it fills and its voltage (`None` = floating).
#[derive(Debug, Clone, PartialEq)]
pub struct Conductor {
    /// Region number.
    pub region: i32,
    /// Volts, or `None` for a floating conductor.
    pub volts: Option<f64>,
}

/// The box's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outer {
    /// `V = 0` on the edge.
    Ground,
    /// No condition (zero normal field).
    Insulated,
}

/// What [`solve_electrostatic`] takes besides the mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// Region per element when it differs from the mesh's.
    pub region: Option<Vec<i32>>,
    /// Relative permittivity by region (the ambient is region 0; missing is 1).
    pub epsr: BTreeMap<i32, f64>,
    /// The conductors.
    pub conductors: Vec<Conductor>,
    /// The box's edge.
    pub outer: Outer,
    /// Axisymmetric: `x = r`, `y = z`.
    pub axisym: bool,
}

/// Banded Cholesky, lower band in place: `L[i*w + (j - i + bw)]`. Throws the code `estatic:not-positive` when a node floats.
#[derive(Debug, Clone)]
pub struct BandSolver {
    l: Vec<f64>,
    n: usize,
    bw: usize,
}

/// `bandFactor(K, n, bw)`: factor `k` (`n * (bw + 1)` numbers) in place and return the solver; `Err("estatic:not-positive")` when a pivot is not positive.
pub fn band_factor(mut k: Vec<f64>, n: usize, bw: usize) -> Result<BandSolver, &'static str> {
    let w = bw + 1;
    if k.len() < n * w {
        return Err("estatic:bad-mesh");
    }
    for i in 0..n {
        let j0 = i.saturating_sub(bw);
        for j in j0..=i {
            let mut s = k[i * w + (j + bw - i)];
            for kk in j0.max(j.saturating_sub(bw))..j {
                s -= k[i * w + (kk + bw - i)] * k[j * w + (kk + bw - j)];
            }
            if i == j {
                if !(s > 0.0) {
                    return Err("estatic:not-positive");
                }
                k[i * w + bw] = s.sqrt();
            } else {
                k[i * w + (j + bw - i)] = s / k[j * w + bw];
            }
        }
    }
    Ok(BandSolver { l: k, n, bw })
}

impl BandSolver {
    /// The solver closure of the JS: `rhs` to `x`.
    pub fn solve(&self, rhs: &[f64]) -> Vec<f64> {
        let (n, bw) = (self.n, self.bw);
        let (w, l) = (bw + 1, &self.l);
        let mut y = rhs.to_vec();
        for i in 0..n {
            let mut s = y[i];
            for k in i.saturating_sub(bw)..i {
                s -= l[i * w + (k + bw - i)] * y[k];
            }
            y[i] = s / l[i * w + bw];
        }
        for i in (0..n).rev() {
            let mut s = y[i];
            for k in (i + 1)..=(n - 1).min(i + bw) {
                s -= l[k * w + (i + bw - k)] * y[k];
            }
            y[i] = s / l[i * w + bw];
        }
        y
    }
}

/// `invert(M)`: Gauss-Jordan inverse of a small dense matrix; `None` when singular.
fn invert(m: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = m.len();
    let mut a: Vec<Vec<f64>> = m
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = r.clone();
            row.extend((0..n).map(|j| if i == j { 1.0 } else { 0.0 }));
            row
        })
        .collect();
    for c in 0..n {
        let mut p = c;
        for r in (c + 1)..n {
            if a[r][c].abs() > a[p][c].abs() {
                p = r;
            }
        }
        if !(a[p][c].abs() > 1e-300) {
            return None;
        }
        a.swap(c, p);
        let d = a[c][c];
        for k in 0..2 * n {
            a[c][k] /= d;
        }
        for r in 0..n {
            if r != c {
                let f = a[r][c];
                if f != 0.0 && !f.is_nan() {
                    for k in 0..2 * n {
                        let v = a[c][k];
                        a[r][k] -= f * v;
                    }
                }
            }
        }
    }
    Some(a.into_iter().map(|r| r[n..].to_vec()).collect())
}

/// Where the peak field is.
#[derive(Debug, Clone, PartialEq)]
pub struct Peak {
    /// Field strength (V/m).
    pub value: f64,
    /// Where.
    pub at: [f64; 2],
    /// Region there.
    pub region: i32,
    /// `surface` or `bulk`.
    pub whence: &'static str,
}
/// A floating conductor's potential.
#[derive(Debug, Clone, PartialEq)]
pub struct Floating {
    /// Conductor number.
    pub index: usize,
    /// Its region.
    pub region: i32,
    /// Its potential.
    pub volts: f64,
}
/// The per-element geometry the result keeps (`geom`).
#[derive(Debug, Clone, PartialEq)]
pub struct Geom {
    /// Triangle areas.
    pub area: Vec<f64>,
    /// Integration weights (area, or 2 pi r area).
    pub wt: Vec<f64>,
    /// Centroids.
    pub cx: Vec<f64>,
    /// Centroids.
    pub cy: Vec<f64>,
    /// Shape-function gradients, three per triangle.
    pub gx: Vec<f64>,
    /// Shape-function gradients, three per triangle.
    pub gy: Vec<f64>,
    /// Relative permittivity per triangle.
    pub er: Vec<f64>,
}
/// What [`solve_electrostatic`] answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Result2d {
    /// Nodal voltages.
    pub v: Vec<f64>,
    /// Field per element.
    pub ex: Vec<f64>,
    /// Field per element.
    pub ey: Vec<f64>,
    /// Field magnitude per element.
    pub emag: Vec<f64>,
    /// Maxwell matrix of the driven conductors (floating ones eliminated).
    pub c: Vec<Vec<f64>>,
    /// Which conductors `c` rows are.
    pub c_index: Vec<usize>,
    /// The full matrix.
    pub c_full: Vec<Vec<f64>>,
    /// Floating conductors.
    pub floating: Vec<Floating>,
    /// Voltage of every conductor.
    pub volts: Vec<f64>,
    /// Energy (J, or J/m).
    pub energy: f64,
    /// The peak field.
    pub peak: Peak,
    /// The peak of the element fields: value and place.
    pub element_peak: (f64, [f64; 2]),
    /// Node, signed surface field, region (three numbers a node).
    pub surf_list: Vec<f64>,
    /// The element geometry.
    pub geom: Geom,
    /// Region per element.
    pub region: Vec<i32>,
    /// Charge per conductor.
    pub charge: Vec<f64>,
    /// Surface field per node.
    pub surface_e: Vec<f64>,
    /// Conductor of each node (-1 none).
    pub node_cond: Vec<i32>,
    /// Always 1 (a direct solve).
    pub iterations: u32,
}

const BAD: &str = "estatic:bad-mesh";

/// `solveElectrostatic(mesh, spec)`.
pub fn solve_electrostatic(mesh: &Mesh2d, spec: &Spec) -> Result<Result2d, &'static str> {
    let x = &mesh.nodes;
    let t = &mesh.tris;
    let n = x.len() / 2;
    let m = t.len() / 3;
    let region: &[i32] = spec.region.as_deref().unwrap_or(&mesh.region);
    if region.len() < m || t.iter().any(|v| *v >= n) {
        return Err(BAD);
    }
    let axi = spec.axisym;
    let conds = &spec.conductors;
    if conds.is_empty() {
        return Err("estatic:no-conductor");
    }
    let mut cond_of: HashMap<i32, usize> = HashMap::new();
    for (i, c) in conds.iter().enumerate() {
        cond_of.insert(c.region, i);
    }
    let (mut gx, mut gy) = (vec![0.0; 3 * m], vec![0.0; 3 * m]);
    let (mut area, mut wt, mut cx, mut cy, mut er) = (vec![0.0; m], vec![0.0; m], vec![0.0; m], vec![0.0; m], vec![0.0; m]);
    for e in 0..m {
        let (a, b, c) = (t[3 * e], t[3 * e + 1], t[3 * e + 2]);
        let xs = [x[2 * a], x[2 * b], x[2 * c]];
        let ys = [x[2 * a + 1], x[2 * b + 1], x[2 * c + 1]];
        let d = (xs[1] - xs[0]) * (ys[2] - ys[0]) - (xs[2] - xs[0]) * (ys[1] - ys[0]);
        area[e] = d.abs() / 2.0;
        cx[e] = (xs[0] + xs[1] + xs[2]) / 3.0;
        cy[e] = (ys[0] + ys[1] + ys[2]) / 3.0;
        wt[e] = if axi { 2.0 * std::f64::consts::PI * cx[e] * area[e] } else { area[e] };
        let bi = [ys[1] - ys[2], ys[2] - ys[0], ys[0] - ys[1]];
        let ci = [xs[2] - xs[1], xs[0] - xs[2], xs[1] - xs[0]];
        for i in 0..3 {
            gx[3 * e + i] = bi[i] / d;
            gy[3 * e + i] = ci[i] / d;
        }
        let r = spec.epsr.get(&region[e]).copied();
        er[e] = match r {
            Some(r) if r.is_finite() && r > 0.0 => r,
            _ => 1.0,
        };
    }
    let is_cond = |e: usize| cond_of.contains_key(&region[e]);
    let mut node_cond = vec![-1i32; n];
    let mut in_diel = vec![false; n];
    for e in 0..m {
        let ci = cond_of.get(&region[e]);
        for i in 0..3 {
            let v = t[3 * e + i];
            match ci {
                Some(ci) => {
                    if node_cond[v] < 0 {
                        node_cond[v] = i32::try_from(*ci).map_err(|_| BAD)?;
                    }
                }
                None => in_diel[v] = true,
            }
        }
    }
    for e in 0..m {
        let Some(ci) = cond_of.get(&region[e]) else { continue };
        for i in 0..3 {
            if i64::from(node_cond[t[3 * e + i]]) != i64::try_from(*ci).map_err(|_| BAD)? {
                return Err("estatic:conductors-touch");
            }
        }
    }
    let mut fixed_ground = vec![false; n];
    let (mut xl, mut xh, mut yl, mut yh) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        xl = js::min(xl, x[2 * i]);
        xh = js::max(xh, x[2 * i]);
        yl = js::min(yl, x[2 * i + 1]);
        yh = js::max(yh, x[2 * i + 1]);
    }
    if spec.outer == Outer::Ground {
        let tx = 1e-9 * (xh - xl);
        let ty = 1e-9 * (yh - yl);
        for i in 0..n {
            let (px, py) = (x[2 * i], x[2 * i + 1]);
            if ((!axi && px - xl < tx) || xh - px < tx || py - yl < ty || yh - py < ty) && node_cond[i] < 0 {
                fixed_ground[i] = true;
            }
        }
    }
    let mut bw = 0usize;
    for e in 0..m {
        let (a, b, c) = (t[3 * e], t[3 * e + 1], t[3 * e + 2]);
        bw = bw.max(a.abs_diff(b)).max(b.abs_diff(c)).max(a.abs_diff(c));
    }
    let w = bw + 1;
    let mut k0 = vec![0.0; n * w];
    for e in 0..m {
        if is_cond(e) {
            continue;
        }
        let nd = [t[3 * e], t[3 * e + 1], t[3 * e + 2]];
        let scale = EPS0 * er[e] * wt[e];
        for i in 0..3 {
            for k in 0..3 {
                if nd[k] > nd[i] {
                    continue;
                }
                k0[nd[i] * w + (nd[k] + bw - nd[i])] += scale * (gx[3 * e + i] * gx[3 * e + k] + gy[3 * e + i] * gy[3 * e + k]);
            }
        }
    }
    let mut inc: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in 0..m {
        if !is_cond(e) {
            for i in 0..3 {
                inc[t[3 * e + i]].push(e);
            }
        }
    }
    let charge_at = |v: &[f64], node: usize| -> f64 {
        let mut s = 0.0;
        for &e in &inc[node] {
            let idx = if t[3 * e] == node {
                0
            } else if t[3 * e + 1] == node {
                1
            } else {
                2
            };
            let (mut ax, mut ay) = (0.0, 0.0);
            for i in 0..3 {
                let vv = v[t[3 * e + i]];
                ax += gx[3 * e + i] * vv;
                ay += gy[3 * e + i] * vv;
            }
            s += EPS0 * er[e] * wt[e] * (gx[3 * e + idx] * ax + gy[3 * e + idx] * ay);
        }
        s
    };
    let is_fixed = |i: usize| node_cond[i] >= 0 || fixed_ground[i] || !in_diel[i];
    let mut k = k0;
    for i in 0..n {
        if !is_fixed(i) {
            continue;
        }
        for j in i.saturating_sub(bw)..=(n - 1).min(i + bw) {
            if j == i {
                continue;
            }
            let (hi, lo) = (i.max(j), i.min(j));
            k[hi * w + (lo + bw - hi)] = 0.0;
        }
        k[i * w + bw] = 1.0;
    }
    let solver = band_factor(k, n, bw).map_err(|_| "estatic:no-ground")?;
    let nc = conds.len();
    let mut phi: Vec<Vec<f64>> = Vec::with_capacity(nc);
    for j in 0..nc {
        let mut rhs = vec![0.0; n];
        let mut v0 = vec![0.0; n];
        for i in 0..n {
            if node_cond[i] == i32::try_from(j).map_err(|_| BAD)? {
                v0[i] = 1.0;
            }
        }
        for e in 0..m {
            if is_cond(e) {
                continue;
            }
            let nd = [t[3 * e], t[3 * e + 1], t[3 * e + 2]];
            let s = EPS0 * er[e] * wt[e];
            for i in 0..3 {
                if is_fixed(nd[i]) {
                    continue;
                }
                for kk in 0..3 {
                    if v0[nd[kk]] != 0.0 {
                        rhs[nd[i]] -= s * (gx[3 * e + i] * gx[3 * e + kk] + gy[3 * e + i] * gy[3 * e + kk]) * v0[nd[kk]];
                    }
                }
            }
        }
        for i in 0..n {
            if is_fixed(i) {
                rhs[i] = v0[i];
            }
        }
        phi.push(solver.solve(&rhs));
    }
    let mut c_full = vec![vec![0.0; nc]; nc];
    let mut nodes_of: Vec<Vec<usize>> = vec![Vec::new(); nc];
    for i in 0..n {
        if let Ok(c) = usize::try_from(node_cond[i]) {
            if in_diel[i] {
                nodes_of[c].push(i);
            }
        }
    }
    for j in 0..nc {
        for i in 0..nc {
            let mut q = 0.0;
            for &a in &nodes_of[i] {
                q += charge_at(&phi[j], a);
            }
            c_full[i][j] = q;
        }
    }
    for i in 0..nc {
        for j in (i + 1)..nc {
            let s = 0.5 * (c_full[i][j] + c_full[j][i]);
            c_full[i][j] = s;
            c_full[j][i] = s;
        }
    }
    let (mut driven, mut floating): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for (i, c) in conds.iter().enumerate() {
        if c.volts.is_none() { floating.push(i) } else { driven.push(i) }
    }
    let mut vc = vec![0.0; nc];
    for &i in &driven {
        let v = conds[i].volts.unwrap_or(0.0);
        vc[i] = if v.is_nan() { 0.0 } else { v };
    }
    if !floating.is_empty() {
        let cff: Vec<Vec<f64>> = floating.iter().map(|i| floating.iter().map(|j| c_full[*i][*j]).collect()).collect();
        let inv = invert(&cff).ok_or("estatic:floating-isolated")?;
        let rhs: Vec<f64> = floating.iter().map(|i| -driven.iter().fold(0.0, |s, j| s + c_full[*i][*j] * vc[*j])).collect();
        for (a, fi) in floating.iter().enumerate() {
            vc[*fi] = inv[a].iter().enumerate().fold(0.0, |s, (b, v)| s + v * rhs[b]);
        }
    }
    let mut v = vec![0.0; n];
    for j in 0..nc {
        if vc[j] != 0.0 {
            for i in 0..n {
                v[i] += vc[j] * phi[j][i];
            }
        }
    }
    let mut c_red = c_full.clone();
    let mut idx_of: Vec<usize> = (0..nc).collect();
    if !floating.is_empty() {
        let cff: Vec<Vec<f64>> = floating.iter().map(|i| floating.iter().map(|j| c_full[*i][*j]).collect()).collect();
        let inv = invert(&cff).ok_or("estatic:floating-isolated")?;
        c_red = driven
            .iter()
            .map(|i| {
                driven
                    .iter()
                    .map(|j| {
                        let mut s = c_full[*i][*j];
                        for (a, fa) in floating.iter().enumerate() {
                            for (b, fb) in floating.iter().enumerate() {
                                s -= c_full[*i][*fa] * inv[a][b] * c_full[*fb][*j];
                            }
                        }
                        s
                    })
                    .collect()
            })
            .collect();
        idx_of = driven.clone();
    }
    let (mut ex, mut ey, mut emag) = (vec![0.0; m], vec![0.0; m], vec![0.0; m]);
    let (mut energy, mut ep, mut epe) = (0.0, -1.0, None);
    for e in 0..m {
        if is_cond(e) {
            continue;
        }
        let (mut ax, mut ay) = (0.0, 0.0);
        for i in 0..3 {
            let vv = v[t[3 * e + i]];
            ax += gx[3 * e + i] * vv;
            ay += gy[3 * e + i] * vv;
        }
        ex[e] = -ax;
        ey[e] = -ay;
        emag[e] = js::hypot2(ax, ay);
        energy += 0.5 * EPS0 * er[e] * (emag[e] * emag[e]) * wt[e];
        if emag[e] > ep {
            ep = emag[e];
            epe = Some(e);
        }
    }
    let mut surface_e = vec![0.0; n];
    let mut surf_list: Vec<f64> = Vec::new();
    let elem_at = epe.map_or([0.0, 0.0], |e| [cx[e], cy[e]]);
    let mut best = Peak { value: ep, at: elem_at, region: epe.map_or(0, |e| region[e]), whence: "bulk" };
    let (mut bound, mut e_at, mut e_cnt) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for e in 0..m {
        if is_cond(e) {
            continue;
        }
        for kk in 0..3 {
            let a = t[3 * e + kk];
            let b = t[3 * e + (kk + 1) % 3];
            if node_cond[a] < 0 || node_cond[a] != node_cond[b] {
                continue;
            }
            let dl = js::hypot2(x[2 * b] - x[2 * a], x[2 * b + 1] - x[2 * a + 1]);
            for vv in [a, b] {
                bound[vv] += 0.5 * dl * if axi { 2.0 * std::f64::consts::PI * x[2 * vv] } else { 1.0 };
                e_at[vv] += EPS0 * er[e];
                e_cnt[vv] += 1.0;
            }
        }
    }
    let q_of_node = |node: usize| -> f64 {
        let mut q = 0.0;
        for j in 0..nc {
            if vc[j] != 0.0 {
                q += vc[j] * charge_at(&phi[j], node);
            }
        }
        q
    };
    for i in 0..n {
        if !(node_cond[i] >= 0) || !(bound[i] > 0.0) || e_cnt[i] == 0.0 {
            continue;
        }
        let ee = q_of_node(i).abs() / bound[i] / (e_at[i] / e_cnt[i]);
        surface_e[i] = ee;
        let first = inc[i].first().map(|e| region[*e]);
        #[allow(clippy::cast_precision_loss)]
        surf_list.extend([i as f64, q_of_node(i) / bound[i] / (e_at[i] / e_cnt[i]), f64::from(first.unwrap_or(0))]);
        if ee > best.value {
            best = Peak { value: ee, at: [x[2 * i], x[2 * i + 1]], region: first.unwrap_or(0), whence: "surface" };
        }
    }
    let charge: Vec<f64> = (0..nc)
        .map(|i| {
            let mut s = 0.0;
            for j in 0..nc {
                s += c_full[i][j] * vc[j];
            }
            s
        })
        .collect();
    let floating_out = floating.iter().map(|i| Floating { index: *i, region: conds[*i].region, volts: vc[*i] }).collect();
    Ok(Result2d {
        v,
        ex,
        ey,
        emag,
        c: c_red,
        c_index: idx_of,
        c_full,
        floating: floating_out,
        volts: vc,
        energy,
        peak: best,
        element_peak: (ep, elem_at),
        surf_list,
        geom: Geom { area, wt, cx, cy, gx, gy, er },
        region: region.to_vec(),
        charge,
        surface_e,
        node_cond,
        iterations: 1,
    })
}

/// What [`maxwell_force`] answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Force {
    /// Force along x (N/m planar, N axisymmetric).
    pub fx: f64,
    /// Force along y.
    pub fy: f64,
    /// Boundary edges counted.
    pub edges: usize,
}

/// `maxwellForce(mesh, res, inside, axisym)`: force on what lies inside the set `inside(cx, cy)` from the Maxwell stress on the boundary
/// of the element set (E on an edge is the mean of the two elements that share it).
pub fn maxwell_force(mesh: &Mesh2d, res: &Result2d, inside: &dyn Fn(f64, f64) -> bool, axisym: bool) -> Result<Force, &'static str> {
    let m = mesh.tris.len() / 3;
    let g = &res.geom;
    let x = &mesh.nodes;
    if g.cx.len() < m || mesh.tris.iter().any(|v| *v >= x.len() / 2) {
        return Err(BAD);
    }
    let side: Vec<bool> = (0..m).map(|e| inside(g.cx[e], g.cy[e])).collect();
    let mut order: Vec<(u64, Vec<usize>)> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for e in 0..m {
        for k in 0..3 {
            let a = mesh.tris[3 * e + k] as u64;
            let b = mesh.tris[3 * e + (k + 1) % 3] as u64;
            let key = if a < b { a * 4_194_304 + b } else { b * 4_194_304 + a };
            match at.get(&key) {
                Some(i) => order[*i].1.push(e),
                None => {
                    at.insert(key, order.len());
                    order.push((key, vec![e]));
                }
            }
        }
    }
    let (mut fx, mut fy, mut cnt) = (0.0, 0.0, 0usize);
    for (key, es) in &order {
        if es.len() != 2 || side[es[0]] == side[es[1]] {
            continue;
        }
        let a = usize::try_from(key / 4_194_304).map_err(|_| BAD)?;
        let b = usize::try_from(key % 4_194_304).map_err(|_| BAD)?;
        let ein = if side[es[0]] { es[0] } else { es[1] };
        let eout = if ein == es[0] { es[1] } else { es[0] };
        let (x1, y1, x2, y2) = (x[2 * a], x[2 * a + 1], x[2 * b], x[2 * b + 1]);
        let dl = js::hypot2(x2 - x1, y2 - y1);
        let (mut nx, mut ny) = ((y2 - y1) / dl, -(x2 - x1) / dl);
        let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
        if nx * (mx - g.cx[ein]) + ny * (my - g.cy[ein]) < 0.0 {
            nx = -nx;
            ny = -ny;
        }
        let exv = (res.ex[es[0]] + res.ex[es[1]]) / 2.0;
        let eyv = (res.ey[es[0]] + res.ey[es[1]]) / 2.0;
        let e2 = exv * exv + eyv * eyv;
        let eps = EPS0 * g.er[eout];
        let tx = eps * ((exv * exv - 0.5 * e2) * nx + exv * eyv * ny);
        let ty = eps * (exv * eyv * nx + (eyv * eyv - 0.5 * e2) * ny);
        let f = dl * if axisym { 2.0 * std::f64::consts::PI * mx } else { 1.0 };
        fx += tx * f;
        fy += ty * f;
        cnt += 1;
    }
    Ok(Force { fx, fy, edges: cnt })
}
