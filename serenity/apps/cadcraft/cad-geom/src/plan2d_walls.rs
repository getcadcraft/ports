//! plan2d/walls.js (CadCraft 0.17.0): 2D smart walls, doors and windows. A wall is an ordinary block reference; its settings live
//! in the reference's extended data under `CADCRAFT_WALL` (one JSON text in strings of 200 characters). This file is the data
//! ([`clean_wall`], [`wall_data`], [`with_wall_data`], [`model`], [`canonical`]), the drawing of a wall with its joins and openings
//! ([`geometry`]), what keeps joins when walls move ([`follow_moves`], [`snap_end`], [`offset_chain`]), placing openings
//! ([`place_at`], [`fits`]) and the grips ([`wall_grips`], [`wall_grip_move`], [`wall_grip_act`], [`hold_openings`]), plus
//! `lib/walls/joinstyle.js` ([`corner_ends`], [`style_token`], [`parse_style_token`], [`next_style`]) which the corner rules use.
//!
//! Entities are the JSON objects `Doc` holds (`serde_json::Value`). Differences from the JS: a width or thickness given as a JSON
//! string is read as its number (the JS keeps the string and coerces it in every sum); the wall data of an entity is parsed each time
//! (the JS caches it by the identity of the `xd` array).

use cc_cad::js;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// The extended-data application name.
pub const APP: &str = "CADCRAFT_WALL";
pub const DOOR_STYLES: [&str; 5] = ["single", "double", "sliding", "pocket", "opening"];
pub const SWING_SHOWS: [&str; 4] = ["arc", "darc", "dline", "none"];
pub const WINDOW_STYLES: [&str; 3] = ["fixed", "casement", "sliding"];
const CHUNK: usize = 200;
const MAX_OPS: usize = 200;

/// A point.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct P {
    pub x: f64,
    pub y: f64,
}
fn pp(x: f64, y: f64) -> P {
    P { x, y }
}

// ---------------------------------------------------------------------------- joinstyle.js
/// The join styles.
pub const JOIN_STYLES: [&str; 3] = ["mitre", "butt", "square"];
/// A corner whose cut end would lie further than this many (larger) half thicknesses from the corner is too sharp: it falls back.
pub const SHARP: f64 = 4.0;

/// One wall end at a corner: the corner point, the unit direction out of the corner, half the thickness.
#[derive(Clone, Copy, Debug)]
pub struct CornerWall {
    pub p: [f64; 2],
    pub d: [f64; 2],
    pub h: f64,
}
/// Where a wall's end is cut: the end of the face on the left of `d` and on its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub left: [f64; 2],
    pub right: [f64; 2],
}
/// What [`corner_ends`] answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub a: Cut,
    pub b: Cut,
    pub style: &'static str,
}
fn v_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
fn v_sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn v_mul(a: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] * k, a[1] * k]
}
fn v_dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn v_cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn v_left(d: [f64; 2]) -> [f64; 2] {
    [-d[1], d[0]]
}
fn v_dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    js::hypot(a[0] - b[0], a[1] - b[1])
}
fn meet_v(p1: [f64; 2], d1: [f64; 2], p2: [f64; 2], d2: [f64; 2]) -> Option<[f64; 2]> {
    let c = v_cross(d1, d2);
    if c.abs() < 1e-9 {
        return None;
    }
    Some(v_add(p1, v_mul(d1, v_cross(v_sub(p2, p1), d2) / c)))
}
fn face_pt(w: &CornerWall, side: f64) -> [f64; 2] {
    v_add(w.p, v_mul(v_left(w.d), w.h * side))
}
fn square_end(w: &CornerWall) -> Cut {
    Cut { left: face_pt(w, 1.0), right: face_pt(w, -1.0) }
}
fn mitre(a: &CornerWall, b: &CornerWall, limit: f64) -> Corner {
    let mut ca = square_end(a);
    let mut cb = square_end(b);
    let cl = meet_v(ca.left, a.d, cb.right, b.d);
    let cr = meet_v(ca.right, a.d, cb.left, b.d);
    if let Some(c) = cl
        && v_dist(c, a.p) <= limit
    {
        ca.left = c;
        cb.right = c;
    }
    if let Some(c) = cr
        && v_dist(c, a.p) <= limit
    {
        ca.right = c;
        cb.left = c;
    }
    Corner { a: ca, b: cb, style: "mitre" }
}
/// `cornerEnds(A, B, { style, through, tol })`: how the two ends of a corner are cut (`through` is `"a"` or `"b"`).
pub fn corner_ends(a: &CornerWall, b: &CornerWall, style: &str, through: &str, tol: f64) -> Corner {
    let limit = SHARP * js::max(a.h, b.h) + tol;
    if style != "butt" && style != "square" {
        return mitre(a, b, limit);
    }
    let (t, s) = if through == "b" { (b, a) } else { (a, b) };
    let turn = v_cross(t.d, s.d);
    if turn.abs() < 1e-9 {
        return mitre(a, b, limit);
    }
    let side_s = if turn > 0.0 { 1.0 } else { -1.0 };
    let near = face_pt(t, side_s);
    let far = face_pt(s, side_s);
    let sl = meet_v(face_pt(s, 1.0), s.d, near, t.d);
    let sr = meet_v(face_pt(s, -1.0), s.d, near, t.d);
    let (tl, tr) = if style == "butt" {
        (meet_v(face_pt(t, 1.0), t.d, far, s.d), meet_v(face_pt(t, -1.0), t.d, far, s.d))
    } else {
        match meet_v(near, t.d, far, s.d) {
            Some(x) => {
                let at = v_add(t.p, v_mul(t.d, v_dot(v_sub(x, t.p), t.d)));
                (Some(v_add(at, v_mul(v_left(t.d), t.h))), Some(v_add(at, v_mul(v_left(t.d), -t.h))))
            }
            None => (None, None),
        }
    };
    let (Some(sl), Some(sr), Some(tl), Some(tr)) = (sl, sr, tl, tr) else { return mitre(a, b, limit) };
    if [sl, sr, tl, tr].iter().any(|q| v_dist(*q, t.p) > limit) {
        return mitre(a, b, limit);
    }
    let sc = Cut { left: sl, right: sr };
    let tc = Cut { left: tl, right: tr };
    if through == "b" {
        Corner { a: sc, b: tc, style: if style == "butt" { "butt" } else { "square" } }
    } else {
        Corner { a: tc, b: sc, style: if style == "butt" { "butt" } else { "square" } }
    }
}
/// `styleToken({ style, through })`: '' (mitre) | 'butt 1' | 'butt 2' | 'square 1' | 'square 2'.
pub fn style_token(style: &str, through: u8) -> String {
    if style == "butt" || style == "square" { format!("{} {}", style, if through == 2 { 2 } else { 1 }) } else { String::new() }
}
/// `parseStyleToken(text)` → (style, through).
pub fn parse_style_token(text: &str) -> (&'static str, u8) {
    // (?:^|\s)(butt|square)(?:\s+([12]))?(?=\s|$)
    let end_ok = |s: &str| s.chars().next().is_none_or(js::is_ws);
    let mut prev_ws = true;
    let mut i = 0usize;
    for c in text.chars() {
        if prev_ws {
            let rest = text.get(i..).unwrap_or("");
            for name in ["butt", "square"] {
                if let Some(after) = rest.strip_prefix(name) {
                    let tail = js::trim_start(after);
                    if tail.len() < after.len()
                        && let Some(d @ ('1' | '2')) = tail.chars().next()
                        && end_ok(tail.get(1..).unwrap_or(""))
                    {
                        return (if name == "butt" { "butt" } else { "square" }, if d == '2' { 2 } else { 1 });
                    }
                    if end_ok(after) {
                        return (if name == "butt" { "butt" } else { "square" }, 1);
                    }
                }
            }
        }
        prev_ws = js::is_ws(c);
        i += c.len_utf8();
    }
    ("mitre", 1)
}
/// `nextStyle(style)`: mitre → butt → square → mitre.
pub fn next_style(style: &str) -> &'static str {
    let i = JOIN_STYLES.iter().position(|s| *s == style).unwrap_or(0);
    JOIN_STYLES.get((i + 1) % JOIN_STYLES.len()).copied().unwrap_or("mitre")
}

