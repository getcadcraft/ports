//! frame/frame-panel.js (0.17.0), shared by every app that ships the frame panel (DetailCraft, PartCraft): the logic the panel keeps apart
//! from its widgets. One copy, in the lowest layer both can use (cc-cad, L1; cc-part is L2 and cc-detail L3, so neither could host it for the
//! other). It holds the check of untrusted analysis settings (`cleanAnalysis`, with `cleanLoads` of frame-loads-panel.js, `cleanDyn` of
//! frame-dynamics-panel.js and `normalLocks` of frame-analytical.js, which it calls), the end and foot rules of members, and the round steps
//! of a drag. The panel itself (`framePanel(host)`) is page code and is not here.
//!
//! `cleanDesign` and `cleanConcrete` (frame-design.js, frame-concrete.js) live in the DetailCraft crate (L3): the caller hands them in as
//! [`Cleaners`]. `cleanLoads` takes its seismic system ids from [`SEISMIC_SYSTEM_IDS`] (`systemById` of seismic-asce7.js; a DetailCraft
//! test keeps the list equal to that table).

use serde_json::{Map, Value, json};

use crate::js::{self, slice16, trim};

/// The actions of a member (`ACTIONS`).
pub const ACTIONS: [&str; 6] = ["N", "Vy", "Vz", "T", "My", "Mz"];
/// Result display modes (`MODES`).
pub const MODES: [&str; 8] = ["deflected", "My", "Mz", "N", "Vz", "Vy", "T", "off"];
/// Load directions the panel offers (`DIRS`).
pub const DIRS: [&str; 7] = ["down", "X", "Y", "Z", "x", "y", "z"];
/// The nodes a lock holds are one tolerance apart at least (`LOCK_TOL`, mm).
pub const LOCK_TOL: f64 = 10.0;
/// `CASE_KINDS` (frame-model.js).
pub const CASE_KINDS: [&str; 7] = ["dead", "live", "roof", "wind", "snow", "seismic", "other"];
/// `LOAD_DIRS` (frame-model.js).
pub const LOAD_DIRS: [&str; 6] = ["X", "Y", "Z", "x", "y", "z"];
/// `SHARES` (frame-model.js).
pub const SHARES: [&str; 2] = ["length", "equal"];
/// `TOTAL_DIRS` (frame-model.js).
pub const TOTAL_DIRS: [&str; 3] = ["X", "Y", "Z"];
/// The ids of the seismic force-resisting systems of seismic-asce7.js (`SYSTEMS`), in its order.
pub const SEISMIC_SYSTEM_IDS: [&str; 7] = ["steel-smf", "steel-omf", "steel-scbf", "steel-ocbf", "steel-nd", "rc-smf", "rc-coupled-walls"];

/// frame-loads-panel.js `SPEED_UNITS`: metres per second in one wind-speed unit (`ms`, `mph`, `kmh`).
pub const SPEED_UNITS: [(&str, f64); 3] = [("ms", 1.0), ("mph", 0.44704), ("kmh", 1.0 / 3.6)];

/// frame-loads-panel.js `DEFAULT_LOADS`: the wind, seismic site and combination settings a file without any gets.
pub fn default_loads() -> Value {
    json!({
        "wind": { "edition": "7-16", "V": 0, "vUnit": "mph", "exposure": "C", "Kzt": 1, "Kd": 0.85, "ze": 0, "G": 0.85, "enclosure": "enclosed",
                  "h": null, "cpLee": null, "ecc": 0, "dir": "both" },
        "site": { "edition": "7-16", "Ss": 0, "S1": 0, "SMS": 0, "SM1": 0, "siteClass": "D", "d1exception": false, "TL": 8, "risk": "II",
                  "system": "rc-smf", "Ie": 1, "rho": 1, "lat": "", "lon": "", "mp": null },
        "combos": { "method": "lrfd" }
    })
}

/// The cleaners of the other frame modules `cleanAnalysis` calls: the design settings (never absent), the concrete settings, the loads
/// settings and the dynamics settings (absent = nothing to keep).
pub struct Cleaners<'a> {
    pub design: &'a dyn Fn(Option<&Value>) -> Value,
    pub concrete: &'a dyn Fn(Option<&Value>) -> Option<Value>,
    pub loads: &'a dyn Fn(Option<&Value>) -> Option<Value>,
    pub dynamics: &'a dyn Fn(Option<&Value>) -> Option<Value>,
}

/// `dirKey(d)`: the language key of a direction.
pub fn dir_key(d: &str) -> String {
    if d == "down" {
        "down".into()
    } else if d == d.to_uppercase() {
        format!("g{}", d.to_lowercase())
    } else {
        format!("l{}", d.to_lowercase())
    }
}

