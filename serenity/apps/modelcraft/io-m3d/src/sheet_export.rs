//! io/sheet-export.js (0.16): the page of a sheet (the SVG the sheet model makes) as a flat list of shapes, texts and
//! pictures in page millimetres (y down), each with the layer it belongs to, plus `pickSheets` and the `clipLoop` of
//! sheet-dxf.js. It reads only our own SVG: g, svg (with viewBox), rect, line, circle, polygon, polyline, path (M L Z), text,
//! image. A small reader of the text stands in for the JavaScript's regular expressions, with the same matches.
//!
//! Where it differs: an entity such as `&#xD800;` (a lone surrogate half) gives U+FFFD, as a Rust string cannot hold it; an
//! entity named like an Object property (`&constructor;`) stays as written (the JavaScript puts a function's text there).

use crate::num::parse_float;
use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use std::collections::HashMap;

/// `LAYERS`.
pub const LAYERS: [&str; 8] = ["OUTLINE", "CREASE", "HIDDEN", "CUT", "FILL", "DIMENSIONS", "TEXT", "TITLEBLOCK"];
const KAPPA: f64 = 0.552_284_749_830_793_6;
const PASS: [&str; 8] =
    ["fill", "stroke", "stroke-width", "stroke-dasharray", "stroke-linecap", "fill-opacity", "font-size", "text-anchor"];

/// A path command: `['M',x,y]`, `['L',x,y]`, `['C',x1,y1,x2,y2,x,y]` or `['Z']`.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    M(f64, f64),
    L(f64, f64),
    C([f64; 6]),
    Z,
}

/// One thing on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Path {
        cmds: Vec<Cmd>,
        circle: Option<[f64; 3]>,
        fill: Option<String>,
        stroke: Option<String>,
        width: f64,
        dash: Option<Vec<f64>>,
        cap: String,
        opacity: f64,
        layer: String,
        clip: Option<[f64; 4]>,
    },
    Text {
        x: f64,
        y: f64,
        size: f64,
        anchor: String,
        angle: f64,
        fit: Option<f64>,
        text: String,
        fill: String,
        layer: String,
        clip: Option<[f64; 4]>,
    },
    Image {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        href: String,
        layer: String,
        clip: Option<[f64; 4]>,
    },
}

/// `sheetItems(svg)` → the page: width and height from the viewBox (NaN without one) and the items.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    pub items: Vec<Item>,
}

/// `pickSheets('1, 3-4', count)` → the sheets as 0-based indexes, or none (not a list of sheets).
pub fn pick_sheets(words: &str, count: f64) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::new();
    for part in words.split([',', ';']) {
        let t = js::trim(part);
        if t.is_empty() {
            continue;
        }
        let (a, b) = pick_range(t)?;
        if a < 1.0 || b < a || b > count {
            return None;
        }
        let mut i = a;
        while i <= b {
            let k = (i - 1.0) as usize;
            if !out.contains(&k) {
                out.push(k);
            }
            i += 1.0;
        }
    }
    if out.is_empty() {
        return None;
    }
    out.sort_unstable();
    Some(out)
}

