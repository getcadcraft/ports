//! design-checks.js — BimCraft's own Design checks (0.12 DOME.22): does the design work to live in and to build? Host-free:
//! plain data in (design-read.js makes it from a model), findings out (the JavaScript 0.17.0 `app/design-checks.js`).
//!
//! It is not the Clash check and not Model checks. Every limit is a STARTING FIGURE OF OURS, not from any standard, and the
//! person types over it. Nothing here is a code check. The input is the JavaScript's plain record, held as `serde_json::Value`
//! and read the way the JavaScript reads it; findings come back as JSON objects `{ id, group, kind, level, vars, figures,
//! guids, storey, basis }`.
//!
//! `run_design_checks` joins the findings of this module with those of door-clear, ceiling-terminals, beam-bearing,
//! off-drawing and outside-shell, which are not in this tree: their findings are passed in (`Extra`) by the caller.
//! The part of living-checks.js the checks read (the limits, `words_of`, `role_of`, the role words) is here too.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use fancy_regex::Regex;
use regex::Regex as Re;
use serde_json::{Map, Value as J, json};

use crate::js::{self, max, min, num_str};
use crate::jsv::{get, num, sstr, sval, truthy};

type Pt = [f64; 2];

// ------------------------------------------------------------------------------------------------ living-checks.js (part)
pub const LIVING_START: [(&str, f64); 8] = [
    ("people", 0.0),
    ("legShort", 1200.0),
    ("legLong", 2700.0),
    ("sumMax", 6600.0),
    ("turnDia", 1500.0),
    ("walkMin", 900.0),
    ("perBath", 4.0),
    ("perWc", 4.0),
];
pub const LIVING_RANGE: [(&str, [f64; 2]); 8] = [
    ("people", [0.0, 200.0]),
    ("legShort", [300.0, 3000.0]),
    ("legLong", [1000.0, 10000.0]),
    ("sumMax", [2000.0, 20000.0]),
    ("turnDia", [500.0, 3000.0]),
    ("walkMin", [300.0, 2000.0]),
    ("perBath", [1.0, 50.0]),
    ("perWc", [1.0, 50.0]),
];
pub const LIVING_UNITS: [(&str, &str); 3] = [("people", "count"), ("perBath", "count"), ("perWc", "count")];
pub const ROLES: [&str; 9] = ["sink", "hob", "fridge", "bed", "bed2", "wc", "bath", "shower", "basin"];
fn family_role(f: &str) -> Option<&'static str> {
    Some(match f {
        "fam-kitchensink" => "sink",
        "fam-bed" => "bed",
        "fam-wc" => "wc",
        "fam-bathtub" => "bath",
        "fam-shower" => "shower",
        "fam-lavatory" => "basin",
        _ => return None,
    })
}
/// Whole words per role, lower case, in the JavaScript's key order.
pub const ROLE_WORDS: [(&str, &[&str]); 8] = [
    ("sink", &["sink"]),
    ("hob", &["hob", "cooktop", "hotplate", "stove", "cooker"]),
    ("fridge", &["fridge", "refrigerator", "freezer"]),
    ("bed", &["bed", "bunk"]),
    ("wc", &["wc", "toilet"]),
    ("bath", &["bath", "bathtub", "tub"]),
    ("shower", &["shower"]),
    ("basin", &["basin", "washbasin", "lavatory"]),
];
/// Plumbing fixtures no role of the Living checks names (read only by the fixture count; phrases are matched whole).
pub const FIXTURE_WORDS: [(&str, &[&str]); 2] =
    [("urinal", &["urinal", "urinals"]), ("fountain", &["drinking fountain", "drinking fountains", "bubbler"])];

/// `wordsOf(...texts)`: the lower-case words of the texts, then the halves of the hyphenated ones.
pub fn words_of(texts: &[&str]) -> Vec<String> {
    let joined: Vec<&str> = texts.iter().copied().filter(|t| !t.is_empty()).collect();
    let low = js::lower(&joined.join(" "));
    let ws: Vec<String> = low
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let mut out = ws.clone();
    for w in &ws {
        if w.contains('-') {
            out.extend(w.split('-').filter(|p| !p.is_empty()).map(str::to_string));
        }
    }
    out
}
/// `roleOf(piece, marks)`: piece = { guid, family, name, label, w, d }, marks = { guid: role }.
pub fn role_of(piece: &J, marks: &J) -> Option<String> {
    let guid = sval(get(piece, "guid"));
    let m = if truthy(get(marks, &guid)) && truthy(get(piece, "guid")) {
        get(marks, &guid).and_then(J::as_str).map(str::to_string)
    } else {
        None
    };
    let mut role: Option<String> = None;
    if m.as_deref() == Some("none") {
        return None;
    }
    let family = sval(get(piece, "family"));
    if let Some(mm) = m.as_deref().filter(|m| ROLES.contains(&if *m == "bed2" { "bed" } else { m })) {
        role = Some(mm.to_string());
    } else if let Some(r) = family_role(&family) {
        role = Some(r.to_string());
    } else {
        let fam = family.strip_prefix("generic:").unwrap_or(&family);
        let (name, label) = (sval(get(piece, "name")), sval(get(piece, "label")));
        let ws = words_of(&[&name, &label, fam]);
        for (r, words) in ROLE_WORDS {
            if words.iter().any(|w| ws.iter().any(|x| x == w)) {
                role = Some(r.to_string());
                break;
            }
        }
    }
    let wd = |k: &str| {
        let n = num(get(piece, k));
        if n.is_nan() || n == 0.0 { 0.0 } else { n }
    };
    if role.as_deref() == Some("bed") && min(wd("w"), wd("d")) >= 1400.0 {
        role = Some("bed2".to_string());
    }
    role
}

