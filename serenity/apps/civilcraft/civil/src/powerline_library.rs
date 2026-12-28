//! powerline/library.js (0.17.0): the power-line libraries people make themselves: overhead conductors and bundled
//! cables, underground cables, supports, equipment and trench types. Categories and sub-categories are the person's own
//! (a free path "Overhead/LV/Bundled"). Items are JSON objects as in the JS (`serde_json` maps).
//!
//! `freshKey()` makes `u` + the time in base 36 + a counter + four random letters, as the JS does; the time and the
//! letters come from the system clock (no random-number crate), so two runs give different keys by design.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value};

use crate::i18n::{self, F};
use crate::js::{self, to_js_string};

pub const LINES_FORMAT: &str = "cadcraft-lines";
pub const LINES_VERSION: f64 = 1.0;
pub const KINDS: [&str; 5] = ["conductor", "cable", "support", "equipment", "trench"];
pub const EQUIP_TYPES: [&str; 10] =
    ["crossarm", "insulator", "fitting", "stay", "transformer", "cabinet", "joint", "arrester", "switch", "other"];
pub const SUPPORT_MATERIALS: [&str; 6] = ["wood", "concrete", "steel", "composite", "lattice", "other"];
pub const CONDUCTOR_MATERIALS: [&str; 7] = ["aluminium", "aluminium-alloy", "aluminium-steel", "copper", "steel", "bundled", "other"];
/// `LIMITS`: items, text, note.
pub const LIMIT_ITEMS: usize = 20000;
pub const LIMIT_TEXT: i64 = 200;
pub const LIMIT_NOTE: i64 = 1000;

