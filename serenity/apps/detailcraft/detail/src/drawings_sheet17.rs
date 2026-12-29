//! The sheet builder of drawings.js of DetailCraft 0.17.0 (`sheetBuilder()`): the display list with its dimension tracker (a dimension's pieces carry
//! its number and what it measures), `dimH`/`dimV`/`chainH`/`chainV`, the rows of dimrows.js, labels with leader lines (`labelFree`), `marksAt`, and the
//! weld symbol with its groove (CJP / PJP), both-sides fillet, PENDING, tail, reach and lift. `drawings.rs` keeps the 0.16 builder: nothing there calls this.
//!
//! The JS keeps the sheet being drawn on in module globals (`SHEET`, `AREA`); here they are [`Sheet17`], a field of the builder.

use crate::dim_adjust::{Tracker, dim_rec, sig_of};
use crate::dim_style::{dim_style, spread as far};
use crate::dimrows::Draw;
use crate::display::{Pen, To};
use crate::drawings::BoxP;
use crate::drawings_017::wsz;
use crate::i18n::t;
use crate::js::{Obj, atan2, cos, hypot, jnum, max, max_of, min, min_of, num_to_string, round, sin, to_number, truthy};
use crate::paper::paper_of;
use crate::pdf::text_width;
use crate::sheet_units::{len_text, tenth_text, unit_text};
use crate::sideblock::with_strip;
use serde_json::{Map, Value};
use std::f64::consts::PI;

/// The drawing area above the title block band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area17 {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}
/// `SHEET` and `AREA` of drawings.js: the sheet being drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet17 {
    pub w: f64,
    pub h: f64,
    pub k: f64,
    /// the width a title block down the side takes, outside `w`
    pub strip: f64,
    pub area: Area17,
}
impl Sheet17 {
    /// `usePaper(key, block)`.
    pub fn use_paper(key: &str, block: &str) -> Sheet17 {
        let p = paper_of(key);
        let s = with_strip(p.w, p.h, block);
        Sheet17 {
            w: s.w,
            h: s.h,
            k: p.k,
            strip: s.strip,
            area: Area17 { x0: 15.0, x1: s.w - 15.0, y0: if s.strip != 0.0 { 16.0 } else { 58.0 }, y1: s.h - 27.0 },
        }
    }
}

/// `STYLE`.
pub mod style {
    use crate::display::Pen;
    pub fn outline() -> Pen {
        Pen::new(0.35)
    }
    pub fn thick() -> Pen {
        Pen::new(0.5)
    }
    pub fn thin() -> Pen {
        Pen::new(0.18)
    }
    pub fn hidden() -> Pen {
        Pen::dashed(0.18, &[1.5, 1.0])
    }
    pub fn center() -> Pen {
        Pen::dashed(0.13, &[4.0, 1.0, 0.6, 1.0])
    }
    pub fn grid() -> Pen {
        Pen::dashed(0.18, &[8.0, 1.5, 1.0, 1.5])
    }
    pub fn footing() -> Pen {
        Pen::dashed(0.18, &[2.0, 1.2])
    }
    pub fn level() -> Pen {
        Pen::dashed(0.18, &[5.0, 1.5])
    }
}

/// One item of the 0.17 display list.
#[derive(Clone, Debug, PartialEq)]
pub enum Item17 {
    Path { pts: Vec<[f64; 2]>, w: f64, dash: Option<Vec<f64>>, closed: bool, fill: bool, dim: Option<usize>, dim_rec: Option<Value> },
    Circle { c: [f64; 2], r: f64, w: f64, dash: Option<Vec<f64>>, fill: bool },
    Text { s: String, x: f64, y: f64, h: f64, align: &'static str, rot: f64, bold: bool, dim: Option<usize>, dim_row: Option<Value> },
}
fn pts_json(p: &[[f64; 2]]) -> Value {
    Value::Array(p.iter().map(|q| Value::Array(vec![jnum(q[0]), jnum(q[1])])).collect())
}
fn dash_json(d: &Option<Vec<f64>>) -> Value {
    d.as_ref().map_or(Value::Null, |v| Value::Array(v.iter().map(|x| jnum(*x)).collect()))
}
impl Item17 {
    /// The item as the JS has it.
    pub fn j(&self) -> Value {
        match self {
            Item17::Path { pts, w, dash, closed, fill, dim, dim_rec } => {
                let mut o = Obj::new()
                    .set("k", "path")
                    .set("pts", pts_json(pts))
                    .set("w", *w)
                    .set("dash", dash_json(dash))
                    .set("closed", *closed)
                    .set("fill", *fill)
                    .done();
                if let (Some(m), Some(d)) = (o.as_object_mut(), dim) {
                    m.insert("dim".into(), jnum(*d as f64));
                }
                if let (Some(m), Some(d)) = (o.as_object_mut(), dim_rec) {
                    m.insert("dimRec".into(), d.clone());
                }
                o
            }
            Item17::Circle { c, r, w, dash, fill } => Obj::new()
                .set("k", "circle")
                .set("c", pts_json(&[*c]).as_array().and_then(|a| a.first().cloned()).unwrap_or(Value::Null))
                .set("r", *r)
                .set("w", *w)
                .set("dash", dash_json(dash))
                .set("fill", *fill)
                .done(),
            Item17::Text { s, x, y, h, align, rot, bold, dim, dim_row } => {
                let mut o = Obj::new()
                    .set("k", "text")
                    .set("s", s.as_str())
                    .set("x", *x)
                    .set("y", *y)
                    .set("h", *h)
                    .set("align", *align)
                    .set("rot", *rot)
                    .set("bold", *bold)
                    .done();
                if let (Some(m), Some(d)) = (o.as_object_mut(), dim) {
                    m.insert("dim".into(), jnum(*d as f64));
                }
                if let (Some(m), Some(d)) = (o.as_object_mut(), dim_row) {
                    m.insert("dimRow".into(), d.clone());
                }
                o
            }
        }
    }
}

/// The options `P` takes: `{ w, dash, closed, fill, dim, dimRec }`.
#[derive(Clone, Debug, Default)]
pub struct PO {
    pub w: Option<f64>,
    pub dash: Option<Vec<f64>>,
    pub closed: bool,
    pub fill: bool,
    pub dim: Option<usize>,
    pub dim_rec: Option<Value>,
}
impl PO {
    pub fn pen(p: &Pen) -> PO {
        PO { w: Some(p.w), dash: p.dash.clone(), ..PO::default() }
    }
    pub fn w(w: f64) -> PO {
        PO { w: Some(w), ..PO::default() }
    }
    pub fn closed(mut self) -> PO {
        self.closed = true;
        self
    }
    pub fn filled(mut self) -> PO {
        self.fill = true;
        self
    }
}
/// The options `T` takes besides `align`, `rot` and `bold`: `{ dim, dimRow }`.
#[derive(Clone, Debug, Default)]
pub struct TX {
    pub dim: Option<usize>,
    pub dim_row: Option<Value>,
}

/// A region (where a part or footing is drawn), for revision clouds.
#[derive(Clone, Debug, PartialEq)]
pub struct Region17 {
    pub key: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// What a groove weld symbol is told: `{ angle, root, bar | double }` (cjp), `{ angle, root, depth, throat, double }` (pjp).
fn num(g: &Value, k: &str) -> f64 {
    g.get(k).map_or(f64::NAN, to_number)
}
fn has(g: &Value, k: &str) -> bool {
    truthy(g.get(k))
}

/// The options of `weldSymbol`.
#[derive(Clone, Debug)]
pub struct WeldOpts {
    pub all_around: bool,
    pub both: bool,
    pub pending: bool,
    pub tail: String,
    pub cjp: Option<Value>,
    pub pjp: Option<Value>,
    pub reach: f64,
    pub lift: f64,
    pub dir: f64,
}
impl Default for WeldOpts {
    fn default() -> WeldOpts {
        WeldOpts {
            all_around: false,
            both: false,
            pending: false,
            tail: String::new(),
            cjp: None,
            pjp: None,
            reach: 5.0,
            lift: 0.0,
            dir: 1.0,
        }
    }
}

const LEADER_NEAR: f64 = 20.0;
const LEADER_MAX: f64 = 40.0;
const CELL: f64 = 20.0;

/// `fmt(v)`.
fn fmt(v: f64) -> String {
    num_to_string(round(v))
}

/// `textBox(s, x, y, h, o)`: the paper box of a text item, padded 0.4 mm.
pub fn text_box(s: &str, x: f64, y: f64, h: f64, o: To) -> BoxP {
    let w = text_width(s, h, o.bold);
    let a = if o.rot == 0.0 || o.rot.is_nan() { 0.0 } else { o.rot };
    let (c, sn) = (cos(a), sin(a));
    let dx = match o.align {
        "center" => -w / 2.0,
        "right" => -w,
        _ => 0.0,
    };
    let pts: Vec<[f64; 2]> = [[dx, -0.25 * h], [dx + w, -0.25 * h], [dx + w, h], [dx, h]]
        .iter()
        .map(|&[u, v]| [x + u * c - v * sn, y + u * sn + v * c])
        .collect();
    BoxP {
        x0: min_of(pts.iter().map(|p| p[0])) - 0.4,
        x1: max_of(pts.iter().map(|p| p[0])) + 0.4,
        y0: min_of(pts.iter().map(|p| p[1])) - 0.4,
        y1: max_of(pts.iter().map(|p| p[1])) + 0.4,
    }
}
/// `overlap(a, b)`.
pub fn overlap(a: &BoxP, b: &BoxP) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}
/// `crossesBox(p, q, b)`: true when the segment p–q meets the box.
pub fn crosses_box(p: [f64; 2], q: [f64; 2], b: &BoxP) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (v, d, lo, hi) in [(p[0], q[0] - p[0], b.x0, b.x1), (p[1], q[1] - p[1], b.y0, b.y1)] {
        if d.abs() < 1e-9 {
            if v <= lo || v >= hi {
                return false;
            }
            continue;
        }
        let m = (lo - v) / d;
        let n = (hi - v) / d;
        t0 = max(t0, min(m, n));
        t1 = min(t1, max(m, n));
    }
    t1 > t0
}

