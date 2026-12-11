//! `svgin.js` (0.14.0, MW.310, SVGIN): an SVG drawing as CadCraft objects. [`crate::svgread`] reads the file as curves;
//! this turns them into objects a person can edit: lines and circular arcs that run on from each other become one
//! polyline (arcs as bulges), a full circle a circle, a lone arc an arc, an ellipse or an elliptical arc an ellipse, a
//! Bezier curve a spline (degree 3, or 2 for a quadratic) on its own control points, and a fill a solid hatch. The
//! color of the object is the stroke's (the fill's when there is no stroke); black and white become color 7.
//!
//! - [`size_of`]: the file's size in drawing units.
//! - [`scale_for`]: drawing units per mm of the file, from a typed width or a typed scale.
//! - [`build_objects`]: the objects, as the reference builds them (splines included).
//! - [`place_svg`]: loose objects, or one block and its reference, in one undo step.
//! - [`svg_text_of`]: the text of a file's bytes (`svgin-cmd.js`; a zipped file is unzipped under the same size cap).
//!
//! **What this tree cannot hold.** The reference places a Bezier curve as a spline object (`spline.js`, in the
//! application since 0.7). This tree has no spline object: nothing draws, picks or saves one. [`build_objects`] still
//! makes them, as the reference does, so the model is whole; [`place_svg`] leaves out every object the drawing cannot
//! hold and says how many in [`Placed::left_out`], which the command prints. Nothing is put in their place.

use std::collections::{HashMap, HashSet};

use cc_cad::entity::{Entity, Geo};
use cc_cad::{Block, Doc, Layer};
use cc_cad_geom::jsmath::JsMath;
use cc_geom::P2;
use serde_json::{Value, json};

use cc_cad::entity::num;
use cc_cad::js;

use crate::jsv;
use crate::svgread::{Curve, MAX_BYTES, Pt, SvgData, SvgError, bez_at, ell_at, end_of, start_of};

const TAU: f64 = std::f64::consts::PI * 2.0;
/// The most points one loop of a fill keeps.
pub const MAX_LOOP: usize = 4000;

fn near(a: Pt, b: Pt, t: f64) -> bool {
    (a[0] - b[0]).abs() <= t && (a[1] - b[1]).abs() <= t
}

/// `sizeOf(data, mmPerUnit)`: the file's size in drawing units.
pub fn size_of(data: &SvgData, mm_per_unit: f64) -> (f64, f64) {
    (data.w / mm_per_unit, data.h / mm_per_unit)
}

/// `scaleFor({ width, scale }, data, mmPerUnit)`: drawing units per mm of the file, from a typed width (in drawing
/// units), or a typed scale (1 = the file's own size), else the file's own size. None for a width or a scale that is
/// not above zero.
pub fn scale_for(width: Option<f64>, scale: Option<f64>, data: &SvgData, mm_per_unit: f64) -> Option<f64> {
    if let Some(w) = width {
        return (w > 0.0 && w.is_finite()).then(|| w / data.w);
    }
    if let Some(s) = scale {
        return (s > 0.0 && s.is_finite()).then(|| s / mm_per_unit);
    }
    Some(1.0 / mm_per_unit)
}

/// `colorOf(c)`: black and white are color 7.
fn color_of(c: Option<&str>) -> Value {
    match c {
        None => Value::Null,
        Some("#000000" | "#ffffff") => json!(7),
        Some(c) => Value::String(c.to_string()),
    }
}

fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// An ellipse piece's numbers.
#[derive(Clone, Copy)]
struct Ell {
    c: Pt,
    u: Pt,
    v: Pt,
    t0: f64,
    t1: f64,
}
impl Ell {
    fn of(q: &Curve) -> Option<Ell> {
        match q {
            Curve::Ell { c, u, v, t0, t1 } => Some(Ell { c: *c, u: *u, v: *v, t0: *t0, t1: *t1 }),
            _ => None,
        }
    }
    fn full(&self) -> bool {
        (self.t1 - self.t0 - TAU).abs() < 1e-9
    }
    /// `circleOf(q)`: is the piece a circle's? → (radius, counter-clockwise)
    fn circle(&self) -> Option<(f64, bool)> {
        let (lu, lv) = (js::hypot(self.u[0], self.u[1]), js::hypot(self.v[0], self.v[1]));
        if !(lu > 0.0) || (lu - lv).abs() > 1e-9 * lu || dot(self.u, self.v).abs() > 1e-9 * lu * lu {
            return None;
        }
        Some((lu, cross(self.u, self.v) > 0.0))
    }
    /// `bulgeOf(q, c)`: the polyline bulge of a circular arc piece from its start to its end (the sweep seen in the
    /// drawing: counter-clockwise is positive).
    fn bulge(&self, ccw: bool) -> f64 {
        let sweep = (self.t1 - self.t0) * if ccw { 1.0 } else { -1.0 };
        (sweep / 4.0).jtan()
    }
    /// `ellipseEntity(q)`: the piece as an ellipse object: major axis, ratio, parameter range counted from the major
    /// axis, counter-clockwise → (mx, my, ratio, t0, t1).
    fn entity(&self) -> (f64, f64, f64, f64, f64) {
        let (u, v) = (self.u, self.v);
        let (uu, vv, uv) = (dot(u, u), dot(v, v), dot(u, v));
        let ts = 0.5 * (2.0 * uv).jatan2(uu - vv);
        let (co, si) = (ts.jcos(), ts.jsin());
        let major = [u[0] * co + v[0] * si, u[1] * co + v[1] * si];
        let minor = [-u[0] * si + v[0] * co, -u[1] * si + v[1] * co];
        let (mut lm, mut ln) = (js::hypot(major[0], major[1]), js::hypot(minor[0], minor[1]));
        let (mut mx, mut my, mut t0, mut t1) = (major[0], major[1], self.t0 - ts, self.t1 - ts);
        if ln > lm {
            // the "major" found is the short one: turn a quarter (the minor of the swapped frame is the old major, reversed)
            mx = minor[0];
            my = minor[1];
            std::mem::swap(&mut lm, &mut ln);
            t0 += std::f64::consts::PI / 2.0;
            t1 += std::f64::consts::PI / 2.0;
            if cross(minor, [-major[0], -major[1]]) < 0.0 {
                (t0, t1) = (-t1, -t0);
            }
        } else if cross(major, minor) < 0.0 {
            (t0, t1) = (-t1, -t0);
        }
        let full = self.full();
        (mx, my, js::min(1.0, js::max(1e-6, ln / lm)), if full { 0.0 } else { t0 }, if full { TAU } else { t1 })
    }
}

/// `runsOf(curves, tol)`: group the curves that start where the one before ended.
fn runs_of(curves: &[Curve], tol: f64) -> Vec<&[Curve]> {
    let mut runs = Vec::new();
    let mut from = 0usize;
    for (i, pair) in curves.windows(2).enumerate() {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else { continue };
        if !near(end_of(a), start_of(b), tol) {
            let next = i.saturating_add(1);
            runs.push(curves.get(from..next).unwrap_or(&[]));
            from = next;
        }
    }
    if from < curves.len() {
        runs.push(curves.get(from..).unwrap_or(&[]));
    }
    runs
}

/// `flatten(q, out)`: a curve as points (for fills), its start left out.
fn flatten(q: &Curve, out: &mut Vec<Pt>) {
    match q {
        Curve::Line { b, .. } => out.push(*b),
        Curve::Bez(p) => {
            for i in 1..=24usize {
                out.push(bez_at(p, jsv::us2f(i) / 24.0));
            }
        }
        Curve::Ell { c, u, v, t0, t1 } => {
            let steps = js::max(4.0, ((t1 - t0).abs() / (std::f64::consts::PI / 24.0)).ceil());
            // a piece is one turn at most: the count is small; a wild one is cut at a loop's own limit
            let n = jsv::f2us(steps.min(jsv::us2f(MAX_LOOP)));
            for i in 1..=n {
                out.push(ell_at(*c, *u, *v, t0 + ((t1 - t0) * jsv::us2f(i)) / steps));
            }
        }
    }
}

