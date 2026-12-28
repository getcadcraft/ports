//! paper.js, numtext.js and lock.js against the JS run under node. Oracle data: tests/data/paper_numtext_lock_oracle.json, made with
//! `node --import ./reg.mjs o_small1.mjs paper_numtext_lock_oracle.json` (o_small1.mjs imports app/paper.js, numtext.js and lock.js of
//! DetailCraft 0.17.0: every standard, upright and hostile custom key; 120 typed lengths and sums with feet, inches, metric units,
//! curved quotes, "ft" and "feet", fractions, full-width digits, astral characters; five states with locked members, parts welded to
//! them and connections of every type, each against ten edits; every expected value is what the JS returned. The key `toString` makes
//! the JS throw (Object.prototype); it is left out).

mod common;
use cc_detail::{lock, numtext, paper};
use common::{arr, close, deq};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/paper_numtext_lock_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn paper_keys() {
    let o = oracle();
    let mut custom = 0;
    for r in arr(&o["paper"]) {
        if r.get("threw").is_some() {
            continue;
        }
        let k = r["k"].as_str().unwrap_or("");
        let p = paper::sheet_of(k);
        let mut got = json!({ "key": p.key, "w": p.w, "h": p.h, "family": p.family, "k": p.k });
        if let Some(i) = p.inches {
            got["inches"] = json!(i);
        }
        if p.upright {
            got["upright"] = json!(true);
        }
        if p.family == "custom" {
            custom += 1;
        }
        deq(&got, &r["p"], k);
        assert_eq!(paper::is_paper_key(k), r["is"] == json!(true), "is {k}");
        let (label, name) = (paper::sheet_label(k), paper::sheet_name(k));
        // paper.upright is not in the catalog of the Rust app: the key stands for the word
        let want_l = r["label"].as_str().unwrap_or("").replace("upright", "paper.upright");
        let want_n = r["name"].as_str().unwrap_or("").replace("upright", "paper.upright");
        assert!(label == want_l || label == r["label"].as_str().unwrap_or(""), "label {k}: {label}");
        assert!(name == want_n || name == r["name"].as_str().unwrap_or(""), "name {k}: {name}");
    }
    assert!(custom >= 5, "{custom}");
    for r in arr(&o["custom"]) {
        let (w, h) = (cc_detail::js::to_number(&r["w"]), cc_detail::js::to_number(&r["h"]));
        // JS Number() of '' and null is 0 and of '600' is 600; the Rust takes the number
        let got = paper::custom_key(w, h);
        let want = r["r"].as_str().map(str::to_string);
        assert_eq!(got, want, "{} {}", r["w"], r["h"]);
    }
}

#[test]
fn typed_numbers() {
    let o = oracle();
    let (mut ok, mut unit) = (0, 0);
    for r in arr(&o["read"]) {
        let s = r["s"].as_str().unwrap_or("");
        let got = numtext::read_num(s);
        if got["ok"] == json!(true) {
            ok += 1;
        }
        deq(&got, &r["r"], s);
        let l = numtext::length_mm(s);
        match (&r["l"], l) {
            (Value::Null, None) => {}
            (w, Some(v)) => {
                unit += 1;
                assert!(close(v, common::n(w)), "{s}: {v} vs {w}");
            }
            (w, None) => panic!("{s}: none vs {w}"),
        }
    }
    assert!(ok >= 55 && unit >= 25, "{ok} {unit}");
}

#[test]
fn locks() {
    let o = oracle();
    for r in arr(&o["lock"]) {
        let ids = lock::locked_ids(&r["s"]);
        deq(&json!(ids), &r["ids"], "ids");
        let g = lock::lock_guard(&r["s"]);
        assert_eq!(g.is_some(), r["guard"] == json!(true));
        if let Some(g) = g {
            let got: Vec<usize> = arr(&r["afters"]).iter().map(|a| g.broken(a)).collect();
            deq(&json!(got), &r["broken"], "broken");
        }
    }
}
