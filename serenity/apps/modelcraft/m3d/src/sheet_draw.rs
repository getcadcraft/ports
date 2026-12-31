//! sheet-draw.js (0.17.0): the lines, arcs and tables drawn on a sheet's page: their shapes, snapping, picking, table editing and SVG. Page millimetres, y down.
//! The file's side of them (`cleanDraw`, `nextDrawId`) is sheet-draw-data.js; the limits it names that this file uses are repeated here.
//!
//! A drawn item is a line (`a`, `b`), an arc (`a`, `m`, `b`: from a through m to b) or a table, each with an id, a pen width in mm and a dash flag.

use crate::js;

/// How wide the capitals are against the font size (annoscale.js `CAP`).
pub const CAP: f64 = 0.718;
/// sheet-draw-data.js: the most rows and columns a table has, the least and most a column or row measures (mm), the longest cell text.
pub const MAX_ROWS: usize = 200;
pub const MAX_COLS: usize = 30;
pub const MAX_CELL: usize = 200;
pub const MIN_COL: f64 = 4.0;
pub const MAX_COL: f64 = 1000.0;
pub const MIN_ROW: f64 = 3.0;
pub const MAX_ROW: f64 = 500.0;
/// A dashed line: dash and gap in mm.
pub const DASH: [f64; 2] = [3.0, 1.5];
/// How near to level, upright or 45 degrees a line is taken as that.
pub const ANGLE_SNAP: f64 = 5.0 * core::f64::consts::PI / 180.0;
const PAD: f64 = 1.2; // table text from the cell's side, mm
const TAU: f64 = core::f64::consts::PI * 2.0;

pub type Pt = [f64; 2];

fn r3(v: f64) -> f64 {
    let r = js::round(v * 1000.0) / 1000.0;
    if r == 0.0 || r.is_nan() { 0.0 } else { r }
}
fn f(v: f64) -> String {
    js::num_str(r3(v))
}
fn exact(v: f64) -> String {
    js::num_str(js::str_num(&js::to_precision(v, 12)))
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn turn(a: f64) -> f64 {
    ((a % TAU) + TAU) % TAU
}
fn dist(a: Pt, b: Pt) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    hi.min(lo.max(v))
}

/// `cellText(s)`: a cell's text as the file keeps it: control characters are spaces, trimmed, at most 200 units long.
pub fn cell_text(s: &str) -> String {
    let t: String = s.chars().map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{fffe}' | '\u{ffff}') { ' ' } else { c }).collect();
    js::slice16(js::trim(&t), MAX_CELL)
}

// ---- arcs ----

/// The circle arc from a through m to b (radians in page axes, so a positive sweep turns clockwise on screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a0: f64,
    pub sweep: f64,
}

/// `arcOf(a, m, b)`: None when the three points make no arc.
pub fn arc_of(a: Pt, m: Pt, b: Pt) -> Option<Arc> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: Pt| p[0] * p[0] + p[1] * p[1];
    let cx = (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d;
    let cy = (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d;
    let r = dist(a, [cx, cy]);
    if !(r > 0.01 && r < 1e6) {
        return None;
    }
    let angle = |p: Pt| (p[1] - cy).atan2(p[0] - cx);
    let a0 = angle(a);
    let (to_m, to_b) = (turn(angle(m) - a0), turn(angle(b) - a0));
    // the way round that meets m before b
    Some(Arc { cx, cy, r, a0, sweep: if to_m <= to_b { to_b } else { to_b - TAU } })
}
/// `arcPoint(arc, t)`: the point a part t (0..1) of the way along the arc.
pub fn arc_point(arc: &Arc, t: f64) -> Pt {
    [arc.cx + arc.r * (arc.a0 + arc.sweep * t).cos(), arc.cy + arc.r * (arc.a0 + arc.sweep * t).sin()]
}
/// `arcPath(arc)`: the arc as SVG path words: one elliptical-arc command, a true arc.
pub fn arc_path(arc: &Arc) -> String {
    let (a, b) = (arc_point(arc, 0.0), arc_point(arc, 1.0));
    format!(
        "M{} {}A{} {} 0 {} {} {} {}",
        f(a[0]),
        f(a[1]),
        f(arc.r),
        f(arc.r),
        u8::from(arc.sweep.abs() > core::f64::consts::PI),
        u8::from(arc.sweep > 0.0),
        f(b[0]),
        f(b[1])
    )
}

// ---- items ----

/// A table: its top left corner, the column widths and row heights (mm) and the text of every cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub cols: Vec<f64>,
    pub rows: Vec<f64>,
    pub cells: Vec<Vec<String>>,
    pub pen: f64,
    pub dash: bool,
}

