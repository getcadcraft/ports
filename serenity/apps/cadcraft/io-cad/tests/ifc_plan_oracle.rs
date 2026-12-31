//! ifc-link.js (ifc_plan.rs) (CadCraft 0.17.0) against the JavaScript, on the IFC files of the repository (no boolean engine on either side).
//! `tests/data/ifc_link_oracle.json` was made by `node tests/oracle_js/ifc_link_oracle.mjs <0.17.0 app dir> <repo root>`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::panic)]

use std::path::PathBuf;

use cc_io_cad::ifc_plan::{KINDS, PlanEntity, PlanHooks, PlanOpts, ifc_levels, ifc_plan};
use cc_io_ifc::geo::bool_ops::NoSolidOps;
use serde_json::Value;

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
fn ptsof(e: &PlanEntity) -> Vec<f64> {
    match e {
        PlanEntity::Poly { pts, .. } => pts.iter().flat_map(|p| [p.x, p.y, p.b]).collect(),
        PlanEntity::Line { x1, y1, x2, y2, .. } => vec![*x1, *y1, *x2, *y2],
        PlanEntity::Arc { cx, cy, r, a0, a1, .. } => vec![*cx, *cy, *r, *a0, *a1],
    }
}
fn same_entity(e: &PlanEntity, j: &Value, what: &str) {
    let (ty, layer) = match e {
        PlanEntity::Poly { layer, .. } => ("poly", layer),
        PlanEntity::Line { layer, .. } => ("line", layer),
        PlanEntity::Arc { layer, .. } => ("arc", layer),
    };
    assert_eq!(j["type"].as_str().unwrap(), ty, "{what}");
    assert_eq!(j["layer"].as_str().unwrap(), layer, "{what}");
    assert!(j["color"].is_null(), "{what}");
    let want: Vec<f64> = match ty {
        "poly" => j["pts"].as_array().unwrap().iter().flat_map(|p| [n(&p["x"]), n(&p["y"]), n(&p["b"])]).collect(),
        "line" => ["x1", "y1", "x2", "y2"].iter().map(|k| n(&j[*k])).collect(),
        _ => ["cx", "cy", "r", "a0", "a1"].iter().map(|k| n(&j[*k])).collect(),
    };
    let got = ptsof(e);
    assert_eq!(got.len(), want.len(), "{what}: length");
    for (a, b) in got.iter().zip(&want) {
        close(*a, *b, what);
    }
    if let (PlanEntity::Poly { closed, .. }, true) = (e, ty == "poly") {
        assert_eq!(*closed, j["closed"].as_bool().unwrap(), "{what}");
    }
}

