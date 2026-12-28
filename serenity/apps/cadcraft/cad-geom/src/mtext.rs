//! mtext.js (0.17.0): multi-line text with its inline format codes kept. A text object read from a file that has real formatting
//! also keeps `mt`, the MTEXT string as the file had it, while `s` stays the plain text. `mt` is trusted only while it still says
//! what `s` says ([`rich_of`]).
//!
//!   [`tokenize`], [`plain_of`], [`has_formatting`], [`parse`] (-> [`Rich`]), [`rich_of`], [`hunks`], [`edit_plain`],
//!   [`height_factor`], [`with_plain`].
//!
//! Positions in [`hunks`] and [`edit_plain`] are UTF-16 code units, as in the JS. Differences: a `\M+` multi-byte escape stays as
//! written in the plain text (the DBCS tables are not in this crate); a `\U+` escape that is half of a UTF-16 pair is joined with
//! its other half when adjacent, a lone half is U+FFFD (no UTF-8 string can hold it). The per-object parse cache (a WeakMap) is
//! not kept: [`rich_of`] parses each time.

use crate::ix::{at, put, sl};
use std::rc::Rc;

/// `\c` / `\C` colour: an AutoCAD colour index or `#rrggbb`.
#[derive(Clone, Debug, PartialEq)]
pub enum MColor {
    Aci(i64),
    Rgb(String),
}
/// `\H`: `rel` a multiple of the text's height, `abs` drawing units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HSize {
    Rel(f64),
    Abs(f64),
}
/// A run's style (the JS `st` object).
#[derive(Clone, Debug, PartialEq)]
pub struct MStyle {
    pub color: Option<MColor>,
    pub b: bool,
    pub i: bool,
    pub u: bool,
    pub o: bool,
    pub k: bool,
    pub h: Option<HSize>,
    pub w: Option<f64>,
    pub obl: Option<f64>,
    pub tr: Option<f64>,
    pub font: Option<String>,
    /// `\F` names a shape font's file (set), `\f` a typeface
    pub shx: bool,
    pub pi: f64,
    pub pl: f64,
    pub pq: Option<String>,
    pub px: bool,
    pub pt: Option<Rc<Vec<f64>>>,
}
impl Default for MStyle {
    fn default() -> Self {
        MStyle {
            color: None,
            b: false,
            i: false,
            u: false,
            o: false,
            k: false,
            h: None,
            w: None,
            obl: None,
            tr: None,
            font: None,
            shx: false,
            pi: 0.0,
            pl: 0.0,
            pq: None,
            px: false,
            pt: None,
        }
    }
}
impl MStyle {
    /// The paragraph part the layout code of `text_para` reads.
    pub fn para(&self) -> crate::text_para::ParaStyle {
        crate::text_para::ParaStyle {
            px: self.px,
            pt: self.pt.as_ref().map(|v| v.as_ref().clone()),
            pi: self.pi,
            pl: self.pl,
            pq: self.pq.clone().unwrap_or_default(),
            tr: self.tr.unwrap_or(0.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokKind {
    Text,
    Tab,
    Para,
    Esc,
    Code,
    Stack,
    Open,
    Close,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokKind,
    pub src: String,
    pub plain: String,
    pub num: String,
    pub den: String,
    pub sep: String,
}
fn tok(kind: TokKind, src: &str, plain: &str) -> Token {
    Token { kind, src: src.to_string(), plain: plain.to_string(), num: String::new(), den: String::new(), sep: String::new() }
}

/// A stacked fraction's parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub num: String,
    pub den: String,
    pub sep: String,
}
/// One piece of the plain text with its style.
#[derive(Clone, Debug)]
pub struct MSeg {
    pub text: String,
    pub st: Rc<MStyle>,
    pub para: bool,
    pub tab: bool,
    pub stack: Option<Stack>,
}
impl PartialEq for MSeg {
    fn eq(&self, o: &Self) -> bool {
        self.text == o.text && *self.st == *o.st && self.para == o.para && self.tab == o.tab && self.stack == o.stack
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rich {
    pub segs: Vec<MSeg>,
    pub plain: String,
}
impl Rich {
    /// The segments as `text_para` reads them.
    pub fn para_segs(&self) -> Vec<crate::text_para::Seg> {
        self.segs.iter().map(|g| crate::text_para::Seg { text: g.text.clone(), st: Some(g.st.para()) }).collect()
    }
}

// ---- JS number parsing ----
/// `parseFloat(s)`.
pub fn parse_float(st: &str) -> f64 {
    let t = cc_cad::js::trim_start(st);
    let b = t.as_bytes();
    let mut i = 0usize;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    if t.get(i..).is_some_and(|r| r.starts_with("Infinity")) {
        return if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let mut digits = 0usize;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits += 1;
    }
    if b.get(i) == Some(&b'.') {
        let mut j = i + 1;
        let mut fd = 0usize;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
            fd += 1;
        }
        if digits > 0 || fd > 0 {
            i = j;
            digits += fd;
        }
    }
    if digits == 0 {
        return f64::NAN;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let es = j;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        if j > es {
            i = j;
        }
    }
    cc_cad::js::str_to_number(t.get(..i).unwrap_or(""))
}
/// `parseInt(s, 10)`.
pub fn parse_int(st: &str) -> f64 {
    let t = cc_cad::js::trim_start(st);
    let b = t.as_bytes();
    let mut i = 0usize;
    let neg = b.first() == Some(&b'-');
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let mut v = 0.0f64;
    let mut any = false;
    while let Some(c) = b.get(i).filter(|c| c.is_ascii_digit()) {
        v = v * 10.0 + f64::from(c.wrapping_sub(b'0'));
        any = true;
        i += 1;
    }
    if !any {
        return f64::NAN;
    }
    if neg { -v } else { v }
}

/// dxf-decode.js `unescapeText(s)`: `\U+XXXX` -> the character (see the module note on `\M+`).
pub fn unescape_text(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let cs: Vec<char> = s.chars().collect();
    let mut units: Vec<u16> = Vec::new();
    let mut i = 0;
    let hex4 = |at: usize| -> Option<u16> {
        let h: String = cs.get(at..at + 4)?.iter().collect();
        if h.chars().all(|c| c.is_ascii_hexdigit()) { u16::from_str_radix(&h, 16).ok() } else { None }
    };
    while i < cs.len() {
        if cs.get(i) == Some(&'\\')
            && cs.get(i + 1) == Some(&'U')
            && cs.get(i + 2) == Some(&'+')
            && let Some(u) = hex4(i + 3)
        {
            units.push(u);
            i += 7;
            continue;
        }
        if let Some(c) = cs.get(i) {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
        }
        i += 1;
    }
    String::from_utf16_lossy(&units)
}

fn is_hex(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_ascii_hexdigit())
}

/// Raw MTEXT string -> tokens.
pub fn tokenize(raw: &str) -> Vec<Token> {
    let s: Vec<char> = raw.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0usize;
    let mut buf = String::new();
    fn flush(buf: &mut String, out: &mut Vec<Token>) {
        // a tab (or ^I) is a token of its own
        let mut rest = buf.as_str();
        let mut parts: Vec<(String, bool)> = Vec::new();
        loop {
            let a = rest.find("^I");
            let b = rest.find('\t');
            let (pos, len) = match (a, b) {
                (Some(x), Some(y)) if y < x => (y, 1),
                (Some(x), _) => (x, 2),
                (None, Some(y)) => (y, 1),
                (None, None) => break,
            };
            parts.push((rest.get(..pos).unwrap_or("").to_string(), false));
            parts.push((rest.get(pos..pos + len).unwrap_or("").to_string(), true));
            rest = rest.get(pos + len..).unwrap_or("");
        }
        parts.push((rest.to_string(), false));
        for (p, is_tab) in parts {
            if p.is_empty() {
                continue;
            }
            if is_tab {
                out.push(tok(TokKind::Tab, &p, " "));
            } else {
                out.push(tok(TokKind::Text, &p, &unescape_text(&p)));
            }
        }
        buf.clear();
    }
    while i < s.len() {
        let c = at(&s, i);
        if c == '{' {
            flush(&mut buf, &mut out);
            out.push(tok(TokKind::Open, "{", ""));
            i += 1;
            continue;
        }
        if c == '}' {
            flush(&mut buf, &mut out);
            out.push(tok(TokKind::Close, "}", ""));
            i += 1;
            continue;
        }
        if c != '\\' || i + 1 >= s.len() {
            buf.push(c);
            i += 1;
            continue;
        }
        let n = at(&s, i + 1);
        let rest = s.get(i..).unwrap_or(&[]);
        if n == 'P' {
            flush(&mut buf, &mut out);
            out.push(tok(TokKind::Para, "\\P", "\n"));
            i += 2;
            continue;
        }
        if n == '\\' || n == '{' || n == '}' {
            flush(&mut buf, &mut out);
            let src = format!("\\{n}");
            out.push(tok(TokKind::Esc, &src, &n.to_string()));
            i += 2;
            continue;
        }
        if n == '~' {
            flush(&mut buf, &mut out);
            out.push(tok(TokKind::Esc, "\\~", " "));
            i += 2;
            continue;
        }
        if n == 'U' && rest.get(2) == Some(&'+') && (3..7).all(|k| is_hex(rest.get(k))) {
            flush(&mut buf, &mut out);
            let src: String = sl(rest, 0, 7).iter().collect();
            let plain = unescape_text(&src);
            out.push(tok(TokKind::Esc, &src, &plain));
            i += 7;
            continue;
        }
        if n == 'M' && rest.get(2) == Some(&'+') && (3..8).all(|k| is_hex(rest.get(k))) {
            flush(&mut buf, &mut out);
            let src: String = sl(rest, 0, 8).iter().collect();
            out.push(tok(TokKind::Esc, &src, &src));
            i += 8;
            continue;
        }
        if n == 'S' {
            // /^\\S([^;^/#]*)([\^/#])([^;]*);/
            let mut k = 2;
            while k < rest.len() && !matches!(at(rest, k), ';' | '^' | '/' | '#') {
                k += 1;
            }
            if let Some(&sep) = rest.get(k).filter(|c| matches!(c, '^' | '/' | '#')) {
                let mut d = k + 1;
                while d < rest.len() && at(rest, d) != ';' {
                    d += 1;
                }
                if rest.get(d) == Some(&';') {
                    flush(&mut buf, &mut out);
                    let num: String = sl(rest, 2, k).iter().collect();
                    let den: String = sl(rest, k + 1, d).iter().collect();
                    let src: String = sl(rest, 0, d + 1).iter().collect();
                    out.push(Token { kind: TokKind::Stack, src, plain: format!("{num}/{den}"), num, den, sep: sep.to_string() });
                    i += d + 1;
                    continue;
                }
            }
        }
        if "fFcCHhQqTtWwAapN".contains(n)
            && let Some(off) = rest.iter().skip(2).position(|c| *c == ';')
        {
            flush(&mut buf, &mut out);
            let src: String = sl(rest, 0, off + 3).iter().collect();
            out.push(tok(TokKind::Code, &src, ""));
            i += off + 3;
            continue;
        }
        if "LlOoKkX".contains(n) {
            flush(&mut buf, &mut out);
            out.push(tok(TokKind::Code, &format!("\\{n}"), ""));
            i += 2;
            continue;
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut buf, &mut out);
    out
}

fn plain_join(toks: &[Token]) -> String {
    toks.iter().map(|t| t.plain.as_str()).collect()
}
/// The plain text, exactly (no trim).
pub fn plain_of(raw: &str) -> String {
    plain_join(&tokenize(raw))
}
/// A leading `\Q<angle>;` is the oblique field, not formatting.
fn strip_lead_q(s: &str) -> &str {
    let b = s.as_bytes();
    if b.starts_with(b"\\Q") {
        let mut i = 2;
        while b.get(i).is_some_and(|c| *c == b'-' || *c == b'.' || c.is_ascii_digit()) {
            i += 1;
        }
        if i > 2 && b.get(i) == Some(&b';') {
            return s.get(i + 1..).unwrap_or("");
        }
    }
    s
}
/// Any code or stack besides a leading `\Q` and `\P`.
pub fn has_formatting(raw: &str) -> bool {
    tokenize(strip_lead_q(raw)).iter().any(|t| matches!(t.kind, TokKind::Code | TokKind::Stack | TokKind::Tab))
}

fn num_ok(n: f64) -> bool {
    n.is_finite()
}
fn digits_dot(s: &str) -> bool {
    // /-?[\d.]+/ whole
    let t = s.strip_prefix('-').unwrap_or(s);
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.')
}
fn apply_code(st: &MStyle, src: &str) -> MStyle {
    let cs: Vec<char> = src.chars().collect();
    let k = cs.get(1).copied().unwrap_or(' ');
    let v: String = cs.get(2..cs.len().saturating_sub(1)).map(|x| x.iter().collect()).unwrap_or_default();
    let mut next = st.clone();
    match k {
        'C' => {
            let n = parse_int(&v);
            next.color = if (0.0..256.0).contains(&n) { Some(MColor::Aci(n as i64)) } else { None };
        }
        'c' => {
            let n = parse_int(&v);
            if num_ok(n) && (0.0..=16_777_215.0).contains(&n) {
                let n = n as u32;
                let (r, g, b) = (n & 255, (n >> 8) & 255, (n >> 16) & 255);
                next.color = Some(MColor::Rgb(format!("#{r:02x}{g:02x}{b:02x}")));
            }
        }
        'F' | 'f' => {
            let parts: Vec<&str> = v.split('|').collect();
            let f = parts.first().copied().unwrap_or("");
            next.font = if f.is_empty() { None } else { Some(f.to_string()) };
            next.shx = k == 'F' && next.font.is_some();
            for p in parts.iter().skip(1) {
                match *p {
                    "b1" => next.b = true,
                    "b0" => next.b = false,
                    "i1" => next.i = true,
                    "i0" => next.i = false,
                    _ => {}
                }
            }
        }
        'H' | 'h' => {
            let x = v.ends_with('x') || v.ends_with('X');
            let n = parse_float(&v);
            next.h = if !(n.is_finite() && n > 0.0) {
                None
            } else if !x {
                Some(HSize::Abs(n))
            } else {
                match st.h {
                    Some(HSize::Abs(a)) if a != 0.0 => Some(HSize::Abs(a * n)),
                    Some(HSize::Rel(r)) => Some(HSize::Rel(r * n)),
                    _ => Some(HSize::Rel(n)),
                }
            };
        }
        'p' => {
            if v.starts_with('x') {
                next.px = true;
            }
            let body = v.strip_prefix('x').unwrap_or(&v);
            let mut cur: Option<Vec<f64>> = None;
            let mut active = false;
            for part in body.split(',') {
                let pc: Vec<char> = part.chars().collect();
                let num = |s: &str| digits_dot(s);
                if matches!(pc.first(), Some('i' | 'l')) && pc.len() > 1 && num(&part[1..]) {
                    let x = parse_float(&part[1..]);
                    let x = if x.is_nan() || x == 0.0 { 0.0 } else { x };
                    if at(&pc, 0) == 'i' {
                        next.pi = x;
                    } else {
                        next.pl = x;
                    }
                }
                if pc.len() == 2 && at(&pc, 0) == 'q' && "lcrjd".contains(at(&pc, 1)) {
                    next.pq = Some(
                        match at(&pc, 1) {
                            'c' => "center",
                            'r' => "right",
                            _ => "left",
                        }
                        .to_string(),
                    );
                }
                // /^t[a-z]?(-?[\d.]+)$/
                let tv = if pc.first() == Some(&'t') {
                    let r1 = &part[1..];
                    if num(r1) {
                        Some(r1)
                    } else if r1.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && num(&r1[1..]) {
                        Some(&r1[1..])
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(t) = tv {
                    cur = Some(vec![parse_float(t)]);
                    active = true;
                } else if active && num(part) {
                    if let Some(c) = cur.as_mut() {
                        c.push(parse_float(part));
                    }
                } else {
                    active = false;
                }
            }
            if let Some(c) = cur {
                let mut f: Vec<f64> = c.into_iter().filter(|n| n.is_finite() && *n > 0.0).collect();
                f.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
                next.pt = Some(Rc::new(f));
            }
        }
        'W' | 'w' => {
            let n = parse_float(&v);
            next.w = if n.is_finite() && n > 0.0 { Some(n) } else { None };
        }
        'Q' | 'q' => {
            let n = parse_float(&v);
            next.obl = if n.is_finite() { Some(n) } else { None };
        }
        'T' | 't' => {
            let n = parse_float(&v);
            next.tr = if n.is_finite() && n > 0.0 { Some(n) } else { None };
        }
        _ => {}
    }
    next
}

/// Parse into styled segments. A style is shared (the same `Rc`) by consecutive segments in the same state.
pub fn parse(raw: &str) -> Rich {
    let toks = tokenize(raw);
    let mut segs: Vec<MSeg> = Vec::new();
    let mut st: Rc<MStyle> = Rc::new(MStyle::default());
    let mut stack: Vec<Rc<MStyle>> = Vec::new();
    for t in &toks {
        match t.kind {
            TokKind::Open => {
                stack.push(st.clone());
                continue;
            }
            TokKind::Close => {
                if let Some(p) = stack.pop() {
                    st = p;
                }
                continue;
            }
            TokKind::Code => {
                if t.src.chars().count() == 2 {
                    let f = t.src.chars().nth(1).unwrap_or(' ');
                    let mut n = (*st).clone();
                    let hit = match f {
                        'L' => {
                            n.u = true;
                            true
                        }
                        'l' => {
                            n.u = false;
                            true
                        }
                        'O' => {
                            n.o = true;
                            true
                        }
                        'o' => {
                            n.o = false;
                            true
                        }
                        'K' => {
                            n.k = true;
                            true
                        }
                        'k' => {
                            n.k = false;
                            true
                        }
                        _ => false,
                    };
                    if hit {
                        st = Rc::new(n);
                    }
                } else {
                    st = Rc::new(apply_code(&st, &t.src));
                }
                continue;
            }
            TokKind::Para => {
                segs.push(MSeg { text: "\n".into(), st: st.clone(), para: true, tab: false, stack: None });
                continue;
            }
            _ => {}
        }
        if t.plain.is_empty() {
            continue;
        }
        if t.kind == TokKind::Tab {
            segs.push(MSeg { text: " ".into(), st: st.clone(), para: false, tab: true, stack: None });
            continue;
        }
        if t.kind == TokKind::Stack {
            segs.push(MSeg {
                text: t.plain.clone(),
                st: st.clone(),
                para: false,
                tab: false,
                stack: Some(Stack { num: t.num.clone(), den: t.den.clone(), sep: t.sep.clone() }),
            });
        } else if let Some(last) = segs.last_mut().filter(|l| !l.para && l.stack.is_none() && !l.tab && Rc::ptr_eq(&l.st, &st)) {
            last.text.push_str(&t.plain);
        } else {
            segs.push(MSeg { text: t.plain.clone(), st: st.clone(), para: false, tab: false, stack: None });
        }
    }
    let plain = segs.iter().map(|g| g.text.as_str()).collect();
    Rich { segs, plain }
}

/// The parse of `mt` while it still matches `s`, else None.
pub fn rich_of(mt: Option<&str>, s: &str) -> Option<Rich> {
    let mt = mt.filter(|m| !m.is_empty())?;
    let p = parse(mt);
    if p.plain == s { Some(p) } else { None }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

/// Where two strings differ, as hunks `(a0, a1, b0, b1)` in UTF-16 units: `a[a0..a1]` became `b[b0..b1]`.
pub fn hunks(a: &[u16], b: &[u16]) -> Vec<[usize; 4]> {
    let mut p = 0;
    let max = a.len().min(b.len());
    while p < max && at(a, p) == at(b, p) {
        p += 1;
    }
    let mut q = 0;
    while q < max - p && at(a, a.len() - 1 - q) == at(b, b.len() - 1 - q) {
        q += 1;
    }
    let (la, lb) = (a.len() - p - q, b.len() - p - q);
    if la == 0 && lb == 0 {
        return Vec::new();
    }
    if la == 0 || lb == 0 || (la as f64) * (lb as f64) > 4e6 {
        return vec![[p, p + la, p, p + lb]];
    }
    let w = lb + 1;
    let mut t = vec![0u32; (la + 1) * w];
    for i in (0..la).rev() {
        for j in (0..lb).rev() {
            let w_ = if at(a, p + i) == at(b, p + j) {
                at(&t, (i + 1) * w + j + 1) + 1
            } else {
                at(&t, (i + 1) * w + j).max(at(&t, i * w + j + 1))
            };
            put(&mut t, i * w + j, w_);
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut open: Option<(usize, usize)> = None;
    while i < la || j < lb {
        if i < la && j < lb && at(a, p + i) == at(b, p + j) {
            if let Some((a0, b0)) = open.take() {
                out.push([a0, p + i, b0, p + j]);
            }
            i += 1;
            j += 1;
            continue;
        }
        if open.is_none() {
            open = Some((p + i, p + j));
        }
        if j < lb && (i >= la || at(&t, i * w + j + 1) >= at(&t, (i + 1) * w + j)) {
            j += 1;
        } else {
            i += 1;
        }
    }
    if let Some((a0, b0)) = open.take() {
        out.push([a0, p + i, b0, p + j]);
    }
    out
}

fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn from16(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

/// The MTEXT string after the plain text changed from `old_plain` to `new_plain`. None when `raw` is not what `old_plain` says.
pub fn edit_plain(raw: &str, old_plain: &str, new_plain: &str) -> Option<String> {
    let mut toks = tokenize(raw);
    if plain_join(&toks) != old_plain {
        return None;
    }
    if old_plain == new_plain {
        return Some(raw.to_string());
    }
    let (oa, nb) = (u16s(old_plain), u16s(new_plain));
    for h in hunks(&oa, &nb).iter().rev() {
        toks = apply_hunk(toks, at(h, 0), at(h, 1), &from16(sl(&nb, at(h, 2), at(h, 3))));
    }
    Some(toks.iter().map(|t| t.src.as_str()).collect())
}
fn escape_new(text: &str) -> String {
    text.split('\n').map(esc).collect::<Vec<_>>().join("\\P")
}
fn apply_hunk(toks: Vec<Token>, del0: usize, del1: usize, ins: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut at = 0usize;
    let mut inserted = ins.is_empty();
    let new_tok = |t: &str| tok(TokKind::Text, &escape_new(t), t);
    for t in toks {
        let plen = u16s(&t.plain).len();
        let (a, b) = (at, at + plen);
        at = b;
        if plen == 0 {
            out.push(t);
            continue;
        }
        if !inserted && del0 == del1 && del0 == 0 && a == 0 {
            inserted = true;
            out.push(new_tok(ins));
            out.push(t);
            continue;
        }
        let overlaps = a < del1 && b > del0;
        if !overlaps {
            out.push(t);
            if b == del0 && del0 == del1 && !inserted {
                inserted = true;
                out.push(new_tok(ins));
            }
            continue;
        }
        if a >= del0 && b <= del1 {
            if !inserted {
                inserted = true;
                out.push(new_tok(ins));
            }
            continue;
        }
        let pu = u16s(&t.plain);
        let keep_l = from16(sl(&pu, 0, del0.saturating_sub(a).min(pu.len())));
        let keep_r = from16(sl(&pu, del1.saturating_sub(a).min(pu.len()), pu.len()));
        if t.kind == TokKind::Para {
            continue;
        }
        let mut text = keep_l;
        if !inserted && del0 >= a {
            text.push_str(ins);
            inserted = true;
        }
        text.push_str(&keep_r);
        if !text.is_empty() {
            out.push(new_tok(&text));
        }
    }
    if !inserted {
        out.push(new_tok(ins));
    }
    out
}

/// The style as the `h` multiplier of the entity's height `h` (abs sizes are in drawing units).
pub fn height_factor(st: Option<&MStyle>, h: f64) -> f64 {
    match st.and_then(|s| s.h) {
        Some(HSize::Rel(r)) => r,
        Some(HSize::Abs(a)) if h > 0.0 => a / h,
        Some(HSize::Abs(_)) => 1.0,
        None => 1.0,
    }
}

/// The `mt` of the text object `next` (a copy of `old` with a new `s`) after `s` changed from `old_s` to `next_s`: it follows the plain
/// text through [`edit_plain`], or goes when it cannot. `None` when the object has no `mt` (it passes through unchanged); else
/// `Some(new mt)`, where `Some(None)` means the formatting is dropped.
pub fn with_plain(old_mt: Option<&str>, old_s: &str, next_s: &str) -> Option<Option<String>> {
    let om = old_mt?;
    if next_s == old_s {
        return Some(Some(om.to_string()));
    }
    let mt = if rich_of(Some(om), old_s).is_some() { edit_plain(om, old_s, next_s) } else { None };
    Some(mt)
}
