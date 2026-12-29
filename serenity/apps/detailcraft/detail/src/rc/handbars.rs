//! rc/handbars.js — bars placed by hand in space, one bar or a set spaced along a path (cc-rc, MW.1513). No DOM, millimetres.
//!
//!   `clean_placed(rec, bars)`   -> Ok(rec) | Err(refusal)   (untrusted: a saved model, an IFC pset)
//!   `local_pts(rec, bar, code)` -> the bar's centre line in its own frame, with cranks and hooks
//!   `layout(rec, bar)`          -> frames and info | refusal
//!   `placed_groups(list, bars, settings)` -> groups (elements.js shape, one per record) for the schedule, the view and the IFC writer
//!
//! A record is the JS object (`serde_json::Value`): { id, mark, bar, shape S|L|U|T|K, dims { A, B, C } (out to out, as the schedule names
//! them), pts (K: [[a, b]...] in the frame), frame { o, x, y }, host?, set?, lapPlan?, phase?, ends? [start, end], cranks? [...]
//! (barends), flip?, turned? }. A set = { path: [[x, y, z]... 2 to 64], rule: { kind max | fixed | nAt | clear | at, s, n, g, stations },
//! startOff, endOff, side 1 | -1 }. A set's bars have their origin on the path and their own x, y in the plane square to the path there;
//! the first leg takes the record frame's x, and the frame is carried round each turn with the path. At a corner no bar is closer than
//! half a spacing unless the rule's position falls on the corner (then one bar, on the bisector plane).

use super::barends::{self, Crank, End, LapAt, Refusal, crank_line, hook_ways, table_tail};
use super::barlaps::{
    EndHook, LAP_ARC_DIAMETERS, LapCrank, LapOpts, LapResult, Loc, Shape, across_at, beside_piece, lap_bar, lap_result_json, plane_normal,
    point_at, rc_json, set_share,
};
use super::bars::{Rc, attach_hooks, bend, center_length, closed_tie, cut_length, hook_add, legs, out_dims, radius_at};
use super::laps::lap_marks;
use super::setout::set_out;
use super::v3::{V3, add, cross, dot, len, mul, norm, r3, sub};
use crate::js::{acos, atan2, cos, round, sign, sin, to_number};
use crate::rebar::Bar;
use serde_json::{Map, Value, json};

pub const HAND_SHAPES: [&str; 5] = ["S", "L", "U", "T", "K"];
pub const MAX_POINTS: usize = 64;
pub const MAX_SET_BARS: f64 = 500.0;
pub const MAX_PLACED: usize = 20000;
const RULES: [&str; 5] = ["max", "fixed", "nAt", "clear", "at"];
/// The legs a shape is typed with (the schedule's columns).
pub fn shape_dims(shape: &str) -> &'static [&'static str] {
    match shape {
        "S" => &["A"],
        "L" => &["A", "B"],
        "U" | "T" => &["A", "B", "C"],
        _ => &[],
    }
}
/// The typed sizes each fitting has.
pub fn fit_sizes(kind: &str) -> &'static [&'static str] {
    match kind {
        "threaded" => &["length"],
        "coupler" => &["length", "dia"],
        "headed" => &["side", "thick"],
        _ => &[],
    }
}

/// A refusal: a code (the app words it as `rc.hand.err.<code>`) and its variables.
#[derive(Clone, Debug, PartialEq)]
pub struct Bad {
    pub code: String,
    pub vars: Value,
}
fn bad(code: &str, vars: Value) -> Bad {
    Bad { code: code.to_string(), vars }
}
impl Bad {
    /// `{ ok: false, code, vars }`.
    pub fn to_json(&self) -> Value {
        json!({ "ok": false, "code": self.code, "vars": self.vars })
    }
}
impl From<Refusal> for Bad {
    fn from(r: Refusal) -> Bad {
        let mut m = Map::new();
        for (k, v) in &r.vars {
            m.insert((*k).to_string(), json!(v));
        }
        Bad { code: r.code.to_string(), vars: Value::Object(m) }
    }
}
fn point(p: Option<&Value>, n: usize) -> Option<Vec<f64>> {
    let a = p?.as_array()?;
    if a.len() != n {
        return None;
    }
    let v: Option<Vec<f64>> = a.iter().map(|x| x.as_f64().filter(|x| x.is_finite() && x.abs() <= 1e7)).collect();
    v
}
fn p3(p: Option<&Value>) -> Option<V3> {
    let v = point(p, 3)?;
    Some([v[0], v[1], v[2]])
}
fn num(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, to_number)
}
fn s_of(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("")
}

