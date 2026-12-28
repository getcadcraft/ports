//! The 0.16/0.17 additions of cam-tools.js against the JS (`tests/cam_tools_a2_oracle.mjs`): the hole tools, the thread mill,
//! `holeSpeeds` (through `speeds`), the tap's profile, `sameTool`, the saved library with its separate hole key (`writeLibrary`).

mod a2_common;
use a2_common::replay;
use cc_part::cam_tools as ct;
use cc_part::jv;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;

const DATA: &str = include_str!("data/cam_tools_a2_oracle.json");

struct Mem {
    m: RefCell<BTreeMap<String, String>>,
    refuse: bool,
}
impl ct::Storage for Mem {
    fn get(&self, key: &str) -> Option<String> {
        if self.refuse {
            return None;
        }
        self.m.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> bool {
        if self.refuse {
            return false;
        }
        self.m.borrow_mut().insert(key.to_string(), value.to_string());
        true
    }
}
fn mem() -> Mem {
    Mem { m: RefCell::new(BTreeMap::new()), refuse: false }
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn norm(list: &[Value]) -> Value {
    Value::Array(
        list.iter()
            .map(|x| {
                let mut c = x.clone();
                jv::set(&mut c, "id", "ID".into());
                c
            })
            .collect(),
    )
}
fn mixed() -> Vec<Value> {
    ["flat", "tap", "reamer", "bore", "threadmill", "drill"]
        .iter()
        .enumerate()
        .map(|(i, k)| ct::new_tool(k, Some(&json!({"id": format!("m{i}"), "number": i + 1, "d": 5 + i}))))
        .collect()
}
fn kind_of(v: &Value) -> Value {
    ct::new_tool(jv::s(v, "kind"), v.get("props"))
}
fn own() -> Value {
    json!({"name": "Mine", "base": "steel", "vc": 55, "fzk": 0.004, "fzMin": 0.01, "fzMax": 0.05, "drillVc": 0.5, "frk": 0.01})
}
fn text(r: Result<Value, String>) -> Result<Value, String> {
    r
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "KINDS" => {
            let k = ct::kinds_json();
            Value::Array(
                ["flat", "ball", "bull", "drill", "chamfer", "face", "turn", "groove", "probe", "tap", "reamer", "bore", "threadmill"]
                    .iter()
                    .map(|key| {
                        let mut r = k.get(*key).cloned().unwrap_or(Value::Null);
                        let label = r.get("label").cloned().unwrap_or(Value::Null);
                        jv::del(&mut r, "label");
                        json!([key, r, label])
                    })
                    .collect(),
            )
        }
        "newTool" => kind_of(i),
        "validate" => ct::validate_tool(&kind_of(i)).map_or(Value::Null, Value::String),
        "readTool" => text(ct::read_tool(&kind_of(i)))?,
        "describe" => Value::String(ct::describe_tool(&kind_of(i))),
        "speeds" => {
            let machine = i.get("machine").cloned().unwrap_or(Value::Null);
            let mat = if jv::s(i, "mn") == "own" { own() } else { Value::String("aluminum".into()) };
            ct::speeds(&kind_of(i), Some(&mat), Some(&machine))
        }
        "profile" => {
            let p = ct::profile(&kind_of(i));
            jv::obj(vec![
                ("R", nv(p.r)),
                ("tip", p.tip().map_or(Value::Null, nv)),
                ("h", Value::Array([0.0, 1.0, 2.0, 3.5, 5.0, 10.0].iter().map(|r| nv(p.h(*r))).collect())),
            ])
        }
        "sameTool" => {
            let mk = |x: &Value| {
                let mut props = json!({"id": "a", "number": 1});
                if let Some(o) = x.as_object() {
                    for (k, v) in o {
                        jv::set(&mut props, k, v.clone());
                    }
                }
                ct::new_tool(jv::s(i, "kind"), Some(&props))
            };
            Value::Bool(ct::same_tool(&mk(i.get("a").unwrap_or(&Value::Null)), &mk(i.get("b").unwrap_or(&Value::Null))))
        }
        "library" => {
            let s = mem();
            let st: &dyn ct::Storage = &s;
            let all = mixed();
            let r1 = ct::save_to_library(&all, Some(st))?;
            let keys: Vec<Value> = s.m.borrow().keys().map(|k| Value::String(k.clone())).collect();
            let lib = ct::saved_library(Some(st));
            let again = ct::save_to_library(&all, Some(st))?;
            let rm = ct::remove_from_library(2.0, Some(st));
            let lib2 = ct::saved_library(Some(st));
            let rm2 = ct::remove_from_library(99.0, Some(st));
            let hole_only = mem();
            let taps: Vec<Value> = all.iter().filter(|x| jv::s(x, "kind") == "tap").cloned().collect();
            ct::save_to_library(&taps, Some(&hole_only as &dyn ct::Storage))?;
            let main_empty = hole_only
                .m
                .borrow()
                .get("partcraft.toollib")
                .and_then(|t| jv::parse(t))
                .map_or(f64::NAN, |j| jv::arr(j.get("tools")).len() as f64);
            let plain = mem();
            let flats: Vec<Value> = all.iter().filter(|x| jv::s(x, "kind") == "flat").cloned().collect();
            ct::save_to_library(&flats, Some(&plain as &dyn ct::Storage))?;
            let plain_keys: Vec<Value> = plain.m.borrow().keys().map(|k| Value::String(k.clone())).collect();
            let get = |k: &str| s.m.borrow().get(k).cloned().map_or(Value::Null, Value::String);
            jv::obj(vec![
                ("ok1", r1.get("ok").cloned().unwrap_or(Value::Null)),
                ("added", norm(jv::arr(r1.get("added")))),
                ("keys", Value::Array(keys)),
                ("lib", norm(&lib)),
                ("libIds", Value::Array(lib.iter().map(|x| x.get("id").cloned().unwrap_or(Value::Null)).collect())),
                ("skipped", nv(jv::arr(again.get("skipped")).len() as f64)),
                ("rm", Value::Bool(rm)),
                ("lib2", norm(&lib2)),
                ("rm2", Value::Bool(rm2)),
                ("mainEmpty", nv(main_empty)),
                ("plainKeys", Value::Array(plain_keys)),
                ("holesFile", get("partcraft.toollib.holes")),
                ("mainFile", get("partcraft.toollib")),
            ])
        }
        "libraryRefused" => {
            let s = Mem { m: RefCell::new(BTreeMap::new()), refuse: true };
            let all = mixed();
            json!([
                ct::save_to_library(&all, Some(&s as &dyn ct::Storage))?.get("ok").cloned().unwrap_or(Value::Null),
                ct::save_to_library(&all, None)?.get("ok").cloned().unwrap_or(Value::Null),
                ct::remove_from_library(0.0, Some(&s as &dyn ct::Storage)),
                ct::saved_library(None).len()
            ])
        }
        "libraryHoleOnlyRead" => {
            let all = mixed();
            let pick: Vec<Value> = all.iter().filter(|x| matches!(jv::s(x, "kind"), "tap" | "bore")).cloned().collect();
            let s = mem();
            s.m.borrow_mut().insert("partcraft.toollib.holes".into(), ct::export_library(&pick, ""));
            s.m.borrow_mut().insert("partcraft.toollib".into(), "not json".into());
            let lib = ct::saved_library(Some(&s as &dyn ct::Storage));
            let mut out = match norm(&lib) {
                Value::Array(a) => a,
                _ => vec![],
            };
            out.extend(lib.iter().map(|x| x.get("id").cloned().unwrap_or(Value::Null)));
            Value::Array(out)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn tools_017_additions_match_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 1000, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
