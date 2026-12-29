//! laser/laser-geom.js (0.17.0) against the JS: `tests/data/laser_geom_oracle.mjs` ran every function under node on chosen and hostile
//! inputs and saved the cases (`tests/data/laser_geom_oracle.json`: function, arguments, result); each is replayed here and compared,
//! numbers at 1e-9 (relative). NaN and the infinities are the strings "NaN", "Infinity", "-Infinity" on both sides.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser_geom::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/laser_geom_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => panic!("not a number: {s}"),
        },
        _ => f64::NAN,
    }
}
fn out_num(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else if x == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(x)
    }
}
fn opt(v: &Value, d: f64) -> f64 {
    if v.is_null() { d } else { num(v) }
}
fn pt(v: &Value) -> Pt {
    Pt { x: num(&v["x"]), y: num(&v["y"]), b: if v["b"].is_null() { 0.0 } else { num(&v["b"]) } }
}
fn pts(v: &Value) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(pt).collect()
}
/// A loop given as a bare point list or as `{ pts, closed, fixed }`.
fn polys(v: &Value) -> Vec<Vec<Pt>> {
    v.as_array().unwrap().iter().map(|l| if l.is_array() { pts(l) } else { pts(&l["pts"]) }).collect()
}
fn lloops(v: &Value) -> Vec<LLoop> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|l| LLoop {
            pts: pts(&l["pts"]),
            closed: l["closed"].as_bool().unwrap_or(false),
            fixed: l["fixed"].as_bool().unwrap_or(false),
        })
        .collect()
}
fn jpt(p: &Pt) -> Value {
    json!({"x": out_num(p.x), "y": out_num(p.y)})
}
fn jpts(v: &[Pt]) -> Value {
    Value::Array(v.iter().map(jpt).collect())
}
fn jloops(v: &[Vec<Pt>]) -> Value {
    Value::Array(v.iter().map(|l| jpts(l)).collect())
}
fn jbox(b: &Box2) -> Value {
    json!({"x0": out_num(b.x0), "y0": out_num(b.y0), "x1": out_num(b.x1), "y1": out_num(b.y1)})
}
fn jnear(n: Option<Near>) -> Value {
    n.map_or(Value::Null, |n| json!({"dist": out_num(n.dist), "i": n.i, "t": out_num(n.t), "x": out_num(n.x), "y": out_num(n.y)}))
}
fn near_of(v: &Value) -> Near {
    Near { dist: num(&v["dist"]), i: v["i"].as_u64().unwrap() as usize, t: num(&v["t"]), x: num(&v["x"]), y: num(&v["y"]) }
}