// ---------------------------------------------------------------------------- data
/// An opening (a door or a window) in a wall; the design fields are 0 / None when not set.
#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    /// `"door"` or `"window"`
    pub k: String,
    pub st: String,
    pub at: f64,
    pub w: f64,
    /// `'s'` or `'e'`
    pub hinge: char,
    pub sw: f64,
    pub open: f64,
    pub fw: f64,
    pub fd: f64,
    pub lt: f64,
    pub sk: Option<String>,
    pub mc: f64,
    pub tr: bool,
    pub sd: f64,
}
impl Op {
    /// The object the JS keeps (the design fields only when set).
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("k".into(), json!(self.k));
        o.insert("st".into(), json!(self.st));
        o.insert("at".into(), json!(self.at));
        o.insert("w".into(), json!(self.w));
        o.insert("hinge".into(), json!(self.hinge.to_string()));
        o.insert("sw".into(), json!(self.sw));
        o.insert("open".into(), json!(self.open));
        for (k, v) in [("fw", self.fw), ("fd", self.fd), ("lt", self.lt)] {
            if v != 0.0 && !v.is_nan() {
                o.insert(k.into(), json!(v));
            }
        }
        if let Some(sk) = &self.sk {
            o.insert("sk".into(), json!(sk));
        }
        if self.mc != 0.0 {
            o.insert("mc".into(), json!(self.mc));
        }
        if self.tr {
            o.insert("tr".into(), json!(1));
        }
        if self.sd != 0.0 && !self.sd.is_nan() {
            o.insert("sd".into(), json!(self.sd));
        }
        Value::Object(o)
    }
}
fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}
/// `cleanOp(o)`
pub fn clean_op(o: &Value) -> Option<Op> {
    let obj = o.as_object()?;
    let k = match obj.get("k").and_then(Value::as_str) {
        Some("window") => "window",
        Some("door") => "door",
        _ => return None,
    };
    let at = fin(obj.get("at"))?;
    let w = js::to_number_opt(obj.get("w"));
    if !(w > 0.0) {
        return None;
    }
    let styles: &[&str] = if k == "door" { &DOOR_STYLES } else { &WINDOW_STYLES };
    let st = obj.get("st").and_then(Value::as_str).filter(|s| styles.contains(s)).unwrap_or(styles.first().copied().unwrap_or(""));
    let pos = |key: &str| fin(obj.get(key)).filter(|v| *v > 0.0).unwrap_or(0.0);
    let mut op = Op {
        k: k.into(),
        st: st.into(),
        at,
        w,
        hinge: if obj.get("hinge").and_then(Value::as_str) == Some("e") { 'e' } else { 's' },
        sw: if obj.get("sw").and_then(Value::as_f64) == Some(-1.0) { -1.0 } else { 1.0 },
        open: fin(obj.get("open")).map_or(90.0, |v| js::max(0.0, js::min(180.0, v))),
        fw: pos("fw"),
        fd: pos("fd"),
        lt: pos("lt"),
        sk: None,
        mc: 0.0,
        tr: false,
        sd: 0.0,
    };
    if let Some(sk) = obj.get("sk").and_then(Value::as_str)
        && SWING_SHOWS.contains(&sk)
        && sk != "arc"
    {
        op.sk = Some(sk.into());
    }
    if k == "window" {
        if let Some(mc) = fin(obj.get("mc"))
            && mc >= 1.0
        {
            op.mc = js::min(20.0, mc.floor());
        }
        if js::truthy(obj.get("tr")) {
            op.tr = true;
        }
        op.sd = pos("sd");
    }
    Some(op)
}

/// A recorded join.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub o: String,
    pub me: String,
    pub ot: String,
    pub k: char,
    pub st: Option<String>,
    pub th: u8,
}
impl Join {
    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("o".into(), json!(self.o));
        o.insert("me".into(), json!(self.me));
        o.insert("ot".into(), json!(self.ot));
        o.insert("k".into(), json!(self.k.to_string()));
        if let Some(st) = &self.st {
            o.insert("st".into(), json!(st));
            o.insert("th".into(), json!(self.th));
        }
        Value::Object(o)
    }
}

/// The settings of a wall (centre line `a`→`b` in the block's own coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct WallData {
    pub a: P,
    pub b: P,
    pub t: f64,
    pub f: String,
    pub ops: Vec<Op>,
    pub g: Option<String>,
    pub jn: Option<Vec<Join>>,
    pub jo: Option<String>,
    pub lj: Option<String>,
    pub h: Option<Vec<Value>>,
}
impl WallData {
    /// The JSON the extended data holds.
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("v".into(), json!(1));
        o.insert("a".into(), json!([self.a.x, self.a.y]));
        o.insert("b".into(), json!([self.b.x, self.b.y]));
        o.insert("t".into(), json!(self.t));
        o.insert("f".into(), json!(self.f));
        o.insert("ops".into(), Value::Array(self.ops.iter().map(Op::to_value).collect()));
        if let Some(g) = &self.g {
            o.insert("g".into(), json!(g));
        }
        if let Some(jn) = &self.jn {
            o.insert("jn".into(), Value::Array(jn.iter().map(Join::to_value).collect()));
        }
        if let Some(jo) = &self.jo {
            o.insert("jo".into(), json!(jo));
        }
        if let Some(lj) = &self.lj {
            o.insert("lj".into(), json!(lj));
        }
        if let Some(h) = &self.h {
            o.insert("h".into(), Value::Array(h.clone()));
        }
        Value::Object(o)
    }
}

