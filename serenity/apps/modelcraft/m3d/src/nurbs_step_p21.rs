//! nurbs/step.js lines 508-816 (0.17.0): the Part 21 reader (`parseP21`), the knots other writers use (`clampH`, `reseam`,
//! `impliedKnots`) and a face's bounds as trim loops (`trimFromLoops`). `nurbs_step_read` stands on it.

use std::collections::HashMap;

use crate::js;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_step::{MAX_BYTES, MAX_ENTITIES};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as tr, Fail, FailVar, Trim};

type P3 = [f64; 3];

/// A parameter of a Part 21 entity: `$` and `*` are `Null`.
#[derive(Clone, Debug, PartialEq)]
pub enum Pv {
    Null,
    Num(f64),
    Str(String),
    Ref(i64),
    Enum(String),
    /// `NAME(value)`: a typed parameter.
    Typed(String, Box<Pv>),
    List(Vec<Pv>),
}

/// The JS `undefined` / `null` a missing parameter reads as.
pub static NULL: Pv = Pv::Null;

impl Pv {
    pub fn as_ref(&self) -> Option<i64> {
        if let Pv::Ref(r) = self { Some(*r) } else { None }
    }
    /// `x && x.enum === name`.
    pub fn is_enum(&self, name: &str) -> bool {
        matches!(self, Pv::Enum(e) if e == name)
    }
    pub fn list(&self) -> Option<&[Pv]> {
        if let Pv::List(l) = self { Some(l) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let Pv::Str(s) = self { Some(s) } else { None }
    }
    pub fn enum_name(&self) -> Option<&str> {
        if let Pv::Enum(s) = self { Some(s) } else { None }
    }
    /// `num(x)`: a number, or the value of a typed one, else NaN.
    pub fn num(&self) -> f64 {
        match self {
            Pv::Num(x) => *x,
            Pv::Typed(_, v) => {
                if let Pv::Num(x) = **v {
                    x
                } else {
                    f64::NAN
                }
            }
            _ => f64::NAN,
        }
    }
}

/// `params[i]`, `$` when it is not there.
pub fn at(p: &[Pv], i: usize) -> &Pv {
    p.get(i).unwrap_or(&NULL)
}

/// One part of a complex instance `(A(...)B(...))`.
#[derive(Clone, Debug)]
pub struct Part {
    pub ty: String,
    pub params: Vec<Pv>,
}

/// An entity of the file: `{ type, params }`, or (`parts` set, `ty` empty) a complex instance.
#[derive(Clone, Debug)]
pub struct Ent {
    pub ty: String,
    pub params: Vec<Pv>,
    pub parts: Option<Vec<Part>>,
}

impl Ent {
    /// `part(e, type)` of the reader: the parameters of the part of that type (a simple entity is its own part).
    pub fn part(&self, ty: &str) -> Option<&[Pv]> {
        match &self.parts {
            Some(ps) => ps.iter().find(|p| p.ty == ty).map(|p| p.params.as_slice()),
            None => (self.ty == ty).then_some(self.params.as_slice()),
        }
    }
    pub fn p(&self, i: usize) -> &Pv {
        at(&self.params, i)
    }
}

fn syntax() -> Fail {
    Fail::new("nurbs.err.step_syntax")
}

/// `decodeStr(s)`: `''`, `\X2\...\X0\`, `\X4\...\X0\` and `\\` as Part 21 writes them.
pub fn decode_str(s: &str) -> Option<String> {
    let s = s.replace("''", "'");
    let hexv = |h: &[u8]| -> Option<u32> {
        let mut x = 0u32;
        for &d in h {
            x = x.checked_mul(16)? + (d as char).to_digit(16)?;
        }
        Some(x)
    };
    // \X2\ (4 hex digits each) / \X4\ (8 each) ... \X0\
    let run = |text: &str, tag: &str, width: usize| -> Option<String> {
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut i = 0usize;
        let mut last = 0usize;
        while i < bytes.len() {
            let at_tag = bytes.get(i) == Some(&b'\\')
                && bytes.get(i + 1).is_some_and(|x| x.eq_ignore_ascii_case(&tag.as_bytes()[0]))
                && bytes.get(i + 2) == Some(&tag.as_bytes()[1])
                && bytes.get(i + 3) == Some(&b'\\');
            if at_tag {
                let mut j = i + 4;
                while bytes.get(j).is_some_and(|x| x.is_ascii_hexdigit()) {
                    j += 1;
                }
                let digits = j - (i + 4);
                let end_ok = bytes.get(j) == Some(&b'\\')
                    && bytes.get(j + 1).is_some_and(|x| x.eq_ignore_ascii_case(&b'X'))
                    && bytes.get(j + 2) == Some(&b'0')
                    && bytes.get(j + 3) == Some(&b'\\');
                // the regex takes (?:[0-9A-F]{w})+ : a whole number of groups, then \X0\
                if end_ok && digits >= width && digits % width == 0 {
                    out.push_str(text.get(last..i)?);
                    let mut u16s: Vec<u16> = Vec::new();
                    let mut chars = String::new();
                    for g in bytes.get(i + 4..j)?.chunks(width) {
                        let v = hexv(g)?;
                        if width == 4 {
                            u16s.push(v as u16);
                        } else {
                            chars.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                            if v > 0x10FFFF {
                                return None; // String.fromCodePoint throws RangeError
                            }
                        }
                    }
                    if width == 4 {
                        out.push_str(&String::from_utf16_lossy(&u16s));
                    } else {
                        out.push_str(&chars);
                    }
                    i = j + 4;
                    last = i;
                    continue;
                }
            }
            i += 1;
        }
        out.push_str(text.get(last..)?);
        Some(out)
    };
    let s = run(&s, "X2", 4)?;
    let s = run(&s, "X4", 8)?;
    Some(s.replace("\\\\", "\\"))
}

const MAX_NEST: usize = 4000;

fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

/// The length of the JS `\s` character at byte `i` (0 when there is none).
fn ws_at(t: &str, i: usize) -> usize {
    match t.as_bytes().get(i) {
        Some(b) if b.is_ascii() => usize::from(matches!(b, b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ')),
        Some(_) => t.get(i..).and_then(|r| r.chars().next()).map_or(0, |ch| if js::is_ws(ch) { ch.len_utf8() } else { 0 }),
        None => 0,
    }
}
fn skip_ws(t: &str, mut i: usize) -> usize {
    loop {
        let n = ws_at(t, i);
        if n == 0 {
            return i;
        }
        i += n;
    }
}

/// Parameters of one entity body `(...)`, from position i; returns the list and the next index. `Err`: the JS `step_syntax`
/// (or a RangeError: the entity is skipped).
fn parse_list(t: &str, mut i: usize, depth: usize) -> Result<(Vec<Pv>, usize), Fail> {
    let b = t.as_bytes();
    let mut out: Vec<Pv> = Vec::new();
    if depth > MAX_NEST || b.get(i) != Some(&b'(') {
        return Err(syntax());
    }
    i += 1;
    loop {
        while matches!(b.get(i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            i += 1;
        }
        let Some(&ch) = b.get(i) else { return Err(syntax()) };
        match ch {
            b')' => return Ok((out, i + 1)),
            b',' => i += 1,
            b'(' => {
                let (v, j) = parse_list(t, i, depth + 1)?;
                out.push(Pv::List(v));
                i = j;
            }
            b'\'' => {
                let mut j = i + 1;
                let mut sacc = String::new();
                loop {
                    let k = t.get(j..).and_then(|r| r.find('\'')).map(|x| x + j).ok_or_else(syntax)?;
                    if b.get(k + 1) == Some(&b'\'') {
                        sacc.push_str(t.get(j..k + 2).ok_or_else(syntax)?);
                        j = k + 2;
                        continue;
                    }
                    sacc.push_str(t.get(j..k).ok_or_else(syntax)?);
                    i = k + 1;
                    break;
                }
                out.push(Pv::Str(decode_str(&sacc).ok_or_else(syntax)?));
            }
            b'#' => {
                let mut j = i + 1;
                while b.get(j).is_some_and(|x| is_digit(*x)) {
                    j += 1;
                }
                let n = if j == i + 1 { 0.0 } else { js::str_num(t.get(i + 1..j).ok_or_else(syntax)?) };
                out.push(Pv::Ref(n as i64));
                i = j;
            }
            b'.' => {
                let k = t.get(i + 1..).and_then(|r| r.find('.')).map(|x| x + i + 1).ok_or_else(syntax)?;
                out.push(Pv::Enum(t.get(i + 1..k).ok_or_else(syntax)?.to_string()));
                i = k + 1;
            }
            b'$' | b'*' => {
                out.push(Pv::Null);
                i += 1;
            }
            b'0'..=b'9' | b'-' | b'+' => {
                let mut j = i + 1;
                while b.get(j).is_some_and(|x| matches!(x, b'0'..=b'9' | b'.' | b'E' | b'e' | b'D' | b'd' | b'+' | b'-')) {
                    j += 1;
                }
                let txt = t.get(i..j).ok_or_else(syntax)?;
                // .replace(/[Dd]/, 'E'): the first one only
                let txt = match txt.find(['D', 'd']) {
                    Some(p) => format!("{}E{}", &txt[..p], &txt[p + 1..]),
                    None => txt.to_string(),
                };
                out.push(Pv::Num(js::str_num(&txt)));
                i = j;
            }
            x if x.is_ascii_alphabetic() || x == b'_' => {
                let mut j = i;
                while b.get(j).is_some_and(|x| x.is_ascii_alphanumeric() || *x == b'_') {
                    j += 1;
                }
                let (v, k) = parse_list(t, j, depth + 1)?;
                let name = t.get(i..j).ok_or_else(syntax)?.to_uppercase();
                out.push(Pv::Typed(name, Box::new(v.into_iter().next().unwrap_or(Pv::Null))));
                i = k;
            }
            _ => return Err(syntax()),
        }
    }
}

fn word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The entities of a file by id, with the order they first came in (a JS `Map`).
#[derive(Clone, Debug, Default)]
pub struct P21 {
    pub ents: HashMap<i64, Ent>,
    pub order: Vec<i64>,
}

/// `parseP21(text)`: the entities by id (the small Part 21 reader `readStep` uses; capped).
pub fn parse_p21(text: &str) -> Result<P21, Fail> {
    if text.len() > MAX_BYTES && text.encode_utf16().count() > MAX_BYTES {
        return Err(Fail::new("nurbs.err.too_big"));
    }
    // /^\s*ISO-10303-21;/
    let st = skip_ws(text, 0);
    if !text.get(st..).is_some_and(|r| r.starts_with("ISO-10303-21;")) {
        return Err(Fail::new("nurbs.err.step_not"));
    }
    // t = text without /* ... */ comments
    let t_owned: String;
    let t: &str = if text.contains("/*") {
        let mut o = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(p) = rest.find("/*") {
            match rest.get(p + 2..).and_then(|r| r.find("*/")) {
                Some(q) => {
                    o.push_str(&rest[..p]);
                    rest = &rest[p + 2 + q + 2..];
                }
                None => break,
            }
        }
        o.push_str(rest);
        t_owned = o;
        &t_owned
    } else {
        text
    };
    let tb = t.as_bytes();
    // t.search(/\bDATA\b[^;]*;/)
    let mut data_at: Option<usize> = None;
    let mut from = 0usize;
    while let Some(p) = t.get(from..).and_then(|r| r.find("DATA")).map(|x| x + from) {
        let before_ok = p == 0 || !tb.get(p - 1).is_some_and(|b| word_char(*b));
        let after_ok = !tb.get(p + 4).is_some_and(|b| word_char(*b));
        if before_ok && after_ok {
            if t.get(p + 4..).is_some_and(|r| r.contains(';')) {
                data_at = Some(p);
            }
            break;
        }
        from = p + 1;
    }
    let Some(data_at) = data_at else { return Err(Fail::new("nurbs.err.step_not")) };
    let mut ents: HashMap<i64, Ent> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    let mut last_index = data_at;
    // /#(\d+)\s*=\s*/g
    'outer: loop {
        let mut m: Option<(i64, usize)> = None;
        let mut p = last_index;
        while let Some(h) = t.get(p..).and_then(|r| r.find('#')).map(|x| x + p) {
            let mut j = h + 1;
            while tb.get(j).is_some_and(|b| is_digit(*b)) {
                j += 1;
            }
            if j > h + 1 {
                let k = skip_ws(t, j);
                if tb.get(k) == Some(&b'=') {
                    let e = skip_ws(t, k + 1);
                    m = Some((js::str_num(&t[h + 1..j]) as i64, e));
                    break;
                }
            }
            p = h + 1;
        }
        let Some((id, mut i)) = m else { break 'outer };
        if ents.len() >= MAX_ENTITIES {
            return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(MAX_ENTITIES as f64))]));
        }
        let mut one = || -> Result<Ent, Fail> {
            if tb.get(i) == Some(&b'(') {
                // complex instance: (A(...)B(...)...)
                i += 1;
                let mut parts: Vec<Part> = Vec::new();
                loop {
                    i = skip_ws(t, i);
                    if i >= t.len() {
                        return Err(syntax());
                    }
                    if tb.get(i) == Some(&b')') {
                        i += 1;
                        break;
                    }
                    let mut j = i;
                    while tb.get(j).is_some_and(|b| word_char(*b)) {
                        j += 1;
                    }
                    let pname = t[i..j].to_uppercase();
                    j = skip_ws(t, j);
                    let (params, k) = parse_list(t, j, 0)?;
                    parts.push(Part { ty: pname, params });
                    i = k;
                }
                Ok(Ent { ty: String::new(), params: Vec::new(), parts: Some(parts) })
            } else {
                let mut j = i;
                while tb.get(j).is_some_and(|b| word_char(*b)) {
                    j += 1;
                }
                let ty = t[i..j].to_uppercase();
                j = skip_ws(t, j);
                let (params, k) = parse_list(t, j, 0)?;
                i = k;
                Ok(Ent { ty, params, parts: None })
            }
        };
        if let Ok(e) = one() {
            if ents.insert(id, e).is_none() {
                order.push(id);
            }
        }
        last_index = match t.get(i..).and_then(|r| r.find(';')) {
            Some(q) => i + q + 1,
            None => t.len(),
        };
    }
    Ok(P21 { ents, order })
}

