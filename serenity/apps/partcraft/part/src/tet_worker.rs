//! tet-worker.js (0.17.0): what the tetrahedral compute-worker op builds from a solve: the plot mesh (the boundary of the T10 mesh, each
//! T6 face split into 4 triangles through its midside nodes so curved faces stay curved, plus the element-edge lines), nodal values
//! picked onto its vertices without resampling (`at`), the normalised mode shapes (`shapeAt`) and the rule that says which jobs
//! are refined adaptively. NOT ported: `adaptive` / the adaptive branches of `tetSolve` and `tetCases` (they call `adaptiveTet` of
//! tetadapt.js, which is not in this tree: `refineTets` needs `bisectRefine` with per-tet tags, `projectToFaces` and `toT10` on
//! refined meshes), `send` / `progress` (worker transfer lists and a 150 ms throttle: no Rust counterpart) and the JSON packaging of
//! the op result (the result structs of tet_fea.rs / tet_elements.rs carry the same fields).

use crate::tet_fea::TetModel;
use crate::{js, jv};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub type FR<T> = Result<T, String>;

/// The plot mesh of a T10 model.
#[derive(Clone, Debug, Default)]
pub struct TetPlot {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    pub tri_face: Vec<i32>,
    /// index pairs along the element edges (the mesh overlay)
    pub lines: Vec<u32>,
    /// model node of each plot vertex
    pub node: Vec<usize>,
}

/// `tetPlotMesh(model)`.
pub fn tet_plot_mesh(model: &TetModel) -> FR<TetPlot> {
    let Some(btri6) = model.btri6.as_ref() else { return Err("the model has no boundary triangles".to_string()) };
    let mut map: HashMap<usize, u32> = HashMap::new();
    let mut node: Vec<usize> = Vec::new();
    let mut vid = |n: usize| -> u32 {
        *map.entry(n).or_insert_with(|| {
            node.push(n);
            (node.len() - 1) as u32
        })
    };
    let nb = btri6.len() / 6;
    let mut idx: Vec<u32> = Vec::with_capacity(nb * 12);
    let mut tf: Vec<i32> = Vec::with_capacity(nb * 4);
    let mut seen: HashSet<u64> = HashSet::new();
    let mut lines: Vec<u32> = Vec::new();
    for t in 0..nb {
        let v: Vec<u32> = (0..6).map(|k| vid(btri6[6 * t + k])).collect();
        let (c0, c1, c2, m01, m12, m20) = (v[0], v[1], v[2], v[3], v[4], v[5]);
        idx.extend_from_slice(&[c0, m01, m20, m01, c1, m12, m20, m12, c2, m01, m12, m20]);
        let f = model.bface.get(t).copied().unwrap_or(-1);
        tf.extend_from_slice(&[f, f, f, f]);
        for (a, m, b) in [(c0, m01, c1), (c1, m12, c2), (c2, m20, c0)] {
            let k = u64::from(a.min(b)) * 4_294_967_296 + u64::from(a.max(b));
            if !seen.insert(k) {
                continue;
            }
            lines.extend_from_slice(&[a, m, m, b]);
        }
    }
    let mut positions = vec![0.0_f32; 3 * node.len()];
    for (v, &n) in node.iter().enumerate() {
        for c in 0..3 {
            positions[3 * v + c] = model.x[3 * n + c] as f32;
        }
    }
    Ok(TetPlot { positions, indices: idx, tri_face: tf, lines, node })
}

/// `at(pm, values, comps)`: the values of the model nodes on the plot vertices (Float32).
pub fn at<T: Copy + Into<f64>>(pm: &TetPlot, values: &[T], comps: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; pm.node.len() * comps];
    for (v, &n) in pm.node.iter().enumerate() {
        for c in 0..comps {
            out[comps * v + c] = values.get(comps * n + c).map_or(f32::NAN, |&x| x.into() as f32);
        }
    }
    out
}

/// `shapeAt(pm, u)`: a displacement shape on the plot vertices, divided by its largest vector length (1 if that is 0).
pub fn shape_at(pm: &TetPlot, u: &[f64]) -> Vec<f32> {
    let mut out = at(pm, u, 3);
    let mut mx = 0.0_f64;
    for v in (0..out.len()).step_by(3) {
        mx = js::max(mx, js::hypot3(f64::from(out[v]), f64::from(out[v + 1]), f64::from(out[v + 2])));
    }
    let d = if mx != 0.0 && !mx.is_nan() { mx } else { 1.0 };
    for x in out.iter_mut() {
        *x = (f64::from(*x) / d) as f32;
    }
    out
}

