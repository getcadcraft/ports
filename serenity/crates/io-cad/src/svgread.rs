//! `svgread.js` (0.14.0, MW.310, SVGIN): an SVG file read as curves with their colors and layers. Pure functions.
//!
//! [`read_svg`] gives the file's drawing elements as [`Item`]s: exact lines, ellipse pieces and Bezier curves in
//! millimetres, y up, the lower-left corner of what is drawn at (0, 0); the stroke and fill of each ('#rrggbb', or none)
//! and the name of the nearest group with a name. Text, pictures, gradients, clipping and broken links are counted in
//! `skipped`, never guessed at.
//!
//! The file is outside input. The reference's own bounds are kept: [`MAX_BYTES`] (the command checks it, before and
//! after unzipping), [`MAX_CURVES`] and eight levels of `<use>`. A page that hangs or runs out of stack is only a
//! nuisance in a browser; here it would take the drawing with it, so this port adds bounds the reference does not
//! have (each one ends the read with an error, never a guess):
//!
//! - [`MAX_NODES`] elements and [`MAX_DEPTH`] levels of nesting (the reference recurses per level and dies of a full
//!   stack at a few thousand);
//! - a scan budget for tags that do not close (the reference's tag pattern is quadratic on `<a <a <a …`);
//! - a walk budget ([`WALK_BUDGET`]) for `<use>` of `<use>` (eight levels of a thousand links each is 10^24 visits
//!   in the reference when the leaves draw nothing, since only curves are counted there);
//! - a path or polyline of more than [`MAX_CURVES`] pieces is read to its end (so a later mistake in it is still
//!   "could not be read", as in the reference) but only counted, not kept;
//! - every coordinate must be a finite number at the end (the reference places NaN objects).
//!
//! The XML reader is the reference's own small one (elements and attributes only), written here as a scanner that
//! takes exactly what its patterns take; this tree's other XML readers sit in crates above this one.

use std::collections::HashMap;
use std::rc::Rc;

use cc_cad::js;
use cc_cad_geom::jsmath::JsMath;

use crate::jsv;

/// The most curves one file may bring in.
pub const MAX_CURVES: usize = 50_000;
/// The most bytes one file may be (zipped, and unzipped).
pub const MAX_BYTES: usize = 20 * 1024 * 1024;
/// How deep `<use>` may refer to `<use>`.
const MAX_USE_DEPTH: usize = 8;
/// The most elements one file may have (this port's bound).
pub const MAX_NODES: usize = 1_000_000;
/// How deep elements may nest (this port's bound).
pub const MAX_DEPTH: usize = 1024;
/// The work one read may do while walking the drawing, `<use>` included: 16 for an element plus the bytes of its
/// attributes, each time it is visited (this port's bound; one pass over the largest file is under a third of it).
pub const WALK_BUDGET: u64 = 128 * 1024 * 1024;

/// A reading error: the reference's `Error('svg.<code>')`. Codes: `not_svg`, `empty`, `too_many`, `bad_path`, and from
/// the command `big` and `read`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvgError(pub &'static str);

const NOT_SVG: SvgError = SvgError("not_svg");
const EMPTY: SvgError = SvgError("empty");
const TOO_MANY: SvgError = SvgError("too_many");
const BAD_PATH: SvgError = SvgError("bad_path");
const READ: SvgError = SvgError("read");

pub type Pt = [f64; 2];
/// A 2D affine map `[a, b, c, d, e, f]`: x' = a x + c y + e, y' = b x + d y + f (SVG's order).
pub type Mat = [f64; 6];

const ID: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const TAU: f64 = std::f64::consts::PI * 2.0;
/// mm per CSS pixel.
const PX: f64 = 25.4 / 96.0;

/// One piece of a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line {
        a: Pt,
        b: Pt,
    },
    /// control points; the degree is one less than their number
    Bez(Vec<Pt>),
    /// c + u cos t + v sin t, t0 < t1
    Ell {
        c: Pt,
        u: Pt,
        v: Pt,
        t0: f64,
        t1: f64,
    },
}

/// One drawing element of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub curves: Vec<Curve>,
    /// '#rrggbb', or None for no stroke
    pub stroke: Option<String>,
    pub fill: Option<String>,
    /// the name of the nearest group with a name
    pub layer: Option<String>,
}

/// What the lengths in the file were counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// the file gives a real size
    File,
    /// pixels, taken at 96 to the inch
    Px,
}
impl Unit {
    pub fn as_str(self) -> &'static str {
        match self {
            Unit::File => "file",
            Unit::Px => "px",
        }
    }
}

/// `readSvg`'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgData {
    pub items: Vec<Item>,
    /// mm
    pub w: f64,
    pub h: f64,
    pub unit: Unit,
    /// what was left out, by kind, in the order first met: text, image, gradient, clip, use, or an element's name
    pub skipped: Vec<(String, usize)>,
    /// curves in all
    pub count: usize,
}

// ---------------------------------------------------------------------------------- a small XML reader

const NONE: u32 = u32::MAX;

/// The attributes the reader looks at; every other one is dropped as it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum A {
    Id,
    D,
    X1,
    Y1,
    X2,
    Y2,
    Points,
    X,
    Y,
    Width,
    Height,
    Rx,
    Ry,
    R,
    Cx,
    Cy,
    Display,
    Visibility,
    Href,
    ClipPath,
    Label,
    ViewBox,
    Par,
    Color,
    Stroke,
    Fill,
}

const ATTRS: [(&str, A); 26] = [
    ("id", A::Id),
    ("d", A::D),
    ("x1", A::X1),
    ("y1", A::Y1),
    ("x2", A::X2),
    ("y2", A::Y2),
    ("points", A::Points),
    ("x", A::X),
    ("y", A::Y),
    ("width", A::Width),
    ("height", A::Height),
    ("rx", A::Rx),
    ("ry", A::Ry),
    ("r", A::R),
    ("cx", A::Cx),
    ("cy", A::Cy),
    ("display", A::Display),
    ("visibility", A::Visibility),
    ("href", A::Href),
    ("clip-path", A::ClipPath),
    ("inkscape:label", A::Label),
    ("viewbox", A::ViewBox),
    ("preserveaspectratio", A::Par),
    ("color", A::Color),
    ("stroke", A::Stroke),
    ("fill", A::Fill),
];

/// The `style` attribute's entries the reader looks at (`styleOf`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Style {
    display: Option<String>,
    visibility: Option<String>,
    clip_path: Option<String>,
    color: Option<String>,
    stroke: Option<String>,
    fill: Option<String>,
}

#[derive(Clone, Debug)]
struct Node {
    /// an index into the tree's names
    name: u32,
    attrs: Vec<(A, String)>,
    style: Option<Box<Style>>,
    /// the `transform` attribute as one map, when it is there and not empty
    transform: Option<Box<Mat>>,
    first: u32,
    last: u32,
    next: u32,
    /// one past the last element inside this one (elements are numbered in the order they open)
    end: u32,
    /// the bytes of the attributes kept (what a visit may have to read)
    weight: u32,
}

/// The element tree (`xmlTree`): element 0 is the root above the file's own elements. Comments, CDATA, processing
/// instructions and the doctype are dropped.
#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    names: Vec<String>,
}

// the names the reader tells apart, at fixed places in `Tree::names`
const KNOWN: [&str; 32] = [
    "#root",
    "svg",
    "g",
    "a",
    "switch",
    "use",
    "symbol",
    "path",
    "line",
    "polyline",
    "polygon",
    "rect",
    "circle",
    "ellipse",
    "defs",
    "clippath",
    "mask",
    "pattern",
    "marker",
    "lineargradient",
    "radialgradient",
    "filter",
    "style",
    "script",
    "title",
    "desc",
    "metadata",
    "text",
    "image",
    "foreignobject",
    "textpath",
    "tspan",
];
const N_SVG: u32 = 1;
const N_G: u32 = 2;
const N_A: u32 = 3;
const N_SWITCH: u32 = 4;
const N_USE: u32 = 5;
const N_SYMBOL: u32 = 6;
const N_PATH: u32 = 7;
const N_LINE: u32 = 8;
const N_POLYLINE: u32 = 9;
const N_POLYGON: u32 = 10;
const N_RECT: u32 = 11;
const N_CIRCLE: u32 = 12;
const N_ELLIPSE: u32 = 13;
/// `NOT_DRAWN`: defs … metadata, and symbol
const N_DEFS: u32 = 14;
const N_METADATA: u32 = 26;
/// `SKIP_COUNT`: text, image, foreignobject, textpath, tspan
const N_TEXT: u32 = 27;
const N_IMAGE: u32 = 28;
const N_FOREIGN: u32 = 29;
const N_TSPAN: u32 = 31;

