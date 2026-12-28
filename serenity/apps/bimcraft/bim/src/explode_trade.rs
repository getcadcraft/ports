//! explode-trade.js and the pure parts of explode.js — the exploded view pulled apart by trade, and the spec that says how far.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, jarr_f, jnum, jobj, jstr, num, sval, truthy};

pub const TRADES: [&str; 6] = ["arch", "struct", "plumb", "hvac", "elec", "other"];
pub const MAX_PCT: f64 = 100.0;

fn cls_set(s: &str) -> HashSet<String> {
    s.split(' ').map(|c| format!("Ifc{c}")).collect()
}
struct Tables {
    fixed: Vec<(&'static str, HashSet<String>)>,
    by_system: Vec<(&'static str, String)>,
    general: HashSet<String>,
    slabs: HashSet<String>,
}
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| Tables {
        fixed: vec![
            ("arch", cls_set("Wall WallStandardCase WallElementedCase CurtainWall Door DoorStandardCase Window WindowStandardCase Covering Railing Stair StairFlight Ramp RampFlight Roof Chimney ShadingDevice Furniture FurnishingElement SystemFurnitureElement TransportElement GeographicElement")),
            ("struct", cls_set("Beam BeamStandardCase Column ColumnStandardCase Member MemberStandardCase Plate PlateStandardCase Footing Pile CaissonFoundation DeepFoundation ReinforcingBar ReinforcingMesh ReinforcingElement Tendon TendonAnchor TendonConduit ElementAssembly Fastener MechanicalFastener DiscreteAccessory BuildingElementComponent Bearing")),
            ("hvac", cls_set("DuctSegment DuctFitting DuctSilencer AirTerminal AirTerminalBox Damper")),
            ("elec", cls_set("CableCarrierSegment CableCarrierFitting CableSegment CableFitting LightFixture Lamp Outlet SwitchingDevice ElectricAppliance ElectricDistributionBoard ElectricDistributionPoint ElectricFlowStorageDevice ElectricGenerator ElectricMotor ElectricTimeControl Transformer JunctionBox ProtectiveDevice ProtectiveDeviceTrippingUnit SolarDevice CommunicationsAppliance AudioVisualAppliance MotorConnection Alarm")),
        ],
        by_system: [
            ("plumb", "PipeSegment PipeFitting SanitaryTerminal WasteTerminal StackTerminal Interceptor FireSuppressionTerminal"),
            ("hvac", "Fan AirToAirHeatRecovery Coil CooledBeam Chiller CoolingTower Humidifier SpaceHeater UnitaryEquipment Boiler HeatExchanger Compressor Condenser Evaporator EvaporativeCooler Burner EngineDrivenEquipment TubeBundle"),
            ("elec", "Sensor Controller Actuator UnitaryControlElement"),
            ("other", "Valve Pump Tank Filter FlowTerminal FlowSegment FlowFitting FlowController FlowMovingDevice FlowStorageDevice FlowTreatmentDevice EnergyConversionDevice DistributionElement DistributionFlowElement DistributionControlElement DistributionChamberElement FlowMeter FlowInstrument Chamber BuildingElementProxy VibrationIsolator"),
        ]
        .iter()
        .flat_map(|(t, s)| s.split(' ').map(move |c| (*t, format!("Ifc{c}"))))
        .collect(),
        general: cls_set("FlowTerminal FlowSegment FlowFitting FlowController FlowMovingDevice FlowStorageDevice FlowTreatmentDevice EnergyConversionDevice DistributionElement DistributionFlowElement DistributionControlElement BuildingElementProxy"),
        slabs: cls_set("Slab SlabStandardCase SlabElementedCase"),
    })
}

fn system_class(cls: &str) -> Option<&'static str> {
    tables().by_system.iter().find(|(_, c)| c == cls).map(|(t, _)| *t)
}
/// Whether the fixed table of a trade (`FIXED[trade]`) holds the class.
pub fn fixed_has(trade: &str, cls: &str) -> bool {
    tables().fixed.iter().any(|(t, set)| *t == trade && set.contains(cls))
}
/// `GENERAL.has(cls)`.
pub fn general_has(cls: &str) -> bool {
    tables().general.contains(cls)
}
/// `SLABS.has(cls)`.
pub fn slabs_has(cls: &str) -> bool {
    tables().slabs.contains(cls)
}
/// The class names of `SYSTEM_CLASS` and every `FIXED` set (the camel-case names `readTrades` matches an upper-case type name to).
pub fn camel_classes() -> Vec<String> {
    let t = tables();
    let mut v: Vec<String> = t.by_system.iter().map(|(_, c)| c.clone()).collect();
    for (_, set) in &t.fixed {
        v.extend(set.iter().cloned());
    }
    v
}
/// `bySystem(cls)`: whether a class takes its trade from its system.
pub fn by_system(cls: &str) -> bool {
    system_class(cls).is_some()
}

