//! grid-bin-solid.js (0.17.0) — dividers where you want them (MW.1705) and the drawer helpers: the shares of a drawn layout (`xs` across, `ys` along: where each
//! divider stands as a share of the inside), `checkShares`, `dividerCentres`, `cellSpans`, `moveDivider`, `lineHidden`, `equalDividers`, the layout edits that
//! carry the shares (`joinCells`, `splitCell`, `resizeLayout`), and `drawerFit` / `drawerMargins`. `gridbin_layout.rs` has the layout itself; the shares come
//! beside it in [`Dividers`] so its types stay as they are. Refusals are `Error::Msg("<code>: <text>")`.

use crate::error::{Error, Res};
use crate::gridbin_layout::{Layout, join_cells, layout_rects, resize_layout, split_cell};
use serde_json::Value;

/// The shares of the dividers of a layout: `xs` for the columns (from the left), `ys` for the rows (from the back); None: even.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dividers {
    pub xs: Option<Vec<f64>>,
    pub ys: Option<Vec<f64>>,
}

fn shape() -> Error {
    Error::Msg("shape: divider places that do not match the grid".into())
}

/// `checkShares(list, n)`: absent, or n − 1 numbers between 0 and 1, rising.
pub fn check_shares(list: Option<&[f64]>, n: i64) -> Res<()> {
    let Some(l) = list else { return Ok(()) };
    let bad = i64::try_from(l.len()).ok() != n.checked_sub(1)
        || l.iter().enumerate().any(|(i, v)| !(v.is_finite() && *v > 0.0 && *v < 1.0 && (i == 0 || l.get(i - 1).is_some_and(|p| v > p))));
    if bad { Err(shape()) } else { Ok(()) }
}

/// The `xs` / `ys` of a layout object (any junk allowed): None for absent or null; a list with a non-number in it can never pass the check, so it is a NaN.
fn shares_of(v: &Value, key: &str) -> Res<Option<Vec<f64>>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) => Ok(Some(a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect())),
        Some(_) => Err(shape()),
    }
}

/// `layoutRects(layout)` of 0.17: the rectangles, then the shares checked against the grid.
pub fn layout_rects17(layout: &Value) -> Res<Vec<crate::gridbin_layout::Rect>> {
    let out = layout_rects(layout)?;
    let (cols, rows) = (layout.get("cols").and_then(Value::as_i64).unwrap_or(0), layout.get("rows").and_then(Value::as_i64).unwrap_or(0));
    check_shares(shares_of(layout, "xs")?.as_deref(), cols)?;
    check_shares(shares_of(layout, "ys")?.as_deref(), rows)?;
    Ok(out)
}

/// `dividerCentres(list, n, span, div)`: the middle of each of the n − 1 dividers, from the low inside face of an inside `span` wide.
pub fn divider_centres(list: Option<&[f64]>, n: i64, span: f64, div: f64) -> Vec<f64> {
    let k = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    if let Some(l) = list {
        return l.iter().map(|v| v * span).collect();
    }
    let nf = n as f64;
    let cell = (span - (nf - 1.0) * div) / nf;
    (0..k).map(|i| (i as f64 + 1.0) * (cell + div) - div / 2.0).collect()
}

/// `cellSpans(list, n, span, div)`: each cell's two faces `[from, to]`, from the low inside face.
pub fn cell_spans(list: Option<&[f64]>, n: i64, span: f64, div: f64) -> Vec<[f64; 2]> {
    let c = divider_centres(list, n, span, div);
    let last = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    (0..usize::try_from(n).unwrap_or(0))
        .map(|i| {
            let from = if i > 0 { c.get(i - 1).map_or(f64::NAN, |v| v + div / 2.0) } else { 0.0 };
            let to = if i < last { c.get(i).map_or(f64::NAN, |v| v - div / 2.0) } else { span };
            [from, to]
        })
        .collect()
}

/// What `moveDivider` gives: the layout's shares, where the divider ended up (None: nothing moved), and which limit it met.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub dividers: Dividers,
    pub pos: Option<f64>,
    pub limit: Option<&'static str>,
}

/// `moveDivider(layout, axis, i, pos, span, div, min)`: divider i of axis 'x' (from the left) or 'y' (from the back) with its middle at `pos` on an inside `span`
/// wide, the others staying, no cell narrower than `min`. The shares given are not changed.
pub fn move_divider(layout: &Layout, d: &Dividers, axis: char, i: i64, pos: f64, span: f64, div: f64, min: f64) -> Moved {
    let (list, n) = if axis == 'y' { (d.ys.as_deref(), layout.rows) } else { (d.xs.as_deref(), layout.cols) };
    let nothing = Moved { dividers: d.clone(), pos: None, limit: None };
    if !(i >= 0 && i < n - 1) || !pos.is_finite() {
        return nothing;
    }
    let c = divider_centres(list, n, span, div);
    let room = min + 1e-7; // a hair over, so the limit itself still builds
    let at_c = |k: i64| usize::try_from(k).ok().and_then(|k| c.get(k)).copied().unwrap_or(f64::NAN);
    let lo = (if i > 0 { at_c(i - 1) + div / 2.0 } else { 0.0 }) + room + div / 2.0;
    let hi = (if i < n - 2 { at_c(i + 1) - div / 2.0 } else { span }) - room - div / 2.0;
    if lo > hi {
        return Moved { dividers: d.clone(), pos: Some(at_c(i)), limit: Some("low") }; // no room on either side of this line: it stays
    }
    let at = hi.min(lo.max(pos));
    let limit = if pos < lo - 1e-6 {
        Some("low")
    } else if pos > hi + 1e-6 {
        Some("high")
    } else {
        None
    };
    let mut l: Vec<f64> = list.map_or_else(|| c.iter().map(|v| v / span).collect(), <[f64]>::to_vec);
    if let Some(slot) = usize::try_from(i).ok().and_then(|k| l.get_mut(k)) {
        *slot = at / span;
    }
    let mut out = d.clone();
    if axis == 'y' {
        out.ys = Some(l);
    } else {
        out.xs = Some(l);
    }
    Moved { dividers: out, pos: Some(at), limit }
}

