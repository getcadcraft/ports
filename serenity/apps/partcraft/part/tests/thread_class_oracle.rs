//! thread-class.js (0.17.0) against the JS: `node tests/oracle_js/thread_class.mjs <partcraft-0.17.0>/app > tests/data/thread_class_oracle.json`.

mod p1common;

use cc_part::jv;
use cc_part::thread_class::{BORE_CLASSES, Class, Limits, SHAFT_CLASSES, class_corners, class_for, class_limits, class_list, parse_class};
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/thread_class_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        other => other.clone(),
    }
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn class_json(c: Option<Class>) -> Value {
    match c {
        Some(c) => {
            json!({"external": c.external, "pitchGrade": c.pitch_grade, "crestGrade": c.crest_grade, "letter": c.letter.to_string(), "text": c.text})
        }
        None => Value::Null,
    }
}
fn lim_json(l: Option<&Limits>) -> Value {
    match l {
        Some(l) => {
            json!({"cls": l.cls, "external": l.external, "dev": jv::num(l.dev), "major": l.major.map(|a| jv::nums(&a)), "pitch": jv::nums(&l.pitch),
            "minor": l.minor.map(|a| jv::nums(&a)), "mid": {"major": l.mid.major.map(jv::num), "pitch": jv::num(l.mid.pitch), "minor": l.mid.minor.map(jv::num)}})
        }
        None => Value::Null,
    }
}

#[test]
fn thread_class_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    same(&root["classList"], &json!(class_list()), "classList", &mut bad);
    same(&root["lists"], &json!([SHAFT_CLASSES, BORE_CLASSES]), "lists", &mut bad);
    for (i, c) in jv::arr(root.get("parse")).iter().enumerate() {
        let got = c["t"].as_str().map(parse_class).map_or(Value::Null, class_json);
        same(&c["r"], &got, &format!("parse[{i}] {}", c["t"]), &mut bad);
    }
    for (i, c) in jv::arr(root.get("for")).iter().enumerate() {
        let ext = c["ext"].as_bool().unwrap_or(false);
        let got = c["t"].as_str().and_then(|t| class_for(t, ext)).map_or(Value::Null, Value::String);
        same(&c["r"], &got, &format!("for[{i}] {}", c["t"]), &mut bad);
    }
    let mut corners = 0;
    for (i, c) in jv::arr(root.get("limits")).iter().enumerate() {
        let (d, p) = (num(&un(&c["d"])), num(&un(&c["p"])));
        let ext = c["ext"].as_bool().unwrap_or(false);
        let cls = c["c"].as_str().unwrap_or("");
        let lim = class_limits(d, p, cls, ext);
        let id = format!("limits[{i}] {d} {p} {cls} {ext}");
        same(&c["lim"], &lim_json(lim.as_ref()), &id, &mut bad);
        if let Some(l) = &lim {
            for (k, shift) in [("corners0", 0.0), ("corners0.05", 0.05)] {
                if let Some(w) = c.get(k) {
                    corners += 1;
                    let got = class_corners(d, p, l, shift).map_or(Value::Null, |v| Value::Array(v.iter().map(|q| jv::nums(q)).collect()));
                    same(w, &got, &format!("{id} {k}"), &mut bad);
                }
            }
        }
    }
    assert!(corners > 50, "{corners} corner cases");
    report("thread_class", &bad);
}
