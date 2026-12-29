//! laser/laser-rotary.js and laser/laser-register.js against the 0.17.0 JS: `tests/data/laser_small_oracle.json` was written by
//! `tests/data/laser_small_oracle.mjs` (node, the JS as released); numbers are compared to 1e-9 (relative).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser_register::*;
use cc_part::laser_rotary::{Pt as RPt, mm_per_turn_from_test, rotary_move, rotary_stats};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/laser_small_oracle.json");

fn n(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("NaN")
    } else if x > 0.0 {
        json!("Infinity")
    } else {
        json!("-Infinity")
    }
}
fn deq(path: &str, a: &Value, b: &Value) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: JS {x} vs Rust {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                deq(&format!("{path}[{i}]"), p, q);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                deq(&format!("{path}.{k}"), &x[k], &y[k]);
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn pts(v: &[Pt]) -> Value {
    Value::Array(v.iter().map(|p| json!({"x": n(p.x), "y": n(p.y)})).collect())
}

#[test]
fn rotary_matches_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let machines = [
        json!({}),
        json!({"rotary": null}),
        json!({"rotary": {"kind": "chuck", "axis": "x", "mmPerTurn": 120, "objectDia": 40}}),
        json!({"rotary": {"kind": "roller", "axis": "y", "rollerDia": 50, "mmPerTurn": 360}}),
        json!({"rotary": {"kind": "chuck", "axis": "y", "mmPerTurn": 120, "objectDia": 0}}),
        json!({"rotary": {"kind": "roller", "axis": "q", "rollerDia": 30, "mmPerTurn": 90}}),
    ];
    let moves = [
        ((0.0, 0.0), (10.0, 5.0), 1000.0),
        ((3.0, 3.0), (3.0, 3.0), 500.0),
        ((0.0, 0.0), (0.0, 20.0), 800.0),
        ((5.0, 1.0), (-7.0, 9.0), 1200.0),
    ];
    for (i, m) in machines.iter().enumerate() {
        let got: Vec<Value> = moves
            .iter()
            .map(|(a, b, f)| {
                let r = rotary_move(m, RPt { x: a.0, y: a.1 }, RPt { x: b.0, y: b.1 }, *f);
                json!({"x": n(r.x), "y": n(r.y), "feed": n(r.feed)})
            })
            .collect();
        deq(&format!("move {i}"), &d["rotaryMove"][i], &Value::Array(got));
    }
    let boxes = [None, Some((0.0, 0.0, 100.0, 40.0)), Some((-10.0, 5.0, 150.0, 300.0)), Some((0.0, 0.0, 0.0, 0.0))];
    for (i, m) in machines.iter().enumerate() {
        let got: Vec<Value> = boxes.iter().map(|b| { let r = rotary_stats(m, *b); json!({"k": n(r.k), "circumference": n(r.circumference), "covered": n(r.covered), "degrees": n(r.degrees), "wraps": r.wraps}) }).collect();
        deq(&format!("stats {i}"), &d["rotaryStats"][i], &Value::Array(got));
    }
    let got: Vec<Value> =
        [(100.0, 90.0), (100.0, 0.0), (50.0, -3.0), (10.0, 360.0)].iter().map(|(s, g)| n(mm_per_turn_from_test(*s, *g))).collect();
    deq("fromTest", &d["fromTest"], &Value::Array(got));
}

