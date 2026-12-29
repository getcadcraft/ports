//! massing-options.js (0.17.0): BimCraft's room-program massing options on a CivilCraft lot. DOM-free, no strings.
//!
//! [`read_options`] reads a `*-massing-options.json` safely (sizes bounded, text cut, a footprint that is not a simple polygon is
//! refused), [`fit_option`] turns an alternative and slides it until as much of it as possible stands inside the buildable
//! envelope, [`to_mass`] makes the mass, [`envelope_file`] gives the envelope back to BimCraft as a `cadcraft-massing-envelope`.
//!
//! One difference: `JSON.parse` reads `1e999` as Infinity (then the point is dropped as not finite); serde_json refuses the number,
//! so such a file reads as "not JSON".

use serde_json::{Value, json};

use crate::geo::P2;
use crate::js::{self, JsMath};
use crate::massing::{Mass, centroid, clean_mass, signed_area};
use crate::parcels::{Corner, read_corners};
use crate::units::metres_per;
use crate::zoning::{Zone, envelope, inside_area};

const MAX_BYTES: usize = 2_000_000;
const MAX_OPTIONS: usize = 40;
const MAX_PTS: usize = 200;

fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
/// `clean(s, n)`: control characters to spaces, trimmed, cut to `n` characters (UTF-16 units).
fn clean(v: Option<&Value>, n: i64) -> String {
    let s: String = js::string_or_empty(v).chars().map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}') { ' ' } else { c }).collect();
    js::slice16_range(&js::trim(&s), 0, Some(n))
}

/// `longestEdge(pts)`: `(length, angle)` of the longest edge (the first of equals; `(-1, 0)` for no points).
pub fn longest_edge(pts: &[P2]) -> (f64, f64) {
    let mut best = (-1.0, 0.0);
    for i in 0..pts.len() {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % pts.len())) else { continue };
        let d = js::hypot(b.x - a.x, b.y - a.y);
        if d > best.0 {
            best = (d, (b.y - a.y).jatan2(b.x - a.x));
        }
    }
    best
}

/// One alternative building: outline in mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Option_ {
    pub key: String,
    pub name: String,
    pub pts: Vec<P2>,
    pub floors: f64,
    pub floor_height: f64,
    pub use_: String,
    pub area_m2: f64,
    pub gfa_m2: f64,
    /// The longest edge's angle, degrees.
    pub longest: f64,
}
/// One row of the room program.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramRow {
    pub name: String,
    pub count: f64,
    pub area_m2: f64,
    pub ground: bool,
}
/// What `readOptions` answers. `error` is a catalog key (`mo.err.*`); `notes` are the names of skipped alternatives (`mo.note.skip`).
#[derive(Clone, Debug, PartialEq)]
pub struct ReadOptions {
    pub ok: bool,
    pub error: Option<&'static str>,
    pub options: Vec<Option_>,
    pub program: Vec<ProgramRow>,
    pub notes: Vec<String>,
}
fn bad(error: &'static str) -> ReadOptions {
    ReadOptions { ok: false, error: Some(error), options: vec![], program: vec![], notes: vec![] }
}

/// `simple(pts)`: true when no two non-neighbouring edges cross (a plain polygon).
pub fn simple(pts: &[P2]) -> bool {
    let n = pts.len();
    let o = |p: &P2, q: &P2, r: &P2| -> f64 {
        let v = (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
        if v.is_nan() {
            f64::NAN
        } else if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            v
        }
    };
    // `a !== b` on Math.sign results: NaN differs from everything, 0 equals -0
    let ne = |a: f64, b: f64| a.is_nan() || b.is_nan() || a != b;
    let cross = |a: &P2, b: &P2, c: &P2, d: &P2| ne(o(a, b, c), o(a, b, d)) && ne(o(c, d, a), o(c, d, b));
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if let (Some(a), Some(b), Some(c), Some(d)) = (pts.get(i), pts.get((i + 1) % n), pts.get(j), pts.get((j + 1) % n))
                && cross(a, b, c, d)
            {
                return false;
            }
        }
    }
    true
}

