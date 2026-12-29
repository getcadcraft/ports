//! looks3d.js (BimCraft 0.17.0, 0.14 MW.353): looks and moods of the 3D view: the look names, the clock hour and its mood, the sun at an
//! hour, a mood's light, the toon colour steps and the row a saved view keeps ("hidden 17.5"). The render-target pass (`LookPass`, needs WebGL) is
//! not here.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Value as J, json};

use crate::js;
use crate::jsv::{get, num};

pub const LOOKS3D: [&str; 8] = ["shaded", "wireframe", "hidden", "clay", "toon", "sketch", "wash", "water"];
pub const PASS_LOOKS: [&str; 6] = ["hidden", "clay", "toon", "sketch", "wash", "water"];
pub const MOODS: [&str; 3] = ["day", "evening", "night"];
pub const DEFAULT_TIME: f64 = 12.0;
pub const TRI_BUDGET: f64 = 400000.0;
/// `SOFT`: how far round a point is looked at (metres of the model), how dark at most, and the places looked at (still, moving).
pub const SOFT_RADIUS: f64 = 0.5;
pub const SOFT_STRENGTH: f64 = 0.85;
pub const SOFT_SAMPLES: (u32, u32) = (32, 16);

/// `MOOD_TIME[mood]`: the clock hour a mood starts at.
pub fn mood_time(mood: &str) -> Option<f64> {
    match mood {
        "day" => Some(12.0),
        "evening" => Some(17.0),
        "night" => Some(23.0),
        _ => None,
    }
}
/// `cleanLook(x)`: an unknown name is 'shaded'.
pub fn clean_look(x: Option<&J>) -> &'static str {
    x.and_then(J::as_str).and_then(|s| LOOKS3D.iter().find(|l| **l == s).copied()).unwrap_or("shaded")
}
/// `cleanMood(x)`
pub fn clean_mood(x: Option<&J>) -> &'static str {
    x.and_then(J::as_str).and_then(|s| MOODS.iter().find(|l| **l == s).copied()).unwrap_or("day")
}
/// `cleanTime(x)`: the hour, 0 to 24, to a tenth; anything else is 12.
pub fn clean_time(x: Option<&J>) -> f64 {
    clean_time_f(num(x))
}
/// `cleanTime` of a number.
pub fn clean_time_f(n: f64) -> f64 {
    if n.is_finite() { js::round(n.clamp(0.0, 24.0) * 10.0) / 10.0 } else { DEFAULT_TIME }
}
/// `moodOfTime(h)`
pub fn mood_of_time(h: f64) -> &'static str {
    let t = clean_time_f(h);
    if (8.0..16.0).contains(&t) {
        "day"
    } else if (16.0..20.5).contains(&t) || (t > 5.0 && t < 8.0) {
        "evening"
    } else {
        "night"
    }
}
fn rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}
/// `sunAt(hour, { lat, doy })` → (elevation, azimuth) in degrees; azimuth from north, clockwise (defaults: latitude 48, day 80).
pub fn sun_at(hour: f64, lat: f64, doy: f64) -> (f64, f64) {
    let dec = rad(23.44 * (2.0 * std::f64::consts::PI * (doy - 81.0) / 365.0).sin());
    let phi = rad(lat);
    let h = rad(15.0 * (clean_time_f(hour) - 12.0));
    let s = phi.sin() * dec.sin() + phi.cos() * dec.cos() * h.cos();
    let el = s.clamp(-1.0, 1.0).asin();
    let az = (-h.sin() * dec.cos()).atan2(dec.sin() * phi.cos() - dec.cos() * phi.sin() * h.cos());
    let a = az * 180.0 / std::f64::consts::PI;
    (el * 180.0 / std::f64::consts::PI, ((a % 360.0) + 360.0) % 360.0)
}
/// `doyOf('YYYY-MM-DD')`: the day of the year (1 to 366), or None.
pub fn doy_of(date: Option<&str>) -> Option<f64> {
    let s = date.unwrap_or("").trim();
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (s[0..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?);
    let days = days_from_civil(y, m, d);
    let (y2, m2, _) = civil_from_days(days);
    let _ = y2;
    if m2 != m {
        return None;
    }
    Some((days - days_from_civil(y, 1, 1) + 1) as f64)
}
// days since 1970-01-01 of a (possibly overflowing) civil date, as Date.UTC makes it
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468 + (d - 1)
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// `placeOf(site)`: a site `{ lat, north }` as what the sun needs: `(lat, turn)`; None without a usable place.
pub fn place_of(site: Option<&J>) -> Option<(f64, f64)> {
    let site = site.filter(|s| !s.is_null() && s.as_bool() != Some(false))?;
    let l = get(site, "lat").filter(|v| !v.is_null())?;
    let lat = num(Some(l));
    if !lat.is_finite() || lat.abs() > 90.0 {
        return None;
    }
    let n: Vec<f64> = match get(site, "north").and_then(J::as_array) {
        Some(a) => a.iter().map(|v| num(Some(v))).collect(),
        None => vec![0.0, 1.0],
    };
    let (n0, n1) = (n.first().copied().unwrap_or(f64::NAN), n.get(1).copied().unwrap_or(f64::NAN));
    let turn = if n0.is_finite() && n1.is_finite() && n0.hypot(n1) > 1e-9 { n0.atan2(n1) * 180.0 / std::f64::consts::PI } else { 0.0 };
    Some((lat, turn))
}
/// `sunDir(elevation, azimuth)`: towards the sun, in the viewer's axes (Y up, north is -Z, east is +X).
pub fn sun_dir(elevation: f64, azimuth: f64) -> [f64; 3] {
    let (e, a) = (rad(elevation), rad(azimuth));
    [e.cos() * a.sin(), e.sin(), -e.cos() * a.cos()]
}
fn mix(a: [f64; 3], b: [f64; 3], f: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
}
/// `moodLight(hour, lat, doy, turn)`: sun, sky and exposure for an hour (warm and low towards the evening, a faint blue moon after dark).
pub fn mood_light(hour: f64, lat: f64, doy: f64, turn: f64) -> J {
    let (el, az0) = sun_at(hour, lat, doy);
    let az = (((az0 + turn) % 360.0) + 360.0) % 360.0;
    let (day, warm, moon) = ([1.0, 1.0, 1.0], [1.0, 0.62, 0.34], [0.42, 0.52, 0.78]);
    let low_f = ((35.0 - el) / 30.0).clamp(0.0, 1.0);
    if el > 0.0 {
        return json!({ "elevation": el, "azimuth": az, "night": false, "color": mix(day, warm, low_f), "intensity": 1.6 - 0.5 * low_f,
            "sky": mix([1.0, 1.0, 1.0], [1.0, 0.78, 0.6], low_f), "ground": [0.54, 0.56, 0.59], "hemi": 2.2 - 1.0 * low_f,
            "background": mix([0.953, 0.965, 0.973], [0.96, 0.66, 0.46], low_f) });
    }
    let dusk = (1.0 + el / 12.0).max(0.0);
    json!({ "elevation": el.max(-90.0), "azimuth": az, "night": true, "moon": { "elevation": 38, "azimuth": (az + 180.0) % 360.0 }, "color": moon,
        "intensity": 0.35 + 0.2 * dusk, "sky": [0.32, 0.4, 0.62], "ground": [0.1, 0.11, 0.16], "hemi": 0.55 + 0.3 * dusk,
        "background": mix([0.03, 0.045, 0.1], [0.45, 0.28, 0.3], dusk * 0.6) })
}
/// `toonQuant(hex, steps)`: the colour with its light value cut into `steps` flat steps (hue kept); None when it is no colour.
pub fn toon_quant(hex: &str, steps: i32) -> Option<String> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = f64::from(steps.clamp(2, 5));
    let v = u32::from_str_radix(h, 16).ok()?;
    let c = [f64::from((v >> 16) & 255) / 255.0, f64::from((v >> 8) & 255) / 255.0, f64::from(v & 255) / 255.0];
    let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    if lum <= 0.0 {
        return Some("#000000".into());
    }
    let q = ((lum * n).floor().min(n - 1.0) + 1.0) / n;
    let f = q / lum;
    let out: Vec<String> = c.iter().map(|x| format!("{:02x}", js::round((x * f).clamp(0.0, 1.0) * 255.0) as u32)).collect();
    Some(format!("#{}", out.concat()))
}
/// `encodeLook({ look, time })`: the saved-view row "look time"; nothing when it is Shaded at the default time.
pub fn encode_look(v: Option<&J>) -> String {
    let look = clean_look(v.and_then(|x| get(x, "look")));
    let time = match v.and_then(|x| get(x, "time")) {
        Some(t) if !t.is_null() => clean_time(Some(t)),
        _ => DEFAULT_TIME,
    };
    if look == "shaded" && time == DEFAULT_TIME { String::new() } else { format!("{look} {}", js::num_str(time)) }
}
/// `decodeLook(s)`: `{ look, time, mood }`, or None for the plain view.
pub fn decode_look(s: Option<&str>) -> Option<J> {
    let t = s.unwrap_or("").trim();
    let a: Vec<&str> = t.split_whitespace().collect();
    if a.len() != 2 {
        return None;
    }
    let look = clean_look(Some(&json!(a[0])));
    let time = clean_time(Some(&json!(a[1])));
    if look == "shaded" && time == DEFAULT_TIME { None } else { Some(json!({ "look": look, "time": time, "mood": mood_of_time(time) })) }
}
