//! plot-tile-grid.js (CadCraft 0.17.0, MW.61): the page grid of a drawing printed at full size, and what is printed over each
//! page. Plain numbers in, plain line, arc, text and fill items out. Millimetres throughout. A paper box is a [`PaperBox`].

use cc_cad::js;

use crate::geom::Prim;

pub const MAX_PAGES: f64 = 200.0;
pub const DEFAULT_OVERLAP: f64 = 10.0;
/// mm: room for the labels, the marks and the ruler outside the trim box.
pub const TILE_MARGIN: f64 = 10.0;
const EPS: f64 = 1e-9;
const RULER_MM: f64 = 100.0;

/// Row letters: 0 gives A, 25 gives Z, 26 gives AA.
pub fn row_letter(r: f64) -> String {
    let mut s = String::new();
    let mut n = r;
    while n >= 0.0 {
        let c = char::from_u32(65 + (n % 26.0) as u32).unwrap_or('?');
        s.insert(0, c);
        n = (n / 26.0).floor() - 1.0;
    }
    s
}

/// A box `x0 y0 x1 y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// Does the segment meet the box (inclusive)? Liang-Barsky.
pub fn segment_meets_box(x1: f64, y1: f64, x2: f64, y2: f64, b: &TBox) -> bool {
    let (mut t0, mut t1) = (0.0, 1.0);
    let (dx, dy) = (x2 - x1, y2 - y1);
    for (p, q) in [(-dx, x1 - b.x0 + EPS), (dx, b.x1 - x1 + EPS), (-dy, y1 - b.y0 + EPS), (dy, b.y1 - y1 + EPS)] {
        if p.abs() < 1e-15 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return false;
            }
            if r > t0 {
                t0 = r;
            }
        } else {
            if r < t0 {
                return false;
            }
            if r < t1 {
                t1 = r;
            }
        }
    }
    true
}

/// Margins `{ left, bottom, right, top }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}
impl Default for Margins {
    fn default() -> Margins {
        Margins { left: TILE_MARGIN, bottom: TILE_MARGIN, right: TILE_MARGIN, top: TILE_MARGIN }
    }
}
/// `{ W, H, ml, mb, mr, mt, pw, ph }`: the paper box of a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperBox {
    pub w: f64,
    pub h: f64,
    pub ml: f64,
    pub mb: f64,
    pub mr: f64,
    pub mt: f64,
    pub pw: f64,
    pub ph: f64,
}
/// `boxFor(W, H, mg)`: the paper box of a W x H mm sheet.
pub fn box_for(w: f64, h: f64, mg: Margins) -> PaperBox {
    PaperBox { w, h, ml: mg.left, mb: mg.bottom, mr: mg.right, mt: mg.top, pw: w - mg.left - mg.right, ph: h - mg.bottom - mg.top }
}

/// What is drawn: a segment or a box, in the area's mm, lower left at 0,0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileItem {
    Seg { x1: f64, y1: f64, x2: f64, y2: f64 },
    Box { x0: f64, y0: f64, x1: f64, y1: f64 },
}
fn meets(it: &TileItem, b: &TBox) -> bool {
    match *it {
        TileItem::Seg { x1, y1, x2, y2 } => {
            if js::max(x1, x2) < b.x0 - EPS || js::min(x1, x2) > b.x1 + EPS || js::max(y1, y2) < b.y0 - EPS || js::min(y1, y2) > b.y1 + EPS
            {
                return false;
            }
            segment_meets_box(x1, y1, x2, y2, b)
        }
        TileItem::Box { x0, y0, x1, y1 } => !(x1 < b.x0 - EPS || x0 > b.x1 + EPS || y1 < b.y0 - EPS || y0 > b.y1 + EPS),
    }
}