fn valid_g(s: &str) -> bool {
    (6..=40).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
/// `cleanWall(d)`: untrusted (a file): anything that isn't a wall gives None.
pub fn clean_wall(d: &Value) -> Option<WallData> {
    let o = d.as_object()?;
    let a = o.get("a")?.as_array()?;
    let b = o.get("b")?.as_array()?;
    let t = js::to_number_opt(o.get("t"));
    if !(t > 0.0) {
        return None;
    }
    let (ax, ay, bx, by) = (fin(a.first())?, fin(a.get(1))?, fin(b.first())?, fin(b.get(1))?);
    let ops: Vec<Op> =
        o.get("ops").and_then(Value::as_array).map_or_else(Vec::new, |l| l.iter().take(MAX_OPS).filter_map(clean_op).collect());
    let mut out = WallData {
        a: pp(ax, ay),
        b: pp(bx, by),
        t,
        f: o.get("f").and_then(Value::as_str).map_or_else(String::new, |s| js::slice16(s, 64)),
        ops,
        g: None,
        jn: None,
        jo: None,
        lj: None,
        h: None,
    };
    if let Some(g) = o.get("g").and_then(Value::as_str)
        && valid_g(g)
    {
        out.g = Some(g.into());
    }
    let pos_ok = |s: Option<&str>| matches!(s, Some("start" | "end" | "mid"));
    if let Some(jn) = o.get("jn").and_then(Value::as_array) {
        let mut l = Vec::new();
        for r in jn.iter().take(64) {
            let Some(ro) = r.as_object() else { continue };
            let (Some(rid), me, ot) =
                (ro.get("o").and_then(Value::as_str), ro.get("me").and_then(Value::as_str), ro.get("ot").and_then(Value::as_str))
            else {
                continue;
            };
            if !pos_ok(me) || !pos_ok(ot) {
                continue;
            }
            let (me, ot) = (me.unwrap_or(""), ot.unwrap_or(""));
            let k = if me == "mid" && ot == "mid" {
                'X'
            } else if me == "mid" || ot == "mid" {
                'T'
            } else {
                'L'
            };
            let st = ro.get("st").and_then(Value::as_str).filter(|s| k == 'L' && (*s == "butt" || *s == "square"));
            l.push(Join {
                o: js::slice16(rid, 40),
                me: me.into(),
                ot: ot.into(),
                k,
                st: st.map(str::to_string),
                th: u8::from(js::truthy(ro.get("th"))),
            });
        }
        out.jn = Some(l);
    }
    if let Some(jo @ ("a" | "b" | "ab")) = o.get("jo").and_then(Value::as_str) {
        out.jo = Some(jo.into());
    }
    if let Some(lj @ ("l" | "r")) = o.get("lj").and_then(Value::as_str) {
        out.lj = Some(lj.into());
    }
    if let Some(h) = o.get("h").and_then(Value::as_array)
        && !h.is_empty()
    {
        out.h = Some(
            h.iter()
                .take(32)
                .filter(|x| {
                    x.as_object().is_some_and(|x| {
                        matches!(x.get("kind").and_then(Value::as_str), Some("line" | "end" | "dim"))
                            && x.get("id").is_some_and(Value::is_string)
                    })
                })
                .cloned()
                .collect(),
        );
    }
    Some(out)
}
/// `isWall(e)`
pub fn is_wall(e: &Value) -> bool {
    e.get("type").and_then(Value::as_str) == Some("insert") && e.get("xd").and_then(|x| x.get(APP)).is_some_and(Value::is_array)
}
/// `wallData(e)`: the cleaned data of a wall reference, or None.
pub fn wall_data(e: &Value) -> Option<WallData> {
    if !is_wall(e) {
        return None;
    }
    let rows = e.get("xd")?.get(APP)?.as_array()?;
    let mut text = String::new();
    for r in rows {
        let a = r.as_array()?;
        if js::to_number_opt(a.first()) == 1000.0 {
            text.push_str(&a.get(1).map_or_else(|| "undefined".to_string(), js::to_js_string));
        }
    }
    let v: Value = serde_json::from_str(&text).ok()?;
    clean_wall(&v)
}
/// `withWallData(e, data)`: the reference with its wall data set (non-ASCII as `\uXXXX`, 200 characters a string).
pub fn with_wall_data(e: &Value, data: &Value) -> Value {
    let raw = js::json_stringify(data);
    let mut text = String::new();
    for u in raw.encode_utf16() {
        if (0x20..=0x7e).contains(&u) {
            text.push(char::from(u as u8));
        } else {
            text.push_str(&format!("\\u{u:04x}"));
        }
    }
    let rows: Vec<Value> = text.as_bytes().chunks(CHUNK).map(|c| json!([1000, String::from_utf8_lossy(c)])).collect();
    let mut out = e.as_object().cloned().unwrap_or_default();
    let mut xd = e.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    xd.insert(APP.into(), Value::Array(rows));
    out.insert("xd".into(), Value::Object(xd));
    Value::Object(out)
}

/// A wall in world coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct WallModel {
    pub id: Value,
    pub a: P,
    pub b: P,
    pub t: f64,
    pub f: String,
    pub flip: bool,
    pub scale: f64,
    pub g: String,
    pub jn: Vec<Join>,
    pub jo: String,
    pub lj: String,
    pub h: Vec<Value>,
    pub ops: Vec<Op>,
}

struct Mx {
    xx: f64,
    xy: f64,
    yx: f64,
    yy: f64,
    x: f64,
    y: f64,
}
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    match v {
        None | Some(Value::Null) => d,
        Some(x) => js::to_number(x),
    }
}
fn matrix_of(e: &Value) -> Mx {
    let r = {
        let v = num_or(e.get("rot"), 0.0);
        if v == 0.0 || v.is_nan() { 0.0 } else { v }
    };
    let (c, s) = (r.cos(), r.sin());
    let sx = num_or(e.get("sx"), 1.0);
    let sy = num_or(e.get("sy"), 1.0);
    let or0 = |k: &str| {
        let v = num_or(e.get(k), 0.0);
        if v == 0.0 || v.is_nan() { 0.0 } else { v }
    };
    Mx { xx: c * sx, xy: s * sx, yx: -s * sy, yy: c * sy, x: or0("x"), y: or0("y") }
}
fn ap(m: &Mx, p: P) -> P {
    pp(m.xx * p.x + m.yx * p.y + m.x, m.xy * p.x + m.yy * p.y + m.y)
}
/// `model(e)`: the wall in world coordinates, whatever Move, Rotate, Mirror or Scale did to its reference.
pub fn model(e: &Value) -> Option<WallModel> {
    let d = wall_data(e)?;
    let m = matrix_of(e);
    let det = m.xx * m.yy - m.xy * m.yx;
    let sq = det.abs().sqrt();
    let scale = if sq == 0.0 || sq.is_nan() { 1.0 } else { sq };
    let flip = det < 0.0;
    let ops = d
        .ops
        .iter()
        .map(|o| {
            let mut x = o.clone();
            x.at = o.at * scale;
            x.w = o.w * scale;
            x.sw = if flip { -o.sw } else { o.sw };
            for q in [&mut x.fw, &mut x.fd, &mut x.lt, &mut x.sd] {
                if *q != 0.0 && !q.is_nan() {
                    *q *= scale;
                }
            }
            x
        })
        .collect();
    Some(WallModel {
        id: e.get("id").cloned().unwrap_or(Value::Null),
        a: ap(&m, d.a),
        b: ap(&m, d.b),
        t: d.t * scale,
        f: d.f,
        flip,
        scale,
        g: d.g.unwrap_or_default(),
        jn: d.jn.unwrap_or_default(),
        jo: d.jo.unwrap_or_default(),
        lj: d.lj.unwrap_or_default(),
        h: d.h.unwrap_or_default(),
        ops,
    })
}
/// `canonical(e, w)`: the reference for a wall model: no rotation or scale, placed at a; the block's local coordinates start at a.
pub fn canonical(e: &Value, w: &WallModel) -> Value {
    let data = WallData {
        a: pp(0.0, 0.0),
        b: pp(w.b.x - w.a.x, w.b.y - w.a.y),
        t: w.t,
        f: w.f.clone(),
        ops: w.ops.iter().filter_map(|o| clean_op(&o.to_value())).collect(),
        g: (!w.g.is_empty()).then(|| w.g.clone()),
        jn: (!w.jn.is_empty()).then(|| w.jn.clone()),
        jo: (!w.jo.is_empty()).then(|| w.jo.clone()),
        lj: (!w.lj.is_empty()).then(|| w.lj.clone()),
        h: (!w.h.is_empty()).then(|| w.h.clone()),
    };
    let mut o = e.as_object().cloned().unwrap_or_default();
    o.insert("x".into(), json!(w.a.x));
    o.insert("y".into(), json!(w.a.y));
    o.insert("rot".into(), json!(0));
    o.insert("sx".into(), json!(1));
    o.insert("sy".into(), json!(1));
    with_wall_data(&Value::Object(o), &data.to_value())
}

