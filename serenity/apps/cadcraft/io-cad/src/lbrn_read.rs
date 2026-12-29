//! lbrn-read.js (CadCraft 0.17.0): reads a laser project file (.lbrn, .lbrn2). Root `LightBurnProject`, `CutSetting` elements (one per
//! layer) and `Shape` elements (Rect, Ellipse, Path, Text, Bitmap, Group), each with a `CutIndex` and an `XForm` "a b c d e f"
//! (x' = a·x + c·y + e, y' = b·x + d·y + f); groups nest. Curves stay exact (a path with Bezier parts is one cubic spline, an ellipse
//! an ellipse, rounded corners bulge arcs or a rational quadratic spline). Speed is mm per second in the file; the panel holds mm per minute.
//!
//! [`read_lbrn`] → [`Lbrn`]; entities, blocks and the job are `serde_json` values (what `Doc::load` takes). Errors are the codes
//! [`LbrnError::code`] (`lbrn.big`, `lbrn.read`, `lbrn.kind`).
//!
//! Differences from the JS: pictures of TIFF and JPEG 2000 content are not recognised (the raster readers are not in this crate), so such
//! a `Bitmap` is skipped with the note `badpicture`; an operation type that names an `Object.prototype` member (`constructor`, …) is
//! taken as unknown. The strict XML reader of `xml.js` is private to this module (it differs from [`crate::xmlnode`], which is `cvt2d/xml.js`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use std::collections::HashMap;

use cc_cad::js::{self, is_ws, slice16, str_to_number, trim};
use serde_json::{Map, Value, json};

use crate::small::picture_block_json;

/// The most text read (`MAX_TEXT`).
pub const MAX_TEXT: usize = 200 * 1024 * 1024;
const MAX_SHAPES: usize = 200_000;
const MAX_DEPTH: usize = 64;
const TAU: f64 = std::f64::consts::PI * 2.0;
/// The group extended-data application name (groups.js `APP`).
const GROUP_APP: &str = "CADCRAFT_GROUP";

/// Our own colors for the layer numbers 0 to 29 (AutoCAD color numbers); tool layers 30 and 31 are gray.
pub const LAYER_COLORS: [i64; 30] =
    [7, 5, 1, 3, 30, 4, 6, 2, 8, 150, 94, 14, 200, 40, 130, 240, 60, 170, 12, 110, 220, 50, 140, 9, 190, 70, 230, 20, 120, 250];

/// `layerName(i)`
pub fn layer_name(i: i64) -> String {
    match i {
        30 => "T1".into(),
        31 => "T2".into(),
        _ => format!("C{i:02}"),
    }
}

/// Why a file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LbrnError {
    Big,
    Read,
    Kind,
}
impl LbrnError {
    /// The JS error message (a catalog key the opener puts through `t()`).
    pub fn code(self) -> &'static str {
        match self {
            LbrnError::Big => "lbrn.big",
            LbrnError::Read => "lbrn.read",
            LbrnError::Kind => "lbrn.kind",
        }
    }
}

// ---- the strict XML reader of xml.js (private) ----
#[derive(Default)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<El>,
    text: String,
}
impl El {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn kid(&self, name: &str) -> Option<&El> {
        self.children.iter().find(|c| c.name == name)
    }
}

