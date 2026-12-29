//! select-rules.js and select-chain.js (0.17.0) against the JS: `tests/select_rules_oracle.mjs` saved every answer.
//!   node tests/select_rules_oracle.mjs <app dir> tests/data/select_rules_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::select_chain as C;
use cc_part::select_rules as R;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/select_rules_oracle.json");
const BODIES: &str = include_str!("data/select_rules_oracle_bodies.json");

fn err(e: String) -> Value {
    jv::obj(vec![("error", e.into())])
}
fn idx(v: Vec<usize>) -> Value {
    Value::Array(v.into_iter().map(jv::unum).collect())
}
fn opts(i: &Value) -> R::Opts {
    R::Opts { up: i.get("opts").and_then(|o| o.get("up")).and_then(Value::as_str).map(str::to_string) }
}
fn tree(n: &R::Node) -> Value {
    match n {
        R::Node::And(a, b) => jv::obj(vec![("k", "and".into()), ("a", tree(a)), ("b", tree(b))]),
        R::Node::Or(a, b) => jv::obj(vec![("k", "or".into()), ("a", tree(a)), ("b", tree(b))]),
        R::Node::Not(e) => jv::obj(vec![("k", "not".into()), ("e", tree(e))]),
        R::Node::Leaf(l) => {
            let k: Value = l.k.as_str().into();
            let op: Value = l.op.to_string().into();
            match l.k.as_str() {
                "top" | "bottom" | "sides" => jv::obj(vec![("k", k), ("along", l.along.clone().map_or(Value::Null, Value::String))]),
                "facing" => jv::obj(vec![("k", k), ("axis", l.axis.as_str().into()), ("sign", jv::num(l.sign))]),
                "beside" | "of" => jv::obj(vec![("k", k), ("face", l.face.as_ref().map_or(Value::Null, |f| tree(f)))]),
                "at" => jv::obj(vec![("k", k), ("axis", l.axis.as_str().into()), ("v", jv::num(l.v))]),
                "area" | "length" | "sharp" => jv::obj(vec![("k", k), ("op", op), ("v", jv::num(l.v))]),
                "round" if l.op != '\0' => jv::obj(vec![("k", k), ("op", op), ("v", jv::num(l.v))]),
                "parallel" => jv::obj(vec![("k", k), ("axis", l.axis.as_str().into())]),
                _ => jv::obj(vec![("k", k)]),
            }
        }
    }
}

fn run(fname: &str, i: &Value, bodies: &Value) -> Option<Value> {
    let body_json = if jv::s(i, "body") == "raw" {
        i.get("raw").cloned().unwrap_or(Value::Null)
    } else {
        bodies.get(jv::s(i, "body")).cloned().unwrap_or(Value::Null)
    };
    let body = C::Body::from_json_lenient(&body_json);
    Some(match fname {
        "faceIndicesOf" => match R::face_indices_json(&body_json, jv::s(i, "rule"), &opts(i)) {
            Ok(v) => idx(v),
            Err(e) => err(e),
        },
        "edgeIndicesOf" => match R::edge_indices_json(&body_json, jv::s(i, "rule"), &opts(i)) {
            Ok(v) => idx(v),
            Err(e) => err(e),
        },
        "parseRule" => match R::parse_rule(jv::s(i, "rule"), jv::s(i, "kind") == "faces") {
            Ok(n) => tree(&n),
            Err(e) => err(e),
        },
        "selectFaces" => match R::select_faces(&body, jv::s(i, "rule"), &R::Opts::default()) {
            Ok(v) => Value::Array(v),
            Err(e) => err(e),
        },
        "selectEdges" => match R::select_edges(&body, jv::s(i, "rule"), &R::Opts::default()) {
            Ok(v) => Value::Array(v),
            Err(e) => err(e),
        },
        "applyRules" => match R::apply_rules(i.get("f")?, &body, &R::Opts::default()) {
            Ok(v) => v,
            Err(e) => err(e),
        },
        "hasRules" => Value::Bool(R::has_rules(i)),
        "turnAngles" => {
            let t = C::turn_angles(&body);
            jv::obj(vec![
                ("angles", Value::Array(t.angles.iter().map(|a| a.map_or(Value::Null, jv::num)).collect())),
                ("exact", Value::Array(t.exact.iter().map(|b| Value::Bool(*b)).collect())),
            ])
        }
        "tangentEdges" => idx(C::tangent_edges(&body, jv::n(i, "i") as usize, i.get("tolDeg").and_then(Value::as_f64).unwrap_or(2.0))),
        "tangentFaces" => idx(C::tangent_faces(&body, jv::n(i, "i") as usize)),
        "loopEdges" => idx(C::loop_edges(&body, jv::n(i, "i") as usize, i.get("face").and_then(Value::as_str))),
        "sharpEdges" => {
            let only: Option<std::collections::BTreeSet<usize>> =
                i.get("only").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|x| x as usize).collect());
            idx(C::sharp_edges(&body, jv::n(i, "m"), only.as_ref()))
        }
        _ => return None,
    })
}

#[test]
fn select_rules_match_js() {
    let bodies: Value = serde_json::from_str(BODIES).unwrap_or(Value::Null);
    let (seen, bad) = replay(DATA, &|f, i| run(f, i, &bodies));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 2800);
}
