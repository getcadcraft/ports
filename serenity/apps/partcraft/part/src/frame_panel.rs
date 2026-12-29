//! frame/frame-panel.js (0.17.0): the frame analysis panel's data rules, DOM-free: the modes and directions, the starting analysis, the
//! cleaning of untrusted analysis settings (a model file, an IFC property, the clipboard) and the largest of each action over the pieces
//! of a drawn member. The panel itself (`framePanel(host)`: blocks, tables, buttons, results on the model, the report) is the page's.
//!
//! The JS imports the other frame modules; those that are in the DetailCraft crate (`cleanDesign`, `cleanConcrete`, `memberExtremes`) cannot
//! be called from this crate, and `cleanLoads` and `cleanDyn` (frame-loads-panel.js, frame-dynamics-panel.js) are in no Rust crate yet. The caller
//! passes them in: [`Cleaners`] and the `extremes` closure of [`part_results`].

use crate::{js, jv};
use serde_json::{Map, Value};

// One copy of the rest of frame-panel.js, frame-loads-panel.js `cleanLoads` and frame-dynamics-panel.js `cleanDyn`, in cc-cad (L1), where
// DetailCraft uses it too: the settings cleaners `Cleaners::loads` / `Cleaners::dynamics` ask for, the end and foot rules, the drag steps.
pub use cc_cad::frame_panel::{
    LOCK_TOL, SEISMIC_SYSTEM_IDS, SNAP_IMPERIAL, SNAP_METRIC, clean_dyn, clean_loads, end_kind, end_shared, foot_kind, foot_of,
    foot_shared, foot_spring, normal_locks, set_ends, set_feet, set_feet_spring, snap_along, snap_step,
};

/// `MODES`: how the results are drawn on the model.
pub const MODES: [&str; 8] = ["deflected", "My", "Mz", "N", "Vz", "Vy", "T", "off"];
/// `DIRS`: the load directions the panel offers.
pub const DIRS: [&str; 7] = ["down", "X", "Y", "Z", "x", "y", "z"];
/// `ACTIONS`.
pub const ACTIONS: [&str; 6] = ["N", "Vy", "Vz", "T", "My", "Mz"];
/// `CASE_KINDS` (frame-model.js).
pub const CASE_KINDS: [&str; 7] = ["dead", "live", "roof", "wind", "snow", "seismic", "other"];
/// `LOAD_DIRS` (frame-model.js).
pub const LOAD_DIRS: [&str; 6] = ["X", "Y", "Z", "x", "y", "z"];
/// `SHARES` (frame-model.js).
pub const SHARES: [&str; 2] = ["length", "equal"];
/// `TOTAL_DIRS` (frame-model.js).
pub const TOTAL_DIRS: [&str; 3] = ["X", "Y", "Z"];

/// `dirKey(d)`: language key of a direction: down, global gx gy gz, the member's own lx ly lz.
pub fn dir_key(d: &str) -> String {
    if d == "down" {
        return "down".to_string();
    }
    format!("{}{}", if d == d.to_uppercase() { 'g' } else { 'l' }, d.to_lowercase())
}

/// The cleaners of the other frame modules `cleanAnalysis` calls: the design settings (never absent), the concrete settings, the loads
/// settings and the dynamics settings (absent = nothing to keep).
pub struct Cleaners<'a> {
    pub design: &'a dyn Fn(Option<&Value>) -> Value,
    pub concrete: &'a dyn Fn(Option<&Value>) -> Option<Value>,
    pub loads: &'a dyn Fn(Option<&Value>) -> Option<Value>,
    pub dynamics: &'a dyn Fn(Option<&Value>) -> Option<Value>,
}

