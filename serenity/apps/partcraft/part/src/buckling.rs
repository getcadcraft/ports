//! buckling.js — thermal stress and linear (eigenvalue) buckling on the voxel mesh (DOM-free). Element-level work goes through
//! thermal.js's ELEMENT and MESH INTERFACES (here [`StructMesh`]; the voxel [`th::Mesh`] implements it), so a tet mesh that
//! provides them can reuse `geometric_operator` / `stress_at_points` / `buckling_eigen` with its own structural solve.
//!
//! Ported: `stressAtPoints`, `geometricOperator`, `elementBlocks`, `bucklingEigen`, `setup`, `solveThermoStatic`,
//! `solveBuckling` (`stepAt` is in thermal_study.rs). Not ported: the thread-pool branch of `solveBuckling` (pool.js
//! `blockOperator`, `hexOperator`: the same operators on worker threads).

use crate::env::apply_env;
use crate::fea::{
    self, Bc, Cancel, Group, Model, PcgOpts, Post, Progress, Summary, ThermalIn, bcs_of, boundary_conditions, exact_area_of, make_model,
    pcg, postprocess, preconditioner, rigid_check, summary_of,
};
use crate::i18n::{F, t};
use crate::sim_materials::{SimMaterial, read_material, tonnes_per_mm3};
use crate::thermal::{self as th, Mesh, ThermalTerm, stress_correction, voxel_mesh};
use crate::thermal_study::{heat_job_of, step_at, tri_mesh_of};
use crate::voxel::{Voxelized, voxelize};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

/// thermal.js's MESH INTERFACE as the structural functions read it.
pub trait StructMesh {
    fn ne(&self) -> usize;
    fn npe(&self) -> usize;
    /// integration points per element for stresses and the geometric stiffness
    fn nip(&self) -> usize;
    fn conn(&self) -> &[usize];
    fn elem_x(&self, e: usize, x: &mut [f64]);
    fn stress_points(&self, x: &[f64], e: f64, nu: f64, ue: &[f64], out: &mut [f64], th: Option<&ThermalTerm>) -> FR<()>;
    fn geometric_stiffness(&self, x: &[f64], sig: &[f64], out: &mut [f64]);
}
impl StructMesh for Mesh {
    fn ne(&self) -> usize {
        self.ne
    }
    fn npe(&self) -> usize {
        self.npe
    }
    fn nip(&self) -> usize {
        th::NIP
    }
    fn conn(&self) -> &[usize] {
        &self.conn
    }
    fn elem_x(&self, e: usize, x: &mut [f64]) {
        Mesh::elem_x(self, e, x);
    }
    fn stress_points(&self, x: &[f64], e: f64, nu: f64, ue: &[f64], out: &mut [f64], thm: Option<&ThermalTerm>) -> FR<()> {
        self.element.stress_points(x, e, nu, ue, out, thm)
    }
    fn geometric_stiffness(&self, x: &[f64], sig: &[f64], out: &mut [f64]) {
        self.element.geometric_stiffness(x, sig, out);
    }
}

/// `stressAtPoints(mesh, u, { E, nu }, th, scale)`: σ at every element's integration points (6·nip per element). `thermal`:
/// (alpha, dT per node).
pub fn stress_at_points(
    mesh: &dyn StructMesh,
    u: &[f64],
    e_mod: f64,
    nu: f64,
    thermal: Option<(f64, &[f64])>,
    scale: Option<&[f64]>,
) -> FR<Vec<f64>> {
    let (ne, npe, nip) = (mesh.ne(), mesh.npe(), mesh.nip());
    let mut out = vec![0.0; ne * nip * 6];
    let mut x = vec![0.0; 3 * npe];
    let mut ue = vec![0.0; 3 * npe];
    let mut te = vec![0.0; npe];
    let mut sg = vec![0.0; 6 * nip];
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        for a in 0..npe {
            let n = mesh.conn()[e * npe + a];
            ue[3 * a] = u[3 * n];
            ue[3 * a + 1] = u[3 * n + 1];
            ue[3 * a + 2] = u[3 * n + 2];
            if let Some((_, dt)) = thermal {
                te[a] = dt[n];
            }
        }
        let term = thermal.map(|(alpha, _)| ThermalTerm { alpha, dt: &te });
        mesh.stress_points(&x, e_mod * scale.map_or(1.0, |s| s[e]), nu, &ue, &mut sg, term.as_ref())?;
        out[e * nip * 6..(e + 1) * nip * 6].copy_from_slice(&sg);
    }
    Ok(out)
}

