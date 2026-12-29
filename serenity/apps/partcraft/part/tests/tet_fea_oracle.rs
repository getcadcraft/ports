//! tetfea.js (0.17.0) against the JS: `tests/tet_fea_oracle.mjs` ran the T10 element, the numbered model, the assembled K and M,
//! the IC(0) / AMG solvers, boundary conditions, stresses, the error indicator and the modes under node, on a box, a
//! cylinder and a sphere (exact surface), including the refusals:
//! `node tests/tet_fea_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_fea_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::fea::{self, Constraints, bcs_of};
use cc_part::tet_fea as tf;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tet_fea_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| nj(x)).collect())
}
fn summ(v: &[f64]) -> Value {
    let fin: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let (mut sum, mut w) = (0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        if x.is_finite() {
            sum += x;
            w += x * ((i % 7) + 1) as f64;
        }
    }
    let mn = fin.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = fin.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    json!({"n": v.len(), "nan": v.len() - fin.len(), "sum": sum, "wsum": w,
        "min": if fin.is_empty() { Value::Null } else { json!(mn) }, "max": if fin.is_empty() { Value::Null } else { json!(mx) },
        "first": arr(&v[..v.len().min(5)]), "last": arr(&v[v.len().saturating_sub(5)..])})
}
fn s32(v: &[f32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn usz(v: &[usize]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}
fn at(a: Option<[f64; 3]>) -> Value {
    a.map_or(Value::Null, |p| arr(&p))
}
fn maxat(m: &tf::TetMax, with_node: bool, with_vec: bool) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("value".into(), nj(m.value));
    if with_node {
        o.insert("node".into(), json!(m.node));
    }
    o.insert("at".into(), at(m.at));
    if with_vec {
        o.insert("vec".into(), at(m.vec));
    }
    Value::Object(o)
}
fn post(p: &tf::TetPost) -> serde_json::Map<String, Value> {
    let mut o = serde_json::Map::new();
    o.insert("vm".into(), s32(&p.vm));
    o.insert("s1".into(), s32(&p.s1));
    o.insert("s3".into(), s32(&p.s3));
    o.insert("strain".into(), s32(&p.strain));
    o.insert("disp".into(), s32(&p.disp));
    o.insert("vmElem".into(), s32(&p.vm_elem));
    o.insert("err".into(), s32(&p.err));
    o.insert("sigN".into(), summ(&p.sig_n));
    o.insert("epsN".into(), summ(&p.eps_n));
    o.insert("reaction".into(), arr(&p.reaction));
    o.insert("groupReactions".into(), p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())));
    o.insert("compliance".into(), nj(p.compliance));
    o.insert("errorPct".into(), nj(p.error_pct));
    o.insert("errSq".into(), nj(p.err_sq));
    o.insert("energy".into(), nj(p.energy));
    o.insert("maxVm".into(), maxat(&p.max_vm, true, false));
    o.insert("maxVmElem".into(), json!({"value": nj(p.max_vm_elem.0), "at": at(p.max_vm_elem.1)}));
    o.insert("maxDisp".into(), maxat(&p.max_disp, true, true));
    o.insert("maxS1".into(), nj(p.max_s1));
    o.insert("minS3".into(), nj(p.min_s3));
    o.insert("minSafety".into(), nj(p.min_safety));
    o
}
fn quality(q: &cc_part::tetmesh_bvh::MeshQuality) -> Value {
    json!({"minDihedral": nj(q.min_dihedral), "maxDihedral": nj(q.max_dihedral), "maxAspect": nj(q.max_aspect), "meanAspect": nj(q.mean_aspect), "under5": q.under5, "hist": q.hist.to_vec()})
}
fn summary(s: &tf::TetSummary) -> Value {
    json!({"mesher": "tet", "elements": s.elements, "nodes": s.nodes, "dofs": s.dofs, "h": nj(s.h), "volume": nj(s.volume), "mass": nj(s.mass), "quality": quality(&s.quality),
        "background": s.background, "curvedEdges": s.curved_edges, "straightKept": s.straight_kept, "snapped": s.snapped, "steiner": s.steiner,
        "exactFaces": s.exact_faces, "tessFaces": s.tess_faces, "tessTypes": s.tess_types})
}
fn groups(c: &[tf::TetGroup], l: &[tf::TetGroup]) -> Value {
    json!({"constraints": c.iter().map(|x| json!({"type": x.kind, "nodes": summ(&usz(&x.nodes))})).collect::<Vec<_>>(),
        "loads": l.iter().map(|x| json!({"type": x.kind, "nodes": summ(&usz(&x.nodes)), "area": x.area.map_or(Value::Null, nj), "exactArea": x.exact_area.map_or(Value::Null, nj)})).collect::<Vec<_>>()})
}
fn study_out(r: &tf::TetStudy) -> Value {
    if r.kind == "modal" {
        let mut o = serde_json::Map::new();
        o.insert("kind".into(), json!("modal"));
        o.insert("summary".into(), summary(&r.summary));
        o.insert("freqs".into(), arr(&r.freqs));
        o.insert("shape0".into(), summ(&r.shapes[0]));
        o.insert("shapeLast".into(), summ(&r.shapes[r.shapes.len() - 1]));
        o.insert("iterations".into(), json!(r.iterations));
        o.insert("residuals".into(), arr(&r.residuals));
        if let Some(c) = &r.estimates {
            o.insert("errorPct".into(), nj(c.error_pct));
            o.insert("errSq".into(), nj(c.err_sq));
            o.insert("energy".into(), nj(c.energy));
            o.insert("errorParts".into(), arr(&c.error_parts));
            o.insert("err".into(), summ(&c.err));
        }
        return Value::Object(o);
    }
    let mut o = serde_json::Map::new();
    o.insert("kind".into(), json!("static"));
    o.insert("summary".into(), summary(&r.summary));
    o.insert("iterations".into(), json!(r.iterations));
    o.insert("converged".into(), json!(r.residual < 1e-7));
    o.insert("u".into(), summ(&r.u));
    o.insert("loadTotal".into(), arr(&r.load_total));
    o.insert("groups".into(), groups(&r.constraints, &r.loads));
    if let Some(p) = &r.post {
        o.extend(post(p));
    }
    Value::Object(o)
}
fn pairs(v: &[[f64; 4]]) -> Value {
    Value::Array(v.iter().map(|r| arr(r)).collect())
}
fn flat3(v: &[[f64; 3]]) -> Vec<f64> {
    v.iter().flatten().copied().collect()
}
fn tet_el(curve: f64) -> Vec<f64> {
    let c = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 4.0]];
    let ed = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];
    let mut x: Vec<[f64; 3]> = c.to_vec();
    for (k, [i, j]) in ed.iter().enumerate() {
        let mut m = [0, 1, 2].map(|a| (c[*i][a] + c[*j][a]) / 2.0);
        if curve != 0.0 {
            m[k % 3] += curve;
        }
        x.push(m);
    }
    flat3(&x)
}
const EL: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

