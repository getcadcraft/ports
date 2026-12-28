//! dapped.js and cope.js against the JS run under node. Oracle data: tests/data/dapped_oracle.json, made with
//! `node --import ./reg.mjs o_dapped.mjs dapped_oracle.json` (o_dapped.mjs imports app/dapped.js and app/cope.js of DetailCraft
//! 0.17.0 and runs them on chosen, hostile and pseudo-random inputs; reg.mjs only stands in for the i18n module that rebar.js
//! pulls in). NaN and infinities are written as the strings "@nan", "@inf", "@-inf".

use cc_detail::cope::{self, Cope};
use cc_detail::dapped::{self, Dapped};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/dapped_oracle.json")).unwrap_or(Value::Null)
}
fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn same(a: f64, b: &Value, what: &str) {
    assert!(close(a, n(b)), "{what}: {a} vs {b}");
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// The JS object against the Rust end: every key, in order, numbers to 1e-9.
fn same_end(got: &Dapped, want: &Value, what: &str) {
    let g = got.to_value();
    let (go, wo) = (g.as_object().cloned().unwrap_or_default(), want.as_object().cloned().unwrap_or_default());
    let gk: Vec<&String> = go.keys().collect();
    let wk: Vec<&String> = wo.keys().collect();
    assert_eq!(gk, wk, "{what}: keys");
    for (k, w) in &wo {
        match (&go[k], w) {
            (Value::String(a), Value::String(b)) => assert_eq!(a, b, "{what}: {k}"),
            (Value::Object(a), Value::Object(b)) => assert_eq!(a, b, "{what}: {k}"),
            (a, b) => same(a.as_f64().unwrap_or(f64::NAN), b, &format!("{what}: {k}")),
        }
    }
}

#[test]
fn defaults_clean_and_lists() {
    let o = oracle();
    for (i, u) in [Some("us"), Some("si"), None, Some("x")].into_iter().enumerate() {
        let mut d = dapped::dapped_defaults(u);
        // the JS defaults carry no id or name
        d.id.clear();
        let mut want = o["defaults"][i].clone();
        if let Value::Object(m) = &mut want {
            m.insert("id".into(), "".into());
            m.insert("name".into(), "".into());
            let units = m.remove("units");
            let mut nm = serde_json::Map::new();
            nm.insert("id".into(), "".into());
            nm.insert("name".into(), "".into());
            if let Some(u) = units {
                nm.insert("units".into(), u);
            }
            for (k, v) in m.iter() {
                if !nm.contains_key(k) {
                    nm.insert(k.clone(), v.clone());
                }
            }
            *m = nm;
        }
        // key order of the defaults differs from a cleaned end's (units first, then lengths): compare by key
        let g = d.to_value();
        for (k, w) in want.as_object().cloned().unwrap_or_default() {
            if k == "id" || k == "name" {
                continue;
            }
            match (&g[&k], &w) {
                (Value::String(a), Value::String(b)) => assert_eq!(a, b),
                (a, b) => same(a.as_f64().unwrap_or(f64::NAN), b, &k),
            }
        }
    }
    let cleaned = arr(&o["clean"]);
    assert_eq!(cleaned.len(), 15);
    let mut some = 0;
    for c in &cleaned {
        let i = &c["in"];
        match (dapped::clean_dapped(i), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                same_end(&g, w, &i.to_string());
                some += 1;
            }
            (None, w) => panic!("{i}: none vs {w}"),
        }
    }
    assert!(some >= 9);
    let l = &o["list"];
    let got = dapped::clean_dapped_list(&Value::Array(arr(&l["in"])));
    let want = arr(&l["out"]);
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want.iter()) {
        same_end(g, w, "list");
    }
    assert!(dapped::clean_dapped_list(&Value::String("x".into())).is_empty());
    let ids: Vec<String> =
        dapped::clean_dapped_list(&Value::Array((0..60).map(|i| serde_json::json!({ "id": format!("e{i}") })).collect()))
            .iter()
            .map(|e| e.id.clone())
            .collect();
    let want: Vec<String> = arr(&o["list3"]["out"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
    assert_eq!(ids, want);
    assert_eq!(ids.len(), 50);
    for h in arr(&o["host"]) {
        let got = dapped::clean_dap_host(&h["in"]);
        match (got, &h["out"]) {
            (None, Value::Null) => {}
            (Some((el, end)), w) => {
                assert_eq!(el, w["el"].as_str().unwrap_or(""));
                assert_eq!(end, w["end"].as_str().unwrap_or(""));
            }
            (g, w) => panic!("{:?} vs {w}", g),
        }
    }
    for c in arr(&o["conv"]) {
        let i = arr(&c["in"]);
        let (v, k, u) = (n(&i[0]), i[1].as_str().unwrap_or(""), i[2].as_str().unwrap_or(""));
        same(dapped::to_shown(v, k, u), &c["toShown"], "toShown");
        same(dapped::from_shown(v, k, u), &c["fromShown"], "fromShown");
        assert_eq!(dapped::num(v, k, u), c["num"].as_str().unwrap_or(""));
        assert_eq!(dapped::shown(v, k, u), c["shown"].as_str().unwrap_or(""));
    }
}

fn q_eq(got: &[(&'static str, (f64, &'static str))], want: &Value, what: &str) {
    let w = want.as_object().cloned().unwrap_or_default();
    assert_eq!(got.len(), w.len(), "{what}: q");
    for ((k, (v, kind)), (wk, wv)) in got.iter().zip(w.iter()) {
        assert_eq!(k, wk);
        same(*v, &wv[0], what);
        assert_eq!(*kind, wv[1].as_str().unwrap_or(""));
    }
}
fn check_eq(c: &dapped::Check, w: &Value, what: &str) {
    assert_eq!(c.id, w["id"].as_str().unwrap_or(""));
    assert_eq!(c.clause, w["clause"].as_str().unwrap_or(""));
    assert_eq!(c.unit, w["unit"].as_str().unwrap_or(""));
    assert_eq!(c.status, w["status"].as_str().unwrap_or(""), "{what}");
    same(c.demand, &w["demand"], what);
    same(c.capacity, &w["capacity"], what);
    same(c.ratio, &w["ratio"], what);
    if let Some(f) = c.formula {
        assert_eq!(f, w["vars"]["formula"].as_str().unwrap_or(""));
    }
    if let Some(ad) = c.ad {
        same(ad, &w["vars"]["ad"], what);
    }
    q_eq(&c.q, &w["q"], what);
}

