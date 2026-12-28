//! highlight.js (CadCraft 0.17.0): the person's own look for the hover highlight, selected objects and grips (Settings, Highlight).
//! The stored settings and their limits, what the view draws from them, and the fill of a highlighted hatch. Nothing the DOM or a
//! canvas needs: `fillHatches` (draws on a canvas context) is not ported; its rule (which objects it fills, with which loops) is
//! [`hatch_fill_loops`].
//!
//! colours '' = as the theme, else '#rrggbb': hover, sel, grip, gripHot, gripPick; width 1 to 14 pixels (standard 2); strength
//! 10 to 100 percent (standard 45); soft: a second, wider and fainter stroke.

use serde_json::Value;

use crate::entity::{Entity, Geo, Obj};
use crate::js;

pub const COLOR_KEYS: [&str; 5] = ["hover", "sel", "grip", "gripHot", "gripPick"];
/// A whole number setting's limits and standard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub std: f64,
}
pub const WIDTH: Range = Range { min: 1.0, max: 14.0, std: 2.0 };
pub const STRENGTH: Range = Range { min: 10.0, max: 100.0, std: 45.0 };

/// The settings: a colour per [`COLOR_KEYS`] entry ('' = as the theme), width, strength, soft.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub colors: [String; 5],
    pub width: f64,
    pub strength: f64,
    pub soft: bool,
}

fn is_hex(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(u8::is_ascii_hexdigit)
}
fn whole(v: Option<&Value>, r: Range) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x.fract() == 0.0 && x >= r.min && x <= r.max => x,
        _ => r.std,
    }
}

/// `cleanHighlight(o)`: what was stored (anything at all: it is untrusted) → a complete, safe set of settings.
pub fn clean_highlight(o: Option<&Value>) -> Highlight {
    let s = o.and_then(Value::as_object);
    let colors: [String; 5] = core::array::from_fn(|i| {
        let k = COLOR_KEYS.get(i).copied().unwrap_or("");
        match s.and_then(|s| s.get(k)).and_then(Value::as_str) {
            Some(c) if is_hex(c) => c.to_lowercase(),
            _ => String::new(),
        }
    });
    Highlight {
        colors,
        width: whole(s.and_then(|s| s.get("width")), WIDTH),
        strength: whole(s.and_then(|s| s.get("strength")), STRENGTH),
        soft: s.and_then(|s| s.get("soft")) == Some(&Value::Bool(true)),
    }
}

impl Highlight {
    fn color(&self, k: &str) -> &str {
        COLOR_KEYS.iter().position(|x| *x == k).and_then(|i| self.colors.get(i)).map_or("", String::as_str)
    }
}

/// The view's colours `highlightColors` takes: `select` (the theme's selection colour; may be empty), `action`, `snap`.
#[derive(Clone, Copy, Debug)]
pub struct ViewColors<'a> {
    pub select: &'a str,
    pub action: &'a str,
    pub snap: &'a str,
}

/// The colour each part is drawn in.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub hover: String,
    pub sel: String,
    pub grip: String,
    pub grip_hot: String,
    pub grip_pick: String,
}

/// `highlightColors(H, c)`: the person's colour for each part, else the theme's.
pub fn highlight_colors(h: Option<&Highlight>, c: &ViewColors) -> Colors {
    let own = if c.select.is_empty() { c.action } else { c.select };
    let pick = |k: &str, d: &str| -> String {
        match h.map(|h| h.color(k)).filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None => d.to_string(),
        }
    };
    let grip = pick("grip", own);
    Colors { hover: pick("hover", own), sel: pick("sel", own), grip_hot: pick("gripHot", &grip), grip_pick: pick("gripPick", c.snap), grip }
}

/// `haloChanged(H)`: any of width, strength or soft edge differs from the standard.
pub fn halo_changed(h: Option<&Highlight>) -> bool {
    h.is_some_and(|h| h.width != WIDTH.std || h.strength != STRENGTH.std || h.soft)
}

/// One stroke of a highlight: the colour slot, its line width and its alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub slot: String,
    pub lw: f64,
    pub alpha: f64,
}

/// `haloStrokes(H, slot)`: the strokes of a highlight, widest first.
pub fn halo_strokes(h: Option<&Highlight>, slot: &str) -> Vec<Stroke> {
    let width = h.map_or(WIDTH.std, |h| h.width);
    let alpha = h.map_or(STRENGTH.std, |h| h.strength) / 100.0;
    let core = Stroke { slot: slot.into(), lw: 1.0 + width, alpha };
    if h.is_some_and(|h| h.soft) {
        vec![Stroke { slot: format!("{slot}Soft"), lw: core.lw + js::max(4.0, width), alpha: alpha * 0.35 }, core]
    } else {
        vec![core]
    }
}
/// `selectionStrokes(H)`: the halo under selected objects: none with the standard width, strength and edge.
pub fn selection_strokes(h: Option<&Highlight>) -> Vec<Stroke> {
    if halo_changed(h) { halo_strokes(h, "selHalo") } else { Vec::new() }
}

/// `hoverFill(H)`: how strongly a highlighted hatch is filled under the pointer (0: a view without these settings).
pub fn hover_fill(h: Option<&Highlight>) -> f64 {
    if h.is_some() { 0.25 } else { 0.0 }
}
/// `selectionFill(H)`: the same for selected hatches.
pub fn selection_fill(h: Option<&Highlight>) -> f64 {
    h.map_or(0.0, |h| js::min(0.3, 0.1 * h.strength / STRENGTH.std))
}

/// The loops `fillHatches` fills for one object: those of a hatch that is not a wipeout and has loops (each loop flat `[x, y, …]`).
pub fn hatch_fill_loops(e: &Entity) -> Vec<&[f64]> {
    match &e.geo {
        Geo::Hatch(h) if !js::truthy(e.extra.get("wipe")) => h.loops.iter().map(Vec::as_slice).collect(),
        _ => Vec::new(),
    }
}

/// A grip `{x, y, ...}` the pointer may be over.
#[derive(Clone, Debug, PartialEq)]
pub struct GripAt {
    pub x: f64,
    pub y: f64,
    pub key: String,
}

/// `gripUnder(grips, cursor, toScreen, tol)`: the grip the pointer is over, as a click would take it: the first within `tol` pixels.
pub fn grip_under<'a>(grips: &'a [GripAt], cursor: (f64, f64), to_screen: &dyn Fn(f64, f64) -> (f64, f64), tol: f64) -> Option<&'a GripAt> {
    let at = to_screen(cursor.0, cursor.1);
    grips.iter().find(|g| {
        let s = to_screen(g.x, g.y);
        (s.0 - at.0).abs() <= tol && (s.1 - at.1).abs() <= tol
    })
}

/// A settings object as JSON (what `cleanHighlight` returns).
pub fn highlight_value(h: &Highlight) -> Obj {
    let mut o = Obj::new();
    for (i, k) in COLOR_KEYS.iter().enumerate() {
        o.insert((*k).into(), Value::String(h.colors.get(i).cloned().unwrap_or_default()));
    }
    o.insert("width".into(), crate::entity::num(h.width));
    o.insert("strength".into(), crate::entity::num(h.strength));
    o.insert("soft".into(), Value::Bool(h.soft));
    o
}
