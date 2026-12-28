//! dim-adjust.js — dimensions moved or hidden on a sheet, kept in the model file (`state.dimEdits`) so they come back each time
//! the set is made. No DOM.
//!
//!   `Tracker`: a sheet builder calls `begin` before it draws a dimension, a chain or a row of them and `end` after; nested calls
//!       join the outer group. dir `h` (the line runs across, it moves up or down) or `v` (it moves left or right); from = where its
//!       extension lines start (paper y for `h`, x for `v`); sig = what it measures (its value, or its stations), in model mm
//!   `apply_edits(sheet, groups, edits, frames)` → { items, dims, adjust }   the sheet with its edits ({ key, hide?, shift? }) applied
//!   `dim_key(group, n)`, `space_at(group, c)`, `params_for(params, figs, skip)`, `clean_dim_edit(x)`, `frame(view, X, Y, box)`
//!
//! A dimension added on the sheet (`edit.add = { view, dir, a, b, off }`) joins two points of the steel the sheet draws: a hole's
//! centre or a corner of a part (`adjust.snaps` lists them). a and b are the view's model coordinates, so its figure is the
//! model's distance between them along dir; when either point is no longer drawn there, the edit is lost.
//!
//! The figures are never changed here: a moved dimension keeps its value, its extension lines stretch from the steel to its new
//! place. A dimension is known by what it measures, so when the model changes what it measured, its edit no longer applies.
//!
//! Sheet items are the JS objects (`serde_json::Value`): `{ k: 'path', pts, w, dash, closed, fill }`, `{ k: 'text', s, x, y, h,
//! align, rot, bold }`, `{ k: 'circle', c, r, w, fill }`, with the keys `dim`, `dimRec`, `dimRow`, `ref` the sheet builders add.

use crate::dim_style::{dim_style, spread as far};
use crate::js::{hypot, max, min, num_to_string, round, slice16, str_to_number, to_number};
use crate::pdf::text_width;
use crate::sheet_units::{ftin, len_text, len_value};
use serde_json::{Value, json};

/// paper mm a dimension may move
pub const MAX_SHIFT: f64 = 200.0;
/// paper mm: an added dimension's point is still drawn there
const SNAP: f64 = 0.05;

fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}
/// `dimRec(dir, from, value, len)` (dwgout.js): what a dimension measures, kept on its dimension line.
pub fn dim_rec(dir: &str, from: f64, value: f64, len: f64) -> Value {
    let lfac = if len.abs() > 1e-9 { (value / len).abs() } else { 1.0 };
    json!({ "dir": dir, "from": from, "lfac": round(lfac * 1000.0) / 1000.0 })
}

