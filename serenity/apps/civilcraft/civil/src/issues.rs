//! issues.js (0.17.0): issues in CivilCraft (0.10 CV.1): a problem pinned to a place on the plan, an alignment station,
//! a surface point or a pipe, with a title, a status, comments and the view it was seen in; BCF topics in and out. Issues,
//! pins, views and topics are JSON objects (`serde_json::Value`), as the saved file and the BCF reader give them.
//!
//! Randomness and the clock are the caller's: a function that makes a guid takes a `new_uuid` closure, one that stamps a
//! time takes `now` (ms since 1970). Dates are read as `new Date(v)` reads them for numbers, `null` and ISO-8601 texts
//! (date, date-time, with `Z` or an offset; a date-time without one is UTC); other date texts the JavaScript's
//! legacy parser accepts are taken as invalid (the time `now`).

use crate::js::{fin, jnum, num_to_string, slice16, to_js_string, trim};
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

pub const STATES: [&str; 4] = ["open", "active", "resolved", "closed"];
pub const PIN_KINDS: [&str; 5] = ["plan", "station", "surface", "pipe", "structure"];
pub const LIMIT_ISSUES: usize = 5000;
pub const LIMIT_COMMENTS: usize = 200;
pub const LIMIT_TEXT: usize = 4000;
pub const LIMIT_TITLE: usize = 200;
pub const LAYER_DEFS: [(&str, &str, i32); 2] = [("C-ISSU-OPEN", "iss.layer.open", 1), ("C-ISSU-DONE", "iss.layer.done", 8)];

/// `str(v, n)`: text (`v ?? ''`), control characters (but tab, newline and carriage return) to spaces, trimmed, cut to n units.
fn str_of(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    };
    let cleaned: String = s
        .chars()
        .map(|c| {
            let u = c as u32;
            if (u <= 8) || u == 0x0b || u == 0x0c || (0x0e..=0x1f).contains(&u) || u == 0x7f { ' ' } else { c }
        })
        .collect();
    slice16(&trim(&cleaned), n)
}
fn str_s(s: &str, n: usize) -> String {
    str_of(Some(&Value::String(s.to_string())), n)
}

/// `mPer(units)`: metres in a project unit.
pub fn m_per(units: &str) -> f64 {
    if units == "m" { 1.0 } else { 0.3048 }
}

// ---- dates ----
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// `new Date(ms).toISOString()` (ms a valid time value).
pub fn iso_string(ms: f64) -> String {
    let ms = ms.floor() as i64;
    let days = ms.div_euclid(86_400_000);
    let rem = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let ys = if (0..=9999).contains(&y) { format!("{y:04}") } else { format!("{}{:06}", if y < 0 { '-' } else { '+' }, y.abs()) };
    format!("{ys}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000)
}
const MAX_TIME: f64 = 8.64e15;
/// `Date.parse` of an ISO-8601 text: ms since 1970, or None.
pub fn parse_iso(s: &str) -> Option<f64> {
    let re = crate::re!(
        "^([+-]\\d{6}|\\d{4})(?:-(\\d\\d)(?:-(\\d\\d))?)?(?:[Tt ](\\d\\d):(\\d\\d)(?::(\\d\\d)(?:\\.(\\d+))?)?(Z|z|[+-]\\d\\d:?\\d\\d)?|(Z|z))?$"
    );
    let g = crate::js::exec(re, s)?;
    let num = |i: usize| g.get(i).and_then(|x| x.as_deref()).and_then(|t| t.parse::<i64>().ok());
    let y = g.get(1)?.as_deref()?.parse::<i64>().ok()?;
    let (mo, d) = (num(2).unwrap_or(1), num(3).unwrap_or(1));
    let (h, mi, sec) = (num(4).unwrap_or(0), num(5).unwrap_or(0), num(6).unwrap_or(0));
    let frac = g.get(7).and_then(|x| x.as_deref()).map_or(0.0, |t| {
        let digits: String = t.chars().take(3).collect();
        let v: f64 = digits.parse().unwrap_or(0.0);
        v * 10f64.powi(3 - digits.len() as i32)
    });
    // V8 takes any day 1 to 31 and rolls it over into the next month (2024-02-30 is March 1)
    if !(1..=12).contains(&mo) {
        return None;
    }
    if !(1..=31).contains(&d) || h > 24 || mi > 59 || sec > 59 || (h == 24 && (mi != 0 || sec != 0 || frac != 0.0)) {
        return None;
    }
    let off = match g.get(8).and_then(|x| x.as_deref()) {
        None | Some("Z" | "z") => 0,
        Some(t) => {
            let sign = if t.starts_with('-') { -1 } else { 1 };
            let digits: String = t.chars().filter(char::is_ascii_digit).collect();
            let (oh, om): (i64, i64) = (digits.get(0..2)?.parse().ok()?, digits.get(2..4)?.parse().ok()?);
            if oh > 23 || om > 59 {
                return None;
            }
            sign * (oh * 60 + om)
        }
    };
    let t = (days_from_civil(y, mo, d) * 86_400_000 + h * 3_600_000 + mi * 60_000 + sec * 1000) as f64 + frac - off as f64 * 60_000.0;
    if t.abs() <= MAX_TIME { Some(t) } else { None }
}
/// `new Date(v).getTime()` for a JSON value (None = invalid date). `null` is the epoch, a number its ms.
pub fn date_ms(v: Option<&Value>) -> Option<f64> {
    match v {
        None => None,
        Some(Value::Null) => Some(0.0),
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite() && x.abs() <= MAX_TIME).map(f64::trunc),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Value::String(s)) => parse_iso(&trim(s)),
        _ => None,
    }
}
/// `iso(v)`: the ISO text of the date `v`, else of the time `now`.
pub fn iso(v: Option<&Value>, now: f64) -> String {
    iso_string(date_ms(v).unwrap_or(now))
}

