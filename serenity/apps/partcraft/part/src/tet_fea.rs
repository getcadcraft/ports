//! tetfea.js (0.17.0): linear static and modal analysis on quadratic tetrahedra (T10) from the tet mesher (DOM-free). Units as
//! fea.js: mm, N, MPa, tonnes, s.
//!
//! The 10-node isoparametric tetrahedron (4-point stiffness rule, 64-point collapsed Gauss–Legendre mass rule), the reverse
//! Cuthill–McKee numbered model with the lower triangle of K in scalar CSR, constraints as `fea.rs` (projectors P = I − QQᵀ per
//! node, K̃ = PKP + α(I − P)), IC(0) or smoothed-aggregation AMG preconditioned CG, loads on the T6 boundary faces by the 6-point
//! triangle rule, stresses at the Gauss points extrapolated to the nodes and averaged, the Zienkiewicz–Zhu error indicator, and
//! LOBPCG for modes.
//!
//! The solver threading and `Date.now` pacing of the JS are not carried over: progress is reported on the same fractions, at
//! the same 200 ms spacing. A job's `field` option (a user size field) is not offered by `tetmesh::tet_mesh` and is not read.

use crate::fea::{Bcs, Cancel, Constraints, LoadDir, Progress, bcs_of, make_constraints, sym_eig, type_word, von_mises};
use crate::i18n::{F, t};
use crate::sim_materials::{G_MM, SimMaterial, read_material, tonnes_per_mm3};
use crate::surfaces::closest_on_surface;
use crate::tetmesh::{Opts, TetMesh, TetMesh10, tet_mesh, to_t10};
use crate::tetmesh_bvh::{Bvh, Face, Mesh};
use crate::thermal::{elastic_d, to_exponential1};
use crate::{cs_linalg_kernels as la, js, jv};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Instant;

pub type FR<T> = Result<T, String>;

// ---------------------------------------------------------------------------------------- rules and shapes

const GA: f64 = 0.5854101966249685;
const GB: f64 = 0.1381966011250105;
/// `GP4`: the 4-point rule (barycentric L1..L3 = x, y, z; weights × 1/6 = reference volume).
pub const GP4: [[f64; 4]; 4] = [[GB, GB, GB, 1.0 / 24.0], [GA, GB, GB, 1.0 / 24.0], [GB, GA, GB, 1.0 / 24.0], [GB, GB, GA, 1.0 / 24.0]];
/// The 4-point Gauss–Legendre rule of `tetRule`'s default.
pub const GL4: [[f64; 2]; 4] = [
    [-0.8611363115940526, 0.3478548451374538],
    [-0.3399810435848563, 0.6521451548625461],
    [0.3399810435848563, 0.6521451548625461],
    [0.8611363115940526, 0.3478548451374538],
];
const EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];
const DL: [[f64; 3]; 4] = [[-1.0, -1.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// `tetRule(gl)`: the collapsed (Duffy / Stroud conical product) Gauss–Legendre rule on the unit tet: n³ points `[x, y, z, w]`.
pub fn tet_rule(gl: &[[f64; 2]]) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for [a, wa] in gl {
        for [b, wb] in gl {
            for [c, wc] in gl {
                let (u, v, w) = ((a + 1.0) / 2.0, (b + 1.0) / 2.0, (c + 1.0) / 2.0);
                out.push([u, v * (1.0 - u), w * (1.0 - u) * (1.0 - v), wa * wb * wc / 8.0 * (1.0 - u).powi(2) * (1.0 - v)]);
            }
        }
    }
    out
}
/// `RULE64`.
pub fn rule64() -> &'static [[f64; 4]] {
    static R: OnceLock<Vec<[f64; 4]>> = OnceLock::new();
    R.get_or_init(|| tet_rule(&GL4))
}

/// T10 shape functions and their reference derivatives.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub n: [f64; 10],
    pub dn: [[f64; 3]; 10],
}
/// `t10Shape(x, y, z)`.
pub fn t10_shape(x: f64, y: f64, z: f64) -> Shape {
    let l = [1.0 - x - y - z, x, y, z];
    let mut n = [0.0; 10];
    let mut dn = [[0.0; 3]; 10];
    for i in 0..4 {
        n[i] = l[i] * (2.0 * l[i] - 1.0);
        dn[i] = DL[i].map(|d| (4.0 * l[i] - 1.0) * d);
    }
    for (k, [i, j]) in EDGES.iter().enumerate() {
        n[4 + k] = 4.0 * l[*i] * l[*j];
        dn[4 + k] = [0, 1, 2].map(|c| 4.0 * (l[*i] * DL[*j][c] + l[*j] * DL[*i][c]));
    }
    Shape { n, dn }
}
/// `SH4`.
pub fn sh4() -> &'static [Shape] {
    static S: OnceLock<Vec<Shape>> = OnceLock::new();
    S.get_or_init(|| GP4.iter().map(|p| t10_shape(p[0], p[1], p[2])).collect())
}
/// `SH64`.
pub fn sh64() -> &'static [Shape] {
    static S: OnceLock<Vec<Shape>> = OnceLock::new();
    S.get_or_init(|| rule64().iter().map(|p| t10_shape(p[0], p[1], p[2])).collect())
}

/// `jac(X, el, dN, out)`: physical derivatives at a point of element `el` (`out[3·node + axis]`) and the Jacobian determinant.
pub fn jac(x: &[f64], el: &[usize], dn: &[[f64; 3]; 10], out: &mut [f64]) -> f64 {
    let (mut j00, mut j01, mut j02, mut j10, mut j11, mut j12, mut j20, mut j21, mut j22) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for a in 0..10 {
        let n = 3 * el[a];
        let d = &dn[a];
        let (px, py, pz) = (x[n], x[n + 1], x[n + 2]);
        j00 += px * d[0];
        j01 += px * d[1];
        j02 += px * d[2];
        j10 += py * d[0];
        j11 += py * d[1];
        j12 += py * d[2];
        j20 += pz * d[0];
        j21 += pz * d[1];
        j22 += pz * d[2];
    }
    let det = j00 * (j11 * j22 - j12 * j21) - j01 * (j10 * j22 - j12 * j20) + j02 * (j10 * j21 - j11 * j20);
    let id = 1.0 / det;
    let (i00, i01, i02) = ((j11 * j22 - j12 * j21) * id, (j02 * j21 - j01 * j22) * id, (j01 * j12 - j02 * j11) * id);
    let (i10, i11, i12) = ((j12 * j20 - j10 * j22) * id, (j00 * j22 - j02 * j20) * id, (j02 * j10 - j00 * j12) * id);
    let (i20, i21, i22) = ((j10 * j21 - j11 * j20) * id, (j01 * j20 - j00 * j21) * id, (j00 * j11 - j01 * j10) * id);
    for a in 0..10 {
        let d = &dn[a];
        out[3 * a] = d[0] * i00 + d[1] * i10 + d[2] * i20;
        out[3 * a + 1] = d[0] * i01 + d[1] * i11 + d[2] * i21;
        out[3 * a + 2] = d[0] * i02 + d[1] * i12 + d[2] * i22;
    }
    det
}

/// `t10Stiffness(X, el, E, D, Ke)`: the element stiffness (30×30, dofs node·3 + axis) for modulus E, D = elasticD(ν); fills `ke`,
/// returns the volume. An inverted element is the "study.tet.inverted" error.
pub fn t10_stiffness(x: &[f64], el: &[usize], e: f64, d: &[f64], ke: &mut [f64]) -> FR<f64> {
    for v in ke.iter_mut().take(900) {
        *v = 0.0;
    }
    let mut g = [0.0; 30];
    let mut db = [0.0; 180];
    let mut vol = 0.0;
    for p in 0..4 {
        let det = jac(x, el, &sh4()[p].dn, &mut g);
        if det.is_nan() || det <= 0.0 {
            return Err(t("study.tet.inverted", &[]));
        }
        let w = GP4[p][3] * det * e;
        vol += GP4[p][3] * det;
        for a in 0..10 {
            let (dx, dy, dz) = (g[3 * a], g[3 * a + 1], g[3 * a + 2]);
            for r in 0..6 {
                db[r * 30 + 3 * a] = d[r * 6] * dx + d[r * 6 + 3] * dy + d[r * 6 + 5] * dz;
                db[r * 30 + 3 * a + 1] = d[r * 6 + 1] * dy + d[r * 6 + 3] * dx + d[r * 6 + 4] * dz;
                db[r * 30 + 3 * a + 2] = d[r * 6 + 2] * dz + d[r * 6 + 4] * dy + d[r * 6 + 5] * dx;
            }
        }
        for a in 0..10 {
            let (dx, dy, dz) = (g[3 * a], g[3 * a + 1], g[3 * a + 2]);
            for j in 0..30 {
                let (c0, c1, c2, c3, c4, c5) = (db[j], db[30 + j], db[60 + j], db[90 + j], db[120 + j], db[150 + j]);
                ke[(3 * a) * 30 + j] += w * (dx * c0 + dy * c3 + dz * c5);
                ke[(3 * a + 1) * 30 + j] += w * (dy * c1 + dx * c3 + dz * c4);
                ke[(3 * a + 2) * 30 + j] += w * (dz * c2 + dy * c4 + dx * c5);
            }
        }
    }
    Ok(vol)
}

/// `t10Mass(X, el, rho, Me, Ni)`: the consistent scalar mass (10×10) for density `rho` and the shape-function integrals ∫N dV.
pub fn t10_mass(x: &[f64], el: &[usize], rho: f64, me: &mut [f64], ni: &mut [f64]) {
    for v in me.iter_mut().take(100) {
        *v = 0.0;
    }
    for v in ni.iter_mut().take(10) {
        *v = 0.0;
    }
    let mut g = [0.0; 30];
    let (r64, s64) = (rule64(), sh64());
    for p in 0..r64.len() {
        let det = jac(x, el, &s64[p].dn, &mut g);
        let w = r64[p][3] * det;
        let n = &s64[p].n;
        for a in 0..10 {
            ni[a] += w * n[a];
            let wa = rho * w * n[a];
            for b in 0..10 {
                me[a * 10 + b] += wa * n[b];
            }
        }
    }
}

