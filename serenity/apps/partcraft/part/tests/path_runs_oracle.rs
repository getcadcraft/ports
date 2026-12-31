//! path-runs.js (0.17.0) against the JS: `tests/oracle_js/path_runs_oracle.mjs` ran it under node on 2D sketches (squares, tees, tangent arcs,
//! splines, construction curves, hostile ones) and on 3D sketches built from an op list:
//! `node tests/oracle_js/path_runs_oracle.mjs <partcraft-0.17.0>/app > tests/data/path_runs_oracle.json`. Every case is replayed.

mod common;

use cc_part::jv;
use cc_part::path_runs as r;
use cc_part::sketch3d as s3;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/path_runs_oracle.json");

fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn build3(ops: &Value) -> s3::Sketch3d {
    let mut sk = s3::new_sketch3d();
    for o in jv::arr(Some(ops)) {
        let o = jv::arr(Some(o));
        let s = |k: usize| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let v3 = |k: usize| -> [f64; 3] {
            let a = jv::arr(o.get(k));
            [f(a.first().unwrap_or(&Value::Null)), f(a.get(1).unwrap_or(&Value::Null)), f(a.get(2).unwrap_or(&Value::Null))]
        };
        match s(0).as_str() {
            "p" => {
                s3::add_point(&mut sk, [f(&o[1]), f(&o[2]), f(&o[3])], None);
            }
            "l" => {
                s3::add_line(&mut sk, &s(1), &s(2), jv::is_true(o.get(3)));
            }
            "s" => {
                s3::add_spline(&mut sk, &strs(o.get(1)), false, false, false);
            }
            "a" => {
                s3::add_arc(&mut sk, &s(1), &s(2), &s(3), v3(4), false);
            }
            "o" => {
                s3::add_circle(&mut sk, &s(1), f(&o[2]), v3(3), false);
            }
            _ => {}
        }
    }
    sk
}
fn curves_of(v: &Value) -> Vec<r::CurveDesc> {
    jv::arr(Some(v))
        .iter()
        .map(|c| {
            let pts = |k: &str| -> Vec<Vec<f64>> { jv::arr(c.get(k)).iter().map(|p| jv::arr(Some(p)).iter().map(f).collect()).collect() };
            r::CurveDesc {
                id: c["id"].as_str().unwrap_or("").to_string(),
                construction: jv::is_true(c.get("construction")),
                kind: String::new(),
                ends: pts("ends"),
                out: pts("out"),
            }
        })
        .collect()
}

#[test]
fn path_runs_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = jv::arr(root.get("cases"));
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let name = args.first().and_then(Value::as_str).unwrap_or("");
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let sk2 = match root["sk2"].get(name) {
            Some(ents) => json!({"entities": ents, "constraints": []}),
            None => Value::Null,
        };
        let sk3 = name.strip_prefix("3d:").and_then(|n| root["ops3"].get(n)).map(build3);
        let sk = match (&sk3, sk2.is_null()) {
            (Some(s), _) => Some(r::Sk::D3(s)),
            (None, false) => Some(r::Sk::D2(&sk2)),
            _ => None,
        };
        let got: Result<Value, String> = match (op, &sk) {
            ("is3d", _) => Ok(json!(sk3.is_some())),
            ("describe", Some(sk)) => r::describe(sk).map(|d| Value::Array(d.iter().map(r::CurveDesc::to_json).collect())),
            ("usableIds", Some(sk)) => r::usable_ids(sk).map(|v| json!(v)),
            ("tangentRun", Some(sk)) => r::tangent_run(sk, a(1).as_str().unwrap_or("")).map(|x| x.to_json()),
            ("wholeChain", Some(sk)) => r::whole_chain(sk, a(1).as_str().unwrap_or("")).map(|x| x.to_json()),
            ("orderIds", Some(sk)) => r::order_ids(sk, &strs(args.get(1))).map(|v| json!(v)),
            ("checkPath", Some(sk)) => r::describe(sk).map(|d| r::check_path(&d).to_json()),
            ("checkPath", None) => Ok(r::check_path(&curves_of(&a(1))).to_json()),
            ("polylines3d", _) => Ok(Value::Array(r::polylines3d(sk3.as_ref().expect("3d")))),
            ("picked", Some(sk)) => r::picked(jv::arr(args.get(1)), &a(2), sk).map(|x| x.to_json()),
            ("withCurves", Some(sk)) => {
                let items = if args.get(1).is_some_and(Value::is_array) { jv::arr(args.get(1)).to_vec() } else { Vec::new() };
                r::with_curves(&items, &a(2), sk, &strs(args.get(3)), &strs(args.get(4))).map(Value::Array)
            }
            _ => {
                bad.push(format!("case {i}: no handler for {op} {name}"));
                continue;
            }
        };
        match (got, c["out"].get("ok"), c["out"].get("err")) {
            (Ok(g), Some(want), _) => close(&g, want, &format!("case {i} {op} {:?}", c["args"]), &mut bad),
            (Err(e), _, Some(want)) if Value::String(e.clone()) == *want => {}
            (g, w, e) => bad.push(format!("case {i} {op} {:?}: got {g:?}, JS {w:?} {e:?}", c["args"])),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}
