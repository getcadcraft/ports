//! desckeys.js — description keys and line codes (0.4 V16).

use crate::js::{J, arr, locale_compare_num, slice16, str_to_number, strip_controls, trim, upper};
use crate::points::{Pt, split_ws};
use serde_json::Value;
use std::collections::HashMap;

pub const USES: [&str; 3] = ["points", "breakline", "off"];

/// A description key.
#[derive(Clone, Debug, PartialEq)]
pub struct DescKey {
    pub code: String,
    pub group: String,
    pub use_: String,
    pub label: String,
    /// 0.17 MW.1324: the layer a feature code library names
    pub layer: String,
    /// element styles: the point's style name
    pub es: String,
    /// element styles: the key's points take the style's Existing look
    pub existing: bool,
}
impl J for DescKey {
    fn j(&self) -> Value {
        let mut o =
            crate::js::Obj::new().set("code", &self.code).set("group", &self.group).set("use", &self.use_).set("label", &self.label);
        if !self.layer.is_empty() {
            o = o.set("layer", &self.layer);
        }
        if !self.es.is_empty() {
            o = o.set("es", &self.es);
        }
        if self.existing {
            o = o.set("existing", true);
        }
        o.done()
    }
}
/// Line codes.
#[derive(Clone, Debug, PartialEq)]
pub struct LineCodes {
    pub on: bool,
    pub begin: Vec<String>,
    pub end: Vec<String>,
    pub close: Vec<String>,
    /// 0.17 s-3037 curve codes: the points from a `pc` code to a `pt` code lie on a curve (absent until given)
    pub pc: Option<Vec<String>>,
    pub pt: Option<Vec<String>>,
}
impl J for LineCodes {
    fn j(&self) -> Value {
        let mut o = crate::js::Obj::new().set("on", self.on).set("begin", &self.begin).set("end", &self.end).set("close", &self.close);
        if let Some(pc) = &self.pc {
            o = o.set("pc", pc);
        }
        if let Some(pt) = &self.pt {
            o = o.set("pt", pt);
        }
        o.done()
    }
}
/// `DEFAULT_LINE_CODES`.
pub fn default_line_codes() -> LineCodes {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect();
    LineCodes { on: true, begin: v(&["B", "BEG", "START"]), end: v(&["E", "END"]), close: v(&["C", "CLO", "CLOSE"]), pc: None, pt: None }
}

/// `tok(s, max)`: controls removed, trimmed, upper case, at most max units.
fn tok(s: Option<&Value>, max: usize) -> String {
    slice16(&upper(trim(&strip_controls(&crate::js::string_or_empty(s), ""))), max)
}
fn tok_str(s: &str, max: usize) -> String {
    slice16(&upper(trim(&strip_controls(s, ""))), max)
}

/// `cleanDescKeys(list)` (untrusted).
pub fn clean_desc_keys(list: Option<&Value>) -> Vec<DescKey> {
    let Some(list) = list.and_then(Value::as_array) else { return Vec::new() };
    let mut out = Vec::new();
    for k in list.iter().take(500) {
        if !(k.is_object() || k.is_array()) {
            continue;
        }
        let code: String = tok(k.get("code"), 40).chars().filter(|c| !crate::js::is_ws(*c)).collect();
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "*?_.-/#".contains(c)) {
            continue;
        }
        let group: String = tok(k.get("group"), 40).chars().filter(|c| !crate::js::is_ws(*c)).collect();
        let use_ = k.get("use").and_then(Value::as_str).filter(|u| USES.contains(u)).unwrap_or("").to_string();
        let label = slice16(trim(&strip_controls(&crate::js::string_or_empty(k.get("label")), " ")), 120);
        let es = crate::element_styles::clean_name(k.get("es"));
        let layer = slice16(trim(&strip_controls(&crate::js::string_or_empty(k.get("layer")), " ")), 80);
        out.push(DescKey { code, group, use_, label, layer, es, existing: k.get("existing") == Some(&Value::Bool(true)) });
    }
    out
}
/// Description keys as given (trusted).
pub fn read_desc_keys(list: Option<&Value>) -> Vec<DescKey> {
    arr(list)
        .iter()
        .map(|k| DescKey {
            code: crate::js::string_or_empty(k.get("code")),
            group: crate::js::string_or_empty(k.get("group")),
            use_: crate::js::string_or_empty(k.get("use")),
            label: crate::js::string_or_empty(k.get("label")),
            layer: crate::js::string_or_empty(k.get("layer")),
            es: crate::js::string_or_empty(k.get("es")),
            existing: k.get("existing") == Some(&Value::Bool(true)),
        })
        .collect()
}

