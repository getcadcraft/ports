//! laser/laser-vartext.js (0.17.0) against the JS: `cleanVtext`, `fullVtext`, `serialText`, `formatDate` / `formatTime`, `parseCsv`,
//! `namesIn`, `sentTexts`, `makeBatch` and `planBatch` (planner: `laser_plan::plan`; a fixed letter shaper). `tests/oracle_js/
//! laser_vartext_oracle.mjs` ran them under node (`tests/data/laser_vartext_oracle.json`); numbers are compared at 1e-9 (relative),
//! keys as sets, arrays in order. The long lists of the CSV cases are rebuilt from their recipe.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser_plan as lp;
use cc_part::laser_vartext as vt;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/laser_vartext_oracle.json");

/// What `JSON.stringify` writes: a non-finite number is null.
fn plain(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('\u{F8FF}') => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().filter(|(_, x)| !x.is_null() || true).map(|(k, x)| (k.clone(), plain(x))).collect()),
        _ => v.clone(),
    }
}
fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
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
                close(p, q, &format!("{path}/{i}"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, p) in x {
                close(p, &y[k], &format!("{path}/{k}"), bad);
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}
fn finish(bad: &[String]) {
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
fn data() -> Value {
    serde_json::from_str(DATA).unwrap()
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap()
}

#[test]
fn clean_and_full_vtext_match_the_js() {
    let d = data();
    let mut bad = Vec::new();
    for (i, c) in d["clean"].as_array().unwrap().iter().enumerate() {
        let got = vt::clean_vtext(&c["in"]).map_or(Value::Null, |v| v.to_json());
        close(&got, &c["out"], &format!("clean #{i} {}", c["in"]), &mut bad);
    }
    for (i, c) in d["full"].as_array().unwrap().iter().enumerate() {
        let input = if c["in"].as_str() == Some("undefined") { Value::Null } else { c["in"].clone() };
        close(&vt::full_vtext(&input).to_json(), &c["out"], &format!("full #{i} {}", c["in"]), &mut bad);
    }
    finish(&bad);
}

#[test]
fn serial_dates_and_names_match_the_js() {
    let d = data();
    for c in d["serial"].as_array().unwrap() {
        let s = &c["serial"];
        let serial = vt::Serial {
            start: f(s, "start"),
            step: f(s, "step"),
            digits: f(s, "digits"),
            before: s["before"].as_str().unwrap().into(),
            after: s["after"].as_str().unwrap().into(),
        };
        assert_eq!(vt::serial_text(&serial, f(c, "k")), c["out"].as_str().unwrap(), "{c}");
    }
    for c in d["dates"].as_array().unwrap() {
        let x = &c["d"];
        let n = |k: &str| u32::try_from(x[k].as_u64().unwrap()).unwrap();
        let dt = vt::Dt {
            year: i32::try_from(x["y"].as_i64().unwrap()).unwrap(),
            month0: usize::try_from(n("mo")).unwrap(),
            day: n("d"),
            hours: n("h"),
            minutes: n("mi"),
            seconds: n("s"),
        };
        for (k, fmt) in c["dateFormats"].as_array().unwrap().iter().enumerate() {
            assert_eq!(vt::format_date(&dt, fmt.as_str().unwrap()), c["dates"][k].as_str().unwrap(), "{c} {fmt}");
        }
        for (k, fmt) in c["timeFormats"].as_array().unwrap().iter().enumerate() {
            assert_eq!(vt::format_time(&dt, fmt.as_str().unwrap()), c["times"][k].as_str().unwrap(), "{c} {fmt}");
        }
    }
    for c in d["names"].as_array().unwrap() {
        let got: Vec<String> = vt::names_in(c["in"].as_str().unwrap());
        let want: Vec<String> = c["out"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert_eq!(got, want, "{c}");
    }
}

fn csv_text(c: &Value) -> String {
    if let Some(s) = c["in"].as_str() {
        return s.to_string();
    }
    let r = &c["recipe"];
    if r.get("nullish").is_some() {
        return String::new();
    }
    if let Some(n) = r.get("z").and_then(Value::as_u64) {
        return "z".repeat(usize::try_from(n).unwrap());
    }
    if let Some(n) = r.get("q").and_then(Value::as_u64) {
        return format!("a,b\n{}", "q".repeat(usize::try_from(n).unwrap()));
    }
    let n = r["rows"].as_u64().unwrap();
    let rows: Vec<String> = (0..n).map(|i| if r["kind"] == "x" { format!("{i},x") } else { format!("{i},{}", i * 2) }).collect();
    format!("a,b\n{}", rows.join("\n"))
}

#[test]
fn parse_csv_matches_the_js() {
    let d = data();
    let mut bad = Vec::new();
    for c in d["csv"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let got = match vt::parse_csv(&csv_text(c)) {
            Err(e) => json!({ "error": e }),
            Ok(l) => {
                let mut o = json!({ "headers": l.headers, "sep": l.sep.to_string(), "dropped": l.dropped });
                if l.rows.len() > 50 {
                    o["rowCount"] = json!(l.rows.len());
                    o["firstRow"] = json!(l.rows.first());
                    o["lastRow"] = json!(l.rows.last());
                    o["rowSum"] = json!(l.rows.iter().map(Vec::len).sum::<usize>());
                } else {
                    o["rows"] = json!(l.rows);
                }
                o
            }
        };
        close(&got, &c["out"], name, &mut bad);
    }
    finish(&bad);
}

fn dt_of(x: &Value) -> vt::Dt {
    let n = |k: &str| u32::try_from(x[k].as_u64().unwrap()).unwrap();
    vt::Dt {
        year: i32::try_from(x["y"].as_i64().unwrap()).unwrap(),
        month0: usize::try_from(n("mo")).unwrap(),
        day: n("d"),
        hours: n("h"),
        minutes: n("mi"),
        seconds: n("s"),
    }
}
fn list_of(v: &Value) -> Option<vt::BatchList> {
    if v.is_null() {
        return None;
    }
    let strs = |x: &Value| -> Vec<String> { x.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
    let list =
        vt::CsvList { headers: strs(&v["headers"]), rows: v["rows"].as_array().unwrap().iter().map(strs).collect(), sep: ',', dropped: 0 };
    let off: Option<HashSet<usize>> =
        v.get("off").map(|o| o.as_array().unwrap().iter().map(|n| usize::try_from(n.as_u64().unwrap()).unwrap()).collect());
    Some(vt::BatchList { list, off })
}

#[test]
fn sent_texts_and_make_batch_match_the_js() {
    let d = data();
    let mut bad = Vec::new();
    for (i, c) in d["sent"].as_array().unwrap().iter().enumerate() {
        let texts: Vec<Value> = c["texts"].as_array().unwrap().clone();
        let got: Vec<Value> = vt::sent_texts(&c["vtext"], &texts)
            .iter()
            .map(|q| {
                let mut o = json!({ "t": q.t, "as": q.as_, "serial": q.serial });
                if let Some(col) = &q.column {
                    o["column"] = json!(col);
                }
                o
            })
            .collect();
        close(&Value::Array(got), &c["out"], &format!("sent #{i}"), &mut bad);
    }
    for (i, c) in d["batch"].as_array().unwrap().iter().enumerate() {
        let texts: Vec<Value> = c["texts"].as_array().unwrap().clone();
        let list = list_of(&c["list"]);
        let got = match vt::make_batch(&c["vtext"], &texts, list.as_ref(), &dt_of(&c["now"])) {
            None => Value::Null,
            Some(b) => {
                let mut j = b.to_json();
                if b.values.len() > 20 {
                    let units = |s: &str| s.encode_utf16().count();
                    let chars: usize = b.values.iter().map(|v| units(&v.serial) + v.words.iter().map(|w| units(w)).sum::<usize>()).sum();
                    let one = |v: &vt::PieceValue| json!({ "serial": v.serial, "words": v.words });
                    j["valueCount"] = json!(b.values.len());
                    j["valueFirst"] = Value::Array(b.values.iter().take(3).map(one).collect());
                    j["valueLast"] = Value::Array(b.values.iter().skip(b.values.len() - 3).map(one).collect());
                    j["valueChars"] = json!(chars);
                    j.as_object_mut().unwrap().remove("values");
                }
                j
            }
        };
        close(&plain(&got), &c["out"], &format!("batch #{i}"), &mut bad);
    }
    finish(&bad);
}

fn sq(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!([{ "x": x, "y": y }, { "x": x + w, "y": y }, { "x": x + w, "y": y + h }, { "x": x, "y": y + h }])
}
fn shapes_of(t: &Value, words: &str) -> Option<Vec<Value>> {
    if words.contains('~') {
        return None;
    }
    let n = f64::from(u32::try_from(words.encode_utf16().count()).unwrap());
    let mut v = vec![json!({ "layer": t["layer"], "loops": [sq(0.0, 0.0, 3.0 * n, 5.0)], "closed": true })];
    if words.contains("open") {
        v.push(json!({ "layer": t["layer"], "loops": [[{ "x": 0, "y": 0 }, { "x": 4, "y": 9 }]], "closed": false }));
    }
    Some(v)
}

#[test]
fn plan_batch_matches_the_js() {
    let d = data();
    let mut bad = Vec::new();
    let cases = d["plan"].as_array().unwrap();
    assert!(cases.len() >= 20);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let texts: Vec<Value> = c["texts"].as_array().unwrap().clone();
        let list = list_of(&c["list"]);
        let batch = vt::make_batch(&c["vtext"], &texts, list.as_ref(), &dt_of(&c["now"])).unwrap();
        let mut sh = shapes_of;
        let mut mk = |j: &Value, i: &Value| lp::plan(j, i);
        let got = match vt::plan_batch(&c["job"], &c["input"], &batch, &mut sh, &mut mk) {
            vt::Planned::Pending => json!({ "pending": true }),
            vt::Planned::Done { plan, beds, cells } => json!({
                "plan": plan.to_json(),
                "beds": beds.iter().map(lp::Plan::to_json).collect::<Vec<_>>(),
                "cells": cells.iter().map(|b| json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })).collect::<Vec<_>>(),
            }),
        };
        close(&plain(&got), &c["out"], name, &mut bad);
    }
    finish(&bad);
}
