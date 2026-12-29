//! pulley.js (0.17.0): the Printed hardware pulley's data, DOM-free: its tables and defaults, the toothed groove and the Curved tooth chain,
//! the belt length and drive, the geometry derived from the fields, the refusals of its sizes and its read-outs. The solid (pulley-mesh.js) is
//! in `hardware_mesh`. Features are JSON objects as in the JS. Message pairs are `[key, values?]` arrays.

use crate::js;
use crate::jv;
use serde_json::{Value, json};

pub const PULLEY_GROOVES: [&str; 3] = ["v", "round", "teeth"];
pub const PULLEY_FORMS: [&str; 3] = ["round", "flat", "curved"];
pub const PULLEY_TEETH_MIN: f64 = 10.0;
pub const PULLEY_TEETH_MAX: f64 = 200.0;
pub const PULLEY_CENTRES: [&str; 2] = ["bore", "bearing"];
pub const PULLEY_COLLARS: [&str; 3] = ["none", "one", "both"];
pub const PULLEY_NUMBERS: [&str; 25] = [
    "splineRoot",
    "vTop",
    "vAngle",
    "grooveDepth",
    "ropeD",
    "seatD",
    "seatW",
    "lipW",
    "seatFit",
    "collarD",
    "collarH",
    "beltTeeth",
    "beltPitch",
    "toothR",
    "grooveBottomW",
    "toothAngle",
    "pitchOffset",
    "toothFit",
    "mateTeeth",
    "centreDist",
    "beltT",
    "mateBore",
    "curveR",
    "flankR",
    "tipR",
];
pub const PULLEY_DRIVE_FITS: [&str; 2] = ["typed", "belt"];
pub const PULLEY_BELT_FORMS: [&str; 2] = ["teeth", "plain"];
pub const PULLEY_FIELDS: [&str; 37] = [
    "od",
    "width",
    "vTop",
    "vAngle",
    "ropeD",
    "grooveDepth",
    "bore",
    "flat",
    "clearance",
    "boreTurn",
    "splines",
    "splineRoot",
    "hubOd",
    "hubLen",
    "setH",
    "setD",
    "seatD",
    "seatW",
    "seatFit",
    "lipW",
    "collarD",
    "collarH",
    "wall",
    "beltTeeth",
    "beltPitch",
    "toothR",
    "curveR",
    "flankR",
    "tipR",
    "grooveBottomW",
    "toothAngle",
    "pitchOffset",
    "toothFit",
    "mateTeeth",
    "centreDist",
    "beltT",
    "mateBore",
];
pub const PULLEY_PROFILE_KEYS: [&str; 6] = ["beltPitch", "grooveDepth", "curveR", "flankR", "tipR", "pitchOffset"];
pub const PULLEY_PROFILES_CHECKED: bool = false;
/// `CURVE_JOIN`.
pub const CURVE_JOIN: f64 = -5.0 * std::f64::consts::PI / 180.0;

/// `PULLEY_TEETH` as the JS object.
pub fn pulley_teeth() -> Value {
    json!({"min": PULLEY_TEETH_MIN, "max": PULLEY_TEETH_MAX})
}
/// `PULLEY_DEFAULTS`.
pub fn pulley_defaults() -> Value {
    json!({"od": 40, "width": 10, "groove": "v", "vTop": 6, "vAngle": 40, "grooveDepth": 6, "ropeD": 4, "centre": "bore", "bore": 8, "flat": 7, "clearance": 0.1,
        "splines": 25, "splineRoot": 7.2, "shaft": "round", "setScrew": "none", "setH": 4, "setD": 3, "hubOd": 16, "hubLen": 8, "seatD": 22, "seatW": 7, "lipW": 1.5,
        "seatFit": 0, "collar": "none", "collarD": 20, "collarH": 1, "beltTeeth": 20, "beltPitch": 2, "toothForm": "round", "toothR": 0.6, "grooveBottomW": 0.8,
        "toothAngle": 40, "pitchOffset": 0.25, "toothFit": 0.1, "mateTeeth": 0, "centreDist": 60, "beltT": 1.5, "mateBore": 5, "driveFit": "typed", "beltForm": "teeth"})
}
/// `PULLEY_PROFILES[name]`.
pub fn pulley_profile(name: &str) -> Option<Value> {
    match name {
        "c2" => Some(json!({"beltPitch": 2, "grooveDepth": 0.75, "curveR": 0.555, "flankR": 1.0, "tipR": 0.15, "pitchOffset": 0.254})),
        "c3" => Some(json!({"beltPitch": 3, "grooveDepth": 1.14, "curveR": 0.85, "flankR": 1.52, "tipR": 0.25, "pitchOffset": 0.381})),
        _ => None,
    }
}
/// `PULLEY_CURVE_DEFAULTS`.
pub fn pulley_curve_defaults() -> Value {
    json!({"profile": "c2", "curveR": 0.555, "flankR": 1.0, "tipR": 0.15})
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    jv::s(v, k)
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn r6(x: f64) -> Value {
    jv::num(js::prec_num(x, 6))
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn or0(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x }
}
fn set(g: &mut Value, k: &str, x: f64) {
    jv::set(g, k, jv::num(x));
}
fn with(f: &Value, pairs: Vec<(&str, Value)>) -> Value {
    let mut g = f.clone();
    for (k, v) in pairs {
        jv::set(&mut g, k, v);
    }
    g
}

/// `profileOf(f)`: which ready profile the numbers equal ('c2', 'c3'), else 'typed'.
pub fn profile_of(f: &Value) -> &'static str {
    for name in ["c2", "c3"] {
        if let Some(p) = pulley_profile(name) {
            if PULLEY_PROFILE_KEYS.iter().all(|k| js::abs(n(f, k) - n(&p, k)) < 1e-9) {
                return if name == "c2" { "c2" } else { "c3" };
            }
        }
    }
    "typed"
}
/// `pulleyProfileSet(g, name)`.
pub fn pulley_profile_set(g: &mut Value, name: &str) {
    jv::set(g, "profile", json!(name));
    if let Some(p) = pulley_profile(name) {
        if let Some(o) = p.as_object() {
            for (k, v) in o {
                jv::set(g, k, v.clone());
            }
        }
    }
}
/// `pulleyFormSwitch(g, v)`.
pub fn pulley_form_switch(g: &mut Value, v: &str) {
    jv::set(g, "toothForm", json!(v));
    if v == "curved" {
        if g.get("curveR").is_none() {
            pulley_profile_set(g, "c2");
        } else {
            let p = profile_of(g);
            jv::set(g, "profile", json!(p));
        }
    } else {
        for k in ["curveR", "flankR", "tipR", "profile"] {
            jv::del(g, k);
        }
    }
}
/// `pulleyGrooveSwitch(g, v)`.
pub fn pulley_groove_switch(g: &mut Value, v: &str) {
    let was = s(g, "groove").to_string();
    jv::set(g, "groove", json!(v));
    if (was == "teeth") == (v == "teeth") {
        return;
    }
    let d = pulley_defaults();
    let sv = json!({"grooveDepth": 0.8, "bore": 5, "flat": 4.5, "hubOd": 10, "collarD": 16});
    let (from, to) = if v == "teeth" { (&d, &sv) } else { (&sv, &d) };
    set(g, "grooveDepth", n(to, "grooveDepth"));
    if n(g, "bore") == n(from, "bore") && n(g, "flat") == n(from, "flat") {
        set(g, "bore", n(to, "bore"));
        set(g, "flat", n(to, "flat"));
    }
    for k in ["hubOd", "collarD"] {
        if n(g, k) == n(from, k) {
            set(g, k, n(to, k));
        }
    }
}

