//! illustrate/manual.js (0.17.0) — the manual: a file of its own (`<name>.partcraft-manual.json`, format `partcraft-manual`, version 1)
//! that carries a copy of the product (every part's mesh, the product tree, part properties) and a link back to where it came from,
//! plus an ordered list of views. DOM-free.
//!
//! In memory a manual is two things: `m`, plain JSON data (a [`serde_json::Value`], everything but the meshes), and `meshes`, a map
//! pid → [`Mesh`]. Files are untrusted: [`read_manual`] checks every count, offset, number and string, caps sizes, and gives a
//! [`ManualError`] (with a `code`) for anything wrong.
//!
//! Differences from the JS, all deliberate:
//! * the readers other modules register (`registerReaders`: annotations, looks, tables, instructions, animation) are not module
//!   state here but the [`Readers`] value handed to [`read_manual_object`] / [`read_manual`] ([`Readers::none`] = none registered);
//! * `created` dates are read in ISO 8601 forms only (what `toISOString` writes, with `Z` or an offset; with no zone they are UTC);
//!   any other spelling the JS engine's legacy parser would accept reads as invalid here;
//! * an error the JS engine raises by accident (`TypeError` on a malformed argument) has the engine's wording only where it is
//!   reachable from a file (`readManual` wraps it as `illustrate.file.bad`), elsewhere it is the text "TypeError".
//! * the small vector helpers of m4.js that this module uses are here as private functions.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const FORMAT: &str = "partcraft-manual";
pub const VERSION: f64 = 1.0;
pub const EXT: &str = ".partcraft-manual.json";
pub const SOURCE_KINDS: [&str; 11] =
    ["partcraft-assembly", "partcraft-part", "step", "gltf", "obj", "stl", "3mf", "ifc", "modelcraft", "usd", "fbx"];

/// `LIMITS`.
pub mod limits {
    pub const BYTES: usize = 256 * 1024 * 1024;
    pub const PARTS: usize = 5000;
    pub const INSTANCES: usize = 20000;
    pub const GROUPS: usize = 5000;
    pub const DEPTH: usize = 32;
    pub const VIEWS: usize = 200;
    pub const EXPLODES: usize = 50;
    pub const STEPS: usize = 200;
    pub const STEP_INSTS: usize = 5000;
    pub const ANNOTATIONS: usize = 5000;
    pub const TRIS_PER_PART: usize = 4_000_000;
    pub const VERTS_PER_PART: usize = 6_000_000;
    pub const VERTS_TOTAL: usize = 30_000_000;
    pub const NAME: usize = 120;
    pub const TEXT: usize = 2000;
    pub const PROPS: usize = 40;
    pub const PROP_KEY: usize = 40;
    pub const PROP_VAL: usize = 200;
    pub const THUMB: usize = 96 * 1024;
    pub const ASSEMBLY: usize = 128 * 1024 * 1024;
    pub const HISTORY: usize = 100;
}

pub const IDENT: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `ManualError`: `code` is the short name of what was wrong (None for an error that is not a `ManualError`), `message` the text.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualError {
    pub code: Option<String>,
    pub message: String,
    /// The JS error's `name`: "ManualError", or "TypeError" / "Error" for the others.
    pub name: String,
}
impl ManualError {
    pub fn new(code: &str, message: String) -> ManualError {
        ManualError { code: Some(code.to_string()), message, name: "ManualError".to_string() }
    }
    /// An error that is not a `ManualError` (the engine's `TypeError`, or an `Error` a reader threw).
    pub fn other(message: &str) -> ManualError {
        ManualError { code: None, message: message.to_string(), name: "TypeError".to_string() }
    }
}
type R<T> = Result<T, ManualError>;

fn fail<T>(code: &str, key: &str) -> R<T> {
    Err(ManualError::new(code, t(&format!("illustrate.file.{key}"), &[])))
}

// ---------------------------------------------------------------------------------------------- small checks

fn is_obj(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)))
}
/// `String(s ?? '').replace(/[\u0000-\u001f\u007f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, max)`.
fn clean(v: Option<&Value>, max: usize) -> String {
    let s = js::str_of(v);
    let s: String = s.chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    let mut out = String::new();
    let mut ws = false;
    for c in s.chars() {
        if js::is_ws(c) {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(c);
            ws = false;
        }
    }
    js::slice16(js::trim(&out), max)
}
fn clean_s(s: &str, max: usize) -> String {
    clean(Some(&Value::String(s.to_string())), max)
}
/// `fin(v, lim)`.
fn fin(v: Option<&Value>, lim: f64) -> bool {
    matches!(v, Some(x) if x.is_number() || jv::nonfinite(x).is_some()) && jv::as_num(v).is_some_and(|x| x.is_finite() && x.abs() <= lim)
}
fn nums_of(v: Option<&Value>) -> Option<Vec<f64>> {
    jv::as_arr(v)
        .map(|a| a.iter().map(|x| if fin(Some(x), f64::INFINITY) { jv::as_num(Some(x)).unwrap_or(f64::NAN) } else { f64::NAN }).collect())
}
/// `vec3(v, lim)`.
fn vec3(v: Option<&Value>, lim: f64) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 3 && a.iter().all(|x| fin(Some(x), lim)))
}
/// `mat16(v)`: an array of 16 finite numbers within ±1e9.
pub fn mat16(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 16 && a.iter().all(|x| fin(Some(x), 1e9)))
}
fn ids_of(m: &Value, k: &str) -> HashSet<String> {
    jv::arr(m.get(k)).iter().filter_map(|x| x.get("id").and_then(Value::as_str).map(str::to_string)).collect()
}
/// `ownKeys(o)`: the keys, without `__proto__`, `constructor` and `prototype`.
fn own_keys(o: &Value) -> Vec<String> {
    o.as_object()
        .map(|m| m.keys().filter(|k| !matches!(k.as_str(), "__proto__" | "constructor" | "prototype")).cloned().collect())
        .unwrap_or_default()
}
fn id_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=64).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '/' | '-'))
}
fn own_id_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b.len() <= 10 && b[0].is_ascii_lowercase() && b[1..].iter().all(u8::is_ascii_digit)
}
fn hex_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}
fn sha_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}
fn thumb_ok(s: &str) -> bool {
    let Some(rest) =
        ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"].iter().find_map(|p| s.strip_prefix(p))
    else {
        return false;
    };
    let body = rest.trim_end_matches('=');
    rest.len() - body.len() <= 2 && !body.is_empty() && body.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
}

// ---------------------------------------------------------------------------------------------- vectors (m4.js)

type V3 = [f64; 3];
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn len3(a: &[f64]) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn norm(a: V3) -> V3 {
    let l = len3(&a);
    if l > 1e-300 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0; 3] }
}
fn apply(m: &[f64; 16], p: V3) -> V3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}
fn mat_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for i in 0..4 {
            r[c * 4 + i] = a[i] * b[c * 4] + a[4 + i] * b[c * 4 + 1] + a[8 + i] * b[c * 4 + 2] + a[12 + i] * b[c * 4 + 3];
        }
    }
    r
}
fn translation(o: V3) -> [f64; 16] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, o[0], o[1], o[2], 1.0]
}
/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box3 {
    pub min: V3,
    pub max: V3,
}
/// `boxOf(positions, m)`: the box of a position array under a matrix (None for no points).
pub fn box_of(positions: &[f32], m: &[f64; 16]) -> Option<Box3> {
    if positions.len() < 3 {
        return None;
    }
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in positions.chunks_exact(3) {
        let q = apply(m, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
        for k in 0..3 {
            if q[k] < min[k] {
                min[k] = q[k];
            }
            if q[k] > max[k] {
                max[k] = q[k];
            }
        }
    }
    Some(Box3 { min, max })
}
/// `unionBox(a, b)`.
pub fn union_box(a: Option<Box3>, b: Option<Box3>) -> Option<Box3> {
    match (a, b) {
        (None, b) => b,
        (a, None) => a,
        (Some(a), Some(b)) => {
            Some(Box3 { min: [0, 1, 2].map(|k| js::min(a.min[k], b.min[k])), max: [0, 1, 2].map(|k| js::max(a.max[k], b.max[k])) })
        }
    }
}
fn v3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    [0, 1, 2].map(|k| jv::as_num(a.get(k)).unwrap_or(f64::NAN))
}
fn m16(v: Option<&Value>) -> [f64; 16] {
    let a = jv::arr(v);
    let mut r = [f64::NAN; 16];
    for (k, x) in r.iter_mut().enumerate() {
        *x = jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    }
    r
}

