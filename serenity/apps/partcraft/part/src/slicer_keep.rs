//! slicer-keep.js (0.17.0) — MW.1359: the settings a slicer left in a 3MF, kept with the part and written back.
//!
//!   `is_kept_name` · `clean_kept(raw)` → `{ from, files: [{ name, text }], touched? }` or None (untrusted)
//!   `rows_of(kept)` → the read-only list · `count_of(kept)`
//!   `merge_ini` / `merge_json`: their text stays byte for byte; a key of ours replaces theirs only when `wins(key)`; keys they
//!   do not have are added at the end · `set_ini` / `set_json`: these keys, always
//!   `merge_parts(ours, kept, ..)` → the parts to write and the files dropped
//!
//! The JS matches XML with regular expressions; the crate has no regex engine, so each pattern is a hand-written scanner with the same
//! lazy/greedy order (and the same `\s`, `\w` and `\b`). One difference: a JSON key written with a lone-surrogate escape makes the
//! Rust refuse that file (the JS keeps it).

use crate::{js, jv};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const FILE_MAX: usize = 2 * 1024 * 1024;
pub const ALL_MAX: usize = 8 * 1024 * 1024;
pub const INI: &str = "Metadata/Slic3r_PE.config";
pub const JSONC: &str = "Metadata/project_settings.config";
pub const OBJ_ORCA: &str = "Metadata/model_settings.config";
pub const OBJ_PRUSA: &str = "Metadata/Slic3r_PE_model.config";

/// JS `\s`.
fn sp(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}
/// JS `\w`.
fn wd(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn ctl(c: char) -> bool {
    (c as u32) < 0x20
}

/// `isKeptName(n)`.
pub fn is_kept_name(n: &str) -> bool {
    if js::len16(n) > 200 {
        return false;
    }
    let Some(rest) = n.strip_prefix("Metadata/") else { return false };
    if rest.is_empty() || rest.chars().any(|c| ctl(c) || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) || n.contains("..") {
        return false;
    }
    if n == "Metadata/cc-print.ini" || n == "Metadata/cc-process.json" {
        return false;
    }
    let low = n.to_ascii_lowercase();
    const EXT: [&str; 14] = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".svg", ".svgz", ".gcode", ".md5", ".stl", ".3mf", ".model", "", ""];
    !(EXT.iter().take(12).any(|e| low.ends_with(e)) || low.contains("thumbnail"))
}

