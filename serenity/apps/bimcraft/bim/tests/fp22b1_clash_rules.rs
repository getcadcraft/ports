//! clash-rules.js (clash_rules.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/clash_rules_oracle.json by:
//!   node tests/oracle_js/clash_rules.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::cell::Cell;

use cc_bim::clash::Element;
use cc_bim::clash_rules::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn els(v: &J) -> Vec<Element> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| Element {
            key: e["key"].as_f64().unwrap(),
            bx: [0, 1, 2, 3, 4, 5].map(|i| e["box"][i].as_f64().unwrap_or(f64::NAN)),
            tris: e["tris"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN) as f32).collect(),
        })
        .collect()
}
fn row_of(v: &J) -> ClashRow {
    ClashRow {
        a: v["a"].as_f64().unwrap(),
        b: v["b"].as_f64().unwrap(),
        point: v["point"].as_array().map(|p| [0, 1, 2].map(|i| p[i].as_f64().unwrap_or(f64::NAN))),
        depth: v["depth"].as_f64().unwrap(),
        kind: v.get("kind").and_then(J::as_str).map(str::to_string),
        touch: v.get("touch").and_then(J::as_bool).unwrap_or(false),
        gap: v.get("gap").and_then(J::as_f64),
    }
}
fn row_json(r: &ClashRow) -> J {
    let mut m = json!({"a": r.a, "b": r.b, "point": r.point, "depth": r.depth});
    if let Some(k) = &r.kind {
        m["kind"] = json!(k);
    }
    if let Some(g) = r.gap {
        m["gap"] = json!(g);
    }
    m
}
fn list(v: &J) -> Vec<J> {
    v.as_array().unwrap().clone()
}

#[test]
fn rule_sets_cleaning_lists_and_files() {
    let d = load("clash_rules_oracle.json");
    for c in d["clean"].as_array().unwrap() {
        close(&clean_rule_set(&c["raw"]).unwrap_or(J::Null), &c["out"], &format!("cleanRuleSet {}", c["raw"]));
    }
    let wrap = |r: Result<Vec<J>, &str>| match r {
        Ok(l) => json!({"ok": l}),
        Err(e) => json!({"err": e}),
    };
    for c in d["lists"].as_array().unwrap() {
        match c["what"].as_str().unwrap() {
            "cleanRuleSets" => close(&J::Array(clean_rule_sets(&list(&c["in"]))), &c["out"], "cleanRuleSets"),
            "many" => assert_eq!(
                clean_rule_sets(&(0..250).map(|i| json!({"name": format!("S{i}")})).collect::<Vec<_>>()).len() as u64,
                c["out"].as_u64().unwrap()
            ),
            "upsert" => {
                let i = &c["in"];
                close(&wrap(upsert_rule_set(&list(&i["list"]), &i["set"], i["was"].as_str())), &c["out"], &format!("upsert {i}"));
            }
            "copy" => close(&J::Array(copy_rule_set(&list(&c["list"]), c["name"].as_str().unwrap())), &c["out"], "copy"),
            "copy twice" => {
                let cl = list(&d["lists"].as_array().unwrap().iter().find(|x| x["what"] == "copy").unwrap()["list"]);
                close(&J::Array(copy_rule_set(&copy_rule_set(&cl, "Set1"), "Set1")), &c["out"], "copy twice");
            }
            "remove" => close(&J::Array(remove_rule_set(&list(&c["list"]), c["name"].as_str().unwrap())), &c["out"], "remove"),
            w => panic!("{w}"),
        }
    }
}

