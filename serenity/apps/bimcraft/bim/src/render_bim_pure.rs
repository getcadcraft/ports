//! render-bim.js (BimCraft 0.17.0), the parts that are numbers and rows: the sun's base date and place, the sun direction in viewer
//! space, whether a colour is a lit strip's glow, and the property rows `lampOp` writes. The scene, the viewer meshes, the lamps found in
//! a model and the paints are the 3D view and the IFC reader and are not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Value as J, json};

use crate::coves_shape::is_glow_rgb;
use crate::js::{self, round};
use crate::jsv::{get, jnum, jstr, num, truthy};
use crate::sun::{SunInput, sun_position};

pub const DEFAULT_FACE: &str = "#e6e3dc";
pub const LAMP_PSET: &str = "CadCraft_Light";
const KINDS: [&str; 3] = ["point", "spot", "area"];

/// `bimSunBase(site)`: `{ month, day, hour, lat, lon, tz }`; `site` = `{ lat, lon, north }` or None.
pub fn bim_sun_base(site: Option<&J>) -> SunInput {
    match site.filter(|s| truthy(Some(s))) {
        Some(s) => {
            let lon = num(get(s, "lon"));
            SunInput { month: 6, day: 21, hour: 15.0, lat: num(get(s, "lat")), lon, tz: round(lon / 15.0), year: 2026 }
        }
        None => SunInput { month: 6, day: 21, hour: 15.0, lat: 40.0, lon: -105.0, tz: -7.0, year: 2026 },
    }
}
fn int_of(v: &J, d: i32) -> Option<i32> {
    let x = num(Some(v));
    if x.fract() == 0.0 && x.abs() < 1e9 {
        Some(x as i32)
    } else if v.is_null() {
        Some(d)
    } else {
        None
    }
}
/// `bimSun(site, settings, place)`: toward the sun in viewer space (Y up), None when the sun is down. `settings.sun` may override
/// month, day, hour, lat, lon, tz, year; a whole month, day and year are required (a fractional one is a JS NaN: Err).
/// `place` = the 16 numbers of a column-major matrix.
pub fn bim_sun(site: Option<&J>, settings: Option<&J>, place: Option<&[f64]>) -> Result<Option<[f64; 3]>, String> {
    let mut i = bim_sun_base(site);
    if let Some(sun) = settings.and_then(|s| get(s, "sun")).filter(|s| truthy(Some(s))) {
        let f = |k: &str, d: f64| match get(sun, k) {
            None => d,
            Some(v) => num(Some(v)),
        };
        // `{ ...base, ...settings.sun }`: a key set to undefined/null in the settings overrides the base
        let int = |k: &str, d: i32| match get(sun, k) {
            None => Ok(d),
            Some(v) => int_of(v, d).ok_or_else(|| format!("{k} is not a whole number")),
        };
        // a month that is not 1..12 reads past the JS table: NaN, the sun is not up
        match get(sun, "month") {
            None => {}
            Some(v) => match int_of(v, i.month) {
                Some(m) if (1..=12).contains(&m) => i.month = m,
                _ => return Ok(None),
            },
        }
        i.day = int("day", i.day)?;
        i.year = int("year", i.year)?;
        i.hour = f("hour", i.hour);
        i.lat = f("lat", i.lat);
        i.lon = f("lon", i.lon);
        i.tz = f("tz", i.tz);
    }
    let s = sun_position(&i);
    if !s.up {
        return Ok(None);
    }
    let n = match site.and_then(|s| get(s, "north")).filter(|v| truthy(Some(v))) {
        Some(a) => [num(a.get(0)), num(a.get(1))],
        None => [0.0, 1.0],
    };
    let e = [n[1], -n[0]];
    let d = s.dir;
    let m = [e[0] * d[0] + n[0] * d[1], e[1] * d[0] + n[1] * d[1], d[2]];
    let mut v = [m[0], m[2], -m[1]];
    if let Some(p) = place.filter(|p| p.len() >= 11) {
        v = [p[0] * v[0] + p[4] * v[1] + p[8] * v[2], p[1] * v[0] + p[5] * v[1] + p[9] * v[2], p[2] * v[0] + p[6] * v[1] + p[10] * v[2]];
    }
    let l = v[0].hypot(v[1]).hypot(v[2]);
    let l = if l != 0.0 { l } else { 1.0 };
    Ok(Some([v[0] / l, v[1] / l, v[2] / l]))
}

/// `coveColor(key)`: is a `#rrggbb` colour key one a lit strip is drawn in?
pub fn cove_color(key: &str) -> bool {
    let b = key.as_bytes();
    if b.len() != 7 || b[0] != b'#' || !key.is_ascii() {
        return false;
    }
    let h = |a: usize| u8::from_str_radix(&key[a..a + 2], 16).ok().map(f64::from);
    match (h(1), h(3), h(5)) {
        (Some(r), Some(g), Some(bl)) => is_glow_rgb(r, g, bl),
        _ => false,
    }
}

fn hex_ok(v: Option<&J>) -> Option<String> {
    let s = v?.as_str()?;
    let b = s.as_bytes();
    (b.len() == 7 && b[0] == b'#' && s[1..].bytes().all(|c| c.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}
fn clamp_num(x: Option<&J>, lo: f64, hi: f64, d: f64) -> f64 {
    let v = num(x);
    if v.is_finite() { js::min(hi, js::max(lo, v)) } else { d }
}
/// The property rows of `lampOp(id, patch)` (`[name, ifcType, value]`) for a patch `{ kind, lumens, color, angle, on }`; a key
/// that is missing (undefined) writes nothing. The write itself needs the ModelWriter.
pub fn lamp_rows(patch: &J) -> J {
    let mut rows: Vec<J> = vec![];
    let has = |k: &str| get(patch, k).is_some();
    if has("kind") && get(patch, "kind").and_then(J::as_str).is_some_and(|k| KINDS.contains(&k)) {
        rows.push(json!(["Kind", "IFCLABEL", get(patch, "kind")]));
    }
    if has("lumens") {
        rows.push(json!(["Lumens", "IFCREAL", jnum(round(clamp_num(get(patch, "lumens"), 1.0, 200_000.0, 800.0)))]));
    }
    if has("color")
        && let Some(c) = hex_ok(get(patch, "color"))
    {
        rows.push(json!(["Color", "IFCLABEL", jstr(&c)]));
    }
    if has("angle") {
        rows.push(json!(["Angle", "IFCREAL", jnum(round(clamp_num(get(patch, "angle"), 5.0, 170.0, 60.0)))]));
    }
    if has("on") {
        rows.push(json!(["On", "IFCBOOLEAN", truthy(get(patch, "on"))]));
    }
    J::Array(rows)
}
