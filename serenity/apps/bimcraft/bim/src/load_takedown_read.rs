//! load-takedown-read.js — the gravity load takedown's settings kept in the model, the loads it puts on the frame analysis, and
//! what it writes (MW.573), the JavaScript 0.17.0. Ported: `readTakedownSettings`, `writeSetting`, `projectOp`, `setIn`,
//! `setUseLoad`, `setWeight`, `setRoomUse`, `setRoomsUse`, `kPa`, `planFrameLoads`, `putOnFrame`, `writePut`. The write ops
//! return what the JavaScript's `op` closures return (`{ id, ids, made }`) as [`OpDone`], and are meant to run inside `W::run`.
//!
//! Not ported: `readTakedownInput` (it reads columns, beams, footings, bearing walls, drawn and derived floors and the frame
//! analysis: `model-columns.js`, `model-beams.js`, `model-footings.js`, `load-bearing.js`, `struct-types.js`, `readAnalysis`
//! of analysis-bim.js and `takedown()` of load-takedown.js are not in this crate).
//!
//! Deviation: a JSON object here keeps its keys sorted (the crate's `serde_json` has no insertion order): `putOnFrame` takes
//! an earlier put's load out of the settings by value, where the JavaScript compares `JSON.stringify` text (key order too);
//! the loads it writes ([`Load`]) keep the JavaScript's key order in the text.

use std::collections::{BTreeMap, HashMap, HashSet};

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::writer::{Row, W, row};
use crate::js::{num_str, round, str_num};
use crate::wapi::P;

pub const TAKEDOWN_PSET: &str = "CadCraft_Takedown";
pub const USE_PSET: &str = "Pset_SpaceOccupancyRequirements";
const G: f64 = 9.80665;

/// What a project op returns: `{ id, ids, made: Map }` (the Map is empty).
#[derive(Clone, Debug, PartialEq)]
pub struct OpDone {
    pub id: Id,
    pub ids: Vec<Id>,
}

/// `kPa(mm, rho)`: the pressure of a slab `mm` thick of density `rho` kg/m³, in kN/m².
pub fn k_pa(mm: f64, rho: f64) -> f64 {
    mm / 1000.0 * rho * G / 1000.0
}

/// `txt(s, max)`: control characters become spaces, trimmed, cut to `max` UTF-16 units.
pub fn txt(s: &str, max: usize) -> String {
    let cleaned: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let t = cleaned.trim_matches(cc_cad::js::is_ws);
    crate::js::slice16(t, max)
}

fn project_of(w: &W<'_>) -> Option<Id> {
    w.api.ids("IFCPROJECT", false).first().copied()
}

/// `Number(v)` of a JSON value.
pub fn js_number(v: &J) -> f64 {
    match v {
        J::Null => 0.0,
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(s) => str_num(s),
        J::Array(a) => match a.as_slice() {
            [] => 0.0,
            [x] => js_number(&J::String(js_string(x))),
            _ => f64::NAN,
        },
        J::Object(_) => f64::NAN,
    }
}
pub fn js_string(v: &J) -> String {
    match v {
        J::Null => "null".into(),
        J::Bool(b) => b.to_string(),
        J::Number(n) => num_str(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => s.clone(),
        J::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        J::Object(_) => "[object Object]".into(),
    }
}

/// `jsonOf(text, d)`: the parsed value when it is an object or array, else None (the caller's default).
fn json_of(text: Option<&str>) -> Option<J> {
    let t = text.unwrap_or("");
    let t = if t.is_empty() { "null" } else { t };
    match serde_json::from_str::<J>(t) {
        Ok(v @ (J::Object(_) | J::Array(_))) => Some(v),
        _ => None,
    }
}

/// `numbers(o)`: `Object.fromEntries(Object.entries(o)…)`, keys `txt`ed, values `Number`ed, in 0..=1000, the first 5000.
fn numbers(o: &J) -> Vec<(String, f64)> {
    let entries: Vec<(String, &J)> = match o {
        J::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        J::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => vec![],
    };
    let mut out: Vec<(String, f64)> = Vec::new();
    for (k, v) in entries
        .into_iter()
        .map(|(k, v)| (txt(&k, 60), js_number(v)))
        .filter(|(k, v)| !k.is_empty() && v.is_finite() && *v >= 0.0 && *v <= 1000.0)
        .take(5000)
    {
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some(slot) => slot.1 = v,
            None => out.push((k, v)),
        }
    }
    out
}

