//! landscape/hardscape.js (0.17.0): the Landscape workspace's hardscape: paving, paths, walls, kerbs, ramps and steps that
//! follow the ground. Every object is worked out again from the ground surface it is given. Lengths are in project units,
//! slopes in %. The ground is `elev(x, y)` (the surface's `elevationAt(x, y, 1e-6)`), none when there is no surface.
//!
//! Also here, because they stand beside it: `meanGround` and `planeZ` (landscape/grade.js), `offsetLine` and `inside`
//! (landscape/planting.js) and `cleanLink` (landscape/links.js), each as the JS has it.

use serde_json::{Map, Value, json};

use crate::geo::{P2, P3};
use crate::i18n::{F, t};
use crate::js::{self, JsMath, arr, fin, truthy};

/// The ground: `surface.elevationAt(x, y, 1e-6)`, or none when the project has no surface.
pub type Elev<'a> = Option<&'a dyn Fn(f64, f64) -> Option<f64>>;

pub const HARD_KINDS: [&str; 6] = ["paving", "path", "wall", "kerb", "ramp", "steps"];
pub const NEW_KINDS: [&str; 6] = ["bond3", "basketweave", "ashlar", "flagstone", "setts", "hexagon"];
pub const PATTERNS: [&str; 10] =
    ["none", "grid", "stretcher", "herringbone", "bond3", "basketweave", "ashlar", "flagstone", "setts", "hexagon"];

fn finv(v: Option<&Value>) -> Option<f64> {
    fin(v)
}
pub(crate) fn str_n(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    };
    js::slice16(&js::strip_controls(&s, " "), n)
}
#[allow(non_snake_case)]
pub(crate) fn XY(q: Option<&Value>) -> Option<P2> {
    let q = q.filter(|v| truthy(Some(v)))?;
    let (x, y) = (fin(q.get("x"))?, fin(q.get("y"))?);
    if x.abs() < 1e9 && y.abs() < 1e9 { Some(P2 { x, y }) } else { None }
}
fn pos(v: Option<&Value>, d: f64, max: f64, min: f64) -> f64 {
    match finv(v) {
        Some(x) if x > min && x <= max => x,
        _ => d,
    }
}
fn nz(v: Option<&Value>) -> Value {
    match finv(v) {
        Some(x) if x.abs() < 1e6 => js::jnum(x),
        _ => Value::Null,
    }
}
fn between(v: Option<&Value>, lo: f64, hi: f64, hi_incl: bool, d: f64) -> f64 {
    match finv(v) {
        Some(x) if x >= lo && (if hi_incl { x <= hi } else { x < hi }) => x,
        _ => d,
    }
}
fn num(v: &Value, k: &str) -> f64 {
    js::number(v.get(k))
}
fn pj(p: &P2) -> Value {
    json!({ "x": p.x, "y": p.y })
}
fn pv(v: &[P2]) -> Value {
    Value::Array(v.iter().map(pj).collect())
}
fn pj3(p: &P3) -> Value {
    json!({ "x": p.x, "y": p.y, "z": p.z })
}
fn pts_v(v: Option<&Value>) -> Vec<P2> {
    arr(v).iter().map(|p| P2 { x: js::numf(p.get("x")), y: js::numf(p.get("y")) }).collect()
}

/// `hardDefaults(units)`.
pub fn hard_defaults(units: &str) -> Value {
    let m = units == "m";
    let l = |mv: f64, fv: f64| js::jnum(if m { mv } else { fv });
    json!({
        "paving": { "edge": l(0.15, 0.5), "pattern": { "kind": "stretcher", "w": l(0.1, 0.33), "l": l(0.2, 0.66), "joint": l(0.005, 0.016), "angle": 0 },
            "layers": [{ "name": t("ls.h.l.pavers", &[]), "thickness": l(0.06, 0.2) }, { "name": t("ls.h.l.bedding", &[]), "thickness": l(0.03, 0.1) }, { "name": t("ls.h.l.base", &[]), "thickness": l(0.15, 0.5) }] },
        "path": { "width": l(1.2, 4.0), "crossfall": 2, "edge": l(0.05, 0.17), "maxGrade": 5, "layers": [{ "name": t("ls.h.l.gravel", &[]), "thickness": l(0.05, 0.17) }, { "name": t("ls.h.l.base", &[]), "thickness": l(0.1, 0.33) }] },
        "wall": { "thickness": l(0.3, 1.0), "height": l(0.9, 3.0), "batter": 0, "footing": { "width": l(0.6, 2.0), "depth": l(0.45, 1.5), "step": l(0.15, 0.5) }, "coping": { "overhang": l(0.03, 0.1), "thickness": l(0.05, 0.17) }, "drain": l(0.3, 1.0), "engineerFrom": l(1.2, 4.0) },
        "kerb": { "width": l(0.125, 0.5), "upstand": l(0.1, 0.33), "depth": l(0.25, 0.83) },
        "ramp": { "width": l(1.2, 4.0), "maxGrade": 8.33, "landingEvery": l(0.75, 2.5), "landing": l(1.5, 5.0), "widthMin": l(0.9, 3.0) },
        "steps": { "width": l(1.2, 4.0), "riserMax": l(0.17, 0.583), "goingMin": l(0.3, 1.0), "maxRisers": 12, "landing": l(1.2, 4.0), "comfort": l(0.63, 2.083) },
    })
}
fn dn(d: &Value, path: &[&str]) -> f64 {
    let mut v = Some(d);
    for k in path {
        v = v.and_then(|x| x.get(*k));
    }
    js::number(v)
}

fn clean_layers(a: Option<&Value>, d: &Value) -> Value {
    let Some(list) = a.and_then(Value::as_array) else { return d.clone() };
    let out: Vec<Value> = list
        .iter()
        .take(8)
        .filter(|l| truthy(Some(l)) && finv(l.get("thickness")).is_some_and(|t| t > 0.0 && t < 100.0))
        .map(|l| {
            let name = str_n(l.get("name"), 60);
            json!({ "name": if name.is_empty() { "\u{2014}".to_string() } else { name }, "thickness": l.get("thickness").cloned().unwrap_or(Value::Null) })
        })
        .collect();
    if out.is_empty() { d.clone() } else { Value::Array(out) }
}

/// `cleanLink(raw)` (landscape/links.js): a link to the line an object was made from, or none.
pub fn clean_link(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let fp = |v: Option<&Value>| -> Option<String> {
        let s = js::string_or_empty(v);
        (s.len() == 8 && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))).then_some(s)
    };
    let ids = |s: &str| !s.is_empty() && s.chars().count() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
    let hex = |s: &str| !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c));
    let as_ = if raw.get("as").and_then(Value::as_str) == Some("outline") { "outline" } else { "line" };
    let at = fp(raw.get("at")).unwrap_or_default();
    let src = raw.get("src").and_then(Value::as_str);
    if src == Some("feature") && ids(&js::string_or_empty(raw.get("feature"))) {
        return Some(json!({ "src": "feature", "as": as_, "at": at, "feature": js::string_or_empty(raw.get("feature")) }));
    }
    let gis = raw.get("gis").filter(|g| truthy(Some(g)));
    if src == Some("gis")
        && let Some(g) = gis
        && ids(&js::string_or_empty(g.get("layer")))
        && let Some(i) = g.get("i").and_then(Value::as_f64).filter(|i| i.fract() == 0.0 && *i >= 0.0)
    {
        let h = js::upper(&js::string_or_empty(g.get("handle")));
        let mut o = Map::new();
        o.insert("layer".into(), json!(js::string_or_empty(g.get("layer"))));
        o.insert("i".into(), js::jnum(i));
        if hex(&h) {
            o.insert("handle".into(), json!(h));
        }
        o.insert("fp".into(), json!(fp(g.get("fp")).unwrap_or_else(|| at.clone())));
        return Some(json!({ "src": "gis", "as": as_, "at": at, "gis": Value::Object(o) }));
    }
    if src == Some("member") && ids(&js::string_or_empty(raw.get("member"))) {
        let h = js::upper(&js::string_or_empty(raw.get("handle")));
        if hex(&h) {
            return Some(json!({ "src": "member", "as": as_, "at": at, "member": js::string_or_empty(raw.get("member")), "handle": h }));
        }
    }
    None
}