// ------------------------------------------------------------------------------------------------ knots other writers use

type H4 = [f64; 4];
/// A knot vector with its homogeneous control points.
pub struct Raw {
    pub u: Vec<f64>,
    pub pw: Vec<H4>,
}

/// Boehm's knot insertion on homogeneous control points with no assumption about the ends of the knot vector.
fn insert_raw_h(p: usize, u: &[f64], pw: &[H4], x: f64, k: usize, s0: usize, r: usize) -> Option<Raw> {
    let n = pw.len().checked_sub(1)?;
    let mp = n + p + 1;
    let mut uq = vec![0.0f64; mp + r + 1];
    let mut qw = vec![[0.0f64; 4]; n + r + 1];
    let mut rw: Vec<H4> = vec![[0.0; 4]; p + 1];
    for i in 0..=k {
        *uq.get_mut(i)? = *u.get(i)?;
    }
    for i in 1..=r {
        *uq.get_mut(k + i)? = x;
    }
    for i in k + 1..=mp {
        *uq.get_mut(i + r)? = *u.get(i)?;
    }
    for i in 0..=k.checked_sub(p)? {
        *qw.get_mut(i)? = *pw.get(i)?;
    }
    for i in k.checked_sub(s0)?..=n {
        *qw.get_mut(i + r)? = *pw.get(i)?;
    }
    for i in 0..=p.checked_sub(s0)? {
        *rw.get_mut(i)? = *pw.get(k + i - p)?;
    }
    let mut l = 0usize;
    for j in 1..=r {
        l = k + j - p;
        let lim = (p as i64) - (j as i64) - (s0 as i64);
        let mut i = 0i64;
        while i <= lim {
            let iu = i as usize;
            let al = (x - u.get(l + iu).copied()?) / (u.get(iu + k + 1).copied()? - u.get(l + iu).copied()?);
            let a = *rw.get(iu + 1)?;
            let b = *rw.get(iu)?;
            let mut nw = [0.0; 4];
            for q in 0..4 {
                nw[q] = al * a[q] + (1.0 - al) * b[q];
            }
            *rw.get_mut(iu)? = nw;
            i += 1;
        }
        *qw.get_mut(l)? = *rw.first()?;
        let at = (k + r).checked_sub(j + s0)?;
        let src = p.checked_sub(j + s0)?;
        *qw.get_mut(at)? = *rw.get(src)?;
    }
    let mut i = l + 1;
    while i < k.checked_sub(s0)? {
        *qw.get_mut(i)? = *rw.get(i - l)?;
        i += 1;
    }
    Some(Raw { u: uq, pw: qw })
}