fn element(curve: f64) -> Result<Value, String> {
    let x = tet_el(curve);
    let d = cc_part::thermal::elastic_d(0.3);
    let mut ke = vec![0.0; 900];
    let mut me = [0.0; 100];
    let mut ni = [0.0; 10];
    let vol = tf::t10_stiffness(&x, &EL, 200000.0, &d, &mut ke)?;
    tf::t10_mass(&x, &EL, 7.85e-9, &mut me, &mut ni);
    let mut g = [0.0; 30];
    let det = tf::jac(&x, &EL, &tf::sh4()[1].dn, &mut g);
    let ue: Vec<f64> = (0..30).map(|i| 1e-3 * (i as f64 * 0.7 + 0.3).sin()).collect();
    let (mut sig, mut eps, mut sig2, mut eps2) = ([0.0; 6], [0.0; 6], [0.0; 6], [0.0; 6]);
    tf::gp_stress(&x, &EL, 2, &ue, 200000.0, &d, &mut sig, &mut eps, &mut g, None);
    let dt: Vec<f64> = (0..10).map(|i| 5.0 + i as f64).collect();
    tf::gp_stress(&x, &EL, 2, &ue, 200000.0, &d, &mut sig2, &mut eps2, &mut g, Some(&tf::ThTerm { alpha: 1.2e-5, dt: &dt }));
    Ok(
        json!({"vol": nj(vol), "Ke": summ(&ke), "Ke00": nj(ke[0]), "Ke31": nj(ke[91]), "Me": summ(&me), "Ni": arr(&ni), "det": nj(det), "g": arr(&g),
        "sig": arr(&sig), "eps": arr(&eps), "sigT": arr(&sig2), "epsT": arr(&eps2)}),
    )
}

