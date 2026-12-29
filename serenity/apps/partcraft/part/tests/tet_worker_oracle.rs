//! tet-worker.js (0.17.0) against the JS: `tests/tet_worker_oracle.mjs` ran the plot mesh, the vertex values, mode shapes, `meshElements`,
//! load cases and `adaptiveApplies` of the tetrahedral worker op under node:
//! `node tests/tet_worker_oracle.mjs <partcraft-0.17.0>/app > tests/data/tet_worker_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::tet_elements as te;
use cc_part::tet_fea as tf;
use cc_part::tet_worker as tw;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tet_worker_oracle.json");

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
fn su(v: &[u32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn plot(pm: &tw::TetPlot) -> Value {
    json!({"positions": s32(&pm.positions), "indices": su(&pm.indices),
        "triFace": summ(&pm.tri_face.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()), "lines": su(&pm.lines)})
}
fn static_vertex(v: &tw::StaticVertex) -> Value {
    let mut o =
        json!({"vm": s32(&v.vm), "disp": s32(&v.disp), "u": s32(&v.u), "s1": s32(&v.s1), "s3": s32(&v.s3), "strain": s32(&v.strain)});
    if let Some(d) = &v.dt {
        o["dT"] = s32(d);
    }
    o
}
fn elements(m: &tf::TetModel, post: &tf::TetPost) -> Value {
    let e = tw::mesh_elements(&m.x, &m.tets10, 10, 4, &post.vm_elem);
    json!({"centre": s32(&e.centre), "size": s32(&e.size), "vm": s32(&e.vm)})
}
fn static_case(job: &Value, study: &tf::TetStudy, model: &tf::TetModel, pm: &tw::TetPlot, dt: Option<&[f64]>) -> Result<Value, String> {
    let post = study.post.as_ref().ok_or("no post")?;
    let mut o = json!({"kind": "static", "mesher": "tet", "vertex": static_vertex(&tw::static_vertex(pm, post, &study.u, dt)), "plotMesh": plot(pm)});
    if job.get("elements").is_some_and(|x| x.as_bool() == Some(true)) {
        o["elements"] = elements(model, post);
    }
    Ok(o)
}

fn tet_solve(job: &Value) -> Result<Value, String> {
    let kind = job.get("kind").and_then(Value::as_str).unwrap_or("static");
    let loaded = job.get("thermalLoad").and_then(|t| t.get("mode")).and_then(Value::as_str).is_some_and(|m| m != "none");
    if job.get("loadSets").is_some() && job.get("kind").and_then(Value::as_str) == Some("static") {
        let sets = job["loadSets"].as_array().ok_or("loadSets")?;
        let j0 = tw::case_job(job, &sets[0]);
        let meshes = tf::mesh_job(&j0, None)?;
        let pm = tw::tet_plot_mesh(&meshes.model)?;
        let mut out = Vec::new();
        for s in sets {
            let j = tw::case_job(job, s);
            let r = tf::solve_tet_on_mesh(&j, &meshes, None, None)?;
            out.push(static_case(&j, &r, &meshes.model, &pm, None)?);
        }
        return Ok(json!({"kind": "static", "cases": out}));
    }
    match kind {
        "thermal" => {
            let (r, meshes) = te::solve_tet_thermal(job, None, None)?;
            let pm = tw::tet_plot_mesh(&meshes.model)?;
            let v = tw::thermal_vertex(&pm, &r.heat.res.t, &r.heat.flux.node);
            let frames: Vec<Value> =
                if r.transient { r.heat.res.frames.iter().map(|f| s32(&tw::at(&pm, f, 1))).collect() } else { Vec::new() };
            Ok(
                json!({"kind": "thermal", "mesher": "tet", "vertex": {"T": s32(&v.t), "q": s32(&v.q), "qv": s32(&v.qv)}, "frames": frames, "plotMesh": plot(&pm)}),
            )
        }
        "buckling" => {
            let meshes = tf::mesh_job(job, None)?;
            let r = te::solve_tet_buckling(job, None, None, Some(&meshes))?;
            let pm = tw::tet_plot_mesh(&meshes.model)?;
            let shapes: Vec<Value> = r.shapes.iter().map(|u| s32(&tw::shape_at(&pm, u))).collect();
            Ok(json!({"kind": "buckling", "mesher": "tet", "shapes": shapes, "plotMesh": plot(&pm)}))
        }
        "modal" => {
            let (r, meshes) = tf::solve_tet_study(job, None, None)?;
            let pm = tw::tet_plot_mesh(&meshes.model)?;
            let shapes: Vec<Value> = r.shapes.iter().map(|u| s32(&tw::shape_at(&pm, u))).collect();
            Ok(json!({"kind": "modal", "mesher": "tet", "shapes": shapes, "plotMesh": plot(&pm)}))
        }
        _ if loaded => {
            let (r, meshes) = te::solve_tet_thermo_static(job, None, None)?;
            let pm = tw::tet_plot_mesh(&meshes.model)?;
            static_case(job, &r.study, &meshes.model, &pm, r.dt.as_deref())
        }
        _ => {
            let (r, meshes) = tf::solve_tet_study(job, None, None)?;
            let pm = tw::tet_plot_mesh(&meshes.model)?;
            static_case(job, &r, &meshes.model, &pm, None)
        }
    }
}

/// The part of the JS answer this port produces (the rest is result-struct packaging).
fn pruned(want: &Value) -> Value {
    let Some(ok) = want.get("ok") else { return want.clone() };
    fn keep(v: &Value) -> Value {
        let Some(o) = v.as_object() else { return v.clone() };
        if let Some(c) = o.get("cases") {
            return json!({"kind": o["kind"], "cases": c.as_array().map(|a| a.iter().map(keep).collect::<Vec<_>>())});
        }
        let mut r = serde_json::Map::new();
        for k in ["kind", "mesher", "vertex", "plotMesh", "shapes", "elements"] {
            if let Some(x) = o.get(k).filter(|x| !x.is_null()) {
                r.insert(k.to_string(), x.clone());
            }
        }
        if o.get("kind").and_then(Value::as_str) == Some("thermal") {
            r.insert("frames".to_string(), o["frames"].clone());
        }
        Value::Object(r)
    }
    json!({"ok": keep(ok)})
}

#[test]
fn tet_worker_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let name = c["name"].as_str().unwrap_or("");
        let job = c["input"]["job"].clone();
        let mut job = job;
        if job.get("mesh").is_none() && op != "adaptiveApplies" {
            let (m, f) = box_parts(10.0, 6.0, 4.0);
            job["mesh"] = m;
            job["faces"] = f;
        }
        let got: Result<Value, String> = match op {
            "adaptiveApplies" => Ok(json!(tw::adaptive_applies(&job))),
            "plotMesh" => tf::mesh_job(&job, None).and_then(|mj| {
                let pm = tw::tet_plot_mesh(&mj.model)?;
                let mut o = plot(&pm);
                o["node"] = summ(&pm.node.iter().map(|&n| n as f64).collect::<Vec<_>>());
                o["btri"] = json!(mj.model.btri6.as_ref().map_or(0, |b| b.len() / 6));
                Ok(o)
            }),
            _ => tet_solve(&job),
        };
        let want = if op == "tetSolve" { pruned(&c["out"]) } else { c["out"].clone() };
        compare(i, &format!("{op} {name}"), &want, got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording: {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
    assert!(cases.len() >= 20, "{} cases", cases.len());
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
