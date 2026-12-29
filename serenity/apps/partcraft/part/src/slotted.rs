//! slotted.js (0.17.0) — the generic slotted aluminium profile family for frames (0.14 MW.453; no words).
//!
//! Our own nominal outline, drawn from outside size, slot opening, centre bore and corner radius: a rounded rectangle with a
//! T-shaped slot (neck, wider chamber, tapered floor) in every face — one slot per `series` of face length — and a round bore in
//! the middle of every square cell. `slot_size_text`, `slot_hardware`, `slot_centres`, `slot_outline`, `slot_area`, `find_slot`,
//! `is_slot`, the `SLOT_SIZES` table.

use crate::js::{cos, max, sin};
use std::f64::consts::PI;
use std::sync::OnceLock;

pub const SLOT_FAMILY: &str = "SLOT";

/// A row of the table: `{ name, family: 'SLOT', w, h, series, slot, bore, r }` (name 'SL30X30'; w <= h; mm).
#[derive(Clone, Debug, PartialEq)]
pub struct SlotRow {
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub series: f64,
    pub slot: f64,
    pub bore: f64,
    pub r: f64,
}

/// The screw and the clearance hole of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotHardware {
    pub screw: &'static str,
    pub hole: f64,
}

struct Series {
    bore: f64,
    screw: &'static str,
    hole: f64,
    r: f64,
}
fn series_of(s: f64) -> Option<Series> {
    // SERIES = { 20, 30, 40, 45 }
    if s == 20.0 {
        Some(Series { bore: 4.2, screw: "M4", hole: 4.5, r: 1.0 })
    } else if s == 30.0 {
        Some(Series { bore: 6.8, screw: "M6", hole: 6.6, r: 1.5 })
    } else if s == 40.0 {
        Some(Series { bore: 8.5, screw: "M8", hole: 9.0, r: 2.0 })
    } else if s == 45.0 {
        Some(Series { bore: 8.5, screw: "M8", hole: 9.0, r: 2.0 })
    } else {
        None
    }
}

const SIZES: [(f64, f64, f64); 8] = [
    (20.0, 20.0, 5.0),
    (20.0, 40.0, 5.0),
    (30.0, 30.0, 8.0),
    (30.0, 60.0, 8.0),
    (40.0, 40.0, 8.0),
    (40.0, 80.0, 8.0),
    (45.0, 45.0, 10.0),
    (45.0, 90.0, 10.0),
];

/// `SLOT_SIZES`.
pub fn slot_sizes() -> &'static [SlotRow] {
    static T: OnceLock<Vec<SlotRow>> = OnceLock::new();
    T.get_or_init(|| {
        SIZES
            .iter()
            .filter_map(|&(w, h, slot)| {
                let s = series_of(w)?;
                Some(SlotRow {
                    name: format!("SL{}X{}", crate::js::num_str(w), crate::js::num_str(h)),
                    w,
                    h,
                    series: w,
                    slot,
                    bore: s.bore,
                    r: s.r,
                })
            })
            .collect()
    })
}
/// `findSlot(name)`.
pub fn find_slot(name: &str) -> Option<&'static SlotRow> {
    slot_sizes().iter().find(|r| r.name == name)
}
/// `isSlot(name)`.
pub fn is_slot(name: &str) -> bool {
    find_slot(name).is_some()
}
/// `slotSizeText(row)`: "30x60".
pub fn slot_size_text(row: &SlotRow) -> String {
    format!("{}x{}", crate::js::num_str(row.w), crate::js::num_str(row.h))
}
/// `slotHardware(row)`.
pub fn slot_hardware(row: &SlotRow) -> Option<SlotHardware> {
    series_of(row.series).map(|s| SlotHardware { screw: s.screw, hole: s.hole })
}

/// The slot cell along a face of length L: k = round(L / series) slots, centred in k equal parts. → centres from the face's middle.
fn centres(l: f64, series: f64) -> Vec<f64> {
    let k = max(1.0, crate::js::round(l / series));
    let n = if k.is_finite() && k < 1e6 { k as usize } else { 1 };
    (0..n).map(|i| -l / 2.0 + ((i as f64 + 0.5) * l) / k).collect()
}

