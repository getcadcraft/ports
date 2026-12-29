//! design-features.js (0.17.0) and screw-sizes.js against the JS: `tests/design_features_oracle.mjs` saved every answer.
//!   node tests/design_features_oracle.mjs <app dir> tests/data/design_features_oracle.json

mod fp19b;

use cc_part::design_features as D;
use cc_part::jv;
use cc_part::readers::Ctx;
use cc_part::screw_sizes as S;
use fp19b::replay;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/design_features_oracle.json");

fn arr3(v: Option<&Value>) -> [f64; 3] {
    fp19b::arr3(v)
}
fn n(x: f64) -> Value {
    jv::num(x)
}
fn guarded(r: Result<(), String>, g: Value) -> Value {
    match r {
        Ok(()) => jv::obj(vec![("g", g)]),
        Err(e) => jv::obj(vec![("error", e.into()), ("g", g)]),
    }
}
fn base() -> Value {
    jv::obj(vec![("type", "hole".into()), ("kind", "simple".into()), ("d", n(6.0))])
}
fn merged(pre: &Value, with_base: bool) -> Value {
    let mut f = if with_base { base() } else { jv::obj(vec![]) };
    if let Some(m) = pre.as_object() {
        for (k, v) in m {
            jv::set(&mut f, k, v.clone());
        }
    }
    f
}
fn values_json(v: Option<Vec<(&'static str, f64)>>) -> Value {
    match v {
        None => Value::Null,
        Some(v) => jv::obj(v.into_iter().map(|(k, x)| (k, n(x))).collect()),
    }
}
fn opt_f(v: Option<f64>) -> Value {
    v.map_or(Value::Null, n)
}

fn run(fname: &str, input: &Value) -> Option<Value> {
    let ids: HashSet<String> = ["sk1", "p1", "f1", "f2"].iter().map(|s| s.to_string()).collect();
    let types: HashMap<String, String> = [("sk1", "sketch"), ("p1", "point"), ("f1", "extrude"), ("f2", "extrude")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let c = Ctx { ids: &ids, types: &types, any_id: false };
    let s = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_string();
    Some(match fname {
        "usesThin" => D::uses_thin(input).into(),
        "usesScrewKinds" => D::uses_screw_kinds(input).into(),
        "usesCornerCut" => D::uses_corner_cut(input).into(),
        "usesCornerChamfer" => D::uses_corner_chamfer(input).into(),
        "usesFullRound" => D::uses_full_round(input).into(),
        "usesFilletWidth" => D::uses_fillet_width(input).into(),
        "usesExtrudeDir" => D::uses_extrude_dir(input).into(),
        "usesTaperEdges" => D::uses_taper_edges(input).into(),
        "usesExtrudeDirTaken" => D::uses_extrude_dir_taken(input).into(),
        "usesSweepCurve" => D::uses_sweep_curve(input).into(),
        "usesSweepHelix" => D::uses_sweep_helix(input).into(),
        "usesTwist" => D::uses_twist(input).into(),
        "usesPipe" => D::uses_pipe(input).into(),
        "faceAngle" => {
            let a = jv::arr(Some(input));
            n(D::face_angle(arr3(a.first()), arr3(a.get(1))))
        }
        "filletRadiusForWidth" => {
            let a = jv::arr(Some(input));
            let num = |i: usize, d: f64| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(d);
            match D::fillet_radius_for_width(num(0, f64::NAN), num(1, f64::NAN), num(2, 1.0)) {
                Ok(x) => n(x),
                Err(e) => jv::obj(vec![("error", e.into())]),
            }
        }
        "holeForm" => D::hole_form(input.as_str().unwrap_or("")).into(),
        "holeMinor" => match D::hole_minor(input.as_str().unwrap_or("")) {
            Some(x) => n(x),
            None => jv::obj(vec![("error", "Cannot read properties of undefined (reading '0')".into())]),
        },
        "straightCallout" => {
            let a = jv::arr(Some(input));
            let depth = a.get(1).and_then(|x| jv::as_num(Some(x)));
            match D::straight_callout(a.first().unwrap_or(&Value::Null), depth) {
                Ok(x) => x.into(),
                Err(e) => jv::obj(vec![("error", e.into())]),
            }
        }
        "readThin" => {
            let mut g = jv::obj(vec![("name", "F".into())]);
            let r = D::read_thin(input, &mut g);
            guarded(r, g)
        }
        "readThrough" => match D::read_through(input) {
            Ok(v) => jv::obj(vec![("ok", jv::obj(v))]),
            Err(e) => jv::obj(vec![("error", e.into())]),
        },
        "readRevolveEnd" => {
            let mut g = jv::obj(vec![("name", "F".into())]);
            let r = D::read_revolve_end(input, &mut g, &c);
            guarded(r, g)
        }
        "readHoleScrew" => {
            let mut g = jv::obj(vec![("name", "F".into()), ("kind", input.get("kind").cloned().unwrap_or(Value::Null))]);
            let r = D::read_hole_screw(input, &mut g, &c);
            guarded(r, g)
        }
        "screwValues" => values_json(S::screw_values(input)),
        "applyScrew" => {
            let mut f = input.clone();
            jv::set(&mut f, "d", n(1.0));
            if jv::is_str(input.get("kind"), "simple") {
                jv::set(&mut f, "typed", Value::Array(vec!["d".into()]));
            }
            S::apply_screw(&mut f);
            f
        }
        "isSize" => S::is_size(input.as_str().unwrap_or("\u{0}")).into(),
        "nominalOf" => n(S::nominal_of(input.as_str().unwrap_or(""))),
        "insertHole" => S::insert_hole(input.as_str().unwrap_or("")).map_or(Value::Null, |v| jv::nums(&v)),
        "selfTapHole" => opt_f(S::self_tap_hole(input.as_str().unwrap_or(""))),
        "inchClearance" => {
            let sz = input.as_str().unwrap_or("");
            if S::is_inch(sz) { S::inch_clearance(sz).map_or(Value::Null, |v| jv::nums(&v)) } else { Value::Null }
        }
        "cboreAllowance" => n(S::cbore_allowance(jv::as_num(Some(input)).unwrap_or(f64::NAN))),
        "usesClearTable" => S::uses_clear_table(input).into(),
        "usesInchOrTaper" => S::uses_inch_or_taper(input).into(),
        "nutDefaults" => {
            let mut f = input.clone();
            S::nut_defaults(&mut f);
            f
        }
        "setScrew" => {
            let a = jv::arr(Some(input));
            let mut f = merged(a.get(1).unwrap_or(&Value::Null), true);
            S::set_screw(&mut f, a.first().and_then(Value::as_str));
            f
        }
        "setHoleKind" => {
            let a = jv::arr(Some(input));
            let mut f = merged(a.get(1).unwrap_or(&Value::Null), true);
            S::set_hole_kind(&mut f, &s(a.first()));
            f
        }
        "typeOver" => {
            let a = jv::arr(Some(input));
            let mut f = merged(a.first().unwrap_or(&Value::Null), false);
            S::type_over(&mut f, &s(a.get(1)));
            f
        }
        "backToTable" => {
            let a = jv::arr(Some(input));
            let mut f = merged(a.first().unwrap_or(&Value::Null), true);
            S::back_to_table(&mut f, &s(a.get(1)));
            f
        }
        "settleScrew" => {
            let a = jv::arr(Some(input));
            let mut f = a.first().cloned().unwrap_or(Value::Null);
            let given: Vec<String> = jv::arr(a.get(1)).iter().map(|x| s(Some(x))).collect();
            let given: Vec<&str> = given.iter().map(String::as_str).collect();
            S::settle_screw(&mut f, &given);
            f
        }
        _ => return None,
    })
}

#[test]
fn design_features_and_screw_sizes_match_the_js() {
    let (n, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {n} cases differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(n > 2500);
}