// ------------------------------------------------------------------------------------------------ the limits
/// The starting figures, in the JavaScript's key order.
pub fn design_start() -> Vec<(&'static str, f64)> {
    let mut v: Vec<(&'static str, f64)> = vec![
        ("endRoom", 50.0),
        ("topRoom", 100.0),
        ("roomMin", 1.5),
        ("roomLive", 6.5),
        ("stairWidth", 900.0),
        ("stairRiser", 200.0),
        ("stairTread", 250.0),
        ("headroom", 2000.0),
        ("rampSlope", 12.0),
        ("rampWidth", 900.0),
        ("guardDrop", 600.0),
        ("guardHeight", 900.0),
        ("groundStep", 500.0),
        ("groundBuried", 0.0),
        ("groundHang", 300.0),
        ("groundRise", 20.0),
        ("doorLanding", 900.0),
        ("ceilTouch", 5.0),
        ("ceilHeight", 25.0),
        ("shellTol", 20.0),
    ];
    v.extend(LIVING_START);
    v
}
fn limit_range(k: &str) -> [f64; 2] {
    match k {
        "endRoom" | "topRoom" => [0.0, 2000.0],
        "roomMin" => [0.1, 100.0],
        "roomLive" => [0.0, 100.0],
        "stairWidth" | "rampWidth" => [300.0, 5000.0],
        "stairRiser" => [50.0, 500.0],
        "stairTread" => [100.0, 800.0],
        "headroom" => [1000.0, 4000.0],
        "rampSlope" => [2.0, 50.0],
        "guardDrop" => [50.0, 5000.0],
        "guardHeight" => [300.0, 2500.0],
        "groundStep" => [100.0, 5000.0],
        "groundBuried" | "groundHang" => [0.0, 3000.0],
        "groundRise" => [0.0, 1000.0],
        "doorLanding" => [0.0, 3000.0],
        "ceilTouch" => [0.0, 200.0],
        "ceilHeight" => [0.0, 1000.0],
        "shellTol" => [0.0, 2000.0],
        other => LIVING_RANGE.iter().find(|x| x.0 == other).map_or([0.0, 0.0], |x| x.1),
    }
}
/// What each box measures: 'mm' (the default), 'm2', 'ratio', 'count'.
pub fn design_unit(k: &str) -> &'static str {
    match k {
        "roomMin" | "roomLive" => "m2",
        "rampSlope" => "ratio",
        other => LIVING_UNITS.iter().find(|x| x.0 == other).map_or("mm", |x| x.1),
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct CleanLimits {
    pub values: Vec<(String, f64)>,
    /// true = 'yours', false = 'start'
    pub from: Vec<(String, bool)>,
    pub problems: Vec<(String, f64, f64)>,
}
impl CleanLimits {
    pub fn v(&self, k: &str) -> f64 {
        self.values.iter().find(|x| x.0 == k).map_or(f64::NAN, |x| x.1)
    }
    pub fn yours(&self, k: &str) -> bool {
        self.from.iter().find(|x| x.0 == k).is_some_and(|x| x.1)
    }
}
/// The typed limits over the starting figures. Never fails.
pub fn clean_limits(raw: &J) -> CleanLimits {
    let src = if raw.is_object() || raw.is_array() { raw } else { &J::Null };
    let (mut values, mut from, mut problems) = (Vec::new(), Vec::new(), Vec::new());
    for (k, start) in design_start() {
        let v = get(src, k);
        let [lo, hi] = limit_range(k);
        let n = num(v);
        let blank = match v {
            None | Some(J::Null) => true,
            Some(J::String(s)) => s.is_empty(),
            _ => false,
        };
        if blank {
            values.push((k.to_string(), start));
            from.push((k.to_string(), false));
            continue;
        }
        if !n.is_finite() || n < lo || n > hi {
            values.push((k.to_string(), start));
            from.push((k.to_string(), false));
            problems.push((k.to_string(), lo, hi));
            continue;
        }
        values.push((k.to_string(), n));
        from.push((k.to_string(), true));
    }
    CleanLimits { values, from, problems }
}
/// The field of a finding kind's limit, or None.
pub fn basis_field(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "nearend" => "endRoom",
        "nearhead" => "topRoom",
        "stairnarrow" => "stairWidth",
        "riserhigh" => "stairRiser",
        "treadshort" | "windergoing" => "stairTread",
        "stairhead" | "ramphead" => "headroom",
        "rampsteep" => "rampSlope",
        "rampnarrow" => "rampWidth",
        "edgesunk" | "edgelevel" | "edgeraised" => "guardDrop",
        "legshort" | "triangle" => "legShort",
        "leglong" => "legLong",
        "summax" => "sumMax",
        "turnshort" => "turnDia",
        "crossed" => "walkMin",
        "nofurniture" | "trimissing" | "bedsshort" => "people",
        "bathsshort" => "perBath",
        "wcshort" => "perWc",
        "roomsmall" => "roomLive",
        "door.landing" => "doorLanding",
        "ct.across" | "ct.edge" => "ceilTouch",
        "ct.height" => "ceilHeight",
        "groundburied" => "groundBuried",
        "groundhang" => "groundHang",
        "groundfall" => "groundRise",
        "shellpast" | "shellout" | "shellroof" => "shellTol",
        _ => return None,
    })
}
/// `basisOf(kind, from)`: { kind: 'ours', yours } | { kind: 'method', method }.
pub fn basis_of(kind: &str, from: &CleanLimits) -> J {
    match basis_field(kind) {
        Some(f) => json!({"kind": "ours", "yours": from.yours(f)}),
        None => json!({"kind": "method", "method": if kind == "treadnarrow" || kind == "windernarrow" { "spiral" } else { "geometry" }}),
    }
}

// ------------------------------------------------------------------------------------------------ plan geometry
pub fn in_poly(p: Pt, poly: &[Pt]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}
pub fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l)) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
pub fn ring_dist(p: Pt, poly: &[Pt]) -> f64 {
    let mut m = f64::INFINITY;
    for (i, a) in poly.iter().enumerate() {
        m = min(m, seg_dist(p, *a, poly[(i + 1) % poly.len()]));
    }
    m
}
fn on_solid(poly: &[Pt], holes: &[Vec<Pt>], p: Pt) -> bool {
    in_poly(p, poly) && !holes.iter().any(|h| in_poly(p, h))
}

fn pt(v: Option<&J>) -> Pt {
    match v {
        Some(J::Array(a)) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pts(v: Option<&J>) -> Vec<Pt> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| pt(Some(p))).collect(),
        _ => Vec::new(),
    }
}
fn rings(v: Option<&J>) -> Vec<Vec<Pt>> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| pts(Some(p))).collect(),
        _ => Vec::new(),
    }
}
fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
/// A value as a strict-equality key (undefined and null differ; 1 and "1" differ).
fn key(v: Option<&J>) -> String {
    match v {
        None => "u".to_string(),
        Some(J::Null) => "n".to_string(),
        Some(J::String(s)) => format!("s{s}"),
        Some(J::Number(n)) => format!("d{}", num_str(n.as_f64().unwrap_or(f64::NAN))),
        Some(J::Bool(b)) => format!("b{b}"),
        Some(o) => format!("o{o}"),
    }
}
fn gstr(v: Option<&J>) -> String {
    match v {
        Some(J::String(s)) => s.clone(),
        _ => String::new(),
    }
}
fn n_or0(v: Option<&J>) -> f64 {
    let n = num(v);
    if n.is_nan() { 0.0 } else { n }
}

#[derive(Clone, Debug)]
pub struct Wall {
    pub guid: String,
    pub storey: Option<J>,
    pub a: Pt,
    pub b: Pt,
    pub len: f64,
    pub t: f64,
    pub height: f64,
    pub shaped: bool,
    pub external: bool,
    pub building: String,
    pub building_name: String,
    pub bulge: f64,
}
impl Wall {
    pub fn parse(w: &J) -> Wall {
        Wall {
            guid: sval(get(w, "guid")),
            storey: get(w, "storey").cloned(),
            a: pt(get(w, "a")),
            b: pt(get(w, "b")),
            len: num(get(w, "len")),
            t: num(get(w, "t")),
            height: num(get(w, "height")),
            shaped: truthy(get(w, "shaped")),
            external: get(w, "external") == Some(&J::Bool(true)),
            building: match get(w, "building") {
                None | Some(J::Null) => String::new(),
                other => sval(other),
            },
            building_name: sval(get(w, "buildingName")),
            bulge: n_or0(get(w, "bulge")),
        }
    }
    fn skey(&self) -> String {
        key(self.storey.as_ref())
    }
}
/// A point on a wall's own line, s mm along it (curved walls: along the arc).
pub fn wall_point(wall: &Wall, s: f64) -> Pt {
    let (ax, ay, bx, by) = (wall.a[0], wall.a[1], wall.b[0], wall.b[1]);
    let chord = {
        let c = (bx - ax).hypot(by - ay);
        if c == 0.0 || c.is_nan() { 1.0 } else { c }
    };
    let u = [(bx - ax) / chord, (by - ay) / chord];
    if wall.bulge == 0.0 {
        return [ax + u[0] * s, ay + u[1] * s];
    }
    let sweep = 4.0 * wall.bulge.atan();
    let r = chord / (2.0 * (sweep / 2.0).sin());
    let n = [-u[1], u[0]];
    let h = r * (sweep / 2.0).cos();
    let c = [(ax + bx) / 2.0 + n[0] * h, (ay + by) / 2.0 + n[1] * h];
    let a0 = (ay - c[1]).atan2(ax - c[0]);
    let th = a0 + (s / wall.len) * sweep;
    let rr = r.abs();
    [c[0] + rr * th.cos(), c[1] + rr * th.sin()]
}
/// How much of a wall's length at one end is taken by a wall it meets at an angle there: half that wall's thickness.
pub fn corner_at(wall: &Wall, walls: &[Wall], end_a: bool) -> f64 {
    let l = wall.len;
    let p = wall_point(wall, if end_a { 0.0 } else { l });
    let q = wall_point(wall, if end_a { min(100.0, l) } else { max(0.0, l - 100.0) });
    let d = [q[0] - p[0], q[1] - p[1]];
    let dl = {
        let h = d[0].hypot(d[1]);
        if h == 0.0 || h.is_nan() { 1.0 } else { h }
    };
    let mut out = 0.0;
    for o in walls {
        if o.guid == wall.guid || o.skey() != wall.skey() {
            continue;
        }
        if seg_dist(p, o.a, o.b) > 5.0 {
            continue;
        }
        let e = [o.b[0] - o.a[0], o.b[1] - o.a[1]];
        let el = {
            let h = e[0].hypot(e[1]);
            if h == 0.0 || h.is_nan() { 1.0 } else { h }
        };
        if ((d[0] * e[1] - d[1] * e[0]) / (dl * el)).abs() < 0.2 {
            continue;
        }
        out = max(out, o.t / 2.0);
    }
    out
}

