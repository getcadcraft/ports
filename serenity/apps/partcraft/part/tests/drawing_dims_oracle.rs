//! drawing-dims.js (0.17.0) model-free rules against the JS: `node tests/drawing_dims_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_dims_oracle.json`;
//! every case is replayed here and compared (floats at 1e-9, texts, flags and lists exactly).

use cc_part::drawing_dims_rows as w;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_dims_oracle.json");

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
fn f(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Null) | None => f64::NAN,
        Some(x) => jv::as_num(Some(x)).unwrap_or(f64::NAN),
    }
}
fn p2(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [f(a.first()), f(a.get(1))]
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [f(a.first()), f(a.get(1)), f(a.get(2))]
}
fn j2(p: [f64; 2]) -> Value {
    json!([p[0], p[1]])
}
fn lines(v: Option<&Value>) -> [[[f64; 2]; 2]; 2] {
    let a = jv::arr(v);
    let l = |i: usize| {
        let q = jv::arr(a.get(i));
        [p2(q.first()), p2(q.get(1))]
    };
    [l(0), l(1)]
}
fn none(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.get("$none").is_none())
}
fn words_json(x: &w::Words) -> Value {
    json!({"main": x.main, "upper": x.upper, "lower": x.lower})
}
fn placed_json(p: &w::Placed) -> Value {
    json!({"texts": p.texts, "box": p.boxed, "w": p.w, "h": p.h})
}
fn run(op: &str, a: &Value) -> Result<Value, String> {
    let g = |k: &str| a.get(k);
    let words = || w::Words::from_json(g("x").unwrap_or(&Value::Null));
    Ok(match op {
        "signed" => json!(w::signed(f(g("v")), g("dec").and_then(Value::as_i64))),
        "tolNum" => json!(w::tol_num(f(g("v")))),
        "fmtNum" => json!(w::fmt_num(f(g("v")), g("dec").and_then(Value::as_u64).map(|d| d as usize))),
        "textWidth" => jv::num(w::text_width(g("s").and_then(Value::as_str).unwrap_or(""), f(g("size")))),
        "isBasic" => json!(w::is_basic(g("m").unwrap_or(&Value::Null), none(g("g")))),
        "tolOfDim" => w::tol_of_dim(g("m").unwrap_or(&Value::Null), none(g("g"))).unwrap_or(Value::Null),
        "textLine" => json!(w::text_line(&words())),
        "boxedRow" => {
            let b = w::Words::from_json(&json!({"box": g("box")})).boxed.unwrap_or_default();
            let (width, parts) = w::boxed_row(&b, f(g("size")));
            json!({"w": width, "parts": parts.iter().map(|p| {
                let mut o = json!({"text": p.text, "u": p.u});
                if let Some(fr) = p.frame { jv::set(&mut o, "frame", json!({"x": fr[0], "y": fr[1], "w": fr[2], "h": fr[3]})); }
                o
            }).collect::<Vec<_>>()})
        }
        "frameCorners" => {
            let q = g("q").cloned().unwrap_or(Value::Null);
            let fr = q.get("frame").cloned().unwrap_or(Value::Null);
            let rot = if none(q.get("rot")).is_some() { f(q.get("rot")) } else { 0.0 };
            Value::Array(
                w::frame_corners(f(q.get("x")), f(q.get("y")), rot, [f(fr.get("x")), f(fr.get("y")), f(fr.get("w")), f(fr.get("h"))])
                    .iter()
                    .map(|p| j2(*p))
                    .collect(),
            )
        }
        "frameSegs" => Value::Array(w::frame_segs(jv::arr(g("texts"))).iter().map(|s| json!(s)).collect()),
        "textSize" => {
            let t = w::text_size(&words(), f(g("k")));
            json!({"w": t.w, "h": t.h, "mw": t.mw, "sw": t.sw})
        }
        "placeText" => placed_json(&w::place_text(&words(), p2(g("p")), f(g("rot")), f(g("k")))),
        "placeLevel" => {
            let (p, gap) = w::place_level(&words(), p2(g("c")), f(g("k")));
            let mut o = placed_json(&p);
            jv::set(&mut o, "gap", json!(gap));
            o
        }
        "outsideBox" => {
            let b = jv::arr(g("box"));
            Value::Array(
                w::outside_box(p2(g("a")), p2(g("b")), [f(b.first()), f(b.get(1)), f(b.get(2)), f(b.get(3))])
                    .iter()
                    .map(|s| json!([j2(s[0]), j2(s[1])]))
                    .collect(),
            )
        }
        "vertexOf" => w::vertex_of(lines(g("lines"))).map_or(Value::Null, j2),
        "angleOf" => w::angle_of(lines(g("lines")), p2(g("at")))
            .map_or(Value::Null, |r| json!({"x": j2(r.x), "u1": j2(r.u1), "u2": j2(r.u2), "value": r.value})),
        "flipAngle" => w::flip_angle(p2(g("off")), lines(g("lines"))).map_or(Value::Null, j2),
        "footOn" => {
            let l = jv::arr(g("line"));
            j2(w::foot_on(p2(g("p")), [p2(l.first()), p2(l.get(1))]))
        }
        "inPlane" => json!(w::in_plane(g("dir").filter(|x| !x.is_null()).map(|x| p3(Some(x))), p3(g("d")))),
        "facesPlane" => json!(w::faces_plane(g("dir").filter(|x| !x.is_null()).map(|x| p3(Some(x))), p3(g("d")))),
        "extrudeSpan" => w::extrude_span(g("f").unwrap_or(&Value::Null)).map_or(Value::Null, j2),
        other => return Err(format!("op not handled: {other}")),
    })
}

#[test]
fn drawing_dims_rules_match_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 500, "{} cases", cases.len());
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
