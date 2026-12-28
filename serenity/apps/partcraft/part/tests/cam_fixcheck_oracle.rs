//! The fixture check of cam-fixtures.js (0.17.0) against the JS: `tests/cam_fixcheck_oracle.mjs` ran it under node (fixtures
//! and moves written with the JS's own Path recorder and segments) and saved what it answered
//! (`tests/data/cam_fixcheck_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative). The long
//! `red` lists of hit marks are compared through the summary the oracle made of them.

use cc_part::cam_fixcheck as fc;
use cc_part::cam_fixtures as fx;
use cc_part::cam_paths::segments_017;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_fixcheck_oracle.json");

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
fn sm(a: &[Value]) -> Value {
    let f: Vec<f64> = a.iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
    let mut wsum = 0.0;
    for (i, v) in f.iter().enumerate() {
        wsum += v * (i % 13) as f64;
    }
    jv::obj(vec![
        ("n", jv::unum(f.len())),
        ("sum", jv::num(f.iter().fold(0.0, |s, v| s + v))),
        ("wsum", jv::num(wsum)),
        ("head", jv::nums(&f[..f.len().min(6)])),
        ("tail", jv::nums(&f[f.len().saturating_sub(6)..])),
    ])
}
fn slim(r: &Value) -> Value {
    let mut out = r.clone();
    let red: Vec<Value> = jv::arr(r.get("red")).to_vec();
    jv::set(&mut out, "red", sm(&red));
    out
}
fn raw_fixtures_of(inputs: &Value, name: &str) -> Vec<Value> {
    jv::arr(inputs["fixSpecs"].get(name)).iter().map(|s| fx::new_fixture(jv::s(s, "kind"), jv::s(s, "id"), s.get("more"))).collect()
}
fn path_of(inputs: &Value, pn: &str, id: &str, ty: &str, tn: &str, extra: Option<&Value>) -> Value {
    let mut p = jv::obj(vec![
        ("op", jv::obj(vec![("id", id.into()), ("type", ty.into()), ("name", id.into())])),
        ("tool", inputs["tools"][tn].clone()),
        ("moves", inputs["moves"][pn].clone()),
        ("warnings", Value::Array(vec![])),
    ]);
    if let Some(Value::Object(m)) = extra {
        for (k, v) in m {
            jv::set(&mut p, k, v.clone());
        }
    }
    p
}
fn segs(p: &Value, at: Option<&Value>) -> Vec<Value> {
    segments_017(std::slice::from_ref(p), at).unwrap_or_default()
}
fn origin_of(i: &Value) -> [f64; 3] {
    i.get("origin").map_or([0.0; 3], |o| {
        let a = jv::arr(Some(o));
        let g = |k: usize| jv::as_num(a.get(k)).unwrap_or(0.0);
        [g(0), g(1), g(2)]
    })
}
fn words(r: &Value) -> Value {
    Value::Array(fc::fixture_warnings(r).into_iter().map(Value::String).collect())
}

fn answer(c: &Value, inputs: &Value, prog_spec: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "fixtureRefusal" => fc::fixture_refusal(&i["study"]).map_or(Value::Null, |s| Value::String(s.to_string())),
        "checkFixtureMoves" => {
            let (fname, pn, tn) = (jv::s(&i, "fn"), jv::s(&i, "pn"), jv::s(&i, "tn"));
            let fixtures = if fname == "none" { Vec::new() } else { fx::obstacles(&raw_fixtures_of(inputs, fname), origin_of(&i)) };
            let p = path_of(inputs, pn, "o1", "pocket", tn, None);
            let cap = if i.get("cap").is_some() { n(&i, "cap") as usize } else { fx::FIXTURE_SAMPLE_CAP };
            let r = fc::check_fixture_moves(&inputs["tools"][tn], &fixtures, &segs(&p, None), cap);
            jv::obj(vec![("r", slim(&r)), ("warns", words(&r))])
        }
        "fixtureWarnings" => {
            let r = if jv::s(&i, "r") == "plain" {
                jv::obj(vec![("list", Value::Array(vec![])), ("reason", "tilted".into()), ("capped", jv::num(0.75))])
            } else {
                let h = |id: &str, name: &str, at: [f64; 3], depth: f64, part: &str, fast: Option<bool>| {
                    let mut o = jv::obj(vec![
                        ("id", id.into()),
                        ("name", name.into()),
                        ("at", jv::pt3(at)),
                        ("depth", jv::num(depth)),
                        ("part", part.into()),
                    ]);
                    if let Some(b) = fast {
                        jv::set(&mut o, "fast", Value::Bool(b));
                    }
                    o
                };
                jv::obj(vec![
                    (
                        "list",
                        Value::Array(vec![
                            h("a", "Vise", [1.005, 2.5, -3.14159], 0.126, "shank", Some(true)),
                            h("b", "Clamp", [0.0, 0.0, 0.0], 1.0, "holder", Some(false)),
                            h("c", "Block", [0.0, 0.0, 0.0], 1.0, "cutter", None),
                        ]),
                    ),
                    ("capped", jv::num(2.345)),
                ])
            };
            words(&r)
        }
        "checkProgramFixtures" => {
            let spec: Vec<Value> = jv::arr(prog_spec.get(jv::s(&i, "pn"))).to_vec();
            let mut paths: Vec<Value> = spec
                .iter()
                .map(|e| {
                    let a = jv::arr(Some(e));
                    let s = |k: usize| a.get(k).and_then(Value::as_str).unwrap_or("");
                    path_of(inputs, s(0), s(1), s(2), s(3), a.get(4))
                })
                .collect();
            let fname = jv::s(&i, "fn");
            let fixtures = if fname == "none" { Vec::new() } else { raw_fixtures_of(inputs, fname) };
            let refused = i.get("refused").and_then(Value::as_str);
            fc::check_program_fixtures(&mut paths, &fixtures, [0.0; 3], refused, &|p, at| segs(p, at));
            Value::Array(
                paths
                    .iter()
                    .map(|p| {
                        let fixture = p.get("fixture").map_or(Value::String("$undef".into()), slim);
                        jv::obj(vec![("id", p["op"]["id"].clone()), ("fixture", fixture), ("warnings", p["warnings"].clone())])
                    })
                    .collect(),
            )
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_fixcheck_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let (inputs, prog_spec) = (find("inputs"), find("progSpec"));
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "inputs" | "progSpec") {
            continue;
        }
        checked += 1;
        let mut expect = dec(c.get("out").unwrap_or(&Value::Null));
        // a path the JS did not touch has no `fixture`: dec() drops it from the expected side, so it is listed as "$undef" here
        if fname == "checkProgramFixtures" {
            if let Some(Value::Array(a)) = expect.get_mut("ok") {
                for p in a.iter_mut() {
                    if p.get("fixture").is_none() {
                        jv::set(p, "fixture", Value::String("$undef".into()));
                    }
                }
            }
        }
        match (expect.get("error"), answer(c, &inputs, &prog_spec)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 120, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