/// `cleanHardscape(list, units)` (untrusted).
pub fn clean_hardscape(list: Option<&Value>, units: &str) -> Vec<Value> {
    let d = hard_defaults(units);
    let mut out = Vec::new();
    let Some(list) = list.and_then(Value::as_array) else { return out };
    for h in list.iter().take(2000) {
        let kind = h.get("kind").and_then(Value::as_str).unwrap_or("");
        if !h.is_object() || !HARD_KINDS.contains(&kind) {
            continue;
        }
        let id = js::string_of(h.get("id"));
        let idb = id.as_bytes();
        if !(idb.len() >= 2 && idb.len() <= 17 && idb[0] == b'l' && idb[1..].iter().all(u8::is_ascii_digit)) {
            continue;
        }
        let closed = kind == "paving";
        let pts: Vec<P2> = arr(h.get("pts")).iter().take(5000).filter_map(|q| XY(Some(q))).collect();
        if pts.len() < if closed { 3 } else { 2 } {
            continue;
        }
        let lk = clean_link(h.get("link"));
        let name = str_n(h.get("name"), 120);
        let mut base = Map::new();
        base.insert("id".into(), json!(id));
        base.insert("kind".into(), json!(kind));
        base.insert("name".into(), json!(if name.is_empty() { t(&format!("ls.h.k.{kind}"), &[]) } else { name }));
        base.insert("pts".into(), Value::Array(pts.iter().map(pj).collect()));
        if let Some(lk) = lk {
            base.insert("link".into(), lk);
        }
        let mut put = |m: &mut Map<String, Value>, k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        let grade_not_false = h.get("grade") != Some(&Value::Bool(false));
        let n = |x: f64| js::jnum(x);
        match kind {
            "paving" => {
                let empty = json!({});
                let f = h.get("falls").filter(|f| f.is_object()).unwrap_or(&empty);
                let fm = f.get("mode").and_then(Value::as_str).filter(|m| ["none", "cross", "drain"].contains(m)).unwrap_or("none");
                let drain = XY(f.get("drain"));
                let mode = if fm == "drain" && drain.is_none() { "none" } else { fm };
                let dir = match finv(f.get("dir")) {
                    Some(x) => js::jnum(((x % 360.0) + 360.0) % 360.0),
                    None => json!(0),
                };
                let falls = json!({ "mode": mode, "pct": n(pos(f.get("pct"), 1.5, 50.0, 0.0)), "dir": dir, "drain": drain.as_ref().map_or(Value::Null, pj) });
                let p = h.get("pattern").filter(|p| p.is_object()).unwrap_or(&empty);
                let pk = p.get("kind").and_then(Value::as_str).filter(|k| PATTERNS.contains(k));
                let angle = finv(p.get("angle")).map_or(json!(0), |a| js::jnum(a % 360.0));
                let mut m = base.clone();
                put(&mut m, "level", nz(h.get("level")));
                put(&mut m, "falls", falls);
                put(&mut m, "edge", n(between(h.get("edge"), 0.0, 100.0, false, dn(&d, &["paving", "edge"]))));
                put(
                    &mut m,
                    "pattern",
                    json!({
                    "kind": pk.unwrap_or("stretcher"),
                    "w": n(pos(p.get("w"), dn(&d, &["paving", "pattern", "w"]), 100.0, 0.0)),
                    "l": n(pos(p.get("l"), dn(&d, &["paving", "pattern", "l"]), 100.0, 0.0)),
                    "joint": n(between(p.get("joint"), 0.0, 10.0, false, dn(&d, &["paving", "pattern", "joint"]))),
                    "angle": angle }),
                );
                put(&mut m, "layers", clean_layers(h.get("layers"), &d["paving"]["layers"]));
                put(&mut m, "grade", json!(grade_not_false));
                out.push(Value::Object(m));
            }
            "path" => {
                let mut m = base.clone();
                put(&mut m, "width", n(pos(h.get("width"), dn(&d, &["path", "width"]), 1000.0, 0.0)));
                put(&mut m, "crossfall", n(between(h.get("crossfall"), 0.0, 50.0, true, dn(&d, &["path", "crossfall"]))));
                put(&mut m, "edge", n(between(h.get("edge"), 0.0, 100.0, false, dn(&d, &["path", "edge"]))));
                put(&mut m, "layers", clean_layers(h.get("layers"), &d["path"]["layers"]));
                put(&mut m, "maxGrade", n(pos(h.get("maxGrade"), dn(&d, &["path", "maxGrade"]), 100.0, 0.0)));
                put(&mut m, "grade", json!(grade_not_false));
                out.push(Value::Object(m));
            }
            "wall" => {
                let empty = json!({});
                let fo = h.get("footing").filter(|v| truthy(Some(v))).unwrap_or(&empty);
                let co = h.get("coping").filter(|v| truthy(Some(v))).unwrap_or(&empty);
                let free = h.get("wall").and_then(Value::as_str) == Some("freestanding");
                let mut m = base.clone();
                put(&mut m, "wall", json!(if free { "freestanding" } else { "retaining" }));
                put(&mut m, "thickness", n(pos(h.get("thickness"), dn(&d, &["wall", "thickness"]), 100.0, 0.0)));
                put(&mut m, "top", nz(h.get("top")));
                put(&mut m, "height", n(pos(h.get("height"), dn(&d, &["wall", "height"]), 1000.0, 0.0)));
                put(&mut m, "batter", n(between(h.get("batter"), 0.0, 45.0, false, 0.0)));
                put(
                    &mut m,
                    "footing",
                    json!({
                    "width": n(pos(fo.get("width"), dn(&d, &["wall", "footing", "width"]), 100.0, 0.0)),
                    "depth": n(pos(fo.get("depth"), dn(&d, &["wall", "footing", "depth"]), 100.0, 0.0)),
                    "step": n(pos(fo.get("step"), dn(&d, &["wall", "footing", "step"]), 100.0, 0.0)) }),
                );
                put(
                    &mut m,
                    "coping",
                    json!({
                    "overhang": n(between(co.get("overhang"), 0.0, 10.0, false, dn(&d, &["wall", "coping", "overhang"]))),
                    "thickness": n(between(co.get("thickness"), 0.0, 10.0, false, dn(&d, &["wall", "coping", "thickness"]))) }),
                );
                put(&mut m, "drain", n(between(h.get("drain"), 0.0, 100.0, false, dn(&d, &["wall", "drain"]))));
                let mat = str_n(h.get("material"), 60);
                put(&mut m, "material", json!(if mat.is_empty() { t("ls.h.m.wall", &[]) } else { mat }));
                if h.get("retain") == Some(&Value::Bool(true)) {
                    put(&mut m, "retain", json!(true));
                }
                if !free && h.get("grade") == Some(&Value::Bool(true)) {
                    put(&mut m, "grade", json!(true));
                }
                put(&mut m, "foot", nz(h.get("foot")));
                out.push(Value::Object(m));
            }
            "kerb" => {
                let mut m = base.clone();
                put(&mut m, "width", n(pos(h.get("width"), dn(&d, &["kerb", "width"]), 10.0, 0.0)));
                put(&mut m, "upstand", n(between(h.get("upstand"), 0.0, 10.0, false, dn(&d, &["kerb", "upstand"]))));
                put(&mut m, "depth", n(pos(h.get("depth"), dn(&d, &["kerb", "depth"]), 10.0, 0.0)));
                out.push(Value::Object(m));
            }
            "ramp" => {
                let mut m = base.clone();
                if h.get("grade") == Some(&Value::Bool(true)) {
                    put(&mut m, "grade", json!(true));
                }
                put(&mut m, "width", n(pos(h.get("width"), dn(&d, &["ramp", "width"]), 100.0, 0.0)));
                put(&mut m, "zStart", nz(h.get("zStart")));
                put(&mut m, "zEnd", nz(h.get("zEnd")));
                put(&mut m, "maxGrade", n(pos(h.get("maxGrade"), dn(&d, &["ramp", "maxGrade"]), 100.0, 0.0)));
                put(&mut m, "landingEvery", n(pos(h.get("landingEvery"), dn(&d, &["ramp", "landingEvery"]), 100.0, 0.0)));
                put(&mut m, "landing", n(pos(h.get("landing"), dn(&d, &["ramp", "landing"]), 100.0, 0.0)));
                out.push(Value::Object(m));
            }
            _ => {
                let mut m = base.clone();
                if h.get("grade") == Some(&Value::Bool(true)) {
                    put(&mut m, "grade", json!(true));
                }
                put(&mut m, "pts", Value::Array(pts.iter().take(2).map(pj).collect()));
                put(&mut m, "width", n(pos(h.get("width"), dn(&d, &["steps", "width"]), 100.0, 0.0)));
                put(&mut m, "zBottom", nz(h.get("zBottom")));
                put(&mut m, "zTop", nz(h.get("zTop")));
                put(&mut m, "riserMax", n(pos(h.get("riserMax"), dn(&d, &["steps", "riserMax"]), 10.0, 0.0)));
                put(&mut m, "goingMin", n(pos(h.get("goingMin"), dn(&d, &["steps", "goingMin"]), 10.0, 0.0)));
                let mr = match h.get("maxRisers").and_then(Value::as_f64) {
                    Some(x) if x.fract() == 0.0 && (2.0..=50.0).contains(&x) => x,
                    _ => dn(&d, &["steps", "maxRisers"]),
                };
                put(&mut m, "maxRisers", n(mr));
                put(&mut m, "landing", n(pos(h.get("landing"), dn(&d, &["steps", "landing"]), 100.0, 0.0)));
                out.push(Value::Object(m));
            }
        }
    }
    out
}

// ---- line helpers ----
struct Seg {
    a: P2,
    b: P2,
    l: f64,
    s0: f64,
}
/// `walk(P)`: the pieces of a line and its length.
pub struct Walk {
    segs: Vec<Seg>,
    pub l: f64,
}
/// A point on a line and the direction of the line there.
#[derive(Clone, Copy, Debug)]
pub struct WalkAt {
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
}
impl Walk {
    pub fn new(p: &[P2]) -> Walk {
        let mut segs = Vec::new();
        let mut l = 0.0;
        for w in p.windows(2) {
            let ll = js::hypot(w[1].x - w[0].x, w[1].y - w[0].y);
            if ll > 1e-9 {
                segs.push(Seg { a: w[0], b: w[1], l: ll, s0: l });
            }
            l += ll;
        }
        Walk { segs, l }
    }
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }
    pub fn at(&self, s: f64) -> WalkAt {
        let g = self.segs.iter().find(|q| s <= q.s0 + q.l + 1e-9).or(self.segs.last());
        match g {
            Some(g) => {
                let f = (s - g.s0) / g.l;
                WalkAt {
                    x: g.a.x + f * (g.b.x - g.a.x),
                    y: g.a.y + f * (g.b.y - g.a.y),
                    ux: (g.b.x - g.a.x) / g.l,
                    uy: (g.b.y - g.a.y) / g.l,
                }
            }
            None => WalkAt { x: f64::NAN, y: f64::NAN, ux: f64::NAN, uy: f64::NAN },
        }
    }
}
/// `stations(w, step)`.
pub fn stations(w: &Walk, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut s = 0.0;
    while s < w.l {
        out.push(s);
        s += step;
    }
    out.push(w.l);
    for g in &w.segs {
        if g.s0 > 0.0 {
            out.push(g.s0);
        }
    }
    let mut v: Vec<f64> = out.iter().map(|x| js::round(x * 1e6) / 1e6).collect();
    js::sort_by(&mut v, |a, b| a - b);
    v.dedup();
    v
}
fn ground(sf: Elev, x: f64, y: f64) -> Option<f64> {
    sf.and_then(|f| f(x, y))
}

