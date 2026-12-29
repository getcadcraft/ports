//! tet-elements.js (0.17.0): the quadratic tetrahedron in thermal.js's ELEMENT and MESH INTERFACES, and the tetrahedral versions of
//! the thermal, thermal-stress and buckling studies (DOM-free).
//!
//! `Tet10` is the element: conductivity ∫k∇Nᵀ∇N and the thermal load ∫BᵀDαΔT by the 4-point rule, capacity and heat load by the
//! 64-point rule (`lumped` = HRZ scaling), the gradient at the centroid, stresses at the 4 Gauss points, the geometric stiffness,
//! and the T6 boundary facets (6 nodes). It is wired into [`crate::thermal::Elem`], so `solve_heat`, `heat_flux`,
//! `thermal_load_vector`, `heat_bcs` and the structural functions of buckling.rs run unchanged on [`tet_mesh_adapter`]'s mesh.
//! (In the JS the element registers itself in `ELEMENTS` on import; here `thermal::Elem::Tet10` is the registration.)
//!
//! The studies mirror thermal.js `solveThermalStudy` and buckling.js `solveThermoStatic` / `solveBuckling` with the tet mesh and
//! tetfea.js's solver. Not ported: the thread pool (none in the JS either for tets).

use crate::buckling::{TempInfo, buckling_eigen, stress_at_points};
use crate::env::apply_env;
use crate::fea::{Cancel, Progress, bcs_of, reb};
use crate::i18n::{F, t};
use crate::sim_materials::{SimMaterial, read_material, tonnes_per_mm3};
use crate::tet_fea::{
    BcOpts, Combined, PcgOpts, PostOpts, PostThermal, TetMeshes, TetModel, TetStudy, TetSummary, assemble, jac, mass_mul, mesh_job,
    mesh_summary, node_entry, rule64, sh4, sh64, shape_errors, system, tet_boundary_conditions, tet_pcg, tet_postprocess, tet_rigid_check,
    tri6,
};
use crate::thermal::{self as th, Elem, Facets, HeatOnMesh, Mesh, ThermalTerm, elastic_d, to_exponential1};
use crate::thermal_study::{heat_job_of, step_at};
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

const ID10: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
const GA: f64 = 0.5854101966249685;
const GB: f64 = 0.1381966011250105;
const EDGES10: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

fn c0_dn() -> &'static [[f64; 3]; 10] {
    static C0: std::sync::OnceLock<crate::tet_fea::Shape> = std::sync::OnceLock::new();
    &C0.get_or_init(|| crate::tet_fea::t10_shape(0.25, 0.25, 0.25)).dn
}

/// `facetRule(Xf, fn)`: ∫ over the T6 facet `xf` (18 coordinates): `f(N, dA)` per rule point.
pub fn facet_rule(xf: &[f64], f: &mut dyn FnMut(&[f64; 6], f64)) {
    for [_, l1, l2, w] in tri6() {
        let (n, d1, d2) = crate::tet_fea::t6(l1, l2);
        let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
        for k in 0..6 {
            for c in 0..3 {
                a[c] += d1[k] * xf[3 * k + c];
                b[c] += d2[k] * xf[3 * k + c];
            }
        }
        f(&n, js::hypot3(a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]) * w / 2.0);
    }
}

