//! fixups.js: IFC fix-ups, ready changes run on an IFC file that give back a new file. A fix-up works on the file's
//! entities as lines: every line it does not need to change is copied byte for byte; what it removes it removes whole;
//! what it changes it writes anew. Messages are codes (`fixup.moved`, ...) with plain parameters (a [`J`] object each).
//!
//! The JS `Doc` (an unedited [`IfcFile`] with its own edit map, lines as Latin-1 text) is [`Doc`]. A user's `/re/flags`
//! text goes through the [`crate::jsregex`] engine (a hostile pattern ends in an error, which the fix-up reports as
//! `fixup.unreadable`, as the JS reports a pattern that throws); the fixed scanners (`remapText`, the header and the
//! new-id patterns) are written out by hand.
//!
//! Differences from the JS, all in what a Rust string cannot hold: a lone surrogate in a name shows as U+FFFD in a
//! message; `inputs.records` holds only well-formed records (file, kind, x, y, z, turn); a user pattern whose counted
//! repetitions would need more than the engine's program limit is an error, not a match.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::js_json::J;
use crate::jsmath::{self, JsMath};
use crate::jsregex::{JsRegExp, ReError};
use crate::model::{IfcFile, id_key};
use crate::places::{self, PLACES_PSET, Place, PlaceRecord};
use crate::schema::Schema;
use crate::step::StepError;
use crate::util::{is_js_space, js_number, usize_f64};
use crate::value::{JsStr, Value};
use crate::write::{RealType, format_string, format_value, js_num};

const FOOT: &[u8] = b"ENDSEC;\nEND-ISO-10303-21;\n";

/// Why a fix-up stopped: asked to (`cancelled`), or an error the JS throws (a damaged line, a bad value).
#[derive(Clone, Debug, PartialEq)]
pub enum FixError {
    Cancelled,
    Thrown(String),
}
impl From<StepError> for FixError {
    fn from(e: StepError) -> FixError {
        FixError::Thrown(e.0)
    }
}
impl From<ReError> for FixError {
    fn from(e: ReError) -> FixError {
        FixError::Thrown(e.to_string())
    }
}
impl std::fmt::Display for FixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FixError::Cancelled => f.write_str("cancelled"),
            FixError::Thrown(s) => f.write_str(s),
        }
    }
}
impl std::error::Error for FixError {}
type R<T> = Result<T, FixError>;

/// `opts`: `progress(fraction)` and `cancelled() -> bool`.
#[derive(Clone, Copy, Default)]
pub struct Opts<'f> {
    pub progress: Option<&'f dyn Fn(f64)>,
    pub cancelled: Option<&'f dyn Fn() -> bool>,
}

fn tick(opts: &Opts<'_>, i: usize, n: usize) -> R<()> {
    if i & 1023 == 0 {
        if let Some(p) = opts.progress {
            p(if n > 0 { usize_f64(i) / usize_f64(n) } else { 1.0 });
        }
        if opts.cancelled.is_some_and(|c| c()) {
            return Err(FixError::Cancelled);
        }
    }
    Ok(())
}

/// One input file: `{ name, bytes }`.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}

// ---------------------------------------------------------------------------------------------------------------- small JS helpers

fn jn(x: f64) -> J {
    J::Num(x)
}
fn ju(n: usize) -> J {
    J::Num(usize_f64(n))
}
fn jstr(s: &str) -> J {
    J::Str(s.to_string())
}
fn jjs(s: &JsStr) -> J {
    J::Str(s.lossy().into_owned())
}
fn msg(code: &str, kv: Vec<(&str, J)>) -> J {
    let mut o = vec![("code".to_string(), jstr(code))];
    for (k, v) in kv {
        o.push((k.to_string(), v));
    }
    J::Obj(o)
}
fn trim_js(s: &str) -> &str {
    s.trim_matches(|c: char| is_js_space(u32::from(c)))
}
/// `s.slice(0, n)` on UTF-16 units (a split pair shows as U+FFFD).
fn slice16(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}
fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn latin1_units(b: &[u8]) -> Vec<u16> {
    b.iter().map(|&x| u16::from(x)).collect()
}
/// `latin1(text)`: the low byte of each unit.
fn latin1_bytes(u: &[u16]) -> Vec<u8> {
    u.iter().map(|&x| u8::try_from(x & 255).unwrap_or(0)).collect()
}
/// `bytes.subarray(a, b)` for any numbers.
fn subarray(b: &[u8], a: i64, e: i64) -> &[u8] {
    let n = i64::try_from(b.len()).unwrap_or(i64::MAX);
    let fix = |x: i64| if x < 0 { (n.saturating_add(x)).max(0) } else { x.min(n) };
    let (s, e) = (fix(a), fix(e));
    if s >= e {
        return &[];
    }
    let (Ok(s), Ok(e)) = (usize::try_from(s), usize::try_from(e)) else { return &[] };
    b.get(s..e).unwrap_or(&[])
}

/// JS truthiness of a ref's number.
fn tid(id: f64) -> bool {
    id != 0.0 && !id.is_nan()
}
fn vtruthy(v: Option<&Value>) -> bool {
    v.is_some_and(Value::truthy)
}
fn vref(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_ref_id)
}
fn enum_name(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::Enum(e)) => Some(e),
        _ => None,
    }
}
/// `refList(v)`: the ids of a list of references, or of one reference.
fn ref_list(v: Option<&Value>) -> Vec<f64> {
    match v {
        Some(Value::List(l)) => l.iter().filter_map(Value::as_ref_id).collect(),
        Some(Value::Ref(n)) => vec![*n],
        _ => Vec::new(),
    }
}
fn collect(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::Ref(n) => out.push(*n),
        Value::Typed(t) => collect(&t.1, out),
        Value::List(l) => {
            for x in l.iter() {
                collect(x, out);
            }
        }
        _ => {}
    }
}

/// `String(v)` of a raw value (`null` as "null" when `nullish` is Some).
fn js_string_of(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Num(n) => crate::upgrade::js_num_any(*n),
        Value::Str(s) => s.lossy().into_owned(),
        Value::List(l) => {
            l.iter().map(|x| if matches!(x, Value::Null) { String::new() } else { js_string_of(x) }).collect::<Vec<_>>().join(",")
        }
        _ => "[object Object]".into(),
    }
}
/// `String(v || '')`
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if x.truthy() => js_string_of(x),
        _ => String::new(),
    }
}
/// `'' + v` (undefined as "undefined").
fn js_concat_of(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(x) => js_string_of(x),
    }
}

/// `JSON.stringify(v)` of a raw value, as a JSON value.
fn value_j(v: &Value) -> J {
    match v {
        Value::Null => J::Null,
        Value::Derived => J::Obj(vec![("derived".into(), J::Bool(true))]),
        Value::Num(n) => J::Num(*n),
        Value::Str(s) => jjs(s),
        Value::Ref(n) => J::Obj(vec![("ref".into(), J::Num(*n))]),
        Value::Enum(e) => J::Obj(vec![("enum".into(), jstr(e))]),
        Value::Bin(b) => J::Obj(vec![("bin".into(), jstr(b))]),
        Value::Typed(t) => J::Obj(vec![("typed".into(), jstr(&t.0)), ("value".into(), value_j(&t.1))]),
        Value::List(l) => J::Arr(l.iter().map(value_j).collect()),
    }
}
fn opt_value_j(v: Option<&Value>) -> Option<J> {
    v.map(value_j)
}
fn push_opt(o: &mut Vec<(String, J)>, k: &str, v: Option<J>) {
    if let Some(v) = v {
        o.push((k.to_string(), v));
    }
}

/// `JSON.stringify(a) === JSON.stringify(b)` for raw values.
fn json_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => json_num(*x) == json_num(*y),
        (Value::Num(x), Value::Null) | (Value::Null, Value::Num(x)) => !x.is_finite(),
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| json_same(p, q)),
        (Value::Typed(x), Value::Typed(y)) => x.0 == y.0 && json_same(&x.1, &y.1),
        _ => a == b,
    }
}
fn json_num(x: f64) -> String {
    if x.is_finite() { js_num(x) } else { "null".into() }
}

/// `Number(x.toPrecision(15))`: the 16th digit decides (half up, as `toPrecision` does on the exact value).
fn rnd(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let s = format!("{:.40e}", x.abs());
    let Some((mant, ex)) = s.split_once('e') else { return x };
    let digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).collect();
    let Ok(mut e10) = ex.parse::<i32>() else { return x };
    let mut n: Vec<u8> = digits.iter().take(15).map(|d| d.saturating_sub(b'0')).collect();
    let round_up = digits.get(15).is_some_and(|d| *d >= b'5');
    if round_up {
        let mut i = n.len();
        loop {
            if i == 0 {
                n.insert(0, 1);
                n.truncate(15);
                e10 = e10.saturating_add(1);
                break;
            }
            i = i.saturating_sub(1);
            if let Some(d) = n.get_mut(i) {
                if *d == 9 {
                    *d = 0;
                } else {
                    *d = d.saturating_add(1);
                    break;
                }
            }
        }
    }
    let mut t = String::new();
    if x < 0.0 {
        t.push('-');
    }
    for (k, d) in n.iter().enumerate() {
        if k == 1 {
            t.push('.');
        }
        t.push(char::from(b'0'.saturating_add(*d)));
    }
    t.push('e');
    t.push_str(&e10.to_string());
    t.parse::<f64>().unwrap_or(x)
}

/// A JS array's `String(...)` of a JSON input value.
fn j_string(v: &J) -> String {
    match v {
        J::Null => "null".into(),
        J::Bool(b) => b.to_string(),
        J::Num(n) => crate::upgrade::js_num_any(*n),
        J::Str(s) => s.clone(),
        J::Arr(a) => a.iter().map(|x| if matches!(x, J::Null) { String::new() } else { j_string(x) }).collect::<Vec<_>>().join(","),
        J::Obj(_) => "[object Object]".into(),
    }
}
/// `String(inp.x || '')`
fn j_or_empty(v: Option<&J>) -> String {
    match v {
        Some(x) if x.truthy() => j_string(x),
        _ => String::new(),
    }
}
fn j_is_str(v: Option<&J>, s: &str) -> bool {
    matches!(v, Some(J::Str(x)) if x == s)
}

/// `Object.fromEntries([...m].sort())`: entries sorted as the strings "key,count", array-index keys first.
fn obj_of_counts(m: &[(String, usize)]) -> J {
    let mut rows: Vec<(String, usize)> = m.to_vec();
    rows.sort_by(|a, b| {
        let x: Vec<u16> = format!("{},{}", a.0, a.1).encode_utf16().collect();
        let y: Vec<u16> = format!("{},{}", b.0, b.1).encode_utf16().collect();
        x.cmp(&y)
    });
    let is_index = |k: &str| {
        k == "0"
            || (!k.starts_with('0')
                && !k.is_empty()
                && k.len() <= 10
                && k.bytes().all(|c| c.is_ascii_digit())
                && k.parse::<u64>().is_ok_and(|n| n < 4_294_967_295))
    };
    let mut ints: Vec<(u64, String, usize)> =
        rows.iter().filter(|(k, _)| is_index(k)).filter_map(|(k, v)| k.parse::<u64>().ok().map(|n| (n, k.clone(), *v))).collect();
    ints.sort_by_key(|x| x.0);
    let mut out: Vec<(String, J)> = ints.into_iter().map(|(_, k, v)| (k, ju(v))).collect();
    for (k, v) in rows {
        if !is_index(&k) {
            out.push((k, ju(v)));
        }
    }
    J::Obj(out)
}

/// `Map` counting: keys in first-seen order.
fn bump(m: &mut Vec<(String, usize)>, k: &str) {
    if let Some(e) = m.iter_mut().find(|e| e.0 == k) {
        e.1 = e.1.saturating_add(1);
    } else {
        m.push((k.to_string(), 1));
    }
}

/// An insertion-ordered set of ids.
#[derive(Default, Clone)]
struct OSet {
    v: Vec<f64>,
    s: HashSet<u64>,
}
impl OSet {
    fn add(&mut self, id: f64) -> bool {
        if self.s.insert(id_key(id)) {
            self.v.push(id);
            true
        } else {
            false
        }
    }
    fn has(&self, id: f64) -> bool {
        self.s.contains(&id_key(id))
    }
    fn len(&self) -> usize {
        self.v.len()
    }
}

// ---------------------------------------------------------------------------------------------------------------- regular expressions

/// A fixed pattern of this file: no step limit that could cut a long line short.
fn fixed_re(src: &str, flags: &str) -> R<JsRegExp> {
    let mut re = JsRegExp::new(src, flags)?;
    re.step_limit = 4_000_000_000;
    Ok(re)
}