/// A label spot for a leader: where the label goes, its text options, the leader's two ends and its length.
#[derive(Clone, Copy, Debug)]
pub struct Leader17 {
    pub x: f64,
    pub y: f64,
    pub o: To,
    pub at: [f64; 2],
    pub end: [f64; 2],
    pub r: f64,
}

/// `sheetBuilder()`.
pub struct S17 {
    pub sheet: Sheet17,
    pub items: Vec<Item17>,
    /// `{ dir, value, view, ...extra }` of each dimension figure
    pub dims: Vec<Value>,
    pub labels: Vec<String>,
    pub regions: Vec<Region17>,
    pub track: Tracker,
    pub taken: Vec<BoxP>,
    /// what `weldSymbol` drew, as `sheet.welds` lists them
    pub welds: Vec<Value>,
    /// the items `S.items[k].ref = true` marks
    pub refd: std::collections::BTreeSet<usize>,
    n_dim: usize,
}

impl S17 {
    pub fn new(sheet: Sheet17) -> S17 {
        S17 {
            sheet,
            items: Vec::new(),
            dims: Vec::new(),
            labels: Vec::new(),
            regions: Vec::new(),
            track: Tracker::new(),
            taken: Vec::new(),
            welds: Vec::new(),
            refd: Default::default(),
            n_dim: 0,
        }
    }
    /// The display list as the JS has it (the items marked `ref` carry it).
    pub fn items_json(&self) -> Vec<Value> {
        self.items
            .iter()
            .enumerate()
            .map(|(k, it)| {
                let mut j = it.j();
                if let (true, Some(m)) = (self.refd.contains(&k), j.as_object_mut()) {
                    m.insert("ref".into(), Value::Bool(true));
                }
                j
            })
            .collect()
    }
    /// `track.begin(view, dir, from, sig)`.
    pub fn begin(&mut self, view: &str, dir: &str, from: f64, sig: &str) {
        self.track.begin(view, dir, from, sig, self.items.len(), self.dims.len());
    }
    /// `track.end()`.
    pub fn end(&mut self) {
        self.track.end(self.items.len(), self.dims.len());
    }
    /// `region(key, pts)`: where a part or footing is drawn (paper points).
    pub fn region(&mut self, key: &str, pts: &[[f64; 2]]) {
        if pts.is_empty() {
            return;
        }
        self.regions.push(Region17 {
            key: key.to_string(),
            x0: min_of(pts.iter().map(|q| q[0])),
            y0: min_of(pts.iter().map(|q| q[1])),
            x1: max_of(pts.iter().map(|q| q[0])),
            y1: max_of(pts.iter().map(|q| q[1])),
        });
    }
    /// `P(pts, o)`.
    pub fn p(&mut self, pts: Vec<[f64; 2]>, o: PO) {
        if pts.len() >= 2 {
            self.items.push(Item17::Path {
                pts,
                w: o.w.unwrap_or(0.35),
                dash: o.dash,
                closed: o.closed,
                fill: o.fill,
                dim: o.dim,
                dim_rec: o.dim_rec,
            });
        }
    }
    /// `T(s, x, y, h, o)`.
    pub fn t(&mut self, s: &str, x: f64, y: f64, h: f64, o: To, x2: TX) {
        self.items.push(Item17::Text {
            s: unit_text(s),
            x,
            y,
            h,
            align: if o.align.is_empty() { "left" } else { o.align },
            rot: if o.rot.is_nan() { 0.0 } else { o.rot },
            bold: o.bold,
            dim: x2.dim,
            dim_row: x2.dim_row,
        });
    }
    /// `C(c, r, o)`.
    pub fn c(&mut self, c: [f64; 2], r: f64, w: f64, fill: bool) {
        self.items.push(Item17::Circle { c, r, w, dash: None, fill });
    }
    /// `rect(x0, y0, x1, y1, o)`.
    pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, pen: &Pen) {
        self.p(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], PO::pen(pen).closed());
    }
    /// `open(b)`: is this box on the sheet, under its heading, and off everything placed before?
    pub fn open(&self, b: &BoxP) -> bool {
        self.on_sheet(b) && !self.taken.iter().any(|t| overlap(t, b))
    }
    /// `onSheet(b)`: inside the frame and under the sheet's heading.
    pub fn on_sheet(&self, b: &BoxP) -> bool {
        b.x0 > 11.0 && b.x1 < self.sheet.w - 11.0 && b.y1 < self.sheet.h - 26.0
    }
    /// `dimH(x1, x2, y, from, value, view, out, avoid)`.
    #[allow(clippy::too_many_arguments)]
    pub fn dim_h(&mut self, x1: f64, x2: f64, y: f64, from: f64, value: f64, view: &str, out: f64, mut avoid: Option<&mut Vec<BoxP>>) {
        self.begin(view, "h", from, &format!("d{}", sig_of(&[value])));
        let sg = if y < from { -1.0 } else { 1.0 };
        self.n_dim += 1;
        let dim = self.n_dim;
        let thin = PO { dim: Some(dim), ..PO::pen(&style::thin()) };
        self.p(vec![[x1, from], [x1, y + sg * 1.5]], thin.clone());
        self.p(vec![[x2, from], [x2, y + sg * 1.5]], thin.clone());
        self.p(vec![[x1, y], [x2, y]], PO { dim_rec: Some(dim_rec("h", from, value, x2 - x1)), ..thin });
        for x in [x1, x2] {
            self.p(vec![[x - 0.9, y - 0.9], [x + 0.9, y + 0.9]], PO { dim: Some(dim), ..PO::w(0.35) });
        }
        let h = dim_style().h;
        let label = len_text(value);
        let tw = text_width(&label, h, false);
        let fits = (x2 - x1).abs() >= tw + 1.0;
        let tx = if fits || out == 0.0 {
            (x1 + x2) / 2.0
        } else if out < 0.0 {
            min(x1, x2) - tw / 2.0 - 1.2
        } else {
            max(x1, x2) + tw / 2.0 + 1.2
        };
        let mut ty = y + if fits || out != 0.0 { far(0.8) } else { -far(3.2) };
        if let Some(av) = avoid.as_mut() {
            let mut i = 0;
            while i < 3 && av.iter().any(|b| overlap(b, &text_box(&label, tx, ty, h, To::center()))) {
                ty += sg * far(2.8);
                i += 1;
            }
            av.push(text_box(&label, tx, ty, h, To::center()));
        }
        self.t(&label, tx, ty, h, To::center(), TX { dim: Some(dim), dim_row: None });
        self.push_dim("h", value, view);
        self.end();
    }
    fn push_dim(&mut self, dir: &str, value: f64, view: &str) {
        self.dims.push(Obj::new().set("dir", dir).set("value", round(value)).set("view", view).done());
    }
    /// `dimV(y1, y2, x, from, value, view, out, avoid)`.
    #[allow(clippy::too_many_arguments)]
    pub fn dim_v(&mut self, y1: f64, y2: f64, x: f64, from: f64, value: f64, view: &str, out: f64, mut avoid: Option<&mut Vec<BoxP>>) {
        self.begin(view, "v", from, &format!("d{}", sig_of(&[value])));
        let sg = if x < from { -1.0 } else { 1.0 };
        self.n_dim += 1;
        let dim = self.n_dim;
        let thin = PO { dim: Some(dim), ..PO::pen(&style::thin()) };
        self.p(vec![[from, y1], [x + sg * 1.5, y1]], thin.clone());
        self.p(vec![[from, y2], [x + sg * 1.5, y2]], thin.clone());
        self.p(vec![[x, y1], [x, y2]], PO { dim_rec: Some(dim_rec("v", from, value, y2 - y1)), ..thin });
        for y in [y1, y2] {
            self.p(vec![[x - 0.9, y - 0.9], [x + 0.9, y + 0.9]], PO { dim: Some(dim), ..PO::w(0.35) });
        }
        let h = dim_style().h;
        let label = len_text(value);
        let tw = text_width(&label, h, false);
        let fits = (y2 - y1).abs() >= tw + 1.0;
        let ty = if fits || out == 0.0 {
            (y1 + y2) / 2.0
        } else if out < 0.0 {
            min(y1, y2) - tw / 2.0 - 1.2
        } else {
            max(y1, y2) + tw / 2.0 + 1.2
        };
        let mut tx = x - far(0.8);
        let o = To::center().rot(PI / 2.0);
        if let Some(av) = avoid.as_mut() {
            let mut i = 0;
            while i < 3 && av.iter().any(|b| overlap(b, &text_box(&label, tx, ty, h, o))) {
                tx += sg * far(2.8);
                i += 1;
            }
            av.push(text_box(&label, tx, ty, h, o));
        }
        self.t(&label, tx, ty, h, o, TX { dim: Some(dim), dim_row: None });
        self.push_dim("v", value, view);
        self.end();
    }
    /// `chainH(vals, X, y, from, step, view)`: a chain of horizontal dimensions through model positions `vals` (sorted), mapped by `X`, plus the overall.
    pub fn chain_h(&mut self, vals: &[f64], xf: &dyn Fn(f64) -> f64, y: f64, from: f64, step: f64, view: &str) {
        if vals.len() < 2 {
            return;
        }
        self.begin(view, "h", from, &format!("c{}", sig_of(vals)));
        let (first, last) = (vals.first().copied().unwrap_or(f64::NAN), vals.last().copied().unwrap_or(f64::NAN));
        let mid = (first + last) / 2.0;
        let mut avoid = Vec::new();
        if vals.len() > 2 {
            for w in vals.windows(2) {
                let (Some(&a), Some(&b)) = (w.first(), w.get(1)) else { continue };
                self.dim_h(xf(a), xf(b), y, from, b - a, view, if (a + b) / 2.0 < mid { -1.0 } else { 1.0 }, Some(&mut avoid));
            }
        }
        self.dim_h(xf(first), xf(last), if vals.len() > 2 { y + step } else { y }, from, last - first, view, 0.0, None);
        self.end();
    }
    /// `chainV(vals, Y, x, from, step, view)`.
    pub fn chain_v(&mut self, vals: &[f64], yf: &dyn Fn(f64) -> f64, x: f64, from: f64, step: f64, view: &str) {
        if vals.len() < 2 {
            return;
        }
        self.begin(view, "v", from, &format!("c{}", sig_of(vals)));
        let (first, last) = (vals.first().copied().unwrap_or(f64::NAN), vals.last().copied().unwrap_or(f64::NAN));
        let mid = (first + last) / 2.0;
        let mut avoid = Vec::new();
        if vals.len() > 2 {
            for w in vals.windows(2) {
                let (Some(&a), Some(&b)) = (w.first(), w.get(1)) else { continue };
                self.dim_v(yf(a), yf(b), x, from, b - a, view, if (a + b) / 2.0 < mid { -1.0 } else { 1.0 }, Some(&mut avoid));
            }
        }
        self.dim_v(yf(first), yf(last), if vals.len() > 2 { x + step } else { x }, from, last - first, view, 0.0, None);
        self.end();
    }
    /// `row(dir, view)`: what a row of dimrows.js draws with, its figures counted in `view`.
    pub fn row<'a>(&'a mut self, dir: &'static str, view: &'a str) -> Row17<'a> {
        Row17 { s: self, dir, view }
    }
    /// `label(s, x, y, h, o)`.
    pub fn label(&mut self, s: &str, x: f64, y: f64, h: f64, o: To) {
        self.t(s, x, y, h, o, TX::default());
        self.labels.push(s.to_string());
        self.taken.push(text_box(s, x, y, h, o));
    }
    /// `labelFree(s, cands, h, at)`: the first candidate clear of the labels placed before and of the lines drawn; with none, and `at`, the nearest clear
    /// place with a leader line to one of its points (within LEADER_NEAR, or LEADER_MAX when every candidate is on another label).
    pub fn label_free(&mut self, s: &str, cands: &[(f64, f64, To)], h: f64, at: Option<&[[f64; 2]]>) {
        let open: Vec<(f64, f64, To)> = cands
            .iter()
            .copied()
            .filter(|&(x, y, o)| {
                let b = text_box(s, x, y, h, o);
                !self.taken.iter().any(|t| overlap(t, &b))
            })
            .collect();
        let free = open.iter().copied().find(|&(x, y, o)| !self.lines_at(s, x, y, h, o, 0.0));
        let led = if free.is_none() {
            at.and_then(|at| {
                if open.is_empty() {
                    self.leader_spot(s, h, at, true, LEADER_MAX).or_else(|| self.leader_spot(s, h, at, false, LEADER_MAX))
                } else {
                    self.leader_spot(s, h, at, true, LEADER_NEAR)
                }
            })
        } else {
            None
        };
        if let Some(ld) = led {
            self.c(ld.at, 0.4, 0.18, true);
            self.p(vec![ld.at, ld.end], PO::w(0.18));
            self.label(s, ld.x, ld.y, h, ld.o);
            let n = (ld.r / 3.0).ceil();
            let k = |i: f64| -> [f64; 2] { [ld.at[0] + (ld.end[0] - ld.at[0]) * i / n, ld.at[1] + (ld.end[1] - ld.at[1]) * i / n] };
            let mut i = 0.0;
            while i < n {
                let (p, q) = (k(i), k(i + 1.0));
                self.taken.push(BoxP { x0: min(p[0], q[0]), x1: max(p[0], q[0]), y0: min(p[1], q[1]), y1: max(p[1], q[1]) });
                i += 1.0;
            }
            return;
        }
        if let Some((x, y, o)) = free.or_else(|| open.first().copied()).or_else(|| cands.first().copied()) {
            self.label(s, x, y, h, o);
        }
    }
    /// `marksAt(marks, { x, top, y = top, side = 0 }, h, o)`: the marks of what stands at one place, written above y; away from its place a mark gets a leader line.
    #[allow(clippy::too_many_arguments)]
    pub fn marks_at(&mut self, marks: &[String], x: f64, top: f64, y: Option<f64>, side: f64, h: f64, o: To) {
        let y = y.unwrap_or(top);
        let s = marks.join(", ");
        let opt = if o.align.is_empty() { To { align: "center", ..o } } else { o };
        let w = text_width(&s, h, opt.bold);
        let x0 = x + side * (w / 2.0 + 1.0);
        let mut ats: Vec<[f64; 2]> = Vec::new();
        for i in 0..5 {
            for dx in [0.0, 4.0, -4.0, 8.0, -8.0, 12.0, -12.0] {
                ats.push([x0 + dx, y + 2.0 + i as f64 * (h + 1.4)]);
            }
        }
        let [lx, ly] = ats
            .iter()
            .copied()
            .find(|p| self.open(&text_box(&s, p[0], p[1], h, opt)))
            .or_else(|| ats.first().copied())
            .unwrap_or([x0, y + 2.0]);
        if lx != x0 || ly > top + 2.1 {
            let u = ly - 0.6;
            let at = min(max(x, lx - w / 2.0), lx + w / 2.0);
            self.p(vec![[x, top], [at, u]], PO::w(0.18));
            self.p(vec![[lx - w / 2.0, u], [lx + w / 2.0, u]], PO::w(0.18));
        }
        self.t(&s, lx, ly, h, opt, TX::default());
        self.labels.extend(marks.iter().cloned());
        self.taken.push(text_box(&s, lx, ly, h, opt));
    }
    /// `itemsNear(S, x, y, R)`: the line segments and circles drawn so far whose box comes within R of x, y.
    fn items_near(&self, x: f64, y: f64, r: f64) -> Vec<NearItem> {
        let mut out: Vec<NearItem> = Vec::new();
        let hit = |x0: f64, y0: f64, x1: f64, y1: f64| -> bool { x0 <= x + r && x1 >= x - r && y0 <= y + r && y1 >= y - r };
        let _ = CELL;
        for it in &self.items {
            match it {
                Item17::Circle { c, r: rr, .. } => {
                    if hit(c[0] - rr, c[1] - rr, c[0] + rr, c[1] + rr) {
                        out.push(NearItem::Circle { c: *c, r: *rr });
                    }
                }
                Item17::Path { pts, closed, .. } => {
                    let n = pts.len();
                    for i in 0..n {
                        let p = pts[i];
                        let q = if i + 1 < n {
                            Some(pts[i + 1])
                        } else if *closed {
                            pts.first().copied()
                        } else {
                            None
                        };
                        if let Some(q) = q
                            && hit(min(p[0], q[0]), min(p[1], q[1]), max(p[0], q[0]), max(p[1], q[1]))
                        {
                            out.push(NearItem::Line { p, q });
                        }
                    }
                }
                Item17::Text { .. } => {}
            }
        }
        out
    }
    /// `linesAt(S, s, x, y, h, o, pad)`: true when a line or circle of the sheet runs through the letters of a label put at x, y, or within pad mm of them.
    pub fn lines_at(&self, text: &str, x: f64, y: f64, h: f64, o: To, pad: f64) -> bool {
        let w = text_width(text, h, o.bold);
        let a = if o.rot == 0.0 || o.rot.is_nan() { 0.0 } else { o.rot };
        let (c, sn) = (cos(a), sin(a));
        let dx = match o.align {
            "center" => -w / 2.0,
            "right" => -w,
            _ => 0.0,
        };
        let l = |p: [f64; 2]| -> [f64; 2] { [(p[0] - x) * c + (p[1] - y) * sn, (y - p[1]) * -c - (p[0] - x) * sn] };
        let bx = BoxP { x0: dx - pad, x1: dx + w + pad, y0: -pad, y1: 0.72 * h + pad };
        let r = w + h + pad;
        for it in self.items_near(x, y, r) {
            match it {
                NearItem::Circle { c: cc, r: rr } => {
                    let q = l(cc);
                    let near = hypot(max(bx.x0 - q[0], max(0.0, q[0] - bx.x1)), max(bx.y0 - q[1], max(0.0, q[1] - bx.y1)));
                    let far = hypot(max(q[0] - bx.x0, bx.x1 - q[0]), max(q[1] - bx.y0, bx.y1 - q[1]));
                    if near < rr && far > rr {
                        return true;
                    }
                }
                NearItem::Line { p, q } => {
                    if crosses_box(l(p), l(q), &bx) {
                        return true;
                    }
                }
            }
        }
        false
    }
    /// `leaderSpot(S, s, h, ats, clearLines, reach)`: the shortest leader from one of the points `ats` to a place for a label.
    pub fn leader_spot(&self, text: &str, h: f64, ats: &[[f64; 2]], clear_lines: bool, reach: f64) -> Option<Leader17> {
        let far = reach + text_width(text, h, false) + 2.0;
        let taken: Vec<BoxP> = self
            .taken
            .iter()
            .filter(|t| ats.iter().any(|q| t.x0 < q[0] + far && t.x1 > q[0] - far && t.y0 < q[1] + far && t.y1 > q[1] - far))
            .copied()
            .collect();
        let area = self.sheet.area;
        let mut r = 5.0f64;
        while r <= reach {
            for at in ats {
                for i in 0..24 {
                    let a = (i as f64 + 0.5) * PI / 12.0;
                    let end = [at[0] + r * cos(a), at[1] + r * sin(a)];
                    let right = end[0] >= at[0];
                    let x = end[0] + if right { 0.6 } else { -0.6 };
                    let y = end[1] - 0.36 * h;
                    let o = if right { To::left() } else { To::right() };
                    let b = text_box(text, x, y, h, o);
                    if b.x0 < area.x0 || b.x1 > area.x1 || b.y0 < area.y0 || b.y1 > area.y1 {
                        continue;
                    }
                    if taken.iter().any(|t| {
                        overlap(t, &b)
                            || (crosses_box(*at, end, t)
                                && !overlap(t, &BoxP { x0: at[0] - 0.01, x1: at[0] + 0.01, y0: at[1] - 0.01, y1: at[1] + 0.01 }))
                    }) {
                        continue;
                    }
                    if clear_lines && self.lines_at(text, x, y, h, o, 0.7) {
                        continue;
                    }
                    return Some(Leader17 { x, y, o, at: *at, end, r });
                }
            }
            r += 1.5;
        }
        None
    }
    /// `weldSymbol(tip, size, opts)`: an AWS weld symbol with its arrow at tip (paper mm); dir 1 = the reference line runs right, −1 left, the other way or
    /// higher where that spot is taken. A fillet, unless `cjp` or `pjp` says a groove.
    pub fn weld_symbol(&mut self, tip: [f64; 2], size: f64, o: &WeldOpts) {
        let (cjp, pjp) = (o.cjp.as_ref(), o.pjp.as_ref());
        let (reach, lift, want) = (o.reach, o.lift, o.dir);
        let g: Option<&Value> = [cjp, pjp].into_iter().flatten().find(|q| has(q, "angle"));
        let root = match g {
            Some(gv) if cjp.is_some() || num(gv, "root") > 0.0 => tenth_text(num(gv, "root")),
            _ => String::new(),
        };
        let gw = if g.is_some() { max(4.0, (text_width(&root, 1.8, false) + 0.5) * 2.2) } else { 0.0 };
        let se = match pjp {
            Some(p) if has(p, "depth") => {
                format!(
                    "{}({})",
                    tenth_text(num(p, "depth")),
                    if has(p, "throat") { tenth_text(num(p, "throat")) } else { "?".to_string() }
                )
            }
            _ => String::new(),
        };
        let sw = if se.is_empty() { 0.0 } else { text_width(&se, 2.0, false) + 1.0 };
        let fillet = cjp.is_none() && pjp.is_none() && !(o.pending && (size == 0.0 || size.is_nan()));
        let note: String = [
            if cjp.is_some() { "CJP".to_string() } else { String::new() },
            if o.pending { t("sheet.weld.tbd", &[]) } else { String::new() },
            o.tail.clone(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        let double = g.is_some_and(|g| has(g, "double"));
        let run = if g.is_some() {
            10.0 + gw + sw
        } else if fillet {
            14.0
        } else {
            6.0
        };
        let far = reach + run + if note.is_empty() { 0.0 } else { 3.2 + text_width(&note, 2.0, false) };
        let over = if double {
            7.0
        } else if g.is_some() || (o.both && fillet) {
            3.2
        } else if !note.is_empty() {
            2.0
        } else {
            0.5
        };
        let gd = g.is_some();
        let bx = |d: f64, up: f64| -> BoxP {
            BoxP {
                x0: tip[0] + min(d * reach, d * far) - 0.5,
                x1: tip[0] + max(d * reach, d * far) + 0.5,
                y0: tip[1] + up - if gd { 7.0 } else { 3.2 },
                y1: tip[1] + up + over,
            }
        };
        let mut ups: Vec<f64> = if gd { vec![] } else { vec![6.0] };
        ups.extend([9.5, 13.0, 16.5, 20.0]);
        let ways: Vec<(f64, f64)> = ups.iter().flat_map(|u| [(want, u + lift), (-want, u + lift)]).collect();
        let spot = |f: f64, d: f64, u: f64| -> BoxP {
            BoxP { x0: tip[0] + d * reach * f, x1: tip[0] + d * reach * f, y0: tip[1] + u * f, y1: tip[1] + u * f }
        };
        let through =
            |s: &S17, d: f64, u: f64| -> bool { [0.2, 0.4, 0.6, 0.8].iter().any(|f| s.taken.iter().any(|t| overlap(t, &spot(*f, d, u)))) };
        let mut open: Vec<(f64, f64)> = ways.iter().copied().filter(|&(d, u)| self.open(&bx(d, u))).collect();
        if open.is_empty() {
            open = [23.5, 27.0, 30.5, 34.0]
                .iter()
                .flat_map(|u| [(want, u + lift), (-want, u + lift)])
                .filter(|&(d, u)| self.open(&bx(d, u)))
                .collect();
        }
        let (dir, up) = open
            .iter()
            .copied()
            .find(|&(d, u)| !through(self, d, u))
            .or_else(|| open.first().copied())
            .or_else(|| ways.first().copied())
            .unwrap_or((want, 6.0 + lift));
        let (kx, ky) = (tip[0] + dir * reach, tip[1] + up);
        let ll = hypot(kx - tip[0], ky - tip[1]);
        let jog = |f: f64, o: f64| -> [f64; 2] {
            [tip[0] + (kx - tip[0]) * f - (ky - tip[1]) / ll * o, tip[1] + (ky - tip[1]) * f + (kx - tip[0]) / ll * o]
        };
        self.p(if gd { vec![tip, jog(0.84, 0.8), jog(0.7, -0.8), [kx, ky]] } else { vec![tip, [kx, ky]] }, PO::w(0.18));
        let a = atan2(ky - tip[1], kx - tip[0]);
        let (ah, aw) = (1.6, 0.55);
        self.p(
            vec![
                tip,
                [tip[0] + ah * cos(a) - aw * sin(a), tip[1] + ah * sin(a) + aw * cos(a)],
                [tip[0] + ah * cos(a) + aw * sin(a), tip[1] + ah * sin(a) - aw * cos(a)],
            ],
            PO::w(0.18).closed().filled(),
        );
        let rx = kx + dir * run;
        self.p(vec![[kx, ky], [rx, ky]], PO::w(0.18));
        let t0 = min(kx, rx) + 6.0 + sw;
        if let Some(gv) = g {
            let sides: &[f64] = if double { &[-1.0, 1.0] } else { &[-1.0] };
            for &sg in sides {
                self.p(vec![[t0, ky + sg * 4.0], [t0, ky], [t0 + gw, ky + sg * 4.0]], PO::w(0.18));
                self.t(
                    &format!("{}°", fmt(num(gv, "angle"))),
                    t0 + gw / 2.0,
                    if sg < 0.0 { ky - 6.6 } else { ky + 5.0 },
                    2.0,
                    To::center(),
                    TX::default(),
                );
                if !se.is_empty() {
                    self.t(&se, t0 - 0.8, if sg < 0.0 { ky - 2.6 } else { ky + 0.8 }, 2.0, To::right(), TX::default());
                }
            }
            if !root.is_empty() {
                self.t(&root, t0 + 0.4, ky - 3.8, 1.8, To::left(), TX::default());
            }
            if cjp.is_some() && !double && has(gv, "bar") {
                self.p(vec![[t0, ky], [t0, ky + 1.5], [t0 + gw, ky + 1.5], [t0 + gw, ky]], PO::w(0.18));
            } else if cjp.is_some() && !double {
                let pts: Vec<[f64; 2]> =
                    (0..9).map(|i| [t0 + gw / 2.0 - cos(i as f64 * PI / 8.0) * 1.8, ky + sin(i as f64 * PI / 8.0) * 1.8]).collect();
                self.p(pts, PO::w(0.18));
            }
        } else if fillet {
            let sides: &[f64] = if o.both { &[-1.0, 1.0] } else { &[-1.0] };
            for &sg in sides {
                self.p(vec![[t0, ky], [t0, ky + sg * 2.6], [t0 + 2.6, ky]], PO::w(0.18).closed());
                self.t(&wsz(size), t0 - 0.8, if sg < 0.0 { ky - 2.4 } else { ky + 0.8 }, 2.0, To::right(), TX::default());
            }
        }
        if !note.is_empty() {
            self.weld_tail([rx, ky], dir, &note);
        }
        self.taken.push(bx(dir, up));
        if gd {
            for f in [0.4, 0.6, 0.8] {
                self.taken.push(spot(f, dir, up));
            }
        }
        if o.all_around {
            self.c([kx, ky], 1.2, 0.18, false);
        }
        let mut w = Obj::new().set("x", tip[0]).set("y", tip[1]).set("size", size).set("allAround", o.all_around).done();
        if let Some(m) = w.as_object_mut() {
            if o.both {
                m.insert("both".into(), Value::Bool(true));
            }
            if let Some(c) = cjp {
                m.insert("cjp".into(), c.clone());
            }
            if let Some(p) = pjp {
                m.insert("pjp".into(), p.clone());
            }
            if !note.is_empty() {
                m.insert("note".into(), Value::String(note.clone()));
            }
        }
        self.welds.push(w);
    }
    /// `weldTail(S, [x, y], dir, text)`: the tail of a weld symbol, at the end of its reference line, with what it says.
    pub fn weld_tail(&mut self, at: [f64; 2], dir: f64, text: &str) {
        let [x, y] = at;
        self.p(vec![[x + dir * 2.0, y + 2.0], [x, y], [x + dir * 2.0, y - 2.0]], PO::w(0.18));
        self.t(text, x + dir * 2.7, y - 0.7, 2.0, if dir < 0.0 { To::right() } else { To::left() }, TX::default());
    }
}

enum NearItem {
    Circle { c: [f64; 2], r: f64 },
    Line { p: [f64; 2], q: [f64; 2] },
}

/// What a row of dimrows.js draws with: `S.row(dir, view)`.
pub struct Row17<'a> {
    s: &'a mut S17,
    dir: &'static str,
    view: &'a str,
}
impl Draw for Row17<'_> {
    fn p(&mut self, pts: Vec<[f64; 2]>, w: f64) {
        self.s.p(pts, PO::w(w));
    }
    fn t(&mut self, s: &str, x: f64, y: f64, h: f64, align: &str, rot: f64, extra: Option<Map<String, Value>>) {
        let align: &'static str = match align {
            "center" => "center",
            "right" => "right",
            _ => "left",
        };
        let (dim, dim_row) = match &extra {
            Some(m) => (m.get("dim").and_then(Value::as_f64).map(|d| d as usize), m.get("dimRow").cloned()),
            None => (None, None),
        };
        self.s.t(s, x, y, h, To { align, rot, bold: false }, TX { dim, dim_row });
    }
    fn rec(&mut self, value: f64, extra: Map<String, Value>) {
        let mut o = Map::new();
        o.insert("dir".into(), Value::String(self.dir.to_string()));
        o.insert("value".into(), jnum(value));
        o.insert("view".into(), Value::String(self.view.to_string()));
        for (k, v) in extra {
            o.insert(k, v);
        }
        self.s.dims.push(Value::Object(o));
    }
    fn dim(&mut self, dir: &str, from: f64, line: f64, a: f64, b: f64, value: f64) -> Option<Map<String, Value>> {
        self.s.n_dim += 1;
        let mut rec = match dim_rec(dir, from, value, b - a) {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        rec.insert("line".into(), jnum(line));
        rec.insert("a".into(), jnum(a));
        rec.insert("b".into(), jnum(b));
        let mut o = Map::new();
        o.insert("dim".into(), jnum(self.s.n_dim as f64));
        o.insert("dimRow".into(), Value::Object(rec));
        Some(o)
    }
    fn begin(&mut self, dir: &str, from: f64, sig: &str) {
        self.s.begin(self.view, dir, from, sig);
    }
    fn end(&mut self) {
        self.s.end();
    }
}

