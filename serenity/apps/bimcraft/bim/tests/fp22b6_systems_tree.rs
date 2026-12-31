//! systems-tree.js (systems_tree.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/systems_tree_oracle.json by:
//!   node tests/oracle_js/systems_tree.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::cmp::Ordering;

use cc_bim::systems_tree::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn f(v: &J) -> f64 {
    match v {
        J::String(s) if s == "$Inf" => f64::INFINITY,
        J::String(s) if s == "$-Inf" => f64::NEG_INFINITY,
        J::String(s) if s == "$NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn pair(v: &J) -> (J, J) {
    (v["id"].clone(), v["name"].clone())
}
fn input(v: &J) -> TreeIn {
    TreeIn {
        systems: arr(&v["systems"])
            .iter()
            .map(|s| SysIn {
                id: s["id"].clone(),
                kind: s["kind"].as_str().unwrap().to_string(),
                key: s["key"].clone(),
                name: s["name"].clone(),
                color: s["color"].as_str().map(str::to_string),
                source: arr(&s["source"]).iter().map(pair).collect(),
                ids: arr(&s["ids"]),
            })
            .collect(),
        runs: arr(&v["runs"])
            .iter()
            .map(|r| RunIn {
                id: r["id"].clone(),
                system: if r["system"].is_null() { None } else { Some(r["system"].clone()) },
                size: r["size"].clone(),
                length: r["length"].clone(),
                ids: arr(&r["ids"]),
                open: arr(&r["open"]).iter().map(pair).collect(),
            })
            .collect(),
        fittings: arr(&v["fittings"])
            .iter()
            .map(|x| FittingIn {
                system: x["system"].clone(),
                what: x["what"].clone(),
                valve: x["valve"].as_bool().unwrap_or(false),
                n: x["n"].clone(),
                ids: arr(&x["ids"]),
            })
            .collect(),
        served: arr(&v["served"])
            .iter()
            .map(|x| ServedIn { system: x["system"].clone(), id: x["id"].clone(), name: x["name"].clone() })
            .collect(),
        loose: arr(&v["loose"]).iter().map(|x| LooseIn { id: x["id"].clone(), name: x["name"].clone() }).collect(),
    }
}
fn ord(o: Ordering) -> i32 {
    match o {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
fn rows_json(rows: &[Vec<J>]) -> J {
    J::Array(rows.iter().map(|r| J::Array(r.clone())).collect())
}

#[test]
fn size_value_and_orders() {
    let d = load("systems_tree_oracle.json");
    for c in d["size"].as_array().unwrap() {
        let l = if c["l"] == json!("$undef") { json!("undefined") } else { c["l"].clone() };
        let got = size_value(&l);
        let want = f(&c["out"]);
        assert!(got == want || (got.is_nan() && want.is_nan()) || (got - want).abs() < 1e-12, "size {l}: {got} vs {want}");
    }
    for c in d["nat"].as_array().unwrap() {
        assert_eq!(ord(natural(&c["a"], &c["b"])), f(&c["nat"]) as i32, "natural {c}");
        assert_eq!(ord(by_size(&c["a"], &c["b"])), f(&c["size"]) as i32, "bySize {c}");
    }
}

#[test]
fn trees_marks_filters_and_csv() {
    let d = load("systems_tree_oracle.json");
    let mut with_kinds = 0;
    for c in d["tree"].as_array().unwrap() {
        let inp = input(&c["inp"]);
        let t = build_systems_tree(&inp, None);
        with_kinds += t.kinds.len();
        close(&t.to_json(), &c["tree"], &format!("tree {}", c["inp"]));
        let marks: Vec<J> = tree_marks(&t).iter().map(|m| m.to_json(true)).collect();
        close(&J::Array(marks), &c["marks"], "marks");
        let rev = |a: &J, b: &J| cc_bim::js::locale_cmp(&cc_bim::jsv::sstr(Some(b)), &cc_bim::jsv::sstr(Some(a)));
        close(&build_systems_tree(&inp, Some(&rev)).to_json(), &c["rev"], "rev");
        for q in c["filters"].as_array().unwrap() {
            close(&filter_tree(&t, q["q"].as_str().unwrap()).to_json(), &q["out"], &format!("filter {}", q["q"]));
        }
        close(&rows_json(&tree_csv_rows(&t, None)), &c["csv"], "csv rows");
        let fmt = |x: f64| format!("{}m", cc_bim::js::to_fixed(x, 1));
        close(&rows_json(&tree_csv_rows(&t, Some(&fmt))), &c["csvFmt"], "csv rows fmt");
        assert_eq!(json!(csv_text(&tree_csv_rows(&t, None))), c["text"], "csvText");
    }
    assert!(with_kinds >= 10);
    for c in d["text"].as_array().unwrap() {
        let rows: Vec<Vec<J>> = c["rows"].as_array().unwrap().iter().map(arr).collect();
        assert_eq!(json!(csv_text(&rows)), c["out"], "csvText {}", c["rows"]);
    }
}
