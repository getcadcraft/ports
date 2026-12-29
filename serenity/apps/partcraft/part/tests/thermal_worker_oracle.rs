//! thermal-history.js and thermal-worker.js (0.17.0) against the JS: `tests/thermal_worker_oracle.mjs` ran the stress history of a
//! transient heat run and the worker ops (thermoStaticSolve, bucklingSolve, thermoHistorySolve) on the voxel mesh under node:
//! `node tests/thermal_worker_oracle.mjs <partcraft-0.17.0>/app > tests/data/thermal_worker_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::buckling as bk;
use cc_part::fea::{self, MaxAt, Post};
use cc_part::fea_plot::PlotMesh;
use cc_part::thermal_history as hist;
use cc_part::thermal_worker as tw;
use common::compare;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/thermal_worker_oracle.json");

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
fn maxat(m: &MaxAt, with_node: bool, with_vec: bool) -> Value {
    let mut o = Map::new();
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
fn post(p: &Post) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("maxVm".into(), maxat(&p.max_vm, true, false));
    o.insert("maxVmElem".into(), json!({"value": nj(p.max_vm_elem.value), "at": at(p.max_vm_elem.at)}));
    o.insert("maxDisp".into(), maxat(&p.max_disp, true, true));
    o.insert("minSafety".into(), nj(p.min_safety));
    o.insert("reaction".into(), arr(&p.reaction));
    o.insert("groupReactions".into(), p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())));
    o.insert("compliance".into(), nj(p.compliance));
    o.insert("vmNode".into(), s32(&p.vm_node));
    o.insert("vmElem".into(), s32(&p.vm_elem));
    o.insert("disp".into(), s32(&p.disp));
    o
}
fn summary(s: &fea::Summary) -> Value {
    json!({"elements": s.elements, "nodes": s.nodes, "h": s.h, "nx": s.nx, "ny": s.ny, "nz": s.nz, "oddRows": s.odd_rows, "volume": s.volume, "mass": s.mass, "dofs": s.dofs})
}
fn u32s(v: &[u32]) -> Vec<f64> {
    v.iter().map(|&x| f64::from(x)).collect()
}
fn pm(p: &PlotMesh) -> Value {
    json!({"positions": s32(&p.positions), "indices": summ(&u32s(&p.indices)), "triFace": summ(&p.tri_face.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())})
}
fn vert(v: &tw::Vertex) -> Value {
    let mut o = Map::new();
    o.insert("vm".into(), s32(&v.vm));
    o.insert("disp".into(), s32(&v.disp));
    o.insert("u".into(), s32(&v.u));
    if let Some(d) = &v.dt {
        o.insert("dT".into(), s32(d));
    }
    Value::Object(o)
}
fn temp(t: &bk::TempInfo) -> Value {
    json!({"minDT": nj(t.min_dt), "maxDT": nj(t.max_dt), "time": t.time.map_or(Value::Null, nj),
        "heat": t.heat.as_ref().map_or(Value::Null, |(lo, hi, b)| json!({"minT": json!({"value": nj(lo.value), "at": at(lo.at)}), "maxT": json!({"value": nj(hi.value), "at": at(hi.at)}), "balance":
            {"items": arr(&b.items), "gen": nj(b.generation), "stored": nj(b.stored), "inflow": nj(b.inflow), "outflow": nj(b.outflow), "imbalance": nj(b.imbalance)}}))})
}
fn history(h: &hist::History) -> Value {
    json!({"at": h.at, "times": arr(&h.times), "maxVm": arr(&h.max_vm), "maxVmAt": Value::Array(h.max_vm_at.iter().map(|a| at(*a)).collect()),
        "maxDisp": arr(&h.max_disp), "iterations": h.iterations, "worst": h.worst})
}
fn spot(p: &Post) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("maxVm".into(), maxat(&p.max_vm, true, false));
    o.insert("maxVmElem".into(), json!({"value": nj(p.max_vm_elem.value), "at": at(p.max_vm_elem.at)}));
    o.insert("maxDisp".into(), maxat(&p.max_disp, true, true));
    o.insert("minSafety".into(), nj(p.min_safety));
    o.insert("reaction".into(), arr(&p.reaction));
    o.insert("groupReactions".into(), p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())));
    o
}
fn hist_out(r: &hist::ThermoHistory) -> Value {
    let mut o = Map::new();
    o.insert("summary".into(), summary(&r.summary));
    o.insert("iterations".into(), json!(r.iterations));
    o.insert("converged".into(), json!(r.residual < 1e-7));
    o.insert("loadTotal".into(), arr(&r.load_total));
    o.insert("u".into(), summ(&r.u));
    o.extend(spot(&r.post));
    let mut t = temp(&r.thermal);
    t["transient"] = json!(true);
    if let Some(h) = t.get_mut("heat") {
        h["end"] = nj(r.heat_end);
    }
    o.insert("thermal".into(), t);
    o.insert("dT".into(), summ(&r.dt));
    o.insert("history".into(), history(&r.history));
    Value::Object(o)
}