// ---------------------------------------------------------------------------------------------- base64 meshes

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `b64encode(bytes)`.
pub fn b64encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < bytes.len() {
        let a = bytes[i];
        let b = bytes.get(i + 1).copied();
        let c = bytes.get(i + 2).copied();
        out.push(char::from(B64[usize::from(a >> 2)]));
        out.push(char::from(B64[usize::from(((a & 3) << 4) | (b.unwrap_or(0) >> 4))]));
        out.push(if i + 1 < bytes.len() {
            char::from(B64[usize::from(((b.unwrap_or(0) & 15) << 2) | (c.unwrap_or(0) >> 6))])
        } else {
            '='
        });
        out.push(if i + 2 < bytes.len() { char::from(B64[usize::from(c.unwrap_or(0) & 63)]) } else { '=' });
        i += 3;
    }
    out
}

/// `B64I[code]` for a UTF-16 unit: −1 not in the alphabet; a unit past 255 is "undefined" in the JS and counts as 0 bits, not as an error.
fn b64_val(u: u16) -> i32 {
    if u > 255 {
        return 0;
    }
    match u8::try_from(u).ok().and_then(|c| B64.iter().position(|x| *x == c)) {
        Some(p) => p as i32,
        None => -1,
    }
}

/// `b64decode(s)`: bytes from base64 (strict alphabet, padding checked); None when it is not base64.
pub fn b64decode(s: &str) -> Option<Vec<u8>> {
    let u: Vec<u16> = s.encode_utf16().collect();
    if u.len() % 4 != 0 {
        return None;
    }
    let eq = u16::from(b'=');
    let pad = if u.ends_with(&[eq, eq]) {
        2
    } else if u.ends_with(&[eq]) {
        1
    } else {
        0
    };
    let n = (u.len() / 4 * 3).checked_sub(pad)?;
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < u.len() {
        let a = b64_val(u[i]);
        let b = b64_val(u[i + 1]);
        let last = i + 4 == u.len();
        let c = if u[i + 2] == eq && last { 0 } else { b64_val(u[i + 2]) };
        let d = if u[i + 3] == eq && last { 0 } else { b64_val(u[i + 3]) };
        if a < 0 || b < 0 || c < 0 || d < 0 {
            return None;
        }
        let v = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | d as u32;
        for sh in [16, 8, 0] {
            if out.len() < n {
                out.push(((v >> sh) & 255) as u8);
            }
        }
        i += 4;
    }
    Some(out)
}

/// A mesh: positions (xyz) and triangle corner indices.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
}
/// `typedBytes(Float32Array)`: little-endian bytes.
pub fn typed_bytes_f32(a: &[f32]) -> Vec<u8> {
    a.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// `typedBytes(Uint32Array)`: little-endian bytes.
pub fn typed_bytes_u32(a: &[u32]) -> Vec<u8> {
    a.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// `encodeMesh(mesh)`: `{ v, t }`.
pub fn encode_mesh(mesh: &Mesh) -> Value {
    jv::obj(vec![("v", b64encode(&typed_bytes_f32(&mesh.positions)).into()), ("t", b64encode(&typed_bytes_u32(&mesh.indices)).into())])
}

/// `budget` of `decodeMesh`: the vertices read so far.
#[derive(Debug, Default)]
pub struct Budget {
    pub verts: usize,
}

/// `decodeMesh(raw, budget)`: a mesh from a file: every float finite and within ±1e7 mm, every index inside the vertices, whole triangles.
pub fn decode_mesh(raw: Option<&Value>, budget: &mut Budget) -> R<Mesh> {
    let (Some(v), Some(tt)) = (
        raw.filter(|r| is_obj(Some(r))).and_then(|r| r.get("v")).and_then(Value::as_str),
        raw.and_then(|r| r.get("t")).and_then(Value::as_str),
    ) else {
        return fail("bad_mesh", "bad_mesh");
    };
    let (Some(vb), Some(tb)) = (b64decode(v), b64decode(tt)) else { return fail("bad_mesh", "bad_mesh") };
    if vb.len() % 12 != 0 || tb.len() % 12 != 0 {
        return fail("bad_mesh", "bad_mesh");
    }
    let (nv, nt) = (vb.len() / 12, tb.len() / 12);
    if nv > limits::VERTS_PER_PART || nt > limits::TRIS_PER_PART {
        return fail("too_big", "too_big");
    }
    budget.verts += nv;
    if budget.verts > limits::VERTS_TOTAL {
        return fail("too_big", "too_big");
    }
    let positions: Vec<f32> = vb.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let indices: Vec<u32> = tb.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    if positions.iter().any(|p| !(f64::from(*p).abs() <= 1e7)) {
        return fail("bad_mesh", "bad_mesh");
    }
    if indices.iter().any(|i| *i as usize >= nv) {
        return fail("bad_mesh", "bad_mesh");
    }
    Ok(Mesh { positions, indices })
}

// ---------------------------------------------------------------------------------------------- dates

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m, d)
}
/// `Date.parse(s)` for the ISO 8601 forms (see the module doc): ms since the epoch.
pub fn parse_date(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let digits = |at: usize, n: usize| -> Option<i64> {
        let part = b.get(at..at + n)?;
        if part.iter().all(u8::is_ascii_digit) { std::str::from_utf8(part).ok()?.parse().ok() } else { None }
    };
    let (y, mut at) = match b.first()? {
        b'+' | b'-' => {
            let v = digits(1, 6)?;
            if b[0] == b'-' && v == 0 {
                return None;
            }
            (if b[0] == b'-' { -v } else { v }, 7)
        }
        _ => (digits(0, 4)?, 4),
    };
    let (mut mo, mut d) = (1, 1);
    if b.get(at) == Some(&b'-') {
        mo = digits(at + 1, 2)?;
        at += 3;
        if b.get(at) == Some(&b'-') {
            d = digits(at + 1, 2)?;
            at += 3;
        }
    }
    let (mut h, mut mi, mut sec, mut ms) = (0, 0, 0, 0);
    let mut off = 0;
    if at < b.len() {
        if b[at] != b'T' {
            return None;
        }
        h = digits(at + 1, 2)?;
        if b.get(at + 3) != Some(&b':') {
            return None;
        }
        mi = digits(at + 4, 2)?;
        at += 6;
        if b.get(at) == Some(&b':') {
            sec = digits(at + 1, 2)?;
            at += 3;
            if b.get(at) == Some(&b'.') {
                let f: Vec<u8> = b[at + 1..].iter().copied().take_while(u8::is_ascii_digit).collect();
                if f.is_empty() {
                    return None;
                }
                for k in 0..3 {
                    ms = ms * 10 + i64::from(f.get(k).map_or(0, |c| c - b'0'));
                }
                at += 1 + f.len();
            }
        }
        if at < b.len() {
            match b[at] {
                b'Z' if at + 1 == b.len() => {}
                sign @ (b'+' | b'-') if at + 6 == b.len() && b[at + 3] == b':' => {
                    let (oh, om) = (digits(at + 1, 2)?, digits(at + 4, 2)?);
                    if oh > 23 || om > 59 {
                        return None;
                    }
                    off = (oh * 60 + om) * if sign == b'-' { -1 } else { 1 };
                }
                _ => return None,
            }
        }
    }
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || mi > 59 || sec > 59 || h > 24 || (h == 24 && (mi != 0 || sec != 0 || ms != 0)) {
        return None;
    }
    let t = (((days_from_civil(y, mo, d) * 24 + h) * 60 + mi - off) * 60 + sec) * 1000 + ms;
    if t.abs() > 8_640_000_000_000_000 { None } else { Some(t as f64) }
}
/// `new Date(ms).toISOString()`.
pub fn iso_of(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return None;
    }
    let ms = ms as i64;
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let year = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{y:06}")
    };
    Some(format!("{year}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000))
}

// ---------------------------------------------------------------------------------------------- building a manual

/// The product and manual metadata `newManual` takes.
pub struct NewManual<'a> {
    /// `name` (default 'Manual').
    pub name: Option<&'a Value>,
    /// `source` (an object with kind, name, sha256 and maybe assembly).
    pub source: Option<&'a Value>,
    /// `parts`: pid → { name, number, description, material, density, props, mesh: { positions, indices } }.
    pub parts: Option<&'a Value>,
    pub instances: &'a [Value],
    pub groups: &'a [Value],
    pub explodes: &'a [Value],
    /// `created`: ms since the epoch, or an ISO string (what `new Date(created)` reads).
    pub created: &'a Value,
}

/// A manual under construction or read: `m` and the meshes.
pub struct Manual {
    pub m: Value,
    pub meshes: HashMap<String, Mesh>,
}