fn xml_decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(rest.get(..i).unwrap_or(""));
        let tail = rest.get(i..).unwrap_or("");
        let body = tail.get(1..).unwrap_or("");
        // &(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);
        let (len, rep): (usize, Option<String>) = if let Some(h) = body.strip_prefix("#x") {
            let n = h.bytes().take_while(u8::is_ascii_hexdigit).count();
            if n > 0 && h.as_bytes().get(n) == Some(&b';') {
                let cp = h
                    .get(..n)
                    .map_or(f64::NAN, |d| d.bytes().fold(0.0, |a, c| a * 16.0 + f64::from(char::from(c).to_digit(16).unwrap_or(0))));
                (n + 3, Some(from_code_point(cp)))
            } else {
                (0, None)
            }
        } else if let Some(d) = body.strip_prefix('#') {
            let n = d.bytes().take_while(u8::is_ascii_digit).count();
            if n > 0 && d.as_bytes().get(n) == Some(&b';') {
                let cp = d.get(..n).map_or(f64::NAN, |x| x.bytes().fold(0.0, |a, c| a * 10.0 + f64::from(c.saturating_sub(b'0'))));
                (n + 2, Some(from_code_point(cp)))
            } else {
                (0, None)
            }
        } else {
            let n = body.bytes().take_while(u8::is_ascii_alphabetic).count();
            if n > 0 && body.as_bytes().get(n) == Some(&b';') {
                let r = match body.get(..n).unwrap_or("") {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    _ => "",
                };
                if r.is_empty() { (n + 1, Some(tail.get(..n + 2).unwrap_or("").to_string())) } else { (n + 1, Some(r.to_string())) }
            } else {
                (0, None)
            }
        };
        match rep {
            Some(r) => {
                out.push_str(&r);
                rest = tail.get(len + 1..).unwrap_or("");
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}
/// `String.fromCodePoint(cp)`, '' when it throws (a lone surrogate becomes U+FFFD: Rust text holds none).
fn from_code_point(cp: f64) -> String {
    if !(0.0..=1_114_111.0).contains(&cp) {
        return String::new();
    }
    char::from_u32(cp as u32).map_or_else(|| "\u{fffd}".to_string(), |c| c.to_string())
}
fn local(n: &str) -> &str {
    match n.find(':') {
        Some(i) => n.get(i + 1..).unwrap_or(""),
        None => n,
    }
}
fn ch_at(s: &str, j: usize) -> Option<char> {
    s.get(j..).and_then(|r| r.chars().next())
}
fn adv(s: &str, j: usize) -> usize {
    j + ch_at(s, j).map_or(1, char::len_utf8)
}

/// `parseXml(text)` (xml.js, maxDepth 256) → the document element; None where the JS throws.
fn parse_xml_strict(s: &str) -> Option<El> {
    const MAX_D: usize = 256;
    let n = s.len();
    let b = s.as_bytes();
    let mut i = 0usize;
    let mut stack: Vec<El> = vec![El { name: "#doc".into(), ..El::default() }];
    let append = |el: &mut El, t: &str| {
        if el.name != "#doc" {
            el.text.push_str(&xml_decode(t));
        }
    };
    while i < n {
        let Some(lt) = s.get(i..).and_then(|r| r.find('<')).map(|k| k + i) else {
            if let Some(top) = stack.last_mut() {
                append(top, s.get(i..).unwrap_or(""));
            }
            break;
        };
        if lt > i
            && let Some(top) = stack.last_mut()
        {
            append(top, s.get(i..lt).unwrap_or(""));
        }
        let at = s.get(lt..).unwrap_or("");
        if at.starts_with("<!--") {
            let e = at.get(4..).and_then(|r| r.find("-->"))?;
            i = lt + 4 + e + 3;
            continue;
        }
        if at.starts_with("<![CDATA[") {
            let e = at.get(9..).and_then(|r| r.find("]]>"))?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(at.get(9..e + 9).unwrap_or(""));
            }
            i = lt + 9 + e + 3;
            continue;
        }
        if at.starts_with("<?") {
            let e = at.get(2..).and_then(|r| r.find("?>"))?;
            i = lt + 2 + e + 2;
            continue;
        }
        if at.starts_with("<!") {
            let mut j = lt + 2;
            let mut depth = 0i64;
            while j < n {
                match b.get(j) {
                    Some(b'[') => depth += 1,
                    Some(b']') => depth -= 1,
                    Some(b'>') if depth <= 0 => break,
                    _ => {}
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        if b.get(lt + 1) == Some(&b'/') {
            let e = at.find('>').map(|k| k + lt)?;
            let name = local(trim(s.get(lt + 2..e).unwrap_or(""))).to_string();
            if stack.len() <= 1 {
                return None;
            }
            let el = stack.pop()?;
            if el.name != name {
                return None;
            }
            stack.last_mut()?.children.push(el);
            i = e + 1;
            continue;
        }
        // a start tag
        let mut j = lt + 1;
        while j < n && !ch_at(s, j).is_some_and(|c| is_ws(c) || c == '/' || c == '>') {
            j = adv(s, j);
        }
        let mut el = El { name: local(s.get(lt + 1..j).unwrap_or("")).to_string(), ..El::default() };
        if el.name.is_empty() {
            return None;
        }
        loop {
            while j < n && ch_at(s, j).is_some_and(is_ws) {
                j = adv(s, j);
            }
            if j >= n {
                return None;
            }
            if b.get(j) == Some(&b'>') {
                j += 1;
                stack.push(el);
                if stack.len() > MAX_D {
                    return None;
                }
                break;
            }
            if b.get(j) == Some(&b'/') && b.get(j + 1) == Some(&b'>') {
                j += 2;
                stack.last_mut()?.children.push(el);
                break;
            }
            let mut k = j;
            while k < n && !ch_at(s, k).is_some_and(|c| is_ws(c) || c == '=' || c == '/' || c == '>') {
                k = adv(s, k);
            }
            let an = s.get(j..k).unwrap_or("").to_string();
            while k < n && ch_at(s, k).is_some_and(is_ws) {
                k = adv(s, k);
            }
            if b.get(k) != Some(&b'=') {
                return None;
            }
            k += 1;
            while k < n && ch_at(s, k).is_some_and(is_ws) {
                k = adv(s, k);
            }
            let q = b.get(k).copied();
            if q != Some(b'"') && q != Some(b'\'') {
                return None;
            }
            let qc = char::from(q.unwrap_or(b'"'));
            let e = s.get(k + 1..).and_then(|r| r.find(qc)).map(|x| x + k + 1)?;
            if !an.starts_with("xmlns") {
                let key = local(&an).to_string();
                let val = xml_decode(s.get(k + 1..e).unwrap_or(""));
                match el.attrs.iter_mut().find(|(a, _)| *a == key) {
                    Some(slot) => slot.1 = val,
                    None => el.attrs.push((key, val)),
                }
            }
            j = e + 1;
        }
        i = j;
    }
    if stack.len() != 1 {
        return None;
    }
    stack.pop()?.children.into_iter().next()
}

// ---- small helpers ----
/// `num(v, d)`: `Number(v)` for a non-blank string, `d` when not finite or beyond 1e9.
fn num(v: Option<&str>, d: f64) -> f64 {
    match v {
        Some(s) if !trim(s).is_empty() => {
            let n = str_to_number(s);
            if n.is_finite() && n.abs() <= 1e9 { n } else { d }
        }
        _ => d,
    }
}
/// `val(el, name)`: the child's `Value` attribute, else its trimmed text.
fn val(el: &El, name: &str) -> Option<String> {
    el.kid(name).map(|c| c.attr("Value").map_or_else(|| trim(&c.text).to_string(), str::to_string))
}
/// `clean(s, max)`
fn clean(s: &str, max: usize) -> String {
    let rep: String =
        s.chars().map(|c| if (c as u32) < 0x20 || c == '\u{7f}' || "<>/\\\":;?*|,=`".contains(c) { ' ' } else { c }).collect();
    let joined = rep.split(is_ws).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    slice16(&joined, max)
}
fn r6(v: f64) -> f64 {
    js::round(v * 1e6) / 1e6
}
/// FNV-1a over the UTF-16 units, base 36.
fn hash(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h = (h ^ u32::from(u)).wrapping_mul(0x0100_0193);
    }
    let mut n = u64::from(h);
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}

// ---- matrices [a, b, c, d, e, f] ----
type M = [f64; 6];
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
fn mul(m: &M, n: &M) -> M {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
fn at(m: &M, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
fn det(m: &M) -> f64 {
    m[0] * m[3] - m[1] * m[2]
}
/// Turns, mirrors, moves and scales evenly: circles stay circles.
fn even(m: &M) -> bool {
    let p = m[0] * m[0] + m[1] * m[1];
    let q = m[2] * m[2] + m[3] * m[3];
    (p - q).abs() <= 1e-7 * (p + q) && (m[0] * m[2] + m[1] * m[3]).abs() <= 1e-7 * (p + q)
}
fn xform(el: &El) -> M {
    let Some(c) = el.kid("XForm") else { return ID };
    let t = trim(&c.text);
    let v: Vec<f64> = t.split(|ch: char| is_ws(ch)).filter(|p| !p.is_empty() || t.is_empty()).map(|s| num(Some(s), f64::NAN)).collect();
    match v.as_slice() {
        [a, b, c, d, e, f] if v.iter().all(|x| x.is_finite()) => [*a, *b, *c, *d, *e, *f],
        _ => ID,
    }
}

// ---- paths ----
/// A path vertex: its point and its two optional Bezier control points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vert {
    pub x: f64,
    pub y: f64,
    pub c0: Option<(f64, f64)>,
    pub c1: Option<(f64, f64)>,
}
/// A path piece: `t` is `'L'` or `'B'`; the ends index the vertex list (`-1` = a missing number).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prim {
    pub t: char,
    pub p0: f64,
    pub p1: f64,
}

/// The end of the number `N = [-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?` starting at byte `i`, if there is one.
fn scan_num(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i;
    if matches!(b.get(j), Some(b'-' | b'+')) {
        j += 1;
    }
    let dig = |mut k: usize| {
        while b.get(k).is_some_and(u8::is_ascii_digit) {
            k += 1;
        }
        k
    };
    let k = dig(j);
    if k > j {
        j = k;
        if b.get(j) == Some(&b'.') {
            j += 1;
            j = dig(j);
        }
    } else if b.get(j) == Some(&b'.') {
        let k2 = dig(j + 1);
        if k2 == j + 1 {
            return None;
        }
        j = k2;
    } else {
        return None;
    }
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let mut k = j + 1;
        if matches!(b.get(k), Some(b'-' | b'+')) {
            k += 1;
        }
        let k3 = dig(k);
        if k3 > k {
            j = k3;
        }
    }
    Some(j)
}
fn skip_ws(s: &str, i: usize) -> usize {
    let mut j = i;
    while let Some(c) = ch_at(s, j) {
        if !is_ws(c) {
            break;
        }
        j += c.len_utf8();
    }
    j
}
fn vertex(x: f64, y: f64, c0: (f64, f64), c1: (f64, f64)) -> Vert {
    Vert { x, y, c0: (c0.0.is_finite() && c0.1.is_finite()).then_some(c0), c1: (c1.0.is_finite() && c1.1.is_finite()).then_some(c1) }
}

/// `parseVertList(s)`: "V10 20c0x1c0y2c1x3c1y4V…" → the vertices, or None.
pub fn parse_vert_list(s: &str) -> Option<Vec<Vert>> {
    let text = trim(s);
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < text.len() {
        let mut j = skip_ws(text, i);
        if b.get(j) != Some(&b'V') {
            return None;
        }
        j = skip_ws(text, j + 1);
        let e1 = scan_num(b, j)?;
        let x = str_to_number(text.get(j..e1)?);
        let j2 = skip_ws(text, e1);
        if j2 == e1 {
            return None;
        }
        let e2 = scan_num(b, j2)?;
        let y = str_to_number(text.get(j2..e2)?);
        j = e2;
        let mut v: [f64; 4] = [f64::NAN; 4];
        loop {
            let k = skip_ws(text, j);
            if b.get(k) != Some(&b'c') {
                break;
            }
            let (Some(d1), Some(d2)) = (b.get(k + 1), b.get(k + 2)) else { break };
            if !matches!(d1, b'0' | b'1') || !matches!(d2, b'x' | b'y') {
                break;
            }
            let ns = skip_ws(text, k + 3);
            let Some(ne) = scan_num(b, ns) else { break };
            let idx = usize::from(*d1 == b'1') * 2 + usize::from(*d2 == b'y');
            if let Some(slot) = v.get_mut(idx) {
                *slot = str_to_number(text.get(ns..ne)?);
            }
            j = ne;
        }
        out.push(vertex(x, y, (v[0], v[1]), (v[2], v[3])));
        i = skip_ws(text, j);
    }
    Some(out)
}

/// `parsePrimList(s, nVerts)`: "L0 1B1 2…" → the pieces; "LineClosed" / "Line" / "PrimPolyline" → lines through all vertices.
pub fn parse_prim_list(s: &str, n_verts: usize) -> Option<Vec<Prim>> {
    let text = trim(s);
    if matches!(text, "LineClosed" | "Line" | "PrimPolyline") {
        let mut out = Vec::new();
        for i in 0..n_verts.saturating_sub(1) {
            out.push(Prim { t: 'L', p0: i as f64, p1: (i + 1) as f64 });
        }
        if text == "LineClosed" && n_verts > 2 {
            out.push(Prim { t: 'L', p0: (n_verts - 1) as f64, p1: 0.0 });
        }
        return Some(out);
    }
    let b = text.as_bytes();
    let digits = |k: usize| {
        let mut e = k;
        while b.get(e).is_some_and(u8::is_ascii_digit) {
            e += 1;
        }
        e
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < text.len() {
        let mut j = skip_ws(text, i);
        let t = match b.get(j) {
            Some(b'L') => 'L',
            Some(b'B') => 'B',
            _ => return None,
        };
        j = skip_ws(text, j + 1);
        let e1 = digits(j);
        if e1 == j {
            return None;
        }
        let a = str_to_number(text.get(j..e1)?);
        let j2 = skip_ws(text, e1);
        if j2 == e1 {
            return None;
        }
        let e2 = digits(j2);
        if e2 == j2 {
            return None;
        }
        out.push(Prim { t, p0: a, p1: str_to_number(text.get(j2..e2)?) });
        i = skip_ws(text, e2);
    }
    Some(out)
}

/// `vertsOf(el)`: None = undefined (no list there), Some(None) = unreadable.
fn verts_of(el: &El) -> Option<Option<Vec<Vert>>> {
    if let Some(list) = el.kid("VertList") {
        return Some(parse_vert_list(&list.text));
    }
    let vs: Vec<&El> = el.children.iter().filter(|c| c.name == "V").collect();
    if vs.is_empty() {
        return None;
    }
    let out: Vec<Vert> = vs
        .iter()
        .map(|c| {
            let g = |k: &str| num(c.attr(k), f64::NAN);
            vertex(g("vx"), g("vy"), (g("c0x"), g("c0y")), (g("c1x"), g("c1y")))
        })
        .collect();
    Some(out.iter().all(|p| p.x.is_finite() && p.y.is_finite()).then_some(out))
}
enum Prims {
    Text(String),
    List(Vec<Prim>),
}
fn prims_of(el: &El) -> Option<Prims> {
    if let Some(list) = el.kid("PrimList") {
        return Some(Prims::Text(list.text.clone()));
    }
    let ps: Vec<&El> = el.children.iter().filter(|c| c.name == "P").collect();
    if ps.is_empty() {
        return None;
    }
    Some(Prims::List(
        ps.iter()
            .map(|c| Prim { t: if c.attr("T") == Some("B") { 'B' } else { 'L' }, p0: num(c.attr("p0"), -1.0), p1: num(c.attr("p1"), -1.0) })
            .collect(),
    ))
}

/// Clamped knots of n Bezier pieces of degree p joined end to end.
fn bezier_knots(n: usize, p: usize) -> Vec<f64> {
    let mut k = vec![0.0];
    for i in 0..=n {
        for _ in 0..p {
            k.push(i as f64);
        }
    }
    k.push(n as f64);
    k
}
fn pt(p: (f64, f64)) -> Value {
    json!({"x": p.0, "y": p.1})
}
fn lerp(a: (f64, f64), b: (f64, f64), f: f64) -> (f64, f64) {
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// `pathObjects(verts, prims, m)`: the drawing objects of a path (its vertices and pieces, already checked) through matrix `m`.
pub fn path_objects(verts: &[Vert], prims: &[Prim], m: &M) -> Vec<Value> {
    let mut runs: Vec<Vec<Prim>> = Vec::new();
    for p in prims {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|l| l.p1 == p.p0) => run.push(*p),
            _ => runs.push(vec![*p]),
        }
    }
    let vert = |i: f64| verts.get(i as usize);
    let tp = |i: f64| vert(i).map_or((f64::NAN, f64::NAN), |v| at(m, v.x, v.y));
    let mut out = Vec::new();
    for run in &runs {
        let (Some(first), Some(last)) = (run.first(), run.last()) else { continue };
        let closed = run.len() > 1 && last.p1 == first.p0;
        if run.iter().all(|q| q.t == 'L') {
            if run.len() == 1 {
                let (a, b) = (tp(first.p0), tp(first.p1));
                out.push(json!({"type": "line", "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1}));
                continue;
            }
            let mut pts: Vec<Value> = run.iter().map(|q| json!({"x": tp(q.p0).0, "y": tp(q.p0).1, "b": 0})).collect();
            if !closed {
                let e = tp(last.p1);
                pts.push(json!({"x": e.0, "y": e.1, "b": 0}));
            }
            out.push(json!({"type": "poly", "closed": closed, "pts": pts}));
            continue;
        }
        let mut ctrl = vec![tp(first.p0)];
        for q in run {
            let (Some(a), Some(b)) = (vert(q.p0), vert(q.p1)) else { continue };
            if q.t == 'B' {
                let c1 = a.c0.unwrap_or((a.x, a.y));
                let c2 = b.c1.unwrap_or((b.x, b.y));
                ctrl.push(at(m, c1.0, c1.1));
                ctrl.push(at(m, c2.0, c2.1));
                ctrl.push(tp(q.p1));
            } else {
                let (s, e) = (tp(q.p0), tp(q.p1));
                ctrl.push(lerp(s, e, 1.0 / 3.0));
                ctrl.push(lerp(s, e, 2.0 / 3.0));
                ctrl.push(e);
            }
        }
        out.push(json!({"type": "spline", "degree": 3, "closed": false, "ctrl": ctrl.into_iter().map(pt).collect::<Vec<_>>(), "knots": bezier_knots(run.len(), 3)}));
    }
    out
}

// ---- rectangles and ellipses ----
/// `rectObject(W, H, Cr, m)`
pub fn rect_object(w_: f64, h_: f64, cr: f64, m: &M) -> Option<Value> {
    let w = w_.abs() / 2.0;
    let h = h_.abs() / 2.0;
    let cr_abs = cr.abs();
    let r = js::min(js::min(if cr_abs.is_nan() { 0.0 } else { cr_abs }, w), h);
    if !(w > 0.0) || !(h > 0.0) {
        return None;
    }
    if !(r > 0.0) {
        let pts: Vec<Value> = [(-w, -h), (w, -h), (w, h), (-w, h)]
            .iter()
            .map(|(x, y)| {
                let p = at(m, *x, *y);
                json!({"x": p.0, "y": p.1, "b": 0})
            })
            .collect();
        return Some(json!({"type": "poly", "closed": true, "pts": pts}));
    }
    type P = (f64, f64);
    // counter-clockwise from the left end of the bottom side: [from, to, corner start, corner end] for each side
    let sides: [[P; 4]; 4] = [
        [(-w + r, -h), (w - r, -h), (w, -h), (w, -h + r)],
        [(w, -h + r), (w, h - r), (w, h), (w - r, h)],
        [(w - r, h), (-w + r, h), (-w, h), (-w, h - r)],
        [(-w, h - r), (-w, -h + r), (-w, -h), (-w + r, -h)],
    ];
    let flat = |a: P, b: P| js::hypot(b.0 - a.0, b.1 - a.1) <= 1e-9 * (w + h);
    if even(m) {
        let bulge = (std::f64::consts::PI / 8.0).tan() * if det(m) < 0.0 { -1.0 } else { 1.0 };
        let mut pts = Vec::new();
        for [a, b, _, _] in &sides {
            if !flat(*a, *b) {
                let p = at(m, a.0, a.1);
                pts.push(json!({"x": p.0, "y": p.1, "b": 0}));
            }
            let p = at(m, b.0, b.1);
            pts.push(json!({"x": p.0, "y": p.1, "b": bulge}));
        }
        return Some(json!({"type": "poly", "closed": true, "pts": pts}));
    }
    let s0 = sides[0][0];
    let mut ctrl = vec![at(m, s0.0, s0.1)];
    let mut weights = vec![1.0];
    let mut n = 0usize;
    for [a, b, c, e] in &sides {
        if !flat(*a, *b) {
            ctrl.push(at(m, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
            ctrl.push(at(m, b.0, b.1));
            weights.push(1.0);
            weights.push(1.0);
            n += 1;
        }
        ctrl.push(at(m, c.0, c.1));
        ctrl.push(at(m, e.0, e.1));
        weights.push(std::f64::consts::FRAC_1_SQRT_2);
        weights.push(1.0);
        n += 1;
    }
    Some(
        json!({"type": "spline", "degree": 2, "closed": false, "ctrl": ctrl.into_iter().map(pt).collect::<Vec<_>>(), "weights": weights, "knots": bezier_knots(n, 2)}),
    )
}

/// `ellipseObject(Rx, Ry, m)`
pub fn ellipse_object(rx: f64, ry: f64, m: &M) -> Option<Value> {
    let u = [m[0] * rx, m[1] * rx];
    let v = [m[2] * ry, m[3] * ry];
    let uu = u[0] * u[0] + u[1] * u[1];
    let vv = v[0] * v[0] + v[1] * v[1];
    let uv = u[0] * v[0] + u[1] * v[1];
    if !(uu > 0.0) || !(vv > 0.0) {
        return None;
    }
    if (uu - vv).abs() <= 1e-9 * uu && uv.abs() <= 1e-9 * uu {
        return Some(json!({"type": "circle", "cx": m[4], "cy": m[5], "r": uu.sqrt()}));
    }
    let s = 0.5 * (2.0 * uv).atan2(uu - vv);
    let (c, n) = (s.cos(), s.sin());
    let mx = u[0] * c + v[0] * n;
    let my = u[1] * c + v[1] * n;
    let ratio = js::hypot(-u[0] * n + v[0] * c, -u[1] * n + v[1] * c) / js::hypot(mx, my);
    if !(ratio > 1e-9) {
        return None;
    }
    Some(json!({"type": "ellipse", "cx": m[4], "cy": m[5], "mx": mx, "my": my, "ratio": js::min(1.0, ratio), "t0": 0, "t1": TAU}))
}

// ---- notes ----
/// What the panel has no place for: `what` (a code), how many, and a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Skip {
    pub what: String,
    pub n: usize,
    pub name: Option<String>,
}
#[derive(Default)]
struct Notes {
    list: Vec<Skip>,
    index: HashMap<(String, String), usize>,
}
impl Notes {
    fn note(&mut self, what: &str, name: &str) {
        let k = (what.to_string(), name.to_string());
        if let Some(&i) = self.index.get(&k) {
            if let Some(g) = self.list.get_mut(i) {
                g.n += 1;
            }
        } else {
            self.index.insert(k, self.list.len());
            self.list.push(Skip { what: what.into(), n: 1, name: (!name.is_empty()).then(|| name.to_string()) });
        }
    }
}

// ---- layer settings ----
const READ: [&str; 14] = [
    "index",
    "name",
    "priority",
    "maxPower",
    "minPower",
    "speed",
    "numPasses",
    "zOffset",
    "kerf",
    "interval",
    "angle",
    "crossHatch",
    "bidir",
    "doOutput",
];

fn mode_of(t: &str) -> Option<&'static str> {
    match t {
        "Cut" => Some("cut"),
        "Scan" => Some("fill"),
        "Offset Fill" | "OffsetFill" => Some("offsetfill"),
        "Image" => Some("image"),
        _ => None,
    }
}

/// `operation(el, note, name)`: one CutSetting or SubLayer → the panel's operation (`ty` is its `type` attribute).
fn operation(el: &El, ty: Option<&str>, notes: &mut Notes, name: &str) -> Map<String, Value> {
    let mode = ty.and_then(mode_of);
    if mode.is_none() {
        notes.note("layertype", &clean(ty.filter(|t| !t.is_empty()).unwrap_or("?"), 40));
    }
    let mut op = Map::new();
    op.insert("mode".into(), json!(mode.unwrap_or("off")));
    let has = |k: &str| val(el, k).is_some_and(|v| num(Some(&v), f64::NAN).is_finite());
    let get = |k: &str| num(val(el, k).as_deref(), f64::NAN);
    let mut power: Option<f64> = None;
    if has("maxPower") {
        let p = r6(js::max(0.0, js::min(100.0, get("maxPower"))));
        power = Some(p);
        op.insert("power".into(), json!(p));
    }
    let mut speed = false;
    if has("speed") {
        op.insert("speed".into(), json!(r6(get("speed") * 60.0)));
        speed = true;
    }
    if has("numPasses") {
        op.insert("passes".into(), json!(js::max(1.0, js::round(get("numPasses")))));
    }
    if mode.is_some() && power.is_none() {
        notes.note("nopower", name);
    }
    if mode.is_some() && !speed {
        notes.note("nospeed", name);
    }
    if matches!(mode, Some("fill" | "image" | "offsetfill")) && has("interval") {
        op.insert("interval".into(), json!(r6(get("interval"))));
    }
    if matches!(mode, Some("fill" | "image")) {
        if has("angle") {
            op.insert("angle".into(), json!(r6(get("angle"))));
        }
        if has("bidir") {
            op.insert("bidirectional".into(), json!(get("bidir") != 0.0));
        }
    }
    if mode == Some("fill") && has("crossHatch") {
        op.insert("crosshatch".into(), json!(get("crossHatch") != 0.0));
    }
    if mode == Some("image") && has("minPower") {
        op.insert("minPower".into(), json!(r6(get("minPower"))));
    } else if has("minPower") && power.is_some() && (get("minPower") - get("maxPower")).abs() > 1e-9 {
        notes.note("setting", "minPower");
    }
    if has("zOffset") && get("zOffset") != 0.0 {
        op.insert("zOffset".into(), json!(get("zOffset")));
        notes.note("zoffset", name);
    }
    if has("kerf") && get("kerf") != 0.0 {
        if mode == Some("cut") {
            let k = get("kerf");
            op.insert("kerf".into(), json!(r6(js::min(2.0, k.abs() * 2.0))));
            op.insert("kerfSide".into(), json!(if k > 0.0 { "outside" } else { "inside" }));
            if k.abs() > 1.0 {
                notes.note("kerfbig", name);
            }
        } else {
            notes.note("setting", "kerf");
        }
    }
    for c in &el.children {
        if c.name != "SubLayer" && !READ.contains(&c.name.as_str()) {
            notes.note("setting", &clean(&c.name, 40));
        }
    }
    op
}

/// One laser layer (a CutSetting).
#[derive(Clone, Debug)]
pub struct LbrnLayer {
    pub index: i64,
    pub name: String,
    pub color: i64,
    pub op: Map<String, Value>,
    pub priority: f64,
}

struct Layers {
    layers: Vec<LbrnLayer>,
    by_index: HashMap<i64, usize>,
    names: Vec<String>,
}

fn read_layers(root: &El, notes: &mut Notes) -> Layers {
    let mut out = Layers { layers: Vec::new(), by_index: HashMap::new(), names: Vec::new() };
    for el in &root.children {
        if el.name != "CutSetting" && el.name != "CutSetting_Img" {
            continue;
        }
        let index = js::round(num(val(el, "index").as_deref(), -1.0)) as i64;
        if !(0..=999).contains(&index) || out.by_index.contains_key(&index) {
            continue;
        }
        let mut name = clean(&val(el, "name").unwrap_or_default(), 80);
        if name.is_empty() {
            name = layer_name(index);
        }
        if out.names.contains(&name.to_lowercase()) {
            name = format!("{} {}", layer_name(index), name);
        }
        while out.names.contains(&name.to_lowercase()) {
            name.push_str(" 2");
        }
        out.names.push(name.to_lowercase());
        let ty =
            if el.name == "CutSetting_Img" { Some(el.attr("type").filter(|t| !t.is_empty()).unwrap_or("Image")) } else { el.attr("type") };
        let mut op = operation(el, ty, notes, &name);
        let off_in_file = val(el, "doOutput").is_some() && num(val(el, "doOutput").as_deref(), 1.0) == 0.0;
        if index >= 30 {
            op.insert("mode".into(), json!("off"));
            notes.note("toollayer", &name);
        }
        let mode_now = |op: &Map<String, Value>| op.get("mode").and_then(Value::as_str).unwrap_or("").to_string();
        let more: Vec<Map<String, Value>> = el
            .children
            .iter()
            .filter(|c| c.name == "SubLayer")
            .map(|c| operation(c, c.attr("type"), notes, &name))
            .filter(|q| !matches!(mode_now(q).as_str(), "off" | "image"))
            .collect();
        let has_sub = el.children.iter().any(|c| c.name == "SubLayer");
        if !more.is_empty() && !matches!(mode_now(&op).as_str(), "off" | "image") {
            op.insert("more".into(), Value::Array(more.iter().take(3).map(|m| Value::Object(m.clone())).collect()));
            if more.len() > 3 {
                notes.note("sublayers", &name);
            }
        } else if has_sub {
            notes.note("sublayers", &name);
        }
        if off_in_file && mode_now(&op) != "off" {
            let mut main = op.clone();
            main.remove("more");
            op.insert("kept".into(), Value::Object(main));
            op.insert("mode".into(), json!("off"));
        }
        let color = LAYER_COLORS.get((index % 30) as usize).copied().unwrap_or(7);
        out.by_index.insert(index, out.layers.len());
        out.layers.push(LbrnLayer { index, name, color, op, priority: num(val(el, "priority").as_deref(), 0.0) });
    }
    out
}

// ---- pictures ----
/// A picture file found in a `Bitmap`.
#[derive(Clone, Debug)]
pub struct LbrnPicture {
    pub key: String,
    pub name: String,
    pub bytes: Vec<u8>,
    pub mime: String,
    pub w: u32,
    pub h: u32,
}
/// `atob` after the spaces are gone (the forgiving base64 of the web platform); None where it throws.
fn atob(data: &str) -> Option<Vec<u8>> {
    let mut d: Vec<u8> = data.bytes().collect();
    if d.len().is_multiple_of(4) {
        for _ in 0..2 {
            if d.last() == Some(&b'=') {
                d.pop();
            }
        }
    }
    if d.len() % 4 == 1 || d.iter().any(|c| !(c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/')) {
        return None;
    }
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            _ => 63,
        }
    };
    let mut out = Vec::new();
    for ch in d.chunks(4) {
        let mut acc = 0u32;
        for (k, c) in ch.iter().enumerate() {
            acc |= val(*c) << (18 - 6 * k);
        }
        out.push((acc >> 16) as u8);
        if ch.len() > 2 {
            out.push((acc >> 8) as u8);
        }
        if ch.len() > 3 {
            out.push(acc as u8);
        }
    }
    Some(out)
}
/// `sniffImage(bytes)` for PNG, JPEG, BMP and GIF → (mime, w, h).
fn sniff_image(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    if let Some(r) = cc_cad::pictures::sniff_picture(b) {
        return Some(r);
    }
    let u16le = |o: usize| Some(u32::from(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?])));
    let i32le = |o: usize| Some(i32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]));
    let ok = |mime, w: f64, h: f64| (w > 0.0 && h > 0.0 && w * h <= cc_cad::pictures::MAX_PIXELS).then_some((mime, w as u32, h as u32));
    if b.len() > 26 && b.starts_with(b"BM") {
        let old = i32le(14)? == 12;
        let w = if old { f64::from(u16le(18)?) } else { f64::from(i32le(18)?) };
        let h = if old { f64::from(u16le(20)?) } else { f64::from(i32le(22)?).abs() };
        return ok("image/bmp", w, h);
    }
    if b.len() > 13 && b.starts_with(b"GIF8") {
        return ok("image/gif", f64::from(u16le(6)?), f64::from(u16le(8)?));
    }
    None
}

