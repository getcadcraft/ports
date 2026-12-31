//! laser/laser-vartext.js (0.17.0) — text that changes from piece to piece: a serial number, the date and time, the rows of a CSV
//! list, and the copies grid that repeats the job over one bed or several. [`clean_vtext`] / [`full_vtext`] (the job's `vtext`),
//! [`serial_text`], [`format_date`] / [`format_time`], [`parse_csv`], [`names_in`], [`sent_texts`], [`make_batch`] and [`plan_batch`].
//!
//! The text objects the host hands in (`{ layer, words, … }`) are JSON values; `layer` and `words` are strings. The planner and the
//! letter shapes are handed in as closures, as in the JS. `plan_batch` returns the batched plan as a [`BatchPlan`]: the merged
//! [`Plan`] with the per-operation bed marks and the `batch` summary the JS puts on the plan; [`BatchPlan::to_json`] writes the JS
//! result object.
//!
//! Differences: a `Date` is a [`Dt`] (the local fields the JS reads); a text's `words` that is not a string is read through `String()`
//! (the JS throws on `.replace` / `.slice`); a cell cut at a surrogate pair by the 500-unit cap is cut at the character before it.

use crate::jv;
use crate::laser_geom::{self as g, Box2, Pt};
use crate::laser_plan::Plan;
use cc_cad::js as cj;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const MARKS: [&str; 7] = ["auto", "fixed", "skip", "serial", "date", "time", "column"];
pub const DATE_FORMATS: [&str; 6] = ["YYYY-MM-DD", "DD.MM.YYYY", "DD/MM/YYYY", "MM/DD/YYYY", "DD MMM YYYY", "YYMMDD"];
pub const TIME_FORMATS: [&str; 3] = ["HH:MM", "HH:MM:SS", "h:MM AM"];
/// `CAPS`.
pub const CAP_ROWS: usize = 5000;
pub const CAP_COLS: usize = 60;
pub const CAP_CELL: usize = 500;
pub const CAP_BYTES: usize = 2_000_000;
pub const CAP_PIECES: usize = 5000;
pub const CAP_GRID: f64 = 100.0;
pub const CAP_SERIAL: f64 = 1e12;
const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

/// `clip(s, max)`: control characters (but tab and line feed) to spaces, cut to `max` UTF-16 units.
fn clip(v: Option<&Value>, max: usize) -> String {
    clip_str(&crate::js::str_of(v), max)
}
fn clip_str(s: &str, max: usize) -> String {
    let t: String = s
        .chars()
        .map(|c| if ('\u{0}'..='\u{8}').contains(&c) || ('\u{b}'..='\u{1f}').contains(&c) || c == '\u{7f}' { ' ' } else { c })
        .collect();
    crate::js::slice16(&t, max)
}
/// `int(v, lo, hi, d)`.
fn int(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    let n = crate::js::round(cj::to_number_opt(v));
    if matches!(v, Some(Value::Null | Value::Bool(_))) || matches!(v, Some(Value::String(s)) if s.is_empty()) {
        return d;
    }
    if n.is_finite() && n >= lo && n <= hi { n } else { d }
}
/// `fin(v, lo, hi, d)`.
fn fin(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    let n = cj::to_number_opt(v);
    if matches!(v, Some(Value::Null | Value::Bool(_))) || matches!(v, Some(Value::String(s)) if s.is_empty()) {
        return d;
    }
    if n.is_finite() && n >= lo && n <= hi { n } else { d }
}

/// A mark: what a drawn text does.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub layer: String,
    pub text: String,
    pub as_: String,
    pub column: Option<String>,
}
/// `serial`.
#[derive(Debug, Clone, PartialEq)]
pub struct Serial {
    pub start: f64,
    pub step: f64,
    pub digits: f64,
    pub before: String,
    pub after: String,
}
impl Default for Serial {
    fn default() -> Self {
        Serial { start: 1.0, step: 1.0, digits: 0.0, before: String::new(), after: String::new() }
    }
}
/// `copies`.
#[derive(Debug, Clone, PartialEq)]
pub struct Copies {
    pub cols: f64,
    pub rows: f64,
    pub gap_x: f64,
    pub gap_y: f64,
}
impl Default for Copies {
    fn default() -> Self {
        Copies { cols: 1.0, rows: 1.0, gap_x: 2.0, gap_y: 2.0 }
    }
}
/// `cleanVtext(v)`'s object: only what differs from the start values is set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vtext {
    pub marks: Vec<Mark>,
    pub serial: Option<Serial>,
    pub date: Option<String>,
    pub time: Option<String>,
    pub copies: Option<Copies>,
    pub count: f64,
    pub source: String,
}
/// `fullVtext(v)`: every start value filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct FullVtext {
    pub marks: Vec<Mark>,
    pub serial: Serial,
    pub date: String,
    pub time: String,
    pub copies: Copies,
    pub count: f64,
    pub source: String,
}