fn model_summary(job: &Value) -> Result<Value, String> {
    let mj = tf::mesh_job(job, None)?;
    let m = &mj.model;
    let asm = tf::assemble(m, 200000.0, 0.3, 7.85e-9, true, None)?;
    let x: Vec<f64> = (0..m.nn).map(|i| (i as f64 * 0.37).sin() + 0.1 * (i as f64 * 1.3).cos()).collect();
    let (mut y, mut y2) = (vec![0.0; m.nn], vec![0.0; m.nn]);
    tf::sym_mul(m, &asm.k, &x, &mut y);
    let mv = asm.m.as_ref().ok_or("no mass")?;
    tf::mass_mul(m, mv, &x, &mut y2);
    let last = m.n - 1;
    let ents: Vec<Value> = [(5, 0, 5, 0), (5, 2, 5, 1), (5, 1, m.node_adj[m.node_ptr[5]], 2), (last, 2, m.node_adj[m.node_ptr[last]], 0)]
        .iter()
        .map(|&(a, i, b, j)| tf::entry(m, a, i, b, j).map(|v| json!(v)))
        .collect::<Result<_, _>>()?;
    let nes: Vec<Value> = [(7, 7), (7, m.node_adj[m.node_ptr[7]]), (last, m.node_adj[m.node_ptr[last] + 1])]
        .iter()
        .map(|&(a, b)| tf::node_entry(m, a, b).map(|v| json!(v)))
        .collect::<Result<_, _>>()?;
    let mut k2 = vec![0.0; m.col.len()];
    let ke = vec![1.0; 900];
    tf::scatter_ke(m, &mut k2, &m.tets10[0..10], &ke)?;
    let mut kx = summ(&y);
    kx["sum"] = Value::Null;
    let b6 = m.btri6.as_ref().map(|b| usz(b)).unwrap_or_default();
    let bf: Vec<f64> = m.bface.iter().map(|&v| f64::from(v)).collect();
    Ok(
        json!({"n": m.n, "N": m.nn, "ne": m.tets10.len() / 10, "corners": m.corners, "perm": summ(&usz(&m.perm)), "X": summ(&m.x), "tets10": summ(&usz(&m.tets10)),
        "rp": summ(&usz(&m.rp)), "col": summ(&usz(&m.col)), "nodePtr": summ(&usz(&m.node_ptr)), "nodeAdj": summ(&usz(&m.node_adj)), "btri6": summ(&b6), "bface": summ(&bf),
        "K": summ(&asm.k), "vol": nj(asm.vol), "M": summ(mv), "nodeVolN": summ(&asm.node_vol_n), "Kx": kx, "Mx": summ(&y2), "ents": ents, "nes": nes,
        "summary": summary(&tf::mesh_summary(&mj.tm, &mj.t10, m, 7.85e-9)), "scatter": summ(&k2)}),
    )
}

