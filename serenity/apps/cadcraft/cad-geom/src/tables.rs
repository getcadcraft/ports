//! tables.js (CadCraft 0.17.0, ORS.1): tables as data, the engine. A table record is always cleaned by [`clean_table`] (a file is
//! untrusted); every edit returns a new record or None when it is not possible. Cells stay JSON (a string, or an object
//! `{ s, a?, h?, c?, bg?, nb?, d?, lk?, pre?, suf? }`) as the JavaScript keeps them. `field` and `measure` are the callbacks the
//! JavaScript takes (a field's text, the width of a text). Formulas use cc-cad's expr.js port.
//!
//! The JavaScript's regular expressions are written out as scanners (ASCII letters, digits and `$`; `\b` is ASCII word edges).

use cc_cad::expr::compute;
use cc_cad::js;
use serde_json::{Map, Value};

pub const MAX_ROWS: usize = 2000;
pub const MAX_COLS: usize = 200;
pub const MAX_CELLS: usize = 40000;
pub const MAX_TEXT: usize = 2000;
pub const MAX_MERGES: usize = 5000;
pub const MAX_PIECE: usize = 8000;
pub const MAX_CHUNK: usize = 200;
pub const MAX_PIECES: usize = 400;
pub const MAX_NAME: usize = 64;
pub const ALIGNS: [&str; 9] = ["TL", "TC", "TR", "ML", "MC", "MR", "BL", "BC", "BR"];
/// `measure(text, height)`: the width of a text.
pub type Measure<'a> = &'a dyn Fn(&str, f64) -> f64;
/// `field(text, r, c)`: the text a "%<…>%" cell shows (Err: the cell shows '####').
pub type Field<'a> = &'a dyn Fn(&str, usize, usize) -> Result<String, ()>;
pub const ERR: &str = "####";
const LINE_SPACING: f64 = 5.0 / 3.0;

fn pos(v: Option<&Value>, d: f64) -> f64 {
    match v {
        Some(Value::Number(n)) => match n.as_f64() {
            Some(x) if x.is_finite() && x > 0.0 => x.min(1e9),
            _ => d,
        },
        _ => d,
    }
}
fn finite(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}
fn is_int(v: Option<&Value>) -> Option<f64> {
    finite(v).filter(|x| x.fract() == 0.0)
}
/// `str(v, max)`: `String(v ?? '')` without control characters, line ends as `\n`, cut to `max` UTF-16 units.
pub fn str_of(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    };
    str_clean(&s, max)
}
fn str_clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                out.push('\n');
            }
            _ => out.push(c),
        }
    }
    js::slice16(&out, max)
}
fn len16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}
fn color_of(v: Option<&Value>) -> Option<Value> {
    match v {
        Some(Value::Number(n)) => {
            n.as_f64().filter(|c| c.fract() == 0.0 && (0.0..=255.0).contains(c)).map(|_| v.cloned().unwrap_or(Value::Null))
        }
        Some(Value::String(s)) => {
            let b = s.as_bytes();
            (b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(u8::is_ascii_hexdigit))
                .then(|| Value::String(s.to_lowercase()))
        }
        _ => None,
    }
}
fn align_of(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|a| ALIGNS.contains(a)).map(str::to_string)
}
fn veq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (x, y) => x == y,
    }
}
fn num_v(x: f64) -> Value {
    cc_cad::num(x)
}

// ---------------------------------------------------------------------------- styles

/// One kind of row's text style.
#[derive(Clone, Debug, PartialEq)]
pub struct KindStyle {
    pub h: f64,
    pub a: String,
    pub c: Option<Value>,
    pub bg: Option<Value>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Borders {
    pub outer: bool,
    pub h: bool,
    pub v: bool,
    pub c: Option<Value>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub name: String,
    pub margin: f64,
    pub title: KindStyle,
    pub header: KindStyle,
    pub data: KindStyle,
    pub borders: Borders,
}
impl KindStyle {
    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("h".into(), num_v(self.h));
        o.insert("a".into(), self.a.clone().into());
        if let Some(c) = &self.c {
            o.insert("c".into(), c.clone());
        }
        if let Some(c) = &self.bg {
            o.insert("bg".into(), c.clone());
        }
        Value::Object(o)
    }
}
impl Style {
    pub fn to_value(&self) -> Value {
        let mut b = Map::new();
        b.insert("outer".into(), self.borders.outer.into());
        b.insert("h".into(), self.borders.h.into());
        b.insert("v".into(), self.borders.v.into());
        if let Some(c) = &self.borders.c {
            b.insert("c".into(), c.clone());
        }
        let mut o = Map::new();
        o.insert("name".into(), self.name.clone().into());
        o.insert("margin".into(), num_v(self.margin));
        o.insert("title".into(), self.title.to_value());
        o.insert("header".into(), self.header.to_value());
        o.insert("data".into(), self.data.to_value());
        o.insert("borders".into(), Value::Object(b));
        Value::Object(o)
    }
    fn of_kind(&self, k: char) -> &KindStyle {
        match k {
            't' => &self.title,
            'h' => &self.header,
            _ => &self.data,
        }
    }
}
/// `defaultStyle(h, name)`: title 4/3 of the text height, centered; header centered; data middle left.
pub fn default_style(h: Option<f64>, name: &str) -> Style {
    let hh = h.filter(|x| x.is_finite() && *x > 0.0).map_or(2.5, |x| x.min(1e9));
    Style {
        name: name.into(),
        margin: hh * 0.4,
        title: KindStyle { h: hh * 4.0 / 3.0, a: "MC".into(), c: None, bg: None },
        header: KindStyle { h: hh, a: "MC".into(), c: None, bg: None },
        data: KindStyle { h: hh, a: "ML".into(), c: None, bg: None },
        borders: Borders { outer: true, h: true, v: true, c: None },
    }
}
fn clean_kind(raw: Option<&Value>, d: &KindStyle) -> KindStyle {
    let o = raw.and_then(Value::as_object);
    let g = |k: &str| o.and_then(|m| m.get(k));
    KindStyle { h: pos(g("h"), d.h), a: align_of(g("a")).unwrap_or_else(|| d.a.clone()), c: color_of(g("c")), bg: color_of(g("bg")) }
}
/// `cleanStyle(raw, h)`.
pub fn clean_style(raw: Option<&Value>, h: f64) -> Style {
    let o = raw.and_then(Value::as_object);
    let g = |k: &str| o.and_then(|m| m.get(k));
    let d = default_style(Some(pos(g("data").and_then(|x| x.get("h")), h)), "Standard");
    let b = g("borders").and_then(Value::as_object);
    let bg = |k: &str| b.and_then(|m| m.get(k));
    let name = js::trim(&str_of(g("name"), MAX_NAME)).to_string();
    Style {
        name: if name.is_empty() { "Standard".into() } else { name },
        margin: match finite(g("margin")) {
            Some(m) if m >= 0.0 => m.min(1e9),
            _ => d.margin,
        },
        title: clean_kind(g("title"), &d.title),
        header: clean_kind(g("header"), &d.header),
        data: clean_kind(g("data"), &d.data),
        borders: Borders {
            outer: bg("outer") != Some(&Value::Bool(false)),
            h: bg("h") != Some(&Value::Bool(false)),
            v: bg("v") != Some(&Value::Bool(false)),
            c: color_of(bg("c")),
        },
    }
}

// ---------------------------------------------------------------------------- cells

/// `cleanCell(raw)`: a string, or an object with its own settings (a cell with only text is that text).
pub fn clean_cell(raw: Option<&Value>) -> Value {
    let o = match raw {
        None | Some(Value::Null) => return Value::String(String::new()),
        Some(Value::Object(o)) => o,
        Some(x) => return Value::String(str_of(Some(x), MAX_TEXT)),
    };
    let mut out = Map::new();
    out.insert("s".into(), str_of(o.get("s"), MAX_TEXT).into());
    if let Some(a) = align_of(o.get("a")) {
        out.insert("a".into(), a.into());
    }
    if let Some(h) = finite(o.get("h")).filter(|h| *h > 0.0) {
        out.insert("h".into(), num_v(h.min(1e9)));
    }
    if let Some(c) = color_of(o.get("c")) {
        out.insert("c".into(), c);
    }
    if let Some(c) = color_of(o.get("bg")) {
        out.insert("bg".into(), c);
    }
    if let Some(nb) = o.get("nb").and_then(Value::as_str) {
        let mut seen: Vec<char> = Vec::new();
        for ch in nb.to_uppercase().chars() {
            if !seen.contains(&ch) {
                seen.push(ch);
            }
        }
        let nb: String = seen.into_iter().filter(|x| "TRBL".contains(*x)).collect();
        if !nb.is_empty() {
            out.insert("nb".into(), nb.into());
        }
    }
    if let Some(d) = is_int(o.get("d")).filter(|d| (0.0..=8.0).contains(d)) {
        out.insert("d".into(), num_v(d));
    }
    if let Some(lk) = o.get("lk").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        out.insert("lk".into(), str_clean(lk, 300).into());
    }
    for k in ["pre", "suf"] {
        if let Some(s) = o.get(k).and_then(Value::as_str)
            && !s.is_empty()
            && len16(s) <= 16
            && !s.chars().any(|c| c <= '\u{1f}')
        {
            out.insert(k.into(), s.into());
        }
    }
    if out.len() == 1 { out.remove("s").unwrap_or(Value::Null) } else { Value::Object(out) }
}
/// `cellText(cell)`.
pub fn cell_text(cell: &Value) -> String {
    match cell {
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("s") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(x) => js::to_js_string(x),
        },
        _ => String::new(),
    }
}
fn cell_obj(cell: &Value) -> Map<String, Value> {
    match cell {
        Value::String(s) => {
            let mut m = Map::new();
            m.insert("s".into(), s.clone().into());
            m
        }
        Value::Object(o) => o.clone(),
        _ => Map::new(),
    }
}
fn tidy(o: Map<String, Value>) -> Value {
    clean_cell(Some(&Value::Object(o)))
}
fn own_num(cell: &Value, k: &str) -> Option<f64> {
    cell.as_object().and_then(|o| o.get(k)).and_then(Value::as_f64)
}

// ---------------------------------------------------------------------------- the record

/// A table record.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub cols: Vec<f64>,
    pub rows: Vec<f64>,
    /// one letter per row: t title, h header, d data
    pub kinds: String,
    pub cells: Vec<Vec<Value>>,
    /// `[r0, c0, r1, c1]`, inclusive
    pub merges: Vec<[usize; 4]>,
    pub style: Style,
    pub link: Option<String>,
    /// 'count' | 'extract' | 'file'
    pub note: Option<String>,
    pub legend: Option<Value>,
    /// block cells fromFileTable left empty
    pub block_cells: Option<usize>,
}
fn clean_legend(raw: Option<&Value>) -> Option<Value> {
    let o = raw?.as_object()?;
    let mut out = Map::new();
    out.insert("blocks".into(), (o.get("blocks") != Some(&Value::Bool(false))).into());
    out.insert("layers".into(), (o.get("layers") == Some(&Value::Bool(true))).into());
    out.insert("count".into(), (o.get("count") != Some(&Value::Bool(false))).into());
    let mut scope = match o.get("scope").and_then(Value::as_str) {
        Some(s @ ("window" | "objects")) => s.to_string(),
        _ => "all".to_string(),
    };
    if scope == "window" {
        match o.get("window").and_then(Value::as_array) {
            Some(w) if w.len() == 4 && w.iter().all(|x| finite(Some(x)).is_some()) => {
                out.insert("scope".into(), scope.clone().into());
                out.insert("window".into(), Value::Array(w.clone()));
                out.insert("space".into(), str_of(o.get("space"), 255).into());
                return Some(Value::Object(out));
            }
            _ => scope = "all".into(),
        }
    }
    out.insert("scope".into(), scope.into());
    Some(Value::Object(out))
}
impl Rec {
    /// The record as the JavaScript object (its key order).
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("v".into(), 1.into());
        o.insert("cols".into(), Value::Array(self.cols.iter().map(|x| num_v(*x)).collect()));
        o.insert("rows".into(), Value::Array(self.rows.iter().map(|x| num_v(*x)).collect()));
        o.insert("kinds".into(), self.kinds.clone().into());
        o.insert("cells".into(), Value::Array(self.cells.iter().map(|r| Value::Array(r.clone())).collect()));
        o.insert(
            "merges".into(),
            Value::Array(self.merges.iter().map(|m| Value::Array(m.iter().map(|x| Value::from(*x as u64)).collect())).collect()),
        );
        o.insert("style".into(), self.style.to_value());
        if let Some(l) = &self.link {
            o.insert("link".into(), l.clone().into());
        }
        if let Some(n) = &self.note {
            o.insert("note".into(), n.clone().into());
        }
        if let Some(l) = &self.legend {
            o.insert("legend".into(), l.clone());
        }
        if let Some(b) = self.block_cells {
            o.insert("blockCells".into(), Value::from(b as u64));
        }
        Value::Object(o)
    }
    fn nr(&self) -> usize {
        self.rows.len()
    }
    fn nc(&self) -> usize {
        self.cols.len()
    }
    /// `cells[r][c]` ('' outside).
    pub fn cell(&self, r: usize, c: usize) -> Value {
        self.cells.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_else(|| Value::String(String::new()))
    }
    fn set_cell_at(&mut self, r: usize, c: usize, v: Value) {
        if let Some(slot) = self.cells.get_mut(r).and_then(|row| row.get_mut(c)) {
            *slot = v;
        }
    }
    fn kind(&self, r: usize) -> char {
        self.kinds.chars().nth(r).unwrap_or('d')
    }
    fn inside(&self, r: i64, c: i64) -> bool {
        r >= 0 && c >= 0 && (r as usize) < self.nr() && (c as usize) < self.nc()
    }
    fn cell_height(&self, r: usize, c: usize) -> f64 {
        match own_num(&self.cell(r, c), "h") {
            Some(h) if h != 0.0 => h,
            _ => self.style.of_kind(self.kind(r)).h,
        }
    }
}
/// `cleanTable(raw)`: any object to a table record, or None when it is not one.
pub fn clean_table(raw: &Value) -> Option<Rec> {
    let o = raw.as_object()?;
    let (cols_in, rows_in) = (o.get("cols")?.as_array()?, o.get("rows")?.as_array()?);
    let (nc, nr) = (cols_in.len(), rows_in.len());
    if nc < 1 || nr < 1 || nc > MAX_COLS || nr > MAX_ROWS || nc * nr > MAX_CELLS {
        return None;
    }
    let style = clean_style(o.get("style"), 2.5);
    let cols: Vec<f64> = cols_in.iter().map(|w| pos(Some(w), style.data.h * 10.0)).collect();
    let rows: Vec<f64> = rows_in.iter().map(|h| pos(Some(h), style.data.h * 1.8)).collect();
    let mut kinds: String = match o.get("kinds").and_then(Value::as_str) {
        Some(k) => {
            let mut s = String::new();
            for c in k.chars() {
                if matches!(c, 't' | 'h' | 'd') {
                    s.push(c);
                } else {
                    for _ in 0..c.len_utf16() {
                        s.push('d');
                    }
                }
            }
            s.chars().take(nr).collect()
        }
        None => String::new(),
    };
    while kinds.chars().count() < nr {
        kinds.push('d');
    }
    let src = o.get("cells").and_then(Value::as_array);
    let mut cells = Vec::with_capacity(nr);
    for r in 0..nr {
        let row = src.and_then(|s| s.get(r)).and_then(Value::as_array);
        cells.push((0..nc).map(|c| clean_cell(row.and_then(|x| x.get(c)))).collect::<Vec<_>>());
    }
    let mut merges: Vec<[usize; 4]> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    if let Some(list) = o.get("merges").and_then(Value::as_array) {
        for m in list.iter().take(MAX_MERGES) {
            let Some(a) = m.as_array().filter(|a| a.len() == 4) else { continue };
            let ints: Vec<f64> = a.iter().filter_map(|x| is_int(Some(x))).collect();
            if ints.len() != 4 {
                continue;
            }
            let &[r0, c0, r1, c1] = ints.as_slice() else { continue };
            if r0 < 0.0 || c0 < 0.0 || r1 < r0 || c1 < c0 || r1 >= nr as f64 || c1 >= nc as f64 || (r0 == r1 && c0 == c1) {
                continue;
            }
            let (r0, c0, r1, c1) = (r0 as usize, c0 as usize, r1 as usize, c1 as usize);
            if (r0..=r1).any(|r| (c0..=c1).any(|c| taken.contains(&(r * nc + c)))) {
                continue;
            }
            for r in r0..=r1 {
                for c in c0..=c1 {
                    taken.insert(r * nc + c);
                }
            }
            merges.push([r0, c0, r1, c1]);
        }
    }
    let link = js::trim(&str_of(o.get("link"), MAX_NAME)).to_string();
    let note = o.get("note").and_then(Value::as_str).filter(|n| matches!(*n, "count" | "extract" | "file")).map(str::to_string);
    Some(Rec {
        cols,
        rows,
        kinds,
        cells,
        merges,
        style,
        link: (!link.is_empty()).then_some(link),
        note,
        legend: clean_legend(o.get("legend")),
        block_cells: None,
    })
}
fn recl(r: &Rec) -> Option<Rec> {
    clean_table(&r.to_value())
}