fn mark_json(m: &Mark) -> Value {
    let mut o = Map::new();
    o.insert("layer".into(), json!(m.layer));
    o.insert("text".into(), json!(m.text));
    o.insert("as".into(), json!(m.as_));
    if let Some(c) = &m.column {
        o.insert("column".into(), json!(c));
    }
    Value::Object(o)
}
fn serial_json(s: &Serial) -> Value {
    json!({ "start": jv::num(s.start), "step": jv::num(s.step), "digits": jv::num(s.digits), "before": s.before, "after": s.after })
}
fn copies_json(c: &Copies) -> Value {
    json!({ "cols": jv::num(c.cols), "rows": jv::num(c.rows), "gapX": jv::num(c.gap_x), "gapY": jv::num(c.gap_y) })
}
impl Vtext {
    /// The JS object.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        if !self.marks.is_empty() {
            o.insert("marks".into(), Value::Array(self.marks.iter().map(mark_json).collect()));
        }
        if let Some(s) = &self.serial {
            o.insert("serial".into(), serial_json(s));
        }
        if let Some(d) = &self.date {
            o.insert("date".into(), json!(d));
        }
        if let Some(t) = &self.time {
            o.insert("time".into(), json!(t));
        }
        if let Some(c) = &self.copies {
            o.insert("copies".into(), copies_json(c));
        }
        if self.count != 0.0 {
            o.insert("count".into(), jv::num(self.count));
        }
        if !self.source.is_empty() {
            o.insert("source".into(), json!(self.source));
        }
        Value::Object(o)
    }
}
impl FullVtext {
    /// The JS object.
    pub fn to_json(&self) -> Value {
        json!({
            "marks": self.marks.iter().map(mark_json).collect::<Vec<_>>(),
            "serial": serial_json(&self.serial),
            "date": self.date,
            "time": self.time,
            "copies": copies_json(&self.copies),
            "count": jv::num(self.count),
            "source": self.source,
        })
    }
}

/// `cleanVtext(v)`: a clean copy of an untrusted `vtext`, or `None` when nothing differs from the start values.
pub fn clean_vtext(v: &Value) -> Option<Vtext> {
    if !matches!(v, Value::Object(_) | Value::Array(_)) {
        return None;
    }
    let mut out = Vtext::default();
    let mut seen: HashSet<String> = HashSet::new();
    for m in jv::arr(v.get("marks")).iter().take(500) {
        let layer = clip(m.get("layer"), 80);
        let text = clip(m.get("text"), 2000);
        let key = format!("{layer}\n{text}");
        let as_ = m.get("as").and_then(Value::as_str).unwrap_or("");
        if layer.is_empty() || seen.contains(&key) || !MARKS.contains(&as_) || as_ == "auto" {
            continue;
        }
        seen.insert(key);
        let column = if as_ == "column" { Some(clip(m.get("column"), CAP_CELL)) } else { None };
        out.marks.push(Mark { layer, text, as_: as_.to_string(), column });
    }
    if let Some(s) = v.get("serial").filter(|s| matches!(s, Value::Object(_) | Value::Array(_))) {
        let step = int(s.get("step"), -1e6, 1e6, 1.0);
        let serial = Serial {
            start: int(s.get("start"), -CAP_SERIAL, CAP_SERIAL, 1.0),
            step: if step == 0.0 { 1.0 } else { step },
            digits: int(s.get("digits"), 0.0, 20.0, 0.0),
            before: clip(s.get("before"), 40),
            after: clip(s.get("after"), 40),
        };
        if serial != Serial::default() {
            out.serial = Some(serial);
        }
    }
    if let Some(d) = v.get("date").and_then(Value::as_str).filter(|d| DATE_FORMATS.contains(d) && *d != DATE_FORMATS[0]) {
        out.date = Some(d.to_string());
    }
    if let Some(t) = v.get("time").and_then(Value::as_str).filter(|t| TIME_FORMATS.contains(t) && *t != TIME_FORMATS[0]) {
        out.time = Some(t.to_string());
    }
    if let Some(c) = v.get("copies").filter(|c| matches!(c, Value::Object(_) | Value::Array(_))) {
        let copies = Copies {
            cols: int(c.get("cols"), 1.0, CAP_GRID, 1.0),
            rows: int(c.get("rows"), 1.0, CAP_GRID, 1.0),
            gap_x: fin(c.get("gapX"), 0.0, 10000.0, 2.0),
            gap_y: fin(c.get("gapY"), 0.0, 10000.0, 2.0),
        };
        if copies != Copies::default() {
            out.copies = Some(copies);
        }
    }
    out.count = int(v.get("count"), 0.0, crate::js::f(CAP_PIECES), 0.0);
    out.source = clip(v.get("source"), 120);
    if out == Vtext::default() { None } else { Some(out) }
}