fn blank_manual(name: String, created: String, kind: &str, sname: String, sha: &str) -> Value {
    jv::obj(vec![
        ("format", FORMAT.into()),
        ("version", jv::num(VERSION)),
        ("name", name.into()),
        ("created", created.into()),
        ("seq", jv::num(1.0)),
        ("source", jv::obj(vec![("kind", kind.into()), ("name", sname.into()), ("sha256", sha.into())])),
        ("parts", jv::obj(vec![])),
        ("groups", Value::Array(vec![])),
        ("instances", Value::Array(vec![])),
        ("explodes", Value::Array(vec![])),
        ("balloons", jv::obj(vec![("next", jv::num(1.0)), ("items", jv::obj(vec![]))])),
        ("views", Value::Array(vec![])),
        ("annotations", Value::Array(vec![])),
        ("scene", Value::Null),
        ("instructions", Value::Null),
        ("anim", Value::Null),
        ("animIds", Value::Null),
    ])
}

/// `partRecord(p)`: the part record kept in the manual (name, number, description, material, density, props).
pub fn part_record(p: &Value) -> Value {
    let mut props = jv::obj(vec![]);
    if is_obj(p.get("props")) {
        let pp = p.get("props").cloned().unwrap_or(Value::Null);
        for k in own_keys(&pp).iter().take(limits::PROPS) {
            let key = clean_s(k, limits::PROP_KEY);
            if !key.is_empty() {
                jv::set(&mut props, &key, clean(pp.get(k), limits::PROP_VAL).into());
            }
        }
    }
    let density = if fin(p.get("density"), 25.0) && jv::n(p, "density") > 0.0 {
        p.get("density").cloned().unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    let name = clean(p.get("name"), limits::NAME);
    jv::obj(vec![
        ("name", (if name.is_empty() { "Part".to_string() } else { name }).into()),
        ("number", clean(p.get("number"), 40).into()),
        ("description", clean(p.get("description"), 200).into()),
        ("material", clean(p.get("material"), 60).into()),
        ("density", density),
        ("props", props),
    ])
}

/// `newManual({...})`: a new manual from a product.
pub fn new_manual(o: &NewManual) -> Result<Manual, String> {
    let created_ms = match o.created {
        Value::String(s) => parse_date(s).unwrap_or(f64::NAN),
        v => jv::as_num(Some(v)).unwrap_or(f64::NAN),
    };
    let created = iso_of(created_ms).ok_or_else(|| "Invalid time value".to_string())?;
    let empty = jv::obj(vec![]);
    let source = o.source.filter(|s| !s.is_null()).unwrap_or(&empty);
    let kind = source.get("kind").and_then(Value::as_str).filter(|k| SOURCE_KINDS.contains(k)).unwrap_or("partcraft-assembly");
    let sha = source.get("sha256").and_then(Value::as_str).filter(|s| sha_ok(s)).unwrap_or("");
    let name = match o.name {
        None => "Manual".to_string(),
        Some(v) => {
            let c = clean(Some(v), limits::NAME);
            if c.is_empty() { "Manual".to_string() } else { c }
        }
    };
    let mut m = blank_manual(name, created, kind, clean(source.get("name"), limits::NAME), sha);
    if is_obj(source.get("assembly")) {
        if let Some(src) = m.get_mut("source") {
            jv::set(src, "assembly", source.get("assembly").cloned().unwrap_or(Value::Null));
        }
    }
    let mut meshes = HashMap::new();
    if let Some(Value::Object(parts)) = o.parts {
        for (pid, p) in parts {
            if let Some(mp) = m.get_mut("parts") {
                jv::set(mp, pid, part_record(p));
            }
            let mesh = p.get("mesh").ok_or("Cannot read properties of undefined (reading 'positions')")?;
            let positions: Vec<f32> =
                jv::arr(mesh.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN) as f32).collect();
            let indices: Vec<u32> = jv::arr(mesh.get("indices")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as u32).collect();
            meshes.insert(pid.clone(), Mesh { positions, indices });
        }
    }
    let groups: Vec<Value> = o
        .groups
        .iter()
        .map(|g| {
            jv::obj(vec![
                ("id", g.get("id").cloned().unwrap_or(Value::Null)),
                ("name", clean(g.get("name"), limits::NAME).into()),
                ("parent", g.get("parent").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
            ])
        })
        .collect();
    let instances: Vec<Value> = o
        .instances
        .iter()
        .map(|i| {
            let nm = clean(i.get("name"), limits::NAME);
            let fallback = i
                .get("part")
                .and_then(Value::as_str)
                .and_then(|p| m.get("parts").and_then(|ps| ps.get(p)))
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let name = if !nm.is_empty() { nm } else { fallback.unwrap_or_else(|| js::str_of(i.get("id"))) };
            let matrix = if jv::truthy(i.get("matrix")) { i.get("matrix").cloned().unwrap_or(Value::Null) } else { jv::nums(&IDENT) };
            jv::obj(vec![
                ("id", i.get("id").cloned().unwrap_or(Value::Null)),
                ("part", i.get("part").cloned().unwrap_or(Value::Null)),
                ("name", name.into()),
                ("group", i.get("group").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
                ("matrix", matrix),
            ])
        })
        .collect();
    let mut explodes = Vec::new();
    for e in o.explodes {
        let steps = e.get("steps").and_then(Value::as_array).ok_or("TypeError")?;
        let steps: Vec<Value> = steps
            .iter()
            .map(|s| {
                jv::obj(vec![
                    ("insts", s.get("insts").cloned().unwrap_or(Value::Null)),
                    ("dir", jv::pt3(norm(v3(s.get("dir"))))),
                    ("dist", s.get("dist").cloned().unwrap_or(Value::Null)),
                ])
            })
            .collect();
        explodes.push(jv::obj(vec![
            ("id", e.get("id").cloned().unwrap_or(Value::Null)),
            ("name", clean(e.get("name"), limits::NAME).into()),
            ("steps", Value::Array(steps)),
        ]));
    }
    jv::set(&mut m, "groups", Value::Array(groups));
    jv::set(&mut m, "instances", Value::Array(instances));
    jv::set(&mut m, "explodes", Value::Array(explodes));
    Ok(Manual { m, meshes })
}

/// `toJSON(m, meshes)`: the file text: `m` plus each part's mesh (base64).
pub fn to_json(m: &Value, meshes: &HashMap<String, Mesh>) -> Result<String, String> {
    let mut parts = jv::obj(vec![]);
    if let Some(Value::Object(ps)) = m.get("parts") {
        for (pid, p) in ps {
            let mesh = meshes.get(pid).ok_or("Cannot read properties of undefined (reading 'positions')")?;
            let mut rec = p.clone();
            jv::set(&mut rec, "mesh", encode_mesh(mesh));
            jv::set(&mut parts, pid, rec);
        }
    }
    let mut out = m.clone();
    jv::set(&mut out, "format", FORMAT.into());
    jv::set(&mut out, "version", jv::num(VERSION));
    jv::set(&mut out, "parts", parts);
    Ok(jv::stringify(&out))
}

// ---------------------------------------------------------------------------------------------- reading a file

/// `AnnotationReader` context: what `annotate.js` gets when it reads an annotation.
pub struct AnnCtx<'a> {
    pub take_id: &'a mut dyn FnMut(&Value) -> R<String>,
    pub inst_ids: &'a HashSet<String>,
    pub view_ids: &'a HashSet<String>,
    pub parts: &'a Value,
}
/// The readers other modules register (`registerReaders`); an unset one makes a file that needs it refused.
#[derive(Default)]
pub struct Readers<'a> {
    pub annotation: Option<&'a dyn Fn(&Value, &mut AnnCtx) -> R<Value>>,
    pub look: Option<&'a dyn Fn(&Value, &HashSet<String>) -> R<Value>>,
    pub table: Option<&'a dyn Fn(&Value) -> R<Value>>,
    pub instructions: Option<&'a dyn Fn(&Value, &HashSet<String>) -> R<Value>>,
    /// `animReader(raw, { instIds })` → the members `Object.assign` puts into `m`.
    pub anim: Option<&'a dyn Fn(&Value, &HashSet<String>) -> R<Vec<(String, Value)>>>,
}
impl<'a> Readers<'a> {
    /// No reader registered.
    pub fn none() -> Readers<'a> {
        Readers::default()
    }
}

