//! blockforms.js (CadCraft 0.17.0): the screen's picture as batches (RunList) and blocks drawn by reference (BlockForms,
//! RefPainter). Ported here: the pure helpers that decide, from numbers and from the drawing's tables, how a reference is drawn:
//! [`ok_box`], [`cl`], [`dot_for`], [`lod_level`] and [`draws_dashes`] (with the [`DashStore`] it asks per block, once per store).
//!
//! Not ported (need the canvas): the `RunList` / `BlockForms` / `RefPainter` classes (their batches are `Path2D` and `GeoPath`
//! objects for the card), `makeForm` (it finishes a RunList), `joinParts`.

use std::collections::HashMap;

use cc_cad::doc::Doc;
use cc_cad::entity::Geo;

use crate::linetypes::pattern_of;

pub const PATH_SEGS: usize = 2500;
pub const MIN_SEGS: usize = 192;
pub const REF_DOT_PX: f64 = 1.0;
pub const LOD_HEAVY_SEGS: f64 = 60000.0;
pub const LOD_HEAVY_DOT: f64 = 3.0;
const NC: f64 = 18.0;
const GN: usize = 64;

/// A box as the JS keeps it: x0, y0, x1, y1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box4 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `okBox(b)`: a box with something in it (`x1 >= x0 && y1 >= y0`; NaN fails).
pub fn ok_box(b: &Box4) -> bool {
    b.x1 >= b.x0 && b.y1 >= b.y0
}

/// `cl(v, n)`: the cell of a coordinate in a grid of n cells, clamped (`v | 0` truncates).
pub fn cl(v: f64, n: usize) -> usize {
    if v < 0.0 {
        0
    } else if v >= n as f64 {
        n.saturating_sub(1)
    } else {
        // `v | 0`: a NaN is 0
        if v.is_nan() { 0 } else { v as usize }
    }
}

/// The grid size the cells use (`GN`).
pub fn grid_n() -> usize {
    GN
}

/// How many pixels a reference may shrink to before it is one stroke: `hand` when it is a positive number, the heavy-picture
/// size for a reference of 60000 segments or more, else one pixel.
pub fn dot_for(segs: f64, hand: f64) -> f64 {
    if hand.is_finite() && hand > 0.0 {
        hand
    } else if segs >= LOD_HEAVY_SEGS {
        LOD_HEAVY_DOT
    } else {
        REF_DOT_PX
    }
}

/// The size class of a reference at scale `k` whose smallest size class is `t0`.
pub fn lod_level(t0: f64, k: f64, dot: f64) -> f64 {
    if t0 > 0.0 && k > 0.0 {
        let v = (dot / (k * t0)).log2().floor() + 1.0;
        if v.is_nan() { v } else { v.clamp(0.0, NC - 1.0) }
    } else {
        0.0
    }
}

/// The per-store caches `drawsDashes` keeps (`store.pats`, `layerPat`, `blockPat`).
#[derive(Default)]
pub struct DashStore {
    started: bool,
    pats: HashMap<String, bool>,
    layer_pat: HashMap<String, bool>,
    block_pat: HashMap<String, bool>,
}

fn pat(doc: &Doc, st: &mut DashStore, n: Option<&str>) -> bool {
    let key = n.unwrap_or("\u{0}undefined").to_string();
    if let Some(r) = st.pats.get(&key) {
        return *r;
    }
    let r = pattern_of(doc, n).is_some();
    st.pats.insert(key, r);
    r
}

fn body(doc: &Doc, st: &mut DashStore, name: &str, depth: usize) -> bool {
    if let Some(r) = st.block_pat.get(name) {
        return *r;
    }
    st.block_pat.insert(name.to_string(), false); // a block that holds itself
    let mut r = false;
    if let Some(b) = doc.blocks.get(name) {
        for e in b.entities.iter() {
            let hit = match &e.lt {
                None | Some(None) => st.layer_pat.get(e.layer_str()).copied() == Some(true),
                Some(Some(n)) => pat(doc, st, Some(n)),
            };
            if hit {
                r = true;
                break;
            }
            if let Geo::Insert(i) = &e.geo {
                if depth < 16 && body(doc, st, &i.block, depth + 1) {
                    r = true;
                    break;
                }
            }
        }
    }
    st.block_pat.insert(name.to_string(), r);
    r
}

/// Does a reference draw dashes? `inner_lt` is the reference's own linetype (`info.inner.lt`), `layer` its layer, `name` its block.
pub fn draws_dashes(doc: &Doc, st: &mut DashStore, inner_lt: Option<&str>, layer: &str, name: &str) -> bool {
    if !st.started {
        st.started = true;
        st.layer_pat = doc.layers.values().map(|l| (l.name.clone(), pattern_of(doc, l.linetype.as_deref()).is_some())).collect();
    }
    pat(doc, st, inner_lt) || st.layer_pat.get(layer).copied() == Some(true) || body(doc, st, name, 0)
}
