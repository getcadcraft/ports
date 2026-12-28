//! docx-read.js (0.17.0, MW.1667): a text document (.docx) -> an ordered list of blocks (no DOM).
//!
//! [`read_docx`] gives [`Docx`]: `blocks`, `headers`, `footers`, `footnotes`, `textboxes`, `counts`, `body_pt`, `font`,
//! `text_width_mm`. A block is a paragraph (runs with their bold / italic / underline / strike / size in points / colour / font /
//! super- or subscript, alignment, indents and spacing in millimetres, heading level, list label), a table (column widths, cells
//! with their paragraphs, merges, header row), a picture (bytes, size in millimetres) or a page break. Styles resolve as: document
//! defaults, paragraph style, numbering (indents), character style, direct formatting.
//!
//! Differences from the JS: the archive is read by this crate's checked `zip::unzip` (every entry is unpacked and checked up front;
//! a zip with bytes in front of it, an entry with a wrong checksum, and an archive that unpacks to more than a pack may hold are
//! refused as `damaged`); a lone UTF-16 surrogate (a `<w:sym>` code in D800..DFFF, a numeric reference) reads as U+FFFD; XML
//! nested deeper than [`crate::xmlnode::MAX_DEPTH`] is refused as `damaged`; a picture block keeps its `part` (the name of the
//! archive entry it came from).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use crate::jsv::{i32_of, parse_int_radix16};
use crate::xmlnode::{Node, num, parse_xml};
use crate::zip::unzip;
use cc_cad::js;
use std::collections::{HashMap, HashSet};

/// The largest file read.
pub const MAX_FILE: usize = 100 * 1024 * 1024;
/// `LIMITS`
pub const LIM_BLOCKS: usize = 20000;
pub const LIM_CHARS: usize = 2_000_000;
pub const LIM_PICTURES: usize = 500;
pub const LIM_PART: usize = 40 * 1024 * 1024;
pub const LIM_ROWS: usize = 2000;
pub const LIM_COLS: usize = 200;
pub const LIM_DEPTH: usize = 40;
const TWIP: f64 = 25.4 / 1440.0;
const EMU: f64 = 1.0 / 36000.0;

/// A refusal: the JS's `Error('docx.' + code)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocxError(pub &'static str);
impl core::fmt::Display for DocxError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "docx.{}", self.0)
    }
}

/// `looksZip(b)`: does this look like a text document by its first bytes?
pub fn looks_zip(b: &[u8]) -> bool {
    b.len() > 3 && b.first() == Some(&0x50) && b.get(1) == Some(&0x4b)
}
fn is_cfb(b: &[u8]) -> bool {
    b.len() > 8 && b.get(..4) == Some(&[0xd0, 0xcf, 0x11, 0xe0][..])
}

/// One run of a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub b: bool,
    pub i: bool,
    pub u: bool,
    pub k: bool,
    pub size: f64,
    pub color: Option<String>,
    pub font: Option<String>,
    pub va: Option<String>,
}
/// A list label.
#[derive(Clone, Debug, PartialEq)]
pub struct ListLabel {
    pub level: usize,
    pub label: String,
}
/// A paragraph. `size` is only on an empty one (the paragraph mark's size).
#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub runs: Vec<Run>,
    pub align: String,
    pub left: f64,
    pub first: f64,
    pub heading: f64,
    pub list: Option<ListLabel>,
    pub before: f64,
    pub after: f64,
    pub size: Option<f64>,
}
/// A table cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub paras: Vec<Para>,
    pub align: String,
    pub fill: Option<String>,
}
/// A table: `merges` are `[r0, c0, r1, c1]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub cols: Vec<f64>,
    pub rows: Vec<Vec<Option<Cell>>>,
    pub merges: Vec<[usize; 4]>,
    pub header: bool,
}
/// A picture: its bytes (None when the part could not be read), size in millimetres (0 = not known), whether it is cropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub part: String,
    pub bytes: Option<Vec<u8>>,
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub cropped: bool,
}
/// A block.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Para),
    Table(Table),
    Picture(Picture),
    PageBreak,
}
/// What the reader found and left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub paragraphs: usize,
    pub tables: usize,
    pub pictures: usize,
    pub headers: usize,
    pub footers: usize,
    pub footnotes: usize,
    pub textboxes: usize,
    pub equations: usize,
    pub charts: usize,
    pub diagrams: usize,
    pub objects: usize,
    pub comments: usize,
    pub deleted: usize,
    pub justified: usize,
    pub cropped: usize,
    pub nested: usize,
    pub unread: usize,
    pub cut: usize,
}
/// `readDocx(bytes)`
#[derive(Clone, Debug, PartialEq)]
pub struct Docx {
    pub blocks: Vec<Block>,
    pub headers: Vec<Block>,
    pub footers: Vec<Block>,
    pub footnotes: Vec<Block>,
    pub textboxes: Vec<Block>,
    pub counts: Counts,
    pub body_pt: f64,
    pub font: Option<String>,
    pub text_width_mm: f64,
}

