//! JS-oracle test for `cc_io_m3d::sc_eval` (io/sc/eval.js of the 0.17.0 tree, run under Node): every curve kind (line, circle,
//! ellipse, polyline, B-spline, rational, surface intersection), every surface kind (plane, plane through three points,
//! cylinder, cone, sphere, torus, B-spline, closed rational, placed revolution both ways), pcurves and the vector helpers; values at
//! many parameters, closest points free / near / with one period hint, and the refusals (unknown kind, missing frame, flat plane,
//! too deep, no matrix, polyline of one point, an intersection that misses). Expected values are Node output
//! (`data/sc_eval_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_sceval.mjs > tests/data/sc_eval_oracle.json
//! compared to 1e-9 (relative); JSON null stands for NaN. A JS TypeError is expected as code `type_error`.

use cc_io_m3d::sc_eval::{ScError, Surface, curve_eval, pcurve_eval, surface_eval};
use serde_json::Value;

const ORACLE: &str = include_str!("data/sc_eval_oracle.json");

fn close(want: &Value, got: f64) -> bool {
    match want {
        Value::Null => !got.is_finite(),
        w => match w.as_f64() {
            Some(w) => (w - got).abs() <= 1e-9 * (1.0 + w.abs().max(got.abs())),
            None => false,
        },
    }
}
fn nums(label: &str, want: &Value, got: &[f64], bad: &mut Vec<String>) {
    let w = want.as_array().cloned().unwrap_or_default();
    if w.len() != got.len() || !w.iter().zip(got).all(|(w, g)| close(w, *g)) {
        bad.push(format!("{label}: want {want}, got {got:?}"));
    }
}
fn err_matches(label: &str, want: &Value, got: &ScError, bad: &mut Vec<String>) {
    if want["err"].as_str() != Some(got.code.as_str()) {
        bad.push(format!("{label}: error {} != {}", want["err"], got.code));
    } else if got.code != "type_error" && !want["vars"].as_object().is_none_or(|o| o.is_empty()) && got.vars != want["vars"] {
        bad.push(format!("{label}: error vars {} != {}", want["vars"], got.vars));
    }
}
fn opt_pair(want: &Value, got: Option<[f64; 2]>) -> bool {
    match (want.as_array(), got) {
        (None, None) => true,
        (Some(w), Some(g)) => w.len() == 2 && close(&w[0], g[0]) && close(&w[1], g[1]),
        _ => false,
    }
}
fn opt_list(want: &Value, got: &Option<Vec<f64>>) -> bool {
    match (want.as_array(), got) {
        (None, None) => true,
        (Some(w), Some(g)) => w.len() == g.len() && w.iter().zip(g).all(|(w, g)| close(w, *g)),
        _ => false,
    }
}

#[test]
fn curves_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    let mut n = 0;
    for (name, c) in w["curves"].as_object().cloned().unwrap_or_default() {
        let r = &c["r"];
        let ts = [-1.0, 0.0, 0.13, 0.5, 1.0, 1.7, 2.3, 3.0, 3.5, 4.2, 6.5, f64::NAN];
        match curve_eval(&c["rec"], 0) {
            Err(e) => err_matches(&format!("curve {name}"), r, &e, &mut bad),
            Ok(cv) => {
                let ok = &r["ok"];
                if ok.is_null() {
                    bad.push(format!("curve {name}: JS refused, Rust built it"));
                    continue;
                }
                if ok["kind"].as_str() != Some(cv.kind.as_str())
                    || !opt_pair(&ok["domain"], cv.domain)
                    || !close(&ok["period"], cv.period)
                    || !opt_list(&ok["breaks"], &cv.breaks)
                {
                    bad.push(format!("curve {name}: kind/domain/period/breaks differ"));
                }
                for (i, t) in ts.iter().enumerate() {
                    let want = &ok["pts"][i];
                    match cv.d(*t) {
                        Ok(v) if want.get("ok").is_some() => nums(&format!("curve {name} t={t}"), &want["ok"], &v, &mut bad),
                        Err(e) if want.get("err").is_some() => err_matches(&format!("curve {name} t={t}"), want, &e, &mut bad),
                        other => bad.push(format!("curve {name} t={t}: {other:?} vs {want}")),
                    }
                    n += 1;
                }
                match cv.at(0.4) {
                    Ok(v) if ok["at"].get("ok").is_some() => nums(&format!("curve {name} at"), &ok["at"]["ok"], &v, &mut bad),
                    Err(e) if ok["at"].get("err").is_some() => err_matches(&format!("curve {name} at"), &ok["at"], &e, &mut bad),
                    other => bad.push(format!("curve {name} at: {other:?}")),
                }
            }
        }
    }
    assert!(n >= 100);
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

