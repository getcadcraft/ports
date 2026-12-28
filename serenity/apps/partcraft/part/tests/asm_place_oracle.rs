//! The placing stack of assembly.js (0.17.0) against the JS: `tests/asm_place_oracle.mjs` ran placeAll (tree walk, loop solver,
//! incremental placing, couplings, ties, frame placements), jointValue / limitOf / jointMotion, jointChain, tangentGeometry,
//! tangentStart and applySolved under node, `node tests/asm_place_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_place_oracle.json`;
//! every case is replayed (floats to 1e-9).

mod common;

use cc_part::asm_place17 as p;
use cc_part::asm_tangent as t;
use cc_part::asm_world::World;
use cc_part::jv;
use cc_part::vec::M4;
use common::compare;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DATA: &str = include_str!("data/asm_place_oracle.json");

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
fn vals_of(v: Option<&Value>) -> Option<p::Vals> {
    let o = v?.as_object()?;
    let mut out = p::Vals::new();
    for (id, inner) in o {
        let mut m = BTreeMap::new();
        for (k, x) in inner.as_object()? {
            m.insert(k.clone(), x.as_f64()?);
        }
        out.insert(id.clone(), m);
    }
    Some(out)
}
fn norm(r: &p::Placed) -> Value {
    let loops = match &r.loops {
        None => Value::Null,
        Some(l) => {
            let values: Vec<Value> = l
                .values
                .iter()
                .map(|(id, o)| json!([id, Value::Object(o.iter().map(|(k, x)| (k.clone(), jv::num(*x))).collect())]))
                .collect();
            json!({
                "status": l.status, "closed": l.closed, "mobility": l.mobility, "redundant": l.redundant, "conflicts": l.conflicts,
                "joints": l.joints.iter().map(|(k, s)| json!([k, s])).collect::<Vec<_>>(), "values": values,
                "unknowns": l.unknowns, "equations": l.equations, "iterations": l.iterations
            })
        }
    };
    let coupled = match &r.coupled {
        None => Value::Null,
        Some(c) => {
            let mut rows: Vec<(String, Value)> =
                c.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Array(rows.into_iter().map(|(k, v)| json!([k, v])).collect())
        }
    };
    json!({
        "world": r.world.iter().map(|(k, m)| json!([k, jv::nums(m)])).collect::<Vec<_>>(),
        "problems": r.problems, "loops": loops, "coupled": coupled, "hasInc": r.inc.is_some(),
        "moved": r.moved.map_or(Value::Null, jv::unum),
    })
}
fn limit_json(l: Option<(f64, f64)>) -> Value {
    l.map_or(Value::Null, |(lo, hi)| json!({"min": jv::num(lo), "max": jv::num(hi)}))
}