/// A group of items the tracker found: one dimension, a chain or a row.
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub view: String,
    pub dir: String,
    pub from: f64,
    pub sig: String,
    pub i0: usize,
    pub d0: usize,
    pub i1: usize,
    pub d1: usize,
    pub conns: Vec<String>,
    pub by: Vec<(f64, String)>,
}
/// A connection reference `using` is given: an id, or a station with its id.
#[derive(Clone, Debug)]
pub enum ConnRef {
    Id(String),
    At(f64, String),
}
/// `tracker(items, dims)`.
#[derive(Default)]
pub struct Tracker {
    pub groups: Vec<Group>,
    pub frames: Vec<Frame>,
    open: Option<Group>,
    depth: usize,
    src: Vec<String>,
    at: Vec<(f64, String)>,
}
impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }
    /// `conns`.
    pub fn conns(&self) -> &[String] {
        &self.src
    }
    fn join(&self, g: &mut Group) {
        for c in &self.src {
            if !g.conns.contains(c) {
                g.conns.push(c.clone());
            }
        }
        for q in &self.at {
            g.by.push(q.clone());
        }
    }
    /// `using(conns)`: ids, or station and id pairs: which connection is at which station of the row.
    pub fn using(&mut self, conns: &[ConnRef]) {
        let list: Vec<&ConnRef> = conns
            .iter()
            .filter(|c| match c {
                ConnRef::Id(s) => !s.is_empty(),
                ConnRef::At(_, id) => !id.is_empty(),
            })
            .collect();
        let mut src: Vec<String> = Vec::new();
        for c in &list {
            let id = match c {
                ConnRef::Id(s) => s,
                ConnRef::At(_, s) => s,
            };
            if !src.contains(id) {
                src.push(id.clone());
            }
        }
        self.src = src;
        self.at = list
            .iter()
            .filter_map(|c| match c {
                ConnRef::At(s, id) => Some((r3(*s), id.clone())),
                ConnRef::Id(_) => None,
            })
            .collect();
        if let Some(mut g) = self.open.take() {
            self.join(&mut g);
            self.open = Some(g);
        }
    }
    /// `frame(view, X, Y, box)`: a view of the sheet: its model coordinates on the paper.
    pub fn frame(&mut self, view: &str, x: &dyn Fn(f64) -> f64, y: &dyn Fn(f64) -> f64, bx: [f64; 4]) {
        self.frames.push(frame(view, x, y, bx));
    }
    /// `begin(view, dir, from, sig)`; `items` and `dims` are the sheet's current lengths.
    pub fn begin(&mut self, view: &str, dir: &str, from: f64, sig: &str, items: usize, dims: usize) {
        if let Some(mut g) = self.open.take() {
            self.depth += 1;
            self.join(&mut g);
            self.open = Some(g);
            return;
        }
        let mut g =
            Group { view: view.to_string(), dir: dir.to_string(), from, sig: sig.to_string(), i0: items, d0: dims, ..Group::default() };
        self.join(&mut g);
        self.open = Some(g);
    }
    /// `end()`.
    pub fn end(&mut self, items: usize, dims: usize) {
        if self.depth > 0 {
            self.depth -= 1;
            return;
        }
        let Some(mut g) = self.open.take() else { return };
        g.i1 = items;
        g.d1 = dims;
        if g.i1 > g.i0 {
            self.groups.push(g);
        }
    }
}

