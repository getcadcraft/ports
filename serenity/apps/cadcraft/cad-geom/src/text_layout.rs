//! geom.js `textLayout` (0.17.0) and everything it stands on: rich runs (`richRuns`), rich measuring (`richMeasure`), wrapping
//! (`wrapLine`, `wrapFit`), line cells (`lineCell`) and ink ends (`lineEnds`, `plainEnds`), the font hooks (`setTextMeasure`,
//! `setRunFace`, `setTextDecode`, `resetTextLayouts`).
//!
//! The JS keeps module-level hooks and a WeakMap of layouts per entity object. Here the hooks are a [`TextHooks`] value passed to
//! the layout, and the cache is a [`TextEngine`] keyed by a number the caller chooses (an entity id and revision): the cache and
//! the three setters are the engine's methods. Without hooks and without `mt` / `font` the layout is the plain 0.17 one.

use crate::bidi_text::{bidi_runs, line_dirs};
use crate::font::{advance, advance_in, avg_char_of, bearings_of, cap_of, font_name, ink_rise};
use crate::geom::{LINE_SPACING, TextLayout};
use crate::ix::{at, sl};
use crate::mtext::{MStyle, Rich, Stack, height_factor, rich_of};
use crate::text_para::{ARIAL_FIT, FONT_EM, STACK_SCALE, Seg, WRAP_ROOM_H, indent_at, para_aligns, shx_track, tab_stop};
use cc_cad::entity::{Entity, Geo, Text};
use cc_cad::js;
use std::collections::HashMap;
use std::rc::Rc;

/// A stroke (SHX) font as the layout uses it: widths in text heights (the font's capitals 1 high).
pub trait StrokeFace {
    /// `adv(str)`: the string's width in text heights
    fn adv(&self, s: &str) -> f64;
    /// `ends(str)`: [the room before the first letter's ink, the room after the last letter's]
    fn ends(&self, s: &str) -> [f64; 2];
    /// `rise(str)`: how far the tallest letter rises, in capitals (1 unless one is clearly taller)
    fn rise(&self, s: &str) -> f64;
    /// The concrete face behind the trait object (the SHX hook needs its font): None for faces that are not downcastable.
    fn as_any(&self) -> Option<&dyn core::any::Any> {
        None
    }
}

/// The right-to-left context of a piece of a line (see `bidiRuns`).
#[derive(Clone, Debug, PartialEq)]
pub struct Bidi {
    pub before: String,
    pub after: String,
}

/// One run of a line: `{ text, st, x, w, hf, stack?, shx?, tab?, sp?, level?, draw?, bidi? }`.
#[derive(Clone)]
pub struct Run {
    pub text: String,
    pub st: Option<Rc<MStyle>>,
    pub x: f64,
    pub w: f64,
    pub hf: f64,
    pub tab: bool,
    pub stack: Option<Stack>,
    pub shx: Option<Rc<dyn StrokeFace>>,
    /// `\T` tracking: this much more after every letter (0: none)
    pub sp: f64,
    pub level: Option<u32>,
    pub draw: Option<String>,
    pub bidi: Option<Bidi>,
}
impl core::fmt::Debug for Run {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "Run({:?} x={} w={} hf={} tab={} stack={:?} shx={} sp={} level={:?})",
            self.text,
            self.x,
            self.w,
            self.hf,
            self.tab,
            self.stack,
            self.shx.is_some(),
            self.sp,
            self.level
        )
    }
}
impl PartialEq for Run {
    fn eq(&self, o: &Self) -> bool {
        self.text == o.text
            && self.st == o.st
            && self.x == o.x
            && self.w == o.w
            && self.hf == o.hf
            && self.tab == o.tab
            && self.stack == o.stack
            && match (&self.shx, &o.shx) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && self.sp == o.sp
            && self.level == o.level
            && self.draw == o.draw
            && self.bidi == o.bidi
    }
}

