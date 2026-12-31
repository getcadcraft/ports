//! api_layers.rs `LayersWatcher` (addons/api-layers.js `onChange`, CadCraft 0.17.0) against the JavaScript. `tests/data/api_layers_onchange_oracle.json`
//! was made by `node tests/oracle_js/api_layers_onchange_oracle.mjs <0.17.0 app dir>`: what the listener was called with after each step of a script.
use cc_cad::{Doc, Entity, Obj};
use cc_cad_geom::api_layers::LayersWatcher;
use serde_json::{Value, json};

fn ent(layer: &str, y: f64) -> Entity {
    Entity::from_value(&json!({ "type": "line", "layer": layer, "x1": 0, "y1": y, "x2": 5, "y2": y }))
}
fn patch(k: &str, v: Value) -> Obj {
    let mut o = Obj::new();
    o.insert(k.into(), v);
    o
}

#[test]
fn the_layers_listener_is_called_as_the_javascripts_is() {
    let all: Value = serde_json::from_str(include_str!("data/api_layers_onchange_oracle.json")).unwrap();
    let mut d = Doc::new();
    let line = |id: u64, layer: &str, y: f64| json!({ "id": id, "type": "line", "layer": layer, "x1": 0, "y1": y, "x2": 5, "y2": y });
    d.load(&json!({ "layers": [{ "name": "0", "color": 7 }, { "name": "Walls", "color": 1 }, { "name": "Doors", "color": 3 }],
        "entities": [line(1, "0", 0.0), line(2, "Walls", 1.0), line(3, "Doors", 2.0)] }));
    let mut w = Some(LayersWatcher::start(&mut d));
    for step in all.as_array().unwrap() {
        let name = step["name"].as_str().unwrap();
        match name {
            "color" => d.set_layer("Walls", &patch("color", json!(5)), false).unwrap(),
            "current" => d.set_layer("Doors", &Obj::new(), true).unwrap(),
            "add_object" => {
                d.change("ADD", |d| d.add(ent("Doors", 9.0)).map(|_| ())).unwrap();
            }
            "undo" => {
                d.undo();
            }
            "move_object" => {
                d.change("MOVE", |d| {
                    let mut e = d.get(2).unwrap().to_value();
                    e["layer"] = json!("Doors");
                    d.update(2, Entity::from_value(&e)).map(|_| ())
                })
                .unwrap();
            }
            "geometry_only" => {
                d.change("GEO", |d| {
                    let mut e = d.get(2).unwrap().to_value();
                    e["x2"] = json!(7);
                    d.update(2, Entity::from_value(&e)).map(|_| ())
                })
                .unwrap();
            }
            "add_and_remove" => {
                d.change("NOP", |d| {
                    let e = d.add(ent("Doors", 9.0))?;
                    d.remove(e.id.unwrap()).map(|_| ())
                })
                .unwrap();
            }
            "layer_and_object" => {
                d.change("BOTH", |d| {
                    d.add(ent("Walls", 4.0))?;
                    d.set_layer("Walls", &patch("on", json!(false)), false)
                })
                .unwrap();
            }
            "api_add_layer" => d.set_layer("New", &patch("color", json!(4)), false).unwrap(),
            "load" => d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [line(1, "0", 0.0)] })),
            "after_load" => {
                d.change("ADD", |d| d.add(ent("0", 5.0)).map(|_| ())).unwrap();
            }
            "after_off" => {
                w.take().unwrap().stop(&mut d);
                d.change("ADD", |d| d.add(ent("0", 6.0)).map(|_| ())).unwrap();
            }
            other => panic!("{other}"),
        }
        let got = match w.as_mut() {
            Some(w) => w.poll(&mut d),
            None => Vec::new(),
        };
        let want: Vec<&str> = step["calls"]
            .as_array()
            .unwrap()
            .first()
            .map(|c| c[1].as_array().unwrap().iter().map(|k| k.as_str().unwrap()).collect())
            .unwrap_or_default();
        assert_eq!(got, want, "{name}");
        // the first argument of the call is the first kind
        if let Some(c) = step["calls"].as_array().unwrap().first() {
            assert_eq!(c[0].as_str(), got.first().copied(), "{name}");
        }
        assert!(step["calls"].as_array().unwrap().len() <= 1, "{name}: one call per step");
    }
}
