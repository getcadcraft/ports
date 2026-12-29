//! mg.js — a geometric multigrid preconditioner for fea.js's voxel models (DOM-free). Levels: the voxel grid coarsened by two
//! in each direction until it has about 1500 nodes or fewer; coarse element matrices are exact Galerkin products RᵀKR over each
//! 2×2×2 block; constraints enter as a penalty α(I − P) at each constrained node; smoother: damped block Jacobi; coarsest
//! level: banded Cholesky. One symmetric V-cycle per CG iteration. The thread pool of the JavaScript (`threadedMG`, pool.js) is
//! not ported: it computes bitwise the one-thread V-cycle.

use crate::fea::Model;

const W: [[f64; 2]; 3] = [[1.0, 0.0], [0.5, 0.5], [0.0, 1.0]];
const XI: [usize; 8] = [0, 1, 1, 0, 0, 1, 1, 0];
const ETA: [usize; 8] = [0, 0, 1, 1, 0, 0, 1, 1];
const ZETA: [usize; 8] = [0, 0, 0, 0, 1, 1, 1, 1];

fn corner_w(a: usize, b: usize, c: usize) -> [f64; 8] {
    let mut o = [0.0; 8];
    for k in 0..8 {
        o[k] = W[a][XI[k]] * W[b][ETA[k]] * W[c][ZETA[k]];
    }
    o
}
/// R for the fine octants, `o = a + 2b + 4c`: fine element corner f ← coarse corner C.
fn oct() -> Vec<[[f64; 8]; 8]> {
    let mut v = Vec::new();
    for c in 0..2 {
        for b in 0..2 {
            for a in 0..2 {
                let mut w = [[0.0; 8]; 8];
                for f in 0..8 {
                    w[f] = corner_w(a + XI[f], b + ETA[f], c + ZETA[f]);
                }
                v.push(w);
            }
        }
    }
    v
}

/// RᵀKR for one octant: adds s·result into `out` (24×24).
fn galerkin(k: &[f64], w: &[[f64; 8]; 8], s: f64, out: &mut [f64]) {
    let mut t = vec![0.0; 576];
    for i in 0..24 {
        for c in 0..8 {
            for d in 0..3 {
                let mut tt = 0.0;
                for f in 0..8 {
                    let wf = w[f][c];
                    if wf != 0.0 {
                        tt += k[i * 24 + 3 * f + d] * wf;
                    }
                }
                t[i * 24 + 3 * c + d] = tt;
            }
        }
    }
    for c in 0..8 {
        for a in 0..3 {
            for j in 0..24 {
                let mut tt = 0.0;
                for f in 0..8 {
                    let wf = w[f][c];
                    if wf != 0.0 {
                        tt += wf * t[(3 * f + a) * 24 + j];
                    }
                }
                out[(3 * c + a) * 24 + j] += s * tt;
            }
        }
    }
}

fn invert_blocks(b: &mut [f64], nn: usize, active: &[u8]) {
    for n in 0..nn {
        let a = &mut b[9 * n..9 * n + 9];
        let det = a[0] * (a[4] * a[8] - a[5] * a[7]) - a[1] * (a[3] * a[8] - a[5] * a[6]) + a[2] * (a[3] * a[7] - a[4] * a[6]);
        if active[n] == 0 || !(det.abs() > 0.0) {
            a.fill(0.0);
            continue;
        }
        let inv = [
            a[4] * a[8] - a[5] * a[7],
            a[2] * a[7] - a[1] * a[8],
            a[1] * a[5] - a[2] * a[4],
            a[5] * a[6] - a[3] * a[8],
            a[0] * a[8] - a[2] * a[6],
            a[2] * a[3] - a[0] * a[5],
            a[3] * a[7] - a[4] * a[6],
            a[1] * a[6] - a[0] * a[7],
            a[0] * a[4] - a[1] * a[3],
        ];
        for k in 0..9 {
            a[k] = inv[k] / det;
        }
    }
}