fn check_surface(name: &str, s: &Surface, ok: &Value, bad: &mut Vec<String>) {
    if ok["kind"].as_str() != Some(s.kind.as_str())
        || !close(&ok["periodU"], s.period_u)
        || !close(&ok["periodV"], s.period_v)
        || !opt_pair(&ok["domU"], s.dom_u)
        || !opt_pair(&ok["domV"], s.dom_v)
        || !opt_list(&ok["breaksU"], &s.breaks_u)
        || !opt_list(&ok["breaksV"], &s.breaks_v)
        || ok["planar"].as_bool() != Some(s.planar)
    {
        bad.push(format!("surface {name}: kind/periods/domains/breaks differ"));
    }
    match (ok["normalDir"].as_array(), s.normal_dir) {
        (None, None) => {}
        (Some(w), Some(g)) if w.iter().zip(g).all(|(w, g)| close(w, g)) => {}
        _ => bad.push(format!("surface {name}: normalDir differs")),
    }
    let us = [-0.4, 0.0, 0.3, 0.77, 1.0, 1.5, 2.0, 3.1, 6.4];
    let vs = [-0.5, 0.0, 0.25, 0.6, 1.0, 1.4, 2.5];
    let mut i = 0;
    for u in us {
        for v in vs {
            let want = &ok["d"][i];
            i += 1;
            match s.d(u, v) {
                Ok(d) if want.get("ok").is_some() => nums(&format!("surface {name} d({u},{v})"), &want["ok"], &d, bad),
                Err(e) if want.get("err").is_some() => err_matches(&format!("surface {name} d({u},{v})"), want, &e, bad),
                other => bad.push(format!("surface {name} d({u},{v}): {other:?} vs {want}")),
            }
        }
    }
    let pts = [[0.3, 0.2, 0.9], [2.0, 1.0, 0.5], [-1.0, 3.0, 1.0], [0.1, -0.2, 0.05], [5.0, 5.0, 5.0]];
    for (k, p) in pts.iter().enumerate() {
        let want = &ok["pr"][k];
        let got = (s.project(*p, None, None), s.project(*p, Some(1.0), Some(0.5)), s.project(*p, Some(3.0), None));
        match got {
            (Ok(a), Ok(b), Ok(c)) if want.get("ok").is_some() => {
                for (tag, g) in [("free", a), ("near", b), ("u0", c)] {
                    nums(
                        &format!("surface {name} project {k} {tag}"),
                        &want["ok"][tag]
                            .as_object()
                            .map_or(Value::Null, |o| Value::Array(vec![o["u"].clone(), o["v"].clone(), o["dist"].clone()])),
                        &[g.u, g.v, g.dist],
                        bad,
                    );
                }
            }
            (Err(e), _, _) if want.get("err").is_some() => err_matches(&format!("surface {name} project {k}"), want, &e, bad),
            other => bad.push(format!("surface {name} project {k}: {other:?} vs {want}")),
        }
    }
}

#[test]
fn surfaces_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    let mut built = 0;
    for (name, c) in w["surfaces"].as_object().cloned().unwrap_or_default() {
        match surface_eval(&c["rec"], 0) {
            Err(e) => err_matches(&format!("surface {name}"), &c["r"], &e, &mut bad),
            Ok(s) => {
                built += 1;
                check_surface(&name, &s, &c["r"]["ok"], &mut bad);
            }
        }
    }
    assert!(built >= 12);
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn pcurves_and_vectors_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut bad = Vec::new();
    for (i, c) in w["pcurves"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        match pcurve_eval(&c["rec"]) {
            Err(e) => err_matches(&format!("pcurve {i}"), &c["r"], &e, &mut bad),
            Ok(p) => {
                let ok = &c["r"]["ok"];
                if !opt_pair(&ok["domain"], Some(p.domain)) {
                    bad.push(format!("pcurve {i}: domain"));
                }
                for (k, t) in [-1.0, 0.0, 0.3, 0.5, 1.0, 2.0].iter().enumerate() {
                    nums(&format!("pcurve {i} t={t}"), &ok["pts"][k], &p.at(*t), &mut bad);
                }
            }
        }
    }
    use cc_io_m3d::sc_eval::{add, cross, dist, dot, len, mul, sub, unit};
    for v in w["helpers"]["vec"].as_array().cloned().unwrap_or_default() {
        let a3 = |k: &str| -> [f64; 3] {
            let x = v[k].as_array().cloned().unwrap_or_default();
            [x[0].as_f64().unwrap_or(f64::NAN), x[1].as_f64().unwrap_or(f64::NAN), x[2].as_f64().unwrap_or(f64::NAN)]
        };
        let (a, b) = (a3("a"), a3("b"));
        nums("cross", &v["cross"], &cross(a, b), &mut bad);
        nums("unit", &v["unit"], &unit(a), &mut bad);
        nums("sub", &v["sub"], &sub(a, b), &mut bad);
        nums("add", &v["add"], &add(a, b), &mut bad);
        nums("mul", &v["mul"], &mul(a, 2.5), &mut bad);
        nums(
            "scalars",
            &Value::Array(vec![v["dot"].clone(), v["len"].clone(), v["dist"].clone()]),
            &[dot(a, b), len(a), dist(a, b)],
            &mut bad,
        );
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}
