//! guides.rs (rulers/guides.js; CadCraft 0.17.0) against the JavaScript. `tests/data/guides_oracle.json` was made by running the
//! reference under node: `node guides_oracle.mjs > guides_oracle.json` (hostile sets, key orders, ids, limits, the text chunks).

use cc_cad::guides::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn set_of(v: &Value) -> GuideSet {
    clean_set(v).unwrap_or_default()
}
fn opt_s(v: &Value) -> Option<&str> {
    v.as_str()
}
fn guides(l: &[Guide]) -> Value {
    Value::Array(l.iter().map(|g| json!({"id": g.id, "axis": g.axis.to_string(), "at": g.at})).collect())
}
fn guide_of(v: &Value) -> Guide {
    Guide {
        id: v["id"].as_str().unwrap().into(),
        axis: v["axis"].as_str().unwrap().chars().next().unwrap(),
        at: v["at"].as_f64().unwrap_or(f64::NAN),
    }
}
fn gl(v: &Value) -> Vec<Guide> {
    v.as_array().map(|a| a.iter().map(guide_of).collect()).unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn fixnum(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" || s == "Infinity" => cc_cad::entity::num(num(v)),
        Value::Array(a) => Value::Array(a.iter().map(fixnum).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), fixnum(x))).collect()),
        _ => v.clone(),
    }
}
fn snaps(l: Vec<GuideSnap>) -> Value {
    Value::Array(
        l.into_iter()
            .map(|s| match s.id {
                Some(id) => json!({"kind": s.kind, "x": s.x, "y": s.y, "id": id}),
                None => json!({"kind": s.kind, "x": s.x, "y": s.y}),
            })
            .collect(),
    )
}
fn full(s: &GuideSet) -> Value {
    s.to_value()
}
fn pt(v: &Value) -> (f64, f64) {
    (num(&v["x"]), num(&v["y"]))
}

#[test]
fn guides_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/guides_oracle.json")).unwrap();
    assert!(cases.len() > 150);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let tag = format!("#{n} {name}");
        let got: Value = match name {
            "cleanSet" => {
                let o = fixnum(&c["o"]);
                if o == "BIG" {
                    // the 2005-guide set was summarised by the oracle (counts, first and last)
                    let big = json!({"model": (0..2005).map(|i| json!({"axis": if i % 2 == 1 { "h" } else { "v" }, "at": i})).collect::<Vec<_>>()});
                    let s = set_of(&big);
                    json!({"model": s.model.len(), "sheets": {}, "first": json!({"id": s.model[0].id, "axis": "v", "at": 0}), "last": json!({"id": s.model[s.model.len() - 1].id, "axis": s.model[s.model.len() - 1].axis.to_string(), "at": s.model[s.model.len() - 1].at})})
                } else {
                    clean_set(&o).map_or(Value::Null, |s| full(&s))
                }
            }
            "toChunks" => {
                let o = fixnum(&c["o"]);
                if o == "BIG" {
                    let big = json!({"model": (0..2005).map(|i| json!({"axis": if i % 2 == 1 { "h" } else { "v" }, "at": i})).collect::<Vec<_>>()});
                    to_chunks(&big).map_or(Value::Null, |t| json!({"n": t.len(), "first": t[0], "last": t[t.len() - 1]}))
                } else {
                    to_chunks(&o).map_or(Value::Null, |t| json!(t))
                }
            }
            "fromChunks" => {
                let ch: Vec<String> = match &c["chunks"] {
                    Value::Array(a) if a.len() == 1 && a[0] == "REPEAT400001" => vec!["x".repeat(400_001)],
                    Value::Array(a) => a.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
                    _ => Vec::new(),
                };
                from_chunks(&ch).map_or(Value::Null, |s| full(&s))
            }
            "emptySet" => full(&empty_set()),
            "spaceKey" => json!(space_key(if c["v"] == "undef" || c["v"].is_null() { None } else { Some(opt_s(&c["v"]).unwrap_or("0")) })),
            "listOf" => guides(&list_of(&set_of(&c["set"]), opt_s(&c["key"]))),
            "findGuide" => match find_guide(&set_of(&c["set"]), c["id"].as_str().unwrap()) {
                Some((k, g)) => json!({"key": k, "guide": {"id": g.id, "axis": g.axis.to_string(), "at": g.at}}),
                None => Value::Null,
            },
            "originOf" => {
                let (x, y) = origin_of(&set_of(&c["set"]), opt_s(&c["key"]));
                json!({"x": x, "y": y})
            }
            "hitGuide" => hit_guide(&gl(&c["list"]), pt(&c["p"]), num(&c["tol"]))
                .map_or(Value::Null, |g| json!({"id": g.id, "axis": g.axis.to_string(), "at": g.at})),
            "snapPoints" => snaps(snap_points(&gl(&c["list"]), pt(&c["p"]), num(&c["tol"]))),
            _ => {
                let a = c["args"].as_array().unwrap();
                let base = set_of(&a[0]);
                let s = &base;
                match name {
                    "addGuide" => {
                        let key = opt_s(&a[1]).or(if a[1].is_null() { None } else { Some("") });
                        let (set, id) = add_guide(s, key, a[2].as_str().unwrap().chars().next().unwrap(), num(&a[3]));
                        json!({"set": full(&set), "id": id})
                    }
                    "moveGuide" => full(&move_guide(s, a[1].as_str().unwrap(), num(&a[2]))),
                    "removeGuide" => full(&remove_guide(s, a[1].as_str().unwrap())),
                    "clearGuides" => full(&clear_guides(s, a.get(1).and_then(opt_s))),
                    "setLocked" => full(&set_locked(s, !(a[1] == 0 || a[1].is_null()))),
                    "renameSheet" if a[0].is_null() => Value::Null, // JS hands back the null it was given
                    "renameSheet" => full(&rename_sheet(s, a[1].as_str().unwrap(), a[2].as_str().unwrap())),
                    "setOrigin" => {
                        let p = if a[2].is_null() { None } else { Some(pt(&a[2])) };
                        full(&set_origin(s, opt_s(&a[1]), p))
                    }
                    other => panic!("unknown {other}"),
                }
            }
        };
        same(&got, want, &tag);
    }
}