fn obj(v: Option<&Value>) -> Option<&Map<String, Value>> {
    v.and_then(Value::as_object)
}
fn truthy(v: Option<&Value>) -> bool {
    crate::js::truthy(v)
}

// ---- pins and views ----
/// `cleanPin(p)`: a pin with a place, or None.
pub fn clean_pin(p: Option<&Value>) -> Option<Value> {
    let p = obj(p)?;
    let (x, y) = (fin(p.get("x"))?, fin(p.get("y"))?);
    if x.abs() > 1e12 || y.abs() > 1e12 {
        return None;
    }
    let ref_v = match p.get("ref") {
        Some(Value::Object(r)) => {
            let mut m = Map::new();
            if truthy(r.get("alignment")) {
                m.insert("alignment".into(), json!(str_of(r.get("alignment"), 40)));
            }
            if let Some(v) = fin(r.get("sta")) {
                m.insert("sta".into(), jnum(v));
            }
            if let Some(v) = fin(r.get("off")) {
                m.insert("off".into(), jnum(v));
            }
            if truthy(r.get("id")) {
                m.insert("id".into(), json!(str_of(r.get("id"), 40)));
            }
            if truthy(r.get("name")) {
                m.insert("name".into(), json!(str_of(r.get("name"), 80)));
            }
            Some(m)
        }
        _ => None,
    };
    let kind = p.get("kind").and_then(Value::as_str).filter(|k| PIN_KINDS.contains(k)).unwrap_or("plan");
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind));
    out.insert("x".into(), jnum(x));
    out.insert("y".into(), jnum(y));
    out.insert("z".into(), fin(p.get("z")).map_or(Value::Null, jnum));
    if let Some(r) = ref_v.filter(|r| !r.is_empty()) {
        out.insert("ref".into(), Value::Object(r));
    }
    Some(Value::Object(out))
}
fn clean_view(v: Option<&Value>) -> Option<Value> {
    let v = obj(v)?;
    let (cx, cy, h) = (fin(v.get("cx"))?, fin(v.get("cy"))?, fin(v.get("h"))?);
    if h > 0.0 { Some(json!({"cx": jnum(cx), "cy": jnum(cy), "h": jnum(h)})) } else { None }
}

/// `pinAt(x, y, { kind, z, ref })`.
pub fn pin_at(x: f64, y: f64, kind: &str, z: Option<f64>, ref_: Option<&Value>) -> Option<Value> {
    let mut p = Map::new();
    p.insert("kind".into(), json!(kind));
    p.insert("x".into(), jnum(x));
    p.insert("y".into(), jnum(y));
    p.insert("z".into(), z.map_or(Value::Null, jnum));
    p.insert("ref".into(), ref_.cloned().unwrap_or(Value::Null));
    clean_pin(Some(&Value::Object(p)))
}

