//! cvt2d/eps.js (0.17.0): Encapsulated PostScript (.eps, and the PostScript inside an old Illustrator .ai) drawn as lines, Bezier
//! curves and fills. A small PostScript interpreter: operand stack, dictionary stack, procedures, the path and graphics-state
//! operators. It runs the file's own prolog, so the abbreviations an exporter defines (`/m {moveto} def …`) work. Skipped (and
//! counted): text, images, gradients, clipping, patterns, embedded fonts; line width and dash. Safety: capped steps and path size.
//!
//!   [`read_eps`] bytes → [`EpsResult`] `{ svg, notes, stats, empty }`, or the error "Not a PostScript / EPS file"
//!
//! The interpreter's values are dynamic ([`V`]) and follow the JS's coercions where a file can reach them (`to_number`, `String(x)`,
//! the abstract relational comparison, ToInt32 for the bit operators). Differences from the JS, all in programs the JS cannot run
//! to an end either: `arc` / `arcn` with an angle sweep beyond 1e9 degrees or not finite hang the JS (a `while` that never ends) and
//! are an error here; nesting of procedures running into each other deeper than 1000 is an error here (the JS runs out of stack at a
//! depth that depends on the engine); procedures in a file are read without a nesting limit (the JS overflows its stack at about
//! 10 000); `array` and `string` sizes beyond 2^24 are an error; `forall` over a dictionary walks the keys it had when it began;
//! `put` into an array beyond its length by more than a million places is ignored; an array made a procedure by `cvx` is copied.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
#![allow(
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::collapsible_if,
    clippy::indexing_slicing,
    clippy::wrong_self_convention,
    clippy::if_same_then_else
)]

use crate::cvt_svg::{Attrs, Canvas};
use cc_cad::js;
use cc_m3d::jsmath::JsMath;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MM: f64 = 25.4 / 72.0;
const MAX_STEPS: u64 = 6_000_000;
const MAX_ITEMS: usize = 120_000;
const MAX_DEPTH: usize = 1000;

fn r4(v: f64) -> f64 {
    js::round(v * 1e4) / 1e4
}
fn rs4(v: f64) -> String {
    js::num_to_string(r4(v))
}
type M6 = [f64; 6];
fn mmul(m: &M6, n: &M6) -> M6 {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}
fn tp(m: &M6, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
fn inv(m: &M6) -> M6 {
    let d0 = m[0] * m[3] - m[1] * m[2];
    let d = if d0 == 0.0 || d0.is_nan() { 1.0 } else { d0 };
    [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d]
}
fn hex2(v: f64) -> String {
    let x = js::max(0.0, js::min(255.0, js::round(v * 255.0)));
    if x.is_nan() { "NaN".to_string() } else { format!("{:02x}", x as u32) }
}
fn rgb(r: f64, g: f64, b: f64) -> String {
    format!("#{}{}{}", hex2(r), hex2(g), hex2(b))
}
fn clamp01(v: f64) -> f64 {
    let n = if v.is_nan() { 0.0 } else { v };
    js::max(0.0, js::min(1.0, n))
}
fn cmyk(c: f64, m: f64, y: f64, k: f64) -> String {
    rgb((1.0 - clamp01(c)) * (1.0 - clamp01(k)), (1.0 - clamp01(m)) * (1.0 - clamp01(k)), (1.0 - clamp01(y)) * (1.0 - clamp01(k)))
}

// ---------------------------------------------------------------- values

/// An insertion-ordered dictionary (a JS `Map` with string keys).
#[derive(Debug, Default)]
pub struct OMap {
    keys: Vec<String>,
    vals: HashMap<String, V>,
}
impl OMap {
    fn get(&self, k: &str) -> Option<V> {
        self.vals.get(k).cloned()
    }
    fn has(&self, k: &str) -> bool {
        self.vals.contains_key(k)
    }
    fn set(&mut self, k: &str, v: V) {
        if self.vals.insert(k.to_string(), v).is_none() {
            self.keys.push(k.to_string());
        }
    }
    fn delete(&mut self, k: &str) {
        if self.vals.remove(k).is_some() {
            self.keys.retain(|x| x != k);
        }
    }
    fn size(&self) -> usize {
        self.keys.len()
    }
}
type Dict = Rc<RefCell<OMap>>;
type List = Rc<RefCell<Vec<V>>>;

/// A PostScript value, as the JS holds it.
#[derive(Debug, Clone)]
pub enum V {
    Num(f64),
    Bool(bool),
    Null,
    Undef,
    Mark,
    /// `PSName(n, lit)`
    Name(Rc<str>, bool),
    /// a procedure `{ … }`
    Proc(List),
    /// a string (each char is one byte, 0 … 255)
    Str(Rc<str>),
    /// an array
    Arr(List),
    Dict(Dict),
    /// an operator (a JS function), by its name in systemdict
    Op(&'static str),
    /// the JS strings the interpreter pushes itself: 'FILE', 'SAVE'
    Text(&'static str),
}

enum E {
    Limit,
    Other,
}
type R = Result<(), E>;

fn new_list(v: Vec<V>) -> List {
    Rc::new(RefCell::new(v))
}

/// `Array.prototype.slice`-style index: ToIntegerOrInfinity, negative from the end, clamped to 0 … len.
fn rel_index(x: f64, len: usize) -> usize {
    let t = if x.is_nan() { 0.0 } else { x.trunc() };
    let l = len as f64;
    if t < 0.0 { js::max(l + t, 0.0) as usize } else { js::min(t, l) as usize }
}

/// ToInt32 as an i32.
fn to_i32(x: f64) -> i32 {
    js::int32(x) as i32
}

/// `parseFloat`.
fn parse_float(s: &str) -> f64 {
    crate::jsv::parse_float(s)
}

fn is_js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}')
}

fn to_js_string(v: &V, depth: usize) -> String {
    match v {
        V::Num(x) => js::num_to_string(*x),
        V::Bool(b) => b.to_string(),
        V::Null => "null".into(),
        V::Undef => "undefined".into(),
        V::Text(s) => (*s).to_string(),
        V::Arr(a) => {
            if depth > 40 {
                return String::new();
            }
            a.borrow()
                .iter()
                .map(|e| if matches!(e, V::Null | V::Undef) { String::new() } else { to_js_string(e, depth + 1) })
                .collect::<Vec<_>>()
                .join(",")
        }
        V::Dict(_) => "[object Map]".into(),
        V::Op(_) => "function () { [native code] }".into(),
        V::Str(_) | V::Name(..) | V::Proc(_) | V::Mark => "[object Object]".into(),
    }
}
fn js_string(v: &V) -> String {
    to_js_string(v, 0)
}
fn to_number(v: &V) -> f64 {
    match v {
        V::Num(x) => *x,
        V::Bool(b) => f64::from(u8::from(*b)),
        V::Null => 0.0,
        V::Undef => f64::NAN,
        V::Text(s) => js::str_to_number(s),
        V::Arr(_) => js::str_to_number(&js_string(v)),
        _ => f64::NAN,
    }
}
fn js_truthy(v: &V) -> bool {
    match v {
        V::Num(x) => *x != 0.0 && !x.is_nan(),
        V::Bool(b) => *b,
        V::Null | V::Undef => false,
        V::Text(s) => !s.is_empty(),
        _ => true,
    }
}
/// `k instanceof PSName ? k.n : String(k)`
fn key_of(k: &V) -> String {
    match k {
        V::Name(n, _) => n.to_string(),
        _ => js_string(k),
    }
}
/// A primitive of the relational comparison.
enum Prim {
    S(String),
    N(f64),
}
fn prim_of(v: &V) -> Prim {
    match v {
        V::Num(x) => Prim::N(*x),
        V::Bool(b) => Prim::N(f64::from(u8::from(*b))),
        V::Null => Prim::N(0.0),
        V::Undef => Prim::N(f64::NAN),
        _ => Prim::S(js_string(v)),
    }
}
fn prim_num(p: &Prim) -> f64 {
    match p {
        Prim::N(x) => *x,
        Prim::S(s) => js::str_to_number(s),
    }
}

fn as_text(v: &V) -> Option<String> {
    match v {
        V::Str(s) => Some(s.to_string()),
        V::Name(n, _) => Some(n.to_string()),
        V::Text(s) => Some((*s).to_string()),
        _ => None,
    }
}
fn strict_eq(a: &V, b: &V) -> bool {
    if let (Some(x), Some(y)) = (as_text(a), as_text(b)) {
        return x == y;
    }
    match (a, b) {
        (V::Num(x), V::Num(y)) => x == y,
        (V::Bool(x), V::Bool(y)) => x == y,
        (V::Null, V::Null) | (V::Undef, V::Undef) | (V::Mark, V::Mark) => true,
        (V::Arr(x), V::Arr(y)) | (V::Proc(x), V::Proc(y)) => Rc::ptr_eq(x, y),
        (V::Dict(x), V::Dict(y)) => Rc::ptr_eq(x, y),
        (V::Op(x), V::Op(y)) => x == y,
        _ => false,
    }
}
/// `a < b`, `a > b`, `a <= b`, `a >= b` (JS abstract relational comparison) for `which` in 0 … 3.
fn relational(a: &V, b: &V, which: u8) -> bool {
    let pa = match as_text(a) {
        Some(s) => Prim::S(s),
        None => prim_of(a),
    };
    let pb = match as_text(b) {
        Some(s) => Prim::S(s),
        None => prim_of(b),
    };
    if let (Prim::S(x), Prim::S(y)) = (&pa, &pb) {
        let (xu, yu): (Vec<char>, Vec<char>) = (x.chars().collect(), y.chars().collect());
        return match which {
            0 => xu < yu,
            1 => xu > yu,
            2 => xu <= yu,
            _ => xu >= yu,
        };
    }
    let (x, y) = (prim_num(&pa), prim_num(&pb));
    match which {
        0 => x < y,
        1 => x > y,
        2 => x <= y,
        _ => x >= y,
    }
}

#[derive(Clone)]
struct Gs {
    ctm: M6,
    color: String,
    fc: String,
    sc: String,
}
#[derive(Clone, Copy)]
enum Seg {
    M(f64, f64),
    L(f64, f64),
    C([f64; 6]),
    Z,
}

/// What `readEps` counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpsStats {
    pub strokes: u64,
    pub fills: u64,
    pub text: u64,
    pub images: u64,
    pub clips: u64,
    pub errors: u64,
    pub steps: u64,
}
/// What `readEps` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct EpsResult {
    pub svg: String,
    pub notes: Vec<String>,
    pub stats: EpsStats,
    pub empty: bool,
}

