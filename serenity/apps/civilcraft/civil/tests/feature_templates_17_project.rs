//! feature-templates.js (0.17.0) `installFeatureTemplates` (refPoints, ftApplied, featureTemplateRig, featureTemplateLines) and
//! feature-groups.js `groupBuilt` with a feature template and an intersection grading, against the modules run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs ft_oracle.mjs > ../data/feature_templates_17_project_oracle.json` from
//! `tests/oracle_js_w4_v4` (templates on a feature line, an alignment, an offset alignment and a curve return; no end, every, keys, point
//! controls with sources; refusals; a group with templates; an intersection grading; a boxed group).
mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::js::jnum;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/feature_templates_17_project_oracle.json")).unwrap_or(Value::Null)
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
    for k in ["units", "alignments", "offsetAlignments", "curveReturns", "features", "templates", "featureTemplates", "featureGroups"] {
        p.state[k] = o["state"][k].clone();
    }
    p
}
fn sum_pts(pts: &[P3], keep: usize) -> Value {
    let s: f64 = pts.iter().map(|q| q.x * 1.3 + q.y * 0.7 + if q.z.is_nan() { 0.0 } else { q.z } * 2.1).sum();
    let j = |q: &P3| json!({ "x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z) });
    json!({ "n": pts.len(), "first": pts.iter().take(keep).map(j).collect::<Vec<_>>(), "last": pts.iter().skip(pts.len().saturating_sub(keep)).map(j).collect::<Vec<_>>(), "sum": s })
}
fn sum_values(v: &Value) -> Value {
    let pts = cc_civil::geo::read_p3s(Some(v));
    sum_pts(&pts, 2)
}

fn unstub(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.shift_remove("v"); // the JS points of a feature line carry the vertex kind `v`; the Rust ones are plain x, y, z
            if m.get("tpl") == Some(&Value::Null) {
                m.insert("tpl".into(), json!("_stub"));
            }
            if m.get("end").is_some_and(|e| e.as_object().is_some_and(|o| o.is_empty())) {
                m.insert("end".into(), json!({ "tpl": "_stub" }));
            }
            m.values_mut().for_each(unstub);
        }
        Value::Array(a) => {
            if let Some(Value::Null) = a.get(1).filter(|_| a.len() == 2 && a.iter().all(|x| x.is_string() || x.is_null())) {
                a[1] = json!("_stub");
            }
            a.iter_mut().for_each(unstub);
        }
        _ => {}
    }
}

#[test]
fn rigs_ref_points_and_lines_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    let applied: Vec<String> = p.ft_applied().iter().filter_map(|x| x["id"].as_str().map(str::to_string)).collect();
    assert_same(&o["applied"], &json!(applied), "applied");
    let fts: Vec<Value> = p.state["featureTemplates"].as_array().cloned().unwrap_or_default();
    for (ft, want) in fts.iter().zip(o["rigs"].as_array().cloned().unwrap_or_default()) {
        let id = ft["id"].as_str().unwrap_or("");
        let r = p.feature_template_rig(ft);
        let got = match (&r.al, &r.prof, &r.asm) {
            (Some(al), Some(prof), Some(a)) if r.ok => {
                let ranges: Vec<Value> = a
                    .ranges
                    .iter()
                    .map(|q| {
                        let mut q = q.clone();
                        if let Some(l) = q.get("line").cloned() {
                            q["line"] = sum_values(&l);
                        }
                        q
                    })
                    .collect();
                let mut names: Vec<String> = a.templates.keys().cloned().collect();
                let tpl_id = ft["tpl"].as_str().unwrap_or("");
                // the JS Map keeps its insertion order: the template, then the stub
                names.sort_by_key(|n| n != tpl_id);
                json!({ "id": id, "ok": true, "problems": r.problems, "length": jnum(r.length), "alLen": jnum(al.length), "alStart": jnum(al.start),
                    "pvis": prof.pvis.len(), "profStart": jnum(prof.start), "profEnd": jnum(prof.end), "line": r.line,
                    "asm": { "cut": a.cut, "fill": a.fill, "step": a.step, "stationStep": a.station_step, "extraStations": a.extra_stations,
                        "from": a.from, "to": a.to, "regions": a.regions, "templates": names, "ranges": ranges, "lane": a.lane, "shoulder": a.shoulder } })
            }
            _ => json!({ "id": id, "ok": false, "problems": r.problems }),
        };
        // the JS stub template has a null id (its cleaner refuses `_stub`: the key is undefined, and absent from the JSON); the Rust one is keyed `_stub`
        let mut want = want.clone();
        unstub(&mut want);
        assert_same(&want, &got, &format!("rig {id}"));
    }
    for want in o["refPoints"].as_array().cloned().unwrap_or_default() {
        let id = want["id"].as_str().unwrap_or("");
        let got = sum_pts(&p.ref_points(id), 2);
        let mut w = want["pts"].clone();
        unstub(&mut w);
        assert_same(&w, &got, &format!("refPoints {id}"));
    }
    for (ft, want) in fts.iter().zip(o["lines"].as_array().cloned().unwrap_or_default()) {
        let id = ft["id"].as_str().unwrap_or("");
        let lines: Vec<Value> =
            p.feature_template_lines(ft).iter().map(|b| json!({ "name": b["name"], "pts": sum_values(&b["pts"]) })).collect();
        assert_same(&want["lines"], &Value::Array(lines), &format!("lines {id}"));
    }
    assert!(!p.feature_template_deps().is_empty());
}

#[test]
fn groups_with_templates_and_intersection_gradings_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    let groups: Vec<Value> = p.state["featureGroups"].as_array().cloned().unwrap_or_default();
    for (g, want) in groups.iter().zip(o["groups"].as_array().cloned().unwrap_or_default()) {
        let b = p.group_built(g);
        let got = json!({ "id": g["id"], "problems": b.problems, "notes": b.notes, "hasSurface": b.surface.is_some(), "stats": b.stats,
            "outer": b.outer.as_ref().map(|r| sum_pts(r, 2)), "holes": b.holes.len(), "counts": { "features": b.counts_features, "points": b.counts_points } });
        let mut want = want.clone();
        if let Some(m) = want.as_object_mut() {
            m.shift_remove("tris"); // the JS count of the mesh is not part of the Rust surface view
        }
        assert_same(&want, &got, &format!("group {}", g["id"]));
    }
}
