//! asbuilt.js (0.17.0): the three checks, their words, tables and CSV, against the module run under Node:
//!   node ab_oracle.mjs > tests/data/asbuilt_oracle.json
//! (two alignments with a profile, a design surface, a pipe network, pseudo-random surveyed points from a fixed seed, points exactly
//! on a tolerance, one shot or two at the ends of a pipe; `asBuiltSheets` stands on plot.js and is not in the crate.)

mod oracle_util;
use cc_civil::alignment::{Pi, build_alignment};
use cc_civil::asbuilt as ab;
use cc_civil::js;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/asbuilt_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// A JS number in the oracle (`$Inf` for Infinity); null is a value that is not a number.
fn n(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(js::number(Some(v))) }
}
fn nn(v: &Value) -> f64 {
    n(v).unwrap_or(f64::NAN)
}
fn alignment(a: &Value) -> cc_civil::alignment::Alignment {
    let pis: Vec<Pi> = list(&a["pis"]).iter().map(cc_civil::alignment::read_pi).collect();
    build_alignment(&pis, nn(&a["start"]))
}
fn level(sta: f64) -> Option<f64> {
    if sta > 1400.0 { None } else { Some(100.0 + 0.01 * (sta - 1000.0)) }
}
fn surface(x: f64, y: f64) -> Option<f64> {
    if x < 0.0 { None } else { Some(50.0 + 0.02 * x - 0.01 * y) }
}
fn tol(t: &Value) -> ab::Tol {
    let g = |k: &str| t.get(k).map_or(f64::NAN, nn);
    ab::Tol {
        tol_h: g("tolH"),
        tol_v: g("tolV"),
        reach: g("reach"),
        tol_inv: g("tolInv"),
        end_reach: g("endReach"),
        tol_fall: g("tolFall"),
    }
}
/// The oracle writes Infinity as a text; the results hold the numbers as the module's JSON form does.
fn same(want: &Value, got: &Value, what: &str) {
    assert_same(want, got, what);
}

#[test]
fn string_and_surface() {
    let o = oracle();
    let i = &o["in"];
    let als: Vec<_> = list(&i["als"]).iter().map(alignment).collect();
    let pts: Vec<Vec<Value>> = list(&i["pts"]).iter().map(list).collect();
    let tols = list(&i["stringTols"]);
    let mut got = Vec::new();
    for k in 0..2 {
        for t in &tols {
            let lv: &dyn Fn(f64) -> Option<f64> = if k == 0 { &level } else { &|_| None };
            got.push(ab::check_string(&als[k], &pts[k], lv, nn(&t["tolH"]), nn(&t["tolV"]), nn(&t["reach"])).to_value(false));
        }
    }
    same(&o["string"], &json!(got), "checkString");
    same(
        &o["stringDefaultReach"],
        &ab::check_string(&als[0], &pts[0], &level, 5.0, 1.0, f64::INFINITY).to_value(false),
        "checkString default reach",
    );
    let got: Vec<Value> = list(&i["surfaceTols"]).iter().map(|t| ab::check_surface(&pts[0], &surface, nn(t)).to_value(false)).collect();
    same(&o["surface"], &json!(got), "checkSurface");
    let on = [json!({ "n": 1, "x": 5, "y": 5, "z": surface(5.0, 5.0).unwrap_or(0.0) + 0.5 })];
    same(&o["exact"], &ab::check_surface(&on, &surface, 0.5).to_value(false), "a difference exactly on its tolerance passes");
    assert_eq!(o["exact"]["sum"]["pass"], json!(1));
}

#[test]
fn drain() {
    let o = oracle();
    let i = &o["in"];
    let pts = list(&i["drainPts"]);
    let got: Vec<Value> = list(&i["drainTols"]).iter().map(|t| ab::check_drain(&i["net"], &pts, &tol(t)).to_value(true)).collect();
    same(&o["drain"], &json!(got), "checkDrain");
    let t0 = tol(&i["drainTols"][0]);
    same(&o["drainEmpty"][0], &ab::check_drain(&Value::Null, &pts, &t0).to_value(true), "checkDrain no network");
    same(&o["drainEmpty"][1], &ab::check_drain(&json!({ "structures": [], "pipes": [] }), &[], &t0).to_value(true), "checkDrain empty");
    let t1 = ab::Tol { reach: 5.0, end_reach: 10.0, tol_inv: 0.05, tol_h: 0.3, tol_fall: 0.1, ..Default::default() };
    let got: Vec<Value> = list(&i["fallCases"]).iter().map(|c| ab::check_drain(&i["fallNet"], &list(c), &t1).to_value(true)).collect();
    same(&o["falls"], &json!(got), "falls");
}

