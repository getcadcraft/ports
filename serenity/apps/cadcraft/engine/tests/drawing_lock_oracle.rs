//! drawing-lock.js (drawing_lock.rs) (CadCraft 0.17.0) against the JavaScript. `tests/data/drawing_lock_oracle.json` was made by running the reference under node:
//! `node lock_oracle.mjs <dir>` (scripted sessions of the keeper over an in-memory folder: other's locks, stale, unreadable, races, failing file calls; and the helpers and the judging).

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

use std::collections::BTreeMap;

use cc_engine::drawing_lock::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Fs {
    files: BTreeMap<String, LockData>,
    fails: BTreeMap<(String, String), String>,
    races: BTreeMap<String, String>,
    create: bool,
    remove: bool,
}
impl Fs {
    fn fail(&self, kind: &str, path: &str) -> Option<String> {
        self.fails.get(&(kind.to_string(), path.to_string())).or_else(|| self.fails.get(&(kind.to_string(), "*".to_string()))).cloned()
    }
}
impl LockFiles for Fs {
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String> {
        if let Some(m) = self.fail("read", path) {
            return Err(m);
        }
        Ok(self.files.get(path).cloned())
    }
    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        if let Some(m) = self.fail("write", path) {
            return Err(m);
        }
        self.files.insert(path.into(), LockData::Text(text.into()));
        Ok(())
    }
    fn create(&mut self, path: &str, text: &str) -> Option<Result<bool, String>> {
        if !self.create {
            return None;
        }
        if let Some(m) = self.fail("create", path) {
            return Some(Err(m));
        }
        if let Some(t) = self.races.remove(path) {
            self.files.insert(path.into(), LockData::Text(t));
            return Some(Ok(false));
        }
        if self.files.contains_key(path) {
            return Some(Ok(false));
        }
        self.files.insert(path.into(), LockData::Text(text.into()));
        Some(Ok(true))
    }
    fn remove(&mut self, path: &str) -> Option<Result<(), String>> {
        if !self.remove {
            return None;
        }
        if let Some(m) = self.fail("remove", path) {
            return Some(Err(m));
        }
        self.files.remove(path);
        Some(Ok(()))
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
fn data_of(v: &Value) -> LockData {
    match v.get("hex") {
        Some(h) => LockData::Bytes(unhex(h.as_str().unwrap())),
        None => LockData::Text(v.as_str().unwrap().to_string()),
    }
}
fn data_json(d: &LockData) -> Value {
    match d {
        LockData::Text(t) => json!(t),
        LockData::Bytes(b) => json!({"hex": b.iter().map(|x| format!("{x:02x}")).collect::<String>()}),
    }
}
fn me_of(v: &Value) -> Me {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Me { id: s("id"), session: s("session"), who: s("who"), computer: s("computer"), app: s("app"), version: s("version") }
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        x => x.as_f64().unwrap(),
    }
}

