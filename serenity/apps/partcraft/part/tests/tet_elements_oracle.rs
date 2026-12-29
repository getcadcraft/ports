//! tet-elements.js (0.17.0) against the JS: `tests/tet_elements_oracle.mjs` ran the TET10 element, the mesh adapter, the thermal
//! (steady and transient), thermal-stress and linear-buckling studies on tetrahedra, `heatErrorZZ` and their refusals under node:
//! `node tests/tet_elements_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_elements_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::buckling::TempInfo;
use cc_part::tet_elements as te;
use cc_part::tet_fea as tf;
use cc_part::thermal::{self as th, Elem, Spot};
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tet_elements_oracle.json");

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
fn spot(s: &Spot) -> Value {
    json!({"value": nj(s.value), "at": at(s.at)})
}
fn balance(b: &th::Balance) -> Value {
    json!({"items": arr(&b.items), "gen": nj(b.generation), "stored": nj(b.stored), "inflow": nj(b.inflow), "outflow": nj(b.outflow), "imbalance": nj(b.imbalance)})
}
fn temp(t: &Option<TempInfo>) -> Value {
    match t {
        None => Value::Null,
        Some(t) => json!({"minDT": nj(t.min_dt), "maxDT": nj(t.max_dt), "time": t.time.map_or(Value::Null, nj),
            "heat": t.heat.as_ref().map_or(Value::Null, |(lo, hi, b)| json!({"minT": spot(lo), "maxT": spot(hi), "balance": balance(b)}))}),
    }
}
fn flux(f: &th::Flux) -> Value {
    json!({"node": summ(&f.node), "elem": summ(&f.elem), "max": nj(f.max), "maxElem": f.max_elem})
}
fn thermal_out(r: &te::TetThermal) -> Value {
    let h = &r.heat;
    let mut o = serde_json::Map::new();
    o.insert("kind".into(), json!("thermal"));
    o.insert("transient".into(), json!(r.transient));
    o.insert("summary".into(), summary(&r.summary));
    o.insert("T".into(), summ(&h.res.t));
    o.insert("flux".into(), flux(&h.flux));
    o.insert("minT".into(), spot(&h.summary.min_t));
    o.insert("maxT".into(), spot(&h.summary.max_t));
    o.insert("maxFlux".into(), nj(h.summary.max_flux));
    o.insert("balance".into(), balance(&h.res.balance));
    o.insert("bcAreas".into(), Value::Array(r.bc_areas.iter().map(|(a, m)| json!({"area": nj(*a), "meshArea": nj(*m)})).collect()));
    o.insert("iterations".into(), json!(h.res.iterations));
    o.insert("converged".into(), json!(h.res.residual < 1e-9));
    o.insert("frames".into(), json!(h.res.frames.len()));
    o.insert("times".into(), arr(&h.res.times));
    o.insert("frame0".into(), h.res.frames.first().map_or(Value::Null, |f| summ(f)));
    o.insert("frameLast".into(), h.res.frames.last().map_or(Value::Null, |f| summ(f)));
    if let Some(z) = &r.zz {
        o.insert("err".into(), s32(&z.err));
        o.insert("errSq".into(), nj(z.err_sq));
        o.insert("energy".into(), nj(z.energy));
        o.insert("errorPct".into(), nj(z.error_pct));
    }
    Value::Object(o)
}
fn static_out(r: &te::TetThermoStatic) -> Value {
    let s = &r.study;
    let p = s.post.as_ref();
    let mut o = serde_json::Map::new();
    o.insert("kind".into(), json!("static"));
    o.insert("summary".into(), summary(&s.summary));
    o.insert("iterations".into(), json!(s.iterations));
    o.insert("u".into(), summ(&s.u));
    o.insert("loadTotal".into(), arr(&s.load_total));
    o.insert("groups".into(), groups(&s.constraints, &s.loads));
    if let Some(p) = p {
        o.insert("vm".into(), s32(&p.vm));
        o.insert("s1".into(), s32(&p.s1));
        o.insert("s3".into(), s32(&p.s3));
        o.insert("strain".into(), s32(&p.strain));
        o.insert("disp".into(), s32(&p.disp));
        o.insert("vmElem".into(), s32(&p.vm_elem));
        o.insert("err".into(), s32(&p.err));
        o.insert("reaction".into(), arr(&p.reaction));
        o.insert(
            "groupReactions".into(),
            p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())),
        );
        o.insert("compliance".into(), nj(p.compliance));
        o.insert("errorPct".into(), nj(p.error_pct));
        o.insert("maxVm".into(), maxat(&p.max_vm, true, false));
        o.insert("maxVmElem".into(), json!({"value": nj(p.max_vm_elem.0), "at": at(p.max_vm_elem.1)}));
        o.insert("maxDisp".into(), maxat(&p.max_disp, true, true));
        o.insert("maxS1".into(), nj(p.max_s1));
        o.insert("minS3".into(), nj(p.min_s3));
    }
    o.insert("thermal".into(), temp(&r.thermal));
    o.insert("dT".into(), r.dt.as_ref().map_or(Value::Null, |d| summ(d)));
    Value::Object(o)
}
fn buckling_out(r: &te::TetBuckling) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("summary".into(), summary(&r.summary));
    o.insert("factors".into(), arr(&r.factors));
    o.insert("shapes".into(), Value::Array(r.shapes.iter().map(|s| summ(s)).collect()));
    o.insert("converged".into(), json!(r.converged));
    o.insert("eigIterations".into(), json!(r.eig_iterations));
    o.insert("solves".into(), json!(r.solves));
    o.insert("solveResidual".into(), json!(r.solve_residual < 1e-8));
    o.insert("negative".into(), r.negative.map_or(Value::Null, nj));
    o.insert("loadTotal".into(), arr(&r.load_total));
    o.insert("loadMagnitude".into(), nj(r.load_magnitude));
    o.insert("preMaxVm".into(), maxat(&r.pre_max_vm, true, false));
    o.insert("preMaxDisp".into(), maxat(&r.pre_max_disp, true, true));
    o.insert("reaction".into(), arr(&r.reaction));
    o.insert("preIterations".into(), json!(r.pre_iterations));
    o.insert("thermal".into(), temp(&r.thermal));
    if let Some(c) = &r.estimates {
        o.insert("err".into(), summ(&c.err));
        o.insert("errSq".into(), nj(c.err_sq));
        o.insert("energy".into(), nj(c.energy));
        o.insert("errorPct".into(), nj(c.error_pct));
        o.insert("errorParts".into(), arr(&c.error_parts));
    }
    Value::Object(o)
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
    x.iter().flatten().copied().collect()
}
fn element(curve: f64) -> Value {
    let x = tet_el(curve);
    let el = Elem::Tet10;
    let dt: Vec<f64> = (0..10).map(|i| 5.0 + i as f64 * 0.5).collect();
    let ue: Vec<f64> = (0..30).map(|i| 1e-3 * (i as f64 * 0.7 + 0.3).sin()).collect();
    let sig: Vec<f64> = (0..24).map(|i| 10.0 * (i as f64 * 0.9).cos()).collect();
    let xf = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 1.0, 0.0, 0.05, 1.0, 1.5, 0.05, 0.0, 1.5, 0.05];
    let (mut cond, mut cap, mut cap_l) = (vec![0.0; 100], vec![0.0; 100], vec![0.0; 10]);
    el.conductivity(&x, 51.9e-3, &mut cond);
    el.capacity(&x, 3.8e-3, &mut cap, false);
    el.capacity(&x, 3.8e-3, &mut cap_l, true);
    let mut heat = vec![0.0; 10];
    el.heat_load(&x, 2e-3, &mut heat);
    let mut grad = vec![0.0; 3];
    let te_: Vec<f64> = (0..10).map(|i| 20.0 + (i * i) as f64 * 0.3 + (i % 3) as f64).collect();
    el.gradient(&x, &te_, &mut grad);
    let mut load = vec![0.0; 30];
    let _ = el.thermal_load(&x, 200000.0, 0.3, 1.2e-5, &dt, &mut load);
    let (mut st, mut st_t) = (vec![0.0; 24], vec![0.0; 24]);
    let _ = el.stress_points(&x, 200000.0, 0.3, &ue, &mut st, None);
    let _ = el.stress_points(&x, 200000.0, 0.3, &ue, &mut st_t, Some(&th::ThermalTerm { alpha: 1.2e-5, dt: &dt }));
    let mut geo = vec![0.0; 100];
    el.geometric_stiffness(&x, &sig, &mut geo);
    let (mut fm, mut fl) = (vec![0.0; 36], vec![0.0; 6]);
    el.face_mass(&xf, &mut fm);
    el.face_load(&xf, &mut fl);
    json!({"type": el.type_name(), "npe": el.npe(), "nip": el.nip(), "npf": 6, "cond": summ(&cond), "cap": summ(&cap), "capL": summ(&cap_l), "capLarr": arr(&cap_l), "heat": arr(&heat),
        "grad": arr(&grad), "load": arr(&load), "stress": arr(&st), "stressT": arr(&st_t), "geo": summ(&geo), "geo7": arr(&geo[..12]), "fmass": summ(&fm), "fload": arr(&fl), "registered": true})
}