/// How a view maps its model coordinates to the paper.
#[derive(Clone, Debug)]
pub struct Frame {
    pub view: String,
    pub ax: f64,
    pub bx: f64,
    pub ay: f64,
    pub by: f64,
    pub bbox: Bx,
}
#[derive(Clone, Copy, Debug)]
pub struct Bx {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `frame(view, X, Y, box)`.
pub fn frame(view: &str, x: &dyn Fn(f64) -> f64, y: &dyn Fn(f64) -> f64, b: [f64; 4]) -> Frame {
    let (ax, ay) = (x(0.0), y(0.0));
    Frame {
        view: view.to_string(),
        ax,
        bx: x(1.0) - ax,
        ay,
        by: y(1.0) - ay,
        bbox: Bx { x0: min(b[0], b[2]) - 2.0, y0: min(b[1], b[3]) - 2.0, x1: max(b[0], b[2]) + 2.0, y1: max(b[1], b[3]) + 2.0 },
    }
}
fn to_paper(f: &Frame, p: [f64; 2]) -> [f64; 2] {
    [f.ax + f.bx * p[0], f.ay + f.by * p[1]]
}
fn to_model(f: &Frame, p: [f64; 2]) -> [f64; 2] {
    [(p[0] - f.ax) / f.bx, (p[1] - f.ay) / f.by]
}
fn in_box(b: &Bx, p: [f64; 2]) -> bool {
    p[0] >= b.x0 && p[0] <= b.x1 && p[1] >= b.y0 && p[1] <= b.y1
}
fn pt2(v: &Value) -> [f64; 2] {
    [v.get(0).map_or(f64::NAN, to_number), v.get(1).map_or(f64::NAN, to_number)]
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// A point of the steel an added dimension can join.
#[derive(Clone, Debug)]
pub struct Snap {
    pub view: String,
    pub p: [f64; 2],
    pub m: [f64; 2],
    pub kind: &'static str,
}
/// `snapsOf(items, groups, frames)`: the points of the steel an added dimension can join: hole centres and the corners of drawn
/// parts, outside any dimension.
pub fn snaps_of(items: &[Value], groups: &[Group], frames: &[Frame]) -> Vec<Snap> {
    let mut in_dim = std::collections::HashSet::new();
    for g in groups {
        for i in g.i0..g.i1 {
            in_dim.insert(i);
        }
    }
    let mut out: Vec<Snap> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut add = |p: [f64; 2], kind: &'static str| {
        let Some(f) = frames.iter().find(|q| in_box(&q.bbox, p)) else { return };
        let k = format!("{}:{},{}", f.view, num_to_string(round(p[0] * 100.0)), num_to_string(round(p[1] * 100.0)));
        if seen.contains(&k) {
            return;
        }
        seen.push(k);
        let m = to_model(f, p);
        out.push(Snap { view: f.view.clone(), p, m: [r3(m[0]), r3(m[1])], kind });
    };
    for (i, it) in items.iter().enumerate() {
        if in_dim.contains(&i) || truthy(it.get("ref")) {
            continue;
        }
        let k = it.get("k").and_then(Value::as_str).unwrap_or("");
        if k == "circle" && !truthy(it.get("fill")) {
            add(it.get("c").map_or([f64::NAN; 2], pt2), "hole");
        } else if k == "path" && it.get("w").filter(|w| !w.is_null()).map_or(0.35, to_number) >= 0.3 && !truthy(it.get("dash")) {
            for p in it.get("pts").and_then(Value::as_array).into_iter().flatten() {
                add(pt2(p), "corner");
            }
        }
    }
    out
}
/// An added dimension.
#[derive(Clone, Debug, PartialEq)]
pub struct AddDim {
    pub view: String,
    pub dir: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub off: f64,
}
/// `{ key, hide?, shift?, add? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct DimEdit {
    pub id: String,
    pub sheet: String,
    pub key: String,
    pub hide: bool,
    pub shift: Option<f64>,
    pub add: Option<AddDim>,
}
/// `drawAdded(e, pa, pb, value)`: an added dimension's items, drawn between paper points pa and pb; returns them and its label.
pub fn draw_added(e: &DimEdit, add: &AddDim, pa: [f64; 2], pb: [f64; 2], value: f64) -> (Vec<Value>, String) {
    let off = add.off + e.shift.unwrap_or(0.0);
    let h = dim_style().h;
    let (k, j) = if add.dir == "h" { (1usize, 0usize) } else { (0, 1) };
    let sg = if off < 0.0 { -1.0 } else { 1.0 };
    let base = if sg < 0.0 { min(pa[k], pb[k]) } else { max(pa[k], pb[k]) };
    let at = base + off;
    let pp = |q: [f64; 2]| if k == 1 { q } else { [q[1], q[0]] }; // (along, across) to paper
    let mut items: Vec<Value> = Vec::new();
    let mut path = |pts: Vec<[f64; 2]>, w: f64| {
        items.push(json!({ "k": "path", "pts": pts.into_iter().map(|q| json!(pp(q))).collect::<Vec<_>>(), "w": w, "dash": null, "closed": false, "fill": false }));
    };
    for p in [pa, pb] {
        path(vec![[p[j], p[k] + sg * 1.0], [p[j], at + sg * 1.5]], 0.18);
    }
    path(vec![[pa[j], at], [pb[j], at]], 0.18);
    for p in [pa, pb] {
        path(vec![[p[j] - 0.9, at - 0.9], [p[j] + 0.9, at + 0.9]], 0.35);
    }
    let label = len_text(round(value));
    let mid = (pa[j] + pb[j]) / 2.0;
    let fits = (pb[j] - pa[j]).abs() >= text_width(&label, h, false) + 1.0;
    let t_at = pp([mid, at + if fits { far(0.8) } else { sg * far(3.2) }]);
    if k == 1 {
        items.push(json!({ "k": "text", "s": label, "x": t_at[0], "y": t_at[1], "h": h, "align": "center", "rot": 0, "bold": false }));
    } else {
        items.push(json!({ "k": "text", "s": label, "x": at - far(0.8), "y": mid, "h": h, "align": "center", "rot": std::f64::consts::PI / 2.0, "bold": false }));
    }
    for it in items.iter_mut() {
        it["dim"] = Value::String(format!("add:{}", e.key));
    }
    items[2]["dimRec"] = dim_rec(&add.dir, base + sg * 1.0, value, pb[j] - pa[j]);
    (items, label)
}
fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}
/// `/^\s*\d+\s*@\s*([^@=]+?)\s*=\s*([^@=]+?)\s*$/` as its two groups.
fn run_figures(s: &str) -> Option<(String, String)> {
    let t = s.trim_matches(is_space);
    let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == t.len() {
        return None;
    }
    let rest = rest.trim_start_matches(is_space).strip_prefix('@')?.trim_start_matches(is_space);
    let (a, b) = rest.split_once('=')?;
    let (a, b) = (a.trim_end_matches(is_space), b.trim_start_matches(is_space).trim_end_matches(is_space));
    let bad = |x: &str| x.is_empty() || x.contains('@') || x.contains('=');
    if bad(a) || bad(b) {
        return None;
    }
    Some((a.to_string(), b.to_string()))
}
/// `figures(texts)`: the figures a dimension shows (model mm), each once; "3 @ 75 = 225" shows 75 and 225.
pub fn figures(texts: &[String]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for s in texts {
        let vs: Vec<String> = match run_figures(s) {
            Some((a, b)) => vec![a, b],
            None => vec![s.clone()],
        };
        for v in vs {
            let n = len_value(&v);
            if n.is_finite() && n > 0.0 && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}
/// `gaps(sig)`: a chain's or row's spaces between its stations (its sig `c…` or `r…`), so a running dimension still shows its
/// spacings.
pub fn gaps(sig: &str) -> Vec<String> {
    if sig.starts_with('d') {
        return vec![sig[1..].to_string()]; // one dimension: its value in mm, whatever unit the figure is written in
    }
    if !(sig.starts_with('c') || sig.starts_with('r')) {
        return vec![];
    }
    let v: Vec<f64> = sig[1..].split(',').map(str_to_number).filter(|x| x.is_finite()).collect();
    (1..v.len()).map(|i| num_to_string(round((v[i] - v[i - 1]) * 10.0) / 10.0)).collect()
}
/// `stationsOf(g, frames, box)`: a row's or chain's stations (model mm) and where they are on the paper along it, when its view's
/// frame puts them inside the dimension's own box; else none.
pub fn stations_of(g: &Group, frames: &[Frame], b: &Bx) -> Option<(Vec<f64>, Vec<f64>)> {
    if !(g.sig.starts_with('c') || g.sig.starts_with('r')) {
        return None;
    }
    let f = frames.iter().find(|q| q.view == g.view)?;
    let v: Vec<f64> = g.sig[1..].split(',').map(str_to_number).collect();
    if v.len() < 2 || !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    let at: Vec<f64> = v.iter().map(|s| if g.dir == "h" { f.ax + f.bx * s } else { f.ay + f.by * s }).collect();
    let (lo, hi) = if g.dir == "h" { (b.x0, b.x1) } else { (b.y0, b.y1) };
    if at.iter().all(|p| *p >= lo - 0.5 && *p <= hi + 0.5) { Some((v, at.iter().map(|x| r3(*x)).collect())) } else { None }
}
/// What `adjust.groups` holds for a dimension.
#[derive(Clone, Debug)]
pub struct AdjGroup {
    pub key: String,
    pub dir: String,
    pub shift: f64,
    pub hidden: bool,
    pub bbox: Bx,
    pub label: String,
    pub figs: Vec<f64>,
    pub conns: Vec<String>,
    pub by: Vec<(f64, String)>,
    pub stations: Option<(Vec<f64>, Vec<f64>)>,
    pub add: Option<AddDim>,
}
/// `spaceAt(g, c)`: the space of a row clicked at paper position c along it: `(len, conns)` (the connections at its two ends, else
/// all of the row's), or None outside its stations.
pub fn space_at(g: &AdjGroup, c: f64) -> Option<(f64, Vec<String>)> {
    let (st, at) = g.stations.as_ref()?;
    let mut order: Vec<(f64, f64)> = at.iter().copied().zip(st.iter().copied()).collect();
    order.sort_by(|a, b| (a.0 - b.0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    for i in 1..order.len() {
        if c < order[i - 1].0 || c > order[i].0 {
            continue;
        }
        let ends = [order[i - 1].1, order[i].1];
        let mut near: Vec<String> = Vec::new();
        for (s, id) in &g.by {
            if ends.iter().any(|e| (e - s).abs() <= 2.0) && !near.contains(id) {
                near.push(id.clone());
            }
        }
        return Some((round((ends[1] - ends[0]).abs() * 10.0) / 10.0, if near.is_empty() { g.conns.clone() } else { near }));
    }
    None
}
/// `paramsFor(params, figs, skip)`: the parameters of a connection a dimension may come from: its numbers that equal one of the
/// dimension's figures (within half a millimetre), in the order the connection lists them. `params` are the connection's
/// (key, number-or-None) in order; `skip` the keys that are not lengths.
pub fn params_for(params: &[(String, Option<f64>)], figs: &[f64], skip: &[&str]) -> Vec<String> {
    let tol = if ftin() { 0.8 } else { 0.5 }; // a figure in feet and inches is rounded to 1/16 in. (0.79 mm either way)
    params
        .iter()
        .filter(|(k, v)| {
            v.is_some_and(|v| v > 0.0) && !skip.contains(&k.as_str()) && figs.iter().any(|f| (f - v.unwrap_or(f64::NAN)).abs() <= tol)
        })
        .map(|(k, _)| k.clone())
        .collect()
}
/// `dimKey(g, n)`: the key: view, direction, what it measures and, for two the same, which one (n).
pub fn dim_key(g: &Group, n: usize) -> String {
    format!("{}|{}|{}{}", g.view, g.dir, g.sig, if n > 0 { format!("#{n}") } else { String::new() })
}
/// `sigOf(vals)`: to half a millimetre.
pub fn sig_of(vals: &[f64]) -> String {
    vals.iter().map(|v| num_to_string(round(v * 2.0) / 2.0)).collect::<Vec<_>>().join(",")
}
/// `boxOf(list)`: the box of a list of items (paper mm).
pub fn box_of(list: &[Value]) -> Bx {
    let mut b = Bx { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    let mut add = |x: f64, y: f64| {
        b.x0 = min(b.x0, x);
        b.y0 = min(b.y0, y);
        b.x1 = max(b.x1, x);
        b.y1 = max(b.y1, y);
    };
    let num = |v: Option<&Value>| v.map_or(f64::NAN, to_number);
    for it in list {
        match it.get("k").and_then(Value::as_str) {
            Some("path") => {
                for p in it.get("pts").and_then(Value::as_array).into_iter().flatten() {
                    add(p.get(0).map_or(f64::NAN, to_number), p.get(1).map_or(f64::NAN, to_number));
                }
            }
            Some("circle") => {
                let c = it.get("c").map_or([f64::NAN; 2], pt2);
                let r = num(it.get("r"));
                add(c[0] - r, c[1] - r);
                add(c[0] + r, c[1] + r);
            }
            Some("text") => {
                // rough: enough to click on it
                let s = it.get("s").and_then(Value::as_str).unwrap_or("");
                let h = num(it.get("h"));
                let w = s.encode_utf16().count() as f64 * h * 0.55;
                let rot_v = it.get("rot").map_or(0.0, |v| if truthy(Some(v)) { to_number(v) } else { 0.0 });
                let rot = crate::js::sin(rot_v).abs() > 0.5;
                let al = it.get("align").and_then(Value::as_str).unwrap_or("");
                let dx = if al == "center" {
                    -w / 2.0
                } else if al == "right" {
                    -w
                } else {
                    0.0
                };
                let (x, y) = (num(it.get("x")), num(it.get("y")));
                if rot {
                    add(x - h, y + dx);
                    add(x, y + dx + w);
                } else {
                    add(x + dx, y);
                    add(x + dx + w, y + h);
                }
            }
            _ => {}
        }
    }
    b
}
/// `moved(it, dir, from, d)`: a copy of an item moved by `d` across a dimension of direction `dir`; extension lines keep their
/// start at `from`.
pub fn moved(it: &Value, dir: &str, from: f64, d: f64) -> Value {
    let k = if dir == "h" { 1 } else { 0 };
    let mut it = it.clone();
    if let Some(r) = it.get("dimRow").cloned().filter(|r| r.is_object()) {
        let mut r = r;
        r["line"] = json!(r.get("line").map_or(f64::NAN, to_number) + d);
        it["dimRow"] = r;
    }
    match it.get("k").and_then(Value::as_str) {
        Some("text") => {
            let key = if dir == "h" { "y" } else { "x" };
            it[key] = json!(it.get(key).map_or(f64::NAN, to_number) + d);
            it
        }
        Some("circle") => {
            let mut c = it.get("c").map_or([f64::NAN; 2], pt2);
            c[k] += d;
            it["c"] = json!(c);
            it
        }
        _ => {
            let pts: Vec<Value> = it
                .get("pts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|p| {
                    let mut q = pt2(p);
                    if (q[k] - from).abs() < 0.01 {
                        return p.clone();
                    }
                    q[k] += d;
                    json!(q)
                })
                .collect();
            it["pts"] = Value::Array(pts);
            it
        }
    }
}
/// A sheet as `applyEdits` reads it: items and dims.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub items: Vec<Value>,
    pub dims: Vec<Value>,
}
/// `adjust`.
#[derive(Clone, Debug, Default)]
pub struct Adjust {
    pub groups: Vec<AdjGroup>,
    pub lost: Vec<String>,
    pub snaps: Vec<Snap>,
}
/// What `applyEdits` returns.
#[derive(Clone, Debug)]
pub struct Applied {
    pub items: Vec<Value>,
    pub dims: Vec<Value>,
    pub adjust: Adjust,
}
/// `applyEdits(sheet, groups, edits, frames)`.
pub fn apply_edits(sheet: &Sheet, groups: &[Group], edits: &[DimEdit], frames: &[Frame]) -> Applied {
    let snaps = snaps_of(&sheet.items, groups, frames);
    let adds: Vec<&DimEdit> = edits.iter().filter(|e| e.add.is_some()).collect();
    let edits: Vec<&DimEdit> = edits.iter().filter(|e| e.add.is_none()).collect();
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut keyed: Vec<(Group, String)> = Vec::new();
    for g in groups {
        let base = dim_key(g, 0);
        let n = seen.iter().find(|(b, _)| *b == base).map_or(0, |(_, n)| *n);
        match seen.iter_mut().find(|(b, _)| *b == base) {
            Some(e) => e.1 = n + 1,
            None => seen.push((base, n + 1)),
        }
        keyed.push((g.clone(), dim_key(g, n)));
    }
    // the last edit of a key wins
    let by = |key: &str| edits.iter().rev().find(|e| e.key == key).copied();
    let mut drop: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut drop_dims: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut items = sheet.items.clone();
    let mut shifts: Vec<(f64, bool)> = Vec::new();
    for (g, key) in &keyed {
        let e = by(key);
        let shift = e.and_then(|e| e.shift).unwrap_or(0.0);
        let hidden = e.is_some_and(|e| e.hide);
        shifts.push((shift, hidden));
        if hidden {
            drop.extend(g.i0..g.i1);
            drop_dims.extend(g.d0..g.d1);
        } else if shift != 0.0 {
            for i in g.i0..g.i1 {
                if let Some(it) = items.get(i) {
                    items[i] = moved(it, &g.dir, g.from, shift);
                }
            }
        }
    }
    let keys: Vec<&String> = keyed.iter().map(|(_, k)| k).collect();
    let mut adjust = Adjust::default();
    for ((g, key), (shift, hidden)) in keyed.iter().zip(shifts.iter()) {
        let part: Vec<Value> = items.iter().take(g.i1).skip(g.i0).cloned().collect();
        let texts: Vec<String> = part
            .iter()
            .filter(|i| i.get("k").and_then(Value::as_str) == Some("text"))
            .map(|i| i.get("s").and_then(Value::as_str).unwrap_or("").to_string())
            .collect();
        let bx = box_of(&part);
        let mut all = texts.clone();
        all.extend(gaps(&g.sig));
        adjust.groups.push(AdjGroup {
            key: key.clone(),
            dir: g.dir.clone(),
            shift: *shift,
            hidden: *hidden,
            bbox: bx,
            label: texts.iter().take(6).cloned().collect::<Vec<_>>().join(" "),
            figs: figures(&all),
            conns: g.conns.clone(),
            by: g.by.clone(),
            stations: stations_of(g, frames, &bx),
            add: None,
        });
    }
    adjust.lost = edits.iter().filter(|e| !keys.contains(&&e.key)).map(|e| e.key.clone()).collect();
    adjust.snaps = snaps.clone();
    // dimensions added between two points: drawn only while both points are still drawn where the model puts them
    let mut extra: Vec<Value> = Vec::new();
    let mut extra_dims: Vec<Value> = Vec::new();
    for e in &adds {
        let Some(add) = e.add.as_ref() else { continue };
        let f = frames.iter().find(|q| q.view == add.view);
        let Some(f) = f else {
            adjust.lost.push(e.key.clone());
            continue;
        };
        let (pa, pb) = (to_paper(f, add.a), to_paper(f, add.b));
        let there = |p: [f64; 2]| snaps.iter().any(|s| s.view == f.view && hypot(s.p[0] - p[0], s.p[1] - p[1]) < SNAP);
        if !there(pa) || !there(pb) {
            adjust.lost.push(e.key.clone());
            continue;
        }
        let k = if add.dir == "h" { 0 } else { 1 };
        let value = (add.b[k] - add.a[k]).abs();
        let (its, label) = draw_added(e, add, pa, pb, value);
        let bx = box_of(&its);
        extra.extend(its);
        extra_dims.push(json!({ "dir": add.dir, "value": round(value), "view": add.view, "added": true }));
        adjust.groups.push(AdjGroup {
            key: e.key.clone(),
            dir: add.dir.clone(),
            shift: e.shift.unwrap_or(0.0),
            hidden: false,
            bbox: bx,
            label,
            figs: vec![],
            conns: vec![],
            by: vec![],
            stations: None,
            add: Some(add.clone()),
        });
    }
    if drop.is_empty() && !edits.iter().any(|e| e.shift.is_some_and(|s| s != 0.0)) && extra.is_empty() {
        return Applied { items: sheet.items.clone(), dims: sheet.dims.clone(), adjust };
    }
    let mut out_items: Vec<Value> = items.into_iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, v)| v).collect();
    out_items.extend(extra);
    let mut out_dims: Vec<Value> = sheet.dims.iter().cloned().enumerate().filter(|(i, _)| !drop_dims.contains(i)).map(|(_, v)| v).collect();
    out_dims.extend(extra_dims);
    Applied { items: out_items, dims: out_dims, adjust }
}
/// `cleanDimEdit(x)`: a valid `{ id, sheet, key, hide?, shift?, add? }` or None.
pub fn clean_dim_edit(x: &Value) -> Option<DimEdit> {
    let o = x.as_object()?;
    let sheet = o.get("sheet").and_then(Value::as_str).map_or(String::new(), |s| slice16(s, 120));
    let key = o.get("key").and_then(Value::as_str).map_or(String::new(), |s| slice16(s, 400));
    if sheet.is_empty() || key.is_empty() {
        return None;
    }
    let mut out =
        DimEdit { id: format!("{sheet}|{key}"), sheet, key, hide: o.get("hide") == Some(&Value::Bool(true)), shift: None, add: None };
    let s = o.get("shift").map_or(f64::NAN, to_number);
    if s.is_finite() && s.abs() >= 0.25 {
        out.shift = Some(round(max(-MAX_SHIFT, min(MAX_SHIFT, s)) * 2.0) / 2.0);
    }
    if let Some(a) = o.get("add").and_then(Value::as_object) {
        let pt = |p: Option<&Value>| -> Option<[f64; 2]> {
            let a = p?.as_array()?;
            if a.len() != 2 {
                return None;
            }
            let v = [a[0].as_f64()?, a[1].as_f64()?];
            if v.iter().all(|x| x.is_finite() && x.abs() < 1e6) { Some(v) } else { None }
        };
        let view = a.get("view").and_then(Value::as_str);
        let dir = a.get("dir").and_then(Value::as_str).filter(|d| *d == "h" || *d == "v");
        let off_n = a.get("off").map_or(f64::NAN, to_number);
        if let (Some(view), Some(dir), Some(pa), Some(pb)) = (view, dir, pt(a.get("a")), pt(a.get("b"))) {
            if slice16(view, 100_000).encode_utf16().count() <= 40 && off_n.is_finite() {
                let off = max(-MAX_SHIFT, min(MAX_SHIFT, off_n));
                let k = if dir == "h" { 0 } else { 1 };
                if (pb[k] - pa[k]).abs() >= 0.5 && off.abs() >= 2.0 {
                    out.add = Some(AddDim {
                        view: view.to_string(),
                        dir: dir.to_string(),
                        a: [r3(pa[0]), r3(pa[1])],
                        b: [r3(pb[0]), r3(pb[1])],
                        off,
                    });
                    out.hide = false;
                }
            }
        }
    }
    if out.hide || out.shift.is_some() || out.add.is_some() { Some(out) } else { None }
}
