//! curve-return.js (0.17, s-3311): a curve return — an alignment of one, two or three arcs that rounds the corner between two
//! lines. The record (`state.curveReturns[]`, a JSON object: `{id, name, a, sa, b, sb, near?, kind 1|2|3, r[], o[], start?, vt?, on?,
//! stn?, stroke?, es?}`; a line that is not a corner has `kind: 0` and `pis`) is cleaned by [`clean_curve_return`]; [`build_curve_return`]
//! builds the alignment and its profile from two [`Leg`]s. Stationing, geometry and profile follow the JS step by step:
//! the middle arc's center is where the parallels of the two lines at R + o meet ([`parallel_meet`], Newton on the lines' stations);
//! a flat arc of radius F is found by bisection; the ends take the elevations of the two lines.
//!
//! Words (catalog keys `cret.*`) come from the Rust catalog; a key it does not hold stays as the key (the lead adds them).

use crate::alignment::{Alignment, Arc, At, Element, Pi, build_alignment};
use crate::element_styles::style_keys;
use crate::geo::P2;
use crate::i18n::{F, t};
use crate::js::JsHypot;
use crate::js::{self, max, min, sign, to_js_string};
use crate::profile::{Profile, Pvi, build_profile};
use crate::tr;
use serde_json::{Map, Value, json};

pub const MAX_RETURNS: usize = 400;
const TAU: f64 = std::f64::consts::PI * 2.0;

fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// `lineId(v)`: `/^[a-z]+\d{1,16}$/` of `String(v)`, else `None`.
pub fn line_id(v: Option<&Value>) -> Option<String> {
    let s = v.map_or_else(|| "undefined".to_string(), to_js_string);
    let letters = s.bytes().take_while(u8::is_ascii_lowercase).count();
    let digits = s.len() - letters;
    (letters >= 1 && (1..=16).contains(&digits) && s[letters..].bytes().all(|b| b.is_ascii_digit())).then_some(s)
}
fn rt_id(v: Option<&Value>) -> Value {
    let s = v.map_or_else(|| "undefined".to_string(), to_js_string);
    let ok = s.len() >= 3 && s.len() <= 18 && s.starts_with("rt") && s[2..].bytes().all(|b| b.is_ascii_digit());
    if ok { json!(s) } else { Value::Null }
}
/// `strokeKey(o)`: `{stroke}` when it is a number between 0.05 and 1e5.
pub fn stroke_key(o: &Value) -> Option<f64> {
    fin(o.get("stroke")).filter(|s| *s >= 0.05 && *s <= 1e5)
}
/// `nameOf(o)`: the name with controls as spaces, trimmed, at most 120 units; the default name when empty.
pub fn name_of(o: &Value) -> String {
    let raw = match o.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => to_js_string(v),
    };
    let c: String = raw.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let n = js::slice16(js::trim(&c), 120);
    if n.is_empty() { t("cret.name.default", &[]) } else { n }
}

fn extras(o: &Value, out: &mut Map<String, Value>) {
    if o.get("on") == Some(&Value::Bool(false)) {
        out.insert("on".into(), json!(false));
    }
    if o.get("stn") == Some(&Value::Bool(true)) {
        out.insert("stn".into(), json!(true));
    }
    if let Some(s) = stroke_key(o) {
        out.insert("stroke".into(), json!(s));
    }
    if let Value::Object(m) = style_keys(Some(o)) {
        out.extend(m);
    }
}
fn sort_by_sta(v: &mut [Value]) {
    js::sort_by(v, |a, b| a["sta"].as_f64().unwrap_or(f64::NAN) - b["sta"].as_f64().unwrap_or(f64::NAN));
}

