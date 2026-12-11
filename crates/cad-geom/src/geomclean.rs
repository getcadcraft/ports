//! geomclean.js (CadCraft 0.14.0, MW.25): CLEANUP's engine. It finds, and repairs on request, ends that almost meet
//! and lines that are almost level, plumb, parallel or square. Looking changes nothing: [`scan_geometry`] only reads;
//! [`apply_geom_clean`] is the one edit (one undo step).
//!
//! ```text
//! gap                two free ends closer than `gap` but not at the same place     corner | mid | a | b
//! short              an end that stops within `gap` of another object's body       extend
//! over               an end that runs past another object by less than `gap`       trim
//! level / plumb      a line (or straight polyline segment) within `angle` of 0° / 90° of the UCS, not exact
//!                                                                                  mid | a | b (the end held)
//! parallel / square  a line within `angle` of parallel / square to a line it shares an end with     turn
//! ```
//!
//! Never touched: exact differences (nothing to repair), gaps and angles larger than the tolerance, objects on locked
//! layers (the finding says so), block contents and linked drawings (counted in [`NotChecked`]), splines and ellipses
//! (counted). The ends are found through a grid (cell = the gap), never by comparing every pair.
//!
//! The UCS is the engine's (`cc-engine`, `ucs.rs`), so its angle comes in with the options ([`ScanOpts::ucs_ang`],
//! [`plan_geom_clean`]'s `ucs_ang`) where the reference reads `activeUcs(doc)` itself.
//!
//! Bounds the reference does not have: a grid query that would walk more than [`MAX_SPAN`] cells along an axis (a
//! gap typed far below the drawing's coordinates) looks at every entry instead, and an object whose box does not fit
//! the grid's numbers is tried for every query; the reference's loops do not end there.

use std::collections::{HashMap, HashSet};

use cc_cad::doc::{Doc, DocError};
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_geom::P2;

use crate::edit::{extend_entity, trim_entity};
use crate::geom::{Bounds, EPS, PI, TAU, arc_range};
use crate::jsmath::JsMath;
use crate::pick::{dist_to_entity, entity_bounds, valid_bounds};

/// A typed angle above this many degrees is held to it (a bigger turn is a design change).
pub const MAX_ANGLE: f64 = 10.0;
/// Radians: a smaller error is "exact".
const ANG_EPS: f64 = 1e-10;
/// The most cells a grid query walks along one axis before it looks at every entry instead.
pub const MAX_SPAN: usize = 64;
const HALF_PI: f64 = PI / 2.0;

/// What CLEANUP looks for, in the reference's order (`KINDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Gap,
    Short,
    Over,
    Level,
    Plumb,
    Parallel,
    Square,
}

/// `KINDS`
pub const KINDS: [Kind; 7] = [Kind::Gap, Kind::Short, Kind::Over, Kind::Level, Kind::Plumb, Kind::Parallel, Kind::Square];

impl Kind {
    /// The reference's name for it (`geomclean.kind.<key>` is its word).
    pub fn key(self) -> &'static str {
        match self {
            Kind::Gap => "gap",
            Kind::Short => "short",
            Kind::Over => "over",
            Kind::Level => "level",
            Kind::Plumb => "plumb",
            Kind::Parallel => "parallel",
            Kind::Square => "square",
        }
    }
    /// A kind by its name.
    pub fn of(key: &str) -> Option<Kind> {
        KINDS.into_iter().find(|k| k.key() == key)
    }
}

/// A repair a finding offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    /// both ends to where the two straight runs cross
    Corner,
    /// both ends to the middle (gap); turn about the middle (level, plumb)
    Mid,
    /// the first end onto the second (gap); hold the first end (level, plumb)
    A,
    /// the second end onto the first (gap); hold the second end (level, plumb)
    B,
    Extend,
    Trim,
    /// turn about the shared end
    Turn,
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::Corner => "corner",
            Choice::Mid => "mid",
            Choice::A => "a",
            Choice::B => "b",
            Choice::Extend => "extend",
            Choice::Trim => "trim",
            Choice::Turn => "turn",
        }
    }
}

/// Why a finding is not, or was not, repaired (`geomclean.reason.<key>` is its words).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// on a locked layer
    Locked,
    /// not editable here
    NoEdit,
    /// changed by another repair of the same plan: scan again
    Changed,
    /// two arcs: no repair offered
    Arcs,
    /// an arc is joined at an end that would move
    Arc,
    /// no repair found
    None,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Reason::Locked => "locked",
            Reason::NoEdit => "noedit",
            Reason::Changed => "changed",
            Reason::Arcs => "arcs",
            Reason::Arc => "arc",
            Reason::None => "none",
        }
    }
}

/// Which end of an object: its start or its end (`'s'` / `'e'`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum W {
    S,
    E,
}

/// One end of one object, where the scan saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndRef {
    pub id: u64,
    pub w: W,
    pub x: f64,
    pub y: f64,
}

/// What a repair needs to know about its finding (`finding.info`).
#[derive(Clone, Debug, PartialEq)]
pub enum Info {
    /// two free ends, and where their straight runs cross when that is close to both
    Gap { a: EndRef, b: EndRef, corner: Option<P2> },
    /// short / over: the end, where it goes, the object as repaired and the object it goes to
    End { id: u64, w: W, to: P2, entity: Box<Entity>, target: u64 },
    /// level / plumb: segment `i` of the object, its error (radians, + = counter-clockwise of the axis) and the
    /// quarter turn it is nearest to
    Axis { id: u64, i: usize, dev: f64, k: f64 },
    /// parallel / square: the line that turns about its end `w` at `pivot`, by `dev`, and the line it follows
    Turn { id: u64, w: W, dev: f64, reference: u64, pivot: P2 },
}

/// One thing found.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    pub ids: Vec<u64>,
    pub at: P2,
    /// the gap, or the distance an end moves, in drawing units; the angle error in degrees
    pub size: f64,
    /// `fix.choices`
    pub choices: Vec<Choice>,
    /// `fix.def`: the repair made when none is chosen (two arcs: none)
    pub def: Option<Choice>,
    pub locked: bool,
    pub reason: Option<Reason>,
    pub info: Info,
}

/// What the scan passed over (`notChecked`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotChecked {
    pub splines: usize,
    pub ellipses: usize,
    pub blocks: usize,
    pub linked: usize,
}

/// `{ gap, angle }`: the tolerances, the angle in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerances {
    pub gap: f64,
    pub angle: f64,
}

/// What [`scan_geometry`] is asked (`opts`, and the UCS the reference reads off the drawing).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScanOpts {
    /// the largest gap to look for (`None`, or not a number above zero: the drawing's own, [`default_tolerances`])
    pub gap: Option<f64>,
    /// the largest angle error in degrees, held to [`MAX_ANGLE`] (`None`, or not above zero: 0.5)
    pub angle: Option<f64>,
    /// the kinds to look for (empty: all)
    pub kinds: Vec<Kind>,
    /// the active UCS's angle (`activeUcs(doc)?.ang || 0`)
    pub ucs_ang: f64,
}

/// What a scan found.
#[derive(Clone, Debug, PartialEq)]
pub struct Scan {
    /// by kind in [`KINDS`]' order, the smallest first
    pub findings: Vec<Finding>,
    pub not_checked: NotChecked,
    /// the gap used
    pub gap: f64,
    /// the angle used, in degrees
    pub angle: f64,
    /// lines, arcs and polylines looked at
    pub looked: usize,
}

/// `defaultTolerances(doc)`: the drawing's own size → the gap (half a percent of the extents' diagonal, held between
/// 0.01 mm and 2 mm where the units are known; 0.01 for an empty drawing) and 0.5°.
pub fn default_tolerances(doc: &Doc) -> Tolerances {
    let mut any = false;
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for e in doc.entities() {
        let q = entity_bounds(e, Some(&doc.blocks));
        if valid_bounds(&q) {
            any = true;
            min_x = js::min(min_x, q.min_x);
            max_x = js::max(max_x, q.max_x);
            min_y = js::min(min_y, q.min_y);
            max_y = js::max(max_y, q.max_y);
        }
    }
    let (w, h) = if any { (max_x - min_x, max_y - min_y) } else { (0.0, 0.0) };
    let size = js::hypot(w, h);
    let mut gap = if size > 0.0 { size * 0.005 } else { 0.01 };
    let units = doc.meta.get("units").filter(|u| js::truthy(Some(u))).map(js::to_js_string).unwrap_or_default().to_lowercase();
    let mm = match units.as_str() {
        "mm" => Some(1.0),
        "cm" => Some(10.0),
        "m" => Some(1000.0),
        "km" => Some(1e6),
        "in" | "inch" | "inches" => Some(25.4),
        "ft" | "feet" | "foot" => Some(304.8),
        "yd" => Some(914.4),
        _ => None,
    };
    if let Some(mm) = mm {
        gap = js::min(js::max(gap, 0.01 / mm), 2.0 / mm);
    }
    Tolerances { gap, angle: 0.5 }
}

// ------------------------------------------------------------------------------------------------------ the objects

#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    w: W,
    x: f64,
    y: f64,
}

/// `ends(e)`: the two ends of a line, an arc or an open polyline of two points or more.
fn ends(e: &Entity) -> Option<[End; 2]> {
    match &e.geo {
        Geo::Line(l) => Some([End { w: W::S, x: l.x1, y: l.y1 }, End { w: W::E, x: l.x2, y: l.y2 }]),
        Geo::Arc(a) => {
            let (a0, a1) = arc_range(a.a0, a.a1);
            Some([
                End { w: W::S, x: a.cx + a0.jcos() * a.r, y: a.cy + a0.jsin() * a.r },
                End { w: W::E, x: a.cx + a1.jcos() * a.r, y: a.cy + a1.jsin() * a.r },
            ])
        }
        Geo::Poly(p) if !p.is_closed() && p.pts.len() >= 2 => {
            let (first, last) = (p.pts.first()?, p.pts.last()?);
            Some([End { w: W::S, x: first.x, y: first.y }, End { w: W::E, x: last.x, y: last.y }])
        }
        _ => None,
    }
}

