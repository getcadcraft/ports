//! end-cut.js — an end that is not square, in words, for the part and the assembly drawings. No DOM. Millimeters.

use crate::i18n::F;
use crate::js::{num_to_string, round, to_fixed};
use crate::notes::Note;

/// What `endCutNotes` reads of an end: its cut face (`ku`, `kv`) and, for a part that is not a flat bar, the distances from the
/// end of the part to each corner of the cut, as `endX(part, end, u, v)` gives them.
#[derive(Clone, Copy, Debug)]
pub struct EndCut {
    pub ku: f64,
    pub kv: f64,
    /// a saddle cut has its own note and template (shop.js)
    pub saddle: bool,
}
/// The part for `endCutNotes`: the profile's kind, width and depth, the part's length, and the cut at each end (start, end).
pub struct CutPart<'a> {
    pub kind: &'a str,
    pub width: f64,
    pub depth: f64,
    pub length: f64,
    pub cuts: [Option<EndCut>; 2],
    /// `endX(part, end, u, v)`
    pub end_x: &'a dyn Fn(&str, f64, f64) -> f64,
}
fn fmt_len(v: f64) -> String {
    num_to_string(round(v))
}
/// `endCutNotes(part)`: a cut end in words (mitres 0.7.1 71.20, plumb and angled ends): its angles from square, and how far each
/// corner is from the part's end. As notes (key and fills), with the end's name as the note of key `shopdwg.end.<end>` (the
/// fill `end` holds that text: `end_word`).
pub fn end_cut_notes(part: &CutPart, end_word: &dyn Fn(&str) -> String) -> Vec<(Note, Option<Note>)> {
    let deg = |k: f64| to_fixed((k.abs()).atan() * 180.0 / std::f64::consts::PI, 1);
    let (w, h) = (part.width / 2.0, part.depth / 2.0);
    let mut out = Vec::new();
    for (i, end) in ["start", "end"].into_iter().enumerate() {
        let Some(c) = part.cuts[i] else { continue };
        if c.saddle {
            continue;
        }
        let ew = end_word(end);
        if part.kind == "PL" {
            out.push((Note::new("shopdwg.endcut.flat", vec![("end", F::S(ew)), ("angle", F::S(deg(c.ku)))]), None));
            continue;
        }
        let at = |u: f64, v: f64| fmt_len(((part.end_x)(end, u, v) - if end == "start" { 0.0 } else { part.length }).abs());
        let both = c.ku.abs() > 1e-3;
        let head = Note::new("shopdwg.endcut", vec![("end", F::S(ew)), ("web", F::S(deg(c.kv))), ("flange", F::S(deg(c.ku)))]);
        let tail = if both {
            Note::new(
                "shopdwg.endcut.four",
                vec![("tf", F::S(at(-w, h))), ("tb", F::S(at(w, h))), ("bf", F::S(at(-w, -h))), ("bb", F::S(at(w, -h)))],
            )
        } else {
            Note::new("shopdwg.endcut.two", vec![("t", F::S(at(0.0, h))), ("b", F::S(at(0.0, -h)))])
        };
        out.push((head, Some(tail)));
    }
    out
}
