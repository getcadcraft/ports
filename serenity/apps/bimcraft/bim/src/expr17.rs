//! expr.js 0.17.0 — the parameter expression language: a tokenizer, a recursive-descent parser (nesting capped at 100,
//! input at 1000 UTF-16 units) and a tree walker. The whole 0.17 language: units after a number (mm cm m in ft ' " and
//! deg ° rad), shop-way lengths (`1 1/2in`, `1/2in`, `3' 6"`), `and` / `or` / `not` (0.14 MW.145), `p2.x` point names
//! (MW.1657) and `lookup("Table", "Column", key… [, "match"])` (MW.1487, only when parsing with `lookup: true`).
//!
//! `cc_cad::expr` (the CadCraft layer-1 port) stops at the 0.14 grammar (no logic words, no shop fractions, no quoted
//! words, no lookup), so the 0.17 BimCraft family code reads through this module instead. Positions count UTF-16 units,
//! as the JavaScript does. Messages are the catalog's English text.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashSet;

pub use cc_cad::expr::{FUNCTION_NAMES, Values, name_ok, reserved};
use cc_cad::js;

const EPS: f64 = 1e-9;
const D2R: f64 = core::f64::consts::PI / 180.0;

/// `LOOKUP_MATCHES`.
pub const LOOKUP_MATCHES: [&str; 4] = ["exact", "lower", "higher", "between"];

fn arity(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "exp" | "ln" | "log" | "abs" | "sign" | "ceil" | "floor" | "int" => {
            (1, 1)
        }
        "atan2" | "pow" => (2, 2),
        "round" => (1, 2),
        "min" | "max" => (1, 99),
        "if" => (3, 3),
        _ => return None,
    })
}

/// `UNITS[u]`.
fn unit_factor(u: &str) -> f64 {
    match u {
        "cm" => 10.0,
        "m" => 1000.0,
        "in" | "\"" => 25.4,
        "ft" | "'" => 304.8,
        "rad" => 180.0 / core::f64::consts::PI,
        _ => 1.0,
    }
}

/// A parsed expression (`k` of the JavaScript nodes).
#[derive(Clone, Debug, PartialEq)]
pub enum Ast {
    Num {
        v: f64,
        name: Option<&'static str>,
    },
    Var {
        name: String,
        pos: usize,
    },
    Neg(Box<Ast>),
    Not(Box<Ast>),
    Logic {
        op: &'static str,
        a: Box<Ast>,
        b: Box<Ast>,
    },
    Cmp {
        op: &'static str,
        a: Box<Ast>,
        b: Box<Ast>,
    },
    Bin {
        op: &'static str,
        a: Box<Ast>,
        b: Box<Ast>,
        pos: Option<usize>,
    },
    Call {
        name: String,
        args: Vec<Ast>,
        pos: usize,
    },
    /// A quoted word of a lookup (`""` is a quote mark): `v`, its position and its length in the source.
    Str {
        v: String,
        pos: usize,
        len: usize,
    },
    /// `lookup(table, column, key…)`.
    Lookup {
        table: Box<Ast>,
        column: Box<Ast>,
        keys: Vec<Ast>,
        pos: usize,
    },
}

/// An expression error: the message and where (UTF-16 position, when known).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExprError {
    pub message: String,
    pub pos: Option<usize>,
}
impl ExprError {
    fn at(message: String, pos: usize) -> Self {
        ExprError { message, pos: Some(pos) }
    }
    fn new(message: String) -> Self {
        ExprError { message, pos: None }
    }
}

#[derive(Clone, Debug)]
enum TokT {
    Num(f64),
    Id(String),
    Str(String, usize),
    Op(&'static str),
    End,
}
#[derive(Clone, Debug)]
struct Tok {
    t: TokT,
    pos: usize,
}
impl Tok {
    /// `t.t`.
    fn kind(&self) -> &str {
        match &self.t {
            TokT::Num(_) => "num",
            TokT::Id(_) => "id",
            TokT::Str(..) => "str",
            TokT::Op(o) => o,
            TokT::End => "end",
        }
    }
    /// `t.v ?? t.t` as text.
    fn shown(&self) -> String {
        match &self.t {
            TokT::Num(v) => js::num_to_string(*v),
            TokT::Id(s) | TokT::Str(s, _) => s.clone(),
            TokT::Op(o) => (*o).to_string(),
            TokT::End => "end".into(),
        }
    }
}

fn op_of(c: u16) -> Option<&'static str> {
    Some(match c {
        0x2b => "+",
        0x2d | 0x2212 | 0x2013 => "-",
        0x2a | 0xd7 | 0xb7 => "*",
        0x2f | 0xf7 => "/",
        0x25 => "%",
        0x5e => "^",
        0x28 => "(",
        0x29 => ")",
        0x2c => ",",
        0x3c => "<",
        0x3e => ">",
        0x2264 => "<=",
        0x2265 => ">=",
        0x2260 => "!=",
        _ => return None,
    })
}

