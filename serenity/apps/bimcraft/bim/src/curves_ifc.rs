//! curves/ifc.js (cc-curves, 0.17.0): what a round IFC element really measures, from its own profile, while the mesh has flat sides.
//! `exact_round` by formula for ONE straight extrusion (directly or through IfcMappedItem) of a circle or hollow circle profile, of an
//! outline with straight sides and full circles (round holes), and for IfcRightCircularCylinder. The JavaScript's second step
//! (`geo.trueVolume`, the shape built with finer circles, for what an opening, a boolean or a taper changes) is not in cc-io-ifc: there
//! the caller keeps the mesh's number (`None`).

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_io_ifc::geo::ctx::{GR, GeoCtx, arr, numd, refs};
use cc_io_ifc::geo::geometry::Geometry;
use cc_io_ifc::geo::math::{I4, M4, det3, mul};
use cc_io_ifc::model::{Id, id_key};
use cc_io_ifc::value::Value;

/// `{ volume (m3), plan (m2, None unless the section lies flat) }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub volume: f64,
    pub plan: Option<f64>,
}

/// The corners of a polyline, or of an indexed poly curve with straight segments only.
fn corners(g: &GeoCtx<'_>, id: Option<Id>) -> GR<Vec<[f64; 2]>> {
    if g.t(id) == Some("IFCPOLYLINE") {
        let mut out = vec![];
        for p in refs(g.a(id, "Points")?) {
            let c = g.point(Some(p))?;
            out.push([c[0], c[1]]);
        }
        return Ok(out);
    }
    let pts_id = g.ra(id, "Points")?;
    let Some(list) = arr(g.a(pts_id, "CoordList")?) else { return Ok(vec![]) };
    let pts: Vec<[f64; 2]> =
        list.iter().map(|p| [numd(p.as_list().and_then(|l| l.first()), 0.0), numd(p.as_list().and_then(|l| l.get(1)), 0.0)]).collect();
    let seg = match arr(g.a(id, "Segments")?) {
        Some(s) if !s.is_empty() => s,
        _ => return Ok(pts),
    };
    let mut out = vec![];
    for s in seg {
        let inner = match s {
            Value::Typed(t) => t.1.as_list(),
            _ => None,
        };
        for v in inner.unwrap_or(&[]) {
            let k = numd(Some(v), 1.0) - 1.0;
            if k >= 0.0 && k.fract() == 0.0 {
                if let Some(p) = pts.get(k as usize) {
                    out.push(*p);
                }
            }
        }
    }
    Ok(out)
}

/// The area inside one profile curve: a full circle, or straight sides only; `(area, round)`, None = some other curve.
fn loop_area(g: &GeoCtx<'_>, id: Option<Id>) -> GR<Option<(f64, bool)>> {
    let t = g.t(id);
    if t == Some("IFCCIRCLE") {
        let r = g.na(id, "Radius", 0.0)?;
        return Ok((r > 0.0).then_some((std::f64::consts::PI * r * r, true)));
    }
    if t == Some("IFCINDEXEDPOLYCURVE") {
        if let Some(seg) = arr(g.a(id, "Segments")?) {
            if seg.iter().any(|s| !matches!(s, Value::Typed(t) if &*t.0 == "IFCLINEINDEX")) {
                return Ok(None);
            }
        }
    } else if t != Some("IFCPOLYLINE") {
        return Ok(None);
    }
    let p = corners(g, id)?;
    let mut a = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u[0] * v[1] - v[0] * u[1];
    }
    Ok((p.len() >= 3).then_some((a.abs() / 2.0, false)))
}

/// A profile's true area in file units squared, only when a circle is part of it (else the mesh is already exact).
fn profile_area(g: &GeoCtx<'_>, id: Option<Id>) -> GR<Option<f64>> {
    let t = g.t(id);
    if t == Some("IFCCIRCLEPROFILEDEF") {
        let r = g.na(id, "Radius", 0.0)?;
        return Ok((r > 0.0).then_some(std::f64::consts::PI * r * r));
    }
    if t == Some("IFCCIRCLEHOLLOWPROFILEDEF") {
        let (r, w) = (g.na(id, "Radius", 0.0)?, g.na(id, "WallThickness", 0.0)?);
        return Ok((r > 0.0 && w > 0.0 && w < r).then_some(std::f64::consts::PI * (r * r - (r - w) * (r - w))));
    }
    if t != Some("IFCARBITRARYCLOSEDPROFILEDEF") && t != Some("IFCARBITRARYPROFILEDEFWITHVOIDS") {
        return Ok(None);
    }
    let Some((mut area, mut round)) = loop_area(g, g.ra(id, "OuterCurve")?)? else { return Ok(None) };
    for c in refs(g.a(id, "InnerCurves")?) {
        let Some(h) = loop_area(g, Some(c))? else { return Ok(None) };
        area -= h.0;
        round = round || h.1;
    }
    Ok((round && area > 0.0).then_some(area))
}

