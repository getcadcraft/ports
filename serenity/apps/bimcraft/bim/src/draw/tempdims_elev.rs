//! tempdims-elev.js — MW.276: the click-and-type figures of what is picked in an elevation, a section or the 3D view. Pure: no page.
//!
//! `elev_figures(sel, view, model, ctx)` gives the figures `[{ id, a, b, off, text, value, min, apply }]`; the model snapshot is a JSON value
//! as the JavaScript reads it (levels, walls with their holes, openings, floors, columns, beams). The JavaScript's `apply(mm)` sends an
//! operation through `ctx.run(op, what)`; here `apply(mm)` answers the [`Action`] it would send (the operation's name and arguments as JSON)
//! and the host runs it. Also: [`face_ends_from`], [`cross_spans`] (`crossingSpans`), [`along_wall`], [`wall_in_frame`], and `clip_off` / `heights_of`.

use std::rc::Rc;

use serde_json::{Value as J, json};

use crate::draw::m::{self, V2};
use crate::draw::wall_outlines::{Off, WallSpec, wall_geom, wall_outlines};
use crate::draw::wall_square::{GROW, MEASURE_FROM, SqJoin, SqWall, length_from};

pub fn parallel_sin() -> f64 {
    m::sin(std::f64::consts::PI / 180.0)
}
fn crossing() -> f64 {
    m::sin(5.0 * std::f64::consts::PI / 180.0)
}
const STEP: f64 = 200.0;

// ------------------------------------------------------------------------------------------------------------------ JSON reading
fn n(v: &J, k: &str) -> f64 {
    match v.get(k) {
        Some(J::Number(x)) => x.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
/// `x.k || 0`
fn or0(v: &J, k: &str) -> f64 {
    let x = n(v, k);
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}
fn s<'a>(v: &'a J, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
fn pt(v: &J, k: &str) -> V2 {
    let g = |i: usize| v.get(k).and_then(|a| a.get(i)).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(x)) => x.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(t)) => !t.is_empty(),
        Some(_) => true,
    }
}
/// `a === b` for the ids and numbers a snapshot holds
fn same(a: Option<&J>, b: Option<&J>) -> bool {
    match (a, b) {
        (Some(J::Number(x)), Some(J::Number(y))) => x.as_f64() == y.as_f64(),
        (x, y) => x == y,
    }
}
fn list<'a>(v: &'a J, k: &str) -> &'a [J] {
    v.get(k).and_then(|a| a.as_array()).map_or(&[], |a| a.as_slice())
}
fn level_of<'a>(model: &'a J, id: Option<&J>) -> Option<&'a J> {
    list(model, "levels").iter().find(|l| same(l.get("id"), id))
}
fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn spec_of(w: &J) -> WallSpec {
    let off =
        w.get("joinOff").filter(|o| o.is_object()).map(|o| Off { a: truthy(o.get("a")), b: truthy(o.get("b")), ..Default::default() });
    let opt = |k: &str| w.get(k).and_then(|x| x.as_f64());
    WallSpec {
        key: s(w, "guid").to_string(),
        a: pt(w, "a"),
        b: pt(w, "b"),
        t: n(w, "t"),
        bulge: or0(w, "bulge"),
        off,
        ts: opt("ts"),
        te: opt("te"),
        fix: w.get("fix").and_then(|x| x.as_str()).map(str::to_string),
    }
}
/// The solver's row of a snapshot wall (its stored joins and Length, when it has them).
fn sq_wall(w: &J) -> SqWall {
    let joins = w.get("joins").and_then(|j| j.as_array()).map(|a| {
        a.iter()
            .map(|j| SqJoin {
                other: s(j, "other").to_string(),
                pos: s(j, "pos").to_string(),
                other_pos: s(j, "otherPos").to_string(),
                kind: s(j, "kind").to_string(),
            })
            .collect()
    });
    let jo = w.get("joinOff").filter(|o| o.is_object()).map(|o| (truthy(o.get("a")), truthy(o.get("b"))));
    SqWall {
        guid: s(w, "guid").to_string(),
        a: pt(w, "a"),
        b: pt(w, "b"),
        t: n(w, "t"),
        bulge: or0(w, "bulge"),
        storey: w.get("storey").and_then(|x| x.as_f64()),
        joins,
        len: w.get("len").and_then(|x| x.as_f64()),
        ext_side: s(w, "extSide").to_string(),
        join_off: jo,
    }
}
fn outlines_of(walls: &[&J]) -> Vec<(String, Option<Vec<V2>>)> {
    let specs: Vec<WallSpec> = walls.iter().map(|w| spec_of(w)).collect();
    wall_outlines(&specs, 1.0, None).iter().map(|(k, o)| (k.clone(), o.as_ref().map(|o| o.poly.clone()))).collect()
}