/// `fullVtext(v)`.
pub fn full_vtext(v: &Value) -> FullVtext {
    let c = clean_vtext(v).unwrap_or_default();
    FullVtext {
        marks: c.marks,
        serial: c.serial.unwrap_or_default(),
        date: c.date.unwrap_or_else(|| DATE_FORMATS[0].to_string()),
        time: c.time.unwrap_or_else(|| TIME_FORMATS[0].to_string()),
        copies: c.copies.unwrap_or_default(),
        count: c.count,
        source: c.source,
    }
}

/// `serialText(serial, k)`.
pub fn serial_text(serial: &Serial, k: f64) -> String {
    let n = serial.start + serial.step * k;
    let digits = cj::num_to_string(n.abs());
    let want = crate::js::count(serial.digits, 20);
    let pad = want.saturating_sub(crate::js::len16(&digits));
    format!("{}{}{}{}{}", serial.before, if n < 0.0 { "-" } else { "" }, "0".repeat(pad), digits, serial.after)
}

/// The local fields of a JS `Date` that the formats read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dt {
    pub year: i32,
    /// 0 to 11.
    pub month0: usize,
    pub day: u32,
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
}
fn two(n: u32) -> String {
    format!("{n:02}")
}
/// `formatDate(d, format)`.
pub fn format_date(d: &Dt, format: &str) -> String {
    let y = format!("{:04}", d.year);
    let m = two(u32::try_from(d.month0).unwrap_or(0).saturating_add(1));
    let day = two(d.day);
    match format {
        "DD.MM.YYYY" => format!("{day}.{m}.{y}"),
        "DD/MM/YYYY" => format!("{day}/{m}/{y}"),
        "MM/DD/YYYY" => format!("{m}/{day}/{y}"),
        "DD MMM YYYY" => format!("{day} {} {y}", MONTHS.get(d.month0).copied().unwrap_or("")),
        "YYMMDD" => format!("{}{m}{day}", y.get(2..).unwrap_or("")),
        _ => format!("{y}-{m}-{day}"),
    }
}
/// `formatTime(d, format)`.
pub fn format_time(d: &Dt, format: &str) -> String {
    let h = d.hours;
    let m = two(d.minutes);
    match format {
        "HH:MM:SS" => format!("{}:{m}:{}", two(h), two(d.seconds)),
        "h:MM AM" => {
            let h12 = h.checked_rem(12).unwrap_or(0);
            format!("{}:{m}{}", if h12 == 0 { 12 } else { h12 }, if h < 12 { " AM" } else { " PM" })
        }
        _ => format!("{}:{m}", two(h)),
    }
}

/// `separatorOf(text)`: the one of , ; and tab seen most often outside quotes in the first line (a comma when none).
pub fn separator_of(text: &str) -> char {
    let (mut comma, mut semi, mut tab) = (0u32, 0u32, 0u32);
    let mut quoted = false;
    for (i, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && (c == '\n' || c == '\r') {
            if comma > 0 || semi > 0 || tab > 0 || !cj::trim(text.get(..i).unwrap_or("")).is_empty() {
                break;
            }
        } else if !quoted {
            match c {
                ',' => comma = comma.saturating_add(1),
                ';' => semi = semi.saturating_add(1),
                '\t' => tab = tab.saturating_add(1),
                _ => {}
            }
        }
    }
    if semi > comma && semi >= tab {
        ';'
    } else if tab > comma {
        '\t'
    } else {
        ','
    }
}

/// A parsed list: `{ headers, rows, sep, dropped }`.
#[derive(Debug, Clone, PartialEq)]
pub struct CsvList {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub sep: char,
    pub dropped: u64,
}
/// `parseCsv(text)`: the list, or the JS's error word (`"empty"` or `"big"`).
pub fn parse_csv(input: &str) -> Result<CsvList, &'static str> {
    if crate::js::len16(input) > CAP_BYTES {
        return Err("big");
    }
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let sep = separator_of(text);
    let mut records: Vec<Vec<String>> = Vec::new();
    let (mut row, mut cell, mut quoted, mut dropped): (Vec<String>, String, bool, u64) = (Vec::new(), String::new(), false, 0);
    fn end_cell(row: &mut Vec<String>, cell: &mut String) {
        if row.len() < CAP_COLS {
            row.push(cj::trim(&clip_str(cell, CAP_CELL)).to_string());
        }
        cell.clear();
    }
    fn end_row(row: &mut Vec<String>, cell: &mut String, records: &mut Vec<Vec<String>>, dropped: &mut u64) {
        end_cell(row, cell);
        if row.iter().any(|v| !v.is_empty()) {
            if records.len() <= CAP_ROWS {
                records.push(std::mem::take(row));
            } else {
                *dropped = dropped.saturating_add(1);
            }
        }
        row.clear();
    }
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    cell.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else if c != '\r' {
                cell.push(c);
            }
        } else if c == '"' && cj::trim(&cell).is_empty() {
            quoted = true;
            cell.clear();
        } else if c == sep {
            end_cell(&mut row, &mut cell);
        } else if c == '\n' || c == '\r' {
            if c == '\r' && it.peek() == Some(&'\n') {
                it.next();
            }
            end_row(&mut row, &mut cell, &mut records, &mut dropped);
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        end_row(&mut row, &mut cell, &mut records, &mut dropped);
    }
    let mut it = records.into_iter();
    let first = it.next().ok_or("empty")?;
    let mut used: HashSet<String> = HashSet::new();
    let mut headers: Vec<String> = Vec::new();
    for (i, h) in first.iter().enumerate() {
        let base = if h.is_empty() { (i + 1).to_string() } else { h.clone() };
        let mut name = base.clone();
        let mut n = 2u32;
        while used.contains(&name.to_lowercase()) {
            name = format!("{base} {n}");
            n = n.saturating_add(1);
        }
        used.insert(name.to_lowercase());
        headers.push(name);
    }
    let rows = it.map(|r| (0..headers.len()).map(|i| r.get(i).cloned().unwrap_or_default()).collect()).collect();
    Ok(CsvList { headers, rows, sep, dropped })
}

