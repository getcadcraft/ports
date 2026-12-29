//! civil-agent.js (0.17.0), the tools run on three small sites, `civilRollback`, the tool lists and `filterPoints`, against the
//! module run under Node:
//!   node ca_oracle.mjs > tests/data/civil_agent_oracle.json
//! (site A: feet with an alignment, a graded pad and two parcels; B: points only; M: metres. Each site's tools run in the order
//! the oracle ran them, because `points_add` changes the site. The sites are the project files the JS wrote.)

mod oracle_util;
use cc_civil::civil_agent as ca;
use cc_civil::civil_agent_more as more;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/civil_agent_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn project(o: &Value, k: &str) -> Project {
    Project::from_json(&o["in"]["projects"][k]).expect("project").0
}

#[test]
fn tools_run() {
    let o = oracle();
    for k in ["a", "b", "m"] {
        let mut p = project(&o, k);
        let mut sel: BTreeSet<String> = BTreeSet::new();
        let want = list(&o["runs"][k]);
        for (i, c) in want.iter().enumerate() {
            let name = c["name"].as_str().unwrap_or("");
            if name == "selected" {
                let got: Vec<String> = sel.iter().cloned().collect();
                let mut w: Vec<String> = list(&c["r"]["ok"]).iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
                w.sort();
                assert_eq!(got, w, "{k}: selected");
                continue;
            }
            let mut select = |nums: &[String], mode: &str| {
                if mode == "replace" {
                    sel = nums.iter().cloned().collect();
                } else {
                    for n in nums {
                        if mode == "add" {
                            sel.insert(n.clone());
                        } else {
                            sel.remove(n);
                        }
                    }
                }
                sel.len()
            };
            let r = ca::run(name, &mut p, &c["args"], &mut select);
            let label = format!("{k} #{i} {name}");
            match (&c["r"]["ok"], &c["r"]["error"]) {
                (ok, Value::Null) => {
                    let mut got = r.unwrap_or_else(|e| panic!("{label}: error {e}"));
                    if name == "profile_sample" && got["rows"].as_array().is_some_and(|r| r.len() > 40) {
                        let rows = list(&got["rows"]);
                        got["rows"] =
                            json!({ "n": rows.len(), "first": rows[0], "mid": rows[rows.len() / 2], "last": rows[rows.len() - 1] });
                    }
                    assert_same(ok, &got, &label);
                }
                (_, e) => assert_eq!(r.err().as_deref(), e.as_str(), "{label}"),
            }
        }
    }
}

#[test]
fn rollback() {
    let o = oracle();
    for k in ["a", "b", "m"] {
        let mut p = project(&o, k);
        let name = |n: &str| {
            let n = n.to_string();
            move |s: &mut Value| s["name"] = json!(n)
        };
        let st = |p: &Project| json!({ "undo": p.undo_stack.len(), "redo": p.redo_stack.len(), "name": p.state["name"] });
        p.change("c0", &mut name("C0"));
        p.change("c1", &mut name("C1"));
        p.undo();
        let before = st(&p);
        let tok = more::rollback_begin(&p);
        for (l, n) in [("x1", "X1"), ("x2", "X2"), ("x3", "X3")] {
            p.change(l, &mut name(n));
        }
        let during = st(&p);
        more::rollback(&mut p, &tok);
        let after = st(&p);
        let tok2 = more::rollback_begin(&p);
        for i in 0..60 {
            p.change(&format!("m{i}"), &mut name(&format!("M{i}")));
        }
        let d2 = json!({ "undo": p.undo_stack.len() });
        more::rollback(&mut p, &tok2);
        let w = &o["rollback"][k];
        assert_same(&w["before"], &before, &format!("{k} before"));
        assert_same(&w["during"], &during, &format!("{k} during"));
        assert_same(&w["after"], &after, &format!("{k} after"));
        assert_same(&w["many"]["during"], &d2, &format!("{k} many during"));
        assert_same(&w["many"]["after"], &st(&p), &format!("{k} many after"));
    }
}

#[test]
fn tool_lists_and_filter() {
    let o = oracle();
    let names = |v: &Value| list(v).iter().map(|d| d["name"].clone()).collect::<Vec<_>>();
    assert_same(&o["tools"]["all"], &more::civil_tools(true, true, true), "civilTools(all)");
    assert_same(&json!(o["tools"]["noSelect"]), &json!(names(&more::civil_tools(false, false, false))), "no hooks");
    assert_same(&json!(o["tools"]["save"]), &json!(names(&more::civil_tools(true, true, false))), "select and save");
    assert_same(&json!(o["tools"]["dwg"]), &json!(names(&more::civil_tools(false, false, true))), "dwg");
    let pts: Vec<Pt> = list(&o["in"]["filterPts"])
        .iter()
        .map(|p| Pt {
            n: p["n"].as_str().unwrap_or("").into(),
            x: p["x"].as_f64().unwrap_or(0.0),
            y: p["y"].as_f64().unwrap_or(0.0),
            z: None,
            d: p["d"].as_str().unwrap_or("").into(),
            blk: None,
        })
        .collect();
    let cases = [
        json!({}),
        json!({ "group": " tree " }),
        json!({ "description": "B" }),
        json!({ "within": { "minX": 0, "minY": 0, "maxX": 6, "maxY": 6 } }),
        json!({ "group": "GRD", "description": "a" }),
    ];
    let got: Vec<Value> = cases.iter().map(|a| json!(ca::filter_points(&pts, a).iter().map(|q| q.n.clone()).collect::<Vec<_>>())).collect();
    assert_same(&o["filter"], &json!(got), "filterPoints");
}
