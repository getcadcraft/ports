//! mep/duct-fan.js (duct_fan.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/duct_fan_oracle.json by:
//!   node tests/oracle_js/duct_fan.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::BTreeMap;

use cc_bim::duct_fan::*;
use cc_bim::mep_network::{Seg, Tree};
use common_e::{close, load};
use serde_json::{Value as J, json};

/// The kit's `"$NaN"` / `"$Inf"` strings are `null` in the oracle files (JSON has no non-finite numbers).
fn norm(v: &J) -> J {
    match v {
        J::String(s) if s.starts_with('$') => J::Null,
        J::Array(a) => J::Array(a.iter().map(norm).collect()),
        J::Object(o) => J::Object(o.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
        other => other.clone(),
    }
}
fn same(got: &J, want: &J, what: &str) {
    close(&norm(got), want, what);
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn design(v: &J) -> Option<Design> {
    if v.is_null() { None } else { Some(Design { q_lps: f(&v["qLps"]), p_pa: f(&v["pPa"]) }) }
}

#[test]
fn clean_fan_and_curve_match() {
    let d = load("duct_fan_oracle.json");
    let mut errs = 0;
    for c in d["clean"].as_array().unwrap() {
        match clean_fan(&c["in"]) {
            Ok(g) => {
                let o = &c["out"];
                assert!(o.get("error").is_none(), "{c}");
                same(&json!({"points": g.points, "shutoffPa": g.shutoff_pa, "effPct": g.eff_pct}), o, &format!("clean {}", c["in"]));
            }
            Err(e) => {
                errs += 1;
                assert_eq!(json!(e), c["out"]["error"], "{c}");
            }
        }
    }
    assert!(errs > 8);
    let sample = |c: &FanCurve, o: &J| {
        let samples: Vec<J> = [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0, 1.2, -0.1]
            .iter()
            .map(|fr| {
                let q = c.q_min + (c.q_max - c.q_min) * fr;
                json!([q, c.p(q)])
            })
            .collect();
        let mut j = c.to_json();
        j["samples"] = J::Array(samples);
        // points typed as text ("0") stay text in the JavaScript's raw path: the numbers they read as are compared
        let mut want = o.clone();
        if let Some(ps) = want["points"].as_array_mut() {
            for p in ps {
                if let Some(a) = p.as_array_mut() {
                    for x in a {
                        if let Some(t) = x.as_str() {
                            *x = json!(t.parse::<f64>().unwrap_or(f64::NAN));
                        }
                    }
                }
            }
        }
        same(&j, &want, "curve");
    };
    let (mut ok, mut threw) = (0, 0);
    for c in d["curve"].as_array().unwrap().iter().chain(d["curveRaw"].as_array().unwrap()) {
        let got = fan_curve_json(&c["in"]);
        if c["out"].is_null() {
            assert!(got.is_none(), "{c}");
        } else if c["out"].get("threw").is_some() {
            threw += 1;
            assert!(got.is_none(), "{c}");
        } else {
            ok += 1;
            sample(&got.unwrap_or_else(|| panic!("{c}")), &c["out"]);
        }
    }
    assert!(ok > 12 && threw > 1, "{ok} {threw}");
    for m in d["meet"].as_array().unwrap() {
        let curve = fan_curve_json(&m["fan"]).unwrap();
        let got = meet(&curve, f(&m["k"]));
        same(&json!({"status": got.status, "q": got.q, "p": got.p}), &m["out"], &format!("meet {} {}", m["fan"], m["k"]));
    }
}

#[test]
fn working_point_and_compare_match() {
    let d = load("duct_fan_oracle.json");
    let mut oks = 0;
    for w in d["wp"].as_array().unwrap() {
        match working_point(&w["fan"], design(&w["design"]).as_ref()) {
            Ok(g) => {
                oks += 1;
                let mut want = w["out"].clone();
                if let Some(o) = want.as_object_mut() {
                    o.remove("curve");
                }
                same(&g.to_json(), &want, &format!("wp {} {}", w["fan"], w["design"]));
            }
            Err(k) => assert_eq!(json!({"ok": false, "key": k}), w["out"], "{w}"),
        }
    }
    assert!(oks > 40);
    for c in d["cmp"].as_array().unwrap() {
        let got = compare_fans(&c["list"], design(&c["design"]).as_ref());
        same(&got.to_json(), &c["out"], &format!("cmp {}", c["list"]));
    }
}

fn tree_of(v: &J) -> Tree {
    let mut t = Tree { root: v["root"].as_str().unwrap().to_string(), ..Default::default() };
    for s in v["segs"].as_array().unwrap() {
        let seg = Seg {
            id: s["id"].as_str().unwrap().into(),
            a: s["a"].as_str().unwrap().into(),
            b: s["b"].as_str().unwrap().into(),
            run: String::new(),
            verts: vec![],
            length: 0.0,
            dz: 0.0,
            bends: vec![],
            valves: vec![],
        };
        t.children.entry(seg.a.clone()).or_default().push(seg.id.clone());
        t.seg_of.insert(seg.id.clone(), seg);
    }
    let _ = BTreeMap::<String, String>::new();
    t
}

#[test]
fn balance_matches() {
    let d = load("duct_fan_oracle.json");
    let mut oks = 0;
    for c in d["bal"].as_array().unwrap() {
        let r = &c["res"];
        let tree = tree_of(&r["tree"]);
        let segs: Vec<BalSeg> = r["segs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| BalSeg {
                id: s["id"].as_str().unwrap().into(),
                flow: f(&s["flow"]),
                dp: f(&s["dp"]),
                damper_volume_pa: s["inline"]
                    .as_array()
                    .map(|a| a.iter().filter(|p| p["kind"] == "damper-volume").map(|p| f(&p["pa"])).collect())
                    .unwrap_or_default(),
            })
            .collect();
        let terms: Vec<BalTerm> = r["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| BalTerm {
                key: t["key"].as_str().unwrap().into(),
                node: t["node"].as_str().unwrap().into(),
                label: t["label"].as_str().map(str::to_string),
                lps: f(&t["lps"]),
                dp: f(&t["dp"]),
                reached: t["reached"].as_bool(),
                term_pa: t["termPa"].as_f64(),
                damper_pa: t["damperPa"].as_f64().unwrap_or(0.0),
                path: t["path"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default(),
            })
            .collect();
        let inp = BalInput {
            tree: &tree,
            segs: &segs,
            terminals: &terms,
            has_critical: r["critical"].as_bool().unwrap(),
            equip_dp: r["equipDp"].as_f64().unwrap_or(f64::NAN),
        };
        // `Number(o.termDpPa) || 0`
        let term_dp = match &c["opt"]["termDpPa"] {
            J::Null => 0.0,
            J::String(s) => s.parse::<f64>().unwrap_or(0.0),
            v => f(v),
        };
        let got = balance(&inp, c["opt"].get("fan"), term_dp);
        match got {
            Ok(b) => {
                oks += 1;
                same(&b.to_json(), &c["out"], "balance");
            }
            Err(k) => assert_eq!(json!({"ok": false, "key": k}), c["out"]),
        }
    }
    assert!(oks >= 10);
}
