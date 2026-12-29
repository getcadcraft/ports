//! sunshade.js — a sunshade on a window (0.13 MW.113): canopy, fins or louvres, and the projection that keeps the noon sun of the
//! longest day off the glass. Pure, model millimetres. The window's own axes: x along the wall from the opening's start, y across the
//! wall from its middle, z up from the sill.

use serde_json::{Map, Value as J};

use crate::draw::m;
use crate::draw::opening_kinds::js_number;
use crate::pv_sun::{Site, frame_of, solar_to_clock};
use crate::sun::{SunInput, sun_position};

pub const SUNSHADE_PSET: &str = "CadCraft_Sunshade";
pub const SHADE_KINDS: [&str; 3] = ["canopy", "fins", "louvres"];
pub const SHADE_NOTE_KEY: &str = "shade.note";
const RAD: f64 = std::f64::consts::PI / 180.0;
const IN: f64 = 25.4;
const MAX: f64 = 10000.0;

/// `num(v)`: null, undefined and '' are NaN, else Number(v).
fn num(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        Some(J::String(s)) if s.is_empty() => f64::NAN,
        Some(v) => js_number(v),
    }
}

/// What a caller holds before cleaning (`s` of `cleanShade(s)`): a figure not given is NaN.
#[derive(Clone, Debug, PartialEq)]
pub struct RawShade {
    pub kind: String,
    pub projection: f64,
    pub thickness: f64,
    pub above: f64,
    pub past: f64,
    pub depth: f64,
    pub blade: f64,
    pub spacing: f64,
    pub standoff: f64,
    pub count: f64,
    pub tilt: f64,
    pub latitude: f64,
    pub imperial: bool,
}
impl RawShade {
    pub fn new(kind: &str) -> RawShade {
        RawShade {
            kind: kind.into(),
            projection: f64::NAN,
            thickness: f64::NAN,
            above: f64::NAN,
            past: f64::NAN,
            depth: f64::NAN,
            blade: f64::NAN,
            spacing: f64::NAN,
            standoff: f64::NAN,
            count: f64::NAN,
            tilt: f64::NAN,
            latitude: f64::NAN,
            imperial: false,
        }
    }
    /// From a JSON object as the JavaScript reads it (None when there is no usable kind word: the kind of a non-string is refused too).
    pub fn from_json(v: &J) -> Option<RawShade> {
        let kind = v.get("kind")?.as_str()?;
        let g = |k: &str| num(v.get(k));
        Some(RawShade {
            kind: kind.into(),
            projection: g("projection"),
            thickness: g("thickness"),
            above: g("above"),
            past: g("past"),
            depth: g("depth"),
            blade: g("blade"),
            spacing: g("spacing"),
            standoff: g("standoff"),
            count: g("count"),
            tilt: g("tilt"),
            latitude: g("latitude"),
            imperial: v
                .get("imperial")
                .is_some_and(|i| !matches!(i, J::Null | J::Bool(false)) && i.as_f64() != Some(0.0) && i.as_str() != Some("")),
        })
    }
}

/// The settings of a sunshade (`cleanShade`); a figure the kind does not use is None.
#[derive(Clone, Debug, PartialEq)]
pub struct Shade {
    pub kind: String,
    pub projection: Option<f64>,
    pub thickness: Option<f64>,
    pub above: Option<f64>,
    pub past: Option<f64>,
    pub depth: Option<f64>,
    pub blade: Option<f64>,
    pub spacing: Option<f64>,
    pub standoff: Option<f64>,
    pub count: Option<f64>,
    pub tilt: Option<f64>,
    pub latitude: Option<f64>,
    pub imperial: bool,
    pub held: Vec<String>,
}

impl Shade {
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("kind".into(), J::String(self.kind.clone()));
        for (k, v) in [
            ("projection", self.projection),
            ("thickness", self.thickness),
            ("above", self.above),
            ("past", self.past),
            ("depth", self.depth),
            ("blade", self.blade),
            ("spacing", self.spacing),
            ("standoff", self.standoff),
            ("count", self.count),
            ("tilt", self.tilt),
            ("latitude", self.latitude),
        ] {
            if let Some(v) = v {
                o.insert(k.into(), crate::jsv::jnum(v));
            }
        }
        if self.imperial {
            o.insert("imperial".into(), J::Bool(true));
        }
        if !self.held.is_empty() {
            o.insert("held".into(), J::Array(self.held.iter().map(|h| J::String(h.clone())).collect()));
        }
        J::Object(o)
    }
}

