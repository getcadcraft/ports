//! thermo.rs, thermo_eos.rs, thermo_activity.rs, thermo_data.rs (process/thermo.js, eos.js, activity.js, data.js, CadCraft 0.17.0) against the
//! JavaScript. `tests/data/thermo_oracle.json` was made by `node tests/oracle_js/thermo_oracle.mjs <0.17.0 app dir> > tests/data/thermo_oracle.json`:
//! thirteen packages (PR, SRK, ideal, NRTL, Wilson, UNIQUAC, a Henry solute, a kij, a liquid-liquid pair), each asked for phase properties, K-values,
//! stability, PT / PH / PS / PVF flashes, bubble and dew points at T and at P, and pure properties; plus the data table, the activity models,
//! the cubic's roots and the thrown errors. Numbers are compared to 1e-7 relative (the substitution counter `iter` to within 2: it counts to a 1e-13 test).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_cad_geom::thermo::{CompSpec, Flash, HenrySpec, Opts, Sat, Stability, TRange, Thermo};
use cc_cad_geom::thermo_activity::{Alpha, Params, henry, ln_gamma_infinity, ln_gamma_nrtl, ln_gamma_uniquac, ln_gamma_wilson};
use cc_cad_geom::thermo_data::{self, component, normalise};
use cc_cad_geom::thermo_eos::{Cubic, Kind, cubic_roots};
use serde_json::{Value, json};