fn layer() -> Vec<&'static str> {
    vec!["layer_height", "first_layer_height", "initial_layer_print_height"]
}
fn walls() -> Vec<&'static str> {
    vec!["perimeters", "wall_loops"]
}
fn top() -> Vec<&'static str> {
    vec!["top_solid_layers", "top_shell_layers"]
}
fn bot() -> Vec<&'static str> {
    vec!["bottom_solid_layers", "bottom_shell_layers"]
}
fn speed() -> Vec<&'static str> {
    vec!["perimeter_speed", "external_perimeter_speed", "infill_speed", "inner_wall_speed", "outer_wall_speed", "sparse_infill_speed"]
}
fn temp() -> Vec<&'static str> {
    vec!["temperature", "first_layer_temperature", "nozzle_temperature", "nozzle_temperature_initial_layer"]
}
fn bed() -> Vec<&'static str> {
    vec!["bed_temperature", "first_layer_bed_temperature", "hot_plate_temp", "hot_plate_temp_initial_layer"]
}
fn fan() -> Vec<&'static str> {
    vec!["max_fan_speed", "min_fan_speed", "fan_max_speed", "fan_min_speed"]
}
/// The panel's setting → the file keys it decides (`FIELD_KEYS`); None for a name that is not a setting.
pub fn field_keys(name: &str) -> Option<Vec<&'static str>> {
    let cat = |parts: &[Vec<&'static str>]| parts.iter().flatten().copied().collect::<Vec<_>>();
    Some(match name {
        "layer" => layer(),
        "quality" => cat(&[layer(), walls(), top(), bot(), speed(), vec!["first_layer_speed", "initial_layer_speed"]]),
        "walls" => walls(),
        "top" => top(),
        "bottom" => bot(),
        "infill" => vec!["fill_density", "sparse_infill_density"],
        "supports" => vec!["support_material", "support_material_auto", "enable_support"],
        "supportStyle" => vec!["support_material_style", "support_type", "support_style"],
        "skirt" => vec!["skirts", "skirt_loops"],
        "brim" => vec!["brim_width", "brim_type", "skirts", "skirt_loops"],
        "bridges" | "pauses" => vec![],
        "seam" => vec!["seam_position"],
        "nozzle_temp" => temp(),
        "bed_temp" => bed(),
        "fan" => fan(),
        "material" => cat(&[temp(), bed(), fan(), vec!["retract_length", "retraction_length"]]),
        "retract" => vec!["retract_length", "retraction_length"],
        "speed" => speed(),
        "outerSpeed" => vec!["external_perimeter_speed", "outer_wall_speed"],
        "infillSpeed" => vec!["infill_speed", "sparse_infill_speed"],
        "firstSpeed" => vec!["first_layer_speed", "initial_layer_speed"],
        "travel" => vec!["travel_speed"],
        "retractSpeed" => vec!["retract_speed", "retraction_speed"],
        "zhop" => vec!["retract_lift", "z_hop"],
        "lineWidth" => vec!["extrusion_width", "line_width"],
        "infillAngle" => vec!["fill_angle"],
        "printer" => vec![
            "bed_shape",
            "max_print_height",
            "printable_area",
            "printable_height",
            "nozzle_diameter",
            "start_gcode",
            "end_gcode",
            "machine_start_gcode",
            "machine_end_gcode",
        ],
        "nozzle" => vec!["nozzle_diameter"],
        "start" => vec!["start_gcode", "machine_start_gcode"],
        "end" => vec!["end_gcode", "machine_end_gcode"],
        "pauseGcode" => vec!["pause_print_gcode", "machine_pause_gcode"],
        "vase" => vec!["spiral_vase", "spiral_mode"],
        _ => return None,
    })
}

/// `cleanKept(raw)`.
pub fn clean_kept(raw: &Value) -> Option<Value> {
    let files_raw = raw.get("files").and_then(Value::as_array)?;
    let mut files: Vec<Value> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut total = 0usize;
    for f in files_raw.iter().take(200) {
        let name = f.get("name").and_then(Value::as_str);
        let text = f.get("text").and_then(Value::as_str);
        let (Some(name), Some(text)) = (name, text) else { continue };
        if !is_kept_name(name) || js::len16(text) > FILE_MAX || names.iter().any(|n| n == name) {
            continue;
        }
        let l = js::len16(text);
        if total + l > ALL_MAX {
            break;
        }
        total += l;
        names.push(name.to_string());
        files.push(json!({"name": name, "text": text}));
    }
    if files.is_empty() {
        return None;
    }
    let mut touched: Vec<String> = Vec::new();
    if let Some(a) = raw.get("touched").and_then(Value::as_array) {
        for k in a {
            if let Some(k) = k.as_str() {
                if field_keys(k).is_some() && !touched.iter().any(|t| t == k) {
                    touched.push(k.to_string());
                }
            }
        }
    }
    let from: String = js::str_of(raw.get("from").filter(|v| !v.is_null())).chars().map(|c| if ctl(c) { ' ' } else { c }).collect();
    let mut out = json!({"from": js::slice16(&from, 200), "files": files});
    if !touched.is_empty() {
        jv::set(&mut out, "touched", json!(touched));
    }
    Some(out)
}

/// `cleanLines(raw)`: `[[name, value]]`.
pub fn clean_lines(raw: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(a) = raw.as_array() else { return out };
    for x in a.iter().take(200) {
        let Some(x) = x.as_array() else { continue };
        let pick = |i: usize| x.get(i).filter(|v| !v.is_null()).map(|v| js::str_of(Some(v))).unwrap_or_default();
        let name = js::slice16(js::trim(&pick(0)), 80);
        let value_raw: String = pick(1).chars().map(|c| if ctl(c) { ' ' } else { c }).collect();
        let value = js::slice16(js::trim(&value_raw), 500);
        let mut cs = name.chars();
        let ok = cs.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && cs.all(|c| wd(c) || c == '.' || c == '-');
        if ok && !out.iter().any(|o| o.0 == name) {
            out.push((name, value));
        }
        if out.len() == 100 {
            break;
        }
    }
    out
}

