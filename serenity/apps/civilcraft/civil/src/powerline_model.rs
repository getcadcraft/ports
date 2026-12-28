//! powerline/model.js (0.17.0): what a CivilCraft project keeps for its power lines (`project.state.powerlines`).
//! Plan coordinates and heights are in the project's units (ft or m); forces and the library are SI. The state is a
//! JSON value shaped as in the JS (`{ v, items, rules, lines, routes, equipment, obstacles }`); this module cleans an
//! untrusted one, gives the example rule sets, and reads a line's roles, turns, sections and chainage.

use serde_json::{Map, Value};

use crate::i18n;
use crate::js::{self, fin, hypot};
use crate::powerline_library as lib;

pub const ROLES: [&str; 4] = ["auto", "suspension", "angle", "deadend"];
pub const CASE_KINDS: [&str; 7] = ["everyday", "cold", "hot", "wind", "ice", "asym", "other"];
const LIM_LINES: usize = 500;
const LIM_SUPPORTS: usize = 2000;
const LIM_ROUTES: usize = 2000;
const LIM_PTS: usize = 5000;
const LIM_EQUIPMENT: usize = 5000;
const LIM_OBSTACLES: usize = 2000;
const LIM_ITEMS: usize = 5000;
const LIM_CASES: usize = 40;

fn t(k: &str) -> String {
    i18n::t0(k)
}

/// `exampleRules(which)`: `cold` or `mild`, a rule set marked as an example.
pub fn example_rules(which: &str) -> Value {
    let cold = which != "mild";
    let case = |id: &str, name: String, kind: &str, temp: f64, wind: f64, ice: f64, dens: Option<f64>| {
        let mut o = crate::js::Obj::new()
            .set("id", id)
            .set("name", name)
            .set("kind", kind)
            .set("temp", temp)
            .set("wind_Pa", wind)
            .set("ice_mm", ice);
        o = o.opt("iceDensity", dens);
        o.done()
    };
    let cases: Vec<Value> = if cold {
        vec![
            case("ed", t("pl.case.everyday"), "everyday", 15.0, 0.0, 0.0, None),
            case("cold", t("pl.case.cold"), "cold", -20.0, 0.0, 0.0, None),
            case("wind", t("pl.case.wind"), "wind", 15.0, 480.0, 0.0, None),
            case("ice", t("pl.ex.icewind"), "ice", -5.0, 180.0, 10.0, Some(900.0)),
            case("asym", t("pl.case.asym"), "asym", -5.0, 0.0, 10.0, Some(900.0)),
            case("hot", t("pl.case.hot"), "hot", 60.0, 0.0, 0.0, None),
        ]
    } else {
        vec![
            case("ed", t("pl.case.everyday"), "everyday", 15.0, 0.0, 0.0, None),
            case("cold", t("pl.case.cold"), "cold", -5.0, 0.0, 0.0, None),
            case("wind", t("pl.case.wind"), "wind", 10.0, 570.0, 0.0, None),
            case("hot", t("pl.case.hot"), "hot", 75.0, 0.0, 0.0, None),
        ]
    };
    let mut limits = vec![
        crate::jo! { "caseId" => "ed", "kind" => "H", "pct" => 18.0 },
        crate::jo! { "caseId" => (if cold { "ice" } else { "wind" }), "kind" => "T", "pct" => 50.0 },
    ];
    if cold {
        limits.push(crate::jo! { "caseId" => "cold", "kind" => "T", "pct" => 50.0 });
    }
    let cl = |id: &str, k: &str, m: f64| crate::jo! { "id" => id, "name" => t(k), "min_m" => m };
    crate::jo! {
        "name" => t(if cold { "pl.ex.cold" } else { "pl.ex.mild" }), "example" => true,
        "cases" => Value::Array(cases), "limits" => Value::Array(limits),
        "clearances" => Value::Array(vec![
            cl("ground", "pl.ex.cl.ground", 6.0), cl("road", "pl.ex.cl.road", 7.0), cl("building", "pl.ex.cl.building", 3.0), cl("water", "pl.ex.cl.water", 6.0),
            cl("line", "pl.ex.cl.line", 1.5), cl("vegetation", "pl.ex.cl.vegetation", 3.0), cl("underground", "pl.ex.cl.underground", 0.3)]),
        "lsTrees" => "vegetation", "lsWalls" => "building", "ugCross" => "underground",
        "hotCase" => "hot", "iceCase" => (if cold { Some("ice") } else { None }), "asymCase" => (if cold { Some("asym") } else { None }), "windCase" => "wind",
        "spacingK" => 0.6, "swingMax_deg" => 45.0, "sizeFactor" => 1.0, "angleSusp_deg" => 5.0, "angleDeadEnd_deg" => 60.0,
        "temps" => crate::jo! { "from" => -5.0, "to" => 40.0, "step" => 5.0 },
        "coverMin_m" => Value::Null, "dropMax_pct" => 5.0,
    }
}