fn clean_path(o: &Value) -> Option<Value> {
    let at = |q: &&Value| fin(q.get("x")).is_some_and(|x| x.abs() < 1e9) && fin(q.get("y")).is_some_and(|y| y.abs() < 1e9);
    let pis: Vec<Value> = js::arr(o.get("pis"))
        .iter()
        .take(2000)
        .filter(|q| q.is_object() || q.is_array())
        .filter(at)
        .map(|q| {
            let mut m = Map::new();
            m.insert("x".into(), q["x"].clone());
            m.insert("y".into(), q["y"].clone());
            if let Some(r) = fin(q.get("r")).filter(|r| *r > 0.0 && *r < 1e6) {
                m.insert("r".into(), json!(r));
            }
            Value::Object(m)
        })
        .collect();
    if pis.len() < 2 {
        return None;
    }
    let mut vt: Vec<Value> = js::arr(o.get("vt"))
        .iter()
        .take(5000)
        .filter(|q| fin(q.get("sta")).is_some() && fin(q.get("z")).is_some_and(|z| z.abs() < 1e7))
        .map(|q| json!({ "sta": q["sta"], "z": q["z"] }))
        .collect();
    sort_by_sta(&mut vt);
    let mut m = Map::new();
    m.insert("id".into(), rt_id(o.get("id")));
    m.insert("name".into(), json!(name_of(o)));
    m.insert("kind".into(), json!(0));
    m.insert("r".into(), json!([]));
    m.insert("pis".into(), Value::Array(pis));
    if vt.len() > 1 {
        m.insert("vt".into(), Value::Array(vt));
    }
    extras(o, &mut m);
    Some(Value::Object(m))
}

/// `cleanCurveReturn(o)`: the record as it is kept, or `None`.
pub fn clean_curve_return(o: &Value) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    if o.get("pis").is_some_and(Value::is_array) {
        return clean_path(o);
    }
    let (a, b) = (line_id(o.get("a")), line_id(o.get("b")));
    let (a, b) = (a?, b?);
    let reserved = |s: &str| {
        let d = if s.starts_with("rt") {
            2
        } else if s.starts_with('f') {
            1
        } else {
            return false;
        };
        s.as_bytes().get(d).is_some_and(u8::is_ascii_digit)
    };
    if a == b || reserved(&a) || reserved(&b) {
        return None;
    }
    let kind = match fin(o.get("kind")) {
        Some(k) if k == 2.0 || k == 3.0 => k as usize,
        _ => 1,
    };
    let r: Vec<Option<f64>> = js::arr(o.get("r")).iter().take(kind).map(|v| fin(Some(v)).filter(|v| *v > 0.0 && *v < 1e6)).collect();
    if r.len() < kind || r.contains(&None) {
        return None;
    }
    let off: Vec<Option<f64>> = if kind == 1 {
        Vec::new()
    } else {
        js::arr(o.get("o")).iter().take(kind - 1).map(|v| fin(Some(v)).filter(|v| *v > 0.0 && *v < 1e5)).collect()
    };
    if off.len() < kind - 1 || off.contains(&None) {
        return None;
    }
    let mut vt: Vec<Value> = js::arr(o.get("vt"))
        .iter()
        .take(200)
        .filter(|q| fin(q.get("sta")).is_some() && fin(q.get("z")).is_some_and(|z| z.abs() < 1e7))
        .map(|q| {
            let mut m = Map::new();
            m.insert("sta".into(), q["sta"].clone());
            m.insert("z".into(), q["z"].clone());
            if let Some(l) = fin(q.get("L")).filter(|l| *l > 0.0 && *l < 1e6) {
                m.insert("L".into(), json!(l));
            }
            Value::Object(m)
        })
        .collect();
    sort_by_sta(&mut vt);
    let mut m = Map::new();
    m.insert("id".into(), rt_id(o.get("id")));
    m.insert("name".into(), json!(name_of(o)));
    m.insert("a".into(), json!(a));
    m.insert("sa".into(), json!(if o.get("sa") == Some(&json!("L")) { "L" } else { "R" }));
    m.insert("b".into(), json!(b));
    m.insert("sb".into(), json!(if o.get("sb") == Some(&json!("L")) { "L" } else { "R" }));
    m.insert("kind".into(), json!(kind));
    m.insert("r".into(), json!(r.iter().flatten().collect::<Vec<_>>()));
    if !off.is_empty() {
        m.insert("o".into(), json!(off.iter().flatten().collect::<Vec<_>>()));
    }
    if let (Some(x), Some(y)) = (fin(o.get("near").and_then(|n| n.get("x"))), fin(o.get("near").and_then(|n| n.get("y")))) {
        m.insert("near".into(), json!({ "x": x, "y": y }));
    }
    if let Some(s) = fin(o.get("start")).filter(|s| s.abs() < 1e9) {
        m.insert("start".into(), json!(s));
    }
    if !vt.is_empty() {
        m.insert("vt".into(), Value::Array(vt));
    }
    extras(o, &mut m);
    Some(Value::Object(m))
}

