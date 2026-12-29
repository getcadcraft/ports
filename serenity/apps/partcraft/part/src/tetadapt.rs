//! tetadapt.js (0.17.0) — automatic mesh refinement (h-adaptive re-solve) for the tetrahedral studies.
//!
//! Loop (`adaptive_tet`): mesh → solve → estimate → stop if the estimated error ≤ the target %, or the passes or the element limit
//! are used up → mark → refine → solve again. Marking is Dörfler's bulk criterion (the fewest elements whose e² add up to θ = 0.5 of
//! the total, never more than 30 % of the elements); a marked element's new size follows Zienkiewicz–Zhu (h × (ē / e)^(1/p), p = 2,
//! clamped to ½…0.7 of h per pass); refinement is conforming longest-edge bisection with the new boundary vertices projected onto
//! the exact faces when no tet around them inverts or drops below the worse of 10° and its angle before.
//!
//! The solve of one pass is the caller's (`solve_pass`, as in the JS): it returns a [`PassResult`]. The progress callback of the JS
//! (a label nobody sees) is not carried.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::tet_fea::{TetMeshes, make_tet_model, mesh_job};
use crate::tetmesh::{Pts, Stats, TetMesh, bisect_refine_tagged, face_counts, to_t10};
use crate::tetmesh_bvh::{Bvh, Face, Mesh, MeshQuality, Projectors, mesh_quality, project_to_faces, tet_quality, tet_volume};
use serde_json::{Value, json};
use std::collections::HashMap;

const PAIRS: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];
/// Outward faces of a positive tet (as tetmesh finishMesh).
const FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];

fn pv(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}

/// Longest edge of tet `e` of `t` (flat 4s) over coordinates `a`.
fn longest_edge(a: &[f64], t: &[usize], e: usize) -> f64 {
    let mut l = 0.0;
    for [i, j] in PAIRS {
        let (p, q) = (3 * t.get(4 * e + i).copied().unwrap_or(0), 3 * t.get(4 * e + j).copied().unwrap_or(0));
        let d = (pv(a, p) - pv(a, q)).powi(2) + (pv(a, p + 1) - pv(a, q + 1)).powi(2) + (pv(a, p + 2) - pv(a, q + 2)).powi(2);
        l = js::max(l, d);
    }
    js::sqrt(l)
}

/// Boundary faces (used once) of tets `t` → flat triangles, outward, in the order the JS's `Map` keeps them.
fn boundary_of(t: &[usize]) -> Vec<usize> {
    let mut slot: HashMap<(usize, usize, usize), usize> = HashMap::new();
    let mut list: Vec<Option<[usize; 3]>> = Vec::new();
    for e in 0..t.len() / 4 {
        for fk in FACES {
            let f = [t[4 * e + fk[0]], t[4 * e + fk[1]], t[4 * e + fk[2]]];
            let mut s = f;
            s.sort_unstable();
            let key = (s[0], s[1], s[2]);
            match slot.remove(&key) {
                Some(i) => list[i] = None,
                None => {
                    slot.insert(key, list.len());
                    list.push(Some(f));
                }
            }
        }
    }
    list.into_iter().flatten().flatten().collect()
}

/// A linear tet mesh made by [`refine_tets`].
#[derive(Clone, Debug)]
pub struct Refined {
    pub nodes: Vec<f64>,
    pub tets: Vec<usize>,
    pub btri: Vec<usize>,
    pub bface: Vec<i32>,
    pub quality: MeshQuality,
    /// The old tet of each new one.
    pub parent: Vec<usize>,
    pub stats: Stats,
}
impl Refined {
    /// As a [`TetMesh`] (the size field of the first mesh is carried; nothing after the refinement reads it).
    pub fn as_tet_mesh(&self, field: &crate::tetmesh::SizeField) -> TetMesh {
        TetMesh {
            nodes: self.nodes.clone(),
            tets: self.tets.clone(),
            btri: self.btri.clone(),
            bface: self.bface.clone(),
            quality: self.quality.clone(),
            stats: self.stats.clone(),
            field: field.clone(),
        }
    }
}

