//! JS-oracle test for `cc_m3d::nurbs_project` (nurbs/project.js of the 0.17.0 tree, run under Node): ray hits (open and closed surfaces,
//! poles, trims, Newton from a start), `project_curve` and `pull_curve` on planar, free-form, cylindrical and spherical patches with
//! lines, circles and splines (both senses, holes, silhouettes, curves missing the surface), the extents `whole` and `beyond`, `carried_on`,
//! and the refusals. Expected values are Node output (`data/nurbs_project_oracle.json`), made with
//!   node oracle_project.mjs > tests/data/nurbs_project_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use std::collections::HashMap;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_json::{curve_json, surface_json};
use cc_m3d::nurbs_project::*;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::{Fail, FailVar, Trim};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_project_oracle.json");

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
fn trim_of(v: &Value) -> Option<Trim> {
    if v.is_null() {
        return None;
    }
    let lp = |l: &Value| -> Vec<[f64; 2]> { list(l).iter().map(|p| [num(&p[0]), num(&p[1])]).collect() };
    Some(Trim { outer: if v["outer"].is_null() { None } else { Some(lp(&v["outer"])) }, holes: list(&v["holes"]).iter().map(lp).collect() })
}
fn err(f: &Fail) -> Value {
    json!({ "err": f.code, "vars": vars_json(f) })
}
fn traced_json(r: &Traced) -> Value {
    let pieces: Vec<Value> = r
        .pieces
        .iter()
        .map(|p| json!({ "curve": curve_json(&p.curve), "uv": p.uv, "deviation": p.deviation, "closed": p.closed, "points": p.points }))
        .collect();
    let mut m = Map::new();
    m.insert("pieces".into(), json!(pieces));
    m.insert("silhouette".into(), json!(r.silhouette));
    m.insert("samples".into(), json!(r.samples));
    if let Some(o) = r.off {
        m.insert("off".into(), json!(o));
    }
    if let Some(e) = &r.extent {
        m.insert("extent".into(), json!(e));
        m.insert("borders".into(), json!(r.borders));
    }
    json!({ "ok": Value::Object(m) })
}

#[test]
fn ray_hits_match_js() {
    let w = parse(ORACLE);
    let surfs: HashMap<String, Surface> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    let rays = list(&w["rays"]);
    assert!(rays.len() >= 10);
    for (n, c) in rays.iter().enumerate() {
        let sf = &surfs[c["s"].as_str().unwrap_or("")];
        let trim = trim_of(&w["trims"][c["trim"].as_str().unwrap_or("none")]);
        let uv0 = if c["uv0"].is_null() { None } else { Some([num(&c["uv0"][0]), num(&c["uv0"][1])]) };
        let got = match ray_hit(sf, p3(&c["origin"]), p3(&c["dir"]), uv0, trim.as_ref(), None) {
            Ok(h) => {
                json!({ "ok": h.iter().map(|h| json!({ "u": h.u, "v": h.v, "t": h.t, "point": h.point, "normal": h.normal })).collect::<Vec<_>>() })
            }
            Err(f) => err(&f),
        };
        same(&format!("ray {n}"), &got, &c["r"]);
    }
}

#[test]
fn projected_and_pulled_curves_match_js() {
    let w = parse(ORACLE);
    let surfs: HashMap<String, Surface> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    let curves: HashMap<String, Curve> =
        w["curves"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), curve(v))).collect()).unwrap_or_default();
    let cases = list(&w["cases"]);
    assert!(cases.len() >= 45);
    let mut oks = 0;
    for (n, c) in cases.iter().enumerate() {
        let (sn, cn) = (c["s"].as_str().unwrap_or(""), c["c"].as_str().unwrap_or(""));
        let trim = trim_of(&w["trims"][c["trim"].as_str().unwrap_or("none")]);
        let o = &c["o"];
        let mut opts = ProjectOpts::default();
        if !o["dir"].is_null() {
            opts.dir = p3(&o["dir"]);
        }
        if !o["tol"].is_null() {
            opts.tol = num(&o["tol"]);
        }
        if let Some(b) = o["both"].as_bool() {
            opts.both = b;
        }
        if let Some(e) = o["extent"].as_str() {
            opts.extent = e.to_string();
        }
        if !o["reach"].is_null() {
            opts.reach = num(&o["reach"]);
        }
        let r = if c["kind"] == "project" {
            project_curve(&curves[cn], &surfs[sn], trim.as_ref(), &opts)
        } else {
            pull_curve(&curves[cn], &surfs[sn], trim.as_ref(), &opts)
        };
        let got = match r {
            Ok(t) => {
                oks += 1;
                traced_json(&t)
            }
            Err(f) => err(&f),
        };
        same(&format!("case {n} {} {sn} {cn} {o}", c["kind"]), &got, &c["r"]);
    }
    assert!(oks >= 40, "{oks}");
}

#[test]
fn carried_on_copies_match_js() {
    let w = parse(ORACLE);
    let surfs: HashMap<String, Surface> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    for (n, c) in list(&w["carried"]).iter().enumerate() {
        let got = match carried_on(&surfs[c["s"].as_str().unwrap_or("")], num(&c["reach"])) {
            Ok(r) => json!({ "ok": { "surface": surface_json(&r.surface), "box": r.box_, "borders": r.borders } }),
            Err(f) => err(&f),
        };
        same(&format!("carried {n}"), &got, &c["r"]);
    }
}
