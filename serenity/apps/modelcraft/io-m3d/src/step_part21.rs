//! io/step/part21.js (0.17.0): ISO 10303-21 for cc-step's reader: an index built in one pass over the bytes (`scan_step`), the
//! parameters of one instance (`parse_params`), the parts of a complex instance (`parse_complex`) and the string decoding
//! (`decode_string`, `unescape_step`). The writing helpers of the JavaScript (`formatString`, `stepString`, `stepList`, `stepBool`,
//! `formatReal`, `formatInteger`, `formatValue`) are here too.
//!
//! A read outside the buffer is `-1` (the JavaScript's `undefined`: it equals no byte). Positions are `i64`.

use std::collections::HashMap;

const C_HASH: i32 = 35;
const C_EQ: i32 = 61;
const C_SEMI: i32 = 59;
const C_LP: i32 = 40;
const C_RP: i32 = 41;
const C_COMMA: i32 = 44;
const C_QUOTE: i32 = 39;
const C_DQUOTE: i32 = 34;
const C_SLASH: i32 = 47;
const C_STAR: i32 = 42;
const C_DOLLAR: i32 = 36;
const C_DOT: i32 = 46;
const C_MINUS: i32 = 45;
const C_PLUS: i32 = 43;
const C_BSL: i32 = 92;

/// Deepest aggregate nesting the parser follows (the JavaScript engine's stack gives out somewhere near).
pub const MAX_NESTING: usize = 2000;

/// A parameter value (the "raw" form the readers use).
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    /// `$`
    Null,
    /// `*`
    Derived,
    Num(f64),
    Str(String),
    Ref(i64),
    Enum(String),
    Bin(String),
    Typed(String, Box<V>),
    List(Vec<V>),
}

