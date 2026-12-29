//! fxl-read.js: a feature code library file (.fxl, XML) read into description keys and line codes (MW.1324). The layout differs between
//! versions, so everything is found by element and attribute NAME, case-blind, and what is not known is left out and listed:
//! feature definitions (`PointFeatureDefinition`, `LineFeatureDefinition`, `PolygonFeatureDefinition`, or `FeatureDefinition Type=..`;
//! Code, Name / Description, Layer as attribute or child element) and control codes (`ControlCodeDefinition Code=.. Action=..`, or the short
//! form `<ControlCodes><Start>B</Start>..`). `readFxl` → keys, lineCodes, skipped; `mergeLibrary` puts them over a project's.
//!
//! The description keys and line codes are the 0.17.0 forms (`layer`, `es`, `existing`, the curve codes `pc` / `pt`), as JSON: `desckeys.rs`
//! still has the 0.5 shape of `cleanDescKeys` / `cleanLineCodes`.

#![allow(clippy::regex_creation_in_loops)] // every pattern is compiled once per call site by the OnceLock in `rx!`

use crate::xml::{El, parse_xml};
use cc_civil::js::{self, slice16, strip_controls, to_js_string, trim};
use serde_json::{Map, Value, json};

/// `FxlError`: `code` is 'xml' (not well-formed; the message says where) | 'notfxl' | 'empty'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxlError {
    pub code: &'static str,
    pub message: String,
}

/// A regular expression compiled once (`regex` crate: none of the patterns here needs more).
macro_rules! rx {
    ($p:expr) => {{
        static R: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
        R.get_or_init(|| regex::Regex::new($p).ok()).as_ref()
    }};
}
fn test(re: Option<&regex::Regex>, s: &str) -> bool {
    re.is_some_and(|r| r.is_match(s))
}

const MAX_TEXT: f64 = 20e6;
const USES: [&str; 3] = ["points", "breakline", "off"];

fn attr(el: &El, names: &[&str]) -> String {
    for n in names {
        for (k, v) in &el.attrs {
            if k.to_lowercase() == *n {
                return trim(v).to_string();
            }
        }
    }
    String::new()
}
/// An attribute, else a child element's text (or its own Name / value attribute).
fn field(el: &El, names: &[&str]) -> String {
    let a = attr(el, names);
    if !a.is_empty() {
        return a;
    }
    for n in names {
        if let Some(c) = el.children.iter().find(|x| x.name.to_lowercase() == *n) {
            let t = trim(&c.text).to_string();
            let v = if t.is_empty() { attr(c, &["name", "value", "code"]) } else { t };
            if !v.is_empty() {
                return v;
            }
        }
    }
    String::new()
}

/// `meaningOf(s)`: what a control code's word says it does: 'pc' | 'pt' | 'begin' | 'end' | 'close' | ''.
pub fn meaning_of(s: &str) -> &'static str {
    let x: String = s.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    if x.is_empty() {
        return "";
    }
    if test(rx!("(start|begin).*(arc|curve)|(arc|curve).*(start|begin)"), &x) {
        return "pc";
    }
    if test(rx!("(end|stop).*(arc|curve)|(arc|curve).*(end|stop)"), &x) {
        return "pt";
    }
    if test(rx!("^(start|begin|startline|beginline|startfigure|beginfigure|startjoin|beginning|startsequence|startjoinsequence)"), &x) {
        return "begin";
    }
    if test(rx!("^(end|stop|endline|stopline|endfigure|endjoin|endsequence|endjoinsequence)"), &x) {
        return "end";
    }
    if test(rx!("^(close|closeline|closefigure|closeshape)"), &x) {
        return "close";
    }
    ""
}

fn walk<'a>(el: &'a El, f: &mut dyn FnMut(&'a El) -> bool) {
    let mut stack = vec![el];
    while let Some(x) = stack.pop() {
        if f(x) {
            for c in x.children.iter().rev() {
                stack.push(c);
            }
        }
    }
}

