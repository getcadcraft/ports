//! nastran/index.js: NASTRAN bulk data meshes (.nas, .bdf, .dat): reader, writer and the faces to show. Small (8), large (16,
//! `GRID*`) and free (comma) field, tabs, continuation lines, reals without "E" (`1.5-3`). Cards that are not read are counted by
//! name in `skipped`; an element with a missing or repeated grid is counted in `bad`. The format carries no unit and no up axis:
//! the callers say which they assume.
//!
//! Where it differs: a name that is only digits is kept in `skipped` in the order a JavaScript object keeps integer keys (first,
//! ascending), as the JavaScript does; `writeBdf` of a name the element table has not (`toString`…) is the element error here,
//! a `TypeError` there.

use std::collections::HashMap;

use cc_m3d::js;

use crate::Res;
use crate::i18n::{err, err_with};

pub const MAX_BYTES: usize = 200 * 1024 * 1024;
pub const MAX_NODES: usize = 5_000_000;
pub const MAX_ELEMENTS: usize = 5_000_000;
pub const SEPARATE: usize = 50;

/// An entry of `ELEMENTS`: corners per element card, the node counts it may have (with midside nodes), solid or shell.
#[derive(Clone, Copy, Debug)]
pub struct ElementKind {
    pub corners: usize,
    pub sizes: &'static [usize],
    pub solid: bool,
}

/// `ELEMENTS[name]`.
pub fn element_kind(name: &str) -> Option<ElementKind> {
    let k = |corners, sizes: &'static [usize], solid| Some(ElementKind { corners, sizes, solid });
    match name {
        "CTRIA3" => k(3, &[3], false),
        "CTRIA6" => k(3, &[6], false),
        "CQUAD4" => k(4, &[4], false),
        "CQUAD8" => k(4, &[8], false),
        "CTETRA" => k(4, &[4, 10], true),
        "CPENTA" => k(6, &[6, 15], true),
        "CHEXA" => k(8, &[8, 20], true),
        _ => None,
    }
}

/// `isNastranName(name)`.
pub fn is_nastran_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [".nas", ".bdf", ".dat"].iter().any(|e| l.ends_with(e))
}

/// `number(s, dflt)`: a NASTRAN real or integer: "1.5", "-.5", "1.5E-3", "1.5-3", "1.D+2"; blank → `dflt`; anything else → NaN.
pub fn number(s: &str, dflt: f64) -> f64 {
    let s = js::trim(s);
    if s.is_empty() {
        return dflt;
    }
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let ds = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let int_digits = i - ds;
    let mut frac_digits = 0;
    if int_digits > 0 {
        if b.get(i) == Some(&b'.') {
            i += 1;
            let f0 = i;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            frac_digits = i - f0;
        }
    } else {
        if b.get(i) != Some(&b'.') {
            return f64::NAN;
        }
        i += 1;
        let f0 = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        frac_digits = i - f0;
        if frac_digits == 0 {
            return f64::NAN;
        }
    }
    let _ = frac_digits;
    let mant = s.get(..i).unwrap_or("");
    let rest = s.get(i..).unwrap_or("");
    let exp: Option<String> = if rest.is_empty() {
        None
    } else {
        let rb = rest.as_bytes();
        let (digits_from, sign) = if matches!(rb.first(), Some(b'e' | b'E' | b'd' | b'D')) {
            match rb.get(1) {
                Some(b'+' | b'-') => (2, rest.get(1..2).unwrap_or("")),
                _ => (1, ""),
            }
        } else if matches!(rb.first(), Some(b'+' | b'-')) {
            (1, rest.get(..1).unwrap_or(""))
        } else {
            return f64::NAN;
        };
        let d = rest.get(digits_from..).unwrap_or("");
        if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) {
            return f64::NAN;
        }
        Some(format!("{sign}{d}"))
    };
    // Number("1." + "e" + ex) and Number(".5"): a plain digit string the Rust parser reads the same
    let mut m = mant.to_string();
    if m.ends_with('.') {
        m.push('0');
    }
    let neg_adj = if m.starts_with(['+', '-']) { 1 } else { 0 };
    if m.get(neg_adj..).is_some_and(|x| x.starts_with('.')) {
        m.insert(neg_adj, '0');
    }
    let text = match exp {
        Some(e) => format!("{m}e{e}"),
        None => m,
    };
    text.parse::<f64>().unwrap_or(f64::NAN)
}

