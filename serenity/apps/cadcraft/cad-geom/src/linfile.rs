//! lin-file.js (CadCraft 0.14.0, MW.316): linetype files (.lin) and the ready set of text linetypes. The Linetype
//! manager, the tests and anything that wants the linetypes of a file use it. The model is the one linetypes.rs keeps
//! ([`LtDef`]): `{ name, description, pattern: [numbers], shapes?: [{ el, x, y, s, r, abs?, up?, text, style } |
//! { el, …, n, file }] }` where `el` is the position in `pattern` of the dash or gap the text or shape follows.
//!
//! The file is plain text, a header line and a pattern line for each linetype:
//!
//! ```text
//! *NAME,description
//! A,dash,gap,["TEXT",STYLE,S=size,R=turn|U=turn|A=angle,X=along,Y=aside],dash,[SHAPE,file.shx,S=…,R=…,X=…,Y=…],…
//! ```
//!
//! A dash is positive, a gap negative, a dot 0. R turns the item from the line, U keeps it upright (never upside
//! down), A is an angle from the drawing's X axis; angles are in degrees in the file and radians in the model.
//!
//! ```text
//! read_lin(text)             → { linetypes, errors: [{ line, code, text }] }  every good linetype; a bad one is left
//!                              out with its line number (codes: header, nopattern, number, item, param, limit)
//! write_lin(linetypes)       → the text of a file
//! ready_set(metric)          → our own text linetypes (fence, gas, hot and cold water, drain, power, data, property line)
//! lt_usage(doc, name)        → { objects, layers, blocks }: what uses a linetype now (a manager refuses to delete one in use)
//! missing_shape_files(list)  → the shape files linetypes name that nothing here can supply
//! ```
//!
//! A .lin file is outside input. As in the reference a linetype holds 64 pattern elements and 64 shapes or texts at
//! most, a name and a description 255 characters, a text 64, and an error quotes 80 characters of the line; the
//! number of linetypes is whatever the text holds (the caller bounds the file: the support folder reads 8 MB at most).

use cc_cad::{Doc, js};
use serde_json::{Value, json};

use crate::geom::{deg, rad};
use crate::linetypes::{LtDef, LtItem, LtShape, clean_lt_shapes, lt_shape_strokes};

/// The names a file may give the shapes of ltypeshp instead of their numbers.
const SHAPE_NAMES: [(&str, u32); 5] = [("TRACK1", 130), ("ZIG", 131), ("BOX", 132), ("CIRC1", 133), ("BAT", 134)];
/// The most pattern elements a linetype holds.
pub const MAX_ELEMENTS: usize = 64;

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `num(v)`: a number as the file shows it: 12 significant digits, no trailing zeros.
fn num(v: f64) -> String {
    js::num_to_string(js::str_to_number(&js::to_exponential(v, 11)))
}

/// `/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i`
fn is_num(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let digits = |i: &mut usize| {
        let from = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i = i.saturating_add(1);
        }
        *i > from
    };
    if digits(&mut i) {
        if b.get(i) == Some(&b'.') {
            i = i.saturating_add(1);
            digits(&mut i);
        }
    } else {
        if b.get(i) != Some(&b'.') {
            return false;
        }
        i = i.saturating_add(1);
        if !digits(&mut i) {
            return false;
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i = i.saturating_add(1);
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i = i.saturating_add(1);
        }
        if !digits(&mut i) {
            return false;
        }
    }
    i == b.len()
}