fn end_of(e: &Entity, w: W) -> Option<End> {
    ends(e).and_then(|pair| pair.into_iter().find(|q| q.w == w))
}

/// `setEnd(e, w, x, y)`: the object with that end at (x, y); an arc keeps its circle and takes the angle.
fn set_end(e: &Entity, w: W, x: f64, y: f64) -> Entity {
    let mut o = e.clone();
    match &mut o.geo {
        Geo::Line(l) => {
            if w == W::S {
                l.x1 = x;
                l.y1 = y;
            } else {
                l.x2 = x;
                l.y2 = y;
            }
        }
        Geo::Arc(a) => {
            let ang = (y - a.cy).jatan2(x - a.cx);
            if w == W::S {
                a.a0 = ang;
            } else {
                a.a1 = ang;
            }
        }
        Geo::Poly(p) => {
            let at = if w == W::S { p.pts.first_mut() } else { p.pts.last_mut() };
            if let Some(v) = at {
                v.x = x;
                v.y = y;
            }
        }
        _ => {}
    }
    o
}

/// `flat(e)`: a line whose two ends are at one height.
fn flat(e: &Entity) -> bool {
    js::or(e.num("z1"), 0.0) == js::or(e.num("z2"), 0.0)
}

fn is_line(e: &Entity) -> bool {
    matches!(e.geo, Geo::Line(_))
}
fn is_arc(e: &Entity) -> bool {
    matches!(e.geo, Geo::Arc(_))
}
fn line_of(e: &Entity) -> Option<&cc_cad::entity::Line> {
    if let Geo::Line(l) = &e.geo { Some(l) } else { None }
}

/// `endDir(e, w)`: the direction a line or polyline runs into its end `w` (unit vector), or `None` when that last
/// piece is curved or has no length.
fn end_dir(e: &Entity, w: W) -> Option<P2> {
    let (a, b) = match &e.geo {
        Geo::Line(l) => {
            if w == W::S {
                (P2::new(l.x2, l.y2), P2::new(l.x1, l.y1))
            } else {
                (P2::new(l.x1, l.y1), P2::new(l.x2, l.y2))
            }
        }
        Geo::Poly(p) => {
            let n = p.pts.len();
            if w == W::S {
                let (first, second) = (p.pts.first()?, p.pts.get(1)?);
                if first.bulge().abs() > 1e-12 {
                    return None;
                }
                (second.p(), first.p())
            } else {
                let (before, last) = (p.pts.get(n.checked_sub(2)?)?, p.pts.last()?);
                if before.bulge().abs() > 1e-12 {
                    return None;
                }
                (before.p(), last.p())
            }
        }
        _ => return None,
    };
    let l = js::hypot(b.x - a.x, b.y - a.y);
    (l > 0.0).then(|| P2::new((b.x - a.x) / l, (b.y - a.y) / l))
}

