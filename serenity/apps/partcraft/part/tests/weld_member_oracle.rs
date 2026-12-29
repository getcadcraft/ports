//! weldment.js (0.17.0) `memberTools`, `cutList`, `cutListCsv`, slot-frame.js and joint-plate.js against the JS:
//! `tests/weld_member_oracle.mjs` ran them under node on the real manifold-3d wasm:
//! `node tests/weld_member_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/weld_member_oracle.json`.
//! Solids are compared by volume, triangle count, bounding box and area; the JS `ctx`/`lib` are rebuilt from the scene in the case.

mod common;

use cc_part::joint_plate as jp;
use cc_part::jv;
use cc_part::kernel::Ctx;
use cc_part::slot_frame as sf;
use cc_part::vec::Frame;
use cc_part::weld_member::{self as wm, Lib};
use cc_part::weldment as w;
use common::compare;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/weld_member_oracle.json");
type V3 = [f64; 3];

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn p3(v: Option<&Value>) -> V3 {
    let a = v.and_then(Value::as_array).cloned().unwrap_or_default();
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn frame_of(v: &Value) -> Frame {
    match v.as_str() {
        Some("XY") => Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] },
        Some("XZ") => Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 0.0, 1.0], n: [0.0, -1.0, 0.0] },
        Some("YZ") => Frame { o: [0.0; 3], x: [0.0, 1.0, 0.0], y: [0.0, 0.0, 1.0], n: [1.0, 0.0, 0.0] },
        _ => Frame::from_json(v),
    }
}
fn num_sum(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Array(a) => a.iter().fold(0.0, |s, x| s + num_sum(x)),
        Value::Object(o) => o.values().fold(0.0, |s, x| s + num_sum(x)),
        _ => 0.0,
    }
}

fn member_case(a: &Value) -> Result<Value, String> {
    let scene = &a["scene"];
    let f = a["f"].clone();
    let mut frames: HashMap<String, Frame> = HashMap::new();
    let mut feats: HashMap<String, Value> = HashMap::new();
    for (id, s) in scene["sketches"].as_object().cloned().unwrap_or_default() {
        frames.insert(id.clone(), frame_of(&s["frame"]));
        let mut ents: Vec<Value> = Vec::new();
        for (lid, ab) in s["lines"].as_object().cloned().unwrap_or_default() {
            let (pa, pb) = (&ab[0], &ab[1]);
            ents.push(json!({"id": format!("{lid}a"), "type": "point", "x": pa[0], "y": pa[1]}));
            ents.push(json!({"id": format!("{lid}b"), "type": "point", "x": pb[0], "y": pb[1]}));
            ents.push(json!({"id": lid, "type": "line", "p1": format!("{lid}a"), "p2": format!("{lid}b")}));
        }
        for o in s["other"].as_array().cloned().unwrap_or_default() {
            ents.push(json!({"id": o, "type": "circle", "c": "x", "r": 1}));
        }
        let name = s["name"].as_str().map_or(id.clone(), str::to_string);
        feats.insert(id.clone(), json!({"id": id, "type": "sketch", "name": name, "sketch": {"entities": ents}}));
    }
    let planes: HashMap<String, (V3, V3)> = scene["planes"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), (p3(v.get("n")), p3(v.get("o"))))).collect())
        .unwrap_or_default();
    let frame_fn = |id: &str| frames.get(id).copied();
    let sketch_fn = |id: &str| feats.get(id).cloned();
    let plane_fn = |r: &Value| planes.get(r["face"].as_str().unwrap_or("")).copied();
    let lib = Lib { frame: &frame_fn, sketch_of: &sketch_fn, plane_of: Some(&plane_fn) };
    let part = json!({"features": []});
    let mut ctx = Ctx::new(&part);
    let out = wm::member_tools(&f, &mut ctx, &lib)?;
    Ok(json!({
        "count": out.count,
        "info": out.info,
        "tools": out.tools.iter().map(|t| {
            let mut o = wm::solid_summary(&t.m);
            let m = o.as_object_mut().expect("object");
            m.insert("op".into(), json!(t.op));
            match &t.surfs {
                Some(s) if a["__digest"].as_bool().unwrap_or(false) => {
                    let list = s.as_array().cloned().unwrap_or_default();
                    m.insert("surfsDigest".into(), json!({"count": list.len(), "names": list.iter().map(|q| q["name"].as_str().unwrap_or("")).collect::<Vec<_>>().join("|"), "sum": nj(num_sum(s))}));
                }
                Some(s) => {
                    m.insert("surfs".into(), s.clone());
                }
                None if a["__digest"].as_bool().unwrap_or(false) => {
                    m.insert("surfsDigest".into(), Value::Null);
                }
                None => {
                    m.insert("surfs".into(), Value::Null);
                }
            }
            o
        }).collect::<Vec<_>>(),
        "candidates": out.candidates.unwrap_or(Value::Null),
    }))
}

