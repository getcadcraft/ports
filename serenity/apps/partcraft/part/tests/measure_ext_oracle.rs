//! measure.js and diameter.js (0.17.0) against the JS: `node tests/oracle_js/measure_ext.mjs <partcraft-0.17.0>/app >
//! tests/data/measure_ext_oracle.json`. faceInfo (+ boundaryOf, loopLength, facetStrip) on eight builds (a box, 24- and 6-sided prisms,
//! a plate with a hole, exact builds whose edge table gives the loop lengths, a named build with a turned face, an empty one, none),
//! exactEdges, boundsOf, trueArc, axisAngles, roundOf / roundPair / mainOf on thirteen pairs, and the words (lengthWords, areaWords,
//! volumeWords, words, plateRow, plateWords, quickWords, stabilityRows) in 23 unit settings; stripDiameter, diameterText. Floats to 1e-9.

mod p1common;

use cc_part::jv;
use cc_part::measure::BuildM;
use cc_part::measure_ext::*;
use p1common::same;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/measure_ext_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn ids_of(b: &Value, face: u64) -> Vec<usize> {
    b["mesh"]["triFace"]
        .as_array()
        .map_or_else(Vec::new, |a| a.iter().enumerate().filter(|(_, f)| f.as_u64() == Some(face)).map(|(i, _)| i).collect())
}
fn rows_json(rows: &[Vec<String>]) -> Value {
    json!(rows)
}
fn quick_json(q: &Quick) -> Value {
    let one = |o: &QuickOne| {
        let mut v = json!({ "length": o.length });
        if let Some(d) = &o.diameter {
            v["round"] = json!({ "diameter": d });
        }
        if let Some(r) = &o.radius {
            v["round"] = json!({ "radius": r });
        }
        v
    };
    match &q.one {
        Some(o) => one(o),
        None => json!({ "each": q.each.iter().map(one).collect::<Vec<_>>(), "total": q.total, "count": q.count }),
    }
}