/// `pulleyShows(f, k)`: whether Properties lists a pulley field now.
pub fn pulley_shows(f: &Value, k: &str) -> bool {
    let bore = s(f, "centre") != "bearing";
    let teeth = s(f, "groove") == "teeth";
    let form = s(f, "toothForm");
    let mate = n(f, "mateTeeth") > 0.0;
    match k {
        "od" => !teeth,
        "vTop" | "vAngle" => s(f, "groove") != "round" && !teeth,
        "ropeD" => s(f, "groove") == "round",
        "beltTeeth" | "beltPitch" | "pitchOffset" | "toothFit" | "mateTeeth" => teeth,
        "toothR" => teeth && form != "flat" && form != "curved",
        "curveR" | "flankR" | "tipR" => teeth && form == "curved",
        "grooveBottomW" | "toothAngle" => teeth && form == "flat",
        "centreDist" => teeth && mate,
        "beltT" | "mateBore" => teeth && mate && jv::is_true(f.get("drive")),
        "bore" | "clearance" | "hubOd" | "hubLen" => bore,
        "flat" => bore && s(f, "shaft") == "d",
        "splines" | "splineRoot" => bore && s(f, "shaft") == "spline",
        "boreTurn" => bore && s(f, "shaft") != "round",
        "setH" => bore && s(f, "setScrew") != "none",
        "setD" => bore && s(f, "setScrew") == "typed",
        "seatD" | "seatW" | "seatFit" | "lipW" => !bore,
        "collarD" | "collarH" => s(f, "collar") != "none",
        _ => true,
    }
}