/// What `al.pointAt(sta)` gives: the place and the direction (`dir`, else `az`).
#[derive(Clone, Copy, Debug)]
pub struct StationPoint {
    pub x: f64,
    pub y: f64,
    pub dir: Option<f64>,
    pub az: Option<f64>,
}
/// `stationPin(al, sta, off, { name, id, z })`: a pin on an alignment at a station and offset (positive = right).
/// `point` is `al.pointAt(sta)`.
pub fn station_pin(point: Option<StationPoint>, sta: f64, off: f64, name: &str, id: &str, z: Option<f64>) -> Option<Value> {
    let p = point.filter(|p| p.x.is_finite() && p.y.is_finite())?;
    let dir = p.dir.filter(|d| d.is_finite()).or_else(|| p.az.filter(|a| a.is_finite())).unwrap_or(0.0);
    let (x, y) = (p.x + (dir - PI / 2.0).cos() * off, p.y + (dir - PI / 2.0).sin() * off);
    let alignment = if id.is_empty() { name } else { id };
    let mut r = Map::new();
    r.insert("alignment".into(), json!(alignment));
    r.insert("name".into(), json!(name));
    r.insert("sta".into(), jnum(sta));
    r.insert("off".into(), jnum(off));
    pin_at(x, y, "station", z, Some(&Value::Object(r)))
}

// ---- the list ----
fn comment_list(v: Option<&Value>, now: f64) -> Vec<Value> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(LIMIT_COMMENTS)
                .map(|c| json!({"date": iso(c.get("date"), now), "author": str_of(c.get("author"), 120), "text": str_of(c.get("text"), LIMIT_TEXT)}))
                .filter(|c| !c["text"].as_str().unwrap_or("").is_empty())
                .collect()
        })
        .unwrap_or_default()
}
fn or_default(s: String, d: &str) -> String {
    if s.is_empty() { d.to_string() } else { s }
}
/// `isUuid(s)` (navis/bcf.js): lower-case 8-4-4-4-12 hex.
pub fn is_uuid(s: &str) -> bool {
    crate::js::test(crate::re!("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"), s)
}

/// `cleanIssues(list, units)`: the saved list, cleaned (untrusted: the file). `new_uuid` makes a guid where one is missing
/// or invalid; `now` (ms) stands for a missing date.
pub fn clean_issues(list: &Value, new_uuid: &mut dyn FnMut() -> String, now: f64) -> Vec<Value> {
    let mut seen: std::collections::HashSet<String> = Default::default();
    let mut guids: std::collections::HashSet<String> = Default::default();
    let mut out = Vec::new();
    let items: &[Value] = list.as_array().map_or(&[], Vec::as_slice);
    for r in items.iter().take(LIMIT_ISSUES) {
        let Some(r) = obj(Some(r)) else { continue };
        let id_s = r.get("id").map_or_else(|| "undefined".to_string(), to_js_string);
        if !crate::js::test(crate::re!("^i\\d{1,16}$"), &id_s) || seen.contains(&id_s) {
            continue;
        }
        let g_raw = if truthy(r.get("guid")) { r.get("guid").map(to_js_string).unwrap_or_default() } else { String::new() }.to_lowercase();
        let guid = if is_uuid(&g_raw) { g_raw } else { new_uuid() };
        if guids.contains(&guid) {
            continue;
        }
        seen.insert(id_s.clone());
        guids.insert(guid.clone());
        let status = r.get("status").and_then(Value::as_str).filter(|s| STATES.contains(s)).unwrap_or("open");
        out.push(json!({
            "id": id_s, "guid": guid,
            "title": or_default(str_of(r.get("title"), LIMIT_TITLE), "Issue"),
            "description": str_of(r.get("description"), LIMIT_TEXT),
            "type": or_default(str_of(r.get("type"), 40), "Issue"),
            "status": status, "author": str_of(r.get("author"), 120), "created": iso(r.get("created"), now),
            "comments": comment_list(r.get("comments"), now),
            "pin": clean_pin(r.get("pin")), "view": clean_view(r.get("view")), "from": str_of(r.get("from"), 120),
        }));
    }
    out
}