/// How many objects of each kind were made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub poly: usize,
    pub line: usize,
    pub circle: usize,
    pub arc: usize,
    pub ellipse: usize,
    pub spline: usize,
    pub hatch: usize,
}
impl Counts {
    /// The kinds in the reference's order, with their counts.
    pub fn list(&self) -> [(&'static str, usize); 7] {
        [
            ("poly", self.poly),
            ("line", self.line),
            ("circle", self.circle),
            ("arc", self.arc),
            ("ellipse", self.ellipse),
            ("spline", self.spline),
            ("hatch", self.hatch),
        ]
    }
    pub fn total(&self) -> usize {
        self.list().iter().fold(0usize, |n, (_, k)| n.saturating_add(*k))
    }
    fn slot(&mut self, kind: &str) -> Option<&mut usize> {
        Some(match kind {
            "poly" => &mut self.poly,
            "line" => &mut self.line,
            "circle" => &mut self.circle,
            "arc" => &mut self.arc,
            "ellipse" => &mut self.ellipse,
            "spline" => &mut self.spline,
            "hatch" => &mut self.hatch,
            _ => return None,
        })
    }
}

/// `buildObjects`'s options.
#[derive(Clone, Copy, Debug)]
pub struct BuildOpts<'a> {
    /// drawing units per mm of the file
    pub k: f64,
    /// where the file's lower-left corner goes
    pub at: P2,
    /// the file's groups as layers
    pub layers: bool,
    pub default_layer: &'a str,
}
impl Default for BuildOpts<'_> {
    fn default() -> Self {
        BuildOpts { k: 1.0, at: P2::new(0.0, 0.0), layers: false, default_layer: "0" }
    }
}

/// `buildObjects`'s result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Built {
    /// the objects, as `doc.add` takes them
    pub objects: Vec<Value>,
    /// the kind each object was counted as, one per object
    pub kinds: Vec<&'static str>,
    /// the groups that became layers, in the order first met
    pub layer_names: Vec<String>,
    pub counts: Counts,
}

/// `cvSpline(ctrl, { degree })` of spline.js, for an open curve without weights: a spline object on that control
/// polygon with clamped uniform knots (None when a point is not a number).
fn cv_spline(ctrl: &[(f64, f64)], degree: usize) -> Option<Value> {
    let c: Vec<&(f64, f64)> = ctrl.iter().filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
    let p = degree.clamp(1, 5);
    if c.len() < p.saturating_add(1) {
        return None;
    }
    let spans = c.len().saturating_sub(p);
    let mut knots: Vec<Value> = Vec::new();
    knots.extend((0..=p).map(|_| json!(0)));
    knots.extend((1..spans).map(|i| json!(i)));
    knots.extend((0..=p).map(|_| json!(spans)));
    let pts: Vec<Value> = c.iter().map(|q| json!({ "x": num(q.0), "y": num(q.1) })).collect();
    Some(json!({ "type": "spline", "degree": p, "closed": false, "ctrl": pts, "knots": knots }))
}

