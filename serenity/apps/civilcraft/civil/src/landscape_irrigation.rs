//! landscape/irrigation.js (0.17.0): the Landscape workspace's irrigation design aid. No DOM. A CALCULATION AID, NOT A
//! STAMPED DESIGN. Internally SI: metres, kPa, L/min; positions are project coordinates (converted with
//! [`unit_m`]). The generic head catalog, the pipe sizes, Hazen-Williams losses, Christiansen's outlet factor,
//! precipitation rates, the head reader (a maker's row needs a recorded grant), the project cleaner, the zone and
//! mainline analysis, the bill of materials and the head-to-head coverage check.
//!
//! Deviations: a head row whose `key` is not a text keeps the text of the value as its key (JS keeps the number, or
//! `undefined` when the key is missing: here `"undefined"`); `coverage` ends its grid-widening loop when
//! the cell is not a positive number (the JS would not return).

use std::sync::Mutex;

use serde_json::{Map, Value};

use crate::js::{self, fin, hypot, pow};

/// kPa per metre of water.
pub const G: f64 = 9.80665;
pub const KPA_PER_PSI: f64 = 6.894757;
pub const LMIN_PER_GPM: f64 = 3.785412;
/// A US survey foot in metres (CivilCraft's feet).
const FT_M: f64 = 1200.0 / 3937.0;

/// `unitM(units)` (landscape/planting.js): metres per project unit.
pub fn unit_m(units: &str) -> f64 {
    if units == "m" { 1.0 } else { FT_M }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pressure {
    pub min: f64,
    pub nominal: f64,
    pub max: f64,
}

/// One row of the head catalog.
#[derive(Clone, Debug)]
pub struct HeadType {
    pub key: String,
    pub kind: String,
    pub name: String,
    pub radius: f64,
    pub flow: Option<f64>,
    pub pr: Option<f64>,
    pub pressure: Pressure,
    pub arcs: Vec<f64>,
    /// absent (undefined) on the generic heads that are not adjustable
    pub adjustable: Option<bool>,
    pub nozzle_mm: Option<f64>,
    /// `{ kind: 'generic' | 'maker' | 'open' | 'own', ... }`
    pub source: Value,
}

impl HeadType {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("key".into(), self.key.clone().into());
        m.insert("kind".into(), self.kind.clone().into());
        m.insert("name".into(), self.name.clone().into());
        m.insert("radius".into(), js::jnum(self.radius));
        if let Some(f) = self.flow {
            m.insert("flow".into(), js::jnum(f));
        }
        if let Some(p) = self.pr {
            m.insert("pr".into(), js::jnum(p));
        }
        m.insert(
            "pressure".into(),
            crate::jo! { "min" => self.pressure.min, "nominal" => self.pressure.nominal, "max" => self.pressure.max },
        );
        m.insert("arcs".into(), Value::Array(self.arcs.iter().map(|a| js::jnum(*a)).collect()));
        if let Some(a) = self.adjustable {
            m.insert("adjustable".into(), a.into());
        }
        if let Some(n) = self.nozzle_mm {
            m.insert("nozzleMm".into(), js::jnum(n));
        }
        m.insert("source".into(), self.source.clone());
        Value::Object(m)
    }
}

#[allow(clippy::too_many_arguments)]
fn gh(
    key: &str,
    kind: &str,
    name: &str,
    radius: f64,
    pr: Option<f64>,
    flow: Option<f64>,
    p: (f64, f64, f64),
    arcs: &[f64],
    adjustable: bool,
) -> HeadType {
    HeadType {
        key: key.into(),
        kind: kind.into(),
        name: name.into(),
        radius,
        flow,
        pr,
        pressure: Pressure { min: p.0, nominal: p.1, max: p.2 },
        arcs: arcs.to_vec(),
        adjustable: if adjustable { Some(true) } else { None },
        nozzle_mm: None,
        source: crate::jo! { "kind" => "generic", "note" => "CadCraft generic head (CC0)" },
    }
}

/// `GENERIC_HEADS`: heads written by CadCraft (CC0), flows worked out from a design precipitation rate.
pub fn generic_heads() -> Vec<HeadType> {
    let a4 = [90.0, 180.0, 270.0, 360.0];
    vec![
        gh("spray-3", "spray", "Generic fixed spray, 3 m", 3.0, Some(40.0), None, (140.0, 205.0, 310.0), &a4, false),
        gh("spray-4.5", "spray", "Generic fixed spray, 4.5 m", 4.5, Some(40.0), None, (140.0, 205.0, 310.0), &a4, false),
        gh("rotary-5", "rotary", "Generic rotary nozzle, 5 m", 5.0, Some(10.0), None, (205.0, 275.0, 380.0), &a4, true),
        gh("rotor-9", "rotor", "Generic gear rotor, 9 m", 9.0, Some(13.0), None, (240.0, 310.0, 450.0), &a4, true),
        gh("rotor-14", "rotor", "Generic gear rotor, 14 m", 14.0, Some(13.0), None, (280.0, 380.0, 520.0), &a4, true),
        gh("bubbler", "bubbler", "Generic bubbler", 0.5, None, Some(1.9), (100.0, 205.0, 410.0), &[360.0], false),
        gh("microspray", "microspray", "Generic micro-spray", 1.5, None, Some(0.5), (100.0, 140.0, 250.0), &[90.0, 180.0, 360.0], false),
        gh("emitter-4", "emitter", "Generic point emitter, 4 L/h", 0.2, None, Some(4.0 / 60.0), (70.0, 140.0, 350.0), &[360.0], false),
    ]
}

/// A pipe size: inside diameter in metres.
#[derive(Clone, Debug)]
pub struct PipeSize {
    pub key: String,
    pub label: String,
    pub id: f64,
    pub system: &'static str,
}