fn run(sc: &Value) -> Vec<Value> {
    let mut fs = Fs { create: sc["io"]["create"] == true, remove: sc["io"]["remove"] == true, ..Fs::default() };
    if let Some(f) = sc["files"].as_object() {
        for (k, v) in f {
            fs.files.insert(k.clone(), data_of(v));
        }
    }
    let stale = sc.get("stale").and_then(Value::as_f64).unwrap_or(STALE_MS);
    let mut locks = DrawingLocks::new(fs, me_of(&sc["me"]), stale);
    let mut now = sc.get("now").map_or(1_798_459_200_123.0, num);
    let mut out = Vec::new();
    for o in sc["ops"].as_array().unwrap() {
        let path = o.get("path").and_then(Value::as_str).unwrap_or("");
        let r: Value = match o["op"].as_str().unwrap() {
            "time" => {
                now = num(&o["ms"]);
                Value::String("none".into())
            }
            "advance" => {
                now += num(&o["ms"]);
                Value::String("none".into())
            }
            "put" => {
                if o["text"].is_null() {
                    locks.io.files.remove(path);
                } else {
                    locks.io.files.insert(path.into(), LockData::Text(o["text"].as_str().unwrap().into()));
                }
                json!("none")
            }
            "putBytes" => {
                locks.io.files.insert(path.into(), LockData::Bytes(unhex(o["hex"].as_str().unwrap())));
                json!("none")
            }
            "fail" => {
                let k = (o["kind"].as_str().unwrap().to_string(), path.to_string());
                match o["msg"].as_str() {
                    Some(m) => {
                        locks.io.fails.insert(k, m.into());
                    }
                    None => {
                        locks.io.fails.remove(&k);
                    }
                }
                json!("none")
            }
            "race" => {
                locks.io.races.insert(path.into(), o["text"].as_str().unwrap().into());
                json!("none")
            }
            "look" => locks.look(path, now).to_value(),
            "take" => locks.take(path, o["force"] == true, now).to_value(),
            "beforeSave" => locks.before_save(path, now).to_value(),
            "release" => json!(locks.release(path, now)),
            "refresh" => Value::Array(
                locks
                    .refresh(now)
                    .into_iter()
                    .map(|(p, a)| {
                        let mut v = a.to_value();
                        if let Some(m) = v.as_object_mut() {
                            if a.state != "unreachable" {
                                m.remove("ok");
                            }
                            m.insert("path".into(), json!(p));
                        }
                        v
                    })
                    .collect(),
            ),
            "releaseAll" => {
                locks.release_all(now);
                Value::Null
            }
            "releaseAllNow" => {
                locks.release_all_now(now);
                Value::Null
            }
            "sweep" => {
                let open: Vec<String> = o["open"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
                json!(locks.sweep(&open, now))
            }
            "held" => json!(locks.held()),
            "holds" => json!(locks.holds(path)),
            other => panic!("unknown op {other}"),
        };
        let files: serde_json::Map<String, Value> = locks.io.files.iter().map(|(k, v)| (k.clone(), data_json(v))).collect();
        out.push(json!({"out": r, "files": files}));
    }
    out
}

fn opt(s: &Value) -> Option<String> {
    if s == "undef" { None } else { s.as_str().map(String::from) }
}

#[test]
fn drawing_lock_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/drawing_lock_oracle.json")).unwrap();
    let t0 = all["T0"].as_f64().unwrap();
    let scenarios = all["locks"].as_array().unwrap();
    assert!(scenarios.len() > 30);
    for s in scenarios {
        let k = s["scenario"]["k"].as_str().unwrap();
        let got = run(&s["scenario"]);
        let want = s["steps"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{k}");
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            let tag = format!("{k} step {i} {}", w["op"]["op"]);
            let wout = if w["out"] == "none"
                && matches!(w["op"]["op"].as_str(), Some("time" | "advance" | "put" | "putBytes" | "fail" | "race"))
            {
                json!("none")
            } else {
                w["out"].clone()
            };
            same(&g["out"], &wout, &tag);
            same(&g["files"], &w["files"], &format!("{tag} files"));
        }
    }
    for (n, c) in all["pure"].as_array().unwrap().iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let tag = format!("pure #{n} {name}");
        let p = || opt(&c["p"]).unwrap_or_default();
        let nullable = c["p"].is_null();
        let got = match name {
            // JS String(null) is "null", String(undefined) is "undefined"
            "baseName" | "lockPathFor" | "drawingPathOf" | "isLockName" | "lockable" => {
                let falsy = c["p"] == "undef" || nullable;
                // only lockPathFor does String(path); the others say String(path || '')
                let s = if falsy {
                    if name == "lockPathFor" { if nullable { "null".to_string() } else { "undefined".to_string() } } else { String::new() }
                } else if c["p"].is_number() {
                    c["p"].to_string()
                } else {
                    p()
                };
                match name {
                    "baseName" => json!(base_name(&s)),
                    "lockPathFor" => json!(lock_path_for(&s)),
                    "drawingPathOf" => drawing_path_of(&s).map_or(Value::Null, |v| json!(v)),
                    "isLockName" => json!(is_lock_name(&s)),
                    _ => json!(lockable(&s)),
                }
            }
            "locksIn" => {
                let names: Vec<String> =
                    c["names"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect()).unwrap_or_default();
                json!(locks_in(&names).into_iter().map(|(l, d)| json!({"lock": l, "drawing": d})).collect::<Vec<_>>())
            }
            "makeLock" => {
                let since = c["since"].as_str();
                make_lock(c["path"].as_str().unwrap(), &me_of(&c["me"]), num(&c["now"]), since).map_or(Value::Null, |l| l.to_value())
            }
            "encodeLock" => {
                json!(encode_lock(&make_lock(c["path"].as_str().unwrap(), &me_of(&c["me"]), num(&c["now"]), c["since"].as_str()).unwrap()))
            }
            "parseLock" => {
                let d = match &c["t"] {
                    Value::Null => None,
                    Value::String(s) if s == "undef" => None,
                    Value::String(s) => Some(LockData::Text(s.clone())),
                    _ => None,
                };
                parse_lock(d.as_ref()).map_or(Value::Null, |l| l.to_value())
            }
            "judgeLock" => {
                let d = c["t"].as_str().map(|s| LockData::Text(s.to_string()));
                let j = judge_lock(d.as_ref(), &me_of(&c["me"]), t0, num(&c["stale"]));
                json!({"state": j.state, "who": j.who, "computer": j.computer, "since": j.since, "seen": j.seen, "ageMs": j.age_ms, "lock": j.lock.map(|l| l.to_value())})
            }
            "consts" => {
                json!({"LOCK_FORMAT": LOCK_FORMAT, "LOCK_EXT": LOCK_EXT, "LOCK_DEFAULTS": {"refreshMs": REFRESH_MS, "staleMs": STALE_MS}})
            }
            other => panic!("unknown {other}"),
        };
        same(&got, &c["out"], &tag);
    }
}
