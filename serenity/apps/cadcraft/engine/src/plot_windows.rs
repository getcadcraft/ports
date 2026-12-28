//! plot-windows.js (CadCraft 0.17.0, MW.202): several windows of model space in one PDF, a page for each. The plot dialog and the
//! tests use it.
//!
//! [`frames_on_layer`] (the upright rectangles drawn as closed four-corner polylines on a layer; `turned` = rectangles at an angle,
//! `other` = polylines on the layer that are not rectangles, both left out), [`frames_of_block`] (the extents of each insert of a block
//! in model space), [`frame_sources`] (what the two pickers offer), [`order_windows`] (`rows`: left to right, top to bottom; `picked`: as
//! they are), [`window_sheets`] (one sheet per window, made by `model_sheet` as a single window is, then clipped to the window itself).
//! A window is a [`Bounds`] in model units. (`cleanWindows` is plotstyle.js's.)
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::doc::Doc;
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::pick::{empty_bounds, entity_bounds, valid_bounds};
use cc_io_cad::pagesetup::SheetOptions;
use cc_io_cad::plot::{Sheet, model_sheet_opts};

use crate::compare::locale_compare_numeric;

/// The page limit of a tiled plot (`MAX_PAGES` of plot-tile-grid.js): the most windows.
pub const MAX_WINDOWS: usize = 200;
/// How far past its window a page still prints, mm on paper: so the frame's own line is not cut down the middle.
pub const EDGE_MM: f64 = 0.5;

/// What kind of rectangle a closed polyline is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectKind {
    Upright,
    Turned,
}

/// `rectangleKind(e)`: a closed polyline's corners → upright, turned or None (not a rectangle with straight sides and square corners).
pub fn rectangle_kind(e: &Entity) -> Option<RectKind> {
    let Geo::Poly(p) = &e.geo else { return None };
    if !p.is_closed() || p.pts.len() != 4 || p.pts.iter().any(|v| v.b.is_some_and(|b| b != 0.0 && !b.is_nan())) {
        return None;
    }
    let side: Vec<(f64, f64)> = p
        .pts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let q = p.pts.get((i + 1) % 4).unwrap_or(a);
            (q.x - a.x, q.y - a.y)
        })
        .collect();
    let len: Vec<f64> = side.iter().map(|v| js::hypot(v.0, v.1)).collect();
    let size = len.iter().copied().fold(f64::NEG_INFINITY, js::max);
    let smallest = len.iter().copied().fold(f64::INFINITY, js::min);
    if !(size > 0.0) || smallest <= size * 1e-9 {
        return None;
    }
    for i in 0..4 {
        // square corners: the cosine between neighbouring sides is 0
        let (a, b) = (side.get(i).copied()?, side.get((i + 1) % 4).copied()?);
        let (la, lb) = (len.get(i).copied()?, len.get((i + 1) % 4).copied()?);
        if (a.0 * b.0 + a.1 * b.1).abs() > 1e-6 * la * lb {
            return None;
        }
    }
    let upright = side.iter().zip(&len).all(|(v, l)| js::min(v.0.abs(), v.1.abs()) <= 1e-6 * l);
    Some(if upright { RectKind::Upright } else { RectKind::Turned })
}

/// What `framesOnLayer` finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    pub windows: Vec<Bounds>,
    pub turned: usize,
    pub other: usize,
}

/// `framesOnLayer(doc, layer)`.
pub fn frames_on_layer(doc: &Doc, layer: &str) -> Frames {
    let want = layer.to_uppercase();
    let mut out = Frames { windows: Vec::new(), turned: 0, other: 0 };
    for e in doc.model() {
        let Geo::Poly(p) = &e.geo else { continue };
        if e.layer.as_deref().unwrap_or("").to_uppercase() != want {
            continue;
        }
        match rectangle_kind(e) {
            Some(RectKind::Turned) => out.turned += 1,
            None => out.other += 1,
            Some(RectKind::Upright) => {
                let min = |f: fn(&cc_cad::entity::Vertex) -> f64| p.pts.iter().map(f).fold(f64::INFINITY, js::min);
                let max = |f: fn(&cc_cad::entity::Vertex) -> f64| p.pts.iter().map(f).fold(f64::NEG_INFINITY, js::max);
                out.windows.push(Bounds { min_x: min(|v| v.x), min_y: min(|v| v.y), max_x: max(|v| v.x), max_y: max(|v| v.y) });
            }
        }
    }
    out
}

/// What `framesOfBlock` finds: the windows, and how many inserts had no extent.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockFrames {
    pub windows: Vec<Bounds>,
    pub empty: usize,
}