/// `crossAt(p, d, q, e)`: where the straight run through `p` with direction `d` meets the line through `q` with
/// direction `e`, or `None` when they do not cross.
fn cross_at(p: P2, d: P2, q: P2, e: P2) -> Option<P2> {
    let den = d.x * e.y - d.y * e.x;
    if den.abs() < 1e-9 {
        return None;
    }
    let t = ((q.x - p.x) * e.y - (q.y - p.y) * e.x) / den;
    Some(P2::new(p.x + d.x * t, p.y + d.y * t))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seg {
    i: usize,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
}

/// `segmentsOf(e)`: the straight segments of a line (at one height) or a polyline (a segment with a bulge is curved:
/// left out).
fn segments_of(e: &Entity) -> Vec<Seg> {
    match &e.geo {
        Geo::Line(l) => {
            if flat(e) {
                vec![Seg { i: 0, ax: l.x1, ay: l.y1, bx: l.x2, by: l.y2 }]
            } else {
                Vec::new()
            }
        }
        Geo::Poly(p) => {
            let n = p.pts.len();
            let closed = p.is_closed();
            if n == 0 || (closed && n < 3) {
                return Vec::new();
            }
            let last = if closed { n } else { n.saturating_sub(1) };
            let mut out = Vec::new();
            for (i, v) in p.pts.iter().enumerate().take(last) {
                let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
                let Some(q) = p.pts.get(next) else { continue };
                if v.bulge().abs() > 1e-12 {
                    continue;
                }
                out.push(Seg { i, ax: v.x, ay: v.y, bx: q.x, by: q.y });
            }
            out
        }
        _ => Vec::new(),
    }
}

/// `withSeg(e, i, a, b)`: the object with segment `i` running from `a` to `b`.
fn with_seg(e: &Entity, i: usize, a: P2, b: P2) -> Entity {
    let mut o = e.clone();
    match &mut o.geo {
        Geo::Line(l) => {
            l.x1 = a.x;
            l.y1 = a.y;
            l.x2 = b.x;
            l.y2 = b.y;
        }
        Geo::Poly(p) => {
            let n = p.pts.len();
            if let Some(v) = p.pts.get_mut(i) {
                v.x = a.x;
                v.y = a.y;
            }
            let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
            if let Some(v) = p.pts.get_mut(next) {
                v.x = b.x;
                v.y = b.y;
            }
        }
        _ => {}
    }
    o
}

// -------------------------------------------------------------------------------------------------------- the grids

/// `Math.floor(v)` as a map key (`-0` and `0` are one cell); `None` for a number no cell has.
fn cell(v: f64) -> Option<u64> {
    let f = v.floor() + 0.0;
    f.is_finite().then(|| f.to_bits())
}

/// The cells from `floor(lo)` to `floor(hi)`, in order; `None` when they cannot be walked (not numbers, more than
/// [`MAX_SPAN`], or too large to count one by one).
fn span(lo: f64, hi: f64) -> Option<Vec<u64>> {
    let (i0, i1) = (lo.floor(), hi.floor());
    if !i0.is_finite() || !i1.is_finite() {
        return None;
    }
    let mut out = Vec::new();
    let mut i = i0;
    while i <= i1 {
        if out.len() >= MAX_SPAN {
            return None;
        }
        out.push((i + 0.0).to_bits());
        let next = i + 1.0;
        if next <= i {
            return None;
        }
        i = next;
    }
    Some(out)
}

/// `pointGrid(items, cs)`: a grid of points, cell size `cs`; [`PointGrid::near`] gives the entries within `r`.
struct PointGrid {
    cs: f64,
    cells: HashMap<(u64, u64), Vec<usize>>,
    pts: Vec<(f64, f64)>,
}

impl PointGrid {
    fn new(pts: Vec<(f64, f64)>, cs: f64) -> PointGrid {
        let mut cells: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        for (k, (x, y)) in pts.iter().enumerate() {
            if let (Some(i), Some(j)) = (cell(x / cs), cell(y / cs)) {
                cells.entry((i, j)).or_default().push(k);
            }
        }
        PointGrid { cs, cells, pts }
    }
    /// The entries within `r` of (x, y), cell by cell in the reference's order.
    fn near(&self, x: f64, y: f64, r: f64) -> Vec<usize> {
        let within = |k: &usize| self.pts.get(*k).is_some_and(|(px, py)| js::hypot(px - x, py - y) <= r);
        let (Some(is), Some(js_)) = (span((x - r) / self.cs, (x + r) / self.cs), span((y - r) / self.cs, (y + r) / self.cs)) else {
            // too many cells to walk: every entry is tried (see the module doc)
            if !(x.is_finite() && y.is_finite() && r.is_finite()) {
                return Vec::new();
            }
            return (0..self.pts.len()).filter(within).collect();
        };
        let mut out = Vec::new();
        for i in &is {
            for j in &js_ {
                if let Some(c) = self.cells.get(&(*i, *j)) {
                    out.extend(c.iter().copied().filter(within));
                }
            }
        }
        out
    }
}

/// `boxGrid(items, cs)`: a grid of bounding boxes; a box that would cover too many cells is kept in a short list
/// tried for every query.
struct BoxGrid {
    cs: f64,
    cells: HashMap<(u64, u64), Vec<usize>>,
    big: Vec<usize>,
    boxes: Vec<Bounds>,
}

impl BoxGrid {
    fn new(boxes: Vec<Bounds>, cs: f64) -> BoxGrid {
        let mut cells: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        let mut big = Vec::new();
        for (k, b) in boxes.iter().enumerate() {
            let (i0, i1, j0, j1) = ((b.min_x / cs).floor(), (b.max_x / cs).floor(), (b.min_y / cs).floor(), (b.max_y / cs).floor());
            let count = (i1 - i0 + 1.0) * (j1 - j0 + 1.0);
            let walk = if count > 256.0 || !count.is_finite() { None } else { span(i0, i1).zip(span(j0, j1)) };
            match walk {
                Some((is, js_)) => {
                    for i in &is {
                        for j in &js_ {
                            cells.entry((*i, *j)).or_default().push(k);
                        }
                    }
                }
                None => big.push(k),
            }
        }
        BoxGrid { cs, cells, big, boxes }
    }
    /// The boxes within `r` of (x, y), each once: cell by cell, then the big ones.
    fn hit(&self, x: f64, y: f64, r: f64) -> Vec<usize> {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut out = Vec::new();
        let mut take = |k: usize| {
            if seen.insert(k)
                && let Some(b) = self.boxes.get(k)
                && x >= b.min_x - r
                && x <= b.max_x + r
                && y >= b.min_y - r
                && y <= b.max_y + r
            {
                out.push(k);
            }
        };
        match span((x - r) / self.cs, (x + r) / self.cs).zip(span((y - r) / self.cs, (y + r) / self.cs)) {
            Some((is, js_)) => {
                for i in &is {
                    for j in &js_ {
                        if let Some(c) = self.cells.get(&(*i, *j)) {
                            c.iter().copied().for_each(&mut take);
                        }
                    }
                }
                self.big.iter().copied().for_each(&mut take);
            }
            None => {
                if x.is_finite() && y.is_finite() && r.is_finite() {
                    (0..self.boxes.len()).for_each(&mut take);
                }
            }
        }
        out
    }
}

/// `lockedWhy(doc, e)`: why an object cannot be repaired, if it cannot.
fn locked_why(doc: &Doc, e: &Entity) -> Option<Reason> {
    let locked_only = doc.layers.get(e.layer_str()).is_some_and(|l| l.locked) && doc.visible(e);
    if locked_only {
        Some(Reason::Locked)
    } else if doc.editable(e) {
        None
    } else {
        Some(Reason::NoEdit)
    }
}

/// `axisDev(ax, ay, bx, by, ua)`: the segment's direction relative to the UCS and its nearest quarter turn → (k,
/// dev); dev in radians, + = counter-clockwise of the axis.
fn axis_dev(ax: f64, ay: f64, bx: f64, by: f64, ua: f64) -> (f64, f64) {
    let th = (by - ay).jatan2(bx - ax) - ua;
    let k = js::round(th / HALF_PI);
    (k, th - k * HALF_PI)
}

/// `k % 2 === 0`
fn even(k: f64) -> bool {
    k % 2.0 == 0.0
}

// ----------------------------------------------------------------------------------------------------------- the scan

/// One end in the scan's list, with the key the reference orders ends by (`id + w`, compared as text).
struct ScanEnd {
    id: u64,
    w: W,
    x: f64,
    y: f64,
    key: String,
}

/// `scanGeometry(doc, ids, opts)`: what is found in the open space among the objects that can be seen; with `ids`,
/// only findings that touch one of them. Nothing is changed.
pub fn scan_geometry(doc: &Doc, ids: Option<&[u64]>, opts: &ScanOpts) -> Scan {
    let def = default_tolerances(doc);
    let gap = opts.gap.filter(|g| g.is_finite() && *g > 0.0).unwrap_or(def.gap);
    let ang_deg = opts.angle.filter(|a| a.is_finite() && *a > 0.0).map_or(def.angle, |a| js::min(a, MAX_ANGLE));
    let angle = ang_deg * PI / 180.0;
    let has = |k: Kind| opts.kinds.is_empty() || opts.kinds.contains(&k);
    let want: Option<HashSet<u64>> = ids.map(|v| v.iter().copied().collect());
    let wanted = |id: u64| want.as_ref().is_none_or(|w| w.contains(&id));
    let blocks = Some(&doc.blocks);
    let ua = opts.ucs_ang;

    let mut not_checked = NotChecked::default();
    let mut ents: Vec<&Entity> = Vec::new();
    for e in doc.entities() {
        if !doc.visible(e) {
            continue;
        }
        match &e.geo {
            Geo::Line(_) | Geo::Arc(_) | Geo::Poly(_) => ents.push(e),
            Geo::Ellipse(_) => not_checked.ellipses = not_checked.ellipses.saturating_add(1),
            Geo::Insert(ins) => {
                if doc.blocks.get(&ins.block).is_some_and(|b| b.xref.is_some()) {
                    not_checked.linked = not_checked.linked.saturating_add(1);
                } else {
                    not_checked.blocks = not_checked.blocks.saturating_add(1);
                }
            }
            _ if e.typ() == "spline" => not_checked.splines = not_checked.splines.saturating_add(1),
            _ => {}
        }
    }
    let by_id: HashMap<u64, &Entity> = ents.iter().filter_map(|e| e.id.map(|id| (id, *e))).collect();
    let get = |id: u64| by_id.get(&id).copied();

    let mut findings: Vec<Finding> = Vec::new();
    let mut mk = |kind: Kind, ids: Vec<u64>, at: P2, size: f64, choices: Vec<Choice>, def: Option<Choice>, info: Info| {
        let why = ids.iter().find_map(|id| doc.get(*id).and_then(|e| locked_why(doc, e)));
        findings.push(Finding { kind, ids, at, size, choices, def, locked: why.is_some(), reason: why, info });
    };
    // "the same place"
    let jt = js::max(EPS, gap * 1e-6);
    let mut end_list: Vec<ScanEnd> = Vec::new();
    for e in &ents {
        let (Some(id), Some(pair)) = (e.id, ends(e)) else { continue };
        for p in pair {
            end_list.push(ScanEnd { id, w: p.w, x: p.x, y: p.y, key: format!("{id}{}", if p.w == W::S { 's' } else { 'e' }) });
        }
    }
    let grid = PointGrid::new(end_list.iter().map(|en| (en.x, en.y)).collect(), gap);
    // other ends at the same place
    let joined = |k: usize| -> Vec<usize> {
        match end_list.get(k) {
            Some(en) => grid.near(en.x, en.y, jt).into_iter().filter(|o| *o != k).collect(),
            None => Vec::new(),
        }
    };
    // ends already in a finding
    let mut used: HashSet<usize> = HashSet::new();

    // ---- gap: free ends a little apart, nearest pairs first
    if has(Kind::Gap) {
        let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
        for (ka, a) in end_list.iter().enumerate() {
            for kb in grid.near(a.x, a.y, gap) {
                let Some(b) = end_list.get(kb) else { continue };
                if kb == ka || b.key <= a.key {
                    continue;
                }
                if a.id == b.id {
                    // the two ends of one object: only a polyline of three points or more can close on itself
                    let closes = get(a.id).is_some_and(|e| matches!(&e.geo, Geo::Poly(p) if p.pts.len() >= 3));
                    if !closes {
                        continue;
                    }
                }
                if !wanted(a.id) && !wanted(b.id) {
                    continue;
                }
                let d = js::hypot(a.x - b.x, a.y - b.y);
                if d <= jt {
                    continue;
                }
                pairs.push((ka, kb, d));
            }
        }
        pairs.sort_by(|p, q| p.2.partial_cmp(&q.2).unwrap_or(std::cmp::Ordering::Equal));
        for (ka, kb, d) in pairs {
            if used.contains(&ka) || used.contains(&kb) {
                continue;
            }
            // an end already joined to something is not a free end
            if !joined(ka).is_empty() || !joined(kb).is_empty() {
                continue;
            }
            let (Some(a), Some(b)) = (end_list.get(ka), end_list.get(kb)) else { continue };
            let (Some(ea), Some(eb)) = (get(a.id), get(b.id)) else { continue };
            used.insert(ka);
            used.insert(kb);
            let (pa, pb) = (P2::new(a.x, a.y), P2::new(b.x, b.y));
            let mut corner = None;
            // two straight runs: where they cross, if that is close to both ends
            if a.id != b.id
                && let (Some(da), Some(db)) = (end_dir(ea, a.w), end_dir(eb, b.w))
                && let Some(x) = cross_at(pa, da, pb, db)
                && js::hypot(x.x - a.x, x.y - a.y) <= gap * 1.5
                && js::hypot(x.x - b.x, x.y - b.y) <= gap * 1.5
            {
                corner = Some(x);
            }
            let mut choices = Vec::new();
            if corner.is_some() {
                choices.push(Choice::Corner);
            }
            if !is_arc(ea) && !is_arc(eb) {
                choices.push(Choice::Mid);
            }
            if !is_arc(ea) {
                choices.push(Choice::A);
            }
            if !is_arc(eb) {
                choices.push(Choice::B);
            }
            let def = choices.first().copied();
            let ids = if a.id == b.id { vec![a.id] } else { vec![a.id, b.id] };
            let info = Info::Gap { a: EndRef { id: a.id, w: a.w, x: a.x, y: a.y }, b: EndRef { id: b.id, w: b.w, x: b.x, y: b.y }, corner };
            mk(Kind::Gap, ids, P2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), d, choices, def, info);
        }
    }

    // ---- short / over: a free end near another object's body
    if has(Kind::Short) || has(Kind::Over) {
        let cs = js::max(gap * 4.0, 1e-12);
        let mut boxed: Vec<&Entity> = Vec::new();
        let mut boxes: Vec<Bounds> = Vec::new();
        for e in &ents {
            let b = entity_bounds(e, blocks);
            if valid_bounds(&b) {
                boxed.push(e);
                boxes.push(b);
            }
        }
        let hits = BoxGrid::new(boxes, cs);
        for (k, en) in end_list.iter().enumerate() {
            let Some(a) = get(en.id) else { continue };
            if !wanted(en.id) {
                continue;
            }
            if used.contains(&k) || !joined(k).is_empty() {
                continue;
            }
            // an end on a curved segment: left alone
            if let Geo::Poly(p) = &a.geo {
                let at = if en.w == W::S { Some(0) } else { p.pts.len().checked_sub(2) };
                if at.and_then(|i| p.pts.get(i)).is_some_and(|v| v.bulge().abs() > 1e-12) {
                    continue;
                }
            }
            let Some(ei) = ends(a) else { continue };
            let p = P2::new(en.x, en.y);
            // (kind, size, the object repaired, the object it goes to, where the end goes)
            let mut best: Option<(Kind, f64, Entity, u64, P2)> = None;
            for kb in hits.hit(en.x, en.y, gap) {
                let Some(b) = boxed.get(kb).copied() else { continue };
                let Some(b_id) = b.id else { continue };
                if b_id == en.id {
                    continue;
                }
                let dd = dist_to_entity(b, p, blocks);
                if !(dd > jt) || dd > gap {
                    continue;
                }
                // an end of b close by is a gap, not a short end (and is never an end of the same place)
                if ends(b).is_some_and(|qs| qs.iter().any(|q| js::hypot(q.x - en.x, q.y - en.y) <= gap)) {
                    continue;
                }
                for kind in [Kind::Short, Kind::Over] {
                    if !has(kind) {
                        continue;
                    }
                    let cutter = [b.clone()];
                    let repaired = if kind == Kind::Short {
                        extend_entity(a, &cutter, p, blocks, false).filter(|x| x.typ() == a.typ())
                    } else {
                        trim_entity(a, &cutter, p, blocks)
                            .and_then(|t| if t.len() == 1 { t.into_iter().next() } else { None })
                            .filter(|x| x.typ() == a.typ())
                    };
                    let Some(mut r) = repaired else { continue };
                    // two lines: the exact crossing, in place of the geometry's rounded one
                    if is_line(a)
                        && flat(b)
                        && let Some(bl) = line_of(b)
                        && let Some(d) = end_dir(a, en.w)
                        && let Some(x) = cross_at(p, d, P2::new(bl.x1, bl.y1), P2::new(bl.x2 - bl.x1, bl.y2 - bl.y1))
                        && let Some(q) = end_of(&r, en.w)
                        && js::hypot(x.x - q.x, x.y - q.y) < 1e-6
                    {
                        r = set_end(a, en.w, x.x, x.y);
                    }
                    let Some([o0, o1]) = ends(&r) else { continue };
                    let [i0, i1] = ei;
                    let (m0, m1) = (js::hypot(o0.x - i0.x, o0.y - i0.y), js::hypot(o1.x - i1.x, o1.y - i1.y));
                    let (far, other, to) = if m0 > m1 { (m0, m1, o0) } else { (m1, m0, o1) };
                    if !(far > jt) || far > gap * (1.0 + 1e-9) || other > jt {
                        continue;
                    }
                    if best.as_ref().is_none_or(|(_, size, ..)| far < *size) {
                        best = Some((kind, far, r, b_id, P2::new(to.x, to.y)));
                    }
                    break;
                }
            }
            if let Some((kind, size, r, target, to)) = best {
                used.insert(k);
                let choice = if kind == Kind::Short { Choice::Extend } else { Choice::Trim };
                let info = Info::End { id: en.id, w: en.w, to, entity: Box::new(r), target };
                mk(kind, vec![en.id, target], p, size, vec![choice], Some(choice), info);
            }
        }
    }

    // ---- level / plumb: a straight segment a little off an axis
    let mut level_seen: HashSet<u64> = HashSet::new();
    if has(Kind::Level) || has(Kind::Plumb) {
        for e in &ents {
            let Some(id) = e.id else { continue };
            if !wanted(id) {
                continue;
            }
            for s in segments_of(e) {
                let len = js::hypot(s.bx - s.ax, s.by - s.ay);
                if len <= jt {
                    continue;
                }
                let (k, dev) = axis_dev(s.ax, s.ay, s.bx, s.by, ua);
                if dev.abs() <= ANG_EPS || dev.abs() > angle {
                    continue;
                }
                let kind = if even(k) { Kind::Level } else { Kind::Plumb };
                if !has(kind) {
                    continue;
                }
                level_seen.insert(id);
                // a line joined to something at one end only turns about that end
                let joined_ends = match (is_line(e), ends(e)) {
                    (true, Some(pair)) => {
                        pair.map(|q| grid.near(q.x, q.y, jt).into_iter().any(|o| end_list.get(o).is_some_and(|o| o.id != id)))
                    }
                    _ => [false, false],
                };
                let def = match joined_ends {
                    [true, false] => Choice::A,
                    [false, true] => Choice::B,
                    _ => Choice::Mid,
                };
                let at = P2::new((s.ax + s.bx) / 2.0, (s.ay + s.by) / 2.0);
                let info = Info::Axis { id, i: s.i, dev, k };
                mk(kind, vec![id], at, dev.abs() * 180.0 / PI, vec![Choice::Mid, Choice::A, Choice::B], Some(def), info);
            }
        }
    }

    // ---- parallel / square: a line a little off its neighbour at a shared end
    if has(Kind::Parallel) || has(Kind::Square) {
        let mut seen_pair: HashSet<(u64, u64)> = HashSet::new();
        // the direction leaving the shared end
        let dir =
            |l: &cc_cad::entity::Line, w: W| if w == W::S { (l.y2 - l.y1).jatan2(l.x2 - l.x1) } else { (l.y1 - l.y2).jatan2(l.x1 - l.x2) };
        for (k, en) in end_list.iter().enumerate() {
            let Some(a) = get(en.id) else { continue };
            let Some(al) = line_of(a).filter(|_| flat(a)) else { continue };
            for ko in joined(k) {
                let Some(o) = end_list.get(ko) else { continue };
                let Some(b) = get(o.id) else { continue };
                let Some(bl) = line_of(b).filter(|_| flat(b)) else { continue };
                if o.id == en.id {
                    continue;
                }
                if !wanted(en.id) && !wanted(o.id) {
                    continue;
                }
                if !seen_pair.insert((en.id.min(o.id), en.id.max(o.id))) {
                    continue;
                }
                // already a level / plumb finding
                if level_seen.contains(&en.id) || level_seen.contains(&o.id) {
                    continue;
                }
                let (la, lb) = (js::hypot(al.x2 - al.x1, al.y2 - al.y1), js::hypot(bl.x2 - bl.x1, bl.y2 - bl.y1));
                if la <= jt || lb <= jt {
                    continue;
                }
                let mut diff = dir(al, en.w) - dir(bl, o.w);
                diff -= js::round(diff / TAU) * TAU;
                // k: 0 / ±2 collinear-ish, ±1 square
                let kq = js::round(diff / HALF_PI);
                let dev = diff - kq * HALF_PI;
                if dev.abs() <= ANG_EPS || dev.abs() > angle {
                    continue;
                }
                let kind = if even(kq) { Kind::Parallel } else { Kind::Square };
                if !has(kind) {
                    continue;
                }
                // the shorter line turns about the shared end (ties: the later one)
                let a_moves = la < lb || (la == lb && en.id > o.id);
                let (mover, mover_id, mover_w, ref_id, mdev) =
                    if a_moves { (a, en.id, en.w, o.id, dev) } else { (b, o.id, o.w, en.id, -dev) };
                let Some(other) = ends(mover).and_then(|pair| pair.into_iter().find(|q| q.w != mover_w)) else { continue };
                let at = P2::new((other.x + en.x) / 2.0, (other.y + en.y) / 2.0);
                let info = Info::Turn { id: mover_id, w: mover_w, dev: mdev, reference: ref_id, pivot: P2::new(en.x, en.y) };
                mk(kind, vec![mover_id, ref_id], at, dev.abs() * 180.0 / PI, vec![Choice::Turn], Some(Choice::Turn), info);
            }
        }
    }
    findings.sort_by(|p, q| p.kind.cmp(&q.kind).then_with(|| p.size.partial_cmp(&q.size).unwrap_or(std::cmp::Ordering::Equal)));
    Scan { findings, not_checked, gap, angle: ang_deg, looked: ents.len() }
}

