//! boxlid.js (0.17.0) with boxlid-closures.js, boxlid-cells.js, boxlid-lids.js, boxlid-screw.js, boxlid-caps.js and the two word files against
//! the JS: `node tests/boxlid_oracle.mjs <partcraft-0.17.0>/app > tests/data/boxlid_oracle.json`. On ~190 boxes: the refusal, the facts,
//! posts, mounts, lid spots, cells, seal groove, snap, slide, slide-over, latch, click stations, cap and screw numbers; then the plain functions,
//! the "newer file version" tests, `boxlidDeps` and `readBoxlid` on ~90 files. A field the JS threw on is not compared.

mod common;

use cc_part::boxlid as b;
use cc_part::boxlid_parts as p;
use cc_part::readers::Ctx;
use common::{close, plain};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/boxlid_oracle.json");

fn prob(o: Option<cc_part::hardware::Problem>) -> Value {
    o.map_or(Value::Null, |p| p.to_json())
}
fn res(r: Result<Value, cc_part::hardware::Problem>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => json!({ "error": e.to_json() }),
    }
}
fn pts(v: Vec<[f64; 2]>) -> Value {
    json!(v)
}
/// The JS words the oracle puts in: `key|name=..;problem=..`, an unset value left as `{problem}`.
fn render(m: &b::Msg) -> String {
    let get = |k: &str| m.1.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    format!("{}|name={};problem={}", m.0, get("name").unwrap_or_default(), get("problem").unwrap_or_else(|| "{problem}".to_string()))
}

/// The JS cap code answers `[key, undefined]` where the others answer `[key]`: both are the key with no values.
fn bare(v: &Value) -> Value {
    match v {
        Value::Array(a) if a.len() == 2 && a[1].is_null() && a[0].as_str().is_some_and(|k| k.starts_with("boxlid.")) => json!([a[0]]),
        Value::Array(a) => Value::Array(a.iter().map(bare).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), bare(x))).collect()),
        other => other.clone(),
    }
}

fn the_box(f: &Value) -> Value {
    let (l, w) = (jn(f, "length"), jn(f, "wall"));
    let screw_dims = if f["style"] == "screw" { res(p::screw_dims(f, (l - 2.0 * w) / 2.0, w, false)) } else { Value::Null };
    let st = f["style"].as_str().unwrap_or("");
    let capped = st == "screwcap" || st == "bayonet";
    let long = f.get("latch").is_some_and(|v| v == &json!(true));
    let seal = res(p::seal_dims(f, &b::seal_room(f, w, None)));
    json!({
        "problem": prob(b::boxlid_problem(f)), "facts": b::boxlid_facts(f), "post": pts(b::post_centres(f)), "mountC": pts(b::mount_centres(f)),
        "postTop": b::post_top(f), "lid": p::lid_facts(f), "spots": p::lid_spots(f).iter().map(p::Spot::to_json).collect::<Vec<_>>(), "cells": p::cells_of(f).to_json(),
        "cellsFacts": p::cells_facts(f), "dividers": p::divider_rects(f, 0.5), "seal": seal,
        "flags": [b::uses_boxlid(&json!({ "features": [merged_type(f)] })), p::has_dividers(f), p::separate_lids(f), p::is_doors(f), p::is_gasket(f), p::uses_hex_lid_magnets(f), p::uses_lid_extras(f), b::fit_of(jn(f, "clearance"))],
        "snap": if st == "snap" { p::snap_facts(f) } else { Value::Null }, "slide": if st == "slide" { p::slide_facts(f) } else { Value::Null },
        "over": if st == "slideover" { p::slide_over_facts(f) } else { Value::Null }, "latch": if long { p::latch_facts(f) } else { Value::Null },
        "clicks": if st == "slide" && f.get("cellsL").and_then(Value::as_f64).unwrap_or(1.0) > 1.0 { p::click_stations(f) } else { Value::Null },
        "extras": prob(p::extras_problem(f)), "closure": prob(p::closure_problem(f)), "cap": if capped { res(p::cap_dims(f)) } else { Value::Null },
        "capFacts": if capped { p::cap_facts(f).unwrap_or(Value::Null) } else { Value::Null },
        "sealOf": [p::snap_of(f), p::slide_of(f), p::slide_over_of(f), p::seal_of(f), p::ring_of(f), p::latch_of(f), p::stack_of(f), p::lid_of(f), b::screw_of(f)],
        "dims": screw_dims, "fields": [b::screw_fields_ok(f), b::notch_fields_ok(f), p::closure_fields_ok(f), p::lid_fields_ok(f)], "doorEnd": p::door_end(f),
        "doorLeast": p::door_least_gap(f), "plateZ": p::plate_z(f), "capDimsOf": p::cap_dims_of(f), "gland": p::gland_of(f), "sealDepth": p::seal_depth(f),
        "ringFacts": b::ring_facts(f, None).unwrap_or(Value::Null), "sealGroove": b::seal_groove(f, None),
    })
}
fn jn(f: &Value, k: &str) -> f64 {
    f.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn merged_type(f: &Value) -> Value {
    let mut o = f.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert("type".into(), "boxlid".into());
    }
    o
}
/// Fields the oracle left null because the JS was not asked (a style that does not use them).
const SKIP_IF_NULL: [&str; 9] = ["snap", "slide", "over", "latch", "clicks", "cap", "capFacts", "dividers", "sealOf"];

