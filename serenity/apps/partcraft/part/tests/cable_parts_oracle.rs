//! cable-parts.js and cable-path.js (0.17.0) against the JS: `node tests/cable_parts_oracle.mjs <partcraft-0.17.0>/app > tests/data/cable_parts_oracle.json`.
//! The oracle lists features and, for each call, the feature's index and the JS answer. A call the JS threw on is not compared.

mod p1common;

use cc_part::cable_parts as c;
use cc_part::cable_path as p;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cable_parts_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn rows(f: &Value) -> Vec<Value> {
    jv::arr(f.get("path")).to_vec()
}

#[test]
fn cable_parts_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let k = &root["consts"];
    same(&k["CABLE_FITTINGS"], &json!(c::CABLE_FITTINGS), "CABLE_FITTINGS", &mut bad);
    same(&k["CABLE_KINDS"], &json!(c::CABLE_KINDS), "CABLE_KINDS", &mut bad);
    for (name, v) in [
        ("CHANNEL_LEAST_LEFT", c::CHANNEL_LEAST_LEFT),
        ("CHANNEL_MAX_PIECES", c::CHANNEL_MAX_PIECES),
        ("CHAIN_LEAST_WALL", c::CHAIN_LEAST_WALL),
        ("CHAIN_LEAST_PIN", c::CHAIN_LEAST_PIN),
        ("CHAIN_MAX_LINKS", c::CHAIN_MAX_LINKS),
        ("CHAIN_END_SIDE", c::CHAIN_END_SIDE),
        ("CHAIN_END_SKIN", c::CHAIN_END_SKIN),
        ("CHAIN_END_UNDER", c::CHAIN_END_UNDER),
        ("CHANNEL_MAX_ROWS", p::CHANNEL_MAX_ROWS),
    ] {
        same(&k[name], &json!(v), name, &mut bad);
    }
    same(&k["CHAIN_ENDS"], &json!(c::CHAIN_ENDS), "CHAIN_ENDS", &mut bad);
    same(&k["CHAIN_END_SCREWS"], &json!(c::CHAIN_END_SCREWS), "CHAIN_END_SCREWS", &mut bad);
    same(&k["CHAIN_END_DEFAULTS"], &c::chain_end_defaults(), "CHAIN_END_DEFAULTS", &mut bad);
    same(&k["PATH_DIRS"], &json!(p::PATH_DIRS), "PATH_DIRS", &mut bad);
    same(&k["PATH_PLACES"], &json!(p::PATH_PLACES), "PATH_PLACES", &mut bad);
    same(&k["PATH_DEFAULT"], &p::path_default(), "PATH_DEFAULT", &mut bad);
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, call) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if call["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[call["i"].as_u64().unwrap_or(0) as usize]);
        let arg = un(&call["arg"]);
        let num = |v: &Value| jv::as_num(Some(v)).unwrap_or(f64::NAN);
        let plan = || c::channel_plan(&f);
        let name = call["fn"].as_str().unwrap_or("");
        let got: Value = match name {
            "channelProblem" => c::channel_problem(&f).unwrap_or(Value::Null),
            "chainProblem" => c::chain_problem(&f).unwrap_or(Value::Null),
            "channelPlan" => plan().to_json(),
            "channelArms" => c::channel_arms(&f, &plan()),
            "channelSpan" => json!(jv::num(c::channel_span(&f, &plan()))),
            "lidFacts" => c::lid_facts(&f),
            "endFacts" => c::end_facts(&f).map_or(Value::Null, |e| e.to_json()),
            "chainFacts" => c::chain_facts(&f, false).to_json(),
            "chainFactsEnds" => c::chain_facts(&f, true).to_json(),
            "chainPose" => json!(
                c::chain_pose(&f, num(&arg))
                    .iter()
                    .map(|q| json!({"x": jv::num(q[0]), "y": jv::num(q[1]), "a": jv::num(q[2])}))
                    .collect::<Vec<_>>()
            ),
            "cableShows" => json!(c::cable_shows(&f, arg.as_str().unwrap_or(""))),
            "chainEnded" => json!(c::chain_ended(&f)),
            "pathOf" => p::path_of(&rows(&f)).to_json(),
            "pathAt" => p::path_at(&p::path_of(&rows(&f)), num(&arg)).to_json(),
            "pathStations" => {
                let pp = p::path_of(&rows(&f));
                json!(p::path_stations(&pp, 0.0, pp.total, num(&arg), &[]).iter().map(p::At::to_json).collect::<Vec<_>>())
            }
            "pathPlanar" => json!(p::path_planar(&p::path_of(&rows(&f)))),
            "pathSpan" => {
                let pp = p::path_of(&rows(&f));
                let a: Vec<f64> = jv::arr(Some(&arg)).iter().map(num).collect();
                json!(p::path_span(&pp, a[0] * pp.total, a[1] * pp.total, a[2], a[3]).map(jv::num))
            }
            "pathPieces" => p::path_pieces(&f, &plan(), &p::path_of(&rows(&f))).to_json(),
            "pathRoom" => {
                let (side, height) = p::path_room(&f, &plan());
                json!({"side": jv::num(side), "height": jv::num(height)})
            }
            "leastRadius" => json!(jv::num(p::least_radius(&f, &plan(), if arg.is_null() { None } else { Some(&arg) }))),
            "pathProblem" => p::path_problem(&f, &plan()).unwrap_or(Value::Null),
            "goodRows" => json!(p::good_rows(f.get("path"))),
            "rollOf" => json!(jv::num(p::roll_of(if arg.is_null() { None } else { Some(&arg) }))),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&call["out"], &got, &format!("#{n} {name} {arg} {f}"), &mut bad);
    }
    assert!(done > 2500, "only {done} calls compared");
    report("cable-parts", &bad);
}
