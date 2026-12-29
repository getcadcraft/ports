//! model-site-mass.js (0.7 LC.1 B2): a building mass from CivilCraft's site study, as the model holds it. [`read_masses`] (every
//! `IfcBuildingElementProxy` with the property set `CadCraft_SiteMass`: its numbers, its footprint in world mm counter-clockwise, its bodies or
//! freeform cage, the storeys of its building), [`inside_point`] and [`cage_footprint`].
//!
//! Not ported: `developMass` and `ownBuilding` (they stand on building-from-numbers.js `buildShellIn`, building-add.js `addBuilding` and
//! mass-link.js `developFreeIn`; see the ledger).

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};
use serde_json::Value as J;

use crate::api::R;
use crate::draw::levels::read_levels;
use crate::draw::m;
use crate::draw::mass_cage::{Cage, limit_of_cage, read_cage, slice_at, z_range};
use crate::draw::solids_shape::ring_area;
use crate::draw::writer::{W, scale_t};
use crate::util::apply4;
use crate::wapi::{JV, P};

pub const MASS_PSET: &str = "CadCraft_SiteMass";
/// MW.966: what a city model said about a building (cityjson-mass.js writes it on the mass).
pub const CITY_PSET: &str = "CadCraft_CityModel";

/// One body of a mass whose faces were pulled: `{ pts, z0, h }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidBody {
    pub pts: Vec<[f64; 2]>,
    pub z0: f64,
    pub h: f64,
}
/// One mass as `readMasses` gives it (lengths in mm, areas in m²).
#[derive(Clone, Debug)]
pub struct Mass {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub mass_id: String,
    pub use_: String,
    pub floors: f64,
    pub floor_height: f64,
    pub footprint: f64,
    pub gfa: f64,
    pub base: String,
    pub parcel: String,
    pub building: Option<Id>,
    pub storeys: Vec<Id>,
    pub pts: Vec<[f64; 2]>,
    pub solid: Option<Vec<SolidBody>>,
    pub cage: Option<Cage>,
    pub neighbor: bool,
    pub roof_kind: String,
    pub pitch: f64,
    pub attrs: Option<HashMap<String, P>>,
    pub height: f64,
    pub height_from: String,
    pub source: String,
    pub key: String,
}

fn jn(v: &J) -> f64 {
    match v {
        J::Null => 0.0,
        J::String(s) => crate::js::str_num(s),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Array(a) => match a.len() {
            0 => 0.0,
            1 => jn(&a[0]),
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}
/// `x || 0` of a number
fn or0(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
/// `String(ps?.Solid ?? '').trim()`
fn solid_text(ps: &HashMap<String, P>) -> String {
    match ps.get("Solid") {
        None | Some(P::Undef | P::Null) => String::new(),
        Some(v) => v.string().trim().to_string(),
    }
}
/// `solidOfPset(ps)`: the bodies the pset's `Solid` says (None for a freeform mass, bad numbers or no body).
pub fn solid_of_pset(ps: &HashMap<String, P>) -> Option<Vec<SolidBody>> {
    let txt = solid_text(ps);
    if txt.is_empty() {
        return None;
    }
    let a: J = serde_json::from_str(&txt).ok()?;
    if a.get("cage")
        .is_some_and(|c| !matches!(c, J::Null | J::Bool(false)) && !c.as_str().is_some_and(str::is_empty) && c.as_f64() != Some(0.0))
    {
        return None; // MW.1366: a freeform mass (cageOfPset)
    }
    let list: Vec<SolidBody> = a
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|b| SolidBody {
                    pts: b
                        .get("p")
                        .and_then(J::as_array)
                        .map(|p| p.iter().map(|q| [q.get(0).map_or(f64::NAN, jn), q.get(1).map_or(f64::NAN, jn)]).collect())
                        .unwrap_or_default(),
                    z0: or0(b.get("z").map_or(f64::NAN, jn)),
                    h: b.get("h").map_or(f64::NAN, jn),
                })
                .collect()
        })
        .unwrap_or_default();
    (!list.is_empty() && list.iter().all(|b| b.pts.len() >= 3 && b.pts.iter().all(|q| q.iter().all(|c| c.is_finite())) && b.h > 0.0))
        .then_some(list)
}
/// `cageOfPset(ps)`: the freeform cage of the pset's `Solid`, or None.
pub fn cage_of_pset(ps: &HashMap<String, P>) -> Option<Cage> {
    let txt = solid_text(ps);
    if !txt.starts_with('{') {
        return None;
    }
    let j: J = serde_json::from_str(&txt).ok()?;
    read_cage(&j["cage"])
}
/// `cageFootprint(cage)`: the largest outline on the ground of a freeform mass: what stands for its footprint.
pub fn cage_footprint(cage: &Cage) -> R<Option<Vec<[f64; 2]>>> {
    let mesh = limit_of_cage(cage)?;
    let (lo, _) = z_range(&mesh);
    let mut loops = slice_at(&mesh, lo + 0.5).loops;
    loops.sort_by(|a, b| ring_area(b).abs().partial_cmp(&ring_area(a).abs()).unwrap_or(std::cmp::Ordering::Equal));
    Ok(loops.into_iter().next())
}