// ---------------------------------------------------------------------------- small geometry
fn sub(p: P, q: P) -> P {
    pp(p.x - q.x, p.y - q.y)
}
fn dot(p: P, q: P) -> f64 {
    p.x * q.x + p.y * q.y
}
fn cross(p: P, q: P) -> f64 {
    p.x * q.y - p.y * q.x
}
fn len_of(p: P) -> f64 {
    js::hypot(p.x, p.y)
}
fn same(p: P, q: P, tol: f64) -> bool {
    js::hypot(p.x - q.x, p.y - q.y) <= tol
}
struct Frame {
    l: f64,
    u: P,
    n: P,
    h: f64,
}
fn frame_of(a: P, b: P, t: f64) -> Frame {
    let d = sub(b, a);
    let l0 = len_of(d);
    let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
    let u = pp(d.x / l, d.y / l);
    Frame { l, u, n: pp(-u.y, u.x), h: t / 2.0 }
}
fn frame(w: &WallModel) -> Frame {
    frame_of(w.a, w.b, w.t)
}
fn tol_of(w: &WallModel) -> f64 {
    js::max(1e-7, w.t * 1e-4)
}
/// Where lines p + s·d and q + r·e meet → s along the first, or None when they run together.
fn meet(p: P, d: P, q: P, e: P) -> Option<f64> {
    let k = cross(d, e);
    if k.abs() < 1e-7 {
        return None;
    }
    Some(cross(sub(q, p), e) / k)
}
fn on_seg(a: P, f: &Frame, p: P, tol: f64) -> Option<f64> {
    let s = dot(sub(p, a), f.u);
    let off = dot(sub(p, a), f.n).abs();
    (off <= tol && s > tol && s < f.l - tol).then_some(s)
}
/// A wall's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `wallBox(w, pad)` (`boxOf`)
pub fn wall_box(w: &WallModel, pad: f64) -> WBox {
    WBox {
        x0: js::min(w.a.x, w.b.x) - w.t - pad,
        y0: js::min(w.a.y, w.b.y) - w.t - pad,
        x1: js::max(w.a.x, w.b.x) + w.t + pad,
        y1: js::max(w.a.y, w.b.y) + w.t + pad,
    }
}
/// `boxesTouch(p, q)`
pub fn boxes_touch(p: &WBox, q: &WBox) -> bool {
    p.x0 <= q.x1 && q.x0 <= p.x1 && p.y0 <= q.y1 && q.y0 <= p.y1
}

// ---------------------------------------------------------------------------- the joins and the outline
/// A segment, dashed or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub dash: bool,
}
/// An arc (counter-clockwise a0 → a1), dashed or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
    pub dash: bool,
}
/// Everything a wall draws, in world coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geom {
    pub lines: Vec<Line>,
    pub arcs: Vec<Arc>,
    /// flat x, y, x, y … rings
    pub fills: Vec<Vec<f64>>,
}
fn ln(p: P, q: P) -> Line {
    Line { x1: p.x, y1: p.y, x2: q.x, y2: q.y, dash: false }
}
/// How one end of a wall is cut: how far along each side stops (measured into the wall from the node).
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub left: f64,
    pub right: f64,
    pub cap: bool,
    pub steps: Vec<Line>,
    /// three walls or more end here
    pub hub: bool,
}

struct Arm<'a> {
    w: Option<&'a WallModel>,
    d: P,
    h: f64,
    me: bool,
}
fn nrm(d: P) -> P {
    pp(-d.y, d.x)
}
/// `endTreatment(w, f, isB, others)`
fn end_treatment(w: &WallModel, f: &Frame, is_b: bool, others: &[&WallModel]) -> End {
    let pt = if is_b { w.b } else { w.a };
    let into = if is_b { pp(-f.u.x, -f.u.y) } else { f.u };
    let tol = tol_of(w);
    let mut arms = vec![Arm { w: Some(w), d: into, h: f.h, me: true }];
    for o in others {
        if o.id == w.id {
            continue;
        }
        let g = frame(o);
        if same(o.a, pt, tol) {
            arms.push(Arm { w: Some(o), d: g.u, h: g.h, me: false });
        } else if same(o.b, pt, tol) {
            arms.push(Arm { w: Some(o), d: pp(-g.u.x, -g.u.y), h: g.h, me: false });
        }
    }
    let at = |d: P, off: f64| pp(pt.x + nrm(d).x * off, pt.y + nrm(d).y * off);
    let limit = 6.0 * js::max_of(arms.iter().map(|a| a.h));
    if arms.len() > 1 {
        arms.sort_by(|p, q| p.d.y.atan2(p.d.x).partial_cmp(&q.d.y.atan2(q.d.x)).unwrap_or(std::cmp::Ordering::Equal));
        let n = arms.len();
        let i = arms.iter().position(|a| a.me).unwrap_or(0);
        let (Some(me), Some(ccw), Some(cw)) = (arms.get(i), arms.get((i + 1) % n), arms.get((i + n - 1) % n)) else {
            return End { left: 0.0, right: 0.0, cap: true, steps: vec![], hub: false };
        };
        let side = |off: f64, other: &Arm, other_off: f64| match meet(at(me.d, off), me.d, at(other.d, other_off), other.d) {
            Some(s) if s.abs() <= limit => s,
            _ => 0.0,
        };
        // a corner of exactly two walls with a stored join style (butt, square off): the ends are cut by the shared rules
        let rec = if n == 2 {
            ccw.w.filter(|c| !c.g.is_empty()).and_then(|c| {
                w.jn.iter().find(|r| r.o == c.g && r.me == (if is_b { "end" } else { "start" }) && r.ot != "mid" && r.st.is_some())
            })
        } else {
            None
        };
        if let Some(rec) = rec {
            let c = corner_ends(
                &CornerWall { p: [pt.x, pt.y], d: [me.d.x, me.d.y], h: me.h },
                &CornerWall { p: [pt.x, pt.y], d: [ccw.d.x, ccw.d.y], h: ccw.h },
                rec.st.as_deref().unwrap_or("mitre"),
                if rec.th != 0 { "a" } else { "b" },
                tol,
            );
            if c.style != "mitre" {
                let s = |q: [f64; 2]| (q[0] - pt.x) * me.d.x + (q[1] - pt.y) * me.d.y;
                let steps = if rec.th != 0 {
                    vec![Line { x1: c.a.left[0], y1: c.a.left[1], x2: c.a.right[0], y2: c.a.right[1], dash: false }]
                } else {
                    vec![]
                };
                return End { left: s(c.a.left), right: s(c.a.right), cap: false, steps, hub: false };
            }
        }
        let left = side(me.h, ccw, -ccw.h);
        let right = side(-me.h, cw, cw.h);
        let mut steps = Vec::new();
        if n == 2 && dot(me.d, ccw.d) < -0.9999 && (me.h - ccw.h).abs() > tol && me.h > ccw.h {
            let nn = nrm(me.d);
            for s in [1.0, -1.0] {
                steps.push(Line {
                    x1: pt.x + nn.x * s * me.h,
                    y1: pt.y + nn.y * s * me.h,
                    x2: pt.x + nn.x * s * ccw.h,
                    y2: pt.y + nn.y * s * ccw.h,
                    dash: false,
                });
            }
        }
        return End { left, right, cap: false, steps, hub: n > 2 };
    }
    // a T: this end stops on the near face of the wall it lands on
    for o in others {
        if o.id == w.id {
            continue;
        }
        let g = frame(o);
        if on_seg(o.a, &g, pt, tol).is_none() {
            continue;
        }
        let facing = if dot(into, g.n) >= 0.0 { 1.0 } else { -1.0 };
        let face = pp(o.a.x + g.n.x * facing * g.h, o.a.y + g.n.y * facing * g.h);
        let side = |off: f64| match meet(at(into, off), into, face, g.u) {
            Some(s) if s.abs() <= limit => s,
            _ => 0.0,
        };
        return End { left: side(f.h), right: side(-f.h), cap: false, steps: vec![], hub: false };
    }
    End { left: 0.0, right: 0.0, cap: true, steps: vec![], hub: false }
}