// ---------------------------------------------------------------------------------------------
// What drawings.js draws on the sheet builder besides the views: the title blocks, a row of heights beside a view, the references to
// the detail views and the field weld symbol.

use crate::dim_adjust::ConnRef;
use crate::dimrows::{Row, row_v};
use crate::display::To as Opts;
use crate::office::{OFFICE_BOX, Office, office_box};
use crate::sideblock::{Op, fit_text, side_block};

/// What `S.items[k].ref = true` marks: the items a detail reference or a 3D view drew, left out of a sheet's content hash.
pub fn mark_ref(s: &mut S17, from: usize) {
    for k in from..s.items.len() {
        s.refd.insert(k);
    }
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(Some(x)) => crate::js::to_js_string(x),
        _ => String::new(),
    }
}

/// `frameOfSheet(S)`.
pub fn frame_of_sheet(s: &mut S17) {
    let (w, h) = (s.sheet.w, s.sheet.h);
    s.rect(10.0, 10.0, w - 10.0, h - 10.0, &style::thick());
}

/// `titleBlock(S, tb, office)`: the corner title block. `tb` = { title, subtitle, project: [lines], number, scale, model, ref, date, sheet, drawnBy }.
pub fn title_block(s: &mut S17, tb: &Value, office: &Office) {
    let w = s.sheet.w;
    let (x0, y0, x1, y1, mid) = (w - 170.0, 10.0, w - 10.0, 52.0, w - 90.0);
    let box_x = if !office.name.is_empty() || !office.address.is_empty() { x1 - OFFICE_BOX } else { x1 };
    s.rect(x0, y0, x1, y1, &style::thick());
    s.t(&text_of(tb.get("title")), x0 + 2.0, y1 - 6.0, 3.6, Opts::left().bold(), TX::default());
    let project = tb.get("project");
    if truthy(tb.get("subtitle")) || truthy(project) {
        let mut parts: Vec<String> = vec![text_of(tb.get("subtitle"))];
        if let Some(a) = project.and_then(Value::as_array) {
            parts.extend(a.iter().map(crate::js::to_js_string));
        }
        let line = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("   ");
        s.t(&line, x0 + 2.0, y1 - 10.5, 2.2, Opts::left(), TX::default());
    }
    let rows: [[String; 4]; 3] = [
        [t("sheet.tb.drawing", &[]), text_of(tb.get("number")), t("sheet.tb.scale", &[]), text_of(tb.get("scale"))],
        [t("sheet.tb.model", &[]), text_of(tb.get("model")), t("sheet.tb.model-ref", &[]), text_of(tb.get("ref"))],
        [t("sheet.tb.date", &[]), text_of(tb.get("date")), t("sheet.tb.sheet", &[]), text_of(tb.get("sheet"))],
    ];
    s.p(vec![[x0, y1 - 12.5], [x1, y1 - 12.5]], PO::pen(&style::thin()));
    for (i, r) in rows.iter().enumerate() {
        let y = y1 - 12.5 - (i + 1) as f64 * 8.5;
        s.p(vec![[x0, y], [if i < rows.len() - 1 { box_x } else { x1 }, y]], PO::pen(&style::thin()));
        let (name, nh) = if box_x < x1 { fit_text(&r[1], 2.6, mid - x0 - 3.0, i == 0) } else { (r[1].clone(), 2.6) };
        let (value, vh) = if box_x < x1 { fit_text(&r[3], 2.6, box_x - mid - 3.0, false) } else { (r[3].clone(), 2.6) };
        s.t(&r[0], x0 + 2.0, y + 5.6, 1.8, Opts::left(), TX::default());
        let nb = if i == 0 { Opts::left().bold() } else { Opts::left() };
        s.t(&name, x0 + 2.0, y + 1.6, nh, nb, TX::default());
        s.t(&r[2], mid + 2.0, y + 5.6, 1.8, Opts::left(), TX::default());
        s.t(&value, mid + 2.0, y + 1.6, vh, Opts::left(), TX::default());
    }
    s.p(vec![[mid, y0 + 2.5], [mid, y1 - 12.5]], PO::pen(&style::thin()));
    let date_row = y1 - 12.5 - rows.len() as f64 * 8.5;
    if box_x < x1 {
        let mut ps: Vec<(Vec<[f64; 2]>, f64)> = Vec::new();
        let mut ts: Vec<(String, f64, f64, f64, bool)> = Vec::new();
        office_box(
            &mut |p, w| ps.push((p.to_vec(), w)),
            &mut |s, x, y, h, b| ts.push((s.to_string(), x, y, h, b)),
            [box_x, date_row, x1, y1 - 12.5],
            office,
        );
        for (p, w) in ps {
            s.p(p, PO::w(w));
        }
        for (x, a, b, c, bold) in ts {
            s.t(&x, a, b, c, if bold { Opts::left().bold() } else { Opts::left() }, TX::default());
        }
    }
    if truthy(tb.get("drawnBy")) {
        let (value, h) = fit_text(&text_of(tb.get("drawnBy")), 2.6, mid - x0 - 43.0, false);
        s.p(vec![[x0 + 40.0, date_row], [x0 + 40.0, date_row + 8.5]], PO::pen(&style::thin()));
        s.t(&t("sheet.side.drawn", &[]), x0 + 42.0, date_row + 5.6, 1.8, Opts::left(), TX::default());
        s.t(&value, x0 + 42.0, date_row + 1.6, h, Opts::left(), TX::default());
    }
    let foot = if crate::sheet_units::ftin() { "sheet.tb.footer.ft" } else { "sheet.tb.footer" };
    s.t(&t(foot, &[]), x0 + 2.0, y0 + 1.0, 1.7, Opts::left(), TX::default());
}

