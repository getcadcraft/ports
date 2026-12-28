//! The stand-alone geometry of cam-flats.js (0.17.0) against the JS: `tests/cam_flats_oracle.mjs` ran floorArea, goodRuns,
//! splitWhere and outside under node (the model is a mock written with comparisons and arithmetic, rebuilt here from the same
//! formulas) and saved what they answered (`tests/data/cam_flats_oracle.json`); every case is replayed and compared, numbers at
//! 1e-9 (relative).

use cc_part::cam_flats as fl;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_flats_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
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

/// The oracle's spelling back to values: "$NaN" … to numbers.
fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn loops_json(l: &[Vec<Value>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.clone())).collect())
}
fn pieces_json(p: &[fl::Piece]) -> Value {
    Value::Array(p.iter().map(|x| jv::obj(vec![("prim", x.prim.clone()), ("good", Value::Bool(x.good))])).collect())
}
fn height(name: &str) -> fn(f64, f64) -> f64 {
    match name {
        "corner" => |x, y| if x < 0.0 || y > 20.0 { 9.0 } else { f64::NEG_INFINITY },
        "pocket" => |x, y| if x < 0.0 || x > 30.0 || y < 0.0 || y > 20.0 { 9.0 } else { f64::NEG_INFINITY },
        "island" => |_, _| f64::NEG_INFINITY,
        "ring" => |x, y| {
            if x < 0.0 || x > 40.0 || y < 0.0 || y > 30.0 || (x > 12.0 && x < 28.0 && y > 8.0 && y < 22.0) {
                9.0
            } else {
                f64::NEG_INFINITY
            }
        },
        "round" => |x, y| if (x - 20.0) * (x - 20.0) + (y - 20.0) * (y - 20.0) > 144.0 { 7.0 } else { f64::NEG_INFINITY },
        "step" => |x, y| {
            if x < 0.0 {
                2.01
            } else if y > 20.0 {
                2.2
            } else if x > 30.0 {
                5.0
            } else {
                f64::NEG_INFINITY
            }
        },
        "leftwall" => |x, _| if x < 0.0 { 4.0 } else { f64::NEG_INFINITY },
        "lshape" => |x, y| {
            if x > 10.0 && y > 10.0 {
                9.0
            } else if x < 0.0 {
                9.0
            } else {
                f64::NEG_INFINITY
            }
        },
        _ => |_, _| f64::NEG_INFINITY,
    }
}
fn good_u(name: &str) -> Box<dyn Fn(f64) -> bool> {
    match name {
        "all" => Box::new(|_| true),
        "none" => Box::new(|_| false),
        "half" => Box::new(|u| u < 0.5),
        "mid" => Box::new(|u| u > 0.3 && u < 0.7),
        "ends" => Box::new(|u| u < 0.2 || u > 0.8),
        "thirds" => Box::new(|u| ((u * 3.0).floor() % 2.0) == 0.0),
        _ => Box::new(|u| u < 0.0000001),
    }
}
fn good_p(name: &str) -> Box<dyn Fn([f64; 2]) -> bool> {
    match name {
        "all" => Box::new(|_| true),
        "none" => Box::new(|_| false),
        "left" => Box::new(|q| q[0] < 15.0),
        "band" => Box::new(|q| q[1] > 5.0 && q[1] < 15.0),
        _ => Box::new(|q| (q[0] - 10.0).powi(2) + (q[1] - 10.0).powi(2) > 16.0),
    }
}

fn answer(c: &Value, d: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "floorArea" => {
            let fl_in = &d["floors"][jv::s(&i, "fn")];
            let loops: Vec<Vec<Value>> = jv::arr(fl_in.get("loops")).iter().map(|l| jv::arr(Some(l)).to_vec()).collect();
            let h = height(jv::s(&i, "fn"));
            let r = fl::floor_area(n(fl_in, "z"), &loops, n(&i, "tol"), &h, n(&i, "d"));
            jv::obj(vec![
                ("z", jv::num(r.z)),
                ("loops", loops_json(&r.loops)),
                ("core", loops_json(&r.core)),
                ("open", Value::Array(r.open)),
            ])
        }
        "splitWhere" => pieces_json(&fl::split_where(&d["prims"][jv::s(&i, "pn")], &*good_u(jv::s(&i, "gn")), n(&i, "ds"))),
        "outside" => {
            let q = fl::outside(&d["prims"][jv::s(&i, "pn")], n(&i, "u"), n(&i, "off"));
            jv::pt2(q)
        }
        "goodRuns" => {
            let l = jv::arr(d["loops"].get(jv::s(&i, "ln"))).to_vec();
            let runs = fl::good_runs(&l, &*good_p(jv::s(&i, "gn")), n(&i, "ds"));
            Value::Array(
                runs.iter().map(|r| jv::obj(vec![("prims", Value::Array(r.prims.clone())), ("closed", Value::Bool(r.closed))])).collect(),
            )
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_flats_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let data = jv::obj(vec![("floors", find("floorsIn")), ("prims", find("primsIn")), ("loops", find("loopsG"))]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "floorsIn" | "primsIn" | "loopsG") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &data)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 150, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