/// A line the curve starts from or ends on: an alignment, an elevation function over its stations (`None` = no elevation), its
/// station range and a name. It runs straight on past its ends (`legOf`).
pub struct Leg<'a> {
    pub al: &'a Alignment,
    z_fn: &'a dyn Fn(f64) -> Option<f64>,
    pub start: f64,
    pub end: f64,
    pub name: String,
    h: f64,
}
/// `legOf(ref)`.
pub fn leg_of<'a>(al: &'a Alignment, z: &'a dyn Fn(f64) -> Option<f64>, start: f64, end: f64, name: &str) -> Leg<'a> {
    Leg { al, z_fn: z, start, end, name: name.to_string(), h: min(0.01, (end - start) / 4.0) }
}
impl Leg<'_> {
    fn clamp(&self, s: f64) -> f64 {
        min(self.end, max(self.start, s))
    }
    /// `at(s)`: the point and direction at a station, straight on past the ends.
    pub fn at(&self, s: f64) -> At {
        let c = self.clamp(s);
        let p = self.al.point_at(c).unwrap_or(At { x: f64::NAN, y: f64::NAN, dir: f64::NAN });
        let d = s - c;
        At { x: p.x + p.dir.cos() * d, y: p.y + p.dir.sin() * d, dir: p.dir }
    }
    fn z_in(&self, s: f64) -> Option<f64> {
        (self.z_fn)(self.clamp(s)).filter(|v| v.is_finite())
    }
    /// `grade(s)`: the grade around a station, `None` without elevations.
    pub fn grade(&self, s: f64) -> Option<f64> {
        let c = self.clamp(s);
        let (u, v) = (max(self.start, c - self.h), min(self.end, c + self.h));
        match (self.z_in(u), self.z_in(v)) {
            (Some(zu), Some(zv)) => Some((zv - zu) / (v - u)),
            _ => None,
        }
    }
    /// `z(s)`: the elevation, continued at the end's grade past the ends.
    pub fn z(&self, s: f64) -> Option<f64> {
        let c = self.clamp(s);
        let v = self.z_in(c)?;
        if c == s {
            return Some(v);
        }
        Some(self.grade(c).map_or(v, |g| v + g * (s - c)))
    }
}

fn par(l: &Leg, s: f64, d: f64) -> (f64, f64) {
    let p = l.at(s);
    (p.x + d * p.dir.sin(), p.y - d * p.dir.cos())
}
/// Where two legs' parallels meet: station on each and the point.
#[derive(Clone, Copy, Debug)]
pub struct Meet {
    pub s: f64,
    pub t: f64,
    pub x: f64,
    pub y: f64,
}
/// `parallelMeet(A, da, B, db, s, t)`: Newton on the two stations from the guess `(s, t0)`; `da`, `db` are offsets (right +).
pub fn parallel_meet(a: &Leg, da: f64, b: &Leg, db: f64, s: f64, t0: f64) -> Option<Meet> {
    let h = 0.01;
    let gap = |u: f64, v: f64| {
        let (p, q) = (par(a, u, da), par(b, v, db));
        (p.0 - q.0).hypot2(p.1 - q.1)
    };
    let (mut u, mut v) = (s, t0);
    for _ in 0..120 {
        let (p, q) = (par(a, u, da), par(b, v, db));
        let (fx, fy) = (p.0 - q.0, p.1 - q.1);
        let f = fx.hypot2(fy);
        if f < 1e-9 {
            break;
        }
        let (p1, p0, q1, q0) = (par(a, u + h, da), par(a, u - h, da), par(b, v + h, db), par(b, v - h, db));
        let (ax, ay) = ((p1.0 - p0.0) / (2.0 * h), (p1.1 - p0.1) / (2.0 * h));
        let (bx, by) = (-(q1.0 - q0.0) / (2.0 * h), -(q1.1 - q0.1) / (2.0 * h));
        let det = ax * by - ay * bx;
        if det.abs() < 1e-9 {
            return None;
        }
        let mut du = -(fx * by - fy * bx) / det;
        let mut dv = -(ax * fy - ay * fx) / det;
        let m = max(du.abs(), dv.abs());
        if m > 1000.0 {
            du *= 1000.0 / m;
            dv *= 1000.0 / m;
        }
        if m < 1e-11 {
            break;
        }
        let mut k = 1.0;
        while k > 1e-4 && gap(u + du * k, v + dv * k) > f {
            k /= 2.0;
        }
        u += du * k;
        v += dv * k;
    }
    let p = par(a, u, da);
    (gap(u, v) < 1e-6).then_some(Meet { s: u, t: v, x: p.0, y: p.1 })
}

