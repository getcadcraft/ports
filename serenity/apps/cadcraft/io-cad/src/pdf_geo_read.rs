//! pdf-geo-read.js (CadCraft 0.17.0, MW.793): the location block of a PDF page (ISO 32000-2 geospatial features; plot-geo.js
//! writes it). A small reader that follows the file itself: Root, Pages, the page, /VP, the one viewport with a GEO measure.
//! Only plainly stored objects are read (not object streams or encrypted files). The file is untrusted: depth, counts and the
//! number of pages walked are bounded.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)] // the JS `>>> 0`, `& 0xff` and `| 0` narrowings, on values already bounded
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

/// A PDF value (dictionaries keep the last definition of a key, as a JS Map does).
#[derive(Clone, Debug, PartialEq)]
enum Val {
    Null,
    Bool(bool),
    Num(f64),
    /// a name, with its slash
    Name(String),
    /// a text string (`{ str }`)
    Str(String),
    Ref(f64),
    Arr(Vec<Val>),
    Dict(Vec<(String, Val)>),
}

struct Fail;
type R<T> = Result<T, Fail>;

fn is_ws(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
fn is_delim(b: u8) -> bool {
    is_ws(b) || matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}
/// JS `\s` over one-byte characters.
fn js_space(b: u8) -> bool {
    matches!(b, 9..=13 | 32 | 0xA0)
}
fn at(s: &[u8], i: usize) -> Option<u8> {
    s.get(i).copied()
}
fn latin1(b: &[u8]) -> String {
    b.iter().map(|c| char::from(*c)).collect()
}

/// A PDF text string's characters (UTF-16BE when it starts with its mark); `raw` holds one char per byte (or per unit).
fn text(raw: &[u32]) -> String {
    if raw.first() != Some(&0xfe) || raw.get(1) != Some(&0xff) {
        return String::from_utf16_lossy(&raw.iter().map(|c| *c as u16).collect::<Vec<u16>>());
    }
    let mut units = Vec::new();
    let mut i = 2;
    while i + 1 < raw.len() {
        units.push(((raw.get(i).copied().unwrap_or(0) << 8) | raw.get(i + 1).copied().unwrap_or(0)) as u16);
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

fn dict_get<'a>(d: &'a [(String, Val)], k: &str) -> Option<&'a Val> {
    d.iter().find(|(x, _)| x == k).map(|(_, v)| v)
}

/// One PDF value at s[at] → (value, end).
fn value(s: &[u8], from: usize, depth: u32) -> R<(Val, usize)> {
    if depth > 40 {
        return Err(Fail);
    }
    let mut i = from;
    loop {
        while at(s, i).is_some_and(is_ws) {
            i += 1;
        }
        if at(s, i) != Some(b'%') {
            break;
        }
        while at(s, i).is_some_and(|c| c != b'\n' && c != b'\r') {
            i += 1;
        }
    }
    let c = at(s, i).ok_or(Fail)?;
    if c == b'<' && at(s, i + 1) == Some(b'<') {
        let mut d: Vec<(String, Val)> = Vec::new();
        i += 2;
        for _ in 0..5000 {
            while at(s, i).is_some_and(is_ws) {
                i += 1;
            }
            if at(s, i) == Some(b'>') && at(s, i + 1) == Some(b'>') {
                return Ok((Val::Dict(d), i + 2));
            }
            let (k, j) = value(s, i, depth + 1)?;
            let (v, m) = value(s, j, depth + 1)?;
            let Val::Name(k) = k else { return Err(Fail) };
            let key = k.get(1..).unwrap_or("").to_string();
            match d.iter_mut().find(|(x, _)| *x == key) {
                Some(slot) => slot.1 = v,
                None => d.push((key, v)),
            }
            i = m;
        }
        return Err(Fail);
    }
    if c == b'[' {
        let mut a = Vec::new();
        i += 1;
        while a.len() < 100_000 {
            while at(s, i).is_some_and(is_ws) {
                i += 1;
            }
            if at(s, i) == Some(b']') {
                return Ok((Val::Arr(a), i + 1));
            }
            let (v, j) = value(s, i, depth + 1)?;
            a.push(v);
            i = j;
        }
        return Err(Fail);
    }
    if c == b'<' {
        let e = s.iter().skip(i).position(|b| *b == b'>').map(|p| p + i).ok_or(Fail)?;
        let hex: Vec<u8> = s.get(i + 1..e).unwrap_or(&[]).iter().copied().filter(|b| !js_space(*b)).collect();
        let mut out: Vec<u32> = Vec::new();
        let mut k = 0;
        while k < hex.len() {
            let mut two: Vec<u8> = hex.get(k..(k + 2).min(hex.len())).unwrap_or(&[]).to_vec();
            while two.len() < 2 {
                two.push(b'0');
            }
            // parseInt(two, 16): the leading hex digits; none: NaN (fromCharCode(NaN) is char 0)
            let digits: String = two.iter().take_while(|b| b.is_ascii_hexdigit()).map(|b| char::from(*b)).collect();
            out.push(u32::from_str_radix(&digits, 16).unwrap_or(0));
            k += 2;
        }
        return Ok((Val::Str(text(&out)), e + 1));
    }
    if c == b'(' {
        let mut out: Vec<u32> = Vec::new();
        let mut open = 1;
        i += 1;
        while i < s.len() && out.len() < 200_000 {
            let ch = at(s, i).unwrap_or(0);
            if ch == b'\\' {
                i += 1;
                let nx = at(s, i);
                let oct: Vec<u8> = s.iter().skip(i).take(3).copied().take_while(|b| (b'0'..=b'7').contains(b)).collect();
                if !oct.is_empty() {
                    out.push(u32::from_str_radix(&latin1(&oct), 8).unwrap_or(0));
                    i += oct.len() - 1;
                } else if nx == Some(b'\r') || nx == Some(b'\n') {
                    if nx == Some(b'\r') && at(s, i + 1) == Some(b'\n') {
                        i += 1;
                    }
                } else {
                    match nx {
                        Some(b'n') => out.push(10),
                        Some(b'r') => out.push(13),
                        Some(b't') => out.push(9),
                        Some(b'b') => out.push(8),
                        Some(b'f') => out.push(12),
                        Some(x) => out.push(u32::from(x)),
                        None => out.extend("undefined".chars().map(u32::from)),
                    }
                }
            } else if ch == b'(' {
                open += 1;
                out.push(u32::from(ch));
            } else if ch == b')' {
                open -= 1;
                if open == 0 {
                    return Ok((Val::Str(text(&out)), i + 1));
                }
                out.push(u32::from(ch));
            } else {
                out.push(u32::from(ch));
            }
            i += 1;
        }
        return Err(Fail);
    }
    if c == b'/' {
        let mut j = i + 1;
        while j < s.len() && !at(s, j).is_some_and(is_delim) {
            j += 1;
        }
        return Ok((Val::Name(latin1(s.get(i..j).unwrap_or(&[]))), j));
    }
    // /^(\d{1,10})\s+(\d{1,5})\s+R(?![A-Za-z0-9])/ on the next 40 characters
    let win = s.get(i..(i + 40).min(s.len())).unwrap_or(&[]);
    if let Some((n, len)) = reference(win) {
        return Ok((Val::Ref(n), i + len));
    }
    let mut j = i;
    while j < s.len() && !at(s, j).is_some_and(is_delim) {
        j += 1;
    }
    if j == i {
        return Err(Fail);
    }
    let w = latin1(s.get(i..j).unwrap_or(&[]));
    Ok((
        if is_number(&w) {
            Val::Num(w.parse().unwrap_or(f64::NAN))
        } else if w == "true" {
            Val::Bool(true)
        } else if w == "false" {
            Val::Bool(false)
        } else {
            Val::Null
        },
        j,
    ))
}

/// `^[+-]?(\d+\.?\d*|\.\d+)$`
fn is_number(w: &str) -> bool {
    let b = w.as_bytes();
    let b = if matches!(b.first(), Some(b'+' | b'-')) { b.get(1..).unwrap_or(&[]) } else { b };
    let digits = |x: &[u8]| x.iter().all(u8::is_ascii_digit);
    match b.iter().position(|c| *c == b'.') {
        None => !b.is_empty() && digits(b),
        Some(p) => {
            let (a, r) = (b.get(..p).unwrap_or(&[]), b.get(p + 1..).unwrap_or(&[]));
            digits(a) && digits(r) && (!a.is_empty() || !r.is_empty())
        }
    }
}

/// `^(\d{1,10})\s+(\d{1,5})\s+R(?![A-Za-z0-9])` → (the number, the match's length)
fn reference(w: &[u8]) -> Option<(f64, usize)> {
    let run = |from: usize, max: usize| w.iter().skip(from).take_while(|b| b.is_ascii_digit()).count().min(max);
    let n1 = run(0, 10);
    if n1 == 0 {
        return None;
    }
    // with a digit left over (a run longer than the limit) the whitespace test below fails, as the backtracking regex does
    let mut p = n1;
    let sp = |p: usize| w.iter().skip(p).take_while(|b| js_space(**b)).count();
    let a = sp(p);
    if a == 0 {
        return None;
    }
    p += a;
    let n2 = run(p, 5);
    if n2 == 0 {
        return None;
    }
    p += n2;
    let b = sp(p);
    if b == 0 {
        return None;
    }
    p += b;
    if w.get(p) != Some(&b'R') {
        return None;
    }
    p += 1;
    if w.get(p).is_some_and(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let num: f64 = latin1(w.get(..n1)?).parse().ok()?;
    Some((num, p))
}

/// What a PDF says of its location.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfLocation {
    /// the file says nothing of a location
    None,
    /// it does, in a form this cannot read
    Unreadable,
    /// the coordinate system (`epsg` or `wkt`) and the control points
    Found { epsg: Option<f64>, wkt: Option<String>, points: Vec<PdfPoint> },
}

/// A control point: the underlay's page position (points) and its latitude / longitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPoint {
    pub px: f64,
    pub py: f64,
    pub lat: f64,
    pub lon: f64,
}

