//! fcf.js (CadCraft 0.17.0): feature control frames (geometric tolerances; command TOLERANCE). No DOM.
//!
//! The object (`Obj`): `{ type: 'tolerance', x, y, rot?, s, st, dimstyle?, ann?, as?, layer, color, z? }`; `s` is the content in the
//! text form DXF and DWG use: cells separated by `%%v`, rows by `^J`, symbols as letters of the GDT font written `{\Fgdt;x}`.
//! [`parse_fcf`] / [`format_fcf`] read and write it (a cell that was not changed is written as it came), [`cell_items`] says what
//! a cell shows, [`fcf_layout`] / [`fcf_geometry`] lay the frame out and draw it as plain entities, [`fcf_mirror`] keeps a mirrored
//! frame readable. Same limits and defaults as the JavaScript; the figures are our own line drawings, so no font file is needed.
//!
//! Where the JS reads a field of a hostile object with `+` or `>` coercion, the Rust applies the same coercion through
//! `cc_cad::js::to_number`; a lone surrogate coming out of `\U+D800` becomes U+FFFD.

use std::collections::HashMap;

use cc_cad::entity::{Obj, num};
use cc_cad::js;
use serde_json::{Map, Value};

use crate::font::advance;
use crate::geom::FONT_EM;

pub const CHARACTERISTICS: [&str; 14] = ["j", "r", "i", "f", "b", "a", "g", "c", "e", "u", "d", "k", "h", "t"];
pub const CONDITIONS: [&str; 3] = ["m", "l", "s"];
pub const SYMBOL_LETTERS: [&str; 19] = ["j", "r", "i", "f", "b", "a", "g", "c", "e", "u", "d", "k", "h", "t", "m", "l", "s", "n", "p"];
pub const MAX_STRING: usize = 2048;

fn sym(c: &str) -> String {
    format!("{{\\Fgdt;{c}}}")
}

/// What a cell shows: a symbol (a letter of the GDT font) or a run of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Sym(String),
    Text(String),
}

impl Item {
    pub fn sym(&self) -> Option<&str> {
        match self {
            Item::Sym(s) => Some(s),
            Item::Text(_) => None,
        }
    }
}

fn is_hex4(s: &[char]) -> bool {
    s.len() >= 4 && s.iter().take(4).all(|c| c.is_ascii_hexdigit())
}

fn gdt_font(name: &str) -> bool {
    // /^(amg)?dt|^gdt/i
    let l = name.to_lowercase();
    l.starts_with("dt") || l.starts_with("amgdt") || l.starts_with("gdt")
}

/// What a cell shows. Format codes we do not draw (\H, \A, \C, \W, \Q, \T, \L, \O, other fonts) are skipped here and stay in the string.
pub fn cell_items(raw: &str) -> Vec<Item> {
    let s: Vec<char> = raw.chars().collect();
    let n = s.len();
    let at = |i: usize| s.get(i).copied();
    let mut out: Vec<Item> = Vec::new();
    let mut stack: Vec<bool> = Vec::new();
    let mut gdt = false;
    let mut text = String::new();
    fn flush(out: &mut Vec<Item>, text: &mut String) {
        if !text.is_empty() {
            out.push(Item::Text(std::mem::take(text)));
        }
    }
    let push = |ch: char, gdt: bool, out: &mut Vec<Item>, text: &mut String| {
        let low = ch.to_lowercase().to_string();
        if gdt && SYMBOL_LETTERS.contains(&low.as_str()) {
            flush(out, text);
            out.push(Item::Sym(low));
        } else {
            text.push(ch);
        }
    };
    let find_semi = |from: usize| -> Option<usize> { (from..n).find(|&k| s.get(k) == Some(&';')) };
    let mut i = 0usize;
    while i < n {
        let ch = match at(i) {
            Some(c) => c,
            None => break,
        };
        if ch == '{' {
            stack.push(gdt);
            i += 1;
            continue;
        }
        if ch == '}' {
            gdt = stack.pop().unwrap_or(false);
            i += 1;
            continue;
        }
        if ch == '\\' && i + 1 < n {
            let c = at(i + 1).unwrap_or(' ');
            if c == '\\' || c == '{' || c == '}' {
                push(c, gdt, &mut out, &mut text);
                i += 2;
                continue;
            }
            if c == 'U' && at(i + 2) == Some('+') && is_hex4(s.get(i + 3..).unwrap_or(&[])) {
                let hex: String = s.iter().skip(i + 3).take(4).collect();
                let code = u32::from_str_radix(&hex, 16).unwrap_or(0xfffd);
                push(char::from_u32(code).unwrap_or('\u{fffd}'), gdt, &mut out, &mut text);
                i += 7;
                continue;
            }
            if "LlOoKk".contains(c) {
                i += 2;
                continue;
            }
            if c == 'P' || c == '~' {
                push(' ', gdt, &mut out, &mut text);
                i += 2;
                continue;
            }
            let end = find_semi(i + 2);
            if "FfHACcQTWp".contains(c)
                && let Some(e) = end
            {
                if c == 'F' || c == 'f' {
                    let name: String = s.iter().skip(i + 2).take(e - (i + 2)).collect();
                    gdt = gdt_font(&name);
                }
                i = e + 1;
                continue;
            }
            if c == 'S'
                && let Some(e) = end
            {
                let inner: String = s.iter().skip(i + 2).take(e - (i + 2)).collect();
                let mut replaced = false;
                for k in inner.chars() {
                    let k = if !replaced && (k == '^' || k == '#') {
                        replaced = true;
                        '/'
                    } else {
                        k
                    };
                    push(k, gdt, &mut out, &mut text);
                }
                i = e + 1;
                continue;
            }
            push(ch, gdt, &mut out, &mut text);
            i += 1;
            continue;
        }
        if ch == '%' && at(i + 1) == Some('%') {
            let c = at(i + 2).map(|c| c.to_lowercase().to_string()).unwrap_or_default();
            match c.as_str() {
                "c" => {
                    flush(&mut out, &mut text);
                    out.push(Item::Sym("n".into()));
                    i += 3;
                    continue;
                }
                "d" => {
                    text.push('°');
                    i += 3;
                    continue;
                }
                "p" => {
                    text.push('±');
                    i += 3;
                    continue;
                }
                "%" => {
                    text.push('%');
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }
        push(ch, gdt, &mut out, &mut text);
        i += 1;
    }
    flush(&mut out, &mut text);
    out
}

fn plain(items: &[Item]) -> String {
    items
        .iter()
        .map(|x| match x {
            Item::Sym(s) | Item::Text(s) => s.as_str(),
        })
        .collect()
}
pub fn text_of_items(items: &[Item]) -> String {
    items
        .iter()
        .map(|x| match x {
            Item::Sym(s) if s == "n" => "⌀",
            Item::Sym(_) => "",
            Item::Text(t) => t.as_str(),
        })
        .collect()
}

/// A tolerance cell: a diameter sign, the value, a material condition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tol {
    pub dia: bool,
    pub value: String,
    pub cond: String,
}
/// A datum cell: the reference letter and a material condition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Datum {
    pub rf: String,
    pub cond: String,
}