// ---- the ini form: "; key = value" or "key = value" lines

/// `INI_LINE`: `(prefix, key, equals, value, cr)` of a line, or None.
fn ini_line(l: &str) -> Option<(String, String, String, String, String)> {
    let c: Vec<char> = l.chars().collect();
    let mut i = 0;
    while i < c.len() && sp(c[i]) {
        i += 1;
    }
    if i < c.len() && c[i] == ';' {
        i += 1;
    }
    while i < c.len() && sp(c[i]) {
        i += 1;
    }
    let k0 = i;
    if !(i < c.len() && (c[i].is_ascii_alphabetic() || c[i] == '_')) {
        return None;
    }
    while i < c.len() && (wd(c[i]) || c[i] == '.' || c[i] == '-') {
        i += 1;
    }
    let k1 = i;
    while i < c.len() && sp(c[i]) {
        i += 1;
    }
    if !(i < c.len() && c[i] == '=') {
        return None;
    }
    i += 1;
    while i < c.len() && sp(c[i]) {
        i += 1;
    }
    let v0 = i;
    let rest: String = c[v0..].iter().collect();
    let (val, cr) = match rest.strip_suffix('\r') {
        Some(v) => (v.to_string(), "\r".to_string()),
        None => (rest.clone(), String::new()),
    };
    if val.chars().any(|ch| matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}')) {
        return None;
    }
    let g = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    // the equals group is `\s*=\s*` (the value's leading space is part of it)
    let eq_from = k1;
    Some((g(0, k0), g(k0, k1), g(eq_from, v0), val, cr))
}

/// The pairs of an ini text, in order of first appearance (a later line of the same key replaces the value).
fn ini_pairs(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.split('\n') {
        if let Some((_, k, _, v, _)) = ini_line(l) {
            match out.iter_mut().find(|p| p.0 == k) {
                Some(p) => p.1 = v,
                None => out.push((k, v)),
            }
        }
    }
    out
}

/// A value to write: its text, and whether the JS value is a string (a number is never `===` the file's text).
type Pair = (String, String, bool);

fn ini_put(text: &str, pairs: &[Pair], over: &dyn Fn(&str) -> bool) -> String {
    let mut left: Vec<Pair> = Vec::new();
    for p in pairs {
        match left.iter_mut().find(|q| q.0 == p.0) {
            Some(q) => *q = p.clone(),
            None => left.push(p.clone()),
        }
    }
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            let Some((a, k, eq, v0, cr)) = ini_line(l) else { return l.to_string() };
            let Some(at) = left.iter().position(|p| p.0 == k) else { return l.to_string() };
            let (_, v, is_str) = left.remove(at);
            if over(&k) && !(is_str && v0 == v) { format!("{a}{k}{eq}{v}{cr}") } else { l.to_string() }
        })
        .collect();
    if !left.is_empty() {
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        for (k, v, _) in &left {
            lines.push(format!("; {k} = {v}"));
        }
        lines.push(String::new());
    }
    lines.join("\n")
}

fn strs(p: Vec<(String, String)>) -> Vec<Pair> {
    p.into_iter().map(|(k, v)| (k, v, true)).collect()
}
/// `mergeIni(theirs, ours, wins)`.
pub fn merge_ini(theirs: &str, ours: &str, wins: &dyn Fn(&str) -> bool) -> String {
    ini_put(theirs, &strs(ini_pairs(ours)), wins)
}
/// `setIni(text, pairs)`: these keys, always. A value that is not a string is written as the JS writes it.
pub fn set_ini(text: &str, pairs: &Value) -> String {
    let list: Vec<Pair> =
        pairs.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), js::str_of(Some(v)), v.is_string())).collect()).unwrap_or_default();
    ini_put(text, &list, &|_| true)
}

