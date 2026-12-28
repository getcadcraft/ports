//! xref-watch.js (xref_watch.rs, CadCraft 0.17.0) against the JavaScript. `tests/data/xref_watch_oracle.json` was made by running the
//! reference under node: `node lock_oracle.mjs <dir>` (scripted sessions of the watch over fake stats and lock files, including a
//! foreign AutoCAD .dwl/.dwl2 pair; the machine clock UTC).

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

use cc_engine::drawing_lock::{LockData, Me};
use cc_engine::xref_watch::*;
use serde_json::{Value, json};

struct Host {
    stats: BTreeMap<String, Result<Option<Stat>, String>>,
    files: BTreeMap<String, String>,
    fail_read: Option<String>,
}
impl XrefHost for Host {
    fn stat_of(&mut self, rec: &Rec) -> Result<Option<Stat>, String> {
        self.stats.get(&rec.name).cloned().unwrap_or(Ok(None))
    }
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String> {
        if let Some(m) = &self.fail_read {
            return Err(m.clone());
        }
        Ok(self.files.get(path).map(|t| LockData::Text(t.clone())))
    }
    fn can_read(&self) -> bool {
        true
    }
}
trait H {
    fn h(&mut self) -> &mut Host;
}
impl H for Host {
    fn h(&mut self) -> &mut Host {
        self
    }
}
impl H for NoRead {
    fn h(&mut self) -> &mut Host {
        &mut self.0
    }
}
struct NoRead(Host);
impl XrefHost for NoRead {
    fn stat_of(&mut self, rec: &Rec) -> Result<Option<Stat>, String> {
        self.0.stat_of(rec)
    }
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String> {
        self.0.read(path)
    }
    fn can_read(&self) -> bool {
        false
    }
}

fn stat(v: &Value) -> Option<Stat> {
    if v.is_null() {
        return None;
    }
    let n = |x: &Value| match x {
        Value::String(s) if s == "NaN" => f64::NAN,
        x => x.as_f64().unwrap(),
    };
    Some(Stat { mtime: n(&v["mtime"]), size: n(&v["size"]) })
}
fn checked_json(c: &[Checked]) -> Value {
    Value::Array(
        c.iter()
            .map(|x| json!({"name": x.name, "state": x.state, "st": x.st.map(|s| json!({"mtime": s.mtime, "size": s.size}))}))
            .collect(),
    )
}

enum AnyWatch {
    A(XrefWatch<Host>),
    B(XrefWatch<NoRead>),
}
macro_rules! w {
    ($s:expr, $x:ident => $e:expr) => {
        match $s {
            AnyWatch::A($x) => $e,
            AnyWatch::B($x) => $e,
        }
    };
}

#[test]
fn xref_watch_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/xref_watch_oracle.json")).unwrap();
    let t0 = all["T0"].as_f64().unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() >= 6);
    for case in cases {
        let sc = &case["scenario"];
        let k = sc["k"].as_str().unwrap();
        let mut files = BTreeMap::new();
        if let Some(f) = sc["files"].as_object() {
            for (p, t) in f {
                files.insert(p.clone(), t.as_str().unwrap().to_string());
            }
        }
        let host = Host { stats: BTreeMap::new(), files, fail_read: None };
        let me = Me {
            id: "A1".into(),
            session: "w1".into(),
            who: "Ada Park".into(),
            computer: "DRAFT-07".into(),
            app: "CadCraft".into(),
            version: "1.0".into(),
        };
        let mut w = if sc["noLockIo"] == true {
            AnyWatch::B(XrefWatch::new(NoRead(host), me, 0))
        } else {
            AnyWatch::A(XrefWatch::new(host, me, 0))
        };
        let mut last: Vec<Checked> = Vec::new();
        for (i, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let o = &step["op"];
            let name = o.get("name").and_then(Value::as_str).unwrap_or("");
            let tag = format!("{k} step {i} {}", o["op"]);
            let out: Value = match o["op"].as_str().unwrap() {
                "stat" => {
                    let r: Result<Option<Stat>, String> = match &o["st"] {
                        Value::String(_) => Err("cannot".into()),
                        v => Ok(stat(v)),
                    };
                    w!(&mut w, x => x.host.h().stats.insert(name.to_string(), r));
                    json!("none")
                }
                "put" => {
                    let p = o["path"].as_str().unwrap().to_string();
                    w!(&mut w, x => { match o["text"].as_str() { Some(t) => { x.host.h().files.insert(p, t.to_string()); } None => { x.host.h().files.remove(&p); } } });
                    json!("none")
                }
                "failRead" => {
                    let m = o["msg"].as_str().map(String::from);
                    w!(&mut w, x => x.host.h().fail_read = m);
                    json!("none")
                }
                "track" => {
                    let op = &o["opts"];
                    let base = stat(op.get("base").unwrap_or(&Value::Null));
                    let h = op.get("handle").and_then(Value::as_str);
                    let p = op.get("path").and_then(Value::as_str);
                    let l = op.get("lockPath").and_then(Value::as_str);
                    w!(&mut w, x => x.track(name, base.as_ref(), h, p, l));
                    json!("none")
                }
                "untrack" => {
                    w!(&mut w, x => x.untrack(name));
                    json!("none")
                }
                "rebase" => {
                    let s = stat(o.get("st").unwrap_or(&Value::Null));
                    w!(&mut w, x => x.rebase(name, s.as_ref()));
                    json!("none")
                }
                "later" => {
                    let s = stat(o.get("st").unwrap_or(&Value::Null));
                    w!(&mut w, x => x.later(name, s.as_ref()));
                    json!("none")
                }
                "has" => json!(w!(&w, x => x.has(name))),
                "names" => json!(w!(&w, x => x.names())),
                "canCheck" => json!(w!(&w, x => x.can_check(name))),
                "check" => {
                    last = w!(&mut w, x => x.check());
                    checked_json(&last)
                }
                "fresh" => json!(w!(&mut w, x => x.fresh(&last))),
                "lockOf" => {
                    let r = w!(&mut w, x => x.lock_of(name, t0));
                    json!({"state": r.state, "who": r.who, "computer": r.computer, "since": r.since})
                }
                other => panic!("unknown op {other}"),
            };
            same(&out, &step["out"], &tag);
        }
    }
}
