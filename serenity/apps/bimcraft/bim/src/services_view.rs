//! services-view.js — the Services view (MW.1704): which elements are building services, of which system, and in which
//! colour. No DOM (the JavaScript 0.17.0 `app/services-view.js`). `encodeServices` / `decodeServices` are
//! [`crate::services_row`].
//!
//! Ported: `isServiceClass`, `systemKey`, `standardColor`, `hexOf`, `readServices` (on the model's relations), `levelsOf`.
//! `readServices` reads `GetLineIDsWithType` as `Api::ids(type, false)`; the one thing the JavaScript does that a port
//! cannot copy is a throw on a system key like `pipe:constructor` (an Object.prototype member read as a system): that is
//! reported as [`ServicesErr::Prototype`].

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};

use crate::js::round;
use crate::wapi::{Api, JV, Line};

pub const NO_SYSTEM_COLOR: &str = "#9aa0a6";

/// `PIPE_SYSTEMS` then `DUCT_SYSTEMS` of mep-model.js with their plan colours: `(kind, key, rgb)`; the order is `ORDER`.
const SYSTEMS: [(&str, &str, [f64; 3]); 20] = [
    ("pipe", "cw", [0.10, 0.44, 0.76]),
    ("pipe", "hw", [0.88, 0.19, 0.19]),
    ("pipe", "hwr", [0.94, 0.55, 0.0]),
    ("pipe", "san", [0.55, 0.35, 0.17]),
    ("pipe", "vent", [0.53, 0.56, 0.59]),
    ("pipe", "storm", [0.05, 0.52, 0.60]),
    ("pipe", "chw", [0.23, 0.36, 0.86]),
    ("pipe", "hhw", [0.76, 0.15, 0.36]),
    ("pipe", "gas", [0.98, 0.69, 0.02]),
    ("pipe", "fire", [0.85, 0.28, 0.06]),
    ("pipe", "refl", [0.18, 0.62, 0.35]),
    ("pipe", "refg", [0.42, 0.75, 0.88]),
    ("pipe", "cond", [0.45, 0.48, 0.52]),
    ("pipe", "cdw", [0.90, 0.50, 0.10]),
    ("duct", "supply", [0.11, 0.49, 0.84]),
    ("duct", "return", [0.22, 0.70, 0.29]),
    ("duct", "exhaust", [0.96, 0.62, 0.0]),
    ("duct", "outside", [0.08, 0.67, 0.75]),
    ("duct", "tray", [0.93, 0.55, 0.12]),
    ("duct", "conduit", [0.80, 0.62, 0.10]),
];

/// What the JavaScript throws on: `PIPE_SYSTEMS[k]` is a function (a member of Object.prototype), whose `.rgb` is undefined.
#[derive(Clone, Debug, PartialEq)]
pub enum ServicesErr {
    Prototype,
}

const PROTO: [&str; 12] = [
    "constructor",
    "toString",
    "valueOf",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// `isServiceClass(cls)`.
pub fn is_service_class(cls: &str) -> bool {
    const PREFIX: [&str; 12] = [
        "IfcPipe",
        "IfcDuct",
        "IfcCableCarrier",
        "IfcCable",
        "IfcFlow",
        "IfcValve",
        "IfcPump",
        "IfcFan",
        "IfcBoiler",
        "IfcChiller",
        "IfcTank",
        "IfcSensor",
    ];
    const MORE: [&str; 12] = [
        "IfcDamper",
        "IfcFilter",
        "IfcUnitaryEquipment",
        "IfcAirTerminal",
        "IfcAirTerminalBox",
        "IfcSpaceHeater",
        "IfcSanitaryTerminal",
        "IfcWasteTerminal",
        "IfcLightFixture",
        "IfcLamp",
        "IfcOutlet",
        "IfcSwitchingDevice",
    ];
    PREFIX.iter().any(|p| cls.starts_with(p))
        || cls.starts_with("IfcController")
        || cls.starts_with("IfcElectricDistribution")
        || MORE.contains(&cls)
}

/// `hexOf(rgb)`: '#rrggbb' (each channel `Math.round(c * 255)` clamped to 0..255).
pub fn hex_of(rgb: [f64; 3]) -> String {
    let mut s = String::from("#");
    for c in rgb {
        let v = round(c * 255.0).clamp(0.0, 255.0) as u32;
        s.push_str(&format!("{v:02x}"));
    }
    s
}

/// `stdOf(key)`: the plan colour of a system key ('pipe:cw'), None for an unknown one; Err where the JS throws.
fn std_of(key: Option<&str>) -> Result<Option<String>, ServicesErr> {
    let k = key.unwrap_or("");
    let mut parts = k.split(':');
    let kind = parts.next().unwrap_or("");
    let name = parts.next();
    let Some(name) = name else { return Ok(None) };
    if kind != "pipe" && kind != "duct" {
        return Ok(None);
    }
    if PROTO.contains(&name) {
        return Err(ServicesErr::Prototype);
    }
    Ok(SYSTEMS.iter().find(|(kd, kk, _)| *kd == kind && *kk == name).map(|(_, _, rgb)| hex_of(*rgb)))
}

fn by_type(t: &str) -> Option<&'static str> {
    Some(match t {
        "DOMESTICCOLDWATER" | "WATERSUPPLY" => "pipe:cw",
        "DOMESTICHOTWATER" => "pipe:hw",
        "SEWAGE" | "WASTEWATER" => "pipe:san",
        "DRAINAGE" | "CONDENSATE" => "pipe:cond",
        "VENT" => "pipe:vent",
        "STORMWATER" | "RAINWATER" => "pipe:storm",
        "CHILLEDWATER" => "pipe:chw",
        "HEATING" => "pipe:hhw",
        "GAS" => "pipe:gas",
        "FIREPROTECTION" => "pipe:fire",
        "REFRIGERATION" => "pipe:refl",
        "CONDENSERWATER" => "pipe:cdw",
        "AIRCONDITIONING" | "VENTILATION" => "duct:supply",
        "EXHAUST" => "duct:exhaust",
        "ELECTRICAL" | "ELECTRICALSYSTEM" | "POWERGENERATION" => "duct:tray",
        "LIGHTING" | "DATA" => "duct:conduit",
        _ => return None,
    })
}