/// The thermal term of `gpStress`: α and the element's 10 nodal temperature rises.
pub struct ThTerm<'a> {
    pub alpha: f64,
    pub dt: &'a [f64],
}
/// `gpStress(X, el, p, ue, E, D, sig, eps, g, th)`: stresses σ = E·D·B·ue (6) and strains ε = B·ue (6) at Gauss point `p`.
#[allow(clippy::too_many_arguments)]
pub fn gp_stress(
    x: &[f64],
    el: &[usize],
    p: usize,
    ue: &[f64],
    e: f64,
    d: &[f64],
    sig: &mut [f64],
    eps: &mut [f64],
    g: &mut [f64],
    th: Option<&ThTerm>,
) {
    jac(x, el, &sh4()[p].dn, g);
    let (mut exx, mut eyy, mut ezz, mut gxy, mut gyz, mut gzx) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for a in 0..10 {
        let (dx, dy, dz, ux, uy, uz) = (g[3 * a], g[3 * a + 1], g[3 * a + 2], ue[3 * a], ue[3 * a + 1], ue[3 * a + 2]);
        exx += dx * ux;
        eyy += dy * uy;
        ezz += dz * uz;
        gxy += dy * ux + dx * uy;
        gyz += dz * uy + dy * uz;
        gzx += dz * ux + dx * uz;
    }
    eps[0] = exx;
    eps[1] = eyy;
    eps[2] = ezz;
    eps[3] = gxy;
    eps[4] = gyz;
    eps[5] = gzx;
    let mut et = 0.0;
    if let Some(th) = th {
        let n = &sh4()[p].n;
        for a in 0..10 {
            et += n[a] * th.dt[a];
        }
        et *= th.alpha;
    }
    for r in 0..6 {
        let mut s = 0.0;
        for k in 0..6 {
            s += d[r * 6 + k] * if k < 3 { eps[k] - et } else { eps[k] };
        }
        sig[r] = e * s;
    }
}

// ---------------------------------------------------------------------------------------- the model

/// `rcm(n, ptr, adj)`: the reverse Cuthill–McKee order of a graph (CSR adjacency) → the new index of each old node.
pub fn rcm(n: usize, ptr: &[usize], adj: &[usize]) -> Vec<usize> {
    let deg: Vec<usize> = (0..n).map(|i| ptr[i + 1] - ptr[i]).collect();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    let mut by_deg: Vec<usize> = (0..n).collect();
    by_deg.sort_by(|&a, &b| deg[a].cmp(&deg[b]));
    for s0 in by_deg {
        if seen[s0] {
            continue;
        }
        let s;
        {
            let mut q = vec![s0];
            let mut sn = std::collections::HashSet::new();
            sn.insert(s0);
            let mut h = 0;
            while h < q.len() {
                for k in ptr[q[h]]..ptr[q[h] + 1] {
                    let w = adj[k];
                    if !seen[w] && !sn.contains(&w) {
                        sn.insert(w);
                        q.push(w);
                    }
                }
                h += 1;
            }
            s = q[q.len() - 1];
        }
        seen[s] = true;
        let mut q = vec![s];
        let mut h = 0;
        while h < q.len() {
            let v = q[h];
            let mut nb = Vec::new();
            for k in ptr[v]..ptr[v + 1] {
                let w = adj[k];
                if !seen[w] {
                    seen[w] = true;
                    nb.push(w);
                }
            }
            nb.sort_by(|&a, &b| deg[a].cmp(&deg[b]));
            q.extend(nb);
            h += 1;
        }
        order.extend(q);
    }
    let mut perm = vec![0usize; n];
    for i in 0..n {
        perm[order[n - 1 - i]] = i;
    }
    perm
}

/// `adjacency(n, tets10, extra)`: the node adjacency (sorted, including self) of a T10 mesh → (ptr, adj).
pub fn adjacency(n: usize, tets10: &[usize], extra: Option<&[usize]>) -> (Vec<usize>, Vec<usize>) {
    let mut sets: Vec<Vec<usize>> = vec![Vec::new(); n];
    let m = tets10.len() / 10;
    for e in 0..m {
        for a in 0..10 {
            let i = tets10[10 * e + a];
            for b in 0..10 {
                sets[i].push(tets10[10 * e + b]);
            }
        }
    }
    if let Some(extra) = extra {
        let mut k = 0;
        while k + 1 < extra.len() {
            sets[extra[k]].push(extra[k + 1]);
            sets[extra[k + 1]].push(extra[k]);
            k += 2;
        }
    }
    let mut ptr = vec![0usize; n + 1];
    for i in 0..n {
        sets[i].sort_unstable();
        sets[i].dedup();
        ptr[i + 1] = ptr[i] + sets[i].len();
    }
    let mut adj = Vec::with_capacity(ptr[n]);
    for s in &sets {
        adj.extend_from_slice(s);
    }
    (ptr, adj)
}

/// The model of a T10 mesh: renumbered (RCM), scalar lower CSR pattern of K (3 dofs per node).
#[derive(Clone, Debug)]
pub struct TetModel {
    pub x: Vec<f64>,
    pub tets10: Vec<usize>,
    /// nodes
    pub n: usize,
    /// dofs (3n)
    pub nn: usize,
    /// old → new node number
    pub perm: Vec<usize>,
    pub rp: Vec<usize>,
    pub col: Vec<usize>,
    pub node_ptr: Vec<usize>,
    pub node_adj: Vec<usize>,
    pub btri6: Option<Vec<usize>>,
    pub bface: Vec<i32>,
    pub corners: usize,
}

/// `makeTetModel(t10, { extraPairs })`.
pub fn make_tet_model(t10: &TetMesh10, extra_pairs: Option<&[usize]>) -> TetModel {
    let n = t10.nodes.len() / 3;
    let (ptr, adj) = adjacency(n, &t10.tets10, extra_pairs);
    let perm = rcm(n, &ptr, &adj);
    let mut x = vec![0.0; 3 * n];
    for i in 0..n {
        x[3 * perm[i]] = t10.nodes[3 * i];
        x[3 * perm[i] + 1] = t10.nodes[3 * i + 1];
        x[3 * perm[i] + 2] = t10.nodes[3 * i + 2];
    }
    let tets10: Vec<usize> = t10.tets10.iter().map(|&v| perm[v]).collect();
    let extra: Option<Vec<usize>> = extra_pairs.map(|e| e.iter().map(|&v| perm[v]).collect());
    let (ptr, adj) = adjacency(n, &tets10, extra.as_deref());
    let mut node_ptr = vec![0usize; n + 1];
    for i in 0..n {
        let mut c = 0;
        for k in ptr[i]..ptr[i + 1] {
            if adj[k] <= i {
                c += 1;
            }
        }
        node_ptr[i + 1] = node_ptr[i] + c;
    }
    let mut node_adj = vec![0usize; node_ptr[n]];
    let mut w = 0;
    for i in 0..n {
        for k in ptr[i]..ptr[i + 1] {
            if adj[k] <= i {
                node_adj[w] = adj[k];
                w += 1;
            }
        }
    }
    let nn = 3 * n;
    let mut rp = vec![0usize; nn + 1];
    for a in 0..n {
        let nl = node_ptr[a + 1] - node_ptr[a] - 1;
        for i in 0..3 {
            rp[3 * a + i + 1] = rp[3 * a + i] + 3 * nl + i + 1;
        }
    }
    let mut col = vec![0usize; rp[nn]];
    for a in 0..n {
        for i in 0..3 {
            let mut w = rp[3 * a + i];
            for k in node_ptr[a]..node_ptr[a + 1] - 1 {
                let b = node_adj[k];
                col[w] = 3 * b;
                col[w + 1] = 3 * b + 1;
                col[w + 2] = 3 * b + 2;
                w += 3;
            }
            for j in 0..=i {
                col[w] = 3 * a + j;
                w += 1;
            }
        }
    }
    let btri6 = if t10.btri6.is_empty() { None } else { Some(t10.btri6.iter().map(|&v| perm[v]).collect()) };
    TetModel { x, tets10, n, nn, perm, rp, col, node_ptr, node_adj, btri6, bface: t10.linear.bface.clone(), corners: t10.corners }
}

/// `entry(model, a, i, b, j)`: the position of entry (row 3a+i, column 3b+j, b ≤ a) in the CSR values.
pub fn entry(model: &TetModel, a: usize, i: usize, b: usize, j: usize) -> FR<usize> {
    let (np, na, rp) = (&model.node_ptr, &model.node_adj, &model.rp);
    if b == a {
        return Ok(rp[3 * a + i] + 3 * (np[a + 1] - np[a] - 1) + j);
    }
    let mut lo = np[a] as isize;
    let mut hi = np[a + 1] as isize - 2;
    while lo <= hi {
        let m = (lo + hi) >> 1;
        let v = na[m as usize];
        if v < b {
            lo = m + 1;
        } else if v > b {
            hi = m - 1;
        } else {
            return Ok(rp[3 * a + i] + 3 * (m as usize - np[a]) + j);
        }
    }
    Err("internal: entry not in the pattern".to_string())
}

/// `nodeEntry(model, a, b)`: the position of node pair (a, b ≤ a) in the node graph.
pub fn node_entry(model: &TetModel, a: usize, b: usize) -> FR<usize> {
    let (np, na) = (&model.node_ptr, &model.node_adj);
    let mut lo = np[a] as isize;
    let mut hi = np[a + 1] as isize - 1;
    while lo <= hi {
        let m = (lo + hi) >> 1;
        let v = na[m as usize];
        if v < b {
            lo = m + 1;
        } else if v > b {
            hi = m - 1;
        } else {
            return Ok(m as usize);
        }
    }
    Err("internal: node entry".to_string())
}

/// What `assemble` returns.
pub struct Assembled {
    pub k: Vec<f64>,
    pub vol: f64,
    pub m: Option<Vec<f64>>,
    pub node_vol_n: Vec<f64>,
}
/// `assemble(model, E, nu, { rho, mass, onProgress })`: K (lower CSR values), the volume, and the node mass when asked.
pub fn assemble(model: &TetModel, e: f64, nu: f64, rho: f64, mass: bool, mut on_progress: Option<&mut dyn FnMut(f64)>) -> FR<Assembled> {
    let d = elastic_d(nu);
    let mut k = vec![0.0; model.col.len()];
    let m = model.tets10.len() / 10;
    let mut ke = vec![0.0; 900];
    let mut el = [0usize; 10];
    let mut mv = if mass { Some(vec![0.0; model.node_adj.len()]) } else { None };
    let mut me = [0.0; 100];
    let mut ni = [0.0; 10];
    let mut node_vol_n = vec![0.0; model.n];
    let mut vol = 0.0;
    let mut t0 = Instant::now();
    for ei in 0..m {
        for a in 0..10 {
            el[a] = model.tets10[10 * ei + a];
        }
        vol += t10_stiffness(&model.x, &el, e, &d, &mut ke)?;
        scatter_ke(model, &mut k, &el, &ke)?;
        if mass || rho != 0.0 {
            t10_mass(&model.x, &el, if rho != 0.0 { rho } else { 1.0 }, &mut me, &mut ni);
            for a in 0..10 {
                node_vol_n[el[a]] += ni[a];
            }
            if let Some(mv) = mv.as_mut() {
                for a in 0..10 {
                    for b in 0..10 {
                        let (na, nb) = (el[a], el[b]);
                        if nb > na {
                            continue;
                        }
                        mv[node_entry(model, na, nb)?] += me[a * 10 + b];
                    }
                }
            }
        }
        if let Some(p) = on_progress.as_deref_mut() {
            if t0.elapsed().as_millis() > 200 {
                t0 = Instant::now();
                p(ei as f64 / m as f64);
            }
        }
    }
    Ok(Assembled { k, vol, m: mv, node_vol_n })
}

