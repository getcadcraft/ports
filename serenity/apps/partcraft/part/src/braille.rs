//! braille.js (0.17.0): the braille feature's data (DOM-free): the uncontracted English cell table, ASCII braille (BRF) pages, the
//! layout of the dots, the checks of a feature's values, the file reader and the one translator an add-on may register for
//! contracted braille. The solid itself is built by braille-mesh.js (not here).
//!
//! Words go through `t`; the 0.17.0 catalog keys it reads are in `lang/0.17.0/`. `NFC` is `unicode-normalization`'s. The JS tests
//! for `\s|\p{C}|\p{M}` (in `brfRefusal`) and `\p{L}` (in the `{name}` rule) are stood for by Rust's `char` classes plus the ranges
//! below; `Cn` (unassigned code points) is not told apart from a letter-less symbol.
//! JS notes: `contract` is `brailleContract`, which the JS awaits; the translator here answers at once. `setBrailleTranslator`'s
//! "not a function" throw cannot happen (the type says it is one).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::readers;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use unicode_normalization::UnicodeNormalization;

pub const BRAILLE_TEXT_MAX: usize = 500;
pub const BRAILLE_LINES_MAX: usize = 20;
pub const BRAILLE_CELLS_MAX: usize = 2000;
pub const BRF_TEXT_MAX: usize = 100_000;
pub const BRF_CELLS_PER_LINE: usize = 40;
pub const BRF_LINES_PER_PAGE: usize = 25;

/// A cell: its raised dots (1 to 6), rising; `[]` is a space.
pub type Cell = Vec<u8>;

fn cell(s: &str) -> Cell {
    s.bytes().map(|b| b.saturating_sub(b'0')).collect()
}
fn letter(c: char) -> &'static str {
    match c {
        'a' => "1",
        'b' => "12",
        'c' => "14",
        'd' => "145",
        'e' => "15",
        'f' => "124",
        'g' => "1245",
        'h' => "125",
        'i' => "24",
        'j' => "245",
        'k' => "13",
        'l' => "123",
        'm' => "134",
        'n' => "1345",
        'o' => "135",
        'p' => "1234",
        'q' => "12345",
        'r' => "1235",
        's' => "234",
        't' => "2345",
        'u' => "136",
        'v' => "1236",
        'w' => "2456",
        'x' => "1346",
        'y' => "13456",
        'z' => "1356",
        _ => "",
    }
}
fn digit_letter(c: char) -> char {
    match c {
        '1' => 'a',
        '2' => 'b',
        '3' => 'c',
        '4' => 'd',
        '5' => 'e',
        '6' => 'f',
        '7' => 'g',
        '8' => 'h',
        '9' => 'i',
        _ => 'j',
    }
}
/// `MARKS[c]`: punctuation → (dots, the name of its language key).
fn mark(c: char) -> Option<(&'static str, &'static str)> {
    Some(match c {
        ',' => ("2", "comma"),
        ';' => ("23", "semicolon"),
        ':' => ("25", "colon"),
        '.' => ("256", "period"),
        '!' => ("235", "exclamation"),
        '?' => ("236", "question"),
        '\'' => ("3", "apostrophe"),
        '-' => ("36", "hyphen"),
        _ => return None,
    })
}
/// `NUMBER_SIGN`.
pub fn number_sign() -> Cell {
    cell("3456")
}
/// `CAPITAL_SIGN`.
pub fn capital_sign() -> Cell {
    cell("6")
}
/// `LETTER_SIGN`.
pub fn letter_sign() -> Cell {
    cell("56")
}
const BRAILLE_FIRST: u32 = 0x2800;
const BRAILLE_SIX_LAST: u32 = 0x283f;
const BRAILLE_LAST: u32 = 0x28ff;

/// `eightDot(c)`: a braille character with dots 7 or 8.
pub fn eight_dot(c: char) -> bool {
    let n = u32::from(c);
    n > BRAILLE_SIX_LAST && n <= BRAILLE_LAST
}