fn is_digit(u: Option<&u16>) -> bool {
    u.is_some_and(|c| (0x30..=0x39).contains(c))
}
fn is_id_start(u: Option<&u16>) -> bool {
    u.is_some_and(|c| (0x41..=0x5a).contains(c) || (0x61..=0x7a).contains(c) || *c == 0x5f)
}
fn is_id_char(u: Option<&u16>) -> bool {
    is_id_start(u) || is_digit(u)
}
fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}
fn at(src: &[u16], i: usize) -> Option<&u16> {
    src.get(i)
}
/// The digits at `i`: their end (`i` itself when there are none).
fn digits_end(src: &[u16], mut i: usize) -> usize {
    while is_digit(src.get(i)) {
        i = i.saturating_add(1);
    }
    i
}
fn num_of(src: &[u16], a: usize, b: usize) -> f64 {
    js::str_to_number(&text(src.get(a..b).unwrap_or(&[])))
}
fn ascii_eq(src: &[u16], i: usize, w: &str) -> bool {
    let n = w.len();
    src.get(i..i.saturating_add(n)).is_some_and(|s| s.iter().zip(w.bytes()).all(|(a, b)| *a == u16::from(b)))
}

/// A length unit at `r` (`LEN_UNIT` of the JavaScript, or with `angles` `UNIT_RE`): the unit and its length. The unit is
/// not followed by a letter, digit or underscore.
fn unit_at_with(src: &[u16], r: usize, angles: bool) -> Option<(&'static str, usize)> {
    const ALTS: [&str; 10] = ["mm", "cm", "m", "in", "ft", "deg", "rad", "°", "\"", "'"];
    for u in ALTS {
        if !angles && matches!(u, "deg" | "rad" | "°") {
            continue;
        }
        let w: Vec<u16> = u.encode_utf16().collect();
        let end = r.saturating_add(w.len());
        if src.get(r..end) == Some(&w[..]) && !is_id_char(src.get(end)) {
            return Some((u, w.len()));
        }
    }
    None
}

/// A shop length at the start of `src[i..]` (a mixed number or a fraction with a length unit): `(mm, unit, len)`.
/// `last` is the token before it.
fn fraction_at(src: &[u16], i: usize, last: Option<&str>) -> Option<(f64, &'static str, usize)> {
    // MIXED_RE = ^(\d+) +(\d+)\/(\d+) ?LEN_UNIT
    let a_end = digits_end(src, i);
    if a_end > i {
        let mut j = a_end;
        while at(src, j) == Some(&0x20) {
            j = j.saturating_add(1);
        }
        if j > a_end {
            let b_end = digits_end(src, j);
            if b_end > j && at(src, b_end) == Some(&0x2f) {
                let c_end = digits_end(src, b_end.saturating_add(1));
                if c_end > b_end.saturating_add(1) {
                    let mut k = c_end;
                    if at(src, k) == Some(&0x20) {
                        k = k.saturating_add(1);
                    }
                    if let Some((u, ul)) = unit_at_with(src, k, false) {
                        let (n1, n2, n3) = (num_of(src, i, a_end), num_of(src, j, b_end), num_of(src, b_end.saturating_add(1), c_end));
                        if n2 < n3 {
                            return Some(((n1 + n2 / n3) * unit_factor(u), u, k.saturating_add(ul).saturating_sub(i)));
                        }
                    }
                }
            }
        }
    }
    // FRACTION_RE = ^(\d+)\/(\d+) ?LEN_UNIT
    if a_end > i && at(src, a_end) == Some(&0x2f) {
        let b_start = a_end.saturating_add(1);
        let b_end = digits_end(src, b_start);
        if b_end > b_start {
            let mut k = b_end;
            if at(src, k) == Some(&0x20) {
                k = k.saturating_add(1);
            }
            if let Some((u, ul)) = unit_at_with(src, k, false) {
                let end = k.saturating_add(ul);
                let (n1, n2) = (num_of(src, i, a_end), num_of(src, b_start, b_end));
                let mut r = end;
                while at(src, r) == Some(&0x20) {
                    r = r.saturating_add(1);
                }
                if n2 == 0.0 || last == Some("/") || last == Some("^") || at(src, r) == Some(&0x5e) {
                    return None;
                }
                return Some((n1 / n2 * unit_factor(u), u, end.saturating_sub(i)));
            }
        }
    }
    None
}

/// `(in|")(?![A-Za-z0-9_])` at `k` after an optional space: the end of the match.
fn inch_mark(src: &[u16], k: usize) -> Option<usize> {
    let mut k = k;
    if at(src, k) == Some(&0x20) {
        k = k.saturating_add(1);
    }
    if ascii_eq(src, k, "in") && !is_id_char(src.get(k.saturating_add(2))) {
        return Some(k.saturating_add(2));
    }
    if at(src, k) == Some(&0x22) && !is_id_char(src.get(k.saturating_add(1))) {
        return Some(k.saturating_add(1));
    }
    None
}

