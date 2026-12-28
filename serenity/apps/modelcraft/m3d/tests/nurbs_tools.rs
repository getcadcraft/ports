//! JS-oracle tests for `cc_m3d::nurbs_tools` (the helpers of nurbs/tools.js of the 0.17.0 tree that stand on the surface,
//! curve, trim and fit modules): moving control points (all six directions, picked twice, a collapsed pole and a cone apex
//! that move together, a plane, a net with no direction, refusals), `poleFrame`, `surfaceBorder` (plain, trimmed, holes
//! on and off, a seam, a half turn, an apex), `roomToMatch`, `edgeTrimmed`, `farthest`, `loopArea` and the small helpers.
//! Expected values are the Node output (`data/nurbs_tools_oracle.json`; inputs in full), made with
//!   node oracle_tools.mjs > apps/modelcraft/m3d/tests/data/nurbs_tools_oracle.json
//! where the script imports a copy of `app/nurbs/tools.js` that differs from the original only in its import paths and
//! one added `export { ... }` line for the module-private helpers. Floats are compared to 1e-9 (relative to the value, at
//! least 1).

use std::sync::OnceLock;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_tools::*;
use cc_m3d::nurbs_trim::Trim;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_tools_oracle.json");

fn oracle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(ORACLE).unwrap_or(Value::Null))
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn surf(v: &Value) -> Surface {
    Surface {
        deg_u: v["degU"].as_u64().unwrap_or(0) as usize,
        deg_v: v["degV"].as_u64().unwrap_or(0) as usize,
        knots_u: list(&v["knotsU"]).iter().map(num).collect(),
        knots_v: list(&v["knotsV"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(|r| list(r).iter().map(p3).collect()).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(|r| list(r).iter().map(num).collect()).collect()),
    }
}
fn curve(v: &Value) -> Curve {
    Curve {
        deg: v["deg"].as_u64().unwrap_or(0) as usize,
        knots: list(&v["knots"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(p3).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(num).collect()),
    }
}
fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn trim_of(v: &Value) -> Option<Trim> {
    if v.is_null() {
        return None;
    }
    Some(Trim { outer: if v["outer"].is_null() { None } else { Some(lp(&v["outer"])) }, holes: list(&v["holes"]).iter().map(lp).collect() })
}
fn surf_json(s: &Surface) -> Value {
    json!({ "degU": s.deg_u, "degV": s.deg_v, "knotsU": s.knots_u, "knotsV": s.knots_v, "cvs": s.cvs, "w": s.w })
}
fn curve_json(c: &Curve) -> Value {
    json!({ "deg": c.deg, "knots": c.knots, "cvs": c.cvs, "w": c.w })
}

/// Recursive comparison (null and absent are the same; numbers to 1e-9, relative above 1).
fn cmp(path: &str, got: &Value, want: &Value, errs: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if !(a == b || (a - b).abs() <= 1e-9 * b.abs().max(1.0)) {
                errs.push(format!("{path}: got {a}, want {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                errs.push(format!("{path}: length {} want {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                cmp(&format!("{path}[{i}]"), x, y, errs);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                cmp(&format!("{path}.{k}"), a.get(k).unwrap_or(&Value::Null), y, errs);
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

fn poles_of(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}

#[test]
fn move_poles_and_frames_match_the_js() {
    let o = oracle();
    let mut errs = Vec::new();
    for rec in list(&o["poles"]) {
        let name = rec["name"].as_str().unwrap_or("?");
        let s = surf(&rec["s"]);
        let got = move_poles(&s, &poles_of(&rec["poles"]), rec["dir"].as_str().unwrap_or(""), num(&rec["dist"]));
        match (got, rec.get("ok")) {
            (Ok((sf, rep)), Some(want)) => {
                cmp(&format!("{name}.surface"), &surf_json(&sf), &want["surface"], &mut errs);
                let g = json!({ "picked": rep.picked, "moved": rep.moved, "dir": rep.dir, "distance": rep.distance, "max": rep.max });
                cmp(&format!("{name}.report"), &g, &want["report"], &mut errs);
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
                if let Some(d) = rec["vars"].get("dir").and_then(|x| x.as_str()) {
                    if !f.vars.iter().any(|(k, v)| *k == "dir" && *v == cc_m3d::nurbs_trim::FailVar::Text(d.to_string())) {
                        errs.push(format!("{name}: dir variable {d} missing"));
                    }
                }
            }
            (Ok(_), None) => errs.push(format!("{name}: moved, JS refused {}", rec["err"])),
            (Err(f), Some(_)) => errs.push(format!("{name}: refused {} but JS moved", f.code)),
        }
    }
    for rec in list(&o["frames"]) {
        let name = rec["name"].as_str().unwrap_or("?");
        let s = surf(&rec["s"]);
        match (pole_frame(&s, &poles_of(&rec["poles"])), rec.get("ok")) {
            (Ok(f), Some(want)) => {
                cmp(&format!("{name}.frame"), &json!({ "origin": f.origin, "u": f.u, "v": f.v, "n": f.n }), want, &mut errs)
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: frame code {} want {}", f.code, rec["err"]));
                }
            }
            (a, b) => errs.push(format!("{name}: frame {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
}

#[test]
fn borders_room_and_trimmed_edges_match_the_js() {
    let o = oracle();
    let mut errs = Vec::new();
    for rec in list(&o["border"]) {
        let name = rec["name"].as_str().unwrap_or("?");
        let got =
            surface_border(&surf(&rec["s"]), trim_of(&rec["trim"]).as_ref(), num(&rec["tol"]), rec["holes"].as_bool().unwrap_or(false));
        match (got, rec.get("ok")) {
            (Ok(p), Some(want)) => {
                let g: Vec<Value> =
                    p.iter().map(|b| json!({ "kind": b.kind, "deviation": b.deviation, "curve": curve_json(&b.curve) })).collect();
                cmp(&format!("{name}.border"), &Value::Array(g), want, &mut errs);
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
            }
            (a, b) => errs.push(format!("{name}: border {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    for rec in list(&o["room"]) {
        let name = rec["name"].as_str().unwrap_or("?");
        match (room_to_match(&surf(&rec["s"]), num(&rec["level"])), rec.get("ok")) {
            (Ok(sf), Some(want)) => cmp(&format!("{name}.room"), &surf_json(&sf), want, &mut errs),
            (a, b) => errs.push(format!("{name}: room {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    for rec in list(&o["trimmed"]) {
        let name = rec["name"].as_str().unwrap_or("?");
        let got = edge_trimmed(&surf(&rec["s"]), trim_of(&rec["trim"]).as_ref(), rec["edge"].as_str().unwrap_or(""));
        match (got, rec.get("ok")) {
            (Ok(b), Some(want)) => {
                if want.as_bool() != Some(b) {
                    errs.push(format!("{name}: {b} want {want}"));
                }
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
            }
            (a, b) => errs.push(format!("{name}: trimmed {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
}

#[test]
fn farthest_and_the_small_helpers_match_the_js() {
    let o = oracle();
    let mut errs = Vec::new();
    for rec in list(&o["farthest"]) {
        let d = farthest(&curve(&rec["a"]), &curve(&rec["b"]));
        cmp(rec["n"].as_str().unwrap_or("?"), &json!(d), &rec["d"], &mut errs);
    }
    for rec in list(&o["small"]["clamped"]) {
        let g = clamped(rec["n"].as_u64().unwrap_or(0) as usize, rec["p"].as_u64().unwrap_or(0) as usize);
        cmp("clamped", &json!(g), &rec["U"], &mut errs);
    }
    for rec in list(&o["small"]["rank"]) {
        let r = rank_of(rec["w"].as_str().unwrap_or(""));
        let want = rec["r"].as_str().unwrap_or("");
        let got = if r.is_nan() { "NaN".to_string() } else { format!("{r}") };
        if got != want {
            errs.push(format!("rank {}: {got} want {want}", rec["w"]));
        }
    }
    for rec in list(&o["small"]["round"]) {
        cmp("round", &json!(round4(num(&rec["x"]))), &rec["r"], &mut errs);
    }
    for rec in list(&o["small"]["use"]) {
        let size = rec["size"].as_str();
        let (p, w) = (rec["points"].as_u64().unwrap_or(0) as usize, num(&rec["width"]));
        if rec["pts"].as_bool() != Some(use_pts(p, size)) || rec["wid"].as_bool() != Some(use_width(w, size)) {
            errs.push(format!("use {rec}"));
        }
    }
    let arc = curve(&o["farthest"][3]["a"]);
    for rec in list(&o["small"]["at"]) {
        cmp("at", &json!(at(&arc, num(&rec["f"]))), &rec["u"], &mut errs);
    }
    for rec in list(&o["small"]["loopArea"]) {
        cmp("loopArea", &json!(loop_area(&curve(&rec["c"]))), &rec["a"], &mut errs);
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
}

fn circ_of(v: &Value) -> Option<Circ> {
    if v.is_null() {
        return None;
    }
    Some(Circ { c: p3(&v["c"]), n: p3(&v["n"]), r: num(&v["r"]) })
}

#[test]
fn edge_curves_and_chains_match_the_js() {
    let o = oracle();
    let mut errs = Vec::new();
    for rec in list(&o["edges"]) {
        let name = rec["n"].as_str().unwrap_or("?");
        let e = &rec["e"];
        let edge = EdgeIn {
            kind: e["type"].as_str().unwrap_or("").to_string(),
            a: if e["a"].is_null() { [0.0; 3] } else { p3(&e["a"]) },
            at: if e["at"].is_null() { [0.0; 3] } else { p3(&e["at"]) },
            b: if e["b"].is_null() { [0.0; 3] } else { p3(&e["b"]) },
            circ: circ_of(&e["circ"]),
            closed: e["closed"].as_bool().unwrap_or(false),
            points: list(&e["points"]).iter().map(p3).collect(),
        };
        match (edge_curve_of(&edge, 0.01), rec.get("ok")) {
            (Ok(p), Some(want)) => {
                let g = json!({ "kind": p.kind, "radius": p.radius, "deviation": p.deviation, "curve": curve_json(&p.curve) });
                cmp(name, &g, want, &mut errs);
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
            }
            (a, b) => errs.push(format!("{name}: edge {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    for rec in list(&o["chains"]) {
        let name = format!("{} tol {}", rec["n"].as_str().unwrap_or("?"), rec["tol"]);
        let cs: Vec<Curve> = list(&rec["curves"]).iter().map(curve).collect();
        match (chain(&cs, num(&rec["tol"])), rec.get("ok")) {
            (Ok(runs), Some(want)) => {
                let g: Vec<Value> = runs.iter().map(|r| json!({ "members": r.members, "curve": curve_json(&r.curve) })).collect();
                cmp(&name, &Value::Array(g), want, &mut errs);
            }
            (Err(f), None) => {
                if rec["err"].as_str() != Some(f.code) {
                    errs.push(format!("{name}: code {} want {}", f.code, rec["err"]));
                }
            }
            (a, b) => errs.push(format!("{name}: chain {:?} vs {:?}", a.is_ok(), b.is_some())),
        }
    }
    assert!(errs.is_empty(), "{} failures:\n{}", errs.len(), errs.join("\n"));
}