fn related(geo: &Geometry<'_>, id: Id, rel: &str, attr: &str) -> GR<bool> {
    Ok(geo.g.f.inverse(rel, attr)?.get(&id_key(id)).is_some_and(|v| !v.is_empty()))
}

/// `exactRound(geo, productId)` by profile formula (see the module text for the part that is not here).
pub fn exact_round(geo: &mut Geometry<'_>, product: Id) -> Option<Round> {
    from_profile(geo, product).ok().flatten()
}

fn from_profile(geo: &mut Geometry<'_>, product: Id) -> GR<Option<Round>> {
    if related(geo, product, "IFCRELVOIDSELEMENT", "RelatingBuildingElement")?
        || related(geo, product, "IFCRELPROJECTSELEMENT", "RelatingElement")?
    {
        return Ok(None);
    }
    let reps = geo.body_reps(Some(product))?;
    let mut items: Vec<Id> = vec![];
    for r in reps {
        items.extend(refs(geo.g.a(Some(r), "Items")?));
    }
    if items.len() != 1 {
        return Ok(None);
    }
    let mut id = items[0];
    let mut m: M4 = I4;
    let g = &mut geo.g;
    let mut depth = 0;
    while g.t(Some(id)) == Some("IFCMAPPEDITEM") {
        if depth > 8 {
            return Ok(None);
        }
        depth += 1;
        let src = g.ra(Some(id), "MappingSource")?;
        let origin = g.ra(src, "MappingOrigin")?;
        let om = if g.t(origin).is_some_and(|t| t.starts_with("IFCCARTESIANTRANSFORMATIONOPERATOR")) {
            g.operator(origin)?
        } else {
            g.axis2(origin)?
        };
        let tgt = g.ra(Some(id), "MappingTarget")?;
        m = mul(&m, &mul(&g.operator(tgt)?, &om));
        let rep = g.ra(src, "MappedRepresentation")?;
        let inner = refs(g.a(rep, "Items")?);
        if inner.len() != 1 {
            return Ok(None);
        }
        id = inner[0];
    }
    let lu = g.length_unit;
    let unit = if lu != 0.0 && !lu.is_nan() { lu } else { 1.0 };
    let k = det3(&m).abs() * unit * unit * unit;
    let t = g.t(Some(id));
    if t == Some("IFCRIGHTCIRCULARCYLINDER") {
        let (r, h) = (g.na(Some(id), "Radius", 0.0)?, g.na(Some(id), "Height", 0.0)?);
        return Ok((r > 0.0 && h > 0.0).then_some(Round { volume: std::f64::consts::PI * r * r * h * k, plan: None }));
    }
    if t != Some("IFCEXTRUDEDAREASOLID") {
        return Ok(None);
    }
    let sa = g.ra(Some(id), "SweptArea")?;
    let area = profile_area(g, sa)?;
    let depth = g.na(Some(id), "Depth", 0.0)?;
    let Some(area) = area else { return Ok(None) };
    if !(depth > 0.0) {
        return Ok(None);
    }
    let dir = g.dirv(g.ra(Some(id), "ExtrudedDirection")?, [0.0, 0.0, 1.0])?;
    let hy = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let lean = dir[2].abs() / if hy != 0.0 { hy } else { 1.0 };
    let place = g.ra(Some(product), "ObjectPlacement")?;
    let pl = g.placement(place, 0)?;
    let pos = g.ra(Some(id), "Position")?;
    let w = mul(&pl, &mul(&m, &g.axis2(pos)?));
    let s = det3(&m).abs().cbrt();
    let rigid = [0usize, 4, 8].iter().all(|&c| ((m[c] * m[c] + m[c + 1] * m[c + 1] + m[c + 2] * m[c + 2]).sqrt() - s).abs() <= 1e-9 * s);
    let hw = (w[8] * w[8] + w[9] * w[9] + w[10] * w[10]).sqrt();
    let flat = rigid && w[10].abs() / if hw != 0.0 { hw } else { 1.0 } > 1.0 - 1e-9;
    Ok(Some(Round { volume: area * depth * lean * k, plan: flat.then_some(area * s * s * unit * unit) }))
}