/// What `readManual` takes: text, or bytes (a `Uint8Array` / `ArrayBuffer`).
pub enum Input<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// `readManual(input)`: text or bytes → `{ m, meshes }`. Any failure is a `ManualError` with a code.
pub fn read_manual(input: &Input, rd: &Readers) -> R<Manual> {
    let text: String = match input {
        Input::Bytes(b) => {
            if b.len() > limits::BYTES {
                return fail("too_big", "too_big");
            }
            match std::str::from_utf8(b) {
                Ok(s) => s.to_string(),
                Err(_) => return fail("not_json", "not_json"),
            }
        }
        Input::Text(s) => (*s).to_string(),
    };
    if js::len16(&text) > limits::BYTES {
        return fail("too_big", "too_big");
    }
    // a TextDecoder keeps a leading byte-order mark (it is stripped below, as the JS does)
    let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Some(raw) = jv::parse(body) else { return fail("not_json", "not_json") };
    match read_manual_object(&raw, rd) {
        Ok(m) => Ok(m),
        Err(e) if e.code.is_some() => Err(e),
        Err(e) => Err(ManualError::new("bad", t("illustrate.file.bad", &[("what", F::S(js::slice16(&e.message, 120)))]))),
    }
}

struct Own {
    ids: HashSet<String>,
    seq_max: f64,
}
impl Own {
    fn take(&mut self, id: &Value) -> R<String> {
        match id.as_str() {
            Some(s) if own_id_ok(s) && !self.ids.contains(s) => {
                self.ids.insert(s.to_string());
                self.seq_max = js::max(self.seq_max, js::str_num(&s[1..]));
                Ok(s.to_string())
            }
            _ => fail("bad_view", "bad_view"),
        }
    }
}

/// JS `Number(v)` for a JSON value.
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => js::str_num(s),
        Value::Number(_) => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

fn is_int(v: Option<&Value>) -> Option<f64> {
    jv::int(v)
}

/// `readManualObject(raw)`: the checked content of a parsed file.
pub fn read_manual_object(raw: &Value, rd: &Readers) -> R<Manual> {
    if !is_obj(Some(raw)) || jv::s(raw, "format") != FORMAT {
        return fail("not_manual", "not_manual");
    }
    let Some(version) = is_int(raw.get("version")).filter(|v| *v >= 1.0) else { return fail("not_manual", "not_manual") };
    if version > VERSION {
        return Err(ManualError::new("too_new", t("illustrate.file.too_new", &[("v", F::from(version))])));
    }
    let name = clean(raw.get("name"), limits::NAME);
    let created = raw
        .get("created")
        .and_then(Value::as_str)
        .and_then(parse_date)
        .and_then(iso_of)
        .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_string());
    let seq = is_int(raw.get("seq")).filter(|s| *s > 0.0 && *s < 1e9).unwrap_or(1.0);
    let mut m = blank_manual(if name.is_empty() { "Manual".into() } else { name }, created, "partcraft-assembly", String::new(), "");
    jv::set(&mut m, "seq", jv::num(seq));
    // source
    if is_obj(raw.get("source")) {
        let s = raw.get("source").cloned().unwrap_or(Value::Null);
        let kind = match s.get("kind").and_then(Value::as_str).filter(|k| SOURCE_KINDS.contains(k)) {
            Some(k) => k.to_string(),
            None => return fail("bad_source", "bad_source"),
        };
        let mut src = jv::obj(vec![
            ("kind", kind.into()),
            ("name", clean(s.get("name"), limits::NAME).into()),
            ("sha256", s.get("sha256").and_then(Value::as_str).filter(|x| sha_ok(x)).unwrap_or("").into()),
        ]);
        if let Some(a) = s.get("assembly") {
            if !is_obj(Some(a)) {
                return fail("bad_source", "bad_source");
            }
            jv::set(&mut src, "assembly", a.clone());
        }
        jv::set(&mut m, "source", src);
    }
    // parts and meshes
    if !is_obj(raw.get("parts")) {
        return fail("bad_parts", "bad_parts");
    }
    let rparts = raw.get("parts").cloned().unwrap_or(Value::Null);
    let pids = own_keys(&rparts);
    if pids.is_empty() {
        return fail("no_parts", "no_parts");
    }
    if pids.len() > limits::PARTS {
        return fail("too_big", "too_big");
    }
    let mut meshes = HashMap::new();
    let mut budget = Budget::default();
    for pid in &pids {
        if !id_ok(pid) {
            return fail("bad_parts", "bad_parts");
        }
        let p = rparts.get(pid);
        if !is_obj(p) {
            return fail("bad_parts", "bad_parts");
        }
        let p = p.unwrap_or(&Value::Null);
        if !jv::nullish(p.get("density")) && !(fin(p.get("density"), 25.0) && jv::n(p, "density") > 0.0) {
            return fail("bad_parts", "bad_parts");
        }
        if p.get("props").is_some() && !is_obj(p.get("props")) {
            return fail("bad_parts", "bad_parts");
        }
        if let Some(mp) = m.get_mut("parts") {
            jv::set(mp, pid, part_record(p));
        }
        meshes.insert(pid.clone(), decode_mesh(p.get("mesh"), &mut budget)?);
    }
    // groups (a tree: parents exist and no loops, at most DEPTH deep)
    if let Some(g) = raw.get("groups") {
        let Some(gs) = g.as_array().filter(|a| a.len() <= limits::GROUPS) else { return fail("bad_tree", "bad_tree") };
        let mut ids: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for g in gs {
            let id = g.get("id").and_then(Value::as_str);
            let ok = is_obj(Some(g)) && id.is_some_and(|i| id_ok(i) && !ids.contains(i));
            let Some(id) = id.filter(|_| ok) else { return fail("bad_tree", "bad_tree") };
            ids.insert(id.to_string());
            let nm = clean(g.get("name"), limits::NAME);
            out.push(jv::obj(vec![
                ("id", id.into()),
                ("name", (if nm.is_empty() { id.to_string() } else { nm }).into()),
                ("parent", g.get("parent").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
            ]));
        }
        let by_id: HashMap<String, usize> = out.iter().enumerate().map(|(i, g)| (jv::s(g, "id").to_string(), i)).collect();
        for g in &out {
            let parent = g.get("parent").filter(|p| !p.is_null());
            if let Some(p) = parent {
                if !p.as_str().is_some_and(|s| by_id.contains_key(s)) {
                    return fail("bad_tree", "bad_tree");
                }
            }
            let (mut at, mut depth) = (Some(g), 0usize);
            while let Some(cur) = at {
                let Some(p) = cur.get("parent").filter(|p| !p.is_null()) else { break };
                at = p.as_str().and_then(|s| by_id.get(s)).map(|i| &out[*i]);
                depth += 1;
                if depth > limits::DEPTH || at.is_some_and(|a| std::ptr::eq(a, g)) {
                    return fail("bad_tree", "bad_tree");
                }
                if at.is_none() {
                    return Err(ManualError::other("Cannot read properties of undefined (reading 'parent')"));
                }
            }
        }
        jv::set(&mut m, "groups", Value::Array(out));
    }
    let group_ids = ids_of(&m, "groups");
    // instances
    let Some(insts) = raw.get("instances").and_then(Value::as_array).filter(|a| !a.is_empty()) else { return fail("no_parts", "no_parts") };
    if insts.len() > limits::INSTANCES {
        return fail("too_big", "too_big");
    }
    let mut inst_ids: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for i in insts {
        let id = i.get("id").and_then(Value::as_str).filter(|s| id_ok(s) && !inst_ids.contains(*s));
        let Some(id) = id.filter(|_| is_obj(Some(i))) else { return fail("bad_instance", "bad_instance") };
        let Some(part) = i.get("part").and_then(Value::as_str).filter(|p| m.get("parts").and_then(|ps| ps.get(*p)).is_some()) else {
            return fail("bad_instance", "bad_instance");
        };
        if !mat16(i.get("matrix")) {
            return fail("bad_instance", "bad_instance");
        }
        let group = i.get("group").filter(|g| !g.is_null()).cloned().unwrap_or(Value::Null);
        if !group.is_null() && !group.as_str().is_some_and(|g| group_ids.contains(g)) {
            return fail("bad_instance", "bad_instance");
        }
        inst_ids.insert(id.to_string());
        let nm = clean(i.get("name"), limits::NAME);
        let name =
            if nm.is_empty() { jv::s(m.get("parts").and_then(|ps| ps.get(part)).unwrap_or(&Value::Null), "name").to_string() } else { nm };
        out.push(jv::obj(vec![
            ("id", id.into()),
            ("part", part.into()),
            ("name", name.into()),
            ("group", group),
            ("matrix", i.get("matrix").cloned().unwrap_or(Value::Null)),
        ]));
    }
    jv::set(&mut m, "instances", Value::Array(out));
    // the source's exploded views
    if let Some(ex) = raw.get("explodes") {
        let Some(exs) = ex.as_array().filter(|a| a.len() <= limits::EXPLODES) else { return fail("bad_explode", "bad_explode") };
        let mut ids: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for e in exs {
            let id = e.get("id").and_then(Value::as_str).filter(|s| id_ok(s) && !ids.contains(*s));
            let steps = e.get("steps").and_then(Value::as_array).filter(|a| a.len() <= limits::STEPS);
            let (true, Some(id), Some(steps)) = (is_obj(Some(e)), id, steps) else { return fail("bad_explode", "bad_explode") };
            ids.insert(id.to_string());
            let mut st = Vec::new();
            for s in steps {
                let insts = s
                    .get("insts")
                    .and_then(Value::as_array)
                    .filter(|a| a.len() <= limits::STEP_INSTS && a.iter().all(|x| x.as_str().is_some_and(|x| inst_ids.contains(x))));
                let (true, Some(insts)) = (is_obj(Some(s)), insts) else { return fail("bad_explode", "bad_explode") };
                if !vec3(s.get("dir"), 1e9) || len3(&v3(s.get("dir"))) < 1e-9 || !fin(s.get("dist"), 1e7) {
                    return fail("bad_explode", "bad_explode");
                }
                let mut seen: Vec<&Value> = Vec::new();
                for x in insts {
                    if !seen.contains(&x) {
                        seen.push(x);
                    }
                }
                st.push(jv::obj(vec![
                    ("insts", Value::Array(seen.into_iter().cloned().collect())),
                    ("dir", jv::pt3(norm(v3(s.get("dir"))))),
                    ("dist", s.get("dist").cloned().unwrap_or(Value::Null)),
                ]));
            }
            let nm = clean(e.get("name"), limits::NAME);
            out.push(jv::obj(vec![
                ("id", id.into()),
                ("name", (if nm.is_empty() { id.to_string() } else { nm }).into()),
                ("steps", Value::Array(st)),
            ]));
        }
        jv::set(&mut m, "explodes", Value::Array(out));
    }
    // balloons
    if let Some(b) = raw.get("balloons") {
        let next = is_int(b.get("next")).filter(|n| *n >= 1.0 && *n <= 1e6);
        let (true, Some(next), true) = (is_obj(Some(b)), next, is_obj(b.get("items"))) else { return fail("bad_balloons", "bad_balloons") };
        let items = b.get("items").cloned().unwrap_or(Value::Null);
        let mut used: HashSet<u64> = HashSet::new();
        let mut kept = jv::obj(vec![]);
        for pid in own_keys(&items) {
            let n = is_int(items.get(&pid)).filter(|n| *n >= 1.0 && *n < next && !used.contains(&(*n as u64)));
            let Some(n) = n.filter(|_| m.get("parts").and_then(|ps| ps.get(&pid)).is_some()) else {
                return fail("bad_balloons", "bad_balloons");
            };
            used.insert(n as u64);
            jv::set(&mut kept, &pid, jv::num(n));
        }
        jv::set(&mut m, "balloons", jv::obj(vec![("next", jv::num(next)), ("items", kept)]));
    }
    // views
    let mut own = Own { ids: HashSet::new(), seq_max: 0.0 };
    let explode_ids = ids_of(&m, "explodes");
    if let Some(vs) = raw.get("views") {
        let Some(vs) = vs.as_array().filter(|a| a.len() <= limits::VIEWS) else { return fail("bad_view", "bad_view") };
        let mut out = Vec::new();
        for v in vs {
            out.push(read_view(v, &mut |id| own.take(id), &inst_ids, &explode_ids, rd)?);
        }
        jv::set(&mut m, "views", Value::Array(out));
    }
    // annotations are read by annotate.js once that module registers its reader; until then a file with some is refused
    if let Some(an) = raw.get("annotations") {
        let Some(an) = an.as_array().filter(|a| a.len() <= limits::ANNOTATIONS) else { return fail("bad_annotation", "bad_annotation") };
        let view_ids = ids_of(&m, "views");
        let mut ids = Own { ids: HashSet::new(), seq_max: 0.0 };
        let mut out = Vec::new();
        for a in an {
            let Some(reader) = rd.annotation else { return fail("bad_annotation", "bad_annotation") };
            let parts = m.get("parts").cloned().unwrap_or(Value::Null);
            let mut take = |id: &Value| -> R<String> {
                let r = ids.take(id);
                if let Ok(s) = &r {
                    own.seq_max = js::max(own.seq_max, js::str_num(&s[1..]));
                }
                r
            };
            let mut ctx = AnnCtx { take_id: &mut take, inst_ids: &inst_ids, view_ids: &view_ids, parts: &parts };
            out.push(reader(a, &mut ctx)?);
        }
        jv::set(&mut m, "annotations", Value::Array(out));
    }
    // every annotation a view shows must exist
    let ann_ids = ids_of(&m, "annotations");
    for v in jv::arr(m.get("views")) {
        if !jv::arr(v.get("annots")).iter().all(|x| x.as_str().is_some_and(|s| ann_ids.contains(s))) {
            return fail("bad_view", "bad_view");
        }
    }
    // the scene being worked on (a view without a name: where the manual was left)
    if let Some(sc) = raw.get("scene").filter(|s| !s.is_null()) {
        if !is_obj(Some(sc)) {
            return fail("bad_view", "bad_view");
        }
        let mut with = sc.clone();
        jv::set(&mut with, "id", "x0".into());
        jv::set(&mut with, "name", "".into());
        jv::set(&mut with, "thumb", "".into());
        let mut view = read_view(&with, &mut |id| Ok(js::str_of(Some(id))), &inst_ids, &explode_ids, rd)?;
        for k in ["id", "name", "thumb"] {
            jv::del(&mut view, k);
        }
        if !jv::arr(view.get("annots")).iter().all(|x| x.as_str().is_some_and(|s| ann_ids.contains(s))) {
            return fail("bad_view", "bad_view");
        }
        jv::set(&mut m, "scene", view);
    }
    // the instructions document (instructions.js, TP.8)
    if let Some(ins) = raw.get("instructions").filter(|s| !s.is_null()) {
        let Some(reader) = rd.instructions else { return fail("bad_instructions", "bad_instructions") };
        let view_ids = ids_of(&m, "views");
        match reader(ins, &view_ids) {
            Ok(v) => jv::set(&mut m, "instructions", v),
            Err(e) if e.code.is_some() => return Err(e),
            Err(_) => return fail("bad_instructions", "bad_instructions"),
        }
    }
    // the animation (timeline.js, TP.6)
    if raw.get("anim").is_some_and(|x| !x.is_null()) || raw.get("animIds").is_some_and(|x| !x.is_null()) {
        let Some(reader) = rd.anim else { return fail("bad_anim", "bad_anim") };
        match reader(raw, &inst_ids) {
            Ok(members) => {
                for (k, v) in members {
                    jv::set(&mut m, &k, v);
                }
            }
            Err(e) if e.code.is_some() => return Err(e),
            Err(_) => return fail("bad_anim", "bad_anim"),
        }
    }
    let seq = js::max(jv::n(&m, "seq"), own.seq_max + 1.0);
    jv::set(&mut m, "seq", jv::num(seq));
    Ok(Manual { m, meshes })
}