/// `glob(pat)`: `/re/flags` as a regular expression (a syntax error falls back to a glob), else `*` and `?` over the whole text.
fn glob(pat: &str) -> R<JsRegExp> {
    let p = trim_js(pat);
    if p.starts_with('/')
        && let Some(last) = p.rfind('/')
        && last > 0
    {
        let body = p.get(1..last).unwrap_or("");
        let fl = p.get(last.saturating_add(1)..).unwrap_or("");
        match JsRegExp::new(body, if fl.is_empty() { "i" } else { fl }) {
            Ok(re) => return Ok(re),
            Err(ReError::Syntax(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let mut src = String::from("^");
    for c in p.chars() {
        match c {
            '.' | '+' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\' => {
                src.push('\\');
                src.push(c);
            }
            '*' => src.push_str(".*"),
            '?' => src.push('.'),
            c => src.push(c),
        }
    }
    src.push('$');
    Ok(JsRegExp::new(&src, "i")?)
}
fn gtest(g: &JsRegExp, s: &JsStr) -> R<bool> {
    Ok(g.test(&s.units())?)
}
fn gtest_str(g: &JsRegExp, s: &str) -> R<bool> {
    Ok(g.test_str(s)?)
}

/// `text.replace(/'(?:[^']|'')*'|#(\d+)/g, ...)`: every `#n` outside a quoted text goes through `map`.
fn remap_text(text: &[u8], map: &dyn Fn(f64) -> f64) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(text.len().saturating_add(16));
    let mut i = 0usize;
    let n = text.len();
    while i < n {
        let c = text.get(i).copied().unwrap_or(0);
        if c == b'\'' {
            // the greedy run of non-quotes and doubled quotes, then the closing quote; a run that never closes gives
            // back its last doubled quote as the closing one
            let mut j = i.saturating_add(1);
            let mut last_pair: Option<usize> = None;
            let mut end: Option<usize> = None;
            while j < n {
                let d = text.get(j).copied().unwrap_or(0);
                if d != b'\'' {
                    j = j.saturating_add(1);
                } else if text.get(j.saturating_add(1)) == Some(&b'\'') {
                    last_pair = Some(j);
                    j = j.saturating_add(2);
                } else {
                    end = Some(j);
                    break;
                }
            }
            let end = end.or(last_pair);
            match end {
                Some(e) => {
                    out.extend_from_slice(text.get(i..=e).unwrap_or(&[]));
                    i = e.saturating_add(1);
                }
                None => {
                    out.push(c);
                    i = i.saturating_add(1);
                }
            }
        } else if c == b'#' && text.get(i.saturating_add(1)).is_some_and(u8::is_ascii_digit) {
            let mut j = i.saturating_add(1);
            while text.get(j).is_some_and(u8::is_ascii_digit) {
                j = j.saturating_add(1);
            }
            let digits = std::str::from_utf8(text.get(i.saturating_add(1)..j).unwrap_or(&[])).unwrap_or("0");
            let v = map(js_number(digits));
            out.push(b'#');
            out.extend_from_slice(crate::upgrade::js_num_any(v).as_bytes());
            i = j;
        } else {
            out.push(c);
            i = i.saturating_add(1);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------- the file as lines

struct Ed {
    ty: String,
    params: Vec<Value>,
}

/// Is a value of defined type `up` written as a REAL? (`schema.isRealType`)
fn is_real_type(s: &Schema, up: &str) -> bool {
    s.type_code(up).is_some_and(|c| matches!(c.trim_start_matches('['), "r" | "n"))
}

/// The JS `Doc`: an unedited open file, the lines it removed, the lines it wrote anew, and lines patched as text.
pub struct Doc<'a> {
    pub name: String,
    m: Rc<IfcFile<'a>>,
    order: Vec<f64>,
    removed: HashSet<u64>,
    edits: HashMap<u64, Ed>,
    add_ids: Vec<f64>,
    text: HashMap<u64, Vec<u8>>,
    next_id: f64,
    types: RefCell<Option<HashMap<String, Vec<f64>>>>,
}

impl<'a> Doc<'a> {
    pub fn new(bytes: &'a [u8], name: &str) -> R<Doc<'a>> {
        let m = IfcFile::open(bytes)?;
        let order = m.ix.ids.iter().map(|&i| f64::from(i)).collect();
        let next_id = m.ix.max_id + 1.0;
        Ok(Doc {
            name: name.to_string(),
            m: Rc::new(m),
            order,
            removed: HashSet::new(),
            edits: HashMap::new(),
            add_ids: Vec::new(),
            text: HashMap::new(),
            next_id,
            types: RefCell::new(None),
        })
    }
    /// `emitKept`'s copy: the same open file, the written lines copied, nothing removed yet.
    fn fork(&self) -> Doc<'a> {
        Doc {
            name: self.name.clone(),
            m: Rc::clone(&self.m),
            order: self.order.clone(),
            removed: HashSet::new(),
            edits: self.edits.iter().map(|(k, e)| (*k, Ed { ty: e.ty.clone(), params: e.params.clone() })).collect(),
            add_ids: self.add_ids.clone(),
            text: self.text.clone(),
            next_id: self.next_id,
            types: RefCell::new(None),
        }
    }
    fn schema(&self) -> &'static Schema {
        self.m.schema
    }
    /// `m.fileSchema || m.schemaName`
    pub fn schema_name(&self) -> String {
        let s = self.m.ix.schema.lossy();
        if s.is_empty() { self.m.schema_name.to_string() } else { s.into_owned() }
    }
    pub fn has(&self, id: f64) -> bool {
        !self.removed.contains(&id_key(id)) && (self.edits.contains_key(&id_key(id)) || self.m.rec(id).is_some())
    }
    /// The keyword of a line ("" for a complex instance, None when there is none).
    pub fn ty(&self, id: f64) -> Option<&str> {
        match self.edits.get(&id_key(id)) {
            Some(e) => Some(&e.ty),
            None => self.m.ty(id),
        }
    }
    fn ty_or(&self, id: f64) -> &str {
        self.ty(id).unwrap_or("")
    }
    pub fn params(&self, id: f64) -> R<Cow<'_, [Value]>> {
        if let Some(e) = self.edits.get(&id_key(id)) {
            return Ok(Cow::Borrowed(&e.params));
        }
        match self.m.ty(id) {
            None | Some("") => {
                let parts = self.m.complex(id).unwrap_or(None).unwrap_or_default();
                Ok(Cow::Owned(parts.into_iter().flat_map(|p| p.params).collect()))
            }
            Some(_) => Ok(match self.m.params(id)? {
                Some(p) => Cow::Borrowed(p),
                None => Cow::Owned(Vec::new()),
            }),
        }
    }
    pub fn ids(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.order.iter().copied().filter(|i| !self.removed.contains(&id_key(*i))).collect();
        v.extend(self.add_ids.iter().copied().filter(|i| !self.removed.contains(&id_key(*i))));
        v
    }
    /// Every live id of the entity and its subtypes.
    pub fn of_type(&self, up: &str) -> Vec<f64> {
        if self.types.borrow().is_none() {
            let mut m: HashMap<String, Vec<f64>> = HashMap::new();
            for id in self.ids() {
                if let Some(t) = self.ty(id) {
                    m.entry(t.to_string()).or_default().push(id);
                }
            }
            *self.types.borrow_mut() = Some(m);
        }
        let cache = self.types.borrow();
        let mut out = Vec::new();
        if let Some(m) = cache.as_ref() {
            for t in self.schema().subtypes(up).iter() {
                if let Some(v) = m.get(&**t) {
                    out.extend(v.iter().copied().filter(|&id| self.has(id)));
                }
            }
        }
        out
    }
    pub fn is(&self, id: f64, up: &str) -> bool {
        self.schema().is_a(self.ty_or(id), up)
    }
    fn invalidate(&self) {
        *self.types.borrow_mut() = None;
    }
    pub fn attr(&self, id: f64, name: &str) -> R<Option<Value>> {
        let k = self.ty(id).and_then(|t| self.schema().entity(t)).and_then(|e| e.attr_index(name));
        match k {
            None => Ok(None),
            Some(k) => Ok(self.params(id)?.get(k).cloned()),
        }
    }
    pub fn set(&mut self, id: f64, params: Vec<Value>, ty: Option<&str>) {
        let t = ty.map_or_else(|| self.ty_or(id).to_string(), str::to_string);
        self.edits.insert(id_key(id), Ed { ty: t, params });
        self.text.remove(&id_key(id));
        self.invalidate();
    }
    /// A new line of `ty` with the named attributes set, the rest `$`.
    pub fn add(&mut self, ty: &str, by_name: Vec<(&str, Value)>) -> f64 {
        let e = self.schema().entity(ty);
        let mut params = vec![Value::Null; e.map_or(0, |e| e.attrs.len())];
        if let Some(e) = e {
            for (k, v) in by_name {
                if let Some(i) = e.attr_index(k)
                    && let Some(slot) = params.get_mut(i)
                {
                    *slot = v;
                }
            }
        }
        self.add_raw(ty, params)
    }
    pub fn add_raw(&mut self, ty: &str, params: Vec<Value>) -> f64 {
        let id = self.next_id;
        self.next_id += 1.0;
        self.edits.insert(id_key(id), Ed { ty: ty.to_string(), params });
        self.add_ids.push(id);
        self.invalidate();
        id
    }
    pub fn remove(&mut self, id: f64) {
        self.removed.insert(id_key(id));
        self.invalidate();
    }
    fn is_edited(&self, id: f64) -> bool {
        self.edits.contains_key(&id_key(id))
    }
    /// The line as its original bytes, from "#id=" to ";".
    fn raw_text(&self, id: f64) -> Vec<u8> {
        let Some(i) = self.m.rec(id) else { return Vec::new() };
        let (Some(&st), Some(&en)) = (self.m.ix.starts.get(i), self.m.ix.ends.get(i)) else { return Vec::new() };
        let b = self.m.bytes();
        let mut s = st.saturating_sub(1);
        while s > 0 && usize::try_from(s).ok().and_then(|k| b.get(k)) != Some(&35) {
            s = s.saturating_sub(1);
        }
        subarray(b, s, en.saturating_add(1)).to_vec()
    }
    /// The line as text (Latin-1 bytes).
    pub fn line(&self, id: f64) -> R<Vec<u8>> {
        if let Some(t) = self.text.get(&id_key(id)) {
            return Ok(t.clone());
        }
        let Some(e) = self.edits.get(&id_key(id)) else { return Ok(self.raw_text(id)) };
        let ent = self.schema().entity(&e.ty);
        let mut out = format!("#{}={}(", js_num(id), e.ty);
        for (k, v) in e.params.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let real = ent
                .and_then(|en| en.attrs.get(k))
                .is_some_and(|a| matches!(&*a.t.base, "r" | "n") || a.t.tname.as_deref().is_some_and(|n| is_real_type(self.schema(), n)));
            format_value(&mut out, v, real, RealType::Schema(self.schema()))?;
        }
        out.push_str(");");
        Ok(latin1_bytes(&units(&out)))
    }
    /// Ids a line points at (every reference, nested).
    pub fn refs(&self, id: f64) -> R<Vec<f64>> {
        let mut out = Vec::new();
        for v in self.params(id)?.iter() {
            collect(v, &mut out);
        }
        Ok(out)
    }
    /// id → number of live lines pointing at it.
    fn inbound(&self) -> R<HashMap<u64, i64>> {
        let mut c: HashMap<u64, i64> = HashMap::new();
        for id in self.ids() {
            for r in self.refs(id)? {
                let e = c.entry(id_key(r)).or_insert(0);
                *e = e.saturating_add(1);
            }
        }
        Ok(c)
    }
    /// The header as written, without a checksum comment of the old file.
    pub fn header_text(&self) -> Vec<u8> {
        let b = self.m.bytes();
        let head: &[u8] = match self.order.first() {
            None => b,
            Some(&first) => {
                let lead = self.raw_lead(first);
                let st0 = self.m.ix.starts.first().copied().unwrap_or(0);
                match lead {
                    Some(l) => subarray(b, 0, st0.saturating_sub(l)),
                    None => &[],
                }
            }
        };
        drop_checksum(head)
    }
    fn raw_lead(&self, id: f64) -> Option<i64> {
        let i = self.m.rec(id)?;
        let st = *self.m.ix.starts.get(i)?;
        let b = self.m.bytes();
        let mut s = st.saturating_sub(1);
        while s > 0 && usize::try_from(s).ok().and_then(|k| b.get(k)) != Some(&35) {
            s = s.saturating_sub(1);
        }
        Some(st.saturating_sub(s))
    }
    /// The new file: header, every live line, footer. `header` replaces the header text.
    pub fn save(&self, opts: &Opts<'_>, header: Option<&[u8]>) -> R<Vec<u8>> {
        let mut out: Vec<u8> = match header {
            Some(h) => h.to_vec(),
            None => self.header_text(),
        };
        let ids = self.ids();
        for (k, id) in ids.iter().enumerate() {
            out.extend_from_slice(&self.line(*id)?);
            out.push(b'\n');
            if k & 4095 == 0 {
                if let Some(p) = opts.progress {
                    p(usize_f64(k) / usize_f64(ids.len()));
                }
                if opts.cancelled.is_some_and(|c| c()) {
                    return Err(FixError::Cancelled);
                }
            }
        }
        out.extend_from_slice(FOOT);
        Ok(out)
    }
    /// `saveMapped(map)`: every line with its references renumbered through `map`.
    fn save_mapped(&self, map: &HashMap<u64, f64>) -> R<Vec<u8>> {
        let mut out = self.header_text();
        let f = |n: f64| map.get(&id_key(n)).copied().unwrap_or(n);
        for id in self.ids() {
            out.extend_from_slice(&remap_text(&self.line(id)?, &f));
            out.push(b'\n');
        }
        out.extend_from_slice(FOOT);
        Ok(out)
    }
}

/// `head.replace(/^\/\* CadCraft-Checksum: sha256 [0-9a-f]{64} \*\/\r?\n/m, '')`
fn drop_checksum(head: &[u8]) -> Vec<u8> {
    const PRE: &[u8] = b"/* CadCraft-Checksum: sha256 ";
    let n = head.len();
    let mut i = 0usize;
    loop {
        // a line start: the start of the text, or after a line terminator
        let at_start = i == 0 || matches!(head.get(i.saturating_sub(1)), Some(b'\n' | b'\r'));
        if at_start && head.get(i..).is_some_and(|r| r.starts_with(PRE)) {
            let mut j = i.saturating_add(PRE.len());
            let hex = head.get(j..j.saturating_add(64)).unwrap_or(&[]);
            if hex.len() == 64 && hex.iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)) {
                j = j.saturating_add(64);
                if head.get(j..).is_some_and(|r| r.starts_with(b" */")) {
                    j = j.saturating_add(3);
                    if head.get(j) == Some(&b'\r') {
                        j = j.saturating_add(1);
                    }
                    if head.get(j) == Some(&b'\n') {
                        j = j.saturating_add(1);
                        let mut out = head.get(..i).unwrap_or(&[]).to_vec();
                        out.extend_from_slice(head.get(j..).unwrap_or(&[]));
                        return out;
                    }
                }
            }
        }
        if i >= n {
            return head.to_vec();
        }
        i = i.saturating_add(1);
    }
}

/// Delete the lines in `seed` and every line only they pointed at (nothing else points at it).
fn drop_with_orphans(doc: &mut Doc<'_>, seed: &[f64]) -> R<OSet> {
    let mut inb = doc.inbound()?;
    let mut q: Vec<f64> = seed.to_vec();
    let mut gone = OSet::default();
    for s in seed {
        gone.add(*s);
    }
    for s in seed {
        doc.remove(*s);
    }
    while let Some(id) = q.pop() {
        for r in doc.refs(id)? {
            let e = inb.entry(id_key(r)).or_insert(0);
            *e = e.saturating_sub(1);
            let n = *e;
            if n <= 0 && doc.has(r) && !gone.has(r) && !keep_always(doc, r) {
                gone.add(r);
                doc.remove(r);
                q.push(r);
            }
        }
    }
    Ok(gone)
}
/// A line the file needs even when nothing points at it.
fn keep_always(doc: &Doc<'_>, id: f64) -> bool {
    doc.is(id, "IFCROOT") || doc.is(id, "IFCREPRESENTATIONCONTEXT") || doc.ty(id) == Some("IFCUNITASSIGNMENT")
}
fn spatial_of(doc: &Doc<'_>, id: f64) -> bool {
    doc.is(id, "IFCSPATIALELEMENT") || doc.is(id, "IFCSPATIALSTRUCTUREELEMENT") || doc.is(id, "IFCPROJECT")
}
fn storey_list(doc: &Doc<'_>) -> Vec<f64> {
    doc.of_type("IFCBUILDINGSTOREY")
}
fn name_of(doc: &Doc<'_>, id: f64) -> R<JsStr> {
    Ok(match doc.attr(id, "Name")? {
        Some(Value::Str(s)) => s,
        _ => JsStr::Utf8(Box::from("")),
    })
}
fn elev_of(doc: &Doc<'_>, id: f64) -> R<f64> {
    Ok(match doc.attr(id, "Elevation")? {
        Some(Value::Num(n)) => n,
        _ => 0.0,
    })
}
fn class_of(doc: &Doc<'_>, id: f64) -> String {
    let t = doc.ty_or(id);
    match doc.schema().pretty(t) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => t.to_string(),
    }
}
fn counts_by_class(doc: &Doc<'_>, ids: &[f64]) -> J {
    let mut m: Vec<(String, usize)> = Vec::new();
    for id in ids {
        bump(&mut m, &class_of(doc, *id));
    }
    obj_of_counts(&m)
}
fn is_element(doc: &Doc<'_>, id: f64) -> bool {
    doc.is(id, "IFCELEMENT")
}
fn element_count(doc: &Doc<'_>) -> usize {
    doc.of_type("IFCELEMENT").len()
}
/// `a.sort((x, y) => x - y)` order for two numbers.
fn cmp_diff(x: f64, y: f64) -> std::cmp::Ordering {
    let d = x - y;
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}
fn sorted_storeys(doc: &Doc<'_>) -> R<Vec<f64>> {
    let mut v: Vec<(f64, f64)> = Vec::new();
    for s in storey_list(doc) {
        v.push((s, elev_of(doc, s)?));
    }
    v.sort_by(|a, b| cmp_diff(a.1, b.1));
    Ok(v.into_iter().map(|x| x.0).collect())
}

// ---------------------------------------------------------------------------------------------------------------- units

fn prefix_scale(p: &str) -> Option<f64> {
    Some(match p {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 10.0,
        "DECI" => 0.1,
        "CENTI" => 0.01,
        "MILLI" => 0.001,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        "FEMTO" => 1e-15,
        "ATTO" => 1e-18,
        _ => return None,
    })
}
/// `UNITS[target]`: (prefix or unit name, metres per unit).
fn unit_row(t: &str) -> Option<(Option<&'static str>, f64)> {
    Some(match t {
        "mm" => (Some("MILLI"), 0.001),
        "cm" => (Some("CENTI"), 0.01),
        "m" => (None, 1.0),
        "in" => (Some("INCH"), 0.0254),
        "ft" => (Some("FOOT"), 0.3048),
        _ => return None,
    })
}
fn unit_name_scale(n: &str) -> Option<f64> {
    Some(match n {
        "INCH" => 0.0254,
        "FOOT" => 0.3048,
        "YARD" => 0.9144,
        "MILE" => 1609.344,
        _ => return None,
    })
}

/// The file's length unit.
#[derive(Clone, Debug, PartialEq)]
pub struct LengthUnit {
    pub id: f64,
    pub assignment: f64,
    /// metres per unit
    pub scale: f64,
    pub key: Option<&'static str>,
}