/// `TET10`: the quadratic tetrahedron (10 nodes, 4 integration points, T6 facets).
#[derive(Clone, Copy, Debug)]
pub struct Tet10;
impl Tet10 {
    pub fn conductivity(&self, x: &[f64], k: f64, out: &mut [f64]) {
        for o in out.iter_mut().take(100) {
            *o = 0.0;
        }
        let mut g = [0.0; 30];
        for p in 0..4 {
            let det = jac(x, &ID10, &sh4()[p].dn, &mut g);
            let w = crate::tet_fea::GP4[p][3] * det * k;
            for a in 0..10 {
                for b in 0..10 {
                    out[a * 10 + b] += w * (g[3 * a] * g[3 * b] + g[3 * a + 1] * g[3 * b + 1] + g[3 * a + 2] * g[3 * b + 2]);
                }
            }
        }
    }
    pub fn capacity(&self, x: &[f64], rc: f64, out: &mut [f64], lumped: bool) {
        let mut m = [0.0; 100];
        let mut g = [0.0; 30];
        let (r64, s64) = (rule64(), sh64());
        for p in 0..s64.len() {
            let w = r64[p][3] * jac(x, &ID10, &s64[p].dn, &mut g) * rc;
            let n = &s64[p].n;
            for a in 0..10 {
                for b in 0..10 {
                    m[a * 10 + b] += w * n[a] * n[b];
                }
            }
        }
        if !lumped {
            out[..100].copy_from_slice(&m);
            return;
        }
        let (mut tot, mut dsum) = (0.0, 0.0);
        for v in &m {
            tot += v;
        }
        for a in 0..10 {
            dsum += m[a * 11];
        }
        for a in 0..10 {
            out[a] = m[a * 11] * tot / dsum;
        }
    }
    pub fn heat_load(&self, x: &[f64], q: f64, out: &mut [f64]) {
        for o in out.iter_mut().take(10) {
            *o = 0.0;
        }
        let mut g = [0.0; 30];
        let (r64, s64) = (rule64(), sh64());
        for p in 0..s64.len() {
            let w = r64[p][3] * jac(x, &ID10, &s64[p].dn, &mut g) * q;
            for a in 0..10 {
                out[a] += w * s64[p].n[a];
            }
        }
    }
    pub fn gradient(&self, x: &[f64], te: &[f64], out: &mut [f64]) {
        let mut g = [0.0; 30];
        jac(x, &ID10, c0_dn(), &mut g);
        out[0] = 0.0;
        out[1] = 0.0;
        out[2] = 0.0;
        for a in 0..10 {
            for i in 0..3 {
                out[i] += g[3 * a + i] * te[a];
            }
        }
    }
    pub fn thermal_load(&self, x: &[f64], e: f64, nu: f64, alpha: f64, dt: &[f64], out: &mut [f64]) {
        for o in out.iter_mut().take(30) {
            *o = 0.0;
        }
        let d = elastic_d(nu);
        let dn = d[0] + d[1] + d[2];
        let mut g = [0.0; 30];
        for p in 0..4 {
            let det = jac(x, &ID10, &sh4()[p].dn, &mut g);
            let n = &sh4()[p].n;
            let mut tt = 0.0;
            for a in 0..10 {
                tt += n[a] * dt[a];
            }
            let s = crate::tet_fea::GP4[p][3] * det * e * alpha * tt * dn;
            for a in 0..10 {
                out[3 * a] += s * g[3 * a];
                out[3 * a + 1] += s * g[3 * a + 1];
                out[3 * a + 2] += s * g[3 * a + 2];
            }
        }
    }
    pub fn stress_points(&self, x: &[f64], e: f64, nu: f64, ue: &[f64], out: &mut [f64], thm: Option<&ThermalTerm>) {
        let d = elastic_d(nu);
        let mut g = [0.0; 30];
        for p in 0..4 {
            jac(x, &ID10, &sh4()[p].dn, &mut g);
            let (mut e0, mut e1, mut e2, mut e3, mut e4, mut e5) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            for a in 0..10 {
                let (dx, dy, dz, ux, uy, uz) = (g[3 * a], g[3 * a + 1], g[3 * a + 2], ue[3 * a], ue[3 * a + 1], ue[3 * a + 2]);
                e0 += dx * ux;
                e1 += dy * uy;
                e2 += dz * uz;
                e3 += dy * ux + dx * uy;
                e4 += dz * uy + dy * uz;
                e5 += dz * ux + dx * uz;
            }
            let mut et = 0.0;
            if let Some(th) = thm {
                let n = &sh4()[p].n;
                for a in 0..10 {
                    et += n[a] * th.dt[a];
                }
                et *= th.alpha;
            }
            let eps = [e0 - et, e1 - et, e2 - et, e3, e4, e5];
            for r in 0..6 {
                let mut s = 0.0;
                for k in 0..6 {
                    s += d[r * 6 + k] * eps[k];
                }
                out[6 * p + r] = e * s;
            }
        }
    }
    pub fn geometric_stiffness(&self, x: &[f64], sig: &[f64], out: &mut [f64]) {
        for o in out.iter_mut().take(100) {
            *o = 0.0;
        }
        let mut g = [0.0; 30];
        for p in 0..4 {
            let det = jac(x, &ID10, &sh4()[p].dn, &mut g);
            let w = crate::tet_fea::GP4[p][3] * det;
            let s = &sig[6 * p..6 * p + 6];
            let m = [s[0], s[3], s[5], s[3], s[1], s[4], s[5], s[4], s[2]];
            for a in 0..10 {
                let ga = [g[3 * a], g[3 * a + 1], g[3 * a + 2]];
                let t0 = m[0] * ga[0] + m[3] * ga[1] + m[6] * ga[2];
                let t1 = m[1] * ga[0] + m[4] * ga[1] + m[7] * ga[2];
                let t2 = m[2] * ga[0] + m[5] * ga[1] + m[8] * ga[2];
                for b in 0..10 {
                    out[a * 10 + b] += w * (t0 * g[3 * b] + t1 * g[3 * b + 1] + t2 * g[3 * b + 2]);
                }
            }
        }
    }
    /// `face.mass(Xf, out)` (36 entries).
    pub fn face_mass(&self, xf: &[f64], out: &mut [f64]) {
        for o in out.iter_mut().take(36) {
            *o = 0.0;
        }
        facet_rule(xf, &mut |n, da| {
            for a in 0..6 {
                for b in 0..6 {
                    out[a * 6 + b] += n[a] * n[b] * da;
                }
            }
        });
    }
    /// `face.load(Xf, out)` (6 entries).
    pub fn face_load(&self, xf: &[f64], out: &mut [f64]) {
        for o in out.iter_mut().take(6) {
            *o = 0.0;
        }
        facet_rule(xf, &mut |n, da| {
            for a in 0..6 {
                out[a] += n[a] * da;
            }
        });
    }
}

