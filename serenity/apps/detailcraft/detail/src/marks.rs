//! marks.js — part marks (the same piece of steel, in any way it can be turned over that maps its section onto
//! itself, within a tolerance), assembly marks (a main part plus the plates welded to it, at their places), the bill
//! of materials tables, bolt lists and footing marks; numbered per phase when asked.
//!
//! A rolled part (curve.js) is compared as cut, with its radius, its axis and the side its arc goes to; a countersunk hole and a
//! prepared plate edge (prep.js) count too, with the face they are on; a bent plate (bend.js) by its bends; the bevels a
//! connection cuts for its groove welds count too.

use crate::build::{Built, Part};
use crate::geom::{Frame, Local, V3, to_local, to_world};
use crate::i18n::t0;
use crate::js::{Obj, fixed_num, locale_compare, locale_compare_num, num_to_string, or, round, stringify, to_fixed, upper, utf16_cmp};
use crate::slot::SlotHole;
use crate::state::Cut;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;

/// `PART_PREFIX[kind]` ("undefined" for a kind that is none of them, as the JS text reads).
fn part_prefix(kind: &str) -> &str {
    match kind {
        "beam" => "b",
        "column" => "c",
        "brace" => "br",
        "stringer" => "st",
        "plate" => "p",
        "angle" => "a",
        "hr" => "hr",
        "ld" => "ld",
        _ => "undefined",
    }
}
/// `ASM_PREFIX[kind]`.
fn asm_prefix(kind: &str) -> &str {
    match kind {
        "beam" => "B",
        "column" => "C",
        "brace" => "BR",
        "stringer" => "ST",
        "plate" => "P",
        "angle" => "A",
        "hr" => "HR",
        "ld" => "LD",
        _ => "undefined",
    }
}
fn type_order(kind: &str) -> f64 {
    match kind {
        "column" => 0.0,
        "beam" => 1.0,
        "brace" => 2.0,
        "stringer" => 3.0,
        "plate" => 4.0,
        "hr" => 5.0,
        "ld" => 6.0,
        "angle" => 7.0,
        _ => f64::NAN,
    }
}
fn has_prefix(kind: &str) -> bool {
    part_prefix(kind) != "undefined"
}
/// `mt(p)`: the mark family of a part: its `markAs` when that is one of the families above (guard rails, ladders), else its type.
fn mt(p: &Part) -> &str {
    match p.shaped.mark_as.as_deref() {
        Some(m) if has_prefix(m) => m,
        _ => p.kind.as_str(),
    }
}

fn variants_for(kind: &str) -> &'static [&'static str] {
    match kind {
        "C" => &["id", "ru"],
        "L" | "CHS" => &["id"],
        _ => &["id", "rv", "ru", "rx"],
    }
}
/// The ways a part is turned over: end for end about v, end for end about u, about its own axis.
fn flips3(v: &str) -> Option<[bool; 3]> {
    match v {
        "rv" => Some([true, true, false]),
        "ru" => Some([true, false, true]),
        "rx" => Some([false, true, true]),
        _ => None,
    }
}

/// `r(v, tol)`.
pub fn rq(v: f64, tol: f64) -> f64 {
    let n = round(v / tol) * tol;
    fixed_num(if n == 0.0 { 0.0 } else { n }, 3)
}

/// A signature item: text or number, compared as the JS `<` / `>` do.
#[derive(Clone, Debug)]
pub enum It {
    S(String),
    N(f64),
}
fn it_json(x: &It) -> Value {
    match x {
        It::S(s) => Value::from(s.clone()),
        It::N(n) => Value::from(*n),
    }
}
/// `cmpArr(a, b)`.
fn cmp_arr(a: &[It], b: &[It]) -> Ordering {
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i), b.get(i));
        let lt = match (x, y) {
            (Some(It::S(p)), Some(It::S(q))) => utf16_cmp(p, q),
            (Some(It::N(p)), Some(It::N(q))) => {
                if p < q {
                    Ordering::Less
                } else if p > q {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            }
            // undefined < x and x < undefined are both false
            _ => Ordering::Equal,
        };
        if lt != Ordering::Equal {
            return lt;
        }
    }
    Ordering::Equal
}
fn arr_json(rows: &[Vec<It>]) -> Value {
    Value::Array(rows.iter().map(|r| Value::Array(r.iter().map(it_json).collect())).collect())
}
/// A value as `Array.join` writes it: numbers and text as they are, nothing for null and undefined.
fn jtext(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => num_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}
fn jnum(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, crate::js::to_number)
}

/// `otherSide(s)`.
pub fn other_side(s: &str) -> &'static str {
    if s == "far" { "near" } else { "far" }
}
/// `coneForm(c)`: a countersink as a hole's form tells it; nothing for a plain hole (older marks unchanged).
pub fn cone_form(c: Option<&Value>) -> Vec<It> {
    match c {
        None => Vec::new(),
        Some(c) => vec![
            It::S("cone".into()),
            It::N(rq(jnum(c.get("D")), 0.1)),
            It::N(rq(jnum(c.get("angle")), 0.1)),
            It::S(if c.get("side").and_then(Value::as_str) == Some("far") { "far" } else { "near" }.into()),
        ],
    }
}
/// `coneForm` of a cone seen from the plate's other face.
fn cone_flipped(c: &Value) -> Value {
    let mut m = c.as_object().cloned().unwrap_or_default();
    m.insert("side".into(), Value::from(other_side(c.get("side").and_then(Value::as_str).unwrap_or(""))));
    Value::Object(m)
}
/// `prepForm(g, over)`: a prepared edge (prep.js) without its place; `over`: the plate is seen from its other face.
pub fn prep_form(g: &Value, over: bool) -> String {
    let ty = g.get("type").and_then(Value::as_str).unwrap_or("");
    let side = g.get("side").and_then(Value::as_str).unwrap_or("");
    let last = if crate::prep::is_double(ty) {
        String::new()
    } else if over {
        other_side(side).to_string()
    } else {
        jtext(g.get("side"))
    };
    [jtext(g.get("type")), jtext(g.get("angle")), jtext(g.get("land")), jtext(g.get("gap")), last].join("/")
}
fn prep_edge(g: &Value) -> f64 {
    jnum(g.get("edge"))
}
/// `turnPreps(p, v)`: a rectangular plate's prepared edges after turning by variant v (edges 1 and 3 are its ends, 0 and 2 its long
/// edges).
pub fn turn_preps(p: &Part, v: &str) -> Vec<Vec<It>> {
    let [rev, fu, fv] = flips3(v).unwrap_or([false; 3]);
    let mut rows: Vec<Vec<It>> = p
        .shaped
        .preps
        .iter()
        .map(|g| {
            let e = prep_edge(g);
            let turned = if e % 2.0 == 1.0 { rev } else { fu };
            vec![It::N(if turned { (e + 2.0) % 4.0 } else { e }), It::S(prep_form(g, fv))]
        })
        .collect();
    rows.sort_by(|a, b| cmp_arr(a, b));
    rows
}
/// A hole seen after turning the part over by variant v.
#[derive(Clone, Debug)]
pub struct TurnedHole {
    pub face: String,
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub cone: Option<Value>,
    pub slot: Option<crate::slot::Slot>,
    pub wall: f64,
}
/// `turnHole(h, v, L)`.
pub fn turn_hole(h: &crate::build::Hole, v: &str, l: f64) -> TurnedHole {
    let (mut face, mut x, mut y) = (h.face.as_str().to_string(), h.x, h.y);
    let Some([rev, fu, fv]) = flips3(v) else {
        return TurnedHole { face, x, y, d: h.d, cone: h.cone.clone(), slot: h.slot, wall: h.wall };
    };
    // turned over, a countersink opens to the other face
    let cone = match &h.cone {
        Some(c) if if face == "web" { fu } else { fv } => Some(cone_flipped(c)),
        c => c.clone(),
    };
    if rev {
        x = l - x;
    }
    if face == "web" {
        if fv {
            y = -y;
        }
    } else if face == "plate" {
        if fu {
            y = -y;
        }
    } else {
        if fu {
            y = -y;
        }
        if fv {
            face = if face == "top" { "bottom".into() } else { "top".into() };
        }
    }
    // turned in its own face a slot keeps its slope; seen from behind the slope is the other way
    let mirrored = rev != if face == "web" { fv } else { fu };
    let slot = match h.slot {
        Some(s) if mirrored => Some(crate::slot::Slot { run: s.run, a: (180.0 - s.a) % 180.0 }),
        s => s,
    };
    let wall = if h.wall != 0.0 && fu { -h.wall } else { h.wall };
    TurnedHole { face, x, y, d: h.d, cone, slot, wall }
}
fn turn_cut(c: &Cut, v: &str) -> (String, String) {
    let flips = match v {
        "rv" => Some([true, false]),
        "ru" => Some([true, true]),
        "rx" => Some([false, true]),
        _ => None,
    };
    let Some([fe, fs]) = flips else { return (c.end.clone(), c.side.clone()) };
    let end = if fe { if c.end == "start" { "end".into() } else { "start".into() } } else { c.end.clone() };
    let side = if fs { if c.side == "top" { "bottom".into() } else { "top".into() } } else { c.side.clone() };
    (end, side)
}
/// `turnBends(p, v, tol)`: a bent plate's bends (bend.js) seen after turning it over by variant v: end for end moves them, face for
/// face turns them the other way.
pub fn turn_bends(p: &Part, v: &str, tol: f64) -> Vec<Vec<It>> {
    let [rev, _, fv] = flips3(v).unwrap_or([false; 3]);
    let mut rows: Vec<Vec<It>> = p.shaped.bends.as_ref().map_or_else(Vec::new, |b| {
        b.layout
            .bends
            .iter()
            .map(|q| {
                vec![
                    It::N(rq(if rev { p.length - q.at } else { q.at }, tol)),
                    It::N(rq(if fv { -q.angle } else { q.angle }, 0.1)),
                    It::N(rq(q.r, 0.1)),
                ]
            })
            .collect()
    });
    rows.sort_by(|a, b| cmp_arr(a, b));
    rows
}
fn turn_point(p: Local, v: &str, l: f64) -> Local {
    let Some([a, b, c]) = flips3(v) else { return p };
    Local { x: if a { l - p.x } else { p.x }, u: if b { -p.u } else { p.u }, v: if c { -p.v } else { p.v } }
}