/// `sideTitle(S, tb, log, hash, ptb, office)`: the same down the right side, with the revisions, where the sheet stands in its approval, and boxes to
/// sign. `log` = the sheet's issue log (`{ rev, date, hash, note }`, latest last); `signer` = `ptb?.drawnBy`.
pub fn side_title(s: &mut S17, tb: &Value, log: &[Value], hash: &str, signer: &str, office: &Office) -> Result<(), String> {
    use crate::i18n::F;
    let last = log.last();
    let status = match last {
        None => t("issue.st.new", &[]),
        Some(l) if l.get("hash").and_then(Value::as_str) != Some(hash) => {
            t("issue.st.changed", &[("rev", F::S(text_of(l.get("rev")))), ("date", F::S(text_of(l.get("date"))))])
        }
        Some(l) => {
            if truthy(l.get("note")) {
                text_of(l.get("note"))
            } else {
                t("issue.st.current", &[("rev", F::S(text_of(l.get("rev")))), ("date", F::S(text_of(l.get("date"))))])
            }
        }
    };
    let project = match tb.get("project") {
        Some(Value::Array(a)) if !a.is_empty() => Value::Array(a.clone()),
        _ => Value::Array(vec![tb.get("model").cloned().unwrap_or(Value::Null)]),
    };
    let pair = |k: &str, f: &str| Value::Array(vec![Value::String(t(k, &[])), tb.get(f).cloned().unwrap_or(Value::Null)]);
    let o = serde_json::json!({
        "office": { "name": office.name, "address": office.address, "drawnBy": office.drawn_by },
        "title": tb.get("title").cloned().unwrap_or(Value::Null),
        "sub": tb.get("subtitle").cloned().unwrap_or(Value::Null),
        "project": project,
        "status": status,
        "revs": log,
        "sign": signer,
        "rows": [pair("sheet.tb.scale", "scale"), pair("sheet.tb.date", "date"), pair("sheet.tb.model-ref", "ref"), pair("sheet.tb.sheet", "sheet")],
        "number": pair("sheet.tb.drawing", "number"),
    });
    let strip = crate::sideblock::Strip { w: s.sheet.w, h: s.sheet.h, strip: s.sheet.strip };
    let ops = side_block(&strip, &o, &|k| t(k, &[]), crate::sheet_units::ftin())?;
    for op in ops {
        match op {
            Op::P { pts, w, closed } => s.p(pts, PO { w: Some(w), closed, ..PO::default() }),
            Op::T { s: text, x, y, h, bold } => s.t(&text, x, y, h, if bold { Opts::left().bold() } else { Opts::left() }, TX::default()),
        }
    }
    Ok(())
}