impl Tree {
    /// How many elements there are, the root included.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }
    /// An element's name: lower case, without its namespace prefix.
    pub fn name(&self, i: usize) -> &str {
        let n = self.nodes.get(i).map_or(NONE, |n| n.name);
        self.names.get(n as usize).map_or("", String::as_str)
    }
    /// An element's children, in order.
    pub fn children(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut c = self.nodes.get(i).map_or(NONE, |n| n.first);
        while let Some(n) = self.nodes.get(c as usize) {
            out.push(c as usize);
            c = n.next;
        }
        out
    }
    /// One of the attributes the reader keeps (lower case, `xlink:` dropped), entities replaced.
    pub fn attr(&self, i: usize, key: &str) -> Option<&str> {
        let a = ATTRS.iter().find(|(k, _)| *k == key)?.1;
        self.node(u32::try_from(i).ok()?)?.attr(a)
    }
    fn node(&self, i: u32) -> Option<&Node> {
        self.nodes.get(i as usize)
    }
}
impl Node {
    fn attr(&self, a: A) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| *k == a).map(|(_, v)| v.as_str())
    }
}

/// The bytes of the JS white space character at `i` (`\s`), 0 when there is none.
fn ws_at(b: &[u8], i: usize) -> usize {
    let g = |k: usize| b.get(i.saturating_add(k)).copied().unwrap_or(0);
    match g(0) {
        9..=13 | 32 => 1,
        0xC2 if g(1) == 0xA0 => 2,
        0xE1 if g(1) == 0x9A && g(2) == 0x80 => 3,
        0xE2 => match (g(1), g(2)) {
            (0x80, 0x80..=0x8A | 0xA8 | 0xA9 | 0xAF) | (0x81, 0x9F) => 3,
            _ => 0,
        },
        0xE3 if g(1) == 0x80 && g(2) == 0x80 => 3,
        0xEF if g(1) == 0xBB && g(2) == 0xBF => 3,
        _ => 0,
    }
}
fn skip_ws(b: &[u8], mut i: usize) -> usize {
    loop {
        let n = ws_at(b, i);
        if n == 0 {
            return i;
        }
        i = i.saturating_add(n);
    }
}
fn find_from(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    let rest = b.get(from..)?;
    if pat.is_empty() || rest.len() < pat.len() {
        return None;
    }
    let first = *pat.first()?;
    let mut at = 0usize;
    while let Some(k) = rest.get(at..)?.iter().position(|&c| c == first) {
        let p = at.saturating_add(k);
        if rest.get(p..p.saturating_add(pat.len())) == Some(pat) {
            return Some(from.saturating_add(p));
        }
        at = p.saturating_add(1);
    }
    None
}

/// `src.replace(/<open[\s\S]*?close/g, '')`: every stretch from `open` to the next `close` after it, removed.
fn strip_between(src: &[u8], open: &[u8], close: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0usize;
    while let Some(p) = find_from(src, i, open) {
        let Some(q) = find_from(src, p.saturating_add(open.len()), close) else { break };
        out.extend_from_slice(src.get(i..p).unwrap_or(&[]));
        i = q.saturating_add(close.len());
    }
    out.extend_from_slice(src.get(i..).unwrap_or(&[]));
    out
}

/// `src.replace(/<!DOCTYPE[^>[]*(\[[\s\S]*?\])?\s*>/i, '')`: the first doctype, with its internal subset.
fn strip_doctype(src: &mut Vec<u8>) {
    const WORD: &[u8] = b"<!DOCTYPE";
    let mut from = 0usize;
    // no later try can find an end once one search for "]" + ">" has failed
    let mut no_subset_end = false;
    while from.saturating_add(WORD.len()) <= src.len() {
        let Some(k) = src.get(from..).and_then(|r| r.windows(WORD.len()).position(|w| w.eq_ignore_ascii_case(WORD))) else { return };
        let p = from.saturating_add(k);
        let mut i = p.saturating_add(WORD.len());
        while src.get(i).is_some_and(|&c| c != b'>' && c != b'[') {
            i = i.saturating_add(1);
        }
        match src.get(i) {
            None => return,
            Some(b'>') => {
                src.drain(p..i.saturating_add(1));
                return;
            }
            Some(_) => {
                let mut end = None;
                if !no_subset_end {
                    let mut j = i.saturating_add(1);
                    while let Some(k) = src.get(j..).and_then(|r| r.iter().position(|&c| c == b']')) {
                        let close = j.saturating_add(k);
                        let after = skip_ws(src, close.saturating_add(1));
                        if src.get(after) == Some(&b'>') {
                            end = Some(after.saturating_add(1));
                            break;
                        }
                        j = close.saturating_add(1);
                    }
                    no_subset_end = end.is_none();
                }
                if let Some(e) = end {
                    src.drain(p..e);
                    return;
                }
                // every "<!DOCTYPE" before this "[" runs into it too
                from = i.saturating_add(1);
            }
        }
    }
}

/// `unescape`: the five named entities and numeric ones; anything else stays as written.
fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    const NAMED: [(&str, &str); 5] = [("amp;", "&"), ("lt;", "<"), ("gt;", ">"), ("quot;", "\""), ("apos;", "'")];
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut from = 0usize;
    while let Some(k) = b.get(i..).and_then(|r| r.iter().position(|&c| c == b'&')) {
        let amp = i.saturating_add(k);
        let body = amp.saturating_add(1);
        let named = NAMED
            .iter()
            .find(|(k, _)| b.get(body..body.saturating_add(k.len())).is_some_and(|x| x.eq_ignore_ascii_case(k.as_bytes())))
            .map(|(k, v)| ((*v).to_string(), body.saturating_add(k.len())));
        match named.or_else(|| numeric_entity(b, body)) {
            Some((text, end)) => {
                out.push_str(s.get(from..amp).unwrap_or(""));
                out.push_str(&text);
                from = end;
                i = end;
            }
            None => i = body,
        }
    }
    out.push_str(s.get(from..).unwrap_or(""));
    out
}

/// `#x[0-9a-f]+;` or `#\d+;` at `i` → its text (nothing for a number that is no character) and where it ends.
fn numeric_entity(b: &[u8], i: usize) -> Option<(String, usize)> {
    if b.get(i) != Some(&b'#') {
        return None;
    }
    let hex = matches!(b.get(i.saturating_add(1)), Some(b'x' | b'X'));
    let radix: u32 = if hex { 16 } else { 10 };
    let start = i.saturating_add(if hex { 2 } else { 1 });
    let mut j = start;
    let mut n: u32 = 0;
    while let Some(d) = b.get(j).and_then(|&c| char::from(c).to_digit(radix)) {
        // past the last character there is: any larger number will do
        n = n.saturating_mul(radix).saturating_add(d).min(0x0020_0000);
        j = j.saturating_add(1);
    }
    if j == start || b.get(j) != Some(&b';') {
        return None;
    }
    let text = if n > 0 && n < 0x0011_0000 {
        // half of a surrogate pair cannot stand alone in this port's strings
        char::from_u32(n).unwrap_or('\u{FFFD}').to_string()
    } else {
        String::new()
    };
    Some((text, j.saturating_add(1)))
}

fn is_name_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}
fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-')
}

struct RawTag {
    close: bool,
    name: (usize, usize),
    /// (name, value) ranges of the attributes that have a value
    attrs: Vec<((usize, usize), (usize, usize))>,
    selfc: bool,
    end: usize,
}

struct Scan {
    /// what is left of the work tags that do not close may cost
    budget: usize,
    no_dq: bool,
    no_sq: bool,
}

