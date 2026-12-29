//! bomzones/bomzones.js (CadCraft 0.17.0): bills of materials by zone: the engine bomzones-cad.js (in the engine crate) maps the drawing's
//! objects to. An ITEM is `{ id, kind: block | object, name, layer, x, y, attrs, length, area }`; a ZONE a closed polygon (None = the whole
//! drawing); a TABLE the saved record ([`Table`], cleaned by [`clean_table`]: a file is untrusted).
//!
//! Differences from the JS, all in what the host's JavaScript engine does for it: `localeCompare(..., { numeric: true, sensitivity: 'base' })`
//! (the row order) is [`natural`]: digit runs by value, letters without case or accents (Latin accents folded), punctuation before digits
//! before letters, control characters ignored; other scripts compare by code point. A key that reads as an array index
//! (`"12"`) goes first in an object in JS, and does here ([`js_order`]).

use cc_cad::js;
use cc_geom::P2;
use serde_json::{Map, Value};
use std::cmp::Ordering;

pub const MAX_COLUMNS: usize = 60;
pub const MAX_ROWS: usize = 5000;
pub const MAX_TEXT: usize = 255;
pub const MAX_NAME: usize = 120;
pub const MAX_PACK: usize = 12000;
pub const CHUNK: usize = 200;
pub const BUILTIN: [&str; 7] = ["item", "qty", "name", "layer", "length", "area", "remarks"];
pub const GROUPS: [&str; 3] = ["detail", "name", "layer"];
/// `VARIES`: what a cell says when the rows grouped in it differ.
pub const VARIES: &str = "\u{0}varies";

fn is_attr(k: &str) -> bool {
    k.starts_with("attr:") && k.len() > 5
}
fn numeric(k: &str) -> bool {
    matches!(k, "item" | "qty" | "length" | "area")
}
/// `str(v, n)`
fn text(s: &str, n: usize) -> String {
    js::slice16(&s.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect::<String>(), n)
}
fn text_of(v: Option<&Value>, n: usize) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => text(&js::to_js_string(v), n),
    }
}

/// An object's keys in the order JS keeps them: array indexes (canonical, below 2^32 − 1) ascending first, the rest as inserted.
pub fn js_order(keys: Vec<String>) -> Vec<String> {
    let idx = |k: &str| -> Option<u64> {
        let canonical = k == "0" || (!k.is_empty() && !k.starts_with('0') && k.chars().all(|c| c.is_ascii_digit()));
        k.parse::<u64>().ok().filter(|n| canonical && *n < 4_294_967_295)
    };
    let mut num: Vec<(u64, String)> = keys.iter().filter_map(|k| idx(k).map(|n| (n, k.clone()))).collect();
    num.sort_by_key(|a| a.0);
    let mut out: Vec<String> = num.into_iter().map(|a| a.1).collect();
    out.extend(keys.into_iter().filter(|k| idx(k).is_none()));
    out
}

// ---------------------------------------------------------------------------- items

/// An item the host counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    /// `block` or `object`
    pub kind: String,
    pub name: String,
    pub layer: String,
    pub x: f64,
    pub y: f64,
    pub attrs: Vec<(String, String)>,
    pub length: Option<f64>,
    pub area: Option<f64>,
}

// ---------------------------------------------------------------------------- zones