/// `tetMeshAdapter(model)`: the MESH INTERFACE on a tetfea.js model (its RCM numbering, 3 dofs per node in the structural solve).
pub fn tet_mesh_adapter(model: &TetModel) -> Mesh {
    let b6: &[usize] = model.btri6.as_deref().unwrap_or(&[]);
    let nb = b6.len() / 6;
    let mut area = vec![0.0; nb];
    let mut xf = [0.0; 18];
    let mut l = [0.0; 6];
    for f in 0..nb {
        for c in 0..6 {
            let n = b6[6 * f + c];
            xf[3 * c] = model.x[3 * n];
            xf[3 * c + 1] = model.x[3 * n + 1];
            xf[3 * c + 2] = model.x[3 * n + 2];
        }
        Tet10.face_load(&xf, &mut l);
        let mut s = 0.0;
        for v in &l {
            s += v;
        }
        area[f] = s;
    }
    let mut volume = 0.0;
    let mut g = [0.0; 30];
    let ne = model.tets10.len() / 10;
    for e in 0..ne {
        let mut x = [0.0; 30];
        for a in 0..10 {
            let n = model.tets10[10 * e + a];
            x[3 * a] = model.x[3 * n];
            x[3 * a + 1] = model.x[3 * n + 1];
            x[3 * a + 2] = model.x[3 * n + 2];
        }
        for p in 0..4 {
            volume += crate::tet_fea::GP4[p][3] * jac(&x, &ID10, &sh4()[p].dn, &mut g);
        }
    }
    Mesh::custom(
        Elem::Tet10,
        model.x.clone(),
        ne,
        model.tets10.clone(),
        volume,
        Facets { npf: 6, nodes: b6.to_vec(), area },
        model.bface.clone(),
    )
}

// ---------------------------------------------------------------------------------------- studies

/// `heatOnTets`' result (thermal.js `heatOnMesh`'s, on the tet mesh).
pub type HeatOnTets = HeatOnMesh;
/// `heatOnTets(job, model, onProgress, cancelled, { steadyOnly })`: the job's heat problem on a meshed tet model.
pub fn heat_on_tets(
    job: &Value,
    model: &TetModel,
    on_progress: Progress,
    cancelled: Cancel,
    steady_only: bool,
) -> FR<(SimMaterial, Mesh, HeatOnTets)> {
    let mat = read_material(job.get("material"))?;
    let mesh = tet_mesh_adapter(model);
    let hj = heat_job_of(job, &mat);
    let run = th::heat_on_mesh(&hj, &mesh, steady_only, None, cancelled, on_progress)?;
    Ok((mat, mesh, run))
}

