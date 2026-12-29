//! work-status.js `readStatusFile` / `jsonRows` and the CSV reader of interop/tabular.js they stand on (BimCraft 0.17.0): a status file of an
//! outside system, as text or bytes, read into `{ kind, columns, rows: [{ line, cells }] }`. A workbook (xlsx, a zip) needs the zip reader
//! `readXlsx` and is refused here with the code `xlsx`.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Map, Value as J, json};

use crate::js::slice16;
use crate::jsv::{jstr, sval};

pub const LIMIT_BYTES: usize = 64 * 1024 * 1024;
pub const LIMIT_ROWS: usize = 200_000;
pub const LIMIT_COLS: usize = 512;
pub const MAX_ROWS: usize = 100_000;

/// The input of `readStatusFile`: a string, or the bytes of a file.
pub enum StatusInput<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

fn is_ctrl(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{2028}' | '\u{2029}')
}
/// `clean(v, n)`: control characters to spaces, runs of white space to one space, trimmed, at most `n` UTF-16 units.
pub fn clean(v: &str, n: usize) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in v.chars() {
        let c = if is_ctrl(c) { ' ' } else { c };
        if cc_cad::js::is_ws(c) {
            pending = true;
        } else {
            if pending && !out.is_empty() {
                out.push(' ');
            }
            pending = false;
            out.push(c);
        }
    }
    slice16(&out, n)
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}
/// `readCsv(input)`: `(rows, delimiter)`; Err is the code (`too_big`, `too_wide`, `too_long`).
pub fn read_csv(input: &str) -> Result<(Vec<Vec<String>>, char), String> {
    if utf16_len(input) > LIMIT_BYTES {
        return Err("too_big".into());
    }
    let s = input.strip_prefix('\u{feff}').unwrap_or(input);
    let head: String = s
        .chars()
        .scan(0usize, |u, c| {
            *u += c.len_utf16();
            (*u <= 8000).then_some(c)
        })
        .collect();
    let count = |d: char| -> usize {
        let (mut n, mut q) = (0, false);
        for ch in head.chars() {
            if ch == '"' {
                q = !q;
            } else if !q && ch == d {
                n += 1;
            }
        }
        n
    };
    let mut best = (',', count(','));
    for d in [';', '\t'] {
        let c = count(d);
        if c > best.1 {
            best = (d, c);
        }
    }
    let delimiter = if best.1 > 0 { best.0 } else { ',' };
    let chars: Vec<char> = s.chars().collect();
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut row, mut cell, mut q, mut i) = (Vec::<String>::new(), String::new(), false, 0usize);
    let n = chars.len();
    fn end_cell(row: &mut Vec<String>, cell: &mut String) -> Result<(), String> {
        row.push(std::mem::take(cell));
        if row.len() > LIMIT_COLS { Err("too_wide".into()) } else { Ok(()) }
    }
    fn end_row(row: &mut Vec<String>, cell: &mut String, rows: &mut Vec<Vec<String>>) -> Result<(), String> {
        end_cell(row, cell)?;
        if row.len() > 1 || row.first().is_some_and(|c| !c.is_empty()) {
            rows.push(std::mem::take(row));
        } else {
            row.clear();
        }
        if rows.len() > LIMIT_ROWS { Err("too_long".into()) } else { Ok(()) }
    }
    while i < n {
        let ch = chars[i];
        if q {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 2;
                    continue;
                }
                q = false;
                i += 1;
                continue;
            }
            cell.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' && cell.is_empty() {
            q = true;
            i += 1;
            continue;
        }
        if ch == delimiter {
            end_cell(&mut row, &mut cell)?;
            i += 1;
            continue;
        }
        if ch == '\r' {
            end_row(&mut row, &mut cell, &mut rows)?;
            i += if chars.get(i + 1) == Some(&'\n') { 2 } else { 1 };
            continue;
        }
        if ch == '\n' {
            end_row(&mut row, &mut cell, &mut rows)?;
            i += 1;
            continue;
        }
        cell.push(ch);
        i += 1;
    }
    if !cell.is_empty() || !row.is_empty() {
        end_row(&mut row, &mut cell, &mut rows)?;
    }
    Ok((rows, delimiter))
}

/// JS `Object.entries` order: the keys that are array indexes (ascending), then the rest as they were added.
pub fn js_entries(m: &Map<String, J>) -> Vec<(&String, &J)> {
    let idx = |k: &str| -> Option<u64> {
        (k == "0" || (!k.starts_with('0') && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())))
            .then(|| k.parse::<u64>().ok())
            .flatten()
            .filter(|n| *n < 4_294_967_295)
    };
    let mut a: Vec<(u64, &String, &J)> = m.iter().filter_map(|(k, v)| idx(k).map(|n| (n, k, v))).collect();
    a.sort_by_key(|x| x.0);
    let mut out: Vec<(&String, &J)> = a.into_iter().map(|(_, k, v)| (k, v)).collect();
    out.extend(m.iter().filter(|(k, _)| idx(k).is_none()));
    out
}

