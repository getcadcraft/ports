//! freeroom.js — the room left on a sheet, for a view that goes wherever it fits. No DOM. Paper mm.
//!
//!   `free_room(boxes, area, score)` → { x0, y0, x1, y1 } | None
//!     boxes  what is drawn already;  area  the part of the sheet that may be used
//!     score  (width, height) → how good a room that size is (0 = no use): of all the largest empty rectangles, the best

const CELL: f64 = 3.0;

/// A rectangle on the sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

fn lim(v: f64, n: usize) -> usize {
    let top = n as f64 - 1.0;
    let r = crate::js::max(0.0, crate::js::min(top, v));
    if r.is_nan() { 0 } else { r as usize }
}
/// `freeRoom(boxes, area, score)`.
pub fn free_room(boxes: &[Rect], area: &Rect, score: &dyn Fn(f64, f64) -> f64) -> Option<Rect> {
    let nxf = ((area.x1 - area.x0) / CELL).floor();
    let nyf = ((area.y1 - area.y0) / CELL).floor();
    if !(nxf >= 1.0) || !(nyf >= 1.0) {
        return None;
    }
    let (nx, ny) = (nxf as usize, nyf as usize);
    let mut used = vec![false; nx * ny];
    for b in boxes {
        if b.x1 < area.x0 || b.x0 > area.x1 || b.y1 < area.y0 || b.y0 > area.y1 {
            continue;
        }
        let i0 = lim(((b.x0 - area.x0) / CELL).floor(), nx);
        let i1 = lim(((b.x1 - area.x0) / CELL).floor(), nx);
        let j0 = lim(((b.y0 - area.y0) / CELL).floor(), ny);
        let j1 = lim(((b.y1 - area.y0) / CELL).floor(), ny);
        for j in j0..=j1 {
            for i in i0..=i1 {
                used[j * nx + i] = true;
            }
        }
    }
    // row by row, how many empty cells stand under each column; every largest rectangle ends at a column where that number falls
    let mut high = vec![0i64; nx];
    let mut best: Option<Rect> = None;
    let mut top = 0.0;
    for j in 0..ny {
        let mut stack: Vec<(usize, i64)> = Vec::new(); // columns whose room is still open, lowest first: [from, height]
        for i in 0..=nx {
            let h = if i < nx {
                high[i] = if used[j * nx + i] { 0 } else { high[i] + 1 };
                high[i]
            } else {
                -1
            };
            let mut from = i;
            while stack.last().is_some_and(|s| s.1 > h) {
                let Some((a, q)) = stack.pop() else { break };
                let s = if q > 0 { score((i - a) as f64 * CELL, q as f64 * CELL) } else { 0.0 };
                if s > top {
                    top = s;
                    best = Some(Rect {
                        x0: area.x0 + a as f64 * CELL,
                        y0: area.y0 + ((j as i64 + 1 - q) as f64) * CELL,
                        x1: area.x0 + i as f64 * CELL,
                        y1: area.y0 + (j + 1) as f64 * CELL,
                    });
                }
                from = a;
            }
            if stack.last().is_none_or(|s| s.1 < h) {
                stack.push((from, h));
            }
        }
    }
    best
}
