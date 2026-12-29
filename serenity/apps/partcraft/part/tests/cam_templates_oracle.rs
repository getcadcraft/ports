//! cam-templates.js against the JS: `tests/cam_templates_oracle.mjs` ran the 0.17.0 module under node with a mock store and
//! saved what each scenario answered and what the store held after it (`tests/data/cam_templates_oracle.json`).

mod a2_common;
use a2_common::replay;
use cc_part::cam_templates as k;
use cc_part::cam_templates::{MemoryStorage, Storage};
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_templates_oracle.json");

fn saved(r: &k::Saved) -> Value {
    r.to_value()
}

fn resolve(a: &Value, fix: &Value) -> Value {
    if let Some(r) = a.get("$rep").and_then(Value::as_array) {
        let n = r.get(1).and_then(Value::as_f64).unwrap_or(0.0) as usize;
        return json!(r.first().and_then(Value::as_str).unwrap_or("").repeat(n));
    }
    if let Some(p) = a.get("$p").and_then(Value::as_str) {
        return fix[p].clone();
    }
    if let Some(n) = a.get("$entry") {
        return json!({"name": n, "packet": fix[a["$p2"].as_str().unwrap_or("")].clone()});
    }
    a.clone()
}

fn scenario(i: &Value, fix: &Value) -> Value {
    let init: Vec<(String, String)> =
        jv::arr(i.get("init")).iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect();
    let o = &i["opts"];
    let mut st =
        MemoryStorage { items: init, limit: o.get("limit").and_then(Value::as_u64).map(|n| n as usize), off: jv::truthy(o.get("off")) };
    let mut res = Vec::new();
    for step in jv::arr(i.get("steps")) {
        let f = step[0].as_str().unwrap_or("");
        let a: Vec<Value> = step.as_array().map(|s| s.iter().skip(1).map(|x| resolve(x, fix)).collect()).unwrap_or_default();
        let s0 = a.first().and_then(Value::as_str).unwrap_or("");
        let s1 = a.get(1).and_then(Value::as_str).unwrap_or("");
        let r = match f {
            "templateName" => json!(k::template_name_of(a.first())),
            "saved" => {
                let (list, damaged) = k::saved_templates(Some(&st));
                json!({"list": list, "damaged": damaged})
            }
            "savedNull" => {
                let (list, damaged) = k::saved_templates(None);
                json!({"list": list, "damaged": damaged})
            }
            "save" => {
                let replace = a.get(2).is_some_and(|x| jv::truthy(x.get("replace")));
                match k::save_template(s0, &a[1], Some(&mut st), replace) {
                    Ok(r) => saved(&r),
                    Err(e) => json!({"thrown": e}),
                }
            }
            "saveNull" => match k::save_template(s0, &a[1], None, false) {
                Ok(r) => saved(&r),
                Err(e) => json!({"thrown": e}),
            },
            "rename" => saved(&k::rename_template(s0, s1, Some(&mut st))),
            "delete" => json!(k::delete_template(s0, Some(&mut st))),
            "export" => json!(k::export_template(&a[0])),
            "import" => match k::import_template(s0, s1, Some(&mut st)) {
                Ok(r) => saved(&r),
                Err(e) => json!({"thrown": e}),
            },
            "bare" => k::bare(&a[0]),
            _ => Value::Null,
        };
        res.push(r);
    }
    let store: Vec<Value> = st.items.iter().map(|(k, v)| json!([k, v])).collect();
    json!({"res": res, "store": store})
}

#[test]
fn cam_templates_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let fix = cases.iter().find(|c| c["fn"] == "fixtures").map(|c| c["out"]["ok"].clone()).unwrap_or(Value::Null);
    assert!(fix.get("pk").is_some());
    let want_fix = fix.clone();
    let (n, bad) = replay(DATA, &|f, i| match f {
        "fixtures" => Ok(want_fix.clone()),
        "scenario" => Ok(scenario(i, &fix)),
        "tooBig" => {
            let mut big = fix["pk"].clone();
            let ops: Vec<Value> = jv::arr(big.get("ops"))
                .iter()
                .map(|o| {
                    let mut o = o.clone();
                    jv::set(&mut o, "name", json!("n".repeat(2_621_440)));
                    o
                })
                .collect();
            jv::set(&mut big, "ops", Value::Array(ops));
            let mut st = MemoryStorage::default();
            Ok(match k::save_template("big", &big, Some(&mut st), false) {
                Ok(r) => r.to_value(),
                Err(e) => json!({"thrown": e}),
            })
        }
        _ => Err(format!("unknown fn {f}")),
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", n, bad.len(), bad.join("\n"));
    assert!(n > 25);
}

#[test]
fn memory_storage_limits() {
    let mut s = MemoryStorage { limit: Some(10), ..Default::default() };
    assert!(s.set_item("a", "1234").is_ok());
    assert!(s.set_item("b", "1234567890").is_err());
    assert_eq!(s.get_item("a"), Ok(Some("1234".to_string())));
}