// ---- the 0.17.0 desckeys.js cleaners (JSON) ----
fn tok(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    };
    slice16(&trim(&strip_controls(&s, "")).to_uppercase(), max)
}
fn ctl_text(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    };
    slice16(trim(&strip_controls(&s, " ")), max)
}
fn no_ws(s: &str) -> String {
    s.chars().filter(|c| !js::is_ws(*c)).collect()
}

/// `cleanDescKeys(list)` (0.17.0: keeps `layer`, `es` and `existing`).
pub fn clean_desc_keys(list: Option<&Value>) -> Vec<Value> {
    let Some(Value::Array(list)) = list else { return Vec::new() };
    let mut out = Vec::new();
    for k in list.iter().take(500) {
        if !(k.is_object() || k.is_array()) {
            continue;
        }
        let code = no_ws(&tok(k.get("code"), 40));
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "*?_.-/#".contains(c)) {
            continue;
        }
        let es = cc_civil::element_styles::clean_name(k.get("es"));
        let layer = ctl_text(k.get("layer"), 80);
        let mut o = Map::new();
        o.insert("code".into(), json!(code));
        o.insert("group".into(), json!(no_ws(&tok(k.get("group"), 40))));
        o.insert("use".into(), json!(k.get("use").and_then(Value::as_str).filter(|u| USES.contains(u)).unwrap_or("")));
        o.insert("label".into(), json!(ctl_text(k.get("label"), 120)));
        if !layer.is_empty() {
            o.insert("layer".into(), json!(layer));
        }
        if !es.is_empty() {
            o.insert("es".into(), json!(es));
        }
        if k.get("existing") == Some(&Value::Bool(true)) {
            o.insert("existing".into(), json!(true));
        }
        out.push(Value::Object(o));
    }
    out
}

fn default_codes(k: &str) -> Vec<String> {
    let d: &[&str] = match k {
        "begin" => &["B", "BEG", "START"],
        "end" => &["E", "END"],
        _ => &["C", "CLO", "CLOSE"],
    };
    d.iter().map(|s| (*s).to_string()).collect()
}
/// `cleanLineCodes(o)` (0.17.0: with the curve codes `pc` and `pt`).
pub fn clean_line_codes(o: Option<&Value>) -> Value {
    let Some(o) = o.filter(|o| o.is_object() || o.is_array()) else {
        return json!({ "on": true, "begin": default_codes("begin"), "end": default_codes("end"), "close": default_codes("close") });
    };
    let list = |v: Option<&Value>, d: &[String]| -> Vec<String> {
        let raw: Vec<String> = match v {
            Some(Value::Array(a)) => a.iter().map(|x| tok(Some(x), 12)).collect(),
            other => {
                let s = match other {
                    None | Some(Value::Null) => String::new(),
                    Some(x) => to_js_string(x),
                };
                s.split(|c: char| js::is_ws(c) || c == ',' || c == ';').map(|x| tok(Some(&Value::String(x.to_string())), 12)).collect()
            }
        };
        let mut a: Vec<String> = Vec::new();
        for x in raw {
            if !x.is_empty() && x.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_.-".contains(c)) && !a.contains(&x) {
                a.push(x);
            }
        }
        if a.is_empty() {
            d.to_vec()
        } else {
            a.truncate(10);
            a
        }
    };
    let begin = list(o.get("begin"), &default_codes("begin"));
    let mut end = list(o.get("end"), &default_codes("end"));
    let mut close = list(o.get("close"), &default_codes("close"));
    end.retain(|x| !begin.contains(x));
    close.retain(|x| !begin.contains(x) && !end.contains(x));
    let mut taken: Vec<String> = begin.iter().chain(end.iter()).chain(close.iter()).cloned().collect();
    let mut r = json!({ "on": o.get("on") != Some(&Value::Bool(false)), "begin": begin, "end": end, "close": close });
    for k in ["pc", "pt"] {
        let a: Vec<String> = list(o.get(k), &[]).into_iter().filter(|x| !taken.contains(x)).collect();
        if !a.is_empty() {
            taken.extend(a.iter().cloned());
            r[k] = json!(a);
        }
    }
    r
}