/// `emptyPowerlines()`.
pub fn empty_powerlines() -> Value {
    crate::jo! { "v" => 1, "items" => Value::Array(vec![]), "rules" => example_rules("cold"), "lines" => Value::Array(vec![]), "routes" => Value::Array(vec![]),
    "equipment" => Value::Array(vec![]), "obstacles" => Value::Array(vec![]) }
}

/// `str(v, max)`: only a text counts; control characters become spaces, trimmed, cut to `max`.
pub fn str_of(v: Option<&Value>, max: i64) -> String {
    match v {
        Some(Value::String(s)) => {
            let s = js::strip_controls(s, " ");
            js::slice16_range(js::trim(&s), 0, Some(max))
        }
        _ => String::new(),
    }
}
/// `num(v, lo, hi, d)`: a finite number inside the range, else the default (None = null).
fn num(v: Option<&Value>, lo: f64, hi: f64, d: Option<f64>) -> Value {
    match fin(v) {
        Some(x) if x >= lo && x <= hi => js::jnum(x),
        _ => d.map_or(Value::Null, js::jnum),
    }
}
fn num_d(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match fin(v) {
        Some(x) if x >= lo && x <= hi => x,
        _ => d,
    }
}
/// `idOk(v, pre)`: `String(v)` when it is the prefix and 1 to 16 digits.
fn id_ok(v: Option<&Value>, pre: &str) -> Option<String> {
    let s = js::string_of(v);
    let d = s.strip_prefix(pre)?;
    if (1..=16).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()) { Some(s) } else { None }
}
/// `keyOk(v)`: a text of the library key alphabet.
fn key_ok(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|s| lib::ok_key(s)).map(str::to_string)
}
fn keys(a: Option<&Value>, max: usize) -> Value {
    match a {
        Some(Value::Array(x)) => Value::Array(x.iter().filter_map(|v| key_ok(Some(v))).take(max).map(Value::String).collect()),
        _ => Value::Array(vec![]),
    }
}
fn xy(q: Option<&Value>) -> Option<Value> {
    let q = q?;
    let (x, y) = (fin(q.get("x"))?, fin(q.get("y"))?);
    if x.abs() < 1e9 && y.abs() < 1e9 { Some(crate::jo! { "x" => x, "y" => y }) } else { None }
}
fn list(a: Option<&Value>, max: usize) -> Vec<&Value> {
    match a {
        Some(Value::Array(x)) => x.iter().take(max).collect(),
        _ => vec![],
    }
}
fn id24(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    if (1..=24).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        Some(s.to_string())
    } else {
        None
    }
}
fn or_id(s: String, id: &str) -> String {
    if s.is_empty() { id.to_string() } else { s }
}

