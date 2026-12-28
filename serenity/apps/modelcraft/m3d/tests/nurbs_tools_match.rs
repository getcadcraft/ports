//! JS-oracle test for the matched-edge rows of nurbs/tools.js in `cc_m3d::nurbs_tools`: `sweepMatch`, `patchMatch`, `matchRows` and
//! `measureRows` (through them), `fillBuild` and `joinCurves`. Expected values are Node output
//! (`data/nurbs_tools_match_oracle.json`), made with
//!   node oracle_tmatch.mjs > tests/data/nurbs_tools_match_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (tools.js with an `export { ... }` line added for its inner functions). The input
//! documents are the JS documents written with `toJSON` and read back by `nurbs_doc::from_json`. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_curve::{self as cv};
use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc, Geom};
use cc_m3d::nurbs_tools as tl;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/nurbs_tools_match_oracle.json");

fn doc_of(v: &Value) -> Doc {
    dc::from_json(&v.to_string(), &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().map(|i| match &i.geom {
            Geom::Surface(s) => json!({ "id": i.id, "name": i.name, "kind": "surface", "sum": s.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(), "fill": i.fill }),
            Geom::Curve(c) => json!({ "id": i.id, "name": i.name, "kind": "curve", "sum": c.cvs.iter().flatten().sum::<f64>(), "fill": i.fill }),
        }).collect::<Vec<_>>(),
        "links": d.links.iter().map(|l| json!({ "a": l.a, "ea": l.edge_a, "b": l.b, "eb": l.edge_b, "want": l.want })).collect::<Vec<_>>(),
        "solids": cc_m3d::nurbs_solid::solids(d).iter().map(|b| json!({ "id": b.id, "faces": b.faces })).collect::<Vec<_>>(),
    })
}
fn err_json(e: &Fail) -> Value {
    let vars: serde_json::Map<String, Value> = e
        .vars
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                match v {
                    FailVar::Num(x) => json!(x),
                    FailVar::Text(t) => json!(t),
                },
            )
        })
        .collect();
    json!({ "err": e.code, "vars": vars })
}
fn row_json(r: &tl::MatchRow) -> Value {
    json!({ "index": r.index, "edge": r.edge, "want": r.want, "neighbour": r.neighbour.as_ref().map(|n| json!({ "surface": n.surface, "edge": n.edge })),
        "got": r.got, "gapBefore": r.gap_before, "gap": r.gap, "angle": r.angle, "dk": r.dk, "rel": r.rel, "note": r.note })
}
fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}
fn pair(s: &str, e: &str) -> Option<(String, String)> {
    Some((s.to_string(), e.to_string()))
}

#[test]
fn sweep_match_matches_js() {
    let w = parse(ORACLE);
    let doc = doc_of(&w["sweepDoc"]);
    let rail = curve(&w["rail"]);
    let far = cv::line([50.0, 0.0, 0.0], [50.0, 10.0, 0.0]);
    let up = cv::line([10.0, 0.0, 5.0], [10.0, 10.0, 5.0]);
    let rail2 = cv::line([14.0, 0.0, 2.5], [14.0, 10.0, 2.5]);
    let none: Vec<Option<(String, String)>> = vec![];
    let cases: Vec<(&str, Vec<cv::Curve>, Vec<&str>, Vec<Option<(String, String)>>)> = vec![
        ("g0", vec![rail.clone()], vec!["G0"], none.clone()),
        ("g1", vec![rail.clone()], vec!["G1"], none.clone()),
        ("g2", vec![rail.clone()], vec!["G2"], none.clone()),
        ("bad", vec![rail.clone()], vec!["G3"], none.clone()),
        ("given", vec![rail.clone()], vec!["G1"], vec![pair("s1", "u1")]),
        ("givenSelf", vec![rail.clone()], vec!["G1"], vec![pair("s2", "u1")]),
        ("far", vec![far.clone()], vec!["G1"], none.clone()),
        ("noneG0", vec![far.clone()], vec!["G0"], none.clone()),
        ("offrail", vec![up], vec!["G1"], none.clone()),
        ("twoRails", vec![rail.clone(), rail2], vec!["G1", "G0"], none.clone()),
    ];
    for (name, rails, want, given) in cases {
        let got = match tl::sweep_match(&doc, "s2", &rails, &words(&want), &given, 0.01) {
            Ok(Some(r)) => {
                json!({ "ok": { "doc": dump(&r.doc), "rails": r.rails.iter().map(row_json).collect::<Vec<_>>(), "moved": r.moved } })
            }
            Ok(None) => json!({ "ok": null }),
            Err(e) => err_json(&e),
        };
        same(&format!("sweep {name}"), &got, &w["sweep"][name]);
    }
}