fn offsets(nx: usize, ny: usize) -> [usize; 8] {
    let nx1 = nx + 1;
    let nxy = nx1 * (ny + 1);
    [0, 1, 1 + nx1, nx1, nxy, nxy + 1, nxy + 1 + nx1, nxy + nx1]
}

struct Chol {
    a: Vec<f64>,
    n: usize,
    bw: usize,
    perm: Vec<usize>,
    y: Vec<f64>,
}

struct Level {
    implicit: bool,
    nx: usize,
    ny: usize,
    nz: usize,
    nn: usize,
    active: Vec<u8>,
    dinv: Vec<f64>,
    // implicit (level 0)
    pen: Vec<f64>,
    cons_nodes: Vec<usize>,
    // explicit
    cells: Vec<usize>,
    node0: Vec<usize>,
    off: [usize; 8],
    k: Vec<f64>,
    chol: Option<Chol>,
}

/// `buildMG(...)`'s result: `apply(r, z)` is one symmetric V-cycle.
pub struct Mg {
    levels: Vec<Level>,
    omega: f64,
    sweeps: usize,
    work: Vec<Work>,
}
#[derive(Default)]
struct Work {
    x: Vec<f64>,
    r: Vec<f64>,
    b: Vec<f64>,
}

/// `buildMG(model, cons, scale, applyK, { maxCoarseNodes = 1500, omega = 0.6, sweeps = 1 })`: `cons_nodes` / `cons_p` are the
/// constraint set's nodes and 3×3 projectors.
pub fn build_mg(
    model: &Model,
    cons_nodes: &[usize],
    cons_p: &[f64],
    scale: Option<&[f64]>,
    max_coarse_nodes: usize,
    omega: f64,
    sweeps: usize,
) -> Mg {
    let nn0 = model.nn;
    let mut d0 = vec![0.0; 9 * nn0];
    for m in 0..model.node0.len() {
        let s = scale.map_or(1.0, |sc| sc[m]) * model.k_scale;
        for c in 0..8 {
            let b = 9 * (model.node0[m] + model.off[c]);
            for a in 0..3 {
                for d in 0..3 {
                    d0[b + a * 3 + d] += s * model.ke.ke[(3 * c + a) * 24 + 3 * c + d];
                }
            }
        }
    }
    let mut pen = vec![0.0; 9 * cons_nodes.len()];
    for k in 0..cons_nodes.len() {
        let b = 9 * cons_nodes[k];
        let al = (d0[b] + d0[b + 4] + d0[b + 8]) / 3.0;
        let alpha = if al == 0.0 || al.is_nan() { 1.0 } else { al };
        for i in 0..9 {
            let v = alpha * ((if i % 4 == 0 { 1.0 } else { 0.0 }) - cons_p[9 * k + i]);
            pen[9 * k + i] = v;
            d0[b + i] += v;
        }
    }
    let l0 = Level {
        implicit: true,
        nx: model.nx,
        ny: model.ny,
        nz: model.nz,
        nn: nn0,
        active: model.active.clone(),
        dinv: Vec::new(),
        pen,
        cons_nodes: cons_nodes.to_vec(),
        cells: Vec::new(),
        node0: Vec::new(),
        off: [0; 8],
        k: Vec::new(),
        chol: None,
    };
    let mut levels = vec![l0];
    let octs = oct();
    let q: Vec<Vec<f64>> = octs
        .iter()
        .map(|w| {
            let mut qq = vec![0.0; 576];
            galerkin(&model.ke.ke, w, model.k_scale, &mut qq);
            qq
        })
        .collect();
    loop {
        let fine = &levels[levels.len() - 1];
        if !((fine.nx + 1) * (fine.ny + 1) * (fine.nz + 1) > max_coarse_nodes && (fine.nx > 1 || fine.ny > 1 || fine.nz > 1)) {
            break;
        }
        let (cx, cy, cz) = (fine.nx.div_ceil(2), fine.ny.div_ceil(2), fine.nz.div_ceil(2));
        let mut cell_of = vec![-1i64; cx * cy * cz];
        let mut cells: Vec<usize> = Vec::new();
        let fine_elems: Vec<(usize, usize)> = if fine.implicit {
            model.elems.iter().enumerate().map(|(m, &e)| (m, e)).collect()
        } else {
            fine.cells.iter().enumerate().map(|(m, &e)| (m, e)).collect()
        };
        for &(_, e) in &fine_elems {
            let (i, j, k) = (e % fine.nx, (e / fine.nx) % fine.ny, e / (fine.nx * fine.ny));
            let c = (i >> 1) + cx * ((j >> 1) + cy * (k >> 1));
            if cell_of[c] < 0 {
                cell_of[c] = cells.len() as i64;
                cells.push(c);
            }
        }
        let ne = cells.len();
        let mut kk = vec![0.0; 576 * ne];
        for &(m, e) in &fine_elems {
            let (i, j, k) = (e % fine.nx, (e / fine.nx) % fine.ny, e / (fine.nx * fine.ny));
            let c = cell_of[(i >> 1) + cx * ((j >> 1) + cy * (k >> 1))] as usize;
            let o = (i & 1) + 2 * (j & 1) + 4 * (k & 1);
            let out = &mut kk[576 * c..576 * c + 576];
            if fine.implicit {
                let s = scale.map_or(1.0, |sc| sc[m]);
                if s != 0.0 {
                    for qi in 0..576 {
                        out[qi] += s * q[o][qi];
                    }
                }
            } else {
                galerkin(&fine.k[576 * m..576 * m + 576], &octs[o], 1.0, out);
            }
        }
        if fine.implicit {
            let (nx1, ny1) = (fine.nx + 1, fine.ny + 1);
            let mut map = vec![-1i32; fine.nx * fine.ny * fine.nz];
            for &e in &model.elems {
                map[e] = 1;
            }
            for (kidx, &n) in fine.cons_nodes.iter().enumerate() {
                let (i, j, k) = (n % nx1, (n / nx1) % ny1, n / (nx1 * ny1));
                let mut cell: i64 = -1;
                'search: for dk in -1i64..=0 {
                    for dj in -1i64..=0 {
                        for di in -1i64..=0 {
                            let (a, b, c) = (i as i64 + di, j as i64 + dj, k as i64 + dk);
                            if a < 0 || b < 0 || c < 0 || a >= fine.nx as i64 || b >= fine.ny as i64 || c >= fine.nz as i64 {
                                continue;
                            }
                            if map[a as usize + fine.nx * (b as usize + fine.ny * c as usize)] < 0 {
                                continue;
                            }
                            cell = ((a as usize >> 1) + cx * ((b as usize >> 1) + cy * (c as usize >> 1))) as i64;
                            break 'search;
                        }
                    }
                }
                if cell < 0 {
                    continue;
                }
                let cell = cell as usize;
                let (ci, cj, ck) = (cell % cx, (cell / cx) % cy, cell / (cx * cy));
                let w = corner_w(i - 2 * ci, j - 2 * cj, k - 2 * ck);
                let base = 576 * cell_of[cell] as usize;
                let bb = &fine.pen[9 * kidx..9 * kidx + 9];
                for c in 0..8 {
                    if w[c] == 0.0 {
                        continue;
                    }
                    for d in 0..8 {
                        if w[d] == 0.0 {
                            continue;
                        }
                        for a in 0..3 {
                            for dd in 0..3 {
                                kk[base + (3 * c + a) * 24 + 3 * d + dd] += w[c] * w[d] * bb[a * 3 + dd];
                            }
                        }
                    }
                }
            }
        }
        let off = offsets(cx, cy);
        let node0: Vec<usize> = cells.iter().map(|&c| (c % cx) + (cx + 1) * (((c / cx) % cy) + (cy + 1) * (c / (cx * cy)))).collect();
        let nn = (cx + 1) * (cy + 1) * (cz + 1);
        let mut active = vec![0u8; nn];
        let mut d = vec![0.0; 9 * nn];
        for m in 0..ne {
            for c in 0..8 {
                let n = node0[m] + off[c];
                active[n] = 1;
                for a in 0..3 {
                    for dd in 0..3 {
                        d[9 * n + a * 3 + dd] += kk[576 * m + (3 * c + a) * 24 + 3 * c + dd];
                    }
                }
            }
        }
        invert_blocks(&mut d, nn, &active);
        levels.push(Level {
            implicit: false,
            nx: cx,
            ny: cy,
            nz: cz,
            nn,
            active,
            dinv: d,
            pen: Vec::new(),
            cons_nodes: Vec::new(),
            cells,
            node0,
            off,
            k: kk,
            chol: None,
        });
    }
    {
        let mut d = d0;
        invert_blocks(&mut d, nn0, &model.active);
        levels[0].dinv = d;
    }
    let li = levels.len() - 1;
    let ch = banded_cholesky(&levels[li], if levels.len() == 1 { Some((model, scale)) } else { None });
    levels[li].chol = Some(ch);
    let work = levels.iter().map(|l| Work { x: vec![0.0; 3 * l.nn], r: vec![0.0; 3 * l.nn], b: vec![0.0; 3 * l.nn] }).collect();
    Mg { levels, omega, sweeps, work }
}

