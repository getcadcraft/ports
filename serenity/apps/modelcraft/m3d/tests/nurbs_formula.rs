//! JS-oracle tests for `cc_m3d::nurbs_formula` (nurbs/formula.js of the 0.17.0 tree, run under Node): `compile` on 60 texts
//! (precedence, right-to-left powers, every function, constants, names, hostile and malformed texts, over-long and over-deep),
//! `parse_names` on text and object forms, `clean_formula` on untrusted records, and `curve_from_formulas` (a line, a circle, a
//! helix, a cubic, poles, a corner, a tolerance too small, a range error, a closed rose; with and without a control point
//! limit). Expected values are the Node output (`data/nurbs_formula_oracle.json`), made with
//!   node oracle_form.mjs > tests/data/nurbs_formula_oracle.json
//! (imports `app/nurbs/formula.js`, `curve.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_formula::*;
use cc_m3d::nurbs_json::curve_json;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_formula_oracle.json");

fn pf(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else if x == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(x)
    }
}
fn err_json(e: &Fail) -> Value {
    let mut vars = Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            k.to_string(),
            match v {
                FailVar::Num(n) => pf(*n),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    json!({ "err": e.code, "vars": Value::Object(vars) })
}
fn names_json(n: &[(String, f64)]) -> Value {
    let mut m = Map::new();
    for (k, v) in n {
        m.insert(k.clone(), pf(*v));
    }
    Value::Object(m)
}
fn formula_of(v: &Value) -> Formula {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Formula {
        x: s("x"),
        y: if v["y"].is_string() { s("y") } else { "0".into() },
        z: if v["z"].is_string() { s("z") } else { "0".into() },
        t0: s("t0"),
        t1: s("t1"),
        names: s("names"),
        tol: v["tol"].as_f64().unwrap_or(0.01),
    }
}

#[test]
fn compile_matches_the_js() {
    let o = parse(ORACLE);
    let ts: Vec<f64> = list(&o["ts"]).iter().map(num).collect();
    let names = vec![("r".to_string(), 30.0), ("k".to_string(), 2.0), ("x".to_string(), 5.0)];
    let mut ok = 0;
    for c in list(&o["comp"]) {
        let text = if c["long"] == json!(true) { format!("{}1", "1+".repeat(300)) } else { c["x"].as_str().unwrap_or("").to_string() };
        let got = match compile(&text, &names) {
            Ok(cp) => {
                ok += 1;
                if c["long"] == json!(true) {
                    json!({ "ok": null })
                } else {
                    json!({ "ok": { "uses": cp.uses, "v": ts.iter().map(|t| pf(cp.eval(*t))).collect::<Vec<_>>() } })
                }
            }
            Err(e) => err_json(&e),
        };
        let want =
            if c["long"] == json!(true) { json!({ "err": "nurbs.err.formula_long", "vars": { "max": 500 } }) } else { c["r"].clone() };
        same(&format!("compile {:?}", c["x"]), &got, &want);
    }
    assert!(ok > 30);
}

#[test]
fn parse_names_matches_the_js() {
    let o = parse(ORACLE);
    for c in list(&o["pn"]) {
        let got = if c["obj"].is_object() {
            let mut obj = c["obj"].as_object().cloned().unwrap_or_default();
            if c["inf"] == json!(true) {
                obj.insert("a".into(), json!("Infinity"));
            }
            match parse_names_object(&obj) {
                Ok(n) => json!({ "ok": names_json(&n) }),
                Err(e) => err_json(&e),
            }
        } else {
            match parse_names(c["x"].as_str().unwrap_or("")) {
                Ok(n) => json!({ "ok": names_json(&n) }),
                Err(e) => err_json(&e),
            }
        };
        same(&format!("names {:?}{:?}", c["x"], c["obj"]), &got, &c["r"]);
    }
}

#[test]
fn clean_formula_matches_the_js() {
    let o = parse(ORACLE);
    for c in list(&o["cleanF"]) {
        let got = clean_formula(&c["x"])
            .map(|f| json!({ "x": f.x, "y": f.y, "z": f.z, "t0": f.t0, "t1": f.t1, "names": f.names, "tol": f.tol }))
            .unwrap_or(Value::Null);
        same(&format!("clean {:?}", c["x"]), &got, &c["r"]);
    }
}

#[test]
fn curves_from_formulas_match_the_js() {
    let o = parse(ORACLE);
    let mut made = 0;
    let mut cases: Vec<(Value, usize)> = list(&o["fo"]).iter().map(|c| (c.clone(), 400)).collect();
    cases.extend(list(&o["fo2"]).iter().map(|c| (c.clone(), c["max"].as_u64().unwrap_or(400) as usize)));
    for (c, max) in cases {
        let f = formula_of(&c["f"]);
        let got = match curve_from_formulas(&f, max) {
            Ok((cv, r)) => {
                made += 1;
                json!({ "ok": { "curve": curve_json(&cv), "report": { "formula": { "points": r.points, "cvs": r.cvs, "error": r.error, "tol": r.tol, "t0": r.t0, "t1": r.t1, "closed": r.closed } } } })
            }
            Err(e) => err_json(&e),
        };
        let mut want = c["r"].clone();
        // an error that carries the fit's measured error: that value is compared like any number
        if want["err"].is_string() && want["vars"].is_null() {
            want["vars"] = json!({});
        }
        same(&format!("fit {:?}", c["f"]["x"]), &got, &want);
    }
    assert!(made >= 5);
}