// ------------------------------------------------------------------------------------------------ the checks
/// A finding as the JavaScript's `mk` makes it.
fn mk(
    group: &str,
    kind: &str,
    level: &str,
    id: &str,
    vars: Map<String, J>,
    figures: Vec<J>,
    guids: &[Option<&str>],
    storey: Option<&J>,
) -> J {
    let mut m = Map::new();
    m.insert("id".into(), json!(format!("{kind}:{id}")));
    m.insert("group".into(), json!(group));
    m.insert("kind".into(), json!(kind));
    m.insert("level".into(), json!(level));
    m.insert("vars".into(), J::Object(vars));
    m.insert("figures".into(), J::Array(figures));
    m.insert("guids".into(), J::Array(guids.iter().flatten().filter(|g| !g.is_empty()).map(|g| json!(g)).collect()));
    m.insert("storey".into(), storey.cloned().unwrap_or(J::Null));
    J::Object(m)
}
fn fig(id: &str, v: f64, unit: &str) -> J {
    json!({"id": id, "value": crate::jsv::jnum(v), "unit": unit})
}
fn mm(id: &str, v: f64) -> J {
    fig(id, v, "mm")
}
fn vars(pairs: Vec<(&str, J)>) -> Map<String, J> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}
fn jopt(v: Option<&J>) -> J {
    v.cloned().unwrap_or(J::Null)
}

pub fn opening_checks(input: &J, v: &CleanLimits) -> Vec<J> {
    let mut out = Vec::new();
    let walls: Vec<Wall> = list(get(input, "walls")).iter().map(Wall::parse).collect();
    let mut by_guid: HashMap<&str, &Wall> = HashMap::new();
    for w in &walls {
        by_guid.insert(w.guid.as_str(), w);
    }
    for o in list(get(input, "openings")) {
        let Some(w) = by_guid.get(sval(get(o, "wall")).as_str()) else { continue };
        let kind = sval(get(o, "kind"));
        if kind == "gap" {
            continue;
        }
        let (offset, width) = (num(get(o, "offset")), num(get(o, "width")));
        let sides = [offset - corner_at(w, &walls, true), w.len - offset - width - corner_at(w, &walls, false)];
        let worst = if sides[1] < sides[0] { sides[1] } else { sides[0] };
        let name = jopt(get(o, "name"));
        let vs = vars(vec![("name", name), ("opening", jopt(get(o, "kind")))]);
        let guid = sval(get(o, "guid"));
        let g = [Some(guid.as_str()), Some(w.guid.as_str())];
        let st = w.storey.as_ref();
        if worst < -0.5 {
            out.push(mk(
                "openings",
                "pastend",
                "act",
                &guid,
                vs.clone(),
                vec![mm("over", -worst), mm("width", width), mm("wallLength", w.len)],
                &g,
                st,
            ));
        } else if worst < v.v("endRoom") - 0.5 {
            out.push(mk(
                "openings",
                "nearend",
                "look",
                &guid,
                vs.clone(),
                vec![mm("left", max(0.0, worst)), mm("limit", v.v("endRoom"))],
                &g,
                st,
            ));
        }
        if w.shaped {
            continue;
        }
        let over = w.height - num(get(o, "top"));
        if over < -0.5 {
            out.push(mk(
                "openings",
                "tall",
                "act",
                &guid,
                vs.clone(),
                vec![mm("over", -over), mm("head", num(get(o, "top"))), mm("wallHeight", w.height)],
                &g,
                st,
            ));
        } else if over < v.v("topRoom") - 0.5 {
            out.push(mk("openings", "nearhead", "look", &guid, vs, vec![mm("left", max(0.0, over)), mm("limit", v.v("topRoom"))], &g, st));
        }
    }
    out
}

/// Is there a way into the room on foot: a door or a full-height gap on its edge, a room separator, or a stair or ramp that
/// starts or arrives inside it.
pub fn room_has_way_in(room: &J, input: &J) -> bool {
    let walls: Vec<Wall> = list(get(input, "walls")).iter().map(Wall::parse).collect();
    let mut by_guid: HashMap<&str, &Wall> = HashMap::new();
    for w in &walls {
        by_guid.insert(w.guid.as_str(), w);
    }
    let poly = pts(get(room, "poly"));
    let mut rs = vec![poly.clone()];
    rs.extend(rings(get(room, "holes")));
    let near = |p: Pt, d: f64| rs.iter().any(|r| ring_dist(p, r) <= d);
    if truthy(get(room, "separated")) {
        return true;
    }
    let rkey = key(get(room, "storey"));
    for o in list(get(input, "openings")) {
        let Some(w) = by_guid.get(sval(get(o, "wall")).as_str()) else { continue };
        if w.skey() != rkey {
            continue;
        }
        let kind = sval(get(o, "kind"));
        if !(kind == "door" || (kind == "gap" && num(get(o, "sillAbs")) <= 50.0 && num(get(o, "height")) >= 1800.0)) {
            continue;
        }
        let (offset, width) = (num(get(o, "offset")), num(get(o, "width")));
        for f in [0.25, 0.5, 0.75] {
            if near(wall_point(w, offset + width * f), w.t / 2.0 + 40.0) {
                return true;
            }
        }
    }
    for d in list(get(input, "doorPoints")) {
        if key(get(d, "storey")) == rkey && pts(get(d, "points")).iter().any(|p| near(*p, 600.0)) {
            return true;
        }
    }
    let holes = rings(get(room, "holes"));
    for s in list(get(input, "stairs")).iter().chain(list(get(input, "ramps"))) {
        for e in list(get(s, "ends")) {
            if key(get(e, "storey")) != rkey {
                continue;
            }
            let p = match get(e, "local") {
                Some(l) if truthy(Some(l)) => pt(Some(l)),
                _ => [num(get(e, "x")), num(get(e, "y"))],
            };
            if on_solid(&poly, &holes, p) {
                return true;
            }
        }
    }
    false
}