/// `SHADE_DEFAULTS(imperial)` of one kind.
pub fn shade_defaults(kind: &str, imperial: bool) -> Vec<(&'static str, f64)> {
    let inch = |v: f64| m::max(1.0, m::round(v / IN)) * IN;
    if !imperial {
        return match kind {
            "canopy" => vec![("projection", 600.0), ("thickness", 100.0), ("above", 100.0), ("past", 150.0)],
            "fins" => vec![("depth", 400.0), ("thickness", 50.0), ("count", 2.0)],
            _ => vec![("blade", 150.0), ("spacing", 150.0), ("tilt", 0.0), ("standoff", 100.0), ("thickness", 20.0)],
        };
    }
    match kind {
        "canopy" => vec![("projection", 24.0 * IN), ("thickness", 4.0 * IN), ("above", 4.0 * IN), ("past", 6.0 * IN)],
        "fins" => vec![("depth", 16.0 * IN), ("thickness", 2.0 * IN), ("count", 2.0)],
        _ => vec![("blade", 6.0 * IN), ("spacing", 6.0 * IN), ("tilt", 0.0), ("standoff", 4.0 * IN), ("thickness", inch(20.0))],
    }
}
fn dflt(kind: &str, imperial: bool, k: &str) -> f64 {
    shade_defaults(kind, imperial).into_iter().find(|(n, _)| *n == k).map_or(f64::NAN, |(_, v)| v)
}

/// `cleanShade(s)`: the settings, each figure checked, or None (kind none / unknown).
pub fn clean_shade(s: Option<&RawShade>) -> Option<Shade> {
    let s = s?;
    if !SHADE_KINDS.contains(&s.kind.as_str()) {
        return None;
    }
    let kind = s.kind.as_str();
    let mut out = Shade {
        kind: s.kind.clone(),
        projection: None,
        thickness: None,
        above: None,
        past: None,
        depth: None,
        blade: None,
        spacing: None,
        standoff: None,
        count: None,
        tilt: None,
        latitude: None,
        imperial: false,
        held: Vec::new(),
    };
    let lengths: &[&str] = match kind {
        "canopy" => &["projection", "thickness", "above", "past"],
        "fins" => &["depth", "thickness"],
        _ => &["blade", "spacing", "standoff", "thickness"],
    };
    for k in lengths {
        let v = match *k {
            "projection" => s.projection,
            "thickness" => s.thickness,
            "above" => s.above,
            "past" => s.past,
            "depth" => s.depth,
            "blade" => s.blade,
            "spacing" => s.spacing,
            _ => s.standoff,
        };
        let val = if v > 0.0 && v < MAX {
            v
        } else {
            out.held.push((*k).to_string());
            dflt(kind, s.imperial, k)
        };
        match *k {
            "projection" => out.projection = Some(val),
            "thickness" => out.thickness = Some(val),
            "above" => out.above = Some(val),
            "past" => out.past = Some(val),
            "depth" => out.depth = Some(val),
            "blade" => out.blade = Some(val),
            "spacing" => out.spacing = Some(val),
            _ => out.standoff = Some(val),
        }
    }
    if kind == "fins" {
        let c = m::round(s.count);
        if c >= 2.0 && c <= 50.0 {
            out.count = Some(c);
        } else {
            out.count = Some(dflt(kind, s.imperial, "count"));
            out.held.push("count".into());
        }
    }
    if kind == "louvres" {
        let t = s.tilt;
        if t >= 0.0 && t <= 60.0 {
            out.tilt = Some(t);
        } else {
            out.tilt = Some(dflt(kind, s.imperial, "tilt"));
            out.held.push("tilt".into());
        }
    }
    if s.latitude.is_finite() && s.latitude.abs() <= 90.0 {
        out.latitude = Some(s.latitude);
    }
    if s.imperial {
        out.imperial = true;
    }
    Some(out)
}

/// A shade as a caller holds it again (a cleaned one fed back in).
pub fn raw_of(s: &Shade) -> RawShade {
    let g = |v: Option<f64>| v.unwrap_or(f64::NAN);
    RawShade {
        kind: s.kind.clone(),
        projection: g(s.projection),
        thickness: g(s.thickness),
        above: g(s.above),
        past: g(s.past),
        depth: g(s.depth),
        blade: g(s.blade),
        spacing: g(s.spacing),
        standoff: g(s.standoff),
        count: g(s.count),
        tilt: g(s.tilt),
        latitude: g(s.latitude),
        imperial: s.imperial,
    }
}

/// The sun at solar noon on the longest day of the site's hemisphere.
#[derive(Clone, Debug, PartialEq)]
pub struct NoonSun {
    pub month: i32,
    pub day: i32,
    pub altitude: f64,
    pub azimuth: f64,
    pub north: bool,
}