/// The fields of `makeIssue({ id, title, description, author, pin, view, type, status, now, from })`.
#[derive(Clone, Debug, Default)]
pub struct NewIssue<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub author: &'a str,
    pub pin: Option<&'a Value>,
    pub view: Option<&'a Value>,
    pub type_: Option<&'a str>,
    pub status: Option<&'a str>,
    pub from: &'a str,
}
/// `makeIssue(...)`.
pub fn make_issue(n: &NewIssue, new_uuid: &mut dyn FnMut() -> String, now: f64) -> Value {
    let status = n.status.filter(|s| STATES.contains(s)).unwrap_or("open");
    json!({
        "id": n.id, "guid": new_uuid(),
        "title": or_default(str_s(n.title, LIMIT_TITLE), "Issue"),
        "description": str_s(n.description, LIMIT_TEXT),
        "type": or_default(str_s(n.type_.unwrap_or("Issue"), 40), "Issue"),
        "status": status, "author": str_s(n.author, 120), "created": iso_string(now),
        "comments": [], "pin": clean_pin(n.pin), "view": clean_view(n.view), "from": str_s(n.from, 120),
    })
}

/// `addComment(issue, text, author, now)`: false when the text is empty or the issue has the most comments.
pub fn add_comment(issue: &mut Value, text: &str, author: &str, now: f64) -> bool {
    let s = str_s(text, LIMIT_TEXT);
    let Some(list) = issue.get_mut("comments").and_then(Value::as_array_mut) else { return false };
    if s.is_empty() || list.len() >= LIMIT_COMMENTS {
        return false;
    }
    list.push(json!({"date": iso_string(now), "author": str_s(author, 120), "text": s}));
    true
}
/// `setStatus(issue, status)`: false when it is not a state or already is.
pub fn set_status(issue: &mut Value, status: &str) -> bool {
    if !STATES.contains(&status) || issue.get("status").and_then(Value::as_str) == Some(status) {
        return false;
    }
    issue["status"] = json!(status);
    true
}

// ---- BCF ----
/// `bcfStatus(s)`: the BCF word for a state.
pub fn bcf_status(s: &str) -> &'static str {
    match s {
        "open" => "Open",
        "active" => "Active",
        "resolved" => "Resolved",
        "closed" => "Closed",
        _ => "Open",
    }
}
/// `stateFromBcf(s)`.
pub fn state_from_bcf(s: Option<&Value>) -> &'static str {
    let t = if truthy(s) { s.map(to_js_string).unwrap_or_default() } else { String::new() };
    let t = trim(&t);
    if crate::js::test(crate::re!("^(closed|rejected|duplicate|wontfix)$", i), &t) {
        "closed"
    } else if crate::js::test(crate::re!("^(approved|resolved|done|fixed)$", i), &t) {
        "resolved"
    } else if crate::js::test(crate::re!("^(active|assigned|reviewed|in progress|in_progress)$", i), &t) {
        "active"
    } else {
        "open"
    }
}

/// `refLabels(pin)`: the labels that name what a pin points at.
pub fn ref_labels(pin: &Value) -> Vec<String> {
    let kind = pin.get("kind").map(to_js_string).unwrap_or_else(|| "undefined".into());
    let mut out = vec![format!("cc:pin={kind}")];
    let r = pin.get("ref");
    let get = |k: &str| r.and_then(|r| r.get(k));
    if truthy(get("alignment")) {
        out.push(format!("cc:alignment={}", slice16(&to_js_string(get("alignment").unwrap_or(&Value::Null)), 80)));
    }
    if truthy(get("name")) && get("name") != get("alignment") {
        out.push(format!("cc:name={}", slice16(&to_js_string(get("name").unwrap_or(&Value::Null)), 80)));
    }
    if let Some(v) = fin(get("sta")) {
        out.push(format!("cc:station={}", num_to_string(v)));
    }
    if let Some(v) = fin(get("off")) {
        out.push(format!("cc:offset={}", num_to_string(v)));
    }
    if truthy(get("id")) {
        out.push(format!("cc:id={}", slice16(&to_js_string(get("id").unwrap_or(&Value::Null)), 80)));
    }
    out
}
/// `refFrom(labels)`: `(kind, ref)` read back from the labels.
pub fn ref_from(labels: &[String]) -> (Option<String>, Option<Value>) {
    let get = |k: &str| -> Option<String> {
        let prefix = format!("cc:{k}=");
        labels.iter().find(|l| l.starts_with(&prefix)).map(|l| slice16_from(l, 4 + crate::js::len16(k)))
    };
    let kind = get("pin");
    let mut r = Map::new();
    if let Some(v) = get("alignment").filter(|v| !v.is_empty()) {
        r.insert("alignment".into(), json!(v));
    }
    if let Some(v) = get("name").filter(|v| !v.is_empty()) {
        r.insert("name".into(), json!(v));
    }
    if let Some(v) = get("station") {
        let n = crate::js::str_to_number(&v);
        if n.is_finite() {
            r.insert("sta".into(), jnum(n));
        }
    }
    if let Some(v) = get("offset") {
        let n = crate::js::str_to_number(&v);
        if n.is_finite() {
            r.insert("off".into(), jnum(n));
        }
    }
    if let Some(v) = get("id").filter(|v| !v.is_empty()) {
        r.insert("id".into(), json!(v));
    }
    let kind = kind.filter(|k| PIN_KINDS.contains(&k.as_str()));
    (kind, if r.is_empty() { None } else { Some(Value::Object(r)) })
}
fn slice16_from(s: &str, from: usize) -> String {
    crate::js::slice16_range(s, from as i64, None)
}

