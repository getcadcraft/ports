//! printstage/ps-profiles.js — what a print is made with (PS.1): printers, materials and qualities as data, and
//! `clean_job`, which keeps every number inside what a machine can safely be asked for.
//!
//! Spec gaps: `Number(v)` of a JSON value is exact for numbers, strings, booleans and null; an array reads as its single
//! element's string (or 0 when empty) and any other array or object as NaN. `Object.prototype` words ("constructor") as
//! printer names are not valid keys here either (the JS `has` check excludes them as well).

use serde_json::{Map, Value};

use crate::js;

const START: &str = "G90\nM83\nM140 S{bed_temp}\nM104 S{nozzle_temp}\nG28\nM190 S{bed_temp}\nM109 S{nozzle_temp}\nG92 E0\nG1 Z5 F600";
const END: &str = "M104 S0\nM140 S0\nM107\nG91\nG1 E-2 F1800\nG1 Z10 F600\nG90\nM84";
const ENDER3_START: &str = "G90\nM83\nM140 S{bed_temp}\nM104 S{nozzle_temp}\nG28\nG1 Z2 F3000\nM190 S{bed_temp}\nM109 S{nozzle_temp}\nG92 E0\nG1 X0.4 Y20 Z0.3 F5000\nG1 X0.4 Y200 Z0.3 F1500 E15\nG1 X0.7 Y200 Z0.3 F5000\nG1 X0.7 Y20 Z0.3 F1500 E30\nG92 E0\nG1 Z2 F3000";
const MK4_START: &str = "G90\nM83\nM140 S{bed_temp}\nM104 S170\nG28\nM190 S{bed_temp}\nG29\nM109 S{nozzle_temp}\nG92 E0\nG1 X10 Y1 Z0.3 F4000\nG1 X110 Y1 Z0.3 F1000 E14\nG1 X110 Y1.6 Z0.3 F1000\nG1 X10 Y1.6 Z0.3 F1000 E14\nG92 E0\nG1 Z2 F1200";
const KLIPPER_START: &str = "G90\nM83\nM140 S{bed_temp}\nM104 S150\nG28\nM190 S{bed_temp}\nM109 S{nozzle_temp}\nG92 E0\nG1 X10 Y1 Z0.3 F6000\nG1 X110 Y1 Z0.3 F1500 E12\nG92 E0\nG1 Z3 F1200";

pub const MAX_PAUSES: usize = 20;
pub const MAX_REGIONS: usize = 8;

/// One entry of `PRINTERS`.
#[derive(Clone, Copy, Debug)]
pub struct Printer {
    pub bed: [f64; 3],
    pub nozzle: f64,
    pub filament: f64,
    pub start: Option<&'static str>,
    pub end: Option<&'static str>,
    pub pause: Option<&'static str>,
}

/// `PRINTERS` in the JS key order.
pub const PRINTER_KEYS: [&str; 7] = ["small", "medium", "large", "xl", "ender3", "mk4", "klipper250"];