/// Options of [`new_table`].
#[derive(Clone, Debug)]
pub struct NewTable {
    pub rows: f64,
    pub cols: f64,
    pub h: f64,
    pub title: bool,
    pub header: bool,
    pub style: Option<Value>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}
impl Default for NewTable {
    fn default() -> Self {
        Self { rows: 3.0, cols: 3.0, h: 2.5, title: true, header: true, style: None, width: None, height: None }
    }
}
fn or_def(v: Option<f64>, d: f64) -> f64 {
    v.filter(|x| x.is_finite() && *x > 0.0).map_or(d, |x| x.min(1e9))
}
/// `newTable({ rows, cols, h, title, header, style, width, height })`: an empty table.
pub fn new_table(o: &NewTable) -> Option<Rec> {
    let st = clean_style(Some(&o.style.clone().unwrap_or_else(|| default_style(Some(o.h), "Standard").to_value())), o.h);
    let nrows = js::max(1.0, js::int32(o.rows)) as usize;
    let nc = js::max(1.0, js::int32(o.cols)) as usize;
    let mut kinds = String::new();
    if o.title {
        kinds.push('t');
    }
    if o.header {
        kinds.push('h');
    }
    kinds.push_str(&"d".repeat(nrows));
    let row_h = |k: char| or_def(o.height, st.of_kind(k).h * LINE_SPACING + 2.0 * st.margin * 0.5);
    let merges = if o.title && nc > 1 {
        Value::Array(vec![Value::Array(vec![0.into(), 0.into(), 0.into(), Value::from((nc - 1) as u64)])])
    } else {
        Value::Array(vec![])
    };
    let raw = serde_json::json!({
        "cols": vec![num_v(or_def(o.width, st.data.h * 12.0)); nc],
        "rows": kinds.chars().map(|k| num_v(row_h(k))).collect::<Vec<_>>(),
        "kinds": kinds, "cells": [], "merges": merges, "style": st.to_value()
    });
    clean_table(&raw)
}

/// Options of [`table_from_rows`].
#[derive(Clone, Default)]
pub struct FromRows<'a> {
    pub h: Option<f64>,
    pub header: Option<bool>,
    pub title: String,
    pub style: Option<Value>,
    pub measure: Option<Measure<'a>>,
    pub note: Option<String>,
    pub link: Option<String>,
}
fn rows_of_text(list: &Value, max_rows: usize) -> Vec<Vec<String>> {
    let Some(a) = list.as_array() else { return Vec::new() };
    a.iter()
        .take(max_rows)
        .map(|r| match r {
            Value::Array(x) => x.iter().take(MAX_COLS).map(|v| str_of(Some(v), MAX_TEXT)).collect(),
            other => vec![str_of(Some(other), MAX_TEXT)],
        })
        .collect()
}
/// `tableFromRows(list, { h, header, title, style, measure, note, link })`: a table from rows of text, columns fitted to the text.
pub fn table_from_rows(list: &Value, o: &FromRows) -> Option<Rec> {
    let h = o.h.unwrap_or(2.5);
    let header = o.header.unwrap_or(true);
    let mut rows_in = rows_of_text(list, MAX_ROWS - 1);
    let nc = rows_in.iter().map(Vec::len).max().unwrap_or(0).max(1);
    if rows_in.is_empty() {
        rows_in.push(vec![String::new()]);
    }
    let st = clean_style(Some(&o.style.clone().unwrap_or_else(|| default_style(Some(h), "Standard").to_value())), h);
    let has_title = !js::trim(&o.title).is_empty();
    let mut kinds = String::new();
    if has_title {
        kinds.push('t');
    }
    let n = rows_in.len();
    for i in 0..n {
        kinds.push(if header && i == 0 && n > 1 { 'h' } else { 'd' });
    }
    let mut cells: Vec<Value> = Vec::new();
    if has_title {
        cells.push(Value::Array(vec![str_of(Some(&Value::String(o.title.clone())), MAX_TEXT).into()]));
    }
    for r in &rows_in {
        let mut x: Vec<Value> = r.iter().map(|s| Value::String(s.clone())).collect();
        while x.len() < nc {
            x.push(Value::String(String::new()));
        }
        cells.push(Value::Array(x));
    }
    let mut raw = serde_json::json!({
        "cols": vec![num_v(st.data.h * 4.0); nc],
        "rows": kinds.chars().map(|k| num_v(st.of_kind(k).h * LINE_SPACING + st.margin)).collect::<Vec<_>>(),
        "kinds": kinds, "cells": cells,
        "merges": if has_title && nc > 1 { serde_json::json!([[0, 0, 0, nc - 1]]) } else { serde_json::json!([]) },
        "style": st.to_value()
    });
    if let Some(m) = raw.as_object_mut() {
        if let Some(n) = o.note.as_ref().filter(|s| !s.is_empty()) {
            m.insert("note".into(), n.clone().into());
        }
        if let Some(l) = o.link.as_ref().filter(|s| !s.is_empty()) {
            m.insert("link".into(), l.clone().into());
        }
    }
    let rec = clean_table(&raw)?;
    Some(fit_columns(&rec, &Eval { measure: o.measure, ..Eval::default() }, None))
}

/// The callbacks and options `evaluate`, `layout` and `fitColumns` take.
#[derive(Clone, Copy, Default)]
pub struct Eval<'a> {
    /// `field(text, r, c)`: the text a "%<…>%" cell shows (Err: the cell shows '####')
    pub field: Option<Field<'a>>,
    pub measure: Option<Measure<'a>>,
}
/// `fitColumns(rec, { measure, field, min })`: column widths that fit what each column shows.
pub fn fit_columns(rec: &Rec, e: &Eval, min: Option<f64>) -> Rec {
    let default_measure = |s: &str, h: f64| len16(s) as f64 * h * 0.75;
    let shown = display(rec, e);
    let cover = cover_of(rec);
    let nc = rec.nc();
    let mut out = rec.clone();
    out.cols = (0..nc)
        .map(|c| {
            let mut w = or_def(min, rec.style.data.h * 2.0);
            for r in 0..rec.nr() {
                if let Some(k) = cover.get(&(r * nc + c))
                    && (k.hidden || k.c1 > k.c0)
                {
                    continue;
                }
                let h = rec.cell_height(r, c);
                for line in shown.get(r).and_then(|row| row.get(c)).map(String::as_str).unwrap_or("").split('\n') {
                    let m = match e.measure {
                        Some(f) => f(line, h),
                        None => default_measure(line, h),
                    };
                    w = js::max(w, m + 2.0 * rec.style.margin);
                }
            }
            w
        })
        .collect();
    out
}

// ---------------------------------------------------------------------------- cell names and merges

/// `colName(c)`: 0 → 'A', 26 → 'AA'.
pub fn col_name(c: usize) -> String {
    let mut s = String::new();
    let mut n = c + 1;
    while n > 0 {
        s.insert(0, char::from(b'A' + u8::try_from((n - 1) % 26).unwrap_or(0)));
        n = (n - 1) / 26;
    }
    s
}
/// `cellName(r, c)`.
pub fn cell_name(r: usize, c: usize) -> String {
    format!("{}{}", col_name(c), r + 1)
}
/// `parseCell(name)`: `^\s*\$?([A-Za-z]{1,3})\$?(\d{1,5})\s*$`.
pub fn parse_cell(name: &str) -> Option<(i64, i64)> {
    let t = name.trim_matches(js::is_ws);
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    if b.first() == Some(&'$') {
        i = 1;
    }
    let l0 = i;
    while i < b.len() && at(&b, i).is_ascii_alphabetic() {
        i += 1;
    }
    let nl = i - l0;
    if !(1..=3).contains(&nl) {
        return None;
    }
    let letters: String = sub(&b, l0, i);
    if b.get(i) == Some(&'$') {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && at(&b, i).is_ascii_digit() {
        i += 1;
    }
    let nd = i - d0;
    if !(1..=5).contains(&nd) || i != b.len() {
        return None;
    }
    let digits: String = sub(&b, d0, i);
    let mut c: i64 = 0;
    for ch in letters.to_uppercase().chars() {
        c = c * 26 + (i64::from(u32::from(ch)) - 64);
    }
    Some((digits.parse::<i64>().ok()? - 1, c - 1))
}
/// A range `{ r0, c0, r1, c1 }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub r0: i64,
    pub c0: i64,
    pub r1: i64,
    pub c1: i64,
}
/// `parseRange(text)`: 'A1', 'A1:C3'.
pub fn parse_range(text: &str) -> Option<Range> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 2 {
        return None;
    }
    let a = parse_cell(parts.first()?)?;
    let b = if parts.len() == 2 { parse_cell(parts.get(1)?)? } else { a };
    Some(Range { r0: a.0.min(b.0), c0: a.1.min(b.1), r1: a.0.max(b.0), c1: a.1.max(b.1) })
}
#[derive(Clone, Copy)]
struct Cover {
    c0: usize,
    r1: usize,
    c1: usize,
    r0: usize,
    hidden: bool,
}
fn cover_of(rec: &Rec) -> std::collections::HashMap<usize, Cover> {
    let nc = rec.nc();
    let mut map = std::collections::HashMap::new();
    for &[r0, c0, r1, c1] in &rec.merges {
        for r in r0..=r1 {
            for c in c0..=c1 {
                map.insert(r * nc + c, Cover { r0, c0, r1, c1, hidden: r != r0 || c != c0 });
            }
        }
    }
    map
}
/// `anchorOf(rec, r, c)`: the cell that holds what (r, c) shows. → (r, c, r1, c1)
pub fn anchor_of(rec: &Rec, r: usize, c: usize) -> (usize, usize, usize, usize) {
    for &[r0, c0, r1, c1] in &rec.merges {
        if r >= r0 && r <= r1 && c >= c0 && c <= c1 {
            return (r0, c0, r1, c1);
        }
    }
    (r, c, r, c)
}

// ---------------------------------------------------------------------------- formulas