/// `bendOf(rec, bar)`: the bend radius a record takes (ties by the tie table).
pub fn bend_of(rec: &Value, bar: &Bar) -> f64 {
    bend(bar, if s_of(rec.get("shape")) == "T" { "tie" } else { "main" }).rc
}
/// The centre line as the shape's legs give it, before cranks and hooks.
fn shape_pts(rec: &Value, bar: &Bar) -> Shape {
    let rc = bend_of(rec, bar);
    let h = bar.db / 2.0;
    let d = rec.get("dims");
    let dv = |k: &str| num(d.and_then(|d| d.get(k)));
    let shape = s_of(rec.get("shape"));
    let pts: Vec<V3> = match shape {
        "S" => vec![[0.0, 0.0, 0.0], [dv("A"), 0.0, 0.0]],
        "L" => vec![[0.0, 0.0, 0.0], [dv("A") - h, 0.0, 0.0], [dv("A") - h, dv("B") - h, 0.0]],
        "U" => vec![[0.0, dv("B") - h, 0.0], [0.0, 0.0, 0.0], [dv("A") - 2.0 * h, 0.0, 0.0], [dv("A") - 2.0 * h, dv("C") - h, 0.0]],
        "T" => {
            let w = dv("A") - bar.db;
            let hh = dv("B") - bar.db;
            closed_tie(
                [w / 2.0, hh / 2.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                w,
                hh,
                dv("C") + rc * libm::tan(67.5 * std::f64::consts::PI / 180.0),
                bar.db,
            )
        }
        _ => rec
            .get("pts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|p| [num(p.get(0)), num(p.get(1)), p.get(2).map_or(0.0, |v| if crate::js::truthy(Some(v)) { to_number(v) } else { 0.0 })])
            .collect(),
    };
    if shape == "K"
        && let Some(radii) = rec.get("radii").filter(|r| !r.is_null()).and_then(Value::as_array)
    {
        // MW.1645
        let inner: Vec<f64> =
            (0..pts.len().saturating_sub(2)).map(|i| radii.get(i).filter(|v| !v.is_null()).map_or(rc, to_number)).collect();
        return Shape { pts, rc: Rc::Each(inner), def: rc };
    }
    Shape { pts, rc: Rc::One(rc), def: rc }
}
fn end_of(v: &Value) -> End {
    let kind = barends::END_KINDS.iter().copied().find(|k| Some(*k) == v.get("kind").and_then(Value::as_str)).unwrap_or("plain");
    let o = |k: &str| v.get(k).and_then(Value::as_f64);
    End {
        kind,
        angle: o("angle"),
        tail: o("tail"),
        length: o("length"),
        dia: o("dia"),
        side: o("side"),
        thick: o("thick"),
        allow: o("allow"),
    }
}
fn ends_of(rec: &Value) -> Option<Vec<End>> {
    let a = rec.get("ends").and_then(Value::as_array)?;
    Some(a.iter().map(end_of).collect())
}
fn crank_of(c: &Value) -> Crank {
    Crank {
        at: num(c.get("at")),
        offset: num(c.get("offset")),
        length: num(c.get("length")),
        side: num(c.get("side")),
        steep: c.get("steep") == Some(&Value::Bool(true)),
        lap: match c.get("lap") {
            Some(Value::Bool(true)) => Some(LapAt::At),
            Some(Value::String(s)) if s == "after" => Some(LapAt::After),
            _ => None,
        },
    }
}
fn cranks_of(rec: &Value) -> Option<Vec<Crank>> {
    rec.get("cranks").and_then(Value::as_array).map(|a| a.iter().map(crank_of).collect())
}
fn flag(rec: &Value, k: &str) -> bool {
    crate::js::truthy(rec.get(k))
}
/// `hasEnds(rec)`: MW.1656: does this record need a build that knows hooks, fittings, cranks, Flip and set stations?
pub fn has_ends(rec: &Value) -> bool {
    rec.get("ends").is_some_and(|v| crate::js::truthy(Some(v)))
        || rec.get("cranks").is_some_and(|v| crate::js::truthy(Some(v)))
        || flag(rec, "flip")
        || flag(rec, "turned")
        || rec.pointer("/set/rule/kind").and_then(Value::as_str) == Some("at")
        || flag(rec.get("lapPlan").unwrap_or(&Value::Null), "odd")
        || rec.pointer("/lapPlan/share").is_some_and(|v| !v.is_null())
}
fn turn_over(p: V3) -> V3 {
    [p[0], -p[1] + 0.0, -p[2] + 0.0]
}
/// What `localPts` returns besides the line: the ends as typed, and the refusal when the cranks do not fit.
#[derive(Clone, Debug)]
pub struct Local {
    pub loc: Loc,
    pub ends: Option<Vec<Value>>,
    pub refused: Option<Refusal>,
    /// the shape as typed: nothing was cranked, hooked or turned (the JS then returns no `lapCranks`)
    pub plain: bool,
}
/// `localPts(rec, bar, code)`: the centre line in the bar's own frame, with its cranks and hooks. code picks the hook tail table.
pub fn local_pts(rec: &Value, bar: &Bar, code: &str) -> Local {
    let base = shape_pts(rec, bar);
    let def = base.def;
    let ends = ends_of(rec);
    let cranks = cranks_of(rec);
    let (flip, turned) = (flag(rec, "flip"), flag(rec, "turned"));
    if s_of(rec.get("shape")) == "T" || !(rec.get("ends").is_some_and(|v| crate::js::truthy(Some(v))) || cranks.is_some() || flip || turned)
    {
        return Local {
            loc: Loc {
                pts: base.pts.clone(),
                rc: base.rc.clone(),
                def,
                base: base.clone(),
                core: base,
                hooks: [None, None],
                adds: [0.0, 0.0],
                extra: 0.0,
                lap_cranks: vec![],
            },
            ends: None,
            refused: None,
            plain: true,
        };
    }
    let base_len = center_length(&base.pts, &base.rc);
    let mut cr = cranks.clone();
    if flip && let Some(list) = &cranks {
        // cranks are kept from the bar's start as it is now; the line is built from the shape's own start
        let mut l: Vec<Crank> = list
            .iter()
            .map(|c| Crank { at: base_len - c.at - c.length, side: if c.side.abs() == 1.0 { -c.side } else { c.side }, ..c.clone() })
            .collect();
        l.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        cr = Some(l);
    }
    let made = crank_line(&base.pts, &base.rc, def, cr.as_deref().unwrap_or(&[]));
    let (mut pts, mut rc, extra, marks, refused) = match made {
        Ok(m) => (m.pts, m.rc, m.extra, m.marks, None),
        Err(r) => (base.pts.clone(), base.rc.clone(), 0.0, vec![], Some(r)),
    };
    let mut ways = hook_ways(&pts);
    if flip {
        pts.reverse();
        if let Rc::Each(v) = &mut rc {
            v.reverse();
        }
        ways = [ways[1], ways[0]];
    }
    if turned {
        pts = pts.into_iter().map(turn_over).collect();
        ways = [turn_over(ways[0]), turn_over(ways[1])];
    }
    let hooks: [Option<EndHook>; 2] = [0, 1].map(|i| {
        let e = ends.as_ref().and_then(|l| l.get(i))?;
        if e.kind != "hook" {
            return None;
        }
        let angle = e.angle.unwrap_or(f64::NAN);
        Some(EndHook { angle, tail: e.tail.or_else(|| table_tail(bar, angle, code)).unwrap_or(0.0), u: ways[i] })
    });
    let adds: [f64; 2] = [0, 1].map(|i| {
        hook_add(def, hooks[i].as_ref()) + ends.as_ref().and_then(|l| l.get(i)).and_then(|e| e.allow).filter(|a| *a != 0.0).unwrap_or(0.0)
    });
    // a crank at a lap, in the bar's order as it is now: where it stands and what it moves what follows by
    let mut lap_cranks: Vec<LapCrank> = Vec::new();
    for m in marks.iter().filter(|m| m.crank.lap.is_some()) {
        let k = &cr.as_ref().map(|l| l[m.n].clone()).unwrap_or_else(|| m.crank.clone());
        let c: Option<Crank> = if flip {
            cranks.as_ref().and_then(|l| l.iter().find(|q| (q.at - (base_len - k.at - k.length)).abs() < 0.01).cloned())
        } else {
            Some(m.crank.clone())
        };
        let Some(c) = c else { continue };
        let by = if flip { [-m.shift[0], -m.shift[1], -m.shift[2]] } else { m.shift };
        lap_cranks.push(LapCrank {
            s0: c.at,
            s1: c.at + c.length,
            after: c.lap == Some(LapAt::After),
            by: if turned { turn_over(by) } else { by },
        });
    }
    let (out_pts, out_rc) = attach_hooks(&pts, &rc, def, hooks);
    let core = Shape { pts, rc, def };
    let ends_json = rec.get("ends").and_then(Value::as_array).cloned();
    Local { loc: Loc { pts: out_pts, rc: out_rc, def, base, core, hooks, adds, extra, lap_cranks }, ends: ends_json, refused, plain: false }
}
fn is_hooked(e: &Value) -> bool {
    e.get("kind").and_then(Value::as_str) == Some("hook")
}
/// `endsUsed(rec, bar, code)`: MW.1656: what an end is in words of numbers: the tail used (null when the table has none and none is
/// typed).
pub fn ends_used(rec: &Value, bar: &Bar, code: &str) -> Option<Vec<Value>> {
    let list = rec.get("ends").filter(|e| crate::js::truthy(Some(e))).and_then(Value::as_array)?;
    Some(
        list.iter()
            .map(|e| {
                if !is_hooked(e) {
                    return e.clone();
                }
                let typed = e.get("tail").is_some();
                let tail = match e.get("tail").filter(|t| !t.is_null()) {
                    Some(t) => t.clone(),
                    None => table_tail(bar, num(e.get("angle")), code).map_or(Value::Null, |t| json!(t)),
                };
                let mut o = e.as_object().cloned().unwrap_or_default();
                o.insert("tail".into(), tail);
                o.insert("typed".into(), json!(typed));
                Value::Object(o)
            })
            .collect(),
    )
}
/// `isCurved(rec)`: MW.1645: does this record need a build that knows curved and non-planar bars?
pub fn is_curved(rec: &Value) -> bool {
    rec.get("radii").is_some_and(|v| crate::js::truthy(Some(v)))
        || (s_of(rec.get("shape")) == "K"
            && rec.get("pts").and_then(Value::as_array).is_some_and(|a| a.iter().any(|p| p.as_array().is_some_and(|q| q.len() == 3))))
}
/// What tells two pieces with the same legs apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub radii: Option<Vec<f64>>,
    pub space: bool,
    pub key: String,
}
/// `formOf(pts, rc, def)`: MW.1645: what tells two pieces with the same legs apart: corner radii off the size table's bend and, out of
/// one plane, the bend angles and the turn from each bend's plane to the next (signed, so a mirrored bar is another bar).
pub fn form_of(pts: &[V3], rc: &Rc, def: f64) -> Option<Form> {
    let radii: Option<Vec<f64>> = match rc {
        Rc::Each(v) if v.iter().any(|r| (r - def).abs() > 0.5) => Some(v.iter().map(|r| round(*r)).collect()),
        _ => None,
    };
    let space = plane_normal(pts).is_none();
    if radii.is_none() && !space {
        return None;
    }
    let mut turns: Vec<String> = Vec::new();
    if space {
        let d: Vec<V3> = (1..pts.len()).map(|i| norm(sub(pts[i], pts[i - 1]))).collect();
        let deg = |v: f64| round(v * 180.0 / std::f64::consts::PI) + 0.0;
        let mut prev: Option<V3> = None;
        for i in 1..d.len() {
            let n = cross(d[i - 1], d[i]);
            if len(n) < 1e-6 {
                continue;
            }
            turns.push(crate::js::num_to_string(deg(atan2(len(n), dot(d[i - 1], d[i])))));
            if let Some(p) = prev {
                turns.push(crate::js::num_to_string(deg(atan2(dot(cross(p, norm(n)), d[i - 1]), dot(p, norm(n))))));
            }
            prev = Some(norm(n));
        }
    }
    let key = format!(
        "{}{}",
        radii
            .as_ref()
            .map_or(String::new(), |r| format!("R{}", r.iter().map(|x| crate::js::num_to_string(*x)).collect::<Vec<_>>().join(","))),
        if space { format!(" T{}", turns.join(",")) } else { String::new() }
    );
    Some(Form { radii, space, key })
}
/// A leg too short for the bends at its ends: its number (from 1), else 0.
fn short_leg(pts: &[V3], rc: &Rc) -> usize {
    let l = legs(pts);
    let mut tl: Vec<f64> = Vec::new();
    for i in 0..pts.len() {
        if i == 0 || i == pts.len() - 1 {
            tl.push(0.0);
            continue;
        }
        let th = acos(dot(norm(sub(pts[i], pts[i - 1])), norm(sub(pts[i + 1], pts[i]))).clamp(-1.0, 1.0));
        if th > std::f64::consts::PI - 1e-3 {
            return i + 1;
        }
        tl.push(if th < 1e-6 { 0.0 } else { radius_at(rc, i) * libm::tan(th / 2.0) });
    }
    for i in 0..l.len() {
        if l[i] < tl[i] + tl[i + 1] - 0.1 || l[i] < 0.5 {
            return i + 1;
        }
    }
    0
}
/// A frame made square: x of length 1, y square to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
}
fn r9(v: f64) -> f64 {
    round(v * 1e9) / 1e9 + 0.0
}
/// `cleanFrame(f)`: None when x and y cannot be made square.
pub fn clean_frame(f: &Value) -> Option<Frame> {
    let o = p3(f.get("o"))?;
    let x0 = p3(f.get("x"))?;
    let y0 = p3(f.get("y"))?;
    if len(x0) < 1e-6 {
        return None;
    }
    let x = norm(x0);
    let y1 = sub(y0, mul(x, dot(y0, x)));
    if len(y1) < 1e-6 {
        return None;
    }
    let y = norm(y1);
    Some(Frame { o: o.map(r3), x: x.map(r9), y: y.map(r9) })
}
fn clean_set(s: &Value) -> Result<Value, Bad> {
    let Some(path_in) = s.get("path").and_then(Value::as_array).filter(|_| s.is_object()) else { return Err(bad("path", json!({}))) };
    if path_in.len() > MAX_POINTS {
        return Err(bad("points", json!({ "max": MAX_POINTS })));
    }
    let mut path: Vec<V3> = Vec::new();
    for p in path_in {
        let Some(q) = p3(Some(p)) else { return Err(bad("path", json!({}))) };
        if path.last().is_none_or(|l| len(sub(q, *l)) > 0.5) {
            path.push(q.map(r3));
        }
    }
    if path.len() < 2 {
        return Err(bad("path", json!({})));
    }
    for i in 2..path.len() {
        if dot(norm(sub(path[i - 1], path[i - 2])), norm(sub(path[i], path[i - 1]))) < -0.999 {
            return Err(bad("path-back", json!({ "n": i })));
        }
    }
    let empty = json!({});
    let r = s.get("rule").filter(|r| crate::js::truthy(Some(r))).unwrap_or(&empty);
    let Some(kind) = r.get("kind").and_then(Value::as_str).and_then(|k| RULES.iter().copied().find(|x| *x == k)) else {
        return Err(bad("rule", json!({})));
    };
    let mut rule = Map::new();
    rule.insert("kind".into(), json!(kind));
    if kind == "max" || kind == "nAt" {
        let v = num(r.get("s"));
        if !(v >= 5.0 && v <= 10000.0) {
            return Err(bad("spacing", json!({})));
        }
        rule.insert("s".into(), json!(v));
    }
    if kind == "fixed" || kind == "nAt" {
        let n = round(num(r.get("n")));
        if !(n >= 1.0 && n <= MAX_SET_BARS) {
            return Err(bad("count", json!({ "max": MAX_SET_BARS })));
        }
        rule.insert("n".into(), json!(n));
    }
    if kind == "clear" {
        let g = num(r.get("g"));
        if !(g >= 0.0 && g <= 500.0) {
            return Err(bad("gap", json!({})));
        }
        rule.insert("g".into(), json!(g));
    }
    if kind == "at" {
        let st: Vec<f64> = r.get("stations").and_then(Value::as_array).map(|a| a.iter().map(to_number).collect()).unwrap_or_default();
        if st.is_empty()
            || st.len() as f64 > MAX_SET_BARS
            || st.iter().enumerate().any(|(i, v)| !(*v >= 0.0 && *v <= 1e7) || (i > 0 && *v < st[i - 1]))
        {
            return Err(bad("rule", json!({})));
        }
        rule.insert("stations".into(), json!(st));
    }
    let off = |v: Option<&Value>| {
        let n = num(v);
        if n.is_finite() && n >= 0.0 && n <= 1e6 { n } else { 0.0 }
    };
    Ok(
        json!({ "path": path, "rule": Value::Object(rule), "startOff": off(s.get("startOff")), "endOff": off(s.get("endOff")), "side": if num(s.get("side")) == -1.0 { -1 } else { 1 } }),
    )
}
fn tx(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => crate::js::to_js_string(v),
    };
    let cleaned: String = s
        .chars()
        .filter(|c| {
            let u = *c as u32;
            !(u < 0x20 || u == 0x7f || (0x202a..=0x202e).contains(&u) || (0x2066..=0x2069).contains(&u))
        })
        .collect();
    crate::js::slice16(crate::js::trim(&cleaned), n)
}
/// `cleanPlaced(r, bars)`: untrusted record -> the clean record, or the refusal. `bar_of` finds a bar by its name.
pub fn clean_placed(r: &Value, bar_of: &dyn Fn(&str) -> Option<Bar>) -> Result<Value, Bad> {
    if !r.is_object() {
        return Err(bad("record", json!({})));
    }
    let Some(bar) = bar_of(&match r.get("bar") {
        None => "undefined".to_string(),
        Some(v) => crate::js::to_js_string(v),
    }) else {
        return Err(bad(
            "size",
            json!({ "bar": crate::js::slice16(&match r.get("bar") { None | Some(Value::Null) => String::new(), Some(v) => crate::js::to_js_string(v) }, 10) }),
        ));
    };
    let shape = s_of(r.get("shape"));
    if !HAND_SHAPES.contains(&shape) {
        return Err(bad("shape", json!({})));
    }
    let mut out = Map::new();
    out.insert("mark".into(), json!(tx(r.get("mark"), 20)));
    out.insert("bar".into(), json!(bar.name));
    out.insert("shape".into(), json!(shape));
    let mut dims = Map::new();
    for k in shape_dims(shape) {
        let v = num(r.get("dims").and_then(|d| d.get(*k)));
        if !v.is_finite() || v <= 0.0 || v > 60000.0 {
            return Err(bad("dim", json!({ "dim": k })));
        }
        dims.insert((*k).to_string(), json!(r3(v)));
    }
    out.insert("dims".into(), Value::Object(dims));
    if shape == "K" {
        let Some(list) = r.get("pts").and_then(Value::as_array).filter(|a| a.len() >= 2) else { return Err(bad("few", json!({}))) };
        if list.len() > MAX_POINTS {
            return Err(bad("points", json!({ "max": MAX_POINTS })));
        }
        let mut pts: Vec<V3> = Vec::new();
        let mut radii: Vec<Option<f64>> = Vec::new();
        for i in 0..list.len() {
            let q0 = point(Some(&list[i]), 2).or_else(|| point(Some(&list[i]), 3));
            let Some(q0) = q0 else { return Err(bad("record", json!({}))) };
            let q = [q0[0], q0[1], q0.get(2).copied().unwrap_or(0.0)];
            // MW.1645: radii[j] belongs to the inner point j + 1
            let v = if i > 0 && i < list.len() - 1 { r.get("radii").and_then(|x| x.get(i - 1)) } else { None };
            let mut rad: Option<f64> = None;
            if let Some(v) = v.filter(|v| !v.is_null() && **v != json!("") && **v != json!(0)) {
                let x = to_number(v);
                if !(x >= bar.db / 2.0 && x <= 1e6) {
                    return Err(bad("radius", json!({ "n": i + 1, "min": (bar.db / 2.0).ceil() })));
                }
                rad = Some(x);
            }
            if pts.last().is_none_or(|l| crate::js::hypot3(q[0] - l[0], q[1] - l[1], q[2] - l[2]) > 0.5) {
                pts.push(q.map(r3));
                radii.push(rad.map(r3));
            } else if rad.is_some()
                && let Some(l) = radii.last_mut()
            {
                *l = rad.map(r3);
            }
        }
        if pts.len() < 2 {
            return Err(bad("few", json!({})));
        }
        let flat = pts.iter().all(|p| p[2].abs() <= 1e-6);
        out.insert("pts".into(), if flat { json!(pts.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>()) } else { json!(pts) });
        let inner: Vec<Option<f64>> = radii.get(1..radii.len().saturating_sub(1)).map(<[_]>::to_vec).unwrap_or_default();
        if inner.iter().any(Option::is_some) {
            out.insert("radii".into(), json!(inner));
        }
        for i in 1..pts.len() - 1 {
            let th = acos(dot(norm(sub(pts[i], pts[i - 1])), norm(sub(pts[i + 1], pts[i]))).clamp(-1.0, 1.0));
            if th > std::f64::consts::PI - 0.01 {
                return Err(bad("half", json!({ "n": i + 1 })));
            }
        }
    }
    // MW.1656: ends, cranks and the two flags
    let ce = barends::clean_ends(r.get("ends").unwrap_or(&Value::Null))?;
    if let Some([a, b]) = ce {
        if shape == "T" {
            return Err(bad("end-tie", json!({})));
        }
        let ej = |e: &End| {
            let mut m = Map::new();
            m.insert("kind".into(), json!(e.kind));
            for (k, v) in [
                ("angle", e.angle),
                ("tail", e.tail),
                ("length", e.length),
                ("dia", e.dia),
                ("side", e.side),
                ("thick", e.thick),
                ("allow", e.allow),
            ] {
                if let Some(v) = v {
                    m.insert(k.into(), json!(v));
                }
            }
            Value::Object(m)
        };
        out.insert("ends".into(), json!([ej(&a), ej(&b)]));
    }
    let cc = barends::clean_cranks(r.get("cranks").unwrap_or(&Value::Null))?;
    if let Some(list) = cc {
        if shape == "T" {
            return Err(bad("end-tie", json!({})));
        }
        out.insert("cranks".into(), Value::Array(list.iter().map(crank_json).collect()));
    }
    if r.get("flip") == Some(&Value::Bool(true)) && shape != "T" {
        out.insert("flip".into(), json!(true));
    }
    if r.get("turned") == Some(&Value::Bool(true)) && shape != "T" {
        out.insert("turned".into(), json!(true));
    }
    let outv = Value::Object(out.clone());
    let rcb = bend_of(&outv, &bar);
    let h = bar.db / 2.0;
    let dm = |k: &str| outv["dims"].get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    // the least out-to-out leg that still holds the bend (said with the refusal)
    let least = if shape == "L" || shape == "U" { (rcb + h).ceil() } else { 0.0 };
    if shape == "L" && (dm("A") < least || dm("B") < least) {
        return Err(bad("leg", json!({ "dim": if dm("A") < least { "A" } else { "B" }, "min": least })));
    }
    if shape == "U" {
        let mid = (2.0 * rcb + 2.0 * h).ceil();
        if dm("A") < mid {
            return Err(bad("leg", json!({ "dim": "A", "min": mid })));
        }
        for k in ["B", "C"] {
            if dm(k) < least {
                return Err(bad("leg", json!({ "dim": k, "min": least })));
            }
        }
    }
    if shape == "T" {
        let m = (2.0 * rcb + 2.0 * h).ceil();
        for k in ["A", "B"] {
            if dm(k) < m {
                return Err(bad("leg", json!({ "dim": k, "min": m })));
            }
        }
    } else {
        let loc = shape_pts(&outv, &bar);
        let s = short_leg(&loc.pts, &loc.rc);
        if s != 0 {
            return Err(bad("bend", json!({ "n": s })));
        }
    }
    if outv.get("cranks").is_some() {
        let loc = local_pts(&outv, &bar, "aci");
        if let Some(rf) = loc.refused {
            return Err(rf.into());
        }
    }
    let Some(frame) = clean_frame(r.get("frame").unwrap_or(&Value::Null)) else { return Err(bad("frame", json!({}))) };
    out.insert("frame".into(), json!({ "o": frame.o, "x": frame.x, "y": frame.y }));
    if let Some(host) = r.get("host").and_then(Value::as_str).filter(|h| is_host_id(h)) {
        out.insert("host".into(), json!(host));
    }
    if let Some(c) = r.get("cover").and_then(Value::as_f64).filter(|c| *c >= 0.0 && *c <= 500.0) {
        out.insert("cover".into(), json!(c)); // MW.1514: the cover typed when it was placed on a face
    }
    if let Some(s) = r.get("set").filter(|s| !s.is_null()) {
        out.insert("set".into(), clean_set(s)?);
    }
    if let Some(lp) = r.get("lapPlan").filter(|l| l.is_object() || l.is_array()) {
        let j = crate::js::stringify(lp);
        if j.encode_utf16().count() <= 40000 {
            out.insert("lapPlan".into(), lp.clone());
        }
    }
    let outv = Value::Object(out);
    if outv.get("set").is_some() {
        layout(&outv, &bar)?;
    }
    Ok(outv)
}
fn is_host_id(h: &str) -> bool {
    let mut c = h.chars();
    c.next().is_some_and(|x| x.is_ascii_lowercase()) && c.clone().count() >= 1 && c.all(|x| x.is_ascii_digit())
}
fn crank_json(c: &Crank) -> Value {
    let mut m = Map::new();
    m.insert("at".into(), json!(c.at));
    m.insert("offset".into(), json!(c.offset));
    m.insert("length".into(), json!(c.length));
    m.insert("side".into(), json!(c.side));
    if c.steep {
        m.insert("steep".into(), json!(true));
    }
    match c.lap {
        Some(LapAt::At) => m.insert("lap".into(), json!(true)),
        Some(LapAt::After) => m.insert("lap".into(), json!("after")),
        None => None,
    };
    Value::Object(m)
}
/// v turned by the smallest turn that takes direction a onto direction b (share = how much of that turn).
fn turn(v: V3, a: V3, b: V3, share: f64) -> V3 {
    let k = cross(a, b);
    let s = len(k);
    if s < 1e-9 {
        return v;
    }
    let u = mul(k, 1.0 / s);
    let th = atan2(s, dot(a, b)) * share;
    let (c, sn) = (cos(th), sin(th));
    add(add(mul(v, c), mul(cross(u, v), sn)), mul(u, dot(u, v) * (1.0 - c)))
}
/// Where one bar stands.
#[derive(Clone, Debug)]
pub struct FrameAt {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
    pub at: f64,
    pub corner: bool,
}
/// What `layout` says about a set.
#[derive(Clone, Debug)]
pub struct LayoutInfo {
    pub n: usize,
    pub spacing: f64,
    pub max: f64,
    pub min: f64,
    pub path: f64,
    pub rest: [f64; 2],
    pub corners: Vec<(f64, i64)>,
}
impl LayoutInfo {
    pub fn to_json(&self) -> Value {
        json!({ "n": self.n, "spacing": self.spacing, "max": self.max, "min": self.min, "path": self.path, "rest": self.rest,
            "corners": self.corners.iter().map(|(at, bar)| json!({ "at": at, "bar": bar })).collect::<Vec<_>>() })
    }
}
/// What `layout` returns.
#[derive(Clone, Debug)]
pub struct Layout {
    pub frames: Vec<FrameAt>,
    pub info: LayoutInfo,
}
/// `layout(rec, bar)`: where each bar stands: one frame for a single bar, a frame for every position of a set.
pub fn layout(rec: &Value, bar: &Bar) -> Result<Layout, Bad> {
    let f = rec.get("frame").unwrap_or(&Value::Null);
    let (fo, fx, fy) = (p3_or_nan(f.get("o")), p3_or_nan(f.get("x")), p3_or_nan(f.get("y")));
    let Some(set) = rec.get("set").filter(|s| !s.is_null()) else {
        let z = norm(cross(fx, fy));
        return Ok(Layout {
            frames: vec![FrameAt { o: fo, x: fx, y: fy, z, at: 0.0, corner: false }],
            info: LayoutInfo { n: 1, spacing: 0.0, max: 0.0, min: 0.0, path: 0.0, rest: [0.0, 0.0], corners: vec![] },
        });
    };
    let path: Vec<V3> = set.get("path").and_then(Value::as_array).into_iter().flatten().map(|p| p3_or_nan(Some(p))).collect();
    let rule = set.get("rule").unwrap_or(&Value::Null);
    let (start_off, end_off, side) = (num(set.get("startOff")), num(set.get("endOff")), num(set.get("side")));
    let mut dirs: Vec<V3> = Vec::new();
    let mut cum: Vec<f64> = vec![0.0];
    for i in 1..path.len() {
        let d = sub(path[i], path[i - 1]);
        dirs.push(norm(d));
        cum.push(cum[i - 1] + len(d));
    }
    let total = cum[cum.len() - 1];
    let length = total - start_off - end_off;
    if length < 0.0 {
        return Err(bad("offsets", json!({ "length": round(total) })));
    }
    // the frame's x and y carried along the legs
    let square = |v: V3, t: V3| sub(v, mul(t, dot(v, t)));
    let mut x0 = square(fx, dirs[0]);
    if len(x0) < 1e-3 {
        x0 = square(fy, dirs[0]);
    }
    if len(x0) < 1e-3 {
        x0 = square(if dirs[0][2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, dirs[0]);
    }
    let mut xs: Vec<V3> = vec![mul(norm(x0), side)];
    for i in 1..dirs.len() {
        xs.push(turn(xs[i - 1], dirs[i - 1], dirs[i], 1.0));
    }
    // corners: (leg number, station)
    let corners: Vec<(usize, f64)> =
        (1..dirs.len()).filter(|i| dot(dirs[i - 1], dirs[*i]) < cos(std::f64::consts::PI / 180.0)).map(|i| (i, cum[i])).collect();
    let at = |s: f64| -> (usize, V3) {
        let mut i = 0;
        while i + 1 < dirs.len() && s > cum[i + 1] + 1e-9 {
            i += 1;
        }
        (i, add(path[i], mul(dirs[i], s - cum[i])))
    };
    let stations = |spacing: f64, pos: &[f64]| -> Vec<(f64, Option<usize>)> {
        let half = spacing / 2.0;
        pos.iter()
            .map(|p| {
                let mut s = start_off + p;
                let mut corner: Option<usize> = None;
                for (k, (ci, cat)) in corners.iter().enumerate() {
                    let d = s - cat;
                    if d.abs() < 0.5 {
                        s = *cat;
                        corner = Some(k);
                        break;
                    }
                    if d.abs() < half - 1e-6 {
                        // moved out to half a spacing on its own leg (no farther than the middle of a short leg)
                        let leg = if d < 0.0 { cum[*ci] - cum[*ci - 1] } else { cum[*ci + 1] - cum[*ci] };
                        s = cat + sign(d) * crate::js::max(d.abs(), crate::js::min(half, leg / 2.0));
                        break;
                    }
                }
                (s, corner)
            })
            .collect()
    };
    let gaps = |st: &[(f64, Option<usize>)]| -> Vec<f64> { (1..st.len()).map(|i| len(sub(at(st[i].0).1, at(st[i - 1].0).1))).collect() };
    let kind = s_of(rule.get("kind"));
    let (st, spacing): (Vec<(f64, Option<usize>)>, f64);
    if kind == "at" {
        let ss: Vec<(f64, Option<usize>)> = rule
            .get("stations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|v| {
                let s = crate::js::min(total, to_number(v));
                let corner = corners.iter().position(|(_, cat)| (s - cat).abs() < 0.5);
                (corner.map_or(s, |k| corners[k].1), corner)
            })
            .collect();
        spacing = if ss.len() > 1 { crate::js::min_of(gaps(&ss)) } else { 0.0 };
        st = ss;
    } else if kind == "max" {
        let rs = num(rule.get("s"));
        let mut n = crate::js::max(2.0, (length / rs - 1e-9).ceil() + 1.0);
        let mut k = 0;
        let (mut cur, mut sp);
        loop {
            if n > MAX_SET_BARS {
                return Err(bad("count", json!({ "max": MAX_SET_BARS })));
            }
            let out = set_out(Some(&json!({ "k": "fixed", "n": n })), length, f64::NAN, 0.0, 1.0);
            let pos: Vec<f64> = out["pos"].as_array().into_iter().flatten().map(to_number).collect();
            sp = num(out.get("spacing"));
            cur = stations(sp, &pos);
            if k >= 50 || crate::js::max_of(gaps(&cur)) <= rs + 1e-6 {
                break;
            }
            n += 1.0;
            k += 1;
        }
        st = cur;
        spacing = sp;
    } else {
        let rule_json =
            if kind == "clear" { json!({ "k": "clear", "g": rule.get("g") }) } else { json!({ "k": kind, "n": rule.get("n") }) };
        let out = set_out(Some(&rule_json), length, num(rule.get("s")), bar.db, 1.0);
        if out["ok"] != json!(true) {
            return Err(Bad { code: s_of(out.get("code")).to_string(), vars: out.get("vars").cloned().unwrap_or(json!({})) });
        }
        if num(out.get("n")) > MAX_SET_BARS {
            return Err(bad("count", json!({ "max": MAX_SET_BARS })));
        }
        let pos: Vec<f64> = out["pos"].as_array().into_iter().flatten().map(to_number).collect();
        spacing = num(out.get("spacing"));
        st = stations(spacing, &pos);
    }
    let frames: Vec<FrameAt> = st
        .iter()
        .map(|(s, corner)| {
            let (i, p) = at(*s);
            let (mut t, mut x) = (dirs[i], xs[i]);
            if let Some(k) = corner {
                let ci = corners[*k].0;
                let (a, b) = (dirs[ci - 1], dirs[ci]);
                t = norm(add(a, b));
                x = turn(xs[ci - 1], a, b, 0.5);
            }
            FrameAt { o: p, x, y: norm(cross(t, x)), z: t, at: *s, corner: corner.is_some() }
        })
        .collect();
    let g = gaps(&st);
    let info = LayoutInfo {
        n: frames.len(),
        spacing,
        max: if g.is_empty() { 0.0 } else { crate::js::max_of(g.iter().copied()) },
        min: if g.is_empty() { 0.0 } else { crate::js::min_of(g.iter().copied()) },
        path: total,
        rest: [st.first().map_or(f64::NAN, |q| q.0), st.last().map_or(f64::NAN, |q| total - q.0)],
        corners: corners
            .iter()
            .enumerate()
            .map(|(k, (_, cat))| (*cat, st.iter().position(|q| q.1 == Some(k)).map_or(-1, |p| p as i64)))
            .collect(),
    };
    Ok(Layout { frames, info })
}
fn p3_or_nan(v: Option<&Value>) -> V3 {
    let g = |i: usize| v.and_then(|a| a.get(i)).map_or(f64::NAN, to_number);
    [g(0), g(1), g(2)]
}
/// `toWorld(f, p)`: a point of the bar's own frame in the world.
pub fn to_world(f: &FrameAt, p: V3) -> V3 {
    let pz = if p[2] == 0.0 || p[2].is_nan() { 0.0 } else { p[2] };
    add(add(add(f.o, mul(f.x, p[0])), mul(f.y, p[1])), mul(f.z, pz))
}