/// `brailleRefusal(refused)`: the sentences that say which characters were refused (and why, for eight-dot cells).
pub fn braille_refusal(refused: &[char]) -> String {
    let join = |v: Vec<char>| v.iter().map(char::to_string).collect::<Vec<_>>().join(" ");
    let mut s = t("braille.err.no_cell_given", &[("chars", F::S(join(refused.to_vec())))]);
    if refused.iter().any(|c| eight_dot(*c)) {
        s.push(' ');
        s.push_str(&t("braille.err.eight_dot", &[("chars", F::S(join(refused.iter().copied().filter(|c| eight_dot(*c)).collect())))]));
    }
    s
}

/// What names one cell in `words`.
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    Sign(&'static str),
    Ch(char),
    Cell(char),
}
impl Word {
    pub fn to_json(&self) -> Value {
        match self {
            Word::Sign(s) => json!({"sign": s}),
            Word::Ch(c) => json!({"ch": c.to_string()}),
            Word::Cell(c) => json!({"cell": c.to_string()}),
        }
    }
}

/// The answer of `brailleCells`.
#[derive(Clone, Debug, Default)]
pub struct Cells {
    pub lines: Vec<Vec<Cell>>,
    pub words: Vec<Vec<Word>>,
    pub refused: Vec<char>,
}
impl Cells {
    pub fn to_json(&self) -> Value {
        json!({
            "lines": lines_json(&self.lines),
            "words": self.words.iter().map(|l| Value::Array(l.iter().map(Word::to_json).collect())).collect::<Vec<_>>(),
            "refused": self.refused.iter().map(char::to_string).collect::<Vec<_>>(),
        })
    }
}
/// A list of lines of cells as JSON.
pub fn lines_json(lines: &[Vec<Cell>]) -> Value {
    Value::Array(lines.iter().map(|l| Value::Array(l.iter().map(|c| json!(c)).collect())).collect())
}

/// `String(text).normalize('NFC').replace(/\r\n?/g, '\n').replace(/\n+$/, '')`.
fn clean(text: &str) -> String {
    let s: String = text.nfc().collect();
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    s.trim_end_matches('\n').to_string()
}

/// `brailleCells(text)`: uncontracted cells, the name of each, and the characters with no cell (once each).
pub fn braille_cells(text: &str) -> Cells {
    let mut out = Cells::default();
    for line in clean(text).split('\n') {
        let chars: Vec<char> = line.chars().collect();
        let (mut cells, mut names): (Vec<Cell>, Vec<Word>) = (Vec::new(), Vec::new());
        let (mut number, mut after) = (false, false);
        for (i, &c) in chars.iter().enumerate() {
            let code = u32::from(c);
            if (BRAILLE_FIRST..=BRAILLE_SIX_LAST).contains(&code) {
                let dots: Cell = (1u8..=6).filter(|n| (code - BRAILLE_FIRST) & (1u32 << (n - 1)) != 0).collect();
                names.push(if dots.is_empty() { Word::Sign("space") } else { Word::Cell(c) });
                cells.push(dots);
                number = false;
                after = false;
                continue;
            }
            if c.is_ascii_digit() {
                if !number {
                    cells.push(number_sign());
                    names.push(Word::Sign("number"));
                    number = true;
                }
                cells.push(cell(letter(digit_letter(c))));
                names.push(Word::Ch(c));
                after = true;
                continue;
            }
            if number && (c == '.' || c == ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                if let Some((d, n)) = mark(c) {
                    cells.push(cell(d));
                    names.push(Word::Sign(n));
                }
                after = false;
                continue;
            }
            number = false;
            if c.is_ascii_alphabetic() {
                let low = c.to_ascii_lowercase();
                if after && low <= 'j' {
                    cells.push(letter_sign());
                    names.push(Word::Sign("letter"));
                }
                if c != low {
                    cells.push(capital_sign());
                    names.push(Word::Sign("capital"));
                }
                cells.push(cell(letter(low)));
                names.push(Word::Ch(low));
            } else if c == ' ' {
                cells.push(Vec::new());
                names.push(Word::Sign("space"));
            } else if let Some((d, n)) = mark(c) {
                cells.push(cell(d));
                names.push(Word::Sign(n));
            } else if !out.refused.contains(&c) {
                out.refused.push(c);
            }
            after = false;
        }
        out.lines.push(cells);
        out.words.push(names);
    }
    out
}

