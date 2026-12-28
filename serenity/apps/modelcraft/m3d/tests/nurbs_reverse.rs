//! JS-oracle tests for `cc_m3d::nurbs_reverse` (nurbs/reverse.js of the 0.17.0 tree, run under Node): the whole mesh fit
//! (boxes, cylinders full, half and with a hole, spheres, a cone, tori whole and bent, height-field plates, rounded
//! prisms with fillets and a variable-radius fillet, options, a mesh that welds, refusals for empty/NaN/oversize/flat
//! meshes) and `fitPoints` (plane, sphere, cylinder clouds with outliers, refusals). Expected values are the Node output
//! (`data/nurbs_reverse_oracle.json`; inputs in full, coordinates rounded to 1e-5 before both sides read them), made with
//!   node oracle_reverse.mjs > apps/modelcraft/m3d/tests/data/nurbs_reverse_oracle.json
//! (the script imports `app/nurbs/reverse.js`, `surface.js` and `trim.js` of the 0.17.0 tree and builds the meshes in
//! JS). Floats are compared to 1e-9 (relative to the value, at least 1); the deviation map's float32 sum to 1e-6.

use std::sync::OnceLock;

use cc_m3d::nurbs_reverse::*;
use cc_m3d::nurbs_surface as s;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_reverse_oracle.json");

fn oracle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(ORACLE).unwrap_or(Value::Null))
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// Recursive comparison of a result against the JS record (null and absent are the same; numbers to `tol`).
fn cmp(path: &str, got: &Value, want: &Value, tol: f64, errs: &mut Vec<String>) {
    match (got, want) {
        (Value::Null, Value::Null) => {}
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if !(a == b || (a - b).abs() <= tol * b.abs().max(1.0)) {
                errs.push(format!("{path}: got {a}, want {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                errs.push(format!("{path}: length {} want {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                cmp(&format!("{path}[{i}]"), x, y, tol, errs);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                cmp(&format!("{path}.{k}"), a.get(k).unwrap_or(&Value::Null), y, tol, errs);
            }
            for (k, x) in a {
                if !b.contains_key(k) && !x.is_null() {
                    errs.push(format!("{path}.{k}: got {x}, not in the JS record"));
                }
            }
        }
        (a, b) if a == b => {}
        (a, b) => errs.push(format!("{path}: got {a}, want {b}")),
    }
}

fn surf_sig(sf: &cc_m3d::nurbs_surface::Surface) -> Value {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mut pts = Vec::new();
    for fu in [0.2, 0.5, 0.8] {
        for fv in [0.2, 0.5, 0.8] {
            pts.push(json!(s::point(sf, ua + (ub - ua) * fu, va + (vb - va) * fv)));
        }
    }
    let mut sum = 0.0;
    for r in &sf.cvs {
        for p in r {
            for x in p {
                sum += x;
            }
        }
    }
    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "nu": sf.cvs.len(), "nv": sf.cvs[0].len(), "rational": sf.w.is_some(), "cvSum": sum, "pts": pts })
}

fn opts_of(o: &Value) -> FitOpts {
    let mut f = FitOpts::default();
    let num = |k: &str, d: f64| o[k].as_f64().unwrap_or(d);
    let flag = |k: &str, d: bool| o[k].as_bool().unwrap_or(d);
    f.tol = num("tol", f.tol);
    f.min_share = num("minShare", f.min_share);
    f.cyl_share = num("cylShare", f.cyl_share);
    f.max_patches = num("maxPatches", f.max_patches as f64) as usize;
    f.angle = num("angle", f.angle);
    f.seed = num("seed", f.seed);
    f.cylinders = flag("cylinders", f.cylinders);
    f.spheres = flag("spheres", f.spheres);
    f.cones = flag("cones", f.cones);
    f.tori = flag("tori", f.tori);
    f.var_fillets = flag("varFillets", f.var_fillets);
    f.blends = flag("blends", f.blends);
    f.blend_max = num("blendMax", f.blend_max);
    f.freeform = flag("freeform", f.freeform);
    f.max_triangles = num("maxTriangles", f.max_triangles);
    f
}