/// A field of an item kind.
#[derive(Clone, Debug)]
pub struct Field {
    pub k: &'static str,
    /// `text`, `enum` or `num`
    pub kind: &'static str,
    pub req: bool,
    pub unit: Option<&'static str>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub opts: &'static [&'static str],
}
const fn txt(k: &'static str, req: bool) -> Field {
    Field { k, kind: "text", req, unit: None, min: None, max: None, opts: &[] }
}
const fn en(k: &'static str, req: bool, opts: &'static [&'static str]) -> Field {
    Field { k, kind: "enum", req, unit: None, min: None, max: None, opts }
}
const fn nm(k: &'static str, req: bool, unit: Option<&'static str>, min: f64, max: f64) -> Field {
    Field { k, kind: "num", req, unit, min: Some(min), max: Some(max), opts: &[] }
}
const COMMON: [Field; 5] = [txt("name", true), txt("category", false), txt("maker", false), txt("ref", false), txt("note", false)];

/// `FIELDS[kind]`: the fields of each kind, in the order a form and a CSV show them.
pub fn fields(kind: &str) -> Vec<Field> {
    let mut v: Vec<Field> = COMMON.to_vec();
    let rest: Vec<Field> = match kind {
        "conductor" => vec![
            en("material", false, &CONDUCTOR_MATERIALS),
            nm("area_mm2", true, Some("mm²"), 1.0, 3000.0),
            nm("diameter_mm", true, Some("mm"), 1.0, 200.0),
            nm("mass_kg_m", true, Some("kg/m"), 0.01, 50.0),
            nm("rts_N", true, Some("N"), 100.0, 2e6),
            nm("e_GPa", true, Some("GPa"), 1.0, 250.0),
            nm("alpha_e6", true, Some("10⁻⁶/°C"), 1.0, 40.0),
            nm("r20_ohm_km", false, Some("Ω/km"), 0.0, 100.0),
            nm("x_ohm_km", false, Some("Ω/km"), 0.0, 10.0),
            nm("ampacity_A", false, Some("A"), 0.0, 10000.0),
            nm("voltage_kV", false, Some("kV"), 0.0, 1200.0),
            nm("cores", false, None, 1.0, 12.0),
        ],
        "cable" => vec![
            en("material", false, &["aluminium", "copper", "other"]),
            nm("cores", true, None, 1.0, 12.0),
            nm("area_mm2", true, Some("mm²"), 1.0, 3000.0),
            nm("voltage_kV", true, Some("kV"), 0.0, 1200.0),
            nm("diameter_mm", true, Some("mm"), 1.0, 300.0),
            nm("mass_kg_m", false, Some("kg/m"), 0.01, 100.0),
            nm("r20_ohm_km", true, Some("Ω/km"), 0.0, 100.0),
            nm("x_ohm_km", false, Some("Ω/km"), 0.0, 10.0),
            nm("ampacity_A", true, Some("A"), 0.0, 10000.0),
            nm("bend_m", false, Some("m"), 0.0, 20.0),
            nm("drum_m", false, Some("m"), 1.0, 20000.0),
        ],
        "support" => vec![
            en("material", false, &SUPPORT_MATERIALS),
            nm("height_m", true, Some("m"), 2.0, 150.0),
            nm("nominal_N", true, Some("N"), 100.0, 1e7),
            nm("loadDrop_m", false, Some("m"), 0.0, 10.0),
            nm("embed_m", false, Some("m"), 0.0, 20.0),
            nm("mass_kg", false, Some("kg"), 0.0, 1e6),
            nm("topDiam_mm", false, Some("mm"), 0.0, 5000.0),
            nm("footDiam_mm", false, Some("mm"), 0.0, 5000.0),
            txt("roles", false),
        ],
        "equipment" => vec![
            en("type", true, &EQUIP_TYPES),
            nm("rated_N", false, Some("N"), 0.0, 1e7),
            nm("drop_m", false, Some("m"), 0.0, 20.0),
            nm("spacing_m", false, Some("m"), 0.0, 30.0),
            nm("length_m", false, Some("m"), 0.0, 20.0),
            nm("angle_deg", false, Some("°"), 10.0, 80.0),
            nm("mass_kg", false, Some("kg"), 0.0, 1e6),
            nm("kVA", false, Some("kVA"), 0.0, 1e6),
            nm("voltage_kV", false, Some("kV"), 0.0, 1200.0),
        ],
        "trench" => vec![
            nm("depth_m", true, Some("m"), 0.1, 10.0),
            nm("width_m", true, Some("m"), 0.05, 10.0),
            nm("cover_m", true, Some("m"), 0.0, 10.0),
            nm("bedding_m", false, Some("m"), 0.0, 2.0),
            nm("ducts", false, None, 0.0, 64.0),
            nm("ductDiam_mm", false, Some("mm"), 0.0, 2000.0),
            nm("clearance_m", false, Some("m"), 0.0, 10.0),
        ],
        _ => return Vec::new(),
    };
    v.extend(rest);
    v
}

/// `str(v, max)`: `String(v ?? '')` with control characters as spaces, trimmed, cut to `max` UTF-16 units.
fn str_n(v: Option<&Value>, max: i64) -> String {
    let s = js::string_or_empty(v);
    let s = js::strip_controls(&s, " ");
    js::slice16_range(js::trim(&s), 0, Some(max))
}
/// `num(v)`: a finite number, or a text that reads as one (spaces removed); else None.
fn num_of(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        Some(Value::String(s)) => {
            let t = js::trim(s);
            if t.is_empty() {
                return None;
            }
            let compact: String = t.chars().filter(|c| !js::is_ws(*c)).collect();
            let n = js::str_to_number(&compact);
            if n.is_finite() { Some(n) } else { None }
        }
        _ => None,
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while n > 0 {
        out.push(digits[(n % 36) as usize] as char);
        n /= 36;
    }
    out.iter().rev().collect()
}
/// `freshKey()`.
pub fn fresh_key() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let ms = u64::try_from(now / 1_000_000).unwrap_or(0);
    // four letters from the clock's low bits, mixed with the counter
    let mut x = (now as u64) ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 29;
    let rnd: String = base36(x).chars().take(4).collect();
    format!("u{}{}{}", base36(ms), base36(seq), rnd)
}
/// `okKey(k)`: `^[A-Za-z0-9_.:-]{1,64}$`.
pub fn ok_key(k: &str) -> bool {
    (1..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}
/// `cleanPath(s)`: path parts trimmed, empty ones dropped.
pub fn clean_path(s: &str) -> String {
    let t = js::strip_controls(s, " ");
    let t = js::slice16_range(js::trim(&t), 0, Some(LIMIT_TEXT));
    t.split('/').map(|p| js::trim(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

fn note(why: &str) -> Value {
    crate::jo! { "why" => why }
}

/// `cleanItem(raw, notes, forceKind)`: one item from untrusted data, or None (the reason in `notes`).
pub fn clean_item(raw: &Value, notes: &mut Vec<Value>, force_kind: Option<&str>) -> Option<Map<String, Value>> {
    if !js::is_object(Some(raw)) {
        return None;
    }
    let kind_v = match force_kind {
        Some(k) => Some(Value::String(k.to_string())),
        None => raw.get("kind").cloned(),
    };
    let kind = kind_v.as_ref().and_then(Value::as_str).filter(|k| KINDS.contains(k)).map(str::to_string);
    let Some(kind) = kind else {
        notes.push(crate::jo! { "why" => "kind", "name" => str_n(raw.get("name"), LIMIT_TEXT) });
        return None;
    };
    let mut it = Map::new();
    let key = match raw.get("key").and_then(Value::as_str) {
        Some(k) if ok_key(k) => k.to_string(),
        _ => fresh_key(),
    };
    it.insert("key".into(), key.into());
    it.insert("kind".into(), kind.clone().into());
    for fd in fields(&kind) {
        let v = raw.get(fd.k);
        match fd.kind {
            "text" => {
                let s = str_n(v, if fd.k == "note" { LIMIT_NOTE } else { LIMIT_TEXT });
                if !s.is_empty() {
                    it.insert(fd.k.into(), (if fd.k == "category" { clean_path(&s) } else { s }).into());
                }
            }
            "enum" => {
                let s = js::lower(&str_n(v, LIMIT_TEXT));
                if fd.opts.contains(&s.as_str()) {
                    it.insert(fd.k.into(), s.into());
                }
            }
            _ => {
                let Some(n) = num_of(v) else { continue };
                if fd.min.is_some_and(|m| n < m) || fd.max.is_some_and(|m| n > m) {
                    notes
                        .push(crate::jo! { "why" => "range", "name" => str_n(raw.get("name"), LIMIT_TEXT), "field" => fd.k, "value" => n });
                    continue;
                }
                it.insert(fd.k.into(), js::jnum(n));
            }
        }
    }
    if it.get("name").and_then(Value::as_str).is_none_or(str::is_empty) {
        notes.push(note("name"));
        return None;
    }
    if raw.get("source").and_then(Value::as_str) == Some("starter") {
        it.insert("source".into(), "starter".into());
    }
    Some(it)
}

/// `readLibrary(obj)`: a library file or list (untrusted) → `(items, notes)`.
pub fn read_library(obj: &Value) -> (Vec<Map<String, Value>>, Vec<Value>) {
    let mut notes = Vec::new();
    let list: Vec<Value> = match obj {
        Value::Array(a) => a.clone(),
        Value::Object(o) if o.get("format").and_then(Value::as_str) == Some(LINES_FORMAT) => {
            if o.get("version").and_then(Value::as_f64) != Some(LINES_VERSION) {
                notes.push(crate::jo! { "why" => "version", "value" => o.get("version").cloned() });
            }
            match o.get("items") {
                Some(Value::Array(a)) => a.clone(),
                _ => vec![],
            }
        }
        _ => return (vec![], vec![note("format")]),
    };
    let mut items: Vec<Map<String, Value>> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for raw in list.iter().take(LIMIT_ITEMS) {
        let Some(mut it) = clean_item(raw, &mut notes, None) else { continue };
        let k = it.get("key").and_then(Value::as_str).unwrap_or("").to_string();
        if seen.contains(&k) {
            it.insert("key".into(), fresh_key().into());
        }
        seen.insert(it.get("key").and_then(Value::as_str).unwrap_or("").to_string());
        items.push(it);
    }
    if list.len() > LIMIT_ITEMS {
        notes.push(crate::jo! { "why" => "limit", "value" => LIMIT_ITEMS });
    }
    (items, notes)
}

/// `libraryToJson(items, meta)`: the file object.
pub fn library_to_json(items: &[Map<String, Value>], name: Option<&Value>, description: Option<&Value>) -> Value {
    let n = str_n(name, LIMIT_TEXT);
    let out: Vec<Value> = items
        .iter()
        .map(|it| {
            let mut o = Map::new();
            o.insert("key".into(), it.get("key").cloned().unwrap_or(Value::Null));
            o.insert("kind".into(), it.get("kind").cloned().unwrap_or(Value::Null));
            let kind = it.get("kind").and_then(Value::as_str).unwrap_or("");
            for fd in fields(kind) {
                if let Some(v) = it.get(fd.k) {
                    o.insert(fd.k.into(), v.clone());
                }
            }
            Value::Object(o)
        })
        .collect();
    crate::jo! { "format" => LINES_FORMAT, "version" => LINES_VERSION, "name" => (if n.is_empty() { i18n::t0("pl.lib.own.name") } else { n }),
    "description" => str_n(description, LIMIT_NOTE), "items" => Value::Array(out) }
}

// ---- CSV ----

fn csv_cell(v: Option<&Value>) -> String {
    let mut s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    };
    let formula = js::js_regex(r"^[=+\-@\t\r]", false);
    let plain = js::js_regex(r"^-?\d+([.,]\d+)?([eE][+-]?\d+)?$", false);
    if js::test(formula.as_ref(), &s) && !js::test(plain.as_ref(), &s) {
        s = format!("'{s}");
    }
    if s.chars().any(|c| matches!(c, '"' | ',' | ';' | '\r' | '\n')) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// `libraryToCsv(items, kind)`.
pub fn library_to_csv(items: &[Map<String, Value>], kind: &str) -> String {
    let head: Vec<&str> = fields(kind).iter().map(|f| f.k).collect();
    let mut lines = vec![head.join(",")];
    for it in items.iter().filter(|it| it.get("kind").and_then(Value::as_str) == Some(kind)) {
        lines.push(head.iter().map(|k| csv_cell(it.get(*k))).collect::<Vec<_>>().join(","));
    }
    lines.join("\r\n") + "\r\n"
}
/// `parseCsv(text, maxRows)` → `(rows, separator)`.
pub fn parse_csv(text: &str, max_rows: usize) -> (Vec<Vec<String>>, char) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut q = false;
    let s: Vec<char> = text.strip_prefix('\u{feff}').unwrap_or(text).chars().collect();
    let first: String = s.iter().take_while(|c| **c != '\n' && **c != '\r').collect();
    let c = first.matches(',').count();
    let sc = first.matches(';').count();
    let tb = first.matches('\t').count();
    let sep = if tb > c && tb > sc {
        '\t'
    } else if sc > c {
        ';'
    } else {
        ','
    };
    let mut i = 0;
    while i < s.len() {
        let ch = s[i];
        if q {
            if ch == '"' {
                if s.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cell.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' && cell.is_empty() {
            q = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut cell));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && s.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|x| !x.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
            if rows.len() > max_rows {
                break;
            }
        } else {
            cell.push(ch);
        }
        i += 1;
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|x| !x.is_empty()) {
            rows.push(row);
        }
    }
    (rows, sep)
}
fn norm(h: &str) -> String {
    let l = js::lower(h);
    let l = l.strip_prefix('\'').unwrap_or(&l);
    l.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}
/// `libraryFromCsv(text, kind)`: a spreadsheet of one kind, columns in any order → `(items, notes)`.
pub fn library_from_csv(text: &str, kind: &str) -> (Vec<Map<String, Value>>, Vec<Value>) {
    if !KINDS.contains(&kind) {
        return (vec![], vec![note("kind")]);
    }
    let (rows, sep) = parse_csv(text, LIMIT_ITEMS + 1);
    if rows.len() < 2 {
        return (vec![], vec![note("empty")]);
    }
    let fds = fields(kind);
    let mut by_norm: HashMap<String, usize> = HashMap::new();
    for (i, fd) in fds.iter().enumerate() {
        by_norm.insert(norm(fd.k), i);
    }
    for (i, fd) in fds.iter().enumerate() {
        let stem = fd.k.split('_').next().unwrap_or(fd.k);
        let k = norm(stem);
        let cur = by_norm.get(&k).copied().unwrap_or(i);
        by_norm.insert(k, cur);
    }
    let paren = js::js_regex(r"\(.*\)|\[.*\]", false);
    let cols: Vec<Option<usize>> = rows[0]
        .iter()
        .map(|h| by_norm.get(&norm(h)).copied().or_else(|| by_norm.get(&norm(&js::replace(paren.as_ref(), h, "", true))).copied()))
        .collect();
    let mut notes = Vec::new();
    if !cols.iter().any(|c| c.is_some_and(|i| fds[i].k == "name")) {
        return (vec![], vec![note("noname")]);
    }
    let unknown: Vec<&String> =
        rows[0].iter().enumerate().filter(|(i, h)| cols[*i].is_none() && !js::trim(h).is_empty()).map(|(_, h)| h).collect();
    if !unknown.is_empty() {
        notes
            .push(crate::jo! { "why" => "columns", "value" => unknown.iter().take(10).map(|s| s.as_str()).collect::<Vec<_>>().join(", ") });
    }
    let mut items = Vec::new();
    for r in rows.iter().skip(1).take(LIMIT_ITEMS) {
        let mut raw = Map::new();
        raw.insert("kind".into(), kind.into());
        for (i, fd) in cols.iter().enumerate() {
            let Some(fi) = fd else { continue };
            let Some(cellv) = r.get(i) else { continue };
            let mut v = cellv.clone();
            let mut ch = v.chars();
            if ch.next() == Some('\'') && ch.next().is_some_and(|c| matches!(c, '=' | '+' | '-' | '@')) {
                v.remove(0);
            }
            if fds[*fi].kind == "num" && sep == ';' {
                v = v.replacen(',', ".", 1);
            }
            raw.insert(fds[*fi].k.into(), v.into());
        }
        if let Some(it) = clean_item(&Value::Object(raw), &mut notes, Some(kind)) {
            items.push(it);
        }
    }
    (items, notes)
}

// ---- categories ----

/// A node of the category tree.
#[derive(Clone, Debug, Default)]
pub struct CatNode {
    pub name: String,
    pub path: String,
    pub children: Vec<CatNode>,
    pub items: Vec<Map<String, Value>>,
}
impl CatNode {
    pub fn to_json(&self) -> Value {
        crate::jo! { "name" => self.name, "path" => self.path, "children" => Value::Array(self.children.iter().map(CatNode::to_json).collect()),
        "items" => Value::Array(self.items.iter().map(|i| Value::Object(i.clone())).collect()) }
    }
}
/// `categoryTree(items)`: paths split on "/", every level sorted by name.
pub fn category_tree(items: &[Map<String, Value>]) -> CatNode {
    // flat node list keyed by path; children are built from the order of first sight, then sorted
    let mut order: Vec<String> = vec![String::new()];
    let mut nodes: HashMap<String, CatNode> = HashMap::new();
    nodes.insert(String::new(), CatNode::default());
    fn ensure(path: &str, order: &mut Vec<String>, nodes: &mut HashMap<String, CatNode>) {
        if nodes.contains_key(path) {
            return;
        }
        let (parent, name) = match path.rfind('/') {
            Some(i) => (&path[..i], &path[i + 1..]),
            None => ("", path),
        };
        ensure(parent, order, nodes);
        nodes.insert(path.to_string(), CatNode { name: name.to_string(), path: path.to_string(), ..CatNode::default() });
        order.push(path.to_string());
    }
    for it in items {
        let p = js::string_or_empty(it.get("category"));
        let p = if it.get("category").is_some_and(|v| js::truthy(Some(v))) { p } else { String::new() };
        ensure(&p, &mut order, &mut nodes);
        if let Some(n) = nodes.get_mut(&p) {
            n.items.push(it.clone());
        }
    }
    fn build(path: &str, order: &[String], nodes: &HashMap<String, CatNode>) -> CatNode {
        let mut n = nodes.get(path).cloned().unwrap_or_default();
        let mut kids: Vec<CatNode> = Vec::new();
        for p in order {
            if p.is_empty() {
                continue;
            }
            let parent = match p.rfind('/') {
                Some(i) => &p[..i],
                None => "",
            };
            if parent == path {
                kids.push(build(p, order, nodes));
            }
        }
        js::sort_by(&mut kids, |a, b| js::locale_compare(&a.name, &b.name));
        js::sort_by(&mut n.items, |a, b| js::locale_compare(&js::string_or_empty(a.get("name")), &js::string_or_empty(b.get("name"))));
        n.children = kids;
        n
    }
    build("", &order, &nodes)
}

/// `itemKey(it)`.
pub fn item_key(it: &Map<String, Value>) -> Option<&Value> {
    it.get("key")
}
/// `missingFields(it)`: the required field keys that are empty.
pub fn missing_fields(it: &Map<String, Value>) -> Vec<String> {
    let kind = it.get("kind").and_then(Value::as_str).unwrap_or("");
    fields(kind)
        .into_iter()
        .filter(|fd| fd.req && (matches!(it.get(fd.k), None | Some(Value::Null)) || it.get(fd.k).and_then(Value::as_str) == Some("")))
        .map(|fd| fd.k.to_string())
        .collect()
}
/// `mergeLibraries(base, own)`: own items win by key (a key keeps the place it first had).
pub fn merge_libraries(base: &[Map<String, Value>], own: &[Map<String, Value>]) -> Vec<Map<String, Value>> {
    let mut v: Vec<Map<String, Value>> = Vec::new();
    for it in base.iter().chain(own) {
        let k = it.get("key").cloned();
        match v.iter().position(|x| x.get("key").cloned() == k) {
            Some(i) => v[i] = it.clone(),
            None => v.push(it.clone()),
        }
    }
    v
}
/// `newItem(kind, values)`: a clean item with a fresh key (the name defaults to the kind).
pub fn new_item(kind: &str, values: &Value) -> Option<Map<String, Value>> {
    let mut raw = match values {
        Value::Object(o) => o.clone(),
        _ => Map::new(),
    };
    raw.remove("key");
    let name_ok = js::truthy(raw.get("name"));
    if !name_ok {
        raw.insert("name".into(), kind.into());
    }
    raw.insert("kind".into(), kind.into());
    clean_item(&Value::Object(raw), &mut Vec::new(), Some(kind))
}

// ---- the starter library: generic, computed here ----

fn cat(parts: &[&str]) -> String {
    parts.iter().map(|x| i18n::t0(&format!("pl.st.cat.{x}"))).collect::<Vec<_>>().join("/")
}
fn fixed(x: f64, d: usize) -> f64 {
    js::str_to_number(&js::to_fixed(x, d))
}
struct Strand<'a> {
    key: &'a str,
    name: String,
    category: String,
    wires: f64,
    d: f64,
    steel_wires: f64,
    ds: f64,
    mat: &'a str,
}
fn stranded(s: &Strand) -> Map<String, Value> {
    use std::f64::consts::PI;
    // (rho, res, uts, e, a)
    let m: (f64, f64, f64, f64, f64) = match s.mat {
        "alloy" => (2690.0, 0.0328, 300e6, 59.0, 23.0),
        "cu" => (8890.0, 0.017241, 400e6, 105.0, 17.0),
        _ => (2703.0, 0.028264, 170e6, 59.0, 23.0),
    };
    let a_a = s.wires * PI * s.d * s.d / 4.0;
    let a_s = s.steel_wires * PI * s.ds * s.ds / 4.0;
    let layers = |n: f64| -> f64 {
        if n <= 1.0 {
            1.0
        } else if n <= 7.0 {
            3.0
        } else if n <= 19.0 {
            5.0
        } else if n <= 37.0 {
            7.0
        } else {
            9.0
        }
    };
    let steel = s.steel_wires != 0.0;
    let dd = if steel {
        s.ds * layers(s.steel_wires) + 2.0 * s.d * ((layers(s.wires + s.steel_wires) - layers(s.steel_wires)) / 2.0)
    } else {
        s.d * layers(s.wires)
    };
    let mass = 1.02 * (a_a * 1e-6 * m.0 + a_s * 1e-6 * 7780.0);
    let rts = 0.9 * (a_a * 1e-6 * m.2 + a_s * 1e-6 * 1300e6);
    let e = if steel { (m.3 * a_a + 200.0 * a_s) / (a_a + a_s) } else { m.3 };
    let alpha = if steel { (m.4 * m.3 * a_a + 11.5 * 200.0 * a_s) / (m.3 * a_a + 200.0 * a_s) } else { m.4 };
    let r = 1.02 * m.1 / a_a * 1000.0;
    let material = if steel {
        "aluminium-steel"
    } else if s.mat == "alloy" {
        "aluminium-alloy"
    } else if s.mat == "cu" {
        "copper"
    } else {
        "aluminium"
    };
    let mut o = Map::new();
    o.insert("key".into(), s.key.into());
    o.insert("kind".into(), "conductor".into());
    o.insert("source".into(), "starter".into());
    o.insert("name".into(), s.name.clone().into());
    o.insert("category".into(), s.category.clone().into());
    o.insert("note".into(), i18n::t0("pl.st.note").into());
    o.insert("material".into(), material.into());
    o.insert("area_mm2".into(), js::jnum(fixed(a_a + a_s, 1)));
    o.insert("diameter_mm".into(), js::jnum(fixed(dd, 2)));
    o.insert("mass_kg_m".into(), js::jnum(fixed(mass, 4)));
    o.insert("rts_N".into(), js::jnum(js::round(rts)));
    o.insert("e_GPa".into(), js::jnum(fixed(e, 1)));
    o.insert("alpha_e6".into(), js::jnum(fixed(alpha, 1)));
    o.insert("r20_ohm_km".into(), js::jnum(fixed(r, 4)));
    o
}

/// `starterLibrary()`: the generic items we ship; every one says "example: check against your supplier's data".
pub fn starter_library() -> Vec<Map<String, Value>> {
    let al = |n: f64, d: &str| i18n::t("pl.st.al", &[("n", F::N(n)), ("d", F::S(d.into()))]);
    let alloy = |n: f64, d: &str| i18n::t("pl.st.alloy", &[("n", F::N(n)), ("d", F::S(d.into()))]);
    let mk = |key: &str, name: String, category: String, wires: f64, d: f64, steel_wires: f64, ds: f64, mat: &str| {
        stranded(&Strand { key, name, category, wires, d, steel_wires, ds, mat })
    };
    let acs = |a: f64, s: f64, d: &str| i18n::t("pl.st.acs", &[("a", F::N(a)), ("s", F::N(s)), ("d", F::S(d.into()))]);
    let mut items: Vec<Map<String, Value>> = vec![
        mk("s-aluminium-7-3-0-mm", al(7.0, "3.0"), cat(&["overhead", "bare", "al"]), 7.0, 3.0, 0.0, 0.0, "al"),
        mk("s-aluminium-19-3-0-mm", al(19.0, "3.0"), cat(&["overhead", "bare", "al"]), 19.0, 3.0, 0.0, 0.0, "al"),
        mk("s-aluminium-alloy-7-3-15-mm", alloy(7.0, "3.15"), cat(&["overhead", "bare", "alloy"]), 7.0, 3.15, 0.0, 0.0, "alloy"),
        mk("s-aluminium-alloy-19-3-15-mm", alloy(19.0, "3.15"), cat(&["overhead", "bare", "alloy"]), 19.0, 3.15, 0.0, 0.0, "alloy"),
        mk("s-aluminium-steel-6-1-3-0-mm", acs(6.0, 1.0, "3.0"), cat(&["overhead", "bare", "acs"]), 6.0, 3.0, 1.0, 3.0, "al"),
        mk("s-aluminium-steel-26-7-3-0-mm", acs(26.0, 7.0, "3.0"), cat(&["overhead", "bare", "acs"]), 26.0, 3.0, 7.0, 2.3, "al"),
    ];
    let msg = mk("m", "m".into(), String::new(), 7.0, 3.15, 0.0, 0.0, "alloy");
    let msg_mass = msg.get("mass_kg_m").and_then(Value::as_f64).unwrap_or(0.0);
    let msg_rts = msg.get("rts_N").cloned().unwrap_or(Value::Null);
    let mut b = Map::new();
    b.insert("key".into(), "s-bundled-3x70-54".into());
    b.insert("kind".into(), "conductor".into());
    b.insert("source".into(), "starter".into());
    b.insert("name".into(), i18n::t0("pl.st.bundled").into());
    b.insert("category".into(), cat(&["overhead", "bundled", "lv"]).into());
    b.insert("note".into(), format!("{} {}", i18n::t0("pl.st.note"), i18n::t0("pl.st.note.messenger")).into());
    b.insert("material".into(), "bundled".into());
    b.insert("area_mm2".into(), js::jnum(54.6));
    b.insert("diameter_mm".into(), js::jnum(40.0));
    b.insert("mass_kg_m".into(), js::jnum(fixed(3.0 * 70e-6 * 2703.0 * 1.02 + msg_mass + 4.0 * 0.12, 3)));
    b.insert("rts_N".into(), msg_rts);
    b.insert("e_GPa".into(), js::jnum(59.0));
    b.insert("alpha_e6".into(), js::jnum(23.0));
    b.insert("r20_ohm_km".into(), js::jnum(fixed(1.02 * 0.028264 / 70.0 * 1000.0, 4)));
    b.insert("cores".into(), js::jnum(4.0));
    b.insert("voltage_kV".into(), js::jnum(1.0));
    items.push(b);
    let ug = |key: &str, name: String, category: String, cores: f64, area: f64, kv: f64, dia: f64| {
        let mut o = Map::new();
        o.insert("key".into(), key.into());
        o.insert("kind".into(), "cable".into());
        o.insert("source".into(), "starter".into());
        o.insert("name".into(), name.into());
        o.insert("category".into(), category.into());
        o.insert("note".into(), format!("{} {}", i18n::t0("pl.st.note"), i18n::t0("pl.st.note.ampacity")).into());
        o.insert("material".into(), "aluminium".into());
        o.insert("cores".into(), js::jnum(cores));
        o.insert("area_mm2".into(), js::jnum(area));
        o.insert("voltage_kV".into(), js::jnum(kv));
        o.insert("diameter_mm".into(), js::jnum(dia));
        o.insert("r20_ohm_km".into(), js::jnum(fixed(0.028264 * 1.02 / area * 1000.0, 4)));
        o
    };
    let lv = |n: f64, a: f64| i18n::t("pl.st.ug.lv", &[("n", F::N(n)), ("a", F::N(a))]);
    let mv = |a: f64| i18n::t("pl.st.ug.mv", &[("a", F::N(a))]);
    items.push(ug("s-aluminium-4-150-mm-lv", lv(4.0, 150.0), cat(&["underground", "lv"]), 4.0, 150.0, 1.0, 50.0));
    items.push(ug("s-aluminium-4-240-mm-lv", lv(4.0, 240.0), cat(&["underground", "lv"]), 4.0, 240.0, 1.0, 62.0));
    items.push(ug("s-aluminium-3-1-150-mm-mv", mv(150.0), cat(&["underground", "mv"]), 3.0, 150.0, 20.0, 75.0));
    items.push(ug("s-aluminium-3-1-240-mm-mv", mv(240.0), cat(&["underground", "mv"]), 3.0, 240.0, 20.0, 85.0));
    let pole = |mat: &str, h: f64, nominal: f64| {
        let mut o = Map::new();
        o.insert("key".into(), format!("s-pole-{mat}-{}-{}", js::num_to_string(h), js::num_to_string(nominal)).into());
        o.insert("kind".into(), "support".into());
        o.insert("source".into(), "starter".into());
        let nk = if mat == "wood" { "pl.st.pole.wood" } else { "pl.st.pole.concrete" };
        o.insert("name".into(), i18n::t(nk, &[("h", F::N(h)), ("daN", F::N(nominal / 10.0))]).into());
        o.insert("category".into(), cat(&["supports", mat]).into());
        o.insert("note".into(), i18n::t0("pl.st.note").into());
        o.insert("material".into(), mat.into());
        o.insert("height_m".into(), js::jnum(h));
        o.insert("nominal_N".into(), js::jnum(nominal));
        o.insert("loadDrop_m".into(), js::jnum(0.25));
        o.insert("embed_m".into(), js::jnum(fixed(h / 10.0 + 0.5, 2)));
        o.insert("roles".into(), "suspension,angle,deadend".into());
        o
    };
    for h in [9.0, 10.0, 11.0, 12.0] {
        for n in [2500.0, 4000.0, 6500.0] {
            items.push(pole("wood", h, n));
        }
    }
    for h in [10.0, 12.0, 14.0] {
        for n in [4000.0, 6500.0, 10000.0, 16000.0] {
            items.push(pole("concrete", h, n));
        }
    }
    let eq = |key: &str, name_key: &str, category: String, values: &[(&str, Value)]| {
        let mut o = Map::new();
        o.insert("key".into(), key.into());
        o.insert("kind".into(), "equipment".into());
        o.insert("source".into(), "starter".into());
        o.insert("name".into(), i18n::t0(&format!("pl.st.eq.{name_key}")).into());
        o.insert("category".into(), category.into());
        o.insert("note".into(), i18n::t0("pl.st.note").into());
        for (k, v) in values {
            o.insert((*k).into(), v.clone());
        }
        o
    };
    let n = js::jnum;
    let ty = |s: &str| ("type", Value::String(s.into()));
    items.push(eq(
        "s-crossarm-1-5-m-3-phases",
        "arm15",
        cat(&["equipment", "arms"]),
        &[ty("crossarm"), ("spacing_m", n(0.7)), ("drop_m", n(0.3)), ("rated_N", n(8000.0)), ("mass_kg", n(25.0))],
    ));
    items.push(eq(
        "s-crossarm-2-0-m-3-phases",
        "arm20",
        cat(&["equipment", "arms"]),
        &[ty("crossarm"), ("spacing_m", n(0.95)), ("drop_m", n(0.3)), ("rated_N", n(12000.0)), ("mass_kg", n(35.0))],
    ));
    items.push(eq(
        "s-suspension-clamp-bundled-lv",
        "susp",
        cat(&["equipment", "fittings"]),
        &[ty("fitting"), ("rated_N", n(12000.0)), ("drop_m", n(0.2)), ("mass_kg", n(0.5))],
    ));
    items.push(eq(
        "s-anchor-clamp-bundled-lv",
        "anchor",
        cat(&["equipment", "fittings"]),
        &[ty("fitting"), ("rated_N", n(15000.0)), ("drop_m", n(0.2)), ("mass_kg", n(0.8))],
    ));
    items.push(eq(
        "s-suspension-insulator-mv",
        "ins_s",
        cat(&["equipment", "insulators"]),
        &[ty("insulator"), ("length_m", n(0.45)), ("rated_N", n(70000.0)), ("mass_kg", n(4.0)), ("voltage_kV", n(20.0))],
    ));
    items.push(eq(
        "s-tension-insulator-mv",
        "ins_t",
        cat(&["equipment", "insulators"]),
        &[ty("insulator"), ("length_m", n(0.5)), ("rated_N", n(70000.0)), ("mass_kg", n(5.0)), ("voltage_kV", n(20.0))],
    ));
    items.push(eq(
        "s-pole-mounted-transformer-100-kva",
        "tx",
        cat(&["equipment", "tx"]),
        &[ty("transformer"), ("kVA", n(100.0)), ("voltage_kV", n(20.0)), ("mass_kg", n(500.0))],
    ));
    items.push(eq("s-street-cabinet", "cabinet", cat(&["equipment", "cabinets"]), &[ty("cabinet")]));
    items.push(eq("s-straight-joint", "joint", cat(&["equipment", "joints"]), &[ty("joint")]));
    items.push(eq(
        "s-surge-arrester-mv",
        "arrester",
        cat(&["equipment", "arresters"]),
        &[ty("arrester"), ("voltage_kV", n(20.0)), ("mass_kg", n(3.0))],
    ));
    items.push(eq(
        "s-stay-45-30kn",
        "stay30",
        cat(&["equipment", "stays"]),
        &[ty("stay"), ("rated_N", n(30000.0)), ("angle_deg", n(45.0)), ("mass_kg", n(15.0))],
    ));
    items.push(eq(
        "s-stay-45-60kn",
        "stay60",
        cat(&["equipment", "stays"]),
        &[ty("stay"), ("rated_N", n(60000.0)), ("angle_deg", n(45.0)), ("mass_kg", n(25.0))],
    ));
    let tr = |key: &str, name_key: &str, depth: f64, width: f64, cover: f64, ducts: f64, duct_diam: f64| {
        let mut o = Map::new();
        o.insert("key".into(), key.into());
        o.insert("kind".into(), "trench".into());
        o.insert("source".into(), "starter".into());
        o.insert("name".into(), i18n::t0(&format!("pl.st.tr.{name_key}")).into());
        o.insert("category".into(), cat(&["trenches"]).into());
        o.insert("note".into(), format!("{} {}", i18n::t0("pl.st.note"), i18n::t0("pl.st.note.trench")).into());
        o.insert("depth_m".into(), js::jnum(depth));
        o.insert("width_m".into(), js::jnum(width));
        o.insert("cover_m".into(), js::jnum(cover));
        o.insert("bedding_m".into(), js::jnum(0.1));
        o.insert("ducts".into(), js::jnum(ducts));
        o.insert("ductDiam_mm".into(), js::jnum(duct_diam));
        o.insert("clearance_m".into(), js::jnum(0.2));
        o
    };
    items.push(tr("s-trench-footway-direct-burial", "footway", 0.7, 0.4, 0.6, 0.0, 0.0));
    items.push(tr("s-trench-road-crossing-2-ducts", "road", 1.0, 0.5, 0.8, 2.0, 160.0));
    items.push(tr("s-trench-field-direct-burial", "field", 0.9, 0.4, 0.8, 0.0, 0.0));
    items
}