/// The settings the takedown keeps (`readTakedownSettings`).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub live: Vec<(String, f64)>,
    pub weights: Vec<(String, f64)>,
    pub put: Vec<J>,
}

/// `readTakedownSettings(w)`.
pub fn read_takedown_settings(w: &mut W<'_>) -> R<Settings> {
    let ps = match project_of(w) {
        Some(p) => w.read_pset(p, TAKEDOWN_PSET)?.unwrap_or_default(),
        None => HashMap::new(),
    };
    let text = |k: &str| -> Option<String> { ps.get(k).filter(|p| p.truthy()).map(|p| p.string()) };
    let put = match json_of(text("Put").as_deref()) {
        Some(J::Array(a)) => a.into_iter().take(40000).collect(),
        _ => vec![],
    };
    let live = numbers(&json_of(text("Live").as_deref()).unwrap_or_else(|| json!({})));
    let weights = numbers(&json_of(text("Weights").as_deref()).unwrap_or_else(|| json!({})));
    Ok(Settings { live, weights, put })
}

/// `JSON.stringify` of an object of numbers as JavaScript orders its keys (array-index keys ascending, then insertion order).
fn stringify_numbers(o: &[(String, f64)]) -> String {
    let is_index = |k: &str| {
        !k.is_empty()
            && k.len() <= 10
            && k.bytes().all(|b| b.is_ascii_digit())
            && (k == "0" || !k.starts_with('0'))
            && k.parse::<u64>().is_ok_and(|n| n < 4_294_967_295)
    };
    let mut idx: Vec<&(String, f64)> = o.iter().filter(|(k, _)| is_index(k)).collect();
    idx.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0));
    let rest: Vec<&(String, f64)> = o.iter().filter(|(k, _)| !is_index(k)).collect();
    let body: Vec<String> =
        idx.into_iter().chain(rest).map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), num_str(*v))).collect();
    format!("{{{}}}", body.join(","))
}

/// `writeSetting(w, name, value)` with the value already as JSON text.
fn write_setting_text(w: &mut W<'_>, name: &str, text: &str) -> R<()> {
    let pj = project_of(w).ok_or_else(|| JsErr("TypeError".into()))?;
    let rows: Vec<Row> = vec![row(name, "IFCTEXT", P::s(text))];
    w.upsert_pset(pj, TAKEDOWN_PSET, &rows)?;
    Ok(())
}

/// `projectOp(fn)`'s ending: `{ id: pj, ids: [pj] }`.
fn project_done(w: &W<'_>) -> R<OpDone> {
    let pj = project_of(w).ok_or_else(|| JsErr("TypeError".into()))?;
    Ok(OpDone { id: pj, ids: vec![pj] })
}