/// `cleanLineCodes(o)` (untrusted).
pub fn clean_line_codes(o: Option<&Value>) -> LineCodes {
    let d = default_line_codes();
    let Some(o) = o.filter(|o| o.is_object() || o.is_array()) else { return d };
    let list = |v: Option<&Value>, dv: &[String]| -> Vec<String> {
        let raw: Vec<String> = match v {
            Some(Value::Array(a)) => a.iter().map(|x| tok(Some(x), 12)).collect(),
            _ => {
                let s = crate::js::string_or_empty(v);
                s.split(|c: char| crate::js::is_ws(c) || c == ',' || c == ';').map(|x| tok_str(x, 12)).collect()
            }
        };
        let mut a: Vec<String> = Vec::new();
        for x in raw {
            if !x.is_empty() && x.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_.-".contains(c)) && !a.contains(&x) {
                a.push(x);
            }
        }
        if a.is_empty() {
            dv.to_vec()
        } else {
            a.truncate(10);
            a
        }
    };
    let begin = list(o.get("begin"), &d.begin);
    let mut end = list(o.get("end"), &d.end);
    let mut close = list(o.get("close"), &d.close);
    end.retain(|x| !begin.contains(x));
    close.retain(|x| !begin.contains(x) && !end.contains(x));
    // curve codes (s-3037): the points from a `pc` code to a `pt` code lie on a curve. No default: absent until given.
    let mut taken: Vec<String> = begin.iter().chain(end.iter()).chain(close.iter()).cloned().collect();
    let mut curve = |k: &str| -> Option<Vec<String>> {
        let a: Vec<String> = list(o.get(k), &[]).into_iter().filter(|x| !taken.contains(x)).collect();
        if a.is_empty() {
            return None;
        }
        taken.extend(a.iter().cloned());
        Some(a)
    };
    let pc = curve("pc");
    let pt = curve("pt");
    LineCodes { on: o.get("on") != Some(&Value::Bool(false)), begin, end, close, pc, pt }
}
/// Line codes as given (trusted).
pub fn read_line_codes(o: &Value) -> LineCodes {
    let l = |k: &str| arr(o.get(k)).iter().map(|x| crate::js::string_or_empty(Some(x))).collect();
    let opt = |k: &str| o.get(k).filter(|v| v.is_array()).map(|_| l(k));
    LineCodes {
        on: o.get("on") != Some(&Value::Bool(false)),
        begin: l("begin"),
        end: l("end"),
        close: l("close"),
        pc: opt("pc"),
        pt: opt("pt"),
    }
}