fn field<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(|x| x.get(k))
}
/// `Number(v)`; `undefined` is NaN.
fn number(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, js::to_number)
}
fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
/// `String(v ?? '')` for a value that may be absent.
fn text_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    }
}

/// `txt(s, max)`: control characters become spaces, then trimmed and cut to `max` UTF-16 units.
fn txt(v: Option<&Value>, max: usize) -> String {
    let s: String = text_or_empty(v).chars().map(|c| if (c as u32) < 0x20 || c == '\u{7f}' { ' ' } else { c }).collect();
    slice16(trim(&s), max)
}
/// `fin(v, lo, hi)`: `Number(v)` when finite and within the range.
fn fin(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let n = number(v);
    (n.is_finite() && n >= lo && n <= hi).then_some(n)
}
fn fin_wide(v: Option<&Value>) -> Option<f64> {
    fin(v, -1e12, 1e12)
}
fn vec3(v: Option<&Value>) -> Option<Vec<f64>> {
    let a = v.and_then(Value::as_array).filter(|a| a.len() == 3)?;
    a.iter().map(|x| fin_wide(Some(x))).collect()
}
fn six(v: Option<&Value>) -> Option<Vec<f64>> {
    let a = v.and_then(Value::as_array).filter(|a| a.len() == 6)?;
    // `x ?? 0`: a hole or null is 0
    Some(a.iter().map(|x| if x.is_null() { 0.0 } else { fin_wide(Some(x)).unwrap_or(0.0) }).collect())
}
fn springs(v: Option<&Value>) -> Option<Vec<f64>> {
    let a = v.and_then(Value::as_array).filter(|a| a.len() == 6)?;
    let k: Vec<f64> = a
        .iter()
        .map(|x| {
            let n = js::to_number(x);
            if n.is_finite() && n > 0.0 { n.min(1e15) } else { 0.0 }
        })
        .collect();
    k.iter().any(|v| *v > 0.0).then_some(k)
}
fn flags(v: Option<&Value>) -> Option<Vec<bool>> {
    let a = v.and_then(Value::as_array).filter(|a| a.len() == 6)?;
    Some(a.iter().map(|x| x.as_bool() == Some(true) || x.as_f64() == Some(1.0)).collect())
}
fn num_vec(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| json!(x)).collect())
}

/// `normalLocks(list)`: the clean `[{ from, at }]`, one per place.
pub fn normal_locks(v: Option<&Value>) -> Vec<Value> {
    let dist = |a: &[f64], b: &[f64]| js::hypot_n(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<f64>>());
    let lock3 = |x: Option<&Value>| -> Option<Vec<f64>> {
        let a = x.and_then(Value::as_array).filter(|a| a.len() == 3)?;
        a.iter()
            .map(|c| {
                let n = js::to_number(c);
                (n.is_finite() && !c.is_null() && c.as_str() != Some("")).then_some(n)
            })
            .collect()
    };
    let mut out: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    for l in list(v).iter().take(5000) {
        if let (Some(from), Some(at)) = (lock3(l.get("from")), lock3(l.get("at")))
            && !out.iter().any(|(f, _)| dist(f, &from) <= LOCK_TOL)
        {
            out.push((from, at));
        }
    }
    out.into_iter().map(|(f, a)| json!({ "from": num_vec(&f), "at": num_vec(&a) })).collect()
}

// ---- frame-loads-panel.js cleanLoads ----

/// frame-loads-panel.js `n(v, d, lo, hi)`: a number, or a typed number, within the range.
fn n_or(v: Option<&Value>, d: Option<f64>, lo: f64, hi: f64) -> Value {
    let x = match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) if !s.trim().is_empty() => Some(js::str_to_number(s)),
        _ => None,
    };
    match x {
        Some(x) if x.is_finite() && x >= lo && x <= hi => json!(x),
        _ => d.map_or(Value::Null, |d| json!(d)),
    }
}
fn one_of(v: Option<&Value>, set: &[&str], d: &str) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if set.contains(&s) => s.to_string(),
        _ => d.to_string(),
    }
}

