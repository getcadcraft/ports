//! The small readers a 0.17 assembly file (and a part file) hands to `readAssembly`: what the file says about itself (file-info.js,
//! work-time.js), the Presentation window's choices (pptx-choices.js), the export-on-save setting (export-on-save.js), a kept build
//! order (asm-order-read.js), the Code view's comments (asm-text-notes.js) and an add-on's own data (addon-data.js). Every one reads an
//! untrusted file: what cannot be read is left out, never guessed.

use crate::drawing_dim_store::js_entries;
use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// `DESCRIPTION_MAX`.
pub const DESCRIPTION_MAX: usize = 2000;
/// `PLATES_MAX`.
pub const PLATES_MAX: f64 = 9999.0;
/// `WORKED_MAX` (seconds).
pub const WORKED_MAX: f64 = 360_000_000.0;

/// `cleanWorked(v)`: whole seconds worked, 0 = none.
pub fn clean_worked(v: Option<&Value>) -> f64 {
    jv::int(v).filter(|x| *x >= 1.0 && *x <= WORKED_MAX).unwrap_or(0.0)
}
/// `cleanPlates(v)`.
pub fn clean_plates(v: Option<&Value>) -> f64 {
    jv::int(v).filter(|x| *x >= 1.0 && *x <= PLATES_MAX).unwrap_or(0.0)
}
/// `cleanDescription(v)`: words from the box or a file → as kept ('' = none).
pub fn clean_description(v: Option<&Value>) -> String {
    let Some(s) = v.and_then(Value::as_str) else { return String::new() };
    // \r\n? → \n
    let mut t = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\r' {
            if it.peek() == Some(&'\n') {
                it.next();
            }
            t.push('\n');
        } else {
            t.push(c);
        }
    }
    let t: String = t.chars().filter(|&c| !(matches!(c, '\u{0}'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}'..='\u{9f}'))).collect();
    let t = js::slice16(&t, DESCRIPTION_MAX);
    let t = t.trim_start_matches('\n');
    t.trim_end_matches(js::is_ws).to_string()
}

fn digits(b: &[u8], from: usize, n: usize) -> Option<u32> {
    let s = b.get(from..from + n)?;
    if !s.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(s.iter().fold(0u32, |a, c| a * 10 + u32::from(c - b'0')))
}
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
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
    (y + i64::from(m <= 2), m, d)
}