#[test]
fn checks_and_drawings() {
    let o = oracle();
    let rows = arr(&o["checks"]);
    assert!(rows.len() > 40);
    let (mut ok, mut errs) = (0, 0);
    for (i, r) in rows.iter().enumerate() {
        let end = dapped::clean_dapped(&r["end"]).expect("an end");
        let what = format!("end {i}");
        match dapped::check_dapped(&end) {
            Err(e) => {
                assert_eq!(r["err"].as_str(), Some(e.as_str()), "{what}");
                errs += 1;
            }
            Ok(res) => {
                assert!(r["err"].is_null(), "{what}");
                let w = &r["result"];
                let wc = arr(&w["checks"]);
                assert_eq!(res.checks.len(), wc.len());
                for (c, wv) in res.checks.iter().zip(wc.iter()) {
                    check_eq(c, wv, &what);
                }
                let wl = arr(&w["limits"]);
                assert_eq!(res.limits.len(), wl.len(), "{what}");
                for (c, wv) in res.limits.iter().zip(wl.iter()) {
                    check_eq(c, wv, &what);
                }
                let f = &res.figures;
                let wf = &w["figures"];
                for (g, k) in [
                    (f.d, "d"),
                    (f.nu, "Nu"),
                    (f.as_, "As"),
                    (f.af, "Af"),
                    (f.an, "An"),
                    (f.avf, "Avf"),
                    (f.ah, "Ah"),
                    (f.ash, "Ash"),
                    (f.ld_nib, "ldNib"),
                    (f.ld_han, "ldHan"),
                    (f.xh, "xh"),
                ] {
                    same(g, &wf[k], k);
                }
                assert_eq!(f.raised_nu, wf["raisedNu"].as_bool().unwrap_or(false));
                for (figs, key, words) in [(Some(f), "drawing", vec![("hangers", "H"), ("crack", "C")]), (None, "drawing0", vec![])] {
                    let d = dapped::dapped_drawing(&end, figs, &words);
                    let wd = &r[key];
                    same(d.w, &wd["w"], "w");
                    same(d.h, &wd["h"], "h");
                    let wp = arr(&wd["paths"]);
                    assert_eq!(d.paths.len(), wp.len(), "{what} {key}");
                    for (p, wv) in d.paths.iter().zip(wp.iter()) {
                        assert_eq!(p.k, wv["k"].as_str().unwrap_or(""));
                        assert_eq!(p.d, wv["d"].as_str().unwrap_or(""), "{what} {key}");
                    }
                    let wt = arr(&wd["texts"]);
                    assert_eq!(d.texts.len(), wt.len());
                    for (t, wv) in d.texts.iter().zip(wt.iter()) {
                        same(t.x, &wv["x"], "tx");
                        same(t.y, &wv["y"], "ty");
                        assert_eq!(t.s, wv["s"].as_str().unwrap_or(""));
                        assert_eq!(t.a, wv["a"].as_str().unwrap_or(""));
                    }
                }
                ok += 1;
            }
        }
    }
    assert!(ok >= 40 && errs >= 2, "{ok} {errs}");
}