/// A drawn item.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Line { id: String, a: Pt, b: Pt, pen: f64, dash: bool },
    Arc { id: String, a: Pt, m: Pt, b: Pt, pen: f64, dash: bool },
    Table(Table),
}
impl Draw {
    pub fn id(&self) -> &str {
        match self {
            Draw::Line { id, .. } | Draw::Arc { id, .. } => id,
            Draw::Table(t) => &t.id,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Draw::Line { .. } => "line",
            Draw::Arc { .. } => "arc",
            Draw::Table(_) => "table",
        }
    }
    fn pen(&self) -> f64 {
        match self {
            Draw::Line { pen, .. } | Draw::Arc { pen, .. } => *pen,
            Draw::Table(t) => t.pen,
        }
    }
    fn dash(&self) -> bool {
        match self {
            Draw::Line { dash, .. } | Draw::Arc { dash, .. } => *dash,
            Draw::Table(t) => t.dash,
        }
    }
}

// ---- tables ----

/// `tableSize(t)`: [width, height].
pub fn table_size(t: &Table) -> Pt {
    [t.cols.iter().sum(), t.rows.iter().sum()]
}
/// `cellRect(t, r, c)`: the box of a cell: [x, y, w, h].
pub fn cell_rect(t: &Table, r: usize, c: usize) -> [f64; 4] {
    let x = t.cols.iter().take(c).fold(t.x, |s, w| s + w);
    let y = t.rows.iter().take(r).fold(t.y, |s, h| s + h);
    [x, y, t.cols.get(c).copied().unwrap_or(f64::NAN), t.rows.get(r).copied().unwrap_or(f64::NAN)]
}
/// `cellAt(t, p)`: the cell under p: (row, column), or None outside the table.
pub fn cell_at(t: &Table, p: Pt) -> Option<(usize, usize)> {
    let find = |list: &[f64], from: f64, v: f64| {
        let mut at = from;
        for (i, w) in list.iter().enumerate() {
            if v >= at && v <= at + w {
                return Some(i);
            }
            at += w;
        }
        None
    };
    Some((find(&t.rows, t.y, p[1])?, find(&t.cols, t.x, p[0])?))
}
/// What `borderAt` finds: the right side of a column, or the bottom of a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Border {
    Col(usize),
    Row(usize),
}
/// `borderAt(t, p, tol)`: the inner or outer border under p that drags a size. A border takes at most a fifth of its column or row, so the inside of a small cell still
/// moves the table.
pub fn border_at(t: &Table, p: Pt, tol: f64) -> Option<Border> {
    let [w, h] = table_size(t);
    if p[0] < t.x - tol || p[0] > t.x + w + tol || p[1] < t.y - tol || p[1] > t.y + h + tol {
        return None;
    }
    let mut x = t.x;
    for (c, cw) in t.cols.iter().enumerate() {
        x += cw;
        if (p[0] - x).abs() <= tol.min(cw / 5.0) {
            return Some(Border::Col(c));
        }
    }
    let mut y = t.y;
    for (r, rh) in t.rows.iter().enumerate() {
        y += rh;
        if (p[1] - y).abs() <= tol.min(rh / 5.0) {
            return Some(Border::Row(r));
        }
    }
    None
}
/// `newTable(x, y, rows, cols)`: a table with empty cells, its top left corner at (x, y).
pub fn new_table(x: f64, y: f64, rows: usize, cols: usize) -> Table {
    Table {
        id: String::new(),
        x: r3(x),
        y: r3(y),
        cols: vec![30.0; cols],
        rows: vec![7.0; rows],
        cells: vec![vec![String::new(); cols]; rows],
        pen: 0.25,
        dash: false,
    }
}
/// `parseCells(text)`: cells from text as a spreadsheet copies it: a tab between cells, a line break between rows, and double quotes around a cell that holds either.
pub fn parse_cells(text: &str) -> Vec<Vec<String>> {
    let s: Vec<char> = text.replace("\r\n", "\n").replace('\r', "\n").chars().collect();
    let mut rows: Vec<Vec<String>> = vec![Vec::new()];
    let mut field = String::new();
    let mut i = 0;
    let at = |k: usize| s.get(k).copied();
    let push = |rows: &mut Vec<Vec<String>>, field: &mut String| {
        if let Some(r) = rows.last_mut() {
            r.push(cell_text(&field.replace('\n', " ")));
        }
        field.clear();
    };
    while i < s.len() {
        if field.is_empty() && at(i) == Some('"') {
            let mut j = i + 1;
            let mut word = String::new();
            while j < s.len() {
                if at(j) != Some('"') {
                    word.push(s[j]);
                } else if at(j + 1) == Some('"') {
                    word.push('"');
                    j += 1;
                } else {
                    break;
                }
                j += 1;
            }
            // a quoted cell ends at its quote; else the quote is part of the words
            if at(j) == Some('"') && (j + 1 == s.len() || at(j + 1) == Some('\t') || at(j + 1) == Some('\n')) {
                field = word;
                i = j + 1;
                continue;
            }
        }
        match at(i) {
            Some('\t') => push(&mut rows, &mut field),
            Some('\n') => {
                push(&mut rows, &mut field);
                rows.push(Vec::new());
            }
            Some(c) => field.push(c),
            None => {}
        }
        i += 1;
    }
    push(&mut rows, &mut field);
    let drop_last = rows.len() > 1 && rows.last().is_some_and(|l| l.len() == 1 && l.first().is_some_and(String::is_empty));
    if drop_last {
        rows.pop(); // the line break a copy ends with
    }
    rows
}
/// `pasteCells(t, r, c, block)`: the block of cells put in from (r, c) on; the table grows rows and columns as far as it needs.
pub fn paste_cells(t: &Table, r: usize, c: usize, block: &[Vec<String>]) -> Table {
    let (mut rows, mut cols, mut cells) = (t.rows.clone(), t.cols.clone(), t.cells.clone());
    let wide = block.iter().fold(1, |n, line| n.max(line.len()));
    let need_rows = MAX_ROWS.min(r + block.len());
    let need_cols = MAX_COLS.min(c + wide);
    while cols.len() < need_cols {
        cols.push(cols.last().copied().unwrap_or(f64::NAN));
        for line in &mut cells {
            line.push(String::new());
        }
    }
    while rows.len() < need_rows {
        rows.push(rows.last().copied().unwrap_or(f64::NAN));
        cells.push(cols.iter().map(|_| String::new()).collect());
    }
    for (i, line) in block.iter().enumerate() {
        for (j, v) in line.iter().enumerate() {
            if r + i < rows.len() && c + j < cols.len() {
                if let Some(cell) = cells.get_mut(r + i).and_then(|l| l.get_mut(c + j)) {
                    *cell = cell_text(v);
                }
            }
        }
    }
    Table { rows, cols, cells, ..t.clone() }
}
/// The place a row or column goes in at, as JS slices (a fraction is cut off) and the size taken from before it, which JS finds by `list[max(0, i - 1)]`: a fraction
/// there is no entry at all (NaN).
fn clamp_at(at: f64, list: &[f64]) -> (usize, f64) {
    let i = clamp(at, 0.0, list.len() as f64);
    let before = 0.0_f64.max(i - 1.0);
    (i as usize, if before.fract() == 0.0 { list.get(before as usize).copied().unwrap_or(f64::NAN) } else { f64::NAN })
}
/// `insertRow(t, at)`: a new empty row before row `at` (rows.len() = at the end), as high as the row above it.
pub fn insert_row(t: &Table, at: f64) -> Table {
    if t.rows.len() >= MAX_ROWS {
        return t.clone();
    }
    let (i, like) = clamp_at(at, &t.rows);
    let mut rows = t.rows.clone();
    rows.insert(i, like);
    let mut cells = t.cells.clone();
    cells.insert(i, t.cols.iter().map(|_| String::new()).collect());
    Table { rows, cells, ..t.clone() }
}
/// `removeRow(t, at)`.
pub fn remove_row(t: &Table, at: f64) -> Table {
    if t.rows.len() <= 1 || at < 0.0 || at >= t.rows.len() as f64 || at.fract() != 0.0 {
        return t.clone();
    }
    let at = at as usize;
    let rows = t.rows.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, v)| *v).collect();
    let cells = t.cells.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, v)| v.clone()).collect();
    Table { rows, cells, ..t.clone() }
}
/// `insertCol(t, at)`: a new empty column before column `at`, as wide as the one before it.
pub fn insert_col(t: &Table, at: f64) -> Table {
    if t.cols.len() >= MAX_COLS {
        return t.clone();
    }
    let (i, like) = clamp_at(at, &t.cols);
    let mut cols = t.cols.clone();
    cols.insert(i, like);
    let cells = t
        .cells
        .iter()
        .map(|line| {
            let mut l = line.clone();
            l.insert(i.min(l.len()), String::new());
            l
        })
        .collect();
    Table { cols, cells, ..t.clone() }
}
/// `removeCol(t, at)`.
pub fn remove_col(t: &Table, at: f64) -> Table {
    if t.cols.len() <= 1 || at < 0.0 || at >= t.cols.len() as f64 || at.fract() != 0.0 {
        return t.clone();
    }
    let at = at as usize;
    let cols = t.cols.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, v)| *v).collect();
    let cells = t.cells.iter().map(|line| line.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, v)| v.clone()).collect()).collect();
    Table { cols, cells, ..t.clone() }
}
/// `sizeTable(t, which, mm)`: one column width or row height in mm, kept within bounds.
pub fn size_table(t: &Table, which: Border, mm: f64) -> Table {
    let mut out = t.clone();
    match which {
        Border::Col(c) => {
            if let Some(w) = out.cols.get_mut(c) {
                *w = r3(clamp(mm, MIN_COL, MAX_COL));
            }
        }
        Border::Row(r) => {
            if let Some(h) = out.rows.get_mut(r) {
                *h = r3(clamp(mm, MIN_ROW, MAX_ROW));
            }
        }
    }
    out
}

