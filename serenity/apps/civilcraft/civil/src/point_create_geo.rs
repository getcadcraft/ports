//! point-create.js (0.17.0, MW.1161): the parts of the module that work on the earth and on a slope — Vincenty's direct and inverse
//! geodesic problems on an ellipsoid of revolution ([`geodetic_direct`], [`geodetic_inverse`], with their series helpers),
//! [`ellipsoid_of`] (the ellipsoid a coordinate system's definition names), [`slope_ratio`] and [`slope_to_ground`]. The survey
//! arithmetic of the 0.16 module is in [`crate::point_create`].

use crate::js::JsHypot;
use crate::js::jnum;
use fancy_regex::Regex;
use serde_json::{Value, json};

/// An ellipsoid of revolution: semi-major axis `a` (metres) and flattening `f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipsoid {
    pub a: f64,
    pub f: f64,
}
/// `GRS80`.
pub const GRS80: Ellipsoid = Ellipsoid { a: 6_378_137.0, f: 1.0 / 298.257_222_101 };

const RAD: f64 = std::f64::consts::PI / 180.0;
const LIMIT: f64 = 1e-12;
const ROUNDS: usize = 200;
/// `ON_GROUND`: the start of a slope is "on the ground" within this (metres).
pub const ON_GROUND: f64 = 0.001;
pub const MEET: f64 = 1e-6;
pub const MAX_STEPS: f64 = 2e6;
const PARALLEL: f64 = 1e-9;

/// `azDeg(r)`: radians to an azimuth in [0, 360).
pub fn az_deg(r: f64) -> f64 {
    (((r / RAD) % 360.0) + 360.0) % 360.0
}
/// `wrapLon(d)`: a longitude in [-180, 180).
pub fn wrap_lon(d: f64) -> f64 {
    ((((d + 180.0) % 360.0) + 360.0) % 360.0) - 180.0
}
/// `okEll(e)`.
pub fn ok_ell(e: &Ellipsoid) -> bool {
    e.a.is_finite() && e.a > 0.0 && e.f.is_finite() && e.f >= 0.0 && e.f < 0.1
}
/// `seriesAB(u2)`: the series A and B of the paper, from u² = cos²α (a² − b²)/b².
pub fn series_ab(u2: f64) -> (f64, f64) {
    (
        1.0 + (u2 / 16384.0) * (4096.0 + u2 * (-768.0 + u2 * (320.0 - 175.0 * u2))),
        (u2 / 1024.0) * (256.0 + u2 * (-128.0 + u2 * (74.0 - 47.0 * u2))),
    )
}
/// `deltaSigma(B, ss, cs, c2m)`.
pub fn delta_sigma(b: f64, ss: f64, cs: f64, c2m: f64) -> f64 {
    b * ss * (c2m + (b / 4.0) * (cs * (-1.0 + 2.0 * c2m * c2m) - (b / 6.0) * c2m * (-3.0 + 4.0 * ss * ss) * (-3.0 + 4.0 * c2m * c2m)))
}

/// `geodeticDirect(lat, lon, azimuthDeg, meters, ell)` → `{ok, lat, lon, backAzimuth}` | `{ok: false, why}`.
pub fn geodetic_direct(lat: f64, lon: f64, azimuth_deg: f64, meters: f64, ell: &Ellipsoid) -> Value {
    if ![lat, lon, azimuth_deg, meters].iter().all(|v| v.is_finite()) || lat.abs() > 90.0 || meters < 0.0 || !ok_ell(ell) {
        return json!({ "ok": false, "why": "input" });
    }
    let (a, f) = (ell.a, ell.f);
    let b = a * (1.0 - f);
    let al1 = azimuth_deg * RAD;
    let (s1, c1) = (al1.sin(), al1.cos());
    let u1 = ((1.0 - f) * (lat * RAD).sin()).atan2((lat * RAD).cos());
    let (su, cu) = (u1.sin(), u1.cos());
    let sig1 = su.atan2(cu * c1);
    let sa = cu * s1;
    let ca2 = (1.0 - sa * sa).max(0.0);
    let (aa, bb) = series_ab((ca2 * (a * a - b * b)) / (b * b));
    let mut sig = meters / (b * aa);
    let (mut ss, mut cs, mut c2m, mut done) = (0.0, 1.0, 1.0, false);
    for _ in 0..ROUNDS {
        c2m = (2.0 * sig1 + sig).cos();
        ss = sig.sin();
        cs = sig.cos();
        let next = meters / (b * aa) + delta_sigma(bb, ss, cs, c2m);
        let d = (next - sig).abs();
        sig = next;
        if d < LIMIT {
            done = true;
            break;
        }
    }
    if !done {
        return json!({ "ok": false, "why": "antipodal" });
    }
    c2m = (2.0 * sig1 + sig).cos();
    ss = sig.sin();
    cs = sig.cos();
    let t = su * ss - cu * cs * c1;
    let lat2 = (su * cs + cu * ss * c1).atan2((1.0 - f) * sa.hypot2(t));
    let lam = (ss * s1).atan2(cu * cs - su * ss * c1);
    let c = (f / 16.0) * ca2 * (4.0 + f * (4.0 - 3.0 * ca2));
    let l = lam - (1.0 - c) * f * sa * (sig + c * ss * (c2m + c * cs * (-1.0 + 2.0 * c2m * c2m)));
    json!({ "ok": true, "lat": jnum(lat2 / RAD), "lon": jnum(wrap_lon(lon + l / RAD)), "backAzimuth": jnum(az_deg(sa.atan2(-t) + std::f64::consts::PI)) })
}

