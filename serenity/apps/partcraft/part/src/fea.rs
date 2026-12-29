//! fea.js — linear static (and modal) finite-element analysis on a voxel grid (DOM-free). Units: mm, N, MPa, tonnes, s.
//!
//! Every solid cube of a voxel grid is one 8-node hexahedron (`h8i` Wilson–Taylor incompatible modes by default, or `h8`); one
//! 24×24 element matrix serves the model (scaled by E·h, and per element for SIMP); K·x is applied element by element.
//! Solver: projected preconditioned conjugate gradients (multigrid V-cycle of [`crate::fea_mg`], or node-block Jacobi),
//! constraints as projections. Ported here: `makeModel`, `applyK`, `blockJacobi`, `makeConstraints`, the projector, `symEig`,
//! `rigidCheck`, `pcg`, `faceIndex`, `boundaryConditions`, `postprocess`, `vonMises`, `lumpedMass`, `modal`, `solveStudy` and
//! `solveStudyCases` (`typeWord`, `preconditioner`, `CONSTRAINT_TYPES`, `LOAD_TYPES` too). `elasticD`, `solveSmall`,
//! `hexElement` are in thermal.rs and `refineMesh`, `sampleField`, `onMesh` in fea_plot.rs. Not ported: the thread-pool
//! branch of `pcg` (pool.js `voxelPCG`: the same iteration on worker threads).

use crate::env::apply_env;
use crate::fea_mg::{Mg, build_mg};
use crate::i18n::{F, has, t};
use crate::sim_materials::{G_MM, SimMaterial, read_material, tonnes_per_mm3};
use crate::thermal::{self as th, Grid, HexEl, active_nodes, corner_offsets, elem_node0, hex_element, solve_small, stress_correction};
use crate::voxel::{self as vx, FaceNodes, TriMesh, Voxelized, face_nodes};
use crate::{js, jv};
use serde_json::Value;
use std::rc::Rc;
use std::time::Instant;

pub type FR<T> = Result<T, String>;
pub type Progress<'a> = Option<&'a mut dyn FnMut(f64, &str)>;
/// A fresh borrow of an optional progress callback (to pass it down more than once).
pub fn reb<'x, 'a>(p: &'x mut Option<&'a mut dyn FnMut(f64, &str)>) -> Option<&'x mut dyn FnMut(f64, &str)> {
    match p {
        Some(f) => Some(&mut **f),
        None => None,
    }
}
pub type Cancel<'a> = Option<&'a dyn Fn() -> bool>;

pub const CONSTRAINT_TYPES: [&str; 2] = ["fixed", "frictionless"];
pub const LOAD_TYPES: [&str; 3] = ["force", "pressure", "gravity"];

/// A support or load type in words for a message (its own word when the language files have none).
pub fn type_word(ty: &str) -> String {
    let k = format!("study.fea.type.{ty}");
    if has(&k) { t(&k, &[]) } else { ty.to_string() }
}

/// The finite-element model of a grid.
#[derive(Clone)]
pub struct Model {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub h: f64,
    pub origin: [f64; 3],
    pub e: f64,
    pub nu: f64,
    pub kind: String,
    pub elems: Vec<usize>,
    pub node0: Vec<usize>,
    pub nn: usize,
    pub active: Vec<u8>,
    pub off: [usize; 8],
    pub ke: Rc<HexEl>,
    pub k_scale: f64,
}

/// `makeModel(grid, { E, nu, type, isSolid })`.
pub fn make_model(grid: &Grid, e: f64, nu: f64, kind: &str, is_solid: Option<&dyn Fn(usize) -> bool>) -> FR<Model> {
    let def = |i: usize| grid.solid.get(i).copied() == Some(1);
    let solid_at: &dyn Fn(usize) -> bool = match is_solid {
        Some(f) => f,
        None => &def,
    };
    let ids: Vec<usize> = (0..grid.solid.len()).filter(|&i| solid_at(i)).collect();
    let node0 = ids.iter().map(|&i| elem_node0(grid, i)).collect();
    let nn = (grid.nx + 1) * (grid.ny + 1) * (grid.nz + 1);
    let active = active_nodes(grid, solid_at);
    let el = hex_element(nu, kind == "h8i")?;
    Ok(Model {
        nx: grid.nx,
        ny: grid.ny,
        nz: grid.nz,
        h: grid.h,
        origin: grid.origin,
        e,
        nu,
        kind: kind.to_string(),
        elems: ids,
        node0,
        nn,
        active,
        off: corner_offsets(grid),
        ke: el,
        k_scale: e * grid.h,
    })
}

impl Model {
    /// `applyK(model, x, y, scale)`: y = K x.
    pub fn apply_k(&self, x: &[f64], y: &mut [f64], scale: Option<&[f64]>) {
        y.fill(0.0);
        let mut xe = [0.0; 24];
        let mut dof = [0usize; 24];
        for m in 0..self.node0.len() {
            let s = scale.map_or(1.0, |sc| sc[m]) * self.k_scale;
            if s == 0.0 {
                continue;
            }
            let n0 = self.node0[m];
            for c in 0..8 {
                let d = 3 * (n0 + self.off[c]);
                dof[3 * c] = d;
                dof[3 * c + 1] = d + 1;
                dof[3 * c + 2] = d + 2;
                xe[3 * c] = x[d];
                xe[3 * c + 1] = x[d + 1];
                xe[3 * c + 2] = x[d + 2];
            }
            for i in 0..24 {
                let r = i * 24;
                let mut tt = 0.0;
                for j in 0..24 {
                    tt += self.ke.ke[r + j] * xe[j];
                }
                y[dof[i]] += s * tt;
            }
        }
    }
    /// `nodeXYZ` on the model's grid.
    pub fn node_xyz(&self, n: usize) -> [f64; 3] {
        let nx1 = self.nx + 1;
        let (i, j, k) = (n % nx1, (n / nx1) % (self.ny + 1), n / (nx1 * (self.ny + 1)));
        [self.origin[0] + i as f64 * self.h, self.origin[1] + j as f64 * self.h, self.origin[2] + k as f64 * self.h]
    }
    /// `elemCentre` on the model's grid.
    pub fn elem_centre(&self, e: usize) -> [f64; 3] {
        let (i, j, k) = (e % self.nx, (e / self.nx) % self.ny, e / (self.nx * self.ny));
        [self.origin[0] + (i as f64 + 0.5) * self.h, self.origin[1] + (j as f64 + 0.5) * self.h, self.origin[2] + (k as f64 + 0.5) * self.h]
    }
}

