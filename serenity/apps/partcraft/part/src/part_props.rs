//! part-props.js (0.17.0, 0.14 MW.146): a person's own properties on a part. No geometry depends on it (but a QR code naming
//! one, which has its own file version).
//!
//!   part.props = { fields: [{ id: 'u1', name, kind: 'text' | 'number' | 'yesno' | 'date' | 'pick' | 'formula', choices?: [string], value, stale? }] }
//!
//! Written only when there is a field. Values: text a string ('' empty); number a finite 64-bit number or '' (no unit, no
//! expression); yesno true / false; date 'YYYY-MM-DD' or ''; pick one of `choices` or ''. A pick value whose choice was taken
//! away is kept with `stale: true` until it is changed; without that mark a value that is not a choice is refused. Names are
//! unique without regard to case. A formula's value is a line of words with {codes} (prop_codes.rs). Limits: 100 fields,
//! name 40 characters, text 200, 60 choices of 60 characters.
//!
//! Every change returns the words of the refusal and changes nothing; a part is a JSON value and the changes edit it in place.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::prop_codes::value_text_of;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const KINDS: [&str; 6] = ["text", "number", "yesno", "date", "pick", "formula"];
pub const MAX_FIELDS: usize = 100;
pub const MAX_NAME: usize = 40;
pub const MAX_TEXT: usize = 200;
pub const MAX_CHOICES: usize = 60;
pub const MAX_CHOICE: usize = 60;
pub const TEMPLATE_KIND: &str = "part-property-fields";
/// The three names the editor offers ready-made; they are ordinary text fields.
pub const READY: [&str; 3] = ["number", "description", "revision"];

/// `readyName(key)`: the ready-made name in the app's language.
pub fn ready_name(key: &str) -> String {
    t(&format!("pprops.ready.{key}"), &[])
}
fn english(key: &str) -> Option<&'static str> {
    match key {
        "number" => Some("Part number"),
        "description" => Some("Description"),
        "revision" => Some("Revision"),
        _ => None,
    }
}

fn strip(v: Option<&Value>) -> String {
    js::trim(&js::strip_ctrl_c1(&js::str_of(v))).to_string()
}
fn low(s: &str) -> String {
    js::lower(s)
}
fn bad<T>(key: &str, vars: &[(&str, F)]) -> Result<T, String> {
    Err(t(&format!("pprops.err.{key}"), vars))
}

/// `fieldsOf(part)`.
pub fn fields_of(part: &Value) -> &[Value] {
    jv::arr(part.get("props").and_then(|p| p.get("fields")))
}
/// `fieldById(part, id)`: the field's place and the field.
pub fn field_by_id<'a>(part: &'a Value, id: &str) -> Option<(usize, &'a Value)> {
    fields_of(part).iter().enumerate().find(|(_, f)| f.get("id").and_then(Value::as_str) == Some(id))
}

fn empty_value(kind: &str) -> Value {
    if kind == "yesno" { Value::Bool(false) } else { json!("") }
}

/// `/^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/`.
fn is_number_text(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let s0 = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - s0
    };
    if digits(&mut i) > 0 {
        if b.get(i) == Some(&b'.') {
            i += 1;
            digits(&mut i);
        }
    } else if b.get(i) == Some(&b'.') {
        i += 1;
        if digits(&mut i) == 0 {
            return false;
        }
    } else {
        return false;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == b.len()
}

/// `isDate(s)`: 'YYYY-MM-DD' that is a day of the calendar.
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return false;
    }
    if !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return false;
    }
    let num = |a: usize, z: usize| s.get(a..z).and_then(|x| x.parse::<i64>().ok()).unwrap_or(-1);
    let (y, m, d) = (num(0, 4), num(5, 7), num(8, 10));
    if !(1..=12).contains(&m) || d < 1 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = match m {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    d <= dim
}