/// `meanGround(surface, pts)` (landscape/grade.js): the mean ground elevation along an outline (vertices and edge midpoints),
/// or none when it is off the surface.
pub fn mean_ground(sf: Elev, pts: &[P2]) -> Option<f64> {
    let f = sf?;
    let (mut s, mut n) = (0.0, 0usize);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        for q in [a, P2 { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }] {
            if let Some(z) = f(q.x, q.y) {
                s += z;
                n += 1;
            }
        }
    }
    if n > 0 { Some(s / n as f64) } else { None }
}
/// `planeZ(pts, z0, fall)` (landscape/grade.js): the corners on a plane through `z0` falling `pct` % toward `dir` degrees.
pub fn plane_z(pts: &[P2], z0: f64, fall: Option<(f64, f64)>) -> Vec<P3> {
    let n = pts.len() as f64;
    let cx = pts.iter().fold(0.0, |s, p| s + p.x) / n;
    let cy = pts.iter().fold(0.0, |s, p| s + p.y) / n;
    match fall {
        None => pts.iter().map(|p| P3 { x: p.x, y: p.y, z: z0 }).collect(),
        Some((pct, dir)) => {
            let a = (dir * std::f64::consts::PI) / 180.0;
            let g = pct / 100.0;
            pts.iter().map(|p| P3 { x: p.x, y: p.y, z: z0 - g * ((p.x - cx) * a.jcos() + (p.y - cy) * a.jsin()) }).collect()
        }
    }
}
/// `offsetLine(pts, d)` (landscape/planting.js): a line moved sideways by `d`, mitred.
pub fn offset_line(pts: &[P2], d: f64) -> Vec<P2> {
    let n = pts.len();
    let nrm = |a: &P2, b: &P2| {
        let l = js::hypot(b.x - a.x, b.y - a.y);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        P2 { x: -(b.y - a.y) / l, y: (b.x - a.x) / l }
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let n0 = if i > 0 { Some(nrm(&pts[i - 1], &pts[i])) } else { None };
        let n1 = if i + 1 < n { Some(nrm(&pts[i], &pts[i + 1])) } else { None };
        let m = match (n0, n1) {
            (Some(a), Some(b)) => Some(P2 { x: a.x + b.x, y: a.y + b.y }),
            (a, b) => a.or(b),
        };
        let Some(m) = m else {
            out.push(P2 { x: f64::NAN, y: f64::NAN });
            continue;
        };
        let l = js::hypot(m.x, m.y);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        let m = P2 { x: m.x / l, y: m.y / l };
        let cos = match (n0, n1) {
            (Some(_), Some(b)) => js::max(0.25, m.x * b.x + m.y * b.y),
            _ => 1.0,
        };
        out.push(P2 { x: pts[i].x + (m.x * d) / cos, y: pts[i].y + (m.y * d) / cos });
    }
    out
}
/// `inside(x, y, pts)` (landscape/planting.js `pointInPolygon`): even-odd.
pub fn inside(x: f64, y: f64, pts: &[P2]) -> bool {
    let mut ins = false;
    if pts.is_empty() {
        return false;
    }
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > y) != (b.y > y) && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x {
            ins = !ins;
        }
        j = i;
    }
    ins
}

// ---- paving ----
/// `pavingSurface(p, surface)` → `{ corners, drain, z0 }`.
pub struct PavingSurface {
    pub corners: Vec<P3>,
    pub drain: Option<P3>,
    pub z0: f64,
}
impl PavingSurface {
    pub fn to_json(&self) -> Value {
        json!({ "corners": self.corners.iter().map(pj3).collect::<Vec<_>>(), "drain": self.drain.as_ref().map(pj3), "z0": self.z0 })
    }
}
pub fn paving_surface(p: &Value, surface: Elev) -> PavingSurface {
    let pts = pts_v(p.get("pts"));
    let z0 = match finv(p.get("level")) {
        Some(l) => l,
        None => mean_ground(surface, &pts).unwrap_or(0.0),
    };
    let f = p.get("falls").cloned().unwrap_or(Value::Null);
    let mode = f.get("mode").and_then(Value::as_str).unwrap_or("none");
    let pct = num(&f, "pct");
    if mode == "cross" {
        return PavingSurface { corners: plane_z(&pts, z0, Some((pct, num(&f, "dir")))), drain: None, z0 };
    }
    if mode == "drain"
        && let Some(d) = XY(f.get("drain"))
    {
        let corners = pts.iter().map(|q| P3 { x: q.x, y: q.y, z: z0 + (pct / 100.0) * js::hypot(q.x - d.x, q.y - d.y) }).collect();
        return PavingSurface { corners, drain: Some(P3 { x: d.x, y: d.y, z: z0 }), z0 };
    }
    PavingSurface { corners: pts.iter().map(|q| P3 { x: q.x, y: q.y, z: z0 }).collect(), drain: None, z0 }
}

// ---- paths ----
fn in_poly(x: f64, y: f64, pts: &[P2]) -> bool {
    inside(x, y, pts)
}
/// Where a→b crosses the closed outline `poly`: fractions along a→b, nearest first.
fn poly_cuts(a: P2, b: P2, poly: &[P2]) -> Vec<f64> {
    let mut out = Vec::new();
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    for i in 0..poly.len() {
        let (c, d) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ex, ey) = (d.x - c.x, d.y - c.y);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-15 {
            continue;
        }
        let u = ((c.x - a.x) * ey - (c.y - a.y) * ex) / den;
        let v = ((c.x - a.x) * dy - (c.y - a.y) * dx) / den;
        if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
            out.push(u);
        }
    }
    js::sort_by(&mut out, |m, n| m - n);
    out
}
/// A point of the centre line: the ground point and its station along the path.
#[derive(Clone, Copy, Debug)]
pub struct CenterPt {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub s: f64,
}
fn cj(p: &CenterPt) -> Value {
    json!({ "x": p.x, "y": p.y, "z": p.z, "s": p.s })
}
/// One piece of a path strip.
#[derive(Clone, Debug, Default)]
pub struct StripRun {
    pub center: Vec<CenterPt>,
    pub left: Vec<P3>,
    pub right: Vec<P3>,
}
/// `pathStrip(...)`: the path's centre line and two edges on the ground.
#[derive(Clone, Debug, Default)]
pub struct Strip {
    pub center: Vec<CenterPt>,
    pub left: Vec<P3>,
    pub right: Vec<P3>,
    pub length: f64,
    pub steepest: f64,
    /// `(s, s1, grade)` of each stretch steeper than the path's maximum
    pub steep: Vec<(f64, f64, f64)>,
    pub runs: Vec<StripRun>,
}
impl Strip {
    pub fn to_json(&self) -> Value {
        let l = |v: &[P3]| Value::Array(v.iter().map(pj3).collect());
        json!({ "center": Value::Array(self.center.iter().map(cj).collect()), "left": l(&self.left), "right": l(&self.right), "length": self.length, "steepest": self.steepest,
            "steep": self.steep.iter().map(|q| json!({ "s": q.0, "s1": q.1, "grade": q.2 })).collect::<Vec<_>>(),
            "runs": self.runs.iter().map(|r| json!({ "center": Value::Array(r.center.iter().map(cj).collect()), "left": l(&r.left), "right": l(&r.right) })).collect::<Vec<_>>() })
    }
}
/// `pathStrip(path, surface, { roads })`: with `roads` (each a road's body outline) the path stops at a road's outer edge.
pub fn path_strip(path: &Value, surface: Elev, roads: Option<&[Vec<P2>]>) -> Strip {
    let width = num(path, "width");
    let crossfall = num(path, "crossfall");
    let max_grade = num(path, "maxGrade");
    let bodies: Vec<&Vec<P2>> = roads.unwrap_or(&[]).iter().filter(|r| r.len() >= 3).collect();
    let mut p = pts_v(path.get("pts"));
    if !bodies.is_empty() && p.len() >= 2 {
        let in_road = |q: P2| bodies.iter().any(|r| in_poly(q.x, q.y, r));
        let reach = 2.0 * width;
        let carry = |end: P2, from: P2| -> Option<P2> {
            let l = js::hypot(end.x - from.x, end.y - from.y);
            if !(l > 1e-9) || in_road(end) {
                return None;
            }
            let far = P2 { x: end.x + ((end.x - from.x) / l) * reach, y: end.y + ((end.y - from.y) / l) * reach };
            let mut best: Option<f64> = None;
            for r in &bodies {
                if let Some(u) = poly_cuts(end, far, r).first().copied()
                    && best.is_none_or(|b| u < b)
                {
                    best = Some(u);
                }
            }
            best.map(|b| P2 { x: end.x + (far.x - end.x) * b, y: end.y + (far.y - end.y) * b })
        };
        let n = p.len();
        let head = carry(p[0], p[1]);
        let tail = carry(p[n - 1], p[n - 2]);
        if head.is_some() || tail.is_some() {
            let mut np = Vec::new();
            np.extend(head);
            np.extend(p.iter().copied());
            np.extend(tail);
            p = np;
        }
    }
    let w = Walk::new(&p);
    let mut out = Strip { length: w.l, ..Default::default() };
    if w.is_empty() {
        return out;
    }
    let step = js::max(width / 2.0, w.l / 400.0);
    let mut sts = stations(&w, step);
    let mut cuts: Vec<f64> = Vec::new();
    if !bodies.is_empty() {
        for g in &w.segs {
            for r in &bodies {
                for u in poly_cuts(g.a, g.b, r) {
                    cuts.push(js::round((g.s0 + u * g.l) * 1e6) / 1e6);
                }
            }
        }
        sts.extend(cuts.iter().copied());
        js::sort_by(&mut sts, |a, b| a - b);
        sts.dedup();
    }
    let is_cut = |s: f64| cuts.iter().any(|c| (c - s).abs() < 1e-6);
    let within = |s: f64| {
        let q = w.at(s);
        bodies.iter().any(|r| in_poly(q.x, q.y, r))
    };
    let mut prev: Option<(f64, f64)> = None;
    let mut run_open = false;
    let mut last: Option<f64> = None;
    for s in sts {
        if !bodies.is_empty() {
            if !is_cut(s) && within(s) {
                run_open = false;
                prev = None;
                last = Some(s);
                continue;
            }
            if run_open && last.is_some_and(|l| within((l + s) / 2.0)) {
                run_open = false;
                prev = None;
            }
        }
        last = Some(s);
        let q = w.at(s);
        let Some(z) = ground(surface, q.x, q.y) else { continue };
        let (nx, ny) = (-q.uy, q.ux);
        let h = width / 2.0;
        let dz = (crossfall / 100.0) * width;
        let c = CenterPt { x: q.x, y: q.y, z, s };
        let l = P3 { x: q.x + nx * h, y: q.y + ny * h, z: z + dz / 2.0 };
        let r = P3 { x: q.x - nx * h, y: q.y - ny * h, z: z - dz / 2.0 };
        out.center.push(c);
        out.left.push(l);
        out.right.push(r);
        if !run_open {
            out.runs.push(StripRun::default());
            run_open = true;
        }
        if let Some(run) = out.runs.last_mut() {
            run.center.push(c);
            run.left.push(l);
            run.right.push(r);
        }
        if let Some((pz, ps)) = prev {
            let g = (z - pz).abs() / js::max(1e-9, s - ps) * 100.0;
            if g > out.steepest {
                out.steepest = g;
            }
            if g > max_grade + 1e-9 {
                out.steep.push((ps, s, g));
            }
        }
        prev = Some((z, s));
    }
    out.runs.retain(|r| r.left.len() >= 2);
    out
}
// ---- walls ----
/// One station of a wall.
#[derive(Clone, Copy, Debug)]
pub struct WallStation {
    pub s: f64,
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub ground: f64,
    pub top: f64,
    pub height: f64,
    pub footing: f64,
}
/// `wallLayout(w, surface, units)`.
#[derive(Clone, Debug, Default)]
pub struct WallLayout {
    pub stations: Vec<WallStation>,
    pub max_height: f64,
    pub min_height: f64,
    pub length: f64,
    pub face_area: f64,
    pub volume: f64,
    pub steps: usize,
    pub engineer: bool,
    pub off: usize,
}
impl WallLayout {
    pub fn to_json(&self) -> Value {
        json!({
            "stations": self.stations.iter().map(|s| json!({ "s": s.s, "x": s.x, "y": s.y, "ux": s.ux, "uy": s.uy, "ground": s.ground, "top": s.top, "height": s.height, "footing": s.footing })).collect::<Vec<_>>(),
            "maxHeight": self.max_height, "minHeight": js::jnum(self.min_height), "length": self.length, "faceArea": self.face_area, "volume": self.volume,
            "steps": self.steps, "engineer": self.engineer, "off": self.off })
    }
}
pub fn wall_layout(wl: &Value, surface: Elev, units: &str) -> WallLayout {
    let d = hard_defaults(units);
    let w = Walk::new(&pts_v(wl.get("pts")));
    let mut out = WallLayout { length: w.l, min_height: f64::INFINITY, ..Default::default() };
    if w.is_empty() {
        return out;
    }
    let thickness = num(wl, "thickness");
    let height_p = num(wl, "height");
    let top_p = finv(wl.get("top"));
    let coping_t = js::number(wl.get("coping").and_then(|c| c.get("thickness")));
    let (f_depth, f_step) =
        (js::number(wl.get("footing").and_then(|c| c.get("depth"))), js::number(wl.get("footing").and_then(|c| c.get("step"))));
    let step = js::max(if units == "m" { 0.25 } else { 0.75 }, w.l / 400.0);
    let mut last_foot: Option<f64> = None;
    for s in stations(&w, step) {
        let q = w.at(s);
        let Some(mut g) = ground(surface, q.x, q.y) else {
            out.off += 1;
            continue;
        };
        let mut top = top_p.unwrap_or(g + height_p);
        let off = thickness / 2.0 + if units == "m" { 0.05 } else { 0.15 };
        let sides = || (ground(surface, q.x - q.uy * off, q.y + q.ux * off), ground(surface, q.x + q.uy * off, q.y - q.ux * off));
        if truthy(wl.get("grade")) {
            if let (Some(gl), Some(gr)) = sides() {
                top = top_p.unwrap_or(js::max(gl, gr) + coping_t);
                g = js::min(gl, gr);
            }
        } else if truthy(wl.get("retain"))
            && top_p.is_none()
            && let (Some(gl), Some(gr)) = sides()
        {
            top = js::max(gl, gr) + coping_t;
            g = js::min(gl, gr);
        }
        let height = top - g;
        let foot = ((g - f_depth) / f_step).floor() * f_step;
        if last_foot.is_some_and(|lf| (foot - lf).abs() > 1e-9) {
            out.steps += 1;
        }
        last_foot = Some(foot);
        out.stations.push(WallStation { s, x: q.x, y: q.y, ux: q.ux, uy: q.uy, ground: g, top, height, footing: foot });
        out.max_height = js::max(out.max_height, height);
        out.min_height = js::min(out.min_height, height);
    }
    for i in 1..out.stations.len() {
        let (a, b) = (out.stations[i - 1], out.stations[i]);
        let ds = b.s - a.s;
        out.face_area += ds * (js::max(0.0, a.height) + js::max(0.0, b.height)) / 2.0;
        out.volume += ds * thickness * ((a.top - a.footing) + (b.top - b.footing)) / 2.0;
    }
    out.engineer = wl.get("wall").and_then(Value::as_str) == Some("retaining") && out.max_height > dn(&d, &["wall", "engineerFrom"]);
    if out.stations.is_empty() {
        out.min_height = 0.0;
    }
    out
}