/// `cleanRules(r)`: a rule set (untrusted: a file or the rules dialog) → a clean rule set.
pub fn clean_rules(r: &Value) -> Value {
    let base = example_rules("cold");
    if !js::is_object(Some(r)) {
        return base;
    }
    let mut case_ids: Vec<String> = Vec::new();
    let mut cases: Vec<Value> = Vec::new();
    for c in list(r.get("cases"), LIM_CASES) {
        let Some(id) = id24(c.get("id")) else { continue };
        if case_ids.contains(&id) {
            continue;
        }
        case_ids.push(id.clone());
        let kind = match c.get("kind").and_then(Value::as_str) {
            Some(k) if CASE_KINDS.contains(&k) => k,
            _ => "other",
        };
        cases.push(crate::jo! { "id" => id, "name" => or_id(str_of(c.get("name"), 120), &id), "kind" => kind, "temp" => num_d(c.get("temp"), -80.0, 250.0, 15.0),
            "wind_Pa" => num_d(c.get("wind_Pa"), 0.0, 20000.0, 0.0), "ice_mm" => num_d(c.get("ice_mm"), 0.0, 200.0, 0.0), "iceDensity" => num_d(c.get("iceDensity"), 100.0, 1000.0, 900.0) });
    }
    if cases.is_empty() {
        return base;
    }
    let mut limits: Vec<Value> = Vec::new();
    for l in list(r.get("limits"), 40) {
        let Some(cid) = l.get("caseId").and_then(Value::as_str).filter(|c| case_ids.iter().any(|x| x == c)) else { continue };
        let kind = if l.get("kind").and_then(Value::as_str) == Some("T") { "T" } else { "H" };
        match fin(l.get("fixed")).filter(|f| *f > 0.0) {
            Some(f) => limits.push(crate::jo! { "caseId" => cid, "kind" => kind, "fixed" => f }),
            None => limits.push(crate::jo! { "caseId" => cid, "kind" => kind, "pct" => num_d(l.get("pct"), 0.1, 100.0, 20.0) }),
        }
    }
    let mut cl: Vec<Value> = Vec::new();
    for c in list(r.get("clearances"), 60) {
        if let Some(id) = id24(c.get("id")) {
            cl.push(crate::jo! { "id" => id, "name" => or_id(str_of(c.get("name"), 120), &id), "min_m" => num_d(c.get("min_m"), 0.0, 100.0, 0.0) });
        }
    }
    let pick = |v: Option<&Value>| -> Value {
        v.and_then(Value::as_str).filter(|s| case_ids.iter().any(|c| c == s)).map_or(Value::Null, |s| Value::String(s.into()))
    };
    let base_cl = base["clearances"].as_array().cloned().unwrap_or_default();
    let cl_src: &Vec<Value> = if cl.is_empty() { &base_cl } else { &cl };
    let cl_ids: Vec<String> = cl_src.iter().filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string)).collect();
    let first_cl = if let Some(c) = cl.first() { c.get("id").cloned() } else { base_cl.first().and_then(|c| c.get("id").cloned()) }
        .unwrap_or(Value::Null);
    // a clearance id; null = off; absent (an older rule set) = the first of the defaults that this set has, else the first rule
    let cl_pick = |v: Option<&Value>, defs: &[&str]| -> Value {
        if v == Some(&Value::Null) {
            return Value::Null;
        }
        if let Some(s) = v.and_then(Value::as_str) {
            if cl_ids.iter().any(|c| c == s) {
                return Value::String(s.into());
            }
        }
        for d in defs {
            if cl_ids.iter().any(|c| c == d) {
                return Value::String((*d).into());
            }
        }
        first_cl.clone()
    };
    let temps = r.get("temps");
    let tg = |k: &str| temps.and_then(|t| t.get(k));
    let ug_cross = if r.get("ugCross") == Some(&Value::Null) {
        Value::Null
    } else if let Some(s) = r.get("ugCross").and_then(Value::as_str).filter(|s| cl_ids.iter().any(|c| c == s)) {
        Value::String(s.into())
    } else if cl_ids.iter().any(|c| c == "underground") {
        Value::String("underground".into())
    } else {
        Value::Null
    };
    let first_case = cases[0].get("id").cloned().unwrap_or(Value::Null);
    let limits_out = if limits.is_empty() { vec![crate::jo! { "caseId" => first_case, "kind" => "H", "pct" => 18.0 }] } else { limits };
    let name = str_of(r.get("name"), 120);
    crate::jo! {
        "name" => (if name.is_empty() { base["name"].as_str().unwrap_or("").to_string() } else { name }), "example" => r.get("example") == Some(&Value::Bool(true)),
        "cases" => Value::Array(cases), "limits" => Value::Array(limits_out), "clearances" => Value::Array(cl_src.clone()),
        "hotCase" => pick(r.get("hotCase")), "iceCase" => pick(r.get("iceCase")), "asymCase" => pick(r.get("asymCase")), "windCase" => pick(r.get("windCase")),
        "spacingK" => num_d(r.get("spacingK"), 0.0, 5.0, 0.6), "swingMax_deg" => num_d(r.get("swingMax_deg"), 0.0, 90.0, 45.0), "sizeFactor" => num_d(r.get("sizeFactor"), 0.5, 5.0, 1.0),
        "angleSusp_deg" => num_d(r.get("angleSusp_deg"), 0.0, 90.0, 5.0), "angleDeadEnd_deg" => num_d(r.get("angleDeadEnd_deg"), 0.0, 180.0, 60.0),
        "temps" => crate::jo! { "from" => num_d(tg("from"), -60.0, 100.0, -5.0), "to" => num_d(tg("to"), -60.0, 120.0, 40.0), "step" => num_d(tg("step"), 0.5, 50.0, 5.0) },
        "coverMin_m" => num(r.get("coverMin_m"), 0.0, 10.0, None), "dropMax_pct" => num_d(r.get("dropMax_pct"), 0.1, 50.0, 5.0),
        "lsTrees" => cl_pick(r.get("lsTrees"), &["vegetation", "building"]), "lsWalls" => cl_pick(r.get("lsWalls"), &["building"]), "ugCross" => ug_cross,
    }
}

