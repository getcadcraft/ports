//! acis/tokens.js — SAT text and SAB bytes → one list of records (cc-acis, docs/ACIS-READER.md § 2). Ported from
//! `modelcraft-0.17.0/app/acis/tokens.js` (shipped unchanged by CadCraft, ModelCraft and PartCraft).
//!
//! A record is a name (the save identifier joined with `-`: `plane-surface`) and its fields in order ([`Field`]). Reading
//! never fails with a panic: a damaged or cut-off file gives the records read so far, `cut` set and why (a message key,
//! see `acis_messages`).
//!
//! JS strings are UTF-16: SAT text is read as UTF-16 code units, so `@<length> <text>` counts as the JS counts. Bytes are
//! read as Latin-1 (one unit per byte), as `latin1()` does.

use crate::js;

/// `isSabHead` and the SAT / SAB reader limits (`LIMITS`).
pub const LIMIT_BYTES: usize = 64 * 1024 * 1024;
pub const LIMIT_RECORDS: usize = 2_000_000;
pub const LIMIT_FIELDS: usize = 1_000_000;
pub const LIMIT_DEPTH: usize = 32;
pub const LIMIT_STRING: usize = 65536;

/// One field of a record: a number (int or real), a pointer (`.i`, -1 = none), a string (word, `@`-string, SAB string),
/// a SAB logical, a SAB position / vector, a subtype start (its number in file order) or a subtype end.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Num(f64),
    Ptr(i64),
    Str(String),
    Bool(bool),
    Vec3([f64; 3]),
    Open(usize),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub name: String,
    pub f: Vec<Field>,
    /// the sequence number of a record written `-n name …`, else -1
    pub seq: i64,
}

/// `subtypes[n]`: the record index (-1 when its record was lost in re-indexing) and the field index of its `{`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Subtype {
    pub rec: i64,
    pub at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Sat,
    Sab,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Sat => "sat",
            Format::Sab => "sab",
        }
    }
}

/// What `tokenize` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub ok: bool,
    pub format: Option<Format>,
    pub version: i64,
    pub product: Option<String>,
    pub acis_version: Option<String>,
    pub date: Option<String>,
    pub mm_per_unit: f64,
    pub resabs: f64,
    pub resnor: f64,
    pub records: Vec<Record>,
    pub subtypes: Vec<Subtype>,
    pub history: bool,
    pub cut: bool,
    /// a message key (`ccacis.why.*`)
    pub why: Option<&'static str>,
}

impl Tokens {
    fn blank(format: Option<Format>) -> Tokens {
        Tokens {
            ok: true,
            format,
            version: 0,
            product: None,
            acis_version: None,
            date: None,
            mm_per_unit: 0.0,
            resabs: 0.0,
            resnor: 0.0,
            records: Vec::new(),
            subtypes: Vec::new(),
            history: false,
            cut: false,
            why: None,
        }
    }
}

/// The JS `fail(why)`: `{ ok: false, records: [], subtypes: [], why }`.
fn fail(why: &'static str) -> Tokens {
    let mut t = Tokens::blank(None);
    t.ok = false;
    t.why = Some(why);
    t
}

/// What `tokenize` is given: SAT text or bytes (SAT or SAB).
#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// `tokenize(input)`.
pub fn tokenize(input: Input<'_>) -> Tokens {
    match input {
        Input::Text(s) => tokenize_text(s),
        Input::Bytes(b) => tokenize_bytes(b),
    }
}

/// `tokenize(string)`.
pub fn tokenize_text(s: &str) -> Tokens {
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.len() > LIMIT_BYTES {
        return fail("ccacis.why.too_big");
    }
    sat(&units)
}

/// `tokenize(Uint8Array)`: SAB when it starts with the SAB header, else SAT text read as Latin-1.
pub fn tokenize_bytes(b: &[u8]) -> Tokens {
    if is_sab_head(b) {
        return sab(b);
    }
    if b.len() > LIMIT_BYTES {
        return fail("ccacis.why.too_big");
    }
    let units: Vec<u16> = b.iter().map(|&x| u16::from(x)).collect();
    sat(&units)
}