/// `geodeticInverse(lat1, lon1, lat2, lon2, ell)` → `{ok, meters, azimuth, backAzimuth}` | `{ok: false, why}`.
pub fn geodetic_inverse(lat1: f64, lon1: f64, lat2: f64, lon2: f64, ell: &Ellipsoid) -> Value {
    if ![lat1, lon1, lat2, lon2].iter().all(|v| v.is_finite()) || lat1.abs() > 90.0 || lat2.abs() > 90.0 || !ok_ell(ell) {
        return json!({ "ok": false, "why": "input" });
    }
    let (a, f) = (ell.a, ell.f);
    let b = a * (1.0 - f);
    let l = wrap_lon(lon2 - lon1) * RAD;
    let u1 = ((1.0 - f) * (lat1 * RAD).sin()).atan2((lat1 * RAD).cos());
    let u2 = ((1.0 - f) * (lat2 * RAD).sin()).atan2((lat2 * RAD).cos());
    let (s1, c1, s2, c2) = (u1.sin(), u1.cos(), u2.sin(), u2.cos());
    let (mut lam, mut sl, mut cl) = (l, 0.0f64, 1.0f64);
    let (mut ss, mut cs, mut sig, mut ca2, mut c2m, mut done) = (0.0f64, 1.0f64, 0.0f64, 1.0f64, 0.0f64, false);
    for _ in 0..ROUNDS {
        sl = lam.sin();
        cl = lam.cos();
        ss = (c2 * sl).hypot2(c1 * s2 - s1 * c2 * cl);
        cs = s1 * s2 + c1 * c2 * cl;
        if ss < 1e-15 {
            if cs > 0.0 {
                return json!({ "ok": true, "meters": 0, "azimuth": 0, "backAzimuth": 180 });
            }
            return json!({ "ok": false, "why": "antipodal" });
        }
        sig = ss.atan2(cs);
        let sa = (c1 * c2 * sl) / ss;
        ca2 = (1.0 - sa * sa).max(0.0);
        c2m = if ca2 > 1e-15 { cs - (2.0 * s1 * s2) / ca2 } else { 0.0 };
        let c = (f / 16.0) * ca2 * (4.0 + f * (4.0 - 3.0 * ca2));
        let next = l + (1.0 - c) * f * sa * (sig + c * ss * (c2m + c * cs * (-1.0 + 2.0 * c2m * c2m)));
        let d = (next - lam).abs();
        lam = next;
        if lam.abs() > std::f64::consts::PI {
            break;
        }
        if d < LIMIT {
            done = true;
            break;
        }
    }
    if !done {
        return json!({ "ok": false, "why": "antipodal" });
    }
    sl = lam.sin();
    cl = lam.cos();
    let (aa, bb) = series_ab((ca2 * (a * a - b * b)) / (b * b));
    json!({
        "ok": true,
        "meters": jnum(b * aa * (sig - delta_sigma(bb, ss, cs, c2m))),
        "azimuth": jnum(az_deg((c2 * sl).atan2(c1 * s2 - s1 * c2 * cl))),
        "backAzimuth": jnum(az_deg((c1 * sl).atan2(-s1 * c2 + c1 * s2 * cl) + std::f64::consts::PI)),
    })
}