/// What [`read_lbrn`] gives.
#[derive(Clone, Debug)]
pub struct Lbrn {
    pub format_version: String,
    pub layers: Vec<LbrnLayer>,
    /// the Laser panel's plain object
    pub job: Value,
    pub entities: Vec<Value>,
    pub blocks: Vec<Value>,
    pub pictures: Vec<LbrnPicture>,
    /// number of shapes drawn
    pub shapes: usize,
    /// layer names that hold shapes
    pub used: Vec<String>,
    /// rect, ellipse, path, text, picture, group
    pub counts: [usize; 6],
    pub skipped: Vec<Skip>,
}

/// The tail test of `readLbrn`: the file ends with `</LightBurnProject>` (and comments), or is one self-closing element.
fn complete(s: &str) -> bool {
    // the last 4000 UTF-16 units
    let mut used = 0usize;
    let mut start = s.len();
    for (i, c) in s.char_indices().rev() {
        if used + c.len_utf16() > 4000 {
            break;
        }
        used += c.len_utf16();
        start = i;
    }
    let tail = s.get(start..).unwrap_or("");
    fn after_comments(t: &str) -> bool {
        let t = js::trim_start(t);
        if t.is_empty() {
            return true;
        }
        let Some(r) = t.strip_prefix("<!--") else { return false };
        let mut from = 0usize;
        while let Some(k) = r.get(from..).and_then(|x| x.find("-->")) {
            let e = from + k + 3;
            if after_comments(r.get(e..).unwrap_or("")) {
                return true;
            }
            from += k + 1;
        }
        false
    }
    let mut p = 0usize;
    while let Some(k) = tail.get(p..).and_then(|x| x.find("</LightBurnProject")) {
        let r = tail.get(p + k + "</LightBurnProject".len()..).unwrap_or("");
        if let Some(r) = js::trim_start(r).strip_prefix('>')
            && after_comments(r)
        {
            return true;
        }
        p += k + 1;
    }
    // <LightBurnProject\b[^>]*/>\s*$
    let t = js::trim_end(s);
    if let Some(body) = t.strip_suffix("/>") {
        let mut end = body.len();
        while let Some(k) = body.get(..end).and_then(|x| x.rfind("<LightBurnProject")) {
            let seg = body.get(k..).unwrap_or("");
            let nx = seg.as_bytes().get("<LightBurnProject".len()).copied();
            if seg.contains('>') {
                break;
            }
            if !nx.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return true;
            }
            end = k;
        }
    }
    false
}

