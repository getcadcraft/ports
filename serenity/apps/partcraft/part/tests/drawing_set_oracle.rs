//! drawing-set.js (0.17.0) against the JS: `node tests/oracle_js/drawing_set.mjs <partcraft-0.17.0>/app > tests/data/drawing_set_oracle.json`.

mod p1common;

use cc_part::drawing_set as d;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_set_oracle.json");

fn opt(v: &Value) -> Option<&Value> {
    if v.is_null() { None } else { Some(v) }
}

#[test]
fn drawing_set_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["names"].as_array().unwrap().iter().enumerate() {
        let s = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["s"]) };
        same(&c["r"], &json!(d::clean_name(s)), &format!("name[{i}] {}", c["s"]), &mut bad);
    }
    same(&root["max"], &json!(d::MAX_DRAWINGS), "max", &mut bad);
    for (n, run) in root["runs"].as_array().unwrap().iter().enumerate() {
        let mut owner = run["start"].clone();
        for (k, st) in run["steps"].as_array().unwrap().iter().enumerate() {
            let op = run["seq"][k][0].as_str().unwrap();
            let (a, b) = (&st["a"], &st["b"]);
            let r = match op {
                "list" => {
                    Value::Array(d::drawing_list(&owner, "Drawing").into_iter().map(|(n, c)| json!({"name": n, "current": c})).collect())
                }
                "add" => json!(d::add_drawing(&mut owner, "Drawing", opt(a), b.clone())),
                "rename" => json!(d::rename_drawing(&mut owner, "Drawing", opt(a))),
                "remove" => json!(d::remove_drawing(&mut owner)),
                "open" => json!(a.as_i64().and_then(|i| usize::try_from(i).ok()).is_some_and(|i| d::open_drawing(&mut owner, i))),
                _ => {
                    for _ in 0..a.as_u64().unwrap() {
                        if owner["drawingSet"]["list"].as_array().map_or(0, Vec::len) >= a.as_u64().unwrap() as usize {
                            break;
                        }
                        d::add_drawing(&mut owner, "Drawing", Some(&json!("")), json!({"n": 1}));
                    }
                    Value::Null
                }
            };
            let id = format!("run[{n}] step {k} {op} {a}");
            same(&st["r"], &r, &id, &mut bad);
            same(&st["owner"], &owner, &format!("{id} owner"), &mut bad);
            let keys: Vec<&String> = owner.as_object().unwrap().keys().collect();
            same(&st["keys"], &json!(keys), &format!("{id} keys"), &mut bad);
            same(&st["free"], &json!(d::free_name(&owner, "Base")), &format!("{id} free"), &mut bad);
        }
    }
    report("drawing_set", &bad);
}