/// `isSabHead(b)`.
pub fn is_sab_head(b: &[u8]) -> bool {
    match b.get(..15) {
        Some(h) => h == b"ACIS BinaryFile" || h == b"ASM BinaryFile4",
        None => false,
    }
}

/// `isClose(t)`.
pub fn is_close(f: &Field) -> bool {
    matches!(f, Field::Close)
}
/// `isOpen(t)`.
pub fn is_open(f: &Field) -> bool {
    matches!(f, Field::Open(_))
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&x| char::from(x)).collect()
}

fn units_str(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

fn is_ws(c: u16) -> bool {
    matches!(c, 32 | 9 | 10 | 13 | 12 | 11)
}

fn end_of_data(w: &str) -> bool {
    w == "End-of-ACIS-data" || w == "End-of-ASM-data"
}
fn history_of_data(w: &str) -> bool {
    w == "Begin-of-ACIS-History-Data" || w == "Begin-of-ASM-History-Data"
}
/// `/^[A-Za-z_][\w-]*$/` with `name.length <= 256`.
fn good_name(n: &str) -> bool {
    let mut it = n.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    it.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// `Number.isInteger(x)`.
fn is_int(x: f64) -> bool {
    js::is_integer(x)
}

/// `/^[-+]?(\d|\.\d)/`.
fn looks_numeric(w: &str) -> bool {
    let b = w.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'-') | Some(b'+')) {
        i = 1;
    }
    match b.get(i) {
        Some(c) if c.is_ascii_digit() => true,
        Some(b'.') => matches!(b.get(i + 1), Some(c) if c.is_ascii_digit()),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------- SAT text

struct Sat<'a> {
    s: &'a [u16],
    p: usize,
}

impl Sat<'_> {
    fn at(&self, i: usize) -> Option<u16> {
        self.s.get(i).copied()
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.at(self.p) {
            if !is_ws(c) {
                break;
            }
            self.p += 1;
        }
    }
    /// the next white-space separated word (`{ } #` end a word too), or None at the end
    fn word(&mut self) -> Option<String> {
        self.skip_ws();
        let c = self.at(self.p)?;
        if c == 0x7B || c == 0x7D || c == 0x23 {
            self.p += 1;
            return Some(units_str(&[c]));
        }
        let a = self.p;
        while let Some(k) = self.at(self.p) {
            if is_ws(k) || k == 0x7B || k == 0x7D || k == 0x23 {
                break;
            }
            self.p += 1;
        }
        Some(units_str(self.s.get(a..self.p).unwrap_or(&[])))
    }
    fn line_end(&mut self) {
        while let Some(c) = self.at(self.p) {
            if c == 10 {
                break;
            }
            self.p += 1;
        }
        if self.p < self.s.len() {
            self.p += 1;
        }
    }
    /// `s.slice(p, p + len)`, p moving past it
    fn take(&mut self, len: usize) -> String {
        let a = self.p.min(self.s.len());
        let b = self.p.saturating_add(len).min(self.s.len());
        self.p = self.p.saturating_add(len);
        units_str(self.s.get(a..b).unwrap_or(&[]))
    }
    /// the header's `"<length> <text>"`
    fn header_str(&mut self) -> Option<String> {
        let w = self.word();
        let len = match &w {
            Some(w) if w.starts_with('@') => js::str_num(w.get(1..).unwrap_or("")),
            Some(w) => js::str_num(w),
            None => 0.0,
        };
        if !is_int(len) || !(0.0..=4096.0).contains(&len) {
            return None;
        }
        if self.at(self.p) == Some(32) {
            self.p += 1;
        }
        Some(self.take(len as usize))
    }
}