/// `parseDesc(desc, lc)` in full: { code, ctrl, curve, rest }.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub code: String,
    pub ctrl: Option<&'static str>,
    /// 0.17: `pc` / `pt` when the description carries a curve code
    pub curve: Option<&'static str>,
    pub rest: String,
}
fn ctrl_of(w: &str, lc: &LineCodes) -> Option<&'static str> {
    if lc.begin.iter().any(|x| x == w) {
        Some("begin")
    } else if lc.end.iter().any(|x| x == w) {
        Some("end")
    } else if lc.close.iter().any(|x| x == w) {
        Some("close")
    } else {
        None
    }
}
pub fn parse_desc_full(desc: &str, lc: &LineCodes) -> Parsed {
    let words: Vec<String> = split_ws(desc).into_iter().filter(|w| !w.is_empty()).collect();
    let code = words.first().map(|w| upper(w)).unwrap_or_default();
    let mut ctrl = None;
    let mut at: i64 = -1;
    if lc.on && words.len() > 1 {
        ctrl = ctrl_of(&upper(words.get(1).map_or("", String::as_str)), lc);
        if ctrl.is_some() {
            at = 1;
        }
    }
    // the curve code is the word after the code, or after the line code
    let mut curve = None;
    let mut cat: i64 = -1;
    if lc.on {
        for i in 1..words.len().min(3) {
            let w = upper(words.get(i).map_or("", String::as_str));
            if lc.pc.as_ref().is_some_and(|l| l.contains(&w)) {
                curve = Some("pc");
            } else if lc.pt.as_ref().is_some_and(|l| l.contains(&w)) {
                curve = Some("pt");
            }
            if curve.is_some() {
                cat = i as i64;
                break;
            }
        }
    }
    // a line code written after the curve code ("EP PC C")
    if ctrl.is_none() && cat == 1 && words.len() > 2 {
        ctrl = ctrl_of(&upper(words.get(2).map_or("", String::as_str)), lc);
        if ctrl.is_some() {
            at = 2;
        }
    }
    let rest: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(i, _)| *i > 0 && i64::try_from(*i).unwrap_or(-1) != at && i64::try_from(*i).unwrap_or(-1) != cat)
        .map(|(_, w)| w.as_str())
        .collect();
    Parsed { code, ctrl, curve, rest: rest.join(" ") }
}
/// `parseDesc(desc, lc)` → (code, ctrl, rest).
pub fn parse_desc(desc: &str, lc: &LineCodes) -> (String, Option<&'static str>, String) {
    let p = parse_desc_full(desc, lc);
    (p.code, p.ctrl, p.rest)
}

/// Case-blind glob match (`*` any run, `?` one character; everything else literal) of the whole code.
fn glob(pat: &[char], s: &[char]) -> bool {
    let (mut p, mut i) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    let eq = |a: char, b: char| a == b || a.to_uppercase().eq(b.to_uppercase());
    while i < s.len() {
        match pat.get(p) {
            Some('*') => {
                star = Some(p);
                mark = i;
                p = p.saturating_add(1);
            }
            Some(&c) if c == '?' || s.get(i).is_some_and(|&x| eq(c, x)) => {
                p = p.saturating_add(1);
                i = i.saturating_add(1);
            }
            _ => match star {
                Some(sp) => {
                    p = sp.saturating_add(1);
                    mark = mark.saturating_add(1);
                    i = mark;
                }
                None => return false,
            },
        }
    }
    while pat.get(p) == Some(&'*') {
        p = p.saturating_add(1);
    }
    p == pat.len()
}

/// `compileKeys(keys)` → index of the first key matching the code.
pub fn compile_keys(keys: &[DescKey]) -> impl Fn(&str) -> Option<usize> + '_ {
    let pats: Vec<Vec<char>> = keys.iter().map(|k| k.code.chars().collect()).collect();
    move |code: &str| {
        let s: Vec<char> = code.chars().collect();
        pats.iter().position(|p| glob(p, &s))
    }
}

/// `grouper(keys)` → point → group name (cached per code).
pub fn grouper(keys: &[DescKey]) -> impl Fn(&Pt) -> String + '_ {
    let matcher = compile_keys(keys);
    let cache: std::cell::RefCell<HashMap<String, String>> = std::cell::RefCell::new(HashMap::new());
    move |p: &Pt| {
        let code = upper(split_ws(&p.d).into_iter().next().as_deref().unwrap_or(""));
        if code.is_empty() {
            return "(no description)".to_string();
        }
        if let Some(g) = cache.borrow().get(&code) {
            return g.clone();
        }
        let g = match matcher(&code).and_then(|i| keys.get(i)) {
            Some(k) if !k.group.is_empty() => k.group.clone(),
            _ => code.clone(),
        };
        cache.borrow_mut().insert(code, g.clone());
        g
    }
}

fn by_number(a: &Pt, b: &Pt) -> f64 {
    let na = str_to_number(&a.n);
    let nb = str_to_number(&b.n);
    if na.is_finite() && nb.is_finite() {
        return na - nb;
    }
    locale_compare_num(&a.n, &b.n)
}

/// A figure (line made by codes).
#[derive(Clone, Debug)]
pub struct Figure {
    pub code: String,
    pub group: String,
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub coded: bool,
    /// 0.17 s-3037: the PC → PT runs, as index pairs into `pts`
    pub curves: Vec<(usize, usize)>,
}
impl J for Figure {
    fn j(&self) -> Value {
        let o = crate::js::Obj::new()
            .set("code", &self.code)
            .set("group", &self.group)
            .set("pts", &self.pts)
            .set("closed", self.closed)
            .set("coded", self.coded);
        if self.curves.is_empty() {
            o.done()
        } else {
            o.set("curves", self.curves.iter().map(|(a, b)| serde_json::json!([a, b])).collect::<Vec<_>>()).done()
        }
    }
}

