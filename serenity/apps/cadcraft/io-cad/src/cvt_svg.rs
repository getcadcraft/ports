//! cvt2d/svg.js (0.17.0): the shared drawing builder of the 2D / electronics readers. A reader draws into a [`Canvas`] in its own
//! y-UP coordinates (the file's units, converted to mm by `mm`); the Canvas writes an SVG document that CadCraft's SVGIN brings in:
//! one `<g id="layer">` per layer, lines / arcs / circles / Bezier curves as `<path>`, fills as filled paths.
//!
//! Differences from the JS: the options object of `polys` is [`Attrs`] with `rule: None` meaning "not given", so an explicit
//! `rule: null` (which the JS would honour as "no rule") is not expressible; `text` takes a `&str` (an empty one draws nothing, as a
//! falsy `str` does).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use cc_cad::js;

/// `R`: round to 1e-5.
fn r5(v: f64) -> f64 {
    js::round(v * 1e5) / 1e5
}
fn ns(v: f64) -> String {
    js::num_to_string(r5(v))
}

/// The options of a drawn item: `{ stroke = '#000000', fill = null, rule = null }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Attrs {
    /// `None` (JS `null`) draws no outline; the default is black.
    pub stroke: Option<String>,
    pub fill: Option<String>,
    pub rule: Option<String>,
}
impl Default for Attrs {
    fn default() -> Self {
        Attrs { stroke: Some("#000000".into()), fill: None, rule: None }
    }
}
impl Attrs {
    fn text(&self) -> String {
        let f = self.fill.as_deref().filter(|s| !s.is_empty()).unwrap_or("none");
        let s = self.stroke.as_deref().filter(|s| !s.is_empty()).unwrap_or("none");
        let mut o = format!(" fill=\"{f}\" stroke=\"{s}\"");
        if let Some(r) = self.rule.as_deref().filter(|s| !s.is_empty()) {
            o.push_str(&format!(" fill-rule=\"{r}\""));
        }
        o
    }
}

/// The options of [`Canvas::text`]: `{ h = 1, rot = 0, width = 0, fill = '#000000' }`.
#[derive(Debug, Clone, PartialEq)]
pub struct TextOpts {
    pub h: f64,
    pub rot: f64,
    pub width: f64,
    pub fill: String,
}
impl Default for TextOpts {
    fn default() -> Self {
        TextOpts { h: 1.0, rot: 0.0, width: 0.0, fill: "#000000".into() }
    }
}

/// The drawing builder.
#[derive(Debug, Clone)]
pub struct Canvas {
    /// mm per file unit
    pub mm: f64,
    layers: Vec<(String, Vec<String>)>,
    /// the number of drawn items
    pub count: usize,
    b: [f64; 4],
}