/// `cleanLoads(x)`: wind, seismic site and combination settings, or `None` when the file has none.
pub fn clean_loads(x: Option<&Value>) -> Option<Value> {
    let x = x.filter(|v| v.is_object() || v.is_array())?;
    let (w, s, c) = (x.get("wind"), x.get("site"), x.get("combos"));
    let mp = field(s, "mp").and_then(|mp| {
        let p = mp.get("periods").and_then(Value::as_array)?;
        let o = mp.get("ordinates").and_then(Value::as_array)?;
        let ps: Vec<Option<f64>> = p.iter().map(Value::as_f64).collect();
        let os: Vec<Option<f64>> = o.iter().map(Value::as_f64).collect();
        let fine = p.len() == o.len()
            && p.len() >= 2
            && p.len() <= 60
            && ps.iter().enumerate().all(|(k, v)| {
                v.is_some_and(|v| v.is_finite() && v >= 0.0 && (k == 0 || ps.get(k - 1).copied().flatten().is_some_and(|prev| v > prev)))
            })
            && os.iter().all(|v| v.is_some_and(|v| v.is_finite() && v >= 0.0));
        fine.then(|| json!({ "periods": ps.iter().flatten().collect::<Vec<_>>(), "ordinates": os.iter().flatten().collect::<Vec<_>>() }))
    });
    let enclosure = match field(w, "enclosure").and_then(Value::as_str) {
        Some(e) if ["enclosed", "partial", "open"].contains(&e) => e,
        _ => "enclosed",
    };
    let system = match field(s, "system").and_then(Value::as_str) {
        Some(id) if SEISMIC_SYSTEM_IDS.contains(&id) => id.to_string(),
        _ => "rc-smf".to_string(),
    };
    let short = |v: Option<&Value>| slice16(&text_or_empty(v), 12);
    Some(json!({
        "wind": {
            "edition": one_of(field(w, "edition"), &["7-16", "7-10"], "7-16"), "V": n_or(field(w, "V"), Some(0.0), 0.0, 120.0),
            "vUnit": one_of(field(w, "vUnit"), &["ms", "mph", "kmh"], "mph"), "exposure": one_of(field(w, "exposure"), &["B", "C", "D"], "C"),
            "Kzt": n_or(field(w, "Kzt"), Some(1.0), 0.5, 5.0), "Kd": n_or(field(w, "Kd"), Some(0.85), 0.5, 1.2),
            "ze": n_or(field(w, "ze"), Some(0.0), 0.0, 6000.0), "G": n_or(field(w, "G"), Some(0.85), 0.5, 3.0), "enclosure": enclosure,
            "h": n_or(field(w, "h"), None, 1.0, 1e6), "cpLee": n_or(field(w, "cpLee"), None, -2.0, 0.0),
            "ecc": n_or(field(w, "ecc"), Some(0.0), 0.0, 0.5), "dir": one_of(field(w, "dir"), &["X", "Y", "both"], "both")
        },
        "site": {
            "edition": one_of(field(s, "edition"), &["7-16", "7-22"], "7-16"), "Ss": n_or(field(s, "Ss"), Some(0.0), 0.0, 5.0),
            "S1": n_or(field(s, "S1"), Some(0.0), 0.0, 3.0), "SMS": n_or(field(s, "SMS"), Some(0.0), 0.0, 6.0), "SM1": n_or(field(s, "SM1"), Some(0.0), 0.0, 4.0),
            "siteClass": one_of(field(s, "siteClass"), &["A", "B", "C", "D"], "D"), "d1exception": field(s, "d1exception") == Some(&Value::Bool(true)),
            "TL": n_or(field(s, "TL"), Some(8.0), 1.0, 30.0), "risk": one_of(field(s, "risk"), &["I", "II", "III", "IV"], "II"),
            "system": system, "Ie": n_or(field(s, "Ie"), Some(1.0), 1.0, 1.5), "rho": n_or(field(s, "rho"), Some(1.0), 1.0, 1.5),
            "lat": short(field(s, "lat")), "lon": short(field(s, "lon")), "mp": mp
        },
        "combos": { "method": if field(c, "method").and_then(Value::as_str) == Some("asd") { "asd" } else { "lrfd" } }
    }))
}

// ---- frame-dynamics-panel.js cleanDyn ----

fn dnum(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    let x = number(v);
    if x.is_finite() && x >= lo && x <= hi { x } else { d }
}
fn pick(v: Option<&Value>, set: &[&str], d: &str) -> String {
    one_of(v, set, d)
}
fn idx(v: Option<&Value>, i: usize) -> Option<&Value> {
    v.and_then(|a| a.get(i))
}