/// Inches written right after feet at `src[i..]`: `(mm, len)`.
fn inches_at(src: &[u16], i: usize) -> Option<(f64, usize)> {
    let mut s = i;
    while at(src, s) == Some(&0x20) {
        s = s.saturating_add(1);
    }
    // alternative 1: (\d+) +(\d+)\/(\d+)
    let a_end = digits_end(src, s);
    if a_end > s {
        let mut j = a_end;
        while at(src, j) == Some(&0x20) {
            j = j.saturating_add(1);
        }
        let b_end = digits_end(src, j);
        if j > a_end && b_end > j && at(src, b_end) == Some(&0x2f) {
            let c_end = digits_end(src, b_end.saturating_add(1));
            if c_end > b_end.saturating_add(1)
                && let Some(end) = inch_mark(src, c_end)
            {
                let (n1, n2, n3) = (num_of(src, s, a_end), num_of(src, j, b_end), num_of(src, b_end.saturating_add(1), c_end));
                if !(n2 < n3) {
                    return None;
                }
                return Some(((n1 + n2 / n3) * 25.4, end.saturating_sub(i)));
            }
        }
        // alternative 2: (\d+)\/(\d+)
        if at(src, a_end) == Some(&0x2f) {
            let b_start = a_end.saturating_add(1);
            let b_end = digits_end(src, b_start);
            if b_end > b_start
                && let Some(end) = inch_mark(src, b_end)
            {
                let (n4, n5) = (num_of(src, s, a_end), num_of(src, b_start, b_end));
                if n5 == 0.0 {
                    return None;
                }
                return Some((n4 / n5 * 25.4, end.saturating_sub(i)));
            }
        }
    }
    // alternative 3: (\d+(?:\.\d*)?|\.\d+)
    let mut e = a_end;
    if a_end > s {
        if at(src, e) == Some(&0x2e) {
            e = digits_end(src, e.saturating_add(1));
        }
    } else if at(src, s) == Some(&0x2e) && is_digit(src.get(s.saturating_add(1))) {
        e = digits_end(src, s.saturating_add(1));
    } else {
        return None;
    }
    let end = inch_mark(src, e)?;
    Some((num_of(src, s, e) * 25.4, end.saturating_sub(i)))
}

/// `STRING_RE` at `i` (a `"`): the unescaped text and the length of the match.
fn string_at(src: &[u16], i: usize) -> Option<(String, usize)> {
    let mut j = i.saturating_add(1);
    let mut last_pair: Option<usize> = None;
    loop {
        match src.get(j) {
            None => break,
            Some(&0x22) => {
                if src.get(j.saturating_add(1)) == Some(&0x22) {
                    last_pair = Some(j);
                    j = j.saturating_add(2);
                } else {
                    let body = text(src.get(i.saturating_add(1)..j)?).replace("\"\"", "\"");
                    return Some((body, j.saturating_add(1).saturating_sub(i)));
                }
            }
            Some(_) => j = j.saturating_add(1),
        }
    }
    // the regex gives the last `""` back: its first quote closes the string
    let p = last_pair?;
    let body = text(src.get(i.saturating_add(1)..p)?).replace("\"\"", "\"");
    Some((body, p.saturating_add(1).saturating_sub(i)))
}

fn tokenize(src: &[u16], strings: bool) -> Result<Vec<Tok>, ExprError> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0usize;
    let n = src.len();
    while i < n {
        let c = src.get(i).copied().unwrap_or(0);
        if char::from_u32(u32::from(c)).is_some_and(js::is_ws) {
            i = i.saturating_add(1);
            continue;
        }
        // number: (\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?
        let mut j = i;
        let mut ok = false;
        if is_digit(src.get(j)) {
            j = digits_end(src, j);
            if src.get(j) == Some(&0x2e) {
                j = digits_end(src, j.saturating_add(1));
            }
            ok = true;
        } else if src.get(j) == Some(&0x2e) && is_digit(src.get(j.saturating_add(1))) {
            j = digits_end(src, j.saturating_add(1));
            ok = true;
        }
        if ok {
            if matches!(src.get(j), Some(&0x65 | &0x45)) {
                let mut k = j.saturating_add(1);
                if matches!(src.get(k), Some(&0x2b | &0x2d)) {
                    k = k.saturating_add(1);
                }
                if is_digit(src.get(k)) {
                    j = digits_end(src, k);
                }
            }
            let mut v = num_of(src, i, j);
            let start = i;
            let mut unit: Option<&str> = None;
            let last = out.last().map(|t| t.kind().to_string());
            let shop = fraction_at(src, i, last.as_deref());
            if let Some((sv, su, sl)) = shop {
                v = sv;
                unit = Some(su);
                i = i.saturating_add(sl);
            } else {
                i = j;
                // rest = src.slice(i).replace(/^ (?=[°"'])/, '')
                let mut r = i;
                if src.get(r) == Some(&0x20) && matches!(src.get(r.saturating_add(1)), Some(&0xb0 | &0x22 | &0x27)) {
                    r = r.saturating_add(1);
                }
                let mut u = unit_at_with(src, r, true);
                if u.is_none() && src.get(r) == Some(&0x27) && inches_at(src, r.saturating_add(1)).is_some() {
                    u = Some(("'", 1));
                }
                if let Some((un, len)) = u {
                    unit = Some(un);
                    v *= unit_factor(un);
                    i = r.saturating_add(len);
                }
            }
            let inch = if matches!(unit, Some("ft" | "'")) { inches_at(src, i) } else { None };
            if let Some((iv, il)) = inch {
                v += iv;
                i = i.saturating_add(il);
            }
            if shop.is_some() || inch.is_some() {
                v = prec_num(v, 15);
            }
            out.push(Tok { t: TokT::Num(v), pos: start });
            continue;
        }
        if strings
            && c == 0x22
            && let Some((v, len)) = string_at(src, i)
        {
            out.push(Tok { t: TokT::Str(v, len), pos: i });
            i = i.saturating_add(len);
            continue;
        }
        // p2.x: a point of a family placed by points; else a name
        if c == 0x70 && is_digit(src.get(i.saturating_add(1))) {
            let d_end = if is_digit(src.get(i.saturating_add(2))) { i.saturating_add(3) } else { i.saturating_add(2) };
            if src.get(d_end) == Some(&0x2e)
                && matches!(src.get(d_end.saturating_add(1)), Some(&0x78 | &0x79 | &0x7a))
                && !is_id_char(src.get(d_end.saturating_add(2)))
            {
                let e = d_end.saturating_add(2);
                out.push(Tok { t: TokT::Id(text(src.get(i..e).unwrap_or(&[]))), pos: i });
                i = e;
                continue;
            }
        }
        if is_id_start(src.get(i)) {
            let mut k = i;
            while is_id_char(src.get(k)) {
                k = k.saturating_add(1);
            }
            out.push(Tok { t: TokT::Id(text(src.get(i..k).unwrap_or(&[]))), pos: i });
            i = k;
            continue;
        }
        let next = src.get(i.saturating_add(1)).copied();
        let two = match (c, next) {
            (0x3c, Some(0x3d)) => Some("<="),
            (0x3e, Some(0x3d)) => Some(">="),
            (0x3d, Some(0x3d)) => Some("=="),
            (0x21, Some(0x3d)) => Some("!="),
            _ => None,
        };
        if let Some(op) = two {
            out.push(Tok { t: TokT::Op(op), pos: i });
            i = i.saturating_add(2);
            continue;
        }
        if let Some(op) = op_of(c) {
            out.push(Tok { t: TokT::Op(op), pos: i });
            i = i.saturating_add(1);
            continue;
        }
        let ch = char::decode_utf16(src.get(i..).unwrap_or(&[]).iter().copied())
            .next()
            .and_then(Result::ok)
            .map_or_else(|| String::from('\u{fffd}'), String::from);
        return Err(ExprError::at(format!("\"{ch}\" is not allowed in an expression."), i));
    }
    out.push(Tok { t: TokT::End, pos: n });
    Ok(out)
}

