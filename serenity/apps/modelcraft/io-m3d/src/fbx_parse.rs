//! io/fbx-parse.js: the FBX container, binary and ASCII, into one node tree (0.7 XF.4 / XF.6). Untrusted input: every
//! offset is checked against the file and against its parent's end; depth and size are capped as the JavaScript caps them.
//!
//! `Prop` is what a JavaScript property is: a number (an `L` that does not fit a Number exactly is its decimal text, as
//! the JavaScript gives it), a boolean, text, raw bytes, or a typed array (every array is a list of `f64` here: the
//! `f`, `d`, `l`, `i`, `b` and `c` arrays hold exactly the numbers the JavaScript's typed arrays hold).

use crate::i18n::t;
use crate::inflate::inflate_zlib;
use cc_m3d::js;

/// `FbxError`: a code (`damaged`, `not_fbx`, `unsupported`, `too_big`) and the sentence a person reads.
#[derive(Clone, Debug, PartialEq)]
pub struct FbxError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for FbxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FbxError {}

impl FbxError {
    pub fn new(code: &'static str, message: String) -> Self {
        FbxError { code, message }
    }
}

/// `bad(why)`: `new FbxError('damaged', t('fbx.damaged', { why }))`.
pub fn bad(why: &str) -> FbxError {
    FbxError::new("damaged", t("fbx.damaged", &[("why", why)]))
}

fn too_big() -> FbxError {
    FbxError::new("too_big", t("fbx.too_big", &[]))
}

/// A property of a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    Num(f64),
    Bool(bool),
    Str(String),
    Raw(Vec<u8>),
    Arr(Vec<f64>),
}

