//! screw-sizes.js — holes sized by their screw (0.14 MW.159, 0.17.0; DOM-free). A hole feature (a JSON object) may carry `screw`
//! ('M4'), `fit` (close | normal | loose) and `typed` (the names of sizes the person typed over); `apply_screw` writes the table's
//! figures into the sizes not typed over. The tables are the JS's (ISO 273, ISO 4762, ISO 10642, ISO 4032, ASME B18.2.8 …).

use crate::js;
use crate::jv;
use serde_json::Value;

pub const SCREW_SIZES: [&str; 26] = [
    "M2", "M2.5", "M3", "M3.5", "M4", "M4.5", "M5", "M6", "M8", "M10", "M12", "M14", "M16", "M18", "M20", "M22", "M24", "M27", "M30",
    "M33", "M36", "M39", "M42", "M45", "M48", "M52",
];
pub const ADDED_SIZES: [&str; 14] = ["M3.5", "M4.5", "M14", "M18", "M22", "M27", "M30", "M33", "M36", "M39", "M42", "M45", "M48", "M52"];
pub const FITS: [&str; 3] = ["close", "normal", "loose"];
pub const NUT_GAP: f64 = 0.2;
pub const INCH_SIZES: [&str; 20] =
    ["#0", "#1", "#2", "#3", "#4", "#5", "#6", "#8", "#10", "#12", "1/4", "5/16", "3/8", "7/16", "1/2", "9/16", "5/8", "3/4", "7/8", "1"];
pub const INCH_FLAT_ANGLE: f64 = 82.0;
pub const CLEAR_KINDS: [&str; 3] = ["simple", "cbore", "csink"];
pub const CBORE_EXTRA_DEPTH: f64 = 0.4;
pub const SCREW_KINDS: [&str; 7] = ["simple", "cbore", "csink", "nut", "insert", "selftap", "rivetnut"];
pub const FIT_KINDS: [&str; 4] = ["simple", "cbore", "csink", "nut"];
pub const NEW_KINDS: [&str; 4] = ["nut", "insert", "selftap", "rivetnut"];
pub const SCREW_FIELDS: [&str; 8] = ["d", "depth", "cboreD", "cboreDepth", "csinkD", "csinkAngle", "nutAF", "nutDepth"];