/// The reference's tag pattern at the `<` at `p`:
/// `<(\/?)([A-Za-z_][\w:.-]*)((?:\s+[^\s=/>]+(?:\s*=\s*(?:"[^"]*"|'[^']*'))?)*)\s*(\/?)>`.
/// Ok(None): no tag starts here.
fn tag_at(b: &[u8], p: usize, sc: &mut Scan) -> Result<Option<RawTag>, SvgError> {
    let mut i = p.saturating_add(1);
    let close = b.get(i) == Some(&b'/');
    if close {
        i = i.saturating_add(1);
    }
    if !b.get(i).is_some_and(|&c| is_name_start(c)) {
        return Ok(None);
    }
    let name_start = i;
    while b.get(i).is_some_and(|&c| is_name_char(c)) {
        i = i.saturating_add(1);
    }
    let name = (name_start, i);
    let mut attrs = Vec::new();
    // the farthest byte this attempt looked at: a failed attempt is charged up to it, so white space that is read and
    // then given back (after a name, after "=") cannot be read again for nothing by every "<" before it
    let mut far = i;
    let found = loop {
        let k = skip_ws(b, i);
        far = far.max(k);
        let attr_start = |j: usize| b.get(j).is_some_and(|&c| !matches!(c, b'=' | b'/' | b'>')) && ws_at(b, j) == 0;
        if k > i && attr_start(k) {
            let mut e = k;
            while attr_start(e) {
                e = e.saturating_add(1);
            }
            // the value, when "=" and a quoted text follow
            let mut after = e;
            let eq = skip_ws(b, e);
            far = far.max(eq);
            if b.get(eq) == Some(&b'=') {
                let q = skip_ws(b, eq.saturating_add(1));
                far = far.max(q);
                let quote = b.get(q).copied();
                let gone = match quote {
                    Some(b'"') => sc.no_dq,
                    Some(b'\'') => sc.no_sq,
                    _ => true,
                };
                if let Some(qc) = quote.filter(|_| !gone) {
                    let open = q.saturating_add(1);
                    match b.get(open..).and_then(|r| r.iter().position(|&c| c == qc)) {
                        Some(n) => {
                            let shut = open.saturating_add(n);
                            attrs.push(((k, e), (open, shut)));
                            after = shut.saturating_add(1);
                        }
                        // no such quote from here on: none for any later value either
                        None if qc == b'"' => sc.no_dq = true,
                        None => sc.no_sq = true,
                    }
                }
            }
            i = after;
            continue;
        }
        let mut t = k;
        let selfc = b.get(t) == Some(&b'/');
        if selfc {
            t = t.saturating_add(1);
        }
        i = t;
        break if b.get(t) == Some(&b'>') { Some((selfc, t.saturating_add(1))) } else { None };
    };
    match found {
        Some((selfc, end)) => Ok(Some(RawTag { close, name, attrs, selfc, end })),
        None => {
            // read for nothing: the reference's pattern costs the same, without a limit
            sc.budget = sc.budget.checked_sub(far.max(i).saturating_sub(p)).ok_or(READ)?;
            Ok(None)
        }
    }
}

/// `rawName.replace(/^[\w.-]+:/, '').toLowerCase()`: svg:path → path.
fn element_name(raw: &str) -> String {
    let b = raw.as_bytes();
    let mut i = 0usize;
    while b.get(i).is_some_and(|&c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-')) {
        i = i.saturating_add(1);
    }
    let rest = if i > 0 && b.get(i) == Some(&b':') { raw.get(i.saturating_add(1)..).unwrap_or("") } else { raw };
    rest.to_ascii_lowercase()
}

/// `styleOf(attrs)`: the entries of a `style` text this reader looks at.
fn style_of(text: &str) -> Style {
    let mut out = Style::default();
    for part in text.split(';') {
        let Some(i) = part.find(':').filter(|&i| i > 0) else { continue };
        let key = js::trim(part.get(..i).unwrap_or("")).to_lowercase();
        let slot = match key.as_str() {
            "display" => &mut out.display,
            "visibility" => &mut out.visibility,
            "clip-path" => &mut out.clip_path,
            "color" => &mut out.color,
            "stroke" => &mut out.stroke,
            "fill" => &mut out.fill,
            _ => continue,
        };
        *slot = Some(js::trim(part.get(i.saturating_add(1)..).unwrap_or("")).to_string());
    }
    out
}

/// The element tree of a file's text (`xmlTree`).
pub fn xml_tree(text: &str) -> Result<Tree, SvgError> {
    let mut src = strip_between(text.as_bytes(), b"<!--", b"-->");
    src = strip_between(&src, b"<![CDATA[", b"]]>");
    src = strip_between(&src, b"<?", b"?>");
    strip_doctype(&mut src);
    // whole characters were taken out between ASCII marks: still UTF-8
    let src = String::from_utf8_lossy(&src);
    let b = src.as_bytes();

    let mut names: Vec<String> = KNOWN.iter().map(|s| (*s).to_string()).collect();
    let mut name_ids: HashMap<String, u32> = names.iter().enumerate().map(|(i, n)| (n.clone(), u32::try_from(i).unwrap_or(NONE))).collect();
    let blank = Node { name: 0, attrs: Vec::new(), style: None, transform: None, first: NONE, last: NONE, next: NONE, end: 0, weight: 0 };
    let mut nodes: Vec<Node> = vec![blank.clone()];
    let mut stack: Vec<u32> = vec![0];
    let mut sc = Scan { budget: b.len().saturating_mul(4).saturating_add(65_536), no_dq: false, no_sq: false };
    let mut i = 0usize;
    while let Some(k) = b.get(i..).and_then(|r| r.iter().position(|&c| c == b'<')) {
        let p = i.saturating_add(k);
        let Some(tag) = tag_at(b, p, &mut sc)? else {
            i = p.saturating_add(1);
            continue;
        };
        i = tag.end;
        let name = element_name(src.get(tag.name.0..tag.name.1).unwrap_or(""));
        let name_id = match name_ids.get(&name) {
            Some(id) => *id,
            None => {
                let id = u32::try_from(names.len()).map_err(|_| READ)?;
                names.push(name.clone());
                name_ids.insert(name, id);
                id
            }
        };
        if tag.close {
            // the nearest open element of that name, and every one opened inside it
            let at = stack.iter().enumerate().skip(1).rev().find(|(_, n)| nodes.get(**n as usize).is_some_and(|n| n.name == name_id));
            // looking past the element opened last is work a file of stray closing tags could pile up
            let looked = at.map_or(stack.len(), |(depth, _)| stack.len().saturating_sub(depth));
            sc.budget = sc.budget.checked_sub(looked.saturating_sub(1)).ok_or(READ)?;
            if let Some((depth, _)) = at {
                let end = u32::try_from(nodes.len()).map_err(|_| READ)?;
                for n in stack.drain(depth..) {
                    if let Some(node) = nodes.get_mut(n as usize) {
                        node.end = end;
                    }
                }
            }
            continue;
        }
        if nodes.len() > MAX_NODES || stack.len() > MAX_DEPTH {
            return Err(READ);
        }
        let mut node = Node { name: name_id, ..blank.clone() };
        let mut weight = 0usize;
        let mut style_weight = 0usize;
        for (k, v) in &tag.attrs {
            let raw = src.get(k.0..k.1).unwrap_or("");
            let raw = raw.strip_prefix("xlink:").unwrap_or(raw);
            let key = if raw.is_ascii() { raw.to_ascii_lowercase() } else { raw.to_lowercase() };
            let value = || unescape(src.get(v.0..v.1).unwrap_or(""));
            match key.as_str() {
                "style" => {
                    let st = style_of(&value());
                    style_weight = [&st.display, &st.visibility, &st.clip_path, &st.color, &st.stroke, &st.fill]
                        .iter()
                        .fold(0usize, |n, v| n.saturating_add(v.as_ref().map_or(0, String::len)));
                    node.style = Some(Box::new(st));
                }
                "transform" => {
                    let v = value();
                    node.transform = if v.is_empty() { None } else { Some(Box::new(parse_transform(&v))) };
                }
                _ => {
                    let Some(a) = ATTRS.iter().find(|(n, _)| *n == key).map(|(_, a)| *a) else { continue };
                    let v = value();
                    weight = weight.saturating_add(v.len());
                    // a name written twice: the later one counts
                    node.attrs.retain(|(k, _)| *k != a);
                    node.attrs.push((a, v));
                }
            }
        }
        node.weight = u32::try_from(weight.saturating_add(style_weight)).unwrap_or(u32::MAX);
        let me = u32::try_from(nodes.len()).map_err(|_| READ)?;
        node.end = me.saturating_add(1);
        let parent = stack.last().copied().unwrap_or(0);
        nodes.push(node);
        let prev = nodes.get(parent as usize).map_or(NONE, |n| n.last);
        if let Some(n) = nodes.get_mut(prev as usize) {
            n.next = me;
        }
        if let Some(n) = nodes.get_mut(parent as usize) {
            if n.first == NONE {
                n.first = me;
            }
            n.last = me;
        }
        if !tag.selfc {
            stack.push(me);
        }
    }
    let end = u32::try_from(nodes.len()).map_err(|_| READ)?;
    for n in stack {
        if let Some(node) = nodes.get_mut(n as usize) {
            node.end = end;
        }
    }
    Ok(Tree { nodes, names })
}

// ---------------------------------------------------------------------------------- numbers, units, transforms

/// `[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?` at `i` → where it ends.
fn number_at(b: &[u8], i: usize) -> Option<usize> {
    let digit = |j: usize| b.get(j).is_some_and(u8::is_ascii_digit);
    let mut j = i;
    if matches!(b.get(j), Some(b'+' | b'-')) {
        j = j.saturating_add(1);
    }
    if digit(j) {
        while digit(j) {
            j = j.saturating_add(1);
        }
        if b.get(j) == Some(&b'.') {
            j = j.saturating_add(1);
            while digit(j) {
                j = j.saturating_add(1);
            }
        }
    } else if b.get(j) == Some(&b'.') && digit(j.saturating_add(1)) {
        j = j.saturating_add(1);
        while digit(j) {
            j = j.saturating_add(1);
        }
    } else {
        return None;
    }
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let mut k = j.saturating_add(1);
        if matches!(b.get(k), Some(b'+' | b'-')) {
            k = k.saturating_add(1);
        }
        if digit(k) {
            while digit(k) {
                k = k.saturating_add(1);
            }
            j = k;
        }
    }
    Some(j)
}

