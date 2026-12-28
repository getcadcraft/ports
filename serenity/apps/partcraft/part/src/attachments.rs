//! attachments.js (0.15 MW.691, 0.17.0): files attached to a design. The files travel inside the design file, so the limits keep the
//! design openable. Here: what the file reader does with an untrusted list (`clean`) and the name, type and size rules it uses.

use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// `MAX_FILE`.
pub const MAX_FILE: f64 = 10.0 * 1024.0 * 1024.0;
/// `MAX_TOTAL`.
pub const MAX_TOTAL: f64 = 25.0 * 1024.0 * 1024.0;
/// `MAX_COUNT`.
pub const MAX_COUNT: usize = 100;
/// `MAX_NAME`.
pub const MAX_NAME: usize = 120;

fn name_drop(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
/// `cleanName(s)`: a file name without folders or control characters.
pub fn clean_name(v: Option<&Value>) -> String {
    let s: String = js::str_of(v).chars().filter(|c| !name_drop(*c)).collect();
    let last = s.rsplit(['\\', '/']).next().unwrap_or("");
    let base = js::trim(last);
    if base.is_empty() || base.chars().all(|c| c == '.') {
        return "file".into();
    }
    if js::len16(base) <= MAX_NAME {
        return base.to_string();
    }
    let dot = base.rfind('.').map(|b| js::len16(&base[..b]));
    let total = js::len16(base);
    let ext = match dot {
        Some(d) if d > 0 && total - d <= 12 => base.get(base.rfind('.').unwrap_or(0)..).unwrap_or(""),
        _ => "",
    };
    js::slice16(base, MAX_NAME - js::len16(ext)) + ext
}
/// `cleanType(s)`: a media type as lower case words, else `application/octet-stream`.
pub fn clean_type(v: Option<&Value>) -> String {
    let Some(s) = v.and_then(Value::as_str) else { return "application/octet-stream".into() };
    let word = |x: &str, rest: usize| {
        let b = x.as_bytes();
        !b.is_empty()
            && b[0].is_ascii_alphanumeric()
            && b.len() <= rest + 1
            && b[1..].iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'-'))
    };
    match s.split_once('/') {
        Some((a, b)) if word(a, 60) && word(b, 80) => s.to_lowercase(),
        _ => "application/octet-stream".into(),
    }
}
/// `b64Size(s)`: the bytes a base64 string holds, or -1 when it is not base64.
pub fn b64_size(v: Option<&Value>) -> f64 {
    let Some(s) = v.and_then(Value::as_str) else { return -1.0 };
    let b = s.as_bytes();
    if b.len() % 4 != 0 {
        return -1.0;
    }
    let body = b.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'+' || **c == b'/').count();
    let pad = b.len() - body;
    if pad > 2 || !b[body..].iter().all(|c| *c == b'=') {
        return -1.0;
    }
    (b.len() / 4 * 3) as f64
        - if s.ends_with("==") {
            2.0
        } else if s.ends_with('=') {
            1.0
        } else {
            0.0
        }
}
fn free_name(list: &[Value], name: &str) -> String {
    let have: HashSet<String> = list.iter().map(|a| jv::s(a, "name").to_lowercase()).collect();
    if !have.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let dot = name.rfind('.').filter(|b| *b > 0);
    let (stem, ext) = match dot {
        Some(b) => (&name[..b], &name[b..]),
        None => (name, ""),
    };
    let mut i = 2;
    loop {
        let keep = MAX_NAME.saturating_sub(js::len16(ext) + 6);
        let n = clean_name(Some(&Value::String(format!("{} ({i}){ext}", js::slice16(stem, keep)))));
        if !have.contains(&n.to_lowercase()) {
            return n;
        }
        i += 1;
    }
}
/// `/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/`.
fn added_ok(v: Option<&Value>) -> bool {
    let Some(s) = v.and_then(Value::as_str) else { return false };
    let b = s.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}
fn id_ok(s: &str) -> bool {
    let r = s.strip_prefix('a').unwrap_or("");
    s.starts_with('a') && (1..=20).contains(&r.len()) && r.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
}
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}
fn new_id(list: &[Value], rng: &mut dyn FnMut() -> f64) -> String {
    let have: HashSet<&str> = list.iter().map(|a| jv::s(a, "id")).collect();
    loop {
        let id = format!("a{}", base36((rng() * 36f64.powi(8)).floor() as u64));
        if !have.contains(id.as_str()) {
            return id;
        }
    }
}
/// `clean(raw)`: an untrusted file's list → `{ list, dropped }`: a damaged entry or one past a limit is left out and counted. `rng` is `Math.random`.
pub fn clean(raw: Option<&Value>, rng: &mut dyn FnMut() -> f64) -> (Vec<Value>, f64) {
    let mut out: Vec<Value> = Vec::new();
    let mut dropped = 0.0;
    let Some(raw) = raw.filter(|r| !r.is_null()) else { return (out, dropped) };
    let Some(list) = raw.as_array() else { return (out, 1.0) };
    let mut ids: HashSet<String> = HashSet::new();
    let mut total = 0.0;
    for a in list {
        let size = if jv::truthy(Some(a)) && (a.is_object() || a.is_array()) { b64_size(a.get("data")) } else { -1.0 };
        if size < 0.0 || size > MAX_FILE || total + size > MAX_TOTAL || out.len() >= MAX_COUNT {
            dropped += 1.0;
            continue;
        }
        let id = match a.get("id").and_then(Value::as_str) {
            Some(s) if id_ok(s) && !ids.contains(s) => s.to_string(),
            _ => new_id(&out, rng),
        };
        ids.insert(id.clone());
        total += size;
        let name = free_name(&out, &clean_name(a.get("name")));
        let mut o = Map::new();
        o.insert("id".into(), id.into());
        o.insert("name".into(), name.into());
        o.insert("type".into(), clean_type(a.get("type")).into());
        o.insert("size".into(), jv::num(size));
        o.insert("data".into(), a.get("data").cloned().unwrap_or(Value::Null));
        o.insert("added".into(), if added_ok(a.get("added")) { a["added"].clone() } else { json!("") });
        out.push(Value::Object(o));
    }
    (out, dropped)
}