/// `ELLPS`: `(name, a, 1/f or None, b or None)`; 1/f = 0 is a sphere.
const ELLPS: [(&str, f64, Option<f64>, Option<f64>); 16] = [
    ("GRS80", 6_378_137.0, Some(298.257_222_101), None),
    ("WGS84", 6_378_137.0, Some(298.257_223_563), None),
    ("WGS72", 6_378_135.0, Some(298.26), None),
    ("GRS67", 6_378_160.0, Some(298.247_167_427), None),
    ("intl", 6_378_388.0, Some(297.0), None),
    ("clrk66", 6_378_206.4, None, Some(6_356_583.8)),
    ("clrk80", 6_378_249.145, Some(293.4663), None),
    ("clrk80ign", 6_378_249.2, Some(293.466_021_293_626_9), None),
    ("bessel", 6_377_397.155, Some(299.152_812_8), None),
    ("airy", 6_377_563.396, None, Some(6_356_256.91)),
    ("mod_airy", 6_377_340.189, None, Some(6_356_034.446)),
    ("krass", 6_378_245.0, Some(298.3), None),
    ("aust_SA", 6_378_160.0, Some(298.25), None),
    ("evrst30", 6_377_276.345, Some(300.8017), None),
    ("helmert", 6_378_200.0, Some(298.3), None),
    ("sphere", 6_370_997.0, Some(0.0), None),
];
const DATUMS: [(&str, &str); 10] = [
    ("WGS84", "WGS84"),
    ("NAD83", "GRS80"),
    ("NAD27", "clrk66"),
    ("GGRS87", "GRS80"),
    ("potsdam", "bessel"),
    ("carthage", "clrk80ign"),
    ("hermannskogel", "bessel"),
    ("ire65", "mod_airy"),
    ("nzgd49", "intl"),
    ("OSGB36", "airy"),
];

fn make_ell(a: f64, rf: Option<f64>, bb: Option<f64>) -> Option<Ellipsoid> {
    let f = match bb {
        Some(b) if b.is_finite() => (a - b) / a,
        _ => {
            if rf == Some(0.0) {
                0.0
            } else {
                1.0 / rf.unwrap_or(f64::NAN)
            }
        }
    };
    let e = Ellipsoid { a, f };
    ok_ell(&e).then_some(e)
}

/// `Number(text)` for the definition's values (the JS `Number()` of a `\S+` token).
fn num_of(s: &str) -> f64 {
    crate::js::str_to_number(s)
}

/// `val(k)` of `ellipsoidOf`: the first `+k=value` token of the definition.
fn def_val<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let key = format!("+{k}=");
    s.split(|c: char| c.is_whitespace()).find_map(|tok| tok.strip_prefix(key.as_str()).filter(|v| !v.is_empty()))
}

/// `ellipsoidOf(def)`: the ellipsoid a definition names (`+a=` with `+rf=`, `+f=` or `+b=`; `+R=`; `+ellps=`; `+datum=`; a WKT
/// SPHEROID); `None` when it cannot be read.
pub fn ellipsoid_of(def: &str) -> Option<Ellipsoid> {
    let s = def;
    if let Ok(re) = Regex::new(r#"(?i)(?:SPHEROID|ELLIPSOID)\s*\[\s*"[^"]*"\s*,\s*([\d.]+)\s*,\s*([\d.]+)"#) {
        if let Ok(Some(m)) = re.captures(s) {
            let a = num_of(m.get(1).map_or("", |x| x.as_str()));
            let inv = num_of(m.get(2).map_or("", |x| x.as_str()));
            let e = Ellipsoid { a, f: if inv == 0.0 { 0.0 } else { 1.0 / inv } };
            return ok_ell(&e).then_some(e);
        }
    }
    if let Some(r) = def_val(s, "R") {
        return make_ell(num_of(r), Some(0.0), None);
    }
    if let Some(av) = def_val(s, "a") {
        let a = num_of(av);
        if let Some(rf) = def_val(s, "rf") {
            return make_ell(a, Some(num_of(rf)), None);
        }
        if let Some(fv) = def_val(s, "f") {
            let e = Ellipsoid { a, f: num_of(fv) };
            return ok_ell(&e).then_some(e);
        }
        if let Some(bv) = def_val(s, "b") {
            return make_ell(a, None, Some(num_of(bv)));
        }
        return None;
    }
    let name = def_val(s, "ellps").or_else(|| def_val(s, "datum").and_then(|d| DATUMS.iter().find(|(k, _)| *k == d).map(|(_, v)| *v)))?;
    let (_, a, rf, bb) = ELLPS.iter().find(|(k, ..)| *k == name)?;
    make_ell(*a, *rf, *bb)
}

