//! A small `JSON.parse` for the files cc-ifc reads (the CadCraft_Places records, a saved fix-up set): the strict JSON
//! grammar, numbers as doubles, a repeated key keeps the last value in the place of the first (as a JS object does).
//! A lone surrogate escape (`\uD800`) becomes U+FFFD (a Rust string holds no lone surrogate). Nesting deeper than
//! [`MAX_DEPTH`] is refused (the JS throws a RangeError there; its callers treat that like any other bad text).

/// Deepest nesting of arrays / objects accepted.
pub const MAX_DEPTH: usize = 512;

/// One JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    /// `obj[key]` (None = undefined; also for a non-object).
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    /// JS truthiness.
    pub fn truthy(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Num(n) => *n != 0.0 && !n.is_nan(),
            J::Str(s) => !s.is_empty(),
            J::Arr(_) | J::Obj(_) => true,
        }
    }
    /// `Number.isFinite(v)` for a value of any type.
    pub fn finite(&self) -> Option<f64> {
        match self {
            J::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i = self.i.saturating_add(1);
        }
    }
    fn lit(&mut self, word: &[u8]) -> Option<()> {
        let end = self.i.checked_add(word.len())?;
        if self.b.get(self.i..end)? == word {
            self.i = end;
            Some(())
        } else {
            None
        }
    }
    fn value(&mut self, depth: usize) -> Option<J> {
        self.ws();
        match self.peek()? {
            b'n' => self.lit(b"null").map(|()| J::Null),
            b't' => self.lit(b"true").map(|()| J::Bool(true)),
            b'f' => self.lit(b"false").map(|()| J::Bool(false)),
            b'"' => self.string().map(J::Str),
            b'[' => {
                if depth >= MAX_DEPTH {
                    return None;
                }
                self.i = self.i.saturating_add(1);
                let mut out = Vec::new();
                self.ws();
                if self.peek()? == b']' {
                    self.i = self.i.saturating_add(1);
                    return Some(J::Arr(out));
                }
                loop {
                    out.push(self.value(depth.saturating_add(1))?);
                    self.ws();
                    match self.peek()? {
                        b',' => self.i = self.i.saturating_add(1),
                        b']' => {
                            self.i = self.i.saturating_add(1);
                            return Some(J::Arr(out));
                        }
                        _ => return None,
                    }
                }
            }
            b'{' => {
                if depth >= MAX_DEPTH {
                    return None;
                }
                self.i = self.i.saturating_add(1);
                let mut out: Vec<(String, J)> = Vec::new();
                self.ws();
                if self.peek()? == b'}' {
                    self.i = self.i.saturating_add(1);
                    return Some(J::Obj(out));
                }
                loop {
                    self.ws();
                    if self.peek()? != b'"' {
                        return None;
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.peek()? != b':' {
                        return None;
                    }
                    self.i = self.i.saturating_add(1);
                    let v = self.value(depth.saturating_add(1))?;
                    match out.iter_mut().find(|(n, _)| *n == k) {
                        Some(slot) => slot.1 = v,
                        None => out.push((k, v)),
                    }
                    self.ws();
                    match self.peek()? {
                        b',' => self.i = self.i.saturating_add(1),
                        b'}' => {
                            self.i = self.i.saturating_add(1);
                            return Some(J::Obj(out));
                        }
                        _ => return None,
                    }
                }
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }
    fn digits(&mut self) -> usize {
        let s = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i = self.i.saturating_add(1);
        }
        self.i.saturating_sub(s)
    }
    fn number(&mut self) -> Option<J> {
        let s = self.i;
        if self.peek() == Some(b'-') {
            self.i = self.i.saturating_add(1);
        }
        match self.peek()? {
            b'0' => self.i = self.i.saturating_add(1),
            b'1'..=b'9' => {
                self.digits();
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.i = self.i.saturating_add(1);
            if self.digits() == 0 {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i = self.i.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i = self.i.saturating_add(1);
            }
            if self.digits() == 0 {
                return None;
            }
        }
        let t = std::str::from_utf8(self.b.get(s..self.i)?).ok()?;
        t.parse::<f64>().ok().map(J::Num)
    }
    fn hex4(&mut self) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..4 {
            let d = char::from(self.peek()?).to_digit(16)?;
            v = v.checked_mul(16)?.checked_add(d)?;
            self.i = self.i.saturating_add(1);
        }
        Some(v)
    }
    fn string(&mut self) -> Option<String> {
        self.i = self.i.saturating_add(1); // the opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = self.peek()?;
            self.i = self.i.saturating_add(1);
            match c {
                b'"' => break,
                b'\\' => {
                    let e = self.peek()?;
                    self.i = self.i.saturating_add(1);
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            if (0xD800..0xDC00).contains(&hi)
                                && self.b.get(self.i) == Some(&b'\\')
                                && self.b.get(self.i.saturating_add(1)) == Some(&b'u')
                            {
                                let save = self.i;
                                self.i = self.i.saturating_add(2);
                                match self.hex4() {
                                    Some(lo) if (0xDC00..0xE000).contains(&lo) => {
                                        let cp = 0x10000u32
                                            .saturating_add((hi.saturating_sub(0xD800)).saturating_mul(0x400))
                                            .saturating_add(lo.saturating_sub(0xDC00));
                                        char::from_u32(cp).unwrap_or('\u{FFFD}')
                                    }
                                    _ => {
                                        self.i = save;
                                        '\u{FFFD}'
                                    }
                                }
                            } else {
                                char::from_u32(hi).unwrap_or('\u{FFFD}')
                            }
                        }
                        _ => return None,
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                0..=0x1f => return None,
                _ => out.push(c),
            }
        }
        String::from_utf8(out).ok()
    }
}

