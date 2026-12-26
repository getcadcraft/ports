//! grid-bin-solid.js — the parts `gridbin.rs` leaves out: compartments drawn from above (`evenLayout`, `layoutRects`,
//! `joinCells`, `splitCell`, `resizeLayout`), the label words (`labelWords`, `pocketWords`), `prismXZ` and the label
//! plate (`labelSolid`; the font and the join/cut come from the caller). Refusals are `Error::Msg("<code>: <text>")`
//! as in `gridbin.rs`.

use crate::error::{Error, Res};
use crate::gridbin::{BoolOps, Extent, P2, extent, loft, volume};
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_LAYOUT_CELLS: i64 = 12;
pub const MAX_LABELS: usize = 24;
const LETTER_H: f64 = 6.0;
const LETTER_RISE: f64 = 0.6;
/// The font's glyphs on a 9-high grid run from −3 (descenders) to 9; lines are 1.6 capital heights apart.
const LINE: f64 = 1.6;
const MAX_TRIS: usize = 100_000;

fn refuse(code: &str, msg: &str) -> Error {
    Error::Msg(format!("{code}: {msg}"))
}

/// A drawn layout: `cells[r][c]` is the id of the compartment that owns that small cell; row 0 is the BACK of the bin.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub cols: i64,
    pub rows: i64,
    pub cells: Vec<Vec<i64>>,
}
/// A compartment: its id and the cells it covers (ends included).
#[derive(Clone, Debug, PartialEq)]
pub struct Rect {
    pub id: i64,
    pub c0: i64,
    pub c1: i64,
    pub r0: i64,
    pub r1: i64,
}

fn ints(v: f64, lo: i64, hi: i64, what: &str) -> Res<i64> {
    let n = crate::js::round(v);
    if !n.is_finite() || n < lo as f64 || n > hi as f64 {
        return Err(refuse("units", &format!("{what} must be {lo} to {hi}")));
    }
    Ok(n as i64)
}
fn count(v: f64, what: &str) -> Res<i64> {
    ints(v, 1, MAX_LAYOUT_CELLS, what)
}
fn renumber(cells: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    let mut map: HashMap<i64, i64> = HashMap::new();
    cells
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|id| {
                    let n = map.len() as i64;
                    *map.entry(id).or_insert(n)
                })
                .collect()
        })
        .collect()
}

/// `evenLayout(cols, rows)`: every cell its own compartment.
pub fn even_layout(cols: f64, rows: f64) -> Res<Layout> {
    let (c, r) = (count(cols, "cols")?, count(rows, "rows")?);
    Ok(Layout { cols: c, rows: r, cells: (0..r).map(|row| (0..c).map(|col| row * c + col).collect()).collect() })
}

/// `layoutRects(layout)`: the compartments, back left first. Refuses 'units' for a grid out of range and 'shape' for a
/// table of the wrong size or a compartment that is not a rectangle. The table is given as JSON (any junk allowed).
pub fn layout_rects(layout: &Value) -> Res<Vec<Rect>> {
    let n = |k: &str| layout.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (c, r) = (count(n("cols"), "cols")?, count(n("rows"), "rows")?);
    let shape = || refuse("shape", "the layout table does not match its grid");
    let cells = layout.get("cells").and_then(Value::as_array).ok_or_else(shape)?;
    if cells.len() as i64 != r {
        return Err(shape());
    }
    let mut grid: Vec<Vec<i64>> = Vec::new();
    for row in cells {
        let row = row.as_array().ok_or_else(shape)?;
        if row.len() as i64 != c {
            return Err(shape());
        }
        let mut out = Vec::new();
        for v in row {
            let f = v.as_f64().ok_or_else(shape)?;
            if f.fract() != 0.0 {
                return Err(shape());
            }
            out.push(f as i64);
        }
        grid.push(out);
    }
    rects_of(&grid, c, r)
}
fn rects_of(cells: &[Vec<i64>], cols: i64, rows: i64) -> Res<Vec<Rect>> {
    let mut by: Vec<(Rect, i64)> = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let id = cells[r as usize][c as usize];
            match by.iter_mut().find(|(q, _)| q.id == id) {
                None => by.push((Rect { id, c0: c, c1: c, r0: r, r1: r }, 1)),
                Some((q, n)) => {
                    q.c0 = q.c0.min(c);
                    q.c1 = q.c1.max(c);
                    q.r1 = r;
                    *n += 1;
                }
            }
        }
    }
    if by.iter().any(|(q, n)| *n != (q.c1 - q.c0 + 1) * (q.r1 - q.r0 + 1)) {
        return Err(refuse("shape", "a compartment that is not a rectangle"));
    }
    Ok(by.into_iter().map(|(q, _)| q).collect())
}