/// `setIn(name, key, value)`: one number of the Live or Weights table set, or taken out (a null or non-finite value).
pub fn set_in(w: &mut W<'_>, name: &str, key: &str, value: Option<f64>) -> R<OpDone> {
    let s = read_takedown_settings(w)?;
    let mut cur = if name.eq_ignore_ascii_case("live") { s.live } else { s.weights };
    match value.filter(|v| v.is_finite()) {
        None => cur.retain(|(k, _)| k != key),
        Some(v) => match cur.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = v,
            None => cur.push((key.to_string(), v)),
        },
    }
    write_setting_text(w, name, &stringify_numbers(&cur))?;
    project_done(w)
}
/// `setUseLoad(use, kN/m² | null)`
pub fn set_use_load(w: &mut W<'_>, use_: &str, value: Option<f64>) -> R<OpDone> {
    set_in(w, "Live", &txt(use_, 60), value)
}
/// `setWeight(guid, kN/m² | null)`
pub fn set_weight(w: &mut W<'_>, guid: &str, value: Option<f64>) -> R<OpDone> {
    set_in(w, "Weights", guid, value)
}
fn no_room() -> JsErr {
    JsErr("takedown.err.noroom".into())
}
/// `setRoomUse(guid, use)`
pub fn set_room_use(w: &mut W<'_>, guid: &str, use_: &str) -> R<OpDone> {
    let id = w.by_guid(guid)?.filter(|i| *i != 0.0).ok_or_else(no_room)?;
    w.upsert_pset(id, USE_PSET, &[row("OccupancyType", "IFCLABEL", P::s(&txt(use_, 60)))])?;
    Ok(OpDone { id, ids: vec![id] })
}
/// `setRoomsUse(guids, use)`: one use on many rooms.
pub fn set_rooms_use(w: &mut W<'_>, guids: &[String], use_: &str) -> R<OpDone> {
    let mut list: Vec<Id> = Vec::new();
    for g in guids {
        list.push(w.by_guid(g)?.unwrap_or(0.0));
    }
    if list.is_empty() || list.iter().any(|i| *i == 0.0) {
        return Err(no_room());
    }
    for id in &list {
        w.upsert_pset(*id, USE_PSET, &[row("OccupancyType", "IFCLABEL", P::s(&txt(use_, 60)))])?;
    }
    Ok(OpDone { id: list[0], ids: list })
}

/// One support of the takedown's input: `{ id, kind, self }`.
#[derive(Clone, Debug)]
pub struct Support {
    pub id: String,
    pub kind: String,
    pub self_: f64,
}
/// A load the takedown puts on the frame, with its keys in the order the JavaScript builds them.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    /// `{ type: 'udl', member, dir: 'Z', w }`
    Udl { member: String, w: f64 },
    /// `{ type: 'point', member, dir: 'Z', P, a }`
    Point { member: String, p: f64, a: f64 },
}
impl Load {
    pub fn json(&self) -> J {
        match self {
            Load::Udl { member, w } => json!({"type": "udl", "member": member, "dir": "Z", "w": w}),
            Load::Point { member, p, a } => json!({"type": "point", "member": member, "dir": "Z", "P": p, "a": a}),
        }
    }
    /// `JSON.stringify(load)`
    pub fn text(&self) -> String {
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
        match self {
            Load::Udl { member, w } => format!("{{\"type\":\"udl\",\"member\":{},\"dir\":\"Z\",\"w\":{}}}", q(member), num_str(*w)),
            Load::Point { member, p, a } => {
                format!("{{\"type\":\"point\",\"member\":{},\"dir\":\"Z\",\"P\":{},\"a\":{}}}", q(member), num_str(*p), num_str(*a))
            }
        }
    }
}
/// A load planned onto the frame: `{ kind: 'dead' | 'live', load }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub kind: String,
    pub load: Load,
}

/// `planFrameLoads(result, read, lengths, fromTop)`: `result` is `result.supports` (id → `(dead, live)` in kN), `supports` the
/// read's `input.supports`.
pub fn plan_frame_loads(
    result: &HashMap<String, (f64, f64)>,
    supports: &[Support],
    lengths: &HashMap<String, f64>,
    from_top: &HashSet<String>,
) -> (Vec<Planned>, usize) {
    let mut loads: Vec<Planned> = Vec::new();
    let mut members: Vec<&str> = Vec::new();
    let mut own: HashMap<&str, f64> = HashMap::new();
    for s in supports {
        own.insert(s.id.as_str(), if s.self_.is_nan() { 0.0 } else { s.self_ });
    }
    for s in supports {
        let l = lengths.get(&s.id).copied();
        let r = result.get(&s.id);
        let (Some(l), Some(r)) = (l, r) else { continue };
        if s.kind == "wall" || !(l > 0.0) {
            continue;
        }
        let self_ = own.get(s.id.as_str()).copied().unwrap_or(f64::NAN);
        for (kind, kn) in [("dead", r.0 - self_), ("live", r.1)] {
            let n = round(kn * 1e6) / 1000.0;
            if !(n > 0.5) {
                continue;
            }
            if !members.contains(&s.id.as_str()) {
                members.push(&s.id);
            }
            let load = if s.kind == "beam" {
                Load::Udl { member: s.id.clone(), w: -n / l }
            } else {
                Load::Point { member: s.id.clone(), p: -n, a: if from_top.contains(&s.id) { 0.0 } else { l } }
            };
            loads.push(Planned { kind: kind.to_string(), load });
        }
    }
    (loads, members.len())
}