/// `cleanDyn(x)`: response spectrum, time history and pushover settings, or `None` when the file has none.
pub fn clean_dyn(x: Option<&Value>) -> Option<Value> {
    let x = x.filter(|v| v.is_object() || v.is_array())?;
    let mass: Vec<Value> = list(x.get("mass"))
        .iter()
        .take(50)
        .map(|q| (slice16(&text_or_empty(q.get("case")), 20), dnum(q.get("f"), 0.0, 0.0, 10.0)))
        .filter(|(c, _)| !c.is_empty())
        .map(|(c, f)| json!({ "case": c, "f": f }))
        .collect();
    let n_modes = number(x.get("nModes"));
    let n_modes = if [6.0, 10.0, 12.0, 20.0, 30.0, 40.0].contains(&n_modes) { n_modes } else { 12.0 };
    let r = x.get("rs").filter(|v| js::truthy(Some(*v)));
    let sp = field(r, "spectrum").filter(|v| js::truthy(Some(*v)));
    let rows: Vec<Value> = list(field(sp, "rows"))
        .iter()
        .take(400)
        .map(|q| (dnum(idx(Some(q), 0), f64::NAN, 0.0, 1000.0), dnum(idx(Some(q), 1), f64::NAN, 0.0, 100.0)))
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map(|(a, b)| json!([a, b]))
        .collect();
    let spectrum = if field(sp, "kind").and_then(Value::as_str) == Some("table") {
        json!({ "kind": "table", "unit": pick(field(sp, "unit"), &["g", "ms2"], "g"), "rows": rows })
    } else {
        json!({ "kind": "asce7", "SDS": dnum(field(sp, "SDS"), 1.0, 0.0, 5.0), "SD1": dnum(field(sp, "SD1"), 0.6, 0.0, 3.0), "TL": dnum(field(sp, "TL"), 8.0, 1.0, 30.0) })
    };
    let sc = field(r, "scale");
    let dirs = field(r, "dirs");
    let rs = json!({
        "spectrum": spectrum,
        "xi": dnum(field(r, "xi"), 0.05, 0.001, 0.5), "method": pick(field(r, "method"), &["cqc", "srss", "tenpct", "abs"], "cqc"),
        "directional": pick(field(r, "directional"), &["100-30", "srss"], "100-30"),
        "dirs": { "X": dnum(field(dirs, "X"), 1.0, 0.0, 10.0), "Y": dnum(field(dirs, "Y"), 1.0, 0.0, 10.0), "Z": dnum(field(dirs, "Z"), 0.0, 0.0, 10.0) },
        "scale": {
            "mode": pick(field(sc, "mode"), &["none", "factor", "target"], "none"), "factor": dnum(field(sc, "factor"), 1.0, 0.01, 100.0),
            "target": { "X": dnum(field(field(sc, "target"), "X"), 0.0, 0.0, 1e9), "Y": dnum(field(field(sc, "target"), "Y"), 0.0, 0.0, 1e9) },
            "upOnly": field(sc, "upOnly") != Some(&Value::Bool(false))
        }
    });
    let t = x.get("th").filter(|v| js::truthy(Some(*v)));
    let mo = field(t, "motion").filter(|v| js::truthy(Some(*v)));
    let motion = if field(mo, "kind").and_then(Value::as_str) == Some("table") {
        let a: Option<Vec<f64>> = match field(mo, "a").and_then(Value::as_array) {
            Some(a) if a.len() <= 5000 => Some(a.iter().map(js::to_number).filter(|v| v.is_finite()).collect()),
            _ => None,
        };
        let n = dnum(field(mo, "n"), a.as_ref().map_or(0.0, |a| a.len() as f64), 0.0, 1e7).floor();
        let mut m = json!({
            "kind": "table", "unit": pick(field(mo, "unit"), &["g", "ms2"], "g"), "dt": dnum(field(mo, "dt"), 0.01, 1e-5, 10.0),
            "name": slice16(&text_or_empty(field(mo, "name")), 80), "n": n
        });
        if let (Some(a), Some(o)) = (a.filter(|a| a.len() > 1), m.as_object_mut()) {
            o.insert("a".into(), num_vec(&a));
        }
        m
    } else {
        json!({
            "kind": "synthetic", "type": pick(field(mo, "type"), &["sine", "pulse-half-sine", "pulse-rect"], "sine"),
            "amp": dnum(field(mo, "amp"), 1.0, 0.0, 100.0), "f": dnum(field(mo, "f"), 1.0, 0.01, 100.0),
            "cycles": dnum(field(mo, "cycles"), 10.0, 1.0, 200.0), "dur": dnum(field(mo, "dur"), 0.5, 0.01, 60.0)
        })
    };
    let dp = field(t, "damping");
    let dm = field(dp, "modes");
    let th = json!({
        "motion": motion, "dir": pick(field(t, "dir"), &["X", "Y", "Z"], "X"), "scale": dnum(field(t, "scale"), 1.0, 0.0, 100.0),
        "method": pick(field(t, "method"), &["modal", "direct"], "modal"),
        "damping": {
            "kind": pick(field(dp, "kind"), &["modal", "rayleigh"], "modal"), "xi": dnum(field(dp, "xi"), 0.05, 0.001, 0.5),
            "modes": [dnum(idx(dm, 0), 1.0, 1.0, 60.0).floor(), dnum(idx(dm, 1), 3.0, 1.0, 60.0).floor()]
        },
        "h": dnum(field(t, "h"), 0.0, 0.0, 1.0), "tail": dnum(field(t, "tail"), 0.0, 0.0, 120.0)
    });
    let p = x.get("push").filter(|v| js::truthy(Some(*v)));
    let push = json!({
        "dir": pick(field(p, "dir"), &["X", "Y"], "X"), "pattern": pick(field(p, "pattern"), &["mode", "uniform"], "mode"),
        "fy": dnum(field(p, "fy"), 355.0, 50.0, 2000.0), "r": dnum(field(p, "r"), 0.0, 0.0, 0.3), "target": dnum(field(p, "target"), 0.0, 0.0, 1e5),
        "steps": dnum(field(p, "steps"), 60.0, 10.0, 300.0).floor(), "pdelta": field(p, "pdelta") == Some(&Value::Bool(true)),
        "gravity": slice16(&text_or_empty(field(p, "gravity")), 20)
    });
    Some(json!({ "mass": mass, "nModes": n_modes, "rs": rs, "th": th, "push": push }))
}

