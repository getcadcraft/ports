//! printstage/ps-arrange.js — laying things out on a printer's bed (PS.1). Boxes in millimetres, X and Y.
//!
//! `arrange` is a row packer, biggest first, centred on the bed; what does not fit is `None`, never overlapped.
//! `fit_scale` is the factor that fits an [x, y, z] box on the bed, turned neither way. `check_plate` lists the boxes
//! off the bed and the pairs that overlap.

use crate::js;

#[derive(Clone, Debug, PartialEq)]
pub struct Arranged {
    pub at: Vec<Option<[f64; 2]>>,
    pub placed: usize,
    pub left: usize,
}

/// `arrange(sizes, bed, {gap})`: sizes are [w, d, h]; `bed[2]` may be infinity.
pub fn arrange(sizes: &[[f64; 3]], bed: [f64; 3], gap: f64) -> Arranged {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    // `sizes[b][1] - sizes[a][1] || sizes[b][0] - sizes[a][0]`: a zero or NaN difference falls through
    let sign = |d: f64| {
        if d > 0.0 {
            1
        } else if d < 0.0 {
            -1
        } else {
            0
        }
    };
    // a stable insertion sort (the comparison can be inconsistent on NaN sizes, which `sort_by` may refuse)
    let before = |a: usize, b: usize| {
        let d = sign(sizes[b][1] - sizes[a][1]);
        let d = if d != 0 { d } else { sign(sizes[b][0] - sizes[a][0]) };
        d < 0
    };
    for k in 1..order.len() {
        let mut m = k;
        while m > 0 && before(order[m], order[m - 1]) {
            order.swap(m, m - 1);
            m -= 1;
        }
    }
    let mut at: Vec<Option<[f64; 2]>> = vec![None; sizes.len()];
    struct Row {
        row: Vec<(usize, f64)>,
        y: f64,
        w: f64,
    }
    let mut rows: Vec<Row> = Vec::new();
    let (mut x, mut y, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    let mut row: Vec<(usize, f64)> = Vec::new();
    for &i in &order {
        let [w, d, h] = sizes[i];
        if w > bed[0] || d > bed[1] || h > bed[2] {
            continue;
        }
        if x > 0.0 && x + w > bed[0] {
            rows.push(Row { row: std::mem::take(&mut row), y, w: x - gap });
            y += row_h + gap;
            x = 0.0;
            row_h = 0.0;
        }
        if y + d > bed[1] {
            continue;
        }
        row.push((i, x));
        x += w + gap;
        row_h = js::max(row_h, d);
    }
    if !row.is_empty() {
        rows.push(Row { row, y, w: x - gap });
    }
    let total = if rows.is_empty() { 0.0 } else { y + row_h };
    let off_y = (bed[1] - total) / 2.0;
    let mut placed = 0;
    for r in &rows {
        let off_x = (bed[0] - r.w) / 2.0;
        for &(i, rx) in &r.row {
            at[i] = Some([off_x + rx, off_y + r.y]);
            placed += 1;
        }
    }
    Arranged { at, placed, left: sizes.len() - placed }
}

/// `fitScale(size, bed, {margin})`: 1 when nothing has a positive size.
pub fn fit_scale(size: [f64; 3], bed: [f64; 3], margin: f64) -> f64 {
    let mut f = f64::INFINITY;
    for k in 0..3 {
        if size[k] > 0.0 {
            f = js::min(f, bed[k] * margin / size[k]);
        }
    }
    if f.is_finite() { f } else { 1.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PlateCheck {
    pub off: Vec<usize>,
    pub overlaps: Vec<[usize; 2]>,
}

/// `checkPlate(boxes, bed)`.
pub fn check_plate(boxes: &[Box3], bed: [f64; 3]) -> PlateCheck {
    let e = 0.01;
    let mut out = PlateCheck::default();
    for (i, b) in boxes.iter().enumerate() {
        if b.min[0] < -e || b.min[1] < -e || b.max[0] > bed[0] + e || b.max[1] > bed[1] + e || b.max[2] > bed[2] + e {
            out.off.push(i);
        }
        for (j, o) in boxes.iter().enumerate().skip(i + 1) {
            if b.min[0] < o.max[0] - e && o.min[0] < b.max[0] - e && b.min[1] < o.max[1] - e && o.min[1] < b.max[1] - e {
                out.overlaps.push([i, j]);
            }
        }
    }
    out
}