/// One arc of the Curved chain.
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
}
impl Arc {
    fn value(&self) -> Value {
        json!({"cx": self.cx, "cy": self.cy, "r": self.r, "a0": self.a0, "a1": self.a1})
    }
}
/// `curveChain`'s answer.
#[derive(Clone, Debug)]
pub struct Chain {
    pub arcs: Vec<Arc>,
    pub u: f64,
    pub v: f64,
    pub cv: f64,
    pub half: f64,
}
/// `arcArea(cx, cy, r, a0, a1)`.
pub fn arc_area(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> f64 {
    0.5 * (r * r * (a1 - a0) + r * cx * (js::sin(a1) - js::sin(a0)) - r * cy * (js::cos(a1) - js::cos(a0)))
}

/// `curveChain(Ro, f, depth)`: `Err(why)` is `{ ok: false, why }` ('shallow' | 'reach').
pub fn curve_chain(ro: f64, f: &Value, depth: Option<f64>) -> Result<Chain, &'static str> {
    let depth = depth.unwrap_or_else(|| n(f, "grooveDepth"));
    let fit = n(f, "toothFit");
    let (rb, rf, rt) = (n(f, "curveR") + fit, n(f, "flankR") - fit, n(f, "tipR"));
    let cv = ro - depth + n(f, "curveR");
    let sc = n(f, "curveR") + n(f, "flankR");
    let cu = sc * js::cos(CURVE_JOIN);
    let cy = cv + sc * js::sin(CURVE_JOIN);
    let floor = cv - rb;
    if !(rb > 0.0 && rf > rt && rf > 0.0 && cv > 0.0 && floor > 0.0) {
        return Err("shallow");
    }
    let a = ro - rt;
    let b = rf - rt;
    let d = js::hypot2(cu, cy);
    if !(d <= a + b + 1e-12 && d >= js::abs(a - b) - 1e-12) {
        return Err(if depth - n(f, "curveR") > 0.0 { "reach" } else { "shallow" });
    }
    let x = (a * a - b * b + d * d) / (2.0 * d);
    let h = js::sqrt(js::max(0.0, a * a - x * x));
    let (ex, ey) = (cu / d, cy / d);
    let c1 = [x * ex - h * ey, x * ey + h * ex];
    let c2 = [x * ex + h * ey, x * ey - h * ex];
    let c3 = if c1[0] < c2[0] { c1 } else { c2 };
    let nl = js::hypot2(c3[0] - cu, c3[1] - cy);
    let dir = if nl > 0.0 { [(c3[0] - cu) / nl, (c3[1] - cy) / nl] } else { [-1.0, 0.0] };
    let q = [cu + dir[0] * rf, cy + dir[1] * rf];
    let aq = js::atan2(dir[1], dir[0]);
    if !(aq > 0.0 && aq <= std::f64::consts::PI + CURVE_JOIN + 1e-9 && c3[1] > 0.0) {
        return Err(if aq > 0.0 { "reach" } else { "shallow" });
    }
    let hc = js::hypot2(c3[0], c3[1]);
    let sp = if rt > 0.0 { [c3[0] * ro / hc, c3[1] * ro / hc] } else { q };
    let as_ = js::atan2(c3[1], c3[0]);
    let mut arcs = vec![
        Arc { cx: 0.0, cy: cv, r: rb, a0: -std::f64::consts::PI / 2.0, a1: CURVE_JOIN },
        Arc { cx: cu, cy, r: rf, a0: std::f64::consts::PI + CURVE_JOIN, a1: aq },
    ];
    if rt > 0.0 {
        arcs.push(Arc { cx: c3[0], cy: c3[1], r: rt, a0: aq, a1: as_ });
    }
    let ph = js::atan2(sp[1], sp[0]);
    if !(sp[0] > rb - 1e-9 && ph < std::f64::consts::PI / 2.0) {
        return Err("reach");
    }
    let mut half = 0.0;
    for a in &arcs {
        half += arc_area(a.cx, a.cy, a.r, a.a0, a.a1);
    }
    half += arc_area(0.0, 0.0, ro, ph, std::f64::consts::PI / 2.0);
    Ok(Chain { arcs, u: sp[0], v: sp[1], cv, half })
}

/// `curveChain` as the JS object.
pub fn curve_chain_value(ro: f64, f: &Value, depth: Option<f64>) -> Value {
    match curve_chain(ro, f, depth) {
        Err(why) => json!({"ok": false, "why": why}),
        Ok(c) => {
            json!({"ok": true, "arcs": c.arcs.iter().map(Arc::value).collect::<Vec<_>>(), "u": nv(c.u), "v": nv(c.v), "cv": nv(c.cv), "half": nv(c.half)})
        }
    }
}

/// `curveDepthRange(f)`: `{ min, max }` or none.
pub fn curve_depth_range(f: &Value) -> Option<(f64, f64)> {
    let ro = (n(f, "beltTeeth") * n(f, "beltPitch") / std::f64::consts::PI) / 2.0 - n(f, "pitchOffset");
    let ok = |d: f64| curve_chain(ro, f, Some(d)).is_ok();
    let lo0 = n(f, "curveR") * 0.5;
    let hi0 = n(f, "curveR") + 2.0 * n(f, "flankR") + 1.0;
    let steps = 600;
    let at = |i: i32| lo0 + (hi0 - lo0) * f64::from(i) / f64::from(steps);
    let (mut first, mut last) = (-1, -1);
    for i in 0..=steps {
        if ok(at(i)) {
            if first < 0 {
                first = i;
            }
            last = i;
        }
    }
    if first < 0 {
        return None;
    }
    let edge = |mut bad: f64, mut good: f64| {
        for _ in 0..60 {
            let m = (bad + good) / 2.0;
            if ok(m) {
                good = m;
            } else {
                bad = m;
            }
        }
        good
    };
    Some((
        if first == 0 { at(0) } else { edge(at(first - 1), at(first)) },
        if last == steps { at(steps) } else { edge(at(last + 1), at(last)) },
    ))
}

/// `toothGroove(f)`'s answer (the fields it always carries; `chain` for the Curved form).
#[derive(Clone, Debug)]
pub struct Groove {
    pub pitch_d: f64,
    pub od: f64,
    pub depth: f64,
    pub floor: f64,
    pub u: f64,
    pub v: f64,
    pub beta: f64,
    pub area: f64,
    pub r: f64,
    pub cv: f64,
    pub chain: Option<Chain>,
}
impl Groove {
    pub fn value(&self) -> Value {
        let mut o = json!({"pitchD": nv(self.pitch_d), "od": nv(self.od), "depth": nv(self.depth), "floor": nv(self.floor), "u": nv(self.u), "v": nv(self.v),
            "beta": nv(self.beta), "area": nv(self.area), "r": nv(self.r), "cv": nv(self.cv)});
        if let Some(c) = &self.chain {
            jv::set(&mut o, "ok", json!(true));
            jv::set(&mut o, "arcs", Value::Array(c.arcs.iter().map(Arc::value).collect()));
            jv::set(&mut o, "half", nv(c.half));
        }
        o
    }
}