/// `integer(s)`: digits (a leading + allowed); anything else NaN.
fn integer(s: &str) -> f64 {
    let s = js::trim(s);
    let d = s.strip_prefix('+').unwrap_or(s);
    if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) { d.parse::<f64>().unwrap_or(f64::NAN) } else { f64::NAN }
}

fn expand_tabs(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_string();
    }
    let mut out = String::new();
    let mut n = 0usize;
    for ch in line.chars() {
        if ch == '\t' {
            let w = 8 - (n % 8);
            out.extend(std::iter::repeat_n(' ', w));
            n += w;
        } else {
            out.push(ch);
            n += ch.len_utf16();
        }
    }
    out
}

/// A card: its name and its fields, continuation lines joined on.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    pub fields: Vec<String>,
}

fn sl16(u: &[u16], a: usize, b: usize) -> String {
    let a = a.min(u.len());
    let b = b.min(u.len()).max(a);
    String::from_utf16_lossy(u.get(a..b).unwrap_or(&[]))
}

/// `/^\s*BEGIN\s+BULK\b/i`.
fn is_begin_bulk(line: &str) -> bool {
    let s = line.trim_start_matches(js::is_ws);
    let Some(h) = s.get(..5) else { return false };
    if !h.eq_ignore_ascii_case("BEGIN") {
        return false;
    }
    let r = s.get(5..).unwrap_or("");
    let t = r.trim_start_matches(js::is_ws);
    if t.len() == r.len() {
        return false;
    }
    let Some(w) = t.get(..4) else { return false };
    w.eq_ignore_ascii_case("BULK") && !t.get(4..).and_then(|x| x.chars().next()).is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Lines as `split(/\r\n|\r|\n/)`.
fn split_lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let (mut start, mut i) = (0usize, 0usize);
    while i < b.len() {
        match b.get(i) {
            Some(b'\r') => {
                out.push(text.get(start..i).unwrap_or(""));
                i += if b.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                start = i;
            }
            Some(b'\n') => {
                out.push(text.get(start..i).unwrap_or(""));
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    out.push(text.get(start..).unwrap_or(""));
    out
}

/// `cards(text, each)`: the file's cards, in order; `each` may stop the read with an error.
pub fn cards(text: &str, each: &mut dyn FnMut(Card) -> Res<()>) -> Res<()> {
    let lines = split_lines(text);
    let mut start = 0;
    for (i, l) in lines.iter().enumerate() {
        if is_begin_bulk(l) {
            start = i + 1;
            break;
        }
    }
    let mut card: Option<Card> = None;
    for raw in lines.iter().skip(start) {
        let mut line: String = raw.to_string();
        if let Some(c) = line.find('$') {
            line.truncate(c);
        }
        if js::trim(&line).is_empty() {
            continue;
        }
        let free = line.contains(',');
        let (head, mut data): (String, Vec<String>);
        if free {
            let f: Vec<String> = line.split(',').map(|x| js::trim(x).to_string()).collect();
            head = f.first().cloned().unwrap_or_default().to_uppercase();
            let mut d: Vec<String> = f.into_iter().skip(1).collect();
            if d.len() > 8 && (d.get(8).is_some_and(|x| x.starts_with('+')) || d.len() == 9) {
                d.remove(8);
            }
            data = d;
        } else {
            line = expand_tabs(&line);
            let u: Vec<u16> = line.encode_utf16().collect();
            head = js::trim(&sl16(&u, 0, 8)).to_uppercase();
            data = Vec::new();
        }
        let first = head.chars().next();
        let cont = first.is_none() || matches!(first, Some('+' | '*'));
        let large = if cont { first == Some('*') } else { head.ends_with('*') };
        let width = if large { 4 } else { 8 };
        if !free {
            let u: Vec<u16> = line.encode_utf16().collect();
            let w = if large { 16 } else { 8 };
            for k in 0..width {
                data.push(js::trim(&sl16(&u, 8 + k * w, 8 + (k + 1) * w)).to_string());
            }
        } else {
            while data.len() < width {
                data.push(String::new());
            }
        }
        if cont {
            if let Some(c) = card.as_mut() {
                c.fields.extend(data);
            }
            continue;
        }
        if let Some(c) = card.take() {
            each(c)?;
        }
        let name = if large { js::trim(head.get(..head.len().saturating_sub(1)).unwrap_or("")).to_string() } else { head };
        if name.starts_with("ENDDATA") {
            return Ok(());
        }
        card = Some(Card { name, fields: data });
    }
    if let Some(c) = card.take() {
        each(c)?;
    }
    Ok(())
}

/// An element of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub typ: String,
    pub eid: f64,
    pub pid: f64,
    /// node indices
    pub g: Vec<usize>,
}

/// A `PSHELL` / `PSOLID`.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub card: String,
    pub pid: f64,
    pub mid: Option<f64>,
    pub t: Option<f64>,
}

/// What `readBdf` returns. `counts` and `skipped` keep the order a JavaScript object would.
#[derive(Clone, Debug, Default)]
pub struct Bdf {
    pub ids: Vec<f64>,
    pub xyz: Vec<f64>,
    pub elements: Vec<Element>,
    pub props: Vec<Prop>,
    pub counts: Vec<(String, f64)>,
    pub skipped: Vec<(String, f64)>,
    pub bad: usize,
    pub coord_systems: usize,
}

/// Property names of a JavaScript object in the order it lists them: array-index names first, ascending, then the rest as added.
pub fn js_key_order(mut v: Vec<(String, f64)>) -> Vec<(String, f64)> {
    let idx = |s: &str| -> Option<u32> {
        if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        s.parse::<u32>().ok().filter(|n| *n != u32::MAX)
    };
    let mut ints: Vec<(u32, (String, f64))> = Vec::new();
    let mut rest = Vec::new();
    for e in v.drain(..) {
        match idx(&e.0) {
            Some(n) => ints.push((n, e)),
            None => rest.push(e),
        }
    }
    ints.sort_by_key(|(n, _)| *n);
    ints.into_iter().map(|(_, e)| e).chain(rest).collect()
}

fn bump(v: &mut Vec<(String, f64)>, k: &str) {
    match v.iter_mut().find(|(n, _)| n == k) {
        Some((_, c)) => *c += 1.0,
        None => v.push((k.to_string(), 1.0)),
    }
}

/// `readBdf(bytes)`: the bytes of a file (binary refused, UTF-8 read).
pub fn read_bdf(bytes: &[u8]) -> Res<Bdf> {
    if bytes.len() > MAX_BYTES {
        return Err(err_with("nas.err.too_big", &[("mb", &(MAX_BYTES / 1_048_576).to_string())]));
    }
    if bytes.get(..4096.min(bytes.len())).is_some_and(|b| b.contains(&0)) {
        return Err(err("nas.err.binary"));
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    read_bdf_text(&String::from_utf8_lossy(body))
}

/// `readBdf(text)`.
pub fn read_bdf_text(text: &str) -> Res<Bdf> {
    let mut ids: Vec<f64> = Vec::new();
    let mut xyz: Vec<f64> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    let mut raw: Vec<(String, Vec<String>)> = Vec::new();
    let mut props: Vec<Prop> = Vec::new();
    let mut skipped: Vec<(String, f64)> = Vec::new();
    let (mut bad, mut coord_systems) = (0usize, 0usize);
    let key = |x: f64| x.to_bits();
    cards(text, &mut |c: Card| {
        let name = c.name.as_str();
        let f = |k: usize| c.fields.get(k).map_or("", String::as_str);
        if name == "GRID" {
            let (id, x, y, z) = (integer(f(0)), number(f(2), 0.0), number(f(3), 0.0), number(f(4), 0.0));
            if !(id > 0.0) || at.contains_key(&key(id)) || !(x.is_finite() && y.is_finite() && z.is_finite()) {
                bad += 1;
                return Ok(());
            }
            if integer(f(1)) > 0.0 {
                coord_systems += 1;
            }
            if ids.len() >= MAX_NODES {
                return Err(err_with("nas.err.too_many", &[("max", &MAX_NODES.to_string())]));
            }
            at.insert(key(id), ids.len());
            ids.push(id);
            xyz.extend_from_slice(&[x, y, z]);
        } else if element_kind(name).is_some() {
            if raw.len() >= MAX_ELEMENTS {
                return Err(err_with("nas.err.too_many", &[("max", &MAX_ELEMENTS.to_string())]));
            }
            raw.push((name.to_string(), c.fields.clone()));
        } else if name == "PSHELL" || name == "PSOLID" {
            let pid = integer(f(0));
            if pid > 0.0 {
                let mid = integer(f(1));
                let t = if name == "PSHELL" && !js::trim(f(2)).is_empty() { Some(number(f(2), 0.0)) } else { None };
                props.push(Prop { card: name.to_string(), pid, mid: if mid.is_nan() || mid == 0.0 { None } else { Some(mid) }, t });
            } else {
                bad += 1;
            }
        } else {
            let mut n = String::new();
            for u in name.encode_utf16() {
                let ok = u < 128 && matches!(u8::try_from(u).unwrap_or(0), b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'=');
                n.push(if ok { char::from(u8::try_from(u).unwrap_or(b'?')) } else { '?' });
            }
            let n = js::slice16(&n, 8);
            bump(&mut skipped, if n.is_empty() { "?" } else { &n });
        }
        Ok(())
    })?;
    // elements after every GRID is known (a file may list them first)
    let mut elements: Vec<Element> = Vec::new();
    let mut seen: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut counts: Vec<(String, f64)> = vec![("nodes".to_string(), ids.len() as f64)];
    for (typ, f) in &raw {
        let Some(k) = element_kind(typ) else { continue };
        let fld = |i: usize| f.get(i).map_or("", String::as_str);
        let eid = integer(fld(0));
        let pid = if js::trim(fld(1)).is_empty() { eid } else { integer(fld(1)) };
        let full = k.sizes.last().copied().unwrap_or(0);
        let mut g: Vec<String> = (0..full).map(|i| js::trim(fld(2 + i)).to_string()).collect();
        // midside nodes: all of them, or the element is read by its corners; on a shell card the fields after the grids are not grids
        if k.sizes.len() > 1 && g.iter().skip(k.corners).any(|s| !(integer(s) > 0.0)) {
            g.truncate(k.corners);
        }
        let idx: Vec<Option<usize>> = g.iter().map(|s| at.get(&key(integer(s))).copied()).collect();
        let distinct = idx.iter().collect::<std::collections::HashSet<_>>().len() == idx.len();
        if !(eid > 0.0) || !(pid > 0.0) || seen.contains(&key(eid)) || idx.iter().any(Option::is_none) || !distinct {
            bad += 1;
            continue;
        }
        seen.insert(key(eid));
        elements.push(Element { typ: typ.clone(), eid, pid, g: idx.into_iter().flatten().collect() });
        bump(&mut counts, typ);
    }
    if ids.is_empty() {
        return Err(err("nas.err.no_grid"));
    }
    if elements.is_empty() {
        return Err(err("nas.err.no_elements"));
    }
    Ok(Bdf { ids, xyz, elements, props, counts, skipped: js_key_order(skipped), bad, coord_systems })
}

// ---- writer ---------------------------------------------------------------------------------------------------------------

/// `x.toExponential(d)`: d + 1 significant digits, the nearer, the larger on a tie (exact digits of the double are used).
fn to_exponential(x: f64, d: usize) -> String {
    let neg = x < 0.0;
    let exact = format!("{:.780e}", x.abs());
    let (m, e) = exact.split_once('e').unwrap_or((&exact, "0"));
    let mut exp: i32 = e.parse().unwrap_or(0);
    let digits: Vec<u8> = m.bytes().filter(u8::is_ascii_digit).map(|c| c - b'0').collect();
    let mut keep: Vec<u8> = digits.iter().take(d + 1).copied().collect();
    keep.resize(d + 1, 0);
    if digits.get(d + 1).is_some_and(|n| *n >= 5) {
        let mut i = keep.len();
        loop {
            if i == 0 {
                keep.insert(0, 1);
                keep.pop();
                exp += 1;
                break;
            }
            i -= 1;
            match keep.get_mut(i) {
                Some(c) if *c == 9 => *c = 0,
                Some(c) => {
                    *c += 1;
                    break;
                }
                None => break,
            }
        }
    }
    let ds: String = keep.iter().map(|c| char::from(b'0' + c)).collect();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(ds.get(..1).unwrap_or("0"));
    if d > 0 {
        out.push('.');
        out.push_str(ds.get(1..).unwrap_or(""));
    }
    out.push('e');
    out.push(if exp < 0 { '-' } else { '+' });
    out.push_str(&exp.abs().to_string());
    out
}

/// `real(v, width)`: a real with a decimal point in at most `width` characters, as exact as the width allows (`1.5-3` style
/// when that is shorter).
pub fn real(v: f64, width: usize) -> Res<String> {
    if !v.is_finite() {
        return Err(err("nas.err.not_finite"));
    }
    if v == 0.0 {
        return Ok("0.".into());
    }
    let tidy = |s: &str| -> String {
        let (mut m, e) = match s.split_once('e') {
            Some((m, e)) => (m.to_string(), Some(e)),
            None => (s.to_string(), None),
        };
        if m.contains('.') {
            while m.ends_with('0') {
                m.pop();
            }
        } else {
            m.push('.');
        }
        // m.replace(/^(-?)0\./, '$1.')
        let (sign, body) = match m.strip_prefix('-') {
            Some(b) => ("-", b.to_string()),
            None => ("", m.clone()),
        };
        if let Some(r) = body.strip_prefix("0.") {
            m = format!("{sign}.{r}");
        }
        match e {
            None => m,
            Some(e) => format!("{m}{}{}", if e.starts_with('-') { '-' } else { '+' }, e.trim_start_matches(['+', '-'])),
        }
    };
    let mut best: Option<String> = None;
    let mut err_best = f64::INFINITY;
    for p in (1..=17usize).rev() {
        let a = tidy(&js::num_str(js::to_precision(v, p).parse::<f64>().unwrap_or(f64::NAN)));
        let b = tidy(&to_exponential(v, p - 1));
        for s in [a, b] {
            if s.len() > width {
                continue;
            }
            let d = (number(&s, 0.0) - v).abs();
            // `best.length` of a null: the JavaScript throws a TypeError where nothing has been kept yet and the error ties
            if d == err_best && best.is_none() {
                return Err(cc_m3d::Error::Type);
            }
            if d < err_best || (d == err_best && best.as_ref().is_some_and(|b| s.len() < b.len())) {
                best = Some(s);
                err_best = d;
            }
        }
        if err_best == 0.0 {
            break;
        }
    }
    Ok(best.unwrap_or_else(|| "null".into()))
}

/// An element to write: `typ` follows the node count inside its family when left out (it is not guessed here: the JavaScript
/// refuses an element with no type).
#[derive(Clone, Debug, Default)]
pub struct OutElement {
    pub typ: Option<String>,
    pub eid: Option<f64>,
    pub pid: Option<f64>,
    pub g: Vec<usize>,
}

/// A `MAT1` to write.
#[derive(Clone, Copy, Debug, Default)]
pub struct Material {
    pub mid: f64,
    pub e: f64,
    pub nu: f64,
    pub rho: f64,
}

/// What `writeBdf` takes.
#[derive(Clone, Debug, Default)]
pub struct BdfOut {
    pub xyz: Vec<f64>,
    pub ids: Option<Vec<f64>>,
    pub elements: Vec<OutElement>,
    pub props: Vec<Prop>,
    pub materials: Vec<Material>,
    pub comments: Vec<String>,
}

/// The three field widths of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Small,
    Large,
    Free,
}

fn pad(s: &str, n: usize) -> String {
    let l = s.encode_utf16().count();
    format!("{s}{}", " ".repeat(n.saturating_sub(l)))
}

/// `writeBdf(model, { format })` → the text.
pub fn write_bdf(m: &BdfOut, format: Format) -> Res<String> {
    let nn = m.xyz.len() / 3;
    let id_of = |i: usize| -> String {
        match &m.ids {
            Some(ids) => ids.get(i).map_or("undefined".to_string(), |x| js::num_str(*x)),
            None => js::num_str((i + 1) as f64),
        }
    };
    let mut l: Vec<String> = Vec::new();
    for c in &m.comments {
        let mut s = String::new();
        for u in c.encode_utf16() {
            s.push(if (0x20..=0x7e).contains(&u) { char::from(u8::try_from(u).unwrap_or(b'?')) } else { '?' });
        }
        l.push(format!("$ {}", js::slice16(&s, 70)));
    }
    l.push("BEGIN BULK".into());
    let card = |l: &mut Vec<String>, name: &str, fields: &[String]| {
        let mut i = 0;
        while i < fields.len() || i == 0 {
            let part = fields.get(i..(i + 8).min(fields.len())).unwrap_or(&[]);
            if format == Format::Free {
                l.push(format!("{},{}", if i > 0 { "+" } else { name }, part.join(",")));
            } else {
                let head = pad(if i > 0 { "" } else { name }, 8);
                let body: String = part.iter().map(|x| pad(x, 8)).collect();
                l.push(format!("{head}{body}").trim_end_matches(js::is_ws).to_string());
            }
            i += 8;
        }
    };
    let s = |x: f64| js::num_str(x);
    for i in 0..nn {
        let p = [
            m.xyz.get(3 * i).copied().unwrap_or(f64::NAN),
            m.xyz.get(3 * i + 1).copied().unwrap_or(f64::NAN),
            m.xyz.get(3 * i + 2).copied().unwrap_or(f64::NAN),
        ];
        if format == Format::Large {
            let c = [real(p[0], 16)?, real(p[1], 16)?, real(p[2], 16)?];
            l.push(format!("GRID*   {}{}{}{}", pad(&id_of(i), 16), pad("", 16), pad(&c[0], 16), c[1]));
            l.push(format!("*       {}", c[2]));
        } else {
            card(&mut l, "GRID", &[id_of(i), String::new(), real(p[0], 8)?, real(p[1], 8)?, real(p[2], 8)?]);
        }
    }
    for (k, e) in m.elements.iter().enumerate() {
        let typ = match e.typ.as_deref().filter(|t| element_kind(t).is_some()) {
            Some(t) => t,
            None => return Err(err_with("nas.err.element", &[("n", &e.g.len().to_string())])),
        };
        if !element_kind(typ).is_some_and(|kd| kd.sizes.contains(&e.g.len())) {
            return Err(err_with("nas.err.element", &[("n", &e.g.len().to_string())]));
        }
        let or = |x: Option<f64>, d: f64| match x {
            Some(v) if v != 0.0 && !v.is_nan() => v,
            _ => d,
        };
        let mut f = vec![s(or(e.eid, (k + 1) as f64)), s(or(e.pid, 1.0))];
        f.extend(e.g.iter().map(|i| id_of(*i)));
        card(&mut l, typ, &f);
    }
    for p in &m.props {
        let mid = match p.mid {
            Some(v) if v != 0.0 && !v.is_nan() => v,
            _ => 1.0,
        };
        let f = if p.card == "PSHELL" {
            let t = match p.t {
                Some(t) if t > 0.0 => t,
                _ => 1.0,
            };
            vec![s(p.pid), s(mid), real(t, 8)?, s(mid)]
        } else {
            vec![s(p.pid), s(mid)]
        };
        card(&mut l, &p.card, &f);
    }
    for mt in &m.materials {
        let rho = if mt.rho > 0.0 { real(mt.rho, 8)? } else { String::new() };
        card(&mut l, "MAT1", &[s(mt.mid), real(mt.e, 8)?, String::new(), real(mt.nu, 8)?, rho]);
    }
    l.push("ENDDATA".into());
    Ok(format!("{}\n", l.join("\n")))
}

// ---- faces to show --------------------------------------------------------------------------------------------------------

fn faces_of(typ: &str) -> &'static [&'static [usize]] {
    match typ {
        "CTETRA" => &[&[0, 2, 1], &[0, 1, 3], &[1, 2, 3], &[2, 0, 3]],
        "CPENTA" => &[&[0, 2, 1], &[3, 4, 5], &[0, 1, 4, 3], &[1, 2, 5, 4], &[2, 0, 3, 5]],
        "CHEXA" => &[&[0, 3, 2, 1], &[4, 5, 6, 7], &[0, 1, 5, 4], &[1, 2, 6, 5], &[2, 3, 7, 6], &[3, 0, 4, 7]],
        _ => &[],
    }
}