fn apply_level(l: &Level, model: &Model, scale: Option<&[f64]>, x: &[f64], y: &mut [f64]) {
    if l.implicit {
        model.apply_k(x, y, scale);
        for k in 0..l.cons_nodes.len() {
            let d = 3 * l.cons_nodes[k];
            let p = 9 * k;
            let (a, b, c) = (x[d], x[d + 1], x[d + 2]);
            y[d] += l.pen[p] * a + l.pen[p + 1] * b + l.pen[p + 2] * c;
            y[d + 1] += l.pen[p + 3] * a + l.pen[p + 4] * b + l.pen[p + 5] * c;
            y[d + 2] += l.pen[p + 6] * a + l.pen[p + 7] * b + l.pen[p + 8] * c;
        }
        return;
    }
    y.fill(0.0);
    let mut xe = [0.0; 24];
    let mut dof = [0usize; 24];
    for m in 0..l.node0.len() {
        let n0 = l.node0[m];
        let base = m * 576;
        for c in 0..8 {
            let d = 3 * (n0 + l.off[c]);
            dof[3 * c] = d;
            dof[3 * c + 1] = d + 1;
            dof[3 * c + 2] = d + 2;
            xe[3 * c] = x[d];
            xe[3 * c + 1] = x[d + 1];
            xe[3 * c + 2] = x[d + 2];
        }
        for i in 0..24 {
            let mut t = 0.0;
            let r = base + i * 24;
            for j in 0..24 {
                t += l.k[r + j] * xe[j];
            }
            y[dof[i]] += t;
        }
    }
}