/// The numbers of `d.match(/-?\d*\.?\d+(?:e-?\d+)?/gi)` (and, with `letters`, the single letters M L C Z of
/// `/[MLCZ]|-?\d*\.?\d+(?:e-?\d+)?/gi`), as the JS regex matches them (with its backtracking), in order.
fn tokens(d: &str, letters: bool) -> Vec<String> {
    let b = d.as_bytes();
    let dig = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let run = |mut i: usize| {
        while dig(i) {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut p = 0usize;
    while p < b.len() {
        if letters && b.get(p).is_some_and(|c| matches!(c.to_ascii_uppercase(), b'M' | b'L' | b'C' | b'Z')) {
            out.push(d.get(p..p + 1).unwrap_or("").to_string());
            p += 1;
            continue;
        }
        let i0 = if b.get(p) == Some(&b'-') { p + 1 } else { p };
        let a = run(i0);
        let mut end: Option<usize> = None;
        // \d* takes k digits, then an optional '.', then \d+: the longest k first
        let mut k = a;
        loop {
            let q = k;
            if b.get(q) == Some(&b'.') && dig(q + 1) {
                end = Some(run(q + 1));
                break;
            }
            if dig(q) {
                end = Some(run(q));
                break;
            }
            if k == i0 {
                break;
            }
            k -= 1;
        }
        match end {
            Some(mut e) => {
                if matches!(b.get(e), Some(b'e' | b'E')) {
                    let mut j = e + 1;
                    if b.get(j) == Some(&b'-') {
                        j += 1;
                    }
                    if dig(j) {
                        e = run(j);
                    }
                }
                out.push(d.get(p..e).unwrap_or("").to_string());
                p = e;
            }
            None => p += 1,
        }
    }
    out
}
fn num_of(s: &str) -> f64 {
    js::str_to_number(s)
}

impl Canvas {
    /// `new Canvas({ mm })`.
    pub fn new(mm: f64) -> Self {
        Canvas { mm, layers: Vec::new(), count: 0, b: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY] }
    }
    /// `empty`: nothing was drawn.
    pub fn empty(&self) -> bool {
        self.count == 0
    }
    fn grow(&mut self, x: f64, y: f64) {
        if x < self.b[0] {
            self.b[0] = x;
        }
        if y < self.b[1] {
            self.b[1] = y;
        }
        if x > self.b[2] {
            self.b[2] = x;
        }
        if y > self.b[3] {
            self.b[3] = y;
        }
    }
    fn push(&mut self, layer: &str, item: String) {
        if let Some(l) = self.layers.iter_mut().find(|(n, _)| n == layer) {
            l.1.push(item);
        } else {
            self.layers.push((layer.to_string(), vec![item]));
        }
        self.count += 1;
    }
    fn p(&mut self, x: f64, y: f64) -> String {
        self.grow(x, y);
        format!("{} {}", ns(x * self.mm), ns(-y * self.mm))
    }
    /// `poly(layer, pts, { closed, stroke, fill })`.
    pub fn poly(&mut self, layer: &str, pts: &[[f64; 2]], closed: bool, a: &Attrs) {
        if pts.len() < 2 || pts.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
            return;
        }
        let mut d = String::new();
        for (i, p) in pts.iter().enumerate() {
            d.push(if i == 0 { 'M' } else { 'L' });
            d.push_str(&self.p(p[0], p[1]));
        }
        if closed {
            d.push('Z');
        }
        self.push(layer, format!("<path d=\"{d}\"{}/>", a.text()));
    }
    /// `polys(layer, list, { closed, … })`: several closed (unless `closed` is false) sub-paths in one fill (holes by even-odd).
    pub fn polys(&mut self, layer: &str, list: &[Vec<[f64; 2]>], closed: bool, a: &Attrs) {
        let mut d = String::new();
        for pts in list {
            if pts.len() < 2 {
                continue;
            }
            for (i, p) in pts.iter().enumerate() {
                d.push(if i == 0 { 'M' } else { 'L' });
                d.push_str(&self.p(p[0], p[1]));
            }
            if closed {
                d.push('Z');
            }
        }
        if !d.is_empty() {
            let mut at = a.clone();
            if at.rule.is_none() {
                at.rule = Some("evenodd".into());
            }
            self.push(layer, format!("<path d=\"{d}\"{}/>", at.text()));
        }
    }
    /// `circle(layer, cx, cy, r, opts)`.
    pub fn circle(&mut self, layer: &str, cx: f64, cy: f64, r: f64, a: &Attrs) {
        if !(r > 0.0) || !(cx + cy + r).is_finite() {
            return;
        }
        self.grow(cx - r, cy - r);
        self.grow(cx + r, cy + r);
        let s = format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{}/>", ns(cx * self.mm), ns(-cy * self.mm), ns(r * self.mm), a.text());
        self.push(layer, s);
    }
    /// `arc(layer, cx, cy, r, a0, a1, { ccw, sweep, … })`: about (cx, cy) from angle a0 to a1 (degrees, y-up); `ccw` counter-clockwise
    /// from a0 to a1; `sweep` (degrees) replaces the sweep worked out from the angles.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, layer: &str, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, ccw: bool, sweep_given: Option<f64>, a: &Attrs) {
        if !(r > 0.0) || !(cx + cy + r + a0 + a1).is_finite() {
            return;
        }
        let mut sweep = if ccw { ((a1 - a0) % 360.0 + 360.0) % 360.0 } else { -(((a0 - a1) % 360.0 + 360.0) % 360.0) };
        if let Some(s) = sweep_given {
            sweep = s;
        }
        if sweep.abs() >= 359.999 {
            self.circle(layer, cx, cy, r, a);
            return;
        }
        if sweep.abs() < 1e-9 {
            return;
        }
        let a0r = a0 * std::f64::consts::PI / 180.0;
        let a1r = a0r + sweep * std::f64::consts::PI / 180.0;
        let (x0, y0) = (cx + r * a0r.cos(), cy + r * a0r.sin());
        let (x1, y1) = (cx + r * a1r.cos(), cy + r * a1r.sin());
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let an = a0r + (a1r - a0r) * t;
            self.grow(cx + r * an.cos(), cy + r * an.sin());
        }
        let large = if sweep.abs() > 180.0 { 1 } else { 0 };
        let sf = if sweep > 0.0 { 0 } else { 1 };
        let d = format!(
            "M{}A{} {} 0 {} {} {} {}",
            self.p(x0, y0),
            ns(r * self.mm),
            ns(r * self.mm),
            large,
            sf,
            ns(x1 * self.mm),
            ns(-y1 * self.mm)
        );
        self.push(layer, format!("<path d=\"{d}\"{}/>", a.text()));
    }
    /// `path(layer, d, opts)`: path data in y-UP file units, absolute M L C Z only: converted like `poly`.
    pub fn path(&mut self, layer: &str, d: &str, a: &Attrs) {
        let t = tokens(d, true);
        let (mut out, mut i, mut cmd) = (String::new(), 0usize, String::new());
        while i < t.len() {
            let tk = t.get(i).map_or("", String::as_str);
            if tk.len() == 1 && matches!(tk.to_ascii_uppercase().as_str(), "M" | "L" | "C" | "Z") {
                cmd = tk.to_ascii_uppercase();
                i += 1;
                if cmd == "Z" {
                    out.push('Z');
                }
                continue;
            }
            let n = if cmd == "C" { 3 } else { 1 };
            if cmd == "C" || cmd == "M" || cmd == "L" {
                let mut seg = cmd.clone();
                for k in 0..n {
                    let x = t.get(i).map_or(f64::NAN, |s| num_of(s));
                    i += 1;
                    let y = t.get(i).map_or(f64::NAN, |s| num_of(s));
                    i += 1;
                    if !(x + y).is_finite() {
                        return;
                    }
                    if k > 0 {
                        seg.push(' ');
                    }
                    seg.push_str(&self.p(x, y));
                }
                out.push_str(&seg);
                if cmd == "M" {
                    cmd = "L".into();
                }
            } else {
                i += 1;
            }
        }
        if out.is_empty() {
            return;
        }
        self.push(layer, format!("<path d=\"{out}\"{}/>", a.text()));
    }
    /// `rawPath(layer, d, opts)`: path data already in output form (user units = mm, y-DOWN); bounds are taken from the numbers.
    pub fn raw_path(&mut self, layer: &str, d: &str, a: &Attrs) {
        let nums = tokens(d, false);
        let mut i = 0usize;
        while i + 1 < nums.len() {
            let x = nums.get(i).map_or(f64::NAN, |s| num_of(s)) / self.mm;
            let y = -nums.get(i + 1).map_or(f64::NAN, |s| num_of(s)) / self.mm;
            self.grow(x, y);
            i += 2;
        }
        self.push(layer, format!("<path d=\"{d}\"{}/>", a.text()));
    }
    /// `text(layer, x, y, str, { h, rot, width, fill })`: a line of text: its baseline start at (x, y) in y-UP file units.
    pub fn text(&mut self, layer: &str, x: f64, y: f64, s: &str, o: &TextOpts) {
        if s.is_empty() || !(o.h > 0.0) || !(x + y + o.h + o.rot + o.width).is_finite() {
            return;
        }
        let a = o.rot * std::f64::consts::PI / 180.0;
        let (c, sn) = (a.cos(), a.sin());
        for (u, v) in [(0.0, 0.0), (o.width, 0.0), (0.0, 0.718 * o.h), (o.width, 0.718 * o.h)] {
            self.grow(x + u * c - v * sn, y + u * sn + v * c);
        }
        let (xs, ys) = (ns(x * self.mm), ns(-y * self.mm));
        let mut esc = String::new();
        for ch in s.chars() {
            if matches!(ch, '<' | '>' | '&' | '"') {
                esc.push_str(&format!("&#{};", ch as u32));
            } else {
                esc.push(ch);
            }
        }
        let rot = if o.rot != 0.0 && !o.rot.is_nan() { format!(" transform=\"rotate({} {xs} {ys})\"", ns(-o.rot)) } else { String::new() };
        self.push(
            layer,
            format!(
                "<text x=\"{xs}\" y=\"{ys}\" font-size=\"{}\" fill=\"{}\" stroke=\"none\"{rot} xml:space=\"preserve\">{esc}</text>",
                ns(o.h * self.mm),
                o.fill
            ),
        );
    }
    /// `toSvg()`.
    pub fn to_svg(&self) -> String {
        let b = self.b;
        let ok = b[0].is_finite();
        let x0 = if ok { b[0] * self.mm } else { 0.0 };
        let y0 = if ok { -b[3] * self.mm } else { 0.0 };
        let w = if ok { js::max((b[2] - b[0]) * self.mm, 1e-3) } else { 1.0 };
        let h = if ok { js::max((b[3] - b[1]) * self.mm, 1e-3) } else { 1.0 };
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" width=\"{}mm\" height=\"{}mm\" stroke-width=\"{}\" viewBox=\"{} {} {} {}\">",
            ns(w),
            ns(h),
            ns(js::max(w, h) / 800.0),
            ns(x0),
            ns(y0),
            ns(w),
            ns(h)
        );
        for (name, items) in &self.layers {
            let mut id = String::new();
            let mut in_bad = false;
            for ch in name.chars() {
                if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-') {
                    id.push(ch);
                    in_bad = false;
                } else if !in_bad {
                    id.push('_');
                    in_bad = true;
                }
            }
            let label: String = name.chars().map(|c| if matches!(c, '<' | '>' | '&' | '"') { '_' } else { c }).collect();
            s.push_str(&format!("<g id=\"{id}\" inkscape:label=\"{label}\">{}</g>", items.concat()));
        }
        s.push_str("</svg>");
        s
    }
}

/// `PEN_COLORS`.
pub const PEN_COLORS: [&str; 10] =
    ["#000000", "#ff0000", "#00a000", "#0000ff", "#00a0a0", "#c000c0", "#a0a000", "#808080", "#ff8000", "#804000"];