fn with_groups(mut e: Map<String, Value>, groups: &[String]) -> Map<String, Value> {
    if groups.is_empty() {
        return e;
    }
    let rows: Vec<Value> = groups.iter().flat_map(|g| [json!([1000, slice16(g, 250)]), json!([1070, 1]), json!([1000, "="])]).collect();
    let mut xd = Map::new();
    xd.insert(GROUP_APP.into(), Value::Array(rows));
    e.insert("xd".into(), Value::Object(xd));
    e
}

struct Reader<'a> {
    notes: Notes,
    layers: Layers,
    counts: [usize; 6],
    entities: Vec<Value>,
    blocks: Vec<Value>,
    pictures: Vec<LbrnPicture>,
    used: Vec<String>,
    shapes: usize,
    seen: usize,
    pics: usize,
    vert_ids: HashMap<String, &'a El>,
    prim_ids: HashMap<String, &'a El>,
    has_font: &'a dyn Fn(&str) -> Option<bool>,
    group_name: &'a dyn Fn(usize) -> String,
}

fn collect<'a>(el: &'a El, depth: usize, v: &mut HashMap<String, &'a El>, p: &mut HashMap<String, &'a El>) {
    if depth > MAX_DEPTH * 3 {
        return;
    }
    if let Some(id) = el.attr("VertID")
        && !v.contains_key(id)
        && (el.kid("VertList").is_some() || el.kid("V").is_some())
    {
        v.insert(id.to_string(), el);
    }
    if let Some(id) = el.attr("PrimID")
        && !p.contains_key(id)
        && (el.kid("PrimList").is_some() || el.kid("P").is_some())
    {
        p.insert(id.to_string(), el);
    }
    for c in &el.children {
        collect(c, depth + 1, v, p);
    }
}