struct RunPt {
    x: f64,
    y: f64,
    s: f64,
}
fn run_of(l: &Leg, ext: f64) -> Vec<RunPt> {
    let mut pts: Vec<RunPt> =
        l.al.polyline(f64::INFINITY, std::f64::consts::PI / 90.0).into_iter().map(|(x, y, s)| RunPt { x, y, s }).collect();
    if ext > 0.0 {
        let (a, b) = (l.at(l.start - ext), l.at(l.end + ext));
        pts.insert(0, RunPt { x: a.x, y: a.y, s: l.start - ext });
        pts.push(RunPt { x: b.x, y: b.y, s: l.end + ext });
    }
    pts
}
/// `crossings(A, B, ext)`: where two legs cross (each may be run on by `ext` past its ends).
pub fn crossings(a: &Leg, b: &Leg, ext: f64) -> Vec<Meet> {
    let (p, q) = (run_of(a, ext), run_of(b, ext));
    let mut out: Vec<Meet> = Vec::new();
    for i in 1..p.len() {
        let (pa, pb) = (&p[i - 1], &p[i]);
        let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
        for j in 1..q.len() {
            let (c, d) = (&q[j - 1], &q[j]);
            let (ex, ey) = (d.x - c.x, d.y - c.y);
            let den = dx * ey - dy * ex;
            if den.abs() < 1e-14 * max(1.0, dx.hypot2(dy) * ex.hypot2(ey)) {
                continue;
            }
            let u = ((c.x - pa.x) * ey - (c.y - pa.y) * ex) / den;
            let v = ((c.x - pa.x) * dy - (c.y - pa.y) * dx) / den;
            let e = 1e-9;
            if u < -e || u > 1.0 + e || v < -e || v > 1.0 + e {
                continue;
            }
            if let Some(r) = parallel_meet(a, 0.0, b, 0.0, pa.s + (pb.s - pa.s) * u, c.s + (d.s - c.s) * v) {
                if !out.iter().any(|q| (q.x - r.x).hypot2(q.y - r.y) < 1e-4) {
                    out.push(r);
                }
            }
        }
    }
    out
}

fn arc_el(c: P2, r: f64, p0: P2, p1: P2, ccw: bool, sta: f64) -> Arc {
    let a0 = (p0.y - c.y).atan2(p0.x - c.x);
    let a1 = (p1.y - c.y).atan2(p1.x - c.x);
    let mut delta = ((a1 - a0) * if ccw { 1.0 } else { -1.0 }) % TAU;
    if delta < 0.0 {
        delta += TAU;
    }
    let q = if ccw { std::f64::consts::FRAC_PI_2 } else { -std::f64::consts::FRAC_PI_2 };
    Arc {
        p0,
        p1,
        c,
        r,
        ccw,
        delta,
        a0,
        sta,
        len: r * delta,
        pi: p0,
        pi_index: 0,
        t: r * (delta / 2.0).tan(),
        e: r * (1.0 / (delta / 2.0).cos() - 1.0),
        m: r * (1.0 - (delta / 2.0).cos()),
        chord: 2.0 * r * (delta / 2.0).sin(),
        dir_in: a0 + q,
        dir_out: a0 + (if ccw { delta } else { -delta }) + q,
        sp_in: None,
        sp_out: None,
    }
}

