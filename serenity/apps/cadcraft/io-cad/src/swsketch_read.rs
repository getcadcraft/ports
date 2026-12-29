//! swsketch.js (0.17.0) backward: `readSwExport(json)` — the file the SolidWorks-side macro writes (format "cadcraft-sw-export", version 1),
//! checked before anything is drawn from it. The forward macro writer is in cc-gcons (`swsketch.rs`).
//!
//! The JS answers with `t(key, fills)`; here the error is the catalog key and its fills ([`SwError`]), for the caller's own catalog.
//! `loadSwSketch` (the sketch as the drawing) is not in this file (see the ledger).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js;
use serde_json::Value;
use std::collections::HashSet;

pub const LIM_FEATURES: usize = 5000;
pub const LIM_POINTS: usize = 50_000;
pub const LIM_SEGMENTS: usize = 50_000;
pub const LIM_RELATIONS: usize = 50_000;
pub const LIM_DIMENSIONS: usize = 20_000;
pub const LIM_GLOBALS: usize = 2000;
pub const LIM_EQUATIONS: usize = 5000;
/// the largest text taken (UTF-16 units)
pub const MAX_TEXT: usize = 50_000_000;

/// A fill of a message: text, or another message (`swsketch.bad`'s `what`).
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Text(String),
    Msg(Box<SwError>),
}
/// A catalog key with its fills.
#[derive(Clone, Debug, PartialEq)]
pub struct SwError {
    pub key: String,
    pub fills: Vec<(String, Fill)>,
}
impl SwError {
    fn new(key: &str) -> Self {
        SwError { key: key.into(), fills: Vec::new() }
    }
    fn with(key: &str, fills: Vec<(&str, Fill)>) -> Self {
        SwError { key: key.into(), fills: fills.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
    }
}

/// One sketch of an export.
#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    pub name: String,
    pub suppressed: bool,
    pub plane: Option<Value>,
    pub points: Vec<Value>,
    pub segments: Vec<Value>,
    pub relations: Vec<Value>,
    pub dimensions: Vec<Value>,
}
/// `{ ok: true, exp, sketches }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SwExport {
    pub exp: Value,
    pub sketches: Vec<Sketch>,
}

fn finite(v: Option<&Value>) -> bool {
    v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x.abs() < 1e9)
}
fn id_ok(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| (1..=60).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '@' | '-')))
}
fn in_set(set: &HashSet<String>, v: &Value) -> bool {
    v.as_str().is_some_and(|s| set.contains(s))
}
fn arr_len(v: Option<&Value>, max: usize) -> Option<&Vec<Value>> {
    v.and_then(Value::as_array).filter(|a| a.len() <= max)
}

/// `readSwExport(raw)` for text: a leading byte-order mark is dropped.
pub fn read_sw_export_text(raw: &str) -> Result<SwExport, SwError> {
    if raw.encode_utf16().count() > MAX_TEXT {
        return Err(SwError::new("swsketch.export_too_large"));
    }
    let v: Value =
        serde_json::from_str(raw.strip_prefix('\u{feff}').unwrap_or(raw)).map_err(|_| SwError::new("swsketch.file_not_readable_json"))?;
    read_sw_export(&v)
}