/// `defaultAnalysis(t)`: a starting analysis: Dead (own weight), Live, Dead + Live; bases fixed, beam ends rigid, braces pinned.
pub fn default_analysis(t: &dyn Fn(&str) -> String, clean_design: &dyn Fn(Option<&Value>) -> Value) -> Value {
    let n = jv::num;
    jv::obj(vec![
        ("bases", "fixed".into()),
        ("beamEnds", "rigid".into()),
        ("braces", "pinned".into()),
        (
            "cases",
            Value::Array(vec![
                jv::obj(vec![
                    ("id", "D".into()),
                    ("name", t("frame.case.dead").into()),
                    ("kind", "dead".into()),
                    ("selfWeight", n(1.0)),
                    ("loads", Value::Array(vec![])),
                ]),
                jv::obj(vec![
                    ("id", "L".into()),
                    ("name", t("frame.case.live").into()),
                    ("kind", "live".into()),
                    ("selfWeight", n(0.0)),
                    ("loads", Value::Array(vec![])),
                ]),
            ]),
        ),
        (
            "combos",
            Value::Array(vec![jv::obj(vec![
                ("id", "C1".into()),
                ("name", t("frame.case.dl").into()),
                (
                    "factors",
                    Value::Array(vec![
                        jv::obj(vec![("case", "D".into()), ("f", n(1.0))]),
                        jv::obj(vec![("case", "L".into()), ("f", n(1.0))]),
                    ]),
                ),
            ])]),
        ),
        ("supports", Value::Array(vec![])),
        ("ends", Value::Array(vec![])),
        ("design", clean_design(Some(&jv::obj(vec![])))),
    ])
}

/// JS `Number(v)` of a JSON value (absent = undefined = NaN).
pub fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            if let Some(x) = jv::nonfinite(&Value::String(s.clone())) {
                x
            } else {
                js::str_num(s)
            }
        }
        Some(Value::Array(a)) => match a.as_slice() {
            [] => 0.0,
            [one] if !one.is_array() && !one.is_object() => to_number(Some(&Value::String(js::str_of(Some(one))))),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}
/// `txt(s, max)`: `String(s ?? '')` with control characters made spaces, trimmed, cut to `max` UTF-16 units.
pub fn txt(v: Option<&Value>, max: usize) -> String {
    let s: String = js::str_of(v).chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), max)
}
/// `fin(v, lo, hi)`: `Number(v)` when it is finite and in range.
pub fn fin(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let x = to_number(v);
    if x.is_finite() && x >= lo && x <= hi { Some(x) } else { None }
}
fn fin0(v: Option<&Value>) -> Option<f64> {
    fin(v, -1e12, 1e12)
}
fn nullish(v: Option<&Value>) -> bool {
    jv::nullish(v)
}
/// `vec3(a)`: three numbers in range, as numbers.
pub fn vec3(a: Option<&Value>) -> Option<Value> {
    let arr = jv::as_arr(a)?;
    if arr.len() != 3 {
        return None;
    }
    let mut out = Vec::new();
    for x in arr {
        fin0(Some(x))?;
        out.push(jv::num(to_number(Some(x))));
    }
    Some(Value::Array(out))
}
/// `six(a)`: six numbers (a missing or bad one is 0).
pub fn six(a: Option<&Value>) -> Option<Value> {
    let arr = jv::as_arr(a)?;
    if arr.len() != 6 {
        return None;
    }
    Some(Value::Array(arr.iter().map(|x| jv::num(if nullish(Some(x)) { 0.0 } else { fin0(Some(x)).unwrap_or(0.0) })).collect()))
}
/// `flags(a)`: six flags (true or 1).
pub fn flags(a: Option<&Value>) -> Option<Value> {
    let arr = jv::as_arr(a)?;
    if arr.len() != 6 {
        return None;
    }
    Some(Value::Array(arr.iter().map(|x| Value::Bool(jv::is_true(Some(x)) || jv::as_num(Some(x)) == Some(1.0))).collect()))
}