fn edges_of(typ: &str) -> &'static [[usize; 2]] {
    match typ {
        "CTETRA" => &[[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]],
        "CPENTA" => &[[0, 1], [1, 2], [2, 0], [0, 3], [1, 4], [2, 5], [3, 4], [4, 5], [5, 3]],
        "CHEXA" => &[[0, 1], [1, 2], [2, 3], [3, 0], [0, 4], [1, 5], [2, 6], [3, 7], [4, 5], [5, 6], [6, 7], [7, 4]],
        "CTRIA6" => &[[0, 1], [1, 2], [2, 0]],
        "CQUAD8" => &[[0, 1], [1, 2], [2, 3], [3, 0]],
        _ => &[],
    }
}

/// Signed volume (×6) of a solid from its outward corner faces: negative = the element is numbered inside out.
fn volume6(faces: &[Vec<usize>], x: &[f64], g: &[usize]) -> f64 {
    let at = |i: usize, k: usize| x.get(3 * g.get(i).copied().unwrap_or(0) + k).copied().unwrap_or(f64::NAN);
    let o = [at(0, 0), at(0, 1), at(0, 2)];
    let p = |i: usize| [at(i, 0) - o[0], at(i, 1) - o[1], at(i, 2) - o[2]];
    let mut v = 0.0;
    for f in faces {
        let a = p(f.first().copied().unwrap_or(0));
        let mut k = 1;
        while k + 1 < f.len() {
            let b = p(f.get(k).copied().unwrap_or(0));
            let c = p(f.get(k + 1).copied().unwrap_or(0));
            v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
            k += 1;
        }
    }
    v
}