/// What `heatErrorZZ` returns.
pub struct HeatZz {
    pub err: Vec<f32>,
    pub err_sq: f64,
    pub energy: f64,
    pub error_pct: f64,
}
/// `heatErrorZZ(model, T, k)`: the Zienkiewicz–Zhu error estimate of a heat solution on tets (`k` in solver units).
pub fn heat_error_zz(model: &TetModel, tt: &[f64], k: f64) -> HeatZz {
    let (m, n) = (model.tets10.len() / 10, model.n);
    let mut qn = vec![0.0; 3 * n];
    let mut cnt = vec![0.0; n];
    let mut el_q = vec![0.0; m * 12];
    let exq = |vals: &[f64; 4], i: usize| -> f64 {
        let mut s = 0.0;
        for v in vals {
            s += v;
        }
        (vals[i] - GB * s) / (GA - GB)
    };
    let mut x = [0.0; 30];
    let mut g = [0.0; 30];
    let elem_x = |e: usize, x: &mut [f64; 30]| {
        for a in 0..10 {
            let nd = model.tets10[10 * e + a];
            x[3 * a] = model.x[3 * nd];
            x[3 * a + 1] = model.x[3 * nd + 1];
            x[3 * a + 2] = model.x[3 * nd + 2];
        }
    };
    for e in 0..m {
        elem_x(e, &mut x);
        let mut qg = [0.0; 12];
        for p in 0..4 {
            jac(&x, &ID10, &sh4()[p].dn, &mut g);
            let (mut gx, mut gy, mut gz) = (0.0, 0.0, 0.0);
            for a in 0..10 {
                let tv = tt[model.tets10[10 * e + a]];
                gx += g[3 * a] * tv;
                gy += g[3 * a + 1] * tv;
                gz += g[3 * a + 2] * tv;
            }
            qg[3 * p] = -k * gx;
            qg[3 * p + 1] = -k * gy;
            qg[3 * p + 2] = -k * gz;
        }
        el_q[12 * e..12 * e + 12].copy_from_slice(&qg);
        let mut cq = [0.0; 12];
        for c in 0..3 {
            let mut tmp = [0.0; 4];
            for p in 0..4 {
                tmp[p] = qg[3 * p + c];
            }
            for i in 0..4 {
                cq[3 * i + c] = exq(&tmp, i);
            }
        }
        for a in 0..10 {
            let [i, j] = if a < 4 { [a, a] } else { EDGES10[a - 4] };
            let nd = model.tets10[10 * e + a];
            for c in 0..3 {
                qn[3 * nd + c] += (cq[3 * i + c] + cq[3 * j + c]) / 2.0;
            }
            cnt[nd] += 1.0;
        }
    }
    for i in 0..n {
        for c in 0..3 {
            qn[3 * i + c] /= if cnt[i] == 0.0 { 1.0 } else { cnt[i] };
        }
    }
    let mut err = vec![0.0f32; m];
    let (mut err_sq, mut energy) = (0.0, 0.0);
    for e in 0..m {
        elem_x(e, &mut x);
        let mut s = 0.0;
        for p in 0..4 {
            let w = crate::tet_fea::GP4[p][3] * jac(&x, &ID10, &sh4()[p].dn, &mut g);
            let nsh = &sh4()[p].n;
            let (mut d0, mut d1, mut d2) = (0.0, 0.0, 0.0);
            for a in 0..10 {
                let nd = model.tets10[10 * e + a];
                d0 += nsh[a] * qn[3 * nd];
                d1 += nsh[a] * qn[3 * nd + 1];
                d2 += nsh[a] * qn[3 * nd + 2];
            }
            let (q0, q1, q2) = (el_q[12 * e + 3 * p], el_q[12 * e + 3 * p + 1], el_q[12 * e + 3 * p + 2]);
            s += w * ((d0 - q0).powi(2) + (d1 - q1).powi(2) + (d2 - q2).powi(2)) / k;
            energy += w * (q0 * q0 + q1 * q1 + q2 * q2) / k;
        }
        err[e] = s.sqrt() as f32;
        err_sq += s;
    }
    HeatZz { err, err_sq, energy, error_pct: 100.0 * (err_sq / js::max(1e-300, energy + err_sq)).sqrt() }
}