/// The `{name}` matches of `/\{([^{}\n]{1,100})\}/g`: (start byte, end byte, name).
fn name_matches(words: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = words.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let Some(&(at, c)) = chars.get(i) else { break };
        if c == '{' {
            let (mut j, mut units) = (i.saturating_add(1), 0usize);
            while let Some(&(_, d)) = chars.get(j) {
                if d == '{' || d == '}' || d == '\n' {
                    break;
                }
                units = units.saturating_add(d.len_utf16());
                j = j.saturating_add(1);
            }
            if units >= 1 && units <= 100 && chars.get(j).is_some_and(|&(_, d)| d == '}') {
                let from = chars.get(i.saturating_add(1)).map_or(words.len(), |x| x.0);
                let end = chars.get(j).map_or(words.len(), |x| x.0);
                out.push((at, end.saturating_add(1), words.get(from..end).unwrap_or("").to_string()));
                i = j.saturating_add(1);
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    out
}
/// `namesIn(words)`.
pub fn names_in(words: &str) -> Vec<String> {
    name_matches(words).into_iter().map(|m| m.2).collect()
}
fn low(s: &str) -> String {
    cj::trim(s).to_lowercase()
}
/// `columnOf(list, name)`: the column index or -1.
pub fn column_of(list: Option<&CsvList>, name: &str) -> i64 {
    let Some(l) = list else { return -1 };
    let want = low(name);
    l.headers.iter().position(|h| low(h) == want).map_or(-1, |i| i64::try_from(i).unwrap_or(-1))
}

/// One text that is burned.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    /// The host's text object.
    pub t: Value,
    pub as_: String,
    pub column: Option<String>,
    pub serial: bool,
}
fn layer_of(t: &Value) -> String {
    crate::js::string_of(t.get("layer"))
}
fn words_of(t: &Value) -> String {
    crate::js::string_of(t.get("words"))
}
/// `sentTexts(vtext, texts)`: the texts with `{names}` and those marked to be burned, less those marked to be left out.
pub fn sent_texts(vtext: &Value, texts: &[Value]) -> Vec<Sent> {
    sent_from(&full_vtext(vtext), texts)
}
fn sent_from(v: &FullVtext, texts: &[Value]) -> Vec<Sent> {
    let mut sent = Vec::new();
    for t in texts {
        let (layer, words) = (layer_of(t), words_of(t));
        let m = v.marks.iter().find(|m| m.layer == layer && m.text == words);
        let as_ = m.map_or("auto", |m| m.as_.as_str());
        let names = names_in(&words);
        if as_ == "skip" || (as_ == "auto" && names.is_empty()) {
            continue;
        }
        let serial = as_ == "serial" || ((as_ == "auto" || as_ == "fixed") && names.iter().any(|n| low(n) == "serial"));
        sent.push(Sent { t: t.clone(), as_: as_.to_string(), column: m.and_then(|m| m.column.clone()), serial });
    }
    sent
}

/// A list handed to [`make_batch`]: `{ headers, rows, off: Set of row numbers }`.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchList {
    pub list: CsvList,
    pub off: Option<HashSet<usize>>,
}
/// One error of a batch.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchError {
    pub code: String,
    pub text: String,
    pub name: String,
    pub layer: String,
}
/// One piece's texts.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceValue {
    pub serial: String,
    pub words: Vec<String>,
}
/// What [`make_batch`] returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub sent: Vec<Sent>,
    pub values: Vec<PieceValue>,
    pub pieces: usize,
    pub cols: f64,
    pub rows: f64,
    pub gap_x: f64,
    pub gap_y: f64,
    pub beds: usize,
    pub errors: Vec<BatchError>,
    pub uses_serial: bool,
    pub first: String,
    pub last: String,
    pub next: f64,
    pub date: String,
    pub time: String,
}
impl Batch {
    /// The JS result object (the `sent` entries as `{ t, as, column?, serial }`).
    pub fn to_json(&self) -> Value {
        let sent: Vec<Value> = self
            .sent
            .iter()
            .map(|q| {
                let mut o = Map::new();
                o.insert("t".into(), q.t.clone());
                o.insert("as".into(), json!(q.as_));
                if let Some(c) = &q.column {
                    o.insert("column".into(), json!(c));
                }
                o.insert("serial".into(), json!(q.serial));
                Value::Object(o)
            })
            .collect();
        let values: Vec<Value> = self.values.iter().map(|v| json!({ "serial": v.serial, "words": v.words })).collect();
        let errors: Vec<Value> =
            self.errors.iter().map(|e| json!({ "code": e.code, "text": e.text, "name": e.name, "layer": e.layer })).collect();
        json!({
            "sent": sent, "values": values, "pieces": self.pieces, "cols": jv::num(self.cols), "rows": jv::num(self.rows),
            "gapX": jv::num(self.gap_x), "gapY": jv::num(self.gap_y), "beds": self.beds, "errors": errors, "usesSerial": self.uses_serial,
            "first": self.first, "last": self.last, "next": jv::num(self.next), "date": self.date, "time": self.time,
        })
    }
}