// ---- the JSON form: one flat object; only the values that change are replaced, in place

type JResult<T> = Result<T, ()>;

fn skip_string(s: &[char], i: usize) -> JResult<usize> {
    let mut i = i + 1;
    while i < s.len() {
        if s[i] == '\\' {
            i += 1;
        } else if s[i] == '"' {
            return Ok(i + 1);
        }
        i += 1;
    }
    Err(())
}

/// A top-level member of a JSON object: the key and the span of its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub key: String,
    pub from: usize,
    pub to: usize,
}

/// `jsonSpans(s)`: the top-level members of a JSON object (spans in characters of `s`), and where the closing brace is.
#[allow(clippy::result_unit_err)] // the JS answers null: there is nothing more to say
pub fn json_spans(text: &str) -> Result<(Vec<Member>, usize), ()> {
    let s: Vec<char> = text.chars().collect();
    spans_of(&s)
}
fn spans_of(s: &[char]) -> Result<(Vec<Member>, usize), ()> {
    let ws = |mut i: usize| {
        while i < s.len() && sp(s[i]) {
            i += 1;
        }
        i
    };
    let mut i = ws(if s.first() == Some(&'\u{feff}') { 1 } else { 0 });
    if s.get(i) != Some(&'{') {
        return Err(());
    }
    let mut out = Vec::new();
    i = ws(i + 1);
    while s.get(i) != Some(&'}') {
        if s.get(i) != Some(&'"') {
            return Err(());
        }
        let ke = skip_string(s, i)?;
        let key_text: String = s[i..ke].iter().collect();
        let key: String = serde_json::from_str(&key_text).map_err(|_| ())?;
        i = ws(ke);
        if s.get(i) != Some(&':') {
            return Err(());
        }
        let from = ws(i + 1);
        let mut j = from;
        let mut depth = 0i32;
        while j < s.len() {
            let c = s[j];
            if c == '"' {
                j = skip_string(s, j)? - 1;
                j += 1;
                continue;
            }
            if c == '{' || c == '[' {
                depth += 1;
            } else if c == '}' || c == ']' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if c == ',' && depth == 0 {
                break;
            }
            j += 1;
        }
        if j >= s.len() {
            return Err(());
        }
        let mut to = j;
        while to > from && sp(s[to - 1]) {
            to -= 1;
        }
        out.push(Member { key, from, to });
        i = if s[j] == ',' { ws(j + 1) } else { j };
    }
    Ok((out, i))
}

fn parse_json(s: &str) -> JResult<Value> {
    serde_json::from_str::<Value>(s).map_err(|_| ())
}

fn json_put(text: &str, obj: &Map<String, Value>, over: &dyn Fn(&str) -> bool) -> JResult<String> {
    let s: Vec<char> = text.chars().collect();
    let (members, end) = spans_of(&s)?;
    let have: HashSet<&str> = members.iter().map(|m| m.key.as_str()).collect();
    let part = |a: usize, b: usize| s[a.min(s.len())..b.min(s.len()).max(a.min(s.len()))].iter().collect::<String>();
    let (mut out, mut at) = (String::new(), 0usize);
    for m in &members {
        let Some(v) = obj.get(&m.key) else { continue };
        if !over(&m.key) {
            continue;
        }
        let now = parse_json(&part(m.from, m.to))?;
        if jv::stringify(&now) == jv::stringify(v) {
            continue;
        }
        out.push_str(&part(at, m.from));
        out.push_str(&jv::stringify(v));
        at = m.to;
    }
    let add: Vec<String> = obj
        .iter()
        .filter(|(k, _)| !have.contains(k.as_str()))
        .map(|(k, v)| format!(" {}: {}", jv::stringify(&Value::String(k.clone())), jv::stringify(v)))
        .collect();
    if add.is_empty() {
        return Ok(out + &part(at, s.len()));
    }
    let mut e = end;
    while e > at && sp(s[e - 1]) {
        e -= 1;
    }
    Ok(out + &part(at, e) + if members.is_empty() { "\n" } else { ",\n" } + &add.join(",\n") + "\n" + &part(end, s.len()))
}
/// `mergeJson(theirs, ours, wins)`; Err when either is not the JSON object it should be (the JS throws).
#[allow(clippy::result_unit_err)] // the JS answers null: there is nothing more to say
pub fn merge_json(theirs: &str, ours: &str, wins: &dyn Fn(&str) -> bool) -> Result<String, ()> {
    // `Object.entries` of whatever the JSON is: an object, an array (index keys), a string (its characters); null throws
    let map: Map<String, Value> = match parse_json(ours)? {
        Value::Object(o) => o,
        Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        Value::String(t) => {
            t.encode_utf16().enumerate().map(|(i, u)| (i.to_string(), Value::String(String::from_utf16_lossy(&[u])))).collect()
        }
        Value::Null => return Err(()),
        _ => Map::new(),
    };
    json_put(theirs, &map, wins)
}
/// `setJson(text, pairs)`.
#[allow(clippy::result_unit_err)] // the JS answers null: there is nothing more to say
pub fn set_json(text: &str, pairs: &Value) -> Result<String, ()> {
    json_put(text, pairs.as_object().unwrap_or(&Map::new()), &|_| true)
}

