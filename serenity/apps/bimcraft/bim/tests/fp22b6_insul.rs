//! insul.js (insul.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in data/insul_oracle.json by:
//!   node tests/oracle_js/insul.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::insul::*;
use common_e::load;
use serde_json::{Value as J, json};

fn f(v: &J) -> f64 {
    match v {
        J::Null => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn near(a: f64, b: f64, what: &str) {
    if b.is_nan() || b.is_infinite() {
        // the oracle file writes any non-finite number as null
        assert!(!a.is_finite(), "{what}: {a} vs {b}");
    } else {
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{what}: {a} vs {b}");
    }
}

#[test]
fn constants_and_ratings_match() {
    let d = load("insul_oracle.json");
    let c = &d["consts"];
    let arr = |k: &str| -> Vec<f64> { c[k].as_array().unwrap().iter().map(f).collect() };
    assert_eq!(arr("THIRD_OCTAVES"), THIRD_OCTAVES);
    assert_eq!(arr("REF_AIRBORNE"), REF_AIRBORNE);
    assert_eq!(arr("REF_IMPACT"), REF_IMPACT);
    assert_eq!(arr("SPECTRUM_1"), SPECTRUM_1);
    assert_eq!(arr("SPECTRUM_2"), SPECTRUM_2);
    for (k, rho, e, nu) in MATERIALS {
        let m = &c["MATERIALS"][k];
        assert_eq!((f(&m["rho"]), f(&m["E"]), f(&m["nu"])), (rho, e, nu), "{k}");
    }
    let (mut ok, mut err) = (0, 0);
    for x in d["air"].as_array().unwrap() {
        let r = airborne_rating(&x["in"]);
        match (&r, &x["out"]["ok"], &x["out"]["err"]) {
            (Ok(a), o, _) if !o.is_null() => {
                ok += 1;
                for (name, got, key) in [
                    ("Rw", a.rw, "Rw"),
                    ("C", a.c, "C"),
                    ("Ctr", a.ctr, "Ctr"),
                    ("shift", a.shift, "shift"),
                    ("sum", a.sum_unfavourable, "sumUnfavourable"),
                ] {
                    near(got, f(&o[key]), &format!("air {name} {}", x["in"]));
                }
            }
            (Err(e), _, o) if !o.is_null() => {
                err += 1;
                assert_eq!(json!(e), *o);
            }
            _ => panic!("air {}: {r:?} vs {}", x["in"], x["out"]),
        }
    }
    assert!(ok > 40 && err > 5, "{ok} {err}");
    for x in d["imp"].as_array().unwrap() {
        let r = impact_rating(&x["in"]);
        match (&r, &x["out"]["ok"], &x["out"]["err"]) {
            (Ok(a), o, _) if !o.is_null() => {
                for (name, got, key) in
                    [("Lnw", a.lnw, "Lnw"), ("CI", a.ci, "CI"), ("shift", a.shift, "shift"), ("sum", a.sum_unfavourable, "sumUnfavourable")]
                {
                    near(got, f(&o[key]), &format!("imp {name} {}", x["in"]));
                }
            }
            (Err(e), _, o) if !o.is_null() => assert_eq!(json!(e), *o),
            _ => panic!("imp {}: {r:?} vs {}", x["in"], x["out"]),
        }
    }
}

#[test]
fn mass_law_matches() {
    let d = load("insul_oracle.json");
    for x in d["law"].as_array().unwrap() {
        near(mass_law_r(f(&x["m"]), f(&x["f"])), f(&x["out"]), "massLawR");
    }
    for (c, b) in d["crit"].as_array().unwrap().iter().zip(d["bands"].as_array().unwrap()) {
        let p = &c["p"];
        let panel = Panel { rho: f(&p["rho"]), e: f(&p["E"]), nu: p.get("nu").map_or(0.2, f), h: f(&p["h"]) };
        near(critical_frequency(&panel), f(&c["out"]), "fc");
        let got = mass_law_bands(&panel);
        let o = &b["out"];
        near(got.fc, f(&o["fc"]), "fc2");
        near(got.m, f(&o["m"]), "m");
        for ((fr, r), w) in got.bands.iter().zip(o["bands"].as_array().unwrap()) {
            assert_eq!(*fr, f(&w["f"]));
            match r {
                Some(v) => near(*v, f(&w["R"]), "R"),
                None => assert!(w["R"].is_null(), "{w}"),
            }
        }
    }
}