impl<'a> Reader<'a> {
    fn layer_for(&mut self, el: &El) -> usize {
        let i = js::round(num(el.attr("CutIndex"), 0.0)).clamp(0.0, 999.0) as i64;
        if let Some(&k) = self.layers.by_index.get(&i) {
            return k;
        }
        let mut name = layer_name(i);
        while self.layers.names.contains(&name.to_lowercase()) {
            name.push_str(" 2");
        }
        self.layers.names.push(name.to_lowercase());
        let color = LAYER_COLORS.get((i % 30) as usize).copied().unwrap_or(7);
        let k = self.layers.layers.len();
        self.layers.layers.push(LbrnLayer {
            index: i,
            name: name.clone(),
            color,
            op: json!({"mode": "off"}).as_object().cloned().unwrap_or_default(),
            priority: 0.0,
        });
        self.layers.by_index.insert(i, k);
        self.notes.note("nosetting", &name);
        k
    }

    fn path_of(&self, el: &El, m: &M) -> Option<Vec<Value>> {
        let mut verts = verts_of(el);
        let mut prims = prims_of(el);
        if verts.is_none()
            && let Some(id) = el.attr("VertID")
            && let Some(src) = self.vert_ids.get(id)
        {
            verts = verts_of(src);
        }
        if prims.is_none()
            && let Some(id) = el.attr("PrimID")
            && let Some(src) = self.prim_ids.get(id)
        {
            prims = prims_of(src);
        }
        let verts = verts??;
        let prims = prims?;
        let list = match prims {
            Prims::List(l) => l,
            Prims::Text(t) => parse_prim_list(&t, verts.len())?,
        };
        let n = verts.len() as f64;
        if list.is_empty() || list.iter().any(|p| !(p.p0 >= 0.0 && p.p0 < n && p.p1 >= 0.0 && p.p1 < n)) {
            return None;
        }
        Some(path_objects(&verts, &list, m))
    }