// ------------------------------------------------------------------------------------------------------------------ along the wall
/// `faceEndsFrom(walls, wall, face)`: where a straight wall's face starts and ends along it (its joined outline), mm from the wall's start.
pub fn face_ends_from(walls: &[J], wall: &J, face: &str) -> [f64; 2] {
    let here: Vec<&J> = walls.iter().filter(|w| same(w.get("storey"), wall.get("storey"))).collect();
    let outlines = outlines_of(&here);
    let poly = outlines.iter().find(|(k, _)| k == s(wall, "guid")).and_then(|(_, p)| p.clone());
    let g = wall_geom(pt(wall, "a"), pt(wall, "b"), or0(wall, "bulge")); // MW.1784: a curved wall's ends are measured along its curve
    let Some(poly) = poly else { return [0.0, g.l()] };
    let sgn = if face == "right" { -1.0 } else { 1.0 };
    let xs: Vec<f64> = poly.iter().map(|p| g.param(*p)).filter(|q| (q.1 - sgn * n(wall, "t") / 2.0).abs() < 0.5).map(|q| q.0).collect();
    if xs.len() >= 2 { [m::min_of(xs.iter().copied()), m::max_of(xs.iter().copied())] } else { [0.0, g.l()] }
}
/// `clipOff(poly, h, sign)`: the part of a polygon of `[s, off]` points with `sign * off <= h`.
pub fn clip_off(poly: &[V2], h: f64, sign: f64) -> Vec<V2> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (a, b) = (sign * p[1] - h, sign * q[1] - h);
        if a <= 0.0 {
            out.push(p);
        }
        if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
            let k = a / (a - b);
            out.push([p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k]);
        }
    }
    out
}
/// `heightsOf(model, w)`: the levels a wall stands through, as heights `[bottom, top]`.
pub fn heights_of(model: &J, w: &J) -> [f64; 2] {
    let lv = level_of(model, w.get("storey"));
    let y = lv.map_or(0.0, |l| or0(l, "elevation")) + or0(w, "baseOffset");
    let h = if or0(w, "height") != 0.0 {
        or0(w, "height")
    } else if lv.is_some_and(|l| or0(l, "height") != 0.0) {
        or0(lv.unwrap_or(&J::Null), "height")
    } else {
        3000.0
    };
    [y, y + h]
}
/// A wall that crosses or butts into a host: `{ guid, s0, s1 }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub guid: String,
    pub s0: f64,
    pub s1: f64,
}
/// `crossingSpans(model, host, y0, y1)`: where other walls cross or butt into `host` between its ends, as spans along it (mm from its start).
pub fn crossing_spans(model: &J, host: &J, y0: f64, y1: f64) -> Vec<Span> {
    let g = wall_geom(pt(host, "a"), pt(host, "b"), or0(host, "bulge"));
    let h = n(host, "t") / 2.0 + 1.0;
    let mut out = Vec::new();
    let mut outlines: Vec<(J, Vec<(String, Option<Vec<V2>>)>)> = Vec::new();
    for x in list(model, "walls") {
        if s(x, "guid") == s(host, "guid") {
            continue;
        }
        let [b, t] = heights_of(model, x);
        if !(b < y1 - 1.0 && t > y0 + 1.0) {
            continue;
        }
        let st = x.get("storey").cloned().unwrap_or(J::Null);
        if !outlines.iter().any(|(k, _)| same(Some(k), Some(&st))) {
            let here: Vec<&J> = list(model, "walls").iter().filter(|w| same(w.get("storey"), Some(&st))).collect();
            outlines.push((st.clone(), outlines_of(&here)));
        }
        let map = &outlines.iter().find(|(k, _)| same(Some(k), Some(&st))).map(|(_, m)| m).cloned().unwrap_or_default();
        let poly = map.iter().find(|(k, _)| k == s(x, "guid")).and_then(|(_, p)| p.clone());
        let Some(poly) = poly.filter(|p| !p.is_empty()) else { continue };
        // short steps first: along a curved host, a long straight edge is not straight in [s, off]
        let mut pts: Vec<V2> = Vec::new();
        for i in 0..poly.len() {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            let k_n = if or0(host, "bulge") != 0.0 { m::max(1.0, (m::hypot(q[0] - p[0], q[1] - p[1]) / STEP).ceil()) } else { 1.0 };
            let mut k = 0.0;
            while k < k_n {
                let c = g.param([p[0] + (q[0] - p[0]) * k / k_n, p[1] + (q[1] - p[1]) * k / k_n]);
                pts.push([c.0, c.1]);
                k += 1.0;
            }
        }
        let inside = clip_off(&clip_off(&pts, h, 1.0), h, -1.0);
        if inside.len() < 2 {
            continue;
        }
        let (s0, s1) = (m::min_of(inside.iter().map(|c| c[0])), m::max_of(inside.iter().map(|c| c[0])));
        if s0 < 1.0 || s1 > g.l() - 1.0 {
            continue;
        }
        let gx = wall_geom(pt(x, "a"), pt(x, "b"), or0(x, "bulge"));
        let (u, v) = (gx.tan(gx.l() / 2.0), g.tan((s0 + s1) / 2.0));
        if (u[0] * v[1] - u[1] * v[0]).abs() < crossing() {
            continue;
        }
        out.push(Span { guid: s(x, "guid").to_string(), s0, s1 });
    }
    out
}
/// One distance along a wall from an opening (`{ id, s0, s1, value, offset(mm), fits(offset) }`).
#[derive(Clone)]
pub struct Along {
    pub id: &'static str,
    pub s0: f64,
    pub s1: f64,
    pub value: f64,
    /// the offset that gives that distance
    pub offset: Rc<dyn Fn(f64) -> f64>,
    pub fits: Rc<dyn Fn(f64) -> bool>,
}
fn by<'a>(items: &[&'a J], key: impl Fn(&J) -> f64, descending: bool) -> Option<&'a J> {
    let mut v: Vec<&J> = items.to_vec();
    v.sort_by(|p, q| {
        let o = key(p).partial_cmp(&key(q)).unwrap_or(std::cmp::Ordering::Equal);
        if descending { o.reverse() } else { o }
    });
    v.first().copied()
}
/// `alongWall(model, w, o, hole)`: the distances along its wall from a door, window or wall opening `o`.
pub fn along_wall(model: &J, w: &J, o: &J, hole: bool) -> Vec<Along> {
    // a door or window: from its face's ends, as "From the start" / "From the end" count; a wall opening: its own axis
    let [e0, e1] = if hole {
        [0.0, wall_geom(pt(w, "a"), pt(w, "b"), or0(w, "bulge")).l()]
    } else {
        face_ends_from(list(model, "walls"), w, s(o, "face"))
    };
    let mut others: Vec<J> =
        list(model, "openings").iter().filter(|x| same(x.get("wall"), w.get("id")) && s(x, "guid") != s(o, "guid")).cloned().collect();
    others.extend(list(w, "holes").iter().filter(|x| s(x, "guid") != s(o, "guid")).cloned());
    let (off_o, width) = (n(o, "offset"), n(o, "width"));
    let end = off_o + width;
    let refs: Vec<&J> = others.iter().collect();
    let prev_c: Vec<&J> = refs.iter().copied().filter(|x| n(x, "offset") + n(x, "width") <= off_o + 0.5).collect();
    let prev = by(&prev_c, |x| n(x, "offset") + n(x, "width"), true);
    let next_c: Vec<&J> = refs.iter().copied().filter(|x| n(x, "offset") >= end - 0.5).collect();
    let next = by(&next_c, |x| n(x, "offset"), false);
    let lv = level_of(model, w.get("storey"));
    let y0 = lv.map_or(0.0, |l| or0(l, "elevation")) + or0(o, "sill");
    let height = n(o, "height");
    let spans = crossing_spans(model, w, y0, y0 + height);
    let before = {
        let mut v: Vec<&Span> = spans.iter().filter(|c| c.s1 <= off_o + 0.5).collect();
        v.sort_by(|p, q| q.s1.partial_cmp(&p.s1).unwrap_or(std::cmp::Ordering::Equal));
        v.first().copied().cloned()
    };
    let after = {
        let mut v: Vec<&Span> = spans.iter().filter(|c| c.s0 >= end - 0.5).collect();
        v.sort_by(|p, q| p.s0.partial_cmp(&q.s0).unwrap_or(std::cmp::Ordering::Equal));
        v.first().copied().cloned()
    };
    let prev_end = prev.map_or(f64::NEG_INFINITY, |p| n(p, "offset") + n(p, "width"));
    let next_off = next.map_or(f64::INFINITY, |p| n(p, "offset"));
    let near0 = before.as_ref().filter(|b| b.s1 > m::max(e0, prev_end) + 0.5).cloned();
    let near1 = after.as_ref().filter(|a| a.s0 < m::min(e1, next_off) - 0.5).cloned();
    // a typed distance may not push it past an end of the wall or into another opening at its height (where it already is, is left)
    let sill_o = or0(o, "sill");
    let level: Vec<(f64, f64, f64, f64)> = others
        .iter()
        .filter(|x| or0(x, "sill") < sill_o + height - 1.0 && or0(x, "sill") + n(x, "height") > sill_o + 1.0)
        .map(|x| (n(x, "offset"), n(x, "width"), 0.0, 0.0))
        .collect();
    let over = move |x: (f64, f64, f64, f64), at: f64| m::min(at + width, x.0 + x.1) - m::max(at, x.0);
    let fits: Rc<dyn Fn(f64) -> bool> = Rc::new(move |at| {
        at >= m::min(e0, off_o) - 0.5
            && at + width <= m::max(e1, end) + 0.5
            && level.iter().all(|x| over(*x, at) <= m::max(0.0, over(*x, off_o)) + 0.5)
    });
    let mut out: Vec<Along> = Vec::new();
    let mut add = |id: &'static str, s0: f64, s1: f64, offset: Rc<dyn Fn(f64) -> f64>| {
        if s1 - s0 >= -0.5 {
            out.push(Along { id, s0, s1, value: m::max(0.0, s1 - s0), offset, fits: fits.clone() });
        }
    };
    if let Some(b) = &near0 {
        let b1 = b.s1;
        add("prevwall", b1, off_o, Rc::new(move |mm| b1 + mm));
    } else {
        add("fromstart", e0, off_o, Rc::new(move |mm| e0 + mm));
        if let Some(p) = prev {
            let pe = n(p, "offset") + n(p, "width");
            add("prev", pe, off_o, Rc::new(move |mm| pe + mm));
        }
    }
    if let Some(a) = &near1 {
        let a0 = a.s0;
        add("nextwall", end, a0, Rc::new(move |mm| a0 - mm - width));
    } else {
        add("fromend", end, e1, Rc::new(move |mm| e1 - mm - width));
        if let Some(nx) = next {
            let no = n(nx, "offset");
            add("next", end, no, Rc::new(move |mm| no - mm - width));
        }
    }
    out
}

