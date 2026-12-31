//! lisp/react_watch.rs (lisp/react-watch.js: set, begin, nested, after, outside, markAll; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/react_watch_oracle.json` was made by `node tests/react_watch_oracle.mjs <0.17.0 app dir> > tests/data/react_watch_oracle.json`:
//! 25 scenarios on a drawing of three lines: command and object events, a command run inside another, the history commands, a routine's own
//! command, a reactor added while a command runs, steps made before a command, an object added and erased in one step, changes with no
//! command running (also while busy or with a change open), a drawing loaded, reactors turned off and on.

use cc_cad::entity::Entity;
use cc_cad::{Doc, MODEL};
use cc_engine::lisp::react_watch::{Ended, ReactorWatch};
use cc_lisp::reactors::ReactEvent;
use serde_json::{Value, json};

fn line(y: f64) -> Value {
    json!({ "type": "line", "layer": "0", "x1": 0, "y1": y, "x2": 5, "y2": y })
}
fn ended(s: &str) -> Ended {
    match s {
        "cancelled" => Ended::Cancelled,
        "failed" => Ended::Failed,
        _ => Ended::Ended,
    }
}
fn events(list: &[ReactEvent]) -> Value {
    Value::Array(
        list.iter()
            .map(|e| match e {
                ReactEvent::Cmd { event, name } => json!({ "kind": "cmd", "event": event, "name": name }),
                ReactEvent::Db { event, id, dwg } => json!({ "kind": "db", "event": event, "id": id, "dwg": dwg }),
                #[allow(unreachable_patterns)]
                other => panic!("event {other:?}"),
            })
            .collect(),
    )
}
fn change(d: &mut Doc, ops: &[Value]) {
    d.change("X", |d| {
        for o in ops {
            let all: Vec<u64> = d.model().filter_map(|e| e.id).collect();
            let kind = o[0].as_str().unwrap();
            let pick = |v: &Value| -> u64 {
                match v.as_str() {
                    Some("last") => *all.last().unwrap(),
                    _ => v.as_u64().and_then(|i| all.get(i as usize).copied()).unwrap_or(all[0]),
                }
            };
            match kind {
                "add" => {
                    d.add_in_id(Entity::from_value(&line(10.0 + all.len() as f64)), MODEL)?;
                }
                "update" => {
                    let id = pick(&o[1]);
                    let mut v = d.get(id).unwrap().to_value();
                    v["y2"] = json!(9.0 + all.len() as f64);
                    d.replace_in(id, Entity::from_value(&v), MODEL)?;
                }
                _ => d.remove_in(pick(&o[1]), MODEL)?,
            }
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn the_watch_tells_what_the_javascript_tells() {
    let w: Value = serde_json::from_str(include_str!("data/react_watch_oracle.json")).unwrap();
    assert!(w.as_object().unwrap().len() >= 25);
    for (name, sc) in w.as_object().unwrap() {
        let mut d = Doc::new();
        d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [line(0.0), line(1.0), line(2.0)] }));
        let mut watch = ReactorWatch::default();
        for (i, step) in sc["steps"].as_array().unwrap().iter().enumerate() {
            let a = step.as_array().unwrap();
            let op = a[0].as_str().unwrap();
            let mut got: Vec<ReactEvent> = Vec::new();
            match op {
                "set" => {
                    let st = a[1].as_array().unwrap();
                    let n = |k: usize| st[k].as_u64().unwrap() as usize;
                    watch.delivering = a.get(3).and_then(Value::as_bool).unwrap_or(false);
                    watch.set(&d, [n(0), n(1), n(2)], a[2].as_bool().unwrap());
                    watch.delivering = false;
                }
                "begin" => {
                    if watch.active() {
                        watch.begin(&d);
                    }
                }
                "change" => change(&mut d, a[1].as_array().unwrap()),
                "nested" => {
                    if watch.active() {
                        watch.nested(a[1].as_str().unwrap(), ended(a[2].as_str().unwrap()));
                    }
                }
                "delivering" => watch.delivering = a[1].as_bool().unwrap(),
                "after" => {
                    if watch.active() {
                        got = watch.after(&d, a[1].as_str().unwrap(), a[2].as_bool().unwrap(), ended(a[3].as_str().unwrap()), Some(7));
                    }
                }
                "outside" => {
                    let busy = a[1].as_bool().unwrap();
                    if a[2].as_bool().unwrap() {
                        d.change("hold", |d| {
                            assert!(watch.outside_events(d, busy, Some(7)).is_none());
                            Ok(())
                        })
                        .unwrap();
                    } else if let Some((ev, _)) = watch.outside_events(&d, busy, Some(7)) {
                        got = ev;
                    }
                }
                "load" => watch.on_load(&d),
                other => panic!("{other}"),
            }
            let want = sc["rec"][i]["delivered"].as_array().unwrap();
            let want_events = want.first().cloned().unwrap_or_else(|| json!([]));
            assert_eq!(events(&got), want_events, "{name} step {i} ({op})");
            assert_eq!(watch.active(), sc["rec"][i]["active"].as_bool().unwrap(), "{name} step {i} active");
        }
    }
}