/// `toothGroove(f)`.
pub fn tooth_groove(f: &Value) -> Groove {
    let nt = n(f, "beltTeeth");
    let pitch_d = nt * n(f, "beltPitch") / std::f64::consts::PI;
    let od = pitch_d - 2.0 * n(f, "pitchOffset");
    let ro = od / 2.0;
    let depth = n(f, "grooveDepth") + n(f, "toothFit");
    let floor = ro - depth;
    let mut out = Groove {
        pitch_d,
        od,
        depth,
        floor,
        u: f64::NAN,
        v: f64::NAN,
        beta: std::f64::consts::PI,
        area: f64::NAN,
        r: f64::NAN,
        cv: f64::NAN,
        chain: None,
    };
    if !(ro > 0.0 && floor > 0.0) {
        return out;
    }
    let cap = |u: f64| ro * ro * js::asin(js::min(1.0, u / ro)) - u * js::sqrt(js::max(0.0, ro * ro - u * u));
    let (u, v, body);
    let form = s(f, "toothForm");
    if form == "curved" {
        let Ok(ch) = curve_chain(ro, f, None) else { return out };
        out.u = ch.u;
        out.v = ch.v;
        out.cv = ch.cv;
        out.beta = js::atan2(ch.u, ch.v);
        out.area = ch.half * 2.0;
        out.chain = Some(ch);
        return out;
    }
    if form == "flat" {
        let a = n(f, "grooveBottomW") / 2.0 + n(f, "toothFit");
        let tn = js::tan(n(f, "toothAngle") * std::f64::consts::PI / 360.0);
        let c = a * a + floor * floor - ro * ro;
        if !(c < 0.0) {
            return out;
        }
        let aa = 1.0 + tn * tn;
        let b = a * tn + floor;
        let ss = (-b + js::sqrt(b * b - aa * c)) / aa;
        u = a + ss * tn;
        v = floor + ss;
        body = (a + u) * ss;
    } else {
        let r = n(f, "toothR") + n(f, "toothFit");
        let cv = floor + r;
        out.r = r;
        out.cv = cv;
        if !(r < ro) {
            return out;
        }
        let straight = js::sqrt(ro * ro - r * r);
        if straight >= cv {
            u = r;
            v = straight;
            body = std::f64::consts::PI * r * r / 2.0 + 2.0 * r * (v - cv);
        } else {
            v = (ro * ro - r * r + cv * cv) / (2.0 * cv);
            u = js::sqrt(js::max(0.0, ro * ro - v * v));
            body = r * r * js::acos(js::max(-1.0, js::min(1.0, (cv - v) / r))) - (cv - v) * u;
        }
    }
    out.u = u;
    out.v = v;
    out.beta = js::atan2(u, v);
    out.area = body + cap(u);
    out
}

/// `beltLength(r1, r2, C)`.
pub fn belt_length(r1: f64, r2: f64, c: f64) -> f64 {
    let dr = js::abs(r2 - r1);
    2.0 * js::sqrt(c * c - dr * dr) + std::f64::consts::PI * (r1 + r2) + 2.0 * dr * js::asin(dr / c)
}