#[test]
fn measure_ext_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let builds = &root["builds"];
    let mut bad: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (n, c) in root["cases"].as_array().expect("cases").iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let inp = &c["input"];
        let want = &c["out"];
        let id = format!("#{n} {op} {}", inp["name"].as_str().unwrap_or(""));
        *counts.entry(op.to_string()).or_default() += 1;
        let build = &builds[inp["name"].as_str().unwrap_or("")];
        let units = MUnits::from_json(inp.get("u"));
        let mut here: Vec<String> = Vec::new();
        let got: Value = match op {
            "faceInfo" => face_info(build, &inp["pick"]),
            "exactEdges" => json!(exact_edges(build)),
            "facetStrip" => json!(facet_strip(&BuildM::from_json(build), &ids_of(build, inp["face"].as_u64().unwrap_or(0)))),
            "boundsOf" => {
                let b = BuildM::from_json(build);
                let w = &inp["what"];
                let tris: Vec<usize> = w["tris"]
                    .as_array()
                    .map_or_else(Vec::new, |a| a.iter().filter_map(|x| x.as_u64().and_then(|n| usize::try_from(n).ok())).collect());
                let pts: Vec<[f64; 3]> = w["points"].as_array().map_or_else(Vec::new, |a| a.iter().map(v3).collect());
                let what = What {
                    edge: w.get("edge").and_then(Value::as_f64),
                    tris: w.get("tris").map(|_| &tris[..]),
                    points: w.get("points").map(|_| &pts[..]),
                };
                let mx: Option<[f64; 16]> = inp["mx"].as_array().map(|a| {
                    let mut m = [0.0; 16];
                    for (i, x) in a.iter().take(16).enumerate() {
                        m[i] = num(x);
                    }
                    m
                });
                match bounds_of(&b, what, mx.as_ref()) {
                    Some((lo, hi)) => json!({ "min": lo, "max": hi }),
                    None => Value::Null,
                }
            }
            "trueArc" => json!(true_arc(&inp["e"], inp["full"].as_bool().unwrap_or(false))),
            "axisAngles" => json!(axis_angles(v3(&inp["d"]))),
            "roundOf" => match round_of(&inp["inf"]) {
                Some((c, d, r, at)) => json!({ "c": c, "d": d, "r": r, "at": at }),
                None => Value::Null,
            },
            "roundPair" => round_pair(&inp["ia"], &inp["ib"]).unwrap_or(Value::Null),
            "mainOf" => {
                let res = round_pair(&inp["ia"], &inp["ib"]);
                Value::Array(
                    ["nearest", "centre", "farthest", "zzz"]
                        .iter()
                        .map(|m| res.as_ref().and_then(|r| main_of(r, m)).unwrap_or(Value::Null))
                        .collect(),
                )
            }
            "lengthWords" => json!(length_words(num(&inp["x"]), &units)),
            "areaWords" => json!(area_words(num(&inp["x"]), &units)),
            "volumeWords" => json!(volume_words(num(&inp["x"]), &units)),
            "words" => {
                let w = Words::new(&units);
                let lens: Vec<String> = [1.5, 25.4, 33.3333, f64::NAN].iter().map(|v| w.len(*v)).collect();
                let pts: Vec<String> = [[1.0, 2.0, 3.0], [-25.4, 0.5, 1000.0], [f64::NAN, 1.0, 2.0]].iter().map(|p| w.point(*p)).collect();
                let rows: Vec<Vec<String>> = [3.3, 25.4, 12.7].iter().map(|v| w.row("L", *v, None)).collect();
                json!({ "len": lens, "point": pts, "area": w.area(1000.0, 3), "volume": w.volume(50000.0, 3), "row": rows, "has": w.has_units() })
            }
            "plateRow" => Value::Array(
                [-3.5, 0.0, 3e-5, 5e-5, 2.25, -1e-3]
                    .iter()
                    .map(|y| {
                        let mut r: Vec<Vec<String>> = Vec::new();
                        plate_row(&mut r, &Words::new(&units), *y);
                        rows_json(&r)
                    })
                    .collect(),
            ),
            "plateWords" => {
                let ys: [Option<f64>; 8] = [None, Some(f64::NAN), Some(0.0), Some(1e-5), Some(5e-5), Some(2.5), Some(-2.5), Some(1234.0)];
                Value::Array(ys.iter().map(|y| json!(plate_words(*y, &units))).collect())
            }
            "quickWords" => {
                if inp["empty"].as_bool() == Some(true) {
                    quick_json(&quick_words(&[], &units))
                } else {
                    let sets: Vec<Vec<Value>> = vec![
                        vec![json!({ "length": 12.3456 })],
                        vec![json!({ "length": 31.4159, "r": 5, "full": true })],
                        vec![json!({ "length": 7.85, "r": 2.5, "full": false })],
                        vec![json!({ "length": 1 }), json!({ "length": 2.005, "r": 1, "full": true })],
                        (0..21).map(|i| json!({ "length": f64::from(i) + 0.5 })).collect(),
                        vec![json!({ "length": 5, "r": 0, "full": true })],
                    ];
                    Value::Array(sets.iter().map(|e| quick_json(&quick_words(e, &units))).collect())
                }
            }
            "stabilityRows" => {
                let sets: Vec<Option<Value>> = vec![
                    None,
                    Some(json!({ "unstable": "line", "height": 12.5, "area": 0 })),
                    Some(json!({ "unstable": "point", "height": 3 })),
                    Some(json!({ "area": 400, "height": 25, "inside": false })),
                    Some(json!({ "area": 400, "height": 25, "inside": true, "tipAngle": 31.4159 })),
                ];
                Value::Array(sets.iter().map(|s| rows_json(&stability_rows(s.as_ref(), &units))).collect())
            }
            "stripDiameter" => json!(strip_diameter(inp["s"].as_str().unwrap_or(""))),
            "diameterText" => json!(diameter_text(inp["v"].as_str().unwrap_or(""), inp["g"].as_str().unwrap_or(""))),
            other => {
                here.push(format!("unknown op {other}"));
                Value::Null
            }
        };
        if let Some(e) = want.get("err") {
            here.push(format!("{id}: the JS threw ({e})"));
        } else {
            same(&want["ok"], &got, &id, &mut here);
        }
        bad.extend(here.into_iter().take(2));
    }
    eprintln!("{counts:?}");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