/// What `readFxl` finds.
#[derive(Clone, Debug)]
pub struct Fxl {
    pub keys: Vec<Value>,
    /// `{ begin?, end?, close?, pc?, pt? }`
    pub line_codes: Value,
    /// `[{ what, why, n? }]`; why: 'nocode' | 'badcode' | 'twice' | 'attributes' | 'symbols' | 'style' | 'control' | 'unknown'
    pub skipped: Vec<Value>,
}

/// `readFxl(text)` → keys, line codes and what was skipped, or the `FxlError`.
pub fn read_fxl(text: &str) -> Result<Fxl, FxlError> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let notfxl = FxlError { code: "notfxl", message: "notfxl".into() };
    let len16 = src.encode_utf16().count() as f64;
    if len16 > MAX_TEXT || !js::trim_start(src).starts_with('<') {
        return Err(notfxl);
    }
    let root = match parse_xml(src, 256) {
        Ok(r) => r,
        Err(e) => return Err(FxlError { code: "xml", message: e.0 }),
    };
    if root.name.eq_ignore_ascii_case("landxml") {
        return Err(notfxl);
    }
    let mut layers: Vec<(String, String)> = Vec::new();
    walk(&root, &mut |x| {
        if test(rx!("(?i)^layer(definition)?$"), &x.name) {
            let id = attr(x, &["id", "code"]);
            let name = {
                let n = attr(x, &["name"]);
                if n.is_empty() { trim(&x.text).to_string() } else { n }
            };
            if !id.is_empty() && !name.is_empty() {
                match layers.iter_mut().find(|(k, _)| *k == id) {
                    Some(slot) => slot.1 = name,
                    None => layers.push((id, name)),
                }
            }
        }
        true
    });
    let mut keys: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut count = [0usize; 3]; // attributes, symbols, style
    let mut unknown: Vec<(String, usize)> = Vec::new();
    let mut lc: Vec<(&'static str, Vec<String>)> = Vec::new();
    let mut found = 0usize;
    let mut control = |code: &str, what: &'static str, skipped: &mut Vec<Value>| {
        let word = trim(code).to_uppercase();
        let ok = !word.is_empty()
            && word.chars().count() <= 12
            && word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_.-".contains(c));
        if what.is_empty() || !ok {
            skipped.push(json!({ "what": if word.is_empty() { code.to_string() } else { word }, "why": "control" }));
            return;
        }
        match lc.iter_mut().find(|(k, _)| *k == what) {
            Some((_, l)) => {
                if !l.contains(&word) {
                    l.push(word);
                }
            }
            None => lc.push((what, vec![word])),
        }
    };
    let tally = |x: &El, count: &mut [usize; 3]| {
        walk(x, &mut |c| {
            if std::ptr::eq(c, x) {
                return true;
            }
            if test(rx!("(?i)attribute"), &c.name) {
                if test(rx!("(?i)definition$|^attribute$"), &c.name) {
                    count[0] += 1;
                    return false;
                }
                return true;
            }
            if test(rx!("(?i)symbol|block"), &c.name) {
                count[1] += 1;
                return false;
            }
            if test(rx!("(?i)linestyle|linetype|colou?r|fill|hatch"), &c.name) {
                count[2] += 1;
                return false;
            }
            true
        });
        let names: Vec<String> = x.attrs.iter().map(|(k, _)| k.to_lowercase()).collect();
        if names.iter().any(|k| test(rx!("symbol|block"), k)) {
            count[1] += 1;
        }
        if names.iter().any(|k| test(rx!("linestyle|linetype|colou?r|fill|hatch"), k)) {
            count[2] += 1;
        }
    };
    let root_ref: &El = &root;
    walk(root_ref, &mut |x| {
        let low = x.name.to_lowercase();
        let feature =
            (rx!("(?i)^(?:(point|line|polyline|polygon|area)feature(?:definition)?|featuredefinition)$")).and_then(|r| r.captures(&x.name));
        if let Some(m) = feature {
            found += 1;
            let first = m.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
            let kind0 = if first.is_empty() { attr(x, &["type", "geometrytype", "featuretype", "kind"]) } else { first }.to_lowercase();
            let kind = if kind0.contains("line") {
                "line"
            } else if kind0.contains("polygon") || kind0.contains("area") {
                "polygon"
            } else if kind0.contains("point") {
                "point"
            } else {
                ""
            };
            let raw = field(x, &["code", "featurecode"]);
            let label = field(x, &["name", "description", "desc"]);
            if raw.is_empty() {
                skipped.push(json!({ "what": if label.is_empty() { x.name.clone() } else { label }, "why": "nocode" }));
                return false;
            }
            if kind.is_empty() {
                skipped.push(json!({ "what": raw, "why": "unknown" }));
                return false;
            }
            let layer_ref = field(x, &["layer", "layername", "layerid"]);
            let layer = layers.iter().find(|(k, _)| *k == layer_ref).map(|(_, v)| v.clone()).filter(|v| !v.is_empty()).unwrap_or(layer_ref);
            let key = clean_desc_keys(Some(&json!([{ "code": raw, "group": raw, "use": if kind == "point" { "points" } else { "breakline" }, "label": label, "layer": layer }]))).into_iter().next();
            let Some(key) = key.filter(|k| k["code"].as_str() == Some(raw.to_uppercase().as_str())) else {
                skipped.push(json!({ "what": raw, "why": "badcode" })); // a space or a sign a key cannot hold
                return false;
            };
            let code = key["code"].as_str().unwrap_or("").to_string();
            if seen.contains(&code) {
                skipped.push(json!({ "what": raw, "why": "twice" }));
                return false;
            }
            seen.push(code);
            keys.push(key);
            tally(x, &mut count);
            return false;
        }
        if test(rx!("(?i)^controlcode(definition)?$"), &x.name) {
            found += 1;
            let code = {
                let c = field(x, &["code", "controlcode", "value"]);
                if c.is_empty() { trim(&x.text).to_string() } else { c }
            };
            let mut what = "";
            for n in ["action", "type", "function", "operation", "controltype", "meaning", "name", "description"] {
                what = meaning_of(&field(x, &[n]));
                if !what.is_empty() {
                    break;
                }
            }
            control(&code, what, &mut skipped);
            return false;
        }
        if low == "controlcodes" {
            // the short form: an element per meaning
            let mut short = false;
            for c in &x.children {
                if !test(rx!("(?i)^controlcode"), &c.name) {
                    short = true;
                    found += 1;
                    let t = trim(&c.text).to_string();
                    let code = if t.is_empty() { attr(c, &["code", "value"]) } else { t };
                    control(&code, meaning_of(&c.name), &mut skipped);
                }
            }
            if short {
                return false;
            }
        }
        if test(rx!("symbol(definition)?s?$|^blocks?$"), &low) && !std::ptr::eq(x, root_ref) {
            count[1] += x.children.len().max(1);
            return false;
        }
        if test(rx!("attributedefinitions?$"), &low) {
            count[0] += x.children.len().max(1);
            return false;
        }
        // an element that is neither a list around features nor a layer: listed, once per name
        if !std::ptr::eq(x, root_ref)
            && x.children.is_empty()
            && !test(rx!("^layer(definition)?$|^(name|description|version|comment|units?)$"), &low)
        {
            match unknown.iter_mut().find(|(k, _)| *k == x.name) {
                Some(slot) => slot.1 += 1,
                None => unknown.push((x.name.clone(), 1)),
            }
        }
        true
    });
    if found == 0 {
        return Err(notfxl);
    }
    if keys.is_empty() && lc.is_empty() {
        return Err(FxlError { code: "empty", message: "empty".into() });
    }
    for (why, n) in ["attributes", "symbols", "style"].iter().zip(count) {
        if n > 0 {
            skipped.push(json!({ "what": "", "why": why, "n": n }));
        }
    }
    for (what, n) in unknown.into_iter().take(20) {
        skipped.push(json!({ "what": what, "why": "unknown", "n": n }));
    }
    let mut lcv = Map::new();
    for (k, v) in lc {
        lcv.insert(k.to_string(), json!(v));
    }
    Ok(Fxl { keys, line_codes: Value::Object(lcv), skipped })
}