fn find_sub(s: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    if pat.is_empty() || s.len() < pat.len() {
        return None;
    }
    (from..=s.len() - pat.len()).find(|&i| s.get(i..i + pat.len()) == Some(pat))
}

/// `/\/GPTS(?![A-Za-z])|\/Subtype\s*\/GEO(?![A-Za-z])/`
fn mentions_geo(s: &[u8]) -> bool {
    let not_alpha = |p: usize| !s.get(p).is_some_and(u8::is_ascii_alphabetic);
    let mut i = 0;
    while let Some(p) = find_sub(s, i, b"/GPTS") {
        if not_alpha(p + 5) {
            return true;
        }
        i = p + 1;
    }
    i = 0;
    while let Some(p) = find_sub(s, i, b"/Subtype") {
        let mut q = p + 8;
        while s.get(q).is_some_and(|b| js_space(*b)) {
            q += 1;
        }
        if s.get(q..q + 4) == Some(b"/GEO") && not_alpha(q + 4) {
            return true;
        }
        i = p + 1;
    }
    false
}

/// `(?<![0-9])(\d{1,10})[WS]+\d{1,5}[WS]+obj(?![A-Za-z])` over the whole file: object number → where its value starts.
fn object_starts(s: &[u8]) -> HashMap<u64, usize> {
    let mut where_ = HashMap::new();
    let mut i = 0;
    while i < s.len() {
        if !s.get(i).is_some_and(u8::is_ascii_digit) || (i > 0 && s.get(i - 1).is_some_and(u8::is_ascii_digit)) {
            i += 1;
            continue;
        }
        let n1 = s.iter().skip(i).take_while(|b| b.is_ascii_digit()).count();
        let mut p = i + n1;
        let sp = |p: usize| s.iter().skip(p).take_while(|b| is_ws(**b)).count();
        let ok = (|| {
            if n1 > 10 {
                return None;
            }
            let a = sp(p);
            if a == 0 {
                return None;
            }
            p += a;
            let n2 = s.iter().skip(p).take_while(|b| b.is_ascii_digit()).count();
            if n2 == 0 || n2 > 5 {
                return None;
            }
            p += n2;
            let b = sp(p);
            if b == 0 {
                return None;
            }
            p += b;
            if s.get(p..p + 3) != Some(b"obj") || s.get(p + 3).is_some_and(u8::is_ascii_alphabetic) {
                return None;
            }
            p += 3;
            let n: u64 = latin1(s.get(i..i + n1)?).parse().ok()?;
            Some((n, p))
        })();
        match ok {
            Some((n, end)) => {
                where_.insert(n, end);
                i = end;
            }
            None => i += n1.max(1),
        }
    }
    where_
}

