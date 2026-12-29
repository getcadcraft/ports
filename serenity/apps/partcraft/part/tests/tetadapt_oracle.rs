//! tetadapt.js (0.17.0) against the JS: `node tests/tetadapt_oracle.mjs <partcraft-0.17.0>/app > tests/data/tetadapt_oracle.json`
//! ran markForRefinement, refineTets (box, slab, cylinder) and the adaptive loop (with a stand-in solve whose error is a fixed function
//! of the element's place) under node. Messages come back as catalog keys where the Rust catalogs lack the 0.17 text.

mod common;

use cc_part::tet_fea::{TetMeshes, mesh_job, mesh_of_job};
use cc_part::tetadapt as ta;
use cc_part::tetmesh::TetMesh;
use cc_part::tetmesh_bvh::Bvh;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tetadapt_oracle.json");

fn centroids(tm: &TetMesh) -> Vec<[f64; 3]> {
    (0..tm.tets.len() / 4)
        .map(|e| {
            let mut s = [0.0; 3];
            for k in 0..4 {
                for (a, sa) in s.iter_mut().enumerate() {
                    *sa += tm.nodes[3 * tm.tets[4 * e + k] + a] / 4.0;
                }
            }
            s
        })
        .collect()
}
fn err_of(tm: &TetMesh) -> Vec<f64> {
    centroids(tm).iter().map(|c| 0.2 * (1.0 + c[0] / 10.0 + 0.5 * c[2] / 4.0)).collect()
}
fn longest(tm: &TetMesh, e: usize) -> f64 {
    let mut l = 0.0f64;
    for (i, j) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
        let (a, b) = (3 * tm.tets[4 * e + i], 3 * tm.tets[4 * e + j]);
        l = l.max(
            (tm.nodes[a] - tm.nodes[b]).powi(2) + (tm.nodes[a + 1] - tm.nodes[b + 1]).powi(2) + (tm.nodes[a + 2] - tm.nodes[b + 2]).powi(2),
        );
    }
    l.sqrt()
}
fn s(a: &[f64]) -> Value {
    let (mut sum, mut w) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        sum += x;
        w += x * ((i % 7) + 1) as f64;
    }
    let first: Vec<f64> = a.iter().take(6).copied().collect();
    let last: Vec<f64> = a[a.len().saturating_sub(6)..].to_vec();
    json!({"n": a.len(), "sum": sum, "wsum": w, "first": first, "last": last})
}
fn us(a: &[usize]) -> Value {
    s(&a.iter().map(|&x| x as f64).collect::<Vec<_>>())
}
fn is(a: &[i32]) -> Value {
    s(&a.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn quality(q: &cc_part::tetmesh_bvh::MeshQuality) -> Value {
    json!({"minDihedral": q.min_dihedral, "maxDihedral": q.max_dihedral, "maxAspect": q.max_aspect, "meanAspect": q.mean_aspect, "under5": q.under5, "hist": q.hist})
}
fn mesh_out(m: &ta::Refined) -> Value {
    let st = &m.stats;
    json!({"nodes": s(&m.nodes), "tets": us(&m.tets), "btri": us(&m.btri), "bface": is(&m.bface), "parent": us(&m.parent), "nTets": m.tets.len() / 4, "nNodes": m.nodes.len() / 3,
        "quality": quality(&m.quality), "vol": st.volume,
        "stats": {"nodes": st.nodes, "tets": st.tets, "boundaryTris": st.boundary_tris, "steiner": st.steiner, "background": st.background, "snapped": st.snapped, "projected": st.projected,
            "smoothed": st.smoothed, "volume": st.volume, "h": st.h, "exactFaces": st.exact_faces, "tessFaces": st.tess_faces, "tessTypes": st.tess_types,
            "flatDropped": st.flat_dropped, "chamfers": st.chamfers, "featurePasses": st.feature_passes, "refineRounds": st.refine_rounds, "refinedNew": st.refined_new,
            "projectedNew": st.projected_new, "keptOnChord": st.kept_on_chord}})
}
fn finite_or(x: f64, d: f64) -> f64 {
    if x.is_finite() { x } else { d }
}

fn run(c: &Value) -> Value {
    let job = &c["input"]["job"];
    match c["op"].as_str().unwrap_or("") {
        "mark" => {
            let m = mesh_job(job, None).expect("mesh");
            let err = err_of(&m.tm);
            let sq: f64 = err.iter().map(|e| e * e).sum();
            let mut out = Vec::new();
            for (t, th, mf, p) in [
                (5.0, 0.5, 0.3, 2.0),
                (1.0, 0.5, 0.3, 2.0),
                (20.0, 0.5, 0.3, 2.0),
                (5.0, 0.9, 0.3, 2.0),
                (5.0, 0.5, 0.05, 2.0),
                (5.0, 0.5, 0.3, 1.0),
                (5.0, 0.0, 0.3, 2.0),
            ] {
                let r = ta::mark_for_refinement(&m.tm.nodes, &m.tm.tets, &err, 123.5, sq, t, th, mf, p);
                let tg: Vec<f64> = r.target.iter().map(|x| finite_or(*x, -1.0)).collect();
                out.push(json!({"target": s(&tg), "marked": r.marked, "share": r.share, "n": r.target.len()}));
            }
            out.push(json!(ta::mark_for_refinement(&m.tm.nodes, &m.tm.tets, &vec![0.0; err.len()], 1.0, 0.0, 5.0, 0.5, 0.3, 2.0).marked));
            Value::Array(out)
        }
        "refine" => {
            let m = mesh_job(job, None).expect("mesh");
            let mesh = mesh_of_job(job);
            let bvh = Bvh::new(&mesh);
            let name = c["name"].as_str().unwrap_or("");
            let cs = centroids(&m.tm);
            let pick = |c: &[f64; 3]| {
                if name.ends_with("left half") {
                    c[0] < 5.0
                } else if name.ends_with("one corner") {
                    c[0] < 2.0 && c[1] < 2.0
                } else if name.ends_with("limit rounds") {
                    c[2] > 1.0
                } else if name.ends_with("nothing to do") {
                    false
                } else {
                    true
                }
            };
            let target: Vec<f64> =
                cs.iter().enumerate().map(|(e, c)| if pick(c) { 0.5 * longest(&m.tm, e) } else { f64::INFINITY }).collect();
            let (max_tets, rounds) = if name.ends_with("max tets") {
                (40, 9)
            } else if name.ends_with("limit rounds") {
                (400000, 2)
            } else {
                (400000, 9)
            };
            match ta::refine_tets(&m.tm, &mesh, &m.faces, &bvh, &target, max_tets, rounds) {
                Ok(r) => mesh_out(&r),
                Err(e) => json!({"__err": e}),
            }
        }
        "adaptive" => {
            let name = c["name"].as_str().unwrap_or("");
            let opts = &c["input"]["opts"];
            let mut pass = 0usize;
            let fail_at = opts.get("failAt").and_then(Value::as_u64).map(|x| x as usize);
            let pct = opts.get("pct").and_then(Value::as_f64).unwrap_or(30.0);
            let heat = opts.get("heat") == Some(&Value::Bool(true));
            let freqs = opts.get("freqs") == Some(&Value::Bool(true));
            let cancel_at = opts.get("cancelAt").and_then(Value::as_u64).map(|x| x as usize);
            let counter = std::cell::Cell::new(0usize);
            let mut solve = |cur: &TetMeshes| -> Result<ta::PassResult, String> {
                let i = pass;
                pass += 1;
                counter.set(pass);
                if fail_at == Some(i) {
                    return Err("boom".to_string());
                }
                let err = err_of(&cur.tm);
                let sq: f64 = err.iter().map(|e| e * e).sum();
                Ok(ta::PassResult {
                    summary: ta::PassSummary {
                        elements: cur.model.tets10.len() / 10,
                        nodes: cur.model.n,
                        dofs: cur.model.nn,
                        min_dihedral: Some(cur.tm.quality.min_dihedral),
                    },
                    error_pct: pct / ((i + 1) as f64).powf(1.2),
                    err,
                    energy: 500.0,
                    err_sq: sq,
                    max_vm: Some(10.0 + i as f64),
                    max_disp: Some(0.1 * (i + 1) as f64),
                    max_t: if heat { Some(20.0 + i as f64) } else { None },
                    freqs: if freqs { Some(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]) } else { None },
                    ..Default::default()
                })
            };
            let cancelled = || cancel_at.is_some_and(|c| counter.get() > c);
            let r = match ta::adaptive_tet(job, &mut solve, if cancel_at.is_some() { Some(&cancelled) } else { None }) {
                Ok(r) => r,
                Err(e) => return json!({"__err": e}),
            };
            let _ = name;
            let res = r.result.as_ref();
            json!({"result": {"errorPct": res.map(|x| x.error_pct), "summary": res.map(|x| json!({"elements": x.summary.elements, "nodes": x.summary.nodes, "dofs": x.summary.dofs, "quality": {"minDihedral": x.summary.min_dihedral}})), "n": res.map(|x| x.err.len())},
                "passes": r.passes, "stop": r.stop, "converged": r.converged, "message": r.message, "target": r.target, "calls": counter.get()})
        }
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn tetadapt_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        let got = run(c);
        match c["out"].get("ok") {
            Some(want) => close(want, &got, &name, &mut bad),
            None => {
                let want = c["out"]["err"].as_str().unwrap_or("");
                if got.get("__err").and_then(Value::as_str) != Some(want) {
                    bad.push(format!("{name}: JS threw {want:?}, Rust answered {got}"));
                }
            }
        }
    }
    assert!(cases.len() > 35, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