fn same(a: &Value, b: &Value) -> bool {
    let s = |v: &Value, k: &str| -> Value { v.get(k).cloned().unwrap_or(Value::Null) };
    let l = |v: &Value| -> Value {
        match v.get("layer") {
            Some(x) if js::truthy(Some(x)) => x.clone(),
            _ => json!(""),
        }
    };
    s(a, "group") == s(b, "group") && s(a, "use") == s(b, "use") && s(a, "label") == s(b, "label") && l(a) == l(b)
}
fn spread(base: &Value, over: &Value) -> Value {
    let mut o = base.as_object().cloned().unwrap_or_default();
    if let Some(m) = over.as_object() {
        for (k, v) in m {
            o.insert(k.clone(), v.clone());
        }
    }
    Value::Object(o)
}

/// What `mergeLibrary` makes.
#[derive(Clone, Debug)]
pub struct Merged {
    pub keys: Vec<Value>,
    pub line_codes: Value,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub kept: Vec<String>,
    pub over: Vec<String>,
}

fn esc_code(code: &str) -> String {
    let mut s = String::new();
    for c in code.chars() {
        match c {
            '*' => s.push_str(".*"),
            '?' => s.push('.'),
            '.' | '+' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\' | '/' | '#' | '-' => {
                s.push('\\');
                s.push(c);
            }
            _ => s.push(c),
        }
    }
    s
}

