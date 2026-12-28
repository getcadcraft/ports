//! assembly.js (0.17.0) pure rows against the JS: `tests/asm_rows_oracle.mjs` ran them under node on chosen inputs (hostile ones
//! too), `node tests/asm_rows_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_rows_oracle.json`; every case is replayed and
//! compared (floats at 1e-9, texts and flags exactly; a JS NaN is a null in the JSON).

use cc_part::asm_rows as r;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/asm_rows_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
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
                    Some(w) => close(v, w, &format!("{path}.{k}"), bad),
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
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// A JS NaN is a null in the saved JSON; the Rust keeps it as a mark.
fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}

fn strs(v: Vec<String>) -> Value {
    Value::Array(v.into_iter().map(Value::String).collect())
}
fn m4(v: Option<&Value>) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in jv::arr(v).iter().enumerate().take(16) {
        m[i] = match x {
            Value::Null => f64::NAN,
            o => jv::as_num(Some(o)).unwrap_or(f64::NAN),
        };
    }
    m
}
fn list(v: Option<&Value>) -> Option<Vec<Value>> {
    v.map(|x| jv::arr(Some(x)).to_vec())
}

fn run(op: &str, a: &Value) -> Result<Value, String> {
    let asm = a.get("asm").unwrap_or(&Value::Null);
    let j = a.get("j").unwrap_or(&Value::Null);
    Ok(match op {
        "dofOf" => strs(r::dof_of(j)),
        "setupOf" => strs(r::setup_of(j)),
        "centeredFaces" => json!(r::centered_faces(j)),
        "flipOf" => jv::nums(&r::flip_of(j)),
        "usesJointXY" => json!(r::uses_joint_xy(asm)),
        "usesFlushFaces" => json!(r::uses_flush_faces(asm)),
        "usesWeldStandard" => json!(r::uses_weld_standard(asm)),
        "usesDrawingLines" => json!(r::uses_drawing_lines(asm)),
        "usesStackTurns" => json!(r::uses_stack_turns(asm)),
        "fileVersionIs46" => json!(r::uses_line_choices(asm) && !r::uses_stack_turns(asm)),
        "readLimitsSafe" => r::read_limits_safe(a.get("L").unwrap_or(&Value::Null), a.get("type").and_then(Value::as_str).unwrap_or(""))
            .unwrap_or(Value::Null),
        "rotVec" => jv::nums(&r::rot_vec(&m4(a.get("m")))),
        "loopJoints" | "tangentOnLoop" => {
            let js = list(a.get("joints"));
            if op == "tangentOnLoop" {
                json!(r::tangent_on_loop(asm, js.as_deref()))
            } else {
                let l = r::loop_joints(asm, js.as_deref());
                json!({"onLoop": l.on_loop, "group": l.group.iter().map(|(k, g)| json!([k, g])).collect::<Vec<_>>()})
            }
        }
        "loopPath" => {
            let mut up = r::Up::new();
            for (k, v) in a.get("up").and_then(Value::as_object).into_iter().flatten() {
                let p = jv::arr(Some(v));
                up.insert(k.clone(), (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().map(str::to_string)));
            }
            let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            strs(r::loop_path(&s("joint"), &s("a"), &s("b"), &up)?)
        }
        "unloadSig" => json!(r::unload_sig(asm)),
        "tieSig" => json!(r::tie_sig(asm)),
        "endsSig" => json!(r::ends_sig(j)),
        "valuesSig" => json!(r::values_sig(j)),
        "readMotionStudies" => {
            let ids: Vec<String> = jv::arr(a.get("instIds")).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            r::read_motion_studies(a.get("raw"), a.get("at"), &ids)
        }
        "cleanStudyName" => json!(r::clean_study_name(a.get("v"))),
        other => return Err(format!("op not handled: {other}")),
    })
}

#[test]
fn assembly_rows_match_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 600, "{} cases", cases.len());
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let got = run(op, &c["args"]);
        let label = format!("#{i} {op} {}", c["args"].to_string().chars().take(90).collect::<String>());
        match (c["out"].get("ok"), c["out"].get("err")) {
            (Some(w), _) => match got {
                Ok(g) => close(w, &plain(&g), &label, &mut bad),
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
