//! purchase.js (BimCraft 0.17.0) against the JavaScript. Expected values are recorded by the Node oracle in data/fp22_b2_purchase_oracle.json:
//!   node tests/fp22_b2_purchase_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jnum, jobj, jstr};
use cc_bim::purchase as p;
use serde_json::{Map, Value as J};

const DOC: &str = include_str!("data/fp22_b2_purchase_oracle.json");

fn n(v: &J) -> Option<f64> {
    match v {
        J::Number(x) => x.as_f64(),
        _ => None,
    }
}

fn run(f: &str, a: &[J]) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let opt = |o: Option<f64>| o.map_or(J::Null, jnum);
    let map = |m: Option<Map<String, J>>| m.map_or(J::Null, J::Object);
    Some(Ok(match f {
        "parsePrice" => opt(a0.as_str().and_then(p::parse_price).or_else(|| n(&a0).and_then(|x| p::parse_price(&cc_bim::js::num_str(x))))),
        "parseLeadDays" => {
            opt(a0.as_str().and_then(p::parse_lead_days).or_else(|| n(&a0).and_then(|x| p::parse_lead_days(&cc_bim::js::num_str(x)))))
        }
        "addDays" => {
            let days = n(&a1).or_else(|| a1.as_str().map(cc_bim::js::str_num)).unwrap_or(f64::NAN);
            match p::add_days(a0.as_str().unwrap_or(""), days) {
                Some(s) => jstr(&s),
                None => return Some(Err("invalid".into())),
            }
        }
        "cleanPurchase" => p::clean_purchase_json(&a0),
        "isEmpty" => J::Bool(p::is_empty(&a0)),
        "purchaseRows" => J::Array(p::purchase_rows(&a0).iter().map(|r| J::Array(r.iter().map(|s| jstr(s)).collect())).collect()),
        "readPurchase" => map(p::read_purchase(&a0)),
        "toSourceAttrs" => J::Object(p::to_source_attrs(&a0)),
        "fromSourceAttrs" => map(p::from_source_attrs(&a0)),
        "lineMatches" => {
            let g = |k: &str| a0.get(k).and_then(n).unwrap_or(0.0);
            let l = p::Line {
                name: String::new(),
                maker: String::new(),
                model: String::new(),
                purchase: J::Null,
                qty: g("qty"),
                ids: vec![],
                parts: vec![],
                no_order: false,
                ordered_qty: g("orderedQty"),
                received_qty: g("receivedQty"),
                due: String::new(),
                orders: vec![],
                order_date: String::new(),
                state: String::new(),
                late: a0.get("late") == Some(&J::Bool(true)),
                total: None,
            };
            J::Bool(p::line_matches(&l, a1.as_str().unwrap_or("")))
        }
        "purchaseList" => {
            let t = |k: &str, params: Option<&J>| {
                format!("{k}{}", params.map_or(String::new(), |q| serde_json::to_string(q).unwrap_or_default()))
            };
            let money = |x: f64, c: &str| format!("[{c} {}]", cc_bim::js::num_str(x));
            let custom = a1.get("money").and_then(J::as_str) == Some("custom");
            let o = p::ListOpts {
                t: &t,
                money: if custom { Some(&money) } else { None },
                today: a1.get("today").and_then(J::as_str).unwrap_or(""),
                show: a1.get("show").and_then(J::as_str).unwrap_or(""),
            };
            let _ = jobj(vec![]);
            p::purchase_list(&a0, &o).to_json()
        }
        _ => return None,
    }))
}

#[test]
fn purchase_matches_the_javascript() {
    let bad = fp22_b2_common::check(DOC, 250, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
