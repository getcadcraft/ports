//! shx-text.js (0.17.0): draws text in the SHX fonts you loaded (0.8 D8.7), as AutoCAD draws it. A text is drawn run by run. A run's
//! font is the one its inline code names (`\Fdim|c0;` a shape font's file, `\fArial|b0|i0;` a typeface), else the font of the text's
//! style. Which font that is, as AutoCAD decides it (FONTALT = simplex.shx):
//!   a shape font that is loaded            that font
//!   a shape font that is not loaded        the alternate font (FONTALT), when you loaded it
//!   a typeface this computer has           the typeface itself (the canvas draws it)
//!   a typeface this computer does not have the alternate font too
//! With no fonts loaded nothing changes: the text is drawn in the built-in face.
//!
//! The JS installs hooks into geom.js and walk.js when the module is imported. Here [`ShxText`] holds the library, the alternate font
//! and the drawing's text styles; [`ShxText::run_face`] / [`ShxText::measure`] are the two layout hooks (see [`ShxText::install`]), and
//! [`ShxText::shx_parts`] is the walk hook that turns a laid-out text into line primitives. `useDoc(doc)` is [`ShxText::use_doc`] (a
//! snapshot of the drawing's text styles: call it again when they change). Not ported: `keepFonts` (IndexedDB), the `FONTALT` value's
//! kept place (the browser's localStorage), `setLtShapeSource` (the linetype shape hook of linetypes.js).

use crate::font::font_installed;
use crate::geom::Prim;
use crate::ix::at;
use crate::jsmath::JsMath;
use crate::mtext::MStyle;
use crate::mtext_draw::{UNDERLINE_DROP, run_color};
use crate::shx::{ShxFont, ShxOpts, char_advance, char_glyph};
use crate::shx_lib::{ShxItem, ShxLibrary, font_key};
use crate::text_layout::{StrokeFace, TextEngine, TextIn};
use crate::text_para::{STACK_SCALE, line_left, shx_track};
use cc_cad::Doc;
use cc_cad::js;
use cc_cad::omap::OMap;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// AutoCAD's FONTALT as it is installed: the font drawn in place of one that is not there.
pub const FONT_ALT: &str = "simplex.shx";

// The shape fonts drawing programs come with, as a style often names them: with no ".shx".
const STROKE_NAMES: [&str; 31] = [
    "txt", "monotxt", "simplex", "complex", "italic", "italicc", "italict", "romans", "romanc", "romand", "romant", "scripts", "scriptc",
    "greeks", "greekc", "gothice", "gothicg", "gothici", "iso", "isocp", "isocp2", "isocp3", "isoct", "isoct2", "isoct3", "syastro",
    "symap", "symath", "symeteo", "symusic", "dim",
];
fn is_other_file(s: &str) -> bool {
    let l = s.to_lowercase();
    [".ttf", ".ttc", ".otf", ".pfb", ".pfa"].iter().any(|e| l.ends_with(e))
}
fn is_shx_file(s: &str) -> bool {
    s.to_lowercase().ends_with(".shx")
}

/// A font as the layout and the strokes use it. `adv(str)`: the string's width in text heights (the font's capitals 1 high).
pub struct ShxFace {
    pub font: Rc<ShxFont>,
    pub big: Option<Rc<ShxFont>>,
    pub reverse: bool,
    pub name: String,
    inks: RefCell<HashMap<char, [f64; 3]>>,
}
impl ShxFace {
    fn opts(&self) -> ShxOpts<'_> {
        ShxOpts { fallback: self.big.as_deref(), ..Default::default() }
    }
    /// A character's ink in text heights: [the room before it, the room after it, how far it rises above the baseline].
    fn ink(&self, ch: char) -> [f64; 3] {
        if let Some(k) = self.inks.borrow().get(&ch) {
            return *k;
        }
        let c = if js::is_ws(ch) { None } else { char_glyph(&self.font, ch, &self.opts()) };
        let (mut x0, mut x1, mut top) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
        if let Some(c) = &c {
            for s in &c.g.strokes {
                let mut i = 0;
                while i + 1 < s.len() {
                    if at(s, i) < x0 {
                        x0 = at(s, i);
                    }
                    if at(s, i) > x1 {
                        x1 = at(s, i);
                    }
                    if at(s, i + 1) > top {
                        top = at(s, i + 1);
                    }
                    i += 2;
                }
            }
        }
        let k = match c {
            Some(c) if x0 <= x1 => [x0 * c.k, (c.g.end_x - x1) * c.k, top * c.k],
            _ => [0.0, 0.0, 0.0],
        };
        self.inks.borrow_mut().insert(ch, k);
        k
    }
    /// Does the font (or its big font) hold the shape at this code?
    pub fn has_code(&self, cp: u32) -> bool {
        self.font.shapes.contains_key(&cp) || self.big.as_ref().is_some_and(|b| b.shapes.contains_key(&cp))
    }
}
impl StrokeFace for ShxFace {
    fn adv(&self, s: &str) -> f64 {
        let o = self.opts();
        let mut w = 0.0;
        for ch in s.chars() {
            w += char_advance(&self.font, ch, &o);
        }
        w
    }
    /// [the room before the first letter's ink, the room after the last letter's]; a blank end has none.
    fn ends(&self, s: &str) -> [f64; 2] {
        let cs: Vec<char> = s.chars().collect();
        match (cs.first(), cs.last()) {
            (Some(a), Some(b)) => [self.ink(*a)[0], self.ink(*b)[1]],
            _ => [0.0, 0.0],
        }
    }
    /// How far the tallest letter rises, in capitals (1 unless one is clearly taller: a bracket, an accented capital).
    fn rise(&self, s: &str) -> f64 {
        let mut t = 1.0;
        for ch in s.chars() {
            let v = self.ink(ch)[2];
            if v > t {
                t = v;
            }
        }
        if t >= 1.05 { t } else { 1.0 }
    }
    fn as_any(&self) -> Option<&dyn core::any::Any> {
        Some(self)
    }
}

