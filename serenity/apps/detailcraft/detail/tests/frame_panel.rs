//! frame-panel.js (with cleanLoads, cleanDyn and normalLocks that cleanAnalysis calls) against the JS run under node.
//! Oracle data: tests/data/frame_panel_oracle.json, made with `node fp.mjs > frame_panel_oracle.json` in a copy of DetailCraft's
//! (CadCraft 0.17.0) app/frame/ directory: fp.mjs imports frame-panel.js, frame-loads-panel.js, frame-dynamics-panel.js and
//! frame-analytical.js and runs 8 hostile and one large analysis through cleanAnalysis, six loads and four dynamics settings, locks,
//! end and foot rules, and the drag steps; every expected value is what the JS returned.

mod common;
use cc_detail::frame_panel as fp;
use common::{arr, deq};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/frame_panel_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn clean_analysis_loads_dyn_and_locks() {
    let o = oracle();
    for (i, r) in arr(&o["analysis"]).iter().enumerate() {
        let got = fp::clean_analysis(&r["in"]).unwrap_or(Value::Null);
        deq(&got, &r["out"], &format!("analysis {i}"));
    }
    for (i, r) in arr(&o["loads"]).iter().enumerate() {
        let got = fp::clean_loads(Some(&r["in"])).unwrap_or(Value::Null);
        deq(&got, &r["out"], &format!("loads {i}"));
    }
    for (i, r) in arr(&o["dyn"]).iter().enumerate() {
        let got = fp::clean_dyn(Some(&r["in"])).unwrap_or(Value::Null);
        deq(&got, &r["out"], &format!("dyn {i}"));
    }
    for (i, r) in arr(&o["locks"]).iter().enumerate() {
        deq(&Value::Array(fp::normal_locks(Some(&r["in"]))), &r["out"], &format!("locks {i}"));
    }
    let t = |k: &str| format!("<{k}>");
    deq(&fp::default_analysis(&t), &o["default"], "default");
    assert_eq!(fp::MODES.len(), 8);
    assert_eq!(fp::DIRS.len(), 7);
    assert_eq!(fp::dir_key("down"), "down");
    assert_eq!(fp::dir_key("X"), "gx");
    assert_eq!(fp::dir_key("z"), "lz");
}

fn big(o: &Value) -> Value {
    let first = arr(&o["analysis"]).into_iter().next().unwrap_or(Value::Null);
    first["in"].clone()
}

#[test]
fn end_and_foot_rules_and_drag_steps() {
    let o = oracle();
    let a = fp::clean_analysis(&big(&o)).unwrap_or(Value::Null);
    // the JS ran these on the clean settings, as the panel does
    let raw = a.clone();
    let ends = arr(&o["ends"]);
    let mut k = 0;
    for end in ["start", "end"] {
        for id in ["m1", "m2", "m3", "m4"] {
            let want = &ends[k]["kind"];
            k += 1;
            assert_eq!(&json!(fp::end_kind(&raw, id, end)), want, "{end} {id}");
        }
    }
    let ids = |l: &[&str]| l.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    let sh = &ends[k]["shared"];
    assert_eq!(json!(fp::end_shared(&raw, &ids(&["m1", "m2"]), "start")), sh[0]);
    assert_eq!(json!(fp::end_shared(&raw, &ids(&["m2", "m2"]), "start")), sh[1]);
    assert_eq!(json!(fp::end_shared(&raw, &ids(&["m3"]), "end")), sh[2]);
    let mut a2 = raw.clone();
    fp::set_ends(&mut a2, &ids(&["m1", "m4", "m4"]), "end", "rigid", Some(&ids(&["m1", "m4"])));
    fp::set_ends(&mut a2, &ids(&["m3"]), "end", "rule", None);
    deq(&a2["ends"], &ends[k + 1]["after"], "ends after");

    let col = |x: f64, y: f64, z0: f64, z1: f64| json!({ "start": [x, y, z0], "end": [x, y, z1] });
    let cols = vec![col(0.0, 0.0, 0.0, 3000.0), col(5000.0, 0.0, 3000.0, 0.0), col(1.0, 2.0, 0.0, 3000.0), col(9.0, 9.0, 0.0, 3000.0)];
    let feet = arr(&o["feet"]);
    let f0 = &feet[0];
    let kinds: Vec<Value> = cols.iter().map(|c| json!(fp::foot_kind(&raw, c))).collect();
    assert_eq!(Value::Array(kinds), f0["kinds"]);
    assert_eq!(json!(fp::foot_shared(&raw, &cols[..1])), f0["shared"][0]);
    assert_eq!(json!(fp::foot_shared(&raw, &cols)), f0["shared"][1]);
    let springs: Vec<Value> = cols.iter().map(|c| fp::foot_spring(&raw, c).map_or(Value::Null, |k| json!(k))).collect();
    deq(&Value::Array(springs), &f0["spring"], "spring");
    let foots: Vec<Value> = cols.iter().map(|c| json!(fp::foot_of(c))).collect();
    deq(&Value::Array(foots), &f0["foot"], "foot");
    for (i, v) in ["fixed", "pinned", "free", "rule"].iter().enumerate() {
        let mut b = raw.clone();
        fp::set_feet(&mut b, &cols, v);
        deq(&b["supports"], &feet[1 + i]["supports"], &format!("setFeet {v}"));
    }
    for (i, (bases, k3)) in
        [("fixed", [10.0, 0.0, 5.0]), ("pinned", [0.0, 0.0, 7.0]), ("pinned", [0.0, 0.0, 0.0]), ("fixed", [0.0, 1e3, 0.0])]
            .iter()
            .enumerate()
    {
        let mut b = raw.clone();
        b["bases"] = json!(bases);
        fp::set_feet_spring(&mut b, &cols, *k3);
        deq(&b["supports"], &feet[5 + i]["supports"], &format!("setFeetSpring {i}"));
    }

    let snaps = arr(&o["snap"]);
    let mut k = 0;
    for mm in [0.5, 1.0, 3.0, 20.0, 500.0] {
        for metric in [true, false] {
            deq(&json!(fp::snap_step(mm, metric)), &snaps[k]["step"][2], &format!("snapStep {mm} {metric}"));
            k += 1;
        }
    }
    let cases: [(f64, f64, f64, f64); 10] = [
        (-5.0, 3000.0, 100.0, 0.0),
        (12.0, 3000.0, 100.0, 20.0),
        (1010.0, 3000.0, 100.0, 30.0),
        (1490.0, 3000.0, 100.0, 30.0),
        (1700.0, 3000.0, 100.0, 400.0),
        (2999.0, 3000.0, 100.0, 5.0),
        (3500.0, 3000.0, 100.0, 0.0),
        (1234.0, 3000.0, 250.0, 0.0),
        (1234.0, 3000.0, 100.0, 0.0),
        (1234.5, 2000.0, 50.0, 0.0),
    ];
    for (i, (s, l, step, tol)) in cases.iter().enumerate() {
        let (a, snap) = fp::snap_along(*s, *l, *step, *tol);
        let want = &snaps[k + i]["along"][3];
        deq(&json!(a), &want["a"], &format!("snapAlong {i}"));
        assert_eq!(json!(snap), want["snap"], "snapAlong {i}");
    }
}
