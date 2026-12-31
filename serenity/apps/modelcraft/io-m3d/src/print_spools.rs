//! print-spools.js (0.16 MW.1446): the person's own filament spools and the colours of a 3MF. DOM-free. A spool is
//! `{ id, name, maker, material, color '#rrggbb' }`; the list is the person's own, read as untrusted input.
//!
//!   [`clean_spools`] (at most 1,000 lines; a line with a bad colour is dropped) · [`spools_csv`] (BOM, CRLF, a `'` before a
//!   formula cell) · [`read_spools_csv`] · [`spool_color`] · [`lab_of`] / [`delta_e2000`] / [`color_gap`] (CIEDE2000) ·
//!   [`nearest`] (`same` / `close` / `far`) · [`snap_colors`]
//!
//! Untrusted values are `serde_json::Value`s and are read as the JS reads them (`String(x)`, `typeof`). Differences: `toLowerCase`
//! is Rust's (the same for every letter a column head holds); the CSV scanner walks code points where the JS walks UTF-16 units
//! (the same text comes out).

use std::collections::HashMap;

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use serde_json::Value;

pub const SNAP_LIMIT: f64 = 6.0;
pub const SAME_LIMIT: f64 = 1.0;
pub const SPOOL_MAX: usize = 1000;
const NAME_MAX: usize = 80;
const TAG_MAX: usize = 40;

/// One cleaned spool.
#[derive(Debug, Clone, PartialEq)]
pub struct Spool {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub material: String,
    pub color: String,
}

/// `String(v)` of a JSON value (`null` is the empty string, as `String(v ?? '')`).
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn is_hex6(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `spoolColor(v)`: '#rrggbb', 'rrggbb' or 'r,g,b' (0…255) → '#rrggbb' in lower case, else None.
pub fn spool_color(v: &Value) -> Option<String> {
    spool_color_str(js::trim(&js_string(v)))
}

fn spool_color_str(s: &str) -> Option<String> {
    let body = s.strip_prefix('#').unwrap_or(s);
    if is_hex6(body) {
        return Some(format!("#{}", body.to_lowercase()));
    }
    // ^(\d{1,3})\s*[,;]\s*(\d{1,3})\s*[,;]\s*(\d{1,3})$
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = [0u32; 3];
    for (k, slot) in out.iter_mut().enumerate() {
        let d0 = i;
        while cs.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        let n = i - d0;
        if !(1..=3).contains(&n) {
            return None;
        }
        *slot = cs.get(d0..i)?.iter().collect::<String>().parse().ok()?;
        while cs.get(i).is_some_and(|c| js::is_ws(*c)) {
            i += 1;
        }
        if k < 2 {
            if !matches!(cs.get(i), Some(',') | Some(';')) {
                return None;
            }
            i += 1;
            while cs.get(i).is_some_and(|c| js::is_ws(*c)) {
                i += 1;
            }
        }
    }
    if i != cs.len() || out.iter().any(|x| *x > 255) {
        return None;
    }
    Some(format!("#{:02x}{:02x}{:02x}", out[0], out[1], out[2]))
}

/// `word(v, max)`: a string or number as one line of text (control characters and white space runs become one space).
fn word(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        _ => String::new(),
    };
    let mut out = String::new();
    let mut in_run = false;
    for c in s.chars() {
        if (c as u32) <= 0x1f || c == '\u{7f}' || js::is_ws(c) {
            if !in_run {
                out.push(' ');
                in_run = true;
            }
        } else {
            out.push(c);
            in_run = false;
        }
    }
    js::slice16(js::trim(&out), max)
}