/// `nums(s)`: every number in a text, one after the other.
struct Nums<'a> {
    s: &'a str,
    i: usize,
}
fn nums(s: Option<&str>) -> Nums<'_> {
    Nums { s: s.unwrap_or(""), i: 0 }
}
impl Iterator for Nums<'_> {
    type Item = f64;
    fn next(&mut self) -> Option<f64> {
        let b = self.s.as_bytes();
        while self.i < b.len() {
            if let Some(e) = number_at(b, self.i) {
                let v = js::str_to_number(self.s.get(self.i..e).unwrap_or(""));
                self.i = e;
                return Some(v);
            }
            self.i = self.i.saturating_add(1);
        }
        None
    }
}
/// The four numbers of a viewBox, when there are exactly four.
fn four(s: Option<&str>) -> Option<[f64; 4]> {
    let mut it = nums(s);
    let v = [it.next()?, it.next()?, it.next()?, it.next()?];
    if it.next().is_some() { None } else { Some(v) }
}

/// An SVG length in mm and the unit it was written in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub mm: f64,
    pub unit: &'static str,
}

/// `lengthMm(v)`: mm per unit of an SVG length; None for % or an unknown unit.
pub fn length_mm(v: &str) -> Option<Length> {
    const UNIT_MM: [(&str, f64); 7] =
        [("px", PX), ("pt", 25.4 / 72.0), ("pc", 25.4 / 6.0), ("mm", 1.0), ("cm", 10.0), ("in", 25.4), ("q", 0.25)];
    let b = v.as_bytes();
    let start = skip_ws(b, 0);
    let end = number_at(b, start)?;
    let n = js::str_to_number(v.get(start..end).unwrap_or(""));
    let us = skip_ws(b, end);
    let mut ue = us;
    while b.get(ue).is_some_and(|&c| c.is_ascii_alphabetic() || c == b'%') {
        ue = ue.saturating_add(1);
    }
    if skip_ws(b, ue) != b.len() {
        return None;
    }
    let unit = v.get(us..ue).unwrap_or("").to_ascii_lowercase();
    if unit.is_empty() {
        return Some(Length { mm: n * PX, unit: "px" });
    }
    // the reference looks the unit up in a plain object, where "constructor" finds a function and the length becomes
    // NaN; here it is an unknown unit like any other word
    let (name, per) = UNIT_MM.iter().find(|(k, _)| *k == unit)?;
    Some(Length { mm: n * per, unit: name })
}

/// `len(v, dflt)`: a user length (x="12", r="3px"); units other than user units are converted as CSS pixels.
fn len(v: Option<&str>, dflt: f64) -> f64 {
    let Some(v) = v.filter(|v| !v.is_empty()) else { return dflt };
    match length_mm(v) {
        None => {
            let n = jsv::parse_float(v);
            if n.is_finite() { n } else { dflt }
        }
        Some(l) if l.unit == "px" => jsv::parse_float(v),
        Some(l) => l.mm / PX,
    }
}