/// What `parse` is asked to read beyond the plain language (`{ lookup, words }`).
#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub lookup: bool,
    /// Word parameters: a bare key of a lookup may be one of these.
    pub words: Vec<String>,
}
impl Opts {
    /// `{ lookup: true, words }`.
    pub fn lookup(words: Vec<String>) -> Opts {
        Opts { lookup: true, words }
    }
}

struct Parser<'a> {
    tk: &'a [Tok],
    i: usize,
    depth: usize,
    allowed: Option<&'a [String]>,
    words: HashSet<String>,
    lookup: bool,
    uses: Vec<String>,
}

type PR = Result<Ast, ExprError>;

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        self.tk.get(self.i).or_else(|| self.tk.last()).unwrap_or(&Tok { t: TokT::End, pos: 0 })
    }
    fn next(&mut self) -> Tok {
        let t = self.peek().clone();
        self.i = self.i.saturating_add(1);
        t
    }
    fn take(&mut self, want: &str) -> Result<Tok, ExprError> {
        let p = self.peek().clone();
        if p.kind() != want {
            return Err(ExprError::at(expected(want, &p), p.pos));
        }
        self.i = self.i.saturating_add(1);
        Ok(p)
    }
    fn deeper(&mut self) -> Result<(), ExprError> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > 100 {
            return Err(ExprError::at("That expression is nested too deeply.".into(), self.peek().pos));
        }
        Ok(())
    }
    fn word(&self, w: &str) -> bool {
        matches!(&self.peek().t, TokT::Id(v) if v == w)
    }
    fn cond(&mut self) -> PR {
        let mut n = self.both()?;
        while self.word("or") {
            self.i = self.i.saturating_add(1);
            let b = self.both()?;
            n = Ast::Logic { op: "or", a: Box::new(n), b: Box::new(b) };
        }
        Ok(n)
    }
    fn both(&mut self) -> PR {
        let mut n = self.negate()?;
        while self.word("and") {
            self.i = self.i.saturating_add(1);
            let b = self.negate()?;
            n = Ast::Logic { op: "and", a: Box::new(n), b: Box::new(b) };
        }
        Ok(n)
    }
    fn negate(&mut self) -> PR {
        let next_ok = match self.tk.get(self.i.saturating_add(1)).map(|t| &t.t) {
            Some(TokT::Num(_) | TokT::Op("(")) => true,
            Some(TokT::Id(v)) => v != "and" && v != "or",
            _ => false,
        };
        if !self.word("not") || !next_ok {
            return self.compare();
        }
        self.i = self.i.saturating_add(1);
        self.deeper()?;
        let r = self.negate();
        self.depth = self.depth.saturating_sub(1);
        Ok(Ast::Not(Box::new(r?)))
    }
    fn compare(&mut self) -> PR {
        let a = self.sum()?;
        if let TokT::Op(op @ ("<" | "<=" | ">" | ">=" | "==" | "!=")) = self.peek().t {
            self.i = self.i.saturating_add(1);
            let b = self.sum()?;
            return Ok(Ast::Cmp { op, a: Box::new(a), b: Box::new(b) });
        }
        Ok(a)
    }
    fn sum(&mut self) -> PR {
        let mut n = self.term()?;
        while let TokT::Op(op @ ("+" | "-")) = self.peek().t {
            self.i = self.i.saturating_add(1);
            let b = self.term()?;
            n = Ast::Bin { op, a: Box::new(n), b: Box::new(b), pos: None };
        }
        Ok(n)
    }
    fn term(&mut self) -> PR {
        let mut n = self.power()?;
        while let TokT::Op(op @ ("*" | "/" | "%")) = self.peek().t {
            let pos = self.next().pos;
            let b = self.power()?;
            n = Ast::Bin { op, a: Box::new(n), b: Box::new(b), pos: Some(pos) };
        }
        Ok(n)
    }
    fn power(&mut self) -> PR {
        let a = self.unary()?;
        if self.peek().kind() != "^" {
            return Ok(a);
        }
        let pos = self.next().pos;
        self.deeper()?;
        let b = self.power();
        self.depth = self.depth.saturating_sub(1);
        Ok(Ast::Bin { op: "^", a: Box::new(a), b: Box::new(b?), pos: Some(pos) })
    }
    fn unary(&mut self) -> PR {
        self.deeper()?;
        let r = (|| match self.peek().t {
            TokT::Op("-") => {
                self.i = self.i.saturating_add(1);
                let a = self.unary_pow()?;
                Ok(Ast::Neg(Box::new(a)))
            }
            TokT::Op("+") => {
                self.i = self.i.saturating_add(1);
                self.unary_pow()
            }
            _ => self.primary(),
        })();
        self.depth = self.depth.saturating_sub(1);
        r
    }
    fn unary_pow(&mut self) -> PR {
        let a = self.unary()?;
        if self.peek().kind() != "^" {
            return Ok(a);
        }
        let pos = self.next().pos;
        let b = self.power()?;
        Ok(Ast::Bin { op: "^", a: Box::new(a), b: Box::new(b), pos: Some(pos) })
    }
    /// The arguments of lookup: table and column quoted, then keys (a quoted word, a word parameter or an expression).
    fn lookup_call(&mut self, t: &Tok) -> PR {
        let mut args: Vec<Ast> = Vec::new();
        loop {
            if !args.is_empty() {
                self.i = self.i.saturating_add(1);
            }
            let a = self.peek().clone();
            let whole = matches!(self.tk.get(self.i.saturating_add(1)).map(|t| t.kind()), Some("," | ")"));
            if let TokT::Str(v, len) = &a.t
                && whole
            {
                args.push(Ast::Str { v: v.clone(), pos: a.pos, len: *len });
                self.i = self.i.saturating_add(1);
            } else if let TokT::Id(name) = &a.t
                && args.len() >= 2
                && whole
                && self.words.contains(name)
            {
                self.i = self.i.saturating_add(1);
                if !self.uses.contains(name) {
                    self.uses.push(name.clone());
                }
                args.push(Ast::Var { name: name.clone(), pos: a.pos });
            } else if args.len() < 2 {
                return Err(ExprError::at(
                    "lookup() needs the table and the column in quotes, like lookup(\"Pipe\", \"OD\", DN).".into(),
                    a.pos,
                ));
            } else {
                args.push(self.cond()?);
            }
            if self.peek().kind() != "," {
                break;
            }
        }
        self.take(")")?;
        if args.len() < 3 {
            return Err(ExprError::at("lookup() needs a table, a column and at least one key.".into(), t.pos));
        }
        let mut it = args.into_iter();
        let table = it.next().unwrap_or(Ast::Num { v: 0.0, name: None });
        let column = it.next().unwrap_or(Ast::Num { v: 0.0, name: None });
        Ok(Ast::Lookup { table: Box::new(table), column: Box::new(column), keys: it.collect(), pos: t.pos })
    }
    fn primary(&mut self) -> PR {
        let tk = self.peek().clone();
        match &tk.t {
            TokT::Num(v) => {
                self.i = self.i.saturating_add(1);
                Ok(Ast::Num { v: *v, name: None })
            }
            TokT::Op("(") => {
                self.i = self.i.saturating_add(1);
                let n = self.cond()?;
                self.take(")")?;
                Ok(n)
            }
            TokT::Id(v) => {
                self.i = self.i.saturating_add(1);
                if self.peek().kind() == "(" {
                    let name = v.to_lowercase();
                    if self.lookup && name == "lookup" {
                        self.i = self.i.saturating_add(1);
                        return self.lookup_call(&tk);
                    }
                    let Some((mn, mx)) = arity(&name) else {
                        return Err(ExprError::at(format!("\"{v}\" is not a function. Use {}.", FUNCTION_NAMES.join(", ")), tk.pos));
                    };
                    self.i = self.i.saturating_add(1);
                    let mut args = vec![self.cond()?];
                    while self.peek().kind() == "," {
                        self.i = self.i.saturating_add(1);
                        args.push(self.cond()?);
                    }
                    self.take(")")?;
                    if args.len() < mn || args.len() > mx {
                        let msg = if mn == mx {
                            format!("{name}() takes {mn} values.")
                        } else if mx > 9 {
                            format!("{name}() takes {mn} or more values.")
                        } else {
                            format!("{name}() takes {mn} or {mx} values.")
                        };
                        return Err(ExprError::at(msg, tk.pos));
                    }
                    return Ok(Ast::Call { name, args, pos: tk.pos });
                }
                if v == "pi" {
                    return Ok(Ast::Num { v: core::f64::consts::PI, name: Some("pi") });
                }
                if let Some(allowed) = self.allowed
                    && !allowed.iter().any(|a| a == v)
                {
                    return Err(ExprError::at(format!("There is no parameter called \"{v}\"."), tk.pos));
                }
                if !self.uses.contains(v) {
                    self.uses.push(v.clone());
                }
                Ok(Ast::Var { name: v.clone(), pos: tk.pos })
            }
            TokT::Str(..) => Err(ExprError::at("\"\"\" is not allowed in an expression.".into(), tk.pos)),
            TokT::Op(o @ (")" | ",")) => Err(ExprError::at(format!("A value is missing before \"{o}\"."), tk.pos)),
            TokT::End => Err(ExprError::at("The expression ends too soon.".into(), tk.pos)),
            _ => Err(ExprError::at(format!("Unexpected \"{}\".", tk.shown()), tk.pos)),
        }
    }
}

