//! thermal.js (0.16.0) against the JS: `tests/thermal_oracle.mjs` ran the voxel hexahedron, the voxel mesh adapter, the heat
//! solver (steady, radiation, transient), the flux, the thermal load vector and `thermalMaterial` under node on chosen
//! inputs (hostile ones too): `node tests/thermal_oracle.mjs <partcraft-0.16.0>/app > tests/data/thermal_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

#![allow(clippy::unit_arg)]

mod common;

use cc_part::thermal as th;
use common::compare;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/thermal_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| nj(x)).collect())
}
fn summ(v: &[f64]) -> Value {
    let fin: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let mut sum = 0.0;
    let mut w = 0.0;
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
fn usz(v: &[usize]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}
fn fv(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn f1(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn of(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}
fn grid_of(v: &Value) -> th::Grid {
    let surf = v.get("surf").filter(|s| !s.is_null()).map(|s| th::Surf {
        quads: fv(s.get("quads")).iter().map(|&x| x as usize).collect(),
        nodes: fv(s.get("nodes")).iter().map(|&x| x as usize).collect(),
        faces: s.get("faces").and_then(Value::as_array).map(|a| a.iter().map(|f| fv(Some(f))).collect()).unwrap_or_default(),
    });
    let o = fv(v.get("origin"));
    th::Grid {
        nx: f1(v.get("nx")) as usize,
        ny: f1(v.get("ny")) as usize,
        nz: f1(v.get("nz")) as usize,
        h: f1(v.get("h")),
        origin: [o[0], o[1], o[2]],
        solid: fv(v.get("solid")).iter().map(|&x| x as u8).collect(),
        surf,
    }
}
fn run_out(len: usize, f: impl FnOnce(&mut [f64]) -> Result<(), String>) -> Value {
    let mut out = vec![0.0; len];
    match f(&mut out) {
        Ok(()) => json!({"ok": arr(&out)}),
        Err(e) => json!({"err": e}),
    }
}
fn hex_case(a: &Value) -> Value {
    let kind = a["type"].as_str().unwrap_or("");
    let nu = f1(a.get("nu"));
    let x = fv(a.get("X"));
    let (k, rc, q, e, alpha) = (f1(a.get("k")), f1(a.get("rc")), f1(a.get("Q")), f1(a.get("E")), f1(a.get("alpha")));
    let (te, dt, ue, sig, xq) = (fv(a.get("Te")), fv(a.get("dT")), fv(a.get("ue")), fv(a.get("sig")), fv(a.get("Xq")));
    let el = th::element(kind).expect("known type");
    let mut o = Map::new();
    o.insert("conductivity".into(), run_out(64, |out| Ok(el.conductivity(&x, k, out))));
    o.insert("capacity_lumped".into(), run_out(8, |out| Ok(el.capacity(&x, rc, out, true))));
    o.insert("capacity".into(), run_out(64, |out| Ok(el.capacity(&x, rc, out, false))));
    o.insert("heatLoad".into(), run_out(8, |out| Ok(el.heat_load(&x, q, out))));
    o.insert("gradient".into(), run_out(3, |out| Ok(el.gradient(&x, &te, out))));
    o.insert("thermalLoad".into(), run_out(24, |out| el.thermal_load(&x, e, nu, alpha, &dt, out)));
    o.insert("stress".into(), run_out(48, |out| el.stress_points(&x, e, nu, &ue, out, None)));
    o.insert("stress_th".into(), run_out(48, |out| el.stress_points(&x, e, nu, &ue, out, Some(&th::ThermalTerm { alpha, dt: &dt }))));
    o.insert("geometric".into(), run_out(64, |out| Ok(el.geometric_stiffness(&x, &sig, out))));
    o.insert("face_mass".into(), run_out(16, |out| Ok(el.face_mass(&xq, out))));
    o.insert("face_load".into(), run_out(4, |out| Ok(el.face_load(&xq, out))));
    Value::Object(o)
}
fn sets_of(v: Option<&Value>) -> Vec<Vec<f64>> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|s| fv(Some(s))).collect()).unwrap_or_default()
}
fn mesh_case(a: &Value) -> Value {
    let g = grid_of(&a["grid"]);
    let kind = a["type"].as_str().unwrap_or("");
    let holes = fv(a.get("holes"));
    let sets = sets_of(a.get("sets"));
    let solid_fn = |e: usize| g.solid.get(e).copied() == Some(1) && !holes.contains(&(e as f64));
    let m = if holes.is_empty() { th::voxel_mesh(&g, kind, None) } else { th::voxel_mesh(&g, kind, Some(&solid_fn)) };
    let mut x = vec![0.0; 24];
    let elem_x = if m.ne > 0 {
        m.elem_x(m.ne - 1, &mut x);
        arr(&x)
    } else {
        Value::Null
    };
    let on: Vec<Vec<usize>> = sets.iter().map(|s| m.facets_on(s)).collect();
    let areas: Vec<f64> = on.iter().map(|f| th::facets_area(&m, f)).collect();
    json!({"ne": m.ne, "nn": m.nn, "npe": m.npe, "volume": nj(m.volume), "elems": summ(&usz(&m.elems)), "conn": summ(&usz(&m.conn)),
        "xyz": {"n": m.xyz.len(), "sum": m.xyz.iter().sum::<f64>(), "nan": 0},
        "active": summ(&m.active.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()),
        "facets": {"npf": m.facets.npf, "nodes": summ(&usz(&m.facets.nodes)), "area": summ(&m.facets.area)},
        "on": on.iter().map(|f| arr(&usz(f))).collect::<Vec<_>>(), "elemX": elem_x, "areas": arr(&areas)})
}
fn job_of(a: &Value) -> th::HeatJob {
    let j = &a["job"];
    let m = &j["material"];
    let heat = j["heat"]
        .as_array()
        .map(|h| {
            h.iter()
                .map(|it| th::HeatItem {
                    kind: it["type"].as_str().unwrap_or("").to_string(),
                    faces: fv(it.get("faces")),
                    t: of(it.get("T")),
                    q: of(it.get("q")),
                    p: of(it.get("P")),
                    h: of(it.get("h")),
                    tamb: of(it.get("Tamb")),
                    eps: of(it.get("eps")),
                })
                .collect()
        })
        .unwrap_or_default();
    let transient = j.get("transient").filter(|t| !t.is_null()).map(|t| th::Transient {
        t0: f1(t.get("T0")),
        t: f1(t.get("t")),
        steps: f1(t.get("steps")),
        theta: of(t.get("theta")).unwrap_or(1.0),
    });
    th::HeatJob {
        material: th::Material { density: f1(m.get("density")), k: of(m.get("k")), cp: of(m.get("cp")), alpha: of(m.get("alpha")) },
        face_areas: j.get("faces").and_then(Value::as_array).map(|f| f.iter().map(|x| of(x.get("area")).unwrap_or(0.0)).collect()),
        heat,
        generation: of(j.get("gen")).unwrap_or(0.0),
        transient,
        elem: j["elem"].as_str().unwrap_or("").to_string(),
    }
}
fn heat_case(a: &Value, grid: &th::Grid) -> Result<Value, String> {
    let job = job_of(a);
    let steady_only = a["steadyOnly"].as_bool().unwrap_or(false);
    let fs = a.get("frameSteps").filter(|f| !f.is_null()).map(|f| fv(Some(f)));
    let (_mesh, r) = th::heat_on_grid(&job, grid, steady_only, fs, None, None)?;
    if a["name"] == "steadyOnly" {
        return Ok(json!({"T": summ(&r.res.t), "iterations": r.res.iterations, "frames": r.res.frames.len()}));
    }
    let rad = match &r.res.radiation {
        None => Value::Null,
        Some(ri) => {
            let mut o = Map::new();
            o.insert("iterations".into(), nj(ri.iterations));
            o.insert("converged".into(), json!(ri.converged));
            if let Some(c) = ri.change {
                o.insert("change".into(), nj(c));
            }
            if let Some(l) = ri.linearised {
                o.insert("linearised".into(), json!(l));
            }
            Value::Object(o)
        }
    };
    let b = &r.res.balance;
    let bcs: Vec<Value> = r
        .bcs
        .iter()
        .map(|bc| {
            let mut o = Map::new();
            o.insert("type".into(), json!(bc.kind));
            o.insert("facets".into(), arr(&usz(&bc.facets)));
            o.insert("scale".into(), nj(bc.scale));
            o.insert("meshArea".into(), nj(bc.mesh_area));
            o.insert("area".into(), nj(bc.area));
            for (k, v) in [("T", bc.t), ("q", bc.q), ("P", bc.p), ("h", bc.h), ("Tamb", bc.tamb), ("eps", bc.eps)] {
                if let Some(v) = v {
                    o.insert(k.into(), nj(v));
                }
            }
            Value::Object(o)
        })
        .collect();
    let spot = |s: &th::Spot| json!({"value": nj(s.value), "at": s.at.map_or(Value::Null, |p| arr(&p))});
    Ok(
        json!({"k": nj(r.k * 1e-3 / 1e-3), "T": summ(&r.res.t), "iterations": r.res.iterations, "residual": nj(r.res.residual), "converged": r.res.converged,
        "radiation": rad, "balance": {"items": arr(&b.items), "gen": nj(b.generation), "stored": nj(b.stored), "inflow": nj(b.inflow), "outflow": nj(b.outflow), "imbalance": nj(b.imbalance)},
        "frames": r.res.frames.iter().map(|f| summ(f)).collect::<Vec<_>>(), "times": arr(&r.res.times), "fixedNodes": summ(&usz(&r.res.fixed_nodes)), "nfree": r.res.nfree,
        "bcs": bcs, "fluxElem": summ(&r.flux.elem), "fluxNode": summ(&r.flux.node), "fluxMax": nj(r.flux.max), "fluxMaxElem": r.flux.max_elem,
        "summary": {"minT": spot(&r.summary.min_t), "maxT": spot(&r.summary.max_t), "maxFlux": nj(r.summary.max_flux)}}),
    )
}