/// `split(s)`: split on commas that are outside quotes and brackets; every part trimmed.
fn split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut depth = 0i64;
    for ch in s.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if !quoted && ch == '[' {
            depth = depth.saturating_add(1);
        } else if !quoted && ch == ']' {
            depth = depth.saturating_sub(1);
        }
        if ch == ',' && !quoted && depth == 0 {
            out.push(core::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out.iter().map(|x| js::trim(x).to_string()).collect()
}

/// A line without its comment (`;` to the end), trimmed. As the reference's `/;.*$/` a comment does not reach across
/// a line or paragraph separator inside the line.
fn bare(line: &str) -> &str {
    let from = line.rfind(['\u{2028}', '\u{2029}']).map_or(0, |i| i.saturating_add(3));
    let cut = line.get(from..).and_then(|tail| tail.find(';')).map(|i| from.saturating_add(i));
    js::trim(cut.and_then(|i| line.get(..i)).unwrap_or(line))
}

/// Why a linetype of a file was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinCode {
    /// not a `*NAME,description` line where one is due, or a name that is empty or over 255 characters
    Header,
    /// no `A,…` line follows the header, or it holds no dash or gap
    NoPattern,
    /// something that is neither a number nor an item in brackets
    Number,
    /// an item that does not read (no closing bracket, before any dash, no style or file, an unknown shape)
    Item,
    /// an item's `S= R= U= A= X= Y=` that does not read
    Param,
    /// more than 64 pattern elements
    Limit,
}

impl LinCode {
    /// The reference's word for it (the manager's line is `ltm.err.<code>`).
    pub fn code(self) -> &'static str {
        match self {
            LinCode::Header => "header",
            LinCode::NoPattern => "nopattern",
            LinCode::Number => "number",
            LinCode::Item => "item",
            LinCode::Param => "param",
            LinCode::Limit => "limit",
        }
    }
}

/// One refusal: the line (from 1), why, and the text at fault (80 characters at most).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinError {
    pub line: usize,
    pub code: LinCode,
    pub text: String,
}

/// What a .lin file held.
#[derive(Clone, Debug, PartialEq)]
pub struct LinFile {
    pub linetypes: Vec<LtDef>,
    pub errors: Vec<LinError>,
}

/// `item(body, el)`: one bracket item → the shape record (as the cleaning takes it), or what is wrong with it.
fn item(body: &str, el: usize) -> Result<Value, (LinCode, Option<String>)> {
    let parts = split(body);
    let (Some(first), Some(second)) = (parts.first().filter(|f| !f.is_empty()), parts.get(1)) else {
        return Err((LinCode::Item, None));
    };
    let mut rec = if first.starts_with('"') {
        if !first.ends_with('"') || first.len() < 2 {
            return Err((LinCode::Item, None));
        }
        let text = first.get(1..first.len().saturating_sub(1)).unwrap_or("");
        json!({ "el": el, "text": js::slice16(text, 64), "style": second })
    } else {
        let n = if first.bytes().all(|b| b.is_ascii_digit()) {
            // a number too long to be a shape number is refused like any other out of range
            first.parse::<u32>().ok()
        } else {
            let up = first.to_uppercase();
            SHAPE_NAMES.iter().find(|(name, _)| *name == up).map(|(_, n)| *n)
        };
        match n.filter(|n| (1..=65535).contains(n)) {
            Some(n) => json!({ "el": el, "n": n, "file": second }),
            None => return Err((LinCode::Item, Some(first.clone()))),
        }
    };
    let (mut x, mut y, mut s, mut r) = (0.0, 0.0, 1.0, 0.0);
    let (mut abs, mut up) = (false, false);
    for p in parts.iter().skip(2) {
        let bad = || Err((LinCode::Param, Some(p.clone())));
        // `/^([SRUAXY])\s*=\s*(.*)$/i`: the value runs to the end, and a line end inside it is no value
        let mut chars = p.chars();
        let Some(k) = chars.next().map(|c| c.to_ascii_uppercase()).filter(|c| "SRUAXY".contains(*c)) else { return bad() };
        let Some(value) = js::trim_start(chars.as_str()).strip_prefix('=') else { return bad() };
        let value = js::trim(value);
        if value.contains(['\n', '\r', '\u{2028}', '\u{2029}']) || !is_num(value) {
            return bad();
        }
        let v = parse_float(value);
        match k {
            'S' => {
                if !(v > 0.0) {
                    return bad();
                }
                s = v;
            }
            'X' => x = v,
            'Y' => y = v,
            _ => {
                r = rad(v);
                if k == 'A' {
                    abs = true;
                } else if k == 'U' {
                    up = true;
                }
            }
        }
    }
    if let Some(m) = rec.as_object_mut() {
        for (k, v) in [("x", x), ("y", y), ("s", s), ("r", r)] {
            // a value too large for a number is kept as the cleaning will see it: not finite
            m.insert(k.into(), serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number));
        }
        if abs {
            m.insert("abs".into(), Value::Bool(true));
        }
        if up {
            m.insert("up".into(), Value::Bool(true));
        }
    }
    Ok(rec)
}