/// `cleanLoad(l)`: one load, or `None`.
pub fn clean_load(l: &Value) -> Option<Value> {
    if !jv::is_obj_like(Some(l)) || l.is_array() {
        return None;
    }
    let ty = jv::as_str(l.get("type"));
    let n = jv::num;
    if ty == Some("node") {
        let (at, f) = (vec3(l.get("at")), six(l.get("F")));
        return match (at, f) {
            (Some(at), Some(f)) => Some(jv::obj(vec![("type", "node".into()), ("at", at), ("F", f)])),
            _ => None,
        };
    }
    if ty == Some("floor") {
        let p = fin(l.get("p"), -10.0, 10.0)?;
        return if p != 0.0 { Some(jv::obj(vec![("type", "floor".into()), ("p", n(p))])) } else { None };
    }
    if ty == Some("total") {
        let f = fin0(l.get("F"));
        let mut members: Vec<String> = Vec::new();
        for m in jv::arr(l.get("members")).iter().take(2000) {
            let t = txt(Some(m), 40);
            if !t.is_empty() && !members.contains(&t) {
                members.push(t);
            }
        }
        let dir_ok = jv::as_str(l.get("dir")).is_some_and(|d| TOTAL_DIRS.contains(&d));
        let share_ok = jv::as_str(l.get("share")).is_some_and(|d| SHARES.contains(&d));
        return match f {
            Some(f) if f != 0.0 && !members.is_empty() && dir_ok && share_ok => Some(jv::obj(vec![
                ("type", "total".into()),
                ("members", Value::Array(members.into_iter().map(Value::String).collect())),
                ("dir", l["dir"].clone()),
                ("F", n(f)),
                ("share", l["share"].clone()),
            ])),
            _ => None,
        };
    }
    let member = txt(l.get("member"), 40);
    if member.is_empty() || !jv::as_str(l.get("dir")).is_some_and(|d| LOAD_DIRS.contains(&d)) {
        return None;
    }
    let dir = l["dir"].clone();
    if ty == Some("udl") {
        let w = fin0(l.get("w"))?;
        let mut o = jv::obj(vec![("type", "udl".into()), ("member", member.into()), ("dir", dir), ("w", n(w))]);
        let w2 = if nullish(l.get("w2")) { None } else { fin0(l.get("w2")) };
        if let Some(w2) = w2 {
            if w2 != w {
                jv::set(&mut o, "w2", n(w2));
            }
        }
        let a = if nullish(l.get("a")) { None } else { fin(l.get("a"), 0.0, 1e12) };
        let b = if nullish(l.get("b")) { None } else { fin(l.get("b"), 0.0, 1e12) };
        if let Some(a) = a {
            jv::set(&mut o, "a", n(a));
        }
        if let Some(b) = b {
            jv::set(&mut o, "b", n(b));
        }
        if let (Some(a), Some(b)) = (a, b) {
            if b <= a {
                return None;
            }
        }
        return Some(o);
    }
    if ty == Some("point") {
        let (p, a) = (fin0(l.get("P")), fin(l.get("a"), 0.0, 1e12));
        return match (p, a) {
            (Some(p), Some(a)) => {
                Some(jv::obj(vec![("type", "point".into()), ("member", member.into()), ("dir", dir), ("P", n(p)), ("a", n(a))]))
            }
            _ => None,
        };
    }
    None
}