/// One arc of the built curve.
#[derive(Clone, Copy, Debug)]
pub struct ArcFact {
    pub r: f64,
    pub len: f64,
    pub delta: f64,
    pub c: P2,
}
/// An end of the curve: the point, its station on the curve's line and the elevation.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub x: f64,
    pub y: f64,
    pub sta: f64,
    pub z: Option<f64>,
}
/// What [`build_curve_return`] gives.
#[derive(Clone, Debug)]
pub struct CurveReturn {
    pub ok: bool,
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub al: Option<Alignment>,
    pub profile: Option<Profile>,
    pub pvis: Vec<Pvi>,
    pub auto: bool,
    pub length: f64,
    pub start: f64,
    pub end: f64,
    pub arcs: Vec<ArcFact>,
    /// the side of the curve (`L` | `R`) its centers are on: the side away from the pavement
    pub side: &'static str,
    pub ends: Option<(End, End)>,
    pub corner: Option<(f64, f64)>,
    /// `facts`: `(length, turn)`
    pub facts: Option<(f64, f64)>,
    /// the stations `z` holds its argument within (the curve's own for a corner; the first and last PVI for a path)
    pub z_range: (f64, f64),
}
impl CurveReturn {
    /// `z(sta)`: the elevation along the curve (the station held within the curve), `None` without a profile.
    pub fn z(&self, s: f64) -> Option<f64> {
        let p = self.profile.as_ref()?;
        p.elevation_at(min(self.z_range.1, max(self.z_range.0, s)))
    }
    fn failed(m: String, notes: Vec<String>) -> CurveReturn {
        CurveReturn {
            ok: false,
            errors: vec![m],
            notes,
            al: None,
            profile: None,
            pvis: Vec::new(),
            auto: false,
            length: 0.0,
            start: 0.0,
            end: 0.0,
            arcs: Vec::new(),
            side: "L",
            ends: None,
            corner: None,
            facts: None,
            z_range: (0.0, 0.0),
        }
    }
    /// The result as the JS object `JSON.stringify` writes it, without the alignment and the closure (`z` is sampled by the caller).
    pub fn to_value(&self) -> Value {
        if self.al.is_none() {
            return json!({ "ok": false, "errors": self.errors, "notes": self.notes, "length": 0, "start": 0, "end": 0, "arcs": [], "side": "L", "facts": null });
        }
        let end = |e: &End| json!({ "x": e.x, "y": e.y, "sta": e.sta, "z": e.z });
        json!({
            "ok": self.ok, "errors": self.errors, "notes": self.notes, "length": self.length, "start": self.start, "end": self.end,
            "auto": self.auto, "side": self.side,
            "pvis": self.pvis.iter().map(|p| { let mut o = json!({ "sta": p.sta, "z": p.z }); if let Some(l) = p.l { o["L"] = json!(l); } o }).collect::<Vec<_>>(),
            "arcs": self.arcs.iter().map(|a| json!({ "r": a.r, "len": a.len, "delta": a.delta, "c": { "x": a.c.x, "y": a.c.y } })).collect::<Vec<_>>(),
            "ends": self.ends.as_ref().map(|(a, b)| json!({ "a": end(a), "b": end(b) })),
            "corner": self.corner.map(|(x, y)| json!({ "x": x, "y": y })),
            "facts": self.facts.map(|(l, t)| json!({ "length": l, "turn": t })),
        })
    }
}

fn pvi(sta: f64, z: f64, l: Option<f64>) -> Pvi {
    Pvi { sta, z, l, k: None, r: 0.0 }
}
fn pvis_of(vt: &[Value]) -> Vec<Pvi> {
    vt.iter().map(|q| pvi(q["sta"].as_f64().unwrap_or(f64::NAN), q["z"].as_f64().unwrap_or(f64::NAN), fin(q.get("L")))).collect()
}