/// The parts of a text object the layout reads (a TEXT / MTEXT entity).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextIn {
    pub s: String,
    pub h: f64,
    pub wf: Option<f64>,
    pub ww: Option<f64>,
    pub ls: Option<f64>,
    pub ha: Option<String>,
    pub va: Option<String>,
    /// `e.font` (empty: none)
    pub font: Option<String>,
    /// `e.mt`: the MTEXT string with its codes
    pub mt: Option<String>,
    /// `e.style`
    pub style: Option<String>,
}
impl TextIn {
    pub fn from_text(t: &Text) -> TextIn {
        TextIn {
            s: t.s.clone(),
            h: t.h,
            wf: t.wf,
            ww: t.ww,
            ls: t.ls,
            ha: t.ha.clone(),
            va: t.va.clone(),
            font: None,
            mt: None,
            style: None,
        }
    }
    /// A text entity's layout input (None for another kind of entity): `font`, `mt` and `style` ride in the entity's extra keys.
    pub fn from_entity(e: &Entity) -> Option<TextIn> {
        let Geo::Text(t) = &e.geo else { return None };
        let mut o = TextIn::from_text(t);
        o.font = e.extra.get("font").and_then(|v| v.as_str()).map(str::to_string);
        o.mt = e.extra.get("mt").and_then(|v| v.as_str()).map(str::to_string);
        o.style = e.extra.get("style").and_then(|v| v.as_str()).map(str::to_string);
        Some(o)
    }
    fn wf1(&self) -> f64 {
        js::or(self.wf, 1.0)
    }
    fn font_str(&self) -> Option<&str> {
        self.font.as_deref().filter(|f| !f.is_empty())
    }
}

/// `setTextDecode`'s answer: the text as it reads when its font is an old 8-bit encoding (the stored string is not changed).
#[derive(Clone, Debug)]
pub struct Decoded {
    pub s: String,
    pub rich: Option<Rich>,
}

/// `setTextMeasure(fn)`: (s, e) -> width in drawing units, or None to leave the string to the built-in face.
pub type MeasureFn<'a> = &'a dyn Fn(&str, &TextIn) -> Option<f64>;
/// `setRunFace(fn)`: (e, st) -> the face a run is drawn in (`st` None: the text's own font), or None for the canvas' own faces.
pub type FaceFn<'a> = &'a dyn Fn(&TextIn, Option<&MStyle>) -> Option<Rc<dyn StrokeFace>>;
/// `setTextDecode(fn)`: (e, rich) -> the text as it reads, or None.
pub type DecodeFn<'a> = &'a dyn Fn(&TextIn, Option<&Rich>) -> Option<Decoded>;

/// The three hooks of geom.js (shx-text.js and legacy-text.js install them).
#[derive(Clone, Copy, Default)]
pub struct TextHooks<'a> {
    pub measure: Option<MeasureFn<'a>>,
    pub face: Option<FaceFn<'a>>,
    pub decode: Option<DecodeFn<'a>>,
}

fn face_of(e: &TextIn, st: Option<&MStyle>, hk: &TextHooks) -> Option<Rc<dyn StrokeFace>> {
    hk.face.and_then(|f| f(e, st))
}

/// `fontEm(font)`: font size for a text height in a named face: its capitals are the height.
pub fn font_em(font: Option<&str>) -> f64 {
    1.0 / cap_of(font)
}

/// `textWidth(s, e)`: width of a line of a text entity's text, in drawing units.
pub fn text_width(s: &str, e: &TextIn, hk: &TextHooks) -> f64 {
    if let Some(w) = hk.measure.and_then(|m| m(s, e)) {
        return w;
    }
    let font = e.font_str();
    (if font.is_some() { advance_in(font, s, false) } else { advance(s) }) / 1000.0 * e.h * font_em(font) * e.wf1()
}

fn own_of(rich: &Rich) -> Vec<Option<usize>> {
    let mut own = Vec::new();
    for (gi, g) in rich.segs.iter().enumerate() {
        own.extend(core::iter::repeat_n(Some(gi), g.text.encode_utf16().count()));
    }
    own
}
fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn from16(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}
fn find16(s: &[u16], pat: &[u16], from: usize) -> Option<usize> {
    if pat.is_empty() {
        return (from <= s.len()).then_some(from);
    }
    let mut i = from;
    while i + pat.len() <= s.len() {
        if s.get(i..i + pat.len()) == Some(pat) {
            return Some(i);
        }
        i += 1;
    }
    None
}
fn st_font(st: Option<&MStyle>) -> Option<&str> {
    st.and_then(|s| s.font.as_deref()).filter(|f| !f.is_empty())
}
/// `g?.st?.font || e.font`
fn run_font<'a>(st: Option<&'a MStyle>, e: &'a TextIn) -> Option<&'a str> {
    st_font(st).or(e.font_str())
}
/// `trackOf(st, font)`
fn track_of(st: Option<&MStyle>, font: Option<&str>) -> f64 {
    match st {
        Some(s) if s.tr.is_some_and(|t| t > 0.0 && t != 1.0) => (s.tr.unwrap_or(1.0) - 1.0) * avg_char_of(st_font(st).or(font), s.b),
        _ => 0.0,
    }
}
fn para_of(st: Option<&MStyle>) -> Option<crate::text_para::ParaStyle> {
    st.map(MStyle::para)
}