// ---------------------------------------------------------------- tokenizer

struct Tok<'a> {
    src: &'a [u8],
    i: usize,
}
fn is_ws(c: u8) -> bool {
    matches!(c, 32 | 10 | 13 | 9 | 12 | 0)
}
fn is_delim(c: u8) -> bool {
    matches!(c, 40 | 41 | 60 | 62 | 91 | 93 | 123 | 125 | 47 | 37)
}
fn latin(b: &[u8]) -> String {
    b.iter().map(|c| char::from(*c)).collect()
}
fn index_of(src: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    if pat.is_empty() || from > src.len() {
        return None;
    }
    let hay = src.get(from..)?;
    hay.windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}
/// `parseInt(s, radix)`.
fn parse_int_radix(s: &str, radix: f64) -> f64 {
    let mut r = to_i32(radix);
    let mut strip = true;
    if r != 0 {
        if !(2..=36).contains(&r) {
            return f64::NAN;
        }
        strip = r == 16;
    } else {
        r = 10;
    }
    let mut t = s;
    if strip && (t.starts_with("0x") || t.starts_with("0X")) {
        t = t.get(2..).unwrap_or("");
        r = 16;
    }
    let mut v = 0.0f64;
    let mut any = false;
    for c in t.chars() {
        let Some(d) = c.to_digit(36) else { break };
        if d as i32 >= r {
            break;
        }
        v = v * f64::from(r) + f64::from(d);
        any = true;
    }
    if any { v } else { f64::NAN }
}
/// `/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/`
fn is_number_word(w: &[u8]) -> bool {
    let d = |i: usize| w.get(i).is_some_and(u8::is_ascii_digit);
    let mut i = 0;
    if matches!(w.first(), Some(b'-' | b'+')) {
        i = 1;
    }
    if d(i) {
        while d(i) {
            i += 1;
        }
        if w.get(i) == Some(&b'.') {
            i += 1;
            while d(i) {
                i += 1;
            }
        }
    } else if w.get(i) == Some(&b'.') && d(i + 1) {
        i += 1;
        while d(i) {
            i += 1;
        }
    } else {
        return false;
    }
    if matches!(w.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(w.get(i), Some(b'-' | b'+')) {
            i += 1;
        }
        if !d(i) {
            return false;
        }
        while d(i) {
            i += 1;
        }
    }
    i == w.len()
}
fn js_str(bytes: &[u8]) -> String {
    latin(bytes)
}
fn nm(s: &str, lit: bool) -> V {
    V::Name(Rc::from(s), lit)
}

impl<'a> Tok<'a> {
    fn at(&self, i: usize) -> Option<u8> {
        self.src.get(i).copied()
    }
    /// `next()`: a token (a number, a string, a name) or None at the end.
    fn next(&mut self) -> Option<V> {
        let n = self.src.len();
        loop {
            while self.i < n && self.at(self.i).is_some_and(is_ws) {
                self.i += 1;
            }
            if self.i >= n {
                return None;
            }
            let c = self.at(self.i)?;
            if c == 37 {
                let from = self.i;
                let e1 = index_of(self.src, b"\n", from);
                let e2 = index_of(self.src, b"\r", from);
                let mut e = e1.map_or(-1i64, |x| x as i64);
                let e2i = e2.map_or(-1i64, |x| x as i64);
                if e < 0 || (e2i >= 0 && e2i < e) {
                    e = e2i;
                }
                let e = if e < 0 { n } else { e as usize };
                let line = self.src.get(from..e).unwrap_or(&[]);
                self.i = e;
                if let Some(count) = begin_count(line) {
                    if !contains(line, b"Lines") {
                        let target = (e as f64) + 1.0 + count;
                        self.i = if target >= n as f64 { n } else { target as usize };
                    }
                }
                continue;
            }
            if c == 40 {
                let mut depth = 1u32;
                let mut j = self.i + 1;
                let mut out = String::new();
                while j < n && depth > 0 {
                    let d = self.at(j)?;
                    if d == b'\\' {
                        let x = self.at(j + 1);
                        j += 2;
                        match x {
                            Some(b'n') => out.push('\n'),
                            Some(b'r') => out.push('\r'),
                            Some(b't') => out.push('\t'),
                            Some(o) if (b'0'..=b'7').contains(&o) => {
                                let mut oct = u32::from(o - b'0');
                                let mut len = 1;
                                while len < 3 && self.at(j).is_some_and(|q| (b'0'..=b'7').contains(&q)) {
                                    oct = oct * 8 + u32::from(self.at(j).unwrap_or(b'0') - b'0');
                                    j += 1;
                                    len += 1;
                                }
                                out.push(char::from((oct & 255) as u8));
                            }
                            Some(b'\n') => {}
                            Some(o) => out.push(char::from(o)),
                            None => out.push_str("undefined"),
                        }
                        continue;
                    }
                    if d == b'(' {
                        depth += 1;
                    } else if d == b')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    out.push(char::from(d));
                    j += 1;
                }
                self.i = j + 1;
                return Some(V::Str(Rc::from(out.as_str())));
            }
            if c == 60 {
                if self.at(self.i + 1) == Some(b'<') {
                    self.i += 2;
                    return Some(nm("<<", false));
                }
                if self.at(self.i + 1) == Some(b'~') {
                    let e = index_of(self.src, b"~>", self.i);
                    self.i = e.map_or(n, |x| x + 2);
                    return Some(V::Str(Rc::from("")));
                }
                let e = index_of(self.src, b">", self.i);
                let end = e.unwrap_or(n);
                let h: Vec<u8> =
                    self.src.get(self.i + 1..end).unwrap_or(&[]).iter().copied().filter(|b| !is_js_space(char::from(*b))).collect();
                self.i = e.map_or(n, |x| x + 1);
                let mut out = String::new();
                let mut k = 0;
                while k < h.len() {
                    let mut two: Vec<u8> = h.get(k..(k + 2).min(h.len())).unwrap_or(&[]).to_vec();
                    while two.len() < 2 {
                        two.push(b'0');
                    }
                    let (neg, digits): (bool, &[u8]) = match two.first() {
                        Some(b'-') => (true, two.get(1..).unwrap_or(&[])),
                        Some(b'+') => (false, two.get(1..).unwrap_or(&[])),
                        _ => (false, &two),
                    };
                    let mut v = 0i64;
                    for ch in digits {
                        let Some(dg) = char::from(*ch).to_digit(16) else { break };
                        v = v * 16 + i64::from(dg);
                    }
                    let code = (if neg { -v } else { v }).rem_euclid(65536) as u32;
                    out.push(char::from_u32(code).unwrap_or(' '));
                    k += 2;
                }
                return Some(V::Str(Rc::from(out.as_str())));
            }
            if c == 62 {
                if self.at(self.i + 1) == Some(b'>') {
                    self.i += 2;
                    return Some(nm(">>", false));
                }
                self.i += 1;
                continue;
            }
            if c == 91 {
                self.i += 1;
                return Some(nm("[", false));
            }
            if c == 93 {
                self.i += 1;
                return Some(nm("]", false));
            }
            if c == 123 {
                self.i += 1;
                return Some(nm("{", false));
            }
            if c == 125 {
                self.i += 1;
                return Some(nm("}", false));
            }
            if c == 41 {
                self.i += 1;
                continue;
            }
            let mut lit = false;
            let mut j = self.i;
            if c == 47 {
                lit = true;
                j += 1;
                if self.at(j) == Some(b'/') {
                    j += 1;
                }
            }
            let s0 = j;
            while j < n && !self.at(j).is_some_and(|q| is_ws(q) || is_delim(q)) {
                j += 1;
            }
            let w = self.src.get(s0..j).unwrap_or(&[]);
            self.i = j;
            if !lit {
                if is_number_word(w) {
                    return Some(V::Num(js::str_to_number(&js_str(w))));
                }
                if let Some(hash) = w.iter().position(|b| *b == b'#') {
                    let (a, rest) = (w.get(..hash).unwrap_or(&[]), w.get(hash + 1..).unwrap_or(&[]));
                    if !a.is_empty() && a.iter().all(u8::is_ascii_digit) && !rest.is_empty() && rest.iter().all(u8::is_ascii_alphanumeric) {
                        return Some(V::Num(parse_int_radix(&js_str(rest), js::str_to_number(&js_str(a)))));
                    }
                }
            }
            return Some(V::Name(Rc::from(js_str(w).as_str()), lit));
        }
    }
}
fn contains(hay: &[u8], pat: &[u8]) -> bool {
    index_of(hay, pat, 0).is_some()
}
/// `/^%%Begin(?:Binary|Data):\s*(\d+)…/`: the byte count of a binary section, when the comment line starts one.
fn begin_count(line: &[u8]) -> Option<f64> {
    let rest = line.strip_prefix(b"%%BeginBinary:").or_else(|| line.strip_prefix(b"%%BeginData:"))?;
    let mut i = 0;
    while rest.get(i).is_some_and(|c| is_js_space(char::from(*c))) {
        i += 1;
    }
    let s = i;
    while rest.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == s {
        return None;
    }
    Some(js::str_to_number(&js_str(rest.get(s..i)?)))
}

