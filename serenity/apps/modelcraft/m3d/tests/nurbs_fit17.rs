//! JS-oracle test for the 0.17 deltas of fit.js and construct.js: `interpolate_many_opts` (dd0, dd1, di), `interpolate_closed`,
//! `loft_opts` (closed, inner, dd0, dd1), `sweep1_to` / `sweep2_to` (toPoint), `extend_at` (at) and `extend_straight`. Expected values
//! are Node output (`data/nurbs_fit17_oracle.json`), made with
//!   node oracle_fit17.mjs > tests/data/nurbs_fit17_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js`. A case where JS fails with a TypeError (a row that is not there) only has to fail here
//! too. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_construct as kc;
use cc_m3d::nurbs_curve::{self as c, Curve};
use cc_m3d::nurbs_fit as ft;
use cc_m3d::nurbs_surface::{self as s, Surface};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_fit17_oracle.json");

fn rows(x: &Option<Vec<[f64; 4]>>) -> kc::LoftRows<'_> {
    x.as_deref().map_or(kc::LoftRows::None, kc::LoftRows::Rows)
}
fn row4(v: &Value) -> [f64; 4] {
    [num(&v[0]), num(&v[1]), num(&v[2]), num(&v[3])]
}
fn rows4(v: &Value) -> Vec<[f64; 4]> {
    list(v).iter().map(row4).collect()
}
fn lists_of(v: &Value) -> Vec<Vec<[f64; 4]>> {
    list(v).iter().map(rows4).collect()
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().map(num).collect()
}
fn di_of(v: &Value) -> Option<Vec<(usize, Vec<[f64; 4]>)>> {
    let o = v.as_object()?;
    let mut out: Vec<(usize, Vec<[f64; 4]>)> = o.iter().filter_map(|(k, r)| Some((k.parse::<usize>().ok()?, rows4(r)))).collect();
    out.sort_by_key(|e| e.0);
    Some(out)
}
fn sm(rows: &[Vec<[f64; 4]>]) -> f64 {
    rows.iter().flatten().flat_map(|p| p.iter()).sum()
}
fn m_out(r: &ft::InterpMany) -> Value {
    json!({ "deg": r.deg, "knots": r.knots, "n": r.rows.len(), "m": r.rows.first().map_or(0, |x| x.len()), "sum": sm(&r.rows), "rows": r.rows })
}
fn s_out(sf: &Surface) -> Value {
    let nv = sf.cvs[0].len();
    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "knotsU": sf.knots_u, "knotsV": sf.knots_v, "nu": sf.cvs.len(), "nv": nv,
        "sum": sf.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(),
        "w": sf.w.as_ref().map(|w| w.iter().flatten().copied().collect::<Vec<f64>>()),
        "first": sf.cvs[0][0], "last": sf.cvs[sf.cvs.len() - 1][nv - 1], "mid": s::point(sf, 0.5, 0.5), "p1": s::point(sf, 0.3, 0.8) })
}
/// serde writes NaN and infinities as null; the oracle writes them as strings: both sides as null.
fn nan_null(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" || s == "Infinity" || s == "-Infinity" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(nan_null).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), nan_null(x))).collect()),
        _ => v.clone(),
    }
}
fn expect(name: &str, got: Result<Value, &str>, want: &Value, n: &mut [usize; 2], bad: &mut Vec<String>) {
    match got {
        Ok(g) => {
            if want["ok"].is_object() {
                let mut d = Vec::new();
                diff(name, &g, &nan_null(&want["ok"]), &mut d);
                if d.is_empty() {
                    n[0] += 1;
                } else {
                    bad.push(format!(
                        "{name}: {} differences, first: {}",
                        d.len(),
                        d.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")
                    ));
                }
            } else {
                bad.push(format!("{name}: Rust finished, JS: {}", want["err"]));
            }
        }
        Err(code) => {
            let w = want["err"].as_str().unwrap_or("");
            if want["ok"].is_object() {
                bad.push(format!("{name}: Rust error {code}, JS finished"));
            } else if w.starts_with("nurbs.err.") && w != code {
                bad.push(format!("{name}: Rust error {code}, JS {w}"));
            } else {
                n[1] += 1;
            }
        }
    }
}

