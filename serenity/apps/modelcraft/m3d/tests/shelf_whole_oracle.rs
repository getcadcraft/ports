//! shapes-shelf-resize.js (0.17.0), the functions that stand on the model, against the JS under node. Oracle data:
//! tests/data/whole_{scale,type,group,fit}_oracle.json, made with
//! `node tests/oracle_js/whole_oracle.mjs <ModelCraft 0.17.0 app folder> <part> > tests/data/whole_<part>_oracle.json`.
//! Each scenario is a model the JS built and wrote to JSON, the calls the JS made on it (reloaded) and what they returned, and a
//! summary of every definition afterwards (recipe, mesh counts, box and a position sum, placements). Every expected value is what the
//! JS returned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_m3d::model::Model;
use cc_m3d::shelf_whole::{
    GroupOut, WholeOut, as_made, bricks_under, fit_all, group_scale, group_scope, holders, stud_bricks, whole_scale, whole_type,
};
use cc_m3d::vec::M4;
use serde_json::{Map, Value, json};

fn nv(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn m4(v: &Value) -> M4 {
    let a = v.as_array().unwrap();
    std::array::from_fn(|i| nv(&a[i]))
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
/// Deep equality, numbers to 1e-9, object keys in any order; "NaN" strings are numbers.
fn veq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Object(g), Value::Object(w)) => {
            let mut gk: Vec<&String> = g.keys().collect();
            let mut wk: Vec<&String> = w.keys().collect();
            gk.sort();
            wk.sort();
            assert_eq!(gk, wk, "{at}: keys");
            for (k, x) in w {
                veq(&g[k], x, &format!("{at}.{k}"));
            }
        }
        (Value::Array(g), Value::Array(w)) => {
            assert_eq!(g.len(), w.len(), "{at}: length");
            for (i, (x, y)) in g.iter().zip(w).enumerate() {
                veq(x, y, &format!("{at}[{i}]"));
            }
        }
        (Value::Number(_), _) | (_, Value::Number(_)) | (Value::String(_), Value::String(_))
            if nv(got).is_nan() || nv(want).is_nan() || got.is_number() =>
        {
            if got.is_string() && want.is_string() && !(got == &json!("NaN")) {
                assert_eq!(got, want, "{at}");
            } else {
                assert!(close(nv(got), nv(want)), "{at}: {got} vs {want}");
            }
        }
        _ => assert_eq!(got, want, "{at}"),
    }
}

fn sizes_json(s: &[(String, f64)]) -> Value {
    Value::Object(s.iter().map(|(k, v)| (k.clone(), json!(*v))).collect::<Map<_, _>>())
}
fn out_json(r: &WholeOut) -> Value {
    let mut o = Map::new();
    if let Some(m) = &r.made {
        o.insert("made".into(), sizes_json(m));
    }
    if r.plain {
        o.insert("plain".into(), json!(true));
    }
    if r.group {
        o.insert("group".into(), json!(true));
    }
    if let Some((n, why)) = r.left {
        o.insert("left".into(), json!(n));
        o.insert("why".into(), json!(why));
    }
    Value::Object(o)
}
fn group_json(g: &GroupOut) -> Value {
    json!({"done": g.done, "bricks": g.bricks.iter().map(out_json).collect::<Vec<_>>()})
}