/// `cleanSpools(v)`: the list made safe.
pub fn clean_spools(v: &Value) -> Vec<Spool> {
    let Some(list) = v.as_array() else { return Vec::new() };
    let mut out: Vec<Spool> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    let mut next = 1u64;
    for x in list {
        if out.len() >= SPOOL_MAX {
            break;
        }
        let color = match x {
            Value::Object(o) => o.get("color").and_then(spool_color),
            _ => None,
        };
        let Some(color) = color else { continue };
        let mut id = match x.get("id") {
            Some(Value::String(s))
                if (1..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') =>
            {
                s.clone()
            }
            _ => String::new(),
        };
        while id.is_empty() || ids.contains(&id) {
            id = format!("s{next}");
            next += 1;
        }
        ids.push(id.clone());
        let name = word(x.get("name"), NAME_MAX);
        out.push(Spool {
            id,
            name: if name.is_empty() { color.clone() } else { name },
            maker: word(x.get("maker"), TAG_MAX),
            material: word(x.get("material"), TAG_MAX),
            color,
        });
    }
    out
}

/// `spoolsCsv(list, head)`: CSV text; `head` = the four column words [name, color, maker, material].
pub fn spools_csv(list: &Value, head: &[&str]) -> String {
    fn cell(v: &str) -> String {
        let mut s = v.to_string();
        if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            s.insert(0, '\'');
        }
        if s.contains(['"', ',', ';', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    }
    let mut lines: Vec<Vec<String>> = vec![head.iter().map(|s| (*s).to_string()).collect()];
    for s in clean_spools(list) {
        lines.push(vec![s.name, s.color, s.maker, s.material]);
    }
    let body: Vec<String> = lines.iter().map(|r| r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",")).collect();
    format!("\u{feff}{}\r\n", body.join("\r\n"))
}

/// Cells of CSV text; the separator is the one the first line holds more of outside quotes.
fn cells(text: &str) -> Vec<Vec<String>> {
    let s: Vec<char> = text.strip_prefix('\u{feff}').unwrap_or(text).chars().collect();
    let (mut commas, mut semis, mut q) = (0usize, 0usize, false);
    for c in &s {
        if *c == '"' {
            q = !q;
        } else if !q && (*c == '\n' || *c == '\r') {
            if commas > 0 || semis > 0 {
                break;
            }
        } else if !q && *c == ',' {
            commas += 1;
        } else if !q && *c == ';' {
            semis += 1;
        }
    }
    let sep = if semis > commas { ';' } else { ',' };
    let mut rows: Vec<Vec<String>> = Vec::new();
    let (mut row, mut cur) = (Vec::<String>::new(), String::new());
    q = false;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if q {
            if c == '"' {
                if s.get(i + 1) == Some(&'"') {
                    cur.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && js::trim(&cur).is_empty() {
            q = true;
            cur.clear();
        } else if c == sep {
            row.push(std::mem::take(&mut cur));
        } else if c == '\n' || c == '\r' {
            row.push(std::mem::take(&mut cur));
            rows.push(std::mem::take(&mut row));
            if c == '\r' && s.get(i + 1) == Some(&'\n') {
                i += 1;
            }
        } else {
            cur.push(c);
        }
        if rows.len() > SPOOL_MAX + 100 {
            break;
        }
        i += 1;
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        rows.push(row);
    }
    rows.into_iter().filter(|r| r.iter().any(|c| !js::trim(c).is_empty())).collect()
}

const HEADS: [&[&str]; 4] = [&["name"], &["color", "colour", "hex", "rgb"], &["maker", "brand"], &["material", "type"]];
const KEYS: [&str; 4] = ["name", "color", "maker", "material"];

/// `readSpoolsCsv(text, head)`: the list; `head` is the app's own four column words, accepted as well as the English ones.
pub fn read_spools_csv(text: &str, head: Option<&[&str]>) -> Vec<Spool> {
    let rows = cells(text);
    let Some(first_row) = rows.first() else { return Vec::new() };
    let words: Vec<Vec<String>> = (0..4)
        .map(|i| {
            let mut w: Vec<String> = HEADS.get(i).map(|h| h.iter().map(|s| (*s).to_string()).collect()).unwrap_or_default();
            if let Some(h) = head.and_then(|h| h.get(i)).filter(|h| !h.is_empty()) {
                w.push(js::trim(h).to_lowercase());
            }
            w
        })
        .collect();
    let first: Vec<String> = first_row.iter().map(|c| js::trim(c).to_lowercase()).collect();
    let at: Vec<Option<usize>> = words.iter().map(|w| first.iter().position(|c| w.contains(c))).collect();
    let col_of = |r: &[String], i: usize| -> Value { r.get(i).map(|s| Value::String(s.clone())).unwrap_or(Value::Null) };
    let headed = match at.get(1).copied().flatten() {
        Some(i) => spool_color(&col_of(first_row, i)).is_none(),
        None => false,
    };
    let cols: Vec<Option<usize>> = if headed { at.clone() } else { (0..4).map(Some).collect() };
    let body: Vec<Vec<String>> = if headed {
        rows.iter().skip(1).cloned().collect()
    } else {
        rows.iter()
            .map(|r| {
                let joined = r.iter().skip(1).take(3).cloned().collect::<Vec<_>>().join(",");
                if spool_color(&col_of(r, 1)).is_none() && spool_color_str(js::trim(&joined)).is_some() {
                    let mut o = vec![r.first().cloned().unwrap_or_default(), joined];
                    o.extend(r.iter().skip(4).cloned());
                    o
                } else {
                    r.clone()
                }
            })
            .collect()
    };
    let value = |r: &[String], i: usize| -> String {
        let v = match cols.get(i).copied().flatten() {
            Some(c) => r.get(c).cloned().unwrap_or_default(),
            None => String::new(),
        };
        let mut it = v.chars();
        if it.next() == Some('\'') && it.next().is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r')) {
            v.chars().skip(1).collect()
        } else {
            v
        }
    };
    let list: Vec<Value> = body
        .iter()
        .map(|r| {
            let mut o = serde_json::Map::new();
            for (i, k) in KEYS.iter().enumerate() {
                o.insert((*k).to_string(), Value::String(value(r, i)));
            }
            Value::Object(o)
        })
        .collect();
    clean_spools(&Value::Array(list))
}

/// `parseInt(s, 16)`: the leading hex digits (NaN with none).
fn parse_hex_prefix(s: &str) -> f64 {
    let digits: String = s.trim_start().chars().take_while(char::is_ascii_hexdigit).collect();
    if digits.is_empty() { f64::NAN } else { digits.chars().fold(0.0, |a, c| a * 16.0 + f64::from(c.to_digit(16).unwrap_or(0))) }
}

/// `labOf(hex)`: sRGB '#rrggbb' → CIE Lab, D65.
pub fn lab_of(hex: &str) -> [f64; 3] {
    let lin: Vec<f64> = [1usize, 3, 5]
        .iter()
        .map(|k| {
            let part: String = hex.chars().skip(*k).take(2).collect();
            let c = parse_hex_prefix(&part) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).jpow(2.4) }
        })
        .collect();
    let l = |i: usize| lin.get(i).copied().unwrap_or(f64::NAN);
    let x = (0.4124564 * l(0) + 0.3575761 * l(1) + 0.1804375 * l(2)) / 0.95047;
    let y = 0.2126729 * l(0) + 0.7151522 * l(1) + 0.072175 * l(2);
    let z = (0.0193339 * l(0) + 0.119192 * l(1) + 0.9503041 * l(2)) / 1.08883;
    let f = |v: f64| if v > 216.0 / 24389.0 { v.cbrt() } else { (24389.0 / 27.0 * v + 16.0) / 116.0 };
    [116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))]
}