/// `blockJacobi(model, scale)`: the node-block diagonal of K, inverted (9 per node; inactive nodes 0).
pub fn block_jacobi(model: &Model, scale: Option<&[f64]>) -> Vec<f64> {
    let nn = model.nn;
    let mut b = vec![0.0; 9 * nn];
    for m in 0..model.node0.len() {
        let s = scale.map_or(1.0, |sc| sc[m]) * model.k_scale;
        for c in 0..8 {
            let bb = 9 * (model.node0[m] + model.off[c]);
            for a in 0..3 {
                for d in 0..3 {
                    b[bb + a * 3 + d] += s * model.ke.ke[(3 * c + a) * 24 + 3 * c + d];
                }
            }
        }
    }
    for n in 0..nn {
        let a = &mut b[9 * n..9 * n + 9];
        let det = a[0] * (a[4] * a[8] - a[5] * a[7]) - a[1] * (a[3] * a[8] - a[5] * a[6]) + a[2] * (a[3] * a[7] - a[4] * a[6]);
        if !(det.abs() > 0.0) {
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
    b
}

/// A constraint set: nodes, a 3×3 projector P = I − QQᵀ for each, and its unit directions.
#[derive(Clone, Debug, Default)]
pub struct Constraints {
    pub nodes: Vec<usize>,
    pub p: Vec<f64>,
    pub dirs: Vec<Vec<[f64; 3]>>,
}

/// `makeConstraints(nodeDirs)`.
pub fn make_constraints(node_dirs: &[(usize, Vec<[f64; 3]>)]) -> Constraints {
    let mut c = Constraints::default();
    for (n, list) in node_dirs {
        let mut q: Vec<[f64; 3]> = Vec::new();
        for d in list {
            let mut v = *d;
            for u in &q {
                let tt = v[0] * u[0] + v[1] * u[1] + v[2] * u[2];
                v = [v[0] - tt * u[0], v[1] - tt * u[1], v[2] - tt * u[2]];
            }
            let l = js::hypot3(v[0], v[1], v[2]);
            if l > 1e-6 {
                q.push([v[0] / l, v[1] / l, v[2] / l]);
            }
            if q.len() == 3 {
                break;
            }
        }
        let mut p = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        for u in &q {
            for a in 0..3 {
                for b in 0..3 {
                    p[a * 3 + b] -= u[a] * u[b];
                }
            }
        }
        c.nodes.push(*n);
        c.p.extend_from_slice(&p);
        c.dirs.push(q);
    }
    c
}

fn project(model: &Model, cons: &Constraints, v: &mut [f64]) {
    for n in 0..model.nn {
        if model.active[n] == 0 {
            v[3 * n] = 0.0;
            v[3 * n + 1] = 0.0;
            v[3 * n + 2] = 0.0;
        }
    }
    let pp = &cons.p;
    for m in 0..cons.nodes.len() {
        let d = 3 * cons.nodes[m];
        let p = 9 * m;
        let (x, y, z) = (v[d], v[d + 1], v[d + 2]);
        v[d] = pp[p] * x + pp[p + 1] * y + pp[p + 2] * z;
        v[d + 1] = pp[p + 3] * x + pp[p + 4] * y + pp[p + 5] * z;
        v[d + 2] = pp[p + 6] * x + pp[p + 7] * y + pp[p + 8] * z;
    }
}

/// `symEig(A, n)`: symmetric eigenvalues of a small matrix (cyclic Jacobi) → (values, vectors column-major n×n).
pub fn sym_eig(a: &[f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut a = a.to_vec();
    let mut v = vec![0.0; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    for _sweep in 0..100 {
        let mut off = 0.0;
        for i in 0..n {
            for j in (i + 1)..n {
                off += a[i * n + j].powi(2);
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                let apq = a[p * n + q];
                if apq.abs() < 1e-300 {
                    continue;
                }
                let th = (a[q * n + q] - a[p * n + p]) / (2.0 * apq);
                let ths = if th == 0.0 || th.is_nan() { 1.0 } else { th };
                let tt = js::sign(ths) / (th.abs() + (th * th + 1.0).sqrt());
                let c = 1.0 / (tt * tt + 1.0).sqrt();
                let s = tt * c;
                for k in 0..n {
                    let (akp, akq) = (a[k * n + p], a[k * n + q]);
                    a[k * n + p] = c * akp - s * akq;
                    a[k * n + q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p * n + k], a[q * n + k]);
                    a[p * n + k] = c * apk - s * aqk;
                    a[q * n + k] = s * apk + c * aqk;
                }
                for k in 0..n {
                    let (vkp, vkq) = (v[k * n + p], v[k * n + q]);
                    v[k * n + p] = c * vkp - s * vkq;
                    v[k * n + q] = s * vkp + c * vkq;
                }
            }
        }
    }
    ((0..n).map(|i| a[i * n + i]).collect(), v)
}

/// `rigidCheck(model, cons)`: null when the body is held, else the motions left free in words.
pub fn rigid_check(model: &Model, cons: &Constraints) -> Option<Vec<String>> {
    let c = [
        model.origin[0] + model.nx as f64 * model.h / 2.0,
        model.origin[1] + model.ny as f64 * model.h / 2.0,
        model.origin[2] + model.nz as f64 * model.h / 2.0,
    ];
    let l = js::max(js::max(model.nx as f64, model.ny as f64), model.nz as f64) * model.h;
    let mut g = vec![0.0; 36];
    for m in 0..cons.nodes.len() {
        let xyz = model.node_xyz(cons.nodes[m]);
        let p = [(xyz[0] - c[0]) / l, (xyz[1] - c[1]) / l, (xyz[2] - c[2]) / l];
        let r = [[1.0, 0.0, 0.0, 0.0, p[2], -p[1]], [0.0, 1.0, 0.0, -p[2], 0.0, p[0]], [0.0, 0.0, 1.0, p[1], -p[0], 0.0]];
        for q in &cons.dirs[m] {
            let mut rr = [0.0; 6];
            for k in 0..6 {
                rr[k] = q[0] * r[0][k] + q[1] * r[1][k] + q[2] * r[2][k];
            }
            for i in 0..6 {
                for j in 0..6 {
                    g[i * 6 + j] += rr[i] * rr[j];
                }
            }
        }
    }
    let (values, vectors) = sym_eig(&g, 6);
    let big = values.iter().fold(1e-30, |m: f64, &v| js::max(m, v));
    let names: Vec<String> =
        ["move_x", "move_y", "move_z", "turn_x", "turn_y", "turn_z"].iter().map(|k| t(&format!("study.fea.free.{k}"), &[])).collect();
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

/// The preconditioner `pcg` uses.
pub enum Prec {
    /// node-block Jacobi (`Minv`: 9 per node)
    Jacobi(Vec<f64>),
    Mg(Box<Mg>),
}
/// `preconditioner(model, cons, scale)` = `{ mg: buildMG(...) }`.
pub fn preconditioner(model: &Model, cons: &Constraints, scale: Option<&[f64]>) -> Prec {
    Prec::Mg(Box::new(build_mg(model, &cons.nodes, &cons.p, scale, 1500, 0.6, 1)))
}

/// What `pcg` returns.
#[derive(Clone, Debug)]
pub struct Pcg {
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
}
/// `pcg` options.
pub struct PcgOpts<'a> {
    pub x0: Option<&'a [f64]>,
    pub tol: f64,
    /// 0 = the default cap
    pub max_iter: usize,
    pub scale: Option<&'a [f64]>,
}
impl Default for PcgOpts<'_> {
    fn default() -> Self {
        PcgOpts { x0: None, tol: 1e-8, max_iter: 0, scale: None }
    }
}

/// `pcg(model, cons, f, opts)`: projected PCG for K u = f. `prec` None = node-block Jacobi built here (the JS default).
pub fn pcg(
    model: &Model,
    cons: &Constraints,
    f: &[f64],
    o: &PcgOpts,
    prec: Option<&mut Prec>,
    mut on_progress: Progress,
    cancelled: Cancel,
) -> FR<Pcg> {
    let n = 3 * model.nn;
    let scale = o.scale;
    let mut local;
    let prec: &mut Prec = match prec {
        Some(p) => p,
        None => {
            local = Prec::Jacobi(block_jacobi(model, scale));
            &mut local
        }
    };
    let mut u = match o.x0 {
        Some(x) => x.to_vec(),
        None => vec![0.0; n],
    };
    project(model, cons, &mut u);
    let mut r = vec![0.0; n];
    let mut z = vec![0.0; n];
    let mut p = vec![0.0; n];
    let mut q = vec![0.0; n];
    let mut b = f.to_vec();
    project(model, cons, &mut b);
    let mut bn = 0.0;
    for i in 0..n {
        bn += b[i] * b[i];
    }
    let bn = bn.sqrt();
    if bn == 0.0 {
        return Ok(Pcg { u: vec![0.0; n], iterations: 0, residual: 0.0, converged: true });
    }
    model.apply_k(&u, &mut q, scale);
    for i in 0..n {
        r[i] = b[i] - q[i];
    }
    project(model, cons, &mut r);
    let mut tmp = vec![0.0; n];
    let mut apply_prec = |src: &[f64], dst: &mut [f64], tmp: &mut Vec<f64>| match prec {
        Prec::Mg(mg) => {
            tmp.copy_from_slice(src);
            project(model, cons, tmp);
            mg.apply(model, scale, tmp, dst);
            project(model, cons, dst);
        }
        Prec::Jacobi(mi) => {
            for nd in 0..model.nn {
                let (d, m) = (3 * nd, 9 * nd);
                let (x, y, w) = (src[d], src[d + 1], src[d + 2]);
                dst[d] = mi[m] * x + mi[m + 1] * y + mi[m + 2] * w;
                dst[d + 1] = mi[m + 3] * x + mi[m + 4] * y + mi[m + 5] * w;
                dst[d + 2] = mi[m + 6] * x + mi[m + 7] * y + mi[m + 8] * w;
            }
            project(model, cons, dst);
        }
    };
    apply_prec(&r, &mut z, &mut tmp);
    p.copy_from_slice(&z);
    let mut rz = 0.0;
    for i in 0..n {
        rz += r[i] * z[i];
    }
    let cap: f64 = if o.max_iter > 0 { o.max_iter as f64 } else { js::max(2000.0, 20.0 * (model.elems.len() as f64).cbrt() * 30.0) };
    let mut it = 0usize;
    let mut res = 1.0;
    let mut t0 = Instant::now();
    while (it as f64) < cap {
        let mut rn = 0.0;
        for i in 0..n {
            rn += r[i] * r[i];
        }
        res = rn.sqrt() / bn;
        if res < o.tol {
            break;
        }
        if let Some(pr) = on_progress.as_deref_mut() {
            if t0.elapsed().as_millis() > 200 {
                t0 = Instant::now();
                pr(js::min(0.99, res.ln() / o.tol.ln()), &format!("Solving: iteration {it}, residual {}", th::to_exponential1(res)));
            }
        }
        if (it & 15) == 0 && cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        model.apply_k(&p, &mut q, scale);
        project(model, cons, &mut q);
        let mut pq = 0.0;
        for i in 0..n {
            pq += p[i] * q[i];
        }
        if !(pq > 0.0) {
            break;
        }
        let a = rz / pq;
        for i in 0..n {
            u[i] += a * p[i];
            r[i] -= a * q[i];
        }
        apply_prec(&r, &mut z, &mut tmp);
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

/// `faceIndex(faces, ref)`: a FaceRef {name, at} → index into `faces` (nearest `at` among faces of that name), or −1.
pub fn face_index(faces: &[(String, Option<[f64; 3]>)], name: &str, at: Option<[f64; 3]>) -> i64 {
    let mut best: i64 = -1;
    let mut bd = f64::INFINITY;
    for (i, (fname, fat)) in faces.iter().enumerate() {
        if fname != name {
            continue;
        }
        let d = match (at, fat) {
            (Some(a), Some(f)) => js::hypot3(f[0] - a[0], f[1] - a[1], f[2] - a[2]),
            _ => 0.0,
        };
        if d < bd {
            bd = d;
            best = i as i64;
        }
    }
    best
}

/// `vonMises(s)`.
pub fn von_mises(s: &[f64]) -> f64 {
    (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2)) + 3.0 * (s[3].powi(2) + s[4].powi(2) + s[5].powi(2)))
        .sqrt()
}

// ------------------------------------------------------------------------------------------- boundary conditions

/// A support of a study's `bcs.constraints`.
#[derive(Clone, Debug, Default)]
pub struct ConstraintSpec {
    pub kind: String,
    pub faces: Vec<f64>,
    pub axes: Option<Vec<usize>>,
    /// grid nodes picked directly (tests and scripted studies)
    pub nodes: Option<Vec<usize>>,
}
/// The direction of a force load.
#[derive(Clone, Debug)]
pub enum LoadDir {
    Normal,
    Vec(Vec<f64>),
    /// gravity's `dir` (None = the default `[0, -1, 0]`)
    Unset,
}
/// A load of a study's `bcs.loads`.
#[derive(Clone, Debug)]
pub struct LoadSpec {
    pub kind: String,
    pub faces: Option<Vec<f64>>,
    pub nodes: Option<Vec<usize>>,
    pub total: f64,
    pub dir: LoadDir,
    pub p: f64,
    pub g: Option<f64>,
}
/// `bcs`.
#[derive(Clone, Debug, Default)]
pub struct Bcs {
    pub constraints: Vec<ConstraintSpec>,
    pub loads: Vec<LoadSpec>,
}
fn nums_of(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
/// A `bcs` object of a job.
pub fn bcs_of(v: Option<&Value>) -> Bcs {
    let Some(v) = v else { return Bcs::default() };
    let constraints = v
        .get("constraints")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| ConstraintSpec {
                    kind: js::str_of(c.get("type")),
                    faces: nums_of(c.get("faces")),
                    axes: c.get("axes").filter(|x| x.is_array()).map(|x| nums_of(Some(x)).iter().map(|&n| n as usize).collect()),
                    nodes: c.get("nodes").filter(|x| x.is_array()).map(|x| nums_of(Some(x)).iter().map(|&n| n as usize).collect()),
                })
                .collect()
        })
        .unwrap_or_default();
    let loads = v
        .get("loads")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|l| LoadSpec {
                    kind: js::str_of(l.get("type")),
                    faces: l.get("faces").filter(|x| x.is_array()).map(|x| nums_of(Some(x))),
                    nodes: l.get("nodes").filter(|x| x.is_array()).map(|x| nums_of(Some(x)).iter().map(|&n| n as usize).collect()),
                    total: jv::as_num(l.get("total")).unwrap_or(f64::NAN),
                    dir: match l.get("dir") {
                        Some(d) if d.is_array() => LoadDir::Vec(nums_of(Some(d))),
                        Some(d) if jv::truthy(Some(d)) => LoadDir::Normal,
                        _ => LoadDir::Unset,
                    },
                    p: jv::as_num(l.get("p")).unwrap_or(f64::NAN),
                    g: jv::finite(l.get("g")),
                })
                .collect()
        })
        .unwrap_or_default();
    Bcs { constraints, loads }
}