// ---- the words a system's name says (JS regexes with \b)
type Alt = (&'static str, bool, bool);
const HVAC: &[Alt] = &[
    ("heating", false, false),
    ("chilled", false, false),
    ("cooling", false, false),
    ("condenserwater", false, false),
    ("condenser water", false, false),
    ("refrig", false, false),
    ("hvac", false, false),
    ("aircondition", false, false),
    ("air condition", false, false),
    ("ventilat", false, false),
    ("exhaust", false, false),
    ("hydronic", false, false),
    ("supplyair", false, false),
    ("supply air", false, false),
    ("returnair", false, false),
    ("return air", false, false),
    ("outsideair", false, false),
    ("outside air", false, false),
    ("outdoorair", false, false),
    ("outdoor air", false, false),
    ("freshair", false, false),
    ("fresh air", false, false),
    ("extractair", false, false),
    ("extract air", false, false),
    ("duct", true, false),
    ("hhw", true, false),
    ("chw", true, false),
    ("cdw", true, false),
    ("steam", false, false),
];
const ELEC: &[Alt] = &[
    ("electric", false, false),
    ("lighting", false, false),
    ("power", true, true),
    ("data", true, true),
    ("telephone", false, false),
    ("telecom", false, false),
    ("communication", false, false),
    ("signal", false, false),
    ("firealarm", false, false),
    ("fire alarm", false, false),
    ("security", false, false),
    ("audio", false, false),
    ("television", false, false),
    ("earthing", true, false),
    ("lightning", false, false),
    ("conveyingcable", false, false),
    ("conveying cable", false, false),
    ("cable", false, false),
];
const PLUMB: &[Alt] = &[
    ("water", false, false),
    ("drain", false, false),
    ("sewage", false, false),
    ("sanitary", false, false),
    ("sewer", false, false),
    ("waste", false, false),
    ("storm", false, false),
    ("rain", false, false),
    ("vent", true, false),
    ("gas", true, true),
    ("oil", false, false),
    ("compressed", false, false),
    ("vacuum", false, false),
    ("sprinkler", false, false),
    ("fireprotect", false, false),
    ("fire protect", false, false),
    ("standpipe", false, false),
    ("plumbing", false, false),
    ("condensate", false, false),
    ("fuel", false, false),
    ("irrigation", false, false),
];
fn word(c: Option<char>) -> bool {
    c.is_some_and(|x| x.is_ascii_alphanumeric() || x == '_')
}
fn says(s: &str, alts: &[Alt]) -> bool {
    alts.iter().any(|(lit, lead, trail)| {
        let mut from = 0;
        while let Some(p) = s.get(from..).and_then(|t| t.find(lit)) {
            let at = from + p;
            let end = at + lit.len();
            let before = s.get(..at).and_then(|t| t.chars().next_back());
            let after = s.get(end..).and_then(|t| t.chars().next());
            if (!lead || !word(before)) && (!trail || !word(after)) {
                return true;
            }
            from = at + s.get(at..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8);
        }
        false
    })
}

/// `systemTrade(text)`: the trade a system's type / name says ('hvac' | 'plumb' | 'elec' | None).
pub fn system_trade(text: Option<&J>) -> Option<&'static str> {
    let t = if truthy(text) { sval(text) } else { String::new() };
    let mut s: String = t.to_lowercase().chars().map(|c| if c == '_' || c == '.' { ' ' } else { c }).collect();
    s = s.replace("domesticcoldwater", "domesticcoldwater water").replace("domestichotwater", "domestichotwater water");
    if s.trim_matches(cc_cad::js::is_ws).is_empty() {
        return None;
    }
    if says(&s, HVAC) {
        return Some("hvac");
    }
    if s.contains("firealarm") || s.contains("fire alarm") {
        return Some("elec");
    }
    if says(&s, PLUMB) {
        return Some("plumb");
    }
    if says(&s, ELEC) {
        return Some("elec");
    }
    None
}

/// `judgedClass(cls, typeCls)`: the class an element is judged as (None where `cls` is not text).
pub fn judged_class(cls: Option<&J>, type_cls: Option<&J>) -> Option<String> {
    let c = match cls {
        Some(J::String(s)) => Some(s.clone()),
        _ => None,
    };
    if truthy(type_cls) && c.as_ref().is_some_and(|x| tables().general.contains(x)) {
        let t = sval(type_cls);
        return Some(t.strip_suffix("Type").map_or(t.clone(), str::to_string));
    }
    c
}