/// `lengthUnit(doc)`: the file's length unit, or None.
pub fn length_unit(doc: &Doc<'_>) -> R<Option<LengthUnit>> {
    for ua in doc.of_type("IFCUNITASSIGNMENT") {
        let pa = doc.params(ua)?;
        for u in ref_list(pa.first()) {
            if !doc.has(u) {
                continue;
            }
            let t = doc.ty_or(u);
            let p = doc.params(u)?;
            if t == "IFCSIUNIT" && enum_name(p.get(1)) == Some("LENGTHUNIT") {
                let pre = enum_name(p.get(2));
                let scale = pre.map_or(1.0, |x| prefix_scale(x).unwrap_or(1.0));
                let key = match pre {
                    Some("MILLI") => Some("mm"),
                    Some("CENTI") => Some("cm"),
                    None => Some("m"),
                    _ => None,
                };
                return Ok(Some(LengthUnit { id: u, assignment: ua, scale, key }));
            }
            if t == "IFCCONVERSIONBASEDUNIT" && enum_name(p.get(1)) == Some("LENGTHUNIT") {
                let nm = js_string_or_empty(p.get(2)).to_uppercase();
                let mut scale = unit_name_scale(&nm);
                let mu = match vref(p.get(3)) {
                    Some(r) if tid(r) => Some(doc.params(r)?),
                    _ => None,
                };
                if let Some(mu) = mu
                    && let Some(m0) = mu.first()
                    && m0.truthy()
                {
                    let inner = match m0 {
                        Value::Typed(t) if !matches!(t.1, Value::Null) => &t.1,
                        o => o,
                    };
                    if let Value::Num(f) = inner {
                        let base = match vref(mu.get(1)) {
                            Some(r) if tid(r) => Some(doc.params(r)?),
                            _ => None,
                        };
                        let bs = match base.as_ref().and_then(|b| enum_name(b.get(2))) {
                            Some(e) => prefix_scale(e).unwrap_or(1.0),
                            None => 1.0,
                        };
                        scale = Some(f * bs);
                    }
                }
                let key = match nm.as_str() {
                    "INCH" => Some("in"),
                    "FOOT" => Some("ft"),
                    _ => None,
                };
                return Ok(Some(LengthUnit { id: u, assignment: ua, scale: scale.unwrap_or(1.0), key }));
            }
        }
    }
    Ok(None)
}

fn is_len_type(n: &str) -> bool {
    matches!(n, "IFCLENGTHMEASURE" | "IFCPOSITIVELENGTHMEASURE" | "IFCNONNEGATIVELENGTHMEASURE")
}
fn no_scale(n: &str) -> bool {
    matches!(n, "IFCMAPCONVERSION" | "IFCPROJECTEDCRS" | "IFCMAPCONVERSIONSCALED" | "IFCRIGIDOPERATION")
}

/// `sc(v, a, whole)` of `scaleLengths`.
fn scale_value(v: &Value, f: f64, attr_len: bool, whole: bool) -> Value {
    match v {
        Value::Num(n) => {
            if whole || attr_len {
                Value::Num(rnd(n * f))
            } else {
                v.clone()
            }
        }
        Value::List(l) => Value::List(l.iter().map(|x| scale_value(x, f, attr_len, whole)).collect()),
        Value::Typed(t) => {
            if is_len_type(&t.0) {
                Value::Typed(Box::new((t.0.clone(), scale_value(&t.1, f, false, true))))
            } else {
                v.clone()
            }
        }
        _ => v.clone(),
    }
}

/// `scaleLengths(doc, f)`: every length value of the file times `f` (coordinates, lengths in properties and quantities,
/// context precision). → number of lines changed.
pub fn scale_lengths(doc: &mut Doc<'_>, f: f64, opts: &Opts<'_>) -> R<usize> {
    if f == 1.0 {
        return Ok(0);
    }
    let mut changed = 0usize;
    let ids = doc.ids();
    for (k, &id) in ids.iter().enumerate() {
        tick(opts, k, ids.len())?;
        let t = doc.ty(id).map(str::to_string);
        let edited = doc.is_edited(id);
        if !edited && t.as_deref().is_none_or(|t| t.is_empty() || no_scale(t)) {
            continue;
        }
        let Some(t) = t else { continue };
        let Some(e) = doc.schema().entity(&t) else { continue };
        let next: Option<Vec<Value>> = {
            let p = doc.params(id)?;
            let mut next: Option<Vec<Value>> = None;
            for (i, a) in e.attrs.iter().enumerate().take(p.len()) {
                if e.derived.iter().any(|d| **d == *a.name) {
                    continue;
                }
                let Some(v) = p.get(i) else { continue };
                if matches!(v, Value::Null | Value::Str(_)) {
                    continue;
                }
                let nv = if t == "IFCCARTESIANPOINTLIST2D"
                    || t == "IFCCARTESIANPOINTLIST3D"
                    || (t == "IFCGEOMETRICREPRESENTATIONCONTEXT" && &*a.name == "Precision")
                {
                    scale_value(v, f, false, true)
                } else if t == "IFCPROPERTYSINGLEVALUE"
                    && &*a.name == "NominalValue"
                    && e.attr_index("Unit").is_some_and(|u| vtruthy(p.get(u)))
                {
                    continue;
                } else {
                    scale_value(v, f, a.t.tname.as_deref().is_some_and(is_len_type), false)
                };
                if !json_same(&nv, v) {
                    let np = next.get_or_insert_with(|| p.to_vec());
                    if let Some(slot) = np.get_mut(i) {
                        *slot = nv;
                    }
                }
            }
            next
        };
        if let Some(np) = next {
            doc.set(id, np, None);
            changed = changed.saturating_add(1);
        }
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------------------------------------------- plans

/// `{ ok, refused, counts, examples, lines }` of a plan.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub ok: bool,
    pub refused: Option<J>,
    pub counts: Vec<(String, J)>,
    pub examples: Vec<J>,
    pub lines: Vec<J>,
    pub offset: Option<[f64; 3]>,
}

impl Plan {
    fn ok_with(counts: Vec<(&str, J)>, lines: Vec<J>) -> Plan {
        Plan {
            ok: true,
            refused: None,
            counts: counts.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            examples: Vec::new(),
            lines,
            offset: None,
        }
    }
    fn set_count(&mut self, k: &str, v: J) {
        if let Some(e) = self.counts.iter_mut().find(|e| e.0 == k) {
            e.1 = v;
        } else {
            self.counts.push((k.to_string(), v));
        }
    }
    /// The plan as the JS object (`none` appended when given).
    pub fn to_j(&self, none: Option<bool>) -> J {
        let mut o = vec![
            ("ok".to_string(), J::Bool(self.ok)),
            ("refused".to_string(), self.refused.clone().unwrap_or(J::Null)),
            ("counts".to_string(), J::Obj(self.counts.clone())),
            ("examples".to_string(), J::Arr(self.examples.clone())),
            ("lines".to_string(), J::Arr(self.lines.clone())),
        ];
        if let Some(off) = self.offset {
            o.push(("offset".to_string(), J::Arr(off.iter().map(|x| jn(*x)).collect())));
        }
        if let Some(n) = none {
            o.push(("none".to_string(), J::Bool(n)));
        }
        J::Obj(o)
    }
}

/// `refuse(code, p)`
fn refuse(code: &str, kv: Vec<(&str, J)>) -> Plan {
    Plan { ok: false, refused: Some(msg(code, kv)), counts: Vec::new(), examples: Vec::new(), lines: Vec::new(), offset: None }
}

/// What an emit gives back.
pub enum EmitOut {
    Bytes { bytes: Vec<u8>, lines: Vec<J> },
    Files { files: Vec<OutFile>, lines: Vec<J> },
}
/// One file a fix-up wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct OutFile {
    pub name: String,
    pub bytes: Vec<u8>,
    pub elements: usize,
}
type Emit<'a> = Box<dyn FnOnce(&Opts<'_>) -> R<EmitOut> + 'a>;
struct Prepared<'a> {
    plan: Plan,
    none: bool,
    emit: Option<Emit<'a>>,
    multi_out: bool,
    bytes_out: bool,
}
impl<'a> Prepared<'a> {
    fn refused(plan: Plan) -> Prepared<'a> {
        Prepared { plan, none: false, emit: None, multi_out: false, bytes_out: false }
    }
    fn nothing(plan: Plan) -> Prepared<'a> {
        Prepared { plan, none: true, emit: None, multi_out: false, bytes_out: false }
    }
    fn with(plan: Plan, emit: Emit<'a>) -> Prepared<'a> {
        Prepared { plan, none: false, emit: Some(emit), multi_out: false, bytes_out: false }
    }
}

// ---------------------------------------------------------------------------------------------------------------- 1. move to the origin

fn low_median(a: &[f64]) -> f64 {
    let mut s = a.to_vec();
    s.sort_by(|x, y| cmp_diff(*x, *y));
    s.get(s.len().saturating_sub(1) >> 1).copied().unwrap_or(f64::NAN)
}
fn top_placements(doc: &Doc<'_>) -> R<Vec<f64>> {
    let mut out = Vec::new();
    for id in doc.of_type("IFCLOCALPLACEMENT") {
        let p = doc.params(id)?;
        if !matches!(p.first(), Some(Value::Ref(_))) {
            out.push(id);
        }
    }
    Ok(out)
}
struct Top {
    id: f64,
    ax: f64,
    pt: f64,
    xyz: Vec<f64>,
}
/// `pointOf(doc, placement)`: the axis, the point and its coordinates (when the coordinates are a list).
fn point_of(doc: &Doc<'_>, placement: f64) -> R<Option<(f64, f64, Option<Value>)>> {
    let p = doc.params(placement)?;
    let ax = match vref(p.get(1)) {
        Some(r) if doc.has(r) && tid(r) => r,
        _ => return Ok(None),
    };
    let ap = doc.params(ax)?;
    let pt = match vref(ap.first()) {
        Some(r) if doc.has(r) && doc.ty(r) == Some("IFCCARTESIANPOINT") && tid(r) => r,
        _ => return Ok(None),
    };
    let xyz = doc.params(pt)?.first().cloned();
    Ok(Some((ax, pt, xyz)))
}

fn prep_move_origin<'a>(files: &'a [File], inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let axes: usize = if j_is_str(inp.get("axes"), "xyz") { 3 } else { 2 };
    let mut tops: Vec<Top> = Vec::new();
    for id in top_placements(&doc)? {
        if let Some((ax, pt, Some(Value::List(l)))) = point_of(&doc, id)? {
            let nums: Vec<f64> = l.iter().filter_map(|v| if let Value::Num(n) = v { Some(*n) } else { None }).collect();
            if nums.len() == l.len() {
                tops.push(Top { id, ax, pt, xyz: nums });
            }
        }
    }
    if tops.is_empty() {
        return Ok(Prepared::refused(refuse("fixup.move.noplacement", vec![])));
    }
    let mut off = [0.0f64; 3];
    for (k, o) in off.iter_mut().enumerate() {
        *o = if k < axes && tops.iter().all(|x| x.xyz.len() > k) {
            low_median(&tops.iter().map(|x| x.xyz.get(k).copied().unwrap_or(f64::NAN)).collect::<Vec<_>>())
        } else {
            0.0
        };
    }
    let off_at = |k: usize| -> f64 {
        match off.get(k) {
            Some(v) if *v != 0.0 && !v.is_nan() => *v,
            _ => 0.0,
        }
    };
    let moving: Vec<&Top> =
        tops.iter().filter(|x| x.xyz.iter().enumerate().any(|(k, _)| k < 3 && off.get(k).is_some_and(|v| *v != 0.0))).collect();
    let u = length_unit(&doc)?;
    let metres = jsmath::hypot(&off) * u.as_ref().map_or(1.0, |u| u.scale);
    let conv = doc.of_type("IFCMAPCONVERSION");
    let mut plan = Plan::ok_with(
        vec![("placements", ju(moving.len())), ("topPlacements", ju(tops.len())), ("mapConversions", ju(conv.len()))],
        Vec::new(),
    );
    plan.offset = Some(off);
    if moving.is_empty() || off.iter().all(|n| *n == 0.0) {
        plan.lines.push(msg("fixup.move.already", vec![]));
        plan.set_count("placements", jn(0.0));
        return Ok(Prepared::nothing(plan));
    }
    plan.lines.push(msg(
        "fixup.move.offset",
        vec![("x", jn(off[0])), ("y", jn(off[1])), ("z", jn(off[2])), ("metres", jn(jsmath::round(metres * 1000.0) / 1000.0))],
    ));
    plan.lines.push(msg("fixup.move.count", vec![("n", ju(moving.len())), ("of", ju(tops.len()))]));
    for x in moving.iter().take(3) {
        plan.examples.push(msg(
            "fixup.move.example",
            vec![
                ("id", jn(x.id)),
                ("from", J::Arr(x.xyz.iter().map(|n| jn(*n)).collect())),
                ("to", J::Arr(x.xyz.iter().enumerate().map(|(k, n)| jn(rnd(n - off_at(k)))).collect())),
            ],
        ));
    }
    let crs = trim_js(&j_or_empty(inp.get("crs"))).to_string();
    let has_map = doc.schema().has("IFCMAPCONVERSION");
    let map_kind = if !conv.is_empty() {
        "update"
    } else if !crs.is_empty() && has_map {
        "create"
    } else {
        "report"
    };
    plan.lines.push(msg(
        match map_kind {
            "update" => "fixup.move.map.update",
            "create" => "fixup.move.map.create",
            _ => {
                if has_map {
                    "fixup.move.map.none"
                } else {
                    "fixup.move.map.schema"
                }
            }
        },
        vec![],
    ));
    let moving_idx: Vec<(f64, f64, f64, Vec<f64>)> = moving.iter().map(|x| (x.id, x.ax, x.pt, x.xyz.clone())).collect();
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut doc = doc;
        let mut done: HashSet<u64> = HashSet::new();
        let mut n = 0usize;
        let inb = doc.inbound()?;
        for (id, ax, pt, xyz) in &moving_idx {
            let sole = inb.get(&id_key(*ax)).copied().unwrap_or(0) == 1 && inb.get(&id_key(*pt)).copied().unwrap_or(0) == 1;
            let moved: Vec<Value> = xyz
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let o = match off.get(k) {
                        Some(v) if *v != 0.0 && !v.is_nan() => *v,
                        _ => 0.0,
                    };
                    Value::Num(rnd(c - o))
                })
                .collect();
            if sole {
                if done.insert(id_key(*pt)) {
                    doc.set(*pt, vec![Value::List(moved.into_boxed_slice())], None);
                }
            } else {
                let np = doc.add("IFCCARTESIANPOINT", vec![("Coordinates", Value::List(moved.into_boxed_slice()))]);
                let mut axp = doc.params(*ax)?.to_vec();
                if let Some(s) = axp.get_mut(0) {
                    *s = Value::Ref(np);
                }
                let axty = doc.ty_or(*ax).to_string();
                let na = doc.add_raw(&axty, axp);
                let mut lp = doc.params(*id)?.to_vec();
                if let Some(s) = lp.get_mut(1) {
                    *s = Value::Ref(na);
                }
                doc.set(*id, lp, None);
            }
            n = n.saturating_add(1);
            tick(opts, n, moving_idx.len())?;
        }
        let mut lines = plan_lines;
        if map_kind == "update" {
            for c in &conv {
                let mut p = doc.params(*c)?.to_vec();
                let num = |v: Option<&Value>, d: f64| if let Some(Value::Num(x)) = v { *x } else { d };
                let (a, b, s) = (num(p.get(5), 1.0), num(p.get(6), 0.0), num(p.get(7), 1.0));
                let sum = |v: Option<&Value>, add: f64| -> R<f64> {
                    match v {
                        Some(Value::Num(x)) => Ok(rnd(x + add)),
                        None => Ok(f64::NAN),
                        Some(Value::Null) => Ok(rnd(add)),
                        Some(_) => Err(FixError::Thrown("x.toPrecision is not a function".into())),
                    }
                };
                let e = sum(p.get(2), s * (a * off[0] - b * off[1]))?;
                let nn = sum(p.get(3), s * (b * off[0] + a * off[1]))?;
                if let Some(slot) = p.get_mut(2) {
                    *slot = Value::Num(e);
                } else {
                    set_at(&mut p, 2, Value::Num(e));
                }
                set_at(&mut p, 3, Value::Num(nn));
                if axes == 3
                    && let Some(Value::Num(h0)) = p.get(4)
                {
                    let h = rnd(h0 + s * off[2]);
                    set_at(&mut p, 4, Value::Num(h));
                }
                let mut o = vec![("code".to_string(), jstr("fixup.move.map.done"))];
                o.push(("eastings".to_string(), p.get(2).map_or(J::Null, value_j)));
                o.push(("northings".to_string(), p.get(3).map_or(J::Null, value_j)));
                push_opt(&mut o, "height", opt_value_j(p.get(4)));
                lines.push(J::Obj(o));
                doc.set(*c, p, None);
            }
        } else if map_kind == "create" {
            let ctxs: Vec<f64> = doc
                .of_type("IFCGEOMETRICREPRESENTATIONCONTEXT")
                .into_iter()
                .filter(|c| !doc.has(*c) || doc.ty(*c) == Some("IFCGEOMETRICREPRESENTATIONCONTEXT"))
                .collect();
            let mut ctx0: Option<f64> = None;
            for c in &ctxs {
                if matches!(doc.attr(*c, "ContextType")?, Some(Value::Str(s)) if s.lossy() == "Model") {
                    ctx0 = Some(*c);
                    break;
                }
            }
            let ctx0 = match ctx0 {
                Some(c) if tid(c) => Some(c),
                Some(_) => ctxs.first().copied().filter(|c| tid(*c)),
                None => ctxs.first().copied().filter(|c| tid(*c)),
            };
            if let Some(ctx0) = ctx0 {
                let pc = doc.add("IFCPROJECTEDCRS", vec![("Name", Value::Str(JsStr::Utf8(crs.as_str().into())))]);
                let h = rnd(if axes == 3 { off[2] } else { 0.0 });
                let mc = doc.add(
                    "IFCMAPCONVERSION",
                    vec![
                        ("SourceCRS", Value::Ref(ctx0)),
                        ("TargetCRS", Value::Ref(pc)),
                        ("Eastings", Value::Num(rnd(off[0]))),
                        ("Northings", Value::Num(rnd(off[1]))),
                        ("OrthogonalHeight", Value::Num(h)),
                        ("XAxisAbscissa", Value::Num(1.0)),
                        ("XAxisOrdinate", Value::Num(0.0)),
                        ("Scale", Value::Num(1.0)),
                    ],
                );
                lines.push(msg(
                    "fixup.move.map.done",
                    vec![("eastings", jn(rnd(off[0]))), ("northings", jn(rnd(off[1]))), ("height", jn(h)), ("id", jn(mc))],
                ));
            }
        }
        lines.push(msg("fixup.move.elements", vec![("n", ju(element_count(&doc)))]));
        let bytes = doc.save(opts, None)?;
        Ok(EmitOut::Bytes { bytes, lines })
    });
    Ok(Prepared::with(plan, emit))
}