/// `{ overlap, skipEmpty, items, unknown }` of `tileGrid`.
#[derive(Clone, Debug)]
pub struct GridOpts<'a> {
    pub overlap: f64,
    pub skip_empty: bool,
    pub items: Option<&'a [TileItem]>,
    pub unknown: bool,
}
impl Default for GridOpts<'_> {
    fn default() -> Self {
        GridOpts { overlap: DEFAULT_OVERLAP, skip_empty: false, items: None, unknown: false }
    }
}
/// A page of the grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub col: f64,
    pub row: f64,
    pub label: String,
    pub bx: TBox,
    pub empty: bool,
}
/// The grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cols: f64,
    pub rows: f64,
    pub count: f64,
    pub overlap: f64,
    pub paper: PaperBox,
    pub area: (f64, f64),
    pub pages: Vec<Page>,
    pub kept: Vec<Page>,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub too_many: bool,
    pub step: (f64, f64),
}
fn round6(v: f64) -> f64 {
    js::round(v * 1e6) / 1e6
}
fn add_set(s: &mut Vec<f64>, v: f64) {
    if !s.iter().any(|x| *x == v || (x.is_nan() && v.is_nan())) {
        s.push(v);
    }
}
/// `tileGrid(area, paper, opts)`: `area` is (w, h) in mm.
pub fn tile_grid(area: (f64, f64), pb: &PaperBox, o: &GridOpts<'_>) -> Grid {
    let aw = js::max(area.0, 1e-9);
    let ah = js::max(area.1, 1e-9);
    let ov0 = if o.overlap == 0.0 || o.overlap.is_nan() { 0.0 } else { o.overlap };
    let ov = js::max(0.0, js::min(ov0, js::min(pb.pw, pb.ph) / 2.0));
    let (sx, sy) = (pb.pw - ov, pb.ph - ov);
    let cols = if aw <= pb.pw + EPS { 1.0 } else { ((aw - ov) / sx - 1e-9).ceil() };
    let rows = if ah <= pb.ph + EPS { 1.0 } else { ((ah - ov) / sy - 1e-9).ceil() };
    let count = cols * rows;
    let mut grid = Grid {
        cols,
        rows,
        count,
        overlap: ov,
        paper: *pb,
        area: (aw, ah),
        pages: Vec::new(),
        kept: Vec::new(),
        xs: Vec::new(),
        ys: Vec::new(),
        too_many: count > MAX_PAGES,
        step: (sx, sy),
    };
    if count > 10000.0 {
        return grid;
    }
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    let mut r = 0.0;
    while r < rows {
        let mut c = 0.0;
        while c < cols {
            let x0 = c * sx;
            let x1 = js::min(x0 + pb.pw, aw);
            let y1 = ah - r * sy;
            let y0 = js::max(y1 - pb.ph, 0.0);
            let bx = TBox { x0, y0, x1, y1 };
            add_set(&mut xs, round6(x0));
            add_set(&mut xs, round6(x1));
            add_set(&mut ys, round6(y0));
            add_set(&mut ys, round6(y1));
            let empty = match o.items {
                Some(items) if !o.unknown => !items.iter().any(|it| meets(it, &bx)),
                _ => false,
            };
            grid.pages.push(Page { col: c, row: r, label: format!("{}{}", row_letter(r), c + 1.0), bx, empty });
            c += 1.0;
        }
        r += 1.0;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    grid.xs = xs;
    grid.ys = ys;
    grid.kept = if o.skip_empty { grid.pages.iter().filter(|p| !p.empty).cloned().collect() } else { grid.pages.clone() };
    if grid.kept.is_empty()
        && let Some(p) = grid.pages.first()
    {
        grid.kept = vec![p.clone()];
    }
    grid.too_many = grid.kept.len() as f64 > MAX_PAGES;
    grid
}

/// A dashed line as short segments.
fn dash(x1: f64, y1: f64, x2: f64, y2: f64) -> Vec<Prim> {
    let (on, off) = (3.0, 2.0);
    let len = js::hypot(x2 - x1, y2 - y1);
    let mut out = Vec::new();
    if len < 1e-9 {
        return out;
    }
    let (ux, uy) = ((x2 - x1) / len, (y2 - y1) / len);
    let mut d = 0.0;
    while d < len - 1e-9 {
        let e = js::min(d + on, len);
        out.push(Prim::l(x1 + ux * d, y1 + uy * d, x1 + ux * e, y1 + uy * e));
        d += on + off;
    }
    out
}

/// A stroke of the marks view (colour black, alpha 1).
#[derive(Clone, Debug)]
pub struct MarkStroke {
    pub lw: f64,
    pub prims: Vec<Prim>,
}
/// A text of the marks view (black, alpha 1, rot 0, baseline, width factor 1).
#[derive(Clone, Debug, PartialEq)]
pub struct MarkText {
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub s: String,
}
/// The view `tileMarks` makes: no clip, no pictures, no masks, no points; fills are black loops with alpha 1.
#[derive(Clone, Debug, Default)]
pub struct MarksView {
    pub fills: Vec<Vec<Vec<f64>>>,
    pub strokes: Vec<MarkStroke>,
    pub texts: Vec<MarkText>,
}
/// `words.page(label, k, n)`.
pub type PageWords = dyn Fn(&str, usize, usize) -> String;
/// `{ index, words }` of `tileMarks`.
#[derive(Default)]
pub struct MarkOpts<'a> {
    pub index: usize,
    /// `words.page(label, k, n)`
    pub page: Option<&'a PageWords>,
    /// `words.ruler`
    pub ruler: Option<&'a str>,
}

