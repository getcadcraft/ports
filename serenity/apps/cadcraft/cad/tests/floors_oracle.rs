//! floors.rs (floors.js; CadCraft 0.17.0) against the JavaScript. `tests/data/floors_oracle.json`: `node fl_oracle.mjs` (the app's own
//! Doc with floors enabled, every edit in sequences with the values they return, the drawing after each sequence and after one undo,
//! what is shown and editable on each floor in the model and in a sheet, the views walk.js asks for, hostile tables and names).
mod h3common;
use cc_cad::floors::*;
use cc_cad::{Doc, Entity};
use h3common::{fl, same};
use serde_json::{Value, json};

fn norm(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        if o.get("color") == Some(&Value::Null) {
            o.remove("color");
        }
    }
    v
}
fn snap(d: &Doc) -> Value {
    json!({
        "floors": d.meta.get("floors").cloned().unwrap_or(Value::Null),
        "ents": d.model().map(|e| norm(e.to_value())).collect::<Vec<_>>(),
        "layers": d.layers.values().map(|l| l.to_value()).collect::<Vec<_>>(),
        "cur": d.current.layer,
    })
}
fn want(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(a) = v["ents"].as_array_mut() {
        for e in a {
            *e = norm(e.clone());
        }
    }
    v
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn opt(v: &Value) -> Option<&str> {
    v.as_str()
}

#[test]
fn floors_against_js() {
    let top: Value = serde_json::from_str(include_str!("data/floors_oracle.json")).unwrap();
    let mk = || {
        let mut d = Doc::new();
        d.load(&top["inp"]);
        d
    };
    let cases = top["out"].as_array().unwrap();
    assert!(cases.len() >= 60);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let at = format!("#{n} {name}");
        match name {
            "cleanFloors" => same(&clean_floors(&c["v"]).unwrap_or(Value::Null), &c["res"], &at),
            "floorLabel" => {
                let t = |k: &str| format!("T:{k}");
                let tf: &dyn Fn(&str) -> String = &t;
                same(&json!(floor_label(&c["f"], Some(tf))), &c["res"], &at);
                same(&json!(floor_label(&c["f"], None)), &c["resNoT"], &at);
            }
            "floorIdOf" => {
                let e = Entity::from_value(&c["e"]);
                same(&floor_id_of(&e).map_or(Value::Null, Value::from), &c["res"], &at);
            }
            "withFloor" => {
                let e = Entity::from_value(&c["e"]);
                let got = with_floor(&e, opt(&c["id"])).to_value();
                same(&norm(got), &norm(c["res"].clone()), &at);
            }
            "seq" => {
                let mut d = mk();
                for (i, st) in c["args"].as_array().unwrap().iter().enumerate() {
                    let a = st.as_array().unwrap();
                    let lab = "FLOORS";
                    let got: Value = match s(&a[0]) {
                        "enable" => enable_floors(&mut d, &[DEFAULT_NAMES[0].1, DEFAULT_NAMES[1].1], lab).unwrap().unwrap_or(Value::Null),
                        "enable3" => enable_floors(&mut d, &["G", "One", "Two"], "X").unwrap().unwrap_or(Value::Null),
                        "add" => add_floor(&mut d, s(&a[1]), lab).unwrap().unwrap_or(Value::Null),
                        "active" => json!(set_active_floor(&mut d, s(&a[1]), lab).unwrap()),
                        "rename" => json!(rename_floor(&mut d, s(&a[1]), s(&a[2]), lab).unwrap()),
                        "on" => json!(
                            set_floor_on(&mut d, s(&a[1]), a[2].as_bool().unwrap_or(false) || a[2].as_f64().is_some_and(|x| x != 0.0), lab)
                                .unwrap()
                        ),
                        "elev" => json!(set_floor_elev(&mut d, s(&a[1]), fl(&a[2]), lab).unwrap()),
                        "moveTo" => json!(move_floor_to(&mut d, s(&a[1]), fl(&a[2]), lab).unwrap()),
                        "move" => json!(move_floor(&mut d, s(&a[1]), fl(&a[2]), lab).unwrap()),
                        "state" => json!(set_floor_state(&mut d, s(&a[1]), s(&a[2]), lab).unwrap()),
                        "del" => json!(delete_floor(&mut d, s(&a[1]), lab).unwrap()),
                        "setOf" => json!(set_floor_of(&mut d, &ids(&a[1]), opt(&a[2]), lab).unwrap()),
                        "copy" => json!(copy_to_floor(&mut d, &ids(&a[1]), opt(&a[2]), lab).unwrap()),
                        "toLayers" => json!(floors_to_layers(&mut d, "FLOORLAYERS").unwrap()),
                        o => panic!("{o}"),
                    };
                    same(&got, &c["res"][i], &format!("{at} step {i} {}", s(&a[0])));
                }
                same(&snap(&d), &want(&c["state"]), &format!("{at} state"));
                d.undo();
                same(&snap(&d), &want(&c["undoState"]), &format!("{at} undo"));
            }
            "vis" => {
                let mut d = mk();
                enable_floors(&mut d, &["G", "One", "Two"], "FLOORS").unwrap();
                set_active_floor(&mut d, s(&c["act"]), "FLOORS").unwrap();
                let on = c["on"].as_bool().unwrap();
                set_floor_on(&mut d, "f2", on, "FLOORS").unwrap();
                set_floor_on(&mut d, "f3", !on, "FLOORS").unwrap();
                if c["mode"] == "sheet" {
                    d.set_space(Some("L1"));
                }
                let ents: Vec<Entity> = d.model().chain(d.space_entities(d.layouts[0].space)).cloned().collect();
                let got: Vec<Value> =
                    ents.iter().map(|e| json!([shown_by_floor(&d, e), editable_on_floor(&d, e), floor_of(&d, e)])).collect();
                same(&Value::Array(got), &c["res"], &at);
                for (k, fz) in [None, Some(None), Some(Some("f2")), Some(Some("zz"))].into_iter().enumerate() {
                    let v = floor_view(&d, fz);
                    let got = v.map_or(Value::Null, |f| Value::Array(ents.iter().map(|e| json!(f(e))).collect()));
                    same(&got, &c["views"][k], &format!("{at} view {k}"));
                }
            }
            "stamp" => {
                let mut d = mk();
                enable_floors(&mut d, &["G", "One", "Two"], "FLOORS").unwrap();
                set_active_floor(&mut d, s(&c["act"]), "FLOORS").unwrap();
                d.change("ADD", |d| {
                    let mut made = Vec::new();
                    for a in c["adds"].as_array().unwrap() {
                        made.push(d.add(Entity::from_value(a))?.id.unwrap());
                    }
                    stamp_floor(d, &made)
                })
                .unwrap();
                same(&snap(&d), &want(&c["state"]), &at);
            }
            "noFloors" => {
                let d = mk();
                let got: Vec<Value> =
                    d.model().map(|e| json!([shown_by_floor(&d, e), editable_on_floor(&d, e), floor_of(&d, e)])).collect();
                same(&Value::Array(got), &c["res"], &at);
                assert!(floor_view(&d, None).is_none() && floor_view(&d, Some(None)).is_none());
            }
            o => panic!("{o}"),
        }
    }
}
fn ids(v: &Value) -> Vec<u64> {
    v.as_array().unwrap().iter().filter_map(Value::as_u64).collect()
}