pub fn tol_of_items(items: &[Item]) -> Tol {
    let mut list: Vec<Item> = items.to_vec();
    let mut dia = false;
    let mut cond = String::new();
    if list.first().and_then(Item::sym) == Some("n") {
        dia = true;
        list.remove(0);
    }
    if let Some(l) = list.last().and_then(Item::sym)
        && CONDITIONS.contains(&l)
    {
        cond = l.to_string();
        list.pop();
    }
    Tol { dia, value: text_of_items(&list), cond }
}
pub fn datum_of_items(items: &[Item]) -> Datum {
    let mut list: Vec<Item> = items.to_vec();
    let mut cond = String::new();
    if let Some(l) = list.last().and_then(Item::sym)
        && CONDITIONS.contains(&l)
    {
        cond = l.to_string();
        list.pop();
    }
    Datum { rf: text_of_items(&list), cond }
}

pub fn empty_tol() -> Tol {
    Tol::default()
}
pub fn empty_datum() -> Datum {
    Datum::default()
}

/// The cell text each part of a frame row came with (kept so an unchanged cell is written as it came).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    pub symbol: Option<String>,
    pub tol1: Option<String>,
    pub tol2: Option<String>,
    pub datum1: Option<String>,
    pub datum2: Option<String>,
    pub datum3: Option<String>,
}

/// One frame row of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FcfLine {
    pub symbol: String,
    pub tol1: Tol,
    pub tol2: Tol,
    pub datum1: Datum,
    pub datum2: Datum,
    pub datum3: Datum,
    pub row: Option<usize>,
    pub n: Option<usize>,
    pub raw: Option<Raw>,
    pub extra: Vec<String>,
}

pub fn empty_line() -> FcfLine {
    FcfLine::default()
}

/// What `parseFcf` returns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FcfModel {
    pub lines: Vec<FcfLine>,
    pub height: String,
    pub projected: bool,
    pub datum_id: String,
    pub other: Vec<(usize, String)>,
    pub height_raw: Option<String>,
    pub height_row: Option<usize>,
    pub datum_raw: Option<String>,
    pub datum_row: Option<usize>,
}

/// Is a cell a tolerance (a number or a diameter sign) rather than a datum letter?
pub fn tolerancey(items: &[Item]) -> bool {
    if items.first().and_then(Item::sym) == Some("n") {
        return true;
    }
    let texts: Vec<Item> = items.iter().filter(|x| x.sym().is_none()).cloned().collect();
    plain(&texts).chars().any(|c| c.is_ascii_digit())
}

pub fn split_rows(s: &str) -> Vec<String> {
    s.split("^J").map(str::to_string).collect()
}
/// `row.split(/%%[vV]/)`.
pub fn split_cells(row: &str) -> Vec<String> {
    let c: Vec<char> = row.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut i = 0usize;
    while i < c.len() {
        if c.get(i) == Some(&'%') && c.get(i + 1) == Some(&'%') && matches!(c.get(i + 2), Some('v' | 'V')) {
            out.push(std::mem::take(&mut cur));
            i += 3;
        } else {
            cur.push(c.get(i).copied().unwrap_or(' '));
            i += 1;
        }
    }
    out.push(cur);
    out
}