fn patch_json(p: &Patch) -> Value {
    let trim = p.trim.as_ref().map(|t| {
        let outer_sum: f64 = t.outer.as_ref().map_or(0.0, |o| o.iter().map(|q| q[0] + q[1]).sum());
        json!({ "outer": t.outer.as_ref().map(|o| o.len()), "holes": t.holes.iter().map(|h| h.len()).collect::<Vec<_>>(), "outerSum": t.outer.as_ref().map(|_| outer_sum), "area": cc_m3d::nurbs_trim::uv_area(Some(t), None) })
    });
    let blend = p
        .blend
        .as_ref()
        .map(|b| json!({ "radius": b.radius, "between": b.between, "tangent": b.tangent, "major": b.major, "from": b.from, "to": b.to }));
    json!({
        "kind": p.kind, "name": p.name, "tris": p.tris, "area": p.area, "note": p.note, "model": p.model,
        "stats": { "n": p.stats.n, "rms": p.stats.rms, "max": p.stats.max, "p95": p.stats.p95, "within": p.stats.within, "tol": p.stats.tol },
        "blend": blend, "fromBlendPass": p.from_blend_pass, "trim": trim, "surface": surf_sig(&p.surface),
    })
}

fn report_json(r: &Report) -> Value {
    let map_sum: f64 = r.map.iter().map(|x| f64::from(*x)).sum();
    json!({
        "tol": r.tol, "triangles": r.triangles, "vertices": r.vertices, "area": r.area, "size": r.size, "patches": r.patches,
        "covered": r.covered, "ignored": r.ignored, "ignoredTris": r.ignored_tris, "rms": r.rms, "max": r.max, "within": r.within,
        "samples": r.samples, "unfitted": r.unfitted, "seed": r.seed,
        "fillets": r.fillets.iter().map(|f| json!({ "name": f.name, "kind": f.kind, "radius": f.radius, "between": f.between, "rms": f.rms, "max": f.max,
            "major": f.major, "from": f.from, "to": f.to, "rMin": f.r_min, "rMax": f.r_max })).collect::<Vec<_>>(),
        "mapLen": r.map.len(), "mapSum": map_sum,
    })
}

