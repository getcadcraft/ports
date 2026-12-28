//! dim-style.js — how a set of part and assembly drawings is dimensioned: a few settings, the same for every sheet. No DOM.
//!
//!   `DimStyle::default()`   { style: auto, group: true, h: 2.2, holes: true, edges: true, heights: true, overall: true }
//!     style    auto    as each row has always done it: a chain, and the positions from the first station under it
//!              chain   a chain; the positions only where a figure has no room in it
//!              running the positions from the first station only (ordinate dimensions), no chain
//!              both    a chain and the positions, everywhere
//!     group    equal spaces in a row of three or more as one figure, "3 @ 75 = 225"
//!     h        the height of the figures, paper mm; the rows stand that much farther apart
//!     holes, edges, heights, overall   which groups are dimensioned
//!   `clean_dims(o)`, `with_dims(o, f)`, `dim_style()`, `row_ord(natural)`, `spread(mm)`, `off_notes(has_holes)`

use crate::js::to_number;
use serde_json::Value;
use std::cell::RefCell;

pub const DIM_STYLES: [&str; 4] = ["auto", "chain", "running", "both"];
pub const DIM_HEIGHTS: [f64; 4] = [2.2, 2.5, 3.0, 3.5];
pub const DIM_GROUPS: [&str; 4] = ["holes", "edges", "heights", "overall"];

#[derive(Clone, Debug, PartialEq)]
pub struct DimStyle {
    pub style: String,
    pub group: bool,
    pub h: f64,
    pub holes: bool,
    pub edges: bool,
    pub heights: bool,
    pub overall: bool,
}
impl Default for DimStyle {
    fn default() -> DimStyle {
        DimStyle { style: "auto".into(), group: true, h: 2.2, holes: true, edges: true, heights: true, overall: true }
    }
}
/// `DIM_DEFAULTS.h`.
pub const DEFAULT_H: f64 = 2.2;

/// `cleanDims(o)`: a whole, valid set (anything else in o is left out).
pub fn clean_dims(o: &Value) -> DimStyle {
    let mut out = DimStyle::default();
    let Some(q) = o.as_object() else { return out };
    if let Some(s) = q.get("style").and_then(Value::as_str) {
        if DIM_STYLES.contains(&s) {
            out.style = s.to_string();
        }
    }
    let h = q.get("h").map_or(f64::NAN, to_number);
    if DIM_HEIGHTS.contains(&h) {
        out.h = h;
    }
    let b = |k: &str| q.get(k).and_then(Value::as_bool);
    if let Some(v) = b("group") {
        out.group = v;
    }
    if let Some(v) = b("holes") {
        out.holes = v;
    }
    if let Some(v) = b("edges") {
        out.edges = v;
    }
    if let Some(v) = b("heights") {
        out.heights = v;
    }
    if let Some(v) = b("overall") {
        out.overall = v;
    }
    out
}
thread_local! {
    static CUR: RefCell<DimStyle> = RefCell::new(DimStyle::default());
}
/// `dimStyle()`: the style in use.
pub fn dim_style() -> DimStyle {
    CUR.with(|c| c.borrow().clone())
}
/// `withDims(o, fn)`: runs fn with o as the set's style, then puts the one before back.
pub fn with_dims<R>(o: &Value, f: impl FnOnce() -> R) -> R {
    let was = CUR.with(|c| c.replace(clean_dims(o)));
    let r = f();
    CUR.with(|c| *c.borrow_mut() = was);
    r
}
/// `rowOrd(natural)`: a row's `ord` (dimrows.js) under the style: `auto` keeps the one the row asks for.
pub fn row_ord(natural: &str) -> String {
    CUR.with(|c| match c.borrow().style.as_str() {
        "auto" => natural.to_string(),
        "chain" => "need".to_string(),
        _ => "always".to_string(),
    })
}
/// `spread(mm)`: a distance on the sheet between dimension lines, for the figure height in use.
pub fn spread(mm: f64) -> f64 {
    mm * CUR.with(|c| c.borrow().h) / DEFAULT_H
}
/// `offNotes(hasHoles)`: i18n keys of the notes a sheet carries for what it leaves undimensioned, so nobody reads a gap as a
/// choice.
pub fn off_notes(has_holes: bool) -> Vec<&'static str> {
    let c = dim_style();
    let mut out = Vec::new();
    if has_holes && !c.holes {
        out.push("dims.off.holes");
    }
    if !c.heights {
        out.push("dims.off.heights");
    }
    if !c.overall {
        out.push("dims.off.overall");
    }
    out
}