/// `joinCells(layout, a, b)`: everything between two cells [c, r] into one compartment (grown to hold every
/// compartment it touches whole).
pub fn join_cells(layout: &Layout, a: [i64; 2], b: [i64; 2]) -> Res<Layout> {
    let rects = rects_of(&layout.cells, layout.cols, layout.rows)?;
    let (mut c0, mut c1, mut r0, mut r1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
    let mut grown = true;
    while grown {
        grown = false;
        for q in &rects {
            if q.c1 < c0 || q.c0 > c1 || q.r1 < r0 || q.r0 > r1 {
                continue;
            }
            if q.c0 < c0 {
                c0 = q.c0;
                grown = true;
            }
            if q.c1 > c1 {
                c1 = q.c1;
                grown = true;
            }
            if q.r0 < r0 {
                r0 = q.r0;
                grown = true;
            }
            if q.r1 > r1 {
                r1 = q.r1;
                grown = true;
            }
        }
    }
    let cells = layout
        .cells
        .iter()
        .enumerate()
        .map(|(r, row)| {
            row.iter()
                .enumerate()
                .map(|(c, id)| if (c as i64) >= c0 && (c as i64) <= c1 && (r as i64) >= r0 && (r as i64) <= r1 { -1 } else { *id })
                .collect()
        })
        .collect();
    Ok(Layout { cols: layout.cols, rows: layout.rows, cells: renumber(cells) })
}

/// `splitCell(layout, at)`: break the compartment under cell [c, r] back into single cells. None when the ROW is outside
/// (the JS reads `cells[r][c]` and throws); a column outside names no compartment, so only the renumbering is done.
pub fn split_cell(layout: &Layout, at: [i64; 2]) -> Option<Layout> {
    let row = layout.cells.get(usize::try_from(at[1]).ok()?)?;
    let id = usize::try_from(at[0]).ok().and_then(|c| row.get(c)).copied();
    let mut next = layout.cols * layout.rows + 1000;
    let cells = layout
        .cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|v| {
                    if Some(*v) == id {
                        next += 1;
                        next - 1
                    } else {
                        *v
                    }
                })
                .collect()
        })
        .collect();
    Some(Layout { cols: layout.cols, rows: layout.rows, cells: renumber(cells) })
}

/// `resizeLayout(layout, cols, rows)`: the same drawing on a grid of another size; new cells are single.
pub fn resize_layout(layout: &Layout, cols: f64, rows: f64) -> Res<Layout> {
    let (c, r) = (count(cols, "cols")?, count(rows, "rows")?);
    let mut next = 1_000_000;
    let cells = (0..r)
        .map(|row| {
            (0..c)
                .map(|col| {
                    if row < layout.rows && col < layout.cols {
                        layout.cells[row as usize][col as usize]
                    } else {
                        next += 1;
                        next - 1
                    }
                })
                .collect()
        })
        .collect();
    Ok(Layout { cols: c, rows: r, cells: renumber(cells) })
}