fn str_in(v: Option<&Value>, list: &[Value]) -> bool {
    matches!(v, Some(Value::String(s)) if list.iter().any(|c| c.as_str() == Some(s)))
}

/// `cleanValue(field, value)`: a typed value as the field stores it, or the refusal in words. A pick value must be a choice or ''.
fn clean_value(field: &Value, value: &Value) -> Result<Value, String> {
    let kind = field.get("kind").and_then(Value::as_str).unwrap_or("");
    let name = js::str_of(field.get("name"));
    let nm = [("name", F::S(name.clone()))];
    if kind == "yesno" {
        return if value.is_boolean() { Ok(value.clone()) } else { bad("yesno", &nm) };
    }
    if kind == "number" {
        if value.is_null() || value.as_str() == Some("") {
            return Ok(json!(""));
        }
        let n = match value {
            Value::String(s) => {
                let s = js::trim(s);
                if is_number_text(s) { js::str_num(s) } else { f64::NAN }
            }
            Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
            _ => f64::NAN,
        };
        if !n.is_finite() {
            return bad("number", &nm);
        }
        return Ok(jv::num(n));
    }
    let Value::String(raw) = value else { return bad("text", &nm) };
    let s = strip(Some(&json!(raw)));
    if kind == "text" || kind == "formula" {
        if js::len16(&s) > MAX_TEXT {
            return bad("text_long", &[("name", F::S(name)), ("max", F::N(js::f(MAX_TEXT)))]);
        }
        return Ok(json!(s));
    }
    if kind == "date" {
        if !s.is_empty() && !is_date(&s) {
            return bad("date", &nm);
        }
        return Ok(json!(s));
    }
    if !s.is_empty() && !str_in(Some(&json!(s)), jv::arr(field.get("choices"))) {
        return bad("pick", &[("name", F::S(name)), ("value", F::S(js::slice16(&s, MAX_CHOICE)))]);
    }
    Ok(json!(s))
}

fn clean_name(name: Option<&Value>, others: &[&Value]) -> Result<String, String> {
    let n = strip(name);
    if n.is_empty() {
        return bad("name_empty", &[]);
    }
    if js::len16(&n) > MAX_NAME {
        return bad("name_long", &[("max", F::N(js::f(MAX_NAME)))]);
    }
    if others.iter().any(|f| low(&js::str_of(f.get("name"))) == low(&n)) {
        return bad("name_twice", &[("name", F::S(n))]);
    }
    Ok(n)
}

/// `cleanChoices(list, name)`: choices from a list (blank ones dropped), or the refusal.
pub fn clean_choices(list: &Value, name: &str) -> Result<Vec<String>, String> {
    let nm = [("name", F::S(name.to_string()))];
    let Value::Array(items) = list else { return bad("choices", &nm) };
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in items {
        let Value::String(_) = c else { return bad("choices", &nm) };
        let s = strip(Some(c));
        if s.is_empty() {
            continue;
        }
        if js::len16(&s) > MAX_CHOICE {
            return bad("choice_long", &[("name", F::S(name.to_string())), ("max", F::N(js::f(MAX_CHOICE)))]);
        }
        if seen.contains(&low(&s)) {
            return bad("choice_twice", &[("name", F::S(name.to_string())), ("value", F::S(s))]);
        }
        seen.insert(low(&s));
        out.push(s);
    }
    if out.len() > MAX_CHOICES {
        return bad("choices_many", &[("name", F::S(name.to_string())), ("max", F::N(js::f(MAX_CHOICES)))]);
    }
    Ok(out)
}

fn given_id(id: Option<&Value>) -> Option<&str> {
    let s = id?.as_str()?;
    let rest = s.strip_prefix('u')?;
    let ok = !rest.is_empty() && rest.len() <= 6 && rest.bytes().all(|c| c.is_ascii_digit()) && !rest.starts_with('0');
    ok.then_some(s)
}