// ---- frame-panel.js cleanAnalysis ----

fn clean_load(l: &Value) -> Option<Value> {
    if !l.is_object() {
        return None;
    }
    let ty = l.get("type").and_then(Value::as_str).unwrap_or("");
    match ty {
        "node" => {
            let (at, f) = (vec3(l.get("at")), six(l.get("F")));
            Some(json!({ "type": "node", "at": num_vec(&at?), "F": num_vec(&f?) }))
        }
        "floor" => {
            let p = fin(l.get("p"), -10.0, 10.0)?;
            (p != 0.0).then(|| json!({ "type": "floor", "p": p }))
        }
        "total" => {
            let f = fin_wide(l.get("F")).filter(|f| *f != 0.0)?;
            let mut members: Vec<String> = Vec::new();
            for m in list(l.get("members")).iter().take(2000) {
                let m = txt(Some(m), 40);
                if !m.is_empty() && !members.contains(&m) {
                    members.push(m);
                }
            }
            let dir = l.get("dir").and_then(Value::as_str).filter(|d| TOTAL_DIRS.contains(d))?;
            let share = l.get("share").and_then(Value::as_str).filter(|d| SHARES.contains(d))?;
            (!members.is_empty()).then(|| json!({ "type": "total", "members": members, "dir": dir, "F": f, "share": share }))
        }
        _ => {
            let member = txt(l.get("member"), 40);
            let dir = l.get("dir").and_then(Value::as_str).filter(|d| LOAD_DIRS.contains(d))?;
            if member.is_empty() {
                return None;
            }
            let unset = |k: &str| l.get(k).is_none_or(Value::is_null);
            match ty {
                "udl" => {
                    let w = fin_wide(l.get("w"))?;
                    let mut o = Map::new();
                    o.insert("type".into(), json!("udl"));
                    o.insert("member".into(), json!(member));
                    o.insert("dir".into(), json!(dir));
                    o.insert("w".into(), json!(w));
                    let w2 = if unset("w2") { None } else { fin_wide(l.get("w2")) };
                    if let Some(w2) = w2.filter(|w2| *w2 != w) {
                        o.insert("w2".into(), json!(w2));
                    }
                    let a = if unset("a") { None } else { fin(l.get("a"), 0.0, 1e12) };
                    let b = if unset("b") { None } else { fin(l.get("b"), 0.0, 1e12) };
                    if let Some(a) = a {
                        o.insert("a".into(), json!(a));
                    }
                    if let Some(b) = b {
                        o.insert("b".into(), json!(b));
                    }
                    if let (Some(a), Some(b)) = (a, b)
                        && b <= a
                    {
                        return None;
                    }
                    Some(Value::Object(o))
                }
                "point" => {
                    let (p, a) = (fin_wide(l.get("P")), fin(l.get("a"), 0.0, 1e12));
                    Some(json!({ "type": "point", "member": member, "dir": dir, "P": p?, "a": a? }))
                }
                _ => None,
            }
        }
    }
}