// -------------------------------------------------------------------------------------------------------- the repairs

/// `snapUnit(v)`: a cosine or sine that is 0 or ±1 but for rounding, exactly.
fn snap_unit(v: f64) -> f64 {
    if v.abs() < 1e-15 {
        0.0
    } else if (v.abs() - 1.0).abs() < 1e-15 {
        js::sign(v)
    } else {
        v
    }
}

/// What [`plan_geom_clean`] worked out: nothing is changed yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// the objects to write, each once, in the order they were first changed
    pub updates: Vec<(u64, Entity)>,
    /// the findings repaired, by their place in the list given
    pub fixed: Vec<usize>,
    /// the findings left as they are, by their place in the list given, with the reason
    pub skipped: Vec<(usize, Reason)>,
}

/// The plan's working state: the objects as the repairs so far leave them.
struct Work<'a> {
    doc: &'a Doc,
    order: Vec<u64>,
    ents: HashMap<u64, Entity>,
    touched: HashSet<u64>,
    jt: f64,
    ua: f64,
    grid_cs: f64,
    /// the original ends of every object that can be seen, for dragging a neighbour along (made when first asked)
    grid: Option<(PointGrid, Vec<u64>)>,
}

/// An end found at a place: whose, which, and the object as it is now.
struct Neighbour {
    id: u64,
    w: W,
    e: Entity,
}