/// `PIPE_SIZES`: inside diameters from the standard outside diameters and the dimension ratio (ID = OD - 2 OD / SDR).
pub fn pipe_sizes() -> Vec<PipeSize> {
    let ips: [(&str, f64); 9] = [
        ("1/2", 0.84),
        ("3/4", 1.05),
        ("1", 1.315),
        ("1-1/4", 1.66),
        ("1-1/2", 1.9),
        ("2", 2.375),
        ("2-1/2", 2.875),
        ("3", 3.5),
        ("4", 4.5),
    ];
    let metric = [16.0, 20.0, 25.0, 32.0, 40.0, 50.0, 63.0, 75.0, 90.0, 110.0];
    let mut v = Vec::new();
    for (n, od) in ips {
        let sdr = if n == "1/2" { 13.5 } else { 21.0 };
        v.push(PipeSize {
            key: format!("ips-{n}"),
            label: format!("{n}\" PVC SDR {}", js::num_to_string(sdr)),
            id: (od - (2.0 * od) / sdr) * 0.0254,
            system: "ft",
        });
    }
    for od in metric {
        v.push(PipeSize {
            key: format!("pe-{}", js::num_to_string(od)),
            label: format!("{} mm PE SDR 11", js::num_to_string(od)),
            id: (od - (2.0 * od) / 11.0) / 1000.0,
            system: "m",
        });
    }
    v
}

/// `sizeOf(key)`: the pipe size with that key.
pub fn size_of(key: &str) -> Option<PipeSize> {
    pipe_sizes().into_iter().find(|s| s.key == key)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub c: f64,
    pub v_max: f64,
    pub valve_loss: f64,
    pub weekly: f64,
    pub join_tol: f64,
}
/// `DEFAULT_SETTINGS`.
pub const DEFAULT_SETTINGS: Settings = Settings { c: 150.0, v_max: 1.5, valve_loss: 20.0, weekly: 25.0, join_tol: 0.05 };

#[derive(Clone, Debug)]
pub struct Supply {
    pub x: f64,
    pub y: f64,
    pub pressure: f64,
    pub flow: f64,
    pub loss: f64,
}
#[derive(Clone, Debug)]
pub struct Head {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub type_: String,
    pub arc: f64,
    pub rot: f64,
    pub radius: Option<f64>,
}
#[derive(Clone, Debug)]
pub struct Pipe {
    pub id: String,
    pub main: bool,
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub size: String,
}
#[derive(Clone, Debug)]
pub struct Valve {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub name: String,
}
#[derive(Clone, Debug)]
pub struct Drip {
    pub id: String,
    pub pts: Vec<(f64, f64)>,
    pub q: f64,
    pub spacing: f64,
    pub size: String,
}
#[derive(Clone, Debug)]
pub struct Irrigation {
    pub supply: Option<Supply>,
    pub heads: Vec<Head>,
    pub pipes: Vec<Pipe>,
    pub valves: Vec<Valve>,
    pub drips: Vec<Drip>,
    pub catalog: Vec<HeadType>,
    pub settings: Settings,
}

fn num(x: f64) -> Value {
    js::jnum(x)
}
fn xy_json(p: (f64, f64)) -> Value {
    crate::jo! { "x" => p.0, "y" => p.1 }
}
impl Head {
    pub fn to_json(&self) -> Value {
        let mut m = crate::js::Obj::new()
            .set("id", &self.id)
            .set("x", self.x)
            .set("y", self.y)
            .set("type", &self.type_)
            .set("arc", self.arc)
            .set("rot", self.rot);
        m.put("radius", self.radius);
        m.done()
    }
}
impl Pipe {
    pub fn to_json(&self) -> Value {
        crate::jo! { "id" => self.id, "kind" => (if self.main { "main" } else { "lateral" }), "a" => xy_json(self.a), "b" => xy_json(self.b), "size" => self.size }
    }
}
impl Valve {
    pub fn to_json(&self) -> Value {
        crate::jo! { "id" => self.id, "x" => self.x, "y" => self.y, "name" => self.name }
    }
}
impl Drip {
    pub fn to_json(&self) -> Value {
        crate::jo! { "id" => self.id, "pts" => Value::Array(self.pts.iter().map(|p| xy_json(*p)).collect()), "q" => self.q, "spacing" => self.spacing, "size" => self.size }
    }
}
impl Settings {
    pub fn to_json(&self) -> Value {
        crate::jo! { "C" => self.c, "vMax" => self.v_max, "valveLoss" => self.valve_loss, "weekly" => self.weekly, "joinTol" => self.join_tol }
    }
}
impl Irrigation {
    pub fn to_json(&self) -> Value {
        let supply = match &self.supply {
            Some(s) => crate::jo! { "x" => s.x, "y" => s.y, "pressure" => s.pressure, "flow" => s.flow, "loss" => s.loss },
            None => Value::Null,
        };
        crate::jo! {
            "supply" => supply,
            "heads" => Value::Array(self.heads.iter().map(Head::to_json).collect()),
            "pipes" => Value::Array(self.pipes.iter().map(Pipe::to_json).collect()),
            "valves" => Value::Array(self.valves.iter().map(Valve::to_json).collect()),
            "drips" => Value::Array(self.drips.iter().map(Drip::to_json).collect()),
            "catalog" => Value::Array(self.catalog.iter().map(HeadType::to_json).collect()),
            "settings" => self.settings.to_json(),
        }
    }
}

// ---- helpers over untrusted values ----