/// `noonSun(site)`: the site's latitude, and its longitude (0 when it has none).
pub fn noon_sun(lat: f64, lon: Option<f64>) -> NoonSun {
    let lon = lon.filter(|v| v.is_finite()).unwrap_or(0.0);
    let north = lat >= 0.0;
    let (month, day) = if north { (6, 21) } else { (12, 21) };
    let tz = m::round(lon / 15.0);
    let site = Site { lat, lon, north: None, tz: None, elevation: None };
    let clock = solar_to_clock(&site, month, f64::from(day), 12.0, Some(tz));
    let s = sun_position(&SunInput { month, day, hour: clock, lat, lon, tz, year: 2026 });
    NoonSun { month, day, altitude: s.altitude, azimuth: s.azimuth, north }
}

/// `wallOutAzimuth(wall, face, site)`: the compass azimuth the window's outer face looks at.
pub fn wall_out_azimuth(a: [f64; 2], b: [f64; 2], face_right: bool, site: &Site) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l0 = m::hypot(dx, dy);
    let l = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
    let s = if face_right { -1.0 } else { 1.0 };
    let n = [-dy / l * s, dx / l * s];
    let f = frame_of(site);
    let az = m::atan2(n[0] * f.east[0] + n[1] * f.east[1], n[0] * f.north[0] + n[1] * f.north[1]) / RAD;
    ((az % 360.0) + 360.0) % 360.0
}

fn wrap(a: f64) -> f64 {
    let mut x = ((a % 360.0) + 360.0) % 360.0;
    if x > 180.0 {
        x -= 360.0;
    }
    x
}
/// `profileAngle(sun, wallAz)`
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub gamma: f64,
    pub profile: f64,
    pub lit: bool,
}
pub fn profile_angle(altitude: f64, azimuth: f64, wall_az: f64) -> Profile {
    let gamma = wrap(azimuth - wall_az);
    let lit = gamma.abs() < 90.0 - 0.001 && altitude > 0.0;
    let t = if lit { m::tan(altitude * RAD) / m::cos(gamma * RAD) } else { f64::NAN };
    Profile { gamma, profile: if lit { m::atan(t) / RAD } else { f64::NAN }, lit }
}

fn up10(v: f64) -> f64 {
    ((v / 10.0 - 1e-9).ceil()) * 10.0
}
/// `needed(...)`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Needed {
    pub lit: bool,
    pub reaches: Option<bool>,
    pub why: &'static str,
    pub gamma: Option<f64>,
    pub profile: Option<f64>,
    pub projection: Option<f64>,
    pub blade: Option<f64>,
    pub fill: Option<f64>,
}
/// `needed(shade, win, sun, wallAz)`: what the shade needs to keep the sun off the whole glass at the moment (`win_height` the window's height).
pub fn needed(shade: Option<&RawShade>, win_height: f64, altitude: f64, azimuth: f64, wall_az: f64) -> Needed {
    let none =
        Needed { lit: false, reaches: Some(false), why: "none", gamma: None, profile: None, projection: None, blade: None, fill: None };
    let Some(sh) = clean_shade(shade) else { return none };
    let p = profile_angle(altitude, azimuth, wall_az);
    if !p.lit {
        return Needed { why: "not-lit", gamma: Some(p.gamma), ..none };
    }
    if sh.kind == "fins" {
        return Needed { lit: true, reaches: None, why: "fins", gamma: Some(p.gamma), profile: Some(p.profile), ..none };
    }
    let tp = m::tan(p.profile * RAD);
    if sh.kind == "canopy" {
        let need = (win_height + sh.above.unwrap_or(f64::NAN)) / tp;
        return Needed {
            lit: true,
            projection: Some(need),
            fill: Some(up10(need)),
            reaches: Some(sh.projection.unwrap_or(f64::NAN) + 1.0 >= need),
            why: "ok",
            gamma: Some(p.gamma),
            profile: Some(p.profile),
            ..none
        };
    }
    let tau = sh.tilt.unwrap_or(0.0) * RAD;
    let need = sh.spacing.unwrap_or(f64::NAN) / (m::cos(tau) * tp + m::sin(tau));
    Needed {
        lit: true,
        blade: Some(need),
        fill: Some(up10(need)),
        reaches: Some(sh.blade.unwrap_or(f64::NAN) + 1.0 >= need),
        why: "ok",
        gamma: Some(p.gamma),
        profile: Some(p.profile),
        ..none
    }
}

/// What the shade functions read of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadeWin {
    pub width: f64,
    pub height: f64,
    pub face_right: bool,
    pub offset: f64,
}

/// One solid of a sunshade.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadeSolid {
    pub part: &'static str,
    pub x0: f64,
    pub x1: f64,
    pub bx: [f64; 6],
    pub pts: Vec<[f64; 2]>,
}

