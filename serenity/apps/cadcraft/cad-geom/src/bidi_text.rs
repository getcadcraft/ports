//! bidi-text.js (0.17.0): right-to-left and Arabic-script text in drawing text (1.0 ORS.17), the adapter between the drawing's text
//! path and the one bidi engine ([`crate::bidi`]). The stored string of a TEXT or MTEXT never changes; this only says how a laid-out
//! line is drawn:
//!   [`has_rtl`]                          does the string hold Hebrew or Arabic-script characters?
//!   [`line_dirs`]                        None (nothing right-to-left) or the lines that read right to left, by the first strong letter
//!                                        of their paragraph (`paras[i]`: the paragraph a wrapped line came from)
//!   [`bidi_runs`]                        the styled runs of each line split where the direction turns, put in the order to draw
//!   [`plain_visual`], [`run_visual`]     a line / a piece as one string to draw left to right, letters joined (PDF, SHX strokes)
//!   [`has_glyph`]                        a font's glyph test for the shapers

use crate::bidi::{VisualOpts, bidi_levels, joins_across, reorder_by_level, visual_line};
use crate::font::advance_in;
use crate::ix::sl;
use crate::text_layout::{Bidi, Run};
use crate::ucat;

fn rtl_re(c: u32) -> bool {
    matches!(c, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC | 0x200F)
}
/// `hasRtl(s)`
pub fn has_rtl(s: &str) -> bool {
    s.chars().any(|c| rtl_re(u32::from(c)))
}
const ZWJ: char = '\u{200d}';
const OBJ: char = '\u{fffc}';

/// `lineDirs(lines, paras)`
pub fn line_dirs(lines: &[String], paras: Option<&[String]>) -> Option<Vec<bool>> {
    let any = lines.iter().any(|l| has_rtl(l)) || paras.is_some_and(|p| p.iter().any(|x| has_rtl(x)));
    if !any {
        return None;
    }
    let mut memo: std::collections::HashMap<&str, bool> = std::collections::HashMap::new();
    Some(
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let p: &str = paras.and_then(|p| p.get(i)).map_or(l.as_str(), String::as_str);
                *memo.entry(p).or_insert_with(|| crate::bidi::first_strong(p) == Some(true))
            })
            .collect(),
    )
}

/// The first / last letter of a string, marks aside (for joining across a cut): -1 when none.
pub fn edge_cp(s: &str, last: bool) -> i64 {
    let is_mark = |c: char| ucat::is_mn_me(u32::from(c));
    if last {
        s.chars().rev().find(|c| !is_mark(*c)).map_or(-1, |c| i64::from(u32::from(c)))
    } else {
        s.chars().find(|c| !is_mark(*c)).map_or(-1, |c| i64::from(u32::from(c)))
    }
}

fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn from16(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

/// `bidiRuns(runs, dirs, e)`: `e_font` is the text's own font (`e.font`).
pub fn bidi_runs(runs: Vec<Vec<Run>>, dirs: Option<&[bool]>, e_font: Option<&str>) -> Vec<Vec<Run>> {
    let Some(dirs) = dirs else { return runs };
    runs.into_iter()
        .enumerate()
        .map(|(li, line)| {
            let whole: String = line.iter().map(|r| if r.stack.is_some() { OBJ.to_string() } else { r.text.clone() }).collect();
            let dir = dirs.get(li).copied().unwrap_or(false);
            if !dir && !has_rtl(&whole) {
                return line;
            }
            let (levels, _, _) = bidi_levels(&whole, Some(if dir { "rtl" } else { "ltr" }));
            let w16 = u16s(&whole);
            let mut pieces: Vec<Run> = Vec::new();
            let mut off = 0usize;
            for r in &line {
                let t16 = u16s(&r.text);
                let len = if r.stack.is_some() { 1 } else { t16.len() };
                if r.stack.is_some() {
                    let mut q = r.clone();
                    q.level = levels.get(off).copied();
                    pieces.push(q);
                    off += len;
                    continue;
                }
                let font = r.st.as_ref().and_then(|s| s.font.as_deref()).filter(|f| !f.is_empty()).or(e_font.filter(|f| !f.is_empty()));
                let full = {
                    let a = advance_in(font, &r.text, false);
                    if a == 0.0 { 1.0 } else { a }
                };
                let mut a = 0usize;
                while a < len {
                    let mut b = a + 1;
                    while b < len && levels.get(off + b) == levels.get(off + a) {
                        b += 1;
                    }
                    let text = from16(sl(&t16, a, b));
                    let level = levels.get(off + a).copied().unwrap_or(0);
                    let mut p = r.clone();
                    p.text = text.clone();
                    p.level = Some(level);
                    p.w = if a == 0 && b == len { r.w } else { r.w * advance_in(font, &text, false) / full };
                    if level % 2 == 1 {
                        let before = from16(sl(&w16, 0, (off + a).min(w16.len())));
                        let after = from16(sl(&w16, (off + b).min(w16.len()), w16.len()));
                        // the canvas joins letters inside one string only: a zero-width joiner tells it the word goes on in the next piece
                        let pc = if before.is_empty() { -1 } else { edge_cp(&before, true) };
                        let nc = if after.is_empty() { -1 } else { edge_cp(&after, false) };
                        let (tf, tl) = (edge_cp(&text, false), edge_cp(&text, true));
                        let jp = pc >= 0 && tf >= 0 && joins_across(pc as u32, tf as u32);
                        let jn = nc >= 0 && tl >= 0 && joins_across(tl as u32, nc as u32);
                        p.bidi = Some(Bidi { before, after });
                        if jp || jn {
                            p.draw = Some(format!(
                                "{}{}{}",
                                if jp { ZWJ.to_string() } else { String::new() },
                                text,
                                if jn { ZWJ.to_string() } else { String::new() }
                            ));
                        }
                    }
                    pieces.push(p);
                    a = b;
                }
                off += len;
            }
            let mut x = 0.0;
            reorder_by_level(&pieces, |p| p.level.unwrap_or(0))
                .into_iter()
                .map(|mut p| {
                    p.x = x;
                    x += p.w;
                    p
                })
                .collect()
        })
        .collect()
}

/// `plainVisual(line, rtl, has)`: one whole line -> the string to draw left to right (joined, ordered, brackets mirrored). `rtl` None:
/// by the first strong letter.
pub fn plain_visual(line: &str, rtl: Option<bool>, has: Option<&dyn Fn(u32) -> bool>) -> String {
    if rtl.is_none() && !has_rtl(line) {
        return line.to_string();
    }
    let dir = match rtl {
        Some(true) => Some("rtl"),
        Some(false) => Some("ltr"),
        None => None,
    };
    visual_line(line, &VisualOpts { dir, has, ..Default::default() }).text
}

/// `runVisual(run, has)`: one piece of [`bidi_runs`] -> the string to draw left to right.
pub fn run_visual(r: &Run, has: Option<&dyn Fn(u32) -> bool>) -> String {
    match r.level {
        Some(l) if l % 2 == 1 => {
            let (b, a) = r.bidi.as_ref().map_or(("", ""), |x| (x.before.as_str(), x.after.as_str()));
            visual_line(&r.text, &VisualOpts { dir: Some("rtl"), has, before: b, after: a, ..Default::default() }).text
        }
        _ => r.text.clone(),
    }
}

/// `hasGlyph(font)`: a font's glyph test for the shapers, from a font's `glyph(cp) -> glyph id | 0` (None without a font).
pub fn has_glyph<'a>(glyph: Option<&'a dyn Fn(u32) -> u32>) -> Option<Box<dyn Fn(u32) -> bool + 'a>> {
    glyph.map(|g| Box::new(move |cp| g(cp) != 0) as Box<dyn Fn(u32) -> bool + 'a>)
}
