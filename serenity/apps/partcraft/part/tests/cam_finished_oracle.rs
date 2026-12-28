//! cam-finished.js (0.17.0) against the JS: `tests/cam_finished_oracle.mjs` ran it under node and saved what it answered
//! (`tests/data/cam_finished_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_finished as fi;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_finished_oracle.json");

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
fn pts(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v)
        .iter()
        .map(|p| {
            let a = jv::arr(Some(p));
            [a[0].as_f64().unwrap_or(f64::NAN), a[1].as_f64().unwrap_or(f64::NAN)]
        })
        .collect()
}
fn opt_loop(v: Option<Vec<[f64; 2]>>) -> Value {
    v.map(|l| fi::loops_json(&[l]).as_array().and_then(|a| a.first().cloned()).unwrap_or(Value::Null)).unwrap_or(Value::Null)
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let shape = |k: &str| pts(ctx["shapes"].get(i[k].as_str().unwrap_or("")));
    Ok(match f {
        "unionOfTwo" => opt_loop(fi::union_of_two(&shape("a"), &shape("b"))),
        "inLoop" => {
            let q = pts(Some(&Value::Array(vec![i["q"].clone()])))[0];
            Value::Bool(fi::in_loop(&shape("a"), q))
        }
        "mergeHoles" => {
            let list: Vec<Vec<[f64; 2]>> = if i["list"] == "many" {
                (0..12)
                    .map(|k| {
                        (0..16)
                            .map(|m| {
                                [
                                    k as f64 * 4.0 + 3.0 * (2.0 * std::f64::consts::PI * m as f64 / 16.0 + 0.2).cos(),
                                    3.0 * (2.0 * std::f64::consts::PI * m as f64 / 16.0 + 0.2).sin(),
                                ]
                            })
                            .collect()
                    })
                    .collect()
            } else {
                jv::arr(i.get("list")).iter().map(|nm| pts(ctx["shapes"].get(nm.as_str().unwrap_or("")))).collect()
            };
            fi::loops_json(&fi::merge_holes(&list))
        }
        "pinHoles" => {
            let pins = match i.get("pins") {
                Some(Value::Array(_)) => pts(i.get("pins")),
                _ => Vec::new(),
            };
            let nn = if i.get("n").is_none() { 32.0 } else { n(&i, "n") };
            fi::loops_json(&fi::pin_holes(&pins, n(&i, "dia"), nn))
        }
        "usableView" => {
            let v = match i["n"].as_str().unwrap_or("") {
                "null" | "undefined" => None,
                "0" => None,
                k => ctx["views"].get(k),
            };
            Value::Bool(fi::usable_view(v))
        }
        "finishedParts" => {
            if i.get("pn").and_then(Value::as_str) == Some("undef") {
                return Ok(fi::finished_parts(&[], &jv::obj(vec![("min", jv::nums(&[0.0, 0.0, 0.0]))]), false));
            }
            let ps = jv::arr(ctx["paths"].get(i["pn"].as_str().unwrap_or(""))).to_vec();
            let stock = jv::obj(vec![("min", jv::nums(&[0.0, 0.0, n(&i, "z")]))]);
            fi::finished_parts(&ps, &stock, i["sheet"] == Value::Bool(true))
        }
        "onLoop" => {
            let (p, d) = fi::on_loop(&shape("n"), n(&i, "s"));
            jv::obj(vec![("p", jv::pt2(p)), ("dir", jv::pt2(d))])
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_finished_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let ctx = jv::obj(vec![("shapes", find("shapes")), ("views", find("views")), ("paths", find("paths"))]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "shapes" | "views" | "paths") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 340, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
