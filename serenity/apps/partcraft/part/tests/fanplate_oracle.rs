//! fanplate.js (0.17.0) against the JS: `node tests/fanplate_oracle.mjs <partcraft-0.17.0>/app > tests/data/fanplate_oracle.json`.

mod p1common;

use cc_part::fanplate as p;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/fanplate_oracle.json");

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
fn pts(v: &[[f64; 2]]) -> Value {
    json!(v.iter().map(|q| q.map(jv::num)).collect::<Vec<_>>())
}

#[test]
fn fanplate_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let c = &root["consts"];
    let frames: serde_json::Map<String, Value> =
        p::FAN_FRAMES.iter().map(|r| (format!("{}", r.0), json!({"spacing": r.1, "hole": r.2, "open": r.3}))).collect();
    same(&c["FAN_FRAMES"], &Value::Object(frames), "FAN_FRAMES", &mut bad);
    same(&c["FAN_SIZES"], &json!(p::fan_sizes_list()), "FAN_SIZES", &mut bad);
    same(&c["FAN_GRILLES"], &json!(p::FAN_GRILLES), "FAN_GRILLES", &mut bad);
    same(&c["PLATE_SQUARES"], &json!(p::PLATE_SQUARES), "PLATE_SQUARES", &mut bad);
    same(&c["FANPLATE_KINDS"], &json!(p::FANPLATE_KINDS), "FANPLATE_KINDS", &mut bad);
    same(&c["MONITOR_HOLE"], &json!(p::MONITOR_HOLE), "MONITOR_HOLE", &mut bad);
    same(&c["GUARD_MAX"], &json!(p::GUARD_MAX), "GUARD_MAX", &mut bad);
    for k in p::FANPLATE_KINDS {
        same(&c["FANPLATE_DEFAULTS"][k], &p::fanplate_defaults(k).unwrap_or(Value::Null), &format!("defaults.{k}"), &mut bad);
        same(&c["FANPLATE_FIELDS"][k], &json!(p::fanplate_fields(k)), &format!("fields.{k}"), &mut bad);
    }
    for h in root["holes"].as_array().expect("holes") {
        same(&h["out"], &pts(&p::fan_holes(h["s"].as_f64().unwrap_or(f64::NAN))), &format!("fanHoles {}", h["s"]), &mut bad);
    }
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[c["i"].as_u64().unwrap_or(0) as usize]);
        let name = c["fn"].as_str().unwrap_or("");
        let got = match name {
            "fanplateProblem" => p::fanplate_problem(&f).unwrap_or(Value::Null),
            "fanplateShows" => json!(p::fanplate_shows(&f, c["arg"].as_str().unwrap_or(""))),
            "fanSizes" => p::fan_sizes(&f).map_or(Value::Null, |s| {
                jv::obj(vec![
                    ("size", jv::num(s.size)),
                    ("spacing", jv::num(s.spacing)),
                    ("hole", jv::num(s.hole)),
                    ("open", jv::num(s.open)),
                ])
            }),
            "fanblankGeometry" => p::fanblank_geometry(&f).map_or(Value::Null, |g| g.to_json()),
            "fanblankFacts" => p::fanblank_facts(&f).unwrap_or(Value::Null),
            "plateHole" => json!(jv::num(p::plate_hole(&f))),
            "plateSquares" => json!(p::plate_squares(&f).into_iter().map(jv::num).collect::<Vec<_>>()),
            "plateHoles" => pts(&p::plate_holes(&f)),
            "monitorFacts" => p::monitor_facts(&f),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{n} {name} {f}"), &mut bad);
    }
    assert!(done > 1500, "only {done} calls compared");
    report("fanplate", &bad);
}
