//! station-offset.js (0.17.0): the numbers behind Civil input: a plan point from a station and an offset, a point from a bearing
//! and a distance, the typed forms of a station, an offset and a coordinate, and the way back from a plan point to its station
//! and offset. Nothing here knows about the page.
//!
//! `readLength` (units.js: lengths with marks and arithmetic) has no Rust counterpart in this crate; [`from_bearing`] and
//! [`read_coord`] take it as a parameter `read_length(text, unit) -> Option<value>`, so a caller that has one gets the JS
//! behaviour exactly and the tests give a plain-number reader.

use serde_json::Value;

use crate::alignment::Alignment;
use crate::js::{self, JsMath};
use crate::parcels::parse_bearing;
use crate::units::{is_num_str, parse_station};

fn fail(why: &str) -> Value {
    crate::jo! { "ok" => false, "why" => why }
}

/// `pointAt(al, sta, off)`: `{ ok, x, y, dir }` or `{ ok: false, why }`: the plan point at a station along an alignment and an
/// offset square to it (right of the direction of travel = +, left = -).
pub fn point_at(al: Option<&Alignment>, sta: f64, off: f64) -> Value {
    let Some(al) = al.filter(|a| a.ok()) else { return fail("line") };
    if !sta.is_finite() || !off.is_finite() {
        return fail("number");
    }
    if !(sta >= al.start - 1e-9 && sta <= al.end + 1e-9) {
        return fail("range");
    }
    match al.point_at(sta) {
        Some(p) if p.x.is_finite() && p.y.is_finite() && p.dir.is_finite() => {
            let q = std::f64::consts::PI / 2.0;
            crate::jo! { "ok" => true, "x" => p.x + (p.dir - q).jcos() * off, "y" => p.y + (p.dir - q).jsin() * off, "dir" => p.dir }
        }
        _ => fail("range"),
    }
}

/// The distance given to [`from_bearing`]: a number, text typed by a person, or nothing.
#[derive(Clone, Debug)]
pub enum Dist {
    Num(f64),
    Text(String),
    Missing,
}
/// `fromBearing(from, text, dist, unit)`: `{ ok, x, y }` or `{ ok: false, why }`: a point `dist` away from `from` on a bearing
/// ("N 45-30-00 E", "S 10 W", "AZ 135.5").
pub fn from_bearing(
    from: Option<(f64, f64)>,
    text: &str,
    dist: &Dist,
    unit: &str,
    read_length: &dyn Fn(&str, &str) -> Option<f64>,
) -> Value {
    let Some((fx, fy)) = from.filter(|f| f.0.is_finite() && f.1.is_finite()) else { return fail("from") };
    let Some(a) = parse_bearing(text) else { return fail("bearing") };
    let d = match dist {
        Dist::Num(d) => *d,
        Dist::Text(t) => read_length(t, unit).unwrap_or(f64::NAN),
        Dist::Missing => read_length("", unit).unwrap_or(f64::NAN),
    };
    if !d.is_finite() || d < 0.0 {
        return fail("distance");
    }
    crate::jo! { "ok" => true, "x" => fx + a.jcos() * d, "y" => fy + a.jsin() * d }
}

/// [`from_bearing`] with the real `readLength` (units.js: marks and arithmetic) behind a typed distance.
pub fn from_bearing_typed(from: Option<(f64, f64)>, text: &str, dist: &Dist, unit: &str) -> Value {
    from_bearing(from, text, dist, unit, &crate::units_length::read_length_value)
}
/// [`read_coord`] with the real `readLength` behind a length such as 12'6".
pub fn read_coord_typed(text: &str, unit: &str) -> Option<f64> {
    read_coord(text, unit, &crate::units_length::read_length_value)
}

/// `readStation(text, unit)`: "10+50" or "1050.5" as a station, or None.
pub fn read_station(text: &str, unit: &str) -> Option<f64> {
    parse_station(text, unit).filter(|v| v.is_finite())
}

/// `readOffset(text)`: "12.5", "-3", "L 3" (= -3), "3 R", "R 4"; None when it is not an offset.
pub fn read_offset(text: &str) -> Option<f64> {
    let s = js::upper(js::trim(text));
    let s = js::replace(crate::re!(r"\s+"), &s, " ", true);
    if s.is_empty() {
        return None;
    }
    let re = crate::re!(r"^(?:([LR])\s*)?([+-]?(?:\d+\.?\d*|\.\d+))(?:\s*([LR]))?$")?;
    let c = re.captures(&s).ok().flatten()?;
    let (m1, m3) = (c.get(1).map(|m| m.as_str()), c.get(3).map(|m| m.as_str()));
    if m1.is_some() && m3.is_some() {
        return None;
    }
    let v = js::str_to_number(c.get(2)?.as_str());
    if !v.is_finite() {
        return None;
    }
    Some(match m1.or(m3) {
        Some("L") => -v.abs(),
        Some("R") => v.abs(),
        _ => v,
    })
}

/// `readCoord(text, unit)`: a northing, an easting or an elevation: "1250400.25", "1,250,400.25" (a length such as 12'6" also
/// reads, through `read_length`).
pub fn read_coord(text: &str, unit: &str, read_length: &dyn Fn(&str, &str) -> Option<f64>) -> Option<f64> {
    let s = js::trim(text).replace(',', "");
    if s.is_empty() {
        return None;
    }
    if is_num_str(&s) {
        return Some(js::str_to_number(&s)).filter(|v| v.is_finite());
    }
    read_length(&s, unit).filter(|v| v.is_finite())
}

/// `stationOffsetOf(al, x, y)`: `{ ok, sta, off, outside }` or `{ ok: false, why }`: the station and offset (right = +) of a plan
/// point; it is [`point_at`]'s inverse.
pub fn station_offset_of(al: Option<&Alignment>, x: f64, y: f64) -> Value {
    let Some(al) = al.filter(|a| a.ok()) else { return fail("line") };
    if !x.is_finite() || !y.is_finite() {
        return fail("number");
    }
    match al.station_offset(x, y) {
        Some(r) if r.sta.is_finite() && r.off.is_finite() => {
            crate::jo! { "ok" => true, "sta" => r.sta, "off" => r.off, "outside" => r.outside }
        }
        _ => fail("line"),
    }
}