// ---- reading the kept files

/// The `<metadata ... key="K" ... value="V">` pairs of an XML text, in order (the JS `matchAll`).
fn xml_metadata(text: &str) -> Vec<(String, String)> {
    let s: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = find_tag(&s, i, "<metadata") {
        match metadata_at(&s, p + "<metadata".len()) {
            Some((k, v, end)) => {
                out.push((k, v));
                i = end;
            }
            None => i = p + 1,
        }
    }
    out
}
/// The next `tag` at or after `from` followed by a word boundary (`\b`).
fn find_tag(s: &[char], from: usize, tag: &str) -> Option<usize> {
    let t: Vec<char> = tag.chars().collect();
    let mut i = from;
    while i + t.len() <= s.len() {
        if s[i..i + t.len()] == t[..] && !s.get(i + t.len()).is_some_and(|c| wd(*c)) {
            return Some(i);
        }
        i += 1;
    }
    None
}
/// Position of the first `needle` at or after `from` with no `>` before it (`[^>]*?needle`); `bound`: needs `\b` before it.
fn lazy_find(s: &[char], from: usize, needle: &str, bound: bool) -> Option<usize> {
    let t: Vec<char> = needle.chars().collect();
    let mut i = from;
    loop {
        if i + t.len() <= s.len() && s[i..i + t.len()] == t[..] && (!bound || i == 0 || !wd(s[i - 1])) {
            return Some(i);
        }
        if i >= s.len() || s[i] == '>' {
            return None;
        }
        i += 1;
    }
}
/// After `"`: the characters up to the next `"` (`([^"]*)"`) and the position past it.
fn quoted(s: &[char], from: usize) -> Option<(String, usize)> {
    let mut j = from;
    while j < s.len() && s[j] != '"' {
        j += 1;
    }
    if j >= s.len() { None } else { Some((s[from..j].iter().collect(), j + 1)) }
}

/// `<metadata\b[^>]*?\bkey="([^"]*)"[^>]*?\bvalue="([^"]*)"` from just after the tag name → (key, value, end).
fn metadata_at(s: &[char], from: usize) -> Option<(String, String, usize)> {
    let mut p1 = from;
    while let Some(k) = lazy_find(s, p1, "key=\"", true) {
        if let Some((key, q)) = quoted(s, k + 5) {
            let mut p2 = q;
            while let Some(v) = lazy_find(s, p2, "value=\"", true) {
                if let Some((val, e)) = quoted(s, v + 7) {
                    return Some((key, val, e));
                }
                p2 = v + 1;
            }
        }
        p1 = k + 1;
    }
    None
}

