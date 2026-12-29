//! thermal-history.js on tetrahedra (`mesher: 'tet'`): `tetSetup` and the tet branch of `solveThermoHistory`: the stress history of a
//! transient heat run on the SAME quadratic-tet mesh, one linear static solve per chosen time step (AMG / IC(0) PCG warm-started
//! from the previous step), σ = D(ε − αΔT). The voxel branch is `thermal_history.rs`; the two return different result types
//! (the voxel one carries the grid model), so the tet branch is a function of its own.

use crate::buckling::TempInfo;
use crate::env::apply_env;
use crate::fea::{Cancel, Progress, bcs_of, exact_area_of, reb};
use crate::i18n::{F, t};
use crate::sim_materials::{SimMaterial, read_material, tonnes_per_mm3};
use crate::tet_elements::tet_mesh_adapter;
use crate::tet_fea::{
    BcOpts, PcgOpts, PostOpts, PostThermal, System, TetBc, TetGroup, TetMeshes, TetPost, TetSummary, assemble, mesh_job, mesh_summary,
    system, tet_boundary_conditions, tet_pcg, tet_postprocess, tet_rigid_check,
};
use crate::thermal::{self as th, Mesh};
use crate::thermal_history::History;
use crate::thermal_study::{heat_job_of, stress_steps};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

/// What `tetSetup` returns (the closures `solve` and `post` are methods).
pub struct TetHistorySetup {
    pub mat: SimMaterial,
    pub bc: TetBc,
    pub mesh: Mesh,
    pub summary: TetSummary,
    pub k: Vec<f64>,
    sys: System,
}

/// `tetSetup(job, onProgress)`: the structural side on tets (tet-elements.js `setupTet` without its thermal part).
pub fn tet_setup(job: &Value, meshes: &TetMeshes, mut on_progress: Progress) -> FR<TetHistorySetup> {
    let mat = read_material(job.get("material"))?;
    let rho = tonnes_per_mm3(mat.density);
    let model = &meshes.model;
    let asm = {
        let mut cb = |f: f64| {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.3 + 0.05 * f, "Assembling");
            }
        };
        assemble(model, mat.e, mat.nu, rho, false, Some(&mut cb))?
    };
    let exact = exact_area_of(job);
    let bcs = bcs_of(job.get("bcs"));
    let bc = tet_boundary_conditions(
        model,
        &bcs,
        &BcOpts { density: rho, exact_area: exact.as_deref(), node_vol_n: Some(&asm.node_vol_n), faces: Some(&meshes.faces) },
    )?;
    if let Some(free) = tet_rigid_check(model, &bc.cons) {
        return Err(t("study.thermal.not_held", &[("motions", F::S(free.join(", ")))]));
    }
    let mesh = tet_mesh_adapter(model);
    let summary = mesh_summary(&meshes.tm, &meshes.t10, model, rho);
    if let Some(p) = on_progress {
        p(0.4, "Preconditioner");
    }
    let sys = system(model, &asm.k, &bc.cons, None)?;
    Ok(TetHistorySetup { mat, bc, mesh, summary, k: asm.k, sys })
}

/// `solveThermoHistory`'s result on tets.
pub struct TetHistory {
    pub summary: TetSummary,
    pub material: SimMaterial,
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub load_total: [f64; 3],
    pub constraints: Vec<TetGroup>,
    pub loads: Vec<TetGroup>,
    pub post: TetPost,
    pub thermal: TempInfo,
    /// `thermal.heat.end`
    pub heat_end: f64,
    pub dt: Vec<f64>,
    pub history: History,
}

