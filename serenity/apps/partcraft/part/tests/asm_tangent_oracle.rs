//! asm-tangent.js (0.17.0) against the JS: `tests/asm_tangent_oracle.mjs` ran it under node on chosen inputs (hostile ones too),
//! `node tests/asm_tangent_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_tangent_oracle.json`; every case is replayed.

mod common;

use cc_part::asm_tangent as t;
use cc_part::jv;
use cc_part::vec::M4;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/asm_tangent_oracle.json");

fn m4(v: &Value) -> M4 {
    let mut m = [0.0; 16];
    for (k, x) in jv::arr(Some(v)).iter().enumerate().take(16) {
        m[k] = x.as_f64().unwrap_or(f64::NAN);
    }
    m
}
fn round_json(r: &t::Round) -> Value {
    if r.sphere {
        json!({"kind": "sph", "face": r.face, "r": jv::num(r.r), "c": jv::nums(&r.c)})
    } else {
        json!({"kind": "cyl", "face": r.face, "r": jv::num(r.r), "o": jv::nums(&r.o), "d": jv::nums(&r.d)})
    }
}
fn geo_json(g: &t::Geo) -> Value {
    let b = match &g.b {
        t::Surf::Plane(m) => json!({"plane": jv::nums(m)}),
        t::Surf::Round(r) => round_json(r),
    };
    json!({"A": round_json(&g.a), "B": b, "pair": g.pair, "inside": g.inside, "tangent": true})
}

#[test]
fn asm_tangent_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let fx = &root["fixtures"];
    let planes: Vec<M4> = jv::arr(fx.get("planes")).iter().map(m4).collect();
    let build = |name: &str| -> Option<Value> {
        match name {
            "A" | "B" | "F" | "M" => fx.get(name).cloned(),
            "E" => Some(json!({})),
            "G" => Some(json!({"faces": []})),
            _ => None,
        }
    };
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    let mut seen = std::collections::HashSet::new();
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        seen.insert(op.to_string());
        let a = &c["args"];
        let b = build(jv::s(a, "build"));
        let geo = || -> Result<t::Geo, String> {
            let pl = a.get("pl").and_then(Value::as_u64).and_then(|i| planes.get(i as usize).copied());
            let ba = build(jv::s(a, "ba"));
            let bb = build(jv::s(a, "bb"));
            t::geometry(&a["j"], ba.as_ref(), bb.as_ref(), pl.as_ref())
        };
        let vals = |k: &str| a["values"].get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let got: Result<Value, String> = match op {
            "roundFace" => Ok(t::round_face(b.as_ref(), a.get("ref")).map_or(Value::Null, |r| round_json(&r))),
            "roundRef" => {
                let p = jv::arr(a.get("point"));
                let pt = [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0), p[2].as_f64().unwrap_or(0.0)];
                let face = a["face"].as_i64().unwrap_or(-1);
                Ok(if face < 0 { Value::Null } else { t::round_ref(b.as_ref(), face as usize, pt).unwrap_or(Value::Null) })
            }
            "geometry" => geo().map(|g| geo_json(&g)),
            "pose" => geo().map(|g| jv::nums(&t::pose(&g, &a["j"], &vals))),
            "away" => geo().map(|g| jv::nums(&t::away_of(&g, &vals))),
            "nearest" => geo().map(|g| t::nearest(&g, &m4(&a["rel"]))),
            "shrink" => match t::round_face(b.as_ref(), a.get("ref")) {
                Some(r) => Ok(jv::nums(&t::shrink(&r, a["by"].as_f64().unwrap_or(0.0)))),
                None => Err("no round".into()),
            },
            "sagitta" => {
                let bb = b.clone();
                match t::round_face(bb.as_ref(), a.get("ref")) {
                    Some(r) => Ok(jv::num(t::sagitta(bb.as_ref(), &r))),
                    None => Err("no round".into()),
                }
            }
            "const" => {
                let inside: Vec<&str> = t::PAIRS.iter().copied().filter(|p| t::inside_pairs(p)).collect();
                Ok(json!({
                    "PAIRS": t::PAIRS, "DOF": {"cp": dof("cp"), "sp": dof("sp"), "cc": dof("cc"), "sc": dof("sc"), "ss": dof("ss")},
                    "SETUP": {"cp": ["swing"], "sp": [], "cc": [], "sc": [], "ss": []}, "KEYS": t::TANGENT_KEYS, "ALL": t::TANGENT_ALL,
                    "INSIDE": inside,
                }))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(15).collect::<Vec<_>>());
    assert!(seen.len() >= 8, "ops seen: {seen:?}");
    eprintln!("asm_tangent: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}

fn dof(pair: &str) -> Vec<&'static str> {
    cc_part::asm_rows::tangent_dof(pair).to_vec()
}