// ---- properties ----
fn on(node: Option<&Node>) -> bool {
    node.is_some_and(|n| !["0", "false", "off", "none"].contains(&n.attr("val").unwrap_or("1").to_lowercase().as_str()))
}
fn hex(v: Option<&str>) -> Option<String> {
    let v = v?;
    (v.len() == 6 && v.bytes().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", v.to_lowercase()))
}
fn truthy(s: Option<&str>) -> Option<&str> {
    s.filter(|x| !x.is_empty())
}
fn to_i32(x: f64) -> i64 {
    i32_of(x)
}

/// Run properties: only what an rPr says (`Some` = set).
#[derive(Clone, Debug, Default)]
struct Rp {
    b: Option<bool>,
    i: Option<bool>,
    u: Option<bool>,
    k: Option<bool>,
    size: Option<f64>,
    color: Option<Option<String>>,
    font: Option<String>,
    va: Option<Option<String>>,
    hidden: Option<bool>,
    caps: Option<bool>,
}
impl Rp {
    fn over(&mut self, o: &Rp) {
        macro_rules! m {
            ($($f:ident),*) => { $(if o.$f.is_some() { self.$f = o.$f.clone(); })* };
        }
        m!(b, i, u, k, size, color, font, va, hidden, caps);
    }
}
/// Paragraph properties: only what a pPr says.
#[derive(Clone, Debug, Default)]
struct Pp {
    align: Option<String>,
    justified: Option<bool>,
    left: Option<f64>,
    first: Option<f64>,
    before: Option<f64>,
    after: Option<f64>,
    num_id: Option<String>,
    ilvl: Option<usize>,
    outline: Option<f64>,
    page_break: Option<bool>,
}
impl Pp {
    fn over(&mut self, o: &Pp) {
        macro_rules! m {
            ($($f:ident),*) => { $(if o.$f.is_some() { self.$f = o.$f.clone(); })* };
        }
        m!(align, justified, left, first, before, after, num_id, ilvl, outline, page_break);
    }
}
#[derive(Default)]
struct Theme {
    major: Option<String>,
    minor: Option<String>,
}

fn run_props(r: Option<&Node>, theme: &Theme) -> Rp {
    let mut o = Rp::default();
    let Some(r) = r else { return o };
    for c in &r.children {
        match c.name.as_str() {
            "b" => o.b = Some(on(Some(c))),
            "i" => o.i = Some(on(Some(c))),
            "u" => o.u = Some(on(Some(c))),
            "strike" | "dstrike" => o.k = Some(on(Some(c))),
            "sz" => {
                let s = num(c.attr("val"), 0.0) / 2.0;
                if s > 0.0 && s < 2000.0 {
                    o.size = Some(s);
                }
            }
            "color" => {
                o.color = Some(match truthy(c.attr("val")) {
                    Some(v) if v.to_lowercase() != "000000" => hex(Some(v)),
                    _ => None,
                });
            }
            "vertAlign" => {
                o.va = Some(match c.attr("val") {
                    Some("superscript") => Some("super".to_string()),
                    Some("subscript") => Some("sub".to_string()),
                    _ => None,
                });
            }
            "rFonts" => {
                let th = truthy(c.attr("asciiTheme")).or(truthy(c.attr("hAnsiTheme")));
                let themed =
                    th.and_then(|t| if t.to_lowercase().starts_with("major") { theme.major.as_deref() } else { theme.minor.as_deref() });
                let f = truthy(c.attr("ascii")).or(truthy(c.attr("hAnsi"))).or(truthy(themed)).or(truthy(c.attr("cs")));
                if let Some(f) = f {
                    o.font = Some(f.to_string());
                }
            }
            "vanish" => o.hidden = Some(on(Some(c))),
            "caps" => o.caps = Some(on(Some(c))),
            _ => {}
        }
    }
    o
}
fn para_props(p: Option<&Node>) -> Pp {
    let mut o = Pp::default();
    let Some(p) = p else { return o };
    for c in &p.children {
        match c.name.as_str() {
            "jc" => {
                let v = c.attr("val");
                o.align = Some(
                    match v {
                        Some("center") => "center",
                        Some("right" | "end") => "right",
                        _ => "left",
                    }
                    .to_string(),
                );
                o.justified = Some(matches!(v, Some("both" | "distribute")));
            }
            "ind" => {
                if let Some(l) = c.attr("left").or(c.attr("start")) {
                    o.left = Some(num(Some(l), 0.0) * TWIP);
                }
                if let Some(h) = c.attr("hanging") {
                    o.first = Some(-num(Some(h), 0.0) * TWIP);
                } else if let Some(f) = c.attr("firstLine") {
                    o.first = Some(num(Some(f), 0.0) * TWIP);
                }
            }
            "spacing" => {
                if let Some(v) = c.attr("before") {
                    o.before = Some(num(Some(v), 0.0) * TWIP);
                }
                if let Some(v) = c.attr("after") {
                    o.after = Some(num(Some(v), 0.0) * TWIP);
                }
            }
            "numPr" => {
                let id = c.kid("numId").and_then(|k| k.attr("val"));
                let lvl = c.kid("ilvl").and_then(|k| k.attr("val"));
                if let Some(id) = id {
                    o.num_id = Some(id.to_string());
                }
                if let Some(l) = lvl {
                    o.ilvl = Some(to_i32(num(Some(l), 0.0)).clamp(0, 8) as usize);
                }
            }
            "outlineLvl" => {
                let v = num(c.attr("val"), 9.0);
                o.outline = Some(if v < 9.0 { v + 1.0 } else { 0.0 });
            }
            "pageBreakBefore" => o.page_break = Some(on(Some(c))),
            _ => {}
        }
    }
    o
}

// ---- styles ----
struct Style {
    name: String,
    based: Option<String>,
    r: Rp,
    p: Pp,
}
struct Styles {
    def_r: Rp,
    def_p: Pp,
    def_para: Option<String>,
    map: HashMap<String, Style>,
}
struct Chain {
    r: Rp,
    p: Pp,
    name: String,
}
fn read_styles(root: Option<&Node>, theme: &Theme) -> Styles {
    let d = root.and_then(|r| r.kid("docDefaults"));
    let def_r = run_props(d.and_then(|d| d.kid("rPrDefault").unwrap_or(d).kid("rPr")), theme);
    let def_p = para_props(d.and_then(|d| d.kid("pPrDefault").unwrap_or(d).kid("pPr")));
    let mut map = HashMap::new();
    let mut def_para = None;
    if let Some(root) = root {
        for s in root.kids("style") {
            let Some(id) = truthy(s.attr("styleId")) else { continue };
            let name = truthy(s.kid("name").and_then(|n| n.attr("val"))).unwrap_or(id).to_string();
            map.insert(
                id.to_string(),
                Style {
                    name,
                    based: s.kid("basedOn").and_then(|n| n.attr("val")).map(str::to_string),
                    r: run_props(s.kid("rPr"), theme),
                    p: para_props(s.kid("pPr")),
                },
            );
            if s.attr("type") == Some("paragraph") && matches!(s.attr("default"), Some("1" | "true")) {
                def_para = Some(id.to_string());
            }
        }
    }
    Styles { def_r, def_p, def_para, map }
}
impl Styles {
    fn chain(&self, id: Option<&str>) -> Chain {
        let Some(id) = truthy(id) else { return Chain { r: Rp::default(), p: Pp::default(), name: String::new() } };
        let mut seen: HashSet<&str> = HashSet::new();
        let mut list: Vec<&Style> = Vec::new();
        let mut s = self.map.get(id);
        let mut sid = id;
        while let Some(st) = s {
            if seen.contains(sid) || list.len() >= LIM_DEPTH {
                break;
            }
            seen.insert(sid);
            list.insert(0, st);
            match st.based.as_deref() {
                Some(b) => {
                    sid = b;
                    s = self.map.get(b);
                }
                None => s = None,
            }
        }
        let mut out = Chain { r: Rp::default(), p: Pp::default(), name: self.map.get(id).map(|s| s.name.clone()).unwrap_or_default() };
        for s in list {
            out.r.over(&s.r);
            out.p.over(&s.p);
        }
        out
    }
}

// ---- numbering ----
#[derive(Clone)]
struct Lvl {
    start: f64,
    fmt: String,
    text: String,
    legal: bool,
    restart: Option<f64>,
    p: Pp,
}
#[derive(Clone, Default)]
struct Abs {
    id: Option<String>,
    levels: Vec<Option<Lvl>>,
    has_levels: bool,
    style_link: Option<String>,
    num_style_link: Option<String>,
}
struct Over {
    start: Option<f64>,
    lvl: Option<Lvl>,
}
struct NumDef {
    abs: Option<String>,
    over: Vec<Option<Over>>,
}
struct Numbering {
    abs: Vec<Abs>,
    nums: HashMap<String, NumDef>,
}
fn lvl_of(l: &Node) -> Lvl {
    let fmt = truthy(l.kid("numFmt").and_then(|n| n.attr("val")))
        .or(truthy(l.kid("AlternateContent").unwrap_or(l).kid("Choice").unwrap_or(l).kid("numFmt").and_then(|n| n.attr("val"))))
        .unwrap_or("decimal")
        .to_string();
    Lvl {
        start: num(l.kid("start").and_then(|n| n.attr("val")), 1.0),
        fmt,
        text: l.kid("lvlText").and_then(|n| n.attr("val")).unwrap_or("").to_string(),
        legal: on(l.kid("isLgl")),
        restart: l.kid("lvlRestart").map(|n| num(n.attr("val"), 0.0)),
        p: para_props(l.kid("pPr")),
    }
}
fn read_numbering(root: Option<&Node>) -> Numbering {
    let mut abs: Vec<Abs> = Vec::new();
    let mut nums: HashMap<String, NumDef> = HashMap::new();
    if let Some(root) = root {
        for a in root.kids("abstractNum") {
            let mut e = Abs { id: a.attr("abstractNumId").map(str::to_string), levels: vec![None; 9], ..Abs::default() };
            for l in a.kids("lvl") {
                let idx = to_i32(num(l.attr("ilvl"), 0.0));
                if idx >= 0 {
                    e.has_levels = true;
                    if let Some(slot) = e.levels.get_mut(idx as usize) {
                        *slot = Some(lvl_of(l));
                    }
                }
            }
            e.style_link = a.kid("styleLink").and_then(|n| n.attr("val")).map(str::to_string);
            e.num_style_link = a.kid("numStyleLink").and_then(|n| n.attr("val")).map(str::to_string);
            match abs.iter_mut().find(|x| x.id == e.id) {
                Some(slot) => *slot = e,
                None => abs.push(e),
            }
        }
        for n in root.kids("num") {
            let mut over: Vec<Option<Over>> = (0..9).map(|_| None).collect();
            for o in n.kids("lvlOverride") {
                let l = to_i32(num(o.attr("ilvl"), 0.0));
                let so = o.kid("startOverride");
                let lv = o.kid("lvl");
                if l >= 0
                    && let Some(slot) = over.get_mut(l as usize)
                {
                    *slot = Some(Over { start: so.map(|s| num(s.attr("val"), 1.0)), lvl: lv.map(lvl_of) });
                }
            }
            if let Some(id) = n.attr("numId") {
                nums.insert(id.to_string(), NumDef { abs: n.kid("abstractNumId").and_then(|k| k.attr("val")).map(str::to_string), over });
            }
        }
    }
    // an abstract list that only points at a list style takes that style's levels
    for k in 0..abs.len() {
        let Some(a) = abs.get(k) else { continue };
        let Some(link) = truthy(a.num_style_link.as_deref()).map(str::to_string) else { continue };
        if a.has_levels {
            continue;
        }
        let real =
            abs.iter().find(|b| b.style_link.as_deref() == Some(link.as_str()) && b.has_levels).map(|b| (b.levels.clone(), b.has_levels));
        if let (Some((lv, h)), Some(a)) = (real, abs.get_mut(k)) {
            a.levels = lv;
            a.has_levels = h;
        }
    }
    Numbering { abs, nums }
}

fn roman(mut n: f64) -> String {
    const R: [(f64, &str); 13] = [
        (1000.0, "m"),
        (900.0, "cm"),
        (500.0, "d"),
        (400.0, "cd"),
        (100.0, "c"),
        (90.0, "xc"),
        (50.0, "l"),
        (40.0, "xl"),
        (10.0, "x"),
        (9.0, "ix"),
        (5.0, "v"),
        (4.0, "iv"),
        (1.0, "i"),
    ];
    let mut s = String::new();
    for (v, r) in R {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}
fn letters(n: f64) -> String {
    let code = (97.0 + (n - 1.0) % 26.0).trunc();
    let ch = char::from_u32(code.rem_euclid(65536.0) as u32).unwrap_or('\u{fffd}');
    let count = ((n - 1.0) / 26.0).floor() + 1.0;
    let count = count.min(8.0).trunc().max(0.0) as usize;
    ch.to_string().repeat(count)
}
/// `formatNumber(n, fmt)`: a list counter in a numbering format.
pub fn format_number(n: f64, fmt: &str) -> String {
    let n = if !(0.0..=100_000.0).contains(&n) { 1.0 } else { n };
    match fmt {
        "upperLetter" => {
            if n != 0.0 {
                letters(n).to_uppercase()
            } else {
                String::new()
            }
        }
        "lowerLetter" => {
            if n != 0.0 {
                letters(n)
            } else {
                String::new()
            }
        }
        "upperRoman" => {
            if n < 4000.0 {
                roman(n).to_uppercase()
            } else {
                js::num_to_string(n)
            }
        }
        "lowerRoman" => {
            if n < 4000.0 {
                roman(n)
            } else {
                js::num_to_string(n)
            }
        }
        "decimalZero" => {
            if n < 10.0 {
                format!("0{}", js::num_to_string(n))
            } else {
                js::num_to_string(n)
            }
        }
        _ => js::num_to_string(n),
    }
}
fn bullet_char(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let Some(&c) = u.first() else { return "\u{2022}".into() };
    if c == 0xf0b7 {
        return "\u{2022}".into();
    }
    if c == 0xf0a7 {
        return "\u{25aa}".into();
    }
    if (0xe000..=0xf8ff).contains(&c) {
        return "\u{2022}".into();
    }
    String::from_utf16_lossy(u.get(..4.min(u.len())).unwrap_or(&[]))
}

/// The counters of every list, advanced paragraph by paragraph.
#[derive(Default)]
struct Counter {
    state: Vec<(Option<String>, Vec<Option<f64>>)>,
    started: HashSet<String>,
}
impl Counter {
    fn label(&mut self, nb: &Numbering, num_id: &str, ilvl: usize) -> Option<(String, Pp)> {
        let n = nb.nums.get(num_id)?;
        if num_id == "0" {
            return None;
        }
        let a = nb.abs.iter().find(|a| a.id == n.abs)?;
        let level_at = |l: usize| -> Option<&Lvl> {
            n.over.get(l).and_then(|o| o.as_ref()).and_then(|o| o.lvl.as_ref()).or_else(|| a.levels.get(l).and_then(|x| x.as_ref()))
        };
        let lv = level_at(ilvl)?;
        let slot = match self.state.iter().position(|(k, _)| *k == n.abs) {
            Some(p) => p,
            None => {
                self.state.push((n.abs.clone(), vec![None; 9]));
                self.state.len() - 1
            }
        };
        let c = &mut self.state.get_mut(slot)?.1;
        let key = format!("{num_id}:{ilvl}");
        let ov_start = n.over.get(ilvl).and_then(|o| o.as_ref()).and_then(|o| o.start);
        if self.started.insert(key)
            && let Some(s) = ov_start
            && let Some(x) = c.get_mut(ilvl)
        {
            *x = Some(s - 1.0);
        }
        let cur = c.get(ilvl).copied().flatten().unwrap_or_else(|| ov_start.unwrap_or(lv.start) - 1.0) + 1.0;
        if let Some(x) = c.get_mut(ilvl) {
            *x = Some(cur);
        }
        for l in ilvl + 1..9 {
            let r = level_at(l).and_then(|x| x.restart);
            if r == Some(0.0) {
                continue;
            }
            if r.is_none_or(|r| r > ilvl as f64)
                && let Some(x) = c.get_mut(l)
            {
                *x = None;
            }
        }
        if lv.fmt == "bullet" {
            return Some((bullet_char(&lv.text), lv.p.clone()));
        }
        if lv.fmt == "none" {
            return Some((strip_pct_digit(&lv.text), lv.p.clone()));
        }
        // %1 .. %9
        let cs: Vec<char> = lv.text.chars().collect();
        let mut label = String::new();
        let mut k = 0;
        while k < cs.len() {
            let ch = cs.get(k).copied().unwrap_or(' ');
            if ch == '%'
                && let Some(d) = cs.get(k + 1).and_then(|d| d.to_digit(10)).filter(|d| *d >= 1)
            {
                let l = (d - 1) as usize;
                let other = level_at(l);
                let v = c.get(l).copied().flatten().unwrap_or_else(|| other.map_or(1.0, |o| o.start));
                let fmt = if lv.legal { "decimal" } else { other.map(|o| o.fmt.as_str()).filter(|f| !f.is_empty()).unwrap_or("decimal") };
                label.push_str(&format_number(v, fmt));
                k += 2;
                continue;
            }
            label.push(ch);
            k += 1;
        }
        Some((label, lv.p.clone()))
    }
}
fn strip_pct_digit(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut k = 0;
    while k < cs.len() {
        let ch = cs.get(k).copied().unwrap_or(' ');
        if ch == '%' && cs.get(k + 1).is_some_and(char::is_ascii_digit) {
            k += 2;
            continue;
        }
        out.push(ch);
        k += 1;
    }
    out
}

// ---- relationships ----
struct Rel {
    target: String,
    external: bool,
}
type Rels = HashMap<Option<String>, Rel>;
fn read_rels(root: Option<&Node>) -> Rels {
    let mut m = HashMap::new();
    if let Some(root) = root {
        for r in root.kids("Relationship") {
            m.insert(
                r.attr("Id").map(str::to_string),
                Rel { target: r.attr("Target").unwrap_or("").to_string(), external: r.attr("TargetMode") == Some("External") },
            );
        }
    }
    m
}
/// A relationship target of a part in word/ -> the zip entry name.
fn part_name(target: &str) -> String {
    let full = match target.strip_prefix('/') {
        Some(t) => t.to_string(),
        None => format!("word/{target}"),
    };
    let mut out: Vec<&str> = Vec::new();
    for p in full.split('/') {
        if p == ".." {
            out.pop();
        } else if p != "." && !p.is_empty() {
            out.push(p);
        }
    }
    out.join("/")
}

enum Item<'a> {
    N(&'a Node),
    Deleted,
}
/// Children of a container, with the wrappers that only group (content controls, smart tags, alternate content) opened.
fn flat<'a>(node: &'a Node, depth: usize, out: &mut Vec<Item<'a>>) {
    for c in &node.children {
        if depth > LIM_DEPTH {
            return;
        }
        match c.name.as_str() {
            "sdt" => {
                if let Some(x) = c.kid("sdtContent") {
                    flat(x, depth + 1, out);
                }
            }
            "smartTag" | "customXml" | "hyperlink" | "fldSimple" | "ins" | "moveTo" | "sdtContent" | "dir" | "bdo" => {
                flat(c, depth + 1, out)
            }
            "AlternateContent" => {
                if let Some(x) = c.kid("Choice").or(c.kid("Fallback")) {
                    flat(x, depth + 1, out);
                }
            }
            "del" | "moveFrom" => {
                if !c.children.is_empty() {
                    out.push(Item::Deleted);
                }
            }
            _ => out.push(Item::N(c)),
        }
    }
}

struct Found<'a> {
    boxed: Option<&'a Node>,
    id: Option<String>,
    size: Option<(f64, f64)>,
    crop: bool,
}
// `(?:^|;)\s*key:\s*([\d.]+)(pt|in|mm|cm|px)?` -> the length in millimetres (0 when it is not there)
fn style_len(style: &str, key: &str) -> f64 {
    let cs: Vec<char> = style.chars().collect();
    let mut starts: Vec<usize> = vec![0];
    starts.extend(cs.iter().enumerate().filter(|(_, c)| **c == ';').map(|(i, _)| i + 1));
    // a candidate at 0 consumes nothing, one after a ';' consumes the ';' (already counted in the +1)
    for (n, s0) in starts.into_iter().enumerate() {
        let _ = n;
        let mut k = s0;
        while cs.get(k).is_some_and(|c| js::is_ws(*c)) {
            k += 1;
        }
        let kc: Vec<char> = key.chars().collect();
        if cs.get(k..k + kc.len()) != Some(&kc[..]) {
            continue;
        }
        k += kc.len();
        if cs.get(k) != Some(&':') {
            continue;
        }
        k += 1;
        while cs.get(k).is_some_and(|c| js::is_ws(*c)) {
            k += 1;
        }
        let st = k;
        while cs.get(k).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
            k += 1;
        }
        if k == st {
            continue;
        }
        let numtxt: String = cs.get(st..k).unwrap_or(&[]).iter().collect();
        let v: f64 = numtxt.parse().unwrap_or(f64::NAN);
        let unit: String = cs.get(k..(k + 2).min(cs.len())).unwrap_or(&[]).iter().collect();
        let f = match unit.as_str() {
            "in" => 25.4,
            "mm" => 1.0,
            "cm" => 10.0,
            "px" => 25.4 / 96.0,
            _ => 25.4 / 72.0,
        };
        return v * f;
    }
    0.0
}