/// `sideRow(S, all, at, line, from, view)`: a row of heights beside a view and the overall height after it.
pub fn side_row(s: &mut S17, all: &[f64], at: &dyn Fn(f64) -> f64, line: f64, from: f64, view: &str) {
    let d = dim_style();
    let vals: Vec<f64> = if d.heights {
        all.to_vec()
    } else {
        match (all.first(), all.last()) {
            (Some(a), Some(b)) => vec![*a, *b],
            _ => all.to_vec(),
        }
    };
    let (Some(&first), Some(&last)) = (vals.first(), vals.last()) else { return };
    if vals.len() < 2 {
        return;
    }
    let sg = if line < from { -1.0 } else { 1.0 };
    let end = if vals.len() > 2 {
        row_v(&mut s.row("v", view), &Row { vals: &vals, at, line, from, ord: "need", lo: f64::NEG_INFINITY, hi: f64::INFINITY })
    } else {
        line - sg * far(5.0)
    };
    let by: Vec<ConnRef> = s.track.conns().iter().map(|c| ConnRef::Id(c.clone())).collect();
    s.track.using(&[]);
    if d.overall {
        s.dim_v(
            at(first),
            at(last),
            end + sg * far(5.0),
            if vals.len() > 2 { end + sg * 0.5 } else { from },
            last - first,
            view,
            0.0,
            None,
        );
    }
    s.track.using(&by);
}

