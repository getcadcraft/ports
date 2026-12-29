//! fea.js `refineMesh`, `sampleField`, `onMesh` (a display mesh and a grid field sampled on it) and thermal-worker.js `thermalSolve` /
//! `plotMeshOf` (the thermal op of the Simulation worker without its progress and buffer-transfer plumbing).

use crate::thermal::Grid;
use crate::thermal_study::{ThermalStudy, solve_thermal_study, tri_mesh_of};
use crate::voxel::TriMesh;
use crate::{js, jv};
use serde_json::Value;
use std::collections::HashMap;

pub type FR<T> = Result<T, String>;

/// A display mesh: Float32 positions, Uint32 indices, Int32 face of each triangle.
#[derive(Clone, Debug, Default)]
pub struct PlotMesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    pub tri_face: Vec<i32>,
}

/// `refineMesh(mesh, lim, maxTris)`: every edge longer than `lim` is split at its midpoint (shared edges once) until none is
/// longer, or until about `max_tris` triangles; up to 12 passes.
pub fn refine_mesh(mesh: &TriMesh, lim: f64, max_tris: usize) -> PlotMesh {
    let mut p: Vec<f64> = mesh.positions.clone();
    let mut idx: Vec<usize> = mesh.indices.clone();
    let mut tf: Option<Vec<f64>> = mesh.tri_face.clone();
    let l2 = lim * lim;
    for _pass in 0..12 {
        let d2 = |p: &[f64], a: usize, b: usize| {
            (p[3 * a] - p[3 * b]).powi(2) + (p[3 * a + 1] - p[3 * b + 1]).powi(2) + (p[3 * a + 2] - p[3 * b + 2]).powi(2)
        };
        let key = |a: usize, b: usize| if a < b { (a, b) } else { (b, a) };
        let mut order: Vec<(usize, usize)> = Vec::new();
        let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
        let mut t = 0;
        while t + 2 < idx.len() {
            for k in 0..3 {
                let (a, b) = (idx[t + k], idx[t + (k + 1) % 3]);
                let q = key(a, b);
                if a * 3 + 2 >= p.len() || b * 3 + 2 >= p.len() {
                    continue;
                }
                if !mid.contains_key(&q) && d2(&p, a, b) > l2 {
                    mid.insert(q, usize::MAX);
                    order.push(q);
                }
            }
            t += 3;
        }
        let marked = order.len();
        if marked == 0 || idx.len() / 3 + marked * 2 > max_tris {
            break;
        }
        for q in &order {
            let (a, b) = *q;
            mid.insert(*q, p.len() / 3);
            let m = [(p[3 * a] + p[3 * b]) / 2.0, (p[3 * a + 1] + p[3 * b + 1]) / 2.0, (p[3 * a + 2] + p[3 * b + 2]) / 2.0];
            p.extend_from_slice(&m);
        }
        let (mut ni, mut nf): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
        let mut t = 0;
        while t + 2 < idx.len() {
            let v = [idx[t], idx[t + 1], idx[t + 2]];
            let m: Vec<Option<usize>> = (0..3).map(|k| mid.get(&key(v[k], v[(k + 1) % 3])).copied()).collect();
            let f = tf.as_ref().map_or(0.0, |x| x.get(t / 3).copied().unwrap_or(f64::NAN));
            let mut tri = |a: usize, b: usize, c: usize| {
                ni.extend_from_slice(&[a, b, c]);
                nf.push(f);
            };
            let n = m.iter().filter(|x| x.is_some()).count();
            let mm: Vec<usize> = m.iter().map(|x| x.unwrap_or(usize::MAX)).collect();
            if n == 0 {
                tri(v[0], v[1], v[2]);
            } else if n == 3 {
                tri(v[0], mm[0], mm[2]);
                tri(mm[0], v[1], mm[1]);
                tri(mm[2], mm[1], v[2]);
                tri(mm[0], mm[1], mm[2]);
            } else {
                // rotate so the first split edge is v0–v1
                let mut r = m.iter().position(|x| x.is_some()).unwrap_or(0);
                if n == 2 && m[(r + 2) % 3].is_some() {
                    r = (r + 2) % 3;
                }
                let (a, b, c) = (v[r], v[(r + 1) % 3], v[(r + 2) % 3]);
                let (ab, bc) = (mm[r], mm[(r + 1) % 3]);
                if n == 1 {
                    tri(a, ab, c);
                    tri(ab, b, c);
                } else {
                    tri(a, ab, c);
                    tri(ab, b, bc);
                    tri(ab, bc, c);
                }
            }
            t += 3;
        }
        idx = ni;
        tf = Some(nf);
    }
    let n_tri = idx.len() / 3;
    PlotMesh {
        positions: p.iter().map(|&x| x as f32).collect(),
        indices: idx.iter().map(|&x| x as u32).collect(),
        tri_face: match tf {
            Some(f) => f.iter().map(|&x| if x.is_finite() { x.trunc() as i32 } else { 0 }).collect(),
            None => vec![0; n_tri],
        },
    }
}

/// A grid model: the grid and the active nodes (`model.grid`, `model.active`).
pub struct GridModel<'a> {
    pub grid: &'a Grid,
    pub active: &'a [u8],
}

