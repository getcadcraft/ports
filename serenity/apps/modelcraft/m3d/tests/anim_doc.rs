//! JS-oracle tests for `cc_m3d::anim_doc`, `anim_doc_data` and `anim_expr` (render/anim.js at modelcraft-0.17.0, run under
//! Node). Expected values are the Node output in `data/anim_doc_oracle.json`, made with
//!   node --no-warnings oracle_anim.mjs > apps/modelcraft/m3d/tests/data/anim_doc_oracle.json
//! The script builds five animations with anim.js's own editing functions (camera, matrix and property tracks with every
//! ease, handle mode and cycle; shape keys, armature, constraints, physics, drivers; actions and clips), then calls every
//! function on them, with good and hostile arguments: `cleanAnim` on the animations and on 50 damaged copies (given as
//! recipes: which value was replaced), each editing function on every track address, `cameraAt`, `posesAt`, `propsAt` (with
//! and without the base / readVar callbacks), `valueAt`, `poseAt`, `handlePoints`, `sampleChannel` at many times, and
//! `compileExpr` on 140 expressions run under three variable sets. An expected animation is stored as its difference from
//! the first argument (`$d`), so the file stays small. Floats are compared to 1e-9 (relative, at least 1); NaN is JSON null.

use cc_m3d::anim_doc::*;
use cc_m3d::anim_doc_data::*;
use cc_m3d::anim_expr::compile_expr;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/anim_doc_oracle.json");
const TOL: f64 = 1e-9;

fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Null, Value::Null) => Ok(()),
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x - y).abs() <= TOL * y.abs().max(1.0) { Ok(()) } else { Err(format!("{path}: {x} vs {y}")) }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: length {} vs {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys() {
                if !y.contains_key(k) {
                    return Err(format!("{path}.{k}: only in port"));
                }
            }
            for (k, v) in y {
                match x.get(k) {
                    Some(p) => same(p, v, &format!("{path}.{k}"))?,
                    None => return Err(format!("{path}.{k}: only in oracle")),
                }
            }
            Ok(())
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} vs {b}"))
            }
        }
    }
}