fn sat(s: &[u16]) -> Tokens {
    let mut out = Tokens::blank(Some(Format::Sat));
    let mut st = Sat { s, p: 0 };
    // header: version, records, entities, history flag
    let mut head = [f64::NAN; 4];
    for h in head.iter_mut() {
        *h = match st.word() {
            Some(w) => js::str_num(&w),
            None => f64::NAN,
        };
    }
    if !head.iter().take(3).all(|&x| is_int(x)) {
        return fail("ccacis.why.not_acis");
    }
    if head[0] < 100.0 || head[0] > 100000.0 {
        return fail("ccacis.why.not_acis");
    }
    out.version = head[0] as i64;
    // line 2 (from FILEINFO_VERSION 2.0): product, ACIS version, date
    if out.version >= 200 {
        out.product = st.header_str();
        out.acis_version = st.header_str();
        out.date = st.header_str();
        if out.product.is_none() || out.acis_version.is_none() {
            return fail("ccacis.why.not_acis");
        }
    } else {
        st.line_end();
    }
    // line 3: mm per unit, resabs, resnor ( Number(null) is 0 in the JS )
    let mut reals = [0.0f64; 3];
    for r in reals.iter_mut() {
        *r = match st.word() {
            Some(w) => js::str_num(&w),
            None => 0.0,
        };
    }
    if !reals.iter().all(|x| x.is_finite()) {
        return fail("ccacis.why.not_acis");
    }
    out.mm_per_unit = reals[0];
    out.resabs = reals[1];
    out.resnor = reals[2];
    // records
    let mut in_rec = false;
    let mut depth: i64 = 0;
    let mut seq_used = false;
    let n = s.len();
    loop {
        let w = match st.word() {
            Some(w) => w,
            None => {
                if in_rec {
                    out.records.pop();
                }
                out.cut = true;
                out.why = Some("ccacis.why.cut_off");
                break;
            }
        };
        if !in_rec {
            if end_of_data(&w) {
                break;
            }
            if history_of_data(&w) {
                out.history = true;
                break;
            }
            let mut name = w.clone();
            let mut seq: i64 = -1;
            if w.starts_with('-') && all_digits(w.get(1..).unwrap_or("")) {
                // seq = -+w
                let v = js::str_num(&w);
                seq = (-v) as i64;
                seq_used = true;
                match st.word() {
                    Some(nm) => name = nm,
                    None => {
                        out.cut = true;
                        out.why = Some("ccacis.why.cut_off");
                        break;
                    }
                }
            }
            if !good_name(&name) || name.len() > 256 {
                out.ok = false;
                out.why = Some("ccacis.why.unknown_data");
                break;
            }
            if out.records.len() >= LIMIT_RECORDS {
                out.ok = false;
                out.why = Some("ccacis.why.too_many_records");
                break;
            }
            out.records.push(Record { name, f: Vec::new(), seq });
            in_rec = true;
            depth = 0;
            continue;
        }
        let ri = out.records.len().saturating_sub(1);
        if w == "#" {
            if depth != 0 {
                out.ok = false;
                out.why = Some("ccacis.why.unknown_data");
                break;
            }
            in_rec = false;
            continue;
        }
        let flen = out.records.get(ri).map_or(0, |r| r.f.len());
        if flen >= LIMIT_FIELDS {
            out.ok = false;
            out.why = Some("ccacis.why.too_many_fields");
            break;
        }
        let field: Field;
        if w == "{" {
            depth += 1;
            if depth > LIMIT_DEPTH as i64 {
                out.ok = false;
                out.why = Some("ccacis.why.too_deep");
                break;
            }
            let k = out.subtypes.len();
            out.subtypes.push(Subtype { rec: ri as i64, at: flen });
            field = Field::Open(k);
        } else if w == "}" {
            depth -= 1;
            if depth < 0 {
                out.ok = false;
                out.why = Some("ccacis.why.unknown_data");
                break;
            }
            field = Field::Close;
        } else {
            let c = w.as_bytes().first().copied().unwrap_or(0);
            if c == b'$' {
                let i = js::str_num(w.get(1..).unwrap_or(""));
                if !is_int(i) {
                    out.ok = false;
                    out.why = Some("ccacis.why.unknown_data");
                    break;
                }
                field = Field::Ptr(i as i64);
            } else if c == b'@' && all_digits(w.get(1..).unwrap_or("")) {
                // "@<length> <text>" (AT_VERSION 7.0): the text may hold spaces
                let len = js::str_num(w.get(1..).unwrap_or(""));
                if len > LIMIT_STRING as f64 {
                    out.ok = false;
                    out.why = Some("ccacis.why.unknown_data");
                    break;
                }
                let len = len as usize;
                if st.at(st.p) == Some(32) {
                    st.p += 1;
                }
                if st.p + len > n {
                    out.records.pop();
                    out.cut = true;
                    out.why = Some("ccacis.why.cut_off");
                    break;
                }
                field = Field::Str(st.take(len));
            } else if (c.is_ascii_digit() || c == b'-' || c == b'+' || c == b'.') && {
                let v = js::str_num(&w);
                v.is_finite() || looks_numeric(&w)
            } {
                let v = js::str_num(&w);
                field = Field::Num(if v.is_finite() { v } else { f64::NAN });
            } else {
                field = Field::Str(w);
            }
        }
        if let Some(r) = out.records.get_mut(ri) {
            r.f.push(field);
        }
    }
    if seq_used {
        reindex(&mut out);
    }
    out
}