/// `deltaE2000(lab1, lab2)`: CIEDE2000 (kL = kC = kH = 1) as published by the CIE; angles in degrees.
pub fn delta_e2000(c1: [f64; 3], c2: [f64; 3]) -> f64 {
    let [l1, a1, b1] = c1;
    let [l2, a2, b2] = c2;
    let rad = std::f64::consts::PI / 180.0;
    let p7 = 25f64.jpow(7.0);
    let cm = (js::hypot2(a1, b1) + js::hypot2(a2, b2)) / 2.0;
    let g = 0.5 * (1.0 - (cm.jpow(7.0) / (cm.jpow(7.0) + p7)).sqrt());
    let x1 = (1.0 + g) * a1;
    let x2 = (1.0 + g) * a2;
    let cc1 = js::hypot2(x1, b1);
    let cc2 = js::hypot2(x2, b2);
    let hue = |b: f64, a: f64| if a == 0.0 && b == 0.0 { 0.0 } else { (b.jatan2(a) / rad + 360.0) % 360.0 };
    let h1 = hue(b1, x1);
    let h2 = hue(b2, x2);
    let dl = l2 - l1;
    let dc = cc2 - cc1;
    let mut dh = 0.0;
    if cc1 * cc2 != 0.0 {
        dh = h2 - h1;
        if dh > 180.0 {
            dh -= 360.0;
        } else if dh < -180.0 {
            dh += 360.0;
        }
    }
    let d_h = 2.0 * (cc1 * cc2).sqrt() * (dh / 2.0 * rad).jsin();
    let lm = (l1 + l2) / 2.0;
    let cp = (cc1 + cc2) / 2.0;
    let mut hm = h1 + h2;
    if cc1 * cc2 != 0.0 {
        hm = if (h1 - h2).abs() <= 180.0 {
            (h1 + h2) / 2.0
        } else if h1 + h2 < 360.0 {
            (h1 + h2 + 360.0) / 2.0
        } else {
            (h1 + h2 - 360.0) / 2.0
        };
    }
    let t = 1.0 - 0.17 * ((hm - 30.0) * rad).jcos() + 0.24 * (2.0 * hm * rad).jcos() + 0.32 * ((3.0 * hm + 6.0) * rad).jcos()
        - 0.2 * ((4.0 * hm - 63.0) * rad).jcos();
    let d_theta = 30.0 * (-(((hm - 275.0) / 25.0).jpow(2.0))).exp();
    let rc = 2.0 * (cp.jpow(7.0) / (cp.jpow(7.0) + p7)).sqrt();
    let sl = 1.0 + 0.015 * (lm - 50.0).jpow(2.0) / (20.0 + (lm - 50.0).jpow(2.0)).sqrt();
    let sc = 1.0 + 0.045 * cp;
    let sh = 1.0 + 0.015 * cp * t;
    let rt = -(2.0 * d_theta * rad).jsin() * rc;
    ((dl / sl).jpow(2.0) + (dc / sc).jpow(2.0) + (d_h / sh).jpow(2.0) + rt * (dc / sc) * (d_h / sh)).sqrt()
}

