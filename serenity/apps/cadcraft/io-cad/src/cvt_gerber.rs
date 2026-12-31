//! cvt2d/gerber.js (0.17.0): Gerber (RS-274X, X1 and X2) fabrication layers and Excellon drill files drawn as outlines and filled
//! regions, in millimetres: %FS / %MO / %AD / %AM, the aperture shapes C R O P and macros (primitives 1, 20, 21, 22, 4, 5, 7 with
//! `$`-variables and arithmetic), D01 / D02 / D03, G01 / G02 / G03 with G74 / G75, regions G36 / G37, step and repeat %SR, legacy
//! G70 / G71 / G90 / G91, `TF.FileFunction` for the layer name; Excellon M48 headers, T tools, X Y holes, G85 slots, routed slots
//! (M15 / M16), INCH / METRIC, LZ / TZ and decimal coordinates.
//!
//!   [`read_gerber`] bytes, file name → [`GerberResult`] `{ svg, notes, stats, empty }`, or the error
//!   "Not a Gerber (RS-274X) or Excellon drill file"
//!
//! The JavaScript's regular expressions are read by hand ([`parse_float`], the `scan_*` helpers), each as that expression matches
//! (greedy runs, the first `.*?` hit, `.` stopping at a line terminator). The module variable `CAPN` (the number of segments of a
//! round track end, lowered for a big layer) outlives a call in the JS, so it does here (thread-local): a drill file read after a big
//! layer rounds its slot ends as that layer left it. Trig is V8's ([`JsMath`]).
//!
//! Differences, all in files the JS cannot read to an end either (it hangs or runs out of memory or stack): a macro outline or polygon
//! of more than 2 000 000 points, an aperture polygon of more than 2 000 000 sides, a step-and-repeat that grows past 4 000 000 objects
//! and an expression nested deeper than 1000 levels (the JS gives 0 once its stack runs out) are an error or 0 here; a macro or an
//! aperture named like a property of `Object.prototype` (`constructor`, `toString` …) is "body is not iterable" (the JS's TypeError);
//! a macro named `__cur` or `__proto__` is not special here.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
#![allow(clippy::collapsible_if, clippy::too_many_lines, clippy::needless_range_loop, clippy::indexing_slicing, clippy::too_many_arguments)]

use crate::cvt_svg::{Attrs, Canvas};
use cc_cad::js;
use cc_m3d::jsmath::JsMath;
use std::cell::Cell;
use std::collections::HashMap;
use std::f64::consts::PI;

type Pt = [f64; 2];

const MAX_POINTS: f64 = 2_000_000.0;
const MAX_OBJECTS: usize = 4_000_000;
const MAX_DEPTH: usize = 1000;

thread_local! {
    /// The JS's module-level `CAPN`.
    static CAPN: Cell<i64> = const { Cell::new(8) };
}
fn capn() -> i64 {
    CAPN.with(Cell::get)
}

fn ext_name(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "gtl" => "Top copper",
        "gbl" => "Bottom copper",
        "gto" => "Top silkscreen",
        "gbo" => "Bottom silkscreen",
        "gts" => "Top solder mask",
        "gbs" => "Bottom solder mask",
        "gtp" => "Top paste",
        "gbp" => "Bottom paste",
        "gko" => "Board outline",
        "gm1" => "Mechanical 1",
        "gm2" => "Mechanical 2",
        "gml" => "Board outline",
        "gpt" => "Top pad master",
        "gpb" => "Bottom pad master",
        "g1" => "Inner 1",
        "g2" => "Inner 2",
        "g3" => "Inner 3",
        "g4" => "Inner 4",
        "gbr" | "ger" | "art" | "pho" | "grb" => "Layer",
        "drl" | "xln" | "ncd" | "exc" | "drd" => "Drill",
        _ => return None,
    })
}
const C_COPPER: &str = "#b36b00";
const C_SILK: &str = "#003399";
const C_MASK: &str = "#007a33";
const C_PASTE: &str = "#7a7a7a";
const C_OUTLINE: &str = "#000000";
const C_DRILL: &str = "#cc0000";
const C_OTHER: &str = "#000000";

/// The names `Object.prototype` has: a macro or aperture of that name that the file did not define reads as a function in the JS.
fn proto_name(s: &str) -> bool {
    matches!(
        s,
        "constructor"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "toString"
            | "valueOf"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
            | "__proto__"
    )
}

/// What `readGerber` counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GerberStats {
    pub tracks: u64,
    pub flashes: u64,
    pub regions: u64,
    pub arcs: u64,
    pub clear_dropped: u64,
    pub holes: u64,
    pub slots: u64,
}