/// `p[i] = v` on a JS array (holes fill with undefined, shown here as `$`).
fn set_at(p: &mut Vec<Value>, i: usize, v: Value) {
    while p.len() <= i {
        p.push(Value::Null);
    }
    if let Some(s) = p.get_mut(i) {
        *s = v;
    }
}

// ---------------------------------------------------------------------------------------------------------------- relations (keep only, split)

fn pull(t: &str) -> bool {
    [
        "IFCRELDEFINES",
        "IFCRELASSOCIATES",
        "IFCRELASSIGNS",
        "IFCRELCONTAINEDINSPATIALSTRUCTURE",
        "IFCRELAGGREGATES",
        "IFCRELDECLARES",
        "IFCRELNESTS",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}
/// `relAttrs`: the indexes of the Relating* and Related* attributes.
fn rel_attrs(doc: &Doc<'_>, id: f64) -> Option<(Vec<usize>, Vec<usize>)> {
    let e = doc.schema().entity(doc.ty_or(id))?;
    let (mut relating, mut related) = (Vec::new(), Vec::new());
    for (i, a) in e.attrs.iter().enumerate() {
        if a.name.starts_with("Relating") {
            relating.push(i);
        } else if a.name.starts_with("Related") {
            related.push(i);
        }
    }
    Some((relating, related))
}

/// The lines a set of seed products needs: spatial parents, types, materials, property sets, classifications, styles.
struct Closure {
    keep: OSet,
    /// relation id → its parameters when they differ from the file's (None: as in the file)
    rels: HashMap<u64, Option<Vec<Value>>>,
}

fn closure(doc: &Doc<'_>, seeds: &[f64], opts: &Opts<'_>) -> R<Closure> {
    struct Cl<'d, 'a> {
        doc: &'d Doc<'a>,
        k: OSet,
        q: Vec<f64>,
    }
    impl Cl<'_, '_> {
        fn add(&mut self, id: f64) {
            if !self.k.has(id) && self.doc.has(id) {
                self.k.add(id);
                self.q.push(id);
            }
        }
        fn drain(&mut self) -> R<()> {
            while let Some(id) = self.q.pop() {
                for r in self.doc.refs(id)? {
                    self.add(r);
                }
            }
            Ok(())
        }
    }
    let mut c = Cl { doc, k: OSet::default(), q: Vec::new() };
    let mut rels: HashMap<u64, Option<Vec<Value>>> = HashMap::new();
    struct RelInfo {
        id: f64,
        relating: Vec<usize>,
        related: Vec<usize>,
        t: String,
    }
    let mut rel_ids: Vec<RelInfo> = Vec::new();
    for id in doc.of_type("IFCRELATIONSHIP") {
        if let Some((relating, related)) = rel_attrs(doc, id) {
            rel_ids.push(RelInfo { id, relating, related, t: doc.ty_or(id).to_string() });
        }
    }
    let mut attachments: Vec<(f64, usize)> = Vec::new();
    for (t, name) in [
        ("IFCSTYLEDITEM", "Item"),
        ("IFCMATERIALDEFINITIONREPRESENTATION", "RepresentedMaterial"),
        ("IFCINDEXEDCOLOURMAP", "MappedTo"),
        ("IFCINDEXEDTEXTUREMAP", "MappedTo"),
        ("IFCPRESENTATIONLAYERASSIGNMENT", "AssignedItems"),
    ] {
        let Some(e) = doc.schema().entity(t) else { continue };
        let Some(idx) = e.attr_index(name) else { continue };
        for id in doc.of_type(t) {
            attachments.push((id, idx));
        }
    }
    for s in seeds {
        c.add(*s);
    }
    c.drain()?;
    let mut changed = true;
    let mut rounds = 0usize;
    let mut last_sig: Option<usize> = None;
    while changed && rounds < 40 {
        rounds = rounds.saturating_add(1);
        tick(opts, rounds, 40)?;
        for r in &rel_ids {
            let p = doc.params(r.id)?;
            let related_all: Vec<f64> = r.related.iter().flat_map(|i| ref_list(p.get(*i))).collect();
            let relating_all: Vec<f64> = r.relating.iter().flat_map(|i| ref_list(p.get(*i))).collect();
            let kept_related = related_all.iter().filter(|x| c.k.has(**x)).count();
            let t = r.t.as_str();
            let mut take = false;
            if t == "IFCRELVOIDSELEMENT" {
                if relating_all.iter().all(|x| c.k.has(*x)) {
                    take = true;
                    for x in &related_all {
                        c.add(*x);
                    }
                }
            } else if t == "IFCRELFILLSELEMENT" {
                take = relating_all.iter().all(|x| c.k.has(*x)) && related_all.iter().all(|x| c.k.has(*x));
            } else if pull(t) && kept_related > 0 {
                take = true;
                for x in &relating_all {
                    c.add(*x);
                }
            } else if (t == "IFCRELAGGREGATES" || t == "IFCRELNESTS")
                && relating_all.iter().all(|x| c.k.has(*x))
                && !relating_all.iter().any(|x| spatial_of(doc, *x) || doc.is(*x, "IFCPROJECT"))
            {
                take = true;
                for x in &related_all {
                    c.add(*x);
                }
            } else if !pull(t) {
                take = relating_all.iter().all(|x| c.k.has(*x)) && !related_all.is_empty() && related_all.iter().all(|x| c.k.has(*x));
            }
            if !take {
                continue;
            }
            // the list(s) of related objects keep only what is kept; a relation with nothing left is not written
            let mut np: Option<Vec<Value>> = None;
            for i in &r.related {
                if let Some(Value::List(l)) = p.get(*i) {
                    let keep_list: Vec<Value> = l
                        .iter()
                        .filter(|x| match x {
                            Value::Ref(n) => c.k.has(*n),
                            _ => true,
                        })
                        .cloned()
                        .collect();
                    if keep_list.len() != l.len() {
                        let v = np.get_or_insert_with(|| p.to_vec());
                        if let Some(s) = v.get_mut(*i) {
                            *s = Value::List(keep_list.into_boxed_slice());
                        }
                    }
                }
            }
            let cur = |i: usize| -> Option<&Value> {
                match &np {
                    Some(v) => v.get(i),
                    None => p.get(i),
                }
            };
            if r.related.iter().all(|i| matches!(cur(*i), Some(Value::List(l)) if l.is_empty())) {
                continue;
            }
            let mut to_add: Vec<f64> = Vec::new();
            for i in &r.relating {
                to_add.extend(ref_list(cur(*i)));
            }
            if let Some(e) = doc.schema().entity(t) {
                for i in 0..e.attrs.len() {
                    if !r.related.contains(&i) && !r.relating.contains(&i) {
                        to_add.extend(ref_list(cur(i)));
                    }
                }
            }
            let stored = np.clone();
            rels.insert(id_key(r.id), stored);
            for x in to_add {
                c.add(x);
            }
        }
        c.drain()?;
        for (at_id, idx) in &attachments {
            if rels.contains_key(&id_key(*at_id)) || c.k.has(*at_id) {
                continue;
            }
            let p = doc.params(*at_id)?;
            let tg = ref_list(p.get(*idx));
            if !tg.iter().any(|x| c.k.has(*x)) {
                continue;
            }
            if let Some(Value::List(l)) = p.get(*idx) {
                let mut np = p.to_vec();
                if let Some(s) = np.get_mut(*idx) {
                    *s = Value::List(l.iter().filter(|x| matches!(x, Value::Ref(n) if c.k.has(*n))).cloned().collect());
                }
                let mut to_add: Vec<f64> = Vec::new();
                if let Some(e) = doc.schema().entity(doc.ty_or(*at_id)) {
                    for i in 0..e.attrs.len() {
                        if i != *idx {
                            to_add.extend(ref_list(np.get(i)));
                        }
                    }
                }
                rels.insert(id_key(*at_id), Some(np));
                for x in to_add {
                    c.add(x);
                }
            } else {
                c.add(*at_id);
            }
        }
        c.drain()?;
        let sig = c.k.len().saturating_add(rels.len());
        changed = Some(sig) != last_sig;
        last_sig = Some(sig);
    }
    Ok(Closure { keep: c.k, rels })
}

/// `emitKept`: a copy of the document with everything outside the closure removed.
fn emit_kept<'a>(doc: &Doc<'a>, c: &Closure) -> R<Doc<'a>> {
    let mut out = doc.fork();
    for id in out.ids() {
        if c.keep.has(id) {
            continue;
        }
        if let Some(p) = c.rels.get(&id_key(id)) {
            if let Some(p) = p {
                out.set(id, p.clone(), None);
            }
            continue;
        }
        out.remove(id);
    }
    out.invalidate();
    Ok(out)
}

/// The elements of the storeys: contained in them, aggregated by them, or inside a space of them.
fn storey_elements(doc: &Doc<'_>, storeys: &[f64]) -> R<OSet> {
    let mut in_st = OSet::default();
    let want: HashSet<u64> = storeys.iter().map(|s| id_key(*s)).collect();
    let comp = doc.of_type("IFCRELCONTAINEDINSPATIALSTRUCTURE");
    for r in &comp {
        if let Some(Value::Ref(s)) = doc.attr(*r, "RelatingStructure")?
            && want.contains(&id_key(s))
        {
            for x in ref_list(doc.attr(*r, "RelatedElements")?.as_ref()) {
                in_st.add(x);
            }
        }
    }
    for r in doc.of_type("IFCRELAGGREGATES") {
        if let Some(Value::Ref(s)) = doc.attr(r, "RelatingObject")?
            && want.contains(&id_key(s))
        {
            for x in ref_list(doc.attr(r, "RelatedObjects")?.as_ref()) {
                in_st.add(x);
            }
        }
    }
    // furniture and equipment contained in a space of the storey belong to the storey
    let spaces: HashSet<u64> = in_st.v.iter().filter(|x| doc.has(**x) && doc.is(**x, "IFCSPACE")).map(|x| id_key(*x)).collect();
    if !spaces.is_empty() {
        for r in &comp {
            if let Some(Value::Ref(s)) = doc.attr(*r, "RelatingStructure")?
                && spaces.contains(&id_key(s))
            {
                for x in ref_list(doc.attr(*r, "RelatedElements")?.as_ref()) {
                    in_st.add(x);
                }
            }
        }
    }
    Ok(in_st)
}
/// Parts of the elements (aggregates, nests) belong with them.
fn grow_parts(doc: &Doc<'_>, in_st: &mut OSet) -> R<()> {
    let mut rels = doc.of_type("IFCRELAGGREGATES");
    rels.extend(doc.of_type("IFCRELNESTS"));
    let mut grew = true;
    while grew {
        grew = false;
        for r in &rels {
            if let Some(Value::Ref(s)) = doc.attr(*r, "RelatingObject")?
                && in_st.has(s)
            {
                for x in ref_list(doc.attr(*r, "RelatedObjects")?.as_ref()) {
                    if in_st.add(x) {
                        grew = true;
                    }
                }
            }
        }
    }
    Ok(())
}

/// `propValue`: the text of a single value, None for another kind of property.
fn prop_value(doc: &Doc<'_>, prop: f64) -> R<Option<String>> {
    if doc.ty(prop) != Some("IFCPROPERTYSINGLEVALUE") {
        return Ok(None);
    }
    let p = doc.params(prop)?;
    let v = p.get(2);
    let x = match v {
        Some(Value::Typed(t)) => Some(&t.1),
        o => o,
    };
    Ok(Some(match x {
        Some(Value::Enum(e)) => e.to_string(),
        None | Some(Value::Null) => String::new(),
        Some(o) => js_string_of(o),
    }))
}
struct PropSet {
    set: JsStr,
    props: Vec<(JsStr, Option<String>)>,
}
/// element id → indexes into the list of property sets, and that list
type PropIndex = (HashMap<u64, Vec<usize>>, Vec<PropSet>);
/// `propertyIndex(doc)`
fn property_sets(doc: &Doc<'_>) -> R<PropIndex> {
    let mut by_el: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut sets: Vec<PropSet> = Vec::new();
    for rel in doc.of_type("IFCRELDEFINESBYPROPERTIES") {
        let pd = doc.attr(rel, "RelatingPropertyDefinition")?;
        for s in ref_list(pd.as_ref()) {
            if !doc.has(s) || doc.ty(s) != Some("IFCPROPERTYSET") {
                continue;
            }
            let sname = name_of(doc, s)?;
            let mut props = Vec::new();
            for x in ref_list(doc.attr(s, "HasProperties")?.as_ref()) {
                if doc.has(x) {
                    props.push((name_of(doc, x)?, prop_value(doc, x)?));
                }
            }
            let at = sets.len();
            sets.push(PropSet { set: sname, props });
            for el in ref_list(doc.attr(rel, "RelatedObjects")?.as_ref()) {
                by_el.entry(id_key(el)).or_default().push(at);
            }
        }
    }
    Ok((by_el, sets))
}

/// `pickStoreys(doc, text)`: every storey by elevation, and the ones the text names.
fn pick_storeys(doc: &Doc<'_>, text: &str) -> R<(Vec<f64>, Vec<f64>)> {
    let all = sorted_storeys(doc)?;
    let want = trim_js(text).to_string();
    let lower = want.to_lowercase();
    let mut hit: Vec<f64> = Vec::new();
    for s in &all {
        let long = js_string_or_empty(doc.attr(*s, "LongName")?.as_ref()).to_lowercase();
        if name_of(doc, *s)?.lossy().to_lowercase() == lower || long == lower {
            hit.push(*s);
        }
    }
    if hit.is_empty() && !want.is_empty() && want.bytes().all(|c| c.is_ascii_digit()) {
        let n = js_number(&want) - 1.0;
        if let Some(i) = crate::util::f64_index(n, all.len())
            && let Some(s) = all.get(i)
        {
            hit = vec![*s];
        }
    }
    if hit.is_empty() {
        let g = glob(&want)?;
        for s in &all {
            if gtest(&g, &name_of(doc, *s)?)? {
                hit.push(*s);
            }
        }
    }
    Ok((all, hit))
}

