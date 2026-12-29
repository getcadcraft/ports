//! soft/formula.js against the JS run under node. Oracle data: tests/data/soft_formula_oracle.json, made with
//! `MC_APP=<ModelCraft 0.17.0 app folder> node o_formula.mjs soft_formula_oracle.json` (o_formula.mjs imports soft/formula.js of ModelCraft 0.17.0, reads 136 texts:
//! every function and operator, numbers in odd shapes, every error code, texts at the length, depth, node, name and argument limits, non-ASCII and non-BMP
//! characters, evaluates the readable ones at six points with six sets of parameter values, and calls `starter` for every id and twelve box sizes).

use cc_m3d::soft_formula::{STARTERS, is_name, is_reserved, read_formula, starter};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
/// A number the oracle wrote: a JSON number or '@nan' / '@inf' / '@-inf'.
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::String(_) => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn same(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || close(a, b)
}

#[test]
fn formulas_read_and_work_as_the_js_reads_them() {
    let o: Value = serde_json::from_str(include_str!("data/soft_formula_oracle.json")).expect("oracle");
    let pts = [[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [-1.5, 0.25, 4.0], [0.1, -0.7, 0.9], [100.0, -100.0, 50.0], [1e10, 1.0, 1.0]];
    let vals: [&[f64]; 6] = [
        &[],
        &[1.0],
        &[0.5, 2.0, -3.0],
        &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0],
        &[f64::NAN, f64::INFINITY, 1.0],
        &[2.0, 0.3, 1.5, 0.8, 7.0, 3.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    ];
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 136);
    let (mut oks, mut errs, mut evals) = (0, 0, 0);
    for c in &cases {
        let text = c["text"].as_str().unwrap_or("");
        let got = read_formula(text);
        if c["ok"] == Value::Bool(true) {
            let f = got.unwrap_or_else(|e| panic!("{text:?}: {e:?}"));
            let names: Vec<&str> = c["names"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("")).collect()).unwrap_or_default();
            assert_eq!(f.names.iter().map(String::as_str).collect::<Vec<_>>(), names, "{text:?}");
            for (vi, v) in vals.iter().enumerate() {
                let g = f.make(v);
                for (pi, p) in pts.iter().enumerate() {
                    let want = num(&c["ev"][vi][pi]);
                    let have = g(p[0], p[1], p[2]);
                    assert!(same(have, want), "{text:?} values {vi} point {pi}: {have} {want}");
                    evals += 1;
                }
            }
            oks += 1;
        } else {
            let e = match got {
                Err(e) => e,
                Ok(_) => panic!("{text:?} should not read"),
            };
            assert_eq!(e.code, c["error"]["code"].as_str().unwrap_or(""), "{text:?}");
            assert_eq!(e.pos as i64, c["error"]["pos"].as_i64().unwrap_or(-1), "{text:?}");
            let units: Vec<u16> =
                c["error"]["nameUnits"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect()).unwrap_or_default();
            assert_eq!(e.name, String::from_utf16_lossy(&units), "{text:?}");
            errs += 1;
        }
    }
    assert!(oks >= 70 && errs >= 50 && evals >= 2000, "{oks} {errs} {evals}");
    for r in o["reserved"].as_array().cloned().unwrap_or_default() {
        assert_eq!(is_reserved(r[0].as_str().unwrap_or("")), r[1] == Value::Bool(true), "{r}");
    }
    for r in o["nameRe"].as_array().cloned().unwrap_or_default() {
        assert_eq!(is_name(r[0].as_str().unwrap_or("")), r[1] == Value::Bool(true), "{r}");
    }
}

#[test]
fn the_ready_formulas_follow_the_box() {
    let o: Value = serde_json::from_str(include_str!("data/soft_formula_oracle.json")).expect("oracle");
    let ids: Vec<&str> = o["ids"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("")).collect()).unwrap_or_default();
    assert_eq!(ids, STARTERS.to_vec());
    let rows = o["starters"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 12 * 12);
    for r in &rows {
        let (id, s) = (r["id"].as_str().unwrap_or(""), num(&r["s"]));
        let got = starter(id, s);
        let w = &r["v"];
        let tag = format!("{id} {s}");
        assert_eq!(got.expr, w["expr"].as_str().unwrap_or(""), "{tag}");
        assert!(same(got.scale, num(&w["scale"])), "{tag}: scale {} {}", got.scale, w["scale"]);
        let wp = w["params"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.params.len(), wp.len(), "{tag}");
        for (g, p) in got.params.iter().zip(&wp) {
            assert_eq!(g.name, p["name"].as_str().unwrap_or(""), "{tag}");
            for (a, k) in [(g.value, "value"), (g.min, "min"), (g.max, "max")] {
                assert!(same(a, num(&p[k])), "{tag}: {} {k} {a} {}", g.name, p[k]);
            }
        }
    }
}
