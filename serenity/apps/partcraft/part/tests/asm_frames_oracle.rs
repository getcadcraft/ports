//! asm-frames.js and asm-from.js (0.17.0) against the JS: `tests/asm_frames_oracle.mjs` ran them under node on chosen builds,
//! assemblies and files (hostile ones too), `node tests/asm_frames_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_frames_oracle.json`;
//! every case is replayed.

mod common;

use cc_part::asm_frames as f;
use cc_part::asm_from as fr;
use cc_part::asm_mate;
use cc_part::asm_world::World;
use cc_part::bodies_rows as br;
use cc_part::i18n::t;
use cc_part::jv;
use cc_part::vec::{M4, V3};
use common::compare;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/asm_frames_oracle.json");

fn p3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn m4(v: &Value) -> M4 {
    let mut m = [0.0; 16];
    for (k, x) in jv::arr(Some(v)).iter().enumerate().take(16) {
        m[k] = x.as_f64().unwrap_or(f64::NAN);
    }
    m
}
fn frame3(x: &br::Frame3) -> Value {
    json!({"o": jv::pt3(x.o), "x": jv::pt3(x.x), "y": jv::pt3(x.y), "z": jv::pt3(x.z)})
}
fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}
fn geo_json(g: Option<fr::RefGeo>) -> Value {
    match g {
        None => Value::Null,
        Some(fr::RefGeo::Face { n, q }) => json!({"kind": "face", "n": jv::pt3(n), "q": jv::pt3(q)}),
        Some(fr::RefGeo::Edge { a, b }) => json!({"kind": "edge", "a": jv::pt3(a), "b": jv::pt3(b)}),
    }
}
fn geo_of(v: &Value) -> fr::RefGeo {
    if jv::is_str(v.get("kind"), "face") {
        fr::RefGeo::Face { n: p3(v.get("n")), q: p3(v.get("q")) }
    } else {
        fr::RefGeo::Edge { a: p3(v.get("a")), b: p3(v.get("b")) }
    }
}
fn plan(id: &str) -> Value {
    json!({"id": id})
}