/// `cleanAnalysis(a)`: untrusted analysis settings → clean, or `None`. Loads that name no member are kept: the member may come back with an undo.
pub fn clean_analysis(a: &Value, c: &Cleaners) -> Option<Value> {
    if !jv::is_obj_like(Some(a)) {
        return None;
    }
    let n = jv::num;
    let pick = |k: &str, yes: &'static str, no: &'static str| -> Value { if jv::is_str(a.get(k), yes) { yes.into() } else { no.into() } };
    let mut out = jv::obj(vec![
        ("bases", if jv::is_str(a.get("bases"), "pinned") { "pinned" } else { "fixed" }.into()),
        ("beamEnds", if jv::is_str(a.get("beamEnds"), "pinned") { "pinned" } else { "rigid" }.into()),
        ("braces", pick("braces", "rigid", "pinned")),
        ("cases", Value::Array(vec![])),
        ("combos", Value::Array(vec![])),
        ("supports", Value::Array(vec![])),
        ("ends", Value::Array(vec![])),
        ("design", (c.design)(a.get("design"))),
    ]);
    let mut ids: Vec<String> = Vec::new();
    let mut cases: Vec<Value> = Vec::new();
    for cs in jv::arr(a.get("cases")).iter().take(50) {
        let id = txt(cs.get("id").filter(|_| jv::is_obj_like(Some(cs))), 20);
        if id.is_empty() || ids.contains(&id) {
            continue;
        }
        ids.push(id.clone());
        let loads: Vec<Value> = jv::arr(cs.get("loads")).iter().take(20000).filter_map(clean_load).collect();
        let name = txt(cs.get("name"), 60);
        let kind = if jv::as_str(cs.get("kind")).is_some_and(|k| CASE_KINDS.contains(&k)) { cs["kind"].clone() } else { "other".into() };
        let mut o = jv::obj(vec![
            ("id", id.clone().into()),
            ("name", if name.is_empty() { id.clone() } else { name }.into()),
            ("kind", kind),
            (
                "selfWeight",
                n(fin(Some(&cs.get("selfWeight").filter(|v| !nullish(Some(v))).cloned().unwrap_or(n(0.0))), -100.0, 100.0).unwrap_or(0.0)),
            ),
            ("loads", Value::Array(loads)),
        ]);
        if jv::is_str(cs.get("gen"), "elf") || jv::is_str(cs.get("gen"), "wind") {
            jv::set(&mut o, "gen", cs["gen"].clone());
        }
        cases.push(o);
    }
    jv::set(&mut out, "cases", Value::Array(cases));
    let mut cids: Vec<String> = Vec::new();
    let mut combos: Vec<Value> = Vec::new();
    for cb in jv::arr(a.get("combos")).iter().take(200) {
        let id = txt(cb.get("id").filter(|_| jv::is_obj_like(Some(cb))), 20);
        if id.is_empty() || cids.contains(&id) {
            continue;
        }
        cids.push(id.clone());
        let factors: Vec<Value> = jv::arr(cb.get("factors"))
            .iter()
            .take(50)
            .filter_map(|f| {
                let case = txt(f.get("case").filter(|_| jv::is_obj_like(Some(f))), 20);
                let fv = fin(f.get("f").filter(|_| jv::is_obj_like(Some(f))), -1000.0, 1000.0)?;
                if ids.contains(&case) { Some(jv::obj(vec![("case", case.into()), ("f", n(fv))])) } else { None }
            })
            .collect();
        let name = txt(cb.get("name"), 60);
        let mut o = jv::obj(vec![
            ("id", id.clone().into()),
            ("name", if name.is_empty() { id.clone() } else { name }.into()),
            ("factors", Value::Array(factors)),
        ]);
        if jv::is_str(cb.get("limit"), "strength") || jv::is_str(cb.get("limit"), "service") {
            jv::set(&mut o, "limit", cb["limit"].clone());
            jv::set(&mut o, "clause", txt(cb.get("clause"), 120).into());
        }
        combos.push(o);
    }
    jv::set(&mut out, "combos", Value::Array(combos));
    let mut supports = Vec::new();
    for s in jv::arr(a.get("supports")).iter().take(5000) {
        let obj = jv::is_obj_like(Some(s));
        if let (Some(at), Some(fix)) = (vec3(s.get("at").filter(|_| obj)), flags(s.get("fix").filter(|_| obj))) {
            supports.push(jv::obj(vec![("at", at), ("fix", fix)]));
        }
    }
    jv::set(&mut out, "supports", Value::Array(supports));
    let mut ends = Vec::new();
    for e in jv::arr(a.get("ends")).iter().take(20000) {
        let obj = jv::is_obj_like(Some(e));
        let member = txt(e.get("member").filter(|_| obj), 40);
        let end_ok = jv::is_str(e.get("end"), "start") || jv::is_str(e.get("end"), "end");
        let kind_ok = jv::is_str(e.get("kind"), "rigid") || jv::is_str(e.get("kind"), "pinned");
        if !member.is_empty() && obj && end_ok && kind_ok {
            ends.push(jv::obj(vec![("member", member.into()), ("end", e["end"].clone()), ("kind", e["kind"].clone())]));
        }
    }
    jv::set(&mut out, "ends", Value::Array(ends));
    if jv::is_true(a.get("secondOrder")) {
        jv::set(&mut out, "secondOrder", Value::Bool(true));
    }
    if let Some(fem) = a.get("fem").filter(|v| jv::is_obj_like(Some(v))) {
        let modes = to_number(fem.get("modes"));
        let modes = if [3.0, 6.0, 10.0, 20.0].contains(&modes) { modes } else { 6.0 };
        let bending = if jv::is_str(fem.get("bending"), "dkq") { "dkq" } else { "mitc4" };
        jv::set(&mut out, "fem", jv::obj(vec![("modes", n(modes)), ("bending", bending.into())]));
    }
    if let Some(l) = (c.loads)(a.get("loads")) {
        jv::set(&mut out, "loads", l);
    }
    if let Some(d) = (c.dynamics)(a.get("dyn")) {
        jv::set(&mut out, "dyn", d);
    }
    if let Some(cc) = (c.concrete)(a.get("concrete")) {
        jv::set(&mut out, "concrete", cc);
    }
    Some(out)
}