fn labels() -> Value {
    json!({"head": ["No.", "Qty", "Item", "Section", "Size", "Ends", "Members"], "member": "Member", "cap": "Cap", "gusset": "Gusset", "joint": "Joint plate", "plate": "End plate", "area": "area", "square": "square", "angle": "angle", "fit": "fit", "tapped1": "tapped 1", "tapped2": "tapped 2", "cross": "cross holes", "panel": "Panel", "hardware": "Hardware", "drive_pulley": "Pulley", "drive_belt": "Belt", "drive_gear": "Gear", "hw_bracket": "Bracket", "hw_screw": "Screw", "hw_slotnut": "Slot nut", "hw_tap": "Tap", "hw_hidden": "Hidden connector", "hw_setscrew": "Set screw"})
}
fn drive_size(r: &Value) -> String {
    jv::stringify(&r["size"])
}

fn arms(dirs: &[V3]) -> Vec<jp::Arm> {
    dirs.iter().map(|&dir| jp::Arm { m: 0, dir, length: 10.0 }).collect()
}
fn unit(v: V3) -> V3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}
fn at2(deg: f64, lo: f64, hi: f64, r: f64) -> jp::Arm2 {
    jp::Arm2 { d: [(deg * std::f64::consts::PI / 180.0).cos(), (deg * std::f64::consts::PI / 180.0).sin()], lo, hi, r }
}
fn loops_json(l: &[Vec<[f64; 2]>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.iter().map(|q| json!([nj(q[0]), nj(q[1])])).collect())).collect())
}