/// A support or load's nodes (for markers and reactions).
#[derive(Clone, Debug)]
pub struct Group {
    pub kind: String,
    pub nodes: Vec<usize>,
}
/// `boundaryConditions`' result.
#[derive(Clone, Debug)]
pub struct Bc {
    pub f: Vec<f64>,
    pub cons: Constraints,
    pub load_total: [f64; 3],
    pub constraints: Vec<Group>,
    pub loads: Vec<Group>,
}

/// `boundaryConditions(model, mesh, bcs, { density, surfaceOnly, exactArea, scale })`. `grid` is the voxelised grid the
/// faces' nodes are picked on.
pub fn boundary_conditions(
    model: &Model,
    grid: &Voxelized,
    mesh: &TriMesh,
    bcs: &Bcs,
    density: f64,
    surface_only: bool,
    exact_area: Option<&[f64]>,
    scale: Option<&[f64]>,
) -> FR<Bc> {
    let mut f = vec![0.0; 3 * model.nn];
    let mut node_dirs: Vec<(usize, Vec<[f64; 3]>)> = Vec::new();
    let mut index: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut cgroups = Vec::new();
    let mut lgroups = Vec::new();
    let pick = |nodes: &Option<Vec<usize>>, faces: &[f64]| -> (FaceNodes, bool) {
        match nodes {
            Some(ns) => (
                FaceNodes {
                    nodes: ns.clone(),
                    weight: vec![1.0; ns.len()],
                    normal: vec![0.0; ns.len() * 3],
                    normals: Vec::new(),
                    area: 0.0,
                    quad_area: 0.0,
                },
                false,
            ),
            None => (face_nodes(grid, mesh, faces, surface_only), true),
        }
    };
    let okn = |n: usize| model.active.get(n).copied() == Some(1);
    for c in &bcs.constraints {
        let (sel, has_normals) = pick(&c.nodes, &c.faces);
        let mut nodes = Vec::new();
        for (i, &n) in sel.nodes.iter().enumerate() {
            if !okn(n) {
                continue;
            }
            nodes.push(n);
            let mut add: Vec<[f64; 3]> = Vec::new();
            if c.kind == "fixed" {
                let axes = c.axes.clone().unwrap_or_else(|| vec![0, 1, 2]);
                for a in axes {
                    add.push([0, 1, 2].map(|b| if a == b { 1.0 } else { 0.0 }));
                }
            } else if has_normals {
                add.extend(sel.normals.get(i).cloned().unwrap_or_default());
            } else {
                add.push([sel.normal[i * 3] as f64, sel.normal[i * 3 + 1] as f64, sel.normal[i * 3 + 2] as f64]);
            }
            let slot = *index.entry(n).or_insert_with(|| {
                node_dirs.push((n, Vec::new()));
                node_dirs.len() - 1
            });
            node_dirs[slot].1.extend(add);
        }
        if nodes.is_empty() {
            return Err(t("study.fea.constraint_no_nodes", &[("type", F::S(type_word(&c.kind)))]));
        }
        cgroups.push(Group { kind: c.kind.clone(), nodes });
    }
    let mut total = [0.0; 3];
    for l in &bcs.loads {
        let mut nodes = Vec::new();
        if l.kind == "gravity" {
            let d: Vec<f64> = match &l.dir {
                LoadDir::Vec(v) => v.clone(),
                _ => vec![0.0, -1.0, 0.0],
            };
            let dl0 = js::hypot(&d);
            let dl = if dl0 == 0.0 || dl0.is_nan() { 1.0 } else { dl0 };
            let w = density * l.g.unwrap_or(G_MM) * model.h.powi(3) / 8.0;
            for m in 0..model.node0.len() {
                let s = scale.map_or(1.0, |sc| sc[m]);
                for c in 0..8 {
                    let n = model.node0[m] + model.off[c];
                    for a in 0..3 {
                        let dv = d.get(a).copied().unwrap_or(f64::NAN);
                        f[3 * n + a] += s * w * dv / dl;
                        total[a] += s * w * dv / dl;
                    }
                }
            }
            lgroups.push(Group { kind: "gravity".to_string(), nodes: Vec::new() });
            continue;
        }
        let (sel, _) = pick(&l.nodes, l.faces.as_deref().unwrap_or(&[]));
        let mut wsum = 0.0;
        for (i, &n) in sel.nodes.iter().enumerate() {
            if okn(n) {
                wsum += sel.weight[i];
            }
        }
        if !(wsum > 0.0) {
            return Err(t("study.fea.load_no_nodes", &[("type", F::S(type_word(&l.kind)))]));
        }
        let mag;
        let mut vec: Option<Vec<f64>> = None;
        if l.kind == "force" {
            mag = l.total;
            if let LoadDir::Vec(d) = &l.dir {
                let dl0 = js::hypot(d);
                let dl = if dl0 == 0.0 || dl0.is_nan() { 1.0 } else { dl0 };
                vec = Some(d.iter().map(|v| v / dl).collect());
            }
        } else {
            let area = match (exact_area, &l.faces) {
                (Some(ea), Some(fs)) => {
                    let mut s = 0.0;
                    for &fi in fs {
                        let v = if fi >= 0.0 && fi.fract() == 0.0 { ea.get(fi as usize).copied().unwrap_or(0.0) } else { 0.0 };
                        s += if v == 0.0 || v.is_nan() { 0.0 } else { v };
                    }
                    s
                }
                _ => {
                    if sel.quad_area == 0.0 || sel.quad_area.is_nan() {
                        wsum
                    } else {
                        sel.quad_area
                    }
                }
            };
            mag = l.p * area;
        }
        for (i, &n) in sel.nodes.iter().enumerate() {
            if !okn(n) {
                continue;
            }
            nodes.push(n);
            let share = mag * sel.weight[i] / wsum;
            let d: Vec<f64> = match &vec {
                Some(v) => v.clone(),
                None => vec![-(sel.normal[i * 3] as f64), -(sel.normal[i * 3 + 1] as f64), -(sel.normal[i * 3 + 2] as f64)],
            };
            for a in 0..3 {
                let dv = d.get(a).copied().unwrap_or(f64::NAN);
                f[3 * n + a] += share * dv;
                total[a] += share * dv;
            }
        }
        lgroups.push(Group { kind: l.kind.clone(), nodes });
    }
    Ok(Bc { f, cons: make_constraints(&node_dirs), load_total: total, constraints: cgroups, loads: lgroups })
}