/// With sequence numbers, a pointer names a sequence number: put each record at its own number.
fn reindex(out: &mut Tokens) {
    let max = out.records.iter().map(|r| r.seq).max().unwrap_or(-1);
    if max >= LIMIT_RECORDS as i64 {
        out.ok = false;
        out.why = Some("ccacis.why.too_many_records");
        return;
    }
    if out.records.iter().enumerate().all(|(i, r)| r.seq == i as i64) {
        return;
    }
    let size = (max + 1).max(0) as usize;
    let mut by: Vec<Option<Record>> = vec![None; size];
    let mut moved: Vec<Option<usize>> = vec![None; out.records.len()];
    for (i, r) in std::mem::take(&mut out.records).into_iter().enumerate() {
        if r.seq >= 0 {
            let k = r.seq as usize;
            if let Some(slot) = by.get_mut(k) {
                if slot.is_none() {
                    *slot = Some(r);
                    if let Some(m) = moved.get_mut(i) {
                        *m = Some(k);
                    }
                }
            }
        }
    }
    for stp in out.subtypes.iter_mut() {
        stp.rec = match usize::try_from(stp.rec).ok().and_then(|i| moved.get(i).copied().flatten()) {
            Some(k) => k as i64,
            None => -1,
        };
    }
    out.records = by.into_iter().map(|r| r.unwrap_or(Record { name: String::new(), f: Vec::new(), seq: -1 })).collect();
}

// ---------------------------------------------------------------------------------------------------- SAB bytes

/// One tagged SAB value.
enum Val {
    /// the data stops / is unknown (`out.why` says which)
    Undef,
    Str(String),
    Num(f64),
    Bool(bool),
    Ptr(i64),
    Vec3([f64; 3]),
    Id {
        id: String,
        sub: bool,
    },
    Open,
    Close,
    End,
}

struct Sab<'a> {
    b: &'a [u8],
    p: usize,
}

impl Sab<'_> {
    fn n(&self) -> usize {
        self.b.len()
    }
    fn le<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.b.get(at..at.checked_add(N)?)?.try_into().ok()
    }
    fn str_(&mut self, len: usize) -> Option<String> {
        if len > LIMIT_STRING || self.p + len > self.n() {
            return None;
        }
        let s = latin1(self.b.get(self.p..self.p + len)?);
        self.p += len;
        Some(s)
    }
}