fn clean_ref(r: Option<&Value>) -> Value {
    let Some(r) = r else { return Value::Null };
    if !r.is_object() {
        return Value::Null;
    }
    if id_ok(r.get("line"), "e").is_some() && id_ok(r.get("support"), "e").is_some() {
        return crate::jo! { "line" => r.get("line").cloned(), "support" => r.get("support").cloned() };
    }
    if id_ok(r.get("equipment"), "e").is_some() {
        return crate::jo! { "equipment" => r.get("equipment").cloned() };
    }
    Value::Null
}

/// `cleanPowerlines(obj)`: the project file's `powerlines` (untrusted) → a fresh state; bad entries dropped.
pub fn clean_powerlines(obj: &Value) -> Value {
    let mut s = empty_powerlines();
    if !js::is_object(Some(obj)) {
        return s;
    }
    let mut notes: Vec<Value> = Vec::new();
    let items: Vec<Value> =
        list(obj.get("items"), LIM_ITEMS).into_iter().filter_map(|it| lib::clean_item(it, &mut notes, None)).map(Value::Object).collect();
    let rules = clean_rules(obj.get("rules").unwrap_or(&Value::Null));
    let mut lines: Vec<Value> = Vec::new();
    for l in list(obj.get("lines"), LIM_LINES) {
        let Some(id) = id_ok(l.get("id"), "e") else { continue };
        let mut supports: Vec<Value> = Vec::new();
        for p in list(l.get("supports"), LIM_SUPPORTS) {
            let (q, sid) = (xy(Some(p)), id_ok(p.get("id"), "e"));
            let (Some(q), Some(sid)) = (q, sid) else { continue };
            let role = match p.get("role").and_then(Value::as_str) {
                Some(r) if ROLES.contains(&r) => r,
                _ => "auto",
            };
            supports.push(crate::jo! { "id" => sid, "x" => q["x"], "y" => q["y"], "name" => str_of(p.get("name"), 40), "support" => key_ok(p.get("support")), "equip" => keys(p.get("equip"), 20),
                "role" => role, "ground" => num(p.get("ground"), -1e6, 1e6, None), "h" => num(p.get("h"), 0.0, 1000.0, None), "existing" => p.get("existing") == Some(&Value::Bool(true)) });
        }
        let clearance = match l.get("clearance") {
            Some(Value::String(c)) => str_of(Some(&Value::String(c.clone())), 24),
            _ => "ground".to_string(),
        };
        lines.push(crate::jo! { "id" => id, "name" => or_id(str_of(l.get("name"), 120), &id), "conductor" => key_ok(l.get("conductor")),
            "phases" => num(l.get("phases"), 1.0, 12.0, Some(3.0)), "circuits" => num(l.get("circuits"), 1.0, 4.0, Some(1.0)), "voltage_kV" => num(l.get("voltage_kV"), 0.0, 1200.0, Some(0.4)),
            "equip" => keys(l.get("equip"), 20), "clearance" => clearance, "supports" => Value::Array(supports) });
    }
    let mut routes: Vec<Value> = Vec::new();
    for r in list(obj.get("routes"), LIM_ROUTES) {
        let id = id_ok(r.get("id"), "e");
        let pts: Vec<Value> = list(r.get("pts"), LIM_PTS).into_iter().filter_map(|p| xy(Some(p))).collect();
        let Some(id) = id else { continue };
        if pts.len() < 2 {
            continue;
        }
        let clearance =
            r.get("clearance").and_then(Value::as_str).filter(|c| id24(Some(&Value::String((*c).into()))).is_some()).map(str::to_string);
        routes.push(crate::jo! { "id" => id, "name" => or_id(str_of(r.get("name"), 120), &id), "pts" => Value::Array(pts), "cable" => key_ok(r.get("cable")), "trench" => key_ok(r.get("trench")),
            "count" => num(r.get("count"), 1.0, 64.0, Some(1.0)), "slack_pct" => num(r.get("slack_pct"), 0.0, 50.0, Some(3.0)), "from" => clean_ref(r.get("from")), "to" => clean_ref(r.get("to")), "clearance" => clearance });
    }
    let mut equipment: Vec<Value> = Vec::new();
    for e in list(obj.get("equipment"), LIM_EQUIPMENT) {
        let (id, q) = (id_ok(e.get("id"), "e"), xy(Some(e)));
        let (Some(id), Some(q)) = (id, q) else { continue };
        equipment.push(crate::jo! { "id" => id, "x" => q["x"], "y" => q["y"], "name" => str_of(e.get("name"), 60), "item" => key_ok(e.get("item")), "load_kW" => num(e.get("load_kW"), 0.0, 1e6, Some(0.0)),
            "pf" => num(e.get("pf"), 0.1, 1.0, Some(0.95)), "source" => e.get("source") == Some(&Value::Bool(true)), "voltage_kV" => num(e.get("voltage_kV"), 0.0, 1200.0, None) });
    }
    let mut obstacles: Vec<Value> = Vec::new();
    for o in list(obj.get("obstacles"), LIM_OBSTACLES) {
        let id = id_ok(o.get("id"), "e");
        let pts: Vec<Value> = list(o.get("pts"), 500).into_iter().filter_map(|p| xy(Some(p))).collect();
        let Some(id) = id else { continue };
        if pts.is_empty() {
            continue;
        }
        let clearance = match o.get("clearance") {
            Some(Value::String(c)) => str_of(Some(&Value::String(c.clone())), 24),
            _ => "ground".to_string(),
        };
        obstacles.push(crate::jo! { "id" => id, "name" => str_of(o.get("name"), 60), "pts" => Value::Array(pts), "h" => num(o.get("h"), 0.0, 1000.0, Some(0.0)), "clearance" => clearance });
    }
    if let Value::Object(m) = &mut s {
        m.insert("items".into(), Value::Array(items));
        m.insert("rules".into(), rules);
        m.insert("lines".into(), Value::Array(lines));
        m.insert("routes".into(), Value::Array(routes));
        m.insert("equipment".into(), Value::Array(equipment));
        m.insert("obstacles".into(), Value::Array(obstacles));
    }
    s
}