/// `readOptions(text)`.
pub fn read_options(text: Option<&str>) -> ReadOptions {
    let Some(text) = text else { return bad("mo.err.size") };
    if js::len16(text) as f64 > MAX_BYTES as f64 {
        return bad("mo.err.size");
    }
    let Ok(j) = serde_json::from_str::<Value>(text) else { return bad("mo.err.json") };
    let is_format = j.get("format").and_then(Value::as_str) == Some("cadcraft-massing-options");
    if !j.is_object() || !is_format {
        return bad("mo.err.format");
    }
    if j.get("version").and_then(Value::as_f64) != Some(1.0) {
        return bad("mo.err.version");
    }
    if j.get("units").and_then(Value::as_str) != Some("mm") {
        return bad("mo.err.units");
    }
    let mut notes = Vec::new();
    let mut options: Vec<Option_> = Vec::new();
    let empty = Vec::new();
    for m in j.get("masses").and_then(Value::as_array).unwrap_or(&empty).iter().take(MAX_OPTIONS) {
        let pts: Vec<P2> = m
            .get("pts")
            .and_then(Value::as_array)
            .unwrap_or(&empty)
            .iter()
            .take(MAX_PTS)
            .filter_map(|p| {
                let (x, y) = (fin(p.get("x"))?, fin(p.get("y"))?);
                (x.abs() < 1e8 && y.abs() < 1e8).then_some(P2 { x, y })
            })
            .collect();
        let a = signed_area(&pts).abs();
        let skip = |notes: &mut Vec<String>| {
            let name = if m.get("name").is_none_or(Value::is_null) { m.get("key") } else { m.get("name") };
            notes.push(clean(name, 60));
        };
        if pts.len() < 3 || a < 1.0 || !simple(&pts) {
            skip(&mut notes);
            continue;
        }
        let floors = match fin(m.get("floors")) {
            Some(f) if f >= 1.0 => 200f64.min(js::round(f)),
            _ => 0.0,
        };
        let fh = match fin(m.get("floorHeight")) {
            Some(h) if (1000.0..=20000.0).contains(&h) => h,
            _ => 0.0,
        };
        if floors == 0.0 || fh == 0.0 {
            skip(&mut notes);
            continue;
        }
        let key = clean(m.get("key"), 40);
        let name = clean(m.get("name"), 80);
        options.push(Option_ {
            key: if key.is_empty() { format!("o{}", options.len() + 1) } else { key },
            name: if name.is_empty() { format!("Option {}", options.len() + 1) } else { name },
            floors,
            floor_height: fh,
            use_: clean(m.get("use"), 60),
            area_m2: a / 1e6,
            gfa_m2: (a / 1e6) * floors,
            longest: longest_edge(&pts).1 * 180.0 / std::f64::consts::PI,
            pts,
        });
    }
    let program: Vec<ProgramRow> = j
        .get("program")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .iter()
        .take(200)
        .map(|r| ProgramRow {
            name: clean(r.get("name"), 60),
            count: fin(r.get("count")).map_or(1.0, |c| js::max(0.0, js::min(1e4, c))),
            area_m2: fin(r.get("area_m2")).map_or(0.0, |c| js::max(0.0, js::min(1e7, c))),
            ground: r.get("ground") == Some(&Value::Bool(true)),
        })
        .filter(|r| !r.name.is_empty())
        .collect();
    if options.is_empty() {
        return ReadOptions { ok: false, error: Some("mo.err.empty"), options, program, notes };
    }
    ReadOptions { ok: true, error: None, options, program, notes }
}

fn turn(pts: &[P2], c: P2, ang: f64, to: P2) -> Vec<P2> {
    let (co, si) = (ang.jcos(), ang.jsin());
    pts.iter().map(|p| P2 { x: to.x + (p.x - c.x) * co - (p.y - c.y) * si, y: to.y + (p.x - c.x) * si + (p.y - c.y) * co }).collect()
}

/// `fitOption(option, polygon, units)`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub pts: Vec<P2>,
    pub centre: P2,
    /// Degrees, 0..360.
    pub rotation: f64,
    /// 0-1 of the footprint inside the envelope.
    pub inside: f64,
    /// Area outside, project units squared.
    pub outside: f64,
}
struct Cur {
    pts: Vec<P2>,
    inside: f64,
    centre: P2,
    rot: f64,
    d: f64,
}

