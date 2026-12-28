//! JS-oracle test for `cc_m3d::nurbs_match` (nurbs/match.js of the 0.17.0 tree, run under Node): `match_curve` (G0-G2, rational
//! curves, refusals), `blend_curve` (G0-G4, one level per end, bulge), `target_frame`, `match_surface` (G0-G3, every edge, keep and
//! keepEnds, refinement, refusals) and `blend_surface` (G0-G2, bulge, section cap). Expected values are Node output
//! (`data/nurbs_match_oracle.json`), made with
//!   node oracle_match.mjs > tests/data/nurbs_match_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_continuity::{CurveJoin, Tol};
use cc_m3d::nurbs_json::{curve_json, surface_json};
use cc_m3d::nurbs_match::*;
use cc_m3d::nurbs_trim::Fail;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_match_oracle.json");

fn tol_json(t: &Tol) -> Value {
    json!({ "g0": t.g0, "g1": t.g1, "g2": t.g2, "g2rel": t.g2rel, "g3": t.g3, "g3abs": t.g3abs })
}
fn join_json(j: &CurveJoin) -> Value {
    json!({ "gap": j.gap, "angle": j.angle, "dk": j.dk, "rel": j.rel, "kA": j.k_a, "kB": j.k_b, "cls": j.cls, "tol": tol_json(&j.tol) })
}
fn joined_json(j: &Joined) -> Value {
    match j {
        Joined::Low(l) => join_json(l),
        Joined::High(h) => {
            let mut o = join_json(&h.base);
            o["cls"] = json!(h.cls);
            o["dk1"] = json!(h.dk1);
            o["dk2"] = json!(h.dk2);
            o["rel1"] = json!(h.rel1);
            o["rel2"] = json!(h.rel2);
            o
        }
    }
}
/// The JS errors here carry no variables (`vars` is `{}` or missing in the oracle).
fn res<T>(r: Result<T, Fail>, f: impl FnOnce(&T) -> Value) -> Value {
    match r {
        Ok(x) => json!({ "ok": f(&x) }),
        Err(e) => {
            assert!(e.vars.is_empty());
            json!({ "err": e.code, "vars": {} })
        }
    }
}
fn cont(v: &Value) -> [String; 2] {
    match v.as_array() {
        Some(a) => [a[0].as_str().unwrap_or("").to_string(), a[1].as_str().unwrap_or("").to_string()],
        None => [v.as_str().unwrap_or("").to_string(), v.as_str().unwrap_or("").to_string()],
    }
}

#[test]
fn curves_match_js() {
    let w = parse(ORACLE);
    let cs = &w["curves"];
    let get = |k: &Value| curve(&cs[k.as_str().unwrap_or("")]);
    for c in list(&w["matchCurve"]) {
        let a = &c["args"];
        let got = res(
            match_curve(&get(&a[0]), a[1].as_str().unwrap_or(""), &get(&a[2]), a[3].as_str().unwrap_or(""), a[4].as_str().unwrap_or("")),
            |m| {
                let mut r = join_json(&m.join);
                r["want"] = json!(m.want);
                if let Some(x) = m.refit {
                    r["refit"] = json!(x);
                }
                json!({ "curve": curve_json(&m.curve), "report": r })
            },
        );
        same(&format!("matchCurve {a}"), &got, &c["r"]);
    }
    for c in list(&w["blendCurve"]) {
        let a = &c["args"];
        let ct = cont(&a[4]);
        let bulge = if a[5].is_null() { [1.0, 1.0] } else { [num(&a[5][0]), num(&a[5][1])] };
        let got = res(
            blend_curve(&get(&a[0]), a[1].as_str().unwrap_or(""), &get(&a[2]), a[3].as_str().unwrap_or(""), [&ct[0], &ct[1]], bulge),
            |b| {
                let mut r = json!({ "start": joined_json(&b.start), "end": joined_json(&b.end) });
                if matches!(b.start, Joined::Low(_)) && ct[0] == ct[1] && b.bulge_clamped.is_none() && !matches!(b.end, Joined::High(_)) {
                    r["want"] = json!(ct[0]);
                } else {
                    r["want"] = if ct[0] == ct[1] { json!(ct[0]) } else { json!(ct) };
                    r["wantEnds"] = json!(b.want_ends);
                    r["bulgeClamped"] = json!(b.bulge_clamped);
                }
                json!({ "curve": curve_json(&b.curve), "report": r })
            },
        );
        same(&format!("blendCurve {a}"), &got, &c["r"]);
    }
}

#[test]
fn surfaces_match_js() {
    let w = parse(ORACLE);
    let ss = &w["surfaces"];
    let get = |k: &Value| surf(&ss[k.as_str().unwrap_or("")]);
    let mut frames = 0;
    for c in list(&w["frame"]) {
        let tc = cc_m3d::nurbs_surface::edge_curve(&get(&json!("S2")), "u0").unwrap_or_else(|e| panic!("{e}"));
        let got =
            res(target_frame(&get(&json!("S2")), "u0", &tc, p3(&c["p"])), |f| json!({ "p": f.p, "d": f.d, "n": f.n, "k": f.k, "u": f.u }));
        same("targetFrame", &got, &c["r"]);
        frames += 1;
    }
    assert_eq!(frames, 3);
    for c in list(&w["matchSurface"]) {
        let a = &c["args"];
        let ex = &a[5];
        let mut o = MatchOpts { continuity: a[4].as_str().unwrap_or("").to_string(), ..Default::default() };
        if let Some(b) = ex["keepEnds"].as_bool() {
            o.keep_ends = b;
        }
        if let Some(k) = ex["keep"].as_f64() {
            o.keep = Some(k);
        }
        if let Some(m) = ex["maxRefine"].as_u64() {
            o.max_refine = m as usize;
        }
        let got = res(match_surface(&get(&a[0]), a[1].as_str().unwrap_or(""), &get(&a[2]), a[3].as_str().unwrap_or(""), &o), |m| {
            let r = &m.report;
            json!({ "surface": surface_json(&m.surface), "report": { "want": r.want, "measured": r.measured, "gap": r.gap, "angle": r.angle, "dk": r.dk, "rel": r.rel,
                "dk3": r.dk3, "rel3": r.rel3, "refinements": r.refinements, "cvs": [r.cvs.0, r.cvs.1], "refit": r.refit, "tol": tol_json(&r.tol) } })
        });
        same(&format!("matchSurface {a}"), &got, &c["r"]);
    }
    for c in list(&w["blendSurface"]) {
        let a = &c["args"];
        let ex = &a[5];
        let mut o = BlendOpts { continuity: a[4].as_str().unwrap_or("").to_string(), ..Default::default() };
        if !ex["bulge"].is_null() {
            o.bulge = [num(&ex["bulge"][0]), num(&ex["bulge"][1])];
        }
        if let Some(m) = ex["maxSections"].as_u64() {
            o.max_sections = m as usize;
        }
        let got = res(blend_surface(&get(&a[0]), a[1].as_str().unwrap_or(""), &get(&a[2]), a[3].as_str().unwrap_or(""), &o), |b| {
            let side = |s: &BlendSide| json!({ "measured": s.measured, "gap": s.gap, "angle": s.angle, "dk": s.dk });
            json!({ "surface": surface_json(&b.surface), "report": { "want": b.want, "sections": b.sections, "a": side(&b.a), "b": side(&b.b), "tol": tol_json(&b.tol) } })
        });
        same(&format!("blendSurface {a}"), &got, &c["r"]);
    }
}