/// The start of a knot vector clamped (p + 1 equal knots at the start of the domain U[p]): the same curve on the same domain.
fn clamp_start_h(p: usize, u: &[f64], pw: &[H4]) -> Option<Raw> {
    let n = pw.len().checked_sub(1)?;
    let a = *u.get(p)?;
    if *u.first()? == a {
        return Some(Raw { u: u.to_vec(), pw: pw.to_vec() });
    }
    let mut k = p;
    while k < n && *u.get(k + 1)? <= a {
        k += 1;
    }
    if !(*u.get(k + 1)? > a) {
        return None;
    }
    let mut s0 = 0usize;
    for x in u.iter().take(k + 1) {
        if *x == a {
            s0 += 1;
        }
    }
    let r = p.saturating_sub(s0);
    let g = if r > 0 { insert_raw_h(p, u, pw, a, k, s0, r)? } else { Raw { u: u.to_vec(), pw: pw.to_vec() } };
    let i0 = k + 1 - s0;
    let m = s0 + r;
    if m > p {
        let from = i0 + m - p - 1;
        return Some(Raw { u: g.u.get(from..)?.to_vec(), pw: g.pw.get(from..)?.to_vec() });
    }
    let mut uu = vec![a];
    uu.extend_from_slice(g.u.get(i0..)?);
    Some(Raw { u: uu, pw: g.pw.get(i0.checked_sub(1)?..)?.to_vec() })
}