// ---- ramps and steps ----
/// `rampLayout(r, surface, units)`.
pub fn ramp_layout(r: &Value, surface: Elev, units: &str) -> Value {
    let d = hard_defaults(units);
    let pts = pts_v(r.get("pts"));
    let w = Walk::new(&pts);
    let (a, b) =
        (pts.first().copied().unwrap_or(P2 { x: f64::NAN, y: f64::NAN }), pts.last().copied().unwrap_or(P2 { x: f64::NAN, y: f64::NAN }));
    let zs = finv(r.get("zStart")).or_else(|| ground(surface, a.x, a.y)).unwrap_or(0.0);
    let ze = finv(r.get("zEnd")).or_else(|| ground(surface, b.x, b.y)).unwrap_or(0.0);
    let rise = (ze - zs).abs();
    let landing_every = num(r, "landingEvery");
    let landing = num(r, "landing");
    let max_grade = num(r, "maxGrade");
    let runs = js::max(1.0, (rise / landing_every - 1e-9).ceil());
    let landings = runs - 1.0;
    let sloped = w.l - landings * landing;
    let grade = if sloped > 0.0 { (rise / sloped) * 100.0 } else { f64::INFINITY };
    let need = (rise / (max_grade / 100.0)) + landings * landing;
    let checks = vec![
        json!({ "key": "grade", "ok": grade <= max_grade + 1e-9, "value": js::jnum(grade), "limit": max_grade }),
        json!({ "key": "width", "ok": num(r, "width") >= dn(&d, &["ramp", "widthMin"]) - 1e-9, "value": num(r, "width"), "limit": dn(&d, &["ramp", "widthMin"]) }),
    ];
    let ok = checks.iter().all(|c| c["ok"] == json!(true));
    json!({ "zs": zs, "ze": ze, "rise": rise, "length": w.l, "grade": js::jnum(grade), "runs": runs, "landings": landings, "need": js::jnum(need), "ok": ok, "checks": checks })
}

/// `stepsLayout(s, surface, units)`.
pub fn steps_layout(st: &Value, surface: Elev, units: &str) -> Value {
    let d = hard_defaults(units);
    let pts = pts_v(st.get("pts"));
    let (a, b) =
        (pts.first().copied().unwrap_or(P2 { x: f64::NAN, y: f64::NAN }), pts.get(1).copied().unwrap_or(P2 { x: f64::NAN, y: f64::NAN }));
    let l = js::hypot(b.x - a.x, b.y - a.y);
    let zb = finv(st.get("zBottom")).or_else(|| ground(surface, a.x, a.y)).unwrap_or(0.0);
    let zt = finv(st.get("zTop")).or_else(|| ground(surface, b.x, b.y)).unwrap_or(0.0);
    let h = zt - zb;
    if !(h > 1e-6) {
        return json!({ "H": js::jnum(h), "n": 0, "riser": 0, "going": 0, "treads": 0, "flights": 0, "run": 0, "length": js::jnum(l), "fits": false, "need": 0,
            "checks": [{ "key": "height", "ok": false, "value": js::jnum(h) }], "treadLines": [], "zB": zb, "zT": zt });
    }
    let (riser_max, going_min, max_risers, landing_len, width) =
        (num(st, "riserMax"), num(st, "goingMin"), num(st, "maxRisers"), num(st, "landing"), num(st, "width"));
    let n = (h / riser_max - 1e-9).ceil();
    let riser = h / n;
    let going = js::max(going_min, dn(&d, &["steps", "comfort"]) - 2.0 * riser);
    let flights = (n / max_risers).ceil();
    let landings = flights - 1.0;
    let treads = n - 1.0;
    let run = treads * going + landings * (landing_len - going);
    let ll = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    let (ux, uy) = ((b.x - a.x) / ll, (b.y - a.y) / ll);
    let (nx, ny) = (-uy, ux);
    let hw = width / 2.0;
    let mut lines: Vec<Value> = Vec::new();
    let mut s = 0.0;
    let mut k = 1.0;
    while k <= treads {
        s += going;
        if landings != 0.0 && k % max_risers == 0.0 && k < treads {
            s += landing_len - going;
        }
        lines.push(json!([{ "x": a.x + ux * s + nx * hw, "y": a.y + uy * s + ny * hw }, { "x": a.x + ux * s - nx * hw, "y": a.y + uy * s - ny * hw }]));
        k += 1.0;
    }
    let checks = vec![
        json!({ "key": "riser", "ok": riser <= riser_max + 1e-9, "value": riser, "limit": riser_max }),
        json!({ "key": "going", "ok": going >= going_min - 1e-9, "value": going, "limit": going_min }),
        json!({ "key": "fits", "ok": run <= l + 1e-9, "value": run, "limit": js::jnum(l) }),
    ];
    json!({ "H": h, "n": n, "riser": riser, "going": going, "treads": treads, "flights": flights, "landings": landings, "run": run, "length": js::jnum(l),
        "fits": run <= l + 1e-9, "need": js::max(0.0, run - l), "checks": checks, "treadLines": lines, "zB": zb, "zT": zt, "ux": ux, "uy": uy })
}