/// `Date.parse` of the one shape `cleanCreated` lets through: ms since the epoch, or none.
fn parse_stamp(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    // YYYY-MM-DDTHH:MM
    let y = i64::from(digits(b, 0, 4)?);
    if *b.get(4)? != b'-' || *b.get(7)? != b'-' || *b.get(10)? != b'T' || *b.get(13)? != b':' {
        return None;
    }
    let (mo, d, h, mi) =
        (i64::from(digits(b, 5, 2)?), i64::from(digits(b, 8, 2)?), i64::from(digits(b, 11, 2)?), i64::from(digits(b, 14, 2)?));
    let mut at = 16;
    let (mut sec, mut ms) = (0i64, 0i64);
    if b.get(at) == Some(&b':') {
        sec = i64::from(digits(b, at + 1, 2)?);
        at += 3;
        if b.get(at) == Some(&b'.') {
            let f: Vec<u8> = b[at + 1..].iter().copied().take_while(u8::is_ascii_digit).collect();
            if f.is_empty() || f.len() > 6 {
                return None;
            }
            let mut v = 0i64;
            for k in 0..3 {
                v = v * 10 + i64::from(f.get(k).map_or(0, |c| c - b'0'));
            }
            ms = v;
            at += 1 + f.len();
        }
    }
    let off = match b.get(at)? {
        b'Z' if at + 1 == b.len() => 0,
        sign @ (b'+' | b'-') if at + 6 == b.len() && b[at + 3] == b':' => {
            let (oh, om) = (i64::from(digits(b, at + 1, 2)?), i64::from(digits(b, at + 4, 2)?));
            if oh > 23 || om > 59 {
                return None;
            }
            let v = oh * 60 + om;
            if *sign == b'-' { -v } else { v }
        }
        _ => return None,
    };
    // V8 lets a day run past the month's end into the next one (Feb 30 is Mar 2); only 1 to 31 and the months 1 to 12 are read
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || mi > 59 || sec > 59 || h > 24 || (h == 24 && (mi != 0 || sec != 0 || ms != 0)) {
        return None;
    }
    let t = ((days_from_civil(y, mo, d) * 24 + h) * 60 + mi - off) * 60_000 + sec * 1000 + ms;
    if t.abs() > 8_640_000_000_000_000 { None } else { Some(t) }
}
/// `new Date(ms).toISOString()`.
fn iso_of(ms: i64) -> Option<String> {
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let year = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{y:06}")
    };
    Some(format!("{year}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000))
}
/// `utc(ms)` of part-talk.js: `new Date(ms).toISOString().slice(0, 19) + 'Z'`.
pub fn utc_of(ms: f64) -> String {
    let t = ms.trunc() as i64;
    let iso = iso_of(t).unwrap_or_default();
    format!("{}Z", js::slice16(&iso, 19))
}
/// `cleanCreated(v)`: a created time from a file → the same instant as ISO words, or '' when it is not one.
pub fn clean_created(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).and_then(parse_stamp).and_then(iso_of).unwrap_or_default()
}
/// `readInfo(j, doc)`: from a file (untrusted) onto the object being read.
pub fn read_info(j: Option<&Value>, doc: &mut Value) {
    let c = clean_created(j.and_then(|j| j.get("created")));
    let d = clean_description(j.and_then(|j| j.get("description")));
    let w = clean_worked(j.and_then(|j| j.get("workedSeconds")));
    if w != 0.0 {
        jv::set(doc, "workedSeconds", jv::num(w));
    }
    if !c.is_empty() {
        jv::set(doc, "created", c.into());
    }
    if !d.is_empty() {
        jv::set(doc, "description", d.into());
    }
}

/// `cleanDeckChoices(j)`: the Presentation window's choices from a file, or none.
pub fn clean_deck_choices(j: Option<&Value>) -> Option<Value> {
    let j = j.filter(|j| j.is_object())?;
    let flag = |k: &str, d: bool| j.get(k).and_then(Value::as_bool).unwrap_or(d);
    let text = |k: &str, max: usize| j.get(k).and_then(Value::as_str).map_or(String::new(), |s| js::slice16(s, max));
    let views: Vec<Value> = match j.get("views").and_then(Value::as_array) {
        Some(l) => ["front", "top", "right", "iso", "current"]
            .iter()
            .filter(|v| l.iter().any(|x| x.as_str() == Some(v)))
            .map(|v| json!(v))
            .collect(),
        None => ["front", "top", "right", "iso"].iter().map(|v| json!(v)).collect(),
    };
    let plane = match j.get("plane").and_then(Value::as_str) {
        Some(p @ ("top" | "front" | "right")) => p,
        _ => "top",
    };
    let size = jv::int(j.get("size")).filter(|x| (200.0..=1600.0).contains(x)).unwrap_or(1200.0);
    Some(json!({
        "views": views, "section": flag("section", false), "plane": plane, "facts": flag("facts", true), "parameters": flag("parameters", true), "parts": flag("parts", true),
        "shape": if jv::is_str(j.get("shape"), "4:3") { "4:3" } else { "16:9" }, "size": jv::num(size),
        "title": text("title", 200), "subtitle": text("subtitle", 200), "notes": text("notes", 4000)
    }))
}

