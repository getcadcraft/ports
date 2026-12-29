//! voxel.js, env/env.js, materials.js (`readMaterial`), thermal.js `solveThermalStudy` and the `stepAt` / `stressSteps` pair (0.17.0)
//! against the JS: `tests/voxel_env_oracle.mjs` ran them under node: `node tests/voxel_env_oracle.mjs <partcraft-0.17.0>/app >
//! tests/data/voxel_env_oracle.json`. Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

#![allow(clippy::unit_arg)]

mod common;

use cc_part::env;
use cc_part::fea_plot as fp;
use cc_part::sim_materials as sm;
use cc_part::thermal as th;
use cc_part::thermal_study as ts;
use cc_part::voxel as vx;
use common::compare;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/voxel_env_oracle.json");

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
fn u8s(v: &[u8]) -> Vec<f64> {
    v.iter().map(|&x| f64::from(x)).collect()
}
fn f1(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn fv(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = fv(v);
    [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN), a.get(2).copied().unwrap_or(f64::NAN)]
}
fn bbox(v: &Value) -> vx::BBox {
    vx::BBox { min: p3(v.get("min")), max: p3(v.get("max")) }
}
fn hval(v: Option<&Value>) -> f64 {
    f1(v)
}

fn grid_sum(g: &vx::Voxelized) -> Value {
    let mut o = Map::new();
    o.insert("nx".into(), json!(g.grid.nx));
    o.insert("ny".into(), json!(g.grid.ny));
    o.insert("nz".into(), json!(g.grid.nz));
    o.insert("h".into(), nj(g.grid.h));
    o.insert("origin".into(), arr(&g.grid.origin));
    o.insert("count".into(), json!(g.count));
    o.insert("oddRows".into(), json!(g.odd_rows));
    o.insert("solid".into(), summ(&u8s(&g.grid.solid)));
    if let Some(s) = &g.surf {
        let lens: Vec<f64> = s.faces.iter().map(|f| f.len() as f64).collect();
        let flat: Vec<f64> = s.faces.iter().flatten().copied().collect();
        let normals: Vec<f64> = s.normals.iter().flatten().flatten().copied().collect();
        let qdir: Vec<f64> = s.qdir.iter().map(|&x| f64::from(x)).collect();
        o.insert(
            "surf".into(),
            json!({"quads": summ(&usz(&s.quads)), "qdir": summ(&qdir), "nodes": summ(&usz(&s.nodes)), "faceLens": summ(&lens), "faces": summ(&flat),
                "normals": summ(&normals), "dist": summ(&s.dist), "nIndex": s.index.len()}),
        );
    }
    Value::Object(o)
}
fn grid_of(a: &Value) -> Result<vx::Voxelized, String> {
    if let Some(bb) = a.get("bb").filter(|b| b.is_object()) {
        return Ok(vx::box_grid(&bbox(bb), hval(a.get("h"))));
    }
    vx::voxelize(&ts::tri_mesh_of(a.get("mesh")), hval(a.get("h")), None, true)
}
fn fn_sum(r: &vx::FaceNodes) -> Value {
    let normals: Vec<f64> = r.normals.iter().flatten().flatten().copied().collect();
    let normal: Vec<f64> = r.normal.iter().map(|&x| f64::from(x)).collect();
    json!({"nodes": summ(&usz(&r.nodes)), "weight": summ(&r.weight), "normal": summ(&normal), "normals": summ(&normals),
        "nNormals": r.normals.iter().map(Vec::len).collect::<Vec<_>>(), "area": nj(r.area), "quadArea": nj(r.quad_area)})
}
fn time_arg(a: &Value) -> Option<f64> {
    match a.get("time") {
        Some(Value::String(_)) | None => None,
        Some(Value::Null) => Some(f64::NAN),
        Some(v) => v.as_f64(),
    }
}
fn transient(tr: &Value) -> th::Transient {
    th::Transient { t0: f1(tr.get("T0")), t: f1(tr.get("t")), steps: f1(tr.get("steps")), theta: 1.0 }
}
fn material_json(m: &sm::SimMaterial) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(m.id));
    o.insert("name".into(), json!(m.name));
    o.insert("E".into(), nj(m.e));
    o.insert("nu".into(), nj(m.nu));
    o.insert("density".into(), nj(m.density));
    o.insert("yield".into(), nj(m.yield_));
    for (k, v) in [("k", m.k), ("cp", m.cp), ("alpha", m.alpha)] {
        if let Some(v) = v {
            o.insert(k.into(), nj(v));
        }
    }
    Value::Object(o)
}
fn spot(s: &th::Spot) -> Value {
    json!({"value": nj(s.value), "at": s.at.map_or(Value::Null, |p| arr(&p))})
}
fn study_case(a: &Value) -> Result<Value, String> {
    let r = ts::solve_thermal_study(&a["job"], None, None)?;
    let s = &r.summary;
    let rad = match &r.radiation {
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
    let b = &r.balance;
    let m = &r.material;
    Ok(json!({
        "kind": "thermal", "transient": r.transient,
        "summary": {"elements": s.elements, "nodes": s.nodes, "dofs": s.dofs, "h": nj(s.h), "nx": s.nx, "ny": s.ny, "nz": s.nz, "oddRows": s.odd_rows, "volume": nj(s.volume), "mass": nj(s.mass)},
        "material": {"id": m.id, "E": nj(m.e), "k": m.k.map_or(Value::Null, nj), "cp": m.cp.map_or(Value::Null, nj), "alpha": m.alpha.map_or(Value::Null, nj), "density": nj(m.density)},
        "T": summ(&r.t), "fluxElem": summ(&r.flux.elem), "fluxNode": summ(&r.flux.node), "fluxMax": nj(r.flux.max),
        "minT": spot(&r.heat.min_t), "maxT": spot(&r.heat.max_t), "maxFlux": nj(r.heat.max_flux),
        "balance": {"items": arr(&b.items), "gen": nj(b.generation), "stored": nj(b.stored), "inflow": nj(b.inflow), "outflow": nj(b.outflow), "imbalance": nj(b.imbalance)},
        "bcAreas": r.bc_areas.iter().map(|(a, m)| json!({"area": nj(*a), "meshArea": nj(*m)})).collect::<Vec<_>>(),
        "iterations": r.iterations, "residual": nj(r.residual), "radiation": rad,
        "frames": r.frames.iter().map(|f| summ(f)).collect::<Vec<_>>(), "times": arr(&r.times), "gridCount": r.grid.count, "active": summ(&u8s(&r.mesh.active)),
    }))
}

fn plot_sum(r: &fp::PlotMesh) -> Value {
    let f = |v: &[f64]| summ(v);
    json!({"positions": f(&r.positions.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()), "indices": f(&r.indices.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()),
        "triFace": f(&r.tri_face.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()), "nTri": r.indices.len() / 3})
}
fn run_case(op: &str, a: &Value) -> Result<Value, String> {
    match op {
        "voxelize" => {
            let bb = a.get("bbox").filter(|b| b.is_object()).map(bbox);
            let surface = a.get("surface").and_then(Value::as_bool) != Some(false);
            vx::voxelize(&ts::tri_mesh_of(a.get("mesh")), hval(a.get("h")), bb.as_ref(), surface).map(|g| grid_sum(&g))
        }
        "gridDims" => {
            let (n, o) = vx::grid_dims(&bbox(&a["bb"]), f1(a.get("h")));
            Ok(json!({"nx": n[0], "ny": n[1], "nz": n[2], "origin": arr(&o)}))
        }
        "estimate" => {
            let e = vx::estimate(f1(a.get("vol")), &bbox(&a["bb"]), f1(a.get("h")));
            Ok(json!({"elements": nj(e.elements), "nodes": nj(e.nodes), "nx": e.nx, "ny": e.ny, "nz": e.nz, "bytes": nj(e.bytes)}))
        }
        "boxGrid" => Ok(grid_sum(&vx::box_grid(&bbox(&a["bb"]), f1(a.get("h"))))),
        "meshBBox" => {
            let b = vx::mesh_bbox(&ts::tri_mesh_of(a.get("mesh")));
            Ok(json!({"min": arr(&b.min), "max": arr(&b.max)}))
        }
        "nodeXYZ" => {
            let g = grid_of(a)?;
            let nn = (g.grid.nx + 1) * (g.grid.ny + 1) * (g.grid.nz + 1);
            Ok(Value::Array([0, 1, 7, 33, nn - 1].iter().map(|&n| arr(&vx::node_xyz(&g.grid, n))).collect()))
        }
        "elemCentre" => {
            let g = grid_of(a)?;
            let ne = g.grid.nx * g.grid.ny * g.grid.nz;
            Ok(Value::Array([0, 1, 5, ne - 1].iter().map(|&e| arr(&vx::elem_centre(&g.grid, e))).collect()))
        }
        "cornerOffsets" => Ok(arr(&usz(&th::corner_offsets(&grid_of(a)?.grid)))),
        "activeNodes" => {
            let g = grid_of(a)?;
            Ok(summ(&u8s(&vx::active_nodes(&g.grid, &|e| g.grid.solid.get(e).copied() == Some(1)))))
        }
        "exposedQuads" => {
            let g = grid_of(a)?;
            let (q, d) = vx::exposed_quads(&g.grid, &|e| g.grid.solid.get(e).copied() == Some(1));
            Ok(json!({"quads": summ(&usz(&q)), "qdir": summ(&d.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())}))
        }
        "faceNodes" => {
            let g = grid_of(a)?;
            let mesh = if a.get("inner").is_some() { ts::tri_mesh_of(a.get("inner")) } else { ts::tri_mesh_of(a.get("mesh")) };
            let only = a["surfaceOnly"].as_bool().unwrap_or(true);
            Ok(fn_sum(&vx::face_nodes(&g, &mesh, &fv(a.get("set")), only)))
        }
        "elementsNear" => {
            let g = grid_of(a)?;
            Ok(summ(&u8s(&vx::elements_near_faces(&g.grid, &ts::tri_mesh_of(a.get("mesh")), &fv(a.get("set")), f1(a.get("dist"))))))
        }
        "nearestFaces" => {
            let m = ts::tri_mesh_of(a.get("mesh"));
            let pts = [[0.0, 0.0, 0.0], [3.0, 2.0, 1.5], [6.4, 2.0, 1.0], [-0.0005, 2.0, 1.0], [3.0, 2.0, 3.2], [100.0, 0.0, 0.0]];
            let r = vx::nearest_faces(&m, &pts, 1.0, 1.0);
            Ok(
                json!({"faces": r.faces.iter().map(|f| arr(f)).collect::<Vec<_>>(), "normals": r.normals.iter().map(|ns| Value::Array(ns.iter().map(|n| arr(n)).collect())).collect::<Vec<_>>(), "dist": arr(&r.dist)}),
            )
        }
        "newEnv" => env::new_env(a["p"].as_str().unwrap_or("")),
        "readEnv" => {
            let raw = a.get("raw").filter(|r| r.get("__undefined").is_none());
            env::read_env(raw).map(|o| o.unwrap_or(Value::Null))
        }
        "envKey" => env::env_key(a.get("env")).map(Value::String),
        "envUnits" => {
            let e = &a["env"];
            Ok(
                json!({"gravityMM": nj(env::gravity_mm(e)), "pressureMPa": nj(env::pressure_mpa(e)), "gauge": nj(env::gauge_mpa(e, 0.5)), "gauge2": nj(env::gauge_mpa(e, 0.0)), "weight": nj(env::weight_n(e, 12.5))}),
            )
        }
        "describeEnv" => Ok(Value::String(env::describe_env(a.get("env")))),
        "envProblems" => Ok(Value::Array(env::env_problems(a.get("env"), &a["ctx"]))),
        "applyEnv" => env::apply_env(&a["job"]),
        "applyEnvTwice" => env::apply_env(&a["job"]).and_then(|j| env::apply_env(&j)),
        "readMaterial" => sm::read_material(a.get("m").filter(|m| m.as_str() != Some("undef"))).map(|m| material_json(&m)),
        "materialConsts" => Ok(json!({
            "ids": sm::MATERIALS.iter().map(|m| json!([m.id, m.e, m.nu, m.density, m.yield_, m.k, m.cp, m.alpha])).collect::<Vec<_>>(),
            "t": sm::tonnes_per_mm3(7850.0), "g": sm::G_MM, "byId": sm::material_by_id("abs").map(|m| m.id), "none": sm::material_by_id("x").map(|m| m.id),
        })),
        "stepAt" => {
            let (step, time) = ts::step_at(&transient(&a["tr"]), time_arg(a));
            Ok(json!({"step": nj(step), "time": nj(time)}))
        }
        "stressSteps" => Ok(arr(&ts::stress_steps(&transient(&a["tr"]), &a["tl"]))),
        "study" => study_case(a),
        "refineMesh" => {
            let max = a.get("maxTris").and_then(Value::as_f64).map_or(400_000, |x| x as usize);
            let r = fp::refine_mesh(&ts::tri_mesh_of(a.get("mesh")), f1(a.get("lim")), max);
            Ok(plot_sum(&r))
        }
        "sampleField" => {
            let r = ts::solve_thermal_study(&a["job"], None, None)?;
            let model = fp::GridModel { grid: &r.grid.grid, active: &r.mesh.active };
            let pts = a["pts"].as_array().cloned().unwrap_or_default();
            let qn: Vec<f64> = r.flux.node.iter().map(|&v| if v.is_finite() { v * 1e6 } else { 0.0 }).collect();
            let one: Vec<Value> = pts.iter().map(|p| arr(&fp::sample_field(&model, &r.t, 1, p3(Some(p))))).collect();
            let three: Vec<Value> = pts.iter().map(|p| arr(&fp::sample_field(&model, &qn, 3, p3(Some(p))))).collect();
            Ok(json!({"one": one, "three": three}))
        }
        "thermalSolve" => {
            let r = fp::thermal_solve(&a["job"], None)?;
            let mut o = study_case(&json!({"job": a["job"]}))?;
            let f32s = |v: &[f32]| summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>());
            let keep = [
                "kind",
                "transient",
                "summary",
                "minT",
                "maxT",
                "maxFlux",
                "balance",
                "bcAreas",
                "iterations",
                "residual",
                "radiation",
                "times",
            ];
            let mut out = Map::new();
            for k in keep {
                out.insert(k.into(), o[k].take());
            }
            out.insert("T".into(), f32s(&r.t));
            out.insert("q".into(), f32s(&r.q));
            out.insert("qv".into(), f32s(&r.qv));
            out.insert("frames".into(), Value::Array(r.frames.iter().map(|f| f32s(f)).collect()));
            out.insert("plot".into(), plot_sum(&r.plot_mesh));
            Ok(Value::Object(out))
        }
        other => Err(format!("unknown op {other}")),
    }
}

#[test]
fn voxel_env_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        compare(i, op, &c["out"], run_case(op, &c["args"]), &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}; {} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 300, "{} cases", cases.len());
}
