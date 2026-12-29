//! JS-oracle test for `cc_m3d::nurbs_loftcenter` (nurbs/loftcenter.js of the 0.17.0 tree, run under Node): lofts along a straight,
//! circular, spline and joined centerline (section counts 2-4, degrees 2-5, tolerances, section limits, ovals, open outlines, seams
//! far apart, reversed order), point ends (sharp and rounded), end conditions that the copies make by themselves and ones that
//! need the end solver, and every refusal. Expected values are Node output (`data/nurbs_loftcenter_oracle.json`), made with
//!   node oracle_loftcenter.mjs > tests/data/nurbs_loftcenter_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use std::collections::HashMap;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_json::surface_json;
use cc_m3d::nurbs_loftcenter::*;
use cc_m3d::nurbs_loftends::{EndReport, EndSpec, Section};
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_loftcenter_oracle.json");

fn vars_json(f: &Fail) -> Value {
    let mut m = Map::new();
    for (k, v) in &f.vars {
        m.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(x) => json!(x),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    Value::Object(m)
}
fn end_json(r: &EndReport) -> Value {
    match r {
        EndReport::Free => json!({ "kind": "free" }),
        EndReport::Round { fullness, axis } => {
            json!({ "kind": "round", "fullness": fullness, "axis": axis.map_or(Value::Null, |p| json!([p[0], p[1], p[2]])) })
        }
        EndReport::Cond { kind, strength, info, meet } => {
            let mut o = json!({ "kind": kind, "strength": strength });
            if let Some(d) = info.dir {
                o["dir"] = json!([d[0], d[1], d[2]]);
            }
            if let Some(m) = meet {
                o["gap"] = json!(m.gap);
                o["angle"] = json!(m.angle);
                o["dk"] = json!(m.dk);
                o["rel"] = json!(m.rel);
                o["measured"] = json!(m.measured);
                o["dk3"] = json!(m.dk3);
                o["rel3"] = json!(m.rel3);
                o["level"] = json!(m.level);
            }
            o
        }
    }
}

struct Spec {
    kind: Option<String>,
    strength: Option<f64>,
    dir: Option<[f64; 3]>,
    surf: Option<String>,
    edge: Option<String>,
}

/// A big surface as the JS oracle summarises it: sizes, knots, the sum and the weighted sum of all coordinates, the first and last six.
fn summarise(sf: &Surface) -> Value {
    let mut flat: Vec<f64> = Vec::new();
    let mut ws = 0.0;
    for (i, row) in sf.cvs.iter().enumerate() {
        for (j, p) in row.iter().enumerate() {
            flat.extend_from_slice(p);
            if let Some(w) = &sf.w {
                ws += w[i][j];
            }
        }
    }
    let (mut sum, mut wsum) = (0.0, 0.0);
    for (i, x) in flat.iter().enumerate() {
        sum += x;
        wsum += x * ((i % 97) + 1) as f64;
    }
    json!({ "summary": true, "degU": sf.deg_u, "degV": sf.deg_v, "knotsU": sf.knots_u, "knotsV": sf.knots_v, "rows": sf.cvs.len(), "cols": sf.cvs[0].len(),
        "sum": sum, "wsum": wsum, "first": flat[..6], "last": flat[flat.len() - 6..], "wsumW": if sf.w.is_some() { json!(ws) } else { Value::Null } })
}
fn surf_out(sf: &Surface) -> Value {
    if sf.cvs.len() * sf.cvs[0].len() > 400 { summarise(sf) } else { surface_json(sf) }
}
fn spec_of(v: &Value) -> Option<Spec> {
    if v.is_null() {
        return None;
    }
    Some(Spec {
        kind: v["kind"].as_str().map(str::to_string),
        strength: if v["strength"].is_null() { None } else { Some(num(&v["strength"])) },
        dir: if v["dir"].is_null() { None } else { Some(p3(&v["dir"])) },
        surf: v["surf"].as_str().map(str::to_string),
        edge: v["edge"].as_str().map(str::to_string),
    })
}

fn end_spec<'a>(s: &'a Spec, surfs: &'a HashMap<String, Surface>) -> EndSpec<'a> {
    EndSpec {
        kind: s.kind.as_deref(),
        strength: s.strength,
        dir: s.dir,
        surface: s.surf.as_ref().and_then(|n| surfs.get(n)),
        edge: s.edge.as_deref(),
        ..EndSpec::default()
    }
}

#[test]
fn lofts_along_a_centerline_like_js() {
    let w = parse(ORACLE);
    let curves: HashMap<String, Curve> =
        w["curves"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), curve(v))).collect()).unwrap_or_default();
    let surfs: HashMap<String, Surface> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    let cases = list(&w["cases"]);
    assert!(cases.len() >= 45);
    let mut oks = 0;
    for (n, c) in cases.iter().enumerate() {
        let cl = &curves[c["cl"].as_str().unwrap_or("")];
        let secs: Vec<Section> = list(&c["secs"])
            .iter()
            .map(|s| {
                if s.get("point").is_some() {
                    Section::Point {
                        point: p3(&s["point"]),
                        tip: s["tip"].as_str().unwrap_or("sharp").to_string(),
                        fullness: if s["fullness"].is_null() { 1.0 } else { num(&s["fullness"]) },
                    }
                } else {
                    Section::Curve(curve(s))
                }
            })
            .collect();
        let o = &c["opts"];
        let (sa, sb) = (spec_of(&o["start"]), spec_of(&o["end"]));
        let opts = LoftCenterOpts {
            start: sa.as_ref().map(|s| end_spec(s, &surfs)),
            end: sb.as_ref().map(|s| end_spec(s, &surfs)),
            degree: o["degree"].as_u64().map_or(3, |d| d as usize),
            tol: if o["tol"].is_null() { 0.01 } else { num(&o["tol"]) },
            max_sections: o["maxSections"].as_u64().map_or(256, |d| d as usize),
        };
        let got = match loft_center(&secs, cl, &opts) {
            Ok(r) => {
                oks += 1;
                let rp = &r.report;
                json!({ "ok": { "surface": surf_out(&r.surface), "report": { "exact": false, "deviation": rp.deviation, "sections": rp.sections,
                    "copies": rp.copies, "reversed": rp.reversed, "params": rp.params, "tol": rp.tol, "start": end_json(&rp.start), "end": end_json(&rp.end) } } })
            }
            Err(f) => json!({ "err": f.code, "vars": vars_json(&f) }),
        };
        same(&format!("case {n} on {}", c["cl"]), &got, &c["r"]);
    }
    assert!(oks >= 30, "{oks}");
}