/// `cleanAnalysis(a)`: untrusted analysis settings (a model file, an IFC property, the clipboard) → clean, or `None`.
pub fn clean_analysis(a: &Value, c: &Cleaners) -> Option<Value> {
    if !(a.is_object() || a.is_array()) {
        return None;
    }
    let is = |k: &str, v: &str| a.get(k).and_then(Value::as_str) == Some(v);
    let mut out = Map::new();
    out.insert("bases".into(), json!(if is("bases", "pinned") { "pinned" } else { "fixed" }));
    out.insert("beamEnds".into(), json!(if is("beamEnds", "pinned") { "pinned" } else { "rigid" }));
    out.insert("braces".into(), json!(if is("braces", "rigid") { "rigid" } else { "pinned" }));
    let mut ids: Vec<String> = Vec::new();
    let mut cases = Vec::new();
    for c in list(a.get("cases")).iter().take(50) {
        let id = txt(c.get("id"), 20);
        if id.is_empty() || ids.contains(&id) {
            continue;
        }
        ids.push(id.clone());
        let loads: Vec<Value> = list(c.get("loads")).iter().take(20000).filter_map(clean_load).collect();
        let name = txt(c.get("name"), 60);
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.insert("name".into(), json!(if name.is_empty() { id.clone() } else { name }));
        o.insert("kind".into(), json!(one_of(c.get("kind"), &CASE_KINDS, "other")));
        o.insert(
            "selfWeight".into(),
            json!(fin(Some(c.get("selfWeight").filter(|v| !v.is_null()).unwrap_or(&json!(0))), -100.0, 100.0).unwrap_or(0.0)),
        );
        o.insert("loads".into(), Value::Array(loads));
        if let Some(g) = c.get("gen").and_then(Value::as_str).filter(|g| *g == "elf" || *g == "wind") {
            o.insert("gen".into(), json!(g));
        }
        cases.push(Value::Object(o));
    }
    out.insert("cases".into(), Value::Array(cases));
    let mut cids: Vec<String> = Vec::new();
    let mut combos = Vec::new();
    for c in list(a.get("combos")).iter().take(200) {
        let id = txt(c.get("id"), 20);
        if id.is_empty() || cids.contains(&id) {
            continue;
        }
        cids.push(id.clone());
        let factors: Vec<Value> = list(c.get("factors"))
            .iter()
            .take(50)
            .map(|f| (txt(f.get("case"), 20), fin(f.get("f"), -1000.0, 1000.0)))
            .filter(|(k, v)| ids.contains(k) && v.is_some())
            .map(|(k, v)| json!({ "case": k, "f": v }))
            .collect();
        let name = txt(c.get("name"), 60);
        let mut cb = Map::new();
        cb.insert("id".into(), json!(id));
        cb.insert("name".into(), json!(if name.is_empty() { id.clone() } else { name }));
        cb.insert("factors".into(), Value::Array(factors));
        if let Some(l) = c.get("limit").and_then(Value::as_str).filter(|l| *l == "strength" || *l == "service") {
            cb.insert("limit".into(), json!(l));
            cb.insert("clause".into(), json!(txt(c.get("clause"), 120)));
        }
        combos.push(Value::Object(cb));
    }
    out.insert("combos".into(), Value::Array(combos));
    let mut supports = Vec::new();
    for s in list(a.get("supports")).iter().take(5000) {
        if let (Some(at), Some(fix)) = (vec3(s.get("at")), flags(s.get("fix"))) {
            let mut o = Map::new();
            o.insert("at".into(), num_vec(&at));
            o.insert("fix".into(), json!(fix));
            if let Some(k) = springs(s.get("k")) {
                o.insert("k".into(), num_vec(&k));
            }
            supports.push(Value::Object(o));
        }
    }
    out.insert("supports".into(), Value::Array(supports));
    let mut ends = Vec::new();
    for e in list(a.get("ends")).iter().take(20000) {
        let member = txt(e.get("member"), 40);
        let end = e.get("end").and_then(Value::as_str).filter(|v| *v == "start" || *v == "end");
        let kind = e.get("kind").and_then(Value::as_str).filter(|v| *v == "rigid" || *v == "pinned");
        if let (false, Some(end), Some(kind)) = (member.is_empty(), end, kind) {
            ends.push(json!({ "member": member, "end": end, "kind": kind }));
        }
    }
    out.insert("ends".into(), Value::Array(ends));
    out.insert("design".into(), (c.design)(a.get("design")));
    let locks = normal_locks(a.get("locks"));
    if !locks.is_empty() {
        out.insert("locks".into(), Value::Array(locks));
    }
    let mut leave: Vec<String> = Vec::new();
    for g in list(a.get("leave")).iter().take(20000) {
        let g = txt(Some(g), 40);
        if !g.is_empty() && !leave.contains(&g) {
            leave.push(g);
        }
    }
    if !leave.is_empty() {
        out.insert("leave".into(), json!(leave));
    }
    if a.get("secondOrder") == Some(&Value::Bool(true)) {
        out.insert("secondOrder".into(), json!(true));
    }
    if let Some(f) = a.get("fem").filter(|v| v.is_object() || v.is_array()) {
        let modes = number(f.get("modes"));
        let modes = if [3.0, 6.0, 10.0, 20.0].contains(&modes) { modes } else { 6.0 };
        let bending = if f.get("bending").and_then(Value::as_str) == Some("dkq") { "dkq" } else { "mitc4" };
        out.insert("fem".into(), json!({ "modes": modes, "bending": bending }));
    }
    if let Some(l) = (c.loads)(a.get("loads")) {
        out.insert("loads".into(), l);
    }
    if let Some(d) = (c.dynamics)(a.get("dyn")) {
        out.insert("dyn".into(), d);
    }
    if let Some(c) = (c.concrete)(a.get("concrete")) {
        out.insert("concrete".into(), c);
    }
    Some(Value::Object(out))
}