/// `figures(points, { keys, lineCodes, only })`.
pub fn figures(points: &[Pt], keys: &[DescKey], line_codes: &LineCodes, only: Option<&[String]>) -> Vec<Figure> {
    let group_of = grouper(keys);
    type Entry = (Pt, Option<&'static str>, Option<&'static str>);
    let mut order: Vec<String> = Vec::new();
    let mut by_code: HashMap<String, (String, Vec<Entry>)> = HashMap::new();
    for p in points {
        let d = parse_desc_full(&p.d, line_codes);
        if d.code.is_empty() || (p.z.is_none() && d.ctrl.is_none()) {
            continue;
        }
        let g = group_of(p);
        if only.is_some_and(|o| !o.contains(&g)) {
            continue;
        }
        match by_code.get_mut(&d.code) {
            Some(e) => e.1.push((p.clone(), d.ctrl, d.curve)),
            None => {
                order.push(d.code.clone());
                by_code.insert(d.code, (g, vec![(p.clone(), d.ctrl, d.curve)]));
            }
        }
    }
    let mut out = Vec::new();
    for code in order {
        let Some((group, mut list)) = by_code.remove(&code) else { continue };
        crate::js::sort_by(&mut list, |a, b| by_number(&a.0, &b.0));
        let coded = list.iter().any(|x| x.1.is_some() || x.2.is_some());
        let mut cur: Option<Vec<Pt>> = None;
        let mut curves: Vec<(usize, usize)> = Vec::new();
        let mut pc: i64 = -1;
        let flush = |cur: &mut Option<Vec<Pt>>, curves: &mut Vec<(usize, usize)>, pc: &mut i64, closed: bool, out: &mut Vec<Figure>| {
            if let Some(c) = cur.take()
                && c.len() >= 2
            {
                let cl = closed && c.len() >= 3;
                out.push(Figure { code: code.clone(), group: group.clone(), pts: c, closed: cl, coded, curves: std::mem::take(curves) });
            }
            curves.clear();
            *pc = -1;
        };
        let curve_at = |cur: &Option<Vec<Pt>>, curves: &mut Vec<(usize, usize)>, pc: &mut i64, c: Option<&'static str>| {
            let n = cur.as_ref().map_or(0, Vec::len) as i64;
            if c == Some("pc") {
                *pc = n - 1;
            } else if c == Some("pt") && *pc >= 0 {
                if n - 1 - *pc >= 2 {
                    curves.push((*pc as usize, (n - 1) as usize));
                }
                *pc = -1;
            }
        };
        for (p, ctrl, curve) in list {
            // A heightless B/E/C separates runs in point-number order. It cannot supply a vertex or a closing edge.
            if p.z.is_none() {
                flush(&mut cur, &mut curves, &mut pc, false, &mut out);
                continue;
            }
            if ctrl == Some("begin") {
                flush(&mut cur, &mut curves, &mut pc, false, &mut out);
                cur = Some(vec![p]);
                curve_at(&cur, &mut curves, &mut pc, curve);
                continue;
            }
            cur.get_or_insert_with(Vec::new).push(p);
            curve_at(&cur, &mut curves, &mut pc, curve);
            if ctrl == Some("end") {
                flush(&mut cur, &mut curves, &mut pc, false, &mut out);
            } else if ctrl == Some("close") {
                flush(&mut cur, &mut curves, &mut pc, true, &mut out);
            }
        }
        flush(&mut cur, &mut curves, &mut pc, false, &mut out);
    }
    out
}