/// `BRF_TABLE`: North American ASCII braille, the characters 32 to 95 in the order of their cells' dot patterns.
pub const BRF_TABLE: &str = " A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=";

/// `brfCell(ch)`: the cell of one character, or `None` when it is not ASCII braille (96 to 126 read as 32 lower).
pub fn brf_cell(ch: char) -> Option<Cell> {
    let mut code = u32::from(ch);
    if (96..=126).contains(&code) {
        code -= 32;
    }
    if !(32..=95).contains(&code) {
        return None;
    }
    let c = char::from_u32(code)?;
    // `indexOf` is -1 when the table lacks the character: every bit is set
    let mask: i64 = BRF_TABLE.find(c).and_then(|i| i64::try_from(i).ok()).unwrap_or(-1);
    Some((1u8..=6).filter(|n| mask & (1i64 << (n - 1)) != 0).collect())
}

/// A character with no ASCII braille cell: where it stands (from 1).
#[derive(Clone, Debug, PartialEq)]
pub struct BrfRefused {
    pub ch: char,
    pub page: usize,
    pub line: usize,
}
/// The answer of `brfPages`.
#[derive(Clone, Debug, Default)]
pub struct Brf {
    pub pages: Vec<Vec<Vec<Cell>>>,
    pub refused: Vec<BrfRefused>,
}
impl Brf {
    pub fn to_json(&self) -> Value {
        json!({
            "pages": self.pages.iter().map(|p| lines_json(p)).collect::<Vec<_>>(),
            "refused": self.refused.iter().map(|r| json!({"ch": r.ch.to_string(), "page": r.page, "line": r.line})).collect::<Vec<_>>(),
        })
    }
}

/// `brfPages(text)`: pages of lines of cells (trailing spaces, trailing empty lines and trailing empty pages dropped).
pub fn brf_pages(text: &str) -> Brf {
    let mut out = Brf::default();
    let s: String = text.nfc().collect();
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    for (p, page) in s.split('\u{c}').enumerate() {
        let mut lines = Vec::new();
        for (j, line) in page.trim_end_matches('\n').split('\n').enumerate() {
            let mut cells = Vec::new();
            for ch in line.trim_end_matches(' ').chars() {
                match brf_cell(ch) {
                    Some(c) => cells.push(c),
                    None => {
                        if !out.refused.iter().any(|r| r.ch == ch) {
                            out.refused.push(BrfRefused { ch, page: p + 1, line: j + 1 });
                        }
                    }
                }
            }
            lines.push(cells);
        }
        out.pages.push(lines);
    }
    while out.pages.len() > 1
        && out.pages.last().is_some_and(|pg| pg.iter().all(Vec::is_empty))
        && !out.refused.iter().any(|r| r.page == out.pages.len())
    {
        out.pages.pop();
    }
    out
}

/// `brfPage(f, count)`: the page that is made, from 0: the stored one, kept inside the pages there are.
///
/// A stored page that is not a whole number (a file's reader refuses it) gives a place that is not a page, as in the JS: see `page_of`.
pub fn brf_page(f: &Value, count: usize) -> f64 {
    let p = jv::as_num(f.get("page")).filter(|p| *p != 0.0 && !p.is_nan()).unwrap_or(1.0);
    js::min(js::max(p - 1.0, 0.0), count.saturating_sub(1) as f64)
}
/// `pages[brfPage(f, pages.length)]`: `None` where the JS reads `undefined` (a place that is not a whole number).
fn page_of<'a, T>(f: &Value, pages: &'a [T]) -> Option<&'a T> {
    let v = brf_page(f, pages.len());
    if v.fract() == 0.0 && v >= 0.0 && v <= 1e9 { pages.get(v as usize) } else { None }
}