/// `parseFloat` of a text that [`is_num`] took: the number it reads (infinite when it is too large for one).
fn parse_float(s: &str) -> f64 {
    js::str_to_number(s)
}

/// 80 UTF-16 units of the text at fault.
fn quote(s: &str) -> String {
    js::slice16(s, 80)
}

/// The pattern line after `A,`: the dashes and gaps and the items between them, or what is wrong and where.
fn pattern_of(pl: &str, name: &str) -> Result<(Vec<f64>, Vec<Value>), (LinCode, String)> {
    // `pl.replace(/^a\s*,/i, '')`: the caller made sure it starts so
    let rest = js::trim_start(pl.get(1..).unwrap_or(""));
    let rest = rest.strip_prefix(',').unwrap_or(rest);
    let mut pattern: Vec<f64> = Vec::new();
    let mut shapes: Vec<Value> = Vec::new();
    for tok in split(rest) {
        if tok.is_empty() {
            continue;
        }
        if tok.starts_with('[') {
            // an item follows a dash or gap
            if !tok.ends_with(']') || pattern.is_empty() {
                return Err((LinCode::Item, tok));
            }
            let body = tok.get(1..tok.len().saturating_sub(1)).unwrap_or("");
            match item(body, pattern.len().saturating_sub(1)) {
                Ok(rec) => shapes.push(rec),
                Err((code, text)) => return Err((code, text.filter(|t| !t.is_empty()).unwrap_or(tok))),
            }
        } else if is_num(&tok) {
            pattern.push(parse_float(&tok));
        } else {
            return Err((LinCode::Number, tok));
        }
        if pattern.len() > MAX_ELEMENTS {
            return Err((LinCode::Limit, name.to_string()));
        }
    }
    if pattern.is_empty() {
        return Err((LinCode::NoPattern, name.to_string()));
    }
    Ok((pattern, shapes))
}

/// Does the pattern line start `A,` (`/^a\s*,/i`)?
fn is_pattern_line(pl: &str) -> bool {
    let mut chars = pl.chars();
    matches!(chars.next(), Some('a' | 'A')) && js::trim_start(chars.as_str()).starts_with(',')
}