/// `scatterKe(model, K, el, Ke)`: add a 30×30 element matrix into the lower CSR values.
pub fn scatter_ke(model: &TetModel, k: &mut [f64], el: &[usize], ke: &[f64]) -> FR<()> {
    for a in 0..10 {
        for b in 0..10 {
            let (na, nb) = (el[a], el[b]);
            if nb > na {
                continue;
            }
            for i in 0..3 {
                for j in 0..3 {
                    if nb == na && j > i {
                        continue;
                    }
                    k[entry(model, na, i, nb, j)?] += ke[(3 * a + i) * 30 + 3 * b + j];
                }
            }
        }
    }
    Ok(())
}

/// `symMul(model, V, x, y)`: y = A x for a symmetric matrix stored as lower scalar CSR.
pub fn sym_mul(model: &TetModel, v: &[f64], x: &[f64], y: &mut [f64]) {
    let (rp, col) = (&model.rp, &model.col);
    for o in y.iter_mut() {
        *o = 0.0;
    }
    for r in 0..model.nn {
        let mut s = 0.0;
        let xr = x[r];
        let e = rp[r + 1] - 1;
        for k in rp[r]..e {
            let c = col[k];
            s += v[k] * x[c];
            y[c] += v[k] * xr;
        }
        y[r] += s + v[rp[r + 1] - 1] * xr;
    }
}
/// `massMul(model, Mv, x, y)`: y = M x for the node mass (scalar per node pair, × I₃).
pub fn mass_mul(model: &TetModel, mv: &[f64], x: &[f64], y: &mut [f64]) {
    let (np, na) = (&model.node_ptr, &model.node_adj);
    for o in y.iter_mut() {
        *o = 0.0;
    }
    for a in 0..model.n {
        let (xa0, xa1, xa2) = (x[3 * a], x[3 * a + 1], x[3 * a + 2]);
        for k in np[a]..np[a + 1] - 1 {
            let (b, v) = (na[k], mv[k]);
            y[3 * a] += v * x[3 * b];
            y[3 * a + 1] += v * x[3 * b + 1];
            y[3 * a + 2] += v * x[3 * b + 2];
            y[3 * b] += v * xa0;
            y[3 * b + 1] += v * xa1;
            y[3 * b + 2] += v * xa2;
        }
        let d = mv[np[a + 1] - 1];
        y[3 * a] += d * xa0;
        y[3 * a + 1] += d * xa1;
        y[3 * a + 2] += d * xa2;
    }
}

// ---------------------------------------------------------------------------------------- constraints and the solver

/// `projectors(model, cons)`: per-node projectors from `make_constraints`.
pub struct Projectors {
    pub has: Vec<bool>,
    pub p: Vec<f64>,
    n: usize,
}
impl Projectors {
    pub fn new(model: &TetModel, cons: &Constraints) -> Projectors {
        let mut has = vec![false; model.n];
        let mut p = vec![0.0; 9 * model.n];
        for (m, &nd) in cons.nodes.iter().enumerate() {
            has[nd] = true;
            p[9 * nd..9 * nd + 9].copy_from_slice(&cons.p[9 * m..9 * m + 9]);
        }
        Projectors { has, p, n: model.n }
    }
    /// `proj(v)`: v ← P v at each constrained node.
    pub fn proj(&self, v: &mut [f64]) {
        for a in 0..self.n {
            if !self.has[a] {
                continue;
            }
            let (d, p) = (3 * a, 9 * a);
            let (x, y, z) = (v[d], v[d + 1], v[d + 2]);
            let q = &self.p;
            v[d] = q[p] * x + q[p + 1] * y + q[p + 2] * z;
            v[d + 1] = q[p + 3] * x + q[p + 4] * y + q[p + 5] * z;
            v[d + 2] = q[p + 6] * x + q[p + 7] * y + q[p + 8] * z;
        }
    }
}

/// `projectedK(model, K, pj, alpha)`: K̃ = PKP + α(I − P) as lower CSR values (a copy).
pub fn projected_k(model: &TetModel, k: &[f64], pj: &Projectors, alpha: f64) -> FR<Vec<f64>> {
    let mut kt = k.to_vec();
    let mut blk = [0.0; 9];
    let mut tt = [0.0; 9];
    let i3 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let pm = |a: usize| -> [f64; 9] {
        if pj.has[a] {
            let mut o = [0.0; 9];
            o.copy_from_slice(&pj.p[9 * a..9 * a + 9]);
            o
        } else {
            i3
        }
    };
    for a in 0..model.n {
        for kk in model.node_ptr[a]..model.node_ptr[a + 1] {
            let b = model.node_adj[kk];
            if !pj.has[a] && !pj.has[b] {
                continue;
            }
            let diag = a == b;
            for i in 0..3 {
                for j in 0..3 {
                    blk[3 * i + j] = if diag && j > i { kt[entry(model, a, j, a, i)?] } else { kt[entry(model, a, i, b, j)?] };
                }
            }
            let (pa, pb) = (pm(a), pm(b));
            for i in 0..3 {
                for j in 0..3 {
                    let mut s = 0.0;
                    for k2 in 0..3 {
                        s += blk[3 * i + k2] * pb[3 * k2 + j];
                    }
                    tt[3 * i + j] = s;
                }
            }
            for i in 0..3 {
                for j in 0..3 {
                    let mut s = 0.0;
                    for k2 in 0..3 {
                        s += pa[3 * i + k2] * tt[3 * k2 + j];
                    }
                    blk[3 * i + j] = s;
                }
            }
            if diag {
                for i in 0..3 {
                    for j in 0..3 {
                        blk[3 * i + j] += alpha * ((if i == j { 1.0 } else { 0.0 }) - pa[3 * i + j]);
                    }
                }
            }
            for i in 0..3 {
                for j in 0..3 {
                    if diag && j > i {
                        continue;
                    }
                    let at = entry(model, a, i, b, j)?;
                    kt[at] = blk[3 * i + j];
                }
            }
        }
    }
    Ok(kt)
}

/// `ic0(model, A)`: IC(0) of a lower-CSR SPD matrix with a diagonal shift raised on breakdown → (L, shift).
pub fn ic0(model: &TetModel, a: &[f64]) -> FR<(Vec<f64>, f64)> {
    let (rp, col, n) = (&model.rp, &model.col, model.nn);
    let diag_idx: Vec<usize> = (0..n).map(|r| rp[r + 1] - 1).collect();
    let mut w = vec![0.0; n];
    let mut shift = 0.0;
    for _attempt in 0..12 {
        let mut l = a.to_vec();
        if shift != 0.0 {
            for r in 0..n {
                l[diag_idx[r]] *= 1.0 + shift;
            }
        }
        let mut ok = true;
        for i in 0..n {
            if !ok {
                break;
            }
            let (s0, s1) = (rp[i], rp[i + 1] - 1);
            for k in s0..s1 {
                w[col[k]] = l[k];
            }
            for k in s0..s1 {
                let c = col[k];
                let mut s = w[c];
                for q in rp[c]..rp[c + 1] - 1 {
                    s -= w[col[q]] * l[q];
                }
                s /= l[diag_idx[c]];
                w[c] = s;
                l[k] = s;
            }
            let mut d = l[s1];
            for k in s0..s1 {
                d -= l[k] * l[k];
            }
            for k in s0..s1 {
                w[col[k]] = 0.0;
            }
            if d.is_nan() || d <= 1e-14 * a[s1].abs() {
                ok = false;
                break;
            }
            l[s1] = d.sqrt();
        }
        if ok {
            return Ok((l, shift));
        }
        shift = if shift != 0.0 { shift * 4.0 } else { 1e-3 };
    }
    Err(t("study.tet.precond_failed", &[]))
}
/// `icSolve(model, L, r, z)`: z = (L Lᵀ)⁻¹ r.
pub fn ic_solve(model: &TetModel, l: &[f64], r: &[f64], z: &mut [f64]) {
    let (rp, col, n) = (&model.rp, &model.col, model.nn);
    for i in 0..n {
        let mut s = r[i];
        for k in rp[i]..rp[i + 1] - 1 {
            s -= l[k] * z[col[k]];
        }
        z[i] = s / l[rp[i + 1] - 1];
    }
    for i in (0..n).rev() {
        z[i] /= l[rp[i + 1] - 1];
        let zi = z[i];
        for k in rp[i]..rp[i + 1] - 1 {
            z[col[k]] -= l[k] * zi;
        }
    }
}

enum PrecKind {
    Ic(Vec<f64>),
    Amg(la::Prec),
}
/// The operator and preconditioner of a constrained model.
pub struct System {
    pub pj: Projectors,
    pub alpha: f64,
    pub kt: Vec<f64>,
    /// "ic0" or "amg"
    pub kind: String,
    /// the IC(0) diagonal shift (0 for AMG)
    pub shift: f64,
    /// (n, nnz) of each AMG level
    pub levels: Vec<(usize, usize)>,
    prec: PrecKind,
    tmp: Vec<f64>,
}
impl System {
    /// `apply(x, y)`: y = K̃ x.
    pub fn apply(&self, model: &TetModel, x: &[f64], y: &mut [f64]) {
        sym_mul(model, &self.kt, x, y);
    }
    /// `prec(r, z)`: z = M⁻¹ r on the admissible space.
    pub fn prec(&mut self, model: &TetModel, r: &[f64], z: &mut [f64]) {
        self.tmp.copy_from_slice(r);
        self.pj.proj(&mut self.tmp);
        match &mut self.prec {
            PrecKind::Ic(l) => ic_solve(model, l, &self.tmp, z),
            PrecKind::Amg(p) => p.apply(&self.tmp, z),
        }
        self.pj.proj(z);
    }
}

