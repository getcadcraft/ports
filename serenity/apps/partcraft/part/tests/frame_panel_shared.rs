//! The parts of frame-panel.js that PartCraft shares with DetailCraft through cc-cad (cleanLoads, cleanDyn, normalLocks, the end and foot rules and
//! the drag steps), called by their cc-part paths. Oracle data: tests/data/frame_panel_shared_oracle.json, the file DetailCraft's
//! tests/data/frame_panel_oracle.json (made with node from the 0.17.0 app/frame/ directory, see tests/frame_panel.rs there); every expected value is
//! what the JS returned.

use cc_part::frame_panel as fp;
use serde_json::{Value, json};

fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// Deep equality, numbers to 1e-9; a NaN is null on the Rust side and "@nan" on the JS side; a key the JS leaves out may be null here.
fn deq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), w) => assert!(close(a.as_f64().unwrap_or(f64::NAN), n(w)), "{at}: {got} vs {want}"),
        (Value::Null, Value::String(s)) if s.starts_with('@') => {}
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {got} vs {want}");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                deq(x, y, &format!("{at}/{i}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let ka: Vec<&String> = a.keys().filter(|k| !a[*k].is_null() || b.contains_key(*k)).collect();
            let kb: Vec<&String> = b.keys().collect();
            assert_eq!(ka.len(), kb.len(), "{at}: keys {ka:?} vs {kb:?}");
            for k in kb {
                deq(a.get(k).unwrap_or(&Value::Null), &b[k], &format!("{at}/{k}"));
            }
        }
        (a, b) => assert_eq!(a, b, "{at}"),
    }
}

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/frame_panel_shared_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn clean_analysis_loads_dyn_and_locks() {
    let o = oracle();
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
}

/// What the JS cleaned its biggest analysis to (the rules below ran on that).
fn big(o: &Value) -> Value {
    let first = arr(&o["analysis"]).into_iter().next().unwrap_or(Value::Null);
    first["out"].clone()
}

#[test]
fn end_and_foot_rules_and_drag_steps() {
    let o = oracle();
    let a = big(&o);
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