// ---- end and foot rules ----

fn ends_of(a: &Value) -> &[Value] {
    list(a.get("ends"))
}
/// `endKind(a, id, end)`: one end's own rule of a member: `rule`, `rigid` or `pinned`.
pub fn end_kind(a: &Value, id: &str, end: &str) -> String {
    ends_of(a)
        .iter()
        .find(|e| e.get("member").and_then(Value::as_str) == Some(id) && e.get("end").and_then(Value::as_str) == Some(end))
        .and_then(|e| e.get("kind").and_then(Value::as_str))
        .filter(|k| !k.is_empty())
        .unwrap_or("rule")
        .to_string()
}
/// `endShared(a, ids, end)`: the rule shared by several members' end, or `mixed`.
pub fn end_shared(a: &Value, ids: &[String], end: &str) -> String {
    let mut k: Vec<String> = Vec::new();
    for id in ids {
        let v = end_kind(a, id, end);
        if !k.contains(&v) {
            k.push(v);
        }
    }
    if k.len() == 1 { k.remove(0) } else { "mixed".into() }
}
/// `setEnds(a, ids, end, v, exist)`: give every listed member's end the rule `v` (`rule` removes the own rule); members
/// not in `exist` (when given) are skipped. Edits `a` in place.
pub fn set_ends(a: &mut Value, ids: &[String], end: &str, v: &str, exist: Option<&[String]>) {
    let mut set: Vec<&String> = Vec::new();
    for id in ids {
        if exist.is_none_or(|e| e.contains(id)) && !set.contains(&id) {
            set.push(id);
        }
    }
    let mut kept: Vec<Value> = ends_of(a)
        .iter()
        .filter(|e| {
            !(e.get("end").and_then(Value::as_str) == Some(end)
                && e.get("member").and_then(Value::as_str).is_some_and(|m| set.iter().any(|s| s.as_str() == m)))
        })
        .cloned()
        .collect();
    if v != "rule" {
        for id in set {
            kept.push(json!({ "member": id, "end": end, "kind": v }));
        }
    }
    if let Some(o) = a.as_object_mut() {
        o.insert("ends".into(), Value::Array(kept));
    }
}