#[test]
fn register_matches_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let pairs = [
        ([0.0, 0.0], [100.0, 0.0], [10.0, 20.0], [110.0, 20.0]),
        ([0.0, 0.0], [100.0, 0.0], [10.0, 20.0], [10.0, 120.0]),
        ([0.0, 0.0], [100.0, 0.0], [0.0, 0.0], [-100.0, 0.0]),
        ([0.0, 0.0], [100.0, 50.0], [5.0, 5.0], [104.0, 57.0]),
        ([0.0, 0.0], [10.0, 0.0], [0.0, 0.0], [100.0, 0.0]),
        ([0.0, 0.0], [100.0, 0.0], [3.0, 3.0], [3.2, 3.2]),
        ([10.0, 10.0], [60.0, 80.0], [-5.0, 3.0], [90.0, 40.0]),
        ([0.0, 0.0], [100.0, 0.0], [0.0, 0.0], [0.0, 50.0]),
        ([0.0, 0.0], [0.0, 100.0], [0.0, 0.0], [100.0, 0.0]),
    ];
    let mut k = 0;
    for (a1, a2, b1, b2) in pairs {
        for sc in [false, true] {
            let want = &d["fit"][k];
            k += 1;
            let name = format!("fit {k}");
            match register_fit(a1, a2, b1, b2, sc) {
                FitResult::No { code, drawn, measured } => {
                    deq(&name, &want["fit"], &json!({"ok": false, "code": code, "drawn": n(drawn), "measured": n(measured)}))
                }
                FitResult::Ok(f) => {
                    deq(
                        &name,
                        &want["fit"],
                        &json!({"ok": true, "angle": n(f.angle), "drawn": n(f.drawn), "measured": n(f.measured), "percent": n(f.percent), "s": n(f.s)}),
                    );
                    let m: Vec<Pt> =
                        [(0.0, 0.0), (10.0, 20.0), (-5.0, 7.5), (100.0, 100.0)].iter().map(|(x, y)| f.map(Pt { x: *x, y: *y })).collect();
                    deq(&format!("{name} map"), &want["mapped"], &pts(&m));
                    let b: Vec<Pt> =
                        [(0.0, 0.0), (10.0, 20.0), (-5.0, 7.5)].iter().map(|(x, y)| f.unmap(f.map(Pt { x: *x, y: *y }))).collect();
                    deq(&format!("{name} back"), &want["back"], &pts(&b));
                    deq(&format!("{name} comments"), &want["comments"], &json!(register_comments(&f)));
                }
            }
        }
    }
    let p = |x: f64, y: f64, b: Option<f64>| match b {
        Some(b) => json!({"x": x, "y": y, "b": b}),
        None => json!({"x": x, "y": y}),
    };
    let shapes = vec![
        json!({"loops": [[p(0.0, 0.0, None), p(100.0, 0.0, None), p(100.0, 50.0, None), p(0.0, 50.0, None)]]}),
        json!({"closed": false, "loops": [[p(0.0, 0.0, None), p(50.0, 0.0, None), p(50.0, 30.0, None)]]}),
        json!({"loops": [[p(0.0, 0.0, Some(1.0)), p(20.0, 0.0, Some(1.0))]]}),
        json!({"loops": [[p(5.0, 5.0, None), p(9.0, 5.0, None), p(9.0, 9.0, None), p(5.0, 9.0, None)]]}),
        json!({"closed": false, "loops": [[p(0.0, 0.0, None), p(10.0, 10.0, None)], [p(0.0, 10.0, None), p(10.0, 0.0, None)]]}),
        json!({"closed": false, "loops": [[p(0.0, 0.0, None), p(10.0, 0.0, None)], [p(20.0, 20.0, None), p(25.0, 22.0, None)], [p(5.0, -5.0, None), p(5.0, 5.0, None)]]}),
        json!({"loops": [[p(0.0, 0.0, Some(0.4)), p(40.0, 0.0, None), p(40.0, 40.0, Some(-0.3)), p(0.0, 40.0, None)]]}),
        json!({"closed": false, "loops": [[p(0.0, 0.0, Some(0.5)), p(30.0, 0.0, None)]]}),
        json!({"closed": false, "loops": [[p(0.0, 0.0, None), p(60.0, 0.0, None)], [p(1.0, 1.0, None)], "x"]}),
        json!({"loops": [[p(0.0, 0.0, None), p(30.0, 0.0, None), p(30.0, 3.0, Some(2.0)), p(0.0, 3.0, None)]]}),
        json!({}),
        json!({"loops": "x"}),
    ];
    for (i, s) in shapes.iter().enumerate() {
        deq(&format!("shape {i}"), &d["shapes"][i], &pts(&mark_points(&json!([s]))));
    }
    deq("shapesAll", &d["shapesAll"], &pts(&mark_points(&Value::Array(shapes[..10].to_vec()))));
    deq("shapesNone 0", &d["shapesNone"][0], &pts(&mark_points(&Value::Null)));
    deq("shapesNone 1", &d["shapesNone"][1], &pts(&mark_points(&json!([]))));
    let points = [Pt { x: 0.0, y: 0.0 }, Pt { x: 10.0, y: 10.0 }, Pt { x: 3.0, y: 4.0 }];
    for (i, (at, w)) in [((3.0, 3.0), 5.0), ((3.0, 3.0), 1.0), ((100.0, 100.0), 1000.0), ((0.0, 0.0), 0.0)].iter().enumerate() {
        let got = nearest_point(&points, Pt { x: at.0, y: at.1 }, *w).map_or(Value::Null, |q| json!({"x": n(q.x), "y": n(q.y)}));
        deq(&format!("nearest {i}"), &d["nearest"][i], &got);
    }
    let pl =
        |b: [f64; 4], o: f64| json!(mark_places((b[0], b[1], b[2], b[3]), o).iter().map(|p| json!([n(p[0]), n(p[1])])).collect::<Vec<_>>());
    deq("places 0", &d["places"][0], &pl([0.0, 0.0, 100.0, 50.0], 10.0));
    deq("places 1", &d["places"][1], &pl([5.0, -5.0, 10.0, 20.0], 3.0));
}
