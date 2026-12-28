//! rc/barends.js — the two ends of a bar placed by hand (hook or end fitting) and its cranks (cc-rc, MW.1656). No DOM, millimetres.
//!
//! End  { kind plain|hook|threaded|coupler|headed, angle? 90|135|180, tail? (blank = from the table), length?, dia?, side?, thick?,
//!        allow? (typed cut length allowance, mm) }. Fitting sizes are the ones the person typed; none are built in.
//! Crank { at (from the bar's start, along the centre line of the bar without cranks), offset, length, side +-1 in the bar's plane or
//!        +-2 square to it, steep? (the person allows a slope over 1 in 6), lap? (it stands at a lap: only the piece before that lap
//!        joggles, the pieces after it stay on the line; `after` is the same seen from the other end, what Flip makes of it) }.
//!        Two opposite bends of the bar's bend radius; what follows runs parallel.

use super::bars::{Rc, Seg, center_length, hook_tail, radius_at, segments};
use crate::js::{round, sign, to_number};
use crate::rebar::Bar;
use serde_json::Value;

type V3 = [f64; 3];
pub const END_KINDS: [&str; 5] = ["plain", "hook", "threaded", "coupler", "headed"];
pub const HOOK_ANGLES: [f64; 3] = [90.0, 135.0, 180.0];
pub const CRANK_SIDES: [f64; 4] = [1.0, -1.0, 2.0, -2.0];
pub const MAX_CRANKS: usize = 8;
/// The slope a crank may have without being allowed on purpose: offset over length.
pub const CRANK_SLOPE: f64 = 1.0 / 6.0;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    crate::js::hypot3(a[0], a[1], a[2])
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0 + 0.0
}

/// A refusal: a code (the app words it as `rc.hand.err.<code>`) and its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub code: &'static str,
    pub vars: Vec<(&'static str, f64)>,
}
fn bad(code: &'static str) -> Refusal {
    Refusal { code, vars: vec![] }
}

/// A cleaned end.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub kind: &'static str,
    pub angle: Option<f64>,
    pub tail: Option<f64>,
    pub length: Option<f64>,
    pub dia: Option<f64>,
    pub side: Option<f64>,
    pub thick: Option<f64>,
    pub allow: Option<f64>,
}
fn num(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, to_number)
}
fn given(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null)) && v != Some(&Value::String(String::new()))
}
fn within(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    let n = num(v);
    n.is_finite() && n >= lo && n <= hi
}
/// `cleanEnds(v)`: untrusted -> the two ends, or None when every end is plain (or `v` is no list).
pub fn clean_ends(v: &Value) -> Result<Option<[End; 2]>, Refusal> {
    let Some(list) = v.as_array() else { return Ok(None) };
    let mut ends: Vec<End> = Vec::new();
    let empty = Value::Null;
    for i in 0..2 {
        let e = list.get(i).filter(|x| x.is_object()).unwrap_or(&empty);
        let kind = e.get("kind").and_then(Value::as_str).and_then(|k| END_KINDS.iter().copied().find(|x| *x == k)).unwrap_or("plain");
        let mut out = End { kind, angle: None, tail: None, length: None, dia: None, side: None, thick: None, allow: None };
        if kind == "hook" {
            let a = match e.get("angle") {
                None | Some(Value::Null) => 90.0,
                x => num(x),
            };
            if !HOOK_ANGLES.contains(&a) {
                return Err(bad("hook-angle"));
            }
            out.angle = Some(a);
            if given(e.get("tail")) {
                if !within(e.get("tail"), 0.0, 5000.0) {
                    return Err(bad("tail"));
                }
                out.tail = Some(r3(num(e.get("tail"))));
            }
        } else if kind != "plain" {
            let sizes: &[&str] = match kind {
                "threaded" => &["length"],
                "coupler" => &["length", "dia"],
                _ => &["side", "thick"],
            };
            for k in sizes {
                if given(e.get(k)) {
                    if !within(e.get(k), 1.0, 5000.0) {
                        return Err(bad("fit-size"));
                    }
                    let v = Some(r3(num(e.get(k))));
                    match *k {
                        "length" => out.length = v,
                        "dia" => out.dia = v,
                        "side" => out.side = v,
                        _ => out.thick = v,
                    }
                }
            }
            if given(e.get("allow")) && num(e.get("allow")) != 0.0 {
                if !within(e.get("allow"), -2000.0, 2000.0) {
                    return Err(bad("allow"));
                }
                out.allow = Some(r3(num(e.get("allow"))));
            }
        }
        ends.push(out);
    }
    if ends.iter().any(|e| e.kind != "plain") {
        let b = ends.pop();
        let a = ends.pop();
        if let (Some(a), Some(b)) = (a, b) {
            return Ok(Some([a, b]));
        }
    }
    Ok(None)
}

