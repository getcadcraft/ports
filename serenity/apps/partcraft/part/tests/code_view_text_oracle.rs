//! code-view-text.js (0.17.0) against the JS: `tests/oracle_js/code_view_text_oracle.mjs` ran it under node on chosen scripts (hostile ones
//! too), parts and live edits: `node tests/oracle_js/code_view_text_oracle.mjs <partcraft-0.17.0>/app > tests/data/code_view_text_oracle.json`.

mod common;

use cc_part::code_view_text as cv;
use cc_part::jv;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/code_view_text_oracle.json");

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn us(v: &Value) -> usize {
    v.as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0)
}
fn runs_json(r: Vec<cv::Run>) -> Value {
    json!(r.iter().map(|r| json!({"a0": r.a0, "a1": r.a1, "b0": r.b0, "b1": r.b1})).collect::<Vec<_>>())
}

#[test]
fn code_view_text_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let canon = s(&root["canon"]);
    let cases = jv::arr(root.get("cases"));
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let part_named = || c.get("part").and_then(Value::as_str).and_then(|n| root["parts"].get(n)).cloned();
        let part_inline = || c.get("part").cloned().unwrap_or(Value::Null);
        let want = &c["out"];
        let got: Value = match op {
            "statements" => cv::statements(&s(&a(0))).to_json(),
            "splitComment" => {
                let (x, y) = cv::split_comment(&s(&a(0)));
                json!([x, y])
            }
            "takeNotes" => {
                let mut p = part_named().unwrap_or(Value::Null);
                cv::take_notes(&s(&c["text"]), &canon, &mut p);
                p
            }
            "compose" => json!(cv::compose(&s(&c["canon"]), &part_inline())),
            "withLoops" => {
                let w = cv::with_loops(&s(&a(0)), &s(&c["canon"]));
                let n = want.get("ok").and_then(|o| o.get("back")).map_or(0, |b| jv::arr(Some(b)).len());
                json!({"text": w.text, "back": (0..n).map(|k| w.back(k)).collect::<Vec<_>>()})
            }
            "idHints" => {
                let head = |kw: &str| kw == "sketch" || kw == "extrude";
                json!(cv::id_hints(&s(&c["text"]), &part_inline(), &head).into_iter().map(|(l, id)| json!([l, id])).collect::<Vec<_>>())
            }
            "mergeText" => cv::merge_text(&c["live"], &c["before"], &c["after"]),
            "modelOf" => json!(cv::model_of(&part_inline())),
            "diffLines" => {
                if c.get("big").is_some() {
                    let l1: Vec<String> = (0..2100).map(|n| format!("line {n}")).collect();
                    let l2: Vec<String> = (0..2100).map(|n| format!("row {n}")).collect();
                    runs_json(cv::diff_lines(&l1.join("\n"), &l2.join("\n")))
                } else {
                    runs_json(cv::diff_lines(&s(&a(0)), &s(&a(1))))
                }
            }
            "mapOffset" => json!(cv::map_offset(&s(&a(0)), &s(&a(1)), us(&a(2)))),
            "changedLines" => json!(cv::changed_lines(&s(&a(0)), &s(&a(1)))),
            other => {
                bad.push(format!("#{i}: op {other} has no Rust answer"));
                continue;
            }
        };
        match want.get("ok") {
            Some(w) => close(w, &got, &format!("#{i} {op} {}", c["args"]), &mut bad),
            None => bad.push(format!("#{i} {op}: the JS threw: {want}")),
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(cases.len() > 1000);
}
