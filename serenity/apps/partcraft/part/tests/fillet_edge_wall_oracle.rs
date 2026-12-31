//! fillet-section.js, edge-run.js and wall-rule.js against the 0.17.0 JavaScript.
//! Expected values: tests/oracle_js/fillet_edge_wall_oracle.mjs run under node on the real 0.17.0 app (see its header).

mod common;
use cc_part::edge_run::{RunBuild, edge_run, runs_on};
use cc_part::fillet_section as fs;
use cc_part::wall_rule as wr;
use common::close;
use serde_json::{Value, json};

fn data() -> Value {
    serde_json::from_str(include_str!("data/fillet_edge_wall_oracle.json")).expect("oracle json")
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
/// A number a JS answer saved (NaN and Infinity come back as text).
fn num_of(v: &Value) -> Value {
    match v {
        Value::Number(_) => v.clone(),
        _ => v.clone(),
    }
}
fn rows(v: &[Vec<f64>]) -> Value {
    Value::Array(v.iter().map(|r| Value::Array(r.iter().map(|x| js_num(*x)).collect())).collect())
}
fn js_num(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { json!(x.to_string().replace("inf", "Infinity")) }
}

#[test]
fn fillet_section_matches_js() {
    let d = data();
    let mut bad = Vec::new();
    for c in d["sections"].as_array().expect("sections") {
        // JSON drops NaN/Infinity to strings in the oracle; restore the feature the JS saw
        let f = &c["f"];
        close(&c["section"], &json!(fs::section_of(f)), &format!("sectionOf {f}"), &mut bad);
        close(&c["rho"], &json!(fs::rho_of(f)), &format!("rhoOf {f}"), &mut bad);
        close(&c["weight"], &json!(fs::weight_of(f)), &format!("weightOf {f}"), &mut bad);
    }
    for c in d["handles"].as_array().expect("handles") {
        let w = c["weight"].as_f64().unwrap_or(fs::WEIGHT_DEFAULT);
        let h = fs::tangent_handle(c["turn"].as_f64().unwrap_or(0.0), w);
        let got = json!({ "h": h.h, "m": h.m, "maxWeight": h.max_weight });
        close(&c["h"], &got, &format!("tangentHandle {} {w}", c["turn"]), &mut bad);
    }
    for c in d["turnList"].as_array().expect("turns") {
        let t = fs::turn_at(&nums(&c["a"]), &nums(&c["x"]), &nums(&c["b"]));
        close(&c["turn"], &js_num(t), &format!("turnAt {}", c["a"]), &mut bad);
    }
    for c in d["curves"].as_array().expect("curves") {
        let (a, x, b) = (nums(&c["a"]), nums(&c["x"]), nums(&c["b"]));
        let sec = c["section"].as_str().unwrap_or("");
        let rho = c["rho"].as_f64().unwrap_or(0.5);
        let n = usize::try_from(c["count"].as_u64().unwrap_or(0)).unwrap_or(0);
        let pts = fs::section_points(&a, &x, &b, sec, rho, n);
        let name = format!("sectionPoints {sec} {rho} {n} {}", c["a"]);
        close(&c["pts"], &rows(&pts), &name, &mut bad);
        let cv = fs::section_curve(&a, &x, &b, sec, rho);
        close(&c["curve"], &json!({ "cvs": rows(&cv.cvs), "w": cv.w }), &format!("{name} curve"), &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(30)]);
}

#[test]
fn edge_run_matches_js() {
    let d = data();
    let builds: std::collections::HashMap<String, RunBuild> =
        d["builds"].as_object().expect("builds").iter().map(|(k, v)| (k.clone(), RunBuild::from_json(v))).collect();
    let mut bad = Vec::new();
    for r in d["runs"].as_array().expect("runs") {
        let Some(ei) = r["ei"].as_u64().and_then(|e| usize::try_from(e).ok()) else { continue };
        let b = &builds[r["build"].as_str().unwrap_or("")];
        let ex: Vec<usize> = r["excl"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_u64().and_then(|x| usize::try_from(x).ok())).collect())
            .unwrap_or_default();
        let got = edge_run(b, ei, &|i| !ex.contains(&i));
        let got: Vec<Value> = got.into_iter().map(|(i, s)| json!([i, s])).collect();
        let name = format!("edgeRun {} {ei} {ex:?}", r["build"]);
        close(&r["run"], &Value::Array(got), &name, &mut bad);
        if !r["runsOn"].is_null() {
            close(&r["runsOn"], &json!(runs_on(b, ei)), &format!("runsOn {} {ei}", r["build"]), &mut bad);
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(30)]);
}

