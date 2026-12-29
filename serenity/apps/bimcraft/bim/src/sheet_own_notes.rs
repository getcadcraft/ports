//! sheet-own-notes.js (MW.222, MW.565) — general notes of your own on sheets: note sets and where they are placed, the
//! small markup (headings, numbered notes, bullets, paragraphs), `{field}` filling, text wrapping, the column layout of
//! a set (`layOutNotes`), the sheet items it draws, and calculation blocks drawn as a table (`layOutCalc`,
//! `calcItems`). No DOM (the JavaScript 0.17.0 `app/sheet-own-notes.js`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::indexing_slicing)]

use regex::Regex;
use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, is_obj, jnum, jobj, jstr, num, sval, truthy};

pub const MAX_SETS: usize = 20;
pub const MAX_SET_TEXT: usize = 8000;
pub const MAX_SET_NAME: usize = 60;
pub const MAX_COLUMNS: usize = 4;
pub const MAX_PLACED: usize = 8;
pub const COLUMN_W: f64 = 70.0;
pub const COLUMN_GAP: f64 = 4.0;
pub const MAX_CALC_SETS: usize = 20;
pub const CALC_W: f64 = 120.0;
pub const MAX_CALC_TEXT: usize = 4000;
const PT_MM: f64 = 25.4 / 72.0;

fn is_ctrl(c: char) -> bool {
    matches!(c as u32, 0..=9 | 0x0b..=0x1f | 0x7f | 0x2028 | 0x2029 | 0x202a..=0x202e | 0x2066..=0x2069)
}
fn ctrl_to_space(s: &str) -> String {
    s.chars().map(|c| if is_ctrl(c) { ' ' } else { c }).collect()
}
fn one_line(v: Option<&J>, n: usize) -> String {
    let s = ctrl_to_space(&sval(v));
    js::slice16(&s.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "), n)
}
fn nl(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}
fn finite_text(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::String(s)) if s.is_empty() => false,
        other => num(other).is_finite(),
    }
}
fn mm(v: Option<&J>, lo: f64, hi: f64) -> f64 {
    js::round(js::max(lo, js::min(hi, num(v))) * 100.0) / 100.0
}
fn id_like(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix).is_some_and(|r| (1..=4).contains(&r.len()) && r.chars().all(|c| c.is_ascii_digit()))
}
fn put_place(o: &mut Map<String, J>, raw: Option<&J>) {
    if finite_text(raw.and_then(|r| get(r, "x"))) && finite_text(raw.and_then(|r| get(r, "y"))) {
        o.insert("x".into(), jnum(mm(raw.and_then(|r| get(r, "x")), -2000.0, 4000.0)));
        o.insert("y".into(), jnum(mm(raw.and_then(|r| get(r, "y")), -2000.0, 4000.0)));
    }
}