/// `^\s*(\d{1,4})\s*(?:[-–]\s*(\d{1,4}))?\s*$` on an already trimmed text.
fn pick_range(t: &str) -> Option<(f64, f64)> {
    let ws = |s: &str| s.trim_start_matches(js::is_ws).to_string();
    let digits = |s: &str| {
        let n = s.chars().take_while(char::is_ascii_digit).count();
        (n, s.get(..n).unwrap_or("").to_string())
    };
    let (n, a) = digits(t);
    if n == 0 || n > 4 {
        return None;
    }
    let rest = ws(t.get(n..)?);
    if rest.is_empty() {
        let v: f64 = a.parse().ok()?;
        return Some((v, v));
    }
    let r = rest.strip_prefix('-').or_else(|| rest.strip_prefix('–'))?;
    let r = ws(r);
    let (m, b) = digits(&r);
    if m == 0 || m > 4 || !ws(r.get(m..)?).is_empty() {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

struct Node {
    tag: String,
    attr: HashMap<String, String>,
    kids: Vec<usize>,
    text: String,
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '&' {
            // &(#x[0-9a-fA-F]+|#\d+|\w+);
            let mut j = i + 1;
            let body_start = j;
            let hex = cs.get(j) == Some(&'#') && cs.get(j + 1) == Some(&'x');
            let dec = cs.get(j) == Some(&'#') && !hex;
            let mut ok = false;
            if hex {
                j += 2;
                let st = j;
                while cs.get(j).is_some_and(char::is_ascii_hexdigit) {
                    j += 1;
                }
                ok = j > st;
            } else if dec {
                j += 1;
                let st = j;
                while cs.get(j).is_some_and(char::is_ascii_digit) {
                    j += 1;
                }
                ok = j > st;
            }
            if !ok && !hex && !dec {
                j = body_start;
                while cs.get(j).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    j += 1;
                }
                ok = j > body_start;
            }
            if ok && cs.get(j) == Some(&';') {
                let e: String = cs[body_start..j].iter().collect();
                let rep: Option<String> = if hex || dec {
                    let n = if hex {
                        e.get(2..).map_or(f64::NAN, |h| cc_m3d::file::str_to_number(&format!("0x{h}")))
                    } else {
                        cc_m3d::file::str_to_number(e.get(1..).unwrap_or(""))
                    };
                    if n > 1_114_111.0 || n.is_nan() {
                        return Err(format!("Invalid code point {}", js::num_str(n)));
                    }
                    Some(char::from_u32(n as u32).unwrap_or('\u{fffd}').to_string())
                } else {
                    match e.as_str() {
                        "amp" => Some("&".into()),
                        "lt" => Some("<".into()),
                        "gt" => Some(">".into()),
                        "quot" => Some("\"".into()),
                        "apos" => Some("'".into()),
                        _ => None,
                    }
                };
                if let Some(r) = rep {
                    out.push_str(&r);
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    Ok(out)
}

fn is_w(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// One tag at `i` (`s[i] == '<'`): `<(/?)([A-Za-z][\w:-]*)((?:\s+[^\s=<>/]+\s*=\s*"[^"]*")*)\s*(/?)>`.
#[allow(clippy::type_complexity)]
fn read_tag(s: &[char], i: usize) -> Option<(bool, String, Vec<(String, String)>, bool, usize)> {
    let mut j = i + 1;
    let closing = s.get(j) == Some(&'/');
    if closing {
        j += 1;
    }
    if !s.get(j).is_some_and(char::is_ascii_alphabetic) {
        return None;
    }
    let st = j;
    while s.get(j).is_some_and(|c| is_w(*c) || *c == ':' || *c == '-') {
        j += 1;
    }
    let name: String = s[st..j].iter().collect();
    let mut attrs = Vec::new();
    loop {
        let mut k = j;
        while s.get(k).is_some_and(|c| js::is_ws(*c)) {
            k += 1;
        }
        if k == j {
            break;
        }
        let ns = k;
        while s.get(k).is_some_and(|c| !js::is_ws(*c) && !"=<>/".contains(*c)) {
            k += 1;
        }
        if k == ns {
            break;
        }
        let key: String = s[ns..k].iter().collect();
        while s.get(k).is_some_and(|c| js::is_ws(*c)) {
            k += 1;
        }
        if s.get(k) != Some(&'=') {
            break;
        }
        k += 1;
        while s.get(k).is_some_and(|c| js::is_ws(*c)) {
            k += 1;
        }
        if s.get(k) != Some(&'"') {
            break;
        }
        k += 1;
        let vs = k;
        while s.get(k).is_some_and(|c| *c != '"') {
            k += 1;
        }
        if s.get(k) != Some(&'"') {
            break;
        }
        attrs.push((key, s[vs..k].iter().collect()));
        j = k + 1;
    }
    while s.get(j).is_some_and(|c| js::is_ws(*c)) {
        j += 1;
    }
    let selfc = s.get(j) == Some(&'/');
    if selfc {
        j += 1;
    }
    if s.get(j) != Some(&'>') {
        return None;
    }
    Some((closing, name, attrs, selfc, j + 1))
}

fn find_seq(s: &[char], from: usize, pat: &str) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    let mut i = from;
    while i + p.len() <= s.len() {
        if s[i..i + p.len()] == p[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse(svg: &str) -> Result<Vec<Node>, String> {
    let s: Vec<char> = svg.chars().collect();
    let mut nodes = vec![Node { tag: String::new(), attr: HashMap::new(), kids: Vec::new(), text: String::new() }];
    let mut stack = vec![0usize];
    let mut i = 0;
    while i < s.len() {
        let top = *stack.last().unwrap_or(&0);
        if s[i] != '<' {
            let st = i;
            while i < s.len() && s[i] != '<' {
                i += 1;
            }
            let t: String = s[st..i].iter().collect();
            let u = unescape(&t)?;
            nodes[top].text.push_str(&u);
            continue;
        }
        if s.get(i + 1) == Some(&'?') {
            if let Some(e) = find_seq(&s, i + 2, "?>") {
                i = e + 2;
                continue;
            }
        }
        if s.get(i + 1) == Some(&'!') && s.get(i + 2) == Some(&'-') && s.get(i + 3) == Some(&'-') {
            if let Some(e) = find_seq(&s, i + 4, "-->") {
                i = e + 3;
                continue;
            }
        }
        match read_tag(&s, i) {
            None => i += 1,
            Some((closing, name, attrs, selfc, end)) => {
                i = end;
                if closing {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                    continue;
                }
                let mut attr = HashMap::new();
                for (k, v) in attrs {
                    let val = if k == "href" { v } else { unescape(&v)? };
                    attr.insert(k, val);
                }
                nodes.push(Node { tag: name, attr, kids: Vec::new(), text: String::new() });
                let id = nodes.len() - 1;
                nodes[top].kids.push(id);
                if !selfc {
                    stack.push(id);
                }
            }
        }
    }
    Ok(nodes)
}

type M = [f64; 6];
fn mul(m: &M, n: &[f64]) -> M {
    let g = |k: usize| n.get(k).copied().unwrap_or(f64::NAN);
    [
        m[0] * g(0) + m[2] * g(1),
        m[1] * g(0) + m[3] * g(1),
        m[0] * g(2) + m[2] * g(3),
        m[1] * g(2) + m[3] * g(3),
        m[0] * g(4) + m[2] * g(5) + m[4],
        m[1] * g(4) + m[3] * g(5) + m[5],
    ]
}
fn at(m: &M, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
fn scale_of(m: &M) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
}

/// `nums(s)`: `/-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/gi` as numbers.
pub fn nums(s: &str) -> Vec<f64> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let dig = |j: usize| c.get(j).is_some_and(char::is_ascii_digit);
    while i < c.len() {
        let mut j = i;
        if c[j] == '-' {
            j += 1;
        }
        let mut end = None;
        if dig(j) {
            let mut k = j;
            while dig(k) {
                k += 1;
            }
            if c.get(k) == Some(&'.') {
                k += 1;
            }
            while dig(k) {
                k += 1;
            }
            end = Some(k);
        } else if c.get(j) == Some(&'.') && dig(j + 1) {
            let mut k = j + 1;
            while dig(k) {
                k += 1;
            }
            end = Some(k);
        }
        let Some(mut e) = end else {
            i += 1;
            continue;
        };
        if matches!(c.get(e), Some('e') | Some('E')) {
            let mut k = e + 1;
            if c.get(k) == Some(&'-') {
                k += 1;
            }
            if dig(k) {
                while dig(k) {
                    k += 1;
                }
                e = k;
            }
        }
        let t: String = c[i..e].iter().collect();
        out.push(t.parse::<f64>().unwrap_or(f64::NAN));
        i = e;
    }
    out
}

fn num(s: Option<&String>, d: f64) -> f64 {
    let n = s.map_or(f64::NAN, |x| parse_float(x));
    if n.is_finite() { n } else { d }
}

fn transform(mut m: M, words: &str) -> M {
    let c: Vec<char> = words.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if !is_w(c[i]) {
            i += 1;
            continue;
        }
        let st = i;
        while i < c.len() && is_w(c[i]) {
            i += 1;
        }
        let name: String = c[st..i].iter().collect();
        let mut j = i;
        while c.get(j).is_some_and(|x| js::is_ws(*x)) {
            j += 1;
        }
        if c.get(j) != Some(&'(') {
            continue;
        }
        let Some(close) = c[j + 1..].iter().position(|x| *x == ')') else { continue };
        let args: String = c[j + 1..j + 1 + close].iter().collect();
        i = j + 1 + close + 1;
        let v = nums(&args);
        let g = |k: usize| v.get(k).copied().unwrap_or(f64::NAN);
        let or0 = |x: f64| if x.is_nan() || x == 0.0 { 0.0 } else { x };
        match name.as_str() {
            "translate" => m = mul(&m, &[1.0, 0.0, 0.0, 1.0, g(0), or0(g(1))]),
            "scale" => m = mul(&m, &[g(0), 0.0, 0.0, if v.len() > 1 { g(1) } else { g(0) }, 0.0, 0.0]),
            "matrix" => m = mul(&m, &v),
            "rotate" => {
                let r = (g(0) * std::f64::consts::PI) / 180.0;
                let (cs, sn) = (r.jcos(), r.jsin());
                let (cx, cy) = (or0(g(1)), or0(g(2)));
                m = mul(&mul(&mul(&m, &[1.0, 0.0, 0.0, 1.0, cx, cy]), &[cs, sn, -sn, cs, 0.0, 0.0]), &[1.0, 0.0, 0.0, 1.0, -cx, -cy]);
            }
            _ => {}
        }
    }
    m
}

/// `color(c)`: a colour as #rrggbb, or none.
pub fn color(c: Option<&str>) -> Option<String> {
    let c = c?;
    if c.is_empty() || c == "none" || c == "transparent" {
        return None;
    }
    let hexd = |s: &str| s.chars().all(|x| x.is_ascii_hexdigit());
    if let Some(h) = c.strip_prefix('#') {
        if h.len() == 6 && hexd(h) {
            return Some(c.to_ascii_lowercase());
        }
        if h.len() == 3 && hexd(h) {
            let mut o = String::from("#");
            for ch in h.chars() {
                o.push(ch);
                o.push(ch);
            }
            return Some(o.to_ascii_lowercase());
        }
    }
    if let Some(inner) = c.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        if !inner.contains(')') {
            let mut o = String::from("#");
            for v in nums(inner).iter().take(3) {
                let r = js::max(0.0, js::min(255.0, js::round(*v)));
                o.push_str(&format!("{:02x}", r as u32));
            }
            return Some(o);
        }
    }
    Some("#000000".into())
}

type Style = HashMap<&'static str, String>;

struct Walker<'a> {
    nodes: &'a [Node],
    w: f64,
    h: f64,
    items: Vec<Item>,
}

impl Walker<'_> {
    fn walk(&mut self, id: usize, m0: M, style: &Style, layer0: &str, clip0: Option<[f64; 4]>) {
        let node = &self.nodes[id];
        let (a, tag) = (&node.attr, node.tag.as_str());
        if tag == "title" || tag == "defs" || a.contains_key("data-hit") || a.contains_key("data-paper") {
            return;
        }
        let mut st = style.clone();
        for k in PASS {
            if let Some(v) = a.get(k) {
                st.insert(k, v.clone());
            }
        }
        let mut layer = layer0.to_string();
        if a.contains_key("data-block") {
            layer = "TITLEBLOCK".into();
        } else if a.contains_key("data-view") {
            layer = "OUTLINE".into();
        } else if let Some(l) = a.get("data-layer") {
            let v = match l.as_str() {
                "edges" | "faces" | "fill" | "shadows-ground" => Some(if l == "edges" { "CREASE" } else { "FILL" }),
                "outline" => Some("OUTLINE"),
                "cut" => Some("CUT"),
                "hidden" => Some("HIDDEN"),
                _ => None,
            };
            if let Some(v) = v {
                layer = v.into();
            }
        } else if a.contains_key("data-caption") {
            layer = "TEXT".into();
        } else if a.contains_key("data-note") {
            layer = if a.get("data-kind").map(String::as_str) == Some("note") { "NOTE" } else { "DIMENSIONS" }.into();
        } else if a.contains_key("data-section") {
            layer = "DIMENSIONS".into();
        }
        let mut m = transform(m0, a.get("transform").map_or("", String::as_str));
        let mut clip = clip0;
        let on = |words: bool| -> String { if layer == "NOTE" { if words { "TEXT" } else { "DIMENSIONS" }.into() } else { layer.clone() } };
        if tag == "svg" {
            let (x, y) = (num(a.get("x"), 0.0), num(a.get("y"), 0.0));
            let (bw, bh) = (num(a.get("width"), self.w), num(a.get("height"), self.h));
            let vb = nums(a.get("viewBox").map_or("", String::as_str));
            if a.get("overflow").map(String::as_str) == Some("hidden") {
                let [x0, y0] = at(&m, x, y);
                let [x1, y1] = at(&m, x + bw, y + bh);
                clip = Some([x0, y0, x1 - x0, y1 - y0]);
            }
            if vb.len() == 4 {
                let k = js::min(bw / vb[2], bh / vb[3]);
                m = mul(&m, &[k, 0.0, 0.0, k, x + (bw - vb[2] * k) / 2.0 - vb[0] * k, y + (bh - vb[3] * k) / 2.0 - vb[1] * k]);
            } else {
                m = mul(&m, &[1.0, 0.0, 0.0, 1.0, x, y]);
            }
        }
        if tag == "image" {
            let (x, y) = (num(a.get("x"), 0.0), num(a.get("y"), 0.0));
            let [x0, y0] = at(&m, x, y);
            let [x1, y1] = at(&m, x + num(a.get("width"), 0.0), y + num(a.get("height"), 0.0));
            let href = a
                .get("href")
                .filter(|s| !s.is_empty())
                .or_else(|| a.get("xlink:href").filter(|s| !s.is_empty()))
                .cloned()
                .unwrap_or_default();
            self.items.push(Item::Image { x: x0, y: y0, w: x1 - x0, h: y1 - y0, href, layer: on(false), clip });
            return;
        }
        if tag == "text" {
            let (x, y) = (num(a.get("x"), 0.0), num(a.get("y"), 0.0));
            let [px, py] = at(&m, x, y);
            let k = scale_of(&m);
            let mut words = node.text.clone();
            for c in &node.kids {
                words.push_str(&self.nodes[*c].text);
            }
            if !js::trim(&words).is_empty() {
                let fit = a.get("textLength").filter(|s| !s.is_empty()).map(|s| num(Some(s), 0.0) * k);
                let fill = color(Some(st.get("fill").map_or("#000000", String::as_str))).unwrap_or_else(|| "#000000".into());
                self.items.push(Item::Text {
                    x: px,
                    y: py,
                    size: num(st.get("font-size"), 3.0) * k,
                    anchor: st.get("text-anchor").filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "start".into()),
                    angle: (m[1].atan2(m[0]) * 180.0) / std::f64::consts::PI,
                    fit,
                    text: words,
                    fill,
                    layer: on(true),
                    clip,
                });
            }
            return;
        }
        let p = |x: f64, y: f64| at(&m, x, y);
        let run = |pts: &[[f64; 2]], close: bool| -> Vec<Cmd> {
            let mut v: Vec<Cmd> = pts
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let [x, y] = p(q[0], q[1]);
                    if i > 0 { Cmd::L(x, y) } else { Cmd::M(x, y) }
                })
                .collect();
            if close {
                v.push(Cmd::Z);
            }
            v
        };
        let mut cmds: Option<Vec<Cmd>> = None;
        let mut circle = None;
        let mut open = false;
        match tag {
            "rect" => {
                let (x, y, rw, rh) = (num(a.get("x"), 0.0), num(a.get("y"), 0.0), num(a.get("width"), 0.0), num(a.get("height"), 0.0));
                if rw > 0.0 && rh > 0.0 {
                    cmds = Some(run(&[[x, y], [x + rw, y], [x + rw, y + rh], [x, y + rh]], true));
                }
            }
            "line" => {
                cmds = Some(run(&[[num(a.get("x1"), 0.0), num(a.get("y1"), 0.0)], [num(a.get("x2"), 0.0), num(a.get("y2"), 0.0)]], false));
                open = true;
            }
            "polygon" | "polyline" => {
                let v = nums(a.get("points").map_or("", String::as_str));
                let pts: Vec<[f64; 2]> = v.as_chunks::<2>().0.iter().map(|c| [c[0], c[1]]).collect();
                if pts.len() > 1 {
                    cmds = Some(run(&pts, tag == "polygon"));
                }
            }
            "path" => {
                let mut out = Vec::new();
                let d: Vec<char> = a.get("d").map_or("", String::as_str).chars().collect();
                let mut i = 0;
                while i < d.len() {
                    if !matches!(d[i], 'M' | 'L' | 'Z') {
                        i += 1;
                        continue;
                    }
                    let cmd = d[i];
                    let st = i + 1;
                    let mut e = st;
                    while e < d.len() && !matches!(d[e], 'M' | 'L' | 'Z') {
                        e += 1;
                    }
                    i = e;
                    if cmd == 'Z' {
                        out.push(Cmd::Z);
                        continue;
                    }
                    let v = nums(&d[st..e].iter().collect::<String>());
                    for (k, c) in v.as_chunks::<2>().0.iter().enumerate() {
                        let [x, y] = p(c[0], c[1]);
                        out.push(if cmd == 'M' && k == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) });
                    }
                }
                cmds = Some(out);
            }
            "circle" => {
                let (x, y, r) = (num(a.get("cx"), 0.0), num(a.get("cy"), 0.0), num(a.get("r"), 0.0));
                let k = r * KAPPA;
                if r > 0.0 {
                    let c = |x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64| {
                        let (a1, a2, a3) = (p(x + x1, y + y1), p(x + x2, y + y2), p(x + x3, y + y3));
                        Cmd::C([a1[0], a1[1], a2[0], a2[1], a3[0], a3[1]])
                    };
                    let s = p(x + r, y);
                    cmds = Some(vec![
                        Cmd::M(s[0], s[1]),
                        c(r, k, k, r, 0.0, r),
                        c(-k, r, -r, k, -r, 0.0),
                        c(-r, -k, -k, -r, 0.0, -r),
                        c(k, -r, r, -k, r, 0.0),
                        Cmd::Z,
                    ]);
                    let ce = p(x, y);
                    circle = Some([ce[0], ce[1], r * scale_of(&m)]);
                }
            }
            _ => {
                for k in &node.kids {
                    self.walk(*k, m, &st, &layer, clip);
                }
                return;
            }
        }
        let Some(cmds) = cmds.filter(|c| !c.is_empty()) else { return };
        let k = scale_of(&m);
        let fill = if open { None } else { color(Some(st.get("fill").map_or("#000000", String::as_str))) };
        let stroke = color(st.get("stroke").map(String::as_str));
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let dash = st
            .get("stroke-dasharray")
            .filter(|s| !s.is_empty() && s.as_str() != "none")
            .map(|s| nums(s).iter().map(|v| v * k).collect::<Vec<f64>>())
            .filter(|d| !d.is_empty());
        self.items.push(Item::Path {
            cmds,
            circle,
            width: if stroke.is_some() { num(st.get("stroke-width"), 1.0) * k } else { 0.0 },
            fill,
            stroke,
            dash,
            cap: st.get("stroke-linecap").filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "butt".into()),
            opacity: num(st.get("fill-opacity"), 1.0),
            layer: on(false),
            clip,
        });
    }
}

