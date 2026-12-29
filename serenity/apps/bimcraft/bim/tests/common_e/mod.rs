//! Shared by the FP19 slice e wall tests: the oracle JSON helpers, STEP edits, and `run_op`, which runs one change on a copy of
//! a model and compares what it returned, threw and changed with what the JavaScript's own run recorded (`wall_e_common.mjs`).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use cc_bim::api::R;
use cc_bim::draw::writer::W;
use cc_bim::wapi::{Api, JV, Line, P};
use serde_json::{Value as J, json};

pub fn load(name: &str) -> J {
    let p = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap_or_else(|e| panic!("{p}: {e}"))
}

pub fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// Equal, numbers to 1e-9 (relative above 1); `null` and a non-finite number are the same thing in the oracle files.
pub fn close(a: &J, b: &J, path: &str) {
    match (a, b) {
        (J::Number(_), J::Number(_)) | (J::Null, J::Number(_)) | (J::Number(_), J::Null) => {
            let (x, y) = (f(a), f(b));
            if x.is_nan() || y.is_nan() || !x.is_finite() || !y.is_finite() {
                assert!(!x.is_finite() && !y.is_finite(), "{path}: {a} vs {b}");
            } else {
                assert!((x - y).abs() <= 1e-9 * y.abs().max(1.0), "{path}: {a} vs {b}");
            }
        }
        (J::Array(x), J::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length {a} vs {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"));
            }
        }
        (J::Object(x), J::Object(y)) => {
            let mut kx: Vec<_> = x.keys().collect();
            let mut ky: Vec<_> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys of {a} vs {b}");
            for k in x.keys() {
                close(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        // a GlobalId a pset keeps of another fresh line (a lintel's beam) is a fresh one on each side
        (J::String(x), J::String(y))
            if path.ends_with(".NominalValue.v")
                && [x, y].iter().all(|g| g.len() == 22 && g.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')) => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

pub fn edit(text: &str, e: &J) -> String {
    match e["op"].as_str() {
        Some("drop") => {
            let c = e["contains"].as_str().unwrap();
            text.split('\n').filter(|l| !l.contains(c)).collect::<Vec<_>>().join("\n")
        }
        _ => {
            let from = e["from"].as_str().unwrap();
            assert!(text.contains(from), "edit does nothing: {from}");
            text.replacen(from, e["to"].as_str().unwrap(), 1)
        }
    }
}
pub fn edits(text: &str, list: &J) -> String {
    list.as_array().map(|a| a.iter().fold(text.to_string(), |t, e| edit(&t, e))).unwrap_or_else(|| text.to_string())
}

pub fn open(text: String) -> Api {
    Api::open(Arc::from(text.into_bytes().into_boxed_slice()), 1).unwrap()
}

fn pj(p: &P) -> J {
    match p {
        P::Undef | P::Null => J::Null,
        P::Bool(b) => json!(b),
        P::Num(n) => json!(n),
        P::Str(s) => json!(s.lossy()),
        P::Arr(a) => J::Array(a.iter().map(pj).collect()),
        P::Obj => json!({"o": 1}),
    }
}
pub fn jv(v: &JV) -> J {
    match v {
        JV::Null => J::Null,
        JV::Derived => json!({"t": null, "v": null}),
        JV::H(n) => json!({"h": n}),
        JV::Num(n) => json!(n),
        JV::Str(s) => json!(s.lossy()),
        JV::Bool(b) => json!(b),
        JV::T(t) => json!({"t": t.name.as_deref(), "v": pj(&t.v)}),
        JV::L(l) => J::Array(l.iter().map(jv).collect()),
    }
}
pub fn line_json(l: &Line, fresh: bool) -> J {
    let mut o = serde_json::Map::new();
    o.insert("c".into(), json!(&*l.class));
    for (k, v) in &l.attrs {
        o.insert(k.to_string(), if &**k == "GlobalId" && fresh { json!("<guid>") } else { jv(v) });
    }
    J::Object(o)
}
pub fn snap(w: &W<'_>) -> BTreeMap<u64, (f64, String)> {
    let mut m = BTreeMap::new();
    let top = w.api.f.max_id as u64;
    for i in 1..=top {
        let id = i as f64;
        if let Ok(Some(l)) = w.api.line(id) {
            m.insert(i, (id, line_json(&l, false).to_string()));
        }
    }
    m
}

/// Run `fun` as one journaled change on the model `text` and compare with the JS record `op` (`runOp`): what it returned
/// (`result`, its journal reduced to the ids), what it threw (`threw`), the lines changed and the ones deleted.
pub fn run_op<F>(text: String, op: &J, fun: F)
where
    F: for<'x> FnOnce(&mut W<'x>) -> R<J>,
{
    let name = op["name"].as_str().unwrap_or("?");
    let mut api = open(text);
    let mut w = W::new(&mut api).unwrap();
    let before = snap(&w);
    let top = w.api.f.max_id;
    let out = w.run(fun);
    let threw = op["threw"].as_str();
    match (&out, threw) {
        (Err(e), Some(t)) => assert_eq!(e.0, t, "{name}: error"),
        (Err(e), None) => panic!("{name}: Rust threw {:?}, the JavaScript did not", e.0),
        (Ok(_), Some(t)) => panic!("{name}: the JavaScript threw {t:?}, Rust did not"),
        (Ok((res, j)), None) => {
            let wj = &op["result"]["journal"];
            close(&json!(j.created), &wj["created"], &format!("{name}: created"));
            let mut a: Vec<f64> = j.before.iter().map(|(i, _)| *i).collect();
            let mut b: Vec<f64> = wj["before"].as_array().unwrap().iter().map(f).collect();
            a.sort_by(|x, y| x.partial_cmp(y).unwrap());
            b.sort_by(|x, y| x.partial_cmp(y).unwrap());
            assert_eq!(a, b, "{name}: journal.before");
            let mut want = op["result"].clone();
            if let Some(o) = want.as_object_mut() {
                o.remove("journal");
            }
            if want.as_object().is_some_and(|o| o.is_empty()) {
                want = J::Null;
            }
            close(res, &want, &format!("{name}.result"));
        }
    }
    let after = snap(&w);
    let mut changed = serde_json::Map::new();
    let mut deleted = Vec::new();
    for (k, (id, s)) in &after {
        if before.get(k).map(|b| &b.1) != Some(s) {
            let l = w.api.line(*id).unwrap().unwrap();
            changed.insert(k.to_string(), line_json(&l, *id > top));
        }
    }
    for (k, (id, _)) in &before {
        if !after.contains_key(k) {
            deleted.push(*id);
        }
    }
    close(&J::Object(changed), &op["changed"], &format!("{name}.changed"));
    close(&json!(deleted), &op["deleted"], &format!("{name}: deleted"));
}

/// A read-only call on `text` compared with the JS record (`readOp`).
pub fn read_op<F>(text: String, op: &J, fun: F)
where
    F: for<'x> FnOnce(&mut W<'x>) -> R<J>,
{
    let name = op["name"].as_str().unwrap_or("?");
    let mut api = open(text);
    let mut w = W::new(&mut api).unwrap();
    match (fun(&mut w), op["threw"].as_str()) {
        (Err(e), Some(t)) => assert_eq!(e.0, t, "{name}: error"),
        (Err(e), None) => panic!("{name}: Rust threw {:?}, the JavaScript did not", e.0),
        (Ok(_), Some(t)) => panic!("{name}: the JavaScript threw {t:?}, Rust did not"),
        (Ok(r), None) => close(&r, &op["result"], &format!("{name}.result")),
    }
}