/// `str(v, n)`: `String(v ?? '')` with control characters turned to spaces, cut to `n` UTF-16 units.
fn str_n(v: Option<&Value>, n: i64) -> String {
    js::slice16_range(&js::strip_controls(&js::string_or_empty(v), " "), 0, Some(n))
}
/// `XY(q)`: a point with finite coordinates below 1e9.
fn xy(q: Option<&Value>) -> Option<(f64, f64)> {
    let q = q?;
    let (x, y) = (fin(q.get("x"))?, fin(q.get("y"))?);
    if x.abs() < 1e9 && y.abs() < 1e9 { Some((x, y)) } else { None }
}
/// `ID(v, 'i')`: `i` and 1 to 16 digits.
fn id_i(v: Option<&Value>) -> Option<String> {
    let s = match v {
        None => "undefined".to_string(),
        Some(x) => js::to_js_string(x),
    };
    let d = s.strip_prefix('i')?;
    if (1..=16).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()) { Some(s) } else { None }
}
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}
fn key_ok(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn truthy_str(v: Option<&Value>) -> bool {
    js::as_str(v).is_some_and(|s| !s.is_empty())
}

// ---- the hydraulics ----

/// `hazenWilliams({ Q (L/min), d (m), L (m), C })` → `(hf m of head, kPa, v m/s)`.
pub fn hazen_williams(q_lmin: f64, d: f64, l: f64, c: f64) -> (f64, f64, f64) {
    let q = q_lmin / 60000.0;
    if !(q > 0.0) || !(d > 0.0) {
        return (0.0, 0.0, 0.0);
    }
    let hf = (10.67 * l * pow(q, 1.852)) / (pow(c, 1.852) * pow(d, 4.8704));
    (hf, hf * G, q / ((std::f64::consts::PI * d * d) / 4.0))
}
/// `psiPer100ft(Qgpm, dIn, C)`: the US form of the same equation.
pub fn psi_per_100ft(q_gpm: f64, d_in: f64, c: f64) -> f64 {
    (4.52 * pow(q_gpm, 1.852)) / (pow(c, 1.852) * pow(d_in, 4.87)) * 100.0
}
/// `outletFactor(N, { m, firstFull })`: Christiansen's multiple-outlet factor.
pub fn outlet_factor(n: f64, m: f64, first_full: bool) -> f64 {
    if !(n >= 1.0) || n == 1.0 {
        return 1.0;
    }
    let a = 1.0 / (m + 1.0);
    let c = (m - 1.0).sqrt() / (6.0 * n * n);
    if first_full { a + 1.0 / (2.0 * n) + c } else { ((2.0 * n) / (2.0 * n - 1.0)) * (a + c) }
}
/// `precipRate(flowLmin, areaM2)`: mm/h.
pub fn precip_rate(flow_lmin: f64, area_m2: f64) -> f64 {
    if area_m2 > 0.0 { (60.0 * flow_lmin) / area_m2 } else { 0.0 }
}
/// `prInches(gpm, areaFt2)`: in/h.
pub fn pr_inches(gpm: f64, area_ft2: f64) -> f64 {
    if area_ft2 > 0.0 { (96.3 * gpm) / area_ft2 } else { 0.0 }
}

// ---- heads ----

/// `readHeads(list)` (untrusted): the rows accepted and the notes for the refused ones.
pub fn read_heads(list: Option<&Value>) -> (Vec<HeadType>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let items: Vec<&Value> = js::arr(list).iter().take(500).collect();
    for h in items {
        // `/^[a-z0-9-]{1,40}$/.test(h.key)` tests the text of the value: a missing key reads "undefined" and passes
        let key = js::string_of(h.get("key"));
        if !(js::is_object(Some(h)) && key_ok(&key)) {
            notes.push("shape".to_string());
            continue;
        }
        let empty = Value::Object(Map::new());
        let src_v = match h.get("source") {
            Some(s) if js::is_object(Some(s)) => s,
            _ => &empty,
        };
        let kind_of_src = js::as_str(src_v.get("kind")).unwrap_or("").to_string();
        let src_kind = kind_of_src.as_str();
        if src_kind == "maker" {
            let grant_ok = js::as_str(src_v.get("grant")).is_some_and(is_date);
            if !(grant_ok && truthy_str(src_v.get("maker")) && truthy_str(src_v.get("licence"))) {
                notes.push("no-grant".into());
                continue;
            }
        }
        if src_kind == "open" && !(truthy_str(src_v.get("basis")) && truthy_str(src_v.get("licence"))) {
            notes.push("no-source".into());
            continue;
        }
        let p = h.get("pressure");
        let pf = |k: &str, d: f64| match fin(p.and_then(|p| p.get(k))) {
            Some(x) if x > 0.0 => x,
            _ => d,
        };
        let pressure = Pressure { min: pf("min", 100.0), nominal: pf("nominal", 200.0), max: pf("max", 400.0) };
        if !(pressure.min <= pressure.nominal && pressure.nominal <= pressure.max) {
            notes.push("pressure".into());
            continue;
        }
        let radius = fin(h.get("radius")).filter(|r| *r > 0.0 && *r < 100.0);
        let flow = fin(h.get("flow")).filter(|r| *r > 0.0 && *r < 1000.0);
        let pr = fin(h.get("pr")).filter(|r| *r > 0.0 && *r < 500.0);
        let Some(radius) = radius else {
            notes.push("size".into());
            continue;
        };
        if flow.is_none() && pr.is_none() {
            notes.push("size".into());
            continue;
        }
        let kinds = ["spray", "rotary", "rotor", "bubbler", "microspray", "emitter"];
        let kind = match js::as_str(h.get("kind")) {
            Some(k) if kinds.contains(&k) => k.to_string(),
            _ => "spray".to_string(),
        };
        let name = {
            let n = str_n(h.get("name"), 120);
            if n.is_empty() { key.clone() } else { n }
        };
        let arcs: Vec<f64> = match h.get("arcs") {
            Some(Value::Array(a)) => a.iter().filter_map(|v| fin(Some(v))).filter(|a| *a > 0.0 && *a <= 360.0).take(12).collect(),
            _ => vec![360.0],
        };
        // `Array.filter` then `.slice(0, 12)`: the filter runs over the whole list, same result as take(12)
        let nozzle_mm = if src_kind == "open" { fin(h.get("nozzleMm")).filter(|n| *n > 0.0 && *n < 100.0) } else { None };
        let source = match src_kind {
            "maker" => crate::jo! {
                "kind" => "maker", "maker" => str_n(src_v.get("maker"), 120), "grant" => js::string_or_empty(src_v.get("grant")),
                "licence" => str_n(src_v.get("licence"), 40), "url" => str_n(src_v.get("url"), 300), "attribution" => str_n(src_v.get("attribution"), 300)
            },
            "open" => crate::jo! {
                "kind" => "open", "basis" => str_n(src_v.get("basis"), 600), "licence" => str_n(src_v.get("licence"), 40),
                "holder" => str_n(src_v.get("holder"), 80), "label" => "typical values",
                "refs" => Value::Array(js::arr(src_v.get("refs")).iter().take(6).map(|x| Value::String(str_n(Some(x), 200))).collect::<Vec<_>>())
            },
            _ => crate::jo! { "kind" => "own", "note" => str_n(src_v.get("note"), 200) },
        };
        out.push(HeadType {
            key,
            kind,
            name,
            radius,
            flow,
            pr,
            pressure,
            arcs,
            adjustable: Some(h.get("adjustable") == Some(&Value::Bool(true))),
            nozzle_mm,
            source,
        });
    }
    (out, notes)
}

/// `catalogOf(irr)`: the generic heads then the project's own, by key (a later row with the same key replaces the
/// earlier one in place).
pub fn catalog_of(catalog: &[HeadType]) -> Vec<HeadType> {
    let mut v: Vec<HeadType> = Vec::new();
    for h in generic_heads().into_iter().chain(catalog.iter().cloned()) {
        match v.iter().position(|x| x.key == h.key) {
            Some(i) => v[i] = h,
            None => v.push(h),
        }
    }
    v
}
fn find<'a>(cat: &'a [HeadType], key: &str) -> Option<&'a HeadType> {
    cat.iter().find(|h| h.key == key)
}