/// `beltFacts(f)`: null, `{ why }`, or `{ length, beltTeeth, centre }`.
pub fn belt_facts(f: &Value) -> Value {
    let m = n(f, "mateTeeth");
    let p = n(f, "beltPitch");
    if !(m > 0.0) {
        return Value::Null;
    }
    if !(js::is_integer(m) && m >= PULLEY_TEETH_MIN && m <= PULLEY_TEETH_MAX) {
        return json!({"why": "mate"});
    }
    let r1 = n(f, "beltTeeth") * p / (2.0 * std::f64::consts::PI);
    let r2 = m * p / (2.0 * std::f64::consts::PI);
    let least = r1 + r2;
    let c = n(f, "centreDist");
    if !(c > least) {
        return json!({"why": "close", "least": nv(least)});
    }
    let length = belt_length(r1, r2, c);
    let shortest = belt_length(r1, r2, least);
    let mut teeth = js::round(length / p);
    if teeth * p < shortest {
        teeth = (shortest / p).floor() + 1.0;
    }
    let (mut lo, mut hi) = (least, teeth * p / 2.0 + 1.0);
    for _ in 0..100 {
        let mid = (lo + hi) / 2.0;
        if belt_length(r1, r2, mid) < teeth * p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    json!({"length": nv(length), "beltTeeth": nv(teeth), "centre": nv((lo + hi) / 2.0)})
}

/// `driveFacts(f)`: null or `{ centre, n, length, toothed, why }`.
pub fn drive_facts(f: &Value) -> Value {
    if !jv::is_true(f.get("drive")) {
        return Value::Null;
    }
    let b = belt_facts(f);
    if b.is_null() || b.get("why").is_some() {
        return Value::Null;
    }
    let p = n(f, "beltPitch");
    let plain = s(f, "beltForm") == "plain";
    if s(f, "driveFit") == "belt" {
        return json!({"centre": nv(n(&b, "centre")), "n": nv(n(&b, "beltTeeth")), "length": nv(n(&b, "beltTeeth") * p), "toothed": !plain, "why": ""});
    }
    let len = n(&b, "length");
    let whole = js::abs(len / p - js::round(len / p)) < 1e-6;
    let want = !plain;
    json!({"centre": nv(n(f, "centreDist")), "n": nv(js::round(len / p)), "length": nv(len), "toothed": want && whole, "why": if want && !whole { "typed" } else { "" }})
}

/// `matePulley(f)`.
pub fn mate_pulley(f: &Value) -> Value {
    let t1 = tooth_groove(f);
    let t2 = tooth_groove(&with(f, vec![("beltTeeth", nv(n(f, "mateTeeth")))]));
    let none = s(f, "collar") == "none";
    let over = if none { 0.0 } else { n(f, "collarD") - t1.od };
    with(
        f,
        vec![
            ("beltTeeth", nv(n(f, "mateTeeth"))),
            ("bore", nv(n(f, "mateBore"))),
            ("shaft", json!("round")),
            ("flat", nv(n(f, "mateBore") - 0.5)),
            ("hubLen", json!(0)),
            ("setScrew", json!("none")),
            ("drive", json!(false)),
            ("mateTeeth", json!(0)),
            ("boreTurn", json!(0)),
            ("collarD", if none { nv(n(f, "collarD")) } else { nv(t2.od + over) }),
        ],
    )
}

/// `pulleyGeometry(f, screws)`; `tap(name)` is `screws[name].tap` (none for an unknown screw).
pub fn pulley_geometry(f: &Value, tap: &dyn Fn(&str) -> Option<f64>) -> Value {
    let teeth = s(f, "groove") == "teeth";
    let t = if teeth { Some(tooth_groove(f)) } else { None };
    let od = t.as_ref().map_or(n(f, "od"), |t| t.od);
    let r = od / 2.0;
    let d = t.as_ref().map_or(n(f, "grooveDepth"), |t| t.depth);
    let round = s(f, "groove") == "round";
    let bearing = s(f, "centre") == "bearing";
    let mouth = match &t {
        Some(t) => 2.0 * t.u,
        None => {
            if round {
                n(f, "ropeD")
            } else {
                n(f, "vTop")
            }
        }
    };
    let bot_w = if teeth {
        if s(f, "toothForm") == "flat" { n(f, "grooveBottomW") + 2.0 * n(f, "toothFit") } else { 0.0 }
    } else if round {
        0.0
    } else {
        n(f, "vTop") - 2.0 * d * js::tan(n(f, "vAngle") * std::f64::consts::PI / 360.0)
    };
    let br = if s(f, "shaft") == "hex" {
        (n(f, "bore") + 2.0 * n(f, "clearance")) / js::sqrt(3.0)
    } else {
        n(f, "bore") / 2.0 + n(f, "clearance")
    };
    let seat_r = n(f, "seatD") / 2.0 + n(f, "seatFit");
    let inner = if bearing { seat_r } else { br };
    let z0 = if s(f, "collar") == "both" { n(f, "collarH") } else { 0.0 };
    let z_top = z0 + n(f, "width");
    let hub = if !bearing && n(f, "hubLen") > 0.0 { n(f, "hubLen") } else { 0.0 };
    let collar_top = if s(f, "collar") == "none" { 0.0 } else { n(f, "collarH") };
    let height = z_top + js::max(hub, collar_top);
    let set_d = if bearing || s(f, "setScrew") == "none" {
        0.0
    } else if s(f, "setScrew") == "typed" {
        n(f, "setD")
    } else {
        tap(s(f, "screw")).unwrap_or(f64::NAN)
    };
    let mut o = json!({"od": nv(od), "R": nv(r), "depth": nv(d), "mouth": nv(mouth), "botW": nv(bot_w), "bottomR": nv(r - d), "bR": nv(br), "seatR": nv(seat_r),
        "inner": nv(inner), "z0": nv(z0), "zTop": nv(z_top), "zc": nv(z0 + n(f, "width") / 2.0), "hub": nv(hub), "collarTop": nv(collar_top), "height": nv(height),
        "setD": nv(set_d), "wallLeft": nv(r - d - inner), "lip": nv(if bearing { height - n(f, "seatW") } else { 0.0 }),
        "lipHoleR": nv(if bearing { seat_r - n(f, "lipW") } else { 0.0 })});
    jv::set(&mut o, "teethGroove", t.map_or(Value::Null, |t| t.value()));
    o
}

fn pair(key: &str, vals: Option<Value>) -> Option<Value> {
    Some(match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    })
}