/// `JSON.parse(text)`; None where the JS throws.
pub fn parse(text: &str) -> Option<J> {
    let mut p = P { b: text.as_bytes(), i: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.i == p.b.len() { Some(v) } else { None }
}

impl J {
    /// `JSON.stringify(v)`.
    pub fn stringify(&self) -> String {
        let mut o = String::new();
        self.write(&mut o, None, 0);
        o
    }
    /// `JSON.stringify(v, null, indent)`.
    pub fn stringify_pretty(&self, indent: usize) -> String {
        let mut o = String::new();
        self.write(&mut o, Some(indent), 0);
        o
    }
    fn write(&self, o: &mut String, indent: Option<usize>, level: usize) {
        let nl = |o: &mut String, lv: usize| {
            if let Some(n) = indent {
                o.push('\n');
                o.push_str(&" ".repeat(n.saturating_mul(lv)));
            }
        };
        match self {
            J::Null => o.push_str("null"),
            J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            J::Num(n) => {
                if n.is_finite() {
                    o.push_str(&crate::write::js_num(*n));
                } else {
                    o.push_str("null");
                }
            }
            J::Str(s) => crate::util::push_json_str(o, s),
            J::Arr(a) => {
                if a.is_empty() {
                    o.push_str("[]");
                    return;
                }
                o.push('[');
                for (k, x) in a.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    nl(o, level.saturating_add(1));
                    x.write(o, indent, level.saturating_add(1));
                }
                nl(o, level);
                o.push(']');
            }
            J::Obj(m) => {
                if m.is_empty() {
                    o.push_str("{}");
                    return;
                }
                o.push('{');
                for (k, (n, x)) in m.iter().enumerate() {
                    if k > 0 {
                        o.push(',');
                    }
                    nl(o, level.saturating_add(1));
                    crate::util::push_json_str(o, n);
                    o.push(':');
                    if indent.is_some() {
                        o.push(' ');
                    }
                    x.write(o, indent, level.saturating_add(1));
                }
                nl(o, level);
                o.push('}');
            }
        }
    }
}