fn box_parts(a: f64, b: f64, c: f64) -> (Value, Value) {
    let v = [[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, b, 0.0], [0.0, b, 0.0], [0.0, 0.0, c], [a, 0.0, c], [a, b, c], [0.0, b, c]];
    let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [3, 0, 4, 7]];
    let (mut idx, mut tfc) = (Vec::new(), Vec::new());
    for (f, q) in quads.iter().enumerate() {
        idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        tfc.extend([f, f]);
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
    (json!({"positions": v.iter().flatten().collect::<Vec<_>>(), "indices": idx, "triFace": tfc, "edgeSegs": segs}), faces)
}
fn adapter_case(job: &Value) -> Result<Value, String> {
    let mj = tf::mesh_job(job, None)?;
    let a = te::tet_mesh_adapter(&mj.model);
    let mut x = [0.0; 30];
    a.elem_x(3, &mut x);
    let on = a.facets_on(&[4.0]).len();
    let on2: Vec<f64> = a.facets_on(&[0.0, 5.0]).iter().map(|&v| v as f64).collect();
    let none = a.facets_on(&[99.0]);
    let act: Vec<f64> = a.active.iter().map(|&v| f64::from(v)).collect();
    Ok(
        json!({"type": a.element.type_name(), "nn": a.nn, "ne": a.ne, "npe": a.npe, "volume": nj(a.volume), "area": summ(&a.facets.area), "nodes": summ(&usz(&a.facets.nodes)),
        "npf": a.facets.npf, "on": on, "on2": summ(&on2), "onNone": none, "active": summ(&act), "x": arr(&x), "xyz": summ(&a.xyz)}),
    )
}