// ------------------------------------------------------------------------------------------- results

/// The thermal terms of `postprocess` (`{ dT, alpha, corr }`).
pub struct ThermalIn<'a> {
    pub dt: &'a [f64],
    pub alpha: f64,
    pub corr: Option<&'a [f64]>,
}
/// A maximum with its node and position.
#[derive(Clone, Debug)]
pub struct MaxAt {
    pub value: f64,
    pub node: i64,
    pub at: Option<[f64; 3]>,
    pub vec: Option<[f64; 3]>,
}
/// `postprocess`' result.
#[derive(Clone, Debug)]
pub struct Post {
    pub vm_node: Vec<f32>,
    pub vm_elem: Vec<f32>,
    pub disp: Vec<f32>,
    pub reaction: [f64; 3],
    pub group_reactions: Option<Vec<[f64; 3]>>,
    pub compliance: f64,
    pub max_vm: MaxAt,
    pub max_vm_elem: MaxAt,
    pub max_disp: MaxAt,
    pub min_safety: f64,
}

/// `postprocess(model, u, f, cons, { yieldStress, scale, groups, thermal })`: stresses, displacements, reactions from a solved u.
pub fn postprocess(
    model: &Model,
    u: &[f64],
    f: &[f64],
    cons: &Constraints,
    yield_stress: f64,
    scale: Option<&[f64]>,
    groups: Option<&[Group]>,
    thermal: Option<&ThermalIn>,
) -> Post {
    let nn = model.nn;
    let s_f = model.e / model.h;
    let ne = model.node0.len();
    let mut vm_elem = vec![0f32; ne];
    let mut vm_sum = vec![0.0f64; nn];
    let mut cnt = vec![0u16; nn];
    let mut ue = [0.0; 24];
    let mut s = [0.0; 6];
    let th_k = thermal.map_or(0.0, |t| model.e * t.alpha / (1.0 - 2.0 * model.nu));
    let mut el_max = 0.0;
    let mut el_max_at: i64 = -1;
    for m in 0..ne {
        let n0 = model.node0[m];
        let k = scale.map_or(1.0, |sc| sc[m]) * s_f;
        for c in 0..8 {
            let d = 3 * (n0 + model.off[c]);
            ue[3 * c] = u[d];
            ue[3 * c + 1] = u[d + 1];
            ue[3 * c + 2] = u[d + 2];
        }
        for p in 0..9 {
            for r in 0..6 {
                let mut tt = 0.0;
                let b = p * 144 + r * 24;
                for j in 0..24 {
                    tt += model.ke.s[b + j] * ue[j];
                }
                s[r] = k * tt;
            }
            if let Some(th) = thermal {
                let dt = if p < 8 {
                    th.dt[n0 + model.off[p]]
                } else {
                    let mut dt = 0.0;
                    for c in 0..8 {
                        dt += th.dt[n0 + model.off[c]];
                    }
                    dt / 8.0
                };
                let sc = scale.map_or(1.0, |sc| sc[m]);
                let st = sc * th_k * dt;
                s[0] -= st;
                s[1] -= st;
                s[2] -= st;
                if let Some(cr) = th.corr {
                    for r in 0..6 {
                        let mut tt = 0.0;
                        for c in 0..8 {
                            tt += cr[p * 48 + r * 8 + c] * th.dt[n0 + model.off[c]];
                        }
                        s[r] += sc * model.e * th.alpha * tt;
                    }
                }
            }
            let vm = von_mises(&s);
            if p < 8 {
                vm_sum[n0 + model.off[p]] += vm;
                cnt[n0 + model.off[p]] = cnt[n0 + model.off[p]].wrapping_add(1);
            } else {
                vm_elem[m] = vm as f32;
                if vm > el_max {
                    el_max = vm;
                    el_max_at = m as i64;
                }
            }
        }
    }
    let mut vm_node = vec![0f32; nn];
    let mut disp = vec![0f32; nn];
    let (mut v_max, mut v_at, mut d_max, mut d_at) = (0.0f64, -1i64, 0.0f64, -1i64);
    for n in 0..nn {
        if model.active[n] == 0 {
            vm_node[n] = f32::NAN;
            disp[n] = f32::NAN;
            continue;
        }
        vm_node[n] = (vm_sum[n] / f64::from(cnt[n])) as f32;
        disp[n] = js::hypot3(u[3 * n], u[3 * n + 1], u[3 * n + 2]) as f32;
        if f64::from(vm_node[n]) > v_max {
            v_max = f64::from(vm_node[n]);
            v_at = n as i64;
        }
        if f64::from(disp[n]) > d_max {
            d_max = f64::from(disp[n]);
            d_at = n as i64;
        }
    }
    let mut ku = vec![0.0; 3 * nn];
    model.apply_k(u, &mut ku, scale);
    let mut reaction = [0.0; 3];
    let mut node_r: std::collections::HashMap<usize, [f64; 3]> = std::collections::HashMap::new();
    for m in 0..cons.nodes.len() {
        let d = 3 * cons.nodes[m];
        let r = [ku[d] - f[d], ku[d + 1] - f[d + 1], ku[d + 2] - f[d + 2]];
        let mut rr = [0.0; 3];
        for q in &cons.dirs[m] {
            let tt = r[0] * q[0] + r[1] * q[1] + r[2] * q[2];
            for a in 0..3 {
                rr[a] += tt * q[a];
            }
        }
        for a in 0..3 {
            reaction[a] += rr[a];
        }
        node_r.insert(cons.nodes[m], rr);
    }
    let group_reactions = groups.map(|gs| {
        gs.iter()
            .map(|gr| {
                let mut s = [0.0; 3];
                for n in &gr.nodes {
                    if let Some(rr) = node_r.get(n) {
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
    let nxyz = |n: i64| if n >= 0 { Some(model.node_xyz(n as usize)) } else { None };
    Post {
        vm_node,
        vm_elem,
        disp,
        reaction,
        group_reactions,
        compliance,
        max_vm: MaxAt { value: v_max, node: v_at, at: nxyz(v_at), vec: None },
        max_vm_elem: MaxAt {
            value: el_max,
            node: el_max_at,
            at: if el_max_at >= 0 { Some(model.elem_centre(model.elems[el_max_at as usize])) } else { None },
            vec: None,
        },
        max_disp: MaxAt {
            value: d_max,
            node: d_at,
            at: nxyz(d_at),
            vec: if d_at >= 0 { Some([u[3 * d_at as usize], u[3 * d_at as usize + 1], u[3 * d_at as usize + 2]]) } else { None },
        },
        min_safety: if v_max > 0.0 { yield_stress / v_max } else { f64::INFINITY },
    }
}

// ------------------------------------------------------------------------------------------- modal

/// `lumpedMass(model, density)`: lumped mass per node (t), three equal dofs.
pub fn lumped_mass(model: &Model, density: f64) -> Vec<f64> {
    let mut m = vec![0.0; model.nn];
    let me = density * model.h.powi(3) / 8.0;
    for e in 0..model.node0.len() {
        for c in 0..8 {
            m[model.node0[e] + model.off[c]] += me;
        }
    }
    m
}

/// `modal`'s result.
#[derive(Clone, Debug)]
pub struct Modal {
    pub freqs: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
}

/// `modal(model, cons, density, { modes, maxIter, onProgress, cancelled })`: the lowest natural frequencies (Hz) by subspace
/// iteration with Rayleigh–Ritz.
pub fn modal(
    model: &Model,
    cons: &Constraints,
    density: f64,
    modes: usize,
    max_iter: usize,
    mut on_progress: Progress,
    cancelled: Cancel,
) -> FR<Modal> {
    let n = 3 * model.nn;
    let q = js::min(2.0 * modes as f64, modes as f64 + 8.0) as usize;
    let mass = lumped_mass(model, density);
    let minv = block_jacobi(model, None);
    let mut rnd: f64 = 12345.0;
    let mut rand = || {
        rnd = (rnd * 1103515245.0 + 12345.0) % 2147483648.0;
        rnd / 2147483648.0 - 0.5
    };
    let mut x: Vec<Vec<f64>> = (0..q)
        .map(|k| {
            let mut v = vec![0.0; n];
            for i in 0..n {
                v[i] = if k == 0 { 1.0 } else { rand() };
            }
            project(model, cons, &mut v);
            v
        })
        .collect();
    let mx = |x: &[f64]| -> Vec<f64> { (0..n).map(|i| mass[i / 3] * x[i]).collect() };
    let mut prev: Option<Vec<f64>> = None;
    let mut lam: Vec<f64> = Vec::new();
    let mut y: Vec<Option<Vec<f64>>> = vec![None; q];
    for it in 0..max_iter {
        let mut prec = Prec::Jacobi(minv.clone());
        let mut z: Vec<Vec<f64>> = Vec::new();
        for k in 0..q {
            let r = pcg(
                model,
                cons,
                &mx(&x[k]),
                &PcgOpts { x0: y[k].as_deref(), tol: 1e-10, max_iter: 0, scale: None },
                Some(&mut prec),
                None,
                cancelled,
            )?;
            z.push(r.u);
        }
        let kz: Vec<Vec<f64>> = z
            .iter()
            .map(|zz| {
                let mut o = vec![0.0; n];
                model.apply_k(zz, &mut o, None);
                project(model, cons, &mut o);
                o
            })
            .collect();
        let mz: Vec<Vec<f64>> = z.iter().map(|zz| mx(zz)).collect();
        let mut kr = vec![0.0; q * q];
        let mut mr = vec![0.0; q * q];
        for a in 0..q {
            for b in a..q {
                let (mut sk, mut sm) = (0.0, 0.0);
                for i in 0..n {
                    sk += z[a][i] * kz[b][i];
                    sm += z[a][i] * mz[b][i];
                }
                kr[a * q + b] = sk;
                kr[b * q + a] = sk;
                mr[a * q + b] = sm;
                mr[b * q + a] = sm;
            }
        }
        let (li, values, vectors) = ritz(&kr, &mr, q, false)?;
        let mut order: Vec<usize> = (0..q).collect();
        order.sort_by(|&a, &b| values[a].partial_cmp(&values[b]).unwrap_or(std::cmp::Ordering::Equal));
        lam = order.iter().map(|&i| values[i]).collect();
        x = ritz_vectors(&z, &li, &vectors, &order, q, n);
        y = x.iter().enumerate().map(|(k, xx)| Some(xx.iter().map(|v| v / lam[k]).collect())).collect();
        if let Some(p) = on_progress.as_deref_mut() {
            p((it + 1) as f64 / max_iter as f64, &format!("Modes: iteration {}", it + 1));
        }
        if let Some(pv) = &prev {
            if lam.iter().take(modes).enumerate().all(|(i, &l)| (l - pv[i]).abs() <= 1e-6 * l) {
                break;
            }
        }
        prev = Some(lam.clone());
    }
    let freqs = lam.iter().take(modes).map(|&l| js::max(l, 0.0).sqrt() / (2.0 * std::f64::consts::PI)).collect();
    x.truncate(modes);
    Ok(Modal { freqs, shapes: x })
}

/// Rayleigh–Ritz on (A, B) of size q: B = L Lᵀ, C = L⁻¹ A L⁻ᵀ, eig C. → (L⁻¹, values, vectors). `unused`: kept for symmetry
/// with buckling's call.
pub fn ritz(a: &[f64], bmat: &[f64], q: usize, _unused: bool) -> FR<(Vec<f64>, Vec<f64>, Vec<f64>)> {
    let mut l = vec![0.0; q * q];
    for i in 0..q {
        for j in 0..=i {
            let mut s = bmat[i * q + j];
            for k in 0..j {
                s -= l[i * q + k] * l[j * q + k];
            }
            l[i * q + j] = if i == j { js::max(s, 1e-300).sqrt() } else { s / l[j * q + j] };
        }
    }
    let ident: Vec<f64> = (0..q * q).map(|k| if k / q == k % q { 1.0 } else { 0.0 }).collect();
    let li = solve_small(&l, q, &ident, q)?;
    let mut c = vec![0.0; q * q];
    for i in 0..q {
        for j in 0..q {
            let mut s = 0.0;
            for aa in 0..q {
                for b in 0..q {
                    s += li[i * q + aa] * a[aa * q + b] * li[j * q + b];
                }
            }
            c[i * q + j] = s;
        }
    }
    let (values, vectors) = sym_eig(&c, q);
    Ok((li, values, vectors))
}
/// The Ritz vectors in `order`: Z · L⁻ᵀ · vectors.
pub fn ritz_vectors(z: &[Vec<f64>], li: &[f64], vectors: &[f64], order: &[usize], q: usize, n: usize) -> Vec<Vec<f64>> {
    order
        .iter()
        .map(|&col| {
            let mut w = vec![0.0; q];
            for a in 0..q {
                let mut s = 0.0;
                for b in 0..q {
                    s += li[b * q + a] * vectors[b * q + col];
                }
                w[a] = s;
            }
            let mut x = vec![0.0; n];
            for a in 0..q {
                let c = w[a];
                if c != 0.0 {
                    for i in 0..n {
                        x[i] += c * z[a][i];
                    }
                }
            }
            x
        })
        .collect()
}

// ------------------------------------------------------------------------------------------- the whole job

/// The grid summary of a study.
#[derive(Clone, Debug)]
pub struct Summary {
    pub elements: usize,
    pub nodes: usize,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub odd_rows: usize,
    pub volume: f64,
    pub mass: f64,
    pub dofs: usize,
}
/// `summary` of a voxel model.
pub fn summary_of(model: &Model, grid: &Voxelized, rho: f64) -> Summary {
    let nodes: usize = model.active.iter().map(|&a| usize::from(a)).sum();
    let ne = model.elems.len() as f64;
    Summary {
        elements: model.elems.len(),
        nodes,
        h: grid.grid.h,
        nx: grid.grid.nx,
        ny: grid.grid.ny,
        nz: grid.grid.nz,
        odd_rows: grid.odd_rows,
        volume: ne * grid.grid.h.powi(3),
        mass: ne * grid.grid.h.powi(3) * rho * 1000.0,
        dofs: 3 * nodes,
    }
}
/// What `solveStudyCases` returns for one load set.
pub struct Study {
    pub kind: String,
    pub summary: Summary,
    pub material: SimMaterial,
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub load_total: [f64; 3],
    pub groups: Option<(Vec<Group>, Vec<Group>)>,
    pub post: Option<Post>,
    pub freqs: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
    pub model: Model,
}

/// The job's `exactArea` (the `area` of each `faces` entry).
pub fn exact_area_of(job: &Value) -> Option<Vec<f64>> {
    job.get("faces").filter(|f| f.is_array()).map(|fs| {
        fs.as_array()
            .map(|a| a.iter().map(|f| jv::as_num(f.get("area")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0)).collect())
            .unwrap_or_default()
    })
}

/// `solveStudyCases(job, onProgress, cancelled)`: one grid, then one solve per load set (`load_sets`: each set's `loads`; None =
/// the job's own loads).
pub fn solve_study_cases(job: &Value, load_sets: Option<&[Vec<LoadSpec>]>, mut on_progress: Progress, cancelled: Cancel) -> FR<Vec<Study>> {
    // DEFECT kept as in the JS (0.17.0): `sets` is read BEFORE `applyEnv(job)`, and the per-set `applyEnv` that follows finds the
    // job already applied (`envApplied`) and fills nothing, so a gravity load without its own g keeps the standard g here, whatever
    // the environment says (the other studies, buckling.js `setup`, apply the environment properly).
    let own;
    let sets: Vec<&[LoadSpec]> = match load_sets {
        Some(s) => s.iter().map(|v| v.as_slice()).collect(),
        None => {
            own = bcs_of(job.get("bcs")).loads;
            vec![own.as_slice()]
        }
    };
    let n = sets.len();
    let job = apply_env(job)?;
    let mat = read_material(job.get("material"))?;
    let rho = tonnes_per_mm3(mat.density);
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Building the voxel mesh");
    }
    let mesh = crate::thermal_study::tri_mesh_of(job.get("mesh"));
    let h = jv::as_num(job.get("h")).unwrap_or(f64::NAN);
    let grid = vx::voxelize(&mesh, h, None, true)?;
    if grid.count == 0 {
        return Err(t("study.fea.no_elements", &[]));
    }
    let elem = match job.get("elem") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "h8i".to_string(),
    };
    let model = make_model(&grid.grid, mat.e, mat.nu, &elem, None)?;
    let exact = exact_area_of(&job);
    let summary = summary_of(&model, &grid, rho);
    let base = bcs_of(job.get("bcs"));
    let mut out = Vec::new();
    for (i, set) in sets.iter().enumerate() {
        let bcs = Bcs { constraints: base.constraints.clone(), loads: set.to_vec() };
        let bc = boundary_conditions(&model, &grid, &mesh, &bcs, rho, true, exact.as_deref(), None)?;
        if let Some(free) = rigid_check(&model, &bc.cons) {
            return Err(t("study.fea.not_held", &[("free", F::S(free.join(", ")))]));
        }
        let mut report = |f: f64, what: &str| {
            if let Some(p) = on_progress.as_deref_mut() {
                if n > 1 {
                    p((i as f64 + js::min(f, 0.999)) / n as f64, what);
                } else {
                    p(f, what);
                }
            }
        };
        if job.get("kind").and_then(Value::as_str) == Some("modal") {
            let modes = jv::as_num(job.get("modes")).filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(4.0) as usize;
            let r = modal(&model, &bc.cons, rho, modes, 40, Some(&mut report), cancelled)?;
            out.push(Study {
                kind: "modal".into(),
                summary: summary.clone(),
                material: mat.clone(),
                u: Vec::new(),
                iterations: 0,
                residual: 0.0,
                load_total: [0.0; 3],
                groups: None,
                post: None,
                freqs: r.freqs,
                shapes: r.shapes,
                model: model.clone(),
            });
            continue;
        }
        report(0.0, "Preparing the solver");
        let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
        let mut prec = preconditioner(&model, &bc.cons, None);
        let sol = pcg(&model, &bc.cons, &bc.f, &PcgOpts { tol, ..Default::default() }, Some(&mut prec), Some(&mut report), cancelled)?;
        if !sol.converged {
            return Err(t(
                "study.fea.no_converge",
                &[("res", F::S(th::to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))],
            ));
        }
        report(1.0, "Stresses");
        let post = postprocess(&model, &sol.u, &bc.f, &bc.cons, mat.yield_, None, Some(&bc.constraints), None);
        out.push(Study {
            kind: "static".into(),
            summary: summary.clone(),
            material: mat.clone(),
            u: sol.u,
            iterations: sol.iterations,
            residual: sol.residual,
            load_total: bc.load_total,
            groups: Some((bc.constraints.clone(), bc.loads.clone())),
            post: Some(post),
            freqs: Vec::new(),
            shapes: Vec::new(),
            model: model.clone(),
        });
    }
    Ok(out)
}
/// `solveStudy(job, onProgress, cancelled)`: the first case.
pub fn solve_study(job: &Value, on_progress: Progress, cancelled: Cancel) -> FR<Study> {
    solve_study_cases(job, None, on_progress, cancelled)?.into_iter().next().ok_or_else(|| "no case".to_string())
}