/// `PRINTERS[key]` (None for a key the table does not have).
pub fn printer(key: &str) -> Option<Printer> {
    let p = |bed: [f64; 3], start: Option<&'static str>, pause: Option<&'static str>| Printer {
        bed,
        nozzle: 0.4,
        filament: 1.75,
        start,
        end: None,
        pause,
    };
    Some(match key {
        "small" => p([180.0, 180.0, 180.0], None, None),
        "medium" => p([220.0, 220.0, 250.0], None, None),
        "large" => p([256.0, 256.0, 256.0], None, None),
        "xl" => p([300.0, 300.0, 400.0], None, None),
        "ender3" => p([220.0, 220.0, 250.0], Some(ENDER3_START), None),
        "mk4" => p([250.0, 210.0, 220.0], Some(MK4_START), None),
        "klipper250" => p([250.0, 250.0, 250.0], Some(KLIPPER_START), Some("PAUSE")),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub nozzle_temp: f64,
    pub bed_temp: f64,
    pub fan: f64,
    pub density: f64,
    pub retract: f64,
}
pub const MATERIAL_KEYS: [&str; 4] = ["pla", "petg", "abs", "tpu"];
pub fn material(key: &str) -> Option<Material> {
    let m = |nozzle_temp, bed_temp, fan, density, retract| Material { nozzle_temp, bed_temp, fan, density, retract };
    Some(match key {
        "pla" => m(205.0, 60.0, 100.0, 1.24, 0.8),
        "petg" => m(235.0, 80.0, 40.0, 1.27, 1.0),
        "abs" => m(245.0, 100.0, 0.0, 1.04, 0.8),
        "tpu" => m(225.0, 45.0, 60.0, 1.21, 0.0),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Quality {
    pub layer: f64,
    pub walls: f64,
    pub top: f64,
    pub bottom: f64,
    pub speed: f64,
}
pub const QUALITY_KEYS: [&str; 3] = ["draft", "normal", "fine"];
pub fn quality(key: &str) -> Option<Quality> {
    let q = |layer, walls, top, bottom, speed| Quality { layer, walls, top, bottom, speed };
    Some(match key {
        "draft" => q(0.28, 2.0, 3.0, 3.0, 60.0),
        "normal" => q(0.2, 2.0, 4.0, 3.0, 50.0),
        "fine" => q(0.12, 3.0, 6.0, 5.0, 40.0),
        _ => return None,
    })
}

/// `defaultStart(printer)`: the printer's own start G-code, else the generic one.
pub fn default_start(p: &str) -> &'static str {
    printer(p).and_then(|x| x.start).unwrap_or(START)
}
/// `defaultEnd(printer)`.
pub fn default_end(p: &str) -> &'static str {
    printer(p).and_then(|x| x.end).unwrap_or(END)
}
/// `defaultPause(printer)`.
pub fn default_pause(p: &str) -> &'static str {
    printer(p).and_then(|x| x.pause).unwrap_or("M601")
}

/// One field of the Advanced group (`min` and `max` None for the line width, which follows the nozzle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdvField {
    pub key: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
    pub unit: &'static str,
    pub int: bool,
}
pub fn advanced() -> Vec<AdvField> {
    let f = |key, min: f64, max: f64, step, unit, int| AdvField { key, min: Some(min), max: Some(max), step, unit, int };
    vec![
        f("layer", 0.05, 0.8, 0.01, "mm", false),
        f("top", 0.0, 20.0, 1.0, "", true),
        f("bottom", 0.0, 20.0, 1.0, "", true),
        f("nozzle_temp", 150.0, 300.0, 1.0, "°C", true),
        f("bed_temp", 0.0, 120.0, 1.0, "°C", true),
        f("fan", 0.0, 100.0, 1.0, "%", false),
        f("retract", 0.0, 8.0, 0.1, "mm", false),
        f("speed", 5.0, 300.0, 1.0, "mm/s", false),
        f("firstSpeed", 5.0, 100.0, 1.0, "mm/s", false),
        f("outerSpeed", 5.0, 300.0, 1.0, "mm/s", false),
        f("infillSpeed", 5.0, 300.0, 1.0, "mm/s", false),
        f("travel", 20.0, 500.0, 5.0, "mm/s", false),
        f("retractSpeed", 5.0, 120.0, 1.0, "mm/s", false),
        f("zhop", 0.0, 2.0, 0.05, "mm", false),
        AdvField { key: "lineWidth", min: None, max: None, step: 0.01, unit: "mm", int: false },
        f("infillAngle", 0.0, 180.0, 5.0, "°", false),
    ]
}

/// JS `Number(v)` of a JSON value (absent = undefined = NaN).
pub fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::str_num(s),
        Some(Value::Array(a)) => match a.as_slice() {
            [] => 0.0,
            [Value::Number(n)] => n.as_f64().unwrap_or(f64::NAN),
            [Value::String(s)] => js::str_num(s),
            [Value::Bool(b)] => js::str_num(if *b { "true" } else { "false" }),
            [Value::Null] => 0.0,
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// `Number.isFinite(v)`: a number, and finite.
fn is_finite_num(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}

/// `num(v, lo, hi, d)`: a number clamped to the range, or `d`.
fn num(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    let n = to_number(v);
    if n.is_finite() { js::min(hi, js::max(lo, n)) } else { d }
}

/// G-code a person typed: plain ASCII lines only, a sane length.
fn lines(v: Option<&Value>, d: &str) -> String {
    match v {
        Some(Value::String(s)) if s.encode_utf16().count() < 8000 => {
            s.chars().filter(|c| ('\u{20}'..='\u{7e}').contains(c) || *c == '\n').collect()
        }
        _ => d.to_string(),
    }
}

/// `given(v)`: a box left empty (or never given) is not a value.
pub fn given(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) if s.is_empty() => false,
        _ => to_number(v).is_finite(),
    }
}