/// `solveThermoHistory(job, onProgress, cancelled)` for a job with `mesher: 'tet'`. `on_frame(i, u, post, dT, time)` is the JS `onFrame`.
pub fn solve_thermo_history_tet(
    job: &Value,
    mut on_progress: Progress,
    cancelled: Cancel,
    mut on_frame: Option<&mut dyn FnMut(usize, &[f64], &TetPost, &[f64], f64)>,
) -> FR<(TetHistory, TetMeshes)> {
    let job = apply_env(job)?;
    let tl = job.get("thermalLoad").filter(|x| jv::truthy(Some(x)));
    let tr_v = job.get("transient").filter(|x| jv::truthy(Some(x)));
    let (Some(tl), Some(_)) = (tl, tr_v) else { return Err(t("study.thermal.history.needs_transient", &[])) };
    if js::str_of(tl.get("mode")) != "transient" {
        return Err(t("study.thermal.history.needs_transient", &[]));
    }
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Meshing");
    }
    let meshes = mesh_job(&job, reb(&mut on_progress))?;
    let model = &meshes.model;
    let mut s = tet_setup(&job, &meshes, reb(&mut on_progress))?;
    let alpha = s.mat.alpha.unwrap_or(f64::NAN);
    if !(alpha >= 0.0) {
        return Err(t("study.thermal.mat.missing", &[("what", F::S(t("study.thermal.mat.alpha", &[])))]));
    }
    let hj = heat_job_of(&job, &s.mat);
    let Some(tr) = hj.transient else { return Err(t("study.thermal.history.needs_transient", &[])) };
    let steps = stress_steps(&tr, tl);
    let tref = jv::finite(tl.get("Tref")).unwrap_or(20.0);
    let at = if tl.get("at").and_then(Value::as_str) == Some("time") { "time" } else { "worst" };
    let heat = {
        let mut hp = |f: f64, what: &str| {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.1 + 0.4 * f, &format!("Temperatures: {what}"));
            }
        };
        th::heat_on_mesh(&hj, &s.mesh, false, Some(steps.clone()), cancelled, Some(&mut hp))?
    };
    let (frames, times) = (&heat.res.frames, &heat.res.times);
    let fm = s.bc.f.clone();
    let mut f = vec![0.0; fm.len()];
    let nn = model.n;
    let mut dt = vec![0.0; nn];
    let mut hist = History { at: at.to_string(), times: times.clone(), ..Default::default() };
    let mut x0: Option<Vec<f64>> = None;
    let mut best: Option<(usize, Vec<f64>, TetPost, Vec<f64>)> = None;
    let (mut worst_res, mut iterations) = (0.0, 0usize);
    let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
    for i in 0..frames.len() {
        if cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        let tt = &frames[i];
        for n in 0..nn {
            dt[n] = if s.mesh.active[n] != 0 { tt[n] - tref } else { 0.0 };
        }
        let ft = th::thermal_load_vector(&s.mesh, s.mat.e, s.mat.nu, alpha, &dt, None)?;
        for k in 0..f.len() {
            f[k] = fm[k] + ft[k];
        }
        let sol = tet_pcg(model, &mut s.sys, &f, &PcgOpts { x0: x0.as_deref(), tol, ..Default::default() }, None, None)?;
        if !sol.converged {
            return Err(t(
                "study.thermal.history.not_converged",
                &[
                    ("time", F::S(js::to_precision(times[i], 4))),
                    ("residual", F::S(th::to_exponential1(sol.residual))),
                    ("n", F::N(sol.iterations as f64)),
                ],
            ));
        }
        iterations += sol.iterations;
        worst_res = js::max(worst_res, sol.residual);
        x0 = Some(sol.u.clone());
        let dtc = dt.clone();
        let res = tet_postprocess(
            model,
            &s.k,
            &sol.u,
            &f,
            &s.bc.cons,
            &PostOpts {
                e: s.mat.e,
                nu: s.mat.nu,
                yield_stress: s.mat.yield_,
                groups: Some(&s.bc.constraints),
                thermal: Some(PostThermal { alpha, dt: &dtc }),
            },
        );
        hist.max_vm.push(res.max_vm.value);
        hist.max_vm_at.push(res.max_vm.at);
        hist.max_disp.push(res.max_disp.value);
        hist.iterations.push(sol.iterations);
        if let Some(cb) = on_frame.as_deref_mut() {
            cb(i, &sol.u, &res, &dtc, times[i]);
        }
        if best.as_ref().is_none_or(|b| res.max_vm.value > b.2.max_vm.value) {
            hist.worst = i;
            best = Some((i, sol.u.clone(), res, dtc));
        }
        if let Some(p) = on_progress.as_deref_mut() {
            p(
                0.5 + 0.5 * (i + 1) as f64 / frames.len() as f64,
                &format!("Stress at {} s ({} of {})", js::to_precision(times[i], 3), i + 1, frames.len()),
            );
        }
    }
    let Some((bi, bu, bpost, bdt)) = best else { return Err("no steps".to_string()) };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for n in 0..nn {
        if s.mesh.active[n] != 0 {
            lo = js::min(lo, bdt[n]);
            hi = js::max(hi, bdt[n]);
        }
    }
    let end = times.last().copied().unwrap_or(f64::NAN);
    let r = TetHistory {
        summary: s.summary,
        material: s.mat,
        u: bu,
        iterations,
        residual: worst_res,
        load_total: s.bc.load_total,
        constraints: s.bc.constraints,
        loads: s.bc.loads,
        post: bpost,
        thermal: TempInfo {
            min_dt: lo,
            max_dt: hi,
            heat: Some((heat.summary.min_t.clone(), heat.summary.max_t.clone(), heat.res.balance.clone())),
            time: Some(times[bi]),
        },
        heat_end: end,
        dt: bdt,
        history: hist,
    };
    Ok((r, meshes))
}