#[test]
fn fit17_matches_js() {
    let w = parse(ORACLE);
    let (mut n, mut bad) = ([0usize; 2], Vec::new());
    for cs in list(&w["fit"]) {
        let name = format!("fit:{}", cs["name"].as_str().unwrap_or("?"));
        let (lists, t, p) = (lists_of(&cs["lists"]), nums(&cs["t"]), cs["p"].as_u64().unwrap_or(3) as usize);
        let o = &cs["opts"];
        let (d0, d1, dd0, dd1) = (
            o["d0"].as_array().map(|_| rows4(&o["d0"])),
            o["d1"].as_array().map(|_| rows4(&o["d1"])),
            o["dd0"].as_array().map(|_| rows4(&o["dd0"])),
            o["dd1"].as_array().map(|_| rows4(&o["dd1"])),
        );
        let di = di_of(&o["di"]);
        let got = if cs["closed"].as_bool().unwrap_or(false) {
            ft::interpolate_closed(&lists, &t, p, di.as_deref())
        } else {
            ft::interpolate_many_opts(
                &lists,
                &t,
                p,
                &ft::ManyOpts { d0: d0.as_deref(), d1: d1.as_deref(), dd0: dd0.as_deref(), dd1: dd1.as_deref(), di: di.as_deref() },
            )
        };
        expect(&name, got.map(|r| m_out(&r)), &cs["r"], &mut n, &mut bad);
    }
    for cs in list(&w["loft"]) {
        let name = format!("loft:{}", cs["name"].as_str().unwrap_or("?"));
        let secs: Vec<Curve> = list(&cs["secs"]).iter().map(curve).collect();
        let o = &cs["o"];
        let (d0, d1, dd0, dd1) = (
            o["d0"].as_array().map(|_| rows4(&o["d0"])),
            o["d1"].as_array().map(|_| rows4(&o["d1"])),
            o["dd0"].as_array().map(|_| rows4(&o["dd0"])),
            o["dd1"].as_array().map(|_| rows4(&o["dd1"])),
        );
        let params = o["params"].as_array().map(|_| nums(&o["params"]));
        let inner: Option<Vec<(usize, [f64; 3])>> =
            o["inner"].as_array().map(|l| l.iter().map(|e| (e["i"].as_u64().unwrap_or(0) as usize, p3(&e["v"]))).collect());
        let fns = cs["name"].as_str() == Some("dd-fn");
        let (f0, g0) = (d0.clone().unwrap_or_default(), dd0.clone().unwrap_or_default());
        let (c0, c1) = (move |_: &kc::LoftCtx| Some(f0.clone()), move |_: &kc::LoftCtx| Some(g0.clone()));
        let lo = kc::LoftOpts {
            degree: o["degree"].as_u64().unwrap_or(3) as usize,
            params: params.as_deref(),
            kind: o["kind"].as_str().unwrap_or("chord"),
            d0: if fns { kc::LoftRows::With(&c0) } else { rows(&d0) },
            d1: rows(&d1),
            dd0: if fns { kc::LoftRows::With(&c1) } else { rows(&dd0) },
            dd1: rows(&dd1),
            closed: o["closed"].as_bool().unwrap_or(false),
            inner: inner.as_deref(),
        };
        let got = kc::loft_opts(&secs, &lo).map(|l| json!({ "surface": s_out(&l.surface), "report": if l.closed { json!({ "exact": true, "params": l.params, "closed": true }) } else { json!({ "exact": true, "params": l.params }) } }));
        expect(&name, got, &cs["r"], &mut n, &mut bad);
    }
    let si = &w["sweepIn"];
    let cv = |k: &str| curve(&si[k]);
    for cs in list(&w["sweep"]) {
        let nm = cs["name"].as_str().unwrap_or("?");
        let name = format!("sweep:{nm}");
        let rep = |r: Result<(Surface, f64), &'static str>, tol: f64| {
            r.map(|(sf, dev)| json!({ "surface": s_out(&sf), "report": { "exact": false, "deviation": dev, "tol": tol } }))
        };
        // the report's section count is not a return value here: the comparison drops it
        let got = match nm {
            "s1-plain" => rep(kc::sweep1(&cv("profYZ"), &cv("railL"), 0.01, "rmf", None, None, None, 256), 0.01),
            "s1-point-line" => rep(kc::sweep1_to(&cv("profYZ"), &cv("railL"), 0.01, "rmf", None, None, None, 256, true), 0.01),
            "s1-point-arc" => rep(kc::sweep1_to(&cv("profYZ"), &cv("railC"), 0.001, "rmf", None, None, None, 256, true), 0.001),
            "s1-point-scale-ignored" => {
                rep(kc::sweep1_to(&cv("profYZ"), &cv("railL"), 0.01, "rmf", None, Some(&|_| 3.0), None, 256, true), 0.01)
            }
            "s1-point-closed" => rep(kc::sweep1_to(&cv("profYZ"), &cv("railLoop"), 0.01, "rmf", None, None, None, 256, true), 0.01),
            "s1-point-twist" => rep(kc::sweep1_to(&cv("profYZ"), &cv("railC"), 0.01, "rmf", None, None, Some(&|t| t), 256, true), 0.01),
            "s2-plain" => rep(kc::sweep2_to(&cv("pr2"), &cv("rA"), &cv("rBp"), 0.01, false, 256, false), 0.01),
            "s2-point" => rep(kc::sweep2_to(&cv("pr2"), &cv("rA"), &cv("rB"), 0.01, false, 256, true), 0.01),
            "s2-point-arc" => rep(kc::sweep2_to(&cv("pr2arc"), &cv("rA"), &cv("rB"), 0.001, false, 256, true), 0.001),
            "s2-point-keep" => rep(kc::sweep2_to(&cv("pr2arc"), &cv("rA"), &cv("rB"), 0.001, true, 256, true), 0.001),
            "s2-point-apart" => rep(kc::sweep2_to(&cv("pr2"), &cv("rA"), &cv("rBp"), 0.01, false, 256, true), 0.01),
            "s2-meet-end" => rep(kc::sweep2_to(&cv("pr2"), &cv("rA"), &cv("rB"), 0.01, false, 256, false), 0.01),
            "s2-point-cross" => rep(kc::sweep2_to(&cv("pr2"), &cv("rA"), &cv("cross"), 0.01, false, 256, true), 0.01),
            "s2-point-closed" => rep(
                kc::sweep2_to(
                    &cv("pr2"),
                    &cv("railLoop"),
                    &c::circle([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 5.0).unwrap_or_else(|e| panic!("{e}")),
                    0.01,
                    false,
                    256,
                    true,
                ),
                0.01,
            ),
            other => panic!("unknown sweep case {other}"),
        };
        // JS report has `sections`; compare surface and deviation only
        let mut want = cs["r"].clone();
        if want["ok"].is_object() {
            if let Some(r) = want["ok"]["report"].as_object_mut() {
                r.remove("sections");
            }
        }
        expect(&name, got, &want, &mut n, &mut bad);
    }
    let surfaces: Vec<(String, Surface)> =
        w["surfaces"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), surf(v))).collect()).unwrap_or_default();
    let sf = |k: &str| surfaces.iter().find(|e| e.0 == k).map(|e| e.1.clone()).unwrap_or_else(|| panic!("surface {k}"));
    for cs in list(&w["extend"]) {
        let name = format!("extend:{}", cs["name"].as_str().unwrap_or("?"));
        let at = cs["o"]["at"].as_f64().unwrap_or(0.5);
        let got = kc::extend_at(&sf(cs["s"].as_str().unwrap_or("")), cs["edge"].as_str().unwrap_or(""), num(&cs["length"]), at)
            .map(|(x, len, joint)| json!({ "surface": s_out(&x), "report": { "exact": true, "length": len, "joint": joint } }));
        expect(&name, got, &cs["r"], &mut n, &mut bad);
    }
    for cs in list(&w["straight"]) {
        let name = format!("straight:{}", cs["name"].as_str().unwrap_or("?"));
        let o = &cs["o"];
        let so = kc::StraightOpts {
            length: o["length"].as_f64().unwrap_or(f64::NAN),
            length_end: o["lengthEnd"].as_f64(),
            vary: o["vary"].as_str().unwrap_or("linear").to_string(),
            angle: o["angle"].as_f64().unwrap_or(0.0),
            tol: o["tol"].as_f64().unwrap_or(0.01),
        };
        let got = kc::extend_straight(&sf(cs["s"].as_str().unwrap_or("")), cs["edge"].as_str().unwrap_or(""), &so).map(|(x, r)| {
            json!({ "surface": s_out(&x), "report": { "kind": "straight", "angle": r.angle, "lengthStart": r.length_start, "lengthEnd": r.length_end, "vary": r.vary,
                "fitError": r.fit_error, "tol": r.tol, "meets": { "gap": r.gap, "angle": r.meet_angle, "cls": r.cls }, "reversed": r.reversed } })
        });
        expect(&name, got, &cs["r"], &mut n, &mut bad);
    }
    assert!(bad.is_empty(), "{} cases differ ({} equal, {} errors alike):\n{}", bad.len(), n[0], n[1], bad.join("\n"));
    assert!(n[0] >= 120 && n[1] >= 10, "{n:?}");
}