/// `minus(s0, s1, gaps)`: the parts of [s0, s1] left after taking the gaps out.
fn minus(s0: f64, s1: f64, gaps: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut from = s0;
    let mut g: Vec<(f64, f64)> = gaps.iter().copied().filter(|g| g.1 > s0 && g.0 < s1).collect();
    g.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
    for (g0, g1) in g {
        if g0 > from {
            out.push((from, js::min(g0, s1)));
        }
        from = js::max(from, g1);
    }
    if from < s1 {
        out.push((from, s1));
    }
    out.into_iter().filter(|r| r.1 - r.0 > 1e-9).collect()
}

/// Where other walls land on or cross a wall, as gaps in each face: (left, right).
pub type Gaps = (Vec<(f64, f64)>, Vec<(f64, f64)>);
/// `joinGaps(w, f, others)`
fn join_gaps_of(w: &WallModel, f: &Frame, others: &[&WallModel]) -> Gaps {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let tol = tol_of(w);
    for o in others {
        if o.id == w.id {
            continue;
        }
        let g = frame(o);
        let span = |off: f64| -> Option<(f64, f64)> {
            let q = pp(w.a.x + f.n.x * off, w.a.y + f.n.y * off);
            let s0 = meet(q, f.u, pp(o.a.x + g.n.x * g.h, o.a.y + g.n.y * g.h), g.u)?;
            let s1 = meet(q, f.u, pp(o.a.x - g.n.x * g.h, o.a.y - g.n.y * g.h), g.u)?;
            Some((js::min(s0, s1), js::max(s0, s1)))
        };
        let on_a = on_seg(w.a, f, o.a, tol).is_some();
        let on_b = on_seg(w.a, f, o.b, tol).is_some();
        if on_a != on_b {
            let far = if on_a { o.b } else { o.a };
            let up = dot(sub(far, w.a), f.n) >= 0.0;
            if let Some(r) = span(if up { f.h } else { -f.h }) {
                if up { left.push(r) } else { right.push(r) }
            }
            continue;
        }
        if on_a || on_b {
            continue;
        }
        let Some(s) = meet(w.a, f.u, o.a, g.u) else { continue };
        if s <= tol || s >= f.l - tol {
            continue;
        }
        let Some(r2) = meet(o.a, g.u, w.a, f.u) else { continue };
        if r2 <= tol || r2 >= g.l - tol {
            continue;
        }
        if let Some(l) = span(f.h) {
            left.push(l);
        }
        if let Some(r) = span(-f.h) {
            right.push(r);
        }
    }
    (left, right)
}
/// `joinGaps(w, others)`: the gaps in each face of `w` where the walls in `others` land on it or cross it.
pub fn join_gaps(w: &WallModel, others: &[&WallModel]) -> Gaps {
    join_gaps_of(w, &frame(w), others)
}
/// `endTreatment(w, isB, others)` for a host that wants the end rules alone.
pub fn end_treatment_of(w: &WallModel, is_b: bool, others: &[&WallModel]) -> End {
    end_treatment(w, &frame(w), is_b, others)
}

fn dash_line(out: &mut Geom, p: P, q: P) {
    out.lines.push(Line { dash: true, ..ln(p, q) });
}
/// A leaf from hinge `h`: closed along `dc`, opening towards sw·n by `deg` degrees.
#[allow(clippy::too_many_arguments)]
fn leaf(out: &mut Geom, h: P, dc: P, n: P, sw: f64, len: f64, deg: f64, lt: f64, sk: &str) {
    let r = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (r.cos(), r.sin());
    let dir = pp(dc.x * c + n.x * sw * s, dc.y * c + n.y * sw * s);
    let tip = pp(h.x + dir.x * len, h.y + dir.y * len);
    out.lines.push(ln(h, tip));
    if lt > 0.0 {
        let pv = pp((dc.x * s - n.x * sw * c) * lt, (dc.y * s - n.y * sw * c) * lt);
        let h2 = pp(h.x + pv.x, h.y + pv.y);
        let t2 = pp(tip.x + pv.x, tip.y + pv.y);
        out.lines.push(ln(h2, t2));
        out.lines.push(ln(h, h2));
        out.lines.push(ln(tip, t2));
    }
    if deg > 0.01 && sk != "none" {
        if sk == "dline" {
            dash_line(out, pp(h.x + dc.x * len, h.y + dc.y * len), tip);
            return;
        }
        let a0 = dc.y.atan2(dc.x);
        let a1 = dir.y.atan2(dir.x);
        let ccw = cross(dc, dir) > 0.0;
        out.arcs.push(Arc { cx: h.x, cy: h.y, r: len, a0: if ccw { a0 } else { a1 }, a1: if ccw { a1 } else { a0 }, dash: sk == "darc" });
    }
}

/// The clear span of an opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub c0: f64,
    pub c1: f64,
    pub fw: f64,
    pub fd: f64,
}
/// `clearSpan(op, t)`: the frame of an opening: a rectangle of fw × fd at each jamb. Its inner edges are the clear opening.
pub fn clear_span(op: &Op, t: f64) -> Span {
    let fw = js::min(op.fw, op.w * 0.4);
    let fd = js::min(if op.fd != 0.0 && !op.fd.is_nan() { op.fd } else { t }, t);
    Span { c0: op.at - op.w / 2.0 + fw, c1: op.at + op.w / 2.0 - fw, fw, fd }
}