impl Work<'_> {
    /// `cur(id)`: the object as the plan has it so far.
    fn cur(&self, id: u64) -> Option<&Entity> {
        self.ents.get(&id).or_else(|| self.doc.get(id))
    }
    /// `endsAt(p, exceptId)`: the other ends at a place, checked against the working copies.
    fn ends_at(&mut self, p: P2, except: u64) -> Vec<Neighbour> {
        if self.grid.is_none() {
            let mut pts = Vec::new();
            let mut owners = Vec::new();
            for e in self.doc.entities() {
                let (Some(id), true) = (e.id, self.doc.visible(e)) else { continue };
                for q in ends(e).into_iter().flatten() {
                    pts.push((q.x, q.y));
                    owners.push(id);
                }
            }
            self.grid = Some((PointGrid::new(pts, self.grid_cs), owners));
        }
        let Some((grid, owners)) = self.grid.as_ref() else { return Vec::new() };
        let mut out: Vec<Neighbour> = Vec::new();
        for k in grid.near(p.x, p.y, self.jt) {
            let Some(id) = owners.get(k).copied() else { continue };
            if id == except {
                continue;
            }
            let Some(c) = self.cur(id) else { continue };
            for q in ends(c).into_iter().flatten() {
                if js::hypot(q.x - p.x, q.y - p.y) <= self.jt && !out.iter().any(|o| o.id == id && o.w == q.w) {
                    out.push(Neighbour { id, w: q.w, e: c.clone() });
                }
            }
        }
        out
    }
    fn commit(&mut self, list: Vec<(u64, Entity)>) {
        for (id, e) in list {
            if self.ents.insert(id, e).is_none() {
                self.order.push(id);
            }
            self.touched.insert(id);
        }
    }

    /// `turn(id, i, hold, dirv, flatAxis)`: turn segment `i` of object `id` so it runs along `dirv`, holding one end
    /// or the middle; what is joined at the ends that move is dragged along.
    fn turn(&mut self, id: u64, i: usize, hold: Choice, dirv: P2, flat_axis: bool) -> Result<Vec<(u64, Entity)>, Reason> {
        let e = self.cur(id).cloned().ok_or(Reason::Changed)?;
        let s = segments_of(&e).into_iter().find(|x| x.i == i).ok_or(Reason::Changed)?;
        let (a, b) = (P2::new(s.ax, s.ay), P2::new(s.bx, s.by));
        let len = js::hypot(b.x - a.x, b.y - a.y);
        let sign = if (b.x - a.x) * dirv.x + (b.y - a.y) * dirv.y >= 0.0 { 1.0 } else { -1.0 };
        // the new direction a → b
        let (dx, dy) = (dirv.x * sign, dirv.y * sign);
        let m = P2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let (p, da, db) = match hold {
            Choice::A => (a, 0.0, len),
            Choice::B => (b, -len, 0.0),
            _ => (m, -len / 2.0, len / 2.0),
        };
        // new ends along the line through p with direction (dx, dy): lengths kept from the pivot
        let mut a2 = P2::new(p.x + dx * da, p.y + dy * da);
        let mut b2 = P2::new(p.x + dx * db, p.y + dy * db);
        let (ua, line) = (self.ua, is_line(&e));
        // one neighbour exactly on an axis: slide along it
        let slide = |w: &mut Work<'_>, old: P2, nu: P2| -> P2 {
            if !line {
                return nu;
            }
            let ns = w.ends_at(old, id);
            let [n] = ns.as_slice() else { return nu };
            let Some(nb) = line_of(&n.e).filter(|_| flat(&n.e)) else { return nu };
            let (nk, ndev) = axis_dev(nb.x1, nb.y1, nb.x2, nb.y2, ua);
            if ndev.abs() > ANG_EPS {
                return nu;
            }
            let (ex, ey) = (nb.x2 - nb.x1, nb.y2 - nb.y1);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-12 * js::hypot(ex, ey) {
                return nu;
            }
            let t = ((nb.x1 - p.x) * ey - (nb.y1 - p.y) * ex) / den;
            let mut q = P2::new(p.x + dx * t, p.y + dy * t);
            // an axis neighbour: its own coordinate exactly
            if flat_axis {
                if even(nk) {
                    q.y = nb.y1;
                } else {
                    q.x = nb.x1;
                }
            }
            if js::hypot(q.x - nu.x, q.y - nu.y) <= js::max(4.0 * js::hypot(nu.x - old.x, nu.y - old.y), 1e-9) { q } else { nu }
        };
        if hold != Choice::A {
            a2 = slide(self, a, a2);
        }
        if hold != Choice::B {
            b2 = slide(self, b, b2);
        }
        // the coordinate that the turn made equal, exactly
        if flat_axis {
            let same = |v: f64, r: f64| (v - r).abs() < 1e-9 * (len + 1.0);
            if dy == 0.0 {
                match hold {
                    Choice::A => b2.y = a.y,
                    Choice::B => a2.y = b.y,
                    _ => {
                        if same(a2.y, m.y) {
                            a2.y = m.y;
                        }
                        if same(b2.y, m.y) {
                            b2.y = m.y;
                        }
                    }
                }
            } else if dx == 0.0 {
                match hold {
                    Choice::A => b2.x = a.x,
                    Choice::B => a2.x = b.x,
                    _ => {
                        if same(a2.x, m.x) {
                            a2.x = m.x;
                        }
                        if same(b2.x, m.x) {
                            b2.x = m.x;
                        }
                    }
                }
            }
        }
        let mut list = vec![(id, with_seg(&e, i, a2, b2))];
        // drag what is joined at the ends that moved (line and polyline ends); a locked neighbour stops the repair
        let mut dragged: Vec<(u64, Entity)> = Vec::new();
        for (old, nu) in [(a, a2), (b, b2)] {
            if js::hypot(nu.x - old.x, nu.y - old.y) <= 0.0 {
                continue;
            }
            for n in self.ends_at(old, id) {
                if !self.doc.get(n.id).is_some_and(|o| self.doc.editable(o)) {
                    return Err(Reason::Locked);
                }
                if is_arc(&n.e) {
                    return Err(Reason::Arc);
                }
                let from = dragged.iter().find(|x| x.0 == n.id).map_or(&n.e, |x| &x.1);
                let moved = set_end(from, n.w, nu.x, nu.y);
                dragged.push((n.id, moved));
            }
        }
        list.extend(dragged);
        Ok(list)
    }
}

/// `planGeomClean(doc, findings, picks, opts)`: plan every repair in `findings`, in order. `picks[i]` is the choice for
/// `findings[i]` (`None`, absent or one the finding does not offer: its default). A repair whose objects an earlier
/// repair of the same plan changed is skipped ("changed": scan again). `gap` is the scan's (`None`, or zero: the
/// drawing's own); `ucs_ang` the active UCS's angle. Nothing is changed.
pub fn plan_geom_clean(doc: &Doc, findings: &[Finding], picks: &[Option<Choice>], gap: Option<f64>, ucs_ang: f64) -> Plan {
    let gap = gap.filter(|g| *g != 0.0 && !g.is_nan()).unwrap_or_else(|| default_tolerances(doc).gap);
    let jt = js::max(EPS, gap * 1e-6);
    let ua = ucs_ang;
    let mut w =
        Work { doc, order: Vec::new(), ents: HashMap::new(), touched: HashSet::new(), jt, ua, grid_cs: js::max(gap, 1e-12), grid: None };
    let mut plan = Plan::default();
    for (idx, f) in findings.iter().enumerate() {
        let picked = picks.get(idx).copied().flatten().filter(|c| f.choices.contains(c));
        let choice = picked.or(f.def);
        match repair(&mut w, f, choice) {
            Ok(list) => {
                w.commit(list);
                plan.fixed.push(idx);
            }
            Err(reason) => plan.skipped.push((idx, reason)),
        }
    }
    let Work { order, mut ents, .. } = w;
    for id in order {
        if let Some(e) = ents.remove(&id) {
            plan.updates.push((id, e));
        }
    }
    plan
}

