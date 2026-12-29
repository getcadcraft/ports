//! edit_depth.rs (edit-depth.js; CadCraft 0.17.0) against the JavaScript. `tests/data/edit_depth_oracle.json` was made by
//! `node edit_depth_oracle.mjs > edit_depth_oracle.json` (sideOf, extrimPlan, offsetGap, offsetBoth, quickMeasure, quickGhosts).

use cc_cad::entity::Entity;
use cc_cad_geom::edit_depth::*;
use cc_geom::P2;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/edit_depth_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n{a}\n{b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n{a}\n{b}");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        (Value::String(x), Value::String(y)) => {
            // the Rust entity JSON writes a non-finite number as "$NaN" / "$Inf" / "$-Inf"; the script's `norm` as the JS strings
            let f = |s: &str| match s {
                "$NaN" => "NaN".to_string(),
                "$Inf" => "Infinity".to_string(),
                "$-Inf" => "-Infinity".to_string(),
                o => o.to_string(),
            };
            assert_eq!(f(x), f(y), "{path}");
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn p2(v: &Value) -> P2 {
    P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())
}
fn named(o: &Value, set: &str, n: &str) -> Entity {
    Entity::from_value(&o[set][n])
}
fn ents(v: &Value) -> Vec<Entity> {
    v.as_array().unwrap().iter().map(Entity::from_value).collect()
}
fn edge(n: &str) -> Entity {
    // the edges the script builds, as JSON (ids as the script numbered them)
    let v = match n {
        "vline" => json!({"type": "line", "layer": "0", "x1": 5, "y1": -10, "x2": 5, "y2": 10}),
        "circle" => json!({"type": "circle", "layer": "0", "cx": 5, "cy": 0, "r": 3}),
        "rect" => {
            json!({"type": "poly", "layer": "0", "closed": true, "pts": [{"x": 2, "y": -3}, {"x": 8, "y": -3}, {"x": 8, "y": 3}, {"x": 2, "y": 3}]})
        }
        "arc" => json!({"type": "arc", "layer": "0", "cx": 5, "cy": 0, "r": 4, "a0": 0.5, "a1": 2.6}),
        "open" => json!({"type": "poly", "layer": "0", "closed": false, "pts": [{"x": 0, "y": -5}, {"x": 5, "y": 0}, {"x": 10, "y": -5}]}),
        "xline" => json!({"type": "xline", "layer": "0", "x": 5, "y": 0, "dx": 0, "dy": 1}),
        "ellipse" => {
            json!({"type": "ellipse", "layer": "0", "cx": 5, "cy": 0, "mx": 4, "my": 0, "ratio": 0.5, "t0": 0, "t1": std::f64::consts::TAU})
        }
        _ => json!({"type": "text", "layer": "0", "x": 0, "y": 0, "h": 1, "s": "x"}),
    };
    Entity::from_value(&v)
}
/// The edges had ids 1.. in script order (edges before targets): give them back.
fn edge_id(n: &str) -> u64 {
    ["vline", "circle", "rect", "arc", "open", "xline", "ellipse", "text"].iter().position(|x| *x == n).map_or(0, |i| i as u64 + 1)
}

#[test]
fn side_of_matches() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["side"].as_array().unwrap() {
        let n = c["n"].as_str().unwrap();
        let mut e = edge(n);
        e.id = Some(edge_id(n));
        assert_eq!(json!(side_of(&e, p2(&c["p"]))), c["r"], "sideOf {n} {}", c["p"]);
    }
}

#[test]
fn extrim_matches() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let targets = ents(&o["targets"]);
    let mut nonempty = 0;
    for c in o["extrim"].as_array().unwrap() {
        let n = c["n"].as_str().unwrap();
        let mut e = edge(n);
        e.id = Some(edge_id(n));
        let got: Vec<Value> = extrim_plan(&targets, &e, p2(&c["s"]), None)
            .iter()
            .map(|it| {
                let mut m = json!({"keep": it.keep.iter().map(Entity::to_value).collect::<Vec<_>>(), "cut": it.cut.iter().map(Entity::to_value).collect::<Vec<_>>()});
                if let Some(id) = it.id {
                    m["id"] = json!(id);
                }
                m
            })
            .collect();
        nonempty += usize::from(!got.is_empty());
        same(&Value::Array(got), &c["r"], &format!("extrim {n} {}", c["s"]));
    }
    assert!(nonempty >= 20);
}

#[test]
fn offsets_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["gap"].as_array().unwrap() {
        let n = c["n"].as_str().unwrap();
        let e = named(&o, "polys", n);
        let got =
            offset_gap(&e, c["d"].as_f64().unwrap(), p2(&c["s"]), c["g"].as_i64().unwrap() as i32).map_or(Value::Null, |x| x.to_value());
        same(&got, &c["r"], &format!("offsetGap {n} g={} s={} d={}", c["g"], c["s"], c["d"]));
    }
    let mut oks = 0;
    for c in o["both"].as_array().unwrap() {
        let n = c["n"].as_str().unwrap();
        let e = if n == "text" { edge("text") } else { named(&o, "polys", n) };
        let r = offset_both(&e, c["d"].as_f64().unwrap(), c["g"].as_i64().unwrap() as i32, c["cap"].as_str().unwrap());
        let mut got = json!({"ok": r.ok, "entities": r.entities.iter().map(Entity::to_value).collect::<Vec<_>>()});
        if let Some(w) = r.why {
            got["why"] = json!(w);
        }
        if r.caps_ignored {
            got["capsIgnored"] = json!(true);
        }
        let mut want = c["r"].clone();
        if want.get("capsIgnored") == Some(&json!(false)) {
            want.as_object_mut().unwrap().remove("capsIgnored");
        }
        oks += usize::from(r.ok);
        same(&got, &want, &format!("offsetBoth {n} g={} cap={} d={}", c["g"], c["cap"], c["d"]));
    }
    assert!(oks > 100);
}

fn quick_json(m: &QuickMeasure) -> Value {
    let hit = |h: &Option<Hit>| h.map_or(Value::Null, |h| json!({"x": h.x, "y": h.y, "d": h.d, "id": h.id}));
    json!({
        "hits": {"right": hit(&m.hits[0]), "up": hit(&m.hits[1]), "left": hit(&m.hits[2]), "down": hit(&m.hits[3])},
        "spanX": m.span_x, "spanY": m.span_y,
        "angles": m.angles.iter().map(|a| json!({"at": {"x": a.at.x, "y": a.at.y}, "a": a.a, "between": a.between})).collect::<Vec<_>>(),
    })
}

#[test]
fn quick_measure_and_ghosts_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let room = ents(&o["room"]);
    for c in o["quick"].as_array().unwrap() {
        let reach = if c["reach"] == "inf" { f64::INFINITY } else { c["reach"].as_f64().unwrap() };
        let m = quick_measure(&room, p2(&c["cur"]), None, c["ang"].as_f64().unwrap(), reach);
        same(&quick_json(&m), &c["r"], &format!("quickMeasure {} {} {}", c["cur"], c["ang"], c["reach"]));
    }
    for c in o["ghosts"].as_array().unwrap() {
        let cur = p2(&c["cur"]);
        let ang = c["ang"].as_f64().unwrap();
        let reach = if c["reach"] == "inf" { f64::INFINITY } else { c["reach"].as_f64().unwrap() };
        let m = quick_measure(&room, cur, None, ang, reach);
        let got = quick_ghosts(&m, cur, None, None, 2.0, ang);
        same(&Value::Array(got), &c["r"], &format!("quickGhosts {} {}", c["cur"], c["ang"]));
    }
}