/// `geometricOperator(mesh, sig, s)`: y = s · Kσ x (3 dofs per node), element by element.
pub fn geometric_operator(mesh: &dyn StructMesh, sig: &[f64], s: f64, x: &[f64], y: &mut [f64]) {
    let (ne, npe, nip) = (mesh.ne(), mesh.npe(), mesh.nip());
    let mut xe = vec![0.0; 3 * npe];
    let mut g = vec![0.0; npe * npe];
    y.fill(0.0);
    for e in 0..ne {
        mesh.elem_x(e, &mut xe);
        mesh.geometric_stiffness(&xe, &sig[e * nip * 6..(e + 1) * nip * 6], &mut g);
        for a in 0..npe {
            let na = 3 * mesh.conn()[e * npe + a];
            let (mut t0, mut t1, mut t2) = (0.0, 0.0, 0.0);
            for b in 0..npe {
                let gg = g[a * npe + b];
                let nb = 3 * mesh.conn()[e * npe + b];
                t0 += gg * x[nb];
                t1 += gg * x[nb + 1];
                t2 += gg * x[nb + 2];
            }
            y[na] += s * t0;
            y[na + 1] += s * t1;
            y[na + 2] += s * t2;
        }
    }
}

/// `elementBlocks(mesh, sig)`: every element's geometric stiffness block (npe² each).
pub fn element_blocks(mesh: &dyn StructMesh, sig: &[f64]) -> Vec<f64> {
    let (ne, npe, nip) = (mesh.ne(), mesh.npe(), mesh.nip());
    let q = npe * npe;
    let mut out = vec![0.0; ne * q];
    let mut x = vec![0.0; 3 * npe];
    let mut g = vec![0.0; q];
    for e in 0..ne {
        mesh.elem_x(e, &mut x);
        mesh.geometric_stiffness(&x, &sig[e * nip * 6..(e + 1) * nip * 6], &mut g);
        out[e * q..(e + 1) * q].copy_from_slice(&g);
    }
    out
}

/// `bucklingEigen`'s result.
#[derive(Clone, Debug)]
pub struct Eigen {
    pub factors: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
    pub iterations: usize,
    pub converged: bool,
    pub negative: Option<f64>,
}

/// `bucklingEigen({ n, solve, applyK, applyG, modes, maxIter, tol, onProgress, cancelled })`: the largest μ of K⁻¹ G φ = μ φ
/// (G = −Kσ) by subspace iteration with Rayleigh–Ritz → factors λ = 1/μ (lowest positive first) and shapes.
#[allow(clippy::too_many_arguments)]
pub fn buckling_eigen(
    n: usize,
    solve: &mut dyn FnMut(&[f64], Option<&[f64]>) -> FR<Vec<f64>>,
    apply_k: &mut dyn FnMut(&[f64], &mut [f64]),
    apply_g: &mut dyn FnMut(&[f64], &mut [f64]),
    modes: usize,
    max_iter: usize,
    tol: f64,
    mut on_progress: Progress,
    cancelled: Cancel,
) -> FR<Eigen> {
    let q = js::max(modes as f64 + 4.0, js::min(2.0 * modes as f64, modes as f64 + 8.0)) as usize;
    let mut rnd: f64 = 4321.0;
    let mut rand = || {
        rnd = (rnd * 1103515245.0 + 12345.0) % 2147483648.0;
        rnd / 2147483648.0 - 0.5
    };
    let mut x: Vec<Vec<f64>> = (0..q).map(|_| (0..n).map(|_| rand()).collect()).collect();
    let mut y: Vec<Option<Vec<f64>>> = vec![None; q];
    let mut mu: Vec<f64> = Vec::new();
    let mut prev: Option<Vec<f64>> = None;
    let mut it = 0usize;
    let mut converged = false;
    let mut g = vec![0.0; n];
    while it < max_iter {
        if cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        let mut z: Vec<Vec<f64>> = Vec::new();
        for k in 0..q {
            apply_g(&x[k], &mut g);
            z.push(solve(&g, y[k].as_deref())?);
        }
        let kz: Vec<Vec<f64>> = z
            .iter()
            .map(|zz| {
                let mut o = vec![0.0; n];
                apply_k(zz, &mut o);
                o
            })
            .collect();
        let gz: Vec<Vec<f64>> = z
            .iter()
            .map(|zz| {
                let mut o = vec![0.0; n];
                apply_g(zz, &mut o);
                o
            })
            .collect();
        let mut kr = vec![0.0; q * q];
        let mut gr = vec![0.0; q * q];
        for a in 0..q {
            for b in a..q {
                let (mut sk, mut sg) = (0.0, 0.0);
                for i in 0..n {
                    sk += z[a][i] * kz[b][i];
                    sg += z[a][i] * gz[b][i];
                }
                kr[a * q + b] = sk;
                kr[b * q + a] = sk;
                gr[a * q + b] = sg;
                gr[b * q + a] = sg;
            }
        }
        let (li, values, vectors) = fea::ritz(&gr, &kr, q, false)?;
        let mut order: Vec<usize> = (0..q).collect();
        order.sort_by(|&a, &b| values[b].partial_cmp(&values[a]).unwrap_or(std::cmp::Ordering::Equal));
        mu = order.iter().map(|&i| values[i]).collect();
        x = fea::ritz_vectors(&z, &li, &vectors, &order, q, n);
        y = x.iter().enumerate().map(|(k, xx)| Some(xx.iter().map(|v| v * mu[k]).collect())).collect();
        if let Some(p) = on_progress.as_deref_mut() {
            p((it + 1) as f64 / max_iter as f64, &format!("Buckling: iteration {}", it + 1));
        }
        let want: Vec<f64> = mu.iter().take(modes).copied().collect();
        if let Some(pv) = &prev {
            if want.iter().enumerate().all(|(i, &m)| (m - pv[i]).abs() <= tol * m.abs()) {
                converged = true;
                it += 1;
                break;
            }
        }
        prev = Some(want);
        it += 1;
    }
    let pos: Vec<usize> = (0..mu.len()).filter(|&i| mu[i] > 0.0).take(modes).collect();
    let negs: Vec<f64> = mu.iter().copied().filter(|&m| m < 0.0).collect();
    Ok(Eigen {
        factors: pos.iter().map(|&i| 1.0 / mu[i]).collect(),
        shapes: pos.iter().map(|&i| x[i].clone()).collect(),
        iterations: it,
        converged,
        negative: if negs.is_empty() { None } else { Some(1.0 / negs.iter().copied().fold(f64::INFINITY, f64::min)) },
    })
}