/// A rolled round tube with nothing else done to it has no top of its own: only its arc says how it lies.
pub fn is_plain_tube(p: &Part) -> bool {
    p.shaped.curve.is_some() && p.profile.kind == "CHS" && p.holes.is_empty() && p.cuts.is_empty() && p.end_cuts.is_none()
}
/// `tubeAcross(c)`: such a tube's direction across, `[u, v]`, a quarter turn from where its arc goes.
pub fn tube_across(c: &crate::curve::PartCurve) -> [f64; 2] {
    let k = if c.rise < 0.0 { -1.0 } else { 1.0 };
    if c.axis == "weak" { [0.0, -k] } else { [k, 0.0] }
}
/// `turnRoll(p, v, tol)`: a rolled part's bend seen after turning it over by variant v: its axis, radius and developed length, and
/// the side the arc goes to.
pub fn turn_roll(p: &Part, v: &str, tol: f64) -> Vec<Value> {
    let Some(c) = &p.shaped.curve else { return Vec::new() };
    let over = if c.axis == "weak" { v == "rv" || v == "rx" } else { v == "ru" || v == "rx" };
    let mut out: Vec<Value> = Vec::new();
    if !is_plain_tube(p) {
        out.push(Value::from(c.axis));
        out.push(Value::from(if (c.rise < 0.0) != over { -1 } else { 1 }));
    }
    out.push(Value::from(rq(c.r, tol)));
    out.push(Value::from(rq(c.dev, tol)));
    out
}