#[test]
fn patch_match_matches_js() {
    let w = parse(ORACLE);
    let doc = doc_of(&w["patchDoc"]);
    let cases: Vec<(&str, Vec<&str>, Vec<Option<(String, String)>>, Vec<&str>)> = vec![
        ("g0", vec!["G0"; 4], vec![], tl::COONS_EDGES.to_vec()),
        ("g1", vec!["G1"; 4], vec![], tl::COONS_EDGES.to_vec()),
        ("g1v", vec!["G1", "G0", "G0", "G1"], vec![], tl::COONS_EDGES.to_vec()),
        ("g2", vec!["G2", "G0", "G0", "G2"], vec![], tl::COONS_EDGES.to_vec()),
        ("given", vec!["G1", "G0", "G0", "G0"], vec![pair("s1", "u1")], tl::COONS_EDGES.to_vec()),
        ("none", vec!["G1"; 4], vec![], vec!["v1", "u0", "u1", "v0"]),
    ];
    for (name, want, given, edges) in cases {
        let got = match tl::patch_match(&doc, "s3", &words(&want), &given, &edges) {
            Ok((d, rows)) => json!({ "ok": { "doc": dump(&d), "edges": rows.iter().map(row_json).collect::<Vec<_>>() } }),
            Err(e) => err_json(&e),
        };
        same(&format!("patch {name}"), &got, &w["patch"][name]);
    }
}

fn fill_json(r: Result<(Doc, Vec<String>, tl::FillBuilt), Fail>) -> Value {
    match r {
        Ok((d, ids, rep)) => json!({ "ok": { "doc": dump(&d), "ids": ids, "report": {
            "n": rep.n, "folded": rep.folded, "met": rep.met, "height": rep.height, "join": rep.join, "joined": if rep.joined { json!(true) } else { Value::Null },
            "seam": { "angle": rep.seam.angle, "gap": rep.seam.gap, "worst": rep.seam.worst, "met": rep.seam.met },
            "edges": rep.edges.iter().map(|m| json!({ "index": m.index, "match": m.matching, "gap": m.gap, "angle": m.angle, "dk": m.dk, "rel": m.rel, "met": m.met, "surface": m.surface })).collect::<Vec<_>>() } } }),
        Err(e) => err_json(&e),
    }
}

