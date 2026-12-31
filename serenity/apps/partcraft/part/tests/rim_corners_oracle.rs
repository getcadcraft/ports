//! rim-corners.js (0.17.0) against the JS on the real manifold-3d wasm:
//! `node tests/oracle_js/rim_corners.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/rim_corners_oracle.json`.
//! Corner pairs, the mitre and swept pieces, the corners found from the outline alone, the ball corners and their pieces.

mod p1common;

use cc_manifold::Retain;
use cc_part::rim_corners as rc;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/rim_corners_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn p2s(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()
}
fn ends_of(v: &Value) -> Vec<rc::End> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let (p, d) = (v3(&e["P"]), v3(&e["d"]));
            rc::End {
                key: e["key"].as_str().unwrap().into(),
                p,
                d,
                convex: e["convex"].as_bool().unwrap(),
                reach: e["reach"].as_f64().unwrap_or(0.0),
                faces: e["faces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| rc::Face {
                        name: f["name"].as_str().unwrap().into(),
                        n: v3(&f["n"]),
                        u: v3(&f["u"]),
                        square: f["square"].as_bool().unwrap(),
                        poly: p2s(&f["poly"]),
                        touch: p2s(&f["touch"]),
                    })
                    .collect(),
                r: e.get("r").and_then(Value::as_f64).unwrap_or(f64::NAN),
                plain: e.get("plain").and_then(Value::as_bool).unwrap_or(false),
                len: e.get("len").and_then(Value::as_f64).unwrap_or(f64::NAN),
                arc: e.get("arc").and_then(Value::as_array).map(|a| a.iter().map(v3).collect()).unwrap_or_default(),
                ext: Some(rc::line_ext(p, d)),
            }
        })
        .collect()
}

#[test]
fn rim_corners_against_js() {
    let _keep = Retain::new();
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad: Vec<String> = Vec::new();
    for c in root["pairs"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let ends = ends_of(&c["ends"]);
        let pairs = rc::corner_pairs(&ends);
        let got: Vec<Value> = pairs.iter().map(|p| json!({"a": p.a, "b": p.b, "fa": p.fa, "fb": p.fb, "inside": p.inside})).collect();
        same(&c["pairs"], &Value::Array(got), &format!("{name} pairs"), &mut bad);
        for (i, p) in pairs.iter().enumerate() {
            let problem = rc::swept_problem(p, &ends);
            same(&c["swept"][i], &json!(problem), &format!("{name} swept[{i}]"), &mut bad);
            if p.inside {
                let m = rc::mitre_piece(p, &ends).map(|m| solid_summary(&m)).unwrap_or(Value::Null);
                same(&c["mitre"][i], &m, &format!("{name} mitre[{i}]"), &mut bad);
                if problem.is_none() {
                    let s = rc::swept_piece(p, &ends, 32).map(|(m, t)| json!({"s": solid_summary(&m), "touch": t})).unwrap_or(Value::Null);
                    same(&c["sweptPiece"][i], &s, &format!("{name} sweptPiece[{i}]"), &mut bad);
                }
            }
        }
    }
    for c in root["outline"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let edges: Vec<rc::OutlineEdge> = c["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| rc::OutlineEdge {
                a: v3(&e["a"]),
                b: v3(&e["b"]),
                at: e.get("at").filter(|a| !a.is_null()).map(v3),
                kind: e["type"].as_str().unwrap().into(),
                of: e["of"].as_array().unwrap().iter().map(|f| Some(f.as_u64().unwrap() as usize)).collect(),
            })
            .collect();
        let rows: Vec<rc::FaceRow> = c["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| rc::FaceRow { kind: r["type"].as_str().unwrap().into(), n: v3(&r["n"]) })
            .collect();
        let pick: Vec<usize> = c["pick"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect();
        let (inside, outside) = rc::corners_by_outline(&edges, &rows, &pick);
        same(&c["r"], &json!({"inside": inside, "outside": outside}), &format!("outline {name}"), &mut bad);
    }
    for c in root["balls"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let ends = ends_of(&c["ends"]);
        let corners = rc::ball_corners(&ends);
        let got: Vec<Value> = corners
            .iter()
            .map(|k| json!({"P": k.p, "c": k.c, "r": k.r, "convex": k.convex, "ends": k.ends, "normals": k.normals, "along": k.along}))
            .collect();
        same(&c["corners"], &Value::Array(got), &format!("{name} corners"), &mut bad);
        let mut spent: Vec<String> = rc::ball_spent(&corners, &ends).into_iter().collect();
        spent.sort();
        same(&c["spent"], &json!(spent), &format!("{name} spent"), &mut bad);
        let pieces: Vec<Value> = rc::ball_pieces(&corners, &ends)
            .iter()
            .map(|p| json!({"s": solid_summary(&p.piece), "convex": p.convex, "c": p.c, "r": p.r, "at": p.at}))
            .collect();
        same(&c["pieces"], &Value::Array(pieces), &format!("{name} pieces"), &mut bad);
    }
    report("rim_corners", &bad);
}
