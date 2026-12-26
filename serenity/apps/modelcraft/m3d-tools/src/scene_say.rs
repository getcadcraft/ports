//! scene-say.js (0.8 round 2, EG.61) — "say the scene": time of day, date or season, weather, trees and people,
//! worked out from plain choices (the person's own assistant turns the words into these choices; nothing here reads
//! words). The sun is the model's own ([`crate::sun`]), the sky one of the render looks' skies.
//!
//! Where the JS throws a `RangeError` the functions return `Err` with the same text. Results that the JS builds as
//! plain objects are returned as `serde_json::Value` with the JS's key order, so the callers and the tests read them
//! the way the agents do.

use cc_m3d::js::round;
use serde_json::{Map, Value, json};

use crate::sun::{When, sun_position};

pub const TIMES: [&str; 7] = ["dawn", "morning", "noon", "afternoon", "golden-hour", "dusk", "night"];
pub const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];
pub const WEATHERS: [&str; 6] = ["clear", "overcast", "fog", "light-rain", "rain", "storm"];
pub const TREE_KINDS: [&str; 10] = [
    "tree-deciduous-6m",
    "tree-deciduous-10m",
    "tree-ornamental-4m",
    "tree-conifer-8m",
    "tree-columnar-7m",
    "tree-birch-9m",
    "tree-palm-8m",
    "shrub-round-1200",
    "shrub-small-600",
    "hedge-2000",
];
pub const PERSON_KINDS: [&str; 4] = ["person-standing", "person-walking", "person-standing-2", "child-standing"];
/// The clothes a crowd wears: muted, a few bright.
pub const CLOTHES: [&str; 8] = ["#3e5c7a", "#7a3e3e", "#c8c1b3", "#3e7a5c", "#5a5a66", "#a8763e", "#2f3b4f", "#b34a4a"];
pub const UMBRELLAS: [&str; 5] = ["#1f2a44", "#2d2d30", "#8a1f24", "#2d5a3a", "#c9a227"];

fn r2(v: f64) -> f64 {
    round(v * 100.0) / 100.0
}

/// `rng(seed)`: seeded random numbers (the entourage generator's own generator, a mulberry32).
pub struct Rng {
    a: u32,
}
/// `rng(seed)`.
pub fn rng(seed: f64) -> Rng {
    // (seed >>> 0) || 1
    let s = to_u32(seed);
    Rng { a: if s == 0 { 1 } else { s } }
}
fn to_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4294967296.0)) as u32
}
impl Rng {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6d2b_79f5);
        let mut t = self.a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

/// The sun's inputs; unset fields take `sunPosition`'s defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct SunIn {
    pub month: Option<f64>,
    pub day: Option<f64>,
    pub hour: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub tz: Option<f64>,
    pub year: Option<f64>,
}
impl SunIn {
    fn when(&self, d: &When) -> When {
        When {
            month: self.month.unwrap_or(d.month),
            day: self.day.unwrap_or(d.day),
            hour: self.hour.unwrap_or(d.hour),
            lat: self.lat.unwrap_or(d.lat),
            lon: self.lon.unwrap_or(d.lon),
            tz: self.tz.unwrap_or(d.tz),
            year: self.year.unwrap_or(d.year),
        }
    }
}
fn altitude(w: &When) -> f64 {
    sun_position(w).altitude
}

/// What `dayTimes` returns: sunrise, sunset and solar noon (local clock hours) and the highest the sun gets.
#[derive(Clone, Debug, PartialEq)]
pub struct DayTimes {
    pub rise: Option<f64>,
    pub set: Option<f64>,
    pub noon: f64,
    pub max_alt: f64,
}
/// `dayTimes(sun)`.
pub fn day_times(sun: &When) -> DayTimes {
    let (mut rise, mut set, mut noon, mut max_alt, mut prev): (Option<f64>, Option<f64>, f64, f64, Option<f64>) =
        (None, None, 12.0, -90.0, None);
    for i in 0..=480 {
        let h = (f64::from(i) * 0.05).min(23.99);
        let a = altitude(&When { hour: h, ..*sun });
        if a > max_alt {
            max_alt = a;
            noon = h;
        }
        if let Some(p) = prev {
            if p <= 0.0 && a > 0.0 && rise.is_none() {
                rise = Some(h);
            }
            if p > 0.0 && a <= 0.0 {
                set = Some(h);
            }
        }
        prev = Some(a);
    }
    DayTimes { rise, set, noon: r2(noon), max_alt: r2(max_alt) }
}