/// What `solveTetThermal(OnMesh)` returns.
pub struct TetThermal {
    pub transient: bool,
    pub summary: TetSummary,
    pub material: SimMaterial,
    pub heat: HeatOnTets,
    pub mesh: Mesh,
    /// (area, meshArea) of each heat condition
    pub bc_areas: Vec<(f64, f64)>,
    pub zz: Option<HeatZz>,
}
/// `solveTetThermal(job, onProgress, cancelled)`: a thermal study on tets.
pub fn solve_tet_thermal(job: &Value, mut on_progress: Progress, cancelled: Cancel) -> FR<(TetThermal, TetMeshes)> {
    let job = apply_env(job)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Meshing");
    }
    let meshes = mesh_job(&job, reb(&mut on_progress))?;
    let r = solve_tet_thermal_on_mesh(&job, &meshes, on_progress, cancelled)?;
    Ok((r, meshes))
}
/// `solveTetThermalOnMesh(job, { tm, t10, model }, ...)`: the thermal solve of a job on a mesh already made; steady runs carry the
/// ZZ estimate.
pub fn solve_tet_thermal_on_mesh(job: &Value, meshes: &TetMeshes, mut on_progress: Progress, cancelled: Cancel) -> FR<TetThermal> {
    let job = apply_env(job)?;
    let model = &meshes.model;
    let (mat, mesh, run) = {
        let mut cb = |f: f64, w: &str| {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.3 + 0.7 * f, w);
            }
        };
        heat_on_tets(&job, model, Some(&mut cb), cancelled, false)?
    };
    let mut summary = mesh_summary(&meshes.tm, &meshes.t10, model, tonnes_per_mm3(mat.density));
    summary.dofs = run.res.nfree;
    let transient = jv::truthy(job.get("transient"));
    let zz = if transient { None } else { Some(heat_error_zz(model, &run.res.t, th::thermal_material(&mat.thermal(), false, false)?.0)) };
    let bc_areas = run.bcs.iter().map(|b| (b.area, b.mesh_area)).collect();
    Ok(TetThermal { transient, summary, material: mat, heat: run, mesh, bc_areas, zz })
}