#[test]
fn weld_member_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    let mut tools_checked = 0usize;
    let mut member_cases = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "memberTools" => {
                member_cases += 1;
                let mut a2 = a.clone();
                // the JS kept every surface of the first cases and a digest of the rest
                let digest = c["out"]["ok"]["tools"].as_array().and_then(|t| t.first()).is_some_and(|t| t.get("surfsDigest").is_some());
                a2["__digest"] = json!(digest);
                let r = member_case(&a2);
                if let Ok(v) = &r {
                    tools_checked += v["tools"].as_array().map_or(0, Vec::len);
                }
                r
            }
            "cutList" | "cutListOdd" => {
                let info = a["info"].clone();
                let drives: Vec<Value> = a["drives"].as_array().cloned().unwrap_or_default();
                let rows = wm::cut_list(&info, &drives);
                let csv = wm::cut_list_csv(&rows, &labels(), &drive_size);
                Ok(json!({"rows": rows, "csv": csv, "slotRows": sf::slot_rows(&info)}))
            }
            "cutListOddNoLabels" => {
                let info = a["info"].clone();
                let drives: Vec<Value> = cases
                    .iter()
                    .find(|c| c["op"] == "cutList" && c["args"]["nm"] == "slot")
                    .map(|c| c["args"]["drives"].as_array().cloned().unwrap_or_default())
                    .unwrap_or_default();
                let rows = wm::cut_list(&info, &drives);
                let l = json!({"head": ["a", "b,c", "d\"e", "=x", "@y", "+z", "-w"]});
                Ok(json!(wm::cut_list_csv(&rows, &l, &|_| "x".to_string())))
            }
            "cutListNull" => Ok(json!([
                wm::cut_list(&Value::Null, &[]),
                wm::cut_list(&Value::Null, &[]),
                sf::slot_rows(&Value::Null),
                sf::slot_rows(&Value::Null)
            ])),
            "findBays" => {
                let sq: Vec<(f64, V3, V3)> = vec![
                    (0.0, [0.0, 0.0, 0.0], [300.0, 0.0, 0.0]),
                    (1.0, [300.0, 0.0, 0.0], [300.0, 300.0, 0.0]),
                    (2.0, [300.0, 300.0, 0.0], [0.0, 300.0, 0.0]),
                    (3.0, [0.0, 300.0, 0.0], [0.0, 0.0, 0.0]),
                    (4.0, [300.0, 0.0, 0.0], [600.0, 0.0, 0.0]),
                    (5.0, [600.0, 0.0, 0.0], [600.0, 300.0, 0.0]),
                    (6.0, [600.0, 300.0, 0.0], [300.0, 300.0, 0.0]),
                ];
                let mk = |l: &[(f64, V3, V3)]| -> Vec<Value> { l.iter().map(|&(i, a, b)| json!({"i": i, "a": a, "b": b})).collect() };
                let segs: Vec<Value> = sq.iter().map(|m| json!({"sketch": "s1", "line": format!("l{}", m.0 as usize + 1)})).collect();
                let mut tilted = sq.clone();
                tilted[2] = (2.0, [300.0, 300.0, 5.0], [0.0, 300.0, 5.0]);
                Ok(json!([
                    sf::find_bays(&mk(&sq), &segs, 120),
                    sf::find_bays(&mk(&sq[..3]), &segs, 120),
                    sf::find_bays(&mk(&sq), &segs, 5),
                    sf::find_bays(&mk(&tilted), &segs, 120),
                    sf::find_bays(&[], &segs, 120)
                ]))
            }
            "nodeKey" => Ok(json!(
                [
                    [0.0, 0.0, 0.0],
                    [1.00049, -0.0004, 12.3456],
                    [f64::NAN, 1e21, -1e-7],
                    [123456.7891, 0.5, -0.0],
                    [1.0 / 3.0, 2.0 / 3.0, 1e-4]
                ]
                .iter()
                .map(|p| sf::node_key(*p))
                .collect::<Vec<_>>()
            )),
            "driveRows" => {
                let part = &a["part"];
                let facts = &a["facts"];
                let mates = &a["mates"];
                let built_not: Vec<String> =
                    a["builtNot"].as_array().map(|l| l.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                let face_names: Option<Vec<String>> =
                    a["faceNames"].as_array().map(|l| l.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect());
                let df = |f: &Value| -> Option<sf::DriveFacts> {
                    let d = &facts[f["id"].as_str().unwrap_or("")];
                    if d.is_null() {
                        None
                    } else {
                        Some(sf::DriveFacts {
                            toothed: d["toothed"].as_bool().unwrap_or(false),
                            n: d["n"].as_f64().unwrap_or(f64::NAN),
                            length: d["length"].as_f64().unwrap_or(f64::NAN),
                        })
                    }
                };
                let mp = |f: &Value| -> Value { mates[f["id"].as_str().unwrap_or("")].clone() };
                let built = |f: &Value| !built_not.iter().any(|x| Some(x.as_str()) == f["id"].as_str());
                Ok(Value::Array(sf::drive_rows(part, "w1", &built, face_names.as_deref(), &df, &mp)))
            }
            "driveStep" => {
                let part = cases.iter().find(|c| c["op"] == "driveRows").map(|c| c["args"]["part"].clone()).unwrap_or(Value::Null);
                Ok(Value::Array(
                    part["features"].as_array().cloned().unwrap_or_default().iter().map(|f| json!(sf::drive_step(f, "w1"))).collect(),
                ))
            }
            "samePlate" => {
                let a0 = json!({"t": 8, "radius": 0, "shape": {"area": 1000, "corners": [1, 2, 3]}});
                let b = |t: f64, radius: f64, area: f64, corners: Vec<f64>| json!({"t": t, "radius": radius, "shape": {"area": area, "corners": corners}});
                Ok(json!([
                    jp::same_plate(&a0, &a0),
                    jp::same_plate(&a0, &b(8.01, 0.0, 1000.0, vec![1.0, 2.0, 3.0])),
                    jp::same_plate(&a0, &b(8.0, 1.0, 1000.0, vec![1.0, 2.0, 3.0])),
                    jp::same_plate(&a0, &b(8.0, 0.0, 1000.9, vec![1.0, 2.0, 3.0])),
                    jp::same_plate(&a0, &b(8.0, 0.0, 1002.0, vec![1.0, 2.0, 3.0])),
                    jp::same_plate(&a0, &b(8.0, 0.0, 1000.0, vec![1.0, 2.0, 3.04])),
                    jp::same_plate(&a0, &b(8.0, 0.0, 1000.0, vec![1.0, 2.0, 3.06])),
                    jp::same_plate(&a0, &b(8.0, 0.0, 1000.0, vec![1.0, 2.0])),
                ]))
            }
            "jointSettings" => {
                let j = json!({"t": 8, "reach": 100, "margin": 10, "all": false, "over": {"k1": {"on": true, "t": 4}, "k2": {"on": false}, "k3": {"reach": 5, "margin": 0}, "k4": null}});
                let mut j_all = j.clone();
                j_all["all"] = json!(true);
                let one = |jv: &Value, k: &str| {
                    let s = jp::joint_settings(jv, k);
                    let mut o = serde_json::Map::new();
                    o.insert("on".into(), json!(s.on));
                    for (n, x) in [("t", s.t), ("reach", s.reach), ("margin", s.margin)] {
                        if x.is_finite() {
                            o.insert(n.into(), json!(x));
                        }
                    }
                    Value::Object(o)
                };
                let plain = json!({"t": 1, "reach": 2, "margin": 3});
                let mut out: Vec<Value> = ["k1", "k2", "k3", "k4", "zz"].iter().map(|k| one(&j, k)).collect();
                out.push(one(&j_all, "zz"));
                out.push(one(&plain, "q"));
                Ok(Value::Array(out))
            }
            "armPlane" => {
                let r = |l: &[V3]| match jp::arm_plane(&arms(l)) {
                    Ok(n) => json!({"N": [nj(n[0]), nj(n[1]), nj(n[2])]}),
                    Err(why) => json!({"why": why}),
                };
                Ok(json!([
                    r(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]),
                    r(&[[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]]),
                    r(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
                    r(&[[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]]),
                    r(&[[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]),
                    r(&[[1.0, 0.0, 0.0], unit([0.0, 1.0, 0.00005])]),
                    r(&[[1.0, 0.0, 0.0], unit([0.0, 1.0, 0.0005])]),
                    r(&[[1.0, 1.0, 0.0], [1.0, 0.0, 0.0]]),
                ]))
            }
            "outlinePolygons" => {
                let sets: Vec<Vec<jp::Arm2>> = vec![
                    vec![at2(0.0, -10.0, 10.0, 50.0), at2(90.0, -10.0, 10.0, 50.0), at2(180.0, -10.0, 10.0, 50.0)],
                    vec![at2(0.0, -10.0, 10.0, 50.0), at2(120.0, -10.0, 10.0, 50.0), at2(240.0, -10.0, 10.0, 50.0)],
                    vec![at2(0.0, -5.0, 15.0, 80.0), at2(30.0, -5.0, 15.0, 80.0)],
                    vec![at2(0.0, -10.0, 10.0, 50.0), at2(170.0, -10.0, 10.0, 50.0)],
                    vec![at2(10.0, -10.0, 10.0, 5.0), at2(200.0, -3.0, 3.0, 90.0)],
                ];
                Ok(Value::Array(sets.iter().map(|s| loops_json(&jp::outline_polygons(s))).collect()))
            }
            "smallestRect" => {
                let lists: Vec<Vec<[f64; 2]>> = vec![
                    vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]],
                    vec![[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]],
                    vec![[0.0, 0.0], [4.0, 0.0]],
                    vec![[0.0, 0.0]],
                    vec![],
                    vec![[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [10.0, -10.0]],
                    vec![[0.0, 0.0], [3.0, 1.0], [6.0, 4.0], [2.0, 6.0]],
                ];
                Ok(Value::Array(lists.iter().map(|l| json!(jp::smallest_rect(l))).collect()))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!(
        "error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}; {member_cases} member cases, {tools_checked} tools"
    );
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    assert!(cases.len() >= 100, "{} cases", cases.len());
    assert!(tools_checked >= 200, "{tools_checked} tools");
    let _ = w::ANCHORS;
}
