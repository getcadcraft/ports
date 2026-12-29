#![allow(dead_code)]
//! thermal-history.js (0.17.0) on tetrahedra (`mesher: 'tet'`) against the JS: `tests/thermal_history_tet_oracle.mjs` ran the stress
//! history of a transient heat run (worst step, a chosen time, loads, convection, the refusals) under node:
//! `node tests/thermal_history_tet_oracle.mjs <partcraft-0.17.0>/app > tests/data/thermal_history_tet_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::buckling::TempInfo;
use cc_part::thermal_history_tet as hh;
use cc_part::tet_fea as tf;
use cc_part::thermal::{self as th, Elem, Spot};
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/thermal_history_tet_oracle.json");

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
#[allow(dead_code)]
fn flux(f: &th::Flux) -> Value {
    json!({"node": summ(&f.node), "elem": summ(&f.elem), "max": nj(f.max), "maxElem": f.max_elem})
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

fn hist_out(r: &hh::TetHistory, frames: Vec<Value>) -> Value {
    let p = &r.post;
    let h = &r.history;
    let (lo, hi, b) = r.thermal.heat.as_ref().map(|(l, h, b)| (l.clone(), h.clone(), b.clone())).expect("heat");
    json!({"summary": summary(&r.summary), "iterations": r.iterations, "converged": r.residual < 1e-7, "loadTotal": arr(&r.load_total), "u": summ(&r.u),
        "maxVm": maxat(&p.max_vm, true, false), "maxVmElem": json!({"value": nj(p.max_vm_elem.0), "at": at(p.max_vm_elem.1)}), "maxDisp": maxat(&p.max_disp, true, true),
        "minSafety": nj(p.min_safety), "reaction": arr(&p.reaction), "groupReactions": p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())),
        "vm": s32(&p.vm), "s1": s32(&p.s1), "err": s32(&p.err),
        "thermal": {"minDT": nj(r.thermal.min_dt), "maxDT": nj(r.thermal.max_dt), "time": r.thermal.time.map_or(Value::Null, nj), "transient": true,
            "heat": {"minT": spot(&lo), "maxT": spot(&hi), "balance": balance(&b), "end": nj(r.heat_end)}},
        "dT": summ(&r.dt),
        "history": {"at": h.at, "times": arr(&h.times), "maxVm": arr(&h.max_vm), "maxVmAt": h.max_vm_at.iter().map(|a| at(*a)).collect::<Vec<_>>(), "maxDisp": arr(&h.max_disp),
            "iterations": h.iterations, "worst": h.worst},
        "groups": groups(&r.constraints, &r.loads).as_object().map(|o| {
            let loads: Vec<Value> = o["loads"].as_array().map(|a| a.iter().map(|x| json!({"type": x["type"], "nodes": x["nodes"]})).collect()).unwrap_or_default();
            json!({"constraints": o["constraints"], "loads": loads})
        }), "frames": frames})
}

#[test]
fn tet_thermal_history_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let name = c["name"].as_str().unwrap_or("");
        let mut job = c["input"]["job"].clone();
        if job.get("mesh").is_none() {
            let (m, f) = box_parts(10.0, 6.0, 4.0);
            job["mesh"] = m;
            job["faces"] = f;
        }
        let got: Result<Value, String> = {
            let mut frames: Vec<Value> = Vec::new();
            let mut cb = |i: usize, u: &[f64], res: &tf::TetPost, dt: &[f64], time: f64| {
                frames.push(json!({"i": i, "time": nj(time), "maxVm": nj(res.max_vm.value), "dT": summ(dt), "n": u.len()}));
            };
            let r = hh::solve_thermo_history_tet(&job, None, None, Some(&mut cb));
            r.map(|(r, _)| r).map(|r| hist_out(&r, frames.clone()))
        };
        compare(i, &format!("{op} {name}"), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
    assert!(cases.len() >= 10, "{} cases", cases.len());
}