fn draw_opening(out: &mut Geom, w: &WallModel, f: &Frame, op: &Op) {
    let q = |s: f64, off: f64| pp(w.a.x + f.u.x * s + f.n.x * off, w.a.y + f.u.y * s + f.n.y * off);
    let l = |out: &mut Geom, s0: f64, o0: f64, s1: f64, o1: f64| out.lines.push(ln(q(s0, o0), q(s1, o1)));
    let d = |out: &mut Geom, s0: f64, o0: f64, s1: f64, o1: f64| dash_line(out, q(s0, o0), q(s1, o1));
    let (s0, s1, h) = (op.at - op.w / 2.0, op.at + op.w / 2.0, f.h);
    l(out, s0, -h, s0, h);
    l(out, s1, -h, s1, h);
    let Span { c0, c1, fw, fd } = clear_span(op, w.t);
    let cw = c1 - c0;
    let hd = fd / 2.0;
    if fw > 0.0 {
        l(out, c0, -hd, c0, hd);
        l(out, c1, -hd, c1, hd);
        if fd < w.t - 1e-9 {
            for o in [hd, -hd] {
                l(out, s0, o, c0, o);
                l(out, c1, o, s1, o);
            }
        }
    }
    let from_s = op.hinge != 'e';
    let hh = q(if from_s { c0 } else { c1 }, op.sw * h);
    let dc = if from_s { f.u } else { pp(-f.u.x, -f.u.y) };
    let lt = op.lt;
    let sk = op.sk.as_deref().unwrap_or("arc");
    if op.k == "door" {
        match op.st.as_str() {
            "single" => leaf(out, hh, dc, f.n, op.sw, cw, op.open, lt, sk),
            "double" => {
                leaf(out, q(c0, op.sw * h), f.u, f.n, op.sw, cw / 2.0, op.open, lt, sk);
                leaf(out, q(c1, op.sw * h), pp(-f.u.x, -f.u.y), f.n, op.sw, cw / 2.0, op.open, lt, sk);
            }
            "sliding" => {
                let (k, m) = (h / 4.0, op.at);
                l(out, c0, k, m + cw * 0.05, k);
                l(out, m - cw * 0.05, -k, c1, -k);
            }
            "pocket" => {
                let slide = js::max(0.0, js::min(1.0, op.open / 90.0));
                let lg = if lt > 0.0 { lt } else { js::max(w.t * 0.1, 1e-9) };
                let pd = js::max(lg, w.t * 0.35) / 2.0;
                let dir = if from_s { -1.0 } else { 1.0 };
                let p0 = if from_s { c0 } else { c1 };
                let x0 = p0 + dir * slide * cw;
                let x1 = x0 - dir * cw;
                d(out, p0, -pd, p0 + dir * cw, -pd);
                d(out, p0, pd, p0 + dir * cw, pd);
                d(out, p0 + dir * cw, -pd, p0 + dir * cw, pd);
                l(out, x0, -lg / 2.0, x1, -lg / 2.0);
                l(out, x0, lg / 2.0, x1, lg / 2.0);
                l(out, x0, -lg / 2.0, x0, lg / 2.0);
                l(out, x1, -lg / 2.0, x1, lg / 2.0);
            }
            _ => {}
        }
        return;
    }
    // windows: the sill lines on both faces, the glass inside
    l(out, s0, h, s1, h);
    l(out, s0, -h, s1, -h);
    if op.sd > 0.0 {
        let sd = op.sd;
        let ov = sd / 2.0;
        let o = op.sw * h;
        l(out, s0 - ov, o, s0 - ov, o + op.sw * sd);
        l(out, s0 - ov, o + op.sw * sd, s1 + ov, o + op.sw * sd);
        l(out, s1 + ov, o + op.sw * sd, s1 + ov, o);
    }
    if op.st == "sliding" {
        let (k, m) = (h / 4.0, op.at);
        l(out, c0, k, m + cw * 0.05, k);
        l(out, m - cw * 0.05, -k, c1, -k);
    } else {
        l(out, c0, h / 4.0, c1, h / 4.0);
        l(out, c0, -h / 4.0, c1, -h / 4.0);
        if op.st == "casement" {
            leaf(out, hh, dc, f.n, op.sw, cw, op.open, lt, sk);
        }
    }
    if op.mc > 0.0 {
        let mw = if fw > 0.0 { fw / 2.0 } else { 0.0 };
        let mut i = 1.0;
        while i <= op.mc {
            let m = c0 + cw * i / (op.mc + 1.0);
            if mw > 0.0 {
                l(out, m - mw / 2.0, -h / 4.0, m - mw / 2.0, h / 4.0);
                l(out, m + mw / 2.0, -h / 4.0, m + mw / 2.0, h / 4.0);
            } else {
                l(out, m, -h / 4.0, m, h / 4.0);
            }
            i += 1.0;
        }
    }
    if op.tr {
        d(out, c0, 0.0, c1, 0.0);
    }
}

/// `openingOf(op, L)`: the opening where it fits, or None.
pub fn opening_of(op: &Op, l: f64) -> Option<Op> {
    (op.w <= l + 1e-9).then(|| Op { at: js::min(js::max(op.at, op.w / 2.0), l - op.w / 2.0), ..op.clone() })
}

/// `geometry(w, others)`: everything the wall draws, in world coordinates; `others` = the walls it may join.
pub fn geometry(w: &WallModel, others: &[&WallModel]) -> Geom {
    let f = frame(w);
    let mut out = Geom::default();
    if len_of(sub(w.b, w.a)) < 1e-9 {
        return out;
    }
    let bw = wall_box(w, 0.0);
    let near: Vec<&WallModel> = others.iter().copied().filter(|o| o.id != w.id && boxes_touch(&bw, &wall_box(o, 0.0))).collect();
    let a = end_treatment(w, &f, false, &near);
    let b = end_treatment(w, &f, true, &near);
    let q = |s: f64, off: f64| pp(w.a.x + f.u.x * s + f.n.x * off, w.a.y + f.u.y * s + f.n.y * off);
    let (start_l, start_r) = (a.left, a.right);
    let (end_l, end_r) = (f.l - b.right, f.l - b.left);
    let ops: Vec<Op> = w.ops.iter().filter_map(|o| opening_of(o, f.l)).collect();
    let holes: Vec<(f64, f64)> = ops.iter().map(|o| (o.at - o.w / 2.0, o.at + o.w / 2.0)).collect();
    let (jl, jr) = join_gaps_of(w, &f, &near);
    for (is_left, off) in [(true, f.h), (false, -f.h)] {
        let (s, e) = if is_left { (start_l, end_l) } else { (start_r, end_r) };
        let mut gaps = holes.clone();
        gaps.extend(if is_left { jl.iter() } else { jr.iter() }.copied());
        for (s0, s1) in minus(s, e, &gaps) {
            out.lines.push(ln(q(s0, off), q(s1, off)));
        }
    }
    if a.cap {
        out.lines.push(ln(q(0.0, f.h), q(0.0, -f.h)));
    }
    if b.cap {
        out.lines.push(ln(q(f.l, f.h), q(f.l, -f.h)));
    }
    out.lines.extend(a.steps.iter().copied());
    out.lines.extend(b.steps.iter().copied());
    for o in &ops {
        draw_opening(&mut out, w, &f, o);
    }
    if !w.f.is_empty() {
        let left = minus(start_l, end_l, &holes);
        let right = minus(start_r, end_r, &holes);
        let tol = tol_of(w);
        let hub_a = a.hub && (start_l + start_r) / 2.0 > tol;
        let hub_b = b.hub && (end_l + end_r) / 2.0 < f.l - tol;
        for (l, r) in left.iter().zip(right.iter()) {
            let (p, qq, rr, s) = (q(l.0, f.h), q(l.1, f.h), q(r.1, -f.h), q(r.0, -f.h));
            let nb = (hub_b && l.1 == end_l && r.1 == end_r).then(|| q(f.l, 0.0));
            let na = (hub_a && l.0 == start_l && r.0 == start_r).then(|| q(0.0, 0.0));
            let mut ring = vec![p.x, p.y, qq.x, qq.y];
            if let Some(n) = nb {
                ring.extend([n.x, n.y]);
            }
            ring.extend([rr.x, rr.y, s.x, s.y]);
            if let Some(n) = na {
                ring.extend([n.x, n.y]);
            }
            out.fills.push(ring);
        }
    }
    out
}