/// `s` holds `a` + optional space + `b` (`/a ?b/`).
fn spaced(s: &str, a: &str, b: &str) -> bool {
    s.contains(&format!("{a}{b}")) || s.contains(&format!("{a} {b}"))
}

/// `\bgas\b`
fn word_gas(s: &str) -> bool {
    let cs: Vec<char> = s.chars().collect();
    let w = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i + 3 <= cs.len() {
        if cs[i..i + 3] == ['g', 'a', 's'] && (i == 0 || !w(cs[i - 1])) && (i + 3 == cs.len() || !w(cs[i + 3])) {
            return true;
        }
        i += 1;
    }
    false
}

fn by_words(words: &str) -> Option<&'static str> {
    let s = words.replace(['_', '.'], " ").to_lowercase();
    let any = |l: &[&str]| l.iter().any(|k| s.contains(k));
    if any(&["sprinkler"]) || spaced(&s, "fire", "protect") {
        return Some("pipe:fire");
    }
    if s.contains("chilled") {
        return Some("pipe:chw");
    }
    if s.contains("heating") {
        return Some("pipe:hhw");
    }
    if spaced(&s, "hot", "water") {
        return Some("pipe:hw");
    }
    if spaced(&s, "cold", "water") {
        return Some("pipe:cw");
    }
    if any(&["sanit", "sewage", "waste", "soil"]) {
        return Some("pipe:san");
    }
    if any(&["storm", "rain"]) {
        return Some("pipe:storm");
    }
    if word_gas(&s) {
        return Some("pipe:gas");
    }
    if s.contains("refrig") {
        return Some("pipe:refl");
    }
    if any(&["exhaust", "extract"]) {
        return Some("duct:exhaust");
    }
    if spaced(&s, "return", "air") {
        return Some("duct:return");
    }
    if spaced(&s, "outside", "air") || spaced(&s, "outdoor", "air") || spaced(&s, "fresh", "air") {
        return Some("duct:outside");
    }
    if spaced(&s, "supply", "air") || s.contains("ventilat") {
        return Some("duct:supply");
    }
    if any(&["cable", "tray"]) {
        return Some("duct:tray");
    }
    if any(&["electric", "power", "lighting", "circuit"]) {
        return Some("duct:conduit");
    }
    None
}

/// `systemKey(key, predefined, name)`: the system key a system counts as: its own key, else what its type says, else what its
/// name says.
pub fn system_key(key: Option<&str>, predefined: Option<&str>, name: Option<&str>) -> Result<Option<String>, ServicesErr> {
    if std_of(key)?.is_some() {
        return Ok(key.map(str::to_string));
    }
    let words = name.unwrap_or("");
    let typed = by_type(&predefined.unwrap_or("").to_uppercase());
    if let Some(t) = typed {
        let wl = words.to_lowercase();
        let dir = ["exhaust", "extract", "return", "outside", "outdoor", "fresh"].iter().any(|k| wl.contains(k));
        if !(t == "duct:supply" && dir) {
            return Ok(Some(t.to_string()));
        }
    }
    Ok(by_words(words).or(typed).map(str::to_string))
}