fn expected(want: &str, got: &Tok) -> String {
    if want == ")" {
        return if matches!(got.t, TokT::End) {
            "A \")\" is missing.".to_string()
        } else {
            format!("Expected \")\" before \"{}\".", got.shown())
        };
    }
    format!("Expected \"{want}\".")
}

/// A successful parse.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub ast: Ast,
    pub uses: Vec<String>,
}

/// `parse(src, names, opts)`: names = the variables it may use (None = any name, checked at evaluation).
pub fn parse_with(src: &str, names: Option<&[String]>, opts: &Opts) -> Result<Parsed, ExprError> {
    if js::trim(src).is_empty() {
        return Err(ExprError::at("Type a value or an expression, like 40 or width / 2.".into(), 0));
    }
    let units: Vec<u16> = src.encode_utf16().collect();
    if units.len() > 1000 {
        return Err(ExprError::at("That expression is too long (1000 characters at most).".into(), 0));
    }
    let tk = tokenize(&units, opts.lookup)?;
    let mut p = Parser {
        tk: &tk,
        i: 0,
        depth: 0,
        allowed: names,
        words: opts.words.iter().cloned().collect(),
        lookup: opts.lookup,
        uses: Vec::new(),
    };
    let ast = p.cond()?;
    let pk = p.peek().clone();
    if !matches!(pk.t, TokT::End) {
        let msg = if pk.kind() == ")" {
            "There is a \")\" without its \"(\".".to_string()
        } else {
            format!("Unexpected \"{}\". Is an operator missing?", pk.shown())
        };
        return Err(ExprError::at(msg, pk.pos));
    }
    Ok(Parsed { ast, uses: p.uses })
}