/// `wrapFit(e, rich)`: a stroke font is counted in its own widths.
pub fn wrap_fit(e: &TextIn, rich: bool, hk: &TextHooks) -> f64 {
    if e.font_str().and_then(font_name).is_some() || (!rich && face_of(e, None, hk).is_some()) { 1.0 } else { ARIAL_FIT }
}

/// `richMeasure(e, rich)`: a measurer (str, off) -> width for a formatted text: `str` sits at `off` in the plain text, each
/// character in its own run's height, width and font.
pub fn rich_measure<'a>(e: &'a TextIn, rich: &'a Rich, hk: &'a TextHooks<'a>) -> impl Fn(&str, usize) -> f64 + 'a {
    let own = own_of(rich);
    let segs: Vec<Seg> = rich.para_segs();
    let s = e.s.clone();
    let em = e.h * FONT_EM * e.wf1();
    let fit = wrap_fit(e, true, hk);
    move |str_: &str, off: usize| {
        let mut w = indent_at(&s, &segs, off, e.h);
        let su = u16s(str_);
        let mut k = 0;
        while k < su.len() {
            let gi = own.get(off + k).copied().flatten();
            let g = gi.and_then(|i| rich.segs.get(i));
            let mut n = 1;
            while k + n < su.len() && own.get(off + k + n).copied().flatten() == gi {
                n += 1;
            }
            let st = g.map(|g| &*g.st);
            let is_tab = g.is_some_and(|g| g.tab);
            let face = if is_tab { None } else { face_of(e, st, hk) };
            if is_tab {
                w = tab_stop(w, e.h, para_of(st).as_ref());
            } else if let Some(face) = face {
                let part = from16(sl(&su, k, k + n));
                w += face.adv(&part)
                    * shx_track(para_of(st).as_ref())
                    * e.h
                    * e.wf1()
                    * height_factor(st, e.h)
                    * js::or(st.and_then(|s| s.w), 1.0)
                    / fit;
            } else {
                let part = from16(sl(&su, k, k + n));
                let font = run_font(st, e);
                w += (advance_in(font, &part, st.is_some_and(|s| s.b)) + track_of(st, e.font_str()) * part.chars().count() as f64) / 1000.0
                    * em
                    * height_factor(st, e.h)
                    * js::or(st.and_then(|s| s.w), 1.0)
                    * font_em(font)
                    / FONT_EM;
            }
            k += n;
        }
        w
    }
}

fn split_after_spaces(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in line.char_indices() {
        if c == ' ' {
            let end = i + 1;
            if end < line.len() {
                out.push(line.get(start..end).unwrap_or(""));
                start = end;
            }
        }
    }
    out.push(line.get(start..).unwrap_or(""));
    out
}

