//! pattern-extent.js (0.17.0) against the JS: `node tests/pattern_extent_oracle.mjs <partcraft-0.17.0>/app > tests/data/pattern_extent_oracle.json`.
//! Flags and counts of 43 patterns, angle steps, ring plans, the copies of circular patterns (matrices), extents along a direction,
//! the file-field readers, the offsets of linear patterns (gap form, steps, layers, face and point extents) and `patternPlaces`.
//! The words of the JS are replaced by `key|name={value};...` in the oracle; here the same text is made from the message's parts.

mod common;

use cc_part::pattern_extent as pe;
use common::{close, plain};
use pe::{Bx, Helpers, Hold, Plane, Refs, Say, SayVar};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/pattern_extent_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn opt3(v: Option<&Value>) -> Option<[f64; 3]> {
    v.filter(|x| !x.is_null()).map(v3)
}
fn plane_of(v: &Value) -> Plane {
    Plane { o: v3(&v["o"]), n: v3(&v["n"]) }
}
fn boxes_of(v: &Value) -> Vec<Bx> {
    v.as_array().map(|a| a.iter().map(|b| Bx { min: v3(&b["min"]), max: v3(&b["max"]) }).collect()).unwrap_or_default()
}
/// The text the oracle's templates make: `key|a={a};b={b}` with the values in the table's order.
fn render(root: &Value, say: &Say) -> String {
    let names: Vec<&str> = root["templates"][say.key].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let parts: Vec<String> = names
        .iter()
        .map(|n| {
            let v = say.vars.iter().find(|(k, _)| k == n).map(|(_, v)| match v {
                SayVar::N(x) => cc_part::js::num_str(*x),
                SayVar::S(s) => s.clone(),
                SayVar::Say(m) => render(root, m),
            });
            format!("{n}={}", v.unwrap_or_default())
        })
        .collect();
    format!("{}|{}", say.key, parts.join(";"))
}
fn err(root: &Value, e: &Say) -> Value {
    json!({ "error": render(root, e) })
}
fn measure_of(kind: &str) -> Box<dyn Fn([f64; 3]) -> Option<(f64, f64)>> {
    if kind == "none" { Box::new(|_| None) } else { Box::new(|d| Some((-3.0 - 0.5 * d[0].abs(), 4.0 + d[1] * d[1]))) }
}
fn offsets_json(root: &Value, o: Result<pe::Offsets, Say>) -> Value {
    match o {
        Err(e) => err(root, &e),
        Ok(o) => {
            let mut m = serde_json::Map::new();
            m.insert("total".into(), json!(o.total));
            m.insert("offsets".into(), json!(o.offsets));
            m.insert("spacing".into(), json!(o.spacing));
            m.insert("dir".into(), json!(o.dir));
            if let Some(s) = o.spacing2 {
                m.insert("spacing2".into(), json!(s));
                m.insert("dir2".into(), json!(o.dir2));
            }
            if let Some(l) = o.layer {
                m.insert("layer".into(), json!(l));
            }
            if let Some(b) = o.between {
                let one = |x: pe::Between| json!({ "piece": x.piece, "step": x.step, "gap": x.gap });
                let mut bm = serde_json::Map::new();
                if let Some(x) = b.0 {
                    bm.insert("1".into(), one(x));
                }
                if let Some(x) = b.1 {
                    bm.insert("2".into(), one(x));
                }
                if let Some(x) = b.2 {
                    bm.insert("layer".into(), one(x));
                }
                m.insert("between".into(), Value::Object(bm));
            }
            Value::Object(m)
        }
    }
}
fn read_out(root: &Value, g: &Value, run: impl FnOnce(&mut Value) -> Result<(), Say>) -> Value {
    let mut gg = g.clone();
    match run(&mut gg) {
        Ok(()) => json!({ "g": gg }),
        Err(e) => err(root, &e),
    }
}

