//! env/env.js — the environment every solver reads (gravity, ambient pressure, ambient temperature): the presets, `readEnv`,
//! `envKey`, the unit helpers, `describeEnv`, `envProblems` and `applyEnv` (DOM-free). An environment is a JSON object
//! `{ v: 1, preset, g (m/s²), pressure (Pa, absolute), temperature (°C) }`; solver units are mm, N, MPa, °C.

use crate::{js, jv};
use serde_json::{Value, json};

pub type FR<T> = Result<T, String>;

pub const FORMAT: &str = "cc-env";
pub const VERSION: f64 = 1.0;

/// One preset: gravity (m/s²), pressure (Pa), temperature (°C), the published temperature swing and the source.
pub struct Preset {
    pub id: &'static str,
    pub g: f64,
    pub pressure: f64,
    pub temperature: f64,
    pub range: [f64; 2],
    pub source: &'static str,
}
pub const PRESETS: [Preset; 4] = [
    Preset {
        id: "earth",
        g: 9.80665,
        pressure: 101_325.0,
        temperature: 20.0,
        range: [-89.0, 57.0],
        source: "standard gravity (CGPM 1901), standard atmosphere (exact), 20 °C reference temperature (ISO 1)",
    },
    Preset {
        id: "moon",
        g: 1.62,
        pressure: 0.0,
        temperature: -23.0,
        range: [-173.0, 123.0],
        source: "NASA lunar fact sheet: surface gravity 1.62 m/s², mean surface temperature about 250 K, 100–396 K between night and day",
    },
    Preset {
        id: "mars",
        g: 3.71,
        pressure: 636.0,
        temperature: -63.0,
        range: [-143.0, 27.0],
        source: "NASA Mars fact sheet: surface gravity 3.71 m/s², mean surface pressure about 636 Pa, mean temperature about 210 K",
    },
    Preset {
        id: "orbit",
        g: 0.0,
        pressure: 0.0,
        temperature: 20.0,
        range: [-65.0, 125.0],
        source: "free fall (no apparent weight; tidal terms ignored); no ambient pressure; 20 °C is an assumed interior temperature, not a figure",
    },
];
/// `PRESET_IDS`: the four presets and 'custom'.
pub const PRESET_IDS: [&str; 5] = ["earth", "moon", "mars", "orbit", "custom"];

/// `PRESETS[id]`.
pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

const LIMITS: [(&str, f64, f64); 3] = [("g", 0.0, 1000.0), ("pressure", 0.0, 1e9), ("temperature", -273.15, 1e4)];

/// `newEnv(preset)`.
pub fn new_env(id: &str) -> FR<Value> {
    let p = preset(id)
        .ok_or_else(|| format!("Unknown environment \"{}\". Use earth, moon, mars, orbit, or custom values.", js::slice16(id, 40)))?;
    Ok(json!({"v": VERSION, "preset": id, "g": p.g, "pressure": p.pressure, "temperature": p.temperature}))
}

fn in_range(v: Option<&Value>, key: &str, what: &str) -> FR<f64> {
    let (lo, hi) = LIMITS.iter().find(|l| l.0 == key).map_or((0.0, 0.0), |l| (l.1, l.2));
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
        _ => Err(format!("{what} must be a number from {} to {}.", js::num_str(lo), js::num_str(hi))),
    }
}

/// `readEnv(raw)`: untrusted input → a clean environment (None for null / undefined) or the error.
pub fn read_env(raw: Option<&Value>) -> FR<Option<Value>> {
    let Some(raw) = raw.filter(|r| !r.is_null()) else { return Ok(None) };
    if !raw.is_object() {
        return Err("The environment must be an object.".to_string());
    }
    let id = match raw.get("preset") {
        None => "earth".to_string(),
        Some(Value::String(s)) if PRESET_IDS.contains(&s.as_str()) => s.clone(),
        Some(_) => return Err("Unknown environment preset.".to_string()),
    };
    let base = preset(if id == "custom" { "earth" } else { &id }).ok_or("Unknown environment preset.")?;
    let g = if raw.get("g").is_none() { base.g } else { in_range(raw.get("g"), "g", "Gravity")? };
    let pressure = if raw.get("pressure").is_none() { base.pressure } else { in_range(raw.get("pressure"), "pressure", "Pressure")? };
    let temperature =
        if raw.get("temperature").is_none() { base.temperature } else { in_range(raw.get("temperature"), "temperature", "Temperature")? };
    let mut out = json!({"v": VERSION, "preset": id, "g": g, "pressure": pressure, "temperature": temperature});
    if id != "custom" && (g != base.g || pressure != base.pressure || temperature != base.temperature) {
        jv::set(&mut out, "preset", json!("custom"));
    }
    Ok(Some(out))
}