// ---- snapping and picking ----

/// `endsOf(items, except)`: the points a click may take: the ends of lines and arcs, and the corners of tables.
pub fn ends_of(items: &[Draw], except: Option<&str>) -> Vec<Pt> {
    let mut out = Vec::new();
    for it in items {
        if except == Some(it.id()) {
            continue;
        }
        match it {
            Draw::Table(t) => {
                let [w, h] = table_size(t);
                out.extend([[t.x, t.y], [t.x + w, t.y], [t.x, t.y + h], [t.x + w, t.y + h]]);
            }
            Draw::Line { a, b, .. } | Draw::Arc { a, b, .. } => out.extend([*a, *b]),
        }
    }
    out
}
/// What `snapAt` gives: the point and what took it (`end`, `angle` or none).
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub p: Pt,
    pub kind: &'static str,
}
/// `snapAt(items, p, { tol, from, lock, except })`: where a click at p goes: an end within tol mm; else, from a start point, level, upright or 45 degrees when the
/// line is within ANGLE_SNAP of it (lock: always the nearest of them).
pub fn snap_at(items: &[Draw], p: Pt, tol: f64, from: Option<Pt>, lock: bool, except: Option<&str>) -> Snap {
    let mut best: Option<Pt> = None;
    let mut near = tol;
    for e in ends_of(items, except) {
        let d = dist(e, p);
        if d <= near {
            best = Some(e);
            near = d;
        }
    }
    if let Some(b) = best {
        return Snap { p: [b[0], b[1]], kind: "end" };
    }
    if let Some(from) = from {
        let (dx, dy) = (p[0] - from[0], p[1] - from[1]);
        if dx != 0.0 || dy != 0.0 {
            let a = dy.atan2(dx);
            let q = js::round(a / (core::f64::consts::PI / 4.0)) * (core::f64::consts::PI / 4.0);
            if lock || (a - q).abs() <= ANGLE_SNAP {
                let along = dx * q.cos() + dy * q.sin();
                return Snap { p: [r3(from[0] + along * q.cos()), r3(from[1] + along * q.sin())], kind: "angle" };
            }
        }
    }
    Snap { p: [r3(p[0]), r3(p[1])], kind: "" }
}
/// `segmentDist(p, a, b)`.
pub fn segment_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l != 0.0 { clamp(((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l, 0.0, 1.0) } else { 0.0 };
    js::hypot2(p[0] - a[0] - dx * t, p[1] - a[1] - dy * t)
}
/// `distTo(it, p)`: how far p is from a drawn item, in mm; 0 inside a table.
pub fn dist_to(it: &Draw, p: Pt) -> f64 {
    match it {
        Draw::Line { a, b, .. } => segment_dist(p, *a, *b),
        Draw::Table(t) => {
            let [w, h] = table_size(t);
            js::hypot2(0.0_f64.max(t.x - p[0]).max(p[0] - t.x - w), 0.0_f64.max(t.y - p[1]).max(p[1] - t.y - h))
        }
        Draw::Arc { a, m, b, .. } => {
            let Some(arc) = arc_of(*a, *m, *b) else { return f64::INFINITY };
            let angle = (p[1] - arc.cy).atan2(p[0] - arc.cx);
            let along = turn(if arc.sweep > 0.0 { angle - arc.a0 } else { arc.a0 - angle });
            if along <= arc.sweep.abs() { (dist(p, [arc.cx, arc.cy]) - arc.r).abs() } else { dist(p, *a).min(dist(p, *b)) }
        }
    }
}
/// `hitDraw(items, p, tol, kinds)`: the topmost item of the given kinds within tol mm of p, as its place in the list.
pub fn hit_draw(items: &[Draw], p: Pt, tol: f64, kinds: &[&str]) -> Option<usize> {
    (0..items.len()).rev().find(|&i| items.get(i).is_some_and(|it| kinds.contains(&it.kind()) && dist_to(it, p) <= tol))
}
/// `moveDrawn(it, dx, dy)`.
pub fn move_drawn(it: &Draw, dx: f64, dy: f64) -> Draw {
    let m = |p: Pt| [r3(p[0] + dx), r3(p[1] + dy)];
    match it {
        Draw::Table(t) => Draw::Table(Table { x: r3(t.x + dx), y: r3(t.y + dy), ..t.clone() }),
        Draw::Line { id, a, b, pen, dash } => Draw::Line { id: id.clone(), a: m(*a), b: m(*b), pen: *pen, dash: *dash },
        Draw::Arc { id, a, m: mid, b, pen, dash } => Draw::Arc { id: id.clone(), a: m(*a), m: m(*mid), b: m(*b), pen: *pen, dash: *dash },
    }
}
/// `moveOnPage(it, dx, dy, pw, ph)`: moveDrawn held to a page of pw x ph mm: a move stops when the middle of the item reaches the edge, as a view's does; a middle
/// already past it only moves back.
pub fn move_on_page(it: &Draw, dx: f64, dy: f64, pw: f64, ph: f64) -> Draw {
    let pts: Vec<Pt> = match it {
        Draw::Table(t) => {
            let [w, h] = table_size(t);
            vec![[t.x, t.y], [t.x + w, t.y + h]]
        }
        Draw::Line { a, b, .. } => vec![*a, *b],
        Draw::Arc { a, m, b, .. } => vec![*a, *b, *m],
    };
    let held = |d: f64, i: usize, size: f64| {
        let at: Vec<f64> = pts.iter().map(|p| p.get(i).copied().unwrap_or(f64::NAN)).collect();
        let lo = at.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = at.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mid = (lo + hi) / 2.0;
        (0.0_f64.max(size - mid)).min((0.0_f64.min(-mid)).max(d))
    };
    move_drawn(it, held(dx, 0, pw), held(dy, 1, ph))
}

// ---- drawing ----

fn stroke(it: &Draw) -> String {
    let dash = it.dash();
    format!(
        " fill=\"none\" stroke=\"#000\" stroke-width=\"{}\" stroke-linecap=\"{}\"{}",
        js::num_str(it.pen()),
        if dash { "butt" } else { "round" },
        if dash { format!(" stroke-dasharray=\"{} {}\"", js::num_str(DASH[0]), js::num_str(DASH[1])) } else { String::new() }
    )
}
fn line_svg(a: Pt, b: Pt, it: &Draw) -> String {
    format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>", f(a[0]), f(a[1]), f(b[0]), f(b[1]), stroke(it))
}
/// About how wide words are in Helvetica, in em: capitals and digits are wider than the run of letters.
fn text_em(s: &str) -> f64 {
    let mut em = 0.0;
    for c in s.chars() {
        em += if "ijlI.,:;'|!".contains(c) {
            0.28
        } else if " frt()[]/\\-".contains(c) {
            0.34
        } else if "mMW@%".contains(c) {
            0.87
        } else if c.is_ascii_uppercase() || c == '&' || c == '#' {
            0.69
        } else if u32::from(c) > 0x2e7f {
            1.0
        } else {
            0.56
        };
    }
    em
}
/// The words of one cell, squeezed when they would run over its side; `text_mm` = capital height.
fn cell_svg(t: &Table, r: usize, c: usize, text_mm: f64) -> String {
    let s = t.cells.get(r).and_then(|l| l.get(c)).map_or("", String::as_str);
    if s.is_empty() {
        return String::new();
    }
    let [x, y, w, h] = cell_rect(t, r, c);
    let size = text_mm.min(0.5_f64.max(h - 1.0)) / CAP;
    let max = 0.5_f64.max(w - 2.0 * PAD);
    let fit = if text_em(s) * size > max { format!(" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"", f(max)) } else { String::new() };
    format!(
        "<text x=\"{}\" y=\"{}\" font-size=\"{}\" font-family=\"Helvetica, Arial, sans-serif\" fill=\"#000\" stroke=\"none\"{}>{}</text>",
        f(x + PAD),
        f(y + h / 2.0 + (size * CAP) / 2.0),
        f(size),
        fit,
        esc(s)
    )
}
/// `itemSvg(it, textMm)`: one drawn item as SVG in page millimetres. `text_mm` = the capital height of table text.
pub fn item_svg(it: &Draw, text_mm: f64) -> String {
    let body = match it {
        Draw::Line { a, b, .. } => line_svg(*a, *b, it),
        Draw::Arc { a, m, b, .. } => {
            let Some(arc) = arc_of(*a, *m, *b) else { return String::new() };
            let data = [arc.cx, arc.cy, arc.r, arc.a0, arc.sweep].iter().map(|v| exact(*v)).collect::<Vec<_>>().join(" ");
            format!("<path d=\"{}\" data-arc=\"{}\"{}/>", arc_path(&arc), data, stroke(it))
        }
        Draw::Table(t) => {
            let [w, h] = table_size(t);
            let mut body = format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}/>", f(t.x), f(t.y), f(w), f(h), stroke(it));
            let mut x = t.x;
            for cw in t.cols.iter().take(t.cols.len().saturating_sub(1)) {
                x += cw;
                body.push_str(&line_svg([x, t.y], [x, t.y + h], it));
            }
            let mut y = t.y;
            for rh in t.rows.iter().take(t.rows.len().saturating_sub(1)) {
                y += rh;
                body.push_str(&line_svg([t.x, y], [t.x + w, y], it));
            }
            for (r, row) in t.cells.iter().enumerate() {
                for c in 0..row.len() {
                    body.push_str(&cell_svg(t, r, c, text_mm));
                }
            }
            body
        }
    };
    format!("<g data-draw=\"{}\" data-kind=\"{}\" data-pen=\"{}\">{}</g>", esc(it.id()), it.kind(), js::num_str(it.pen()), body)
}
/// `drawnSvg(items, textMm)`.
pub fn drawn_svg(items: &[Draw], text_mm: f64) -> String {
    items.iter().map(|it| item_svg(it, text_mm)).collect()
}