/// `colorGap(a, b)`: the CIEDE2000 difference of two sRGB colours '#rrggbb'.
pub fn color_gap(a: &str, b: &str) -> f64 {
    delta_e2000(lab_of(a), lab_of(b))
}

/// The word of a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Near {
    Same,
    Close,
    Far,
}

/// What [`nearest`] finds: the spool (an index into the list), the gap and its word.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    pub spool: usize,
    pub gap: f64,
    pub word: Near,
}

fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && is_hex6(c.get(1..).unwrap_or(""))
}

/// `nearest(color, spools, { limit })`: None with no spools or a colour that is not '#rrggbb'.
pub fn nearest(color: &str, spools: &[Spool], limit: f64) -> Option<Nearest> {
    if !is_hex_color(color) || spools.is_empty() {
        return None;
    }
    let lab = lab_of(color);
    let (mut spool, mut gap) = (None, f64::INFINITY);
    for (i, s) in spools.iter().enumerate() {
        let d = delta_e2000(lab, lab_of(&s.color));
        if d < gap {
            gap = d;
            spool = Some(i);
        }
    }
    // JS: `spool` stays null when every gap is NaN (a spool colour that is not hex): the result then carries a null spool
    let spool = spool?;
    let word = if gap < SAME_LIMIT {
        Near::Same
    } else if gap < limit {
        Near::Close
    } else {
        Near::Far
    };
    Some(Nearest { spool, gap, word })
}

/// What [`snap_colors`] returns: `map` {from: to} (colours that change, in order), `names` {to: spool name}, `left` (colours with
/// no spool near enough), `joined` (groups of colours that land on one spool).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapped {
    pub map: Vec<(String, String)>,
    pub names: Vec<(String, String)>,
    pub left: Vec<String>,
    pub joined: Vec<Vec<String>>,
}

/// `snapColors(list, spools, { limit, picks, all })`: `colors` are the print's colours (in order); `picks` map a colour to a spool id
/// given by hand (they win, however far); with `all` false only the picks apply.
pub fn snap_colors(colors: &[&str], spools: &[Spool], limit: f64, picks: Option<&HashMap<String, String>>, all: bool) -> Snapped {
    let mut out = Snapped::default();
    let mut by: Vec<(String, Vec<String>)> = Vec::new();
    for color in colors {
        let picked = picks.and_then(|p| p.get(*color)).filter(|id| !id.is_empty()).and_then(|id| spools.iter().find(|s| &s.id == id));
        let near = if picked.is_some() || !all { None } else { nearest(color, spools, limit) };
        let to: Option<&Spool> = match (picked, &near) {
            (Some(p), _) => Some(p),
            (None, Some(n)) if n.word != Near::Far => spools.get(n.spool),
            _ => None,
        };
        if to.is_none() && all {
            out.left.push((*color).to_string());
        }
        let end = to.map_or_else(|| (*color).to_string(), |t| t.color.clone());
        if let Some(t) = to {
            if end != *color {
                match out.map.iter_mut().find(|(k, _)| k == color) {
                    Some(e) => e.1 = end.clone(),
                    None => out.map.push(((*color).to_string(), end.clone())),
                }
            }
            if !out.names.iter().any(|(k, _)| *k == end) {
                out.names.push((end.clone(), t.name.clone()));
            }
        }
        match by.iter_mut().find(|(k, _)| *k == end) {
            Some(e) => e.1.push((*color).to_string()),
            None => by.push((end, vec![(*color).to_string()])),
        }
    }
    out.joined = by.into_iter().map(|(_, v)| v).filter(|g| g.len() > 1).collect();
    out
}