/// `lineHidden(layout, axis, i)`: every pair of cells across divider i is joined, so there is no wall on that line. None where the JS reads a row that is not there
/// (it throws).
pub fn line_hidden(layout: &Layout, axis: char, i: i64) -> Option<bool> {
    let at = |k: i64| usize::try_from(k).ok();
    if axis == 'y' {
        let a = layout.cells.get(at(i)?)?;
        if a.is_empty() {
            return Some(true);
        }
        let b = layout.cells.get(at(i + 1)?)?;
        Some(a.iter().enumerate().all(|(c, id)| b.get(c) == Some(id)))
    } else {
        Some(layout.cells.iter().all(|row| at(i).and_then(|k| row.get(k)) == at(i + 1).and_then(|k| row.get(k))))
    }
}

/// `equalDividers(layout)`: the same compartments with every divider even again.
pub fn equal_dividers(_d: &Dividers) -> Dividers {
    Dividers::default()
}

/// `resizeShares(list, from, to)`: a list of shares carried to another number of cells: one more cell halves the widest one, one less drops the last divider.
pub fn resize_shares(list: &[f64], from: i64, to: i64) -> Vec<f64> {
    let mut out = list.to_vec();
    for _ in from..to {
        let mut edges = vec![0.0];
        edges.extend(out.iter().copied());
        edges.push(1.0);
        let e = |k: usize| edges.get(k).copied().unwrap_or(f64::NAN);
        let mut at = 0;
        for k in 1..edges.len().saturating_sub(1) {
            if e(k + 1) - e(k) > e(at + 1) - e(at) + 1e-12 {
                at = k;
            }
        }
        out.insert(at.min(out.len()), (e(at) + e(at + 1)) / 2.0);
    }
    out.truncate(usize::try_from(to.saturating_sub(1)).unwrap_or(0));
    out
}

fn check_both(layout: &Layout, d: &Dividers) -> Res<()> {
    check_shares(d.xs.as_deref(), layout.cols)?;
    check_shares(d.ys.as_deref(), layout.rows)
}

/// `joinCells(layout, a, b)` of 0.17: the shares are checked and carried.
pub fn join_cells17(layout: &Layout, d: &Dividers, a: [i64; 2], b: [i64; 2]) -> Res<(Layout, Dividers)> {
    let out = join_cells(layout, a, b)?;
    check_both(layout, d)?;
    Ok((out, d.clone()))
}

/// `splitCell(layout, at)` of 0.17: the shares are carried. None where the JS throws.
pub fn split_cell17(layout: &Layout, d: &Dividers, at: [i64; 2]) -> Option<(Layout, Dividers)> {
    Some((split_cell(layout, at)?, d.clone()))
}

/// `resizeLayout(layout, cols, rows)` of 0.17: the shares go with it (`resizeShares`).
pub fn resize_layout17(layout: &Layout, d: &Dividers, cols: f64, rows: f64) -> Res<(Layout, Dividers)> {
    let out = resize_layout(layout, cols, rows)?;
    let nd = Dividers {
        xs: d.xs.as_deref().map(|l| resize_shares(l, layout.cols, out.cols)),
        ys: d.ys.as_deref().map(|l| resize_shares(l, layout.rows, out.rows)),
    };
    Ok((out, nd))
}

/// What `drawerFit` gives: how many whole units fit a drawer.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawerFit {
    pub nx: f64,
    pub ny: f64,
    pub whole_x: f64,
    pub whole_y: f64,
    pub left_x: f64,
    pub left_y: f64,
    pub rest_x: f64,
    pub rest_y: f64,
    pub plates: f64,
}

/// `drawerFit(width, depth, unit, limit)` (JS defaults: the grid pitch, MAX_PLATE_UNITS).
pub fn drawer_fit(width: f64, depth: f64, unit: f64, limit: f64) -> DrawerFit {
    let one = |mm: f64| {
        let size = if mm.is_finite() && mm > 0.0 { mm } else { 0.0 };
        let whole = (size / unit + 1e-9).floor();
        let n = whole.min(limit);
        let left = (size - whole * unit).max(0.0);
        let rest = if whole > limit { size - limit * unit } else { 0.0 };
        let plates = 1.0_f64.max((whole / limit).ceil());
        (whole, n, left, rest, plates)
    };
    let (x, y) = (one(width), one(depth));
    DrawerFit { nx: x.1, ny: y.1, whole_x: x.0, whole_y: y.0, left_x: x.2, left_y: y.2, rest_x: x.3, rest_y: y.3, plates: x.4 * y.4 }
}

/// The four margins of `drawerMargins`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    pub l: f64,
    pub r: f64,
    pub f: f64,
    pub b: f64,
}

/// `drawerMargins(fit, side)`: the left-over on every side equally (`side` "share"), or all on the right and the back ("one"). An axis past the plate limit gets none.
pub fn drawer_margins(fit: &DrawerFit, side: &str) -> Margins {
    let axis = |left: f64, rest: f64| {
        let m = if rest > 0.0 { 0.0 } else { crate::js::round(left * 1000.0) / 1000.0 };
        if side == "one" { [0.0, m] } else { [m / 2.0, m / 2.0] }
    };
    let [l, r] = axis(fit.left_x, fit.rest_x);
    let [f, b] = axis(fit.left_y, fit.rest_y);
    Margins { l, r, f, b }
}