#[test]
fn frames_and_measured_offsets_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let fx = &root["fixtures"];
    let asm0 = fx["asm"].clone();
    let builds_of = |a: &Value, sel: &str| -> Value {
        let mut o = json!({});
        if sel != "noblock" {
            jv::set(&mut o, "p1", fx["block"].clone());
        }
        if sel != "noplate" {
            jv::set(&mut o, "p2", fx["plate"].clone());
        }
        let _ = a;
        o
    };
    let build_named = |name: &str| -> Option<Value> {
        match name {
            "block" | "plate" => fx.get(name).cloned(),
            _ => None,
        }
    };
    let part_p1 = asm0["parts"]["p1"]["part"].clone();
    let joint_from = fx["jointFrom"].clone();
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let a = &c["args"];
        let b = build_named(jv::s(a, "build"));
        let got: Result<Value, String> = match op {
            "frameOf" => br::frame_of(&a["ref"], &f::Readers { build: b.as_ref() }).map(|x| frame3(&x)),
            "R.edge" => {
                use br::Refs;
                (f::Readers { build: b.as_ref() }).edge(&a["ref"]).map(|e| json!({"type": e.ty, "a": jv::pt3(e.a), "b": jv::pt3(e.b)}))
            }
            "R.face" => {
                use br::Refs;
                (f::Readers { build: b.as_ref() }).face(&a["ref"]).map(|x| {
                    let mut o = json!({"type": x.ty});
                    if let Some(at) = x.at {
                        jv::set(&mut o, "at", jv::pt3(at));
                    }
                    if let Some(nn) = x.n {
                        jv::set(&mut o, "n", jv::pt3(nn));
                    }
                    if let Some(r) = x.r {
                        jv::set(&mut o, "r", jv::num(r));
                    }
                    o
                })
            }
            "R.point" => {
                use br::Refs;
                (f::Readers { build: b.as_ref() }).point(&a["ref"]).map(jv::pt3)
            }
            "cornerRef" => f::corner_ref(b.as_ref(), &a["face"], p3(a.get("point"))),
            "faceEdgeRef" => f::face_edge_ref(b.as_ref(), &a["face"], p3(a.get("point"))),
            "vertexRef" => f::vertex_ref(b.as_ref(), &a["face"], p3(a.get("point"))),
            "refusal" => Ok(Value::String(f::refusal(&asm0, jv::s(a, "inst"), jv::s(a, "to")))),
            "refusal.chain" => {
                let mut x = asm0.clone();
                jv::set(&mut x, "framePlaces", json!([{"id": "q1", "inst": "i2", "to": "i3"}]));
                Ok(json!([f::refusal(&x, "i3", "i2"), f::refusal(&x, "i2", "i1"), f::refusal(&x, "i3", "i1")]))
            }
            "addPlacement" => {
                let mut x = asm0.clone();
                let cr = &root["cases"][0]; // unused anchor to keep borrowck simple
                let _ = cr;
                let corner = json!({"kind": "corner"});
                let _ = corner;
                // the same refs the JS used: taken from its own answer
                let want = &c["out"]["ok"];
                let p = f::add_placement(&mut x, "i2", "i1", &want["p"]["from"], &want["p"]["onto"]);
                let p2 = f::add_placement(&mut x, "i3", "i2", &want["p2"]["from"], &want["p2"]["onto"]);
                match (p, p2) {
                    (Ok(p), Ok(p2)) => Ok(json!({"p": p, "p2": p2, "asm": x})),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }
            "addPlacement.refused" => f::add_placement(&mut asm0.clone(), "i1", "i2", &json!({}), &json!({})),
            "addPlacement.max" => {
                let mut x = asm0.clone();
                let list: Vec<Value> = (0..5000).map(|k| json!({"id": format!("q{k}"), "inst": format!("z{k}"), "to": "i1"})).collect();
                jv::set(&mut x, "framePlaces", Value::Array(list));
                f::add_placement(&mut x, "i2", "i1", &json!({}), &json!({}))
            }
            "removePlacement" => {
                let mut x = asm0.clone();
                f::add_placement(&mut x, "i2", "i1", &json!({}), &json!({})).ok();
                f::add_placement(&mut x, "i3", "i1", &json!({}), &json!({})).ok();
                f::remove_placement(&mut x, "q20");
                let a1 = x["framePlaces"].clone();
                f::remove_placement(&mut x, "q21");
                let mut o = json!({"a1": a1, "has": x.get("framePlaces").is_some()});
                if let Some(a2) = x.get("framePlaces") {
                    jv::set(&mut o, "a2", a2.clone());
                }
                Ok(o)
            }
            "removePlacement.none" => {
                let mut x = asm0.clone();
                jv::del(&mut x, "framePlaces");
                f::remove_placement(&mut x, "q1");
                Ok(x.get("framePlaces").cloned().unwrap_or(Value::Null))
            }
            "dropFromPlacements" => {
                let mut x = asm0.clone();
                jv::set(
                    &mut x,
                    "framePlaces",
                    json!([{"id": "q1", "inst": "i2", "to": "i1"}, {"id": "q2", "inst": "i3", "to": "i2"}, {"id": "q3", "inst": "i4", "to": "i1"}]),
                );
                f::drop_from_placements(&mut x, "i2");
                Ok(x.get("framePlaces").cloned().unwrap_or(Value::Null))
            }
            "usesFramePlaces" => Ok(json!([
                f::uses_frame_places(&json!({})),
                f::uses_frame_places(&json!({"framePlaces": []})),
                f::uses_frame_places(&json!({"framePlaces": [{}]}))
            ])),
            "placementOf" => {
                let x = json!({"framePlaces": [{"id": "q1", "inst": "i2"}]});
                Ok(json!([f::placement_of(&x, "i2"), f::placement_of(&x, "i3"), f::placement_of(&json!({}), "i3")]))
            }
            "placedIds" => {
                let mut v: Vec<String> =
                    f::placed_ids(&json!({"framePlaces": [{"inst": "i2"}, {"inst": "i3"}, {"inst": "i2"}]})).into_iter().collect();
                v.sort();
                Ok(jv::strs(&v))
            }
            "ordered" => Ok(Value::Array(f::ordered(jv::arr(a.get("list"))))),
            "placeFrames" => {
                let mut x = asm0.clone();
                jv::set(&mut x, "framePlaces", a["fp"].clone());
                let builds = builds_of(a, jv::s(a, "builds"));
                let mut world = World::new();
                world.set("i1", m4(&x["instances"][0]["place"]));
                let ground = a["ground"].as_bool().unwrap_or(false);
                if ground {
                    world.set("i2", m4(&x["instances"][1]["place"]));
                }
                let by: HashSet<String> = if ground { ["i2".to_string()].into_iter().collect() } else { HashSet::new() };
                let waits: HashSet<String> = strs(a.get("waits")).into_iter().collect();
                let mut problems = Vec::new();
                f::place_frames(&mut x, &mut world, &builds, &mut problems, &by, &waits);
                let places: Vec<Value> = jv::arr(x.get("instances")).iter().map(|i| i["place"].clone()).collect();
                Ok(
                    json!({"world": world.iter().map(|(k, m)| json!([k, jv::nums(m)])).collect::<Vec<_>>(), "problems": problems, "places": places}),
                )
            }
            "worldFrames" => {
                let corner = json!({"kind": "corner", "x": {"faces": ["f1.end", "f1.side:s"], "at": [5, 0, 10]}, "y": {"faces": ["f1.end", "f1.side:e"], "at": [10, 5, 10]}});
                let p2e = json!({"kind": "corner", "x": {"faces": ["g1.end", "g1.side:a"], "at": [2, 0, 3]}, "y": {"faces": ["g1.end", "g1.side:b"], "at": [0, 2, 3]}});
                let p = json!({"id": "q1", "inst": "i2", "to": "i1", "from": corner, "onto": corner});
                let p2 = json!({"id": "q1", "inst": "i2", "to": "i1", "from": p2e, "onto": corner});
                let all = json!({"p1": fx["block"], "p2": fx["plate"]});
                let only1 = json!({"p1": fx["block"]});
                let mut w = World::new();
                w.set("i1", m4(&json!([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1])));
                let rz = cc_part::vec::rotation_about([0.0; 3], [0.0, 0.0, 1.0], 90.0);
                w.set("i2", rz);
                Ok(json!([
                    f::world_frames(&asm0, &p, &all, &w),
                    f::world_frames(&asm0, &p2, &all, &w),
                    f::world_frames(&asm0, &p2, &only1, &w),
                    f::world_frames(&asm0, &p2, &all, &World::new())
                ]))
            }
            "inWorld" => {
                let m = cc_part::vec::mat_mul(
                    &cc_part::vec::translation([5.0, 6.0, 7.0]),
                    &cc_part::vec::rotation_about([0.0; 3], [0.0, 0.0, 1.0], 30.0),
                );
                Ok(frame3(&f::in_world(&br::Frame3 { o: [1.0, 2.0, 3.0], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] }, &m)))
            }
            "readFramePlaces" => {
                let ids: HashSet<String> = ["i1", "i2", "i3"].iter().map(|s| s.to_string()).collect();
                let mut taken: HashSet<String> = HashSet::new();
                let mut take = |id: Option<&Value>, prefix: char| -> Result<String, String> {
                    match id.and_then(Value::as_str) {
                        Some(s) if cc_part::re::prefixed_id(s, prefix) && !taken.contains(s) => {
                            taken.insert(s.to_string());
                            Ok(s.to_string())
                        }
                        _ => Err(t("model.assembly.file.bad_id", &[])),
                    }
                };
                let raw = if jv::is_str(a.get("raw"), "@undef") { None } else { a.get("raw") };
                f::read_frame_places(raw, &ids, &mut take).map(Value::Array)
            }
            "refFromPick.face" => {
                Ok(fr::ref_from_pick(b.as_ref(), usize::try_from(a["face"].as_i64().unwrap_or(-1)).ok(), None).unwrap_or(Value::Null))
            }
            "refFromPick.edge" => {
                Ok(fr::ref_from_pick(b.as_ref(), None, usize::try_from(a["edge"].as_i64().unwrap_or(-1)).ok()).unwrap_or(Value::Null))
            }
            "refGeometry" => Ok(geo_json(fr::ref_geometry(b.as_ref(), &a["ref"]))),
            "refName" => Ok(Value::String(fr::ref_name(&a["part"], &a["ref"]))),
            "refPosition" => Ok(match fr::ref_position(&m4(&a["frame"]), jv::s(a, "key"), &a["values"], &geo_of(&a["geo"])) {
                fr::Position::At { v, nk } => json!({"v": jv::num(v), "nk": jv::num(nk)}),
                fr::Position::NotSquare => json!({"square": false}),
            }),
            "setFrom" => {
                let mut j = joint_from.clone();
                if let Some(o) = a["start"].as_object() {
                    for (k, v) in o {
                        jv::set(&mut j, k, v.clone());
                    }
                }
                let block = fx["block"].clone();
                let frame = asm_mate::mate_frame(&j["a"], Some(&block), &part_p1);
                frame.map(|frame| {
                    let ok = fr::set_from(&mut j, &frame, Some(&block), &part_p1, jv::s(a, "key"), &a["ref"]);
                    json!({"ok": ok, "j": j})
                })
            }
            "clearFrom" => {
                let mut j = json!({"from": {"ox": {"d": 1}, "oy": {"d": 2}}});
                fr::clear_from(&mut j, "ox");
                let a1 = j.clone();
                fr::clear_from(&mut j, "oy");
                let b1 = j.clone();
                fr::clear_from(&mut j, "oy");
                fr::clear_from(&mut json!({}), "ox");
                Ok(json!({"a": a1, "b": b1}))
            }
            "setDistance" => {
                let mut j = json!({"from": {"ox": {"d": 1, "s": 1}}});
                fr::set_distance(&mut j, "ox", 2.123456789123);
                fr::set_distance(&mut j, "oy", 5.0);
                fr::set_distance(&mut json!({}), "ox", 1.0);
                Ok(j)
            }
            "setOffsetValue" => {
                let key = jv::s(a, "key");
                let block = fx["block"].clone();
                let mut j = joint_from.clone();
                jv::set(
                    &mut j,
                    "from",
                    json!({key: {"from": {"at": "face", "on": {"name": "f1.side:e", "at": [10, 5, 5]}}, "d": 2, "s": 1, "name": "Slot"}}),
                );
                for (k, v) in [("ox", 1), ("oy", 2), ("offset", 3)] {
                    jv::set(&mut j, k, v.into());
                }
                let frame = asm_mate::mate_frame(&j["a"], Some(&block), &part_p1);
                frame.map(|frame| {
                    let value = a["value"].as_f64().unwrap_or(0.0);
                    fr::set_offset_value(
                        &mut j,
                        &frame,
                        if a["build"].as_bool().unwrap_or(false) { Some(&block) } else { None },
                        key,
                        value,
                    );
                    let mut k2 = joint_from.clone();
                    jv::set(&mut k2, "ox", 1.into());
                    fr::set_offset_value(&mut k2, &frame, Some(&block), key, value);
                    json!({"j": j, "k2": k2})
                })
            }
            "updateFrom" | "updateFrom.nobuild" => {
                let want = &c["out"]["ok"];
                let mut x = asm0.clone();
                let joints = if op == "updateFrom" {
                    // the joints the JS built, before updating, are rebuilt here from the fixture
                    let rf_face = json!({"at": "face", "on": {"name": "f1.side:e", "at": [10, 5, 5]}});
                    let rf_edge = json!({"at": "edge", "on": {"kind": "edge", "name": "f1.end|f1.side:e", "faces": ["f1.end", "f1.side:e"], "at": [10, 5, 10]}});
                    let jf = |id: &str, extra: Value| {
                        let mut j = joint_from.clone();
                        jv::set(&mut j, "id", id.into());
                        if let Some(o) = extra.as_object() {
                            for (k, v) in o {
                                jv::set(&mut j, k, v.clone());
                            }
                        }
                        j
                    };
                    let rec = |from: &Value, d: i32, s: i32, name: &str| json!({"from": from, "d": d, "s": s, "name": name});
                    json!([
                        jf("j1", json!({"from": {"offset": rec(&rf_face, 3, 1, "Slot"), "ox": rec(&rf_edge, 1, -1, "Edge")}})),
                        jf(
                            "j2",
                            json!({"name": "Gone", "from": {"oy": rec(&json!({"at": "face", "on": {"name": "nope", "at": [0, 0, 0]}}), 1, 1, "X"), "offset": rec(&json!({"at": "face", "on": {"name": "f1.end", "at": [5, 5, 10]}}), 1, 1, "Top")}, "ox": 3})
                        ),
                        jf(
                            "j3",
                            json!({"a": {"inst": "i1", "plane": {"kind": "face", "name": "zzz"}}, "from": {"ox": rec(&rf_face, 1, 1, "A")}, "ox": 7})
                        ),
                        jf(
                            "j4",
                            json!({"a": {"inst": "i2", "plane": {"kind": "face", "name": "g1.end"}}, "from": {"ox": rec(&rf_face, 1, 1, "A")}, "ox": 8})
                        ),
                        jf("j5", json!({})),
                    ])
                } else {
                    let rf_face = json!({"at": "face", "on": {"name": "f1.side:e", "at": [10, 5, 5]}});
                    let mut j = joint_from.clone();
                    jv::set(&mut j, "from", json!({"ox": {"from": rf_face, "d": 1, "s": 1, "name": "A"}}));
                    jv::set(&mut j, "ox", 8.into());
                    json!([j])
                };
                jv::set(&mut x, "joints", joints);
                let builds = if op == "updateFrom" { json!({"p1": fx["block"]}) } else { json!({}) };
                let lost = fr::update_from(&mut x, &builds, &|e, b, p| asm_mate::mate_frame(e, b, p));
                let lost_json: Vec<Value> = lost
                    .iter()
                    .map(|l| json!({"joint": l.joint, "key": l.key, "why": l.why, "name": l.name, "jointName": l.joint_name}))
                    .collect();
                let _ = want;
                Ok(json!({"lost": lost_json, "joints": x["joints"]}))
            }
            "readFrom" => Ok(fr::read_from(if jv::is_str(a.get("raw"), "@undef") { None } else { a.get("raw") }).unwrap_or(Value::Null)),
            "catchList" => fr::catch_list(b.as_ref(), &m4(&a["frame"])).map(Value::Array),
            "pickCatch" => {
                let screen = |p: V3| if p[2] > 100.0 { None } else { Some([p[0] * 10.0, p[1] * 10.0]) };
                let r = fr::pick_catch(
                    jv::arr(a.get("list")),
                    &screen,
                    a["x"].as_f64().unwrap_or(0.0),
                    a["y"].as_f64().unwrap_or(0.0),
                    a["reach"].as_f64().unwrap_or(10.0),
                );
                Ok(r.map_or(Value::Null, jv::unum))
            }
            "toStep" => Ok(jv::num(fr::to_step(a["v"].as_f64().unwrap_or(0.0), a["step"].as_f64().unwrap_or(0.0)))),
            "const" => Ok(json!({"FROM_KEYS": fr::FROM_KEYS, "PLACE_MAX": f::PLACE_MAX})),
            other => Err(format!("unknown op {other}")),
        };
        let _ = plan("x");
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(20).collect::<Vec<_>>());
    eprintln!("asm_frames: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}