/// `figureLine(f)`: a figure's line as it is drawn: its points, with each PC → PT run as a curve through its points (straight when the
/// run is in a straight line, or has no point between its ends to say which way it bends).
pub fn figure_line(f: &Figure) -> Vec<crate::geo::P3> {
    use crate::geo::P3;
    use crate::js::{JsMath, hypot, max, min};
    let p: Vec<P3> = f.pts.iter().map(|q| P3 { x: q.x, y: q.y, z: q.z.unwrap_or(0.0) }).collect();
    if f.curves.is_empty() {
        return p;
    }
    let tau = std::f64::consts::PI * 2.0;
    let mut out: Vec<P3> = Vec::new();
    let mut at = 0usize;
    for &(i0, i1) in &f.curves {
        if i0 < at || i1 >= p.len() || i1 < i0 + 2 {
            continue;
        }
        let (Some(&a), Some(&m), Some(&b)) = (p.get(i0), p.get((i0 + i1) >> 1), p.get(i1)) else { continue };
        let (bx, by, cx, cy) = (m.x - a.x, m.y - a.y, b.x - a.x, b.y - a.y);
        let d = 2.0 * (bx * cy - by * cx);
        if !(d.abs() > 1e-9 * hypot(bx, by) * hypot(cx, cy)) {
            continue;
        }
        let ux = (cy * (bx * bx + by * by) - by * (cx * cx + cy * cy)) / d;
        let uy = (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by)) / d;
        let o = (a.x + ux, a.y + uy);
        let ccw = d > 0.0;
        out.extend(p.iter().take(i0 + 1).skip(at).copied());
        for i in i0..i1 {
            let (Some(&pp), Some(&q)) = (p.get(i), p.get(i + 1)) else { continue };
            let t0 = (pp.y - o.1).jatan2(pp.x - o.0);
            let mut sweep = (q.y - o.1).jatan2(q.x - o.0) - t0;
            sweep = if ccw { ((sweep % tau) + tau) % tau } else { -(((-sweep % tau) + tau) % tau) };
            let (r0, r1) = (hypot(pp.x - o.0, pp.y - o.1), hypot(q.x - o.0, q.y - o.1));
            let n = max(1.0, (sweep.abs() / (std::f64::consts::PI / 36.0)).ceil());
            let nn = min(n, 1e7) as usize;
            for k in 1..nn {
                let u = k as f64 / n;
                let t = t0 + sweep * u;
                let r = r0 + (r1 - r0) * u;
                out.push(P3 { x: o.0 + r * t.jcos(), y: o.1 + r * t.jsin(), z: pp.z + (q.z - pp.z) * u });
            }
            out.push(q);
        }
        at = i1 + 1;
    }
    out.extend(p.iter().skip(at).copied());
    out
}

/// A point's style from its description key (`pointStyler`): `{ type: 'Point node', name, existing }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PointStyle {
    pub name: String,
    pub existing: bool,
}
impl J for PointStyle {
    fn j(&self) -> Value {
        crate::jo! { "type" => "Point node", "name" => self.name, "existing" => self.existing }
    }
}
/// `pointStyler(keys)` → point → style from the first key its code matches; None when no key styles anything.
pub fn point_styler(keys: &[DescKey]) -> Option<impl Fn(&Pt) -> Option<PointStyle> + '_> {
    if !keys.iter().any(|k| !k.es.is_empty() || k.existing) {
        return None;
    }
    let matcher = compile_keys(keys);
    let cache: std::cell::RefCell<HashMap<String, Option<PointStyle>>> = std::cell::RefCell::new(HashMap::new());
    Some(move |p: &Pt| {
        let code = upper(split_ws(&p.d).into_iter().next().as_deref().unwrap_or(""));
        if code.is_empty() {
            return None;
        }
        if let Some(st) = cache.borrow().get(&code) {
            return st.clone();
        }
        let st = matcher(&code)
            .and_then(|i| keys.get(i))
            .filter(|k| !k.es.is_empty() || k.existing)
            .map(|k| PointStyle { name: k.es.clone(), existing: k.existing });
        cache.borrow_mut().insert(code, st.clone());
        st
    })
}

/// `keyStats(points, keys)` → how many points each key catches.
pub fn key_stats(points: &[Pt], keys: &[DescKey]) -> Vec<usize> {
    let matcher = compile_keys(keys);
    let mut n = vec![0usize; keys.len()];
    for p in points {
        let code = split_ws(&p.d).into_iter().next().unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        if let Some(i) = matcher(&upper(&code))
            && let Some(c) = n.get_mut(i)
        {
            *c = c.saturating_add(1);
        }
    }
    n
}
