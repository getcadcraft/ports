//! `hatch.js` against the JS run under node. Oracle data: tests/data/hatch_oracle.json, made with `node ht.mjs > hatch_oracle.json`
//! (a script that imports app/hatch.js and runs cleanHatch / cleanHatchGap on hostile values, and hatchSegments / hatchPath on
//! 13 outlines (a donut with a cut-out, a concave one, a huge one that hits the line cap, a tiny one, rings with too few points)
//! for every hatch id and gaps 6, 10, 0, 1, 0.2, 7.3, 1000, -4, NaN and "8"; long answers are kept as count, a weighted sum of
//! all coordinates and the first and last line).

use cc_markup::hatch::*;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/hatch_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn rings(name: &str) -> Vec<Vec<[f64; 2]>> {
    let sq = |x: f64, y: f64, s: f64| vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]];
    match name {
        "square" => vec![sq(0.0, 0.0, 100.0)],
        "donut" => vec![sq(0.0, 0.0, 100.0), sq(30.0, 30.0, 40.0)],
        "tri" => vec![vec![[0.0, 0.0], [100.0, 0.0], [50.0, 90.0]]],
        "concave" => vec![vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [50.0, 20.0], [0.0, 100.0]]],
        "huge" => vec![sq(0.0, 0.0, 100000.0)],
        "tiny" => vec![sq(0.0, 0.0, 3.0)],
        "offset" => vec![sq(-37.3, 12.9, 55.5)],
        "twoRings" => vec![sq(0.0, 0.0, 40.0), sq(60.0, 60.0, 40.0)],
        "line2" => vec![vec![[0.0, 0.0], [10.0, 10.0]]],
        "empty" => vec![],
        "degenerate" => vec![vec![[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]],
        "diamond" => vec![vec![[50.0, 0.0], [100.0, 50.0], [50.0, 100.0], [0.0, 50.0]]],
        "star" => vec![vec![
            [50.0, 0.0],
            [61.0, 35.0],
            [98.0, 35.0],
            [68.0, 57.0],
            [79.0, 91.0],
            [50.0, 70.0],
            [21.0, 91.0],
            [32.0, 57.0],
            [2.0, 35.0],
            [39.0, 35.0],
        ]],
        _ => vec![],
    }
}

#[test]
fn clean_ids_and_gaps() {
    let o = oracle();
    assert!(HATCHES.contains(&"xcross"));
    for r in &list(&o["clean"]) {
        let v = if r["v"] == "@undef" { None } else { Some(r["v"].clone()) };
        let got = clean_hatch(v.as_ref());
        assert_eq!(got.as_deref().unwrap_or("@undef"), r["r"].as_str().unwrap_or("?"), "cleanHatch {}", r["v"]);
    }
    for r in &list(&o["gap"]) {
        let v = match &r["v"] {
            Value::String(s) if s == "@undef" => None,
            Value::String(s) if s == "@NaN" => Some(Value::Null), // JSON has no NaN: NaN and Infinity are not finite numbers either way
            Value::String(s) if s == "@Infinity" => Some(Value::Null),
            other => Some(other.clone()),
        };
        let got = clean_hatch_gap(v.as_ref());
        match r["r"].as_f64() {
            Some(w) => {
                if r["v"] == json!("@NaN") || r["v"] == json!("@Infinity") {
                    continue;
                }
                assert!(got.is_some_and(|g| near(g, w)), "cleanHatchGap {}: {got:?} vs {w}", r["v"]);
            }
            None => {
                if r["v"] == json!("@NaN") || r["v"] == json!("@Infinity") {
                    continue;
                }
                assert_eq!(got, None, "cleanHatchGap {}", r["v"]);
            }
        }
    }
}

#[test]
fn the_hatch_lines() {
    let o = oracle();
    let rows = list(&o["seg"]);
    assert!(rows.len() > 300);
    for r in &rows {
        let name = r["name"].as_str().unwrap_or("");
        let id = r["id"].as_str().unwrap_or("");
        let gap = match &r["gap"] {
            Value::String(s) if s == "@NaN" => f64::NAN,
            Value::String(s) => s.parse::<f64>().unwrap_or(f64::NAN),
            other => other.as_f64().unwrap_or(f64::NAN),
        };
        let segs = hatch_segments(&rings(name), id, gap);
        let tag = format!("{name} {id} gap {gap}");
        assert_eq!(segs.len() as f64, r["n"].as_f64().unwrap_or(-1.0), "{tag}: count");
        let sum: f64 = segs.iter().map(|s| s[0] + 2.0 * s[1] + 3.0 * s[2] + 5.0 * s[3]).sum();
        assert!(near(sum, r["sum"].as_f64().unwrap_or(f64::NAN)), "{tag}: sum {sum} vs {}", r["sum"]);
        if let Some(first) = r["first"].as_array() {
            for (i, w) in first.iter().enumerate() {
                assert!(near(segs[0][i], w.as_f64().unwrap_or(f64::NAN)), "{tag}: first[{i}]");
            }
            let last = r["last"].as_array().cloned().unwrap_or_default();
            for (i, w) in last.iter().enumerate() {
                assert!(near(segs[segs.len() - 1][i], w.as_f64().unwrap_or(f64::NAN)), "{tag}: last[{i}]");
            }
        }
        if let Some(all) = r["all"].as_array() {
            for (k, s) in all.iter().enumerate() {
                for i in 0..4 {
                    assert!(near(segs[k][i], s[i].as_f64().unwrap_or(f64::NAN)), "{tag}: line {k}[{i}]");
                }
            }
        }
        let p = hatch_path(&rings(name), id, gap);
        assert_eq!(p.len() as f64, r["pathN"].as_f64().unwrap_or(-1.0), "{tag}: path");
        assert!(p.iter().enumerate().all(|(i, c)| c.0 == if i % 2 == 0 { 'M' } else { 'L' }), "{tag}: M/L pairs");
    }
}