/// A way a part can be turned: a map of a point `{ x, u, v }` of the part as cut.
#[derive(Clone, Copy, Debug)]
pub enum Turn {
    /// a shaped main part's own canonical way of lying (turned over = the side coordinate changes sign)
    Shape(crate::plate_shape::PlateMap),
    /// a rolled tube: as it lies, and end for end; `s` is 1 or -1, `across` its arc's direction, `l` its cut length
    Tube { s: f64, across: [f64; 2], l: f64 },
    /// one of the box's turns
    Var(&'static str, f64),
}
impl Turn {
    pub fn apply(&self, c: Local) -> Local {
        match *self {
            Turn::Shape(m) => {
                let [x, u] = m.at(c.x, c.u);
                Local { x, u, v: if m.flip { -c.v } else { c.v } }
            }
            Turn::Tube { s, across: [a, b], l } => {
                Local { x: if s > 0.0 { c.x } else { l - c.x }, u: s * (a * c.u + b * c.v), v: a * c.v - b * c.u }
            }
            Turn::Var(v, l) => turn_point(c, v, l),
        }
    }
}

/// The part as it is cut before rolling (curve.js `straight`): its length the developed length, its holes, copes and end cuts measured
/// along the center line. None for a straight part.
fn straight_of(p: &Part) -> Option<Part> {
    let c = p.shaped.curve.as_ref()?;
    let sx = |x: f64| crate::curve::arc_between(c, 0.0, x);
    let mut q = p.clone();
    q.length = c.dev;
    q.frame.len = c.dev;
    for h in &mut q.holes {
        h.x = sx(h.x);
    }
    for k in &mut q.cuts {
        if k.kind == "cope" {
            k.length = if k.end == "start" { sx(k.length) } else { c.dev - sx(p.length - k.length) };
        }
    }
    if let Some(e) = &mut q.end_cuts
        && let Some(f) = &mut e.end
    {
        f.x0 += c.dev - p.length;
    }
    Some(q)
}

/// `edgesOf(p)`'s two ends of each edge.
fn edges_of_part(p: &Part) -> Vec<Value> {
    let part = serde_json::json!({
        "outline": p.outline.clone().unwrap_or(Value::Null),
        "length": p.length,
        "profile": { "b": p.profile.b() },
    });
    crate::prep::edges_of(&part)
}
fn slot_holes(p: &Part) -> Vec<SlotHole> {
    p.holes.iter().map(|h| SlotHole { x: h.x, y: h.y, d: h.d, slot: h.slot, wall: h.wall, sh: false }).collect()
}
/// `shapeOf(p, tol)`: a shaped plate's form: the same whichever way it was drawn.
fn shape_of(p: &Part, tol: f64) -> crate::plate_shape::Canon {
    let mut c = match &p.outline {
        Some(o) => crate::plate_shape::canonical_plate_maps(o, &slot_holes(p), tol),
        None => crate::plate_shape::Canon { sig: String::new(), maps: Vec::new() },
    };
    edge_forms(p, &mut c, tol);
    c
}
/// `edgeForms(p, c, tol)`: adds a shaped plate's countersinks and prepared edges to its form, and keeps only the ways of lying that match
/// them too.
pub fn edge_forms(p: &Part, c: &mut crate::plate_shape::Canon, tol: f64) {
    let cones: Vec<&crate::build::Hole> = p.holes.iter().filter(|h| h.cone.is_some()).collect();
    let edges = if p.shaped.preps.is_empty() { Vec::new() } else { edges_of_part(p) };
    let preps: Vec<&Value> = p.shaped.preps.iter().filter(|g| prep_edge(g) < edges.len() as f64).collect();
    if cones.is_empty() && preps.is_empty() {
        return;
    }
    let at = |m: &crate::plate_shape::PlateMap, x: f64, y: f64| -> Vec<String> {
        m.at(x, y).iter().map(|v| num_to_string(rq(*v, tol))).collect()
    };
    let join_it = |v: Vec<It>| -> Vec<String> {
        v.into_iter()
            .map(|i| match i {
                It::S(s) => s,
                It::N(n) => num_to_string(n),
            })
            .collect()
    };
    let texts: Vec<String> = c
        .maps
        .iter()
        .map(|m| {
            let mut cs: Vec<String> = cones
                .iter()
                .map(|h| {
                    let mut row = at(m, h.x, h.y);
                    let cone = h.cone.as_ref().map(|k| if m.flip { cone_flipped(k) } else { k.clone() });
                    row.extend(join_it(cone_form(cone.as_ref())));
                    row.join(",")
                })
                .collect();
            cs.sort_by(|a, b| utf16_cmp(a, b));
            let mut ps: Vec<String> = preps
                .iter()
                .filter_map(|g| {
                    let e = edges.get(prep_edge(g) as usize)?;
                    let (a, b) = (e.get("a")?, e.get("b")?);
                    let pt = |q: &Value, i: usize| q.get(i).map_or(0.0, |v| crate::js::to_number(v));
                    let mut row = at(m, (pt(a, 0) + pt(b, 0)) / 2.0, (pt(a, 1) + pt(b, 1)) / 2.0);
                    row.push(num_to_string(rq(pt(a, 2).abs(), 0.001)));
                    row.push(prep_form(g, m.flip));
                    Some(row.join(","))
                })
                .collect();
            ps.sort_by(|a, b| utf16_cmp(a, b));
            stringify(&serde_json::json!([cs, ps]))
        })
        .collect();
    let mut best = texts.first().cloned().unwrap_or_default();
    for t in &texts {
        if utf16_cmp(t, &best) == Ordering::Less {
            best = t.clone();
        }
    }
    c.sig = format!("{}#{}", c.sig, best);
    c.maps = c.maps.iter().zip(&texts).filter(|(_, t)| **t == best).map(|(m, _)| *m).collect();
}

/// `endTrims(p, v, tol)`: plane-cut ends (mitres) seen after turning by variant v: for each end, how far its face sits in from that end
/// at the four corners of the section box, in a fixed corner order (a saddle cut: at points round the tube). Square ends add nothing
/// (older marks unchanged).
pub fn end_trims(p: &Part, v: &str, tol: f64) -> Option<Vec<Vec<f64>>> {
    let ec = p.end_cuts.as_ref()?;
    let [rev, fu, fv] = flips3(v).unwrap_or([false; 3]);
    let (l, w, h) = (p.length, p.profile.width / 2.0, p.profile.depth / 2.0);
    let saddle = ec.start.as_ref().is_some_and(|f| f.saddle.is_some()) || ec.end.as_ref().is_some_and(|f| f.saddle.is_some());
    let at: Vec<[f64; 2]> = if saddle {
        (0..16)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::PI / 8.0;
                [w * crate::js::cos(a), h * crate::js::sin(a)]
            })
            .collect()
    } else {
        vec![[-w, -h], [w, -h], [w, h], [-w, h]]
    };
    Some(
        ["start", "end"]
            .iter()
            .map(|end| {
                let src = if rev { if *end == "start" { "end" } else { "start" } } else { end };
                at.iter()
                    .map(|[u, vv]| {
                        let x = p.end_x(src, if fu { -u } else { *u }, if fv { -vv } else { *vv });
                        rq(if src == "start" { x } else { l - x }, tol)
                    })
                    .collect()
            })
            .collect(),
    )
}
/// `weldCuts(p, v)`: what a groove weld of a connection has cut: a member's ends whose flanges are beveled, or a flange plate's beveled
/// end, turned by variant v. Nothing else adds to a form.
pub fn weld_cuts(p: &Part, v: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let g = if p.conn.as_deref().is_some_and(|c| !c.is_empty()) { p.shaped.preps.first() } else { None };
    if let Some(g) = g {
        // both faces of it are alike but for it, so the side it opens to is not a difference
        let side = if p.outline.is_some() {
            ""
        } else if v == "rv" || v == "ru" {
            "end"
        } else {
            "start"
        };
        out.push(serde_json::json!({ "bevel": [g.get("type"), g.get("angle"), g.get("land"), g.get("gap"), side] }));
    }
    if let Some(b) = &p.shaped.end_bevels {
        let order = if v == "rv" || v == "ru" { [1, 0] } else { [0, 1] };
        let ends: Vec<Value> = order
            .iter()
            .map(|i| match b.get(*i).and_then(Option::as_ref) {
                Some(b) => serde_json::json!([
                    b.get("kind"),
                    b.get("angle"),
                    b.get("depth"),
                    if b.get("double").is_some_and(|d| crate::js::truthy(Some(d))) { 2 } else { 1 }
                ]),
                None => Value::from(0),
            })
            .collect();
        out.push(serde_json::json!({ "ends": ends }));
    }
    out
}
/// `weldForm(w)`: what a weld says on the drawings, for the welds that carry a groove or say on which sides they are; empty for every
/// other.
pub fn weld_form(w: &crate::connections::Weld) -> String {
    if w.open || w.both {
        stringify(&serde_json::json!([w.kind, w.size, w.groove.clone().unwrap_or(Value::Null), if w.pending { 1 } else { 0 }]))
    } else {
        String::new()
    }
}

/// `poseOf(p)`: the frame a part's place and turn are read in: its own; a bent plate's (bend.js) as it lies at the middle of its flat
/// length. That is the same steel whichever end the plate was drawn from, so turning it over there is a true turn of the bent piece.
pub fn pose_of(p: &Part) -> Frame {
    let Some(b) = &p.shaped.bends else { return p.frame };
    let f = p.frame;
    let a = crate::bend::turn_at(&b.layout, p.length / 2.0);
    let (c, s) = (crate::js::cos(a), crate::js::sin(a));
    let [v, x] = crate::bend::formed(&b.layout, 0.0, p.length / 2.0);
    let along = [0, 1, 2].map(|i| c * f.x[i] + s * f.v[i]);
    let up = [0, 1, 2].map(|i| c * f.v[i] - s * f.x[i]);
    let at = to_world(&f, x, 0.0, v, p.voff);
    let o = [0, 1, 2].map(|i| at[i] - along[i] * p.length / 2.0 - up[i] * p.voff);
    Frame { x: along, v: up, o, ..f }
}
/// `centerOf(p)`: where a welded-on part sits: the middle of its line, or a shaped plate's centroid.
pub fn center_of(p: &Part) -> V3 {
    if let Some(o) = &p.outline {
        let c = crate::plate_shape::centroid(o);
        return to_world(&p.frame, c[0], c[1], 0.0, p.voff);
    }
    if p.shaped.bends.is_some() {
        return to_world(&pose_of(p), p.length / 2.0, 0.0, 0.0, p.voff);
    }
    [(p.start[0] + p.end[0]) / 2.0, (p.start[1] + p.end[1]) / 2.0, (p.start[2] + p.end[2]) / 2.0]
}