fn pcg_case(prec: Option<&str>) -> Result<Value, String> {
    // the same job as the oracle's `fine()`
    let job = fine_job();
    let mj = tf::mesh_job(&job, None)?;
    let m = &mj.model;
    let asm = tf::assemble(m, 200000.0, 0.3, 7.85e-9, false, None)?;
    let bcs = bcs_of(job.get("bcs"));
    let ea = fea::exact_area_of(&job);
    let bc = tf::tet_boundary_conditions(
        m,
        &bcs,
        &tf::BcOpts { density: 7.85e-9, exact_area: ea.as_deref(), node_vol_n: Some(&asm.node_vol_n), faces: Some(&mj.faces) },
    )?;
    let mut sys = tf::system(m, &asm.k, &bc.cons, prec)?;
    let sol = tf::tet_pcg(m, &mut sys, &bc.f, &tf::PcgOpts { tol: 1e-8, ..Default::default() }, None, None)?;
    let warm =
        tf::tet_pcg(m, &mut sys, &bc.f, &tf::PcgOpts { tol: 1e-10, max_iter: 5, x0: Some(&sol.u), ..Default::default() }, None, None)?;
    let r = tf::tet_postprocess(
        m,
        &asm.k,
        &sol.u,
        &bc.f,
        &bc.cons,
        &tf::PostOpts { e: 200000.0, nu: 0.3, yield_stress: 250.0, groups: Some(&bc.constraints), thermal: None },
    );
    let info = if sys.kind == "ic0" {
        json!({"shift": sys.shift})
    } else {
        json!({"levels": sys.levels.iter().map(|(n, nnz)| json!({"n": n, "nnz": nnz})).collect::<Vec<_>>()})
    };
    Ok(
        json!({"n": m.n, "N": m.nn, "kind": sys.kind, "info": info, "alpha": nj(sys.alpha), "iterations": sol.iterations, "residual": sol.residual < 1e-7, "u": summ(&sol.u),
        "warm": {"iterations": warm.iterations, "converged": warm.converged}, "post": Value::Object(post(&r)), "loadTotal": arr(&bc.load_total),
        "rigid": tf::tet_rigid_check(m, &bc.cons).map_or(Value::Null, |v| json!(v))}),
    )
}
fn fine_job() -> Value {
    let (mesh, faces) = box_job_parts(10.0, 6.0, 4.0);
    json!({"mesh": mesh, "faces": faces, "h": 1.1, "material": "steel", "bcs": {"constraints": [{"type": "fixed", "faces": [5]}], "loads": [{"type": "force", "faces": [4], "total": 1000, "dir": [0, 0, -1]}]}})
}
fn box_job_parts(a: f64, b: f64, c: f64) -> (Value, Value) {
    let v = [[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, b, 0.0], [0.0, b, 0.0], [0.0, 0.0, c], [a, 0.0, c], [a, b, c], [0.0, b, c]];
    let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [3, 0, 4, 7]];
    let mut idx = Vec::new();
    let mut tf_ = Vec::new();
    for (f, q) in quads.iter().enumerate() {
        idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        tf_.extend([f, f]);
    }
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
    let mut segs = Vec::new();
    for [i, j] in edges {
        segs.extend(v[i]);
        segs.extend(v[j]);
    }
    let faces = json!([
        {"type": "plane", "n": [0, 0, -1], "o": [0, 0, 0], "area": a * b}, {"type": "plane", "n": [0, 0, 1], "o": [0, 0, c], "area": a * b},
        {"type": "plane", "n": [0, -1, 0], "o": [0, 0, 0], "area": a * c}, {"type": "plane", "n": [0, 1, 0], "o": [0, b, 0], "area": a * c},
        {"type": "plane", "n": [1, 0, 0], "o": [a, 0, 0], "area": b * c}, {"type": "plane", "n": [-1, 0, 0], "o": [0, 0, 0], "area": b * c}]);
    (json!({"positions": v.iter().flatten().collect::<Vec<_>>(), "indices": idx, "triFace": tf_, "edgeSegs": segs}), faces)
}

fn jobs_equal_input(c: &Value) -> Value {
    c["input"]["job"].clone()
}

