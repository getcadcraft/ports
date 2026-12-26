//! map-under.js (0.16 MW.534, MW.1103) — the DOM-free half of "Map under the model": the WGS 84 radii and the
//! ground-per-Mercator factors, the model's place on the map (`localToLonLat` / `lonLatToLocal`), the size
//! estimate of a kept picture, the marker test for a map square and the placing of a square in the model.
//!
//! Not ported (they stand on `basemap.js`, whose Rust form is in `cc-io-civil`, a crate this one cannot depend on):
//! `planSquare`, `cornerLonLats`, `cleanRecord` and `readRecords` (they read the tile grid and the template checks).

use crate::def::Def;
use crate::jsmath::JsMath;
use crate::error::{Error, Res};
use crate::model::Model;
use crate::ops::add_polygon;
use crate::vec::{M4, ident};

pub const MIN_SIDE: f64 = 100.0;
pub const MAX_SIDE: f64 = 5000.0;
pub const DEFAULT_SIDE: f64 = 500.0;
pub const MAX_PX: f64 = 4096.0;
pub const MAX_ZOOM: f64 = 19.0;
pub const MAX_LAT: f64 = 85.0;
pub const STARTER: &str = "map-under-";
const A: f64 = 6378137.0;
const E2: f64 = 0.0066943799901413165;

fn pi() -> f64 {
    core::f64::consts::PI
}

/// The WGS 84 radii of curvature at latitude `lat` (degrees): `(N, M)`, metres (`radiiAt`).
pub fn radii_at(lat: f64) -> (f64, f64) {
    let s = (lat * pi() / 180.0).jsin();
    let w = (1.0 - E2 * s * s).sqrt();
    (A / w, A * (1.0 - E2) / (w * w * w))
}

/// Ground metres in one web Mercator metre at latitude `lat`, east-west and north-south (`groundPerMercator`).
pub fn ground_per_mercator(lat: f64) -> (f64, f64) {
    let p = lat * pi() / 180.0;
    let (n, m) = radii_at(lat);
    let c = p.jcos();
    (n * c / A, m * c / A)
}

fn wrap360(v: f64) -> f64 {
    ((((v + 180.0) % 360.0) + 360.0) % 360.0) - 180.0
}

/// The model's place on the map (`localToLonLat`): `at` = (lat, lon); `(x, y)` metres → `(lon, lat)`.
/// `None` where the JS throws "past the pole".
pub fn local_to_lon_lat(at: (f64, f64), x: f64, y: f64) -> Option<(f64, f64)> {
    let (n, m) = radii_at(at.0);
    let k = 180.0 / pi();
    let lon = wrap360(at.1 + k * x / (n * (at.0 * pi() / 180.0).jcos()));
    let lat = at.0 + k * y / m;
    if !(lat.abs() <= 90.0) {
        return None;
    }
    Some((lon, lat))
}

/// The inverse (`lonLatToLocal`): `(lon, lat)` → `(x, y)` metres.
pub fn lon_lat_to_local(at: (f64, f64), lon: f64, lat: f64) -> (f64, f64) {
    let (n, m) = radii_at(at.0);
    let r = pi() / 180.0;
    let d = wrap360(lon - at.1);
    (d * r * n * (at.0 * r).jcos(), (lat - at.0) * r * m)
}

/// About how large a kept picture of `px` a side is in the file, in bytes (`estimateKeptBytes`).
pub fn estimate_kept_bytes(px: f64) -> f64 {
    crate::js::round(px * px * 0.22)
}

/// A map square's definition (`isMapDef`).
pub fn is_map_def(d: &Def) -> bool {
    d.starter.as_deref().is_some_and(|s| s.starts_with(STARTER))
}

/// Every placed map square in the model: the keys, hidden ones too (`placedKeys`), in walk order, no repeats.
pub fn placed_keys(model: &Model) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    model.walk("root", &ident(), &mut |d, _, _, _| {
        if let Some(s) = d.starter.as_deref().filter(|_| is_map_def(d)) {
            if !out.iter().any(|k| k == s) {
                out.push(s.to_string());
            }
        }
        true
    });
    out
}

/// Where the shown map squares lie: `(key, world matrix)` (`shownSquares`).
pub fn shown_squares(model: &Model) -> Vec<(String, M4)> {
    let mut out = Vec::new();
    model.walk_shown("root", &ident(), &mut |d, m, _, _| {
        if let Some(s) = d.starter.as_deref().filter(|_| is_map_def(d)) {
            out.push((s.to_string(), *m));
        }
        true
    });
    out
}

/// Put the square of the record (`key`, `side`, `height`) into the model, taking any map square already there out
/// (`placeSquare`). Call inside `Model::change`. → the placement's id in the model's top level.
pub fn place_square(model: &mut Model, key: &str, side: f64, height: f64, name: &str) -> Res<f64> {
    let old: Vec<String> = model.defs.values().filter(|d| is_map_def(d)).map(|d| d.id.clone()).collect();
    let ids: Vec<String> = model.defs.keys().cloned().collect();
    for id in ids {
        if let Some(d) = model.defs.get_mut(&id) {
            let drop: Vec<f64> = d.insts.iter().filter(|(_, i)| old.contains(&i.def)).map(|(k, _)| k).collect();
            for k in drop {
                d.insts.delete(k);
            }
        }
    }
    for id in &old {
        model.defs.delete(id);
    }
    let un = model.unique_name(name);
    let cid = model.new_def("component", Some(&un));
    let s = side / 2.0;
    let z = height;
    {
        let c = model.defs.get_mut(&cid).ok_or_else(|| Error::Type)?;
        add_polygon(c, &[[-s, -s, z], [s, -s, z], [s, s, z], [-s, s, z]], None)?;
        c.starter = Some(key.to_string());
    }
    let root = model.context(&[]).map(|c| c.def).ok_or_else(|| Error::Type)?;
    let rd = model.defs.get_mut(&root).ok_or_else(|| Error::Type)?;
    Ok(crate::model::place(rd, &cid, &ident()))
}