/// `toTopics(issues, { units })`: BCF topics (project units to metres; the pin is the viewpoint's line, the view an
/// orthogonal plan camera). Guids of comments and viewpoints come from `new_uuid`.
pub fn to_topics(issues: &[Value], units: &str, new_uuid: &mut dyn FnMut() -> String) -> Vec<Value> {
    let k = m_per(units);
    issues
        .iter()
        .map(|r| {
            let pin = r.get("pin").filter(|p| !p.is_null());
            let mut labels = vec!["CivilCraft".to_string()];
            if let Some(p) = pin {
                labels.extend(ref_labels(p));
            }
            labels.truncate(20);
            let comments: Vec<Value> = r
                .get("comments")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|c| json!({"guid": new_uuid(), "date": c["date"], "author": c["author"], "text": c["text"]})).collect())
                .unwrap_or_default();
            let mut viewpoints: Vec<Value> = Vec::new();
            if let Some(p) = pin {
                let z = fin(p.get("z")).unwrap_or(0.0) * k;
                let view = r.get("view").filter(|v| !v.is_null());
                let (cx, cy, h) = match view {
                    Some(v) => (fin(v.get("cx")).unwrap_or(f64::NAN), fin(v.get("cy")).unwrap_or(f64::NAN), fin(v.get("h")).unwrap_or(f64::NAN)),
                    None => (fin(p.get("x")).unwrap_or(f64::NAN), fin(p.get("y")).unwrap_or(f64::NAN), 60.0 / k),
                };
                viewpoints.push(json!({"guid": new_uuid(), "camera": {"kind": "orthogonal", "pos": [jnum(cx * k), jnum(cy * k), jnum(z + 100.0)], "dir": [0, 0, -1], "up": [0, 1, 0], "scale": jnum(h * k)},
                    "selection": [], "line": [jnum(fin(p.get("x")).unwrap_or(f64::NAN) * k), jnum(fin(p.get("y")).unwrap_or(f64::NAN) * k), jnum(z)]}));
            }
            json!({"guid": r["guid"], "title": r["title"], "status": bcf_status(r["status"].as_str().unwrap_or("")), "type": if truthy(r.get("type")) { r["type"].clone() } else { json!("Issue") },
                "author": r["author"], "created": r["created"], "description": r["description"], "labels": labels, "comments": comments, "viewpoints": viewpoints})
        })
        .collect()
}