enum Seg {
    Runs(Vec<Run>),
    B(Block),
}

struct Ctx<'z> {
    zip: &'z HashMap<String, Vec<u8>>,
    theme: Theme,
    styles: Styles,
    numbering: Numbering,
    counter: Counter,
    counts: Counts,
    chars: usize,
    nblocks: usize,
    wanted: usize,
    textboxes: Vec<Block>,
    note_refs: Vec<(bool, Option<String>)>,
}

fn entry_bytes<'z>(zip: &'z HashMap<String, Vec<u8>>, name: &str) -> Result<Option<&'z Vec<u8>>, DocxError> {
    let Some(e) = zip.get(name) else { return Ok(None) };
    if e.len() > LIM_PART {
        return Err(DocxError("big"));
    }
    Ok(Some(e))
}
fn xml_of(zip: &HashMap<String, Vec<u8>>, name: &str) -> Result<Option<Node>, DocxError> {
    let Some(d) = entry_bytes(zip, name)? else { return Ok(None) };
    let mut s = String::from_utf8_lossy(d).into_owned();
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
    // the XML reader drops all-blank text: a run that holds only spaces keeps them as character references
    let s = keep_blank_runs(&s);
    if !js::trim_end(&s).ends_with('>') {
        return Err(DocxError("damaged"));
    }
    parse_xml(&s).map(Some).map_err(|_| DocxError("damaged"))
}
// (<w:t\b[^>]*(?<!\/)>)(\s+)(<\/w:t>)  ->  the spaces as `&#32;`
fn keep_blank_runs(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut i = 0;
    while let Some(p) = s.get(i..).and_then(|t| t.find("<w:t")).map(|p| p + i) {
        i = p + 4;
        // \b: the next character is not a word character
        if b.get(p + 4).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
            continue;
        }
        let Some(gt) = b.get(p + 4..).and_then(|t| t.iter().position(|c| *c == b'>')).map(|g| g + p + 4) else { break };
        if b.get(gt - 1) == Some(&b'/') && gt > p + 4 {
            continue;
        }
        let after = s.get(gt + 1..).unwrap_or("");
        let ws: String = after.chars().take_while(|c| js::is_ws(*c)).collect();
        if ws.is_empty() || !after.get(ws.len()..).is_some_and(|t| t.starts_with("</w:t>")) {
            continue;
        }
        out.push_str(s.get(last..=gt).unwrap_or(""));
        for _ in ws.chars() {
            out.push_str("&#32;");
        }
        last = gt + 1 + ws.len();
        i = last;
    }
    out.push_str(s.get(last..).unwrap_or(""));
    out
}
fn rels_of(zip: &HashMap<String, Vec<u8>>, part: &str) -> Result<Rels, DocxError> {
    let (dir, file) = match part.rfind('/') {
        Some(i) => (part.get(..=i).unwrap_or(""), part.get(i + 1..).unwrap_or(part)),
        None => ("", part),
    };
    let x = xml_of(zip, &format!("{dir}_rels/{file}.rels"))?;
    Ok(read_rels(x.as_ref()))
}