fn fixed(time: &str) -> f64 {
    match time {
        "dawn" => 6.0,
        "morning" => 9.0,
        "noon" => 12.0,
        "afternoon" => 15.0,
        "golden-hour" => 18.0,
        "dusk" => 20.0,
        _ => 23.0,
    }
}
fn time_exposure(time: &str) -> f64 {
    match time {
        "dawn" => -0.2,
        "golden-hour" => 0.1,
        "dusk" => -0.3,
        _ => 0.0,
    }
}

/// A time of day for `hourFor`: a name or an hour.
#[derive(Clone, Debug, PartialEq)]
pub enum TimeArg {
    Hour(f64),
    Name(String),
}

/// What `hourFor` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct HourFor {
    pub hour: f64,
    pub sky: Option<&'static str>,
    pub exposure: f64,
    pub night: bool,
    pub notes: Vec<String>,
}

/// `hourFor(time, sun)`: a named time (or an hour, 0–24) on the day in `sun`.
pub fn hour_for(time: &TimeArg, sun: &When) -> Result<HourFor, String> {
    let mut notes: Vec<String> = Vec::new();
    let name = match time {
        TimeArg::Hour(t) => {
            let hour = 23.99f64.min(0f64.max(*t));
            let night = altitude(&When { hour, ..*sun }) <= 0.0;
            return Ok(HourFor { hour: r2(hour), sky: None, exposure: 0.0, night, notes });
        }
        TimeArg::Name(n) => n.as_str(),
    };
    if !TIMES.contains(&name) {
        return Err(format!("time is one of {}, or an hour from 0 to 24.", TIMES.join(", ")));
    }
    let d = day_times(sun);
    let mut hour;
    match (d.rise, d.set) {
        (Some(rise), Some(set)) => match name {
            "dawn" => hour = rise + 0.3,
            "morning" => hour = rise + 0.45 * (d.noon - rise),
            "noon" => hour = d.noon,
            "afternoon" => hour = d.noon + 0.55 * (set - d.noon),
            "golden-hour" => {
                let mut h = set - 0.8;
                let mut x = d.noon;
                while x < set {
                    if altitude(&When { hour: x, ..*sun }) <= 7.0 {
                        h = x;
                        break;
                    }
                    x += 0.05;
                }
                hour = h;
            }
            "dusk" => hour = set - 0.1,
            _ => {
                hour = set + 2.0;
                if hour > 23.9 {
                    hour = 23.9;
                    notes.push("Night falls late on this date here: 23:54 is the darkest clock time on the day.".to_string());
                }
            }
        },
        _ => {
            hour = fixed(name);
            let h = cc_m3d::js::num_str(hour);
            notes.push(if d.max_alt > 0.0 {
                format!("The sun does not set on this date at this latitude: the clock hour is a plain {h}:00.")
            } else {
                "The sun does not rise on this date at this latitude: the picture is dark whatever the hour.".to_string()
            });
        }
    }
    hour = r2(23.99f64.min(0f64.max(hour)));
    let night = altitude(&When { hour, ..*sun }) <= 0.0;
    if night {
        notes.push(
            "The sun is down: the sky is the dark night sky and only lamps (Render › lamps) and lit windows light the picture.".to_string(),
        );
    }
    Ok(HourFor { hour, sky: if name == "dusk" { Some("dusk") } else { None }, exposure: time_exposure(name), night, notes })
}

/// `seasonOf(month, lat)`: the season of a month in the model's hemisphere (meteorological).
pub fn season_of(month: f64, lat: f64) -> &'static str {
    let n = if month == 12.0 || month <= 2.0 {
        "winter"
    } else if month <= 5.0 {
        "spring"
    } else if month <= 8.0 {
        "summer"
    } else {
        "autumn"
    };
    if lat >= 0.0 {
        return n;
    }
    match n {
        "winter" => "summer",
        "spring" => "autumn",
        "summer" => "winter",
        _ => "spring",
    }
}

/// `seasonDate(season, lat)`: a day in the middle of a season, `(month, day)`.
pub fn season_date(season: &str, lat: f64) -> Result<(f64, f64), String> {
    if !SEASONS.contains(&season) {
        return Err(format!("season is one of {}.", SEASONS.join(", ")));
    }
    let north = lat >= 0.0;
    Ok(match (season, north) {
        ("spring", true) => (4.0, 15.0),
        ("summer", true) => (6.0, 21.0),
        ("autumn", true) => (10.0, 15.0),
        ("winter", true) => (1.0, 15.0),
        ("spring", false) => (10.0, 15.0),
        ("summer", false) => (12.0, 21.0),
        ("autumn", false) => (4.0, 15.0),
        _ => (7.0, 15.0),
    })
}