/// `footprintOf(w, id)`: a proxy's extruded profile's outline, world mm (None when it has none).
pub fn footprint_of(w: &mut W<'_>, id: Id) -> R<Option<Vec<[f64; 2]>>> {
    let line = w.must(id)?;
    let Some(pds) = line.a("Representation").href() else { return Ok(None) };
    let reps = w.must(pds)?.a("Representations").hrefs();
    for r in reps {
        let items = w.must(r)?.a("Items").hrefs();
        for mut it in items {
            loop {
                let l = w.must(it)?;
                match l.a("FirstOperand").href() {
                    Some(f) => it = f,
                    None => break,
                }
            }
            let Some(sa) = w.must(it)?.a("SweptArea").href() else { continue };
            let Some(curve) = w.must(sa)?.a("OuterCurve").href() else { continue };
            let pts = w.must(curve)?.a("Points").hrefs();
            if pts.is_empty() && !matches!(w.must(curve)?.a("Points"), JV::L(_)) {
                continue;
            }
            let mut local: Vec<Vec<f64>> = Vec::new();
            for p in w.must(curve)?.a("Points").hrefs() {
                let cl = w.must(p)?;
                let coords: Vec<f64> = match cl.a("Coordinates") {
                    JV::L(l) => l.iter().map(|c| c.val().number() * w.unit_mm).collect(),
                    _ => Vec::new(),
                };
                if coords.len() >= 2 {
                    local.push(coords);
                }
            }
            let mtx = match line.a("ObjectPlacement").href() {
                Some(lp) => scale_t(&w.api.world(lp)?, w.unit_mm),
                None => [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            };
            let mut out: Vec<[f64; 2]> = local
                .iter()
                .map(|q| {
                    let r = apply4(&mtx, q[0], q[1], 0.0);
                    [r[0], r[1]]
                })
                .collect();
            if out.len() > 1 && m::hypot(out[0][0] - out[out.len() - 1][0], out[0][1] - out[out.len() - 1][1]) < 1e-6 {
                out.pop(); // a closed polyline repeats its first point
            }
            return Ok(Some(out));
        }
    }
    Ok(None)
}

fn text_of(ps: &HashMap<String, P>, k: &str) -> String {
    ps.get(k).filter(|v| v.truthy()).map(|v| v.string()).unwrap_or_default()
}
fn num_of(ps: &HashMap<String, P>, k: &str) -> f64 {
    or0(ps.get(k).map_or(f64::NAN, P::number))
}
/// `readMasses(w)`
pub fn read_masses(w: &mut W<'_>) -> R<Vec<Mass>> {
    let mut out = Vec::new();
    let levels = read_levels(w)?;
    for id in w.ids("IFCBUILDINGELEMENTPROXY") {
        let Some(ps) = w.read_pset(id, MASS_PSET)? else { continue };
        let mut pts = footprint_of(w, id)?;
        let solid = solid_of_pset(&ps); // 0.14 MW.594: a mass whose faces were pulled (a faceted BREP) says its bodies here
        if let Some(s) = &solid {
            pts = s.first().map(|b| b.pts.clone());
        }
        let cage = cage_of_pset(&ps);
        if let Some(c) = &cage {
            pts = cage_footprint(c)?;
        }
        let Some(mut pts) = pts.filter(|p| p.len() >= 3) else { continue };
        if ring_area(&pts) < 0.0 {
            pts.reverse();
        }
        let building = w.storey_of()?.get(&id_key(id)).copied();
        let mut mine: Vec<Id> = Vec::new();
        for rid in w.ids("IFCRELAGGREGATES") {
            let r = w.must(rid)?;
            if r.a("RelatingObject").href().map(id_key) == building.map(id_key) {
                mine.extend(r.a("RelatedObjects").hrefs());
            }
        }
        let line = w.must(id)?;
        let mm = w.unit_mm;
        out.push(Mass {
            id,
            guid: line.a("GlobalId").val_str().unwrap_or_default(),
            name: line.a("Name").text_or_empty(),
            mass_id: text_of(&ps, "MassId"),
            use_: text_of(&ps, "Use"),
            floors: m::round(num_of(&ps, "Floors")),
            floor_height: num_of(&ps, "FloorHeight") * mm,
            footprint: num_of(&ps, "FootprintArea"),
            gfa: num_of(&ps, "GrossFloorArea"),
            base: text_of(&ps, "BaseOnSlope"),
            parcel: text_of(&ps, "Parcel"),
            building,
            storeys: levels.iter().filter(|l| mine.iter().any(|x| id_key(*x) == id_key(l.id))).map(|l| l.id).collect(),
            pts,
            solid,
            cage,
            // 0.15 MW.695: a neighboring building fetched from the map sits on the site with no storeys until it is developed
            neighbor: ps.get("Neighbor").is_some_and(|v| v.as_str().as_deref() == Some("yes")),
            roof_kind: text_of(&ps, "RoofKind"),
            pitch: num_of(&ps, "RoofPitch"),
            attrs: w.read_pset(id, CITY_PSET)?,
            height: num_of(&ps, "Height") * mm,
            height_from: text_of(&ps, "HeightFrom"),
            source: text_of(&ps, "Source"),
            key: text_of(&ps, "Key"),
        });
    }
    Ok(out)
}

/// `insidePoint(P)`: a point inside a (possibly concave) polygon: the middle of the widest stretch of the scan line through its centre.
pub fn inside_point(p: &[[f64; 2]]) -> [f64; 2] {
    let y0 = p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
    let y1 = p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
    let mut best: Option<(f64, [f64; 2])> = None;
    for f in [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8] {
        let y = y0 + (y1 - y0) * f;
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if (a[1] > y) != (b[1] > y) {
                xs.push(a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut k = 0;
        while k + 1 < xs.len() {
            if best.is_none_or(|b| xs[k + 1] - xs[k] > b.0) {
                best = Some((xs[k + 1] - xs[k], [(xs[k] + xs[k + 1]) / 2.0, y]));
            }
            k += 2;
        }
    }
    best.map_or_else(|| p.first().copied().unwrap_or([f64::NAN, f64::NAN]), |b| b.1)
}