/// `refineTets(tm, mesh, faces, bvh, target, { maxTets, rounds })`: refine the linear tet mesh where `target[e]` (the wanted longest
/// edge of tet e) is shorter than its longest edge.
pub fn refine_tets(
    tm: &TetMesh,
    mesh: &Mesh,
    faces: &[Face],
    bvh: &Bvh,
    target: &[f64],
    max_tets: usize,
    rounds: usize,
) -> Result<Refined, String> {
    let nn0 = tm.nodes.len() / 3;
    let mut pts = Pts::new();
    for i in 0..nn0 {
        pts.push(pv(&tm.nodes, 3 * i), pv(&tm.nodes, 3 * i + 1), pv(&tm.nodes, 3 * i + 2));
    }
    let mut tt: Vec<usize> = tm.tets.clone();
    let mut btri = tm.btri.clone();
    let mut bface = tm.bface.clone();
    let (mut projected, mut kept, mut done) = (0usize, 0usize, 0usize);
    let mut tags: Vec<usize> = (0..tt.len() / 4).collect();
    let mut projs = Projectors::new(faces.len());
    for _round in 0..rounds {
        let n0 = pts.n;
        tt = bisect_refine_tagged(
            &mut pts,
            tt,
            &mut |e, tets, p, g| {
                let owner = g.and_then(|g| g.get(e)).copied().unwrap_or(0);
                longest_edge(&p.a, tets, e) > 1.0001 * target.get(owner).copied().unwrap_or(f64::NAN)
            },
            1,
            max_tets,
            Some(&mut tags),
        )?;
        if pts.n == n0 {
            break;
        }
        done += 1;
        // the new boundary: each triangle lies in an old boundary triangle (nothing has moved yet): it takes that one's face
        let nb = boundary_of(&tt);
        let old = Bvh::new(&Mesh { positions: pts.a.clone(), indices: btri.clone(), tri_face: None, edge_segs: None });
        let mut nbf: Vec<i32> = vec![-1; nb.len() / 3];
        for (ti, slot) in nbf.iter_mut().enumerate() {
            let mut c = [0.0; 3];
            for (a, ca) in c.iter_mut().enumerate() {
                *ca = (pv(&pts.a, 3 * nb[3 * ti] + a) + pv(&pts.a, 3 * nb[3 * ti + 1] + a) + pv(&pts.a, 3 * nb[3 * ti + 2] + a)) / 3.0;
            }
            let h = old.closest(c, None, f64::INFINITY);
            *slot = if h.tri >= 0 { bface.get(h.tri as usize).copied().unwrap_or(-1) } else { -1 };
        }
        // new boundary vertices onto the exact faces of their triangles, guarded by the angles of the tets around them
        let mut order: Vec<usize> = Vec::new();
        let mut vf: HashMap<usize, Vec<i32>> = HashMap::new();
        for ti in 0..nb.len() / 3 {
            for k in 0..3 {
                let v = nb[3 * ti + k];
                if v < n0 {
                    continue;
                }
                let s = vf.entry(v).or_insert_with(|| {
                    order.push(v);
                    Vec::new()
                });
                if nbf[ti] >= 0 && !s.contains(&nbf[ti]) {
                    s.push(nbf[ti]);
                }
            }
        }
        if !vf.is_empty() {
            let mut around: HashMap<usize, Vec<usize>> = HashMap::new();
            for e in 0..tt.len() / 4 {
                for k in 0..4 {
                    let v = tt[4 * e + k];
                    if vf.contains_key(&v) {
                        around.entry(v).or_default().push(e);
                    }
                }
            }
            let quad = |tt: &[usize], e: usize| [tt[4 * e], tt[4 * e + 1], tt[4 * e + 2], tt[4 * e + 3]];
            for v in order {
                let fs = &vf[&v];
                if fs.is_empty() || fs.len() > 3 {
                    continue;
                }
                let p = pts.get(v);
                let list: Vec<usize> = fs.iter().map(|&f| f as usize).collect();
                let q = project_to_faces(p, &list, faces, bvh, mesh.tri_face.as_deref(), &mut projs, 12);
                let els = around.get(&v).cloned().unwrap_or_default();
                if js::hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]) < 1e-14 * bvh.diag {
                    continue;
                }
                let before = els.iter().fold(f64::INFINITY, |m, &e| js::min(m, tet_quality(&pts.a, quad(&tt, e)).min_dih));
                pts.a[3 * v] = q[0];
                pts.a[3 * v + 1] = q[1];
                pts.a[3 * v + 2] = q[2];
                let ok = els.iter().all(|&e| {
                    let u = quad(&tt, e);
                    tet_volume(&pts.a, u[0], u[1], u[2], u[3]) > 0.0 && tet_quality(&pts.a, u).min_dih >= js::min(10.0, before)
                });
                if ok {
                    projected += 1;
                } else {
                    pts.a[3 * v] = p[0];
                    pts.a[3 * v + 1] = p[1];
                    pts.a[3 * v + 2] = p[2];
                    kept += 1;
                }
            }
        }
        btri = nb;
        bface = nbf;
    }
    let nodes: Vec<f64> = pts.a[..3 * pts.n].to_vec();
    let m = tt.len() / 4;
    let mut vol = 0.0;
    for e in 0..m {
        vol += tet_volume(&nodes, tt[4 * e], tt[4 * e + 1], tt[4 * e + 2], tt[4 * e + 3]);
    }
    let (exact, tess, types) = face_counts(&bface, faces);
    let mut stats = tm.stats.clone();
    stats.nodes = pts.n;
    stats.tets = m;
    stats.boundary_tris = btri.len() / 3;
    stats.volume = vol;
    stats.exact_faces = exact;
    stats.tess_faces = tess;
    stats.tess_types = types;
    stats.refine_rounds = Some(done);
    stats.refined_new = Some(pts.n - nn0);
    stats.projected_new = Some(projected);
    stats.kept_on_chord = Some(kept);
    Ok(Refined { quality: mesh_quality(&nodes, &tt), nodes, tets: tt, btri, bface, parent: tags, stats })
}