fn build_path(rec: &Value) -> CurveReturn {
    let fail = |m: String| CurveReturn::failed(m, Vec::new());
    let pis: Vec<Pi> = js::arr(rec.get("pis"))
        .iter()
        .map(|q| Pi {
            x: q["x"].as_f64().unwrap_or(f64::NAN),
            y: q["y"].as_f64().unwrap_or(f64::NAN),
            r: fin(q.get("r")).unwrap_or(0.0),
            ..Pi::default()
        })
        .collect();
    let al = build_alignment(&pis, 0.0);
    if !al.errors.is_empty() || al.elements.is_empty() {
        return fail(al.errors.first().cloned().unwrap_or_else(|| t("cret.err.line", &[])));
    }
    let vt = rec.get("vt").map(|v| js::arr(Some(v)).to_vec());
    let pv = vt.as_deref().map(pvis_of);
    let profile = pv.as_deref().map(build_profile);
    let (start, end) = (al.start, al.end);
    if let Some(p) = &profile {
        if !p.ok() {
            return fail(p.errors.first().cloned().unwrap_or_default());
        }
    }
    let (lo, hi) = match &vt {
        Some(v) => {
            (v.first().and_then(|q| q["sta"].as_f64()).unwrap_or(f64::NAN), v.last().and_then(|q| q["sta"].as_f64()).unwrap_or(f64::NAN))
        }
        None => (f64::NAN, f64::NAN),
    };
    let zf = |s: f64| profile.as_ref().and_then(|p| p.elevation_at(min(hi, max(lo, s))));
    let (Some(p), Some(q)) = (al.point_at(start), al.point_at(end)) else { return fail(t("cret.err.line", &[])) };
    let arcs: Vec<ArcFact> = al
        .elements
        .iter()
        .filter_map(|e| if let Element::Arc(a) = e { Some(ArcFact { r: a.r, len: a.len, delta: a.delta, c: a.c }) } else { None })
        .collect();
    let notes = if profile.is_some() { Vec::new() } else { vec![t("cret.note.path.noz", &[])] };
    let turn = arcs.iter().fold(0.0, |s, a| s + a.delta);
    let ends = (End { x: p.x, y: p.y, sta: start, z: zf(start) }, End { x: q.x, y: q.y, sta: end, z: zf(end) });
    let length = al.length;
    CurveReturn {
        ok: true,
        errors: Vec::new(),
        notes,
        al: Some(al),
        profile,
        pvis: pv.unwrap_or_default(),
        auto: false,
        length,
        start,
        end,
        arcs,
        side: "L",
        ends: Some(ends),
        corner: None,
        facts: Some((length, turn)),
        z_range: (lo, hi),
    }
}

struct Flat {
    s: f64,
    c: P2,
    r: f64,
    pcc: P2,
}