#[test]
fn wall_rule_matches_js() {
    let d = data();
    let mut bad = Vec::new();
    for c in d["reads"].as_array().expect("reads") {
        let got = wr::read_wall_rule(Some(&c["raw"]));
        close(&c["out"], &got.unwrap_or(Value::Null), &format!("readWallRule {}", c["raw"]), &mut bad);
    }
    let kv = |v: Vec<(String, f64)>| {
        let mut o = serde_json::Map::new();
        for (k, x) in v {
            o.insert(k, json!(x));
        }
        Value::Object(o)
    };
    for c in d["values"].as_array().expect("values") {
        let part = json!({ "features": [], "wallRule": c["rule"] });
        let part = if c["rule"].is_null() { json!({ "features": [] }) } else { part };
        close(&c["v"], &kv(wr::rule_values(&part, &c["f"])), &format!("ruleValues {} {}", c["rule"], c["f"]), &mut bad);
    }
    for c in d["starts"].as_array().expect("starts") {
        let part = if c["rule"].is_null() { json!({ "features": [] }) } else { json!({ "features": [], "wallRule": c["rule"] }) };
        let mut f = c["f"].clone();
        let ret = wr::start_from_rule(&part, &mut f, &c["given"]);
        let name = format!("startFromRule {} {} {}", c["rule"], c["f"], c["given"]);
        close(&c["ret"], &json!(ret), &name, &mut bad);
        close(&c["g"], &f, &name, &mut bad);
    }
    for c in d["applies"].as_array().expect("applies") {
        let mut part = c["before"].clone();
        let ch = wr::apply_wall_rule(&mut part);
        close(&c["changed"], &json!(ch), "applyWallRule changed", &mut bad);
        close(&c["after"], &part, "applyWallRule part", &mut bad);
    }
    let mut part = json!({ "features": [] });
    for c in d["sets"].as_array().expect("sets") {
        let v = if c["v"].is_null() { None } else { Some(&c["v"]) };
        let v = match v {
            Some(Value::String(s)) if s == "NaN" => Some(cc_part::jv::num(f64::NAN)),
            Some(o) => Some(o.clone()),
            None => None,
        };
        let e = wr::set_rule_value(&mut part, c["k"].as_str().unwrap_or(""), v.as_ref());
        close(&c["err"], &e.map_or(Value::Null, Value::String), &format!("setRuleValue {} {}", c["k"], c["v"]), &mut bad);
        close(&c["wallRule"], part.get("wallRule").unwrap_or(&Value::Null), &format!("setRuleValue part {} {}", c["k"], c["v"]), &mut bad);
    }
    for c in d["typedOut"].as_array().expect("typed") {
        close(&c["v"], &js_num(wr::typed(c["s"].as_str().unwrap_or(""))), &format!("typed {}", c["s"]), &mut bad);
    }
    for (c, r) in d["fol"].as_array().expect("fol").iter().zip(d["rules"].as_array().expect("rules")) {
        let steps = d["steps"].as_array().expect("steps");
        let fs_: Vec<Value> = steps
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let mut f = f.clone();
                f["id"] = json!(format!("f{i}"));
                if i % 2 == 0 {
                    f["followWall"] = json!(true);
                }
                f
            })
            .collect();
        let part = if r.is_null() { json!({ "features": fs_ }) } else { json!({ "features": fs_, "wallRule": r }) };
        close(&c["n"], &json!(wr::followers(&part).len()), "followers", &mut bad);
        close(&c["share"], &json!(wr::rib_share(&part)), "ribShare", &mut bad);
    }
    let _ = num_of(&Value::Null);
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(30)]);
}