/// `system(model, K, cons, { prec })`: `prec` "amg" (default above 5000 dofs: smoothed aggregation, rigid motions as the near-null
/// space) or "ic0".
pub fn system(model: &TetModel, k: &[f64], cons: &Constraints, prec: Option<&str>) -> FR<System> {
    let pj = Projectors::new(model, cons);
    let mut dsum = 0.0;
    for r in 0..model.nn {
        dsum += k[model.rp[r + 1] - 1];
    }
    let alpha = dsum / model.nn as f64;
    let kt = projected_k(model, k, &pj, alpha)?;
    let kind = prec.unwrap_or(if model.nn > 5000 { "amg" } else { "ic0" });
    let tmp = vec![0.0; model.nn];
    if kind == "ic0" {
        let (l, shift) = ic0(model, &kt)?;
        return Ok(System { pj, alpha, kt, kind: "ic0".into(), shift, levels: Vec::new(), prec: PrecKind::Ic(l), tmp });
    }
    let a = la::full_from_lower(model.nn, &model.rp, &model.col, &kt);
    let x = &model.x;
    let groups: Vec<usize> = (0..=model.n).map(|i| 3 * i).collect();
    let mut c = [0.0; 3];
    for i in 0..model.n {
        for (ax, cv) in c.iter_mut().enumerate() {
            *cv += x[3 * i + ax] / model.n as f64;
        }
    }
    let b: Vec<Vec<f64>> = (0..6)
        .map(|k| {
            let mut v = vec![0.0; model.nn];
            for i in 0..model.n {
                let (px, py, pz) = (x[3 * i] - c[0], x[3 * i + 1] - c[1], x[3 * i + 2] - c[2]);
                if k < 3 {
                    v[3 * i + k] = 1.0;
                } else if k == 3 {
                    v[3 * i + 1] = -pz;
                    v[3 * i + 2] = py;
                } else if k == 4 {
                    v[3 * i] = pz;
                    v[3 * i + 2] = -px;
                } else {
                    v[3 * i] = -py;
                    v[3 * i + 1] = px;
                }
            }
            pj.proj(&mut v);
            v
        })
        .collect();
    let amg = la::build_amg(&a, &groups, &b);
    let levels = amg.levels.clone();
    Ok(System { pj, alpha, kt, kind: "amg".into(), shift: 0.0, levels, prec: PrecKind::Amg(amg), tmp })
}

/// What `tetPCG` returns.
pub struct Pcg {
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
}
/// Options of `tetPCG`.
pub struct PcgOpts<'a> {
    pub tol: f64,
    pub max_iter: usize,
    pub x0: Option<&'a [f64]>,
    pub label: &'a str,
}
impl Default for PcgOpts<'_> {
    fn default() -> Self {
        PcgOpts { tol: 1e-9, max_iter: 0, x0: None, label: "Solving" }
    }
}
/// `tetPCG(model, sys, f, opts)`: preconditioned CG on K̃ u = P f.
pub fn tet_pcg(model: &TetModel, sys: &mut System, f: &[f64], o: &PcgOpts, mut on_progress: Progress, cancelled: Cancel) -> FR<Pcg> {
    let n = model.nn;
    let mut u = o.x0.map(|x| x.to_vec()).unwrap_or_else(|| vec![0.0; n]);
    let mut b = f.to_vec();
    sys.pj.proj(&mut b);
    sys.pj.proj(&mut u);
    let mut bn = 0.0;
    for v in &b {
        bn += v * v;
    }
    let bn = f64::sqrt(bn);
    if bn == 0.0 {
        return Ok(Pcg { u: vec![0.0; n], iterations: 0, residual: 0.0, converged: true });
    }
    let (mut r, mut z, mut p, mut q) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    sys.apply(model, &u, &mut q);
    for i in 0..n {
        r[i] = b[i] - q[i];
    }
    sys.pj.proj(&mut r);
    sys.prec(model, &r, &mut z);
    p.copy_from_slice(&z);
    let mut rz = 0.0;
    for i in 0..n {
        rz += r[i] * z[i];
    }
    let cap = if o.max_iter != 0 { o.max_iter as f64 } else { js::max(1000.0, 4.0 * (n as f64).sqrt() * 10.0) };
    let mut it = 0usize;
    let mut res = 1.0;
    let mut t0 = Instant::now();
    while (it as f64) < cap {
        let mut rn = 0.0;
        for v in &r {
            rn += v * v;
        }
        res = rn.sqrt() / bn;
        if res < o.tol {
            break;
        }
        if let Some(pg) = on_progress.as_deref_mut() {
            if t0.elapsed().as_millis() > 200 {
                t0 = Instant::now();
                pg(js::min(0.99, res.ln() / o.tol.ln()), &format!("{}: iteration {it}, residual {}", o.label, to_exponential1(res)));
            }
        }
        if let Some(c) = cancelled {
            if (it & 15) == 0 && c() {
                return Err("Canceled".to_string());
            }
        }
        sys.apply(model, &p, &mut q);
        sys.pj.proj(&mut q);
        let mut pq = 0.0;
        for i in 0..n {
            pq += p[i] * q[i];
        }
        if pq.is_nan() || pq <= 0.0 {
            break;
        }
        let a = rz / pq;
        for i in 0..n {
            u[i] += a * p[i];
            r[i] -= a * q[i];
        }
        sys.prec(model, &r, &mut z);
        let mut rz2 = 0.0;
        for i in 0..n {
            rz2 += r[i] * z[i];
        }
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        it += 1;
    }
    Ok(Pcg { u, iterations: it, residual: res, converged: res < o.tol })
}

// ---------------------------------------------------------------------------------------- boundary conditions

/// `TRI6`: the 6-point degree-4 triangle rule (Dunavant): `[L0, L1, L2, w]` (w sums to 1).
pub fn tri6() -> [[f64; 4]; 6] {
    let (a, b, wa, wb) = (0.445948490915965, 0.091576213509771, 0.223381589678011, 0.109951743655322);
    [
        [a, a, 1.0 - 2.0 * a, wa],
        [a, 1.0 - 2.0 * a, a, wa],
        [1.0 - 2.0 * a, a, a, wa],
        [b, b, 1.0 - 2.0 * b, wb],
        [b, 1.0 - 2.0 * b, b, wb],
        [1.0 - 2.0 * b, b, b, wb],
    ]
}
/// `t6(L1, L2)`: T6 at barycentric L: (N, dN/dL1, dN/dL2) with L0 = 1 − L1 − L2.
pub fn t6(l1: f64, l2: f64) -> ([f64; 6], [f64; 6], [f64; 6]) {
    let l0 = 1.0 - l1 - l2;
    let n = [l0 * (2.0 * l0 - 1.0), l1 * (2.0 * l1 - 1.0), l2 * (2.0 * l2 - 1.0), 4.0 * l0 * l1, 4.0 * l1 * l2, 4.0 * l2 * l0];
    let d1 = [-(4.0 * l0 - 1.0), 4.0 * l1 - 1.0, 0.0, 4.0 * (l0 - l1), 4.0 * l2, -4.0 * l2];
    let d2 = [-(4.0 * l0 - 1.0), 0.0, 4.0 * l2 - 1.0, -4.0 * l1, 4.0 * l1, 4.0 * (l0 - l2)];
    (n, d1, d2)
}
/// `faceIntegrate(model, t, fn)`: over boundary T6 triangle `t`, `f(N, normal (outward, |n| = area density), point, nodes)` per rule point.
pub fn face_integrate(model: &TetModel, tri: usize, f: &mut dyn FnMut(&[f64; 6], [f64; 3], [f64; 3], &[usize])) {
    let Some(b6) = &model.btri6 else { return };
    let x = &model.x;
    let v = &b6[6 * tri..6 * tri + 6];
    for [_, l1, l2, w] in tri6() {
        let (n, d1, d2) = t6(l1, l2);
        let (mut a, mut b, mut p) = ([0.0; 3], [0.0; 3], [0.0; 3]);
        for k in 0..6 {
            for c in 0..3 {
                let xv = x[3 * v[k] + c];
                a[c] += d1[k] * xv;
                b[c] += d2[k] * xv;
                p[c] += n[k] * xv;
            }
        }
        let nn = [(a[1] * b[2] - a[2] * b[1]) * w / 2.0, (a[2] * b[0] - a[0] * b[2]) * w / 2.0, (a[0] * b[1] - a[1] * b[0]) * w / 2.0];
        f(&n, nn, p, v);
    }
}

/// A support or load group of the result.
#[derive(Clone, Debug)]
pub struct TetGroup {
    pub kind: String,
    pub nodes: Vec<usize>,
    pub area: Option<f64>,
    pub exact_area: Option<f64>,
}
/// What `tetBoundaryConditions` returns.
pub struct TetBc {
    pub f: Vec<f64>,
    pub cons: Constraints,
    pub load_total: [f64; 3],
    pub constraints: Vec<TetGroup>,
    pub loads: Vec<TetGroup>,
}
/// The options of `tetBoundaryConditions`.
#[derive(Default)]
pub struct BcOpts<'a> {
    pub density: f64,
    pub exact_area: Option<&'a [f64]>,
    pub node_vol_n: Option<&'a [f64]>,
    pub faces: Option<&'a [Face]>,
}

fn hyp(v: &[f64; 3]) -> f64 {
    js::hypot3(v[0], v[1], v[2])
}
fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

