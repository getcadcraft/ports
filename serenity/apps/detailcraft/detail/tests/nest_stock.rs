//! nest.js `stockFor` and `readStockBy` (and the nesting that uses them) against the JS run under node. Oracle data:
//! tests/data/nest_stock_oracle.json, made with `node --import ./reg.mjs o_nest.mjs nest_stock_oracle.json` (o_nest.mjs imports
//! app/nest.js of DetailCraft 0.17.0: 30 typed stock rules, hostile ones included; 11 stock settings against 16 profile names; the
//! nesting of 40 seeded pieces with five of those settings and two kerfs; every expected value is what the JS returned).

mod common;
use cc_detail::nest::{Piece, Stock, nest_bars, nest_json, read_stock_by, stock_for};
use common::{arr, deq, n};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/nest_stock_oracle.json")).unwrap_or(Value::Null)
}
fn stock_of(v: &Value) -> Stock {
    match v {
        Value::Array(a) => Stock::All(a.iter().map(n).collect()),
        Value::Object(m) => Stock::Per(m.iter().map(|(k, v)| (k.clone(), arr(v).iter().map(n).collect())).collect()),
        _ => Stock::All(vec![]),
    }
}

#[test]
fn rules_and_lookups() {
    let o = oracle();
    let mut bad = 0;
    for r in arr(&o["read"]) {
        let text = r["t"].as_str().unwrap_or("");
        let (by, b) = read_stock_by(text);
        bad += b.len();
        let mut m = serde_json::Map::new();
        for (k, v) in by {
            m.insert(k, json!(v));
        }
        deq(&json!({ "by": m, "bad": b }), &r["r"], &format!("{text:?}"));
    }
    assert!(bad >= 10, "{bad}");
    for r in arr(&o["stock"]) {
        let got = stock_for(&stock_of(&r["s"]), r["p"].as_str().unwrap_or(""));
        deq(&json!(got), &r["r"], &format!("{} {}", r["s"], r["p"]));
    }
}

#[test]
fn nesting_with_those_stocks() {
    let o = oracle();
    let pieces: Vec<Piece> = arr(&o["pieces"])
        .iter()
        .map(|p| Piece {
            mark: p["mark"].as_str().unwrap_or("").to_string(),
            profile: p["profile"].as_str().unwrap_or("").to_string(),
            material: p["material"].as_str().unwrap_or("").to_string(),
            length: n(&p["length"]),
            count: n(&p["count"]),
        })
        .collect();
    for r in arr(&o["nest"]) {
        let got = nest_json(&nest_bars(&pieces, &stock_of(&r["s"]), n(&r["kerf"]), 5.0, 500.0));
        deq(&got, &r["r"], &format!("{} {}", r["s"], r["kerf"]));
    }
}
