//! export-record-lines.js (0.17.0) against the JS: `node tests/oracle_js/export_record_lines.mjs <partcraft-0.17.0>/app > tests/data/export_record_lines_oracle.json`.

mod p1common;

use cc_part::export_record_lines as e;
use p1common::{report, same};
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/export_record_lines_oracle.json");

/// The JS side's summary of a design map: each text as `{ len, head }`.
fn summarise(m: &Value) -> Value {
    let Some(o) = m.as_object() else { return m.clone() };
    let mut out = Map::new();
    for (k, v) in o {
        let mut v = v.clone();
        if let Some(t) = v.get("text").and_then(Value::as_str).map(str::to_string) {
            v["text"] = json!({"len": t.encode_utf16().count(), "head": t.chars().take(3).collect::<String>()});
        }
        out.insert(k.clone(), v);
    }
    Value::Object(out)
}

#[test]
fn export_record_lines_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["lines"].as_array().unwrap().iter().enumerate() {
        let l = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["l"]) };
        same(&c["r"], &e::clean_line(l).unwrap_or(Value::Null), &format!("line[{i}] {}", c["l"]), &mut bad);
    }
    for (i, c) in root["records"].as_array().unwrap().iter().enumerate() {
        let r = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["r"]) };
        let got = e::clean_record(r);
        same(&c["n"], &json!(got.len()), &format!("record[{i}] n"), &mut bad);
        same(&c["got"], &Value::Array(got), &format!("record[{i}]"), &mut bad);
    }
    for (i, c) in root["designs"].as_array().unwrap().iter().enumerate() {
        // the design maps are rebuilt from their summaries: a text is `len` copies of its first letter
        let rebuild = |m: &Value| -> Value {
            let Some(o) = m.as_object() else { return m.clone() };
            let mut out = Map::new();
            for (k, v) in o {
                let mut v = v.clone();
                if let Some(t) = v.get("text").filter(|t| t.is_object()) {
                    let (n, head) = (t["len"].as_u64().unwrap() as usize, t["head"].as_str().unwrap().to_string());
                    v["text"] = json!(head.chars().next().map_or(String::new(), |ch| std::iter::repeat_n(ch, n).collect::<String>()));
                }
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        };
        let v = if c["undefOne"].as_bool() == Some(true) { None } else { Some(rebuild(&c["v"])) };
        let rec = if c["r"].is_null() { None } else { Some(&c["r"]) };
        let got = e::clean_designs(v.as_ref(), rec);
        let id = format!("designs[{i}]");
        same(&c["got"], &summarise(&got), &id, &mut bad);
        let keys: Vec<&String> = got.as_object().unwrap().keys().collect();
        same(&c["keys"], &json!(keys), &format!("{id} keys"), &mut bad);
    }
    for (i, c) in root["trim"].as_array().unwrap().iter().enumerate() {
        let mut m = c["map"].clone();
        e::trim_designs(&mut m);
        same(&c["got"], &m, &format!("trim[{i}] {}", c["name"]), &mut bad);
        let keys: Vec<&String> = m.as_object().unwrap().keys().collect();
        same(&c["keys"], &json!(keys), &format!("trim[{i}] keys"), &mut bad);
    }
    same(&root["consts"]["kinds"], &json!(e::RECORD_KINDS), "kinds", &mut bad);
    same(&root["consts"]["max"], &json!(e::MAX_LINES), "max", &mut bad);
    same(&root["consts"]["one"], &json!(e::MAX_DESIGN_BYTES), "one", &mut bad);
    same(&root["consts"]["all"], &json!(e::MAX_DESIGNS_BYTES), "all", &mut bad);
    report("export_record_lines", &bad);
}