/// `buildObjects(data, { k, at, layers, defaultLayer })`: the objects for the file, placed and scaled.
pub fn build_objects(data: &SvgData, o: &BuildOpts<'_>) -> Built {
    let k = o.k;
    let place = |p: Pt| (o.at.x + p[0] * k, o.at.y + p[1] * k);
    let mut out = Built::default();
    let tol = 1e-7 * js::max(js::max(data.w, data.h), 1e-9);
    let mut seen: HashSet<&str> = HashSet::new();
    for it in &data.items {
        let own = it.layer.as_deref().filter(|l| o.layers && !l.is_empty());
        let layer = own.unwrap_or(o.default_layer);
        if let Some(l) = own
            && seen.insert(l)
        {
            out.layer_names.push(l.to_string());
        }
        let color = color_of(it.stroke.as_deref().or(it.fill.as_deref()));
        let add = |out: &mut Built, mut e: Value, kind: &'static str| {
            if let Some(m) = e.as_object_mut() {
                m.insert("layer".into(), Value::String(layer.to_string()));
                m.insert("color".into(), color.clone());
            }
            out.objects.push(e);
            out.kinds.push(kind);
            if let Some(n) = out.counts.slot(kind) {
                *n = n.saturating_add(1);
            }
        };
        let line = |a: Pt, b: Pt| {
            let (a, b) = (place(a), place(b));
            json!({ "type": "line", "x1": num(a.0), "y1": num(a.1), "x2": num(b.0), "y2": num(b.1) })
        };
        let ellipse = |q: &Ell| {
            let (mx, my, ratio, t0, t1) = q.entity();
            let c = place(q.c);
            json!({ "type": "ellipse", "cx": num(c.0), "cy": num(c.1), "mx": num(mx * k), "my": num(my * k), "ratio": num(ratio), "t0": num(t0), "t1": num(t1) })
        };
        let runs = runs_of(&it.curves, tol);
        for run in runs.iter().copied() {
            let simple = run.iter().all(|q| match q {
                Curve::Line { .. } => true,
                Curve::Bez(_) => false,
                Curve::Ell { .. } => Ell::of(q).is_some_and(|e| e.circle().is_some() && (e.t1 - e.t0 - TAU).abs() > 1e-9),
            });
            if let [q] = run
                && let Some(e) = Ell::of(q)
            {
                let c = place(e.c);
                match e.circle() {
                    Some((r, _)) if e.full() => {
                        add(&mut out, json!({ "type": "circle", "cx": num(c.0), "cy": num(c.1), "r": num(r * k) }), "circle")
                    }
                    // a lone circular arc, counter-clockwise from its start to its end as drawn
                    Some((r, ccw)) => {
                        let at = |t: f64| (e.u[1] * t.jcos() + e.v[1] * t.jsin()).jatan2(e.u[0] * t.jcos() + e.v[0] * t.jsin());
                        let (a0, a1) = (at(e.t0), at(e.t1));
                        let turn = |x: f64| ((x % TAU) + TAU) % TAU;
                        let (from, to) = if ccw { (a0, a1) } else { (a1, a0) };
                        add(
                            &mut out,
                            json!({ "type": "arc", "cx": num(c.0), "cy": num(c.1), "r": num(r * k), "a0": num(turn(from)), "a1": num(turn(to)) }),
                            "arc",
                        );
                    }
                    None => add(&mut out, ellipse(&e), "ellipse"),
                }
                continue;
            }
            let one_line = matches!(run, [Curve::Line { .. }]);
            if simple && !run.is_empty() && !one_line {
                let mut pts: Vec<(f64, f64, f64)> = Vec::with_capacity(run.len().saturating_add(1));
                for q in run.iter() {
                    let s = place(start_of(q));
                    let b = Ell::of(q).and_then(|e| e.circle().map(|(_, ccw)| e.bulge(ccw))).unwrap_or(0.0);
                    pts.push((s.0, s.1, b));
                }
                if let Some(q) = run.last() {
                    let e = place(end_of(q));
                    pts.push((e.0, e.1, 0.0));
                }
                let closed = match (pts.first(), pts.last()) {
                    (Some(a), Some(b)) => pts.len() > 2 && near([a.0, a.1], [b.0, b.1], tol * k * 10.0),
                    _ => false,
                };
                if closed {
                    pts.pop();
                }
                let pts: Vec<Value> = pts.iter().map(|p| json!({ "x": num(p.0), "y": num(p.1), "b": num(p.2) })).collect();
                add(&mut out, json!({ "type": "poly", "closed": closed, "pts": pts }), "poly");
                continue;
            }
            // curves of other kinds, one object each
            for q in run.iter() {
                match q {
                    Curve::Line { a, b } => add(&mut out, line(*a, *b), "line"),
                    Curve::Bez(p) => {
                        let ctrl: Vec<(f64, f64)> = p.iter().map(|p| place(*p)).collect();
                        if let Some(s) = cv_spline(&ctrl, p.len().saturating_sub(1)) {
                            add(&mut out, s, "spline");
                        }
                    }
                    Curve::Ell { .. } => {
                        let Some(e) = Ell::of(q) else { continue };
                        let c = place(e.c);
                        match e.circle() {
                            // as the reference has it: a circle piece met in a run with other curves is counted as an
                            // arc, and an arc there gets both its angles 0
                            Some((r, _)) if e.full() => {
                                add(&mut out, json!({ "type": "circle", "cx": num(c.0), "cy": num(c.1), "r": num(r * k) }), "arc");
                            }
                            Some((r, _)) => {
                                add(
                                    &mut out,
                                    json!({ "type": "arc", "cx": num(c.0), "cy": num(c.1), "r": num(r * k), "a0": 0, "a1": 0 }),
                                    "arc",
                                );
                            }
                            None => add(&mut out, ellipse(&e), "ellipse"),
                        }
                    }
                }
            }
        }
        if let Some(fill) = it.fill.as_deref() {
            // a fill: a solid hatch of the pieces of the shape
            let mut loops: Vec<Value> = Vec::new();
            for run in &runs {
                let Some(first) = run.first() else { continue };
                let mut pts = vec![start_of(first)];
                for q in run.iter() {
                    if pts.len() > MAX_LOOP {
                        break;
                    }
                    flatten(q, &mut pts);
                }
                if pts.len() < 3 {
                    continue;
                }
                let flat: Vec<Value> = pts
                    .iter()
                    .take(MAX_LOOP)
                    .flat_map(|p| {
                        let q = place(*p);
                        [num(q.0), num(q.1)]
                    })
                    .collect();
                loops.push(Value::Array(flat));
            }
            if !loops.is_empty() {
                out.objects.push(json!({ "type": "hatch", "loops": loops, "solid": true, "layer": layer, "color": color_of(Some(fill)) }));
                out.kinds.push("hatch");
                out.counts.hatch = out.counts.hatch.saturating_add(1);
            }
        }
    }
    out
}