/// A periodic or otherwise unclamped B-spline as the clamped curve cc-nurbs keeps, on the same domain: knot insertion only.
pub fn clamp_h(p: usize, u: &[f64], pw: &[H4]) -> Option<Raw> {
    if u.len() != pw.len() + p + 1 || pw.len() < p + 1 {
        return None;
    }
    for i in 1..u.len() {
        if !(u[i] >= u[i - 1]) {
            return None;
        }
    }
    let mut g = Raw { u: u.to_vec(), pw: pw.to_vec() };
    if u[0] != u[p] {
        g = clamp_start_h(p, &g.u, &g.pw)?;
    }
    let n = g.u.len();
    if g.u[n - 1] != g.u[n - 1 - p] {
        let mut ru: Vec<f64> = g.u.iter().map(|x| -x).collect();
        ru.reverse();
        let mut rp = g.pw.clone();
        rp.reverse();
        let back = clamp_start_h(p, &ru, &rp)?;
        let mut bu: Vec<f64> = back.u.iter().map(|x| -x).collect();
        bu.reverse();
        let mut bp = back.pw;
        bp.reverse();
        g = Raw { u: bu, pw: bp };
    }
    Some(g)
}

pub fn clamped_already(p: usize, u: &[f64]) -> bool {
    u.len() > p && u[0] == u[p] && u[u.len() - 1] == u[u.len() - 1 - p]
}