/// The part's own signature in variant v.
fn part_sig(p: &Part, v: &str, tol: f64) -> String {
    if p.outline.is_some() {
        let mut row = vec![
            Value::from("plate"),
            Value::from("outline"),
            Value::from(rq(p.profile.t(), 0.1)),
            Value::from(upper(&p.material)),
            Value::from(shape_of(p, tol).sig),
        ];
        row.extend(weld_cuts(p, "id"));
        return stringify(&Value::Array(row));
    }
    let st = straight_of(p);
    let q = st.as_ref().unwrap_or(p);
    let l = q.length;
    let mut holes: Vec<Vec<It>> = q
        .holes
        .iter()
        .map(|h| {
            let h = turn_hole(h, v, l);
            let mut row = vec![It::S(h.face.clone()), It::N(rq(h.x, tol)), It::N(rq(h.y, tol)), It::N(rq(h.d, 0.1))];
            row.extend(cone_form(h.cone.as_ref()));
            let sh = SlotHole { x: h.x, y: h.y, d: h.d, slot: h.slot, wall: h.wall, sh: false };
            row.extend(crate::slot::slot_form(&sh, &|x| rq(x, tol)).into_iter().map(|x| match x {
                Value::String(s) => It::S(s),
                n => It::N(n.as_f64().unwrap_or(f64::NAN)),
            }));
            row
        })
        .collect();
    holes.sort_by(|a, b| cmp_arr(a, b));
    let mut cuts: Vec<Vec<It>> = q
        .cuts
        .iter()
        .map(|c| {
            let (end, side) = turn_cut(c, v);
            let mut row = vec![It::S(c.kind.clone()), It::S(end), It::S(side), It::N(rq(c.length, tol)), It::N(rq(c.depth, tol))];
            if c.r > 0.0 {
                row.push(It::N(rq(c.r, tol)));
            }
            if c.depth_in > 0.0 {
                row.push(It::S("i".into()));
                row.push(It::N(rq(c.depth_in, tol)));
            }
            row
        })
        .collect();
    cuts.sort_by(|a, b| cmp_arr(a, b));
    let ends = end_trims(q, v, tol);
    let preps = turn_preps(p, v);
    let kind = if p.kind == "plate" { "plate".to_string() } else { p.kind.to_string() };
    let mut row = vec![
        Value::from(kind),
        Value::from(upper(&p.profile_name)),
        Value::from(upper(&p.material)),
        Value::from(rq(l, tol)),
        arr_json(&holes),
        arr_json(&cuts),
    ];
    if let Some(e) = ends {
        row.push(Value::Array(e.iter().map(|r| Value::Array(r.iter().map(|x| Value::from(*x)).collect())).collect()));
    }
    if !preps.is_empty() {
        row.push(serde_json::json!({ "preps": arr_json(&preps) }));
    }
    row.extend(weld_cuts(p, v));
    if mt(p) != p.kind.as_str() {
        row.push(Value::from(mt(p)));
    }
    if p.shaped.curve.is_some() {
        row.push(serde_json::json!({ "roll": turn_roll(p, v, tol) }));
    }
    if p.shaped.bends.is_some() {
        row.push(serde_json::json!({ "bends": arr_json(&turn_bends(p, v, tol)) }));
    }
    stringify(&Value::Array(row))
}

/// `turnsOf(p, own, tol)`: the ways a part can be turned that give its own canonical form: maps of a point `{ x, u, v }` of the part as cut.
pub fn turns_of(p: &Part, own: &str, tol: f64) -> Vec<Turn> {
    if p.outline.is_some() {
        return shape_of(p, tol).maps.into_iter().map(Turn::Shape).collect();
    }
    let l = p.cut_length();
    if is_plain_tube(p) {
        let across = p.shaped.curve.as_ref().map_or([1.0, 0.0], tube_across);
        return [1.0, -1.0].iter().map(|s| Turn::Tube { s: *s, across, l }).collect();
    }
    variants_for(&p.profile.kind).iter().filter(|v| part_sig(p, v, tol) == own).map(|v| Turn::Var(v, l)).collect()
}
/// `turnsOnto(p, q, tol)`: the turns (named as `turn_hole`, `turn_cut` and `turn_point` take them) that lay part p on part q, a piece with
/// the same mark. Both go by way of the form they share: seen as they lie, two such pieces can round to different numbers.
pub fn turns_onto(p: &Part, q: &Part, tol: f64) -> Vec<&'static str> {
    const ALL: [&str; 4] = ["id", "rv", "ru", "rx"];
    let onto = |s: &Part| -> Vec<usize> {
        let sigs: Vec<(String, &str)> = variants_for(&s.profile.kind).iter().map(|v| (part_sig(s, v, tol), *v)).collect();
        let mut best: Option<&String> = None;
        for (g, _) in &sigs {
            if best.is_none_or(|b| utf16_cmp(g, b) == Ordering::Less) {
                best = Some(g);
            }
        }
        sigs.iter().filter(|(g, _)| Some(g) == best).filter_map(|(_, v)| ALL.iter().position(|a| a == v)).collect()
    };
    let back = onto(q);
    let mut out: Vec<&'static str> = Vec::new();
    for a in onto(p) {
        for b in &back {
            if let Some(v) = ALL.get(a ^ b)
                && !out.contains(v)
            {
                out.push(v);
            }
        }
    }
    out
}

/// A way a welded-on part lies: its length's and its width's directions in its own axes (the width `None`: any turn about its length is
/// the same, a pipe).
type Way = (V3, Option<V3>);
/// `waysOf(p, own, tol)`: the ways a part's own form can lie on it: the form's x and u directions in the part's own (x, u, v) axes. Two parts
/// of one mark lie the same way when these, seen from the main part, are the same set.
pub fn ways_of(p: &Part, own: &str, tol: f64) -> Vec<Way> {
    if p.outline.is_some() {
        return shape_of(p, tol)
            .maps
            .iter()
            .map(|m| {
                let (o, a, b) = (m.at(0.0, 0.0), m.at(1.0, 0.0), m.at(0.0, 1.0));
                ([a[0] - o[0], b[0] - o[0], 0.0], Some([a[1] - o[1], b[1] - o[1], 0.0]))
            })
            .collect();
    }
    let (k, w, h, l) = (p.profile.kind.as_str(), p.profile.width, p.profile.depth, p.length);
    let plain = p.holes.is_empty()
        && p.cuts.is_empty()
        && p.end_cuts.is_none()
        && p.shaped.curve.is_none()
        && p.shaped.bends.is_none()
        && p.shaped.preps.is_empty();
    let mut bases: Vec<(V3, V3)> = vec![([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])];
    if plain && (k == "RHS" || k == "PL") && (w - h).abs() < 0.1 {
        bases.push(([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])); // a square section, a quarter about its length
    }
    if plain && k == "L" && (w - h).abs() < 0.1 {
        bases.push(([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0])); // an equal-leg angle end for end, its legs changing places
    }
    if k == "PL"
        && (w - l).abs() <= tol
        && p.cuts.is_empty()
        && p.end_cuts.is_none()
        && p.shaped.bends.is_none()
        && p.shaped.preps.is_empty()
    {
        // a square plate, a quarter in its plane, if its holes land on its holes
        let at = |f: &dyn Fn(f64, f64) -> [f64; 2]| -> String {
            let mut rows: Vec<String> = p
                .holes
                .iter()
                .map(|q| {
                    let c = f(q.x - l / 2.0, q.y);
                    let mut row = vec![num_to_string(rq(c[0], tol)), num_to_string(rq(c[1], tol)), num_to_string(rq(q.d, 0.1))];
                    for i in cone_form(q.cone.as_ref()) {
                        row.push(match i {
                            It::S(s) => s,
                            It::N(n) => num_to_string(n),
                        });
                    }
                    let sh = SlotHole { x: q.x, y: q.y, d: q.d, slot: q.slot, wall: q.wall, sh: false };
                    for x in crate::slot::slot_form(&sh, &|x| rq(x, tol)) {
                        row.push(match x {
                            Value::String(s) => s,
                            n => num_to_string(n.as_f64().unwrap_or(f64::NAN)),
                        });
                    }
                    row.join(",")
                })
                .collect();
            rows.sort_by(|a, b| utf16_cmp(a, b));
            rows.join(";")
        };
        if at(&|x, y| [x, y]) == at(&|x, y| [y, -x]) {
            bases.push(([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]));
        }
    }
    let flips = |v: &str| -> [f64; 2] {
        match v {
            "rv" => [-1.0, -1.0],
            "ru" => [-1.0, 1.0],
            "rx" => [1.0, -1.0],
            _ => [1.0, 1.0],
        }
    };
    let turns: Vec<[f64; 2]> = variants_for(&p.profile.kind).iter().filter(|v| part_sig(p, v, tol) == own).map(|v| flips(v)).collect();
    if is_plain_tube(p) {
        let across = p.shaped.curve.as_ref().map_or([1.0, 0.0], tube_across);
        return [1.0, -1.0].iter().map(|s| ([*s, 0.0, 0.0], Some([0.0, across[0] * s, across[1] * s]))).collect();
    }
    if plain && k == "CHS" {
        return vec![([1.0, 0.0, 0.0], None), ([-1.0, 0.0, 0.0], None)];
    }
    let sc = |d: V3, a: f64| -> V3 { [d[0] * a, d[1] * a, d[2] * a] };
    let mut out = Vec::new();
    for (x, u) in &bases {
        for [a, b] in &turns {
            out.push((sc(*x, *a), Some(sc(*u, *b))));
        }
    }
    out
}