// ---------------------------------------------------------------- the interpreter

struct Ps {
    stack: Vec<V>,
    systemdict: Dict,
    userdict: Dict,
    dstack: Vec<Dict>,
    gs_stack: Vec<Gs>,
    gs: Gs,
    path: Vec<Seg>,
    start: Option<[f64; 2]>,
    cp: Option<[f64; 2]>,
    items: usize,
    exiting: bool,
    stopping: bool,
    stats: EpsStats,
    cv: Canvas,
    bb: Option<[f64; 4]>,
    depth: usize,
}

const OPS: &[&str] = &[
    "pop",
    "exch",
    "dup",
    "copy",
    "index",
    "roll",
    "clear",
    "count",
    "mark",
    "[",
    "<<",
    "cleartomark",
    "]",
    ">>",
    "counttomark",
    "add",
    "sub",
    "mul",
    "div",
    "idiv",
    "mod",
    "neg",
    "abs",
    "sqrt",
    "floor",
    "ceiling",
    "round",
    "truncate",
    "cvi",
    "cvr",
    "sin",
    "cos",
    "atan",
    "exp",
    "ln",
    "log",
    "max",
    "min",
    "true",
    "false",
    "null",
    "eq",
    "ne",
    "gt",
    "ge",
    "lt",
    "le",
    "and",
    "or",
    "not",
    "xor",
    "bitshift",
    "if",
    "ifelse",
    "repeat",
    "loop",
    "for",
    "exit",
    "forall",
    "exec",
    "stopped",
    "stop",
    "quit",
    "def",
    "store",
    "load",
    "known",
    "where",
    "dict",
    "begin",
    "end",
    "currentdict",
    "userdict",
    "systemdict",
    "globaldict",
    "statusdict",
    "bind",
    "readonly",
    "executeonly",
    "noaccess",
    "setglobal",
    "currentglobal",
    "array",
    "length",
    "aload",
    "astore",
    "get",
    "put",
    "getinterval",
    "string",
    "cvx",
    "cvlit",
    "cvn",
    "cvs",
    "type",
    "integertype",
    "currentfile",
    "readstring",
    "readhexstring",
    "closefile",
    "flush",
    "print",
    "=",
    "==",
    "pstack",
    "gsave",
    "grestore",
    "save",
    "restore",
    "grestoreall",
    "initgraphics",
    "newpath",
    "moveto",
    "lineto",
    "rmoveto",
    "rlineto",
    "curveto",
    "rcurveto",
    "closepath",
    "arc",
    "arcn",
    "arct",
    "arcto",
    "currentpoint",
    "flattenpath",
    "reversepath",
    "strokepath",
    "stroke",
    "fill",
    "eofill",
    "clip",
    "eoclip",
    "initclip",
    "clippath",
    "pathbbox",
    "rectfill",
    "rectstroke",
    "rectclip",
    "translate",
    "scale",
    "rotate",
    "concat",
    "matrix",
    "currentmatrix",
    "setmatrix",
    "defaultmatrix",
    "initmatrix",
    "transform",
    "itransform",
    "dtransform",
    "setrgbcolor",
    "setgray",
    "setcmykcolor",
    "sethsbcolor",
    "setcolorspace",
    "setcolor",
    "setlinewidth",
    "setlinecap",
    "setlinejoin",
    "setmiterlimit",
    "setdash",
    "setflat",
    "setoverprint",
    "currentlinewidth",
    "setstrokeadjust",
    "settransfer",
    "setscreen",
    "setcolortransfer",
    "setpagedevice",
    "findfont",
    "scalefont",
    "setfont",
    "selectfont",
    "makefont",
    "definefont",
    "show",
    "ashow",
    "widthshow",
    "awidthshow",
    "kshow",
    "xshow",
    "yshow",
    "xyshow",
    "charpath",
    "stringwidth",
    "image",
    "imagemask",
    "colorimage",
    "shfill",
    "showpage",
    "copypage",
    "erasepage",
    "usertime",
    "realtime",
    "rand",
    "srand",
    "product",
    "version",
    "languagelevel",
    "flushfile",
    "vmstatus",
    "setuserparams",
    "currentpagedevice",
    "currentcolorspace",
    "defineresource",
    "findresource",
    "resourcestatus",
    "undef",
    "countdictstack",
    "cleardictstack",
    "eexec",
    "m",
    "l",
    "L",
    "c",
    "C",
    "v",
    "V",
    "y",
    "Y",
    "h",
    "H",
    "f",
    "F",
    "S",
    "s",
    "B",
    "b",
    "n",
    "N",
    "q",
    "Q",
    "W",
    "w",
    "j",
    "J",
    "M",
    "d",
    "k",
    "K",
    "g",
    "G",
    "Xa",
    "XA",
    "Xk",
    "XK",
    "Lb",
    "Ln",
    "LB",
    "Ap",
    "u",
    "U",
    "*u",
    "*U",
    "Xu",
    "XU",
    "Z",
    "O",
    "R",
    "XR",
];