/// `CAMERA_TYPES`.
pub const CAMERA_TYPES: [&str; 2] = ["ortho", "persp"];

/// `readCamera(c)`: a checked camera `{ type, pos, target, up (unit), height, fov }`.
pub fn read_camera(c: Option<&Value>) -> R<Value> {
    let Some(c) = c.filter(|c| is_obj(Some(c))) else { return fail("bad_view", "bad_view") };
    let ty = c.get("type").and_then(Value::as_str).filter(|t| CAMERA_TYPES.contains(t));
    if ty.is_none() || !vec3(c.get("pos"), 1e8) || !vec3(c.get("target"), 1e8) || !vec3(c.get("up"), 1e9) {
        return fail("bad_view", "bad_view");
    }
    let (pos, target, up) = (v3(c.get("pos")), v3(c.get("target")), v3(c.get("up")));
    if len3(&up) < 1e-9 || len3(&[pos[0] - target[0], pos[1] - target[1], pos[2] - target[2]]) < 1e-9 {
        return fail("bad_view", "bad_view");
    }
    let height = if fin(c.get("height"), 1e8) && jv::n(c, "height") > 0.0 { jv::n(c, "height") } else { 100.0 };
    let fov = if fin(c.get("fov"), 180.0) && jv::n(c, "fov") >= 1.0 && jv::n(c, "fov") <= 170.0 { jv::n(c, "fov") } else { 35.0 };
    Ok(jv::obj(vec![
        ("type", ty.unwrap_or("ortho").into()),
        ("pos", jv::pt3(pos)),
        ("target", jv::pt3(target)),
        ("up", jv::pt3(norm(up))),
        ("height", jv::num(height)),
        ("fov", jv::num(fov)),
    ]))
}