/// `tetBoundaryConditions(model, bcs, { density, exactArea, nodeVolN, faces })`.
pub fn tet_boundary_conditions(model: &TetModel, bcs: &Bcs, o: &BcOpts) -> FR<TetBc> {
    let nn = model.nn;
    let mut f = vec![0.0; nn];
    let nb = model.btri6.as_ref().map_or(0, |b| b.len() / 6);
    let mut node_dirs: Vec<(usize, Vec<[f64; 3]>)> = Vec::new();
    let mut node_at: HashMap<usize, usize> = HashMap::new();
    let mut groups_c: Vec<TetGroup> = Vec::new();
    let mut groups_l: Vec<TetGroup> = Vec::new();
    let tris_of = |faces: &[f64]| -> Vec<usize> { (0..nb).filter(|&t| faces.iter().any(|&fv| fv == f64::from(model.bface[t]))).collect() };
    let mesh_area = |tris: &[usize]| -> f64 {
        let mut a = 0.0;
        for &t in tris {
            face_integrate(model, t, &mut |_, n, _, _| {
                a += hyp(&n);
            });
        }
        a
    };
    let x = &model.x;
    let exact_dist = |p: [f64; 3], fi: usize| -> Option<f64> {
        let r = o.faces.and_then(|fs| fs.get(fi))?;
        if r.ty == "plane" {
            if let (Some(n), Some(org)) = (r.n, r.o) {
                return Some(((p[0] - org[0]) * n[0] + (p[1] - org[1]) * n[1] + (p[2] - org[2]) * n[2]).abs());
            }
        }
        if r.ty == "cylinder" {
            if let Some((org, a)) = r.axis {
                if r.r > 0.0 {
                    let q = [p[0] - org[0], p[1] - org[1], p[2] - org[2]];
                    let tt = q[0] * a[0] + q[1] * a[1] + q[2] * a[2];
                    return Some((js::hypot3(q[0] - tt * a[0], q[1] - tt * a[1], q[2] - tt * a[2]) - r.r).abs());
                }
            }
        }
        r.surf.as_ref().map(|s| closest_on_surface(s, p).d)
    };
    for c in &bcs.constraints {
        let mut normals: Vec<(usize, Vec<(i32, [f64; 3])>)> = Vec::new();
        let mut nrm_at: HashMap<usize, usize> = HashMap::new();
        let nodes: Vec<usize>;
        if let Some(ns) = &c.nodes {
            nodes = ns.clone();
        } else {
            let tris = tris_of(&c.faces);
            let b6 = model.btri6.as_deref().unwrap_or(&[]);
            for &tr in &tris {
                let v = &b6[6 * tr..6 * tr + 6];
                let fi = model.bface[tr];
                let mut hl = 0.0;
                for k in 0..3 {
                    let (a, b) = (v[k], v[(k + 1) % 3]);
                    hl += js::hypot3(x[3 * a] - x[3 * b], x[3 * a + 1] - x[3 * b + 1], x[3 * a + 2] - x[3 * b + 2]) / 3.0;
                }
                let pts = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]];
                for (k, [l1, l2]) in pts.iter().enumerate() {
                    let p = [x[3 * v[k]], x[3 * v[k] + 1], x[3 * v[k] + 2]];
                    let fiu = usize::try_from(fi).unwrap_or(usize::MAX);
                    let dist = exact_dist(p, fiu);
                    if let Some(d) = dist {
                        if d > 2e-3 * hl {
                            continue;
                        }
                    }
                    let (_, d1, d2) = t6(*l1, *l2);
                    let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
                    for q in 0..6 {
                        for cc in 0..3 {
                            let xv = x[3 * v[q] + cc];
                            a[cc] += d1[q] * xv;
                            b[cc] += d2[q] * xv;
                        }
                    }
                    let mut n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                    let r = o.faces.and_then(|fs| fs.get(fiu));
                    let nl = or1(hyp(&n));
                    if let Some(r) = r {
                        let sg = |d: f64| if d == 0.0 || d.is_nan() { 1.0 } else { js::sign(d) };
                        if r.ty == "plane" && r.n.is_some() {
                            let rn = r.n.unwrap_or([0.0; 3]);
                            let s = sg(n[0] * rn[0] + n[1] * rn[1] + n[2] * rn[2]);
                            n = [s * rn[0] * nl, s * rn[1] * nl, s * rn[2] * nl];
                        } else if r.ty == "cylinder" && r.axis.is_some() {
                            let (org, ad) = r.axis.unwrap_or(([0.0; 3], [0.0; 3]));
                            let q = [p[0] - org[0], p[1] - org[1], p[2] - org[2]];
                            let tt = q[0] * ad[0] + q[1] * ad[1] + q[2] * ad[2];
                            let rad = [q[0] - tt * ad[0], q[1] - tt * ad[1], q[2] - tt * ad[2]];
                            let rl = or1(hyp(&rad));
                            let s = sg(n[0] * rad[0] + n[1] * rad[1] + n[2] * rad[2]);
                            n = [s * rad[0] / rl * nl, s * rad[1] / rl * nl, s * rad[2] / rl * nl];
                        } else if let Some(sf) = &r.surf {
                            let sn = closest_on_surface(sf, p).n;
                            let s = sg(n[0] * sn[0] + n[1] * sn[1] + n[2] * sn[2]);
                            n = [s * sn[0] * nl, s * sn[1] * nl, s * sn[2] * nl];
                        }
                    }
                    let ni = *nrm_at.entry(v[k]).or_insert_with(|| {
                        normals.push((v[k], Vec::new()));
                        normals.len() - 1
                    });
                    let m = &mut normals[ni].1;
                    match m.iter_mut().find(|(ff, _)| *ff == fi) {
                        Some((_, sm)) => *sm = [sm[0] + n[0], sm[1] + n[1], sm[2] + n[2]],
                        None => m.push((fi, [n[0], n[1], n[2]])),
                    }
                }
            }
            nodes = normals.iter().map(|(nd, _)| *nd).collect();
        }
        if nodes.is_empty() {
            return Err(t("study.tet.constraint_no_nodes", &[("type", F::S(type_word(&c.kind)))]));
        }
        for &nd in &nodes {
            let li = *node_at.entry(nd).or_insert_with(|| {
                node_dirs.push((nd, Vec::new()));
                node_dirs.len() - 1
            });
            if c.kind == "fixed" {
                let axes: Vec<usize> = c.axes.clone().unwrap_or_else(|| vec![0, 1, 2]);
                for a in axes {
                    node_dirs[li].1.push([0, 1, 2].map(|b| if a == b { 1.0 } else { 0.0 }));
                }
            } else if let Some(&ni) = nrm_at.get(&nd) {
                for (_, n) in &normals[ni].1 {
                    let l = or1(hyp(n));
                    node_dirs[li].1.push([n[0] / l, n[1] / l, n[2] / l]);
                }
            }
        }
        groups_c.push(TetGroup { kind: c.kind.clone(), nodes, area: None, exact_area: None });
    }
    let mut total = [0.0; 3];
    for l in &bcs.loads {
        if l.kind == "gravity" {
            let d: Vec<f64> = match &l.dir {
                LoadDir::Vec(v) => v.clone(),
                LoadDir::Normal => vec![f64::NAN; 3],
                LoadDir::Unset => vec![0.0, -1.0, 0.0],
            };
            let dl = or1(js::hypot3(
                d.first().copied().unwrap_or(f64::NAN),
                d.get(1).copied().unwrap_or(f64::NAN),
                d.get(2).copied().unwrap_or(f64::NAN),
            ));
            let g = l.g.unwrap_or(G_MM);
            let nv = o.node_vol_n.ok_or_else(|| "nodeVolN missing".to_string())?;
            for a in 0..model.n {
                for c in 0..3 {
                    let v = o.density * g * nv[a] * d.get(c).copied().unwrap_or(f64::NAN) / dl;
                    f[3 * a + c] += v;
                    total[c] += v;
                }
            }
            groups_l.push(TetGroup { kind: "gravity".into(), nodes: Vec::new(), area: None, exact_area: None });
            continue;
        }
        let tris = if l.nodes.is_some() { Vec::new() } else { tris_of(l.faces.as_deref().unwrap_or(&[])) };
        if tris.is_empty() {
            return Err(t("study.tet.load_no_faces", &[("type", F::S(type_word(&l.kind)))]));
        }
        let area = mesh_area(&tris);
        let mut nodes: Vec<usize> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let vec_dir: Option<Vec<f64>> = match &l.dir {
            LoadDir::Vec(d) if l.kind == "force" => {
                let h = or1(js::hypot(d));
                Some(d.iter().map(|v| v / h).collect())
            }
            _ => None,
        };
        for &tr in &tris {
            face_integrate(model, tr, &mut |nv, n, _p, v| {
                let ln = or1(hyp(&n));
                let tr_v: [f64; 3] = if l.kind == "force" {
                    match &vec_dir {
                        Some(vd) => [0, 1, 2].map(|c| vd.get(c).copied().unwrap_or(f64::NAN) * l.total / area),
                        None => n.map(|x| -x / ln * l.total / area),
                    }
                } else {
                    n.map(|x| -x / ln * l.p)
                };
                let da = hyp(&n);
                for k in 0..6 {
                    if seen.insert(v[k]) {
                        nodes.push(v[k]);
                    }
                    for c in 0..3 {
                        let val = nv[k] * tr_v[c] * da;
                        f[3 * v[k] + c] += val;
                        total[c] += val;
                    }
                }
            });
        }
        let exact = match (o.exact_area, &l.faces) {
            (Some(ea), Some(fs)) => {
                let mut s = 0.0;
                for &fi in fs {
                    let add = if fi >= 0.0 && fi.fract() == 0.0 { ea.get(fi as usize).copied().unwrap_or(0.0) } else { 0.0 };
                    s += if add == 0.0 || add.is_nan() { 0.0 } else { add };
                }
                Some(s)
            }
            _ => None,
        };
        groups_l.push(TetGroup { kind: l.kind.clone(), nodes, area: Some(area), exact_area: exact });
    }
    Ok(TetBc { f, cons: make_constraints(&node_dirs), load_total: total, constraints: groups_c, loads: groups_l })
}

/// `tetRigidCheck(model, cons)`: is the body held? → None, or the free motions in words.
pub fn tet_rigid_check(model: &TetModel, cons: &Constraints) -> Option<Vec<String>> {
    let x = &model.x;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for i in 0..model.n {
        for a in 0..3 {
            lo[a] = js::min(lo[a], x[3 * i + a]);
            hi[a] = js::max(hi[a], x[3 * i + a]);
        }
    }
    let c = [0, 1, 2].map(|a| (lo[a] + hi[a]) / 2.0);
    let l = or1(js::max(js::max(hi[0] - lo[0], hi[1] - lo[1]), hi[2] - lo[2]));
    let mut g = [0.0; 36];
    for m in 0..cons.nodes.len() {
        let nd = cons.nodes[m];
        let p = [0, 1, 2].map(|a| (x[3 * nd + a] - c[a]) / l);
        let r = [[1.0, 0.0, 0.0, 0.0, p[2], -p[1]], [0.0, 1.0, 0.0, -p[2], 0.0, p[0]], [0.0, 0.0, 1.0, p[1], -p[0], 0.0]];
        for q in &cons.dirs[m] {
            let rr: [f64; 6] = [0, 1, 2, 3, 4, 5].map(|k| q[0] * r[0][k] + q[1] * r[1][k] + q[2] * r[2][k]);
            for i in 0..6 {
                for j in 0..6 {
                    g[i * 6 + j] += rr[i] * rr[j];
                }
            }
        }
    }
    let (values, vectors) = sym_eig(&g, 6);
    let big = values.iter().copied().fold(1e-30, js::max);
    let names = [
        t("study.fea.free.move_x", &[]),
        t("study.fea.free.move_y", &[]),
        t("study.fea.free.move_z", &[]),
        t("study.fea.free.turn_x", &[]),
        t("study.fea.free.turn_y", &[]),
        t("study.fea.free.turn_z", &[]),
    ];
    let mut free = Vec::new();
    for (k, &v) in values.iter().enumerate() {
        if v > 1e-9 * big && v > 1e-12 {
            continue;
        }
        let mut best = 0;
        for i in 1..6 {
            if vectors[i * 6 + k].abs() > vectors[best * 6 + k].abs() {
                best = i;
            }
        }
        free.push(names[best].clone());
    }
    if free.is_empty() { None } else { Some(free) }
}

// ---------------------------------------------------------------------------------------- results

/// `principal(s)`: principal stresses (descending) of a symmetric stress `[xx, yy, zz, xy, yz, zx]`.
pub fn principal(s: &[f64]) -> [f64; 3] {
    let (a, b, c, d, e, f) = (s[0], s[1], s[2], s[3], s[4], s[5]);
    let m = (a + b + c) / 3.0;
    let (aa, bb, cc) = (a - m, b - m, c - m);
    let q2 = (aa * aa + bb * bb + cc * cc + 2.0 * (d * d + e * e + f * f)) / 6.0;
    let q = q2.sqrt();
    if q < 1e-14 * (m.abs() + 1e-300) {
        return [m, m, m];
    }
    let det = (aa * (bb * cc - e * e) - d * (d * cc - e * f) + f * (d * e - bb * f)) / (q2 * q) / 2.0;
    let phi = js::max(-1.0, js::min(1.0, det)).acos() / 3.0;
    let s1 = m + 2.0 * q * phi.cos();
    let s3 = m + 2.0 * q * (phi + 2.0 * std::f64::consts::PI / 3.0).cos();
    [s1, 3.0 * m - s1 - s3, s3]
}
/// `eqStrain(e)`: von Mises equivalent strain √(2/3 e:e) of engineering strains `[xx, yy, zz, γxy, γyz, γzx]`.
pub fn eq_strain(e: &[f64]) -> f64 {
    let m = (e[0] + e[1] + e[2]) / 3.0;
    let (a, b, c) = (e[0] - m, e[1] - m, e[2] - m);
    (2.0 / 3.0 * (a * a + b * b + c * c + (e[3] * e[3] + e[4] * e[4] + e[5] * e[5]) / 2.0)).sqrt()
}