fn pts_of(line: &Value) -> Vec<(f64, f64, &Value)> {
    js::arr(line.get("supports")).iter().map(|p| (js::numf(p.get("x")), js::numf(p.get("y")), p)).collect()
}

/// `turnAngles(line)`: the turn in degrees at each support (0 at the ends).
pub fn turn_angles(line: &Value) -> Vec<f64> {
    let p = pts_of(line);
    let n = p.len();
    (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 {
                return 0.0;
            }
            let a = (p[i].1 - p[i - 1].1).atan2(p[i].0 - p[i - 1].0);
            let b = (p[i + 1].1 - p[i].1).atan2(p[i + 1].0 - p[i].0);
            let mut d = b - a;
            let mut guard = 0;
            while d > std::f64::consts::PI && guard < 100 {
                d -= 2.0 * std::f64::consts::PI;
                guard += 1;
            }
            while d < -std::f64::consts::PI && guard < 200 {
                d += 2.0 * std::f64::consts::PI;
                guard += 1;
            }
            d.abs() * 180.0 / std::f64::consts::PI
        })
        .collect()
}

/// `supportRoles(line, rules)`: the role of each support (`deadend`, `angle`, `suspension`): set roles win, `auto`
/// comes from the turn.
pub fn support_roles(line: &Value, rules: Option<&Value>) -> Vec<String> {
    let ang = turn_angles(line);
    let sup = js::arr(line.get("supports"));
    let n = sup.len();
    let dead = rules.and_then(|r| fin(r.get("angleDeadEnd_deg"))).unwrap_or(60.0);
    let susp = rules.and_then(|r| fin(r.get("angleSusp_deg"))).unwrap_or(5.0);
    sup.iter()
        .enumerate()
        .map(|(i, p)| {
            if let Some(r) = p.get("role").and_then(Value::as_str) {
                if !r.is_empty() && r != "auto" {
                    return r.to_string();
                }
            }
            if i == 0 || i == n - 1 {
                return "deadend".into();
            }
            if ang[i] >= dead {
                return "deadend".into();
            }
            if ang[i] > susp {
                return "angle".into();
            }
            "suspension".into()
        })
        .collect()
}

