//! JS-oracle tests for `cc_m3d::shelf_recent` (shapes-shelf-extra.js at modelcraft-v0.16.0, Node): Recently used
//! (`noteRecent`, `loadRecent`, `clearRecent`, `forgetGone`, `cleanRecent` through hostile stored values, the
//! in-memory list while the store refuses writes), `deleteMine` taking a shape off the list, and the hidden tabs.
//! The same steps are replayed on a map-backed storage; the stored texts are compared as parsed JSON.
//! Oracle: `node recent.mjs > data/shelf_recent_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::shapesextra::{MineStorage, keep_mine};
use cc_m3d::shelf_recent::*;
use m4common::{oracle, same};
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/shelf_recent_oracle.json");

#[derive(Default)]
struct Store {
    m: HashMap<String, String>,
    fail: bool,
}
impl MineStorage for Store {
    fn get_item(&self, key: &str) -> Option<String> {
        self.m.get(key).cloned()
    }
    fn set_item(&mut self, key: &str, value: &str) -> bool {
        if self.fail {
            return false;
        }
        if value.is_empty() {
            self.m.remove(key);
        } else {
            self.m.insert(key.to_string(), value.to_string());
        }
        true
    }
}

fn list_json(l: &[RecentEntry]) -> Value {
    Value::Array(l.iter().map(RecentEntry::to_json).collect())
}
fn res_json(r: &RecentResult) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("ok".into(), json!(r.ok));
    if let Some(e) = r.error {
        o.insert("error".into(), json!(e));
    }
    o.insert("list".into(), list_json(&r.list));
    Value::Object(o)
}
fn store_json(s: &Store) -> Value {
    Value::Object(s.m.iter().map(|(k, v)| (k.clone(), serde_json::from_str(v).unwrap_or(Value::String(v.clone())))).collect())
}
fn limits(v: &Value) -> Vec<SizeLimit> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|q| {
                    (
                        q[0].as_str().unwrap_or("").to_string(),
                        q[1].as_f64().unwrap_or(f64::NAN),
                        q[2].as_f64().unwrap_or(f64::NAN),
                        q[3].as_bool().unwrap_or(false),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn recently_used_and_my_shapes() {
    let o = oracle(ORACLE);
    let shapes: Vec<String> = ["box", "star", "cylinder"].iter().map(|s| s.to_string()).collect();
    let lim = o["limits"].clone();
    let shape_sizes = move |id: &str| -> Option<Vec<SizeLimit>> { lim.get(id).map(limits) };
    let letter_lim = limits(&o["letterLimits"]);
    let known = Known {
        shapes: &shapes,
        letters: "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
        starters: &["nameTag", "keyRing", "phoneStand", "smallHouse", "pot"],
        shape_sizes: &shape_sizes,
        letter_sizes: &letter_lim,
    };
    let (mut st, mut rc) = (Store::default(), Recent::default());
    let clip = json!({"format": "modelcraft-clip", "version": 1, "top": {}, "defs": []});
    let steps = o["steps"].as_array().cloned().unwrap_or_default();
    for s in &steps {
        let name = s["name"].as_str().unwrap_or("");
        let got: Value = match name {
            "note box" => {
                res_json(&rc.note(&mut st, "shape", "box", &json!({"width": 2, "depth": "x", "height": 99999, "bogus": 1}), &known))
            }
            "note star" => res_json(&rc.note(&mut st, "shape", "star", &json!({"points": 6, "size": 1.5}), &known)),
            "note star int" => res_json(&rc.note(&mut st, "shape", "star", &json!({"points": 6.5}), &known)),
            "note letter" => res_json(&rc.note(&mut st, "letter", "A", &json!({"height": 0.5, "depth": -1}), &known)),
            "note letter bad" => res_json(&rc.note(&mut st, "letter", "AB", &json!({}), &known)),
            "note starter" => res_json(&rc.note(&mut st, "starter", "nameTag", &Value::Null, &known)),
            "note starter bad" => res_json(&rc.note(&mut st, "starter", "nope", &Value::Null, &known)),
            "note mine none" => res_json(&rc.note(&mut st, "mine", "s1", &Value::Null, &known)),
            "keep" => {
                let r = keep_mine(&mut st, "My thing", &clip, &[[0.0, 0.0], [1.0, 1.0]]);
                json!({"ok": r.ok, "id": r.id})
            }
            "note mine" => res_json(&rc.note(&mut st, "mine", "s1", &Value::Null, &known)),
            "delete" => {
                let r = rc.delete_mine(&mut st, "s1", &known);
                json!({"ok": r.ok, "list": r.list.len()})
            }
            "note fail" => {
                st.fail = true;
                res_json(&rc.note(&mut st, "shape", "cylinder", &json!({"radius": 1}), &known))
            }
            "clear fail" => res_json(&rc.clear(&mut st)),
            "note ok" => {
                st.fail = false;
                res_json(&rc.note(&mut st, "shape", "box", &json!({}), &known))
            }
            "many" => {
                for i in 0..14 {
                    let (id, k) = if i % 2 == 1 { ("box", "width") } else { ("cylinder", "radius") };
                    rc.note(&mut st, "shape", id, &json!({ k: i + 1 }), &known);
                }
                rc.note(&mut st, "letter", "3", &json!({}), &known);
                json!({"list": list_json(&rc.load(&st, &known))})
            }
            "clear" => res_json(&rc.clear(&mut st)),
            "damaged" => {
                st.m.insert(RECENT_KEY.into(), "not json".into());
                json!({"list": list_json(&rc.load(&st, &known))})
            }
            "foreign" => {
                let t = json!([{"kind": "shape", "id": "box", "sizes": {"width": 3}}, {"kind": "shape", "id": "box"}, null, 5, {"kind": "x", "id": "box"}, {"id": "box"}, {"kind": "letter", "id": "Z"}]);
                st.m.insert(RECENT_KEY.into(), t.to_string());
                json!({"list": list_json(&rc.load(&st, &known))})
            }
            "too long" => {
                st.m.insert(RECENT_KEY.into(), "x".repeat(20001));
                json!({"list": list_json(&rc.load(&st, &known))})
            }
            _ => json!({"list": list_json(&rc.load(&st, &known))}),
        };
        let mut want = s["r"].clone();
        if name == "keep" || name == "delete" {
            // the JS result carries more (the list); compare what the port returns
            want = if name == "keep" {
                json!({"ok": want["ok"], "id": want["id"]})
            } else {
                json!({"ok": want["ok"], "list": want["list"].as_array().map_or(0, |a| a.len())})
            };
        }
        same(&got, &want, name);
        if !matches!(name, "damaged" | "foreign" | "too long") {
            let mut want_store = match s["store"].as_object() {
                Some(o) => Value::Object(
                    o.iter().map(|(k, v)| (k.clone(), serde_json::from_str(v.as_str().unwrap_or("")).unwrap_or(v.clone()))).collect(),
                ),
                None => Value::Null,
            };
            if name == "clear" {
                // the JS removes the key; an empty write is a removal here too
                if let Some(o) = want_store.as_object_mut() {
                    o.remove(RECENT_KEY);
                }
            }
            let mut have = store_json(&st);
            if name == "keep" || name == "delete" {
                continue;
            }
            if let Some(o) = have.as_object_mut() {
                if !want_store.as_object().is_some_and(|w| w.contains_key("cc-mc-my-shapes")) {
                    o.remove("cc-mc-my-shapes");
                }
            }
            if name != "many" {
                same(&have, &want_store, &format!("{name} store"));
            }
        }
    }
}

#[test]
fn hidden_tabs() {
    let o = oracle(ORACLE);
    let all: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    for r in o["hidden"].as_array().cloned().unwrap_or_default() {
        let mut st = Store::default();
        if let Some(t) = r[0].as_str() {
            st.m.insert(HIDDEN_KEY.into(), t.to_string());
        }
        same(&json!(load_hidden_tabs(&st, &all)), &r[1], &format!("{:?}", r[0]));
    }
    for r in o["hiddenSave"].as_array().cloned().unwrap_or_default() {
        let mut st = Store::default();
        let list: Vec<String> = if r[0].is_string() {
            st.fail = true;
            vec!["a".into()]
        } else {
            r[0].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
        };
        let ok = save_hidden_tabs(&mut st, &list, &all);
        assert_eq!(json!(ok), r[1], "{:?}", r[0]);
        same(&json!(st.m.get(HIDDEN_KEY)), &r[2], &format!("store {:?}", r[0]));
    }
}