/// `liesOf(s, own, main, turns, tol)`: how part `s` lies on the main part, for each of the main part's turns: the same text for the
/// same steel.
pub fn lies_of(s: &Part, own: &str, main: &Part, turns: &[Turn], tol: f64) -> Vec<String> {
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (f, m) = (pose_of(s), pose_of(main));
    let ways: Vec<Vec<Local>> = ways_of(s, own, tol)
        .iter()
        .map(|(x, u)| {
            [Some(*x), *u]
                .into_iter()
                .flatten()
                .map(|d| {
                    let at = [0, 1, 2].map(|i| f.x[i] * d[0] + f.u[i] * d[1] + f.v[i] * d[2]);
                    Local { x: dot(at, m.x), u: dot(at, m.u), v: dot(at, m.v) }
                })
                .collect()
        })
        .collect();
    turns
        .iter()
        .map(|turn| {
            let o = turn.apply(Local { x: 0.0, u: 0.0, v: 0.0 });
            let mut best: Option<String> = None;
            for way in &ways {
                let text = way
                    .iter()
                    .map(|d| {
                        let q = turn.apply(*d);
                        [num_to_string(rq(q.x - o.x, 0.01)), num_to_string(rq(q.u - o.u, 0.01)), num_to_string(rq(q.v - o.v, 0.01))]
                            .join(",")
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                if best.as_ref().is_none_or(|b| utf16_cmp(&text, b) == Ordering::Less) {
                    best = Some(text);
                }
            }
            best.unwrap_or_default()
        })
        .collect()
}

/// A part-mark row.
#[derive(Clone, Debug)]
pub struct PartRow {
    pub mark: String,
    pub kind: String,
    pub profile: String,
    pub material: String,
    pub length: f64,
    pub count: usize,
    pub unit_weight: f64,
    pub ids: Vec<String>,
    pub phase: f64,
}
/// An assembly-mark row.
#[derive(Clone, Debug)]
pub struct AsmRow {
    pub mark: String,
    pub main: String,
    pub count: usize,
    pub weight: f64,
    pub ids: Vec<String>,
    pub members: Vec<String>,
    pub phase: f64,
}
/// `markParts(built, opts)`.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    pub part_mark: Vec<(String, String)>,
    pub asm_mark: Vec<(String, String)>,
    pub asm_of: Vec<(String, String)>,
    pub parts: Vec<PartRow>,
    pub assemblies: Vec<AsmRow>,
    pub phased: bool,
    /// `marks.forms`: `part:<mark>` / `asm:<mark>` → the form the mark was given for
    pub forms: Vec<(String, String)>,
    pm: HashMap<String, usize>,
    am: HashMap<String, usize>,
    ao: HashMap<String, usize>,
}
fn map_set(list: &mut Vec<(String, String)>, idx: &mut HashMap<String, usize>, k: &str, v: String) {
    match idx.get(k) {
        Some(&i) => {
            if let Some(slot) = list.get_mut(i) {
                slot.1 = v;
            }
        }
        None => {
            idx.insert(k.to_string(), list.len());
            list.push((k.to_string(), v));
        }
    }
}
impl Marks {
    pub fn part_mark(&self, id: &str) -> Option<&str> {
        self.pm.get(id).and_then(|&i| self.part_mark.get(i)).map(|x| x.1.as_str())
    }
    pub fn asm_mark(&self, id: &str) -> Option<&str> {
        self.am.get(id).and_then(|&i| self.asm_mark.get(i)).map(|x| x.1.as_str())
    }
    pub fn asm_of(&self, id: &str) -> Option<&str> {
        self.ao.get(id).and_then(|&i| self.asm_of.get(i)).map(|x| x.1.as_str())
    }
}

struct Grp<'a> {
    sig: String,
    first: &'a Part,
    ids: Vec<String>,
    mark: String,
}

pub fn mark_parts(built: &Built, tol: f64, per_phase: bool) -> Marks {
    mark_parts_kept(built, tol, per_phase, &[])
}

