//! rc/barops.js against the JS run under node. Oracle data: tests/data/rc_barops_oracle.json, made with
//! `node --import ./reg.mjs o_barops.mjs rc_barops_oracle.json` (o_barops.mjs imports app/rc/barops.js, handbars.js and rebar.js of
//! DetailCraft 0.17.0; 17 records (single bars, hooks, cranks at laps, sets on straight and bent paths, laps by half and by place) with
//! and without settings; every expected value is what the JS returned, a refusal included).

mod common;
use cc_detail::rc::barops as bo;
use cc_detail::rebar::bar;
use common::{arr, deq};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_barops_oracle.json")).unwrap_or(Value::Null)
}
fn settings(si: &Value) -> Option<Value> {
    match si.as_u64() {
        Some(0) => Some(json!({ "code": "aci", "fc": 28, "fy": 420, "stock": 12000, "lapClass": "B" })),
        Some(1) => Some(json!({ "code": "ec2", "fc": 30, "fy": 500, "stock": 6000, "lapArc": 15 })),
        _ => None,
    }
}
fn bar_of(rec: &Value) -> cc_detail::rebar::Bar {
    bar(rec["bar"].as_str().unwrap_or("")).cloned().unwrap_or_else(|| unreachable_bar())
}
fn unreachable_bar() -> cc_detail::rebar::Bar {
    bar("#5").cloned().unwrap_or_else(|| std::process::abort())
}

#[test]
fn flip_places_at() {
    let o = oracle();
    let mut ok = 0;
    for r in arr(&o["flip"]) {
        let b = bar_of(&r["rec"]);
        let s = settings(&r["si"]);
        let got = match bo::flip_rec(&r["rec"], &b, s.as_ref()) {
            Ok(rec) => {
                ok += 1;
                json!({ "ok": true, "rec": rec })
            }
            Err(e) => e.to_json(),
        };
        deq(&got, &r["r"], &format!("flip {} {}", r["k"], r["si"]));
    }
    assert!(ok > 80, "{ok}");
    for r in arr(&o["places"]) {
        let b = bar_of(&r["rec"]);
        let got = bo::lap_places(&r["rec"], &b, settings(&r["si"]).as_ref());
        deq(&json!(got), &r["r"], &format!("places {} {}", r["k"], r["si"]));
    }
    for r in arr(&o["at"]) {
        let b = bar_of(&r["rec"]);
        let want = r["r"].as_i64().unwrap_or(-9);
        assert_eq!(bo::bar_at_place(&r["rec"], &b, common::n(&r["s"])), want, "at {} {}", r["k"], r["s"]);
    }
}

#[test]
fn split() {
    let o = oracle();
    let (mut ok, mut no) = (0, 0);
    for r in arr(&o["split"]) {
        let b = bar_of(&r["rec"]);
        let s = settings(&r["si"]);
        let got = match bo::split_rec(&r["rec"], &b, common::n(&r["kk"]), s.as_ref()) {
            Ok([a, c]) => {
                ok += 1;
                json!({ "ok": true, "recs": [a, c] })
            }
            Err(e) => {
                no += 1;
                e.to_json()
            }
        };
        deq(&got, &r["r"], &format!("split {} {} {}", r["k"], r["si"], r["kk"]));
    }
    assert!(ok > 100 && no > 100, "{ok} {no}");
}
