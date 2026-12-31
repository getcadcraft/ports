//! thread-sizes.js (0.17.0) against the JS: `tests/oracle_js/thread_sizes_oracle.mjs` ran scripts of operations (checkSize on hostile entries, saveSize,
//! removeSize, setList, mergeSizes, adoptPartSizes, usedSizes, the file text, loadList, setWorkerSizes) on the module's global state and saved the
//! state after each: `node tests/oracle_js/thread_sizes_oracle.mjs <partcraft-0.17.0>/app > tests/data/thread_sizes_oracle.json`.

mod common;

use cc_part::jv;
use cc_part::thread_sizes as ts;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/thread_sizes_oracle.json");

fn sizes(v: Option<&Value>) -> Vec<ts::Size> {
    jv::arr(v).iter().map(ts::Size::from_json).collect()
}
fn snapshot(s: &ts::ThreadSizes) -> Value {
    let forms: serde_json::Map<String, Value> = ts::SIZE_FORMS
        .iter()
        .map(|f| {
            let v: Vec<Value> = s
                .sizes_of_form(f)
                .iter()
                .map(|u| {
                    let mut o = u.size.to_json();
                    jv::set(&mut o, "where", u.where_.into());
                    o
                })
                .collect();
            (f.to_string(), Value::Array(v))
        })
        .collect();
    let builtin = |f: &str| s.table_rows(f).len().saturating_sub(s.sizes_of_form(f).len());
    let tables: serde_json::Map<String, Value> = ts::SIZE_FORMS
        .iter()
        .map(|f| {
            let rows: Vec<Value> =
                s.table_rows(f).iter().skip(builtin(f)).map(|(n, d, p)| json!([n, [jv::num(*d), jv::num(*p)]])).collect();
            (f.to_string(), Value::Array(rows))
        })
        .collect();
    let is_user: Vec<Value> = ["M7x1", "M7x1.5", "Odd", "1/4-20 UNC", "nope"]
        .iter()
        .map(|n| json!([s.is_user_size("iso", n), s.is_user_size("unc", n)]))
        .collect();
    json!({"list": s.get_list().iter().map(ts::Size::to_json).collect::<Vec<_>>(), "all": s.all_sizes(), "forms": forms, "tables": tables, "isUser": is_user})
}

#[test]
fn thread_sizes_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let mut count = 0usize;
    for sc in jv::arr(root.get("scripts")) {
        let mut s = ts::ThreadSizes::new();
        let name = sc["name"].as_str().unwrap_or("");
        for (i, st) in jv::arr(sc.get("steps")).iter().enumerate() {
            count += 1;
            let op = st["op"].as_str().unwrap_or("");
            let args = jv::arr(st.get("args"));
            let (x, y) = (args.first().cloned().unwrap_or(Value::Null), args.get(1).cloned().unwrap_or(Value::Null));
            let mut stored: Value = Value::Null;
            let got: Value = match op {
                "check" => {
                    let others: Vec<String> = jv::arr(Some(&y)).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
                    match ts::check_size(&x, &others) {
                        Ok(e) => json!({"entry": e.to_json()}),
                        Err(m) => json!({"error": m}),
                    }
                }
                "save" => {
                    let idx = if y.is_null() { -1.0 } else { y.as_f64().unwrap_or(f64::NAN) };
                    match s.save_size(&x, idx) {
                        Ok(r) => {
                            stored = json!(s.store_text());
                            json!({"ok": true, "entry": r.entry.to_json()})
                        }
                        Err(m) => json!({"error": m}),
                    }
                }
                "remove" => {
                    let before = s.get_list().len();
                    let idx = x.as_f64().unwrap_or(f64::NAN);
                    s.remove_size(idx);
                    if idx >= 0.0 && idx < jv::as_num(Some(&json!(before))).unwrap_or(0.0) {
                        stored = json!(s.store_text());
                    }
                    Value::Null
                }
                "setList" => {
                    s.set_list(&sizes(Some(&x)));
                    stored = json!(s.store_text());
                    Value::Null
                }
                "clashes" => json!(s.clashes(&sizes(Some(&x)))),
                "merge" => match s.merge_sizes(&sizes(Some(&x)), jv::is_true(Some(&y))) {
                    Ok(m) => {
                        stored = json!(s.store_text());
                        json!({"added": m.added, "replaced": m.replaced, "kept": m.kept})
                    }
                    Err(m) => json!({"error": m}),
                },
                "adopt" => match s.adopt_part_sizes(if x.is_null() { None } else { Some(&x) }) {
                    Ok(()) => json!({}),
                    Err(m) => json!({"threw": m}),
                },
                "used" => Value::Array(s.used_sizes(&x).iter().map(ts::Size::to_json).collect()),
                "reset" => {
                    s.reset_sizes();
                    Value::Null
                }
                "worker" => {
                    s.set_worker_sizes(&sizes(Some(&x)));
                    Value::Null
                }
                "listText" => {
                    let list = if x.is_null() { s.get_list() } else { sizes(Some(&x)) };
                    json!(ts::list_text(&list))
                }
                "readText" => match ts::read_list_text(x.as_str().unwrap_or("")) {
                    Ok(v) => json!({"sizes": v.iter().map(ts::Size::to_json).collect::<Vec<_>>()}),
                    Err(m) => json!({"error": m}),
                },
                "load" => {
                    let l = s.load_list(x.as_str());
                    json!(l.iter().map(ts::Size::to_json).collect::<Vec<_>>());
                    Value::Null
                }
                other => {
                    bad.push(format!("{name} step {i}: unknown op {other}"));
                    continue;
                }
            };
            let at = format!("{name} step {i} {op}");
            if op != "load" {
                close(&got, &st["out"], &format!("{at} out"), &mut bad);
            }
            close(&stored, &st["stored"], &format!("{at} stored"), &mut bad);
            close(&snapshot(&s), &st["state"], &format!("{at} state"), &mut bad);
        }
    }
    assert!(bad.is_empty(), "{} differences in {count} steps:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
