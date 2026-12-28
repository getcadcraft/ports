//! cutters-model.js, the rules and numbers (draw/cutters_model.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/cutters_model_oracle.json by:
//!   node tests/cutters_model_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::cutters_model as cm;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn ok(v: J) -> J {
    json!({ "ok": v })
}
/// `Number(v)` of a value the oracle writes (numbers, numeric strings, missing)
fn num(v: Option<&J>) -> f64 {
    match v {
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(J::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|q| [num(q.get(0)), num(q.get(1))]).collect()).unwrap_or_default()
}
fn shape(v: &J) -> cm::Shape {
    cm::Shape {
        shape: v["shape"].as_str().unwrap_or("").into(),
        width: num(v.get("width")),
        depth: num(v.get("depth")),
        height: num(v.get("height")),
        diameter: num(v.get("diameter")),
        points: pts(&v["points"]),
    }
}
fn m4(v: &J) -> [f64; 16] {
    let mut o = [0.0; 16];
    for (i, x) in v.as_array().unwrap().iter().enumerate() {
        o[i] = f(x);
    }
    o
}
fn v3(v: &J) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn the_rules_and_numbers() {
    let d = load("cutters_model_oracle.json");
    let c = &d["cases"];
    for e in c["frame"].as_array().unwrap() {
        close(&json!(cm::frame_of(v3(&e["origin"]), v3(&e["angles"]))), &e["out"], "frame");
    }
    for e in c["sleeve"].as_array().unwrap() {
        let cl = if e["clearance"].is_null() { cm::SLEEVE_CLEARANCE } else { f(&e["clearance"]) };
        let got = match cm::sleeve_size(&shape(&e["c"]), cl) {
            cm::Sleeve::Diameter(d) => json!({ "diameter": d }),
            cm::Sleeve::Box { width, depth } => json!({ "width": width, "depth": depth }),
        };
        close(&ok(got), &e["out"], "sleeve");
    }
    for e in c["profile"].as_array().unwrap() {
        close(&ok(json!(cm::profile_points(&shape(&e["c"])))), &e["out"], "profile");
    }
    for e in c["corners"].as_array().unwrap() {
        close(&ok(json!(cm::corners_of(&shape(&e["c"]), &m4(&e["M"])))), &e["out"], "corners");
    }
    for e in c["pts"].as_array().unwrap() {
        let p: Vec<[f64; 2]> = e["p"].as_array().unwrap().iter().map(|q| [f(&q[0]), f(&q[1])]).collect();
        close(&ok(json!(cm::pts_text(&p))), &e["out"], "pts");
    }
    for e in c["ptsOf"].as_array().unwrap() {
        close(&ok(json!(cm::pts_of(e["s"].as_str().unwrap_or("")))), &e["out"], "ptsOf");
    }
    let mut refused = 0;
    for e in c["check"].as_array().unwrap() {
        let s = &e["spec"];
        let spec = cm::Spec {
            shape: s["shape"].as_str().map(str::to_string),
            source: s.get("source").is_some_and(|v| v.as_str().is_some_and(|t| !t.is_empty())),
            width: num(s.get("width")),
            depth: num(s.get("depth")),
            height: num(s.get("height")),
            diameter: num(s.get("diameter")),
            points: pts(&s["points"]),
        };
        let got = match cm::check_spec(&spec) {
            Ok((shape, p)) => json!({ "ok": { "shape": shape, "pts": p } }),
            Err(er) => {
                refused += 1;
                json!({ "threw": er.0 })
            }
        };
        close(&got, &e["out"], "check");
    }
    assert!(refused >= 8);
}