// ------------------------------------------------------------------------------------------- jobs

/// A uniform or field thermal load of a job: the rise over the stress-free temperature per node, with the heat run behind it.
pub struct ThermalLoad {
    pub dt: Vec<f64>,
    pub alpha: f64,
    pub corr: Option<Vec<f64>>,
    /// (step, time) of a transient field
    pub at: Option<(f64, f64)>,
}
/// What `setup` returns.
pub struct Setup {
    pub mat: SimMaterial,
    pub grid: Voxelized,
    pub model: Model,
    pub bc: Bc,
    pub mesh: Mesh,
    pub thermal: Option<ThermalLoad>,
    pub heat: Option<th::HeatOnMesh>,
    pub summary: Summary,
}

/// `setup(job, onProgress, cancelled, { thermal })`: the model, loads (mechanical + thermal) and constraints of a static or
/// buckling job on a fresh voxel grid. `with_thermal` false: the structural pieces only.
pub fn setup(job: &Value, mut on_progress: Progress, cancelled: Cancel, with_thermal: bool) -> FR<Setup> {
    let mat = read_material(job.get("material"))?;
    let rho = tonnes_per_mm3(mat.density);
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Building the voxel mesh");
    }
    let tm = tri_mesh_of(job.get("mesh"));
    let h = jv::as_num(job.get("h")).unwrap_or(f64::NAN);
    let grid = voxelize(&tm, h, None, true)?;
    if grid.count == 0 {
        return Err(t("study.fea.no_elements", &[]));
    }
    let kind = match job.get("elem") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "h8i".to_string(),
    };
    let model = make_model(&grid.grid, mat.e, mat.nu, &kind, None)?;
    let exact = exact_area_of(job);
    let bcs = bcs_of(job.get("bcs"));
    let mut bc = boundary_conditions(&model, &grid, &tm, &bcs, rho, true, exact.as_deref(), None)?;
    if let Some(free) = rigid_check(&model, &bc.cons) {
        return Err(t("study.fea.not_held", &[("free", F::S(free.join(", ")))]));
    }
    let mesh = voxel_mesh(&grid.grid, &kind, None);
    let mut thermal = None;
    let mut heat = None;
    let tl = job.get("thermalLoad").filter(|x| jv::truthy(Some(x)));
    if let (true, Some(tl)) = (with_thermal, tl) {
        let mode = js::str_of(tl.get("mode"));
        if !mode.is_empty() && mode != "none" {
            if !(mat.alpha.unwrap_or(f64::NAN) >= 0.0) {
                return Err(t("study.buckling.no_alpha", &[]));
            }
            let alpha = mat.alpha.unwrap_or(f64::NAN);
            let tref = jv::finite(tl.get("Tref")).unwrap_or(20.0);
            let mut dt = vec![0.0; model.nn];
            let mut at = None;
            if mode == "uniform" {
                let d = jv::as_num(tl.get("dT")).unwrap_or(f64::NAN);
                for n in 0..model.nn {
                    if model.active[n] == 1 {
                        dt[n] = d;
                    }
                }
            } else if let Some(temps) = job.get("temperatures").filter(|x| x.is_array()) {
                let tv: Vec<f64> =
                    temps.as_array().map(|a| a.iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()).unwrap_or_default();
                for n in 0..model.nn {
                    if model.active[n] == 1 {
                        dt[n] = tv.get(n).copied().unwrap_or(f64::NAN) - tref;
                    }
                }
            } else {
                if let Some(p) = on_progress.as_deref_mut() {
                    p(0.0, "Temperatures");
                }
                let hj = heat_job_of(job, &mat);
                let tr = hj.transient;
                if mode == "transient" && tr.is_none() {
                    return Err(t("study.thermal.history.needs_transient", &[]));
                }
                let a = if mode == "transient" { tr.as_ref().map(|tr| step_at(tr, jv::as_num(tl.get("time")))) } else { None };
                at = a;
                let (_, run) = match a {
                    Some((step, _)) => th::heat_on_grid(&hj, &grid.grid, false, Some(vec![step]), cancelled, None)?,
                    None => th::heat_on_grid(&hj, &grid.grid, true, None, cancelled, None)?,
                };
                {
                    let tt: &Vec<f64> = if a.is_some() { &run.res.frames[0] } else { &run.res.t };
                    for n in 0..model.nn {
                        if model.active[n] == 1 {
                            dt[n] = tt[n] - tref;
                        }
                    }
                }
                heat = Some(run);
            }
            let ft = th::thermal_load_vector(&mesh, mat.e, mat.nu, alpha, &dt, None)?;
            for i in 0..ft.len() {
                bc.f[i] += ft[i];
            }
            thermal = Some(ThermalLoad { dt, alpha, corr: stress_correction(&kind, mat.nu)?, at });
        }
    }
    let summary = summary_of(&model, &grid, rho);
    Ok(Setup { mat, grid, model, bc, mesh, thermal, heat, summary })
}