/// `cleanSet(raw)` → `{ id, name, text, privateTo? }`.
pub fn clean_set(raw: Option<&J>) -> J {
    let id = sval(raw.and_then(|r| get(r, "id")));
    let id = if id_like(&id, "notes-") { id } else { String::new() };
    let text = ctrl_keep_nl(&nl(&sval(raw.and_then(|r| get(r, "text")))));
    let mut m = Map::new();
    m.insert("id".into(), jstr(&id));
    m.insert("name".into(), jstr(&one_line(raw.and_then(|r| get(r, "name")), MAX_SET_NAME)));
    m.insert("text".into(), jstr(&js::slice16(&text, MAX_SET_TEXT)));
    let pt = sval(raw.and_then(|r| get(r, "privateTo")));
    let ok = {
        let b = pt.as_bytes();
        !b.is_empty() && b.len() <= 12 && b[0].is_ascii_lowercase() && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    if ok {
        m.insert("privateTo".into(), jstr(&pt));
    }
    J::Object(m)
}
/// CTRL → space, but the line breaks (`\n`, 0x0a) stay.
fn ctrl_keep_nl(s: &str) -> String {
    s.chars().map(|c| if is_ctrl(c) { ' ' } else { c }).collect()
}
/// `cleanPlaced(raw)`: where the sets sit on a sheet.
pub fn clean_placed(raw: Option<&J>) -> Vec<J> {
    let Some(J::Array(a)) = raw else { return Vec::new() };
    let mut out = Vec::new();
    for p in a.iter().take(MAX_PLACED) {
        let set = sval(get(p, "set"));
        if !id_like(&set, "notes-") {
            continue;
        }
        let cols = num(get(p, "columns"));
        let cols = if cols.is_finite() && cols != 0.0 { cols } else { 1.0 };
        let mut m = Map::new();
        m.insert("set".into(), jstr(&set));
        m.insert("columns".into(), jnum(js::max(1.0, js::min(MAX_COLUMNS as f64, js::round(cols)))));
        put_place(&mut m, Some(p));
        if num(get(p, "width")) > 0.0 {
            m.insert("width".into(), jnum(mm(get(p, "width"), 20.0, 1200.0)));
        }
        if num(get(p, "from")) > 0.0 {
            m.insert("from".into(), jnum(js::round(num(get(p, "from")))));
        }
        out.push(J::Object(m));
    }
    out
}
/// `cleanSymbolPlace(raw)`: None when not an object.
pub fn clean_symbol_place(raw: Option<&J>) -> Option<J> {
    let r = raw?;
    if !matches!(r, J::Object(_) | J::Array(_)) {
        return None;
    }
    let mut m = Map::new();
    put_place(&mut m, Some(r));
    if get(r, "lines") == Some(&J::Bool(true)) {
        m.insert("lines".into(), J::Bool(true));
    }
    if get(r, "fills") == Some(&J::Bool(true)) {
        m.insert("fills".into(), J::Bool(true));
    }
    if num(get(r, "columns")) >= 1.0 {
        m.insert("columns".into(), jnum(js::min(6.0, js::round(num(get(r, "columns"))))));
    }
    Some(J::Object(m))
}
/// `cleanLegendFit(raw)` → `{ max }` or None.
pub fn clean_legend_fit(raw: Option<&J>) -> Option<J> {
    let r = raw?;
    if !matches!(r, J::Object(_) | J::Array(_)) {
        return None;
    }
    let max = if num(get(r, "max")) > 0.0 { mm(get(r, "max"), 30.0, 2000.0) } else { 0.0 };
    Some(jobj(vec![("max", jnum(max))]))
}

/// One block of the markup.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: &'static str,
    pub text: String,
    pub n: Option<usize>,
    pub gap: bool,
}
impl Block {
    pub fn json(&self) -> J {
        let mut m = Map::new();
        m.insert("type".into(), jstr(self.kind));
        if let Some(n) = self.n {
            m.insert("n".into(), jnum(n as f64));
        }
        m.insert("text".into(), jstr(&self.text));
        m.insert("gap".into(), J::Bool(self.gap));
        J::Object(m)
    }
}
fn fold_ws(s: &str) -> String {
    s.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}
/// `parseMarkup(text)`.
pub fn parse_markup(text: &str) -> Vec<Block> {
    let heading = Regex::new(r"^#{1,3} (.+)$").ok();
    let numbered = Regex::new(r"^\d{1,3}[.)] (.+)$").ok();
    let bullet = Regex::new(r"^[-*] (.+)$").ok();
    let mut out: Vec<Block> = Vec::new();
    let mut open: Option<usize> = None;
    let mut gap = false;
    let mut n = 0usize;
    let norm = nl(text);
    for raw in norm.split('\n') {
        let line = ctrl_to_space(raw);
        let body = fold_ws(&line);
        if body.is_empty() {
            open = None;
            gap = !out.is_empty();
            continue;
        }
        let cap = |re: &Option<Regex>| re.as_ref().and_then(|r| r.captures(&body)).and_then(|c| c.get(1)).map(|m| m.as_str().to_string());
        let mut push =
            |out: &mut Vec<Block>, kind: &'static str, text: String, nn: Option<usize>, gap: &mut bool, open: &mut Option<usize>| {
                out.push(Block { kind, text, n: nn, gap: *gap });
                *gap = false;
                *open = if kind == "heading" { None } else { Some(out.len() - 1) };
            };
        if let Some(t) = cap(&heading) {
            n = 0;
            push(&mut out, "heading", t, None, &mut gap, &mut open);
        } else if let Some(t) = cap(&numbered) {
            n += 1;
            push(&mut out, "num", t, Some(n), &mut gap, &mut open);
        } else if let Some(t) = cap(&bullet) {
            push(&mut out, "bullet", t, None, &mut gap, &mut open);
        } else if let Some(i) = open.filter(|i| line.starts_with(cc_cad::js::is_ws) || out[*i].kind == "para") {
            out[i].text.push(' ');
            out[i].text.push_str(&body);
        } else {
            push(&mut out, "para", body, None, &mut gap, &mut open);
        }
    }
    out
}