/// `markParts(built, { tol, perPhase, kept })`: marks kept since a drawing with them was issued (`kept`, kept-marks.js) stay as
/// they were; every other mark is numbered round them.
pub fn mark_parts_kept(built: &Built, tol: f64, per_phase: bool, kept: &[crate::kept_marks::Kept]) -> Marks {
    let parts = &built.parts;
    // every part's signature under each way of turning it over, worked out once (the assemblies below reuse them)
    let all_sigs: Vec<Vec<String>> =
        crate::js::par_map(parts, |p| variants_for(&p.profile.kind).iter().map(|v| part_sig(p, v, tol)).collect());
    let phased = per_phase && {
        let mut seen: Vec<f64> = Vec::new();
        for p in parts {
            let ph = or(p.phase, 1.0);
            if !seen.contains(&ph) {
                seen.push(ph);
            }
        }
        seen.len() > 1
    };
    let ph = |p: &Part| if phased { or(p.phase, 1.0) } else { 0.0 };
    let pre0 = |p: &Part| if phased { format!("{}-", num_to_string(or(p.phase, 1.0))) } else { String::new() };
    let mut own_sig: Vec<String> = Vec::with_capacity(parts.len());
    let mut groups: Vec<Grp> = Vec::new();
    let mut gidx: HashMap<String, usize> = HashMap::new();
    for (p, sigs) in parts.iter().zip(&all_sigs) {
        let mut best: Option<String> = None;
        for s in sigs {
            if best.as_ref().is_none_or(|b| utf16_cmp(s, b) == Ordering::Less) {
                best = Some(s.clone());
            }
        }
        let best = best.unwrap_or_default();
        let sig = if phased { format!("{}|{}", num_to_string(or(p.phase, 1.0)), best) } else { best.clone() };
        own_sig.push(best);
        match gidx.get(&sig) {
            Some(&i) => {
                if let Some(g) = groups.get_mut(i) {
                    g.ids.push(p.id.clone());
                }
            }
            None => {
                gidx.insert(sig.clone(), groups.len());
                groups.push(Grp { sig, first: p, ids: vec![p.id.clone()], mark: String::new() });
            }
        }
    }
    groups.sort_by(|a, b| {
        let mut c = ph(a.first) - ph(b.first);
        if c == 0.0 || c.is_nan() {
            c = type_order(mt(a.first)) - type_order(mt(b.first));
        }
        if c == 0.0 || c.is_nan() {
            c = locale_compare_num(&a.first.profile_name, &b.first.profile_name);
        }
        if c == 0.0 || c.is_nan() {
            c = b.first.cut_length() - a.first.cut_length();
        }
        if c == 0.0 || c.is_nan() {
            c = if utf16_cmp(&a.sig, &b.sig) == Ordering::Less { -1.0 } else { 1.0 };
        }
        crate::js::ord(c)
    });
    let mut counters: HashMap<String, f64> = HashMap::new();
    let mut out = Marks { phased, ..Marks::default() };
    let own_of = |id: &str| -> String { parts.iter().position(|p| p.id == id).and_then(|i| own_sig.get(i)).cloned().unwrap_or_default() };
    // the next number nobody has: a kept mark of the same family is skipped
    let next = |count: &mut HashMap<String, f64>, pre: &str, taken: &std::collections::BTreeSet<String>| -> String {
        loop {
            let n = count.get(pre).copied().unwrap_or(0.0) + 1.0;
            count.insert(pre.to_string(), n);
            let m = format!("{pre}{}", num_to_string(n));
            if !taken.contains(&m) {
                return m;
            }
        }
    };
    let part_kept = if kept.is_empty() {
        crate::kept_marks::Claimed::default()
    } else {
        let gs: Vec<crate::kept_marks::KeptGroup> = groups
            .iter()
            .map(|g| crate::kept_marks::KeptGroup {
                print: crate::kept_marks::print_of(&own_of(&g.ids[0])),
                ids: g.ids.clone(),
                phase: or(g.first.phase, 1.0),
                letters: part_prefix(mt(g.first)).to_string(),
            })
            .collect();
        crate::kept_marks::claim_kept(&gs, kept, "part", phased)
    };
    for (gi, g) in groups.iter_mut().enumerate() {
        let pre = format!("{}{}", pre0(g.first), part_prefix(mt(g.first)));
        g.mark = match part_kept.marks.iter().find(|(i, _)| *i == gi) {
            Some((_, m)) if !m.is_empty() => m.clone(),
            _ => next(&mut counters, &pre, &part_kept.taken),
        };
        out.forms.push((format!("part:{}", g.mark), own_of(&g.ids[0])));
        for id in &g.ids {
            map_set(&mut out.part_mark, &mut out.pm, id, g.mark.clone());
        }
        out.parts.push(PartRow {
            mark: g.mark.clone(),
            kind: g.first.kind.to_string(),
            profile: g.first.profile_name.clone(),
            material: g.first.material.to_string(),
            length: g.first.cut_length(),
            count: g.ids.len(),
            unit_weight: g.first.weight,
            ids: g.ids.clone(),
            phase: or(g.first.phase, 1.0),
        });
    }

    // assemblies: every part not attached to another is a main part
    let mut attached: Vec<(String, Vec<&Part>)> = Vec::new();
    let mut at_idx: HashMap<String, usize> = HashMap::new();
    for p in parts {
        // one welded to a welded-on part (a base plate on a stub) belongs to the main part under both
        let mut q = p;
        let mut seen: Vec<&str> = Vec::new();
        while let Some(a) = q.attach_to.as_deref().filter(|a| built.by_id.contains_key(*a) && !seen.contains(&q.id.as_str())) {
            seen.push(q.id.as_str());
            match built.get(a) {
                Some(n) => q = n,
                None => break,
            }
        }
        let main = q.id.clone();
        map_set(&mut out.asm_of, &mut out.ao, &p.id, main.clone());
        if main != p.id {
            match at_idx.get(&main) {
                Some(&i) => {
                    if let Some(x) = attached.get_mut(i) {
                        x.1.push(p);
                    }
                }
                None => {
                    at_idx.insert(main.clone(), attached.len());
                    attached.push((main, vec![p]));
                }
            }
        }
    }
    let own_sig_of =
        |id: &str| -> String { parts.iter().position(|p| p.id == id).and_then(|i| own_sig.get(i)).cloned().unwrap_or_default() };
    let subs_of = |id: &str| -> &[&Part] { at_idx.get(id).and_then(|&i| attached.get(i)).map_or(&[][..], |x| x.1.as_slice()) };
    // part id -> what its welds to the main part say (weld_form)
    let mut joined: HashMap<String, Vec<String>> = HashMap::new();
    for w in &built.welds {
        let f = weld_form(w);
        if f.is_empty() {
            continue;
        }
        if let Some(id) = w.between.iter().find(|x| out.asm_of(x) != Some(x.as_str())) {
            let e = joined.entry(id.clone()).or_default();
            e.push(f);
            e.sort_by(|a, b| utf16_cmp(a, b));
        }
    }
    let mut asm_sig: Vec<(String, String)> = Vec::new();
    let mut as_idx: HashMap<String, usize> = HashMap::new();
    for (pi, p) in parts.iter().enumerate() {
        if out.asm_of(&p.id) != Some(p.id.as_str()) {
            continue;
        }
        let subs = subs_of(&p.id);
        let mut best: Option<String> = None;
        let sigs = all_sigs.get(pi).map_or(&[][..], Vec::as_slice);
        let own = own_sig.get(pi).map_or("", String::as_str);
        let turns: Vec<Turn> = if p.outline.is_some() || is_plain_tube(p) {
            turns_of(p, own, tol)
        } else {
            let l = p.cut_length();
            variants_for(&p.profile.kind).iter().zip(sigs).filter(|(_, o)| o.as_str() == own).map(|(v, _)| Turn::Var(v, l)).collect()
        };
        let lies: Vec<Vec<String>> = subs.iter().map(|s| lies_of(s, &own_sig_of(&s.id), p, &turns, tol)).collect();
        let pose = pose_of(p);
        for (k, turn) in turns.iter().enumerate() {
            let mut at: Vec<Vec<It>> = subs
                .iter()
                .enumerate()
                .map(|(si, s)| {
                    let c = to_local(&pose, center_of(s), p.voff);
                    let tp = turn.apply(Local { x: crate::curve::along_part(p.length, p.shaped.curve.as_ref(), c.x), ..c });
                    let mk = out.part_mark(&s.id).map(|m| It::S(m.to_string()));
                    vec![
                        mk.unwrap_or(It::N(f64::NAN)),
                        It::N(rq(tp.x, tol)),
                        It::N(rq(tp.u, tol)),
                        It::N(rq(tp.v, tol)),
                        It::S(lies.get(si).and_then(|l| l.get(k)).cloned().unwrap_or_default()),
                        It::S(joined.get(&s.id).map(|j| j.join(",")).unwrap_or_default()),
                    ]
                })
                .collect();
            at.sort_by(|a, b| cmp_arr(a, b));
            let first4: Vec<Vec<It>> = at.iter().map(|a| a.iter().take(4).cloned().collect()).collect();
            let lie_col: Vec<Value> = at.iter().filter_map(|a| a.get(4)).map(it_json).collect();
            let mut row = vec![out.part_mark(&p.id).map_or(Value::Null, Value::from), arr_json(&first4), Value::Array(lie_col)];
            if at.iter().any(|a| matches!(a.get(5), Some(It::S(j)) if !j.is_empty())) {
                row.push(Value::Array(at.iter().filter_map(|a| a.get(5)).map(it_json).collect()));
            }
            let s = stringify(&Value::Array(row));
            if best.as_ref().is_none_or(|b| utf16_cmp(&s, b) == Ordering::Less) {
                best = Some(s);
            }
        }
        map_set(&mut asm_sig, &mut as_idx, &p.id, best.unwrap_or_else(|| "null".into()));
    }
    struct AGrp<'a> {
        sig: String,
        ids: Vec<String>,
        main: &'a Part,
    }
    let mut agroups: Vec<AGrp> = Vec::new();
    let mut ag_idx: HashMap<String, usize> = HashMap::new();
    for (id, s) in &asm_sig {
        match ag_idx.get(s) {
            Some(&i) => {
                if let Some(g) = agroups.get_mut(i) {
                    g.ids.push(id.clone());
                }
            }
            None => {
                let Some(main) = built.get(id) else { continue };
                ag_idx.insert(s.clone(), agroups.len());
                agroups.push(AGrp { sig: s.clone(), ids: vec![id.clone()], main });
            }
        }
    }
    let fam = |m: &Part| -> String {
        match m.asm_as.as_deref() {
            Some(a) if at_idx.contains_key(&m.id) && has_prefix(a) => a.to_string(),
            _ => mt(m).to_string(),
        }
    };
    let pmk = |id: &str| out.part_mark(id).unwrap_or("").to_string();
    agroups.sort_by(|a, b| {
        let mut c = ph(a.main) - ph(b.main);
        if c == 0.0 || c.is_nan() {
            c = type_order(&fam(a.main)) - type_order(&fam(b.main));
        }
        if c == 0.0 || c.is_nan() {
            c = locale_compare_num(&pmk(&a.main.id), &pmk(&b.main.id));
        }
        if c == 0.0 || c.is_nan() {
            c = if utf16_cmp(&a.sig, &b.sig) == Ordering::Less { -1.0 } else { 1.0 };
        }
        crate::js::ord(c)
    });
    let mut acount: HashMap<String, f64> = HashMap::new();
    let mut asm_rows = Vec::new();
    let mut asm_marks: Vec<(String, String)> = Vec::new();
    let mut asm_forms: Vec<(String, String)> = Vec::new();
    let asm_kept = if kept.is_empty() {
        crate::kept_marks::Claimed::default()
    } else {
        let gs: Vec<crate::kept_marks::KeptGroup> = agroups
            .iter()
            .map(|g| crate::kept_marks::KeptGroup {
                print: crate::kept_marks::print_of(&g.sig),
                ids: g.ids.clone(),
                phase: or(g.main.phase, 1.0),
                letters: asm_prefix(&fam(g.main)).to_string(),
            })
            .collect();
        crate::kept_marks::claim_kept(&gs, kept, "asm", phased)
    };
    for (gi, g) in agroups.iter().enumerate() {
        let pre = format!("{}{}", pre0(g.main), asm_prefix(&fam(g.main)));
        let mark = match asm_kept.marks.iter().find(|(i, _)| *i == gi) {
            Some((_, m)) if !m.is_empty() => m.clone(),
            _ => next(&mut acount, &pre, &asm_kept.taken),
        };
        asm_forms.push((format!("asm:{mark}"), g.sig.clone()));
        for id in &g.ids {
            asm_marks.push((id.clone(), mark.clone()));
        }
        let subs = subs_of(&g.main.id);
        let mut members = vec![pmk(&g.main.id)];
        members.extend(subs.iter().map(|s| pmk(&s.id)));
        asm_rows.push(AsmRow {
            mark,
            main: pmk(&g.main.id),
            count: g.ids.len(),
            weight: g.main.weight + subs.iter().fold(0.0, |s, x| s + x.weight),
            ids: g.ids.clone(),
            members,
            phase: or(g.main.phase, 1.0),
        });
    }
    out.forms.extend(asm_forms);
    for (id, m) in asm_marks {
        map_set(&mut out.asm_mark, &mut out.am, &id, m);
    }
    out.assemblies = asm_rows;
    if !kept.is_empty() {
        // kept marks break the order of the numbers: list by mark within each phase and family
        let by_mark = |ka: f64, kb: f64, pa: f64, pb: f64, ma: &str, mb: &str| {
            let mut c = if phased { pa - pb } else { 0.0 };
            if c == 0.0 || c.is_nan() {
                c = ka - kb;
            }
            if c == 0.0 || c.is_nan() {
                c = locale_compare_num(ma, mb);
            }
            crate::js::ord(c)
        };
        let fam_of_part = |ids: &[String]| ids.first().and_then(|i| built.get(i)).map_or(f64::NAN, |m| type_order(mt(m)));
        out.parts.sort_by(|a, b| by_mark(fam_of_part(&a.ids), fam_of_part(&b.ids), a.phase, b.phase, &a.mark, &b.mark));
        let kind_of = |ids: &[String]| ids.first().and_then(|i| built.get(i)).map_or(f64::NAN, |m| type_order(&fam(m)));
        out.assemblies.sort_by(|a, b| by_mark(kind_of(&a.ids), kind_of(&b.ids), a.phase, b.phase, &a.mark, &b.mark));
    }
    out
}