/// `slotCentres(row)` → `{ '+u': [v…], '-u': [v…], '+v': [u…], '-v': [u…] }` as `[(key, centres)]` in that order.
pub fn slot_centres(row: &SlotRow) -> [(&'static str, Vec<f64>); 4] {
    let cu = centres(row.w, row.series);
    let cv = centres(row.h, row.series);
    [("+u", cv.clone()), ("-u", cv), ("+v", cu.clone()), ("-v", cu)]
}

/// One slot as [x along the face, y into the part] points, at centre c (neck, chamber, tapered floor).
fn slot_pts(c: f64, row: &SlotRow) -> [[f64; 2]; 7] {
    let (s, o) = (row.series, row.slot);
    let nd = 0.1 * s;
    let cw = o + 0.2 * s;
    let cd = 0.2 * s;
    let fw = cw - 0.2 * s;
    [
        [c - o / 2.0, nd],
        [c - cw / 2.0, nd],
        [c - fw / 2.0, nd + cd],
        [c + fw / 2.0, nd + cd],
        [c + cw / 2.0, nd],
        [c + o / 2.0, nd],
        [c + o / 2.0, 0.0],
    ]
}

/// `slotOutline(row, seg, solid)` → loops `[u, v]` (outer counter-clockwise first, then the bores clockwise); solid: the plain
/// rounded rectangle without slots and bores.
pub fn slot_outline(row: &SlotRow, seg: f64, solid: bool) -> Vec<Vec<[f64; 2]>> {
    let (w, h, r) = (row.w, row.h, row.r);
    // sides in CCW order from the bottom-left corner's end: direction, start point, length
    let sides: [([f64; 2], [f64; 2], f64); 4] = [
        ([1.0, 0.0], [-w / 2.0 + r, -h / 2.0], w),
        ([0.0, 1.0], [w / 2.0, -h / 2.0 + r], h),
        ([-1.0, 0.0], [w / 2.0 - r, h / 2.0], w),
        ([0.0, -1.0], [-w / 2.0, h / 2.0 - r], h),
    ];
    let n_arc = max(2.0, seg);
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut per: Vec<Vec<[f64; 2]>> = Vec::new();
    for (d, start, l) in sides {
        let nrm = [-d[1], d[0]];
        let origin = [start[0] - d[0] * r, start[1] - d[1] * r];
        let at = |x: f64, y: f64| [origin[0] + d[0] * x + nrm[0] * y, origin[1] + d[1] * x + nrm[1] * y];
        let mut pts = vec![at(r, 0.0)];
        if !solid {
            for c in centres(l, row.series) {
                for [x, y] in slot_pts(c + l / 2.0, row) {
                    pts.push(at(x, y));
                }
            }
        }
        pts.push(at(l - r, 0.0));
        per.push(pts);
    }
    for (i, pts) in per.iter().enumerate() {
        out.extend(pts.iter().copied());
        let d = sides.get(i).map(|s| s.0).unwrap_or([1.0, 0.0]);
        let nrm = [-d[1], d[0]];
        let end = pts.last().copied().unwrap_or([0.0, 0.0]);
        let c = [end[0] + nrm[0] * r, end[1] + nrm[1] * r];
        let a0 = crate::js::atan2(-nrm[1], -nrm[0]); // from the centre to the side's end
        let mut k = 1.0;
        while k < n_arc {
            let a = a0 + (k / n_arc) * (PI / 2.0);
            out.push([c[0] + r * cos(a), c[1] + r * sin(a)]);
            k += 1.0;
        }
    }
    let mut loops = vec![out];
    if !solid {
        let nb = max(16.0, seg * 4.0);
        let br = row.bore / 2.0;
        let along = max(w, h);
        let k = max(1.0, crate::js::round(along / row.series));
        let kn = if k.is_finite() && k < 1e6 { k as usize } else { 1 };
        let nbn = if nb.is_finite() && nb < 1e6 { nb.ceil() as usize } else { 16 };
        for i in 0..kn {
            let c = -along / 2.0 + ((i as f64 + 0.5) * along) / k;
            let (cx, cy) = if w <= h { (0.0, c) } else { (c, 0.0) };
            loops.push(
                (0..nbn)
                    .map(|j| {
                        let a = -(j as f64 / nb) * 2.0 * PI;
                        [cx + br * cos(a), cy + br * sin(a)]
                    })
                    .collect(),
            );
        }
    }
    loops
}

fn shoelace(l: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..l.len() {
        let [x0, y0] = l[i];
        let [x1, y1] = l[(i + 1) % l.len()];
        s += x0 * y1 - x1 * y0;
    }
    s / 2.0
}
/// `slotArea(row, seg, solid)`: the exact area of the faceted outline.
pub fn slot_area(row: &SlotRow, seg: f64, solid: bool) -> f64 {
    let loops = slot_outline(row, seg, solid);
    let first = loops.first().map(|l| shoelace(l).abs()).unwrap_or(0.0);
    first - loops.iter().skip(1).fold(0.0, |s, l| s + shoelace(l).abs())
}