fn on_segment(p: P2, a: P2, b: P2) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = js::hypot(dx, dy);
    let tol = 1e-9 * js::max(js::max(js::max(1.0, len), a.x.abs()), a.y.abs());
    if len <= tol {
        return js::hypot(p.x - a.x, p.y - a.y) <= tol;
    }
    if ((p.x - a.x) * dy - (p.y - a.y) * dx).abs() / len > tol {
        return false;
    }
    let u = ((p.x - a.x) * dx + (p.y - a.y) * dy) / (len * len);
    (-1e-12..=1.0 + 1e-12).contains(&u)
}
/// `pointInZone(p, poly)`: even-odd rule; a point exactly on the edge counts as inside. No polygon: everything is.
pub fn point_in_zone(p: P2, poly: Option<&[P2]>) -> bool {
    let Some(poly) = poly else { return true };
    let n = poly.len();
    if n < 3 || !p.x.is_finite() || !p.y.is_finite() {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (Some(a), Some(b)) = (poly.get(i).copied(), poly.get(j).copied()) else { break };
        if on_segment(p, a, b) {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}
/// `zoneBounds(poly)`: (minX, minY, maxX, maxY)
pub fn zone_bounds(poly: &[P2]) -> (f64, f64, f64, f64) {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in poly {
        if p.x < b.0 {
            b.0 = p.x;
        }
        if p.y < b.1 {
            b.1 = p.y;
        }
        if p.x > b.2 {
            b.2 = p.x;
        }
        if p.y > b.3 {
            b.3 = p.y;
        }
    }
    b
}
/// `collect(items, poly)`: the items counted in the zone.
pub fn collect(items: &[Item], poly: Option<&[P2]>) -> Vec<Item> {
    let Some(poly) = poly else { return items.to_vec() };
    let b = zone_bounds(poly);
    items
        .iter()
        .filter(|it| it.x >= b.0 && it.x <= b.2 && it.y >= b.1 && it.y <= b.3 && point_in_zone(P2::new(it.x, it.y), Some(poly)))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------- the table record

/// One column of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct Col {
    pub key: String,
    pub on: bool,
    pub label: String,
}
/// The saved record of one table.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: String,
    pub zone: String,
    pub title: String,
    pub show_title: bool,
    pub totals: bool,
    pub frozen: bool,
    pub blocks: bool,
    pub objects: bool,
    pub h: f64,
    pub group: String,
    pub sort_key: String,
    pub sort_dir: i32,
    pub columns: Vec<Col>,
    pub nums: Vec<(String, i64)>,
    pub next: i64,
    pub remarks: Vec<(String, String)>,
}
impl Table {
    /// The record as the JS object (the key order of `cleanTable`'s result).
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("v".into(), Value::from(1));
        m.insert("id".into(), Value::String(self.id.clone()));
        m.insert("zone".into(), Value::String(self.zone.clone()));
        m.insert("title".into(), Value::String(self.title.clone()));
        m.insert("showTitle".into(), Value::Bool(self.show_title));
        m.insert("totals".into(), Value::Bool(self.totals));
        m.insert("frozen".into(), Value::Bool(self.frozen));
        m.insert("blocks".into(), Value::Bool(self.blocks));
        m.insert("objects".into(), Value::Bool(self.objects));
        m.insert("h".into(), cc_cad::entity::num(self.h));
        m.insert("group".into(), Value::String(self.group.clone()));
        let mut s = Map::new();
        s.insert("key".into(), Value::String(self.sort_key.clone()));
        s.insert("dir".into(), Value::from(self.sort_dir));
        m.insert("sort".into(), Value::Object(s));
        m.insert(
            "columns".into(),
            Value::Array(
                self.columns
                    .iter()
                    .map(|c| {
                        let mut o = Map::new();
                        o.insert("key".into(), Value::String(c.key.clone()));
                        o.insert("on".into(), Value::Bool(c.on));
                        o.insert("label".into(), Value::String(c.label.clone()));
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        let ordered = |keys: Vec<String>| js_order(keys);
        let mut nums = Map::new();
        for k in ordered(self.nums.iter().map(|x| x.0.clone()).collect()) {
            if let Some((_, v)) = self.nums.iter().find(|x| x.0 == k) {
                nums.insert(k, Value::from(*v));
            }
        }
        m.insert("nums".into(), Value::Object(nums));
        m.insert("next".into(), Value::from(self.next));
        let mut rem = Map::new();
        for k in ordered(self.remarks.iter().map(|x| x.0.clone()).collect()) {
            if let Some((_, v)) = self.remarks.iter().find(|x| x.0 == k) {
                rem.insert(k, Value::String(v.clone()));
            }
        }
        m.insert("remarks".into(), Value::Object(rem));
        Value::Object(m)
    }
}

fn clean_key(k: &str) -> Option<String> {
    if BUILTIN.contains(&k) {
        Some(k.to_string())
    } else if is_attr(k) {
        Some(format!("attr:{}", text(&k.chars().skip(5).collect::<String>(), MAX_NAME)))
    } else {
        None
    }
}
fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
fn hash_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
}
fn int_of(v: &Value) -> Option<i64> {
    let f = v.as_f64()?;
    (f.fract() == 0.0 && f.abs() < 9e15).then_some(f as i64)
}

/// `cleanTable(raw)`: a table record from a file or a dialog: every field checked, unknown ones dropped.
pub fn clean_table(raw: &Value) -> Option<Table> {
    let o = raw.as_object()?;
    let id = text_of(o.get("id"), 40);
    if !id_ok(&id) {
        return None;
    }
    let mut columns: Vec<Col> = Vec::new();
    if let Some(Value::Array(a)) = o.get("columns") {
        for c in a.iter().take(MAX_COLUMNS * 2) {
            let Some(key) = c.get("key").and_then(Value::as_str).and_then(clean_key) else { continue };
            if columns.iter().any(|x| x.key == key) || columns.len() >= MAX_COLUMNS {
                continue;
            }
            columns.push(Col { key, on: c.get("on") != Some(&Value::Bool(false)), label: text_of(c.get("label"), MAX_NAME) });
        }
    }
    for key in BUILTIN {
        if !columns.iter().any(|c| c.key == key) {
            columns.push(Col { key: key.to_string(), on: false, label: String::new() });
        }
    }
    let group = match o.get("group").and_then(Value::as_str) {
        Some(g) if GROUPS.contains(&g) => g.to_string(),
        Some(g) if is_attr(g) => clean_key(g).unwrap_or_else(|| "detail".into()),
        _ => "detail".into(),
    };
    let sort = o.get("sort").and_then(Value::as_object);
    let sort_key = sort.and_then(|s| s.get("key")).and_then(Value::as_str).and_then(clean_key).unwrap_or_else(|| "item".into());
    let sort_dir = if sort.and_then(|s| s.get("dir")).and_then(Value::as_f64) == Some(-1.0) { -1 } else { 1 };
    let mut nums: Vec<(String, i64)> = Vec::new();
    let mut remarks: Vec<(String, String)> = Vec::new();
    let mut top: i64 = 0;
    if let Some(Value::Object(n)) = o.get("nums") {
        let keys = js_order(n.keys().cloned().collect());
        for k in keys.into_iter().take(MAX_ROWS) {
            if let Some(v) = n.get(&k).and_then(int_of)
                && hash_ok(&k)
                && v > 0
                && v < 10_000_000
            {
                nums.push((k, v));
                top = top.max(v);
            }
        }
    }
    if let Some(Value::Object(r)) = o.get("remarks") {
        let keys = js_order(r.keys().cloned().collect());
        for k in keys.into_iter().take(MAX_ROWS) {
            let s = text_of(r.get(&k), MAX_TEXT);
            if hash_ok(&k) && !js::trim(&s).is_empty() {
                remarks.push((k, s));
            }
        }
    }
    let next = match o.get("next").and_then(int_of) {
        Some(n) if n > top && n < 10_000_000 => n,
        _ => top + 1,
    };
    let zone = match o.get("zone") {
        None | Some(Value::Null) => String::new(),
        Some(z) => {
            let s = js::to_js_string(z);
            if id_ok(&s) { s } else { String::new() }
        }
    };
    let h = js::finite(o.get("h")).filter(|h| *h > 0.0 && *h < 1e9).unwrap_or(2.5);
    let flag = |k: &str| js::truthy(o.get(k));
    Some(Table {
        id,
        zone,
        title: text_of(o.get("title"), MAX_TEXT),
        show_title: o.get("showTitle") != Some(&Value::Bool(false)),
        totals: flag("totals"),
        frozen: flag("frozen"),
        blocks: o.get("blocks") != Some(&Value::Bool(false)),
        objects: flag("objects"),
        h,
        group,
        sort_key,
        sort_dir,
        columns,
        nums,
        next,
        remarks,
    })
}
/// `defaultTable(over)`: the default record with the fields of `over` laid over it.
pub fn default_table(over: &Map<String, Value>) -> Option<Table> {
    let cols: Vec<Value> = BUILTIN.iter().map(|k| serde_json::json!({ "key": k, "on": matches!(*k, "item" | "qty" | "name") })).collect();
    let mut m: Map<String, Value> = serde_json::json!({ "v": 1, "id": "t1", "zone": "", "title": "", "showTitle": true, "totals": false, "frozen": false, "blocks": true,
        "objects": false, "h": 2.5, "group": "detail", "sort": { "key": "item", "dir": 1 }, "columns": cols, "nums": {}, "next": 1, "remarks": {} })
    .as_object()
    .cloned()
    .unwrap_or_default();
    for (k, v) in over {
        m.insert(k.clone(), v.clone());
    }
    clean_table(&Value::Object(m))
}

/// `attrTags(items)`: every attribute tag the items carry, in first-seen order.
pub fn attr_tags(items: &[Item]) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for it in items {
        for k in js_order(it.attrs.iter().map(|a| a.0.clone()).collect()) {
            if !tags.contains(&k) {
                tags.push(k);
            }
        }
    }
    tags
}
/// `syncColumns(table, items)`: the table with a column added for every tag it does not list yet (new ones shown while few).
pub fn sync_columns(table: &Table, items: &[Item], show: usize) -> Table {
    let add: Vec<String> = attr_tags(items)
        .iter()
        .map(|t| format!("attr:{}", text(t, MAX_NAME)))
        .filter(|k| !table.columns.iter().any(|c| &c.key == k))
        .collect();
    if add.is_empty() {
        return table.clone();
    }
    let shown0 = table.columns.iter().filter(|c| is_attr(&c.key) && c.on).count();
    let mut columns = table.columns.clone();
    let has_remarks = columns.iter().any(|c| c.key == "remarks");
    let at = columns.iter().position(|c| c.key == "remarks").unwrap_or(0);
    let mut fresh: Vec<Col> = Vec::new();
    for (shown, key) in (shown0..).zip(add) {
        if columns.len() + fresh.len() >= MAX_COLUMNS {
            break;
        }
        fresh.push(Col { key, on: shown < show, label: String::new() });
    }
    let pos = if has_remarks { at } else { columns.len() };
    let tail = columns.split_off(pos.min(columns.len()));
    columns.extend(fresh);
    columns.extend(tail);
    Table { columns, ..table.clone() }
}

// ---------------------------------------------------------------------------- rows

fn fnv(s: &str, seed: u32) -> u32 {
    let mut h = seed;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}
fn radix36(mut n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d: Vec<char> = Vec::new();
    while n > 0 {
        d.push(char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}
/// `hashKey(key)`: a row's short stable name in the saved record.
pub fn hash_key(key: &str) -> String {
    format!("{}{}", radix36(fnv(key, 0x811c_9dc5)), radix36(fnv(key, 0x9747_b28c)))
}

/// A grouped row.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub hash: String,
    pub kind: String,
    pub name: String,
    pub layer: String,
    pub qty: usize,
    pub length: Option<f64>,
    pub area: Option<f64>,
    pub attrs: Vec<(String, String)>,
    pub ids: Vec<u64>,
    pub item: Option<f64>,
}
fn attr_of<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> {
    a.iter().rev().find(|x| x.0 == k).map(|x| x.1.as_str())
}
fn key_of(it: &Item, group: &str) -> String {
    if it.kind != "block" {
        return format!("O\u{1}{}", it.layer);
    }
    if group == "name" {
        return format!("N\u{1}{}", it.name);
    }
    if group == "layer" {
        return format!("L\u{1}{}", it.layer);
    }
    if is_attr(group) {
        let tag: String = group.chars().skip(5).collect();
        return format!("A\u{1}{tag}\u{1}{}", attr_of(&it.attrs, &tag).unwrap_or(""));
    }
    let mut keys: Vec<String> = it.attrs.iter().map(|a| a.0.clone()).collect();
    keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    keys.dedup();
    let mut s = format!("B\u{1}{}", it.name);
    for k in keys {
        s.push('\u{1}');
        s.push_str(&k);
        s.push('=');
        s.push_str(attr_of(&it.attrs, &k).unwrap_or(""));
    }
    s
}
fn merge(cur: Option<&str>, v: &str) -> String {
    match cur {
        None => v.to_string(),
        Some(c) if c == v => c.to_string(),
        Some(_) => VARIES.to_string(),
    }
}

// ---- natural order (localeCompare with numeric and base sensitivity)
const PUNCT: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
fn fold(c: char) -> char {
    let l = c.to_lowercase().next().unwrap_or(c);
    match l {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => l,
    }
}
/// A character's primary weight: space, punctuation (in the order of the root collation), digits, letters, the rest by code point.
fn weight(c: char) -> u64 {
    if c.is_whitespace() {
        return 1;
    }
    if let Some(i) = PUNCT.chars().position(|p| p == c) {
        return 10 + i as u64;
    }
    if c.is_ascii_digit() {
        return 100 + u64::from(c as u32 - 48);
    }
    let f = fold(c);
    if f.is_ascii_lowercase() {
        return 200 + u64::from(f as u32 - 97);
    }
    1000 + u64::from(f as u32)
}
/// `natural(a, b)`
pub fn natural(a: &str, b: &str) -> i32 {
    // tokens: a digit run (by value) or one character (by its weight); control characters are ignored
    enum Tok {
        Num(String),
        Ch(u64),
    }
    let tokens = |s: &str| -> Vec<Tok> {
        let mut out: Vec<Tok> = Vec::new();
        for c in s.chars().filter(|c| !c.is_control()) {
            if c.is_ascii_digit() {
                if let Some(Tok::Num(run)) = out.last_mut() {
                    run.push(c);
                    continue;
                }
                out.push(Tok::Num(c.to_string()));
            } else {
                out.push(Tok::Ch(weight(c)));
            }
        }
        out
    };
    let (x, y) = (tokens(a), tokens(b));
    for i in 0..x.len().max(y.len()) {
        let (Some(p), Some(q)) = (x.get(i), y.get(i)) else {
            return if x.len() < y.len() { -1 } else { 1 };
        };
        let ord = match (p, q) {
            (Tok::Num(s), Tok::Num(t)) => {
                let (s, t) = (s.trim_start_matches('0'), t.trim_start_matches('0'));
                s.len().cmp(&t.len()).then_with(|| s.cmp(t))
            }
            (Tok::Num(s), Tok::Ch(w)) => weight(s.chars().next().unwrap_or('0')).cmp(w),
            (Tok::Ch(w), Tok::Num(t)) => w.cmp(&weight(t.chars().next().unwrap_or('0'))),
            (Tok::Ch(m), Tok::Ch(n)) => m.cmp(n),
        };
        match ord {
            Ordering::Less => return -1,
            Ordering::Greater => return 1,
            Ordering::Equal => {}
        }
    }
    // equal at the base level: the plain code-unit order decides (the JS's fallback)
    match a.encode_utf16().cmp(b.encode_utf16()) {
        Ordering::Less => -1,
        Ordering::Greater => 1,
        Ordering::Equal => 0,
    }
}

/// A stable merge sort that never trusts the comparator to be a total order.
fn stable_sort<T: Clone>(v: Vec<T>, cmp: &dyn Fn(&T, &T) -> f64) -> Vec<T> {
    if v.len() < 2 {
        return v;
    }
    let mid = v.len() / 2;
    let right = stable_sort(v.get(mid..).unwrap_or(&[]).to_vec(), cmp);
    let left = stable_sort(v.get(..mid).unwrap_or(&[]).to_vec(), cmp);
    let mut out = Vec::with_capacity(left.len() + right.len());
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        match (left.get(i), right.get(j)) {
            (Some(a), Some(b)) => {
                if cmp(b, a) < 0.0 {
                    out.push(b.clone());
                    j += 1;
                } else {
                    out.push(a.clone());
                    i += 1;
                }
            }
            _ => break,
        }
    }
    out.extend(left.get(i..).unwrap_or(&[]).iter().cloned());
    out.extend(right.get(j..).unwrap_or(&[]).iter().cloned());
    out
}

/// `groupRows(items, table)`
pub fn group_rows(items: &[Item], table: &Table) -> Vec<Row> {
    let mut by: Vec<Row> = Vec::new();
    let mut tags: Vec<Vec<String>> = Vec::new();
    for it in items {
        if if it.kind == "block" { !table.blocks } else { !table.objects } {
            continue;
        }
        let key = key_of(it, &table.group);
        let ix = match by.iter().position(|r| r.key == key) {
            Some(i) => i,
            None => {
                if by.len() >= MAX_ROWS {
                    continue;
                }
                by.push(Row {
                    hash: hash_key(&key),
                    key,
                    kind: if it.kind == "block" { "block".into() } else { "object".into() },
                    name: String::new(),
                    layer: String::new(),
                    qty: 0,
                    length: None,
                    area: None,
                    attrs: Vec::new(),
                    ids: Vec::new(),
                    item: None,
                });
                tags.push(Vec::new());
                by.len() - 1
            }
        };
        let (Some(r), Some(rt)) = (by.get_mut(ix), tags.get_mut(ix)) else { continue };
        r.qty += 1;
        r.ids.push(it.id);
        let nm = if it.kind == "block" { it.name.as_str() } else { "" };
        r.name = merge(if r.qty == 1 { None } else { Some(&r.name) }, nm);
        r.layer = merge(if r.qty == 1 { None } else { Some(&r.layer) }, &it.layer);
        if let Some(l) = it.length.filter(|l| l.is_finite()) {
            r.length = Some(r.length.unwrap_or(0.0) + l);
        }
        if let Some(a) = it.area.filter(|a| a.is_finite()) {
            r.area = Some(r.area.unwrap_or(0.0) + a);
        }
        let mut all: Vec<String> = rt.clone();
        for k in js_order(it.attrs.iter().map(|a| a.0.clone()).collect()) {
            if !all.contains(&k) {
                all.push(k);
            }
        }
        for tag in all {
            let v = attr_of(&it.attrs, &tag).unwrap_or("").to_string();
            let nv = if r.qty == 1 { v } else { merge(Some(attr_of(&r.attrs, &tag).unwrap_or("")), &v) };
            match r.attrs.iter_mut().find(|a| a.0 == tag) {
                Some(slot) => slot.1 = nv,
                None => r.attrs.push((tag.clone(), nv)),
            }
            if !rt.contains(&tag) {
                rt.push(tag);
            }
        }
    }
    stable_sort(by, &|a: &Row, b: &Row| f64::from(natural(&a.key, &b.key)))
}

/// `numberRows(rows, table)`: item numbers that stay: a known row keeps its number, a new row takes `next`. → (nums, next)
pub fn number_rows(rows: &mut [Row], table: &Table) -> (Vec<(String, i64)>, i64) {
    let mut nums: Vec<(String, i64)> = Vec::new();
    let mut next = table.next.max(1);
    for r in rows.iter() {
        if let Some((_, v)) = table.nums.iter().find(|n| n.0 == r.hash)
            && !nums.iter().any(|n| n.0 == r.hash)
        {
            nums.push((r.hash.clone(), *v));
        }
    }
    for r in rows.iter() {
        if !nums.iter().any(|n| n.0 == r.hash) {
            nums.push((r.hash.clone(), next));
            next += 1;
        }
    }
    for r in rows.iter_mut() {
        r.item = nums.iter().find(|n| n.0 == r.hash).map(|n| n.1 as f64);
    }
    (nums, next)
}

enum Val {
    Num(Option<f64>),
    Str(String),
}
fn value_of(r: &Row, key: &str, table: &Table) -> Val {
    match key {
        "item" => Val::Num(r.item),
        "qty" => Val::Num(Some(r.qty as f64)),
        "name" => Val::Str(r.name.clone()),
        "layer" => Val::Str(r.layer.clone()),
        "length" => Val::Num(r.length),
        "area" => Val::Num(r.area),
        "remarks" => Val::Str(table.remarks.iter().find(|x| x.0 == r.hash).map(|x| x.1.clone()).unwrap_or_default()),
        k if is_attr(k) => Val::Str(attr_of(&r.attrs, &k.chars().skip(5).collect::<String>()).unwrap_or("").to_string()),
        _ => Val::Str(String::new()),
    }
}
fn truthy(f: f64) -> bool {
    f != 0.0 && !f.is_nan()
}
/// `sortRows(rows, table)`
pub fn sort_rows(rows: &[Row], table: &Table) -> Vec<Row> {
    let key = table.sort_key.clone();
    let dir = f64::from(table.sort_dir);
    let num = numeric(&key);
    stable_sort(rows.to_vec(), &|a: &Row, b: &Row| {
        let (x, y) = (value_of(a, &key, table), value_of(b, &key, table));
        let c = if num {
            let f = |v: &Val| match v {
                Val::Num(n) => n.unwrap_or(f64::NEG_INFINITY),
                Val::Str(_) => f64::NAN,
            };
            f(&x) - f(&y)
        } else {
            let s = |v: &Val| match v {
                Val::Str(s) if s == VARIES => String::new(),
                Val::Str(s) => s.clone(),
                Val::Num(_) => String::new(),
            };
            f64::from(natural(&s(&x), &s(&y)))
        };
        let tie = if truthy(c) {
            c
        } else {
            let t = a.item.unwrap_or(0.0) - b.item.unwrap_or(0.0);
            if truthy(t) { t } else { f64::from(natural(&a.key, &b.key)) }
        };
        tie * if truthy(c) { dir } else { 1.0 }
    })
}
/// `renumber(rows, table)`: 1…n in the order the table shows its rows now. → (nums, next)
pub fn renumber(rows: &mut [Row], table: &Table) -> (Vec<(String, i64)>, i64) {
    let seeded: Vec<Row> = rows
        .iter()
        .map(|r| Row { item: Some(table.nums.iter().find(|n| n.0 == r.hash).map_or(f64::INFINITY, |n| n.1 as f64)), ..r.clone() })
        .collect();
    let t = if table.sort_key == "item" { Table { sort_key: "item".into(), sort_dir: 1, ..table.clone() } } else { table.clone() };
    let order = sort_rows(&seeded, &t);
    let nums: Vec<(String, i64)> = order.iter().enumerate().map(|(i, r)| (r.hash.clone(), i as i64 + 1)).collect();
    for r in rows.iter_mut() {
        r.item = nums.iter().find(|n| n.0 == r.hash).map(|n| n.1 as f64);
    }
    (nums, order.len() as i64 + 1)
}

/// `plain(v, dec)`: `String(Number(v.toFixed(dec)))`, '' when not finite.
pub fn plain(v: f64, dec: usize) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let s = js::to_fixed(v, dec);
    js::num_to_string(js::str_to_number(&s))
}

/// The words and number formats `buildTable` takes.
pub struct BuildOpts<'a> {
    /// item, qty, name, layer, length, area, remarks, total, varies, objects, title
    pub labels: Vec<(String, String)>,
    pub fmt_length: &'a dyn Fn(f64) -> String,
    pub fmt_area: &'a dyn Fn(f64) -> String,
    pub attr_label: Option<&'a dyn Fn(&str) -> String>,
}
/// A column of a built table.
#[derive(Clone, Debug, PartialEq)]
pub struct BCol {
    pub key: String,
    pub label: String,
    pub align: &'static str,
}
/// A row of a built table.
#[derive(Clone, Debug, PartialEq)]
pub struct BRow {
    pub key: String,
    pub hash: String,
    pub item: Option<f64>,
    pub kind: String,
    pub qty: usize,
    pub ids: Vec<u64>,
    pub cells: Vec<String>,
}
/// What `buildTable` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub title: String,
    pub columns: Vec<BCol>,
    pub rows: Vec<BRow>,
    pub totals: Option<Vec<String>>,
    pub nums: Vec<(String, i64)>,
    pub next: i64,
}
impl Built {
    pub fn to_value(&self) -> Value {
        serde_json::json!({
            "title": self.title,
            "columns": self.columns.iter().map(|c| serde_json::json!({ "key": c.key, "label": c.label, "align": c.align })).collect::<Vec<_>>(),
            "rows": self.rows.iter().map(|r| serde_json::json!({ "key": r.key, "hash": r.hash, "item": r.item, "kind": r.kind, "qty": r.qty, "ids": r.ids, "cells": r.cells })).collect::<Vec<_>>(),
            "totals": self.totals, "nums": self.nums.iter().map(|n| (n.0.clone(), Value::from(n.1))).collect::<Map<String, Value>>(), "next": self.next })
    }
}
fn label(o: &BuildOpts<'_>, k: &str, d: &str) -> String {
    o.labels.iter().find(|l| l.0 == k).map_or_else(|| d.to_string(), |l| l.1.clone())
}
/// The English words `buildTable` falls back on.
fn word(k: &str) -> &'static str {
    match k {
        "item" => "Item",
        "qty" => "Qty",
        "name" => "Name",
        "layer" => "Layer",
        "length" => "Length",
        "area" => "Area",
        "remarks" => "Remarks",
        _ => "",
    }
}
/// `buildTable(table, items, opts)`
pub fn build_table(table: &Table, items: &[Item], o: &BuildOpts<'_>) -> Built {
    let l = |k: &str, d: &str| label(o, k, d);
    let mut rows = group_rows(items, table);
    let (nums, next) = number_rows(&mut rows, table);
    let shown = sort_rows(&rows, table);
    let cols: Vec<BCol> = table
        .columns
        .iter()
        .filter(|c| c.on)
        .map(|c| BCol {
            key: c.key.clone(),
            label: if !c.label.is_empty() {
                c.label.clone()
            } else if is_attr(&c.key) {
                let tag: String = c.key.chars().skip(5).collect();
                o.attr_label.map_or_else(|| tag.clone(), |f| f(&tag))
            } else {
                l(&c.key, word(&c.key))
            },
            align: if numeric(&c.key) { "right" } else { "left" },
        })
        .collect();
    let varies = l("varies", "varies");
    let cell = |r: &Row, key: &str| -> String {
        let v = value_of(r, key, table);
        if let Val::Str(s) = &v
            && s == VARIES
        {
            return varies.clone();
        }
        if key == "name" && r.kind == "object" {
            return l("objects", "{layer}").replace("{layer}", &if r.layer == VARIES { varies.clone() } else { r.layer.clone() });
        }
        match (key, v) {
            ("length", Val::Num(n)) => n.map_or_else(String::new, |n| (o.fmt_length)(n)),
            ("area", Val::Num(n)) => n.map_or_else(String::new, |n| (o.fmt_area)(n)),
            (_, Val::Num(None)) => String::new(),
            (_, Val::Num(Some(n))) => js::num_to_string(n),
            (_, Val::Str(s)) => s,
        }
    };
    let out: Vec<BRow> = shown
        .iter()
        .map(|r| BRow {
            key: r.key.clone(),
            hash: r.hash.clone(),
            item: r.item,
            kind: r.kind.clone(),
            qty: r.qty,
            ids: r.ids.clone(),
            cells: cols.iter().map(|c| cell(r, &c.key)).collect(),
        })
        .collect();
    let mut totals = None;
    if table.totals && !cols.is_empty() {
        let sum = |f: &dyn Fn(&Row) -> Option<f64>| rows.iter().fold(0.0, |s, r| s + f(r).filter(|v| v.is_finite()).unwrap_or(0.0));
        let any = |f: &dyn Fn(&Row) -> Option<f64>| rows.iter().any(|r| f(r).is_some_and(f64::is_finite));
        let len = |r: &Row| r.length;
        let area = |r: &Row| r.area;
        let mut t: Vec<String> = cols
            .iter()
            .map(|c| match c.key.as_str() {
                "qty" => js::num_to_string(rows.iter().map(|r| r.qty as f64).sum()),
                "length" if any(&len) => (o.fmt_length)(sum(&len)),
                "area" if any(&area) => (o.fmt_area)(sum(&area)),
                _ => String::new(),
            })
            .collect();
        let at = cols.iter().position(|c| !numeric(&c.key));
        let wh = at.or_else(|| cols.iter().position(|c| c.key == "item"));
        if let Some(w) = wh
            && let Some(slot) = t.get_mut(w)
            && slot.is_empty()
        {
            *slot = l("total", "Total");
        }
        totals = Some(t);
    }
    Built {
        title: if table.show_title {
            if table.title.is_empty() { l("title", "Bill of materials") } else { table.title.clone() }
        } else {
            String::new()
        },
        columns: cols,
        rows: out,
        totals,
        nums,
        next,
    }
}

