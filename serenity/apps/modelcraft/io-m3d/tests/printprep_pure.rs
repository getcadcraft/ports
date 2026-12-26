//! `okBed`, `bedSize`, `BEDS`, `plainReport` (printprep.js) and `rotKey` (print-repair.js) against the 0.16.0 JavaScript under
//! Node (`node o_pp.mjs`, data in `data/printprep_oracle.json`; `rotKey` is not exported, read through a copy of the module with
//! an `export` line added). `boolean_tris`, `join_overlaps` and `print_check_job` have no JS oracle here: the vendored
//! manifold-3d build the JS loads is not in the source tree, so their expected values are worked out by hand (box volumes).
//!
//! Spec gap: a report row whose `n` is not a number (the JS keeps the string) reads as 0 here.

use cc_io_m3d::print_job::print_check_job;
use cc_io_m3d::print_repair::{join_overlaps, rot_key};
use cc_io_m3d::print_solid::{BoolError, boolean_tris};
use cc_io_m3d::print3d::Mesh;
use cc_io_m3d::printprep::*;
use cc_m3d::vec::P3;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/printprep_oracle.json");

/// Equal as JSON, numbers by value (180 and 180.0 are the same number).
fn same(got: &Value, want: &Value, what: &str) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64(), "{what}"),
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{what}: length");
            for (k, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{what}[{k}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let (mut ka, mut kb): (Vec<_>, Vec<_>) = (a.keys().collect(), b.keys().collect());
            ka.sort();
            kb.sort();
            assert_eq!(ka, kb, "{what}: keys");
            for (k, x) in a {
                same(x, &b[k], &format!("{what}.{k}"));
            }
        }
        _ => assert_eq!(got, want, "{what}"),
    }
}

#[test]
fn beds_and_plain_report_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["okBed"].as_array().unwrap() {
        let v: Vec<f64> = c[0].as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        assert_eq!(json!(ok_bed(&v)), c[1], "okBed({})", c[0]);
    }
    for c in o["bedSize"].as_array().unwrap() {
        let own: Option<Vec<f64>> = c["own"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect());
        let got = bed_size(c["k"].as_str().unwrap(), own.as_deref());
        same(&got.map_or(Value::Null, |b| json!(b)), &c["r"], &format!("bedSize({})", c["k"]));
    }
    let beds: Vec<Value> = BEDS.iter().map(|(k, b)| json!([k, b])).collect();
    same(
        &Value::Array(beds),
        &o["beds"].as_object().map(|m| Value::Array(m.iter().map(|(k, v)| json!([k, v])).collect())).unwrap(),
        "BEDS",
    );
    for c in o["plain"].as_array().unwrap() {
        let got = plain_report(&c["rep"]);
        let rows: Vec<Value> = got
            .rows
            .iter()
            .map(|r| {
                let mut m = serde_json::Map::new();
                m.insert("kind".into(), json!(r.kind));
                m.insert("level".into(), json!(r.level));
                m.insert("n".into(), json!(r.n));
                if let Some(s) = r.share {
                    m.insert("share".into(), json!(s));
                }
                if let Some(a) = r.angle {
                    m.insert("angle".into(), json!(a));
                }
                Value::Object(m)
            })
            .collect();
        same(
            &json!({"verdict": got.verdict, "fix": got.fix, "look": got.look, "rows": rows}),
            &c["r"],
            &format!("plainReport({})", c["rep"]),
        );
    }
    for c in o["rot"].as_array().unwrap() {
        let g = |i: usize| c[i].as_u64().unwrap() as u32;
        assert_eq!(rot_key(g(0), g(1), g(2)), c[3].as_str().unwrap());
    }
}

fn cube(lo: f64, hi: f64) -> Vec<[P3; 3]> {
    let p = |i: u8, j: u8, k: u8| [if i == 0 { lo } else { hi }, if j == 0 { lo } else { hi }, if k == 0 { lo } else { hi }];
    let quads = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0)],
        [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
    ];
    quads.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect()
}
fn volume(t: &[[P3; 3]]) -> f64 {
    t.iter()
        .map(|[a, b, c]| {
            (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
        })
        .sum()
}

#[test]
fn booleans_by_hand() {
    // two 2-unit boxes overlapping in a 1-unit box: union 8 + 8 − 1 = 15, first minus second 8 − 1 = 7
    let (a, b) = (cube(0.0, 2.0), cube(1.0, 3.0));
    let u = boolean_tris(&[a.clone(), b.clone()], &[], "union").unwrap();
    assert!((volume(&u) - 15.0).abs() < 1e-4, "union volume {}", volume(&u));
    let d = boolean_tris(std::slice::from_ref(&a), std::slice::from_ref(&b), "subtract").unwrap();
    assert!((volume(&d) - 7.0).abs() < 1e-4, "subtract volume {}", volume(&d));
    // a box minus itself leaves nothing; a box with a side missing is not a volume
    assert_eq!(boolean_tris(std::slice::from_ref(&a), std::slice::from_ref(&a), "subtract").unwrap_err(), BoolError::Empty);
    let open: Vec<[P3; 3]> = a.iter().skip(2).copied().collect();
    assert_eq!(boolean_tris(&[open], &[], "union").unwrap_err(), BoolError::Open);
    // join_overlaps: pieces are the triangles joined by edges; two separate welded boxes that overlap
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for t in a.iter().chain(b.iter()) {
        for p in t {
            indices.push((positions.len() / 3) as u32);
            positions.extend_from_slice(p);
        }
    }
    let mesh = cc_io_m3d::print3d::weld(&Mesh { positions, indices, colors: None, degenerate: 0.0 }, 1e-4);
    let j = join_overlaps(&mesh).unwrap();
    assert!((volume(&j) - 15.0).abs() < 1e-4, "joinOverlaps volume {}", volume(&j));
}

#[test]
fn check_job_is_the_check_with_the_bed() {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for t in cube(0.0, 10.0).iter() {
        for p in t {
            indices.push((positions.len() / 3) as u32);
            positions.extend_from_slice(p);
        }
    }
    let mesh = cc_io_m3d::print3d::weld(&Mesh { positions, indices, colors: None, degenerate: 0.0 }, 1e-4);
    let fits = print_check_job(&mesh, Some([220.0, 220.0, 250.0]));
    let small = print_check_job(&mesh, Some([5.0, 5.0, 5.0]));
    let kinds = |r: &cc_io_m3d::print3d::Report| -> Vec<String> {
        r.value["warnings"].as_array().unwrap().iter().map(|w| w["kind"].as_str().unwrap_or("").to_string()).collect()
    };
    assert!(!kinds(&fits).contains(&"bed".to_string()), "a 10 mm box fits a 220 mm bed: {:?}", kinds(&fits));
    assert!(kinds(&small).contains(&"bed".to_string()), "a 10 mm box does not fit a 5 mm bed: {:?}", kinds(&small));
}