#[test]
fn pattern_extent_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    assert!(cases.len() > 300);
    let mut bad = Vec::new();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let tag = format!("#{n} {op} {}", c["name"].as_str().unwrap_or(""));
        let f = &c["f"];
        let got: Value = match op {
            "flags" => {
                pe::ring_known_clear();
                let part = json!({ "features": [f] });
                let places = pe::places(f);
                let k = if places.is_finite() { places.max(0.0).min(14.0) as usize } else { 0 };
                let lp = f["type"] == "lpattern";
                json!({
                    "extent": [pe::extent_of(f, false), pe::extent_of(f, true)], "back": [pe::back_of(f, false), pe::back_of(f, true)],
                    "rings": pe::rings_of(f), "ringMore": pe::ring_more(f), "layers": pe::layers_of(f),
                    "layerDir": pe::layer_dir_of(f).cloned().unwrap_or(Value::Null), "basePlaces": pe::base_places(f), "places": places,
                    "angleStep": pe::angle_step_of(f), "stepDir": [pe::step_of_dir(f, false), pe::step_of_dir(f, true)], "gap": pe::is_gap_spacing(f),
                    "usesExtent": pe::uses_extent(f),
                    "part": [pe::uses_pattern_extent(&part), pe::uses_pattern_rings(&part), pe::uses_pattern_layers(&part), pe::uses_own_layer_dir(&part), pe::uses_spacing_gap(&part)],
                    "cells": (0..k).map(|i| if lp { let (a, b) = pe::cell_of(f, i as f64); json!([a, b]) } else { Value::Null }).collect::<Vec<_>>(),
                    "layerCells": (0..k).map(|i| { let (a, b) = pe::layer_cell(f, i as f64); json!([a, b]) }).collect::<Vec<_>>(),
                })
            }
            "squareAxis" => json!(pe::square_axis(v3(&c["d"])).to_string()),
            "stepped" => json!(pe::stepped(c["i"].as_f64().unwrap_or(f64::NAN), c["p"].as_f64().unwrap_or(f64::NAN))),
            "boxCenter" => json!(pe::box_center(&boxes_of(&c["boxes"]))),
            "ringAngles" => match pe::ring_angles(f, c["c"].as_u64().unwrap_or(0) as usize) {
                Ok(a) => json!({ "at": a.at, "gaps": a.gaps }),
                Err(e) => err(&root, &e),
            },
            "ringPlan" => match pe::ring_plan(f, c["geom"]["r0"].as_f64().unwrap_or(0.0), c["geom"]["size"].as_f64().unwrap_or(0.0)) {
                Ok(p) => json!({ "counts": p.counts, "onAxis": p.on_axis, "spacing": p.spacing }),
                Err(e) => err(&root, &e),
            },
            "ringCopies" => {
                pe::ring_known_clear();
                let bx = if c["box"].is_null() { None } else { Some(boxes_of(&c["box"])) };
                let get = || bx.clone().unwrap_or_default();
                let boxes: Option<&dyn Fn() -> Vec<Bx>> = if bx.is_some() { Some(&get) } else { None };
                let out = match pe::ring_copies(f, v3(&c["o"]), v3(&c["d"]), boxes) {
                    Err(e) => err(&root, &e),
                    Ok(r) => {
                        let total = r.total as usize;
                        let ring_of =
                            r.rings.as_ref().map(|(counts, _)| (0..counts.iter().sum::<usize>()).map(|j| r.ring_of(j)).collect::<Vec<_>>());
                        json!({
                            "total": r.total, "step": r.step, "rings": r.rings.as_ref().map(|x| x.0.clone()), "onAxis": r.rings.as_ref().map(|x| x.1), "ringOf": ring_of,
                            "at": (0..total.min(40)).map(|k| r.at(k as f64)).collect::<Vec<_>>(), "last": if total > 40 { json!(r.at(r.total - 1.0)) } else { Value::Null },
                        })
                    }
                };
                let known = f
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(pe::ring_known_get)
                    .map_or(Value::Null, |k| json!({ "counts": k.counts, "onAxis": k.on_axis }));
                close(&c["known"], &plain(&known), &format!("{tag} known"), &mut bad);
                close(&c["placesAfter"], &plain(&json!(pe::places(f))), &format!("{tag} placesAfter"), &mut bad);
                out
            }
            "extentAlong" => {
                let pts: Vec<Vec<f64>> = c["h"]["points"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|p| p.as_array().map(|q| q.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default())
                            .collect()
                    })
                    .unwrap_or_default();
                let bx = if c["h"]["boxes"].is_null() { None } else { Some(boxes_of(&c["h"]["boxes"])) };
                let (pf, bf) = (|| pts.clone(), || bx.clone().unwrap_or_default());
                let h = Hold { points: &pf, boxes: if bx.is_some() { Some(&bf) } else { None } };
                let e = pe::extent_along(&h, v3(&c["dir"]));
                close(&c["size"], &plain(&json!(pe::size_along(&h, v3(&c["dir"])))), &format!("{tag} size"), &mut bad);
                e.map_or(Value::Null, |(lo, hi)| json!({ "lo": lo, "hi": hi }))
            }
            "readExtent" => {
                read_out(&root, &c["g"], |g| pe::read_pattern_extent(f, g, &|r| json!({ "plane": r }), &|r| json!({ "point": r })))
            }
            "readLayers" => read_out(&root, &c["g"], |g| pe::read_pattern_layers(f, g, &|r| json!({ "dir": r }))),
            "readRings" => read_out(&root, &c["g"], |g| pe::read_pattern_rings(f, g)),
            "offsets" => {
                let r = &c["r"];
                let m = measure_of(c["kind"].as_str().unwrap_or(""));
                let rf = Refs {
                    dir: v3(&r["dir"]),
                    dir2: opt3(r.get("dir2")),
                    center: opt3(r.get("center")),
                    face: r.get("face").map(plane_of),
                    point: opt3(r.get("point")),
                    face2: r.get("face2").map(plane_of),
                    point2: opt3(r.get("point2")),
                    layer_dir: opt3(r.get("layerDir")),
                    measure: if c["kind"].is_null() { None } else { Some(&*m) },
                };
                offsets_json(&root, pe::lpattern_offsets(f, &rf))
            }
            "places" => {
                let h = &c["h"];
                let plane = |v: &Value| plane_of(v);
                let point = |v: &Value| v3(&v["p"]);
                let boxes = || vec![Bx { min: [-1.0, -1.0, 0.0], max: [3.0, 3.0, 2.0] }];
                let points = || vec![vec![-1.0, -1.0, 0.0, 3.0, 3.0, 2.0, 3.0, -1.0, 0.0, -1.0, 3.0, 2.0]];
                let hp = Helpers {
                    dir: v3(&h["dir"]),
                    dir2: opt3(h.get("dir2")),
                    layer_dir: opt3(h.get("layerDir")),
                    plane: &plane,
                    point: &point,
                    boxes: &boxes,
                    points: &points,
                };
                offsets_json(&root, pe::pattern_places(f, &hp))
            }
            other => panic!("unknown op {other}"),
        };
        close(&c["out"], &plain(&got), &tag, &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first: {:?}", bad.len(), &bad[..bad.len().min(12)]);
}
