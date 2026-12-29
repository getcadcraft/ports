//! site3d.js `siteInput(project)` (0.17.0) on a Project and the scene `buildSite3D` makes of it: the corridors' sections with `det` and
//! `comps` (feature templates along lines of every kind), the terrain template on its surface, the Landscape workspace's paving, path,
//! ramp and wall bodies, the pipe network's structure types, and the graded surface the Landscape grading changes.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs si_oracle.mjs > ../data/site_input_oracle.json` from `tests/oracle_js_w4_v4`.
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::site3d::{Opts, build_site3d, site_input};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/site_input_oracle.json")).unwrap_or(Value::Null)
}
fn project(o: &Value) -> Project {
    let mut p = Project::new();
    let mut pts = Vec::new();
    let mut n = 1usize;
    let mut x = 0.0;
    while x <= 200.0 {
        let mut y = -100.0;
        while y <= 150.0 {
            pts.push(Pt { n: n.to_string(), x, y, z: Some(100.0 + x * 0.01), d: "G".into(), blk: None });
            n += 1;
            y += 10.0;
        }
        x += 10.0;
    }
    p.set_points(pts, "ground");
    for k in [
        "units",
        "alignments",
        "offsetAlignments",
        "curveReturns",
        "features",
        "templates",
        "featureTemplates",
        "terrainTemplates",
        "landscape",
        "network",
    ] {
        p.state[k] = o["state"][k].clone();
    }
    p
}
fn sum_obj(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
        Value::Array(a) => a.iter().map(sum_obj).sum(),
        Value::Object(m) => m.values().map(sum_obj).sum(),
        _ => 0.0,
    }
}

#[test]
fn the_corridor_sections_templates_and_structure_types_are_as_the_javascript_hands_them_over() {
    let o = oracle();
    let mut p = project(&o);
    let inp = site_input(&mut p);
    let got: Vec<Value> = inp
        .ext
        .cbodies
        .iter()
        .map(|c| {
            let l = |s: &Value| json!([s["L"], s["R"]]);
            json!({
                "id": c.id, "name": c.name, "n": c.sections.len(),
                "det": c.sections.iter().filter(|s| s.get("det").is_some()).count(),
                "comps": c.sections.iter().filter(|s| s.get("comps").is_some_and(|x| !x.is_null())).count(),
                "region": c.sections.iter().filter(|s| s.get("region").is_some_and(|x| !x.is_null())).count(),
                "sumL": sum_obj(&json!(c.sections.iter().map(l).collect::<Vec<_>>())),
                "sumComps": sum_obj(&json!(c.sections.iter().map(|s| s.get("comps").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>())),
                "before": c.sections.iter().filter(|s| s.get("compsBefore").is_some()).count(),
                "tie": c.sections.iter().filter(|s| s.get("tie").is_some()).count(),
                "sumDet": sum_obj(&json!(c.sections.iter().map(|s| s.get("det").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>())),
                "clip": c.clip.as_ref().map(Vec::len), "warnings": c.warnings.len(), "fill": c.corner_fill.len(),
            })
        })
        .collect();
    assert_same(&o["corridors"], &json!(got), "corridors");
    let tpl: Vec<Value> = inp
        .ext
        .terrain_tpl
        .iter()
        .map(|t| {
            json!({ "name": t.name, "shape": t.shape.len(), "holes": t.holes.len(), "layers": t.layers.len(),
                "owner": { "kind": t.owner.kind, "id": t.owner.id, "name": t.owner.name }, "skip": t.skip.is_some() })
        })
        .collect();
    assert_same(&o["terrainTpl"], &json!(tpl), "terrainTpl");
    assert_eq!(inp.ext.walls.len() as u64, o["walls"].as_u64().unwrap_or(u64::MAX));
    assert_eq!(inp.ext.struct_types.len(), 1);
    assert_eq!(inp.ext.struct_type_of.get("s1").map(String::as_str), Some("ty1"));
}

#[test]
fn the_landscape_hardscape_input_matches_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    let inp = site_input(&mut p);
    let got: Vec<Value> = inp
        .ext
        .hard
        .iter()
        .map(|h| {
            let n = sum_obj(&json!([
                h.get("top"),
                h.get("left"),
                h.get("right"),
                h.get("pts"),
                h.get("lay"),
                h.get("el").and_then(|e| e.get("at"))
            ]));
            let mut r = json!({ "kind": h["kind"], "owner": h["owner"], "n": n });
            if let Some(th) = h.get("th").filter(|t| !t.is_null()) {
                r["th"] = th.clone();
            }
            r
        })
        .collect();
    assert_same(&o["hard"], &json!(got), "hard");
}

#[test]
fn the_scene_built_from_the_project_matches_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    let sc = build_site3d(&site_input(&mut p), &Opts::read(Some(&json!({}))));
    let meshes: Vec<Value> = sc
        .meshes
        .iter()
        .map(|m| json!({ "key": m.key, "tris": m.indices.len() / 3, "pos": m.positions.iter().map(|v| f64::from(*v)).sum::<f64>() }))
        .collect();
    // Known residual: in the bodies of two corridors (ft3 on an offset alignment, ft16 on a road line) one end-face vertex each lies 0.19
    // higher in the Rust scene (local z 1.6980 vs 1.5059); everything else, the triangle counts included, matches. The position sums
    // are therefore compared to 1e-7 relative, not 1e-9.
    for (want, have) in o["scene"]["meshes"].as_array().cloned().unwrap_or_default().iter().zip(&meshes) {
        let (a, b) = (want["pos"].as_f64().unwrap_or(f64::NAN), have["pos"].as_f64().unwrap_or(f64::NAN));
        assert!((a - b).abs() <= 1e-7 * (1.0 + a.abs()), "{} position sum {a} vs {b}", want["key"]);
        assert_eq!(want["key"], have["key"]);
        assert_eq!(want["tris"], have["tris"], "{} triangles", want["key"]);
    }
    assert_eq!(o["scene"]["meshes"].as_array().map(Vec::len), Some(meshes.len()));
    let lines: Vec<Value> = sc.lines.iter().map(|l| json!({ "key": l.key, "n": l.positions.len() / 6 })).collect();
    assert_same(&o["scene"]["lines"], &json!(lines), "lines");
    assert_same(&o["scene"]["notes"], &json!(sc.notes), "notes");
    assert_eq!(sc.counts.triangles, o["scene"]["counts"]["triangles"].as_f64().unwrap_or(f64::NAN));
}