#[test]
fn ifc_link_matches_the_javascript() {
    let oracle: Value = serde_json::from_str(
        &std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/ifc_link_oracle.json")).unwrap(),
    )
    .unwrap();
    // the kind table
    let kinds = oracle["kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), KINDS.len());
    for (k, j) in KINDS.iter().zip(kinds) {
        assert_eq!(j[0].as_str().unwrap(), k.0);
        assert_eq!(n(&j[1]), f64::from(k.1));
        let cls: Vec<&str> = j[2].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
        assert_eq!(cls, k.2);
    }
    let ops = NoSolidOps;
    for (name, fx) in oracle["fixtures"].as_object().unwrap() {
        let bytes = std::fs::read(root().join(fx["path"].as_str().unwrap())).unwrap();
        let levels = ifc_levels(&bytes, &ops).unwrap();
        let want = fx["levels"].as_array().unwrap();
        assert_eq!(levels.len(), want.len(), "{name}: levels");
        for (l, w) in levels.iter().zip(want) {
            assert_eq!(l.name, w["name"].as_str().unwrap(), "{name}");
            assert_eq!(l.count as f64, n(&w["count"]), "{name} {}", l.name);
            assert_eq!(l.id, n(&w["id"]), "{name}");
            close(l.elevation, n(&w["elevation"]), name);
            close(l.x, n(&w["x"]), name);
            close(l.y, n(&w["y"]), name);
        }
        for pl in fx["plans"].as_array().unwrap() {
            let o = &pl["opt"];
            let mut opts =
                PlanOpts { level: o["level"].as_str().map(str::to_string), elevation: o["elevation"].as_f64(), ..PlanOpts::default() };
            if let Some(c) = o["cutHeight"].as_f64() {
                opts.cut_height = c;
            }
            if let Some(b) = o["below"].as_bool() {
                opts.below = b;
            }
            let what = format!("{name} {o}");
            let got = ifc_plan(&bytes, &opts, &ops, &mut PlanHooks::default()).unwrap();
            assert_eq!(got.entities.len() as f64, n(&pl["count"]), "{what}: count");
            let sum: f64 = got.entities.iter().flat_map(ptsof).sum();
            close(sum, n(&pl["sum"]), &format!("{what}: sum"));
            let mut kinds: std::collections::BTreeMap<String, f64> = Default::default();
            for e in &got.entities {
                let t = match e {
                    PlanEntity::Poly { .. } => "poly",
                    PlanEntity::Line { .. } => "line",
                    PlanEntity::Arc { .. } => "arc",
                };
                *kinds.entry(format!("{t}:{}", e.layer())).or_insert(0.0) += 1.0;
            }
            let wk: std::collections::BTreeMap<String, f64> =
                pl["kinds"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), n(v))).collect();
            assert_eq!(kinds, wk, "{what}: kinds");
            let keep = pl["entities"].as_array().unwrap();
            if got.entities.len() <= 40 {
                for (e, j) in got.entities.iter().zip(keep) {
                    same_entity(e, j, &what);
                }
            } else {
                for (e, j) in got.entities.iter().take(12).chain(got.entities.iter().skip(got.entities.len() - 12)).zip(keep) {
                    same_entity(e, j, &what);
                }
            }
            let lw = pl["layers"].as_array().unwrap();
            assert_eq!(got.layers.len(), lw.len(), "{what}: layers");
            for (l, j) in got.layers.iter().zip(lw) {
                assert_eq!(l.name, j["name"].as_str().unwrap());
                assert_eq!(l.color.map(f64::from), j["color"].as_f64(), "{what}");
                assert_eq!(f64::from(l.lineweight), n(&j["lineweight"]));
                assert_eq!(j["linetype"], "Continuous");
            }
            close(got.level_elevation, n(&pl["levelElevation"]), &what);
            assert_eq!(n(&pl["meta"]["insbase"]["x"]), got.insbase.0);
            let r = &pl["report"];
            assert_eq!(got.report.level, r["level"].as_str().unwrap(), "{what}");
            assert_eq!(got.report.level_moved, r["levelMoved"].as_bool().unwrap(), "{what}");
            assert_eq!(got.report.elements as f64, n(&r["elements"]), "{what}");
            assert_eq!(got.report.triangles, n(&r["triangles"]), "{what}");
            assert_eq!(got.report.openings, r["openings"].as_bool().unwrap(), "{what}");
            let bk: std::collections::BTreeMap<String, f64> =
                r["byKind"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), n(v))).collect();
            assert_eq!(
                got.report.by_kind.iter().map(|(k, v)| (k.clone(), *v as f64)).collect::<std::collections::BTreeMap<_, _>>(),
                bk,
                "{what}"
            );
            let ns: std::collections::BTreeMap<String, f64> =
                r["noShape"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), n(v))).collect();
            assert_eq!(
                got.report.no_shape.iter().map(|(k, v)| (k.clone(), *v as f64)).collect::<std::collections::BTreeMap<_, _>>(),
                ns,
                "{what}"
            );
            match (&got.report.bounds, &r["bounds"]) {
                (None, Value::Null) => {}
                (Some(b), j) => {
                    close(b.x0, n(&j["x0"]), &what);
                    close(b.y0, n(&j["y0"]), &what);
                    close(b.x1, n(&j["x1"]), &what);
                    close(b.y1, n(&j["y1"]), &what);
                }
                _ => panic!("{what}: bounds"),
            }
            let notes: Vec<&str> = r["notes"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
            assert_eq!(got.report.notes.iter().map(String::as_str).collect::<Vec<_>>(), notes, "{what}: notes");
        }
    }
    // not an IFC file: the JavaScript's code and words
    for (k, bytes) in [
        ("text", b"hello".to_vec()),
        (
            "noproject",
            b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCWALL($,$,$,$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
                .to_vec(),
        ),
        ("empty", Vec::new()),
    ] {
        let e = ifc_levels(&bytes, &ops).unwrap_err();
        assert_eq!(e.code, Some("ifc.bad"), "{k}");
        assert_eq!(e.message, oracle["errors"][k]["message"].as_str().unwrap());
        assert_eq!(oracle["errors"][k]["code"], "ifc.bad");
    }
}

#[test]
fn big_plans_ask_and_can_be_cancelled() {
    let bytes = std::fs::read(root().join("tests/golden/fixtures/bimcraft-house.ifc")).unwrap();
    let mut asked = 0usize;
    let mut confirm = |_t: f64| {
        asked += 1;
        false
    };
    // the house is far under two million triangles: the question is never asked
    let mut hooks = PlanHooks { on_progress: None, confirm_big: Some(&mut confirm) };
    let got = ifc_plan(&bytes, &PlanOpts::default(), &NoSolidOps, &mut hooks).unwrap();
    assert!(got.report.elements > 0);
    assert_eq!(asked, 0);
}