    fn text_of(&mut self, el: &El, m: &M, parent: &M) -> Option<Vec<Value>> {
        let str_attr = el.attr("Str").map(str::to_string).or_else(|| val(el, "Str")).unwrap_or_default();
        let words: String = str_attr
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .map(|c| if (c as u32) <= 9 || (0x0b..=0x1f).contains(&(c as u32)) { ' ' } else { c })
            .collect();
        let h = num(el.attr("H"), 0.0);
        let font: Vec<&str> = el.attr("Font").unwrap_or("").split(',').collect();
        let family = clean(font.first().copied().unwrap_or(""), 80);
        let backup = el.kid("BackupPath");
        let missing = !family.is_empty() && (self.has_font)(&family) == Some(false);
        let mirrored = det(m) < 0.0;
        if missing || mirrored || trim(&words).is_empty() || !(h > 0.0) {
            let o = backup.and_then(|b| self.path_of(b, &mul(parent, &xform(b))));
            if let Some(o) = o {
                self.notes.note(if missing { "fontoutline" } else { "textoutline" }, if missing { &family } else { "" });
                return Some(o);
            }
            if trim(&words).is_empty() || !(h > 0.0) {
                return None;
            }
            if missing {
                self.notes.note("fontmissing", &family);
            }
            if mirrored {
                self.notes.note("textmirror", "");
            }
        }
        let sx = js::hypot(m[0], m[1]);
        let sy = det(m).abs() / if sx == 0.0 || sx.is_nan() { 1.0 } else { sx };
        if !(sx > 0.0) || !(sy > 0.0) {
            return None;
        }
        let obl = ((m[0] * m[2] + m[1] * m[3]) / sx / sy).atan();
        let p = at(m, 0.0, 0.0);
        let ah = js::round(num(el.attr("Ah"), 0.0));
        let av = js::round(num(el.attr("Av"), 0.0));
        let mut e = Map::new();
        e.insert("type".into(), json!("text"));
        e.insert("x".into(), json!(p.0));
        e.insert("y".into(), json!(p.1));
        e.insert("h".into(), json!(h * sy));
        e.insert("rot".into(), json!((m[1].atan2(m[0]) + TAU) % TAU));
        e.insert("s".into(), json!(words));
        e.insert(
            "ha".into(),
            json!(if ah == 1.0 {
                "center"
            } else if ah == 2.0 {
                "right"
            } else {
                "left"
            }),
        );
        e.insert(
            "va".into(),
            json!(if av == 0.0 {
                "top"
            } else if av == 1.0 {
                "middle"
            } else {
                "bottom"
            }),
        );
        if (sx / sy - 1.0).abs() > 1e-9 {
            e.insert("wf".into(), json!(sx / sy));
        }
        if obl.abs() > 1e-9 {
            e.insert("obl".into(), json!(obl));
        }
        if !family.is_empty() {
            e.insert("font".into(), json!(family));
        }
        if num(el.attr("LS"), 0.0) != 0.0 {
            self.notes.note("setting", "LS");
        }
        if num(el.attr("LnS"), 0.0) != 0.0 {
            self.notes.note("setting", "LnS");
        }
        let fnum = |i: usize| font.get(i).map_or(f64::NAN, |s| str_to_number(s));
        if fnum(4) >= 63.0 || fnum(5) > 0.0 {
            self.notes.note("boldtext", "");
        }
        Some(vec![Value::Object(e)])
    }