/// How a crank stands at a lap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LapAt {
    At,
    After,
}
/// A cleaned crank.
#[derive(Clone, Debug, PartialEq)]
pub struct Crank {
    pub at: f64,
    pub offset: f64,
    pub length: f64,
    pub side: f64,
    pub steep: bool,
    pub lap: Option<LapAt>,
}
/// `cleanCranks(v)`: None when there are none.
pub fn clean_cranks(v: &Value) -> Result<Option<Vec<Crank>>, Refusal> {
    let Some(list) = v.as_array().filter(|a| !a.is_empty()) else { return Ok(None) };
    if list.len() > MAX_CRANKS {
        return Err(Refusal { code: "crank-many", vars: vec![("max", MAX_CRANKS as f64)] });
    }
    let mut cranks: Vec<Crank> = Vec::new();
    for c in list {
        let falsy = matches!(c, Value::Null | Value::Bool(false)) || c.as_f64() == Some(0.0) || c.as_str() == Some("");
        if falsy || !within(c.get("at"), 0.0, 1e6) || !within(c.get("offset"), 0.5, 5000.0) || !within(c.get("length"), 1.0, 50000.0) {
            return Err(bad("crank"));
        }
        let side = match c.get("side") {
            None | Some(Value::Null) => 1.0,
            x => num(x),
        };
        if !CRANK_SIDES.contains(&side) {
            return Err(bad("crank"));
        }
        let lap = match c.get("lap") {
            Some(Value::Bool(true)) => Some(LapAt::At),
            Some(Value::String(s)) if s == "after" => Some(LapAt::After),
            _ => None,
        };
        cranks.push(Crank {
            at: r3(num(c.get("at"))),
            offset: r3(num(c.get("offset"))),
            length: r3(num(c.get("length"))),
            side,
            steep: c.get("steep") == Some(&Value::Bool(true)),
            lap,
        });
    }
    cranks.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
    Ok(Some(cranks))
}

