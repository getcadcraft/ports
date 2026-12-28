//! nest-sheet.js — FX.1358: plate blanks laid out on sheets. Millimeters.
//!
//!   `nest_sheets(plates, sheet, kerf, trim)` -> { sheets: [{ thickness, material, w, h, items, used }], too_big: [mark], pieces }
//!     plates  [{ mark, thickness, material, w, h, count }]   w x h = the blank the plate fits in (a shaped plate is nested by its blank)
//!     items   [{ mark, x, y, w, h, turned }]   x, y = the blank's corner from the sheet's lower left corner
//! Each thickness and material is laid out on its own, largest blanks first, each into the free rectangle that leaves the shortest side
//! over (turned a quarter when that fits better). The kerf is kept between blanks and `trim` along every edge.

use crate::js::{locale_compare, max, min, upper};

/// A plate to lay out.
#[derive(Clone, Debug)]
pub struct SheetPlate {
    pub mark: String,
    pub thickness: f64,
    pub material: String,
    pub w: f64,
    pub h: f64,
    pub count: f64,
}
/// One blank on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub mark: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub turned: bool,
}
/// A sheet and what is cut from it.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub thickness: f64,
    pub material: String,
    pub w: f64,
    pub h: f64,
    pub items: Vec<Placed>,
    pub used: f64,
}
/// What `nestSheets` returns.
#[derive(Clone, Debug)]
pub struct Sheets {
    pub sheets: Vec<Sheet>,
    pub too_big: Vec<String>,
    pub pieces: f64,
}
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
struct Fit {
    x: f64,
    y: f64,
    turned: bool,
    short: f64,
    long: f64,
}
/// The free rectangle and turn that leave the least over along their shorter side.
fn best_fit(free: &[Rect], w0: f64, h0: f64, kerf: f64) -> Option<Fit> {
    let mut best: Option<Fit> = None;
    for f in free {
        for turned in [false, true] {
            let w = (if turned { h0 } else { w0 }) + kerf;
            let h = (if turned { w0 } else { h0 }) + kerf;
            if w > f.w + 1e-6 || h > f.h + 1e-6 {
                continue;
            }
            let short = min(f.w - w, f.h - h);
            let long = max(f.w - w, f.h - h);
            if best.as_ref().is_none_or(|b| short < b.short - 1e-6 || (short < b.short + 1e-6 && long < b.long - 1e-6)) {
                best = Some(Fit { x: f.x, y: f.y, turned, short, long });
            }
        }
    }
    best
}
/// The free rectangles left after `used` is taken out of them (maximal rectangles: they may overlap each other).
fn split(free: &[Rect], used: Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for f in free {
        if used.x >= f.x + f.w || used.x + used.w <= f.x || used.y >= f.y + f.h || used.y + used.h <= f.y {
            out.push(*f);
            continue;
        }
        if used.x > f.x {
            out.push(Rect { x: f.x, y: f.y, w: used.x - f.x, h: f.h });
        }
        if used.x + used.w < f.x + f.w {
            out.push(Rect { x: used.x + used.w, y: f.y, w: f.x + f.w - used.x - used.w, h: f.h });
        }
        if used.y > f.y {
            out.push(Rect { x: f.x, y: f.y, w: f.w, h: used.y - f.y });
        }
        if used.y + used.h < f.y + f.h {
            out.push(Rect { x: f.x, y: used.y + used.h, w: f.w, h: f.y + f.h - used.y - used.h });
        }
    }
    let inside = |a: &Rect, b: &Rect| a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;
    out.iter()
        .enumerate()
        .filter(|(i, a)| !out.iter().enumerate().any(|(j, b)| *i != j && inside(a, b) && (!inside(b, a) || j < *i)))
        .map(|(_, a)| *a)
        .collect()
}
struct Group {
    thickness: f64,
    material: String,
    items: Vec<(String, f64, f64)>,
}
/// `nestSheets(plates, { sheet, kerf, trim })` (the JS defaults: sheet 3000 x 1500, kerf 3, trim 0).
pub fn nest_sheets(plates: &[SheetPlate], sheet: [f64; 2], kerf: f64, trim: f64) -> Sheets {
    let [sw, sh] = sheet;
    let aw = sw - 2.0 * trim + kerf;
    let ah = sh - 2.0 * trim + kerf;
    let mut groups: Vec<(String, Group)> = Vec::new();
    let mut too_big: Vec<String> = Vec::new();
    let mut pieces = 0.0;
    for p in plates {
        if !(p.w > 0.0 && p.h > 0.0 && p.count > 0.0) {
            continue;
        }
        let (w, h) = (p.w + kerf, p.h + kerf);
        if !((w <= aw && h <= ah) || (h <= aw && w <= ah)) {
            too_big.push(p.mark.clone());
            continue;
        }
        let key = format!("{}|{}", crate::js::num_to_string(p.thickness), upper(&p.material));
        let gi = match groups.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                groups.push((key, Group { thickness: p.thickness, material: p.material.clone(), items: vec![] }));
                groups.len() - 1
            }
        };
        let mut i = 0.0;
        while i < p.count && pieces < 20000.0 {
            groups[gi].1.items.push((p.mark.clone(), p.w, p.h));
            i += 1.0;
            pieces += 1.0;
        }
    }
    let mut order: Vec<Group> = groups.into_iter().map(|(_, g)| g).collect();
    order.sort_by(|a, b| {
        let d = a.thickness - b.thickness;
        crate::js::ord(if d == 0.0 || d.is_nan() { locale_compare(&a.material, &b.material) } else { d })
    });
    let mut sheets: Vec<Sheet> = Vec::new();
    for mut g in order {
        g.items.sort_by(|a, b| {
            let d = b.1 * b.2 - a.1 * a.2;
            crate::js::ord(if d == 0.0 || d.is_nan() { max(b.1, b.2) - max(a.1, a.2) } else { d })
        });
        let mut open: Vec<(Sheet, Vec<Rect>)> = Vec::new();
        for (mark, iw, ih) in &g.items {
            let mut best: Option<(usize, Fit)> = None;
            for (k, (_, free)) in open.iter().enumerate() {
                if let Some(f) = best_fit(free, *iw, *ih, kerf) {
                    best = Some((k, f));
                    break;
                }
            }
            if best.is_none() {
                let s = Sheet { thickness: g.thickness, material: g.material.clone(), w: sw, h: sh, items: vec![], used: 0.0 };
                open.push((s, vec![Rect { x: 0.0, y: 0.0, w: aw, h: ah }]));
                let k = open.len() - 1;
                if let Some(f) = best_fit(&open[k].1, *iw, *ih, kerf) {
                    best = Some((k, f));
                }
            }
            let Some((k, f)) = best else { continue };
            let (w, h) = if f.turned { (*ih, *iw) } else { (*iw, *ih) };
            let (s, free) = &mut open[k];
            s.items.push(Placed { mark: mark.clone(), x: f.x + trim, y: f.y + trim, w, h, turned: f.turned });
            s.used += w * h;
            *free = split(free, Rect { x: f.x, y: f.y, w: w + kerf, h: h + kerf });
        }
        for (mut s, _) in open {
            s.used /= sw * sh;
            sheets.push(s);
        }
    }
    Sheets { sheets, too_big, pieces }
}
