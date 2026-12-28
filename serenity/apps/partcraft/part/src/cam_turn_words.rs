//! cam-turn-words.js (0.17.0): the words of the lathe's Groove finish. The English stands here until the keys are in the language
//! catalog; [`tw`] takes the catalog's string as soon as it has one. The keys are listed in the report for the catalog.

use crate::i18n::{F, fill, has, t};

/// `TURN_WORDS`: key and English text, in table order.
pub const TURN_WORDS: [(&str, &str); 10] = [
    ("mfg.op.turngroovefinish", "Turn: groove finish"),
    ("mfg.tb.turngroovefinish", "Groove finish"),
    (
        "mfg.tb.turngroovefinish.title",
        "Turning: one pass down each wall of a groove and along its floor with the grooving blade, corner radius counted",
    ),
    ("mfg.param.overlap", "Overlap on the floor (mm)"),
    ("mfg.param.groove_min_depth", "Skip grooves shallower than (mm)"),
    ("mfg.groovefin.narrow", "The groove at Z {z} is {width} mm wide and the {blade} mm blade cannot get into it. It is not cut."),
    ("mfg.groovefin.deep", "The groove at Z {z} needs the blade {depth} mm deep and it reaches {reach} mm. It is not cut."),
    (
        "mfg.groovefin.undercut",
        "The groove at Z {z} has an undercut wall that the blade cannot follow. What is under the overhang is left.",
    ),
    ("mfg.groovefin.none", "There is no groove here for this operation to finish."),
    ("mfg.groovefin.confirm", "Designer is responsible for confirming values."),
];

/// `tw(key, vars)`: the catalog's text when it has the key (or the key is not one of ours), else the English above.
pub fn tw(key: &str, vars: &[(&str, F)]) -> String {
    match TURN_WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, text)) if !has(key) => fill(text, vars),
        _ => t(key, vars),
    }
}