/// `text.split(/[,;\s]+/).filter(Boolean)`
fn split_classes(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c == ';' || is_js_space(u32::from(c))).filter(|x| !x.is_empty()).map(str::to_uppercase).collect()
}

fn prep_keep<'a>(files: &'a [File], inp: &J, opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let storey = trim_js(&j_or_empty(inp.get("storey"))).to_string();
    let classes = trim_js(&j_or_empty(inp.get("classes"))).to_string();
    let name_p = trim_js(&j_or_empty(inp.get("name"))).to_string();
    let prop_p = trim_js(&j_or_empty(inp.get("property"))).to_string();
    if storey.is_empty() && classes.is_empty() && name_p.is_empty() && prop_p.is_empty() {
        return Ok(Prepared::refused(refuse("fixup.keep.nofilter", vec![])));
    }
    let mut cand: Vec<f64> = doc
        .ids()
        .into_iter()
        .filter(|&id| {
            (doc.is(id, "IFCPRODUCT")
                && !(doc.is(id, "IFCSPATIALSTRUCTUREELEMENT") && !doc.is(id, "IFCSPACE"))
                && !doc.is(id, "IFCSPATIALELEMENT"))
                || doc.is(id, "IFCSPACE")
        })
        .collect();
    let mut lines: Vec<J> = Vec::new();
    if !storey.is_empty() {
        let (all, hit) = pick_storeys(&doc, &storey)?;
        if hit.is_empty() {
            let mut names = Vec::new();
            for s in all.iter().take(12) {
                names.push(name_of(&doc, *s)?.lossy().into_owned());
            }
            return Ok(Prepared::refused(refuse("fixup.keep.nostorey", vec![("storeys", J::Str(names.join(", ")))])));
        }
        let mut in_st = storey_elements(&doc, &hit)?;
        grow_parts(&doc, &mut in_st)?;
        cand.retain(|id| in_st.has(*id));
        let mut names = Vec::new();
        for s in &hit {
            names.push(name_of(&doc, *s)?.lossy().into_owned());
        }
        lines.push(msg("fixup.keep.storey", vec![("name", J::Str(names.join(", ")))]));
    }
    if !classes.is_empty() {
        let want = split_classes(&classes);
        cand.retain(|id| want.iter().any(|w| doc.is(*id, w)));
        lines.push(msg("fixup.keep.classes", vec![("classes", J::Str(want.join(", ")))]));
    }
    if !name_p.is_empty() {
        let g = glob(&name_p)?;
        let mut keep = Vec::new();
        for id in &cand {
            if gtest(&g, &name_of(&doc, *id)?)? {
                keep.push(*id);
            }
        }
        cand = keep;
        lines.push(msg("fixup.keep.name", vec![("pattern", J::Str(name_p.clone()))]));
    }
    if !prop_p.is_empty() {
        let re = fixed_re(r"^(?:(.+?)\.)?([^.=]+?)\s*(=|~)\s*(.*)$", "")?;
        let pu = units(&prop_p);
        let Some(m) = re.exec(&pu)? else { return Ok(Prepared::refused(refuse("fixup.keep.badproperty", vec![]))) };
        let grp = |k: usize| -> Option<String> {
            m.caps.get(k).copied().flatten().map(|(a, b)| String::from_utf16_lossy(pu.get(a..b).unwrap_or(&[])))
        };
        let (set_n, prop_n, op, val) = (grp(1), grp(2).unwrap_or_default(), grp(3).unwrap_or_default(), grp(4).unwrap_or_default());
        let (by_el, sets) = property_sets(&doc)?;
        let gv = if op == "~" { Some(glob(&val)?) } else { None };
        let gs = match &set_n {
            Some(s) if !s.is_empty() => Some(glob(s)?),
            _ => None,
        };
        let gp = glob(&prop_n)?;
        let want_val = trim_js(&val).to_lowercase();
        let mut keep = Vec::new();
        for id in &cand {
            let mut any = false;
            for si in by_el.get(&id_key(*id)).map(Vec::as_slice).unwrap_or(&[]) {
                let Some(s) = sets.get(*si) else { continue };
                let set_ok = match &gs {
                    Some(g) => gtest(g, &s.set)?,
                    None => true,
                };
                if !set_ok {
                    continue;
                }
                let mut hit = false;
                for (pn, pv) in &s.props {
                    if gtest(&gp, pn)?
                        && let Some(v) = pv
                    {
                        let ok = if op == "=" {
                            v.to_lowercase() == want_val
                        } else {
                            match &gv {
                                Some(g) => gtest_str(g, v)?,
                                None => false,
                            }
                        };
                        if ok {
                            hit = true;
                            break;
                        }
                    }
                }
                if hit {
                    any = true;
                    break;
                }
            }
            if any {
                keep.push(*id);
            }
        }
        cand = keep;
        lines.push(msg("fixup.keep.property", vec![("pattern", J::Str(prop_p.clone()))]));
    }
    if cand.is_empty() {
        return Ok(Prepared::refused(refuse("fixup.keep.none", vec![])));
    }
    let before = counts_by_class(&doc, &doc.of_type("IFCELEMENT"));
    let c = closure(&doc, &cand, opts)?;
    let kept_els: Vec<f64> = c.keep.v.iter().copied().filter(|id| is_element(&doc, *id)).collect();
    let after = counts_by_class(&doc, &kept_els);
    let n_before = element_count(&doc);
    let mut plan = Plan::ok_with(
        vec![
            ("elementsBefore", ju(n_before)),
            ("elementsAfter", ju(kept_els.len())),
            ("picked", ju(cand.len())),
            ("linesBefore", ju(doc.ids().len())),
            ("linesAfter", ju(c.keep.len().saturating_add(c.rels.len()))),
        ],
        lines,
    );
    plan.lines.push(msg("fixup.keep.count", vec![("before", ju(n_before)), ("after", ju(kept_els.len())), ("picked", ju(cand.len()))]));
    for id in cand.iter().take(4) {
        plan.examples.push(msg("fixup.keep.example", vec![("cls", J::Str(class_of(&doc, *id))), ("name", jjs(&name_of(&doc, *id)?))]));
    }
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let out = emit_kept(&doc, &c)?;
        let types = c.keep.v.iter().filter(|id| doc.is(**id, "IFCTYPEOBJECT")).count();
        let psets = c.keep.v.iter().filter(|id| matches!(doc.ty(**id), Some("IFCPROPERTYSET" | "IFCELEMENTQUANTITY"))).count();
        let mut lines = plan_lines;
        lines.push(msg("fixup.keep.types", vec![("n", ju(types))]));
        lines.push(msg("fixup.keep.psets", vec![("n", ju(psets))]));
        lines.push(msg("fixup.keep.byclass", vec![("before", J::Str(before.stringify())), ("after", J::Str(after.stringify()))]));
        let bytes = out.save(opts, None)?;
        Ok(EmitOut::Bytes { bytes, lines })
    });
    Ok(Prepared::with(plan, emit))
}

// ---------------------------------------------------------------------------------------------------------------- 3. remove property / quantity sets

fn prep_remove_sets<'a>(files: &'a [File], inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let pat = trim_js(&j_or_empty(inp.get("pattern"))).to_string();
    if pat.is_empty() {
        return Ok(Prepared::refused(refuse("fixup.sets.nopattern", vec![])));
    }
    let kind = match inp.get("kind") {
        Some(J::Str(k)) if k == "property" || k == "quantity" => k.as_str(),
        _ => "both",
    };
    let g = glob(&pat)?;
    let types: &[&str] = match kind {
        "property" => &["IFCPROPERTYSET"],
        "quantity" => &["IFCELEMENTQUANTITY"],
        _ => &["IFCPROPERTYSET", "IFCELEMENTQUANTITY"],
    };
    let mut hit: Vec<f64> = Vec::new();
    for t in types {
        for id in doc.of_type(t) {
            if gtest(&g, &name_of(&doc, id)?)? {
                hit.push(id);
            }
        }
    }
    let hit_set: HashSet<u64> = hit.iter().map(|x| id_key(*x)).collect();
    if hit.is_empty() {
        let plan = Plan::ok_with(vec![("sets", jn(0.0))], vec![msg("fixup.sets.none", vec![("pattern", J::Str(pat))])]);
        return Ok(Prepared::nothing(plan));
    }
    let mut rels: Vec<f64> = Vec::new();
    for r in doc.of_type("IFCRELDEFINESBYPROPERTIES") {
        if ref_list(doc.attr(r, "RelatingPropertyDefinition")?.as_ref()).iter().any(|x| hit_set.contains(&id_key(*x))) {
            rels.push(r);
        }
    }
    let mut names: Vec<(String, usize)> = Vec::new();
    for id in &hit {
        bump(&mut names, &name_of(&doc, *id)?.lossy());
    }
    let sets_before = doc.of_type("IFCPROPERTYSET").len().saturating_add(doc.of_type("IFCELEMENTQUANTITY").len());
    let mut plan = Plan::ok_with(
        vec![("sets", ju(hit.len())), ("relations", ju(rels.len())), ("setsBefore", ju(sets_before))],
        vec![msg(
            "fixup.sets.count",
            vec![
                ("n", ju(hit.len())),
                ("names", J::Str(names.iter().take(6).map(|n| n.0.clone()).collect::<Vec<_>>().join(", "))),
                ("relations", ju(rels.len())),
            ],
        )],
    );
    for (n, c) in names.iter().take(5) {
        plan.examples.push(msg("fixup.sets.example", vec![("name", J::Str(n.clone())), ("n", ju(*c))]));
    }
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut doc = doc;
        // type objects list their sets: the reference goes
        for id in doc.of_type("IFCTYPEOBJECT") {
            let Some(i) = doc.schema().entity(doc.ty_or(id)).and_then(|e| e.attr_index("HasPropertySets")) else { continue };
            let p = doc.params(id)?.to_vec();
            if let Some(Value::List(l)) = p.get(i)
                && l.iter().any(|x| matches!(x, Value::Ref(n) if hit_set.contains(&id_key(*n))))
            {
                let nl: Vec<Value> = l.iter().filter(|x| !matches!(x, Value::Ref(n) if hit_set.contains(&id_key(*n)))).cloned().collect();
                let mut np = p.clone();
                if let Some(s) = np.get_mut(i) {
                    *s = if nl.is_empty() { Value::Null } else { Value::List(nl.into_boxed_slice()) };
                }
                doc.set(id, np, None);
            }
        }
        let mut seed = rels.clone();
        seed.extend(hit.iter().copied());
        drop_with_orphans(&mut doc, &seed)?;
        let left = doc.of_type("IFCPROPERTYSET").len().saturating_add(doc.of_type("IFCELEMENTQUANTITY").len());
        let mut lines = plan_lines;
        lines.push(msg("fixup.sets.left", vec![("n", ju(left))]));
        let bytes = doc.save(opts, None)?;
        Ok(EmitOut::Bytes { bytes, lines })
    });
    Ok(Prepared::with(plan, emit))
}

// ---------------------------------------------------------------------------------------------------------------- 4. merge

/// In a joined file, what two inputs both carried (same GlobalId) becomes one: types, property sets and storeys;
/// relations take the union of what they relate. Products stay.
fn unify_duplicates(doc: &mut Doc<'_>) -> R<(HashMap<u64, f64>, usize)> {
    let mut order: Vec<Vec<f64>> = Vec::new();
    let mut at: HashMap<Vec<u16>, usize> = HashMap::new();
    for id in doc.of_type("IFCROOT") {
        if let Some(Value::Str(g)) = doc.params(id)?.first() {
            let k = g.units();
            let i = *at.entry(k).or_insert_with(|| {
                order.push(Vec::new());
                order.len().saturating_sub(1)
            });
            if let Some(v) = order.get_mut(i) {
                v.push(id);
            }
        }
    }
    let mut map: HashMap<u64, f64> = HashMap::new();
    let mut dropped: Vec<f64> = Vec::new();
    for ids in &order {
        if ids.len() < 2 {
            continue;
        }
        let first = ids.first().copied().unwrap_or(0.0);
        let t0 = doc.ty(first).map(str::to_string);
        for &id in ids.iter().skip(1) {
            if doc.ty(id).map(str::to_string) != t0 {
                continue;
            }
            if doc.is(id, "IFCRELATIONSHIP") {
                let Some((_, related)) = rel_attrs(doc, id) else { continue };
                let mut np = doc.params(first)?.to_vec();
                let other = doc.params(id)?.to_vec();
                for i in related {
                    if let (Some(Value::List(a)), Some(Value::List(b))) = (np.get(i).cloned(), other.get(i)) {
                        let mut have_refs: HashSet<u64> = HashSet::new();
                        let mut have_undef = false;
                        for x in a.iter() {
                            match x {
                                Value::Ref(n) => {
                                    have_refs.insert(id_key(*n));
                                }
                                v if v.truthy() => have_undef = true,
                                _ => {}
                            }
                        }
                        let mut joined: Vec<Value> = a.to_vec();
                        for x in b.iter() {
                            let keep = match x {
                                Value::Ref(n) => !have_refs.contains(&id_key(*n)),
                                v if v.truthy() => !have_undef,
                                _ => false,
                            };
                            if keep {
                                joined.push(x.clone());
                            }
                        }
                        if let Some(s) = np.get_mut(i) {
                            *s = Value::List(joined.into_boxed_slice());
                        }
                    }
                }
                doc.set(first, np, None);
            } else if !(doc.is(id, "IFCTYPEOBJECT") || doc.is(id, "IFCPROPERTYSETDEFINITION") || doc.is(id, "IFCBUILDINGSTOREY")) {
                continue;
            }
            map.insert(id_key(id), first);
            dropped.push(id);
        }
    }
    if !dropped.is_empty() {
        drop_with_orphans(doc, &dropped)?;
    }
    Ok((map, dropped.len()))
}

/// The kept places of a model file (places.js): the records of its project's property set CadCraft_Places.
pub fn place_records(bytes: &[u8], name: &str) -> R<Vec<PlaceRecord>> {
    let doc = Doc::new(bytes, name)?;
    let mut props: Vec<(String, String)> = Vec::new();
    for id in doc.of_type("IFCPROPERTYSET") {
        if !matches!(doc.attr(id, "Name")?, Some(Value::Str(s)) if s.lossy() == PLACES_PSET) {
            continue;
        }
        for p in ref_list(doc.attr(id, "HasProperties")?.as_ref()) {
            if !doc.has(p) || doc.ty(p) != Some("IFCPROPERTYSINGLEVALUE") {
                continue;
            }
            let n = doc.attr(p, "Name")?;
            let v = doc.attr(p, "NominalValue")?;
            let text = match &v {
                Some(Value::Typed(t)) => Some(&t.1),
                o => o.as_ref(),
            };
            if let (Some(Value::Str(n)), Some(Value::Str(t))) = (n, text) {
                let (n, t) = (n.lossy().into_owned(), t.lossy().into_owned());
                match props.iter_mut().find(|e| e.0 == n) {
                    Some(e) => e.1 = t,
                    None => props.push((n, t)),
                }
            }
        }
    }
    Ok(places::parse_records(&props))
}

/// Where a file's own map conversion puts it, in meters.
struct MapPlace {
    x: f64,
    y: f64,
    z: f64,
    turn: f64,
    scale: f64,
    system: String,
}
fn map_place(doc: &Doc<'_>) -> R<Option<MapPlace>> {
    let g = match crate::geo::ctx::GeoCtx::new(&doc.m).and_then(|c| c.georef()) {
        Ok(Some(g)) => g,
        _ => return Ok(None),
    };
    let file_m = length_unit(doc)?.map_or(1.0, |u| u.scale);
    let mut map_m = file_m; // IFC: a projected CRS without MapUnit uses the project's length unit
    if let Some(crs) = doc.of_type("IFCPROJECTEDCRS").first().copied()
        && let Some(Value::Ref(u)) = doc.attr(crs, "MapUnit")?
        && doc.ty(u) == Some("IFCSIUNIT")
    {
        map_m = enum_name(doc.params(u)?.get(2)).and_then(prefix_scale).unwrap_or(1.0);
    }
    let m = g.matrix;
    let name = g.crs.as_ref().and_then(|c| c.name.clone()).unwrap_or_default();
    let system: String = name.chars().filter(|c| !is_js_space(u32::from(*c))).collect::<String>().to_uppercase();
    Ok(Some(MapPlace {
        x: m[12] * map_m,
        y: m[13] * map_m,
        z: m[14] * map_m,
        turn: m[1].jatan2(m[0]) * 180.0 / std::f64::consts::PI,
        scale: jsmath::hypot(&[m[0], m[1]]) * map_m / file_m,
        system,
    }))
}