#[test]
fn fill_build_matches_js() {
    let w = parse(ORACLE);
    let fd = doc_of(&w["fillCurvesDoc"]);
    let curves = |n: usize| -> Vec<tl::FillIn> { (1..=n).map(|i| tl::FillIn::Curve(format!("c{i}"))).collect() };
    let o = |edges: Vec<tl::FillIn>| tl::FillBuildOpts { edges, ..Default::default() };
    let cases: Vec<(&str, tl::FillBuildOpts, Option<&str>)> = vec![
        ("basic", o(curves(6)), None),
        ("named", tl::FillBuildOpts { height: 2.0, name: Some("Cap".into()), ..o(curves(6)) }, None),
        ("words", o(curves(6)), Some("Fuellung")),
        ("few", o(curves(3)), None),
        ("join", tl::FillBuildOpts { join: true, ..o(curves(6)) }, None),
        ("noItem", o(std::iter::once(tl::FillIn::Curve("zz".into())).chain(curves(6).into_iter().skip(1)).collect()), None),
        ("badCont", tl::FillBuildOpts { continuity: vec![Some("G9".into())], ..o(curves(6)) }, None),
    ];
    for (name, opts, word) in cases {
        same(&format!("fillCurves {name}"), &fill_json(tl::fill_build(&fd, &opts, word)), &w["fillCurves"][name]);
    }
    let bowl = doc_of(&w["bowlDoc"]);
    let face =
        |e: &str| -> Vec<tl::FillIn> { (1..=5).map(|i| tl::FillIn::Face { surface: format!("s{i}"), edge: e.to_string() }).collect() };
    let g = |l: &str| vec![Some(l.to_string()); 5];
    let mut bad_edge = face("v0");
    bad_edge[0] = tl::FillIn::Face { surface: "s1".into(), edge: "zz".into() };
    let mut no_surf = face("v0");
    no_surf[0] = tl::FillIn::Face { surface: "zz".into(), edge: "v0".into() };
    let cases: Vec<(&str, tl::FillBuildOpts)> = vec![
        ("g0", tl::FillBuildOpts { continuity: g("G0"), ..o(face("v0")) }),
        ("g1", o(face("v0"))),
        ("g2", tl::FillBuildOpts { continuity: g("G2"), ..o(face("v0")) }),
        ("g1deep", tl::FillBuildOpts { height: -8.0, ..o(face("v0")) }),
        ("g1high", tl::FillBuildOpts { height: 8.0, ..o(face("v0")) }),
        ("g2deep", tl::FillBuildOpts { continuity: g("G2"), height: -6.0, ..o(face("v0")) }),
        ("badEdge", o(bad_edge)),
        ("noSurf", o(no_surf)),
    ];
    for (name, opts) in cases {
        same(&format!("fillBowl {name}"), &fill_json(tl::fill_build(&bowl, &opts, None)), &w["fillBowl"][name]);
    }
}

#[test]
fn join_curves_matches_js() {
    let w = parse(ORACLE);
    let doc = doc_of(&w["joinDoc"]);
    let ids = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let j = |c: &[&str], smooth: Option<f64>| tl::JoinOpts {
        curves: ids(c),
        tol: 0.01,
        smooth: smooth.is_some(),
        smooth_tol: smooth.unwrap_or(0.0),
    };
    let line = |a: [f64; 3], b: [f64; 3]| tl::EdgeIn { kind: "line".into(), a, at: a, b, circ: None, closed: false, points: vec![] };
    let host = tl::JoinHost {
        names: HashMap::new(),
        curves: vec![(doc.items[2].curve().cloned().unwrap_or_else(|| panic!("c3")), "Hc".into())],
        edges: vec![tl::JoinEdge { edge: line([0.0, 10.0, 0.0], [0.0, 0.0, 0.0]), name: None }],
    };
    let cases: Vec<(&str, tl::JoinOpts, Option<&tl::JoinHost>)> = vec![
        ("square", j(&["c1", "c2", "c3", "c4"], None), None),
        ("open", j(&["c1", "c2", "c3"], None), None),
        ("smooth", j(&["c1", "c2", "c3", "c4"], Some(0.3)), None),
        ("smoothOpen", j(&["c1", "c2", "c3"], Some(0.2)), None),
        ("one", j(&["c1"], None), None),
        ("apart", j(&["c1", "c3"], None), None),
        ("far", j(&["c1", "c5"], None), None),
        ("noItem", j(&["c1", "zz"], None), None),
        ("host", j(&["c1", "c2"], None), Some(&host)),
    ];
    for (name, o, h) in cases {
        let got = match tl::join_curves(&doc, &o, h) {
            Ok((c, r)) => json!({ "ok": { "curve": { "deg": c.deg, "knots": c.knots, "cvs": c.cvs, "w": Value::Null },
                "report": { "count": r.count, "closed": r.closed, "fitted": r.fitted, "smooth": r.smooth, "rounded": r.rounded, "kept": r.kept, "moved": r.moved, "tol": r.tol } } }),
            Err(e) => err_json(&e),
        };
        let mut want = w["join"][name].clone();
        if let Some(c) = want.get_mut("ok").and_then(|o| o.get_mut("curve")) {
            let k = curve(c);
            *c = json!({ "deg": k.deg, "knots": k.knots, "cvs": k.cvs, "w": Value::Null });
        }
        same(&format!("join {name}"), &got, &want);
    }
}