/// A bolt-list row.
#[derive(Clone, Debug)]
pub struct BoltRow {
    pub kind: String,
    pub d: f64,
    pub length: f64,
    pub grade: String,
    pub count: usize,
}
/// `boltList(bolts)`.
pub fn bolt_list(bolts: &[crate::connections::Bolt]) -> Vec<BoltRow> {
    let mut rows: Vec<BoltRow> = Vec::new();
    let mut idx: HashMap<String, usize> = HashMap::new();
    for b in bolts {
        let k = format!("{}|{}|{}|{}", b.kind, num_to_string(b.d), num_to_string(b.length), b.grade);
        match idx.get(&k) {
            Some(&i) => {
                if let Some(r) = rows.get_mut(i) {
                    r.count = r.count.saturating_add(1);
                }
            }
            None => {
                idx.insert(k, rows.len());
                rows.push(BoltRow { kind: b.kind.clone(), d: b.d, length: b.length, grade: b.grade.clone(), count: 1 });
            }
        }
    }
    rows.sort_by(|a, b| {
        let mut c = locale_compare(&a.kind, &b.kind);
        if c == 0.0 || c.is_nan() {
            c = a.d - b.d;
        }
        if c == 0.0 || c.is_nan() {
            c = a.length - b.length;
        }
        crate::js::ord(c)
    });
    rows
}

/// `bomTables(marks, bolts)`.
pub struct Bom {
    pub parts: Vec<Vec<String>>,
    pub assemblies: Vec<Vec<String>>,
    pub bolts: Vec<Vec<String>>,
    pub total_weight: f64,
}
pub fn bom_tables(marks: &Marks, bolts: &[crate::connections::Bolt]) -> Bom {
    let kg = |v: f64| to_fixed(v, 1);
    let col = |k: &str| t0(&format!("marks.col.{k}"));
    let mut parts = vec![
        ["part-mark", "type", "profile", "material", "length", "count", "unit-weight", "total-weight"]
            .iter()
            .map(|k| col(k))
            .collect::<Vec<_>>(),
    ];
    for p in &marks.parts {
        parts.push(vec![
            p.mark.clone(),
            p.kind.clone(),
            p.profile.clone(),
            p.material.clone(),
            num_to_string(round(p.length)),
            p.count.to_string(),
            kg(p.unit_weight),
            kg(p.unit_weight * p.count as f64),
        ]);
    }
    let tw = marks.parts.iter().fold(0.0, |s, p| s + p.unit_weight * p.count as f64);
    let tc = marks.parts.iter().fold(0usize, |s, p| s.saturating_add(p.count));
    parts.push(vec![t0("marks.total"), String::new(), String::new(), String::new(), String::new(), tc.to_string(), String::new(), kg(tw)]);
    let mut asm =
        vec![["assembly-mark", "main-part", "parts", "count", "unit-weight", "total-weight"].iter().map(|k| col(k)).collect::<Vec<_>>()];
    for a in &marks.assemblies {
        asm.push(vec![
            a.mark.clone(),
            a.main.clone(),
            a.members.join(" + "),
            a.count.to_string(),
            kg(a.weight),
            kg(a.weight * a.count as f64),
        ]);
    }
    let mut bl = vec![["fastener", "diameter", "length", "grade", "count"].iter().map(|k| col(k)).collect::<Vec<_>>()];
    for b in bolt_list(bolts) {
        bl.push(vec![
            if b.kind == "ANCHORBOLT" { t0("marks.anchor-rod") } else { t0("marks.bolt") },
            num_to_string(b.d),
            num_to_string(b.length),
            b.grade.clone(),
            b.count.to_string(),
        ]);
    }
    Bom { parts, assemblies: asm, bolts: bl, total_weight: tw }
}

/// `markFootings(footings, {perPhase})` (stored footings) → [(id, mark)] in the order marks were given.
pub fn mark_footings(footings: &[crate::jv::JVal], per_phase: bool) -> Vec<(String, String)> {
    mark_footings_kept(footings, per_phase, &[])
}