    fn picture_of(&mut self, el: &El, m: &M) -> Option<Vec<Value>> {
        let w = num(el.attr("W"), 0.0);
        let h = num(el.attr("H"), 0.0);
        let data: String = el.attr("Data").map(str::to_string).or_else(|| val(el, "Data")).unwrap_or_default().split(is_ws).collect();
        let bytes = if data.is_empty() { None } else { atob(&data) };
        let info = bytes.as_deref().and_then(sniff_image);
        let (Some(bytes), Some((mime, iw, ih))) = (bytes, info) else {
            self.notes.note("badpicture", "");
            return None;
        };
        if !(w > 0.0) || !(h > 0.0) {
            self.notes.note("badpicture", "");
            return None;
        }
        self.pics += 1;
        let ext = if mime == "image/jpeg" {
            "jpg".to_string()
        } else {
            mime.trim_start_matches("image/").chars().filter(char::is_ascii_lowercase).collect()
        };
        let ext = if ext.is_empty() { "png".to_string() } else { ext };
        let file = format!("laser-picture-{}.{}", hash(&data), ext);
        self.pictures.push(LbrnPicture {
            key: cc_cad::pictures::picture_key(&file),
            name: file.clone(),
            bytes,
            mime: mime.into(),
            w: iw,
            h: ih,
        });
        let o = at(m, -w / 2.0, -h / 2.0);
        let (fw, fh) = (f64::from(iw), f64::from(ih));
        let pic = json!({"file": file, "x": 0, "y": 0, "ux": m[0] * w / fw, "uy": m[1] * w / fw, "vx": m[2] * h / fh, "vy": m[3] * h / fh, "w": iw, "h": ih});
        let mj: Vec<String> = m.iter().map(|v| js::num_to_string(*v)).collect();
        let name =
            format!("*ILBRN{}-{}", hash(&format!("{}{}{} {}", data, mj.join(" "), js::num_to_string(w), js::num_to_string(h))), self.pics);
        self.blocks.push(picture_block_json(&name, &pic, None));
        for k in ["Gamma", "Contrast", "Brightness", "EnhanceAmount", "EnhanceRadius", "EnhanceDenoise"] {
            if let Some(v) = el.attr(k)
                && num(Some(v), 0.0) != if k == "Gamma" { 1.0 } else { 0.0 }
            {
                self.notes.note("setting", k);
            }
        }
        Some(vec![json!({"type": "insert", "block": name, "x": o.0, "y": o.1, "sx": 1, "sy": 1, "rot": 0})])
    }