/// `/\/Root\s+(\d{1,10})\s+\d{1,5}\s+R/g`: the object numbers named by /Root.
fn roots(s: &[u8]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = find_sub(s, i, b"/Root") {
        i = p + 5;
        let mut q = p + 5;
        let sp = |q: usize| s.iter().skip(q).take_while(|b| js_space(**b)).count();
        let a = sp(q);
        if a == 0 {
            continue;
        }
        q += a;
        let n1 = s.iter().skip(q).take_while(|b| b.is_ascii_digit()).count();
        // \d{1,10} then \s+: backtracking cannot help a run that is longer than 10
        if n1 == 0 || n1 > 10 {
            continue;
        }
        let num: Option<u64> = s.get(q..q + n1).and_then(|b| latin1(b).parse().ok());
        q += n1;
        let b = sp(q);
        if b == 0 {
            continue;
        }
        q += b;
        let n2 = s.iter().skip(q).take_while(|b| b.is_ascii_digit()).count();
        if n2 == 0 || n2 > 5 {
            continue;
        }
        q += n2;
        let c = sp(q);
        if c == 0 {
            continue;
        }
        q += c;
        if s.get(q) == Some(&b'R')
            && let Some(n) = num
        {
            out.push(n);
            i = q + 1;
        }
    }
    out
}

