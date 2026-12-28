//! The pieces of bodies.js and fill-surfaces.js (0.17.0) a file reader uses for the body features: the welding number tables and
//! defaults, `readSurfaceRef`, the steps of Panels (`readPanelSteps`) and a sketch as the cutting tool (`readSketchTool`).

use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::readers::Ctx;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// A welding number: `[field, language key, smallest, largest]`.
pub type WeldNumber = (&'static str, &'static str, f64, f64);
/// `WELD_NUMBERS`.
pub const WELD_NUMBERS: [WeldNumber; 6] = [
    ("leg", "ui.bodies.weld.leg", 0.1, 1000.0),
    ("width", "ui.bodies.weld.width", 0.1, 1000.0),
    ("height", "ui.bodies.weld.height", 0.1, 500.0),
    ("tackLength", "ui.bodies.weld.tack_length", 0.1, 1e5),
    ("pitch", "ui.bodies.weld.pitch", 0.1, 1e5),
    ("gap", "ui.bodies.weld.gap", 0.0, 100.0),
];
/// `WELD_STITCH_NUMBERS`.
pub const WELD_STITCH_NUMBERS: [WeldNumber; 2] =
    [("stitchLength", "ui.bodies.weld.stitch_length", 0.1, 1e5), ("stitchPitch", "ui.bodies.weld.stitch_pitch", 0.1, 1e5)];
/// `WELD_SPOT_NUMBERS`.
pub const WELD_SPOT_NUMBERS: [WeldNumber; 4] = [
    ("spotDiameter", "ui.bodies.weld.spot_diameter", 0.5, 100.0),
    ("spotInset", "ui.bodies.weld.spot_inset", 0.0, 1000.0),
    ("spotPitch", "ui.bodies.weld.spot_pitch", 0.5, 1e5),
    ("spotCount", "ui.bodies.weld.spot_count", 1.0, 500.0),
];
/// `WELD_SEAM_NUMBERS`.
pub const WELD_SEAM_NUMBERS: [WeldNumber; 3] = [
    ("seamWidth", "ui.bodies.weld.seam_width", 0.5, 50.0),
    ("seamInset", "ui.bodies.weld.seam_inset", 0.0, 1000.0),
    ("seamInto", "ui.bodies.weld.seam_into", 5.0, 95.0),
];
/// `WELD_FLARE_NUMBERS`.
pub const WELD_FLARE_NUMBERS: [WeldNumber; 1] = [("flareFill", "ui.bodies.weld.flare_fill", 0.5, 500.0)];
/// `WELD_PROJ_NUMBERS`.
pub const WELD_PROJ_NUMBERS: [WeldNumber; 6] = [
    ("projDiameter", "ui.bodies.weld.proj_diameter", 0.5, 50.0),
    ("projRing", "ui.bodies.weld.proj_ring", 0.2, 25.0),
    ("projLength", "ui.bodies.weld.proj_length", 0.5, 100.0),
    ("projWidth", "ui.bodies.weld.proj_width", 0.5, 50.0),
    ("projTurn", "ui.bodies.weld.proj_turn", -360.0, 360.0),
    ("projInto", "ui.bodies.weld.proj_into", 5.0, 95.0),
];
/// `WELD_PROJ_SHAPES`.
pub const WELD_PROJ_SHAPES: [&str; 3] = ["round", "ring", "oval"];
/// `WELD_STUD_NUMBERS`.
pub const WELD_STUD_NUMBERS: [WeldNumber; 2] =
    [("studDiameter", "ui.bodies.weld.stud_diameter", 1.0, 50.0), ("studLength", "ui.bodies.weld.stud_length", 1.0, 500.0)];
/// `WELD_ALONG_NUMBERS`.
pub const WELD_ALONG_NUMBERS: [WeldNumber; 2] = [("alongD", "mw1690.d", 0.1, 1000.0), ("alongTurn", "mw1690.turn", -360.0, 360.0)];
/// `WELD_MAX_OFF`.
pub const WELD_MAX_OFF: usize = 1000;
/// `WELD_MAX_PICKS`.
pub const WELD_MAX_PICKS: usize = 200;
/// `WELD_MAX_PASSES`.
pub const WELD_MAX_PASSES: f64 = 10.0;
/// `FILL_MAX_SURFACES`.
pub const FILL_MAX_SURFACES: usize = 30;