impl Ps {
    fn num(v: &V) -> Result<f64, E> {
        match v {
            V::Num(x) => Ok(*x),
            _ => Err(E::Other),
        }
    }
    fn pop_n(&mut self, k: usize) -> Result<Vec<V>, E> {
        if self.stack.len() < k {
            return Err(E::Other);
        }
        let at = self.stack.len() - k;
        Ok(self.stack.split_off(at))
    }
    fn pop1(&mut self) -> Result<V, E> {
        self.stack.pop().ok_or(E::Other)
    }
    fn pop2(&mut self) -> Result<(V, V), E> {
        let mut v = self.pop_n(2)?;
        let b = v.pop().ok_or(E::Other)?;
        let a = v.pop().ok_or(E::Other)?;
        Ok((a, b))
    }
    fn pop_nums(&mut self, k: usize) -> Result<Vec<f64>, E> {
        self.pop_n(k)?.iter().map(Self::num).collect()
    }
    fn push_num(&mut self, x: f64) {
        self.stack.push(V::Num(x));
    }
    fn new_path(&mut self) {
        self.path.clear();
        self.start = None;
        self.cp = None;
    }
    fn push_pt(&mut self, kind: char, x: f64, y: f64) {
        let [dx, dy] = tp(&self.gs.ctm, x, y);
        self.path.push(if kind == 'M' { Seg::M(dx, dy) } else { Seg::L(dx, dy) });
        self.cp = Some([dx, dy]);
        if kind == 'M' {
            self.start = Some([dx, dy]);
        }
    }
    fn dpath(&self) -> String {
        let mut d = String::new();
        for s in &self.path {
            match s {
                Seg::M(x, y) => d.push_str(&format!("M{} {}", rs4(x * MM), rs4(-y * MM))),
                Seg::L(x, y) => d.push_str(&format!("L{} {}", rs4(x * MM), rs4(-y * MM))),
                Seg::C(c) => {
                    d.push('C');
                    let parts: Vec<String> =
                        [0usize, 2, 4].iter().map(|k| format!("{} {}", rs4(c[*k] * MM), rs4(-c[*k + 1] * MM))).collect();
                    d.push_str(&parts.join(" "));
                }
                Seg::Z => d.push('Z'),
            }
        }
        d
    }
    fn paint(&mut self, fill: bool, rule: &str) {
        if self.path.is_empty() || self.items > MAX_ITEMS {
            return;
        }
        let d = self.dpath();
        self.items += 1;
        if fill {
            let a = Attrs { stroke: None, fill: Some(self.gs.fc.clone()), rule: Some(rule.to_string()) };
            self.cv.raw_path("Fills", &d, &a);
            self.stats.fills += 1;
        } else {
            let a = Attrs { stroke: Some(self.gs.sc.clone()), fill: None, rule: None };
            self.cv.raw_path("Lines", &d, &a);
            self.stats.strokes += 1;
        }
    }
    fn do_arc(&mut self, x: f64, y: f64, r: f64, a0: f64, a1: f64, ccw: bool) -> R {
        let mut sweep = a1 - a0;
        if sweep.is_infinite() || sweep.abs() > 1e9 {
            return Err(E::Other);
        }
        if ccw {
            while sweep < 0.0 {
                sweep += 360.0;
            }
            if sweep == 0.0 && a1 != a0 {
                sweep = 360.0;
            }
        } else {
            while sweep > 0.0 {
                sweep -= 360.0;
            }
        }
        let n = js::max(1.0, (sweep.abs() / 90.0).ceil());
        if n.is_nan() {
            return Ok(());
        }
        let n = n as usize;
        let da = sweep / n as f64 * std::f64::consts::PI / 180.0;
        let k = 4.0 / 3.0 * (da / 4.0).jtan();
        let mut segs: Vec<[[f64; 2]; 4]> = Vec::with_capacity(n);
        for i in 0..n {
            let aa = a0 * std::f64::consts::PI / 180.0 + i as f64 * da;
            let bb = aa + da;
            let p0 = [x + r * aa.jcos(), y + r * aa.jsin()];
            let p3 = [x + r * bb.jcos(), y + r * bb.jsin()];
            let p1 = [p0[0] - k * r * aa.jsin(), p0[1] + k * r * aa.jcos()];
            let p2 = [p3[0] + k * r * bb.jsin(), p3[1] - k * r * bb.jcos()];
            segs.push([p0, p1, p2, p3]);
        }
        let Some(first) = segs.first() else { return Ok(()) };
        let p00 = first[0];
        if self.cp.is_some() {
            self.push_pt('L', p00[0], p00[1]);
        } else {
            self.push_pt('M', p00[0], p00[1]);
        }
        for s in &segs {
            let a = tp(&self.gs.ctm, s[1][0], s[1][1]);
            let b = tp(&self.gs.ctm, s[2][0], s[2][1]);
            let c = tp(&self.gs.ctm, s[3][0], s[3][1]);
            self.path.push(Seg::C([a[0], a[1], b[0], b[1], c[0], c[1]]));
            self.cp = Some(c);
        }
        Ok(())
    }
    fn lookup(&self, name: &str) -> Option<V> {
        for d in self.dstack.iter().rev() {
            let d = d.borrow();
            if d.has(name) {
                return d.get(name);
            }
        }
        None
    }
    fn user_cp(&self) -> Result<[f64; 2], E> {
        let cp = self.cp.ok_or(E::Other)?;
        Ok(tp(&inv(&self.gs.ctm), cp[0], cp[1]))
    }
    fn run_items(&mut self, items: &List) -> R {
        if self.depth >= MAX_DEPTH {
            return Err(E::Other);
        }
        self.depth += 1;
        let mut k = 0usize;
        let res = loop {
            let it = items.borrow().get(k).cloned();
            let Some(it) = it else { break Ok(()) };
            if let Err(e) = self.run(&it) {
                break Err(e);
            }
            if self.exiting || self.stopping {
                break Ok(());
            }
            k += 1;
        };
        self.depth -= 1;
        res
    }
    fn exec(&mut self, v: &V) -> R {
        match v {
            V::Proc(p) => self.run_items(p),
            V::Name(_, false) => self.run(v),
            V::Op(f) => self.call(f),
            _ => {
                self.stack.push(v.clone());
                Ok(())
            }
        }
    }
    fn run(&mut self, tok: &V) -> R {
        self.stats.steps += 1;
        if self.stats.steps > MAX_STEPS {
            return Err(E::Limit);
        }
        if let V::Name(n, lit) = tok {
            if *lit {
                self.stack.push(tok.clone());
                return Ok(());
            }
            let v = self.lookup(n);
            match v {
                None | Some(V::Undef) => {
                    self.stats.errors += 1;
                }
                Some(V::Op(f)) => match self.call(f) {
                    Err(E::Limit) => return Err(E::Limit),
                    Err(E::Other) => self.stats.errors += 1,
                    Ok(()) => {}
                },
                Some(V::Proc(p)) => return self.run_items(&p),
                Some(other) => self.stack.push(other),
            }
            return Ok(());
        }
        self.stack.push(tok.clone());
        Ok(())
    }
    fn set_both(&mut self, c: String) {
        self.gs.color = c.clone();
        self.gs.fc = c.clone();
        self.gs.sc = c;
    }
    fn to_mark(&mut self) -> Result<Vec<V>, E> {
        let i = self.stack.iter().rposition(|v| matches!(v, V::Mark)).ok_or(E::Other)?;
        let mut t = self.stack.split_off(i);
        t.remove(0);
        Ok(t)
    }
    fn m6(v: &V) -> M6 {
        if let V::Arr(a) = v {
            let a = a.borrow();
            if a.len() == 6 {
                let mut m = [0.0; 6];
                for (k, x) in a.iter().enumerate() {
                    if let Some(s) = m.get_mut(k) {
                        *s = to_number(x);
                    }
                }
                return m;
            }
        }
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    }
    fn cur6(&mut self, v: &[f64], kind: char) -> R {
        let cp = self.cp.ok_or(E::Other)?;
        let g = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
        let ctm = self.gs.ctm;
        let a = if kind == 'v' { cp } else { tp(&ctm, g(0), g(1)) };
        let e = if kind == 'y' {
            tp(&ctm, g(2), g(3))
        } else if kind == 'v' {
            tp(&ctm, g(2), g(3))
        } else {
            tp(&ctm, g(4), g(5))
        };
        let b = if kind == 'y' {
            e
        } else if kind == 'v' {
            tp(&ctm, g(0), g(1))
        } else {
            tp(&ctm, g(2), g(3))
        };
        self.path.push(Seg::C([a[0], a[1], b[0], b[1], e[0], e[1]]));
        self.cp = Some(e);
        Ok(())
    }
    fn done_close(&mut self) {
        if !self.path.is_empty() {
            self.path.push(Seg::Z);
            if let Some(s) = self.start {
                self.cp = Some(s);
            }
        }
    }
    fn rect_path(&mut self, v: &[f64]) {
        let g = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
        let (x, y, w, h) = (g(0), g(1), g(2), g(3));
        self.new_path();
        self.push_pt('M', x, y);
        self.push_pt('L', x + w, y);
        self.push_pt('L', x + w, y + h);
        self.push_pt('L', x, y + h);
        self.path.push(Seg::Z);
    }
    fn save_gs(&self) -> Gs {
        self.gs.clone()
    }
    fn restore_gs(&mut self, g: &Gs) {
        self.gs.ctm = g.ctm;
        self.gs.color = g.color.clone();
        self.gs.fc = g.fc.clone();
        self.gs.sc = g.sc.clone();
    }
    /// Run an operator.
    fn call(&mut self, name: &str) -> R {
        match name {
            "pop" => {
                self.pop_n(1)?;
            }
            "exch" => {
                let (a, b) = self.pop2()?;
                self.stack.push(b);
                self.stack.push(a);
            }
            "dup" => {
                let a = self.pop1()?;
                self.stack.push(a.clone());
                self.stack.push(a);
            }
            "copy" => {
                let n = Self::num(&self.pop1()?)?;
                if n > 0.0 {
                    let from = rel_index(self.stack.len() as f64 - n, self.stack.len());
                    let s: Vec<V> = self.stack.get(from..).unwrap_or(&[]).to_vec();
                    self.stack.extend(s);
                }
            }
            "index" => {
                let n = Self::num(&self.pop1()?)?;
                let i = self.stack.len() as f64 - 1.0 - n;
                let v = if i >= 0.0 && i.trunc() == i { self.stack.get(i as usize).cloned().unwrap_or(V::Undef) } else { V::Undef };
                self.stack.push(v);
            }
            "roll" => {
                let (nv, jv) = self.pop2()?;
                let (n, j0) = (to_number(&nv), to_number(&jv));
                if n <= 0.0 || n > self.stack.len() as f64 {
                    return Ok(());
                }
                let len = self.stack.len();
                let start = rel_index(len as f64 - n, len);
                let cnt = if n.is_nan() { 0 } else { (n.trunc() as usize).min(len - start) };
                let part: Vec<V> = self.stack.drain(start..start + cnt).collect();
                let j = ((j0 % n) + n) % n;
                let a = rel_index(n - j, part.len());
                let e = rel_index(n - j, part.len());
                self.stack.extend(part.get(a..).unwrap_or(&[]).iter().cloned());
                self.stack.extend(part.get(..e).unwrap_or(&[]).iter().cloned());
            }
            "clear" => self.stack.clear(),
            "count" => {
                let n = self.stack.len() as f64;
                self.push_num(n);
            }
            "mark" | "[" | "<<" => self.stack.push(V::Mark),
            "cleartomark" => {
                while let Some(v) = self.stack.pop() {
                    if matches!(v, V::Mark) {
                        break;
                    }
                }
            }
            "]" => {
                let a = self.to_mark()?;
                self.stack.push(V::Arr(new_list(a)));
            }
            ">>" => {
                let a = self.to_mark()?;
                let mut m = OMap::default();
                let mut k = 0;
                while k + 1 < a.len() {
                    m.set(&key_of(a.get(k).unwrap_or(&V::Undef)), a.get(k + 1).cloned().unwrap_or(V::Undef));
                    k += 2;
                }
                self.stack.push(V::Dict(Rc::new(RefCell::new(m))));
            }
            "counttomark" => {
                let i = self.stack.iter().rposition(|v| matches!(v, V::Mark));
                let n = i.map_or(0.0, |i| (self.stack.len() - i - 1) as f64);
                self.push_num(n);
            }
            "add" | "sub" | "mul" | "div" | "idiv" | "mod" => {
                let (a, b) = self.pop2()?;
                let (a, b) = (Self::num(&a)?, Self::num(&b)?);
                self.push_num(match name {
                    "add" => a + b,
                    "sub" => a - b,
                    "mul" => a * b,
                    "div" => a / b,
                    "idiv" => (a / b).trunc(),
                    _ => a % b,
                });
            }
            "neg" | "abs" | "sqrt" | "floor" | "ceiling" | "round" | "truncate" | "ln" | "log" => {
                let a = Self::num(&self.pop1()?)?;
                self.push_num(match name {
                    "neg" => -a,
                    "abs" => a.abs(),
                    "sqrt" => a.sqrt(),
                    "floor" => a.floor(),
                    "ceiling" => a.ceil(),
                    "round" => js::round(a),
                    "truncate" => a.trunc(),
                    "ln" => a.ln(),
                    _ => a.log10(),
                });
            }
            "cvi" | "cvr" => {
                let v = self.pop1()?;
                let r = match &v {
                    V::Num(x) => {
                        if name == "cvi" {
                            x.trunc()
                        } else {
                            *x
                        }
                    }
                    V::Str(s) => {
                        let p = parse_float(s);
                        let p = if name == "cvi" { p.trunc() } else { p };
                        if p == 0.0 || p.is_nan() { 0.0 } else { p }
                    }
                    _ => 0.0,
                };
                self.push_num(r);
            }
            "sin" => {
                let a = Self::num(&self.pop1()?)?;
                self.push_num((a * std::f64::consts::PI / 180.0).jsin());
            }
            "cos" => {
                let a = Self::num(&self.pop1()?)?;
                self.push_num((a * std::f64::consts::PI / 180.0).jcos());
            }
            "atan" => {
                let (a, b) = self.pop2()?;
                let (a, b) = (Self::num(&a)?, Self::num(&b)?);
                let mut d = a.jatan2(b) * 180.0 / std::f64::consts::PI;
                if d < 0.0 {
                    d += 360.0;
                }
                self.push_num(d);
            }
            "exp" => {
                let (a, b) = self.pop2()?;
                let (a, b) = (Self::num(&a)?, Self::num(&b)?);
                self.push_num(a.jpow(b));
            }
            "max" | "min" => {
                let (a, b) = self.pop2()?;
                let (a, b) = (to_number(&a), to_number(&b));
                self.push_num(if name == "max" { js::max(a, b) } else { js::min(a, b) });
            }
            "true" => self.stack.push(V::Bool(true)),
            "false" => self.stack.push(V::Bool(false)),
            "null" => self.stack.push(V::Null),
            "eq" | "ne" => {
                let (a, b) = self.pop2()?;
                let e = strict_eq(&a, &b);
                self.stack.push(V::Bool(if name == "eq" { e } else { !e }));
            }
            "lt" | "gt" | "le" | "ge" => {
                let (a, b) = self.pop2()?;
                let w = match name {
                    "lt" => 0,
                    "gt" => 1,
                    "le" => 2,
                    _ => 3,
                };
                self.stack.push(V::Bool(relational(&a, &b, w)));
            }
            "and" | "or" | "xor" => {
                let (a, b) = self.pop2()?;
                let r = if let V::Bool(x) = a {
                    match name {
                        "and" => {
                            if x {
                                b
                            } else {
                                V::Bool(false)
                            }
                        }
                        "or" => {
                            if x {
                                V::Bool(true)
                            } else {
                                b
                            }
                        }
                        _ => V::Bool(!matches!(b, V::Bool(y) if y == x)),
                    }
                } else {
                    let (x, y) = (to_i32(to_number(&a)), to_i32(to_number(&b)));
                    V::Num(f64::from(match name {
                        "and" => x & y,
                        "or" => x | y,
                        _ => x ^ y,
                    }))
                };
                self.stack.push(r);
            }
            "not" => {
                let a = self.pop1()?;
                self.stack.push(match a {
                    V::Bool(x) => V::Bool(!x),
                    other => V::Num(f64::from(!to_i32(to_number(&other)))),
                });
            }
            "bitshift" => {
                let (a, b) = self.pop2()?;
                let (x, y) = (to_i32(to_number(&a)), to_number(&b));
                let sh = |n: f64| (js::int32(n) as i64).rem_euclid(32) as u32;
                let r = if y >= 0.0 { x.wrapping_shl(sh(y)) } else { x >> sh(-y) };
                self.push_num(f64::from(r));
            }
            "if" => {
                let (c, p) = self.pop2()?;
                if matches!(c, V::Bool(true)) {
                    self.exec(&p)?;
                }
            }
            "ifelse" => {
                let mut v = self.pop_n(3)?;
                let q = v.pop().ok_or(E::Other)?;
                let p = v.pop().ok_or(E::Other)?;
                let c = v.pop().ok_or(E::Other)?;
                self.exec(if matches!(c, V::Bool(true)) { &p } else { &q })?;
            }
            "repeat" => {
                let (nv, p) = self.pop2()?;
                let n = to_number(&nv);
                let mut k = 0.0;
                while k < n {
                    self.exec(&p)?;
                    if self.exiting {
                        self.exiting = false;
                        break;
                    }
                    if self.stopping {
                        break;
                    }
                    k += 1.0;
                }
            }
            "loop" => {
                let p = self.pop1()?;
                for _ in 0..1_000_000 {
                    self.exec(&p)?;
                    if self.exiting {
                        self.exiting = false;
                        break;
                    }
                    if self.stopping {
                        break;
                    }
                }
            }
            "for" => {
                let mut v = self.pop_n(4)?;
                let p = v.pop().ok_or(E::Other)?;
                let cv = v.pop().ok_or(E::Other)?;
                let bv = v.pop().ok_or(E::Other)?;
                let av = v.pop().ok_or(E::Other)?;
                if !js_truthy(&bv) {
                    return Ok(());
                }
                let (b, c) = (to_number(&bv), to_number(&cv));
                let mut cur = av;
                loop {
                    let x = to_number(&cur);
                    if !(if b > 0.0 { x <= c } else { x >= c }) {
                        break;
                    }
                    self.stack.push(cur.clone());
                    self.exec(&p)?;
                    if self.exiting {
                        self.exiting = false;
                        break;
                    }
                    if self.stopping {
                        break;
                    }
                    cur = V::Num(to_number(&cur) + b);
                }
            }
            "exit" => self.exiting = true,
            "forall" => {
                let (o, p) = self.pop2()?;
                match &o {
                    V::Dict(d) => {
                        let keys: Vec<String> = d.borrow().keys.clone();
                        for k in keys {
                            let val = d.borrow().get(&k);
                            let Some(val) = val else { continue };
                            self.stack.push(V::Name(Rc::from(k.as_str()), true));
                            self.stack.push(val);
                            self.exec(&p)?;
                            if self.exiting {
                                self.exiting = false;
                                break;
                            }
                        }
                    }
                    V::Arr(a) => {
                        let mut k = 0usize;
                        loop {
                            let v = a.borrow().get(k).cloned();
                            let Some(v) = v else { break };
                            self.stack.push(v);
                            self.exec(&p)?;
                            if self.exiting {
                                self.exiting = false;
                                break;
                            }
                            if self.stopping {
                                break;
                            }
                            k += 1;
                        }
                    }
                    V::Str(s) => {
                        for c in s.chars() {
                            self.push_num(f64::from(c as u32));
                            self.exec(&p)?;
                            if self.exiting {
                                self.exiting = false;
                                break;
                            }
                            if self.stopping {
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
            "exec" => {
                let v = self.pop1()?;
                self.exec(&v)?;
            }
            "stopped" => {
                let p = self.pop1()?;
                let mut bad = self.exec(&p).is_err();
                if self.stopping {
                    self.stopping = false;
                    bad = true;
                }
                self.stack.push(V::Bool(bad));
            }
            "stop" | "quit" => self.stopping = true,
            "def" => {
                let (k, v) = self.pop2()?;
                let key = match &k {
                    V::Name(n, _) => n.to_string(),
                    V::Str(s) => s.to_string(),
                    other => js_string(other),
                };
                if let Some(d) = self.dstack.last() {
                    d.borrow_mut().set(&key, v);
                }
            }
            "store" => {
                let (k, v) = self.pop2()?;
                let n = key_of(&k);
                for d in self.dstack.iter().rev() {
                    if d.borrow().has(&n) {
                        d.borrow_mut().set(&n, v);
                        return Ok(());
                    }
                }
                if let Some(d) = self.dstack.last() {
                    d.borrow_mut().set(&n, v);
                }
            }
            "load" => {
                let k = self.pop1()?;
                let found = match &k {
                    V::Name(n, _) => self.lookup(n),
                    V::Text(t) => self.lookup(t),
                    _ => None,
                };
                self.stack.push(found.unwrap_or(V::Undef));
            }
            "known" => {
                let (d, k) = self.pop2()?;
                let r = matches!(&d, V::Dict(m) if m.borrow().has(&key_of(&k)));
                self.stack.push(V::Bool(r));
            }
            "where" => {
                let k = self.pop1()?;
                let n = key_of(&k);
                for d in self.dstack.iter().rev() {
                    if d.borrow().has(&n) {
                        let d = d.clone();
                        self.stack.push(V::Dict(d));
                        self.stack.push(V::Bool(true));
                        return Ok(());
                    }
                }
                self.stack.push(V::Bool(false));
            }
            "dict" => {
                self.pop_n(1)?;
                self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default()))));
            }
            "begin" => {
                let d = self.pop1()?;
                self.dstack.push(if let V::Dict(m) = d { m } else { Rc::new(RefCell::new(OMap::default())) });
            }
            "end" => {
                if self.dstack.len() > 2 {
                    self.dstack.pop();
                }
            }
            "currentdict" => {
                if let Some(d) = self.dstack.last() {
                    let d = d.clone();
                    self.stack.push(V::Dict(d));
                }
            }
            "userdict" | "globaldict" => {
                let d = self.userdict.clone();
                self.stack.push(V::Dict(d));
            }
            "systemdict" => {
                let d = self.systemdict.clone();
                self.stack.push(V::Dict(d));
            }
            "statusdict" => self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default())))),
            "bind" | "readonly" | "executeonly" | "noaccess" | "cvlit" | "integertype" | "flush" | "pstack" | "flattenpath"
            | "reversepath" | "strokepath" | "initclip" | "H" | "W" | "LB" | "Ap" | "u" | "U" | "*u" | "*U" | "Xu" | "XU" | "Z"
            | "showpage" | "copypage" | "erasepage" | "eexec" => {}
            "setglobal" | "closefile" | "print" | "=" | "==" | "srand" | "flushfile" | "setuserparams" | "setcolorspace"
            | "setlinewidth" | "setlinecap" | "setlinejoin" | "setmiterlimit" | "setflat" | "setoverprint" | "setstrokeadjust"
            | "settransfer" | "setpagedevice" | "setfont" | "show" | "sethsbcolor" | "w" | "j" | "J" | "M" | "Ln" | "O" | "R" | "XR"
            | "rectclip" => {
                match name {
                    "show" => {
                        self.pop_n(1)?;
                        self.stats.text += 1;
                        return Ok(());
                    }
                    "rectclip" => {
                        self.pop_n(4)?;
                        self.stats.clips += 1;
                        return Ok(());
                    }
                    "sethsbcolor" => {
                        self.pop_n(3)?;
                        return Ok(());
                    }
                    _ => {}
                }
                self.pop_n(1)?;
            }
            "currentglobal" => self.stack.push(V::Bool(false)),
            "array" => {
                let n = Self::num(&self.pop1()?)?;
                if !(n >= 0.0 && n.trunc() == n && n < 16_777_216.0) {
                    return Err(E::Other);
                }
                self.stack.push(V::Arr(new_list(vec![V::Null; n as usize])));
            }
            "length" => {
                let a = self.pop1()?;
                let n = match &a {
                    V::Arr(l) => l.borrow().len(),
                    V::Str(s) => s.chars().count(),
                    V::Dict(d) => d.borrow().size(),
                    _ => 0,
                };
                self.push_num(n as f64);
            }
            "aload" => {
                let a = self.pop1()?;
                if let V::Arr(l) = &a {
                    let items = l.borrow().clone();
                    self.stack.extend(items);
                    self.stack.push(a.clone());
                }
            }
            "astore" => {
                let a = self.pop1()?;
                match &a {
                    V::Arr(l) => {
                        let len = l.borrow().len();
                        let v = self.pop_n(len)?;
                        {
                            let mut lb = l.borrow_mut();
                            for (k, x) in v.into_iter().enumerate() {
                                if let Some(s) = lb.get_mut(k) {
                                    *s = x;
                                }
                            }
                        }
                        self.stack.push(a.clone());
                    }
                    V::Null | V::Undef => return Err(E::Other),
                    _ => self.stack.push(a.clone()),
                }
            }
            "get" => {
                let (a, i) = self.pop2()?;
                let r = match &a {
                    V::Dict(d) => d.borrow().get(&key_of(&i)).unwrap_or(V::Undef),
                    V::Arr(l) => match &i {
                        V::Num(x) if *x >= 0.0 && x.trunc() == *x => l.borrow().get(*x as usize).cloned().unwrap_or(V::Undef),
                        _ => V::Undef,
                    },
                    V::Str(s) => {
                        let idx = to_number(&i);
                        let idx = if idx.is_nan() { 0.0 } else { idx.trunc() };
                        let code =
                            if idx >= 0.0 { s.chars().nth(idx as usize).map_or(f64::NAN, |c| f64::from(c as u32)) } else { f64::NAN };
                        V::Num(code)
                    }
                    _ => V::Null,
                };
                self.stack.push(r);
            }
            "put" => {
                let mut v = self.pop_n(3)?;
                let val = v.pop().ok_or(E::Other)?;
                let i = v.pop().ok_or(E::Other)?;
                let a = v.pop().ok_or(E::Other)?;
                match &a {
                    V::Dict(d) => d.borrow_mut().set(&key_of(&i), val),
                    V::Arr(l) => {
                        if let V::Num(x) = i {
                            if x >= 0.0 && x.trunc() == x {
                                let k = x as usize;
                                let mut lb = l.borrow_mut();
                                if k < lb.len() {
                                    if let Some(s) = lb.get_mut(k) {
                                        *s = val;
                                    }
                                } else if k <= lb.len() + 1_000_000 {
                                    lb.resize(k, V::Undef);
                                    lb.push(val);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            "getinterval" => {
                let mut v = self.pop_n(3)?;
                let n = v.pop().ok_or(E::Other)?;
                let i = v.pop().ok_or(E::Other)?;
                let a = v.pop().ok_or(E::Other)?;
                let (iv, nv) = (to_number(&i), to_number(&n));
                let r = match &a {
                    V::Arr(l) => {
                        let l = l.borrow();
                        let s = rel_index(iv, l.len());
                        let e = rel_index(iv + nv, l.len());
                        V::Arr(new_list(if e > s { l.get(s..e).unwrap_or(&[]).to_vec() } else { Vec::new() }))
                    }
                    V::Str(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let st = rel_index(iv, chars.len());
                        let cnt = if nv.is_nan() { 0.0 } else { js::max(0.0, js::min(nv.trunc(), (chars.len() - st) as f64)) } as usize;
                        V::Str(Rc::from(chars.get(st..st + cnt).unwrap_or(&[]).iter().collect::<String>().as_str()))
                    }
                    _ => a.clone(),
                };
                self.stack.push(r);
            }
            "string" => {
                let n = Self::num(&self.pop1()?)?;
                let c = js::min(n, 65536.0);
                if c <= -1.0 {
                    return Err(E::Other);
                }
                let cnt = if c.is_nan() { 0 } else { c.trunc() as usize };
                self.stack.push(V::Str(Rc::from(" ".repeat(cnt).as_str())));
            }
            "cvx" => {
                let a = self.pop1()?;
                self.stack.push(match &a {
                    V::Arr(l) => V::Proc(new_list(l.borrow().clone())),
                    V::Name(n, _) => V::Name(n.clone(), false),
                    _ => a.clone(),
                });
            }
            "cvn" => {
                let a = self.pop1()?;
                let s = match &a {
                    V::Str(s) => s.to_string(),
                    other => js_string(other),
                };
                self.stack.push(V::Name(Rc::from(s.as_str()), true));
            }
            "cvs" => {
                let (_, s) = self.pop2()?;
                let t = match &s {
                    V::Str(x) => x.to_string(),
                    other => js_string(other),
                };
                self.stack.push(V::Str(Rc::from(t.as_str())));
            }
            "type" => {
                let a = self.pop1()?;
                let t = match &a {
                    V::Num(x) => {
                        if x.is_finite() && x.trunc() == *x {
                            "integertype"
                        } else {
                            "realtype"
                        }
                    }
                    V::Bool(_) => "booleantype",
                    V::Proc(_) | V::Arr(_) => "arraytype",
                    V::Str(_) => "stringtype",
                    V::Dict(_) => "dicttype",
                    _ => "nametype",
                };
                self.stack.push(nm(t, false));
            }
            "currentfile" => self.stack.push(V::Text("FILE")),
            "readstring" | "readhexstring" => {
                self.pop_n(2)?;
                self.stack.push(V::Str(Rc::from("")));
                self.stack.push(V::Bool(false));
            }
            "gsave" => {
                let g = self.save_gs();
                self.gs_stack.push(g);
            }
            "grestore" => {
                if let Some(g) = self.gs_stack.pop() {
                    self.restore_gs(&g);
                }
            }
            "save" => {
                let g = self.save_gs();
                self.gs_stack.push(g);
                self.stack.push(V::Text("SAVE"));
            }
            "restore" => {
                self.pop_n(1)?;
                if let Some(g) = self.gs_stack.pop() {
                    self.restore_gs(&g);
                }
            }
            "grestoreall" => {
                while self.gs_stack.len() > 1 {
                    self.gs_stack.pop();
                }
                if let Some(g) = self.gs_stack.first().cloned() {
                    self.gs.ctm = g.ctm;
                    self.gs.color = g.color;
                }
            }
            "initgraphics" => {
                self.gs.ctm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                self.set_both("#000000".into());
            }
            "newpath" | "n" | "N" => self.new_path(),
            "moveto" | "m" | "lineto" | "l" | "L" => {
                let v = self.pop_nums(2)?;
                let (x, y) = (v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN));
                self.push_pt(if matches!(name, "moveto" | "m") { 'M' } else { 'L' }, x, y);
            }
            "rmoveto" | "rlineto" => {
                let v = self.pop_nums(2)?;
                let [ux, uy] = self.user_cp()?;
                self.push_pt(
                    if name == "rmoveto" { 'M' } else { 'L' },
                    ux + v.first().copied().unwrap_or(f64::NAN),
                    uy + v.get(1).copied().unwrap_or(f64::NAN),
                );
            }
            "curveto" => {
                let v = self.pop_nums(6)?;
                self.cp.ok_or(E::Other)?;
                let g = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
                let ctm = self.gs.ctm;
                let (a, b, c) = (tp(&ctm, g(0), g(1)), tp(&ctm, g(2), g(3)), tp(&ctm, g(4), g(5)));
                self.path.push(Seg::C([a[0], a[1], b[0], b[1], c[0], c[1]]));
                self.cp = Some(c);
            }
            "rcurveto" => {
                let v = self.pop_nums(6)?;
                let [ux, uy] = self.user_cp()?;
                let g = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
                let ctm = self.gs.ctm;
                let (a, b, c) = (tp(&ctm, ux + g(0), uy + g(1)), tp(&ctm, ux + g(2), uy + g(3)), tp(&ctm, ux + g(4), uy + g(5)));
                self.path.push(Seg::C([a[0], a[1], b[0], b[1], c[0], c[1]]));
                self.cp = Some(c);
            }
            "closepath" | "h" => self.done_close(),
            "arc" | "arcn" => {
                let v = self.pop_nums(5)?;
                let g = |i: usize| v.get(i).copied().unwrap_or(f64::NAN);
                self.do_arc(g(0), g(1), g(2), g(3), g(4), name == "arc")?;
            }
            "arct" => {
                let v = self.pop_nums(5)?;
                self.push_pt('L', v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN));
            }
            "arcto" => {
                let v = self.pop_nums(5)?;
                self.push_pt('L', v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN));
                for _ in 0..4 {
                    self.push_num(0.0);
                }
            }
            "currentpoint" => {
                let [x, y] = self.user_cp()?;
                self.push_num(x);
                self.push_num(y);
            }
            "stroke" | "S" => {
                self.paint(false, "");
                self.new_path();
            }
            "fill" | "f" | "F" => {
                self.paint(true, "nonzero");
                self.new_path();
            }
            "eofill" => {
                self.paint(true, "evenodd");
                self.new_path();
            }
            "clip" | "eoclip" | "q" | "Q" => self.stats.clips += 1,
            "clippath" => {
                self.new_path();
                let (a, b) = self.bb.map_or((0.0, 0.0), |b| (b[0], b[1]));
                let (c, d) = self.bb.map_or((612.0, 792.0), |b| (b[2], b[3]));
                self.push_pt('M', a, b);
                self.push_pt('L', c, b);
                self.push_pt('L', c, d);
                self.push_pt('L', a, d);
                self.path.push(Seg::Z);
            }
            "pathbbox" => {
                let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for s in &self.path {
                    let pts: Vec<f64> = match s {
                        Seg::M(x, y) | Seg::L(x, y) => vec![*x, *y],
                        Seg::C(c) => c.to_vec(),
                        Seg::Z => Vec::new(),
                    };
                    let mut k = 0;
                    while k + 1 < pts.len() {
                        let (x, y) = (pts.get(k).copied().unwrap_or(f64::NAN), pts.get(k + 1).copied().unwrap_or(f64::NAN));
                        x0 = js::min(x0, x);
                        x1 = js::max(x1, x);
                        y0 = js::min(y0, y);
                        y1 = js::max(y1, y);
                        k += 2;
                    }
                }
                if !x0.is_finite() {
                    x0 = 0.0;
                    y0 = 0.0;
                    x1 = 0.0;
                    y1 = 0.0;
                }
                for x in [x0, y0, x1, y1] {
                    self.push_num(x);
                }
            }
            "rectfill" => {
                let v = self.pop_nums(4)?;
                self.rect_path(&v);
                self.paint(true, "nonzero");
                self.new_path();
            }
            "rectstroke" => {
                let v = self.pop_nums(4)?;
                self.rect_path(&v);
                self.paint(false, "");
                self.new_path();
            }
            "translate" => {
                let v = self.pop_nums(2)?;
                self.gs.ctm = mmul(
                    &[1.0, 0.0, 0.0, 1.0, v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN)],
                    &self.gs.ctm,
                );
            }
            "scale" => {
                let v = self.pop_nums(2)?;
                self.gs.ctm = mmul(
                    &[v.first().copied().unwrap_or(f64::NAN), 0.0, 0.0, v.get(1).copied().unwrap_or(f64::NAN), 0.0, 0.0],
                    &self.gs.ctm,
                );
            }
            "rotate" => {
                let a = Self::num(&self.pop1()?)? * std::f64::consts::PI / 180.0;
                let (c, s) = (a.jcos(), a.jsin());
                self.gs.ctm = mmul(&[c, s, -s, c, 0.0, 0.0], &self.gs.ctm);
            }
            "concat" => {
                let m = self.pop1()?;
                self.gs.ctm = mmul(&Self::m6(&m), &self.gs.ctm);
            }
            "matrix" => self.stack.push(V::Arr(new_list([1.0, 0.0, 0.0, 1.0, 0.0, 0.0].iter().map(|x| V::Num(*x)).collect()))),
            "currentmatrix" => {
                let m = self.pop1()?;
                if let V::Arr(l) = &m {
                    let mut lb = l.borrow_mut();
                    for k in 0..6 {
                        let x = V::Num(self.gs.ctm.get(k).copied().unwrap_or(f64::NAN));
                        if k < lb.len() {
                            if let Some(s) = lb.get_mut(k) {
                                *s = x;
                            }
                        } else {
                            lb.resize(k, V::Undef);
                            lb.push(x);
                        }
                    }
                }
                self.stack.push(m);
            }
            "setmatrix" => {
                let m = self.pop1()?;
                self.gs.ctm = Self::m6(&m);
            }
            "defaultmatrix" => {
                let m = self.pop1()?;
                if let V::Arr(l) = &m {
                    let mut lb = l.borrow_mut();
                    for (k, x) in [1.0, 0.0, 0.0, 1.0, 0.0, 0.0].iter().enumerate() {
                        if k < lb.len() {
                            if let Some(s) = lb.get_mut(k) {
                                *s = V::Num(*x);
                            }
                        } else {
                            lb.resize(k, V::Undef);
                            lb.push(V::Num(*x));
                        }
                    }
                }
                self.stack.push(m);
            }
            "initmatrix" => self.gs.ctm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            "transform" | "itransform" => {
                let (x, y) = self.pop2()?;
                let (x, y) = (to_number(&x), to_number(&y));
                let m = if name == "transform" { self.gs.ctm } else { inv(&self.gs.ctm) };
                let r = tp(&m, x, y);
                self.push_num(r[0]);
                self.push_num(r[1]);
            }
            "dtransform" => {
                let (x, y) = self.pop2()?;
                let (x, y) = (to_number(&x), to_number(&y));
                let c = self.gs.ctm;
                self.push_num(c[0] * x + c[2] * y);
                self.push_num(c[1] * x + c[3] * y);
            }
            "setrgbcolor" => {
                let v = self.pop_n(3)?;
                let g = |i: usize| clamp01(to_number(v.get(i).unwrap_or(&V::Undef)));
                self.set_both(rgb(g(0), g(1), g(2)));
            }
            "setgray" => {
                let g = clamp01(to_number(&self.pop1()?));
                self.set_both(rgb(g, g, g));
            }
            "setcmykcolor" => {
                let v = self.pop_n(4)?;
                let g = |i: usize| to_number(v.get(i).unwrap_or(&V::Undef));
                self.set_both(cmyk(g(0), g(1), g(2), g(3)));
            }
            "setcolor" => {
                let v = self.pop1()?;
                if let V::Num(x) = v {
                    let g = clamp01(x);
                    self.set_both(rgb(g, g, g));
                }
            }
            "setdash" | "kshow" | "xshow" | "yshow" | "xyshow" | "charpath" | "selectfont" => {
                self.pop_n(2)?;
                if matches!(name, "kshow" | "xshow" | "yshow" | "xyshow" | "charpath") {
                    self.stats.text += 1;
                }
            }
            "currentlinewidth" => self.push_num(1.0),
            "setscreen" => {
                self.pop_n(3)?;
            }
            "setcolortransfer" => {
                self.pop_n(4)?;
            }
            "findfont" => {
                self.pop_n(1)?;
                self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default()))));
            }
            "scalefont" | "makefont" => {
                self.pop_n(2)?;
                self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default()))));
            }
            "definefont" => {
                let (_, f) = self.pop2()?;
                self.stack.push(f);
            }
            "ashow" => {
                self.pop_n(3)?;
                self.stats.text += 1;
            }
            "widthshow" => {
                self.pop_n(4)?;
                self.stats.text += 1;
            }
            "awidthshow" => {
                self.pop_n(6)?;
                self.stats.text += 1;
            }
            "stringwidth" => {
                self.pop_n(1)?;
                self.push_num(0.0);
                self.push_num(0.0);
            }
            "image" | "imagemask" | "colorimage" => {
                self.stack.pop();
                self.stats.images += 1;
            }
            "shfill" => {
                self.pop_n(1)?;
                self.stats.images += 1;
            }
            "usertime" | "realtime" => self.push_num(0.0),
            "rand" => self.push_num(1.0),
            "product" => self.stack.push(V::Str(Rc::from(""))),
            "version" => self.stack.push(V::Str(Rc::from("3010"))),
            "languagelevel" => self.push_num(2.0),
            "vmstatus" => {
                self.push_num(0.0);
                self.push_num(1e9);
                self.push_num(1e9);
            }
            "currentpagedevice" => self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default())))),
            "currentcolorspace" => self.stack.push(V::Arr(new_list(vec![nm("DeviceRGB", true)]))),
            "defineresource" => {
                let v = self.pop_n(2)?;
                self.stack.push(v.get(1).cloned().unwrap_or(V::Undef));
            }
            "findresource" => {
                self.pop_n(2)?;
                self.stack.push(V::Dict(Rc::new(RefCell::new(OMap::default()))));
            }
            "resourcestatus" => {
                self.pop_n(2)?;
                self.stack.push(V::Bool(false));
            }
            "undef" => {
                let (d, k) = self.pop2()?;
                if let V::Dict(m) = &d {
                    m.borrow_mut().delete(&key_of(&k));
                }
            }
            "countdictstack" => {
                let n = self.dstack.len() as f64;
                self.push_num(n);
            }
            "cleardictstack" => {
                while self.dstack.len() > 2 {
                    self.dstack.pop();
                }
            }
            "c" | "C" => {
                let v = self.pop_nums(6)?;
                self.cur6(&v, 'c')?;
            }
            "v" | "V" => {
                let v = self.pop_nums(4)?;
                self.cur6(&v, 'v')?;
            }
            "y" | "Y" => {
                let v = self.pop_nums(4)?;
                self.cur6(&v, 'y')?;
            }
            "s" => {
                self.done_close();
                self.paint(false, "");
                self.new_path();
            }
            "B" => {
                self.paint(true, "nonzero");
                self.paint(false, "");
                self.new_path();
            }
            "b" => {
                self.done_close();
                self.paint(true, "nonzero");
                self.paint(false, "");
                self.new_path();
            }
            "d" => {
                self.pop_n(2)?;
            }
            "k" => {
                let v = self.pop_n(4)?;
                let g = |i: usize| to_number(v.get(i).unwrap_or(&V::Undef));
                self.gs.fc = cmyk(g(0), g(1), g(2), g(3));
            }
            "K" => {
                let v = self.pop_n(4)?;
                let g = |i: usize| to_number(v.get(i).unwrap_or(&V::Undef));
                self.gs.sc = cmyk(g(0), g(1), g(2), g(3));
            }
            "g" => {
                let g = clamp01(to_number(&self.pop1()?));
                self.gs.fc = rgb(g, g, g);
            }
            "G" => {
                let g = clamp01(to_number(&self.pop1()?));
                self.gs.sc = rgb(g, g, g);
            }
            "Xa" | "XA" => {
                let v = self.pop_n(3)?;
                let g = |i: usize| clamp01(to_number(v.get(i).unwrap_or(&V::Undef)));
                let c = rgb(g(0), g(1), g(2));
                if name == "Xa" {
                    self.gs.fc = c;
                } else {
                    self.gs.sc = c;
                }
            }
            "Xk" | "XK" => {
                self.pop_n(5)?;
            }
            "Lb" => {
                self.pop_n(11)?;
            }
            _ => {}
        }
        Ok(())
    }
}

