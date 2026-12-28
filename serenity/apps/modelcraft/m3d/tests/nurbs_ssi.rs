//! JS-oracle tests for `cc_m3d::nurbs_ssi` (nurbs/ssi.js of the 0.17.0 tree, run under Node): `wrap`, `eval_at`, `in_domain`,
//! `nearest`, `point_on`, `hermite`, and `intersect` + `fit` on planes, a bicubic dome and wave, and a surface closed in v
//! (the marched points with their parameters and tangents, closed / open ends, the statistics, the fitted edge, and the refusals
//! `tangent` and the touching-planes case). Expected values are the Node output (`data/nurbs_ssi_oracle.json`), made with
//!   node oracle_ssi.mjs > tests/data/nurbs_ssi_oracle.json
//! (imports `app/nurbs/ssi.js`, `construct.js`, `curve.js`, `surface.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_analytic::Refuse;
use cc_m3d::nurbs_json::curve_json;
use cc_m3d::nurbs_ssi::*;
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_ssi_oracle.json");

fn pt_json(q: &Pt) -> Value {
    json!({ "p": q.p, "a": q.a, "b": q.b, "T": q.t })
}
fn end_json(e: &Option<End>) -> Value {
    match e {
        None => Value::Null,
        Some(e) => json!({ "surf": e.surf, "dir": e.dir.to_string(), "side": e.side }),
    }
}
fn vars_json(r: &Refuse) -> Value {
    let mut m = Map::new();
    for (k, t) in &r.vars {
        let v = if t.contains(',') {
            Value::from(t.split(',').map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect::<Vec<_>>())
        } else if let Ok(x) = t.parse::<f64>() {
            json!(x)
        } else {
            json!(t)
        };
        m.insert(k.clone(), v);
    }
    Value::Object(m)
}

#[test]
fn intersect_and_fit_like_the_js() {
    let o = parse(ORACLE);
    let mut n = 0;
    for case in list(&o["cases"]) {
        let (a, b) = (case["a"].as_str().unwrap_or(""), case["b"].as_str().unwrap_or(""));
        let sa = surf(&o["surfs"][a]);
        let sb = surf(&o["surfs"][b]);
        let chord = case["o"]["chord"].as_f64();
        let seed = case["o"]["seed"].as_f64();
        let got = match intersect(&sa, &sb, chord, seed) {
            Ok(r) => {
                let curves: Vec<Value> = r
                    .curves
                    .iter()
                    .map(|c| json!({ "pts": c.pts.iter().map(pt_json).collect::<Vec<_>>(), "closed": c.closed, "ends": [end_json(&c.ends[0]), end_json(&c.ends[1])] }))
                    .collect();
                let fits: Vec<Value> = r
                    .curves
                    .iter()
                    .map(|c| {
                        let f = fit(&r.wa, &r.wb, &c.pts, EDGE_TOL, c.closed, 2000);
                        json!({ "dev": f.dev, "n": f.points.len(), "curve": curve_json(&f.curve), "t": f.t, "p3": f.points.iter().take(3).map(pt_json).collect::<Vec<_>>() })
                    })
                    .collect();
                let st = r.stats;
                json!({ "ok": { "curves": curves, "stats": { "h": st.h, "leafPairs": st.leaf_pairs, "seeds": st.seeds, "marched": st.marched, "deepened": st.deepened }, "fits": fits } })
            }
            Err(e) => json!({ "err": e.why, "vars": vars_json(&e) }),
        };
        let want = json!({ "ok": case["ok"], "err": case["err"], "vars": case["vars"] });
        let mut got = got;
        if let Some(m) = got.as_object_mut() {
            m.entry("ok").or_insert(Value::Null);
            m.entry("err").or_insert(Value::Null);
            m.entry("vars").or_insert(Value::Null);
        }
        same(&format!("{a}/{b}"), &got, &want);
        n += 1;
    }
    assert_eq!(n, 11);
}

#[test]
fn single_steps_like_the_js() {
    let o = parse(ORACLE);
    let d = &o["direct"];
    // constants
    assert_eq!(POINT_TOL, num(&d["consts"]["POINT_TOL"]));
    assert_eq!(CHORD_REL, num(&d["consts"]["CHORD_REL"]));
    assert_eq!(EDGE_TOL, num(&d["consts"]["EDGE_TOL"]));
    assert_eq!(TANGENT_SIN, num(&d["consts"]["TANGENT_SIN"]));
    assert_eq!(MAX_TURN, num(&d["consts"]["MAX_TURN"]));
    assert_eq!(SEED_DIV, num(&d["consts"]["SEED_DIV"]));
    assert_eq!(DEEP as f64, num(&d["consts"]["DEEP"]));
    let w = |k: &str| wrap(&surf(&o["surfs"][k]));
    for (k, want) in d["wrap"].as_object().cloned().unwrap_or_default() {
        let x = w(&k);
        same(&k, &json!({ "du": [x.du.0, x.du.1], "dv": [x.dv.0, x.dv.1], "cu": x.cu, "cv": x.cv, "size": x.size }), &want);
    }
    for c in list(&d["evalAt"]) {
        let x = w(c["k"].as_str().unwrap_or(""));
        let r = eval_at(&x, num(&c["u"]), num(&c["v"]));
        same("evalAt", &json!({ "P": r.p, "Su": r.su, "Sv": r.sv }), &c["r"]);
    }
    for c in list(&d["inDomain"]) {
        let x = w(c["k"].as_str().unwrap_or(""));
        same("inDomain", &json!(in_domain(&x, num(&c["u"]), num(&c["v"]))), &c["r"]);
    }
    for c in list(&d["nearest"]) {
        let x = w(c["k"].as_str().unwrap_or(""));
        let uv = [num(&c["uv"][0]), num(&c["uv"][1])];
        let r = nearest(&x, p3(&c["p"]), uv);
        same("nearest", &json!({ "u": r.u, "v": r.v, "d": r.d }), &c["r"]);
    }
    // pointOn from the first marched curve of plane / tilted plane
    let po = &d["pointOn"];
    let (sa, sb) = (surf(&o["surfs"]["pl"]), surf(&o["surfs"]["tilt"]));
    let (wa, wb) = (wrap(&sa), wrap(&sb));
    let ga = [num(&po["guess"]["a"][0]), num(&po["guess"]["a"][1])];
    let gb = [num(&po["guess"]["b"][0]), num(&po["guess"]["b"][1])];
    let r = point_on(&wa, &wb, ga, gb, p3(&po["Q"]), p3(&po["T"]));
    let got = match r {
        Some(c) => json!({ "a": c.a, "b": c.b, "p": c.p }),
        None => Value::Null,
    };
    let want = if po["r"].is_null() { Value::Null } else { json!({ "a": po["r"]["a"], "b": po["r"]["b"], "p": po["r"]["p"] }) };
    same("pointOn", &got, &want);
    // hermite
    let h = &d["hermite"];
    let pts: Vec<([f64; 3], [f64; 3])> = list(&h["pts"]).iter().map(|q| (p3(&q["p"]), p3(&q["T"]))).collect();
    let (c, t) = hermite(&pts);
    same("hermite", &json!({ "curve": curve_json(&c), "t": t }), &json!({ "curve": h["curve"], "t": h["t"] }));
}