/// `missingFonts(doc)`'s rows: a style that names a `.shx` font that is not loaded and is used by a text.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingFont {
    pub font: String,
    pub styles: Vec<String>,
    pub texts: usize,
}

/// The walk hook's answer: line primitives per colour (`None`: the object's), and whether the canvas still has runs of its own to
/// draw (the JS hands back a copy of the text marked `shxDone`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShxParts {
    pub parts: Vec<(Option<String>, Vec<Prim>)>,
    pub rest: bool,
}

/// A text object placed in the drawing, as the hook reads it.
#[derive(Clone, Debug)]
pub struct PlacedText<'a> {
    pub t: &'a TextIn,
    pub x: f64,
    pub y: f64,
    pub rot: f64,
    pub obl: f64,
}

struct Caches {
    seen: u64,
    named: HashMap<String, Option<Rc<ShxFace>>>,
    faces: HashMap<(String, String), Rc<ShxFace>>,
    of_style: HashMap<String, Option<Rc<ShxFace>>>,
}

/// The module state of shx-text.js: `LIB`, the alternate font, the active drawing's text styles and the face caches.
pub struct ShxText {
    pub lib: ShxLibrary,
    font_alt: String,
    styles: Option<OMap<String, Value>>,
    caches: Caches,
}
type Fr = (f64, f64, f64, f64);