/// `readEps(bytes)`: an EPS (or the PostScript of an old Illustrator file) drawn as an SVG document. The error is "Not a PostScript / EPS file".
pub fn read_eps(bytes: &[u8]) -> Result<EpsResult, String> {
    let mut u: &[u8] = bytes;
    let mut notes: Vec<String> = Vec::new();
    // DOS EPS binary header: C5 D0 D3 C6, then offsets of the PostScript section
    if u.len() >= 4 && u.first() == Some(&0xc5) && u.get(1) == Some(&0xd0) && u.get(2) == Some(&0xd3) && u.get(3) == Some(&0xc6) {
        let b = |i: usize| u32::from(u.get(i).copied().unwrap_or(0));
        let o = (b(4) | b(5) << 8 | b(6) << 16 | b(7) << 24) as i32;
        let l = (b(8) | b(9) << 8 | b(10) << 16 | b(11) << 24) as i32;
        let len = u.len();
        let rel = |x: f64| {
            if x < 0.0 { js::max(len as f64 + x, 0.0) as usize } else { js::min(x, len as f64) as usize }
        };
        let (s, e) = (rel(f64::from(o)), rel(f64::from(o) + f64::from(l)));
        u = if e > s { u.get(s..e).unwrap_or(&[]) } else { &[] };
        notes.push("A preview picture in the file is ignored; the PostScript is drawn.".to_string());
    }
    let src: &[u8] = u;
    let head4 = src.get(..4).unwrap_or(src);
    if !head4.starts_with(b"%!") && !contains(src.get(..1024).unwrap_or(src), b"%!PS") {
        return Err("Not a PostScript / EPS file".to_string());
    }
    // %%BoundingBox: the first place that is followed by four numbers
    let mut bb: Option<[f64; 4]> = None;
    let mut from = 0usize;
    while let Some(p) = index_of(src, b"%%BoundingBox:", from) {
        from = p + 1;
        let mut i = p + b"%%BoundingBox:".len();
        let sp = |c: u8| is_js_space(char::from(c));
        while src.get(i).is_some_and(|c| sp(*c)) {
            i += 1;
        }
        let mut vals = [0.0f64; 4];
        let mut ok = true;
        for (k, slot) in vals.iter_mut().enumerate() {
            let s = i;
            while src.get(i).is_some_and(|c| matches!(c, b'-' | b'.') || c.is_ascii_digit()) {
                i += 1;
            }
            if i == s {
                ok = false;
                break;
            }
            *slot = js::str_to_number(&js_str(src.get(s..i).unwrap_or(&[])));
            if k < 3 {
                let w = i;
                while src.get(i).is_some_and(|c| sp(*c)) {
                    i += 1;
                }
                if i == w {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            bb = Some(vals);
            break;
        }
    }
    let mut ps = Ps {
        stack: Vec::new(),
        systemdict: Rc::new(RefCell::new(OMap::default())),
        userdict: Rc::new(RefCell::new(OMap::default())),
        dstack: Vec::new(),
        gs_stack: Vec::new(),
        gs: Gs { ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], color: "#000000".into(), fc: "#000000".into(), sc: "#000000".into() },
        path: Vec::new(),
        start: None,
        cp: None,
        items: 0,
        exiting: false,
        stopping: false,
        stats: EpsStats::default(),
        cv: Canvas::new(MM),
        bb,
        depth: 0,
    };
    for name in OPS {
        ps.systemdict.borrow_mut().set(name, V::Op(name));
    }
    ps.dstack.push(ps.systemdict.clone());
    ps.dstack.push(ps.userdict.clone());
    let begin = index_of(src, b"%!", 0).unwrap_or(0);
    let mut t = Tok { src, i: begin };
    let mut limited = false;
    // the main loop; a generic error that escapes (only an interpreter-depth one can) is the JS's thrown error
    let mut escaped = false;
    'main: while let Some(tk) = t.next() {
        if let V::Name(n, false) = &tk {
            if &**n == "{" {
                let p = read_proc(&mut t);
                ps.stack.push(p);
                continue;
            }
            if &**n == "eexec" {
                let k = index_of(src, b"cleartomark", t.i);
                t.i = k.unwrap_or(src.len());
                ps.stats.text += 1;
                continue;
            }
            if matches!(&**n, "image" | "colorimage" | "imagemask") {
                match ps.run(&tk) {
                    Err(E::Limit) => {
                        limited = true;
                        break 'main;
                    }
                    Err(E::Other) => {
                        escaped = true;
                        break 'main;
                    }
                    Ok(()) => {}
                }
                // inline sample data follows: lines of hex up to the next line that is not data
                let mut p = t.i;
                loop {
                    let window = src.get(p..(p + 400).min(src.len())).unwrap_or(&[]);
                    let q = window.iter().position(|c| !(c.is_ascii_hexdigit() || *c == b' ' || *c == b'\t')).unwrap_or(window.len());
                    let term = if window.get(q) == Some(&b'\n') {
                        Some(q + 1)
                    } else if window.get(q) == Some(&b'\r') && window.get(q + 1) == Some(&b'\n') {
                        Some(q + 2)
                    } else {
                        None
                    };
                    match term {
                        Some(len) if q >= 16 => p += len,
                        _ => break,
                    }
                }
                t.i = p;
                continue;
            }
        }
        match ps.run(&tk) {
            Err(E::Limit) => {
                limited = true;
                break 'main;
            }
            Err(E::Other) => {
                ps.stats.errors += 1;
                ps.stopping = false;
                ps.exiting = false;
            }
            Ok(()) => {}
        }
        if ps.stopping {
            break;
        }
    }
    if escaped {
        return Err("stack overflow".to_string());
    }
    if limited {
        notes.push("The program ran longer than the safety limit; what was drawn so far is shown.".to_string());
    }
    let mut sk: Vec<String> = Vec::new();
    if ps.stats.text > 0 {
        sk.push(format!("text {}", ps.stats.text));
    }
    if ps.stats.images > 0 {
        sk.push(format!("images {}", ps.stats.images));
    }
    if ps.stats.clips > 0 {
        sk.push(format!("clipping paths {}", ps.stats.clips));
    }
    if !sk.is_empty() {
        notes.push(format!("Not drawn: {}.", sk.join(", ")));
    }
    notes.push(
        "PostScript is read by a small interpreter: line widths and dashes, text, images, gradients and clipping are not carried over."
            .to_string(),
    );
    let empty = ps.cv.empty();
    Ok(EpsResult { svg: ps.cv.to_svg(), notes, stats: ps.stats, empty })
}

/// `readProc()`: the procedure after a `{`; one that is not closed ends with the file. Nested ones are read without recursion.
fn read_proc(t: &mut Tok) -> V {
    let mut open: Vec<Vec<V>> = vec![Vec::new()];
    loop {
        let tk = t.next();
        let Some(tk) = tk else {
            // the end of the file closes every procedure that is still open
            let mut cur = open.pop().unwrap_or_default();
            while let Some(mut outer) = open.pop() {
                outer.push(V::Proc(new_list(cur)));
                cur = outer;
            }
            return V::Proc(new_list(cur));
        };
        match &tk {
            V::Name(n, false) if &**n == "}" => {
                let done = open.pop().unwrap_or_default();
                match open.last_mut() {
                    Some(outer) => outer.push(V::Proc(new_list(done))),
                    None => return V::Proc(new_list(done)),
                }
            }
            V::Name(n, false) if &**n == "{" => open.push(Vec::new()),
            _ => {
                if let Some(cur) = open.last_mut() {
                    cur.push(tk);
                }
            }
        }
    }
}