/// A polygon in the (x, z) plane (counter-clockwise), run along y from y0 to y1.
pub fn prism_xz(poly: &[P2], y0: f64, y1: f64) -> Vec<[[f64; 3]; 3]> {
    let mut tris = Vec::new();
    let n = poly.len();
    let a = |y: f64, p: P2| -> [f64; 3] { [p[0], y, p[1]] };
    for i in 1..n.saturating_sub(1) {
        tris.push([a(y0, poly[0]), a(y0, poly[i]), a(y0, poly[i + 1])]);
        tris.push([a(y1, poly[0]), a(y1, poly[i + 1]), a(y1, poly[i])]);
    }
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        tris.push([a(y0, p), a(y1, p), a(y1, q)]);
        tris.push([a(y0, p), a(y1, q), a(y0, q)]);
    }
    tris
}

/// `labelWords(text)`: the names typed for the labels: ';' or ',' parts them (a comma between two digits is a decimal
/// comma and stays), '|' starts a second line. Nothing typed gives one blank label.
pub fn label_words(text: &str) -> Res<Vec<Vec<String>>> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts: Vec<String> = vec![String::new()];
    for (i, c) in chars.iter().enumerate() {
        let split =
            *c == ';' || (*c == ',' && !(i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).is_some_and(char::is_ascii_digit)));
        if split {
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(*c);
        }
    }
    let words: Vec<Vec<String>> = parts
        .iter()
        .map(|w| w.split('|').map(|l| crate::js::trim(l).to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>())
        .filter(|l| !l.is_empty())
        .collect();
    if words.len() > MAX_LABELS {
        return Err(refuse("labels", &format!("more than {MAX_LABELS} labels")));
    }
    if words.iter().any(|l| l.len() > 2) {
        return Err(refuse("labels", "a label holds two lines"));
    }
    Ok(if words.is_empty() { vec![vec![]] } else { words })
}

/// `pocketWords(text)`: the one name of an outside pocket's plate; more than one name is refused.
pub fn pocket_words(text: &str) -> Res<Vec<Vec<String>>> {
    let words = label_words(text)?;
    if words.len() > 1 {
        return Err(refuse("labels", "an outside pocket holds one label"));
    }
    Ok(words)
}

/// The font `labelSolid` asks: strokes of a text at a capital height (and how many glyphs were missing) and its letters as solids.
pub trait LabelFont {
    /// `strokes(text, h)` → (polylines, missing)
    fn strokes(&self, text: &str, h: f64) -> (Vec<Vec<P2>>, f64);
    /// `solid(text, h, weight)` → triangles of the letters from z = 0 to 1
    fn solid(&self, text: &str, h: f64, weight: f64) -> Vec<[[f64; 3]; 3]>;
}

/// A label slot (or a pocket turned into one).
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub side: &'static str,
    pub w: f64,
    pub d: f64,
    pub t: f64,
    pub gap: f64,
    pub over: f64,
    pub hidden: f64,
}
/// What `labelSolid` is given.
pub struct LabelOpts<'a> {
    pub slot: Option<Slot>,
    pub pocket: Option<Slot>,
    pub lines: Vec<String>,
    pub style: &'a str,
    pub height: Option<f64>,
    pub weight: Option<f64>,
}
/// The stats of a label plate.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelStats {
    pub ext: Extent,
    pub triangles: usize,
    pub volume: f64,
    pub style: &'static str,
    pub letter: f64,
    pub asked: f64,
    pub shrunk: bool,
    pub missing: f64,
    pub room: [f64; 2],
    pub weight: f64,
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    crate::js::min(hi, crate::js::max(lo, v))
}

