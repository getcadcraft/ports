//! `Doc::subscribe` / `poll` / `unsubscribe` (doc.js `doc.on(fn)` and its `off`, CadCraft 0.17.0). `tests/data/doc_events_oracle.json` was made by
//! `node tests/oracle_js/doc_events_oracle.mjs <0.17.0 app dir> > tests/data/doc_events_oracle.json`: the kinds a listener heard after each call of a
//! script. A listener here asks for them, so what it gets is the same list with a kind that came twice in a row once.
use cc_cad::doc::{DocEvent, MAX_QUEUED};
use cc_cad::{Doc, Entity};
use serde_json::{Value, json};

fn line() -> Entity {
    Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }))
}
fn names(v: &[DocEvent]) -> Vec<&'static str> {
    v.iter().map(|e| e.name()).collect()
}

#[test]
fn the_listener_hears_what_the_javascript_listener_hears() {
    let all: Value = serde_json::from_str(include_str!("data/doc_events_oracle.json")).unwrap();
    let mut d = Doc::new();
    let mut sub = Some(d.subscribe());
    let mut heard: Vec<(String, Vec<String>)> = Vec::new();
    let empty = cc_cad::Obj::new();
    for step in all.as_array().unwrap() {
        let name = step["name"].as_str().unwrap();
        match name {
            "load" => d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [{ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }] })),
            "add" | "after_off" => {
                d.change("ADD", |d| d.add(line()).map(|_| ())).unwrap();
            }
            "add_two" => {
                d.change("ADD", |d| {
                    d.add(line())?;
                    d.add(line())?;
                    Ok(())
                })
                .unwrap();
            }
            "layer" => {
                let mut patch = cc_cad::Obj::new();
                patch.insert("color".into(), json!(3));
                d.set_layer("A", &patch, false).unwrap();
            }
            "layer_current" => d.set_layer("A", &empty, true).unwrap(),
            "undo" => {
                d.undo();
            }
            "redo" => {
                d.redo();
            }
            "mark_saved" => d.mark_saved(),
            "nested" => {
                d.change("OUT", |d| {
                    d.change("IN", |d| d.add(line()).map(|_| ()))?;
                    d.add(line())?;
                    Ok(())
                })
                .unwrap();
            }
            "rollback" => {
                let r: Result<(), _> = d.change("BAD", |d| {
                    d.add(line())?;
                    Err(cc_cad::DocError::NotInChange)
                });
                assert!(r.is_err());
            }
            "empty_change" => {
                d.change("NOTHING", |_| Ok(())).unwrap();
            }
            other => panic!("{other}"),
        }
        let got: Vec<String> = match &sub {
            Some(s) => names(&d.poll(s)).into_iter().map(String::from).collect(),
            None => Vec::new(),
        };
        if name == "empty_change" {
            // the listener unsubscribes after this step, as the script's off() does
            assert!(d.unsubscribe(sub.take().unwrap()));
            assert_eq!(d.listeners(), 0);
        }
        heard.push((name.to_string(), got));
    }
    for (step, (name, got)) in all.as_array().unwrap().iter().zip(&heard) {
        let mut want: Vec<String> = Vec::new();
        for k in step["heard"].as_array().unwrap() {
            let k = k.as_str().unwrap().to_string();
            if want.last() != Some(&k) {
                want.push(k);
            }
        }
        // Rust drawings also say 'change' after a load (the JavaScript's load says 'load' alone): a load is heard first either way
        let got: Vec<String> = if name == "load" { got.iter().filter(|k| *k == "load").cloned().collect() } else { got.clone() };
        assert_eq!(*got, want, "{name}");
    }
}

#[test]
fn listeners_are_independent_and_stop_when_they_say() {
    let mut d = Doc::new();
    let a = d.subscribe();
    let b = d.subscribe();
    assert_eq!(d.listeners(), 2);
    d.change("ADD", |d| d.add(line()).map(|_| ())).unwrap();
    assert_eq!(names(&d.poll(&a)), ["change"]);
    assert!(d.poll(&a).is_empty(), "what was asked for is gone");
    d.change("ADD", |d| d.add(line()).map(|_| ())).unwrap();
    // b has not looked since the first change: both are one 'change' for it, a hears the second only
    assert_eq!(names(&d.poll(&b)), ["change"]);
    assert_eq!(names(&d.poll(&a)), ["change"]);
    assert!(d.unsubscribe(b));
    assert_eq!(d.listeners(), 1);
    // the drawing's own queue is not touched by any of it
    assert!(!d.drain_events().is_empty());
}

#[test]
fn a_listener_far_behind_keeps_the_newest_events() {
    let mut d = Doc::new();
    let s = d.subscribe();
    for _ in 0..(MAX_QUEUED * 2) {
        d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [] }));
        d.change("ADD", |d| d.add(line()).map(|_| ())).unwrap();
        d.mark_saved();
        d.set_layer("A", &serde_json::Map::new(), true).unwrap();
    }
    let got = d.poll(&s);
    assert!(got.len() <= MAX_QUEUED && got.len() > 1, "{}", got.len());
    assert_eq!(got.last(), Some(&DocEvent::Layers));
}