/// One weather's table row: sky, exposure, fog `(visibility, top, g, color)`, wet, rain.
struct Weather {
    sky: Option<&'static str>,
    exposure: f64,
    fog: Option<(f64, f64, f64, &'static str)>,
    wet: f64,
    rain: bool,
}
fn weather_row(name: &str) -> Option<Weather> {
    Some(match name {
        "clear" => Weather { sky: None, exposure: 0.0, fog: None, wet: 0.0, rain: false },
        "overcast" => Weather { sky: Some("overcast"), exposure: 0.2, fog: None, wet: 0.0, rain: false },
        "fog" => Weather { sky: Some("overcast"), exposure: 0.3, fog: Some((160.0, 60.0, 0.3, "#dfe2e4")), wet: 1.0, rain: false },
        "light-rain" => Weather { sky: Some("overcast"), exposure: -0.2, fog: Some((1500.0, 90.0, 0.2, "#cfd4d8")), wet: 1.0, rain: true },
        "rain" => Weather { sky: Some("overcast"), exposure: -0.5, fog: Some((700.0, 90.0, 0.2, "#c3c9ce")), wet: 2.0, rain: true },
        "storm" => Weather { sky: Some("overcast"), exposure: -1.0, fog: Some((350.0, 120.0, 0.1, "#a9b0b7")), wet: 2.0, rain: true },
        _ => return None,
    })
}
fn fog_json(f: (f64, f64, f64, &str)) -> Value {
    json!({"on": true, "visibility": f.0, "top": f.1, "g": f.2, "color": f.3})
}

/// `weatherLook(weather)` → `{sky, exposure, fog|null, wet, rain}`.
pub fn weather_look(weather: &str) -> Result<Value, String> {
    let w = weather_row(weather).ok_or_else(|| format!("weather is one of {}.", WEATHERS.join(", ")))?;
    Ok(json!({"sky": w.sky, "exposure": w.exposure, "fog": w.fog.map(fog_json), "wet": w.wet, "rain": w.rain}))
}

/// `engineNotes(weather, engine)`: which engines draw what, said once in the result.
pub fn engine_notes(weather: &str, engine: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(w) = weather_row(weather) else { return out };
    if w.fog.is_some() {
        out.push("Fog and the soft light in it show in the high-quality render (the path tracer, Render › Mode). The quick render and the outside engines (Blender, Unreal) draw the gray sky, the light and the wet surfaces, not the haze.".to_string());
    }
    if w.rain {
        out.push(
            "Rain is shown by the overcast sky, the dim light, the haze, shiny wet paving and umbrellas; falling streaks are not drawn."
                .to_string(),
        );
    }
    if !engine.is_empty() && !["", "fast", "pt"].contains(&engine) {
        out.push(format!("The render engine is \"{engine}\": it receives the sun, the sky and the wet surfaces in the hand-off package; the haze stays in the built-in path tracer."));
    }
    out
}

/// The choices `lookFor` takes.
#[derive(Clone, Debug, Default)]
pub struct LookIn {
    pub time: Option<TimeArg>,
    pub date: Option<(f64, f64)>,
    pub season: Option<String>,
    pub weather: Option<String>,
    pub sun: SunIn,
    pub engine: String,
}

/// `lookFor({time, date, season, weather, sun, engine})`: the whole look for the choices made.
pub fn look_for(o: &LookIn) -> Result<Value, String> {
    let dflt = When { month: 6.0, day: 21.0, hour: 15.0, lat: 40.0, lon: -105.0, tz: -7.0, year: 2026.0 };
    let base = o.sun.when(&dflt);
    let mut notes: Vec<String> = Vec::new();
    let mut seas: Option<String> = None;
    let mut day = (base.month, base.day);
    if let Some((dm, dd)) = o.date {
        let (m, d) = (round(dm), round(dd));
        if !((1.0..=12.0).contains(&m) && (1.0..=31.0).contains(&d)) {
            return Err("date is {month: 1–12, day: 1–31}.".to_string());
        }
        day = (m, d);
        seas = Some(o.season.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| season_of(m, base.lat).to_string()));
    } else if let Some(s) = o.season.as_ref().filter(|s| !s.is_empty()) {
        day = season_date(s, base.lat)?;
        seas = Some(s.clone());
    }
    let on_day = When { month: day.0, day: day.1, ..base };
    let mut hour = base.hour;
    let mut sky_hint: Option<&str> = None;
    let mut expo = 0.0;
    if let Some(t) = &o.time {
        let h = hour_for(t, &on_day)?;
        hour = h.hour;
        sky_hint = h.sky;
        expo = h.exposure;
        notes.extend(h.notes);
    }
    let w_name = o.weather.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "clear".to_string());
    let w = weather_row(&w_name).ok_or_else(|| format!("weather is one of {}.", WEATHERS.join(", ")))?;
    let sky = w.sky.or(sky_hint).unwrap_or("clear");
    let night_now = altitude(&When { hour, ..on_day }) <= 0.0;
    notes.extend(engine_notes(&w_name, &o.engine));
    let mut out = Map::new();
    out.insert("sun".into(), json!({"month": day.0, "day": day.1, "hour": r2(hour)}));
    out.insert(
        "patch".into(),
        json!({"sky": sky, "exposure": r2(w.exposure + expo), "fog": w.fog.map_or(json!({"on": false}), fog_json), "sun": Value::Null}),
    );
    out.insert("wet".into(), json!(w.wet));
    out.insert("rain".into(), json!(w.rain));
    out.insert("season".into(), json!(seas.clone().unwrap_or_else(|| season_of(day.0, base.lat).to_string())));
    out.insert("seasonGiven".into(), json!(seas.is_some()));
    out.insert("weather".into(), json!(w_name));
    out.insert("night".into(), json!(night_now));
    out.insert("notes".into(), json!(notes));
    Ok(Value::Object(out))
}