fn num(v: f64) -> Value {
    if v.is_nan() {
        json!("NaN")
    } else if v == f64::INFINITY {
        json!("Infinity")
    } else if v == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(v)
    }
}
fn nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}
fn as_f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        other => other.as_f64().unwrap_or_else(|| panic!("not a number: {other}")),
    }
}
fn fv(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(as_f).collect()
}
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            // `iter` counts successive substitutions up to a 1e-13 convergence test: a last-digit difference of a libm call moves it by one
            if path.ends_with(".iter") {
                assert!((x - y).abs() <= 2.0, "{path}: {x} vs {y}");
                return;
            }
            assert!((x - y).abs() <= 1e-7 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn flash_json(f: &Flash) -> Value {
    let mut o = json!({
        "T": f.t, "P": f.p, "z": nums(&f.z), "V": num(f.vfrac), "H": num(f.h), "S": num(f.s), "v": num(f.vol), "state": f.state,
        "phases": f.phases.iter().map(|p| {
            let mut o = json!({ "type": p.kind, "frac": num(p.frac), "x": nums(&p.x), "H": num(p.h), "S": num(p.s), "v": num(p.v) });
            if let Some(z) = p.z {
                o["Z"] = num(z);
            }
            o
        }).collect::<Vec<_>>(),
    });
    if let Some(i) = f.iter {
        o["iter"] = json!(i);
    }
    o
}
fn sat_json(s: &Option<Sat>) -> Value {
    s.as_ref().map_or(
        Value::Null,
        |s| json!({ "T": num(s.t), "P": num(s.p), "x": nums(&s.x), "y": nums(&s.y), "kind": s.kind, "stable": s.stable }),
    )
}
fn params(p: &Value) -> Params {
    let m = |k: &str| -> Vec<Vec<f64>> { p.get(k).and_then(Value::as_array).map(|a| a.iter().map(fv).collect()).unwrap_or_default() };
    Params {
        a: m("a"),
        b: m("b"),
        alpha: match p.get("alpha") {
            Some(Value::Array(a)) => Alpha::Matrix(a.iter().map(fv).collect()),
            Some(v) if v.is_number() => Alpha::One(v.as_f64().unwrap()),
            _ => Alpha::Default,
        },
        z: p.get("z").and_then(Value::as_f64).unwrap_or(0.0),
        r: p.get("r").map(fv).unwrap_or_default(),
        q: p.get("q").map(fv).unwrap_or_default(),
    }
}
fn opts(o: &Value) -> Opts {
    Opts {
        components: o["components"].as_array().unwrap().iter().map(|c| CompSpec::Id(c.as_str().unwrap().into())).collect(),
        model: o.get("model").and_then(Value::as_str).map(str::to_string),
        kij: o.get("kij").map(|k| k.as_array().unwrap().iter().map(fv).collect()),
        params: o.get("params").map(params),
        henry: o
            .get("henry")
            .and_then(Value::as_object)
            .map(|h| {
                h.iter()
                    .map(|(k, v)| {
                        (k.clone(), HenrySpec { h298_bar: v["H298bar"].as_f64().unwrap(), dln_h_d_inv_t: v["dlnHdInvT"].as_f64().unwrap() })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}
fn err_json<T>(r: Result<T, cc_cad_geom::thermo::ThermoError>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(v) => f(v),
        Err(e) => json!({ "error": e.0 }),
    }
}

#[test]
fn data_activity_and_eos_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/thermo_oracle.json")).unwrap();
    for (k, want) in o["data"]["normalise"].as_object().unwrap() {
        let n = normalise(&component(k).unwrap());
        let got = json!({ "Pc": n.pc, "MWkg": n.mw_kg, "antoineSI": n.antoine_si.map_or(Value::Null, |a| json!({ "A": a[0], "B": a[1], "C": a[2] })),
            "cp": { "A": n.cp[0], "B": n.cp[1], "C": n.cp[2], "D": n.cp[3] } });
        same(&got, want, &format!("normalise {k}"));
    }
    assert_eq!(thermo_data::ids().len(), o["data"]["normalise"].as_object().unwrap().len());
    for row in o["data"]["atoms"].as_array().unwrap() {
        let got: serde_json::Map<String, Value> =
            thermo_data::atoms(row[0].as_str().unwrap()).into_iter().map(|(k, v)| (k, json!(v))).collect();
        same(&Value::Object(got), &row[1], &format!("atoms {}", row[0]));
    }
    let par2 = params(&json!({ "a": [[0, 0.5], [-0.3, 0]], "b": [[0, 120], [210, 0]], "alpha": 0.3 }));
    for row in o["activity"]["nrtl"].as_array().unwrap() {
        same(&nums(&ln_gamma_nrtl(&fv(&row["x"]), 330.0, &par2)), &row["g"], "nrtl");
    }
    let p3 = params(
        &json!({ "a": [[0, 0.3, 0.1], [0.2, 0, 0.4], [0.1, 0.5, 0]], "b": [[0, 50, 0], [60, 0, 80], [0, 20, 0]], "alpha": [[0, 0.3, 0.2], [0.3, 0, 0.4], [0.2, 0.4, 0]] }),
    );
    same(&nums(&ln_gamma_nrtl(&[0.2, 0.3, 0.5], 320.0, &p3)), &o["activity"]["nrtlM"]["g"], "nrtl 3");
    let pw = params(&json!({ "a": [[0, -0.4], [0.8, 0]], "b": [[0, 100], [-150, 0]] }));
    for row in o["activity"]["wilson"].as_array().unwrap() {
        same(&nums(&ln_gamma_wilson(&fv(&row["x"]), 340.0, &pw)), &row["g"], "wilson");
    }
    let pu = params(&json!({ "a": [[0, -0.4], [0.2, 0]], "b": [[0, 100], [-150, 0]], "r": [2.1, 3.2], "q": [1.9, 2.8] }));
    for row in o["activity"]["uniquac"].as_array().unwrap() {
        same(&nums(&ln_gamma_uniquac(&fv(&row["x"]), 340.0, &pu)), &row["g"], "uniquac");
    }
    let inf = &o["activity"]["inf"];
    same(&nums(&ln_gamma_infinity("nrtl", 330.0, &par2).unwrap()), &inf[0], "inf nrtl");
    same(&nums(&ln_gamma_infinity("wilson", 340.0, &pw).unwrap()), &inf[1], "inf wilson");
    assert!(ln_gamma_infinity("uniquac", 300.0, &par2).is_none() && inf[2]["error"].is_string());
    let h = [henry(1670.0, 300.0, 2400.0), henry(44000.0, 298.15, 0.0), henry(550.0, 350.0, -1200.0)];
    same(&nums(&h), &o["activity"]["henry"], "henry");
    for (m, kind, ids, t, p) in [("pr", Kind::Pr, ["methane", "propane"], 250.0, 2e6), ("srk", Kind::Srk, ["co2", "nbutane"], 300.0, 5e6)] {
        let comps: Vec<_> = ids.iter().map(|i| normalise(&component(i).unwrap())).collect();
        let e = Cubic::new(&comps, kind, None);
        let y = [0.4, 0.6];
        let r = e.roots(t, p, &y);
        let w = &o["eos"][m];
        same(&nums(&r.z), &w["roots"], "roots");
        same(&num(r.beta), &w["beta"], "beta");
        same(&nums(&e.lnphi(t, p, &y, r.z[0], Some(&r))), &w["lnphiL"], "lnphiL");
        same(&nums(&e.lnphi(t, p, &y, r.z[r.z.len() - 1], Some(&r))), &w["lnphiV"], "lnphiV");
        let d = e.departure(t, p, &y, r.z[0], Some(&r));
        same(&json!({ "H": d.h, "S": d.s }), &w["dep"], "departure");
        same(&json!({ "a": r.mx.a, "da": r.mx.da, "b": r.mx.b, "aij": r.mx.aij }), &w["mix"], "mix");
        let ll: Vec<bool> = r.z.iter().map(|z| e.liquid_like(*z, r.beta)).collect();
        assert_eq!(json!(ll), w["ll"]);
        let g: Vec<f64> = r.z.iter().map(|z| e.gibbs(t, p, &y, *z, &r)).collect();
        same(&nums(&g), &w["gibbs"], "gibbs");
        let ps = [e.psat(0, 200.0, None), e.psat(1, 300.0, None), e.psat(1, 1000.0, None)];
        same(&Value::Array(ps.iter().map(|p| p.map_or(Value::Null, num)).collect()), &w["psat"], "psat");
    }
    let cs = [[-1.0, 0.5, -0.05], [-3.0, 3.0, -1.0], [0.0, -3.0, 2.0], [1.0, 1.0, 1.0], [-2.5, 1.2, -0.1], [0.0, 0.0, 0.0]];
    for (i, c) in cs.iter().enumerate() {
        same(&nums(&cubic_roots(c[0], c[1], c[2])), &o["eos"]["cubic"][i], &format!("cubic {i}"));
    }
    let e = &o["errors"];
    assert_eq!(
        Thermo::new(&Opts { components: vec![CompSpec::Id("nope".into())], ..Opts::default() }).unwrap_err().0,
        e[0]["error"].as_str().unwrap()
    );
    assert_eq!(
        Thermo::new(&Opts { components: vec![CompSpec::Id("methane".into())], model: Some("bogus".into()), ..Opts::default() })
            .unwrap_err()
            .0,
        e[1]["error"].as_str().unwrap()
    );
    let pr =
        Thermo::new(&Opts { components: vec![CompSpec::Id("methane".into()), CompSpec::Id("propane".into())], ..Opts::default() }).unwrap();
    assert_eq!(pr.flash_ll(300.0, 1e5, &[0.5, 0.5]).unwrap_err().0, e[2]["error"].as_str().unwrap());
}

#[test]
fn packages_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/thermo_oracle.json")).unwrap();
    let defs = packages_defs();
    let mut calls = 0;
    for pk in o["packages"].as_array().unwrap() {
        let name = pk["name"].as_str().unwrap();
        let th = Thermo::new(&opts(&defs[name])).unwrap();
        for c in pk["calls"].as_array().unwrap() {
            let a = c["call"].as_array().unwrap();
            let z = |i: usize| fv(&a[i]);
            let f = |i: usize| as_f(&a[i]);
            let got: Value = match a[0].as_str().unwrap() {
                "index" => err_json(th.index(a[1].as_str().unwrap()), |i| json!(i)),
                "mwMix" => json!(th.mw_mix(&z(1))),
                "cpIgMix" => json!(th.cp_ig_mix(&z(1), f(2))),
                "psatIdeal0" => json!(th.psat_ideal(0, f(1))),
                "dHvap0" => json!(th.d_hvap(0, f(1))),
                "vLiq0" => json!(th.v_liq(0, f(1))),
                "rr" => {
                    let zz = &th_z(&defs[name]);
                    let k: Vec<f64> = (0..zz.len()).map(|i| 3.0 - 2.4 * i as f64 / 1f64.max(zz.len() as f64 - 1.0)).collect();
                    let (v, s) = th.rachford_rice(zz, &k);
                    json!({ "V": v, "state": s })
                }
                "phaseL" | "phaseV" => err_json(
                    th.phase(f(1), f(2), &z(3), if a[0] == "phaseL" { 'L' } else { 'V' }),
                    |p| json!({ "H": num(p.h), "S": num(p.s), "V": num(p.v), "Z": num(p.z), "liquidLike": p.liquid_like }),
                ),
                "lnK" => {
                    let (k, t) = th.ln_k(f(1), f(2), &z(3), &z(3));
                    json!({ "lnK": nums(&k), "trivial": t })
                }
                "stability" => err_json(th.stability(f(1), f(2), &z(3)), |s| match s {
                    Stability::Stable { root } => json!({ "stable": true, "root": num(root) }),
                    Stability::Unstable { trial, kind } => json!({ "stable": false, "trial": nums(&trial), "kind": kind.to_string() }),
                }),
                "flashPT" => err_json(th.flash_pt(f(1), f(2), &z(3), a[4].as_bool().unwrap()), |x| flash_json(&x)),
                "bubbleT" => err_json(th.bubble_t(&z(2), f(1), None), |s| sat_json(&s)),
                "dewT" => err_json(th.dew_t(&z(2), f(1), None), |s| sat_json(&s)),
                "bubbleT_guess" => err_json(th.bubble_t(&z(2), f(1), Some(300.0)), |s| sat_json(&s)),
                "bubbleP" => err_json(th.bubble_p(&z(2), f(1), None), |s| sat_json(&s)),
                "dewP" => err_json(th.dew_p(&z(2), f(1), None), |s| sat_json(&s)),
                "flashPH" => {
                    err_json(th.flash_ph(f(1), f(2), &z(3), Some(f(4)), TRange::default()), |x| x.as_ref().map_or(Value::Null, flash_json))
                }
                "flashPS" => {
                    err_json(th.flash_ps(f(1), f(2), &z(3), Some(f(4)), TRange::default()), |x| x.as_ref().map_or(Value::Null, flash_json))
                }
                "flashPVF" => err_json(th.flash_pvf(f(1), f(2), &z(3)), |x| x.as_ref().map_or(Value::Null, flash_json)),
                "pureProps" => err_json(
                    th.pure_props(a[1].as_str().unwrap(), f(2), f(3), None),
                    |p| json!({ "H": num(p.h), "S": num(p.s), "phase": p.phase, "source": p.source }),
                ),
                other => panic!("call {other}"),
            };
            // the oracle's own `flashPH` argument is the enthalpy of a flash; the result may be an `error` object in both
            same(&got, &c["result"], &format!("{name} {}", c["call"]));
            calls += 1;
        }
    }
    assert!(calls > 700, "{calls}");
}

fn th_z(d: &Value) -> Vec<f64> {
    fv(&d["z"])
}
fn packages_defs() -> Value {
    json!({
        "pr_c1c3": { "components": ["methane", "propane"], "model": "pr", "z": [0.4, 0.6] },
        "pr_hc3": { "components": ["nbutane", "npentane", "nhexane"], "model": "pr", "z": [0.3, 0.3, 0.4] },
        "pr_kij": { "components": ["co2", "methane"], "model": "pr", "kij": [[0, 0.1], [0.1, 0]], "z": [0.3, 0.7] },
        "srk_c1c4": { "components": ["methane", "nbutane"], "model": "srk", "z": [0.5, 0.5] },
        "pr_pure": { "components": ["propane"], "model": "pr", "z": [1] },
        "srk_water": { "components": ["water"], "model": "srk", "z": [1] },
        "ideal_bt": { "components": ["benzene", "toluene"], "model": "ideal", "z": [0.5, 0.5] },
        "ideal_pure": { "components": ["benzene"], "model": "ideal", "z": [1] },
        "nrtl_ew": { "components": ["ethanol", "water"], "model": "nrtl", "z": [0.4, 0.6], "params": { "a": [[0, -0.8], [3.5, 0]], "b": [[0, 250], [-600, 0]], "alpha": 0.3 } },
        "wilson_ma": { "components": ["methanol", "acetone"], "model": "wilson", "z": [0.5, 0.5], "params": { "a": [[0, -0.2], [0.1, 0]], "b": [[0, 120], [-100, 0]] } },
        "uniquac_ew": { "components": ["ethanol", "water"], "model": "uniquac", "z": [0.3, 0.7], "params": { "a": [[0, 0.3], [-0.2, 0]], "b": [[0, -80], [60, 0]], "r": [2.1055, 0.92], "q": [1.972, 1.4] } },
        "henry": { "components": ["co2", "water"], "model": "wilson", "z": [0.02, 0.98], "params": { "a": [[0, 0.2], [0.1, 0]], "b": [[0, 50], [50, 0]] }, "henry": { "co2": { "H298bar": 1670, "dlnHdInvT": 2400 } } },
        "lle": { "components": ["water", "nhexane"], "model": "nrtl", "z": [0.5, 0.5], "params": { "a": [[0, 4.5], [4.5, 0]], "b": [[0, 0], [0, 0]], "alpha": 0.2 } },
    })
}