/// `cleanBlockName(s)`: a file's name as a block name: no extension, no character a name cannot have, 60 characters
/// at most; "SVG" when nothing is left.
pub fn clean_block_name(s: &str) -> String {
    // .replace(/\.[^.]+$/, ''): the last dot and what follows, when something does
    let stem = match s.rfind('.') {
        Some(i) if i.saturating_add(1) < s.len() => s.get(..i).unwrap_or(s),
        _ => s,
    };
    let kept: String = stem
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`' | '\u{0}'..='\u{1f}'))
        .collect();
    let words: Vec<&str> = kept.split(js::is_ws).filter(|w| !w.is_empty()).collect();
    let name = js::slice16(&words.join(" "), 60);
    if name.is_empty() { "SVG".into() } else { name }
}

/// `placeSvg`'s options.
#[derive(Clone, Copy, Debug)]
pub struct PlaceOpts<'a> {
    /// drawing units per mm of the file
    pub k: f64,
    /// where the file's lower-left corner goes
    pub at: P2,
    /// the file's groups as layers
    pub layers: bool,
    /// one block of this name (made free with a number when it is taken) and its reference, instead of loose objects
    pub block: Option<&'a str>,
}

/// `placeSvg`'s result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    /// the objects added to the drawing (the block reference alone, for a block)
    pub ids: Vec<u64>,
    /// what was made and is in the drawing
    pub counts: Counts,
    pub block_name: Option<String>,
    /// objects the reference makes and this drawing cannot hold (splines): left out, nothing in their place
    pub left_out: usize,
}

/// `placeSvg(doc, data, opts)`: place the drawing: loose objects or one block; layers for the file's groups when asked.
/// One undo step.
pub fn place_svg(doc: &mut Doc, data: &SvgData, o: &PlaceOpts<'_>) -> Result<Placed, String> {
    let cur = if doc.current.layer.is_empty() { "0".to_string() } else { doc.current.layer.clone() };
    let local = o.block.is_some();
    let built = build_objects(
        data,
        &BuildOpts {
            k: o.k,
            at: if local { P2::new(0.0, 0.0) } else { o.at },
            layers: o.layers,
            default_layer: if local { "0" } else { &cur },
        },
    );
    // what the drawing can hold
    let mut counts = Counts::default();
    let mut left_out = 0usize;
    let mut ents: Vec<Entity> = Vec::with_capacity(built.objects.len());
    for (v, kind) in built.objects.iter().zip(built.kinds.iter()) {
        let e = Entity::from_value(v);
        if matches!(e.geo, Geo::Other) {
            left_out = left_out.saturating_add(1);
            continue;
        }
        if let Some(n) = counts.slot(kind) {
            *n = n.saturating_add(1);
        }
        ents.push(e);
    }
    if ents.is_empty() {
        // nothing the drawing can hold: no undo step, no empty block
        return Ok(Placed { left_out, ..Placed::default() });
    }
    let (lt, lw) = doc.current_style();
    let at = o.at;
    let block = o.block.map(clean_block_name);
    doc.change("SVGIN", |d| {
        let mut state = d.layer_state();
        let mut have: HashSet<String> = d.layers.keys().map(|n| n.to_lowercase()).collect();
        let mut made = false;
        for n in &built.layer_names {
            let low = n.to_lowercase();
            if have.insert(low) {
                state.list.push(Layer::from_state_value(&json!({
                    "name": n, "color": 7, "linetype": "Continuous", "lineweight": -3,
                    "on": true, "frozen": false, "locked": false, "plot": true
                })));
                made = true;
            }
        }
        if made {
            d.set_layer_state(&state)?;
        }
        // a group named as a layer that is there already, whatever its capitals, goes on that layer
        // (of two layers that differ in capitals only, the first is found, as the reference finds it)
        let mut names: HashMap<String, String> = HashMap::new();
        for n in d.layers.keys() {
            names.entry(n.to_lowercase()).or_insert_with(|| n.clone());
        }
        for e in &mut ents {
            let Some(l) = e.layer.as_deref().filter(|l| !l.is_empty() && *l != "0") else { continue };
            if let Some(real) = names.get(&l.to_lowercase()) {
                e.layer = Some(real.clone());
            }
        }
        let Some(base) = block else {
            let mut ids = Vec::with_capacity(ents.len());
            d.reserve(ents.len());
            for e in ents {
                ids.push(d.add_id(e)?);
            }
            return Ok(Placed { ids, counts, block_name: None, left_out });
        };
        let mut name = base.clone();
        let mut n = 1usize;
        while d.blocks.contains_key(&name) {
            n = n.saturating_add(1);
            name = format!("{base}-{n}");
        }
        d.define_block_owned(Block::new(&name, P2::new(0.0, 0.0), ents))?;
        let mut ins = json!({ "type": "insert", "layer": cur, "block": name, "x": num(at.x), "y": num(at.y), "sx": 1, "sy": 1, "rot": 0 });
        if let Some(m) = ins.as_object_mut() {
            if let Some(lt) = &lt {
                m.insert("lt".into(), Value::String(lt.clone()));
            }
            if let Some(lw) = lw {
                m.insert("lw".into(), num(lw));
            }
        }
        let id = d.add_id(Entity::from_value(&ins))?;
        Ok(Placed { ids: vec![id], counts, block_name: Some(name), left_out })
    })
    .map_err(|e| format!("{e:?}"))
}

// ---------------------------------------------------------------------------------- the file's bytes

/// `svgTextOf(bytes)` (svgin-cmd.js): the text of an SVG file's bytes; a zipped one (.svgz) is unzipped first. Errors:
/// `big` (more than [`MAX_BYTES`], zipped or unzipped) and `read` (a zip that is damaged).
pub fn svg_text_of(bytes: &[u8]) -> Result<String, SvgError> {
    if bytes.len() > MAX_BYTES {
        return Err(SvgError("big"));
    }
    let gz = bytes.len() > 2 && bytes.first() == Some(&0x1f) && bytes.get(1) == Some(&0x8b);
    let raw = if gz { gunzip(bytes)? } else { bytes.to_vec() };
    // TextDecoder('utf-8'): what is not UTF-8 becomes U+FFFD, a byte order mark is dropped
    let text = String::from_utf8_lossy(&raw);
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string())
}

/// One gzip member (RFC 1952) inflated, [`MAX_BYTES`] out at most; its check sum and length must agree and nothing may
/// follow it (`DecompressionStream('gzip')`).
fn gunzip(b: &[u8]) -> Result<Vec<u8>, SvgError> {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
    const BAD: SvgError = SvgError("read");
    let at = |i: usize| b.get(i).copied().ok_or(BAD);
    if at(2)? != 8 {
        return Err(BAD);
    }
    let flags = at(3)?;
    if flags & 0xe0 != 0 {
        return Err(BAD);
    }
    let mut i = 10usize;
    if flags & 4 != 0 {
        let n = usize::from(at(i)?) | (usize::from(at(i.saturating_add(1))?) << 8);
        i = i.saturating_add(2).saturating_add(n);
    }
    for bit in [8u8, 16] {
        if flags & bit != 0 {
            while at(i)? != 0 {
                i = i.saturating_add(1);
            }
            i = i.saturating_add(1);
        }
    }
    if flags & 2 != 0 {
        i = i.saturating_add(2);
    }
    let data = b.get(i..).ok_or(BAD)?;
    let mut st = DecompressorOxide::new();
    let mut out: Vec<u8> = vec![0; (64 * 1024).min(MAX_BYTES.saturating_add(1))];
    let (mut pos_in, mut pos_out) = (0usize, 0usize);
    loop {
        let input = data.get(pos_in..).unwrap_or(&[]);
        let (status, used_in, used_out) =
            decompress(&mut st, input, &mut out, pos_out, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF);
        pos_in = pos_in.saturating_add(used_in);
        pos_out = pos_out.saturating_add(used_out);
        if pos_out > MAX_BYTES {
            return Err(SvgError("big"));
        }
        match status {
            TINFLStatus::Done => break,
            TINFLStatus::HasMoreOutput => {
                // one byte past the cap is room enough to see that the cap is passed
                let grow = out.len().saturating_mul(2).min(MAX_BYTES.saturating_add(1));
                if grow <= out.len() {
                    return Err(SvgError("big"));
                }
                out.resize(grow, 0);
            }
            _ => return Err(BAD),
        }
    }
    out.truncate(pos_out);
    let tail = data.get(pos_in..).ok_or(BAD)?;
    let word = |k: usize| -> Option<u32> {
        Some(u32::from_le_bytes([
            *tail.get(k)?,
            *tail.get(k.saturating_add(1))?,
            *tail.get(k.saturating_add(2))?,
            *tail.get(k.saturating_add(3))?,
        ]))
    };
    let size = u32::try_from(out.len() & 0xffff_ffff).map_err(|_| BAD)?;
    if tail.len() != 8 || word(0) != Some(crate::zip::crc32(&out)) || word(4) != Some(size) {
        return Err(BAD);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgread::{Item, Unit};

    fn data(curves: Vec<Curve>) -> SvgData {
        SvgData {
            items: vec![Item { curves, stroke: Some("#ff0000".into()), fill: None, layer: None }],
            w: 10.0,
            h: 10.0,
            unit: Unit::File,
            skipped: Vec::new(),
            count: 0,
        }
    }
    fn line(a: Pt, b: Pt) -> Curve {
        Curve::Line { a, b }
    }

    /// Expected: 0.14.0 `buildObjects` under node on the same curves: a cubic and a quadratic Bezier as splines on
    /// their own control points with clamped knots.
    #[test]
    fn a_bezier_curve_is_a_spline_on_its_control_points() {
        let cubic = build_objects(&data(vec![Curve::Bez(vec![[0.0, 0.0], [1.0, 2.0], [3.0, 2.0], [4.0, 0.0]])]), &BuildOpts::default());
        assert_eq!(
            cubic.objects,
            [json!({ "type": "spline", "degree": 3, "closed": false,
                "ctrl": [{ "x": 0, "y": 0 }, { "x": 1, "y": 2 }, { "x": 3, "y": 2 }, { "x": 4, "y": 0 }],
                "knots": [0, 0, 0, 0, 1, 1, 1, 1], "layer": "0", "color": "#ff0000" })]
        );
        assert_eq!((cubic.counts.spline, cubic.kinds.as_slice()), (1, &["spline"][..]));
        let quad = build_objects(&data(vec![Curve::Bez(vec![[0.0, 0.0], [1.0, 2.0], [3.0, 0.0]])]), &BuildOpts::default());
        assert_eq!(quad.objects[0]["degree"], json!(2));
        assert_eq!(quad.objects[0]["knots"], json!([0, 0, 0, 1, 1, 1]));
        // a control point that is no number: no object (cvSpline answers null)
        let bad = build_objects(&data(vec![Curve::Bez(vec![[0.0, 0.0], [f64::NAN, 2.0], [3.0, 0.0]])]), &BuildOpts::default());
        assert!(bad.objects.is_empty());
    }

    /// Expected: 0.14.0 `buildObjects` under node: curves that start where the one before ended (within a ten
    /// millionth of the file's size) are one polyline; a gap starts another object.
    #[test]
    fn curves_that_run_on_are_one_polyline() {
        let d = data(vec![
            line([0.0, 0.0], [1.0, 0.0]),
            line([1.0, 0.0], [1.0, 1.0]),
            line([5.0, 5.0], [6.0, 5.0]),
            line([6.0, 5.0 + 5e-7], [7.0, 7.0]),
            line([7.0, 7.0 + 2e-6], [8.0, 8.0]),
        ]);
        let b = build_objects(&d, &BuildOpts::default());
        assert_eq!(
            b.objects,
            [
                json!({ "type": "poly", "closed": false, "pts": [{ "x": 0, "y": 0, "b": 0 }, { "x": 1, "y": 0, "b": 0 }, { "x": 1, "y": 1, "b": 0 }], "layer": "0", "color": "#ff0000" }),
                json!({ "type": "poly", "closed": false, "pts": [{ "x": 5, "y": 5, "b": 0 }, { "x": 6, "y": 5.0000005, "b": 0 }, { "x": 7, "y": 7, "b": 0 }], "layer": "0", "color": "#ff0000" }),
                json!({ "type": "line", "x1": 7, "y1": 7.000002, "x2": 8, "y2": 8, "layer": "0", "color": "#ff0000" }),
            ]
        );
        assert_eq!((b.counts.poly, b.counts.line, b.counts.total()), (2, 1, 3));
    }

    /// A fill's loop keeps 4,000 points at most (the reference's `MAX_LOOP`).
    #[test]
    fn a_loop_of_a_fill_is_cut_at_its_limit() {
        // a zigzag of 5,000 lines, each starting where the one before ended
        let at = |i: i32| [f64::from(i), f64::from(i % 2)];
        let curves: Vec<Curve> = (0..5000).map(|i| line(at(i), at(i + 1))).collect();
        let mut d = data(curves);
        d.items[0].fill = Some("#00ff00".into());
        let b = build_objects(&d, &BuildOpts::default());
        let hatch = b.objects.last().expect("the fill");
        assert_eq!(hatch["type"], json!("hatch"));
        assert_eq!(hatch["loops"][0].as_array().map(Vec::len), Some(2 * MAX_LOOP));
    }
}