/// CLEARANCE (ISO 273): [close, normal, loose].
pub fn clearance(size: &str) -> Option<[f64; 3]> {
    Some(match size {
        "M2" => [2.2, 2.4, 2.6],
        "M2.5" => [2.7, 2.9, 3.1],
        "M3" => [3.2, 3.4, 3.6],
        "M4" => [4.3, 4.5, 4.8],
        "M5" => [5.3, 5.5, 5.8],
        "M6" => [6.4, 6.6, 7.0],
        "M8" => [8.4, 9.0, 10.0],
        "M10" => [10.5, 11.0, 12.0],
        "M12" => [13.0, 13.5, 14.5],
        "M16" => [17.0, 17.5, 18.5],
        "M20" => [21.0, 22.0, 24.0],
        "M24" => [25.0, 26.0, 28.0],
        "M3.5" => [3.7, 3.9, 4.2],
        "M4.5" => [4.8, 5.0, 5.3],
        "M14" => [15.0, 15.5, 16.5],
        "M18" => [19.0, 20.0, 21.0],
        "M22" => [23.0, 24.0, 26.0],
        "M27" => [28.0, 30.0, 32.0],
        "M30" => [31.0, 33.0, 35.0],
        "M33" => [34.0, 36.0, 38.0],
        "M36" => [37.0, 39.0, 42.0],
        "M39" => [40.0, 42.0, 45.0],
        "M42" => [43.0, 45.0, 48.0],
        "M45" => [46.0, 48.0, 52.0],
        "M48" => [50.0, 52.0, 56.0],
        "M52" => [54.0, 56.0, 62.0],
        _ => return None,
    })
}
/// CAP_HEAD (ISO 4762): [head diameter, head height].
pub fn cap_head(size: &str) -> Option<[f64; 2]> {
    Some(match size {
        "M2" => [3.8, 2.0],
        "M2.5" => [4.5, 2.5],
        "M3" => [5.5, 3.0],
        "M4" => [7.0, 4.0],
        "M5" => [8.5, 5.0],
        "M6" => [10.0, 6.0],
        "M8" => [13.0, 8.0],
        "M10" => [16.0, 10.0],
        "M12" => [18.0, 12.0],
        "M16" => [24.0, 16.0],
        "M20" => [30.0, 20.0],
        "M24" => [36.0, 24.0],
        "M14" => [21.0, 14.0],
        "M30" => [45.0, 30.0],
        "M36" => [54.0, 36.0],
        "M42" => [63.0, 42.0],
        "M48" => [72.0, 48.0],
        _ => return None,
    })
}
/// FLAT_HEAD (ISO 10642): the head diameter at the sharp corner.
pub fn flat_head(size: &str) -> Option<f64> {
    Some(match size {
        "M3" => 6.72,
        "M4" => 8.96,
        "M5" => 11.2,
        "M6" => 13.44,
        "M8" => 17.92,
        "M10" => 22.4,
        "M12" => 26.88,
        "M14" => 30.8,
        "M16" => 33.6,
        "M20" => 40.32,
        _ => return None,
    })
}
/// HEX_NUT (ISO 4032): [width across flats, thickness].
pub fn hex_nut(size: &str) -> Option<[f64; 2]> {
    Some(match size {
        "M2" => [4.0, 1.6],
        "M2.5" => [5.0, 2.0],
        "M3" => [5.5, 2.4],
        "M4" => [7.0, 3.2],
        "M5" => [8.0, 4.7],
        "M6" => [10.0, 5.2],
        "M8" => [13.0, 6.8],
        "M10" => [16.0, 8.4],
        "M12" => [18.0, 10.8],
        "M16" => [24.0, 14.8],
        "M20" => [30.0, 18.0],
        "M24" => [36.0, 21.5],
        "M3.5" => [6.0, 2.8],
        "M14" => [21.0, 12.8],
        "M18" => [27.0, 15.8],
        "M22" => [34.0, 19.4],
        "M27" => [41.0, 23.8],
        "M30" => [46.0, 25.6],
        "M33" => [50.0, 28.7],
        "M36" => [55.0, 31.0],
        "M39" => [60.0, 33.4],
        "M42" => [65.0, 34.0],
        "M45" => [70.0, 36.0],
        "M48" => [75.0, 38.0],
        "M52" => [80.0, 42.0],
        _ => return None,
    })
}
/// THIN_NUT: a thin hex nut's thickness.
pub fn thin_nut(size: &str) -> Option<f64> {
    Some(match size {
        "M2" => 1.2,
        "M2.5" => 1.6,
        "M3" => 1.8,
        "M4" => 2.2,
        "M5" => 2.7,
        "M6" => 3.2,
        "M8" => 4.0,
        "M10" => 5.0,
        "M12" => 6.0,
        "M16" => 8.0,
        "M20" => 10.0,
        "M24" => 12.0,
        "M3.5" => 2.0,
        "M14" => 7.0,
        "M18" => 9.0,
        "M22" => 11.0,
        "M27" => 13.5,
        "M30" => 15.0,
        "M33" => 16.5,
        "M36" => 18.0,
        "M39" => 19.5,
        "M42" => 21.0,
        "M45" => 22.5,
        "M48" => 24.0,
        "M52" => 26.0,
        _ => return None,
    })
}
/// INCH_DIA: the major diameters, inches.
pub fn inch_dia(size: &str) -> Option<f64> {
    Some(match size {
        "#0" => 0.06,
        "#1" => 0.073,
        "#2" => 0.086,
        "#3" => 0.099,
        "#4" => 0.112,
        "#5" => 0.125,
        "#6" => 0.138,
        "#8" => 0.164,
        "#10" => 0.19,
        "#12" => 0.216,
        "1/4" => 0.25,
        "5/16" => 0.3125,
        "3/8" => 0.375,
        "7/16" => 0.4375,
        "1/2" => 0.5,
        "9/16" => 0.5625,
        "5/8" => 0.625,
        "3/4" => 0.75,
        "7/8" => 0.875,
        "1" => 1.0,
        _ => return None,
    })
}
/// INCH_CAP_HEAD (ASME B18.3), inches: [head diameter, head height]. No entry: #12.
pub fn inch_cap_head(size: &str) -> Option<[f64; 2]> {
    Some(match size {
        "#0" => [0.096, 0.06],
        "#1" => [0.118, 0.073],
        "#2" => [0.14, 0.086],
        "#3" => [0.161, 0.099],
        "#4" => [0.183, 0.112],
        "#5" => [0.205, 0.125],
        "#6" => [0.226, 0.138],
        "#8" => [0.27, 0.164],
        "#10" => [0.312, 0.19],
        "1/4" => [0.375, 0.25],
        "5/16" => [0.469, 0.3125],
        "3/8" => [0.562, 0.375],
        "7/16" => [0.656, 0.4375],
        "1/2" => [0.75, 0.5],
        "9/16" => [0.844, 0.5625],
        "5/8" => [0.938, 0.625],
        "3/4" => [1.125, 0.75],
        "7/8" => [1.312, 0.875],
        "1" => [1.5, 1.0],
        _ => return None,
    })
}
/// INCH_FLAT_HEAD: the diameter at the sharp corner, inches (our starting values).
pub fn inch_flat_head(size: &str) -> Option<f64> {
    Some(match size {
        "#0" => 0.12,
        "#1" => 0.146,
        "#2" => 0.172,
        "#3" => 0.198,
        "#4" => 0.224,
        "#5" => 0.25,
        "#6" => 0.276,
        "#8" => 0.328,
        "#10" => 0.38,
        "#12" => 0.432,
        "1/4" => 0.5,
        "5/16" => 0.625,
        "3/8" => 0.75,
        "7/16" => 0.812,
        "1/2" => 0.875,
        "9/16" => 1.0,
        "5/8" => 1.125,
        "3/4" => 1.375,
        "7/8" => 1.625,
        "1" => 1.875,
        _ => return None,
    })
}
/// INCH_CLEARANCE_TABLE (ASME B18.2.8), inches [close, normal, loose]. #12 and 9/16 are not listed.
pub fn inch_clearance_table(size: &str) -> Option<[f64; 3]> {
    Some(match size {
        "#0" => [0.067, 0.076, 0.094],
        "#1" => [0.081, 0.089, 0.104],
        "#2" => [0.094, 0.102, 0.116],
        "#3" => [0.106, 0.116, 0.128],
        "#4" => [0.12, 0.128, 0.144],
        "#5" => [0.141, 0.156, 0.172],
        "#6" => [0.154, 0.17, 0.185],
        "#8" => [0.18, 0.196, 0.213],
        "#10" => [0.206, 0.221, 0.238],
        "1/4" => [0.266, 0.281, 0.297],
        "5/16" => [0.328, 0.344, 0.359],
        "3/8" => [0.391, 0.406, 0.422],
        "7/16" => [0.453, 0.469, 0.484],
        "1/2" => [0.531, 0.562, 0.609],
        "5/8" => [0.656, 0.688, 0.734],
        "3/4" => [0.781, 0.812, 0.906],
        "7/8" => [0.906, 0.938, 1.031],
        "1" => [1.031, 1.094, 1.156],
        _ => return None,
    })
}
/// INCH_FLAT_HEAD_TABLE (ASME B18.6.3): the largest head diameter at the sharp corner, inches.
pub fn inch_flat_head_table(size: &str) -> Option<f64> {
    Some(match size {
        "#0" => 0.119,
        "#1" => 0.146,
        "#2" => 0.172,
        "#3" => 0.199,
        "#4" => 0.225,
        "#5" => 0.252,
        "#6" => 0.279,
        "#8" => 0.332,
        "#10" => 0.385,
        "#12" => 0.438,
        "1/4" => 0.507,
        "5/16" => 0.635,
        "3/8" => 0.762,
        "7/16" => 0.812,
        "1/2" => 0.875,
        _ => return None,
    })
}
/// `rivetNut(size).hole` (rivet-nut.js RIVET_NUTS, M3 to M10 only).
pub fn rivet_nut_hole(size: &str) -> Option<f64> {
    Some(match size {
        "M3" => 5.0,
        "M4" => 6.0,
        "M5" => 7.0,
        "M6" => 9.0,
        "M8" => 11.0,
        "M10" => 13.0,
        _ => return None,
    })
}