/// `mergeLibrary(oldKeys, oldLineCodes, lib, { take })`: the library's keys and control codes put over the project's. `take_file`: a key of
/// the same code is replaced (its element style and Existing choice stay: a library holds neither), else it is kept. A new key goes ahead of
/// the first wildcard key that would catch its code (the first match wins). Control codes are added; where the file gives a word another
/// meaning, the file's meaning holds.
pub fn merge_library(old_keys: Option<&Value>, old_line_codes: Option<&Value>, lib: &Fxl, take_file: bool) -> Merged {
    let mut keys = clean_desc_keys(old_keys);
    let (mut added, mut replaced, mut kept, mut over) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for k in &lib.keys {
        let kc = k["code"].as_str().unwrap_or("").to_string();
        if let Some(at) = keys.iter().position(|x| x["code"] == k["code"]) {
            let mut probe = spread(&keys[at], k);
            probe["layer"] =
                if js::truthy(k.get("layer")) { k["layer"].clone() } else { keys[at].get("layer").cloned().unwrap_or(Value::Null) };
            if same(&keys[at], &probe) {
                kept.push(kc);
                continue;
            }
            over.push(kc.clone());
            if take_file {
                keys[at] = spread(&keys[at], k);
                replaced.push(kc);
            } else {
                kept.push(kc);
            }
            continue;
        }
        let wild = keys.iter().position(|x| {
            let xc = x["code"].as_str().unwrap_or("");
            xc.contains(['*', '?']) && regex::Regex::new(&format!("(?i)^{}$", esc_code(xc))).is_ok_and(|r| r.is_match(&kc))
        });
        let nk = spread(k, &json!({ "existing": true }));
        match wild {
            Some(w) => keys.insert(w, nk),
            None => keys.push(nk),
        }
        added.push(kc);
    }
    let old = clean_line_codes(old_line_codes);
    let got = lib.line_codes.clone();
    let names = ["begin", "end", "close", "pc", "pt"];
    let strs = |v: Option<&Value>| -> Vec<String> { js::arr(v).iter().filter_map(|s| s.as_str().map(str::to_string)).collect() };
    let mut words: Vec<String> = Vec::new();
    for n in names {
        for w in strs(got.get(n)) {
            if !words.contains(&w) {
                words.push(w);
            }
        }
    }
    let mut lc = Map::new();
    lc.insert("on".into(), if words.is_empty() { old["on"].clone() } else { json!(true) });
    for n in names {
        let mut list = strs(got.get(n));
        list.extend(strs(old.get(n)).into_iter().filter(|w| !words.contains(w)));
        if !list.is_empty() {
            lc.insert(n.to_string(), json!(list));
        }
    }
    // a list emptied because the file gave its words another meaning stays empty of them
    for n in ["begin", "end", "close"] {
        lc.entry(n.to_string()).or_insert_with(|| json!([]));
    }
    Merged { keys, line_codes: clean_line_codes(Some(&Value::Object(lc))), added, replaced, kept, over }
}