/// `markFootings(footings, {perPhase, kept})`: footings whose mark was kept since a drawing was issued keep it; the others are
/// numbered round them.
pub fn mark_footings_kept(footings: &[crate::jv::JVal], per_phase: bool, kept: &[crate::kept_marks::Kept]) -> Vec<(String, String)> {
    let phase = |f: &crate::jv::JVal| or(crate::js::f(f.get("phase")), 1.0);
    let phased = per_phase && {
        let mut seen: Vec<f64> = Vec::new();
        for f in footings {
            let p = phase(f);
            if !seen.contains(&p) {
                seen.push(p);
            }
        }
        seen.len() > 1
    };
    let mut list: Vec<&crate::jv::JVal> = footings.iter().collect();
    if phased {
        list.sort_by(|a, b| crate::js::ord(phase(a) - phase(b)));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut oidx: HashMap<String, usize> = HashMap::new();
    let mut count: HashMap<String, f64> = HashMap::new();
    // the groups in the order each form was first met: (form with phase prefix, prefix, group for claimKept, footing ids)
    let mut seen: Vec<(String, String, crate::kept_marks::KeptGroup)> = Vec::new();
    let mut sidx: HashMap<String, usize> = HashMap::new();
    for f in &list {
        let pre = if phased { format!("{}-", num_to_string(phase(f))) } else { String::new() };
        // JSON.stringify([f.L, f.B, f.H, f.concrete, f.mat, f.starters])
        let mut o = cc_m3d::json::Out::new(false);
        o.ch('[');
        for (i, key) in ["L", "B", "H", "concrete", "mat", "starters"].into_iter().enumerate() {
            if i > 0 {
                o.ch(',');
            }
            match f.get(key) {
                Some(v) => v.write(&mut o),
                None => o.raw("null"),
            }
        }
        o.ch(']');
        let form = o.s;
        let k = format!("{pre}{form}");
        let id = crate::js::string_of(f.get("id"));
        let gi = match sidx.get(&k) {
            Some(&i) => i,
            None => {
                let print = if kept.is_empty() { String::new() } else { crate::kept_marks::print_of(&form) };
                sidx.insert(k.clone(), seen.len());
                seen.push((
                    k.clone(),
                    pre.clone(),
                    crate::kept_marks::KeptGroup {
                        print,
                        ids: Vec::new(),
                        phase: or(crate::js::f(f.get("phase")), 1.0),
                        letters: "F".into(),
                    },
                ));
                seen.len() - 1
            }
        };
        if let Some(g) = seen.get_mut(gi) {
            g.2.ids.push(id);
        }
    }
    let groups: Vec<crate::kept_marks::KeptGroup> = seen.iter().map(|g| g.2.clone()).collect();
    let claimed = crate::kept_marks::claim_kept(&groups, kept, "foot", phased);
    let mut marks_of: Vec<String> = Vec::new();
    for (gi, (_, pre, g)) in seen.iter().enumerate() {
        let had = claimed.marks.iter().find(|(i, _)| *i == gi).map(|x| x.1.clone());
        let mut m = had.clone().unwrap_or_default();
        while m.is_empty() || (had.is_none() && claimed.taken.contains(&m)) {
            let n = count.get(pre).copied().unwrap_or(0.0) + 1.0;
            count.insert(pre.clone(), n);
            m = format!("{pre}F{}", num_to_string(n));
        }
        let _ = g;
        marks_of.push(m);
    }
    let mut by_id: HashMap<&str, &str> = HashMap::new();
    for (gi, (_, _, g)) in seen.iter().enumerate() {
        for id in &g.ids {
            if let Some(m) = marks_of.get(gi) {
                by_id.insert(id.as_str(), m.as_str());
            }
        }
    }
    for f in &list {
        let id = crate::js::string_of(f.get("id"));
        let m = by_id.get(id.as_str()).map(|m| (*m).to_string()).unwrap_or_default();
        map_set(&mut out, &mut oidx, &id, m);
    }
    out
}

/// The JSON of marks (Maps as objects, as the parity kit's canon writes them).
pub fn marks_json(m: &Marks) -> Value {
    let map = |l: &[(String, String)]| {
        let mut o = serde_json::Map::new();
        for (k, v) in l {
            o.insert(k.clone(), Value::from(v.clone()));
        }
        Value::Object(o)
    };
    Obj::new()
        .set("partMark", map(&m.part_mark))
        .set("asmMark", map(&m.asm_mark))
        .set("asmOf", map(&m.asm_of))
        .set(
            "parts",
            Value::Array(
                m.parts
                    .iter()
                    .map(|p| {
                        Obj::new()
                            .set("mark", p.mark.as_str())
                            .set("type", p.kind.as_str())
                            .set("profile", p.profile.as_str())
                            .set("material", p.material.as_str())
                            .set("length", p.length)
                            .set("count", p.count)
                            .set("unitWeight", p.unit_weight)
                            .set("ids", p.ids.clone())
                            .set("phase", p.phase)
                            .done()
                    })
                    .collect(),
            ),
        )
        .set(
            "assemblies",
            Value::Array(
                m.assemblies
                    .iter()
                    .map(|a| {
                        Obj::new()
                            .set("mark", a.mark.as_str())
                            .set("main", a.main.as_str())
                            .set("count", a.count)
                            .set("weight", a.weight)
                            .set("ids", a.ids.clone())
                            .set("members", a.members.clone())
                            .set("phase", a.phase)
                            .done()
                    })
                    .collect(),
            ),
        )
        .set("phased", m.phased)
        .done()
}

#[cfg(test)]
mod shaped_mark_tests {
    use super::*;
    use crate::build::build;
    use crate::model::{Model, starter_state};
    use serde_json::json;
    fn add_trap(m: &mut Model, start: [f64; 3], end: [f64; 3], outline: Value) -> String {
        m.change("add", |tx| {
            tx.add_member(Some(&json!({
                "type": "plate", "profile": "PL12x200", "material": "S355", "start": start, "end": end,
                "outline": outline, "position": "middle", "rotation": 0
            })))
        })
        .map(|v| v.as_str().unwrap_or("").to_string())
        .expect("add")
    }
    #[test]
    fn shaped_part_marks_follow_the_shape() {
        let trap = json!({ "pts": [[0, -100], [1000, -100], [1000, 100], [0, 0]] });
        let mut m = Model::new(starter_state("S"));
        let a = add_trap(&mut m, [0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], trap.clone());
        m.change("hole", |tx| tx.add_hole(Some(&json!(a)), Some(&json!({ "face": "plate", "x": 500, "y": -20, "d": 22 })))).expect("hole");
        let b =
            add_trap(&mut m, [0.0, 6000.0, 0.0], [1000.0, 6000.0, 0.0], json!({ "pts": [[0, -100], [1000, -100], [1000, 100], [0, 20]] }));
        let c =
            add_trap(&mut m, [1000.0, 9000.0, 0.0], [0.0, 9000.0, 0.0], json!({ "pts": [[0, -100], [1000, -100], [1000, 0], [0, 100]] }));
        m.change("h2", |tx| tx.add_hole(Some(&json!(c)), Some(&json!({ "face": "plate", "x": 500, "y": -20, "d": 22 })))).expect("hole c");
        // copy the first shaped part (with its hole) and paste at z=3000
        let refs = vec![json!({ "kind": "member", "id": a })];
        let clip = crate::clipboard::copy_clip(&m.state, &refs, true, "t").expect("clip").get("clip").cloned().unwrap_or(Value::Null);
        let read = crate::clipboard::read_clip(&clip).expect("read");
        m.change("paste", |tx| crate::clipboard::paste_into(tx, &read, Some(&json!([0, 3000, 0])))).expect("paste");
        let built = build(&m.state).expect("build");
        let marks = mark_parts(&built, 1.0, true);
        let mark = |id: &str| marks.part_mark(&id).unwrap_or("").to_string();
        assert_eq!(mark(&a), mark(&c), "same shape turned over shares its mark");
        assert_ne!(mark(&b), mark(&a), "another outline in the same box has its own mark");
        let mv: Value = m.state.to_value();
        let a_copy = mv["members"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| (x["start"][1].as_f64().unwrap_or(0.0) - 3000.0).abs() < 1e-6)
            .and_then(|x| x["id"].as_str())
            .unwrap_or("")
            .to_string();
        assert_eq!(mark(&a_copy), mark(&a), "a pasted copy has the same mark");
        assert_eq!(marks.parts.iter().map(|p| p.count).sum::<usize>(), 4);
        // a hole moving with the outline keeps its place on the steel
        let before = {
            let p = built.get(&a).cloned().expect("part");
            let h = p.holes.first().cloned().expect("hole");
            crate::geom::to_world(&p.frame, h.x, h.y, 0.0, p.voff)
        };
        m.change("points", |tx| {
            tx.update_member(Some(&json!(a)), Some(&json!({ "outline": { "pts": [[-200, -100], [1000, -100], [1000, 160], [-200, 0]] } })))
        })
        .expect("reshape");
        let built2 = build(&m.state).expect("build2");
        let p2 = built2.get(&a).cloned().expect("part2");
        assert!((p2.length - 1200.0).abs() < 0.01);
        assert_eq!(p2.profile_name, "PL12x260");
        let h = p2.holes.first().cloned().expect("hole");
        let after = crate::geom::to_world(&p2.frame, h.x, h.y, 0.0, p2.voff);
        assert!(
            (before[0] - after[0]).abs() < 0.01 && (before[1] - after[1]).abs() < 0.01 && (before[2] - after[2]).abs() < 0.01,
            "{before:?} {after:?}"
        );
    }
}