fn field(env: &Value, k: &str) -> FR<f64> {
    match env.get(k) {
        None => Err("Cannot read properties of undefined (reading 'toPrecision')".to_string()),
        Some(Value::Null) => Err("Cannot read properties of null (reading 'toPrecision')".to_string()),
        Some(v) => jv::as_num(Some(v)).ok_or_else(|| "v.toPrecision is not a function".to_string()),
    }
}
fn f(env: &Value, k: &str) -> f64 {
    jv::n(env, k)
}

/// `envKey(env)`: a short stable string for caching.
pub fn env_key(env: Option<&Value>) -> FR<String> {
    let Some(env) = env.filter(|e| jv::truthy(Some(e))) else { return Ok("none".to_string()) };
    let mut parts = Vec::new();
    for k in ["g", "pressure", "temperature"] {
        parts.push(js::num_str(js::prec_num(field(env, k)?, 10)));
    }
    Ok(parts.join("|"))
}

/// `gravityMM(env)`: gravity in mm/s².
pub fn gravity_mm(env: &Value) -> f64 {
    f(env, "g") * 1000.0
}
/// `pressureMPa(env)`: ambient pressure in MPa.
pub fn pressure_mpa(env: &Value) -> f64 {
    f(env, "pressure") / 1e6
}
/// `gaugeMPa(env, absoluteMPa)`.
pub fn gauge_mpa(env: &Value, absolute_mpa: f64) -> f64 {
    absolute_mpa - pressure_mpa(env)
}
/// `weightN(env, kg)`.
pub fn weight_n(env: &Value, kg: f64) -> f64 {
    kg * f(env, "g")
}

/// `describeEnv(env)`: one line for the status area and the report.
pub fn describe_env(env: Option<&Value>) -> String {
    let Some(env) = env.filter(|e| jv::truthy(Some(e))) else {
        return "Standard gravity 9.81 m/s², temperature as set on each condition".to_string();
    };
    let (g, p, t) = (f(env, "g"), f(env, "pressure"), f(env, "temperature"));
    let gs = if g == 0.0 { "weightless".to_string() } else { format!("{} m/s²", js::fmt_fixed(g, 3)) };
    let ps = if p == 0.0 { "vacuum".to_string() } else { format!("{} kPa", js::fmt_fixed(p / 1000.0, 3)) };
    format!("{}: {gs}, {ps}, {} °C", js::string_of(env.get("preset")), js::fmt_fixed(t, 1))
}