#[test]
fn fit_matches_the_js() {
    let o = oracle();
    let mut errs: Vec<String> = Vec::new();
    let (mut n_ok, mut n_err) = (0, 0);
    let mut kinds: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for rec in list(&o["fits"]) {
        let name = rec["name"].as_str().unwrap_or("?").to_string();
        let pos: Vec<f64> = list(&rec["mesh"]["positions"]).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        let idx: Vec<usize> = list(&rec["mesh"]["indices"]).iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect();
        let got = fit(&Mesh { positions: &pos, indices: &idx }, &opts_of(&rec["opts"]));
        match (got, rec.get("ok").filter(|x| !x.is_null())) {
            (Ok(r), Some(want)) => {
                n_ok += 1;
                let patches: Vec<Value> = r.patches.iter().map(patch_json).collect();
                for p in &r.patches {
                    kinds.insert(p.kind.clone());
                }
                let unf: Vec<Value> = r.unfitted.iter().map(|u| json!({ "tris": u.tris, "area": u.area, "reason": u.reason })).collect();
                let mut e: Vec<String> = Vec::new();
                cmp("patches", &Value::Array(patches), &want["patches"], 1e-9, &mut e);
                cmp("unfitted", &Value::Array(unf), &want["unfitted"], 1e-9, &mut e);
                let mut wr = want["report"].clone();
                if let Some(m) = wr.as_object_mut() {
                    m.remove("direction");
                    let ms = m.remove("mapSum");
                    let mut e2 = Vec::new();
                    let got_sum = report_json(&r.report)["mapSum"].clone();
                    cmp("report.mapSum", &got_sum, &ms.unwrap_or(Value::Null), 1e-6, &mut e2);
                    e.extend(e2);
                    let mut gr = report_json(&r.report);
                    if let Some(g) = gr.as_object_mut() {
                        g.remove("mapSum");
                    }
                    cmp("report", &gr, &wr, 1e-9, &mut e);
                }
                for x in e.into_iter().take(6) {
                    errs.push(format!("{name}: {x}"));
                }
            }
            (Err(f), None) => {
                n_err += 1;
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
                for (k, v) in &f.vars {
                    if let (cc_m3d::nurbs_trim::FailVar::Num(x), Some(w)) = (v, rec["vars"].get(*k)) {
                        if w.as_f64() != Some(*x) {
                            errs.push(format!("{name}: var {k} {x} want {w}"));
                        }
                    }
                }
            }
            (Ok(_), None) => errs.push(format!("{name}: fitted, JS refused {}", rec["err"])),
            (Err(f), Some(_)) => errs.push(format!("{name}: refused {} but JS fitted", f.code)),
        }
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
    assert!(n_ok >= 20 && n_err >= 5, "{n_ok} fits, {n_err} refusals");
    for k in ["plane", "cylinder", "sphere", "cone", "torus", "freeform", "varfillet"] {
        assert!(kinds.contains(k), "no {k} face in the oracle");
    }
}

#[test]
fn fit_points_matches_the_js() {
    let o = oracle();
    let mut errs: Vec<String> = Vec::new();
    for rec in list(&o["points"]) {
        let name = rec["name"].as_str().unwrap_or("?").to_string();
        let pts: Vec<f64> = list(&rec["points"]).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        let tol = rec["opts"]["tol"].as_f64().unwrap_or(0.2);
        let got = fit_points(&pts, rec["kind"].as_str().unwrap_or(""), tol);
        match (got, rec.get("ok").filter(|x| !x.is_null())) {
            (Ok(r), Some(want)) => {
                let model = match &r.model {
                    Model::Plane { o, n, e1, e2 } => json!({ "kind": "plane", "o": o, "n": n, "e1": e1, "e2": e2 }),
                    Model::Cyl { a, c, r } => json!({ "kind": "cylinder", "a": a, "c": c, "r": r }),
                    Model::Sph { c, r } => json!({ "kind": "sphere", "c": c, "r": r }),
                    _ => Value::Null,
                };
                let g = json!({ "kind": r.kind, "name": r.name, "size": r.size, "model": model,
                    "stats": { "n": r.stats.n, "used": r.stats.used, "rms": r.stats.rms, "max": r.stats.max, "within": r.stats.within, "tol": r.stats.tol },
                    "surface": surf_sig(&r.surface) });
                let mut e = Vec::new();
                cmp(&name, &g, want, 1e-9, &mut e);
                errs.extend(e.into_iter().take(6));
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
            }
            (Ok(_), None) => errs.push(format!("{name}: fitted, JS refused {}", rec["err"])),
            (Err(f), Some(_)) => errs.push(format!("{name}: refused {} but JS fitted", f.code)),
        }
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
}

#[test]
fn the_generator_and_eigen_match_the_js_sequence() {
    // rng(seed) of reverse.js, first four draws (node: see the comment at the top; seeds 1, 7, 0, 2^32+1 and -3)
    let want: [(f64, [f64; 4]); 5] = [
        (1.0, [0.6270739405881613, 0.002735721180215478, 0.5274470399599522, 0.9810509674716741]),
        (7.0, [0.011704753153026104, 0.06195825757458806, 0.97690763277933, 0.6990287057124078]),
        (0.0, [0.6270739405881613, 0.002735721180215478, 0.5274470399599522, 0.9810509674716741]),
        (4294967297.0, [0.6270739405881613, 0.002735721180215478, 0.5274470399599522, 0.9810509674716741]),
        (-3.0, [0.5127934608608484, 0.46524663479067385, 0.09994429117068648, 0.44028591737151146]),
    ];
    for (seed, vals) in want {
        let mut r = Rng::new(seed);
        for w in vals {
            assert!((r.next() - w).abs() < 1e-15, "seed {seed}");
        }
    }
    let (vals, vecs) = eigen3(&[[2.0, 0.0, 0.0], [0.0, 3.0, 4.0], [0.0, 4.0, 9.0]]);
    assert!((vals[0] - 1.0).abs() < 1e-12 && (vals[1] - 2.0).abs() < 1e-12 && (vals[2] - 11.0).abs() < 1e-12);
    assert!((vecs[1][0].abs() - 1.0).abs() < 1e-12);
}