/// Metric round distances for a drag (mm) and the imperial ones (`SNAP_STEPS`).
pub const SNAP_METRIC: [f64; 6] = [10.0, 50.0, 100.0, 250.0, 500.0, 1000.0];
/// See [`SNAP_METRIC`].
pub const SNAP_IMPERIAL: [f64; 5] = [25.4, 76.2, 152.4, 304.8, 1524.0];
/// `snapStep(mmPerPx, metric)`: the first round step that is at least 6 px on screen.
pub fn snap_step(mm_per_px: f64, metric: bool) -> f64 {
    let l: &[f64] = if metric { &SNAP_METRIC } else { &SNAP_IMPERIAL };
    l.iter().copied().find(|v| *v >= 6.0 * mm_per_px).or_else(|| l.last().copied()).unwrap_or(f64::NAN)
}
/// `snapAlong(s, L, { step, tol })`: the distance along a member of length `l` after snapping and what it snapped to.
pub fn snap_along(s: f64, l: f64, step: f64, tol: f64) -> (f64, &'static str) {
    let x = 0f64.max(l.min(s));
    let mut best: Option<(f64, &'static str)> = None;
    for (a, snap) in [(0.0, "end"), (l / 3.0, "third"), (l / 2.0, "middle"), (2.0 * l / 3.0, "third"), (l, "end")] {
        if (x - a).abs() <= tol && best.is_none_or(|(b, _)| (x - a).abs() < (x - b).abs()) {
            best = Some((a, snap));
        }
    }
    best.unwrap_or_else(|| (0f64.max(l.min(js::round(x / step) * step)), "step"))
}

fn p3(v: Option<&Value>) -> [f64; 3] {
    let g = |i: usize| number(idx(v, i));
    [g(0), g(1), g(2)]
}
/// `footOf(m)`: the foot of a column (its lower end).
pub fn foot_of(m: &Value) -> [f64; 3] {
    let (s, e) = (p3(m.get("start")), p3(m.get("end")));
    if s[2] <= e[2] { s } else { e }
}
fn near_pt(p: [f64; 3], q: [f64; 3]) -> bool {
    js::hypot_n(&[p[0] - q[0], p[1] - q[1], p[2] - q[2]]) <= 1.0
}
fn support_at<'a>(a: &'a Value, foot: [f64; 3]) -> Option<&'a Value> {
    list(a.get("supports")).iter().find(|x| near_pt(p3(x.get("at")), foot))
}
fn fix_of(s: &Value) -> Vec<bool> {
    list(s.get("fix")).iter().map(|b| js::truthy(Some(b))).collect()
}
/// `footKind(a, m)`: a column's own foot rule: `rule`, `fixed`, `pinned` or `free`.
pub fn foot_kind(a: &Value, m: &Value) -> &'static str {
    match support_at(a, foot_of(m)) {
        None => "rule",
        Some(s) => {
            let f = fix_of(s);
            if f.iter().all(|b| *b) {
                "fixed"
            } else if !f.iter().any(|b| *b) {
                "free"
            } else {
                "pinned"
            }
        }
    }
}
/// `footShared(a, cols)`.
pub fn foot_shared(a: &Value, cols: &[Value]) -> &'static str {
    let mut k: Vec<&'static str> = Vec::new();
    for m in cols {
        let v = foot_kind(a, m);
        if !k.contains(&v) {
            k.push(v);
        }
    }
    if k.len() == 1 { k.first().copied().unwrap_or("mixed") } else { "mixed" }
}
fn set_supports(a: &mut Value, s: Vec<Value>) {
    if let Some(o) = a.as_object_mut() {
        o.insert("supports".into(), Value::Array(s));
    }
}
fn without_foot(a: &Value, foot: [f64; 3]) -> Vec<Value> {
    list(a.get("supports")).iter().filter(|q| !near_pt(p3(q.get("at")), foot)).cloned().collect()
}
/// `setFeet(a, cols, v)`: set the foot rule (`fixed`, `pinned`, `free`, or `rule` for none) of every listed column in place.
pub fn set_feet(a: &mut Value, cols: &[Value], v: &str) {
    let fix: Option<Vec<bool>> = match v {
        "fixed" => Some(vec![true; 6]),
        "pinned" => Some(vec![true, true, true, false, false, true]),
        "free" => Some(vec![false; 6]),
        _ => None,
    };
    for m in cols {
        let foot = foot_of(m);
        let mut s = without_foot(a, foot);
        if let Some(f) = &fix {
            s.push(json!({ "at": foot, "fix": f }));
        }
        set_supports(a, s);
    }
}
/// `footSpring(a, m)`: a column's own base springs `[kx, ky, kz]` (N/mm) or `None`.
pub fn foot_spring(a: &Value, m: &Value) -> Option<[f64; 3]> {
    let k = list(support_at(a, foot_of(m))?.get("k"));
    (!k.is_empty()).then(|| [number(k.first()), number(k.get(1)), number(k.get(2))])
}
/// `setFeetSpring(a, cols, k3)`: set the base springs of every listed column; all three zero takes the springs off.
pub fn set_feet_spring(a: &mut Value, cols: &[Value], k3: [f64; 3]) {
    let or0 = |x: f64| if x == 0.0 || x.is_nan() { 0.0 } else { x };
    let k = [or0(k3[0]), or0(k3[1]), or0(k3[2]), 0.0, 0.0, 0.0];
    for m in cols {
        let foot = foot_of(m);
        let base: Vec<bool> = match support_at(a, foot) {
            Some(cur) => fix_of(cur),
            None if a.get("bases").and_then(Value::as_str) == Some("pinned") => vec![true, true, true, false, false, true],
            None => vec![true; 6],
        };
        let mut s = without_foot(a, foot);
        if k.iter().any(|v| *v > 0.0) {
            let fix: Vec<bool> =
                base.iter().enumerate().map(|(i, f)| if k.get(i).is_some_and(|v| *v > 0.0) { false } else { *f }).collect();
            s.push(json!({ "at": foot, "fix": fix, "k": k }));
        }
        set_supports(a, s);
    }
}
