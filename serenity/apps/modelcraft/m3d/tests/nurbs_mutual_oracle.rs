//! JS-oracle test for `cc_m3d::nurbs_mutual` (nurbs/mutual.js of the 0.17.0 tree, run under Node): `trim_by_surface` (planes, a sloped
//! plane, a free-form patch, a sphere and a cylinder; one or both sides cut, earlier trims, a line carried straight on to the border,
//! picks off the surface, seams, tangent and coplanar refusals), `cut_along` and `cut_path` (open and closed paths, holes), and
//! `trim_sheets` (two sheets of two faces, one face each, short sheets, picks, join tolerances). Expected values are Node output
//! (`data/nurbs_mutual_oracle.json`), made with
//!   node oracle_mutual.mjs > tests/data/nurbs_mutual_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use std::collections::HashMap;

use cc_m3d::nurbs_json::curve_json;
use cc_m3d::nurbs_mutual::*;
use cc_m3d::nurbs_sheet::SheetItem;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::{Fail, FailVar, Trim};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_mutual_oracle.json");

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
fn err(f: &Fail) -> Value {
    json!({ "err": f.code, "vars": vars_json(f) })
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn trim_of(v: &Value) -> Option<Trim> {
    if v.is_null() {
        return None;
    }
    Some(Trim {
        outer: if v["outer"].is_null() { None } else { Some(pts(&v["outer"])) },
        holes: list(&v["holes"]).iter().map(pts).collect(),
    })
}
fn trim_json(t: &Option<Trim>) -> Value {
    match t {
        None => Value::Null,
        Some(t) => json!({ "outer": t.outer, "holes": t.holes }),
    }
}
fn uv(v: &Value) -> Option<[f64; 2]> {
    if v.is_null() { None } else { Some([num(&v[0]), num(&v[1])]) }
}
fn report_json(r: &Report) -> Value {
    json!({ "length": r.length, "dev": r.dev, "points": r.points, "carried": r.carried, "areaA": r.area_a, "areaB": r.area_b })
}
fn faces_json(f: &[FaceOut]) -> Value {
    Value::Array(
        f.iter()
            .map(|x| {
                let mut m = Map::new();
                m.insert("face".into(), json!(x.face));
                m.insert("trims".into(), Value::Array(x.trims.iter().map(trim_json).collect()));
                if x.same {
                    m.insert("same".into(), json!(true));
                }
                Value::Object(m)
            })
            .collect(),
    )
}
fn surfaces(w: &Value) -> HashMap<String, Surface> {
    w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default()
}
fn trims(w: &Value) -> HashMap<String, Option<Trim>> {
    w["trims"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), trim_of(v))).collect()).unwrap_or_default()
}

#[test]
fn trims_by_surface_match_js() {
    let w = parse(ORACLE);
    let (sf, tm) = (surfaces(&w), trims(&w));
    let cases = list(&w["trim"]);
    assert!(cases.len() >= 25);
    let mut oks = 0;
    for (n, c) in cases.iter().enumerate() {
        let (a, b) = (c["a"].as_str().unwrap_or(""), c["b"].as_str().unwrap_or(""));
        let o = &c["o"];
        let tol = if o["tol"].is_null() { 0.01 } else { num(&o["tol"]) };
        let got = match trim_by_surface(
            &sf[a],
            tm[c["ta"].as_str().unwrap_or("none")].as_ref(),
            &sf[b],
            tm[c["tb"].as_str().unwrap_or("none")].as_ref(),
            uv(&o["keepA"]),
            uv(&o["keepB"]),
            tol,
        ) {
            Ok(r) => {
                oks += 1;
                json!({ "ok": { "trimA": trim_json(&r.trim_a), "trimB": trim_json(&r.trim_b), "curve": curve_json(&r.curve), "closed": r.closed, "report": report_json(&r.report) } })
            }
            Err(f) => err(&f),
        };
        same(&format!("trim {n} {a} x {b}"), &got, &c["r"]);
    }
    assert!(oks >= 10, "{oks}");
}

#[test]
fn cuts_along_paths_match_js() {
    let w = parse(ORACLE);
    let (sf, tm) = (surfaces(&w), trims(&w));
    for (key, closed_key) in [("along", false), ("path", true)] {
        for (n, c) in list(&w[key]).iter().enumerate() {
            let s = &sf[c["s"].as_str().unwrap_or("")];
            let t = tm[c["t"].as_str().unwrap_or("none")].as_ref();
            let tol = if c["tol"].is_null() { 0.001 } else { num(&c["tol"]) };
            let path = pts(&c["path"]);
            let keep = uv(&c["keep"]).unwrap_or([f64::NAN, f64::NAN]);
            let r = if closed_key {
                cut_path(s, t, &path, c["closed"].as_bool().unwrap_or(false), keep, tol)
            } else {
                cut_along(s, t, &path, keep, tol)
            };
            let got = match r {
                Ok(t) => json!({ "ok": trim_json(&t) }),
                Err(f) => err(&f),
            };
            same(&format!("{key} {n}"), &got, &c["r"]);
        }
    }
}

#[test]
fn sheets_match_js() {
    let w = parse(ORACLE);
    let items: HashMap<String, Vec<SheetItem>> = w["sheetsOf"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, v)| {
                    let l = list(v)
                        .iter()
                        .map(|it| {
                            SheetItem::new(
                                surf(&it["surface"]),
                                trim_of(&it["trim"]),
                                it["name"].as_str().unwrap_or(""),
                                it["id"].as_str().unwrap_or(""),
                            )
                        })
                        .collect();
                    (k.clone(), l)
                })
                .collect()
        })
        .unwrap_or_default();
    let pick = |v: &Value| -> Option<Pick> {
        if v.is_null() { None } else { Some(Pick { face: v["face"].as_u64().unwrap_or(0) as usize, uv: uv(&v["uv"]) }) }
    };
    let cases = list(&w["sheets"]);
    assert!(cases.len() >= 14);
    let mut oks = 0;
    for (n, c) in cases.iter().enumerate() {
        let o = &c["o"];
        let g = |k: &str, d: f64| if o[k].is_null() { d } else { num(&o[k]) };
        let (pa, pb) = (pick(&c["pa"]), pick(&c["pb"]));
        let got = match trim_sheets(
            &items[c["a"].as_str().unwrap_or("")],
            &items[c["b"].as_str().unwrap_or("")],
            pa.as_ref(),
            pb.as_ref(),
            g("tol", 0.01),
            g("joinA", 0.0),
            g("joinB", 0.0),
        ) {
            Ok(r) => {
                oks += 1;
                json!({ "ok": { "a": faces_json(&r.a), "b": r.b.as_ref().map_or(Value::Null, |b| faces_json(b)), "curve": curve_json(&r.curve), "closed": r.closed, "report": report_json(&r.report) } })
            }
            Err(f) => err(&f),
        };
        same(&format!("sheets {n}"), &got, &c["r"]);
    }
    assert!(oks >= 8, "{oks}");
}