/// `tileMarks(page, grid, opts)`: what is printed over a page: dashed trim lines at the box edges, a registration mark at every
/// crossing of the grid's trim lines inside the box, the page's label and "page k of n" outside the trim box, and on the first
/// page a 100 mm ruler with 10 mm ticks and a map of the grid with the empty pages hatched.
pub fn tile_marks(page: &Page, grid: &Grid, o: &MarkOpts<'_>) -> MarksView {
    let pb = &grid.paper;
    let b = &page.bx;
    let top = pb.h - pb.mt;
    let left = pb.ml;
    let px = |x: f64| left + (x - b.x0);
    let py = |y: f64| top - (b.y1 - y);
    let mut thin: Vec<Prim> = Vec::new();
    let mut marks: Vec<Prim> = Vec::new();
    let mut texts: Vec<MarkText> = Vec::new();
    let mut fills: Vec<Vec<Vec<f64>>> = Vec::new();
    let (l, r, t, bt) = (px(b.x0), px(b.x1), py(b.y1), py(b.y0));
    thin.extend(dash(l, t, r, t));
    thin.extend(dash(r, t, r, bt));
    thin.extend(dash(r, bt, l, bt));
    thin.extend(dash(l, bt, l, t));
    for x in &grid.xs {
        for y in &grid.ys {
            if *x < b.x0 - 1e-6 || *x > b.x1 + 1e-6 || *y < b.y0 - 1e-6 || *y > b.y1 + 1e-6 {
                continue;
            }
            let (cx, cy, rad) = (px(*x), py(*y), 2.5);
            for q in 0..4 {
                let q = f64::from(q);
                marks.push(Prim::a(cx, cy, rad, q * std::f64::consts::PI / 2.0, (q + 1.0) * std::f64::consts::PI / 2.0));
            }
            marks.push(Prim::l(cx - 3.5, cy, cx + 3.5, cy));
            marks.push(Prim::l(cx, cy - 3.5, cx, cy + 3.5));
        }
    }
    let n = grid.kept.len();
    let k = o.index + 1;
    let label = match o.page {
        Some(f) => f(&page.label, k, n),
        None => format!("{}   page {} of {}", page.label, k, n),
    };
    texts.push(MarkText { x: left + 6.0, y: pb.h - js::max(2.5, pb.mt / 2.0 - 1.0), h: 2.5, s: label });
    let mut ink: Vec<Prim> = Vec::new();
    if o.index == 0 {
        let ry = js::max(1.5, pb.mb - 4.0);
        let rx = left + 8.0;
        ink.push(Prim::l(rx, ry, rx + RULER_MM, ry));
        for i in 0..=10 {
            let x = rx + f64::from(i) * 10.0;
            let h = if i == 0 || i == 10 {
                3.0
            } else if i == 5 {
                2.5
            } else {
                2.0
            };
            ink.push(Prim::l(x, ry, x, ry + h));
        }
        texts.push(MarkText {
            x: rx + RULER_MM + 3.0,
            y: ry - 0.5,
            h: 2.5,
            s: o.ruler.filter(|s| !s.is_empty()).unwrap_or("100 mm").to_string(),
        });
        if grid.pages.len() > 1 {
            // the map: one cell per page, row A on top, empty pages hatched, this page filled
            let c = js::min(js::min(3.0, (pb.mb - 3.0) / grid.rows), 60.0 / grid.cols);
            let mx = pb.w - pb.mr - 4.0 - grid.cols * c;
            let my = 1.5;
            for pg in &grid.pages {
                let x = mx + pg.col * c;
                let y = my + (grid.rows - 1.0 - pg.row) * c;
                thin.push(Prim::l(x, y, x + c, y));
                thin.push(Prim::l(x + c, y, x + c, y + c));
                thin.push(Prim::l(x + c, y + c, x, y + c));
                thin.push(Prim::l(x, y + c, x, y));
                if pg.col == page.col && pg.row == page.row {
                    fills.push(vec![vec![x, y, x + c, y, x + c, y + c, x, y + c]]);
                } else if pg.empty {
                    let mut t = c / 3.0;
                    while t < 2.0 * c - 1e-9 {
                        thin.push(Prim::l(js::min(t, c) + x, js::max(0.0, t - c) + y, js::max(0.0, t - c) + x, js::min(t, c) + y));
                        t += c / 3.0;
                    }
                }
            }
        }
    }
    let strokes: Vec<MarkStroke> =
        [MarkStroke { lw: 0.1, prims: thin }, MarkStroke { lw: 0.2, prims: marks }, MarkStroke { lw: 0.25, prims: ink }]
            .into_iter()
            .filter(|s| !s.prims.is_empty())
            .collect();
    MarksView { fills, strokes, texts }
}