/// `rowsOf(kept)`: `[{ file, key, value }]`, the read-only list.
pub fn rows_of(kept: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for f in jv::arr(kept.get("files")) {
        let before = out.len();
        let name = js::str_of(f.get("name"));
        let text = js::str_of(f.get("text"));
        let lead = text.trim_start_matches(sp);
        let mut put = |k: &str, v: &str| out.push(json!({"file": name, "key": k, "value": v}));
        if lead.starts_with('{') {
            if let Ok((members, _)) = json_spans(&text) {
                let s: Vec<char> = text.chars().collect();
                for m in members {
                    let Ok(v) = parse_json(&s[m.from..m.to].iter().collect::<String>()) else { break };
                    let vs = match &v {
                        Value::String(x) => x.clone(),
                        other => jv::stringify(other),
                    };
                    put(&m.key, &vs);
                }
            }
        } else if lead.starts_with('<') {
            for (k, v) in xml_metadata(&text) {
                put(&k, &v);
            }
        } else {
            for (k, v) in ini_pairs(&text) {
                put(&k, &v);
            }
        }
        if out.len() == before {
            out.push(json!({"file": name, "key": "", "value": js::len16(&text).to_string()}));
        }
        if out.len() > 5000 {
            break;
        }
    }
    out
}

/// `countOf(kept)`: `{ files, values }`.
pub fn count_of(kept: &Value) -> Value {
    let files = jv::arr(kept.get("files")).len();
    let values = rows_of(kept).iter().filter(|r| jv::truthy(r.get("key"))).count();
    json!({"files": files, "values": values})
}

// ---- the per-object settings

/// `<object\b[^>]*?\bid="([^"]*)"` matches starting at `<object`: (id, position past the closing quote of the id, start of the tag).
fn object_head(s: &[char], from: usize) -> Option<(usize, String, usize)> {
    let mut i = from;
    while let Some(p) = find_tag(s, i, "<object") {
        if let Some(k) = lazy_find(s, p + 7, "id=\"", true) {
            if let Some((id, q)) = quoted(s, k + 4) {
                return Some((p, id, q));
            }
        }
        i = p + 1;
    }
    None
}
fn object_ids(xml: &str) -> Vec<String> {
    let s: Vec<char> = xml.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some((_, id, q)) = object_head(&s, i) {
        out.push(id);
        i = q;
    }
    out
}
/// The first `>` at or after `from` (`[^>]*>`).
fn gt_from(s: &[char], from: usize) -> Option<usize> {
    (from..s.len()).find(|&i| s[i] == '>')
}
fn skip_sp(s: &[char], mut i: usize) -> usize {
    while i < s.len() && sp(s[i]) {
        i += 1;
    }
    i
}
/// `<metadata\b[^>]*?key="extruder"[^>]*?value="(\d+)"` at `p` (the `<metadata` start) → the digits.
fn extruder_value(s: &[char], p: usize) -> Option<String> {
    if !(s[p..].starts_with(&['<', 'm', 'e', 't', 'a', 'd', 'a', 't', 'a']) && !s.get(p + 9).is_some_and(|c| wd(*c))) {
        return None;
    }
    let mut p1 = p + 9;
    while let Some(k) = lazy_find(s, p1, "key=\"extruder\"", false) {
        let mut p2 = k + 14;
        while let Some(v) = lazy_find(s, p2, "value=\"", false) {
            let mut e = v + 7;
            while e < s.len() && s[e].is_ascii_digit() {
                e += 1;
            }
            if e > v + 7 && s.get(e) == Some(&'"') {
                return Some(s[v + 7..e].iter().collect());
            }
            p2 = v + 1;
        }
        p1 = k + 1;
    }
    None
}
/// The per-object extruder of our text: object id → digits (the JS `ext` map; a later object of the same id wins).
fn extruders(ours: &str) -> Vec<(String, String)> {
    let s: Vec<char> = ours.chars().collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while let Some((p, id, q)) = object_head(&s, i) {
        let found = (|| {
            let gt = gt_from(&s, q)?;
            let mut at = skip_sp(&s, gt + 1);
            loop {
                if let Some(v) = extruder_value(&s, at) {
                    return Some(v);
                }
                // one more `<metadata[^>]*\/>\s*`
                if !(s[at.min(s.len())..].starts_with(&['<', 'm', 'e', 't', 'a', 'd', 'a', 't', 'a'])) {
                    return None;
                }
                let g = gt_from(&s, at + 9)?;
                if s.get(g.wrapping_sub(1)) != Some(&'/') || g == 0 || g - 1 < at + 9 {
                    return None;
                }
                at = skip_sp(&s, g + 1);
            }
        })();
        match found {
            Some(v) => {
                match out.iter_mut().find(|e| e.0 == id) {
                    Some(e) => e.1 = v,
                    None => out.push((id, v)),
                }
                i = q;
            }
            None => i = p + 1,
        }
    }
    out
}