fn run(c: &Value) -> (Value, Option<f64>) {
    let a = &c["args"];
    let fnname = c["fn"].as_str().unwrap();
    let v = match fnname {
        "flatten" => jpts(&flatten(&pts(&a[0]), a[1].as_bool().unwrap_or(false), opt(&a[2], 0.01))),
        "area" => out_num(area(&pts(&a[0]))),
        "bounds" => jbox(&bounds(&pts(&a[0]))),
        "length" => out_num(length(&pts(&a[0]), a[1].as_bool().unwrap_or(false))),
        "inside" => json!(inside(pt(&a[0]), &pts(&a[1]))),
        "depths" => json!(depths(&polys(&a[0]))),
        "rotate" => jpt(&rotate(pt(&a[0]), num(&a[1]))),
        "unrotate" => jpt(&unrotate(pt(&a[0]), num(&a[1]))),
        "hatch" => {
            let o = &a[1];
            let scans = hatch(&polys(&a[0]), opt(&o["interval"], 0.1), opt(&o["angle"], 0.0), opt(&o["offset"], 0.0));
            Value::Array(scans.iter().map(|s| json!({"y": out_num(s.y), "spans": s.spans.iter().map(|p| json!([out_num(p[0]), out_num(p[1])])).collect::<Vec<_>>()})).collect())
        }
        "orderPaths" => {
            let start = if a[1].is_null() { Pt::new(0.0, 0.0) } else { pt(&a[1]) };
            let o = order_paths(&lloops(&a[0]), start);
            Value::Array(
                o.iter()
                    .map(|l| {
                        let mut m = json!({"pts": jpts(&l.pts), "closed": l.closed});
                        if l.fixed {
                            m["fixed"] = json!(true);
                        }
                        m
                    })
                    .collect(),
            )
        }
        "nearestOnLoop" => jnear(nearest_on_loop(&pts(&a[0]), pt(&a[1]))),
        "rotateTo" => jpts(&rotate_to(&pts(&a[0]), &near_of(&a[1]))),
        "reverseLoop" => jpts(&reverse_loop(&pts(&a[0]))),
        "orient" => jpts(&orient(&pts(&a[0]), a[1].as_str().unwrap())),
        "walkLoop" => {
            let w = walk_loop(&pts(&a[0]), num(&a[1]));
            json!({"pts": jpts(&w.pts), "tangent": w.tangent.map_or(Value::Null, |t| jpt(&t))})
        }
        "startTangent" => jpt(&start_tangent(&pts(&a[0]))),
        "smoothStartTangent" => jpt(&smooth_start_tangent(&pts(&a[0]))),
        "holders" => json!(holders(pt(&a[0]), &lloops(&a[1]))),
        "scrapNormal" => jpt(&scrap_normal(pt(&a[0]), num(&a[1]), num(&a[2]))),
        "leadPoints" => jpts(&lead_points(
            pt(&a[0]),
            pt(&a[1]),
            pt(&a[2]),
            a[3].as_str().unwrap_or(""),
            num(&a[4]),
            a[5].as_bool().unwrap_or(false),
            opt(&a[6], 0.01),
        )),
        "crossesLoops" => json!(crosses_loops(&pts(&a[0]), &lloops(&a[1]), pt(&a[2]), opt(&a[3], 1e-6), a[4].as_bool().unwrap_or(false))),
        "loopsCross" => json!(loops_cross(&polys(&a[0]))),
        "offsetLoops" => {
            let o = &a[2];
            let mut work = 0.0;
            let r = offset_loops(
                &polys(&a[0]),
                num(&a[1]),
                opt(&o["tol"], 0.005),
                o["bothSides"].as_bool().unwrap_or(false),
                if o["meter"].as_bool().unwrap_or(false) { Some(&mut work) } else { None },
            );
            return (jloops(&r), if o["meter"].as_bool().unwrap_or(false) { Some(work) } else { None });
        }
        "leftRegion" => jloops(&left_region(&polys(&a[0]))),
        "regionParts" => Value::Array(
            region_parts(&polys(&a[0])).iter().map(|p| json!({"loops": jloops(&p.loops), "bothSides": p.both_sides})).collect(),
        ),
        "corners" => Value::Array(
            corners(&pts(&a[0]), opt(&a[1], 30.0))
                .iter()
                .map(|k| json!({"x": out_num(k.x), "y": out_num(k.y), "turn": out_num(k.turn)}))
                .collect(),
        ),
        "alongLoop" => out_num(along_loop(&pts(&a[0]), pt(&a[1]))),
        "pointAlong" => jpt(&point_along(&pts(&a[0]), num(&a[1]))),
        "freePlace" => {
            let bl: Vec<Blocked> = a[2]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| Blocked { s: num(&q["s"]), before: num(&q["before"]), after: num(&q["after"]) })
                .collect();
            free_place(num(&a[0]), num(&a[1]), &bl).map_or(Value::Null, out_num)
        }
        other => panic!("unknown function {other}"),
    };
    (v, None)
}

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}/{i}"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            // what the JS carries along on a path (here a `tag` of the test) is not modelled
            for (k, p) in x {
                match y.get(k) {
                    Some(q) => close(p, q, &format!("{path}/{k}"), bad),
                    None => bad.push(format!("{path}: key {k} missing")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) && k != "tag" {
                    bad.push(format!("{path}: key {k} only in the JS"));
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

#[test]
fn laser_geom_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert!(cases.len() > 600);
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let (got, work) = run(c);
        let name = format!("#{i} {}", c["fn"]);
        close(&got, &c["out"], &name, &mut bad);
        if let Some(w) = work {
            if (w - c["work"].as_f64().unwrap()).abs() > 1e-9 {
                bad.push(format!("{name}: work {w} != {}", c["work"]));
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}
