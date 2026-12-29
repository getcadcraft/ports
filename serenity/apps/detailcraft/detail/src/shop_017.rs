//! The helpers of shop.js of 0.17.0 that make words and read the marks and draw nothing: a saddle cut's figure, a bent plate's notes, the assemblies a part
//! goes to, those in the title block's cell, a rolled part's notes. (`shop.rs` draws as 0.16 did: its sheet builder has no dimension tracker, side title
//! block, saddle unroll or bent and rolled plates, so `drawPart` and `saddleSheets` are not in Rust.)

use crate::i18n::{F, t};
use crate::js::num_to_string;
use crate::marks::{Marks, PartRow};
use crate::pdf::text_width;
use crate::sheet_units::{ftin, len_text, tenth_text};
use std::cmp::Ordering;

fn tenth(v: f64) -> String {
    num_to_string(crate::js::round(v * 10.0) / 10.0)
}
/// `sadSize(v)`: a saddle cut's size: a tenth of a millimeter, or in feet and inches.
pub fn sad_size(v: f64) -> String {
    if ftin() { len_text(v) } else { tenth(v) }
}

/// One bend of a bent plate as `bendNotes` reads it: where (along the plate, mm), the angle (degrees, up positive) and the inside radius.
#[derive(Clone, Copy, Debug)]
pub struct BendNote {
    pub at: f64,
    pub angle: f64,
    pub r: f64,
}
/// `bendNotes(list)`: a bent plate's bends: where, which way and how far, and the inside radius; seen as drawn, from the face shown.
pub fn bend_notes(list: &[BendNote]) -> Vec<String> {
    list.iter()
        .enumerate()
        .map(|(i, q)| {
            t(
                "shopdwg.bend",
                &[
                    ("n", F::N((i + 1) as f64)),
                    ("at", F::S(len_text(q.at))),
                    ("way", F::S(t(if q.angle > 0.0 { "shopdwg.bend.up" } else { "shopdwg.bend.down" }, &[]))),
                    ("angle", F::S(tenth(q.angle.abs()))),
                    ("r", F::S(tenth_text(q.r))),
                ],
            )
        })
        .collect()
}

/// What `asmsOf` gives: the assemblies the pieces of a part go to.
#[derive(Clone, Debug, PartialEq)]
pub enum Asms {
    /// the mark when they all go to one (or `''` when none has a mark)
    One(String),
    /// `[[mark, how many of the pieces]]`, more than one assembly
    Many(Vec<(String, usize)>),
}
/// `localeCompare(b, 'en', { numeric: true })` of marks (letters and digits): runs of digits by value, letters without regard to case first.
pub fn numeric_cmp(a: &str, b: &str) -> Ordering {
    fn runs(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((k, r)) if *k == d => r.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (x, y) = (runs(a), runs(b));
    for (p, q) in x.iter().zip(&y) {
        let o = match (p.0, q.0) {
            (true, true) => {
                let (n, m) = (p.1.trim_start_matches('0'), q.1.trim_start_matches('0'));
                n.len().cmp(&m.len()).then_with(|| n.cmp(m))
            }
            (false, false) => p.1.to_lowercase().cmp(&q.1.to_lowercase()),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len()).then_with(|| {
        // the same but for case: the lowercase letter first
        b.chars().cmp(a.chars())
    })
}
/// `asmsOf(marks, row)`: the assemblies the pieces of a part go to (row: marks.parts').
pub fn asms_of(marks: &Marks, row: &PartRow) -> Asms {
    let mut n: Vec<(String, usize)> = Vec::new();
    for id in &row.ids {
        let m = marks.asm_of(id).and_then(|a| marks.asm_mark(a)).unwrap_or("");
        if m.is_empty() {
            continue;
        }
        match n.iter_mut().find(|(k, _)| k == m) {
            Some(e) => e.1 += 1,
            None => n.push((m.to_string(), 1)),
        }
    }
    if n.len() > 1 {
        n.sort_by(|a, b| numeric_cmp(&a.0, &b.0));
        Asms::Many(n)
    } else {
        Asms::One(n.into_iter().next().map(|e| e.0).unwrap_or_default())
    }
}
/// `asmText(asm, room, h)`: those in words, "B1 ×6, B2 ×2": as many as fit in the title block's cell (mm, at its text height), and how many more there are.
pub fn asm_text(asm: &Asms, room: f64, h: f64) -> String {
    let list = match asm {
        Asms::One(s) => return s.clone(),
        Asms::Many(l) => l,
    };
    let say = |k: usize| {
        let head = list.iter().take(k).map(|(m, n)| format!("{m} ×{n}")).collect::<Vec<_>>().join(", ");
        if k < list.len() { format!("{head} {}", t("sheet.field.more", &[("n", F::N((list.len() - k) as f64))])) } else { head }
    };
    let mut k = list.len();
    while k > 1 && text_width(&say(k), h, true) > room {
        k -= 1;
    }
    say(k)
}

/// What `rollNotes` reads of a rolled part's shop figures (curve.js `rollData`).
#[derive(Clone, Copy, Debug)]
pub struct RollNote<'a> {
    pub r: f64,
    pub axis: &'a str,
    /// which side of the elevation is the outside of the bend
    pub side: f64,
    pub chord: f64,
    pub rise: f64,
    pub dev: f64,
}
/// `rollNotes(r, room)`: what the shop needs to roll a part: the radius and the axis, which side of the elevation is the outside of the bend, then the
/// chord and rise it is checked by; lines no wider than `room`, clear of the title block.
pub fn roll_notes(r: &RollNote, room: f64) -> Vec<String> {
    let notes = [
        t("shopdwg.roll", &[("r", F::S(len_text(r.r))), ("axis", F::S(t(&format!("shopdwg.roll.{}", r.axis), &[])))]),
        t(&format!("shopdwg.roll.{}{}", r.axis, if r.side < 0.0 { ".minus" } else { ".plus" }), &[]),
        t("shopdwg.roll.check", &[("chord", F::S(len_text(r.chord))), ("rise", F::S(len_text(r.rise))), ("dev", F::S(len_text(r.dev)))]),
    ];
    let mut out: Vec<String> = Vec::new();
    for s in &notes {
        let mut lines: Vec<String> = Vec::new();
        for word in s.split(' ') {
            let longer = match lines.last() {
                None => word.to_string(),
                Some(l) => format!("{l} {word}"),
            };
            if !lines.is_empty() && text_width(&longer, 2.5, true) > room {
                lines.push(word.to_string());
            } else if let Some(l) = lines.last_mut() {
                *l = longer;
            } else {
                lines.push(longer);
            }
        }
        out.extend(lines);
    }
    out
}