/// `mul(m, n)`: the map that applies `n`, then `m`.
pub fn mul(m: &Mat, n: &Mat) -> Mat {
    let [m0, m1, m2, m3, m4, m5] = *m;
    let [n0, n1, n2, n3, n4, n5] = *n;
    [m0 * n0 + m2 * n1, m1 * n0 + m3 * n1, m0 * n2 + m2 * n3, m1 * n2 + m3 * n3, m0 * n4 + m2 * n5 + m4, m1 * n4 + m3 * n5 + m5]
}
/// `ap(m, p)`: a point through a map.
pub fn ap(m: &Mat, p: Pt) -> Pt {
    let [m0, m1, m2, m3, m4, m5] = *m;
    [m0 * p[0] + m2 * p[1] + m4, m1 * p[0] + m3 * p[1] + m5]
}
/// A direction through a map: no move.
fn apv(m: &Mat, v: Pt) -> Pt {
    let [m0, m1, m2, m3, _, _] = *m;
    [m0 * v[0] + m2 * v[1], m1 * v[0] + m3 * v[1]]
}
fn rad(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.0
}
fn shift(x: f64, y: f64) -> Mat {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

/// `parseTransform(s)`: the transform attribute as one map (left to right, as SVG applies them).
pub fn parse_transform(s: &str) -> Mat {
    const WORDS: [&str; 6] = ["matrix", "translate", "scale", "rotate", "skewx", "skewy"];
    let b = s.as_bytes();
    let mut m = ID;
    let mut i = 0usize;
    while i < b.len() {
        let word =
            WORDS.iter().find(|w| b.get(i..i.saturating_add(w.len())).is_some_and(|x| x.eq_ignore_ascii_case(w.as_bytes()))).copied();
        let Some(word) = word else {
            i = i.saturating_add(1);
            continue;
        };
        let open = skip_ws(b, i.saturating_add(word.len()));
        if b.get(open) != Some(&b'(') {
            i = i.saturating_add(1);
            continue;
        }
        let args = open.saturating_add(1);
        // no ")" from here on: none for any later word either
        let Some(n) = b.get(args..).and_then(|r| r.iter().position(|&c| c == b')')) else { break };
        let shut = args.saturating_add(n);
        // seven are enough to tell six from more
        let v: Vec<f64> = nums(s.get(args..shut)).take(7).collect();
        let at = |k: usize| v.get(k).copied();
        let mut n = ID;
        if let Some(v0) = at(0) {
            match word {
                "matrix" => {
                    if let [a, b, c, d, e, f] = v.as_slice() {
                        n = [*a, *b, *c, *d, *e, *f];
                    }
                }
                "translate" => n = shift(v0, at(1).unwrap_or(0.0)),
                "scale" => n = [v0, 0.0, 0.0, at(1).unwrap_or(v0), 0.0, 0.0],
                "rotate" => {
                    let a = rad(v0);
                    let (co, si) = (a.jcos(), a.jsin());
                    n = [co, si, -si, co, 0.0, 0.0];
                    if let (Some(x), Some(y)) = (at(1), at(2)) {
                        n = mul(&mul(&shift(x, y), &n), &shift(-x, -y));
                    }
                }
                "skewx" => n = [1.0, 0.0, rad(v0).jtan(), 1.0, 0.0, 0.0],
                _ => n = [1.0, rad(v0).jtan(), 0.0, 1.0, 0.0, 0.0],
            }
        }
        m = mul(&m, &n);
        i = shut.saturating_add(1);
    }
    m
}

/// `hidden(attrs)`: display none, or visibility hidden or collapse (the style entry before the attribute).
fn hidden(n: &Node) -> bool {
    let st = n.style.as_deref();
    let d = st.and_then(|s| s.display.as_deref()).or(n.attr(A::Display)).unwrap_or("");
    let v = st.and_then(|s| s.visibility.as_deref()).or(n.attr(A::Visibility)).unwrap_or("");
    d.to_lowercase() == "none" || matches!(v.to_lowercase().as_str(), "hidden" | "collapse")
}
/// Does the element name a clipping path (attribute or style entry, not empty)?
fn clipped(n: &Node) -> bool {
    n.attr(A::ClipPath).is_some_and(|s| !s.is_empty())
        || n.style.as_deref().and_then(|s| s.clip_path.as_deref()).is_some_and(|s| !s.is_empty())
}

// ---------------------------------------------------------------------------------- curves

fn map_curve(m: &Mat, q: &Curve) -> Curve {
    match q {
        Curve::Line { a, b } => Curve::Line { a: ap(m, *a), b: ap(m, *b) },
        Curve::Bez(p) => Curve::Bez(p.iter().map(|p| ap(m, *p)).collect()),
        Curve::Ell { c, u, v, t0, t1 } => Curve::Ell { c: ap(m, *c), u: apv(m, *u), v: apv(m, *v), t0: *t0, t1: *t1 },
    }
}

/// SVG's endpoint arc (F.6.5 of the SVG specification) as an ellipse piece; a straight line when a radius is 0.
fn arc_to(p0: Pt, rx: f64, ry: f64, phi_deg: f64, large: bool, sweep: bool, p1: Pt) -> Option<Curve> {
    if p0[0] == p1[0] && p0[1] == p1[1] {
        return None;
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if !(rx > 0.0) || !(ry > 0.0) {
        return Some(Curve::Line { a: p0, b: p1 });
    }
    let phi = rad(phi_deg % 360.0);
    let (co, si) = (phi.jcos(), phi.jsin());
    let (dx, dy) = ((p0[0] - p1[0]) / 2.0, (p0[1] - p1[1]) / 2.0);
    let (x1, y1) = (co * dx + si * dy, -si * dx + co * dy);
    let lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = js::max(0.0, num / den).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let c = [co * cx1 - si * cy1 + (p0[0] + p1[0]) / 2.0, si * cx1 + co * cy1 + (p0[1] + p1[1]) / 2.0];
    let ang = |ux: f64, uy: f64, vx: f64, vy: f64| (ux * vy - uy * vx).jatan2(ux * vx + uy * vy);
    let t1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && dt > 0.0 {
        dt -= TAU;
    } else if sweep && dt < 0.0 {
        dt += TAU;
    }
    let (u, v) = ([rx * co, rx * si], [-ry * si, ry * co]);
    Some(if dt >= 0.0 { Curve::Ell { c, u, v, t0: t1, t1: t1 + dt } } else { Curve::Ell { c, u, v, t0: t1 + dt, t1 } })
}

/// Where a shape's curves go: all of them counted, no more kept than a file may bring in.
#[derive(Default)]
struct Sink {
    out: Vec<Curve>,
    n: usize,
}
impl Sink {
    fn push(&mut self, q: Curve) {
        self.n = self.n.saturating_add(1);
        if self.out.len() <= MAX_CURVES {
            self.out.push(q);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Cmd(u8),
    Num(usize, usize),
    End,
}
/// A path's commands and numbers, one after the other: `[MmLlHhVvCcSsQqTtAaZz]` or a number; everything else is
/// passed over.
struct Toks<'a> {
    d: &'a str,
    i: usize,
    /// the token under the cursor, once looked at (an arc flag may leave the rest of a number here)
    cur: Option<Tok>,
}
impl Toks<'_> {
    fn peek(&mut self) -> Tok {
        if let Some(t) = self.cur {
            return t;
        }
        let b = self.d.as_bytes();
        let mut t = Tok::End;
        while let Some(&c) = b.get(self.i) {
            if b"MmLlHhVvCcSsQqTtAaZz".contains(&c) {
                self.i = self.i.saturating_add(1);
                t = Tok::Cmd(c);
                break;
            }
            if let Some(e) = number_at(b, self.i) {
                t = Tok::Num(self.i, e);
                self.i = e;
                break;
            }
            self.i = self.i.saturating_add(1);
        }
        self.cur = Some(t);
        t
    }
    fn take(&mut self) -> Tok {
        let t = self.peek();
        self.cur = None;
        t
    }
    /// `num()`: the next token as a finite number.
    fn num(&mut self) -> Result<f64, SvgError> {
        let Tok::Num(s, e) = self.take() else { return Err(BAD_PATH) };
        let v = js::str_to_number(self.d.get(s..e).unwrap_or(""));
        if v.is_finite() { Ok(v) } else { Err(BAD_PATH) }
    }
    /// `flag()`: an arc flag; flags may run together with what follows ("a1 1 0 01 5 5").
    fn flag(&mut self) -> Result<bool, SvgError> {
        let Tok::Num(s, e) = self.peek() else { return Err(BAD_PATH) };
        let first = match self.d.as_bytes().get(s) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(BAD_PATH),
        };
        let rest = s.saturating_add(1);
        self.cur = if rest == e { None } else { Some(Tok::Num(rest, e)) };
        Ok(first)
    }
}

fn path_into(d: &str, out: &mut Sink) -> Result<(), SvgError> {
    let mut t = Toks { d, i: 0, cur: None };
    let mut cmd = 0u8;
    let (mut cur, mut start): (Pt, Pt) = ([0.0, 0.0], [0.0, 0.0]);
    let (mut last_c, mut last_q): (Option<Pt>, Option<Pt>) = (None, None);
    loop {
        match t.peek() {
            Tok::End => break,
            Tok::Cmd(c) => {
                t.take();
                cmd = c;
            }
            Tok::Num(..) if cmd == 0 => return Err(BAD_PATH),
            Tok::Num(..) => {}
        }
        let rel = cmd.is_ascii_lowercase();
        let pt = |t: &mut Toks, cur: Pt| -> Result<Pt, SvgError> {
            let (x, y) = (t.num()?, t.num()?);
            Ok(if rel { [cur[0] + x, cur[1] + y] } else { [x, y] })
        };
        let mut line = |cur: &mut Pt, b: Pt| {
            if b[0] != cur[0] || b[1] != cur[1] {
                out.push(Curve::Line { a: *cur, b });
            }
            *cur = b;
        };
        match cmd.to_ascii_uppercase() {
            b'Z' => {
                line(&mut cur, start);
                (last_c, last_q) = (None, None);
                cmd = 0;
            }
            b'M' => {
                cur = pt(&mut t, cur)?;
                start = cur;
                cmd = if rel { b'l' } else { b'L' };
                (last_c, last_q) = (None, None);
            }
            b'L' => {
                let p = pt(&mut t, cur)?;
                line(&mut cur, p);
                (last_c, last_q) = (None, None);
            }
            b'H' => {
                let x = t.num()?;
                let p = [if rel { cur[0] + x } else { x }, cur[1]];
                line(&mut cur, p);
                (last_c, last_q) = (None, None);
            }
            b'V' => {
                let y = t.num()?;
                let p = [cur[0], if rel { cur[1] + y } else { y }];
                line(&mut cur, p);
                (last_c, last_q) = (None, None);
            }
            c @ (b'C' | b'S') => {
                let p1 = if c == b'C' { pt(&mut t, cur)? } else { last_c.map_or(cur, |l| [2.0 * cur[0] - l[0], 2.0 * cur[1] - l[1]]) };
                let p2 = pt(&mut t, cur)?;
                let p3 = pt(&mut t, cur)?;
                out.push(Curve::Bez(vec![cur, p1, p2, p3]));
                (last_c, last_q) = (Some(p2), None);
                cur = p3;
            }
            c @ (b'Q' | b'T') => {
                let p1 = if c == b'Q' { pt(&mut t, cur)? } else { last_q.map_or(cur, |l| [2.0 * cur[0] - l[0], 2.0 * cur[1] - l[1]]) };
                let p2 = pt(&mut t, cur)?;
                out.push(Curve::Bez(vec![cur, p1, p2]));
                (last_q, last_c) = (Some(p1), None);
                cur = p2;
            }
            b'A' => {
                let (rx, ry, phi) = (t.num()?, t.num()?, t.num()?);
                let (la, sw) = (t.flag()?, t.flag()?);
                let p1 = pt(&mut t, cur)?;
                if let Some(q) = arc_to(cur, rx, ry, phi, la, sw, p1) {
                    out.push(q);
                }
                cur = p1;
                (last_c, last_q) = (None, None);
            }
            _ => return Err(BAD_PATH),
        }
    }
    Ok(())
}

/// `pathCurves(d)`: a path's `d` attribute as curves (user units of the path).
pub fn path_curves(d: &str) -> Result<Vec<Curve>, SvgError> {
    let mut s = Sink::default();
    path_into(d, &mut s)?;
    if s.n > MAX_CURVES { Err(TOO_MANY) } else { Ok(s.out) }
}

fn ellipse_whole(cx: f64, cy: f64, rx: f64, ry: f64) -> Curve {
    Curve::Ell { c: [cx, cy], u: [rx, 0.0], v: [0.0, ry], t0: 0.0, t1: TAU }
}

/// `shapeCurves(n)`: one drawing element's curves in its own user units; None for an element that is not geometry.
fn shape_curves(n: &Node) -> Result<Option<Sink>, SvgError> {
    let a = |k: A| n.attr(k);
    let l = |k: A| len(n.attr(k), 0.0);
    let mut out = Sink::default();
    match n.name {
        N_PATH => path_into(a(A::D).unwrap_or(""), &mut out)?,
        N_LINE => out.push(Curve::Line { a: [l(A::X1), l(A::Y1)], b: [l(A::X2), l(A::Y2)] }),
        N_POLYLINE | N_POLYGON => {
            let mut v = nums(a(A::Points));
            let (mut first, mut prev): (Option<Pt>, Option<Pt>) = (None, None);
            let mut count = 0usize;
            while let (Some(x), Some(y)) = (v.next(), v.next()) {
                let p = [x, y];
                if let Some(q) = prev.filter(|q| q[0] != x || q[1] != y) {
                    out.push(Curve::Line { a: q, b: p });
                }
                first = first.or(Some(p));
                prev = Some(p);
                count = count.saturating_add(1);
            }
            // a polygon of more than two points runs back to its first
            if let (N_POLYGON, true, Some(f), Some(q)) = (n.name, count > 2, first, prev)
                && (q[0] != f[0] || q[1] != f[1])
            {
                out.push(Curve::Line { a: q, b: f });
            }
        }
        N_RECT => {
            let (x, y, w, h) = (l(A::X), l(A::Y), l(A::Width), l(A::Height));
            if !(w > 0.0) || !(h > 0.0) {
                return Ok(Some(out));
            }
            let (rx, ry) = (a(A::Rx).map(|v| len(Some(v), 0.0)), a(A::Ry).map(|v| len(Some(v), 0.0)));
            let rx0 = rx.or(ry).unwrap_or(0.0);
            let ry0 = ry.unwrap_or(rx0);
            let rx = js::min(js::max(0.0, rx0), w / 2.0);
            let ry = js::min(js::max(0.0, ry0), h / 2.0);
            // the reference writes the outline as a path and reads that: the same here, number for number
            let s = js::num_to_string;
            let d = if !(rx > 0.0) || !(ry > 0.0) {
                format!("M{},{}H{}V{}H{}Z", s(x), s(y), s(x + w), s(y + h), s(x))
            } else {
                let arc = format!("A{},{} 0 0 1 ", s(rx), s(ry));
                format!(
                    "M{},{}H{}{arc}{},{}V{}{arc}{},{}H{}{arc}{},{}V{}{arc}{},{}Z",
                    s(x + rx),
                    s(y),
                    s(x + w - rx),
                    s(x + w),
                    s(y + ry),
                    s(y + h - ry),
                    s(x + w - rx),
                    s(y + h),
                    s(x + rx),
                    s(x),
                    s(y + h - ry),
                    s(y + ry),
                    s(x + rx),
                    s(y)
                )
            };
            path_into(&d, &mut out)?;
        }
        N_CIRCLE => {
            let r = l(A::R);
            if r > 0.0 {
                out.push(ellipse_whole(l(A::Cx), l(A::Cy), r, r));
            }
        }
        N_ELLIPSE => {
            let (rx, ry) = (l(A::Rx), l(A::Ry));
            if rx > 0.0 && ry > 0.0 {
                out.push(ellipse_whole(l(A::Cx), l(A::Cy), rx, ry));
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(out))
}

/// `rootMap(svg)`: the root's mm per user unit with the viewBox shift, and how the size was found.
fn root_map(svg: &Node) -> (Mat, Unit) {
    let w = svg.attr(A::Width).and_then(length_mm);
    let h = svg.attr(A::Height).and_then(length_mm);
    let vb = four(svg.attr(A::ViewBox)).filter(|v| v[2] > 0.0 && v[3] > 0.0);
    match (vb, w, h) {
        (Some(vb), w, h) if w.is_some() || h.is_some() => {
            let wmm = w.map_or_else(|| h.map_or(f64::NAN, |h| h.mm * vb[2] / vb[3]), |w| w.mm);
            let hmm = h.map_or_else(|| w.map_or(f64::NAN, |w| w.mm * vb[3] / vb[2]), |h| h.mm);
            let par = js::trim(svg.attr(A::Par).unwrap_or("")).to_lowercase();
            let (mut sx, mut sy, mut dx, mut dy) = (wmm / vb[2], hmm / vb[3], 0.0, 0.0);
            if !par.starts_with("none") {
                let s = if whole_word(&par, "slice") { js::max(sx, sy) } else { js::min(sx, sy) };
                let al = par.split(js::is_ws).next().filter(|a| !a.is_empty()).unwrap_or("xmidymid");
                let part = |lo: &str, hi: &str| {
                    if al.contains(lo) {
                        0.0
                    } else if al.contains(hi) {
                        1.0
                    } else {
                        0.5
                    }
                };
                dx = (wmm - vb[2] * s) * part("xmin", "xmax");
                dy = (hmm - vb[3] * s) * part("ymin", "ymax");
                sx = s;
                sy = s;
            }
            ([sx, 0.0, 0.0, sy, dx - vb[0] * sx, dy - vb[1] * sy], Unit::File)
        }
        // width in mm etc., no viewBox: user units are CSS px
        (None, Some(w), _) if w.unit != "px" => ([PX, 0.0, 0.0, PX, 0.0, 0.0], Unit::File),
        (Some(vb), _, _) => ([PX, 0.0, 0.0, PX, -vb[0] * PX, -vb[1] * PX], Unit::Px),
        _ => ([PX, 0.0, 0.0, PX, 0.0, 0.0], Unit::Px),
    }
}

/// `/\bword\b/.test(s)`
fn whole_word(s: &str, word: &str) -> bool {
    let b = s.as_bytes();
    let w = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    s.match_indices(word).any(|(i, _)| !(i > 0 && w(b.get(i.saturating_sub(1)))) && !w(b.get(i.saturating_add(word.len()))))
}

// ---------------------------------------------------------------------------------- colors and groups

/// A paint, as `paintOf` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paint {
    /// nothing said, or `inherit`
    Inherit,
    /// `currentColor`
    Current,
    /// '#rrggbb', or None for none, transparent and what is not a color
    Color(Option<String>),
    /// `url(…)`: a gradient or a pattern, which is not brought in
    Gradient,
}

const NAMED: [(&str, &str); 22] = [
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("red", "#ff0000"),
    ("green", "#008000"),
    ("lime", "#00ff00"),
    ("blue", "#0000ff"),
    ("yellow", "#ffff00"),
    ("cyan", "#00ffff"),
    ("aqua", "#00ffff"),
    ("magenta", "#ff00ff"),
    ("fuchsia", "#ff00ff"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("silver", "#c0c0c0"),
    ("maroon", "#800000"),
    ("olive", "#808000"),
    ("purple", "#800080"),
    ("teal", "#008080"),
    ("navy", "#000080"),
    ("orange", "#ffa500"),
    ("brown", "#a52a2a"),
    ("pink", "#ffc0cb"),
];

/// `rgb(…)` / `rgba(…)`: three numbers, each a percentage or not, with a comma or a space between.
fn rgb_of(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut i = if s.starts_with("rgba(") {
        5
    } else if s.starts_with("rgb(") {
        4
    } else {
        return None;
    };
    i = skip_ws(b, i);
    let mut out = String::from("#");
    for k in 0..3 {
        if k > 0 {
            // \s*[, ]\s*: white space round one comma, or white space with a plain space in it
            let (mut commas, mut spaces) = (0usize, 0usize);
            loop {
                let n = ws_at(b, i);
                match b.get(i) {
                    Some(b',') => commas = commas.saturating_add(1),
                    Some(b' ') => spaces = spaces.saturating_add(1),
                    _ if n > 0 => {}
                    _ => break,
                }
                i = i.saturating_add(n.max(1));
            }
            if !(commas == 1 || (commas == 0 && spaces > 0)) {
                return None;
            }
        }
        let start = i;
        while b.get(i).is_some_and(|&c| c.is_ascii_digit() || c == b'.') {
            i = i.saturating_add(1);
        }
        if i == start {
            return None;
        }
        let x = js::str_to_number(s.get(start..i).unwrap_or(""));
        let pct = b.get(i) == Some(&b'%');
        if pct {
            i = i.saturating_add(1);
        }
        let v = js::round(if pct { x * 255.0 / 100.0 } else { x });
        // "1.2.3" is no number: the reference writes "NaN" into the color; here that part is 0
        let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 255.0) };
        // 0..=255 and integral: exact as u8
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = v as u8;
        out.push_str(&format!("{byte:02x}"));
    }
    Some(out)
}

/// `paintOf(v)`: a paint as a color, none, or what it stands for.
pub fn paint_of(v: Option<&str>) -> Paint {
    let s = js::trim(v.unwrap_or("")).to_lowercase();
    match s.as_str() {
        "" | "inherit" => return Paint::Inherit,
        "none" | "transparent" => return Paint::Color(None),
        "currentcolor" => return Paint::Current,
        _ => {}
    }
    if s.starts_with("url(") {
        return Paint::Gradient;
    }
    if let Some(h) = s.strip_prefix('#').filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit())) {
        match h.len() {
            3 => return Paint::Color(Some(format!("#{}", h.chars().flat_map(|c| [c, c]).collect::<String>()))),
            6 | 8 => return Paint::Color(Some(format!("#{}", h.get(..6).unwrap_or("")))),
            _ => {}
        }
    }
    if let Some(c) = rgb_of(&s) {
        return Paint::Color(Some(c));
    }
    Paint::Color(NAMED.iter().find(|(k, _)| *k == s).map(|(_, v)| (*v).to_string()))
}