fn read_view(
    v: &Value,
    take_id: &mut dyn FnMut(&Value) -> R<String>,
    inst_ids: &HashSet<String>,
    explode_ids: &HashSet<String>,
    rd: &Readers,
) -> R<Value> {
    if !is_obj(Some(v)) {
        return fail("bad_view", "bad_view");
    }
    let id = take_id(v.get("id").unwrap_or(&Value::Null))?;
    let nm = clean(v.get("name"), limits::NAME);
    let mut view = jv::obj(vec![
        ("id", id.as_str().into()),
        ("name", (if nm.is_empty() { js::str_of(v.get("id")) } else { nm }).into()),
        ("camera", read_camera(v.get("camera"))?),
        ("explode", Value::Null),
        ("moves", jv::obj(vec![])),
        ("insts", jv::obj(vec![])),
        ("look", Value::Null),
        ("table", Value::Null),
        ("annots", Value::Array(vec![])),
        ("thumb", "".into()),
    ]);
    if let Some(a) = v.get("annots") {
        let ok = a.as_array().is_some_and(|a| a.len() <= limits::ANNOTATIONS && a.iter().all(|x| x.as_str().is_some_and(own_id_ok)));
        if !ok {
            return fail("bad_view", "bad_view");
        }
        let mut seen: Vec<&Value> = Vec::new();
        for x in jv::arr(Some(a)) {
            if !seen.contains(&x) {
                seen.push(x);
            }
        }
        jv::set(&mut view, "annots", Value::Array(seen.into_iter().cloned().collect()));
    }
    if let Some(e) = v.get("explode").filter(|e| !e.is_null()) {
        let ok = is_obj(Some(e))
            && e.get("ref").and_then(Value::as_str).is_some_and(|r| explode_ids.contains(r))
            && fin(e.get("t"), 1.0)
            && jv::n(e, "t") >= 0.0;
        if !ok {
            return fail("bad_view", "bad_view");
        }
        jv::set(
            &mut view,
            "explode",
            jv::obj(vec![("ref", e.get("ref").cloned().unwrap_or(Value::Null)), ("t", e.get("t").cloned().unwrap_or(Value::Null))]),
        );
    }
    if let Some(mv) = v.get("moves") {
        if !is_obj(Some(mv)) {
            return fail("bad_view", "bad_view");
        }
        let mut out = jv::obj(vec![]);
        for id in own_keys(mv) {
            if !inst_ids.contains(&id) || !vec3(mv.get(&id), 1e7) {
                return fail("bad_view", "bad_view");
            }
            jv::set(&mut out, &id, mv.get(&id).cloned().unwrap_or(Value::Null));
        }
        jv::set(&mut view, "moves", out);
    }
    if let Some(ins) = v.get("insts") {
        if !is_obj(Some(ins)) {
            return fail("bad_view", "bad_view");
        }
        let mut out = jv::obj(vec![]);
        for id in own_keys(ins) {
            let s = ins.get(&id);
            if !inst_ids.contains(&id) || !is_obj(s) {
                return fail("bad_view", "bad_view");
            }
            let s = s.unwrap_or(&Value::Null);
            let mut st = jv::obj(vec![]);
            if jv::is_true(s.get("hide")) {
                jv::set(&mut st, "hide", true.into());
            }
            if jv::is_true(s.get("ghost")) {
                jv::set(&mut st, "ghost", true.into());
            }
            if let Some(op) = s.get("opacity") {
                if !fin(Some(op), 1.0) || jv::as_num(Some(op)).unwrap_or(f64::NAN) < 0.0 {
                    return fail("bad_view", "bad_view");
                }
                if jv::as_num(Some(op)).unwrap_or(f64::NAN) < 1.0 {
                    jv::set(&mut st, "opacity", op.clone());
                }
            }
            if let Some(c) = s.get("color").filter(|c| !c.is_null()) {
                if !c.as_str().is_some_and(hex_ok) {
                    return fail("bad_view", "bad_view");
                }
                jv::set(&mut st, "color", c.clone());
            }
            if st.as_object().is_some_and(|o| !o.is_empty()) {
                jv::set(&mut out, &id, st);
            }
        }
        jv::set(&mut view, "insts", out);
    }
    if let Some(l) = v.get("look").filter(|l| !l.is_null()) {
        let Some(reader) = rd.look else { return fail("bad_view", "bad_view") };
        jv::set(&mut view, "look", reader(l, inst_ids)?);
    }
    if let Some(tb) = v.get("table").filter(|l| !l.is_null()) {
        let Some(reader) = rd.table else { return fail("bad_view", "bad_view") };
        match reader(tb) {
            Ok(x) => jv::set(&mut view, "table", x),
            Err(_) => return fail("bad_view", "bad_view"),
        }
    }
    if let Some(th) = v.get("thumb") {
        if th.as_str() != Some("") {
            let ok = th.as_str().is_some_and(|s| js::len16(s) <= limits::THUMB && thumb_ok(s));
            if !ok {
                return fail("bad_view", "bad_view");
            }
            jv::set(&mut view, "thumb", th.clone());
        }
    }
    Ok(view)
}

// ---------------------------------------------------------------------------------------------- the scene of a view

/// `explodeOffsets(ex, t)`: offsets of an exploded view at t (the steps play one after another, each moving dir · dist).
pub fn explode_offsets(ex: Option<&Value>, tt: f64) -> HashMap<String, V3> {
    let mut out: HashMap<String, V3> = HashMap::new();
    let Some(ex) = ex.filter(|e| !e.is_null()) else { return out };
    let steps = jv::arr(ex.get("steps"));
    let n = steps.len() as f64;
    for (k, s) in steps.iter().enumerate() {
        let p = js::max(0.0, js::min(1.0, tt * n - k as f64));
        if p == 0.0 || p.is_nan() {
            continue;
        }
        let (dir, dist) = (v3(s.get("dir")), jv::n(s, "dist"));
        for id in jv::arr(s.get("insts")) {
            let id = js::str_of(Some(id));
            let cur = out.get(&id).copied().unwrap_or([0.0; 3]);
            out.insert(id, add(cur, mul(dir, dist * p)));
        }
    }
    out
}

/// `worldOf(m, view)`: where each instance is drawn in a view: translation(explode offset + the view's own move) · placement.
pub fn world_of(m: &Value, view: Option<&Value>) -> HashMap<String, [f64; 16]> {
    let view = view.filter(|v| !v.is_null());
    let ex = view
        .and_then(|v| v.get("explode"))
        .filter(|e| !e.is_null())
        .and_then(|e| jv::arr(m.get("explodes")).iter().find(|x| x.get("id") == e.get("ref")));
    let tt = view
        .and_then(|v| v.get("explode"))
        .filter(|e| !e.is_null())
        .map_or(0.0, |e| e.get("t").and_then(|t| jv::as_num(Some(t))).unwrap_or(0.0));
    let offs = explode_offsets(ex, tt);
    let mut out = HashMap::new();
    for i in jv::arr(m.get("instances")) {
        let id = jv::s(i, "id");
        let mut o = offs.get(id).copied();
        let mv = view.and_then(|v| v.get("moves")).and_then(|mv| mv.get(id)).filter(|x| jv::truthy(Some(x)));
        if let Some(mv) = mv {
            let mv = v3(Some(mv));
            o = Some(o.map_or(mv, |o| add(o, mv)));
        }
        let place = m16(i.get("matrix"));
        out.insert(id.to_string(), o.map_or(place, |o| mat_mul(&translation(o), &place)));
    }
    out
}

/// `instState(view, id)`: an instance's look in a view: `{ hide, ghost, opacity, color }`.
pub fn inst_state(view: Option<&Value>, id: &str) -> Value {
    let mut s = jv::obj(vec![("hide", false.into()), ("ghost", false.into()), ("opacity", jv::num(1.0)), ("color", Value::Null)]);
    if let Some(Value::Object(o)) = view.and_then(|v| v.get("insts")).and_then(|i| i.get(id)) {
        for (k, v) in o {
            jv::set(&mut s, k, v.clone());
        }
    }
    s
}

/// `shownInstances(m, view)`: instances drawn in a view (not hidden), in the product's order.
pub fn shown_instances(m: &Value, view: Option<&Value>) -> Vec<Value> {
    jv::arr(m.get("instances"))
        .iter()
        .filter(|i| !jv::truthy(view.and_then(|v| v.get("insts")).and_then(|x| x.get(jv::s(i, "id"))).and_then(|s| s.get("hide"))))
        .cloned()
        .collect()
}

/// `sceneBox(m, meshes, view, ids)`: box of the shown instances (world mm), or None.
pub fn scene_box(m: &Value, meshes: &HashMap<String, Mesh>, view: Option<&Value>, ids: Option<&[String]>) -> Option<Box3> {
    let world = world_of(m, view);
    let mut b = None;
    for i in shown_instances(m, view) {
        let id = jv::s(&i, "id");
        if ids.is_none_or(|l| l.iter().any(|x| x == id)) {
            let bx = meshes.get(jv::s(&i, "part")).and_then(|ms| world.get(id).and_then(|w| box_of(&ms.positions, w)));
            b = union_box(b, bx);
        }
    }
    b
}