/// `makeBatch(vtext, texts, list, now)`: `None` when the job is as drawn.
pub fn make_batch(vtext: &Value, texts: &[Value], list: Option<&BatchList>, now: &Dt) -> Option<Batch> {
    let v = full_vtext(vtext);
    let sent = sent_from(&v, texts);
    let (cols, rows, gap_x, gap_y) = (v.copies.cols, v.copies.rows, v.copies.gap_x, v.copies.gap_y);
    if sent.is_empty() && cols * rows == 1.0 && v.count <= 1.0 && list.is_none() {
        return None;
    }
    let rows_used: Option<Vec<&Vec<String>>> = list
        .map(|l| l.list.rows.iter().enumerate().filter(|(i, _)| !l.off.as_ref().is_some_and(|o| o.contains(i))).map(|(_, r)| r).collect());
    let per_grid = cols * rows;
    let pieces = match &rows_used {
        Some(r) => r.len().min(CAP_PIECES),
        None => {
            let n = if v.count != 0.0 { v.count } else { per_grid };
            crate::js::count(n, CAP_PIECES)
        }
    };
    let csv = list.map(|l| &l.list);
    let mut errors: Vec<BatchError> = Vec::new();
    let bad = |errors: &mut Vec<BatchError>, code: &str, q: &Sent, name: &str| {
        errors.push(BatchError {
            code: code.into(),
            text: crate::js::slice16(&words_of(&q.t), 80),
            name: name.into(),
            layer: layer_of(&q.t),
        });
    };
    let (mut uses_serial, mut uses_date, mut uses_time) = (false, false, false);
    for q in &sent {
        match q.as_.as_str() {
            "serial" => uses_serial = true,
            "date" => uses_date = true,
            "time" => uses_time = true,
            "column" => {
                let col = q.column.clone().unwrap_or_default();
                if list.is_none() {
                    bad(&mut errors, "vt-nolist", q, &col);
                } else if column_of(csv, &col) < 0 {
                    bad(&mut errors, "vt-column", q, &col);
                }
            }
            _ => {
                for name in names_in(&words_of(&q.t)) {
                    let l = low(&name);
                    if l == "serial" {
                        uses_serial = true;
                    } else if l == "date" {
                        uses_date = true;
                    } else if l == "time" {
                        uses_time = true;
                    } else if column_of(csv, &name) < 0 {
                        bad(&mut errors, if list.is_some() { "vt-unknown" } else { "vt-nolist" }, q, &name);
                    }
                }
            }
        }
    }
    if pieces == 0 {
        errors.push(BatchError { code: "vt-norows".into(), text: String::new(), name: String::new(), layer: String::new() });
    }
    let date = format_date(now, &v.date);
    let time = format_time(now, &v.time);
    let mut values = Vec::new();
    for k in 0..pieces {
        let serial = serial_text(&v.serial, crate::js::f(k));
        let row = rows_used.as_ref().and_then(|r| r.get(k).copied());
        let cell_of = |name: &str, else_: &str| -> String {
            match (usize::try_from(column_of(csv, name)), row) {
                (Ok(i), Some(r)) => r.get(i).cloned().unwrap_or_default(),
                _ => else_.to_string(),
            }
        };
        let mut words = Vec::new();
        for q in &sent {
            let w = words_of(&q.t);
            words.push(match q.as_.as_str() {
                "serial" => serial.clone(),
                "date" => date.clone(),
                "time" => time.clone(),
                "column" => cell_of(&q.column.clone().unwrap_or_default(), &w),
                _ => {
                    // one pass only: what a cell holds is never looked into again
                    let mut out = String::new();
                    let mut at = 0usize;
                    for (s, e, name) in name_matches(&w) {
                        out.push_str(w.get(at..s).unwrap_or(""));
                        let l = low(&name);
                        out.push_str(&if l == "serial" {
                            serial.clone()
                        } else if l == "date" {
                            date.clone()
                        } else if l == "time" {
                            time.clone()
                        } else {
                            cell_of(&name, w.get(s..e).unwrap_or(""))
                        });
                        at = e;
                    }
                    out.push_str(w.get(at..).unwrap_or(""));
                    out
                }
            });
        }
        values.push(PieceValue { serial, words });
    }
    let beds = crate::js::count((crate::js::f(pieces) / (cols * rows)).ceil(), usize::MAX).max(1);
    let (first, last) = if uses_serial && pieces > 0 {
        (values.first().map(|v| v.serial.clone()).unwrap_or_default(), values.last().map(|v| v.serial.clone()).unwrap_or_default())
    } else {
        (String::new(), String::new())
    };
    Some(Batch {
        sent,
        values,
        pieces,
        cols,
        rows,
        gap_x,
        gap_y,
        beds,
        errors,
        uses_serial,
        first,
        last,
        next: v.serial.start + v.serial.step * crate::js::f(pieces),
        date: if uses_date { date } else { String::new() },
        time: if uses_time { time } else { String::new() },
    })
}

