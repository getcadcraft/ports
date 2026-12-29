//! part-links-read.js (0.17.0) — the saved form of a step of linked bodies (0.16 MW.1451; untrusted input).

use crate::{js, jv};
use serde_json::{Map, Value, json};

fn is_hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn names(a: Option<&Value>) -> Value {
    match a.and_then(Value::as_array) {
        Some(a) => Value::Array(
            a.iter().filter(|x| x.is_string()).take(500).map(|x| Value::String(js::slice16(x.as_str().unwrap_or(""), 1010))).collect(),
        ),
        None => json!([]),
    }
}
fn digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
}

/// `srcOf(src, picks, skip)`.
pub fn src_of(src: &Value, picks: Value, skip: Value) -> Value {
    let mut o = Map::new();
    o.insert("file".into(), js::slice16(&js::str_of(src.get("file")), 300).into());
    o.insert("hash".into(), src.get("hash").cloned().unwrap_or(Value::Null));
    if jv::truthy(src.get("at")) {
        o.insert("at".into(), js::slice16(&js::str_of(src.get("at")), 40).into());
    }
    if let Some(s) = src.get("size").and_then(Value::as_f64).filter(|s| s.is_finite() && *s >= 0.0) {
        o.insert("size".into(), jv::num(s.floor()));
    }
    o.insert("picks".into(), picks);
    o.insert("skip".into(), skip);
    if jv::truthy(src.get("place")) {
        o.insert("place".into(), src["place"].clone());
    }
    if jv::truthy(src.get("set")) {
        o.insert("set".into(), src["set"].clone());
    }
    Value::Object(o)
}

/// `readPartLink(raw)`.
pub fn read_part_link(raw: &Value) -> Option<Value> {
    let file = raw.get("file").and_then(Value::as_str).filter(|f| !js::trim(f).is_empty())?;
    let hash = raw.get("hash").and_then(Value::as_str).filter(|h| is_hex16(h))?;
    let at = raw.get("at").and_then(Value::as_str).unwrap_or("");
    let place = read_place(raw.get("place")).unwrap_or(Value::Null);
    let set = match raw.get("set").and_then(Value::as_str) {
        Some(s) if s.len() >= 2 && (s.starts_with('f') || s.starts_with('k')) && digits(&s[1..], 16) => Value::String(s.to_string()),
        _ => Value::Null,
    };
    Some(src_of(
        &json!({"file": js::trim(file), "hash": hash, "at": at, "size": raw.get("size").cloned().unwrap_or(Value::Null), "place": place, "set": set}),
        names(raw.get("picks")),
        names(raw.get("skip")),
    ))
}

fn three(a: Option<&Value>, max: f64) -> Value {
    match a.and_then(Value::as_array) {
        Some(a) if a.len() == 3 && a.iter().all(|v| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= max)) => Value::Array(a.clone()),
        _ => json!([0, 0, 0]),
    }
}
fn clone_ref(r: Option<&Value>, kinds: &[&str]) -> Option<Value> {
    let r = r.filter(|r| r.is_object() && r.get("kind").and_then(Value::as_str).is_some_and(|k| kinds.contains(&k)))?;
    let s = jv::stringify(r);
    if js::len16(&s) < 3000 { jv::parse(&s) } else { None }
}

/// `readPlace(raw)`: partLink.place, checked; None when it places nothing.
pub fn read_place(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let onto_raw = raw.get("onto");
    let point = clone_ref(onto_raw.and_then(|o| o.get("point")), &["fixed", "ref", "sketch", "vertex", "center"]);
    let plane = clone_ref(onto_raw.and_then(|o| o.get("plane")), &["base", "fixed", "ref", "face"]);
    let onto = if point.is_some() || plane.is_some() {
        let mut o = Map::new();
        if let Some(p) = point {
            o.insert("point".into(), p);
        }
        if let Some(p) = plane {
            o.insert("plane".into(), p);
        }
        if onto_raw.and_then(|x| x.get("flip")) == Some(&Value::Bool(true)) {
            o.insert("flip".into(), true.into());
        }
        Some(Value::Object(o))
    } else {
        None
    };
    let mv = three(raw.get("move"), 1e7);
    let tn = three(raw.get("turn"), 36000.0);
    let lr = raw.get("last").and_then(|l| l.get("r")).and_then(Value::as_array);
    let lt = raw.get("last").and_then(|l| l.get("t")).and_then(Value::as_array);
    let last = match (lr, lt) {
        (Some(r), Some(t))
            if r.len() == 9
                && r.iter().all(|v| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= 1.000001))
                && t.len() == 3
                && t.iter().all(|v| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() < 1e9)) =>
        {
            Some(json!({"r": r, "t": t}))
        }
        _ => None,
    };
    let any = |v: &Value| v.as_array().is_some_and(|a| a.iter().any(|x| jv::truthy(Some(x))));
    if onto.is_none() && last.is_none() && !any(&mv) && !any(&tn) {
        return None;
    }
    let mut o = Map::new();
    o.insert("move".into(), mv);
    o.insert("turn".into(), tn);
    if let Some(x) = onto {
        o.insert("onto".into(), x);
    }
    if let Some(x) = last {
        o.insert("last".into(), x);
    }
    Some(Value::Object(o))
}