/// A value with the node it is at.
#[derive(Clone, Debug)]
pub struct TetMax {
    pub value: f64,
    pub node: i64,
    pub at: Option<[f64; 3]>,
    pub vec: Option<[f64; 3]>,
}
/// What `tetPostprocess` returns.
#[derive(Clone, Debug)]
pub struct TetPost {
    pub sig_n: Vec<f64>,
    pub eps_n: Vec<f64>,
    pub vm: Vec<f32>,
    pub s1: Vec<f32>,
    pub s3: Vec<f32>,
    pub strain: Vec<f32>,
    pub disp: Vec<f32>,
    pub vm_elem: Vec<f32>,
    pub err: Vec<f32>,
    pub reaction: [f64; 3],
    pub group_reactions: Option<Vec<[f64; 3]>>,
    pub compliance: f64,
    pub error_pct: f64,
    pub err_sq: f64,
    pub energy: f64,
    pub max_vm: TetMax,
    pub max_vm_elem: (f64, Option<[f64; 3]>),
    pub max_disp: TetMax,
    pub max_s1: f64,
    pub min_s3: f64,
    pub min_safety: f64,
}
/// The thermal input of `tetPostprocess`: α and the node temperature rises.
pub struct PostThermal<'a> {
    pub alpha: f64,
    pub dt: &'a [f64],
}
/// The options of `tetPostprocess`.
pub struct PostOpts<'a> {
    pub e: f64,
    pub nu: f64,
    pub yield_stress: f64,
    pub groups: Option<&'a [TetGroup]>,
    pub thermal: Option<PostThermal<'a>>,
}

/// `tetPostprocess(model, K, u, f, cons, opts)`: stresses etc. from a solved `u`.
pub fn tet_postprocess(model: &TetModel, k: &[f64], u: &[f64], f: &[f64], cons: &Constraints, o: &PostOpts) -> TetPost {
    let (e_mod, nu) = (o.e, o.nu);
    let d = elastic_d(nu);
    let (n, m, x) = (model.n, model.tets10.len() / 10, &model.x);
    let mut sig_n = vec![0.0; 6 * n];
    let mut eps_n = vec![0.0; 6 * n];
    let mut cnt = vec![0.0; n];
    let mut el = [0usize; 10];
    let mut ue = [0.0; 30];
    let mut g = [0.0; 30];
    let mut sg = [[0.0; 6]; 4];
    let mut eg = [[0.0; 6]; 4];
    let mut vm_elem = vec![0.0f32; m];
    let mut elem_sig = vec![0.0; m * 4 * 6];
    let ex = |vals: &[f64; 4], i: usize| -> f64 {
        let mut s = 0.0;
        for v in vals {
            s += v;
        }
        (vals[i] - GB * s) / (GA - GB)
    };
    let mut cs = [0.0; 24];
    let mut ce = [0.0; 24];
    let mut tmp = [0.0; 4];
    let mut te_t = [0.0; 10];
    let (mut el_max, mut el_max_at) = (0.0, -1i64);
    for e in 0..m {
        for a in 0..10 {
            el[a] = model.tets10[10 * e + a];
            for c in 0..3 {
                ue[3 * a + c] = u[3 * el[a] + c];
            }
            if let Some(th) = &o.thermal {
                te_t[a] = th.dt[el[a]];
            }
        }
        for p in 0..4 {
            let thm = o.thermal.as_ref().map(|th| ThTerm { alpha: th.alpha, dt: &te_t });
            gp_stress(x, &el, p, &ue, e_mod, &d, &mut sg[p], &mut eg[p], &mut g, thm.as_ref());
            elem_sig[(4 * e + p) * 6..(4 * e + p) * 6 + 6].copy_from_slice(&sg[p]);
        }
        for r in 0..6 {
            for p in 0..4 {
                tmp[p] = sg[p][r];
            }
            for i in 0..4 {
                cs[6 * i + r] = ex(&tmp, i);
            }
            for p in 0..4 {
                tmp[p] = eg[p][r];
            }
            for i in 0..4 {
                ce[6 * i + r] = ex(&tmp, i);
            }
        }
        let mut emax = 0.0;
        for a in 0..10 {
            let [i, j] = if a < 4 { [a, a] } else { EDGES[a - 4] };
            let nd = el[a];
            for r in 0..6 {
                sig_n[6 * nd + r] += (cs[6 * i + r] + cs[6 * j + r]) / 2.0;
                eps_n[6 * nd + r] += (ce[6 * i + r] + ce[6 * j + r]) / 2.0;
            }
            cnt[nd] += 1.0;
            if a < 4 {
                emax = js::max(emax, von_mises(&cs[6 * a..6 * a + 6]));
            }
        }
        for s in &sg {
            emax = js::max(emax, von_mises(s));
        }
        vm_elem[e] = emax as f32;
        if emax > el_max {
            el_max = emax;
            el_max_at = e as i64;
        }
    }
    let mut vm = vec![0.0f32; n];
    let mut s1 = vec![0.0f32; n];
    let mut s3 = vec![0.0f32; n];
    let mut strain = vec![0.0f32; n];
    let mut disp = vec![0.0f32; n];
    let (mut v_max, mut v_at, mut d_max, mut d_at) = (0.0, -1i64, 0.0, -1i64);
    let (mut s1_max, mut s3_min) = (f64::NEG_INFINITY, f64::INFINITY);
    for a in 0..n {
        for r in 0..6 {
            let c = if cnt[a] == 0.0 { 1.0 } else { cnt[a] };
            sig_n[6 * a + r] /= c;
            eps_n[6 * a + r] /= c;
        }
        let s = &sig_n[6 * a..6 * a + 6];
        let pr = principal(s);
        vm[a] = von_mises(s) as f32;
        s1[a] = pr[0] as f32;
        s3[a] = pr[2] as f32;
        strain[a] = eq_strain(&eps_n[6 * a..6 * a + 6]) as f32;
        disp[a] = js::hypot3(u[3 * a], u[3 * a + 1], u[3 * a + 2]) as f32;
        if f64::from(vm[a]) > v_max {
            v_max = f64::from(vm[a]);
            v_at = a as i64;
        }
        if f64::from(disp[a]) > d_max {
            d_max = f64::from(disp[a]);
            d_at = a as i64;
        }
        if pr[0] > s1_max {
            s1_max = pr[0];
        }
        if pr[2] < s3_min {
            s3_min = pr[2];
        }
    }
    let mut err = vec![0.0f32; m];
    let (mut err_sum, mut energy) = (0.0, 0.0);
    let cinv = |s: &[f64; 6]| -> f64 {
        let (a, b, c, dd, e2, f2) = (s[0], s[1], s[2], s[3], s[4], s[5]);
        ((a * a + b * b + c * c) - 2.0 * nu * (a * b + b * c + c * a) + 2.0 * (1.0 + nu) * (dd * dd + e2 * e2 + f2 * f2)) / e_mod
    };
    for e in 0..m {
        let (mut s, mut w0) = (0.0, 0.0);
        for a in 0..10 {
            el[a] = model.tets10[10 * e + a];
        }
        for p in 0..4 {
            let det = jac(x, &el, &sh4()[p].dn, &mut g);
            let w = GP4[p][3] * det;
            let nsh = &sh4()[p].n;
            let mut sh = [0.0; 6];
            sh.copy_from_slice(&elem_sig[(4 * e + p) * 6..(4 * e + p) * 6 + 6]);
            let mut dd = [0.0; 6];
            for a in 0..10 {
                for r in 0..6 {
                    dd[r] += nsh[a] * sig_n[6 * el[a] + r];
                }
            }
            for r in 0..6 {
                dd[r] -= sh[r];
            }
            s += w * cinv(&dd);
            w0 += w * cinv(&sh);
        }
        err[e] = js::max(0.0, s).sqrt() as f32;
        err_sum += s;
        energy += w0;
    }
    let mut ku = vec![0.0; model.nn];
    sym_mul(model, k, u, &mut ku);
    let mut reaction = [0.0; 3];
    let mut node_r: HashMap<usize, [f64; 3]> = HashMap::new();
    for q in 0..cons.nodes.len() {
        let dd = 3 * cons.nodes[q];
        let r = [ku[dd] - f[dd], ku[dd + 1] - f[dd + 1], ku[dd + 2] - f[dd + 2]];
        let mut rr = [0.0; 3];
        for dir in &cons.dirs[q] {
            let tt = r[0] * dir[0] + r[1] * dir[1] + r[2] * dir[2];
            for a in 0..3 {
                rr[a] += tt * dir[a];
            }
        }
        for a in 0..3 {
            reaction[a] += rr[a];
        }
        node_r.insert(cons.nodes[q], rr);
    }
    let group_reactions = o.groups.map(|gs| {
        gs.iter()
            .map(|gr| {
                let mut s = [0.0; 3];
                for nd in &gr.nodes {
                    if let Some(rr) = node_r.get(nd) {
                        for a in 0..3 {
                            s[a] += rr[a];
                        }
                    }
                }
                s
            })
            .collect()
    });
    let mut compliance = 0.0;
    for i in 0..f.len() {
        compliance += f[i] * u[i];
    }
    let at = |a: i64| if a >= 0 { Some([x[3 * a as usize], x[3 * a as usize + 1], x[3 * a as usize + 2]]) } else { None };
    let el_centre = |e: i64| -> Option<[f64; 3]> {
        if e < 0 {
            return None;
        }
        let mut c = [0.0; 3];
        for kk in 0..4 {
            for a in 0..3 {
                c[a] += x[3 * model.tets10[10 * e as usize + kk] + a] / 4.0;
            }
        }
        Some(c)
    };
    TetPost {
        sig_n,
        eps_n,
        vm,
        s1,
        s3,
        strain,
        disp,
        vm_elem,
        err,
        reaction,
        group_reactions,
        compliance,
        error_pct: 100.0 * (err_sum / js::max(1e-300, energy + err_sum)).sqrt(),
        err_sq: err_sum,
        energy,
        max_vm: TetMax { value: v_max, node: v_at, at: at(v_at), vec: None },
        max_vm_elem: (el_max, el_centre(el_max_at)),
        max_disp: TetMax {
            value: d_max,
            node: d_at,
            at: at(d_at),
            vec: if d_at >= 0 { Some([u[3 * d_at as usize], u[3 * d_at as usize + 1], u[3 * d_at as usize + 2]]) } else { None },
        },
        max_s1: s1_max,
        min_s3: s3_min,
        min_safety: if v_max > 0.0 { o.yield_stress / v_max } else { f64::INFINITY },
    }
}