/// `tempInfo(s)`.
#[derive(Clone, Debug)]
pub struct TempInfo {
    pub min_dt: f64,
    pub max_dt: f64,
    pub heat: Option<(th::Spot, th::Spot, th::Balance)>,
    pub time: Option<f64>,
}
fn temp_info(s: &Setup) -> Option<TempInfo> {
    let tl = s.thermal.as_ref()?;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (n, &a) in s.model.active.iter().enumerate() {
        if a != 0 {
            lo = js::min(lo, tl.dt[n]);
            hi = js::max(hi, tl.dt[n]);
        }
    }
    Some(TempInfo {
        min_dt: lo,
        max_dt: hi,
        heat: s.heat.as_ref().map(|h| (h.summary.min_t.clone(), h.summary.max_t.clone(), h.res.balance.clone())),
        time: tl.at.map(|a| a.1),
    })
}

/// `solveThermoStatic`'s result.
pub struct ThermoStatic {
    pub summary: Summary,
    pub material: SimMaterial,
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub load_total: [f64; 3],
    pub groups: (Vec<Group>, Vec<Group>),
    pub post: Post,
    pub thermal: Option<TempInfo>,
    pub dt: Option<Vec<f64>>,
    pub model: Model,
    pub grid: Voxelized,
}
/// `solveThermoStatic(job, onProgress, cancelled)`: a static study with a thermal load.
pub fn solve_thermo_static(job: &Value, mut on_progress: Progress, cancelled: Cancel) -> FR<ThermoStatic> {
    let job = apply_env(job)?;
    let s = setup(&job, fea::reb(&mut on_progress), cancelled, true)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Preparing the solver");
    }
    let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
    let mut prec = preconditioner(&s.model, &s.bc.cons, None);
    let sol =
        pcg(&s.model, &s.bc.cons, &s.bc.f, &PcgOpts { tol, ..Default::default() }, Some(&mut prec), fea::reb(&mut on_progress), cancelled)?;
    if !sol.converged {
        return Err(t("study.fea.no_converge", &[("res", F::S(th::to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))]));
    }
    if let Some(p) = on_progress.as_deref_mut() {
        p(1.0, "Stresses");
    }
    let tin = s.thermal.as_ref().map(|tl| ThermalIn { dt: &tl.dt, alpha: tl.alpha, corr: tl.corr.as_deref() });
    let post = postprocess(&s.model, &sol.u, &s.bc.f, &s.bc.cons, s.mat.yield_, None, Some(&s.bc.constraints), tin.as_ref());
    let thermal = temp_info(&s);
    let dt = s.thermal.as_ref().map(|t| t.dt.clone());
    Ok(ThermoStatic {
        summary: s.summary,
        material: s.mat,
        u: sol.u,
        iterations: sol.iterations,
        residual: sol.residual,
        load_total: s.bc.load_total,
        groups: (s.bc.constraints, s.bc.loads),
        post,
        thermal,
        dt,
        model: s.model,
        grid: s.grid,
    })
}

