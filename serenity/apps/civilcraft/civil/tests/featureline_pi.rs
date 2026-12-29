//! featureline-pi.js (0.17.0), every exported function, against the module run under Node:
//!   node fp_oracle.mjs > tests/data/featureline_pi_oracle.json
//! (lines from filletPis on pseudo-random PIs from a fixed seed plus hand-made lines with arcs, open and closed; every node of
//! every line moved and given radii; radius through a point; nonTangent and makeTangent on those and on random jittered arcs.)

mod oracle_util;
use cc_civil::featureline_pi as fp;
use fp::{PiIn, Pt2};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/featureline_pi_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn pt(v: &Value) -> Pt2 {
    Pt2 { x: num(&v["x"]), y: num(&v["y"]) }
}
fn fil(r: &fp::Fillet) -> Value {
    json!({ "pts": r.pts.clone().map_or(Value::Null, Value::Array), "problem": r.problem, "at": r.at })
}
fn opt(r: Option<f64>) -> Value {
    r.map_or(Value::Null, |v| json!(v))
}
fn nodes(f: &Value) -> Value {
    json!(fp::nodes_of(f).iter().map(fp::NodeOut::to_value).collect::<Vec<_>>())
}
fn nt(f: &Value) -> Value {
    json!(fp::non_tangent(f).iter().map(|(v, d)| json!({ "v": v, "defl": d })).collect::<Vec<_>>())
}
fn mk(f: &Value) -> Value {
    let t = fp::make_tangent(f);
    json!({ "f": t.f, "fixed": t.fixed, "left": t.left })
}

#[test]
fn fillet_pis_and_nodes() {
    let o = oracle();
    assert_eq!(o["consts"]["TAN_TOL"].as_f64(), Some(fp::TAN_TOL));
    let got: Vec<Value> = list(&o["in"]["pis"])
        .iter()
        .map(|c| {
            let pis: Vec<PiIn> = list(&c["pis"])
                .iter()
                .map(|p| PiIn {
                    x: num(&p["x"]),
                    y: num(&p["y"]),
                    z: if p.get("z").is_some() { num(&p["z"]) } else { f64::NAN },
                    r: p.get("r").and_then(Value::as_f64),
                })
                .collect();
            fil(&fp::fillet_pis(&pis, c["closed"].as_bool().unwrap_or(false)))
        })
        .collect();
    assert_same(&o["filletPis"], &json!(got), "filletPis");
    let lines = list(&o["in"]["lines"]);
    assert_same(&o["nodesOf"], &json!(lines.iter().map(nodes).collect::<Vec<_>>()), "nodesOf");
    assert_same(&o["nodesOfEmpty"], &json!([nodes(&Value::Null), nodes(&json!({})), nodes(&json!({ "pts": [] }))]), "nodesOf empty");
    assert_same(&o["nonTangent"], &json!(lines.iter().map(nt).collect::<Vec<_>>()), "nonTangent");
    assert_same(&o["nonTangentEmpty"], &json!([nt(&Value::Null), nt(&json!({ "pts": [] }))]), "nonTangent empty");
    let arcs = list(&o["in"]["arcs"]);
    assert_same(&o["nonTangentRandom"], &json!(arcs.iter().map(nt).collect::<Vec<_>>()), "nonTangent random");
    assert_same(&o["nodesRandom"], &json!(arcs.iter().map(nodes).collect::<Vec<_>>()), "nodesOf random");
}

#[test]
fn edits_and_radius() {
    let o = oracle();
    let lines = list(&o["in"]["lines"]);
    let moves = list(&o["in"]["moves"]);
    let got: Vec<Value> = moves
        .iter()
        .map(|m| {
            fp::move_pi(&lines[m["li"].as_u64().unwrap_or(0) as usize], m["k"].as_u64().unwrap_or(0) as usize, num(&m["x"]), num(&m["y"]))
                .to_value()
        })
        .collect();
    assert_same(&o["movePi"], &json!(got), "movePi");
    let want = list(&o["setPiRadius"]);
    let got: Vec<Value> = want
        .iter()
        .map(|w| {
            let f = &lines[w["li"].as_u64().unwrap_or(0) as usize];
            let r = if w["r"].is_null() { f64::NAN } else { num(&w["r"]) };
            json!({ "li": w["li"], "k": w["k"], "r": w["r"], "res": fp::set_pi_radius(f, w["k"].as_u64().unwrap_or(0) as usize, r).to_value() })
        })
        .collect();
    assert_same(&json!(want), &json!(got), "setPiRadius");
    let th = list(&o["in"]["through"]);
    let got: Vec<Value> = th.iter().map(|c| opt(fp::radius_through(pt(&c["A"]), pt(&c["P"]), pt(&c["B"]), pt(&c["pt"])))).collect();
    assert_same(&o["radiusThrough"], &json!(got), "radiusThrough");
    assert!(got.iter().any(|v| !v.is_null()) && got.iter().any(Value::is_null));
    let tn = list(&o["in"]["throughNode"]);
    let got: Vec<Value> = tn
        .iter()
        .map(|c| {
            opt(fp::radius_through_node(
                &lines[c["li"].as_u64().unwrap_or(0) as usize],
                c["k"].as_i64().unwrap_or(0),
                c["pt"].is_object().then(|| pt(&c["pt"])),
            ))
        })
        .collect();
    assert_same(&o["radiusThroughNode"], &json!(got), "radiusThroughNode");
}

#[test]
fn make_tangent() {
    let o = oracle();
    let lines = list(&o["in"]["lines"]);
    assert_same(&o["makeTangent"], &json!(lines.iter().map(mk).collect::<Vec<_>>()), "makeTangent");
    let arcs = list(&o["in"]["arcs"]);
    assert_same(&o["makeTangentRandom"], &json!(arcs.iter().map(mk).collect::<Vec<_>>()), "makeTangent random");
}