#[test]
fn cope_inside_corner() {
    let o = oracle();
    for r in arr(&o["cope"]) {
        let c = &r["c"];
        let cp = Cope {
            length: n(&c["length"]),
            depth: n(&c["depth"]),
            depth_in: c.get("depthIn").map_or(f64::NAN, n),
            r: c.get("r").map_or(f64::NAN, n),
        };
        same(cope::cope_in(&cp), &r["in"], "in");
        same(cope::cope_r_max(&cp), &r["rmax"], "rmax");
        assert_eq!(cope::cope_sloped(&cp), r["sloped"].as_bool().unwrap_or(false));
        for (s, w) in [0.0, 30.0, 75.0, 150.0, -10.0, 400.0].iter().zip(arr(&r["at"]).iter()) {
            same(cope::cope_depth_at(&cp, *s), w, "at");
        }
    }
    for c in arr(&o["fillet"]) {
        let i = arr(&c["in"]);
        let pts: Vec<[f64; 2]> = arr(&i[0]).iter().map(|p| [n(&p[0]), n(&p[1])]).collect();
        let radii: Option<Vec<f64>> = if i[1].is_null() { None } else { Some(arr(&i[1]).iter().map(n).collect()) };
        let got = cope::fillet_loop(&pts, radii.as_deref());
        let want = arr(&c["out"]);
        assert_eq!(got.len(), want.len(), "{:?}", c["in"]);
        for (g, w) in got.iter().zip(want.iter()) {
            let w = arr(w);
            assert_eq!(g.len(), w.len());
            for (a, b) in g.iter().zip(w.iter()) {
                same(*a, b, "fillet");
            }
        }
    }
    let (mut out, mut rr) = (Vec::new(), Vec::new());
    cope::push_notch(&mut out, &mut rr, &Cope { length: 0.0, depth: 0.0, depth_in: f64::NAN, r: 4.0 }, [0.0, 0.0], [5.0, 5.0], [10.0, 0.0]);
    cope::push_notch(&mut out, &mut rr, &Cope { length: 0.0, depth: 0.0, depth_in: f64::NAN, r: -1.0 }, [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]);
    cope::push_notch(
        &mut out,
        &mut rr,
        &Cope { length: 0.0, depth: 0.0, depth_in: f64::NAN, r: f64::NAN },
        [1.0, 1.0],
        [2.0, 2.0],
        [3.0, 3.0],
    );
    let wr = arr(&o["notch"]["rr"]);
    assert_eq!(rr.len(), wr.len());
    for (a, b) in rr.iter().zip(wr.iter()) {
        same(*a, b, "rr");
    }
    assert_eq!(out.len(), 9);
}
