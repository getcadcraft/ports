//! elec-circuits.js (BimCraft 0.17.0): electrical circuits, one for each breaker of a panel: the project's electrical settings and cable
//! makeups, the circuits read from the file, the cable's route, the checks (load, voltage drop, breaker and conductor against the load), the
//! writing of circuits (an IfcDistributionCircuit with its breaker, cable and ports) and a panel's schedule.
//!
//! The JavaScript's error parameters (`fail(key, params)`) are not kept: an error here is its catalog key, as everywhere in this crate.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::writer::{QRow, Row, W, round_d, row};
use crate::elec_loads::cmp_tag;
use crate::elec_wire as ew;
use crate::jsv::{self, get, num, sstr, sval, truthy};
use crate::res_elec::{DeviceRead, ELEC_PSET, is_board, read_devices_ifc, volts_of};
use crate::wapi::{JV, P};

pub const CIRCUIT_PSET: &str = "CadCraft_Circuit";
pub const PANEL_SYS_PSET: &str = "CadCraft_PanelSystem";
pub const SETTINGS_PSET: &str = "CadCraft_ElectricalSettings";
pub const MAKEUP_PSET: &str = "CadCraft_ElectricalMakeups";
/// the space around a panel, mm; commonly published figures, typed over by the person
pub const SPACE_FIGURES: [(&str, &str, f64, f64, f64); 4] = [
    ("workDepth", "WorkDepth", 300.0, 5000.0, 914.0),
    ("workWidthMin", "WorkWidthMin", 300.0, 3000.0, 762.0),
    ("workHeight", "WorkHeight", 1000.0, 4000.0, 1981.0),
    ("dedicatedAbove", "DedicatedAbove", 100.0, 6000.0, 1829.0),
];
const KINDS: [&str; 2] = ["cable", "conduit"];

fn fail<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}
/// `num(v, d)`: `Number(v)` when finite, else d
fn numd(v: f64, d: f64) -> f64 {
    if v.is_finite() { v } else { d }
}
/// `MATERIALS[key]` is truthy: `cu`, `al` and every name an object inherits
fn mat_ok(key: &str) -> bool {
    matches!(
        key,
        "cu" | "al"
            | "constructor"
            | "__proto__"
            | "toString"
            | "valueOf"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
    )
}
fn mat_ifc(key: &str) -> String {
    match key {
        "cu" => "COPPER".into(),
        "al" => "ALUMINIUM".into(),
        _ => "undefined".into(),
    }
}
fn round(v: f64, d: i32) -> f64 {
    // elec-circuits.js' own `round(v, d = 6)`: Math.round(v * k) / k, a negative zero kept as JS keeps it
    let k = 10f64.powi(d);
    crate::js::round(v * k) / k
}
fn js_trim(s: &str) -> String {
    crate::js::trim(s).to_string()
}
fn ps_str(ps: &HashMap<String, P>, k: &str) -> String {
    ps.get(k).map_or_else(|| "undefined".to_string(), P::string)
}
fn ps_or_empty(ps: &HashMap<String, P>, k: &str) -> String {
    match ps.get(k) {
        Some(p) if p.truthy() => p.string(),
        _ => String::new(),
    }
}
fn ps_num(ps: &HashMap<String, P>, k: &str) -> f64 {
    ps.get(k).map_or(f64::NAN, P::number)
}

// ------------------------------------------------------------------------------------------------------------ settings
/// What the project's electrical settings say.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub spaces: [f64; 4],
    pub panel_spaces: bool,
    pub max_drop_pct: f64,
    pub temp_c: f64,
    pub load_factor: f64,
    pub pf: f64,
    pub factor: f64,
    pub x_mohm_per_m: f64,
    pub sizes: String,
    pub ampacity_name: String,
    pub ampacity_text: String,
}
impl Settings {
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        for (i, f) in SPACE_FIGURES.iter().enumerate() {
            o.insert(f.0.into(), jsv::jnum(self.spaces[i]));
        }
        for (k, v) in [
            ("maxDropPct", self.max_drop_pct),
            ("tempC", self.temp_c),
            ("loadFactor", self.load_factor),
            ("pf", self.pf),
            ("factor", self.factor),
            ("xMohmPerM", self.x_mohm_per_m),
        ] {
            o.insert(k.into(), jsv::jnum(v));
        }
        o.insert("panelSpaces".into(), J::Bool(self.panel_spaces));
        o.insert("sizes".into(), J::String(self.sizes.clone()));
        o.insert("ampacityName".into(), J::String(self.ampacity_name.clone()));
        o.insert("ampacityText".into(), J::String(self.ampacity_text.clone()));
        J::Object(o)
    }
}
fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `readElecSettings`, from the settings set's rows (none = no set) and the file's unit
pub fn elec_settings_of(ps: Option<&HashMap<String, P>>, unit_mm: f64) -> Settings {
    let empty = HashMap::new();
    let ps = ps.unwrap_or(&empty);
    let pos = |k: &str, d: f64| {
        let v = numd(ps_num(ps, k), 0.0);
        if v > 0.0 { numd(ps_num(ps, k), 0.0) } else { d }
    };
    let mut spaces = [0.0; 4];
    for (i, (_, name, lo, hi, def)) in SPACE_FIGURES.iter().enumerate() {
        let v = crate::js::round(ps_num(ps, name) * unit_mm * 1e6) / 1e6;
        spaces[i] = if v >= lo - 1e-6 && v <= hi + 1e-6 { v } else { *def };
    }
    let panel = ps.get("PanelSpaces");
    let off = matches!(panel, Some(P::Bool(false)))
        || ps_str(ps, "PanelSpaces").to_lowercase() == "false"
        || matches!(panel, Some(P::Str(s)) if s.lossy() == "F");
    let temp = match ps.get("ConductorTempC") {
        Some(p) if !matches!(p, P::Null | P::Undef) && p.number().is_finite() => p.number(),
        _ => 75.0,
    };
    Settings {
        spaces,
        panel_spaces: !off,
        max_drop_pct: pos("MaxDropPct", 3.0),
        temp_c: temp,
        load_factor: crate::js::min(1.0, pos("LoadFactor", 1.0)),
        pf: crate::js::min(1.0, pos("PowerFactor", 1.0)),
        factor: pos("ResistanceFactor", 1.0),
        x_mohm_per_m: crate::js::max(0.0, numd(ps_num(ps, "ReactanceMohmPerM"), 0.0)),
        sizes: if matches!(ps.get("Sizes"), Some(P::Str(s)) if s.lossy() == "awg") { "awg".into() } else { "metric".into() },
        ampacity_name: js_trim(&ps_or_empty(ps, "AmpacityName")),
        ampacity_text: ps_or_empty(ps, "Ampacity"),
    }
}
pub fn read_elec_settings(w: &mut W<'_>) -> R<Settings> {
    let ps = match project(w) {
        Some(pj) => w.read_pset(pj, SETTINGS_PSET)?,
        None => None,
    };
    Ok(elec_settings_of(ps.as_ref(), w.unit_mm))
}