/// One analysed piece of a drawn member: its member number in the solution and where it starts and ends along the drawn member.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub k: usize,
    pub s0: f64,
    pub s1: f64,
}
/// `partResults(parts, sol, key)`: per drawn member, the largest of each action over its analysed pieces. `has_result` = the solution has
/// a result under `key`; `extremes(k)` = `memberExtremes(sol.prep, R, k)` (frame-solve.js): per action `{ max, min, xMax, xMin, abs }` and
/// `defl` `{ value, x, ratio }`. The result is `[(id, { ext, pieces })]` in the order of `parts`.
pub fn part_results(parts: &[(String, Vec<Piece>)], has_result: bool, extremes: &dyn Fn(usize) -> Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    if !has_result {
        return out;
    }
    let num = |v: &Value, k: &str| jv::n(v, k);
    for (id, list) in parts {
        let mut ext: Option<Value> = None;
        for q in list {
            let e = extremes(q.k);
            match ext.as_mut() {
                None => {
                    let mut o = Value::Object(Map::new());
                    for a in ACTIONS {
                        let mut ea = e.get(a).cloned().unwrap_or(Value::Null);
                        if !ea.is_object() {
                            ea = Value::Object(Map::new());
                        }
                        jv::set(&mut ea, "xMax", jv::num(num(&e[a], "xMax") + q.s0));
                        jv::set(&mut ea, "xMin", jv::num(num(&e[a], "xMin") + q.s0));
                        jv::set(&mut o, a, ea);
                    }
                    let mut d = e.get("defl").cloned().unwrap_or(Value::Object(Map::new()));
                    jv::set(&mut d, "x", jv::num(num(&e["defl"], "x") + q.s0));
                    jv::set(&mut o, "defl", d);
                    ext = Some(o);
                }
                Some(o) => {
                    for a in ACTIONS {
                        let ea = &e[a];
                        let mut cur = o[a].clone();
                        if num(ea, "max") > num(&cur, "max") {
                            jv::set(&mut cur, "max", ea["max"].clone());
                            jv::set(&mut cur, "xMax", jv::num(num(ea, "xMax") + q.s0));
                        }
                        if num(ea, "min") < num(&cur, "min") {
                            jv::set(&mut cur, "min", ea["min"].clone());
                            jv::set(&mut cur, "xMin", jv::num(num(ea, "xMin") + q.s0));
                        }
                        let abs = js::max(num(&cur, "max").abs(), num(&cur, "min").abs());
                        jv::set(&mut cur, "abs", jv::num(abs));
                        jv::set(o, a, cur);
                    }
                    if num(&e["defl"], "value") > num(&o["defl"], "value") {
                        let mut d = e["defl"].clone();
                        jv::set(&mut d, "x", jv::num(num(&e["defl"], "x") + q.s0));
                        jv::set(o, "defl", d);
                    }
                }
            }
        }
        if let Some(ext) = ext {
            out.push((id.clone(), jv::obj(vec![("ext", ext), ("pieces", jv::num(list.len() as f64))])));
        }
    }
    out
}