/// Names of rooms that are small on purpose (a bath, a closet, a hall); English, Spanish and French words.
pub const SMALL_ROOM_WORDS: &[&str] = &[
    "bath",
    "bathroom",
    "baths",
    "bathrooms",
    "wc",
    "wcs",
    "toilet",
    "toilets",
    "closet",
    "closets",
    "wardrobe",
    "store",
    "storage",
    "pantry",
    "hall",
    "halls",
    "hallway",
    "corridor",
    "corridors",
    "landing",
    "utility",
    "laundry",
    "garage",
    "plant",
    "bano",
    "baño",
    "aseo",
    "servicio",
    "vestidor",
    "armario",
    "ropero",
    "trastero",
    "almacen",
    "almacén",
    "despensa",
    "pasillo",
    "vestibulo",
    "vestíbulo",
    "recibidor",
    "rellano",
    "lavadero",
    "lavanderia",
    "lavandería",
    "cochera",
    "sala de maquinas",
    "sala de máquinas",
    "salle de bain",
    "salle de bains",
    "sdb",
    "toilettes",
    "cabinet de toilette",
    "placard",
    "dressing",
    "penderie",
    "debarras",
    "débarras",
    "rangement",
    "cellier",
    "garde-manger",
    "couloir",
    "entree",
    "entrée",
    "palier",
    "buanderie",
    "local technique",
];
fn small_re() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        let alts: Vec<String> = SMALL_ROOM_WORDS.iter().map(|w| fancy_regex::escape(w).replace(' ', "\\s+")).collect();
        Regex::new(&format!(r"(?i)(^|[^\p{{L}}\p{{N}}])({})(?![\p{{L}}\p{{N}}])", alts.join("|"))).ok()
    })
    .as_ref()
}
/// True when a typed room name is one of the left-out words.
pub fn is_small_room_name(texts: &[&str]) -> bool {
    let s = texts.iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" ");
    small_re().is_some_and(|r| r.is_match(&s).unwrap_or(false))
}
fn precision(x: f64, p: usize) -> f64 {
    js::str_num(&format!("{:.*e}", p - 1, x))
}
/// An area in the model's units for words: m2, or ft2 for a model in feet and inches.
pub fn room_area_text(m2: f64, imperial: bool) -> String {
    if imperial { format!("{} ft²", num_str(precision(m2 * 10.763_910_416_7, 5))) } else { format!("{} m²", num_str(precision(m2, 6))) }
}
fn room_labels<'a>(r: &'a J, store: &'a mut Vec<String>) -> Vec<&'a str> {
    store.clear();
    match get(r, "labels") {
        Some(J::Array(a)) if truthy(get(r, "labels")) => store.extend(a.iter().map(|x| sval(Some(x)))),
        _ => store.push(sval(get(r, "name"))),
    }
    store.iter().map(String::as_str).collect()
}
fn room_id(r: &J) -> String {
    let p = pts(get(r, "poly")).first().copied().unwrap_or([f64::NAN, f64::NAN]);
    format!("{}:{},{}", sstr(get(r, "storey")), num_str(js::round(p[0])), num_str(js::round(p[1])))
}
/// → (findings, counted)
pub fn room_checks(input: &J, v: &CleanLimits) -> (Vec<J>, usize) {
    let mut out = Vec::new();
    let mut n = 0;
    for r in list(get(input, "rooms")) {
        let area = num(get(r, "area"));
        if area / 1e6 < v.v("roomMin") {
            continue;
        }
        n += 1;
        let mut st = Vec::new();
        let labels = room_labels(r, &mut st);
        if v.v("roomLive") > 0.0 && area / 1e6 < v.v("roomLive") && !is_small_room_name(&labels) {
            out.push(mk(
                "rooms",
                "roomsmall",
                "look",
                &format!("{}:small", room_id(r)),
                vars(vec![
                    ("name", jopt(get(r, "name"))),
                    ("min", crate::jsv::jnum(v.v("roomLive"))),
                    ("area", json!(room_area_text(area / 1e6, false))),
                ]),
                vec![fig("area", area / 1e6, "m2"), fig("limit", v.v("roomLive"), "m2")],
                &room_guids(r),
                get(r, "storey"),
            ));
        }
        if !room_has_way_in(r, input) {
            out.push(mk(
                "rooms",
                "nodoor",
                "act",
                &room_id(r),
                vars(vec![("name", jopt(get(r, "name")))]),
                vec![fig("area", area / 1e6, "m2")],
                &room_guids(r),
                get(r, "storey"),
            ));
        }
    }
    (out, n)
}
fn room_guids(r: &J) -> Vec<Option<&str>> {
    let mut g: Vec<Option<&str>> = vec![get(r, "guid").and_then(J::as_str)];
    g.extend(list(get(r, "walls")).iter().map(J::as_str));
    g
}

/// The least clear height over the walking surface: (height, slab index, walking point).
pub fn headroom_of(item: &J, slabs: &[J]) -> Option<(f64, usize, [f64; 3])> {
    let own: HashSet<String> = list(get(item, "parts")).iter().map(|x| sval(Some(x))).collect();
    let mut best: Option<(f64, usize, [f64; 3])> = None;
    for p in list(get(item, "walk")) {
        let (x, y, z) = (num(get(p, "x")), num(get(p, "y")), num(get(p, "z")));
        for (i, s) in slabs.iter().enumerate() {
            let z0 = num(get(s, "z0"));
            if own.contains(&sval(get(s, "guid"))) || z0 <= z + 1.0 {
                continue;
            }
            if !on_solid(&pts(get(s, "poly")), &rings(get(s, "holes")), [x, y]) {
                continue;
            }
            let h = z0 - z;
            if best.is_none_or(|b| h < b.0) {
                best = Some((h, i, [x, y, z]));
            }
        }
    }
    best
}

fn has_cov(covered: &HashSet<String>, g: &str, k: &str) -> bool {
    covered.contains(&format!("{g}|{k}"))
}
pub fn stair_checks(input: &J, v: &CleanLimits) -> Vec<J> {
    let mut out = Vec::new();
    let covered: HashSet<String> = list(get(input, "covered")).iter().map(|x| sval(Some(x))).collect();
    let slabs: Vec<J> = list(get(input, "slabs")).to_vec();
    for s in list(get(input, "stairs")) {
        let vs = vars(vec![("name", jopt(get(s, "name")))]);
        let guid = sval(get(s, "guid"));
        let g = [Some(guid.as_str())];
        let (width, riser, tread) = (num(get(s, "width")), num(get(s, "riser")), num(get(s, "tread")));
        if width < v.v("stairWidth") - 0.5 && !has_cov(&covered, &guid, "width") {
            out.push(mk(
                "stairs",
                "stairnarrow",
                "look",
                &guid,
                vs.clone(),
                vec![mm("width", width), mm("limit", v.v("stairWidth"))],
                &g,
                None,
            ));
        }
        if get(s, "kind").and_then(J::as_str) != Some("spiral") {
            if riser > v.v("stairRiser") + 0.5 && !has_cov(&covered, &guid, "riser") {
                out.push(mk(
                    "stairs",
                    "riserhigh",
                    "look",
                    &guid,
                    vs.clone(),
                    vec![mm("riser", riser), mm("limit", v.v("stairRiser"))],
                    &g,
                    None,
                ));
            }
            if tread < v.v("stairTread") - 0.5 && !has_cov(&covered, &guid, "tread") {
                out.push(mk(
                    "stairs",
                    "treadshort",
                    "look",
                    &guid,
                    vs.clone(),
                    vec![mm("tread", tread), mm("limit", v.v("stairTread"))],
                    &g,
                    None,
                ));
            }
        }
        let present = |k: &str| !matches!(get(s, k), None | Some(J::Null));
        if present("narrow") && num(get(s, "narrow")) < num(get(s, "narrowMin")) - 0.5 {
            out.push(mk(
                "stairs",
                "treadnarrow",
                "look",
                &guid,
                vs.clone(),
                vec![mm("tread", num(get(s, "narrow"))), mm("limit", num(get(s, "narrowMin")))],
                &g,
                None,
            ));
        }
        if let Some(wd) = get(s, "winders").filter(|x| truthy(Some(x))) {
            let gm = get(wd, "goingMin");
            if !matches!(gm, None | Some(J::Null)) && num(get(wd, "going")) < num(gm) - 0.5 {
                out.push(mk(
                    "stairs",
                    "windergoing",
                    "look",
                    &guid,
                    vs.clone(),
                    vec![mm("tread", num(get(wd, "going"))), mm("limit", num(gm))],
                    &g,
                    None,
                ));
            }
            if num(get(wd, "narrow")) < num(get(wd, "narrowMin")) - 0.5 {
                out.push(mk(
                    "stairs",
                    "windernarrow",
                    "look",
                    &guid,
                    vs.clone(),
                    vec![mm("tread", num(get(wd, "narrow"))), mm("limit", num(get(wd, "narrowMin")))],
                    &g,
                    None,
                ));
            }
        }
        if let Some(c) = get(s, "cant").filter(|x| truthy(Some(x))) {
            if num(get(c, "held")) < num(get(c, "treads")) {
                let mut vv = vs.clone();
                vv.insert("side".into(), jopt(get(c, "side")));
                vv.insert("n".into(), crate::jsv::jnum(num(get(c, "treads")) - num(get(c, "held"))));
                vv.insert("all".into(), jopt(get(c, "treads")));
                out.push(mk("stairs", "cantnowall", "act", &guid, vv, vec![], &g, None));
            }
        }
        if let Some((h, si, _)) = headroom_of(s, &slabs) {
            if h < v.v("headroom") - 0.5 && !has_cov(&covered, &guid, "headroom") {
                let slab = &slabs[si];
                let mut vv = vs.clone();
                vv.insert("over".into(), jopt(get(slab, "name")));
                let sg = get(slab, "guid").and_then(J::as_str);
                out.push(mk(
                    "stairs",
                    "stairhead",
                    "act",
                    &guid,
                    vv,
                    vec![mm("clear", h), mm("limit", v.v("headroom"))],
                    &[Some(guid.as_str()), sg],
                    None,
                ));
            }
        }
    }
    for r in list(get(input, "ramps")) {
        let vs = vars(vec![("name", jopt(get(r, "name")))]);
        let guid = sval(get(r, "guid"));
        let g = [Some(guid.as_str())];
        let rule_set = get(r, "ruleSet");
        if let Some(J::Array(broken)) = get(r, "ruleBroken").filter(|x| truthy(Some(x))) {
            for c in broken {
                let mut vv = vs.clone();
                vv.insert("rule".into(), jopt(get(c, "word")));
                vv.insert("set".into(), jopt(rule_set));
                let unit = sval(get(c, "unit"));
                out.push(mk(
                    "stairs",
                    "ramprule",
                    "look",
                    &format!("{guid}.{}", sval(get(c, "rule"))),
                    vv,
                    vec![fig("measured", num(get(c, "measured")), &unit), fig("allowed", num(get(c, "allowed")), &unit)],
                    &g,
                    None,
                ));
            }
        } else if rule_set.is_some() {
            // passes its rule set
        } else if num(get(r, "slope")) < v.v("rampSlope") - 1e-6 {
            out.push(mk(
                "stairs",
                "rampsteep",
                "look",
                &guid,
                vs.clone(),
                vec![fig("slope", num(get(r, "slope")), "ratio"), fig("limit", v.v("rampSlope"), "ratio")],
                &g,
                None,
            ));
        }
        if rule_set.is_none() && num(get(r, "width")) < v.v("rampWidth") - 0.5 {
            out.push(mk(
                "stairs",
                "rampnarrow",
                "look",
                &guid,
                vs.clone(),
                vec![mm("width", num(get(r, "width"))), mm("limit", v.v("rampWidth"))],
                &g,
                None,
            ));
        }
        if let Some((h, si, _)) = headroom_of(r, &slabs) {
            if h < v.v("headroom") - 0.5 {
                let slab = &slabs[si];
                let mut vv = vs.clone();
                vv.insert("over".into(), jopt(get(slab, "name")));
                out.push(mk(
                    "stairs",
                    "ramphead",
                    "act",
                    &guid,
                    vv,
                    vec![mm("clear", h), mm("limit", v.v("headroom"))],
                    &[Some(guid.as_str()), get(slab, "guid").and_then(J::as_str)],
                    None,
                ));
            }
        }
    }
    out
}