/// `mergeObjects(theirs, ours, ids)`: their per-object settings with our object ids, and our filament number on each object when we
/// have one. None = not the same objects.
pub fn merge_objects(theirs: &str, ours: Option<&str>, ids: &[Value]) -> Option<String> {
    if object_ids(theirs).len() != ids.len() {
        return None;
    }
    let ext = ours.map(extruders).unwrap_or_default();
    let s: Vec<char> = theirs.chars().collect();
    let mut out = String::new();
    let (mut at, mut n) = (0usize, 0usize);
    let mut i = 0;
    while let Some((p, id, q)) = object_head(&s, i) {
        // `("[^>]*>)([\s\S]*?)(<\/object>)`
        let Some(gt) = gt_from(&s, q - 1) else { break };
        let end_tag: Vec<char> = "</object>".chars().collect();
        let Some(e) = (gt + 1..s.len()).find(|&k| s[k..].starts_with(&end_tag)) else {
            i = p + 1;
            continue;
        };
        out.extend(&s[at..p]);
        let new_id = js::str_of(ids.get(n));
        n += 1;
        let v = ext.iter().find(|x| x.0 == new_id).map(|x| x.1.clone());
        let mut body: String = s[gt + 1..e].iter().collect();
        if let Some(v) = v {
            let b: Vec<char> = body.chars().collect();
            let head = (0..b.len()).find(|&k| {
                (b[k..].starts_with(&['<', 'p', 'a', 'r', 't']) && !b.get(k + 5).is_some_and(|c| wd(*c)))
                    || (b[k..].starts_with(&['<', 'v', 'o', 'l', 'u', 'm', 'e']) && !b.get(k + 7).is_some_and(|c| wd(*c)))
            });
            let (top, rest) = match head {
                Some(h) => (b[..h].to_vec(), b[h..].to_vec()),
                None => (b.clone(), Vec::new()),
            };
            // /(<metadata\b[^>]*?key="extruder"[^>]*?value=")\d*(")/
            let mut done: Option<Vec<char>> = None;
            let mut from = 0;
            while let Some(m) = find_tag(&top, from, "<metadata") {
                let mut p1 = m + 9;
                'outer: while let Some(k) = lazy_find(&top, p1, "key=\"extruder\"", false) {
                    let mut p2 = k + 14;
                    while let Some(vv) = lazy_find(&top, p2, "value=\"", false) {
                        let mut e2 = vv + 7;
                        while e2 < top.len() && top[e2].is_ascii_digit() {
                            e2 += 1;
                        }
                        if top.get(e2) == Some(&'"') {
                            let mut t = top[..vv + 7].to_vec();
                            t.extend(v.chars());
                            t.extend(&top[e2..]);
                            done = Some(t);
                            break 'outer;
                        }
                        p2 = vv + 1;
                    }
                    p1 = k + 1;
                }
                if done.is_some() {
                    break;
                }
                from = m + 1;
            }
            let top2: String = match done {
                Some(t) => t.into_iter().collect(),
                None => format!("\n  <metadata key=\"extruder\" value=\"{v}\"/>{}", top.iter().collect::<String>()),
            };
            body = top2 + &rest.iter().collect::<String>();
        }
        out.extend(&s[p..q - id.chars().count() - 1]);
        out.push_str(&new_id);
        out.extend(&s[q - 1..gt + 1]);
        out.push_str(&body);
        out.push_str("</object>");
        at = e + end_tag.len();
        i = at;
    }
    out.extend(&s[at..]);
    Some(out)
}

