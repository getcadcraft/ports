//! dyn_eval.rs (dyn-eval.js; CadCraft 0.17.0) against the JavaScript. `tests/data/dyn_eval_oracle.json`:
//! `node dyn_eval_oracle.mjs` (imports app/dyn-eval.js and app/blockparams.js; a model with every parameter and action kind the
//! reader makes, each alone and together, references with and without flips, hostile values, value sets, XRECORD groups, evalDyn).
mod h3common;
use cc_cad::Entity;
use cc_cad_geom::dyn_eval::*;
use h3common::{fl, obj, same};
use serde_json::{Value, json};
use std::collections::HashMap;

fn vals_of(v: &Value) -> HashMap<String, f64> {
    v.as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), fl(&p[1]))).collect()
}
fn pairs(v: &[(String, f64)]) -> Value {
    json!(v.iter().map(|(k, x)| json!([k, x])).collect::<Vec<_>>())
}

#[test]
fn dyn_eval_against_js() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/dyn_eval_oracle.json")).unwrap();
    assert!(cases.len() > 200);
    let mut seen = std::collections::BTreeSet::new();
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        seen.insert(name.to_string());
        let at = format!("#{n} {name}");
        match name {
            "modelSpec" => {
                let hi: HashMap<String, i64> =
                    c["hi"].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_i64().unwrap())).collect();
                let got = model_spec(&DynModel::from_value(&c["model"]), &hi);
                let mut g = got.to_value();
                // JS: `order` is not returned; flips keep their `param`
                if let Some(o) = g.as_object_mut() {
                    o.retain(|k, _| c["out"].get(k).is_some());
                }
                same(&g, &c["out"], &at);
            }
            "valuesOf" => {
                let m = DynModel::from_value(&c["model"]);
                let spec = spec_from(&c["spec"]);
                let got = values_of(&m, &spec, c["refValues"].as_array().unwrap());
                let mut want: Vec<(String, f64)> =
                    c["out"].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), fl(&p[1]))).collect();
                want.sort_by(|a, b| a.0.cmp(&b.0));
                let mut g: Vec<(String, f64)> = got.into_iter().collect();
                g.sort_by(|a, b| a.0.cmp(&b.0));
                same(&pairs(&g), &pairs(&want), &at);
            }
            "refValuesFor" => {
                let m = DynModel::from_value(&c["model"]);
                let spec = spec_from(&c["spec"]);
                let got = ref_values_for(&m, &spec, &vals_of(&c["vals"]), c["old"].as_array().unwrap());
                same(&Value::Array(got), &c["out"], &at);
            }
            "arrayCounts" => {
                let m = DynModel::from_value(&c["model"]);
                let got: Vec<Value> = array_counts(&m, &vals_of(&c["vals"]))
                    .iter()
                    .map(|a| json!({"node": a.node, "cols": a.cols, "rows": a.rows}))
                    .collect();
                same(&Value::Array(got), &c["out"], &at);
            }
            "lookupValues" => {
                let m = DynModel::from_value(&c["model"]);
                let got: Vec<Value> = lookup_values(&m, &vals_of(&c["vals"])).iter().map(|(k, s)| json!([k, s])).collect();
                same(&Value::Array(got), &c["out"], &at);
            }
            "fitDistance" => {
                let p = c["p"].as_object().cloned();
                let got = fit_distance(fl(&c["v"]), p.as_ref());
                same(&json!(got), &c["out"], &at);
            }
            "valueGroups" => {
                let data = c["data"].as_array().unwrap();
                let got = value_groups(data, &obj(&c["v"]).into_iter().collect()).filter(|_| c["v"].is_object());
                same(&got.map_or(Value::Null, Value::Array), &c["out"], &at);
            }
            "newValueGroups" => {
                let got = new_value_groups(&obj(&c["v"]));
                same(&got.map_or(Value::Null, Value::Array), &c["out"], &at);
            }
            "evalDyn" => {
                let ent = |v: &Value| Entity::from_value(v);
                let all: Vec<Vec<Entity>> =
                    c["all"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(ent).collect()).collect();
                let defs: Vec<Entity> = c["defs"].as_array().unwrap().iter().map(ent).collect();
                let ad: Vec<i64> = c["ad"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
                let lock: Vec<i64> = c["lock"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
                let r = eval_dyn(&spec_from(&c["spec"]), &all, &defs, &ad, &vals_of(&c["vals"]), &lock);
                let got = json!({
                    "all": r.all.iter().map(|l| l.iter().map(|e| Value::Object(e.to_obj())).collect::<Vec<_>>()).collect::<Vec<_>>(),
                    "defs": r.defs.iter().map(|e| Value::Object(e.to_obj())).collect::<Vec<_>>(),
                    "problems": r.problems.iter().map(|(i, e)| json!({"i": i, "error": e})).collect::<Vec<_>>(),
                });
                same(&got, &c["out"], &at);
            }
            other => panic!("unknown case {other}"),
        }
    }
    assert_eq!(seen.len(), 9, "{seen:?}");
}

fn spec_from(v: &Value) -> Spec {
    let l = |k: &str| -> Vec<serde_json::Map<String, Value>> { v[k].as_array().map(|a| a.iter().map(obj).collect()).unwrap_or_default() };
    Spec { vars: l("vars"), acts: l("acts"), flips: l("flips"), order: Vec::new() }
}