/// What `markForRefinement` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    /// The wanted longest edge per tet (infinity = leave).
    pub target: Vec<f64>,
    pub marked: usize,
    /// The share of Σe² marked.
    pub share: f64,
}

/// `markForRefinement(tm, err, energy, errSq, { target, theta, maxFraction, p })` with the JS defaults 5, 0.5, 0.3, 2.
pub fn mark_for_refinement(
    nodes: &[f64],
    tets: &[usize],
    err: &[f64],
    energy: f64,
    err_sq: f64,
    target: f64,
    theta: f64,
    max_fraction: f64,
    p: f64,
) -> Marked {
    let m = err.len();
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&a, &b| (err[b] - err[a]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let goal = theta * err_sq;
    let cap = js::max(1.0, (max_fraction * m as f64).floor()) as usize;
    let mut out = vec![f64::INFINITY; m];
    let ebar = target / 100.0 * js::sqrt((energy + err_sq) / m as f64);
    let (mut sum, mut marked) = (0.0, 0usize);
    for e in order {
        if sum >= goal || marked >= cap {
            break;
        }
        sum += err[e] * err[e];
        marked += 1;
        let xi = err[e] / js::max(ebar, 1e-300);
        let f = js::max(0.5, js::min(0.7, xi.powf(-1.0 / p)));
        out[e] = f * longest_edge(nodes, tets, e);
    }
    Marked { target: out, marked, share: if err_sq > 0.0 { sum / err_sq } else { 0.0 } }
}

/// The summary of one solved pass.
#[derive(Clone, Debug, Default)]
pub struct PassSummary {
    pub elements: usize,
    pub nodes: usize,
    pub dofs: usize,
    pub min_dihedral: Option<f64>,
}
/// What a pass's solve gives back (the fields of the JS result `adaptiveTet` reads).
#[derive(Clone, Debug, Default)]
pub struct PassResult {
    pub summary: PassSummary,
    pub error_pct: f64,
    /// e_K per element.
    pub err: Vec<f64>,
    pub energy: f64,
    pub err_sq: f64,
    pub max_vm: Option<f64>,
    pub max_disp: Option<f64>,
    pub max_t: Option<f64>,
    pub max_flux: Option<f64>,
    pub freqs: Option<Vec<f64>>,
    pub factors: Option<Vec<f64>>,
    pub error_parts: Option<Value>,
}

/// What `adaptiveTet` returns: the last good pass and the report of the loop.
#[derive(Clone, Debug)]
pub struct AdaptiveOut {
    pub result: Option<PassResult>,
    /// One row per pass (`{ pass, elements, nodes, dofs, errorPct, maxVm, maxDisp, maxT, maxFlux, freqs, factors, errorParts, quality, ms }`).
    pub passes: Vec<Value>,
    /// 'target' | 'passes' | 'elements' | 'failed'
    pub stop: String,
    pub converged: bool,
    pub message: String,
    pub target: f64,
}

/// `n.toLocaleString('en-US')` for a count.
fn with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn opt_num(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jv::num)
}

