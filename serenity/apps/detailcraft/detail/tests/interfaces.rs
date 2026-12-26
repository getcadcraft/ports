//! `modelaudit/interfaces.js` and `interfaces-detailcraft.js` against the JS run under node. Oracle data:
//! tests/data/interfaces_oracle.json, made with `node if.mjs` (a script that imports both modules: openingRules on four sets of
//! walls and openings (14 openings with every kind of fault), interfaceProblems with and without a language lookup, byPair,
//! penetrationRules on seven crossings and three sleeves, and dcInterfaces on four DetailCraft models (framed panels and concrete
//! walls)). JSON cannot hold `undefined` or NaN: the oracle writes them "@undef" and "@NaN"; here "@undef" is an absent key (null in
//! an answer) and "@NaN" an unusable text (or "$NaN" in an answer).

use cc_detail::interfaces::*;
use serde_json::{Map, Value};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/interfaces_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// An input as Rust takes it: "@undef" keys dropped, "@NaN" a text no number is.
fn input(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| *x != "@undef").map(|(k, x)| (k.clone(), input(x))).collect::<Map<_, _>>())
        }
        Value::Array(a) => Value::Array(a.iter().map(input).collect()),
        Value::String(s) if s == "@NaN" => Value::from("x"),
        other => other.clone(),
    }
}
fn same(g: &Value, w: &Value) -> bool {
    match (g, w) {
        (Value::Null, Value::String(s)) => s == "@undef",
        (Value::String(a), Value::String(b)) if a == "$NaN" => b == "@NaN",
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9 * (1.0 + b.as_f64().unwrap_or(0.0).abs())
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)),
        (Value::Object(a), Value::Object(b)) => {
            a.iter().all(|(k, v)| b.get(k).map_or(v.is_null(), |w| same(v, w)))
                && b.iter().all(|(k, w)| a.get(k).is_some_and(|v| same(v, w)) || w == "@undef")
        }
        _ => g == w,
    }
}
fn all_same(g: &[Value], w: &Value, what: &str) {
    let w = list(w);
    assert_eq!(g.len(), w.len(), "{what}");
    for (a, b) in g.iter().zip(&w) {
        assert!(same(a, b), "{what}: {a} vs {b}");
    }
}

#[test]
fn opening_rules_problems_and_pairs() {
    let o = oracle();
    let rules = list(&o["rules"]);
    assert_eq!(rules.len(), 4);
    let mut total = 0;
    for (i, r) in rules.iter().enumerate() {
        let s = &r["s"];
        let limits = input(&s["limits"]);
        let got =
            opening_rules(&list(&input(&s["walls"])), &list(&input(&s["openings"])), if limits.is_null() { None } else { Some(&limits) });
        total += got.len();
        all_same(&got, &r["v"], &format!("findings of set {i}"));
        assert!(
            same(&merge_interface_limits(if limits.is_null() { None } else { Some(&limits) }), &r["merged"]),
            "limits of set {i}: {}",
            merge_interface_limits(Some(&limits))
        );
        let p = &o["problems"][i];
        all_same(&interface_problems(&got, None, "element"), &p["plain"], &format!("problems of set {i}"));
        let t = |k: &str, v: &Value| -> String {
            if k.starts_with("iface.why") {
                format!("T:{k}:{}", cc_detail::js::num_to_string(v["by"].as_f64().unwrap_or(f64::NAN)))
            } else if k == "iface.opening.fit" {
                format!("FIT {}", v["why"].as_str().unwrap_or(""))
            } else {
                k.to_string()
            }
        };
        all_same(&interface_problems(&got, Some(&t), "k"), &p["tr"], &format!("translated problems of set {i}"));
        all_same(&by_pair(&got), &p["pairs"], &format!("pairs of set {i}"));
    }
    assert!(total >= 30, "the oracle must hold real findings: {total}");
}

#[test]
fn penetrations() {
    let o = oracle();
    let c = &o["cross"];
    let cross = list(&input(&c["cross"]));
    let sleeves = list(&input(&c["sleeves"]));
    all_same(&penetration_rules(&cross, &sleeves, None), &c["v"], "penetrations");
    let reach = serde_json::json!({ "sleeveReach": 5 });
    all_same(&penetration_rules(&cross, &[], Some(&reach)), &c["v0"], "penetrations without sleeves");
}

#[test]
fn detailcraft_walls_and_openings() {
    let o = oracle();
    let dcs = list(&o["dc"]);
    assert_eq!(dcs.len(), 4);
    for (i, d) in dcs.iter().enumerate() {
        let st = input(&d["st"]);
        let (walls, openings) = dc_interface_input(&st);
        if !d["input"].is_null() {
            all_same(&walls, &d["input"]["walls"], &format!("walls of model {i}"));
            all_same(&openings, &d["input"]["openings"], &format!("openings of model {i}"));
        }
        let r = dc_interfaces(&st, None, None);
        all_same(&r.findings, &d["v"]["findings"], &format!("findings of model {i}"));
        all_same(&r.problems, &d["v"]["problems"], &format!("problems of model {i}"));
        all_same(&r.pairs, &d["v"]["pairs"], &format!("pairs of model {i}"));
        assert_eq!(r.checked as u64, d["v"]["checked"].as_u64().unwrap_or(999));
        let lim = serde_json::json!({ "lintelOver": 800 });
        let t = |k: &str, v: &Value| {
            if k == "iface.lintel.missing" {
                format!("L {}", cc_detail::js::num_to_string(v["width"].as_f64().unwrap_or(f64::NAN)))
            } else {
                k.to_string()
            }
        };
        let r2 = dc_interfaces(&st, Some(&lim), Some(&t));
        all_same(&r2.problems, &d["tr"]["problems"], &format!("translated problems of model {i}"));
    }
}
