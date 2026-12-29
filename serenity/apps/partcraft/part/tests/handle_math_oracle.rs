//! handle-math.js (0.17.0) against the JS: `node tests/handle_math_oracle.mjs <partcraft-0.17.0>/app > tests/data/handle_math_oracle.json`.
//! The oracle is a table of calls `{ fn, args, out }`; `undefined` arguments are saved as null.

mod p1common;

use cc_part::handle_math as h;
use cc_part::jv;
use cc_part::vec::Frame;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/handle_math_oracle.json");

/// The saved "NaN"/"Inf" spellings back to the Rust marks.
fn un(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn num(v: &Value) -> f64 {
    jv::as_num(Some(v)).unwrap_or(f64::NAN)
}
fn opt(v: &Value) -> Option<&Value> {
    if v.is_null() { None } else { Some(v) }
}
fn v3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn frame(v: &Value) -> Option<Frame> {
    if v.is_null() { None } else { Some(Frame::from_json(v)) }
}
fn p3(p: [f64; 3]) -> Value {
    jv::pt3(p)
}
fn ob(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}

#[test]
fn handle_math_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let calls = root["calls"].as_array().expect("calls");
    let mut bad = Vec::new();
    let mut done = 0;
    for (i, c) in calls.iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let name = c["fn"].as_str().unwrap_or("");
        let a: Vec<Value> = c["args"].as_array().map_or_else(Vec::new, |x| x.iter().map(un).collect());
        let arg = |k: usize| a.get(k).cloned().unwrap_or(Value::Null);
        let got: Value = match name {
            "profileMiddle" => ob(h::profile_middle(opt(&arg(0))).map(|m| json!([m[0], m[1]]))),
            "extrudeHandle" => ob(h::extrude_handle(&arg(0), frame(&arg(1)).as_ref(), opt(&arg(2)))),
            "revolveHandle" => ob(h::revolve_handle(&arg(0), opt(&arg(1)), frame(&arg(2)).as_ref(), opt(&arg(3)))),
            "shapeHandle" => ob(h::shape_handle(&arg(0), frame(&arg(1)).as_ref())),
            "draftHandle" => ob(h::draft_handle(&arg(0), &arg(1))),
            "patternHandle" => ob(h::pattern_handle(&arg(0), opt(&arg(1)), &arg(2))),
            "patternExtraHandles" => Value::Array(h::pattern_extra_handles(&arg(0), opt(&arg(1)), &arg(2))),
            "countHandle" => ob(h::count_handle(&arg(0), opt(&arg(1)), &arg(2))),
            "splitHandle" => ob(h::split_handle(&arg(0), &arg(1), opt(&arg(2)))),
            "offsetfaceHandle" => ob(h::offsetface_handle(&arg(0), &arg(1), opt(&arg(2)).map(v3))),
            "movefaceHandle" => ob(h::moveface_handle(&arg(0), &arg(1))),
            "scalefaceHandles" => Value::Array(h::scaleface_handles(&arg(0), &arg(1))),
            "sizeHandles" => Value::Array(h::size_handles(&arg(0), &arg(1))),
            "handleTip" => p3(h::handle_tip(&arg(0), opt(&arg(1)).map(num))),
            "dragSize" => jv::num(h::drag_size(&arg(0), num(&arg(1)), num(&arg(2)), num(&arg(3)))),
            "dragExtrude" => jv::num(h::drag_extrude(&arg(0), num(&arg(1)), num(&arg(2)), num(&arg(3)))),
            "dragOffset" => jv::num(h::drag_offset(&arg(0), num(&arg(1)), num(&arg(2)), num(&arg(3)))),
            "dragDraft" => {
                jv::num(h::drag_draft(&arg(0), num(&arg(1)), num(&arg(2)), num(&arg(3)), num(&arg(4)), jv::truthy(opt(&arg(5)))))
            }
            "dragRevolve" => jv::num(h::drag_revolve(&arg(0), num(&arg(1)), v3(&arg(2)), v3(&arg(3)), opt(&arg(4)).map(num))),
            "axisParam" => ob(h::axis_param(v3(&arg(0)), v3(&arg(1)), v3(&arg(2)), v3(&arg(3))).map(jv::num)),
            "niceStep" => jv::num(h::nice_step(num(&arg(0)))),
            "turn" => {
                let ax = arg(1);
                p3(h::turn(v3(&arg(0)), v3(&ax["o"]), v3(&ax["d"]), num(&arg(2))))
            }
            "wheelStep" => {
                let o = arg(2);
                let flag = |k: &str| jv::is_true(o.get(k));
                let st = |k: &str| o.get(k).and_then(|x| jv::as_num(Some(x)));
                jv::num(h::wheel_step(&arg(0), num(&arg(1)), flag("shift"), flag("ctrl"), st("lengthStep"), st("angleStep")))
            }
            "isAngleHandle" => json!(h::is_angle_handle(&arg(0))),
            "applyWheel" => jv::num(h::apply_wheel(&arg(0), num(&arg(1)), opt(&arg(2)).map_or(0.0, num))),
            "isWheelLength" => json!(h::is_wheel_length(a.first())),
            "isWheelAngle" => json!(h::is_wheel_angle(a.first())),
            "wheelNotches" => {
                let e = arg(1);
                let g = |k: &str| e.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(0.0);
                let (n, acc) = h::wheel_notches(num(&arg(0)), g("deltaY"), g("deltaX"), g("deltaMode"));
                json!({"n": jv::num(n), "acc": jv::num(acc)})
            }
            other => {
                bad.push(format!("#{i}: no test for {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{i} {name}"), &mut bad);
    }
    assert!(done > 1500, "compared {done}");
    report("handle_math", &bad);
}