/// The knot vector of the B-spline subtypes that carry none (ISO 10303-42): UNIFORM, QUASI_UNIFORM, BEZIER.
pub fn implied_knots(kind: &str, p: usize, count: usize) -> Option<Vec<f64>> {
    match kind {
        "UNIFORM" => Some((0..count + p + 1).map(|i| i as f64 - p as f64).collect()),
        "QUASI_UNIFORM" => {
            let mut u = Vec::new();
            u.extend(std::iter::repeat_n(0.0, p + 1));
            for i in 1..count.saturating_sub(p) {
                u.push(i as f64);
            }
            for _ in 0..=p {
                u.push(count as f64 - p as f64);
            }
            Some(u)
        }
        "BEZIER" => {
            if p < 1 || count == 0 || (count - 1) % p != 0 {
                return None;
            }
            let pieces = (count - 1) / p;
            let mut u = vec![0.0];
            for i in 0..pieces {
                for _ in 0..p {
                    u.push(i as f64);
                }
            }
            u.push(pieces as f64);
            for _ in 0..p {
                u.push(pieces as f64);
            }
            Some(u)
        }
        _ => None,
    }
}

/// A closed curve started somewhere else: the piece from u0 to the end, then the piece from the start to u0, as one curve.
pub fn reseam(cv: &Curve, u0: f64) -> Option<Curve> {
    let (a, b) = c::domain(cv);
    let p = cv.deg;
    if !(u0 > a + 1e-9 * (b - a) && u0 < b - 1e-9 * (b - a)) {
        return None;
    }
    let (b2, a2) = c::split(cv, u0).ok()?;
    let wa = a2.w.as_ref().and_then(|w| w.last().copied()).unwrap_or(1.0);
    let wb = b2.w.as_ref().and_then(|w| w.first().copied()).unwrap_or(1.0);
    let la = *a2.cvs.last()?;
    let fb = *b2.cvs.first()?;
    let d = [la[0] - fb[0], la[1] - fb[1], la[2] - fb[2]];
    let dd = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let lb = (fb[0] * fb[0] + fb[1] * fb[1] + fb[2] * fb[2]).sqrt();
    if dd > 1e-9 * (1.0 + lb) || (wa - wb).abs() > 1e-12 * wa {
        return None;
    }
    let mut knots: Vec<f64> = a2.knots[..a2.knots.len() - 1].to_vec();
    knots.extend(b2.knots.iter().skip(p + 1).map(|x| x + (b - a)));
    let mut cvs = a2.cvs.clone();
    cvs.extend(b2.cvs.iter().skip(1).copied());
    let w = if a2.w.is_some() || b2.w.is_some() {
        let mut w: Vec<f64> = a2.w.clone().unwrap_or_else(|| vec![1.0; a2.cvs.len()]);
        w.extend(b2.w.clone().unwrap_or_else(|| vec![1.0; b2.cvs.len()]).into_iter().skip(1));
        Some(w)
    } else {
        None
    };
    c::clean_curve(p as i64, &knots, &cvs, w.as_deref(), c::MAX_CVS, c::MAX_DEG).ok()
}

// ------------------------------------------------------------------------------------------------ trimFromLoops

/// How many faces one STEP file may hold when it is read.
pub const MAX_STEP_FACES: usize = 400000;
/// How far a face's two measures may be apart beyond the triangle error (a share of its area).
pub const CHECK_REL: f64 = 2e-5;

/// One bound handed to [`trim_from_loops`]: the loop's points in space (in the way the bound goes), whether it runs the other way
/// round, and whether it is the outer bound.
#[derive(Clone, Debug)]
pub struct Bound {
    pub pts3: Vec<P3>,
    pub reverse: bool,
    pub outer: bool,
}

/// A patch's own (u, v) of a point in closed form: `(u, v, d)`; `flat`: a plane's, which neither closes nor has a pinched side.
pub struct UvOf<'a> {
    pub f: &'a dyn Fn(P3) -> (f64, f64, f64),
    pub flat: bool,
}

/// What [`trim_from_loops`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum TrimOut {
    /// `null`
    None,
    /// `REST`: every bound runs the other way round on a patch that does not close: the face is the rest of a larger surface.
    Rest,
    Trim(Trim),
}

fn d3(a: P3, b: P3) -> f64 {
    js::hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}