/// A hole that says its clearance comes from the standard's table.
pub fn uses_clear_table(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "hole") && jv::is_str(f.get("clearFrom"), "table"))
}
pub fn is_inch(size: &str) -> bool {
    INCH_SIZES.contains(&size)
}
/// Our clearance rule for inch screws: [close, normal, loose] in mm.
pub fn inch_clearance(size: &str) -> Option<[f64; 3]> {
    let d = inch_dia(size)?;
    let r = |v: f64| round(v * 25.4);
    Some([r(d + js::max(0.006, d / 32.0)), r(d + js::max(0.012, d / 16.0)), r(d + js::max(0.024, 3.0 * d / 32.0))])
}
pub fn is_size(size: &str) -> bool {
    SCREW_SIZES.contains(&size) || is_inch(size)
}
/// `isSize` of a JSON value (a string).
pub fn is_size_value(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(is_size)
}
/// A hole for an inch screw, or with a taper.
pub fn uses_inch_or_taper(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| {
        jv::is_str(f.get("type"), "hole")
            && (f.get("screw").and_then(Value::as_str).is_some_and(is_inch)
                || (jv::is_str(f.get("kind"), "simple") && jv::truthy(f.get("taper"))))
    })
}
pub fn cbore_allowance(nominal: f64) -> f64 {
    if nominal <= 5.0 { 0.5 } else { 1.0 }
}
/// `+v.toFixed(4)`.
fn round(v: f64) -> f64 {
    js::fixed_num(v, 4)
}
/// The screw's nominal diameter, mm (NaN for a size not in the tables).
pub fn nominal_of(size: &str) -> f64 {
    if SCREW_SIZES.contains(&size) {
        size.get(1..).map_or(f64::NAN, js::str_num)
    } else if is_inch(size) {
        inch_dia(size).map_or(f64::NAN, |d| round(d * 25.4))
    } else {
        f64::NAN
    }
}
/// Heat-set insert hole → [diameter, depth], or None above M8.
pub fn insert_hole(size: &str) -> Option<[f64; 2]> {
    let n = nominal_of(size);
    if n <= 8.0 {
        let extra = if n <= 3.0 {
            1.0
        } else if n <= 5.0 {
            1.6
        } else {
            2.0
        };
        Some([round(n + extra), round(1.5 * n + 1.0)])
    } else {
        None
    }
}
/// The undersized hole a screw cuts its own thread into, or None above M8.
pub fn self_tap_hole(size: &str) -> Option<f64> {
    if nominal_of(size) <= 8.0 { Some(round(0.85 * nominal_of(size))) } else { None }
}

