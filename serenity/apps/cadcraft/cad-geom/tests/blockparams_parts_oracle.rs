//! blockparams_parts.rs (bpParts, defaultParts, statesFor, refChoices, bpInsertMatrix, literal0 of blockparams.js, 0.17.0) against the
//! JavaScript: `tests/data/blockparams_parts_oracle.json` came from `blockparams_parts_oracle.mjs`
//! (`node blockparams_parts_oracle.mjs <0.17.0 app dir> > data/blockparams_parts_oracle.json`).

use cc_cad::blockparams::{Grip, RefBp};
use cc_cad::doc::Block;
use cc_cad::entity::{Entity, Insert, Obj};
use cc_cad_geom::blockparams_parts::*;
use cc_geom::P2;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{what}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            let ks: Vec<&String> = x.keys().chain(y.keys()).collect();
            for k in ks {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what} length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        // NaN: this model keeps the text "$NaN", the oracle "NaN"
        (Value::String(x), Value::String(y)) if x == "$NaN" && y == "NaN" => {}
        (Value::Null, Value::String(y)) if y == "NaN" => {}
        _ => assert_eq!(a, b, "{what}"),
    }
}
fn ents(v: &[Entity]) -> Value {
    Value::Array(v.iter().map(Entity::to_value).collect())
}
fn ref_of(v: &Value) -> Option<RefBp> {
    let o = v.as_object()?;
    let m = |k: &str| o.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
    Some(RefBp { vals: m("vals"), vis: m("vis") })
}
fn ref_json(r: &Option<RefBp>) -> Value {
    let Some(r) = r else { return Value::Null };
    let mut m = Obj::new();
    if !r.vals.is_empty() {
        m.insert("vals".into(), Value::Object(r.vals.clone()));
    }
    if !r.vis.is_empty() {
        m.insert("vis".into(), Value::Object(r.vis.clone()));
    }
    if m.is_empty() { Value::Null } else { Value::Object(m) }
}

#[test]
fn blockparams_parts_match() {
    let w: Value = serde_json::from_str(include_str!("data/blockparams_parts_oracle.json")).unwrap();
    let refs: Vec<Option<RefBp>> = w["refs"].as_array().unwrap().iter().map(ref_of).collect();
    for c in w["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let blk = Block::from_value(&json!({ "name": name, "base": { "x": 1, "y": 2 }, "entities": w["ents"], "bp": w["raws"][name] }));
        for (i, r) in refs.iter().enumerate() {
            same(&ents(&bp_parts(&blk, r.as_ref())), &c["parts"][i], &format!("{name} parts {i}"));
        }
        same(&ents(&default_parts(&blk)), &c["def"], &format!("{name} default"));
        let Some(bp) = &blk.bp else {
            assert!(c["bp"].is_null(), "{name} bp");
            continue;
        };
        for s in c["states"].as_array().unwrap() {
            let v = s["v"].as_str().unwrap();
            for (i, r) in refs.iter().enumerate() {
                let got: Vec<Value> =
                    states_for(bp, v, r.as_ref()).iter().map(|x| json!({ "name": x.name, "current": x.current, "when": x.when })).collect();
                same(&json!(got), &s["rows"][i], &format!("{name} states {v} {i}"));
            }
        }
        let cs = c["choices"].as_array().unwrap();
        assert_eq!(cs.len(), bp.grips.len() + 1, "{name} grips");
        let empty = Grip {
            t: "list".into(),
            name: None,
            param: None,
            table: None,
            vis: None,
            x: String::new(),
            y: String::new(),
            vals: Obj::new(),
        };
        for (k, ch) in cs.iter().enumerate() {
            let g = bp.grips.get(k).unwrap_or(&empty);
            for (i, r) in refs.iter().enumerate() {
                let what = format!("{name} choices {k} {i}");
                let got = match ref_choices(bp, r.as_ref(), g) {
                    None => Value::Null,
                    Some(c) => {
                        let rows: Vec<Value> = c
                            .rows
                            .iter()
                            .map(|row| {
                                let p = row.pick.apply(r.as_ref(), bp);
                                json!({ "name": row.name, "current": row.current, "ok": p.ok, "bp": ref_json(&p.value.flatten()), "error": p.error })
                            })
                            .collect();
                        json!({ "title": c.title, "rows": rows })
                    }
                };
                same(&got, &ch["rows"][i], &what);
            }
        }
    }
    for m in w["mats"].as_array().unwrap() {
        let e = &m["e"];
        let f = |k: &str| e.get(k).and_then(Value::as_f64);
        let ins = Insert {
            block: String::new(),
            x: f("x").unwrap(),
            y: f("y").unwrap(),
            sx: f("sx"),
            sy: f("sy"),
            rot: f("rot"),
            attrs: None,
            attloc: None,
            bp: None,
        };
        let base = if m["base"].is_null() {
            P2::new(0.0, 0.0)
        } else {
            P2::new(m["base"]["x"].as_f64().unwrap(), m["base"]["y"].as_f64().unwrap())
        };
        let blk = Block::new("", base, Vec::new());
        same(&json!(bp_insert_matrix(&ins, &blk)), &m["m"], &format!("matrix {m}"));
    }
    for l in w["lit"].as_array().unwrap() {
        same(&json!(literal0(l["s"].as_str().unwrap())), &l["r"], &format!("literal0 {l}"));
    }
}
