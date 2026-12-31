//! cvt2d/hpgl.js (0.17.0): HP-GL / HP-GL/2 plot files (.plt .hpgl) drawn as lines and arcs. Two-letter commands ended by ";",
//! PU/PD/PA/PR, AA/AR, CI, EA/ER/RA/RR/EW/WG, polygon mode PM/EP/FP, PE polyline encoded, SP/PC/CR pens, IP/SC scaling, and the
//! PJL / PCL wrapper plot drivers put around HP-GL/2. One layer per pen. Not drawn: text (counted), line types and widths, fill
//! patterns, rotation, raster commands.
//!
//!   [`read_hpgl`] bytes → [`HpglResult`] `{ svg, notes, stats, empty }`
//!
//! The JS cuts the wrappers and labels with regular expressions; here each is walked by hand with the same leftmost, greedy / lazy
//! rules (`strip_pcl`, `strip_labels`, `split_parts`). Differences from the JS, both in plots the JS cannot finish: an arc sweep that
//! is infinite or whose chord count passes 10 million hangs the JS (a `for` that never ends) and is an error here; an arc with a NaN
//! sweep throws a TypeError in the JS (`e[0]` of nothing) and is the error `"Cannot read properties of undefined (reading '0')"`.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
#![allow(clippy::too_many_lines, clippy::needless_range_loop, clippy::collapsible_if, clippy::indexing_slicing, clippy::too_many_arguments)]

use crate::cvt_svg::{Attrs, Canvas, PEN_COLORS};
use cc_cad::js;

/// What `readHpgl` counts: pens used, line segments, arcs and circles, filled areas, text labels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HpglStats {
    pub pens: usize,
    pub lines: usize,
    pub arcs: usize,
    pub fills: usize,
    pub text: usize,
}

/// `{ svg, notes, stats, empty }`.
#[derive(Debug, Clone)]
pub struct HpglResult {
    pub svg: String,
    pub notes: Vec<String>,
    pub stats: HpglStats,
    pub empty: bool,
}