fn sab(b: &[u8]) -> Tokens {
    let mut out = Tokens::blank(Some(Format::Sab));
    if b.len() > LIMIT_BYTES {
        return fail("ccacis.why.too_big");
    }
    let n = b.len();
    let mut st = Sab { b, p: 15 };
    if n < 15 + 16 {
        let mut t = fail("ccacis.why.cut_off");
        t.format = Some(Format::Sab);
        t.cut = true;
        return t;
    }
    let ver = st.le::<4>(st.p).map_or(0, i32::from_le_bytes);
    st.p += 4;
    // three header numbers: int32 in every sample, ASM's files included; else try 8 bytes once
    let mut w = 4usize;
    if b.get(st.p + 12).copied() != Some(7) && n > st.p + 24 && b.get(st.p + 24).copied() == Some(7) {
        w = 8;
    }
    st.p += 3 * w;
    if !(100..=100000).contains(&ver) {
        return fail("ccacis.why.not_acis");
    }
    out.version = i64::from(ver);
    // header strings and reals (FILEINFO 2.0+)
    if out.version >= 200 {
        let a = sab_value(&mut st, &mut out);
        let c = sab_value(&mut st, &mut out);
        let d = sab_value(&mut st, &mut out);
        match (a, c) {
            (Val::Str(a), Val::Str(c)) => {
                out.product = Some(a);
                out.acis_version = Some(c);
                out.date = Some(match d {
                    Val::Str(d) => d,
                    _ => String::new(),
                });
            }
            _ => {
                out.ok = false;
                if out.why.is_none() {
                    out.why = Some("ccacis.why.not_acis");
                }
                return out;
            }
        }
    }
    let mut reals = [0.0f64; 3];
    let mut good = true;
    for r in reals.iter_mut() {
        match sab_value(&mut st, &mut out) {
            Val::Num(x) => *r = x,
            _ => good = false,
        }
    }
    if !good {
        out.ok = false;
        if out.why.is_none() {
            out.why = Some("ccacis.why.not_acis");
        }
        return out;
    }
    out.mm_per_unit = reals[0];
    out.resabs = reals[1];
    out.resnor = reals[2];
    let mut in_rec = false;
    let mut name: Vec<String> = Vec::new();
    let mut depth: i64 = 0;
    loop {
        let v = sab_value(&mut st, &mut out);
        if let Val::Undef = v {
            if in_rec {
                out.records.pop();
            }
            if out.why.is_none() {
                out.cut = true;
                out.why = Some("ccacis.why.cut_off");
            }
            break;
        }
        if !in_rec {
            // a record starts with its identifiers: sub-identifiers (tag 14) then the identifier (tag 13)
            if let Val::Id { id, sub } = v {
                name.push(id);
                if sub {
                    continue;
                }
                let full = name.join("-");
                name.clear();
                if end_of_data(&full) {
                    break;
                }
                if history_of_data(&full) {
                    out.history = true;
                    break;
                }
                if out.records.len() >= LIMIT_RECORDS {
                    out.ok = false;
                    out.why = Some("ccacis.why.too_many_records");
                    break;
                }
                out.records.push(Record { name: full, f: Vec::new(), seq: -1 });
                in_rec = true;
                depth = 0;
                continue;
            }
            out.ok = false;
            out.why = Some("ccacis.why.unknown_data");
            break;
        }
        if let Val::End = v {
            if depth != 0 {
                out.ok = false;
                out.why = Some("ccacis.why.unknown_data");
                break;
            }
            in_rec = false;
            continue;
        }
        let ri = out.records.len().saturating_sub(1);
        let flen = out.records.get(ri).map_or(0, |r| r.f.len());
        if flen >= LIMIT_FIELDS {
            out.ok = false;
            out.why = Some("ccacis.why.too_many_fields");
            break;
        }
        let field = match v {
            Val::Open => {
                depth += 1;
                if depth > LIMIT_DEPTH as i64 {
                    out.ok = false;
                    out.why = Some("ccacis.why.too_deep");
                    break;
                }
                let k = out.subtypes.len();
                out.subtypes.push(Subtype { rec: ri as i64, at: flen });
                Field::Open(k)
            }
            Val::Close => {
                depth -= 1;
                if depth < 0 {
                    out.ok = false;
                    out.why = Some("ccacis.why.unknown_data");
                    break;
                }
                Field::Close
            }
            // identifiers inside a record (subtype names, words) read as words
            Val::Id { id, .. } => Field::Str(id),
            Val::Str(s) => Field::Str(s),
            Val::Num(x) => Field::Num(x),
            Val::Bool(x) => Field::Bool(x),
            Val::Ptr(i) => Field::Ptr(i),
            Val::Vec3(x) => Field::Vec3(x),
            Val::End | Val::Undef => break,
        };
        if let Some(r) = out.records.get_mut(ri) {
            r.f.push(field);
        }
    }
    out
}

