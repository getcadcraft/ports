//! io/mesh-unit.js (0.16 MW.1714) and the pure part of usd-up-mc.js (MW.1695): the unit of the mesh files ModelCraft saves, and the up axis of the USD files.
//! The model is in meters and Z up. The remembered choices (kept in the browser's storage) and the English fallback words are the page's.

/// `UNIT_CHOICES`.
pub const UNIT_CHOICES: [&str; 4] = ["auto", "mm", "m", "in"];
/// `UNIT_TABLE`: the unit each format was always written in.
pub const UNIT_TABLE: [(&str, &str); 5] = [("stl", "mm"), ("obj", "m"), ("wrl", "m"), ("amf", "mm"), ("3mf", "mm")];
/// `UNIT_WORD`: the unit as the formats that spell it write it.
pub const UNIT_WORD: [(&str, &str); 3] = [("mm", "millimeters"), ("m", "meters"), ("in", "inches")];
/// `UNIT_AMF`: the unit as AMF spells it.
pub const UNIT_AMF: [(&str, &str); 3] = [("mm", "millimeter"), ("m", "meter"), ("in", "inch")];

/// `cleanUnit(v)`: a choice that is none of the four is `auto`.
pub fn clean_unit(v: &str) -> &'static str {
    UNIT_CHOICES.iter().copied().find(|c| *c == v).unwrap_or("auto")
}

/// `unitFor(kind, choice)` → `mm`, `m` or `in`: `auto` is the unit the format was always written in.
pub fn unit_for(kind: &str, choice: &str) -> &'static str {
    let c = clean_unit(choice);
    if c != "auto" {
        return c;
    }
    UNIT_TABLE.iter().find(|(k, _)| *k == kind).map_or("mm", |(_, u)| u)
}

/// `perMeter(u)`: how many of the unit make a meter.
pub fn per_meter(u: &str) -> f64 {
    match u {
        "m" => 1.0,
        "in" => 1.0 / 0.0254,
        _ => 1000.0,
    }
}

/// `gltfUnit(v)`: glTF's unit is the meter; millimeters only when asked for.
pub fn gltf_unit(v: &str) -> &'static str {
    if v == "mm" { "mm" } else { "m" }
}

/// `UP_SETTINGS` of usd-up-mc.js.
pub const USD_UP_SETTINGS: [&str; 3] = ["auto", "y", "z"];

/// `cleanUp(v)` of usd-up-mc.js: a setting that is none of the three is `auto`.
pub fn clean_usd_up(v: &str) -> &'static str {
    USD_UP_SETTINGS.iter().copied().find(|c| *c == v).unwrap_or("auto")
}

/// `usdUpFor(format, setting)`: the axis a USD file of this format gets (`auto`: .usdz Y up, .usda and .usdc Z up).
pub fn usd_up_for(format: &str, setting: &str) -> &'static str {
    match clean_usd_up(setting) {
        "auto" => {
            if format == "usdz" {
                "y"
            } else {
                "z"
            }
        }
        s => s,
    }
}