/// One decoded PE operation.
enum PeOp {
    Pen,
    Pt { x: f64, y: f64, rel: bool, up: bool },
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Decode a PE (polyline encoded) body → ops.
fn pe_decode(s: &[char]) -> Vec<PeOp> {
    let mut out = Vec::new();
    let (mut base, mut frac, mut i) = (64u32, 0.0f64, 0usize);
    let (mut relative, mut pen_up, mut seven) = (true, false, false);
    let code = |i: usize| -> f64 { s.get(i).map_or(f64::NAN, |c| f64::from(u32::from(*c))) };
    // the number at i (advances i); None when the text ends or a digit is below 0
    let num = |i: &mut usize, base: u32| -> Option<f64> {
        let (mut v, mut shift) = (0.0f64, 0.0f64);
        let bits = if base == 32 { 5.0 } else { 6.0 };
        loop {
            if *i >= s.len() {
                return None;
            }
            let c = code(*i);
            *i += 1;
            let term = if base == 32 { (95.0..=126.0).contains(&c) } else { (191.0..=254.0).contains(&c) };
            let d = if base == 32 {
                if term { c - 95.0 } else { c - 63.0 }
            } else if term {
                c - 191.0
            } else {
                c - 63.0
            };
            if d < 0.0 {
                return None;
            }
            v += d * 2f64.powf(shift);
            shift += bits;
            if term {
                break;
            }
        }
        let neg = v % 2.0 == 1.0;
        v = (v / 2.0).floor();
        Some(if neg { -v } else { v })
    };
    let is_val =
        |c: f64, seven: bool| if seven { (63.0..=126.0).contains(&c) } else { (63.0..=126.0).contains(&c) || (191.0..=254.0).contains(&c) };
    while i < s.len() {
        let c = code(i);
        if c == 58.0 {
            i += 1;
            let _ = num(&mut i, base);
            out.push(PeOp::Pen);
            continue;
        }
        if c == 60.0 {
            i += 1;
            pen_up = true;
            continue;
        }
        if c == 62.0 {
            i += 1;
            if let Some(f) = num(&mut i, base) {
                frac = f;
            }
            continue;
        }
        if c == 61.0 {
            i += 1;
            relative = false;
            continue;
        }
        if c == 55.0 {
            i += 1;
            seven = true;
            base = 32;
            continue;
        }
        if c == 54.0 || c == 52.0 {
            i += 1;
            base = 64;
            seven = false;
            continue;
        }
        if !is_val(c, seven) {
            i += 1;
            continue;
        }
        let x = num(&mut i, base);
        let y = num(&mut i, base);
        let (Some(x), Some(y)) = (x, y) else { break };
        let k = 2f64.powf(frac);
        out.push(PeOp::Pt { x: x / k, y: y / k, rel: relative, up: pen_up });
        pen_up = false;
        relative = true;
    }
    out
}

/// The end of `ESC % -? digits B` at `i` (digits at least `min_digits`), the `B` included; the regex's `\x1b%-?\d+B` / `\x1b%-?\d*B`.
fn esc_pct_end(s: &[char], i: usize, min_digits: usize, ends: &[char]) -> Option<usize> {
    if s.get(i) != Some(&'\u{1b}') || s.get(i + 1) != Some(&'%') {
        return None;
    }
    let mut j = i + 2;
    if s.get(j) == Some(&'-') {
        j += 1;
    }
    let d0 = j;
    while s.get(j).is_some_and(char::is_ascii_digit) {
        j += 1;
    }
    if j - d0 < min_digits {
        return None;
    }
    if s.get(j).is_some_and(|c| ends.contains(c)) { Some(j + 1) } else { None }
}

/// The PJL / PCL wrapper cut out of the text: three `replace` calls in the JS's order, each over the previous result.
fn strip_pcl(s: &[char]) -> Vec<char> {
    // 1: ESC%-?\d+[AX][\s\S]*?(?=ESC%-?\d*B|$) → ';'
    let mut a: Vec<char> = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if let Some(h) = esc_pct_end(s, i, 1, &['A', 'X']) {
            let mut j = h;
            while j < s.len() && esc_pct_end(s, j, 0, &['B']).is_none() {
                j += 1;
            }
            a.push(';');
            i = j;
            continue;
        }
        a.push(s[i]);
        i += 1;
    }
    // 2: ESC%-?\d+B → ';'
    let mut b: Vec<char> = Vec::with_capacity(a.len());
    let mut i = 0;
    while i < a.len() {
        if let Some(e) = esc_pct_end(&a, i, 1, &['B']) {
            b.push(';');
            i = e;
            continue;
        }
        b.push(a[i]);
        i += 1;
    }
    // 3: ESC[^;A-Z]*[A-Za-z] → ';'
    let mut c: Vec<char> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '\u{1b}' {
            let mut j = i + 1;
            while j < b.len() && b[j] != ';' && !b[j].is_ascii_uppercase() {
                j += 1;
            }
            // the run is i+1..j; greedy first: the letter after it, else back off to the last lowercase letter in the run
            let end = if b.get(j).is_some_and(|ch| ch.is_ascii_uppercase()) {
                Some(j + 1)
            } else {
                (i + 1..j).rev().find(|k| b[*k].is_ascii_lowercase()).map(|k| k + 1)
            };
            if let Some(e) = end {
                c.push(';');
                i = e;
                continue;
            }
        }
        c.push(b[i]);
        i += 1;
    }
    c
}

/// The labels cut out, each counted: `LB[^\x03]*\x03` then `\bLB[^;\n]*[;\n]`, both → ';'.
fn strip_labels(s: &[char], text: &mut usize) -> Vec<char> {
    let mut a: Vec<char> = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == 'L' && s.get(i + 1) == Some(&'B') {
            if let Some(k) = (i + 2..s.len()).find(|k| s[*k] == '\u{3}') {
                *text += 1;
                a.push(';');
                i = k + 1;
                continue;
            }
        }
        a.push(s[i]);
        i += 1;
    }
    let mut b: Vec<char> = Vec::with_capacity(a.len());
    let mut i = 0;
    while i < a.len() {
        if a[i] == 'L' && a.get(i + 1) == Some(&'B') && (i == 0 || !is_word(a[i - 1])) {
            if let Some(k) = (i + 2..a.len()).find(|k| a[*k] == ';' || a[*k] == '\n') {
                *text += 1;
                b.push(';');
                i = k + 1;
                continue;
            }
        }
        b.push(a[i]);
        i += 1;
    }
    b
}