/// `sheetItems(svg)`. Fails where the JavaScript throws (a character reference past U+10FFFF), with its message.
pub fn sheet_items(svg: &str) -> Result<Page, String> {
    let nodes = parse(svg)?;
    let Some(top) = nodes[0].kids.iter().copied().find(|k| nodes[*k].tag == "svg") else {
        return Ok(Page { w: 0.0, h: 0.0, items: Vec::new() });
    };
    let bx = nums(nodes[top].attr.get("viewBox").map_or("", String::as_str));
    let (w, h) = (bx.get(2).copied().unwrap_or(f64::NAN), bx.get(3).copied().unwrap_or(f64::NAN));
    let mut wk = Walker { nodes: &nodes, w, h, items: Vec::new() };
    let st = Style::new();
    for k in nodes[top].kids.clone() {
        wk.walk(k, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &st, "TITLEBLOCK", None);
    }
    Ok(Page { w, h, items: wk.items })
}

/// `clipLoop(loop, box)` of sheet-dxf.js: a loop cut down to the box `[x, y, w, h]`; none when under three corners are left.
pub fn clip_loop(lp: &[[f64; 2]], bx: Option<[f64; 4]>) -> Option<Vec<[f64; 2]>> {
    let Some(b) = bx else { return Some(lp.to_vec()) };
    let mut out = lp.to_vec();
    for (i, limit, keep_above) in [(0usize, b[0], true), (0, b[0] + b[2], false), (1, b[1], true), (1, b[1] + b[3], false)] {
        let inside = |p: [f64; 2]| if keep_above { p[i] >= limit } else { p[i] <= limit };
        let mut next = Vec::new();
        for k in 0..out.len() {
            let (a, c) = (out[k], out[(k + 1) % out.len()]);
            let (ia, ib) = (inside(a), inside(c));
            if ia {
                next.push(a);
            }
            if ia != ib {
                let t = (limit - a[i]) / (c[i] - a[i]);
                next.push([a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t]);
            }
        }
        out = next;
        if out.len() < 3 {
            return None;
        }
    }
    Some(out)
}