fn fail(key: &str) -> Value {
    json!({ "problems": [t(key, &[])], "region": null, "points": [], "breaklines": [], "info": null })
}
/// `wallPatch(h, surf, units)`: a retaining wall as a ground modifier: the strip under the wall (its thickness wide) with its
/// high side held at the ground there (the top follows it) and its low side at `foot` or the ground there.
pub fn wall_patch(h: &Value, surf: Elev, units: &str) -> Value {
    let name = js::string_of(h.get("name"));
    let w = Walk::new(&pts_v(h.get("pts")));
    if w.is_empty() {
        return fail("ls.h.err.wallshort");
    }
    let thickness = num(h, "thickness");
    let hw = thickness / 2.0;
    let off = hw + if units == "m" { 0.05 } else { 0.15 };
    struct Row {
        q: WalkAt,
        nx: f64,
        ny: f64,
        gl: f64,
        gr: f64,
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut off_count = 0usize;
    for s in stations(&w, js::max(if units == "m" { 0.25 } else { 0.75 }, w.l / 400.0)) {
        let q = w.at(s);
        let (nx, ny) = (-q.uy, q.ux);
        let (gl, gr) = (ground(surf, q.x + nx * off, q.y + ny * off), ground(surf, q.x - nx * off, q.y - ny * off));
        match (gl, gr) {
            (Some(gl), Some(gr)) => rows.push(Row { q, nx, ny, gl, gr }),
            _ => off_count += 1,
        }
    }
    if rows.len() < 2 {
        return fail("ls.g.err.off");
    }
    let hi_left = rows.iter().fold(0.0, |v, r| v + (r.gl - r.gr)) >= 0.0;
    let top = finv(h.get("top"));
    let foot = finv(h.get("foot"));
    let coping_t = js::number(h.get("coping").and_then(|c| c.get("thickness")));
    let (mut left, mut right): (Vec<P3>, Vec<P3>) = (Vec::new(), Vec::new());
    for r in &rows {
        let hi = match top {
            Some(t0) => t0 - coping_t,
            None => {
                if hi_left {
                    r.gl
                } else {
                    r.gr
                }
            }
        };
        let lo = match foot {
            Some(f) => f,
            None => {
                if hi_left {
                    r.gr
                } else {
                    r.gl
                }
            }
        };
        left.push(P3 { x: r.q.x + r.nx * hw, y: r.q.y + r.ny * hw, z: if hi_left { hi } else { lo } });
        right.push(P3 { x: r.q.x - r.nx * hw, y: r.q.y - r.ny * hw, z: if hi_left { lo } else { hi } });
    }
    let region: Vec<P2> = left.iter().chain(right.iter().rev()).map(|q| P2 { x: q.x, y: q.y }).collect();
    let mut a = 0.0;
    for i in 0..region.len() {
        let (p, q) = (region[i], region[(i + 1) % region.len()]);
        a += p.x * q.y - q.x * p.y;
    }
    if a.abs() / 2.0 < 1e-9 {
        return fail("ls.g.err.flat");
    }
    let mean = |v: &[P3]| v.iter().fold(0.0, |s, q| s + q.z) / v.len() as f64;
    let l = |v: &[P3]| Value::Array(v.iter().map(pj3).collect());
    json!({ "problems": [], "region": region.iter().map(pj).collect::<Vec<_>>(), "points": [],
        "breaklines": [
            { "name": format!("{name} L"), "pts": l(&left) }, { "name": format!("{name} R"), "pts": l(&right) },
            { "name": format!("{name} start"), "pts": [pj3(&left[0]), pj3(&right[0])] },
            { "name": format!("{name} end"), "pts": [pj3(&left[left.len() - 1]), pj3(&right[right.len() - 1])] }],
        "info": { "kind": "wall", "hiLeft": hi_left, "high": mean(if hi_left { &left } else { &right }), "low": mean(if hi_left { &right } else { &left }), "off": off_count } })
}

// ---- IFC and quantities ----
fn area(pts: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        a += p.x * q.y - q.x * p.y;
    }
    a / 2.0
}
fn rel(pts: &[P2], o: &P2) -> Value {
    Value::Array(pts.iter().map(|q| json!({ "x": q.x - o.x, "y": q.y - o.y })).collect())
}
fn layer_sum(h: &Value) -> f64 {
    arr(h.get("layers")).iter().fold(0.0, |a, l| a + num(l, "thickness"))
}
fn material(h: &Value) -> Value {
    Value::Array(arr(h.get("layers")).iter().map(|l| json!({ "name": l.get("name").cloned().unwrap_or(Value::Null), "thickness": l.get("thickness").cloned().unwrap_or(Value::Null) })).collect())
}
/// `hardElements(ls, surface, units)`: the IFC elements of the hardscape.
pub fn hard_elements(ls: Option<&Value>, surface: Elev, units: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for h in arr(ls.and_then(|l| l.get("hardscape"))) {
        let tag = h.get("id").cloned().unwrap_or(Value::Null);
        let name = h.get("name").cloned().unwrap_or(Value::Null);
        let hpts = pts_v(h.get("pts"));
        match h.get("kind").and_then(Value::as_str).unwrap_or("") {
            "paving" => {
                let ps = paving_surface(h, surface);
                let o = hpts[0];
                let th = layer_sum(h);
                let falls = h.get("falls").cloned().unwrap_or(Value::Null);
                let fmode = falls.get("mode").cloned().unwrap_or(Value::Null);
                let pat = h.get("pattern").cloned().unwrap_or(Value::Null);
                out.push(json!({ "cls": "IfcPavement", "predefined": "FLEXIBLE", "name": name, "tag": tag, "at": { "x": o.x, "y": o.y, "z": ps.z0 },
                    "body": { "kind": "prism", "pts": rel(&hpts, &o), "z0": -th, "z1": 0 }, "material": material(h),
                    "psets": { "CadCraft_Paving": { "Area": area(&hpts).abs(), "Level": ps.z0, "Falls": fmode,
                        "FallPercent": if fmode == json!("none") { json!("") } else { falls.get("pct").cloned().unwrap_or(Value::Null) },
                        "Pattern": pat.get("kind").cloned().unwrap_or(Value::Null), "UnitWidth": pat.get("w").cloned().unwrap_or(Value::Null), "UnitLength": pat.get("l").cloned().unwrap_or(Value::Null),
                        "Joint": pat.get("joint").cloned().unwrap_or(Value::Null), "Edging": h.get("edge").cloned().unwrap_or(Value::Null) } } }));
            }
            "path" => {
                let st = path_strip(h, surface, None);
                if st.left.len() < 2 {
                    continue;
                }
                let o = st.center[0];
                let th = layer_sum(h);
                let ring: Vec<P2> = st.left.iter().chain(st.right.iter().rev()).map(|q| P2 { x: q.x, y: q.y }).collect();
                out.push(json!({ "cls": "IfcPavement", "predefined": "FLEXIBLE", "name": name, "objectType": "Path", "tag": tag, "at": { "x": o.x, "y": o.y, "z": o.z },
                    "body": { "kind": "prism", "pts": rel(&ring, &P2 { x: o.x, y: o.y }), "z0": -th, "z1": 0 }, "material": material(h),
                    "psets": { "CadCraft_Path": { "Length": st.length, "Width": h.get("width").cloned().unwrap_or(Value::Null), "Crossfall": h.get("crossfall").cloned().unwrap_or(Value::Null),
                        "SteepestGrade": st.steepest, "MaxGrade": h.get("maxGrade").cloned().unwrap_or(Value::Null) } } }));
            }
            "wall" => {
                let lay = wall_layout(h, surface, units);
                if lay.stations.len() < 2 {
                    continue;
                }
                let o = lay.stations[0];
                let half = num(h, "thickness") / 2.0;
                let mut list: Vec<Value> = Vec::new();
                for i in 1..lay.stations.len() {
                    let (a, b) = (lay.stations[i - 1], lay.stations[i]);
                    let quad = [
                        P2 { x: a.x - a.uy * half, y: a.y + a.ux * half },
                        P2 { x: b.x - a.uy * half, y: b.y + a.ux * half },
                        P2 { x: b.x + a.uy * half, y: b.y - a.ux * half },
                        P2 { x: a.x + a.uy * half, y: a.y - a.ux * half },
                    ];
                    list.push(json!({ "pts": rel(&quad, &P2 { x: o.x, y: o.y }), "z0": js::min(a.footing, b.footing) - o.ground, "z1": js::max(a.top, b.top) - o.ground }));
                }
                let retaining = h.get("wall").and_then(Value::as_str) == Some("retaining");
                let mut layers = vec![
                    json!({ "name": h.get("material").cloned().unwrap_or(Value::Null), "thickness": h.get("thickness").cloned().unwrap_or(Value::Null) }),
                ];
                if retaining && num(h, "drain") > 0.0 {
                    layers.push(json!({ "name": t("ls.h.m.drain", &[]), "thickness": h.get("drain").cloned().unwrap_or(Value::Null) }));
                }
                let g = |k: &str, k2: &str| h.get(k).and_then(|x| x.get(k2)).cloned().unwrap_or(Value::Null);
                out.push(json!({ "cls": "IfcWall", "predefined": if retaining { "RETAININGWALL" } else { "STANDARD" }, "name": name, "tag": tag,
                    "at": { "x": o.x, "y": o.y, "z": o.ground }, "body": { "kind": "prisms", "list": list }, "material": layers,
                    "psets": { "Pset_WallCommon": { "IsExternal": true, "LoadBearing": retaining },
                        "CadCraft_Wall": { "Length": lay.length, "MaxHeight": lay.max_height, "MinHeight": js::jnum(lay.min_height), "FaceArea": lay.face_area, "Volume": lay.volume,
                            "FootingSteps": lay.steps, "FootingWidth": g("footing", "width"), "Batter": h.get("batter").cloned().unwrap_or(Value::Null),
                            "CopingOverhang": g("coping", "overhang"), "CopingThickness": g("coping", "thickness") } } }));
            }
            "kerb" => {
                let o = hpts[0];
                let z = ground(surface, o.x, o.y).unwrap_or(0.0);
                let hw = num(h, "width") / 2.0;
                let mut ring = offset_line(&hpts, hw);
                let mut back = offset_line(&hpts, -hw);
                back.reverse();
                ring.extend(back);
                let (upstand, depth) = (num(h, "upstand"), num(h, "depth"));
                out.push(json!({ "cls": "IfcKerb", "predefined": "NOTDEFINED", "name": name, "tag": tag, "at": { "x": o.x, "y": o.y, "z": z },
                    "body": { "kind": "prism", "pts": rel(&ring, &o), "z0": upstand - depth, "z1": upstand },
                    "psets": { "CadCraft_Kerb": { "Length": Walk::new(&hpts).l, "Upstand": upstand, "Width": h.get("width").cloned().unwrap_or(Value::Null) } } }));
            }
            "ramp" => {
                let r = ramp_layout(h, surface, units);
                let o = hpts[0];
                let hw = num(h, "width") / 2.0;
                let mut ring = offset_line(&hpts, hw);
                let mut back = offset_line(&hpts, -hw);
                back.reverse();
                ring.extend(back);
                let (zs, ze, rise) = (num(&r, "zs"), num(&r, "ze"), num(&r, "rise"));
                out.push(json!({ "cls": "IfcRamp", "predefined": "STRAIGHT_RUN_RAMP", "name": name, "tag": tag, "at": { "x": o.x, "y": o.y, "z": js::min(zs, ze) },
                    "body": { "kind": "prism", "pts": rel(&ring, &o), "z0": 0, "z1": js::max(0.01, rise) },
                    "psets": { "Pset_RampCommon": { "IsExternal": true },
                        "CadCraft_Ramp": { "Rise": rise, "Length": num(&r, "length"), "Grade": r.get("grade").cloned().unwrap_or(Value::Null), "MaxGrade": h.get("maxGrade").cloned().unwrap_or(Value::Null),
                            "Landings": num(&r, "landings"), "MeetsGrade": r["checks"][0]["ok"].clone() } } }));
            }
            "steps" => {
                let s = steps_layout(h, surface, units);
                if num(&s, "n") == 0.0 || js::number(s.get("n")).is_nan() {
                    continue;
                }
                let a = hpts[0];
                let hw = num(h, "width") / 2.0;
                let (ux, uy) = (num(&s, "ux"), num(&s, "uy"));
                let q = |d: f64, side: f64| json!({ "x": ux * d - uy * side, "y": uy * d + ux * side });
                let (treads, going, riser) = (num(&s, "treads"), num(&s, "going"), num(&s, "riser"));
                let mut list: Vec<Value> = Vec::new();
                let mut k = 1.0;
                while k <= treads {
                    list.push(json!({ "pts": [q((k - 1.0) * going, hw), q(k * going, hw), q(k * going, -hw), q((k - 1.0) * going, -hw)], "z0": 0, "z1": riser * k }));
                    k += 1.0;
                }
                out.push(json!({ "cls": "IfcStair", "predefined": "STRAIGHT_RUN_STAIR", "name": name, "tag": tag, "at": { "x": a.x, "y": a.y, "z": s["zB"].clone() },
                    "body": { "kind": "prisms", "list": list },
                    "psets": { "Pset_StairCommon": { "NumberOfRiser": s["n"].clone(), "NumberOfTreads": treads, "RiserHeight": riser, "TreadLength": going, "IsExternal": true },
                        "CadCraft_Steps": { "Height": s["H"].clone(), "Run": s["run"].clone(), "Flights": s["flights"].clone(), "Fits": s["fits"].clone() } } }));
            }
            _ => {}
        }
    }
    out
}