/// The `vertex` of a static result (`staticResult`).
#[derive(Clone, Debug, Default)]
pub struct StaticVertex {
    pub vm: Vec<f32>,
    pub disp: Vec<f32>,
    pub u: Vec<f32>,
    pub s1: Vec<f32>,
    pub s3: Vec<f32>,
    pub strain: Vec<f32>,
    pub dt: Option<Vec<f32>>,
}
/// `staticResult`'s vertex arrays from the post-processed fields.
pub fn static_vertex(pm: &TetPlot, post: &crate::tet_fea::TetPost, u: &[f64], dt: Option<&[f64]>) -> StaticVertex {
    StaticVertex {
        vm: at(pm, &post.vm, 1),
        disp: at(pm, &post.disp, 1),
        u: at(pm, u, 3),
        s1: at(pm, &post.s1, 1),
        s3: at(pm, &post.s3, 1),
        strain: at(pm, &post.strain, 1),
        dt: dt.map(|d| at(pm, d, 1)),
    }
}

/// The `vertex` of a thermal result: T, the flux magnitude q (W/m², from the nodal flux × 1e6, 0 where not finite) and the flux vectors.
pub struct ThermalVertex {
    pub t: Vec<f32>,
    pub q: Vec<f32>,
    pub qv: Vec<f32>,
}
pub fn thermal_vertex(pm: &TetPlot, t: &[f64], flux_node: &[f64]) -> ThermalVertex {
    let tt = at(pm, t, 1);
    let qn: Vec<f64> = flux_node.iter().map(|&v| if v.is_finite() { v * 1e6 } else { 0.0 }).collect();
    let qv = at(pm, &qn, 3);
    let mut q = vec![0.0_f32; tt.len()];
    for v in 0..q.len() {
        q[v] = js::hypot3(f64::from(qv[3 * v]), f64::from(qv[3 * v + 1]), f64::from(qv[3 * v + 2])) as f32;
    }
    ThermalVertex { t: tt, q, qv }
}

/// `noThermalLoad(job)`.
pub fn no_thermal_load(job: &Value) -> bool {
    let m = job.get("thermalLoad").filter(|x| jv::truthy(Some(x))).and_then(|tl| tl.get("mode")).filter(|x| jv::truthy(Some(x)));
    match m {
        None => true,
        Some(m) => m.as_str() == Some("none"),
    }
}
/// `adaptiveApplies(job)`: automatic refinement applies to a static or buckling study without a thermal load, a modal study and a steady
/// thermal study.
pub fn adaptive_applies(job: &Value) -> bool {
    if !job.get("adaptive").is_some_and(|x| jv::truthy(Some(x))) {
        return false;
    }
    let kind = job.get("kind").and_then(Value::as_str);
    ((kind == Some("static") || kind == Some("buckling")) && no_thermal_load(job))
        || kind == Some("modal")
        || (kind == Some("thermal") && !job.get("transient").is_some_and(|x| jv::truthy(Some(x))))
}

/// `tetCases`' `caseJob(s)`: the job of one load case (`{ ...one, bcs: { ...one.bcs, loads: s.loads } }`, `loadSets` dropped).
pub fn case_job(job: &Value, set: &Value) -> Value {
    let mut one: Map<String, Value> = job.as_object().cloned().unwrap_or_default();
    one.remove("loadSets");
    let mut bcs: Map<String, Value> = one.get("bcs").and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(l) = set.get("loads") {
        bcs.insert("loads".to_string(), l.clone());
    } else {
        bcs.remove("loads");
    }
    one.insert("bcs".to_string(), Value::Object(bcs));
    Value::Object(one)
}

/// inside-elements.js `meshElements(X, conn, nodes, corners, vmElem)`: the centre, size (largest corner-box extent) and von Mises of each element
/// (the `elements` of a static tet result when the job asks for them).
pub struct MeshElements {
    pub centre: Vec<f32>,
    pub size: Vec<f32>,
    pub vm: Vec<f32>,
}
pub fn mesh_elements(x: &[f64], conn: &[usize], nodes: usize, corners: usize, vm_elem: &[f32]) -> MeshElements {
    let n = conn.len().checked_div(nodes).unwrap_or(0);
    let mut centre = vec![0.0_f32; 3 * n];
    let mut size = vec![0.0_f32; n];
    for e in 0..n {
        let mut s = 0.0_f64;
        for a in 0..3 {
            let (mut sum, mut lo, mut hi) = (0.0_f64, f64::INFINITY, f64::NEG_INFINITY);
            for k in 0..corners {
                let v = x[3 * conn[nodes * e + k] + a];
                sum += v;
                if v < lo {
                    lo = v;
                }
                if v > hi {
                    hi = v;
                }
            }
            centre[3 * e + a] = (sum / corners as f64) as f32;
            if hi - lo > s {
                s = hi - lo;
            }
        }
        size[e] = s as f32;
    }
    MeshElements { centre, size, vm: vm_elem.to_vec() }
}