#[test]
fn tet_fea_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let name = c["name"].as_str().unwrap_or("");
        let got: Result<Value, String> = match (op, name) {
            ("pure", _) => {
                let r64 = tf::rule64();
                let flat: Vec<f64> = r64.iter().flatten().copied().collect();
                let r3 = tf::tet_rule(&[[-0.5773502691896257, 1.0], [0.5773502691896257, 1.0]]);
                let r3f: Vec<f64> = r3.iter().flatten().copied().collect();
                let shp = |s: &tf::Shape| json!({"N": arr(&s.n), "dN": arr(&flat3(&s.dn))});
                let t6s: Vec<Value> = [[0.0, 0.0], [0.5, 0.25], [1.0, 0.0], [0.2, 0.7]]
                    .iter()
                    .map(|[a, b]| {
                        let (n, d1, d2) = tf::t6(*a, *b);
                        json!({"N": arr(&n), "d1": arr(&d1), "d2": arr(&d2)})
                    })
                    .collect();
                let pr: Vec<Value> = [
                    [1.0, 2.0, 3.0, 0.0, 0.0, 0.0],
                    [10.0, -5.0, 2.0, 3.0, 1.0, -2.0],
                    [4.0, 4.0, 4.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 5.0, 0.0, 0.0],
                    [1.0, 1.0, 1.0, 1e-20, 0.0, 0.0],
                    [3.0, 1.0, 2.0, 0.5, 0.25, 0.125],
                ]
                .iter()
                .map(|s| arr(&tf::principal(s)))
                .collect();
                let eq: Vec<Value> = [[1e-3, 0.0, 0.0, 0.0, 0.0, 0.0], [1e-3, -3e-4, -3e-4, 2e-4, 1e-4, 5e-5], [0.0; 6]]
                    .iter()
                    .map(|e| nj(tf::eq_strain(e)))
                    .collect();
                let shape_pts: Vec<Value> = [[0.0, 0.0, 0.0], [0.3, 0.2, 0.1], [1.0, 0.0, 0.0], [0.25, 0.25, 0.25]]
                    .iter()
                    .map(|p| shp(&tf::t10_shape(p[0], p[1], p[2])))
                    .collect();
                let sh4v: Vec<Value> = tf::sh4().iter().map(shp).collect();
                Ok(json!({"rule64": summ(&flat), "n64": r64.len(), "rule3": summ(&r3f), "gp4": pairs(&tf::GP4), "sh4": sh4v,
                    "shape": shape_pts,
                    "t6": t6s, "tri6": pairs(&tf::tri6()), "principal": pr, "eqStrain": eq}))
            }
            ("element", "straight") => element(0.0),
            ("element", "curved") => element(0.12),
            ("element", "inverted") => {
                let mut x = tet_el(0.0);
                x[3] = -5.0;
                let mut ke = vec![0.0; 900];
                tf::t10_stiffness(&x, &EL, 1.0, &cc_part::thermal::elastic_d(0.3), &mut ke).map(|v| json!(v))
            }
            ("rcm", _) => {
                let adj_of = |n: usize, edges: &[[usize; 2]]| {
                    let mut s: Vec<std::collections::BTreeSet<usize>> = (0..n).map(|i| [i].into_iter().collect()).collect();
                    for [a, b] in edges {
                        s[*a].insert(*b);
                        s[*b].insert(*a);
                    }
                    let (mut ptr, mut adj) = (vec![0usize], Vec::new());
                    for x in &s {
                        adj.extend(x.iter().copied());
                        ptr.push(adj.len());
                    }
                    (ptr, adj)
                };
                let (pa, aa) = adj_of(8, &[[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6], [6, 7]]);
                let (pb, ab) = adj_of(9, &[[0, 1], [0, 2], [0, 3], [0, 4], [5, 6], [6, 7]]);
                let (pc, ac) = adj_of(3, &[]);
                Ok(json!([tf::rcm(8, &pa, &aa), tf::rcm(9, &pb, &ab), tf::rcm(3, &pc, &ac)]))
            }
            ("model", _) => model_summary(&jobs_equal_input(c)),
            ("study", _) => {
                let job = jobs_equal_input(c);
                tf::solve_tet_study(&job, None, None).map(|(r, _)| study_out(&r))
            }
            ("pcg", n) => pcg_case(match n {
                "ic0" => Some("ic0"),
                "amg" => Some("amg"),
                _ => None,
            }),
            ("post", _) => post_thermal(),
            ("rigid", _) => rigid_case(),
            ("jobFaces", _) => {
                let job = json!({"faces": [{"type": "sphere", "surf": {"type": "sphere", "c": [0, 0, 0], "r": -1, "range": [0, 1, 0, 1]}}, {"type": "plane", "n": [0, 0, 1], "o": [0, 0, 0]}, null,
                    {"type": "sphere", "surf": {"type": "sphere", "c": [0, 0, 0], "r": 2, "range": [0, 6.283185307179586, -1.5, 1.5]}}]});
                let f = tf::job_faces(&job);
                let mut none = job.clone();
                none["exactSurfaces"] = json!(false);
                Ok(
                    json!({"n": f.len(), "hasSurf": f.iter().map(|x| x.surf.is_some()).collect::<Vec<_>>(), "none": tf::job_faces(&none).iter().map(|x| x.surf.is_some()).collect::<Vec<_>>()}),
                )
            }
            (other, _) => Err(format!("unknown op {other}")),
        };
        compare(i, &format!("{op} {name}"), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
    assert!(cases.len() >= 40, "{} cases", cases.len());
}