/// `habitOf(slug)`: what each kind does with the seasons.
pub fn habit_of(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "tree-deciduous-6m" | "tree-deciduous-10m" | "tree-birch-9m" | "tree-columnar-7m" => "broadleaf",
        "tree-ornamental-4m" => "ornamental",
        "tree-conifer-8m" | "tree-palm-8m" => "evergreen",
        "shrub-round-1200" | "shrub-small-600" | "hedge-2000" => "shrub",
        _ => return None,
    })
}

const SPRING: [&str; 3] = ["#9cc25a", "#8ab84d", "#a9c96a"];
const BLOSSOM: [&str; 3] = ["#e9b7c9", "#f0c9d6", "#d99fb5"];
const AUTUMN: [&str; 4] = ["#c8641e", "#d9a21b", "#a63d1f", "#b8862b"];
const SHRUB_WINTER: [&str; 2] = ["#6b5f3e", "#5d5a3c"];

/// `variantsFor(slug, season)` → `[{key, recolor, omit}]`: how a tree looks in a season.
pub fn variants_for(slug: &str, season: &str) -> Result<Value, String> {
    let habit = habit_of(slug).ok_or_else(|| format!("Unknown plant \"{slug}\". Kinds: {}.", TREE_KINDS.join(", ")))?;
    if !SEASONS.contains(&season) {
        return Err(format!("season is one of {}.", SEASONS.join(", ")));
    }
    let part = match slug {
        "tree-conifer-8m" => "needles",
        "tree-palm-8m" => "fronds",
        _ => "leaves",
    };
    let one = |key: String, c: &str| json!({"key": key, "recolor": {part: c}, "omit": []});
    if season == "summer" || habit == "evergreen" {
        return Ok(json!([{"key": "summer", "recolor": {}, "omit": []}]));
    }
    let list: Vec<&str> = if season == "spring" {
        if habit == "ornamental" { BLOSSOM.to_vec() } else { SPRING.to_vec() }
    } else if season == "autumn" {
        AUTUMN.to_vec()
    } else if habit == "shrub" {
        SHRUB_WINTER.to_vec()
    } else {
        return Ok(json!([{"key": "winter", "recolor": {}, "omit": [part]}]));
    };
    Ok(Value::Array(list.iter().map(|c| one(format!("{season}{}", &c[1..]), c)).collect()))
}