/// `solveBuckling`'s result.
pub struct Buckling {
    pub summary: Summary,
    pub material: SimMaterial,
    pub factors: Vec<f64>,
    pub shapes: Vec<Vec<f64>>,
    pub converged: bool,
    pub eig_iterations: usize,
    pub solves: usize,
    pub solve_residual: f64,
    pub negative: Option<f64>,
    pub load_total: [f64; 3],
    pub load_magnitude: f64,
    pub pre_max_vm: fea::MaxAt,
    pub pre_max_disp: fea::MaxAt,
    pub reaction: [f64; 3],
    pub pre_iterations: usize,
    pub thermal: Option<TempInfo>,
    pub model: Model,
    pub grid: Voxelized,
}
/// `solveBuckling(job, onProgress, cancelled)`: pre-stress under the study's loads, then the lowest `modes` load factors.
pub fn solve_buckling(job: &Value, mut on_progress: Progress, cancelled: Cancel) -> FR<Buckling> {
    let job = apply_env(job)?;
    let s = setup(&job, fea::reb(&mut on_progress), cancelled, true)?;
    let (model, bc, mesh, mat) = (&s.model, &s.bc, &s.mesh, &s.mat);
    let mut prec = preconditioner(model, &bc.cons, None);
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Pre-stress");
    }
    let sol = pcg(model, &bc.cons, &bc.f, &PcgOpts { tol: 1e-10, ..Default::default() }, Some(&mut prec), None, cancelled)?;
    if !sol.converged {
        return Err(t(
            "study.buckling.prestress_no_converge",
            &[("res", F::S(th::to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))],
        ));
    }
    let thin = s.thermal.as_ref().map(|tl| (tl.alpha, tl.dt.as_slice()));
    let sig = stress_at_points(mesh, &sol.u, mat.e, mat.nu, thin, None)?;
    let n = 3 * model.nn;
    let mut solves = 0usize;
    let mut worst = 0.0;
    let modes = jv::as_num(job.get("modes")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(4.0) as usize;
    let eig = {
        let mut solve = |b: &[f64], x0: Option<&[f64]>| -> FR<Vec<f64>> {
            let r = pcg(model, &bc.cons, b, &PcgOpts { x0, tol: 1e-9, ..Default::default() }, Some(&mut prec), None, cancelled)?;
            solves += 1;
            if !r.converged {
                worst = js::max(worst, r.residual);
            }
            Ok(r.u)
        };
        let mut apply_k = |x: &[f64], y: &mut [f64]| model.apply_k(x, y, None);
        let mut apply_g = |x: &[f64], y: &mut [f64]| geometric_operator(mesh, &sig, -1.0, x, y);
        buckling_eigen(n, &mut solve, &mut apply_k, &mut apply_g, modes, 80, 1e-6, fea::reb(&mut on_progress), cancelled)?
    };
    if eig.factors.is_empty() {
        return Err(match eig.negative {
            Some(f) => t("study.buckling.none_reversed", &[("f", F::S(js::to_precision(f, 4)))]),
            None => t("study.buckling.none", &[]),
        });
    }
    let tin = s.thermal.as_ref().map(|tl| ThermalIn { dt: &tl.dt, alpha: tl.alpha, corr: tl.corr.as_deref() });
    let pre = postprocess(model, &sol.u, &bc.f, &bc.cons, mat.yield_, None, None, tin.as_ref());
    let l = js::hypot(&bc.load_total);
    let thermal = temp_info(&s);
    Ok(Buckling {
        summary: s.summary.clone(),
        material: s.mat.clone(),
        factors: eig.factors,
        shapes: eig.shapes,
        converged: eig.converged,
        eig_iterations: eig.iterations,
        solves,
        solve_residual: worst,
        negative: eig.negative,
        load_total: bc.load_total,
        load_magnitude: l,
        pre_max_vm: pre.max_vm,
        pre_max_disp: pre.max_disp,
        reaction: pre.reaction,
        pre_iterations: sol.iterations,
        thermal,
        model: s.model.clone(),
        grid: s.grid.clone(),
    })
}