/// `\p{C}` (control, format, private use) or `\p{M}` (marks), as far as Rust's tables go.
fn is_other_or_mark(c: char) -> bool {
    let n = u32::from(c);
    c.is_control()
        || matches!(n, 0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x8e2 | 0x180e | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x2064
            | 0x2066..=0x206f | 0xd800..=0xdfff | 0xe000..=0xf8ff | 0xfeff | 0xfff9..=0xfffb | 0x110bd | 0x110cd | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a | 0xe0001 | 0xe0020..=0xe007f | 0xf0000..=0x10ffff)
        || matches!(n, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f | 0x900..=0x903 | 0x93a..=0x93c
            | 0x93e..=0x94f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0xe0100..=0xe01ef)
        || unicode_normalization::char::canonical_combining_class(c) != 0
}

/// `brfRefusal(refused, pages)`: the sentences that name the characters ASCII braille does not have (the first five).
pub fn brf_refusal(refused: &[BrfRefused], pages: usize) -> String {
    refused
        .iter()
        .take(5)
        .map(|r| {
            let code = u32::from(r.ch);
            let name = if r.ch == '\t' {
                t("braille.word.tab", &[])
            } else if code < 32 || code == 127 || r.ch.is_whitespace() || r.ch == '\u{feff}' || is_other_or_mark(r.ch) {
                format!("U+{code:04X}")
            } else {
                r.ch.to_string()
            };
            let key = if pages > 1 { "braille.err.brf_char_page" } else { "braille.err.brf_char" };
            t(key, &[("char", F::S(name)), ("page", F::N(r.page as f64)), ("line", F::N(r.line as f64))])
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `goodCells(cells)`: whether `cells` is lines of cells a file or a translator may hold: each cell its raised dots 1 to 6, rising.
pub fn good_cells(cells: &Value) -> bool {
    let Some(lines) = cells.as_array() else { return false };
    if lines.len() > BRAILLE_LINES_MAX {
        return false;
    }
    let mut total = 0usize;
    lines.iter().all(|line| {
        let Some(l) = line.as_array() else { return false };
        total = total.saturating_add(l.len());
        total <= BRAILLE_CELLS_MAX
            && l.iter().all(|c| {
                let Some(c) = c.as_array() else { return false };
                c.len() <= 6
                    && c.iter().enumerate().all(|(i, d)| {
                        let n = jv::as_num(Some(d)).unwrap_or(f64::NAN);
                        js::is_integer(n)
                            && (1.0..=6.0).contains(&n)
                            && (i == 0 || c.get(i - 1).and_then(|p| jv::as_num(Some(p))).is_some_and(|p| n > p))
                    })
            })
    })
}

/// Lines of cells out of a JSON list (the dots of a good list; anything else reads as nothing).
pub fn cells_of(v: &Value) -> Vec<Vec<Cell>> {
    jv::arr(Some(v))
        .iter()
        .map(|l| {
            jv::arr(Some(l))
                .iter()
                .map(|c| jv::arr(Some(c)).iter().filter_map(|d| jv::as_num(Some(d)).map(|n| n as u8)).collect())
                .collect()
        })
        .collect()
}

/// `brailleLines(f)`: the lines of cells a braille feature is built from.
pub fn braille_lines(f: &Value) -> Vec<Vec<Cell>> {
    let grade = f.get("grade");
    if jv::is_str(grade, "2") {
        return cells_of(f.get("cells").unwrap_or(&Value::Null));
    }
    let text = js::string_of(f.get("text"));
    if !jv::is_str(grade, "brf") {
        return braille_cells(&text).lines;
    }
    let b = brf_pages(&text);
    page_of(f, &b.pages).cloned().unwrap_or_default()
}

/// A translator's answer: `{ ok, cells, why }` as JSON; `Err` stands for a throw.
pub type Translator = Box<dyn Fn(&str) -> Result<Value, String>>;
thread_local! {
    static TRANSLATOR: RefCell<Option<(u64, std::rc::Rc<dyn Fn(&str) -> Result<Value, String>>)>> = const { RefCell::new(None) };
    static NEXT: RefCell<u64> = const { RefCell::new(1) };
}
/// `setBrailleTranslator(fn)` → the id `off_braille_translator` takes (the JS returns `off()`).
pub fn set_braille_translator(f: Translator) -> u64 {
    let id = NEXT.with(|n| {
        let mut n = n.borrow_mut();
        let id = *n;
        *n = n.saturating_add(1);
        id
    });
    TRANSLATOR.with(|t| *t.borrow_mut() = Some((id, std::rc::Rc::from(f))));
    id
}
/// The `off()` that `setBrailleTranslator` returned: removes the translator only if it is still the one set.
pub fn off_braille_translator(id: u64) {
    TRANSLATOR.with(|t| {
        let mut t = t.borrow_mut();
        if t.as_ref().is_some_and(|(i, _)| *i == id) {
            *t = None;
        }
    });
}
/// `brailleTranslator()`: is one set?
pub fn braille_translator() -> bool {
    TRANSLATOR.with(|t| t.borrow().is_some())
}

/// `brailleContract(text)`: the text as contracted cells → `{ cells }` or `{ why }`.
pub fn braille_contract(text: &str) -> Value {
    let src = clean(text);
    let why = |s: String| json!({"why": s});
    let Some(tr) = TRANSLATOR.with(|t| t.borrow().as_ref().map(|(_, f)| f.clone())) else { return why(t("braille.ui.need_addon", &[])) };
    if uses_names(&src) {
        return why(t("braille.err.contract_names", &[]));
    }
    if units(text) > BRAILLE_TEXT_MAX || src.split('\n').count() > BRAILLE_LINES_MAX {
        return why(t("braille.err.too_long", &[("max", F::N(BRAILLE_TEXT_MAX as f64)), ("lines", F::N(BRAILLE_LINES_MAX as f64))]));
    }
    let failed = || why(t("braille.err.contract_failed", &[]));
    let Ok(r) = tr(&src) else { return failed() };
    if !jv::truthy(r.get("ok")) {
        let w = r.get("why");
        return why(if jv::truthy(w) { js::string_of(w) } else { t("braille.err.contract_failed", &[]) });
    }
    let cells = r.get("cells").cloned().unwrap_or(Value::Null);
    if !good_cells(&cells) {
        return failed();
    }
    if !cells_of(&cells).iter().any(|l| l.iter().any(|c| !c.is_empty())) {
        return why(t("braille.err.no_text", &[]));
    }
    json!({"cells": cells})
}

/// One size: default, the usual range, the limits.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub key: &'static str,
    pub d: f64,
    pub lo: f64,
    pub hi: f64,
    pub min: f64,
    pub max: f64,
}
/// `BRAILLE_SIZES`.
pub const BRAILLE_SIZES: [Size; 5] = [
    Size { key: "dotDia", d: 1.5, lo: 1.4, hi: 1.6, min: 0.2, max: 20.0 },
    Size { key: "dotHeight", d: 0.5, lo: 0.3, hi: 0.9, min: 0.05, max: 10.0 },
    Size { key: "dotSpacing", d: 2.5, lo: 2.3, hi: 2.6, min: 0.3, max: 30.0 },
    Size { key: "cellSpacing", d: 6.0, lo: 6.0, hi: 7.6, min: 0.5, max: 100.0 },
    Size { key: "lineSpacing", d: 10.0, lo: 10.0, hi: 11.5, min: 1.0, max: 200.0 },
];
/// `BRAILLE_PLATE` (`lo` and `hi` unused: NaN).
pub const BRAILLE_PLATE: [Size; 2] = [
    Size { key: "margin", d: 3.0, lo: f64::NAN, hi: f64::NAN, min: 0.0, max: 100.0 },
    Size { key: "plateHeight", d: 0.6, lo: f64::NAN, hi: f64::NAN, min: 0.05, max: 100.0 },
];
fn all_sizes() -> impl Iterator<Item = Size> {
    BRAILLE_SIZES.iter().chain(BRAILLE_PLATE.iter()).copied()
}
/// `brailleDefaultSizes()`.
pub fn braille_default_sizes() -> Vec<(&'static str, f64)> {
    BRAILLE_SIZES.iter().map(|s| (s.key, s.d)).collect()
}

/// A dot of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub x: f64,
    pub y: f64,
    pub line: usize,
    pub cell: usize,
    pub dot: u8,
}
/// The answer of `brailleLayout`.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub dots: Vec<Dot>,
    pub width: f64,
    pub height: f64,
    pub longest: usize,
}
impl Layout {
    pub fn to_json(&self) -> Value {
        json!({
            "dots": self.dots.iter().map(|d| json!({"x": d.x, "y": d.y, "line": d.line, "cell": d.cell, "dot": d.dot})).collect::<Vec<_>>(),
            "width": self.width, "height": self.height, "longest": self.longest,
        })
    }
}
/// `brailleLayout(lines, sizes)`: dot centres, x to the right and y down, from the top left corner of the block.
pub fn braille_layout(lines: &[Vec<Cell>], dot_dia: f64, dot_spacing: f64, cell_spacing: f64, line_spacing: f64) -> Layout {
    let (d, s, cw, lh) = (dot_dia, dot_spacing, cell_spacing, line_spacing);
    let mut out = Layout::default();
    for (j, cells) in lines.iter().enumerate() {
        out.longest = out.longest.max(cells.len());
        for (k, c) in cells.iter().enumerate() {
            for &n in c {
                out.dots.push(Dot {
                    x: d / 2.0 + k as f64 * cw + if n > 3 { s } else { 0.0 },
                    y: d / 2.0 + j as f64 * lh + f64::from((n.wrapping_sub(1)) % 3) * s,
                    line: j,
                    cell: k,
                    dot: n,
                });
            }
        }
    }
    out.width = if out.longest > 0 { (out.longest as f64 - 1.0) * cw + s + d } else { 0.0 };
    out.height = if lines.is_empty() { 0.0 } else { (lines.len() as f64 - 1.0) * lh + 2.0 * s + d };
    out
}

