//! rim-corners-words.js (0.17.0): the English words of MW.1668 (the corners of a filleted rim), used until their keys are
//! in the language files: the page's language when it has the key, else the English below.

use crate::i18n::{F, fill, has, t};

pub const RIM_CORNER_WORDS: [(&str, &str); 14] = [
    ("ui.rimcorner.label", "Corners"),
    ("ui.rimcorner.handed", "Fillet of an inside corner"),
    (
        "model.rimcorner.developer",
        "This builder does not round an inside corner where two picked edges meet. Turn it off to build this Fillet.",
    ),
    ("ui.rimcorner.auto", "Mitred"),
    ("ui.rimcorner.swept", "Swept inside"),
    (
        "ui.rimcorner.note",
        "Where two rounded edges meet on a face. Outside corners are always mitred; Swept rounds the inside corners without a crease.",
    ),
    ("xch.swm.note.rim_swept", "{name}: the swept inside corners are SolidWorks' own to make; check them."),
    ("app.rimcorner.undo", "Fillet corners"),
    ("script.ts.err.part_corners", "part.{call}: corners must be 'auto' or 'swept'"),
    ("kernel.mesh.fillet_rim_mitred", "{what}: corners mitred. Outside: {out}. Inside: {inside}."),
    ("kernel.mesh.fillet_rim_swept", "{what}: outside corners mitred: {out}. Inside corners swept: {inside}."),
    (
        "kernel.mesh.rim_swept_square",
        "Swept inside needs both walls square to the rounded face. The walls at edges {a} and {b} lean. Set Corners to Mitred.",
    ),
    (
        "kernel.mesh.rim_swept_same",
        "Swept inside needs the same round on both edges at a corner; edges {a} and {b} differ. Set Corners to Mitred.",
    ),
    (
        "kernel.mesh.round_too_big_rim",
        "Edges {a} and {b}: a {size} mm round on both does not fit, the face between them is only {room} mm wide. The largest radius that works is {max} mm.",
    ),
];

fn english(key: &str) -> Option<&'static str> {
    RIM_CORNER_WORDS.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// `rimWords(key, vars)`: the string in the page's language, else the English above.
pub fn rim_words(key: &str, vars: &[(&str, F)]) -> String {
    if has(key) {
        return t(key, vars);
    }
    match english(key) {
        Some(text) => fill(text, vars),
        None => key.to_string(),
    }
}
