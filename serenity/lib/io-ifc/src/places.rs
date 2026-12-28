//! places.js: where an added model or point cloud sits beside the model it is opened with, and the record of it kept in
//! that model. A place is `{ x, y, z (meters), turn (degrees, counterclockwise in plan) }` in the host's coordinates
//! (Z up): `p_host = T(x, y, z) · Rz(turn) · p_added`. The record is one IfcText per added file in the project's property
//! set `CadCraft_Places`, named `<kind>:<file name>`, holding JSON.

use crate::js_json::{self, J};
use crate::jsmath::{self, JsMath};

pub const PLACES_PSET: &str = "CadCraft_Places";
pub const HASH_BYTES: usize = 1_048_576;
pub const ZERO: Place = Place { x: 0.0, y: 0.0, z: 0.0, turn: 0.0 };

/// `{ x, y, z, turn }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub turn: f64,
}

fn rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}
fn round(v: f64) -> f64 {
    let r = jsmath::round(v * 1e9) / 1e9;
    if r == 0.0 { 0.0 } else { r }
}
fn norm(d: f64) -> f64 {
    let mut a = d % 360.0;
    if a > 180.0 {
        a -= 360.0;
    }
    if a <= -180.0 {
        a += 360.0;
    }
    round(a)
}
/// `v || 0`
fn or0(v: f64) -> f64 {
    if v == 0.0 || v.is_nan() { 0.0 } else { v }
}

/// `matOf(place)`: the column-major 4 × 4.
pub fn mat_of(p: &Place) -> [f64; 16] {
    let t = rad(or0(p.turn));
    let (c, s) = (t.jcos(), t.jsin());
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, or0(p.x), or0(p.y), or0(p.z), 1.0]
}

/// `placeOfMat(M)`: the turn about Z and the move of a rigid matrix.
pub fn place_of_mat(m: &[f64; 16]) -> Place {
    Place { x: round(m[12]), y: round(m[13]), z: round(m[14]), turn: norm(m[1].jatan2(m[0]) * 180.0 / std::f64::consts::PI) }
}

fn rot(deg: f64, x: f64, y: f64) -> (f64, f64) {
    let a = rad(deg);
    let (c, s) = (a.jcos(), a.jsin());
    (c * x - s * y, s * x + c * y)
}

/// `compose(a, b)`: b first, then a.
pub fn compose(a: &Place, b: &Place) -> Place {
    let (x, y) = rot(or0(a.turn), or0(b.x), or0(b.y));
    Place { x: round(x + or0(a.x)), y: round(y + or0(a.y)), z: round(or0(a.z) + or0(b.z)), turn: norm(or0(a.turn) + or0(b.turn)) }
}

/// `invert(a)`
pub fn invert(a: &Place) -> Place {
    let (x, y) = rot(-or0(a.turn), -or0(a.x), -or0(a.y));
    Place { x: round(x), y: round(y), z: round(-or0(a.z)), turn: norm(-or0(a.turn)) }
}

/// `turnAbout(place, deg, [cx, cy, cz])`: turn a placed model about a point given in host coordinates.
pub fn turn_about(p: &Place, deg: f64, c: &[f64; 3]) -> Place {
    let (x, y) = rot(deg, p.x - c[0], p.y - c[1]);
    Place { x: round(c[0] + x), y: round(c[1] + y), z: p.z, turn: norm(p.turn + deg) }
}

/// `fromTwoPoints([[a0, b0], [a1, b1]])`: a = a point as it is now (host coordinates), b = where it goes.
pub fn from_two_points(a0: [f64; 3], b0: [f64; 3], a1: [f64; 3], b1: [f64; 3]) -> Place {
    let from = (a1[1] - a0[1]).jatan2(a1[0] - a0[0]);
    let to = (b1[1] - b0[1]).jatan2(b1[0] - b0[0]);
    let turn = norm((to - from) * 180.0 / std::f64::consts::PI);
    let (x, y) = rot(turn, a0[0], a0[1]);
    Place { x: round(b0[0] - x), y: round(b0[1] - y), z: round(b0[2] - a0[2]), turn }
}

/// `hashOf(bytes)`: FNV-1a, two lanes, over the first megabyte: 16 hex digits.
pub fn hash_of(bytes: &[u8]) -> String {
    let n = bytes.len().min(HASH_BYTES);
    let (mut a, mut b) = (0x811c_9dc5u32, 0x050c_5d1fu32);
    for (i, &u) in bytes.iter().take(n).enumerate() {
        let u = u32::from(u);
        a = (a ^ u).wrapping_mul(0x0100_0193);
        let lane = u32::try_from(i & 255).unwrap_or(0);
        b = (b ^ u ^ lane).wrapping_mul(0x0100_0193);
    }
    format!("{a:08x}{b:08x}")
}

/// One kept place of an added file (`kind` 'model' | 'cloud').
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceRecord {
    pub file: String,
    pub kind: String,
    /// as the record's JSON holds them (any type; `findRecord` compares them as JS does)
    pub size: J,
    pub hash: J,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub turn: f64,
    pub tilt: Option<[f64; 2]>,
    pub by: String,
    pub up: Option<String>,
    pub angle: Option<f64>,
    pub scale: Option<f64>,
}

impl PlaceRecord {
    /// The record as a plain place.
    pub fn place(&self) -> Place {
        Place { x: self.x, y: self.y, z: self.z, turn: self.turn }
    }
    /// A record to write: a model by hand, size / hash unknown.
    pub fn new(file: &str, kind: &str, p: &Place) -> PlaceRecord {
        PlaceRecord {
            file: file.to_string(),
            kind: kind.to_string(),
            size: J::Null,
            hash: J::Null,
            x: p.x,
            y: p.y,
            z: p.z,
            turn: p.turn,
            tilt: None,
            by: "typed".into(),
            up: None,
            angle: None,
            scale: None,
        }
    }
}