/// What changed between two built tables, by row hash.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub same: bool,
}
/// `diffTables(a, b)`
pub fn diff_tables(a: Option<&Built>, b: Option<&Built>) -> Diff {
    let cells = |t: Option<&Built>| -> Vec<(String, String)> {
        t.map(|t| t.rows.iter().map(|r| (r.hash.clone(), r.cells.join("\u{1}"))).collect()).unwrap_or_default()
    };
    let (ma, mb) = (cells(a), cells(b));
    let get = |m: &[(String, String)], k: &str| m.iter().rev().find(|x| x.0 == k).map(|x| x.1.clone());
    let (mut added, mut removed, mut changed): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    let mut seen: Vec<&String> = Vec::new();
    for (k, v) in &mb {
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        match get(&ma, k) {
            None => added.push(k.clone()),
            Some(x) if x != get(&mb, k).unwrap_or_else(|| v.clone()) => changed.push(k.clone()),
            _ => {}
        }
    }
    let mut seen_a: Vec<&String> = Vec::new();
    for (k, _) in &ma {
        if seen_a.contains(&k) {
            continue;
        }
        seen_a.push(k);
        if get(&mb, k).is_none() {
            removed.push(k.clone());
        }
    }
    let title = |t: Option<&Built>| t.map(|t| t.title.clone()).unwrap_or_default();
    let cols = |t: Option<&Built>| t.map(|t| t.columns.clone()).unwrap_or_default();
    let tot = |t: Option<&Built>| t.and_then(|t| t.totals.clone());
    let hashes = |t: Option<&Built>| t.map(|t| t.rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let same = added.is_empty()
        && removed.is_empty()
        && changed.is_empty()
        && title(a) == title(b)
        && cols(a) == cols(b)
        && tot(a) == tot(b)
        && hashes(a) == hashes(b);
    Diff { added, removed, changed, same }
}

// ---------------------------------------------------------------------------- drawing and CSV

/// A line of a laid-out table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayLine {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}
/// A text of a laid-out table.
#[derive(Clone, Debug, PartialEq)]
pub struct LayText {
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub s: String,
    pub align: &'static str,
}
/// What `layoutTable` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub lines: Vec<LayLine>,
    pub texts: Vec<LayText>,
    pub width: f64,
    pub height: f64,
}
/// `layoutTable(result, { h, measure })`: lines and texts drawn downward from the top left corner at (0, 0).
/// The host's text measure: (text, height) → width.
pub type Measure<'a> = dyn Fn(&str, f64) -> f64 + 'a;
pub fn layout_table(result: &Built, h: f64, measure: Option<&Measure<'_>>) -> Layout {
    let w = |s: &str| measure.map_or_else(|| s.encode_utf16().count() as f64 * h * 0.62, |m| m(s, h));
    let (pad, row_h, n) = (h * 0.6, h * 2.0, result.columns.len());
    let (mut lines, mut texts): (Vec<LayLine>, Vec<LayText>) = (Vec::new(), Vec::new());
    if n == 0 {
        return Layout { lines, texts, width: 0.0, height: 0.0 };
    }
    let mut widths: Vec<f64> = result
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut m = w(&c.label);
            for r in &result.rows {
                m = js::max(m, w(r.cells.get(i).map_or("undefined", String::as_str)));
            }
            if let Some(t) = &result.totals {
                m = js::max(m, w(t.get(i).map_or("undefined", String::as_str)));
            }
            js::max(m, h) + 2.0 * pad
        })
        .collect();
    let mut width: f64 = widths.iter().sum();
    if !result.title.is_empty() {
        let need = w(&result.title) + 2.0 * pad;
        if need > width {
            if let Some(last) = widths.last_mut() {
                *last += need - width;
            }
            width = need;
        }
    }
    let mut xs = vec![0.0];
    for x in &widths {
        let last = xs.last().copied().unwrap_or(0.0);
        xs.push(last + x);
    }
    let mut y = 0.0;
    lines.push(LayLine { x1: 0.0, y1: 0.0, x2: width, y2: 0.0 });
    if !result.title.is_empty() {
        texts.push(LayText { x: width / 2.0, y: y - row_h + (row_h - h) / 2.0, h, s: result.title.clone(), align: "center" });
        y -= row_h;
        lines.push(LayLine { x1: 0.0, y1: y, x2: width, y2: y });
    }
    let top = y;
    let row = |cells: &[String], y: &mut f64, texts: &mut Vec<LayText>, lines: &mut Vec<LayLine>| {
        for (i, s) in cells.iter().enumerate() {
            if s.is_empty() {
                continue;
            }
            let right = result.columns.get(i).is_some_and(|c| c.align == "right");
            let x = if right { xs.get(i + 1).copied().unwrap_or(f64::NAN) - pad } else { xs.get(i).copied().unwrap_or(f64::NAN) + pad };
            texts.push(LayText { x, y: *y - row_h + (row_h - h) / 2.0, h, s: s.clone(), align: if right { "right" } else { "left" } });
        }
        *y -= row_h;
        lines.push(LayLine { x1: 0.0, y1: *y, x2: width, y2: *y });
    };
    let head: Vec<String> = result.columns.iter().map(|c| c.label.clone()).collect();
    row(&head, &mut y, &mut texts, &mut lines);
    for r in &result.rows {
        row(&r.cells, &mut y, &mut texts, &mut lines);
    }
    if let Some(t) = &result.totals {
        row(t, &mut y, &mut texts, &mut lines);
    }
    for (i, x) in xs.iter().enumerate() {
        lines.push(LayLine { x1: *x, y1: if i == 0 || i == n { 0.0 } else { top }, x2: *x, y2: y });
    }
    Layout { lines, texts, width, height: -y }
}