/// `domeVolume(d, h)`: the volume of one spherical cap of base diameter d and height h.
pub fn dome_volume(d: f64, h: f64) -> f64 {
    std::f64::consts::PI * h * (3.0 * (d / 2.0).powi(2) + h * h) / 6.0
}

/// `brailleWarnings(f)`: the sizes outside their usual range: (key, lo, hi).
pub fn braille_warnings(f: &Value) -> Vec<(&'static str, f64, f64)> {
    BRAILLE_SIZES
        .iter()
        .filter(|s| {
            (match f.get(s.key) {
                Some(Value::Null) => Some(0.0),
                v => jv::as_num(v),
            })
            .is_some_and(|v| v < s.lo - 1e-9 || v > s.hi + 1e-9)
        })
        .map(|s| (s.key, s.lo, s.hi))
        .collect()
}

/// `brailleProblem(f)`: the one thing wrong with the values, as `[language key, values, the whole message]` (the last two optional).
pub fn braille_problem(f: &Value) -> Option<Value> {
    let fin = |v: Option<&Value>, lo: f64, hi: f64| match v {
        Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v.is_finite() && v >= lo - 1e-12 && v <= hi),
        _ => false,
    };
    let Some(text) = f.get("text").and_then(Value::as_str) else { return Some(json!(["braille.err.no_text"])) };
    let grade = f.get("grade");
    let lines: Vec<Vec<Cell>>;
    if jv::is_str(grade, "brf") {
        if units(text) > BRF_TEXT_MAX {
            return Some(json!(["braille.err.brf_long", {"max": BRF_TEXT_MAX}]));
        }
        let b = brf_pages(text);
        if !b.refused.is_empty() {
            return Some(json!(["braille.err.brf_char", {}, brf_refusal(&b.refused, b.pages.len())]));
        }
        for (p, page) in b.pages.iter().enumerate() {
            let cells = page.iter().map(Vec::len).max().unwrap_or(0);
            if page.len() > BRF_LINES_PER_PAGE || cells > BRF_CELLS_PER_LINE {
                return Some(
                    json!(["braille.err.brf_size", {"page": p + 1, "lines": page.len(), "cells": cells, "maxLines": BRF_LINES_PER_PAGE, "maxCells": BRF_CELLS_PER_LINE}]),
                );
            }
        }
        lines = page_of(f, &b.pages).cloned().unwrap_or_default();
    } else {
        if units(text) > BRAILLE_TEXT_MAX || text.split('\n').count() > BRAILLE_LINES_MAX {
            return Some(json!(["braille.err.too_long", {"max": BRAILLE_TEXT_MAX, "lines": BRAILLE_LINES_MAX}]));
        }
        if jv::is_str(grade, "2") {
            if !good_cells(f.get("cells").unwrap_or(&Value::Null)) {
                return Some(json!(["braille.err.contract_failed"]));
            }
            lines = cells_of(f.get("cells").unwrap_or(&Value::Null));
        } else {
            let c = braille_cells(text);
            if !c.refused.is_empty() {
                let chars = c.refused.iter().map(char::to_string).collect::<Vec<_>>().join(" ");
                return Some(json!(["braille.err.no_cell_given", {"chars": chars}, braille_refusal(&c.refused)]));
            }
            lines = c.lines;
        }
    }
    if !lines.iter().any(|l| l.iter().any(|x| !x.is_empty())) {
        return Some(json!(["braille.err.no_text"]));
    }
    for s in all_sizes() {
        if !fin(f.get(s.key), s.min, s.max) {
            return Some(json!(["braille.err.size", {"min": s.min, "max": s.max, "what": t(&format!("braille.field.{}", s.key), &[])}]));
        }
    }
    if !fin(f.get("angle"), -3600.0, 3600.0) {
        return Some(json!(["braille.err.angle"]));
    }
    let n = |k: &str| jv::as_num(f.get(k)).unwrap_or(f64::NAN);
    if n("dotDia") >= js::min(js::min(n("dotSpacing"), n("cellSpacing") - n("dotSpacing")), n("lineSpacing") - 2.0 * n("dotSpacing")) - 0.05
    {
        return Some(json!(["braille.err.touch"]));
    }
    None
}

