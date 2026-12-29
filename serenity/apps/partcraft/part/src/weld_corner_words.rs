//! weld-corner-words.js (0.17.0): 0.16 MW.1727: the words of a structural member's corners set one by one. The English stands
//! here under the key each string will have in the catalog; a key the catalog holds wins (`cw`).

use crate::i18n::{F, fill, has, t};

/// `WELD_CORNER_EN`: key → text, or (one, other) for a plural.
pub enum Word {
    S(&'static str),
    Plural(&'static str, &'static str),
}

/// `WELD_CORNER_EN`.
pub const WELD_CORNER_EN: [(&str, Word); 34] = [
    ("mw1727.apply", Word::S("Apply to ticked")),
    ("mw1727.applied", Word::Plural("{n} corner set.", "{n} corners set.")),
    ("mw1727.clear", Word::S("Coped clearance (mm)")),
    ("mw1727.clear_value", Word::S("clearance {v}")),
    ("mw1727.corner", Word::S("Corner {n}: members {a} and {b}")),
    (
        "mw1727.err.gap_long",
        Word::S("The weld gap {gap} mm is not shorter than the shorter member at that corner (members {a} and {b}: {len} mm)."),
    ),
    ("mw1727.from_frame", Word::S("frame's setting")),
    ("mw1727.from_own", Word::S("own setting")),
    ("mw1727.gap", Word::S("Weld gap (mm)")),
    ("mw1727.gap_value", Word::S("gap {v}")),
    ("mw1727.gone", Word::S("Member {n}: its sketch line is gone, so it is left out.")),
    ("mw1727.gusset_short", Word::S("The gap is as long as the gusset: make the gusset larger.")),
    ("mw1727.head", Word::S("Corners")),
    ("mw1727.hint", Word::S("Click a member near a corner in the view to tick it. Ctrl or Shift and click adds more.")),
    ("mw1727.lost", Word::S("{names}: no longer a corner")),
    ("mw1727.lost_line", Word::S("{sketch}, line {line}")),
    ("mw1727.many", Word::S("Corner {n}: members {list} (three or more ends: follows the frame and cannot be set)")),
    ("mw1727.member", Word::S("Member {n}")),
    ("mw1727.no_miter", Word::S("A T joint cannot be mitred: choose Butt or Coped.")),
    ("mw1727.remove", Word::S("Remove")),
    ("mw1727.reset", Word::S("Back to the frame's setting")),
    ("mw1727.runs", Word::S("member {n} runs through")),
    (
        "mw1727.slot",
        Word::S("Weld gaps and corners set one by one are not offered for slotted profile: its joints have rules of their own."),
    ),
    ("mw1727.status", Word::S("{corner}")),
    ("mw1727.tee", Word::S("T joint {n}: member {a} on member {b}")),
    ("mw1727.through", Word::S("Runs through")),
    ("mw1727.through_keep", Word::S("As now")),
    ("mw1727.tick_all", Word::S("Tick all")),
    ("mw1727.tick_none", Word::S("Tick none")),
    ("mw1727.type", Word::S("Type")),
    ("mw1727.undo", Word::S("Set corners")),
    ("mw1727.undo_clear", Word::S("Coped clearance")),
    ("mw1727.undo_gap", Word::S("Weld gap")),
    ("mw1727.undo_remove", Word::S("Remove a lost corner")),
];

fn english(key: &str) -> Option<&'static Word> {
    WELD_CORNER_EN.iter().filter(|(k, _)| *k == key).map(|(_, w)| w).next()
}

/// `cw(key, vars)`: the catalog's text if it has the key, else the English here (a plural by `n === 1`), else the key itself.
pub fn cw(key: &str, vars: &[(&str, F)]) -> String {
    if has(key) {
        return t(key, vars);
    }
    match english(key) {
        Some(Word::Plural(one, other)) => {
            let is_one = vars.iter().find(|(k, _)| *k == "n").is_some_and(|(_, v)| matches!(v, F::N(x) if *x == 1.0));
            fill(if is_one { one } else { other }, vars)
        }
        Some(Word::S(s)) => fill(s, vars),
        None => fill(key, vars),
    }
}