/// `readSwExport(raw)` for an object already parsed.
pub fn read_sw_export(j: &Value) -> Result<SwExport, SwError> {
    if j.get("format") != Some(&Value::String("cadcraft-sw-export".into())) || !(j.is_object() || j.is_array()) {
        return Err(SwError::new("swsketch.json_not_export_cadcraft"));
    }
    if j.get("version").and_then(Value::as_f64) != Some(1.0) {
        let v = j.get("version").map_or_else(|| "undefined".to_string(), js::to_js_string);
        return Err(SwError::with("swsketch.version", vec![("version", Fill::Text(js::slice16(&v, 10)))]));
    }
    if let Some(u) = j.get("units")
        && u != "mm"
    {
        return Err(SwError::new("swsketch.export_not_millimetres"));
    }
    let Some(features) = arr_len(j.get("features"), LIM_FEATURES) else { return Err(SwError::new("swsketch.export_has_no_feature")) };
    let mut sketches = Vec::new();
    for f in features {
        if !js::truthy(Some(f)) || f.get("type") != Some(&Value::String("sketch".into())) {
            continue;
        }
        let name = match f.get("name").and_then(Value::as_str) {
            Some(n) if !js::trim(n).is_empty() => n,
            _ => return Err(SwError::new("swsketch.sketch_export_has_no")),
        };
        let bad = |what: SwError| {
            SwError::with("swsketch.bad", vec![("name", Fill::Text(js::slice16(name, 60))), ("what", Fill::Msg(Box::new(what)))])
        };
        let list = |k: &str| -> Option<Vec<Value>> {
            match f.get(k) {
                None | Some(Value::Null) => Some(Vec::new()),
                Some(Value::Array(a)) => Some(a.clone()),
                _ => None,
            }
        };
        let (Some(pts), Some(segs), Some(rels), Some(dims)) = (list("points"), list("segments"), list("relations"), list("dimensions"))
        else {
            return Err(bad(SwError::new("swsketch.lists_bad_too_long")));
        };
        if pts.len() > LIM_POINTS || segs.len() > LIM_SEGMENTS || rels.len() > LIM_RELATIONS || dims.len() > LIM_DIMENSIONS {
            return Err(bad(SwError::new("swsketch.lists_bad_too_long")));
        }
        let (mut pids, mut sids): (HashSet<String>, HashSet<String>) = (HashSet::new(), HashSet::new());
        for p in &pts {
            let id = p.get("id");
            if !js::truthy(Some(p))
                || !id_ok(id)
                || id.and_then(Value::as_str).is_some_and(|s| pids.contains(s))
                || !finite(p.get("x"))
                || !finite(p.get("y"))
            {
                return Err(bad(SwError::new("swsketch.point_bad")));
            }
            pids.insert(js::to_js_string(&p["id"]));
        }
        for s in &segs {
            let id = s.get("id");
            if !js::truthy(Some(s)) || !id_ok(id) || id.and_then(Value::as_str).is_some_and(|i| sids.contains(i) || pids.contains(i)) {
                return Err(bad(SwError::new("swsketch.segment_bad")));
            }
            let what = |k: &str| Fill::Text(format!("{k} {}", js::to_js_string(&s["id"])));
            let has = |k: &str| s.get(k).is_some_and(|x| in_set(&pids, x));
            match s.get("type").and_then(Value::as_str) {
                Some("line") => {
                    if !has("a") || !has("b") {
                        return Err(bad(SwError::with("swsketch.bad.missing", vec![("what", what("line"))])));
                    }
                }
                Some("arc") => {
                    if !has("c") || !has("s") || !has("e") {
                        return Err(bad(SwError::with("swsketch.bad.missing", vec![("what", what("arc"))])));
                    }
                }
                Some("circle") => {
                    if !has("c") || !finite(s.get("r")) || !(s["r"].as_f64().unwrap_or(f64::NAN) > 0.0) {
                        return Err(bad(SwError::with("swsketch.bad.bad", vec![("what", what("circle"))])));
                    }
                }
                _ => return Err(bad(SwError::with("swsketch.bad.type", vec![("what", what("segment"))]))),
            }
            sids.insert(js::to_js_string(&s["id"]));
        }
        let ref_ok = |x: &Value| x == "O" || in_set(&pids, x) || in_set(&sids, x);
        for r in &rels {
            let refs = r.get("refs").and_then(Value::as_array);
            if !js::truthy(Some(r))
                || !r.get("type").is_some_and(Value::is_string)
                || refs.is_none_or(|a| a.len() > 3 || !a.iter().all(ref_ok))
            {
                return Err(bad(SwError::new("swsketch.relation_bad")));
            }
        }
        for d in &dims {
            let refs = d.get("refs").and_then(Value::as_array);
            let name_bad = d.get("name").is_some_and(|n| !n.is_string());
            if !js::truthy(Some(d))
                || !d.get("type").is_some_and(Value::is_string)
                || !finite(d.get("value"))
                || refs.is_none_or(|a| a.len() > 3 || !a.iter().all(ref_ok))
                || name_bad
            {
                return Err(bad(SwError::new("swsketch.dimension_bad")));
            }
        }
        sketches.push(Sketch {
            name: js::slice16(name, 120),
            suppressed: js::truthy(f.get("suppressed")),
            plane: f.get("plane").cloned(),
            points: pts,
            segments: segs,
            relations: rels,
            dimensions: dims,
        });
    }
    if sketches.is_empty() {
        return Err(SwError::new("swsketch.export_has_no_sketches"));
    }
    for (k, lim) in [("globals", LIM_GLOBALS), ("equations", LIM_EQUATIONS)] {
        if let Some(v) = j.get(k)
            && v.as_array().is_none_or(|a| a.len() > lim)
        {
            return Err(SwError::new(&format!("swsketch.bad.{k}")));
        }
    }
    Ok(SwExport { exp: j.clone(), sketches })
}

/// `ang(y, x)`: `atan2` in `[0, 2*pi)`.
pub fn ang(y: f64, x: f64) -> f64 {
    let a = y.atan2(x);
    if a < 0.0 { a + std::f64::consts::PI * 2.0 } else { a }
}