/// `NAMED = /\{([\p{L}_][^{}]{0,39})\}/gu`: does the text hold a `{name}`?
pub fn uses_names(text: &str) -> bool {
    let cs: Vec<char> = text.chars().collect();
    (0..cs.len()).any(|i| {
        if cs.get(i) != Some(&'{') {
            return false;
        }
        let Some(&first) = cs.get(i + 1) else { return false };
        if !(first.is_alphabetic() || first == '_') || first == '{' || first == '}' {
            return false;
        }
        // up to 39 more characters other than braces, then the closing brace
        (0..=39).any(|k| {
            cs.get(i + 2 + k) == Some(&'}') && cs.get(i + 2..i + 2 + k).is_some_and(|mid| mid.iter().all(|c| *c != '{' && *c != '}'))
        })
    })
}

fn features(part: &Value) -> &[Value] {
    jv::arr(part.get("features"))
}
fn is_braille(f: &Value) -> bool {
    jv::is_str(f.get("type"), "braille")
}
/// `brailleNamesUsed(part)`.
pub fn braille_names_used(part: &Value) -> bool {
    features(part).iter().any(|f| is_braille(f) && !jv::is_str(f.get("grade"), "brf") && uses_names(&js::string_of(f.get("text"))))
}
/// `usesBraille(part)`.
pub fn uses_braille(part: &Value) -> bool {
    features(part).iter().any(is_braille)
}
/// `usesBrfBraille(part)`.
pub fn uses_brf_braille(part: &Value) -> bool {
    features(part).iter().any(|f| is_braille(f) && jv::is_str(f.get("grade"), "brf"))
}
/// `usesContractedBraille(part)`.
pub fn uses_contracted_braille(part: &Value) -> bool {
    features(part).iter().any(|f| is_braille(f) && jv::is_str(f.get("grade"), "2"))
}