/// `parse(src, names)` without the lookup option.
pub fn parse(src: &str, names: Option<&[String]>) -> Result<Parsed, ExprError> {
    parse_with(src, names, &Opts::default())
}

/// `parse(src).ok`.
pub fn parses(src: &str) -> bool {
    parse(src, None).is_ok()
}

fn clean(x: f64) -> f64 {
    if x.abs() < 1e-15 { 0.0 } else { prec_num(x, 15) }
}

fn fin(x: f64, name: &str) -> Result<f64, ExprError> {
    if x.is_finite() { Ok(x) } else { Err(ExprError::new(format!("{name}() does not give a number there."))) }
}

fn call(name: &str, a: &[f64]) -> Result<f64, ExprError> {
    let x = a.first().copied().unwrap_or(f64::NAN);
    let y = a.get(1).copied().unwrap_or(f64::NAN);
    let e = |m: &str| Err(ExprError::new(m.to_string()));
    Ok(match name {
        "sin" => clean((x * D2R).sin()),
        "cos" => clean((x * D2R).cos()),
        "tan" => {
            let c = (x * D2R).cos();
            if c.abs() < 1e-12 {
                return e("tan() of 90° has no value.");
            }
            clean((x * D2R).tan())
        }
        "asin" => {
            if !(-1.0 - EPS..=1.0 + EPS).contains(&x) {
                return e("asin() takes a value from -1 to 1.");
            }
            js::max(-1.0, js::min(1.0, x)).asin() / D2R
        }
        "acos" => {
            if !(-1.0 - EPS..=1.0 + EPS).contains(&x) {
                return e("acos() takes a value from -1 to 1.");
            }
            js::max(-1.0, js::min(1.0, x)).acos() / D2R
        }
        "atan" => x.atan() / D2R,
        "atan2" => x.atan2(y) / D2R,
        "sqrt" => {
            if x < -EPS {
                return e("sqrt() of a negative number has no value.");
            }
            js::max(0.0, x).sqrt()
        }
        "pow" => fin(x.powf(y), "pow")?,
        "exp" => fin(x.exp(), "exp")?,
        "ln" => {
            if x <= 0.0 {
                return e("ln() takes a number above zero.");
            }
            x.ln()
        }
        "log" => {
            if x <= 0.0 {
                return e("log() takes a number above zero.");
            }
            x.log10()
        }
        "abs" => x.abs(),
        "sign" => js::sign(x),
        "ceil" => (x - EPS * js::max(1.0, x.abs())).ceil(),
        "floor" => (x + EPS * js::max(1.0, x.abs())).floor(),
        "int" => js::max(-0.0, (x + js::sign(x) * EPS * js::max(1.0, x.abs())).trunc()),
        "round" => {
            let d = if a.len() > 1 { y } else { 0.0 };
            if !d.is_finite() || d.fract() != 0.0 || !(0.0..=10.0).contains(&d) {
                return e("round(x, digits) needs whole digits from 0 to 10.");
            }
            let f = 10.0_f64.powf(d);
            let yy = x.abs() * f;
            let r = (yy + 0.5 + EPS * js::max(1.0, yy)).floor();
            (if x < 0.0 { -r } else { r }) / f
        }
        "min" => js::min_of(a.iter().copied()),
        "max" => js::max_of(a.iter().copied()),
        _ => return Err(ExprError::new("Bad expression.".into())),
    })
}