/// `readProps(raw)`: part.props of an untrusted file or script → a clean copy, none when there is no field, or the refusal in words.
pub fn read_props(raw: Option<&Value>) -> Result<Option<Value>, String> {
    let raw = match raw {
        None | Some(Value::Null) => return Ok(None),
        Some(r) => r,
    };
    let Some(list) = raw.get("fields").and_then(Value::as_array) else { return bad("shape", &[]) };
    if list.len() > MAX_FIELDS {
        return bad("many", &[("max", F::N(js::f(MAX_FIELDS)))]);
    }
    let mut fields: Vec<Value> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    let given: HashSet<&str> = list.iter().filter_map(|f| given_id(f.get("id"))).collect();
    let mut next = 1usize;
    for r in list {
        if !(r.is_object() || r.is_array()) {
            return bad("shape", &[]);
        }
        let refs: Vec<&Value> = fields.iter().collect();
        let name = clean_name(r.get("name"), &refs)?;
        let kind = match r.get("kind") {
            Some(Value::String(k)) if KINDS.contains(&k.as_str()) => k.clone(),
            _ => return bad("kind", &[("name", F::S(name))]),
        };
        let rid = r.get("id").and_then(Value::as_str);
        let id = match rid {
            Some(i) if given.contains(i) && !ids.contains(i) => i.to_string(),
            _ => {
                while given.contains(format!("u{next}").as_str()) || ids.contains(&format!("u{next}")) {
                    next += 1;
                }
                format!("u{next}")
            }
        };
        ids.insert(id.clone());
        let mut f = Map::new();
        f.insert("id".into(), json!(id));
        f.insert("name".into(), json!(name));
        f.insert("kind".into(), json!(kind));
        if kind == "pick" {
            let ch = match r.get("choices") {
                None | Some(Value::Null) => json!([]),
                Some(c) => c.clone(),
            };
            f.insert("choices".into(), json!(clean_choices(&ch, &name)?));
        }
        let v = r.get("value").cloned().unwrap_or_else(|| empty_value(&kind));
        let fv = Value::Object(f.clone());
        if kind == "pick" && r.get("stale") == Some(&Value::Bool(true)) && v.is_string() {
            let val = js::slice16(&strip(Some(&v)), MAX_CHOICE);
            let offered = str_in(Some(&json!(val)), jv::arr(fv.get("choices")));
            f.insert("value".into(), json!(val));
            if !val.is_empty() && !offered {
                f.insert("stale".into(), json!(true));
            }
        } else {
            f.insert("value".into(), clean_value(&fv, &v)?);
        }
        fields.push(Value::Object(f));
    }
    Ok(if fields.is_empty() { None } else { Some(json!({ "fields": fields })) })
}

// ---------------------------------------------------------------------------------------------- changes

fn fields_vec(part: &Value) -> Vec<Value> {
    fields_of(part).to_vec()
}
fn need(part: &Value, id: &str) -> Result<usize, String> {
    match field_by_id(part, id) {
        Some((i, _)) => Ok(i),
        None => bad("gone", &[]),
    }
}
fn field_mut<'a>(part: &'a mut Value, i: usize) -> Option<&'a mut Value> {
    part.get_mut("props")?.get_mut("fields")?.as_array_mut()?.get_mut(i)
}
fn is_kind(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(k)) if KINDS.contains(&k.as_str()))
}