/// `slopeRatio(text)`: "2:1" = run : rise, "50%", "-50%"; a signed rise / run, or `None`.
pub fn slope_ratio(text: &str) -> Option<f64> {
    let s: String = text.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let num = r"([+-]?(?:\d+(?:\.\d*)?|\.\d+))";
    if let Ok(re) = Regex::new(&format!("^{num}%$")) {
        if let Ok(Some(m)) = re.captures(&s) {
            return Some(num_of(m.get(1)?.as_str()) / 100.0);
        }
    }
    let re = Regex::new(&format!("^{num}:{num}$")).ok()?;
    let m = re.captures(&s).ok()??;
    let (run, rise) = (num_of(m.get(1)?.as_str()), num_of(m.get(2)?.as_str()));
    (run != 0.0 && run.is_finite() && rise.is_finite()).then(|| rise / run)
}

/// Options of [`slope_to_ground`]: the walking step (None = the default) and how close the start counts as on the ground.
#[derive(Clone, Copy, Debug)]
pub struct SlopeOpts {
    pub step: Option<f64>,
    pub max: f64,
    pub on_tol: f64,
}
impl SlopeOpts {
    pub fn new(max: f64) -> SlopeOpts {
        SlopeOpts { step: None, max, on_tol: ON_GROUND }
    }
}

/// `slopeToGround(from, theta, slope, side, groundAt, opts)`: walk from `from` (x, y, z) on the plan direction `theta`, rising or
/// falling `slope`, until the line first meets the ground (`ground_at` returns `None` off the surface). `side` is `up`, `down` or
/// anything else (either). → `{ok, x, y, z, run, rise, up}` | `{ok: false, why}`.
pub fn slope_to_ground(
    from: (f64, f64, f64),
    theta: f64,
    slope: f64,
    side: &str,
    ground_at: &dyn Fn(f64, f64) -> Option<f64>,
    o: &SlopeOpts,
) -> Value {
    let (fx, fy, fz) = from;
    let max = o.max;
    if !(fx.is_finite() && fy.is_finite()) || !theta.is_finite() || !slope.is_finite() || !max.is_finite() || !(max > 0.0) {
        return json!({ "ok": false, "why": "input" });
    }
    if !fz.is_finite() {
        return json!({ "ok": false, "why": "noz" });
    }
    if slope.abs() < PARALLEL {
        return json!({ "ok": false, "why": "flat" });
    }
    let g0 = match ground_at(fx, fy) {
        Some(g) if g.is_finite() => g,
        _ => return json!({ "ok": false, "why": "off" }),
    };
    let d0 = fz - g0;
    if d0.abs() <= o.on_tol {
        return json!({ "ok": false, "why": "on" });
    }
    let up = match side {
        "up" => true,
        "down" => false,
        _ => d0 < 0.0,
    };
    let k = if up { slope.abs() } else { -slope.abs() };
    let (cx, cy) = (theta.cos(), theta.sin());
    let step = o.step.filter(|s| s.is_finite() && *s > 0.0).unwrap_or_else(|| (max / 200.0).min(1.0));
    let h = step.max(max / MAX_STEPS);
    let above = d0 > 0.0;
    let met = |d: f64| if above { d <= 0.0 } else { d >= 0.0 };
    let gap = |run: f64| -> Option<f64> { ground_at(fx + cx * run, fy + cy * run).filter(|g| g.is_finite()).map(|g| fz + k * run - g) };
    let answer = |run: f64| -> Value {
        let (x, y) = (fx + cx * run, fy + cy * run);
        let z = ground_at(x, y).unwrap_or(f64::NAN);
        json!({ "ok": true, "x": jnum(x), "y": jnum(y), "z": jnum(z), "run": jnum(run), "rise": jnum(z - fz), "up": up })
    };
    let cross = |mut a: f64, mut b: f64| -> Value {
        while b - a > MEET {
            let m = (a + b) / 2.0;
            if m <= a || m >= b {
                break;
            }
            match gap(m) {
                Some(d) if !met(d) => a = m,
                _ => b = m,
            }
        }
        answer(if gap(b).is_none() { a } else { b })
    };
    let mut lo = 0.0f64;
    let mut i = 1.0f64;
    while lo < max {
        let run = (i * h).min(max);
        match gap(run) {
            None => {
                let (mut a, mut b) = (lo, run);
                while b - a > MEET {
                    let m = (a + b) / 2.0;
                    if gap(m).is_none() {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                return match gap(a) {
                    Some(da) if met(da) => cross(lo, a),
                    _ => json!({ "ok": false, "why": "edge", "run": jnum(a) }),
                };
            }
            Some(d) => {
                if met(d) {
                    return cross(lo, run);
                }
            }
        }
        lo = run;
        i += 1.0;
    }
    json!({ "ok": false, "why": "edge", "run": jnum(lo) })
}