/// What `evaluate` needs for `lookup()` (`{ lookup: (node, ev) => number }`): the node and the walker that works out a key.
pub type LookupFn<'a> = &'a dyn Fn(&Ast, &dyn Fn(&Ast) -> Result<f64, ExprError>) -> Result<f64, ExprError>;

fn ev(n: &Ast, values: &dyn Values, lk: Option<LookupFn>) -> Result<f64, ExprError> {
    let sub = |m: &Ast| ev(m, values, lk);
    Ok(match n {
        Ast::Num { v, .. } => *v,
        Ast::Var { name, pos } => match values.get(name) {
            Some(v) if v.is_finite() => v,
            _ => return Err(ExprError::at(format!("{name} has no value."), *pos)),
        },
        Ast::Neg(a) => -sub(a)?,
        Ast::Not(a) => {
            if sub(a)? == 0.0 {
                1.0
            } else {
                0.0
            }
        }
        Ast::Logic { op, a, b } => {
            let r = if *op == "or" { sub(a)? != 0.0 || sub(b)? != 0.0 } else { sub(a)? != 0.0 && sub(b)? != 0.0 };
            if r { 1.0 } else { 0.0 }
        }
        Ast::Cmp { op, a, b } => {
            let a = sub(a)?;
            let b = sub(b)?;
            let tol = EPS * js::max(js::max(1.0, a.abs()), b.abs());
            let r = match *op {
                "<" => a < b - tol,
                "<=" => a <= b + tol,
                ">" => a > b + tol,
                ">=" => a >= b - tol,
                "==" => (a - b).abs() <= tol,
                _ => (a - b).abs() > tol,
            };
            if r { 1.0 } else { 0.0 }
        }
        Ast::Bin { op, a, b, pos } => {
            let a = sub(a)?;
            let b = sub(b)?;
            match *op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "^" => {
                    let r = a.powf(b);
                    if !r.is_finite() {
                        return Err(ExprError { message: "That power has no value.".into(), pos: *pos });
                    }
                    r
                }
                _ => {
                    if b == 0.0 {
                        return Err(ExprError { message: "The expression divides by zero.".into(), pos: *pos });
                    }
                    if *op == "/" { a / b } else { a - b * (a / b).floor() }
                }
            }
        }
        Ast::Call { name, args, .. } => {
            if name == "if" {
                let c = sub(args.first().ok_or_else(|| ExprError::new("Bad expression.".into()))?)?;
                let pick = if c != 0.0 { args.get(1) } else { args.get(2) };
                return sub(pick.ok_or_else(|| ExprError::new("Bad expression.".into()))?);
            }
            let mut xs = Vec::with_capacity(args.len());
            for a in args {
                xs.push(sub(a)?);
            }
            call(name, &xs)?
        }
        Ast::Lookup { pos, .. } => match lk {
            None => return Err(ExprError::at("lookup() reads a size table, and there is none here.".into(), *pos)),
            Some(f) => f(n, &sub)?,
        },
        Ast::Str { .. } => return Err(ExprError::new("Bad expression.".into())),
    })
}

/// `evaluate(ast, values, { lookup })`.
pub fn evaluate_with(ast: &Ast, values: &dyn Values, lk: Option<LookupFn>) -> Result<f64, ExprError> {
    let r = ev(ast, values, lk)?;
    if !r.is_finite() {
        return Err(ExprError::new("The expression does not give a number.".into()));
    }
    Ok(r)
}

/// `evaluate(ast, values)`.
pub fn evaluate(ast: &Ast, values: &dyn Values) -> Result<f64, ExprError> {
    evaluate_with(ast, values, None)
}

/// `compute(src, values)` → (value, uses).
pub fn compute(src: &str, values: &dyn Values) -> Result<(f64, Vec<String>), ExprError> {
    let p = parse(src, None)?;
    let v = evaluate(&p.ast, values)?;
    Ok((v, p.uses))
}

/// `literal(src)`: a plain number (with or without a unit), or None.
pub fn literal(src: &str) -> Option<f64> {
    let p = parse(src, Some(&[])).ok()?;
    match &p.ast {
        Ast::Neg(a) => match &**a {
            Ast::Num { v, name: None } => Some(-v),
            _ => None,
        },
        Ast::Num { v, name: None } => Some(*v),
        _ => None,
    }
}

/// `Number(x.toPrecision(p))`.
fn prec_num(x: f64, p: usize) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    js::str_to_number(&format!("{:.*e}", p.saturating_sub(1), x))
}

/// `formatNumber(v)`: shortest text that reads back the same to 12 significant digits.
pub fn format_number(v: f64) -> String {
    if !v.is_finite() {
        return js::num_to_string(v);
    }
    let r = prec_num(v, 12);
    if r == 0.0 && r.is_sign_negative() { "0".into() } else { js::num_to_string(r) }
}