struct Ctx<'a> {
    s: &'a [u8],
    where_: HashMap<u64, usize>,
}

impl Ctx<'_> {
    /// `get(v)`: a reference followed (at most 20 steps); anything else as it is.
    fn get(&self, v: Option<&Val>) -> R<Option<Val>> {
        let mut v = v.cloned();
        let mut n = 0;
        while let Some(Val::Ref(r)) = &v {
            if n >= 20 {
                break;
            }
            n += 1;
            let key = if *r >= 0.0 && r.fract() == 0.0 { Some(*r as u64) } else { None };
            v = match key.and_then(|k| self.where_.get(&k)) {
                Some(p) => Some(value(self.s, *p, 0)?.0),
                None => Some(Val::Null),
            };
        }
        Ok(v)
    }
    fn dict(&self, v: Option<&Val>) -> R<Option<Vec<(String, Val)>>> {
        Ok(match self.get(v)? {
            Some(Val::Dict(d)) => Some(d),
            _ => None,
        })
    }
    fn nums(&self, v: Option<&Val>) -> R<Option<Vec<f64>>> {
        let Some(Val::Arr(a)) = self.get(v)? else { return Ok(None) };
        let mut out = Vec::with_capacity(a.len());
        for x in &a {
            match self.get(Some(x))? {
                Some(Val::Num(n)) if n.is_finite() => out.push(n),
                _ => return Ok(None),
            }
        }
        Ok(Some(out))
    }
}

