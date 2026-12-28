//! geom.js, 0.17.0: the paragraph side of formatted text layout: tab stops, indents, paragraph alignment, tracking, and the wrap
//! constants. They stand on the segment list a text with inline format codes parses to (`rich.segs`, mtext.js): each segment is a
//! piece of the plain text with its style `st`. Positions are UTF-16 code units, as in the JS.
//!
//! The rest of `textLayout` (rich runs, rich measuring, line cells and ends, wrapping, and the fonts' metric and stroke-face hooks)
//! is not ported: it stands on mtext.js's parser, font.js's face metrics and bidi-text.js, none of which is in the Rust tree.

use cc_cad::js;

/// The paragraph codes of a segment's style the layout reads: `\px` (sizes in text heights), `\pt` tab stops, `\pi` first-line indent,
/// `\pl` left indent, `\pxq` alignment, `\T` tracking.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParaStyle {
    pub px: bool,
    pub pt: Option<Vec<f64>>,
    pub pi: f64,
    pub pl: f64,
    /// `left` / `center` / `right` or empty for none
    pub pq: String,
    pub tr: f64,
}

/// One segment of a formatted text: a piece of the plain text and its style (None: no style).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seg {
    pub text: String,
    pub st: Option<ParaStyle>,
}

/// A stacked fraction is set at this fraction of the text height.
pub const STACK_SCALE: f64 = 0.7;
/// A line wraps when it is longer than the width by more than this many text heights.
pub const WRAP_ROOM_H: f64 = 0.12;
/// Helvetica's capital height over Arial's: the built-in face is counted in Arial's size when wrapping.
pub const ARIAL_FIT: f64 = 0.718 / 0.7163;
/// Font size for a text height: CAD text height is the capital height (Helvetica's is 0.718 em).
pub const FONT_EM: f64 = 1.0 / 0.718;

/// `fontEm(font)`: the font size for a text height in a face whose capitals are `cap` of its size (font.js capOf).
pub fn font_em(cap: f64) -> f64 {
    1.0 / cap
}

/// `paraUnit(st, h)`: a paragraph's indents and tab stops are in drawing units, or in text heights once a \px code said so.
pub fn para_unit(st: Option<&ParaStyle>, h: f64) -> f64 {
    if st.is_some_and(|s| s.px) { h } else { 1.0 }
}

/// `tabStop(x, h, st)`: a tab moves the next run to the paragraph's next own stop (\pt3,6), and past the last of them to the next
/// multiple of 4 x the text's own height.
pub fn tab_stop(x: f64, h: f64, st: Option<&ParaStyle>) -> f64 {
    if let Some(pt) = st.and_then(|s| s.pt.as_ref()) {
        let k = para_unit(st, h);
        for t in pt {
            if t * k > x + 1e-9 {
                return t * k;
            }
        }
    }
    let step = 4.0 * h;
    if step > 0.0 { ((x / step + 1e-9).floor() + 1.0) * step } else { x }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// `plain character -> the segment it belongs to`
fn own_of(segs: &[Seg]) -> Vec<usize> {
    let mut own = Vec::new();
    for (gi, g) in segs.iter().enumerate() {
        own.extend(core::iter::repeat_n(gi, g.text.encode_utf16().count()));
    }
    own
}

fn is_js_space(c: u16) -> bool {
    matches!(c, 9..=13 | 32 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

fn para_start(s: &[u16], i: usize) -> usize {
    if i == 0 {
        return 0;
    }
    s.get(..i).and_then(|h| h.iter().rposition(|c| *c == 10)).map_or(0, |p| p + 1)
}

/// `indentAt(s, own, rich, i, h)`: where a line that starts at plain index i begins: its paragraph's left indent, plus the first-line
/// indent on a paragraph's first line (\pi, \pl).
pub fn indent_at(s: &str, segs: &[Seg], i: usize, h: f64) -> f64 {
    indent_at16(&utf16(s), &own_of(segs), segs, i, h)
}

fn indent_at16(s: &[u16], own: &[usize], segs: &[Seg], i: usize, h: f64) -> f64 {
    let p0 = para_start(s, i);
    let st = own.get(p0).and_then(|g| segs.get(*g)).and_then(|g| g.st.as_ref());
    let Some(st) = st else { return 0.0 };
    if !tn(st.pi) && !tn(st.pl) {
        return 0.0;
    }
    let blank = s.get(p0..i.min(s.len())).is_none_or(|t| t.iter().all(|c| is_js_space(*c)));
    let first = i == p0 || blank;
    js::max(0.0, (if tn(st.pl) { st.pl } else { 0.0 }) + if first && tn(st.pi) { st.pi } else { 0.0 }) * para_unit(Some(st), h)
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

/// `paraAligns(lines, e, rich)`: each line's paragraph alignment ('left' | 'center' | 'right' | None = by the attachment point), or
/// None when no paragraph of the text sets one (\pxq...). `s` is the text's plain string.
pub fn para_aligns(lines: &[String], s: &str, segs: &[Seg]) -> Option<Vec<Option<String>>> {
    if !segs.iter().any(|g| g.st.as_ref().is_some_and(|st| !st.pq.is_empty())) {
        return None;
    }
    let own = own_of(segs);
    let s16 = utf16(s);
    let mut pos = 0usize;
    Some(
        lines
            .iter()
            .map(|line| {
                let l16 = utf16(line);
                let i0 = if l16.is_empty() { pos } else { pos.max(find16(&s16, &l16, pos).unwrap_or(0)) };
                if !l16.is_empty() {
                    pos = i0 + l16.len();
                }
                let p0 = para_start(&s16, i0);
                own.get(p0).and_then(|g| segs.get(*g)).and_then(|g| g.st.as_ref()).map(|st| st.pq.clone()).filter(|q| !q.is_empty())
            })
            .collect(),
    )
}

/// `lineLeft(lay, i, e, W)`: where line i of a laid-out text starts, in the text's own frame: by its alignment (`ha`), moved by its
/// paragraph's own (`dx`, the layout's per-line shifts, if it has them).
pub fn line_left(ha: &str, width: f64, dx: Option<&[f64]>, i: usize) -> f64 {
    let own = match ha {
        "center" => -width / 2.0,
        "right" => -width,
        _ => 0.0,
    };
    own + dx.map_or(0.0, |d| d.get(i).copied().filter(|v| tn(*v)).unwrap_or(0.0))
}

/// `shxTrack(st)`: tracking in a stroke font, which has no average width of its own: every letter's advance times T.
pub fn shx_track(st: Option<&ParaStyle>) -> f64 {
    match st {
        Some(s) if s.tr > 0.0 => s.tr,
        _ => 1.0,
    }
}

/// `trackOf(st, font)`: how much further on every letter of a run is set, in 1/1000 em (`avg_char`: the face's average letter width,
/// font.js avgCharOf); 0 without the code.
pub fn track_of(st: Option<&ParaStyle>, avg_char: f64) -> f64 {
    match st {
        Some(s) if s.tr > 0.0 && s.tr != 1.0 => (s.tr - 1.0) * avg_char,
        _ => 0.0,
    }
}

fn tn(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
