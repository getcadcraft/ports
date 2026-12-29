//! thermal.js `solveThermalStudy` (a whole thermal study: environment → voxel grid → heat solve → summary) and thermal-history.js
//! `stressSteps` with buckling.js `stepAt` (the time steps a thermal-stress history solves). The job is the JSON the Simulation
//! worker receives: `{ mesh: {positions, indices, triFace?}, h, material, faces?, heat, gen?, transient?, elem?, env? }`.

use crate::env::apply_env;
use crate::i18n::t;
use crate::sim_materials::{SimMaterial, read_material};
use crate::thermal::{self as th, Balance, Flux, HeatItem, HeatSummary, Mesh, RadInfo, Transient};
use crate::voxel::{TriMesh, Voxelized, voxelize};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

fn f64s(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
/// The job's mesh (`positions`, `indices`, `triFace`) as a [`TriMesh`].
pub fn tri_mesh_of(v: Option<&Value>) -> TriMesh {
    let Some(m) = v else { return TriMesh::default() };
    TriMesh {
        positions: f64s(m.get("positions")),
        indices: f64s(m.get("indices")).iter().map(|&x| js::usize_of(x as i64)).collect(),
        tri_face: m.get("triFace").filter(|t| t.is_array()).map(|t| f64s(Some(t))),
    }
}
/// The heat part of a job as the solver's [`th::HeatJob`] (the material already read).
pub fn heat_job_of(job: &Value, mat: &SimMaterial) -> th::HeatJob {
    let of = |v: Option<&Value>| jv::as_num(v);
    let heat = job
        .get("heat")
        .and_then(Value::as_array)
        .map(|h| {
            h.iter()
                .map(|it| HeatItem {
                    kind: js::str_of(it.get("type")),
                    faces: f64s(it.get("faces")),
                    t: of(it.get("T")),
                    q: of(it.get("q")),
                    p: of(it.get("P")),
                    h: of(it.get("h")),
                    tamb: of(it.get("Tamb")),
                    eps: of(it.get("eps")),
                })
                .collect()
        })
        .unwrap_or_default();
    let transient = job.get("transient").filter(|x| jv::truthy(Some(x))).map(|x| Transient {
        t0: jv::n(x, "T0"),
        t: jv::n(x, "t"),
        steps: jv::n(x, "steps"),
        theta: of(x.get("theta")).unwrap_or(1.0),
    });
    th::HeatJob {
        material: mat.thermal(),
        face_areas: job
            .get("faces")
            .and_then(Value::as_array)
            .map(|f| f.iter().map(|x| of(x.get("area")).filter(|a| *a != 0.0 && !a.is_nan()).unwrap_or(0.0)).collect()),
        heat,
        generation: of(job.get("gen")).filter(|g| *g != 0.0 && !g.is_nan()).unwrap_or(0.0),
        transient,
        elem: job.get("elem").and_then(Value::as_str).unwrap_or("").to_string(),
    }
}

/// The summary a study reports.
#[derive(Clone, Debug)]
pub struct StudySummary {
    pub elements: usize,
    pub nodes: usize,
    pub dofs: usize,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub odd_rows: usize,
    pub volume: f64,
    pub mass: f64,
}
/// `solveThermalStudy`'s result.
pub struct ThermalStudy {
    pub transient: bool,
    pub summary: StudySummary,
    pub material: SimMaterial,
    pub t: Vec<f64>,
    pub flux: Flux,
    pub heat: HeatSummary,
    pub balance: Balance,
    /// (area, meshArea) of each condition
    pub bc_areas: Vec<(f64, f64)>,
    pub iterations: usize,
    pub residual: f64,
    pub radiation: Option<RadInfo>,
    pub frames: Vec<Vec<f64>>,
    pub times: Vec<f64>,
    pub grid: Voxelized,
    pub mesh: Mesh,
}

/// `solveThermalStudy(job, onProgress, cancelled)`.
pub fn solve_thermal_study(
    job: &Value,
    mut on_progress: Option<&mut dyn FnMut(f64, &str)>,
    cancelled: Option<&dyn Fn() -> bool>,
) -> FR<ThermalStudy> {
    let job = apply_env(job)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Building the voxel mesh");
    }
    let mesh = tri_mesh_of(job.get("mesh"));
    let h = jv::as_num(job.get("h")).unwrap_or(f64::NAN);
    let grid = voxelize(&mesh, h, None, true)?;
    if grid.count == 0 {
        return Err(t("study.thermal.solve.no_elements", &[]));
    }
    let mat = read_material(job.get("material"))?;
    let hj = heat_job_of(&job, &mat);
    let (m, r) = th::heat_on_grid(&hj, &grid.grid, false, None, cancelled, on_progress)?;
    let nodes: usize = m.active.iter().map(|&a| usize::from(a)).sum();
    let summary = StudySummary {
        elements: m.ne,
        nodes,
        dofs: r.res.nfree,
        h: grid.grid.h,
        nx: grid.grid.nx,
        ny: grid.grid.ny,
        nz: grid.grid.nz,
        odd_rows: grid.odd_rows,
        volume: m.volume,
        mass: m.volume * mat.density * 1e-9,
    };
    Ok(ThermalStudy {
        transient: hj.transient.is_some(),
        summary,
        material: mat,
        t: r.res.t.clone(),
        flux: r.flux,
        heat: r.summary,
        balance: r.res.balance.clone(),
        bc_areas: r.bcs.iter().map(|b| (b.area, b.mesh_area)).collect(),
        iterations: r.res.iterations,
        residual: r.res.residual,
        radiation: r.res.radiation.clone(),
        frames: r.res.frames.clone(),
        times: r.res.times.clone(),
        grid,
        mesh: m,
    })
}

/// `stepAt(tr, time)` (buckling.js): the time step a transient thermal load uses → (step, time).
pub fn step_at(tr: &Transient, time: Option<f64>) -> (f64, f64) {
    let dt = tr.t / tr.steps;
    let step = js::max(0.0, js::min(tr.steps, js::round(time.unwrap_or(tr.t) / dt)));
    (step, step * dt)
}

/// The most time steps a stress history solves.
pub const MAX_SOLVES: f64 = 51.0;
/// thermal-history.js `stressSteps(tr, tl)`: [step] for 'time', else `solves` steps evenly over the run (start and end included).
/// `tl` is `{ at?, time?, solves? }`.
pub fn stress_steps(tr: &Transient, tl: &Value) -> Vec<f64> {
    let at = tl.get("at").filter(|a| jv::truthy(Some(a))).map_or_else(|| "worst".to_string(), |a| js::string_of(Some(a)));
    if at == "time" {
        return vec![step_at(tr, jv::as_num(tl.get("time"))).0];
    }
    // `tl.solves || 21`, then `Math.round` of whatever it is (a string that is not a number gives NaN)
    let solves = match tl.get("solves") {
        Some(Value::String(s)) if !s.is_empty() => js::str_num(s),
        Some(Value::Number(_)) => jv::as_num(tl.get("solves")).filter(|s| *s != 0.0 && !s.is_nan()).unwrap_or(21.0),
        Some(Value::Bool(true) | Value::Array(_) | Value::Object(_)) => f64::NAN,
        _ => 21.0,
    };
    let n = js::max(2.0, js::min(MAX_SOLVES, js::round(solves)));
    let mut out: Vec<f64> = Vec::new();
    let mut i = 0.0;
    while i < n {
        let s = js::round(i * tr.steps / (n - 1.0));
        if !out.contains(&s) {
            out.push(s);
        }
        i += 1.0;
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out
}