fn block_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `readLayoutLinks(raw, features)`: the linked sketches and planes of a part.
pub fn read_layout_links(raw: Option<&Value>, features: &[Value]) -> Vec<Value> {
    let ids: std::collections::HashSet<String> = features.iter().map(|f| js::str_of(f.get("id"))).collect();
    let map = |m: Option<&Value>| -> Value {
        let mut o = Map::new();
        if let Some(m) = m.and_then(Value::as_object) {
            for (k, v) in m
                .iter()
                .filter(|(k, v)| k.starts_with('f') && digits(&k[1..], 16) && v.as_str().is_some_and(|s| ids.contains(s)))
                .take(2000)
            {
                o.insert(k.clone(), v.clone());
            }
        }
        Value::Object(o)
    };
    let mut out: Vec<Value> = Vec::new();
    for l in jv::arr(raw).iter().take(50) {
        let Some(pl) = l.get("partLink").and_then(read_part_link) else { continue };
        let id = match l.get("id").and_then(Value::as_str) {
            Some(s) if s.starts_with('k') && digits(&s[1..], 16) => s,
            _ => continue,
        };
        if out.iter().any(|x| x.get("id").and_then(Value::as_str) == Some(id)) {
            continue;
        }
        let lm = l.get("map");
        let mut extra = Map::new();
        for k in ["a", "t"] {
            let m = map(lm.and_then(|m| m.get(k)));
            if m.as_object().is_some_and(|o| !o.is_empty()) {
                extra.insert(k.into(), m);
            }
        }
        let mut blocks = Map::new();
        if let Some(b) = lm.and_then(|m| m.get("b")).and_then(Value::as_object) {
            for (k, v) in b.iter().filter(|(k, v)| block_id(k) && v.as_str().is_some_and(block_id)).take(200) {
                blocks.insert(k.clone(), v.clone());
            }
        }
        if !blocks.is_empty() {
            extra.insert("b".into(), Value::Object(blocks));
        }
        let mut on = Map::new();
        if let Some(b) = lm.and_then(|m| m.get("on")).and_then(Value::as_object) {
            for (k, v) in b.iter().filter(|(k, v)| ids.contains(*k) && v.as_str().is_some_and(|s| ids.contains(s))).take(2000) {
                on.insert(k.clone(), v.clone());
            }
        }
        if !on.is_empty() {
            extra.insert("on".into(), Value::Object(on));
        }
        let mut mp = Map::new();
        mp.insert("s".into(), map(lm.and_then(|m| m.get("s"))));
        mp.insert("p".into(), map(lm.and_then(|m| m.get("p"))));
        for (k, v) in extra {
            mp.insert(k, v);
        }
        let name = if jv::truthy(l.get("name")) { js::slice16(&js::str_of(l.get("name")), 120) } else { String::new() };
        out.push(json!({"id": id, "name": name, "partLink": pl, "map": Value::Object(mp)}));
    }
    out
}

/// `readLinkKeys(raw, bodies, surfs)`: `bodies` and `surfs`: how many the step's data holds.
pub fn read_link_keys(raw: &Value, bodies: usize, surfs: usize) -> Option<Value> {
    let nums = |a: Option<&Value>, n: usize| -> Option<Vec<f64>> {
        let a = a.and_then(Value::as_array).filter(|a| a.len() == n)?;
        let v: Vec<f64> = a.iter().map(|x| x.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f < 1e9)).collect::<Option<_>>()?;
        let mut s: Vec<u64> = v.iter().map(|x| *x as u64).collect();
        s.sort_unstable();
        s.dedup();
        (s.len() == n).then_some(v)
    };
    if !raw.is_object() {
        return None;
    }
    let ids = nums(raw.get("ids"), bodies)?;
    let keys = nums(raw.get("keys"), surfs)?;
    let ok_n = |k: &str| raw.get(k).and_then(Value::as_f64).filter(|x| x.fract() == 0.0 && *x < 1e9).unwrap_or(0.0);
    let (mut nb, mut nf) = (ok_n("nb"), ok_n("nf"));
    for x in &ids {
        if *x >= nb {
            nb = x + 1.0;
        }
    }
    for x in &keys {
        if *x >= nf {
            nf = x + 1.0;
        }
    }
    Some(json!({"ids": ids, "keys": keys, "nb": nb, "nf": nf}))
}