/// A wall in the view (`wallInFrame`): its ends' x, which way it runs, its level, and whether lengths along it are true to scale.
#[derive(Clone, Debug)]
pub struct VFrame {
    pub u: V2,
    pub len: f64,
    pub along: f64,
    pub xa: f64,
    pub x0: f64,
    pub x1: f64,
    pub floor: f64,
    pub parallel: bool,
}
impl VFrame {
    pub fn at(&self, s: f64) -> f64 {
        self.xa + self.along * s
    }
}
/// The view as `frameOf` gives it: `right`, `dir`, `base` (and `levelX`).
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub right: V2,
    pub dir: V2,
    pub base: f64,
    pub level_x: f64,
}
/// `wallInFrame(view, model, w)`: None for a wall that is curved or has no length.
pub fn wall_in_frame(view: &View, model: &J, w: &J) -> Option<VFrame> {
    let (a, b) = (pt(w, "a"), pt(w, "b"));
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = m::hypot(dx, dy);
    if !(len > 1.0) {
        return None;
    }
    let u = [dx / len, dy / len];
    let lv = level_of(model, w.get("storey"));
    let sg = m::sign(dot(u, view.right));
    let along = if sg != 0.0 && !sg.is_nan() { sg } else { 1.0 };
    let (xa, xb) = (dot(a, view.right), dot(b, view.right));
    Some(VFrame {
        u,
        len,
        along,
        xa,
        x0: m::min(xa, xb),
        x1: m::max(xa, xb),
        floor: lv.map_or(0.0, |l| or0(l, "elevation")) - view.base,
        parallel: !(or0(w, "bulge") != 0.0) && dot(u, view.dir).abs() <= parallel_sin(),
    })
}