/// `labelSolid(o)`: a label plate for a slot, lying flat (see grid-bin-solid.js).
pub fn label_solid(o: &LabelOpts<'_>, font: &dyn LabelFont, ops: &mut dyn BoolOps) -> Res<(Vec<[[f64; 3]; 3]>, LabelStats)> {
    let slot = match (&o.pocket, &o.slot) {
        (Some(k), _) => Slot { side: "pocket", ..*k },
        (None, Some(s)) => *s,
        _ => return Err(refuse("slot", "a label needs a slot")),
    };
    let lines: Vec<&String> = o.lines.iter().take(2).collect();
    let weight = clamp(o.weight.filter(|x| x.is_finite()).unwrap_or(0.14), 0.08, 0.24);
    let style: &'static str = if o.style == "cut" { "cut" } else { "raised" };
    let asked = clamp(o.height.filter(|x| x.is_finite()).unwrap_or(LETTER_H), 1.0, 20.0);
    let hw = slot.w / 2.0;
    let rect = |y0: f64, y1: f64| -> Vec<P2> { vec![[-hw, y0], [hw, y0], [hw, y1], [-hw, y1]] };
    let mut tris = loft(&[(0.0, rect(0.0, slot.d)), (slot.t, rect(0.0, slot.d))]);
    let hid = slot.hidden + slot.gap + 0.4;
    let edge = 0.5;
    let y_lo = if slot.side == "front" { hid } else { edge };
    let y_hi = if slot.side == "back" { slot.d - hid } else { slot.d - edge };
    let room = [slot.w - 2.0 * (slot.over - slot.gap + 0.4), y_hi - y_lo];
    let (mut height, mut missing, mut shrunk) = (0.0, 0.0, false);
    if !lines.is_empty() {
        struct Ink<'a> {
            s: &'a str,
            x0: f64,
            x1: f64,
            y0: f64,
            y1: f64,
            dy: f64,
        }
        let mut ink: Vec<Ink<'_>> = Vec::new();
        for (i, s) in lines.iter().enumerate() {
            let (pls, miss) = font.strokes(s, 1.0);
            missing += miss;
            let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for pl in &pls {
                for p in pl {
                    x0 = x0.min(p[0]);
                    x1 = x1.max(p[0]);
                    y0 = y0.min(p[1]);
                    y1 = y1.max(p[1]);
                }
            }
            if x0.is_finite() {
                ink.push(Ink { s, x0, x1, y0, y1, dy: -(i as f64) * LINE });
            }
        }
        if !ink.is_empty() {
            let wide = ink.iter().map(|k| k.x1 - k.x0).fold(f64::NEG_INFINITY, f64::max) + weight;
            let top = ink.iter().map(|k| k.y1 + k.dy).fold(f64::NEG_INFINITY, f64::max) + weight / 2.0;
            let bot = ink.iter().map(|k| k.y0 + k.dy).fold(f64::INFINITY, f64::min) - weight / 2.0;
            height = asked.min(room[0] / wide).min(room[1] / (top - bot));
            shrunk = height < asked - 1e-9;
            let mid = (y_lo + y_hi) / 2.0 - ((top + bot) / 2.0) * height;
            let z0 = if style == "cut" { slot.t - LETTER_RISE } else { slot.t - 0.05 };
            let z1 = if style == "cut" { slot.t + 0.5 } else { slot.t + LETTER_RISE };
            let letters: Vec<Vec<[[f64; 3]; 3]>> = ink
                .iter()
                .map(|k| {
                    let dx = -((k.x0 + k.x1) / 2.0) * height;
                    let dy = mid + k.dy * height;
                    font.solid(k.s, height, weight).into_iter().map(|t| t.map(|p| [p[0] + dx, p[1] + dy, z0 + p[2] * (z1 - z0)])).collect()
                })
                .collect();
            let all = if letters.len() > 1 { ops.join(&letters)? } else { letters.into_iter().next().unwrap_or_default() };
            tris = if style == "cut" { ops.cut(&tris, &all)? } else { ops.join(&[tris, all])? };
        }
    }
    if tris.len() > MAX_TRIS {
        return Err(refuse("size", &format!("a label makes {} triangles, more than {MAX_TRIS} allowed", tris.len())));
    }
    let ext = extent(&tris);
    let stats = LabelStats {
        ext,
        triangles: tris.len(),
        volume: volume(&tris) / 1000.0,
        style,
        letter: height,
        asked,
        shrunk,
        missing,
        room,
        weight,
    };
    Ok((tris, stats))
}
