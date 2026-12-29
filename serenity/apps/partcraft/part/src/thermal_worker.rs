//! thermal-worker.js — the thermal-stress, buckling and thermal-history ops of the Simulation compute worker, without the
//! worker's progress throttle and buffer transfers. (`thermalSolve` and `plotMeshOf` are in fea_plot.rs; `printWarp` is
//! [`crate::print_warp::print_warp`]; `thermoHistorySolve` here is the voxel path: a job with `mesher: 'tet'` is refused by
//! thermal_history.rs.)

use crate::buckling::{Buckling, TempInfo, ThermoStatic, solve_buckling, solve_thermo_static};
use crate::fea::{Cancel, Post, Progress, Summary};
use crate::fea_plot::{GridModel, PlotMesh, on_mesh, plot_mesh_of, sample_on_mesh};
use crate::thermal::Grid;
use crate::thermal_history::{Frame, History, ThermoHistory, solve_thermo_history};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

/// The per-vertex fields of a plot mesh.
#[derive(Clone, Debug, Default)]
pub struct Vertex {
    pub vm: Vec<f32>,
    pub disp: Vec<f32>,
    pub u: Vec<f32>,
    pub dt: Option<Vec<f32>>,
}

/// `thermoStaticSolve(job)`: solveThermoStatic's result with the fields on the plot mesh (and ΔT per vertex).
pub struct ThermoStaticSolve {
    pub study: ThermoStatic,
    pub vertex: Vertex,
    pub plot_mesh: PlotMesh,
}
pub fn thermo_static_solve(job: &Value, on_progress: Progress) -> FR<ThermoStaticSolve> {
    let r = solve_thermo_static(job, on_progress, None)?;
    let pm = plot_mesh_of(job);
    let gm = GridModel { grid: &r.grid.grid, active: &r.model.active };
    let vm_node: Vec<f64> = r.post.vm_node.iter().map(|&v| f64::from(v)).collect();
    let (vm, disp, u) = on_mesh(&gm, &vm_node, &r.u, &pm);
    let dt = r.dt.as_ref().map(|d| sample_on_mesh(&gm, d, 1, &pm));
    Ok(ThermoStaticSolve { vertex: Vertex { vm, disp, u, dt }, plot_mesh: pm, study: r })
}

/// `bucklingSolve(job)`: solveBuckling's result with each mode shape sampled on the plot mesh and scaled to max |u| = 1.
pub struct BucklingSolve {
    pub study: Buckling,
    pub shapes: Vec<Vec<f32>>,
    pub plot_mesh: PlotMesh,
}
pub fn buckling_solve(job: &Value, on_progress: Progress) -> FR<BucklingSolve> {
    let r = solve_buckling(job, on_progress, None)?;
    let pm = plot_mesh_of(job);
    let gm = GridModel { grid: &r.grid.grid, active: &r.model.active };
    let shapes = r
        .shapes
        .iter()
        .map(|u| {
            let mut out = sample_on_mesh(&gm, u, 3, &pm);
            let mut mx = 0.0f64;
            for v in (0..out.len()).step_by(3) {
                mx = js::max(mx, js::hypot3(f64::from(out[v]), f64::from(out[v + 1]), f64::from(out[v + 2])));
            }
            let d = if mx == 0.0 || mx.is_nan() { 1.0 } else { mx };
            for x in out.iter_mut() {
                *x = (f64::from(*x) / d) as f32;
            }
            out
        })
        .collect();
    Ok(BucklingSolve { shapes, plot_mesh: pm, study: r })
}

/// `thermoHistorySolve(job)` (voxel mesh): the worst (or chosen) step's result, the history and a vertex field set per stress step.
pub struct HistorySolve {
    pub study: ThermoHistory,
    pub vertex: Vertex,
    pub frames: Vec<Vertex>,
    pub plot_mesh: PlotMesh,
}
pub fn thermo_history_solve(job: &Value, on_progress: Progress) -> FR<HistorySolve> {
    let pm = plot_mesh_of(job);
    let mut frames: Vec<Vertex> = Vec::new();
    let r = {
        let mut cb = |_i: usize, f: &Frame| {
            let m = f.model;
            let grid = Grid { nx: m.nx, ny: m.ny, nz: m.nz, h: m.h, origin: m.origin, solid: Vec::new(), surf: None };
            let gm = GridModel { grid: &grid, active: &m.active };
            let vm_node: Vec<f64> = f.res.vm_node.iter().map(|&v| f64::from(v)).collect();
            let (vm, disp, u) = on_mesh(&gm, &vm_node, f.u, &pm);
            frames.push(Vertex { vm, disp, u, dt: Some(sample_on_mesh(&gm, f.dt, 1, &pm)) });
        };
        solve_thermo_history(job, on_progress, None, Some(&mut cb))?
    };
    let vertex = frames.get(r.history.worst).cloned().unwrap_or_default();
    Ok(HistorySolve { study: r, vertex, frames, plot_mesh: pm })
}