// ------------------------------------------------------------------------------------------------------------ cable makeups
/// One conductor: a size label as typed and the metal.
#[derive(Clone, Debug, PartialEq)]
pub struct Cond {
    pub size: String,
    pub material: String,
}
impl Cond {
    pub fn to_json(&self) -> J {
        json!({ "size": self.size, "material": self.material })
    }
}
fn cond_json(c: &Option<Cond>) -> J {
    c.as_ref().map_or(J::Null, Cond::to_json)
}
/// A makeup checked and tidied.
#[derive(Clone, Debug, PartialEq)]
pub struct Makeup {
    pub name: String,
    pub kind: String,
    pub sets: f64,
    pub count: f64,
    pub size: String,
    pub material: String,
    pub neutral: Option<Cond>,
    pub earth: Option<Cond>,
}
impl Makeup {
    pub fn to_json(&self) -> J {
        json!({ "name": self.name, "kind": self.kind, "sets": self.sets, "phase": { "count": self.count, "size": self.size, "material": self.material },
                "neutral": cond_json(&self.neutral), "earth": cond_json(&self.earth) })
    }
}
/// `cleanCond(c)`: `Ok(None)` for none
pub fn clean_cond(c: Option<&J>) -> R<Option<Cond>> {
    let Some(c) = c else { return Ok(None) };
    if !truthy(Some(c)) || c.as_str() == Some("none") {
        return Ok(None);
    }
    let is_object = matches!(c, J::Object(_) | J::Array(_));
    if is_object && js_trim(&sval(get(c, "size"))).is_empty() {
        return Ok(None);
    }
    let size = js_trim(&sstr(get(c, "size")));
    let label = ew::size_label(&size);
    if label.is_empty() {
        return fail("elc.err.size");
    }
    let mat = match get(c, "material") {
        None => "cu".to_string(),
        Some(J::String(s)) if s.is_empty() => "cu".to_string(),
        Some(m) => sstr(Some(m)),
    };
    if !mat_ok(&mat) {
        return fail("elc.err.material");
    }
    Ok(Some(Cond { size: label, material: mat }))
}
fn is_int(v: f64) -> bool {
    v.is_finite() && v.fract() == 0.0
}
/// `cleanMakeup(m)`
pub fn clean_makeup(m: &J) -> R<Makeup> {
    let name = crate::js::slice16(&js_trim(&sval(get(m, "name"))), 80);
    if name.is_empty() {
        return fail("elc.err.mk.name");
    }
    let kind = match get(m, "kind") {
        None => "cable".to_string(),
        Some(J::String(s)) => s.clone(),
        Some(_) => String::new(),
    };
    if !KINDS.contains(&kind.as_str()) {
        return fail("elc.err.mk.kind");
    }
    let sets = match get(m, "sets") {
        None => 1.0,
        Some(x) => num(Some(x)),
    };
    if !is_int(sets) || sets < 1.0 || sets > 20.0 {
        return fail("elc.err.mk.sets");
    }
    let phase = get(m, "phase");
    let count = num(jsv::get_o(phase, "count"));
    if !is_int(count) || count < 1.0 || count > 3.0 {
        return fail("elc.err.mk.count");
    }
    let Some(ph) = clean_cond(phase)? else { return fail("elc.err.mk.phase") };
    let neutral = clean_cond(get(m, "neutral"))?;
    let earth = clean_cond(get(m, "earth"))?;
    Ok(Makeup { name, kind, sets, count, size: ph.size, material: ph.material, neutral, earth })
}
/// `readMakeups(w)`: the project's makeups, in the order kept; a damaged entry is skipped
pub fn read_makeups(w: &mut W<'_>) -> R<Vec<Makeup>> {
    let ps = match project(w) {
        Some(pj) => w.read_pset(pj, MAKEUP_PSET)?,
        None => None,
    };
    let Some(ps) = ps else { return Ok(Vec::new()) };
    let text = ps_or_empty(&ps, "Makeups");
    if js_trim(&text).is_empty() {
        return Ok(Vec::new());
    }
    let Ok(raw) = serde_json::from_str::<J>(&text) else { return Ok(Vec::new()) };
    let mut out: Vec<Makeup> = Vec::new();
    for m in raw.as_array().cloned().unwrap_or_default() {
        if let Ok(c) = clean_makeup(&m)
            && !out.iter().any(|x| x.name == c.name)
        {
            out.push(c);
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------------------ circuits
/// One circuit as `readCircuits` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub number: String,
    pub panel: String,
    pub poles: f64,
    pub phases: f64,
    pub phase: String,
    pub detail: bool,
    pub makeup: String,
    pub sets: f64,
    pub kind: String,
    pub phase_count: f64,
    pub neutral: Option<Cond>,
    pub earth: Option<Cond>,
    pub standby: bool,
    pub standby_set: bool,
    pub standby_kind: String,
    pub standby_kind_set: bool,
    pub volts: f64,
    pub breaker_a: f64,
    pub material: String,
    pub size: String,
    pub length_m: f64,
    pub breaker: String,
    pub cable: String,
    pub devices: Vec<String>,
}
impl Circuit {
    pub fn to_json(&self) -> J {
        json!({ "id": self.id, "guid": self.guid, "name": self.name, "number": self.number, "panel": self.panel, "poles": self.poles, "phases": self.phases,
            "phase": self.phase, "detail": self.detail, "makeup": self.makeup, "sets": self.sets, "kind": self.kind, "phaseCount": self.phase_count,
            "neutral": cond_json(&self.neutral), "earth": cond_json(&self.earth), "standby": self.standby, "standbySet": self.standby_set, "standbyKind": self.standby_kind,
            "volts": jsv::jnum(self.volts), "breakerA": jsv::jnum(self.breaker_a), "material": self.material, "size": self.size, "lengthM": self.length_m,
            "breaker": self.breaker, "cable": self.cable, "devices": self.devices })
    }
}
/// `circuitMakeup(c)` as a makeup-shaped record
pub fn circuit_makeup(c: &Circuit) -> Makeup {
    Makeup {
        name: c.makeup.clone(),
        kind: c.kind.clone(),
        sets: c.sets,
        count: c.phase_count,
        size: c.size.clone(),
        material: c.material.clone(),
        neutral: c.neutral.clone(),
        earth: c.earth.clone(),
    }
}
/// `coreCount(m)`: conductors in all, per set times sets
pub fn core_count(m: &Makeup) -> f64 {
    (m.count + f64::from(u8::from(m.neutral.is_some())) + f64::from(u8::from(m.earth.is_some()))) * m.sets
}
/// `makeupShort(m, t)`: "3 × 4 mm² + N + PE Cu", "2 sets 3 × 4/0 AWG + N + G Al"; `t(key, n)` is the catalog
pub fn makeup_short(m: &Makeup, t: &dyn Fn(&str, f64) -> String) -> String {
    let metric = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.');
    let sz = |s: &str| {
        if metric(s) {
            format!("{s} mm²")
        } else if s.to_lowercase().contains("awg") || s.to_lowercase().contains("kcmil") {
            s.to_string()
        } else {
            format!("{s} AWG")
        }
    };
    let awg = !metric(&m.size);
    let mat = |x: &str| if x == "al" { "Al" } else { "Cu" };
    let same = [&m.neutral, &m.earth].iter().all(|x| x.as_ref().is_none_or(|c| c.material == m.material));
    let one = |label: &str, c: &Option<Cond>| match c {
        Some(c) => {
            format!(
                " + {label}{}{}",
                if c.size != m.size { format!(" {}", sz(&c.size)) } else { String::new() },
                if same { String::new() } else { format!(" {}", mat(&c.material)) }
            )
        }
        None => String::new(),
    };
    let mut out = String::new();
    if m.sets > 1.0 {
        out.push_str(&t("elc.mk.short.sets", m.sets));
        out.push(' ');
    }
    out.push_str(&crate::js::num_str(m.count));
    out.push_str(" × ");
    out.push_str(&sz(&m.size));
    if !same {
        out.push(' ');
        out.push_str(mat(&m.material));
    }
    out.push_str(&one("N", &m.neutral));
    out.push_str(&one(if awg { "G" } else { "PE" }, &m.earth));
    if same {
        out.push(' ');
        out.push_str(mat(&m.material));
    }
    out
}
fn members(w: &W<'_>) -> R<HashMap<u64, Vec<Id>>> {
    let mut m: HashMap<u64, Vec<Id>> = HashMap::new();
    for rid in w.ids("IFCRELASSIGNSTOGROUP") {
        let r = w.must(rid)?;
        let Some(g) = r.a("RelatingGroup").href() else { continue };
        m.entry(id_key(g)).or_default().extend(r.a("RelatedObjects").hrefs());
    }
    Ok(m)
}
fn circuit_class(w: &W<'_>) -> &'static str {
    if w.v4 { "IFCDISTRIBUTIONCIRCUIT" } else { "IFCELECTRICALCIRCUIT" }
}
/// `readCircuits(w, devs)`
pub fn read_circuits(w: &mut W<'_>, devs: Option<&[DeviceRead]>) -> R<Vec<Circuit>> {
    let mem = members(w)?;
    let owned;
    let devs: &[DeviceRead] = match devs {
        Some(d) => d,
        None => {
            owned = read_devices_ifc(w)?;
            &owned
        }
    };
    let by_id: HashMap<u64, &DeviceRead> = devs.iter().map(|d| (id_key(d.id), d)).collect();
    let mut out: Vec<Circuit> = Vec::new();
    for id in w.ids(circuit_class(w)) {
        let Some(ps) = w.read_pset(id, CIRCUIT_PSET)? else { continue };
        let Some(l) = w.line(id)? else { continue };
        let n = |k: &str| numd(ps_num(&ps, k), 0.0);
        let poles = if [1.0, 2.0, 3.0].contains(&n("Poles")) { n("Poles") } else { 1.0 };
        let detail = !matches!(ps.get("Sets"), None | Some(P::Null) | Some(P::Undef));
        let material = match ps.get("Material") {
            Some(p) if mat_ok(&p.string()) => p.string(),
            _ => "cu".to_string(),
        };
        let cond = |k: &str| -> Option<Cond> {
            let raw = ps.get(&format!("{k}Size"));
            let txt = raw.filter(|p| p.truthy()).map(P::string).unwrap_or_default();
            if detail && !js_trim(&txt).is_empty() {
                let lab = ew::size_label(&raw.map(P::string).unwrap_or_default());
                if !lab.is_empty() {
                    let m = ps.get(&format!("{k}Material")).map(P::string);
                    return Some(Cond { size: lab, material: m.filter(|x| mat_ok(x)).unwrap_or_else(|| material.clone()) });
                }
            }
            None
        };
        let standby_txt = ps_str(&ps, "Standby");
        let standby = matches!(ps.get("Standby"), Some(P::Bool(true)))
            || matches!(standby_txt.to_lowercase().as_str(), "t" | ".t." | ".t" | "t." | "true");
        let mut devices: Vec<&DeviceRead> =
            mem.get(&id_key(id)).map(|v| v.iter().filter_map(|x| by_id.get(&id_key(*x)).copied()).collect()).unwrap_or_default();
        devices.sort_by(|a, b| cmp_tag(&a.tag, &b.tag));
        out.push(Circuit {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            name: l.a("Name").text_or_empty(),
            number: match ps.get("Number") {
                None | Some(P::Null) | Some(P::Undef) => String::new(),
                Some(p) => p.string(),
            },
            panel: ps_or_empty(&ps, "Panel"),
            poles,
            phases: if poles == 3.0 { 3.0 } else { 1.0 },
            phase: ps_or_empty(&ps, "Phase"),
            detail,
            makeup: if detail { js_trim(&ps_or_empty(&ps, "Makeup")) } else { String::new() },
            sets: if detail && n("Sets") >= 1.0 { crate::js::round(n("Sets")) } else { 1.0 },
            kind: match ps.get("Kind") {
                Some(P::Str(s)) if KINDS.contains(&&*s.lossy()) => s.lossy().into_owned(),
                _ => "cable".into(),
            },
            phase_count: if detail && [1.0, 2.0, 3.0].contains(&n("PhaseCount")) { n("PhaseCount") } else { poles },
            neutral: cond("Neutral"),
            earth: cond("Earth"),
            standby,
            standby_set: !matches!(ps.get("Standby"), None | Some(P::Null) | Some(P::Undef)),
            standby_kind: js_trim(&ps_or_empty(&ps, "StandbyKind")),
            standby_kind_set: false,
            volts: n("Volts"),
            breaker_a: n("BreakerA"),
            material,
            size: ps_or_empty(&ps, "Size"),
            length_m: crate::js::max(0.0, n("LengthM")),
            breaker: ps_or_empty(&ps, "Breaker"),
            cable: ps_or_empty(&ps, "Cable"),
            devices: devices.iter().map(|d| d.guid.clone()).collect(),
        });
    }
    out.sort_by(|a, b| crate::js::locale_cmp_plain(&a.panel, &b.panel).then_with(|| cmp_tag(&a.number, &b.number)));
    Ok(out)
}

// ------------------------------------------------------------------------------------------------------------ the cable's route
/// Where a circuit's cable goes: its length (m), whether it was typed, and the loads along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub length_m: f64,
    pub typed: bool,
    /// (guid of the device, metres from the breaker, amps)
    pub taps: Vec<(String, f64, f64)>,
}
/// a device's point in the building's own millimetres, from its level's world matrix
fn device_point(world: &[f64; 16], d: &DeviceRead) -> [f64; 3] {
    let m = world;
    let p = [d.at[0], d.at[1], if d.height != 0.0 && !d.height.is_nan() { d.height } else { 0.0 }];
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}
/// cables run square to the building: |dx| + |dy| + |dz|, mm
pub fn run_len(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}
/// `cableRoute(w, c, devs, opts)`; `world(storey)` gives a level's matrix, `amps(d)` a device's current
pub fn cable_route(
    c: &Circuit,
    devs: &[DeviceRead],
    world: &mut dyn FnMut(Option<Id>) -> R<[f64; 16]>,
    amps: &dyn Fn(&DeviceRead) -> f64,
) -> R<Route> {
    let by_guid: HashMap<&str, &DeviceRead> = devs.iter().map(|d| (d.guid.as_str(), d)).collect();
    let mine: Vec<&DeviceRead> = c.devices.iter().filter_map(|g| by_guid.get(g.as_str()).copied()).collect();
    let panel = by_guid.get(c.panel.as_str()).copied();
    if c.length_m > 0.0 {
        return Ok(Route {
            length_m: c.length_m,
            typed: true,
            taps: vec![(String::new(), c.length_m, mine.iter().fold(0.0, |s, d| s + amps(d)))],
        });
    }
    let Some(panel) = panel.filter(|_| !mine.is_empty()) else { return Ok(Route { length_m: 0.0, typed: false, taps: Vec::new() }) };
    let mut cache: HashMap<Option<u64>, [f64; 16]> = HashMap::new();
    let mut point = |d: &DeviceRead, world: &mut dyn FnMut(Option<Id>) -> R<[f64; 16]>| -> R<[f64; 3]> {
        let key = d.storey.map(id_key);
        if !cache.contains_key(&key) {
            cache.insert(key, world(d.storey)?);
        }
        Ok(device_point(&cache[&key], d))
    };
    let mut at = point(panel, world)?;
    let mut run = 0.0;
    let mut left: Vec<(&DeviceRead, [f64; 3])> = Vec::new();
    for d in &mine {
        left.push((*d, point(d, world)?));
    }
    let mut taps = Vec::new();
    while !left.is_empty() {
        let (mut bi, mut bd) = (0, f64::INFINITY);
        for (i, x) in left.iter().enumerate() {
            let l = run_len(at, x.1);
            if l < bd {
                bd = l;
                bi = i;
            }
        }
        let x = left.remove(bi);
        run += bd;
        at = x.1;
        taps.push((x.0.guid.clone(), run / 1000.0, amps(x.0)));
    }
    Ok(Route { length_m: run / 1000.0, typed: false, taps })
}

// ------------------------------------------------------------------------------------------------------------ writing
fn has(o: &J, k: &str) -> bool {
    get(o, k).is_some()
}
fn in_range(v: Option<&J>, lo: f64, hi: f64) -> bool {
    let x = num(v);
    x >= lo && x <= hi
}
/// `cleanSpec(s)`: what the person typed, checked; only the fields that were given
pub fn clean_spec(s: &J) -> R<Map<String, J>> {
    let mut out = Map::new();
    let put = |out: &mut Map<String, J>, k: &str, v: J| {
        out.insert(k.to_string(), v);
    };
    if has(s, "name") {
        put(&mut out, "name", J::String(crate::js::slice16(&js_trim(&sstr(get(s, "name"))), 80)));
    }
    if has(s, "number") {
        put(&mut out, "number", J::String(crate::js::slice16(&js_trim(&sstr(get(s, "number"))), 20)));
    }
    if has(s, "poles") {
        let p = num(get(s, "poles"));
        if ![1.0, 2.0, 3.0].contains(&p) {
            return fail("elc.err.poles");
        }
        put(&mut out, "poles", jsv::jnum(p));
    }
    if has(s, "phase") {
        let up = sstr(get(s, "phase")).to_uppercase();
        let mut set: Vec<char> = up.chars().filter(|c| matches!(c, 'A' | 'B' | 'C')).collect();
        set.sort_unstable();
        set.dedup();
        put(&mut out, "phase", J::String(set.into_iter().collect()));
    }
    if has(s, "volts") {
        if !in_range(get(s, "volts"), 0.0, 100000.0) {
            return fail("elc.err.volts");
        }
        put(&mut out, "volts", jsv::jnum(num(get(s, "volts"))));
    }
    if has(s, "breakerA") {
        if !in_range(get(s, "breakerA"), 0.0, 10000.0) {
            return fail("elc.err.breaker");
        }
        put(&mut out, "breakerA", jsv::jnum(num(get(s, "breakerA"))));
    }
    if has(s, "material") {
        let m = sstr(get(s, "material"));
        if !mat_ok(&m) {
            return fail("elc.err.material");
        }
        put(&mut out, "material", J::String(m));
    }
    if has(s, "size") {
        let z = js_trim(&sstr(get(s, "size")));
        if !z.is_empty() && ew::size_label(&z).is_empty() {
            return fail("elc.err.size");
        }
        put(&mut out, "size", J::String(if z.is_empty() { String::new() } else { ew::size_label(&z) }));
    }
    if has(s, "lengthM") {
        if !in_range(get(s, "lengthM"), 0.0, 100000.0) {
            return fail("elc.err.length");
        }
        put(&mut out, "lengthM", jsv::jnum(num(get(s, "lengthM"))));
    }
    if has(s, "standby") {
        put(&mut out, "standby", J::Bool(truthy(get(s, "standby"))));
    }
    if has(s, "standbyKind") {
        put(&mut out, "standbyKind", J::String(crate::js::slice16(&js_trim(&sstr(get(s, "standbyKind"))), 60)));
    }
    if has(s, "makeup") {
        put(&mut out, "makeup", J::String(js_trim(&sstr(get(s, "makeup")))));
    }
    if has(s, "sets") {
        let n = num(get(s, "sets"));
        if !is_int(n) || n < 1.0 || n > 20.0 {
            return fail("elc.err.mk.sets");
        }
        put(&mut out, "sets", jsv::jnum(n));
    }
    if has(s, "kind") {
        match get(s, "kind") {
            Some(J::String(k)) if KINDS.contains(&k.as_str()) => put(&mut out, "kind", J::String(k.clone())),
            _ => return fail("elc.err.mk.kind"),
        }
    }
    if has(s, "phaseCount") {
        let n = num(get(s, "phaseCount"));
        if ![1.0, 2.0, 3.0].contains(&n) {
            return fail("elc.err.mk.count");
        }
        put(&mut out, "phaseCount", jsv::jnum(n));
    }
    for k in ["neutral", "earth"] {
        let ks = format!("{k}Size");
        let km = format!("{k}Material");
        if has(s, &ks) {
            let z = js_trim(&sstr(get(s, &ks)));
            if !z.is_empty() && ew::size_label(&z).is_empty() {
                return fail("elc.err.size");
            }
            put(&mut out, &ks, J::String(if z.is_empty() { String::new() } else { ew::size_label(&z) }));
        }
        if has(s, &km) {
            let m = sstr(get(s, &km));
            if !mat_ok(&m) {
                return fail("elc.err.material");
            }
            put(&mut out, &km, J::String(m));
        }
    }
    Ok(out)
}
fn sget<'a>(s: &'a Map<String, J>, k: &str) -> Option<&'a J> {
    s.get(k)
}
fn sstring(s: &Map<String, J>, k: &str) -> Option<String> {
    s.get(k).and_then(|v| v.as_str()).map(str::to_string)
}
fn snum(s: &Map<String, J>, k: &str) -> Option<f64> {
    s.get(k).and_then(J::as_f64)
}
const MK_OWN: [&str; 7] = ["sets", "kind", "phaseCount", "neutralSize", "neutralMaterial", "earthSize", "earthMaterial"];
/// `withMakeup(w, c, s)`: the circuit as it is after the change; `makeups` = readMakeups(w)
pub fn with_makeup(makeups: &[Makeup], c: &Circuit, s: &Map<String, J>) -> R<Circuit> {
    let mut nx = c.clone();
    if let Some(v) = sstring(s, "name") {
        nx.name = v;
    }
    if let Some(v) = sstring(s, "number") {
        nx.number = v;
    }
    if let Some(v) = snum(s, "poles") {
        nx.poles = v;
    }
    if let Some(v) = sstring(s, "phase") {
        nx.phase = v;
    }
    if let Some(v) = snum(s, "volts") {
        nx.volts = v;
    }
    if let Some(v) = snum(s, "breakerA") {
        nx.breaker_a = v;
    }
    if let Some(v) = sstring(s, "material") {
        nx.material = v;
    }
    if let Some(v) = sstring(s, "size") {
        nx.size = v;
    }
    if let Some(v) = snum(s, "lengthM") {
        nx.length_m = v;
    }
    if let Some(v) = sget(s, "standby") {
        nx.standby = v.as_bool().unwrap_or(false);
    }
    if let Some(v) = sstring(s, "standbyKind") {
        nx.standby_kind = v;
    }
    if let Some(v) = sstring(s, "makeup") {
        nx.makeup = v;
    }
    if let Some(v) = snum(s, "sets") {
        nx.sets = v;
    }
    if let Some(v) = sstring(s, "kind") {
        nx.kind = v;
    }
    if let Some(v) = snum(s, "phaseCount") {
        nx.phase_count = v;
    }
    for k in ["neutral", "earth"] {
        let ks = format!("{k}Size");
        let km = format!("{k}Material");
        if sget(s, &ks).is_none() && sget(s, &km).is_none() {
            continue;
        }
        let cur = if k == "neutral" { &c.neutral } else { &c.earth };
        let size = match sstring(s, &ks) {
            Some(v) => v,
            None => cur.as_ref().map(|x| x.size.clone()).unwrap_or_default(),
        };
        let cond = if size.is_empty() {
            None
        } else {
            let material = sstring(s, &km)
                .filter(|m| !m.is_empty())
                .or_else(|| cur.as_ref().map(|x| x.material.clone()))
                .unwrap_or_else(|| nx.material.clone());
            Some(Cond { size, material })
        };
        if k == "neutral" {
            nx.neutral = cond;
        } else {
            nx.earth = cond;
        }
    }
    let smk = sstring(s, "makeup");
    if let Some(name) = smk.as_deref().filter(|m| !m.is_empty()) {
        let Some(m) = makeups.iter().find(|x| x.name == name) else { return fail("elc.err.mk.gone") };
        nx.detail = true;
        nx.makeup = m.name.clone();
        nx.kind = m.kind.clone();
        nx.sets = m.sets;
        nx.phase_count = m.count;
        nx.size = m.size.clone();
        nx.material = m.material.clone();
        nx.neutral = m.neutral.clone();
        nx.earth = m.earth.clone();
    } else if smk.as_deref() == Some("") || MK_OWN.iter().any(|k| sget(s, k).is_some()) {
        nx.makeup = String::new();
        nx.detail = true;
    } else if sget(s, "size").is_some() || sget(s, "material").is_some() {
        nx.makeup = String::new();
    }
    if nx.detail {
        let given = smk.as_deref().is_some_and(|m| !m.is_empty()) || sget(s, "phaseCount").is_some();
        if !given && sget(s, "poles").is_some() && nx.phase_count < nx.poles && c.makeup.is_empty() {
            nx.phase_count = nx.poles;
        }
        if nx.phase_count < nx.poles {
            return fail("elc.err.mk.phases");
        }
    }
    Ok(nx)
}
fn ps_s(s: &str) -> P {
    P::s(s)
}
/// `psetRows(c)`: the rows of the circuit's own set
pub fn pset_rows(c: &Circuit) -> Vec<Row> {
    let mut r: Vec<Row> = vec![
        row("Panel", "IFCIDENTIFIER", ps_s(&c.panel)),
        row("Number", "IFCLABEL", ps_s(&c.number)),
        row("Poles", "IFCINTEGER", P::Num(c.poles)),
        row("Phase", "IFCLABEL", ps_s(&c.phase)),
        row("Volts", "IFCREAL", P::Num(round(c.volts, 3))),
        row("BreakerA", "IFCREAL", P::Num(round(c.breaker_a, 3))),
        row("Material", "IFCLABEL", ps_s(&c.material)),
        row("Size", "IFCLABEL", ps_s(&c.size)),
        row("LengthM", "IFCREAL", P::Num(round(c.length_m, 3))),
        row("Breaker", "IFCIDENTIFIER", ps_s(&c.breaker)),
        row("Cable", "IFCIDENTIFIER", ps_s(&c.cable)),
    ];
    if c.standby || c.standby_set {
        r.push(row("Standby", "IFCBOOLEAN", P::Bool(c.standby)));
    }
    if !c.standby_kind.is_empty() || c.standby_kind_set {
        r.push(row("StandbyKind", "IFCLABEL", ps_s(&c.standby_kind)));
    }
    if c.detail {
        r.push(row("Makeup", "IFCLABEL", ps_s(&c.makeup)));
        r.push(row("Sets", "IFCINTEGER", P::Num(c.sets)));
        r.push(row("Kind", "IFCLABEL", ps_s(&c.kind)));
        r.push(row("PhaseCount", "IFCINTEGER", P::Num(c.phase_count)));
        r.push(row("NeutralSize", "IFCLABEL", ps_s(c.neutral.as_ref().map_or("", |x| &x.size))));
        r.push(row("NeutralMaterial", "IFCLABEL", ps_s(c.neutral.as_ref().map_or("", |x| &x.material))));
        r.push(row("EarthSize", "IFCLABEL", ps_s(c.earth.as_ref().map_or("", |x| &x.size))));
        r.push(row("EarthMaterial", "IFCLABEL", ps_s(c.earth.as_ref().map_or("", |x| &x.material))));
    }
    r
}
/// `longName(panel, number)`
pub fn long_name(panel: Option<&DeviceRead>, number: &str) -> String {
    match panel {
        Some(p) if !p.tag.is_empty() => format!("{}-{number}", p.tag),
        _ => number.to_string(),
    }
}
/// `defaultVolts(c, devs, units)`
pub fn default_volts(c: &Circuit, devs: &[DeviceRead], metric: bool) -> f64 {
    let mut v: f64 = 0.0;
    for g in &c.devices {
        if let Some(d) = devs.iter().find(|d| &d.guid == g) {
            v = v.max(volts_of(&d.kind, metric));
        }
    }
    if c.poles == 3.0 {
        v = v.max(volts_of("socket.3ph", metric));
    } else if c.poles == 2.0 {
        v = v.max(volts_of("cooker", metric));
    }
    if v != 0.0 { v } else { volts_of("socket", metric) }
}
fn part_by_guid(w: &mut W<'_>, guid: &str, breaker: bool) -> R<Option<Id>> {
    if guid.is_empty() {
        return Ok(None);
    }
    let classes: [&str; 2] = if breaker { ["IFCPROTECTIVEDEVICE", "IFCFLOWCONTROLLER"] } else { ["IFCCABLESEGMENT", "IFCFLOWSEGMENT"] };
    for cls in classes {
        for id in w.ids(cls) {
            if w.guid_of(id)?.as_deref() == Some(guid) {
                return Ok(Some(id));
            }
        }
    }
    Ok(None)
}
fn aggregate(w: &mut W<'_>, parent: Id, kids: &[Id]) -> R<Id> {
    for rid in w.ids("IFCRELAGGREGATES") {
        let r = w.must(rid)?;
        if r.a("RelatingObject").href() == Some(parent) {
            let mut l = w.touch(rid)?;
            let mut v = match l.a("RelatedObjects") {
                JV::L(v) => v.clone(),
                _ => Vec::new(),
            };
            v.extend(kids.iter().map(|k| JV::H(*k)));
            l.set("RelatedObjects", JV::L(v));
            w.write(&mut l)?;
            return Ok(rid);
        }
    }
    let (g, oh) = (w.guid(), w.owner_history());
    w.make("IFCRELAGGREGATES", vec![g, oh, JV::Null, JV::Null, JV::H(parent), JV::L(kids.iter().map(|k| JV::H(*k)).collect())])
}
/// into a group: IFC4 lets a group have several assignments (each its own line); IFC2X3 one, extended
fn assign(w: &mut W<'_>, group: Id, kids: &[Id]) -> R<()> {
    if kids.is_empty() {
        return Ok(());
    }
    if !w.v4 {
        for rid in w.ids("IFCRELASSIGNSTOGROUP") {
            let r = w.must(rid)?;
            if r.a("RelatingGroup").href() == Some(group) {
                let mut l = w.touch(rid)?;
                let mut v = match l.a("RelatedObjects") {
                    JV::L(v) => v.clone(),
                    _ => Vec::new(),
                };
                v.extend(kids.iter().map(|k| JV::H(*k)));
                l.set("RelatedObjects", JV::L(v));
                w.write(&mut l)?;
                return Ok(());
            }
        }
    }
    let (g, oh) = (w.guid(), w.owner_history());
    w.make(
        "IFCRELASSIGNSTOGROUP",
        vec![g, oh, JV::Null, JV::Null, JV::L(kids.iter().map(|k| JV::H(*k)).collect()), JV::Null, JV::H(group)],
    )?;
    Ok(())
}
/// take these ids out of every circuit of ours they are in (the assignment goes when nothing is left in it)
fn unassign(w: &mut W<'_>, kids: &[Id], circuits: &[Circuit]) -> R<()> {
    let gone: HashSet<u64> = kids.iter().map(|k| id_key(*k)).collect();
    let ours: HashSet<u64> = circuits.iter().map(|c| id_key(c.id)).collect();
    for rid in w.ids("IFCRELASSIGNSTOGROUP") {
        let r = w.must(rid)?;
        let Some(g) = r.a("RelatingGroup").href() else { continue };
        let objs = r.a("RelatedObjects").hrefs();
        if !ours.contains(&id_key(g)) || !objs.iter().any(|h| gone.contains(&id_key(*h))) {
            continue;
        }
        let keep: Vec<JV> = objs.iter().filter(|h| !gone.contains(&id_key(**h))).map(|h| JV::H(*h)).collect();
        let mut l = w.touch(rid)?;
        if !keep.is_empty() {
            l.set("RelatedObjects", JV::L(keep));
            w.write(&mut l)?;
        } else {
            w.api.delete(rid);
        }
    }
    Ok(())
}
fn panel_system(w: &mut W<'_>, panel: &DeviceRead) -> R<Id> {
    let cls = if w.v4 { "IFCDISTRIBUTIONSYSTEM" } else { "IFCSYSTEM" };
    for x in w.ids(cls) {
        if w.read_pset(x, PANEL_SYS_PSET)?.is_some_and(|ps| ps.get("Panel").is_some_and(|p| p.string() == panel.guid)) {
            return Ok(x);
        }
    }
    let name = w.l(&crate::draw::tr::t("elc.ifc.panelsystem", &[("tag", &panel.tag)]));
    let (g, oh) = (w.guid(), w.owner_history());
    let id = if w.v4 {
        w.make(cls, vec![g, oh, name, JV::Null, JV::Null, JV::Null, JV::e("ELECTRICAL")])?
    } else {
        w.make(cls, vec![g, oh, name, JV::Null, w.l("ELECTRICAL")])?
    };
    w.upsert_pset(id, PANEL_SYS_PSET, &[row("Panel", "IFCIDENTIFIER", ps_s(&panel.guid))])?;
    if let Some(&b) = w.ids("IFCBUILDING").first() {
        let (g, oh) = (w.guid(), w.owner_history());
        w.make("IFCRELSERVICESBUILDINGS", vec![g, oh, JV::Null, JV::Null, JV::H(id), JV::L(vec![JV::H(b)])])?;
    }
    assign(w, id, &[panel.id])?;
    Ok(id)
}
fn port(w: &mut W<'_>, owner: Id, name: &str, flow: &str) -> R<Id> {
    let (g, oh) = (w.guid(), w.owner_history());
    let nm = w.l(name);
    let pid = if w.v4 {
        w.make(
            "IFCDISTRIBUTIONPORT",
            vec![g, oh, nm, JV::Null, JV::Null, JV::Null, JV::Null, JV::e(flow), JV::e("CABLE"), JV::e("ELECTRICAL")],
        )?
    } else {
        w.make("IFCDISTRIBUTIONPORT", vec![g, oh, nm, JV::Null, JV::Null, JV::Null, JV::Null, JV::e(flow)])?
    };
    let (g, oh) = (w.guid(), w.owner_history());
    if w.v4 {
        w.make("IFCRELNESTS", vec![g, oh, JV::Null, JV::Null, JV::H(owner), JV::L(vec![JV::H(pid)])])?;
    } else {
        w.make("IFCRELCONNECTSPORTTOELEMENT", vec![g, oh, JV::Null, JV::Null, JV::H(pid), JV::H(owner)])?;
    }
    Ok(pid)
}
fn world_of<'a, 'b>(w: &'a mut W<'b>) -> impl FnMut(Option<Id>) -> R<[f64; 16]> + 'a {
    move |st| match st {
        Some(s) => w.storey_world(s),
        None => Ok([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
    }
}
/// `writeParts(w, c, devs, units)`: what a circuit's breaker and cable say, written again from the circuit as it is now
fn write_parts(w: &mut W<'_>, c: &Circuit, devs: &[DeviceRead], metric: bool) -> R<()> {
    let volts = if c.volts != 0.0 && !c.volts.is_nan() { c.volts } else { default_volts(c, devs, metric) };
    let b = part_by_guid(w, &c.breaker, true)?;
    let k = part_by_guid(w, &c.cable, false)?;
    if let Some(b) = b {
        w.upsert_pset(
            b,
            "Pset_ElectricalDeviceCommon",
            &[
                row("RatedCurrent", "IFCELECTRICCURRENTMEASURE", P::Num(round(c.breaker_a, 3))),
                row("RatedVoltage", "IFCELECTRICVOLTAGEMEASURE", P::Num(round(volts, 3))),
                row("NumberOfPoles", "IFCINTEGER", P::Num(c.poles)),
            ],
        )?;
    }
    if let Some(k) = k {
        if let Some(mm2) = ew::size_area(&c.size).filter(|a| *a != 0.0) {
            w.upsert_pset(
                k,
                "Pset_CableSegmentTypeConductorSegment",
                &[
                    row("CrossSectionalArea", "IFCAREAMEASURE", P::Num(round(mm2 * 1e-6, 9))),
                    row("Material", "IFCLABEL", ps_s(&mat_ifc(&c.material))),
                ],
            )?;
        }
        let cores = if c.detail {
            core_count(&circuit_makeup(c))
        } else if c.poles == 3.0 {
            4.0
        } else if c.poles == 2.0 {
            3.0
        } else {
            2.0
        };
        w.upsert_pset(
            k,
            "Pset_CableSegmentTypeCableSegment",
            &[row("NumberOfCores", "IFCINTEGER", P::Num(cores)), row("RatedVoltage", "IFCELECTRICVOLTAGEMEASURE", P::Num(round(volts, 3)))],
        )?;
        if c.detail {
            let mut rec = |w: &mut W<'_>, kind: &str, n: f64, x: Option<Cond>| -> R<()> {
                w.upsert_pset(
                    k,
                    &format!("CadCraft_Conductor_{kind}"),
                    &[
                        row("Count", "IFCINTEGER", P::Num(if x.is_some() { n } else { 0.0 })),
                        row("Size", "IFCLABEL", ps_s(x.as_ref().map_or("", |x| &x.size))),
                        row(
                            "CrossSectionalArea",
                            "IFCAREAMEASURE",
                            P::Num(x.as_ref().map_or(0.0, |x| round(ew::size_area(&x.size).unwrap_or(0.0) * 1e-6, 9))),
                        ),
                        row("Material", "IFCLABEL", ps_s(&x.as_ref().map_or(String::new(), |x| mat_ifc(&x.material)))),
                    ],
                )
                .map(|_| ())
            };
            rec(w, "Phase", c.phase_count, Some(Cond { size: c.size.clone(), material: c.material.clone() }))?;
            rec(w, "Neutral", 1.0, c.neutral.clone())?;
            rec(w, "Earth", 1.0, c.earth.clone())?;
            w.upsert_pset(
                k,
                "CadCraft_CableMakeup",
                &[
                    row("Name", "IFCLABEL", ps_s(&c.makeup)),
                    row("Kind", "IFCLABEL", ps_s(&c.kind)),
                    row("Sets", "IFCINTEGER", P::Num(c.sets)),
                ],
            )?;
        }
        let route = {
            let mut wf = world_of(w);
            cable_route(c, devs, &mut wf, &|_| 0.0)?
        };
        let q: Vec<QRow> = vec![("Length".to_string(), "length", round(route.length_m * 1000.0, 1))];
        w.upsert_qto(k, "Qto_CableSegmentBaseQuantities", &q)?;
    }
    Ok(())
}
fn set_labels(w: &mut W<'_>, devs: &[&DeviceRead], number: &str) -> R<()> {
    for d in devs {
        if d.circuit != number {
            w.upsert_pset(d.id, ELEC_PSET, &[row("Circuit", "IFCLABEL", ps_s(number))])?;
        }
    }
    Ok(())
}
/// the result of an operation: the id of what it made or changed and every id
#[derive(Clone, Debug, PartialEq)]
pub struct OpOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub guid: Option<String>,
    /// the operation returned a map of the guids it made (the JavaScript's `made`, which has no JSON form)
    pub made: bool,
}
impl OpOut {
    pub fn to_json(&self) -> J {
        let mut o = json!({ "id": self.id, "ids": self.ids });
        if self.made {
            o["made"] = json!({});
        }
        if let Some(g) = &self.guid {
            o["guid"] = J::String(g.clone());
        }
        o
    }
}
/// `fixed = { guid, breaker, cable }`: a redo keeps the same objects
#[derive(Clone, Debug, Default)]
pub struct Fixed {
    pub guid: Option<String>,
    pub breaker: Option<String>,
    pub cable: Option<String>,
}
fn guid_text(w: &mut W<'_>) -> String {
    w.guid().val_str().unwrap_or_default()
}
fn add_in(w: &mut W<'_>, spec: &J, fixed: &mut Fixed, metric: bool) -> R<(Id, String)> {
    let devs = read_devices_ifc(w)?;
    let have = read_circuits(w, Some(&devs))?;
    let panel_guid = match get(spec, "panel") {
        Some(J::String(s)) => s.clone(),
        _ => String::new(),
    };
    let panel = devs.iter().find(|d| d.guid == panel_guid && get(spec, "panel").is_some());
    let Some(panel) = panel.filter(|p| is_board(&p.kind)) else { return fail("elc.err.panel") };
    let s = clean_spec(spec)?;
    let mut number = sstring(&s, "number").unwrap_or_default();
    if number.is_empty() {
        let mut n = 1;
        while have.iter().any(|c| c.panel == panel.guid && c.number == n.to_string()) {
            n += 1;
        }
        number = n.to_string();
    }
    if have.iter().any(|c| c.panel == panel.guid && c.number == number) {
        return fail("elc.err.number");
    }
    let mut feed: Vec<&DeviceRead> = Vec::new();
    let mut seen: Vec<J> = Vec::new();
    for g in get(spec, "devices").and_then(J::as_array).cloned().unwrap_or_default() {
        if seen.contains(&g) {
            continue;
        }
        seen.push(g.clone());
        match g.as_str().and_then(|x| devs.iter().find(|d| d.guid == x)) {
            Some(d) if !is_board(&d.kind) => feed.push(d),
            _ => return fail("elc.err.device"),
        }
    }
    let guid = match &fixed.guid {
        Some(g) if !g.is_empty() => g.clone(),
        _ => {
            let g = guid_text(w);
            fixed.guid = Some(g.clone());
            g
        }
    };
    let name = match sstring(&s, "name").filter(|n| !n.is_empty()) {
        Some(n) => n,
        None => crate::draw::tr::t("elc.name.default", &[("n", &number)]),
    };
    let breaker = fixed.breaker.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| {
        let g = guid_text(w);
        fixed.breaker = Some(g.clone());
        g
    });
    let cable = fixed.cable.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| {
        let g = guid_text(w);
        fixed.cable = Some(g.clone());
        g
    });
    let poles = snum(&s, "poles").unwrap_or(1.0);
    let mut c = Circuit {
        id: -1.0,
        guid: guid.clone(),
        name,
        number: number.clone(),
        panel: panel.guid.clone(),
        poles,
        phases: if poles == 3.0 { 3.0 } else { 1.0 },
        phase: sstring(&s, "phase").unwrap_or_default(),
        detail: false,
        makeup: String::new(),
        sets: 1.0,
        kind: "cable".into(),
        phase_count: poles,
        neutral: None,
        earth: None,
        standby: false,
        standby_set: false,
        standby_kind: String::new(),
        standby_kind_set: false,
        volts: snum(&s, "volts").unwrap_or(0.0),
        breaker_a: snum(&s, "breakerA").unwrap_or(0.0),
        material: sstring(&s, "material").filter(|m| !m.is_empty()).unwrap_or_else(|| "cu".into()),
        size: sstring(&s, "size").unwrap_or_default(),
        length_m: snum(&s, "lengthM").unwrap_or(0.0),
        breaker: breaker.clone(),
        cable: cable.clone(),
        devices: feed.iter().map(|d| d.guid.clone()).collect(),
    };
    let ln = long_name(Some(panel), &number);
    let (gj, oh) = (JV::s(&guid), w.owner_history());
    let id = if w.v4 {
        let nm = w.l(&c.name);
        let lnj = w.l(&ln);
        w.make("IFCDISTRIBUTIONCIRCUIT", vec![gj, oh, nm, JV::Null, JV::Null, lnj, JV::e("ELECTRICAL")])?
    } else {
        let nm = w.l(&c.name);
        let lx = w.x(&ln);
        let el = w.l("ELECTRICAL");
        w.make("IFCELECTRICALCIRCUIT", vec![gj, oh, nm, lx, el])?
    };
    c.id = id;
    w.note_guid(&guid, id);
    let sys = panel_system(w, panel)?;
    aggregate(w, sys, &[id])?;
    // the breaker: a part of the board, placed on it
    let pl = w.line(panel.id)?;
    let st = match panel.storey {
        Some(s) => w.line(s)?,
        None => None,
    };
    let b_name = w.l(&crate::draw::tr::t("elc.ifc.breaker", &[("name", &ln)]));
    let k_name = w.l(&crate::draw::tr::t("elc.ifc.cable", &[("name", &ln)]));
    let b_lp = match pl.as_ref().and_then(|l| l.a("ObjectPlacement").href()) {
        Some(p) => JV::H(w.place_at(Some(p), 0.0, 0.0, 0.0, 0.0)?),
        None => JV::Null,
    };
    let (g2, oh) = (JV::s(&breaker), w.owner_history());
    let tagj = w.t("IFCIDENTIFIER", ps_s(&ln));
    let bid = if w.v4 {
        w.make("IFCPROTECTIVEDEVICE", vec![g2, oh, b_name, JV::Null, JV::Null, b_lp, JV::Null, tagj, JV::e("CIRCUITBREAKER")])?
    } else {
        let cb = w.l("CIRCUITBREAKER");
        w.make("IFCFLOWCONTROLLER", vec![g2, oh, b_name, JV::Null, cb, b_lp, JV::Null, tagj])?
    };
    w.note_guid(&breaker, bid);
    aggregate(w, panel.id, &[bid])?;
    // the cable: in the board's level; its route is not drawn, so it has no shape
    let k_lp = match st.as_ref().and_then(|l| l.a("ObjectPlacement").href()) {
        Some(p) => JV::H(w.place_at(Some(p), 0.0, 0.0, 0.0, 0.0)?),
        None => JV::Null,
    };
    let (g3, oh) = (JV::s(&cable), w.owner_history());
    let tagj = w.t("IFCIDENTIFIER", ps_s(&ln));
    let kid = if w.v4 {
        w.make("IFCCABLESEGMENT", vec![g3, oh, k_name, JV::Null, JV::Null, k_lp, JV::Null, tagj, JV::e("CABLESEGMENT")])?
    } else {
        let cs = w.l("CABLESEGMENT");
        w.make("IFCFLOWSEGMENT", vec![g3, oh, k_name, JV::Null, cs, k_lp, JV::Null, tagj])?
    };
    w.note_guid(&cable, kid);
    if let Some(s) = panel.storey {
        w.contain(kid, s)?;
    }
    let out = port(w, bid, "Load", "SOURCE")?;
    let inn = port(w, kid, "Line", "SINK")?;
    let (g4, oh) = (w.guid(), w.owner_history());
    w.make("IFCRELCONNECTSPORTS", vec![g4, oh, JV::Null, JV::Null, JV::H(inn), JV::H(out), JV::Null])?;
    w.upsert_pset(id, CIRCUIT_PSET, &pset_rows(&c))?;
    if !feed.is_empty() {
        let kids: Vec<Id> = feed.iter().map(|d| d.id).collect();
        unassign(w, &kids, &have)?;
    }
    let mut kids = vec![bid, kid];
    kids.extend(feed.iter().map(|d| d.id));
    assign(w, id, &kids)?;
    set_labels(w, &feed, &number)?;
    write_parts(w, &c, &devs, metric)?;
    Ok((id, guid))
}
/// `addCircuit(spec, { units })` in a running writer
pub fn add_circuit(w: &mut W<'_>, spec: &J, metric: bool) -> R<OpOut> {
    let mut fixed = Fixed { guid: get(spec, "guid").and_then(J::as_str).filter(|g| !g.is_empty()).map(str::to_string), ..Fixed::default() };
    let (id, guid) = add_in(w, spec, &mut fixed, metric)?;
    Ok(OpOut { id: Some(id), ids: vec![id], guid: Some(guid), made: true })
}
fn change_in(w: &mut W<'_>, guid: &str, ch: &J, metric: bool, devs: &[DeviceRead], all: &[Circuit]) -> R<OpOut> {
    let Some(c) = all.iter().find(|x| x.guid == guid) else { return fail("elc.err.gone") };
    let s = clean_spec(ch)?;
    let makeups = read_makeups(w)?;
    let mut nx = with_makeup(&makeups, c, &s)?;
    nx.standby_kind_set = !c.standby_kind.is_empty();
    let new_number = sstring(&s, "number");
    if let Some(n) = &new_number {
        if n.is_empty() {
            return fail("elc.err.number");
        }
        if all.iter().any(|x| x.guid != guid && x.panel == c.panel && &x.number == n) {
            return fail("elc.err.number");
        }
    }
    nx.phases = if nx.poles == 3.0 { 3.0 } else { 1.0 };
    let panel = devs.iter().find(|d| d.guid == c.panel);
    if sget(&s, "name").is_some() || new_number.is_some() {
        let mut l = w.touch(c.id)?;
        if let Some(nm) = sstring(&s, "name").filter(|n| !n.is_empty()) {
            l.set("Name", w.l(&nm));
        }
        if new_number.is_some() {
            let ln = long_name(panel, &nx.number);
            if w.v4 {
                l.set("LongName", w.l(&ln));
            } else {
                l.set("Description", w.x(&ln));
            }
        }
        w.write(&mut l)?;
    }
    w.upsert_pset(c.id, CIRCUIT_PSET, &pset_rows(&nx))?;
    if new_number.is_some() {
        let mine: Vec<&DeviceRead> = devs.iter().filter(|d| c.devices.contains(&d.guid)).collect();
        set_labels(w, &mine, &nx.number)?;
    }
    write_parts(w, &nx, devs, metric)?;
    Ok(OpOut { id: Some(c.id), ids: vec![c.id], guid: None, made: false })
}
/// `changeCircuit(guid, ch, { units })`
pub fn change_circuit(w: &mut W<'_>, guid: &str, ch: &J, metric: bool) -> R<OpOut> {
    let devs = read_devices_ifc(w)?;
    let all = read_circuits(w, Some(&devs))?;
    change_in(w, guid, ch, metric, &devs, &all)
}
/// `setMakeup(guids, name, { units })`: one makeup (by name; '' = own values) put on every one of these circuits
pub fn set_makeup(w: &mut W<'_>, guids: &[String], name: &str, metric: bool) -> R<OpOut> {
    if guids.is_empty() {
        return fail("elc.err.gone");
    }
    let mut ids: Vec<Id> = Vec::new();
    let mut seen: Vec<&String> = Vec::new();
    for g in guids {
        if seen.contains(&g) {
            continue;
        }
        seen.push(g);
        let devs = read_devices_ifc(w)?;
        let all = read_circuits(w, Some(&devs))?;
        ids.extend(change_in(w, g, &json!({ "makeup": name }), metric, &devs, &all)?.ids);
    }
    Ok(OpOut { id: ids.first().copied(), ids, guid: None, made: false })
}
/// `setMakeups(list, { renames, units })`: the project's list of makeups, written whole
pub fn set_makeups(w: &mut W<'_>, list: &[J], renames: &HashMap<String, String>, metric: bool) -> R<OpOut> {
    let Some(pj) = project(w) else { return fail("elc.err.noproject") };
    let mut next: Vec<Makeup> = Vec::new();
    for m in list {
        let c = clean_makeup(m)?;
        if next.iter().any(|x| x.name == c.name) {
            return fail("elc.err.mk.dup");
        }
        next.push(c);
    }
    let devs = read_devices_ifc(w)?;
    let all = read_circuits(w, Some(&devs))?;
    let to = |n: &str| renames.get(n).cloned().unwrap_or_else(|| n.to_string());
    let mut used: Vec<String> = Vec::new();
    for c in &all {
        if !c.makeup.is_empty() && !used.contains(&c.makeup) {
            used.push(c.makeup.clone());
        }
    }
    if used.iter().any(|n| !next.iter().any(|m| m.name == to(n))) {
        return fail("elc.err.mk.inuse");
    }
    let text = if next.is_empty() {
        " ".to_string()
    } else {
        serde_json::to_string(&next.iter().map(Makeup::to_json).collect::<Vec<_>>()).unwrap_or_default()
    };
    w.upsert_pset(pj, MAKEUP_PSET, &[row("Makeups", "IFCTEXT", ps_s(&text))])?;
    let mut ids: Vec<Id> = Vec::new();
    for c in all.iter().filter(|x| !x.makeup.is_empty()) {
        let Some(m) = next.iter().find(|x| x.name == to(&c.makeup)) else { continue };
        let d2 = read_devices_ifc(w)?;
        let a2 = read_circuits(w, Some(&d2))?;
        ids.extend(change_in(w, &c.guid, &json!({ "makeup": m.name }), metric, &d2, &a2)?.ids);
    }
    Ok(OpOut { id: None, ids, guid: None, made: false })
}
/// `assignDevices(circuitGuid, deviceGuids, { units })`: devices into a circuit (out of any other one), or out of every circuit when `circuit` is None
pub fn assign_devices(w: &mut W<'_>, circuit: Option<&str>, device_guids: &[String], metric: bool) -> R<OpOut> {
    let devs = read_devices_ifc(w)?;
    let all = read_circuits(w, Some(&devs))?;
    let c = match circuit {
        Some(g) => Some(all.iter().find(|x| x.guid == g).ok_or_else(|| JsErr("elc.err.gone".into()))?),
        None => None,
    };
    let mut feed: Vec<&DeviceRead> = Vec::new();
    let mut seen: Vec<&String> = Vec::new();
    for g in device_guids {
        if seen.contains(&g) {
            continue;
        }
        seen.push(g);
        match devs.iter().find(|d| &d.guid == g) {
            Some(d) if !is_board(&d.kind) => feed.push(d),
            _ => return fail("elc.err.device"),
        }
    }
    let kids: Vec<Id> = feed.iter().map(|d| d.id).collect();
    unassign(w, &kids, &all)?;
    if let Some(c) = c {
        assign(w, c.id, &kids)?;
    }
    set_labels(w, &feed, c.map_or("", |c| c.number.as_str()))?;
    let after_devs = read_devices_ifc(w)?;
    let after = read_circuits(w, Some(&after_devs))?;
    for x in &after {
        let was_fed = all.iter().find(|y| y.guid == x.guid).is_some_and(|y| y.devices.iter().any(|g| device_guids.contains(g)));
        if Some(x.guid.as_str()) == circuit || was_fed {
            write_parts(w, x, &devs, metric)?;
        }
    }
    Ok(OpOut { id: c.map(|c| c.id), ids: c.map(|c| vec![c.id]).unwrap_or_default(), guid: None, made: false })
}
/// `removeCircuits(guids)`
pub fn remove_circuits(w: &mut W<'_>, guids: &[String]) -> R<OpOut> {
    let devs = read_devices_ifc(w)?;
    let all = read_circuits(w, Some(&devs))?;
    let gone: Vec<&Circuit> = all.iter().filter(|c| guids.contains(&c.guid)).collect();
    let uniq: HashSet<&String> = guids.iter().collect();
    if gone.len() != uniq.len() {
        return fail("elc.err.gone");
    }
    for c in gone {
        let mine: Vec<&DeviceRead> = devs.iter().filter(|d| c.devices.contains(&d.guid)).collect();
        set_labels(w, &mine, "")?;
        let mut parts: Vec<Id> = Vec::new();
        for (g, br) in [(&c.breaker, true), (&c.cable, false)] {
            if let Some(p) = part_by_guid(w, g, br)? {
                parts.push(p);
            }
        }
        let mut ports: Vec<Id> = Vec::new();
        for rid in w.ids("IFCRELNESTS") {
            let r = w.must(rid)?;
            if r.a("RelatingObject").href().is_some_and(|o| parts.iter().any(|p| id_key(*p) == id_key(o))) {
                ports.extend(r.a("RelatedObjects").hrefs());
            }
        }
        for rid in w.ids("IFCRELCONNECTSPORTTOELEMENT") {
            let r = w.must(rid)?;
            if r.a("RelatedElement").href().is_some_and(|o| parts.iter().any(|p| id_key(*p) == id_key(o)))
                && let Some(p) = r.a("RelatingPort").href()
            {
                ports.push(p);
            }
        }
        let mut all_ids = ports;
        all_ids.extend(parts);
        all_ids.push(c.id);
        w.drop_product(&all_ids)?;
    }
    Ok(OpOut { id: None, ids: Vec::new(), guid: None, made: false })
}
/// `circuitsFromLabels(panelGuid, { units })`: every circuit label the devices carry that is not a circuit yet becomes one on this panel
pub fn circuits_from_labels(w: &mut W<'_>, panel_guid: &str, metric: bool) -> R<OpOut> {
    let devs = read_devices_ifc(w)?;
    let all = read_circuits(w, Some(&devs))?;
    let in_one: HashSet<&String> = all.iter().flat_map(|c| c.devices.iter()).collect();
    let Some(panel) = devs.iter().find(|d| d.guid == panel_guid && is_board(&d.kind)) else { return fail("elc.err.panel") };
    let mut by: Vec<(String, Vec<&DeviceRead>)> = Vec::new();
    for d in &devs {
        if is_board(&d.kind) || d.circuit.is_empty() || in_one.contains(&d.guid) {
            continue;
        }
        match by.iter_mut().find(|b| b.0 == d.circuit) {
            Some(b) => b.1.push(d),
            None => by.push((d.circuit.clone(), vec![d])),
        }
    }
    let mut labels: Vec<String> = by.iter().map(|b| b.0.clone()).collect();
    labels.sort_by(|a, b| cmp_tag(a, b));
    let mut ids: Vec<Id> = Vec::new();
    for label in labels {
        if all.iter().any(|c| c.panel == panel.guid && c.number == label) {
            continue;
        }
        let feed = &by.iter().find(|b| b.0 == label).map(|b| b.1.clone()).unwrap_or_default();
        let three = feed.iter().any(|d| d.kind == "socket.3ph");
        let spec = json!({ "panel": panel.guid, "number": label, "devices": feed.iter().map(|d| d.guid.clone()).collect::<Vec<_>>(), "poles": if three { 3 } else { 1 } });
        let mut fixed = Fixed::default();
        let (id, _) = add_in(w, &spec, &mut fixed, metric)?;
        ids.push(id);
    }
    if ids.is_empty() {
        return fail("elc.err.nolabels");
    }
    Ok(OpOut { id: ids.first().copied(), ids, guid: None, made: true })
}
/// `setElecSettings(ch)`
pub fn set_elec_settings(w: &mut W<'_>, ch: &J) -> R<OpOut> {
    let Some(pj) = project(w) else { return fail("elc.err.noproject") };
    let mut rows: Vec<Row> = Vec::new();
    let mut real = |k: &str, name: &str, lo: f64, hi: f64, rows: &mut Vec<Row>| -> R<()> {
        if !has(ch, k) {
            return Ok(());
        }
        let v = num(get(ch, k));
        if !(v >= lo && v <= hi) {
            return fail("elc.err.setting");
        }
        rows.push(row(name, "IFCREAL", P::Num(round(v, 6))));
        Ok(())
    };
    real("maxDropPct", "MaxDropPct", 0.1, 50.0, &mut rows)?;
    real("tempC", "ConductorTempC", -50.0, 250.0, &mut rows)?;
    real("loadFactor", "LoadFactor", 0.1, 1.0, &mut rows)?;
    real("pf", "PowerFactor", 0.1, 1.0, &mut rows)?;
    real("factor", "ResistanceFactor", 0.5, 3.0, &mut rows)?;
    real("xMohmPerM", "ReactanceMohmPerM", 0.0, 10.0, &mut rows)?;
    if has(ch, "sizes") {
        rows.push(row("Sizes", "IFCLABEL", ps_s(if get(ch, "sizes").and_then(J::as_str) == Some("awg") { "awg" } else { "metric" })));
    }
    if has(ch, "ampacityText") {
        let text = crate::js::slice16(&sstr(get(ch, "ampacityText")), 20000);
        if !js_trim(&text).is_empty() && !ew::parse_ampacity(&text).ok {
            return fail("elc.err.ampacity");
        }
        rows.push(row("Ampacity", "IFCTEXT", ps_s(if js_trim(&text).is_empty() { " " } else { &text })));
    }
    if has(ch, "ampacityName") {
        let n = crate::js::slice16(&js_trim(&sstr(get(ch, "ampacityName"))), 120);
        rows.push(row("AmpacityName", "IFCLABEL", ps_s(if n.is_empty() { " " } else { &n })));
    }
    for (k, name, lo, hi, _) in SPACE_FIGURES {
        if !has(ch, k) {
            continue;
        }
        let v = num(get(ch, k));
        if !(v >= lo - 1e-6 && v <= hi + 1e-6) {
            return fail("elc.err.setting");
        }
        rows.push(row(name, "IFCLENGTHMEASURE", P::Num(round(w.u(v), 6))));
    }
    if has(ch, "panelSpaces") {
        rows.push(row("PanelSpaces", "IFCBOOLEAN", P::Bool(truthy(get(ch, "panelSpaces")))));
    }
    if !rows.is_empty() {
        w.upsert_pset(pj, SETTINGS_PSET, &rows)?;
    }
    Ok(OpOut { id: None, ids: Vec::new(), guid: None, made: false })
}