impl V {
    /// JavaScript truthiness of the value as the JavaScript holds it (`$` is `null`; `*` is an object).
    pub fn truthy(&self) -> bool {
        match self {
            V::Null => false,
            V::Num(x) => *x != 0.0 && !x.is_nan(),
            V::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    /// `ref(x)`: the instance number of `#n`.
    pub fn as_ref(&self) -> Option<i64> {
        if let V::Ref(n) = self { Some(*n) } else { None }
    }
    /// A `Number.isFinite` number.
    pub fn fin(&self) -> Option<f64> {
        if let V::Num(x) = self { x.is_finite().then_some(*x) } else { None }
    }
    pub fn as_list(&self) -> Option<&[V]> {
        if let V::List(l) = self { Some(l) } else { None }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let V::Str(s) = self { Some(s) } else { None }
    }
    /// `x.enum === name`
    pub fn is_enum(&self, name: &str) -> bool {
        matches!(self, V::Enum(e) if e == name)
    }
    pub fn enum_name(&self) -> Option<&str> {
        if let V::Enum(e) = self { Some(e) } else { None }
    }
}

/// A StepError's message ("… (at byte n)") or another error the JavaScript would throw while parsing.
#[derive(Clone, Debug, PartialEq)]
pub struct StepError(pub String);

impl StepError {
    fn at(msg: &str, offset: i64) -> StepError {
        StepError(format!("{msg} (at byte {offset})"))
    }
    fn plain(msg: &str) -> StepError {
        StepError(msg.to_string())
    }
}
impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
type R<T> = Result<T, StepError>;

#[inline]
fn at(b: &[u8], i: i64) -> i32 {
    usize::try_from(i).ok().and_then(|k| b.get(k)).map_or(-1, |&c| i32::from(c))
}
fn is_space(c: i32) -> bool {
    matches!(c, 32 | 10 | 13 | 9 | 12 | 11)
}
fn is_digit(c: i32) -> bool {
    (48..=57).contains(&c)
}
fn is_key_char(c: i32) -> bool {
    (65..=90).contains(&c) || (97..=122).contains(&c) || is_digit(c) || c == 95 || c == C_MINUS || c == 33
}

/// Skip blanks and comments from i; the first other byte's offset.
fn skip(b: &[u8], mut i: i64, end: i64) -> i64 {
    loop {
        while i < end && is_space(at(b, i)) {
            i += 1;
        }
        if i + 1 < end && at(b, i) == C_SLASH && at(b, i + 1) == C_STAR {
            i += 2;
            while i + 1 < end && !(at(b, i) == C_STAR && at(b, i + 1) == C_SLASH) {
                i += 1;
            }
            i += 2;
            continue;
        }
        return i;
    }
}

fn past_string(b: &[u8], mut i: i64, end: i64) -> R<i64> {
    i += 1;
    loop {
        while i < end && at(b, i) != C_QUOTE {
            i += 1;
        }
        if i >= end {
            return Err(StepError::at("A text value is not closed", i));
        }
        if i + 1 < end && at(b, i + 1) == C_QUOTE {
            i += 2;
            continue;
        }
        return Ok(i + 1);
    }
}

fn statement_end(b: &[u8], mut i: i64, end: i64) -> R<i64> {
    while i < end {
        let c = at(b, i);
        if c == C_SEMI {
            return Ok(i);
        }
        if c == C_QUOTE {
            i = past_string(b, i, end)?;
            continue;
        }
        if c == C_DQUOTE {
            i += 1;
            while i < end && at(b, i) != C_DQUOTE {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == C_SLASH && i + 1 < end && at(b, i + 1) == C_STAR {
            i += 2;
            while i + 1 < end && !(at(b, i) == C_STAR && at(b, i + 1) == C_SLASH) {
                i += 1;
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    Ok(-1)
}

fn keyword_at(b: &[u8], i: i64, end: i64) -> (String, i64) {
    let mut j = i;
    while j < end && is_key_char(at(b, j)) {
        j += 1;
    }
    let mut s = String::new();
    let mut k = i;
    while k < j {
        s.push(char::from(at(b, k) as u8).to_ascii_uppercase());
        k += 1;
    }
    (s, j)
}

fn find_token(b: &[u8], token: &str, from: i64, end: i64) -> R<i64> {
    let t = token.as_bytes();
    let t0 = i32::from(t[0]);
    let n = t.len() as i64;
    let mut i = from;
    while i < end {
        i = skip(b, i, end);
        if i >= end {
            return Ok(-1);
        }
        if at(b, i) == t0 || at(b, i) == t0 + 32 {
            let mut ok = true;
            let mut k = 1;
            while k < n && ok {
                let c = at(b, i + k);
                let want = i32::from(t[k as usize]);
                ok = c == want || ((65..=90).contains(&want) && c == want + 32);
                k += 1;
            }
            if ok && !is_key_char(at(b, i + n).max(0)) {
                return Ok(i);
            }
        }
        let e = statement_end(b, i, end)?;
        if e < 0 {
            return Ok(-1);
        }
        i = e + 1;
    }
    Ok(-1)
}

/// One damaged instance the scan skipped.
#[derive(Clone, Debug)]
pub struct ScanError {
    pub offset: i64,
    pub message: String,
}

/// The instance index of a STEP file (`scanStep`).
#[derive(Clone, Debug, Default)]
pub struct StepIndex {
    pub count: usize,
    pub ids: Vec<i32>,
    pub starts: Vec<i64>,
    pub ends: Vec<i64>,
    /// index into `names` as a `Uint16Array` holds it
    pub types: Vec<u16>,
    pub names: Vec<String>,
    pub max_id: f64,
    /// FILE_SCHEMA's first name (upper case), "" when none
    pub schema: String,
    pub errors: Vec<ScanError>,
}

impl StepIndex {
    /// `ix.names[ix.types[i]]` ("" for a complex instance).
    pub fn type_name(&self, i: usize) -> &str {
        self.types.get(i).and_then(|&t| self.names.get(usize::from(t))).map_or("", |s| s)
    }
}

fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

/// Index every instance of the DATA section(s). Fails only when the file is not Part 21 at all; a broken instance is skipped and
/// listed in `errors`.
pub fn scan_step(b: &[u8]) -> R<StepIndex> {
    let end = b.len() as i64;
    let mut i = skip(b, 0, end);
    if at(b, i) == 0xEF && at(b, i + 1) == 0xBB && at(b, i + 2) == 0xBF {
        i = skip(b, i + 3, end);
    }
    let (magic, _) = keyword_at(b, i, end);
    if magic != "ISO-10303-21" {
        return Err(StepError::plain("Not an IFC (STEP) file: it does not start with ISO-10303-21;"));
    }
    let hdr = find_token(b, "HEADER", i, end)?;
    let data0 = find_token(b, "DATA", i, end)?;
    if data0 < 0 {
        return Err(StepError::plain("This file has no DATA section."));
    }
    let mut ix = StepIndex::default();
    let mut schema: Vec<String> = Vec::new();
    if hdr >= 0 && hdr < data0 {
        let s = statement_end(b, hdr, end)? + 1;
        read_header(b, s, data0, &mut schema)?;
    }
    let mut names: Vec<String> = vec![String::new()];
    let mut name_idx: HashMap<String, usize> = HashMap::new();
    name_idx.insert(String::new(), 0);
    let mut max_id = 0.0f64;
    i = statement_end(b, data0, end)? + 1;
    while i < end {
        i = skip(b, i, end);
        if i >= end {
            break;
        }
        let c = at(b, i);
        if c != C_HASH {
            let (kw, next) = keyword_at(b, i, end);
            if kw == "ENDSEC" {
                let more = find_token(b, "DATA", next, end)?;
                if more < 0 {
                    break;
                }
                i = statement_end(b, more, end)? + 1;
                continue;
            }
            let e = statement_end(b, i, end)?;
            ix.errors.push(ScanError { offset: i, message: "Unexpected text in the DATA section".into() });
            if e < 0 {
                break;
            }
            i = e + 1;
            continue;
        }
        let mut j = i + 1;
        let mut id = 0.0f64;
        while j < end && is_digit(at(b, j)) {
            id = id * 10.0 + f64::from(at(b, j) - 48);
            j += 1;
        }
        j = skip(b, j, end);
        let e = statement_end(b, j, end)?;
        if e < 0 {
            ix.errors.push(ScanError { offset: i, message: "An instance is not closed with ;".into() });
            break;
        }
        if j == i + 1 || at(b, j) != C_EQ {
            ix.errors.push(ScanError { offset: i, message: "Expected #n=".into() });
            i = e + 1;
            continue;
        }
        j = skip(b, j + 1, end);
        let mut t = 0usize;
        let start;
        if at(b, j) == C_LP {
            start = j;
        } else {
            let (kw, next) = keyword_at(b, j, end);
            if kw.is_empty() {
                ix.errors.push(ScanError { offset: i, message: "Expected an entity name".into() });
                i = e + 1;
                continue;
            }
            t = match name_idx.get(&kw) {
                Some(&t) => t,
                None => {
                    let t = names.len();
                    names.push(kw.clone());
                    name_idx.insert(kw.clone(), t);
                    t
                }
            };
            start = skip(b, next, end);
            if at(b, start) != C_LP {
                ix.errors.push(ScanError { offset: i, message: format!("Expected ( after {kw}") });
                i = e + 1;
                continue;
            }
        }
        ix.ids.push(to_int32(id));
        ix.starts.push(start);
        ix.ends.push(e);
        ix.types.push((t & 0xFFFF) as u16);
        if id > max_id {
            max_id = id;
        }
        i = e + 1;
    }
    ix.count = ix.ids.len();
    ix.max_id = max_id;
    ix.names = names;
    ix.schema = schema.first().cloned().unwrap_or_default();
    Ok(ix)
}

fn read_header(b: &[u8], mut i: i64, end: i64, schema: &mut Vec<String>) -> R<()> {
    while i < end {
        i = skip(b, i, end);
        if i >= end {
            break;
        }
        let (kw, next) = keyword_at(b, i, end);
        let e = statement_end(b, i, end)?;
        if e < 0 || kw == "ENDSEC" {
            break;
        }
        let p = skip(b, next, end);
        if at(b, p) == C_LP {
            if let Ok(params) = parse_params(b, p, e) {
                if kw == "FILE_SCHEMA" {
                    let first = match params.first() {
                        Some(V::List(l)) => l.as_slice(),
                        _ => &[],
                    };
                    *schema = first.iter().filter_map(|s| s.as_str()).map(|s| js_trim(s).to_uppercase()).collect();
                }
            }
        }
        i = e + 1;
    }
    Ok(())
}

fn js_trim(s: &str) -> &str {
    cc_m3d::js::trim(s)
}

/// The parameter list of one instance: b[start] is "(" and end the ";" offset.
pub fn parse_params(b: &[u8], start: i64, end: i64) -> R<Vec<V>> {
    let mut p = Parser { b, i: start, end, depth: 0 };
    p.list()
}

/// A part of a complex instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub ty: String,
    pub params: Vec<V>,
}

/// A complex instance "(A(…)B(…))" → its parts in file order.
pub fn parse_complex(b: &[u8], start: i64, end: i64) -> R<Vec<Part>> {
    let mut out = Vec::new();
    let mut i = skip(b, start + 1, end);
    while i < end && at(b, i) != C_RP {
        let (kw, next) = keyword_at(b, i, end);
        let mut p = Parser { b, i: skip(b, next, end), end, depth: 0 };
        let params = p.list()?;
        out.push(Part { ty: kw, params });
        i = skip(b, p.i, end);
    }
    Ok(out)
}

struct Parser<'a> {
    b: &'a [u8],
    i: i64,
    end: i64,
    depth: usize,
}

impl Parser<'_> {
    fn fail<T>(&self, msg: &str) -> R<T> {
        Err(StepError::at(msg, self.i))
    }

    fn list(&mut self) -> R<Vec<V>> {
        let b = self.b;
        self.i = skip(b, self.i, self.end);
        if at(b, self.i) != C_LP {
            return self.fail("Expected (");
        }
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(StepError::plain("Maximum call stack size exceeded"));
        }
        self.i += 1;
        let mut out = Vec::new();
        self.i = skip(b, self.i, self.end);
        if at(b, self.i) == C_RP {
            self.i += 1;
            self.depth -= 1;
            return Ok(out);
        }
        loop {
            out.push(self.value()?);
            self.i = skip(b, self.i, self.end);
            let c = at(b, self.i);
            if c == C_COMMA {
                self.i += 1;
                continue;
            }
            if c == C_RP {
                self.i += 1;
                self.depth -= 1;
                return Ok(out);
            }
            return self.fail("Expected , or )");
        }
    }

    fn value(&mut self) -> R<V> {
        let b = self.b;
        self.i = skip(b, self.i, self.end);
        let c = at(b, self.i);
        if c == C_DOLLAR {
            self.i += 1;
            return Ok(V::Null);
        }
        if c == C_STAR {
            self.i += 1;
            return Ok(V::Derived);
        }
        if c == C_HASH {
            let mut j = self.i + 1;
            let mut n = 0.0f64;
            while is_digit(at(b, j)) {
                n = n * 10.0 + f64::from(at(b, j) - 48);
                j += 1;
            }
            if j == self.i + 1 {
                return self.fail("Expected a number after #");
            }
            self.i = j;
            return Ok(V::Ref(n as i64));
        }
        if c == C_QUOTE {
            let s = self.i + 1;
            let e = past_string(b, self.i, self.end)?;
            self.i = e;
            return Ok(V::Str(decode_string(b, s, e - 1)?));
        }
        if c == C_DOT {
            let mut j = self.i + 1;
            while j < self.end && at(b, j) != C_DOT {
                j += 1;
            }
            let mut s = String::new();
            let mut k = self.i + 1;
            while k < j {
                s.push(char::from(at(b, k).max(0) as u8));
                k += 1;
            }
            self.i = j + 1;
            return Ok(V::Enum(js_trim(&s).to_uppercase()));
        }
        if c == C_LP {
            return Ok(V::List(self.list()?));
        }
        if c == C_DQUOTE {
            let mut j = self.i + 1;
            let mut s = String::new();
            while j < self.end && at(b, j) != C_DQUOTE {
                s.push(char::from(at(b, j).max(0) as u8));
                j += 1;
            }
            self.i = j + 1;
            return Ok(V::Bin(s));
        }
        if is_digit(c) || c == C_MINUS || c == C_PLUS || c == C_DOT {
            return self.number();
        }
        if is_key_char(c) {
            let (kw, next) = keyword_at(b, self.i, self.end);
            self.i = skip(b, next, self.end);
            if at(b, self.i) != C_LP {
                return self.fail(&format!("Expected ( after {kw}"));
            }
            let mut inner = self.list()?;
            let v = if inner.len() == 1 { inner.remove(0) } else { V::List(inner) };
            return Ok(V::Typed(kw, Box::new(v)));
        }
        let shown = if c < 0 { "undefined".to_string() } else { format!("{:?}", char::from(c as u8).to_string()) };
        self.fail(&format!("Unexpected character {shown}"))
    }

    fn number(&mut self) -> R<V> {
        let b = self.b;
        let mut j = self.i;
        let mut s = String::new();
        while j < self.end {
            let c = at(b, j);
            if is_digit(c) || c == C_MINUS || c == C_PLUS || c == C_DOT || c == 69 || c == 101 {
                s.push(char::from(c as u8));
                j += 1;
            } else {
                break;
            }
        }
        self.i = j;
        let t = if s.ends_with('.') {
            format!("{s}0")
        } else if let Some(k) = s.find(['e', 'E']).filter(|&k| s[..k].ends_with('.')) {
            format!("{}.0{}", &s[..k - 1], &s[k..])
        } else {
            s.clone()
        };
        match t.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(V::Num(n)),
            _ => self.fail(&format!("Bad number {s}")),
        }
    }
}

/// The text of a string token b[s..e) (between the quotes): raw bytes → characters, then the Part 21 escapes.
pub fn decode_string(b: &[u8], s: i64, e: i64) -> R<String> {
    let lo = usize::try_from(s).unwrap_or(0).min(b.len());
    let hi = usize::try_from(e).unwrap_or(0).min(b.len()).max(lo);
    let raw = &b[lo..hi];
    let (mut ascii, mut quote, mut bsl) = (true, false, false);
    for &c in raw {
        if c >= 128 {
            ascii = false;
        } else if i32::from(c) == C_QUOTE {
            quote = true;
        } else if i32::from(c) == C_BSL {
            bsl = true;
        }
    }
    let mut t: Vec<u16> = if ascii {
        raw.iter().map(|&c| u16::from(c)).collect()
    } else {
        match std::str::from_utf8(raw) {
            Ok(txt) => {
                let txt = txt.strip_prefix('\u{feff}').unwrap_or(txt);
                txt.encode_utf16().collect()
            }
            Err(_) => raw.iter().map(|&c| u16::from(c)).collect(),
        }
    };
    if quote {
        let mut out = Vec::with_capacity(t.len());
        let mut k = 0;
        while k < t.len() {
            out.push(t[k]);
            if t[k] == 39 && t.get(k + 1) == Some(&39) {
                k += 1;
            }
            k += 1;
        }
        t = out;
    }
    let u = if bsl { unescape_step(&t)? } else { t };
    Ok(String::from_utf16_lossy(&u))
}

fn hex_val(u: &[u16]) -> Option<u32> {
    let mut v = 0u32;
    for &c in u {
        let d = char::from_u32(u32::from(c))?.to_digit(16)?;
        v = v.wrapping_mul(16).wrapping_add(d);
    }
    Some(v)
}

fn up(c: u16) -> u16 {
    if (97..=122).contains(&c) { c - 32 } else { c }
}

/// `\\ \S\c \P?\ \X\hh \X2\hhhh…\X0\ \X4\hhhhhhhh…\X0\` (ISO 10303-21 7.3.3). Unknown or broken directives stay as text.
pub fn unescape_step(t: &[u16]) -> R<Vec<u16>> {
    let n = t.len();
    let mut out: Vec<u16> = Vec::with_capacity(n);
    let g = |k: usize| t.get(k).copied();
    let mut i = 0usize;
    while i < n {
        let c = t[i];
        if c != 92 {
            out.push(c);
            i += 1;
            continue;
        }
        let d: Vec<u16> = (i..(i + 4).min(n)).map(|k| up(t[k])).collect();
        let is = |s: &str| d.len() >= s.len() && s.bytes().enumerate().all(|(k, b)| d[k] == u16::from(b));
        if g(i + 1) == Some(92) {
            out.push(92);
            i += 2;
            continue;
        }
        if is("\\S\\") && i + 3 < n {
            out.push(t[i + 3].wrapping_add(128));
            i += 4;
            continue;
        }
        if is("\\P") && g(i + 3) == Some(92) {
            i += 4;
            continue;
        }
        if is("\\X\\") && i + 5 <= n && t[i + 3..i + 5].iter().all(|&c| char::from_u32(u32::from(c)).is_some_and(|c| c.is_ascii_hexdigit()))
        {
            out.push(hex_val(&t[i + 3..i + 5]).unwrap_or(0) as u16);
            i += 5;
            continue;
        }
        if is("\\X2\\") || is("\\X4\\") {
            let w = if is("\\X2\\") { 4 } else { 8 };
            let mut close = None;
            let mut k = i + 4;
            while k + 4 <= n {
                if t[k..k + 4].iter().zip([92u16, 88, 48, 92]).all(|(&a, b)| up(a) == b) {
                    close = Some(k);
                    break;
                }
                k += 1;
            }
            if let Some(close) = close.filter(|&c| c > 0) {
                let hex = &t[i + 4..close];
                if hex.len() % w == 0 && hex.iter().all(|&c| char::from_u32(u32::from(c)).is_some_and(|c| c.is_ascii_hexdigit())) {
                    for ch in hex.chunks(w) {
                        let cp = hex_val(ch).unwrap_or(0);
                        if w == 4 {
                            out.push(cp as u16);
                        } else {
                            if cp > 0x10FFFF {
                                return Err(StepError(format!("Invalid code point {cp}")));
                            }
                            let mut buf = [0u16; 2];
                            match char::from_u32(cp) {
                                Some(ch) => out.extend_from_slice(ch.encode_utf16(&mut buf)),
                                None => out.push(cp as u16),
                            }
                        }
                    }
                    i = close + 4;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    Ok(out)
}

// ---- writing ----

/// A string as a Part 21 token: printable ASCII as it is, '' and \\ doubled, everything else as \X2\ (or \X4\).
pub fn format_string(s: &str) -> String {
    let mut out = String::from("'");
    let mut wide = String::new();
    let end_wide = |out: &mut String, wide: &mut String| {
        if !wide.is_empty() {
            out.push_str("\\X2\\");
            out.push_str(wide);
            out.push_str("\\X0\\");
            wide.clear();
        }
    };
    for ch in s.chars() {
        let cp = ch as u32;
        if (0x20..=0x7E).contains(&cp) {
            end_wide(&mut out, &mut wide);
            match ch {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(ch),
            }
            continue;
        }
        if cp > 0xFFFF {
            end_wide(&mut out, &mut wide);
            out.push_str(&format!("\\X4\\{cp:08X}\\X0\\"));
            continue;
        }
        wide.push_str(&format!("{cp:04X}"));
    }
    end_wide(&mut out, &mut wide);
    out.push('\'');
    out
}

/// `stepString`: the token the hand-written IFC writers produce: every non-ASCII character its own \X2\ run (a surrogate pair is
/// one run of two units; no \X4\).
pub fn step_string(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let c = ch as u32;
        if c == 39 {
            out.push_str("''");
        } else if c == 92 {
            out.push_str("\\\\");
        } else if (32..127).contains(&c) {
            out.push(ch);
        } else {
            let mut buf = [0u16; 2];
            let units: Vec<String> = ch.encode_utf16(&mut buf).iter().map(|u| format!("{u:04X}")).collect();
            out.push_str(&format!("\\X2\\{}\\X0\\", units.join("")));
        }
    }
    format!("'{out}'")
}
/// `stepList`: (a,b,c).
pub fn step_list(a: &[String]) -> String {
    format!("({})", a.join(","))
}
/// `stepBool`: .T. or .F.
pub fn step_bool(v: bool) -> &'static str {
    if v { ".T." } else { ".F." }
}

/// `formatReal`: always with a ".", exponent as E.
pub fn format_real(x: f64) -> R<String> {
    if !x.is_finite() {
        return Err(StepError::plain("A real value must be finite"));
    }
    let x = if x == 0.0 { 0.0 } else { x };
    let s = cc_m3d::js::num_str(x);
    if s.contains(['e', 'E']) {
        let low = s.to_lowercase();
        let (m, ex) = low.split_once('e').unwrap_or((&low, ""));
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.") };
        return Ok(format!("{m}E{}", ex.replacen('+', "", 1)));
    }
    Ok(if s.contains('.') { s } else { format!("{s}.") })
}
/// `formatInteger`.
pub fn format_integer(x: f64) -> R<String> {
    if !x.is_finite() {
        return Err(StepError::plain("An integer value must be finite"));
    }
    Ok(cc_m3d::js::num_str(cc_m3d::js::round(x)))
}

/// `formatValue(v, real, realType)`: the Part 21 text of a raw value. `real(path)` says whether a bare number at `path` is a REAL;
/// `real_type(name)` decides a typed value from its type name.
pub fn format_value(v: &V, real: &dyn Fn(&str) -> bool, real_type: &dyn Fn(&str) -> bool, path: &str) -> R<String> {
    Ok(match v {
        V::Null => "$".to_string(),
        V::Derived => "*".to_string(),
        V::Num(x) => {
            if real(path) {
                format_real(*x)?
            } else if x.fract() == 0.0 {
                format_integer(*x)?
            } else {
                format_real(*x)?
            }
        }
        V::Str(s) => format_string(s),
        V::List(l) => {
            let mut parts = Vec::with_capacity(l.len());
            for (k, x) in l.iter().enumerate() {
                parts.push(format_value(x, real, real_type, &format!("{path}/{k}"))?);
            }
            format!("({})", parts.join(","))
        }
        V::Ref(n) => format!("#{n}"),
        V::Enum(e) => format!(".{e}."),
        V::Bin(s) => format!("\"{s}\""),
        V::Typed(name, inner) => {
            let is_real = real_type(name);
            format!("{name}({})", format_value(inner, &|_| is_real, real_type, "")?)
        }
    })
}