/// The summary the JS script writes.
fn summary(model: &Model) -> Value {
    Value::Array(
        model
            .defs
            .values()
            .map(|d| {
                let mesh = d.mesh.as_ref().map(|m| {
                    let mut possum = 0.0;
                    for v in 0..m.nv {
                        let v = v as i32;
                        if !m.vert_dead(v) {
                            let p = m.pos(v);
                            possum += p[0] + 2.0 * p[1] + 3.0 * p[2];
                        }
                    }
                    let b = m.bounds();
                    json!({"vc": m.vertex_count(), "fc": m.face_count(), "min": b.as_ref().map(|b| b.min), "max": b.as_ref().map(|b| b.max),
                           "possum": possum, "paints": m.paints})
                });
                let shape = d.shape.as_ref().map(|s| json!({"id": s.id, "sizes": sizes_json(&s.sizes), "sig": s.sig}));
                json!({"id": d.id, "name": d.name, "kind": if d.mesh.is_some() { "mesh" } else { d.kind.as_str() },
                       "shape": shape, "starter": d.starter, "mesh": mesh, "verts": d.verts.len(),
                       "insts": d.insts.iter().map(|(id, i)| json!([id, i.def, i.m.to_vec()])).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

fn ids(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(nv).collect()
}

/// One call of the scenario, its result in the JS's shape.
fn call(model: &mut Model, c: &Value) -> Value {
    let f = c["fn"].as_str().unwrap();
    let a = c["args"].as_array().unwrap();
    let def = a.first().and_then(Value::as_str).unwrap_or("root").to_string();
    match f {
        "wholeScale" => {
            let in_group = a.get(3).is_some_and(|o| o["inGroup"] == json!(true));
            whole_scale(model, &def, nv(&a[1]), &m4(&a[2]), in_group).map_or(Value::Null, |r| out_json(&r))
        }
        "wholeType" => whole_type(model, &def, nv(&a[1]), nv(&a[2]), nv(&a[3]))
            .map_or(Value::Null, |t| json!({"made": sizes_json(&t.made), "len": t.len})),
        "groupScale" => group_json(&group_scale(model, &def, &ids(&a[1]), &m4(&a[2]))),
        "groupScope" => json!(group_scope(model, &def, &ids(&a[1]))),
        "holders" => {
            let h = holders(model, &def, &ids(&a[1]));
            json!({"tops": h.tops.iter().map(|t| json!({"iid": t.iid, "d": t.d})).collect::<Vec<_>>(), "nodes": h.nodes})
        }
        "bricksUnder" => json!([def.clone(), bricks_under(model, &def, 0)]),
        "asMade" => json!([def.clone(), as_made(model, &def)]),
        "studBricks" => {
            json!(stud_bricks(model).iter().map(|q| json!({"def": q.def, "iid": q.iid, "n": q.n, "locked": q.locked})).collect::<Vec<_>>())
        }
        "fitAll" => {
            let r = fit_all(model, nv(&a[0]));
            json!({"given": r.given, "edited": r.edited, "locked": r.locked})
        }
        other => panic!("unknown call {other}"),
    }
}

fn check(data: &str) {
    let o: Value = serde_json::from_str(data).unwrap();
    let list = o["scenarios"].as_array().unwrap();
    assert!(!list.is_empty());
    for sc in list {
        let name = sc["name"].as_str().unwrap();
        let mut model = Model::new();
        model.load(&sc["input"], false).unwrap_or_else(|e| panic!("{name}: load {e:?}"));
        let calls = sc["calls"].as_array().unwrap();
        let mut results: Vec<Value> = calls.iter().map(|c| call(&mut model, c)).collect();
        // the scenarios that make several calls (bricks_under, as_made) return their pairs as one list
        let got = if calls.len() == 1 && !matches!(calls[0]["fn"].as_str(), Some("bricksUnder" | "asMade")) {
            results.remove(0)
        } else {
            Value::Array(results)
        };
        veq(&got, &sc["result"], &format!("{name}: result"));
        veq(&summary(&model), &sc["after"], &format!("{name}: model after"));
    }
}

#[test]
fn whole_scale_agrees_with_the_js() {
    check(include_str!("data/whole_scale_oracle.json"));
}
#[test]
fn whole_type_agrees_with_the_js() {
    check(include_str!("data/whole_type_oracle.json"));
}
#[test]
fn group_scale_agrees_with_the_js() {
    check(include_str!("data/whole_group_oracle.json"));
}
#[test]
fn fit_all_agrees_with_the_js() {
    check(include_str!("data/whole_fit_oracle.json"));
}

#[test]
#[should_panic(expected = "result")]
fn the_comparison_sees_a_wrong_number() {
    veq(&json!({"made": {"nx": 2.0}}), &json!({"made": {"nx": 3.0}}), "result");
}
#[test]
#[should_panic(expected = "keys")]
fn the_comparison_sees_a_missing_key() {
    veq(&json!({"made": 1.0}), &json!({"made": 1.0, "plain": true}), "keys");
}