/// `String(x).slice(0, 200)` by UTF-16 units.
fn slice200(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().take(200).collect();
    String::from_utf16_lossy(&u)
}

/// `recordName(rec)`: `model:<file>` / `cloud:<file>` (file cut at 200 UTF-16 units).
pub fn record_name(r: &PlaceRecord) -> String {
    format!("{}:{}", if r.kind == "cloud" { "cloud" } else { "model" }, slice200(&r.file))
}

/// A number as `JSON.stringify` writes it (null for NaN / infinity).
fn num_json(out: &mut String, x: f64) {
    if x.is_finite() {
        out.push_str(&crate::write::js_num(x));
    } else {
        out.push_str("null");
    }
}
fn str_json(out: &mut String, s: &str) {
    crate::util::push_json_str(out, s);
}
fn j_json(out: &mut String, v: &J) {
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => num_json(out, *n),
        J::Str(s) => str_json(out, s),
        J::Arr(a) => {
            out.push('[');
            for (k, x) in a.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                j_json(out, x);
            }
            out.push(']');
        }
        J::Obj(o) => {
            out.push('{');
            for (k, (n, x)) in o.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                str_json(out, n);
                out.push(':');
                j_json(out, x);
            }
            out.push('}');
        }
    }
}

/// `packRecord(rec)`: the JSON text kept in the property set.
pub fn pack_record(r: &PlaceRecord) -> String {
    let mut o = String::from("{\"file\":");
    str_json(&mut o, &r.file);
    o.push_str(",\"kind\":");
    str_json(&mut o, if r.kind == "cloud" { "cloud" } else { "model" });
    o.push_str(",\"size\":");
    match &r.size {
        v if v.truthy() => j_json(&mut o, v),
        _ => o.push('0'),
    }
    o.push_str(",\"hash\":");
    match &r.hash {
        v if v.truthy() => j_json(&mut o, v),
        _ => o.push_str("\"\""),
    }
    for (k, v) in [("x", r.x), ("y", r.y), ("z", r.z)] {
        o.push_str(&format!(",\"{k}\":"));
        num_json(&mut o, round(v));
    }
    o.push_str(",\"turn\":");
    num_json(&mut o, norm(or0(r.turn)));
    o.push_str(",\"by\":");
    str_json(&mut o, if r.by.is_empty() { "typed" } else { &r.by });
    if let Some(t) = r.tilt {
        o.push_str(",\"tilt\":[");
        num_json(&mut o, round(t[0]));
        o.push(',');
        num_json(&mut o, round(t[1]));
        o.push(']');
    }
    if let Some(u) = r.up.as_deref().filter(|u| !u.is_empty()) {
        o.push_str(",\"up\":");
        str_json(&mut o, u);
    }
    if let Some(a) = r.angle {
        o.push_str(",\"angle\":");
        num_json(&mut o, round(a));
    }
    if let Some(s) = r.scale.filter(|s| *s != 1.0 && *s != 0.0 && !s.is_nan()) {
        o.push_str(",\"scale\":");
        num_json(&mut o, round(s));
    }
    o.push('}');
    o
}

/// `parseRecords({ name: text })`: the records of the property set, in the order given (the caller lists each name once).
pub fn parse_records(props: &[(String, String)]) -> Vec<PlaceRecord> {
    let mut out = Vec::new();
    for (name, text) in props {
        if !(name.starts_with("model:") || name.starts_with("cloud:")) || text.is_empty() {
            continue;
        }
        let Some(r) = js_json::parse(text) else { continue };
        let Some(J::Str(file)) = r.get("file") else { continue };
        let (Some(x), Some(y), Some(z), Some(turn)) = (
            r.get("x").and_then(J::finite),
            r.get("y").and_then(J::finite),
            r.get("z").and_then(J::finite),
            r.get("turn").and_then(J::finite),
        ) else {
            continue;
        };
        let tilt = match r.get("tilt") {
            Some(J::Arr(a)) if a.len() == 2 => match (a.first().and_then(J::finite), a.get(1).and_then(J::finite)) {
                (Some(p), Some(q)) => Some([p, q]),
                _ => None,
            },
            _ => None,
        };
        out.push(PlaceRecord {
            file: file.clone(),
            kind: if name.starts_with("cloud:") { "cloud".into() } else { "model".into() },
            size: r.get("size").cloned().unwrap_or(J::Null),
            hash: r.get("hash").cloned().unwrap_or(J::Null),
            x,
            y,
            z,
            turn,
            tilt,
            by: match r.get("by") {
                Some(J::Str(s)) => s.clone(),
                _ => String::new(),
            },
            up: match r.get("up") {
                Some(J::Str(s)) => Some(s.clone()),
                _ => None,
            },
            angle: r.get("angle").and_then(J::finite),
            scale: r.get("scale").and_then(J::finite),
        });
    }
    out
}

/// `findRecord(records, { name, size, hash, kind })` → (record, changed).
pub fn find_record<'a>(
    records: &'a [PlaceRecord],
    name: &str,
    size: Option<f64>,
    hash: Option<&str>,
    kind: &str,
) -> Option<(&'a PlaceRecord, bool)> {
    let lower = name.to_lowercase();
    let r = records.iter().find(|x| x.kind == kind && x.file.to_lowercase() == lower)?;
    let hash_diff = r.hash.truthy() && hash.is_some_and(|h| !h.is_empty()) && !matches!((&r.hash, hash), (J::Str(a), Some(b)) if a == b);
    let size_diff = r.size.truthy() && size.is_some_and(|s| !matches!(&r.size, J::Num(n) if *n == s));
    Some((r, hash_diff || size_diff))
}