/// `jsonRows(text)`.
pub fn json_rows(text: &str) -> Result<J, String> {
    let data: J = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(|_| "json".to_string())?;
    let (list, keyed): (Vec<(Option<String>, J)>, bool) = match &data {
        J::Array(a) => (a.iter().map(|v| (None, v.clone())).collect(), false),
        J::Object(m) => (js_entries(m).into_iter().map(|(k, v)| (Some(k.clone()), v.clone())).collect(), true),
        _ => return Err("json".into()),
    };
    if list.len() > MAX_ROWS {
        return Err("too_long".into());
    }
    let mut cols: Vec<String> = vec![];
    let mut rows: Vec<J> = vec![];
    for (i, (id, v)) in list.iter().enumerate() {
        let Some(o) = v.as_object() else { continue };
        let mut cells = Map::new();
        if keyed {
            cells.insert("id".into(), jstr(&clean(id.as_deref().unwrap_or(""), 255)));
            if !cols.iter().any(|c| c == "id") {
                cols.push("id".into());
            }
        }
        for (k, x) in js_entries(o) {
            if matches!(x, J::Array(_) | J::Object(_)) {
                continue;
            }
            let name = if keyed && k == "id" { "id (value)".to_string() } else { clean(k, 120) };
            if name.is_empty() {
                continue;
            }
            cells.insert(name.clone(), jstr(&clean(&sval(Some(x)), 255)));
            if !cols.contains(&name) {
                cols.push(name);
            }
        }
        rows.push(json!({ "line": i + 1, "cells": cells }));
    }
    cols.truncate(200);
    Ok(json!({ "kind": "json", "columns": cols, "rows": rows }))
}

/// `readStatusFile(input, name)`: Err is the code (`too_big`, `json`, `too_long`, `empty`, `header`, `too_wide`, `xlsx` = a workbook, not read here).
pub fn read_status_file(input: StatusInput, name: &str) -> Result<J, String> {
    let (bytes, len) = match &input {
        StatusInput::Text(s) => (None, utf16_len(s)),
        StatusInput::Bytes(b) => (Some(*b), b.len()),
    };
    if len > LIMIT_BYTES {
        return Err("too_big".into());
    }
    let is_zip = bytes.is_some_and(|b| b.len() > 3 && b[0] == 0x50 && b[1] == 0x4b);
    if is_zip {
        return Err("xlsx".into());
    }
    let text: String = match &input {
        StatusInput::Text(s) => (*s).to_string(),
        StatusInput::Bytes(b) => {
            let t = String::from_utf8_lossy(b).into_owned();
            t.strip_prefix('\u{feff}').map_or(t.clone(), str::to_string)
        }
    };
    let ends_json = name.len() >= 5 && name.is_char_boundary(name.len() - 5) && name[name.len() - 5..].eq_ignore_ascii_case(".json");
    let first = slice16(&text, 100);
    let looks = first.strip_prefix('\u{feff}').unwrap_or(&first).trim_start_matches(cc_cad::js::is_ws).starts_with(['[', '{']);
    if ends_json || looks {
        return json_rows(&text);
    }
    let (sheet, _) = read_csv(&text)?;
    if sheet.is_empty() {
        return Err("empty".into());
    }
    let at = sheet.iter().position(|r| r.iter().filter(|c| !clean(c, 255).is_empty()).count() > 1).ok_or("header")?;
    let head: Vec<String> = sheet[at].iter().map(|c| clean(c, 120)).collect();
    let mut rows: Vec<J> = vec![];
    let mut i = at + 1;
    while i < sheet.len() && rows.len() < MAX_ROWS {
        let r = &sheet[i];
        let mut cells = Map::new();
        let mut any = false;
        for (c, h) in head.iter().enumerate() {
            if h.is_empty() || cells.contains_key(h) {
                continue;
            }
            let mut v = clean(r.get(c).map_or("", String::as_str), 255);
            let b = v.as_bytes();
            if b.len() >= 2 && b[0] == b'\'' && matches!(b[1], b'=' | b'+' | b'-' | b'@') {
                v.remove(0);
            }
            if !v.is_empty() {
                any = true;
            }
            cells.insert(h.clone(), jstr(&v));
        }
        if any {
            rows.push(json!({ "line": i + 1, "cells": cells }));
        }
        i += 1;
    }
    let mut cols: Vec<&String> = vec![];
    for h in head.iter().filter(|h| !h.is_empty()) {
        if !cols.contains(&h) {
            cols.push(h);
        }
    }
    Ok(json!({ "kind": "csv", "columns": cols, "rows": rows }))
}