#[test]
fn export_and_import() {
    let d = load("clash_rules_oracle.json");
    let cl = list(&d["lists"].as_array().unwrap().iter().find(|x| x["what"] == "copy").unwrap()["list"]);
    for c in d["io"].as_array().unwrap() {
        match c["what"].as_str().unwrap() {
            "export all" => assert_eq!(export_rule_sets(&list(&c["list"]), None), c["text"].as_str().unwrap()),
            "export none" => assert_eq!(export_rule_sets(&[], None), c["text"].as_str().unwrap()),
            "export names" => {
                let names: Vec<String> = c["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
                assert_eq!(export_rule_sets(&list(&c["list"]), Some(&names)), c["text"].as_str().unwrap());
            }
            "import" => {
                let src = match &c["src"] {
                    J::String(s) => Some(s.clone()),
                    J::Object(o) => Some("x".repeat(usize::try_from(o["repeat"].as_u64().unwrap()).unwrap())),
                    _ => None,
                };
                let on = c["onClash"].as_str().unwrap_or("rename");
                let r = import_rule_sets(src.as_deref(), &cl, on);
                let got = json!({"list": r.list, "added": r.added, "renamed": r.renamed, "replaced": r.replaced, "skipped": r.skipped});
                let mut got = got;
                if let Some(e) = r.error {
                    got["error"] = json!(e);
                }
                close(&got, &c["out"], &format!("import {} {}", c["src"], c["onClash"]));
            }
            w => panic!("{w}"),
        }
    }
}

#[test]
fn soft_clashes_match() {
    let d = load("clash_rules_oracle.json");
    let mut found = 0;
    for c in d["soft"].as_array().unwrap() {
        let (a, b) = (els(&c["A"]), els(&c["B"]));
        let hard: Vec<ClashRow> = c["hard"].as_array().unwrap().iter().map(row_of).collect();
        let pairs: Vec<[f64; 2]> =
            c["skip"].as_array().map(|p| p.iter().map(|q| [q[0].as_f64().unwrap(), q[1].as_f64().unwrap()]).collect()).unwrap_or_default();
        let skipf = skip_from_pairs(&pairs);
        let skip: Option<Skip<'_>> = if c["skip"].is_null() { None } else { Some(&skipf) };
        let stop_at = c["stopAt"].as_u64().unwrap();
        let n = Cell::new(0u64);
        let stop = || {
            n.set(n.get() + 1);
            n.get() > stop_at
        };
        let stopf: Option<&dyn Fn() -> bool> = if stop_at > 0 { Some(&stop) } else { None };
        let got = soft_clashes(&a, &b, c["clearance"].as_f64().unwrap(), skip, &hard, stopf);
        found += got.len();
        close(&J::Array(got.iter().map(row_json).collect()), &c["out"], &format!("softClashes {}", c["clearance"]));
    }
    assert!(found > 20);
}

#[test]
fn run_rule_set_matches() {
    let d = load("clash_rules_oracle.json");
    let grid = els(&d["run"][0]["grid"]);
    let cats = d["run"][0]["cats"].as_object().unwrap().clone();
    let keys_of = |c: &str| -> Vec<f64> {
        cats.get(c).map(|v| v.as_array().unwrap().iter().map(|k| k.as_f64().unwrap()).collect()).unwrap_or_default()
    };
    let prepare = |ka: &[f64], kb: &[f64], joined: bool| {
        let f = |ks: &[f64]| grid.iter().filter(|e| ks.contains(&e.key)).cloned().collect::<Vec<_>>();
        Prepared {
            a: f(ka),
            b: f(kb),
            skip: if joined { Some(Box::new(|x: f64, y: f64| (x + y) % 9.0 == 0.0) as Box<dyn Fn(f64, f64) -> bool>) } else { None },
        }
    };
    let engine = |a: &[Element], b: &[Element], _tol: f64, skip: Option<Skip<'_>>, touch: bool| -> Vec<ClashRow> {
        let mut rows = Vec::new();
        for x in a {
            for y in b {
                if x.key == y.key || (x.key * 7.0 + y.key * 3.0) % 5.0 != 0.0 || skip.is_some_and(|f| f(x.key, y.key)) {
                    continue;
                }
                let s = x.key + y.key;
                rows.push(ClashRow {
                    a: x.key,
                    b: y.key,
                    point: Some([x.key, y.key, 0.0]),
                    depth: (s % 7.0) / 100.0 + 0.001,
                    kind: None,
                    touch: touch && s % 4.0 == 0.0,
                    gap: None,
                });
            }
        }
        rows
    };
    let sys = |k: f64| {
        if k % 3.0 == 0.0 {
            Some("S1".to_string())
        } else if k % 3.0 == 1.0 {
            Some("S2".to_string())
        } else {
            None
        }
    };
    let host = |k: f64| {
        if k % 5.0 == 0.0 {
            Some(k + 1.0)
        } else if k % 7.0 == 0.0 {
            Some(k - 1.0)
        } else {
            None
        }
    };
    let mut nonempty = 0;
    for c in d["run"].as_array().unwrap().iter().skip(1) {
        let stop_after = c["stopAfter"].as_u64().unwrap();
        let n = Cell::new(0u64);
        let stop = || {
            let v = n.get();
            n.set(v + 1);
            v >= stop_after
        };
        let mut checked: Vec<J> = Vec::new();
        let mut dropped: Vec<J> = Vec::new();
        let mut ck = |a: &str, b: &str, ka: &[f64], kb: &[f64]| checked.push(json!({"a": a, "b": b, "ka": ka, "kb": kb}));
        let mut dr = |r: &ClashRow, why: &str| dropped.push(json!({"a": r.a, "b": r.b, "depth": r.depth, "kind": r.kind, "why": why}));
        let mut env = RunEnv {
            keys_of: &keys_of,
            prepare: &prepare,
            clashes: &engine,
            system_of: Some(&sys),
            host_of: Some(&host),
            stop: if stop_after > 0 { Some(&stop) } else { None },
            checked: Some(&mut ck),
            dropped: Some(&mut dr),
        };
        let (raw, notes) = run_rule_set(&c["rs"], &mut env).unwrap();
        nonempty += usize::from(!raw.is_empty());
        close(&J::Array(raw.iter().map(row_json).collect()), &c["out"]["raw"], &format!("runRuleSet {} {}", c["rs"]["name"], stop_after));
        assert_eq!(json!(notes), c["out"]["notes"], "notes {}", c["rs"]["name"]);
        close(&J::Array(checked), &c["checked"], "checked");
        close(&J::Array(dropped), &c["dropped"], "dropped");
    }
    assert!(nonempty >= 4);
    assert_eq!(
        run_rule_set(
            &J::Null,
            &mut RunEnv {
                keys_of: &keys_of,
                prepare: &prepare,
                clashes: &engine,
                system_of: None,
                host_of: None,
                stop: None,
                checked: None,
                dropped: None
            }
        )
        .err(),
        Some("clash.rules.noname")
    );
}