/// `pulleyProblem(f, pos, nn, screws, shafts, screwModes)`: `[message key, values]` when the sizes cannot make a pulley, else none.
pub fn pulley_problem(f: &Value, tap: &dyn Fn(&str) -> Option<f64>, shafts: &[&str], screw_modes: &[&str]) -> Option<Value> {
    let kind = || pair("hardware.err.kind", None);
    let positive = || pair("hardware.err.positive", None);
    if !PULLEY_GROOVES.contains(&s(f, "groove")) || !PULLEY_CENTRES.contains(&s(f, "centre")) || !PULLEY_COLLARS.contains(&s(f, "collar")) {
        return kind();
    }
    let teeth = s(f, "groove") == "teeth";
    if !((teeth || pos(n(f, "od"))) && pos(n(f, "width")) && pos(n(f, "grooveDepth"))) {
        return positive();
    }
    let round = s(f, "groove") == "round";
    let bearing = s(f, "centre") == "bearing";
    let wall = n(f, "wall");
    if teeth {
        let flat = s(f, "toothForm") == "flat";
        let curved = s(f, "toothForm") == "curved";
        if !PULLEY_FORMS.contains(&s(f, "toothForm")) {
            return kind();
        }
        let bt = n(f, "beltTeeth");
        if !(js::is_integer(bt) && bt >= PULLEY_TEETH_MIN && bt <= PULLEY_TEETH_MAX) {
            return pair("hardware.err.pulley_teeth", Some(pulley_teeth()));
        }
        let form_ok = if curved {
            pos(n(f, "curveR")) && pos(n(f, "flankR")) && nn(n(f, "tipR"))
        } else if flat {
            pos(n(f, "grooveBottomW"))
        } else {
            pos(n(f, "toothR"))
        };
        if !(pos(n(f, "beltPitch")) && nn(n(f, "pitchOffset")) && nn(n(f, "toothFit")) && form_ok) {
            return positive();
        }
        if flat && !(n(f, "toothAngle") >= 0.0 && n(f, "toothAngle") <= 60.0) {
            return pair("hardware.err.pulley_tooth_angle", None);
        }
        let pitch_d = bt * n(f, "beltPitch") / std::f64::consts::PI;
        if !(pitch_d - 2.0 * n(f, "pitchOffset") > 0.0) {
            return pair("hardware.err.pulley_no_od", Some(json!({"pitch": r6(pitch_d), "max": r6(pitch_d / 2.0)})));
        }
        if curved {
            let fit = n(f, "toothFit");
            if !(n(f, "flankR") > n(f, "curveR") && n(f, "flankR") > fit) {
                return pair("hardware.err.pulley_curve_flank", Some(json!({"min": r6(js::max(n(f, "curveR"), fit))})));
            }
            let room = n(f, "grooveDepth") - n(f, "curveR");
            if !(room > 0.0) {
                return pair(
                    "hardware.err.pulley_curve_shallow",
                    Some(json!({"min": r6(n(f, "curveR")), "depth": r6(n(f, "grooveDepth"))})),
                );
            }
            if !(n(f, "tipR") < n(f, "flankR") - 1e-12 && n(f, "tipR") < room) {
                return pair("hardware.err.pulley_curve_tip", Some(json!({"max": r6(js::min(n(f, "flankR"), room))})));
            }
            if curve_chain(pitch_d / 2.0 - n(f, "pitchOffset"), f, None).is_err() {
                let Some((rmin, rmax)) = curve_depth_range(f) else { return pair("hardware.err.pulley_curve_none", None) };
                return if n(f, "grooveDepth") < rmin {
                    pair("hardware.err.pulley_curve_shallow", Some(json!({"min": r6(rmin), "depth": r6(n(f, "grooveDepth"))})))
                } else {
                    pair("hardware.err.pulley_curve_reach", Some(json!({"max": r6(rmax), "depth": r6(n(f, "grooveDepth"))})))
                };
            }
        }
    } else {
        if if round { !pos(n(f, "ropeD")) } else { !(pos(n(f, "vTop")) && n(f, "vAngle").is_finite()) } {
            return positive();
        }
        if !round && !(n(f, "vAngle") >= 10.0 && n(f, "vAngle") <= 150.0) {
            return pair("hardware.err.pulley_angle", None);
        }
    }
    if bearing {
        if !(pos(n(f, "seatD")) && pos(n(f, "seatW")) && pos(n(f, "lipW")) && nn(n(f, "seatFit"))) {
            return positive();
        }
    } else {
        if !shafts.contains(&s(f, "shaft")) || !screw_modes.contains(&s(f, "setScrew")) {
            return kind();
        }
        if !(pos(n(f, "bore")) && nn(n(f, "clearance")) && nn(n(f, "hubLen")) && (n(f, "hubLen") == 0.0 || pos(n(f, "hubOd")))) {
            return positive();
        }
        let shaft = s(f, "shaft");
        let sp = n(f, "splines");
        if shaft == "spline" && !(js::is_integer(sp) && sp >= 4.0 && sp <= 60.0) {
            return pair("gear.err.spline_count", None);
        }
        if shaft == "spline" && !(n(f, "splineRoot") > n(f, "bore") / 2.0 && n(f, "splineRoot") < n(f, "bore")) {
            return pair("gear.err.spline_root", None);
        }
        if shaft != "round" && !(js::abs(or0(n(f, "boreTurn"))) <= 360.0) {
            return pair("gear.err.bore_turn", None);
        }
        if shaft == "d" && !(n(f, "flat") < n(f, "bore") - 1e-9 && n(f, "flat") >= n(f, "bore") / 2.0 - 1e-9) {
            return pair("hardware.err.knob_flat", Some(json!({"min": r6(n(f, "bore") / 2.0), "max": r6(n(f, "bore"))})));
        }
    }
    if s(f, "collar") != "none" && !(pos(n(f, "collarD")) && pos(n(f, "collarH"))) {
        return positive();
    }
    let g = pulley_geometry(f, tap);
    let (gr, god, gwl, ginner) = (n(&g, "R"), n(&g, "od"), n(&g, "wallLeft"), n(&g, "inner"));
    if teeth {
        let room = gr - ginner - wall;
        if gwl < wall - 1e-9 {
            return pair(
                if bearing { "hardware.err.pulley_teeth_wall_seat" } else { "hardware.err.pulley_teeth_wall_bore" },
                Some(
                    json!({"depth": r6(n(&g, "depth")), "od": r6(god), "have": r6(js::max(gwl, 0.0)), "wall": r6(wall), "max": r6(js::max(room - n(f, "toothFit"), 0.0))}),
                ),
            );
        }
        let t = &g["teethGroove"];
        let pitch = 2.0 * std::f64::consts::PI * gr / n(f, "beltTeeth");
        if !(n(t, "beta") < std::f64::consts::PI / n(f, "beltTeeth") - 1e-9) {
            let wide = if n(t, "u").is_finite() {
                2.0 * n(t, "beta") * gr
            } else if s(f, "toothForm") == "curved" {
                2.0 * (n(f, "curveR") + n(f, "toothFit"))
            } else if s(f, "toothForm") == "flat" {
                n(f, "grooveBottomW") + 2.0 * n(f, "toothFit")
            } else {
                2.0 * (n(f, "toothR") + n(f, "toothFit"))
            };
            return pair("hardware.err.pulley_teeth_wide", Some(json!({"groove": r6(wide), "pitch": r6(pitch)})));
        }
    }
    if !teeth && gwl < wall - 1e-9 {
        return pair(
            if bearing { "hardware.err.pulley_wall_seat" } else { "hardware.err.pulley_wall_bore" },
            Some(
                json!({"depth": r6(n(f, "grooveDepth")), "od": r6(n(f, "od")), "have": r6(js::max(gwl, 0.0)), "wall": r6(wall), "max": r6(js::max(gr - ginner - wall, 0.0))}),
            ),
        );
    }
    let mouth = n(&g, "mouth");
    if !teeth && mouth > n(f, "width") - 2.0 * wall + 1e-9 {
        return pair(
            "hardware.err.pulley_groove_wide",
            Some(json!({"groove": r6(mouth), "width": r6(n(f, "width")), "wall": r6(wall), "min": r6(mouth + 2.0 * wall)})),
        );
    }
    if teeth {
        if s(f, "collar") != "none" && !(n(f, "collarD") > god + 1e-9) {
            return pair("hardware.err.pulley_flange_small", Some(json!({"od": r6(god), "min": r6((((god + 1.0) * 10.0).ceil()) / 10.0)})));
        }
    } else if round {
        if n(f, "grooveDepth") < n(f, "ropeD") / 2.0 - 1e-9 {
            return pair("hardware.err.pulley_round_shallow", Some(json!({"min": r6(n(f, "ropeD") / 2.0)})));
        }
    } else if n(&g, "botW") < -1e-9 {
        return pair(
            "hardware.err.pulley_v_cross",
            Some(
                json!({"angle": r6(n(f, "vAngle")), "top": r6(n(f, "vTop")), "max": r6(n(f, "vTop") / 2.0 / js::tan(n(f, "vAngle") * std::f64::consts::PI / 360.0))}),
            ),
        );
    }
    if s(f, "collar") != "none" {
        if !teeth && n(f, "collarD") > n(f, "od") + 1e-9 {
            return pair("hardware.err.pulley_collar_big", Some(json!({"max": r6(n(f, "od"))})));
        }
        if n(f, "collarD") / 2.0 - ginner < wall - 1e-9 {
            return pair("hardware.err.pulley_collar_small", Some(json!({"min": r6(2.0 * (ginner + wall))})));
        }
        if n(&g, "hub") > 0.0 && n(f, "collarD") <= n(f, "hubOd") + 1e-9 {
            return pair("hardware.err.pulley_collar_hub", Some(json!({"hub": r6(n(f, "hubOd"))})));
        }
    }
    if bearing {
        if n(&g, "lipHoleR") <= 1e-9 {
            return pair("hardware.err.pulley_lip_wide", Some(json!({"max": r6(n(&g, "seatR"))})));
        }
        if n(&g, "lip") < wall - 1e-9 {
            return pair(
                "hardware.err.pulley_lip_thin",
                Some(json!({"have": r6(js::max(n(&g, "lip"), 0.0)), "wall": r6(wall), "max": r6(js::max(n(&g, "height") - wall, 0.0))})),
            );
        }
        return None;
    }
    let hub = n(&g, "hub");
    if hub > 0.0 {
        if n(f, "hubOd") > god + 1e-9 {
            return pair("hardware.err.pulley_hub_big", Some(json!({"max": r6(god)})));
        }
        if n(f, "hubOd") / 2.0 - n(&g, "bR") < wall - 1e-9 {
            return pair("hardware.err.pulley_hub_thin", Some(json!({"min": r6(2.0 * (n(&g, "bR") + wall))})));
        }
    }
    if s(f, "setScrew") != "none" {
        let set_d = n(&g, "setD");
        if !(set_d > 0.0) {
            return positive();
        }
        if !(hub > 0.0) {
            return pair("hardware.err.pulley_set_nohub", None);
        }
        let low = n(&g, "collarTop") + set_d / 2.0;
        let high = hub - set_d / 2.0;
        if !n(f, "setH").is_finite() || high < low - 1e-9 {
            return pair("hardware.err.pulley_set_room", Some(json!({"min": r6(n(&g, "collarTop") + set_d)})));
        }
        if n(f, "setH") < low - 1e-9 || n(f, "setH") > high + 1e-9 {
            return pair("hardware.err.pulley_set_high", Some(json!({"min": r6(low), "max": r6(high)})));
        }
    }
    if jv::is_true(f.get("drive")) && teeth {
        if let Some(b) = drive_problem(f, tap, shafts, screw_modes) {
            return Some(b);
        }
    }
    None
}