fn mk(code: &str, severity: &str, key: &str, vars: Value, extra: Option<Value>) -> Value {
    let mut o = json!({
        "id": format!("partcraft.env:{code}:env"), "code": code, "severity": severity,
        "msg": {"key": format!("env.p.{key}"), "vars": vars},
        "about": [{"kind": "environment", "id": "env"}],
        "source": {"kind": "check", "name": "partcraft.env"},
    });
    if let (Some(e), Some(m)) = (extra, o.as_object_mut()) {
        if let Some(x) = e.as_object() {
            for (k, v) in x {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    o
}
/// `envProblems(env, ctx)`: the environment as Problems. ctx: { gravityLoads, absolutePressure, heatNeedsAmbient, material: { name, maxService? } }.
pub fn env_problems(env: Option<&Value>, ctx: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(env) = env.filter(|e| jv::truthy(Some(e))) else { return out };
    let (g, pr, t) = (f(env, "g"), f(env, "pressure"), f(env, "temperature"));
    let gl = jv::as_num(ctx.get("gravityLoads")).unwrap_or(f64::NAN);
    if g == 0.0 && gl > 0.0 {
        out.push(mk("env.orbit.gravity", "note", "orbit_gravity", json!({"n": jv::num(gl)}), None));
    }
    let ap = jv::as_num(ctx.get("absolutePressure")).unwrap_or(f64::NAN);
    if pr == 0.0 && ap > 0.0 {
        out.push(mk("env.vacuum.pressure", "warning", "vacuum_pressure", json!({"n": jv::num(ap)}), None));
    }
    if let Some(p) = env.get("preset").and_then(Value::as_str).and_then(preset) {
        if t < p.range[0] || t > p.range[1] {
            out.push(mk(
                "env.temp.range",
                "warning",
                "temp_range",
                json!({"T": jv::num(t), "lo": p.range[0], "hi": p.range[1], "world": p.id}),
                Some(json!({"req": {"op": "between", "value": p.range, "unit": "°C"}, "found": {"value": jv::num(t), "unit": "°C"}})),
            ));
        }
    }
    let mat = ctx.get("material").filter(|m| jv::truthy(Some(m)));
    if let Some(svc) = mat.and_then(|m| jv::as_num(m.get("maxService"))) {
        if t > svc {
            let name = mat.and_then(|m| m.get("name")).filter(|n| jv::truthy(Some(n))).map_or_else(|| json!(""), Clone::clone);
            out.push(mk(
                "env.temp.service",
                "warning",
                "temp_service",
                json!({"T": jv::num(t), "max": jv::num(svc), "material": name}),
                Some(json!({"req": {"op": "<=", "value": jv::num(svc), "unit": "°C"}, "found": {"value": jv::num(t), "unit": "°C"}})),
            ));
        }
    }
    out
}

/// `applyEnv(job)`: a copy of the job with everything the environment decides filled in (gravity loads without their own g,
/// absolute pressure loads → gauge, heat convection / radiation without Tamb, a thermal load without Tref). A job with no
/// `env` comes back as it came; a second call finds nothing left to fill.
pub fn apply_env(job: &Value) -> FR<Value> {
    let Some(env) = job.get("env").filter(|e| jv::truthy(Some(e))) else { return Ok(job.clone()) };
    let key = env_key(Some(env))?;
    if job.get("envApplied").and_then(Value::as_str) == Some(key.as_str()) {
        return Ok(job.clone());
    }
    let mut out = job.clone();
    jv::set(&mut out, "envApplied", json!(key));
    if let Some(loads) = job.get("bcs").and_then(|b| b.get("loads")).and_then(Value::as_array) {
        let mapped: Vec<Value> = loads
            .iter()
            .map(|l| {
                let ty = l.get("type").and_then(Value::as_str);
                if ty == Some("gravity") && jv::nullish(l.get("g")) {
                    let mut o = l.clone();
                    jv::set(&mut o, "g", jv::num(gravity_mm(env)));
                    return o;
                }
                if ty == Some("pressure") && l.get("absolute") == Some(&Value::Bool(true)) {
                    let mut o = l.clone();
                    jv::del(&mut o, "absolute");
                    jv::set(&mut o, "p", jv::num(gauge_mpa(env, jv::as_num(l.get("p")).unwrap_or(f64::NAN))));
                    if let Some(p) = l.get("p") {
                        jv::set(&mut o, "gaugeOf", p.clone());
                    }
                    return o;
                }
                l.clone()
            })
            .collect();
        if let Some(b) = out.get_mut("bcs") {
            jv::set(b, "loads", Value::Array(mapped));
        }
    }
    if let Some(heat) = job.get("heat").and_then(Value::as_array) {
        let mapped: Vec<Value> = heat
            .iter()
            .map(|h| {
                let ty = h.get("type").and_then(Value::as_str);
                if (ty == Some("convection") || ty == Some("radiation")) && jv::nullish(h.get("Tamb")) {
                    let mut o = h.clone();
                    jv::set(&mut o, "Tamb", jv::num(f(env, "temperature")));
                    return o;
                }
                h.clone()
            })
            .collect();
        jv::set(&mut out, "heat", Value::Array(mapped));
    }
    if let Some(tl) = job.get("thermalLoad").filter(|t| jv::truthy(Some(t))) {
        if jv::nullish(tl.get("Tref")) {
            // `{ ...tl, Tref }`: spreading a non-object (a number, a string) adds nothing
            let mut o = if tl.is_object() { tl.clone() } else { json!({}) };
            jv::set(&mut o, "Tref", jv::num(f(env, "temperature")));
            jv::set(&mut out, "thermalLoad", o);
        }
    }
    Ok(out)
}
