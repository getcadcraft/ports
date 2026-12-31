//! view-turn.js (0.17.0) against the JS: `node tests/oracle_js/view_turn.mjs <partcraft-0.17.0>/app > tests/data/view_turn_oracle.json`.

mod p1common;

use cc_part::jv;
use cc_part::view_turn as v;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/view_turn_oracle.json");

fn arr3(x: &Value) -> [f64; 3] {
    let a: Vec<f64> = x.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
    [a[0], a[1], a[2]]
}
fn arr4(x: &Value) -> [f64; 4] {
    let a: Vec<f64> = x.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
    [a[0], a[1], a[2], a[3]]
}
fn f(x: &Value) -> f64 {
    match x {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Inf" => f64::INFINITY,
        Value::String(s) if s == "-Inf" => f64::NEG_INFINITY,
        n => n.as_f64().unwrap(),
    }
}
fn cam(x: &Value) -> v::Cam {
    v::Cam { pos: arr3(&x["pos"]), right: arr3(&x["right"]), up: arr3(&x["up"]) }
}
fn opt(c: &Value, k: &str, undef: &str) -> Option<Value> {
    if c[undef].as_bool() == Some(true) { None } else { Some(c[k].clone()) }
}

#[test]
fn view_turn_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    let k = &root["consts"];
    same(&k["sets"], &json!(v::SETS), "sets", &mut bad);
    same(&k["actions"], &json!(v::ACTIONS), "actions", &mut bad);
    same(&k["steps"], &json!(v::STEPS), "steps", &mut bad);
    same(&k["roll"], &json!(v::ROLL_STEPS), "roll steps", &mut bad);
    same(&k["defaults"], &v::view_defaults(), "defaults", &mut bad);
    same(&k["min"], &json!(v::SPEED_MIN), "min", &mut bad);
    same(&k["max"], &json!(v::SPEED_MAX), "max", &mut bad);
    same(&k["level"], &json!({"shift": v::LEVEL_KEY.0, "alt": v::LEVEL_KEY.1}), "level key", &mut bad);
    for (i, c) in root["clean"].as_array().unwrap().iter().enumerate() {
        let base = if c["base"].is_null() { v::view_defaults() } else { c["base"].clone() };
        let given = opt(c, "v", "undef");
        same(&c["r"], &v::clean_view(given.as_ref(), &base), &format!("clean[{i}] {}", c["v"]), &mut bad);
    }
    for (i, c) in root["map"].as_array().unwrap().iter().enumerate() {
        let p = opt(c, "p", "undefP");
        let pr = opt(c, "pr", "undefPr").filter(|x| !x.is_null());
        let ob = c["ob"].as_str().unwrap_or("left");
        same(&c["r"], &v::mouse_map(p.as_ref(), pr.as_ref(), ob), &format!("map[{i}] {} {} {}", c["p"], c["pr"], c["ob"]), &mut bad);
    }
    for (i, c) in root["chord"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(v::chord_action(&c["m"], c["b"].as_i64().unwrap() as i32)), &format!("chord[{i}] {}", c["b"]), &mut bad);
    }
    for (i, c) in root["describe"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &v::describe(&c["m"]), &format!("describe[{i}]"), &mut bad);
    }
    for (n, run) in root["pad"].as_array().unwrap().iter().enumerate() {
        let mut s = v::pad_start();
        same(&run["start"], &s, &format!("pad[{n}] start"), &mut bad);
        for (i, st) in run["steps"].as_array().unwrap().iter().enumerate() {
            s = v::pad_step(&s, &st["ev"]);
            same(&st["s"], &s, &format!("pad[{n}] step {i}"), &mut bad);
        }
    }
    for (i, c) in root["wheel"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(v::mouse_wheel_like(&c["e"])), &format!("wheel[{i}]"), &mut bad);
    }
    for (i, c) in root["levelKey"].as_array().unwrap().iter().enumerate() {
        let ev = c["flags"]
            .as_array()
            .map(|a| (a[0].as_bool().unwrap(), a[1].as_bool().unwrap(), a[2].as_bool().unwrap(), a[3].as_bool().unwrap()));
        same(&c["r"], &json!(v::level_key(ev)), &format!("levelKey[{i}]"), &mut bad);
    }
    for (i, c) in root["drag"].as_array().unwrap().iter().enumerate() {
        let (p, n) = (&c["p"], &c["n"]);
        let sp = if c["sp"].is_null() { 1.0 } else { c["sp"].as_f64().unwrap() };
        let got = v::drag_turn([f(&p[0]), f(&p[1])], [f(&n[0]), f(&n[1])], (f(&c["sz"]["w"]), f(&c["sz"]["h"])), sp);
        same(
            &c["r"],
            &json!(got.iter().map(|x| jv::num(*x)).collect::<Vec<_>>()),
            &format!("drag[{i}] {} {} {} {}", c["p"], c["n"], c["sz"], c["sp"]),
            &mut bad,
        );
    }
    for (i, c) in root["q"].as_array().unwrap().iter().enumerate() {
        let op = c["op"].as_str().unwrap();
        let got: Vec<f64> = match op {
            "fromVector" => v::q_from_vector(arr3(&c["v"])).to_vec(),
            "mul" => v::q_mul(arr4(&c["a"]), arr4(&c["b"])).to_vec(),
            "rotate" => v::q_rotate(arr4(&c["q"]), arr3(&c["v"])).to_vec(),
            "snap" => v::q_snap(arr4(&c["q"]), f(&c["s"])).to_vec(),
            _ => vec![v::snap_angle(f(&c["a"]), f(&c["s"]))],
        };
        let want = if op == "snapAngle" { c["r"].clone() } else { c["r"].clone() };
        let got_v = if op == "snapAngle" { jv::num(got[0]) } else { Value::Array(got.iter().map(|x| jv::num(*x)).collect()) };
        same(&want, &got_v, &format!("q[{i}] {op}"), &mut bad);
    }
    for (i, c) in root["roll"].as_array().unwrap().iter().enumerate() {
        let got = v::roll_up(arr3(&c["dir"]), arr3(&c["up"]), c["deg"].as_f64().unwrap());
        same(&c["r"], &Value::Array(got.iter().map(|x| jv::num(*x)).collect()), &format!("roll[{i}]"), &mut bad);
    }
    for (i, c) in root["level"].as_array().unwrap().iter().enumerate() {
        let mu = if c["mu"].is_null() { [0.0, 1.0, 0.0] } else { arr3(&c["mu"]) };
        let got = v::level_up(arr3(&c["dir"]), mu).map_or(Value::Null, |g| Value::Array(g.iter().map(|x| jv::num(*x)).collect()));
        same(&c["r"], &got, &format!("level[{i}] {}", c["dir"]), &mut bad);
    }
    for (i, c) in root["hold"].as_array().unwrap().iter().enumerate() {
        let got = v::hold_shift(arr3(&c["P"]), &cam(&c["a"]), &cam(&c["b"]));
        same(&c["r"], &Value::Array(got.iter().map(|x| jv::num(*x)).collect()), &format!("hold[{i}]"), &mut bad);
    }
    report("view_turn", &bad);
}