/// `WELD_STITCH_DEFAULTS`.
pub fn weld_stitch_defaults() -> Value {
    json!({"stitch": true, "stitchLength": 50, "stitchPitch": 150, "stitchSides": "chain"})
}
/// `WELD_SPOT_DEFAULTS`.
pub fn weld_spot_defaults() -> Value {
    json!({"spots": true, "spotDiameter": 6, "spotInset": 10, "spotBy": "pitch", "spotPitch": 40, "spotCount": 5})
}
/// `WELD_SEAM_DEFAULTS`.
pub fn weld_seam_defaults() -> Value {
    json!({"seam": true, "seamWidth": 5, "seamInset": 10, "seamShow": "nugget", "seamInto": 40})
}
/// `WELD_FLARE_DEFAULTS`.
pub fn weld_flare_defaults() -> Value {
    json!({"flare": true, "flareFill": 6})
}
/// `WELD_PROJ_DEFAULTS`.
pub fn weld_proj_defaults() -> Value {
    json!({"projections": true, "projSketch": "", "projShape": "round", "projDiameter": 5, "projRing": 1.5, "projLength": 8, "projWidth": 4, "projTurn": 0, "projInto": 40})
}
/// `WELD_PLUG_DEFAULTS`.
pub fn weld_plug_defaults() -> Value {
    json!({"plug": true, "studSketch": "", "studDiameter": 6, "studLength": 20})
}
/// `WELD_PLUG_KEYS`.
pub const WELD_PLUG_KEYS: [&str; 5] = ["plug", "studSketch", "studDiameter", "studLength", "plugDepth"];
/// `WELD_PICK_DEFAULTS`.
pub fn weld_pick_defaults() -> Value {
    json!({"picked": true, "picks": []})
}
/// `WELD_ALONG_DEFAULTS`.
pub fn weld_along_defaults() -> Value {
    json!({"along": [], "alongShape": "round", "alongD": 6, "alongTurn": 0})
}
/// `projUses(shape, k)`: which of the projection numbers a shape uses.
pub fn proj_uses(shape: &str, k: &str) -> bool {
    k == "projInto"
        || if k == "projDiameter" {
            shape != "oval"
        } else if k == "projRing" {
            shape == "ring"
        } else {
            shape == "oval"
        }
}

/// `readSurfaceRef(r)`: a surface reference from an untrusted file → a clean copy, or none when it is bad.
pub fn read_surface_ref(r: Option<&Value>) -> Option<Value> {
    let s = |v: Option<&Value>, max: usize| v.and_then(Value::as_str).filter(|x| !x.is_empty() && js::len16(x) <= max).is_some();
    let r = r.filter(|r| jv::truthy(Some(r)) && r.is_object())?;
    let key_ok = |k: &str| (1..=40).contains(&k.len()) && k.bytes().all(|c| c.is_ascii_alphanumeric());
    if !s(r.get("surface"), 64) {
        return None;
    }
    // `/^[A-Za-z0-9]{1,40}$/.test(r.key)` reads a number or null as its text
    if let Some(k) = r.get("key")
        && !key_ok(&js::string_of(Some(k)))
    {
        return None;
    }
    if r.get("name").is_some() && !s(r.get("name"), 200) {
        return None;
    }
    let mut o = Map::new();
    o.insert("surface".into(), r["surface"].clone());
    if let Some(k) = r.get("key") {
        o.insert("key".into(), k.clone());
    }
    if let Some(n) = r.get("name") {
        o.insert("name".into(), n.clone());
    }
    Some(Value::Object(o))
}

fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
/// `readPanelSteps(v)`: the steps of Panels from a body; fails on a bad one (`model.bodies.bad_step`).
pub fn read_panel_steps(v: &[Value]) -> Result<Vec<Value>, String> {
    let mut seen: HashSet<i64> = HashSet::new();
    let mut out = Vec::new();
    for s in v {
        let n = s.get("n").and_then(|x| jv::int(Some(x)));
        let dir = s.get("dir").and_then(Value::as_array).filter(|d| d.len() == 3 && d.iter().all(|x| jv::finite(Some(x)).is_some()));
        let len = dir.map_or(f64::NAN, |d| {
            let c = |i: usize| jv::finite(d.get(i)).unwrap_or(f64::NAN);
            js::hypot3(c(0), c(1), c(2))
        });
        let d_ok = matches!(s.get("d"), Some(Value::Null)) || jv::finite(s.get("d")).is_some();
        let t_ok = matches!(s.get("t"), None | Some(Value::Null)) || num(s.get("t"), 1e-6, 1e6);
        let setback = if jv::nullish(s.get("setback")) { Some(&Value::from(0)) } else { s.get("setback") };
        let ok = jv::truthy(Some(s))
            && s.is_object()
            && n.is_some_and(|n| (1.0..=9999.0).contains(&n) && !seen.contains(&(n as i64)))
            && dir.is_some()
            && d_ok
            && (len - 1.0).abs() < 1e-6
            && t_ok
            && num(setback, 0.0, 1e6);
        if !ok {
            return Err(t("model.bodies.bad_step", &[]));
        }
        seen.insert(n.unwrap_or(0.0) as i64);
        let mut o = Map::new();
        o.insert("n".into(), s["n"].clone());
        o.insert("dir".into(), s["dir"].clone());
        o.insert("d".into(), s.get("d").cloned().unwrap_or(Value::Null));
        o.insert("t".into(), s.get("t").cloned().unwrap_or(Value::Null));
        o.insert("setback".into(), if jv::nullish(s.get("setback")) { json!(0) } else { s["setback"].clone() });
        o.insert("skip".into(), Value::Bool(jv::is_true(s.get("skip"))));
        if let Some(name) = s.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()) {
            o.insert("name".into(), js::slice16(name, 80).into());
        }
        out.push(Value::Object(o));
    }
    Ok(out)
}

/// `readSketchTool(r, c)`: a sketch as the cutting tool: `{ kind: 'sketch', sketch: <id of a sketch of the file> }`.
pub fn read_sketch_tool(r: &Value, c: &Ctx) -> Result<Value, String> {
    let id = r.get("sketch").and_then(Value::as_str);
    match id {
        Some(s) if c.ids.contains(s) && c.types.get(s).is_some_and(|t| t == "sketch") => Ok(json!({"kind": "sketch", "sketch": s})),
        _ => Err(t("model.bodies.sketch_tool_bad", &[])),
    }
}