/// A level (not the lowest one that holds a floor or a room) that no stair or ramp end names.
pub fn stair_level_checks(input: &J) -> Vec<J> {
    let mut out = Vec::new();
    let mut reached: HashSet<String> = HashSet::new();
    for s in list(get(input, "stairs")).iter().chain(list(get(input, "ramps"))) {
        for e in list(get(s, "ends")) {
            if truthy(Some(e)) && !matches!(get(e, "storey"), None | Some(J::Null)) {
                reached.insert(key(get(e, "storey")));
            }
        }
    }
    let mut used: HashSet<String> = HashSet::new();
    for s in list(get(input, "slabs")) {
        if truthy(get(s, "edge")) && get(s, "kind").and_then(J::as_str) == Some("floor") {
            if !matches!(get(s, "storey"), None | Some(J::Null)) {
                used.insert(format!("s{}", sval(get(s, "storey"))));
            } else {
                used.insert(key(get(s, "level")));
            }
        }
    }
    let levels = list(get(input, "levels"));
    let by_level: HashMap<String, &J> = levels.iter().map(|l| (key(get(l, "storey")), l)).collect();
    let mut hold: Vec<String> = Vec::new();
    for l in levels {
        if used.contains(&format!("s{}", sval(get(l, "storey")))) || used.contains(&key(get(l, "elev"))) {
            let k = key(get(l, "storey"));
            if !hold.contains(&k) {
                hold.push(k);
            }
        }
    }
    for r in list(get(input, "rooms")) {
        let k = key(get(r, "storey"));
        if by_level.contains_key(&k) && !hold.contains(&k) {
            hold.push(k);
        }
    }
    let mut groups: Vec<(String, Vec<&J>)> = Vec::new();
    for st in &hold {
        let Some(l) = by_level.get(st) else { continue };
        let b = match get(l, "building") {
            Some(x) if truthy(Some(x)) => sval(Some(x)),
            _ => String::new(),
        };
        match groups.iter_mut().find(|g| g.0 == b) {
            Some(g) => g.1.push(l),
            None => groups.push((b, vec![l])),
        }
    }
    for (_, mut ls) in groups {
        if ls.len() < 2 {
            continue;
        }
        ls.sort_by(|a, b| num(get(a, "elev")).partial_cmp(&num(get(b, "elev"))).unwrap_or(std::cmp::Ordering::Equal));
        for l in ls.iter().skip(1) {
            if !reached.contains(&key(get(l, "storey"))) {
                out.push(mk(
                    "stairs",
                    "nostairlevel",
                    "look",
                    &format!("lvl:{}", sstr(get(l, "storey"))),
                    vars(vec![("name", jopt(get(l, "name")))]),
                    vec![],
                    &[],
                    get(l, "storey"),
                ));
            }
        }
    }
    out
}