// ------------------------------------------------------------------------------------------------------------ checks
/// `t(key, params)`: the catalog (params as the JS object, in its order)
pub type Tr<'a> = &'a dyn Fn(&str, Option<&[(&str, J)]>) -> String;

/// One circuit worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckRow {
    pub c: Circuit,
    pub panel_tag: String,
    pub volts: f64,
    pub watts: f64,
    pub amps: f64,
    pub length_m: f64,
    pub length_typed: bool,
    pub drop_v: Option<f64>,
    pub drop_pct: Option<f64>,
    pub capacity: Option<f64>,
    pub wire: String,
    pub devices: Vec<(String, String, String, f64)>,
    pub status: String,
    pub issues: Vec<String>,
    pub needs: Option<String>,
}
impl CheckRow {
    pub fn to_json(&self) -> J {
        let c = &self.c;
        let mut o = json!({ "guid": c.guid, "name": c.name, "number": c.number, "panel": c.panel, "panelTag": self.panel_tag, "poles": c.poles, "phase": c.phase,
            "volts": jsv::jnum(self.volts), "watts": jsv::jnum(self.watts), "amps": jsv::jnum(self.amps), "breakerA": jsv::jnum(c.breaker_a), "material": c.material, "size": c.size,
            "lengthM": jsv::jnum(self.length_m), "lengthTyped": self.length_typed, "dropV": self.drop_v.map_or(J::Null, jsv::jnum), "dropPct": self.drop_pct.map_or(J::Null, jsv::jnum),
            "capacity": self.capacity.map_or(J::Null, jsv::jnum), "sets": c.sets, "kind": c.kind, "makeup": c.makeup, "detail": c.detail, "phaseCount": c.phase_count,
            "neutral": cond_json(&c.neutral), "earth": cond_json(&c.earth), "wire": self.wire,
            "devices": self.devices.iter().map(|d| json!({ "guid": d.0, "tag": d.1, "kind": d.2, "load_w": jsv::jnum(d.3) })).collect::<Vec<_>>(),
            "status": self.status, "issues": self.issues });
        if let Some(n) = &self.needs {
            o["needs"] = J::String(n.clone());
        }
        o
    }
}
/// What `checkCircuits` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub circuits: Vec<CheckRow>,
    pub unassigned: Vec<J>,
    pub problems: Vec<J>,
    pub proposals: Vec<J>,
    pub settings: J,
    pub notes: Vec<J>,
}
impl Check {
    pub fn to_json(&self) -> J {
        json!({ "circuits": self.circuits.iter().map(CheckRow::to_json).collect::<Vec<_>>(), "unassigned": self.unassigned, "problems": self.problems,
                "proposals": self.proposals, "settings": self.settings, "notes": self.notes })
    }
}
fn f1(v: f64) -> String {
    crate::js::num_str(crate::js::round(v * 10.0) / 10.0)
}
fn f2(v: f64) -> String {
    crate::js::num_str(crate::js::round(v * 100.0) / 100.0)
}
/// `checkCircuits(w, { units, t })`
pub fn check_circuits(w: &mut W<'_>, metric: bool, t: Tr<'_>) -> R<Check> {
    let s = read_elec_settings(w)?;
    let devs = read_devices_ifc(w)?;
    let circuits = read_circuits(w, Some(&devs))?;
    let by_guid: HashMap<&str, &DeviceRead> = devs.iter().map(|d| (d.guid.as_str(), d)).collect();
    let amp = if !js_trim(&s.ampacity_text).is_empty() { Some(ew::parse_ampacity(&s.ampacity_text)) } else { None };
    let table: Option<&ew::Ampacity> = amp.as_ref().filter(|a| a.ok);
    let mut rows: Vec<CheckRow> = Vec::new();
    let mut problems: Vec<J> = Vec::new();
    let mut proposals: Vec<J> = Vec::new();
    let mut notes: Vec<J> = Vec::new();
    if table.is_none() {
        notes.push(json!({ "key": "elc.note.noampacity" }));
    }
    if s.factor == 1.0 {
        notes.push(json!({ "key": "elc.note.nominal" }));
    }
    let mut in_one: HashSet<String> = HashSet::new();
    for c in &circuits {
        let mine: Vec<&DeviceRead> = c.devices.iter().filter_map(|g| by_guid.get(g.as_str()).copied()).collect();
        let panel = by_guid.get(c.panel.as_str()).copied();
        for d in &mine {
            in_one.insert(d.guid.clone());
        }
        let volts = if c.volts != 0.0 && !c.volts.is_nan() { c.volts } else { default_volts(c, &devs, metric) };
        let watts = mine.iter().fold(0.0, |a, d| a + d.load);
        let phases = c.phases as i32;
        let amps = ew::current(watts, volts, phases, s.pf);
        let route = {
            let mut wf = world_of(w);
            cable_route(c, &devs, &mut wf, &|d| ew::current(d.load, volts, phases, s.pf))?
        };
        let mm2 = ew::size_area(&c.size).filter(|a| *a != 0.0 && !a.is_nan());
        let x_per_m = s.x_mohm_per_m / 1000.0;
        let (mut drop_v, mut drop_pct) = (None, None);
        if let Some(mm2) = mm2
            && route.length_m > 0.0
        {
            let r_per_m = ew::resistance_per_m(&c.material, mm2, s.temp_c, s.factor) / c.sets;
            let dv = if route.typed {
                ew::voltage_drop(amps, route.length_m, phases, r_per_m, x_per_m, s.pf)
            } else {
                let taps: Vec<ew::Tap> = route.taps.iter().map(|x| ew::Tap { at_m: x.1, amps: x.2 }).collect();
                ew::chain_drop(&taps, phases, r_per_m, x_per_m, s.pf)
            };
            drop_v = Some(dv);
            drop_pct = Some(dv / volts * 100.0);
        }
        let cap1 = match (table, c.size.is_empty()) {
            (Some(tb), false) => tb.get(&ew::size_label(&c.size)),
            _ => None,
        };
        let capacity = cap1.map(|v| v * c.sets);
        let mut row = CheckRow {
            c: c.clone(),
            panel_tag: panel.map(|p| p.tag.clone()).unwrap_or_default(),
            volts,
            watts,
            amps,
            length_m: route.length_m,
            length_typed: route.typed,
            drop_v,
            drop_pct,
            capacity,
            wire: if c.detail && !c.size.is_empty() {
                makeup_short(&circuit_makeup(c), &|k, n| t(k, Some(&[("n", jsv::jnum(n))])))
            } else if !c.size.is_empty() {
                format!("{} {}", c.size, if c.material == "al" { "Al" } else { "Cu" })
            } else {
                String::new()
            },
            devices: mine.iter().map(|d| (d.guid.clone(), d.tag.clone(), d.kind.clone(), d.load)).collect(),
            status: "ok".into(),
            issues: Vec::new(),
            needs: None,
        };
        let about = json!([{ "id": c.guid, "label": c.name }]);
        let mut flag = |row: &mut CheckRow, code: &str, sev: &str, text: String, extra: Option<(&str, f64, &str, f64)>| {
            row.issues.push(code.to_string());
            if sev == "error" {
                row.status = "fail".into();
            } else if sev == "warning" && row.status == "ok" {
                row.status = "warn".into();
            }
            let mut p = json!({ "code": code, "severity": sev, "text": text, "about": about.clone() });
            if let Some((k1, v1, k2, v2)) = extra {
                p[k1] = jsv::jnum(v1);
                p[k2] = jsv::jnum(v2);
            }
            problems.push(p);
        };
        let nm = || ("name", J::String(c.name.clone()));
        if panel.is_none() {
            flag(&mut row, "elec.nopanel", "error", t("elc.p.nopanel", Some(&[nm()])), None);
        }
        if mine.is_empty() {
            flag(&mut row, "elec.empty", "info", t("elc.p.empty", Some(&[nm()])), None);
        }
        if !(c.breaker_a > 0.0) {
            flag(&mut row, "elec.nobreaker", "warning", t("elc.p.nobreaker", Some(&[nm()])), None);
        } else if amps > c.breaker_a * s.load_factor + 1e-9 {
            let text = t(
                "elc.p.overload",
                Some(&[
                    nm(),
                    ("amps", J::String(f1(amps))),
                    ("breaker", J::String(f1(c.breaker_a))),
                    ("pct", jsv::jnum(crate::js::round(s.load_factor * 100.0))),
                ]),
            );
            flag(&mut row, "elec.overload", "error", text, Some(("req", c.breaker_a * s.load_factor, "found", amps)));
        }
        if mm2.is_none() {
            flag(&mut row, "elec.nosize", "warning", t("elc.p.nosize", Some(&[nm()])), None);
        }
        if c.sets > 1.0 {
            flag(&mut row, "elec.sets", "info", t("elc.p.sets", Some(&[nm(), ("n", jsv::jnum(c.sets))])), None);
        }
        for (k, cd) in [("neutral", &c.neutral), ("earth", &c.earth)] {
            if let (Some(cd), Some(mm2)) = (cd, mm2)
                && ew::size_area(&cd.size).unwrap_or(f64::NAN) < mm2 - 1e-9
            {
                let text = t(
                    &format!("elc.p.{k}small"),
                    Some(&[nm(), ("size", J::String(cd.size.clone())), ("phase", J::String(c.size.clone()))]),
                );
                flag(&mut row, &format!("elec.{k}small"), "info", text, None);
            }
        }
        if let Some(dp) = drop_pct
            && dp > s.max_drop_pct + 1e-9
        {
            let text = t(
                "elc.p.drop",
                Some(&[nm(), ("pct", J::String(f2(dp))), ("max", J::String(f2(s.max_drop_pct))), ("size", J::String(c.size.clone()))]),
            );
            flag(&mut row, "elec.drop", "error", text, Some(("req", s.max_drop_pct, "found", dp)));
        }
        if let (Some(tb), Some(_)) = (table, mm2)
            && c.breaker_a > 0.0
        {
            match capacity {
                None => {
                    let text = t("elc.p.nocapacity", Some(&[nm(), ("size", J::String(c.size.clone()))]));
                    flag(&mut row, "elec.nocapacity", "warning", text, None);
                }
                Some(cap) if cap + 1e-9 < c.breaker_a => {
                    let text = t(
                        "elc.p.ampacity",
                        Some(&[
                            nm(),
                            ("size", J::String(c.size.clone())),
                            ("cap", J::String(f1(cap))),
                            ("breaker", J::String(f1(c.breaker_a))),
                        ]),
                    );
                    flag(&mut row, "elec.ampacity", "error", text, Some(("req", c.breaker_a, "found", cap)));
                }
                _ => {}
            }
            let _ = tb;
        }
        // the size that passes: the drop limit, and the breaker's rating when there is a capacity table
        if !mine.is_empty()
            && route.length_m > 0.0
            && (row.issues.iter().any(|i| i == "elec.drop")
                || row.issues.iter().any(|i| i == "elec.ampacity")
                || (table.is_some() && row.issues.iter().any(|i| i == "elec.nosize")))
        {
            let opts = ew::PickOpts {
                amps: amps / c.sets,
                min_amps: Some(c.breaker_a / c.sets),
                taps: if route.typed { None } else { Some(route.taps.iter().map(|x| ew::Tap { at_m: x.1, amps: x.2 / c.sets }).collect()) },
                length_m: if route.typed { route.length_m } else { 0.0 },
                volts,
                phases,
                material: c.material.clone(),
                temp_c: Some(s.temp_c),
                factor: Some(s.factor),
                x_per_m: Some(x_per_m),
                pf: Some(s.pf),
                max_drop_pct: s.max_drop_pct,
                system: s.sizes.clone(),
                ampacity: table.map(|tb| tb.rows.clone()),
            };
            if let Some(pick) = ew::pick_size(&opts)
                && pick.size != ew::size_label(&c.size)
                && mm2.is_none_or(|m| pick.mm2 > m)
            {
                row.needs = Some(pick.size.clone());
                proposals.push(json!({ "guid": c.guid, "size": pick.size, "dropPct": jsv::jnum(pick.drop_pct), "ampacityChecked": pick.ampacity_checked }));
            }
        }
        rows.push(row);
    }
    let unassigned: Vec<&DeviceRead> = devs
        .iter()
        .filter(|d| !is_board(&d.kind) && d.load != 0.0 && !d.load.is_nan() && d.load > 0.0 && !in_one.contains(&d.guid))
        .collect();
    if !unassigned.is_empty() {
        problems.push(json!({ "code": "elec.unassigned", "severity": "warning", "text": t("elc.p.unassigned", Some(&[("n", jsv::jnum(unassigned.len() as f64))])),
            "about": unassigned.iter().take(10).map(|d| json!({ "id": d.guid, "label": d.tag })).collect::<Vec<_>>() }));
    }
    let mut settings = s.to_json();
    settings["ampacityRows"] = jsv::jnum(table.map_or(0.0, |tb| tb.rows.len() as f64));
    settings["ampacityErrors"] =
        J::Array(amp.as_ref().map(|a| a.errors.iter().map(|e| json!({ "line": e.line, "key": e.key })).collect()).unwrap_or_default());
    Ok(Check {
        circuits: rows,
        unassigned: unassigned
            .iter()
            .map(|d| json!({ "guid": d.guid, "tag": d.tag, "kind": d.kind, "load_w": jsv::jnum(d.load), "label": d.circuit }))
            .collect(),
        problems,
        proposals,
        settings,
        notes,
    })
}
/// `applySizes(proposals)`: the sizes a check proposed, applied one after the other (one change)
pub fn apply_sizes(w: &mut W<'_>, proposals: &[J], metric: bool) -> R<OpOut> {
    let mut last = OpOut { id: None, ids: Vec::new(), guid: None, made: false };
    for p in proposals {
        let g = get(p, "guid").and_then(J::as_str).unwrap_or("").to_string();
        let devs = read_devices_ifc(w)?;
        let all = read_circuits(w, Some(&devs))?;
        last = change_in(w, &g, &json!({ "size": get(p, "size").cloned().unwrap_or(J::Null) }), metric, &devs, &all)?;
    }
    Ok(last)
}