pub fn parse_fcf(s: &str) -> FcfModel {
    let mut model = FcfModel::default();
    if s.is_empty() {
        return model;
    }
    let cut = js::slice16(s, MAX_STRING);
    for (ri, row) in split_rows(&cut).iter().enumerate() {
        let cells = split_cells(row);
        let items: Vec<Vec<Item>> = cells.iter().map(|c| cell_items(c)).collect();
        let first: &[Item] = items.first().map_or(&[], Vec::as_slice);
        let first_sym = first.first().and_then(Item::sym);
        let is_frame =
            (first.len() == 1 && first_sym.is_some_and(|c| CHARACTERISTICS.contains(&c))) || (cells.len() > 1 && first.is_empty());
        if is_frame {
            let mut line = FcfLine {
                symbol: first_sym.unwrap_or("").to_string(),
                row: Some(ri),
                n: Some(cells.len()),
                raw: Some(Raw { symbol: cells.first().cloned(), ..Raw::default() }),
                ..FcfLine::default()
            };
            let mut raw = Raw { symbol: cells.first().cloned(), ..Raw::default() };
            let mut i = 1usize;
            if let (Some(it), Some(c)) = (items.get(i), cells.get(i)) {
                line.tol1 = tol_of_items(it);
                raw.tol1 = Some(c.clone());
                i += 1;
            }
            if let (Some(it), Some(c)) = (items.get(i), cells.get(i))
                && (it.is_empty() || tolerancey(it))
            {
                line.tol2 = tol_of_items(it);
                raw.tol2 = Some(c.clone());
                i += 1;
            }
            for k in 0..3 {
                if let (Some(it), Some(c)) = (items.get(i), cells.get(i)) {
                    let d = datum_of_items(it);
                    match k {
                        0 => {
                            line.datum1 = d;
                            raw.datum1 = Some(c.clone());
                        }
                        1 => {
                            line.datum2 = d;
                            raw.datum2 = Some(c.clone());
                        }
                        _ => {
                            line.datum3 = d;
                            raw.datum3 = Some(c.clone());
                        }
                    }
                    i += 1;
                }
            }
            line.extra = cells.iter().skip(i).cloned().collect();
            line.raw = Some(raw);
            model.lines.push(line);
        } else if cells.len() == 1 && first.last().and_then(Item::sym) == Some("p") && !model.projected {
            model.projected = true;
            model.height = text_of_items(first.get(..first.len().saturating_sub(1)).unwrap_or(&[]));
            model.height_raw = Some(row.clone());
            model.height_row = Some(ri);
        } else if cells.len() == 1 && !row.is_empty() && model.datum_id.is_empty() {
            model.datum_id = text_of_items(first);
            model.datum_raw = Some(row.clone());
            model.datum_row = Some(ri);
        } else {
            model.other.push((ri, row.clone()));
        }
    }
    model
}

// ---- writing --------------------------------------------------------------

/// Typed text → cell text: the signs a person types become the codes the file form uses, and nothing they type can split a cell.
fn enc(v: &str) -> String {
    let a = v.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}");
    let a = a.replace('⌀', "%%c").replace('°', "%%d").replace('±', "%%p").replace("^J", "^ J");
    let c: Vec<char> = a.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < c.len() {
        if c.get(i) == Some(&'%') && c.get(i + 1) == Some(&'%') && matches!(c.get(i + 2), Some('v' | 'V')) {
            i += 3;
        } else {
            out.push(c.get(i).copied().unwrap_or(' '));
            i += 1;
        }
    }
    out
}

pub fn tol_text(t: &Tol) -> String {
    let mut s = String::new();
    if t.dia {
        s.push_str(&sym("n"));
    }
    s.push_str(&enc(&t.value));
    if !t.cond.is_empty() {
        s.push_str(&sym(&t.cond));
    }
    s
}
pub fn datum_text(d: &Datum) -> String {
    let mut s = enc(&d.rf);
    if !d.cond.is_empty() {
        s.push_str(&sym(&d.cond));
    }
    s
}
pub fn same_tol(a: &Tol, b: &Tol) -> bool {
    a.dia == b.dia && a.value == b.value && a.cond == b.cond
}
fn keep(raw: Option<&String>, same: impl Fn(&[Item]) -> bool, canon: String) -> String {
    match raw {
        Some(r) if same(&cell_items(r)) => r.clone(),
        _ => canon,
    }
}

pub fn line_cells(l: &FcfLine) -> String {
    let none = Raw::default();
    let raw = l.raw.as_ref().unwrap_or(&none);
    let symbol = keep(
        raw.symbol.as_ref(),
        |it| match it.first() {
            Some(f) => f.sym() == Some(l.symbol.as_str()),
            None => l.symbol.is_empty(),
        },
        if l.symbol.is_empty() { String::new() } else { sym(&l.symbol) },
    );
    let tol = |r: Option<&String>, t: &Tol| keep(r, |it| same_tol(&tol_of_items(it), t), tol_text(t));
    let dat = |r: Option<&String>, d: &Datum| {
        keep(
            r,
            |it| {
                let x = datum_of_items(it);
                x.rf == d.rf && x.cond == d.cond
            },
            datum_text(d),
        )
    };
    let mut cells = vec![symbol, tol(raw.tol1.as_ref(), &l.tol1)];
    let t2 = tol(raw.tol2.as_ref(), &l.tol2);
    let datums = [dat(raw.datum1.as_ref(), &l.datum1), dat(raw.datum2.as_ref(), &l.datum2), dat(raw.datum3.as_ref(), &l.datum3)];
    // an absent second tolerance takes no cell, unless it came with one or a reader would take the first datum for it
    if !t2.is_empty() || raw.tol2.is_some() {
        cells.push(t2);
    }
    cells.extend(datums);
    cells.extend(l.extra.iter().cloned());
    let min = l.n.unwrap_or(0).max(1);
    while cells.len() > min && cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    cells.join("%%v")
}

pub fn line_is_empty(l: &FcfLine) -> bool {
    l.symbol.is_empty()
        && l.tol1.value.is_empty()
        && !l.tol1.dia
        && l.tol2.value.is_empty()
        && !l.tol2.dia
        && l.datum1.rf.is_empty()
        && l.datum2.rf.is_empty()
        && l.datum3.rf.is_empty()
        && !l.extra.iter().any(|x| !x.is_empty())
}