/// One finding's repair: the objects to write, or why it is left as it is.
fn repair(w: &mut Work<'_>, f: &Finding, choice: Option<Choice>) -> Result<Vec<(u64, Entity)>, Reason> {
    if f.locked {
        return Err(f.reason.unwrap_or(Reason::Locked));
    }
    // a stale angle finding is caught by its own check below
    let angle_kind = matches!(f.kind, Kind::Level | Kind::Plumb);
    if f.ids.iter().any(|id| w.doc.get(*id).is_none() || (w.touched.contains(id) && !angle_kind)) {
        return Err(Reason::Changed);
    }
    let moved = |p: Option<End>, x: f64, y: f64| p.is_none_or(|p| js::hypot(p.x - x, p.y - y) > 1e-12);
    let list: Vec<(u64, Entity)> = match &f.info {
        Info::Gap { a, b, corner } => {
            let (Some(ea), Some(eb)) = (w.cur(a.id), w.cur(b.id)) else { return Err(Reason::Changed) };
            let (pa, pb) = (end_of(ea, a.w), end_of(eb, b.w));
            if moved(pa, a.x, a.y) || moved(pb, b.x, b.y) {
                return Err(Reason::Changed);
            }
            let (Some(pa), Some(pb)) = (pa, pb) else { return Err(Reason::Changed) };
            match (choice, corner) {
                (Some(Choice::Corner), Some(c)) => vec![(a.id, set_end(ea, a.w, c.x, c.y)), (b.id, set_end(eb, b.w, c.x, c.y))],
                (Some(Choice::Mid), _) => {
                    let m = P2::new((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
                    if a.id == b.id {
                        vec![(a.id, set_end(&set_end(ea, a.w, m.x, m.y), b.w, m.x, m.y))]
                    } else {
                        vec![(a.id, set_end(ea, a.w, m.x, m.y)), (b.id, set_end(eb, b.w, m.x, m.y))]
                    }
                }
                (Some(Choice::A), _) if !is_arc(ea) => vec![(a.id, set_end(ea, a.w, pb.x, pb.y))],
                (Some(Choice::B), _) if !is_arc(eb) => vec![(b.id, set_end(eb, b.w, pa.x, pa.y))],
                _ => return Err(Reason::Arcs),
            }
        }
        Info::End { id, w: which, entity, .. } => {
            let e = w.cur(*id).ok_or(Reason::Changed)?;
            if moved(end_of(e, *which), f.at.x, f.at.y) {
                return Err(Reason::Changed);
            }
            vec![(*id, (**entity).clone())]
        }
        Info::Axis { id, i, dev, .. } => {
            let e = w.cur(*id).ok_or(Reason::Changed)?;
            let s = segments_of(e).into_iter().find(|x| x.i == *i).ok_or(Reason::Changed)?;
            let (k, now) = axis_dev(s.ax, s.ay, s.bx, s.by, w.ua);
            if (now - dev).abs() > 1e-12 {
                return Err(Reason::Changed);
            }
            let th = k * HALF_PI + w.ua;
            let dirv = P2::new(snap_unit(th.jcos()), snap_unit(th.jsin()));
            let hold = match choice {
                Some(Choice::A) => Choice::A,
                Some(Choice::B) => Choice::B,
                _ => Choice::Mid,
            };
            let flat_axis = w.ua == 0.0;
            w.turn(*id, *i, hold, dirv, flat_axis)?
        }
        Info::Turn { id, w: which, dev, reference, pivot } => {
            let (Some(e), Some(r0)) = (w.cur(*id), w.cur(*reference)) else { return Err(Reason::Changed) };
            let (Some(l), true) = (line_of(e), is_line(r0)) else { return Err(Reason::Changed) };
            if moved(end_of(e, *which), pivot.x, pivot.y) {
                return Err(Reason::Changed);
            }
            let th = (l.y2 - l.y1).jatan2(l.x2 - l.x1) - dev;
            let dirv = P2::new(th.jcos(), th.jsin());
            w.turn(*id, 0, if *which == W::S { Choice::A } else { Choice::B }, dirv, false)?
        }
    };
    // every object written must be editable and not yet changed
    for (id, _) in &list {
        if w.touched.contains(id) && !f.ids.contains(id) {
            return Err(Reason::Changed);
        }
        if !w.doc.get(*id).is_some_and(|o| w.doc.editable(o)) {
            return Err(Reason::Locked);
        }
    }
    Ok(list)
}

/// `applyGeomClean(doc, plan, label)`: write the plan's objects, one undo step → how many objects the plan changes.
pub fn apply_geom_clean(doc: &mut Doc, plan: &Plan, label: &str) -> Result<usize, DocError> {
    if plan.updates.is_empty() {
        return Ok(0);
    }
    doc.change(label, |d| {
        for (id, e) in &plan.updates {
            if d.get(*id).is_some() {
                d.update(*id, e.clone())?;
            }
        }
        Ok(())
    })?;
    Ok(plan.updates.len())
}

/// Every number here was measured by running CadCraft 0.14.0's `geomclean.js` under node on the same drawing (the
/// reference ships no tests of its own for it). Beyond these, 6,400 random drawings (18,344 findings, each planned
/// with its defaults and with random choices) were compared number for number against the reference's results.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Value {
        json!({"type": "line", "layer": "0", "x1": x1, "y1": y1, "x2": x2, "y2": y2})
    }
    fn on(layer: &str, mut e: Value) -> Value {
        e["layer"] = json!(layer);
        e
    }
    /// A drawing with layers `0`, `Locked` (locked) and `Off` (off), block `B` and linked drawing `X`.
    fn drawing(ents: Vec<Value>, meta: Value) -> Doc {
        let mut d = Doc::new();
        d.load(&json!({
            "layers": [{"name": "0"}, {"name": "Locked", "locked": true}, {"name": "Off", "on": false}],
            "blocks": [
                {"name": "B", "base": {"x": 0, "y": 0}, "entities": [line(0.0, 0.0, 1.0, 0.0)]},
                {"name": "X", "base": {"x": 0, "y": 0}, "entities": [], "xref": {"path": "x.dwg"}}
            ],
            "entities": ents,
            "meta": meta
        }));
        d
    }
    fn doc(ents: Vec<Value>) -> Doc {
        drawing(ents, json!({}))
    }
    fn with_gap(gap: f64) -> ScanOpts {
        ScanOpts { gap: Some(gap), ..ScanOpts::default() }
    }
    fn only(gap: f64, kinds: &[Kind]) -> ScanOpts {
        ScanOpts { gap: Some(gap), kinds: kinds.to_vec(), ..ScanOpts::default() }
    }
    fn xy(d: &Doc, id: u64) -> [f64; 4] {
        match d.get(id).map(|e| &e.geo) {
            Some(Geo::Line(l)) => [l.x1, l.y1, l.x2, l.y2],
            _ => [f64::NAN; 4],
        }
    }
    fn line_xy(e: &Entity) -> [f64; 4] {
        if let Geo::Line(l) = &e.geo { [l.x1, l.y1, l.x2, l.y2] } else { [f64::NAN; 4] }
    }
    /// The plan with these choices, as (fixed, skipped, the lines written).
    #[allow(clippy::type_complexity)]
    fn plan(d: &Doc, s: &Scan, picks: &[Option<Choice>]) -> (Vec<usize>, Vec<(usize, Reason)>, Vec<(u64, [f64; 4])>) {
        let p = plan_geom_clean(d, &s.findings, picks, Some(s.gap), 0.0);
        (p.fixed.clone(), p.skipped.clone(), p.updates.iter().map(|(id, e)| (*id, line_xy(e))).collect())
    }

    #[test]
    fn the_names_are_the_references() {
        assert_eq!(KINDS.map(Kind::key), ["gap", "short", "over", "level", "plumb", "parallel", "square"]);
        assert_eq!(Kind::of("plumb"), Some(Kind::Plumb));
        assert_eq!(Kind::of("nope"), None);
        assert_eq!([Choice::Corner, Choice::Mid, Choice::A, Choice::B].map(Choice::key), ["corner", "mid", "a", "b"]);
        assert_eq!([Choice::Extend, Choice::Trim, Choice::Turn].map(Choice::key), ["extend", "trim", "turn"]);
        let reasons = [Reason::Locked, Reason::NoEdit, Reason::Changed, Reason::Arcs, Reason::Arc, Reason::None];
        assert_eq!(reasons.map(Reason::key), ["locked", "noedit", "changed", "arcs", "arc", "none"]);
    }

    #[test]
    fn the_tolerances_come_from_the_drawings_size_and_units() {
        assert_eq!(default_tolerances(&doc(vec![])), Tolerances { gap: 0.01, angle: 0.5 }, "an empty drawing");
        // extents 300 by 400: the diagonal is 500, half a percent of it 2.5
        let ents = || vec![line(0.0, 0.0, 300.0, 0.0), line(0.0, 0.0, 0.0, 400.0)];
        assert_eq!(default_tolerances(&doc(ents())).gap, 2.5);
        // with known units the gap is held between 0.01 mm and 2 mm
        for (units, gap) in [
            ("mm", 2.0),
            ("m", 0.002),
            ("in", 0.07874015748031496),
            ("ft", 0.006561679790026247),
            ("km", 0.000002),
            ("cm", 0.2),
            ("yd", 0.0021872265966754157),
            ("Feet", 0.006561679790026247),
            ("furlong", 2.5),
        ] {
            assert_eq!(default_tolerances(&drawing(ents(), json!({ "units": units }))).gap, gap, "{units}");
        }
        let tiny = drawing(vec![line(0.0, 0.0, 0.3, 0.0), line(0.0, 0.0, 0.0, 0.4)], json!({"units": "mm"}));
        assert_eq!(default_tolerances(&tiny).gap, 0.01);
    }

    #[test]
    fn a_corner_a_little_open_is_a_gap_that_closes_four_ways() {
        // the third line meets the first exactly at the origin: that end is not found
        let d = doc(vec![line(0.0, 0.0, 10.0, 0.0), line(10.3, 0.2, 10.3, 10.0), line(0.0, 0.0, 0.0, 10.0)]);
        let s = scan_geometry(&d, None, &with_gap(0.5));
        assert_eq!((s.gap, s.angle, s.looked, s.not_checked), (0.5, 0.5, 3, NotChecked::default()));
        assert_eq!(s.findings.len(), 1);
        let f = s.findings.first().expect("the gap");
        assert_eq!((f.kind, f.ids.as_slice(), f.at, f.size), (Kind::Gap, [1u64, 2].as_slice(), P2::new(10.15, 0.1), 0.3605551275463995));
        assert_eq!((f.choices.as_slice(), f.def), ([Choice::Corner, Choice::Mid, Choice::A, Choice::B].as_slice(), Some(Choice::Corner)));
        assert!(!f.locked && f.reason.is_none());
        let corner = Some(P2::new(10.3, 0.0));
        let (a, b) = (EndRef { id: 1, w: W::E, x: 10.0, y: 0.0 }, EndRef { id: 2, w: W::S, x: 10.3, y: 0.2 });
        assert_eq!(f.info, Info::Gap { a, b, corner });
        // the default: both ends to where the two lines cross
        assert_eq!(plan(&d, &s, &[]).2, [(1, [0.0, 0.0, 10.3, 0.0]), (2, [10.3, 0.0, 10.3, 10.0])]);
        assert_eq!(plan(&d, &s, &[Some(Choice::Mid)]).2, [(1, [0.0, 0.0, 10.15, 0.1]), (2, [10.15, 0.1, 10.3, 10.0])]);
        assert_eq!(plan(&d, &s, &[Some(Choice::A)]).2, [(1, [0.0, 0.0, 10.3, 0.2])]);
        assert_eq!(plan(&d, &s, &[Some(Choice::B)]).2, [(2, [10.0, 0.0, 10.3, 10.0])]);
        // a choice the finding does not offer is its default
        assert_eq!(plan(&d, &s, &[Some(Choice::Turn)]).2, plan(&d, &s, &[]).2);
        // wider than the gap: nothing to repair
        let wide = doc(vec![line(0.0, 0.0, 10.0, 0.0), line(10.6, 0.0, 10.6, 10.0)]);
        assert!(scan_geometry(&wide, None, &with_gap(0.5)).findings.is_empty());
    }

    #[test]
    fn an_arc_keeps_its_circle_and_two_arcs_get_no_repair() {
        let half = std::f64::consts::FRAC_PI_2;
        let arc = |cx: f64, cy: f64, a0: f64, a1: f64| json!({"type": "arc", "layer": "0", "cx": cx, "cy": cy, "r": 5, "a0": a0, "a1": a1});
        // a line's end 0.2 from an arc's: only the line's end can move
        let d = doc(vec![line(0.0, 0.0, 10.0, 0.0), arc(10.2, 5.0, -half, half)]);
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Gap]));
        let f = s.findings.first().expect("the gap");
        assert_eq!((f.size, f.choices.as_slice(), f.def), (0.1999999999999975, [Choice::A].as_slice(), Some(Choice::A)));
        assert_eq!(plan(&d, &s, &[]).2, [(1, [0.0, 0.0, 10.199999999999998, 0.0])]);
        // two arcs: found, nothing offered, left with the reason
        let d = doc(vec![arc(0.0, 0.0, 0.0, half), arc(10.2, 0.0, half, std::f64::consts::PI)]);
        let s = scan_geometry(&d, None, &with_gap(0.5));
        let f = s.findings.first().expect("the gap");
        assert_eq!((f.kind, f.size, f.choices.len(), f.def), (Kind::Gap, 0.1999999999999993, 0, None));
        let (fixed, skipped, updates) = plan(&d, &s, &[]);
        assert!(fixed.is_empty() && updates.is_empty());
        assert_eq!(skipped, [(0, Reason::Arcs)]);
    }

    #[test]
    fn a_polyline_that_almost_closes_on_itself_is_one_gap() {
        let d = doc(vec![json!({"type": "poly", "layer": "0", "pts": [
            {"x": 0, "y": 0, "b": 0}, {"x": 10, "y": 0, "b": 0}, {"x": 10, "y": 10, "b": 0}, {"x": 0.2, "y": 0.1, "b": 0}
        ]})]);
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Gap]));
        let f = s.findings.first().expect("the gap");
        assert_eq!((f.ids.as_slice(), f.at, f.size), ([1u64].as_slice(), P2::new(0.1, 0.05), 0.223606797749979));
        assert_eq!((f.choices.as_slice(), f.def), ([Choice::Mid, Choice::A, Choice::B].as_slice(), Some(Choice::Mid)));
        let p = plan_geom_clean(&d, &s.findings, &[], Some(s.gap), 0.0);
        let pts: Vec<(f64, f64)> = match p.updates.first().map(|u| &u.1.geo) {
            Some(Geo::Poly(poly)) => poly.pts.iter().map(|v| (v.x, v.y)).collect(),
            _ => Vec::new(),
        };
        assert_eq!(pts, [(0.1, 0.05), (10.0, 0.0), (10.0, 10.0), (0.1, 0.05)], "both ends to the middle");
        // a line's own two ends are never a gap, however short it is
        let short = doc(vec![line(0.0, 0.0, 0.3, 0.0)]);
        assert!(scan_geometry(&short, None, &only(0.5, &[Kind::Gap])).findings.is_empty());
    }

    #[test]
    fn an_end_that_stops_short_or_runs_past_is_extended_or_trimmed() {
        let base = || line(0.0, 0.0, 20.0, 0.0);
        let d = doc(vec![base(), line(5.0, 10.0, 5.0, 0.3)]);
        let s = scan_geometry(&d, None, &with_gap(0.5));
        let f = s.findings.first().expect("short");
        assert_eq!((f.kind, f.ids.as_slice(), f.at, f.size), (Kind::Short, [2u64, 1].as_slice(), P2::new(5.0, 0.3), 0.3));
        assert_eq!((f.choices.as_slice(), f.def), ([Choice::Extend].as_slice(), Some(Choice::Extend)));
        assert!(matches!(&f.info, Info::End { id: 2, w: W::E, to, target: 1, .. } if *to == P2::new(5.0, 0.0)));
        assert_eq!(plan(&d, &s, &[]).2, [(2, [5.0, 10.0, 5.0, 0.0])]);
        let d = doc(vec![base(), line(5.0, 10.0, 5.0, -0.3)]);
        let s = scan_geometry(&d, None, &with_gap(0.5));
        let f = s.findings.first().expect("over");
        assert_eq!((f.kind, f.at, f.size, f.def), (Kind::Over, P2::new(5.0, -0.3), 0.3, Some(Choice::Trim)));
        assert_eq!(plan(&d, &s, &[]).2, [(2, [5.0, 10.0, 5.0, 0.0])]);
        // slanted: the end goes on along its own direction, to the exact crossing
        let d = doc(vec![base(), line(8.0, 10.0, 5.1, 0.3)]);
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Short, Kind::Over]));
        assert_eq!(s.findings.first().map(|f| f.size), Some(0.3131204649172667));
        assert_eq!(plan(&d, &s, &[]).2, [(2, [8.0, 10.0, 5.010309278350515, 0.0])]);
        // onto an arc's body
        let d = doc(vec![
            json!({"type": "arc", "layer": "0", "cx": 0, "cy": 0, "r": 5, "a0": 0, "a1": std::f64::consts::PI}),
            line(0.0, 10.0, 0.0, 5.2),
        ]);
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Short, Kind::Over]));
        assert_eq!(s.findings.first().map(|f| (f.kind, f.size)), Some((Kind::Short, 0.20000000000000018)));
        assert_eq!(plan(&d, &s, &[]).2, [(2, [0.0, 10.0, 0.0, 5.0])]);
    }

    #[test]
    fn a_line_a_little_off_an_axis_is_level_or_plumb() {
        // 1: almost level; 2: almost plumb, joined to 1 at its start; 3: plumb exactly; 4: off by less than "exact"
        let d = doc(vec![
            line(0.0, 0.0, 100.0, 0.5),
            line(0.0, 0.0, 0.3, 50.0),
            line(100.0, 0.5, 100.0, 50.0),
            line(50.0, 80.0, 50.0, 90.0000000001),
        ]);
        let s = scan_geometry(&d, None, &with_gap(0.1));
        assert_eq!(
            s.findings.iter().map(|f| (f.kind, f.ids.clone(), f.size)).collect::<Vec<_>>(),
            [(Kind::Level, vec![1], 0.2864765102770745), (Kind::Plumb, vec![2], 0.34377055187146516)]
        );
        let level = s.findings.first().expect("level");
        assert_eq!((level.at, level.def), (P2::new(50.0, 0.25), Some(Choice::Mid)), "joined at both ends: about the middle");
        assert_eq!(level.info, Info::Axis { id: 1, i: 0, dev: 0.0049999583339583225, k: 0.0 });
        let plumb = s.findings.get(1).expect("plumb");
        assert_eq!((plumb.at, plumb.def), (P2::new(0.15, 25.0), Some(Choice::A)), "joined at its start only: that end is held");
        assert_eq!(plumb.info, Info::Axis { id: 2, i: 0, dev: -0.005999928001555022, k: 1.0 });
        // the level line turns about its middle; its neighbours' ends go with it (3 slides along itself); the second
        // finding's line was changed by that, so it waits for another scan
        let (fixed, skipped, updates) = plan(&d, &s, &[]);
        assert_eq!((fixed, skipped), (vec![0], vec![(1, Reason::Changed)]));
        assert_eq!(
            updates,
            [
                (1, [-0.0006249960937978472, 0.25, 100.0, 0.25]),
                (2, [-0.0006249960937978472, 0.25, 0.3, 50.0]),
                (3, [100.0, 0.25, 100.0, 50.0])
            ]
        );
        // holding an end: the other swings onto the axis, the length kept
        let d = doc(vec![line(0.0, 0.0, 100.0, 0.5)]);
        let s = scan_geometry(&d, None, &with_gap(0.1));
        assert_eq!(plan(&d, &s, &[Some(Choice::A)]).2, [(1, [0.0, 0.0, 100.0012499921876, 0.0])]);
        assert_eq!(plan(&d, &s, &[Some(Choice::B)]).2, [(1, [-0.0012499921875956943, 0.5, 100.0, 0.5])]);
        // an angle typed above 10 degrees is held to 10: a line 11.3 degrees off is not found
        let steep = doc(vec![line(0.0, 0.0, 100.0, 20.0)]);
        let s = scan_geometry(&steep, None, &ScanOpts { gap: Some(0.1), angle: Some(45.0), ..ScanOpts::default() });
        assert_eq!((s.angle, s.findings.len()), (10.0, 0));
        // 1.15 degrees off with the default half degree: a design decision, not an error
        assert!(scan_geometry(&doc(vec![line(0.0, 0.0, 100.0, 2.0)]), None, &with_gap(0.1)).findings.is_empty());
    }

    #[test]
    fn a_polylines_straight_segment_is_turned_in_place() {
        let d = doc(vec![json!({"type": "poly", "layer": "0", "closed": true, "pts": [
            {"x": 0, "y": 0, "b": 0}, {"x": 50, "y": 0.2, "b": 0}, {"x": 50, "y": 30, "b": 0}, {"x": 0, "y": 30, "b": 0}
        ]})]);
        let s = scan_geometry(&d, None, &with_gap(0.1));
        let f = s.findings.first().expect("level");
        assert_eq!((s.findings.len(), f.kind, f.at, f.size), (1, Kind::Level, P2::new(25.0, 0.1), 0.2291818957541004));
        let p = plan_geom_clean(&d, &s.findings, &[], Some(s.gap), 0.0);
        let pts: Vec<(f64, f64)> = match p.updates.first().map(|u| &u.1.geo) {
            Some(Geo::Poly(poly)) => poly.pts.iter().map(|v| (v.x, v.y)).collect(),
            _ => Vec::new(),
        };
        assert_eq!(pts, [(-0.00019999920000657312, 0.1), (50.00019999920001, 0.1), (50.0, 30.0), (0.0, 30.0)]);
    }

    #[test]
    fn lines_that_share_an_end_are_made_square_or_parallel() {
        // 30,40 and -20,15.2 from one point: 0.36 degrees off square; the shorter one turns about the shared end
        let d = doc(vec![line(0.0, 0.0, 30.0, 40.0), line(0.0, 0.0, -20.0, 15.2)]);
        let s = scan_geometry(&d, None, &with_gap(0.1));
        let f = s.findings.first().expect("square");
        assert_eq!(
            (s.findings.len(), f.kind, f.ids.as_slice(), f.at, f.size),
            (1, Kind::Square, [2u64, 1].as_slice(), P2::new(-10.0, 7.6), 0.3649363357306543)
        );
        assert_eq!(f.info, Info::Turn { id: 2, w: W::S, dev: -0.006369340618663344, reference: 1, pivot: P2::new(0.0, 0.0) });
        assert_eq!(plan(&d, &s, &[]).2, [(2, [0.0, 0.0, -20.096407639177706, 15.072305729383277])]);
        let d = doc(vec![line(0.0, 0.0, 30.0, 40.0), line(-15.0, -20.2, 0.0, 0.0)]);
        let s = scan_geometry(&d, None, &with_gap(0.1));
        let f = s.findings.first().expect("parallel");
        assert_eq!((f.kind, f.at, f.size), (Kind::Parallel, P2::new(-7.5, -10.1), 0.2732687364048474));
        assert_eq!(f.info, Info::Turn { id: 2, w: W::E, dev: 0.004769439193029079, reference: 1, pivot: P2::new(0.0, 0.0) });
        assert_eq!(plan(&d, &s, &[]).2, [(2, [-15.09617170013643, -20.128228933515235, 0.0, 0.0])]);
    }

    /// 1: a line; 2: its neighbour across a gap, on the locked layer; 3: an almost level line on the layer that is
    /// off; an ellipse, a spline, a block, two references to a linked drawing; 9: an almost level line.
    fn mixed() -> Doc {
        doc(vec![
            line(0.0, 0.0, 10.0, 0.0),
            on("Locked", line(10.3, 0.2, 10.3, 10.0)),
            on("Off", line(0.0, 20.0, 50.0, 20.2)),
            json!({"type": "ellipse", "layer": "0", "cx": 0, "cy": 0, "mx": 10, "my": 0, "ratio": 0.5, "t0": 0, "t1": std::f64::consts::TAU}),
            json!({"type": "spline", "layer": "0", "pts": [{"x": 0, "y": 0}, {"x": 5, "y": 5}, {"x": 10, "y": 0}], "degree": 3}),
            json!({"type": "insert", "layer": "0", "block": "B", "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0}),
            json!({"type": "insert", "layer": "0", "block": "X", "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0}),
            json!({"type": "insert", "layer": "0", "block": "X", "x": 5, "y": 0, "sx": 1, "sy": 1, "rot": 0}),
            line(0.0, 40.0, 60.0, 40.3),
        ])
    }

    #[test]
    fn locked_hidden_and_other_objects_are_counted_not_repaired() {
        let d = mixed();
        let s = scan_geometry(&d, None, &with_gap(0.5));
        assert_eq!(s.looked, 3, "the line on the layer that is off is not looked at");
        assert_eq!(s.not_checked, NotChecked { splines: 1, ellipses: 1, blocks: 1, linked: 2 });
        assert_eq!(
            s.findings.iter().map(|f| (f.kind, f.ids.clone(), f.locked, f.reason)).collect::<Vec<_>>(),
            [(Kind::Gap, vec![1, 2], true, Some(Reason::Locked)), (Kind::Level, vec![9], false, None)]
        );
        let (fixed, skipped, updates) = plan(&d, &s, &[]);
        assert_eq!((fixed, skipped), (vec![1], vec![(0, Reason::Locked)]));
        assert_eq!(updates, [(9, [-0.0003749976562801294, 40.15, 60.00037499765628, 40.15])]);
        // asked about some objects only: the findings that touch one of them
        let s = scan_geometry(&d, Some(&[9]), &with_gap(0.5));
        assert_eq!(s.findings.iter().map(|f| f.kind).collect::<Vec<_>>(), [Kind::Level]);
        let s = scan_geometry(&d, Some(&[2]), &with_gap(0.5));
        assert_eq!(s.findings.iter().map(|f| f.kind).collect::<Vec<_>>(), [Kind::Gap]);
        // asked for one kind only
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Level]));
        assert_eq!(s.findings.iter().map(|f| f.kind).collect::<Vec<_>>(), [Kind::Level]);
    }

    #[test]
    fn a_frame_is_repaired_in_one_undo_step_and_the_rest_on_the_next_scan() {
        let mut d =
            doc(vec![line(0.0, 0.0, 100.0, 0.4), line(100.2, 0.3, 100.0, 50.0), line(100.0, 50.0, 0.0, 50.0), line(0.0, 50.0, 0.1, -0.2)]);
        let s = scan_geometry(&d, None, &with_gap(0.5));
        assert_eq!(
            s.findings.iter().map(|f| (f.kind, f.ids.clone(), f.def)).collect::<Vec<_>>(),
            [
                (Kind::Gap, vec![1, 4], Some(Choice::Corner)),
                (Kind::Gap, vec![1, 2], Some(Choice::Corner)),
                (Kind::Level, vec![1], Some(Choice::Mid)),
                (Kind::Plumb, vec![4], Some(Choice::A)),
                (Kind::Plumb, vec![2], Some(Choice::B))
            ]
        );
        let p = plan_geom_clean(&d, &s.findings, &[], Some(s.gap), 0.0);
        // the second gap shares line 1 with the first: it waits; the angle findings check themselves and go on
        assert_eq!((p.fixed.as_slice(), p.skipped.as_slice()), ([0usize, 2, 3, 4].as_slice(), [(1usize, Reason::Changed)].as_slice()));
        assert_eq!(p.updates.iter().map(|u| u.0).collect::<Vec<_>>(), [1, 4, 2], "each object once, in the order first changed");
        let depth = d.undo_stack.len();
        assert_eq!(apply_geom_clean(&mut d, &p, "CLEANUP"), Ok(3));
        assert_eq!(d.undo_stack.len(), depth + 1, "one undo step");
        assert_eq!(xy(&d, 1), [0.09920119999521404, 0.20019920159998728, 100.00039959999842, 0.20019920159998728]);
        assert_eq!(xy(&d, 2), [100.0, 0.29959758714220897, 100.0, 50.0]);
        assert_eq!(xy(&d, 3), [100.0, 50.0, 0.0, 50.0]);
        assert_eq!(xy(&d, 4), [0.0, 50.0, 0.0, 0.0002991993143268701]);
        // the next scan finds the two corners still open, now between level and plumb lines
        let again = scan_geometry(&d, None, &with_gap(0.5));
        assert_eq!(
            again.findings.iter().map(|f| (f.kind, f.ids.clone(), f.size)).collect::<Vec<_>>(),
            [(Kind::Gap, vec![1, 2], 0.09939918877213677), (Kind::Gap, vec![1, 4], 0.22316112787467599)]
        );
        let p2 = plan_geom_clean(&d, &again.findings, &[], Some(again.gap), 0.0);
        assert_eq!(apply_geom_clean(&mut d, &p2, "CLEANUP"), Ok(2));
        assert_eq!(xy(&d, 1), [0.09920119999521404, 0.20019920159998728, 100.0, 0.20019920159998728]);
        assert_eq!(xy(&d, 2), [100.0, 0.20019920159998728, 100.0, 50.0]);
        assert_eq!(scan_geometry(&d, None, &with_gap(0.5)).findings.len(), 1);
        // an empty plan changes nothing and is no undo step
        assert_eq!(apply_geom_clean(&mut d, &Plan::default(), "CLEANUP"), Ok(0));
        assert_eq!(d.undo_stack.len(), depth + 2);
        d.undo();
        d.undo();
        assert_eq!([xy(&d, 1), xy(&d, 2), xy(&d, 4)], [[0.0, 0.0, 100.0, 0.4], [100.2, 0.3, 100.0, 50.0], [0.0, 50.0, 0.1, -0.2]]);
    }

    #[test]
    fn level_is_the_ucs_axis() {
        // a line 0.3 radians up, a hair more: in the world it is neither level nor plumb; in a UCS turned 0.3 it is
        let d = doc(vec![line(0.0, 0.0, 100.0 * 0.3f64.jcos(), 100.0 * 0.3f64.jsin() + 0.2)]);
        assert!(scan_geometry(&d, None, &with_gap(0.1)).findings.is_empty());
        let turned = ScanOpts { gap: Some(0.1), ucs_ang: 0.3, ..ScanOpts::default() };
        let s = scan_geometry(&d, None, &turned);
        let f = s.findings.first().expect("level");
        assert_eq!((f.kind, f.at, f.size), (Kind::Level, P2::new(47.7668244562803, 14.876010333066978), 0.10940869966079433));
        assert_eq!(f.info, Info::Axis { id: 1, i: 0, dev: 0.0019095420394064644, k: 0.0 });
        let p = plan_geom_clean(&d, &s.findings, &[], Some(s.gap), 0.3);
        assert_eq!(
            p.updates.first().map(|u| line_xy(&u.1)),
            Some([-0.028319262573546666, 0.09123982552378962, 95.56196817513414, 29.660780840610165])
        );
    }

    #[test]
    fn what_is_joined_at_an_end_that_moves_goes_with_it_or_stops_the_repair() {
        let level = [Kind::Level];
        // neighbours at both ends are dragged along
        let d = doc(vec![line(0.0, 0.0, 100.0, 0.5), line(100.0, 0.5, 130.0, 40.0), line(0.0, 0.0, -30.0, 40.0)]);
        let s = scan_geometry(&d, None, &only(0.1, &level));
        assert_eq!(
            plan(&d, &s, &[Some(Choice::Mid)]).2,
            [
                (1, [-0.0006249960937978472, 0.25, 100.00062499609379, 0.25]),
                (3, [-0.0006249960937978472, 0.25, -30.0, 40.0]),
                (2, [100.00062499609379, 0.25, 130.0, 40.0])
            ]
        );
        // a neighbour on a locked layer stops it (the finding itself is not locked: its own line can be changed)
        let d = doc(vec![line(0.0, 0.0, 100.0, 0.5), on("Locked", line(100.0, 0.5, 130.0, 40.0))]);
        let s = scan_geometry(&d, None, &only(0.1, &level));
        assert_eq!(s.findings.first().map(|f| (f.locked, f.def)), Some((false, Some(Choice::B))));
        assert_eq!(plan(&d, &s, &[Some(Choice::A)]).1, [(0, Reason::Locked)]);
        // so does an arc: its end cannot follow
        let d = doc(vec![
            line(0.0, 0.0, 100.0, 0.5),
            json!({"type": "arc", "layer": "0", "cx": 100, "cy": 10.5, "r": 10, "a0": -std::f64::consts::FRAC_PI_2, "a1": 0}),
        ]);
        let s = scan_geometry(&d, None, &only(0.1, &level));
        assert_eq!(plan(&d, &s, &[Some(Choice::A)]).1, [(0, Reason::Arc)]);
        // a plumb neighbour: the moving end slides along it, so the corner stays a corner
        let d = doc(vec![line(0.0, 0.0, 100.0, 0.5), line(100.0, 0.5, 100.0, 40.0)]);
        let s = scan_geometry(&d, None, &only(0.1, &level));
        assert_eq!(plan(&d, &s, &[Some(Choice::A)]).2, [(1, [0.0, 0.0, 100.0, 0.0]), (2, [100.0, 0.0, 100.0, 40.0])]);
    }

    /// The reference's grid loops do not end on these (a cell index too large to count up from); here every entry is
    /// tried instead and the scan ends.
    #[test]
    fn a_gap_far_below_the_coordinates_and_coordinates_far_above_the_gap_end() {
        let d = doc(vec![line(0.0, 0.0, 10.0, 0.0), line(10.3, 0.2, 10.3, 10.0), line(1e300, 1e300, 1.0000001e300, 1e300)]);
        // a gap of 1e-300: nothing is that close
        let s = scan_geometry(&d, None, &with_gap(1e-300));
        assert_eq!((s.gap, s.looked), (1e-300, 3));
        assert!(s.findings.iter().all(|f| f.kind != Kind::Gap));
        let p = plan_geom_clean(&d, &s.findings, &[], Some(s.gap), 0.0);
        assert_eq!(p.fixed.len() + p.skipped.len(), s.findings.len());
        // an ordinary gap with an object 1e300 away: the near corner is still found
        let s = scan_geometry(&d, None, &only(0.5, &[Kind::Gap]));
        assert_eq!(s.findings.iter().map(|f| f.ids.clone()).collect::<Vec<_>>(), [vec![1, 2]]);
        // the drawing's own gap is half a percent of 1e300 here; the scan still ends
        let s = scan_geometry(&d, None, &ScanOpts::default());
        assert!(s.gap > 1e297 && s.looked == 3);
        // not numbers at all
        assert_eq!(span(f64::NAN, 1.0), None);
        assert_eq!(span(0.0, f64::INFINITY), None);
        assert_eq!(span(0.2, 2.9).map(|v| v.len()), Some(3));
        assert_eq!(cell(-0.0), cell(0.0));
        assert_eq!(cell(f64::NAN), None);
    }
}