/// The thermal load of a tet setup: the rise over the stress-free temperature per node.
pub struct TetThermalLoad {
    pub dt: Vec<f64>,
    pub alpha: f64,
    /// (step, time) of a transient field
    pub at: Option<(f64, f64)>,
}
/// What `setupTet` returns.
pub struct TetSetup {
    pub mat: SimMaterial,
    pub asm: crate::tet_fea::Assembled,
    pub bc: crate::tet_fea::TetBc,
    pub mesh: Mesh,
    pub thermal: Option<TetThermalLoad>,
    pub heat: Option<HeatOnTets>,
    pub summary: TetSummary,
    pub sys: crate::tet_fea::System,
}
/// `setupTet(job, onProgress, cancelled, given)`: loads (mechanical + thermal) and supports of a static / buckling job on a mesh
/// already made (the JS makes it here when none is given: [`mesh_job`] does that for the caller).
pub fn setup_tet(job: &Value, meshes: &TetMeshes, mut on_progress: Progress, cancelled: Cancel) -> FR<TetSetup> {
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
    let exact_area = crate::fea::exact_area_of(job);
    let bcs = bcs_of(job.get("bcs"));
    let mut bc = tet_boundary_conditions(
        model,
        &bcs,
        &BcOpts { density: rho, exact_area: exact_area.as_deref(), node_vol_n: Some(&asm.node_vol_n), faces: Some(&meshes.faces) },
    )?;
    if let Some(free) = tet_rigid_check(model, &bc.cons) {
        return Err(t("study.fea.not_held", &[("free", F::S(free.join(", ")))]));
    }
    let mesh = tet_mesh_adapter(model);
    let (mut thermal, mut heat) = (None, None);
    let tl = job.get("thermalLoad").filter(|x| jv::truthy(Some(x)));
    if let Some(tl) = tl {
        let mode = js::str_of(tl.get("mode"));
        if !mode.is_empty() && mode != "none" {
            if !(mat.alpha.unwrap_or(f64::NAN) >= 0.0) {
                return Err(t("study.buckling.no_alpha", &[]));
            }
            let alpha = mat.alpha.unwrap_or(f64::NAN);
            let tref = jv::finite(tl.get("Tref")).unwrap_or(20.0);
            let mut dt = vec![0.0; model.n];
            let mut at = None;
            if mode == "uniform" {
                let d = jv::as_num(tl.get("dT")).unwrap_or(f64::NAN);
                dt.iter_mut().for_each(|v| *v = d);
            } else if let Some(temps) = job.get("temperatures").filter(|x| jv::truthy(Some(x))) {
                let tv: Vec<f64> = jv::arr(Some(temps)).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
                for (n, d) in dt.iter_mut().enumerate() {
                    *d = tv.get(n).copied().unwrap_or(f64::NAN) - tref;
                }
            } else if mode == "transient" {
                let hj = heat_job_of(job, &mat);
                let Some(tr) = hj.transient else { return Err(t("study.thermal.history.needs_transient", &[])) };
                if let Some(p) = on_progress.as_deref_mut() {
                    p(0.35, "Temperatures over time");
                }
                let a = step_at(&tr, jv::as_num(tl.get("time")));
                at = Some(a);
                let run = th::heat_on_mesh(&hj, &mesh, false, Some(vec![a.0]), cancelled, None)?;
                for (n, d) in dt.iter_mut().enumerate() {
                    *d = run.res.frames[0][n] - tref;
                }
                heat = Some(run);
            } else {
                if let Some(p) = on_progress.as_deref_mut() {
                    p(0.35, "Temperatures");
                }
                let (_, _, run) = heat_on_tets(job, model, None, cancelled, true)?;
                for (n, d) in dt.iter_mut().enumerate() {
                    *d = run.res.t[n] - tref;
                }
                heat = Some(run);
            }
            let ft = th::thermal_load_vector(&mesh, mat.e, mat.nu, alpha, &dt, None)?;
            for i in 0..ft.len() {
                bc.f[i] += ft[i];
            }
            thermal = Some(TetThermalLoad { dt, alpha, at });
        }
    }
    let summary = mesh_summary(&meshes.tm, &meshes.t10, model, rho);
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.4, "Preconditioner");
    }
    let sys = system(model, &asm.k, &bc.cons, None)?;
    Ok(TetSetup { mat, asm, bc, mesh, thermal, heat, summary, sys })
}
/// `tempInfo(s)`.
pub fn temp_info(s: &TetSetup) -> Option<TempInfo> {
    let tl = s.thermal.as_ref()?;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &v in &tl.dt {
        lo = js::min(lo, v);
        hi = js::max(hi, v);
    }
    Some(TempInfo {
        min_dt: lo,
        max_dt: hi,
        heat: s.heat.as_ref().map(|h| (h.summary.min_t.clone(), h.summary.max_t.clone(), h.res.balance.clone())),
        time: tl.at.map(|a| a.1),
    })
}

/// What `solveTetThermoStatic` returns: the static study plus the thermal load's figures.
pub struct TetThermoStatic {
    pub study: TetStudy,
    pub thermal: Option<TempInfo>,
    pub dt: Option<Vec<f64>>,
}
/// `solveTetThermoStatic(job, onProgress, cancelled)`: a static study with a thermal load on tets (σ = D(ε − αΔT)).
pub fn solve_tet_thermo_static(job: &Value, mut on_progress: Progress, cancelled: Cancel) -> FR<(TetThermoStatic, TetMeshes)> {
    let job = apply_env(job)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.0, "Meshing");
    }
    let meshes = mesh_job(&job, reb(&mut on_progress))?;
    let r = solve_tet_thermo_static_on_mesh(&job, &meshes, on_progress, cancelled)?;
    Ok((r, meshes))
}
/// `solveTetThermoStatic` on a mesh already made.
pub fn solve_tet_thermo_static_on_mesh(
    job: &Value,
    meshes: &TetMeshes,
    mut on_progress: Progress,
    cancelled: Cancel,
) -> FR<TetThermoStatic> {
    let model = &meshes.model;
    let mut s = setup_tet(job, meshes, reb(&mut on_progress), cancelled)?;
    let tol = jv::as_num(job.get("tol")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1e-8);
    let sol = {
        let mut cb = |f: f64, w: &str| {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.45 + 0.5 * f, w);
            }
        };
        tet_pcg(model, &mut s.sys, &s.bc.f, &PcgOpts { tol, ..Default::default() }, Some(&mut cb), cancelled)?
    };
    if !sol.converged {
        return Err(t("study.fea.no_converge", &[("res", F::S(to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))]));
    }
    let thm = s.thermal.as_ref().map(|tl| PostThermal { alpha: tl.alpha, dt: &tl.dt });
    let post = tet_postprocess(
        model,
        &s.asm.k,
        &sol.u,
        &s.bc.f,
        &s.bc.cons,
        &PostOpts { e: s.mat.e, nu: s.mat.nu, yield_stress: s.mat.yield_, groups: Some(&s.bc.constraints), thermal: thm },
    );
    let thermal = temp_info(&s);
    let dt = s.thermal.as_ref().map(|t| t.dt.clone());
    let study = TetStudy {
        kind: "static".into(),
        summary: s.summary,
        material: s.mat,
        u: sol.u,
        iterations: sol.iterations,
        residual: sol.residual,
        load_total: s.bc.load_total,
        constraints: s.bc.constraints,
        loads: s.bc.loads,
        post: Some(post),
        freqs: Vec::new(),
        shapes: Vec::new(),
        residuals: Vec::new(),
        estimates: None,
        k: s.asm.k,
        f: s.bc.f,
        system_kind: s.sys.kind.clone(),
    };
    Ok(TetThermoStatic { study, thermal, dt })
}