/// A straight stretch of a centre line with its stations; i = the leg's number.
struct Straight {
    i: usize,
    s0: f64,
    s1: f64,
    a: V3,
    dir: V3,
}
fn straights(pts: &[V3], rc: &Rc) -> Vec<Straight> {
    let mut out = Vec::new();
    let (mut s, mut leg) = (0.0, 0usize);
    for g in segments(pts, rc) {
        match g {
            Seg::Line { a, b } => {
                let l = len(sub(b, a));
                if l > 1e-6 {
                    let dir = norm(sub(b, a));
                    while leg + 2 < pts.len() && dot(dir, norm(sub(pts[leg + 1], pts[leg]))) < 1.0 - 1e-9 {
                        leg += 1;
                    }
                    out.push(Straight { i: leg, s0: s, s1: s + l, a, dir });
                }
                s += l;
            }
            Seg::Arc { r, angle, .. } => {
                s += r * angle;
                leg += 1;
            }
        }
    }
    out
}
/// `crankWay(d, side)`: across a straight that runs along d: in the bar's own plane (side +-1) or square to it (+-2).
pub fn crank_way(d: V3, side: f64) -> V3 {
    let mut u = cross([0.0, 0.0, 1.0], d);
    if len(u) < 1e-6 {
        u = [0.0, 1.0, 0.0];
    }
    u = norm(u);
    if side.abs() == 2.0 {
        u = norm(cross(d, u));
    }
    mul(u, sign(side))
}
/// A mark where a crank is.
#[derive(Clone, Debug, PartialEq)]
pub struct CrankMark {
    /// the number (from 0) of the crank in the list it was made from
    pub n: usize,
    pub a: V3,
    pub b: V3,
    pub shift: V3,
    pub crank: Crank,
}
/// What `crankLine` returns.
#[derive(Clone, Debug)]
pub struct CrankLine {
    pub pts: Vec<V3>,
    pub rc: Rc,
    pub extra: f64,
    pub marks: Vec<CrankMark>,
}
/// `crankLine(pts, rc, def, cranks)`: the centre line with its cranks. rc = one radius or one per inner corner, def = the size's bend
/// radius. A refusal carries the crank's number as `n`.
pub fn crank_line(pts: &[V3], rc: impl Into<Rc>, def: f64, cranks: &[Crank]) -> Result<CrankLine, Refusal> {
    let rc: Rc = rc.into();
    if cranks.is_empty() {
        return Ok(CrankLine { pts: pts.to_vec(), rc, extra: 0.0, marks: vec![] });
    }
    struct Made {
        n: usize,
        leg: usize,
        a: V3,
        b: V3,
        shift: V3,
        crank: Crank,
    }
    let lines = straights(pts, &rc);
    let mut made: Vec<Made> = Vec::new();
    let mut last_end = f64::NEG_INFINITY;
    for (n, c) in cranks.iter().enumerate() {
        let nn = (n + 1) as f64;
        if !c.steep && c.offset / c.length > CRANK_SLOPE + 1e-9 {
            return Err(Refusal { code: "crank-steep", vars: vec![("n", nn), ("least", (c.offset / CRANK_SLOPE).ceil())] });
        }
        let tl = def * libm::tan(crate::js::atan2(c.offset, c.length) / 2.0);
        if crate::js::hypot(c.offset, c.length) < 2.0 * tl + 0.5 {
            return Err(Refusal { code: "crank-short", vars: vec![("n", nn)] });
        }
        let Some(q) = lines.iter().find(|x| c.at - tl >= x.s0 + 0.4 && c.at + c.length + tl <= x.s1 - 0.4) else {
            return Err(Refusal { code: "crank-room", vars: vec![("n", nn), ("tl", tl.ceil())] });
        };
        if c.at - tl < last_end {
            return Err(Refusal { code: "crank-over", vars: vec![("n", nn)] });
        }
        last_end = c.at + c.length + tl;
        let u = crank_way(q.dir, c.side);
        let a = add(q.a, mul(q.dir, c.at - q.s0));
        made.push(Made {
            n,
            leg: q.i,
            a,
            b: add(add(a, mul(q.dir, c.length)), mul(u, c.offset)),
            shift: mul(u, c.offset),
            crank: c.clone(),
        });
    }
    let mut out: Vec<V3> = Vec::new();
    let mut radii: Vec<f64> = Vec::new();
    let mut marks: Vec<CrankMark> = Vec::new();
    let mut by = [0.0; 3];
    for (i, p) in pts.iter().enumerate() {
        out.push(add(*p, by));
        radii.push(if i == 0 || i == pts.len() - 1 { f64::NAN } else { radius_at(&rc, i) });
        for m in made.iter().filter(|q| q.leg == i) {
            let (a, b) = (add(m.a, by), add(m.b, by));
            out.push(a);
            out.push(b);
            radii.push(def);
            radii.push(def);
            marks.push(CrankMark { n: m.n, a, b, shift: m.shift, crank: m.crank.clone() });
            by = add(by, m.shift);
        }
    }
    let next = match &rc {
        Rc::Each(_) => Rc::Each(radii.get(1..radii.len().saturating_sub(1)).map(<[f64]>::to_vec).unwrap_or_default()),
        Rc::One(r) => Rc::One(*r),
    };
    let extra = center_length(&out, &next) - center_length(pts, &rc);
    Ok(CrankLine { pts: out, rc: next, extra, marks })
}

/// `tableTail(bar, angle, code)`: the straight tail the size table has for a main bar's hook, or None (then the person types it).
pub fn table_tail(bar: &Bar, angle: f64, code: &str) -> Option<f64> {
    if code != "aci" || (angle != 90.0 && angle != 180.0) {
        return None;
    }
    Some(hook_tail(bar, angle, "aci", "main").value)
}
/// `hookWays(pts)`: the way each end of a line turns for a hook: toward the next leg, or for a straight line to the same side at both
/// ends. -> [u at the start, u at the end]
pub fn hook_ways(pts: &[V3]) -> [V3; 2] {
    let n = pts.len();
    let way = |end: bool| -> V3 {
        let g = |k: usize| pts.get(k).copied().unwrap_or([f64::NAN; 3]);
        let (e, p) = if end { (g(n.wrapping_sub(1)), g(n.wrapping_sub(2))) } else { (g(0), g(1)) };
        let d = norm(sub(e, p));
        let rest: Vec<V3> =
            if end { pts.iter().take(n.saturating_sub(2)).rev().copied().collect() } else { pts.iter().skip(2).copied().collect() };
        for q in rest {
            let v = sub(q, p);
            let w = sub(v, mul(d, dot(v, d)));
            // a crank's small step is not a leg to turn toward
            if len(w) > 1.0 && dot(norm(v), d).abs() < 0.9 {
                return norm(w);
            }
        }
        crank_way(if end { d } else { mul(d, -1.0) }, 1.0) // the line's forward direction at that end
    };
    [way(false), way(true)]
}
