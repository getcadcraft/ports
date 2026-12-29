//! seatpad.js (0.17.0) against the JS: `node tests/seatpad_oracle.mjs <partcraft-0.17.0>/app > tests/data/seatpad_oracle.json`.

mod p1common;

use cc_part::jv;
use cc_part::seatpad as s;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/seatpad_oracle.json");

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
fn nums(v: &Value) -> Vec<f64> {
    jv::arr(Some(v)).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn v3(v: &Value) -> [f64; 3] {
    let a = nums(v);
    [a[0], a[1], a[2]]
}

#[test]
fn seatpad_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let c = &root["consts"];
    same(&c["SEAT_SHAPES"], &json!(s::SEAT_SHAPES), "SEAT_SHAPES", &mut bad);
    same(&c["SEAT_FACINGS"], &json!(s::SEAT_FACINGS), "SEAT_FACINGS", &mut bad);
    same(&c["SEAT_PLANES"], &json!(s::SEAT_PLANES), "SEAT_PLANES", &mut bad);
    same(&c["SEAT_AXES"], &json!(s::SEAT_AXES), "SEAT_AXES", &mut bad);
    for (k, v) in [
        ("SEAT_OVERLAP", s::SEAT_OVERLAP),
        ("SEAT_DRAFT_MAX", s::SEAT_DRAFT_MAX),
        ("SEAT_PLAY", s::SEAT_PLAY),
        ("SEAT_PROUD", s::SEAT_PROUD),
        ("FOOT_GAP", s::FOOT_GAP),
        ("SEAT_FLOOR", s::SEAT_FLOOR),
    ] {
        same(&c[k], &json!(v), k, &mut bad);
    }
    let table: serde_json::Map<String, Value> = s::BUMPERS.iter().map(|b| (b.0.to_string(), json!([b.1, b.2, b.3]))).collect();
    same(&c["BUMPERS"], &Value::Object(table), "BUMPERS", &mut bad);
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[c["i"].as_u64().unwrap_or(0) as usize]);
        let name = c["fn"].as_str().unwrap_or("");
        let arg = un(&c["arg"]);
        let got = match name {
            "seatpadProblem" => s::seatpad_problem(&f).unwrap_or(Value::Null),
            "seatEffective" => s::seat_effective(&f),
            "bumperFacts" => s::bumper_facts(&f).unwrap_or(Value::Null),
            "seatHalf" => json!(s::seat_half(&f).map(jv::num)),
            "seatGrown" => json!(s::seat_grown(&f, arg.as_f64().unwrap_or(f64::NAN)).map(jv::num)),
            "seatpadShows" => json!(s::seatpad_shows(&f, arg.as_str().unwrap_or(""))),
            "seatpadFacts" => s::seatpad_facts(&f),
            "usesBumper" => json!(s::uses_bumper(&f)),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{n} {name} {f}"), &mut bad);
    }
    assert!(done > 1500, "only {done} calls compared");
    let mut hits = 0;
    for (n, r) in root["rays"].as_array().expect("rays").iter().enumerate() {
        if r["out"].get("threw").is_some() {
            continue;
        }
        let p = nums(&r["P"]);
        let idx: Vec<usize> = nums(&r["I"]).iter().map(|&x| x as usize).collect();
        let got = s::line_hits(&p, &idx, v3(&r["o"]), v3(&r["d"]));
        hits += got.len();
        let got: Vec<Value> = got.iter().map(|h| json!({"t": jv::num(h.t), "n": h.n.map(jv::num), "up": h.up})).collect();
        same(&r["out"], &Value::Array(got), &format!("ray #{n}"), &mut bad);
    }
    assert!(hits > 100, "only {hits} ray hits");
    for r in root["samples"].as_array().expect("samples") {
        let got = s::seat_samples(r["shape"].as_str().unwrap_or(""), r["rx"].as_f64().unwrap_or(0.0), r["ry"].as_f64().unwrap_or(0.0));
        same(&r["out"], &json!(got.iter().map(|p| p.map(jv::num)).collect::<Vec<_>>()), &format!("seatSamples {}", r["shape"]), &mut bad);
    }
    report("seatpad", &bad);
}