/// `hardQuantities(ls, surface, units)`: `{ key, name, unit, qty }` for TakeoffCraft.
pub fn hard_quantities(ls: Option<&Value>, surface: Elev, units: &str) -> Vec<Value> {
    let m = units == "m";
    let (a_u, l_u, v_u, v_per) = if m { ("m\u{b2}", "m", "m\u{b3}", 1.0) } else { ("SF", "LF", "CY", 27.0) };
    let r2 = |v: f64| js::round(v * 100.0) / 100.0;
    let mut out = Vec::new();
    for h in arr(ls.and_then(|l| l.get("hardscape"))) {
        let id = js::string_of(h.get("id"));
        let name = js::string_of(h.get("name"));
        let nm = |key: &str| t(key, &[("name", F::from(name.as_str()))]);
        let hpts = pts_v(h.get("pts"));
        match h.get("kind").and_then(Value::as_str).unwrap_or("") {
            "paving" => {
                let a = area(&hpts).abs();
                out.push(json!({ "key": format!("hard:{id}:area"), "name": nm("ls.h.q.paving"), "unit": a_u, "qty": r2(a) }));
                for (i, l) in arr(h.get("layers")).iter().enumerate() {
                    let ln = js::string_of(l.get("name"));
                    out.push(json!({ "key": format!("hard:{id}:layer{i}"),
                        "name": t("ls.h.q.layer", &[("name", F::from(name.as_str())), ("layer", F::from(ln.as_str()))]), "unit": v_u, "qty": r2((a * num(l, "thickness")) / v_per) }));
                }
            }
            "path" => {
                let st = path_strip(h, surface, None);
                out.push(json!({ "key": format!("hard:{id}:area"), "name": nm("ls.h.q.path"), "unit": a_u, "qty": r2(st.length * num(h, "width")) }));
            }
            "wall" => {
                let w = wall_layout(h, surface, units);
                out.push(json!({ "key": format!("hard:{id}:face"), "name": nm("ls.h.q.wallface"), "unit": a_u, "qty": r2(w.face_area) }));
                out.push(json!({ "key": format!("hard:{id}:len"), "name": nm("ls.h.q.walllen"), "unit": l_u, "qty": r2(w.length) }));
            }
            "kerb" => {
                out.push(json!({ "key": format!("hard:{id}:len"), "name": nm("ls.h.q.kerb"), "unit": l_u, "qty": r2(Walk::new(&hpts).l) }))
            }
            "steps" => {
                let s = steps_layout(h, surface, units);
                out.push(json!({ "key": format!("hard:{id}:risers"), "name": nm("ls.h.q.steps"), "unit": "EA", "qty": s["n"].clone() }));
            }
            "ramp" => {
                let r = ramp_layout(h, surface, units);
                out.push(json!({ "key": format!("hard:{id}:area"), "name": nm("ls.h.q.ramp"), "unit": a_u, "qty": r2(num(&r, "length") * num(h, "width")) }));
            }
            _ => {}
        }
    }
    out
}

// ---- the pattern's joint lines ----
/// Segment ab clipped to a polygon: the pieces inside (even-odd).
fn clip_seg(a: P2, b: P2, poly: &[P2]) -> Vec<[P2; 2]> {
    let mut ts = vec![0.0, 1.0];
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if !poly.is_empty() {
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (p, q) = (poly[j], poly[i]);
            let (ex, ey) = (q.x - p.x, q.y - p.y);
            let den = dx * ey - dy * ex;
            j = i;
            if den.abs() < 1e-15 {
                continue;
            }
            let t1 = ((p.x - a.x) * ey - (p.y - a.y) * ex) / den;
            let u = ((p.x - a.x) * dy - (p.y - a.y) * dx) / den;
            if t1 > 0.0 && t1 < 1.0 && (0.0..=1.0).contains(&u) {
                ts.push(t1);
            }
        }
    }
    js::sort_by(&mut ts, |x, y| x - y);
    let mut out = Vec::new();
    for k in 0..ts.len().saturating_sub(1) {
        let m = (ts[k] + ts[k + 1]) / 2.0;
        if ts[k + 1] - ts[k] > 1e-9 && inside(a.x + dx * m, a.y + dy * m, poly) {
            out.push([P2 { x: a.x + dx * ts[k], y: a.y + dy * ts[k] }, P2 { x: a.x + dx * ts[k + 1], y: a.y + dy * ts[k + 1] }]);
        }
    }
    out
}

/// `patternLines(p, { max })`: the pattern's joint lines inside the paving, capped at `max` lines.
pub fn pattern_lines(p: &Value, max: usize) -> Vec<[P2; 2]> {
    let Some(pat) = p.get("pattern").filter(|v| truthy(Some(v))) else { return Vec::new() };
    let kind = pat.get("kind").and_then(Value::as_str).unwrap_or("");
    if kind == "none" {
        return Vec::new();
    }
    let pts = pts_v(p.get("pts"));
    let Some(o) = pts.first().copied() else { return Vec::new() };
    let a = (num(pat, "angle") * std::f64::consts::PI) / 180.0;
    let (ca, sa) = (a.jcos(), a.jsin());
    let loc: Vec<P2> = pts.iter().map(|q| P2 { x: (q.x - o.x) * ca + (q.y - o.y) * sa, y: -(q.x - o.x) * sa + (q.y - o.y) * ca }).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in &loc {
        x0 = js::min(x0, q.x);
        y0 = js::min(y0, q.y);
        x1 = js::max(x1, q.x);
        y1 = js::max(y1, q.y);
    }
    let (pw, pl, joint) = (num(pat, "w"), num(pat, "l"), num(pat, "joint"));
    let w = pw + joint;
    let lg = pl + joint;
    let max_f = max as f64;
    let mut out: Vec<[P2; 2]> = Vec::new();
    let back = |q: P2| P2 { x: o.x + q.x * ca - q.y * sa, y: o.y + q.x * sa + q.y * ca };
    let mut add = |u: P2, v: P2, out: &mut Vec<[P2; 2]>| -> bool {
        if out.len() >= max {
            return false;
        }
        for s in clip_seg(u, v, &loc) {
            out.push([back(s[0]), back(s[1])]);
        }
        true
    };
    if kind == "grid" || kind == "stretcher" {
        if (y1 - y0) / w + (x1 - x0) / lg * ((y1 - y0) / w) > max_f * 2.0 {
            return Vec::new();
        }
        let eps = 1e-9 * js::max(js::max(1.0, x1 - x0), y1 - y0);
        let mut k = 1.0;
        while y0 + k * w < y1 - eps {
            if !add(P2 { x: x0, y: y0 + k * w }, P2 { x: x1, y: y0 + k * w }, &mut out) {
                break;
            }
            k += 1.0;
        }
        let mut row = 0.0;
        while y0 + row * w < y1 - eps {
            let y = y0 + row * w;
            let shift = if kind == "stretcher" && row % 2.0 != 0.0 { lg / 2.0 } else { 0.0 };
            let mut k = 0.0;
            while x0 + shift + k * lg < x1 - eps {
                let x = x0 + shift + k * lg;
                if x > x0 + eps && !add(P2 { x, y }, P2 { x, y: y + w }, &mut out) {
                    return out;
                }
                k += 1.0;
            }
            row += 1.0;
        }
        return out;
    }
    if crate::paving_patterns::NEW_KINDS.contains(&kind) {
        let area = (x1 - x0) * (y1 - y0);
        let unit = js::max(1e-9, pw * pl);
        if area / unit > max_f / 2.0 {
            return Vec::new();
        }
        let mut cb = |u: P2, v: P2| add(u, v, &mut out);
        crate::paving_patterns::paving_segments(kind, x0, y0, x1, y1, pw, pl, joint, &mut cb);
        return out;
    }
    // herringbone (90 degrees): L-shaped pairs of units on a 45 degree lattice, drawn as each unit's outline
    let units = (x1 - x0) * (y1 - y0) / (pw * pl);
    if units > max_f / 2.0 {
        return Vec::new();
    }
    let step = lg + w;
    let mut k = ((x0 - (y1 - y0)) / step).floor() - 1.0;
    while k * step < x1 + (y1 - y0) {
        let mut j = (y0 / w).floor() - 1.0;
        while j * w < y1 + lg {
            let (bx, by) = (k * step + j * w, j * w);
            let rects = [[bx, by, lg, w], [bx + lg, by - lg + w, w, lg]];
            for [rx, ry, rw, rh] in rects {
                if rx > x1 || rx + rw < x0 || ry > y1 || ry + rh < y0 {
                    continue;
                }
                let c = [P2 { x: rx, y: ry }, P2 { x: rx + rw, y: ry }, P2 { x: rx + rw, y: ry + rh }, P2 { x: rx, y: ry + rh }];
                for e in 0..4 {
                    if !add(c[e], c[(e + 1) % 4], &mut out) {
                        return out;
                    }
                }
            }
            j += 1.0;
        }
        k += 1.0;
    }
    out
}