#[test]
fn thermal_worker_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let job = &c["job"];
        let got: Result<Value, String> = match op {
            "history" => hist::solve_thermo_history(job, None, None, None).map(|r| hist_out(&r)),
            "thermoStaticSolve" => tw::thermo_static_solve(job, None).map(|r| {
                let s = &r.study;
                let mut o = Map::new();
                o.insert("kind".into(), json!("static"));
                o.insert("summary".into(), summary(&s.summary));
                o.insert("iterations".into(), json!(s.iterations));
                o.insert("converged".into(), json!(s.residual < 1e-7));
                o.extend(spot(&s.post));
                o.insert("loadTotal".into(), arr(&s.load_total));
                o.insert("thermal".into(), s.thermal.as_ref().map_or(Value::Null, temp));
                o.insert("vertex".into(), vert(&r.vertex));
                o.insert("plotMesh".into(), pm(&r.plot_mesh));
                Value::Object(o)
            }),
            "bucklingSolve" => tw::buckling_solve(job, None).map(|r| {
                let s = &r.study;
                json!({"summary": summary(&s.summary), "factors": arr(&s.factors), "converged": s.converged, "negative": s.negative.map_or(Value::Null, nj),
                    "loadTotal": arr(&s.load_total), "loadMagnitude": nj(s.load_magnitude), "preMaxVm": maxat(&s.pre_max_vm, true, false),
                    "preMaxDisp": maxat(&s.pre_max_disp, true, true), "reaction": arr(&s.reaction), "thermal": Value::Null,
                    "shapes": Value::Array(r.shapes.iter().map(|x| s32(x)).collect()), "plotMesh": pm(&r.plot_mesh)})
            }),
            "thermoHistorySolve" => tw::thermo_history_solve(job, None).map(|r| {
                let s = &r.study;
                let mut h = history(&s.history);
                if let Some(o) = h.as_object_mut() {
                    o.remove("maxVmAt");
                    o.insert("maxVmAt".into(), Value::Array(s.history.max_vm_at.iter().map(|a| at(*a)).collect()));
                }
                let mut t = temp(&s.thermal);
                t["transient"] = json!(true);
                if let Some(hh) = t.get_mut("heat") {
                    hh["end"] = nj(s.heat_end);
                }
                json!({"kind": "static", "summary": summary(&s.summary), "iterations": s.iterations, "maxVm": maxat(&s.post.max_vm, true, false),
                    "maxDisp": maxat(&s.post.max_disp, true, true), "minSafety": nj(s.post.min_safety), "reaction": arr(&s.post.reaction),
                    "loadTotal": arr(&s.load_total), "thermal": t, "history": h, "vertex": vert(&r.vertex),
                    "frames": Value::Array(r.frames.iter().map(vert).collect()), "plotMesh": pm(&r.plot_mesh)})
            }),
            other => Err(format!("unknown op {other}")),
        };
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 16, "{} cases", cases.len());
}