/// `wrapLine(line, e, wOf, off)`: break one line into lines no wider than the text's wrap width (a word longer than that keeps its
/// own line). A line wraps where AutoCAD wraps it: when its letters are longer than the width by more than an eighth of the height.
pub fn wrap_line(line: &str, e: &TextIn, w_of: Option<WidthOf<'_>>, off: usize, hk: &TextHooks) -> Vec<String> {
    let ww = e.ww.unwrap_or(f64::NAN) + e.h * WRAP_ROOM_H;
    let k = wrap_fit(e, w_of.is_some(), hk);
    let default = |s: &str, _o: usize| text_width(s, e, hk);
    let w_of: &dyn Fn(&str, usize) -> f64 = w_of.unwrap_or(&default);
    if w_of(js::trim_end(line), off) * k <= ww {
        return vec![line.to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let (mut cur_off, mut pos) = (off, off);
    for word in split_after_spaces(line) {
        let joined = format!("{cur}{word}");
        let wl = word.encode_utf16().count();
        if !cur.is_empty() && w_of(js::trim_end(&joined), cur_off) * k > ww {
            out.push(js::trim_end(&cur).to_string());
            cur = js::trim_start(word).to_string();
            cur_off = pos + wl - cur.encode_utf16().count();
        } else {
            cur.push_str(word);
        }
        pos += wl;
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(js::trim_end(&cur).to_string());
    }
    out
}

/// `richRuns(lines, e, rich)`: the lines of a text with inline format codes as runs. Each line is a piece of the plain text in
/// order (wrapping only drops the blanks it breaks at), so a character's style is its place.
pub fn rich_runs(lines: &[String], e: &TextIn, rich: &Rich, hk: &TextHooks) -> Vec<Vec<Run>> {
    let own = own_of(rich);
    let segs: Vec<Seg> = rich.para_segs();
    let s16 = u16s(&e.s);
    let em = e.h * FONT_EM * e.wf1();
    let mut pos = 0usize;
    lines
        .iter()
        .map(|line| {
            let l16 = u16s(line);
            let i0 = if l16.is_empty() { pos } else { pos.max(find16(&s16, &l16, pos).unwrap_or(0)) };
            if !l16.is_empty() {
                pos = i0 + l16.len();
            }
            let mut rs: Vec<Run> = Vec::new();
            let mut x = indent_at(&e.s, &segs, i0, e.h);
            let mut k = 0;
            while k < l16.len() {
                let gi = own.get(i0 + k).copied().flatten();
                let g = gi.and_then(|i| rich.segs.get(i));
                let mut n = 1;
                while k + n < l16.len() && own.get(i0 + k + n).copied().flatten() == gi {
                    n += 1;
                }
                let text = from16(sl(&l16, k, k + n));
                let st = g.map(|g| g.st.clone());
                let stp: Option<&MStyle> = g.map(|g| &*g.st);
                let hf = height_factor(stp, e.h);
                let wfac = js::or(stp.and_then(|s| s.w), 1.0);
                let is_tab = g.is_some_and(|g| g.tab);
                let face = if is_tab { None } else { face_of(e, stp, hk) };
                let hs = e.h * e.wf1() * hf;
                let r = if is_tab {
                    Run {
                        text,
                        st,
                        x,
                        w: tab_stop(x, e.h, para_of(stp).as_ref()) - x,
                        hf,
                        tab: true,
                        stack: None,
                        shx: None,
                        sp: 0.0,
                        level: None,
                        draw: None,
                        bidi: None,
                    }
                } else if let Some(gs) = g.filter(|g| g.stack.is_some() && n == g.text.encode_utf16().count()) {
                    let sk = gs.stack.clone();
                    let (num, den) = sk.as_ref().map_or((String::new(), String::new()), |s| (s.num.clone(), s.den.clone()));
                    let sw = match &face {
                        Some(f) => STACK_SCALE * hs * js::max(f.adv(&num), f.adv(&den)),
                        None => STACK_SCALE * hf * js::max(advance(&num), advance(&den)) / 1000.0 * em,
                    };
                    Run { text, st, x, w: sw, hf, tab: false, stack: sk, shx: face, sp: 0.0, level: None, draw: None, bidi: None }
                } else if let Some(f) = face {
                    let w = f.adv(&text) * shx_track(para_of(stp).as_ref()) * hs * wfac;
                    Run { text, st, x, w, hf, tab: false, stack: None, shx: Some(f), sp: 0.0, level: None, draw: None, bidi: None }
                } else {
                    let font = run_font(stp, e);
                    let unit = em * hf * wfac * font_em(font) / FONT_EM / 1000.0;
                    let sp = track_of(stp, e.font_str());
                    let w = (advance_in(font, &text, stp.is_some_and(|s| s.b)) + sp * text.chars().count() as f64) * unit;
                    Run {
                        text,
                        st,
                        x,
                        w,
                        hf,
                        tab: false,
                        stack: None,
                        shx: None,
                        sp: if sp != 0.0 { sp * unit } else { 0.0 },
                        level: None,
                        draw: None,
                        bidi: None,
                    }
                };
                x += r.w;
                k += n;
                rs.push(r);
            }
            rs
        })
        .collect()
}

fn not_blank(s: &str) -> bool {
    s.chars().any(|c| !js::is_ws(c))
}

/// `plainEnds(line, pf, e, multi)`: the room before a line's first ink and after its last, for a line without format codes in a
/// stroke font.
pub fn plain_ends(line: &str, pf: &dyn StrokeFace, e: &TextIn, multi: bool) -> [f64; 2] {
    let b = pf.ends(line);
    let k = e.h * e.wf1();
    [if multi { b[0] * k } else { 0.0 }, b[1] * k]
}

/// `lineEnds(rs, e)`: the room before a line's first ink and after its last, in drawing units: [before, after].
pub fn line_ends(rs: &[Run], e: &TextIn) -> [f64; 2] {
    let of = |r: Option<&Run>, last: bool| -> f64 {
        let Some(r) = r else { return 0.0 };
        if r.tab || r.stack.is_some() || r.text.is_empty() {
            return 0.0;
        }
        let ch = if last { r.text.chars().next_back() } else { r.text.chars().next() };
        let Some(ch) = ch else { return 0.0 };
        if js::is_ws(ch) {
            return 0.0;
        }
        let stw = js::or(r.st.as_ref().and_then(|s| s.w), 1.0);
        if let Some(f) = &r.shx {
            return f.ends(&ch.to_string()).get(usize::from(last)).copied().unwrap_or(0.0) * e.h * e.wf1() * r.hf * stw;
        }
        let font = run_font(r.st.as_deref(), e);
        let (l, rr) = bearings_of(font, &ch.to_string(), r.st.as_ref().is_some_and(|s| s.b));
        (if last { rr } else { l }) / 1000.0 * e.h * e.wf1() * r.hf * stw * font_em(font) + if last { r.sp } else { 0.0 }
    };
    [of(rs.first(), false), of(rs.last(), true)]
}

/// `lineCell(line, rs, e, f, multi)`: a line's cell in a multi-line text, in text heights: `a` from its top down to the baseline,
/// `d` from the baseline down to its end.
pub fn line_cell(line: &str, rs: Option<&[Run]>, e: &TextIn, f: f64, multi: bool, hk: &TextHooks) -> (f64, f64) {
    if !multi {
        return (f, 0.0);
    }
    let pf = if rs.is_none() { face_of(e, None, hk) } else { None };
    if let Some(pf) = pf {
        return (pf.rise(line), 0.0);
    }
    let Some(rs) = rs else {
        let r = ink_rise(e.font_str(), line);
        return ((1.0 + r) / 2.0, (r - 1.0) / 2.0);
    };
    let (mut a, mut d, mut tall) = (0.0f64, 0.0f64, 0.0f64);
    for r in rs {
        if r.tab || !not_blank(&r.text) {
            continue;
        }
        let k = js::or(Some(r.hf), 1.0);
        let rise = if r.stack.is_some() {
            1.0
        } else if let Some(f) = &r.shx {
            f.rise(&r.text)
        } else {
            ink_rise(run_font(r.st.as_deref(), e), &r.text)
        };
        if r.shx.is_some() {
            a = js::max(a, k * rise);
        } else {
            a = js::max(a, k * (1.0 + rise) / 2.0);
            d = js::max(d, k * (rise - 1.0) / 2.0);
        }
        tall = js::max(tall, k);
    }
    if tall == 0.0 || tall.is_nan() {
        return (f, 0.0);
    }
    for r in rs {
        let k = js::or(Some(r.hf), 1.0);
        if (r.tab || !not_blank(&r.text)) && k > tall {
            a = js::max(a, 0.74 * k);
            d = js::max(d, 0.25 * k);
        }
    }
    (a, d)
}

/// `textLayout(e)`: text layout in the text's own frame (insertion point at 0,0, x along the text): lines (wrapped to `ww` when the
/// text has a wrap width), each line's width and baseline y, and the box. `va`: baseline (the first line's baseline at 0), bottom,
/// middle or top of the box; `ha`: left, center or right. `ls` scales the line spacing.
pub fn text_layout_in(e0: &TextIn, hk: &TextHooks) -> TextLayout {
    let mut rich = rich_of(e0.mt.as_deref(), &e0.s);
    let mut e_store: Option<TextIn> = None;
    if let Some(shown) = hk.decode.and_then(|d| d(e0, rich.as_ref())) {
        let mut e2 = e0.clone();
        e2.s = shown.s;
        e_store = Some(e2);
        rich = shown.rich;
    }
    let e: &TextIn = e_store.as_ref().unwrap_or(e0);
    let mut lines: Vec<String> = e.s.split('\n').map(str::to_string).collect();
    let mut paras: Option<Vec<String>> = None;
    let wrapping = e.ww.is_some_and(|w| w > 0.0);
    if wrapping {
        let w_of = rich.as_ref().map(|r| rich_measure(e, r, hk));
        let mut off = 0usize;
        let mut ps: Vec<String> = Vec::new();
        let mut nl: Vec<String> = Vec::new();
        for l in &lines {
            let out = wrap_line(l, e, w_of.as_ref().map(|f| f as &dyn Fn(&str, usize) -> f64), off, hk);
            off += l.encode_utf16().count() + 1;
            for _ in 0..out.len() {
                ps.push(l.clone());
            }
            nl.extend(out);
        }
        lines = nl;
        paras = Some(ps);
    }
    let rtl = line_dirs(&lines, paras.as_deref());
    let runs: Option<Vec<Vec<Run>>> = rich.as_ref().map(|r| bidi_runs(rich_runs(&lines, e, r, hk), rtl.as_deref(), e.font_str()));
    let widths: Vec<f64> = match &runs {
        Some(rs) => rs.iter().map(|r| r.iter().fold(0.0, |a, r| js::max(a, r.x + r.w))).collect(),
        None => lines.iter().map(|l| text_width(l, e, hk)).collect(),
    };
    let w = js::max(js::max_of(widths.iter().copied()), e.h * 0.4);
    let ls = LINE_SPACING * js::or(e.ls, 1.0);
    let hf: Vec<f64> = (0..lines.len())
        .map(|k| match &runs {
            Some(rs) if rs.get(k).is_some_and(|r| !r.is_empty()) => {
                js::max_of(rs.get(k).into_iter().flatten().map(|r| js::or(Some(r.hf), 1.0)))
            }
            _ => 1.0,
        })
        .collect();
    let multi = lines.len() > 1 || wrapping || rich.is_some();
    let cell: Vec<(f64, f64)> = lines
        .iter()
        .enumerate()
        .map(|(k, line)| line_cell(line, runs.as_ref().and_then(|r| r.get(k)).map(Vec::as_slice), e, at(&hf, k), multi, hk))
        .collect();
    let first = e.h * at(&cell, 0).0;
    let mut h = first;
    let mut drops: Vec<f64> = Vec::new();
    for (k, f) in hf.iter().enumerate() {
        if k == 0 {
            drops.push(0.0);
            continue;
        }
        let more = at(&cell, k - 1).1 + (at(&hf, k - 1) + 1.0 - 2.0 * f) / 3.0 + (at(&cell, k).0 - f);
        h += e.h * f * ls + if more != 0.0 && !more.is_nan() { e.h * more * js::or(e.ls, 1.0) } else { 0.0 };
        drops.push(h - first);
    }
    let foot = e.h * at(&cell, cell.len() - 1).1;
    h += foot;
    let ha = e.ha.as_deref().unwrap_or("");
    let own = |ww: f64| match ha {
        "center" => -ww / 2.0,
        "right" => -ww,
        _ => 0.0,
    };
    let mut x = own(w);
    let mut bw = w;
    let top = match e.va.as_deref() {
        Some("top") => 0.0,
        Some("middle") => h / 2.0,
        Some("bottom") => h,
        _ => first,
    };
    let pq = rich.as_ref().and_then(|r| para_aligns(&lines, &e.s, &r.para_segs()));
    let pf = if runs.is_some() || rtl.is_some() { None } else { face_of(e, None, hk) };
    let ends: Option<Vec<Option<[f64; 2]>>> = match (&runs, &pf) {
        (Some(rs), _) => Some(
            rs.iter().enumerate().map(|(k, r)| if rtl.as_ref().is_some_and(|d| at(d, k)) { None } else { Some(line_ends(r, e)) }).collect(),
        ),
        (None, Some(pf)) => Some(lines.iter().map(|l| Some(plain_ends(l, pf.as_ref(), e, multi))).collect()),
        _ => None,
    };
    let mut dx: Option<Vec<f64>> = None;
    let any_end = ends
        .as_ref()
        .is_some_and(|v| v.iter().any(|b| b.is_some_and(|b| (b[0] != 0.0 && !b[0].is_nan()) || (b[1] != 0.0 && !b[1].is_nan()))));
    if pq.is_some() || any_end {
        let ff = if wrapping { e.ww.unwrap_or(w) } else { w };
        let f0 = match ha {
            "center" => -ff / 2.0,
            "right" => -ff,
            _ => 0.0,
        };
        let d: Vec<f64> = widths
            .iter()
            .enumerate()
            .map(|(k, ww)| {
                if lines.get(k).is_none_or(String::is_empty) {
                    return 0.0;
                }
                let pqk = pq.as_ref().and_then(|p| p.get(k)).and_then(|q| q.as_deref());
                let a = pqk.unwrap_or(if ha == "center" || ha == "right" { ha } else { "left" });
                let b = ends.as_ref().and_then(|v| v.get(k)).copied().flatten().unwrap_or([0.0, 0.0]);
                let lead = if pqk.is_some() {
                    f0 + if a == "center" {
                        (ff - ww) / 2.0
                    } else if a == "right" {
                        ff - ww
                    } else {
                        0.0
                    } - own(*ww)
                } else {
                    0.0
                };
                lead + if a == "center" {
                    (b[1] - b[0]) / 2.0
                } else if a == "right" {
                    b[1]
                } else {
                    -b[0]
                }
            })
            .collect();
        let l: Vec<f64> = widths.iter().enumerate().map(|(k, ww)| own(*ww) + at(&d, k)).collect();
        x = js::min_of(l.iter().copied());
        bw = js::max(js::max_of(l.iter().enumerate().map(|(k, v)| v + at(&widths, k))) - x, e.h * 0.4);
        dx = Some(d);
    }
    TextLayout { lines, widths, bx: [x, top - h, bw, h], baselines: drops.iter().map(|d| top - first - d).collect(), runs, rtl, dx }
}

/// The hooks and the layout cache (`setTextMeasure`, `setRunFace`, `setTextDecode`, `resetTextLayouts`). Entities are replaced, never
/// mutated, so a layout is kept per key the caller gives (an entity's id and revision) until a hook changes or a font is loaded.
/// A width measure of a string (`setTextMeasure`), a run's face (`setRunFace`) and a text's decode (`setTextDecode`).
pub type BoxMeasure = Box<dyn Fn(&str, &TextIn) -> Option<f64>>;
pub type BoxFace = Box<dyn Fn(&TextIn, Option<&MStyle>) -> Option<Rc<dyn StrokeFace>>>;
pub type BoxDecode = Box<dyn Fn(&TextIn, Option<&Rich>) -> Option<Decoded>>;
/// The width of a string at an offset into its line.
pub type WidthOf<'a> = &'a dyn Fn(&str, usize) -> f64;

#[derive(Default)]
pub struct TextEngine {
    measure: Option<BoxMeasure>,
    face: Option<BoxFace>,
    decode: Option<BoxDecode>,
    layouts: HashMap<u64, Rc<TextLayout>>,
}
impl TextEngine {
    pub fn new() -> TextEngine {
        TextEngine::default()
    }
    /// SHX text (0.8 D8.7): a measurer (s, e) -> width in drawing units, or None to leave the string to the built-in face.
    pub fn set_text_measure(&mut self, f: Option<BoxMeasure>) {
        self.measure = f;
    }
    /// Stroke fonts in a text's runs: (e, st) -> the face a run is drawn in.
    pub fn set_run_face(&mut self, f: Option<BoxFace>) {
        self.face = f;
        self.reset_text_layouts();
    }
    /// ORS.21: (e, rich) -> the text as it reads when its font is an old 8-bit encoding.
    pub fn set_text_decode(&mut self, f: Option<BoxDecode>) {
        self.decode = f;
        self.reset_text_layouts();
    }
    /// Forget every measured text (a font was loaded or removed).
    pub fn reset_text_layouts(&mut self) {
        self.layouts.clear();
    }
    pub fn cached(&self) -> usize {
        self.layouts.len()
    }
    fn hooks(&self) -> TextHooks<'_> {
        TextHooks { measure: self.measure.as_deref(), face: self.face.as_deref(), decode: self.decode.as_deref() }
    }
    /// `textWidth(s, e)` with the engine's measure hook.
    pub fn text_width(&self, s: &str, e: &TextIn) -> f64 {
        text_width(s, e, &self.hooks())
    }
    /// The layout of a text, computed with the engine's hooks.
    pub fn text_layout(&self, e: &TextIn) -> TextLayout {
        text_layout_in(e, &self.hooks())
    }
    /// The layout kept under `key`, made on first use.
    pub fn text_layout_cached(&mut self, key: u64, e: &TextIn) -> Rc<TextLayout> {
        if let Some(l) = self.layouts.get(&key) {
            return l.clone();
        }
        let l = Rc::new(self.text_layout(e));
        self.layouts.insert(key, l.clone());
        l
    }
}
