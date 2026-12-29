//! intersection-corridor.js (0.17.0) `outerLoop` (and the `closeGaps` it calls) against the module run under Node:
//!   node ic_oracle.mjs > tests/data/intersection_corridor_oracle.json
//! (squares, crossings, T joints, loose tails, gaps closed and left, nested and separate figures, touching ends, overlaps,
//! empty and one-point input, more than 6000 pieces, a 400-piece ring).

mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::intersection_corridor::{Found, outer_loop};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn lines(v: &Value) -> Vec<Vec<P3>> {
    v.as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|l| {
            l.as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|p| P3 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0), z: p["z"].as_f64().unwrap_or(0.0) })
                .collect()
        })
        .collect()
}
fn trim(v: &Option<Vec<P3>>) -> Value {
    let Some(v) = v else { return Value::Null };
    let pj = |p: &P3| json!({ "x": p.x, "y": p.y, "z": p.z });
    if v.len() > 60 {
        let n = v.len();
        let sum: f64 = v.iter().map(|p| p.x + 2.0 * p.y + 3.0 * p.z).sum();
        json!({ "n": n, "first": v[..5].iter().map(pj).collect::<Vec<_>>(), "last": v[n - 5..].iter().map(pj).collect::<Vec<_>>(), "sum": sum })
    } else {
        Value::Array(v.iter().map(pj).collect())
    }
}

#[test]
fn outer_loops() {
    let o: Value = serde_json::from_str(include_str!("data/intersection_corridor_oracle.json")).expect("oracle");
    let inputs = o["inputs"].as_array().cloned().unwrap_or_default();
    for want in o["out"].as_array().cloned().unwrap_or_default() {
        let name = want["name"].as_str().unwrap_or("").to_string();
        let (ls, tol, join): (Vec<Vec<P3>>, f64, f64) = if name == "too-many" {
            ((0..6001).map(|i| vec![P3 { x: i as f64, y: 0.0, z: 0.0 }, P3 { x: i as f64, y: 1.0, z: 0.0 }]).collect(), 0.005, 0.0)
        } else {
            let inp = inputs.iter().find(|i| i["name"] == want["name"]).expect("input");
            (lines(&inp["lines"]), inp["tol"].as_f64().unwrap_or(0.005), inp["join"].as_f64().unwrap_or(0.0))
        };
        let mut found = Found::default();
        let r = outer_loop(&ls, tol, join, Some(&mut found));
        let gaps: Vec<Value> = found.gaps.iter().map(|g| json!({ "x": g.0, "y": g.1, "d": g.2 })).collect();
        let loose = if found.loose.len() > 60 {
            json!({ "n": found.loose.len() })
        } else {
            json!(found.loose.iter().map(|q| json!({ "x": q.0, "y": q.1 })).collect::<Vec<_>>())
        };
        assert_same(&want["loop"], &trim(&r), &format!("{name} loop"));
        assert_same(&want["gaps"], &json!(gaps), &format!("{name} gaps"));
        assert_same(&want["loose"], &loose, &format!("{name} loose"));
        // without `found` the loop is the same
        assert_same(&want["loop"], &trim(&outer_loop(&ls, tol, join, None)), &format!("{name} loop (no found)"));
    }
}