// ---------------------------------------------------------------------------------------- modal (LOBPCG)

/// What `tetModal` returns.
pub struct TetModal {
    pub freqs: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
    pub iterations: usize,
    pub residuals: Vec<f64>,
    pub converged: bool,
}
fn dotv(a: &[f64], b: &[f64]) -> f64 {
    let mut s = 0.0;
    for i in 0..a.len() {
        s += a[i] * b[i];
    }
    s
}
fn comb(n: usize, vs: &[Vec<f64>], c: &[f64], cols: &[usize], ld: usize) -> Vec<Vec<f64>> {
    cols.iter()
        .map(|&j| {
            let mut out = vec![0.0; n];
            for (i, v) in vs.iter().enumerate() {
                let cc = c[i * ld + j];
                if cc != 0.0 && !cc.is_nan() {
                    for k in 0..n {
                        out[k] += cc * v[k];
                    }
                }
            }
            out
        })
        .collect()
}
struct Ritz {
    vals: Vec<f64>,
    c: Vec<f64>,
    k: usize,
}
fn rr(s: &[Vec<f64>], ks: &[Vec<f64>], ms: &[Vec<f64>]) -> Ritz {
    let sn = s.len();
    let mut ga2 = vec![0.0; sn * sn];
    let mut gb2 = vec![0.0; sn * sn];
    for i in 0..sn {
        for j in i..sn {
            let a = dotv(&s[i], &ks[j]);
            ga2[i * sn + j] = a;
            ga2[j * sn + i] = a;
            let b = dotv(&s[i], &ms[j]);
            gb2[i * sn + j] = b;
            gb2[j * sn + i] = b;
        }
    }
    let (bv, b_v) = sym_eig(&gb2, sn);
    let bmax = bv.iter().copied().fold(f64::NEG_INFINITY, js::max);
    let keep: Vec<usize> = (0..bv.len()).filter(|&i| bv[i] > 1e-10 * bmax).collect();
    let k = keep.len();
    let mut tm = vec![0.0; sn * k];
    for (j, &c) in keep.iter().enumerate() {
        let sc = 1.0 / bv[c].sqrt();
        for i in 0..sn {
            tm[i * k + j] = b_v[i * sn + c] * sc;
        }
    }
    let mut cm = vec![0.0; k * k];
    for a in 0..k {
        for b in a..k {
            let mut tt = 0.0;
            for i in 0..sn {
                let mut u2 = 0.0;
                for j in 0..sn {
                    u2 += ga2[i * sn + j] * tm[j * k + b];
                }
                tt += tm[i * k + a] * u2;
            }
            cm[a * k + b] = tt;
            cm[b * k + a] = tt;
        }
    }
    let (values, vectors) = sym_eig(&cm, k);
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| (values[a] - values[b]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut c = vec![0.0; sn * k];
    for (j, &cc) in order.iter().enumerate() {
        for i in 0..sn {
            let mut tt = 0.0;
            for l in 0..k {
                tt += tm[i * k + l] * vectors[l * k + cc];
            }
            c[i * k + j] = tt;
        }
    }
    Ritz { vals: order.iter().map(|&c| values[c]).collect(), c, k }
}

/// `tetModal(model, sys, Mv, { modes, tol, maxIter })`: the lowest `modes` eigenpairs of K̃ x = λ M x on the admissible space (LOBPCG,
/// block size modes + 2, IC(0) or AMG preconditioner) → frequencies in Hz and mode shapes.
pub fn tet_modal(
    model: &TetModel,
    sys: &mut System,
    mv: &[f64],
    modes: usize,
    tol: f64,
    max_iter: usize,
    mut on_progress: Progress,
    cancelled: Cancel,
) -> FR<TetModal> {
    let n = model.nn;
    let q = modes + js::max(3.0, (modes as f64 / 2.0).ceil()) as usize;
    let kx = |sys: &System, x: &[f64]| -> Vec<f64> {
        let mut y = vec![0.0; n];
        sys.apply(model, x, &mut y);
        sys.pj.proj(&mut y);
        y
    };
    let mx = |x: &[f64]| -> Vec<f64> {
        let mut y = vec![0.0; n];
        mass_mul(model, mv, x, &mut y);
        y
    };
    let mut rnd = 12345.0_f64;
    let mut rand = || {
        rnd = (rnd * 1103515245.0 + 12345.0) % 2147483648.0;
        rnd / 2147483648.0 - 0.5
    };
    let mut xs: Vec<Vec<f64>> = (0..q)
        .map(|k| {
            let mut v = vec![0.0; n];
            for (i, vi) in v.iter_mut().enumerate() {
                *vi = if k == 0 { if i % 3 == 1 { 1.0 } else { 0.1 } } else { rand() };
            }
            sys.pj.proj(&mut v);
            v
        })
        .collect();
    xs = xs
        .iter()
        .map(|x| {
            let mut z = vec![0.0; n];
            let mxv = mx(x);
            sys.prec(model, &mxv, &mut z);
            z
        })
        .collect();
    let mut kxs: Vec<Vec<f64>> = xs.iter().map(|x| kx(sys, x)).collect();
    let mut mxs: Vec<Vec<f64>> = xs.iter().map(|x| mx(x)).collect();
    let r0 = rr(&xs, &kxs, &mxs);
    let mut lam: Vec<f64> = r0.vals.iter().take(q).copied().collect();
    let all: Vec<usize> = (0..q).collect();
    xs = comb(n, &xs, &r0.c, &all, r0.k);
    kxs = xs.iter().map(|x| kx(sys, x)).collect();
    mxs = xs.iter().map(|x| mx(x)).collect();
    let (mut p, mut kp, mut mp): (Option<Vec<Vec<f64>>>, Option<Vec<Vec<f64>>>, Option<Vec<Vec<f64>>>) = (None, None, None);
    let mut it = 0usize;
    let mut res: Vec<f64> = Vec::new();
    while it < max_iter {
        if let Some(c) = cancelled {
            if c() {
                return Err("Canceled".to_string());
            }
        }
        let rs: Vec<Vec<f64>> = (0..xs.len())
            .map(|j| {
                let mut r = vec![0.0; n];
                for i in 0..n {
                    r[i] = kxs[j][i] - lam[j] * mxs[j][i];
                }
                sys.pj.proj(&mut r);
                r
            })
            .collect();
        res = rs
            .iter()
            .enumerate()
            .map(|(j, r)| {
                let den = lam[j].abs() * dotv(&mxs[j], &mxs[j]).sqrt();
                dotv(r, r).sqrt() / (if den == 0.0 || den.is_nan() { 1.0 } else { den })
            })
            .collect();
        let rmax = res.iter().take(modes).copied().fold(f64::NEG_INFINITY, js::max);
        if let Some(pg) = on_progress.as_deref_mut() {
            pg(
                js::min(0.99, (it + 1) as f64 / max_iter as f64 + 0.5 * js::max(0.0, js::max(rmax, 0.0).ln() / tol.ln())),
                &format!("Modes: iteration {}, residual {}", it + 1, to_exponential1(rmax)),
            );
        }
        if res.iter().take(modes).all(|&x| x < tol) {
            break;
        }
        let mut w: Vec<Vec<f64>> = rs
            .iter()
            .map(|r| {
                let mut z = vec![0.0; n];
                sys.prec(model, r, &mut z);
                z
            })
            .collect();
        let mut mw: Vec<Vec<f64>> = w.iter().map(|x| mx(x)).collect();
        for (j, wj) in w.iter_mut().enumerate() {
            let l = js::max(dotv(wj, &mw[j]), 1e-300).sqrt();
            for i in 0..n {
                wj[i] /= l;
                mw[j][i] /= l;
            }
        }
        let kw: Vec<Vec<f64>> = w.iter().map(|x| kx(sys, x)).collect();
        let mut s: Vec<Vec<f64>> = xs.clone();
        s.extend(w);
        if let Some(pp) = &p {
            s.extend(pp.iter().cloned());
        }
        let mut ks: Vec<Vec<f64>> = kxs.clone();
        ks.extend(kw);
        if let Some(pp) = &kp {
            ks.extend(pp.iter().cloned());
        }
        let mut ms: Vec<Vec<f64>> = mxs.clone();
        ms.extend(mw);
        if let Some(pp) = &mp {
            ms.extend(pp.iter().cloned());
        }
        let r = rr(&s, &ks, &ms);
        if r.k < q {
            p = None;
            kp = None;
            mp = None;
            it += 1;
            continue;
        }
        lam = r.vals.iter().take(q).copied().collect();
        let mut cp = r.c.clone();
        for i in 0..q {
            for j in 0..r.k {
                cp[i * r.k + j] = 0.0;
            }
        }
        let mut np = comb(n, &s, &cp, &all, r.k);
        let mut nkp = comb(n, &ks, &cp, &all, r.k);
        let mut nmp = comb(n, &ms, &cp, &all, r.k);
        xs = comb(n, &s, &r.c, &all, r.k);
        kxs = comb(n, &ks, &r.c, &all, r.k);
        mxs = comb(n, &ms, &r.c, &all, r.k);
        for j in 0..q {
            let l = js::max(dotv(&np[j], &nmp[j]), 1e-300).sqrt();
            for i in 0..n {
                np[j][i] /= l;
                nkp[j][i] /= l;
                nmp[j][i] /= l;
            }
        }
        p = Some(np);
        kp = Some(nkp);
        mp = Some(nmp);
        it += 1;
    }
    let residuals: Vec<f64> = res.iter().take(modes).copied().collect();
    let converged = residuals.iter().all(|&x| x < tol);
    Ok(TetModal {
        freqs: lam.iter().take(modes).map(|&l| js::max(l, 0.0).sqrt() / (2.0 * std::f64::consts::PI)).collect(),
        shapes: xs.into_iter().take(modes).collect(),
        iterations: it,
        residuals,
        converged,
    })
}

// ---------------------------------------------------------------------------------------- the whole job

/// A triangle mesh of a job (`job.mesh`).
pub fn mesh_of_job(job: &Value) -> Mesh {
    let m = job.get("mesh");
    let nums =
        |k: &str| -> Vec<f64> { jv::arr(m.and_then(|m| m.get(k))).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect() };
    Mesh {
        positions: nums("positions"),
        indices: nums("indices").iter().map(|&v| v as usize).collect(),
        tri_face: m.and_then(|m| m.get("triFace")).filter(|x| x.is_array()).map(|_| nums("triFace").iter().map(|&v| v as i32).collect()),
        edge_segs: m.and_then(|m| m.get("edgeSegs")).filter(|x| x.is_array()).map(|_| nums("edgeSegs")),
    }
}
/// `jobFaces(job)`: the job's face records with their exact surfaces checked (a bad one is dropped: that face then follows the
/// tessellation). `exactSurfaces: false` drops them all.
pub fn job_faces(job: &Value) -> Vec<Face> {
    let drop_all = job.get("exactSurfaces") == Some(&Value::Bool(false));
    jv::arr(job.get("faces"))
        .iter()
        .map(|f| {
            let mut face = Face::from_value(f);
            if drop_all {
                face.surf = None;
            }
            face
        })
        .collect()
}
/// The meshes `meshJob` makes.
pub struct TetMeshes {
    pub tm: TetMesh,
    pub t10: TetMesh10,
    pub model: TetModel,
    pub faces: Vec<Face>,
}
/// `meshJob(job, onProgress)`: mesh a job's part.
pub fn mesh_job(job: &Value, mut on_progress: Progress) -> FR<TetMeshes> {
    let mesh = mesh_of_job(job);
    let faces = job_faces(job);
    let bvh = Bvh::new(&mesh);
    let mut o = Opts::new(jv::as_num(job.get("h")).unwrap_or(f64::NAN));
    o.curv = if job.get("refineCurved") == Some(&Value::Bool(false)) { 0.0 } else { 0.25 };
    o.thick = 1.0;
    o.levels = jv::as_num(job.get("levels")).filter(|v| !v.is_nan()).unwrap_or(3.0);
    let mt = jv::as_num(job.get("maxTets")).filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(300000.0);
    o.max_tets = mt as usize;
    let tm = tet_mesh(&mesh, &faces, &o)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.3, "Meshing");
    }
    let t10 = to_t10(&tm, &mesh, &faces, &bvh);
    let model = make_tet_model(&t10, None);
    Ok(TetMeshes { tm, t10, model, faces })
}