/// `fillFields(text, values)` → (text, unfilled names).
pub fn fill_fields(text: &str, values: Option<&J>) -> (String, Vec<String>) {
    let re = Regex::new(r"\{([a-z0-9]+(?:\.[a-z0-9]+)?)\}").ok();
    let mut unfilled = Vec::new();
    let Some(re) = re else { return (text.to_string(), unfilled) };
    let mut out = String::new();
    let mut last = 0;
    for c in re.captures_iter(text) {
        let (Some(all), Some(name)) = (c.get(0), c.get(1)) else { continue };
        out.push_str(&text[last..all.start()]);
        last = all.end();
        let v = match values {
            Some(J::Object(m)) if m.contains_key(name.as_str()) => one_line(m.get(name.as_str()), 600),
            _ => String::new(),
        };
        if v.is_empty() {
            unfilled.push(name.as_str().to_string());
            out.push_str(all.as_str());
        } else {
            out.push_str(&v);
        }
    }
    out.push_str(&text[last..]);
    (out, unfilled)
}

/// The width estimate used when no measure is given.
pub fn estimate(s: &str, size: f64, _bold: bool) -> f64 {
    js::len16(s) as f64 * size * PT_MM * 0.52
}
fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn from16(v: &[u16]) -> String {
    String::from_utf16_lossy(v)
}
/// `wrapText(text, room, size, measure, bold)`.
pub fn wrap_text(text: &str, room: f64, size: f64, measure: &dyn Fn(&str, f64, bool) -> f64, bold: bool) -> Vec<String> {
    let fits = |s: &str| measure(s, size, bold) <= room;
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for w in text.split(' ').filter(|w| !w.is_empty()) {
        let mut word = u16s(w);
        let joined = if line.is_empty() { from16(&word) } else { format!("{line} {}", from16(&word)) };
        if fits(&joined) {
            line = joined;
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        while word.len() > 1 && !fits(&from16(&word)) {
            let mut k = word.len() - 1;
            while k > 1 && !fits(&from16(&word[..k])) {
                k -= 1;
            }
            out.push(from16(&word[..k]));
            word = word[k..].to_vec();
        }
        line = from16(&word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    if out.is_empty() { vec![String::new()] } else { out }
}

fn lead_of(size: f64) -> f64 {
    size * PT_MM * 1.4
}
#[derive(Clone, Debug)]
struct Line {
    s: String,
    dx: f64,
    size: f64,
    bold: bool,
    h: f64,
    mark: Option<String>,
    gap: f64,
}
#[derive(Clone, Debug)]
struct Unit {
    gap: f64,
    lines: Vec<Line>,
    h: f64,
}
fn units(
    blocks: &[Block],
    col_width: f64,
    size: f64,
    measure: &dyn Fn(&str, f64, bool) -> f64,
    values: Option<&J>,
    unfilled: &mut Vec<String>,
) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut keep: Option<Unit> = None;
    for b in blocks {
        let (text, un) = fill_fields(&b.text, values);
        unfilled.extend(un);
        let head = b.kind == "heading";
        let sz = if head { size + 1.5 } else { size };
        let indent = match b.kind {
            "num" => 6.0,
            "bullet" => 4.0,
            _ => 0.0,
        };
        let lines: Vec<Line> = wrap_text(&text, col_width - indent, sz, measure, head)
            .into_iter()
            .enumerate()
            .map(|(i, s)| Line {
                s,
                dx: indent,
                size: sz,
                bold: head,
                h: lead_of(sz),
                mark: if i == 0 && b.kind == "num" {
                    Some(format!("{}.", b.n.unwrap_or(0)))
                } else if i == 0 && b.kind == "bullet" {
                    Some("\u{2022}".to_string())
                } else {
                    None
                },
                gap: 0.0,
            })
            .collect();
        let before = if b.gap {
            lead_of(size) * 0.7
        } else if b.kind == "num" || b.kind == "bullet" {
            0.8
        } else if head {
            1.2
        } else {
            0.8
        };
        if head {
            let k = keep.get_or_insert(Unit { gap: before, lines: Vec::new(), h: 0.0 });
            for (i, l) in lines.into_iter().enumerate() {
                let g = if i == 0 && !k.lines.is_empty() { before } else { 0.0 };
                k.lines.push(Line { gap: g, ..l });
            }
            continue;
        }
        let n = lines.len();
        let parts: Vec<Vec<Line>> = if n <= 3 {
            vec![lines]
        } else {
            let mut p = vec![lines[..2].to_vec()];
            for l in &lines[2..n - 2] {
                p.push(vec![l.clone()]);
            }
            p.push(lines[n - 2..].to_vec());
            p
        };
        for (i, part) in parts.into_iter().enumerate() {
            let gap = if i == 0 { before } else { 0.0 };
            let mut own: Vec<Line> = part.into_iter().map(|l| Line { gap: 0.0, ..l }).collect();
            if let Some(mut k) = keep.take() {
                if let Some(f) = own.first_mut() {
                    f.gap = gap;
                }
                k.lines.extend(own);
                out.push(k);
                continue;
            }
            out.push(Unit { gap, lines: own, h: 0.0 });
        }
    }
    if let Some(k) = keep {
        out.push(k);
    }
    for u in &mut out {
        u.h = u.lines.iter().fold(0.0, |a, l| a + l.gap + l.h);
    }
    out
}
fn pack(list: &[Unit], limit: f64) -> Vec<Vec<Unit>> {
    let mut cols: Vec<Vec<Unit>> = vec![Vec::new()];
    let mut used = 0.0;
    for u in list {
        let add = (if cols.last().is_some_and(|c| !c.is_empty()) { u.gap } else { 0.0 }) + u.h;
        let nonempty = cols.last().is_some_and(|c| !c.is_empty());
        if nonempty && used + add > limit + 1e-9 {
            cols.push(vec![u.clone()]);
            used = u.h;
        } else if let Some(c) = cols.last_mut() {
            c.push(u.clone());
            used += add;
        }
    }
    cols.retain(|c| !c.is_empty());
    cols
}

/// The options of `layOutNotes`.
pub struct NotesOpts<'a> {
    pub width: f64,
    pub height: f64,
    pub columns: f64,
    pub size: f64,
    pub measure: &'a dyn Fn(&str, f64, bool) -> f64,
    pub values: Option<&'a J>,
    pub skip: usize,
}
impl Default for NotesOpts<'_> {
    fn default() -> Self {
        NotesOpts { width: COLUMN_W, height: 1e6, columns: 1.0, size: 7.0, measure: &estimate, values: None, skip: 0 }
    }
}
/// `layOutNotes(set, opts)` → `{ next, more, columns: [[{ s, dx, dy, size, bold, mark? }]], colWidth, gap, height, overflow, unfilled }`.
pub fn lay_out_notes(set: Option<&J>, o: &NotesOpts) -> J {
    let c = js::round(o.columns);
    let n = js::max(1.0, js::min(MAX_COLUMNS as f64, if c.is_finite() && c != 0.0 { c } else { 1.0 })) as usize;
    let col_width = js::max(12.0, (o.width - (n as f64 - 1.0) * COLUMN_GAP) / n as f64);
    let mut unfilled = Vec::new();
    let all = units(&parse_markup(&sval(set.and_then(|s| get(s, "text")))), col_width, o.size, o.measure, o.values, &mut unfilled);
    let list: Vec<Unit> = all.into_iter().skip(o.skip).collect();
    let tallest = list.iter().fold(0.0, |a, u| js::max(a, u.h));
    let mut cols = if tallest <= o.height { pack(&list, o.height) } else { Vec::new() };
    let mut overflow = 0usize;
    if !cols.is_empty() && cols.len() <= n {
        let mut lo = tallest;
        let mut hi = if n > 1 { js::min(o.height, list.iter().fold(0.0, |a, u| a + u.gap + u.h)) } else { o.height };
        if n > 1 {
            let mut i = 0;
            while i < 40 && hi - lo > 0.05 {
                let mid = (lo + hi) / 2.0;
                if pack(&list, mid).len() <= n {
                    hi = mid;
                } else {
                    lo = mid;
                }
                i += 1;
            }
            cols = pack(&list, hi);
        }
    } else {
        let height = o.height;
        cols = pack(&list, height)
            .into_iter()
            .filter(|c| c.iter().enumerate().fold(0.0, |a, (i, u)| a + if i > 0 { u.gap } else { 0.0 } + u.h) <= height + 1e-9)
            .take(n)
            .collect();
        let taken: usize = cols.iter().map(Vec::len).sum();
        overflow = list.iter().skip(taken).map(|u| u.lines.len()).sum();
    }
    let mut used = 0.0f64;
    let columns: Vec<J> = cols
        .iter()
        .map(|c| {
            let mut lines = Vec::new();
            let mut y = 0.0;
            for (i, u) in c.iter().enumerate() {
                if i > 0 {
                    y += u.gap;
                }
                for l in &u.lines {
                    y += l.gap;
                    let mut m = Map::new();
                    m.insert("s".into(), jstr(&l.s));
                    m.insert("dx".into(), jnum(l.dx));
                    m.insert("dy".into(), jnum(y + l.size * PT_MM));
                    m.insert("size".into(), jnum(l.size));
                    m.insert("bold".into(), J::Bool(l.bold));
                    if let Some(k) = &l.mark {
                        m.insert("mark".into(), jstr(k));
                    }
                    lines.push(J::Object(m));
                    y += l.h;
                }
            }
            used = js::max(used, y);
            J::Array(lines)
        })
        .collect();
    let placed: usize = cols.iter().map(Vec::len).sum();
    let mut un: Vec<String> = Vec::new();
    for u in unfilled {
        if !un.contains(&u) {
            un.push(u);
        }
    }
    jobj(vec![
        ("next", jnum((placed + o.skip) as f64)),
        ("more", J::Bool(placed < list.len())),
        ("columns", J::Array(columns)),
        ("colWidth", jnum(col_width)),
        ("gap", jnum(COLUMN_GAP)),
        ("height", jnum(used)),
        ("overflow", jnum(overflow as f64)),
        ("unfilled", J::Array(un.iter().map(|s| jstr(s)).collect())),
    ])
}
/// `ownNotesItems(layout, { x, y })`: sheet text items; y = the top of the block.
pub fn own_notes_items(layout: &J, x: f64, y: f64) -> Vec<J> {
    let mut out = Vec::new();
    let col_w = num(get(layout, "colWidth"));
    let gap = num(get(layout, "gap"));
    if let Some(J::Array(cols)) = get(layout, "columns") {
        for (c, lines) in cols.iter().enumerate() {
            let left = x + c as f64 * (col_w + gap);
            if let J::Array(ls) = lines {
                for l in ls {
                    let (dy, dx, size) = (num(get(l, "dy")), num(get(l, "dx")), get(l, "size").cloned().unwrap_or(J::Null));
                    if let Some(mk) = get(l, "mark").filter(|m| truthy(Some(m))) {
                        out.push(jobj(vec![
                            ("t", jstr("text")),
                            ("s", mk.clone()),
                            ("x", jnum(left)),
                            ("y", jnum(y - dy)),
                            ("size", size.clone()),
                            ("align", jstr("left")),
                        ]));
                    }
                    let mut m = Map::new();
                    m.insert("t".into(), jstr("text"));
                    m.insert("s".into(), get(l, "s").cloned().unwrap_or(J::Null));
                    m.insert("x".into(), jnum(left + dx));
                    m.insert("y".into(), jnum(y - dy));
                    m.insert("size".into(), size);
                    m.insert("align".into(), jstr("left"));
                    if truthy(get(l, "bold")) {
                        m.insert("bold".into(), J::Bool(true));
                    }
                    out.push(J::Object(m));
                }
            }
        }
    }
    out
}