/// `cleanLayerName(s)`: a group's name as a layer name (64 characters at most).
pub fn clean_layer_name(s: &str) -> String {
    let kept: String = s
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`' | '\u{0}'..='\u{1f}'))
        .collect();
    // runs of white space become one space, none at the ends
    let words: Vec<&str> = kept.split(js::is_ws).filter(|w| !w.is_empty()).collect();
    js::slice16(&words.join(" "), 64)
}
fn name_of(n: &Node) -> String {
    clean_layer_name(n.attr(A::Label).filter(|s| !s.is_empty()).or(n.attr(A::Id)).unwrap_or(""))
}

/// `us.stroke` / `us.fill`: not said, none, or a color.
#[derive(Clone, Debug, Default, PartialEq)]
enum Ink {
    #[default]
    Unset,
    None,
    Color(Rc<str>),
}
/// What runs down the tree: color, stroke, fill and the layer.
#[derive(Clone, Debug, Default)]
struct St {
    color: Option<Rc<str>>,
    stroke: Ink,
    fill: Ink,
    stroke_special: bool,
    fill_special: bool,
    layer: Option<Rc<str>>,
}

/// `styleFor(n, up)`: stroke, fill, color and the layer inherit down the tree.
fn style_for(n: &Node, up: &St) -> St {
    let st = n.style.as_deref();
    let mut out = up.clone();
    let color = st.and_then(|s| s.color.as_deref()).or(n.attr(A::Color));
    if let Paint::Color(Some(c)) = paint_of(color) {
        out.color = Some(Rc::from(c));
    }
    let stroke = st.and_then(|s| s.stroke.as_deref()).or(n.attr(A::Stroke));
    let fill = st.and_then(|s| s.fill.as_deref()).or(n.attr(A::Fill));
    for (v, stroke) in [(stroke, true), (fill, false)] {
        let (ink, special) = match paint_of(v) {
            Paint::Inherit => continue,
            // (what was said above about a gradient stays, as in the reference)
            Paint::Current => (Ink::Color(out.color.clone().unwrap_or_else(|| Rc::from("#000000"))), None),
            Paint::Color(c) => (c.map_or(Ink::None, |c| Ink::Color(Rc::from(c))), Some(false)),
            Paint::Gradient => (Ink::None, Some(true)),
        };
        if stroke {
            out.stroke = ink;
            out.stroke_special = special.unwrap_or(out.stroke_special);
        } else {
            out.fill = ink;
            out.fill_special = special.unwrap_or(out.fill_special);
        }
    }
    if n.name == N_G {
        let name = name_of(n);
        if !name.is_empty() {
            out.layer = Some(Rc::from(name));
        }
    }
    out
}

// ---------------------------------------------------------------------------------- the file

struct Frame {
    /// the next element to look at here
    cur: u32,
    /// a `<use>` of one element: no brothers after it
    single: bool,
    m: Mat,
    depth: usize,
    st: St,
}

/// Go into an element: its children (or the one element a `<use>` names) are looked at next.
fn inside(stack: &mut Vec<Frame>, cur: u32, single: bool, m: Mat, depth: usize, st: St) -> Result<(), SvgError> {
    if stack.len() > MAX_DEPTH.saturating_mul(MAX_USE_DEPTH.saturating_add(2)) {
        return Err(READ);
    }
    stack.push(Frame { cur, single, m, depth, st });
    Ok(())
}

fn skip(skipped: &mut Vec<(String, usize)>, kind: &str) {
    match skipped.iter_mut().find(|(k, _)| k == kind) {
        Some(slot) => slot.1 = slot.1.saturating_add(1),
        None => skipped.push((kind.to_string(), 1)),
    }
}

/// `readSvg(text)`: read an SVG file's text (see the module's header).
pub fn read_svg(text: &str) -> Result<SvgData, SvgError> {
    let tree = xml_tree(text)?;
    let svg_at = tree.nodes.iter().position(|n| n.name == N_SVG).ok_or(NOT_SVG)?;
    let svg_id = u32::try_from(svg_at).map_err(|_| READ)?;
    let svg = tree.node(svg_id).ok_or(NOT_SVG)?;
    // ids inside the drawing; of two elements with one id the later one is found
    let mut ids: HashMap<&str, u32> = HashMap::new();
    for i in svg_id..svg.end {
        if let Some(id) = tree.node(i).and_then(|n| n.attr(A::Id)).filter(|s| !s.is_empty()) {
            ids.insert(id, i);
        }
    }
    let (base, unit) = root_map(svg);
    let flip = mul(&[1.0, 0.0, 0.0, -1.0, 0.0, 0.0], &base);
    let mut items: Vec<Item> = Vec::new();
    let mut skipped: Vec<(String, usize)> = Vec::new();
    let mut count = 0usize;
    let mut budget = WALK_BUDGET;
    let mut stack = vec![Frame { cur: svg.first, single: false, m: ID, depth: 0, st: St::default() }];
    while let Some(top) = stack.last_mut() {
        let id = top.cur;
        let Some(c) = tree.node(id) else {
            stack.pop();
            continue;
        };
        top.cur = if top.single { NONE } else { c.next };
        budget = budget.checked_sub(u64::from(c.weight).saturating_add(16)).ok_or(TOO_MANY)?;
        if hidden(c) || (N_DEFS..=N_METADATA).contains(&c.name) || c.name == N_SYMBOL {
            continue;
        }
        if (N_TEXT..=N_TSPAN).contains(&c.name) {
            skip(&mut skipped, if c.name == N_IMAGE || c.name == N_FOREIGN { "image" } else { "text" });
            continue;
        }
        let (m, depth) = (top.m, top.depth);
        let mc = c.transform.as_deref().map_or(m, |t| mul(&m, t));
        let us = style_for(c, &top.st);
        match c.name {
            N_G | N_A | N_SWITCH => {
                if clipped(c) {
                    skip(&mut skipped, "clip");
                }
                inside(&mut stack, c.first, false, mc, depth, us)?;
                continue;
            }
            N_SVG => {
                let mut mn = mul(&mc, &shift(len(c.attr(A::X), 0.0), len(c.attr(A::Y), 0.0)));
                let (w, h) = (len(c.attr(A::Width), f64::NAN), len(c.attr(A::Height), f64::NAN));
                if let Some(vb) = four(c.attr(A::ViewBox)).filter(|v| v[2] > 0.0 && v[3] > 0.0 && w > 0.0 && h > 0.0) {
                    let s = js::min(w / vb[2], h / vb[3]);
                    mn = mul(&mn, &[s, 0.0, 0.0, s, -vb[0] * s, -vb[1] * s]);
                }
                inside(&mut stack, c.first, false, mn, depth, us)?;
                continue;
            }
            N_USE => {
                let href = c.attr(A::Href).unwrap_or("");
                let target = ids.get(href.strip_prefix('#').unwrap_or(href)).copied().filter(|_| depth < MAX_USE_DEPTH);
                let Some((rid, r)) = target.and_then(|rid| tree.node(rid).map(|r| (rid, r))) else {
                    skip(&mut skipped, "use");
                    continue;
                };
                let mu = mul(&mc, &shift(len(c.attr(A::X), 0.0), len(c.attr(A::Y), 0.0)));
                let (cur, single) = if r.name == N_SYMBOL { (r.first, false) } else { (rid, true) };
                inside(&mut stack, cur, single, mu, depth.saturating_add(1), us)?;
                continue;
            }
            _ => {}
        }
        let own = match shape_curves(c) {
            Ok(Some(own)) => own,
            // not geometry: what is inside it may be
            Ok(None) => {
                if c.first != NONE {
                    inside(&mut stack, c.first, false, mc, depth, us)?;
                }
                continue;
            }
            Err(_) => {
                skip(&mut skipped, tree.names.get(c.name as usize).map_or("", String::as_str));
                continue;
            }
        };
        if own.n == 0 {
            continue;
        }
        if clipped(c) {
            skip(&mut skipped, "clip");
        }
        if us.fill_special || us.stroke_special {
            skip(&mut skipped, "gradient");
        }
        count = count.saturating_add(own.n);
        if count > MAX_CURVES {
            return Err(TOO_MANY);
        }
        // SVG paints black fill and no stroke when nothing says otherwise
        let fill = match &us.fill {
            Ink::Unset => Some("#000000".to_string()),
            Ink::None => None,
            Ink::Color(c) => Some(c.to_string()),
        };
        let stroke = match &us.stroke {
            Ink::Color(c) => Some(c.to_string()),
            _ => None,
        };
        let to = mul(&flip, &mc);
        items.push(Item {
            curves: own.out.iter().map(|q| map_curve(&to, q)).collect(),
            stroke,
            fill,
            layer: us.layer.as_deref().filter(|l| !l.is_empty()).map(str::to_string),
        });
    }
    if items.is_empty() {
        return Err(EMPTY);
    }
    let b = bounds_of(items.iter().flat_map(|i| i.curves.iter()));
    let back = shift(-b.x0, -b.y0);
    for it in &mut items {
        for q in &mut it.curves {
            *q = map_curve(&back, q);
        }
    }
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    // this port's bound: a drawing takes no object that is not made of numbers
    if !(w.is_finite() && h.is_finite() && items.iter().all(|i| i.curves.iter().all(finite))) {
        return Err(READ);
    }
    Ok(SvgData { items, w, h, unit, skipped, count })
}

fn finite(q: &Curve) -> bool {
    let ok = |p: &Pt| p[0].is_finite() && p[1].is_finite();
    match q {
        Curve::Line { a, b } => ok(a) && ok(b),
        Curve::Bez(p) => p.iter().all(ok),
        Curve::Ell { c, u, v, t0, t1 } => ok(c) && ok(u) && ok(v) && t0.is_finite() && t1.is_finite(),
    }
}

// ---------------------------------------------------------------------------------- size

/// `ellAt(q, t)`: the point of an ellipse piece at parameter t.
pub fn ell_at(c: Pt, u: Pt, v: Pt, t: f64) -> Pt {
    let (co, si) = (t.jcos(), t.jsin());
    [c[0] + u[0] * co + v[0] * si, c[1] + u[1] * co + v[1] * si]
}
/// `bezAt(P, t)`: the point of a Bezier curve at t (de Casteljau).
pub fn bez_at(p: &[Pt], t: f64) -> Pt {
    let mut q: Vec<Pt> = p.to_vec();
    let mut n = q.len();
    while n > 1 {
        n = n.saturating_sub(1);
        for i in 0..n {
            let Some(b) = q.get(i.saturating_add(1)).copied() else { break };
            if let Some(a) = q.get_mut(i) {
                *a = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            }
        }
    }
    q.first().copied().unwrap_or([f64::NAN, f64::NAN])
}
/// A curve's first point.
pub fn start_of(q: &Curve) -> Pt {
    match q {
        Curve::Line { a, .. } => *a,
        Curve::Bez(p) => p.first().copied().unwrap_or([f64::NAN, f64::NAN]),
        Curve::Ell { c, u, v, t0, .. } => ell_at(*c, *u, *v, *t0),
    }
}
/// A curve's last point.
pub fn end_of(q: &Curve) -> Pt {
    match q {
        Curve::Line { b, .. } => *b,
        Curve::Bez(p) => p.last().copied().unwrap_or([f64::NAN, f64::NAN]),
        Curve::Ell { c, u, v, t1, .. } => ell_at(*c, *u, *v, *t1),
    }
}

/// `samples(q, n)`: points along a curve (for the bounding box: exact at the ends and at the extremes of an ellipse;
/// `n` steps on curves).
pub fn samples(q: &Curve, n: usize) -> Vec<Pt> {
    let nf = jsv::us2f(n);
    match q {
        Curve::Line { a, b } => vec![*a, *b],
        Curve::Bez(p) => (0..=n).map(|i| bez_at(p, jsv::us2f(i) / nf)).collect(),
        Curve::Ell { c, u, v, t0, t1 } => {
            let mut out: Vec<Pt> = (0..=n).map(|i| ell_at(*c, *u, *v, t0 + (t1 - t0) * jsv::us2f(i) / nf)).collect();
            for d in [0usize, 1] {
                let t = if d == 0 { v[0].jatan2(u[0]) } else { v[1].jatan2(u[1]) };
                for k in -4i32..=4 {
                    let tt = t + f64::from(k) * std::f64::consts::PI;
                    if tt > *t0 && tt < *t1 {
                        out.push(ell_at(*c, *u, *v, tt));
                    }
                }
            }
            out
        }
    }
}

/// A box: `boundsOf`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `boundsOf(curves)`: the box round curves, from their samples.
pub fn bounds_of<'a>(curves: impl IntoIterator<Item = &'a Curve>) -> Box2 {
    let mut b = Box2 { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for q in curves {
        for p in samples(q, 64) {
            if p[0] < b.x0 {
                b.x0 = p[0];
            }
            if p[0] > b.x1 {
                b.x1 = p[0];
            }
            if p[1] < b.y0 {
                b.y0 = p[1];
            }
            if p[1] > b.y1 {
                b.y1 = p[1];
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree as text: `a(b(c),d),e`.
    fn shape(t: &Tree) -> String {
        fn go(t: &Tree, i: usize) -> String {
            let kids: Vec<String> = t.children(i).into_iter().map(|c| go(t, c)).collect();
            if kids.is_empty() { t.name(i).to_string() } else { format!("{}({})", t.name(i), kids.join(",")) }
        }
        t.children(0).into_iter().map(|c| go(t, c)).collect::<Vec<_>>().join(",")
    }
    fn tree(s: &str) -> Tree {
        xml_tree(s).expect("a tree")
    }

    /// Expected: 0.14.0 `xmlTree` under node on the same texts (the names of the elements, nested).
    #[test]
    fn what_is_a_tag_and_what_is_dropped() {
        for (text, want) in [
            ("<!-- a --><a/><!-- b <b/> --><c/><!-- open <d/>", "a,c,d"),
            ("<a/><![CDATA[ <b/> ]]><c/><![CDATA[ <d/>", "a,c,d"),
            ("<?xml version=\"1.0\"?><a/><?p <b/> ?><c/><?open <d/>", "a,c,d"),
            ("<!DOCTYPE x><a/>", "a"),
            ("<!DOCTYPE x [ <b/> ]><a/>", "a"),
            ("<!DOCTYPE x [ ] ] > <a/>", "a"),
            ("<!doctype x [ <b/> <a/>", "b,a"),
            ("<!DOCTYPE x <a/>", ""),
            ("<!DOCTYPE a [ <!DOCTYPE b> <c/> ]> <d/>", "d"),
            ("<a><b><c></b><d/></a><e/>", "a(b(c),d),e"),
            ("<a><b></c></b></a></a><d/>", "a(b),d"),
            ("<a b>", "a"),
            ("<a b/>", "a"),
            ("<a b = \"1\" c='2'/>", "a"),
            ("<a b=\"1\"c=\"2\"/>", ""),
            ("<a b=1/>", ""),
            ("<a \"b\"=\"1\"/>", "a"),
            ("<a/ >", ""),
            ("< a/>", ""),
            ("<a\n\tb=\"1\"\n/>", "a"),
            ("<1a/>", ""),
            ("<_a.b-c:d/>", "d"),
            ("<a:b:c/>", "b:c"),
            ("</a b=\"1\">", ""),
        ] {
            assert_eq!(shape(&tree(text)), want, "{text}");
        }
    }

    /// Expected: 0.14.0 `xmlTree` under node: the attributes of the one element.
    #[test]
    fn attributes_and_their_entities() {
        let t = tree("<a id=\"&amp;&lt;&gt;&quot;&apos;&AMP;&Lt;\"/>");
        assert_eq!(t.attr(1, "id"), Some("&<>\"'&<"));
        let t = tree("<a id=\"&#65;&#x41;&#X42;&#0;&#x110000;&#99999999999999999999;&#x10FFFF;|&#12a;&#x;&#;&amp&unknown;&&amp;\"/>");
        assert_eq!(t.attr(1, "id"), Some("AAB\u{10FFFF}|&#12a;&#x;&#;&amp&unknown;&&"));
        // a name written twice, in any capitals: the last one; xlink: is dropped from a name
        let t = tree("<a id=\"x\" id=\"y\" ID=\"z\" href=\"p\" xlink:href=\"q\"/>");
        assert_eq!((t.attr(1, "id"), t.attr(1, "href")), (Some("z"), Some("q")));
        // an attribute the reader never looks at is not kept
        let t = tree("<a data-big=\"x\" d=\"M0 0\"/>");
        assert_eq!((t.attr(1, "d"), t.attr(1, "data-big")), (Some("M0 0"), None));
    }

    /// JS `\s`: the white space a tag may have between its parts.
    #[test]
    fn white_space_is_javascript_s() {
        for c in [
            '\t', '\n', '\u{b}', '\u{c}', '\r', ' ', '\u{a0}', '\u{1680}', '\u{2000}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}',
            '\u{205f}', '\u{3000}', '\u{feff}',
        ] {
            let s = c.to_string();
            assert_eq!(ws_at(s.as_bytes(), 0), s.len(), "{:x}", c as u32);
            assert!(js::is_ws(c));
        }
        for c in ['a', '\u{85}', '\u{200b}', '\u{180e}', '\u{e9}', '\u{2060}'] {
            let s = c.to_string();
            assert_eq!(ws_at(s.as_bytes(), 0), 0, "{:x}", c as u32);
            assert!(!js::is_ws(c));
        }
    }

    #[test]
    fn a_number_is_what_the_reference_s_pattern_takes() {
        let all = |s: &str| nums(Some(s)).collect::<Vec<f64>>();
        // 0.14.0 `parseTransform('matrix(1e1-5.5.5+3,4 7)')` under node is [10, -5.5, 0.5, 3, 4, 7]
        assert_eq!(all("1e1-5.5.5+3,4 7"), [10.0, -5.5, 0.5, 3.0, 4.0, 7.0]);
        assert_eq!(parse_transform("matrix(1e1-5.5.5+3,4 7)"), [10.0, -5.5, 0.5, 3.0, 4.0, 7.0]);
        assert_eq!(all("5. .5 5.e1 1e 1e+ +-2 . - e5"), [5.0, 0.5, 50.0, 1.0, 1.0, -2.0, 5.0]);
        assert_eq!(four(Some("0 0 10 20")), Some([0.0, 0.0, 10.0, 20.0]));
        assert_eq!(four(Some("0 0 10")), None);
        assert_eq!(four(Some("0 0 10 20 30")), None);
    }
}