/// `insetPoly(pts, d)`: a closed outline moved inwards by `d` (mitred).
pub fn inset_poly(pts: &[P2], d: f64) -> Vec<P2> {
    let ccw = pts.iter().enumerate().fold(0.0, |a, (i, p)| {
        let q = pts[(i + 1) % pts.len()];
        a + p.x * q.y - q.x * p.y
    }) > 0.0;
    let mut closed: Vec<P2> = pts.to_vec();
    closed.push(pts[0]);
    closed.push(pts[1 % pts.len()]);
    let off = offset_line(&closed, if ccw { d } else { -d });
    off.into_iter().skip(1).take(pts.len()).collect()
}

fn arrow(from: &Value, to: &Value, unit_per_mm: f64, layer: &str) -> Vec<Value> {
    let (fx, fy, tx, ty) = (js::numf(from.get("x")), js::numf(from.get("y")), js::numf(to.get("x")), js::numf(to.get("y")));
    let (dx, dy) = (tx - fx, ty - fy);
    let l = js::hypot(dx, dy);
    if l < 1e-9 {
        return Vec::new();
    }
    let (ux, uy) = (dx / l, dy / l);
    let h = js::min(l * 0.3, 1.5 * unit_per_mm);
    vec![
        json!({ "layer": layer, "kind": "poly", "pts": [from, to] }),
        json!({ "layer": layer, "kind": "poly", "pts": [
            { "x": tx - ux * h - uy * h * 0.5, "y": ty - uy * h + ux * h * 0.5 }, to,
            { "x": tx - ux * h + uy * h * 0.5, "y": ty - uy * h - ux * h * 0.5 }] }),
    ]
}
fn at_json(q: &WalkAt) -> Value {
    json!({ "x": q.x, "y": q.y, "ux": q.ux, "uy": q.uy })
}

/// `hardSceneItems(ls, surface, units, { unitPerMm, fixed })`: plan items on the `L-HARD-*` layers.
pub fn hard_scene_items(ls: Option<&Value>, surface: Elev, units: &str, unit_per_mm: f64, fixed: &dyn Fn(f64) -> String) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    let lab = 2;
    let text = |layer: &str, x: f64, y: f64, s: String, align: &str, middle: bool| -> Value {
        let mut m = Map::new();
        m.insert("layer".into(), json!(layer));
        m.insert("kind".into(), json!("text"));
        m.insert("x".into(), js::jnum(x));
        m.insert("y".into(), js::jnum(y));
        m.insert("mm".into(), json!(lab));
        m.insert("rot".into(), json!(0));
        m.insert("text".into(), json!(s));
        m.insert("align".into(), json!(align));
        if middle {
            m.insert("middle".into(), json!(true));
        }
        Value::Object(m)
    };
    let pl = |layer: &str, pts: Vec<P2>, closed: bool| -> Value {
        if closed {
            json!({ "layer": layer, "kind": "poly", "pts": pv(&pts), "closed": true })
        } else {
            json!({ "layer": layer, "kind": "poly", "pts": pv(&pts) })
        }
    };
    for h in arr(ls.and_then(|l| l.get("hardscape"))) {
        let hp = pts_v(h.get("pts"));
        match h.get("kind").and_then(Value::as_str).unwrap_or("") {
            "paving" => {
                items.push(pl("L-HARD-PAVE", hp.clone(), true));
                let edge = num(h, "edge");
                if edge > 0.0 {
                    items.push(pl("L-HARD-PAVE", inset_poly(&hp, edge), true));
                }
                let pat = h.get("pattern").cloned().unwrap_or(Value::Null);
                if num(&pat, "w") / unit_per_mm >= 1.0 {
                    for [a, b] in pattern_lines(h, 8000) {
                        items.push(pl("L-HARD-PAVE", vec![a, b], false));
                    }
                }
                let ps = paving_surface(h, surface);
                let falls = h.get("falls").cloned().unwrap_or(Value::Null);
                if let Some(d) = ps.drain {
                    let r = 1.2 * unit_per_mm;
                    items.push(pl(
                        "L-HARD-PAVE",
                        vec![
                            P2 { x: d.x - r, y: d.y - r },
                            P2 { x: d.x + r, y: d.y - r },
                            P2 { x: d.x + r, y: d.y + r },
                            P2 { x: d.x - r, y: d.y + r },
                        ],
                        true,
                    ));
                    for c in &ps.corners {
                        items.extend(arrow(&pj3(c), &pj3(&d), unit_per_mm, "L-HARD-PAVE"));
                    }
                } else if falls.get("mode").and_then(Value::as_str) == Some("cross") {
                    let n = hp.len() as f64;
                    let cx = hp.iter().fold(0.0, |v, q| v + q.x) / n;
                    let cy = hp.iter().fold(0.0, |v, q| v + q.y) / n;
                    let a = (num(&falls, "dir") * std::f64::consts::PI) / 180.0;
                    let l = 8.0 * unit_per_mm;
                    items.extend(arrow(
                        &json!({ "x": cx - a.jcos() * l / 2.0, "y": cy - a.jsin() * l / 2.0 }),
                        &json!({ "x": cx + a.jcos() * l / 2.0, "y": cy + a.jsin() * l / 2.0 }),
                        unit_per_mm,
                        "L-HARD-PAVE",
                    ));
                    items.push(text(
                        "L-HARD-TEXT",
                        cx,
                        cy - 2.5 * unit_per_mm,
                        t("ls.h.fall.label", &[("pct", F::from(num(&falls, "pct")))]),
                        "center",
                        false,
                    ));
                }
                let o = hp[0];
                items.push(text(
                    "L-HARD-TEXT",
                    o.x + unit_per_mm,
                    o.y + unit_per_mm,
                    t("ls.h.level.label", &[("z", F::from(fixed(ps.z0)))]),
                    "left",
                    false,
                ));
            }
            "path" => {
                let hw = num(h, "width") / 2.0;
                items.push(pl("L-HARD-PAVE", offset_line(&hp, hw), false));
                items.push(pl("L-HARD-PAVE", offset_line(&hp, -hw), false));
                let edge = num(h, "edge");
                if edge > 0.0 {
                    items.push(pl("L-HARD-PAVE", offset_line(&hp, hw - edge), false));
                    items.push(pl("L-HARD-PAVE", offset_line(&hp, -hw + edge), false));
                }
                let st = path_strip(h, surface, None);
                for q in &st.steep {
                    let w = Walk::new(&hp);
                    let m = w.at((q.0 + q.1) / 2.0);
                    items.push(text("L-GRAD-SLOP", m.x, m.y, "!".to_string(), "center", true));
                }
            }
            "wall" => {
                let half = num(h, "thickness") / 2.0;
                items.push(pl("L-HARD-WALL", offset_line(&hp, half), false));
                items.push(pl("L-HARD-WALL", offset_line(&hp, -half), false));
                let (a, b) = (offset_line(&hp, half), offset_line(&hp, -half));
                items.push(pl("L-HARD-WALL", vec![a[0], b[0]], false));
                items.push(pl("L-HARD-WALL", vec![a[a.len() - 1], b[b.len() - 1]], false));
                let extra = (dn(h, &["footing", "width"]) - num(h, "thickness")) / 2.0;
                for (pts, _) in [(offset_line(&hp, half + extra), 0), (offset_line(&hp, -half - extra), 1)] {
                    let mut v = pl("L-HARD-WALL", pts, false);
                    if let Some(o) = v.as_object_mut() {
                        o.insert("dashed".into(), json!(true));
                    }
                    items.push(v);
                }
                let lay = wall_layout(h, surface, units);
                let ends = [(lay.stations.first(), -1.0, "right"), (lay.stations.last(), 1.0, "left")];
                for (s, dir, align) in ends {
                    if let Some(s) = s {
                        items.push(text(
                            "L-HARD-TEXT",
                            s.x + dir * s.ux * 1.5 * unit_per_mm,
                            s.y + dir * s.uy * 1.5 * unit_per_mm,
                            t("ls.h.tw.bw", &[("tw", F::from(fixed(s.top))), ("bw", F::from(fixed(s.ground)))]),
                            align,
                            true,
                        ));
                    }
                }
            }
            "kerb" => {
                let hw = num(h, "width") / 2.0;
                items.push(pl("L-HARD-PAVE", offset_line(&hp, hw), false));
                items.push(pl("L-HARD-PAVE", offset_line(&hp, -hw), false));
            }
            "ramp" => {
                let hw = num(h, "width") / 2.0;
                items.push(pl("L-HARD-STEP", offset_line(&hp, hw), false));
                items.push(pl("L-HARD-STEP", offset_line(&hp, -hw), false));
                let r = ramp_layout(h, surface, units);
                let w = Walk::new(&hp);
                let m = w.at(w.l / 2.0);
                let from = w.at(js::max(0.0, w.l / 2.0 - 4.0 * unit_per_mm));
                let to = w.at(js::min(w.l, w.l / 2.0 + 4.0 * unit_per_mm));
                items.extend(arrow(&at_json(&from), &at_json(&to), unit_per_mm, "L-HARD-STEP"));
                let ok = r["ok"] == json!(true);
                items.push(text(
                    "L-HARD-TEXT",
                    m.x + (hw + 2.0 * unit_per_mm) * -m.uy,
                    m.y + (hw + 2.0 * unit_per_mm) * m.ux,
                    t("ls.h.ramp.label", &[("g", F::from(fixed(num(&r, "grade")))), ("ok", F::from(if ok { "" } else { " !" }))]),
                    "center",
                    false,
                ));
            }
            "steps" => {
                let s = steps_layout(h, surface, units);
                let (a, b) = (hp[0], hp.get(1).copied().unwrap_or(P2 { x: f64::NAN, y: f64::NAN }));
                let hw = num(h, "width") / 2.0;
                let len = num(&s, "length");
                let ll = if len == 0.0 || len.is_nan() { 1.0 } else { len };
                let (nx, ny) = (-(b.y - a.y) / ll, (b.x - a.x) / ll);
                let orz = |v: f64| if v == 0.0 || v.is_nan() { 0.0 } else { v };
                let run = num(&s, "run");
                let end = P2 { x: a.x + orz(js::number(s.get("ux"))) * run, y: a.y + orz(js::number(s.get("uy"))) * run };
                items.push(pl(
                    "L-HARD-STEP",
                    vec![
                        P2 { x: a.x + nx * hw, y: a.y + ny * hw },
                        P2 { x: end.x + nx * hw, y: end.y + ny * hw },
                        P2 { x: end.x - nx * hw, y: end.y - ny * hw },
                        P2 { x: a.x - nx * hw, y: a.y - ny * hw },
                    ],
                    true,
                ));
                for l in arr(s.get("treadLines")) {
                    items.push(json!({ "layer": "L-HARD-STEP", "kind": "poly", "pts": l }));
                }
                if num(&s, "n") != 0.0 {
                    items.push(text(
                        "L-HARD-TEXT",
                        a.x - nx * (hw + 2.0 * unit_per_mm),
                        a.y - ny * (hw + 2.0 * unit_per_mm),
                        t(
                            "ls.h.steps.label",
                            &[
                                ("n", F::from(num(&s, "n"))),
                                ("r", F::from(fixed(num(&s, "riser")))),
                                ("g", F::from(fixed(num(&s, "going")))),
                            ],
                        ),
                        "center",
                        false,
                    ));
                }
            }
            _ => {}
        }
    }
    items
}