struct Rim {
    l: Vec<[f64; 2]>,
    k: usize,
    dir: f64,
    reverse: bool,
}
struct Lp {
    l: Vec<[f64; 2]>,
    outer: bool,
}

fn unwrap_x(x: f64, prev: Option<f64>, lo: f64, hi: f64, wraps: bool) -> f64 {
    match prev {
        Some(pv) if wraps => x + js::round((pv - x) / (hi - lo)) * (hi - lo),
        _ => x,
    }
}

fn area_of(l: &[[f64; 2]]) -> f64 {
    let mut a2 = 0.0;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        a2 += p[0] * q[1] - q[0] * p[1];
    }
    (a2 / 2.0).abs()
}
fn signed(l: &[[f64; 2]]) -> f64 {
    let mut a2 = 0.0;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        a2 += p[0] * q[1] - q[0] * p[1];
    }
    a2 / 2.0
}

/// `trimFromLoops(surf, list, uvOf, side)`: a face's bounds as trim loops in (u, v). Each point is projected on the surface; a
/// boundary that is the patch's own edge, or not on the surface, is not a trim.
pub fn trim_from_loops(surf: &Surface, list: &[Bound], uv_of: Option<&UvOf>, side: i32) -> Result<TrimOut, Fail> {
    let size = s::size(surf);
    let (ua, ub) = s::domain_u(surf);
    let (va, vb) = s::domain_v(surf);
    let meets = |f: &dyn Fn(f64) -> f64| [0.0, 0.37, 0.71, 1.0].iter().all(|x| f(*x) < 1e-9 * size);
    let flat = uv_of.is_some_and(|u| u.flat);
    let wrap_u = !flat && meets(&|x| d3(s::point(surf, ua, va + (vb - va) * x), s::point(surf, ub, va + (vb - va) * x)));
    let wrap_v = !flat && meets(&|x| d3(s::point(surf, ua + (ub - ua) * x, va), s::point(surf, ua + (ub - ua) * x, vb)));
    let mut loops: Vec<Lp> = Vec::new();
    let mut rims: Vec<Rim> = Vec::new();
    // the patch's pinched sides: (point, free parameter (0 = u, 1 = v), the other one's value)
    let mut poles: Vec<(P3, usize, f64)> = Vec::new();
    if !flat {
        let pinched = |f: &dyn Fn(f64) -> P3| -> Option<P3> {
            let a = f(0.11);
            let b = f(0.5);
            let cc = f(0.93);
            if d3(a, b) <= 1e-9 * size && d3(b, cc) <= 1e-9 * size { Some(b) } else { None }
        };
        let pu = |u: f64| pinched(&|x| s::point(surf, u, va + (vb - va) * x));
        let pv = |v: f64| pinched(&|x| s::point(surf, ua + (ub - ua) * x, v));
        for (p, free, at0) in [(pu(ua), 1usize, ua), (pu(ub), 1, ub), (pv(va), 0, va), (pv(vb), 0, vb)] {
            if let Some(p) = p {
                poles.push((p, free, at0));
            }
        }
    }
    for bd in list {
        let mut l: Vec<[f64; 2]> = Vec::new();
        let mut uv0: Option<(f64, f64)> = None;
        let mut off_surface = false;
        let mut via_pole = false;
        let mut raw: Vec<[f64; 2]> = Vec::new();
        let mut free: Vec<i32> = Vec::new();
        for q in &bd.pts3 {
            if let Some(pl) = poles.iter().find(|o| d3(*q, o.0) <= 1e-7 * size) {
                let mut uv = [0.0, 0.0];
                uv[1 - pl.1] = pl.2;
                raw.push(uv);
                free.push(pl.1 as i32);
                continue;
            }
            let (ru, rv, d) = if let Some(f) = uv_of {
                (f.f)(*q)
            } else {
                let r = s::closest_point(surf, *q, uv0);
                if uv0.is_some() && r.3 > 1e-4 * size {
                    let r2 = s::closest_point(surf, *q, None);
                    (r2.0, r2.1, r2.3)
                } else {
                    (r.0, r.1, r.3)
                }
            };
            if d > 1e-4 * size {
                off_surface = true;
                break;
            }
            uv0 = Some((ru, rv));
            raw.push([ru, rv]);
            free.push(-1);
        }
        let n0 = raw.len();
        let from = free.iter().position(|x| *x < 0);
        if let (false, Some(from)) = (off_surface, from) {
            let mut marks: Vec<i32> = Vec::new();
            let mut lift: Option<[f64; 2]> = None;
            for i in 0..n0 {
                let j = (from + i) % n0;
                let p = raw[j];
                let fr = free[j];
                let after = i > 0 && marks[i - 1] >= 0;
                let mut now = if after {
                    p
                } else {
                    [unwrap_x(p[0], lift.map(|x| x[0]), ua, ub, wrap_u), unwrap_x(p[1], lift.map(|x| x[1]), va, vb, wrap_v)]
                };
                if fr >= 0 {
                    if let Some(lf) = lift {
                        now[fr as usize] = lf[fr as usize];
                    }
                }
                lift = Some(now);
                l.push(now);
                marks.push(fr);
            }
            if marks.iter().any(|x| *x >= 0) {
                via_pole = true;
                let mut out: Vec<[f64; 2]> = Vec::new();
                for i in 0..l.len() {
                    out.push(l[i]);
                    let fr = marks[i];
                    if fr < 0 {
                        continue;
                    }
                    let fr = fr as usize;
                    let mut k = (i + 1) % l.len();
                    while marks[k] >= 0 && k != i {
                        k = (k + 1) % l.len();
                    }
                    let nx = l[k];
                    let mut b = l[i];
                    b[fr] = nx[fr];
                    if (b[fr] - l[i][fr]).abs() > 1e-12 * (if fr == 1 { vb - va } else { ub - ua }) {
                        out.push(b);
                    }
                }
                l = out;
            }
        } else if !off_surface {
            off_surface = true; // every point on a pole: no bound
        }
        // a bound that goes once ROUND a closed direction does not close in (u, v): it is kept as it is, for the band below
        let round = |l: &Vec<[f64; 2]>, k: usize, lo: f64, hi: f64, wraps: bool| -> f64 {
            if !wraps || l.len() < 3 || via_pole {
                return 0.0;
            }
            let w = unwrap_x(l[0][k], Some(l[l.len() - 1][k]), lo, hi, true) - l[0][k];
            if ((w.abs()) - (hi - lo)).abs() < 1e-6 * (hi - lo) { js::sign(w) } else { 0.0 }
        };
        let ru = if off_surface { 0.0 } else { round(&l, 0, ua, ub, wrap_u) };
        let rv = if off_surface { 0.0 } else { round(&l, 1, va, vb, wrap_v) };
        if ru != 0.0 || rv != 0.0 {
            if ru != 0.0 && rv != 0.0 {
                return Ok(TrimOut::None);
            }
            rims.push(Rim { l, k: if ru != 0.0 { 0 } else { 1 }, dir: if ru != 0.0 { ru } else { rv }, reverse: bd.reverse });
            continue;
        }
        let into = |l: &mut Vec<[f64; 2]>, k: usize, lo: f64, hi: f64, wraps: bool| {
            if !wraps || l.is_empty() {
                return;
            }
            let mut mn = f64::INFINITY;
            let mut mx = f64::NEG_INFINITY;
            for p in l.iter() {
                if p[k] < mn {
                    mn = p[k];
                }
                if p[k] > mx {
                    mx = p[k];
                }
            }
            let pp = hi - lo;
            if mx - mn > pp * (1.0 + 1e-9) {
                return;
            }
            let shift = ((lo - mn) / pp - 1e-9).ceil() * pp;
            for p in l.iter_mut() {
                p[k] = js::min(hi, js::max(lo, p[k] + shift));
            }
        };
        into(&mut l, 0, ua, ub, wrap_u);
        into(&mut l, 1, va, vb, wrap_v);
        if off_surface {
            continue;
        }
        if bd.reverse {
            l.reverse();
        }
        loops.push(Lp { l, outer: bd.outer });
    }
    let mut band: Option<Vec<[f64; 2]>> = None;
    if !rims.is_empty() {
        let k = rims[0].k;
        let (lo, hi) = if k == 1 { (va, vb) } else { (ua, ub) };
        let pp = hi - lo;
        let o = 1 - k;
        let (olo, ohi) = if o == 1 { (va, vb) } else { (ua, ub) };
        let on_edge = |r: &Rim| {
            r.l.iter().all(|p| (p[o] - olo).abs() < 1e-7 * (ohi - olo)) || r.l.iter().all(|p| (p[o] - ohi).abs() < 1e-7 * (ohi - olo))
        };
        let inner = rims.iter().filter(|r| !on_edge(r)).count();
        if inner == 1 && rims.len() == 1 && side != 0 {
            let r = &rims[0];
            let run = (if r.reverse { -r.dir } else { r.dir }) * side as f64;
            let high = (k == 0) == (run > 0.0);
            let at0 = if high { ohi } else { olo };
            let mut e2: Vec<[f64; 2]> = Vec::new();
            for i in 0..8 {
                let mut q = [0.0, 0.0];
                q[k] = lo + pp * i as f64 / 8.0;
                q[o] = at0;
                e2.push(q);
            }
            rims.push(Rim { l: e2, k, dir: 1.0, reverse: false });
        }
        if inner > 0 && (rims.len() != 2 || rims.iter().any(|r| r.k != k)) {
            return Ok(TrimOut::None);
        }
        if inner > 0 {
            let mut laid: Vec<Vec<[f64; 2]>> = Vec::new();
            for r in &rims {
                let mut q: Vec<[f64; 2]> = if r.dir < 0.0 { r.l.iter().rev().copied().collect() } else { r.l.clone() };
                let n = q.len();
                if n == 0 {
                    return Ok(TrimOut::None);
                }
                let base = ((q[0][k] - lo) / pp + 1e-12).floor() * pp;
                for p in q.iter_mut() {
                    p[k] -= base;
                }
                let mut out: Vec<[f64; 2]> = Vec::new();
                let mut cut: i64 = -1;
                for (i, p) in q.iter().enumerate() {
                    if p[k] >= hi && cut < 0 {
                        cut = i as i64;
                    }
                }
                let at_fn = |a: [f64; 2], b: [f64; 2]| -> [f64; 2] {
                    let dd = b[k] - a[k];
                    let t = (hi - a[k]) / (if dd == 0.0 || dd.is_nan() { 1.0 } else { dd });
                    let mut qq = [0.0, 0.0];
                    qq[k] = hi;
                    qq[o] = a[o] + (b[o] - a[o]) * js::min(1.0, js::max(0.0, t));
                    qq
                };
                let mut first = q[0];
                first[k] += pp;
                let a_pt = if cut < 0 { q[n - 1] } else { q[(cut as usize).saturating_sub(1)] };
                let b_pt = if cut < 0 {
                    first
                } else if cut == 0 {
                    q[0]
                } else {
                    q[cut as usize]
                };
                let x = if cut == 0 { q[0] } else { at_fn(a_pt, b_pt) };
                let mut x0 = x;
                x0[k] = lo;
                out.push(x0);
                if cut >= 0 {
                    for p in q.iter().skip(cut as usize) {
                        let mut qq = *p;
                        qq[k] -= pp;
                        if qq[k] > lo + 1e-12 * pp {
                            out.push(qq);
                        }
                    }
                }
                let upto = if cut < 0 { n } else { cut as usize };
                for p in q.iter().take(upto) {
                    out.push(*p);
                }
                out.push(x);
                laid.push(
                    out.into_iter()
                        .map(|p| {
                            let mut qq = p;
                            qq[k] = js::min(hi, js::max(lo, qq[k]));
                            qq[o] = js::min(ohi, js::max(olo, qq[o]));
                            qq
                        })
                        .collect(),
                );
            }
            let mut b = laid[0].clone();
            b.extend(laid[1].iter().rev().copied());
            band = Some(b);
        }
    }
    if loops.is_empty() && band.is_none() {
        return Ok(TrimOut::None);
    }
    let mut outer: Option<Vec<[f64; 2]>> = None;
    let mut holes: Vec<Vec<[f64; 2]>> = Vec::new();
    let full = (ub - ua) * (if va == vb { 0.0 } else { vb - va });
    // with no outer bound named, the loop that encloses the most is the outer one
    if band.is_none() && !(side != 0 && (wrap_u || wrap_v)) && !loops.iter().any(|l| l.outer) && !loops.is_empty() {
        let mut big = 0usize;
        let mut ba = area_of(&loops[0].l);
        for (i, l) in loops.iter().enumerate() {
            let a = area_of(&l.l);
            if a > ba {
                big = i;
                ba = a;
            }
        }
        loops[big].outer = true;
    }
    if let Some(b) = band {
        outer = Some(b);
        for l in &loops {
            holes.push(l.l.clone());
        }
    } else if side != 0
        && !(wrap_u || wrap_v)
        && !flat
        && !loops.is_empty()
        && loops.iter().all(|l| signed(&l.l) * (side as f64) < -1e-12 * full)
    {
        return Ok(TrimOut::Rest);
    } else if side != 0 && (wrap_u || wrap_v) && loops.iter().all(|l| signed(&l.l).abs() > 1e-12 * full) {
        let mut outs: Vec<usize> = (0..loops.len()).filter(|i| signed(&loops[*i].l) * (side as f64) > 0.0).collect();
        outs.sort_by(|a, b| area_of(&loops[*b].l).partial_cmp(&area_of(&loops[*a].l)).unwrap_or(std::cmp::Ordering::Equal));
        for (i, l) in loops.iter().enumerate() {
            if outs.first() == Some(&i) {
                if area_of(&l.l) < 0.999 * full {
                    outer = Some(l.l.clone());
                }
            } else {
                holes.push(l.l.clone());
            }
        }
    } else {
        for l in &loops {
            if l.outer {
                if area_of(&l.l) < 0.999 * full {
                    outer = Some(l.l.clone());
                }
            } else {
                holes.push(l.l.clone());
            }
        }
    }
    // more holes than a trim keeps would be cut off without a word: the face is refused instead
    if holes.len() > tr::MAX_LOOPS {
        return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(tr::MAX_LOOPS as f64))]));
    }
    Ok(match tr::clean_trim(outer.as_deref(), Some(&holes), surf) {
        Ok(Some(t)) => TrimOut::Trim(t),
        _ => TrimOut::None,
    })
}