fn discipline_of_ifc(cls: &str) -> Option<&'static str> {
    const D: [(&str, &str); 5] = [
        (
            "structure",
            "IfcBeam IfcBeamStandardCase IfcColumn IfcColumnStandardCase IfcMember IfcMemberStandardCase IfcSlab IfcSlabStandardCase IfcFooting IfcPile IfcPlate",
        ),
        ("mechanical", "IfcDuctSegment IfcDuctFitting IfcAirTerminal IfcFlowSegment IfcFlowFitting"),
        ("plumbing", "IfcPipeSegment IfcPipeFitting IfcValve IfcSanitaryTerminal IfcFlowController"),
        ("electrical", "IfcCableCarrierSegment IfcCableCarrierFitting IfcCableSegment IfcLightFixture IfcElectricAppliance"),
        ("architecture", "IfcWall IfcWallStandardCase IfcCovering IfcDoor IfcWindow IfcCurtainWall IfcRailing IfcStair IfcRamp"),
    ];
    D.iter().find(|(_, l)| l.split(' ').any(|c| c == cls)).map(|(d, _)| *d)
}

/// `tradeOf(element)`: one trade for every element (the trade of its parent, system or ports is returned as given).
pub fn trade_of(el: &J) -> J {
    let t = tables();
    let g = |k: &str| get(el, k);
    let cls = judged_class(g("cls"), g("typeCls"));
    let c = cls.as_deref();
    if truthy(g("roof")) || c == Some("IfcRoof") {
        return jstr("arch");
    }
    if c.is_some_and(|x| t.slabs.contains(x)) {
        let pre = if truthy(g("predefined")) { sval(g("predefined")) } else { String::new() };
        return jstr(if matches!(g("loadBearing"), Some(J::Bool(true))) || pre == "BASESLAB" { "struct" } else { "arch" });
    }
    if truthy(g("parent")) {
        return g("parent").cloned().unwrap_or(J::Null);
    }
    if let Some(x) = c {
        for (tr, set) in &t.fixed {
            if set.contains(x) {
                return jstr(tr);
            }
        }
    }
    if truthy(g("system")) {
        return g("system").cloned().unwrap_or(J::Null);
    }
    if truthy(g("connected")) {
        return g("connected").cloned().unwrap_or(J::Null);
    }
    if let Some(d) = c.and_then(system_class) {
        if d != "other" {
            return jstr(d);
        }
    }
    let from = c.and_then(discipline_of_ifc).and_then(|d| match d {
        "architecture" => Some("arch"),
        "structure" => Some("struct"),
        "plumbing" => Some("plumb"),
        "mechanical" => Some("hvac"),
        "electrical" => Some("elec"),
        _ => None,
    });
    match from {
        Some(f) if !c.is_some_and(|x| t.general.contains(x)) => jstr(f),
        _ => jstr("other"),
    }
}

/// `tradeOffsets(boxes, { dir, gap, off })` → (trade, [dx, dy, dz]) in the order the trades are stacked.
/// `boxes`: trade → (min, max) corners.
pub fn trade_offsets(boxes: &[(String, [f64; 3], [f64; 3])], dir: &str, gap: f64, off: &[String]) -> Vec<(String, [f64; 3])> {
    let has = |t: &str| boxes.iter().find(|b| b.0 == t);
    let shown: Vec<&str> = TRADES.iter().copied().filter(|t| has(t).is_some() && !off.iter().any(|o| o == t)).collect();
    let mut axis = 1usize;
    if dir == "side" {
        let (mut x0, mut x1, mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for b in boxes {
            x0 = js::min(x0, b.1[0]);
            x1 = js::max(x1, b.2[0]);
            z0 = js::min(z0, b.1[2]);
            z1 = js::max(z1, b.2[2]);
        }
        axis = if x1 - x0 >= z1 - z0 { 0 } else { 2 };
    }
    let mut out = Vec::new();
    let mut end: Option<f64> = None;
    for t in shown {
        let Some(b) = has(t) else { continue };
        let mut d = [0.0; 3];
        if let (Some(e), Some(slot)) = (end, d.get_mut(axis)) {
            *slot = e + gap - b.1.get(axis).copied().unwrap_or(f64::NAN);
        }
        end = Some(b.2.get(axis).copied().unwrap_or(f64::NAN) + d.get(axis).copied().unwrap_or(0.0));
        out.push((t.to_string(), d));
    }
    out
}

// ---- explode.js: the spec
/// explode.js `num(v, d)`
fn xnum(v: Option<&J>, d: f64) -> f64 {
    match v {
        Some(J::Number(n)) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(d),
        Some(J::String(s)) if !s.is_empty() => Some(num(v)).filter(|x| x.is_finite()).unwrap_or(d),
        Some(J::Bool(b)) => f64::from(u8::from(*b)),
        _ => d,
    }
}
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    js::max(a, js::min(b, v))
}