/// `{ svg, notes, stats, empty }`.
#[derive(Debug, Clone)]
pub struct GerberResult {
    pub svg: String,
    pub notes: Vec<String>,
    pub stats: GerberStats,
    pub empty: bool,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// what the JS gets from the language

/// `parseFloat(s)`: the longest decimal prefix (after white space), `Infinity`, or NaN.
pub fn parse_float(s: &str) -> f64 {
    let t = js::trim_start(s);
    let b: Vec<char> = t.chars().collect();
    let mut i = 0usize;
    let mut neg = false;
    if i < b.len() && (b[i] == '+' || b[i] == '-') {
        neg = b[i] == '-';
        i += 1;
    }
    let rest: String = b[i..].iter().take(8).collect();
    if rest.starts_with("Infinity") {
        return if neg { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let mut int = String::new();
    while i < b.len() && b[i].is_ascii_digit() {
        int.push(b[i]);
        i += 1;
    }
    let mut frac = String::new();
    if i < b.len() && b[i] == '.' {
        let mut j = i + 1;
        let mut f = String::new();
        while j < b.len() && b[j].is_ascii_digit() {
            f.push(b[j]);
            j += 1;
        }
        if !int.is_empty() || !f.is_empty() {
            frac = f;
            i = j;
        }
    }
    if int.is_empty() && frac.is_empty() {
        return f64::NAN;
    }
    let mut exp = String::new();
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        let mut j = i + 1;
        let mut e = String::new();
        if j < b.len() && (b[j] == '+' || b[j] == '-') {
            e.push(b[j]);
            j += 1;
        }
        let k = j;
        while j < b.len() && b[j].is_ascii_digit() {
            e.push(b[j]);
            j += 1;
        }
        if j > k {
            exp = e;
        }
    }
    let text = format!(
        "{}{}.{}e{}",
        if neg { "-" } else { "" },
        if int.is_empty() { "0" } else { &int },
        if frac.is_empty() { "0" } else { &frac },
        if exp.is_empty() { "0" } else { &exp }
    );
    text.parse::<f64>().unwrap_or(f64::NAN)
}

/// `parseInt(digits, 10)` of a string of ASCII digits.
fn parse_int_digits(s: &str) -> f64 {
    if s.is_empty() {
        return f64::NAN;
    }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// `+digits` as a property key (`String(Number(digits))`).
fn num_key(digits: &str) -> String {
    js::num_to_string(parse_int_digits(digits))
}

fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `.` of a JS regular expression does not match these.
fn line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn pad_start(s: &str, n: usize) -> String {
    let len = s.chars().count();
    if len >= n { s.to_string() } else { format!("{}{}", "0".repeat(n - len), s) }
}
fn pad_end(s: &str, n: usize) -> String {
    let len = s.chars().count();
    if len >= n { s.to_string() } else { format!("{}{}", s, "0".repeat(n - len)) }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// small scanners over a char slice

/// The run of ASCII digits at `i` → (the text, the index after it).
fn digits_at(b: &[char], i: usize) -> (String, usize) {
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    (b[i..j].iter().collect(), j)
}
/// `(-?[\d.]+)` at `i` → (the text, the index after it), or None.
fn signed_num_at(b: &[char], i: usize) -> Option<(String, usize)> {
    let mut j = i;
    if j < b.len() && b[j] == '-' {
        j += 1;
    }
    let k = j;
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.') {
        j += 1;
    }
    if j > k { Some((b[i..j].iter().collect(), j)) } else { None }
}
/// `([-\d.]+)` at `i`.
fn loose_num_at(b: &[char], i: usize) -> Option<(String, usize)> {
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.' || b[j] == '-') {
        j += 1;
    }
    if j > i { Some((b[i..j].iter().collect(), j)) } else { None }
}
/// `([\d.]+)` at `i`.
fn dot_digits_at(b: &[char], i: usize) -> Option<(String, usize)> {
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.') {
        j += 1;
    }
    if j > i { Some((b[i..j].iter().collect(), j)) } else { None }
}

/// `^T(\d+)(?:.*?C([\d.]+))` → (the tool digits, the diameter text). The digits are taken greedily (a shorter run could only look
/// at a region that holds the same `C` hits); `.` does not cross a line terminator.
fn tool_def(ln: &str) -> Option<(String, String)> {
    let b: Vec<char> = ln.chars().collect();
    if b.first() != Some(&'T') {
        return None;
    }
    let (digits, mut i) = digits_at(&b, 1);
    if digits.is_empty() {
        return None;
    }
    while i < b.len() {
        if b[i] == 'C' {
            if let Some((d, _)) = dot_digits_at(&b, i + 1) {
                return Some((digits, d));
            }
        }
        if line_term(b[i]) {
            return None;
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------------------------------------------------------------------------
// geometry helpers

fn stadium(x0: f64, y0: f64, x1: f64, y1: f64, w: f64) -> Vec<Pt> {
    let r = w / 2.0;
    let a = (y1 - y0).jatan2(x1 - x0);
    let n = js::max(capn() as f64, 1.0);
    let mut pts = Vec::new();
    let mut k = 0.0;
    while k <= n {
        let t = a - PI / 2.0 + PI * k / n;
        pts.push([x1 + r * t.jcos(), y1 + r * t.jsin()]);
        k += 1.0;
    }
    k = 0.0;
    while k <= n {
        let t = a + PI / 2.0 + PI * k / n;
        pts.push([x0 + r * t.jcos(), y0 + r * t.jsin()]);
        k += 1.0;
    }
    pts
}

fn circle_pts(cx: f64, cy: f64, r: f64, n: f64) -> Vec<Pt> {
    let mut p = Vec::new();
    let mut k = 0.0;
    while k < n {
        let t = 0.0 + 2.0 * PI * k / n;
        p.push([cx + r * t.jcos(), cy + r * t.jsin()]);
        k += 1.0;
    }
    p
}

fn rot(pts: Vec<Pt>, deg: f64, cx: f64, cy: f64) -> Vec<Pt> {
    if !truthy(deg) {
        return pts;
    }
    let c = (deg * PI / 180.0).jcos();
    let s = (deg * PI / 180.0).jsin();
    pts.into_iter().map(|[x, y]| [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c]).collect()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// macro expressions: numbers, $n, + - x / ( )

type Vars = HashMap<String, f64>;

struct Ex {
    s: Vec<char>,
    i: usize,
    overflow: bool,
}
impl Ex {
    fn at(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    /// `/^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/` at the cursor → parseFloat of it (0 when nothing matches).
    fn num(&mut self) -> f64 {
        let b = &self.s;
        let mut j = self.i;
        if j < b.len() && (b[j] == '-' || b[j] == '+') {
            j += 1;
        }
        let k = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > k {
            if j < b.len() && b[j] == '.' {
                j += 1;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
            }
        } else if j < b.len() && b[j] == '.' {
            let mut q = j + 1;
            while q < b.len() && b[q].is_ascii_digit() {
                q += 1;
            }
            if q == j + 1 {
                return 0.0;
            }
            j = q;
        } else {
            return 0.0;
        }
        if j < b.len() && (b[j] == 'e' || b[j] == 'E') {
            let mut q = j + 1;
            if q < b.len() && (b[q] == '-' || b[q] == '+') {
                q += 1;
            }
            let d = q;
            while q < b.len() && b[q].is_ascii_digit() {
                q += 1;
            }
            if q > d {
                j = q;
            }
        }
        let text: String = b[self.i..j].iter().collect();
        self.i = j;
        parse_float(&text)
    }
    fn prim(&mut self, depth: usize) -> f64 {
        if depth > MAX_DEPTH {
            self.overflow = true;
            return 0.0;
        }
        match self.at() {
            Some('(') => {
                self.i += 1;
                let v = self.add(depth + 1);
                self.i += 1;
                v
            }
            Some('-') => {
                self.i += 1;
                -self.prim(depth + 1)
            }
            Some('+') => {
                self.i += 1;
                self.prim(depth + 1)
            }
            _ => self.num(),
        }
    }
    fn mul(&mut self, depth: usize) -> f64 {
        let mut v = self.prim(depth);
        while matches!(self.at(), Some('*') | Some('/')) {
            let o = self.at();
            self.i += 1;
            let w = self.prim(depth);
            v = if o == Some('*') {
                v * w
            } else if truthy(w) {
                v / w
            } else {
                0.0
            };
        }
        v
    }
    fn add(&mut self, depth: usize) -> f64 {
        let mut v = self.mul(depth);
        while matches!(self.at(), Some('+') | Some('-')) {
            let o = self.at();
            self.i += 1;
            let w = self.mul(depth);
            v = if o == Some('+') { v + w } else { v - w };
        }
        v
    }
}

fn eval_expr(src: &str, vars: &Vars) -> f64 {
    let mut s = String::new();
    let chars: Vec<char> = src.chars().filter(|c| !js::is_ws(*c)).collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '$' {
            let (d, j) = digits_at(&chars, i + 1);
            if !d.is_empty() {
                let v = vars.get(&num_key(&d)).copied().unwrap_or(0.0);
                s.push('(');
                s.push_str(&js::num_to_string(v));
                s.push(')');
                i = j;
                continue;
            }
        }
        s.push(chars[i]);
        i += 1;
    }
    let s: String = s.chars().map(|c| if c == 'x' || c == 'X' { '*' } else { c }).collect();
    if !s.chars().all(|c| matches!(c, '-' | '+' | '*' | '/' | '(' | ')' | '.' | ' ' | 'e' | 'E') || c.is_ascii_digit()) {
        return 0.0;
    }
    let mut ex = Ex { s: s.chars().collect(), i: 0, overflow: false };
    let v = ex.add(0);
    if ex.overflow || !v.is_finite() { 0.0 } else { v }
}

/// One macro primitive: exposure and the polygon.
struct Prim {
    exp: bool,
    pts: Vec<Pt>,
}

/// A macro's primitives for given parameters, in the unit of the file.
fn macro_shapes(body: &[String], params: &[f64]) -> Result<Vec<Prim>, String> {
    let mut vars: Vars = HashMap::new();
    vars.insert("0".to_string(), 0.0);
    for (k, p) in params.iter().enumerate() {
        vars.insert((k + 1).to_string(), *p);
    }
    let mut out = Vec::new();
    for raw in body {
        let t = js::trim(raw);
        let tc: Vec<char> = t.chars().collect();
        if tc.is_empty() || (tc[0] == '0' && tc.get(1).is_some_and(|c| js::is_ws(*c))) {
            continue;
        }
        if tc[0] == '$' {
            // /^\$(\d+)\s*=(.*)$/
            let (d, mut j) = digits_at(&tc, 1);
            if !d.is_empty() {
                while j < tc.len() && js::is_ws(tc[j]) {
                    j += 1;
                }
                if j < tc.len() && tc[j] == '=' && !tc[j + 1..].iter().any(|c| line_term(*c)) {
                    let rest: String = tc[j + 1..].iter().collect();
                    let v = eval_expr(&rest, &vars);
                    vars.insert(num_key(&d), v);
                }
            }
            continue;
        }
        let a: Vec<&str> = t.split(',').map(js::trim).collect();
        let code = js::str_to_number(a[0]);
        let v = |k: usize| eval_expr(a.get(k).copied().unwrap_or("0"), &vars);
        let exp = v(1) != 0.0;
        if code == 1.0 {
            let (d, cx, cy, r) = (v(2), v(3), v(4), v(5));
            out.push(Prim { exp, pts: rot(circle_pts(cx, cy, d / 2.0, 32.0), r, 0.0, 0.0) });
        } else if code == 20.0 {
            let (w, x1, y1, x2, y2, r) = (v(2), v(3), v(4), v(5), v(6), v(7));
            let a2 = (y2 - y1).jatan2(x2 - x1);
            let (nx, ny) = (-a2.jsin() * w / 2.0, a2.jcos() * w / 2.0);
            out.push(Prim {
                exp,
                pts: rot(vec![[x1 + nx, y1 + ny], [x2 + nx, y2 + ny], [x2 - nx, y2 - ny], [x1 - nx, y1 - ny]], r, 0.0, 0.0),
            });
        } else if code == 21.0 {
            let (w, h, cx, cy, r) = (v(2), v(3), v(4), v(5), v(6));
            out.push(Prim {
                exp,
                pts: rot(
                    vec![
                        [cx - w / 2.0, cy - h / 2.0],
                        [cx + w / 2.0, cy - h / 2.0],
                        [cx + w / 2.0, cy + h / 2.0],
                        [cx - w / 2.0, cy + h / 2.0],
                    ],
                    r,
                    0.0,
                    0.0,
                ),
            });
        } else if code == 22.0 {
            let (w, h, x, y, r) = (v(2), v(3), v(4), v(5), v(6));
            out.push(Prim { exp, pts: rot(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]], r, 0.0, 0.0) });
        } else if code == 4.0 {
            let n = js::max(0.0, js::round(v(2)));
            if n > MAX_POINTS {
                return Err("Gerber macro outline is too large".to_string());
            }
            let mut pts = Vec::new();
            let mut k = 0.0;
            while k <= n {
                pts.push([v((3.0 + 2.0 * k) as usize), v((4.0 + 2.0 * k) as usize)]);
                k += 1.0;
            }
            let keep = if n > 0.0 { (n + 1.0) as usize } else { 0 };
            pts.truncate(keep);
            out.push(Prim { exp, pts: rot(pts, v((3.0 + 2.0 * (n + 1.0)) as usize), 0.0, 0.0) });
        } else if code == 5.0 {
            let n = js::max(3.0, js::round(v(2)));
            if n > MAX_POINTS {
                return Err("Gerber macro polygon is too large".to_string());
            }
            let (cx, cy, d, r) = (v(3), v(4), v(5), v(6));
            out.push(Prim { exp, pts: rot(circle_pts(cx, cy, d / 2.0, n), r, 0.0, 0.0) });
        } else if code == 7.0 {
            let (cx, cy, od, id, r) = (v(2), v(3), v(4), v(5), v(8));
            out.push(Prim { exp, pts: rot(circle_pts(cx, cy, od / 2.0, 32.0), r, 0.0, 0.0) });
            out.push(Prim { exp: false, pts: rot(circle_pts(cx, cy, id / 2.0, 32.0), r, 0.0, 0.0) });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Excellon

fn attrs(color: &str) -> Attrs {
    Attrs { stroke: Some(color.to_string()), fill: None, rule: None }
}

/// The JS's `val` of readExcellon: an Excellon coordinate in the file's unit.
fn excellon_val(s: &str, metric: bool, lz: Option<bool>) -> f64 {
    if s.contains('.') {
        return parse_float(s);
    }
    let neg = s.starts_with('-');
    let digits = s.trim_start_matches(['-', '+']);
    let total = 6usize;
    let d = if metric { 3 } else { 4 };
    let p = if lz != Some(false) { pad_end(digits, total) } else { pad_start(digits, total) };
    let v = parse_int_digits(&p) / 10f64.powi(d);
    if neg { -v } else { v }
}

/// `/^X(-?[\d.]+)?(?:Y(-?[\d.]+)?)?(?:G85X(-?[\d.]+)?(?:Y(-?[\d.]+)?)?)?/` → the four optional numbers.
fn excellon_xy(b: &[char]) -> Option<[Option<String>; 4]> {
    if b.first() != Some(&'X') {
        return None;
    }
    let mut out: [Option<String>; 4] = [None, None, None, None];
    let mut i = 1usize;
    if let Some((t, j)) = signed_num_at(b, i) {
        out[0] = Some(t);
        i = j;
    }
    if b.get(i) == Some(&'Y') {
        i += 1;
        if let Some((t, j)) = signed_num_at(b, i) {
            out[1] = Some(t);
            i = j;
        }
    }
    if b.get(i) == Some(&'G') && b.get(i + 1) == Some(&'8') && b.get(i + 2) == Some(&'5') && b.get(i + 3) == Some(&'X') {
        i += 4;
        if let Some((t, j)) = signed_num_at(b, i) {
            out[2] = Some(t);
            i = j;
        }
        if b.get(i) == Some(&'Y') {
            i += 1;
            if let Some((t, _)) = signed_num_at(b, i) {
                out[3] = Some(t);
            }
        }
    }
    Some(out)
}

/// `/X(-?[\d.]+)?Y(-?[\d.]+)?/` anywhere in the line → the two optional numbers.
fn excellon_move(b: &[char]) -> Option<[Option<String>; 2]> {
    for i in 0..b.len() {
        if b[i] != 'X' {
            continue;
        }
        let mut j = i + 1;
        let mut x = None;
        if let Some((t, k)) = signed_num_at(b, j) {
            if b.get(k) == Some(&'Y') {
                x = Some(t);
                j = k;
            }
        }
        if b.get(j) != Some(&'Y') {
            continue;
        }
        j += 1;
        let y = signed_num_at(b, j).map(|(t, _)| t);
        return Some([x, y]);
    }
    None
}

fn read_excellon(text: &[char], cv: &mut Canvas, stats: &mut GerberStats, notes: &mut Vec<String>) {
    let mut metric = false;
    let mut lz: Option<bool> = None;
    let mut tools: HashMap<String, f64> = HashMap::new();
    let mut cur: Option<f64> = None;
    let mut body = false;
    let mut in_rout = false;
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut holes: Vec<(f64, f64, f64)> = Vec::new();
    let mut slots: Vec<(f64, Vec<Pt>)> = Vec::new();
    let mut route_path: Vec<Pt> = Vec::new();
    let full_text: String = text.iter().collect();
    let head3000: String = text.iter().take(3000).collect();
    if !(head3000.contains("LZ") || head3000.contains("TZ")) {
        // not stated: leading zeros omitted unless the digit strings are all full length
        let mut toks = 0usize;
        let mut full = 0usize;
        let mut i = 0usize;
        while i < text.len() {
            if text[i] == 'X' || text[i] == 'Y' {
                let mut j = i + 1;
                if text.get(j) == Some(&'-') {
                    j += 1;
                }
                let (d, e) = digits_at(text, j);
                if !d.is_empty() && (e >= text.len() || matches!(text[e], 'X' | 'Y' | 'G' | 'M') || js::is_ws(text[e])) {
                    toks += 1;
                    if d.len() >= 6 {
                        full += 1;
                    }
                    i = e;
                    continue;
                }
            }
            i += 1;
        }
        lz = Some(toks > 0 && (full as f64) / (toks as f64) > 0.9);
    }
    let to_mm = |v: f64, metric: bool| if metric { v } else { v * 25.4 };
    // text.split(/\r?\n/)
    let mut lines: Vec<&str> = full_text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    for (k, l) in lines.iter_mut().enumerate() {
        if k < last {
            if let Some(s) = l.strip_suffix('\r') {
                *l = s;
            }
        }
    }
    for raw in lines {
        let ln = js::trim(raw);
        let b: Vec<char> = ln.chars().collect();
        if b.is_empty() || b[0] == ';' {
            continue;
        }
        let has_xy = b.iter().any(|c| *c == 'X' || *c == 'Y');
        if !body {
            if ln.starts_with("M48") {
                continue;
            }
            if ln.starts_with("METRIC") || ln.starts_with("INCH") {
                metric = ln.starts_with("METRIC");
                if ln.contains("LZ") {
                    lz = Some(true);
                }
                if ln.contains("TZ") {
                    lz = Some(false);
                }
                continue;
            }
            if ln.starts_with("FMAT") {
                continue;
            }
            if let Some((t, c)) = tool_def(ln) {
                tools.insert(num_key(&t), parse_float(&c));
                continue;
            }
            if ln == "%" || ln == "M95" {
                body = true;
            }
            continue;
        }
        if ln.starts_with("M30") || ln.starts_with("M00") {
            break;
        }
        if ln.starts_with("METRIC") || ln.starts_with("INCH") {
            metric = ln.starts_with("METRIC");
            if ln.contains("LZ") {
                lz = Some(true);
            }
            if ln.contains("TZ") {
                lz = Some(false);
            }
            continue;
        }
        if ln.starts_with("M71") {
            metric = true;
            continue;
        }
        if ln.starts_with("M72") {
            metric = false;
            continue;
        }
        if (ln.starts_with("G90") || ln.starts_with("G91") || ln.starts_with("G05") || ln.starts_with("G93") || ln.starts_with('%'))
            && !has_xy
        {
            continue;
        }
        if let Some((t, c)) = tool_def(ln) {
            if !has_xy {
                tools.insert(num_key(&t), parse_float(&c));
                continue;
            }
        }
        if b[0] == 'T' {
            let (d, e) = digits_at(&b, 1);
            if !d.is_empty() && e == b.len() {
                cur = Some(parse_int_digits(&d));
                continue;
            }
        }
        if ln.starts_with("M15") {
            in_rout = true;
            route_path = vec![[x, y]];
            continue;
        }
        if ln.starts_with("M16") || ln.starts_with("M17") {
            if in_rout && route_path.len() > 1 && cur.is_some_and(truthy) {
                slots.push((tools.get(&js::num_to_string(cur.unwrap_or(f64::NAN))).copied().unwrap_or(0.0), route_path.clone()));
            }
            in_rout = false;
            continue;
        }
        if ln.starts_with("G00") || ln.starts_with("G01") {
            if let Some(m) = excellon_move(&b) {
                if let Some(s) = &m[0] {
                    x = to_mm(excellon_val(s, metric, lz), metric);
                }
                if let Some(s) = &m[1] {
                    y = to_mm(excellon_val(s, metric, lz), metric);
                }
                if in_rout {
                    route_path.push([x, y]);
                }
            }
            if ln.starts_with("G00") && in_rout {
                route_path = vec![[x, y]];
            }
            continue;
        }
        if let Some(m) = excellon_xy(&b) {
            if let Some(s) = &m[0] {
                x = to_mm(excellon_val(s, metric, lz), metric);
            }
            if let Some(s) = &m[1] {
                y = to_mm(excellon_val(s, metric, lz), metric);
            }
            let tool_d =
                |cur: Option<f64>, tools: &HashMap<String, f64>| cur.and_then(|c| tools.get(&js::num_to_string(c)).copied()).unwrap_or(0.0);
            if m[2].is_some() || ln.contains("G85") {
                let x2 = m[2].as_ref().map_or(x, |s| to_mm(excellon_val(s, metric, lz), metric));
                let y2 = m[3].as_ref().map_or(y, |s| to_mm(excellon_val(s, metric, lz), metric));
                slots.push((tool_d(cur, &tools), vec![[x, y], [x2, y2]]));
                x = x2;
                y = y2;
            } else if !in_rout && cur.is_some_and(truthy) {
                holes.push((x, y, tool_d(cur, &tools)));
            } else if in_rout {
                route_path.push([x, y]);
            }
            continue;
        }
        if b[0] == 'Y' {
            if let Some((t, _)) = signed_num_at(&b, 1) {
                y = to_mm(excellon_val(&t, metric, lz), metric);
                if !in_rout && cur.is_some_and(truthy) {
                    holes.push((x, y, tools.get(&js::num_to_string(cur.unwrap_or(f64::NAN))).copied().unwrap_or(0.0)));
                }
            }
        }
    }
    let layer = "Drill";
    let dmm = |d: f64| to_mm(d, metric);
    for h in &holes {
        cv.circle(layer, h.0, h.1, js::max(dmm(h.2) / 2.0, 0.01), &attrs(C_DRILL));
    }
    for s in &slots {
        let w = js::max(dmm(s.0), 0.02);
        for k in 0..s.1.len().saturating_sub(1) {
            cv.poly(layer, &stadium(s.1[k][0], s.1[k][1], s.1[k + 1][0], s.1[k + 1][1], w), true, &attrs(C_DRILL));
        }
    }
    stats.holes = holes.len() as u64;
    stats.slots = slots.len() as u64;
    notes.push(format!(
        "Drill file: {} holes, {} slots, {} tools; coordinates read as {}{}.",
        holes.len(),
        slots.len(),
        tools.len(),
        if metric { "millimeters" } else { "inches" },
        if lz != Some(false) { " (leading zeros kept)" } else { " (leading zeros omitted)" }
    ));
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Gerber

#[derive(Clone)]
enum Obj {
    Track { a: Pt, b: Pt, w: f64 },
    Poly(Vec<Pt>),
    Circle { cx: f64, cy: f64, r: f64 },
    Arc { cx: f64, cy: f64, r: f64, a0: f64, sweep: f64 },
    Region(Vec<Vec<Pt>>),
}
fn shift(o: &Obj, dx: f64, dy: f64) -> Obj {
    let sh = |p: &Pt| [p[0] + dx, p[1] + dy];
    match o {
        Obj::Track { a, b, w } => Obj::Track { a: sh(a), b: sh(b), w: *w },
        Obj::Poly(p) => Obj::Poly(p.iter().map(sh).collect()),
        Obj::Circle { cx, cy, r } => Obj::Circle { cx: cx + dx, cy: cy + dy, r: *r },
        Obj::Arc { cx, cy, r, a0, sweep } => Obj::Arc { cx: cx + dx, cy: cy + dy, r: *r, a0: *a0, sweep: *sweep },
        Obj::Region(c) => Obj::Region(c.iter().map(|q| q.iter().map(sh).collect()).collect()),
    }
}

struct Ap {
    t: String,
    p: Vec<f64>,
}
struct Sr {
    x: f64,
    y: f64,
    i: f64,
    j: f64,
}

/// The step-and-repeat of the objects from `start` on. Each pass copies what the list holds then (the copies of the passes before
/// included), as the JS's `objs.slice(srStart)` inside the loops does.
fn replicate(objs: &mut Vec<Obj>, sr: &Sr, start: usize, mm: f64) -> Result<(), String> {
    if start >= objs.len() {
        return Ok(());
    }
    let mut ix = 0.0;
    while ix < sr.x {
        let mut iy = 0.0;
        while iy < sr.y {
            if !(ix == 0.0 && iy == 0.0) {
                let (dx, dy) = (ix * sr.i * mm, iy * sr.j * mm);
                let copies: Vec<Obj> = objs[start..].iter().map(|o| shift(o, dx, dy)).collect();
                objs.extend(copies);
                if objs.len() > MAX_OBJECTS {
                    return Err("Gerber step and repeat is too large".to_string());
                }
            }
            iy += 1.0;
        }
        ix += 1.0;
    }
    Ok(())
}

/// `/^[A-Za-z_][\w.$]*/` → the type text and the index after it.
fn ap_type_at(b: &[char], i: usize) -> Option<(String, usize)> {
    if i >= b.len() || !(b[i].is_ascii_alphabetic() || b[i] == '_') {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == '_' || b[j] == '.' || b[j] == '$') {
        j += 1;
    }
    Some((b[i..j].iter().collect(), j))
}

/// The main data-block regular expression `^(?:G0?([123]))?(?:X(-?[\d.]+))?(?:Y(-?[\d.]+))?(?:I(-?[\d.]+))?(?:J(-?[\d.]+))?(?:D0?([123]))?$`:
/// (G code, X, Y, I, J, D code), each present or not.
type Move = (Option<char>, Option<String>, Option<String>, Option<String>, Option<String>, Option<char>);
fn move_block(b: &[char]) -> Option<Move> {
    let mut i = 0usize;
    let mut g = None;
    if b.first() == Some(&'G') {
        let mut j = 1usize;
        if b.get(j) == Some(&'0') {
            j += 1;
        }
        if let Some(c) = b.get(j).copied().filter(|c| matches!(c, '1' | '2' | '3')) {
            g = Some(c);
            i = j + 1;
        } else if b.get(1) == Some(&'0') && matches!(b.get(1), Some('0')) {
            // "G0" followed by a digit that is not 1..3: the optional group is skipped and "G" is left over
            return None;
        }
    }
    let take = |letter: char, i: &mut usize| -> Option<Option<String>> {
        if b.get(*i) == Some(&letter) {
            let (t, j) = signed_num_at(b, *i + 1)?;
            *i = j;
            Some(Some(t))
        } else {
            Some(None)
        }
    };
    let x = take('X', &mut i)?;
    let y = take('Y', &mut i)?;
    let ii = take('I', &mut i)?;
    let jj = take('J', &mut i)?;
    let mut d = None;
    if b.get(i) == Some(&'D') {
        let mut j = i + 1;
        if b.get(j) == Some(&'0') {
            j += 1;
        }
        if let Some(c) = b.get(j).copied().filter(|c| matches!(c, '1' | '2' | '3')) {
            d = Some(c);
            i = j + 1;
        }
    }
    if i != b.len() {
        return None;
    }
    Some((g, x, y, ii, jj, d))
}

/// What the file's data blocks and the aperture table make: the arc through the end point.
struct ArcOut {
    cx: f64,
    cy: f64,
    r: f64,
    a0: f64,
    sweep: f64,
}

pub fn read_gerber(bytes: &[u8], file_name: &str) -> Result<GerberResult, String> {
    let text: Vec<char> = bytes.iter().map(|b| char::from(*b)).collect();
    let mut cv = Canvas::new(1.0);
    let mut notes: Vec<String> = Vec::new();
    let mut stats = GerberStats::default();
    let ext: String = {
        // /\.([A-Za-z0-9]+)$/
        let chars: Vec<char> = file_name.chars().collect();
        let mut j = chars.len();
        while j > 0 && chars[j - 1].is_ascii_alphanumeric() {
            j -= 1;
        }
        if j > 0 && j < chars.len() && chars[j - 1] == '.' { chars[j..].iter().collect::<String>().to_lowercase() } else { String::new() }
    };
    let head2000: Vec<char> = text.iter().take(2000).copied().collect();
    let has_fs4000 = {
        let h: String = text.iter().take(4000).collect();
        h.contains("%FS")
    };
    if excellon_head(&head2000) && !has_fs4000 {
        read_excellon(&text, &mut cv, &mut stats, &mut notes);
        let empty = cv.empty();
        return Ok(GerberResult { svg: cv.to_svg(), notes, stats, empty });
    }
    {
        let h: String = text.iter().take(5000).collect();
        let hb: Vec<char> = h.chars().collect();
        let has_d = (0..hb.len().saturating_sub(2)).any(|i| hb[i] == 'D' && hb[i + 1] == '0' && matches!(hb[i + 2], '1' | '2' | '3'));
        if !(h.contains("%FS") || h.contains("%MO") || h.contains("G04") || has_d) {
            return Err("Not a Gerber (RS-274X) or Excellon drill file".to_string());
        }
    }
    // ---- split into extended (%...%) and data (...*) blocks
    struct Block {
        ext: bool,
        t: String,
    }
    let mut blocks: Vec<Block> = Vec::new();
    let n = text.len();
    let mut i = 0usize;
    while i < n {
        let c = text[i];
        if c == '%' {
            let j = text[i + 1..].iter().position(|q| *q == '%').map(|p| p + i + 1);
            let end = j.unwrap_or(n);
            let body: String = text[i + 1..end].iter().collect();
            for b in body.split('*') {
                let t = js::trim(b);
                if !t.is_empty() {
                    blocks.push(Block { ext: true, t: t.to_string() });
                }
            }
            i = j.map_or(n, |j| j + 1);
        } else if c == '*' || c <= ' ' {
            i += 1;
        } else {
            let j = text[i..].iter().position(|q| *q == '*').map(|p| p + i);
            let end = j.unwrap_or(n);
            let t: String = text[i..end].iter().filter(|q| !js::is_ws(**q)).collect();
            if !t.is_empty() {
                blocks.push(Block { ext: false, t });
            }
            i = j.map_or(n, |j| j + 1);
        }
    }
    // zero: 'L' (leading zeros omitted: pad at the start) or 'T'
    let (mut fs_zero_l, mut fs_abs, mut fs_xi, mut fs_xd, mut fs_yi, mut fs_yd) = (true, true, 2usize, 4usize, 2usize, 4usize);
    let mut mm = 1.0f64;
    let mut apertures: HashMap<String, Ap> = HashMap::new();
    let mut macros: HashMap<String, Vec<String>> = HashMap::new();
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut cur: Option<String> = None;
    let mut interp = 1u8;
    let mut multi = true;
    let mut polarity = 'D';
    let mut in_region = false;
    let mut region: Option<Vec<Pt>> = None;
    let mut region_contours: Vec<Vec<Pt>> = Vec::new();
    let mut file_function = String::new();
    let mut objs: Vec<Obj> = Vec::new();
    let mut sr: Option<Sr> = None;
    let mut sr_start = 0usize;
    let mut cur_macro: Option<String> = None;

    for blk in &blocks {
        let t = blk.t.as_str();
        let b: Vec<char> = t.chars().collect();
        if blk.ext {
            if t.starts_with("FS") {
                // /^FS([LTD])([AI])X(\d)(\d)Y(\d)(\d)/
                if b.len() >= 10
                    && matches!(b[2], 'L' | 'T' | 'D')
                    && matches!(b[3], 'A' | 'I')
                    && b[4] == 'X'
                    && b[5].is_ascii_digit()
                    && b[6].is_ascii_digit()
                    && b[7] == 'Y'
                    && b[8].is_ascii_digit()
                    && b[9].is_ascii_digit()
                {
                    fs_zero_l = b[2] != 'T';
                    fs_abs = b[3] == 'A';
                    fs_xi = b[5].to_digit(10).unwrap_or(0) as usize;
                    fs_xd = b[6].to_digit(10).unwrap_or(0) as usize;
                    fs_yi = b[8].to_digit(10).unwrap_or(0) as usize;
                    fs_yd = b[9].to_digit(10).unwrap_or(0) as usize;
                    continue;
                }
            }
            if t.starts_with("MOMM") || t.starts_with("MOIN") {
                mm = if t.starts_with("MOMM") { 1.0 } else { 25.4 };
                continue;
            }
            if t.starts_with("ADD") {
                // /^ADD(\d+)([A-Za-z_][\w.$]*),?(.*)$/
                let (d, j) = digits_at(&b, 3);
                if !d.is_empty() {
                    if let Some((ty, mut k)) = ap_type_at(&b, j) {
                        if b.get(k) == Some(&',') {
                            k += 1;
                        }
                        if !b[k..].iter().any(|c| line_term(*c)) {
                            let tail: String = b[k..].iter().collect();
                            let p: Vec<f64> = if tail.is_empty() {
                                Vec::new()
                            } else {
                                tail.split('X')
                                    .map(|v| {
                                        let f = parse_float(v);
                                        if truthy(f) { f } else { 0.0 }
                                    })
                                    .collect()
                            };
                            apertures.insert(format!("D{}", num_key(&d)), Ap { t: ty, p });
                            continue;
                        }
                    }
                }
            }
            if t.starts_with("AM") && b.len() > 2 && !b[2..].iter().any(|c| line_term(*c)) {
                let nm: String = b[2..].iter().collect();
                macros.insert(nm.clone(), Vec::new());
                cur_macro = Some(nm);
                continue;
            }
            if t.starts_with("LP") && b.len() > 2 && (b[2] == 'D' || b[2] == 'C') {
                polarity = b[2];
                continue;
            }
            if let Some(rest) = t.strip_prefix("TF.FileFunction,") {
                if !rest.chars().any(line_term) {
                    // m[1].split(',').slice(0, 3).join(' '); the replace of "Copper,L<n>,<w>" cannot match once the commas are gone
                    file_function = rest.split(',').take(3).collect::<Vec<_>>().join(" ");
                    continue;
                }
            }
            if t.starts_with("SR") {
                // /^SR(?:X(\d+))?(?:Y(\d+))?(?:I([-\d.]+))?(?:J([-\d.]+))?$/
                let mut k = 2usize;
                let mut m: [Option<String>; 4] = [None, None, None, None];
                if b.get(k) == Some(&'X') {
                    let (d, e) = digits_at(&b, k + 1);
                    if !d.is_empty() {
                        m[0] = Some(d);
                        k = e;
                    }
                }
                if b.get(k) == Some(&'Y') {
                    let (d, e) = digits_at(&b, k + 1);
                    if !d.is_empty() {
                        m[1] = Some(d);
                        k = e;
                    }
                }
                if b.get(k) == Some(&'I') {
                    if let Some((d, e)) = loose_num_at(&b, k + 1) {
                        m[2] = Some(d);
                        k = e;
                    }
                }
                if b.get(k) == Some(&'J') {
                    if let Some((d, e)) = loose_num_at(&b, k + 1) {
                        m[3] = Some(d);
                        k = e;
                    }
                }
                if k == b.len() {
                    if let Some(s) = sr.take() {
                        replicate(&mut objs, &s, sr_start, mm)?;
                    }
                    if m[0].is_some() || m[1].is_some() {
                        let cnt = |s: &Option<String>| {
                            s.as_ref().map_or(1.0, |d| {
                                let v = parse_int_digits(d);
                                if truthy(v) { v } else { 1.0 }
                            })
                        };
                        let fl = |s: &Option<String>| {
                            s.as_ref().map_or(0.0, |d| {
                                let v = parse_float(d);
                                if truthy(v) { v } else { 0.0 }
                            })
                        };
                        sr = Some(Sr { x: cnt(&m[0]), y: cnt(&m[1]), i: fl(&m[2]), j: fl(&m[3]) });
                        sr_start = objs.len();
                    }
                    continue;
                }
            }
            if let Some(name) = &cur_macro {
                if b.first().is_some_and(|c| c.is_ascii_digit() || *c == '$') {
                    if let Some(body) = macros.get_mut(name) {
                        body.push(t.to_string());
                    }
                }
            }
            continue;
        }
        cur_macro = None;
        if t.starts_with("G04") {
            continue;
        }
        if t == "M02" || t == "M00" {
            break;
        }
        match t {
            "G70" => {
                mm = 25.4;
                continue;
            }
            "G71" => {
                mm = 1.0;
                continue;
            }
            "G90" => {
                fs_abs = true;
                continue;
            }
            "G91" => {
                fs_abs = false;
                continue;
            }
            "G74" => {
                multi = false;
                continue;
            }
            "G75" => {
                multi = true;
                continue;
            }
            "G36" => {
                in_region = true;
                region = None;
                region_contours = Vec::new();
                continue;
            }
            "G37" => {
                if let Some(r) = region.take() {
                    if r.len() > 2 {
                        region_contours.push(r);
                    }
                }
                if !region_contours.is_empty() {
                    emit(&mut objs, &mut stats, polarity, Obj::Region(std::mem::take(&mut region_contours)));
                    stats.regions += 1;
                }
                region_contours = Vec::new();
                in_region = false;
                region = None;
                continue;
            }
            _ => {}
        }
        // /^D(\d+)$/ with a number of 10 or more: the aperture in use
        if b.first() == Some(&'D') {
            let (d, e) = digits_at(&b, 1);
            if !d.is_empty() && e == b.len() && parse_int_digits(&d) >= 10.0 {
                cur = Some(format!("D{}", num_key(&d)));
                continue;
            }
        }
        let Some((g, xs, ys, is_, js_, d)) = move_block(&b) else { continue };
        if !(xs.is_some() || ys.is_some() || d.is_some() || g.is_some()) {
            continue;
        }
        if let Some(c) = g {
            interp = (c as u8) - b'0';
        }
        let coord = |s: &Option<String>, ints: usize, decs: usize| -> Option<f64> {
            let s = s.as_ref()?;
            if s.is_empty() {
                return None;
            }
            let neg = s.starts_with('-');
            let dg = s.trim_start_matches(['-', '+']);
            if dg.contains('.') {
                return Some(parse_float(s));
            }
            let total = ints + decs;
            let p = if fs_zero_l { pad_start(dg, total) } else { pad_end(dg, total) };
            let v = parse_int_digits(&p) / 10f64.powi(decs as i32);
            Some(if neg { -v } else { v })
        };
        let nxv = coord(&xs, fs_xi, fs_xd);
        let nyv = coord(&ys, fs_yi, fs_yd);
        let iv = coord(&is_, fs_xi, fs_xd);
        let jv = coord(&js_, fs_yi, fs_yd);
        let nx = match nxv {
            None => x,
            Some(v) => {
                if fs_abs {
                    v * mm
                } else {
                    x + v * mm
                }
            }
        };
        let ny = match nyv {
            None => y,
            Some(v) => {
                if fs_abs {
                    v * mm
                } else {
                    y + v * mm
                }
            }
        };
        if d == Some('2') {
            if in_region {
                if let Some(r) = region.take() {
                    if r.len() > 2 {
                        region_contours.push(r);
                    }
                }
                region = Some(vec![[nx, ny]]);
            }
            x = nx;
            y = ny;
            continue;
        }
        if d == Some('3') {
            flash(&apertures, &macros, cur.as_deref(), nx, ny, mm, &mut objs, &mut stats, polarity)?;
            x = nx;
            y = ny;
            continue;
        }
        if d == Some('1') || (d.is_none() && (xs.is_some() || ys.is_some())) {
            if interp == 1 {
                if in_region {
                    region.get_or_insert_with(|| vec![[x, y]]).push([nx, ny]);
                } else {
                    let w = match cur.as_ref().and_then(|k| apertures.get(k)) {
                        Some(ap) if matches!(ap.t.as_str(), "C" | "R" | "O") => ap.p.first().copied().unwrap_or(f64::NAN) * mm,
                        _ => 0.0,
                    };
                    emit(&mut objs, &mut stats, polarity, Obj::Track { a: [x, y], b: [nx, ny], w });
                    stats.tracks += 1;
                }
            } else {
                let arc = arc_to(x, y, nx, ny, iv.unwrap_or(0.0) * mm, jv.unwrap_or(0.0) * mm, interp == 2, multi);
                if in_region {
                    let reg = region.get_or_insert_with(|| vec![[x, y]]);
                    let nseg = js::max(2.0, (arc.sweep.abs() / 6.0).ceil());
                    if nseg > MAX_POINTS {
                        return Err("Gerber region arc is too large".to_string());
                    }
                    let mut k = 1.0;
                    while k <= nseg {
                        let a = (arc.a0 + arc.sweep * k / nseg) * PI / 180.0;
                        reg.push([arc.cx + arc.r * a.jcos(), arc.cy + arc.r * a.jsin()]);
                        k += 1.0;
                    }
                } else {
                    emit(&mut objs, &mut stats, polarity, Obj::Arc { cx: arc.cx, cy: arc.cy, r: arc.r, a0: arc.a0, sweep: arc.sweep });
                    stats.arcs += 1;
                }
            }
            x = nx;
            y = ny;
            continue;
        }
        x = nx;
        y = ny;
    }
    if let Some(s) = sr.take() {
        replicate(&mut objs, &s, sr_start, mm)?;
    }
    {
        let n_t = objs.iter().filter(|o| matches!(o, Obj::Track { .. })).count() as f64;
        let n_o = objs.len() as f64 - n_t;
        CAPN.with(|c| c.set(8));
        for cand in [8i64, 3, 0] {
            CAPN.with(|c| c.set(cand));
            let per = if cand > 0 { (2 * cand + 2) as f64 } else { 2.0 };
            if n_t * per + n_o * 20.0 < 44000.0 {
                break;
            }
        }
        if capn() == 0 {
            notes.push("Big layer: track widths are drawn as centerlines to stay under CadCraft's shape limit.".to_string());
        }
    }
    let name_of = if !file_function.is_empty() {
        file_function.clone()
    } else if let Some(n) = ext_name(&ext) {
        n.to_string()
    } else {
        // String(fileName).replace(/\.[^.]+$/, '') || 'Gerber'
        let stem = match file_name.rfind('.') {
            Some(p) if p + 1 < file_name.len() => &file_name[..p],
            _ => file_name,
        };
        if stem.is_empty() { "Gerber".to_string() } else { stem.to_string() }
    };
    let lower = name_of.to_lowercase();
    let color = if lower.contains("copper") {
        C_COPPER
    } else if lower.contains("silk") || lower.contains("legend") {
        C_SILK
    } else if lower.contains("mask") {
        C_MASK
    } else if lower.contains("paste") {
        C_PASTE
    } else if lower.contains("outline") || lower.contains("profile") || lower.contains("edge") {
        C_OUTLINE
    } else {
        C_OTHER
    };
    let layer = name_of.as_str();
    for o in &objs {
        match o {
            Obj::Track { a, b, w } => {
                if *w > 1e-6 && capn() > 0 {
                    cv.poly(layer, &stadium(a[0], a[1], b[0], b[1], *w), true, &attrs(color));
                } else {
                    cv.poly(layer, &[*a, *b], false, &attrs(color));
                }
            }
            Obj::Poly(p) => cv.poly(layer, p, true, &attrs(color)),
            Obj::Circle { cx, cy, r } => cv.circle(layer, *cx, *cy, *r, &attrs(color)),
            Obj::Arc { cx, cy, r, a0, sweep } => cv.arc(layer, *cx, *cy, *r, *a0, *a0 + *sweep, *sweep > 0.0, None, &attrs(color)),
            Obj::Region(c) => {
                cv.polys(layer, c, true, &Attrs { stroke: Some(color.to_string()), fill: Some(color.to_string()), rule: None })
            }
        }
    }
    if stats.clear_dropped > 0 {
        notes.push(format!(
            "Clear-polarity objects dropped: {} (they cut the copper in the file; here the dark objects are drawn without the cut-outs).",
            stats.clear_dropped
        ));
    }
    notes.push(format!(
        "{} tracks, {} pads, {} regions, {} arcs. Tracks and pads are drawn as outlines, regions as fills; track widths are kept, arc tracks are centerlines; aperture rotation / mirror and net attributes are not applied.",
        stats.tracks, stats.flashes, stats.regions, stats.arcs
    ));
    let empty = cv.empty();
    Ok(GerberResult { svg: cv.to_svg(), notes, stats, empty })
}

/// `/^\s*(;[^\n]*\n\s*)*M48/m` on the head of the file.
fn excellon_head(h: &[char]) -> bool {
    let line_start = |p: usize| p == 0 || matches!(h[p - 1], '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for p in 0..=h.len() {
        if p < h.len() && !line_start(p) {
            continue;
        }
        if p == h.len() {
            // a position at the very end can only match an empty line start after a terminator
            if p == 0 || !matches!(h[p - 1], '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                continue;
            }
        }
        let mut i = p;
        loop {
            while i < h.len() && js::is_ws(h[i]) {
                i += 1;
            }
            if i < h.len() && h[i] == ';' {
                match h[i..].iter().position(|c| *c == '\n') {
                    Some(q) => {
                        i += q + 1;
                        continue;
                    }
                    None => break,
                }
            }
            break;
        }
        if h.get(i) == Some(&'M') && h.get(i + 1) == Some(&'4') && h.get(i + 2) == Some(&'8') {
            return true;
        }
    }
    false
}

fn emit(objs: &mut Vec<Obj>, stats: &mut GerberStats, polarity: char, o: Obj) {
    if polarity == 'C' {
        stats.clear_dropped += 1;
        return;
    }
    objs.push(o);
}

/// `arcTo`: the circle through the start point (x, y) and the end point, from the I J offsets.
fn arc_to(x: f64, y: f64, nx: f64, ny: f64, i: f64, j: f64, cw: bool, multi: bool) -> ArcOut {
    let cands: Vec<Pt> = if multi { vec![[x + i, y + j]] } else { vec![[x + i, y + j], [x - i, y + j], [x + i, y - j], [x - i, y - j]] };
    let mut best: Option<(f64, f64, f64, f64)> = None; // cx, cy, err, r
    for [cx, cy] in cands {
        let r1 = js::hypot(x - cx, y - cy);
        let r2 = js::hypot(nx - cx, ny - cy);
        let err = (r1 - r2).abs();
        if best.is_none_or(|b| err < b.2) {
            best = Some((cx, cy, err, (r1 + r2) / 2.0));
        }
    }
    let (bcx, bcy, _, br) = best.unwrap_or((f64::NAN, f64::NAN, f64::NAN, f64::NAN));
    let a0 = (y - bcy).jatan2(x - bcx) * 180.0 / PI;
    let a1 = (ny - bcy).jatan2(nx - bcx) * 180.0 / PI;
    let mut sweep = a1 - a0;
    let mut guard = 0;
    if cw {
        while sweep >= 0.0 && guard < 100_000 {
            sweep -= 360.0;
            guard += 1;
        }
    } else {
        while sweep <= 0.0 && guard < 100_000 {
            sweep += 360.0;
            guard += 1;
        }
    }
    if (x - nx).abs() < 1e-9 && (y - ny).abs() < 1e-9 {
        sweep = if cw { -360.0 } else { 360.0 };
    }
    ArcOut { cx: bcx, cy: bcy, r: br, a0, sweep }
}

/// `flash(px, py)`: the aperture drawn at a point.
fn flash(
    apertures: &HashMap<String, Ap>,
    macros: &HashMap<String, Vec<String>>,
    cur: Option<&str>,
    px: f64,
    py: f64,
    mm: f64,
    objs: &mut Vec<Obj>,
    stats: &mut GerberStats,
    polarity: char,
) -> Result<(), String> {
    let Some(ap) = cur.and_then(|k| apertures.get(k)) else { return Ok(()) };
    let s = mm;
    let p = |k: usize| ap.p.get(k).copied();
    let pn = |k: usize| p(k).unwrap_or(f64::NAN);
    let hole = |k: usize| match p(k) {
        Some(v) if truthy(v) => v * s / 2.0,
        _ => 0.0,
    };
    match ap.t.as_str() {
        "C" => {
            let pts = circle_pts(px, py, pn(0) * s / 2.0, 24.0);
            let h = hole(1);
            emit(objs, stats, polarity, Obj::Poly(pts));
            if h != 0.0 {
                emit(objs, stats, polarity, Obj::Circle { cx: px, cy: py, r: h });
            }
        }
        "R" => {
            let w = pn(0) * s;
            let h = p(1).unwrap_or(pn(0)) * s;
            let pts = vec![
                [px - w / 2.0, py - h / 2.0],
                [px + w / 2.0, py - h / 2.0],
                [px + w / 2.0, py + h / 2.0],
                [px - w / 2.0, py + h / 2.0],
            ];
            let ho = hole(2);
            emit(objs, stats, polarity, Obj::Poly(pts));
            if ho != 0.0 {
                emit(objs, stats, polarity, Obj::Circle { cx: px, cy: py, r: ho });
            }
        }
        "O" => {
            let w = pn(0) * s;
            let h = p(1).unwrap_or(pn(0)) * s;
            let r = js::min(w, h) / 2.0;
            let mut pts: Vec<Pt> = Vec::new();
            if w >= h {
                let d = (w - h) / 2.0;
                for k in 0..=8 {
                    let t = -PI / 2.0 + PI * f64::from(k) / 8.0;
                    pts.push([px + d + r * t.jcos(), py + r * t.jsin()]);
                }
                for k in 0..=8 {
                    let t = PI / 2.0 + PI * f64::from(k) / 8.0;
                    pts.push([px - d + r * t.jcos(), py + r * t.jsin()]);
                }
            } else {
                let d = (h - w) / 2.0;
                for k in 0..=8 {
                    let t = PI * f64::from(k) / 8.0;
                    pts.push([px + r * t.jcos(), py + d + r * t.jsin()]);
                }
                for k in 0..=8 {
                    let t = PI + PI * f64::from(k) / 8.0;
                    pts.push([px + r * t.jcos(), py - d + r * t.jsin()]);
                }
            }
            let ho = hole(2);
            emit(objs, stats, polarity, Obj::Poly(pts));
            if ho != 0.0 {
                emit(objs, stats, polarity, Obj::Circle { cx: px, cy: py, r: ho });
            }
        }
        "P" => {
            let d = pn(0) * s;
            let nn = js::max(
                3.0,
                js::round(match p(1) {
                    Some(v) if truthy(v) => v,
                    _ => 3.0,
                }),
            );
            if nn > MAX_POINTS {
                return Err("Gerber polygon aperture is too large".to_string());
            }
            let r = match p(2) {
                Some(v) if truthy(v) => v,
                _ => 0.0,
            };
            let pts = rot(circle_pts(px, py, d / 2.0, nn), r, px, py);
            let ho = match p(3) {
                Some(v) if truthy(v) => v * s / 2.0,
                _ => 0.0,
            };
            emit(objs, stats, polarity, Obj::Poly(pts));
            if ho != 0.0 {
                emit(objs, stats, polarity, Obj::Circle { cx: px, cy: py, r: ho });
            }
        }
        name => {
            let body = match macros.get(name) {
                Some(b) => b,
                None => {
                    if proto_name(name) {
                        return Err("body is not iterable".to_string());
                    }
                    return Ok(());
                }
            };
            let sh = macro_shapes(body, &ap.p)?;
            for q in sh.into_iter().filter(|q| q.exp) {
                let pts: Vec<Pt> = q.pts.iter().map(|[qx, qy]| [px + qx * s, py + qy * s]).collect();
                emit(objs, stats, polarity, Obj::Poly(pts));
            }
        }
    }
    stats.flashes += 1;
    Ok(())
}