/// `addField(part, { name, kind = 'text', choices = [] })`: the new field.
pub fn add_field(part: &mut Value, spec: &Value) -> Result<Value, String> {
    let list = fields_vec(part);
    if list.len() >= MAX_FIELDS {
        return bad("many", &[("max", F::N(js::f(MAX_FIELDS)))]);
    }
    let refs: Vec<&Value> = list.iter().collect();
    let n = clean_name(spec.get("name"), &refs)?;
    let kind_v = spec.get("kind").cloned().unwrap_or_else(|| json!("text"));
    if !is_kind(Some(&kind_v)) {
        return bad("kind", &[("name", F::S(n))]);
    }
    let kind = kind_v.as_str().unwrap_or("text").to_string();
    let mut i = 1usize;
    while list.iter().any(|f| f.get("id").and_then(Value::as_str) == Some(&format!("u{i}"))) {
        i += 1;
    }
    let mut f = Map::new();
    f.insert("id".into(), json!(format!("u{i}")));
    f.insert("name".into(), json!(n));
    f.insert("kind".into(), json!(kind));
    if kind == "pick" {
        let ch = spec.get("choices").cloned().unwrap_or_else(|| json!([]));
        f.insert("choices".into(), json!(clean_choices(&ch, &n)?));
    }
    f.insert("value".into(), empty_value(&kind));
    let f = Value::Object(f);
    let mut all = list;
    all.push(f.clone());
    jv::set(part, "props", json!({ "fields": all }));
    Ok(f)
}

/// `setValue(part, id, value)`.
pub fn set_value(part: &mut Value, id: &str, value: &Value) -> Result<Value, String> {
    let i = need(part, id)?;
    let f = fields_of(part).get(i).cloned().unwrap_or(Value::Null);
    if jv::truthy(f.get("stale")) && f.get("value") == Some(value) && value.is_string() {
        return Ok(f);
    }
    let v = clean_value(&f, value)?;
    if let Some(m) = field_mut(part, i) {
        jv::set(m, "value", v);
        if let Some(o) = m.as_object_mut() {
            o.remove("stale");
        }
        return Ok(m.clone());
    }
    Ok(f)
}

/// `renameField(part, id, name)`.
pub fn rename_field(part: &mut Value, id: &str, name: &Value) -> Result<Value, String> {
    let i = need(part, id)?;
    let list = fields_vec(part);
    let others: Vec<&Value> = list.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, f)| f).collect();
    let n = clean_name(Some(name), &others)?;
    match field_mut(part, i) {
        Some(m) => {
            jv::set(m, "name", json!(n));
            Ok(m.clone())
        }
        None => Ok(Value::Null),
    }
}

/// `setKind(part, id, kind)`: a new kind keeps a value that fits it; otherwise the value is cleared. A value turned into a
/// pick list is kept as "no longer offered".
pub fn set_kind(part: &mut Value, id: &str, kind: &Value) -> Result<Value, String> {
    let i = need(part, id)?;
    let f = fields_of(part).get(i).cloned().unwrap_or(Value::Null);
    if !is_kind(Some(kind)) {
        return bad("kind", &[("name", F::S(js::str_of(f.get("name"))))]);
    }
    let kind = kind.as_str().unwrap_or("text");
    if f.get("kind").and_then(Value::as_str) == Some(kind) {
        return Ok(f);
    }
    let was = if f.get("kind").and_then(Value::as_str) == Some("yesno") { String::new() } else { js::string_of(f.get("value")) };
    let mut g = f.clone();
    if let Some(o) = g.as_object_mut() {
        o.remove("stale");
        o.remove("choices");
    }
    jv::set(&mut g, "kind", json!(kind));
    if kind == "pick" {
        jv::set(&mut g, "choices", json!([]));
        let v = js::slice16(&was, MAX_CHOICE);
        let stale = !v.is_empty();
        jv::set(&mut g, "value", json!(v));
        if stale {
            jv::set(&mut g, "stale", json!(true));
        }
    } else {
        let v = if kind == "yesno" { Value::Bool(false) } else { clean_value(&g, &json!(was)).unwrap_or_else(|_| empty_value(kind)) };
        jv::set(&mut g, "value", v);
    }
    if let Some(m) = field_mut(part, i) {
        *m = g.clone();
    }
    Ok(g)
}