pub fn format_fcf(model: &FcfModel) -> String {
    let mut rows: Vec<(Option<usize>, String)> = Vec::new();
    for l in &model.lines {
        if l.n.is_some() || !line_is_empty(l) {
            rows.push((l.row, line_cells(l)));
        }
    }
    if model.projected {
        let t = keep(
            model.height_raw.as_ref(),
            |it| {
                it.last().and_then(Item::sym) == Some("p")
                    && text_of_items(it.get(..it.len().saturating_sub(1)).unwrap_or(&[])) == model.height
            },
            enc(&model.height) + &sym("p"),
        );
        rows.push((model.height_row, t));
    } else if !model.height.is_empty() {
        rows.push((model.height_row, enc(&model.height)));
    }
    if !model.datum_id.is_empty() {
        let t = keep(model.datum_raw.as_ref(), |it| text_of_items(it) == model.datum_id, enc(&model.datum_id));
        rows.push((model.datum_row, t));
    }
    for (r, raw) in &model.other {
        rows.push((Some(*r), raw.clone()));
    }
    // a string that came from a file keeps its row order; a row added since puts them in the usual order (frames, height, identifier)
    if rows.iter().all(|r| r.0.is_some()) {
        rows.sort_by_key(|r| r.0);
    }
    rows.into_iter().map(|r| r.1).collect::<Vec<_>>().join("^J")
}

// ---- drawing --------------------------------------------------------------

/// Our own figures in a square of side 1 centred on 0.
#[derive(Clone, Debug, PartialEq)]
pub enum Fig {
    /// a run of lines: x1, y1, x2, y2, ...
    L(Vec<f64>),
    /// a circle: x, y, r
    C(f64, f64, f64),
    /// an arc: x, y, r, a0, a1
    A(f64, f64, f64, f64, f64),
}

pub fn runout(x: f64) -> Vec<Fig> {
    vec![Fig::L(vec![x - 0.18, -0.42, x + 0.22, 0.42]), Fig::L(vec![x + 0.02, 0.26, x + 0.22, 0.42, x + 0.22, 0.14])]
}
pub fn tangents(r: f64, a: f64) -> Vec<Fig> {
    let (c, s, k) = (a.cos(), a.sin(), 0.55);
    [1.0, -1.0].iter().map(|&d| Fig::L(vec![-s * r * d - c * k, c * r * d - s * k, -s * r * d + c * k, c * r * d + s * k])).collect()
}

/// `FIGURES[name]`: the drawing of a symbol letter (empty for an unknown letter).
pub fn figures(name: &str) -> Vec<Fig> {
    use std::f64::consts::PI;
    let ring = Fig::C(0.0, 0.0, 0.5);
    match name {
        "a" => vec![Fig::L(vec![0.5, -0.38, -0.5, -0.38, 0.3, 0.42])],
        "b" => vec![Fig::L(vec![-0.5, -0.42, 0.5, -0.42]), Fig::L(vec![0.0, -0.42, 0.0, 0.5])],
        "c" => vec![Fig::L(vec![-0.55, -0.3, 0.25, -0.3, 0.55, 0.3, -0.25, 0.3, -0.55, -0.3])],
        "d" => vec![Fig::A(0.0, -0.22, 0.5, 0.0, PI), Fig::L(vec![-0.5, -0.22, 0.5, -0.22])],
        "e" => vec![Fig::C(0.0, 0.0, 0.42)],
        "f" => vec![Fig::L(vec![-0.45, -0.45, -0.02, 0.45]), Fig::L(vec![0.02, -0.45, 0.45, 0.45])],
        "g" => {
            let mut v = vec![Fig::C(0.0, 0.0, 0.27)];
            v.extend(tangents(0.27, 65.0 * PI / 180.0));
            v
        }
        "h" => runout(0.0),
        "i" => vec![Fig::L(vec![-0.3, 0.3, 0.3, 0.3]), Fig::L(vec![-0.5, 0.0, 0.5, 0.0]), Fig::L(vec![-0.3, -0.3, 0.3, -0.3])],
        "j" => vec![Fig::C(0.0, 0.0, 0.32), Fig::L(vec![-0.5, 0.0, 0.5, 0.0]), Fig::L(vec![0.0, -0.5, 0.0, 0.5])],
        "k" => vec![Fig::A(0.0, -0.22, 0.5, 0.0, PI)],
        "l" => vec![ring, Fig::L(vec![-0.14, 0.27, -0.14, -0.26, 0.2, -0.26])],
        "m" => vec![ring, Fig::L(vec![-0.25, -0.25, -0.22, 0.26, 0.0, -0.06, 0.22, 0.26, 0.25, -0.25])],
        "n" => vec![Fig::C(0.0, 0.0, 0.34), Fig::L(vec![-0.34, -0.48, 0.34, 0.48])],
        "p" => vec![ring, Fig::L(vec![-0.13, -0.28, -0.13, 0.28, 0.08, 0.28, 0.18, 0.2, 0.18, 0.08, 0.08, 0.0, -0.13, 0.0])],
        "r" => vec![Fig::C(0.0, 0.0, 0.45), Fig::C(0.0, 0.0, 0.22)],
        "s" => vec![
            ring,
            Fig::L(vec![
                0.18, 0.19, 0.08, 0.28, -0.08, 0.28, -0.18, 0.18, -0.14, 0.06, 0.14, -0.06, 0.18, -0.18, 0.08, -0.28, -0.08, -0.28, -0.18,
                -0.19,
            ]),
        ],
        "t" => {
            let mut v = runout(-0.28);
            v.extend(runout(0.24));
            v.push(Fig::L(vec![-0.46, -0.42, 0.06, -0.42]));
            v
        }
        "u" => vec![Fig::L(vec![-0.5, 0.0, 0.5, 0.0])],
        _ => Vec::new(),
    }
}