fn drive_problem(f: &Value, tap: &dyn Fn(&str) -> Option<f64>, shafts: &[&str], screw_modes: &[&str]) -> Option<Value> {
    let fit = f.get("driveFit").and_then(Value::as_str).unwrap_or(if f.get("driveFit").is_none_or(Value::is_null) { "typed" } else { "" });
    let form = f.get("beltForm").and_then(Value::as_str).unwrap_or(if f.get("beltForm").is_none_or(Value::is_null) { "teeth" } else { "" });
    if !PULLEY_DRIVE_FITS.contains(&fit) || !PULLEY_BELT_FORMS.contains(&form) {
        return pair("hardware.err.kind", None);
    }
    let m = n(f, "mateTeeth");
    if !(js::is_integer(m) && m >= PULLEY_TEETH_MIN && m <= PULLEY_TEETH_MAX) {
        return pair("hardware.err.pulley_drive_mate", Some(json!({"min": PULLEY_TEETH_MIN, "max": PULLEY_TEETH_MAX})));
    }
    if !(pos(n(f, "beltT")) && pos(n(f, "mateBore")) && pos(n(f, "centreDist"))) {
        return pair("hardware.err.positive", None);
    }
    let wall = n(f, "wall");
    if n(f, "beltT") < wall - 1e-9 {
        return pair("hardware.err.pulley_drive_thin", Some(json!({"have": r6(n(f, "beltT")), "wall": r6(wall)})));
    }
    let eff = n(f, "width") - 2.0 * n(f, "toothFit");
    if !(eff >= wall - 1e-9) {
        return pair("hardware.err.pulley_drive_narrow", Some(json!({"have": r6(eff), "wall": r6(wall), "fit": r6(n(f, "toothFit"))})));
    }
    let g1 = pulley_geometry(f, &|_| None);
    let g2 = pulley_geometry(&with(f, vec![("beltTeeth", nv(m))]), &|_| None);
    let least = n(&g1, "R") + n(&g2, "R") + 2.0 * n(f, "beltT");
    let fa = drive_facts(f);
    let c = if fa.is_null() { n(f, "centreDist") } else { n(&fa, "centre") };
    if !(c >= least - 1e-9) {
        return pair("hardware.err.pulley_drive_close", Some(json!({"least": r6(least), "have": r6(c), "t": r6(n(f, "beltT"))})));
    }
    let p2 = mate_pulley(f);
    if let Some(bad) = pulley_problem(&p2, tap, shafts, screw_modes) {
        return pair("hardware.err.pulley_drive_second", Some(json!({"why": bad})));
    }
    if s(f, "collar") != "none" && !(c > n(&p2, "collarD") / 2.0 + n(f, "collarD") / 2.0 - 1e-9) {
        return pair("hardware.err.pulley_drive_flanges", Some(json!({"least": r6(n(f, "collarD") / 2.0 + n(&p2, "collarD") / 2.0)})));
    }
    None
}