/// `sameParts(m, ids)`: every instance of the parts the given instances are (select-same-part).
pub fn same_parts(m: &Value, ids: &[String]) -> Vec<String> {
    let insts = jv::arr(m.get("instances"));
    let parts: HashSet<&str> = insts.iter().filter(|i| ids.iter().any(|x| x == jv::s(i, "id"))).map(|i| jv::s(i, "part")).collect();
    insts.iter().filter(|i| parts.contains(jv::s(i, "part"))).map(|i| jv::s(i, "id").to_string()).collect()
}

/// `instancesIn(m, groupId)`: instances under a group, its sub-groups included.
pub fn instances_in(m: &Value, group_id: &str) -> Vec<String> {
    let mut kids: HashMap<String, Vec<String>> = HashMap::new();
    for g in jv::arr(m.get("groups")) {
        if let Some(p) = g.get("parent").and_then(Value::as_str).filter(|p| !p.is_empty()) {
            kids.entry(p.to_string()).or_default().push(jv::s(g, "id").to_string());
        }
    }
    let mut all: HashSet<String> = HashSet::new();
    fn walk(id: &str, kids: &HashMap<String, Vec<String>>, all: &mut HashSet<String>) {
        if !all.insert(id.to_string()) {
            return;
        }
        for k in kids.get(id).map_or(&[][..], Vec::as_slice) {
            walk(k, kids, all);
        }
    }
    walk(group_id, &kids, &mut all);
    jv::arr(m.get("instances"))
        .iter()
        .filter(|i| i.get("group").and_then(Value::as_str).is_some_and(|g| !g.is_empty() && all.contains(g)))
        .map(|i| jv::s(i, "id").to_string())
        .collect()
}

/// `treeRows(m)`: the product tree for a panel: `{ kind: 'group'|'inst', id, name, depth, part? }` in tree order.
pub fn tree_rows(m: &Value) -> Vec<Value> {
    let mut kids: HashMap<Option<String>, Vec<(bool, Value)>> = HashMap::new();
    kids.insert(None, vec![]);
    for g in jv::arr(m.get("groups")) {
        kids.entry(g.get("parent").and_then(Value::as_str).map(str::to_string)).or_default().push((true, g.clone()));
    }
    for i in jv::arr(m.get("instances")) {
        kids.entry(i.get("group").and_then(Value::as_str).map(str::to_string)).or_default().push((false, i.clone()));
    }
    fn walk(key: Option<String>, depth: usize, kids: &HashMap<Option<String>, Vec<(bool, Value)>>, rows: &mut Vec<Value>, guard: usize) {
        if guard > 10_000 {
            return;
        }
        for (is_group, k) in kids.get(&key).map_or(&[][..], Vec::as_slice) {
            if *is_group {
                rows.push(jv::obj(vec![
                    ("kind", "group".into()),
                    ("id", k.get("id").cloned().unwrap_or(Value::Null)),
                    ("name", k.get("name").cloned().unwrap_or(Value::Null)),
                    ("depth", jv::unum(depth)),
                ]));
                walk(Some(jv::s(k, "id").to_string()), depth + 1, kids, rows, guard + 1);
            } else {
                rows.push(jv::obj(vec![
                    ("kind", "inst".into()),
                    ("id", k.get("id").cloned().unwrap_or(Value::Null)),
                    ("name", k.get("name").cloned().unwrap_or(Value::Null)),
                    ("depth", jv::unum(depth)),
                    ("part", k.get("part").cloned().unwrap_or(Value::Null)),
                ]));
            }
        }
    }
    let mut rows = Vec::new();
    walk(None, 0, &kids, &mut rows, 0);
    rows
}

// ---------------------------------------------------------------------------------------------- view edits

fn next_id(m: &mut Value, letter: &str) -> String {
    let seq = jv::n(m, "seq");
    jv::set(m, "seq", jv::num(seq + 1.0));
    format!("{letter}{}", js::num_str(seq))
}

/// `defaultCamera(box, dir, type)`.
pub fn default_camera(bx: Option<Box3>, dir: V3, ty: &str) -> Value {
    let c = bx.map_or([0.0; 3], |b| [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0]);
    let r = bx.map_or(100.0, |b| js::max(len3(&[b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]]) / 2.0, 1.0));
    let d = norm(dir);
    jv::obj(vec![
        ("type", ty.into()),
        ("pos", jv::pt3(add(c, mul(d, r * 4.0)))),
        ("target", jv::pt3(c)),
        ("up", jv::pt3([0.0, 1.0, 0.0])),
        ("height", jv::num(r * 1.1)),
        ("fov", jv::num(35.0)),
    ])
}

/// `addView(m, { name, camera, from })`.
pub fn add_view(m: &mut Value, name: Option<&Value>, camera: Option<&Value>, from: Option<&Value>) -> R<Value> {
    let nviews = jv::arr(m.get("views")).len();
    if nviews >= limits::VIEWS {
        return Err(ManualError::new("too_many", t("illustrate.view.too_many", &[("n", F::from(limits::VIEWS))])));
    }
    let base = match from {
        Some(f) => f.clone(),
        None => jv::obj(vec![
            ("explode", Value::Null),
            ("moves", jv::obj(vec![])),
            ("insts", jv::obj(vec![])),
            ("look", Value::Null),
            ("table", Value::Null),
            ("annots", Value::Array(vec![])),
            ("thumb", "".into()),
        ]),
    };
    let id = next_id(m, "v");
    let nm = clean(name, limits::NAME);
    let mut v = base.clone();
    jv::set(&mut v, "id", id.into());
    jv::set(&mut v, "name", (if nm.is_empty() { t("illustrate.view.default_name", &[("n", F::from(nviews + 1))]) } else { nm }).into());
    let cam = match camera.filter(|c| jv::truthy(Some(c))) {
        Some(c) => read_camera(Some(c))?,
        None if from.is_some() => base.get("camera").cloned().unwrap_or(Value::Null),
        None => default_camera(None, [1.0, 0.8, 1.0], "ortho"),
    };
    jv::set(&mut v, "camera", cam);
    let views = jv::arr(m.get("views"));
    let at = match from {
        Some(f) => views.iter().position(|x| x.get("id") == f.get("id")).map_or(0, |i| i as i64 + 1),
        None => nviews as i64,
    };
    let at = if at > 0 { at as usize } else { nviews };
    if let Some(vs) = m.get_mut("views").and_then(Value::as_array_mut) {
        vs.insert(at.min(vs.len()), v.clone());
    }
    Ok(v)
}

/// `duplicateView(m, id)`.
pub fn duplicate_view(m: &mut Value, id: &str) -> R<Option<Value>> {
    let Some(v) = jv::arr(m.get("views")).iter().find(|x| jv::s(x, "id") == id).cloned() else { return Ok(None) };
    let name = js::slice16(&t("illustrate.view.copy_name", &[("name", F::S(js::str_of(v.get("name"))))]), limits::NAME);
    add_view(m, Some(&Value::String(name)), None, Some(&v)).map(Some)
}

/// `removeView(m, id)`.
pub fn remove_view(m: &mut Value, id: &str) -> bool {
    let Some(k) = jv::arr(m.get("views")).iter().position(|x| jv::s(x, "id") == id) else { return false };
    if let Some(vs) = m.get_mut("views").and_then(Value::as_array_mut) {
        vs.remove(k);
    }
    if let Some(ins) = m.get_mut("instructions").filter(|i| jv::truthy(Some(i))) {
        let keep: Vec<Value> = jv::arr(ins.get("steps")).iter().filter(|s| jv::s(s, "view") != id).cloned().collect();
        jv::set(ins, "steps", Value::Array(keep));
    }
    true
}

/// `moveView(m, id, to)`: move a view to index `to` (clamped).
pub fn move_view(m: &mut Value, id: &str, to: f64) -> bool {
    let Some(k) = jv::arr(m.get("views")).iter().position(|x| jv::s(x, "id") == id) else { return false };
    if let Some(vs) = m.get_mut("views").and_then(Value::as_array_mut) {
        let v = vs.remove(k);
        let at = js::max(0.0, js::min(vs.len() as f64, to));
        vs.insert(if at.is_nan() { 0 } else { at as usize }, v);
    }
    true
}