/// A normalised explode spec.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub pct: f64,
    pub gap: f64,
    pub walls: bool,
    pub services: bool,
    pub wall_out: f64,
    pub by: &'static str,
    pub dir: &'static str,
    pub off: Vec<&'static str>,
}
impl Spec {
    pub fn json(&self) -> J {
        jobj(vec![
            ("pct", jnum(self.pct)),
            ("gap", jnum(self.gap)),
            ("walls", J::Bool(self.walls)),
            ("services", J::Bool(self.services)),
            ("wallOut", jnum(self.wall_out)),
            ("by", jstr(self.by)),
            ("dir", jstr(self.dir)),
            ("off", J::Array(self.off.iter().map(|s| jstr(s)).collect())),
        ])
    }
}

/// `normSpec(x)`
pub fn norm_spec(x: Option<&J>) -> Spec {
    let o = x.filter(|v| matches!(v, J::Object(_) | J::Array(_)));
    let g = |k: &str| o.and_then(|v| get(v, k));
    let (gap, out) = (xnum(g("gap"), 3.0), xnum(g("wallOut"), 1.5));
    let off: Vec<&'static str> = TRADES
        .iter()
        .copied()
        .filter(|t| matches!(g("off"), Some(J::Array(a)) if a.iter().any(|e| matches!(e, J::String(s) if s == t))))
        .collect();
    Spec {
        pct: clamp(xnum(g("pct"), 0.0), 0.0, MAX_PCT),
        gap: clamp(gap, 0.1, 100.0),
        walls: matches!(g("walls"), Some(J::Bool(true))),
        services: matches!(g("services"), Some(J::Bool(true))),
        wall_out: clamp(out, 0.0, 100.0),
        by: if matches!(g("by"), Some(J::String(s)) if s == "trade") { "trade" } else { "storey" },
        dir: if matches!(g("dir"), Some(J::String(s)) if s == "side") { "side" } else { "up" },
        off,
    }
}

/// `encodeBy(spec)`: "trade up -" for a view pulled apart by trade, else ''.
pub fn encode_by(s: Option<&J>) -> String {
    let n = norm_spec(s);
    if n.by == "trade" {
        format!("trade {} {}", n.dir, if n.off.is_empty() { "-".to_string() } else { n.off.join(",") })
    } else {
        String::new()
    }
}

fn words(s: &str) -> Vec<&str> {
    // String(str ?? '').trim().split(/\s+/)
    let t = s.trim_matches(cc_cad::js::is_ws);
    if t.is_empty() {
        return vec![""];
    }
    t.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect()
}

/// `decodeBy(str)` → { by, dir, off } or None.
pub fn decode_by(text: Option<&J>) -> Option<J> {
    let s = sval(text);
    let a = words(&s);
    if a.len() != 3 || a.first() != Some(&"trade") || !matches!(a.get(1), Some(&"up") | Some(&"side")) {
        return None;
    }
    let off = J::Array(a.get(2)?.split(',').map(jstr).collect());
    let mut m = Map::new();
    m.insert("by".into(), jstr("trade"));
    m.insert("dir".into(), a.get(1).map_or(J::Null, |d| jstr(d)));
    m.insert("off".into(), off);
    let n = norm_spec(Some(&J::Object(m)));
    Some(jobj(vec![("by", jstr(n.by)), ("dir", jstr(n.dir)), ("off", J::Array(n.off.iter().map(|x| jstr(x)).collect()))]))
}

/// `encodeSpec(spec)`: "pct gap walls services wallOut".
pub fn encode_spec(s: Option<&J>) -> String {
    let n = norm_spec(s);
    [
        js::num_str(js::round(n.pct * 100.0) / 100.0),
        js::num_str(js::round(n.gap * 1000.0) / 1000.0),
        (if n.walls { "1" } else { "0" }).to_string(),
        (if n.services { "1" } else { "0" }).to_string(),
        js::num_str(js::round(n.wall_out * 1000.0) / 1000.0),
    ]
    .join(" ")
}

