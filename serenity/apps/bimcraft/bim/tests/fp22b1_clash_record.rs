//! clash-record.js (clash_record.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/clash_record_oracle.json by:
//!   node tests/oracle_js/clash_record.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashSet;

use cc_bim::clash_record::*;
use common_e::{close, load};
use serde_json::{Map, Value as J, json};

/// The words function the oracle used: the key, and `{name=value,…}` with the names sorted when there are values.
fn words(k: &str, p: &[(&str, String)]) -> String {
    if p.is_empty() {
        return k.to_string();
    }
    let mut v: Vec<String> = p.iter().map(|(a, b)| format!("{a}={b}")).collect();
    v.sort_by_key(|s| s.split('=').next().unwrap_or_default().to_string());
    format!("{k}{{{}}}", v.join(","))
}
fn keys_of(v: &J) -> Vec<i64> {
    v.as_array().map(|a| a.iter().filter_map(J::as_i64).collect()).unwrap_or_default()
}
fn side(v: &J) -> SideIn {
    SideIn { def: v["def"].clone(), keys: keys_of(&v["keys"]) }
}

#[test]
fn rules_and_build_record() {
    let d = load("clash_record_oracle.json");
    for c in d["rules"].as_array().unwrap() {
        let o = &c["opts"];
        let (tol, joined, touch) = if o.is_null() {
            (0.0, true, false)
        } else {
            (
                o.get("tol").map_or(0.0, |t| t.as_f64().unwrap_or(f64::NAN)),
                o.get("joined").is_none_or(|j| j.as_bool().unwrap_or(true)),
                o.get("touch").and_then(J::as_bool).unwrap_or(false),
            )
        };
        let set = if c["set"].is_null() { None } else { Some(&c["set"]) };
        close(&J::Array(rules_of(set, tol, joined, touch)), &c["out"], &format!("rulesOf {c}"));
    }
    let levels = d["levels"].as_object().unwrap();
    let guids = d["guids"].as_object().unwrap();
    let mut made = 0;
    for (i, b) in d["build"].as_array().unwrap().iter().enumerate() {
        let inp = &b["in"];
        let level_of = |k: i64| levels.get(&k.to_string()).and_then(J::as_str).unwrap_or_default().to_string();
        let guid_of = |k: i64| guids.get(&k.to_string()).and_then(J::as_str).map(str::to_string);
        let input = BuildInput {
            at: inp.get("at").cloned().unwrap_or(J::Null),
            who: inp.get("who").and_then(J::as_str).unwrap_or_default().to_string(),
            ms: inp.get("ms").map_or(0.0, |m| m.as_f64().unwrap_or(f64::NAN)),
            files: inp.get("files").and_then(J::as_array).cloned().unwrap_or_default(),
            rule_set: inp.get("ruleSet").and_then(J::as_str).unwrap_or_default().to_string(),
            rules: inp.get("rules").and_then(J::as_array).cloned().unwrap_or_default(),
            checks: inp["checks"].as_array().unwrap().iter().map(|c| CheckIn { a: side(&c["a"]), b: side(&c["b"]) }).collect(),
            universe: inp.get("universe").map(keys_of).unwrap_or_default(),
            no_shape: inp
                .get("noShape")
                .and_then(J::as_array)
                .map(|a| {
                    a.iter()
                        .map(|e| NoShape {
                            key: e["key"].as_i64().unwrap(),
                            guid: e["guid"].as_str().unwrap_or_default().to_string(),
                            name: e["name"].as_str().unwrap_or_default().to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            drawn: inp.get("drawn").map(keys_of).unwrap_or_default().into_iter().collect::<HashSet<_>>(),
            joined: inp
                .get("joined")
                .and_then(J::as_array)
                .map(|a| a.iter().map(|p| [p[0].as_i64().unwrap(), p[1].as_i64().unwrap()]).collect())
                .unwrap_or_default(),
            dropped: inp
                .get("dropped")
                .and_then(J::as_array)
                .map(|a| {
                    a.iter()
                        .map(|e| Dropped {
                            a: e["a"].as_i64().unwrap(),
                            b: e["b"].as_i64().unwrap(),
                            why: e["why"].as_str().unwrap().to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            level_of: &level_of,
            guid_of: &guid_of,
            tested: inp.get("tested").map_or(0.0, |m| m.as_f64().unwrap_or(f64::NAN)),
            found: inp.get("found").map_or(0.0, |m| m.as_f64().unwrap_or(f64::NAN)),
            approved: inp.get("approved").map_or(0.0, |m| m.as_f64().unwrap_or(f64::NAN)),
        };
        let (rec, keys) = build_record(&input);
        let mut km = Map::new();
        for (r, v) in keys {
            km.insert(r.to_string(), json!(v));
        }
        made += usize::from(rec.is_some());
        let got = json!({"record": rec.unwrap_or(J::Null), "keys": km});
        close(&got, &b["out"], &format!("buildRecord {i}"));
    }
    assert_eq!(made, 3);
}

#[test]
fn diff_clean_describe_and_csv() {
    let d = load("clash_record_oracle.json");
    for c in d["diff"].as_array().unwrap() {
        let get = |k: &str| c.get(k).filter(|v| !v.is_null());
        close(&J::Array(diff_records(get("prev"), get("next"))), &c["out"], &format!("diffRecords {} {}", c["i"], c["j"]));
    }
    for c in d["clean"].as_array().unwrap() {
        let got = clean_record(&c["raw"]).unwrap_or(J::Null);
        close(&got, &c["out"], &format!("cleanRecord {}", c["raw"]));
    }
    for c in d["describe"].as_array().unwrap() {
        let rec = &c["rec"];
        assert!((left_out(rec) - c["left"].as_f64().unwrap()).abs() < 1e-9);
        let (summary, sections) = describe_record(rec, &words);
        let got = json!({
            "summary": summary,
            "sections": sections.iter().map(|s| json!({"id": s.id, "title": s.title, "lines": s.lines.iter().map(|l| match &l.reason { Some(r) => json!({"text": l.text, "reason": r}), None => json!({"text": l.text}) }).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        });
        assert_eq!(got, c["d"], "describeRecord");
        assert_eq!(record_csv(rec, &words), c["csv"].as_str().unwrap(), "recordCsv");
    }
    for c in d["runLine"].as_array().unwrap() {
        let r = if c["rec"].is_null() { None } else { Some(&c["rec"]) };
        assert_eq!(run_line(r), c["out"].as_str().unwrap());
    }
    // each value was checked against `Number.prototype.toLocaleString()` under node
    for (v, want) in [
        (1234567.8915, "1,234,567.892"),
        (0.0005, "0.001"),
        (2.0005, "2.001"),
        (1.0015, "1.002"),
        (-0.0, "-0"),
        (1e21, "1,000,000,000,000,000,000,000"),
        (0.1 + 0.2, "0.3"),
        (12345.6785, "12,345.679"),
        (999.9996, "1,000"),
        (-0.5, "-0.5"),
        (1000.0, "1,000"),
        (0.0, "0"),
        (123.0, "123"),
    ] {
        assert_eq!(locale_n(v), want, "{v}");
    }
}