/// JS `x % 360` for a value (ToNumber), `|| 0` applied: 0 when the value is falsy.
fn rotate_ok(v: Option<&Val>) -> bool {
    let n = match v {
        None | Some(Val::Null) => 0.0,
        Some(Val::Num(n)) => *n,
        Some(Val::Bool(b)) => f64::from(u8::from(*b)),
        Some(Val::Arr(a)) => match a.as_slice() {
            [] => 0.0,
            [Val::Num(n)] => *n,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    };
    let n = if n == 0.0 || n.is_nan() { if n.is_nan() && !matches!(v, Some(Val::Num(_))) { f64::NAN } else { 0.0 } } else { n };
    n % 360.0 == 0.0
}

/// `readPdfLocation(bytes, page)`: the location of page `page_no` (1 = the first).
pub fn read_pdf_location(bytes: &[u8], page_no: f64) -> PdfLocation {
    if !mentions_geo(bytes) {
        return PdfLocation::None;
    }
    match read_inner(bytes, page_no) {
        Ok(r) => r,
        Err(Fail) => PdfLocation::Unreadable,
    }
}

fn read_inner(s: &[u8], page_no: f64) -> R<PdfLocation> {
    let bad = Ok(PdfLocation::Unreadable);
    let cx = Ctx { s, where_: object_starts(s) };
    let rs = roots(s);
    let Some(root) = rs.last() else { return bad };
    // the page: the tree in order; MediaBox, CropBox and Rotate come down from above
    struct Found {
        page: Vec<(String, Val)>,
        inherit: HashMap<&'static str, Val>,
    }
    fn walk(
        cx: &Ctx,
        node: Option<Vec<(String, Val)>>,
        inherit: &HashMap<&'static str, Val>,
        depth: u32,
        seen: &mut u32,
        left: &mut f64,
        found: &mut Option<Found>,
    ) -> R<()> {
        let Some(node) = node else { return Ok(()) };
        if found.is_some() || depth > 40 {
            return Ok(());
        }
        *seen += 1;
        if *seen > 20000 {
            return Ok(());
        }
        let mut own = inherit.clone();
        for k in ["MediaBox", "CropBox", "Rotate"] {
            if let Some(v) = dict_get(&node, k) {
                own.insert(k, v.clone());
            }
        }
        if dict_get(&node, "Type") == Some(&Val::Name("/Page".into())) {
            *left -= 1.0;
            if *left == 0.0 {
                *found = Some(Found { page: node, inherit: own });
            }
            return Ok(());
        }
        if let Some(Val::Num(count)) = cx.get(dict_get(&node, "Count"))?
            && count.fract() == 0.0
            && count < *left
        {
            *left -= count;
            return Ok(());
        }
        match cx.get(dict_get(&node, "Kids"))? {
            Some(Val::Arr(kids)) => {
                for kid in &kids {
                    walk(cx, cx.dict(Some(kid))?, &own, depth + 1, seen, left, found)?;
                }
            }
            // iterating a number, a boolean or a string object throws; a Map, a name or nothing walks nothing
            Some(Val::Num(n)) if n != 0.0 && !n.is_nan() => return Err(Fail),
            Some(Val::Bool(true) | Val::Str(_)) => return Err(Fail),
            _ => {}
        }
        Ok(())
    }
    let rootd = cx.dict(Some(&Val::Ref(*root as f64)))?;
    let pages = match &rootd {
        Some(d) => cx.dict(dict_get(d, "Pages"))?,
        None => None,
    };
    let (mut seen, mut left, mut found) = (0u32, page_no, None);
    walk(&cx, pages, &HashMap::new(), 0, &mut seen, &mut left, &mut found)?;
    let Some(found) = found else { return bad };
    let vps = cx.get(dict_get(&found.page, "VP"))?;
    let truthy = match &vps {
        None | Some(Val::Null) | Some(Val::Bool(false)) => false,
        Some(Val::Num(n)) => *n != 0.0 && !n.is_nan(),
        Some(Val::Name(_)) => true,
        Some(_) => true,
    };
    if !truthy {
        return Ok(PdfLocation::None);
    }
    let mut geo: Vec<Vec<(String, Val)>> = Vec::new();
    if let Some(Val::Arr(a)) = &vps {
        for v in a {
            let Some(d) = cx.dict(Some(v))? else { continue };
            if let Some(m) = cx.dict(dict_get(&d, "Measure"))?
                && dict_get(&m, "Subtype") == Some(&Val::Name("/GEO".into()))
            {
                geo.push(d);
            }
        }
    }
    if geo.len() != 1 {
        return bad;
    }
    let Some(g0) = geo.first() else { return bad };
    let media = match cx.nums(found.inherit.get("CropBox"))? {
        Some(m) => Some(m),
        None => cx.nums(found.inherit.get("MediaBox"))?,
    };
    let bbox = cx.nums(dict_get(g0, "BBox"))?;
    let Some(media) = media else { return bad };
    let Some(bbox) = bbox.filter(|b| b.len() == 4) else { return bad };
    let rot = cx.get(found.inherit.get("Rotate"))?;
    let uu = cx.get(dict_get(&found.page, "UserUnit"))?;
    let unit_ok = matches!(&uu, None | Some(Val::Null)) || matches!(&uu, Some(Val::Num(n)) if *n == 1.0);
    if !rotate_ok(rot.as_ref()) || !unit_ok {
        return bad;
    }
    let Some(measure) = cx.dict(dict_get(g0, "Measure"))? else { return bad };
    let gpts = cx.nums(dict_get(&measure, "GPTS"))?;
    let bounds = cx.nums(dict_get(&measure, "Bounds"))?;
    let lpts = match cx.nums(dict_get(&measure, "LPTS"))? {
        Some(l) => l,
        None => bounds.unwrap_or_else(|| vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0]),
    };
    let Some(gpts) = gpts.filter(|g| g.len() >= 4 && g.len() % 2 == 0 && lpts.len() == g.len()) else { return bad };
    let gcs = cx.dict(dict_get(&measure, "GCS"))?;
    let epsg_v = match &gcs {
        Some(d) => cx.get(dict_get(d, "EPSG"))?,
        None => None,
    };
    let wkt_v = match &gcs {
        Some(d) => cx.get(dict_get(d, "WKT"))?,
        None => None,
    };
    let epsg = match epsg_v {
        Some(Val::Num(n)) if n.fract() == 0.0 && n > 0.0 => Some(n),
        _ => None,
    };
    let wkt = match wkt_v {
        Some(Val::Str(s)) if !s.is_empty() => Some(s),
        _ => None,
    };
    if epsg.is_none() && wkt.is_none() {
        return bad;
    }
    let m = |i: usize| media.get(i).copied().unwrap_or(f64::NAN);
    let bb = |i: usize| bbox.get(i).copied().unwrap_or(f64::NAN);
    let (x0, y0) = (cc_cad::js::min(bb(0), bb(2)), cc_cad::js::min(bb(1), bb(3)));
    let (w, h) = ((bb(2) - bb(0)).abs(), (bb(3) - bb(1)).abs());
    let (ox, oy) = (cc_cad::js::min(m(0), m(2)), cc_cad::js::min(m(1), m(3)));
    let mut points = Vec::new();
    let mut i = 0;
    while i < gpts.len() {
        let (lat, lon) = (gpts.get(i).copied().unwrap_or(f64::NAN), gpts.get(i + 1).copied().unwrap_or(f64::NAN));
        if lat.abs() > 90.0 || lon.abs() > 360.0 {
            return bad;
        }
        points.push(PdfPoint {
            px: x0 + lpts.get(i).copied().unwrap_or(f64::NAN) * w - ox,
            py: y0 + lpts.get(i + 1).copied().unwrap_or(f64::NAN) * h - oy,
            lat,
            lon,
        });
        i += 2;
    }
    Ok(match epsg {
        Some(e) => PdfLocation::Found { epsg: Some(e), wkt: None, points },
        None => PdfLocation::Found { epsg: None, wkt, points },
    })
}
