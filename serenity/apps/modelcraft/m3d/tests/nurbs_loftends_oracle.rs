//! JS-oracle test for `cc_m3d::nurbs_loftends` (nurbs/loftends.js of the 0.17.0 tree, run under Node): lofts through 2-4 sections
//! with the end conditions free / normal / direction / tangent / curvature / G3 / field (with and without `bend`), strengths,
//! given parameters, point sections (sharp and rounded tips, fullness, refusals) and every refusal. Expected values are Node output
//! (`data/nurbs_loftends_oracle.json`), made with
//!   node oracle_loftends.mjs > tests/data/nurbs_loftends_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use std::collections::HashMap;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_json::{curve_json, surface_json};
use cc_m3d::nurbs_loftends::*;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_loftends_oracle.json");

fn field_z(_: [f64; 3], _: [f64; 3]) -> [f64; 3] {
    [0.0, 0.0, 1.0]
}
fn field_diag(_: [f64; 3], _: [f64; 3]) -> [f64; 3] {
    [0.3, 0.2, 1.0]
}
fn bend(p: [f64; 3], _: [f64; 3], d: [f64; 3]) -> [f64; 3] {
    [d[0] * 0.5, d[1] * 0.5, d[2] * 0.5 + 0.1 * p[0]]
}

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
fn xyz(p: &Option<[f64; 3]>) -> Value {
    p.map_or(Value::Null, |p| json!([p[0], p[1], p[2]]))
}
fn end_json(r: &EndReport) -> Value {
    match r {
        EndReport::Free => json!({ "kind": "free" }),
        EndReport::Round { fullness, axis } => json!({ "kind": "round", "fullness": fullness, "axis": xyz(axis) }),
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
    field: Option<String>,
    speed: f64,
    bendf: bool,
}

fn spec_of(v: &Value) -> Option<Spec> {
    if v.is_null() {
        return None;
    }
    Some(Spec {
        kind: v["kind"].as_str().map(str::to_string),
        strength: match &v["strength"] {
            Value::Null => None,
            Value::String(_) => Some(f64::NAN),
            x => Some(num(x)),
        },
        dir: if v["dir"].is_null() { None } else { Some(p3(&v["dir"])) },
        surf: v["surf"].as_str().map(str::to_string),
        edge: v["edge"].as_str().map(str::to_string),
        field: v["field"].as_str().map(str::to_string),
        speed: if v["speed"].is_null() { f64::NAN } else { num(&v["speed"]) },
        bendf: v["bendf"].is_string(),
    })
}

fn end_spec<'a>(s: &'a Spec, surfs: &'a HashMap<String, Surface>) -> EndSpec<'a> {
    let at: Option<&dyn Fn([f64; 3], [f64; 3]) -> [f64; 3]> = match s.field.as_deref() {
        Some("z") => Some(&field_z),
        Some("diag") => Some(&field_diag),
        _ => None,
    };
    let bd: Option<&dyn Fn([f64; 3], [f64; 3], [f64; 3]) -> [f64; 3]> = if s.bendf { Some(&bend) } else { None };
    EndSpec {
        kind: s.kind.as_deref(),
        strength: s.strength,
        dir: s.dir,
        surface: s.surf.as_ref().and_then(|n| surfs.get(n)),
        edge: s.edge.as_deref(),
        at,
        speed: s.speed,
        bend: bd,
    }
}

#[test]
fn lofts_with_end_conditions_like_js() {
    let w = parse(ORACLE);
    let curves: HashMap<String, Curve> =
        w["curves"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), curve(v))).collect()).unwrap_or_default();
    let surfs: HashMap<String, Surface> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    let cases = list(&w["cases"]);
    assert!(cases.len() >= 50);
    let mut oks = 0;
    for (n, c) in cases.iter().enumerate() {
        let secs: Vec<Section> = list(&c["secs"])
            .iter()
            .map(|s| match s.as_str() {
                Some(name) => Section::Curve(curves[name].clone()),
                None => Section::Point {
                    point: p3(&s["point"]),
                    tip: s["tip"].as_str().unwrap_or("sharp").to_string(),
                    fullness: if s.get("fullness").is_none() {
                        1.0
                    } else if s["fullness"].is_null() {
                        1.0
                    } else {
                        num(&s["fullness"])
                    },
                },
            })
            .collect();
        let (sa, sb) = (spec_of(&c["start"]), spec_of(&c["end"]));
        let o = &c["opts"];
        let params: Option<Vec<f64>> = o.get("params").map(|p| list(p).iter().map(num).collect());
        let d1: Option<Vec<[f64; 4]>> =
            o.get("d1").map(|r| list(r).iter().map(|x| [num(&x[0]), num(&x[1]), num(&x[2]), num(&x[3])]).collect());
        let opts = LoftEndsOpts {
            start: sa.as_ref().map(|s| end_spec(s, &surfs)),
            end: sb.as_ref().map(|s| end_spec(s, &surfs)),
            degree: o["degree"].as_u64().map_or(3, |d| d as usize),
            params: params.as_deref(),
            d1: d1.as_deref(),
            ..LoftEndsOpts::default()
        };
        let got = match loft_ends(&secs, &opts) {
            Ok(r) => {
                oks += 1;
                json!({ "ok": { "surface": surface_json(&r.surface),
                    "report": { "exact": true, "params": r.params, "start": end_json(&r.start), "end": end_json(&r.end) } } })
            }
            Err(f) => json!({ "err": f.code, "vars": vars_json(&f) }),
        };
        same(&format!("case {n} {}", c["secs"]), &got, &c["r"]);
    }
    assert!(oks >= 30, "{oks}");
    let _ = curve_json;
}