/// `standardColor(key, predefined, name)`.
pub fn standard_color(key: Option<&str>, predefined: Option<&str>, name: Option<&str>) -> Result<Option<String>, ServicesErr> {
    let k = system_key(key, predefined, name)?;
    std_of(k.as_deref())
}

/// A system record: `{ id, name, color, custom, order }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemRec {
    pub id: Id,
    pub name: String,
    pub color: String,
    pub custom: bool,
    pub order: usize,
}

/// What `readServices` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Services {
    /// key (keyBase + element id) → the system record (index into `systems`), None = no system
    pub items: Vec<(f64, Option<SystemRec>)>,
    pub systems: Vec<SystemRec>,
}

/// `txt(x)`: `String(ref(x) ?? '')` without a leading or trailing '.'.
fn txt(v: Option<&JV>) -> String {
    let s = match v {
        None | Some(JV::Null) | Some(JV::Derived) => String::new(),
        Some(x) => match x.val() {
            crate::wapi::P::Null | crate::wapi::P::Undef => String::new(),
            p => p.string(),
        },
    };
    let s = s.strip_prefix('.').unwrap_or(&s);
    s.strip_suffix('.').unwrap_or(s).to_string()
}

/// `String(ref(x) ?? '')`.
fn ref_text(v: Option<&JV>) -> String {
    match v {
        None | Some(JV::Null) | Some(JV::Derived) => String::new(),
        Some(x) => match x.val() {
            crate::wapi::P::Null | crate::wapi::P::Undef => String::new(),
            p => p.string(),
        },
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn ci_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn order_of(key: Option<&str>) -> usize {
    match key {
        Some(k) => SYSTEMS.iter().position(|(kd, kk, _)| format!("{kd}:{kk}") == k).unwrap_or(SYSTEMS.len()),
        None => SYSTEMS.len(),
    }
}

fn first(list: Option<&Vec<SystemRec>>) -> Option<SystemRec> {
    let l = list?;
    let mut v: Vec<&SystemRec> = l.iter().collect();
    v.sort_by(|a, b| {
        a.order
            .cmp(&b.order)
            .then_with(|| crate::js::locale_cmp_plain(&a.name, &b.name))
            .then_with(|| a.id.partial_cmp(&b.id).unwrap_or(std::cmp::Ordering::Equal))
    });
    v.first().map(|r| (*r).clone())
}

fn is_run(cls: &str) -> bool {
    matches!(
        cls,
        "IfcPipeSegment"
            | "IfcPipeFitting"
            | "IfcDuctSegment"
            | "IfcDuctFitting"
            | "IfcCableSegment"
            | "IfcCableFitting"
            | "IfcCableCarrierSegment"
            | "IfcCableCarrierFitting"
            | "IfcFlowSegment"
            | "IfcFlowFitting"
    )
}

/// `readServices(api, WebIFC, modelID, classOf, keyBase, trades)`: `class_of` is the model's Map(expressID → class) in its
/// order, `trades` the explode-trade.js `readTrades` result of the same model (key → trade).
pub fn read_services(
    api: &Api,
    class_of: &[(Id, String)],
    key_base: f64,
    trades: Option<&HashMap<u64, String>>,
) -> Result<Services, ServicesErr> {
    let get = |id: Id| -> Option<Line> { api.line(id).ok().flatten() };
    let each = |up: &str| -> Vec<Line> { api.ids(up, false).into_iter().filter_map(get).collect() };
    let class_name = |id: Id| -> String { get(id).map(|l| l.up.to_string()).unwrap_or_default() };
    // who is in which group
    let mut group_order: Vec<Id> = Vec::new();
    let mut groups: HashMap<u64, Vec<Id>> = HashMap::new();
    for r in each("IFCRELASSIGNSTOGROUP") {
        let Some(g) = r.a("RelatingGroup").href() else { continue };
        if !groups.contains_key(&id_key(g)) {
            group_order.push(g);
        }
        let list = groups.entry(id_key(g)).or_default();
        list.extend(r.a("RelatedObjects").hrefs());
    }
    // our own set on a group
    let mut own: HashMap<u64, HashMap<String, String>> = HashMap::new();
    for r in each("IFCRELDEFINESBYPROPERTIES") {
        let objs: Vec<Id> = r.a("RelatedObjects").hrefs().into_iter().filter(|id| groups.contains_key(&id_key(*id))).collect();
        if objs.is_empty() {
            continue;
        }
        let d = r.a("RelatingPropertyDefinition").href().and_then(get);
        let Some(d) = d else { continue };
        if txt(d.get("Name")) != "CadCraft_MepSystem" {
            continue;
        }
        let mut rec: HashMap<String, String> = HashMap::new();
        for h in d.a("HasProperties").hrefs() {
            if let Some(p) = get(h) {
                rec.insert(txt(p.get("Name")), ref_text(p.get("NominalValue")));
            }
        }
        for id in objs {
            own.insert(id_key(id), rec.clone());
        }
    }
    let mut systems: HashMap<u64, SystemRec> = HashMap::new();
    for gid in &group_order {
        let cls = class_name(*gid);
        let mine = own.get(&id_key(*gid));
        let sure = ["IFCDISTRIBUTIONSYSTEM", "IFCDISTRIBUTIONCIRCUIT", "IFCELECTRICALCIRCUIT"].iter().any(|c| ci_eq(&cls, c));
        let plain = ci_eq(&cls, "IFCSYSTEM");
        if mine.is_none() && !sure && !plain {
            continue;
        }
        let g = get(*gid);
        let gv = |n: &str| g.as_ref().map(|l| txt(l.get(n))).unwrap_or_default();
        let said = gv("PredefinedType");
        let label = if !gv("Name").is_empty() {
            gv("Name")
        } else if !gv("LongName").is_empty() {
            gv("LongName")
        } else {
            gv("ObjectType")
        };
        let m_label = mine.and_then(|m| m.get("Label")).filter(|s| !s.is_empty());
        let m_key = mine.and_then(|m| m.get("Key")).map(String::as_str);
        let predefined = if !said.is_empty() && said != "NOTDEFINED" && said != "USERDEFINED" { said } else { gv("ObjectType") };
        let words = m_label.cloned().unwrap_or_else(|| label.clone());
        let key = system_key(m_key, Some(&predefined), Some(&words))?;
        if mine.is_none() && plain && key.is_none() {
            continue;
        }
        let m_color = mine.and_then(|m| m.get("Color")).map(String::as_str).unwrap_or("");
        let custom = is_hex_color(m_color);
        let color = if custom {
            m_color.to_lowercase()
        } else {
            match std_of(key.as_deref())? {
                Some(c) => c,
                None => {
                    if cls.to_lowercase().contains("electric") {
                        std_of(Some("duct:conduit"))?.unwrap_or_default()
                    } else {
                        "#7a6ff0".to_string()
                    }
                }
            }
        };
        let name = if !label.is_empty() {
            label.clone()
        } else if let Some(l) = m_label {
            l.clone()
        } else {
            format!("#{}", crate::js::num_str(*gid))
        };
        systems.insert(id_key(*gid), SystemRec { id: *gid, name, color, custom, order: order_of(key.as_deref()) });
    }
    let mut assigned: HashMap<u64, Vec<SystemRec>> = HashMap::new();
    for gid in &group_order {
        if let Some(rec) = systems.get(&id_key(*gid)) {
            for m in groups.get(&id_key(*gid)).map(|v| v.as_slice()).unwrap_or(&[]) {
                assigned.entry(id_key(*m)).or_default().push(rec.clone());
            }
        }
    }
    // ports and what they join
    let mut owner_order: Vec<Id> = Vec::new();
    let mut owner: HashMap<u64, Id> = HashMap::new();
    let mut set_owner = |port: Id, el: Id, owner: &mut HashMap<u64, Id>, order: &mut Vec<Id>| {
        if !owner.contains_key(&id_key(port)) {
            order.push(port);
        }
        owner.insert(id_key(port), el);
    };
    for r in each("IFCRELCONNECTSPORTTOELEMENT") {
        if let (Some(p), Some(e)) = (r.a("RelatingPort").href(), r.a("RelatedElement").href()) {
            set_owner(p, e, &mut owner, &mut owner_order);
        }
    }
    for r in each("IFCRELNESTS") {
        let Some(up) = r.a("RelatingObject").href() else { continue };
        for h in r.a("RelatedObjects").hrefs() {
            if class_name(h).eq_ignore_ascii_case("ifcdistributionport") {
                set_owner(h, up, &mut owner, &mut owner_order);
            }
        }
    }
    let ported: std::collections::HashSet<u64> = owner.values().map(|e| id_key(*e)).collect();
    let mut joined: HashMap<u64, Vec<SystemRec>> = HashMap::new();
    let mut lead = |from: Id, port: Id, joined: &mut HashMap<u64, Vec<SystemRec>>| {
        let Some(el) = owner.get(&id_key(from)) else { return };
        let other = owner.get(&id_key(port));
        let mut recs: Vec<SystemRec> = Vec::new();
        if let Some(o) = other {
            if let Some(a) = assigned.get(&id_key(*o)) {
                recs.extend(a.iter().cloned());
            }
        }
        if let Some(a) = assigned.get(&id_key(port)) {
            recs.extend(a.iter().cloned());
        }
        if !recs.is_empty() {
            joined.entry(id_key(*el)).or_default().extend(recs);
        }
    };
    for r in each("IFCRELCONNECTSPORTS") {
        if let (Some(a), Some(b)) = (r.a("RelatingPort").href(), r.a("RelatedPort").href()) {
            lead(a, b, &mut joined);
            lead(b, a, &mut joined);
        }
    }
    let mut port_own: HashMap<u64, Vec<SystemRec>> = HashMap::new();
    for port in &owner_order {
        let Some(el) = owner.get(&id_key(*port)) else { continue };
        if let Some(a) = assigned.get(&id_key(*port)) {
            port_own.entry(id_key(*el)).or_default().extend(a.iter().cloned());
        }
    }
    let mut items: Vec<(f64, Option<SystemRec>)> = Vec::new();
    let mut used: Vec<SystemRec> = Vec::new();
    for (id, cls) in class_of {
        if cls == "IfcSpace" {
            continue;
        }
        let trade_ok = trades.and_then(|t| t.get(&id_key(key_base + id))).is_some_and(|t| matches!(t.as_str(), "plumb" | "hvac" | "elec"));
        if !(is_service_class(cls) || assigned.contains_key(&id_key(*id)) || ported.contains(&id_key(*id)) || trade_ok) {
            continue;
        }
        let a = first(assigned.get(&id_key(*id)));
        let j = first(joined.get(&id_key(*id)));
        let p = first(port_own.get(&id_key(*id)));
        let rec = if is_run(cls) { a.or(j).or(p) } else { j.or(a).or(p) };
        let k = key_base + id;
        match items.iter_mut().find(|(x, _)| *x == k) {
            Some(slot) => slot.1 = rec.clone(),
            None => items.push((k, rec.clone())),
        }
        if let Some(r) = rec {
            if !used.iter().any(|u| u.id == r.id) {
                used.push(r);
            }
        }
    }
    Ok(Services { items, systems: used })
}

/// A model's storeys for `levelsOf`: `{ mi, unit, z, storeys: [{ id, name, elevation, guid }] }`.
#[derive(Clone, Debug)]
pub struct ModelStoreys {
    pub mi: f64,
    pub unit: Option<f64>,
    pub z: Option<f64>,
    pub storeys: Vec<Storey>,
}
#[derive(Clone, Debug)]
pub struct Storey {
    pub id: Id,
    pub name: String,
    pub elevation: Option<f64>,
    pub guid: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LevelItem {
    pub mi: f64,
    pub id: Id,
    pub name: String,
    pub guid: String,
    pub z: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub z: f64,
    pub list: Vec<LevelItem>,
    pub name: String,
}

/// `levelsOf(models)`: storeys of all models by height (within 250 mm = one level), lowest first.
pub fn levels_of(models: &[ModelStoreys]) -> Vec<Level> {
    let mut all: Vec<LevelItem> = Vec::new();
    for m in models {
        for s in &m.storeys {
            let el = s.elevation.filter(|e| *e != 0.0).unwrap_or(0.0);
            let unit = m.unit.filter(|u| *u != 0.0).unwrap_or(1.0);
            let z = el * unit + m.z.filter(|z| *z != 0.0).unwrap_or(0.0);
            all.push(LevelItem { mi: m.mi, id: s.id, name: s.name.clone(), guid: s.guid.clone().unwrap_or_default(), z });
        }
    }
    all.sort_by(|a, b| crate::js::sign_ord(a.z - b.z).then_with(|| crate::js::sign_ord(a.mi - b.mi)));
    let mut out: Vec<Level> = Vec::new();
    for s in all {
        match out.last_mut() {
            Some(last) if s.z - last.z <= 0.25 && !last.list.iter().any(|x| x.mi == s.mi) => last.list.push(s),
            _ => out.push(Level { z: s.z, list: vec![s], name: String::new() }),
        }
    }
    for l in &mut out {
        let mut names: Vec<&str> = Vec::new();
        for s in &l.list {
            if !names.contains(&s.name.as_str()) {
                names.push(&s.name);
            }
        }
        l.name = names.join(" / ");
    }
    out
}