/// The edges of the floors a person drew: one finding a floor, with the unguarded length and the biggest drop.
pub fn edge_checks(input: &J, v: &CleanLimits) -> Vec<J> {
    let mut out = Vec::new();
    struct Seen {
        p: Pt,
        top: f64,
        by: String,
    }
    let mut seen: Vec<Seen> = Vec::new();
    let floors: Vec<&J> = list(get(input, "slabs")).iter().filter(|s| get(s, "kind").and_then(J::as_str) == Some("floor")).collect();
    let access: Vec<&J> = list(get(input, "stairs")).iter().chain(list(get(input, "ramps"))).collect();
    let accessed = |p: Pt, z: f64| {
        access.iter().any(|s| {
            list(get(s, "ends")).iter().any(|e| {
                (num(get(e, "z")) - z).abs() <= 60.0
                    && (num(get(e, "x")) - p[0]).hypot(num(get(e, "y")) - p[1])
                        <= (if truthy(get(s, "width")) { num(get(s, "width")) } else { 900.0 }) / 2.0 + 150.0
            })
        })
    };
    let solids: Vec<&J> = list(get(input, "solids")).iter().collect();
    let guards: Vec<&J> = list(get(input, "guards")).iter().collect();
    let guarded = |p: Pt, top: f64| {
        for w in &solids {
            if seg_dist(p, pt(get(w, "a")), pt(get(w, "b"))) <= num(get(w, "t")) / 2.0 + 150.0
                && num(get(w, "z0")) <= top + 100.0
                && num(get(w, "z1")) >= top + v.v("guardHeight") - 1.0
            {
                return true;
            }
        }
        for g in &guards {
            if (num(get(g, "z")) - top).abs() > 300.0 || num(get(g, "height")) < v.v("guardHeight") - 1.0 {
                continue;
            }
            let gp = pts(get(g, "points"));
            for i in 0..gp.len().saturating_sub(1) {
                if seg_dist(p, gp[i], gp[i + 1]) <= 200.0 {
                    return true;
                }
            }
        }
        false
    };
    for (fi, f) in floors.iter().enumerate() {
        if !truthy(get(f, "edge")) {
            continue;
        }
        let poly = pts(get(f, "poly"));
        let (f_z1, f_level) = (num(get(f, "z1")), n_or0(get(f, "level")));
        let (mut open, mut drop, mut raised, mut sunk) = (0.0f64, 0.0f64, 0usize, 0usize);
        let mut other: Option<String> = None;
        let mut to_level = false;
        let f_guid = sval(get(f, "guid"));
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 50.0 {
                continue;
            }
            let n = max(1.0, (len / 150.0).ceil()) as usize;
            let step = len / n as f64;
            let (mut nx, mut ny) = ((b[1] - a[1]) / len, -(b[0] - a[0]) / len);
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if in_poly([mid[0] + nx, mid[1] + ny], &poly) {
                nx = -nx;
                ny = -ny;
            }
            for k in 0..n {
                let t = (k as f64 + 0.5) / n as f64;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let q = [p[0] + nx * 40.0, p[1] + ny * 40.0];
                let mut beside: Option<&J> = None;
                for (si, s) in floors.iter().enumerate() {
                    if si == fi {
                        continue;
                    }
                    let sl = n_or0(get(s, "level"));
                    let s_z1 = num(get(s, "z1"));
                    if (sl - f_level).abs() < 1.0
                        && s_z1 <= f_z1 + 2000.0
                        && on_solid(&pts(get(s, "poly")), &rings(get(s, "holes")), q)
                        && beside.is_none_or(|b| s_z1 > num(get(b, "z1")))
                    {
                        beside = Some(s);
                    }
                }
                let (d, top, is_sunk) = match beside {
                    Some(bs) => {
                        let bz = num(get(bs, "z1"));
                        ((f_z1 - bz).abs(), max(f_z1, bz), bz > f_z1)
                    }
                    None => (f_z1 - num(get(f, "level")), f_z1, false),
                };
                if !(d > v.v("guardDrop") + 0.5) {
                    continue;
                }
                if accessed(p, top) || guarded(p, top) {
                    continue;
                }
                if seen.iter().any(|s| (s.top - top).abs() < 60.0 && (s.p[0] - p[0]).hypot(s.p[1] - p[1]) < 100.0 && s.by != f_guid) {
                    continue;
                }
                seen.push(Seen { p, top, by: f_guid.clone() });
                open += step;
                if d > drop {
                    drop = d;
                }
                if is_sunk {
                    sunk += 1;
                    if other.is_none() {
                        other = beside.map(|b| sval(get(b, "guid")));
                    }
                } else {
                    raised += 1;
                    match beside {
                        None => to_level = true,
                        Some(b) => {
                            if other.is_none() {
                                other = Some(sval(get(b, "guid")));
                            }
                        }
                    }
                }
            }
        }
        if open >= 300.0 {
            let kind = if sunk > raised {
                "edgesunk"
            } else if to_level {
                "edgelevel"
            } else {
                "edgeraised"
            };
            out.push(mk(
                "edges",
                kind,
                "act",
                &f_guid,
                vars(vec![("name", jopt(get(f, "name")))]),
                vec![mm("drop", drop), mm("openLength", open), mm("limit", v.v("guardDrop")), mm("guard", v.v("guardHeight"))],
                &[Some(f_guid.as_str()), other.as_deref()],
                None,
            ));
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ a way in, a bedroom's window
fn open_air_re() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)(^|[^\p{L}])(courtyard|light\s*-?\s*well|patio|terrace|terraza|terrasse|balcony|balc[oó]n|balcon|porch|deck|yard|garden|jard[ií]n|cour)(?![\p{L}])").ok()
    })
    .as_ref()
}
struct RoomRef<'a> {
    j: &'a J,
    poly: Vec<Pt>,
    holes: Vec<Vec<Pt>>,
}
fn in_room(list: &[&RoomRef], p: Pt) -> bool {
    list.iter().any(|r| in_poly(p, &r.poly) && !r.holes.iter().any(|h| in_poly(p, h)))
}
fn inside_by_rooms(w: &Wall, rooms: Option<&Vec<RoomRef>>, walls: &[Wall]) -> bool {
    let Some(list) = rooms else { return false };
    if !(w.len > 0.0) {
        return false;
    }
    let indoor: Vec<&RoomRef> = list
        .iter()
        .filter(|r| {
            let mut st = Vec::new();
            let labels = room_labels(r.j, &mut st);
            let text: String = labels.iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
            !open_air_re().is_some_and(|re| re.is_match(&text).unwrap_or(false))
        })
        .collect();
    let wk = w.skey();
    let others: Vec<&Wall> = walls.iter().filter(|o| o.guid != w.guid && o.skey() == wk).collect();
    let in_wall = |p: Pt| {
        others.iter().any(|o| {
            let n = if o.bulge != 0.0 { 24 } else { 1 };
            (0..n).any(|i| {
                seg_dist(p, wall_point(o, o.len * i as f64 / n as f64), wall_point(o, o.len * (i + 1) as f64 / n as f64)) <= o.t / 2.0 + 1.0
            })
        })
    };
    let reach = w.t / 2.0 + 60.0;
    let mut both = 0;
    let fr: &[f64] = if w.len < 600.0 { &[0.5] } else { &[0.2, 0.35, 0.5, 0.65, 0.8] };
    for f in fr {
        let s = w.len * f;
        let p = wall_point(w, s);
        let q = wall_point(w, min(w.len, s + 5.0));
        let q0 = wall_point(w, max(0.0, s - 5.0));
        let (dx, dy) = (q[0] - q0[0], q[1] - q0[1]);
        let l = {
            let h = dx.hypot(dy);
            if h == 0.0 || h.is_nan() { 1.0 } else { h }
        };
        let n = [-dy / l, dx / l];
        let sides: Vec<Pt> = [1.0, -1.0].iter().map(|k| [p[0] + n[0] * reach * k, p[1] + n[1] * reach * k]).collect();
        let found: Vec<bool> = sides.iter().map(|c| in_room(&indoor, *c)).collect();
        if found[0] && found[1] {
            both += 1;
        } else if !sides.iter().enumerate().any(|(i, c)| !found[i] && in_wall(*c)) {
            return false;
        }
    }
    both > 0
}
/// Which walls are outside walls: the file says so (`external`), or at least two of three points along the wall have a
/// closed room on one side and none on the other. → the GlobalIds, in the order found.
pub fn outside_walls(input: &J) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let walls: Vec<Wall> = list(get(input, "walls")).iter().map(Wall::parse).collect();
    let mut rooms: HashMap<String, Vec<RoomRef>> = HashMap::new();
    for r in list(get(input, "rooms")) {
        rooms.entry(key(get(r, "storey"))).or_default().push(RoomRef { j: r, poly: pts(get(r, "poly")), holes: rings(get(r, "holes")) });
    }
    for w in &walls {
        let list = rooms.get(&w.skey());
        if w.external && !inside_by_rooms(w, list, &walls) {
            out.push(w.guid.clone());
            continue;
        }
        if w.external {
            continue;
        }
        let Some(list) = list else { continue };
        if !(w.len > 0.0) {
            continue;
        }
        let all: Vec<&RoomRef> = list.iter().collect();
        let reach = w.t / 2.0 + 60.0;
        let mut hits = 0;
        let samples: &[f64] = if w.len < 600.0 { &[0.5] } else { &[0.25, 0.5, 0.75] };
        for f in samples {
            let s = w.len * f;
            let p = wall_point(w, s);
            let q = wall_point(w, min(w.len, s + 5.0));
            let q0 = wall_point(w, max(0.0, s - 5.0));
            let (dx, dy) = (q[0] - q0[0], q[1] - q0[1]);
            let l = {
                let h = dx.hypot(dy);
                if h == 0.0 || h.is_nan() { 1.0 } else { h }
            };
            let n = [-dy / l, dx / l];
            if in_room(&all, [p[0] + n[0] * reach, p[1] + n[1] * reach]) != in_room(&all, [p[0] - n[0] * reach, p[1] - n[1] * reach]) {
                hits += 1;
            }
        }
        if hits >= min(2.0, samples.len() as f64) as usize {
            out.push(w.guid.clone());
        }
    }
    out
}
/// A door, or a full-height gap at floor level: a way in.
pub fn way_in(o: &J) -> bool {
    let kind = get(o, "kind").and_then(J::as_str).unwrap_or("");
    kind == "door" || (kind == "gap" && num(get(o, "sillAbs")) <= 50.0 && num(get(o, "height")) >= 1800.0)
}
/// No way into the building: a building with outside walls, and not one door (or full-height gap) in any of them.
pub fn entry_checks(input: &J) -> Vec<J> {
    let mut out = Vec::new();
    let outside: HashSet<String> = outside_walls(input).into_iter().collect();
    let walls: Vec<Wall> = list(get(input, "walls")).iter().map(Wall::parse).collect();
    let mut groups: Vec<(String, Vec<&Wall>)> = Vec::new();
    for w in &walls {
        match groups.iter_mut().find(|g| g.0 == w.building) {
            Some(g) => g.1.push(w),
            None => groups.push((w.building.clone(), vec![w])),
        }
    }
    let strangers = list(get(input, "doorPoints"));
    for (b, lst) in groups {
        let mine: Vec<&&Wall> = lst.iter().filter(|w| outside.contains(&w.guid)).collect();
        if mine.is_empty() {
            continue;
        }
        let guids: HashSet<&str> = mine.iter().map(|w| w.guid.as_str()).collect();
        let storeys: HashSet<String> = lst.iter().map(|w| w.skey()).collect();
        let has = list(get(input, "openings")).iter().any(|o| guids.contains(sval(get(o, "wall")).as_str()) && way_in(o))
            || strangers.iter().any(|d| storeys.contains(&key(get(d, "storey"))));
        if has {
            continue;
        }
        let g: Vec<Option<&str>> = mine.iter().take(12).map(|w| Some(w.guid.as_str())).collect();
        out.push(mk(
            "openings",
            "nodoorin",
            "act",
            &format!("b{b}"),
            vars(vec![("name", json!(lst[0].building_name))]),
            vec![fig("outsideWalls", mine.len() as f64, "count")],
            &g,
            mine[0].storey.as_ref(),
        ));
    }
    out
}
/// Words that name a bedroom in an IfcSpace's number, name, long name or object type. English only.
pub fn is_bedroom_name(texts: &[&str]) -> bool {
    static R: OnceLock<Option<(Re, Re, Re)>> = OnceLock::new();
    let res = R.get_or_init(|| {
        Some((
            Re::new(r"(?i)\b(bed\s*-?\s*rooms?|bedrooms?|bdrms?)\b").ok()?,
            Re::new(r"(?i)\b(master|br\s*-?\s*\d*|bed\s*\d+)\b").ok()?,
            Re::new(r"(?i)\b(bath(room)?s?|closet|wic|toilet|wc|ensuite|en-suite|hall(way)?|lobby|laundry|garage|corridor)\b").ok()?,
        ))
    });
    let Some((a, b, c)) = res.as_ref() else { return false };
    let s = texts.iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" ");
    if a.is_match(&s) {
        return true;
    }
    if !b.is_match(&s) {
        return false;
    }
    !c.is_match(&s)
}
/// A bedroom with no window in an outside wall that bounds it. → (findings, counted)
pub fn bedroom_checks(input: &J) -> (Vec<J>, usize) {
    let mut out = Vec::new();
    let outside: HashSet<String> = outside_walls(input).into_iter().collect();
    let walls: Vec<Wall> = list(get(input, "walls")).iter().map(Wall::parse).collect();
    let by_guid: HashMap<&str, &Wall> = walls.iter().map(|w| (w.guid.as_str(), w)).collect();
    let mut n = 0;
    for r in list(get(input, "rooms")) {
        let mut st = Vec::new();
        let labels = room_labels(r, &mut st);
        if !is_bedroom_name(&labels) {
            continue;
        }
        n += 1;
        let mut rs = vec![pts(get(r, "poly"))];
        rs.extend(rings(get(r, "holes")));
        let near = |p: Pt, d: f64| rs.iter().any(|g| ring_dist(p, g) <= d);
        let rkey = key(get(r, "storey"));
        let ok = list(get(input, "openings")).iter().any(|o| {
            let Some(w) = by_guid.get(sval(get(o, "wall")).as_str()) else { return false };
            if get(o, "kind").and_then(J::as_str) != Some("window") || w.skey() != rkey || !outside.contains(&w.guid) {
                return false;
            }
            let (offset, width) = (num(get(o, "offset")), num(get(o, "width")));
            [0.25, 0.5, 0.75].iter().any(|f| near(wall_point(w, offset + width * f), w.t / 2.0 + 40.0))
        });
        if !ok {
            out.push(mk(
                "rooms",
                "bedwindow",
                "act",
                &room_id(r),
                vars(vec![("name", jopt(get(r, "name")))]),
                vec![fig("area", num(get(r, "area")) / 1e6, "m2")],
                &room_guids(r),
                get(r, "storey"),
            ));
        }
    }
    (out, n)
}