/// `numberOf(text)`: the number a cell's text is ("1,250.5" with thousands commas too), or None.
pub fn number_of(text: &str) -> Option<f64> {
    let t = js::trim(text);
    if t.is_empty() {
        return None;
    }
    let b: Vec<char> = t.chars().collect();
    // /^[-+]?\d{1,3}(,\d{3})+(\.\d+)?$/
    let thousands = {
        let mut i = 0;
        if matches!(b.first(), Some('-' | '+')) {
            i = 1;
        }
        let d0 = i;
        while i < b.len() && at(&b, i).is_ascii_digit() {
            i += 1;
        }
        let mut ok = (1..=3).contains(&(i - d0));
        let mut groups = 0;
        while ok && b.get(i) == Some(&',') {
            if (1..=3).all(|k| b.get(i + k).is_some_and(char::is_ascii_digit)) {
                i += 4;
                groups += 1;
            } else {
                ok = false;
            }
        }
        if ok && b.get(i) == Some(&'.') {
            let f0 = i + 1;
            i = f0;
            while i < b.len() && at(&b, i).is_ascii_digit() {
                i += 1;
            }
            ok = i > f0;
        }
        ok && groups > 0 && i == b.len()
    };
    let s: String = if thousands { b.iter().filter(|c| **c != ',').collect() } else { b.iter().collect() };
    let b: Vec<char> = s.chars().collect();
    // /^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?$/
    let mut i = 0;
    if matches!(b.first(), Some('-' | '+')) {
        i = 1;
    }
    let d0 = i;
    while i < b.len() && at(&b, i).is_ascii_digit() {
        i += 1;
    }
    if i > d0 {
        if b.get(i) == Some(&'.') {
            i += 1;
            while i < b.len() && at(&b, i).is_ascii_digit() {
                i += 1;
            }
        }
    } else if b.get(i) == Some(&'.') {
        i += 1;
        let f0 = i;
        while i < b.len() && at(&b, i).is_ascii_digit() {
            i += 1;
        }
        if i == f0 {
            return None;
        }
    } else {
        return None;
    }
    if matches!(b.get(i), Some('e' | 'E')) {
        i += 1;
        if matches!(b.get(i), Some('-' | '+')) {
            i += 1;
        }
        let e0 = i;
        while i < b.len() && at(&b, i).is_ascii_digit() {
            i += 1;
        }
        if i == e0 {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    Some(js::str_to_number(&s))
}
/// `formatValue(v, decimals)`: '####' for no value; `decimals` (an integer) as toFixed, else four places.
pub fn format_value(v: f64, decimals: Option<usize>) -> String {
    if !v.is_finite() {
        return ERR.into();
    }
    if let Some(d) = decimals {
        return js::to_fixed(v, d);
    }
    let r = js::str_to_number(&js::to_fixed(v, 4));
    js::num_to_string(if r == 0.0 { 0.0 } else { r })
}

/// `at(&b, i)` ('\0' outside).
fn at(b: &[char], i: usize) -> char {
    b.get(i).copied().unwrap_or('\0')
}
/// `b[a..z]` as text.
fn sub(b: &[char], a: usize, z: usize) -> String {
    b.get(a..z).map(|x| x.iter().collect()).unwrap_or_default()
}
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
/// One cell name `(\$?)\b([A-Za-z]{1,3})(\$?)(\d{1,5})\b` at `i` (no lookahead): the parts and the end.
struct RefAt {
    d1: bool,
    letters: String,
    d2: bool,
    digits: String,
    end: usize,
}
fn ref_at(b: &[char], i: usize) -> Option<RefAt> {
    let mut j = i;
    let d1 = b.get(j) == Some(&'$');
    if d1 {
        j += 1;
    } else if i > 0 && b.get(i - 1).is_some_and(|c| is_word(*c)) {
        // \b before the letters needs a non-word character before
        return None;
    }
    let l0 = j;
    while j < b.len() && at(b, j).is_ascii_alphabetic() && j - l0 < 4 {
        j += 1;
    }
    let nl = j - l0;
    if !(1..=3).contains(&nl) {
        return None;
    }
    let letters: String = sub(b, l0, j);
    let d2 = b.get(j) == Some(&'$');
    if d2 {
        j += 1;
    }
    let d0 = j;
    while j < b.len() && at(b, j).is_ascii_digit() && j - d0 < 6 {
        j += 1;
    }
    let nd = j - d0;
    if !(1..=5).contains(&nd) || b.get(j).is_some_and(|c| is_word(*c)) {
        return None;
    }
    Some(RefAt { d1, letters, d2, digits: sub(b, d0, j), end: j })
}
/// `(?!\s*\()` at `j`.
fn not_call(b: &[char], j: usize) -> bool {
    let mut k = j;
    while b.get(k).is_some_and(|c| js::is_ws(*c)) {
        k += 1;
    }
    b.get(k) != Some(&'(')
}
/// `src.replace(/(\$?)\b([A-Za-z]{1,3})(\$?)(\d{1,5})\b(?!\s*\()/g, f)`.
fn replace_refs(src: &str, mut f: impl FnMut(&RefAt, &str) -> Result<String, FErr>) -> Result<String, FErr> {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        match ref_at(&b, i).filter(|m| not_call(&b, m.end)) {
            Some(m) => {
                let all: String = sub(&b, i, m.end);
                out.push_str(&f(&m, &all)?);
                i = m.end;
            }
            None => {
                out.push(at(&b, i));
                i += 1;
            }
        }
    }
    Ok(out)
}

/// A formula's own errors: a cell that names itself, or one of the codes.
#[derive(Clone, Debug, PartialEq)]
pub enum FErr {
    Cycle,
    Code(&'static str),
}
/// What `evaluate` returns.
#[derive(Clone, Debug)]
pub struct Evaluated {
    pub text: Vec<Vec<String>>,
    pub value: Vec<Vec<Option<f64>>>,
    /// `{ r, c, error }`
    pub errors: Vec<(usize, usize, String)>,
}
struct Ev<'a> {
    rec: &'a Rec,
    field: Option<Field<'a>>,
    text: Vec<Vec<String>>,
    value: Vec<Vec<Option<f64>>>,
    errors: Vec<(usize, usize, String)>,
    state: Vec<u8>,
    looped: std::collections::HashSet<usize>,
}
impl Ev<'_> {
    fn fail(&mut self, r: usize, c: usize, error: &str) {
        self.errors.push((r, c, error.to_string()));
        if let Some(t) = self.text.get_mut(r).and_then(|x| x.get_mut(c)) {
            *t = ERR.into();
        }
        if let Some(v) = self.value.get_mut(r).and_then(|x| x.get_mut(c)) {
            *v = None;
        }
        if error == "cycle" {
            self.looped.insert(r * self.rec.nc() + c);
        }
    }
    fn solve(&mut self, r: usize, c: usize) -> Result<(), FErr> {
        let nc = self.rec.nc();
        let i = r * nc + c;
        match self.state.get(i) {
            Some(2) => return Ok(()),
            Some(1) => return Err(FErr::Cycle),
            _ => {}
        }
        if let Some(s) = self.state.get_mut(i) {
            *s = 1;
        }
        let cell = self.rec.cell(r, c);
        let mut raw = cell_text(&cell);
        if let Some(f) = self.field
            && raw.contains("%<")
        {
            raw = f(&raw, r, c).unwrap_or_else(|()| ERR.into());
        }
        if raw.starts_with('=') && raw.chars().count() > 1 {
            match self.formula(raw.get(1..).unwrap_or(""), r, c) {
                Ok(v) => {
                    if let Some(x) = self.value.get_mut(r).and_then(|x| x.get_mut(c)) {
                        *x = Some(v);
                    }
                    let t = match cell.as_object() {
                        Some(o) => {
                            let d = is_int(o.get("d")).map(|d| d as usize);
                            format!(
                                "{}{}{}",
                                o.get("pre").and_then(Value::as_str).unwrap_or(""),
                                format_value(v, d),
                                o.get("suf").and_then(Value::as_str).unwrap_or("")
                            )
                        }
                        None => format_value(v, None),
                    };
                    if let Some(x) = self.text.get_mut(r).and_then(|x| x.get_mut(c)) {
                        *x = t;
                    }
                }
                Err(FErr::Cycle) => self.fail(r, c, "cycle"),
                Err(FErr::Code(code)) => self.fail(r, c, code),
            }
        } else {
            let n = number_of(&raw);
            if let Some(x) = self.text.get_mut(r).and_then(|x| x.get_mut(c)) {
                *x = raw;
            }
            if let Some(x) = self.value.get_mut(r).and_then(|x| x.get_mut(c)) {
                *x = n;
            }
        }
        if let Some(s) = self.state.get_mut(i) {
            *s = 2;
        }
        Ok(())
    }
    fn num(&mut self, r: i64, c: i64) -> Result<Option<f64>, FErr> {
        if !self.rec.inside(r, c) {
            return Err(FErr::Code("ref"));
        }
        let (ru, cu) = (r as usize, c as usize);
        self.solve(ru, cu)?;
        if self.looped.contains(&(ru * self.rec.nc() + cu)) {
            return Err(FErr::Cycle);
        }
        Ok(self.value.get(ru).and_then(|x| x.get(cu)).copied().flatten())
    }
    fn formula(&mut self, src: &str, r: usize, c: usize) -> Result<f64, FErr> {
        // 1. range functions to numbers: /\b(sum|average|avg|count|min|max)\s*\(([^()]*)\)/gi
        let b: Vec<char> = src.chars().collect();
        let mut s = String::new();
        let mut i = 0;
        'scan: while i < b.len() {
            if (i == 0 || !is_word(at(&b, i - 1))) && at(&b, i).is_ascii_alphabetic() {
                for name in ["sum", "average", "avg", "count", "min", "max"] {
                    let n = name.len();
                    if i + n <= b.len() && sub(&b, i, i + n).eq_ignore_ascii_case(name) {
                        let mut j = i + n;
                        while b.get(j).is_some_and(|x| js::is_ws(*x)) {
                            j += 1;
                        }
                        if b.get(j) != Some(&'(') {
                            continue;
                        }
                        let a0 = j + 1;
                        let mut k = a0;
                        while k < b.len() && at(&b, k) != '(' && at(&b, k) != ')' {
                            k += 1;
                        }
                        if b.get(k) != Some(&')') {
                            continue;
                        }
                        let args: String = sub(&b, a0, k);
                        let v = self.range_fn(name, &args, r, c)?;
                        s.push('(');
                        s.push_str(&js::num_to_string(v));
                        s.push(')');
                        i = k + 1;
                        continue 'scan;
                    }
                }
            }
            s.push(at(&b, i));
            i += 1;
        }
        // 2. single cells to variables
        let mut values: Vec<(String, f64)> = Vec::new();
        let s2 = replace_refs(&s, |_m, all| {
            let Some((pr, pc)) = parse_cell(all) else { return Ok(all.to_string()) };
            if pr == r as i64 && pc == c as i64 {
                return Err(FErr::Cycle);
            }
            let Some(v) = self.num(pr, pc)? else { return Err(FErr::Code("value")) };
            let name = format!("c_{pr}_{pc}");
            values.retain(|(k, _)| *k != name);
            values.push((name.clone(), v));
            Ok(name)
        })?;
        match compute(&s2, &values) {
            Ok((v, _)) => Ok(v),
            Err(e) => Err(FErr::Code(if e.message.to_lowercase().contains("zero") { "div" } else { "syntax" })),
        }
    }
    fn range_fn(&mut self, name: &str, args: &str, r: usize, c: usize) -> Result<f64, FErr> {
        let mut vals: Vec<f64> = Vec::new();
        for part in args.split([',', ';']) {
            let p = js::trim(part);
            if p.is_empty() {
                continue;
            }
            let Some(rg) = parse_range(p) else {
                match number_of(p) {
                    Some(lit) => vals.push(lit),
                    None => return Err(FErr::Code("syntax")),
                }
                continue;
            };
            if !self.rec.inside(rg.r0, rg.c0) || !self.rec.inside(rg.r1, rg.c1) {
                return Err(FErr::Code("ref"));
            }
            for rr in rg.r0..=rg.r1 {
                for cc in rg.c0..=rg.c1 {
                    if rr == r as i64 && cc == c as i64 {
                        return Err(FErr::Cycle);
                    }
                    if let Some(v) = self.num(rr, cc)? {
                        vals.push(v);
                    }
                }
            }
        }
        let v = match name.to_lowercase().as_str() {
            "sum" => vals.iter().fold(0.0, |x, y| x + y),
            "average" | "avg" => {
                if vals.is_empty() {
                    f64::NAN
                } else {
                    vals.iter().fold(0.0, |x, y| x + y) / vals.len() as f64
                }
            }
            "count" => vals.len() as f64,
            "min" => {
                if vals.is_empty() {
                    f64::NAN
                } else {
                    js::min_of(vals.iter().copied())
                }
            }
            _ => {
                if vals.is_empty() {
                    f64::NAN
                } else {
                    js::max_of(vals.iter().copied())
                }
            }
        };
        if !v.is_finite() {
            return Err(FErr::Code("value"));
        }
        Ok(v)
    }
}
/// `evaluate(rec, { field })`: every cell worked out (formulas and fields). A formula that names itself, a cell outside the table
/// or a cell without a number has no value: it shows '####' and is listed in `errors`.
pub fn evaluate(rec: &Rec, e: &Eval) -> Evaluated {
    let (nr, nc) = (rec.nr(), rec.nc());
    let mut ev = Ev {
        rec,
        field: e.field,
        text: vec![vec![String::new(); nc]; nr],
        value: vec![vec![None; nc]; nr],
        errors: Vec::new(),
        state: vec![0; nr * nc],
        looped: std::collections::HashSet::new(),
    };
    for r in 0..nr {
        for c in 0..nc {
            let _ = ev.solve(r, c);
        }
    }
    Evaluated { text: ev.text, value: ev.value, errors: ev.errors }
}
/// `display(rec, opts)`: what each cell shows.
pub fn display(rec: &Rec, e: &Eval) -> Vec<Vec<String>> {
    evaluate(rec, e).text
}

/// `shiftFormula(src, { row, col, n })`: move the cell names in a formula. Rows inserted: `row` = where, `n` = how many. Rows
/// deleted: `row` = the first row after the deleted ones, `n` = minus how many; a name of a deleted row becomes #REF.
pub fn shift_formula(src: &str, row: Option<i64>, col: Option<i64>, n: i64) -> String {
    if !src.starts_with('=') || n == 0 {
        return src.to_string();
    }
    let mv = |v: i64, at: Option<i64>| -> Option<i64> {
        match at {
            None => Some(v),
            Some(at) if n > 0 => Some(if v >= at { v + n } else { v }),
            Some(at) => {
                if v >= at {
                    Some(v + n)
                } else if v >= at + n {
                    None
                } else {
                    Some(v)
                }
            }
        }
    };
    replace_refs(src, |m, all| {
        let Some((pr, pc)) = parse_cell(&format!("{}{}", m.letters, m.digits)) else { return Ok(all.to_string()) };
        Ok(match (mv(pr, row), mv(pc, col)) {
            (Some(r), Some(c)) => {
                format!("{}{}{}{}", if m.d1 { "$" } else { "" }, col_name(c as usize), if m.d2 { "$" } else { "" }, r + 1)
            }
            _ => "#REF".into(),
        })
    })
    .unwrap_or_else(|_| src.to_string())
}