/// `setChoices(part, id, list)`.
pub fn set_choices(part: &mut Value, id: &str, list: &Value) -> Result<Value, String> {
    let i = need(part, id)?;
    let f = fields_of(part).get(i).cloned().unwrap_or(Value::Null);
    let name = js::str_of(f.get("name"));
    if f.get("kind").and_then(Value::as_str) != Some("pick") {
        return bad("kind", &[("name", F::S(name))]);
    }
    let choices = clean_choices(list, &name)?;
    let mut g = f.clone();
    let stale = jv::truthy(f.get("value")) && !choices.iter().any(|c| Some(c.as_str()) == f.get("value").and_then(Value::as_str));
    jv::set(&mut g, "choices", json!(choices));
    if stale {
        jv::set(&mut g, "stale", json!(true));
    } else if let Some(o) = g.as_object_mut() {
        o.remove("stale");
    }
    if let Some(m) = field_mut(part, i) {
        *m = g.clone();
    }
    Ok(g)
}

/// `moveField(part, id, delta)`.
pub fn move_field(part: &mut Value, id: &str, delta: i64) -> bool {
    let mut list = fields_vec(part);
    let Some(i) = list.iter().position(|f| f.get("id").and_then(Value::as_str) == Some(id)) else { return false };
    let j = js::i64_of(js::f(i)) + delta;
    if j < 0 || j >= js::i64_of(js::f(list.len())) {
        return false;
    }
    list.swap(i, js::usize_of(j));
    jv::set(part, "props", json!({ "fields": list }));
    true
}

/// `removeField(part, id)`.
pub fn remove_field(part: &mut Value, id: &str) -> bool {
    let list = fields_vec(part);
    let rest: Vec<Value> = list.iter().filter(|f| f.get("id").and_then(Value::as_str) != Some(id)).cloned().collect();
    if rest.len() == list.len() {
        return false;
    }
    if rest.is_empty() {
        if let Some(o) = part.as_object_mut() {
            o.remove("props");
        }
    } else {
        jv::set(part, "props", json!({ "fields": rest }));
    }
    true
}

// ---------------------------------------------------------------------------------------------- a field set as a file

