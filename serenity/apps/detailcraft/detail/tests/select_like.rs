//! select-like.js against the JS run under node. Oracle data: tests/data/select_like_oracle.json, made with
//! `node --import ./reg.mjs o_sel.mjs select_like_oracle.json` (o_sel.mjs imports app/select-like.js of DetailCraft 0.17.0: eight members
//! (mixed case profiles, missing profile, phase 0, a string phase) and eight connections of seven types; twelve selections against five
//! hidden phase sets; every expected value is what the JS returned).

mod common;
use cc_detail::select_like::{Marks, same_refs, similar_refs};
use common::{arr, deq};
use serde_json::{Value, json};
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/select_like_oracle.json")).unwrap_or(Value::Null)
}
fn map(v: &Value) -> HashMap<String, String> {
    arr(v).iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect()
}

#[test]
fn similar_and_same() {
    let o = oracle();
    let (asm_of, asm_mark) = (map(&o["asmOf"]), map(&o["asmMark"]));
    let marks = Marks { asm_of: &asm_of, asm_mark: &asm_mark };
    let (mut s_some, mut s_none) = (0, 0);
    for r in arr(&o["sim"]) {
        let got = similar_refs(&o["state"], &arr(&r["refs"]), &arr(&r["hidden"]));
        if got.is_some() {
            s_some += 1
        } else {
            s_none += 1
        }
        deq(&json!(got), &r["r"], &format!("similar {} {}", r["refs"], r["hidden"]));
    }
    let (mut m_some, mut m_none) = (0, 0);
    for r in arr(&o["same"]) {
        let got = same_refs(&o["state"], &arr(&r["refs"]), r["what"].as_str().unwrap_or(""), &marks, &arr(&r["hidden"]));
        if got.is_some() {
            m_some += 1
        } else {
            m_none += 1
        }
        deq(&json!(got), &r["r"], &format!("same {} {} {}", r["what"], r["refs"], r["hidden"]));
    }
    assert!(s_some == 50 && s_none == 10 && m_some == 80 && m_none == 100, "{s_some} {s_none} {m_some} {m_none}");
}