#[test]
fn thermal_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "hex" => Ok(hex_case(a)),
            "stressCorrection" => {
                th::stress_correction(a["type"].as_str().unwrap_or(""), f1(a.get("nu"))).map(|o| o.map_or(Value::Null, |v| arr(&v)))
            }
            "mesh" => Ok(mesh_case(a)),
            "heat" => heat_case(a, &grid_of(&a["grid"])),
            "loadvec" => {
                let g = grid_of(&a["grid"]);
                let m = th::voxel_mesh(&g, a["type"].as_str().unwrap_or(""), None);
                let dt: Vec<f64> = (0..m.nn).map(|n| (n % 7) as f64 * 3.0 + 0.5).collect();
                let scale: Option<Vec<f64>> =
                    a["scaled"].as_bool().unwrap_or(false).then(|| (0..m.ne).map(|e| 0.5 + (e % 3) as f64 * 0.25).collect());
                th::thermal_load_vector(&m, f1(a.get("E")), f1(a.get("nu")), f1(a.get("alpha")), &dt, scale.as_deref()).map(|v| summ(&v))
            }
            "material" => {
                let m = &a["m"];
                let mat = th::Material { density: f1(m.get("density")), k: of(m.get("k")), cp: of(m.get("cp")), alpha: of(m.get("alpha")) };
                let o = &a["o"];
                th::thermal_material(&mat, o["transient"].as_bool().unwrap_or(false), o["expansion"].as_bool().unwrap_or(false))
                    .map(|(k, rc)| json!({"k": nj(k), "rc": nj(rc)}))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 90, "{} cases", cases.len());
}