impl Ctx<'_> {
    fn push(&mut self, list: &mut Vec<Block>, b: Block) {
        self.nblocks += 1;
        if self.nblocks > LIM_BLOCKS {
            self.counts.cut += 1;
            return;
        }
        list.push(b);
    }
    fn note_deleted(&mut self, items: &[Item]) {
        for i in items {
            if matches!(i, Item::Deleted) {
                self.counts.deleted += 1;
            }
        }
    }
    /// A drawing or a VML picture inside a run -> pictures, text boxes, charts.
    fn drawing(&mut self, node: &Node, rels: &Rels, out: &mut Vec<Block>, depth: usize) -> Result<(), DocxError> {
        let mut found: Vec<Found> = Vec::new();
        self.scan(node, None, 0, &mut found);
        for f in found {
            if let Some(bx) = f.boxed {
                self.counts.textboxes += 1;
                if depth < 3 {
                    let got = self.blocks_of(bx, rels, depth + 1)?;
                    self.textboxes.extend(got);
                }
                continue;
            }
            let Some(rel) = rels.get(&f.id).filter(|r| !r.external) else {
                self.counts.unread += 1;
                continue;
            };
            let name = part_name(&rel.target);
            if !self.zip.contains_key(&name) || self.wanted >= LIM_PICTURES {
                self.counts.unread += 1;
                continue;
            }
            let (w, h) = f.size.map_or((0.0, 0.0), |(w, h)| (if w > 0.0 { w } else { 0.0 }, if h > 0.0 { h } else { 0.0 }));
            let pic = Picture { name: name.rsplit('/').next().unwrap_or("").to_string(), part: name, bytes: None, w, h, cropped: f.crop };
            if f.crop {
                self.counts.cropped += 1;
            }
            self.counts.pictures += 1;
            self.wanted += 1;
            out.push(Block::Picture(pic));
        }
        Ok(())
    }
    fn scan<'a>(&mut self, n: &'a Node, size: Option<(f64, f64)>, d: usize, found: &mut Vec<Found<'a>>) {
        if d > LIM_DEPTH {
            return;
        }
        let mut size = size;
        if n.name == "AlternateContent" {
            if let Some(x) = n.kid("Choice").or(n.kid("Fallback")) {
                self.scan(x, size, d + 1, found);
            }
            return;
        }
        if (n.name == "inline" || n.name == "anchor")
            && let Some(e) = n.kid("extent")
        {
            size = Some((num(e.attr("cx"), 0.0) * EMU, num(e.attr("cy"), 0.0) * EMU));
        }
        if (n.name == "shape" || n.name == "rect")
            && let Some(st) = truthy(n.attr("style"))
        {
            let w = style_len(st, "width");
            if w > 0.0 {
                size = Some((w, style_len(st, "height")));
            }
        }
        if n.name == "txbxContent" {
            found.push(Found { boxed: Some(n), id: None, size: None, crop: false });
            return;
        }
        if n.name == "blip" || n.name == "imagedata" {
            let id = truthy(n.attr("embed")).or(truthy(n.attr("id")));
            if let Some(id) = id {
                found.push(Found { boxed: None, id: Some(id.to_string()), size, crop: false });
            }
        }
        if n.name == "srcRect"
            && ["l", "t", "r", "b"].iter().any(|k| num(n.attr(k), 0.0) > 0.0)
            && let Some(l) = found.last_mut()
        {
            l.crop = true;
        }
        if n.name == "chart" {
            self.counts.charts += 1;
        }
        if n.name == "relIds" {
            self.counts.diagrams += 1;
        }
        for c in &n.children {
            self.scan(c, size, d + 1, found);
        }
    }

    fn add(&mut self, runs: &mut Vec<Run>, text: &str, rp: &Rp) {
        if text.is_empty() || rp.hidden == Some(true) {
            return;
        }
        self.chars += text.encode_utf16().count();
        if self.chars > LIM_CHARS {
            self.counts.cut += 1;
            return;
        }
        runs.push(Run {
            text: if rp.caps == Some(true) { text.to_uppercase() } else { text.to_string() },
            b: rp.b == Some(true),
            i: rp.i == Some(true),
            u: rp.u == Some(true),
            k: rp.k == Some(true),
            size: rp.size.filter(|s| *s != 0.0).unwrap_or(10.0),
            color: rp.color.clone().flatten(),
            font: rp.font.clone().filter(|f| !f.is_empty()),
            va: rp.va.clone().flatten(),
        });
    }

    /// One paragraph -> blocks pushed on `list`.
    fn paragraph(&mut self, p: &Node, rels: &Rels, list: &mut Vec<Block>, depth: usize) -> Result<(), DocxError> {
        let ppr = p.kid("pPr");
        let direct = para_props(ppr);
        let holder = ppr.unwrap_or(p);
        let style_id =
            truthy(holder.kid("pStyle").and_then(|k| k.attr("val"))).map(str::to_string).or_else(|| self.styles.def_para.clone());
        let st = self.styles.chain(style_id.as_deref());
        let num_id = direct.num_id.clone().or_else(|| st.p.num_id.clone());
        let ilvl = direct.ilvl.or(st.p.ilvl).unwrap_or(0);
        let lst = match &num_id {
            Some(id) => self.counter.label(&self.numbering, id, ilvl),
            None => None,
        };
        let mut pp = self.styles.def_p.clone();
        pp.over(&st.p);
        if let Some((_, lp)) = &lst {
            pp.over(lp);
        }
        pp.over(&direct);
        let heading = match heading_of(&st.name) {
            Some(h) => h,
            None => pp.outline.filter(|o| *o != 0.0).unwrap_or(0.0),
        };
        let mut base = self.styles.def_r.clone();
        base.over(&st.r);
        let mut mark = base.clone();
        mark.over(&run_props(holder.kid("rPr"), &self.theme));
        let mut runs: Vec<Run> = Vec::new();
        let mut segments: Vec<Seg> = Vec::new();
        let mut items = Vec::new();
        flat(p, 0, &mut items);
        self.note_deleted(&items);
        for it in &items {
            let Item::N(c) = it else { continue };
            if c.name == "r" {
                let rpr = c.kid("rPr");
                let cs = rpr.and_then(|r| r.kid("rStyle")).and_then(|k| k.attr("val")).filter(|s| !s.is_empty());
                let mut rp = base.clone();
                if let Some(cs) = cs {
                    rp.over(&self.styles.chain(Some(cs)).r);
                }
                rp.over(&run_props(rpr, &self.theme));
                let mut xs = Vec::new();
                flat(c, 1, &mut xs);
                self.note_deleted(&xs);
                for xi in &xs {
                    let Item::N(x) = xi else { continue };
                    match x.name.as_str() {
                        "t" => {
                            let t = collapse_breaks(&x.text);
                            self.add(&mut runs, &t, &rp);
                        }
                        "tab" => self.add(&mut runs, "\t", &rp),
                        "br" | "cr" => {
                            if matches!(x.attr("type"), Some("page" | "column")) {
                                if !runs.is_empty() {
                                    segments.push(Seg::Runs(std::mem::take(&mut runs)));
                                }
                                segments.push(Seg::B(Block::PageBreak));
                            } else {
                                self.add(&mut runs, "\n", &rp);
                            }
                        }
                        "noBreakHyphen" => self.add(&mut runs, "-", &rp),
                        "sym" => {
                            let code = parse_int_radix16(x.attr("char").unwrap_or("undefined"));
                            let t = if code >= 61440.0 {
                                "\u{2022}".to_string()
                            } else if code > 31.0 {
                                char::from_u32(code as u32).unwrap_or('\u{fffd}').to_string()
                            } else {
                                String::new()
                            };
                            self.add(&mut runs, &t, &rp);
                        }
                        "footnoteReference" | "endnoteReference" => {
                            self.note_refs.push((x.name.starts_with('f'), x.attr("id").map(str::to_string)));
                            let mut r2 = rp.clone();
                            r2.va = Some(Some("super".into()));
                            let label = self.note_refs.len().to_string();
                            self.add(&mut runs, &label, &r2);
                        }
                        "commentReference" => self.counts.comments += 1,
                        "object" => self.counts.objects += 1,
                        "drawing" | "pict" => {
                            let mut pics = Vec::new();
                            self.drawing(x, rels, &mut pics, depth)?;
                            if !pics.is_empty() {
                                if !runs.is_empty() {
                                    segments.push(Seg::Runs(std::mem::take(&mut runs)));
                                }
                                segments.extend(pics.into_iter().map(Seg::B));
                            }
                        }
                        _ => {}
                    }
                }
            } else if c.name == "oMath" || c.name == "oMathPara" {
                self.counts.equations += 1;
            }
        }
        if !runs.is_empty() {
            segments.push(Seg::Runs(std::mem::take(&mut runs)));
        }
        if pp.page_break == Some(true) && !list.is_empty() {
            self.push(list, Block::PageBreak);
        }
        if pp.justified == Some(true) {
            self.counts.justified += 1;
        }
        let mark_size = mark.size.filter(|s| *s != 0.0).unwrap_or(10.0);
        let make = |runs: Vec<Run>, size: Option<f64>, list: Option<ListLabel>, first: Option<f64>| Para {
            runs,
            align: pp.align.clone().filter(|a| !a.is_empty()).unwrap_or_else(|| "left".into()),
            left: pp.left.filter(|v| *v != 0.0).unwrap_or(0.0),
            first: first.unwrap_or_else(|| pp.first.filter(|v| *v != 0.0).unwrap_or(0.0)),
            heading,
            list,
            before: pp.before.filter(|v| *v != 0.0).unwrap_or(0.0),
            after: pp.after.filter(|v| *v != 0.0).unwrap_or(0.0),
            size,
        };
        let lab = || lst.as_ref().map(|(label, _)| ListLabel { level: ilvl, label: label.clone() });
        if segments.is_empty() && lst.is_none() {
            let para = make(Vec::new(), Some(mark_size), lab(), None);
            self.push(list, Block::Para(para));
        }
        let has_runs = segments.iter().any(|s| matches!(s, Seg::Runs(_)));
        let mut first = true;
        for s in segments {
            match s {
                Seg::Runs(r) => {
                    self.counts.paragraphs += 1;
                    let para = if first { make(r, None, lab(), None) } else { make(r, None, None, Some(0.0)) };
                    self.push(list, Block::Para(para));
                    first = false;
                }
                Seg::B(b) => self.push(list, b),
            }
        }
        if lst.is_some() && !has_runs {
            let para = make(Vec::new(), Some(mark_size), lab(), None);
            self.push(list, Block::Para(para));
        }
        let sect = ppr.and_then(|p| p.kid("sectPr"));
        if let Some(sect) = sect
            && sect.kid("type").and_then(|t| t.attr("val")) != Some("continuous")
        {
            self.push(list, Block::PageBreak);
        }
        Ok(())
    }

    fn table(&mut self, tbl: &Node, rels: &Rels, list: &mut Vec<Block>, depth: usize) -> Result<(), DocxError> {
        let grid: Vec<f64> =
            tbl.kid("tblGrid").map(|g| g.kids("gridCol")).unwrap_or_default().iter().map(|g| num(g.attr("w"), 0.0) * TWIP).collect();
        let mut rows: Vec<Vec<Option<Cell>>> = Vec::new();
        let mut row_pics: Vec<Vec<Block>> = Vec::new();
        let mut vstart: Vec<Option<usize>> = vec![None; LIM_COLS + 1];
        let mut merges: Vec<[usize; 4]> = Vec::new();
        let mut ncols = grid.len().min(LIM_COLS);
        let mut header = false;
        let mut items = Vec::new();
        flat(tbl, 0, &mut items);
        self.note_deleted(&items);
        for it in &items {
            let Item::N(tr) = it else { continue };
            if tr.name != "tr" {
                continue;
            }
            if rows.len() >= LIM_ROWS {
                self.counts.cut += 1;
                break;
            }
            let r = rows.len();
            let mut row: Vec<Option<Cell>> = Vec::new();
            let mut pics: Vec<Block> = Vec::new();
            let trpr = tr.kid("trPr");
            if r == 0
                && let Some(t) = trpr
                && let Some(h) = t.kid("tblHeader")
            {
                header = on(Some(h));
            }
            let mut c = match trpr {
                Some(t) => to_i32(num(t.kid("gridBefore").and_then(|k| k.attr("val")), 0.0)).max(0) as usize,
                None => 0,
            };
            let mut citems = Vec::new();
            flat(tr, 0, &mut citems);
            self.note_deleted(&citems);
            for ci in &citems {
                let Item::N(tc) = ci else { continue };
                if tc.name != "tc" {
                    continue;
                }
                if c >= LIM_COLS {
                    self.counts.cut += 1;
                    break;
                }
                let tcpr = tc.kid("tcPr");
                let span_raw = to_i32(num(tcpr.and_then(|t| t.kid("gridSpan")).and_then(|k| k.attr("val")), 1.0));
                let span = span_raw.min((LIM_COLS - c) as i64).max(1) as usize;
                let vm = tcpr.and_then(|t| t.kid("vMerge"));
                let hm = tcpr.and_then(|t| t.kid("hMerge"));
                if vm.is_some_and(|v| v.attr("val") != Some("restart")) && vstart.get(c).copied().flatten().is_some() {
                    if let Some(m) = vstart.get(c).copied().flatten().and_then(|k| merges.get_mut(k)) {
                        m[2] = r;
                    }
                } else if hm.is_some_and(|h| h.attr("val") != Some("restart")) && c > 0 {
                    match merges.iter_mut().find(|m| m[0] == r && m[3] == c - 1) {
                        Some(prev) => prev[3] = c + span - 1,
                        None => merges.push([r, c - 1, r, c + span - 1]),
                    }
                } else {
                    let content = self.blocks_of(tc, rels, depth + 1)?;
                    let mut paras: Vec<Para> = Vec::new();
                    for b in content {
                        match b {
                            Block::Para(p) => paras.push(p),
                            Block::Table(t) => {
                                self.counts.nested += 1;
                                for x in t.rows.into_iter().flatten().flatten() {
                                    paras.extend(x.paras);
                                }
                            }
                            Block::Picture(p) => pics.push(Block::Picture(p)),
                            Block::PageBreak => {}
                        }
                    }
                    let fill = hex(tcpr.and_then(|t| t.kid("shd")).and_then(|s| s.attr("fill")));
                    let align = paras.iter().find(|x| !x.runs.is_empty()).map_or_else(|| "left".to_string(), |x| x.align.clone());
                    while row.len() <= c {
                        row.push(None);
                    }
                    if let Some(slot) = row.get_mut(c) {
                        *slot = Some(Cell { paras, align, fill });
                    }
                    if vm.is_some() {
                        if let Some(v) = vstart.get_mut(c) {
                            *v = Some(merges.len());
                        }
                        merges.push([r, c, r, c + span - 1]);
                    } else {
                        if let Some(v) = vstart.get_mut(c) {
                            *v = None;
                        }
                        if span > 1 {
                            merges.push([r, c, r, c + span - 1]);
                        }
                    }
                }
                c += span;
            }
            ncols = ncols.max(c);
            rows.push(row);
            row_pics.push(pics);
        }
        if rows.is_empty() || ncols == 0 {
            return Ok(());
        }
        let known: Vec<f64> = grid.iter().copied().filter(|w| *w > 0.0).collect();
        let avg = if known.is_empty() { 25.0 } else { known.iter().sum::<f64>() / known.len() as f64 };
        let cols: Vec<f64> = (0..ncols).map(|i| grid.get(i).copied().filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(avg)).collect();
        let out: Vec<Vec<Option<Cell>>> =
            rows.into_iter().map(|mut row| (0..ncols).map(|i| row.get_mut(i).and_then(Option::take)).collect()).collect();
        self.counts.tables += 1;
        let merges: Vec<[usize; 4]> = merges.into_iter().filter(|m| m[2] > m[0] || m[3] > m[1]).collect();
        self.push(list, Block::Table(Table { cols, rows: out, merges, header }));
        for pics in row_pics {
            for pic in pics {
                self.push(list, pic);
            }
        }
        Ok(())
    }

    fn blocks_of(&mut self, node: &Node, rels: &Rels, depth: usize) -> Result<Vec<Block>, DocxError> {
        let mut list = Vec::new();
        if depth > 8 {
            return Ok(list);
        }
        let mut items = Vec::new();
        flat(node, 0, &mut items);
        for it in &items {
            let n = match it {
                Item::Deleted => {
                    self.counts.deleted += 1;
                    continue;
                }
                Item::N(n) => n,
            };
            if self.nblocks > LIM_BLOCKS {
                break;
            }
            match n.name.as_str() {
                "p" => self.paragraph(n, rels, &mut list, depth)?,
                "tbl" => self.table(n, rels, &mut list, depth)?,
                "oMathPara" | "oMath" => self.counts.equations += 1,
                _ => {}
            }
        }
        Ok(list)
    }
}
fn collapse_breaks(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_br = false;
    for c in s.chars() {
        if c == '\r' || c == '\n' {
            if !in_br {
                out.push(' ');
            }
            in_br = true;
        } else {
            in_br = false;
            out.push(c);
        }
    }
    out
}
// /^heading ([1-9])$/i
fn heading_of(name: &str) -> Option<f64> {
    let l = name.to_lowercase();
    let d = l.strip_prefix("heading ")?;
    let mut cs = d.chars();
    let c = cs.next()?;
    (cs.next().is_none() && ('1'..='9').contains(&c)).then(|| f64::from(c.to_digit(10).unwrap_or(0)))
}

