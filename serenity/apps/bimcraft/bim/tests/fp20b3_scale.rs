// Oracle test for scale-extra.js: expected values come from the JavaScript
// (node tests/fp20b3_scale_oracle.mjs tests/data/fp20b3_scale_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use std::collections::BTreeMap;

use cc_bim::scale_extra as x;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp20b3_scale_oracle.json");

fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn plan_ctx() -> J {
    let wall = |g: &str, a: [f64; 2], b: [f64; 2], extra: Option<(&str, J)>| {
        let mut w = json!({"guid": g, "storey": 5, "a": a, "b": b, "t": 200, "bulge": 0, "extSide": "left"});
        if let Some((k, v)) = extra {
            w[k] = v;
        }
        w
    };
    json!({"walls": [wall("w1", [0.0, 0.0], [6000.0, 0.0], None), wall("w2", [6000.0, 0.0], [6000.0, 4000.0], None), wall("w3", [6000.0, 4000.0], [0.0, 4000.0], Some(("referenceIssue", json!(true))))],
           "openings": [{"guid": "o1", "wallGuid": "w1", "offset": 500, "width": 900}, {"guid": "o2", "wallGuid": "w9", "offset": 0, "width": 1}],
           "columns": [{"guid": "c1", "storey": 5, "at": [3000, 2000], "width": 300, "depth": 300, "shape": "rect", "angle": 0}, {"guid": "c2", "storey": 6, "at": [0, 0], "width": 1}]})
}

#[test]
fn fp20b3_scale_extra() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    let centre = [1000.0, 2000.0];
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let name = c["fn"].as_str().unwrap_or("");
        let a = arr(&c["args"]);
        let got: J = match name {
            "extraCount" => json!(x::extra_count(if a[0].is_null() { None } else { Some(&a[0]) })),
            "leftWords" => json!(x::left_words(&arr(&a[0]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>())),
            "nearSeg" => json!(x::near_seg(p(&a[0]), p(&a[1]), p(&a[2]))),
            "bounded" => {
                let poly: Vec<[f64; 2]> = arr(&a[0]["poly"]).iter().map(p).collect();
                let lines: Vec<(Vec<[f64; 2]>, f64)> =
                    arr(&a[1]).iter().map(|l| (arr(&l["pts"]).iter().map(p).collect(), f(&l["t"]))).collect();
                json!(x::bounded(&poly, &lines))
            }
            "sizedOpening" => {
                let mut rep = BTreeMap::new();
                let r = x::sized_opening(&a[0], f(&a[1]), f(&a[2]), &mut rep);
                json!({"r": r, "report": rep})
            }
            "annoAfter" => {
                let sc = x::Scale::new(centre, 1.5).expect("a factor");
                let full = a[3] == "full";
                let copy_of = move |g: &str| -> Option<String> {
                    if !full {
                        return None;
                    }
                    match g {
                        "w1" => Some("W1c".into()),
                        "o1" => Some("O1c".into()),
                        "c1" => Some("C1c".into()),
                        "w2" => Some("W2c".into()),
                        _ => None,
                    }
                };
                let ctx =
                    x::AnnoCtx { copy: a[1].as_bool().unwrap_or(false), text_height: a[2].as_bool().unwrap_or(false), copy_of: &copy_of };
                x::anno_after(&a[0], &sc, &ctx, &plan_ctx()).unwrap_or(J::Null)
            }
            "scaledCurtain" => {
                let sc = x::Scale::new(centre, f(&a[1])).expect("a factor");
                // the storey's world matrix of the oracle: a quarter turn and (100, 200, 50): world = (−y + 100, x + 200, z + 50)
                let pf = |v: [f64; 3]| [v[1] - 200.0, 100.0 - v[0], v[2] - 50.0];
                let df = |v: [f64; 3]| [v[1], -v[0], v[2]];
                x::scaled_curtain(&a[0], &sc, &x::Local { p: &pf, d: &df }, a[2].as_bool().unwrap_or(false))
            }
            _ => {
                bad.push(format!("case {i}: no Rust answer for {name}"));
                continue;
            }
        };
        ran += 1;
        if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{name}#{i}")) {
            bad.push(e);
        }
    }
    assert!(ran > 150, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
