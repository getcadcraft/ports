//! weldment.js (0.17.0) against the JS: `tests/weldment_oracle.mjs` ran `readMember` (good and hostile features), the corner
//! names, the uses checks, `memberDeps`, `plateHoles`, `sectionArcs`, `profileLoops` and `memberFrame` under node:
//! `node tests/weldment_oracle.mjs <partcraft-0.17.0>/app > tests/data/weldment_oracle.json`. The section lookup and the
//! own-profile cleaner (modules not in the Rust tree) are given the JS's own answers.

mod common;

use cc_part::weldment as w;
use common::compare;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/weldment_oracle.json");

fn loops_of(v: Option<&Value>) -> Vec<Vec<[f64; 2]>> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|l| {
                    l.as_array()
                        .map(|p| p.iter().map(|q| [q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN)]).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default()
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = v.and_then(Value::as_array).cloned().unwrap_or_default();
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}

#[test]
fn weldment_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut by_name: HashMap<String, Vec<Vec<[f64; 2]>>> = HashMap::new();
    for c in cases {
        if c["op"] == "profileLoops" && !c["args"]["loops"].is_null() {
            if let Some(n) = c["args"]["name"].as_str() {
                by_name.insert(n.to_string(), loops_of(c["args"].get("loops")));
            }
        }
    }
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "readMember" => {
                let ids: HashSet<String> =
                    a["ids"].as_array().map(|x| x.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let types: HashMap<String, String> = a["types"]
                    .as_object()
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
                    .unwrap_or_default();
                let sec = a["sec"].as_str().map(str::to_string);
                let own = (!a["own"].is_null()).then(|| a["own"].clone());
                let ms = |_: &str| sec.clone();
                let co = |_: &Value| own.clone();
                let ctx = w::ReadCtx { ids: &ids, types: &types, member_section: &ms, clean_own: &co };
                let mut g = a["g0"].clone();
                w::read_member(&a["f"], &mut g, &ctx).map(|r| {
                    let keys: Vec<Value> = g.as_object().map(|m| m.keys().map(|k| json!(k)).collect()).unwrap_or_default();
                    json!({"r": r, "g": g, "keys": keys})
                })
            }
            "cornerKey" => Ok(json!(w::corner_key(&a["a"], &a["b"]))),
            "segName" => Ok(json!(w::seg_name(&a["a"]))),
            "cornerKeyOk" => Ok(json!(w::corner_key_ok(a["k"].as_str().unwrap_or("")))),
            "usesMember" => Ok(json!(w::uses_member(&a["part"]))),
            "usesMemberPlates" => Ok(json!(w::uses_member_plates(&a["part"]))),
            "usesMemberCorners" => Ok(json!(w::uses_member_corners(&a["part"]))),
            "usesMemberJointPlates" => Ok(json!(w::uses_member_joint_plates(&a["part"]))),
            "memberDeps" => Ok(Value::Array(w::member_deps(&a["f"]))),
            "plateHoles" => {
                let h = &a["h"];
                let g = |k: &str| h[k].as_f64().unwrap_or(f64::NAN);
                Ok(json!(w::plate_holes(g("rows"), g("cols"), g("d"))))
            }
            "sectionArcs" => {
                Ok(Value::Array(w::section_arcs(&loops_of(a.get("loops"))).iter().map(|c| json!([nj(c[0]), nj(c[1]), nj(c[2])])).collect()))
            }
            "profileLoops" => {
                let loops = if a["loops"].is_null() {
                    by_name.get(a["ref"].as_str().unwrap_or("")).cloned().unwrap_or_default()
                } else {
                    loops_of(a.get("loops"))
                };
                let p = w::profile_loops_from(&loops, a["anchor"].as_str().unwrap_or(""));
                let l: Vec<Value> = p.loops.iter().map(|l| Value::Array(l.iter().map(|q| json!([nj(q[0]), nj(q[1])])).collect())).collect();
                Ok(json!({"loops": l, "a": [nj(p.a[0]), nj(p.a[1])], "w": nj(p.w), "h": nj(p.h), "R": nj(p.r)}))
            }
            "memberFrame" => {
                let (u, v) = w::member_frame(p3(a.get("d")), a["rotate"].as_f64().unwrap_or(0.0));
                Ok(json!({"u": [nj(u[0]), nj(u[1]), nj(u[2])], "v": [nj(v[0]), nj(v[1]), nj(v[2])]}))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 250, "{} cases", cases.len());
}