/// `shadeSolids(shade, win, wall)`: the solids in the window's own axes (`wall_t` the wall's thickness).
pub fn shade_solids(shade: Option<&RawShade>, win: &ShadeWin, wall_t: f64) -> Vec<ShadeSolid> {
    let Some(sh) = clean_shade(shade) else { return Vec::new() };
    let (w, h) = (win.width, win.height);
    let s = if win.face_right { -1.0 } else { 1.0 };
    let face = wall_t / 2.0;
    let mut out: Vec<ShadeSolid> = Vec::new();
    let add = |out: &mut Vec<ShadeSolid>, part: &'static str, x0: f64, x1: f64, ya: f64, yb: f64, za: f64, zb: f64| {
        let lo = m::min(s * ya, s * yb);
        let hi = m::max(s * ya, s * yb);
        out.push(ShadeSolid { part, x0, x1, bx: [x0, lo, za, x1, hi, zb], pts: vec![[lo, za], [hi, za], [hi, zb], [lo, zb]] });
    };
    let g = |v: Option<f64>| v.unwrap_or(f64::NAN);
    if sh.kind == "canopy" {
        add(
            &mut out,
            "slab",
            -g(sh.past),
            w + g(sh.past),
            face,
            face + g(sh.projection),
            h + g(sh.above),
            h + g(sh.above) + g(sh.thickness),
        );
    } else if sh.kind == "fins" {
        let n = g(sh.count);
        let th = g(sh.thickness);
        let mut i = 0.0;
        while i < n {
            let c = w * i / (n - 1.0);
            let x0 = if i == 0.0 {
                -th
            } else if i == n - 1.0 {
                w
            } else {
                c - th / 2.0
            };
            add(&mut out, "fin", x0, x0 + th, face, face + g(sh.depth), 0.0, h);
            i += 1.0;
        }
    } else {
        let n = m::max(1.0, (h / g(sh.spacing) + 1e-9).floor());
        let tau = sh.tilt.unwrap_or(0.0) * RAD;
        let th = g(sh.thickness);
        let y0 = face + g(sh.standoff);
        let mut i = 0.0;
        while i < n {
            let zc = (i + 0.5) * g(sh.spacing);
            let (ca, sa) = (m::cos(tau), m::sin(tau));
            let p: Vec<[f64; 2]> = [[0.0, 0.0], [g(sh.blade), 0.0], [g(sh.blade), th], [0.0, th]]
                .iter()
                .map(|[u, v]| [y0 + u * ca + v * sa, zc - u * sa + v * ca - th / 2.0])
                .collect();
            let ys: Vec<f64> = p.iter().map(|q| s * q[0]).collect();
            let zs: Vec<f64> = p.iter().map(|q| q[1]).collect();
            out.push(ShadeSolid {
                part: "blade",
                x0: 0.0,
                x1: w,
                bx: [
                    0.0,
                    m::min_of(ys.iter().copied()),
                    m::min_of(zs.iter().copied()),
                    w,
                    m::max_of(ys.iter().copied()),
                    m::max_of(zs.iter().copied()),
                ],
                pts: p.iter().map(|q| [s * q[0], q[1]]).collect(),
            });
            i += 1.0;
        }
        let rail = 20.0;
        for x0 in [-rail, w] {
            add(&mut out, "rail", x0, x0 + rail, face + g(sh.standoff), face + g(sh.standoff) + g(sh.blade) * m::cos(tau) + 5.0, 0.0, h);
        }
    }
    out
}

/// `shadePlan(shade, win, wall)`: closed outlines outside the wall, as (along, across) pairs.
pub fn shade_plan(shade: Option<&RawShade>, win: &ShadeWin, wall_t: f64) -> Vec<Vec<[f64; 2]>> {
    let Some(sh) = clean_shade(shade) else { return Vec::new() };
    let raw = raw_of(&sh);
    let mut out = Vec::new();
    let x00 = if win.offset != 0.0 && !win.offset.is_nan() { win.offset } else { 0.0 };
    let sols = shade_solids(Some(&raw), win, wall_t);
    for sol in &sols {
        if sol.part == "blade" {
            continue;
        }
        let [x0, y0, _, x1, y1, _] = sol.bx;
        out.push(vec![[x00 + x0, y0], [x00 + x1, y0], [x00 + x1, y1], [x00 + x0, y1]]);
    }
    if sh.kind == "louvres" {
        let bl: Vec<&ShadeSolid> = sols.iter().filter(|q| q.part == "blade").collect();
        if !bl.is_empty() {
            let ys: Vec<f64> = bl.iter().flat_map(|q| [q.bx[1], q.bx[4]]).collect();
            let y0 = m::min_of(ys.iter().copied());
            let y1 = m::max_of(ys.iter().copied());
            out.push(vec![[x00, y0], [x00 + win.width, y0], [x00 + win.width, y1], [x00, y1]]);
        }
    }
    out
}

/// `roundTenth`
pub fn round_tenth(v: f64) -> f64 {
    m::round(v * 10.0) / 10.0
}