fn apply_diff(a: &Value, d: &Value) -> Value {
    let arr = d.as_array().cloned().unwrap_or_default();
    match arr.first().and_then(Value::as_str) {
        Some("=") => a.clone(),
        Some("!") => arr.get(1).cloned().unwrap_or(Value::Null),
        Some("o") => {
            let mut m: Map<String, Value> = a.as_object().cloned().unwrap_or_default();
            if let Some(o) = arr.get(1).and_then(Value::as_object) {
                for (k, v) in o {
                    let cur = m.get(k).cloned().unwrap_or(Value::Null);
                    m.insert(k.clone(), apply_diff(&cur, v));
                }
            }
            for k in arr.get(2).and_then(Value::as_array).map(|x| x.as_slice()).unwrap_or(&[]) {
                if let Some(k) = k.as_str() {
                    m.shift_remove(k);
                }
            }
            Value::Object(m)
        }
        Some("a") => {
            let items = a.as_array().cloned().unwrap_or_default();
            let ds = arr.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
            Value::Array(items.iter().zip(&ds).map(|(x, dd)| apply_diff(x, dd)).collect())
        }
        _ => Value::Null,
    }
}
fn apply_op(d: &mut Value, op: &Value) {
    let p: Vec<String> = op["p"]
        .as_array()
        .map(|a| a.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect())
        .unwrap_or_default();
    let mut o = d;
    for k in &p[..p.len().saturating_sub(1)] {
        let next = match o {
            Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
            Value::Object(m) => m.get_mut(k),
            _ => None,
        };
        match next {
            Some(n) => o = n,
            None => return,
        }
    }
    let Some(last) = p.last() else { return };
    if op["del"].as_bool() == Some(true) {
        if let Value::Array(a) = o {
            if let Ok(i) = last.parse::<usize>() {
                if i < a.len() {
                    a.remove(i);
                }
            }
        }
        return;
    }
    match o {
        Value::Array(a) => {
            if let Some(slot) = last.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                *slot = op["v"].clone();
            }
        }
        Value::Object(m) => {
            m.insert(last.clone(), op["v"].clone());
        }
        _ => {}
    }
}
fn resolve(x: &Value, bases: &Value, fulls: &[Value]) -> Value {
    match x {
        Value::Object(m) => {
            if let Some(b) = m.get("$b").and_then(Value::as_str) {
                return bases[b].clone();
            }
            if let Some(r) = m.get("$r").and_then(Value::as_u64) {
                return fulls[r as usize].clone();
            }
            if let Some(t) = m.get("$tr").and_then(Value::as_array) {
                return bases[t[0].as_str().unwrap_or("")][t[1].as_str().unwrap_or("")][t[2].as_u64().unwrap_or(0) as usize].clone();
            }
            if let Some(mu) = m.get("$mut") {
                let mut d = bases[mu["b"].as_str().unwrap_or("")].clone();
                for op in mu["ops"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                    apply_op(&mut d, op);
                }
                return d;
            }
            Value::Object(m.iter().map(|(k, v)| (k.clone(), resolve(v, bases, fulls))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(|v| resolve(v, bases, fulls)).collect()),
        _ => x.clone(),
    }
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn vec_val(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| Value::from(*x)).collect())
}
fn opt(v: Option<f64>) -> Value {
    v.map_or(Value::Null, Value::from)
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(n).collect()).unwrap_or_default()
}
fn m16(v: &Value) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in nums(v).iter().take(16).enumerate() {
        m[i] = *x;
    }
    m
}
fn v3(v: &Value) -> [f64; 3] {
    let a = nums(v);
    [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN), a.get(2).copied().unwrap_or(f64::NAN)]
}
fn omap_val(m: &OMap<Vec<f64>>) -> Value {
    json!({ "$map": m.items.iter().map(|(k, v)| json!([k, vec_val(v)])).collect::<Vec<_>>() })
}
fn from_omap(v: &Value) -> OMap<Vec<f64>> {
    let mut m = OMap::new();
    for e in v["$map"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        m.set(e[0].as_str().unwrap_or(""), nums(&e[1]));
    }
    m
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn call(fun: &str, a: &[Value]) -> Value {
    let z = Value::Null;
    let g = |i: usize| a.get(i).unwrap_or(&z);
    match fun {
        "cleanAnim" => clean_anim(g(0)).unwrap_or(Value::Null),
        "emptyAnim" => empty_anim(n(g(0)), n(g(1))),
        "setCameraKey" => set_camera_key(g(0), n(g(1)), g(2), g(3)),
        "setObjectKey" => set_object_key(g(0), g(1), g(2), n(g(3)), g(4), g(5)),
        "setPropKey" => {
            let o = g(6);
            set_prop_key(g(0), g(1), g(2), n(g(3)), g(4), g(5), o.get("name").unwrap_or(&z), o.get("rest").unwrap_or(&z))
        }
        "removeKey" => remove_key(g(0), g(1), n(g(2))),
        "moveKey" => move_key(g(0), g(1), n(g(2)), n(g(3))),
        "setEase" => set_ease(g(0), g(1), n(g(2)), g(3)),
        "removeTrack" => remove_track(g(0), g(1)),
        "retime" => retime(g(0), n(g(1))),
        "setHandle" => set_handle(g(0), g(1), n(g(2)), g(3), g(4)),
        "setHandleMode" => set_handle_mode(g(0), g(1), n(g(2)), g(3)),
        "setCycle" => set_cycle(g(0), g(1), g(2), g(3)),
        "moveKeys" => move_keys(g(0), g(1), n(g(2))),
        "scaleKeys" => scale_keys(g(0), g(1), n(g(2)), n(g(3))),
        "copyKeys" => copy_keys(g(0), g(1)),
        "pasteKeys" => paste_keys(g(0), g(1), n(g(2))),
        "keyTimes" => vec_val(&key_times(g(0))),
        "nextKey" => opt(next_key(g(0), n(g(1)), if g(2).is_null() { 1.0 } else { n(g(2)) })),
        "frameCount" => Value::from(frame_count(g(0), if g(1).is_null() { None } else { Some(n(g(1))) })),
        "frameTime" => Value::from(frame_time(n(g(0)), n(g(1)))),
        "handlePoints" => match handle_points(g(0), n(g(1)) as usize) {
            Some(p) => json!({ "l": [p.l.0, vec_val(&p.l.1)], "r": [p.r.0, vec_val(&p.r.1)] }),
            None => Value::Null,
        },
        "valueAt" => vec_val(&value_at(g(0), n(g(1)))),
        "channels" => Value::Array(
            channels(g(0))
                .into_iter()
                .map(|c| json!({ "track": c.track, "comp": c.comp, "target": c.target, "prop": c.prop, "name": c.name }))
                .collect(),
        ),
        "sampleChannel" => vec_val(&sample_channel(g(0), n(g(1)) as usize, n(g(2)), n(g(3)), n(g(4)))),
        "cameraAt" => camera_at(g(0), n(g(1))).unwrap_or(Value::Null),
        "poseAt" => pose_at(g(0), n(g(1))).map_or(Value::Null, |m| vec_val(&m)),
        "posesAt" => Value::Array(
            poses_at(g(0), n(g(1))).into_iter().map(|p| json!({ "path": vec_val(&p.path), "key": p.key, "m": vec_val(&p.m) })).collect(),
        ),
        "propsAt" => {
            let base = |k: &str| Some(vec![(k.encode_utf16().count() % 7) as f64 / 7.0, 0.5]);
            let rv = |t: &str, p: &str| {
                if t.encode_utf16().count() % 3 == 0 {
                    None
                } else {
                    Some(vec![t.encode_utf16().count() as f64, p.encode_utf16().count() as f64, 0.25])
                }
            };
            let (b, r): (Option<BaseFn>, Option<ReadVarFn>) =
                (if g(2).is_null() { None } else { Some(&base) }, if g(3).is_null() { None } else { Some(&rv) });
            omap_val(&props_at(g(0), n(g(1)), b, r))
        }
        "matrixToTRS" => {
            let near = if g(1).is_null() { None } else { Some(v3(g(1))) };
            let (l, r, sc) = matrix_to_trs(&m16(g(0)), near);
            json!({ "location": vec_val(&l), "rotation": vec_val(&r), "scale": vec_val(&sc) })
        }
        "trsToMatrix" => vec_val(&trs_to_matrix(v3(&g(0)["location"]), v3(&g(0)["rotation"]), v3(&g(0)["scale"]))),
        "toPropTracks" => to_prop_tracks(g(0), g(1)),
        "stashAction" => stash_action(g(0), g(1)),
        "addClip" => add_clip(g(0), g(1), n(g(2))),
        "setClip" => set_clip(g(0), g(1), g(2)),
        "removeClip" => remove_clip(g(0), g(1)),
        "fromScenes" => {
            let o = g(1);
            let mv = o.get("move").map_or(3.0, n);
            let hold = o.get("hold").map_or(1.5, n);
            let (keys, len) = from_scenes(g(0), mv, hold);
            json!({ "keys": keys, "length": len })
        }
        "putKeys" => {
            let o = g(4);
            put_keys(g(0), g(1), g(2), g(3), o.get("name").unwrap_or(&z), o.get("rest").unwrap_or(&z))
        }
        "setRest" => set_rest(g(0), g(1), g(2)),
        "setShapeKey" => set_shape_key(g(0), g(1), g(2), g(3)),
        "removeShapeKey" => remove_shape_key(g(0), g(1), g(2)),
        "shapeKeys" => Value::Array(shape_keys(g(0), s(g(1)))),
        "shapeWeights" => {
            let mut m: OMap<Vec<f64>> = OMap::new();
            for (k, v) in shape_weights(&from_omap(g(0)), s(g(1))) {
                m.set(&k, vec![v]);
            }
            json!({ "$map": m.items.iter().map(|(k, v)| json!([k, v[0]])).collect::<Vec<_>>() })
        }
        "bonePose" => {
            let (l, r, sc) = bone_pose(&from_omap(g(0)), s(g(1)), s(g(2)));
            json!({ "location": vec_val(&l), "rotation": vec_val(&r), "scale": vec_val(&sc) })
        }
        "setDriver" => set_driver(g(0), g(1), g(2), &g(3)["expr"], &g(3)["vars"]),
        "removeDriver" => remove_driver(g(0), g(1), g(2)),
        "rigsOf" => Value::Array(rigs_of(g(0), g(1).as_str())),
        "addRig" => add_rig(g(0), g(1), g(2)),
        "setRig" => set_rig(g(0), g(1), g(2)),
        "removeRig" => remove_rig(g(0), g(1)),
        "setBone" => set_bone(g(0), g(1), g(2)),
        "removeBone" => remove_bone(g(0), g(1), g(2)),
        "setPose" => set_pose(g(0), g(1), g(2), g(3)),
        "clearPose" => clear_pose(g(0), g(1)),
        "constraintsOf" => Value::Array(constraints_of(g(0), g(1).as_str())),
        "addConstraint" => add_constraint(g(0), g(1), g(2), g(3)),
        "setConstraint" => set_constraint(g(0), g(1), g(2)),
        "removeConstraint" => remove_constraint(g(0), g(1)),
        "moveConstraint" => move_constraint(g(0), g(1), n(g(2))),
        "setPhysics" => set_physics(g(0), g(1)),
        "setBody" => set_body(g(0), g(1), g(2)),
        "bodyOf" => body_of(g(0), g(1)).unwrap_or(Value::Null),
        "cleanPhysics" => clean_physics(g(0)).unwrap_or(Value::Null),
        "compileExpr" => {
            let src = match g(0) {
                Value::String(x) => x.clone(),
                _ => return json!({ "ok": false, "error": "empty", "at": 0 }),
            };
            let c = compile_expr(&src);
            if !c.ok {
                return json!({ "ok": false, "error": c.error, "at": c.at });
            }
            let runs: Vec<Value> = g(1)
                .as_array()
                .map(|envs| {
                    envs.iter()
                        .map(|e| {
                            let env: HashMap<String, f64> =
                                e.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), n(v))).collect()).unwrap_or_default();
                            Value::from(c.run(&env))
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({ "ok": true, "names": c.names, "runs": runs })
        }
        other => json!({ "$unknown": other }),
    }
}

#[test]
fn anim_doc_matches_the_js_oracle() {
    let root: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases = &root["bases"];
    let cases = root["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 2000, "{} cases", cases.len());
    let mut fulls: Vec<Value> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let fun = s(&c["fn"]);
        let args: Vec<Value> = c["args"].as_array().map(|a| a.iter().map(|x| resolve(x, bases, &fulls)).collect()).unwrap_or_default();
        let mut expect = c["out"].clone();
        if let Some(d) = expect.get("$d") {
            expect = apply_diff(args.first().unwrap_or(&Value::Null), d);
        }
        let mut got = call(fun, &args);
        if c["tag"] == "put-many" {
            let keys = got["props"][0]["keys"].as_array().cloned().unwrap_or_default();
            got = json!({ "n": keys.len(), "length": got["length"], "last": keys.last().cloned().unwrap_or(Value::Null) });
        }
        if let Err(e) = same(&got, &expect, "") {
            bad.push(format!("case {i} {fun} {}: {e}", c["tag"]));
        }
        fulls.push(expect);
    }
    let shown: Vec<_> = bad.iter().take(25).cloned().collect();
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.len(), cases.len(), shown.join("\n"));
}