/// A merge input's `records`: the well-formed ones.
fn record_from_j(r: &J) -> Option<PlaceRecord> {
    let f = |k: &str| r.get(k).and_then(J::finite);
    let (J::Str(file), J::Str(kind)) = (r.get("file")?, r.get("kind")?) else { return None };
    let mut rec = PlaceRecord::new(file, kind, &Place { x: f("x")?, y: f("y")?, z: f("z")?, turn: f("turn")? });
    rec.size = r.get("size").cloned().unwrap_or(J::Null);
    rec.hash = r.get("hash").cloned().unwrap_or(J::Null);
    Some(rec)
}

enum PlacedOut {
    Refused(Plan),
    Placed(Vec<Option<Place>>, Vec<J>),
}
/// The place of every input of a merge (meters, relative to the first file's own coordinates for `byMap`, else as recorded).
fn merge_places(files: &[File], docs: &[Doc<'_>], inp: &J) -> R<PlacedOut> {
    let mut lines: Vec<J> = Vec::new();
    let mut places: Vec<Option<Place>> = vec![None; docs.len()];
    let records: Vec<PlaceRecord> = match inp.get("records") {
        Some(J::Arr(a)) => a.iter().filter_map(record_from_j).collect(),
        _ => Vec::new(),
    };
    let refused = |code: &str, file: &str| PlacedOut::Refused(refuse(code, vec![("file", jstr(file))]));
    if inp.get("byMap").is_some_and(J::truthy) {
        let Some(a) = map_place(docs.first().ok_or_else(|| FixError::Thrown("no file".into()))?)? else {
            return Ok(refused("fixup.merge.nomap", files.first().map_or("", |f| &f.name)));
        };
        for k in 1..docs.len() {
            let fname = files.get(k).map_or("", |f| &f.name);
            let Some(d) = docs.get(k) else { continue };
            let Some(b) = map_place(d)? else { return Ok(refused("fixup.merge.nomap", fname)) };
            if !a.system.is_empty() && !b.system.is_empty() && a.system != b.system {
                return Ok(refused("fixup.merge.mapsystem", fname));
            }
            if (b.scale / a.scale - 1.0).abs() > 1e-6 {
                return Ok(refused("fixup.merge.mapscale", fname));
            }
            let rel = places::compose(
                &places::invert(&Place { x: a.x, y: a.y, z: a.z, turn: a.turn }),
                &Place { x: b.x, y: b.y, z: b.z, turn: b.turn },
            );
            if let Some(s) = places.get_mut(k) {
                *s = Some(Place { x: rel.x / a.scale, y: rel.y / a.scale, z: rel.z / a.scale, turn: rel.turn });
            }
        }
    }
    for k in 0..docs.len() {
        let Some(f) = files.get(k) else { continue };
        let hash = places::hash_of(&f.bytes);
        let Some((rec, changed)) = places::find_record(&records, &f.name, Some(usize_f64(f.bytes.len())), Some(&hash), "model") else {
            continue;
        };
        if let Some(s) = places.get_mut(k) {
            *s = Some(rec.place());
        }
        if changed {
            lines.push(msg("fixup.merge.placed.changed", vec![("file", jstr(&f.name))]));
        }
    }
    match inp.get("typed") {
        Some(J::Arr(a)) => {
            for name in a {
                let n = j_string(name).to_lowercase();
                if !files.iter().any(|f| f.name.to_lowercase() == n) {
                    return Ok(PlacedOut::Refused(refuse("fixup.merge.place.unknown", vec![("file", name.clone())])));
                }
            }
        }
        Some(J::Str(s)) if !s.is_empty() => {
            for ch in s.chars() {
                let n = ch.to_string().to_lowercase();
                if !files.iter().any(|f| f.name.to_lowercase() == n) {
                    return Ok(PlacedOut::Refused(refuse("fixup.merge.place.unknown", vec![("file", J::Str(ch.to_string()))])));
                }
            }
        }
        Some(v) if v.truthy() && !matches!(v, J::Str(_)) => {
            let what = match v {
                J::Num(n) => format!("number {}", crate::upgrade::js_num_any(*n)),
                J::Bool(b) => format!("boolean {b}"),
                _ => "object".to_string(),
            };
            return Err(FixError::Thrown(format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))")));
        }
        _ => {}
    }
    let n6 = |v: f64| jsmath::round(v * 1e6) / 1e6;
    for k in 0..docs.len() {
        let Some(Some(p)) = places.get(k).copied() else { continue };
        let truthy = |v: f64| v != 0.0 && !v.is_nan();
        if !(truthy(p.x) || truthy(p.y) || truthy(p.z) || truthy(p.turn)) {
            if let Some(s) = places.get_mut(k) {
                *s = None;
            }
        } else {
            let fname = files.get(k).map_or("", |f| &f.name);
            lines.push(msg(
                "fixup.merge.placed",
                vec![("file", jstr(fname)), ("x", jn(n6(p.x))), ("y", jn(n6(p.y))), ("z", jn(n6(p.z))), ("turn", jn(n6(p.turn)))],
            ));
        }
    }
    Ok(PlacedOut::Placed(places, lines))
}

/// Move everything a file places: every local placement that stands on its own is hung under one new placement.
fn place_file(doc: &mut Doc<'_>, place: &Place, unit_m: f64) -> R<usize> {
    let mut roots = Vec::new();
    for id in doc.of_type("IFCLOCALPLACEMENT") {
        if !vtruthy(doc.attr(id, "PlacementRelTo")?.as_ref()) {
            roots.push(id);
        }
    }
    if roots.is_empty() {
        return Ok(0);
    }
    let a = place.turn * std::f64::consts::PI / 180.0;
    let (c, s) = (a.jcos(), a.jsin());
    let clean = |v: f64| if v.abs() < 1e-15 { 0.0 } else { v };
    let num = |x: f64| Value::Num(x);
    let at = doc.add(
        "IFCCARTESIANPOINT",
        vec![(
            "Coordinates",
            Value::List(vec![num(rnd(place.x / unit_m)), num(rnd(place.y / unit_m)), num(rnd(place.z / unit_m))].into_boxed_slice()),
        )],
    );
    let up = doc.add("IFCDIRECTION", vec![("DirectionRatios", Value::List(vec![num(0.0), num(0.0), num(1.0)].into_boxed_slice()))]);
    let along =
        doc.add("IFCDIRECTION", vec![("DirectionRatios", Value::List(vec![num(clean(c)), num(clean(s)), num(0.0)].into_boxed_slice()))]);
    let axis =
        doc.add("IFCAXIS2PLACEMENT3D", vec![("Location", Value::Ref(at)), ("Axis", Value::Ref(up)), ("RefDirection", Value::Ref(along))]);
    let top = doc.add("IFCLOCALPLACEMENT", vec![("RelativePlacement", Value::Ref(axis))]);
    for id in &roots {
        let mut p = doc.params(*id)?.to_vec();
        set_at(&mut p, 0, Value::Ref(top));
        doc.set(*id, p, None);
    }
    Ok(roots.len())
}

fn prep_merge<'a>(files: &'a [File], inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    if files.len() < 2 {
        return Ok(Prepared::refused(refuse("fixup.merge.needtwo", vec![])));
    }
    let mut docs: Vec<Doc<'a>> = Vec::new();
    for f in files {
        docs.push(Doc::new(&f.bytes, &f.name)?);
    }
    let fam0 = docs.first().map(|d| d.schema().name);
    if docs.iter().any(|d| Some(d.schema().name) != fam0) {
        let names: Vec<String> = docs.iter().map(Doc::schema_name).collect();
        return Ok(Prepared::refused(refuse("fixup.merge.schema", vec![("schemas", J::Str(names.join(", ")))])));
    }
    let mut units: Vec<Option<LengthUnit>> = Vec::new();
    for d in &docs {
        units.push(length_unit(d)?);
    }
    let s0 = units.first().and_then(Option::as_ref).map_or(1.0, |u| u.scale);
    let same = units.iter().all(|u| u.as_ref().map_or(1.0, |u| u.scale) == s0);
    let convert =
        matches!(inp.get("convert"), Some(J::Bool(true))) || j_is_str(inp.get("convert"), "yes") || j_is_str(inp.get("convert"), "true");
    if !same && !convert {
        let us: Vec<String> =
            units.iter().map(|u| u.as_ref().map_or("?".to_string(), |u| u.key.map_or_else(|| js_num(u.scale), str::to_string))).collect();
        return Ok(Prepared::refused(refuse("fixup.merge.units", vec![("units", J::Str(us.join(", ")))])));
    }
    if !same && units.iter().any(Option::is_none) {
        return Ok(Prepared::refused(refuse("fixup.merge.nounit", vec![])));
    }
    let total = docs.iter().map(element_count).fold(0usize, usize::saturating_add);
    let mut plan = Plan::ok_with(
        vec![("files", ju(docs.len())), ("elements", ju(total))],
        vec![msg("fixup.merge.count", vec![("files", ju(docs.len())), ("elements", ju(total))])],
    );
    if !same {
        plan.lines.push(msg("fixup.merge.convert", vec![]));
    }
    let placed = match merge_places(files, &docs, inp)? {
        PlacedOut::Refused(p) => return Ok(Prepared::refused(p)),
        PlacedOut::Placed(p, l) => (p, l),
    };
    plan.lines.extend(placed.1.iter().cloned());
    // products that share a GlobalId across the files stay two (they are reported); types, property sets and relations that are the same are joined
    let mut seen: HashMap<Vec<u16>, usize> = HashMap::new();
    let mut dup = 0usize;
    for (di, d) in docs.iter().enumerate() {
        for id in d.of_type("IFCPRODUCT") {
            if d.is(id, "IFCSITE") || d.is(id, "IFCBUILDING") || d.is(id, "IFCBUILDINGSTOREY") {
                continue;
            }
            let Some(Value::Str(g)) = d.params(id)?.first().cloned() else { continue };
            let k = g.units();
            match seen.get(&k) {
                Some(o) if *o != di => dup = dup.saturating_add(1),
                Some(_) => {}
                None => {
                    seen.insert(k, di);
                }
            }
        }
    }
    if dup > 0 {
        plan.lines.push(msg("fixup.merge.dupids", vec![("n", ju(dup))]));
    }
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut docs = docs;
        let places = placed.0;
        if !same {
            for k in 1..docs.len() {
                let (Some(Some(uk)), Some(Some(u0))) = (units.get(k), units.first()) else { continue };
                if let Some(d) = docs.get_mut(k) {
                    scale_lengths(d, uk.scale / u0.scale, opts)?;
                }
            }
        }
        let unit_m = units.first().and_then(Option::as_ref).map_or(1.0, |u| u.scale);
        for (k, d) in docs.iter_mut().enumerate() {
            if let Some(Some(p)) = places.get(k) {
                place_file(d, p, unit_m)?;
            }
        }
        let base = docs.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
        let project = base.of_type("IFCPROJECT").first().copied();
        let header = base.header_text();
        let mut out_lines: Vec<Vec<u8>> = Vec::new();
        for id in base.ids() {
            out_lines.push(base.line(id)?);
        }
        // spatial objects of the first file by GlobalId
        let mut by_guid: HashMap<String, f64> = HashMap::new();
        for t in ["IFCSITE", "IFCBUILDING"] {
            for id in base.of_type(t) {
                by_guid.insert(format!("{t}:{}", js_concat_of(base.params(id)?.first())), id);
            }
        }
        let mut max_base = base.next_id - 1.0;
        let (mut merged, mut dropped) = (0usize, 0usize);
        for d in docs.iter().skip(1) {
            let shift = max_base;
            let mut map: HashMap<u64, f64> = HashMap::new();
            if let (Some(prj), Some(project)) = (d.of_type("IFCPROJECT").first().copied(), project) {
                map.insert(id_key(prj), project);
            }
            let mut into = 0usize;
            let mut into_ids: HashSet<u64> = HashSet::new();
            for t in ["IFCSITE", "IFCBUILDING"] {
                for id in d.of_type(t) {
                    if let Some(hit) = by_guid.get(&format!("{t}:{}", js_concat_of(d.params(id)?.first()))) {
                        map.insert(id_key(id), *hit);
                        if into_ids.insert(id_key(id)) {
                            into = into.saturating_add(1);
                        }
                    }
                }
            }
            let same2: HashSet<u64> = map.keys().copied().collect();
            let ids = d.ids();
            for (i, &id) in ids.iter().enumerate() {
                tick(opts, i, ids.len())?;
                if same2.contains(&id_key(id)) {
                    dropped = dropped.saturating_add(1);
                    continue;
                }
                // an aggregation that only ties unified objects together is already in the first file
                if d.ty(id) == Some("IFCRELAGGREGATES") {
                    let rel = ref_list(d.attr(id, "RelatingObject")?.as_ref());
                    let rs = ref_list(d.attr(id, "RelatedObjects")?.as_ref());
                    if rel.iter().all(|x| same2.contains(&id_key(*x))) && rs.iter().all(|x| same2.contains(&id_key(*x))) {
                        dropped = dropped.saturating_add(1);
                        continue;
                    }
                }
                let f = |n: f64| map.get(&id_key(n)).copied().unwrap_or(n + shift);
                out_lines.push(remap_text(&d.line(id)?, &f));
                max_base = jsmath::max(max_base, id + shift);
            }
            merged = merged.saturating_add(into);
        }
        let mut joined_bytes = header.clone();
        for (k, l) in out_lines.iter().enumerate() {
            if k > 0 {
                joined_bytes.push(b'\n');
            }
            joined_bytes.extend_from_slice(l);
        }
        joined_bytes.push(b'\n');
        joined_bytes.extend_from_slice(FOOT);
        let mut joined = Doc::new(&joined_bytes, "merged")?;
        let (umap, udropped) = unify_duplicates(&mut joined)?;
        let bytes_out =
            if umap.is_empty() { joined_bytes.clone() } else { joined.save_mapped(&umap.iter().map(|(k, v)| (*k, *v)).collect())? };
        dropped = dropped.saturating_add(udropped);
        let mut lines = plan_lines;
        lines.push(msg("fixup.merge.done", vec![("merged", ju(merged)), ("dropped", ju(dropped))]));
        Ok(EmitOut::Bytes { bytes: bytes_out, lines })
    });
    let mut p = Prepared::with(plan, emit);
    p.bytes_out = true;
    Ok(p)
}

// ---------------------------------------------------------------------------------------------------------------- 5. split by storey

fn slug_of(name: &[u16]) -> String {
    // name.replace(/[^\w.-]+/g, '_').replace(/^_+|_+$/g, '')
    let word = |u: u16| matches!(u, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F | 0x2E | 0x2D);
    let mut s = String::new();
    let mut in_run = false;
    for &u in name {
        if word(u) {
            s.push(char::from(u8::try_from(u).unwrap_or(b'_')));
            in_run = false;
        } else if !in_run {
            s.push('_');
            in_run = true;
        }
    }
    s.trim_matches('_').to_string()
}
/// `name.replace(/\.ifc$/i, '')`
fn strip_ifc(name: &str) -> &str {
    let n = name.len();
    if n >= 4 && name.get(n.saturating_sub(4)..).is_some_and(|t| t.eq_ignore_ascii_case(".ifc")) {
        name.get(..n.saturating_sub(4)).unwrap_or(name)
    } else {
        name
    }
}