/// One tagged value of a SAB, or `Undef` when the data stops / is unknown.
fn sab_value(st: &mut Sab<'_>, out: &mut Tokens) -> Val {
    let n = st.n();
    if st.p >= n {
        out.cut = true;
        out.why = Some("ccacis.why.cut_off");
        return Val::Undef;
    }
    let tag = st.b.get(st.p).copied().unwrap_or(0);
    st.p += 1;
    macro_rules! need {
        ($k:expr) => {
            if st.p + $k > n {
                out.cut = true;
                out.why = Some("ccacis.why.cut_off");
                return Val::Undef;
            }
        };
    }
    macro_rules! take {
        ($t:ty, $k:expr) => {{
            let v = st.le::<$k>(st.p).map_or(0 as $t, <$t>::from_le_bytes);
            st.p += $k;
            v
        }};
    }
    match tag {
        2 => {
            need!(1);
            let v = st.b.get(st.p).copied().unwrap_or(0);
            st.p += 1;
            Val::Num(f64::from(v))
        }
        3 => {
            need!(2);
            Val::Num(f64::from(take!(i16, 2)))
        }
        4 | 21 => {
            need!(4);
            Val::Num(f64::from(take!(i32, 4)))
        }
        5 => {
            need!(4);
            Val::Num(f64::from(take!(f32, 4)))
        }
        6 => {
            need!(8);
            Val::Num(take!(f64, 8))
        }
        7 | 13 | 14 | 18 => {
            need!(1);
            let len = usize::from(st.b.get(st.p).copied().unwrap_or(0));
            st.p += 1;
            need!(len);
            let s = st.str_(len).unwrap_or_default();
            if tag == 7 { Val::Str(s) } else { Val::Id { id: s, sub: tag == 14 } }
        }
        8 => {
            need!(2);
            let len = usize::from(take!(u16, 2));
            need!(len);
            Val::Str(st.str_(len).unwrap_or_default())
        }
        9 => {
            need!(4);
            let len = take!(u32, 4) as usize;
            if len > LIMIT_STRING {
                out.ok = false;
                out.why = Some("ccacis.why.unknown_data");
                return Val::Undef;
            }
            need!(len);
            Val::Str(st.str_(len).unwrap_or_default())
        }
        10 => Val::Bool(true),
        11 => Val::Bool(false),
        12 => {
            need!(4);
            Val::Ptr(i64::from(take!(i32, 4)))
        }
        15 => Val::Open,
        16 => Val::Close,
        17 => Val::End,
        19 | 20 => {
            need!(24);
            let x = take!(f64, 8);
            let y = take!(f64, 8);
            let z = take!(f64, 8);
            Val::Vec3([x, y, z])
        }
        _ => {
            out.ok = false;
            out.why = Some("ccacis.why.unknown_data");
            Val::Undef
        }
    }
}