/// What `mergeParts` returns: the parts to write (in order) and the kept files dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub parts: Vec<(String, String)>,
    pub dropped: Vec<String>,
}

/// `mergeParts(ours, kept, { lines, force, only, objects })`. `ours`: the parts we write (`name`, `data`); `lines`: `[[name, value]]`
/// own lines; `force`: `{ ini: {}, json: {} }`; `only`: supports only where marked; `objects`: the ids of the model's objects.
pub fn merge_parts(
    ours: &[(String, String)],
    kept: &Value,
    lines: &Value,
    force: Option<&Value>,
    only: bool,
    objects: Option<&[Value]>,
) -> Merged {
    let mut map: Vec<(String, String)> = Vec::new();
    for (n, d) in ours {
        match map.iter_mut().find(|p| &p.0 == n) {
            Some(p) => p.1 = d.clone(),
            None => map.push((n.clone(), d.clone())),
        }
    }
    fn set(map: &mut Vec<(String, String)>, n: &str, d: String) {
        match map.iter_mut().find(|p| p.0 == n) {
            Some(p) => p.1 = d,
            None => map.push((n.to_string(), d)),
        }
    }
    fn get<'a>(map: &'a [(String, String)], n: &str) -> Option<&'a str> {
        map.iter().find(|p| p.0 == n).map(|p| p.1.as_str())
    }
    let mut dropped: Vec<String> = Vec::new();
    let touched: HashSet<&'static str> =
        jv::arr(kept.get("touched")).iter().filter_map(Value::as_str).filter_map(field_keys).flatten().collect();
    let wins = |k: &str| touched.contains(k);
    for f in jv::arr(kept.get("files")) {
        let name = js::str_of(f.get("name"));
        let text = js::str_of(f.get("text"));
        let mine = get(&map, &name).map(str::to_string);
        if name == OBJ_ORCA || name == OBJ_PRUSA {
            match objects.and_then(|o| merge_objects(&text, mine.as_deref(), o)) {
                Some(m) => set(&mut map, &name, m),
                None => dropped.push(name),
            }
        } else if mine.is_none() {
            set(&mut map, &name, text);
        } else if name == INI {
            set(&mut map, &name, merge_ini(&text, mine.as_deref().unwrap_or(""), &wins));
        } else if name == JSONC {
            match merge_json(&text, mine.as_deref().unwrap_or(""), &wins) {
                Ok(m) => set(&mut map, &name, m),
                Err(()) => dropped.push(name),
            }
        }
    }
    let put = |map: &mut Vec<(String, String)>, ini: &Value, json: &Value| {
        if ini.as_object().is_some_and(|o| !o.is_empty()) {
            let t = set_ini(get(map, INI).unwrap_or(""), ini);
            set(map, INI, t);
        }
        if json.as_object().is_some_and(|o| !o.is_empty()) {
            let t = set_json(get(map, JSONC).unwrap_or("{\n}\n"), json).or_else(|()| set_json("{\n}\n", json)).unwrap_or_default();
            set(map, JSONC, t);
        }
    };
    if only {
        let cur = get(&map, JSONC).unwrap_or("");
        let style = if tree_support(cur) { "tree(manual)" } else { "normal(manual)" };
        put(
            &mut map,
            &json!({"support_material": "1", "support_material_auto": "0"}),
            &json!({"enable_support": "1", "support_type": style}),
        );
    }
    if let Some(f) = force {
        put(&mut map, f.get("ini").unwrap_or(&Value::Null), f.get("json").unwrap_or(&Value::Null));
    }
    let own: Map<String, Value> = clean_lines(lines).into_iter().map(|(k, v)| (k, Value::String(v))).collect();
    let own = Value::Object(own);
    put(&mut map, &own, &own);
    Merged { parts: map, dropped }
}

/// `/"support_type": *"tree/.test(text)`.
fn tree_support(text: &str) -> bool {
    let key = "\"support_type\":";
    let mut from = 0;
    while let Some(i) = text[from..].find(key) {
        let after = &text[from + i + key.len()..];
        if after.trim_start_matches(' ').starts_with("\"tree") {
            return true;
        }
        from += i + 1;
    }
    false
}