/// `fitOption(option, polygon, units)`: the option turned and slid to stand as much as possible inside `polygon` (the envelope);
/// `Err("mo.err.envelope")` when there is no polygon.
pub fn fit_option(option: &Option_, polygon: Option<&[P2]>, units: &str) -> Result<Fit, &'static str> {
    let k = 0.001 / metres_per(units).filter(|m| *m != 0.0).unwrap_or(0.3048);
    let base: Vec<P2> = option.pts.iter().map(|p| P2 { x: p.x * k, y: p.y * k }).collect();
    let c0 = centroid(&base);
    let area = signed_area(&base).abs();
    let polygon = match polygon {
        Some(p) if p.len() >= 3 => p,
        _ => return Err("mo.err.envelope"),
    };
    let ec = centroid(polygon);
    let edge = longest_edge(polygon);
    let own = longest_edge(&base);
    let mut lo = P2 { x: f64::INFINITY, y: f64::INFINITY };
    let mut hi = P2 { x: f64::NEG_INFINITY, y: f64::NEG_INFINITY };
    for p in polygon {
        lo = P2 { x: js::min(lo.x, p.x), y: js::min(lo.y, p.y) };
        hi = P2 { x: js::max(hi.x, p.x), y: js::max(hi.y, p.y) };
    }
    let mut best: Option<Cur> = None;
    for q in 0..4 {
        let rot = edge.1 - own.1 + (f64::from(q) * std::f64::consts::PI) / 2.0;
        let mut span = js::max(hi.x - lo.x, hi.y - lo.y) / 2.0;
        let mut at = ec;
        let mut cur: Option<Cur> = None;
        for _pass in 0..5 {
            for i in -3..=3 {
                for j in -3..=3 {
                    let to = P2 { x: at.x + (f64::from(i) / 3.0) * span, y: at.y + (f64::from(j) / 3.0) * span };
                    let pts = turn(&base, c0, rot, to);
                    let inside = inside_area(Some(polygon), &pts) / area;
                    let d = js::hypot(to.x - ec.x, to.y - ec.y);
                    let better = match &cur {
                        None => true,
                        Some(c) => inside > c.inside + 1e-9 || ((inside - c.inside).abs() <= 1e-9 && d < c.d),
                    };
                    if better {
                        cur = Some(Cur { pts, inside, centre: to, rot, d });
                    }
                }
            }
            if let Some(c) = &cur {
                at = c.centre;
            }
            span /= 3.0;
        }
        if let Some(c) = cur {
            let better = match &best {
                None => true,
                Some(b) => c.inside > b.inside + 1e-9 || ((c.inside - b.inside).abs() <= 1e-9 && c.d < b.d),
            };
            if better {
                best = Some(c);
            }
        }
    }
    let b = best.ok_or("mo.err.envelope")?;
    Ok(Fit {
        rotation: ((b.rot * 180.0) / std::f64::consts::PI + 360.0) % 360.0,
        inside: js::min(1.0, b.inside),
        outside: js::max(0.0, area * (1.0 - b.inside)),
        pts: b.pts,
        centre: b.centre,
    })
}

/// `toMass(option, fit, { parcel, units })`: a mass for `state.masses` (no id), or None when `cleanMass` refuses it.
pub fn to_mass(option: &Option_, fit: &Fit, parcel: Option<&str>, units: &str) -> Option<Mass> {
    let k = 0.001 / metres_per(units).filter(|m| *m != 0.0).unwrap_or(0.3048);
    let pts: Vec<Value> = fit.pts.iter().map(|p| json!({ "x": js::jnum(p.x), "y": js::jnum(p.y) })).collect();
    clean_mass(
        &json!({ "name": option.name, "pts": pts, "floors": option.floors, "floorHeight": js::jnum(option.floor_height * k), "use": option.use_, "parcel": parcel }),
        units,
    )
}

/// `envelopeFile(parcel, zone, units)`: `{ ok, area, file }` or `{ ok: false, problem }`: the buildable area as a
/// `cadcraft-massing-envelope` (mm; `polygon` in BimCraft's local frame, `project` in the lot's own). `parcel` is the project's
/// parcel object (`pts`, `name`, `id`).
pub fn envelope_file(parcel: &Value, zone: &Zone, units: &str) -> Value {
    let corners: Vec<Corner> = read_corners(parcel.get("pts"));
    let env = envelope(&corners, zone);
    let Some(poly) = env.poly.as_ref().filter(|p| !p.is_empty()) else {
        return json!({ "ok": false, "problem": env.problem.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| "fold".into()) });
    };
    let mm = metres_per(units).filter(|m| *m != 0.0).unwrap_or(0.3048) * 1000.0;
    let c = longest_edge(poly).1;
    let (co, si) = ((-c).jcos(), (-c).jsin());
    let turned: Vec<P2> = poly.iter().map(|p| P2 { x: p.x * co - p.y * si, y: p.x * si + p.y * co }).collect();
    let minx = turned.iter().map(|p| p.x).fold(f64::INFINITY, js::min);
    let miny = turned.iter().map(|p| p.y).fold(f64::INFINITY, js::min);
    let round = |v: f64| js::round(v * 10.0) / 10.0;
    let name = if js::truthy(parcel.get("name")) { parcel.get("name") } else { parcel.get("id") };
    let pt = |p: &P2, ox: f64, oy: f64| json!({ "x": js::jnum(round((p.x - ox) * mm)), "y": js::jnum(round((p.y - oy) * mm)) });
    json!({
        "ok": true,
        "area": js::jnum(env.area),
        "file": {
            "format": "cadcraft-massing-envelope", "version": 1, "units": "mm", "parcel": clean(name, 80),
            "note": "polygon: the buildable area with its longest edge along +x and its lowest corner at 0,0 \u{2014} pass it as `envelope` to BimCraft's massing_describe. project: the same polygon in the lot's own coordinates; angle is the turn between the two.",
            "angle": js::jnum(round((c * 180.0) / std::f64::consts::PI)),
            "areaM2": js::jnum(js::round(env.area * (mm / 1000.0).powi(2) * 100.0) / 100.0),
            "polygon": turned.iter().map(|p| pt(p, minx, miny)).collect::<Vec<_>>(),
            "project": poly.iter().map(|p| pt(p, 0.0, 0.0)).collect::<Vec<_>>(),
        }
    })
}