// ------------------------------------------------------------------------------------------------------------------ the figures
/// What an `apply(mm)` sends (`ctx.run(op, what)`), or the refusal of a typed distance that would not fit (`ctx.refuse(key)`).
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Run { what: &'static str, op: &'static str, args: J },
    Refuse(String),
    Nothing,
}
impl Action {
    pub fn to_json(&self) -> J {
        match self {
            Action::Run { what, op, args } => json!({ "run": what, "op": op, "args": args }),
            Action::Refuse(k) => json!({ "refuse": k }),
            Action::Nothing => J::Null,
        }
    }
}
/// One figure.
#[derive(Clone)]
pub struct Figure {
    pub id: String,
    pub a: V2,
    pub b: V2,
    pub off: f64,
    pub value: f64,
    pub text: String,
    pub min: f64,
    pub apply: Option<Rc<dyn Fn(f64) -> Action>>,
}
/// What the page gives: `fmt(mm)`, `t(key, vars)`, the choices "Measured from" and "Which side moves", the size's name, and whether `refuse` exists.
pub struct Ctx<'a> {
    pub fmt: &'a dyn Fn(f64) -> String,
    pub t: &'a dyn Fn(&str, &[(&str, &str)]) -> String,
    pub from: Option<String>,
    pub grow: Option<String>,
    pub size_name: Rc<dyn Fn(f64, f64) -> String>,
    pub has_refuse: bool,
}
/// A selection: one of `{ wall } { cross } { opening } { hole } { floor } { level } { column } { beam }`: GlobalIds.
#[derive(Clone, Debug, Default)]
pub struct Sel {
    pub wall: Option<String>,
    pub cross: Option<String>,
    pub opening: Option<String>,
    pub hole: Option<String>,
    pub floor: Option<String>,
    pub level: Option<String>,
    pub column: Option<String>,
    pub beam: Option<String>,
}
fn run(what: &'static str, op: &'static str, args: J) -> Action {
    Action::Run { what, op, args }
}
fn jn(x: f64) -> J {
    crate::js::jn(x)
}
fn apply_fn(f: impl Fn(f64) -> Action + 'static) -> Option<Rc<dyn Fn(f64) -> Action>> {
    Some(Rc::new(f))
}
fn tag(out: &mut Vec<Figure>, id: &str, at: V2, off: f64, text: String) {
    out.push(Figure { id: id.into(), a: at, b: at, off, value: f64::NAN, text, min: 0.0, apply: None });
}

