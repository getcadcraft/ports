//! swmacro.js (0.17.0) text and geometry helpers against the JS: `node tests/swmacro_oracle.mjs <partcraft-0.17.0>/app > tests/data/swmacro_oracle.json`;
//! every case is replayed here and compared (floats at 1e-9, texts, flags and lists exactly).

use cc_part::jv;
use cc_part::swmacro_rows as w;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/swmacro_oracle.json");

fn close(a: &Value, c: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, c) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(o) => close(v, o, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        _ => {
            if a != c {
                bad.push(format!("{path}: {a} != {c}"));
            }
        }
    }
}
fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}
fn s(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}
fn pt(p: Option<[f64; 3]>) -> Value {
    p.map_or(Value::Null, |p| Value::Array(p.iter().map(|x| jv::num(*x)).collect()))
}
fn rg_of(a: &Value) -> Option<&Value> {
    a.get("rgv").filter(|x| !x.is_null() && x.get("$undef").is_none())
}
fn test_fn(t: &Value) -> Box<dyn Fn(&Value, usize) -> bool + '_> {
    let kind = s(t.get(0));
    let want = t.get(1).cloned().unwrap_or(Value::Null);
    match kind.as_str() {
        "name" => Box::new(move |f, _| f.get("name") == Some(&want)),
        "type" => Box::new(move |f, _| f.get("type") == Some(&want)),
        "index" => Box::new(move |_, i| want.as_u64() == Some(i as u64)),
        _ => Box::new(|_, _| true),
    }
}
fn frame_json(f: Option<cc_part::vec::Frame>) -> Value {
    f.map_or(Value::Null, |f| f.to_json())
}
fn run(op: &str, a: &Value) -> Result<Value, String> {
    Ok(match op {
        "swName" => json!(w::sw_name(&s(a.get("s")))),
        "swNameRaw" => {
            // `String(s || '')`: only the falsy values differ from the text itself
            let t = match a.get("v") {
                Some(Value::String(t)) => t.clone(),
                Some(Value::Bool(true)) => "true".to_string(),
                Some(Value::Number(n)) if n.as_f64() != Some(0.0) => n.to_string(),
                Some(Value::Array(_)) => String::new(),
                _ => String::new(),
            };
            json!(w::sw_name(&t))
        }
        "cp1252" => json!(w::cp1252(&s(a.get("s")))),
        "toCp1252" => json!(w::to_cp1252(&s(a.get("s")))),
        "balancedInside" => json!(w::balanced_inside(&s(a.get("s")))),
        "in1252" => json!(s(a.get("ch")).chars().next().is_some_and(w::in1252)),
        "faceNameOf" => json!(w::face_name_of(a.get("ref").unwrap_or(&Value::Null))),
        "frameOfSketch" => {
            let c = a.get("ctx").cloned().unwrap_or(Value::Null);
            let mk = |fr: Option<&Value>| fr.map(|m| json!({"frames": m}));
            let regen = mk(c.get("regen"));
            let ats: Vec<Option<Value>> = (0..8).map(|i| mk(c.get("at").and_then(|m| m.get(i.to_string())))).collect();
            let at = |i: usize| ats.get(i).and_then(Option::as_ref);
            let ctx = w::Ctx { regen: regen.as_ref(), at: &at };
            let i = a.get("i").and_then(Value::as_u64).unwrap_or(0) as usize;
            frame_json(w::frame_of_sketch(a.get("f").unwrap_or(&Value::Null), i, &ctx)?)
        }
        "facePoint" => pt(w::face_point(rg_of(a), &*test_fn(a.get("test").unwrap_or(&Value::Null)))),
        "edgePoint" => pt(w::edge_point(rg_of(a), a.get("ref").unwrap_or(&Value::Null))),
        "faceRefPoint" => pt(w::face_ref_point(rg_of(a), a.get("ref").unwrap_or(&Value::Null))?),
        "nearestBy" => {
            let list: Vec<[f64; 3]> = jv::arr(a.get("list"))
                .iter()
                .map(|p| {
                    let q = jv::arr(Some(p));
                    let n = |i: usize| q.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
                    [n(0), n(1), n(2)]
                })
                .collect();
            let at = a.get("at").filter(|x| !x.is_null()).map(|x| {
                let q = jv::arr(Some(x));
                let n = |i: usize| q.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN);
                [n(0), n(1), n(2)]
            });
            pt(w::nearest_by(&list, at, &|p| *p).copied())
        }
        other => return Err(format!("op not handled: {other}")),
    })
}

#[test]
fn swmacro_helpers_match_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 300, "{} cases", cases.len());
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = c["args"].clone();
        let label = format!("#{i} {op} {}", args.to_string().chars().take(120).collect::<String>());
        let got = run(op, &args);
        match (c["out"].get("ok"), c["out"].get("err")) {
            (Some(want), _) => match got {
                Ok(g) => close(want, &plain(&g), &label, &mut bad),
                Err(e) => bad.push(format!("{label}: the JS answered, the Rust refused: {e}")),
            },
            (None, Some(e)) => match got {
                Err(g) if Some(g.as_str()) == e.as_str() => {}
                Err(g) => bad.push(format!("{label}: error text {g:?} != {e}")),
                Ok(g) => bad.push(format!("{label}: the JS refused ({e}), the Rust answered {g}")),
            },
            _ => bad.push(format!("{label}: no answer in the oracle")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ; first ones:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