/// The result of `putOnFrame`: `{ settings, put: [{ case, load }] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PutResult {
    pub settings: J,
    pub put: Vec<PutEntry>,
}
/// One entry of `put`: `{ case, load }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PutEntry {
    pub case: J,
    pub load: Load,
}
/// `putOnFrame(analysis, planned, previous, caseNames)`: the analysis settings with the planned loads in its first Dead and Live
/// cases; what an earlier run put there is taken out first. Err where the JavaScript throws (no `cases` array).
pub fn put_on_frame(analysis: &J, planned: &[Planned], previous: &[J], case_names: &HashMap<String, String>) -> Result<PutResult, JsErr> {
    let throw = || JsErr("TypeError".into());
    let mut next = analysis.clone();
    for p in previous {
        let cases = next.get_mut("cases").and_then(J::as_array_mut).ok_or_else(throw)?;
        let Some(c) = cases.iter_mut().find(|c| c.get("id") == p.get("case")) else { continue };
        let loads = c.get_mut("loads").and_then(J::as_array_mut).ok_or_else(throw)?;
        if let Some(i) = loads.iter().position(|l| Some(l) == p.get("load")) {
            loads.remove(i);
        }
    }
    let mut put: Vec<PutEntry> = Vec::new();
    for pl in planned {
        let cases = next.get_mut("cases").and_then(J::as_array_mut).ok_or_else(throw)?;
        let at = match cases.iter().position(|x| x.get("kind").and_then(J::as_str) == Some(pl.kind.as_str())) {
            Some(i) => i,
            None => {
                let dead = pl.kind == "dead";
                cases.push(json!({
                    "id": if dead { "D" } else { "L" },
                    "name": case_names.get(&pl.kind).cloned(),
                    "kind": pl.kind,
                    "selfWeight": if dead { 1 } else { 0 },
                    "loads": [],
                }));
                cases.len() - 1
            }
        };
        let c = cases.get_mut(at).ok_or_else(throw)?;
        let id = c.get("id").cloned().unwrap_or(J::Null);
        c.get_mut("loads").and_then(J::as_array_mut).ok_or_else(throw)?.push(pl.load.json());
        put.push(PutEntry { case: id, load: pl.load.clone() });
    }
    Ok(PutResult { settings: next, put })
}

/// `writePut(analysisJson, put)`: the analysis settings and the loads put on them, as one change.
pub fn write_put(w: &mut W<'_>, analysis_json: &str, put: &[PutEntry]) -> R<OpDone> {
    let pj = project_of(w).ok_or_else(|| JsErr("TypeError".into()))?;
    w.upsert_pset(pj, crate::analysis_bim::ANALYSIS_PSET, &[row("Settings", "IFCTEXT", P::s(analysis_json))])?;
    let text = format!(
        "[{}]",
        put.iter().map(|e| format!("{{\"case\":{},\"load\":{}}}", js_stringify(&e.case), e.load.text())).collect::<Vec<_>>().join(",")
    );
    write_setting_text(w, "Put", &text)?;
    project_done(w)
}

/// `JSON.stringify(v)` (numbers as `String(n)`; keys in the order the value holds them).
pub fn js_stringify(v: &J) -> String {
    match v {
        J::Null => "null".into(),
        J::Bool(b) => b.to_string(),
        J::Number(n) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.is_finite() { num_str(f) } else { "null".into() }
        }
        J::String(s) => serde_json::to_string(s).unwrap_or_default(),
        J::Array(a) => format!("[{}]", a.iter().map(js_stringify).collect::<Vec<_>>().join(",")),
        J::Object(m) => {
            let sorted: BTreeMap<&String, &J> = m.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(k, x)| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), js_stringify(x)))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
    }
}