/// `readLin(text)`: every good linetype of a .lin file; a bad one is left out and named with its line number.
pub fn read_lin(text: &str) -> LinFile {
    let mut linetypes = Vec::new();
    let mut errors: Vec<LinError> = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // `split(/\r\n|\r|\n/)` (the line ends are ASCII, so the cuts are between characters)
    let bytes = text.as_bytes();
    let mut lines: Vec<&str> = Vec::new();
    let (mut start, mut k) = (0usize, 0usize);
    while let Some(c) = bytes.get(k).copied() {
        if c == b'\r' || c == b'\n' {
            lines.push(text.get(start..k).unwrap_or(""));
            if c == b'\r' && bytes.get(k.saturating_add(1)) == Some(&b'\n') {
                k = k.saturating_add(1);
            }
            start = k.saturating_add(1);
        }
        k = k.saturating_add(1);
    }
    lines.push(text.get(start..).unwrap_or(""));
    let mut i = 0usize;
    while let Some(line) = lines.get(i) {
        let at = i.saturating_add(1);
        i = at;
        let raw = bare(line);
        if raw.is_empty() {
            continue;
        }
        let Some(header) = raw.strip_prefix('*') else {
            errors.push(LinError { line: at, code: LinCode::Header, text: quote(raw) });
            continue;
        };
        let (name, description) = match header.split_once(',') {
            Some((n, d)) => (js::trim(n), js::trim(d)),
            None => (js::trim(header), ""),
        };
        if name.is_empty() || len16(name) > 255 {
            errors.push(LinError { line: at, code: LinCode::Header, text: quote(raw) });
            continue;
        }
        // the pattern line: the next line that holds anything
        let mut j = i;
        while lines.get(j).is_some_and(|l| bare(l).is_empty()) {
            j = j.saturating_add(1);
        }
        let pl = lines.get(j).map_or("", |l| bare(l));
        if !is_pattern_line(pl) {
            errors.push(LinError { line: at, code: LinCode::NoPattern, text: quote(name) });
            continue;
        }
        i = j.saturating_add(1);
        match pattern_of(pl, name) {
            Err((code, text)) => errors.push(LinError { line: i, code, text: quote(&text) }),
            Ok((pattern, shapes)) => linetypes.push(LtDef {
                name: name.to_string(),
                description: js::slice16(description, 255),
                pattern,
                shapes: clean_lt_shapes(&Value::Array(shapes)).unwrap_or_default(),
            }),
        }
    }
    LinFile { linetypes, errors }
}

/// `q(s)`: a text as an item holds it: no quote and no line end.
fn q(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '"' | '\r' | '\n') { '\'' } else { c }).collect()
}

/// `writeLin(list)`: the text of a .lin file; a linetype with no name or no pattern is left out.
pub fn write_lin(list: &[LtDef]) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in list {
        if l.name.is_empty() || l.pattern.is_empty() {
            continue;
        }
        let mut parts = vec!["A".to_string()];
        for (el, v) in l.pattern.iter().enumerate() {
            parts.push(num(*v));
            for s in l.shapes.iter().filter(|x| x.el == el) {
                let turn = num(deg(if s.r.is_nan() { 0.0 } else { s.r }));
                let ang = if s.abs {
                    format!("A={turn}")
                } else if s.up {
                    format!("U={turn}")
                } else {
                    format!("R={turn}")
                };
                let or0 = |v: f64| if v.is_nan() { 0.0 } else { v };
                let tail = format!("S={},{ang},X={},Y={}", num(if s.s > 0.0 { s.s } else { 1.0 }), num(or0(s.x)), num(or0(s.y)));
                parts.push(match &s.item {
                    LtItem::Text { text, style } => {
                        let style = q(style);
                        format!("[\"{}\",{},{tail}]", q(text), if style.is_empty() { "Standard" } else { &style })
                    }
                    LtItem::Shape { n, file } => {
                        let named = SHAPE_NAMES.iter().find(|(_, k)| k == n).map(|(name, _)| *name);
                        let of_ltypeshp =
                            if file.is_empty() { true } else { file.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("ltypeshp")) };
                        let what = match named {
                            Some(name) if of_ltypeshp => name.to_string(),
                            _ => n.to_string(),
                        };
                        let file = q(file);
                        format!("[{what},{},{tail}]", if file.is_empty() { "ltypeshp.shx" } else { &file })
                    }
                });
            }
        }
        let name: String = l.name.chars().map(|c| if matches!(c, ',' | '\r' | '\n') { '_' } else { c }).collect();
        let mut head = format!("*{name}");
        if !l.description.is_empty() {
            head.push(',');
            // `.replace(/\s+/g, ' ')`: a run of white space is one space
            let mut in_space = false;
            for c in q(&l.description).chars() {
                if js::is_ws(c) {
                    if !in_space {
                        head.push(' ');
                    }
                    in_space = true;
                } else {
                    head.push(c);
                    in_space = false;
                }
            }
        }
        out.push(head);
        out.push(parts.join(","));
    }
    if out.is_empty() { String::new() } else { format!("{}\n", out.join("\n")) }
}