/// `framesOfBlock(doc, name)`.
pub fn frames_of_block(doc: &Doc, name: &str) -> BlockFrames {
    let want = name.to_uppercase();
    let mut out = BlockFrames { windows: Vec::new(), empty: 0 };
    for e in doc.model() {
        let Geo::Insert(i) = &e.geo else { continue };
        if i.block.to_uppercase() != want {
            continue;
        }
        let b = entity_bounds(e, Some(&doc.blocks));
        let b = if valid_bounds(&b) { b } else { empty_bounds() };
        if valid_bounds(&b) && b.max_x > b.min_x && b.max_y > b.min_y {
            out.windows.push(b);
        } else {
            out.empty += 1;
        }
    }
    out
}

/// `frameSources(doc)`: the layers that hold a polyline, and the blocks inserted (not the anonymous `*` ones), in model space; each
/// sorted as `localeCompare(…, { numeric: true })` does.
pub fn frame_sources(doc: &Doc) -> (Vec<String>, Vec<String>) {
    let (mut layers, mut blocks): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for e in doc.model() {
        match &e.geo {
            Geo::Poly(_) => {
                let l = e.layer.clone().unwrap_or_default();
                if !layers.contains(&l) {
                    layers.push(l);
                }
            }
            Geo::Insert(i) if !i.block.starts_with('*') && !blocks.contains(&i.block) => {
                blocks.push(i.block.clone());
            }
            _ => {}
        }
    }
    layers.sort_by(|a, b| locale_compare_numeric(a, b));
    blocks.sort_by(|a, b| locale_compare_numeric(a, b));
    (layers, blocks)
}

/// How `orderWindows` orders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Rows,
    Picked,
}

fn cmp0(d: f64) -> std::cmp::Ordering {
    d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
}

/// `orderWindows(list, how)`: `Rows` = left to right within a row, top row first (a row: middles within half the smallest height of
/// its first window); `Picked` = as they are.
pub fn order_windows(list: &[Bounds], how: Order) -> Vec<Bounds> {
    let mut all = list.to_vec();
    if how != Order::Rows || all.len() < 2 {
        return all;
    }
    let mid_y = |w: &Bounds| (w.min_y + w.max_y) / 2.0;
    let tol = all.iter().map(|w| w.max_y - w.min_y).fold(f64::INFINITY, js::min) / 2.0;
    all.sort_by(|a, b| {
        let d = mid_y(b) - mid_y(a);
        if d != 0.0 && !d.is_nan() { cmp0(d) } else { cmp0(a.min_x - b.min_x) }
    });
    let mut out: Vec<Bounds> = Vec::new();
    let mut row: Vec<Bounds> = Vec::new();
    let mut head = 0.0;
    let flush = |row: &mut Vec<Bounds>, out: &mut Vec<Bounds>| {
        row.sort_by(|a, b| cmp0(a.min_x - b.min_x));
        out.append(row);
    };
    for w in all {
        if !row.is_empty() && head - mid_y(&w) > tol {
            flush(&mut row, &mut out);
        }
        if row.is_empty() {
            head = mid_y(&w);
        }
        row.push(w);
    }
    flush(&mut row, &mut out);
    out
}

/// `windowSheets(doc, windows, opts)`: one sheet per window, made by `model_sheet` with the dialog's paper, scale (None fits each
/// window), margins and offset, then clipped to the window itself ([`EDGE_MM`] of paper beyond it), so the drawing beside a frame stays
/// off its page.
pub fn window_sheets(doc: &Doc, windows: &[Bounds], opts: &SheetOptions) -> Vec<Sheet> {
    let base = match doc.meta.get("name") {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => "Drawing1".to_string(),
    };
    windows
        .iter()
        .enumerate()
        .map(|(i, area)| {
            let mut sheet = model_sheet_opts(doc, area, opts);
            if let Some(v) = sheet.views.first_mut()
                && let (Some(m), Some(clip)) = (v.m, v.clip.as_ref())
                && let (Some(lb), Some(rt)) = (clip.first().copied(), clip.get(2).copied())
            {
                let (s, tx, ty) = (m[0], m[4], m[5]);
                let x0 = js::max(lb.x, area.min_x * s + tx - EDGE_MM);
                let x1 = js::max(x0, js::min(rt.x, area.max_x * s + tx + EDGE_MM));
                let y0 = js::max(lb.y, area.min_y * s + ty - EDGE_MM);
                let y1 = js::max(y0, js::min(rt.y, area.max_y * s + ty + EDGE_MM));
                v.clip = Some(vec![cc_geom::P2::new(x0, y0), cc_geom::P2::new(x1, y0), cc_geom::P2::new(x1, y1), cc_geom::P2::new(x0, y1)]);
            }
            sheet.name = format!("{base} {}", i.saturating_add(1));
            sheet
        })
        .collect()
}