/// `sections(line, roles)`: the support index ranges `(from, to)` between dead-ends.
pub fn sections(line: &Value, roles: &[String]) -> Vec<(usize, usize)> {
    let n = js::arr(line.get("supports")).len();
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..n {
        if roles.get(i).is_some_and(|r| r == "deadend") || i == n - 1 {
            out.push((from, i));
            from = i;
        }
    }
    out
}

/// `chainage(line)`: the cumulative horizontal distance at each support (project units).
pub fn chainage(line: &Value) -> Vec<f64> {
    let p = pts_of(line);
    let mut c = 0.0;
    (0..p.len())
        .map(|i| {
            if i > 0 {
                c += hypot(p[i].0 - p[i - 1].0, p[i].1 - p[i - 1].1);
            }
            c
        })
        .collect()
}

/// `usedKeys(state)`: the library keys the project's lines, routes and equipment use (first use first).
pub fn used_keys(s: &Value) -> Vec<String> {
    let mut k: Vec<String> = Vec::new();
    let mut add = |v: Option<&Value>| {
        if let Some(x) = v.filter(|x| js::truthy(Some(x))) {
            let t = js::to_js_string(x);
            if !k.contains(&t) {
                k.push(t);
            }
        }
    };
    for l in js::arr(s.get("lines")) {
        add(l.get("conductor"));
        for e in js::arr(l.get("equip")) {
            add(Some(e));
        }
        for p in js::arr(l.get("supports")) {
            add(p.get("support"));
            for e in js::arr(p.get("equip")) {
                add(Some(e));
            }
        }
    }
    for r in js::arr(s.get("routes")) {
        add(r.get("cable"));
        add(r.get("trench"));
    }
    for e in js::arr(s.get("equipment")) {
        add(e.get("item"));
    }
    k
}

/// A rule set's map, for callers that want a field by name.
pub fn rule_map(rules: &Value) -> Map<String, Value> {
    rules.as_object().cloned().unwrap_or_default()
}