/// `adaptiveTet(job, solvePass, { cancelled })`: the adaptive loop. `job.adaptive`: `{ target (%), passes (max solves, 1–10),
/// maxElements }`. `Err`: the JS throws (a failed first pass, a cancel, a mesh that cannot be made).
pub fn adaptive_tet(
    job: &Value,
    solve_pass: &mut dyn FnMut(&TetMeshes) -> Result<PassResult, String>,
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<AdaptiveOut, String> {
    let a = job.get("adaptive").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| json!({}));
    let nn = |k: &str| a.get(k).filter(|v| !v.is_null()).and_then(|v| jv::as_num(Some(v)));
    let target = nn("target").unwrap_or(5.0);
    let passes = js::max(1.0, js::min(10.0, nn("passes").unwrap_or(5.0))) as usize;
    let max_elements = nn("maxElements").filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(150000.0) as usize;
    let mut cur = mesh_job(job, None)?;
    let mut last: Option<PassResult> = None;
    let mut rows: Vec<Value> = Vec::new();
    let (stop, message);
    let mesh = crate::tet_fea::mesh_of_job(job);
    let mut i = 0usize;
    loop {
        let r = match solve_pass(&cur) {
            Ok(r) => r,
            Err(e) => {
                if last.is_none() || e == "Canceled" {
                    return Err(e);
                }
                stop = "failed".to_string();
                message = t("study.adapt.msg.failed", &[("n", F::N((i + 1) as f64)), ("msg", F::S(e)), ("prev", F::N(i as f64))]);
                break;
            }
        };
        rows.push(json!({"pass": i + 1, "elements": r.summary.elements, "nodes": r.summary.nodes, "dofs": r.summary.dofs, "errorPct": jv::num(r.error_pct),
            "maxVm": opt_num(r.max_vm), "maxDisp": opt_num(r.max_disp), "maxT": opt_num(r.max_t), "maxFlux": opt_num(r.max_flux),
            "freqs": r.freqs.as_ref().map_or(Value::Null, |f| jv::nums(&f[..f.len().min(6)])), "factors": r.factors.as_ref().map_or(Value::Null, |f| jv::nums(&f[..f.len().min(6)])),
            "errorParts": r.error_parts.clone().unwrap_or(Value::Null), "quality": opt_num(r.summary.min_dihedral)}));
        let (err_pct, err, energy, err_sq) = (r.error_pct, r.err.clone(), r.energy, r.err_sq);
        last = Some(r);
        let pct = js::to_fixed(err_pct, 2);
        if err_pct <= target {
            stop = "target".to_string();
            message = t("study.adapt.msg.target", &[("err", F::S(pct)), ("target", F::N(target)), ("n", F::N((i + 1) as f64))]);
            break;
        }
        if i + 1 >= passes {
            stop = "passes".to_string();
            message = t("study.adapt.msg.passes", &[("n", F::N(passes as f64)), ("err", F::S(pct)), ("target", F::N(target))]);
            break;
        }
        if cancelled.is_some_and(|c| c()) {
            return Err("Canceled".to_string());
        }
        let mk = mark_for_refinement(&cur.tm.nodes, &cur.tm.tets, &err, energy, err_sq, target, 0.5, 0.3, 2.0);
        let tm2 = match refine_tets(&cur.tm, &mesh, &cur.faces, &Bvh::new(&mesh), &mk.target, 2 * max_elements, 9) {
            Ok(t2) => t2,
            Err(e) => {
                stop = "failed".to_string();
                message = t("study.adapt.msg.refine_failed", &[("n", F::N((i + 1) as f64)), ("msg", F::S(e))]);
                break;
            }
        };
        if tm2.tets.len() / 4 > max_elements {
            stop = "elements".to_string();
            message = t(
                "study.adapt.msg.elements",
                &[
                    ("n", F::N((i + 1) as f64)),
                    ("count", F::S(with_commas(tm2.tets.len() / 4))),
                    ("max", F::S(with_commas(max_elements))),
                    ("err", F::S(pct)),
                    ("target", F::N(target)),
                ],
            );
            break;
        }
        let tm2m = tm2.as_tet_mesh(&cur.tm.field);
        let bvh = Bvh::new(&mesh);
        let t10 = to_t10(&tm2m, &mesh, &cur.faces, &bvh);
        let model = make_tet_model(&t10, None);
        cur = TetMeshes { tm: tm2m, t10, model, faces: cur.faces };
        i += 1;
    }
    let converged = stop == "target";
    Ok(AdaptiveOut { result: last, passes: rows, stop, converged, message, target })
}