#[test]
fn the_placing_stack_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let fx = &root["fixtures"];
    let builds = fx["builds"].clone();
    let vj = jv::arr(fx.get("vj")).to_vec();
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let a = &c["args"];
        let key = a.get("key").and_then(Value::as_str);
        let joint_of = |name: &str, jid: &str| -> Value {
            jv::arr(fx["asms"][name].get("joints")).iter().find(|j| jv::is_str(j.get("id"), jid)).cloned().unwrap_or(Value::Null)
        };
        let builds_for = |which: &str| -> Value { if which == "no2" { json!({"p1": builds["p1"]}) } else { builds.clone() } };
        let got: Result<Value, String> = match op {
            "placeAll" | "placeAll.nobuild" | "placeAll.nobuilds" | "placeAll.tanbuild" => {
                let name = if op == "placeAll" {
                    jv::s(a, "name")
                } else if op == "placeAll.tanbuild" {
                    "tangent"
                } else {
                    "chain"
                };
                let b = match op {
                    "placeAll.nobuild" | "placeAll.tanbuild" => json!({"p1": builds["p1"]}),
                    "placeAll.nobuilds" => json!({}),
                    _ => builds.clone(),
                };
                let mut asm = fx["asms"][name].clone();
                if op != "placeAll" {
                    p::place_all(&mut asm, &b, &p::PlaceOpts::default()).map(|r| norm(&r))
                } else {
                    let mut prev: Option<p::Placed> = None;
                    let mut steps = Vec::new();
                    let mut failed = None;
                    for st in jv::arr(a.get("steps")) {
                        if let Some(set) = st.get("set").and_then(Value::as_object) {
                            for (jid, vals) in set {
                                if let Some(j) = asm
                                    .get_mut("joints")
                                    .and_then(Value::as_array_mut)
                                    .and_then(|l| l.iter_mut().find(|j| jv::is_str(j.get("id"), jid)))
                                {
                                    for (k, v) in vals.as_object().into_iter().flatten() {
                                        jv::set(j, k, v.clone());
                                    }
                                }
                            }
                        }
                        let o = st.get("opts").cloned().unwrap_or(json!({}));
                        let opts = p::PlaceOpts {
                            solve: o.get("solve").and_then(Value::as_bool) != Some(false),
                            hold: o.get("hold").map(|h| jv::arr(Some(h)).iter().map(|x| js_str(x)).collect()),
                            start: vals_of(o.get("start")),
                            prev: prev.as_ref(),
                        };
                        match p::place_all(&mut asm, &b, &opts) {
                            Ok(r) => {
                                steps.push(norm(&r));
                                prev = Some(r);
                            }
                            Err(e) => {
                                failed = Some(e);
                                break;
                            }
                        }
                    }
                    match failed {
                        Some(e) => Err(e),
                        None => Ok(
                            json!({"steps": steps, "instances": jv::arr(asm.get("instances")).iter().map(|i| i["place"].clone()).collect::<Vec<_>>(), "joints": asm["joints"]}),
                        ),
                    }
                }
            }
            "applySolved" => {
                let mut asm = fx["asms"][jv::s(a, "name")].clone();
                p::place_all(&mut asm, &builds, &p::PlaceOpts::default()).and_then(|r| {
                    p::apply_solved(&mut asm, r.loops.as_ref());
                    p::place_all(&mut asm, &builds, &p::PlaceOpts::default())
                        .map(|r2| json!({"joints": asm["joints"], "loops": norm(&r2)["loops"]}))
                })
            }
            "applySolved.none" => {
                let mut asm = fx["asms"]["chain"].clone();
                p::apply_solved(&mut asm, None);
                Ok(asm["joints"].clone())
            }
            "limitOf" => Ok(limit_json(p::limit_of(&vj[a["ji"].as_u64().unwrap_or(0) as usize], None))),
            "limitOf.key" => Ok(limit_json(p::limit_of(&vj[a["ji"].as_u64().unwrap_or(0) as usize], key))),
            "jointValue" => Ok(jv::num(p::joint_value(&vj[a["ji"].as_u64().unwrap_or(0) as usize], None))),
            "jointValue.key" => Ok(jv::num(p::joint_value(&vj[a["ji"].as_u64().unwrap_or(0) as usize], key))),
            "jointMotion" => Ok(jv::nums(&p::joint_motion(&vj[a["ji"].as_u64().unwrap_or(0) as usize]))),
            "jointChain" | "endFrame.a" | "tangentGeometry" => {
                let (name, jid) = (jv::s(a, "name"), jv::s(a, "jid"));
                let b = builds_for(jv::s(a, "builds"));
                let asm = &fx["asms"][name];
                let mut j = joint_of(name, jid);
                if op == "endFrame.a" {
                    jv::set(&mut j, "type", "rigid".into());
                }
                if op == "tangentGeometry" {
                    p::tangent_geometry(asm, &b, &j).map(|g| geo_json(&g))
                } else {
                    p::joint_chain(asm, &b, &j).map(|f| {
                        if op == "endFrame.a" {
                            jv::nums(&p::chain_of(&j, &f, None))
                        } else {
                            let overs: [Option<BTreeMap<String, f64>>; 3] = [
                                None,
                                Some([("angle".to_string(), 55.0)].into_iter().collect()),
                                Some(
                                    [("offset", 3.0), ("angle", -20.0), ("roll", 5.0), ("swing", 7.0)]
                                        .into_iter()
                                        .map(|(k, v)| (k.to_string(), v))
                                        .collect(),
                                ),
                            ];
                            Value::Array(overs.iter().map(|o| jv::nums(&p::chain_of(&j, &f, o.as_ref()))).collect())
                        }
                    })
                }
            }
            "tangentStart" => {
                let asm = &fx["asms"]["tangent"];
                let b = if a["builds"].as_u64() == Some(1) { json!({"p1": builds["p1"]}) } else { builds.clone() };
                let mut w = World::new();
                for pair in jv::arr(a.get("world")) {
                    let pr = jv::arr(Some(pair));
                    w.set(pr[0].as_str().unwrap_or(""), m4(&pr[1]));
                }
                p::tangent_start(asm, &b, &w, &a["a"], &a["b"], a["inside"].as_bool().unwrap_or(false))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(20).collect::<Vec<_>>());
    eprintln!("asm_place: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}

fn js_str(x: &Value) -> String {
    x.as_str().unwrap_or("").to_string()
}