/// `sampleField(model, values, comps, p)`: a nodal grid field at a point, trilinear over the cell's active corners (renormalised);
/// the nearest cell with active corners when the point's own has none; NaN when there is none.
pub fn sample_field(model: &GridModel, values: &[f64], comps: usize, p: [f64; 3]) -> Vec<f64> {
    let g = model.grid;
    let nxn = g.nx + 1;
    let nxy = nxn * (g.ny + 1);
    let (fx, fy, fz) = ((p[0] - g.origin[0]) / g.h, (p[1] - g.origin[1]) / g.h, (p[2] - g.origin[2]) / g.h);
    let mut out = vec![0.0; comps];
    if fx.is_nan() || fy.is_nan() || fz.is_nan() {
        out.iter_mut().for_each(|o| *o = f64::NAN);
        return out;
    }
    let clamp = |f: f64, n: usize| js::min(n as f64 - 1.0, js::max(0.0, f.floor())) as i64;
    for ring in 0..=2i64 {
        out.iter_mut().for_each(|o| *o = 0.0);
        let mut wsum = 0.0;
        let (i0, j0, k0) = (clamp(fx, g.nx), clamp(fy, g.ny), clamp(fz, g.nz));
        for dk in -ring..=ring + 1 {
            for dj in -ring..=ring + 1 {
                for di in -ring..=ring + 1 {
                    let (i, j, k) = (i0 + di, j0 + dj, k0 + dk);
                    if i < 0 || j < 0 || k < 0 || i > g.nx as i64 || j > g.ny as i64 || k > g.nz as i64 {
                        continue;
                    }
                    let n = i as usize + nxn * j as usize + nxy * k as usize;
                    if model.active.get(n).copied().unwrap_or(0) == 0 {
                        continue;
                    }
                    let r = (ring + 1) as f64;
                    let w = js::max(0.0, 1.0 - (fx - i as f64).abs() / r)
                        * js::max(0.0, 1.0 - (fy - j as f64).abs() / r)
                        * js::max(0.0, 1.0 - (fz - k as f64).abs() / r);
                    if w <= 0.0 {
                        continue;
                    }
                    for (c, o) in out.iter_mut().enumerate() {
                        *o += w * values.get(comps * n + c).copied().unwrap_or(f64::NAN);
                    }
                    wsum += w;
                }
            }
        }
        if wsum > 0.0 {
            out.iter_mut().for_each(|o| *o /= wsum);
            return out;
        }
    }
    out.iter_mut().for_each(|o| *o = f64::NAN);
    out
}

/// The grid field sampled at every vertex of a plot mesh, as Float32 (`sample` of thermal-worker.js).
pub fn sample_on_mesh(model: &GridModel, values: &[f64], comps: usize, pm: &PlotMesh) -> Vec<f32> {
    let nv = pm.positions.len() / 3;
    let mut out = vec![0f32; nv * comps];
    for v in 0..nv {
        let p = [f64::from(pm.positions[3 * v]), f64::from(pm.positions[3 * v + 1]), f64::from(pm.positions[3 * v + 2])];
        let t = sample_field(model, values, comps, p);
        for c in 0..comps {
            out[comps * v + c] = t[c] as f32;
        }
    }
    out
}

/// `onMesh(model, res, u, mesh)`: per-vertex von Mises, displacement magnitude and displacement of a part mesh. `vm_node` = `res.vmNode`.
pub fn on_mesh(model: &GridModel, vm_node: &[f64], u: &[f64], mesh: &PlotMesh) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let nv = mesh.positions.len() / 3;
    let (mut vm, mut disp, mut uv) = (vec![0f32; nv], vec![0f32; nv], vec![0f32; nv * 3]);
    let vmv: Vec<f64> = vm_node.iter().map(|&v| if v.is_finite() { v } else { 0.0 }).collect();
    for v in 0..nv {
        let p = [f64::from(mesh.positions[v * 3]), f64::from(mesh.positions[v * 3 + 1]), f64::from(mesh.positions[v * 3 + 2])];
        vm[v] = sample_field(model, &vmv, 1, p)[0] as f32;
        let t = sample_field(model, u, 3, p);
        for c in 0..3 {
            uv[v * 3 + c] = t[c] as f32;
        }
        disp[v] = js::hypot3(t[0], t[1], t[2]) as f32;
    }
    (vm, disp, uv)
}

/// `plotMeshOf(job)`: the job's mesh split to edges of at most `job.h`.
pub fn plot_mesh_of(job: &Value) -> PlotMesh {
    refine_mesh(&tri_mesh_of(job.get("mesh")), jv::as_num(job.get("h")).unwrap_or(f64::NAN), 400_000)
}

/// What `thermalSolve` returns beyond the study itself: the plot mesh, T and |q| (W/m²) and q per vertex, and per stored frame T.
pub struct ThermalSolve {
    pub study: ThermalStudy,
    pub t: Vec<f32>,
    pub q: Vec<f32>,
    pub qv: Vec<f32>,
    pub frames: Vec<Vec<f32>>,
    pub plot_mesh: PlotMesh,
}
/// thermal-worker.js `thermalSolve(job)`.
pub fn thermal_solve(job: &Value, on_progress: Option<&mut dyn FnMut(f64, &str)>) -> FR<ThermalSolve> {
    let r = solve_thermal_study(job, on_progress, None)?;
    let pm = plot_mesh_of(job);
    let model = GridModel { grid: &r.grid.grid, active: &r.mesh.active };
    let t = sample_on_mesh(&model, &r.t, 1, &pm);
    let qn: Vec<f64> = r.flux.node.iter().map(|&v| if v.is_finite() { v * 1e6 } else { 0.0 }).collect();
    let qv = sample_on_mesh(&model, &qn, 3, &pm);
    let q: Vec<f32> =
        (0..t.len()).map(|v| js::hypot3(f64::from(qv[3 * v]), f64::from(qv[3 * v + 1]), f64::from(qv[3 * v + 2])) as f32).collect();
    let frames = if r.transient { r.frames.iter().map(|f| sample_on_mesh(&model, f, 1, &pm)).collect() } else { Vec::new() };
    Ok(ThermalSolve { study: r, t, q, qv, frames, plot_mesh: pm })
}