/// `detailRefs(r, joints)`: a reference D1, D2 … at each place a detail view of a joint is cut in this view (`m` maps view mm to paper; `lo`, `hi` the
/// depth range the view shows). `spots[i]` = the joint's `[x, y, depth]` places.
pub fn detail_refs(s: &mut S17, m: &dyn Fn([f64; 2]) -> [f64; 2], lo: f64, hi: f64, spots: &[Vec<[f64; 3]>]) {
    let n0 = s.items.len();
    for (i, g) in spots.iter().enumerate() {
        for o in g {
            if o[2] < lo || o[2] > hi {
                continue;
            }
            let [x, y] = m([o[0], o[1]]);
            let b = Opts::left().bold();
            let br = Opts { align: "right", ..b };
            s.label_free(
                &format!("D{}", i + 1),
                &[(x + 1.5, y + 1.5, b), (x - 1.5, y + 1.5, br), (x + 1.5, y - 3.5, b), (x - 1.5, y - 3.5, br)],
                2.0,
                Some(&[[x, y]]),
            );
        }
    }
    mark_ref(s, n0);
}

/// `fieldWeld(S, tip, size, dir, both)`: a field fillet weld (AWS A2.4): the flag at the knee stands for site work.
pub fn field_weld(s: &mut S17, tip: [f64; 2], size: f64, dir: f64, both: bool) {
    let k = [tip[0] + dir * 7.0, tip[1] + 9.0];
    let x0 = min(k[0], k[0] + dir * 14.0);
    let a = atan2(9.0, dir * 7.0);
    let (ca, sa) = (cos(a), sin(a));
    s.p(vec![tip, k, [k[0] + dir * 14.0, k[1]]], PO::w(0.18));
    s.p(
        vec![
            tip,
            [tip[0] + 1.6 * ca - 0.55 * sa, tip[1] + 1.6 * sa + 0.55 * ca],
            [tip[0] + 1.6 * ca + 0.55 * sa, tip[1] + 1.6 * sa - 0.55 * ca],
        ],
        PO::w(0.18).closed().filled(),
    );
    let sides: &[f64] = if both { &[1.0, -1.0] } else { &[-1.0] };
    for &sg in sides {
        s.p(vec![[x0 + 7.0, k[1]], [x0 + 7.0, k[1] + sg * 2.6], [x0 + 9.6, k[1]]], PO::w(0.18));
        s.t(&num_to_string(size), x0 + 6.2, if sg > 0.0 { k[1] + 0.8 } else { k[1] - 2.6 }, 2.0, Opts::right(), TX::default());
    }
    s.p(vec![k, [k[0], k[1] + 5.5]], PO::w(0.18));
    s.p(vec![[k[0], k[1] + 5.5], [k[0] + dir * 3.0, k[1] + 4.5], [k[0], k[1] + 3.5]], PO::w(0.18).closed().filled());
    s.taken.push(BoxP { x0: x0 - 0.5, x1: x0 + 14.5, y0: k[1] - 3.2, y1: k[1] + 6.0 });
}