/// Where `spread` puts points.
pub enum Region<'a> {
    /// `{rect: [x0, y0, x1, y1], inside?}`
    Rect([f64; 4], Option<&'a dyn Fn(f64, f64) -> bool>),
    /// `{line: [[x, y], [x, y]]}`
    Line([[f64; 2]; 2]),
}
/// `spread`'s options.
#[derive(Clone, Debug)]
pub struct SpreadOpts {
    pub min_dist: f64,
    pub seed: f64,
    pub avoid: Vec<[f64; 4]>,
    pub keep: Vec<[f64; 2]>,
    pub margin: f64,
    pub jitter: f64,
}
impl Default for SpreadOpts {
    fn default() -> Self {
        Self { min_dist: 1.0, seed: 1.0, avoid: vec![], keep: vec![], margin: 0.3, jitter: 0.3 }
    }
}
/// `spread(region, count, opts)` → `(points, short)`.
pub fn spread(region: &Region, count: f64, o: &SpreadOpts) -> (Vec<[f64; 2]>, f64) {
    let mut r = rng(o.seed);
    let mut out: Vec<[f64; 2]> = Vec::new();
    let blocked = |x: f64, y: f64| o.avoid.iter().any(|b| x >= b[0] - 0.2 && x <= b[2] + 0.2 && y >= b[1] - 0.2 && y <= b[3] + 0.2);
    match region {
        Region::Line([[ax, ay], [bx, by]]) => {
            let l = (bx - ax).hypot(by - ay);
            if l < 1e-6 {
                return (vec![[*ax, *ay]], 0f64.max(count - 1.0));
            }
            let (nx, ny) = (-(by - ay) / l, (bx - ax) / l);
            let mut i = 0.0;
            while i < count {
                let t = if count == 1.0 { 0.5 } else { i / (count - 1.0) };
                let s = (r.next() * 2.0 - 1.0) * o.jitter;
                let (x, y) = (ax + (bx - ax) * t + nx * s, ay + (by - ay) * t + ny * s);
                if !blocked(x, y) {
                    out.push([r2(x), r2(y)]);
                }
                i += 1.0;
            }
            let short = count - out.len() as f64;
            (out, short)
        }
        Region::Rect([x0, y0, x1, y1], inside) => {
            let (w, h) = (x1 - x0 - 2.0 * o.margin, y1 - y0 - 2.0 * o.margin);
            if w <= 0.0 || h <= 0.0 {
                return (vec![], count);
            }
            let mut n = 0.0;
            while n < count {
                let mut ok = false;
                let mut tries = 0;
                while tries < 60 && !ok {
                    tries += 1;
                    let x = x0 + o.margin + r.next() * w;
                    let y = y0 + o.margin + r.next() * h;
                    let near = out.iter().chain(o.keep.iter()).any(|p| (p[0] - x).powi(2) + (p[1] - y).powi(2) < o.min_dist * o.min_dist);
                    if !inside.is_none_or(|f| f(x, y)) || blocked(x, y) || near {
                        continue;
                    }
                    out.push([r2(x), r2(y)]);
                    ok = true;
                }
                n += 1.0;
            }
            let short = count - out.len() as f64;
            (out, short)
        }
    }
}

/// `placement(x, y, z, yaw, scale)`: a column-major 4×4: yaw about Z (radians), uniform scale, then the move.
pub fn placement(x: f64, y: f64, z: f64, yaw: f64, scale: f64) -> [f64; 16] {
    use cc_m3d::jsmath::JsMath;
    let (c, s) = (yaw.jcos() * scale, yaw.jsin() * scale);
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, scale, 0.0, x, y, z, 1.0]
}

/// `cleanSay(x)`: the scene's saved words, from a file (untrusted): only what look_set wrote.
pub fn clean_say(x: &Value) -> Option<Value> {
    let empty = Map::new();
    let o = match x {
        Value::Object(o) => o,
        Value::Array(_) => &empty,
        _ => return None,
    };
    let t = o.get("time");
    let time = match t {
        Some(Value::String(s)) if TIMES.contains(&s.as_str()) => json!(s),
        Some(Value::Number(n)) if n.as_f64().is_some_and(|v| (0.0..24.0).contains(&v)) => t.cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let pick = |k: &str, list: &[&str]| match o.get(k) {
        Some(Value::String(s)) if list.contains(&s.as_str()) => json!(s),
        _ => Value::Null,
    };
    let hex =
        |s: &str| s == "default" || (s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    let wet: Vec<Value> = o
        .get("wet")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().filter(|s| hex(s)).map(|s| json!(s))).take(12).collect())
        .unwrap_or_default();
    Some(json!({
        "v": 1, "time": time, "weather": pick("weather", &WEATHERS), "season": pick("season", &SEASONS),
        "wet": wet, "wetLook": if o.get("wetLook").and_then(Value::as_str) == Some("glossy") { "glossy" } else { "satin" }
    }))
}