#[test]
fn boxlid_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    assert!(cases.len() > 200);
    let mut bad = Vec::new();
    let ids: HashSet<String> = ["f1", "f2", "f3", "f4"].iter().map(|s| (*s).to_string()).collect();
    let types: HashMap<String, String> = [("f1", "sketch"), ("f2", "plane"), ("f3", "extrude"), ("f4", "extrude")]
        .iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let tag = format!("#{n} {op} {}", c["name"].as_str().unwrap_or(""));
        match op {
            "box" => {
                let got = the_box(&c["f"]);
                let (Some(want), Some(got)) = (c["out"].as_object(), got.as_object()) else { panic!("objects") };
                for (k, w) in want {
                    if w.get("threw").is_some() || (w.is_null() && SKIP_IF_NULL.contains(&k.as_str())) {
                        continue;
                    }
                    close(&bare(w), &plain(got.get(k).unwrap_or(&Value::Null)), &format!("{tag} {k}"), &mut bad);
                }
            }
            "misc" => {
                let o = &c["out"];
                let pr = |v: &Option<(f64, f64, f64)>| v.map_or(Value::Null, |(cx, cy, r)| json!({ "cx": cx, "cy": cy, "r": r }));
                let circle = |n: usize| -> Vec<[f64; 2]> {
                    (0..n)
                        .map(|i| {
                            let i = i as f64;
                            [5.0 + 3.0 * i.cos(), 2.0 + 3.0 * i.sin()]
                        })
                        .collect()
                };
                let lumpy: Vec<[f64; 2]> = (0..10)
                    .map(|i| {
                        let i = f64::from(i);
                        let r = (i % 2.0 + 1.0).max(1.0);
                        [r * i.cos(), r * i.sin()]
                    })
                    .collect();
                let clr = |extra: Vec<(&str, Value)>| {
                    let mut v = json!({ "clearance": 0.2 });
                    for (k, x) in extra {
                        v[k] = x;
                    }
                    v
                };
                let got = json!({
                    "hingeDims": [p::hinge_dims(f64::INFINITY, None), p::hinge_dims(30.0, None), p::hinge_dims(10.0, None), p::hinge_dims(50.0, Some(12.0))],
                    "offsetArea": [p::offset_area(80.0, 50.0, 4.0, 1.0), p::offset_area(80.0, 50.0, 4.0, -6.0), p::offset_area(80.0, 50.0, 0.0, -2.0)],
                    "beadVolume": p::bead_volume(80.0, 50.0, 4.0, 0.2, 0.6), "roundedArea": b::rounded_area(80.0, 50.0, 4.0), "headD": [b::head_d("M3"), b::head_d("M8")],
                    "autoPitch": [p::auto_screw_pitch(30.0), p::auto_screw_pitch(60.0), p::auto_screw_pitch(100.0)],
                    "defaultNotches": [p::default_notches(10.0), p::default_notches(30.0), p::default_notches(1.0)], "corners": p::screw_corners(2.0, 0.6, 20.0),
                    "loopCircle": [pr(&p::loop_circle(&circle(12))), pr(&p::loop_circle(&[[0.0, 0.0], [1.0, 0.0]])), pr(&p::loop_circle(&lumpy))],
                    "notch": [
                        res(p::notch_dims(&json!({}), 20.0, 15.0)), res(p::notch_dims(&json!({ "notches": 3 }), 20.0, 15.0)), res(p::notch_dims(&json!({ "notches": 50 }), 20.0, 15.0)),
                        res(p::notch_dims(&json!({ "notchW": 100 }), 20.0, 15.0)), res(p::notch_dims(&json!({ "notchD": 9 }), 20.0, 15.0)),
                        res(p::notch_dims(&json!({ "notchD": 6, "notchW": 10 }), 20.0, 15.0)), res(p::notch_dims(&json!({ "notches": 4.5 }), 20.0, 15.0)),
                    ],
                    "screwDims": [
                        res(p::screw_dims(&clr(vec![]), 20.0, 3.0, false)), res(p::screw_dims(&clr(vec![]), 20.0, 0.8, false)), res(p::screw_dims(&clr(vec![]), 20.0, 0.3, false)),
                        res(p::screw_dims(&clr(vec![("ring", json!(true)), ("ringWall", json!(30))]), 20.0, 3.0, false)), res(p::screw_dims(&clr(vec![]), 1.0, 3.0, false)),
                        res(p::screw_dims(&clr(vec![]), 20.0, 3.0, true)), res(p::screw_dims(&clr(vec![("pitch", json!(0))]), 20.0, 3.0, false)),
                        res(p::screw_dims(&clr(vec![("threadDepth", json!(3)), ("pitch", json!(4))]), 20.0, 3.0, false)),
                    ],
                });
                for k in got.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    close(&o[&k], &plain(&got[&k]), &format!("{tag} {k}"), &mut bad);
                }
                let words: serde_json::Map<String, Value> = p::BOXLID_WORDS_EN.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect();
                let want: serde_json::Map<String, Value> = o["stringsClick"]
                    .as_object()
                    .into_iter()
                    .chain(o["stringsDoors"].as_object())
                    .flatten()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                close(&Value::Object(want), &Value::Object(words), &format!("{tag} words"), &mut bad);
            }
            "uses" => {
                let parts = c["parts"].as_array().expect("parts");
                let got: Vec<Value> = parts
                    .iter()
                    .map(|q| {
                        json!([
                            b::uses_boxlid(q),
                            b::uses_box_cap(q),
                            b::uses_box_screw(q),
                            b::uses_box_closure(q),
                            b::uses_box_click_each(q),
                            b::uses_printed_ring(q),
                            b::uses_slide_over(q),
                            b::uses_box_latch(q),
                            b::uses_hex_lid_pockets(q),
                            b::uses_box_lid_extras(q),
                            b::uses_box_doors(q),
                            b::uses_box_compartments(q),
                        ])
                    })
                    .collect();
                close(&c["out"], &Value::Array(got), &tag, &mut bad);
            }
            "deps" => {
                let got: Vec<Value> =
                    c["deps"].as_array().expect("deps").iter().map(|f| json!(b::boxlid_deps(f, &cc_part::re::name_features))).collect();
                close(&c["out"], &Value::Array(got), &tag, &mut bad);
            }
            "read" => {
                let ctx = Ctx { ids: &ids, types: &types, any_id: false };
                let mut g = c["g0"].clone();
                let got = match b::read_boxlid_msg(&c["f"], &mut g, &ctx) {
                    Ok(()) => json!({ "g": g }),
                    Err(m) => json!({ "error": render(&m) }),
                };
                close(&c["out"], &plain(&got), &tag, &mut bad);
            }
            other => panic!("unknown op {other}"),
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(25)]);
}