/// `elevFigures(sel, view, model, ctx)`
pub fn elev_figures(sel: &Sel, view: &View, model: &J, ctx: &Ctx<'_>) -> Vec<Figure> {
    let mut out: Vec<Figure> = Vec::new();
    let find = |k: &str, guid: &str| list(model, k).iter().find(|x| s(x, "guid") == guid).cloned();
    let fig = |out: &mut Vec<Figure>, id: &str, a: V2, b: V2, off: f64, value: f64, apply: Option<Rc<dyn Fn(f64) -> Action>>, min: f64| {
        out.push(Figure { id: id.into(), a, b, off, value, text: (ctx.fmt)(value), min, apply });
    };
    if sel.wall.is_some() || sel.cross.is_some() {
        let guid = sel.wall.clone().or_else(|| sel.cross.clone()).unwrap_or_default();
        let cross = sel.wall.is_none();
        let Some(w) = find("walls", &guid) else { return out };
        let Some(v) = wall_in_frame(view, model, &w) else { return out };
        let lv = level_of(model, w.get("storey")).cloned();
        let t = n(&w, "t");
        // a wall seen end-on: its two faces' x (its thickness), else its two ends
        let (x0, x1) = if cross { (v.xa - t / 2.0, v.xa + t / 2.0) } else { (v.x0, v.x1) };
        let base = v.floor + or0(&w, "baseOffset");
        let height = if or0(&w, "height") != 0.0 {
            or0(&w, "height")
        } else if lv.as_ref().is_some_and(|l| or0(l, "height") != 0.0) {
            or0(lv.as_ref().unwrap_or(&J::Null), "height")
        } else {
            3000.0
        };
        let top = base + height;
        let top_lv = if truthy(w.get("topLevel")) {
            list(model, "levels").iter().find(|l| l.get("guid") == w.get("topLevel")).cloned()
        } else {
            None
        };
        // the Properties Height field: a wall that runs to a level keeps it and takes the difference as an offset from it
        let wg = guid.clone();
        let top_off = or0(&w, "topOffset");
        let has_top = top_lv.is_some();
        fig(
            &mut out,
            "height",
            [x0, base],
            [x0, top],
            2.0,
            height,
            apply_fn(move |mm| {
                if has_top {
                    run("wall", "changeWall", json!([wg, { "topOffset": jn(top_off + (mm - height)) }]))
                } else {
                    run("wall", "changeWall", json!([wg, { "height": jn(mm) }]))
                }
            }),
            100.0,
        );
        let wg = guid.clone();
        fig(
            &mut out,
            "baseoffset",
            [x1, v.floor],
            [x1, base],
            -2.0,
            or0(&w, "baseOffset"),
            apply_fn(move |mm| run("wall", "changeWall", json!([wg, { "baseOffset": jn(mm) }]))),
            0.0,
        );
        let lname = lv.as_ref().map(|l| s(l, "name").to_string()).unwrap_or_default();
        tag(&mut out, "baselevel", [x1, v.floor], -2.0, (ctx.t)("tag.base", &[("name", &lname)]));
        let tt = match &top_lv {
            Some(l) => (ctx.t)("tag.top", &[("name", s(l, "name"))]),
            None => (ctx.t)("tag.topfixed", &[]),
        };
        tag(&mut out, "toplevel", [x1, top], -2.0, tt);
        if !cross && v.parallel {
            let from = ctx.from.clone().filter(|f| MEASURE_FROM.contains(&f.as_str())).unwrap_or_else(|| "center".into());
            let grow = ctx.grow.clone().filter(|g| GROW.contains(&g.as_str())).unwrap_or_else(|| "start".into());
            let rows: Vec<SqWall> = list(model, "walls").iter().map(sq_wall).collect();
            let me = sq_wall(&w);
            let wg = guid.clone();
            let (f2, g2) = (from.clone(), grow.clone());
            fig(
                &mut out,
                "length",
                [x0, base],
                [x1, base],
                -2.0,
                length_from(&rows, &me, &from),
                apply_fn(move |mm| run("wall", "changeWallsBy", json!([wg, { "setLengthGrow": [wg, jn(mm), f2, g2] }]))),
                10.0,
            );
        }
        return out;
    }
    if sel.opening.is_some() || sel.hole.is_some() {
        let hole = sel.opening.is_none();
        let (mut o, mut w): (Option<J>, Option<J>) = (None, None);
        if hole {
            let hg = sel.hole.clone().unwrap_or_default();
            for q in list(model, "walls") {
                if let Some(h) = list(q, "holes").iter().find(|x| s(x, "guid") == hg) {
                    o = Some(h.clone());
                    w = Some(q.clone());
                    break;
                }
            }
        } else {
            let og = sel.opening.clone().unwrap_or_default();
            o = find("openings", &og);
            w = o.as_ref().and_then(|o| list(model, "walls").iter().find(|x| same(x.get("id"), o.get("wall"))).cloned());
        }
        let (Some(o), Some(w)) = (o, w) else { return out };
        let Some(v) = wall_in_frame(view, model, &w) else { return out };
        let og = s(&o, "guid").to_string();
        let change = move |c: J| -> Action {
            if hole { run("opening", "changeWallOpening", json!([og, c])) } else { run("opening", "changeOpening", json!([og, c])) }
        };
        let door = !hole && s(&o, "kind") == "door";
        let sill = or0(&o, "sill");
        let (height, width) = (n(&o, "height"), n(&o, "width"));
        let (y0, y1) = (v.floor + sill, v.floor + sill + height);
        let (xs, xe) = (v.at(n(&o, "offset")), v.at(n(&o, "offset") + width));
        let (x0, x1) = (m::min(xs, xe), m::max(xs, xe));
        let xm = (x0 + x1) / 2.0;
        // sill and head are heights above the wall's level, as the Properties "Sill" field counts. A door's sill and head follow its height.
        if !door {
            let ch = change.clone();
            fig(&mut out, "sill", [xm, v.floor], [xm, y0], 0.0, sill, apply_fn(move |mm| ch(json!({ "sill": jn(mm) }))), 0.0);
            let ch = change.clone();
            fig(
                &mut out,
                "head",
                [x0, v.floor],
                [x0, y1],
                2.0,
                sill + height,
                apply_fn(move |mm| ch(json!({ "sill": jn(mm - height) }))),
                height,
            );
        } else {
            fig(&mut out, "head", [x0, v.floor], [x0, y1], 2.0, sill + height, None, 0.0);
        }
        // width and height: the Properties fields (a door or window also takes the size's name with them)
        let min_hw = if hole { 50.0 } else { 100.0 };
        let (ch, sn) = (change.clone(), ctx.size_name.clone());
        fig(
            &mut out,
            "height",
            [x1, y0],
            [x1, y1],
            -2.0,
            height,
            apply_fn(
                move |mm| {
                    if hole { ch(json!({ "height": jn(mm) })) } else { ch(json!({ "height": jn(mm), "sizeName": sn(width, mm) })) }
                },
            ),
            min_hw,
        );
        if !v.parallel {
            return out;
        }
        let (ch, sn) = (change.clone(), ctx.size_name.clone());
        fig(
            &mut out,
            "width",
            [x0, y1],
            [x1, y1],
            1.0,
            width,
            apply_fn(
                move |mm| {
                    if hole { ch(json!({ "width": jn(mm) })) } else { ch(json!({ "width": jn(mm), "sizeName": sn(mm, height) })) }
                },
            ),
            min_hw,
        );
        // along the wall: to each end, the next opening, or a wall that stands nearer
        let along = along_wall(model, &w, &o, hole);
        let has = |id: &str| along.iter().any(|d| d.id == id);
        for d in &along {
            // drawn left to right on the page
            let end = d.id == "fromstart" || d.id == "fromend";
            let k = if end { if has(if d.id == "fromstart" { "prev" } else { "next" }) { 0.3 } else { 0.7 } } else { 0.75 };
            let (p, q) = (v.at(d.s0), v.at(d.s1));
            let y = y0 + height * k;
            let (offset, fits, ch, has_refuse) = (d.offset.clone(), d.fits.clone(), change.clone(), ctx.has_refuse);
            fig(
                &mut out,
                d.id,
                [m::min(p, q), y],
                [m::max(p, q), y],
                0.0,
                d.value,
                apply_fn(move |mm| {
                    let at = offset(mm);
                    if fits(at) {
                        ch(json!({ "offset": jn(at) }))
                    } else if has_refuse {
                        Action::Refuse("model.err.nofit".into())
                    } else {
                        Action::Nothing
                    }
                }),
                0.0,
            );
        }
        return out;
    }
    if let Some(fg) = &sel.floor {
        let Some(f) = list(model, "floors").iter().find(|x| s(x, "guid") == fg).cloned() else { return out };
        let elev_of = |x: &J| level_of(model, x.get("storey")).map_or(0.0, |l| or0(l, "elevation")) + or0(x, "offset");
        let top = elev_of(&f) - view.base;
        let (fx0, fx1) = (n(&f, "x0"), n(&f, "x1"));
        let wd = fx1 - fx0;
        let thick = n(&f, "thickness");
        // MW.515: the Offset field: how far the floor's top stands above its level (a drag in the view says the same figure)
        if let Some(own) = level_of(model, f.get("storey")) {
            let g = fg.clone();
            fig(
                &mut out,
                "offset",
                [fx0 + wd * 0.6, n(own, "elevation") - view.base],
                [fx0 + wd * 0.6, top],
                -2.0,
                or0(&f, "offset"),
                apply_fn(move |mm| run("floor", "changeDerived", json!([[g], { "offset": jn(mm) }]))),
                -1e7,
            );
        }
        let g = fg.clone();
        fig(
            &mut out,
            "thickness",
            [fx0 + wd * 0.2, top - thick],
            [fx0 + wd * 0.2, top],
            2.0,
            thick,
            apply_fn(move |mm| run("floor", "changeDerived", json!([[g], { "thickness": jn(mm) }]))),
            10.0,
        );
        // to the floor above: top face to top face; typing moves the floor above (its Offset field)
        let mut above: Vec<&J> =
            list(model, "floors").iter().filter(|x| elev_of(x) > elev_of(&f) + 1.0 && n(x, "x1") > fx0 && n(x, "x0") < fx1).collect();
        above.sort_by(|p, q| elev_of(p).partial_cmp(&elev_of(q)).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(ab) = above.first() {
            let gap = elev_of(ab) - elev_of(&f);
            let (ag, ao) = (s(ab, "guid").to_string(), or0(ab, "offset"));
            fig(
                &mut out,
                "toabove",
                [fx0 + wd * 0.4, top],
                [fx0 + wd * 0.4, top + gap],
                0.0,
                gap,
                apply_fn(move |mm| run("floor", "changeDerived", json!([[ag], { "offset": jn(ao + (mm - gap)) }]))),
                10.0,
            );
        }
        return out;
    }
    if let Some(cg) = &sel.column {
        // MW.515: the Height field: base to top (a column that runs to a level keeps it and takes the difference as an offset from it)
        let Some(c) = list(model, "columns").iter().find(|x| s(x, "guid") == cg).cloned() else { return out };
        let Some(lv) = level_of(model, c.get("storey")).cloned() else { return out };
        let y0 = n(&lv, "elevation") + or0(&c, "baseOffset") - view.base;
        let len = n(&c, "h") - or0(&c, "baseOffset");
        let x = dot(pt(&c, "at"), view.right) + or0(&c, "width") / 2.0;
        let top_lv = truthy(c.get("topLevel")) && list(model, "levels").iter().any(|l| l.get("guid") == c.get("topLevel"));
        let (g, bo, to) = (cg.clone(), or0(&c, "baseOffset"), or0(&c, "topOffset"));
        fig(
            &mut out,
            "height",
            [x, y0],
            [x, y0 + len],
            2.0,
            len,
            apply_fn(move |mm| {
                if top_lv {
                    run("column", "changeColumn", json!([g, { "topOffset": jn(to + (mm - len)) }]))
                } else {
                    run("column", "changeColumn", json!([g, { "height": jn(mm + bo) }]))
                }
            }),
            100.0,
        );
        return out;
    }
    if let Some(bg) = &sel.beam {
        // MW.515: a beam's top above its level (its Top offset moves, as in Properties)
        let Some(b) = list(model, "beams").iter().find(|x| s(x, "guid") == bg).cloned() else { return out };
        let Some(lv) = level_of(model, b.get("storey")).cloned() else { return out };
        let x = m::max(dot(pt(&b, "a"), view.right), dot(pt(&b, "b"), view.right)) + or0(&b, "width") / 2.0;
        let top = n(&b, "top");
        let (g, to) = (bg.clone(), or0(&b, "topOffset"));
        fig(
            &mut out,
            "beamtop",
            [x, n(&lv, "elevation") - view.base],
            [x, n(&lv, "elevation") + top - view.base],
            2.0,
            top,
            apply_fn(move |mm| run("beam", "changeBeam", json!([g, { "topOffset": jn(to + (mm - top)) }]))),
            100.0,
        );
        return out;
    }
    if let Some(lg) = &sel.level {
        let mut levels: Vec<J> = list(model, "levels").to_vec();
        levels.sort_by(|a, b| n(a, "elevation").partial_cmp(&n(b, "elevation")).unwrap_or(std::cmp::Ordering::Equal));
        let Some(i) = levels.iter().position(|l| s(l, "guid") == lg) else { return out };
        let cur = levels[i].clone();
        let below = if i > 0 { levels.get(i - 1).cloned() } else { None };
        let above = levels.get(i + 1).cloned();
        let x = view.level_x;
        // the Levels panel's Elevation field (levels above go along); of each pair the upper level is the one that moves
        if let Some(b) = below {
            let (g, be) = (s(&cur, "guid").to_string(), n(&b, "elevation"));
            fig(
                &mut out,
                "below",
                [x, be - view.base],
                [x, n(&cur, "elevation") - view.base],
                0.0,
                n(&cur, "elevation") - be,
                apply_fn(move |mm| run("level", "changeLevel", json!([g, { "elevation": jn(be + mm), "shiftAbove": true }]))),
                10.0,
            );
        }
        if let Some(a) = above {
            let (g, ce) = (s(&a, "guid").to_string(), n(&cur, "elevation"));
            fig(
                &mut out,
                "above",
                [x, ce - view.base],
                [x, n(&a, "elevation") - view.base],
                0.0,
                n(&a, "elevation") - ce,
                apply_fn(move |mm| run("level", "changeLevel", json!([g, { "elevation": jn(ce + mm), "shiftAbove": true }]))),
                10.0,
            );
        }
        return out;
    }
    out
}