/// Our own text linetypes: a dash, then a gap that holds the letters (inch sizes; × 25.4 in a metric drawing):
/// name, description, dash, gap, text, letter height, about the text's width.
const READY: [(&str, &str, f64, f64, &str, f64, f64); 8] = [
    ("FENCE_X", "Fence ---- X ---- X ----", 0.5, 0.2, "X", 0.1, 0.035),
    ("GAS_LINE", "Gas line ---- GAS ---- GAS ----", 0.6, 0.4, "GAS", 0.1, 0.3),
    ("HOT_WATER", "Hot water ---- HW ---- HW ----", 0.6, 0.35, "HW", 0.1, 0.2),
    ("COLD_WATER", "Cold water ---- CW ---- CW ----", 0.6, 0.35, "CW", 0.1, 0.2),
    ("DRAIN_LINE", "Drain ---- D ---- D ----", 0.6, 0.25, "D", 0.1, 0.07),
    ("POWER_LINE", "Power ---- P ---- P ----", 0.6, 0.25, "P", 0.1, 0.07),
    ("DATA_LINE", "Data ---- DATA ---- DATA ----", 0.6, 0.5, "DATA", 0.1, 0.4),
    ("PROPERTY_LINE", "Property line ---- PL ---- PL ----", 0.8, 0.3, "PL", 0.1, 0.15),
];

/// `readySet(metric)`: the ready text linetypes, each text centred in its gap, half a letter height down, upright.
pub fn ready_set(metric: bool) -> Vec<LtDef> {
    let k = if metric { 25.4 } else { 1.0 };
    let f = |v: f64| js::str_to_number(&js::to_exponential(v * k, 11));
    READY
        .iter()
        .map(|(name, description, dash, gap, text, h, w)| LtDef {
            name: (*name).to_string(),
            description: (*description).to_string(),
            pattern: vec![f(*dash), -f(*gap)],
            shapes: vec![LtShape {
                el: 1,
                x: -f(*gap) / 2.0 - f(*w) / 2.0,
                y: -f(*h) / 2.0,
                s: f(*h),
                r: 0.0,
                abs: false,
                up: true,
                item: LtItem::Text { text: (*text).to_string(), style: "Standard".to_string() },
            }],
        })
        .collect()
}

/// What uses a linetype now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LtUsage {
    /// objects with it, in the drawing and in its blocks
    pub objects: usize,
    /// layers that carry it
    pub layers: usize,
    /// of the objects, those inside block definitions
    pub blocks: usize,
    /// objects + layers
    pub total: usize,
}

/// `ltUsage(doc, name)`: the objects (model, sheets, blocks) and layers that name a linetype, in any capitals.
pub fn lt_usage(doc: &Doc, name: &str) -> LtUsage {
    let key = name.to_uppercase();
    let hit = |e: &cc_cad::Entity| matches!(&e.lt, Some(Some(lt)) if lt.to_uppercase() == key);
    let own = doc.every_entity().filter(|e| hit(e)).count();
    let blocks = doc.blocks.values().flat_map(|b| b.entities.iter()).filter(|e| hit(e)).count();
    let layers = doc.layers.values().filter(|l| l.linetype.as_ref().is_some_and(|lt| lt.to_uppercase() == key)).count();
    let objects = own.saturating_add(blocks);
    LtUsage { objects, layers, blocks, total: objects.saturating_add(layers) }
}

/// `missingShapeFiles(doc)`: the shape files the linetypes name that no shape can be had from (the dashes draw
/// without them), each once. The drawing's linetypes are handed over as a list because `cc_cad::Doc` keeps none of
/// their shapes yet.
pub fn missing_shape_files(linetypes: &[LtDef]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in linetypes.iter().flat_map(|l| l.shapes.iter()) {
        if let LtItem::Shape { n, file } = &s.item
            && lt_shape_strokes(file, *n).is_none()
        {
            let name = if file.is_empty() { "ltypeshp.shx".to_string() } else { file.clone() };
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}
