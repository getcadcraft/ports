//! `solidIndex` (clash.js) against the JS run under node. Oracle data: tests/data/solid_index_oracle.json, made with `node si.mjs`
//! (a script that imports app/clash.js, makes six sets of turned boxes, from none to 60, spread over 100 mm to 4000 km, and asks
//! for the candidate pairs, the solids near eight points and the solids within reach of eight boxes).

use cc_detail::clash::{Obb, SolidIndex};
use serde_json::Value;

fn v3(v: &Value) -> [f64; 3] {
    let n = |i: usize| v[i].as_f64().unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn ids(v: &Value) -> Vec<usize> {
    v.as_array().cloned().unwrap_or_default().iter().map(|x| x.as_u64().unwrap_or(9999) as usize).collect()
}

#[test]
fn the_index_finds_what_the_js_finds() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/solid_index_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 6);
    for r in &rows {
        let boxes: Vec<Obb> = r["boxes"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|b| Obb { c: v3(&b["c"]), ax: [v3(&b["ax"][0]), v3(&b["ax"][1]), v3(&b["ax"][2])], h: v3(&b["h"]) })
            .collect();
        let cell = r["opt"]["cell"].as_f64().unwrap_or(1000.0);
        let margin = r["opt"]["margin"].as_f64().unwrap_or(3.0);
        let ix = SolidIndex::new(&boxes, cell, margin);
        let want: Vec<(usize, usize)> = r["pairs"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|p| (p[0].as_u64().unwrap_or(0) as usize, p[1].as_u64().unwrap_or(0) as usize))
            .collect();
        assert_eq!(ix.pairs(), want, "pairs of {} boxes over {}", r["n"], r["spread"]);
        for q in r["near"].as_array().cloned().unwrap_or_default() {
            assert_eq!(ix.near(v3(&q["p"])), ids(&q["v"]), "near {}", q["p"]);
        }
        for q in r["within"].as_array().cloned().unwrap_or_default() {
            assert_eq!(ix.within(v3(&q["lo"]), v3(&q["hi"]), q["reach"].as_f64().unwrap_or(0.0)), ids(&q["v"]), "within {}", q["lo"]);
        }
    }
}

#[test]
fn every_overlapping_pair_is_a_candidate() {
    // clash_check now walks the index's pairs instead of every pair: nothing that overlaps (with contact tolerance `tol`) may be missed
    use cc_detail::clash::obb_overlap;
    let mut s: u64 = 4242;
    let mut rnd = move || {
        s = (s.wrapping_mul(1_103_515_245).wrapping_add(12_345)) % 2_147_483_648;
        s as f64 / 2_147_483_648.0
    };
    let tol = 0.5;
    let mut boxes = Vec::new();
    for _ in 0..80 {
        let a: f64 = rnd() * 3.0;
        let (c, n) = (a.cos(), a.sin());
        boxes.push(Obb {
            c: [(rnd() - 0.5) * 5000.0, (rnd() - 0.5) * 5000.0, (rnd() - 0.5) * 1000.0],
            ax: [[c, n, 0.0], [-n, c, 0.0], [0.0, 0.0, 1.0]],
            h: [100.0 + rnd() * 1500.0, 20.0 + rnd() * 200.0, 20.0 + rnd() * 200.0],
        });
    }
    let pairs: std::collections::HashSet<(usize, usize)> = SolidIndex::new(&boxes, 1000.0, tol + 1.0).pairs().into_iter().collect();
    let mut overlapping = 0;
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            if obb_overlap(&boxes[i], &boxes[j], tol) {
                overlapping += 1;
                assert!(pairs.contains(&(i, j)), "pair {i},{j} overlaps but is not a candidate");
            }
        }
    }
    assert!(overlapping > 10, "the test needs overlaps to mean anything: {overlapping}");
}