/// The group's extra fields: its ends and cranks (they keep unlike bars in rows of their own), the line to sketch, and its fittings with
/// the place and direction each takes in the bar's frame. `sides` = which of the bar's ends this piece carries. `core` = the centre line
/// without its hooks, `pts`/`rc` = with them.
#[allow(clippy::too_many_arguments)]
fn with_extras(
    form: Option<&Form>,
    ends: &[Value],
    core: &[V3],
    pts: &[V3],
    rc: &Rc,
    sides: &[usize],
    cranks: Option<&Vec<Value>>,
) -> Map<String, Value> {
    let plain = json!({ "kind": "plain" });
    let mine: Vec<Value> =
        (0..2).map(|i| if sides.contains(&i) { ends.get(i).cloned().unwrap_or(Value::Null) } else { plain.clone() }).collect();
    let kind_of = |e: &Value| s_of(e.get("kind")).to_string();
    let word = |e: &Value| -> String {
        if kind_of(e) == "plain" {
            return String::new();
        }
        let part = |v: Option<&Value>| match v {
            None | Some(Value::Null) => String::new(),
            Some(v) => crate::js::to_js_string(v),
        };
        let mut parts = vec![part(e.get("kind")), part(e.get("angle")), part(e.get("tail"))];
        for k in fit_sizes(&kind_of(e)) {
            parts.push(match e.get(*k) {
                None | Some(Value::Null) => "-".to_string(),
                Some(v) => crate::js::to_js_string(v),
            });
        }
        parts.push(part(e.get("allow")));
        parts.join(" ")
    };
    let cr = cranks.filter(|c| !c.is_empty());
    let mut out = Map::new();
    if cr.is_none() && mine.iter().all(|e| kind_of(e) == "plain") {
        return out;
    }
    let mut key = format!("{} E{}", form.map_or("", |f| f.key.as_str()), mine.iter().map(word).collect::<Vec<_>>().join(";"));
    if let Some(cr) = cr {
        let r = |v: Option<&Value>| crate::js::num_to_string(round(num(v)));
        key += &format!(
            " C{}",
            cr.iter()
                .map(|c| [
                    r(c.get("offset")),
                    r(c.get("length")),
                    r(c.get("at")),
                    c.get("side").map_or(String::new(), crate::js::to_js_string)
                ]
                .join("/"))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    let n = core.len();
    let unit = |a: V3, b: V3| -> V3 {
        let d = sub(a, b);
        let l = crate::js::hypot3(d[0], d[1], d[2]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        d.map(|v| v / l)
    };
    let fits: Vec<Value> = mine
        .iter()
        .enumerate()
        .filter(|(_, e)| !fit_sizes(&kind_of(e)).is_empty())
        .map(|(i, e)| {
            let mut o = e.as_object().cloned().unwrap_or_default();
            o.insert("end".into(), json!(i));
            o.insert("p".into(), json!(if i == 1 { core[n - 1] } else { core[0] }));
            o.insert("d".into(), json!(if i == 1 { unit(core[n - 1], core[n - 2]) } else { unit(core[0], core[1]) }));
            Value::Object(o)
        })
        .collect();
    out.insert("form".into(), json!(key));
    out.insert("ends".into(), Value::Array(mine));
    if let Some(cr) = cr {
        out.insert("cranks".into(), Value::Array(cr.clone()));
    }
    out.insert("draw".into(), json!({ "pts": pts, "rc": rc_json(rc) }));
    if !fits.is_empty() {
        out.insert("fits".into(), Value::Array(fits));
    }
    out
}
/// `endsOf(rec, bar, code)`: MW.1656: the ends of a record as the schedule, the view and the IFC writer use them; None = nothing to add.
fn ends_for(rec: &Value, bar: &Bar, code: &str) -> Option<Vec<Value>> {
    let e = ends_used(rec, bar, code);
    if e.is_some() || rec.get("cranks").is_some_and(|v| crate::js::truthy(Some(v))) {
        Some(e.unwrap_or_else(|| vec![json!({ "kind": "plain" }), json!({ "kind": "plain" })]))
    } else {
        None
    }
}
/// `{ radii?, space?, form }` of a group.
fn form_fields(g: &mut Map<String, Value>, f: &Form) {
    if let Some(r) = &f.radii {
        g.insert("radii".into(), json!(r));
    }
    if f.space {
        g.insert("space".into(), json!(true));
    }
    g.insert("form".into(), json!(f.key));
}
fn spacing_of(l: &Layout) -> f64 {
    if l.info.n > 1 { l.info.min } else { 0.0 }
}
/// The settings a record's lap is worked with, and its record.
fn lap_opts<'a>(rec: &'a Value, settings: &'a Value, index: usize, n: usize, spacing: f64, share: Option<f64>) -> LapOpts<'a> {
    LapOpts {
        settings,
        index,
        n,
        spacing,
        share,
        rec_cover: rec.get("cover").and_then(Value::as_f64),
        lap_plan: rec.get("lapPlan").unwrap_or(&Value::Null),
        shape: s_of(rec.get("shape")),
    }
}
/// The laps of every bar of a placed record, as `lapBar` makes them for each (the first bar's is what a lapped bar's sheet is drawn from):
/// `oneLap(rec, bar, loc, L, settings).bars`. None when the record cannot be laid out or its bar is not in the table.
pub fn placed_laps(rec: &Value, bar_of: &dyn Fn(&str) -> Option<Bar>, settings: &Value) -> Option<Vec<LapResult>> {
    let bar = bar_of(s_of(rec.get("bar")))?;
    let lay = layout(rec, &bar).ok()?;
    let code = settings.get("code").and_then(Value::as_str).filter(|c| !c.is_empty()).unwrap_or("aci");
    let local = local_pts(rec, &bar, code);
    Some(one_lap(rec, &bar, &local.loc, &lay, settings).bars)
}
/// What `oneLap` makes: every bar's laps, the lap length and the issues said once.
struct OneLap {
    bars: Vec<LapResult>,
    l: f64,
    issues: Vec<Value>,
}
fn one_lap(rec: &Value, bar: &Bar, loc: &Loc, lay: &Layout, settings: &Value) -> OneLap {
    let n = lay.frames.len();
    let run = |share: Option<f64>| -> Vec<LapResult> {
        (0..n).map(|i| lap_bar(bar, loc, &lap_opts(rec, settings, i, n, spacing_of(lay), share))).collect()
    };
    let mut res = run(None);
    if res.first().is_some_and(|r| r.plan.mode == "at") && res.len() > 1 {
        // places typed by hand: the lap length follows the share actually lapped at one section (EN 1992-1-1 8.7.3)
        let lists: Vec<Vec<f64>> = res.iter().map(|r| r.laps.iter().map(|l| l.at).collect()).collect();
        let share = set_share(&lists, res[0].l);
        if (share - res[0].share).abs() > 0.5 {
            res = run(Some(share));
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut issues: Vec<Value> = Vec::new();
    for q in res.iter().flat_map(|r| r.issues.iter()) {
        let k = crate::js::stringify(q);
        if !seen.contains(&k) {
            seen.push(k);
            issues.push(q.clone());
        }
    }
    let l = res.first().map_or(f64::NAN, |r| r.l);
    OneLap { bars: res, l, issues }
}
fn one_lap_json(o: &OneLap) -> Value {
    json!({ "bars": o.bars.iter().map(lap_result_json).collect::<Vec<_>>(), "L": o.l, "issues": o.issues })
}
fn letter(i: usize) -> String {
    if i < 26 { ((b'a' + i as u8) as char).to_string() } else { format!("{}{}", letter(i / 26 - 1), letter(i % 26)) }
}
fn dims_key(d: &Value) -> Vec<String> {
    d.as_object().into_iter().flat_map(|m| m.values()).map(|v| crate::js::num_to_string(round(num(Some(v))))).collect()
}
/// The pieces of a lapped record: identical ones together, lettered in the order of their place along the bar. None = nothing is cut.
fn lapped_groups(rec: &Value, bar: &Bar, local: &Local, lay: &Layout, base: &Map<String, Value>, settings: &Value) -> Option<Vec<Value>> {
    let loc = &local.loc;
    let info = one_lap(rec, bar, loc, lay, settings);
    if !info.bars.iter().any(|r| r.pieces.len() > 1) {
        return None;
    }
    let code = settings.get("code").and_then(Value::as_str).unwrap_or("aci");
    let ends = ends_for(rec, bar, code);
    let all_cranks: Option<Vec<Value>> = rec.get("cranks").and_then(Value::as_array).cloned();
    let lap_arc = settings.get("lapArc").filter(|v| !v.is_null()).map_or(LAP_ARC_DIAMETERS, to_number);
    let info_json = one_lap_json(&info);
    // insertion-ordered groups
    let mut keys: Vec<String> = Vec::new();
    let mut groups: Vec<Map<String, Value>> = Vec::new();
    for (bi, r) in info.bars.iter().enumerate() {
        let f = &lay.frames[bi];
        let (draw, side) = (r.plan.draw.as_str(), r.plan.side.as_str());
        for (j, pc) in r.pieces.iter().enumerate() {
            let dims = out_dims(&pc.shape, &pc.pts, bar, loc.def);
            let form = form_of(&pc.pts, &pc.rc, loc.def);
            let (mpts, mrc): (Vec<V3>, Rc) = if draw == "side" && j % 2 == 1 && !pc.cranked {
                beside_piece(&pc.pts, Some(&pc.rc), &r.line, bar.db, side, r.laps.get(j - 1).map_or(pc.s0, |l| l.at), lap_arc * bar.db)
            } else {
                (pc.pts.clone(), pc.rc.clone())
            };
            let sides: Vec<usize> =
                [if j == 0 { Some(0) } else { None }, if j == r.pieces.len() - 1 { Some(1) } else { None }].into_iter().flatten().collect();
            let hooks = [0, 1].map(|i| if sides.contains(&i) { loc.hooks[i] } else { None });
            let (bpts, brc) = attach_hooks(&mpts, &mrc, loc.def, hooks);
            // a crank belongs to the piece whose stretch holds its middle
            let cranks: Vec<Value> = all_cranks
                .iter()
                .flatten()
                .filter(|c| {
                    let m = num(c.get("at")) + num(c.get("length")) / 2.0;
                    m >= pc.s0 - 1e-6 && m < pc.s1 + 1e-6
                })
                .cloned()
                .collect();
            let extra = match &ends {
                Some(e) => with_extras(form.as_ref(), e, &mpts, &bpts, &brc, &sides, Some(&cranks)),
                None => Map::new(),
            };
            let mut kp: Vec<String> = vec![crate::js::num_to_string(j as f64), pc.shape.clone()];
            kp.extend(dims_key(&dims));
            kp.push(crate::js::num_to_string(round(pc.length)));
            kp.push(match extra.get("form").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                Some(f) => f.to_string(),
                None => form.as_ref().map_or(String::new(), |f| f.key.clone()),
            });
            let key = kp.join("|");
            let gi = match keys.iter().position(|k| *k == key) {
                Some(i) => i,
                None => {
                    let mut g = base.clone();
                    if let Some(f) = &form {
                        form_fields(&mut g, f);
                    }
                    for (k, v) in &extra {
                        g.insert(k.clone(), v.clone());
                    }
                    g.insert("rc".into(), rc_json(&brc));
                    g.insert("shape".into(), json!(pc.shape));
                    g.insert("dims".into(), dims.clone());
                    g.insert("length".into(), json!(pc.length));
                    g.insert("centre".into(), crate::rc::barlaps::piece_json(pc));
                    g.insert("polys".into(), json!([]));
                    g.insert("ids".into(), json!([]));
                    g.insert("count".into(), json!(0));
                    g.insert("lapInfo".into(), info_json.clone());
                    g.insert("pieceAt".into(), json!(j));
                    g.insert("marks".into(), json!([]));
                    keys.push(key);
                    groups.push(g);
                    groups.len() - 1
                }
            };
            let g = &mut groups[gi];
            let poly: Vec<Value> = bpts.iter().map(|p| json!(to_world(f, *p))).collect();
            if let Some(a) = g.get_mut("polys").and_then(Value::as_array_mut) {
                a.push(Value::Array(poly));
            }
            if let Some(a) = g.get_mut("ids").and_then(Value::as_array_mut) {
                a.push(rec.get("id").cloned().unwrap_or(Value::Null));
            }
            let c = g.get("count").and_then(Value::as_u64).unwrap_or(0);
            g.insert("count".into(), json!(c + 1));
        }
        if draw != "side" && !groups.is_empty() {
            for lap in &r.laps {
                let (s0, s1) = (lap.at - lap.len / 2.0, lap.at + lap.len / 2.0);
                let (a, b) = (point_at(&r.line, s0), point_at(&r.line, s1));
                let wa = to_world(f, a.p);
                let marks = lap_marks(draw, wa, to_world(f, b.p), sub(to_world(f, add(a.p, across_at(&r.line, s0))), wa), 1.5 * bar.db);
                if let Some(m) = groups[0].get_mut("marks").and_then(Value::as_array_mut) {
                    m.extend(marks);
                }
            }
        }
    }
    let mut ordered: Vec<Map<String, Value>> = groups;
    ordered.sort_by_key(|g| g.get("pieceAt").and_then(Value::as_u64).unwrap_or(0));
    let sig = std::iter::once(s_of(rec.get("bar")).to_string())
        .chain(ordered.iter().map(|g| {
            format!(
                "{}:{}:{}",
                s_of(g.get("shape")),
                crate::js::num_to_string(round(num(g.get("length")))),
                crate::js::num_to_string(num(g.get("count")))
            )
        }))
        .collect::<Vec<_>>()
        .join(",");
    Some(
        ordered
            .into_iter()
            .enumerate()
            .map(|(i, mut g)| {
                g.insert("part".into(), json!(letter(i)));
                g.insert("partSig".into(), json!(sig));
                Value::Object(g)
            })
            .collect(),
    )
}
/// `placedGroups(list, bars, settings)`: placed bars as groups, one per record: a set's bars together. With settings, a lapped record
/// gives one group per distinct piece.
pub fn placed_groups(list: &[Value], bar_of: &dyn Fn(&str) -> Option<Bar>, settings: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for rec in list {
        let Some(bar) = bar_of(s_of(rec.get("bar"))) else { continue };
        let Ok(lay) = layout(rec, &bar) else { continue };
        let code = settings.and_then(|s| s.get("code")).and_then(Value::as_str).filter(|c| !c.is_empty()).unwrap_or("aci");
        let local = local_pts(rec, &bar, code);
        let loc = &local.loc;
        let mut base = Map::new();
        base.insert("role".into(), json!("placed"));
        base.insert("bar".into(), rec.get("bar").cloned().unwrap_or(Value::Null));
        base.insert("rc".into(), rc_json(&loc.rc));
        base.insert(
            "mark".into(),
            json!(match rec.get("mark") {
                Some(m) if crate::js::truthy(Some(m)) => crate::js::to_js_string(m),
                _ => String::new(),
            }),
        );
        base.insert("recId".into(), rec.get("id").cloned().unwrap_or(Value::Null));
        base.insert(
            "phase".into(),
            match rec.get("phase") {
                Some(p) if crate::js::truthy(Some(p)) => p.clone(),
                _ => json!(1),
            },
        );
        base.insert("set".into(), json!(rec.get("set").is_some_and(|s| crate::js::truthy(Some(s)))));
        base.insert("info".into(), lay.info.to_json());
        let extras = ends_for(rec, &bar, code);
        let mode = settings.and_then(|_| rec.pointer("/lapPlan/mode")).and_then(Value::as_str);
        if let (Some(st), Some("equal" | "at")) = (settings, mode)
            && let Some(groups) = lapped_groups(rec, &bar, &local, &lay, &base, st)
        {
            out.extend(groups);
            continue;
        }
        let sh = &loc.base;
        let form = if s_of(rec.get("shape")) == "K" { form_of(&sh.pts, &sh.rc, sh.def) } else { None };
        let mut g = base.clone();
        if let Some(f) = &form {
            form_fields(&mut g, f);
        }
        g.insert("shape".into(), rec.get("shape").cloned().unwrap_or(Value::Null));
        g.insert("dims".into(), out_dims(s_of(rec.get("shape")), &sh.pts, &bar, loc.def));
        g.insert("length".into(), json!(cut_length(s_of(rec.get("shape")), &sh.pts, &bar, &sh.rc) + loc.extra + loc.adds[0] + loc.adds[1]));
        if let Some(e) = &extras {
            let cranks: Option<Vec<Value>> = rec.get("cranks").and_then(Value::as_array).cloned();
            for (k, v) in with_extras(form.as_ref(), e, &loc.core.pts, &loc.pts, &loc.rc, &[0, 1], cranks.as_ref()) {
                g.insert(k, v);
            }
        }
        g.insert(
            "polys".into(),
            Value::Array(lay.frames.iter().map(|f| Value::Array(loc.pts.iter().map(|p| json!(to_world(f, *p))).collect())).collect()),
        );
        g.insert("ids".into(), Value::Array(lay.frames.iter().map(|_| rec.get("id").cloned().unwrap_or(Value::Null)).collect()));
        g.insert("count".into(), json!(lay.frames.len()));
        if let (Some(st), Some(m)) = (settings, mode)
            && !m.is_empty()
            && m != "none"
        {
            g.insert("lapInfo".into(), one_lap_json(&one_lap(rec, &bar, loc, &lay, st)));
        }
        out.push(Value::Object(g));
    }
    out
}