/// Every `lookup()` of a parsed tree (`lookupsIn`), in the order the JavaScript walks: the node, then `a`, `b`, `args`, `keys`.
pub fn lookups_in(ast: &Ast) -> Vec<&Ast> {
    fn walk<'a>(n: &'a Ast, out: &mut Vec<&'a Ast>) {
        match n {
            Ast::Lookup { keys, .. } => {
                out.push(n);
                for k in keys {
                    walk(k, out);
                }
            }
            Ast::Neg(a) | Ast::Not(a) => walk(a, out),
            Ast::Logic { a, b, .. } | Ast::Cmp { a, b, .. } | Ast::Bin { a, b, .. } => {
                walk(a, out);
                walk(b, out);
            }
            Ast::Call { args, .. } => {
                for a in args {
                    walk(a, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(ast, &mut out);
    out
}

pub fn has_lookup(src: &str) -> bool {
    // /lookup\s*\(/i
    let u: Vec<char> = src.to_lowercase().chars().collect();
    let w: Vec<char> = "lookup".chars().collect();
    let mut i = 0usize;
    while i.saturating_add(w.len()) <= u.len() {
        if u.get(i..i.saturating_add(w.len())) == Some(&w[..]) {
            let mut j = i.saturating_add(w.len());
            while u.get(j).is_some_and(|c| js::is_ws(*c)) {
                j = j.saturating_add(1);
            }
            if u.get(j) == Some(&'(') {
                return true;
            }
        }
        i = i.saturating_add(1);
    }
    false
}

fn splice(src: &str, mut at: Vec<(usize, usize, String)>) -> String {
    // (position, length, replacement) in UTF-16 units, applied from the end
    at.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut units: Vec<u16> = src.encode_utf16().collect();
    for (p, l, r) in at {
        let end = p.saturating_add(l);
        if end <= units.len() {
            let mut next: Vec<u16> = units.get(..p).unwrap_or(&[]).to_vec();
            next.extend(r.encode_utf16());
            next.extend_from_slice(units.get(end..).unwrap_or(&[]));
            units = next;
        }
    }
    text(&units)
}

/// `renameInLookups(src, { table, column, to })`: rewrite the table (or a column) that lookups name; case does not matter.
pub fn rename_in_lookups(src: &str, table: &str, column: Option<&str>, to: &str) -> String {
    if !has_lookup(src) {
        return src.to_string();
    }
    let Ok(p) = parse_with(src, None, &Opts::lookup(Vec::new())) else { return src.to_string() };
    let eq = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let quoted = format!("\"{}\"", to.replace('"', "\"\""));
    let mut at: Vec<(usize, usize, String)> = Vec::new();
    for n in lookups_in(&p.ast) {
        if let Ast::Lookup { table: t, column: c, .. } = n
            && let (Ast::Str { v: tv, pos: tp, len: tl }, Ast::Str { v: cv, pos: cp, len: cl }) = (&**t, &**c)
            && eq(tv, table)
            && column.is_none_or(|col| eq(cv, col))
        {
            if column.is_none() {
                at.push((*tp, *tl, quoted.clone()));
            } else {
                at.push((*cp, *cl, quoted.clone()));
            }
        }
    }
    splice(src, at)
}

/// `renameIn(src, from, to)`: whole names only, never a unit right after a number; with a lookup the quoted words are left alone.
pub fn rename_in(src: &str, from: &str, to: &str) -> String {
    let all: Vec<u16> = src.encode_utf16().collect();
    if has_lookup(src)
        && let Ok(tk) = tokenize(&all, true)
    {
        let at: Vec<(usize, usize, String)> = tk
            .iter()
            .filter(|t| matches!(&t.t, TokT::Id(v) if v == from))
            .map(|t| (t.pos, from.encode_utf16().count(), to.to_string()))
            .collect();
        return splice(src, at);
    }
    // a parameter called and / or / not: only the places that read it as a name change, never the words of the language
    if matches!(from, "and" | "or" | "not")
        && let Ok(p) = parse(src, None)
    {
        fn walk(n: &Ast, name: &str, at: &mut Vec<usize>) {
            match n {
                Ast::Var { name: v, pos } if v == name => at.push(*pos),
                Ast::Neg(a) | Ast::Not(a) => walk(a, name, at),
                Ast::Logic { a, b, .. } | Ast::Cmp { a, b, .. } | Ast::Bin { a, b, .. } => {
                    walk(a, name, at);
                    walk(b, name, at);
                }
                Ast::Call { args, .. } => {
                    for a in args {
                        walk(a, name, at);
                    }
                }
                _ => {}
            }
        }
        let mut pos: Vec<usize> = Vec::new();
        walk(&p.ast, from, &mut pos);
        let l = from.encode_utf16().count();
        return splice(src, pos.into_iter().map(|p| (p, l, to.to_string())).collect());
    }
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let is_start = |c: char| c.is_ascii_alphabetic() || c == '_';
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while let Some(&c) = chars.get(i) {
        if is_start(c) {
            let mut j = i;
            while chars.get(j).is_some_and(|&d| is_part(d)) {
                j = j.saturating_add(1);
            }
            let m: String = chars.get(i..j).unwrap_or(&[]).iter().collect();
            let prev = if i > 0 { chars.get(i.saturating_sub(1)).copied() } else { None };
            if prev.is_some_and(|p| p.is_ascii_digit() || p == '.') || m != from {
                out.push_str(&m);
            } else {
                out.push_str(to);
            }
            i = j;
        } else {
            out.push(c);
            i = i.saturating_add(1);
        }
    }
    out
}