/// The `batch` summary `planBatch` puts on a batched plan.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchInfo {
    pub pieces: usize,
    pub beds: usize,
    /// `{ first, last, next }`, only when a burned text carries the serial number.
    pub serial: Option<(String, String, f64)>,
    pub comments: Vec<String>,
}
/// What `planBatch` returns as `plan`: the plan, the (bed, beds) mark of the operations that start a later bed, and the summary.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchPlan {
    pub plan: Plan,
    pub op_beds: Vec<Option<(usize, usize)>>,
    pub batch: Option<BatchInfo>,
}
impl BatchPlan {
    /// The JS result object of `plan`.
    pub fn to_json(&self) -> Value {
        let mut v = self.plan.to_json();
        if let Some(ops) = v.get_mut("ops").and_then(Value::as_array_mut) {
            for (op, mark) in ops.iter_mut().zip(&self.op_beds) {
                if let (Some((b, n)), Some(o)) = (mark, op.as_object_mut()) {
                    o.insert("bed".into(), json!(b));
                    o.insert("beds".into(), json!(n));
                }
            }
        }
        if let (Some(b), Some(o)) = (&self.batch, v.as_object_mut()) {
            let mut bo = Map::new();
            bo.insert("pieces".into(), json!(b.pieces));
            bo.insert("beds".into(), json!(b.beds));
            if let Some((f, l, n)) = &b.serial {
                bo.insert("first".into(), json!(f));
                bo.insert("last".into(), json!(l));
                bo.insert("next".into(), jv::num(*n));
            }
            bo.insert("comments".into(), json!(b.comments));
            o.insert("batch".into(), Value::Object(bo));
        }
        v
    }
}
/// What `planBatch` returns.
#[derive(Debug, Clone, PartialEq)]
pub enum Planned {
    /// `{ pending: true }`: the letters are still loading.
    Pending,
    /// `{ plan, beds, cells }`.
    Done { plan: Box<BatchPlan>, beds: Vec<Plan>, cells: Vec<Box2> },
}

fn moved_path(path: &Value, dx: f64, dy: f64) -> Value {
    Value::Array(
        jv::arr(Some(path))
            .iter()
            .map(|p| {
                let mut o = p.as_object().cloned().unwrap_or_default();
                o.insert("x".into(), jv::num(jv::n(p, "x") + dx));
                o.insert("y".into(), jv::num(jv::n(p, "y") + dy));
                Value::Object(o)
            })
            .collect(),
    )
}
fn with_key(v: &Value, k: &str, x: Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    o.insert(k.into(), x);
    Value::Object(o)
}
fn shifted_shape(s: &Value, dx: f64, dy: f64) -> Value {
    with_key(s, "loops", Value::Array(jv::arr(s.get("loops")).iter().map(|p| moved_path(p, dx, dy)).collect()))
}
fn pt_of(p: &Value) -> Pt {
    let b = jv::as_num(p.get("b")).filter(|x| !x.is_nan()).unwrap_or(0.0);
    Pt { x: jv::n(p, "x"), y: jv::n(p, "y"), b }
}
fn key_part(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => cj::to_js_string(x),
    }
}
fn push_warnings(p: &mut Plan, off: &[Value]) {
    p.warnings.extend(off.iter().cloned());
}
fn at2(s: &Value, dx: f64, dy: f64) -> Value {
    let a = jv::arr(s.get("at"));
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    with_key(s, "at", json!([jv::num(g(0) + dx), jv::num(g(1) + dy)]))
}