fn text<'a>(f: &'a Value, k: &str) -> &'a str {
    f.get(k).and_then(Value::as_str).unwrap_or("")
}
fn fit_index(f: &Value) -> usize {
    let fit = if jv::truthy(f.get("fit")) { text(f, "fit") } else { "normal" };
    FITS.iter().position(|x| *x == fit).unwrap_or(0)
}

/// What the table says for this hole → `[(field, value)]` in the JS's key order, or None (no screw, or no figures for this type and size).
pub fn screw_values(f: &Value) -> Option<Vec<(&'static str, f64)>> {
    let s = f.get("screw").and_then(Value::as_str).filter(|s| !s.is_empty() && is_size(s))?;
    let kind = text(f, "kind");
    if !SCREW_KINDS.contains(&kind) {
        return None;
    }
    if kind == "rivetnut" {
        return rivet_nut_hole(s).map(|h| vec![("d", h)]);
    }
    if is_inch(s) {
        return inch_values(f, s);
    }
    let d = clearance(s)?.get(fit_index(f)).copied()?;
    match kind {
        "simple" => Some(vec![("d", d)]),
        "cbore" => cap_head(s).map(|c| {
            vec![("d", d), ("cboreD", round(c[0] + cbore_allowance(nominal_of(s)))), ("cboreDepth", round(c[1] + CBORE_EXTRA_DEPTH))]
        }),
        "csink" => flat_head(s).map(|h| vec![("d", d), ("csinkD", h), ("csinkAngle", 90.0)]),
        "nut" => {
            let h = hex_nut(s)?;
            let gap = if jv::nullish(f.get("gap")) { NUT_GAP } else { jv::n(f, "gap") };
            let thick = if jv::truthy(f.get("nutThin")) { thin_nut(s).unwrap_or(f64::NAN) } else { h[1] };
            Some(vec![("d", d), ("nutAF", round(h[0] + 2.0 * gap)), ("nutDepth", round(thick + gap))])
        }
        "insert" => insert_hole(s).map(|v| vec![("d", v[0]), ("depth", v[1])]),
        _ => self_tap_hole(s).map(|v| vec![("d", v)]),
    }
}