fn csv_cell(v: &str) -> String {
    let mut s = v.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// `toCsv(result)`: comma-separated, CRLF; a cell starting with = + - @ gets a leading '.
pub fn to_csv(result: &Built) -> String {
    let mut rows: Vec<Vec<String>> = vec![result.columns.iter().map(|c| c.label.clone()).collect()];
    rows.extend(result.rows.iter().map(|r| r.cells.clone()));
    if let Some(t) = &result.totals {
        rows.push(t.clone());
    }
    let mut out = rows.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n");
    out.push_str("\r\n");
    out
}

// ---------------------------------------------------------------------------- the record in a file

/// `pack(obj)`: a record as ASCII strings of at most CHUNK + 12 characters; None when it would not fit the file's limit.
pub fn pack(obj: &Value) -> Option<Vec<String>> {
    let json = js::json_stringify(obj);
    let mut text = String::new();
    for u in json.encode_utf16() {
        if (0x20..=0x7e).contains(&u) {
            text.push(char::from(u as u8));
        } else {
            text.push_str(&format!("\\u{u:04x}"));
        }
    }
    if text.len() > MAX_PACK {
        return None;
    }
    let bytes = text.as_bytes();
    Some(bytes.chunks(CHUNK).enumerate().map(|(i, c)| format!("BOM1:{}:{}", i + 1, String::from_utf8_lossy(c))).collect())
}
/// `unpack(strings)`
pub fn unpack(strings: &[String]) -> Option<Map<String, Value>> {
    let mut parts: Vec<(u32, String)> = Vec::new();
    for s in strings {
        let Some(rest) = s.strip_prefix("BOM1:") else { continue };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || digits.len() > 4 {
            continue;
        }
        let Some(body) = rest.get(digits.len()..).and_then(|r| r.strip_prefix(':')) else { continue };
        parts.push((digits.parse().unwrap_or(0), body.to_string()));
    }
    if parts.is_empty() {
        return None;
    }
    parts.sort_by_key(|p| p.0);
    let text: String = parts.into_iter().map(|p| p.1).collect();
    if text.encode_utf16().count() > MAX_PACK * 2 {
        return None;
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(o)) => Some(o),
        _ => None,
    }
}
/// `packTable(table)`: small enough for the file: when it is too big the remarks, then the numbers go.
pub fn pack_table(table: &Table) -> Option<Vec<String>> {
    let v = table.to_value();
    pack(&v).or_else(|| {
        let mut t = table.clone();
        t.remarks.clear();
        pack(&t.to_value()).or_else(|| {
            t.nums.clear();
            pack(&t.to_value())
        })
    })
}