fn opt(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    if given(v) {
        let n = to_number(v);
        Some(js::min(hi, js::max(lo, n)))
    } else {
        None
    }
}

/// `cleanPauses(v)`: sorted, distinct heights in (0, 2000] to the micrometre, at most 20.
pub fn clean_pauses(v: Option<&Value>) -> Vec<f64> {
    let Some(Value::Array(a)) = v else { return Vec::new() };
    let mut out: Vec<f64> = Vec::new();
    for x in a {
        let n = to_number(Some(x));
        if n.is_finite() && n > 0.0 && n <= 2000.0 {
            let r = js::round(n * 1000.0) / 1000.0;
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(MAX_PAUSES);
    out
}

/// A region of different walls and infill: a box, or triangles (kept as the JSON the page stores).
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub walls: f64,
    pub infill: f64,
    pub tris: Option<Vec<Value>>,
    pub min: Option<[f64; 3]>,
    pub max: Option<[f64; 3]>,
}

fn point(p: Option<&Value>) -> Option<[f64; 3]> {
    let Some(Value::Array(a)) = p else { return None };
    if a.len() != 3 || !a.iter().all(|x| is_finite_num(Some(x))) {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

pub fn clean_regions(v: Option<&Value>) -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    let Some(Value::Array(a)) = v else { return out };
    for r in a {
        let Value::Object(r) = r else { continue };
        if out.len() >= MAX_REGIONS {
            continue;
        }
        let walls = js::round(num(r.get("walls"), 1.0, 20.0, 4.0));
        let infill = num(r.get("infill"), 0.0, 100.0, 40.0);
        if let Some(Value::Array(t)) = r.get("tris") {
            if !t.is_empty() {
                out.push(Region { walls, infill, tris: Some(t.clone()), min: None, max: None });
            }
        } else if let (Some(mn), Some(mx)) = (point(r.get("min")), point(r.get("max"))) {
            if (0..3).all(|k| mx[k] > mn[k]) {
                out.push(Region { walls, infill, tris: None, min: Some(mn), max: Some(mx) });
            }
        }
    }
    out
}

/// A cleaned job: always whole and in range.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub printer: String,
    pub material: String,
    pub quality: String,
    pub bed: [f64; 3],
    pub infill: f64,
    pub supports: bool,
    pub support_style: String,
    pub skirt: bool,
    pub brim: f64,
    pub bridges: bool,
    pub seam: String,
    pub start: String,
    pub end: String,
    pub nozzle: f64,
    pub filament: f64,
    pub nozzle_temp: f64,
    pub bed_temp: f64,
    pub fan: f64,
    pub density: f64,
    pub retract: f64,
    pub layer: f64,
    pub walls: f64,
    pub top: f64,
    pub bottom: f64,
    pub speed: f64,
    pub first_speed: Option<f64>,
    pub outer_speed: Option<f64>,
    pub infill_speed: Option<f64>,
    pub travel: Option<f64>,
    pub retract_speed: Option<f64>,
    pub zhop: f64,
    pub line_width: Option<f64>,
    pub infill_angle: f64,
    pub vase: bool,
    pub pauses: Vec<f64>,
    pub pause_gcode: String,
    pub regions: Vec<Region>,
}

/// `cleanJob(any)`: never fails; `None` and anything that is not an object read as an empty job.
pub fn clean_job(j: Option<&Value>) -> Job {
    let empty = Map::new();
    let o = match j {
        Some(Value::Object(m)) => m,
        _ => &empty,
    };
    let key = |k: &str, ok: &dyn Fn(&str) -> bool, d: &str| match o.get(k) {
        Some(Value::String(s)) if ok(s) => s.clone(),
        _ => d.to_string(),
    };
    let pr = key("printer", &|s| printer(s).is_some(), "medium");
    let ma = key("material", &|s| material(s).is_some(), "pla");
    let qu = key("quality", &|s| quality(s).is_some(), "normal");
    let (p, m, q) = (
        printer(&pr).unwrap_or(Printer { bed: [220.0, 220.0, 250.0], nozzle: 0.4, filament: 1.75, start: None, end: None, pause: None }),
        material(&ma),
        quality(&qu),
    );
    let m = m.unwrap_or(Material { nozzle_temp: 205.0, bed_temp: 60.0, fan: 100.0, density: 1.24, retract: 0.8 });
    let q = q.unwrap_or(Quality { layer: 0.2, walls: 2.0, top: 4.0, bottom: 3.0, speed: 50.0 });
    let bed = match o.get("bed") {
        Some(Value::Array(a)) if a.len() == 3 => {
            [num(Some(&a[0]), 50.0, 2000.0, p.bed[0]), num(Some(&a[1]), 50.0, 2000.0, p.bed[1]), num(Some(&a[2]), 50.0, 2000.0, p.bed[2])]
        }
        _ => p.bed,
    };
    let nozzle = num(o.get("nozzle"), 0.1, 1.2, p.nozzle);
    Job {
        bed,
        infill: num(o.get("infill"), 0.0, 100.0, 15.0),
        supports: truthy(o.get("supports")),
        support_style: if o.get("supportStyle") == Some(&Value::String("tree".into())) { "tree".into() } else { "columns".into() },
        skirt: o.get("skirt") != Some(&Value::Bool(false)),
        brim: num(o.get("brim"), 0.0, 20.0, 0.0),
        bridges: o.get("bridges") != Some(&Value::Bool(false)),
        seam: if o.get("seam") == Some(&Value::String("nearest".into())) { "nearest".into() } else { "aligned".into() },
        start: lines(o.get("start"), default_start(&pr)),
        end: lines(o.get("end"), default_end(&pr)),
        nozzle,
        filament: num(o.get("filament"), 1.0, 3.0, p.filament),
        nozzle_temp: js::round(num(o.get("nozzle_temp"), 150.0, 300.0, m.nozzle_temp)),
        bed_temp: js::round(num(o.get("bed_temp"), 0.0, 120.0, m.bed_temp)),
        fan: num(o.get("fan"), 0.0, 100.0, m.fan),
        density: m.density,
        retract: num(o.get("retract"), 0.0, 8.0, m.retract),
        layer: num(o.get("layer"), 0.05, 0.8, q.layer),
        walls: js::round(num(o.get("walls"), 1.0, 8.0, q.walls)),
        top: js::round(num(o.get("top"), 0.0, 20.0, q.top)),
        bottom: js::round(num(o.get("bottom"), 0.0, 20.0, q.bottom)),
        speed: num(o.get("speed"), 5.0, 300.0, q.speed),
        first_speed: opt(o.get("firstSpeed"), 5.0, 100.0),
        outer_speed: opt(o.get("outerSpeed"), 5.0, 300.0),
        infill_speed: opt(o.get("infillSpeed"), 5.0, 300.0),
        travel: opt(o.get("travel"), 20.0, 500.0),
        retract_speed: opt(o.get("retractSpeed"), 5.0, 120.0),
        zhop: if given(o.get("zhop")) { num(o.get("zhop"), 0.0, 2.0, 0.0) } else { 0.0 },
        line_width: opt(o.get("lineWidth"), 0.6 * nozzle, 2.0 * nozzle),
        infill_angle: if given(o.get("infillAngle")) { num(o.get("infillAngle"), 0.0, 180.0, 45.0) } else { 45.0 },
        vase: o.get("vase") == Some(&Value::Bool(true)),
        pauses: clean_pauses(o.get("pauses")),
        pause_gcode: lines(o.get("pauseGcode"), default_pause(&pr)),
        regions: clean_regions(o.get("regions")),
        printer: pr,
        material: ma,
        quality: qu,
    }
}

fn fill(text: &str, job: &Job) -> Vec<String> {
    let t = text
        .replace("{bed_temp}", &js::num_str(job.bed_temp))
        .replace("{nozzle_temp}", &js::num_str(job.nozzle_temp))
        .replace("{max_z}", &js::num_str(job.bed[2]));
    t.split('\n').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}
/// `startLines(job)`: the start G-code with {bed_temp} {nozzle_temp} {max_z} filled in.
pub fn start_lines(job: &Job) -> Vec<String> {
    fill(&job.start, job)
}
pub fn end_lines(job: &Job) -> Vec<String> {
    fill(&job.end, job)
}
pub fn pause_lines(job: &Job) -> Vec<String> {
    fill(&job.pause_gcode, job)
}

/// `effective(job)`: what is really printed (vase mode is one wall, no top, no infill, no supports).
pub fn effective(job: &Job) -> Job {
    if !job.vase {
        return job.clone();
    }
    Job { walls: 1.0, top: 0.0, bottom: js::max(1.0, job.bottom), infill: 0.0, supports: false, regions: Vec::new(), ..job.clone() }
}

/// `layerGrid(job)`: the heights of our slicer's layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerGrid {
    pub h: f64,
    pub first: f64,
}
pub fn layer_grid(job: &Job) -> LayerGrid {
    let h = job.layer;
    LayerGrid { h, first: js::max(h, js::min(0.3, job.nozzle * 0.75)) }
}
impl LayerGrid {
    pub fn top(&self, l: f64) -> f64 {
        self.first + l * self.h
    }
    pub fn cut(&self, l: f64) -> f64 {
        self.top(l) - (if l == 0.0 { self.first } else { self.h }) / 2.0
    }
    pub fn count(&self, height: f64) -> f64 {
        js::max(1.0, ((height - self.first) / self.h - 1e-6).ceil() + 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PauseAt {
    pub layer: f64,
    pub z: f64,
    pub height: f64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PauseLayers {
    pub at: Vec<PauseAt>,
    pub outside: usize,
}

/// `pauseLayers(job, height)`: a pause goes before the first layer whose middle is at or above it.
pub fn pause_layers(job: &Job, height: f64) -> PauseLayers {
    let g = layer_grid(job);
    let n = g.count(height);
    let mut out = PauseLayers::default();
    for &z in &job.pauses {
        let mut l = js::max(0.0, ((z - g.first) / g.h).floor() - 1.0);
        while l < n && g.cut(l) < z - 1e-6 {
            l += 1.0;
        }
        if l < 1.0 || l >= n {
            out.outside += 1;
            continue;
        }
        if !out.at.iter().any(|a| a.layer == l) {
            out.at.push(PauseAt { layer: l, z: js::round(g.top(l) * 1000.0) / 1000.0, height: z });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speeds {
    pub base: f64,
    pub outer: f64,
    pub infill: f64,
    pub travel: f64,
    pub retract_speed: f64,
    pub zhop: f64,
    pub width: f64,
    pub angle: f64,
}

/// `speedsOf(job, layer)`: the ONE place the speeds and widths are worked out (layer 0 = the first layer).
pub fn speeds_of(job: &Job, layer: f64) -> Speeds {
    let first = layer == 0.0;
    let travel = job.travel.unwrap_or(150.0);
    let retract_speed = job.retract_speed.unwrap_or(40.0);
    let base = if first { job.first_speed.unwrap_or_else(|| js::min(20.0, job.speed)) } else { job.speed };
    let typed_first = first && job.first_speed.is_some();
    let outer = if typed_first {
        base
    } else if first {
        base * 0.6
    } else {
        job.outer_speed.unwrap_or(base * 0.6)
    };
    let infill = if typed_first {
        base
    } else if first {
        js::min(base * 1.2, 120.0)
    } else {
        job.infill_speed.unwrap_or_else(|| js::min(base * 1.2, 120.0))
    };
    Speeds {
        base,
        outer,
        infill,
        travel,
        retract_speed,
        zhop: if job.vase { 0.0 } else { job.zhop },
        width: job.line_width.unwrap_or(job.nozzle * 1.1),
        angle: job.infill_angle,
    }
}

/// `advancedDefaults(job)`: what each Advanced box would use with nothing typed, in the Advanced group's order.
pub fn advanced_defaults(job: &Job) -> Vec<(&'static str, f64)> {
    let mut m = Map::new();
    m.insert("printer".into(), Value::String(job.printer.clone()));
    m.insert("material".into(), Value::String(job.material.clone()));
    m.insert("quality".into(), Value::String(job.quality.clone()));
    m.insert("nozzle".into(), Value::from(job.nozzle));
    let c = clean_job(Some(&Value::Object(m)));
    let (a, b) = (speeds_of(&c, 0.0), speeds_of(&c, 1.0));
    vec![
        ("layer", c.layer),
        ("top", c.top),
        ("bottom", c.bottom),
        ("nozzle_temp", c.nozzle_temp),
        ("bed_temp", c.bed_temp),
        ("fan", c.fan),
        ("retract", c.retract),
        ("speed", c.speed),
        ("firstSpeed", a.base),
        ("outerSpeed", b.outer),
        ("infillSpeed", b.infill),
        ("travel", b.travel),
        ("retractSpeed", b.retract_speed),
        ("zhop", 0.0),
        ("lineWidth", js::round(b.width * 1000.0) / 1000.0),
        ("infillAngle", 45.0),
    ]
}
