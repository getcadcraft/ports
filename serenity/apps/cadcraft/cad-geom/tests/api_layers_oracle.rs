//! api_layers.rs (addons/api-layers.js with layermove.js and layernames.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/api_layers_oracle.json` was made by `node tests/oracle_js/api_layers_oracle.mjs <0.17.0 app dir> > tests/data/api_layers_oracle.json`:
//! 70 call sequences on one drawing (layers with colors, a locked and an off layer, a group), each with the results, the sentences
//! printed (as "key layer=.. name=.. n=.."), the layer table, the objects' layers, the current layer and the undo depth after it.

use cc_cad::Doc;
use cc_cad_geom::api_layers::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{what}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(
                x.keys().collect::<std::collections::BTreeSet<_>>(),
                y.keys().collect::<std::collections::BTreeSet<_>>(),
                "{what}: keys"
            );
            for (k, p) in x {
                same(p, &y[k], &format!("{what}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}

fn render(s: &Said) -> String {
    let get = |k: &str| s.vars.iter().find(|(n, _)| *n == k).map_or_else(|| format!("{{{k}}}"), |(_, v)| v.clone());
    format!("{} layer={} name={} n={}", s.key, get("layer"), get("name"), get("n"))
}
fn info(i: &LayerInfo) -> Value {
    json!({ "name": i.name, "color": i.color, "hex": i.hex, "on": i.on, "frozen": i.frozen, "locked": i.locked, "plot": i.plot, "linetype": i.linetype,
            "lineweight": i.lineweight, "transparency": i.transparency, "current": i.current, "count": i.count })
}
fn ids(v: &Value) -> Vec<u64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}
fn fmt(n: u64) -> String {
    format!("Layer {n}")
}

/// One call → (result, error, sentences).
fn call(d: &mut Doc, op: &[Value]) -> (Value, Option<String>, Vec<String>) {
    let f = op.first().and_then(Value::as_str).unwrap_or("");
    let a = |i: usize| op.get(i).cloned().unwrap_or(Value::Null);
    let opt = |i: usize, k: &str| op.get(i).and_then(|o| o.get(k)).cloned();
    let mut said = Vec::new();
    let mut reply = |r: Out<Value>| -> (Value, Option<String>) {
        match r {
            Ok(Reply::Done(v)) => (v, None),
            Ok(Reply::Said(s)) => {
                said.push(render(&s));
                (json!(false), None)
            }
            Err(ApiError::Bad(m)) => (Value::Null, Some(m)),
            Err(ApiError::Doc(e)) => (Value::Null, Some(format!("{e:?}"))),
        }
    };
    let (r, e) = match f {
        "list" => (Value::Array(list(d).iter().map(info).collect()), None),
        "get" => match get(d, &a(1)) {
            Ok(i) => (i.as_ref().map_or(Value::Null, info), None),
            Err(ApiError::Bad(m)) => (Value::Null, Some(m)),
            Err(x) => (Value::Null, Some(format!("{x:?}"))),
        },
        "current" => (json!(current(d)), None),
        "setCurrent" => reply(set_current(d, &a(1)).map(|r| match r {
            Reply::Done(b) => Reply::Done(json!(b)),
            Reply::Said(s) => Reply::Said(s),
        })),
        "add" => match add(d, &a(1), &fmt) {
            Ok(i) => (info(&i), None),
            Err(ApiError::Bad(m)) => (Value::Null, Some(m)),
            Err(x) => (Value::Null, Some(format!("{x:?}"))),
        },
        "set" => reply(set(d, &a(1), &a(2)).map(|r| match r {
            Reply::Done(i) => Reply::Done(info(&i)),
            Reply::Said(s) => Reply::Said(s),
        })),
        "remove" => {
            let mv = opt(2, "moveTo");
            reply(remove(d, &a(1), mv.as_ref()).map(|r| match r {
                Reply::Done(b) => Reply::Done(json!(b)),
                Reply::Said(s) => Reply::Said(s),
            }))
        }
        "of" => {
            let mut o = serde_json::Map::new();
            for (id, l) in of(d, &ids(&a(1))) {
                o.insert(id.to_string(), json!(l));
            }
            (Value::Object(o), None)
        }
        "objects" => {
            let sp = opt(2, "space");
            match objects(d, &a(1), sp.as_ref().and_then(Value::as_str)) {
                Ok(v) => (json!(v), None),
                Err(ApiError::Bad(m)) => (Value::Null, Some(m)),
                Err(x) => (Value::Null, Some(format!("{x:?}"))),
            }
        }
        "move" => {
            let create = opt(3, "create").and_then(|v| v.as_bool()).unwrap_or(false);
            let groups = opt(3, "groups").and_then(|v| v.as_bool()).unwrap_or(false);
            match move_(d, &ids(&a(1)), &a(2), create, groups, "mv") {
                Ok(m) => {
                    said.extend(m.said.iter().map(render));
                    (m.moved.map_or(json!(false), |n| json!(n)), None)
                }
                Err(ApiError::Bad(m)) => (Value::Null, Some(m)),
                Err(x) => (Value::Null, Some(format!("{x:?}"))),
            }
        }
        "nextName" => (json!(new_layer_name(d, &fmt)), None),
        "duplicate" => {
            let objs = opt(2, "objects").and_then(|v| v.as_bool()).unwrap_or(true);
            reply(duplicate(d, &a(1), objs, "copy", "dup").map(|r| match r {
                Reply::Done(n) => Reply::Done(json!(n)),
                Reply::Said(s) => Reply::Said(s),
            }))
        }
        other => panic!("unknown op {other}"),
    };
    (r, e, said)
}

#[test]
fn api_layers_against_the_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/api_layers_oracle.json")).unwrap();
    let cases = w["out"].as_array().unwrap();
    assert!(cases.len() >= 60);
    for (ci, c) in cases.iter().enumerate() {
        let mut d = Doc::new();
        d.load(&w["base"]);
        for (oi, op) in c["ops"].as_array().unwrap().iter().enumerate() {
            let want = &c["results"][oi];
            let (r, e, said) = call(&mut d, op.as_array().unwrap());
            let what = format!("case {ci} {op}");
            same(&r, &want["r"], &format!("{what} result"));
            assert_eq!(e.as_deref(), want["err"].as_str(), "{what} error");
            same(&json!(said), &want["said"], &format!("{what} said"));
        }
        let layers: Vec<Value> = d
            .layers
            .values()
            .map(|l| {
                json!({ "name": l.name, "color": l.color.to_value(), "on": l.on, "frozen": l.frozen, "locked": l.locked, "plot": l.plot,
                        "linetype": l.linetype, "lineweight": l.lineweight, "tr": l.extra.get("tr") })
            })
            .collect();
        same(&json!(layers), &c["layers"], &format!("case {ci} layers"));
        let ents: Vec<Value> = d.entities().map(|e| json!([e.id, e.layer])).collect();
        same(&json!(ents), &c["ents"], &format!("case {ci} objects"));
        assert_eq!(json!(d.current.layer), c["cur"], "case {ci} current");
        assert_eq!(json!(d.undo_stack.len()), c["undo"], "case {ci} undo depth");
    }
}

#[test]
fn signature_kinds() {
    let w: Value = serde_json::from_str(include_str!("data/api_layers_oracle.json")).unwrap();
    let mut d = Doc::new();
    d.load(&w["base"]);
    let s0 = signature(&d);
    assert!(changed_kinds(None, &s0).is_empty());
    assert!(changed_kinds(Some(&s0), &signature(&d)).is_empty());
    let _ = set_current(&mut d, &json!("walls"));
    assert_eq!(changed_kinds(Some(&s0), &signature(&d)), ["current"]);
    let s1 = signature(&d);
    let r = move_(&mut d, &[1], &json!("doors"), false, false, "mv").unwrap();
    assert_eq!(r.moved, Some(1));
    assert_eq!(changed_kinds(Some(&s1), &signature(&d)), ["objects"]);
}