/// `cleanCalcSet(raw)`.
pub fn clean_calc_set(raw: Option<&J>) -> J {
    let id = sval(raw.and_then(|r| get(r, "id")));
    let id = if id_like(&id, "calc-") { id } else { String::new() };
    let text = ctrl_keep_nl(&nl(&sval(raw.and_then(|r| get(r, "text")))));
    jobj(vec![
        ("id", jstr(&id)),
        ("name", jstr(&one_line(raw.and_then(|r| get(r, "name")), MAX_SET_NAME))),
        ("text", jstr(&js::slice16(&text, MAX_CALC_TEXT))),
    ])
}
/// `cleanCalcPlaced(raw)`.
pub fn clean_calc_placed(raw: Option<&J>) -> Vec<J> {
    let Some(J::Array(a)) = raw else { return Vec::new() };
    let mut out = Vec::new();
    for p in a.iter().take(MAX_PLACED) {
        let set = sval(get(p, "set"));
        if !id_like(&set, "calc-") {
            continue;
        }
        let mut m = Map::new();
        m.insert("set".into(), jstr(&set));
        put_place(&mut m, Some(p));
        if num(get(p, "width")) > 0.0 {
            m.insert("width".into(), jnum(mm(get(p, "width"), 40.0, 1200.0)));
        }
        out.push(J::Object(m));
    }
    out
}
/// `layOutCalc(set, calc, { width, height, size, measure })` → `{ width, height, lines, rules, overflow }`.
pub fn lay_out_calc(set: Option<&J>, calc: Option<&J>, width: f64, height: f64, size: f64, measure: &dyn Fn(&str, f64, bool) -> f64) -> J {
    let w = js::max(40.0, width);
    let pad = 1.2;
    let cw = [w * 0.26, w * 0.4, w * 0.34];
    let cx = [0.0, cw[0], cw[0] + cw[1]];
    let lead = lead_of(size);
    let head = lead_of(size + 1.5);
    let mut lines: Vec<J> = Vec::new();
    let mut rules: Vec<J> = Vec::new();
    let mut y = 0.0;
    let mut overflow = 0usize;
    let line = |s: &str, dx: f64, dy: f64, sz: f64, bold: bool| {
        jobj(vec![("s", jstr(s)), ("dx", jnum(dx)), ("dy", jnum(dy)), ("size", jnum(sz)), ("bold", J::Bool(bold)), ("align", jstr("left"))])
    };
    for s in wrap_text(&sval(set.and_then(|x| get(x, "name"))), w - 2.0 * pad, size + 1.5, measure, true) {
        lines.push(line(&s, pad, y + (size + 1.5) * PT_MM, size + 1.5, true));
        y += head;
    }
    y += 0.6;
    let rows: Vec<J> = match calc.and_then(|c| get(c, "rows")) {
        Some(J::Array(r)) => r.clone(),
        _ => Vec::new(),
    };
    let mut row_rules = vec![y];
    if truthy(calc.and_then(|c| get(c, "error"))) && rows.is_empty() {
        for s in wrap_text(&sval(calc.and_then(|c| get(c, "error"))), w - 2.0 * pad, size, measure, false) {
            lines.push(line(&s, pad, y + size * PT_MM, size, false));
            y += lead;
        }
        row_rules.push(y);
    }
    for (drawn, r) in rows.iter().enumerate() {
        let is_note = get(r, "note").is_some();
        let cells: Vec<Vec<String>> = if is_note {
            vec![wrap_text(&sval(get(r, "note")), w - 2.0 * pad, size, measure, false), vec![], vec![]]
        } else {
            let third = if truthy(get(r, "error")) { format!("?  {}", sval(get(r, "error"))) } else { sval(get(r, "text")) };
            vec![
                wrap_text(&sval(get(r, "name")), cw[0] - 2.0 * pad, size, measure, false),
                wrap_text(&sval(get(r, "formula")), cw[1] - 2.0 * pad, size, measure, false),
                wrap_text(&third, cw[2] - 2.0 * pad, size, measure, false),
            ]
        };
        let h = cells.iter().map(Vec::len).max().unwrap_or(0) as f64 * lead + 1.2;
        if y + h > height + 1e-9 {
            overflow = rows.len() - drawn;
            break;
        }
        for (k, c) in cells.iter().enumerate() {
            for (i, s) in c.iter().enumerate() {
                lines.push(line(s, cx[k] + pad, y + 0.6 + (i as f64 * lead) + size * PT_MM, size, is_note));
            }
        }
        y += h;
        row_rules.push(y);
    }
    let bottom = y;
    let rule = |a: [f64; 2], b: [f64; 2], wd: f64, g: f64| {
        jobj(vec![("pts", J::Array(vec![crate::jsv::jarr_f(&a), crate::jsv::jarr_f(&b)])), ("w", jnum(wd)), ("g", jnum(g))])
    };
    for at in &row_rules {
        rules.push(rule([0.0, *at], [w, *at], 0.1, 0.4));
    }
    rules.push(rule([0.0, 0.0], [w, 0.0], 0.25, 0.0));
    rules.push(rule([0.0, bottom], [w, bottom], 0.25, 0.0));
    if rows.iter().any(|r| get(r, "note").is_none()) {
        for at in [cx[1], cx[2]] {
            rules.push(rule([at, row_rules[0]], [at, bottom], 0.1, 0.4));
        }
    }
    jobj(vec![
        ("width", jnum(w)),
        ("height", jnum(bottom)),
        ("lines", J::Array(lines)),
        ("rules", J::Array(rules)),
        ("overflow", jnum(overflow as f64)),
    ])
}
/// `calcItems(layout, { x, y })`: sheet items (line and text); y = the top of the block.
pub fn calc_items(layout: &J, x: f64, y: f64) -> Vec<J> {
    let mut out = Vec::new();
    if let Some(J::Array(rules)) = get(layout, "rules") {
        for r in rules {
            let pts: Vec<J> = match get(r, "pts") {
                Some(J::Array(p)) => p
                    .iter()
                    .map(|q| match q {
                        J::Array(v) => J::Array(vec![jnum(x + num(v.first())), jnum(y - num(v.get(1)))]),
                        other => other.clone(),
                    })
                    .collect(),
                _ => Vec::new(),
            };
            out.push(jobj(vec![
                ("t", jstr("line")),
                ("pts", J::Array(pts)),
                ("w", get(r, "w").cloned().unwrap_or(J::Null)),
                ("g", get(r, "g").cloned().unwrap_or(J::Null)),
            ]));
        }
    }
    if let Some(J::Array(ls)) = get(layout, "lines") {
        for l in ls {
            let mut m = Map::new();
            m.insert("t".into(), jstr("text"));
            m.insert("s".into(), get(l, "s").cloned().unwrap_or(J::Null));
            m.insert("x".into(), jnum(x + num(get(l, "dx"))));
            m.insert("y".into(), jnum(y - num(get(l, "dy"))));
            m.insert("size".into(), get(l, "size").cloned().unwrap_or(J::Null));
            m.insert("align".into(), jstr("left"));
            if truthy(get(l, "bold")) {
                m.insert("bold".into(), J::Bool(true));
            }
            out.push(J::Object(m));
        }
    }
    out
}
#[allow(dead_code)]
fn _u(v: &J) -> bool {
    is_obj(Some(v))
}