// ---------------------------------------------------------------------------- walls keep their joins
/// A wall's centre line, for the functions that need no more.
#[derive(Clone, Debug, PartialEq)]
pub struct WallLine {
    pub id: Value,
    pub a: P,
    pub b: P,
    pub t: f64,
}
impl From<&WallModel> for WallLine {
    fn from(w: &WallModel) -> Self {
        WallLine { id: w.id.clone(), a: w.a, b: w.b, t: w.t }
    }
}
/// A wall that moved: world, before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub id: Value,
    pub a0: P,
    pub b0: P,
    pub a1: P,
    pub b1: P,
}
/// Are two walls joined? (the JS's `joined` callback)
pub type Joined<'a> = dyn Fn(&Value, &Value) -> bool + 'a;
/// A wall that moved: its id and its two ends.
pub type Moved = (Value, P, P);
/// `followMoves(changes, walls, joined)`: the other walls joined to moved walls follow. → (id, a, b) of each wall that moved.
pub fn follow_moves(changes: &[Change], walls: &[WallLine], joined: Option<&Joined<'_>>) -> Vec<Moved> {
    let key = |v: &Value| v.to_string();
    let mut out: Vec<Moved> = Vec::new();
    let user: HashSet<String> = changes.iter().map(|c| key(&c.id)).collect();
    // a Map keyed by id: a later wall of the same id replaces the earlier one in its place
    let mut by_id: Vec<(String, WallLine)> = Vec::new();
    for w in walls {
        match by_id.iter_mut().find(|(k, _)| *k == key(&w.id)) {
            Some(slot) => slot.1 = w.clone(),
            None => by_id.push((key(&w.id), w.clone())),
        }
    }
    let mut queue: std::collections::VecDeque<Change> = changes.iter().cloned().collect();
    let mut done_end: HashSet<String> = HashSet::new();
    let mut guard = 0;
    while let Some(c) = queue.pop_front() {
        if guard >= 5000 {
            break;
        }
        guard += 1;
        let t = by_id.iter().find(|(k, _)| *k == key(&c.id)).map(|(_, w)| w.t).filter(|t| *t != 0.0 && !t.is_nan()).unwrap_or(1.0);
        let tol = js::max(1e-7, t * 1e-4);
        let f0 = frame_of(c.a0, c.b0, 1.0);
        for xi in 0..by_id.len() {
            let Some((xk, x)) = by_id.get(xi).cloned() else { continue };
            if x.id == c.id || user.contains(&xk) {
                continue;
            }
            if let Some(j) = joined
                && !j(&c.id, &x.id)
            {
                continue;
            }
            for end in ['a', 'b'] {
                let dk = format!("{}:{}", js::to_js_string(&x.id), end);
                if done_end.contains(&dk) {
                    continue;
                }
                let Some((_, cur)) = by_id.get(xi) else { continue };
                let p = if end == 'a' { cur.a } else { cur.b };
                let mut to: Option<P> = None;
                if same(p, c.a0, tol) {
                    to = Some(c.a1);
                } else if same(p, c.b0, tol) {
                    to = Some(c.b1);
                } else if on_seg(c.a0, &f0, p, tol).is_some() {
                    let other = if end == 'a' { cur.b } else { cur.a };
                    let d = sub(p, other);
                    let g = frame_of(c.a1, c.b1, 1.0);
                    to = Some(match meet(other, d, c.a1, g.u) {
                        None => pp(p.x + (c.a1.x - c.a0.x), p.y + (c.a1.y - c.a0.y)),
                        Some(s) => pp(other.x + d.x * s, other.y + d.y * s),
                    });
                }
                let Some(to) = to else { continue };
                if same(p, to, tol * 1e-2) {
                    continue;
                }
                done_end.insert(dk);
                let (a0, b0) = (cur.a, cur.b);
                if let Some((_, xm)) = by_id.get_mut(xi) {
                    if end == 'a' {
                        xm.a = to;
                    } else {
                        xm.b = to;
                    }
                    let (na, nb) = (xm.a, xm.b);
                    match out.iter_mut().find(|(i, _, _)| *i == xm.id) {
                        Some(slot) => {
                            slot.1 = na;
                            slot.2 = nb;
                        }
                        None => out.push((xm.id.clone(), na, nb)),
                    }
                    queue.push_back(Change { id: xm.id.clone(), a0, b0, a1: na, b1: nb });
                }
            }
        }
    }
    out
}

/// `snapEnd(p, walls, reach, skip)`: an end near another wall lands exactly on it: on its end, else on its centre line.
pub fn snap_end(p: P, walls: &[WallLine], reach: f64, skip: Option<&Value>) -> P {
    let mut best: Option<P> = None;
    let mut best_d = f64::INFINITY;
    for o in walls {
        if skip.is_some_and(|s| *s == o.id) {
            continue;
        }
        let r = js::max(reach, o.t / 2.0 + 1e-9);
        for q in [o.a, o.b] {
            let d = len_of(sub(p, q));
            if d <= r && d < best_d - 1e-9 {
                best = Some(q);
                best_d = d;
            }
        }
    }
    if let Some(b) = best {
        return pp(b.x, b.y);
    }
    for o in walls {
        if skip.is_some_and(|s| *s == o.id) {
            continue;
        }
        let f = frame_of(o.a, o.b, o.t);
        let r = js::max(reach, f.h + 1e-9);
        let s = dot(sub(p, o.a), f.u);
        let off = dot(sub(p, o.a), f.n);
        if s >= 0.0 && s <= f.l && off.abs() <= r && off.abs() < best_d {
            best = Some(pp(o.a.x + f.u.x * s, o.a.y + f.u.y * s));
            best_d = off.abs();
        }
    }
    best.unwrap_or(p)
}