fn each_transfer(f: &Level, c: &Level, mut cb: impl FnMut(usize, usize, f64)) {
    let (fx, fy, cx, cy) = (f.nx + 1, f.ny + 1, c.nx + 1, c.ny + 1);
    for k in 0..=f.nz {
        for j in 0..=f.ny {
            for i in 0..=f.nx {
                let n = i + fx * (j + fy * k);
                if f.active[n] == 0 {
                    continue;
                }
                let (ii, jj, kk, oi, oj, ok) = (i >> 1, j >> 1, k >> 1, i & 1, j & 1, k & 1);
                for cc in 0..=ok {
                    for b in 0..=oj {
                        for a in 0..=oi {
                            let w =
                                (if oi == 1 { 0.5 } else { 1.0 }) * (if oj == 1 { 0.5 } else { 1.0 }) * (if ok == 1 { 0.5 } else { 1.0 });
                            cb(n, (ii + a) + cx * ((jj + b) + cy * (kk + cc)), w);
                        }
                    }
                }
            }
        }
    }
}

fn banded_cholesky(l: &Level, model0: Option<(&Model, Option<&[f64]>)>) -> Chol {
    let nd = [l.nx + 1, l.ny + 1, l.nz + 1];
    let mut ax = [0usize, 1, 2];
    ax.sort_by_key(|&a| nd[a]);
    let mut perm = vec![0usize; l.nn];
    for k in 0..nd[2] {
        for j in 0..nd[1] {
            for i in 0..nd[0] {
                let c = [i, j, k];
                perm[i + nd[0] * (j + nd[1] * k)] = c[ax[0]] + nd[ax[0]] * (c[ax[1]] + nd[ax[1]] * c[ax[2]]);
            }
        }
    }
    let n = 3 * l.nn;
    let bw = 3 * (nd[ax[0]] * nd[ax[1]] + nd[ax[0]] + 1) + 2;
    let w1 = bw + 1;
    let mut a = vec![0.0; n * w1];
    let pd = |d: usize| 3 * perm[d / 3] + (d % 3);
    let mut add = |a: &mut Vec<f64>, i: usize, j: usize, v: f64| {
        let (i, j) = (pd(i), pd(j));
        if j > i {
            return;
        }
        a[i * w1 + (j + bw - i)] += v;
    };
    if !l.implicit {
        for m in 0..l.node0.len() {
            for aa in 0..24 {
                for b in 0..24 {
                    let da = 3 * (l.node0[m] + l.off[aa / 3]) + (aa % 3);
                    let db = 3 * (l.node0[m] + l.off[b / 3]) + (b % 3);
                    add(&mut a, da, db, l.k[576 * m + aa * 24 + b]);
                }
            }
        }
    } else if let Some((model, scale)) = model0 {
        for m in 0..model.node0.len() {
            let s = scale.map_or(1.0, |sc| sc[m]) * model.k_scale;
            for aa in 0..24 {
                for b in 0..24 {
                    add(
                        &mut a,
                        3 * (model.node0[m] + model.off[aa / 3]) + (aa % 3),
                        3 * (model.node0[m] + model.off[b / 3]) + (b % 3),
                        s * model.ke.ke[aa * 24 + b],
                    );
                }
            }
        }
        for (k, &nde) in l.cons_nodes.iter().enumerate() {
            for aa in 0..3 {
                for b in 0..3 {
                    add(&mut a, 3 * nde + aa, 3 * nde + b, l.pen[9 * k + aa * 3 + b]);
                }
            }
        }
    }
    for nde in 0..l.nn {
        if l.active[nde] == 0 {
            for aa in 0..3 {
                a[(3 * perm[nde] + aa) * w1 + bw] = 1.0;
            }
        }
    }
    for i in 0..n {
        let ri = i * w1;
        for j in i.saturating_sub(bw)..=i {
            let rj = j * w1;
            let mut s = a[ri + (j + bw - i)];
            let k0 = i.saturating_sub(bw).max(j.saturating_sub(bw));
            for k in k0..j {
                s -= a[ri + (k + bw - i)] * a[rj + (k + bw - j)];
            }
            if j == i {
                a[ri + bw] = (if s > 1e-300 { s } else { 1e-300 }).sqrt();
            } else {
                a[ri + (j + bw - i)] = s / a[rj + bw];
            }
        }
    }
    Chol { a, n, bw, perm, y: vec![0.0; n] }
}