fn prep_split<'a>(files: &'a [File], _inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let storeys = sorted_storeys(&doc)?;
    if storeys.len() < 2 {
        return Ok(Prepared::refused(refuse("fixup.split.onestorey", vec![])));
    }
    struct Part {
        s: f64,
        els: Vec<f64>,
        name: JsStr,
    }
    let mut parts: Vec<Part> = Vec::new();
    for s in &storeys {
        let mut in_st = storey_elements(&doc, &[*s])?;
        grow_parts(&doc, &mut in_st)?;
        let els: Vec<f64> = in_st.v.iter().copied().filter(|id| doc.has(*id) && doc.is(*id, "IFCPRODUCT")).collect();
        let nm = name_of(&doc, *s)?;
        let name = if nm.is_empty() { JsStr::Utf8(format!("storey-{}", js_num(*s)).into()) } else { nm };
        parts.push(Part { s: *s, els, name });
    }
    let total = element_count(&doc);
    let mut closures: Vec<Closure> = Vec::new();
    for p in &parts {
        let seeds: Vec<f64> = if p.els.is_empty() { vec![p.s] } else { p.els.clone() };
        let mut c = closure(&doc, &seeds, _opts)?;
        c.keep.add(p.s);
        for r in doc.refs(p.s)? {
            c.keep.add(r);
        }
        closures.push(c);
    }
    let mut in_any = OSet::default();
    for c in &closures {
        for id in &c.keep.v {
            if is_element(&doc, *id) {
                in_any.add(*id);
            }
        }
    }
    let unplaced = total.saturating_sub(in_any.len());
    let mut plan = Plan::ok_with(
        vec![("storeys", ju(storeys.len())), ("elements", ju(total)), ("unplaced", ju(unplaced))],
        vec![msg("fixup.split.count", vec![("n", ju(storeys.len())), ("elements", ju(total))])],
    );
    if unplaced > 0 {
        plan.lines.push(msg("fixup.split.unplaced", vec![("n", ju(unplaced))]));
    }
    for p in parts.iter().take(5) {
        plan.examples.push(msg(
            "fixup.split.example",
            vec![("name", jjs(&p.name)), ("n", ju(p.els.iter().filter(|x| is_element(&doc, **x)).count()))],
        ));
    }
    let base = strip_ifc(&f0.name).to_string();
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut outs: Vec<OutFile> = Vec::new();
        let mut used: HashSet<String> = HashSet::new();
        for (i, p) in parts.iter().enumerate() {
            tick(opts, i, parts.len())?;
            let Some(c) = closures.get(i) else { continue };
            let d2 = emit_kept(&doc, c)?;
            let mut slug = slug_of(&p.name.units());
            if slug.is_empty() {
                slug = format!("storey{}", i.saturating_add(1));
            }
            while used.contains(&slug) {
                slug.push('_');
                slug.push_str(&i.saturating_add(1).to_string());
            }
            used.insert(slug.clone());
            let elements = c.keep.v.iter().filter(|x| is_element(&doc, **x)).count();
            outs.push(OutFile { name: format!("{base}-{slug}.ifc"), bytes: d2.save(opts, None)?, elements });
        }
        let mut lines = plan_lines;
        for o in &outs {
            lines.push(msg("fixup.split.file", vec![("name", jstr(&o.name)), ("elements", ju(o.elements))]));
        }
        Ok(EmitOut::Files { files: outs, lines })
    });
    let mut p = Prepared::with(plan, emit);
    p.multi_out = true;
    Ok(p)
}

// ---------------------------------------------------------------------------------------------------------------- 6. change length unit

fn prep_unit<'a>(files: &'a [File], inp: &J, opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let target = trim_js(&j_or_empty(inp.get("unit"))).to_string();
    let row = unit_row(&target);
    let proto = matches!(
        target.as_str(),
        "constructor"
            | "__defineGetter__"
            | "__defineSetter__"
            | "hasOwnProperty"
            | "__lookupGetter__"
            | "__lookupSetter__"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toString"
            | "valueOf"
            | "toLocaleString"
            | "__proto__"
    );
    if row.is_none() && !proto {
        return Ok(Prepared::refused(refuse("fixup.unit.badunit", vec![])));
    }
    let Some(cur) = length_unit(&doc)? else { return Ok(Prepared::refused(refuse("fixup.unit.nounit", vec![]))) };
    let Some((pre, scale)) = row else {
        // UNITS[target] is an Object.prototype member: the destructuring throws
        let what = if target == "__proto__" { "object" } else { "function" };
        return Err(FixError::Thrown(format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))")));
    };
    let factor = cur.scale / scale;
    let mut plan = Plan::ok_with(vec![("factor", jn(factor))], Vec::new());
    if (factor - 1.0).abs() < 1e-12 && cur.key == Some(target.as_str()) {
        plan.lines.push(msg("fixup.unit.same", vec![("unit", J::Str(target))]));
        plan.set_count("changed", jn(0.0));
        return Ok(Prepared::nothing(plan));
    }
    // count what would be scaled without keeping the edit
    let mut probe = Doc::new(&f0.bytes, &f0.name)?;
    let n = scale_lengths(&mut probe, factor, opts)?;
    plan.set_count("lines", ju(n));
    plan.lines.push(msg(
        "fixup.unit.change",
        vec![
            ("from", J::Str(cur.key.map_or_else(|| js_num(cur.scale), str::to_string))),
            ("to", J::Str(target.clone())),
            ("factor", jn(rnd(factor))),
            ("n", ju(n)),
        ],
    ));
    let mut shown = 0usize;
    for id in probe.of_type("IFCCARTESIANPOINT") {
        if shown >= 2 {
            break;
        }
        if probe.is_edited(id) {
            shown = shown.saturating_add(1);
            plan.examples.push(msg(
                "fixup.unit.example",
                vec![
                    ("from", J::Str(doc.params(id)?.first().map_or_else(|| "undefined".to_string(), |v| value_j(v).stringify()))),
                    ("to", J::Str(probe.params(id)?.first().map_or_else(|| "undefined".to_string(), |v| value_j(v).stringify()))),
                ],
            ));
        }
    }
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut doc = doc;
        scale_lengths(&mut doc, factor, opts)?;
        let r = Value::Ref;
        let en = |s: &str| Value::Enum(s.into());
        if matches!(pre, Some("INCH" | "FOOT")) {
            let si = doc.add_raw("IFCSIUNIT", vec![Value::Derived, en("LENGTHUNIT"), Value::Null, en("METRE")]);
            let dim = doc.add_raw("IFCDIMENSIONALEXPONENTS", [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0].iter().map(|x| Value::Num(*x)).collect());
            let mu = doc.add_raw("IFCMEASUREWITHUNIT", vec![Value::Typed(Box::new(("IFCRATIOMEASURE".into(), Value::Num(scale)))), r(si)]);
            let name = pre.unwrap_or("");
            doc.set(cur.id, vec![r(dim), en("LENGTHUNIT"), Value::Str(JsStr::Utf8(name.into())), r(mu)], Some("IFCCONVERSIONBASEDUNIT"));
        } else {
            doc.set(cur.id, vec![Value::Derived, en("LENGTHUNIT"), pre.map_or(Value::Null, en), en("METRE")], Some("IFCSIUNIT"));
        }
        let mut lines = plan_lines;
        lines.push(msg("fixup.unit.done", vec![("unit", J::Str(target))]));
        let bytes = doc.save(opts, None)?;
        Ok(EmitOut::Bytes { bytes, lines })
    });
    Ok(Prepared::with(plan, emit))
}

// ---------------------------------------------------------------------------------------------------------------- 7. new ids for duplicates

const B64: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// `guidFrom(seed)`: 128 bits from a text seed (two FNV-1a 64 passes), written the IFC way: 22 characters.
pub fn guid_from(seed: &[u16]) -> String {
    let (mut h1, mut h2) = (0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4u64);
    const P: u64 = 0x0000_0100_0000_01b3;
    for &u in seed {
        let c = u64::from(u);
        h1 = (h1 ^ c).wrapping_mul(P);
        h2 = (h2 ^ c.wrapping_add(31)).wrapping_mul(P);
    }
    let mut v: u128 = (u128::from(h1) << 64) | u128::from(h2);
    let mut s: Vec<u8> = Vec::new();
    for _ in 0..22 {
        let d = usize::try_from(v & 63).unwrap_or(0);
        s.push(B64.get(d).copied().unwrap_or(b'0'));
        v >>= 6;
    }
    s.reverse();
    String::from_utf8_lossy(&s).into_owned()
}

fn prep_dup_ids<'a>(files: &'a [File], _inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    struct Dup {
        id: f64,
        first: f64,
        guid: JsStr,
    }
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let mut seen: HashMap<Vec<u16>, f64> = HashMap::new();
    let mut seen_order: Vec<Vec<u16>> = Vec::new();
    let mut dups: Vec<Dup> = Vec::new();
    for id in doc.of_type("IFCROOT") {
        let Some(Value::Str(g)) = doc.params(id)?.first().cloned() else { continue };
        let k = g.units();
        match seen.get(&k) {
            Some(first) => dups.push(Dup { id, first: *first, guid: g }),
            None => {
                seen.insert(k.clone(), id);
                seen_order.push(k);
            }
        }
    }
    let mut plan = Plan::ok_with(vec![("duplicates", ju(dups.len()))], Vec::new());
    if dups.is_empty() {
        plan.lines.push(msg("fixup.dup.none", vec![]));
        return Ok(Prepared::nothing(plan));
    }
    plan.lines.push(msg("fixup.dup.count", vec![("n", ju(dups.len()))]));
    for d in dups.iter().take(5) {
        plan.examples.push(msg("fixup.dup.example", vec![("guid", jjs(&d.guid)), ("first", jn(d.first)), ("second", jn(d.id))]));
    }
    let plan_lines = plan.lines.clone();
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let mut doc = doc;
        let mut used: HashSet<Vec<u16>> = seen_order.into_iter().collect();
        let mut pairs: Vec<J> = Vec::new();
        for d in &dups {
            let mut n = 0u64;
            let g = loop {
                let mut seed = d.guid.units();
                seed.extend(format!(":{}:{}", js_num(d.id), n).encode_utf16());
                n = n.saturating_add(1);
                let g = guid_from(&seed);
                let first = g.bytes().next().and_then(|c| B64.iter().position(|b| *b == c)).unwrap_or(0).min(3);
                let g = format!("{}{}", char::from(B64.get(first).copied().unwrap_or(b'0')), g.get(1..).unwrap_or(""));
                if !used.contains(&units(&g)) {
                    break g;
                }
            };
            used.insert(units(&g));
            let line = doc.line(d.id)?;
            let replaced = replace_first_string(&line, &format_string(&JsStr::Utf8(g.as_str().into())));
            doc.text.insert(id_key(d.id), replaced);
            pairs.push(msg(
                "fixup.dup.renewed",
                vec![("old", jjs(&d.guid)), ("new", J::Str(g)), ("first", jn(d.first)), ("second", jn(d.id))],
            ));
        }
        let mut lines = plan_lines;
        lines.extend(pairs.into_iter().take(50));
        let bytes = doc.save(opts, None)?;
        Ok(EmitOut::Bytes { bytes, lines })
    });
    Ok(Prepared::with(plan, emit))
}

/// `line.replace(/^(#\d+\s*=\s*[A-Za-z0-9_]+\s*\(\s*)'(?:[^']|'')*'/, (m, a) => a + quoted)`
fn replace_first_string(line: &[u8], quoted: &str) -> Vec<u8> {
    let ws = |c: u8| matches!(c, 9..=13 | 32 | 160);
    let at = |i: usize| line.get(i).copied();
    let skip_ws = |mut i: usize| {
        while at(i).is_some_and(ws) {
            i = i.saturating_add(1);
        }
        i
    };
    let mut i = 0usize;
    if at(i) != Some(b'#') {
        return line.to_vec();
    }
    i = i.saturating_add(1);
    let d0 = i;
    while at(i).is_some_and(|c| c.is_ascii_digit()) {
        i = i.saturating_add(1);
    }
    if i == d0 {
        return line.to_vec();
    }
    i = skip_ws(i);
    if at(i) != Some(b'=') {
        return line.to_vec();
    }
    i = skip_ws(i.saturating_add(1));
    let k0 = i;
    while at(i).is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
        i = i.saturating_add(1);
    }
    if i == k0 {
        return line.to_vec();
    }
    i = skip_ws(i);
    if at(i) != Some(b'(') {
        return line.to_vec();
    }
    i = skip_ws(i.saturating_add(1));
    if at(i) != Some(b'\'') {
        return line.to_vec();
    }
    let q0 = i;
    let mut j = i.saturating_add(1);
    let mut last_pair: Option<usize> = None;
    let mut end: Option<usize> = None;
    while j < line.len() {
        if at(j) != Some(b'\'') {
            j = j.saturating_add(1);
        } else if at(j.saturating_add(1)) == Some(b'\'') {
            last_pair = Some(j);
            j = j.saturating_add(2);
        } else {
            end = Some(j);
            break;
        }
    }
    let Some(end) = end.or(last_pair) else { return line.to_vec() };
    let mut out = line.get(..q0).unwrap_or(&[]).to_vec();
    out.extend_from_slice(&latin1_bytes(&units(quoted)));
    out.extend_from_slice(line.get(end.saturating_add(1)..).unwrap_or(&[]));
    out
}

// ---------------------------------------------------------------------------------------------------------------- 8. header only

/// `text.replace(re, replacement)` once (the first match), `$` patterns of the replacement expanded.
fn replace_first_pattern(re: &JsRegExp, text: &[u16], repl: &dyn Fn(&crate::jsregex::Match, &[u16]) -> Vec<u16>) -> R<Vec<u16>> {
    re.last_index.set(0);
    let Some(m) = re.exec(text)? else { return Ok(text.to_vec()) };
    let mut out = text.get(..m.index).unwrap_or(&[]).to_vec();
    out.extend(repl(&m, text));
    out.extend_from_slice(text.get(m.end..).unwrap_or(&[]));
    Ok(out)
}
/// `GetSubstitution` for a replacement string over one match.
fn expand_replacement(repl: &[u16], m: &crate::jsregex::Match, text: &[u16]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let cap = |k: usize| -> Vec<u16> {
        m.caps.get(k).copied().flatten().map(|(a, b)| text.get(a..b).unwrap_or(&[]).to_vec()).unwrap_or_default()
    };
    let ncap = m.caps.len().saturating_sub(1);
    let mut i = 0usize;
    while i < repl.len() {
        let c = repl.get(i).copied().unwrap_or(0);
        if c != 0x24 {
            out.push(c);
            i = i.saturating_add(1);
            continue;
        }
        let n = repl.get(i.saturating_add(1)).copied();
        match n {
            Some(0x24) => {
                out.push(0x24);
                i = i.saturating_add(2);
            }
            Some(0x26) => {
                out.extend(text.get(m.index..m.end).unwrap_or(&[]));
                i = i.saturating_add(2);
            }
            Some(0x60) => {
                out.extend(text.get(..m.index).unwrap_or(&[]));
                i = i.saturating_add(2);
            }
            Some(0x27) => {
                out.extend(text.get(m.end..).unwrap_or(&[]));
                i = i.saturating_add(2);
            }
            Some(d) if (0x30..=0x39).contains(&d) => {
                let d1 = usize::from(d.saturating_sub(0x30));
                let d2 = repl
                    .get(i.saturating_add(2))
                    .copied()
                    .filter(|x| (0x30..=0x39).contains(x))
                    .map(|x| usize::from(x.saturating_sub(0x30)));
                let two = d2.map(|d2| d1.saturating_mul(10).saturating_add(d2)).filter(|v| *v >= 1 && *v <= ncap);
                if let Some(v) = two {
                    out.extend(cap(v));
                    i = i.saturating_add(3);
                } else if d1 >= 1 && d1 <= ncap {
                    out.extend(cap(d1));
                    i = i.saturating_add(2);
                } else {
                    out.push(0x24);
                    i = i.saturating_add(1);
                }
            }
            _ => {
                out.push(0x24);
                i = i.saturating_add(1);
            }
        }
    }
    out
}

fn fam_of(n: &str) -> &'static str {
    let up = n.to_ascii_uppercase();
    if up.starts_with("IFC2X3") {
        "2X3"
    } else if up.starts_with("IFC4X3") {
        "4X3"
    } else if up.starts_with("IFC4") {
        "4"
    } else {
        "?"
    }
}