/// `decodeSpec(str)`
pub fn decode_spec(text: Option<&J>) -> Option<Spec> {
    let s = sval(text);
    let a = words(&s);
    if a.len() != 5 || !a.iter().all(|v| js::str_num(v).is_finite()) {
        return None;
    }
    let n: Vec<f64> = a.iter().map(|v| js::str_num(v)).collect();
    let at = |i: usize| n.get(i).copied().unwrap_or(f64::NAN);
    let spec = jobj(vec![
        ("pct", jnum(at(0))),
        ("gap", jnum(at(1))),
        ("walls", J::Bool(at(2) == 1.0)),
        ("services", J::Bool(at(3) == 1.0)),
        ("wallOut", jnum(at(4))),
    ]);
    Some(norm_spec(Some(&spec)))
}

/// `explodeOffset(step, part, topStep, spec)` → [dx, dy, dz] (`step` NaN = undefined).
pub fn explode_offset(step: f64, part: Option<&str>, top_step: f64, spec: Option<&J>) -> [f64; 3] {
    let s = norm_spec(spec);
    let f = s.pct / 100.0;
    if f == 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let k = if part == Some("roof") {
        top_step + 1.0
    } else if step.is_finite() {
        step
    } else {
        0.0
    };
    let dy = k * s.gap * f;
    let (mut dx, mut dz) = (0.0, 0.0);
    if let Some(p) = part.filter(|p| s.walls && !p.is_empty() && *p != "roof") {
        let d = s.wall_out * f;
        match p {
            "x-" => dx = -d,
            "x+" => dx = d,
            "z-" => dz = -d,
            "z+" => dz = d,
            _ => {}
        }
    }
    [dx, dy, dz]
}

fn same_key(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(x), J::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

/// `storeySteps(storeys)` → (id, step) in insertion order; the first storey at or above ground is step 0.
pub fn storey_steps(storeys: &[J]) -> Vec<(J, f64)> {
    let el = |x: &J| match get(x, "elevation") {
        None | Some(J::Null) => 0.0,
        v => num(v),
    };
    let mut s: Vec<&J> = storeys.iter().collect();
    s.sort_by(|a, b| js::sign_ord(el(a) - el(b)));
    let mut m: Vec<(J, f64)> = Vec::new();
    if s.is_empty() {
        return m;
    }
    let mut z = s.iter().position(|x| el(x) >= -0.01).unwrap_or(s.len().saturating_sub(1));
    if z >= s.len() {
        z = s.len().saturating_sub(1);
    }
    for (i, x) in s.iter().enumerate() {
        let id = get(x, "id").cloned().unwrap_or(J::Null);
        let v = i as f64 - z as f64;
        match m.iter_mut().find(|e| same_key(&e.0, &id)) {
            Some(e) => e.1 = v,
            None => m.push((id, v)),
        }
    }
    m
}

/// `topContentStep(steps, batches)`: the highest step holding something other than the roof.
pub fn top_content_step(steps: &[(J, f64)], batches: &[J]) -> f64 {
    let mut top: Option<f64> = None;
    for b in batches {
        if truthy(get(b, "space")) || matches!(get(b, "part"), Some(J::String(p)) if p == "roof") {
            continue;
        }
        let Some(st) = get(b, "storey") else { continue };
        if let Some((_, k)) = steps.iter().find(|e| same_key(&e.0, st)) {
            if top.is_none_or(|t| *k > t) {
                top = Some(*k);
            }
        }
    }
    top.unwrap_or_else(|| steps.iter().fold(0.0, |m, e| js::max(m, e.1)))
}

/// `defaultGap(storeys)`: the usual storey height in metres.
pub fn default_gap(storeys: &[J]) -> f64 {
    let mut e: Vec<f64> = storeys
        .iter()
        .filter_map(|x| match get(x, "elevation") {
            Some(J::Number(n)) => n.as_f64().filter(|v| v.is_finite()),
            _ => None,
        })
        .collect();
    e.sort_by(|a, b| js::sign_ord(a - b));
    let mut d: Vec<f64> = e.windows(2).map(|w| w[1] - w[0]).filter(|x| *x > 0.5).collect();
    if d.is_empty() {
        return 3.0;
    }
    d.sort_by(|a, b| js::sign_ord(a - b));
    let g = d.get(d.len() / 2).copied().unwrap_or(3.0);
    js::round(clamp(g, 1.0, 20.0) * 1000.0) / 1000.0
}

/// Helpers for the test dispatcher.
pub fn offsets_json(v: &[(String, [f64; 3])]) -> J {
    let mut m = Map::new();
    for (t, d) in v {
        m.insert(t.clone(), jarr_f(d));
    }
    J::Object(m)
}
