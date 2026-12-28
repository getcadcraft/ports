//! corner-meet-words.js (0.17.0): the English words of MW.1623 (the chamfer corner choice), used until their keys are in the
//! language files: the page's language when it has the key, else the English below.

use crate::i18n::{F, fill, has, t};

/// `CORNER_MEET_WORDS`: key and English text.
pub const CORNER_MEET_WORDS: [(&str, &str); 9] = [
    ("ui.cornercut.label", "Corner"),
    ("ui.cornercut.miter", "Mitred"),
    ("ui.cornercut.flat", "Flat"),
    ("app.cornercut.undo", "Corner shape"),
    ("script.ts.err.part_corner", "part.{call}: corner must be 'flat' or 'mitred'"),
    (
        "xch.swm.note.chamfer_corner_cut",
        "{name}: the Mitred or Flat choice where chamfered edges meet is SolidWorks' own; check the corner.",
    ),
    ("model.cornercut.curved", "A flat corner needs straight edges between flat faces. The corner at {at} has a curved one."),
    (
        "model.cornercut.mixed",
        "A flat corner is not made where inside and outside edges meet: the corner at {at}. Nothing of this chamfer was built.",
    ),
    ("model.cornercut.room", "The flat face at the corner at {at} does not fit on its edges. Use a smaller distance."),
];

/// `cornerWords(key, vars)`: the string in the page's language, else the English above.
pub fn corner_words(key: &str, vars: &[(&str, F)]) -> String {
    if has(key) {
        return t(key, vars);
    }
    match CORNER_MEET_WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, text)) => fill(text, vars),
        None => key.to_string(),
    }
}