#[test]
fn words_tables_and_csv() {
    let o = oracle();
    let i = &o["in"];
    let nums: Vec<Option<f64>> = list(&i["nums"]).iter().map(n).collect();
    same(&o["signed"], &json!(nums.iter().map(|v| json!([ab::signed(*v, "ft"), ab::signed(*v, "m")])).collect::<Vec<_>>()), "signed");
    same(&o["offText"], &json!(nums.iter().map(|v| json!([ab::off_text(*v, "ft"), ab::off_text(*v, "m")])).collect::<Vec<_>>()), "offText");
    // rebuild the rows the words are made from
    let als: Vec<_> = list(&i["als"]).iter().map(alignment).collect();
    let pts: Vec<Vec<Value>> = list(&i["pts"]).iter().map(list).collect();
    let dp = list(&i["drainPts"]);
    let tols = list(&i["stringTols"]);
    let mut strings = Vec::new();
    for k in 0..2 {
        for t in &tols {
            let lv: &dyn Fn(f64) -> Option<f64> = if k == 0 { &level } else { &|_| None };
            strings.push(ab::check_string(&als[k], &pts[k], lv, nn(&t["tolH"]), nn(&t["tolV"]), nn(&t["reach"])));
        }
    }
    let drains: Vec<ab::Checked> = list(&i["drainTols"]).iter().map(|t| ab::check_drain(&i["net"], &dp, &tol(t))).collect();
    let t1 = ab::Tol { reach: 5.0, end_reach: 10.0, tol_inv: 0.05, tol_h: 0.3, tol_fall: 0.1, ..Default::default() };
    let falls: Vec<ab::Checked> = list(&i["fallCases"]).iter().map(|c| ab::check_drain(&i["fallNet"], &list(c), &t1)).collect();
    let surf0 = ab::check_surface(&pts[0], &surface, 0.05);
    let rows: Vec<&ab::Row> = strings.iter().flat_map(|r| &r.rows).chain(drains.iter().flat_map(|r| &r.rows)).chain(&surf0.rows).collect();
    same(&o["resultText"], &json!(rows.iter().map(|r| ab::result_text(r)).collect::<Vec<_>>()), "resultText");
    let fl: Vec<&ab::Fall> = drains.iter().flat_map(|r| &r.falls).chain(falls.iter().flat_map(|r| &r.falls)).collect();
    same(&o["fallText"], &json!(fl.iter().map(|f| ab::fall_text(f)).collect::<Vec<_>>()), "fallText");
    let z = ab::Sum { total: 0, pass: 0, fail: 0, none: 0 };
    same(
        &o["sumText"],
        &json!([ab::sum_text(z), ab::sum_text(ab::Sum { total: 12, pass: 7, fail: 3, none: 2 }), ab::sum_text(strings[0].sum)]),
        "sumText",
    );
    let mut cols = Vec::new();
    for kind in ["string", "surface", "drain"] {
        for units in ["ft", "m"] {
            let c = ab::columns(kind, units);
            let src = match kind {
                "string" => &strings[0],
                "surface" => &surf0,
                _ => &drains[0],
            };
            cols.push(json!({ "kind": kind, "units": units, "heads": c.iter().map(|c| json!([c.h, c.w, c.a])).collect::<Vec<_>>(),
                "cells": src.rows.iter().map(|r| c.iter().map(|c| (c.get)(r)).collect::<Vec<_>>()).collect::<Vec<_>>() }));
        }
    }
    same(&o["columns"], &json!(cols), "columns");
    let fcs: Vec<Value> = ["ft", "m"]
        .iter()
        .map(|units| {
            let c = ab::fall_columns(units);
            let fs: Vec<&ab::Fall> = drains[0].falls.iter().chain(&falls[0].falls).chain(&falls[1].falls).collect();
            json!({ "units": units, "heads": c.iter().map(|c| json!([c.h, c.w, c.a])).collect::<Vec<_>>(), "cells": fs.iter().map(|f| c.iter().map(|c| (c.get)(f)).collect::<Vec<_>>()).collect::<Vec<_>>() })
        })
        .collect();
    // a pipe with no name: the JS cell is undefined (the oracle's null); here it reads as the text the CSV writes
    let mut want = o["fallColumns"].clone();
    for set in want.as_array_mut().into_iter().flatten() {
        for row in set["cells"].as_array_mut().into_iter().flatten() {
            if row[0].is_null() {
                row[0] = json!("undefined");
            }
        }
    }
    same(&want, &json!(fcs), "fallColumns");
    let tl = tol(&i["tol"]);
    let tt: Vec<String> = [("string", "ft"), ("string", "m"), ("drain", "ft"), ("drain", "m"), ("surface", "ft"), ("surface", "m")]
        .iter()
        .map(|(k, u)| ab::tol_text(k, &tl, u))
        .collect();
    same(&o["tolText"], &json!(tt), "tolText");
    same(
        &o["tolTextInf"],
        &json!(ab::tol_text("string", &ab::Tol { tol_h: 1.0, tol_v: 1.0, reach: f64::INFINITY, ..Default::default() }, "ft")),
        "tolText infinity",
    );
    let mut csv = Vec::new();
    for (kind, res) in [("string", &strings[0]), ("surface", &surf0), ("drain", &drains[0]), ("drain", &falls[0]), ("string", &strings[3])]
    {
        for units in ["ft", "m"] {
            csv.push(ab::as_built_csv(kind, res, units, if units == "m" { "=Title, \"q\"" } else { "Check" }, &tl));
        }
    }
    same(&o["csv"], &json!(csv), "asBuiltCsv");
    same(&o["csvDefault"], &json!(ab::as_built_csv("surface", &surf0, "ft", "", &tl)), "asBuiltCsv defaults");
}