/// The figures of a hole for a Unified inch screw (0.14 MW.340).
fn inch_values(f: &Value, s: &str) -> Option<Vec<(&'static str, f64)>> {
    let from_table = jv::is_str(f.get("clearFrom"), "table");
    let k = fit_index(f);
    let listed = if from_table { inch_clearance_table(s) } else { None };
    let d = match listed {
        Some(l) => round(l.get(k).copied().unwrap_or(f64::NAN) * 25.4),
        None => inch_clearance(s)?.get(k).copied()?,
    };
    match text(f, "kind") {
        "simple" => Some(vec![("d", d)]),
        "nut" => None,
        "cbore" => inch_cap_head(s).map(|c| {
            vec![
                ("d", d),
                ("cboreD", round(c[0] * 25.4 + cbore_allowance(nominal_of(s)))),
                ("cboreDepth", round(c[1] * 25.4 + CBORE_EXTRA_DEPTH)),
            ]
        }),
        "csink" => {
            let head = (if from_table { inch_flat_head_table(s) } else { None }).or_else(|| inch_flat_head(s)).unwrap_or(f64::NAN);
            Some(vec![("d", d), ("csinkD", round(head * 25.4)), ("csinkAngle", INCH_FLAT_ANGLE)])
        }
        "insert" => insert_hole(s).map(|v| vec![("d", v[0]), ("depth", v[1])]),
        _ => self_tap_hole(s).map(|v| vec![("d", v)]),
    }
}

pub fn is_typed(f: &Value, field: &str) -> bool {
    jv::arr(f.get("typed")).iter().any(|x| x.as_str() == Some(field))
}