#[test]
fn tet_elements_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let name = c["name"].as_str().unwrap_or("");
        let job = c["input"]["job"].clone();
        let got: Result<Value, String> = match (op, name) {
            ("element", "straight") => Ok(element(0.0)),
            ("element", "curved") => Ok(element(0.12)),
            ("adapter", "box") => {
                let (m, f) = box_parts(10.0, 6.0, 4.0);
                adapter_case(&json!({"mesh": m, "faces": f, "h": 2.5, "material": "steel"}))
            }
            ("adapter", "cylinder") => {
                let job = c["input"].clone();
                let _ = job;
                adapter_case(&cyl_job())
            }
            ("thermal", "on given mesh") => {
                let (m, f) = box_parts(10.0, 6.0, 4.0);
                let job = json!({"mesh": m, "faces": f, "h": 2.5, "material": "steel", "kind": "thermal", "heat": [{"type": "temperature", "faces": [5], "T": 100}]});
                tf::mesh_job(&job, None).and_then(|mj| te::solve_tet_thermal_on_mesh(&job, &mj, None, None)).map(|r| thermal_out(&r))
            }
            ("thermal", _) => te::solve_tet_thermal(&job, None, None).map(|(r, _)| thermal_out(&r)),
            ("thermoStatic", _) => te::solve_tet_thermo_static(&job, None, None).map(|(r, _)| static_out(&r)),
            ("buckling", "on given mesh") => {
                let job = col_job();
                tf::mesh_job(&job, None).and_then(|mj| te::solve_tet_buckling_on_mesh(&job, &mj, None, None)).map(|r| buckling_out(&r))
            }
            ("buckling", _) => te::solve_tet_buckling(&job, None, None, None).map(|r| buckling_out(&r)),
            ("heatZZ", _) => heat_zz(),
            (other, _) => Err(format!("unknown op {other}")),
        };
        compare(i, &format!("{op} {name}"), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
    assert!(cases.len() >= 35, "{} cases", cases.len());
}
fn col_job() -> Value {
    let (m, f) = box_parts(12.0, 2.0, 2.0);
    json!({"mesh": m, "faces": f, "h": 1, "modes": 2, "material": "steel", "bcs": {"constraints": [{"type": "fixed", "faces": [5]}], "loads": [{"type": "force", "faces": [4], "total": 100, "dir": [-1, 0, 0]}]}})
}
fn cyl_job() -> Value {
    // the oracle's cylinder: 20 sides, r 4, height 7
    let (r, hgt, n) = (4.0_f64, 7.0_f64, 20usize);
    let mut p: Vec<f64> = Vec::new();
    for i in 0..n {
        let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
        p.extend([r * a.cos(), r * a.sin(), 0.0, r * a.cos(), r * a.sin(), hgt]);
    }
    p.extend([0.0, 0.0, 0.0, 0.0, 0.0, hgt]);
    let (c0, c1) = (2 * n, 2 * n + 1);
    let (mut idx, mut tfc) = (Vec::new(), Vec::new());
    for i in 0..n {
        let j = (i + 1) % n;
        idx.extend([2 * i, 2 * j, 2 * j + 1, 2 * i, 2 * j + 1, 2 * i + 1]);
        tfc.extend([0, 0]);
        idx.extend([c0, 2 * j, 2 * i]);
        tfc.push(1);
        idx.extend([c1, 2 * i + 1, 2 * j + 1]);
        tfc.push(2);
    }
    let faces = json!([{"type": "cylinder", "axis": {"o": [0, 0, 0], "d": [0, 0, 1]}, "r": r, "area": 2.0 * std::f64::consts::PI * r * hgt},
        {"type": "plane", "n": [0, 0, -1], "o": [0, 0, 0], "area": std::f64::consts::PI * r * r}, {"type": "plane", "n": [0, 0, 1], "o": [0, 0, hgt], "area": std::f64::consts::PI * r * r}]);
    json!({"mesh": {"positions": p, "indices": idx, "triFace": tfc}, "faces": faces, "h": 3, "material": "steel"})
}
fn heat_zz() -> Result<Value, String> {
    let (m, f) = box_parts(10.0, 6.0, 4.0);
    let job = json!({"mesh": m, "faces": f, "h": 2.5, "material": "steel", "kind": "thermal", "heat": [{"type": "temperature", "faces": [5], "T": 100}, {"type": "temperature", "faces": [4], "T": 0}]});
    let mj = tf::mesh_job(&job, None)?;
    let (_, _, h) = te::heat_on_tets(&job, &mj.model, None, None, false)?;
    let r = te::heat_error_zz(&mj.model, &h.res.t, 51.9e-3);
    Ok(json!({"err": s32(&r.err), "errSq": nj(r.err_sq), "energy": nj(r.energy), "errorPct": nj(r.error_pct), "T": summ(&h.res.t),
        "summary": {"minT": spot(&h.summary.min_t), "maxT": spot(&h.summary.max_t), "maxFlux": nj(h.summary.max_flux)}, "nfree": h.res.nfree}))
}