impl Prop {
    pub fn num(&self) -> Option<f64> {
        if let Prop::Num(v) = self { Some(*v) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let Prop::Str(s) = self { Some(s) } else { None }
    }
    pub fn arr(&self) -> Option<&[f64]> {
        if let Prop::Arr(a) = self { Some(a) } else { None }
    }
    /// `String(v)` of a property that is a number, text or boolean.
    pub fn to_js_string(&self) -> String {
        match self {
            Prop::Num(v) => js::num_str(*v),
            Prop::Bool(b) => b.to_string(),
            Prop::Str(s) => s.clone(),
            Prop::Raw(b) => b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
            Prop::Arr(a) => a.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join(","),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub props: Vec<Prop>,
    pub children: Vec<Node>,
}

/// What `parseFbx` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub binary: bool,
    pub version: f64,
    pub root: Node,
}

const MAGIC: &[u8] = b"Kaydara FBX Binary  \0";
const MAX_DEPTH: usize = 128;
const MAX_NODES: u64 = 5_000_000;
const ARRAY_BYTES: u64 = 1 << 30;
const TOTAL: i64 = 1 << 30;

/// `TextDecoder.decode`: UTF-8, bad bytes as U+FFFD, a leading byte order mark dropped.
pub fn decode_text(b: &[u8]) -> String {
    let b = b.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}

fn is_space(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(js::is_ws)
}

/// `isFbx(b)`: `binary`, `ascii` or none.
pub fn is_fbx(b: &[u8]) -> Option<&'static str> {
    if b.len() >= 23 && &b[..21] == MAGIC {
        return Some("binary");
    }
    let head = decode_text(&b[..b.len().min(2048)]);
    // /^\ufeff?\s*;\s*FBX\s/
    let h = head.strip_prefix('\u{feff}').unwrap_or(&head);
    let h = h.trim_start_matches(js::is_ws);
    if let Some(r) = h.strip_prefix(';') {
        let r = r.trim_start_matches(js::is_ws);
        if let Some(r) = r.strip_prefix("FBX") {
            if r.chars().next().is_some_and(js::is_ws) {
                return Some("ascii");
            }
        }
    }
    // /FBXHeaderExtension\s*:/
    let mut rest = head.as_str();
    while let Some(i) = rest.find("FBXHeaderExtension") {
        let r = &rest[i + "FBXHeaderExtension".len()..];
        if r.trim_start_matches(js::is_ws).starts_with(':') {
            return Some("ascii");
        }
        rest = &rest[i + 1..];
    }
    None
}

/// `parseFbx(input)`.
pub fn parse_fbx(b: &[u8]) -> Result<Tree, FbxError> {
    match is_fbx(b) {
        None => Err(FbxError::new("not_fbx", t("fbx.not_fbx", &[]))),
        Some("binary") => parse_binary(b),
        Some(_) => parse_ascii(b),
    }
}

// ------------------------------------------------------------------------------------------------- binary

fn u32le(b: &[u8], p: usize) -> u32 {
    b.get(p..p + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// `i64(dv, q)`: a Number when it fits exactly, else its decimal text.
fn i64_prop(b: &[u8], q: usize) -> Prop {
    let lo = u32le(b, q);
    let hi = u32le(b, q + 4) as i32;
    if (-0x200000..0x200000).contains(&hi) {
        return Prop::Num(f64::from(hi) * 4_294_967_296.0 + f64::from(lo));
    }
    let v = (i64::from(hi) << 32) | i64::from(lo);
    Prop::Str(v.to_string())
}

struct Bin<'a> {
    b: &'a [u8],
    wide: bool,
    head: usize,
    count: u64,
    budget: i64,
}

impl Bin<'_> {
    fn u(&self, p: usize) -> Result<u64, FbxError> {
        if self.wide {
            if p + 8 > self.b.len() {
                return Err(bad("a node header runs past the end"));
            }
            let lo = u64::from(u32le(self.b, p));
            let hi = u64::from(u32le(self.b, p + 4));
            if hi > 0x1fffff {
                return Err(bad("a node size is impossible"));
            }
            return Ok(hi * 4_294_967_296 + lo);
        }
        if p + 4 > self.b.len() {
            return Err(bad("a node header runs past the end"));
        }
        Ok(u64::from(u32le(self.b, p)))
    }

    /// One node record at p (inside [.., limit)) → (node | None for the null record, next position).
    fn node(&mut self, p: usize, limit: usize, depth: usize) -> Result<(Option<Node>, usize), FbxError> {
        if depth > MAX_DEPTH {
            return Err(bad("nodes nest too deeply"));
        }
        let head = self.head;
        if p + head > limit {
            return Err(bad("a node runs past its parent"));
        }
        let w = self.wide;
        let end = self.u(p)?;
        let nprops = self.u(p + if w { 8 } else { 4 })?;
        let plen = self.u(p + if w { 16 } else { 8 })?;
        let nlen = usize::from(self.b.get(p + if w { 24 } else { 12 }).copied().unwrap_or(0));
        if end == 0 {
            return Ok((None, p + head));
        }
        if end <= p as u64 || end > limit as u64 {
            return Err(bad("a node ends outside its parent"));
        }
        let end = end as usize;
        self.count += 1;
        if self.count > MAX_NODES {
            return Err(too_big());
        }
        let mut q = p + head;
        if q + nlen > end {
            return Err(bad("a node name runs past the node"));
        }
        let name = decode_text(&self.b[q..q + nlen]);
        q += nlen;
        let props_end = q as u64 + plen;
        if props_end > end as u64 {
            return Err(bad("a node's properties run past the node"));
        }
        let props_end = props_end as usize;
        let mut props: Vec<Prop> = Vec::new();
        let mut i = 0u64;
        while i < nprops {
            i += 1;
            if q >= props_end {
                return Err(bad("a node has fewer properties than it says"));
            }
            let tc = self.b[q];
            q += 1;
            let need = |q: usize, n: u64| -> Result<(), FbxError> {
                if q as u64 + n > props_end as u64 { Err(bad("a property runs past the node")) } else { Ok(()) }
            };
            let b = self.b;
            match tc {
                b'Y' => {
                    need(q, 2)?;
                    props.push(Prop::Num(f64::from(i16::from_le_bytes([b[q], b[q + 1]]))));
                    q += 2;
                }
                b'C' => {
                    need(q, 1)?;
                    props.push(Prop::Bool(b[q] != 0));
                    q += 1;
                }
                b'I' => {
                    need(q, 4)?;
                    props.push(Prop::Num(f64::from(u32le(b, q) as i32)));
                    q += 4;
                }
                b'F' => {
                    need(q, 4)?;
                    props.push(Prop::Num(f64::from(f32::from_bits(u32le(b, q)))));
                    q += 4;
                }
                b'D' => {
                    need(q, 8)?;
                    props.push(Prop::Num(f64::from_bits((u64::from(u32le(b, q + 4)) << 32) | u64::from(u32le(b, q)))));
                    q += 8;
                }
                b'L' => {
                    need(q, 8)?;
                    props.push(i64_prop(b, q));
                    q += 8;
                }
                b'S' | b'R' => {
                    need(q, 4)?;
                    let n = u64::from(u32le(b, q));
                    q += 4;
                    need(q, n)?;
                    let raw = &b[q..q + n as usize];
                    props.push(if tc == b'S' { Prop::Str(decode_text(raw)) } else { Prop::Raw(raw.to_vec()) });
                    q += n as usize;
                }
                b'f' | b'd' | b'l' | b'i' | b'b' | b'c' => {
                    need(q, 12)?;
                    let n = u64::from(u32le(b, q));
                    let enc = u32le(b, q + 4);
                    let blen = u64::from(u32le(b, q + 8));
                    q += 12;
                    need(q, blen)?;
                    let size: u64 = if tc == b'd' || tc == b'l' {
                        8
                    } else if tc == b'b' || tc == b'c' {
                        1
                    } else {
                        4
                    };
                    if n * size > ARRAY_BYTES {
                        return Err(too_big());
                    }
                    self.budget -= (n * size) as i64;
                    if self.budget < 0 {
                        return Err(too_big());
                    }
                    let blen = blen as usize;
                    let unpacked: Vec<u8>;
                    let raw: &[u8] = if enc == 0 {
                        if blen as u64 != n * size {
                            return Err(bad("an array has the wrong length"));
                        }
                        &b[q..q + blen]
                    } else if enc == 1 {
                        unpacked = inflate_zlib(&b[q..q + blen], (n * size) as usize)
                            .map_err(|e| bad(&format!("a packed array does not unpack ({e})")))?;
                        &unpacked
                    } else {
                        return Err(bad("an array is packed in an unknown way"));
                    };
                    q += blen;
                    props.push(Prop::Arr(typed_array(tc, raw, n as usize)));
                }
                _ => return Err(bad(&format!("a property has an unknown type ({tc})"))),
            }
        }
        q = props_end;
        let mut children = Vec::new();
        while q < end {
            if end - q == head && self.b[q..q + head].iter().all(|x| *x == 0) {
                q += head;
                break;
            }
            let (c, next) = self.node(q, end, depth + 1)?;
            q = next;
            let Some(c) = c else { break };
            children.push(c);
        }
        Ok((Some(Node { name, props, children }), end))
    }
}

fn typed_array(tc: u8, raw: &[u8], n: usize) -> Vec<f64> {
    let le4 = |i: usize| u32le(raw, i * 4);
    (0..n)
        .map(|i| match tc {
            b'f' => f64::from(f32::from_bits(le4(i))),
            b'd' => f64::from_bits((u64::from(u32le(raw, i * 8 + 4)) << 32) | u64::from(u32le(raw, i * 8))),
            b'i' => f64::from(le4(i) as i32),
            b'l' => {
                let lo = u32le(raw, i * 8);
                let hi = u32le(raw, i * 8 + 4) as i32;
                ((i64::from(hi) << 32) | i64::from(lo)) as f64
            }
            b'b' => f64::from(u8::from(raw.get(i).is_some_and(|x| *x != 0))),
            _ => f64::from(raw.get(i).copied().unwrap_or(0)),
        })
        .collect()
}

fn parse_binary(b: &[u8]) -> Result<Tree, FbxError> {
    if b.len() < 27 {
        return Err(FbxError::new("range", "Offset is outside the bounds of the DataView".into()));
    }
    let version = u32le(b, 23);
    if !(6000..=20000).contains(&version) {
        return Err(FbxError::new("unsupported", t("fbx.version", &[("version", &version.to_string())])));
    }
    let wide = version >= 7500;
    let head = if wide { 25 } else { 13 };
    let mut st = Bin { b, wide, head, count: 0, budget: TOTAL };
    let mut root = Node::default();
    let mut p = 27usize;
    while p + head <= b.len() {
        let (n, next) = st.node(p, b.len(), 0)?;
        let Some(n) = n else { break };
        root.children.push(n);
        p = next;
    }
    if root.children.is_empty() {
        return Err(bad("it holds no nodes"));
    }
    Ok(Tree { binary: true, version: f64::from(version), root })
}

// ------------------------------------------------------------------------------------------------- ASCII

struct Asc {
    t: Vec<u16>,
    i: usize,
    count: u64,
}

fn s16(v: &[u16]) -> String {
    String::from_utf16_lossy(v)
}

impl Asc {
    fn at(&self, i: usize) -> Option<u16> {
        self.t.get(i).copied()
    }
    fn is(&self, c: char) -> bool {
        self.at(self.i) == Some(c as u16)
    }
    fn ws(&mut self) {
        loop {
            while self.i < self.t.len() && is_space(self.t[self.i]) {
                self.i += 1;
            }
            if self.is(';') {
                while self.i < self.t.len() && self.t[self.i] != 10 {
                    self.i += 1;
                }
                continue;
            }
            return;
        }
    }
    fn blank(&mut self) {
        while self.i < self.t.len() && matches!(self.t[self.i], 32 | 9 | 13) {
            self.i += 1;
        }
    }
    fn ident(&mut self) -> String {
        let s = self.i;
        while self.i < self.t.len() && matches!(self.t[self.i], 48..=57 | 65..=90 | 97..=122 | 95 | 124) {
            self.i += 1;
        }
        s16(&self.t[s..self.i])
    }
    fn value(&mut self) -> Result<Prop, FbxError> {
        self.ws();
        if self.is('"') {
            self.i += 1;
            let s = self.i;
            while self.i < self.t.len() && self.t[self.i] != 34 {
                self.i += 1;
            }
            if self.i >= self.t.len() {
                return Err(bad("a string has no end"));
            }
            let v = s16(&self.t[s..self.i]);
            self.i += 1;
            return Ok(Prop::Str(v));
        }
        if self.is('*') {
            self.i += 1;
            let s0 = self.i;
            while self.i < self.t.len() && (48..=57).contains(&self.t[self.i]) {
                self.i += 1;
            }
            let n = js::str_num(&s16(&self.t[s0..self.i]));
            self.ws();
            if !self.is('{') {
                return Err(bad("an array has no body"));
            }
            self.i += 1;
            self.ws();
            if self.at(self.i) == Some(97) && self.at(self.i + 1) == Some(58) {
                self.i += 2;
            }
            let mut nums: Vec<f64> = Vec::new();
            loop {
                self.ws();
                if self.is('}') {
                    self.i += 1;
                    break;
                }
                if self.is(',') {
                    self.i += 1;
                    continue;
                }
                let s = self.i;
                while self.i < self.t.len() && matches!(self.t[self.i], 45 | 43 | 48..=57 | 46 | 101 | 69) {
                    self.i += 1;
                }
                if s == self.i {
                    return Err(bad("an array holds something that is not a number"));
                }
                nums.push(js::str_num(&s16(&self.t[s..self.i])));
                if nums.len() as u64 > ARRAY_BYTES / 8 {
                    return Err(too_big());
                }
            }
            if n.is_finite() && nums.len() as f64 != n {
                return Err(bad("an array has the wrong length"));
            }
            return Ok(Prop::Arr(nums));
        }
        let s = self.i;
        while self.i < self.t.len() && matches!(self.t[self.i], 45 | 43 | 48..=57 | 46 | 101 | 69 | 65..=90 | 97..=122 | 95) {
            self.i += 1;
        }
        let w = s16(&self.t[s..self.i]);
        if w == "T" || w == "Y" {
            return Ok(Prop::Bool(true));
        }
        if w == "F" || w == "N" {
            return Ok(Prop::Bool(false));
        }
        if w.is_empty() {
            return Err(bad("a value is missing"));
        }
        let digits = w.strip_prefix('-').unwrap_or(&w);
        if digits.len() >= 16 && digits.bytes().all(|c| c.is_ascii_digit()) {
            return Ok(Prop::Str(w));
        }
        let v = js::str_num(&w);
        Ok(if v.is_finite() { Prop::Num(v) } else { Prop::Str(w) })
    }
    fn body(&mut self, depth: usize) -> Result<Vec<Node>, FbxError> {
        if depth > MAX_DEPTH {
            return Err(bad("nodes nest too deeply"));
        }
        let mut out = Vec::new();
        loop {
            self.ws();
            if self.i >= self.t.len() || self.is('}') {
                return Ok(out);
            }
            let name = self.ident();
            if name.is_empty() {
                return Err(bad(&format!("a node has no name near character {}", self.i)));
            }
            self.ws();
            if !self.is(':') {
                return Err(bad(&format!("a node name has no colon near character {}", self.i)));
            }
            self.i += 1;
            self.count += 1;
            if self.count > MAX_NODES {
                return Err(too_big());
            }
            let mut node = Node { name, props: Vec::new(), children: Vec::new() };
            self.blank();
            while self.i < self.t.len() && !matches!(self.t[self.i], 10 | 123 | 125 | 59) {
                if self.is(',') {
                    self.i += 1;
                    self.blank();
                    if self.at(self.i) == Some(10) {
                        self.ws();
                    }
                    continue;
                }
                node.props.push(self.value()?);
                self.blank();
                if self.is(',') {
                    self.i += 1;
                    self.blank();
                    if self.at(self.i) == Some(10) {
                        self.ws();
                    }
                    continue;
                }
                break;
            }
            self.blank();
            if self.is('{') {
                self.i += 1;
                node.children = self.body(depth + 1)?;
                self.ws();
                if !self.is('}') {
                    return Err(bad("a node has no closing brace"));
                }
                self.i += 1;
            }
            out.push(node);
        }
    }
}

fn parse_ascii(b: &[u8]) -> Result<Tree, FbxError> {
    let text: Vec<u16> = decode_text(b).encode_utf16().collect();
    let mut a = Asc { t: text, i: 0, count: 0 };
    let root = Node { name: String::new(), props: Vec::new(), children: a.body(0)? };
    let ver = child(Some(&root), "FBXHeaderExtension").and_then(|h| child(Some(h), "FBXVersion")).and_then(|v| v.props.first());
    let version = ver.and_then(Prop::num).unwrap_or(0.0);
    Ok(Tree { binary: false, version, root })
}

/// `child(n, name)`: the first child of `n` named `name`.
pub fn child<'a>(n: Option<&'a Node>, name: &str) -> Option<&'a Node> {
    n?.children.iter().find(|c| c.name == name)
}

/// `kids(n, name)`: every child of `n` named `name`.
pub fn kids<'a>(n: Option<&'a Node>, name: &str) -> Vec<&'a Node> {
    n.map_or_else(Vec::new, |n| n.children.iter().filter(|c| c.name == name).collect())
}