/// Write the table's figures into every sized field not typed over.
pub fn apply_screw(f: &mut Value) {
    if let Some(v) = screw_values(f) {
        for (k, x) in v {
            if !is_typed(f, k) {
                jv::set(f, k, jv::num(x));
            }
        }
    }
}
/// The person typed this field: keep it.
pub fn type_over(f: &mut Value, field: &str) {
    if jv::truthy(f.get("screw")) && SCREW_FIELDS.contains(&field) && !is_typed(f, field) {
        let mut t: Vec<Value> = jv::arr(f.get("typed")).to_vec();
        t.push(Value::String(field.to_string()));
        jv::set(f, "typed", Value::Array(t));
    }
}
pub fn back_to_table(f: &mut Value, field: &str) {
    if jv::truthy(f.get("typed")) {
        let kept: Vec<Value> = jv::arr(f.get("typed")).iter().filter(|x| x.as_str() != Some(field)).cloned().collect();
        if kept.is_empty() {
            jv::del(f, "typed");
        } else {
            jv::set(f, "typed", Value::Array(kept));
        }
    }
    apply_screw(f);
}
/// Pick a screw size (None = none: the numbers stay as they are and the screw leaves the feature).
pub fn set_screw(f: &mut Value, size: Option<&str>) {
    let Some(size) = size.filter(|s| !s.is_empty()) else {
        for k in ["screw", "fit", "typed", "clearFrom"] {
            jv::del(f, k);
        }
        return;
    };
    if !is_inch(size) {
        jv::del(f, "clearFrom");
    } else if !f.get("screw").and_then(Value::as_str).is_some_and(is_inch) {
        jv::set(f, "clearFrom", "table".into());
    }
    jv::set(f, "screw", size.into());
    if !jv::truthy(f.get("fit")) {
        jv::set(f, "fit", "normal".into());
    }
    apply_screw(f);
}
/// The numbers a nut pocket needs, when the feature has none yet.
pub fn nut_defaults(f: &mut Value) {
    if jv::nullish(f.get("gap")) {
        jv::set(f, "gap", jv::num(NUT_GAP));
    }
    if jv::nullish(f.get("turn")) {
        jv::set(f, "turn", jv::num(0.0));
    }
    let gap = jv::n(f, "gap");
    if jv::nullish(f.get("nutAF")) {
        let d = if jv::truthy(f.get("d")) { jv::n(f, "d") } else { 0.0 };
        jv::set(f, "nutAF", jv::num(round(js::max(10.0 + 2.0 * gap, d * 1.7))));
    }
    if jv::nullish(f.get("nutDepth")) {
        jv::set(f, "nutDepth", jv::num(round(5.2 + gap)));
    }
}
/// Change the hole's type.
pub fn set_hole_kind(f: &mut Value, kind: &str) {
    jv::set(f, "kind", kind.into());
    if NEW_KINDS.contains(&kind) && !jv::truthy(f.get("screw")) {
        jv::set(f, "screw", "M3".into());
        jv::set(f, "fit", "normal".into());
    }
    if kind == "nut" {
        nut_defaults(f);
    }
    if kind == "insert" {
        jv::set(f, "through", false.into());
    }
    if kind == "rivetnut" {
        jv::set(f, "through", true.into());
        for k in ["taper", "far", "printShape"] {
            jv::del(f, k);
        }
    } else {
        jv::del(f, "grip");
    }
    apply_screw(f);
}
/// After inputs were written from outside the panel: a size given that is not the table's counts as typed over.
pub fn settle_screw(f: &mut Value, given: &[&str]) {
    if !jv::is_str(f.get("type"), "hole") {
        return;
    }
    if jv::is_str(f.get("kind"), "nut") {
        nut_defaults(f);
    }
    if !jv::truthy(f.get("screw")) {
        if given.contains(&"screw") {
            set_screw(f, None);
        }
        return;
    }
    let v = screw_values(f);
    if let Some(v) = v
        && !given.contains(&"typed")
    {
        for k in given {
            if let Some((_, x)) = v.iter().find(|(name, _)| name == k)
                && jv::as_num(f.get(k)) != Some(*x)
            {
                type_over(f, k);
            }
        }
    }
    apply_screw(f);
}