/// The result of `fromTopics`.
#[derive(Clone, Debug, PartialEq)]
pub struct FromTopics {
    pub issues: Vec<Value>,
    pub added: usize,
    pub updated: usize,
}
/// `fromTopics(topics, { units, existing, nextId, now })`: same guid = the same issue (status and new comments are taken).
pub fn from_topics(
    topics: &Value,
    units: &str,
    existing: &[Value],
    mut next_id: Option<&mut dyn FnMut(&str) -> String>,
    now: f64,
) -> FromTopics {
    let k = m_per(units);
    let mut out: Vec<Value> = existing.to_vec();
    let mut index: std::collections::HashMap<String, usize> = Default::default();
    for (i, r) in out.iter().enumerate() {
        index.insert(r.get("guid").map(to_js_string).unwrap_or_default(), i);
    }
    let (mut added, mut updated) = (0usize, 0usize);
    for t in topics.as_array().map_or(&[][..], Vec::as_slice) {
        if !t.is_object() {
            continue;
        }
        let guid = t.get("guid").map_or_else(|| "undefined".to_string(), to_js_string);
        if !is_uuid(&guid) {
            continue;
        }
        let vp = t.get("viewpoints").and_then(Value::as_array).and_then(|a| a.first()).filter(|v| !v.is_null());
        let labels: Vec<String> =
            t.get("labels").and_then(Value::as_array).map(|a| a.iter().map(to_js_string).collect()).unwrap_or_default();
        let (kind, ref_) = ref_from(&labels);
        let mut pin: Option<Value> = None;
        let mut view: Option<Value> = None;
        let num = |v: Option<&Value>| v.and_then(Value::as_f64).unwrap_or(f64::NAN);
        if let Some(line) = vp.and_then(|v| v.get("line")).filter(|l| truthy(Some(l))) {
            pin = pin_at(
                num(line.get(0)) / k,
                num(line.get(1)) / k,
                kind.as_deref().unwrap_or("plan"),
                Some(num(line.get(2)) / k).filter(|z| z.is_finite()),
                ref_.as_ref(),
            );
        }
        let cam = vp.and_then(|v| v.get("camera")).filter(|c| truthy(Some(c)));
        if let Some(cam) = cam
            .filter(|c| c.get("kind").and_then(Value::as_str) == Some("orthogonal") && num(c.get("dir").and_then(|d| d.get(2))).abs() > 0.9)
        {
            let scale = cam.get("scale").map_or(0.0, |s| if truthy(Some(s)) { num(Some(s)) } else { 0.0 });
            view = clean_view(Some(
                &json!({"cx": jnum(num(cam["pos"].get(0)) / k), "cy": jnum(num(cam["pos"].get(1)) / k), "h": jnum(scale / k)}),
            ));
        } else if let (None, Some(cam)) = (&pin, cam) {
            pin = pin_at(num(cam["pos"].get(0)) / k, num(cam["pos"].get(1)) / k, "plan", None, None);
        }
        let status = state_from_bcf(t.get("status"));
        let t_comments: &[Value] = t.get("comments").and_then(Value::as_array).map_or(&[], Vec::as_slice);
        if let Some(&hi) = index.get(&guid) {
            let have = &mut out[hi];
            let mut changed = false;
            if have.get("status").and_then(Value::as_str) != Some(status) {
                have["status"] = json!(status);
                changed = true;
            }
            let mut seen: std::collections::HashSet<String> = have
                .get("comments")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|c| format!("{}|{}", to_js_string(&c["text"]), slice16(&to_js_string(&c["date"]), 16))).collect())
                .unwrap_or_default();
            for c in t_comments {
                let key = format!(
                    "{}|{}",
                    c.get("text").map_or_else(|| "undefined".to_string(), to_js_string),
                    slice16(&iso(c.get("date"), now), 16)
                );
                let n_have = have.get("comments").and_then(Value::as_array).map_or(0, Vec::len);
                if !seen.contains(&key) && n_have < LIMIT_COMMENTS {
                    let item = json!({"date": iso(c.get("date"), now), "author": str_of(c.get("author"), 120), "text": str_of(c.get("text"), LIMIT_TEXT)});
                    if let Some(l) = have.get_mut("comments").and_then(Value::as_array_mut) {
                        l.push(item);
                    }
                    seen.insert(key);
                    changed = true;
                }
            }
            if have.get("pin").is_none_or(Value::is_null) && pin.is_some() {
                have["pin"] = pin.clone().unwrap_or(Value::Null);
                changed = true;
            }
            if changed {
                updated += 1;
            }
            continue;
        }
        if out.len() >= LIMIT_ISSUES {
            break;
        }
        let id = match next_id.as_mut() {
            Some(f) => f("i"),
            None => format!("i{}", out.len() + 1),
        };
        let created = if truthy(t.get("created")) { iso(t.get("created"), now) } else { iso_string(now) };
        out.push(json!({"id": id, "guid": t["guid"], "title": or_default(str_of(t.get("title"), LIMIT_TITLE), "Issue"), "description": str_of(t.get("description"), LIMIT_TEXT),
            "type": or_default(str_of(t.get("type"), 40), "Issue"), "status": status, "author": str_of(t.get("author"), 120), "created": created,
            "comments": comment_list(t.get("comments"), now), "pin": pin, "view": view, "from": "bcf"}));
        added += 1;
    }
    FromTopics { issues: out, added, updated }
}