/// `brailleDeps(f, nameFeatures)`: the feature ids a braille feature depends on (the face it stands on).
pub fn braille_deps(f: &Value, name_features: &dyn Fn(&str) -> Vec<String>) -> Vec<String> {
    let plane = f.get("plane");
    if !is_braille(f) || !plane.is_some_and(|p| jv::is_str(p.get("kind"), "face")) {
        return Vec::new();
    }
    let mut d: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if !d.contains(&s) {
            d.push(s);
        }
    };
    add(js::string_of(plane.and_then(|p| p.get("feature"))));
    if let Some(n) = plane.and_then(|p| p.get("name")).filter(|n| jv::truthy(Some(n))) {
        for x in name_features(&js::string_of(Some(n))) {
            add(x);
        }
    }
    d
}

/// `readBraille(f, g, c)`: reads one braille feature from a file (untrusted) into `g` (which carries its `name`). `read_plane` is the
/// context's `readPlane` (`readers::read_plane` with the context's ids and types). `Err` is the plain message.
pub fn read_braille(f: &Value, g: &mut Value, read_plane: &dyn Fn(Option<&Value>) -> Result<Value, String>) -> Result<(), String> {
    let name = js::string_of(g.get("name"));
    let bad = || t("braille.file.bad", &[("name", F::S(name.clone()))]);
    let need = |ok: bool| if ok { Ok(()) } else { Err(bad()) };
    let num = |v: Option<&Value>, lo: f64, hi: f64| matches!(v, Some(Value::Number(n)) if n.as_f64().is_some_and(|v| v.is_finite() && v >= lo && v <= hi));
    let brf = jv::is_str(f.get("grade"), "brf");
    let text = f.get("text").and_then(Value::as_str);
    need(text.is_some_and(|s| {
        if brf { units(s) <= BRF_TEXT_MAX } else { units(s) <= BRAILLE_TEXT_MAX && s.split('\n').count() <= BRAILLE_LINES_MAX }
    }))?;
    need(!brf || f.get("page").is_none() || num(f.get("page"), 1.0, BRF_TEXT_MAX as f64) && js::is_integer(jv::n(f, "page")))?;
    let at = jv::as_arr(f.get("at"));
    need(
        at.is_some_and(|a| a.len() == 2 && a.iter().all(|v| num(Some(v), -1e9, 1e9)))
            && num(f.get("angle"), -3600.0, 3600.0)
            && matches!(f.get("plate"), Some(Value::Bool(_))),
    )?;
    for s in all_sizes() {
        need(num(f.get(s.key), s.min, s.max))?;
    }
    let grade = f.get("grade");
    need(
        grade.is_none() || jv::is_str(grade, "1") || brf || (jv::is_str(grade, "2") && good_cells(f.get("cells").unwrap_or(&Value::Null))),
    )?;
    let plane = read_plane(f.get("plane")).map_err(|e| {
        let e = e.strip_suffix('.').unwrap_or(&e).to_string();
        t("braille.file.bad_plane", &[("name", F::S(name.clone())), ("problem", F::S(e))])
    })?;
    let get = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
    jv::set(g, "plane", plane);
    jv::set(g, "at", get("at"));
    jv::set(g, "angle", get("angle"));
    jv::set(g, "text", get("text"));
    jv::set(g, "plate", get("plate"));
    for s in all_sizes() {
        jv::set(g, s.key, get(s.key));
    }
    if jv::is_str(grade, "2") {
        jv::set(g, "grade", json!("2"));
        jv::set(g, "cells", get("cells"));
    }
    if brf {
        jv::set(g, "grade", json!("brf"));
        if jv::as_num(f.get("page")).is_some_and(|p| p > 1.0) {
            jv::set(g, "page", get("page"));
        }
    }
    Ok(())
}

/// The reader of the context part.js passes (`readers::Ctx`) as a plane reader for `read_braille`.
pub fn plane_reader<'a>(c: &'a readers::Ctx<'a>) -> impl Fn(Option<&Value>) -> Result<Value, String> + 'a {
    move |p| readers::read_plane(p, c, true)
}