impl Default for ShxText {
    fn default() -> Self {
        ShxText::new()
    }
}
impl ShxText {
    pub fn new() -> ShxText {
        ShxText {
            lib: ShxLibrary::new(),
            font_alt: FONT_ALT.to_string(),
            styles: None,
            caches: Caches { seen: 0, named: HashMap::new(), faces: HashMap::new(), of_style: HashMap::new() },
        }
    }
    /// `useDoc(doc)`: the drawing the measurer reads styles from (a snapshot of its text styles).
    pub fn use_doc(&mut self, doc: &Doc) {
        let mut m = OMap::new();
        for (k, v) in doc.text_styles.iter() {
            m.insert(k.clone(), Value::Object(v.clone()));
        }
        self.styles = Some(m);
        self.caches.of_style.clear();
    }
    /// `readAlt()` without a stored value: FONTALT's default.
    pub fn read_alt() -> String {
        FONT_ALT.to_string()
    }
    /// `getFontAlt()`
    pub fn get_font_alt(&self) -> &str {
        &self.font_alt
    }
    /// `setFontAlt(v)`: FONTALT now: a shape font (simplex.shx, drawn in its strokes when loaded) or a typeface (Arial: a missing font
    /// is drawn in the canvas's own face, never in strokes). Faces are found again, text measured and drawn again.
    pub fn set_font_alt(&mut self, v: &str) -> String {
        let t = js::trim(v);
        self.font_alt = if t.is_empty() { FONT_ALT.to_string() } else { t.to_string() };
        self.lib.changed();
        self.font_alt.clone()
    }
    /// Is the alternate a shape font (its strokes replace a missing font) rather than a typeface?
    pub fn alt_is_shx(&self) -> bool {
        is_shx_file(&self.font_alt) || STROKE_NAMES.contains(&font_key(&self.font_alt).as_str())
    }
    fn sync(&mut self) {
        if self.caches.seen != self.lib.generation {
            self.caches = Caches { seen: self.lib.generation, named: HashMap::new(), faces: HashMap::new(), of_style: HashMap::new() };
        }
    }
    /// The generation to compare to know whether the layouts must be forgotten (`resetTextLayouts` on every library change).
    pub fn generation(&self) -> u64 {
        self.lib.generation
    }
    fn face_of(&mut self, it: Option<&ShxItem>, big_name: Option<&str>) -> Option<Rc<ShxFace>> {
        let it = it?;
        let big = big_name.and_then(|b| self.lib.get(b));
        let bk = if big.is_some() { font_key(big_name.unwrap_or("")) } else { String::new() };
        let key = (it.key.clone(), bk);
        if let Some(f) = self.caches.faces.get(&key) {
            return Some(f.clone());
        }
        let f =
            Rc::new(ShxFace { font: it.font.clone(), big, reverse: it.reverse, name: it.key.clone(), inks: RefCell::new(HashMap::new()) });
        self.caches.faces.insert(key, f.clone());
        Some(f)
    }
    /// `fontFor(name, how)`: how: 'F' a shape font's file (`\F`), 'f' a typeface (`\f`), 'S' a style's font.
    pub fn font_for(&mut self, name: &str, how: char) -> Option<Rc<ShxFace>> {
        self.sync();
        let raw = js::trim(name).to_string();
        if raw.is_empty() || self.lib.items.is_empty() {
            return None;
        }
        let k = format!("{how}{}", raw.to_lowercase());
        if let Some(f) = self.caches.named.get(&k) {
            return f.clone();
        }
        let alt = |s: &Self| -> Option<ShxItem> { if s.alt_is_shx() { s.lib.item(&s.font_alt).cloned() } else { None } };
        let it: Option<ShxItem> = if is_other_file(&raw) {
            None
        } else if how == 'f' && !is_shx_file(&raw) {
            if font_installed(&raw) == Some(false) { alt(self) } else { None }
        } else if let Some(i) = self.lib.item(&raw) {
            Some(i.clone())
        } else {
            let here =
                if is_shx_file(&raw) || STROKE_NAMES.contains(&font_key(&raw).as_str()) { Some(false) } else { font_installed(&raw) };
            if here == Some(false) || (how == 'F' && here.is_none()) { alt(self) } else { None }
        };
        let f = self.face_of(it.as_ref(), None);
        self.caches.named.insert(k, f.clone());
        f
    }
    /// `styleFont(doc, e)`: the font the text's own style is drawn in.
    pub fn style_font(&mut self, e: &TextIn) -> Option<Rc<ShxFace>> {
        self.sync();
        let styles = self.styles.as_ref()?;
        let sname = e.style.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "Standard".to_string());
        let st = styles.get(&sname)?.as_object()?.clone();
        let font = st.get("font").map(js::to_js_string).filter(|f| !f.is_empty() && f != "false" && f != "0")?;
        if self.lib.items.is_empty() {
            return None;
        }
        if let Some(f) = self.caches.of_style.get(&sname) {
            return f.clone();
        }
        let one = self.font_for(&font, 'S');
        let big = st.get("big").map(js::to_js_string).filter(|b| !b.is_empty());
        let f = match (&one, big) {
            (Some(o), Some(b)) => {
                let it = self.lib.item(&o.name).cloned();
                self.face_of(it.as_ref(), Some(&b))
            }
            _ => one,
        };
        self.caches.of_style.insert(sname, f.clone());
        f
    }
    /// The `setRunFace` hook: (e, st) -> the face a run is drawn in.
    pub fn run_face(&mut self, e: &TextIn, st: Option<&MStyle>) -> Option<Rc<ShxFace>> {
        if self.lib.items.is_empty() {
            return None;
        }
        if let Some(font) = st.and_then(|s| s.font.as_deref()).filter(|f| !f.is_empty()) {
            return self.font_for(font, if st.is_some_and(|s| s.shx) { 'F' } else { 'f' });
        }
        if self.styles.is_some() { self.style_font(e) } else { None }
    }
    /// The `setTextMeasure` hook: (s, e) -> width in drawing units, or None to leave the string to the built-in face.
    pub fn measure(&mut self, s: &str, e: &TextIn) -> Option<f64> {
        let f = if self.styles.is_some() { self.style_font(e) } else { None };
        f.map(|f| f.adv(s) * e.h * js::or(e.wf, 1.0))
    }
    /// Installs the two layout hooks into a [`TextEngine`] (`setRunFace`, `setTextMeasure`). The engine's layouts are dropped when
    /// the library changes: call [`ShxText::generation`] and `reset_text_layouts` when it moves.
    pub fn install(this: &Rc<RefCell<ShxText>>, engine: &mut TextEngine) {
        let a = this.clone();
        engine.set_run_face(Some(Box::new(move |e, st| {
            a.try_borrow_mut().ok().and_then(|mut s| s.run_face(e, st)).map(|f| f as Rc<dyn StrokeFace>)
        })));
        let b = this.clone();
        engine.set_text_measure(Some(Box::new(move |s, e| b.try_borrow_mut().ok().and_then(|mut x| x.measure(s, e)))));
    }

    /// Styles that name a .shx font which is not loaded, with how many texts use each (for the Problems note and SHXFONTS).
    pub fn missing_fonts(&self, doc: &Doc) -> Vec<MissingFont> {
        let mut used: HashMap<String, usize> = HashMap::new();
        let mut count = |e: &cc_cad::entity::Entity| {
            if matches!(e.geo, cc_cad::entity::Geo::Text(_)) {
                let s = e.extra.get("style").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("Standard").to_string();
                *used.entry(s).or_insert(0) += 1;
            }
        };
        for e in doc.all() {
            count(&e);
        }
        for b in doc.blocks.values() {
            for e in b.entities.iter() {
                count(e);
            }
        }
        let mut out: Vec<MissingFont> = Vec::new();
        for (style, st) in doc.text_styles.iter() {
            for field in ["font", "big"] {
                let Some(name) = st.get(field).map(js::to_js_string).filter(|n| !n.is_empty() && n != "false") else { continue };
                if !is_shx_file(js::trim(&name)) || self.lib.has(&name) || !used.contains_key(style) {
                    continue;
                }
                let k = js::trim(&name).to_lowercase();
                let pos = match out.iter().position(|r| js::trim(&r.font).to_lowercase() == k) {
                    Some(p) => p,
                    None => {
                        out.push(MissingFont { font: js::trim(&name).to_string(), styles: Vec::new(), texts: 0 });
                        out.len() - 1
                    }
                };
                if let Some(rec) = out.get_mut(pos) {
                    rec.styles.push(style.clone());
                    rec.texts += used.get(style).copied().unwrap_or(0);
                }
            }
        }
        out
    }

    /// The walk hook (`setShxHook`): a laid-out text (`lay`, from the engine with the hooks installed) as strokes. `color` is the
    /// object's colour as a string. None when no run is in a stroke font.
    pub fn shx_parts(&mut self, te: &PlacedText, lay: &crate::geom::TextLayout, color: &str) -> Option<ShxParts> {
        if self.lib.items.is_empty() {
            return None;
        }
        let t = te.t;
        let fr: Fr = (te.x, te.y, te.rot.jcos(), te.rot.jsin());
        let wf = js::or(t.wf, 1.0);
        let lean = te.obl.jtan();
        let ha = t.ha.as_deref().unwrap_or("");
        let Some(runs) = &lay.runs else {
            let f = self.style_font(t)?;
            let mut prims: Vec<Prim> = Vec::new();
            for (i, line) in lay.lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let vis = match &lay.rtl {
                    Some(r) if !f.reverse => {
                        crate::bidi_text::plain_visual(line, Some(r.get(i).copied().unwrap_or(false)), Some(&|cp| f.has_code(cp)))
                    }
                    _ => line.clone(),
                };
                strokes_of(
                    &mut prims,
                    &f,
                    &vis,
                    line_left(ha, lay.widths.get(i).copied().unwrap_or(0.0), lay.dx.as_deref(), i),
                    lay.baselines.get(i).copied().unwrap_or(0.0),
                    t.h,
                    wf,
                    lean,
                    1.0,
                    fr,
                );
            }
            return Some(ShxParts { parts: vec![(None, prims)], rest: false });
        };
        let mut by_color: Vec<(String, Vec<Prim>)> = Vec::new();
        let (mut strokes, mut canvas) = (false, false);
        for (i, rs) in runs.iter().enumerate() {
            let x0 = line_left(ha, lay.widths.get(i).copied().unwrap_or(0.0), lay.dx.as_deref(), i);
            let y = lay.baselines.get(i).copied().unwrap_or(0.0);
            for r in rs {
                let face = r.shx.as_ref().and_then(|f| f.as_any()).and_then(|a| a.downcast_ref::<ShxFace>());
                let Some(f) = face else {
                    if !r.tab && r.text.chars().any(|c| !js::is_ws(c)) {
                        canvas = true;
                    }
                    continue;
                };
                strokes = true;
                let st = r.st.as_deref();
                let col = run_color(st, color, "ink");
                let idx = match by_color.iter().position(|(c, _)| *c == col) {
                    Some(p) => p,
                    None => {
                        by_color.push((col.clone(), Vec::new()));
                        by_color.len() - 1
                    }
                };
                let Some(out) = by_color.get_mut(idx).map(|c| &mut c.1) else { continue };
                let size = t.h * r.hf;
                let x = x0 + r.x;
                let tan = match st.and_then(|s| s.obl) {
                    Some(o) => (o * core::f64::consts::PI / 180.0).jtan(),
                    None => lean,
                };
                if let Some(stk) = &r.stack {
                    let s2 = size * STACK_SCALE;
                    let bar = y + 0.36 * size;
                    let w_of = |s: &str| f.adv(s) * s2 * wf;
                    strokes_of(out, f, &stk.num, x + (r.w - w_of(&stk.num)) / 2.0, bar + 0.12 * size, s2, wf, tan, 1.0, fr);
                    strokes_of(out, f, &stk.den, x + (r.w - w_of(&stk.den)) / 2.0, bar - 0.12 * size - s2, s2, wf, tan, 1.0, fr);
                    if stk.sep != "^" {
                        rule(out, x, bar, r.w, fr);
                    }
                    continue;
                }
                let text = match &lay.rtl {
                    Some(_) if r.level.is_some_and(|l| l % 2 == 1) && !f.reverse => {
                        crate::bidi_text::plain_visual(&r.text, Some(true), Some(&|cp| f.font.shapes.contains_key(&cp)))
                    }
                    _ => r.text.clone(),
                };
                strokes_of(
                    out,
                    f,
                    &text,
                    x,
                    y,
                    size,
                    wf * js::or(st.and_then(|s| s.w), 1.0),
                    tan,
                    shx_track(st.map(MStyle::para).as_ref()),
                    fr,
                );
                if st.is_some_and(|s| s.u) {
                    rule(out, x, y - UNDERLINE_DROP * size, r.w, fr);
                }
                if st.is_some_and(|s| s.o) {
                    rule(out, x, y + 1.16 * size, r.w, fr);
                }
                if st.is_some_and(|s| s.k) {
                    rule(out, x, y + 0.36 * size, r.w, fr);
                }
            }
        }
        if !strokes {
            return None;
        }
        Some(ShxParts { parts: by_color.into_iter().map(|(c, p)| (Some(c), p)).collect(), rest: canvas })
    }
}
/// `strokesOf(out, f, str, x, y, size, wf, tan, track, fr)`: one string's strokes as line primitives. (x, y): where it starts on its
/// baseline, in the text's own frame; `size` the capitals' height, `wf` the width factor, `tan` the lean, `track` the advance's
/// factor (`\T`); `fr` = the text's frame (x, y, cos, sin). Returns where it ends.
#[allow(clippy::too_many_arguments)]
pub fn strokes_of(out: &mut Vec<Prim>, f: &ShxFace, s: &str, mut x: f64, y: f64, size: f64, wf: f64, tan: f64, track: f64, fr: Fr) -> f64 {
    let mut chars: Vec<char> = s.chars().collect();
    if f.reverse {
        chars.reverse();
    }
    let o = f.opts();
    for ch in chars {
        let Some(c) = char_glyph(&f.font, ch, &o) else {
            x += char_advance(&f.font, ch, &o) * size * wf * track;
            continue;
        };
        let k = c.k * size;
        for s in &c.g.strokes {
            let (mut px, mut py) = (0.0, 0.0);
            let mut i = 0;
            while i + 1 < s.len() {
                let gy = at(s, i + 1) * k;
                let lx = x + (at(s, i) * k + gy * tan) * wf;
                let ly = y + gy;
                let xx = fr.0 + lx * fr.2 - ly * fr.3;
                let yy = fr.1 + lx * fr.3 + ly * fr.2;
                if i > 0 {
                    out.push(Prim::l(px, py, xx, yy));
                }
                px = xx;
                py = yy;
                i += 2;
            }
        }
        x += c.g.end_x * k * wf * track;
    }
    x
}
/// `rule(out, x, y, w, fr)`: a horizontal rule at height y from x, w long, in the text's frame.
pub fn rule(out: &mut Vec<Prim>, x: f64, y: f64, w: f64, fr: Fr) {
    let a = |lx: f64| (fr.0 + lx * fr.2 - y * fr.3, fr.1 + lx * fr.3 + y * fr.2);
    let (p, q) = (a(x), a(x + w));
    out.push(Prim::l(p.0, p.1, q.0, q.1));
}