/// `meshSummary(tm, t10, model, rho)`: the summary of a meshed model.
#[derive(Clone, Debug)]
pub struct TetSummary {
    pub elements: usize,
    pub nodes: usize,
    pub dofs: usize,
    pub h: f64,
    pub volume: f64,
    pub mass: f64,
    pub quality: crate::tetmesh_bvh::MeshQuality,
    pub background: usize,
    pub curved_edges: Option<usize>,
    pub straight_kept: Option<usize>,
    pub snapped: usize,
    pub steiner: usize,
    pub exact_faces: usize,
    pub tess_faces: usize,
    pub tess_types: Vec<String>,
}
/// `meshSummary`.
pub fn mesh_summary(tm: &TetMesh, t10: &TetMesh10, model: &TetModel, rho: f64) -> TetSummary {
    let mut vol = 0.0;
    let m = model.tets10.len() / 10;
    let mut g = [0.0; 30];
    let mut el = [0usize; 10];
    for e in 0..m {
        for a in 0..10 {
            el[a] = model.tets10[10 * e + a];
        }
        for p in 0..4 {
            vol += GP4[p][3] * jac(&model.x, &el, &sh4()[p].dn, &mut g);
        }
    }
    TetSummary {
        elements: m,
        nodes: model.n,
        dofs: model.nn,
        h: tm.stats.h,
        volume: vol,
        mass: vol * rho * 1000.0,
        quality: tm.quality.clone(),
        background: tm.stats.background,
        curved_edges: t10.stats.curved_edges,
        straight_kept: t10.stats.straight_kept,
        snapped: tm.stats.snapped,
        steiner: tm.stats.steiner,
        exact_faces: tm.stats.exact_faces,
        tess_faces: tm.stats.tess_faces,
        tess_types: tm.stats.tess_types.clone(),
    }
}

/// `combineEstimates(parts)`.
pub struct Combined {
    pub err: Vec<f64>,
    pub err_sq: f64,
    pub energy: f64,
    pub error_pct: f64,
    pub error_parts: Vec<f64>,
}
/// `combineEstimates(parts)`: the error estimate of several fields at once, each scaled to its own unit energy.
pub fn combine_estimates(parts: &[TetPost]) -> Combined {
    let m = parts.first().map_or(0, |p| p.err.len());
    let mut err = vec![0.0; m];
    let mut pct = Vec::new();
    let mut err_sq = 0.0;
    for q in parts {
        let u = js::max(q.energy, 1e-300);
        for e in 0..m {
            let v = f64::from(q.err[e]);
            err[e] += v * v / u;
        }
        err_sq += q.err_sq / u;
        pct.push(q.error_pct);
    }
    for e in err.iter_mut() {
        *e = e.sqrt();
    }
    let energy = parts.len() as f64;
    Combined { err, err_sq, energy, error_pct: 100.0 * (err_sq / (energy + err_sq)).sqrt(), error_parts: pct }
}
/// `shapeErrors(model, K, cons, mat, shapes)`: the ZZ estimate of mode shapes (no loads: only the indicators are used).
pub fn shape_errors(model: &TetModel, k: &[f64], cons: &Constraints, mat: &SimMaterial, shapes: &[Vec<f64>]) -> Combined {
    let zero = vec![0.0; model.nn];
    let parts: Vec<TetPost> = shapes
        .iter()
        .map(|u| {
            tet_postprocess(
                model,
                k,
                u,
                &zero,
                cons,
                &PostOpts { e: mat.e, nu: mat.nu, yield_stress: f64::INFINITY, groups: None, thermal: None },
            )
        })
        .collect();
    combine_estimates(&parts)
}

/// What `solveTetOnMesh` returns (the static or modal study of a job).
pub struct TetStudy {
    pub kind: String,
    pub summary: TetSummary,
    pub material: SimMaterial,
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub load_total: [f64; 3],
    pub constraints: Vec<TetGroup>,
    pub loads: Vec<TetGroup>,
    pub post: Option<TetPost>,
    pub freqs: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
    pub residuals: Vec<f64>,
    pub estimates: Option<Combined>,
    pub k: Vec<f64>,
    pub f: Vec<f64>,
    pub system_kind: String,
}

/// `solveTetStudy(job, onProgress, cancelled)`: one tetrahedral study, start to end.
pub fn solve_tet_study(job: &Value, mut on_progress: Progress, cancelled: Cancel) -> FR<(TetStudy, TetMeshes)> {
    let job = crate::env::apply_env(job)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Meshing");
    }
    let meshes = mesh_job(&job, crate::fea::reb(&mut on_progress))?;
    let r = solve_tet_on_mesh(&job, &meshes, on_progress, cancelled)?;
    Ok((r, meshes))
}
/// `solveTetOnMesh(job, { tm, t10, model }, onProgress, cancelled)`: the static or modal solve of a job on a mesh already made.
pub fn solve_tet_on_mesh(job: &Value, mesh: &TetMeshes, mut on_progress: Progress, cancelled: Cancel) -> FR<TetStudy> {
    let job = crate::env::apply_env(job)?;
    let model = &mesh.model;
    let mat = read_material(job.get("material"))?;
    let rho = tonnes_per_mm3(mat.density);
    let modal = job.get("kind").and_then(Value::as_str) == Some("modal");
    let mut prog = |f: f64, w: &str| {
        if let Some(p) = on_progress.as_deref_mut() {
            p(f, w);
        }
    };
    prog(0.3, "Assembling");
    let asm = {
        let mut cb = |f: f64| prog(0.3 + 0.1 * f, "Assembling");
        assemble(model, mat.e, mat.nu, rho, modal, Some(&mut cb))?
    };
    let exact_area = crate::fea::exact_area_of(&job);
    let bcs = bcs_of(job.get("bcs"));
    let bc = tet_boundary_conditions(
        model,
        &bcs,
        &BcOpts { density: rho, exact_area: exact_area.as_deref(), node_vol_n: Some(&asm.node_vol_n), faces: Some(&mesh.faces) },
    )?;
    if let Some(free) = tet_rigid_check(model, &bc.cons) {
        return Err(t("study.fea.not_held", &[("free", F::S(free.join(", ")))]));
    }
    let summary = mesh_summary(&mesh.tm, &mesh.t10, model, rho);
    prog(0.42, "Preconditioner");
    let mut sys = system(model, &asm.k, &bc.cons, None)?;
    if modal {
        let modes = jv::as_num(job.get("modes")).filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(4.0) as usize;
        let mv = asm.m.as_deref().ok_or_else(|| "no mass".to_string())?;
        let mut cb = |f: f64, w: &str| prog(0.45 + 0.55 * f, w);
        let r = tet_modal(model, &mut sys, mv, modes, 1e-4, 3000, Some(&mut cb), cancelled)?;
        if !r.converged {
            let mx = r.residuals.iter().copied().fold(f64::NEG_INFINITY, js::max);
            return Err(t("study.tet.eig_no_converge", &[("res", F::S(to_exponential1(mx))), ("n", F::N(r.iterations as f64))]));
        }
        let estimates = if jv::truthy(job.get("adaptive")) { Some(shape_errors(model, &asm.k, &bc.cons, &mat, &r.shapes)) } else { None };
        return Ok(TetStudy {
            kind: "modal".into(),
            summary,
            material: mat,
            u: Vec::new(),
            iterations: r.iterations,
            residual: 0.0,
            load_total: [0.0; 3],
            constraints: bc.constraints,
            loads: bc.loads,
            post: None,
            freqs: r.freqs,
            shapes: r.shapes,
            residuals: r.residuals,
            estimates,
            k: asm.k,
            f: bc.f,
            system_kind: sys.kind.clone(),
        });
    }
    let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
    let sol = {
        let mut cb = |f: f64, w: &str| prog(0.45 + 0.5 * f, w);
        tet_pcg(model, &mut sys, &bc.f, &PcgOpts { tol, ..Default::default() }, Some(&mut cb), cancelled)?
    };
    if !sol.converged {
        return Err(t("study.fea.no_converge", &[("res", F::S(to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))]));
    }
    prog(0.97, "Stresses");
    let post = tet_postprocess(
        model,
        &asm.k,
        &sol.u,
        &bc.f,
        &bc.cons,
        &PostOpts { e: mat.e, nu: mat.nu, yield_stress: mat.yield_, groups: Some(&bc.constraints), thermal: None },
    );
    Ok(TetStudy {
        kind: "static".into(),
        summary,
        material: mat,
        u: sol.u,
        iterations: sol.iterations,
        residual: sol.residual,
        load_total: bc.load_total,
        constraints: bc.constraints,
        loads: bc.loads,
        post: Some(post),
        freqs: Vec::new(),
        shapes: Vec::new(),
        residuals: Vec::new(),
        estimates: None,
        k: asm.k,
        f: bc.f,
        system_kind: sys.kind.clone(),
    })
}

/// `tetVolume` (re-exported by tetfea.js).
pub use crate::tetmesh_bvh::tet_volume;
/// `solveSmall` (re-exported by tetfea.js).
pub use crate::thermal::solve_small;