/// What `solveTetBuckling` returns.
pub struct TetBuckling {
    pub summary: TetSummary,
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
    pub pre_max_vm: crate::tet_fea::TetMax,
    pub pre_max_disp: crate::tet_fea::TetMax,
    pub reaction: [f64; 3],
    pub pre_iterations: usize,
    pub thermal: Option<TempInfo>,
    /// the error estimate when the job asks for refinement (`job.adaptive`)
    pub estimates: Option<Combined>,
}
/// `solveTetBuckling(job, onProgress, cancelled, given)`: linear buckling on tets: pre-stress, Kσ from the T10 Gauss-point stresses,
/// buckling.js `bucklingEigen`. `given`: a mesh made already (`solveTetBucklingOnMesh`), else it is made here.
pub fn solve_tet_buckling(job: &Value, mut on_progress: Progress, cancelled: Cancel, given: Option<&TetMeshes>) -> FR<TetBuckling> {
    let job = apply_env(job)?;
    let own;
    let meshes = match given {
        Some(g) => g,
        None => {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.0, "Meshing");
            }
            own = mesh_job(&job, reb(&mut on_progress))?;
            &own
        }
    };
    let model = &meshes.model;
    let mut s = setup_tet(&job, meshes, reb(&mut on_progress), cancelled)?;
    if let Some(p) = on_progress.as_deref_mut() {
        p(0.45, "Pre-stress");
    }
    let sol = tet_pcg(model, &mut s.sys, &s.bc.f, &PcgOpts { tol: 1e-10, ..Default::default() }, None, cancelled)?;
    if !sol.converged {
        return Err(t(
            "study.buckling.prestress_no_converge",
            &[("res", F::S(to_exponential1(sol.residual))), ("n", F::N(sol.iterations as f64))],
        ));
    }
    let thin = s.thermal.as_ref().map(|tl| (tl.alpha, tl.dt.as_slice()));
    let sig = stress_at_points(&s.mesh, &sol.u, s.mat.e, s.mat.nu, thin, None)?;
    let mut gv = vec![0.0; model.node_adj.len()];
    let mut x = [0.0; 30];
    let mut ge = [0.0; 100];
    for e in 0..s.mesh.ne {
        s.mesh.elem_x(e, &mut x);
        Tet10.geometric_stiffness(&x, &sig[e * 24..e * 24 + 24], &mut ge);
        for a in 0..10 {
            for b in 0..10 {
                let (na, nb) = (model.tets10[10 * e + a], model.tets10[10 * e + b]);
                if nb <= na {
                    gv[node_entry(model, na, nb)?] -= ge[a * 10 + b];
                }
            }
        }
    }
    let modes = jv::as_num(job.get("modes")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(4.0) as usize;
    let (mut solves, mut worst) = (0usize, 0.0);
    let eig = {
        let sys = std::cell::RefCell::new(&mut s.sys);
        let mut solve = |b: &[f64], x0: Option<&[f64]>| -> FR<Vec<f64>> {
            let r = tet_pcg(model, &mut sys.borrow_mut(), b, &PcgOpts { x0, tol: 1e-8, ..Default::default() }, None, cancelled)?;
            solves += 1;
            if !r.converged {
                worst = js::max(worst, r.residual);
            }
            Ok(r.u)
        };
        let mut apply_k = |xv: &[f64], y: &mut [f64]| {
            let sy = sys.borrow();
            sy.apply(model, xv, y);
            sy.pj.proj(y);
        };
        let mut apply_g = |xv: &[f64], y: &mut [f64]| {
            mass_mul(model, &gv, xv, y);
            sys.borrow().pj.proj(y);
        };
        let mut cb = |f: f64, w: &str| {
            if let Some(p) = on_progress.as_deref_mut() {
                p(0.5 + 0.5 * f, w);
            }
        };
        buckling_eigen(model.nn, &mut solve, &mut apply_k, &mut apply_g, modes, 80, 1e-6, Some(&mut cb), cancelled)?
    };
    if eig.factors.is_empty() {
        return Err(match eig.negative {
            Some(f) => t("study.buckling.none_reversed", &[("f", F::S(js::to_precision(f, 4)))]),
            None => t("study.buckling.none", &[]),
        });
    }
    let thm = s.thermal.as_ref().map(|tl| PostThermal { alpha: tl.alpha, dt: &tl.dt });
    let pre = tet_postprocess(
        model,
        &s.asm.k,
        &sol.u,
        &s.bc.f,
        &s.bc.cons,
        &PostOpts { e: s.mat.e, nu: s.mat.nu, yield_stress: s.mat.yield_, groups: None, thermal: thm },
    );
    let estimates = if jv::truthy(job.get("adaptive")) {
        let sh = shape_errors(model, &s.asm.k, &s.bc.cons, &s.mat, &eig.shapes);
        // combineEstimates([pre, shapeErrors(...)]): the second part is a combined estimate; the JS reads its err / energy fields
        Some(combine_pre_and_shapes(&pre, &sh))
    } else {
        None
    };
    let thermal = temp_info(&s);
    Ok(TetBuckling {
        summary: s.summary,
        material: s.mat,
        factors: eig.factors,
        shapes: eig.shapes,
        converged: eig.converged,
        eig_iterations: eig.iterations,
        solves,
        solve_residual: worst,
        negative: eig.negative,
        load_total: s.bc.load_total,
        load_magnitude: js::hypot(&s.bc.load_total),
        pre_max_vm: pre.max_vm,
        pre_max_disp: pre.max_disp,
        reaction: pre.reaction,
        pre_iterations: sol.iterations,
        thermal,
        estimates,
    })
}
/// `combineEstimates([pre, shapeErrors(...)])`: the two parts as the JS reads them (`err`, `errSq`, `energy`, `errorPct`).
fn combine_pre_and_shapes(pre: &crate::tet_fea::TetPost, sh: &Combined) -> Combined {
    let m = pre.err.len();
    let mut err = vec![0.0; m];
    let mut err_sq = 0.0;
    let mut pct = Vec::new();
    let u0 = js::max(pre.energy, 1e-300);
    for e in 0..m {
        err[e] += f64::from(pre.err[e]) * f64::from(pre.err[e]) / u0;
    }
    err_sq += pre.err_sq / u0;
    pct.push(pre.error_pct);
    let u1 = js::max(sh.energy, 1e-300);
    for e in 0..m {
        err[e] += sh.err[e] * sh.err[e] / u1;
    }
    err_sq += sh.err_sq / u1;
    pct.push(sh.error_pct);
    for e in err.iter_mut() {
        *e = e.sqrt();
    }
    let energy = 2.0;
    Combined { err, err_sq, energy, error_pct: 100.0 * (err_sq / (energy + err_sq)).sqrt(), error_parts: pct }
}
/// `solveTetBucklingOnMesh(job, mesh, onProgress, cancelled)`: the buckling study on a mesh made already.
pub fn solve_tet_buckling_on_mesh(job: &Value, meshes: &TetMeshes, on_progress: Progress, cancelled: Cancel) -> FR<TetBuckling> {
    solve_tet_buckling(job, on_progress, cancelled, Some(meshes))
}