fn fill_pictures(blocks: &mut [Block], media: &HashMap<String, Option<Vec<u8>>>) {
    for b in blocks {
        if let Block::Picture(p) = b {
            p.bytes = media.get(&p.part).cloned().flatten();
        }
    }
}

/// `readDocx(bytes)`
pub fn read_docx(b: &[u8]) -> Result<Docx, DocxError> {
    if b.len() > MAX_FILE {
        return Err(DocxError("big"));
    }
    if is_cfb(b) {
        return Err(DocxError("password"));
    }
    if !looks_zip(b) {
        return Err(DocxError("not_docx"));
    }
    let entries = unzip(b).map_err(|_| DocxError("damaged"))?;
    let mut zip: HashMap<String, Vec<u8>> = HashMap::new();
    for e in entries {
        zip.insert(e.name, e.data);
    }
    if !zip.contains_key("word/document.xml") {
        return Err(DocxError("not_docx"));
    }
    let doc_xml = xml_of(&zip, "word/document.xml")?;
    let body = doc_xml.as_ref().and_then(|d| d.kid("body")).ok_or(DocxError("damaged"))?;
    let theme_xml = xml_of(&zip, "word/theme/theme1.xml")?;
    let mut theme = Theme::default();
    if let Some(t) = &theme_xml {
        let fs = t.kid("themeElements").unwrap_or(t).kid("fontScheme");
        let face = |k: &str| {
            fs.and_then(|f| f.kid(&format!("{k}Font")).unwrap_or(f).kid("latin")).and_then(|l| l.attr("typeface")).map(str::to_string)
        };
        theme.major = face("major");
        theme.minor = face("minor");
    }
    let styles_xml = xml_of(&zip, "word/styles.xml")?;
    let styles = read_styles(styles_xml.as_ref(), &theme);
    let numbering_xml = xml_of(&zip, "word/numbering.xml")?;
    let numbering = read_numbering(numbering_xml.as_ref());
    let mut cx = Ctx {
        zip: &zip,
        theme,
        styles,
        numbering,
        counter: Counter::default(),
        counts: Counts::default(),
        chars: 0,
        nblocks: 0,
        wanted: 0,
        textboxes: Vec::new(),
        note_refs: Vec::new(),
    };
    let doc_rels = rels_of(&zip, "word/document.xml")?;
    let mut blocks = cx.blocks_of(body, &doc_rels, 0)?;

    // headers and footers: every section's, each part once
    let mut headers: Vec<Block> = Vec::new();
    let mut footers: Vec<Block> = Vec::new();
    let mut sects: Vec<&Node> = Vec::new();
    for c in &body.children {
        if c.name == "sectPr" {
            sects.push(c);
        } else if c.name == "p"
            && let Some(s) = c.kid("pPr").unwrap_or(c).kid("sectPr")
        {
            sects.push(s);
        }
    }
    let mut seen_parts: HashSet<String> = HashSet::new();
    for s in &sects {
        for r in &s.children {
            if r.name != "headerReference" && r.name != "footerReference" {
                continue;
            }
            let Some(rel) = doc_rels.get(&r.attr("id").map(str::to_string)).filter(|x| !x.external) else { continue };
            let name = part_name(&rel.target);
            if !seen_parts.insert(name.clone()) {
                continue;
            }
            let Some(x) = xml_of(&zip, &name)? else { continue };
            let prels = rels_of(&zip, &name)?;
            let got = cx.blocks_of(&x, &prels, 0)?;
            if !got.iter().any(|b| !matches!(b, Block::Para(p) if p.runs.is_empty())) {
                continue;
            }
            let head = r.name == "headerReference";
            if head {
                headers.extend(got);
                cx.counts.headers += 1;
            } else {
                footers.extend(got);
                cx.counts.footers += 1;
            }
        }
    }

    // footnotes and endnotes, in the order the text refers to them
    let mut footnotes: Vec<Block> = Vec::new();
    let mut note_parts: HashMap<bool, Option<(Node, Rels)>> = HashMap::new();
    let mut i = 0;
    while i < cx.note_refs.len() && i < 2000 {
        let (is_foot, id) = cx.note_refs.get(i).cloned().unwrap_or((true, None));
        if let std::collections::hash_map::Entry::Vacant(v) = note_parts.entry(is_foot) {
            let nm = format!("word/{}.xml", if is_foot { "footnotes" } else { "endnotes" });
            let x = xml_of(&zip, &nm)?;
            let rels = rels_of(&zip, &nm)?;
            v.insert(x.map(|x| (x, rels)));
        }
        if let Some(Some((x, prels))) = note_parts.get(&is_foot)
            && let Some(note) = x.children.iter().find(|n| n.attr("id").map(str::to_string) == id && truthy(n.attr("type")).is_none())
        {
            let mut got = cx.blocks_of(note, prels, 0)?;
            if let Some(Block::Para(p)) = got.iter_mut().find(|b| matches!(b, Block::Para(p) if !p.runs.is_empty())) {
                p.list = Some(ListLabel { level: 0, label: format!("{}.", i + 1) });
            }
            footnotes.extend(got);
            cx.counts.footnotes += 1;
        }
        i += 1;
    }

    // the picture bytes (read last: each part once)
    let mut media: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    let mut parts: Vec<String> = Vec::new();
    for list in [&blocks, &headers, &footers, &footnotes, &cx.textboxes] {
        for b in list {
            if let Block::Picture(p) = b {
                parts.push(p.part.clone());
            }
        }
    }
    for p in parts {
        media.entry(p.clone()).or_insert_with(|| entry_bytes(&zip, &p).ok().flatten().cloned());
    }
    let mut textboxes = std::mem::take(&mut cx.textboxes);
    fill_pictures(&mut blocks, &media);
    fill_pictures(&mut headers, &media);
    fill_pictures(&mut footers, &media);
    fill_pictures(&mut footnotes, &media);
    fill_pictures(&mut textboxes, &media);

    // the size of most of the text is the body size; its font the document's font
    let mut sizes: Vec<(f64, usize)> = Vec::new();
    let mut fonts: Vec<(String, usize)> = Vec::new();
    let mut tally = |r: &Run| {
        let n = r.text.encode_utf16().count();
        match sizes.iter_mut().find(|s| s.0 == r.size) {
            Some(s) => s.1 += n,
            None => sizes.push((r.size, n)),
        }
        if let Some(f) = &r.font {
            match fonts.iter_mut().find(|s| s.0 == *f) {
                Some(s) => s.1 += n,
                None => fonts.push((f.clone(), n)),
            }
        }
    };
    for b in &blocks {
        match b {
            Block::Para(p) => p.runs.iter().for_each(&mut tally),
            Block::Table(t) => {
                t.rows.iter().flatten().flatten().for_each(|c| c.paras.iter().for_each(|p| p.runs.iter().for_each(&mut tally)))
            }
            _ => {}
        }
    }
    sizes.sort_by_key(|s| core::cmp::Reverse(s.1));
    fonts.sort_by_key(|s| core::cmp::Reverse(s.1));
    let body_pt = sizes.first().map_or_else(|| cx.styles.def_r.size.filter(|s| *s != 0.0).unwrap_or(10.0), |s| s.0);
    let font = fonts.first().map(|f| f.0.clone()).or_else(|| cx.styles.def_r.font.clone().filter(|f| !f.is_empty()));

    let sect = body.kid("sectPr").or(sects.last().copied());
    let pg = sect.and_then(|s| s.kid("pgSz"));
    let mar = sect.and_then(|s| s.kid("pgMar"));
    let mut text_width_mm = match pg {
        Some(pg) => {
            (num(pg.attr("w"), 0.0)
                - num(mar.and_then(|m| m.attr("left").or(m.attr("start"))), 0.0)
                - num(mar.and_then(|m| m.attr("right").or(m.attr("end"))), 0.0))
                * TWIP
        }
        None => 0.0,
    };
    if !(text_width_mm > 10.0 && text_width_mm < 5000.0) {
        text_width_mm = 165.0;
    }
    // the text's own (cells, headers and notes are counted by their kind)
    cx.counts.paragraphs = blocks.iter().filter(|b| matches!(b, Block::Para(p) if !p.runs.is_empty())).count();
    Ok(Docx { blocks, headers, footers, footnotes, textboxes, counts: cx.counts, body_pt, font, text_width_mm })
}