/// `t.match(/(?:PE[^;]*|[A-Za-z]{2}[-+0-9.,\s]*)/g)`: the commands of one token.
fn split_parts(t: &[char]) -> Vec<Vec<char>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == 'P' && t.get(i + 1) == Some(&'E') {
            let mut j = i + 2;
            while j < t.len() && t[j] != ';' {
                j += 1;
            }
            out.push(t[i..j].to_vec());
            i = j;
        } else if t[i].is_ascii_alphabetic() && t.get(i + 1).is_some_and(char::is_ascii_alphabetic) {
            let mut j = i + 2;
            while j < t.len() && (matches!(t[j], '-' | '+' | '0'..='9' | '.' | ',') || js::is_ws(t[j])) {
                j += 1;
            }
            out.push(t[i..j].to_vec());
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn same_num(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

struct St {
    cv: Canvas,
    x: f64,
    y: f64,
    down: bool,
    rel: bool,
    pen: f64,
    ip: Option<[f64; 4]>,
    sc: Option<[f64; 4]>,
    palette: Vec<(f64, String)>,
    poly_mode: bool,
    subs: Vec<Vec<[f64; 2]>>,
    cur: bool,
    pts: Vec<[f64; 2]>,
    lines: usize,
    arcs: usize,
    fills: usize,
    pens: Vec<f64>,
}

impl St {
    fn pen_name(&self) -> String {
        format!("Pen {}", js::num_to_string(self.pen))
    }
    /// `palette.get(pen) || PEN_COLORS[pen % 10]`: None where the JS has `undefined` (the canvas default applies).
    fn pen_color(&self) -> Option<String> {
        if let Some((_, c)) = self.palette.iter().find(|(k, _)| same_num(*k, self.pen)) {
            return Some(c.clone());
        }
        let m = self.pen % 10.0;
        if m.fract() == 0.0 && (0.0..10.0).contains(&m) { PEN_COLORS.get(m as usize).map(|s| (*s).to_string()) } else { None }
    }
    fn stroke(&self) -> Attrs {
        Attrs { stroke: Some(self.pen_color().unwrap_or_else(|| "#000000".into())), fill: None, rule: None }
    }
    fn fill(&self) -> Attrs {
        Attrs { stroke: None, fill: self.pen_color(), rule: None }
    }
    fn note_pen(&mut self) {
        if !self.pens.iter().any(|p| same_num(*p, self.pen)) {
            self.pens.push(self.pen);
        }
    }
    fn tx(&self, px: f64, py: f64) -> [f64; 2] {
        let Some([xmin, xmax, ymin, ymax]) = self.sc else { return [px, py] };
        let [p1x, p1y, p2x, p2y] = self.ip.unwrap_or([0.0, 0.0, 10000.0, 7000.0]);
        [p1x + (px - xmin) * (p2x - p1x) / (xmax - xmin), p1y + (py - ymin) * (p2y - p1y) / (ymax - ymin)]
    }
    fn flush(&mut self) {
        if self.pts.len() > 1 {
            let name = self.pen_name();
            let at = self.stroke();
            let pts = std::mem::take(&mut self.pts);
            self.cv.poly(&name, &pts, false, &at);
            self.lines += pts.len() - 1;
            self.note_pen();
        }
        self.pts.clear();
    }
    fn move_to(&mut self, nx: f64, ny: f64, is_down: bool) {
        if self.poly_mode {
            if !is_down || !self.cur {
                self.subs.push(vec![[nx, ny]]);
                self.cur = true;
            } else if let Some(l) = self.subs.last_mut() {
                l.push([nx, ny]);
            }
            self.x = nx;
            self.y = ny;
            return;
        }
        if is_down {
            if self.pts.is_empty() {
                self.pts.push([self.x, self.y]);
            }
            self.pts.push([nx, ny]);
        } else {
            self.flush();
        }
        self.x = nx;
        self.y = ny;
    }
    fn arc_about(&mut self, cx: f64, cy: f64, sweep: f64, chord: f64) -> Result<(), String> {
        let r = js::hypot(self.x - cx, self.y - cy);
        if !(r > 0.0) {
            return Ok(());
        }
        let a0 = (self.y - cy).atan2(self.x - cx) * 180.0 / std::f64::consts::PI;
        let n = js::max(2.0, (sweep.abs() / js::max(chord, 1.0)).ceil());
        if n > 1e7 {
            return Err("arc with too many chords".to_string());
        }
        let mut pp: Vec<[f64; 2]> = Vec::new();
        let mut k = 1.0;
        while k <= n {
            let a = (a0 + sweep * k / n) * std::f64::consts::PI / 180.0;
            pp.push([cx + r * a.cos(), cy + r * a.sin()]);
            k += 1.0;
        }
        if !self.poly_mode && self.down {
            self.flush();
            let name = self.pen_name();
            let at = self.stroke();
            self.cv.arc(&name, cx, cy, r, a0, a0 + sweep, sweep > 0.0, None, &at);
            self.arcs += 1;
            self.note_pen();
            let Some(e) = pp.last() else { return Err("Cannot read properties of undefined (reading '0')".to_string()) };
            self.x = e[0];
            self.y = e[1];
            return Ok(());
        }
        let d = self.down;
        for p in pp {
            self.move_to(p[0], p[1], d);
        }
        Ok(())
    }
    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let r = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        if self.poly_mode {
            self.subs.push(r);
            self.cur = false;
        } else {
            self.flush();
            let name = self.pen_name();
            let at = self.stroke();
            self.cv.poly(&name, &r, true, &at);
            self.lines += 4;
            self.note_pen();
        }
    }
}

/// `readHpgl(bytes)`.
pub fn read_hpgl(bytes: &[u8]) -> Result<HpglResult, String> {
    let text: Vec<char> = bytes.iter().map(|b| char::from(*b)).collect();
    let mut notes: Vec<String> = Vec::new();
    let mut text_count = 0usize;
    // HP-GL/2 starts at ESC % n B; anything before is PJL / PCL. Plain HP-GL has none.
    let mut start = 0;
    for i in 0..text.len() {
        if let Some(e) = esc_pct_end(&text, i, 1, &['B']) {
            start = e;
            break;
        }
    }
    let body = strip_pcl(&text[start..]);
    let clean = strip_labels(&body, &mut text_count);
    let mut st = St {
        cv: Canvas::new(0.025),
        x: 0.0,
        y: 0.0,
        down: false,
        rel: false,
        pen: 1.0,
        ip: None,
        sc: None,
        palette: Vec::new(),
        poly_mode: false,
        subs: Vec::new(),
        cur: false,
        pts: Vec::new(),
        lines: 0,
        arcs: 0,
        fills: 0,
        pens: Vec::new(),
    };
    let mut cr_range = 255.0f64;
    let tokens: Vec<&[char]> = clean.split(|c| matches!(c, ';' | '\n' | '\r')).collect();
    for tk in tokens {
        let ts: String = tk.iter().collect();
        let tt = js::trim(&ts);
        if tt.is_empty() {
            continue;
        }
        let t: Vec<char> = tt.chars().collect();
        for part in split_parts(&t) {
            let op: String = part.iter().take(2).collect::<String>().to_ascii_uppercase();
            let argstr: String = part.iter().skip(2).collect();
            let arg = js::trim(&argstr);
            let nums: Vec<f64> = if arg.is_empty() {
                Vec::new()
            } else {
                arg.split(|c: char| c == ',' || js::is_ws(c)).filter(|s| !s.is_empty()).map(js::str_to_number).collect()
            };
            match op.as_str() {
                "IN" | "DF" => {
                    st.flush();
                    st.down = false;
                    st.rel = false;
                    st.sc = None;
                }
                "SP" => {
                    st.flush();
                    st.pen = if nums.is_empty() { 0.0 } else { js::max(0.0, js::round(nums[0])) };
                    if st.pen == 0.0 {
                        st.pen = 1.0;
                    }
                }
                "PC" => {
                    if nums.len() >= 4 {
                        let mut col = String::from("#");
                        for k in 1..=3 {
                            let v = js::max(0.0, js::min(255.0, js::round(nums[k] * 255.0 / cr_range)));
                            if v.is_nan() {
                                col.push_str("NaN");
                            } else {
                                col.push_str(&format!("{:02x}", v as u32));
                            }
                        }
                        let key = js::round(nums[0]);
                        match st.palette.iter_mut().find(|(k, _)| same_num(*k, key)) {
                            Some(e) => e.1 = col,
                            None => st.palette.push((key, col)),
                        }
                    }
                }
                "CR" => {
                    if nums.len() >= 6 {
                        let m = js::max(js::max(nums[1], nums[3]), nums[5]);
                        cr_range = if m.is_nan() || m == 0.0 { 255.0 } else { m };
                    }
                }
                "IP" => {
                    st.ip = Some(if nums.len() >= 4 { [nums[0], nums[1], nums[2], nums[3]] } else { [0.0, 0.0, 10000.0, 7000.0] });
                }
                "SC" => {
                    st.sc = if nums.len() >= 4 && nums[1] != nums[0] && nums[3] != nums[2] {
                        Some([nums[0], nums[1], nums[2], nums[3]])
                    } else {
                        None
                    };
                }
                "PA" => {
                    st.rel = false;
                    let mut k = 0;
                    while k + 1 < nums.len() {
                        let p = st.tx(nums[k], nums[k + 1]);
                        let d = st.down;
                        st.move_to(p[0], p[1], d);
                        k += 2;
                    }
                }
                "PR" => {
                    st.rel = true;
                    let mut k = 0;
                    while k + 1 < nums.len() {
                        let d = if let Some(sc) = st.sc {
                            let o = st.tx(nums[k] + sc[0], nums[k + 1] + sc[2]);
                            let z = st.tx(sc[0], sc[2]);
                            [o[0] - z[0], o[1] - z[1]]
                        } else {
                            [nums[k], nums[k + 1]]
                        };
                        let (nx, ny, dn) = (st.x + d[0], st.y + d[1], st.down);
                        st.move_to(nx, ny, dn);
                        k += 2;
                    }
                }
                "PU" | "PD" => {
                    let is_pd = op == "PD";
                    st.down = is_pd;
                    if !is_pd {
                        st.flush();
                    }
                    let mut k = 0;
                    while k + 1 < nums.len() {
                        if st.rel {
                            let (nx, ny) = (st.x + nums[k], st.y + nums[k + 1]);
                            st.move_to(nx, ny, is_pd);
                        } else {
                            let p = st.tx(nums[k], nums[k + 1]);
                            st.move_to(p[0], p[1], is_pd);
                        }
                        k += 2;
                    }
                    if is_pd && nums.is_empty() && !st.poly_mode && st.pts.is_empty() {
                        let p = [st.x, st.y];
                        st.pts.push(p);
                    }
                }
                "AA" | "AR" => {
                    if nums.len() >= 3 {
                        let c = if op == "AR" { [st.x + nums[0], st.y + nums[1]] } else { st.tx(nums[0], nums[1]) };
                        let chord = nums.get(3).copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(5.0);
                        st.arc_about(c[0], c[1], nums[2], chord)?;
                    }
                }
                "CI" => {
                    if !nums.is_empty() {
                        let r = nums[0];
                        if st.poly_mode {
                            let mut p = Vec::new();
                            for k in 0..=72 {
                                let a = f64::from(k) * std::f64::consts::PI / 36.0;
                                p.push([st.x + r * a.cos(), st.y + r * a.sin()]);
                            }
                            st.subs.push(p);
                            st.cur = false;
                        } else {
                            st.flush();
                            let name = st.pen_name();
                            let at = st.stroke();
                            st.cv.circle(&name, st.x, st.y, r, &at);
                            st.arcs += 1;
                            st.note_pen();
                        }
                    }
                }
                "EA" => {
                    if nums.len() >= 2 {
                        let p = st.tx(nums[0], nums[1]);
                        let (x, y) = (st.x, st.y);
                        st.rect(x, y, p[0], p[1]);
                    }
                }
                "ER" => {
                    if nums.len() >= 2 {
                        let (x, y) = (st.x, st.y);
                        st.rect(x, y, x + nums[0], y + nums[1]);
                    }
                }
                "RA" | "RR" => {
                    if nums.len() >= 2 {
                        let p = if op == "RR" { [st.x + nums[0], st.y + nums[1]] } else { st.tx(nums[0], nums[1]) };
                        let (x, y) = (st.x, st.y);
                        let r = vec![[x, y], [p[0], y], [p[0], p[1]], [x, p[1]]];
                        st.flush();
                        let name = st.pen_name();
                        let at = st.fill();
                        st.cv.poly(&name, &r, true, &at);
                        st.fills += 1;
                        st.note_pen();
                    }
                }
                "EW" | "WG" => {
                    if nums.len() >= 3 {
                        let (r, a0, sw) = (nums[0], nums[1], nums[2]);
                        let mut p = vec![[st.x, st.y]];
                        let cnt = js::max(2.0, (sw.abs() / 5.0).ceil());
                        if cnt > 1e7 {
                            return Err("wedge with too many chords".to_string());
                        }
                        let mut k = 0.0;
                        while k <= cnt {
                            let a = (a0 + sw * k / cnt) * std::f64::consts::PI / 180.0;
                            p.push([st.x + r * a.cos(), st.y + r * a.sin()]);
                            k += 1.0;
                        }
                        st.flush();
                        let name = st.pen_name();
                        let at = if op == "WG" { st.fill() } else { st.stroke() };
                        st.cv.poly(&name, &p, true, &at);
                        st.lines += p.len();
                        st.note_pen();
                    }
                }
                "PM" => {
                    if nums.is_empty() || nums[0] == 0.0 {
                        st.flush();
                        st.poly_mode = true;
                        st.subs.clear();
                        st.cur = false;
                    } else if nums[0] == 1.0 {
                        st.cur = false;
                    } else if nums[0] == 2.0 {
                        st.poly_mode = false;
                    }
                }
                "FP" => {
                    if !st.subs.is_empty() {
                        let name = st.pen_name();
                        let at = st.fill();
                        let subs = st.subs.clone();
                        st.cv.polys(&name, &subs, true, &at);
                        st.fills += 1;
                        st.note_pen();
                    }
                }
                "EP" => {
                    if !st.subs.is_empty() {
                        let name = st.pen_name();
                        let at = st.stroke();
                        let subs = st.subs.clone();
                        for s in &subs {
                            st.cv.poly(&name, s, false, &at);
                        }
                        st.lines += subs.len();
                        st.note_pen();
                    }
                }
                "PE" => {
                    st.flush();
                    let body: Vec<char> = part.iter().skip(2).copied().collect();
                    for o in pe_decode(&body) {
                        match o {
                            PeOp::Pen => st.flush(),
                            PeOp::Pt { x, y, rel, up } => {
                                let nx = if rel { st.x + x } else { x };
                                let ny = if rel { st.y + y } else { y };
                                if up {
                                    st.flush();
                                    st.down = false;
                                } else if !st.down && st.pts.is_empty() {
                                    st.down = true;
                                }
                                st.move_to(nx, ny, !up);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    st.flush();
    if text_count > 0 {
        notes.push(format!("Text (LB labels) not drawn: {text_count}"));
    }
    notes.push("Line widths, line types and fill patterns are not carried over (filled areas are solid).".to_string());
    let empty = st.cv.empty();
    Ok(HpglResult {
        svg: st.cv.to_svg(),
        notes,
        stats: HpglStats { pens: st.pens.len(), lines: st.lines, arcs: st.arcs, fills: st.fills, text: text_count },
        empty,
    })
}