/// `offsetChain(pts, d, closed)`: clicked points → the centre line when the clicks run along a face (`d` = the distance to the
/// left of the direction of travel).
pub fn offset_chain(pts: &[P], d: f64, closed: bool) -> Vec<P> {
    if d == 0.0 || d.is_nan() || pts.len() < 2 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut dirs: Vec<P> = Vec::new();
    for i in 0..(if closed { n } else { n - 1 }) {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
        let q = sub(*b, *a);
        let l0 = len_of(q);
        let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
        dirs.push(pp(q.x / l, q.y / l));
    }
    pts.iter()
        .enumerate()
        .map(|(i, p)| {
            let prev = if closed { dirs.get((i + n - 1) % n) } else { i.checked_sub(1).and_then(|k| dirs.get(k)) };
            let next = dirs.get(i);
            let (Some(d0), Some(d1)) = (prev.or(next), next.or(prev)) else { return *p };
            let (n0, n1) = (pp(-d0.y, d0.x), pp(-d1.y, d1.x));
            match meet(pp(p.x + n0.x * d, p.y + n0.y * d), *d0, pp(p.x + n1.x * d, p.y + n1.y * d), *d1) {
                None => pp(p.x + n1.x * d, p.y + n1.y * d),
                Some(s) => pp(p.x + n0.x * d + d0.x * s, p.y + n0.y * d + d0.y * s),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------- placing openings
/// Where a point lies on a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: f64,
    pub side: f64,
    pub d: f64,
    pub inside: bool,
}
/// `placeAt(w, p)`: a point → where along the wall, which side of it, how far from the centre line.
pub fn place_at(w: &WallModel, p: P) -> Placed {
    let f = frame(w);
    let q = sub(p, w.a);
    let off = dot(q, f.n);
    Placed {
        at: js::max(0.0, js::min(f.l, dot(q, f.u))),
        side: if off >= 0.0 { 1.0 } else { -1.0 },
        d: off.abs(),
        inside: dot(q, f.u) >= 0.0 && dot(q, f.u) <= f.l,
    }
}
/// Why an opening does not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Yes,
    Long,
    Overlap,
    Pocket,
}
/// `fits(w, op, skip)`: does the opening fit: within the wall and clear of the wall's other openings?
pub fn fits(w: &WallModel, op: &Op, skip: Option<usize>) -> Fit {
    let f = frame(w);
    if op.w > f.l + 1e-9 {
        return Fit::Long;
    }
    let at = js::min(js::max(op.at, op.w / 2.0), f.l - op.w / 2.0);
    if op.k == "door" && op.st == "pocket" {
        let bad = if op.hinge == 'e' { at + op.w / 2.0 + op.w > f.l + 1e-9 } else { at - op.w / 2.0 - op.w < -1e-9 };
        if bad {
            return Fit::Pocket;
        }
    }
    for (i, o) in w.ops.iter().enumerate() {
        if Some(i) != skip && (o.at - at).abs() < (o.w + op.w) / 2.0 - 1e-9 {
            return Fit::Overlap;
        }
    }
    Fit::Yes
}

// ---------------------------------------------------------------------------- grips
/// A grip of a wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Grip {
    pub x: f64,
    pub y: f64,
    pub key: String,
    /// `Some("flip")` for a swing or hinge flip
    pub shape: Option<&'static str>,
    pub ux: f64,
    pub uy: f64,
    pub name: Option<&'static str>,
}
fn grip(x: f64, y: f64, key: String) -> Grip {
    Grip { x, y, key, shape: None, ux: 0.0, uy: 0.0, name: None }
}
/// `wallGrips(e, only)`: the two ends, the middle (moves the wall), each opening (slides it), each door's hinge and swing flips.
/// `only`: the openings that were picked on their own: then only their grips come with the wall's.
pub fn wall_grips(e: &Value, only: Option<&HashSet<usize>>) -> Vec<Grip> {
    let Some(w) = model(e) else { return vec![] };
    let f = frame(&w);
    let mut out = vec![
        grip(w.a.x, w.a.y, "wall:a".into()),
        grip(w.b.x, w.b.y, "wall:b".into()),
        grip((w.a.x + w.b.x) / 2.0, (w.a.y + w.b.y) / 2.0, "wall:mid".into()),
    ];
    for (i, o) in w.ops.iter().enumerate() {
        if only.is_some_and(|s| !s.is_empty() && !s.contains(&i)) {
            continue;
        }
        let c = pp(w.a.x + f.u.x * o.at, w.a.y + f.u.y * o.at);
        out.push(grip(c.x, c.y, format!("wall:op:{i}")));
        let pocket = o.k == "door" && o.st == "pocket";
        let swings = (o.k == "door" && (o.st == "single" || o.st == "double")) || (o.k == "window" && o.st == "casement");
        if !swings && !pocket {
            continue;
        }
        let dd = f.h + js::max(o.w * 0.2, f.h);
        if !pocket {
            out.push(Grip {
                shape: Some("flip"),
                ux: f.n.x,
                uy: f.n.y,
                name: Some("swing"),
                ..grip(c.x + f.n.x * dd, c.y + f.n.y * dd, format!("wall:swing:{i}"))
            });
        }
        if o.st != "double" {
            out.push(Grip {
                shape: Some("flip"),
                ux: f.u.x,
                uy: f.u.y,
                name: Some("hinge"),
                ..grip(c.x + f.u.x * o.w * 0.35 - f.n.x * dd, c.y + f.u.y * o.w * 0.35 - f.n.y * dd, format!("wall:hinge:{i}"))
            });
        }
    }
    out
}

/// `holdOpenings(w0, w1, keep)`: a pure stretch of a wall (same direction and thickness, another length): every opening not in
/// `keep` stays where it was in the drawing. → the new ops, or None when nothing needs to change.
pub fn hold_openings(w0: &WallModel, w1: &WallModel, keep: Option<&HashSet<usize>>) -> Option<Vec<Op>> {
    if w1.ops.is_empty() || w0.ops.len() != w1.ops.len() {
        return None;
    }
    let (f0, f1) = (frame(w0), frame(w1));
    let tol = js::max(1e-7, w1.t * 1e-6);
    if (f0.l - f1.l).abs() < tol || (w0.t - w1.t).abs() > tol || dot(f0.u, f1.u) < 1.0 - 1e-9 {
        return None;
    }
    let mut changed = false;
    let ops: Vec<Op> = w1
        .ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            if keep.is_some_and(|k| k.contains(&i)) {
                return o.clone();
            }
            let Some(o0) = w0.ops.get(i) else { return o.clone() };
            let p = pp(w0.a.x + f0.u.x * o0.at, w0.a.y + f0.u.y * o0.at);
            let mut at = dot(sub(p, w1.a), f1.u);
            if o.w <= f1.l {
                at = js::min(js::max(at, o.w / 2.0), f1.l - o.w / 2.0);
            }
            if (at - o.at).abs() < 1e-12 {
                return o.clone();
            }
            changed = true;
            Op { at, ..o.clone() }
        })
        .collect();
    changed.then_some(ops)
}

fn parse_key(key: &str, kind: &str) -> Option<usize> {
    let d = key.strip_prefix("wall:")?.strip_prefix(kind)?.strip_prefix(':')?;
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    d.parse::<usize>().ok()
}
/// `wallGripMove(e, key, to)`: a drag on a grip → the reference with the wall changed.
pub fn wall_grip_move(e: &Value, key: &str, to: P) -> Value {
    let Some(w) = model(e) else { return e.clone() };
    match key {
        "wall:a" => return canonical(e, &WallModel { a: to, ..w }),
        "wall:b" => return canonical(e, &WallModel { b: to, ..w }),
        "wall:mid" => {
            let (mx, my) = ((w.a.x + w.b.x) / 2.0, (w.a.y + w.b.y) / 2.0);
            let (dx, dy) = (to.x - mx, to.y - my);
            let (a, b) = (pp(w.a.x + dx, w.a.y + dy), pp(w.b.x + dx, w.b.y + dy));
            return canonical(e, &WallModel { a, b, ..w });
        }
        _ => {}
    }
    if let Some(i) = parse_key(key, "op")
        && let Some(op) = w.ops.get(i)
    {
        let f = frame(&w);
        let at = js::max(op.w / 2.0, js::min(f.l - op.w / 2.0, dot(sub(to, w.a), f.u)));
        let mut ops = w.ops.clone();
        let moved = Op { at, ..op.clone() };
        if let Some(slot) = ops.get_mut(i) {
            *slot = moved.clone();
        }
        return if fits(&w, &moved, Some(i)) == Fit::Yes { canonical(e, &WallModel { ops, ..w }) } else { e.clone() };
    }
    e.clone()
}
/// `wallGripAct(e, key)`: a click on a flip grip.
pub fn wall_grip_act(e: &Value, key: &str) -> Option<Value> {
    let w = model(e)?;
    let (kind, i) = if let Some(i) = parse_key(key, "swing") { ("swing", i) } else { ("hinge", parse_key(key, "hinge")?) };
    let mut ops = w.ops.clone();
    let o = ops.get_mut(i)?;
    if kind == "swing" {
        o.sw = -o.sw;
    } else {
        o.hinge = if o.hinge == 'e' { 's' } else { 'e' };
    }
    Some(canonical(e, &WallModel { ops, ..w }))
}