/// `issuesFromProblems(list, { nextId, existing, now, author })`: issues from Problems entries that say where
/// (`where.at = [x, y]`) and are not already an issue (same `from`).
pub fn issues_from_problems(
    list: &Value,
    next_id: &mut dyn FnMut(&str) -> String,
    existing: &[Value],
    now: f64,
    author: &str,
    new_uuid: &mut dyn FnMut() -> String,
) -> Vec<Value> {
    let mut have: std::collections::HashSet<String> =
        existing.iter().filter_map(|r| r.get("from")).filter(|f| truthy(Some(f))).map(to_js_string).collect();
    let mut out = Vec::new();
    for p in list.as_array().map_or(&[][..], Vec::as_slice) {
        let from = format!("problem:{}", str_of(p.get("id"), 100));
        let at = p.get("where").and_then(|w| w.get("at")).filter(|a| truthy(Some(a)));
        let Some(at) = at else { continue };
        let (Some(ax), Some(ay)) = (fin(at.get(0)), fin(at.get(1))) else { continue };
        if have.contains(&from) {
            continue;
        }
        let text_title = or_default(str_of(p.get("text"), LIMIT_TITLE), "Problem");
        let text_desc = str_of(p.get("text"), LIMIT_TEXT);
        let pin = pin_at(ax, ay, "plan", fin(at.get(2)), None);
        let id = next_id("i");
        out.push(make_issue(
            &NewIssue {
                id: &id,
                title: &text_title,
                description: &text_desc,
                author,
                pin: pin.as_ref(),
                view: None,
                type_: Some("Problem"),
                status: None,
                from: &from,
            },
            new_uuid,
            now,
        ));
        have.insert(from);
    }
    out
}

/// `stats(issues)`: counts by state, the total and the issues without a place.
pub fn stats(issues: &[Value]) -> Value {
    let (mut open, mut active, mut resolved, mut closed, mut unplaced) = (0, 0, 0, 0, 0);
    for r in issues {
        match r.get("status").and_then(Value::as_str) {
            Some("open") => open += 1,
            Some("active") => active += 1,
            Some("resolved") => resolved += 1,
            Some("closed") => closed += 1,
            _ => {}
        }
        if r.get("pin").is_none_or(|p| !truthy(Some(p))) {
            unplaced += 1;
        }
    }
    json!({"open": open, "active": active, "resolved": resolved, "closed": closed, "total": issues.len(), "unplaced": unplaced})
}

/// `sceneItems(issues, { mmPerUnit })`: plan items on C-ISSU-OPEN / C-ISSU-DONE: a diamond with the issue's number beside it.
pub fn scene_items(issues: &[Value], mm_per_unit: f64) -> Vec<Value> {
    let u = 1.0 / mm_per_unit;
    let mut items = Vec::new();
    for (i, r) in issues.iter().enumerate() {
        let Some(pin) = r.get("pin").filter(|p| truthy(Some(p))) else { continue };
        let st = r.get("status").and_then(Value::as_str);
        let layer = if st == Some("open") || st == Some("active") { "C-ISSU-OPEN" } else { "C-ISSU-DONE" };
        let s = 2.2 * u;
        let (x, y) = (fin(pin.get("x")).unwrap_or(f64::NAN), fin(pin.get("y")).unwrap_or(f64::NAN));
        items.push(json!({"layer": layer, "kind": "poly", "pts": [{"x": jnum(x), "y": jnum(y - s)}, {"x": jnum(x + s), "y": jnum(y)}, {"x": jnum(x), "y": jnum(y + s)}, {"x": jnum(x - s), "y": jnum(y)}], "closed": true}));
        items.push(json!({"layer": layer, "kind": "text", "x": jnum(x + 3.0 * u), "y": jnum(y + 0.6 * u), "rot": 0, "mm": 2, "align": "left", "text": (i + 1).to_string()}));
    }
    items
}

/// `newUuid()` (navis/bcf.js) from 16 random bytes: version 4, variant 10, lower-case hex.
pub fn uuid_from_bytes(b: [u8; 16]) -> String {
    let mut b = b;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
/// `newUuid()`: a random version-4 UUID (the host's entropy is std's random hasher seed).
pub fn new_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut b = [0u8; 16];
    for chunk in b.chunks_mut(8) {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(crate::js::i64_of(cc_clock::now_ms()).unwrap_or(0) as u64);
        let v = h.finish().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
    uuid_from_bytes(b)
}