fn chol_solve(c: &mut Chol, b: &mut [f64]) {
    let (n, bw) = (c.n, c.bw);
    let w1 = bw + 1;
    for nd in 0..c.perm.len() {
        for a in 0..3 {
            c.y[3 * c.perm[nd] + a] = b[3 * nd + a];
        }
    }
    let x = &mut c.y;
    let a = &c.a;
    for i in 0..n {
        let mut s = x[i];
        let ri = i * w1;
        for k in i.saturating_sub(bw)..i {
            s -= a[ri + (k + bw - i)] * x[k];
        }
        x[i] = s / a[ri + bw];
    }
    for i in (0..n).rev() {
        x[i] /= a[i * w1 + bw];
        let ri = i * w1;
        let xi = x[i];
        for k in i.saturating_sub(bw)..i {
            x[k] -= a[ri + (k + bw - i)] * xi;
        }
    }
    for nd in 0..c.perm.len() {
        for a2 in 0..3 {
            b[3 * nd + a2] = x[3 * c.perm[nd] + a2];
        }
    }
}

impl Mg {
    /// The levels' sizes (`levels` of the JS result): (nx, ny, nz, nodes).
    pub fn level_sizes(&self) -> Vec<(usize, usize, usize, usize)> {
        self.levels.iter().map(|l| (l.nx, l.ny, l.nz, l.nn)).collect()
    }
    fn smooth(&self, l: usize, model: &Model, scale: Option<&[f64]>, b: &[f64], x: &mut [f64], r: &mut [f64], zero: bool) {
        let lv = &self.levels[l];
        if zero {
            r.fill(0.0);
        } else {
            apply_level(lv, model, scale, x, r);
        }
        let om = self.omega;
        for n in 0..lv.nn {
            let (d, m) = (3 * n, 9 * n);
            let dd = &lv.dinv;
            let (e0, e1, e2) = (b[d] - r[d], b[d + 1] - r[d + 1], b[d + 2] - r[d + 2]);
            x[d] += om * (dd[m] * e0 + dd[m + 1] * e1 + dd[m + 2] * e2);
            x[d + 1] += om * (dd[m + 3] * e0 + dd[m + 4] * e1 + dd[m + 5] * e2);
            x[d + 2] += om * (dd[m + 6] * e0 + dd[m + 7] * e1 + dd[m + 8] * e2);
        }
    }
    fn vcycle(&mut self, l: usize, model: &Model, scale: Option<&[f64]>, b: &[f64], x: &mut [f64]) {
        let last = self.levels.len() - 1;
        if l == last {
            x.copy_from_slice(b);
            if let Some(ch) = self.levels[l].chol.as_mut() {
                chol_solve(ch, x);
            }
            let lv = &self.levels[l];
            for n in 0..lv.nn {
                if lv.active[n] == 0 {
                    x[3 * n] = 0.0;
                    x[3 * n + 1] = 0.0;
                    x[3 * n + 2] = 0.0;
                }
            }
            return;
        }
        x.fill(0.0);
        let mut wr = std::mem::take(&mut self.work[l].r);
        for s in 0..self.sweeps {
            self.smooth(l, model, scale, b, x, &mut wr, s == 0);
        }
        apply_level(&self.levels[l], model, scale, x, &mut wr);
        for i in 0..wr.len() {
            wr[i] = b[i] - wr[i];
        }
        let mut wcb = std::mem::take(&mut self.work[l + 1].b);
        let mut wcx = std::mem::take(&mut self.work[l + 1].x);
        wcb.fill(0.0);
        each_transfer(&self.levels[l], &self.levels[l + 1], |n, nn, w| {
            wcb[3 * nn] += w * wr[3 * n];
            wcb[3 * nn + 1] += w * wr[3 * n + 1];
            wcb[3 * nn + 2] += w * wr[3 * n + 2];
        });
        self.vcycle(l + 1, model, scale, &wcb, &mut wcx);
        each_transfer(&self.levels[l], &self.levels[l + 1], |n, nn, w| {
            x[3 * n] += w * wcx[3 * nn];
            x[3 * n + 1] += w * wcx[3 * nn + 1];
            x[3 * n + 2] += w * wcx[3 * nn + 2];
        });
        self.work[l + 1].b = wcb;
        self.work[l + 1].x = wcx;
        for _ in 0..self.sweeps {
            self.smooth(l, model, scale, b, x, &mut wr, false);
        }
        self.work[l].r = wr;
    }
    /// `apply(r, z)`: z = M⁻¹ r (symmetric).
    pub fn apply(&mut self, model: &Model, scale: Option<&[f64]>, r: &[f64], z: &mut [f64]) {
        self.vcycle(0, model, scale, r, z);
    }
}