/// `FORMATS` of export-on-save.js.
pub const EXPORT_FORMATS: [&str; 6] = ["step", "stl", "3mf", "pdf", "dxf", "dwg"];
/// `WHEN`.
pub const EXPORT_WHEN: [&str; 3] = ["save", "status", "released"];
/// `DEFAULT_PATTERN`.
pub const DEFAULT_PATTERN: &str = "{name}";
/// `/\{(name|sheet)\}/.test(s)`.
pub fn pattern_ok(s: &str) -> bool {
    s.contains("{name}") || s.contains("{sheet}")
}
/// `cleanExportOnSave(v)`: the setting from anything (a file): none, or { on, formats, pattern, when?, cutThreads?, threadClearance? }.
pub fn clean_export_on_save(v: Option<&Value>) -> Option<Value> {
    let v = v.filter(|v| v.is_object())?;
    let want: &[Value] = v.get("formats").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let formats: Vec<Value> = EXPORT_FORMATS.iter().filter(|f| want.iter().any(|x| x.as_str() == Some(f))).map(|f| json!(f)).collect();
    let mut pattern = match v.get("pattern").and_then(Value::as_str) {
        Some(p) => {
            let p: String = p.chars().filter(|&c| !(c == '\\' || c == '/' || c <= '\u{1f}')).collect();
            js::slice16(js::trim(&p), 120)
        }
        None => String::new(),
    };
    if pattern.is_empty() || !pattern_ok(&pattern) {
        pattern = DEFAULT_PATTERN.into();
    }
    let mut out = Map::new();
    out.insert("on".into(), Value::Bool(jv::is_true(v.get("on")) && !formats.is_empty()));
    out.insert("formats".into(), Value::Array(formats));
    out.insert("pattern".into(), pattern.into());
    if let Some(w) = v.get("when").and_then(Value::as_str).filter(|w| *w != "save" && EXPORT_WHEN.contains(w)) {
        out.insert("when".into(), w.into());
    }
    if jv::is_true(v.get("cutThreads")) {
        out.insert("cutThreads".into(), true.into());
        if let Some(g) = v.get("threadClearance").and_then(Value::as_f64).filter(|g| (0.0..=5.0).contains(g)) {
            out.insert("threadClearance".into(), jv::num(g));
        }
    }
    Some(Value::Object(out))
}

/// `MAX_STEPS` of asm-order-read.js.
pub const MAX_STEPS: usize = 500;
/// `HOW_CHOICES`.
pub const HOW_CHOICES: [&str; 8] = ["screws", "snap", "thread", "press", "slide", "hinge", "glue", "place"];
fn clean_line(v: Option<&Value>, max: usize) -> String {
    let s: String = js::str_of(v).chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), max)
}
fn clean_note(v: Option<&Value>) -> String {
    let s: String = js::str_of(v).chars().filter(|&c| !(matches!(c, '\u{0}'..='\u{9}' | '\u{b}'..='\u{1f}' | '\u{7f}'))).collect();
    js::slice16(&s, 2000)
}
/// `/^<p>\d{1,9}$/` for one prefix letter.
fn id_with(s: &str, p: u8) -> bool {
    let b = s.as_bytes();
    (2..=10).contains(&b.len()) && b[0] == p && b[1..].iter().all(u8::is_ascii_digit)
}
/// `readOrder(raw, instIds)`: a kept build order from an assembly file, or none.
pub fn read_order(raw: Option<&Value>, inst_ids: &HashSet<String>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    if !jv::is_true(raw.get("edited")) {
        return None;
    }
    let steps_in = raw.get("steps").and_then(Value::as_array)?;
    let mut used: HashSet<String> = HashSet::new();
    let mut take = |list: Option<&Value>| -> Vec<Value> {
        let mut out = Vec::new();
        for id in jv::arr(list).iter().take(5000) {
            if let Some(s) = id.as_str()
                && id_with(s, b'i')
                && inst_ids.contains(s)
                && used.insert(s.to_string())
            {
                out.push(id.clone());
            }
        }
        out
    };
    let mut steps = Vec::new();
    for s in steps_in.iter().take(MAX_STEPS).filter(|s| jv::truthy(Some(s)) && (s.is_object() || s.is_array())) {
        let adds = take(s.get("adds"));
        let fasteners = take(s.get("fasteners"));
        let mut q = Map::new();
        q.insert("adds".into(), Value::Array(adds));
        q.insert("fasteners".into(), Value::Array(fasteners));
        if let Some(sub) = s.get("sub").and_then(Value::as_str).filter(|x| {
            let b = x.as_bytes();
            (2..=10).contains(&b.len()) && b[0].is_ascii_lowercase() && b[1..].iter().all(u8::is_ascii_digit)
        }) {
            q.insert("sub".into(), sub.into());
        }
        if jv::is_true(s.get("loose")) {
            q.insert("loose".into(), true.into());
        }
        if let Some(h) = s.get("how").and_then(Value::as_str).filter(|h| HOW_CHOICES.contains(h)) {
            q.insert("how".into(), h.into());
        }
        let title = clean_line(s.get("title"), 120);
        if !title.is_empty() {
            q.insert("title".into(), title.into());
        }
        let note = clean_note(s.get("note"));
        if !js::trim(&note).is_empty() {
            q.insert("note".into(), note.into());
        }
        let keep = jv::arr(q.get("adds")).len() + jv::arr(q.get("fasteners")).len() > 0;
        if keep {
            steps.push(Value::Object(q));
        }
    }
    if steps.is_empty() { None } else { Some(json!({"edited": true, "steps": steps})) }
}