static TYPICAL: Mutex<Vec<HeadType>> = Mutex::new(Vec::new());

/// `loadTypicalHeads(file)`: the typical heads (open sources only) the page reads from the Library.
pub fn load_typical_heads(file: &Value) -> (Vec<HeadType>, Vec<String>) {
    if !file.is_object() || file.get("format").and_then(Value::as_str) != Some("cadcraft-irrigation-heads") {
        return (Vec::new(), vec!["format".into()]);
    }
    let (heads, notes) = read_heads(file.get("heads"));
    let mut t = TYPICAL.lock().unwrap_or_else(|e| e.into_inner());
    t.clear();
    for h in heads {
        if h.source.get("kind").and_then(Value::as_str) == Some("open") {
            match t.iter().position(|x| x.key == h.key) {
                Some(i) => t[i] = h,
                None => t.push(h),
            }
        }
    }
    (t.clone(), notes)
}
/// `typicalHeads()`.
pub fn typical_heads() -> Vec<HeadType> {
    TYPICAL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
/// `adoptTypical(irr, key)`: copies the typical row into the catalog (once); true when `key` is usable afterwards.
pub fn adopt_typical(irr: &mut Irrigation, key: &str) -> bool {
    if find(&catalog_of(&irr.catalog), key).is_some() {
        return true;
    }
    let t = TYPICAL.lock().unwrap_or_else(|e| e.into_inner());
    match t.iter().find(|h| h.key == key) {
        Some(h) => {
            irr.catalog.push(h.clone());
            true
        }
        None => false,
    }
}
/// `headRadius(h, type)`.
pub fn head_radius(h_radius: Option<f64>, ty: Option<&HeadType>) -> f64 {
    h_radius.or(ty.map(|t| t.radius)).unwrap_or(0.0)
}
fn arc_or_360(arc: f64) -> f64 {
    if arc == 0.0 || arc.is_nan() { 360.0 } else { arc }
}
/// `headFlow(h, type)` (L/min) from the arc and the head's own radius.
pub fn head_flow_of(arc: f64, radius: Option<f64>, ty: Option<&HeadType>) -> f64 {
    let Some(t) = ty else { return 0.0 };
    if let (Some(f), None) = (t.flow, t.pr) {
        return f * if t.kind == "microspray" { arc / 360.0 } else { 1.0 };
    }
    let r = head_radius(radius, ty);
    (t.pr.unwrap_or(f64::NAN) * r * r * arc_or_360(arc)) / 360.0 / 60.0
}
/// `headFlow(h, type)`.
pub fn head_flow(h: &Head, ty: Option<&HeadType>) -> f64 {
    head_flow_of(h.arc, h.radius, ty)
}
/// `headCell(h, type)`: the square cell a head waters at head-to-head spacing (m2).
pub fn head_cell(h: &Head, ty: Option<&HeadType>) -> f64 {
    let r = head_radius(h.radius, ty);
    (r * r * arc_or_360(h.arc)) / 360.0
}
/// `spacingPR(type, spacing, pattern)`: the precipitation rate of heads of one type at `spacing` (m).
pub fn spacing_pr(ty: &HeadType, spacing: f64, pattern: &str) -> f64 {
    let full = head_flow_of(360.0, None, Some(ty));
    let area = if pattern == "triangle" { spacing * spacing * 0.866 } else { spacing * spacing };
    precip_rate(full, area)
}

/// `cleanIrrigation(obj)` (untrusted: the project file).
pub fn clean_irrigation(obj: &Value) -> Irrigation {
    let mut s = Irrigation {
        supply: None,
        heads: vec![],
        pipes: vec![],
        valves: vec![],
        drips: vec![],
        catalog: vec![],
        settings: DEFAULT_SETTINGS,
    };
    if !obj.is_object() {
        return s;
    }
    if let Some(sp) = obj.get("supply") {
        if let (Some((x, y)), Some(pressure)) = (xy(Some(sp)), fin(sp.get("pressure"))) {
            if pressure > 0.0 && pressure < 5000.0 {
                let flow = fin(sp.get("flow")).filter(|f| *f > 0.0 && *f < 1e5).unwrap_or(0.0);
                let loss = fin(sp.get("loss")).filter(|f| *f >= 0.0 && *f < 1000.0).unwrap_or(0.0);
                s.supply = Some(Supply { x, y, pressure, flow, loss });
            }
        }
    }
    s.catalog = read_heads(obj.get("catalog")).0;
    let cat = catalog_of(&s.catalog);
    for h in js::arr(obj.get("heads")).iter().take(20000) {
        let (q, id) = (xy(Some(h)), id_i(h.get("id")));
        let (Some(q), Some(id)) = (q, id) else { continue };
        let Some(ty) = js::as_str(h.get("type")).filter(|t| find(&cat, t).is_some()) else { continue };
        let arc = fin(h.get("arc")).filter(|a| *a > 0.0 && *a <= 360.0).unwrap_or(360.0);
        let rot = fin(h.get("rot")).map_or(0.0, |r| ((r % 360.0) + 360.0) % 360.0);
        let radius = fin(h.get("radius")).filter(|r| *r > 0.0 && *r < 100.0);
        s.heads.push(Head { id, x: q.0, y: q.1, type_: ty.to_string(), arc, rot, radius });
    }
    for p in js::arr(obj.get("pipes")).iter().take(20000) {
        let (a, b, id) = (xy(p.get("a")), xy(p.get("b")), id_i(p.get("id")));
        let (Some(a), Some(b), Some(id)) = (a, b, id) else { continue };
        let Some(size) = js::as_str(p.get("size")).filter(|z| size_of(z).is_some()) else { continue };
        s.pipes.push(Pipe { id, main: js::as_str(p.get("kind")) == Some("main"), a, b, size: size.to_string() });
    }
    for v in js::arr(obj.get("valves")).iter().take(500) {
        let (Some(q), Some(id)) = (xy(Some(v)), id_i(v.get("id"))) else { continue };
        let n = str_n(v.get("name"), 120);
        s.valves.push(Valve { name: if n.is_empty() { id.clone() } else { n }, id, x: q.0, y: q.1 });
    }
    for d in js::arr(obj.get("drips")).iter().take(2000) {
        let pts: Vec<(f64, f64)> = js::arr(d.get("pts")).iter().take(5000).filter_map(|p| xy(Some(p))).collect();
        let id = id_i(d.get("id"));
        let size = js::as_str(d.get("size")).filter(|z| size_of(z).is_some());
        let (Some(id), Some(size)) = (id, size) else { continue };
        if pts.len() < 2 {
            continue;
        }
        let q = fin(d.get("q")).filter(|q| *q > 0.0 && *q < 100.0).unwrap_or(2.0);
        let spacing = fin(d.get("spacing")).filter(|q| *q >= 0.05 && *q <= 5.0).unwrap_or(0.3);
        s.drips.push(Drip { id, pts, q, spacing, size: size.to_string() });
    }
    let st = obj.get("settings");
    let g = |k: &str| fin(st.and_then(|s| s.get(k)));
    s.settings = Settings {
        c: g("C").filter(|v| *v >= 60.0 && *v <= 160.0).unwrap_or(150.0),
        v_max: g("vMax").filter(|v| *v > 0.0 && *v <= 5.0).unwrap_or(1.5),
        valve_loss: g("valveLoss").filter(|v| *v >= 0.0 && *v < 500.0).unwrap_or(20.0),
        weekly: g("weekly").filter(|v| *v > 0.0 && *v < 500.0).unwrap_or(25.0),
        join_tol: g("joinTol").filter(|v| *v > 0.0 && *v < 5.0).unwrap_or(0.05),
    };
    s
}

// ---- the network ----

struct Edge {
    p: usize,
    to: usize,
}
struct Node {
    x: f64,
    y: f64,
    edges: Vec<Edge>,
    heads: Vec<usize>,
    drips: Vec<usize>,
}
struct Net {
    nodes: Vec<Node>,
    k: f64,
    tol: f64,
}
impl Net {
    fn node_at(&self, x: f64, y: f64) -> Option<usize> {
        self.nodes.iter().position(|m| hypot(m.x - x, m.y - y) <= self.tol)
    }
}
fn network(irr: &Irrigation, units: &str) -> Net {
    let k = unit_m(units);
    let tol = irr.settings.join_tol / k;
    let mut net = Net { nodes: vec![], k, tol };
    fn at(net: &mut Net, p: (f64, f64)) -> usize {
        if let Some(i) = net.node_at(p.0, p.1) {
            return i;
        }
        net.nodes.push(Node { x: p.0, y: p.1, edges: vec![], heads: vec![], drips: vec![] });
        net.nodes.len() - 1
    }
    for (pi, p) in irr.pipes.iter().enumerate() {
        let a = at(&mut net, p.a);
        let b = at(&mut net, p.b);
        net.nodes[a].edges.push(Edge { p: pi, to: b });
        net.nodes[b].edges.push(Edge { p: pi, to: a });
    }
    for (hi, h) in irr.heads.iter().enumerate() {
        if let Some(n) = net.node_at(h.x, h.y) {
            net.nodes[n].heads.push(hi);
        }
    }
    for (di, d) in irr.drips.iter().enumerate() {
        if let Some(n) = net.node_at(d.pts[0].0, d.pts[0].1) {
            net.nodes[n].drips.push(di);
        }
    }
    net
}
/// `dripLen(d, k)`: a drip line's length in metres.
pub fn drip_len(d: &Drip, k: f64) -> f64 {
    let mut l = 0.0;
    for i in 0..d.pts.len().saturating_sub(1) {
        l += hypot(d.pts[i + 1].0 - d.pts[i].0, d.pts[i + 1].1 - d.pts[i].1);
    }
    l * k
}
/// `dripFlow(d, k)` (L/min).
pub fn drip_flow(d: &Drip, k: f64) -> f64 {
    ((drip_len(d, k) / d.spacing).floor() + 1.0) * (d.q / 60.0)
}

/// One zone of the analysis.
#[derive(Clone, Debug)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub valve: Valve,
    pub heads: Vec<Head>,
    pub drips: Vec<Drip>,
    pub flow: f64,
    /// (pipe id, size, L, Q, v, kPa)
    pub pipes: Vec<(String, String, f64, f64, f64, f64)>,
    pub problems: Vec<Value>,
    pub pressure_need: f64,
    /// `{ head | drip, need, loss, x, y }`
    pub worst: Option<Value>,
    pub worst_need: f64,
    pub pr: f64,
    pub minutes: f64,
    pub length: f64,
    pub at_supply: Option<f64>,
}
impl Zone {
    pub fn to_json(&self) -> Value {
        let pipes: Vec<Value> = self
            .pipes
            .iter()
            .map(|p| crate::jo! { "id" => p.0, "size" => p.1, "L" => p.2, "Q" => p.3, "v" => p.4, "kPa" => p.5 })
            .collect();
        let o = crate::js::Obj::new()
            .set("id", &self.id)
            .set("name", &self.name)
            .set("valve", self.valve.to_json())
            .set("heads", Value::Array(self.heads.iter().map(Head::to_json).collect()))
            .set("drips", Value::Array(self.drips.iter().map(Drip::to_json).collect()))
            .set("flow", self.flow)
            .set("pipes", Value::Array(pipes))
            .set("problems", Value::Array(self.problems.clone()))
            .set("pressureNeed", self.pressure_need)
            .set("worst", self.worst.clone())
            .set("pr", self.pr)
            .set("minutes", self.minutes)
            .set("length", self.length);
        o.opt("atSupply", self.at_supply).done()
    }
}
/// The bill of materials.
#[derive(Clone, Debug)]
pub struct Bom {
    /// (type, name, arc, n)
    pub heads: Vec<(String, String, f64, usize)>,
    /// (size, label, m)
    pub pipes: Vec<(String, String, f64)>,
    pub drip: f64,
    pub emitters: f64,
    pub valves: usize,
    pub stations: usize,
}
impl Bom {
    pub fn to_json(&self) -> Value {
        crate::jo! {
            "heads" => Value::Array(self.heads.iter().map(|h| crate::jo! { "type" => h.0, "name" => h.1, "arc" => h.2, "n" => h.3 }).collect()),
            "pipes" => Value::Array(self.pipes.iter().map(|p| crate::jo! { "size" => p.0, "label" => p.1, "m" => p.2 }).collect()),
            "drip" => self.drip, "emitters" => self.emitters, "valves" => self.valves, "stations" => self.stations,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Analysis {
    pub zones: Vec<Zone>,
    pub main_worst_zone: Option<String>,
    pub main_need: f64,
    pub problems: Vec<Value>,
    pub bom: Bom,
}
impl Analysis {
    pub fn to_json(&self) -> Value {
        crate::jo! {
            "zones" => Value::Array(self.zones.iter().map(Zone::to_json).collect()),
            "main" => crate::jo! { "worstZone" => self.main_worst_zone, "need" => self.main_need, "pipes" => Value::Array(vec![]) },
            "problems" => Value::Array(self.problems.clone()),
            "bom" => self.bom.to_json(),
        }
    }
}

/// `analyse(irr, units, zAt)`: every zone (from its valve, through laterals only) with its flow, the pressure it needs
/// at the valve and the worst head; then the mainline from the supply to each valve. `z_at(x, y)` = ground elevation
/// in project units or None.
pub fn analyse(irr: &Irrigation, units: &str, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Analysis {
    let net = network(irr, units);
    let k = net.k;
    let cat = catalog_of(&irr.catalog);
    let st = &irr.settings;
    let mut problems: Vec<Value> = Vec::new();
    let elev = |n: usize| -> f64 {
        let z = z_at.and_then(|f| f(net.nodes[n].x, net.nodes[n].y));
        match z {
            Some(z) if z.is_finite() => z * k,
            _ => 0.0,
        }
    };
    let ty_of = |h: &Head| find(&cat, &h.type_);
    let mut zones: Vec<Zone> = Vec::new();
    let mut in_zone: std::collections::HashSet<String> = std::collections::HashSet::new();
    for v in &irr.valves {
        let root = net.node_at(v.x, v.y);
        let mut zone = Zone {
            id: v.id.clone(),
            name: v.name.clone(),
            valve: v.clone(),
            heads: vec![],
            drips: vec![],
            flow: 0.0,
            pipes: vec![],
            problems: vec![],
            pressure_need: 0.0,
            worst: None,
            worst_need: 0.0,
            pr: 0.0,
            minutes: 0.0,
            length: 0.0,
            at_supply: None,
        };
        let Some(root) = root else {
            zone.problems.push(crate::jo! { "key" => "novalve" });
            zones.push(zone);
            continue;
        };
        // the lateral tree: breadth-first from the valve, never along a main; a node met twice = a loop
        let mut parent: std::collections::HashMap<usize, Option<(usize, usize)>> = std::collections::HashMap::new();
        parent.insert(root, None);
        let mut order = vec![root];
        let mut q = 0;
        while q < order.len() {
            let n = order[q];
            for e in &net.nodes[n].edges {
                if irr.pipes[e.p].main {
                    continue;
                }
                if parent.contains_key(&e.to) {
                    let pn = parent.get(&n).copied().flatten().map(|x| x.1);
                    let pt = parent.get(&e.to).copied().flatten().map(|x| x.1);
                    if Some(e.p) != pn
                        && Some(e.p) != pt
                        && !zone.problems.iter().any(|x| x.get("key").and_then(Value::as_str) == Some("loop"))
                    {
                        zone.problems.push(crate::jo! { "key" => "loop" });
                    }
                    continue;
                }
                parent.insert(e.to, Some((n, e.p)));
                order.push(e.to);
            }
            q += 1;
        }
        for &n in &order {
            for &h in &net.nodes[n].heads {
                zone.heads.push(irr.heads[h].clone());
                in_zone.insert(irr.heads[h].id.clone());
            }
            for &d in &net.nodes[n].drips {
                zone.drips.push(irr.drips[d].clone());
            }
        }
        // flows: each node's own heads and drips, summed upstream
        let mut down: std::collections::HashMap<usize, f64> = std::collections::HashMap::new();
        for &n in &order {
            let mut a = 0.0;
            for &h in &net.nodes[n].heads {
                a += head_flow(&irr.heads[h], ty_of(&irr.heads[h]));
            }
            let mut b = 0.0;
            for &d in &net.nodes[n].drips {
                b += drip_flow(&irr.drips[d], k);
            }
            down.insert(n, a + b);
        }
        for qi in (1..order.len()).rev() {
            let n = order[qi];
            if let Some(Some((from, _))) = parent.get(&n).copied() {
                let add = down.get(&n).copied().unwrap_or(0.0);
                let e = down.entry(from).or_insert(0.0);
                *e += add;
            }
        }
        zone.flow = down.get(&root).copied().unwrap_or(0.0);
        // pressure: worked backwards from each head's need; the largest at the valve wins
        let mut loss_to: std::collections::HashMap<usize, f64> = std::collections::HashMap::new();
        loss_to.insert(root, 0.0);
        for &n in order.iter().skip(1) {
            let Some(Some((from, pi))) = parent.get(&n).copied() else { continue };
            let pn = (net.nodes[n].x - net.nodes[from].x, net.nodes[n].y - net.nodes[from].y);
            let l = hypot(pn.0, pn.1) * k;
            let pipe = &irr.pipes[pi];
            let sz_id = size_of(&pipe.size).map_or(f64::NAN, |s| s.id);
            let qn = down.get(&n).copied().unwrap_or(0.0);
            let (_, kpa, vel) = hazen_williams(qn, sz_id, l, st.c);
            let base = loss_to.get(&from).copied().unwrap_or(0.0);
            loss_to.insert(n, base + kpa + (elev(n) - elev(from)) * G);
            zone.pipes.push((pipe.id.clone(), pipe.size.clone(), l, qn, vel, kpa));
            zone.length += l;
            if vel > st.v_max + 1e-9 {
                zone.problems.push(crate::jo! { "key" => "velocity", "id" => pipe.id, "v" => vel, "max" => st.v_max });
            }
        }
        let mut worst: Option<(f64, Value)> = None;
        for &n in &order {
            for &hi in &net.nodes[n].heads {
                let h = &irr.heads[hi];
                let lt = loss_to.get(&n).copied().unwrap_or(0.0);
                let need = ty_of(h).map_or(200.0, |t| t.pressure.nominal) + lt;
                if worst.as_ref().is_none_or(|w| need > w.0) {
                    worst = Some((need, crate::jo! { "head" => h.id, "need" => need, "loss" => lt, "x" => h.x, "y" => h.y }));
                }
            }
        }
        for &n in &order {
            for &di in &net.nodes[n].drips {
                let d = &irr.drips[di];
                let lt = loss_to.get(&n).copied().unwrap_or(0.0);
                let need = 140.0 + lt;
                if worst.as_ref().is_none_or(|w| need > w.0) {
                    worst = Some((need, crate::jo! { "drip" => d.id, "need" => need, "loss" => lt, "x" => d.pts[0].0, "y" => d.pts[0].1 }));
                }
            }
        }
        zone.pressure_need = worst.as_ref().map_or(0.0, |w| w.0 + st.valve_loss);
        zone.worst_need = worst.as_ref().map_or(0.0, |w| w.0);
        zone.worst = worst.map(|w| w.1);
        // every head then works at the valve pressure less its own losses: inside its range?
        for &n in &order {
            for &hi in &net.nodes[n].heads {
                let h = &irr.heads[hi];
                let p = zone.pressure_need - st.valve_loss - loss_to.get(&n).copied().unwrap_or(0.0);
                if let Some(t) = ty_of(h) {
                    if p > t.pressure.max + 1e-9 {
                        zone.problems.push(crate::jo! { "key" => "overpressure", "id" => h.id, "p" => p, "max" => t.pressure.max });
                    }
                }
            }
        }
        let kinds: Vec<Option<&str>> = zone.heads.iter().map(|h| ty_of(h).map(|t| t.kind.as_str())).collect();
        let mut uniq: Vec<Option<&str>> = Vec::new();
        for kd in &kinds {
            if !uniq.contains(kd) {
                uniq.push(*kd);
            }
        }
        if uniq.len() > 1 && uniq.contains(&Some("spray")) && (uniq.contains(&Some("rotor")) || uniq.contains(&Some("rotary"))) {
            zone.problems.push(crate::jo! { "key" => "mixed" });
        }
        let mut cells = 0.0;
        for h in &zone.heads {
            cells += head_cell(h, ty_of(h));
        }
        let mut fl = 0.0;
        for h in &zone.heads {
            fl += head_flow(h, ty_of(h));
        }
        zone.pr = if cells > 0.0 { precip_rate(fl, cells) } else { 0.0 };
        zone.minutes = if zone.pr > 0.0 { (st.weekly / zone.pr) * 60.0 } else { 0.0 };
        if zone.heads.is_empty() && zone.drips.is_empty() {
            zone.problems.push(crate::jo! { "key" => "empty" });
        }
        zones.push(zone);
    }
    for h in &irr.heads {
        if !in_zone.contains(&h.id) {
            problems.push(crate::jo! { "key" => "orphan", "id" => h.id });
        }
    }
    // mainline: from the supply through mains only to each valve; the zone that needs most at the supply governs
    let mut main_need = 0.0;
    let mut main_worst: Option<String> = None;
    let sn = irr.supply.as_ref().and_then(|s| net.node_at(s.x, s.y));
    if irr.supply.is_some() && sn.is_none() {
        problems.push(crate::jo! { "key" => "nosupply" });
    }
    if let (Some(sn), Some(supply)) = (sn, irr.supply.as_ref()) {
        let mut parent: std::collections::HashMap<usize, Option<(usize, usize)>> = std::collections::HashMap::new();
        parent.insert(sn, None);
        let mut order = vec![sn];
        let mut q = 0;
        while q < order.len() {
            let n = order[q];
            for e in &net.nodes[n].edges {
                if irr.pipes[e.p].main && !parent.contains_key(&e.to) {
                    parent.insert(e.to, Some((n, e.p)));
                    order.push(e.to);
                }
            }
            q += 1;
        }
        for z in zones.iter_mut() {
            let vn = net.node_at(z.valve.x, z.valve.y);
            let Some(vn) = vn else { continue };
            if !parent.contains_key(&vn) {
                z.problems.push(crate::jo! { "key" => "nomain" });
                continue;
            }
            let mut loss = 0.0;
            let mut n = vn;
            while let Some(Some((from, pi))) = parent.get(&n).copied() {
                let l = hypot(net.nodes[n].x - net.nodes[from].x, net.nodes[n].y - net.nodes[from].y) * k;
                let pipe = &irr.pipes[pi];
                let sz_id = size_of(&pipe.size).map_or(f64::NAN, |s| s.id);
                let (_, kpa, vel) = hazen_williams(z.flow, sz_id, l, st.c);
                loss += kpa + (elev(n) - elev(from)) * G;
                if vel > st.v_max + 1e-9 && !z.problems.iter().any(|x| x.get("key").and_then(Value::as_str) == Some("mainvel")) {
                    z.problems.push(crate::jo! { "key" => "mainvel", "id" => pipe.id, "v" => vel, "max" => st.v_max });
                }
                n = from;
            }
            let at_supply = z.pressure_need + loss + supply.loss;
            z.at_supply = Some(at_supply);
            if at_supply > main_need {
                main_need = at_supply;
                main_worst = Some(z.id.clone());
            }
            if at_supply > supply.pressure + 1e-9 {
                z.problems.push(crate::jo! { "key" => "pressure", "need" => at_supply, "have" => supply.pressure });
            }
            if supply.flow > 0.0 && z.flow > supply.flow + 1e-9 {
                z.problems.push(crate::jo! { "key" => "flow", "need" => z.flow, "have" => supply.flow });
            }
        }
    }
    Analysis { zones, main_worst_zone: main_worst, main_need, problems, bom: bill_of_materials(irr, units) }
}

/// `billOfMaterials(irr, units)`.
pub fn bill_of_materials(irr: &Irrigation, units: &str) -> Bom {
    let k = unit_m(units);
    let cat = catalog_of(&irr.catalog);
    let mut heads: Vec<(String, String, f64, usize)> = Vec::new();
    for h in &irr.heads {
        match heads.iter().position(|r| r.0 == h.type_ && r.2 == h.arc) {
            Some(i) => heads[i].3 += 1,
            None => heads.push((h.type_.clone(), find(&cat, &h.type_).map_or(h.type_.clone(), |t| t.name.clone()), h.arc, 1)),
        }
    }
    let mut pipes: Vec<(String, String, f64)> = Vec::new();
    for p in &irr.pipes {
        let l = hypot(p.b.0 - p.a.0, p.b.1 - p.a.1) * k;
        match pipes.iter().position(|r| r.0 == p.size) {
            Some(i) => pipes[i].2 += l,
            None => pipes.push((p.size.clone(), size_of(&p.size).map_or(p.size.clone(), |s| s.label), l)),
        }
    }
    let mut drip = 0.0;
    let mut emitters = 0.0;
    for d in &irr.drips {
        let l = drip_len(d, k);
        drip += l;
        emitters += (l / d.spacing).floor() + 1.0;
    }
    js::sort_by(&mut heads, |a, b| {
        let c = js::locale_compare(&a.1, &b.1);
        if c != 0.0 { c } else { a.2 - b.2 }
    });
    Bom { heads, pipes, drip, emitters, valves: irr.valves.len(), stations: irr.valves.len() }
}

/// The result of [`coverage`].
#[derive(Clone, Debug)]
pub struct Coverage {
    pub cells: usize,
    pub dry: usize,
    pub single: usize,
    pub double: usize,
    pub cell: Option<f64>,
    /// (id, gap, r)
    pub far: Vec<(String, f64, f64)>,
}
impl Coverage {
    pub fn to_json(&self) -> Value {
        let o = crate::js::Obj::new().set("cells", self.cells).set("dry", self.dry).set("single", self.single).set("double", self.double);
        o.opt("cell", self.cell)
            .set("far", Value::Array(self.far.iter().map(|f| crate::jo! { "id" => f.0, "gap" => f.1, "r" => f.2 }).collect()))
            .done()
    }
}

/// `coverage(irr, units, area, { cell, max })`: cells wet by none (dry), one (single), two or more heads (double) on
/// a grid inside `area` (or the heads' bounds), and the head-to-head check.
pub fn coverage(irr: &Irrigation, units: &str, area: Option<&[(f64, f64)]>, cell: Option<f64>, max: f64) -> Coverage {
    let k = unit_m(units);
    let cat = catalog_of(&irr.catalog);
    struct H {
        id: String,
        x: f64,
        y: f64,
        arc: f64,
        rot: f64,
        r: f64,
    }
    let heads: Vec<H> = irr
        .heads
        .iter()
        .map(|h| H { id: h.id.clone(), x: h.x, y: h.y, arc: h.arc, rot: h.rot, r: head_radius(h.radius, find(&cat, &h.type_)) / k })
        .collect();
    if heads.is_empty() {
        return Coverage { cells: 0, dry: 0, single: 0, double: 0, cell: None, far: vec![] };
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let pts: Vec<(f64, f64)> = match area {
        Some(a) => a.to_vec(),
        None => heads.iter().flat_map(|h| [(h.x - h.r, h.y - h.r), (h.x + h.r, h.y + h.r)]).collect(),
    };
    for p in &pts {
        x0 = js::min(x0, p.0);
        y0 = js::min(y0, p.1);
        x1 = js::max(x1, p.0);
        y1 = js::max(y1, p.1);
    }
    let mut c = match cell {
        Some(c) if c != 0.0 && !c.is_nan() => c,
        _ => js::max((x1 - x0) / 200.0, (y1 - y0) / 200.0),
    };
    while ((x1 - x0) / c) * ((y1 - y0) / c) > max {
        if !(c > 0.0) || !c.is_finite() {
            break;
        }
        c *= 1.5;
    }
    let in_arc = |h: &H, x: f64, y: f64| -> bool {
        let (dx, dy) = (x - h.x, y - h.y);
        let d = hypot(dx, dy);
        if d > h.r {
            return false;
        }
        if h.arc >= 360.0 || d < 1e-9 {
            return true;
        }
        let a = ((((dy.atan2(dx) * 180.0) / std::f64::consts::PI - h.rot) % 360.0) + 360.0) % 360.0;
        a <= h.arc + 1e-9
    };
    let inside = |x: f64, y: f64| -> bool {
        let Some(area) = area else { return true };
        let mut w = false;
        let mut j = area.len().wrapping_sub(1);
        for i in 0..area.len() {
            let (a, b) = (area[i], area[j]);
            if (a.1 > y) != (b.1 > y) && x < ((b.0 - a.0) * (y - a.1)) / (b.1 - a.1) + a.0 {
                w = !w;
            }
            j = i;
        }
        w
    };
    let (mut cells, mut dry, mut single, mut dbl) = (0usize, 0usize, 0usize, 0usize);
    let mut x = x0 + c / 2.0;
    let mut guard = 0u64;
    while x < x1 {
        let mut y = y0 + c / 2.0;
        while y < y1 {
            if inside(x, y) {
                cells += 1;
                let mut n = 0;
                for h in &heads {
                    if in_arc(h, x, y) {
                        n += 1;
                        if n >= 2 {
                            break;
                        }
                    }
                }
                if n == 0 {
                    dry += 1;
                } else if n == 1 {
                    single += 1;
                } else {
                    dbl += 1;
                }
            }
            y += c;
            guard += 1;
            if guard > 400_000_000 || !(c > 0.0) {
                break;
            }
        }
        x += c;
        if !(c > 0.0) {
            break;
        }
    }
    let mut far = Vec::new();
    for (i, h) in heads.iter().enumerate() {
        let mut nd = f64::INFINITY;
        for (j, o) in heads.iter().enumerate() {
            if i != j {
                nd = js::min(nd, hypot(o.x - h.x, o.y - h.y));
            }
        }
        if heads.len() > 1 && nd > h.r * 1.0001 {
            far.push((h.id.clone(), nd * k, h.r * k));
        }
    }
    Coverage { cells, dry, single, double: dbl, cell: Some(c), far }
}