/// An item of the graded surface: a hardscape object that shapes the ground, and the patch it makes on a surface.
pub struct GradeItem<'a> {
    pub id: Value,
    pub kind: &'static str,
    pub name: Value,
    pub patch: Box<dyn Fn(Elev) -> Value + 'a>,
}

fn z_pt(p: &P2, z: f64) -> Value {
    json!({ "x": p.x, "y": p.y, "z": z })
}

/// `hardGradeItems(ls, units, { roads })`: the graded-surface items for paving, paths, steps, ramps and retaining walls marked
/// `grade`. `roads` gives the road bodies graded so far (each an outline).
pub fn hard_grade_items<'a>(ls: Option<&'a Value>, units: &'a str, roads: Option<&'a dyn Fn() -> Vec<Vec<P2>>>) -> Vec<GradeItem<'a>> {
    let mut out: Vec<GradeItem<'a>> = Vec::new();
    let mut late: Vec<GradeItem<'a>> = Vec::new();
    for h in arr(ls.and_then(|l| l.get("hardscape"))) {
        let (id, name) = (h.get("id").cloned().unwrap_or(Value::Null), h.get("name").cloned().unwrap_or(Value::Null));
        let nm = js::string_of(h.get("name"));
        let kind = h.get("kind").and_then(Value::as_str).unwrap_or("");
        let grade = truthy(h.get("grade"));
        if kind == "paving" && grade {
            let nm = nm.clone();
            out.push(GradeItem { id: id.clone(), kind: "ls-paving", name: name.clone(), patch: Box::new(move |surf| {
                let ps = paving_surface(h, surf);
                if ps.corners.iter().any(|c| !c.z.is_finite()) {
                    return fail("ls.g.err.off");
                }
                let mut ring: Vec<Value> = ps.corners.iter().map(pj3).collect();
                ring.push(pj3(&ps.corners[0]));
                json!({ "problems": [], "region": pts_v(h.get("pts")).iter().map(pj).collect::<Vec<_>>(), "points": ps.drain.iter().map(pj3).collect::<Vec<_>>(),
                    "breaklines": [{ "name": nm.clone(), "pts": ring }], "info": { "kind": "paving", "z0": ps.z0 } })
            }) });
        }
        let hp = pts_v(h.get("pts"));
        if kind == "steps" && grade && (finv(h.get("zBottom")).is_some() || finv(h.get("zTop")).is_some()) {
            let (nm, hp) = (nm.clone(), hp.clone());
            late.push(GradeItem { id: id.clone(), kind: "ls-steps", name: name.clone(), patch: Box::new(move |surf| {
                let (a, b) = (hp[0], hp[1]);
                let zb = finv(h.get("zBottom")).or_else(|| ground(surf, a.x, a.y));
                let zt = finv(h.get("zTop")).or_else(|| ground(surf, b.x, b.y));
                let (Some(zb), Some(zt)) = (zb, zt) else { return fail("ls.g.err.off") };
                let hw = num(h, "width") / 2.0;
                let (l, r) = (offset_line(&[a, b], hw), offset_line(&[a, b], -hw));
                json!({ "problems": [], "region": [pj(&l[0]), pj(&l[1]), pj(&r[1]), pj(&r[0])], "points": [], "breaklines": [
                    { "name": format!("{nm} bottom"), "pts": [z_pt(&l[0], zb), z_pt(&r[0], zb)] }, { "name": format!("{nm} top"), "pts": [z_pt(&l[1], zt), z_pt(&r[1], zt)] },
                    { "name": format!("{nm} L"), "pts": [z_pt(&l[0], zb), z_pt(&l[1], zt)] }, { "name": format!("{nm} R"), "pts": [z_pt(&r[0], zb), z_pt(&r[1], zt)] }],
                    "info": { "kind": "steps", "zB": zb, "zT": zt } })
            }) });
        }
        if kind == "ramp" && grade && (finv(h.get("zStart")).is_some() || finv(h.get("zEnd")).is_some()) {
            let (nm, hp) = (nm.clone(), hp.clone());
            late.push(GradeItem { id: id.clone(), kind: "ls-ramp", name: name.clone(), patch: Box::new(move |surf| {
                let w = Walk::new(&hp);
                let (a, b) = (hp[0], hp[hp.len() - 1]);
                let zs = finv(h.get("zStart")).or_else(|| ground(surf, a.x, a.y));
                let ze = finv(h.get("zEnd")).or_else(|| ground(surf, b.x, b.y));
                let (Some(zs), Some(ze)) = (zs, ze) else { return fail("ls.g.err.off") };
                if w.is_empty() {
                    return fail("ls.g.err.off");
                }
                let z_at = |i: usize| {
                    let mut s0 = 0.0;
                    for k in 0..i {
                        s0 += js::hypot(hp[k + 1].x - hp[k].x, hp[k + 1].y - hp[k].y);
                    }
                    zs + ((ze - zs) * s0) / w.l
                };
                let hw = num(h, "width") / 2.0;
                let l: Vec<Value> = offset_line(&hp, hw).iter().enumerate().map(|(i, p)| z_pt(p, z_at(i))).collect();
                let r: Vec<Value> = offset_line(&hp, -hw).iter().enumerate().map(|(i, p)| z_pt(p, z_at(i))).collect();
                let region: Vec<Value> = l.iter().chain(r.iter().rev()).map(|q| json!({ "x": q["x"], "y": q["y"] })).collect();
                json!({ "problems": [], "region": region, "points": [], "breaklines": [
                    { "name": format!("{nm} L"), "pts": l }, { "name": format!("{nm} R"), "pts": r },
                    { "name": format!("{nm} start"), "pts": [l[0], r[0]] }, { "name": format!("{nm} end"), "pts": [l[l.len() - 1], r[r.len() - 1]] }],
                    "info": { "kind": "ramp", "zs": zs, "ze": ze } })
            }) });
        }
        if kind == "wall" && grade && h.get("wall").and_then(Value::as_str) == Some("retaining") {
            late.push(GradeItem {
                id: id.clone(),
                kind: "ls-wall",
                name: name.clone(),
                patch: Box::new(move |surf| wall_patch(h, surf, units)),
            });
        }
        if kind == "path" && grade {
            let nm = nm.clone();
            out.push(GradeItem { id, kind: "ls-path", name, patch: Box::new(move |surf| {
                let bodies = roads.map(|r| r());
                let st = path_strip(h, surf, bodies.as_deref());
                if st.left.len() < 2 {
                    let none = bodies.as_ref().is_some_and(|b| !b.is_empty());
                    return json!({ "problems": if none { Vec::<Value>::new() } else { vec![json!(t("ls.g.err.off", &[]))] }, "region": null, "points": [], "breaklines": [], "info": null });
                }
                let piece = |r: &StripRun| {
                    let region: Vec<Value> = r.left.iter().chain(r.right.iter().rev()).map(|q| json!({ "x": q.x, "y": q.y })).collect();
                    let l: Vec<Value> = r.left.iter().map(pj3).collect();
                    let rr: Vec<Value> = r.right.iter().map(pj3).collect();
                    json!({ "region": region, "points": [], "breaklines": [{ "name": format!("{nm} L"), "pts": l }, { "name": format!("{nm} R"), "pts": rr }] })
                };
                let mut pieces: Vec<Value> = st.runs.iter().map(piece).collect();
                if pieces.is_empty() {
                    return json!({ "problems": [], "region": null, "points": [], "breaklines": [], "info": null });
                }
                let first = pieces.remove(0);
                let mut m = Map::new();
                m.insert("problems".into(), json!([]));
                if let Some(o) = first.as_object() {
                    for (k, v) in o {
                        m.insert(k.clone(), v.clone());
                    }
                }
                if !pieces.is_empty() {
                    m.insert("more".into(), Value::Array(pieces));
                }
                m.insert("info".into(), json!({ "kind": "path", "steepest": st.steepest, "pieces": st.runs.len() }));
                Value::Object(m)
            }) });
        }
    }
    out.extend(late);
    out
}