fn prep_header<'a>(files: &'a [File], inp: &J, _opts: &Opts<'_>) -> R<Prepared<'a>> {
    let f0 = files.first().ok_or_else(|| FixError::Thrown("no file".into()))?;
    let doc = Doc::new(&f0.bytes, &f0.name)?;
    let want = match inp.get("schema") {
        Some(v) if v.truthy() => j_string(v),
        _ => "keep".to_string(),
    };
    let desc = trim_js(&j_or_empty(inp.get("description"))).to_string();
    let head = latin1_units(&doc.header_text());
    let have = doc.schema_name();
    let mut next = head;
    let mut lines: Vec<J> = Vec::new();
    if want != "keep" && want.to_uppercase() != have.to_uppercase() {
        let re = fixed_re(r"(FILE_SCHEMA\s*\(\s*\(\s*)'[^']*'", "i")?;
        let mut repl = units("$1'");
        repl.extend(units(&want.to_uppercase()));
        repl.push(0x27);
        next = replace_first_pattern(&re, &next, &|m, t| expand_replacement(&repl, m, t))?;
        // the header may change alone only when the content already is what the new identifier says
        let (fh, fw) = (fam_of(&have), fam_of(&want));
        let why: Option<(usize, String)> = if fh == fw {
            None
        } else if fh == "4" && fw == "4X3" {
            let mut m = IfcFile::open(&f0.bytes)?;
            let u = crate::upgrade::upgrade_to_ifc43(&mut m, None)?;
            if u.changed > 0 || u.problems.iter().any(|p| p.severity == "error") {
                Some((u.changed, u.problems.first().map(|p| p.text.clone()).unwrap_or_default()))
            } else {
                None
            }
        } else {
            Some((0, String::new()))
        };
        if let Some((n, first)) = why {
            return Ok(Prepared::refused(refuse(
                "fixup.header.content",
                vec![
                    ("from", J::Str(have.clone())),
                    ("to", J::Str(want.to_uppercase())),
                    ("n", ju(n)),
                    ("first", J::Str(slice16(&first, 120))),
                ],
            )));
        }
        lines.push(msg("fixup.header.schema", vec![("from", J::Str(have.clone())), ("to", J::Str(want.to_uppercase()))]));
    }
    if !desc.is_empty() {
        let had = fixed_re("FILE_DESCRIPTION", "i")?.test(&next)?;
        if !had {
            return Ok(Prepared::refused(refuse("fixup.header.nodescription", vec![])));
        }
        let re = fixed_re(r"(FILE_DESCRIPTION\s*\(\s*\()([\s\S]*?)(\)\s*,)", "i")?;
        let q = units(&format_string(&JsStr::Utf8(desc.as_str().into())));
        next = replace_first_pattern(&re, &next, &|m, t| {
            let g = |k: usize| m.caps.get(k).copied().flatten().map(|(a, b)| t.get(a..b).unwrap_or(&[]).to_vec()).unwrap_or_default();
            let mut o = g(1);
            o.extend(q.iter().copied());
            o.extend(g(3));
            o
        })?;
        lines.push(msg("fixup.header.description", vec![("text", J::Str(desc.clone()))]));
    }
    if lines.is_empty() {
        return Ok(Prepared::nothing(Plan::ok_with(vec![("changed", jn(0.0))], vec![msg("fixup.header.nothing", vec![])])));
    }
    let plan = Plan::ok_with(vec![("changed", ju(lines.len()))], lines);
    let plan_lines = plan.lines.clone();
    let header = latin1_bytes(&next);
    let emit: Emit<'a> = Box::new(move |opts: &Opts<'_>| {
        let bytes = doc.save(opts, Some(&header))?;
        Ok(EmitOut::Bytes { bytes, lines: plan_lines })
    });
    Ok(Prepared::with(plan, emit))
}

// ---------------------------------------------------------------------------------------------------------------- registry

/// One input of a fix-up.
#[derive(Clone, Copy, Debug)]
pub struct InputDef {
    pub name: &'static str,
    /// number | text | choice | filter
    pub kind: &'static str,
    pub choices: &'static [&'static str],
    pub optional: bool,
    pub def: Option<&'static str>,
}
const fn inp(
    name: &'static str,
    kind: &'static str,
    choices: &'static [&'static str],
    optional: bool,
    def: Option<&'static str>,
) -> InputDef {
    InputDef { name, kind, choices, optional, def }
}
/// One fix-up of the registry.
#[derive(Clone, Copy, Debug)]
pub struct FixupDef {
    pub id: &'static str,
    pub multi: bool,
    pub multi_out: bool,
    pub inputs: &'static [InputDef],
}
pub const FIXUPS: &[FixupDef] = &[
    FixupDef {
        id: "move-origin",
        multi: false,
        multi_out: false,
        inputs: &[inp("axes", "choice", &["xy", "xyz"], false, Some("xy")), inp("crs", "text", &[], true, None)],
    },
    FixupDef {
        id: "keep-only",
        multi: false,
        multi_out: false,
        inputs: &[
            inp("storey", "filter", &[], true, None),
            inp("classes", "filter", &[], true, None),
            inp("name", "filter", &[], true, None),
            inp("property", "filter", &[], true, None),
        ],
    },
    FixupDef {
        id: "remove-sets",
        multi: false,
        multi_out: false,
        inputs: &[inp("pattern", "text", &[], false, None), inp("kind", "choice", &["both", "property", "quantity"], false, Some("both"))],
    },
    FixupDef { id: "merge", multi: true, multi_out: false, inputs: &[inp("convert", "choice", &["no", "yes"], false, Some("no"))] },
    FixupDef { id: "split-storeys", multi: false, multi_out: true, inputs: &[] },
    FixupDef {
        id: "change-unit",
        multi: false,
        multi_out: false,
        inputs: &[inp("unit", "choice", &["mm", "cm", "m", "in", "ft"], false, Some("m"))],
    },
    FixupDef { id: "new-ids", multi: false, multi_out: false, inputs: &[] },
    FixupDef {
        id: "header-only",
        multi: false,
        multi_out: false,
        inputs: &[
            inp("schema", "choice", &["keep", "IFC2X3", "IFC4", "IFC4X3_ADD2"], false, Some("keep")),
            inp("description", "text", &[], true, None),
        ],
    },
];
fn find(id: &str) -> Option<&'static FixupDef> {
    FIXUPS.iter().find(|f| f.id == id)
}
fn with_defaults(f: &FixupDef, inputs: &J) -> J {
    let mut o: Vec<(String, J)> = match inputs {
        J::Obj(o) => o.clone(),
        _ => Vec::new(),
    };
    for i in f.inputs {
        if let Some(d) = i.def
            && !o.iter().any(|(k, _)| k == i.name)
        {
            o.push((i.name.to_string(), jstr(d)));
        }
    }
    J::Obj(o)
}
fn prep<'a>(id: &str, files: &'a [File], inp: &J, opts: &Opts<'_>) -> R<Prepared<'a>> {
    match id {
        "move-origin" => prep_move_origin(files, inp, opts),
        "keep-only" => prep_keep(files, inp, opts),
        "remove-sets" => prep_remove_sets(files, inp, opts),
        "merge" => prep_merge(files, inp, opts),
        "split-storeys" => prep_split(files, inp, opts),
        "change-unit" => prep_unit(files, inp, opts),
        "new-ids" => prep_dup_ids(files, inp, opts),
        "header-only" => prep_header(files, inp, opts),
        _ => Err(FixError::Thrown("unknown fix-up".into())),
    }
}
/// `guard(fn)`: a thrown error becomes `fixup.unreadable`; a cancel passes through.
fn guarded<'a>(id: &str, files: &'a [File], inp: &J, opts: &Opts<'_>) -> Result<Result<Prepared<'a>, Plan>, FixError> {
    match prep(id, files, inp, opts) {
        Ok(p) => Ok(Ok(p)),
        Err(FixError::Cancelled) => Err(FixError::Cancelled),
        Err(FixError::Thrown(m)) => Ok(Err(refuse("fixup.unreadable", vec![("why", J::Str(slice16(&m, 160)))]))),
    }
}

/// What `plan()` returns: the plan and whether there is nothing to do (None for a refusal made before the fix-up ran).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanResult {
    pub plan: Plan,
    pub none: Option<bool>,
}
impl PlanResult {
    pub fn to_j(&self) -> J {
        self.plan.to_j(self.none)
    }
}

/// `plan(id, files, inputs, opts)`
pub fn plan(id: &str, files: &[File], inputs: &J, opts: &Opts<'_>) -> Result<PlanResult, FixError> {
    let Some(f) = find(id) else { return Ok(PlanResult { plan: refuse("fixup.unknown", vec![("id", jstr(id))]), none: None }) };
    if files.is_empty() {
        return Ok(PlanResult { plan: refuse("fixup.nofile", vec![]), none: None });
    }
    match guarded(id, files, &with_defaults(f, inputs), opts)? {
        Ok(p) => Ok(PlanResult { plan: p.plan, none: Some(p.none) }),
        Err(r) => Ok(PlanResult { plan: r, none: None }),
    }
}

/// How `run()` shapes its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    /// `{ ...refuse(), files, report }`
    Refusal,
    /// `{ ...plan, plan, files, report }`
    PlanRefused,
    /// `{ ok, refused, none, plan, files, report }`
    Done,
}
/// What `run()` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOut {
    pub ok: bool,
    pub refused: Option<J>,
    pub none: bool,
    pub plan: Plan,
    pub files: Vec<File>,
    pub lines: Vec<J>,
    shape: Shape,
}
impl RunOut {
    /// The answer as the JS object, files as `{ name, size }`.
    pub fn to_j(&self) -> J {
        let files =
            J::Arr(self.files.iter().map(|f| J::Obj(vec![("name".into(), jstr(&f.name)), ("size".into(), ju(f.bytes.len()))])).collect());
        let report = J::Obj(vec![("lines".into(), J::Arr(self.lines.clone()))]);
        match self.shape {
            Shape::Refusal => {
                let J::Obj(mut o) = self.plan.to_j(None) else { return J::Null };
                o.push(("files".into(), files));
                o.push(("report".into(), report));
                J::Obj(o)
            }
            Shape::PlanRefused => {
                let J::Obj(mut o) = self.plan.to_j(None) else { return J::Null };
                o.push(("plan".into(), self.plan.to_j(None)));
                o.push(("files".into(), files));
                o.push(("report".into(), report));
                J::Obj(o)
            }
            Shape::Done => J::Obj(vec![
                ("ok".into(), J::Bool(true)),
                ("refused".into(), J::Null),
                ("none".into(), J::Bool(self.none)),
                ("plan".into(), self.plan.to_j(None)),
                ("files".into(), files),
                ("report".into(), report),
            ]),
        }
    }
}
fn refusal_out(plan: Plan) -> RunOut {
    RunOut { ok: false, refused: plan.refused.clone(), none: false, plan, files: Vec::new(), lines: Vec::new(), shape: Shape::Refusal }
}

/// `run(id, files, inputs, opts)`: Err for a cancel, or an error the JS throws while writing.
pub fn run(id: &str, files: &[File], inputs: &J, opts: &Opts<'_>) -> Result<RunOut, FixError> {
    let Some(f) = find(id) else { return Ok(refusal_out(refuse("fixup.unknown", vec![("id", jstr(id))]))) };
    if files.is_empty() {
        return Ok(refusal_out(refuse("fixup.nofile", vec![])));
    }
    let r = match guarded(id, files, &with_defaults(f, inputs), opts)? {
        Ok(p) => p,
        Err(plan) => return Ok(refusal_out(plan)),
    };
    if !r.plan.ok {
        let refused = r.plan.refused.clone();
        return Ok(RunOut {
            ok: false,
            refused,
            none: false,
            plan: r.plan,
            files: Vec::new(),
            lines: Vec::new(),
            shape: Shape::PlanRefused,
        });
    }
    let first = files.first().map_or("", |f| f.name.as_str());
    let stem = strip_ifc(if first.is_empty() { "model.ifc" } else { first }).to_string();
    let Some(emit) = r.emit.filter(|_| !r.none) else {
        let lines = r.plan.lines.clone();
        return Ok(RunOut { ok: true, refused: None, none: true, plan: r.plan, files: Vec::new(), lines, shape: Shape::Done });
    };
    let out = emit(opts)?;
    let (out_files, lines) = match out {
        EmitOut::Files { files, lines } => (files.into_iter().map(|o| File { name: o.name, bytes: o.bytes }).collect(), lines),
        EmitOut::Bytes { bytes, lines } => {
            let name = if r.bytes_out { format!("{stem}-merged.ifc") } else { format!("{stem}-{id}.ifc") };
            (vec![File { name, bytes }], lines)
        }
    };
    let _ = r.multi_out;
    Ok(RunOut { ok: true, refused: None, none: false, plan: r.plan, files: out_files, lines, shape: Shape::Done })
}

/// A set: fix-ups in order, each with its inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub name: String,
    pub steps: Vec<(String, J)>,
}
/// What `runSet()` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct SetOut {
    pub ok: bool,
    pub refused: Option<J>,
    pub files: Vec<File>,
    pub lines: Vec<J>,
}
impl SetOut {
    pub fn to_j(&self) -> J {
        J::Obj(vec![
            ("ok".into(), J::Bool(self.ok)),
            ("refused".into(), self.refused.clone().unwrap_or(J::Null)),
            (
                "files".into(),
                J::Arr(
                    self.files.iter().map(|f| J::Obj(vec![("name".into(), jstr(&f.name)), ("size".into(), ju(f.bytes.len()))])).collect(),
                ),
            ),
            ("report".into(), J::Obj(vec![("lines".into(), J::Arr(self.lines.clone()))])),
        ])
    }
}

/// `runSet(set, files, opts)`: the steps in order; each step's output files feed the next.
pub fn run_set(set: &Set, files: &[File], opts: &Opts<'_>) -> Result<SetOut, FixError> {
    let mut cur: Vec<File> = files.to_vec();
    let mut lines: Vec<J> = Vec::new();
    let mut out_files: Vec<File> = files.to_vec();
    for (k, (id, inputs)) in set.steps.iter().enumerate() {
        let r = run(id, &cur, inputs, opts)?;
        lines.push(msg("fixup.set.step", vec![("n", ju(k.saturating_add(1))), ("id", jstr(id))]));
        if !r.ok {
            let mut o: Vec<(String, J)> = match &r.refused {
                Some(J::Obj(o)) => o.clone(),
                _ => Vec::new(),
            };
            for (key, v) in [("step", ju(k.saturating_add(1))), ("id", jstr(id))] {
                match o.iter_mut().find(|e| e.0 == key) {
                    Some(e) => e.1 = v,
                    None => o.push((key.to_string(), v)),
                }
            }
            return Ok(SetOut { ok: false, refused: Some(J::Obj(o)), files: Vec::new(), lines });
        }
        lines.extend(r.lines.iter().cloned());
        if !r.files.is_empty() {
            out_files = r.files.clone();
            cur = r.files;
        }
    }
    Ok(SetOut { ok: true, refused: None, files: out_files, lines })
}

/// `setToJson(set)`
pub fn set_to_json(set: &Set) -> String {
    J::Obj(vec![
        ("format".into(), jstr("cc-ifc-fixup-set")),
        ("version".into(), jn(1.0)),
        ("name".into(), jstr(&set.name)),
        (
            "steps".into(),
            J::Arr(set.steps.iter().map(|(id, inputs)| J::Obj(vec![("id".into(), jstr(id)), ("inputs".into(), inputs.clone())])).collect()),
        ),
    ])
    .stringify_pretty(2)
}
/// `parseSet(text)`: the saved set, or the error code `fixup.set.bad`.
pub fn parse_set(text: &str) -> Result<Set, &'static str> {
    const BAD: &str = "fixup.set.bad";
    let o = crate::js_json::parse(text).ok_or(BAD)?;
    if !matches!(o.get("format"), Some(J::Str(f)) if f == "cc-ifc-fixup-set") {
        return Err(BAD);
    }
    let Some(J::Arr(steps)) = o.get("steps") else { return Err(BAD) };
    let mut out = Vec::new();
    for s in steps {
        let Some(J::Str(id)) = s.get("id") else { return Err(BAD) };
        if find(id).is_none() {
            return Err(BAD);
        }
        let inputs = match s.get("inputs") {
            Some(v @ (J::Obj(_) | J::Arr(_))) => v.clone(),
            _ => J::Obj(Vec::new()),
        };
        out.push((id.clone(), inputs));
    }
    Ok(Set { name: j_or_empty(o.get("name")), steps: out })
}