/// The findings of the modules that are not in this tree (door-clear, ceiling-terminals, beam-bearing, off-drawing,
/// outside-shell), as the caller made them.
#[derive(Clone, Debug)]
pub struct Extra {
    /// shell and off-drawing findings come first
    pub before: Vec<J>,
    /// beam-bearing, door-clear and ceiling-terminal findings, after the checks of this module
    pub after: Vec<J>,
    /// `counted` keys of those modules: beams, doors, doorThings, ceilingTerminals, shellParts
    pub counted: Map<String, J>,
    /// beam-bearing's free ends
    pub free_ends: Vec<J>,
    /// off-drawing's { counted, skipped }
    pub off_drawing: J,
}
impl Default for Extra {
    /// What the JavaScript answers when the input carries nothing for those modules.
    fn default() -> Self {
        let counted: Map<String, J> = [
            ("beams", json!(0)),
            ("doors", json!(0)),
            ("doorThings", json!(0)),
            ("ceilingTerminals", json!({"terminals": 0, "ceilings": 0, "noGrid": 0, "noCeiling": 0, "notFlat": 0})),
            ("shellParts", json!(0)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        Extra {
            before: Vec::new(),
            after: Vec::new(),
            counted,
            free_ends: Vec::new(),
            off_drawing: json!({"counted": {"walls": 0, "columns": 0, "levels": 0}, "skipped": {"levels": 0, "elements": 0, "curved": 0}}),
        }
    }
}

/// `runDesignChecks(input, limits)` with the findings of the other modules supplied: `{ findings, freeEnds, offDrawing,
/// counted, skipped }`. The order is the JavaScript's: shell and off-drawing findings (`extra.before`), the checks of this module,
/// then `extra.after`; then a stable sort that puts 'act' before 'look'.
pub fn run_design_checks(input: &J, limits: &J, extra: &Extra) -> J {
    let c = clean_limits(limits);
    let (rooms, n_rooms) = room_checks(input, &c);
    let (beds, n_beds) = bedroom_checks(input);
    let mut findings: Vec<J> = extra.before.clone();
    findings.extend(opening_checks(input, &c));
    findings.extend(entry_checks(input));
    findings.extend(rooms);
    findings.extend(beds);
    findings.extend(stair_checks(input, &c));
    findings.extend(stair_level_checks(input));
    findings.extend(edge_checks(input, &c));
    findings.extend(extra.after.iter().cloned());
    for f in findings.iter_mut() {
        if let J::Object(m) = f {
            if !truthy(m.get("basis")) {
                let kind = m.get("kind").and_then(J::as_str).unwrap_or("").to_string();
                m.insert("basis".into(), basis_of(&kind, &c));
            }
        }
    }
    findings.sort_by_key(|f| match f.get("level").and_then(J::as_str) {
        Some("act") => 0,
        _ => 1,
    });
    let shaped: HashSet<String> =
        list(get(input, "walls")).iter().filter(|w| truthy(get(w, "shaped"))).map(|w| sval(get(w, "guid"))).collect();
    let n_open = list(get(input, "openings")).iter().filter(|o| get(o, "kind").and_then(J::as_str) != Some("gap")).count();
    let n_shaped = list(get(input, "openings"))
        .iter()
        .filter(|o| shaped.contains(&sval(get(o, "wall"))) && get(o, "kind").and_then(J::as_str) != Some("gap"))
        .count();
    let skipped: Vec<J> = if n_shaped > 0 { vec![json!({"kind": "shapedwall", "n": n_shaped})] } else { vec![] };
    let mut counted = extra.counted.clone();
    for (k, v) in [
        ("openings", json!(n_open)),
        ("rooms", json!(n_rooms)),
        ("bedrooms", json!(n_beds)),
        ("stairs", json!(list(get(input, "stairs")).len())),
        ("ramps", json!(list(get(input, "ramps")).len())),
        ("floors", json!(list(get(input, "slabs")).iter().filter(|s| truthy(get(s, "edge"))).count())),
    ] {
        counted.insert(k.to_string(), v);
    }
    json!({
        "findings": findings,
        "freeEnds": extra.free_ends,
        "offDrawing": extra.off_drawing,
        "counted": counted,
        "skipped": skipped,
    })
}

// ------------------------------------------------------------------------------------------------ fixtures against a table (MW.1259)
pub const FIXTURE_KINDS: [&str; 7] = ["toilet", "basin", "shower", "bath", "sink", "urinal", "fountain"];
pub const FIXTURE_TEXT_MAX: usize = 20000;
fn fixture_role(r: &str) -> Option<&'static str> {
    Some(match r {
        "wc" => "toilet",
        "basin" => "basin",
        "shower" => "shower",
        "bath" => "bath",
        "sink" => "sink",
        _ => return None,
    })
}
fn kind_names(k: &str) -> Option<&'static str> {
    Some(match k {
        "toilet" | "wc" => "toilet",
        "basin" | "washbasin" | "lavatory" => "basin",
        "shower" => "shower",
        "bath" | "bathtub" => "bath",
        "sink" => "sink",
        "urinal" => "urinal",
        "drinking fountain" | "fountain" => "fountain",
        _ => return None,
    })
}
/// `kindNamed(s)`: the fixture kind a table line names, or None.
pub fn kind_named(s: &str) -> Option<&'static str> {
    let low = js::lower(s);
    let k = low.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    kind_names(&k).or_else(|| kind_names(k.strip_suffix('s').unwrap_or(&k)))
}
fn sanitary_type(s: &str) -> Option<&'static str> {
    Some(match s {
        "TOILETPAN" => "toilet",
        "WASHHANDBASIN" => "basin",
        "SHOWER" => "shower",
        "BATH" => "bath",
        "SINK" => "sink",
        "URINAL" => "urinal",
        _ => return None,
    })
}
/// What fixture a piece is: the person's mark first, then its family, then whole words of its name, then the class's own type.
pub fn fixture_kind_of(piece: &J, marks: &J) -> Option<&'static str> {
    let guid = sval(get(piece, "guid"));
    let marked = truthy(get(piece, "guid")) && truthy(get(marks, &guid));
    if marked {
        return role_of(piece, marks).and_then(|r| fixture_role(&r));
    }
    let fam_piece = json!({"family": get(piece, "family").cloned().unwrap_or(J::Null)});
    if let Some(k) = role_of(&fam_piece, &J::Object(Map::new())).and_then(|r| fixture_role(&r)) {
        return Some(k);
    }
    let family = sval(get(piece, "family"));
    let fam = family.strip_prefix("generic:").unwrap_or(&family);
    let (name, label) = (sval(get(piece, "name")), sval(get(piece, "label")));
    let text = format!(" {} ", words_of(&[&name, &label, fam]).join(" "));
    for (kind, words) in FIXTURE_WORDS {
        if words.iter().any(|w| text.contains(&format!(" {w} "))) {
            return Some(kind);
        }
    }
    if let Some(role) = role_of(piece, &J::Object(Map::new())) {
        return fixture_role(&role);
    }
    sanitary_type(&sval(get(piece, "sanitary")))
}
/// The typed table: one line 'kind, level, wanted' (comma, semicolon or tab; a header line allowed; level All or empty =
/// every level). → { rows: [{ line, kind, level, wanted }], errors: [{ line, code, text }] }
pub fn fixture_table(text: &str) -> J {
    let (mut rows, mut errors): (Vec<J>, Vec<J>) = (Vec::new(), Vec::new());
    let mut first = true;
    let body: String = {
        let u: Vec<u16> = text.encode_utf16().take(FIXTURE_TEXT_MAX).collect();
        String::from_utf16_lossy(&u)
    };
    let mut lines: Vec<&str> = Vec::new();
    let mut rest: &str = &body;
    loop {
        match rest.find(['\r', '\n']) {
            Some(i) => {
                lines.push(&rest[..i]);
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
            }
            None => {
                lines.push(rest);
                break;
            }
        }
    }
    let digits = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_digit());
    for (i, raw) in lines.iter().enumerate() {
        let line = js::trim(raw);
        if line.is_empty() {
            continue;
        }
        let sep = if line.contains('\t') {
            '\t'
        } else if line.contains(';') {
            ';'
        } else {
            ','
        };
        let mut parts: Vec<String> = line.split(sep).map(|x| js::trim(x).to_string()).collect();
        while parts.len() > 3 && parts.last().is_some_and(String::is_empty) {
            parts.pop();
        }
        let last = parts.last().cloned().unwrap_or_default();
        let header = first && parts.len() >= 2 && kind_named(&parts[0]).is_none() && !(digits(&last, usize::MAX));
        first = false;
        if header {
            continue;
        }
        let bad = |code: &str| json!({"line": i + 1, "code": code, "text": js::slice16(line, 120)});
        if parts.len() < 3 {
            errors.push(bad("parts"));
            continue;
        }
        let kind = kind_named(&parts[0]);
        let wanted = last.clone();
        let joiner = if sep == '\t' { " ".to_string() } else { format!("{sep} ") };
        let level = js::trim(&parts[1..parts.len() - 1].join(&joiner)).to_string();
        let Some(kind) = kind else {
            errors.push(bad("kind"));
            continue;
        };
        if !digits(&wanted, 6) {
            errors.push(bad("wanted"));
            continue;
        }
        rows.push(json!({"line": i + 1, "kind": kind, "level": if js::lower(&level) == "all" { String::new() } else { level }, "wanted": wanted.parse::<f64>().unwrap_or(0.0)}));
    }
    json!({"rows": rows, "errors": errors})
}
/// pieces: [{ guid, family, name, sanitary?, storey, level (name) }] → [{ kind, level, storey, guid }]
pub fn fixture_count(pieces: &[J], marks: &J) -> Vec<J> {
    let mut out = Vec::new();
    for p in pieces {
        if let Some(kind) = fixture_kind_of(p, marks) {
            out.push(json!({"kind": kind, "level": sval(get(p, "level")), "storey": jopt(get(p, "storey")), "guid": jopt(get(p, "guid"))}));
        }
    }
    out
}
/// → { lines, unnamed } (see the JavaScript). `levels` = [{ storey, name }]; a level is matched by name without regard to case.
pub fn fixture_compare(rows: &[J], found: &[J], levels: &[J]) -> J {
    let same = |a: &str, b: &str| js::lower(a) == js::lower(b);
    let mut lines = Vec::new();
    for r in rows {
        let (kind, level, wanted) = (sval(get(r, "kind")), sval(get(r, "level")), num(get(r, "wanted")));
        let mine: Vec<&J> =
            found.iter().filter(|f| sval(get(f, "kind")) == kind && (level.is_empty() || same(&sval(get(f, "level")), &level))).collect();
        let lv = if level.is_empty() { None } else { levels.iter().find(|l| same(&sval(get(l, "name")), &level)) };
        let mut m = r.as_object().cloned().unwrap_or_default();
        m.insert("found".into(), json!(mine.len()));
        m.insert("diff".into(), crate::jsv::jnum(mine.len() as f64 - wanted));
        m.insert("guids".into(), J::Array(mine.iter().map(|f| jopt(get(f, "guid"))).collect()));
        m.insert("storey".into(), lv.map_or(J::Null, |l| jopt(get(l, "storey"))));
        m.insert("noLevel".into(), json!(!level.is_empty() && lv.is_none()));
        lines.push(J::Object(m));
    }
    let mut rest: Vec<(String, Map<String, J>)> = Vec::new();
    for f in found {
        let (fk, fl) = (sval(get(f, "kind")), sval(get(f, "level")));
        if rows.iter().any(|r| sval(get(r, "kind")) == fk && (sval(get(r, "level")).is_empty() || same(&fl, &sval(get(r, "level"))))) {
            continue;
        }
        let k = format!("{fk}|{fl}");
        let at = match rest.iter().position(|x| x.0 == k) {
            Some(i) => i,
            None => {
                let mut m = Map::new();
                m.insert("kind".into(), json!(fk));
                m.insert("level".into(), json!(fl));
                m.insert("storey".into(), jopt(get(f, "storey")));
                m.insert("found".into(), json!(0));
                m.insert("guids".into(), J::Array(vec![]));
                rest.push((k, m));
                rest.len() - 1
            }
        };
        let g = &mut rest[at].1;
        let n = g.get("found").and_then(J::as_i64).unwrap_or(0) + 1;
        g.insert("found".into(), json!(n));
        if let Some(J::Array(a)) = g.get_mut("guids") {
            a.push(jopt(get(f, "guid")));
        }
    }
    json!({"lines": lines, "unnamed": rest.into_iter().map(|x| J::Object(x.1)).collect::<Vec<_>>()})
}
/// `readTypedLimits()`: the typed limits as stored; there is no browser storage here, so `stored` is the text read from it.
pub fn read_typed_limits(stored: Option<&str>) -> J {
    match stored.and_then(|s| serde_json::from_str::<J>(s).ok()) {
        Some(v) if truthy(Some(&v)) => v,
        _ => J::Object(Map::new()),
    }
}

/// A wall record of the JavaScript's input as a [`Wall`].
pub fn wall_of(v: &J) -> Wall {
    Wall::parse(v)
}