// ------------------------------------------------------------------------------------------------------------ schedule
/// A panel's schedule.
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub panel_guid: String,
    pub panel_tag: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub keys: Vec<String>,
    pub total: Vec<String>,
    pub phases: [f64; 3],
    pub xhead: Vec<String>,
    pub xrows: Vec<Vec<String>>,
}
impl Schedule {
    pub fn to_json(&self) -> J {
        json!({ "panel": { "guid": self.panel_guid, "tag": self.panel_tag }, "head": self.head, "rows": self.rows, "keys": self.keys, "total": self.total,
                "phases": { "A": self.phases[0], "B": self.phases[1], "C": self.phases[2] },
                "extra": { "head": self.xhead, "rows": self.xrows, "total": vec![""; self.xhead.len()] } })
    }
}
fn fix1(v: f64) -> String {
    if v.is_finite() { crate::js::to_fixed(crate::js::round(v * 10.0) / 10.0, 1) } else { String::new() }
}
fn fix2(v: f64) -> String {
    if v.is_finite() { crate::js::to_fixed(crate::js::round(v * 100.0) / 100.0, 2) } else { String::new() }
}
/// `panelSchedule(w, panelGuid, { units, t, check })`; `check` is `checkCircuits`' result when it is at hand
pub fn panel_schedule(check: &Check, panel_guid: &str, metric: bool, t: &dyn Fn(&str) -> String) -> Schedule {
    let feet = !metric;
    let mine: Vec<&CheckRow> = check.circuits.iter().filter(|c| c.c.panel == panel_guid).collect();
    let mut phases = [0.0f64; 3];
    for c in &mine {
        let src = if !c.c.phase.is_empty() {
            c.c.phase.clone()
        } else if c.c.poles == 3.0 {
            "ABC".into()
        } else {
            String::new()
        };
        let ph: Vec<char> = src.chars().filter(|p| matches!(p, 'A' | 'B' | 'C')).collect();
        for p in &ph {
            let i = (*p as usize) - ('A' as usize);
            phases[i] += c.watts / ph.len() as f64;
        }
    }
    let rows: Vec<Vec<String>> = mine
        .iter()
        .map(|c| {
            vec![
                c.c.number.clone(),
                c.c.name.clone(),
                if c.c.breaker_a != 0.0 && !c.c.breaker_a.is_nan() {
                    fix1(c.c.breaker_a).trim_end_matches(".0").to_string()
                } else {
                    String::new()
                },
                crate::js::num_str(c.c.poles),
                c.c.phase.clone(),
                crate::js::num_str(crate::js::round(c.volts)),
                c.devices.len().to_string(),
                crate::js::num_str(crate::js::round(c.watts)),
                fix1(c.amps),
                c.wire.clone(),
                if c.length_m != 0.0 && !c.length_m.is_nan() {
                    fix1(if feet { c.length_m / 0.3048 } else { c.length_m })
                } else {
                    String::new()
                },
                fix2(c.drop_pct.unwrap_or(f64::NAN)),
                t(&format!("elc.status.{}", c.status)),
            ]
        })
        .collect();
    let watts = mine.iter().fold(0.0, |s, c| s + c.watts);
    let xhead: Vec<String> = ["sets", "phasesize", "neutralsize", "earthsize", "kind"].iter().map(|k| t(&format!("elc.sch.{k}"))).collect();
    let xrows = mine
        .iter()
        .map(|c| {
            vec![
                crate::js::num_str(c.c.sets),
                c.c.size.clone(),
                c.c.neutral.as_ref().map(|x| x.size.clone()).unwrap_or_default(),
                c.c.earth.as_ref().map(|x| x.size.clone()).unwrap_or_default(),
                t(&format!("elc.mk.kind.{}", c.c.kind)),
            ]
        })
        .collect();
    let head = ["number", "name", "breaker", "poles", "phase", "volts", "devices", "load", "amps", "wire", "length", "drop", "status"]
        .iter()
        .map(|k| t(&format!("elc.sch.{k}{}", if *k == "length" && feet { ".ft" } else { "" })))
        .collect();
    let mut total = vec![t("model.sch.total"), mine.len().to_string()];
    total.extend(["", "", "", ""].map(String::from));
    total.push(mine.iter().map(|c| c.devices.len()).sum::<usize>().to_string());
    total.push(crate::js::num_str(crate::js::round(watts)));
    total.extend(["", "", "", "", ""].map(String::from));
    Schedule {
        panel_guid: panel_guid.to_string(),
        panel_tag: mine.first().map(|c| c.panel_tag.clone()).unwrap_or_default(),
        head,
        rows,
        keys: mine.iter().map(|c| c.c.guid.clone()).collect(),
        total,
        phases: [crate::js::round(phases[0]), crate::js::round(phases[1]), crate::js::round(phases[2])],
        xhead,
        xrows,
    }
}
fn csv_cell(v: &str) -> String {
    let mut s = v.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// `scheduleCsv(sch)`
pub fn schedule_csv(sch: &Schedule) -> String {
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut head = sch.head.clone();
    head.extend(sch.xhead.iter().cloned());
    lines.push(head);
    for (i, r) in sch.rows.iter().enumerate() {
        let mut r = r.clone();
        r.extend(sch.xrows.get(i).cloned().unwrap_or_default());
        lines.push(r);
    }
    let mut total = sch.total.clone();
    total.extend(vec![String::new(); sch.xhead.len()]);
    lines.push(total);
    let mut out = lines.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\n");
    out.push('\n');
    out
}
