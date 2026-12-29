//! toolpalettes.rs (toolpalettes.js; CadCraft 0.17.0) against the JavaScript. `tests/data/toolpalettes_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node toolpalettes_oracle.mjs > toolpalettes_oracle.json` with `Date.now` and `Math.random` fixed, so
//! the ids the JS makes are the same every run; one test runs the cases in the order the script did (the ids count up).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_engine::toolpalettes::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/toolpalettes_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

#[test]
fn toolpalettes_against_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let defs = o["defs"].as_array().unwrap().clone();
    let check = move |block: &Value, def: &Value| -> Result<Value, String> {
        for d in &defs {
            if &d["block"] == block && &d["def"] == def {
                return match d["r"].get("def") {
                    Some(x) => Ok(x.clone()),
                    None => Err(d["r"]["error"].as_str().unwrap_or("").to_string()),
                };
            }
        }
        Err("not in the oracle".into())
    };
    let mut ids = IdGen::new(1_700_000_000_000);

    for w in o["unique"].as_array().unwrap() {
        assert_eq!(json!(unique_name(&strs(&w["t"]), w["n"].as_str().unwrap())), w["r"], "{w}");
    }
    for w in o["move"].as_array().unwrap() {
        let mut l: Vec<i64> = (0..w["n"].as_i64().unwrap()).collect();
        let r = move_item(&mut l, w["from"].as_i64().unwrap(), w["to"].as_i64().unwrap());
        assert_eq!((json!(r), json!(l)), (w["r"].clone(), w["l"].clone()), "{w}");
    }
    assert_eq!(o["consts"][0], TP_STORE);
    assert_eq!(o["consts"][1], TP_FORMAT);
    assert_eq!(o["consts"][2], TP_VERSION);
    assert_eq!(o["consts"][3], TP_EXT);
    assert_eq!(o["consts"][4], json!(TP_SIZES));
    assert_eq!(
        o["consts"][5],
        json!({ "tabs": LIMIT_TABS, "tools": LIMIT_TOOLS, "name": LIMIT_NAME, "macro": LIMIT_MACRO, "chars": LIMIT_CHARS })
    );
    assert_eq!(o["newIds"], json!([ids.next(), ids.next()]));
    assert_eq!(o["emptySet"], empty_set());
    let tabs = [new_tab(&mut ids, "  Doors\u{1}x "), new_tab(&mut ids, ""), new_tab(&mut ids, &format!(" {}", "n".repeat(100)))];
    assert_eq!(o["newTab"], json!(tabs));
    for w in o["cmd"].as_array().unwrap() {
        let r = command_tool(&mut ids, w["n"].as_str().unwrap(), w["m"].as_str().unwrap());
        same(&r, &w["r"], &format!("cmd {}", w["n"]));
    }
    for w in o["settings"].as_array().unwrap() {
        same(&hatch_settings(&w["t"]), &w["r"], &format!("settings {}", w["t"]));
    }
    for w in o["defDrawing"].as_array().unwrap() {
        same(&def_drawing(&w["t"]), &w["r"], "defDrawing");
    }
    let mut made = 0;
    for w in o["clean"].as_array().unwrap() {
        let got = clean_tool(&mut ids, &check, &w["t"], w["keepAsk"] == true);
        same(&got.clone().unwrap_or(Value::Null), &w["r"], &format!("clean {} keepAsk {}", w["t"], w["keepAsk"]));
        made += usize::from(got.is_some());
    }
    assert!(made > 10, "{made}");
    let layers: Vec<(String, Value)> =
        o["layers"].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].clone())).collect();
    let layer_def = |n: &str| layers.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    for w in o["hatchTool"].as_array().unwrap() {
        same(&hatch_tool_from_entity(&mut ids, &layer_def, &w["e"]), &w["r"], &format!("hatchTool {}", w["e"]));
    }
    for w in o["cleanSet"].as_array().unwrap() {
        let (data, dropped) = clean_set(&mut ids, &check, &w["raw"]);
        // the JS returns { data, dropped }
        same(&json!({ "data": data, "dropped": dropped }), &w["r"], &format!("cleanSet {}", w["raw"]));
    }
    for w in o["readSet"].as_array().unwrap() {
        let text = match w["text"].as_object() {
            Some(m) => m["repeat"].as_str().unwrap().repeat(m["n"].as_u64().unwrap() as usize),
            None => w["text"].as_str().unwrap().to_string(),
        };
        same(&read_set(&mut ids, &check, &text), &w["r"], &format!("readSet {}", w["text"]));
    }
    // the story
    let st = o["story"].as_array().unwrap();
    let get = |step: &str| st.iter().find(|s| s["step"] == step).unwrap().clone();
    let mut set = get("set")["v"].clone();
    assert_eq!(json!(export_set(&set, None)), get("exportAll")["v"]);
    assert_eq!(json!(export_set(&set, Some(&["B".to_string()]))), get("exportB")["v"]);
    assert_eq!(json!(export_set(&set, Some(&[]))), get("exportNone")["v"]);
    assert_eq!(json!(export_set(&set, Some(&["zz".to_string()]))), get("exportMiss")["v"]);
    let mut rs = get("read")["v"].clone();
    let batch = mark_imported(&mut ids, rs["tabs"].as_array_mut().unwrap());
    let m = get("mark");
    assert_eq!(json!(batch), m["v"]);
    same(&rs["tabs"], &m["tabs"], "marked");
    let tabs_in = rs["tabs"].as_array().unwrap().clone();
    let (added, same_n, first) = merge_tabs(&mut ids, &mut set, &tabs_in);
    let mg = get("merge");
    same(&json!({ "added": added, "same": same_n, "first": first }), &mg["v"], "merge");
    same(&set, &mg["set"], "merged set");
    let c = get("count");
    assert_eq!(
        (batch_count(&set, &batch), batch_count(&set, "q1"), batch_count(&set, "nope")),
        (c["v"].as_u64().unwrap() as usize, c["b"].as_u64().unwrap() as usize, c["none"].as_u64().unwrap() as usize)
    );
    trust_batch(&mut set, &batch);
    let t = get("trust");
    assert_eq!(batch_count(&set, &batch) as u64, t["v"].as_u64().unwrap());
    same(&set, &t["set"], "trusted");
    trust_batch(&mut set, "q1");
    same(&set, &get("trust2")["set"], "trusted q1");
    let (a2, s2, f2) = merge_tabs(&mut ids, &mut set, &tabs_in);
    let m2 = st.iter().find(|s| s["step"] == "merge again").unwrap();
    same(&json!({ "added": a2, "same": s2, "first": f2 }), &m2["v"], "merge again");
    same(&set, &m2["set"], "merged again");
    let mut full = empty_set();
    full["tabs"] = Value::Array((0..100).map(|i| json!({ "id": format!("x{i}"), "name": format!("T{i}"), "tools": [] })).collect());
    let (a3, s3, f3) = merge_tabs(&mut ids, &mut full, &tabs_in);
    let mf = st.iter().find(|s| s["step"] == "merge full").unwrap();
    same(&json!({ "added": a3, "same": s3, "first": f3 }), &mf["v"], "merge full");
    assert_eq!(full["tabs"].as_array().unwrap().len() as u64, mf["n"].as_u64().unwrap());
    assert_eq!(o["nextIdSeq"], json!(ids.next()));
}