/// One corner face (element positions) as the faces to draw (node indices): split through its midside nodes when it has them.
fn draw_face(e: &Element, f: &[usize]) -> Vec<Vec<usize>> {
    let g = &e.g;
    let Some(k) = element_kind(&e.typ) else { return Vec::new() };
    let gi = |i: usize| g.get(i).copied().unwrap_or(0);
    if g.len() == k.corners {
        return vec![f.iter().map(|i| gi(*i)).collect()];
    }
    let edges = edges_of(&e.typ);
    let n = f.len();
    let mid: Vec<usize> = f
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = f.get((i + 1) % n).copied().unwrap_or(0);
            let j = edges.iter().position(|[x, y]| (x == a && *y == b) || (*x == b && y == a));
            // findIndex's -1 reads the node before the first midside node
            match j {
                Some(j) => gi(k.corners + j),
                None => gi(k.corners.saturating_sub(1)),
            }
        })
        .collect();
    let c: Vec<usize> = f.iter().map(|i| gi(*i)).collect();
    let md = |i: usize| mid.get(i).copied().unwrap_or(0);
    let mut out: Vec<Vec<usize>> = c.iter().enumerate().map(|(i, v)| vec![*v, md(i), md((i + n - 1) % n)]).collect();
    if n == 3 {
        out.push(vec![md(0), md(1), md(2)]);
    } else {
        out.push(vec![md(0), md(1), md(2)]);
        out.push(vec![md(0), md(2), md(3)]);
    }
    out
}