fn digits_1_9(s: &str) -> bool {
    (1..=9).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
}
fn note_key_ok(k: &str) -> bool {
    if k == "\nend" {
        return true;
    }
    if let Some(r) = k.strip_prefix("ms") {
        return digits_1_9(r);
    }
    if let Some(r) = k.strip_prefix('g') {
        return digits_1_9(r.strip_suffix("/end").unwrap_or(r));
    }
    ["i", "j", "a", "m", "h"].iter().any(|p| k.strip_prefix(p).is_some_and(digits_1_9))
}
fn note_comment(v: Option<&Value>) -> Option<String> {
    let x: String = js::slice16(
        &js::str_of(v).chars().filter(|&c| !(matches!(c, '\u{0}'..='\u{8}' | '\u{a}'..='\u{1f}' | '\u{7f}'))).collect::<String>(),
        2000,
    );
    let t = js::trim(&x);
    if t.is_empty() || t.starts_with('#') { Some(x) } else { None }
}
/// `readAsmCodeNotes(raw)`: the comments of an assembly's Code view, or none.
pub fn read_asm_code_notes(raw: Option<&Value>) -> Option<Value> {
    let o = raw.and_then(Value::as_object)?;
    let mut out = Map::new();
    for (k, v) in js_entries(o).into_iter().take(5000) {
        if !note_key_ok(k) || !jv::truthy(Some(v)) || !(v.is_object() || v.is_array()) {
            continue;
        }
        let lead: Vec<Value> = jv::arr(v.get("lead")).iter().take(500).filter_map(|x| note_comment(Some(x))).map(Value::String).collect();
        let trail =
            v.get("trail").and_then(Value::as_str).and_then(|s| note_comment(Some(&Value::String(s.into())))).filter(|s| !s.is_empty());
        if !lead.is_empty() || trail.is_some() {
            let mut e = Map::new();
            e.insert("lead".into(), Value::Array(lead));
            if let Some(t) = trail {
                e.insert("trail".into(), t.into());
            }
            out.insert(k.clone(), Value::Object(e));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `DATA_LIMITS.addons`.
pub const ADDON_MAX: usize = 20;
/// `DATA_LIMITS.chars`.
pub const ADDON_CHARS: usize = 4_000_000;
fn safe_addon_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=41).contains(&b.len())
        && (b[0].is_ascii_digit() || b[0].is_ascii_lowercase())
        && b[1..].iter().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || *c == b'-')
}
/// `readAddonData(raw)`: the whole slot from an untrusted file → the clean object, or none when nothing in it can be kept.
pub fn read_addon_data(raw: Option<&Value>) -> Option<Value> {
    let o = raw.and_then(Value::as_object)?;
    let mut out = Map::new();
    for (id, value) in js_entries(o).into_iter().take(ADDON_MAX) {
        if !safe_addon_id(id) || !value.is_object() {
            continue;
        }
        if js::len16(&jv::stringify(value)) > ADDON_CHARS {
            continue;
        }
        out.insert(id.clone(), value.clone());
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}