/// `pulleyFacts(f, screws)`: the geometry and `volume`, `bottomD`.
pub fn pulley_facts(f: &Value, tap: &dyn Fn(&str) -> Option<f64>) -> Value {
    let mut g = pulley_geometry(f, tap);
    let (r, d) = (n(&g, "R"), n(&g, "depth"));
    let p = std::f64::consts::PI;
    let width = n(f, "width");
    let groove = if s(f, "groove") == "teeth" {
        n(f, "beltTeeth") * n(&g["teethGroove"], "area") * width
    } else if s(f, "groove") == "round" {
        let rr = n(f, "ropeD") / 2.0;
        let h = d - rr;
        let rc = r - h;
        2.0 * p * (r - h / 2.0) * (2.0 * rr * h) + 2.0 * p * (rc - 4.0 * rr / (3.0 * p)) * (p * rr * rr / 2.0)
    } else {
        let (a, b) = (n(f, "vTop"), n(&g, "botW"));
        let area = d * (a + b) / 2.0;
        let depth_c = d * (a + 2.0 * b) / (3.0 * (a + b));
        2.0 * p * (r - depth_c) * area
    };
    let mut v = p * r * r * width - groove;
    let collar = s(f, "collar");
    let hub = n(&g, "hub");
    if collar != "none" {
        v += (if collar == "both" { 2.0 } else { 1.0 }) * p * n(f, "collarD") * n(f, "collarD") / 4.0 * n(f, "collarH");
    }
    if hub > 0.0 {
        v += p * n(f, "hubOd") * n(f, "hubOd") / 4.0 * hub
            - if collar != "none" { p * n(f, "hubOd") * n(f, "hubOd") / 4.0 * js::min(n(f, "collarH"), hub) } else { 0.0 };
    }
    let (seat_r, lip_r, lip, height, br) = (n(&g, "seatR"), n(&g, "lipHoleR"), n(&g, "lip"), n(&g, "height"), n(&g, "bR"));
    if s(f, "centre") == "bearing" {
        v -= p * seat_r.powi(2) * n(f, "seatW") + p * lip_r.powi(2) * lip;
    } else {
        let mut area = p * br * br;
        match s(f, "shaft") {
            "hex" => area = js::sqrt(3.0) / 2.0 * (n(f, "bore") + 2.0 * n(f, "clearance")).powi(2),
            "spline" => {
                area =
                    n(f, "splines") * br * (n(f, "splineRoot") / 2.0 + n(f, "clearance")) * js::sin(std::f64::consts::PI / n(f, "splines"))
            }
            "d" => {
                let x = -n(f, "bore") / 2.0 + n(f, "flat");
                area -= br * br * js::acos(js::min(1.0, x / br)) - x * js::sqrt(js::max(0.0, br * br - x * x));
            }
            _ => {}
        }
        v -= area * height;
    }
    jv::set(&mut g, "volume", nv(if s(f, "setScrew") != "none" && s(f, "centre") == "bore" { f64::NAN } else { v }));
    let bd = 2.0 * n(&g, "bottomR");
    jv::set(&mut g, "bottomD", nv(bd));
    g
}

/// `pulleyTurnOf(f)`: the turn that applies to a pulley's bore (degrees).
pub fn pulley_turn_of(f: &Value) -> f64 {
    if s(f, "centre") == "bearing" || s(f, "shaft") == "round" || !n(f, "boreTurn").is_finite() { 0.0 } else { n(f, "boreTurn") }
}
/// `pulleyTurned(f)`.
pub fn pulley_turned(f: &Value) -> bool {
    s(f, "type") == "hardware" && s(f, "kind") == "pulley" && pulley_turn_of(f) != 0.0
}
fn pulleys(part: &Value) -> impl Iterator<Item = &Value> {
    jv::arr(part.get("features")).iter().filter(|f| s(f, "type") == "hardware" && s(f, "kind") == "pulley")
}
/// `usesPulley(part)`.
pub fn uses_pulley(part: &Value) -> bool {
    pulleys(part).next().is_some()
}
/// `usesBeltDrive(part)`.
pub fn uses_belt_drive(part: &Value) -> bool {
    pulleys(part).any(|f| jv::is_true(f.get("drive")))
}
/// `usesPulleyTeeth(part)`.
pub fn uses_pulley_teeth(part: &Value) -> bool {
    pulleys(part).any(|f| s(f, "groove") == "teeth")
}
