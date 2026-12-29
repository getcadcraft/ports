//! thermal-history.js — thermal stress from a transient heat run (DOM-free): a static study whose thermal load is
//! `{ mode: 'transient' }` takes the temperatures of a transient thermal run on the SAME mesh and solves one linear static
//! problem per chosen time step (quasi-static), warm-started from the previous step; σ = D(ε − αΔT). Ported: `stressSteps`
//! (thermal_study.rs), `voxSetup` and `solveThermoHistory` on the voxel mesh. NOT ported: `tetSetup` and the `mesher: 'tet'` path
//! (tetfea.js and tet-elements.js are in the tree now: the tet branch is `thermal_history_tet::solve_thermo_history_tet`, which returns its
//! own result type); a job with `mesher: 'tet'` handed to THIS function is refused with an error that names it.

use crate::buckling::{TempInfo, setup};
use crate::env::apply_env;
use crate::fea::{self, Cancel, Model, PcgOpts, Post, Progress, ThermalIn, pcg, postprocess, preconditioner};
use crate::i18n::{F, t};
use crate::sim_materials::SimMaterial;
use crate::thermal::{self as th, stress_correction};
use crate::thermal_study::{heat_job_of, step_at, stress_steps};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;
pub use crate::thermal_study::MAX_SOLVES;

/// The stress history: one entry per solved step.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub at: String,
    pub times: Vec<f64>,
    pub max_vm: Vec<f64>,
    pub max_vm_at: Vec<Option<[f64; 3]>>,
    pub max_disp: Vec<f64>,
    pub iterations: Vec<usize>,
    pub worst: usize,
}
/// What a step hands to `onFrame`.
pub struct Frame<'a> {
    pub u: &'a [f64],
    pub res: &'a Post,
    pub dt: &'a [f64],
    pub time: f64,
    pub model: &'a Model,
}
/// `solveThermoHistory`'s result: the static result of the worst (or chosen) step plus the history.
pub struct ThermoHistory {
    pub summary: fea::Summary,
    pub material: SimMaterial,
    pub u: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub load_total: [f64; 3],
    pub groups: (Vec<fea::Group>, Vec<fea::Group>),
    pub post: Post,
    pub thermal: TempInfo,
    /// `thermal.heat.end`
    pub heat_end: f64,
    pub dt: Vec<f64>,
    pub history: History,
    pub model: Model,
}

/// `solveThermoHistory(job, onProgress, cancelled, { onFrame })`.
pub fn solve_thermo_history(
    job: &Value,
    mut on_progress: Progress,
    cancelled: Cancel,
    mut on_frame: Option<&mut dyn FnMut(usize, &Frame)>,
) -> FR<ThermoHistory> {
    let job = apply_env(job)?;
    let tl = job.get("thermalLoad").filter(|x| jv::truthy(Some(x)));
    let tr_v = job.get("transient").filter(|x| jv::truthy(Some(x)));
    let (Some(tl), Some(_)) = (tl, tr_v) else { return Err(t("study.thermal.history.needs_transient", &[])) };
    if js::str_of(tl.get("mode")) != "transient" {
        return Err(t("study.thermal.history.needs_transient", &[]));
    }
    if job.get("mesher").and_then(Value::as_str) == Some("tet") {
        return Err("a job with the tet mesher goes to thermal_history_tet::solve_thermo_history_tet".to_string());
    }
    // voxSetup
    let s = setup(&job, fea::reb(&mut on_progress), cancelled, false)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.05, "Preparing the solver");
    }
    let mut prec = preconditioner(&s.model, &s.bc.cons, None);
    let corr = stress_correction(&s.model.kind, s.mat.nu)?;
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
    let fm = &s.bc.f;
    let mut f = vec![0.0; fm.len()];
    let nn = s.model.nn;
    let mut dt = vec![0.0; nn];
    let mut hist = History { at: at.to_string(), times: times.clone(), ..Default::default() };
    let mut x0: Option<Vec<f64>> = None;
    let mut best: Option<(usize, Vec<f64>, Post, Vec<f64>)> = None;
    let (mut worst_res, mut iterations) = (0.0, 0usize);
    let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
    for i in 0..frames.len() {
        if cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        let tt = &frames[i];
        for n in 0..nn {
            dt[n] = if s.model.active[n] != 0 { tt[n] - tref } else { 0.0 };
        }
        let ft = th::thermal_load_vector(&s.mesh, s.mat.e, s.mat.nu, alpha, &dt, None)?;
        for k in 0..f.len() {
            f[k] = fm[k] + ft[k];
        }
        let sol = pcg(&s.model, &s.bc.cons, &f, &PcgOpts { x0: x0.as_deref(), tol, ..Default::default() }, Some(&mut prec), None, None)?;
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
        x0 = Some(sol.u.clone());
        iterations += sol.iterations;
        worst_res = js::max(worst_res, sol.residual);
        let dtc = dt.clone();
        let tin = ThermalIn { dt: &dtc, alpha, corr: corr.as_deref() };
        let res = postprocess(&s.model, &sol.u, &f, &s.bc.cons, s.mat.yield_, None, Some(&s.bc.constraints), Some(&tin));
        hist.max_vm.push(res.max_vm.value);
        hist.max_vm_at.push(res.max_vm.at);
        hist.max_disp.push(res.max_disp.value);
        hist.iterations.push(sol.iterations);
        if let Some(cb) = on_frame.as_deref_mut() {
            cb(i, &Frame { u: &sol.u, res: &res, dt: &dtc, time: times[i], model: &s.model });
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
        if s.model.active[n] != 0 {
            lo = js::min(lo, bdt[n]);
            hi = js::max(hi, bdt[n]);
        }
    }
    let end = times.last().copied().unwrap_or(f64::NAN);
    Ok(ThermoHistory {
        summary: s.summary,
        material: s.mat,
        u: bu,
        iterations,
        residual: worst_res,
        load_total: s.bc.load_total,
        groups: (s.bc.constraints, s.bc.loads),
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
        model: s.model,
    })
}