fn box_job() -> Value {
    let (mesh, faces) = box_job_parts(10.0, 6.0, 4.0);
    json!({"mesh": mesh, "faces": faces, "h": 2.5, "material": "steel", "bcs": {"constraints": [{"type": "fixed", "faces": [5]}], "loads": [{"type": "force", "faces": [4], "total": 1000, "dir": [0, 0, -1]}]}})
}
fn post_thermal() -> Result<Value, String> {
    let job = box_job();
    let mj = tf::mesh_job(&job, None)?;
    let m = &mj.model;
    let asm = tf::assemble(m, 200000.0, 0.3, 7.85e-9, false, None)?;
    let bcs = bcs_of(job.get("bcs"));
    let bc =
        tf::tet_boundary_conditions(m, &bcs, &tf::BcOpts { density: 7.85e-9, exact_area: None, node_vol_n: None, faces: Some(&mj.faces) })?;
    let mut sys = tf::system(m, &asm.k, &bc.cons, Some("ic0"))?;
    let sol = tf::tet_pcg(m, &mut sys, &bc.f, &tf::PcgOpts { tol: 1e-9, ..Default::default() }, None, None)?;
    let dt: Vec<f64> = (0..m.n).map(|i| 0.01 * m.x[3 * i] + 0.02 * m.x[3 * i + 1] + 1.0).collect();
    let r = tf::tet_postprocess(
        m,
        &asm.k,
        &sol.u,
        &bc.f,
        &bc.cons,
        &tf::PostOpts {
            e: 200000.0,
            nu: 0.3,
            yield_stress: 250.0,
            groups: None,
            thermal: Some(tf::PostThermal { alpha: 1.2e-5, dt: &dt }),
        },
    );
    let r2 = tf::tet_postprocess(
        m,
        &asm.k,
        &sol.u,
        &bc.f,
        &bc.cons,
        &tf::PostOpts { e: 200000.0, nu: 0.3, yield_stress: f64::INFINITY, groups: None, thermal: None },
    );
    let c = tf::combine_estimates(&[r.clone(), r2]);
    Ok(
        json!({"post": Value::Object(post(&r)), "combined": {"err": summ(&c.err), "errSq": nj(c.err_sq), "energy": nj(c.energy), "errorPct": nj(c.error_pct), "errorParts": arr(&c.error_parts)}}),
    )
}
fn rigid_case() -> Result<Value, String> {
    let job = box_job();
    let mj = tf::mesh_job(&job, None)?;
    let m = &mj.model;
    let run = |bcs: &Value, faces: bool| -> Value {
        let b = bcs_of(Some(bcs));
        let c: Constraints = match tf::tet_boundary_conditions(
            m,
            &b,
            &tf::BcOpts { faces: if faces { Some(&mj.faces) } else { None }, ..Default::default() },
        ) {
            Ok(r) => r.cons,
            Err(e) => return json!(e),
        };
        tf::tet_rigid_check(m, &c).map_or(Value::Null, |v| json!(v))
    };
    Ok(json!([
        run(&json!({"constraints": [{"type": "fixed", "nodes": [0]}], "loads": []}), false),
        run(&json!({"constraints": [{"type": "fixed", "faces": [5], "axes": [0]}], "loads": []}), true),
        run(&json!({"constraints": [{"type": "fixed", "faces": [5]}], "loads": []}), true)
    ]))
}