const SYM_W: f64 = 1.1;
const SYM_PAD: f64 = 0.1;

fn text_w(s: &str, h: f64) -> f64 {
    advance(s) / 1000.0 * h * FONT_EM
}
pub fn items_width(items: &[Item], h: f64) -> f64 {
    items.iter().enumerate().fold(0.0, |a, (i, x)| {
        a + match x {
            Item::Sym(_) => SYM_W * h,
            Item::Text(t) => text_w(t, h),
        } + if i > 0 { SYM_PAD * h } else { 0.0 }
    })
}

fn st_of(e: &Obj) -> Obj {
    e.get("st").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The text height and the gap of a frame, in drawing units.
pub fn fcf_sizes(e: &Obj) -> (f64, f64) {
    let st = st_of(e);
    let scale = js::to_number_opt(st.get("scale"));
    let s = if scale > 0.0 { scale } else { 1.0 };
    let txt = js::to_number_opt(st.get("txt"));
    let h = (if txt > 0.0 { txt } else { 2.5 }) * s;
    let gap = js::finite(st.get("gap")).unwrap_or(0.625).abs() * s;
    (h, gap)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LCell {
    pub x: f64,
    pub w: f64,
    pub items: Vec<Item>,
    pub first: Vec<Item>,
    pub rows: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LRow {
    pub y: f64,
    pub cells: Vec<LCell>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub w: f64,
    pub up: f64,
    pub down: f64,
    pub rows: Vec<LRow>,
    pub h: f64,
    pub gap: f64,
}

fn s_of(e: &Obj) -> String {
    match e.get("s") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    }
}

pub fn fcf_layout(e: &Obj) -> Layout {
    let (h, gap) = fcf_sizes(e);
    let rh = 2.0 * h;
    let src = js::slice16(&s_of(e), MAX_STRING);
    let rows: Vec<Vec<Vec<Item>>> = split_rows(&src).iter().map(|r| split_cells(r).iter().map(|c| cell_items(c)).collect()).collect();
    let cell_w = |items: &[Item], i: usize| {
        let base = items_width(items, h) + 2.0 * gap;
        let extra = if i == 0 && items.len() == 1 && items.first().and_then(Item::sym).is_some() { rh } else { 0.0 };
        js::max(base, extra)
    };
    // rows with the same characteristic one above the other share one tall symbol box
    let same = |a: &[Item], b: &[Item]| {
        a.len() == 1
            && b.len() == 1
            && a.first().and_then(Item::sym).is_some_and(|c| CHARACTERISTICS.contains(&c))
            && a.first().and_then(Item::sym) == b.first().and_then(Item::sym)
    };
    let mut out: Vec<LRow> = Vec::new();
    let mut w = 0.0f64;
    let mut k = 0usize;
    for items in &rows {
        if !items.iter().any(|c| !c.is_empty()) {
            continue;
        }
        let first_items: &[Item] = items.first().map_or(&[], Vec::as_slice);
        let joined = items.len() > 1 && out.last().and_then(|p| p.cells.first()).is_some_and(|head| same(&head.first, first_items));
        let mut cells: Vec<LCell> = Vec::new();
        let mut x = 0.0;
        if joined && let Some(head) = out.last_mut().and_then(|p| p.cells.first_mut()) {
            head.rows += 1;
            x = head.w;
            cells.push(LCell { x: 0.0, w: head.w, items: Vec::new(), first: first_items.to_vec(), rows: 0 });
        }
        for (i, it) in items.iter().enumerate() {
            if (joined && i == 0) || it.is_empty() {
                continue;
            }
            let cw = cell_w(it, i);
            cells.push(LCell { x, w: cw, items: it.clone(), first: it.clone(), rows: 1 });
            x += cw;
        }
        out.push(LRow { y: -(k as f64) * rh, cells });
        k += 1;
        w = js::max(w, x);
    }
    let down = if k > 0 { (k as f64 - 1.0) * rh + h } else { h };
    Layout { w, up: h, down, rows: out, h, gap }
}

fn put(m: &mut Obj, k: &str, v: Value) {
    m.insert(k.to_string(), v);
}

/// The entities the frame draws, in the drawing's coordinates.
pub fn fcf_geometry(e: &Obj) -> Vec<Obj> {
    let l = fcf_layout(e);
    let h = l.h;
    let st = st_of(e);
    let rot = if js::truthy(e.get("rot")) { js::to_number_opt(e.get("rot")) } else { 0.0 };
    let (c, n) = (rot.cos(), rot.sin());
    let ex = js::to_number_opt(e.get("x"));
    let ey = js::to_number_opt(e.get("y"));
    let at = |x: f64, y: f64| (ex + c * x - n * y, ey + n * x + c * y);
    let col = |k: &str| st.get(k).cloned().unwrap_or(Value::from(0));
    let mut line_base = Obj::new();
    put(&mut line_base, "layer", Value::from("0"));
    put(&mut line_base, "color", col("clrd"));
    let mut ink = Obj::new();
    put(&mut ink, "layer", Value::from("0"));
    put(&mut ink, "color", col("clrt"));
    let mut out: Vec<Obj> = Vec::new();
    let seg = |out: &mut Vec<Obj>, base: &Obj, x1: f64, y1: f64, x2: f64, y2: f64| {
        let a = at(x1, y1);
        let b = at(x2, y2);
        let mut o = base.clone();
        put(&mut o, "type", Value::from("line"));
        put(&mut o, "x1", num(a.0));
        put(&mut o, "y1", num(a.1));
        put(&mut o, "x2", num(b.0));
        put(&mut o, "y2", num(b.1));
        out.push(o);
    };
    let figure = |out: &mut Vec<Obj>, name: &str, cx: f64, cy: f64, size: f64| {
        for f in figures(name) {
            match f {
                Fig::L(v) => {
                    let mut i = 0usize;
                    while i + 3 < v.len() {
                        let g = |k: usize| v.get(k).copied().unwrap_or(0.0);
                        seg(out, &ink, cx + g(i) * size, cy + g(i + 1) * size, cx + g(i + 2) * size, cy + g(i + 3) * size);
                        i += 2;
                    }
                }
                Fig::C(x, y, r) => {
                    let p = at(cx + x * size, cy + y * size);
                    let mut o = ink.clone();
                    put(&mut o, "type", Value::from("circle"));
                    put(&mut o, "cx", num(p.0));
                    put(&mut o, "cy", num(p.1));
                    put(&mut o, "r", num(r * size));
                    out.push(o);
                }
                Fig::A(x, y, r, a0, a1) => {
                    let p = at(cx + x * size, cy + y * size);
                    let mut o = ink.clone();
                    put(&mut o, "type", Value::from("arc"));
                    put(&mut o, "cx", num(p.0));
                    put(&mut o, "cy", num(p.1));
                    put(&mut o, "r", num(r * size));
                    put(&mut o, "a0", num(a0 + rot));
                    put(&mut o, "a1", num(a1 + rot));
                    out.push(o);
                }
            }
        }
    };
    let txsty = st.get("txsty").filter(|v| js::truthy(Some(v)) && v.as_str() != Some("Standard")).cloned();
    for row in &l.rows {
        for cell in &row.cells {
            if cell.rows == 0 {
                continue;
            }
            let top = row.y + h;
            let bot = row.y + h - cell.rows as f64 * 2.0 * h;
            let (x0, x1) = (cell.x, cell.x + cell.w);
            let mid = (top + bot) / 2.0;
            seg(&mut out, &line_base, x0, bot, x1, bot);
            seg(&mut out, &line_base, x1, bot, x1, top);
            seg(&mut out, &line_base, x1, top, x0, top);
            seg(&mut out, &line_base, x0, top, x0, bot);
            let mut x = x0 + (cell.w - items_width(&cell.items, h)) / 2.0;
            for (i, it) in cell.items.iter().enumerate() {
                if i > 0 {
                    x += SYM_PAD * h;
                }
                match it {
                    Item::Sym(s) => {
                        figure(&mut out, s, x + SYM_W * h / 2.0, mid, h);
                        x += SYM_W * h;
                    }
                    Item::Text(t) => {
                        let p = at(x, mid);
                        let mut o = ink.clone();
                        put(&mut o, "type", Value::from("text"));
                        put(&mut o, "x", num(p.0));
                        put(&mut o, "y", num(p.1));
                        put(&mut o, "h", num(h));
                        put(&mut o, "rot", num(rot));
                        put(&mut o, "s", Value::from(t.clone()));
                        put(&mut o, "ha", Value::from("left"));
                        put(&mut o, "va", Value::from("middle"));
                        put(&mut o, "wf", Value::from(1));
                        if let Some(s) = &txsty {
                            put(&mut o, "style", s.clone());
                        }
                        out.push(o);
                        x += text_w(t, h);
                    }
                }
            }
        }
    }
    out
}

/// A mirrored frame reads the right way: it takes the mirrored place with its text left to right. `p` maps a point.
/// → (x, y, rot)
pub fn fcf_mirror(e: &Obj, p: impl Fn(f64, f64) -> (f64, f64)) -> (f64, f64, f64) {
    let l = fcf_layout(e);
    let rot = if js::truthy(e.get("rot")) { js::to_number_opt(e.get("rot")) } else { 0.0 };
    let (ux, uy) = (rot.cos(), rot.sin());
    let (ex, ey) = (js::to_number_opt(e.get("x")), js::to_number_opt(e.get("y")));
    let o = p(ex, ey);
    let q = p(ex + ux, ey + uy);
    let hy = js::hypot(q.0 - o.0, q.1 - o.1);
    let k = if hy == 0.0 || hy.is_nan() { 1.0 } else { hy };
    let d = ((q.0 - o.0) / k, (q.1 - o.1) / k);
    if d.0 > 1e-9 || (d.0.abs() <= 1e-9 && d.1 > 0.0) {
        // the direction is readable as mirrored; the rows still go down, so start where the mirrored frame's top row lies
        let up = (-d.1, d.0);
        let rise = (l.down - l.up) * k;
        return (o.0 + up.0 * rise, o.1 + up.1 * rise, d.1.atan2(d.0));
    }
    let end = p(ex + ux * l.w, ey + uy * l.w);
    (end.0, end.1, (-d.1).atan2(-d.0))
}

/// The style values a frame keeps from a dimension style.
pub fn fcf_style(dim: &Obj) -> Obj {
    let nn = |k: &str, d: Value| match dim.get(k) {
        None | Some(Value::Null) => d,
        Some(v) => v.clone(),
    };
    let mut st = Obj::new();
    put(&mut st, "txt", nn("txt", num(2.5)));
    put(&mut st, "gap", nn("gap", num(0.625)));
    put(&mut st, "scale", if js::truthy(dim.get("scale")) { dim.get("scale").cloned().unwrap_or(Value::from(1)) } else { Value::from(1) });
    // the style's defaults (colour by block, the Standard text style) are left out, so a frame read from a file equals one made here
    for k in ["clrd", "clrt"] {
        if let Some(v) = dim.get(k)
            && v.as_f64() != Some(0.0)
        {
            put(&mut st, k, v.clone());
        }
    }
    if let Some(t) = dim.get("txsty")
        && js::truthy(Some(t))
        && !js::to_js_string(t).eq_ignore_ascii_case("standard")
    {
        put(&mut st, "txsty", t.clone());
    }
    st
}

/// The frame of a leader that carries one: `tol` = { s, st, dimstyle? }, at the leader's end, to the left when it runs left.
pub fn leader_frame(e: &Obj, end: (f64, f64)) -> Obj {
    let t = e.get("tol").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut f = Obj::new();
    put(&mut f, "type", Value::from("tolerance"));
    put(&mut f, "x", num(end.0));
    put(&mut f, "y", num(end.1));
    if let Some(s) = t.get("s") {
        put(&mut f, "s", s.clone());
    }
    put(
        &mut f,
        "st",
        match t.get("st") {
            Some(v) if js::truthy(Some(v)) => v.clone(),
            _ => Value::Object(Map::new()),
        },
    );
    if e.get("dir").and_then(Value::as_f64) == Some(-1.0) {
        let w = fcf_layout(&f).w;
        put(&mut f, "x", num(end.0 - w));
    }
    f
}

// ---- DWG and DXF ----------------------------------------------------------

/// The DSTYLE override items a frame carries in a file: DIMSCALE, DIMTXT, DIMGAP and, when the style colours them, DIMCLRD / DIMCLRT.
pub fn fcf_dstyle(vars: &Obj) -> Vec<Value> {
    let mut items: Vec<Value> =
        vec![Value::from(vec![Value::from(1000), Value::from("DSTYLE")]), Value::from(vec![Value::from(1002), Value::from("{")])];
    for (code, name, real) in
        [(40, "DIMSCALE", true), (140, "DIMTXT", true), (147, "DIMGAP", true), (176, "DIMCLRD", false), (178, "DIMCLRT", false)]
    {
        let Some(v) = vars.get(name) else { continue };
        items.push(Value::from(vec![Value::from(1070), Value::from(code)]));
        if real {
            items.push(Value::from(vec![Value::from(1040), num(js::to_number(v))]));
        } else {
            items.push(Value::from(vec![Value::from(1070), num(js::int32(js::to_number(v)))]));
        }
    }
    items.push(Value::from(vec![Value::from(1002), Value::from("}")]));
    items
}

fn key_of(v: &Value) -> String {
    format!("{}:{}", if v.is_string() { "s" } else { "o" }, js::json_stringify(v))
}

/// A leader and its frame are two objects in a file (a leader, a TOLERANCE); both carry the same CCFCFLEAD tag (`ccfl`). Read back,
/// a pair that still fits (the frame where the leader ends) is one object again; otherwise each stays as it came.
pub fn join_leader_frames(list: &[Value], landing_end: impl Fn(&Obj) -> (f64, f64)) -> Vec<Value> {
    let has = |e: &Value| e.as_object().is_some_and(|o| js::truthy(o.get("ccfl")));
    if !list.iter().any(has) {
        return list.to_vec();
    }
    let ty = |e: &Value| e.get("type").and_then(Value::as_str).map(str::to_string);
    let mut leaders: HashMap<String, usize> = HashMap::new();
    for (i, e) in list.iter().enumerate() {
        let Some(o) = e.as_object() else { continue };
        if ty(e).as_deref() == Some("mleader")
            && js::truthy(o.get("ccfl"))
            && js::trim(&s_of(o)).is_empty()
            && !js::truthy(o.get("blk"))
            && let Some(c) = o.get("ccfl")
        {
            leaders.insert(key_of(c), i);
        }
    }
    let mut joined: HashMap<usize, usize> = HashMap::new();
    for (fi, e) in list.iter().enumerate() {
        let Some(o) = e.as_object() else { continue };
        if ty(e).as_deref() != Some("tolerance") || !js::truthy(o.get("ccfl")) {
            continue;
        }
        let Some(&li) = o.get("ccfl").and_then(|c| leaders.get(&key_of(c))) else { continue };
        let rot = if js::truthy(o.get("rot")) { js::to_number_opt(o.get("rot")) } else { 0.0 };
        if joined.contains_key(&li) || rot.abs() > 1e-9 {
            continue;
        }
        let Some(lo) = list.get(li).and_then(Value::as_object) else { continue };
        let end = landing_end(lo);
        let lay = fcf_layout(o);
        let x = if lo.get("dir").and_then(Value::as_f64) == Some(-1.0) {
            js::to_number_opt(o.get("x")) + lay.w
        } else {
            js::to_number_opt(o.get("x"))
        };
        if js::hypot(x - end.0, js::to_number_opt(o.get("y")) - end.1) > 1e-6 * (1.0 + lay.h) {
            continue;
        }
        joined.insert(li, fi);
    }
    let used: std::collections::HashSet<usize> = joined.values().copied().collect();
    let mut out = Vec::new();
    for (i, e) in list.iter().enumerate() {
        if used.contains(&i) {
            continue;
        }
        if !has(e) {
            out.push(e.clone());
            continue;
        }
        let mut rest = e.as_object().cloned().unwrap_or_default();
        rest.remove("ccfl");
        if let Some(&fi) = joined.get(&i)
            && let Some(f) = list.get(fi)
        {
            rest.remove("_dwg");
            put(&mut rest, "s", Value::from(""));
            let mut tol = Obj::new();
            put(&mut tol, "s", f.get("s").cloned().unwrap_or(Value::Null));
            put(&mut tol, "st", f.get("st").cloned().unwrap_or(Value::Null));
            if let Some(d) = f.get("dimstyle")
                && js::truthy(Some(d))
            {
                put(&mut tol, "dimstyle", d.clone());
            }
            put(&mut rest, "tol", Value::Object(tol));
        }
        out.push(Value::Object(rest));
    }
    out
}

// ---- JSON forms of the model (for the oracle and the host) ------------------

impl FcfModel {
    /// The model as the JavaScript's plain object (a field that is undefined there is left out).
    pub fn to_value(&self) -> Value {
        let tol = |t: &Tol| serde_json::json!({"dia": t.dia, "value": t.value, "cond": t.cond});
        let dat = |d: &Datum| serde_json::json!({"ref": d.rf, "cond": d.cond});
        let lines: Vec<Value> = self
            .lines
            .iter()
            .map(|l| {
                let mut o = Obj::new();
                put(&mut o, "symbol", Value::from(l.symbol.clone()));
                put(&mut o, "tol1", tol(&l.tol1));
                put(&mut o, "tol2", tol(&l.tol2));
                put(&mut o, "datum1", dat(&l.datum1));
                put(&mut o, "datum2", dat(&l.datum2));
                put(&mut o, "datum3", dat(&l.datum3));
                if let Some(r) = l.row {
                    put(&mut o, "row", Value::from(r));
                }
                if let Some(n) = l.n {
                    put(&mut o, "n", Value::from(n));
                }
                if let Some(r) = &l.raw {
                    let mut ro = Obj::new();
                    for (k, v) in [
                        ("symbol", &r.symbol),
                        ("tol1", &r.tol1),
                        ("tol2", &r.tol2),
                        ("datum1", &r.datum1),
                        ("datum2", &r.datum2),
                        ("datum3", &r.datum3),
                    ] {
                        if let Some(v) = v {
                            put(&mut ro, k, Value::from(v.clone()));
                        }
                    }
                    put(&mut o, "raw", Value::Object(ro));
                    put(&mut o, "extra", Value::from(l.extra.clone()));
                }
                Value::Object(o)
            })
            .collect();
        let mut m = Obj::new();
        put(&mut m, "lines", Value::Array(lines));
        put(&mut m, "height", Value::from(self.height.clone()));
        put(&mut m, "projected", Value::from(self.projected));
        put(&mut m, "datumId", Value::from(self.datum_id.clone()));
        put(&mut m, "other", Value::Array(self.other.iter().map(|(r, t)| serde_json::json!({"row": r, "raw": t})).collect()));
        if let Some(r) = &self.height_raw {
            put(&mut m, "heightRaw", Value::from(r.clone()));
        }
        if let Some(r) = self.height_row {
            put(&mut m, "heightRow", Value::from(r));
        }
        if let Some(r) = &self.datum_raw {
            put(&mut m, "datumRaw", Value::from(r.clone()));
        }
        if let Some(r) = self.datum_row {
            put(&mut m, "datumRow", Value::from(r));
        }
        Value::Object(m)
    }

    /// The model back from `to_value` (the JS object a person edited): the reverse, for `format_fcf`.
    pub fn from_value(v: &Value) -> FcfModel {
        let s = |x: Option<&Value>| x.and_then(Value::as_str).unwrap_or("").to_string();
        let os = |x: Option<&Value>| x.and_then(Value::as_str).map(str::to_string);
        let ou = |x: Option<&Value>| x.and_then(Value::as_u64).map(|n| n as usize);
        let tol = |x: Option<&Value>| Tol {
            dia: x.and_then(|t| t.get("dia")).and_then(Value::as_bool).unwrap_or(false),
            value: s(x.and_then(|t| t.get("value"))),
            cond: s(x.and_then(|t| t.get("cond"))),
        };
        let dat = |x: Option<&Value>| Datum { rf: s(x.and_then(|t| t.get("ref"))), cond: s(x.and_then(|t| t.get("cond"))) };
        let lines = v
            .get("lines")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|l| FcfLine {
                        symbol: s(l.get("symbol")),
                        tol1: tol(l.get("tol1")),
                        tol2: tol(l.get("tol2")),
                        datum1: dat(l.get("datum1")),
                        datum2: dat(l.get("datum2")),
                        datum3: dat(l.get("datum3")),
                        row: ou(l.get("row")),
                        n: ou(l.get("n")),
                        raw: l.get("raw").map(|r| Raw {
                            symbol: os(r.get("symbol")),
                            tol1: os(r.get("tol1")),
                            tol2: os(r.get("tol2")),
                            datum1: os(r.get("datum1")),
                            datum2: os(r.get("datum2")),
                            datum3: os(r.get("datum3")),
                        }),
                        extra: l
                            .get("extra")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        FcfModel {
            lines,
            height: s(v.get("height")),
            projected: v.get("projected").and_then(Value::as_bool).unwrap_or(false),
            datum_id: s(v.get("datumId")),
            other: v
                .get("other")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|o| (ou(o.get("row")).unwrap_or(0), s(o.get("raw")))).collect())
                .unwrap_or_default(),
            height_raw: os(v.get("heightRaw")),
            height_row: ou(v.get("heightRow")),
            datum_raw: os(v.get("datumRaw")),
            datum_row: ou(v.get("datumRow")),
        }
    }
}

/// `cellItems` as the JS objects (`{sym}` / `{text}`).
pub fn items_value(items: &[Item]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|i| match i {
                Item::Sym(s) => serde_json::json!({"sym": s}),
                Item::Text(t) => serde_json::json!({"text": t}),
            })
            .collect(),
    )
}