// ---------------------------------------------------------------------------- edits (each returns a new record)

fn reformula(cell: &Value, row: Option<i64>, col: Option<i64>, n: i64) -> Value {
    let s = cell_text(cell);
    if !s.starts_with('=') {
        return cell.clone();
    }
    let next = shift_formula(&s, row, col, n);
    if next == s {
        return cell.clone();
    }
    with_text(cell, next)
}
fn with_text(cell: &Value, next: String) -> Value {
    match cell {
        Value::String(_) => Value::String(next),
        other => {
            let mut o = cell_obj(other);
            o.insert("s".into(), next.into());
            Value::Object(o)
        }
    }
}
/// `setCell(rec, r, c, text, patch)`: one cell's text (and with `patch` its own alignment, height, colors, borders, decimals; a null
/// removes one). The cell edited is the top left cell of a merge.
pub fn set_cell(rec: &Rec, r: i64, c: i64, text: Option<&str>, patch: Option<&Map<String, Value>>) -> Option<Rec> {
    if !rec.inside(r, c) {
        return None;
    }
    let (ar, ac, _, _) = anchor_of(rec, r as usize, c as usize);
    let mut out = rec.clone();
    let mut o = cell_obj(&rec.cell(ar, ac));
    if let Some(t) = text {
        o.insert("s".into(), str_of(Some(&Value::String(t.into())), MAX_TEXT).into());
    }
    if let Some(p) = patch {
        for (k, v) in p {
            if v.is_null() {
                o.remove(k);
            } else {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    out.set_cell_at(ar, ac, tidy(o));
    Some(out)
}
/// `setCells(rec, r, c, rows, { grow })`: a block of text rows written from (r, c); the table grows when asked to.
pub fn set_cells(rec: &Rec, r: i64, c: i64, rows: &[Vec<String>], grow: bool) -> Option<Rec> {
    if r < 0 || c < 0 || (!grow && !rec.inside(r, c)) {
        return None;
    }
    let mut out = rec.clone();
    let need_r = r as usize + rows.len();
    let need_c = c as usize + rows.iter().map(Vec::len).max().unwrap_or(0);
    if grow && need_r > out.nr() {
        out = insert_rows(&out, out.nr() as i64, (need_r - out.nr()) as i64, 'd')?;
    }
    if grow && need_c > out.nc() {
        out = insert_cols(&out, out.nc() as i64, (need_c - out.nc()) as i64)?;
    }
    for (i, row) in rows.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            let (rr, cc) = (r as usize + i, c as usize + j);
            if out.inside(rr as i64, cc as i64) {
                let mut o = cell_obj(&out.cell(rr, cc));
                o.insert("s".into(), str_of(Some(&Value::String(v.clone())), MAX_TEXT).into());
                out.set_cell_at(rr, cc, tidy(o));
            }
        }
    }
    Some(out)
}
/// `insertRows(rec, at, n, kind)`.
pub fn insert_rows(rec: &Rec, at: i64, n: i64, kind: char) -> Option<Rec> {
    if n < 1
        || at < 0
        || at > rec.nr() as i64
        || rec.nr() as i64 + n > MAX_ROWS as i64
        || (rec.nr() as i64 + n) * rec.nc() as i64 > MAX_CELLS as i64
    {
        return None;
    }
    let (atu, nu) = (at as usize, n as usize);
    let mut out = rec.clone();
    let like = at.saturating_sub(1).max(0).min(rec.nr() as i64 - 1) as usize;
    let k = if matches!(kind, 't' | 'h' | 'd') { kind } else { 'd' };
    let h = if k == rec.kind(like) {
        rec.rows.get(like).copied().unwrap_or(f64::NAN)
    } else {
        rec.style.of_kind(k).h * LINE_SPACING + rec.style.margin
    };
    for _ in 0..nu {
        out.rows.insert(atu, h);
        out.cells.insert(atu, vec![Value::String(String::new()); rec.nc()]);
    }
    let kinds: Vec<char> = rec.kinds.chars().collect();
    out.kinds = kinds.iter().take(atu).collect::<String>() + &k.to_string().repeat(nu) + &kinds.iter().skip(atu).collect::<String>();
    out.merges = rec
        .merges
        .iter()
        .map(|&[r0, c0, r1, c1]| {
            if r0 >= atu {
                [r0 + nu, c0, r1 + nu, c1]
            } else if r1 >= atu {
                [r0, c0, r1 + nu, c1]
            } else {
                [r0, c0, r1, c1]
            }
        })
        .collect();
    for row in &mut out.cells {
        for x in row.iter_mut() {
            *x = reformula(x, Some(at), None, n);
        }
    }
    recl(&out)
}
/// `deleteRows(rec, at, n)`.
pub fn delete_rows(rec: &Rec, at: i64, n: i64) -> Option<Rec> {
    if n < 1 || at < 0 || at + n > rec.nr() as i64 || rec.nr() as i64 - n < 1 {
        return None;
    }
    let (a, k) = (at as usize, n as usize);
    let mut out = rec.clone();
    out.rows.drain(a..a + k);
    out.cells.drain(a..a + k);
    let kinds: Vec<char> = rec.kinds.chars().collect();
    out.kinds = kinds.iter().take(a).chain(kinds.iter().skip(a + k)).collect();
    out.merges = rec
        .merges
        .iter()
        .filter_map(|&[r0, c0, r1, c1]| {
            if r0 >= a && r1 < a + k {
                return None;
            }
            let lo = if r0 < a { r0 } else { a.max(r0.saturating_sub(k)) };
            let hi = if r1 < a {
                r1 as i64
            } else if r1 >= a + k {
                (r1 - k) as i64
            } else {
                a as i64 - 1
            };
            let hi = (lo as i64).max(hi) as usize;
            (lo != hi || c0 != c1).then_some([lo, c0, hi, c1])
        })
        .collect();
    for row in &mut out.cells {
        for x in row.iter_mut() {
            *x = reformula(x, Some(at + n), None, -n);
        }
    }
    recl(&out)
}
/// `insertCols(rec, at, n)`.
pub fn insert_cols(rec: &Rec, at: i64, n: i64) -> Option<Rec> {
    if n < 1
        || at < 0
        || at > rec.nc() as i64
        || rec.nc() as i64 + n > MAX_COLS as i64
        || (rec.nc() as i64 + n) * rec.nr() as i64 > MAX_CELLS as i64
    {
        return None;
    }
    let (atu, nu) = (at as usize, n as usize);
    let mut out = rec.clone();
    let like = at.saturating_sub(1).max(0).min(rec.nc() as i64 - 1) as usize;
    let w = rec.cols.get(like).copied().unwrap_or(f64::NAN);
    for _ in 0..nu {
        out.cols.insert(atu, w);
    }
    for row in &mut out.cells {
        for _ in 0..nu {
            row.insert(atu, Value::String(String::new()));
        }
    }
    out.merges = rec
        .merges
        .iter()
        .map(|&[r0, c0, r1, c1]| {
            if c0 >= atu {
                [r0, c0 + nu, r1, c1 + nu]
            } else if c1 >= atu {
                [r0, c0, r1, c1 + nu]
            } else {
                [r0, c0, r1, c1]
            }
        })
        .collect();
    for row in &mut out.cells {
        for x in row.iter_mut() {
            *x = reformula(x, None, Some(at), n);
        }
    }
    recl(&out)
}
/// `deleteCols(rec, at, n)`.
pub fn delete_cols(rec: &Rec, at: i64, n: i64) -> Option<Rec> {
    if n < 1 || at < 0 || at + n > rec.nc() as i64 || rec.nc() as i64 - n < 1 {
        return None;
    }
    let (a, k) = (at as usize, n as usize);
    let mut out = rec.clone();
    out.cols.drain(a..a + k);
    for row in &mut out.cells {
        row.drain(a..a + k);
    }
    out.merges = rec
        .merges
        .iter()
        .filter_map(|&[r0, c0, r1, c1]| {
            if c0 >= a && c1 < a + k {
                return None;
            }
            let lo = if c0 < a { c0 } else { a.max(c0.saturating_sub(k)) };
            let hi = if c1 < a {
                c1 as i64
            } else if c1 >= a + k {
                (c1 - k) as i64
            } else {
                a as i64 - 1
            };
            let hi = (lo as i64).max(hi) as usize;
            (r0 != r1 || lo != hi).then_some([r0, lo, r1, hi])
        })
        .collect();
    for row in &mut out.cells {
        for x in row.iter_mut() {
            *x = reformula(x, None, Some(at + n), -n);
        }
    }
    recl(&out)
}
/// Why a column move failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveWhy {
    Out,
    /// a merged cell would be split
    Merge,
    /// a range (A2:C2) would no longer cover the same columns side by side in the same order
    Range,
}
/// `moveCols(rec, from, to)` / `moveColsWhy`: column `from` taken out and put back at index `to`, with its cells and width.
pub fn move_cols(rec: &Rec, from: i64, to: i64) -> Result<Rec, MoveWhy> {
    let (nc, nr) = (rec.nc(), rec.nr());
    if !rec.inside(0, from) || !rec.inside(0, to) {
        return Err(MoveWhy::Out);
    }
    let mut order: Vec<usize> = (0..nc).collect();
    let taken = order.remove(from as usize);
    order.insert(to as usize, taken);
    let at: Vec<usize> = (0..nc).map(|c| order.iter().position(|x| *x == c).unwrap_or(0)).collect();
    let mut posn: Vec<Vec<usize>> = vec![at.clone(); nr];
    let mut merges = Vec::new();
    for &[r0, c0, r1, c1] in &rec.merges {
        let now: Vec<usize> = at.iter().skip(c0).take(c1 - c0 + 1).copied().collect();
        let (lo, hi) = (now.iter().copied().min().unwrap_or(0), now.iter().copied().max().unwrap_or(0));
        if hi - lo != c1 - c0 {
            return Err(MoveWhy::Merge);
        }
        merges.push([r0, lo, r1, hi]);
        if let Some(row) = posn.get_mut(r0) {
            let holder = row.iter().position(|x| *x == lo);
            let old = row.get(c0).copied().unwrap_or(0);
            if let Some(x) = row.get_mut(c0) {
                *x = lo;
            }
            if let Some(h) = holder.and_then(|h| row.get_mut(h)) {
                *h = old;
            }
        }
    }
    let mut split = false;
    let atc = |c: i64| -> usize { at.get(c as usize).copied().unwrap_or(0) };
    let pos_of = |r: i64, c: i64| -> usize { posn.get(r as usize).and_then(|x| x.get(c as usize)).copied().unwrap_or(0) };
    let mut rewrite = |src: &str| -> String {
        let b: Vec<char> = src.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < b.len() {
            let Some(m) = ref_at(&b, i).filter(|m| not_call(&b, m.end)) else {
                out.push(at_c(&b, i));
                i += 1;
                continue;
            };
            // the optional `(\s*:\s*)(\$?)\b([A-Za-z]{1,3})(\$?)(\d{1,5})\b`
            let mut j = m.end;
            while b.get(j).is_some_and(|x| js::is_ws(*x)) {
                j += 1;
            }
            let mut tail: Option<(String, RefAt)> = None;
            if b.get(j) == Some(&':') {
                j += 1;
                while b.get(j).is_some_and(|x| js::is_ws(*x)) {
                    j += 1;
                }
                if let Some(m2) = ref_at(&b, j) {
                    tail = Some((sub(&b, m.end, j), m2));
                }
            }
            let end = tail.as_ref().map_or(m.end, |(_, m2)| m2.end);
            let all = sub(&b, i, end);
            i = end;
            let Some(a) = parse_cell(&format!("{}{}", m.letters, m.digits)) else {
                out.push_str(&all);
                continue;
            };
            let d1 = if m.d1 { "$" } else { "" };
            let d2 = if m.d2 { "$" } else { "" };
            match tail {
                None => {
                    if rec.inside(a.0, a.1) {
                        out.push_str(&format!("{d1}{}{d2}{}", col_name(pos_of(a.0, a.1)), m.digits));
                    } else {
                        out.push_str(&all);
                    }
                }
                Some((colon, m2)) => {
                    let Some(bb) = parse_cell(&format!("{}{}", m2.letters, m2.digits)) else {
                        out.push_str(&all);
                        continue;
                    };
                    if !rec.inside(a.0, a.1) || !rec.inside(bb.0, bb.1) {
                        out.push_str(&all);
                        continue;
                    }
                    let (cl, ch) = (a.1.min(bb.1), a.1.max(bb.1));
                    let n0 = atc(cl);
                    for c in cl..=ch {
                        if atc(c) != n0 + (c - cl) as usize {
                            split = true;
                        }
                    }
                    for r in a.0.min(bb.0)..=a.0.max(bb.0) {
                        for c in cl..=ch {
                            let p = pos_of(r, c);
                            if p < n0 || p > n0 + (ch - cl) as usize {
                                split = true;
                            }
                        }
                    }
                    let (d3, d4) = (if m2.d1 { "$" } else { "" }, if m2.d2 { "$" } else { "" });
                    out.push_str(&format!("{d1}{}{d2}{}{colon}{d3}{}{d4}{}", col_name(atc(a.1)), m.digits, col_name(atc(bb.1)), m2.digits));
                }
            }
        }
        out
    };
    let mut out = rec.clone();
    for c in 0..nc {
        if let (Some(slot), Some(w)) = (out.cols.get_mut(atc(c as i64)), rec.cols.get(c)) {
            *slot = *w;
        }
    }
    for r in 0..nr {
        for c in 0..nc {
            let mut cell = rec.cell(r, c);
            let s = cell_text(&cell);
            if s.starts_with('=') {
                let next = rewrite(&s);
                if next != s {
                    cell = with_text(&cell, next);
                }
            }
            out.set_cell_at(r, pos_of(r as i64, c as i64), cell);
        }
    }
    if split {
        return Err(MoveWhy::Range);
    }
    out.merges = merges;
    recl(&out).ok_or(MoveWhy::Out)
}
fn at_c(b: &[char], i: usize) -> char {
    at(b, i)
}
/// `setColWidth(rec, c, w)`.
pub fn set_col_width(rec: &Rec, c: i64, w: f64) -> Option<Rec> {
    if !rec.inside(0, c) || !(w > 0.0) {
        return None;
    }
    let mut out = rec.clone();
    if let Some(x) = out.cols.get_mut(c as usize) {
        *x = w.min(1e9);
    }
    Some(out)
}
/// `setRowHeight(rec, r, h)`.
pub fn set_row_height(rec: &Rec, r: i64, h: f64) -> Option<Rec> {
    if !rec.inside(r, 0) || !(h > 0.0) {
        return None;
    }
    let mut out = rec.clone();
    if let Some(x) = out.rows.get_mut(r as usize) {
        *x = h.min(1e9);
    }
    Some(out)
}
/// `setRowKind(rec, r, kind)`.
pub fn set_row_kind(rec: &Rec, r: i64, kind: char) -> Option<Rec> {
    if !rec.inside(r, 0) || !matches!(kind, 't' | 'h' | 'd') {
        return None;
    }
    let mut out = rec.clone();
    out.kinds = rec.kinds.chars().enumerate().map(|(i, k)| if i == r as usize { kind } else { k }).collect();
    Some(out)
}
/// `merge(rec, r0, c0, r1, c1)`: a block of cells into one (the merges it covers are replaced; the top left cell's text stays).
pub fn merge(rec: &Rec, r0: i64, c0: i64, r1: i64, c1: i64) -> Option<Rec> {
    let (r0, r1, c0, c1) = (r0.min(r1), r0.max(r1), c0.min(c1), c0.max(c1));
    if !rec.inside(r0, c0) || !rec.inside(r1, c1) || (r0 == r1 && c0 == c1) {
        return None;
    }
    let (r0, c0, r1, c1) = (r0 as usize, c0 as usize, r1 as usize, c1 as usize);
    for m in &rec.merges {
        let over = !(m[2] < r0 || m[0] > r1 || m[3] < c0 || m[1] > c1);
        let within = m[0] >= r0 && m[2] <= r1 && m[1] >= c0 && m[3] <= c1;
        if over && !within {
            return None;
        }
    }
    let mut out = rec.clone();
    out.merges = rec
        .merges
        .iter()
        .filter(|m| m[2] < r0 || m[0] > r1 || m[3] < c0 || m[1] > c1)
        .copied()
        .chain(std::iter::once([r0, c0, r1, c1]))
        .collect();
    recl(&out)
}
/// `unmerge(rec, r, c)`.
pub fn unmerge(rec: &Rec, r: i64, c: i64) -> Option<Rec> {
    let i = rec.merges.iter().position(|m| r >= m[0] as i64 && r <= m[2] as i64 && c >= m[1] as i64 && c <= m[3] as i64)?;
    let mut out = rec.clone();
    out.merges.remove(i);
    Some(out)
}
/// `setStyle(rec, style)`: the table takes a style (cells keep their own overrides; row heights that were the old style's follow the new).
pub fn set_style(rec: &Rec, style: &Value) -> Rec {
    let st = clean_style(Some(style), rec.style.data.h);
    let base = |s: &Style, k: char| s.of_kind(k).h * LINE_SPACING + s.margin;
    let mut out = rec.clone();
    out.rows = rec
        .rows
        .iter()
        .enumerate()
        .map(|(r, h)| if (h - base(&rec.style, rec.kind(r))).abs() < 1e-9 { base(&st, rec.kind(r)) } else { *h })
        .collect();
    out.style = st;
    out
}
/// `setData(rec, rows)`: the cells of a data link put into the table: the rows after the title rows are replaced.
pub fn set_data(rec: &Rec, rows: &Value) -> Option<Rec> {
    let lead = rec.kinds.chars().filter(|k| *k == 't').count();
    let list = rows_of_text(rows, MAX_ROWS.saturating_sub(lead));
    if list.is_empty() {
        return None;
    }
    let nc = list.iter().map(Vec::len).max().unwrap_or(0).max(rec.nc());
    let mut out = rec.clone();
    if nc > out.nc() {
        out = insert_cols(&out, out.nc() as i64, (nc - out.nc()) as i64)?;
    }
    let have = out.nr() as i64 - lead as i64;
    let n = list.len() as i64;
    if n > have {
        out = insert_rows(&out, out.nr() as i64, n - have, 'd')?;
    } else if n < have {
        out = delete_rows(&out, lead as i64 + n, have - n)?;
    }
    for (i, row) in list.iter().enumerate() {
        for c in 0..out.nc() {
            let mut o = cell_obj(&out.cell(lead + i, c));
            o.insert("s".into(), row.get(c).cloned().unwrap_or_default().into());
            out.set_cell_at(lead + i, c, tidy(o));
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------- copy and paste of cells

/// `wholeRange(rec, range)`: a cell range grown until no merged cell is cut by its edge.
pub fn whole_range(rec: &Rec, range: Range) -> Range {
    let mut out = Range { r0: range.r0.min(range.r1), c0: range.c0.min(range.c1), r1: range.r0.max(range.r1), c1: range.c0.max(range.c1) };
    let mut again = true;
    while again {
        again = false;
        for &[r0, c0, r1, c1] in &rec.merges {
            let (r0, c0, r1, c1) = (r0 as i64, c0 as i64, r1 as i64, c1 as i64);
            if r1 < out.r0 || r0 > out.r1 || c1 < out.c0 || c0 > out.c1 {
                continue;
            }
            if r0 < out.r0 {
                out.r0 = r0;
                again = true;
            }
            if c0 < out.c0 {
                out.c0 = c0;
                again = true;
            }
            if r1 > out.r1 {
                out.r1 = r1;
                again = true;
            }
            if c1 > out.c1 {
                out.c1 = c1;
                again = true;
            }
        }
    }
    out
}
/// How a cell looks: alignment, text height, text color, fill (None = not set).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Look {
    pub a: Option<Value>,
    pub h: Option<Value>,
    pub c: Option<Value>,
    pub bg: Option<Value>,
}
impl Look {
    fn get(&self, p: &str) -> Option<&Value> {
        match p {
            "a" => self.a.as_ref(),
            "h" => self.h.as_ref(),
            "c" => self.c.as_ref(),
            _ => self.bg.as_ref(),
        }
    }
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        for (k, v) in [("a", &self.a), ("h", &self.h), ("c", &self.c), ("bg", &self.bg)] {
            if let Some(v) = v {
                o.insert(k.into(), v.clone());
            }
        }
        Value::Object(o)
    }
}
fn look_of(rec: &Rec, r: usize, c: usize) -> Look {
    let x = cell_obj(&rec.cell(r, c));
    let k = rec.style.of_kind(rec.kind(r));
    Look {
        a: x.get("a").cloned().or_else(|| Some(Value::String(k.a.clone()))),
        h: x.get("h").cloned().or_else(|| Some(num_v(k.h))),
        c: x.get("c").cloned().or_else(|| k.c.clone()),
        bg: x.get("bg").cloned().or_else(|| k.bg.clone()),
    }
}
/// The cells of a block as something to paste elsewhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub cells: Vec<Vec<Value>>,
    /// inside the block, counted from its corner
    pub merges: Vec<[usize; 4]>,
    pub rows: Option<Vec<f64>>,
    pub cols: Option<Vec<f64>>,
    pub looks: Option<Vec<Vec<Look>>>,
    pub shown: Vec<Vec<String>>,
    pub from: Option<(usize, usize)>,
}
impl Block {
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("cells".into(), Value::Array(self.cells.iter().map(|r| Value::Array(r.clone())).collect()));
        o.insert(
            "merges".into(),
            Value::Array(self.merges.iter().map(|m| Value::Array(m.iter().map(|x| Value::from(*x as u64)).collect())).collect()),
        );
        o.insert("rows".into(), self.rows.as_ref().map_or(Value::Null, |r| Value::Array(r.iter().map(|x| num_v(*x)).collect())));
        o.insert("cols".into(), self.cols.as_ref().map_or(Value::Null, |r| Value::Array(r.iter().map(|x| num_v(*x)).collect())));
        o.insert(
            "looks".into(),
            self.looks
                .as_ref()
                .map_or(Value::Null, |l| Value::Array(l.iter().map(|r| Value::Array(r.iter().map(Look::to_value).collect())).collect())),
        );
        o.insert(
            "shown".into(),
            Value::Array(self.shown.iter().map(|r| Value::Array(r.iter().map(|s| Value::String(s.clone())).collect())).collect()),
        );
        o.insert("from".into(), self.from.map_or(Value::Null, |(r, c)| serde_json::json!({ "r": r, "c": c })));
        Value::Object(o)
    }
    fn size(&self) -> (usize, usize) {
        (self.cells.len(), self.cells.first().map_or(0, Vec::len))
    }
}
fn plain_cell(x: &Value) -> Value {
    match x {
        Value::String(_) => x.clone(),
        other => {
            let mut o = cell_obj(other);
            o.remove("lk");
            tidy(o)
        }
    }
}
/// `copyBlock(rec, r0, c0, r1, c1, { field, shown })`. A merged cell the block cuts is copied as its text, in the first of its cells
/// the block takes.
pub fn copy_block(rec: &Rec, r0: i64, c0: i64, r1: i64, c1: i64, e: &Eval, shown: Option<&Vec<Vec<String>>>) -> Option<Block> {
    let (r0, r1, c0, c1) = (r0.min(r1), r0.max(r1), c0.min(c1), c0.max(c1));
    if !rec.inside(r0, c0) || !rec.inside(r1, c1) {
        return None;
    }
    let (r0, c0, r1, c1) = (r0 as usize, c0 as usize, r1 as usize, c1 as usize);
    let text = shown.cloned().unwrap_or_else(|| display(rec, e));
    let tx = |r: usize, c: usize| text.get(r).and_then(|x| x.get(c)).cloned().unwrap_or_default();
    let mut cells: Vec<Vec<Value>> = Vec::new();
    let mut looks: Vec<Vec<Look>> = Vec::new();
    let mut out: Vec<Vec<String>> = Vec::new();
    for r in r0..=r1 {
        cells.push((c0..=c1).map(|c| rec.cell(r, c)).collect());
        looks.push((c0..=c1).map(|c| look_of(rec, r, c)).collect());
        out.push((c0..=c1).map(|c| tx(r, c)).collect());
    }
    let put = |cells: &mut Vec<Vec<Value>>, out: &mut Vec<Vec<String>>, r: usize, c: usize, v: Value, s: String| {
        if let Some(x) = cells.get_mut(r - r0).and_then(|x| x.get_mut(c - c0)) {
            *x = v;
        }
        if let Some(x) = out.get_mut(r - r0).and_then(|x| x.get_mut(c - c0)) {
            *x = s;
        }
    };
    let mut merges = Vec::new();
    for &[a, b, x, y] in &rec.merges {
        if x < r0 || a > r1 || y < c0 || b > c1 {
            continue;
        }
        if a >= r0 && x <= r1 && b >= c0 && y <= c1 {
            merges.push([a - r0, b - c0, x - r0, y - c0]);
            for r in a..=x {
                for c in b..=y {
                    if r != a || c != b {
                        put(&mut cells, &mut out, r, c, Value::String(String::new()), String::new());
                    }
                }
            }
            continue;
        }
        let (fr, fc) = (a.max(r0), b.max(c0));
        for r in a.max(r0)..=x.min(r1) {
            for c in b.max(c0)..=y.min(c1) {
                put(&mut cells, &mut out, r, c, Value::String(String::new()), String::new());
            }
        }
        put(&mut cells, &mut out, fr, fc, rec.cell(a, b), tx(a, b));
        if let Some(l) = looks.get_mut(fr - r0).and_then(|x| x.get_mut(fc - c0)) {
            *l = look_of(rec, a, b);
        }
    }
    Some(Block {
        cells: cells.iter().map(|row| row.iter().map(plain_cell).collect()).collect(),
        merges,
        rows: Some(rec.rows.iter().skip(r0).take(r1 - r0 + 1).copied().collect()),
        cols: Some(rec.cols.iter().skip(c0).take(c1 - c0 + 1).copied().collect()),
        looks: Some(looks),
        shown: out,
        from: Some((r0, c0)),
    })
}
/// `blockFromRows(list)`: rows of text (spreadsheet cells on the clipboard) as a block; their looks are the table's own.
pub fn block_from_rows(list: &Value) -> Option<Block> {
    let rows = rows_of_text(list, MAX_ROWS);
    if rows.is_empty() {
        return None;
    }
    let nc = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let cells: Vec<Vec<String>> = rows
        .into_iter()
        .map(|mut r| {
            while r.len() < nc {
                r.push(String::new());
            }
            r
        })
        .collect();
    Some(Block {
        cells: cells.iter().map(|r| r.iter().map(|s| Value::String(s.clone())).collect()).collect(),
        merges: Vec::new(),
        rows: None,
        cols: None,
        looks: None,
        shown: cells,
        from: None,
    })
}
/// `blockText(block)`: what a spreadsheet program takes: tabs between cells, one line a row; a cell with a tab, a line break or a quote
/// is quoted.
pub fn block_text(block: &Block) -> String {
    let cell = |s: &String| if s.contains(['\t', '\n', '\r', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
    block.shown.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}
/// `moveFormula(src, dr, dc)`: a formula moved by (dr, dc) cells as a spreadsheet moves it: A1 moves, $A$1 stays.
pub fn move_formula(src: &str, dr: i64, dc: i64) -> String {
    if !src.starts_with('=') || (dr == 0 && dc == 0) {
        return src.to_string();
    }
    replace_refs(src, |m, all| {
        let Some((pr, pc)) = parse_cell(&format!("{}{}", m.letters, m.digits)) else { return Ok(all.to_string()) };
        let r = if m.d2 { pr } else { pr + dr };
        let c = if m.d1 { pc } else { pc + dc };
        Ok(if r < 0 || c < 0 {
            "#REF".into()
        } else {
            format!("{}{}{}{}", if m.d1 { "$" } else { "" }, col_name(c as usize), if m.d2 { "$" } else { "" }, r + 1)
        })
    })
    .unwrap_or_else(|_| src.to_string())
}
/// Why a block cannot be pasted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PasteWhy {
    Out,
    /// the table would be too large
    Size,
    /// it would cut a merged cell
    Merge,
}
/// `pasteBlockWhy(rec, r, c, block)`.
pub fn paste_block_why(rec: &Rec, r: i64, c: i64, block: &Block) -> Option<PasteWhy> {
    if !rec.inside(r, c) {
        return Some(PasteWhy::Out);
    }
    let (h, w) = block.size();
    if h == 0 || w == 0 {
        return Some(PasteWhy::Out);
    }
    let (r, c) = (r as usize, c as usize);
    let nr = rec.nr().max(r + h);
    let nc = rec.nc().max(c + w);
    if nr > MAX_ROWS || nc > MAX_COLS || nr * nc > MAX_CELLS {
        return Some(PasteWhy::Size);
    }
    let one = h == 1 && w == 1;
    for &[a, b, x, y] in &rec.merges {
        if x < r || a > r + h - 1 || y < c || b > c + w - 1 {
            continue;
        }
        if a >= r && x < r + h && b >= c && y < c + w {
            continue;
        }
        if one && a == r && b == c {
            continue;
        }
        return Some(PasteWhy::Merge);
    }
    None
}
/// `pasteBlock(rec, r, c, block, { sizes })`: the block put down with its top left cell at (r, c): text, formulas (moved), fills and
/// text styles, merges. The table grows when the block runs past its edge; `sizes` gives the rows and columns the copied heights and widths.
pub fn paste_block(rec: &Rec, r: i64, c: i64, block: &Block, sizes: bool) -> Option<Rec> {
    if paste_block_why(rec, r, c, block).is_some() {
        return None;
    }
    let (h, w) = block.size();
    let (r, c) = (r as usize, c as usize);
    let mut out = rec.clone();
    if r + h > out.nr() {
        out = insert_rows(&out, out.nr() as i64, (r + h - out.nr()) as i64, 'd')?;
    }
    if c + w > out.nc() {
        out = insert_cols(&out, out.nc() as i64, (c + w - out.nc()) as i64)?;
    }
    let one = h == 1 && w == 1;
    out.merges.retain(|&[a, b, x, y]| x < r || a > r + h - 1 || y < c || b > c + w - 1 || (one && a == r && b == c));
    let (dr, dc) = block.from.map_or((0, 0), |(fr, fc)| (r as i64 - fr as i64, c as i64 - fc as i64));
    for i in 0..h {
        for j in 0..w {
            let src_cell = block.cells.get(i).and_then(|x| x.get(j)).cloned().unwrap_or_default();
            let mut src = cell_obj(&src_cell);
            let had = cell_obj(&out.cell(r + i, c + j));
            let s = src.get("s").and_then(Value::as_str).unwrap_or("").to_string();
            let s = if block.from.is_some() { move_formula(&s, dr, dc) } else { s };
            src.insert("s".into(), s.clone().into());
            // spreadsheet cells bring text only: the cell they land in keeps how it looks
            let mut next = if block.looks.is_some() {
                src
            } else {
                let mut n = had.clone();
                n.insert("s".into(), s.into());
                n
            };
            if let Some(lk) = had.get("lk").filter(|v| js::truthy(Some(v))) {
                next.insert("lk".into(), lk.clone());
            }
            if let Some(looks) = &block.looks {
                let base = out.style.of_kind(out.kind(r + i)).clone();
                let look = looks.get(i).and_then(|x| x.get(j)).cloned().unwrap_or_default();
                for p in ["a", "h", "c", "bg"] {
                    let v = look.get(p);
                    let b = match p {
                        "a" => Some(Value::String(base.a.clone())),
                        "h" => Some(num_v(base.h)),
                        "c" => base.c.clone(),
                        _ => base.bg.clone(),
                    };
                    if v.is_none() || veq(v, b.as_ref()) {
                        next.remove(p);
                    } else if let Some(v) = v {
                        next.insert(p.into(), v.clone());
                    }
                }
            }
            out.set_cell_at(r + i, c + j, tidy(next));
        }
    }
    for &[a, b, x, y] in &block.merges {
        out.merges.push([r + a, c + b, r + x, c + y]);
    }
    if sizes && let (Some(rows), Some(cols)) = (&block.rows, &block.cols) {
        for i in 0..h {
            if let (Some(slot), Some(v)) = (out.rows.get_mut(r + i), rows.get(i)) {
                *slot = *v;
            }
        }
        for j in 0..w {
            if let (Some(slot), Some(v)) = (out.cols.get_mut(c + j), cols.get(j)) {
                *slot = *v;
            }
        }
    }
    recl(&out)
}
/// `clearBlock(rec, r0, c0, r1, c1)`: a block of cells emptied (cut): their text and own looks go, and the merges wholly inside.
pub fn clear_block(rec: &Rec, r0: i64, c0: i64, r1: i64, c1: i64) -> Option<Rec> {
    let (r0, r1, c0, c1) = (r0.min(r1), r0.max(r1), c0.min(c1), c0.max(c1));
    if !rec.inside(r0, c0) || !rec.inside(r1, c1) {
        return None;
    }
    let (r0, c0, r1, c1) = (r0 as usize, c0 as usize, r1 as usize, c1 as usize);
    let mut out = rec.clone();
    for r in r0..=r1 {
        for c in c0..=c1 {
            let lk = cell_obj(&out.cell(r, c)).get("lk").cloned().filter(|v| js::truthy(Some(v)));
            let v = match lk {
                Some(lk) => {
                    let mut o = Map::new();
                    o.insert("s".into(), "".into());
                    o.insert("lk".into(), lk);
                    tidy(o)
                }
                None => Value::String(String::new()),
            };
            out.set_cell_at(r, c, v);
        }
    }
    out.merges.retain(|&[a, b, x, y]| !(a >= r0 && x <= r1 && b >= c0 && y <= c1));
    recl(&out)
}

// ---------------------------------------------------------------------------- layout

/// A border run `{ x1, y1, x2, y2 }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}
/// A text of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub s: String,
    pub ha: &'static str,
    pub va: &'static str,
    pub r: usize,
    pub c: usize,
    pub color: Option<Value>,
}
/// A cell background.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub color: Value,
}
/// A cell that shows (a merge once).
#[derive(Clone, Debug, PartialEq)]
pub struct CellBox {
    pub r: usize,
    pub c: usize,
    pub r1: usize,
    pub c1: usize,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// What `layout` returns: where everything is, in the table's own frame (top left corner at 0,0, y down the page as negative numbers).
#[derive(Clone, Debug, PartialEq)]
pub struct Geo {
    pub w: f64,
    pub h: f64,
    pub col_x: Vec<f64>,
    pub row_y: Vec<f64>,
    pub row_h: Vec<f64>,
    pub lines: Vec<Line>,
    pub texts: Vec<Text>,
    pub fills: Vec<Fill>,
    pub cells: Vec<CellBox>,
    pub shown: Vec<Vec<String>>,
}
impl Geo {
    /// The JavaScript object.
    pub fn to_value(&self) -> Value {
        let n = |v: &[f64]| Value::Array(v.iter().map(|x| num_v(*x)).collect());
        let mut o = Map::new();
        o.insert("w".into(), num_v(self.w));
        o.insert("h".into(), num_v(self.h));
        o.insert("colX".into(), n(&self.col_x));
        o.insert("rowY".into(), n(&self.row_y));
        o.insert("rowH".into(), n(&self.row_h));
        o.insert(
            "lines".into(),
            Value::Array(
                self.lines
                    .iter()
                    .map(|l| serde_json::json!({"x1": num_v(l.x1), "y1": num_v(l.y1), "x2": num_v(l.x2), "y2": num_v(l.y2)}))
                    .collect(),
            ),
        );
        o.insert(
            "texts".into(),
            Value::Array(
                self.texts
                    .iter()
                    .map(|t| {
                        let mut m = Map::new();
                        m.insert("x".into(), num_v(t.x));
                        m.insert("y".into(), num_v(t.y));
                        m.insert("h".into(), num_v(t.h));
                        m.insert("s".into(), t.s.clone().into());
                        m.insert("ha".into(), t.ha.into());
                        m.insert("va".into(), t.va.into());
                        m.insert("r".into(), Value::from(t.r as u64));
                        m.insert("c".into(), Value::from(t.c as u64));
                        if let Some(c) = &t.color {
                            m.insert("color".into(), c.clone());
                        }
                        Value::Object(m)
                    })
                    .collect(),
            ),
        );
        o.insert("fills".into(), Value::Array(self.fills.iter().map(|f| serde_json::json!({"x0": num_v(f.x0), "y0": num_v(f.y0), "x1": num_v(f.x1), "y1": num_v(f.y1), "color": f.color})).collect()));
        o.insert(
            "cells".into(),
            Value::Array(self.cells.iter().map(|k| serde_json::json!({"r": k.r, "c": k.c, "r1": k.r1, "c1": k.c1, "x0": num_v(k.x0), "y0": num_v(k.y0), "x1": num_v(k.x1), "y1": num_v(k.y1)})).collect()),
        );
        o.insert(
            "shown".into(),
            Value::Array(self.shown.iter().map(|r| Value::Array(r.iter().map(|s| Value::String(s.clone())).collect())).collect()),
        );
        Value::Object(o)
    }
}
/// `layout(rec, { measure, field, shown })`. Row r spans `row_y[r]` … `row_y[r + 1]`, both at or below 0.
pub fn layout(rec: &Rec, e: &Eval, shown: Option<&Vec<Vec<String>>>) -> Geo {
    let (nr, nc) = (rec.nr(), rec.nc());
    let st = &rec.style;
    let m = st.margin;
    let text = shown.cloned().unwrap_or_else(|| display(rec, e));
    let tx = |r: usize, c: usize| text.get(r).and_then(|x| x.get(c)).cloned().unwrap_or_default();
    let cover = cover_of(rec);
    let mut need = rec.rows.clone();
    let block_h = |s: &str, h: f64| {
        let n = s.split('\n').count() as f64;
        h + (n - 1.0) * h * LINE_SPACING
    };
    for r in 0..nr {
        for c in 0..nc {
            if let Some(k) = cover.get(&(r * nc + c))
                && (k.hidden || k.r1 > k.r0)
            {
                continue;
            }
            let s = tx(r, c);
            if !s.is_empty()
                && let Some(slot) = need.get_mut(r)
            {
                *slot = js::max(*slot, block_h(&s, rec.cell_height(r, c)) + 2.0 * m);
            }
        }
    }
    let mut col_x = vec![0.0];
    let mut row_y = vec![0.0];
    for w in &rec.cols {
        col_x.push(col_x.last().copied().unwrap_or(0.0) + w);
    }
    for h in &need {
        row_y.push(row_y.last().copied().unwrap_or(0.0) - h);
    }
    let cx = |i: usize| col_x.get(i).copied().unwrap_or(f64::NAN);
    let ry = |i: usize| row_y.get(i).copied().unwrap_or(f64::NAN);
    let (mut texts, mut fills, mut cells) = (Vec::new(), Vec::new(), Vec::new());
    for r in 0..nr {
        for c in 0..nc {
            let k = cover.get(&(r * nc + c));
            if k.is_some_and(|k| k.hidden) {
                continue;
            }
            let (r1, c1) = k.map_or((r, c), |k| (k.r1, k.c1));
            let (x0, x1, y0, y1) = (cx(c), cx(c1 + 1), ry(r), ry(r1 + 1));
            cells.push(CellBox { r, c, r1, c1, x0, y0, x1, y1 });
            let cell = rec.cell(r, c);
            let ks = st.of_kind(rec.kind(r));
            let own = cell.as_object();
            let bg = own.and_then(|o| o.get("bg")).cloned().or_else(|| ks.bg.clone());
            if let Some(bg) = bg {
                fills.push(Fill { x0, y0, x1, y1, color: bg });
            }
            let s = tx(r, c);
            if s.is_empty() {
                continue;
            }
            let a = own.and_then(|o| o.get("a")).and_then(Value::as_str).filter(|a| !a.is_empty()).map_or(ks.a.clone(), str::to_string);
            let h = rec.cell_height(r, c);
            let color = own.and_then(|o| o.get("c")).cloned().or_else(|| ks.c.clone());
            let a1 = a.chars().next().unwrap_or('M');
            let a2 = a.chars().nth(1).unwrap_or('C');
            let ha = if a2 == 'L' {
                "left"
            } else if a2 == 'R' {
                "right"
            } else {
                "center"
            };
            let va = if a1 == 'T' {
                "top"
            } else if a1 == 'B' {
                "bottom"
            } else {
                "middle"
            };
            texts.push(Text {
                x: if ha == "left" {
                    x0 + m
                } else if ha == "right" {
                    x1 - m
                } else {
                    (x0 + x1) / 2.0
                },
                y: if va == "top" {
                    y0 - m
                } else if va == "bottom" {
                    y1 + m
                } else {
                    (y0 + y1) / 2.0
                },
                h,
                s,
                ha,
                va,
                r,
                c,
                color,
            });
        }
    }
    // borders: one unit edge at a time, then joined
    let nb = |r: i64, c: i64, side: char| -> bool {
        if !rec.inside(r, c) {
            return false;
        }
        rec.cell(r as usize, c as usize).as_object().and_then(|o| o.get("nb")).and_then(Value::as_str).is_some_and(|s| s.contains(side))
    };
    let same_merge = |ra: i64, ca: i64, rb: i64, cb: i64| -> bool {
        let g = |r: i64, c: i64| if r < 0 || c < 0 { None } else { cover.get(&(r as usize * nc + c as usize)) };
        match (g(ra, ca), g(rb, cb)) {
            (Some(a), Some(b)) => a.r0 == b.r0 && a.c0 == b.c0,
            _ => false,
        }
    };
    let mut lines: Vec<Line> = Vec::new();
    for k in 0..=nr {
        let mut run: Option<Line> = None;
        for c in 0..nc {
            let outer = k == 0 || k == nr;
            let (ki, ci) = (k as i64, c as i64);
            let vis = (if outer { st.borders.outer } else { st.borders.h && !same_merge(ki - 1, ci, ki, ci) })
                && !nb(ki - 1, ci, 'B')
                && !nb(ki, ci, 'T');
            if vis {
                match &mut run {
                    Some(l) => l.x2 = cx(c + 1),
                    None => run = Some(Line { x1: cx(c), y1: ry(k), x2: cx(c + 1), y2: ry(k) }),
                }
            } else if let Some(l) = run.take() {
                lines.push(l);
            }
        }
        if let Some(l) = run {
            lines.push(l);
        }
    }
    for k in 0..=nc {
        let mut run: Option<Line> = None;
        for r in 0..nr {
            let outer = k == 0 || k == nc;
            let (ri, ki) = (r as i64, k as i64);
            let vis = (if outer { st.borders.outer } else { st.borders.v && !same_merge(ri, ki - 1, ri, ki) })
                && !nb(ri, ki - 1, 'R')
                && !nb(ri, ki, 'L');
            if vis {
                match &mut run {
                    Some(l) => l.y2 = ry(r + 1),
                    None => run = Some(Line { x1: cx(k), y1: ry(r), x2: cx(k), y2: ry(r + 1) }),
                }
            } else if let Some(l) = run.take() {
                lines.push(l);
            }
        }
        if let Some(l) = run {
            lines.push(l);
        }
    }
    Geo { w: cx(nc), h: -ry(nr), col_x: col_x.clone(), row_y: row_y.clone(), row_h: need, lines, texts, fills, cells, shown: text }
}
/// `cellAt(geo, x, y)`: the cell under a point of the table's own frame (a merged cell answers with its top left cell).
pub fn cell_at(geo: &Geo, x: f64, y: f64) -> Option<(usize, usize)> {
    geo.cells.iter().find(|k| x >= k.x0 && x <= k.x1 && y <= k.y0 && y >= k.y1).map(|k| (k.r, k.c))
}

// ---------------------------------------------------------------------------- text files

/// `parseDelimited(text, { delimiter })`: tab-, comma- or semicolon-separated text to rows of cells. Tabs win; quotes as in CSV.
/// → (rows, delimiter)
pub fn parse_delimited(text: &str, delimiter: Option<&str>) -> (Vec<Vec<String>>, String) {
    let s: &str = text.strip_prefix('\u{feff}').unwrap_or(text);
    if js::trim(s).is_empty() {
        return (Vec::new(), delimiter.filter(|d| !d.is_empty()).unwrap_or(",").to_string());
    }
    let d: String = match delimiter.filter(|d| !d.is_empty()) {
        Some(d) => d.to_string(),
        None => {
            // the first line decides: "1,5;2,5" has decimal commas
            let lines: Vec<&str> = split_lines(s, 6).into_iter().filter(|l| !js::trim(l).is_empty()).collect();
            let first = lines.first().copied().unwrap_or("");
            let n = |t: &str, ch: char| t.matches(ch).count();
            if n(&lines.join("\n"), '\t') > 0 {
                "\t".into()
            } else if n(first, ';') > n(first, ',') {
                ";".into()
            } else {
                ",".into()
            }
        }
    };
    let dc: Option<char> = {
        let mut it = d.chars();
        match (it.next(), it.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    let b: Vec<char> = s.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let (mut row, mut cur, mut q, mut any) = (Vec::<String>::new(), String::new(), false, false);
    let mut i = 0;
    while i < b.len() {
        let ch = at(&b, i);
        if q {
            if ch == '"' {
                if at(&b, i + 1) == '"' && i + 1 < b.len() {
                    cur.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cur.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' && cur.is_empty() {
            q = true;
            any = true;
            i += 1;
            continue;
        }
        if Some(ch) == dc {
            row.push(std::mem::take(&mut cur));
            any = true;
            i += 1;
            continue;
        }
        if ch == '\n' || ch == '\r' {
            if ch == '\r' && at(&b, i + 1) == '\n' && i + 1 < b.len() {
                i += 1;
            }
            row.push(std::mem::take(&mut cur));
            if rows.len() < MAX_ROWS {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
            any = false;
            i += 1;
            continue;
        }
        cur.push(ch);
        any = true;
        i += 1;
    }
    if any || !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        if rows.len() < MAX_ROWS {
            rows.push(row);
        }
    }
    while rows.last().is_some_and(|r| r.iter().all(String::is_empty)) {
        rows.pop();
    }
    (rows.into_iter().map(|r| r.into_iter().take(MAX_COLS).collect()).collect(), d)
}
/// `s.split(/\r?\n/, limit)`.
fn split_lines(s: &str, limit: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while out.len() < limit {
        match rest.find('\n') {
            Some(i) => {
                let line = rest.get(..i).unwrap_or("");
                out.push(line.strip_suffix('\r').unwrap_or(line));
                rest = rest.get(i + 1..).unwrap_or("");
            }
            None => {
                out.push(rest);
                break;
            }
        }
    }
    out
}
/// `toCsv(rows, { delimiter, guard })`: rows to CSV (quoted when needed, CRLF). A text cell starting with = + - @ gets a leading ' so a
/// spreadsheet does not run it.
pub fn to_csv(rows: &[Vec<String>], delimiter: &str, guard: bool) -> String {
    let cell = |v: &String| {
        let mut s = v.clone();
        if guard && s.starts_with(['=', '+', '-', '@', '\t', '\r']) && number_of(&s).is_none() {
            s.insert(0, '\'');
        }
        if s.contains('"') || s.contains(delimiter) || s.contains(['\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(delimiter)).collect::<Vec<_>>().join("\r\n") + "\r\n"
}
/// `tableRows(rec, opts)`: what a table shows, as rows for CSV (a merged cell's text once, the cells under it empty).
pub fn table_rows(rec: &Rec, e: &Eval) -> Vec<Vec<String>> {
    let text = display(rec, e);
    let cover = cover_of(rec);
    let nc = rec.nc();
    text.into_iter()
        .enumerate()
        .map(|(r, row)| {
            row.into_iter()
                .enumerate()
                .map(|(c, s)| if cover.get(&(r * nc + c)).is_some_and(|k| k.hidden) { String::new() } else { s })
                .collect()
        })
        .collect()
}

// ---------------------------------------------------------------------------- the record in a file

const PREFIX: &str = "CCT1:";
/// FNV-1a over the UTF-16 units, in base 36.
pub fn fnv(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    let mut n = u64::from(h);
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}
/// `pack(rec)`: a record as pieces of short ASCII strings. Piece 0 goes on the table's reference, the others (a big table) on objects
/// of its block. None when the table is too big for a file.
pub fn pack(rec: &Rec) -> Option<Vec<Vec<String>>> {
    let json = js::json_stringify(&rec.to_value());
    // ASCII only; a space next to another space is written as its escape, so no part starts or ends with a space (a DXF reader trims them)
    let mut ascii: Vec<char> = Vec::new();
    for ch in json.chars() {
        if ('\u{20}'..='\u{7e}').contains(&ch) {
            ascii.push(ch);
        } else {
            let mut buf = [0u16; 2];
            for u in ch.encode_utf16(&mut buf) {
                ascii.extend(format!("\\u{:04x}", u).chars());
            }
        }
    }
    let mut text = String::new();
    for (i, ch) in ascii.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| ascii.get(p)) == Some(&' ');
        let next = ascii.get(i + 1) == Some(&' ');
        if *ch == ' ' && (prev || next) {
            text.push_str("\\u0020");
        } else {
            text.push(*ch);
        }
    }
    let t: Vec<char> = text.chars().collect();
    let mut chunks: Vec<String> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let mut end = t.len().min(i + MAX_CHUNK);
        while end < t.len() && end > i + 1 && (at(&t, end - 1) == ' ' || at(&t, end) == ' ') {
            end -= 1;
        }
        chunks.push(sub(&t, i, end));
        i = end;
    }
    let per = MAX_PIECE / MAX_CHUNK;
    let n = chunks.len().div_ceil(per).max(1);
    if n > MAX_PIECES {
        return None;
    }
    let mut out = Vec::new();
    for p in 0..n {
        let mut strs = if p == 0 { vec![format!("{PREFIX}H:{n}:{}:{}", t.len(), fnv(&text))] } else { Vec::new() };
        for (k, part) in chunks.iter().skip(p * per).take(per).enumerate() {
            strs.push(format!("{PREFIX}{p}:{}:{part}", k + 1));
        }
        out.push(strs);
    }
    Some(out)
}
/// `unpack(strings)`: every string of every piece (in any order) to the record, or None when a piece is missing or the text was changed.
pub fn unpack(strings: &[String]) -> Option<Rec> {
    let head = crate::tables_cad::pack_head(strings)?;
    if head.pieces < 1 || head.pieces > MAX_PIECES as u64 {
        return None;
    }
    let mut parts: Vec<(u64, u64, &str)> = Vec::new();
    for s in strings {
        let Some(rest) = s.strip_prefix("CCT1:") else { continue };
        let mut it = rest.splitn(3, ':');
        let (Some(a), Some(b), Some(body)) = (it.next(), it.next(), it.next()) else { continue };
        let ok = |x: &str| (1..=4).contains(&x.len()) && x.bytes().all(|c| c.is_ascii_digit());
        if ok(a) && ok(b) {
            parts.push((a.parse().unwrap_or(0), b.parse().unwrap_or(0), body));
        }
    }
    parts.sort_by_key(|p| (p.0, p.1));
    let text: String = parts.iter().map(|p| p.2).collect();
    if text.encode_utf16().count() as u64 != head.length || fnv(&text) != head.check {
        return None;
    }
    let v: Value = serde_json::from_str(&text).ok()?;
    clean_table(&v)
}

// ---------------------------------------------------------------------------- tables other programs wrote

fn align_num(n: &str) -> Option<&'static str> {
    Some(match n {
        "1" => "TL",
        "2" => "TC",
        "3" => "TR",
        "4" => "ML",
        "5" => "MC",
        "6" => "MR",
        "7" => "BL",
        "8" => "BC",
        "9" => "BR",
        _ => return None,
    })
}
fn num_align(a: &str) -> Option<u8> {
    ALIGNS.iter().position(|x| *x == a).and_then(|p| u8::try_from(p + 1).ok())
}
fn row_style(s: &str) -> char {
    match s.to_uppercase().as_str() {
        "_TITLE" => 't',
        "_HEADER" => 'h',
        _ => 'd',
    }
}
fn p<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(|x| x.get(k))
}
fn file_color(c: Option<&Value>) -> Option<Value> {
    let c = c?.as_object()?;
    if let Some(rgb) = is_int(c.get("rgb")).filter(|r| *r >= 0.0) {
        let v = (js::int32(rgb) as i64) & 0xff_ffff;
        return Some(Value::String(format!("#{v:06x}")));
    }
    is_int(c.get("index")).filter(|i| (1.0..=255.0).contains(i)).map(|i| Value::from(i as u64))
}
fn js_pos(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, js::to_number)
}
fn balanced(s: &str) -> bool {
    let mut d = 0i64;
    for ch in s.chars() {
        if ch == '(' {
            d += 1;
        } else if ch == ')' {
            d -= 1;
            if d < 0 {
                return false;
            }
        }
    }
    d == 0
}
/// A file cell whose field is one expression (`\AcExpr (G3*H3) \f "%lu2%pr2%ps[$,]"`) as `{ s: '=G3*H3', d?, pre?, suf? }`.
fn file_formula(x: &Value) -> Option<Map<String, Value>> {
    let f = x.get("field")?;
    let kids = f.get("children")?.as_array().filter(|k| k.len() == 1)?;
    // /^\s*%<\\_FldIdx\s+0>%\s*$/
    let code = f.get("code").map_or(String::new(), |v| if v.is_null() { String::new() } else { js::to_js_string(v) });
    let c = js::trim(&code);
    let rest = c.strip_prefix("%<\\_FldIdx")?;
    let rest2 = rest.trim_start_matches(js::is_ws);
    if rest2.len() == rest.len() || rest2 != "0>%" {
        return None;
    }
    let kc =
        kids.first().and_then(|k| k.get("code")).map_or(String::new(), |v| if v.is_null() { String::new() } else { js::to_js_string(v) });
    let b: Vec<char> = kc.chars().collect();
    // /^\\AcExpr(?:\.[\d.]+)?\s+([\s\S]*?)(?:\s*\\f\s*"([^"]*)")?\s*$/
    let head: Vec<char> = "\\AcExpr".chars().collect();
    if b.get(..head.len())? != head.as_slice() {
        return None;
    }
    let mut i = head.len();
    if at(&b, i) == '.' {
        let mut j = i + 1;
        while at(&b, j).is_ascii_digit() || at(&b, j) == '.' {
            j += 1;
        }
        if j > i + 1 {
            i = j;
        }
    }
    let w0 = i;
    while b.get(i).is_some_and(|c| js::is_ws(*c)) {
        i += 1;
    }
    if i == w0 {
        return None;
    }
    let start = i;
    let mut grp: Option<(usize, Option<String>)> = None;
    for e in start..=b.len() {
        // optional group: \s*\\f\s*"([^"]*)" then \s*$
        let mut j = e;
        while b.get(j).is_some_and(|c| js::is_ws(*c)) {
            j += 1;
        }
        if at(&b, j) == '\\' && at(&b, j + 1) == 'f' && j + 1 < b.len() {
            j += 2;
            while b.get(j).is_some_and(|c| js::is_ws(*c)) {
                j += 1;
            }
            if at(&b, j) == '"' && j < b.len() {
                let q0 = j + 1;
                let mut q = q0;
                while q < b.len() && at(&b, q) != '"' {
                    q += 1;
                }
                if q < b.len() {
                    let mut z = q + 1;
                    while b.get(z).is_some_and(|c| js::is_ws(*c)) {
                        z += 1;
                    }
                    if z == b.len() {
                        grp = Some((e, Some(sub(&b, q0, q))));
                        break;
                    }
                }
            }
        }
        if b.get(e..).is_some_and(|t| t.iter().all(|c| js::is_ws(*c))) {
            grp = Some((e, None));
            break;
        }
    }
    let (e, fmt) = grp?;
    let mut expr = js::trim(&sub(&b, start, e)).to_string();
    while expr.starts_with('(')
        && expr.ends_with(')')
        && expr.chars().count() >= 2
        && balanced(&expr.chars().skip(1).take(expr.chars().count() - 2).collect::<String>())
    {
        expr = js::trim(&expr.chars().skip(1).take(expr.chars().count() - 2).collect::<String>()).to_string();
    }
    if expr.is_empty() || expr.contains("%<") {
        return None;
    }
    let mut out = Map::new();
    out.insert("s".into(), format!("={expr}").into());
    let fmt = fmt.unwrap_or_default();
    let shown = x.get("value").filter(|v| !v.is_null()).map_or(String::new(), js::to_js_string);
    // /%ps\[([^,\]]*),([^\]]*)\]/
    let mut pre = String::new();
    if let Some(k) = fmt.find("%ps[") {
        let tail = fmt.get(k + 4..).unwrap_or("");
        if let Some(comma) = tail.find(',')
            && !tail.get(..comma).is_some_and(|x| x.contains(']'))
        {
            let after = tail.get(comma + 1..).unwrap_or("");
            if let Some(close) = after.find(']') {
                let (p1, p2) = (tail.get(..comma).unwrap_or(""), after.get(..close).unwrap_or(""));
                if !p1.is_empty() {
                    out.insert("pre".into(), p1.into());
                    pre = p1.to_string();
                }
                if !p2.is_empty() {
                    out.insert("suf".into(), p2.into());
                }
            }
        }
    }
    // /-?\d+(?:\.(\d+))?/ in shown.slice(pre.length)
    let units: Vec<u16> = shown.encode_utf16().collect();
    let tail = String::from_utf16_lossy(units.get(pre.encode_utf16().count()..).unwrap_or(&[]));
    let tb: Vec<char> = tail.chars().collect();
    let mut k = 0;
    while k < tb.len() {
        let mut j = k;
        if at(&tb, j) == '-' {
            j += 1;
        }
        let d0 = j;
        while at(&tb, j).is_ascii_digit() && j < tb.len() {
            j += 1;
        }
        if j > d0 {
            let mut dec = 0;
            if at(&tb, j) == '.' && j < tb.len() {
                let f0 = j + 1;
                let mut z = f0;
                while at(&tb, z).is_ascii_digit() && z < tb.len() {
                    z += 1;
                }
                if z > f0 {
                    dec = z - f0;
                }
            }
            out.insert("d".into(), Value::from(dec as u64));
            break;
        }
        k += 1;
    }
    Some(out)
}
/// `fromFileTable(t, { plain, styles })`: a table as a DWG reader gives it (rows, columns, cells, merged) to a record. `plain` turns a
/// cell's multi-line text codes into plain text; `styles` = `{ title, header, data: { h, a, c? }, margin }`. Block cells keep their place
/// but show nothing.
pub fn from_file_table(t: &Value, plain: &dyn Fn(&str) -> String, styles: Option<&Value>) -> Option<Rec> {
    let rows_in = t.get("rows")?.as_array().filter(|a| !a.is_empty())?;
    let cols_in = t.get("columns")?.as_array().filter(|a| !a.is_empty())?;
    let cells_in = t.get("cells")?.as_array()?;
    let first_h = || -> Option<Value> {
        for row in cells_in {
            for x in row.as_array().into_iter().flatten() {
                let h = p(p(Some(x), "overrides"), "textHeight")
                    .filter(|v| !v.is_null())
                    .or_else(|| p(p(Some(x), "contentFormat"), "textHeight"));
                if let Some(h) = h
                    && js::to_number(h) > 0.0
                {
                    return Some(h.clone());
                }
            }
        }
        None
    };
    let data_h = {
        let a = pos(p(p(styles, "data"), "h"), f64::NAN);
        let b = pos(first_h().as_ref(), f64::NAN);
        if a.is_finite() && a != 0.0 {
            a
        } else if b.is_finite() && b != 0.0 {
            b
        } else {
            let m = js::min_of(rows_in.iter().map(|r| js_pos(r.get("height"))).filter(|h| *h > 0.0));
            pos(Some(&num_v(m / 2.0)), 2.5)
        }
    };
    let mut raw = Map::new();
    let sname = str_of(t.get("styleName"), MAX_NAME);
    raw.insert("name".into(), if sname.is_empty() { "Standard".into() } else { sname }.into());
    if let Some(m) = finite(p(styles, "margin")) {
        raw.insert("margin".into(), num_v(m));
    }
    let kind = |k: &str, a: &str, h: f64| {
        let s = p(styles, k).filter(|v| js::truthy(Some(v))).cloned();
        s.unwrap_or_else(|| serde_json::json!({ "h": num_v(h), "a": a }))
    };
    raw.insert("title".into(), kind("title", "MC", data_h * 4.0 / 3.0));
    raw.insert("header".into(), kind("header", "MC", data_h));
    raw.insert("data".into(), kind("data", "ML", data_h));
    let style = clean_style(Some(&Value::Object(raw)), data_h);
    let kinds: String = rows_in
        .iter()
        .map(|r| row_style(&r.get("style").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_js_string)))
        .collect();
    let kind_at = |r: usize| kinds.chars().nth(r).unwrap_or('d');
    let merges: Vec<Value> = t
        .get("merged")
        .and_then(Value::as_array)
        .map(|m| {
            m.iter()
                .map(|m| {
                    Value::Array(["top", "left", "bottom", "right"].iter().map(|k| m.get(*k).cloned().unwrap_or(Value::Null)).collect())
                })
                .collect()
        })
        .unwrap_or_default();
    let mut blocks = 0usize;
    // (r, c, the file's own formula, the text it showed)
    let mut formulas: Vec<(usize, usize, Map<String, Value>, String)> = Vec::new();
    let mut cells: Vec<Value> = Vec::new();
    for (r, row) in cells_in.iter().enumerate() {
        let mut out_row = Vec::new();
        for (c, x) in row.as_array().into_iter().flatten().enumerate() {
            if !js::truthy(Some(x)) || js::truthy(x.get("covered")) {
                out_row.push(Value::String(String::new()));
                continue;
            }
            if x.get("type").and_then(Value::as_str) == Some("block") {
                blocks += 1;
                out_row.push(Value::String(String::new()));
                continue;
            }
            let val = x.get("value").filter(|v| !v.is_null()).map_or(String::new(), js::to_js_string);
            let mut o = Map::new();
            o.insert("s".into(), str_of(Some(&Value::String(plain(&val))), MAX_TEXT).into());
            if let Some(fx) = file_formula(x) {
                formulas.push((r, c, fx, o.get("s").and_then(Value::as_str).unwrap_or("").to_string()));
            }
            let base = style.of_kind(kind_at(r));
            let ov = x.get("overrides");
            let al = p(ov, "align").filter(|v| !v.is_null()).or_else(|| x.get("align"));
            if let Some(a) = al.map(js::to_js_string).and_then(|k| align_num(&k))
                && a != base.a
            {
                o.insert("a".into(), a.into());
            }
            let h = p(ov, "textHeight").filter(|v| !v.is_null()).or_else(|| {
                if js::truthy(p(p(Some(x), "contentFormat"), "overrides")) { p(p(Some(x), "contentFormat"), "textHeight") } else { None }
            });
            if let Some(h) = h
                && js::to_number(h) > 0.0
                && (js::to_number(h) - base.h).abs() > 1e-9
            {
                o.insert("h".into(), h.clone());
            }
            if let Some(c) = file_color(p(ov, "color")) {
                o.insert("c".into(), c);
            }
            if !js::truthy(p(ov, "fillNone"))
                && let Some(c) = file_color(p(ov, "background"))
            {
                o.insert("bg".into(), c);
            }
            if let Some(b) = p(ov, "borders").filter(|v| js::truthy(Some(v))) {
                let nb: String = ["top", "right", "bottom", "left"]
                    .iter()
                    .enumerate()
                    .map(|(i, k)| {
                        if b.get(*k).is_some_and(|s| js::truthy(Some(s)) && s.get("visible") == Some(&Value::Bool(false))) {
                            "TRBL".chars().nth(i).unwrap_or(' ')
                        } else {
                            ' '
                        }
                    })
                    .filter(|c| *c != ' ')
                    .collect();
                if !nb.is_empty() {
                    o.insert("nb".into(), nb.into());
                }
            }
            out_row.push(Value::Object(o));
        }
        cells.push(Value::Array(out_row));
    }
    let build = |cells: &Vec<Value>| {
        clean_table(&serde_json::json!({
            "cols": cols_in.iter().map(|c| c.get("width").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(),
            "rows": rows_in.iter().map(|r| r.get("height").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(),
            "kinds": kinds, "cells": cells, "merges": merges, "style": style.to_value(), "note": "file"
        }))
    };
    // cell formulas of the file become formulas here, each only when CadCraft's value reads exactly as the file shows it
    if !formulas.is_empty() && build(&cells).is_some() {
        let set = |cells: &mut Vec<Value>, r: usize, c: usize, f: &dyn Fn(&mut Map<String, Value>)| {
            if let Some(Value::Object(o)) = cells.get_mut(r).and_then(Value::as_array_mut).and_then(|row| row.get_mut(c)) {
                f(o);
            }
        };
        for (r, c, fx, _) in &formulas {
            set(&mut cells, *r, *c, &|o| {
                for (k, v) in fx {
                    o.insert(k.clone(), v.clone());
                }
            });
        }
        for _pass in 0..3 {
            let rec = build(&cells);
            let shown = rec.as_ref().map(|r| display(r, &Eval::default()));
            let mut bad = 0;
            if let (Some(rec), Some(shown)) = (&rec, &shown) {
                for r in 0..rec.nr() {
                    for c in 0..rec.nc() {
                        let Some((_, _, fx, was)) = formulas.iter().find(|f| f.0 == r && f.1 == c) else { continue };
                        let cur_s = fx.get("s").and_then(Value::as_str).unwrap_or("");
                        let shown_here = shown.get(r).and_then(|x| x.get(c)).map_or("", String::as_str);
                        if cur_s != was && shown_here != was {
                            set(&mut cells, r, c, &|o| {
                                for k in ["d", "pre", "suf"] {
                                    o.remove(k);
                                }
                                o.insert("s".into(), was.clone().into());
                            });
                            bad += 1;
                        }
                    }
                }
            }
            if bad == 0 {
                break;
            }
        }
    }
    let mut rec = build(&cells)?;
    if blocks > 0 {
        rec.block_cells = Some(blocks);
    }
    Some(rec)
}
/// `toFileTable(rec, { shown, field })`: a record as the model dwg/table-write.js writes as a real table object (text cells; formulas as
/// their values).
pub fn to_file_table(rec: &Rec, e: &Eval, shown: Option<&Vec<Vec<String>>>) -> Value {
    let text = shown.cloned().unwrap_or_else(|| display(rec, e));
    let cover = cover_of(rec);
    let nc = rec.nc();
    let style_of = |k: char| match k {
        't' => "_TITLE",
        'h' => "_HEADER",
        _ => "_DATA",
    };
    let mcode = |s: &str| {
        let mut o = String::new();
        for ch in s.chars() {
            match ch {
                '\\' => o.push_str("\\\\"),
                '{' | '}' => {
                    o.push('\\');
                    o.push(ch);
                }
                '\n' => o.push_str("\\P"),
                _ => o.push(ch),
            }
        }
        o
    };
    let cells: Vec<Value> = (0..rec.nr())
        .map(|r| {
            Value::Array(
                (0..nc)
                    .map(|c| {
                        let cell = rec.cell(r, c);
                        let k = cover.get(&(r * nc + c));
                        let own = cell.as_object();
                        let base = rec.style.of_kind(rec.kind(r));
                        let a =
                            own.and_then(|o| o.get("a")).and_then(Value::as_str).filter(|a| !a.is_empty()).unwrap_or(&base.a).to_string();
                        let hidden = k.is_some_and(|k| k.hidden);
                        let mut out = Map::new();
                        out.insert("type".into(), "text".into());
                        out.insert(
                            "value".into(),
                            if hidden { String::new() } else { mcode(text.get(r).and_then(|x| x.get(c)).map_or("", String::as_str)) }
                                .into(),
                        );
                        out.insert("style".into(), style_of(rec.kind(r)).into());
                        out.insert("rotation".into(), 0.into());
                        out.insert("align".into(), num_align(&a).map_or(Value::Null, Value::from));
                        if hidden {
                            out.insert("covered".into(), true.into());
                        } else if let Some(k) = k {
                            out.insert("merged".into(), serde_json::json!({ "rows": k.r1 - k.r0 + 1, "cols": k.c1 - k.c0 + 1 }));
                        }
                        let mut ov = Map::new();
                        if let Some(oa) = own.and_then(|o| o.get("a")).and_then(Value::as_str).filter(|a| !a.is_empty()) {
                            ov.insert("align".into(), num_align(oa).map_or(Value::Null, Value::from));
                        }
                        if let Some(h) = own.and_then(|o| o.get("h")).filter(|h| js::truthy(Some(h))) {
                            ov.insert("textHeight".into(), h.clone());
                        }
                        if !ov.is_empty() {
                            out.insert("overrides".into(), Value::Object(ov));
                        }
                        Value::Object(out)
                    })
                    .collect(),
            )
        })
        .collect();
    let mut o = Map::new();
    o.insert("styleName".into(), rec.style.name.clone().into());
    o.insert("flowDirection".into(), 0.into());
    o.insert("titleSuppressed".into(), (!rec.kinds.contains('t')).into());
    o.insert("headerSuppressed".into(), (!rec.kinds.contains('h')).into());
    o.insert(
        "rows".into(),
        Value::Array(
            rec.rows.iter().enumerate().map(|(r, h)| serde_json::json!({ "height": num_v(*h), "style": style_of(rec.kind(r)) })).collect(),
        ),
    );
    o.insert("columns".into(), Value::Array(rec.cols.iter().map(|w| serde_json::json!({ "width": num_v(*w) })).collect()));
    o.insert(
        "merged".into(),
        Value::Array(rec.merges.iter().map(|m| serde_json::json!({ "top": m[0], "left": m[1], "bottom": m[2], "right": m[3] })).collect()),
    );
    o.insert("cells".into(), Value::Array(cells));
    Value::Object(o)
}