    fn walk(&mut self, el: &El, parent: &M, groups: &[String], depth: usize) {
        if depth > MAX_DEPTH || {
            self.seen += 1;
            self.seen - 1 > MAX_SHAPES
        } {
            self.notes.note("toomany", "");
            return;
        }
        let ty = el.attr("Type");
        let m = mul(parent, &xform(el));
        if ty == Some("Group") {
            let Some(children) = el.kid("Children") else { return };
            self.counts[5] += 1;
            let mut g = groups.to_vec();
            g.push((self.group_name)(self.counts[5]));
            for c in &children.children {
                if c.name == "Shape" {
                    self.walk(c, &m, &g, depth + 1);
                }
            }
            return;
        }
        let li = self.layer_for(el);
        let (kind, objs): (usize, Option<Vec<Value>>) = match ty {
            Some("Rect") => {
                let o = rect_object(num(el.attr("W"), 0.0), num(el.attr("H"), 0.0), num(el.attr("Cr"), 0.0), &m);
                if num(el.attr("Cr"), 0.0) < 0.0 {
                    self.notes.note("inward", "");
                }
                (0, o.map(|o| vec![o]))
            }
            Some("Ellipse") => (1, ellipse_object(num(el.attr("Rx"), 0.0), num(el.attr("Ry"), 0.0), &m).map(|o| vec![o])),
            Some("Path") => (2, self.path_of(el, &m)),
            Some("Text") => (3, self.text_of(el, &m, parent)),
            Some("Bitmap") => (4, self.picture_of(el, &m)),
            other => {
                self.notes.note("shapetype", &clean(other.filter(|t| !t.is_empty()).unwrap_or("?"), 40));
                return;
            }
        };
        let kind_name = ["rect", "ellipse", "path", "text", "picture"].get(kind).copied().unwrap_or("");
        let objs = match objs {
            Some(o) if !o.is_empty() => o,
            _ => {
                self.notes.note("empty", kind_name);
                return;
            }
        };
        if let Some(c) = self.counts.get_mut(kind) {
            *c += 1;
        }
        self.shapes += 1;
        let lname = self.layers.layers.get(li).map(|l| l.name.clone()).unwrap_or_default();
        if !self.used.contains(&lname) {
            self.used.push(lname.clone());
        }
        for o in objs {
            let mut e = o.as_object().cloned().unwrap_or_default();
            e.insert("layer".into(), json!(lname));
            e.insert("color".into(), Value::Null);
            self.entities.push(Value::Object(with_groups(e, groups)));
        }
    }
}

/// `readLbrn(text, { hasFont, groupName })`: `has_font(family)` is `Some(false)` for a font that is known to be missing;
/// `group_name(n)` names the n-th group.
pub fn read_lbrn(text: &str, has_font: &dyn Fn(&str) -> Option<bool>, group_name: &dyn Fn(usize) -> String) -> Result<Lbrn, LbrnError> {
    let s = text.strip_prefix('\u{feff}').unwrap_or(text);
    if s.len() > MAX_TEXT && s.encode_utf16().count() > MAX_TEXT {
        return Err(LbrnError::Big);
    }
    let root = parse_xml_strict(s).ok_or(LbrnError::Read)?;
    if root.name != "LightBurnProject" {
        return Err(LbrnError::Kind);
    }
    if !complete(s) {
        return Err(LbrnError::Read);
    }
    let mut notes = Notes::default();
    let layers = read_layers(&root, &mut notes);
    let (mut vert_ids, mut prim_ids) = (HashMap::new(), HashMap::new());
    collect(&root, 0, &mut vert_ids, &mut prim_ids);
    let mut r = Reader {
        notes,
        layers,
        counts: [0; 6],
        entities: Vec::new(),
        blocks: Vec::new(),
        pictures: Vec::new(),
        used: Vec::new(),
        shapes: 0,
        seen: 0,
        pics: 0,
        vert_ids,
        prim_ids,
        has_font,
        group_name,
    };
    for el in &root.children {
        if el.name == "Shape" {
            r.walk(el, &ID, &[], 0);
        }
    }
    if root.children.iter().any(|c| c.name == "Notes" && !trim(c.attr("Notes").unwrap_or(&c.text)).is_empty()) {
        r.notes.note("notes", "");
    }
    if root.children.iter().any(|c| c.name == "VariableText") {
        r.notes.note("vartext", "");
    }
    let mut layers = std::mem::take(&mut r.layers.layers);
    layers.sort_by_key(|l| l.index);
    let jl: Vec<Value> = layers
        .iter()
        .map(|l| {
            let mut o = Map::new();
            o.insert("name".into(), json!(l.name));
            for (k, v) in &l.op {
                o.insert(k.clone(), v.clone());
            }
            Value::Object(o)
        })
        .collect();
    let mut job = Map::new();
    job.insert("format".into(), json!("cadcraft-laser"));
    job.insert("version".into(), json!(1));
    job.insert("layers".into(), Value::Array(jl));
    job.insert("origin".into(), json!("job"));
    let mut distinct: Vec<f64> = Vec::new();
    for l in &layers {
        if !distinct.contains(&l.priority) {
            distinct.push(l.priority);
        }
    }
    if distinct.len() > 1 {
        let mut ord: Vec<&LbrnLayer> = layers.iter().collect();
        ord.sort_by(|a, b| a.priority.partial_cmp(&b.priority).unwrap_or(std::cmp::Ordering::Equal).then(a.index.cmp(&b.index)));
        job.insert("order".into(), Value::Array(ord.iter().map(|l| json!(l.name)).collect()));
    }
    Ok(Lbrn {
        format_version: root.attr("FormatVersion").unwrap_or("").to_string(),
        layers,
        job: Value::Object(job),
        entities: r.entities,
        blocks: r.blocks,
        pictures: r.pictures,
        shapes: r.shapes,
        used: r.used,
        counts: r.counts,
        skipped: r.notes.list,
    })
}

/// `lbrnDrawing(data)`: the result as `Doc::load` input: a new drawing in millimeters.
pub fn lbrn_drawing(data: &Lbrn) -> Value {
    json!({
        "layers": data.layers.iter().map(|l| json!({"name": l.name, "color": l.color})).collect::<Vec<_>>(),
        "entities": data.entities,
        "blocks": data.blocks,
        "pictures": data.pictures.iter().map(|p| json!({"key": p.key, "name": p.name, "mime": p.mime, "w": p.w, "h": p.h, "bytes": p.bytes.len()})).collect::<Vec<_>>(),
        "laser": data.job,
        "meta": {"units": "millimeters", "askName": true},
    })
}