/// `planBatch(job, input, batch, shapesOf, makePlan)`: `shapes_of(text, words)` gives the letters' shapes (`{ layer, loops, closed }` in
/// the input's mm) or `None` while they are loading; `make_plan(job, input)` is the planner.
pub fn plan_batch(
    job: &Value,
    input: &Value,
    batch: &Batch,
    shapes_of: &mut dyn FnMut(&Value, &str) -> Option<Vec<Value>>,
    make_plan: &mut dyn FnMut(&Value, &Value) -> Plan,
) -> Planned {
    let mut texts: Vec<Vec<Value>> = Vec::new();
    let mut pending = false;
    for value in &batch.values {
        let mut mine = Vec::new();
        for (i, q) in batch.sent.iter().enumerate() {
            match shapes_of(&q.t, value.words.get(i).map_or("", String::as_str)) {
                Some(s) => mine.extend(s),
                None => pending = true,
            }
        }
        texts.push(mine);
    }
    let active: HashSet<String> = jv::arr(job.get("layers"))
        .iter()
        .filter(|l| l.get("mode").and_then(Value::as_str) != Some("off"))
        .filter_map(|l| l.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    let is_active = |layer: &Value| layer.as_str().is_some_and(|s| active.contains(s));
    let mut off: Vec<Value> = Vec::new();
    let mut seen_off: HashSet<String> = HashSet::new();
    for q in &batch.sent {
        let layer = layer_of(&q.t);
        if !active.contains(&layer) && seen_off.insert(layer.clone()) {
            off.push(json!({ "code": "vt-layeroff", "layer": layer }));
        }
    }
    let whole = |p: Plan| Planned::Done {
        plan: Box::new(BatchPlan { op_beds: vec![None; p.ops.len()], plan: p.clone(), batch: None }),
        beds: vec![p],
        cells: Vec::new(),
    };
    if batch.pieces == 1 && batch.cols * batch.rows == 1.0 && !batch.sent.iter().any(|q| active.contains(&layer_of(&q.t))) {
        let mut p = make_plan(job, input);
        push_warnings(&mut p, &off);
        return whole(p);
    }
    if pending {
        return Planned::Pending;
    }
    let still: Vec<Value> = jv::arr(input.get("shapes"))
        .iter()
        .filter(|s| matches!(s, Value::Object(_) | Value::Array(_)) && s.get("loops").is_some_and(Value::is_array))
        .cloned()
        .collect();
    let pictures: Vec<Value> = jv::arr(input.get("pictures")).to_vec();
    let tol = job.get("machine").and_then(|m| jv::as_num(m.get("tol"))).unwrap_or(0.01);
    let mut bx: Option<Box2> = None;
    let mut grow = |b: Box2| {
        bx = Some(match bx {
            Some(o) => Box2 {
                x0: crate::js::min(o.x0, b.x0),
                y0: crate::js::min(o.y0, b.y0),
                x1: crate::js::max(o.x1, b.x1),
                y1: crate::js::max(o.y1, b.y1),
            },
            None => b,
        });
    };
    for list in std::iter::once(&still).chain(texts.iter()) {
        for s in list {
            if s.get("layer").is_some_and(is_active) {
                for p in jv::arr(s.get("loops")) {
                    if let Some(a) = p.as_array().filter(|a| a.len() >= 2) {
                        let pts: Vec<Pt> = a.iter().map(pt_of).collect();
                        let closed = s.get("closed") != Some(&Value::Bool(false));
                        grow(g::bounds(&g::flatten(&pts, closed, tol)));
                    }
                }
            }
        }
    }
    for p in &pictures {
        if p.get("layer").is_some_and(is_active) {
            let (x, y, w, h) = (jv::n(p, "x"), jv::n(p, "y"), jv::n(p, "w"), jv::n(p, "h"));
            grow(Box2 { x0: x, y0: y, x1: x + w, y1: y + h });
        }
    }
    let Some(bx) = bx else {
        let mut shapes = still.clone();
        shapes.extend(texts.iter().flatten().cloned());
        let mut p = make_plan(job, &with_key(input, "shapes", Value::Array(shapes)));
        push_warnings(&mut p, &off);
        return whole(p);
    };
    let (w, h) = (bx.x1 - bx.x0, bx.y1 - bx.y0);
    let per = crate::js::count(batch.cols * batch.rows, usize::MAX);
    let offsets: Vec<(f64, f64)> = (0..per)
        .map(|k| {
            let kf = crate::js::f(k);
            ((kf % batch.cols) * (w + batch.gap_x), -(kf / batch.cols).floor() * (h + batch.gap_y))
        })
        .collect();
    let gw = batch.cols * w + (batch.cols - 1.0) * batch.gap_x;
    let gh = batch.rows * h + (batch.rows - 1.0) * batch.gap_y;
    let frame = json!({ "x0": jv::num(bx.x0), "y0": jv::num(bx.y1 - gh), "x1": jv::num(bx.x0 + gw), "y1": jv::num(bx.y1) });
    let mut beds: Vec<Plan> = Vec::new();
    for b in 0..batch.beds {
        let (mut shapes, mut pics, mut starts, mut tab_at) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for k in 0..per {
            let piece = b.saturating_mul(per).saturating_add(k);
            if piece >= batch.pieces {
                break;
            }
            let (dx, dy) = offsets.get(k).copied().unwrap_or((0.0, 0.0));
            for s in still.iter().chain(texts.get(piece).map_or(&[][..], Vec::as_slice)) {
                shapes.push(shifted_shape(s, dx, dy));
            }
            for p in &pictures {
                pics.push(with_key(&with_key(p, "x", jv::num(jv::n(p, "x") + dx)), "y", jv::num(jv::n(p, "y") + dy)));
            }
            for s in jv::arr(job.get("starts")) {
                starts.push(at2(s, dx, dy));
            }
            for s in jv::arr(job.get("tabAt")) {
                tab_at.push(at2(s, dx, dy));
            }
        }
        let mut j = job.clone();
        if jv::truthy(job.get("starts")) {
            j = with_key(&j, "starts", Value::Array(starts));
        }
        if jv::truthy(job.get("tabAt")) {
            j = with_key(&j, "tabAt", Value::Array(tab_at));
        }
        let mut inp = with_key(input, "shapes", Value::Array(shapes));
        inp = with_key(&inp, "pictures", Value::Array(pics));
        inp = with_key(&inp, "frame", frame.clone());
        beds.push(make_plan(&j, &inp));
    }
    let mut warnings: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for w in off.iter().chain(beds.iter().flat_map(|p| p.warnings.iter())) {
        let key = [key_part(w.get("code")), key_part(w.get("layer")), key_part(w.get("name")), key_part(w.get("pass"))].join("|");
        if seen.insert(key) {
            warnings.push(w.clone());
        }
    }
    let m = job.get("machine").unwrap_or(&Value::Null);
    let turn: Option<&str> =
        if jv::truthy(m.get("rotary")) { m.get("rotary").and_then(|r| r.get("axis")).and_then(Value::as_str) } else { None };
    let (bed_w, bed_h) = (jv::n(m, "bedW"), jv::n(m, "bedH"));
    if per > 1 && ((turn != Some("x") && bed_w > 0.0 && gw > bed_w + 1e-6) || (turn != Some("y") && bed_h > 0.0 && gh > bed_h + 1e-6)) {
        warnings.push(json!({ "code": "copies-bed", "w": jv::num(gw), "h": jv::num(gh), "stop": true }));
    }
    let mut ops = Vec::new();
    let mut op_beds = Vec::new();
    for (b, p) in beds.iter().enumerate() {
        for (i, op) in p.ops.iter().enumerate() {
            if b > 0 && i == 0 {
                let mut o = op.clone();
                o.pause = true;
                ops.push(o);
                op_beds.push(Some((b.saturating_add(1), batch.beds)));
            } else {
                ops.push(op.clone());
                op_beds.push(None);
            }
        }
    }
    let Some(first_bed) = beds.first() else { return Planned::Pending };
    let mut stats = first_bed.stats.clone();
    for p in beds.iter().skip(1) {
        stats.burn += p.stats.burn;
        stats.travel += p.stats.travel;
        stats.time += p.stats.time;
        stats.paths += p.stats.paths;
        stats.moves += p.stats.moves;
        stats.passes += p.stats.passes;
        if let Some((lo, hi)) = p.stats.z_low_high {
            stats.z_low_high = Some(match stats.z_low_high {
                Some((a, b)) => (crate::js::min(a, lo), crate::js::max(b, hi)),
                None => (f64::NAN, f64::NAN),
            });
        }
    }
    let mut comments = vec![format!(
        "pieces {} on {} bed(s), {} x {} per bed",
        batch.pieces,
        batch.beds,
        cj::num_to_string(batch.cols),
        cj::num_to_string(batch.rows)
    )];
    let numbered = batch.pieces > 0 && batch.sent.iter().any(|q| q.serial && active.contains(&layer_of(&q.t)));
    if numbered {
        comments.push(format!("serial {} to {}", batch.first, batch.last));
    }
    if !batch.date.is_empty() {
        comments.push(format!("date {}", batch.date));
    }
    if !batch.time.is_empty() {
        comments.push(format!("time {}", batch.time));
    }
    let mut plan = first_bed.clone();
    plan.ops = ops;
    plan.stats = stats;
    plan.warnings = warnings;
    let info = BatchInfo {
        pieces: batch.pieces,
        beds: batch.beds,
        serial: numbered.then(|| (batch.first.clone(), batch.last.clone(), batch.next)),
        comments,
    };
    let cells = offsets.iter().map(|&(dx, dy)| Box2 { x0: bx.x0 + dx, y0: bx.y0 + dy, x1: bx.x1 + dx, y1: bx.y1 + dy }).collect();
    Planned::Done { plan: Box::new(BatchPlan { plan, op_beds, batch: Some(info) }), beds, cells }
}