/// `buildCurveReturn(rec, A, B)`: the curve between two legs (or the path of a `kind: 0` record, which needs no legs).
pub fn build_curve_return(rec: &Value, a: Option<&Leg>, b: Option<&Leg>) -> CurveReturn {
    let mut notes: Vec<String> = Vec::new();
    if rec.get("pis").is_some_and(|p| js::truthy(Some(p))) {
        return build_path(rec);
    }
    let (Some(la), Some(lb)) = (a, b) else { return CurveReturn::failed(t("cret.err.line", &[]), notes) };
    let all = crossings(la, lb, 500.0);
    if all.is_empty() {
        return CurveReturn::failed(tr!("cret.err.nocross", a = F::from(la.name.clone()), b = F::from(lb.name.clone())), notes);
    }
    let kind = rec["kind"].as_f64().unwrap_or(1.0) as usize;
    let rr: Vec<f64> = js::arr(rec.get("r")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
    let oo: Vec<f64> = js::arr(rec.get("o")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
    let at = |v: &Vec<f64>, i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    let near = fin(rec.get("near").and_then(|n| n.get("x"))).zip(fin(rec.get("near").and_then(|n| n.get("y"))));
    let x = match near {
        Some((nx, ny)) => all
            .iter()
            .copied()
            .reduce(|m, q| if (q.x - nx).hypot2(q.y - ny) < (m.x - nx).hypot2(m.y - ny) { q } else { m })
            .unwrap_or(all[0]),
        None => all[0],
    };
    let ga = if rec["sa"] == json!("L") { -1.0 } else { 1.0 };
    let gb = if rec["sb"] == json!("L") { -1.0 } else { 1.0 };
    let rad = if kind == 1 { at(&rr, 0) } else { at(&rr, 1) };
    let oa = if kind == 1 { 0.0 } else { at(&oo, 0) };
    let ob = if kind == 3 { at(&oo, 1) } else { 0.0 };
    for (f, o) in [(if kind > 1 { Some(at(&rr, 0)) } else { None }, oa), (if kind == 3 { Some(at(&rr, 2)) } else { None }, ob)] {
        let Some(f) = f else { continue };
        if !(f > rad) {
            return CurveReturn::failed(t("cret.err.flat", &[]), notes);
        }
        if !(o < f - rad) {
            return CurveReturn::failed(tr!("cret.err.shift", max = js::fixed_num(f - rad, 3)), notes);
        }
    }
    let Some(m) = parallel_meet(la, ga * (rad + oa), lb, gb * (rad + ob), x.s, x.t) else {
        return CurveReturn::failed(tr!("cret.err.radius", r = rad), notes);
    };
    let c = P2 { x: m.x, y: m.y };
    let flat = |l: &Leg, g: f64, f: f64, o: f64, s0: f64, sx: f64| -> Option<Flat> {
        let d = f - rad;
        let away = {
            let s = sign(s0 - sx);
            if s == 0.0 || s.is_nan() { 1.0 } else { s }
        };
        let fx = |s: f64| {
            let q = par(l, s, g * f);
            (q.0 - c.x).hypot2(q.1 - c.y) - d
        };
        let lo0 = s0;
        let mut hi = s0 + away * max(0.0, 2.0 * o * d - o * o).sqrt() * 1.05 + away * 1e-6;
        let mut i = 0;
        while i < 40 && fx(hi) < 0.0 {
            hi = s0 + (hi - s0) * 1.5;
            i += 1;
        }
        let mut lo = lo0;
        if fx(hi) < 0.0 || fx(lo) > 0.0 {
            return None;
        }
        let mut i = 0;
        while i < 200 && (hi - lo).abs() > 1e-13 * max(1.0, hi.abs()) {
            let mid = (lo + hi) / 2.0;
            if fx(mid) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
            i += 1;
        }
        let s = (lo + hi) / 2.0;
        let q = par(l, s, g * f);
        let w = (c.x - q.0).hypot2(c.y - q.1);
        Some(Flat { s, c: P2 { x: q.0, y: q.1 }, r: f, pcc: P2 { x: c.x + ((c.x - q.0) / w) * rad, y: c.y + ((c.y - q.1) / w) * rad } })
    };
    let fa = if kind > 1 { flat(la, ga, at(&rr, 0), oa, m.s, x.s) } else { None };
    let fb = if kind == 3 { flat(lb, gb, at(&rr, 2), ob, m.t, x.t) } else { None };
    if (kind > 1 && fa.is_none()) || (kind == 3 && fb.is_none()) {
        return CurveReturn::failed(t("cret.err.flatfit", &[]), notes);
    }
    let s_a = fa.as_ref().map_or(m.s, |f| f.s);
    let s_b = fb.as_ref().map_or(m.t, |f| f.s);
    let xy = |p: At| P2 { x: p.x, y: p.y };
    let (pa, pb) = (xy(la.at(s_a)), xy(lb.at(s_b)));
    for (l, s) in [(la, s_a), (lb, s_b)] {
        let over = max(l.start - s, s - l.end);
        if over > 1e-6 {
            return CurveReturn::failed(tr!("cret.err.past", name = F::from(l.name.clone()), d = js::fixed_num(over, 2)), notes);
        }
    }
    let m0 = fa.as_ref().map_or(pa, |f| f.pcc);
    let m1 = fb.as_ref().map_or(pb, |f| f.pcc);
    let ccw = (m0.x - c.x) * (m1.y - c.y) - (m0.y - c.y) * (m1.x - c.x) > 0.0;
    let toward = {
        let s = sign(x.s - m.s);
        if s == 0.0 || s.is_nan() { 1.0 } else { s }
    };
    let da = la.at(s_a).dir;
    let cc = fa.as_ref().map_or(c, |f| f.c);
    let tan = (pa.y - cc.y).atan2(pa.x - cc.x) + if ccw { std::f64::consts::FRAC_PI_2 } else { -std::f64::consts::FRAC_PI_2 };
    if (tan - da).cos() * toward < 0.0 {
        return CurveReturn::failed(t("cret.err.flatfit", &[]), notes);
    }
    let start = fin(rec.get("start")).unwrap_or(0.0);
    let mut els: Vec<Arc> = Vec::new();
    let mut sta = start;
    if let Some(f) = &fa {
        let e = arc_el(f.c, f.r, pa, f.pcc, ccw, sta);
        sta += e.len;
        els.push(e);
    }
    let e = arc_el(c, rad, m0, m1, ccw, sta);
    sta += e.len;
    els.push(e);
    if let Some(f) = &fb {
        let e = arc_el(f.c, f.r, f.pcc, pb, ccw, sta);
        els.push(e);
    }
    if els.iter().any(|e| !(e.delta > 1e-9) || e.delta > std::f64::consts::PI) {
        return CurveReturn::failed(t("cret.err.flatfit", &[]), notes);
    }
    let arcs: Vec<ArcFact> = els.iter().map(|e| ArcFact { r: e.r, len: e.len, delta: e.delta, c: e.c }).collect();
    let (first_in, last_out) = (els[0].dir_in, els[els.len() - 1].dir_out);
    let turn = els.iter().fold(0.0, |s, e| s + e.delta);
    let al = Alignment::new(els.into_iter().map(Element::Arc).collect(), start, Vec::new(), Vec::new());
    let (len, end) = (al.length, al.end);
    let (z_a, z_b) = (la.z(s_a), lb.z(s_b));
    let mut errors: Vec<String> = Vec::new();
    let mut profile: Option<Profile> = None;
    let mut pv: Option<Vec<Pvi>> = None;
    let mut auto = true;
    match (z_a, z_b) {
        (Some(za), Some(zb)) => {
            let vt = js::arr(rec.get("vt"));
            let own: Vec<&Value> = vt.iter().filter(|q| q["sta"].as_f64().is_some_and(|s| s > start + 1e-6 && s < end - 1e-6)).collect();
            let cut = vt.len() - own.len();
            if cut > 0 {
                notes.push(tr!("cret.note.cut", n = cut));
            }
            let p: Vec<Pvi> = if !own.is_empty() {
                auto = false;
                let mid: Vec<Value> = own.iter().map(|q| (*q).clone()).collect();
                let mut v = vec![pvi(start, za, None)];
                v.extend(pvis_of(&mid));
                v.push(pvi(end, zb, None));
                v
            } else {
                let e_b = lb.at(s_b).dir;
                let g0 = la.grade(s_a).unwrap_or(0.0) * sign((first_in - da).cos());
                let g1 = lb.grade(s_b).unwrap_or(0.0) * sign((last_out - e_b).cos());
                let xx = if (g0 - g1).abs() > 1e-12 { (zb - za - g1 * len) / (g0 - g1) } else { f64::NAN };
                if (g0 - g1).abs() <= 1e-12 && (za + g0 * len - zb).abs() < 1e-9 {
                    vec![pvi(start, za, None), pvi(end, zb, None)]
                } else if xx > 0.1 * len && xx < 0.9 * len {
                    vec![
                        pvi(start, za, None),
                        pvi(start + xx, za + g0 * xx, Some(2.0 * min(xx, len - xx) * (1.0 - 1e-9))),
                        pvi(end, zb, None),
                    ]
                } else {
                    vec![
                        pvi(start, za, None),
                        pvi(start + len / 4.0, za + (g0 * len) / 4.0, Some((len / 2.0) * (1.0 - 1e-9))),
                        pvi(end - len / 4.0, zb - (g1 * len) / 4.0, Some((len / 2.0) * (1.0 - 1e-9))),
                        pvi(end, zb, None),
                    ]
                }
            };
            let prof = build_profile(&p);
            pv = Some(p);
            if prof.ok() {
                profile = Some(prof);
            } else {
                errors.extend(prof.errors.iter().cloned());
            }
        }
        _ => notes.push(t("cret.note.noz", &[])),
    }
    CurveReturn {
        ok: errors.is_empty(),
        errors,
        notes,
        al: Some(al),
        profile,
        pvis: pv.unwrap_or_default(),
        auto,
        length: len,
        start,
        end,
        arcs,
        side: if ccw { "L" } else { "R" },
        ends: Some((End { x: pa.x, y: pa.y, sta: s_a, z: z_a }, End { x: pb.x, y: pb.y, sta: s_b, z: z_b })),
        corner: Some((x.x, x.y)),
        facts: Some((len, turn)),
        z_range: (start, end),
    }
}