/// `JSON.stringify(v, null, 1)` of the values this file writes.
fn pretty(v: &Value, depth: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n);
    match v {
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) => {
            out.push_str("[\n");
            for (k, x) in a.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                pretty(x, depth + 1, out);
                out.push_str(if k + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push(']');
        }
        Value::Object(o) if o.is_empty() => out.push_str("{}"),
        Value::Object(o) => {
            out.push_str("{\n");
            let n = o.len();
            for (k, (key, x)) in o.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                out.push_str(&json!(key).to_string());
                out.push_str(": ");
                pretty(x, depth + 1, out);
                out.push_str(if k + 1 < n { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// `propsTemplate(props)`: the field names, kinds and choices as a file's text; never values.
pub fn props_template(props: Option<&Value>) -> String {
    let fields: Vec<Value> = jv::arr(props.and_then(|p| p.get("fields")))
        .iter()
        .map(|f| {
            let mut o = Map::new();
            o.insert("name".into(), f.get("name").cloned().unwrap_or(Value::Null));
            o.insert("kind".into(), f.get("kind").cloned().unwrap_or(Value::Null));
            if f.get("kind").and_then(Value::as_str) == Some("pick") {
                o.insert("choices".into(), Value::Array(jv::arr(f.get("choices")).to_vec()));
            }
            Value::Object(o)
        })
        .collect();
    let mut out = String::new();
    pretty(&json!({ "cadcraft": TEMPLATE_KIND, "v": 1, "fields": fields }), 0, &mut out);
    out.push('\n');
    out
}

/// `readTemplate(text)`: the fields of a template file (values and ids in the file are never read), or the refusal.
pub fn read_template(text: &str) -> Result<Vec<Value>, String> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(j) = serde_json::from_str::<Value>(body) else { return bad("template", &[]) };
    let list = match (j.get("cadcraft").and_then(Value::as_str), j.get("fields")) {
        (Some(TEMPLATE_KIND), Some(Value::Array(l))) => l,
        _ => return bad("template", &[]),
    };
    if j.get("v").and_then(Value::as_f64) != Some(1.0) {
        return bad("template_newer", &[]);
    }
    let mapped: Vec<Value> = list
        .iter()
        .map(|f| {
            if f.is_object() || f.is_array() {
                let mut o = Map::new();
                for k in ["name", "kind", "choices"] {
                    if let Some(x) = f.get(k) {
                        o.insert(k.to_string(), x.clone());
                    }
                }
                Value::Object(o)
            } else {
                f.clone()
            }
        })
        .collect();
    Ok(read_props(Some(&json!({ "fields": mapped })))?.and_then(|p| p.get("fields").and_then(Value::as_array).cloned()).unwrap_or_default())
}

/// `loadTemplate(part, fields)`: put a field set into a part. Missing fields are added; a field with the same name and kind
/// keeps its value (a pick list takes the file's choices); a field with the same name and another kind is left as it is.
/// Nothing is removed. → `{ added, kept, mismatched, full, changed }`.
pub fn load_template(part: &mut Value, fields: &[Value]) -> Result<Value, String> {
    let before = part.get("props").filter(|p| jv::truthy(Some(p))).map_or_else(|| "null".to_string(), Value::to_string);
    let (mut added, mut kept, mut mismatched, mut full): (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>) =
        (vec![], vec![], vec![], vec![]);
    for w in fields {
        let wname = low(&js::str_of(w.get("name")));
        let have = fields_of(part).iter().find(|f| low(&js::str_of(f.get("name"))) == wname).cloned();
        match have {
            None => {
                if fields_of(part).len() >= MAX_FIELDS {
                    full.push(w.get("name").cloned().unwrap_or(Value::Null));
                    continue;
                }
                add_field(part, w)?;
                added.push(w.get("name").cloned().unwrap_or(Value::Null));
            }
            Some(h) if h.get("kind") != w.get("kind") => mismatched.push(h.get("name").cloned().unwrap_or(Value::Null)),
            Some(h) => {
                if w.get("kind").and_then(Value::as_str) == Some("pick") {
                    set_choices(part, h.get("id").and_then(Value::as_str).unwrap_or(""), w.get("choices").unwrap_or(&Value::Null))?;
                }
                kept.push(h.get("name").cloned().unwrap_or(Value::Null));
            }
        }
    }
    let after = part.get("props").filter(|p| jv::truthy(Some(p))).map_or_else(|| "null".to_string(), Value::to_string);
    Ok(json!({ "added": added, "kept": kept, "mismatched": mismatched, "full": full, "changed": before != after }))
}

// ---------------------------------------------------------------------------------------------- reading for lists

/// `valueText(f)`: a field's value as words in a list or a CSV. A worked-out one needs its part: [`value_text_of`].
pub fn value_text(f: &Value) -> String {
    if f.get("kind").and_then(Value::as_str) == Some("yesno") {
        t(if jv::truthy(f.get("value")) { "pprops.yes" } else { "pprops.no" }, &[])
    } else {
        js::string_of(f.get("value"))
    }
}

/// `standardText(part, key)`: the part's own "Part number", "Description" or "Revision" ('number' | 'description' |
/// 'revision', MW.1549), by the English name or the name in the app's language. An unknown key is a TypeError in the JS; here "".
pub fn standard_text(part: &Value, key: &str) -> String {
    let Some(en) = english(key) else { return String::new() };
    let names = [low(en), low(&ready_name(key))];
    match fields_of(part)
        .iter()
        .position(|x| x.get("kind").and_then(Value::as_str) != Some("yesno") && names.contains(&low(&js::str_of(x.get("name")))))
    {
        Some(i) => value_text_of(part, i),
        None => String::new(),
    }
}