/// A group of faces to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub pid: f64,
    pub solid: bool,
    pub typ: String,
    pub eid: Option<f64>,
    pub faces: Vec<Vec<usize>>,
}

/// `surfaceGroups(model, { separate })`: solid elements show their outer faces (per property id); with `separate` or fewer solid
/// elements each element is its own closed body. Faces point outwards. A curved (midside) face is split through its midside nodes.
pub fn surface_groups(m: &Bdf, separate: usize) -> Vec<Group> {
    let x = &m.xyz;
    let mut groups: Vec<Group> = Vec::new();
    let mut by_pid: HashMap<String, usize> = HashMap::new();
    let solids = m.elements.iter().filter(|e| element_kind(&e.typ).is_some_and(|k| k.solid)).count();
    let each = solids <= separate;
    let mut group_of = |groups: &mut Vec<Group>, e: &Element, solid: bool| -> usize {
        let key = format!("{}{}", if solid { 's' } else { 'f' }, js::num_str(e.pid));
        *by_pid.entry(key).or_insert_with(|| {
            groups.push(Group { pid: e.pid, solid, typ: e.typ.clone(), eid: None, faces: Vec::new() });
            groups.len() - 1
        })
    };
    // corner key → (element, face) | None once a second element shares it, in the order first met
    let mut skin: Vec<(Option<(usize, usize)>, ())> = Vec::new();
    let mut skin_at: HashMap<String, usize> = HashMap::new();
    let mut solid_faces: Vec<Vec<Vec<usize>>> = vec![Vec::new(); m.elements.len()];
    for (ei, e) in m.elements.iter().enumerate() {
        let Some(k) = element_kind(&e.typ) else { continue };
        if !k.solid {
            let gi = group_of(&mut groups, e, false);
            let corners: Vec<usize> = if k.corners == 3 { vec![0, 1, 2] } else { vec![0, 1, 2, 3] };
            for f in draw_face(e, &corners) {
                if let Some(gr) = groups.get_mut(gi) {
                    gr.faces.push(f);
                }
            }
            continue;
        }
        let mut faces: Vec<Vec<usize>> = faces_of(&e.typ).iter().map(|f| f.to_vec()).collect();
        if volume6(&faces, x, &e.g) < 0.0 {
            for f in &mut faces {
                f.reverse();
            }
        }
        if each {
            let mut gr = Group { pid: e.pid, solid: true, typ: e.typ.clone(), eid: Some(e.eid), faces: Vec::new() };
            for f in &faces {
                gr.faces.extend(draw_face(e, f));
            }
            groups.push(gr);
            continue;
        }
        for (fi, f) in faces.iter().enumerate() {
            let mut ns: Vec<usize> = f.iter().map(|i| e.g.get(*i).copied().unwrap_or(0)).collect();
            ns.sort_unstable();
            let key = format!("{}:{}", js::num_str(e.pid), ns.iter().map(usize::to_string).collect::<Vec<_>>().join(","));
            match skin_at.get(&key) {
                Some(&i) => {
                    if let Some(s) = skin.get_mut(i) {
                        s.0 = None;
                    }
                }
                None => {
                    skin_at.insert(key, skin.len());
                    skin.push((Some((ei, fi)), ()));
                }
            }
        }
        if let Some(slot) = solid_faces.get_mut(ei) {
            *slot = faces;
        }
    }
    for (v, ()) in &skin {
        if let Some((ei, fi)) = v
            && let Some(e) = m.elements.get(*ei)
        {
            let gi = group_of(&mut groups, e, true);
            let f = solid_faces.get(*ei).and_then(|fs| fs.get(*fi)).cloned().unwrap_or_default();
            for d in draw_face(e, &f) {
                if let Some(gr) = groups.get_mut(gi) {
                    gr.faces.push(d);
                }
            }
        }
    }
    groups
}