/// `renameView(m, id, name)`.
pub fn rename_view(m: &mut Value, id: &str, name: Option<&Value>) -> bool {
    let n = clean(name, limits::NAME);
    let Some(v) = m.get_mut("views").and_then(Value::as_array_mut).and_then(|vs| vs.iter_mut().find(|x| jv::s(x, "id") == id)) else {
        return false;
    };
    if n.is_empty() {
        return false;
    }
    jv::set(v, "name", n.into());
    true
}

/// `updateView(m, id, scene)`: store the current scene (camera, explode, moves, instance looks, look) into a saved view.
pub fn update_view(m: &mut Value, id: &str, scene: &Value) -> R<bool> {
    let Some(v) = m.get_mut("views").and_then(Value::as_array_mut).and_then(|vs| vs.iter_mut().find(|x| jv::s(x, "id") == id)) else {
        return Ok(false);
    };
    let cam = read_camera(scene.get("camera"))?;
    jv::set(v, "camera", cam);
    jv::set(
        v,
        "explode",
        if jv::truthy(scene.get("explode")) { scene.get("explode").cloned().unwrap_or(Value::Null) } else { Value::Null },
    );
    jv::set(v, "moves", scene.get("moves").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| jv::obj(vec![])));
    jv::set(v, "insts", scene.get("insts").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| jv::obj(vec![])));
    jv::set(v, "look", if jv::truthy(scene.get("look")) { scene.get("look").cloned().unwrap_or(Value::Null) } else { Value::Null });
    jv::set(v, "table", if jv::truthy(scene.get("table")) { scene.get("table").cloned().unwrap_or(Value::Null) } else { Value::Null });
    jv::set(v, "annots", Value::Array(jv::arr(scene.get("annots")).to_vec()));
    if let Some(th) = scene.get("thumb") {
        jv::set(v, "thumb", th.clone());
    }
    Ok(true)
}

/// `sceneOf(view)`: the scene from a saved view (what clicking a view does).
pub fn scene_of(view: &Value) -> Value {
    let mut s = view.clone();
    for k in ["id", "name", "thumb"] {
        jv::del(&mut s, k);
    }
    s
}

/// `blankScene(camera)`: the scene made when a manual has none yet.
pub fn blank_scene(camera: Option<&Value>) -> R<Value> {
    Ok(jv::obj(vec![
        ("camera", read_camera(camera)?),
        ("explode", Value::Null),
        ("moves", jv::obj(vec![])),
        ("insts", jv::obj(vec![])),
        ("look", Value::Null),
        ("table", Value::Null),
        ("annots", Value::Array(vec![])),
    ]))
}

/// `setInstState(view, ids, patch)`: change instances' looks in a view (patch keys hide, ghost, opacity, color; null/false/1 clears one).
pub fn set_inst_state(view: &mut Value, ids: &[String], patch: &Value) {
    for id in ids {
        let mut s = view.get("insts").and_then(|i| i.get(id)).filter(|x| x.is_object()).cloned().unwrap_or_else(|| jv::obj(vec![]));
        if let Some(p) = patch.as_object() {
            for (k, v) in p {
                match k.as_str() {
                    "hide" | "ghost" => {
                        if jv::truthy(Some(v)) {
                            jv::set(&mut s, k, true.into());
                        } else {
                            jv::del(&mut s, k);
                        }
                    }
                    "opacity" => {
                        let x = to_number(v);
                        if v.is_null() || x >= 1.0 {
                            jv::del(&mut s, "opacity");
                        } else {
                            jv::set(&mut s, "opacity", jv::num(js::max(0.0, js::min(1.0, x))));
                        }
                    }
                    "color" => {
                        if v.as_str().is_some_and(hex_ok) {
                            jv::set(&mut s, "color", v.clone());
                        } else {
                            jv::del(&mut s, "color");
                        }
                    }
                    _ => {}
                }
            }
        }
        let empty = s.as_object().is_none_or(|o| o.is_empty());
        if let Some(insts) = view.get_mut("insts") {
            if empty {
                jv::del(insts, id);
            } else {
                jv::set(insts, id, s);
            }
        }
    }
}

/// `isolate(m, view, ids)`: show only these instances; the rest are hidden.
pub fn isolate(m: &Value, view: &mut Value, ids: &[String]) {
    for i in jv::arr(m.get("instances")) {
        let id = jv::s(i, "id").to_string();
        let keep = ids.contains(&id);
        set_inst_state(view, std::slice::from_ref(&id), &jv::obj(vec![("hide", (!keep).into())]));
    }
}

/// `showAll(m, view)`.
pub fn show_all(m: &Value, view: &mut Value) {
    for i in jv::arr(m.get("instances")) {
        set_inst_state(view, &[jv::s(i, "id").to_string()], &jv::obj(vec![("hide", false.into())]));
    }
}

/// `moveInstances(view, ids, d)`: move instances in a view by d (mm), on top of any explode.
pub fn move_instances(view: &mut Value, ids: &[String], d: V3) {
    for id in ids {
        let cur = view.get("moves").and_then(|mv| mv.get(id)).filter(|x| jv::truthy(Some(x)));
        let o = add(cur.map_or([0.0; 3], |c| v3(Some(c))), d);
        if let Some(mv) = view.get_mut("moves") {
            if len3(&o) < 1e-9 {
                jv::del(mv, id);
            } else {
                jv::set(mv, id, jv::pt3(o));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- the document and its undo

/// A manual being edited: every change is `edit(label, f)` = one undo step.
pub struct Doc {
    pub m: Value,
    pub meshes: HashMap<String, Mesh>,
    undo_stack: Vec<(String, Value, HashMap<String, Mesh>)>,
    redo_stack: Vec<(String, Value, HashMap<String, Mesh>)>,
    pub limit: usize,
    pub dirty: bool,
}
impl Doc {
    pub fn new(manual: Manual, limit: usize) -> Doc {
        Doc { m: manual.m, meshes: manual.meshes, undo_stack: vec![], redo_stack: vec![], limit, dirty: false }
    }
    fn snapshot(&self) -> (Value, HashMap<String, Mesh>) {
        (self.m.clone(), self.meshes.clone())
    }
    /// Run `f(m)` as one undo step; a failure leaves the manual as it was.
    pub fn edit<T, E>(&mut self, label: &str, f: impl FnOnce(&mut Value) -> Result<T, E>) -> Result<T, E> {
        let before = self.snapshot();
        match f(&mut self.m) {
            Ok(r) => {
                self.undo_stack.push((label.to_string(), before.0, before.1));
                if self.undo_stack.len() > self.limit {
                    self.undo_stack.remove(0);
                }
                self.redo_stack.clear();
                self.dirty = true;
                Ok(r)
            }
            Err(e) => {
                self.m = before.0;
                self.meshes = before.1;
                Err(e)
            }
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
    pub fn undo_label(&self) -> String {
        self.undo_stack.last().map_or(String::new(), |s| s.0.clone())
    }
    pub fn redo_label(&self) -> String {
        self.redo_stack.last().map_or(String::new(), |s| s.0.clone())
    }
    pub fn undo(&mut self) -> Option<String> {
        let s = self.undo_stack.pop()?;
        let now = self.snapshot();
        self.redo_stack.push((s.0.clone(), now.0, now.1));
        self.m = s.1;
        self.meshes = s.2;
        self.dirty = true;
        Some(s.0)
    }
    pub fn redo(&mut self) -> Option<String> {
        let s = self.redo_stack.pop()?;
        let now = self.snapshot();
        self.undo_stack.push((s.0.clone(), now.0, now.1));
        self.m = s.1;
        self.meshes = s.2;
        self.dirty = true;
        Some(s.0)
    }
    /// `view(id)`.
    pub fn view(&self, id: &str) -> Option<Value> {
        jv::arr(self.m.get("views")).iter().find(|v| jv::s(v, "id") == id).cloned()
    }
    /// `toJSON()`.
    pub fn to_json(&self) -> Result<String, String> {
        to_json(&self.m, &self.meshes)
    }
}

/// Volume (mm³) and area of a closed mesh (signed volume; |·| for badly wound meshes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshStats {
    pub volume: f64,
    pub area: f64,
}
/// `meshStats(mesh)`.
pub fn mesh_stats(mesh: &Mesh) -> MeshStats {
    let (p, ix) = (&mesh.positions, &mesh.indices);
    let (mut vol, mut area) = (0.0f64, 0.0f64);
    let pt = |i: u32| -> [f64; 3] {
        let b = i as usize * 3;
        [0, 1, 2].map(|k| p.get(b + k).map_or(f64::NAN, |x| f64::from(*x)))
    };
    for t in ix.chunks_exact(3) {
        let (a, b, c) = (pt(t[0]), pt(t[1]), pt(t[2]));
        vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        area += js::hypot3(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2.0;
    }
    MeshStats { volume: vol.abs(), area }
}
